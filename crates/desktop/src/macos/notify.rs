//! Opt-in desktop notifications through Notification Center. A click refers
//! only to a live pane ID of this process.
use ember_macos::notify as center;
use std::{
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

pub fn on_click(send: impl Fn(u64, Option<String>) + Send + Sync + 'static) {
    center::on_click(move |id| {
        if let Some(pane) = pane(&id) {
            send(pane, None)
        }
    })
}
// Alerts outlive the process, so an identifier from an earlier run must not
// select an unrelated pane in this one.
fn identifier(pane: u64) -> String {
    format!("ember-{}-{pane}", std::process::id())
}
fn pane(id: &str) -> Option<u64> {
    id.strip_prefix(&format!("ember-{}-", std::process::id()))?
        .parse()
        .ok()
}

/// Shows at most one alert per second. A newer alert replaces an older one
/// from the same pane.
pub fn send(pane: u64, title: &str, body: &str) {
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    {
        let mut next = NEXT.lock().unwrap();
        if next.is_some_and(|at| now < at) {
            return;
        }
        *next = Some(now + Duration::from_secs(1));
    }
    let heading = if title.is_empty() {
        "Ember".to_owned()
    } else {
        format!("Ember · {title}")
    };
    if center::available() {
        center::send(&identifier(pane), &heading, body, |e| {
            eprintln!("Ember · desktop notification unavailable: {e}")
        });
    } else if let Err(e) = script(&heading, body) {
        eprintln!("Ember · desktop notification unavailable: {e}")
    }
}
/// Without an app bundle, Script Editor shows the alert and clicks go there.
/// The texts are arguments and never become part of the script.
fn script(title: &str, body: &str) -> std::io::Result<()> {
    let mut child = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
            "-e",
            "end run",
            "--",
            title,
            body,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_this_process_can_be_selected() {
        assert_eq!(pane(&identifier(77)), Some(77));
        assert_eq!(pane("ember-0-77"), None);
        assert_eq!(pane("77"), None);
    }
}
