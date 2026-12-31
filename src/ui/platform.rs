//! Window-system differences. The rest of the interface asks here.
use super::*;
use winit::{event_loop::ActiveEventLoop, window::WindowAttributes};

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;
    pub use arboard::LinuxClipboardKind as Kind;
    use arboard::{GetExtLinux, SetExtLinux};
    pub use winit::platform::wayland::LayerEdge;
    use winit::platform::{
        wayland::{ActiveEventLoopExtWayland, WindowAttributesExtWayland, WindowExtWayland},
        x11::WindowAttributesExtX11,
    };

    pub fn wayland(el: &ActiveEventLoop) -> bool {
        el.is_wayland()
    }
    pub fn attributes(attrs: WindowAttributes, class: &str, _: &Settings) -> WindowAttributes {
        let attrs = WindowAttributesExtWayland::with_name(attrs, class, class);
        WindowAttributesExtX11::with_name(attrs, class, class)
    }
    // X11 clients supply _NET_WM_ICON. Wayland resolves the desktop entry by app ID.
    pub fn x11_icon() -> Option<winit::window::Icon> {
        let bitmap = hioke_wallpaper::decode(include_bytes!("../../packaging/hioke.png")).ok()?;
        winit::window::Icon::from_rgba(bitmap.rgba, bitmap.width, bitmap.height).ok()
    }
    pub fn layer(attrs: WindowAttributes, edge: LayerEdge, percent: u8) -> WindowAttributes {
        attrs.with_layer_surface(edge, percent)
    }
    pub fn activate(window: &Window, token: String) -> bool {
        window.activate_with_token(token)
    }
    pub fn copy(clipboard: &mut Clipboard, kind: Kind, text: String) -> bool {
        clipboard.set().clipboard(kind).text(text).is_ok()
    }
    pub fn paste(clipboard: &mut Clipboard, kind: Kind) -> Option<String> {
        clipboard.get().clipboard(kind).text().ok()
    }
    /// Shortcuts and gestures that follow the platform's main modifier.
    pub fn primary(mods: Mods) -> bool {
        mods.control_key()
    }
    pub fn opener(_text: bool) -> std::process::Command {
        std::process::Command::new("xdg-open")
    }
    /// Pixels at each screen edge that panels must leave free.
    pub fn reserved(_scale: f64) -> [u32; 4] {
        [0; 4]
    }
    pub fn titlebar(_: &Window) {}
    pub fn panel_shown(_: &Window) {}
    pub fn panel_hidden() {}
    pub fn settings(_: &Window, _: &Settings) {}
}
#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use std::sync::Mutex;
    use winit::platform::macos::{OptionAsAlt, WindowAttributesExtMacOS, WindowExtMacOS};

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Kind {
        Clipboard,
        Primary,
    }
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum LayerEdge {
        Top,
        Bottom,
        Left,
        Right,
        Center,
    }
    // macOS has no primary selection. Middle-click still pastes the last
    // selection made in any window of this process.
    static PRIMARY: Mutex<String> = Mutex::new(String::new());

    pub fn wayland(_: &ActiveEventLoop) -> bool {
        false
    }
    fn option(s: &Settings) -> OptionAsAlt {
        match s.macos_option_as_alt.as_str() {
            "left" => OptionAsAlt::OnlyLeft,
            "right" => OptionAsAlt::OnlyRight,
            "both" => OptionAsAlt::Both,
            _ => OptionAsAlt::None,
        }
    }
    pub fn attributes(attrs: WindowAttributes, _: &str, s: &Settings) -> WindowAttributes {
        // The bars are dark in every theme, so the title has to stay light.
        attrs
            .with_option_as_alt(option(s))
            .with_theme(Some(winit::window::Theme::Dark))
    }
    pub fn layer(attrs: WindowAttributes, _: LayerEdge, _: u8) -> WindowAttributes {
        attrs
    }
    pub fn activate(_: &Window, _: String) -> bool {
        false
    }
    pub fn copy(clipboard: &mut Clipboard, kind: Kind, text: String) -> bool {
        if kind == Kind::Primary {
            *PRIMARY.lock().unwrap() = text;
            return true;
        }
        clipboard.set_text(text).is_ok()
    }
    pub fn paste(clipboard: &mut Clipboard, kind: Kind) -> Option<String> {
        if kind == Kind::Primary {
            return Some(PRIMARY.lock().unwrap().clone()).filter(|s| !s.is_empty());
        }
        clipboard.get_text().ok()
    }
    pub fn primary(mods: Mods) -> bool {
        mods.super_key() || mods.control_key()
    }
    pub fn opener(text: bool) -> std::process::Command {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        if text {
            // TOML files usually have no default app.
            cmd.arg("-t");
        }
        cmd
    }
    pub fn reserved(scale: f64) -> [u32; 4] {
        hioke_macos::window::reserved_edges().map(|n| (n * scale).round() as u32)
    }
    pub fn titlebar(window: &Window) {
        hioke_macos::window::solid_titlebar(window, hioke_paint::BAR);
    }
    pub fn panel_shown(window: &Window) {
        hioke_macos::window::float_everywhere(window);
        window.focus_window();
    }
    pub fn panel_hidden() {
        hioke_macos::window::hide_app()
    }
    pub fn settings(window: &Window, s: &Settings) {
        window.set_option_as_alt(option(s))
    }
}
pub(super) use system::*;
