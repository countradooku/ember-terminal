//! Window details that winit and wgpu leave to the application.
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSScreen, NSView, NSWindowButton,
    NSWindowCollectionBehavior, NSWindowOrderingMode,
};
use objc2_core_graphics::{CGColor, CGColorSpace, kCGColorSpaceSRGB};
use objc2_quartz_core::CAMetalLayer;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn view(window: &impl HasWindowHandle) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: the borrowed handle guarantees a live NSView, and this is the
    // main thread.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast()) }
}

/// Theme colors are sRGB. Without a color space the window server would show
/// them in the display's own gamut, oversaturated on every recent Mac.
pub fn use_srgb(window: &impl HasWindowHandle) -> bool {
    let Some(root) = view(window).and_then(|v| v.layer()) else {
        return false;
    };
    // SAFETY: a constant exported by CoreGraphics.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    // SAFETY: the array is read immediately and not kept.
    let layers = unsafe { root.sublayers() };
    let mut found = false;
    for layer in layers.iter().flat_map(|l| l.to_vec()) {
        if let Ok(metal) = layer.downcast::<CAMetalLayer>() {
            metal.setColorspace(space.as_deref());
            found = true;
        }
    }
    found
}

/// Fill the title bar with an opaque color. Windows that support transparency
/// would otherwise show whatever is behind them through it.
pub fn solid_titlebar(window: &impl HasWindowHandle, rgb: u32) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(window) = view(window).and_then(|v| v.window()) else {
        return false;
    };
    // Borderless windows have no buttons and no title bar.
    // SAFETY: the superview is retained while it is used here.
    let Some(bar) = window
        .standardWindowButton(NSWindowButton::CloseButton)
        .and_then(|b| unsafe { b.superview() })
    else {
        return false;
    };
    let [_, r, g, b] = rgb.to_be_bytes().map(|c| f64::from(c) / 255.);
    let fill = NSView::initWithFrame(NSView::alloc(mtm), bar.bounds());
    fill.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    fill.setWantsLayer(true);
    if let Some(layer) = fill.layer() {
        layer.setBackgroundColor(Some(&CGColor::new_srgb(r, g, b, 1.)));
    }
    // Hides the system's own translucent backing, which covers the fill.
    window.setTitlebarAppearsTransparent(true);
    bar.addSubview_positioned_relativeTo(&fill, NSWindowOrderingMode::Below, None);
    true
}

/// Let the quick terminal appear on every space, above full-screen apps.
pub fn float_everywhere(window: &impl HasWindowHandle) {
    if let Some(window) = view(window).and_then(|v| v.window()) {
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
    }
}

/// Points covered by the menu bar and Dock on the primary display, as
/// top, right, bottom and left.
pub fn reserved_edges() -> [f64; 4] {
    let Some(screen) = MainThreadMarker::new().and_then(|m| NSScreen::screens(m).firstObject())
    else {
        return [0.; 4];
    };
    let (all, free) = (screen.frame(), screen.visibleFrame());
    let end = |r: objc2_foundation::NSRect| (r.origin.x + r.size.width, r.origin.y + r.size.height);
    [
        end(all).1 - end(free).1,
        end(all).0 - end(free).0,
        free.origin.y - all.origin.y,
        free.origin.x - all.origin.x,
    ]
    .map(|n| n.max(0.))
}

/// Give the keyboard back to the app that was in front before Ember.
pub fn hide_app() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).hide(None)
    }
}
