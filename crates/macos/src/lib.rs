//! Every unsafe macOS call Hioke makes lives here. The other crates forbid
//! unsafe code and see only the checked functions below.
#![cfg(target_os = "macos")]
#![deny(unsafe_op_in_unsafe_fn)]
pub mod hotkey;
pub mod menu;
pub mod notify;
pub mod process;
pub mod shm;
pub mod theme;
pub mod window;

use objc2_foundation::{NSLocale, NSString, NSUserDefaults, ns_string};

/// Run on the AppKit thread, after the current event.
pub fn on_main(work: impl FnOnce() + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(work)
}

/// Holding a key repeats it. The system default opens an accent menu instead,
/// which would stop repeats in editors and pagers.
pub fn repeat_held_keys() {
    NSUserDefaults::standardUserDefaults()
        .setBool_forKey(false, ns_string!("ApplePressAndHoldEnabled"));
}

/// A UTF-8 locale for apps started from Finder or the Dock, where the
/// environment has none. Unknown language and region pairs use US English.
pub fn locale() -> String {
    let id: String = NSLocale::currentLocale()
        .localeIdentifier()
        .to_string()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let name = format!("{id}.UTF-8");
    if !id.is_empty()
        && std::path::Path::new("/usr/share/locale")
            .join(&name)
            .is_dir()
    {
        name
    } else {
        "en_US.UTF-8".into()
    }
}

fn string(s: &str) -> objc2::rc::Retained<NSString> {
    NSString::from_str(s)
}

#[cfg(test)]
mod tests {
    #[test]
    fn locale_is_installed_utf8() {
        let name = super::locale();
        assert!(name.ends_with(".UTF-8"));
        assert!(
            std::path::Path::new("/usr/share/locale")
                .join(name)
                .is_dir()
        );
    }
}
