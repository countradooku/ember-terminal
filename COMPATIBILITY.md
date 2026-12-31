# Linux compatibility report · Ember 0.11.0

For Macs see [Ember on macOS](MACOS.md).

This release was tested on Fedora 45 KDE, x86-64, two AMD GPUs with RADV, and Mesa lavapipe and SwiftShader software drivers on both display backends. The reference is Ghostty 1.4.0 for Linux. The [Ghostty feature overview](https://ghostty.org/docs/features), [key action reference](https://ghostty.org/docs/config/keybind/reference) and [shell integration guide](https://ghostty.org/docs/features/shell-integration) informed this checklist. The comparison covers practical workflows and selected protocol behaviors. It is not a full conformance test.

| Area | Available in Ember | Known gaps and verification limits |
|---|---|---|
| Desktop | Native Wayland, X11, Vulkan, DPI scaling, fullscreen, horizontal and vertical tabs, auto-hide, hover focus, program icons, windows, four split directions, resizing, window controls, live pane or tab moves, merging, terminal inspector and search | Window commands are instance-local. Wayland focus requests depend on compositor policy. |
| Shells | Installed shell discovery, local directory inheritance, profiles, OSC 133 prompt navigation, optional automatic Bash and Zsh hooks, output selection, prompt styling and command completion alerts | Shells launched with arguments need manual hooks. No SSH terminfo installation. Prompt marks follow primary grid reflow. Applications can emit misleading markers. |
| Keyboard | Kitty keyboard events, plain, mixed, HTML and VT clipboard formats, primary selection, Vi selection, action palette, physical keys, prefix replay, nested sticky and one-shot key tables, conditional bindings, key forwarding, [portal shortcuts](GUIDE.md#global-shortcuts), read-only panes and close protection | Global registration covers eight actions and requires a portal. No compositor-specific hotkey protocol or all-pane broadcast. Modal tables can consume unmatched keys. User bindings and Kitty release events have only limited layout coverage. |
| Appearance | Searchable presets, custom colors, OpenType tags, operator ligatures, opacity, per-pane wallpaper, blink and glide, font and spacing controls, mode 2031 reports, light and dark presets via the XDG Settings portal | Window chrome stays dark. Compositor blur can be requested but the effect was unavailable for verification on this desktop. Background files support PNG and JPEG. |
| Text | Grapheme mode 2027, presentation selectors, COLRv1 emoji, CJK and Hangul, joined words through color and selection changes, optional [bidirectional paragraphs](GUIDE.md#reading-mixed-text) | Limited visible paragraph context. Font weight and script changes can break shaping. Font fallback, unusual clusters and complex gradients need broader testing. |
| Accessibility | AT-SPI terminal text and caret, linear selection changes, RTL character positions, tab and pane focus, Settings actions, editable search fields with caret and selection, command activation, image dimensions | Tested with an automated AT-SPI client. Orca and braille workflows, complex edits and image content descriptions remain open. |
| Images | Streaming Kitty transfers, opt-in [local transfers](GUIDE.md#image-transfers), indexed colors, frame edits, animation control and composition, Unicode placeholders, parent-relative images, Sixel, alpha blending, pane clipping, screen swaps, scrolling, image query responses and deletion | Local file and shared-memory modes have directory, name and permission restrictions. Indexed images are static. Playback uses full in-memory frames and can slow down under load. Feature queries cover selected keys. Spatial deletion resolves grid parents but cannot resolve children anchored to virtual placeholders during parsing. Sixel supports non-square pixels, modes 80, 1070 and 8452, register count and geometry changes, and partial erasure with up to 128 retained regions per placement. Highly fragmented images can be discarded. |
| Application hints | OSC 9 progress, opt-in OSC 9 and 777 alerts, opt-in OSC 7 inheritance | Alert clicks need desktop action support. Rate and lifetime limits apply. Local directory URLs are hints and do not authenticate the sender. |
| Lifecycle | Manual window and group snapshots, opt-in automatic restoration, held commands | Restores layouts, labels and local directories. Restores normal size, zoom and requested window modes. Placement is best effort on X11 and up to the compositor on Wayland. A crash can lose changes since the latest checkpoint. Active programs require a separate multiplexer for persistence. |
| Packaging | Executable, Cargo lockfile, source, Makefile, desktop entry, icon, release checks, benchmarks and notices | No signed distro packages or updater. No Intel, NVIDIA or physical ARM GPU test yet. |

## Action comparison

The [full comparison](docs/actions.md) includes all 88 names reported by Ghostty 1.4.0. There are 72 mapped operations, eight partial matches, seven platform-specific entries and one intentionally omitted developer crash trigger. Ember lists 92 palette commands. Neither list measures feature parity. The [automated check](tools/action-check.py) compares the reference inventory and validates 80 example bindings. It cannot establish identical behavior.

The biggest differences in these actions involve clipboard formats, file lifetimes and the terminal inspector. The inspector records up to 256 control records with limited parameters and no raw key capture. The keyboard request was checked with a private KWin service double. Actual on-screen keyboard behavior on KDE and GNOME remains unverified.

Ember offers the four [image fits](https://ghostty.org/docs/config/reference#background-image) with nine positions and optional repeat. A zero timeout selects indefinite [key sequence](https://ghostty.org/docs/config/keybind/sequence) waiting. The default here is two seconds. Ember has its own TOML format. For graphics behavior see the [DEC pocket guide](https://vt100.net/dec/ek-vt3xx-hr-002.pdf#page=105) and [xterm control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html).

The [desktop test](tools/desktop-check.py) uses a private D-Bus service and Xvfb. It exercises partial approval, reassignment, denied registration after reload, stale-session filtering, notification clicks, dismissal and actual input to the selected PTY. It does not test a real permission prompt or a compositor granting focus. Wayland presentation uses an activation token when supplied by the desktop. A request without a token may only signal urgency.

## Kitty client comparison

The [protocol comparison](tools/kitty-compare.py) used the Fedora builds of Ghostty 1.4.0 and kitten 0.48.2 under Xvfb. It ran the same child in both terminals. A primary device attributes request delimited each response, including successful playback controls that needed no response.

| Probe | Ghostty 1.4.0 | Ember 0.11.0 |
|---|---|---|
| icat transfer detection | stream | stream by default, memory when explicitly enabled |
| RGB and RGBA queries | OK | OK |
| Indexed 8-bit and 16-bit queries | Unsupported format | OK |
| Feature query for frame editing and overwrite | Dimensions required | Reports both keys |
| One 64 KiB Base64 payload and subsequent placement | OK | OK |
| Add and edit frame 2 | OK with frame number | OK with frame number |
| Seek, compose, missing image | Silent success, OK, ENOENT | Silent success, OK, ENOENT |

The [real client test](tools/transport-check.py) checks that IDs sent by icat can be placed again. It samples animated GIF colors on a private display and checks that playback leaves no unexpected replies in the PTY. It also checks live palette changes and transparent indices, offset reads, an animation frame from a file, a compressed shared object, disposable transfer cleanup, and refusal of a FIFO and paths outside the configured directory. The dedicated folder and temporary transfer options are independent. Terminal output cannot authenticate its own origin.

## Guardrails and test limits

- Up to 16 windows per instance, 64 panes per window, 256 image placements per screen, 128 retained images per screen. A viewport resolves up to 2,048 horizontal placeholder spans per pane before merging adjacent rows. Each inline raster is limited to 4,194,304 pixels and 4096 pixels per axis.
- The per-screen pixel budget defaults to 32 MiB including animation frames. It can be adjusted from 0 to 96 MiB. Each image holds at most 256 frames. The process tracks up to 128 MiB of retained decoded CPU pixel data and 64 MiB of incomplete Kitty uploads. A single upload accepts at most 16 MiB of decoded payload. These limits exclude PNG scratch memory, Sixel protocol buffers, Vulkan textures and driver allocations.
- Kitty headers must fit within 8 KiB. Large direct uploads are decoded in pieces. Sixel sequences are limited to 4 MiB. Over-limit images can be rejected or evicted. Decoders run on the PTY worker while holding the terminal lock. Large images can briefly delay interaction in that pane.
- Accessibility exports up to 512 KiB of visible terminal text per window with a 16,384-node threshold for text runs. It can truncate earlier to reserve room for large clusters on the next line. Off-screen history and block selections are omitted.
- Background images use a separate loader and GPU cache. Local regular files are limited to 32 MiB, 8,192 pixels per axis and 9,437,184 pixels overall, subject to device limits. Retained wallpaper textures share a nominal 128 MiB budget. Temporary and driver allocations add to this.
- Session files have a 512 KiB limit and validated split trees. Use trusted configuration files. Setting the default shell to a program with arguments will run that program for new and restored panes.
- Closing a pane sends a hangup and releases its PTY. A program ignoring hangup can continue running. One shared worker collects outstanding children on exit. The renderer caps a frame at 1,048,576 instances.
- The test runs covered one machine, two display backends and emulated AArch64 scanning. Remaining release work includes long-running memory and latency tests, IME and keyboard layout testing, nested multiplexer tests beyond one tmux server and validation on more Wayland compositors and ARM hardware.

## Reproduce

Run these commands from a release build on a Linux desktop. The driver check starts fresh windows and validates 153 Unicode replies and a set of device, Sixel and Kitty protocol exchanges. Pass `--icd /absolute/path/to/driver.json` to choose a trusted local Vulkan driver for the test process. The two isolated tests require xvfb-run. The accessibility check also needs AT-SPI, PyGObject, gdbus and dbus-run-session. The animation check requires Pillow with XCB capture.

```sh
python3 tools/action-check.py --ghostty ghostty --ember target/release/ember
python3 -IB tools/desktop-check.py target/release/ember
python3 -IB tools/transport-check.py target/release/ember "$(command -v kitten)"
python3 -IB tools/kitty-compare.py target/release/ember ghostty kitten
python3 -IB tools/clipboard-check.py target/release/ember
python3 -IB tools/clipboard-check.py target/release/ember "$HOME/.local/bin/zsh"
python3 tools/driver-check.py target/release/ember --backend wayland
python3 tools/driver-check.py target/release/ember --backend x11
python3 tools/accessibility-check.py target/release/ember
python3 tools/animation-check.py target/release/ember
python3 -IB tools/layout-check.py target/release/ember
target/release/ember --no-config -e python3 -I "$PWD/tools/animation-stress.py" "$PWD/animation-run.log"
```

The [transport checks](tools/transport-check.py) use Xvfb, Pillow and /dev/shm. Omit the client argument to run just the protocol fixtures and palette checks. The [comparison](tools/kitty-compare.py) runs ordinary windows with temporary configurations and needs both terminals and the kitten executable. The desktop and clipboard checks need Xvfb, xprop, PyGObject, GTK 3 and dbus-run-session. Supply the actual path to a shell when testing its command markers. The private layout check needs Hack, Pillow with XCB support, libXtst and the clipboard test dependencies. On a composited X11 desktop use `python3 -IB tools/layout-check.py --x11 target/release/ember` to sample only the test window with ImageMagick and Xlib. That mode skips the mouse test. The tests assume 1× scaling. For a multi-GPU Mesa system see [DRI_PRIME](https://docs.mesa3d.org/envvars.html#envvar-DRI_PRIME) and pass `--expect-adapter` to the driver check to detect a fallback.

The stress test needs a fresh log path. Pass `--cycles 500` after that path for the longer test. Columns give the cycle number, resident memory in KiB after deletion and the open descriptor count. A successful run ends with `ok`.

See [build and controls](GUIDE.md), [performance measurements](BENCHMARKS.md), [device checks](tools/device-check.py), [image stress](tools/image-stress.py), [geometry checks](tools/geometry-check.py), [the window test](tools/window-check.py), [the desktop theme test](tools/portal-check.py), [the quick terminal test](tools/quick-check.py), [the notification test](tools/notification-check.py) and [the visual demo](graphics-demo.py). The feature list and bounded checks support evaluation. They do not establish production readiness or complete Ghostty equivalence.
