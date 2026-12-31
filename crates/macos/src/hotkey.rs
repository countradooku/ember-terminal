//! System-wide shortcuts through Carbon, still the only interface that needs
//! neither Accessibility access nor a view of other keystrokes.
use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};

pub const COMMAND: u32 = 0x100;
pub const SHIFT: u32 = 0x200;
pub const OPTION: u32 = 0x800;
pub const CONTROL: u32 = 0x1000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}
#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}
type Ref = *mut c_void;
type Handler = extern "C" fn(Ref, Ref, Ref) -> i32;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetEventDispatcherTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        handler: Handler,
        count: usize,
        types: *const EventType,
        user: Ref,
        out: *mut Ref,
    ) -> i32;
    fn GetEventParameter(
        event: Ref,
        name: u32,
        kind: u32,
        actual: *mut u32,
        size: usize,
        used: *mut usize,
        out: Ref,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Ref,
        options: u32,
        out: *mut Ref,
    ) -> i32;
    fn UnregisterEventHotKey(key: Ref) -> i32;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Ref;
    fn TISGetInputSourceProperty(source: Ref, key: Ref) -> Ref;
    static kTISPropertyUnicodeKeyLayoutData: Ref;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
    fn CFRelease(object: Ref);
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        max: usize,
        len: *mut usize,
        out: *mut u16,
    ) -> i32;
}
const fn four(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
const SIGNATURE: u32 = four(b"Embr");

struct Group {
    keys: Vec<Ref>,
    pressed: Box<dyn Fn(usize)>,
}
#[derive(Default)]
struct State {
    installed: bool,
    next: u32,
    ids: HashMap<u32, (u64, usize)>,
    groups: HashMap<u64, std::rc::Rc<Group>>,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
extern "C" fn pressed(_: Ref, event: Ref, _: Ref) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: the parameter is requested with its own type and size.
    let status = unsafe {
        GetEventParameter(
            event,
            four(b"----"),
            four(b"hkid"),
            ptr::null_mut(),
            size_of::<HotKeyId>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    let target = STATE.with(|s| {
        let s = s.borrow();
        let (token, index) = *s.ids.get(&id.id)?;
        Some((s.groups.get(&token)?.clone(), index))
    });
    match target {
        // Call without holding the state, so a handler can change shortcuts.
        Some((group, index)) if status == 0 && id.signature == SIGNATURE => {
            (group.pressed)(index);
            0
        }
        // eventNotHandledErr
        _ => -9874,
    }
}

/// Register chords as (key code, modifiers). Returns the positions of chords
/// that the system or another app already owns. Main thread only.
pub fn register(token: u64, chords: &[(u32, u32)], call: impl Fn(usize) + 'static) -> Vec<usize> {
    let all = || (0..chords.len()).collect();
    if objc2::MainThreadMarker::new().is_none() {
        return all();
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        // SAFETY: Carbon is used on the main thread with valid arguments. The
        // handler is a plain function that lives as long as the process.
        unsafe {
            let target = GetEventDispatcherTarget();
            if !s.installed {
                let kind = EventType {
                    class: four(b"keyb"),
                    kind: 5,
                };
                if InstallEventHandler(target, pressed, 1, &kind, ptr::null_mut(), ptr::null_mut())
                    != 0
                {
                    return all();
                }
                s.installed = true;
            }
            let mut keys = Vec::new();
            let mut busy = Vec::new();
            for (index, &(code, modifiers)) in chords.iter().enumerate() {
                s.next += 1;
                let id = HotKeyId {
                    signature: SIGNATURE,
                    id: s.next,
                };
                let mut key = ptr::null_mut();
                // Exclusive registration reports a conflict instead of
                // silently competing with another app.
                if RegisterEventHotKey(code, modifiers, id, target, 1, &mut key) == 0 {
                    s.ids.insert(id.id, (token, index));
                    keys.push(key);
                } else {
                    busy.push(index)
                }
            }
            let pressed = Box::new(call);
            s.groups.insert(token, Group { keys, pressed }.into());
            busy
        }
    })
}
pub fn unregister(token: u64) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.ids.retain(|_, (owner, _)| *owner != token);
        if let Some(group) = s.groups.remove(&token) {
            for key in &group.keys {
                // SAFETY: each key was returned by a successful registration
                // and is released once.
                unsafe { UnregisterEventHotKey(*key) };
            }
        }
    })
}

/// Find the key that types `c` in the current layout. Main thread only.
pub fn code_for(c: char) -> Option<u32> {
    objc2::MainThreadMarker::new()?;
    let wanted = c.to_ascii_lowercase();
    // SAFETY: the source is released after its borrowed layout is last used,
    // and output is limited to the buffer.
    let found = unsafe {
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            None
        } else {
            let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
            let result = (!data.is_null())
                .then(|| CFDataGetBytePtr(data))
                .and_then(|layout| {
                    (0..=50u16).find(|&code| {
                        let (mut dead, mut len, mut out) = (0, 0, [0u16; 4]);
                        let keyboard = u32::from(LMGetKbdType());
                        // Action 3 only displays the key. Option 1 skips dead keys.
                        let ok = UCKeyTranslate(
                            layout,
                            code,
                            3,
                            0,
                            keyboard,
                            1,
                            &mut dead,
                            4,
                            &mut len,
                            out.as_mut_ptr(),
                        ) == 0;
                        ok && len == 1 && char::from_u32(out[0].into()) == Some(wanted)
                    })
                });
            CFRelease(source);
            result
        }
    };
    found.map(u32::from).or_else(|| ansi(wanted))
}
fn ansi(c: char) -> Option<u32> {
    // Key codes 0 through 50 on an ANSI keyboard. A space marks other keys.
    const KEYS: &[u8] = b"asdfhgzxcv\xa7bqweryt123465=97-80]ou[ip lj'k;\\,/nm.  `";
    KEYS.iter()
        .position(|k| *k != b' ' && char::from(*k) == c)
        .map(|i| i as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ansi_codes() {
        for (c, code) in [
            ('a', 0),
            ('q', 12),
            ('1', 18),
            ('p', 35),
            ('m', 46),
            ('`', 50),
        ] {
            assert_eq!(ansi(c), Some(code), "{c}");
        }
        assert_eq!(ansi(' '), None);
        assert_eq!(ansi('é'), None);
    }
}
