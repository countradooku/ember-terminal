//! XDG GlobalShortcuts v1. One owner per login bus, with automatic handoff
//! between normal Ember processes. No keyboard grabs or raw input listeners.
use super::{PATH, SERVICE, Watch, activation, service_owner};
use anyhow::{Context, Result, bail, ensure};
use dbus::{
    Path,
    arg::{PropMap, Variant},
    blocking::{Connection, stdintf::org_freedesktop_dbus::RequestNameReply},
    message::MatchRule,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const API: &str = "org.freedesktop.portal.GlobalShortcuts";
const OWNER: &str = "org.ember.Terminal.GlobalShortcuts";
const WAIT: Duration = Duration::from_millis(500);
type Config = BTreeMap<String, String>;
type Shortcut = (String, PropMap);
type Dispatch = Box<dyn Fn(String, Option<String>) + Send>;
fn description(id: &str) -> Option<&'static str> {
    Some(match id {
        "toggle_quick_terminal" => "Toggle Ember quick terminal",
        "activate" => "Show Ember",
        "new_window" => "Open a new Ember window",
        "new_tab" => "Open a new Ember tab",
        "next_tab" => "Show the next Ember tab",
        "previous_tab" => "Show the previous Ember tab",
        "command_palette" => "Open the Ember command palette",
        "settings" => "Open Ember settings",
        _ => return None,
    })
}
pub fn validate(map: &Config) -> Result<()> {
    let mut seen = BTreeSet::new();
    for (id, trigger) in map {
        ensure!(description(id).is_some(), "Unknown global shortcut {id}");
        let mut mods = BTreeSet::new();
        let mut parts = trigger.rsplit('+');
        let key = parts.next().unwrap();
        ensure!(
            trigger.len() <= 100
                && !key.is_empty()
                && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && parts
                    .all(|m| matches!(m, "CTRL" | "SHIFT" | "ALT" | "LOGO" | "NUM")
                        && mods.insert(m)),
            "Invalid XDG shortcut for {id}"
        );
        ensure!(
            seen.insert((key, mods)),
            "Duplicate global shortcut {trigger}"
        );
    }
    Ok(())
}

pub fn start(
    map: Config,
    dispatch: impl Fn(String, Option<String>) + Send + 'static,
) -> std::io::Result<Watch> {
    let flag = Arc::new(AtomicBool::new(false));
    let watch = Watch(flag.clone());
    std::thread::Builder::new()
        .name("ember-global".into())
        .spawn(move || {
            if let Err(e) = listen(&flag, map, Box::new(dispatch))
                && !flag.load(Ordering::Acquire)
            {
                eprintln!("Ember · global shortcuts unavailable: {e:#}");
            }
        })?;
    Ok(watch)
}

