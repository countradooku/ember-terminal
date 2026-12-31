# Hioke 0.11.0 · User guide

A terminal for Linux and macOS. Hioke uses Rust, wgpu with Vulkan on Linux and Metal on macOS, pseudo-terminals, and an adapted Alacritty terminal engine. Each split has its own process and scrollback. Press **Ctrl+,** for settings and **Ctrl Shift P** to discover commands.

![Hioke with four live programs and vertical tabs](docs/images/vertical-tabs.png)

This guide describes Linux. Most of it applies to both. [Hioke on macOS](MACOS.md) covers installation, Command shortcuts and differences.

## Run

Hioke was tested on Fedora 45 for x86-64 Linux. You need a graphical desktop, a Vulkan loader and compatible driver, libxkbcommon, desktop fonts, and Wayland or X11 libraries. Hack is the preferred font. Other system monospace fonts work too. Link opening uses xdg-open. Rebuild from source if your system has an older glibc.

From this directory with a recent stable Rust toolchain, Cargo, a C compiler and linker installed, run

```sh
cargo build --release --locked
./target/release/hioke
./target/release/hioke --grid 120x36 -d /tmp -e /bin/bash -l
./target/release/hioke --config config.example.toml
```

The optional Makefile installs an executable, [desktop launcher](packaging/hioke.desktop), icon and notices. After building, `make install PREFIX="$HOME/.local"` installs for your account if you choose to do so. The launcher expects `hioke` in the desktop session's PATH. The install step can overwrite an existing Hioke installation. Use `DESTDIR` to stage a package.

Use `--title "Build"` for a fixed initial window title and `--class hioke-build` for the Wayland app ID or X11 class. Use `--hold` or `--wait-after-command` to leave the first pane open when its command exits. Enter dismisses it. For example, `hioke --hold --working-directory=/tmp -e ls -l`. Exit status is shown when available. Put all terminal options before `-e`.

Hioke uses the default shell unless given a command. An explicit command applies only to the initial pane. Exiting the shell closes its pane. An empty tab closes automatically. The application exits when its last window closes. The terminal advertises xterm-256color and truecolor. New tabs and splits try to inherit the active shell's local working directory through /proc.

In a Wayland session the same binary runs natively. To verify it with X11 unavailable, try `env -u DISPLAY ./target/release/hioke`. This also removes DISPLAY from child programs. For normal use, leave both variables intact.

### Upgrading from Ember

The command is now `hioke`. Update shell aliases, desktop shortcuts and window rules that used `ember`. Existing checkouts can switch with `git remote set-url origin https://github.com/countradooku/hioke.git`. On macOS, use `Hioke.app` and check notification permissions for the new bundle.

For a new installation, settings live in `~/.config/hioke/config.toml` and sessions in `~/.local/state/hioke/`. Hioke respects XDG_CONFIG_HOME and XDG_STATE_HOME. If the new configuration file is absent, Hioke continues to use and save an existing `ember/config.toml` in the same config root. If the new state directory is absent and the old one contains a snapshot, Hioke uses the original `ember` state directory, including its autosave lock. No files are moved automatically.

To switch locations, close both apps and back up your data first. Move the old config and state folders to their new names only if the destination directories do not exist. Otherwise merge your changes manually. The built-in theme is called Hioke. Old light and dark overrides named Ember still select it.

## Settings

Open **Settings** with **Ctrl+,**, the gear at the top right or the command palette. Click a control or use Tab to switch sections, Up and Down to select a row and Left and Right to adjust it. The sample updates while you edit. **Save** or **Ctrl+S** applies the changes to this instance’s windows and writes the configuration atomically. **Cancel** or **Esc** discards the draft. Esc first clears a theme filter or unfinished color input. **Defaults** resets the draft and keeps custom profiles.

- **Appearance** offers 825 palette entries, installed monospace fonts, font size, line height, padding, cursor shape and blinking. Type a name on the Theme row, for example `mocha`. Left and Right cycle matches. Enter clears the filter. Selecting a theme replaces custom palette colors. Enable Ligatures to shape short programming operators together. Cursor glide defaults to 90 ms and animates the visible cursor when you type, press Enter or navigate. Adjust the duration to replay it in the preview. Choose Off for immediate jumps.
- **Colors** lets you type six hex digits for the background, foreground, accent and selection. Click any ANSI swatch to edit it. Selecting a preset replaces custom colors. Opacity adjusts the default background in 5% steps. Text, tab controls and explicit cell colors stay opaque. Transparency needs compositor support and a Vulkan surface that offers premultiplied alpha.
- **Terminal** sets the default shell for future tabs and panes, history, wheel speed, copy on selection, OSC 52 writes, confirmation when closing a window with multiple sessions and optional shell integration. Current processes keep running. Reducing the history limit can discard older rows on Save.
- **Workspace** includes vertical tabs, automatic session restore, inline images and program icons. The sidebar moves back to the top in narrow windows. Icons are drawn by Hioke. They follow the foreground process group of the active pane in each tab using Linux /proc. No additional icon fonts are needed. Short jobs may finish between checks. A command running in the shell’s own process group can retain the shell icon. Under a multiplexer or SSH the local client can remain the foreground program.
- **Background** lets you drop a PNG or JPEG onto Settings, or paste its absolute path with Ctrl+V. Try Cover at 25% for a subtle image. Choose from four fits, nine anchors, tiling and an image intensity relative to the window opacity. Values above 100% can make the picture more opaque in translucent windows. Delete removes it. To generate the [sample landscape](docs/images/wallpaper.png), run `python3 graphics-demo.py --png landscape.png` in a writable directory and drop the file onto Settings. Reload with Ctrl Shift L after changing an image on disk.
- **Behavior** controls which side of a closing tab receives focus, where a new tab appears, and whether the bar stays visible, appears only with multiple tabs, or stays hidden. Ctrl Shift G works in all three modes. Choose whether panes focus on hover, new windows inherit zoom, windows, tabs or splits inherit directories, and copying or typing clears a selection. See the [control panel](docs/images/behavior.png).

