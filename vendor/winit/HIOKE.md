# Changes to winit 0.30.13

This directory contains a modified copy of [winit 0.30.13](https://crates.io/crates/winit/0.30.13) under the [Apache License 2.0](LICENSE). Upstream examples and external test targets are omitted.

Hioke adds a Wayland layer surface option in src/platform/wayland.rs and src/platform_impl/linux/mod.rs. The Wayland state and window modules bind the layer shell global, handle its configure and closed events, and create the requested surface role. The new window/role.rs keeps normal XDG operations separate from panel positioning. Regular windows continue to use XDG toplevels. The panel uses Smithay Client Toolkit with on-demand keyboard interaction.

The X11 frame calculations in src/platform_impl/linux/x11/util/geometry.rs preserve server-provided decoration extents on non-reparented windows for correct outer positioning on KWin.

Hioke uses the existing XCB connection and matching window and visual IDs for raw-window-handle 0.6 on X11. The changes in src/platform_impl/linux/x11/window.rs and mod.rs allow Vulkan presentation with drivers supporting VK_KHR_xcb_surface, including SwiftShader builds without VK_KHR_xlib_surface.

On macOS, src/platform_impl/macos/view.rs sends Command key equivalents to the application before the menu bar, except those that belong to the system. It also commits text inserted without a key press, such as emoji from the character viewer and dictation. The maximized query in window_delegate.rs no longer changes the style of borderless windows, which moved them and could repeat without end.
