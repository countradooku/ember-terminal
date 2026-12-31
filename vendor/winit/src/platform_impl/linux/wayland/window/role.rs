//! Hioke's Wayland shell role adapter. Only XDG windows accept WM operations.
use crate::platform::wayland::LayerEdge;
use sctk::reexports::client::protocol::{
    wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
};
use sctk::reexports::protocols::xdg::shell::client::xdg_toplevel::ResizeEdge;
use sctk::shell::{
    wlr_layer::{Anchor, LayerSurface},
    xdg::window::{DecorationMode, Window},
    WaylandSurface,
};

#[derive(Clone)]
pub enum Role {
    Normal(Window),
    Panel(LayerSurface, LayerEdge, u8),
}

impl WaylandSurface for Role {
    fn wl_surface(&self) -> &WlSurface {
        match self {
            Self::Normal(w) => w.wl_surface(),
            Self::Panel(p, ..) => p.wl_surface(),
        }
    }
}

macro_rules! xdg_only {
    ($($name:ident($($arg:ident: $ty:ty),*);)*) => {$(
        pub fn $name(&self, $($arg: $ty),*) {
            if let Self::Normal(w) = self { w.$name($($arg),*); }
        }
    )*}
}

impl Role {
    pub fn normal(&self) -> Option<&Window> {
        if let Self::Normal(w) = self {
            Some(w)
        } else {
            None
        }
    }

    pub fn anchor(&self, w: u32, h: u32) -> (u32, u32) {
        let Self::Panel(layer, edge, pct) = self else {
            return (w, h);
        };
        let scaled = |v: u32| (v.saturating_mul(u32::from(*pct)) / 100).max(1);
        let (sides, width, height) = match edge {
            LayerEdge::Top => (Anchor::TOP | Anchor::LEFT | Anchor::RIGHT, 0, scaled(h)),
            LayerEdge::Bottom => (Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT, 0, scaled(h)),
            LayerEdge::Left => (Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM, scaled(w), 0),
            LayerEdge::Right => (Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM, scaled(w), 0),
            LayerEdge::Center => (Anchor::empty(), scaled(w), scaled(h)),
        };
        layer.set_anchor(sides);
        layer.set_size(width, height);
        (
            if width == 0 { w } else { width },
            if height == 0 { h } else { height },
        )
    }

    xdg_only! {
        set_minimized();
        set_maximized();
        unset_maximized();
        set_fullscreen(output: Option<&WlOutput>);
        unset_fullscreen();
        set_app_id(id: String);
        set_title(title: &str);
        set_min_size(size: Option<(u32,u32)>);
        set_max_size(size: Option<(u32,u32)>);
        request_decoration_mode(mode: Option<DecorationMode>);
        resize(seat: &WlSeat, serial: u32, edge: ResizeEdge);
        move_(seat: &WlSeat, serial: u32);
        show_window_menu(seat: &WlSeat, serial: u32, pos: (i32,i32));
    }
}
