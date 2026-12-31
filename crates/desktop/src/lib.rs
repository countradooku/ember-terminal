#![forbid(unsafe_code)]
pub mod notify;
pub mod quick;
pub mod shortcuts;
// A single optional worker for the XDG Settings portal. D-Bus round trips
// never block PTY reads, window creation or redraws.
use dbus::{arg::Variant, blocking::Connection, message::MatchRule};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

fn code(n: u32) -> Option<bool> {
    match n {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

pub struct Watch(Arc<AtomicBool>);
impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release)
    }
}
type SendScheme = Arc<dyn Fn(Option<bool>) + Send + Sync>;
impl Watch {
    pub fn start(send: impl Fn(Option<bool>) + Send + Sync + 'static) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let handle = Self(stop.clone());
        std::thread::Builder::new()
            .name("ember-portal".into())
            .spawn(move || {
                let send: SendScheme = Arc::new(send);
                let mut first = true;
                while !stop.load(Ordering::Acquire) {
                    if let Err(e) = listen(&stop, send.clone()) {
                        if first {
                            eprintln!("Ember · desktop theme unavailable: {e}")
                        }
                        first = false;
                        send(None);
                        for _ in 0..15 {
                            if stop.load(Ordering::Acquire) {
                                return;
                            }
                            std::thread::sleep(Duration::from_secs(1));
                        }
                    }
                }
            })?;
        Ok(handle)
    }
}
fn listen(stop: &AtomicBool, send: SendScheme) -> Result<(), dbus::Error> {
    let bus = Connection::new_session()?;
    let rule = MatchRule::new_signal(SETTINGS, "SettingChanged")
        .with_path(PATH)
        .with_sender(SERVICE);
    let callback = send.clone();
    bus.add_match(
        rule,
        move |(section, key, Variant(n)): (String, String, Variant<u32>), _, _| {
            if section == APPEARANCE && key == KEY {
                callback(code(n))
            }
            true
        },
    )?;
    let portal = bus.with_proxy(SERVICE, PATH, Duration::from_secs(2));
    let initial: Result<(Variant<u32>,), _> =
        portal.method_call(SETTINGS, "ReadOne", (APPEARANCE, KEY));
    let n = match initial {
        Ok((Variant(n),)) => n,
        Err(_) => {
            let (Variant(Variant(n)),): (Variant<Variant<u32>>,) =
                portal.method_call(SETTINGS, "Read", (APPEARANCE, KEY))?;
            n
        }
    };
    send(code(n));
    while !stop.load(Ordering::Acquire) {
        bus.process(Duration::from_secs(1))?;
    }
    Ok(())
}
/// Ask KWin to show its keyboard without changing the configured input method.
/// Other compositors may respond to the window's renewed IME request instead.
pub fn request_keyboard() -> std::io::Result<()> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let worker = std::thread::Builder::new()
        .name("ember-keyboard".into())
        .spawn(|| {
            if let Ok(bus) = Connection::new_session() {
                let proxy =
                    bus.with_proxy("org.kde.KWin", "/VirtualKeyboard", Duration::from_secs(1));
                let _: Result<(), _> =
                    proxy.method_call("org.kde.kwin.VirtualKeyboard", "forceActivate", ());
            }
            BUSY.store(false, Ordering::Release);
        });
    if worker.is_err() {
        BUSY.store(false, Ordering::Release)
    }
    worker.map(|_| ())
}

// Pin method calls and signal matches to the same service instance. D-Bus
// clients can also send directed signals that bypass a daemon's match rules.
fn service_owner(bus: &Connection, service: &str) -> Result<String, dbus::Error> {
    const DBUS: &str = "org.freedesktop.DBus";
    let daemon = bus.with_proxy(DBUS, "/org/freedesktop/DBus", Duration::from_secs(3));
    let owner = || -> Result<(String,), _> { daemon.method_call(DBUS, "GetNameOwner", (service,)) };
    if let Ok((id,)) = owner() {
        return Ok(id);
    }
    let _: (u32,) = daemon.method_call(DBUS, "StartServiceByName", (service, 0u32))?;
    owner().map(|(id,)| id)
}
fn activation(token: &str) -> Option<String> {
    (!token.is_empty() && token.len() <= 4096 && !token.contains(char::is_control))
        .then(|| token.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn desktop_preferences() {
        assert_eq!(super::code(0), None);
        assert_eq!(super::code(1), Some(true));
        assert_eq!(super::code(2), Some(false));
        assert_eq!(super::code(3), None);
    }
}
