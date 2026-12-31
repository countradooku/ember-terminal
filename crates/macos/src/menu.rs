//! The menu bar. Items show their shortcuts, but winit's view offers Command
//! keys to the terminal first, so user bindings and dialogs keep priority.
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use std::cell::RefCell;

/// Actions that AppKit performs itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
    ToFront,
}
pub enum Item {
    Separator,
    System(&'static str, System),
    /// Title, shortcut such as "Cmd Shift T", and the value for the callback.
    Action(&'static str, &'static str, usize),
}
pub struct Menu {
    pub title: &'static str,
    pub items: Vec<Item>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HiokeMenuTarget"]
    #[ivars = Box<dyn Fn(usize)>]
    struct Target;
    unsafe impl NSObjectProtocol for Target {}
    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            (self.ivars())(item.tag() as usize)
        }
    }
);
thread_local! {
    // Menu items don't retain their target.
    static TARGET: RefCell<Option<Retained<Target>>> = const { RefCell::new(None) };
}

fn shortcut(text: &str) -> (String, NSEventModifierFlags) {
    let mut flags = NSEventModifierFlags::empty();
    let mut key = String::new();
    for part in text.split_whitespace() {
        match part {
            "Cmd" => flags |= NSEventModifierFlags::Command,
            "Shift" => flags |= NSEventModifierFlags::Shift,
            "Option" => flags |= NSEventModifierFlags::Option,
            "Ctrl" => flags |= NSEventModifierFlags::Control,
            "Enter" => key = "\r".into(),
            "Space" => key = " ".into(),
            "↑" => key = '\u{f700}'.into(),
            "↓" => key = '\u{f701}'.into(),
            other => key = other.to_lowercase(),
        }
    }
    (key, flags)
}
fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    keys: &str,
) -> Retained<NSMenuItem> {
    let (key, flags) = shortcut(keys);
    // SAFETY: each selector takes the sender as its only argument.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &crate::string(title),
            action,
            &crate::string(&key),
        )
    };
    item.setKeyEquivalentModifierMask(flags);
    item
}

/// Replace the menu bar. The first menu becomes the app menu.
pub fn install(menus: Vec<Menu>, choose: impl Fn(usize) + 'static) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let this = Target::alloc(mtm).set_ivars(Box::new(choose));
    // SAFETY: NSObject's plain initializer.
    let target: Retained<Target> = unsafe { msg_send![super(this), init] };
    let bar = NSMenu::new(mtm);
    for menu in menus {
        let list = NSMenu::initWithTitle(NSMenu::alloc(mtm), &crate::string(menu.title));
        for entry in menu.items {
            let row = match entry {
                Item::Separator => NSMenuItem::separatorItem(mtm),
                Item::Action(title, keys, value) => {
                    let row = item(mtm, title, Some(sel!(choose:)), keys);
                    row.setTag(value as _);
                    // SAFETY: the target implements choose: and stays alive in
                    // TARGET as long as the menu.
                    unsafe { row.setTarget(Some(&target)) };
                    row
                }
                Item::System(title, action) => {
                    let (action, keys) = match action {
                        System::About => (Some(sel!(orderFrontStandardAboutPanel:)), ""),
                        System::Services => (None, ""),
                        System::Hide => (Some(sel!(hide:)), "Cmd H"),
                        System::HideOthers => (Some(sel!(hideOtherApplications:)), "Cmd Option H"),
                        System::ShowAll => (Some(sel!(unhideAllApplications:)), ""),
                        System::Minimize => (Some(sel!(performMiniaturize:)), "Cmd M"),
                        System::Zoom => (Some(sel!(performZoom:)), ""),
                        System::ToFront => (Some(sel!(arrangeInFront:)), ""),
                    };
                    let row = item(mtm, title, action, keys);
                    if action.is_none() {
                        let services = NSMenu::new(mtm);
                        row.setSubmenu(Some(&services));
                        app.setServicesMenu(Some(&services));
                    }
                    row
                }
            };
            list.addItem(&row);
        }
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&list));
        bar.addItem(&holder);
        match menu.title {
            "Window" => app.setWindowsMenu(Some(&list)),
            "Help" => app.setHelpMenu(Some(&list)),
            _ => {}
        }
    }
    app.setMainMenu(Some(&bar));
    TARGET.with(|t| *t.borrow_mut() = Some(target));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts() {
        let (key, flags) = shortcut("Cmd Shift T");
        assert_eq!(key, "t");
        assert_eq!(
            flags,
            NSEventModifierFlags::Command | NSEventModifierFlags::Shift
        );
        assert_eq!(shortcut("Cmd ,").0, ",");
        assert_eq!(shortcut("").0, "");
    }
}
