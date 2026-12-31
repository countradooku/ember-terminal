//! A short, opt-in history of terminal controls. Never stores printable text,
//! PTY writes, or OSC/DCS/APC payloads.
use super::Term;
use crate::vte::{ansi::Control, Params};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CAPACITY: usize = 256;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub family: &'static str,
    pub detail: &'static str,
    pub prefix: Option<char>,
    pub final_byte: Option<char>,
    pub numbers: [u16; 4],
    pub len: usize,
    pub more: bool,
    pub repeat: u32,
}

impl Entry {
    fn new(family: &'static str, detail: &'static str) -> Self {
        Self {
            family,
            detail,
            prefix: None,
            final_byte: None,
            numbers: [0; 4],
            len: 0,
            more: false,
            repeat: 1,
        }
    }
    fn sequence(
        family: &'static str,
        params: &Params,
        intermediates: &[u8],
        action: char,
        detail: &'static str,
    ) -> Self {
        let mut item = Self::new(family, detail);
        item.prefix = intermediates.first().copied().map(char::from);
        item.final_byte = Some(action);
        for values in params.iter() {
            if item.len == item.numbers.len() {
                item.more = true;
                break;
            }
            item.numbers[item.len] = values.first().copied().unwrap_or(0);
            item.len += 1;
            item.more |= values.len() > 1;
        }
        item
    }
    fn from_control(code: Control<'_>) -> Self {
        match code {
            Control::Csi(params, prefix, action) => {
                let label = match action {
                    'm' => "Style",
                    'H' | 'f' | 'A'..='G' | 'd' => "Cursor",
                    'h' | 'l' => "Mode",
                    'J' | 'K' | 'X' => "Erase",
                    'S' | 'T' => "Scroll",
                    'r' => "Margins",
                    'n' => "Status",
                    'c' => "Device",
                    't' => "Window",
                    'q' => "Cursor",
                    'u' => "Restore / keys",
                    '@' | 'L' => "Insert",
                    'M' | 'P' => "Delete",
                    _ => "Control",
                };
                Self::sequence("CSI", params, prefix, action, label)
            }
            Control::Dcs(params, prefix, action) => Self::sequence(
                "DCS",
                params,
                prefix,
                action,
                if action == 'q' && prefix.is_empty() {
                    "Sixel"
                } else {
                    "Control"
                },
            ),
            Control::Apc => Self::new("APC", "Application"),
            Control::Esc(intermediates, byte) => {
                let mut item = Self::new(
                    "ESC",
                    match byte {
                        b'c' => "Reset",
                        b'7' | b'8' => "Cursor",
                        b'D' | b'E' | b'M' => "Index",
                        b'\\' => "End",
                        _ => "Escape",
                    },
                );
                item.prefix = intermediates.first().copied().map(char::from);
                item.final_byte = Some(byte.into());
                item
            }
            Control::Osc(key) => {
                let id = (key.len() <= 5)
                    .then(|| std::str::from_utf8(key).ok()?.parse::<u16>().ok())
                    .flatten();
                let mut item = Self::new(
                    "OSC",
                    match id {
                        Some(0..=2) => "Title",
                        Some(4 | 10..=12 | 104 | 110..=112) => "Colors",
                        Some(7) => "Directory",
                        Some(8) => "Link",
                        Some(9 | 777) => "Desktop",
                        Some(52) => "Clipboard",
                        Some(133) => "Shell",
                        _ => "Control",
                    },
                );
                if let Some(id) = id {
                    item.numbers[0] = id;
                    item.len = 1;
                }
                item
            }
        }
    }
}

#[derive(Default)]
pub struct Trace {
    paused: AtomicBool,
    rows: Mutex<VecDeque<Entry>>,
}
impl<T> Term<T> {
    pub fn subscribe_controls(&mut self) -> Arc<Trace> {
        let trace = Arc::new(Trace::default());
        self.trace = Some(Arc::downgrade(&trace));
        trace
    }
}
impl Trace {
    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed)
    }
    pub fn clear(&self) {
        self.rows.lock().unwrap().clear()
    }
    pub fn newest(&self) -> Vec<Entry> {
        self.rows.lock().unwrap().iter().rev().copied().collect()
    }
    pub(super) fn record(&self, code: Control<'_>) {
        if self.paused() {
            return;
        }
        let mut e = Entry::from_control(code);
        let mut rows = self.rows.lock().unwrap();
        if let Some(last) = rows.back_mut() {
            e.repeat = last.repeat;
            if e == *last {
                last.repeat = last.repeat.saturating_add(1);
                return;
            }
            e.repeat = 1;
        }
        if rows.len() == CAPACITY {
            rows.pop_front();
        }
        rows.push_back(e)
    }
}
