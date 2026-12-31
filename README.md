<p align="center">
  <img src="docs/images/hioke.svg" width="100%" alt="Hioke — a terminal built with Rust, Vulkan and Metal">
</p>

<p align="center"><strong>A GPU-accelerated terminal for Linux and macOS.</strong><br>
Split your workspace, preview images in the shell, and reopen your layout tomorrow.</p>

<p align="center">
  <a href="https://countradooku.github.io/hioke/">Website &amp; docs</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#gallery">Gallery</a> ·
  <a href="GUIDE.md">User guide</a> ·
  <a href="MACOS.md">macOS</a> ·
  <a href="config.example.toml">Configuration</a> ·
  <a href="BENCHMARKS.md">Benchmarks</a> ·
  <a href="COMPATIBILITY.md">Compatibility</a>
</p>

![A recording of Hioke showing Kitty and Sixel graphics, navigating live tabs, running a report beside Rust source and previewing Catppuccin Mocha](docs/images/tour.gif)

<p align="center"><sub>12.6-second recording of Hioke 0.11.0 on Linux · <a href="docs/images/graphics.png">Still image</a> · <a href="graphics-demo.py">Run the graphics demo</a></sub></p>

**New in 0.11** · [Large image streams and local transfers](GUIDE.md#image-transfers) · [Live indexed colors](GUIDE.md#image-transfers) · [Real Kitty client comparison](COMPATIBILITY.md#kitty-client-comparison)

**Desktop** · [Global shortcuts](GUIDE.md#global-shortcuts) · [Click an alert to return to its pane](GUIDE.md#progress-alerts-and-working-directories) · [Accessible field editing](GUIDE.md#accessibility) · [Conditional shortcuts](GUIDE.md#configuration)

**Rendering** · [Bidirectional text](GUIDE.md#reading-mixed-text) · [Kitty layers and Sixel erasure](GUIDE.md#graphics) · [Eight Vulkan and display combinations tested](BENCHMARKS.md#driver-matrix)

**Workspace tools** · [Copy colors and styles](GUIDE.md#copy-and-export) · [Get notified when a command finishes](GUIDE.md#command-completion) · [Inspect VT events](GUIDE.md#live-windows-and-inspector) · [Compare all 88 Ghostty actions](docs/actions.md)

**Also tested** · [Complex scripts and color emoji](GUIDE.md#unicode-and-fonts) · [Linux accessibility API](GUIDE.md#accessibility) · [Animated Kitty graphics](GUIDE.md#graphics)

## Quick start

Hioke (火桶, *hi-o-ke*) takes its name from a [Japanese charcoal brazier](https://kotobank.jp/word/%E7%81%AB%E6%A1%B6-118972). The project was previously called Ember. [Upgrading an existing installation](GUIDE.md#upgrading-from-ember)

**On a Mac**, run `make install` to build Hioke.app with Metal rendering and copy it to /Applications. See [Hioke on macOS](MACOS.md) for shortcuts and differences.

**On Linux**, build with a recent stable Rust toolchain, Cargo, a C compiler and a linker. To open a window you’ll need a Vulkan driver and loader, Wayland or X11, libxkbcommon and a monospace font. Hioke prefers Hack.

```sh
git clone https://github.com/countradooku/hioke.git
cd hioke
cargo build --release --locked
./target/release/hioke
```

Open **Settings** with <kbd>Ctrl</kbd> + <kbd>,</kbd> on Linux or <kbd>Cmd</kbd> + <kbd>,</kbd> on macOS. Type `mocha` on the Theme row to preview a palette. Under **Terminal**, choose a shell. Under **Workspace**, try vertical tabs and enable session restore. Click **Save** to keep your changes.

<details>
<summary><strong>Install for your account or test a separate configuration</strong></summary>

After building, install the executable, launcher, icon and documentation with the following command. This can overwrite a previous installation under the same prefix.

```sh
make install PREFIX="$HOME/.local"
```

Make sure `$HOME/.local/bin` is on your desktop session’s PATH. To try the example without installing Hioke, run these from the repository root.

```sh
./target/release/hioke --config config.example.toml --check-config
./target/release/hioke --config config.example.toml --grid 120x36
./target/release/hioke --list-shells
```

The normal configuration lives in `$XDG_CONFIG_HOME/hioke/config.toml`, usually `~/.config/hioke/config.toml`. Settings saves to the selected file. Use a copy of the example if you plan to edit it. [Existing Ember settings and sessions](GUIDE.md#upgrading-from-ember) are supported.

</details>

## Gallery

| [Find a running tab](docs/images/overview.png) | [Preview a theme](docs/images/mocha.png) |
|:---:|:---:|
| [![Live thumbnail overview with a filter and three tabs](docs/images/overview.png)](docs/images/overview.png) | [![Appearance editor with a live Catppuccin Mocha sample](docs/images/mocha.png)](docs/images/mocha.png) |
| **[Inspect a pane](docs/images/inspector.png)** | **[Set a background](docs/images/wallpaper.png)** |
| [![Terminal inspector with cell colors and graphics usage](docs/images/inspector.png)](docs/images/inspector.png) | [![A dim landscape behind a shell listing Hioke crates](docs/images/wallpaper.png)](docs/images/wallpaper.png) |

<details>
<summary><strong>See color emoji, joined letters and cell alignment</strong></summary>

![Mixed-direction text with Arabic letters joined across color changes](docs/images/bidi.png)

Enable **Appearance → Bidirectional text** and run `python3 tools/bidi-demo.py`. Try dragging across Hebrew or Arabic text. Copied text keeps the original character order.

![Hioke displaying emoji sequences, composed Korean syllables, accented letters and multiple scripts in a terminal grid](docs/images/unicode.png)

Run `python3 tools/unicode-demo.py` in a fresh pane. Fonts and fallback coverage depend on your system.

</details>

<details>
<summary><strong>Follow control sequences in the VT inspector</strong></summary>

![Hioke inspector listing color changes and shell markers alongside sample output](docs/images/vt-events.png)

This sample build transcript shows how a shell and a program set colors and mark command boundaries. Press **Ctrl Shift I** and choose **VT events**. Pause the list to inspect a sequence or clear it before the next command.

</details>

### Work across panes and windows

- **Find your place.** Use horizontal or vertical tabs, foreground program icons, live thumbnails and search. Hide the tab bar when only one tab is open.
- **Move a running shell.** Split in four directions, drag a divider, zoom a pane or move it to a new window. The process and its scrollback travel with it.
- **Reopen a project.** Save a single window or a group of windows. [Session restoration](GUIDE.md#sessions) remembers directories, labels, splits and zoom. Each pane opens a fresh shell. Commands and terminal history stay out of the snapshot.
- **Keep a shell nearby.** Bind `hioke --quick-terminal` to a desktop shortcut. The [quick terminal](GUIDE.md#quick-terminal) keeps processes alive while hidden. Wayland requires layer shell v4 or newer for this feature.

### See images in your shell

Kitty graphics lets a program send a picture once and display it again by ID. Sixel draws an image in strips six pixels high. Hioke renders both through Vulkan or Metal. Try these from the repo in a fresh pane at least 84 columns wide and 24 rows tall. Each demo clears the visible screen.

```sh
python3 graphics-demo.py
python3 graphics-demo.py --virtual
python3 tools/animation-demo.py
```

The second demo puts live text inside an image using [Unicode placeholders](GUIDE.md#graphics). The third plays a repeating animation, holds a frame and copies pixels between frames. With Kitty’s client installed, try `kitten icat docs/images/graphics.png`. Streaming works by default. [Local transfers](GUIDE.md#image-transfers) require explicit opt-in for trusted sessions.

## Keyboard shortcuts

Macs also have [Command shortcuts](MACOS.md#shortcuts), such as Cmd T and Cmd D.

| Action | Shortcut |
|---|---|
| Open the command palette | <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>P</kbd> |
| Open settings | <kbd>Ctrl</kbd> + <kbd>,</kbd> |
| New tab or window | Ctrl Shift T / N |
| Split right or below | Ctrl Shift D / E |
| Focus a neighboring pane | Ctrl Alt + arrow |
| Zoom the active pane | Ctrl Shift Z |
| Search history | Ctrl Shift F |
| Show live tabs | Ctrl Shift G |
| Save or restore a window’s tabs | Ctrl Shift S / Y |

[All controls](GUIDE.md#controls) · [Key sequences and tables](GUIDE.md#configuration) · [Shell integration](GUIDE.md#shell-integration) · [Example settings](config.example.toml)

## Performance

Hioke batches printable runs, coalesces PTY notifications and shares a GPU device between windows. Its [SIMD scanner](crates/scan/src/lib.rs) uses SSE2, AVX2, AVX-512BW and VL paths on supported x86-64 CPUs, and NEON on AArch64. Use `--no-default-features` to disable the custom text scanner. Kitty image decoding uses [base64-simd](https://crates.io/crates/base64-simd) with runtime dispatch in both builds.

**Measured PTY throughput** on a Ryzen 9 7950X and Radeon RX 7900 XTX running Fedora 45 KDE Wayland. Each row pools 14 timed samples per terminal in a 120 × 36 grid. Higher is faster. These measurements predate the rename and macOS port.

| Input | Hioke 0.11.0 | Ghostty 1.4.0 | Difference |
|---|---:|---:|---:|
| ASCII | 157.41 MiB/s | 137.07 MiB/s | +14.8% |
| ANSI colors | 126.55 MiB/s | 103.78 MiB/s | +21.9% |
| Mixed Unicode | 152.63 MiB/s | 142.19 MiB/s | +7.3% |

Hioke led in both rounds on this machine. The timer stops when the terminal answers a cursor query. A frame can reach the display later. Interactive latency, frame pacing and other hardware need separate testing. [Methodology and raw results](BENCHMARKS.md) · [Benchmark script](bench.py)

## Project status

**0.11.0 is a testing release.** The Linux workspace passed 113 release tests with default features and 113 with the portable parser. The macOS workspace passed cross-target checks for Apple silicon and Intel. Vulkan checks covered two AMD GPUs and two software drivers under Wayland and X11. Further work includes paragraphs spanning multiple viewports, real screen-reader workflows, long-running memory tests and additional GPU vendors. See the [Linux compatibility report](COMPATIBILITY.md) for differences from Ghostty and the limits of the memory checks.

Developers can start with the [workspace map and test commands](GUIDE.md#development). Original Hioke code uses the [MIT license](LICENSE). The project adapts parts of Alacritty, VTE and winit. See [origins and licenses](GUIDE.md#origins-and-licenses), [theme credits](THEMES.txt) and [third-party notices](THIRD-PARTY.txt).
