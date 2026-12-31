//! Global shortcuts as Carbon hot keys. One owner per login session, with
//! automatic handoff between normal Ember processes.
use super::Watch;
use crate::shortcuts::{Config, validate};
use ember_macos::hotkey;
use std::{
    fs::TryLockError,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

struct Registration {
    stop: Arc<AtomicBool>,
    token: u64,
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let token = self.token;
        // Queued behind a registration that may still be on its way.
        ember_macos::on_main(move || hotkey::unregister(token))
    }
}

pub fn start(
    map: Config,
    dispatch: impl Fn(String, Option<String>) + Send + 'static,
) -> io::Result<Watch> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    validate(&map).map_err(io::Error::other)?;
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let stop = Arc::new(AtomicBool::new(false));
    let path = crate::quick::runtime_dir()
        .map_err(io::Error::other)?
        .join("ember-shortcuts.lock");
    let lock = crate::quick::lock_file(&path)?;
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("ember-global".into())
        .spawn(move || {
            // Another instance owns the shortcuts until it exits.
            loop {
                if flag.load(Ordering::Acquire) {
                    return;
                }
                match lock.try_lock() {
                    Ok(()) => break,
                    Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(500)),
                    Err(TryLockError::Error(e)) => {
                        eprintln!("Ember · global shortcuts unavailable: {e}");
                        return;
                    }
                }
            }
            ember_macos::on_main(move || {
                if !flag.load(Ordering::Acquire) {
                    register(token, &map, lock, dispatch)
                }
            })
        })?;
    Ok(Watch(Box::new(Registration { stop, token })))
}
fn register(
    token: u64,
    map: &Config,
    lock: std::fs::File,
    dispatch: impl Fn(String, Option<String>) + 'static,
) {
    let (ids, chords): (Vec<_>, Vec<_>) = map
        .iter()
        .filter_map(|(id, trigger)| Some((id.clone(), chord(trigger)?.resolve()?)))
        .unzip();
    let names = ids.clone();
    let busy = hotkey::register(token, &chords, move |index| {
        let _owner = &lock;
        dispatch(ids[index].clone(), None)
    });
    for index in busy {
        let id = &names[index];
        eprintln!(
            "Ember · global shortcut {} for {id} is already in use",
            map[id]
        )
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Key {
    /// A character, found through the current keyboard layout.
    Text(char),
    Code(u32),
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) struct Chord(Key, u32);
impl Chord {
    fn resolve(self) -> Option<(u32, u32)> {
        let code = match self.0 {
            Key::Text(c) => hotkey::code_for(c)?,
            Key::Code(code) => code,
        };
        Some((code, self.1))
    }
}
/// Read an XDG chord, so the same configuration works on Linux and macOS.
pub(crate) fn chord(trigger: &str) -> Option<Chord> {
    let mut parts = trigger.rsplit('+');
    let key = parts.next()?;
    let mut modifiers = 0;
    for part in parts {
        modifiers |= match part {
            "LOGO" => hotkey::COMMAND,
            "SHIFT" => hotkey::SHIFT,
            "ALT" => hotkey::OPTION,
            "CTRL" => hotkey::CONTROL,
            // Macs have no Num Lock state.
            "NUM" => 0,
            _ => return None,
        }
    }
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(Chord(Key::Text(c.to_ascii_lowercase()), modifiers));
    }
    let text = |c| Some(Key::Text(c));
    let code = |c| Some(Key::Code(c));
    let key = match key {
        "grave" => text('`'),
        "minus" => text('-'),
        "equal" => text('='),
        "bracketleft" => text('['),
        "bracketright" => text(']'),
        "backslash" => text('\\'),
        "semicolon" => text(';'),
        "apostrophe" => text('\''),
        "comma" => text(','),
        "period" => text('.'),
        "slash" => text('/'),
        "Return" => code(36),
        "Tab" => code(48),
        "space" => code(49),
        "BackSpace" => code(51),
        "Escape" => code(53),
        "KP_Enter" => code(76),
        "Home" => code(115),
        "Page_Up" | "Prior" => code(116),
        "Delete" => code(117),
        "End" => code(119),
        "Page_Down" | "Next" => code(121),
        "Left" => code(123),
        "Right" => code(124),
        "Down" => code(125),
        "Up" => code(126),
        _ => {
            const F: [u32; 20] = [
                122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79,
                80, 90,
            ];
            let n: usize = key.strip_prefix('F')?.parse().ok()?;
            code(*F.get(n.checked_sub(1)?)?)
        }
    }?;
    Some(Chord(key, modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xdg_chords() {
        assert_eq!(
            chord("LOGO+grave"),
            Some(Chord(Key::Text('`'), hotkey::COMMAND))
        );
        assert_eq!(
            chord("CTRL+ALT+Return"),
            Some(Chord(Key::Code(36), hotkey::CONTROL | hotkey::OPTION))
        );
        assert_eq!(chord("F12"), Some(Chord(Key::Code(111), 0)));
        for bad in ["F0", "F21", "XF86Launch1", "META+a", ""] {
            assert_eq!(chord(bad), None, "{bad}");
        }
    }
}
