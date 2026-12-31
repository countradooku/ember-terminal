//! Opt-in desktop notifications. All D-Bus calls run off the UI thread.
//! Actions refer only to live pane IDs and expire even on servers that never
//! send NotificationClosed.
use super::{activation, service_owner};
use dbus::{arg::PropMap, blocking::Connection, message::MatchRule};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, OnceLock,
    mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
};
use std::time::{Duration, Instant};

type Message = (u64, String, String);
type Callback = Box<dyn Fn(u64, Option<String>) + Send + Sync>;
static ACTIVATE: OnceLock<Callback> = OnceLock::new();
static QUEUE: OnceLock<Option<SyncSender<Message>>> = OnceLock::new();
const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const TTL: Duration = Duration::from_secs(600);
const MAX: usize = 64;

pub fn on_click(send: impl Fn(u64, Option<String>) + Send + Sync + 'static) {
    let _ = ACTIVATE.set(Box::new(send));
}
struct Target {
    id: u32,
    pane: u64,
    time: Instant,
    token: Option<String>,
}
#[derive(Default)]
struct Pending(VecDeque<Target>);
impl Pending {
    fn remove(&mut self, id: u32) -> Option<Target> {
        let index = self.0.iter().position(|t| t.id == id)?;
        self.0.remove(index).filter(|t| t.time.elapsed() < TTL)
    }
    fn add(&mut self, id: u32, pane: u64) {
        self.remove(id);
        if self.0.len() >= MAX {
            self.0.pop_front();
        }
        self.0.push_back(Target {
            id,
            pane,
            time: Instant::now(),
            token: None,
        });
    }
    fn active(&mut self) -> bool {
        while self.0.front().is_some_and(|t| t.time.elapsed() >= TTL) {
            self.0.pop_front();
        }
        !self.0.is_empty()
    }
}
fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
struct Server {
    bus: Connection,
    peer: String,
    actions: bool,
    pending: Arc<Mutex<Pending>>,
}
impl Server {
    fn listening(&self) -> bool {
        self.pending.lock().unwrap().active()
    }
    fn connect() -> Result<Self, dbus::Error> {
        let bus = Connection::new_session()?;
        let peer = service_owner(&bus, SERVICE)?;
        let pending = Arc::new(Mutex::new(Pending::default()));
        let remote = bus.with_proxy(&peer, PATH, Duration::from_secs(2));
        let caps: Result<(Vec<String>,), _> = remote.method_call(SERVICE, "GetCapabilities", ());
        let actions = caps.is_ok_and(|(c,)| c.iter().any(|s| s == "actions"));
        if actions {
            let signal = |name| {
                MatchRule::new_signal(SERVICE, name)
                    .with_path(PATH)
                    .with_strict_sender(peer.clone())
            };
            let items = pending.clone();
            bus.add_match(
                signal("NotificationClosed"),
                move |(id, _): (u32, u32), _, _| {
                    items.lock().unwrap().remove(id);
                    true
                },
            )?;
            let items = pending.clone();
            bus.add_match(
                signal("ActivationToken"),
                move |(id, token): (u32, String), _, _| {
                    if let Some(t) = items.lock().unwrap().0.iter_mut().find(|t| t.id == id) {
                        t.token = activation(&token)
                    }
                    true
                },
            )?;
            let items = pending.clone();
            bus.add_match(
                signal("ActionInvoked"),
                move |(id, action): (u32, String), _, _| {
                    if action == "default"
                        && let Some(t) = items.lock().unwrap().remove(id)
                        && let Some(send) = ACTIVATE.get()
                    {
                        send(t.pane, t.token)
                    }
                    true
                },
            )?;
        }
        Ok(Self {
            bus,
            peer,
            actions,
            pending,
        })
    }
    fn deliver(&self, (pane, title, body): Message) -> Result<(), dbus::Error> {
        let heading = if title.is_empty() {
            "Hioke".to_owned()
        } else {
            format!("Hioke · {}", plain(&title))
        };
        let buttons = if self.actions {
            vec!["default", "Show terminal"]
        } else {
            vec![]
        };
        let remote = self
            .bus
            .with_proxy(&self.peer, PATH, Duration::from_secs(2));
        let (id,): (u32,) = remote.method_call(
            SERVICE,
            "Notify",
            (
                "Hioke",
                0u32,
                "utilities-terminal",
                heading,
                plain(&body),
                buttons,
                PropMap::new(),
                -1i32,
            ),
        )?;
        if self.actions {
            self.pending.lock().unwrap().add(id, pane)
        }
        Ok(())
    }
}
fn run(rx: Receiver<Message>) {
    let mut server: Option<Server> = None;
    let mut next = Instant::now();
    loop {
        let msg = if let Some(s) = &server
            && s.listening()
        {
            match rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {
                    if s.bus.process(Duration::from_millis(200)).is_err() {
                        server = None;
                    }
                    continue;
                }
            }
        } else {
            server = None;
            let Ok(m) = rx.recv() else { break };
            m
        };
        if Instant::now() < next {
            continue;
        }
        next = Instant::now() + Duration::from_secs(1);
        let deliver = || {
            if let Some(s) = &server
                && service_owner(&s.bus, SERVICE)? != s.peer
            {
                server = None;
            }
            if server.is_none() {
                server = Some(Server::connect()?)
            }
            server.as_ref().unwrap().deliver(msg)
        };
        if let Err(e) = deliver() {
            eprintln!("Hioke · desktop notification unavailable: {e}");
            server = None;
        }
    }
}
pub fn send(pane: u64, title: &str, body: &str) {
    let sender = QUEUE.get_or_init(|| {
        let (tx, rx) = sync_channel::<Message>(1);
        std::thread::Builder::new()
            .name("hioke-notify".into())
            .spawn(move || run(rx))
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = sender {
        let _ = tx.try_send((pane, title.to_owned(), body.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actions_are_bounded_single_use_and_expire() {
        let mut items = Pending::default();
        for n in 0..=MAX {
            items.add(n as u32, 42)
        }
        assert!(items.remove(0).is_none());
        items.add(2, 777);
        assert_eq!(items.remove(2).unwrap().pane, 777);
        assert!(items.remove(2).is_none());
        items.0.front_mut().unwrap().time -= TTL;
        assert!(items.remove(1).is_none());
    }
}
