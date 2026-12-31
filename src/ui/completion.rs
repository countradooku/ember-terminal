//! OSC 133 completion alerts only use elapsed time and a numeric exit status.
use super::*;

fn enabled(s: &Settings, focused: bool, once: bool, duration: Duration) -> bool {
    once || (duration >= Duration::from_millis(u64::from(s.notify_on_command_finish_after_ms))
        && match s.notify_on_command_finish.as_str() {
            "always" => true,
            "unfocused" => !focused,
            _ => false,
        })
}
fn message(duration: Duration, status: Option<u16>) -> String {
    let elapsed = duration.as_secs_f64();
    match status {
        Some(0) => format!("Command succeeded in {elapsed:.1} s"),
        Some(n) => format!("Command exited with status {n} after {elapsed:.1} s"),
        None => format!("Command finished in {elapsed:.1} s"),
    }
}
pub(super) fn finish(
    s: &Settings,
    pane: &mut Pane,
    focused: bool,
    duration: Duration,
    status: Option<u16>,
) -> Option<String> {
    let once = std::mem::take(&mut pane.notify_once);
    if !enabled(s, focused, once, duration) {
        return None;
    }
    let body = message(duration, status);
    let action = s.notify_on_command_finish_action.as_str();
    if matches!(action, "notify" | "both") {
        hioke_desktop::notify::send(pane.id, "Command finished", &body);
    }
    if matches!(action, "bell" | "both") {
        pane.bell = !focused;
        return focused.then_some(body);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thresholds_focus_and_single_alert() {
        let mut s = Settings::default();
        let five = Duration::from_secs(5);
        assert!(!enabled(&s, false, false, five));
        assert!(enabled(&s, true, true, Duration::ZERO));
        s.notify_on_command_finish = "unfocused".into();
        assert!(!enabled(&s, true, false, five));
        assert!(enabled(&s, false, false, five));
        assert!(!enabled(&s, false, false, five - Duration::from_millis(1)));
        s.notify_on_command_finish = "always".into();
        assert!(enabled(&s, true, false, five));
        assert_eq!(
            message(five, Some(12)),
            "Command exited with status 12 after 5.0 s"
        );
    }
}