To follow the desktop, set **Colors → Light theme** and **Dark theme** independently. Type to filter and use the arrows to preview matches. Delete resets an override. The [light](docs/images/system-light.png) and [dark](docs/images/system-dark.png) previews leave the base palette intact. With an override enabled, Hioke watches the [XDG Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html). Unknown or unavailable preferences and empty overrides use the base palette. A window with an open settings draft defers changes saved in another window until you leave the editor.

[Background settings](docs/images/bgsettings.png)

![Appearance settings with live preview](docs/images/settings.png)

[Horizontal tabs](docs/images/horizontal-tabs.png) · [Kitty and Sixel](docs/images/graphics.png) · [Split panes](docs/images/preview.png) · [Resize mode](docs/images/resize.png) · [Workspace controls](docs/images/workspace.png) · [Shell picker](docs/images/shells.png) · [Linux compatibility notes](COMPATIBILITY.md)

## Controls

| Action | Keys or gesture |
|---|---|
| Settings | Ctrl+, |
| Command palette | Ctrl Shift P or the menu at the top right |
| Save session or restore saved tabs | Ctrl Shift S or Ctrl Shift Y |
| Search open tabs | Ctrl Shift B |
| Live tab overview | Ctrl Shift G |
| Toggle quick terminal | Ctrl Shift F12 |
| Reload configuration | Ctrl Shift L |
| Earlier or later shell prompt | Ctrl Shift Up / Down with OSC 133 |
| Select command output | Ctrl triple-click inside output with OSC 133 C and D |
| New tab or window | Ctrl Shift T or Ctrl Shift N |
| Move current tab to a new window | Ctrl Shift M |
| Toggle terminal inspector | Ctrl Shift I |
| Shell profiles | Ctrl Shift O or right-click + |
| Next or previous tab | Ctrl Tab or Ctrl Shift Tab, or scroll over the bar |
| Jump to a tab | Alt 1 through Alt 9 |
| Rename | Ctrl Shift R or right-click the tab |
| Reorder | Drag a tab or press Ctrl Shift PageUp / PageDown |
| Close pane or whole tab | Ctrl Shift W or Ctrl Shift Q |
| Split right or below | Ctrl Shift D or Ctrl Shift E |
| Split left or above | Choose Split left or Split above in the palette |
| Move a divider with keys | Choose Resize split and a direction in the palette, or use a key table |
| Focus a pane | Click it, Ctrl Shift ] to cycle, or Ctrl Alt and an arrow |
| Swap neighboring panes | Ctrl Alt Shift and an arrow |
| Resize or zoom a pane | Drag its divider or press Ctrl Shift Z |
| Copy or paste | Ctrl Shift C or Ctrl Shift V |
| Select | Drag, Alt-drag for a rectangle, double-click a word, triple-click a line |
| Primary selection | Select with the mouse, middle-click to paste |
| Scroll back | Wheel, Shift PageUp / PageDown, Shift Home / End |
| Search history | Ctrl Shift F, type a regex, Enter for older, Shift Enter for newer, Esc to exit |
| Keyboard selection | Ctrl Shift Space, then h j k l or arrows, w b e for words, g / G for top / bottom, v or V to select, y to copy, Esc to exit |
| Select all or clear history | Ctrl Shift A or Ctrl Shift K |
| Open web link | Ctrl-click a visible HTTP(S) URL or OSC 8 link |
| Font size | Ctrl + / - / 0 or Ctrl-wheel |
| Fullscreen | F11 or use the palette |

Hold Shift to select or scroll locally while an application captures the mouse. Dragging a file into a shell inserts a quoted local path. Apps can request focus events, bracketed paste, synchronized updates, mouse reports and Kitty keyboard events. Search limits its initial scan to 1,000 lines while typing and searches deeper after a short pause.

The command palette includes window size reset, maximize, decorations, background opacity, mouse reporting, Last tab, Copy link under pointer, Scroll to selection, Equalize splits, Search selection, Toggle read-only pane, Copy working directory, Copy tab title, Select last command output, Reset terminal and text exports for the selection, visible screen and scrollback. A window manager may ignore some window requests. The temporary opacity toggle switches between your saved setting and opaque, or 85% if your saved setting is already opaque. Exports are created with mode 0600 under the state directory and may contain private terminal text. Read-only mode blocks user input in that pane. The running process continues.

## Tab overview

Press **Ctrl Shift G** to see [live thumbnails](docs/images/overview.png) of the tabs in this window. Filter by title, program, pane label or tab number. Use the arrows or Tab to select a preview and Enter to open it. Page Up, Page Down or the wheel switches pages. Click to open, middle-click to close or right-click to rename. Esc returns to your current tab.

Hioke draws up to six previews per page with the same Vulkan renderer as the main window. Opening the overview leaves application grids unchanged. An inactive pane can show a clipped view after the main window is resized.

## Quick terminal

