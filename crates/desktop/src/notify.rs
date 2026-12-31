//! Opt-in OSC notification transport. Never wait for a desktop service on a
//! terminal or window thread. Drop excess messages instead of queuing a backlog.
use dbus::{arg::PropMap, blocking::Connection};
use std::sync::{
    OnceLock,
    mpsc::{SyncSender, sync_channel},
};
use std::time::{Duration, Instant};

type Message = (String, String);
static QUEUE: OnceLock<Option<SyncSender<Message>>> = OnceLock::new();
const SERVICE: &str = "org.freedesktop.Notifications";
fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn deliver(title: &str, body: &str) -> Result<(), dbus::Error> {
    let bus = Connection::new_session()?;
    let remote = bus.with_proxy(
        SERVICE,
        "/org/freedesktop/Notifications",
        Duration::from_secs(2),
    );
    let heading = if title.is_empty() {
        "Ember".to_owned()
    } else {
        format!("Ember · {}", plain(title))
    };
    let _: (u32,) = remote.method_call(
        SERVICE,
        "Notify",
        (
            "Ember",
            0u32,
            "utilities-terminal",
            heading,
            plain(body),
            Vec::<String>::new(),
            PropMap::new(),
            -1i32,
        ),
    )?;
    Ok(())
}
pub fn send(title: &str, body: &str) {
    let sender = QUEUE.get_or_init(|| {
        let (tx, rx) = sync_channel::<Message>(1);
        std::thread::Builder::new()
            .name("ember-notify".into())
            .spawn(move || {
                let mut next = Instant::now();
                while let Ok((title, body)) = rx.recv() {
                    if Instant::now() < next {
                        continue;
                    }
                    next = Instant::now() + Duration::from_secs(1);
                    if let Err(e) = deliver(&title, &body) {
                        eprintln!("Ember · desktop notification unavailable: {e}")
                    }
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = sender {
        let _ = tx.try_send((title.to_owned(), body.to_owned()));
    }
}
