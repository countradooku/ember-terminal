#![forbid(unsafe_code)]
pub mod keyboard;
use alacritty_terminal::term::TermMode as Mode;
use winit::keyboard::{Key, ModifiersState as Mods, NamedKey as N};

pub fn encode(key: &Key, text: Option<&str>, mods: Mods, mode: Mode) -> Vec<u8> {
    let shift = mods.shift_key();
    let alt = mods.alt_key();
    let ctrl = mods.control_key();
    let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let primary = |suffix: char, application: bool| {
        if m != 1 {
            format!("\x1b[1;{m}{suffix}")
        } else if application {
            format!("\x1bO{suffix}")
        } else {
            format!("\x1b[{suffix}")
        }
    };
    let numeric = |n| {
        if m == 1 {
            format!("\x1b[{n}~")
        } else {
            format!("\x1b[{n};{m}~")
        }
    };
    let mut s = match key {
        Key::Named(n) => {
            let app = mode.contains(Mode::APP_CURSOR);
            let seq = match n {
                N::ArrowUp => primary('A', app),
                N::ArrowDown => primary('B', app),
                N::ArrowRight => primary('C', app),
                N::ArrowLeft => primary('D', app),
                N::Home => primary('H', app),
                N::End => primary('F', app),
                N::Insert => numeric(2),
                N::Delete => numeric(3),
                N::PageUp => numeric(5),
                N::PageDown => numeric(6),
                N::F1 => primary('P', true),
                N::F2 => primary('Q', true),
                N::F3 => primary('R', true),
                N::F4 => primary('S', true),
                N::F5 => numeric(15),
                N::F6 => numeric(17),
                N::F7 => numeric(18),
                N::F8 => numeric(19),
                N::F9 => numeric(20),
                N::F10 => numeric(21),
                N::F11 => numeric(23),
                N::F12 => numeric(24),
                N::Tab if shift => "\x1b[Z".into(),
                _ => String::new(),
            };
            if !seq.is_empty() {
                return seq.into_bytes();
            }
            match n {
                N::Enter => {
                    if mode.contains(Mode::LINE_FEED_NEW_LINE) {
                        "\r\n"
                    } else {
                        "\r"
                    }
                }
                N::Backspace => {
                    if ctrl {
                        "\x08"
                    } else {
                        "\x7f"
                    }
                }
                N::Tab => "\t",
                N::Space => {
                    if ctrl {
                        "\0"
                    } else {
                        " "
                    }
                }
                N::Escape => "\x1b",
                _ => text.unwrap_or(""),
            }
            .to_string()
        }
        Key::Character(c) => {
            if ctrl && c.len() == 1 {
                let b = c.as_bytes()[0].to_ascii_uppercase();
                let code = match b {
                    b'@'..=b'_' => b & 31,
                    b' ' | b'2' | 96 => 0,
                    b'3' => 27,
                    b'4' => 28,
                    b'5' => 29,
                    b'6' => 30,
                    b'7' | b'-' => 31,
                    b'8' | b'?' => 127,
                    _ => b,
                };
                char::from(code).to_string()
            } else {
                text.unwrap_or(c).to_string()
            }
        }
        _ => text.unwrap_or("").to_string(),
    };
    if alt && !s.is_empty() {
        s.insert(0, '\x1b')
    }
    s.into_bytes()
}
pub fn paste(s: &str, bracketed: bool) -> Vec<u8> {
    let clean = s.replace(
        |c: char| matches!(c, '\x1b' | '\x03' | '\0' | '\u{80}'..='\u{9f}'),
        "",
    );
    if bracketed {
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        clean.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}
pub fn mouse(code: u8, col: usize, line: usize, up: bool, mode: Mode, mods: Mods) -> Vec<u8> {
    let bits = 8 * mods.alt_key() as u8 + 16 * mods.control_key() as u8;
    let (x, y) = (col + 1, line + 1);
    if mode.contains(Mode::SGR_MOUSE) {
        let end = if up { 'm' } else { 'M' };
        return format!("\x1b[<{};{x};{y}{end}", code + bits).into_bytes();
    }
    let code = if up { 3 } else { code };
    let mut out = vec![27, b'[', b'M', 32 + code + bits];
    for n in [x, y] {
        if mode.contains(Mode::UTF8_MOUSE) && n <= 2015 {
            let c = char::from_u32(32 + n as u32).unwrap();
            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes())
        } else if n <= 223 {
            out.push(n as u8 + 32)
        } else {
            return Vec::new();
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation() {
        assert_eq!(
            encode(
                &Key::Named(N::ArrowLeft),
                None,
                Mods::empty(),
                Mode::APP_CURSOR
            ),
            b"\x1bOD"
        );
        assert_eq!(
            encode(&Key::Named(N::ArrowUp), None, Mods::CONTROL, Mode::NONE),
            b"\x1b[1;5A"
        );
        assert_eq!(
            encode(&Key::Character("c".into()), None, Mods::CONTROL, Mode::NONE),
            b"\x03"
        );
        assert_eq!(
            encode(
                &Key::Character("λ".into()),
                Some("λ"),
                Mods::ALT,
                Mode::NONE
            ),
            "\x1bλ".as_bytes()
        );
    }
    #[test]
    fn paste_filter() {
        assert_eq!(
            paste("x\x03\x1b[201~\n", true),
            b"\x1b[200~x[201~\n\x1b[201~"
        );
        assert_eq!(paste("x\r\ny\n", false), b"x\ry\r");
    }
    #[test]
    fn reporting() {
        assert_eq!(
            mouse(0, 2, 4, true, Mode::SGR_MOUSE, Mods::empty()),
            b"\x1b[<0;3;5m"
        );
        assert!(mouse(0, 300, 1, false, Mode::NONE, Mods::empty()).is_empty());
    }
}
