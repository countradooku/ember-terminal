use std::any::Any;
pub mod notify;
pub mod shortcuts;

/// Keeps a registration alive.
pub struct Watch(#[allow(dead_code)] Box<dyn Any>);
impl Watch {
    /// Report the system appearance now and on every change.
    pub fn start(send: impl Fn(Option<bool>) + Send + Sync + 'static) -> std::io::Result<Self> {
        send(Some(ember_macos::theme::dark()));
        let observer = ember_macos::theme::Observer::new(move |dark| send(Some(dark)));
        Ok(Self(Box::new(observer)))
    }
}

/// Open the system's Accessibility Keyboard.
pub fn request_keyboard() -> std::io::Result<()> {
    let mut child = std::process::Command::new("/usr/bin/open")
        .arg("/System/Library/Input Methods/Assistive Control.app")
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