struct Portal<'a> {
    bus: &'a Connection,
    stop: &'a AtomicBool,
    peer: String,
}
impl Portal<'_> {
    fn wait(&self) -> Result<()> {
        ensure!(!self.stop.load(Ordering::Acquire), "Stopped");
        self.bus.process(WAIT)?;
        Ok(())
    }
    fn request(
        &self,
        method: &str,
        token: &str,
        session: Option<(&Path<'_>, Vec<Shortcut>)>,
    ) -> Result<PropMap> {
        let name = self.bus.unique_name();
        let sender = name.trim_start_matches(':').replace('.', "_");
        let expected = Path::new(format!("{PATH}/request/{sender}/{token}")).unwrap();
        let rule = MatchRule::new_signal("org.freedesktop.portal.Request", "Response")
            .with_path(expected.clone())
            .with_strict_sender(self.peer.clone());
        let reply = Arc::new(Mutex::new(None));
        let out = reply.clone();
        let listener = self.bus.add_match(rule, move |r: (u32, PropMap), _, _| {
            *out.lock().unwrap() = Some(r);
            true
        })?;
        let remote = self
            .bus
            .with_proxy(&self.peer, PATH, Duration::from_secs(5));
        let mut options = PropMap::new();
        options.insert("handle_token".into(), Variant(Box::new(token.to_owned())));
        let (handle,): (Path<'static>,) = if let Some((path, shortcuts)) = session {
            remote.method_call(API, method, (path, shortcuts, "", options))?
        } else {
            options.insert(
                "session_handle_token".into(),
                Variant(Box::new("ember".to_string())),
            );
            remote.method_call(API, method, (options,))?
        };
        ensure!(handle == expected, "Unexpected portal request handle");
        loop {
            self.wait()?;
            if let Some((code, data)) = reply.lock().unwrap().take() {
                self.bus.remove_match(listener)?;
                ensure!(code == 0, "{method} cancelled or denied ({code})");
                return Ok(data);
            }
        }
    }
}
fn listen(stop: &AtomicBool, map: Config, dispatch: Dispatch) -> Result<()> {
    validate(&map)?;
    let bus = Connection::new_session()?;
    let acquired = Arc::new(AtomicBool::new(false));
    let wake = acquired.clone();
    bus.add_match(
        MatchRule::new_signal("org.freedesktop.DBus", "NameAcquired")
            .with_strict_sender("org.freedesktop.DBus"),
        move |(name,): (String,), _, _| {
            if name == OWNER {
                wake.store(true, Ordering::Release)
            }
            true
        },
    )?;
    if bus.request_name(OWNER, false, false, false)? != RequestNameReply::PrimaryOwner {
        while !acquired.load(Ordering::Acquire) {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            bus.process(WAIT)?;
        }
    }
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let peer = service_owner(&bus, SERVICE)?;
    let portal = Portal {
        bus: &bus,
        stop,
        peer: peer.clone(),
    };
    let data = portal.request("CreateSession", "create", None)?;
    let session = data
        .get("session_handle")
        .and_then(|v| v.0.as_str())
        .context("Missing shortcut session")?;
    let path = Path::new(session.to_owned()).map_err(anyhow::Error::msg)?;
    let closed = Arc::new(AtomicBool::new(false));
    let ended = closed.clone();
    bus.add_match(
        MatchRule::new_signal("org.freedesktop.portal.Session", "Closed")
            .with_strict_sender(peer.clone())
            .with_path(path.clone()),
        move |(_details,): (PropMap,), _, _| {
            ended.store(true, Ordering::Release);
            true
        },
    )?;
    let shortcuts = map
        .iter()
        .map(|(id, trigger)| {
            let mut props = PropMap::new();
            props.insert(
                "description".into(),
                Variant(Box::new(description(id).unwrap().to_string())),
            );
            props.insert(
                "preferred_trigger".into(),
                Variant(Box::new(trigger.clone())),
            );
            (id.clone(), props)
        })
        .collect();
    let allowed = Arc::new(Mutex::new(BTreeSet::<String>::new()));
    let ids = allowed.clone();
    let ours = path.clone();
    let watch = |signal| {
        MatchRule::new_signal(API, signal)
            .with_strict_sender(peer.clone())
            .with_path(PATH)
    };
    bus.add_match(
        watch("Activated"),
        move |(session, id, _, options): (Path<'static>, String, u64, PropMap), _, _| {
            if session == ours && ids.lock().unwrap().contains(&id) {
                dispatch(
                    id,
                    options
                        .get("activation_token")
                        .and_then(|v| v.0.as_str())
                        .and_then(activation),
                )
            }
            true
        },
    )?;
    let ids = allowed.clone();
    let ours = path.clone();
    let known = map.clone();
    bus.add_match(
        watch("ShortcutsChanged"),
        move |(session, items): (Path<'static>, Vec<Shortcut>), _, _| {
            if session == ours {
                *ids.lock().unwrap() = items
                    .into_iter()
                    .map(|(id, _)| id)
                    .filter(|id| known.contains_key(id))
                    .collect();
            }
            true
        },
    )?;
    let reply = portal.request("BindShortcuts", "bind", Some((&path, shortcuts)))?;
    let list = reply
        .get("shortcuts")
        .and_then(|v| v.0.as_iter())
        .context("Missing shortcut list")?;
    *allowed.lock().unwrap() = list
        .filter_map(|row| Some(row.as_iter()?.next()?.as_str()?.to_owned()))
        .filter(|id| map.contains_key(id))
        .collect();
    if allowed.lock().unwrap().is_empty() {
        eprintln!("Ember · no shortcuts granted by the desktop")
    }
    while !stop.load(Ordering::Acquire) {
        if closed.load(Ordering::Acquire) {
            bail!("Desktop closed the shortcut session")
        }
        bus.process(WAIT)?;
    }
    let _: Result<(), _> = bus
        .with_proxy(peer, path, Duration::from_secs(1))
        .method_call("org.freedesktop.portal.Session", "Close", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_xdg_chords_only() {
        let mut map = Config::new();
        for bad in ["CTRL+", "ctrl+t", "CTRL+CTRL+t", "LOGO+bad key", "a+b"] {
            map.insert("new_tab".into(), bad.into());
            assert!(validate(&map).is_err());
        }
        map.insert("new_tab".into(), "CTRL+ALT+Return".into());
        map.insert("activate".into(), "LOGO+XF86Launch1".into());
        assert!(validate(&map).is_ok());
        map.insert("activate".into(), "ALT+CTRL+Return".into());
        assert!(validate(&map).is_err());
        map.clear();
        map.insert("exec".into(), "F8".into());
        assert!(validate(&map).is_err());
    }
}