Press **Ctrl Shift F12** in Hioke or use **Toggle Quick Terminal** from the desktop launcher. To invoke it from other apps, assign `hioke --quick-terminal` to a custom shortcut in your desktop settings. Use the executable’s absolute path if it is outside PATH. No global shortcut is registered automatically.

```sh
hioke --quick-terminal
hioke --quick-terminal=show
hioke --quick-terminal=hide
```

**Settings → Workspace** has a [live placement preview](docs/images/qsettings.png). Choose top, bottom, left, right or center. Size is 15–100% of the available depth, or of both dimensions for center. The default opens at the top at 40% and hides on focus loss. Finish any settings or confirmation dialog before hiding. Geometry changes take effect on the next reveal. If you saved settings in another process, use **Ctrl Shift L** in the quick terminal to reload them.

On Wayland this requires [layer shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1) version 4 or later. Focus and output choice depend on the compositor. On X11 Hioke requests a borderless, always-on-top window on the primary display. **Background blur** requests compositor blur when opacity is below 100%. The visible effect depends on desktop support.

A separate process owns the quick terminal for each user, display and application class. A private XDG_RUNTIME_DIR is required. Later launches send only show, hide or toggle. Startup commands and directories apply to a new owner only. Use a distinct `--class` for another independent panel. The quick terminal uses the Workspace size setting instead of `--grid`.

Hiding releases the window and renderer while keeping tabs, split panes, processes, history and image data in memory. Hidden panes cannot access the clipboard. Exit the last shell to end the panel, including while hidden. Automatic session restoration applies to ordinary instances. Save manually while visible to take a layout snapshot.

## Global shortcuts

To use Hioke shortcuts while another application has focus, add this optional table to your config and press **Ctrl Shift L** in an ordinary Hioke window. The desktop can prompt for approval and let you change the keys. Leave the table empty to disable registration.

```toml
[global_shortcuts]
toggle_quick_terminal = "LOGO+grave"
new_window = "CTRL+ALT+Return"
activate = "LOGO+F10"
```

Hioke uses the [GlobalShortcuts portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html). Use XKB key names with uppercase modifiers such as CTRL, ALT, SHIFT and LOGO. Bind a single chord to each of the actions above or to `new_tab`, `previous_tab`, `next_tab`, `command_palette` or `settings`. The desktop decides which triggers are granted. A modal dialog or Settings stays open when a tab switch arrives.

