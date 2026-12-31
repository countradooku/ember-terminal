//! Per-pane, best-effort hints from terminal applications.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub state: u8,
    pub value: u8,
    pub expires: Instant,
}

/// Keep only the newest progress state even if the PTY produces thousands
/// of updates per frame. A single event wakes the UI to sample the value.
#[derive(Default)]
pub(super) struct ProgressInbox {
    pub latest: Option<Progress>,
    pub pending: bool,
}
impl ProgressInbox {
    pub fn report(&mut self, state: u8, percent: Option<u8>, now: Instant) -> bool {
        let old = self
            .latest
            .filter(|p| p.expires > now)
            .map_or(0, |p| p.value);
        self.latest = match state {
            1..=4 => Some(Progress {
                state,
                value: if state == 3 {
                    old
                } else {
                    percent.unwrap_or(old).min(100)
                },
                expires: now + Duration::from_secs(15),
            }),
            _ => None,
        };
        !std::mem::replace(&mut self.pending, true)
    }
}

pub(super) fn directory(uri: &str) -> Option<PathBuf> {
    let s = uri.strip_prefix("file://")?;
    let (host, path) = s.split_once('/')?;
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        if !NAME
            .get_or_init(|| {
                rustix::system::uname()
                    .nodename()
                    .to_string_lossy()
                    .into_owned()
            })
            .trim()
            .eq_ignore_ascii_case(host)
        {
            return None;
        }
    }
    if path.contains(['?', '#']) {
        return None;
    }
    let mut bytes = path.bytes();
    let mut out = vec![b'/'];
    while let Some(c) = bytes.next() {
        if c == b'%' {
            let a = char::from(bytes.next()?).to_digit(16)?;
            let b = char::from(bytes.next()?).to_digit(16)?;
            out.push((16 * a + b) as u8)
        } else {
            out.push(c)
        }
    }
    let path = String::from_utf8(out).ok()?;
    (!path.contains(char::is_control) && path.len() <= 4096).then(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_paths() {
        for s in [
            "https://localhost/tmp",
            "file://remote.invalid/path",
            "file://localhost",
            "file:///tmp/%00",
            "file:///x%yz",
            "file:///tmp#bad",
            "file:///tmp/%1b",
            "file://me@localhost/etc",
        ] {
            assert_eq!(directory(s), None)
        }
        assert_eq!(
            directory("file:///data/a%20b%23c+%25"),
            Some(PathBuf::from("/data/a b#c+%"))
        );
        assert_eq!(
            directory("file://localhost/tmp"),
            Some(PathBuf::from("/tmp"))
        );
    }
    #[test]
    fn coalescing_and_expiry() {
        let mut p = ProgressInbox::default();
        let now = Instant::now();
        assert!(p.report(1, Some(56), now));
        for n in 0..=72 {
            assert!(!p.report(1, Some(n), now))
        }
        p.report(3, Some(90), now);
        assert_eq!(p.latest.unwrap().value, 72);
        p.pending = false;
        assert!(p.report(4, None, now));
        assert_eq!(p.latest.unwrap().value, 72);
        p.report(2, None, now + Duration::from_secs(16));
        assert_eq!(p.latest.unwrap().value, 0);
        p.report(0, None, now);
        assert!(p.latest.is_none());
    }
}
