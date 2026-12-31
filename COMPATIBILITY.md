# Linux compatibility report · Ember 0.7.0

This release was tested on Fedora 45 KDE, x86-64, one hardware GPU with RADV, and Mesa lavapipe and SwiftShader software drivers on both display backends. The reference is Ghostty 1.4.0 for Linux. The [Ghostty feature overview](https://ghostty.org/docs/features), [key action reference](https://ghostty.org/docs/config/keybind/reference) and [shell integration guide](https://ghostty.org/docs/features/shell-integration) informed this checklist. The comparison covers practical workflows and selected protocol behaviors. It is not a full conformance test.

| Area | Available in Ember | Known gaps and verification limits |
|---|---|---|
| Desktop | Native Wayland, X11, Vulkan, DPI scaling, fullscreen, horizontal and vertical tabs, auto-hide, hover focus, program icons, windows, four split directions, resizing, window controls, live pane or tab moves, merging, terminal inspector and search | Window commands are instance-local. Wayland focus requests depend on compositor policy. |
| Shells | Installed shell discovery, local directory inheritance, profiles, OSC 133 prompt navigation, optional automatic Bash and Zsh hooks, output selection | Shells launched with arguments need manual hooks. No SSH terminfo installation. Prompt marks track vertical scrolling. Column reflow can shift their line numbers. |
| Keyboard | Kitty keyboard events, clipboard, primary selection, Vi selection, action palette, physical keys, prefix replay, nested sticky and one-shot key tables, parameterized bindings, read-only panes and close protection | A desktop shortcut can invoke the panel. No built-in global shortcut registration. Modal tables can consume unmatched keys. User bindings and Kitty release events have only limited layout coverage. |
| Appearance | Searchable presets, custom colors, OpenType tags, operator ligatures, opacity, per-pane wallpaper, blink and glide, font and spacing controls, mode 2031 reports, light and dark presets via the XDG Settings portal | Window chrome stays dark. Compositor blur can be requested but the effect was unavailable for verification on this desktop. Background files support PNG and JPEG. |
| Text | Grapheme mode 2027, presentation selectors, COLRv1 emoji, CJK and Hangul, selected complex scripts shaped in short runs | No full paragraph bidi. Some cursor, style and selection boundaries interrupt shaping. Font fallback, unusual clusters and complex gradients need broader testing. |
| Accessibility | AT-SPI terminal text and caret, linear selection, tab and pane focus, Settings actions, prompt labels | Tested with an automated AT-SPI client. Orca and braille workflows, editable text actions and image descriptions remain open. |
| Images | Direct Kitty transfers, frame edits, animation control and composition, Unicode placeholders, parent-relative images, Sixel, alpha blending, pane clipping, screen swaps, scrolling, image query responses and deletion | No file or shared-memory transports. Playback uses full in-memory frames and can slow down under load. Feature queries cover selected keys. Spatial deletion of relative images and z-ordering against colored cells are incomplete. Sixel supports non-square pixels, modes 80, 1070 and 8452 and read-only graphics attribute queries. Partial erasure and palette reprogramming via XTSMGRAPHICS are incomplete. |
| Application hints | OSC 9 progress, opt-in OSC 9 and 777 alerts, opt-in OSC 7 inheritance | Alerts are rate limited with no click actions. Local directory URLs are hints and do not authenticate the sender. |
| Lifecycle | Manual window and group snapshots, opt-in automatic restoration, held commands | Restores layouts, labels and local directories. Restores normal size, zoom and requested window modes. Placement is best effort on X11 and up to the compositor on Wayland. A crash can lose changes since the latest checkpoint. Active programs require a separate multiplexer for persistence. |
| Packaging | Executable, Cargo lockfile, source, Makefile, desktop entry, icon, release checks, benchmarks and notices | No signed distro packages or updater. No Intel, NVIDIA or physical ARM GPU test yet. |

## Action comparison

The reference executable listed 88 names with `ghostty +list-actions`. Ember lists 80 with `ember --list-actions`. The two interfaces group arguments, settings and commands differently. These counts do not measure feature parity. Examples from the [Ghostty action reference](https://ghostty.org/docs/config/keybind/reference) and the installed build follow.

| Reference action | Ember equivalent or limitation |
|---|---|
| `new_split`, `goto_split`, `resize_split`, `equalize_splits` | Four directions, Ctrl Alt arrows for focus, palette and bindings for resizing, equalize, zoom and swap |
| `activate_key_table`, `activate_key_table_once` | `table:name` and `once:name`. Esc cancels a prefix or pops one table. Use `leave_all` to return to the main table. |
| `copy_url_to_clipboard`, `write_selection_file`, `scroll_to_selection` | Copy link under pointer, Export selection, Scroll to selection |
| `toggle_background_opacity`, `toggle_window_decorations` | Both in the palette. Compositor support varies. |
| `toggle_tab_overview`, `prompt_tab_title` | Ctrl Shift G for paginated live thumbnails with search. Ctrl Shift B for a list. Ctrl Shift R to rename. |
| `move_tab_to_new_window`, `goto_window`, `close_all_windows` | Ctrl Shift M, Switch window and Close all windows. The last action always asks for confirmation. |
| `prompt_surface_title`, `prompt_window_title`, `set_tab_title` | Rename pane, Rename window and the set_tab_title binding. Custom names are saved with the layout. |
| `csi`, `esc`, `text`, `set_font_size`, `scroll_page_fractional` | Argument-based commands under [bindings](GUIDE.md#configuration). Syntax and ranges differ. |
| `cursor_key`, `open_config` | Mode-aware cursor sequences and Open configuration file via xdg-open |
| `inspector` | Ctrl Shift I shows terminal state, cell data and graphics memory. No VT event trace or key event capture. |
| `toggle_quick_terminal` | Ctrl Shift F12 or `--quick-terminal`. Requires layer shell v4+ on Wayland. X11 placement depends on the window manager. |
| `show_gtk_inspector`, `show_on_screen_keyboard` | Ember uses winit. There is no GTK inspector or dedicated action to request an on-screen keyboard. |

The [action reference](https://ghostty.org/docs/config/keybind/reference) describes platform restrictions. This Linux comparison excludes macOS-only actions including float on top, secure input, visibility, undo, redo and updates. A list of names alone includes functionality for other platforms.

Ember offers the four [image fits](https://ghostty.org/docs/config/reference#background-image) with nine positions and optional repeat. A zero timeout selects indefinite [key sequence](https://ghostty.org/docs/config/keybind/sequence) waiting. The default here is two seconds. Ember has its own TOML format. For graphics behavior see the [DEC pocket guide](https://vt100.net/dec/ek-vt3xx-hr-002.pdf#page=105) and [xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html).

## Guardrails and test limits

- Up to 16 windows per instance, 64 panes per window, 256 image placements per screen, 128 retained images per screen. A viewport resolves up to 2,048 horizontal placeholder spans per pane before merging adjacent rows. Each inline raster is limited to 4,194,304 pixels and 4096 pixels per axis.
- The per-screen pixel budget is 32 MiB including animation frames. Each image holds at most 256 frames. The process tracks up to 128 MiB of retained decoded CPU pixel data and 64 MiB of incomplete Kitty uploads. A single upload accepts at most 16 MiB of decoded payload. These limits exclude PNG scratch memory, Sixel protocol buffers, Vulkan textures and driver allocations.
- Each Kitty escape sequence is capped at 8192 bytes and each Sixel sequence at 4 MiB. Over-limit images can be rejected or evicted. Decoders run on the PTY worker while holding the terminal lock. Large images can briefly delay interaction in that pane.
- Accessibility exports up to 512 KiB of visible terminal text per window. It can truncate earlier to reserve room for large clusters on the next line. Off-screen history and block selections are omitted.
- Background images use a separate loader and GPU cache. Local regular files are limited to 32 MiB, 8,192 pixels per axis and 9,437,184 pixels overall, subject to device limits. Retained wallpaper textures share a nominal 128 MiB budget. Temporary and driver allocations add to this.
- Session files have a 512 KiB limit and validated split trees. Use trusted configuration files. Setting the default shell to a program with arguments will run that program for new and restored panes.
- Closing a pane sends a hangup and releases its PTY. A program ignoring hangup can continue running. One shared worker collects outstanding children on exit. The renderer caps a frame at 1,048,576 instances.
- The test runs covered one machine, two display backends and emulated AArch64 scanning. Remaining release work includes long-running memory and latency tests, IME and keyboard layout testing, nested multiplexer tests beyond one tmux server and validation on more Wayland compositors and ARM hardware.

## Reproduce

Run these commands from a release build on a Linux desktop. The driver check starts fresh windows and validates 153 Unicode replies and a set of device, Sixel and Kitty protocol exchanges. Pass `--icd /absolute/path/to/driver.json` to choose a trusted local Vulkan driver for the test process. The two isolated tests require xvfb-run. The accessibility check also needs AT-SPI, PyGObject, gdbus and dbus-run-session. The animation check requires Pillow with XCB capture.

```sh
python3 tools/driver-check.py target/release/ember --backend wayland
python3 tools/driver-check.py target/release/ember --backend x11
python3 tools/accessibility-check.py target/release/ember
python3 tools/animation-check.py target/release/ember
target/release/ember --no-config -e python3 -I "$PWD/tools/animation-stress.py" "$PWD/animation-run.log"
```

The stress test needs a fresh log path. Columns give the cycle number, resident memory in KiB after deletion and the open descriptor count. A successful run ends with `ok`.

See [build and controls](GUIDE.md), [performance measurements](BENCHMARKS.md), [device checks](tools/device-check.py), [image stress](tools/image-stress.py), [geometry checks](tools/geometry-check.py), [the window test](tools/window-check.py), [the desktop theme test](tools/portal-check.py), [the quick terminal test](tools/quick-check.py), [the notification test](tools/notification-check.py) and [the visual demo](graphics-demo.py). The feature list and bounded checks support evaluation. They do not establish production readiness or complete Ghostty equivalence.