One ordinary Hioke process owns registration per session bus. Other configured instances wait for ownership. Keep an ordinary window running, or use the desktop launcher shortcut described under [Quick terminal](#quick-terminal). The panel process alone does not register shortcuts. If the desktop denies the request, local bindings still work. Change the table and reload or restart to request registration again.

## Progress, alerts and working directories

Programs can use [OSC 9 progress reports](https://ghostty.org/docs/vt/osc/conemu) to show [progress in tabs and panes](docs/images/progress.png). Stale values expire after 15 seconds. Try this in Bash or Zsh.

```sh
printf '\033]9;4;1;65\007'
sleep 2
printf '\033]9;4;0\007'
```

Two optional permissions under **Settings → Terminal** default to off. These apply to terminal output, including text from remote hosts.

- **Desktop alerts** allows OSC 9 and OSC 777 messages through the [desktop notification service](https://specifications.freedesktop.org/notification/latest/protocol.html). Hioke escapes markup, limits text length and sends at most one alert per second. When the service supports actions, clicking an alert requests focus for its original pane. This also applies to [command completion](#command-completion) alerts. A click can reveal a hidden panel. It cannot run commands. Hioke remembers up to 64 destinations for ten minutes and forgets a destination on use or dismissal. Closed panes are ignored. Finish an open dialog before switching panes.
- **Trust OSC 7** lets output suggest a local directory for new panes and saved sessions. Only UTF-8 file URLs with an empty host, localhost or the local hostname are accepted. A remote process can print a local-looking URL. Leave this off for untrusted output.

## Live windows and inspector

Press **Ctrl Shift M** to detach a tab with all its splits. **Ctrl Shift P** offers Move pane to new tab, Move pane to new window, Move tab to window, Move pane to window, Switch window, Next window, Previous window and Merge all windows. A moved pane keeps its running process, selection and scrollback. Compare the same process [after detaching](docs/images/detached.png) and [after merging](docs/images/merged.png). Separate launches are independent. A compositor can decline a focus request, particularly on Wayland. Choose **Rename window** or **Rename pane** to set a custom name. A custom tab label takes precedence over the current pane name. Clear a name to restore automatic labeling.

Press **Ctrl Shift I** to inspect the active pane. Hover over text to see its cell position, Unicode code point, attributes and colors. Scroll inside the inspector to see terminal modes. The panel resizes the terminal and needs at least 59 available columns beside any tab sidebar. It reports PTY output bytes and retained decoded image data. GPU memory is excluded.

Switch to **VT events** or run **Inspect VT events** from the palette to start recording controls in this pane. The panel groups repeats, keeps up to 256 records and offers Pause and Clear. Switch back to Cells or close the inspector to stop the trace. Records include control types, final bytes and limited numeric parameters. The trace omits typed keys, ordinary text, and the contents of strings such as clipboard transfers and images.

![VT events captured from a sample build transcript in Hioke](docs/images/vt-events.png)

## Sessions

Use **Ctrl Shift S** to save this window to `saved.toml`. **Ctrl Shift Y** adds its saved tabs to the current window without replacing open processes. In the command palette, **Save all windows** writes `windows.toml` and **Restore saved windows** opens extra windows alongside the current ones.

Enable **Workspace → Restore session** for a separate automatic snapshot in `last.toml`. The first regular instance owns autosave, guarded by a file lock. It includes windows created with Ctrl Shift N. Layout changes are saved after a short delay and directory changes are checked every ten seconds. Choose **Close all windows** and confirm to save the group before exiting. Closing one of several windows removes it from the next automatic snapshot. Closing the final window saves its layout.

The state directory is `$XDG_STATE_HOME/hioke` or `~/.local/state/hioke`. The private, unencrypted TOML snapshots record split trees, ratios, zoom, active panes and tabs, custom names and local directories. The current configured default shell starts in each pane. Restoring into an existing window preserves that window’s name. Missing directories fall back to the launch folder. Newly restored windows request the saved logical size, zoom, fullscreen and maximized state. On X11 Hioke also requests the saved outer position if it still lies on an available monitor. Wayland placement belongs to the compositor. Use `--grid 120x36` to override restored geometry and zoom. Appending tabs leaves the current window size alone. Process state, commands and scrollback are excluded. `--fresh`, `--hold`, `-e` and `-d` disable automatic restore and autosave for the instance. All configurations using the same state directory share the three snapshot names.

## Unicode and fonts

Hioke groups a base character and its marks into a terminal cell. A wide cluster occupies two columns. This lets a family emoji, a flag or a Korean syllable move and copy as a unit. Hioke uses up to 16 additional code points per cell. Install fonts for the scripts you use. Noto Color Emoji with COLRv1 outlines was tested here. Run `python3 tools/unicode-demo.py` in a fresh pane to [compare the results](docs/images/unicode.png).

- **Appearance → Shape words** is on by default. It shapes neighboring letters together for Arabic and several Indic and Southeast Asian scripts. Turn it off with `contextual_shaping = false` for programs that draw individual cells. Foreground, background, underlines, cursor and selection changes preserve the shaped word. Font weight, italic, concealment, script and direction changes can break a run. Runs are limited to 31 columns and 256 UTF-8 bytes.
- **Appearance → Bidirectional text** enables visual reordering with `bidi = true`. Try it for Arabic and Hebrew alongside Latin text, numbers and punctuation. The preview updates when you change either text switch. Save applies the setting to the window. It defaults to off for grid applications that already reorder their own text.
- **Terminal → Grapheme width** applies to new shells. The default `grapheme_width_method = "unicode"` counts grapheme clusters. Try `"legacy"` if an application expects per-character cursor movement. Programs can set or reset private mode 2027 and query its state. A terminal reset returns to the pane's configured default. See the [Ghostty width setting](https://ghostty.org/docs/config/reference#grapheme-width-method) for comparison.

### Reading mixed text

With bidirectional text enabled, run `python3 tools/bidi-demo.py` in a fresh pane. The demo clears that pane. Compare the three Arabic samples near the bottom. The letters stay joined across foreground and background changes.

![Mixed Hebrew, Arabic, English and CJK text in Hioke with color changes inside Arabic words](docs/images/bidi.png)

Hioke applies the [Unicode bidirectional algorithm](https://www.unicode.org/reports/tr9/) to visible terminal graphemes, taking the base direction from the paragraph. Soft wraps share direction context. The cursor, IME position, selection, links, mouse coordinates and accessibility runs use the same mapping. Clipboard and exported text keep logical order. A contiguous logical selection can cover several visual spans. Explicit direction controls can change how a command looks. Inspect unfamiliar input before running it.

The layout starts at the top visible row and works in chunks of up to 16 rows, with an earlier break after a row reaches the 16,384-cell analysis threshold. Scrolling can therefore change the context for a paragraph that is only partially visible. Paragraphs with Kitty Unicode placeholders keep their grid placement. Rectangular selections use logical columns. Prompt and command navigation continue to follow the grid.

## Accessibility

Hioke uses [AccessKit](https://docs.rs/accesskit_winit/0.34.3/accesskit_winit/) to provide Linux AT-SPI support. When desktop accessibility is enabled, a screen reader can inspect visible terminal text, caret and linear selection, focus a split, switch tabs and operate Settings. Use Ctrl+, to open Settings, Tab to change section, arrows to adjust a row, and Save to commit changes. Accessibility clients can select visible text and clear a selection, replace the contents of Find, Rename, tab filtering and command search fields, and activate visible command results. The terminal does not accept text replacement through AT-SPI. The inspector exposes controls to start, pause, resume or clear the trace.

**Editing fields** · Use Left and Right to move by grapheme, Shift to extend a selection, Home and End to jump, and Ctrl A, C, X or V to select all, copy, cut or paste. Backspace and Delete respect joined emoji and combining marks. In the tab overview, plain arrows navigate thumbnails. Hold Ctrl to move the filter caret. AT-SPI clients can set a caret or selection in these fields. A request to split a grapheme is ignored.

Hioke builds the tree on demand, with updates at most once per 60 ms while the window redraws. Scroll back to read older output. Only visible rows are included. Concealed cells become spaces. Image placeholders use an object replacement character. Terminal content, tab titles and configuration labels visible in the tree are available to accessibility clients. The tree excludes queued paste contents and raw PTY input.

The tree labels up to 256 visible inline image placements with the protocol and source dimensions. Hioke does not infer a description of their content. The [AT-SPI test](tools/accessibility-check.py) uses a separate client and a private desktop bus. Reading with Orca, braille navigation, complex selection and speech feedback during edits need further testing.

## Graphics

[Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/) lets programs send pixel images and reuse them by ID. [Sixel](https://vt100.net/dec/ek-vt3xx-hr-002.pdf#page=107) encodes vertical strips of six pixels with a palette. In a default-size Hioke window run `python3 graphics-demo.py` from this folder to compare both. It clears the visible display. For an image viewer, use a direct transfer, for example `kitten icat --transfer-mode=stream picture.png` when available. Choose **Workspace → Inline images** to turn both protocols off.

Direct Kitty uploads support RGB, RGBA, indexed color, indexed color with alpha, PNG, zlib, chunks, query replies, placement IDs, crops, cell scaling, offsets, stacking and deletion. Hioke also handles [Unicode placeholders](https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders), relative placements and selected feature queries. Virtual placements let an app represent parts of a picture as text cells, so they scroll with the surrounding text. Run `python3 graphics-demo.py --virtual` in an 84 × 24 pane to see a text cutout and a child image. With tmux the demo requires passthrough already enabled for the session.

![Hioke displaying Unicode image placeholders through tmux](docs/images/tmux.png)

For [Kitty stacking](https://sw.kovidgoyal.net/kitty/graphics-protocol/), nonnegative z values draw over text. Negative values draw behind text and above ordinary backgrounds, except values below −1,073,741,824 which draw beneath colored cells. Selection and cursor highlights remain over negative layers. Spatial deletion can follow a chain of parent placements anchored in the grid. A virtual placement has no physical origin until its placeholder text is resolved for display.

### Image transfers

**Streaming works by default.** Try `kitten icat --detect-support`, then `kitten icat picture.png`. A remote program can use `kitten icat --transfer-mode=stream picture.png`. Hioke processes large single escape sequences incrementally and also accepts explicit chunks. The transfer limit is 16 MiB after Base64 decoding. Zlib output is limited to 16 MiB too. The decoded image can contain at most 4,194,304 pixels with a maximum of 4,096 per side.

[Indexed images](https://sw.kovidgoyal.net/kitty/graphics-protocol/#indexed-color-data) use `f=8` for one palette index per pixel and `f=16` for an index and an alpha byte. They follow live theme and OSC palette changes. Indices 0 through 247 use terminal colors. The remaining entries select background, foreground, selection colors, cursor colors, link accent and foreground in that order. Use RGB or RGBA for animation.

**Workspace → Image storage** sets the decoded pixel budget separately for each primary and alternate screen. The default is 32 MiB. A smaller limit can evict images immediately upon saving. Set `image_storage_mib` from 0 through 96 in TOML for exact steps. Zero disables Kitty and Sixel. A separate 128 MiB process limit applies across all screens. Animations count every frame.

**Local transfers are off by default.** Only enable them for trusted local programs. Terminal output can come from remote connections, logs or files. While enabled, any such output can request local reads within the allowed locations and removal of matching disposable objects. Hioke cannot distinguish those requests from a local viewer. Keep the options disabled when reading untrusted content. These settings apply to all panes using the configuration.

- **Workspace → Local transfers** enables temporary files and Linux shared memory. The equivalent top-level setting is `kitty_local_transfers = true`. Test with `kitten icat --transfer-mode=memory picture.png` or `--transfer-mode=file`.
- For `t=t`, Hioke accepts a direct child of /tmp, /dev/shm or the absolute TMPDIR, named with a `kitty-tty-graphics-protocol-` or `tty-graphics-protocol-` prefix. For `t=s` it accepts such names and `icat-` names in /dev/shm with an optional leading slash. These private, single-link regular files must belong to the current user. After successful decoding Hioke checks the name against the open file and removes it. Symlinks are refused for both modes.
- For `t=f` only, set the independent top-level `kitty_image_directory` to an absolute, dedicated folder containing only images you want terminal programs to read. Leave it empty to disable. Use a local filesystem. Reads follow relative links beneath this folder without crossing mounts. The root path must be free of symlinks. Regular file transfers never remove the file.
- These local modes use Linux openat2 and /proc/self/fd. File ranges use `O` for byte offset and `S` for byte count. A failed read returns a generic error. Some clients use different names or permissions and will need streaming.

### Animation

Run `python3 tools/animation-demo.py` in a fresh pane. It sends an image, adds frames, plays them on a timer, stops on green and replaces that frame with blue. For [Kitty animation](https://sw.kovidgoyal.net/kitty/graphics-protocol/#animation), use `a=f` for new frames or rectangular edits, `a=a` for playback and seeking, and `a=c` for copies or alpha composition. Frame numbers start at 1. A successful frame upload or edit returns the frame number unless replies are suppressed. Successful animation controls are silent. Set a duration for the root frame if you want to display it during playback. New frames default to 40 ms. A negative gap skips a frame. The loading state waits at the last frame for more data.

Hioke stores complete RGBA frames in memory, even for small changes. Each image can have up to 256 frames including its root, within the shared screen and process budgets. Large animations can hit the byte limit sooner. Playback advances on redraw and skips catch-up after inactivity. This can slow playback under load.

### Sixel

Sixel supports RGB and HLS colors, repeats, transparent or solid backgrounds, raster bounds and non-square pixel ratios. Private mode 80 displays at the upper left and preserves the cursor. Mode 8452 requests cursor placement to the right. Mode 1070 selects private palettes by default. Reset it for a shared palette. [XTSMGRAPHICS](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) supports read, reset, set and maximum queries for the register count and the geometry. The register range is 1–1,024. Explicit dimensions must fit the current viewport and the image budget. Setting a smaller limit affects subsequent Sixel transfers. Clearing part of a line or screen clips Sixel cells while keeping the other portions visible. If an image would require more than 128 separate clip regions, Hioke discards that placement. Sixel placements own their image data separately from the Kitty ID namespace. Images use a separate Vulkan texture and pane clipping. See [coverage and limitations](COMPATIBILITY.md).

## Copy and export

Use **Settings → Behavior → Copy format** to choose what Ctrl Shift C puts on the clipboard.

| Value | What applications receive |
|---|---|
| `mixed` (default) | HTML plus a plain-text alternative. A rich editor can keep colors and underlines while a text editor can use plain text. |
| `plain` | Plain text. The primary mouse selection always uses this format. |
| `html` | HTML with escaped text and reconstructed styles. |
| `vt` | Text with ANSI color and style sequences reconstructed from the grid. These can affect the receiving terminal. |

Concealed text becomes spaces. Plain text is capped at 32 MiB and formatted output at 16 MiB. Mixed copy falls back to plain text when formatted output exceeds the limit. Use a **Copy as** command in the palette to override your preference for one selection.

**Export selection**, **Export visible text** and **Export scrollback** create private plain-text files named `export-*.txt` under the session state directory. These files persist until you remove them and can contain sensitive output. The binding suffix `save` shows the path, `open` asks xdg-open to launch a viewer, `copy` copies the path and `paste` inserts the shell-quoted path into the current pane.

## Shell integration

Open **Ctrl Shift O** and type `zsh` for one new tab. To make it the default, open **Ctrl+, → Terminal → Default shell**, choose the executable and press **Save**. Both pickers inspect `$SHELL`, absolute PATH entries, user-local bin directories and `/etc/shells`. Discovering a shell never executes it. Configured profiles can include arguments. The system default uses the inherited shell or account fallback.

If your shell already provides OSC 133 markers, leave Shell integration off. Otherwise, enable it under **Settings → Terminal** for Bash 5.1+ or Zsh. This works for new default shells named `bash` or `zsh` without arguments, including a matching inherited `$SHELL`. Explicit commands, arguments and named profile launches are skipped.

Hioke writes private temporary startup wrappers under `$XDG_RUNTIME_DIR` or `/tmp`. Bash uses an alternate rc file that reads the usual interactive .bashrc. Zsh temporarily redirects ZDOTDIR, loads the original .zshenv and .zshrc and restores the directory. Custom startup logic can conflict with wrappers. Hioke removes its files when the pane is dropped. A forced shutdown can leave a private directory behind. No user startup file is edited. For manual integration instead, source [shell/hioke.zsh](shell/hioke.zsh) from Zsh or [shell/hioke.bash](shell/hioke.bash) from Bash.

### Command completion

Bash and Zsh hooks and shells that supply OSC 133 directly can report command boundaries. The test with Fish 4.6 used its built-in markers. **Select last command output** uses the C and D markers. Linear selections, prompt markers and fixed image anchors follow column reflow on the primary screen. Resizing across columns clears rectangular selections.

Under **Terminal**, enable `shell_prompt_cursor` for a beam at the prompt or `shell_prompt_title` to show the local folder name. Choose **Toggle alert on next command finish** in the palette for a one-time alert, even for short commands in the active pane. For regular alerts, put these settings above any tables in the config file.

```toml
notify_on_command_finish = "unfocused"
notify_on_command_finish_after_ms = 5000
notify_on_command_finish_action = "both"
```

The default policy is `never`. Other options are `unfocused` and `always`. Use `bell` for a visual indicator, `notify` for a desktop message or `both`. A message includes elapsed time and the exit status when known. A program can emit these markers itself. Completion alerts are independent of OSC 9 and 777 desktop notifications.

## Configuration

Hioke reads `$XDG_CONFIG_HOME/hioke/config.toml`, falling back to `~/.config/hioke/config.toml`. Use `--no-config` for defaults or `--config FILE` for a specific file. See [the example](config.example.toml) for colors, font size in logical pixels, shell, saved commands, cursor and scrollback. Choose **Open configuration file** in the palette to open it with xdg-open. This creates a commented file if missing. Choose **Edit configuration in new window** to run the terminal editor specified by VISUAL or EDITOR, in that order. Hioke splits quoted arguments and appends the absolute path without evaluating shell expressions. Press Ctrl Shift L after external edits. If the file settings have changed since launch, Hioke rejects a conflicting save. With `--no-config`, Save still targets the normal path and may report a conflict. Profiles are argument arrays with an executable first. The profile picker shows configured entries before discovered shells. Configured shell commands run at startup, so use a trusted config file.

OSC 52 clipboard reads are disabled. OSC 52 writes require an explicit setting and an active focused session. Wayland clipboard access depends on compositor support for data control or the XWayland fallback. Right-click pastes in the terminal. A paste with line breaks into a program without bracketed paste requires Enter to confirm. Esc cancels it.

The top-level setting `font_features = { zero = 1, ss01 = 1, calt = 0 }` selects OpenType features by four-byte tag. Fonts determine the available substitutions. The Ligatures switch separately controls grouping of short operator runs.

Under `[bindings]` use a lowercase key chord and a command name from `hioke --list-actions`. Modifier order is ctrl, alt, shift, super. For example, `"ctrl+shift+u" = "Toggle read-only pane"`. Values `ignore` and `unbound` swallow a key or pass it to the application. See [the example](config.example.toml). The palette shows standard shortcuts.

For single keys, put `performable:` or `unconsumed:` before the **value**. With `"ctrl+c" = "performable:Copy selection"`, Ctrl C copies a selection when present and reaches the foreground program otherwise. Conditions are supported for selection operations, terminal title, working directory, tab movement, pane focus, zoom and equalization. With `"f6" = "unconsumed:Reload configuration"`, the foreground program also receives F6. Forwarding occurs before the action, in the original pane, and respects read-only and Vi modes.

A binding can also take an argument. For example, `"f6" = "set_font_size:20"` changes the current window and `"f7" = "goto_tab:2"` selects the second tab.

| Binding | Effect |
|---|---|
| `cursor_key:left` | Send a cursor key in the active terminal mode. Use left, right, up, down, home or end. To bind by physical position, try `"ctrl+code:keyh" = "cursor_key:left"`. |
| `cursor_key:N,A` | Send N in normal cursor mode or A in application cursor mode. The first comma separates the two strings. |
| `copy_title_to_clipboard` | Copy the current terminal title when set. **Copy tab title** uses the displayed label. |
| `toggle_command_palette` | Open or close the command palette with the same shortcut. |
| `text:hello`, `esc:b`, `csi:1~` | Send UTF-8 bytes directly, with an Escape prefix, or with an Escape and left bracket. Trusted bindings can include control characters and can execute commands. Read-only mode blocks these sends. |
| `set_font_size:18`, `goto_tab:3` | Set 8–48 logical pixels or choose a tab numbered from 1. |
| `set_surface_title:Tests`, `set_tab_title:Build`, `set_window_title:Project` | Rename a pane, tab or window. Supply an empty title to reset it. |
| `search:warning` | Open regex search with a query. |
| `scroll_page_lines:8`, `scroll_page_fractional:0.5`, `scroll_to_row:0` | Scroll up by lines or a fraction of the pane height. Negative values scroll down. Rows count from zero at the oldest retained line. |
| `increase_font_size:1.5`, `decrease_font_size:2` | Adjust size in logical pixels. |
| `move_tab:-2`, `close_tab:right`, `close_tab:other` | Move relative to the active tab or close a group after confirmation. |
| `new_split:auto`, `goto_split:previous`, `resize_split:up,20` | Split along the longer axis, focus a pane or move a divider. All three accept left, right, up and down. |
| `goto_window:next`, `goto_window:previous` | Cycle windows in this instance. Desktop focus rules apply. |
| `start_search`, `search_selection`, `navigate_search:next`, `end_search` | Find supports single-chord navigation bindings, including previous. |
| `adjust_selection:right` | Also accepts left, up, down, page_up, page_down, home, end, beginning_of_line and end_of_line. |
| `jump_to_prompt:-2` | Move to the second earlier prompt. Use positive values to move forward. |
| `copy_to_clipboard:vt`, `write_selection_file:paste`, `write_screen_file:open`, `write_scrollback_file:copy` | See [copy and export](#copy-and-export) for formats and post-export actions. |
| `inspector:show`, `inspector:hide`, `inspector:toggle` | Control the inspector. |
| `show_on_screen_keyboard` | Renew the IME request and ask KWin to activate the virtual keyboard. Desktop support varies. |

See the [Ghostty action comparison](docs/actions.md) for additional examples.

Separate chords by spaces for sequences. A mismatch in the main table sends the buffered prefix and unmatched key to the application. An incomplete prefix is sent after two seconds by default. Set `key_sequence_timeout_ms = 0` at the top level to wait indefinitely. By default Esc cancels a prefix or leaves the current table. Bind `"ctrl+w escape" = "end_key_sequence"` to send just Ctrl+W when followed by Escape. Unmatched keys in a table are consumed. `table:name` pushes a table. `once:name` returns to the previous table after one command or a mismatch. Tables nest up to 16 levels. Use `leave` to pop one table or `leave_all` to clear the stack. Focus loss clears all tables. This example starts resize mode with Ctrl+G then R.

```toml
[bindings]
"ctrl+g r" = "table:resize"
"ctrl+g h" = "Split left"
"ctrl+g k" = "Split above"

[key_tables.resize]
h = "Resize split left"
l = "Resize split right"
k = "Resize split up"
j = "Resize split down"
enter = "leave"
```

```sh
./target/release/hioke --config config.example.toml --check-config
./target/release/hioke --list-shells
./target/release/hioke --list-actions
./target/release/hioke --list-themes
./target/release/hioke --list-fonts
```

## Performance and limits

See [measurements and methodology](BENCHMARKS.md) and [first-round samples](benchmark-results.json) and [reverse-order samples](benchmark-reverse.json). The window waits for events when idle. Output notifications are coalesced. The PTY worker has a 128 KiB read buffer. The parser answers common device queries off the UI thread. The renderer copies visible cells before rasterization, uses a 2048 × 2048 RGBA atlas, merges adjacent same-color backgrounds and sends a batch of Vulkan instances, split around image draws.

There is a 16-window limit per instance, a 64-session limit per window, a 4 MiB input queue per pane, and a 256-event pending limit for control traffic per pane. Excess inputs can be refused and control events can be dropped under overload. History defaults to 10,000 rows and is limited to about two million grid cells per pane. Oversized OSC sequences of 64 KiB or more are discarded. The cap for zero-width marks is 16 per cell. A frame can contain at most 1,048,576 draw instances across the main view and previews. Additional instances are omitted. These limits are separate from total process memory. Fonts, selection text, history metadata, the driver and the compositor also consume memory.

This is a release candidate for testing. The [compatibility notes](COMPATIBILITY.md) describe known differences from Ghostty. Some emoji use monochrome outlines. A frame with more distinct glyphs than the atlas can hold can omit glyphs. The current renderer batches the visible viewport again on redraw. Hardware, fonts, desktop and workload affect results. No test establishes universal performance superiority or the absence of all memory errors.

## Development

The root application handles window events, commands and desktop interaction. The nineteen library crates separate updates to unrelated code.

| Crate | Responsibility |
|---|---|
| hioke-bidi | Bidirectional paragraph resolution and reversible visual columns |
| hioke-access | On-demand terminal text, selection and AT-SPI controls |
| hioke-text | Grapheme boundaries, presentation selectors and widths |
| hioke-color | COLR glyph outlines, palettes and rasterization |
| hioke-macos | Safe wrappers for the AppKit, Carbon, libproc and kqueue calls used on macOS |
| hioke-desktop | Desktop color preference, global shortcuts, notification delivery and the quick terminal control socket |
| hioke-restore | Validated session snapshots and autosave ownership |
| hioke-wallpaper | Bounded local PNG and JPEG decoding for window backgrounds |
| hioke-graphics | Kitty and Sixel decoding, animation, placement and quotas |
| hioke-scan | Handwritten x86-64 and AArch64 control-byte scanning |
| hioke-layout | Geometry, split tree, neighbor lookup, swaps |
| hioke-motion | Time-based cursor glide and redirection |
| hioke-settings | Interactive editor, draft and preview |
| hioke-copy | Selection movement, plain, HTML and VT reconstruction |
| hioke-config | TOML, profiles and shell discovery |
| hioke-theme | ANSI palette, true color and overrides |
| hioke-session | PTY worker, bounded input, event delivery |
| hioke-input | Key encoding, mouse reports and paste filtering |
| hioke-gpu | Shared Vulkan or Metal device, per-window glyph cache, rasterization, WGSL |
| hioke-paint | Viewport snapshots, cursor, selection, text decorations and borders |

```sh
cargo build --locked
cargo test --workspace --release --locked
cargo test --workspace --release --locked --no-default-features
cargo clippy --workspace --all-targets --release --locked -- -D warnings
cargo fmt --all --check
cargo test -p hioke-scan --release
```

The default simd feature enables the handwritten scanner and simdutf8. Disabling default features uses the portable scanner and standard UTF-8 validation. Dependencies such as memchr may still use SIMD. The CPU scanner uses checked dispatch and unaligned loads from fixed-size slices. All other Hioke crates forbid unsafe Rust. Third-party dependencies and the adapted upstream libraries have their own unsafe code.

### Documentation website

[Hioke documentation](https://countradooku.github.io/hioke/) is a static site served from `docs/`. The interactive landscape runs in a browser using WebGL 2, with a static canvas fallback. Its command prompt is an illustration. The gallery shows real Linux windows. Select Dusk, Night or Dawn to change the scene, or pause it in the title bar. The guide supports Ctrl+K or Cmd+K to search.

After changing a guide, the action map, the example config or performance notes, regenerate the handbook and search index from the repository root. Commit both generated files with your changes.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install mistune==3.1.3
.venv/bin/python tools/build-docs.py
python3 -m http.server 8000 --bind 127.0.0.1 --directory docs
```

Open [the local preview](http://127.0.0.1:8000/). The website uses [Adwaita Sans](docs/assets/Adwaita-LICENSE.txt) under the SIL Open Font License.

## Origins and licenses

Original Hioke files use the MIT license. [Theme notices](THEMES.txt) cover palette sources and attribution. The local patches in vendor/ are needed to reproduce this build. The Cargo manifests omit upstream examples or external fixture targets which are outside this source package.

- [Alacritty terminal 0.26.0](https://crates.io/crates/alacritty_terminal/0.26.0) is Apache-2.0. Hioke adds batched row writes, grapheme width handling, caps on retained text, query-time color snapshots, graphics placement and mode handling, keyboard stack handling, asynchronous cleanup of closed PTYs, signal cleanup on failed process startup, checked account lookup and exit status collection for held commands.
- [Alacritty 0.17.0](https://crates.io/crates/alacritty/0.17.0) supplies the adapted Apache-2.0 keyboard sequence builder in crates/input/src/keyboard.rs. See [the Apache license](vendor/alacritty_terminal/LICENSE-APACHE).
- [winit 0.30.13](vendor/winit/HIOKE.md) includes local Wayland layer-shell support X11 frame corrections with XCB Vulkan presentation, and macOS keyboard and borderless window fixes under the Apache-2.0 license.
- [VTE 0.15.0](https://crates.io/crates/vte/0.15.0) is licensed under MIT or Apache-2.0. Hioke adds span dispatch, control handling across partial reads, bounded OSC input, Kitty and Sixel parsing, and optional fast scanning and validation.
- [ELYTerminal](https://github.com/ELY-Open-Source/ELYTerminal) informed the profile picker, pane navigation and background batching. Its [cursor glide](https://github.com/ELY-Open-Source/ELYTerminal/blob/d529b4b627ce6d8e0fcce721ee2cd969f8e0faf4/src/term/view/glide.rs) inspired the 90 ms easing. These features were implemented independently in Hioke.
- [Third-party notices](THIRD-PARTY.txt) accompany the build. Ghostty was used for comparison and its [theme collection](https://ghostty.org/docs/features/theme) supplied 819 color sets. The Ghostty executable is outside this distribution.
