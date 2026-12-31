# Hioke on macOS

Hioke draws with Metal on macOS 11 or newer, on Apple silicon and Intel. It has the same terminal engine, graphics protocols, tabs, splits, settings and themes as on Linux. The [user guide](GUIDE.md) applies to both. This page covers what is specific to a Mac. Development and testing used an M5 Pro with macOS 27.3. Intel Macs and older releases have not been tested.

## Install

Install Rust and Apple's command line tools (`xcode-select --install`). From a fresh checkout, use the following commands.

```sh
git clone https://github.com/countradooku/hioke.git
cd hioke
make install
```

This builds `Hioke.app` and copies it to `/Applications`, replacing an existing copy. `make install APPDIR="$HOME/Applications"` installs for your account. `make app` only builds `target/release/Hioke.app`.

The build is signed for your own Mac only. To distribute it, pass `SIGN="Developer ID Application: …"` and notarize the result.

For a command line `hioke`, link the executable inside the app.

```sh
ln -s /Applications/Hioke.app/Contents/MacOS/hioke /usr/local/bin/hioke
```

`cargo build --release --locked` and `./target/release/hioke` work as on Linux. Clickable notifications and the Dock icon need the app bundle.

The configuration is `~/.config/hioke/config.toml`, as on Linux. The default font is Menlo. [Upgrading from Ember](GUIDE.md#upgrading-from-ember) explains how existing files are located.

## Shortcuts

These work next to the Ctrl Shift shortcuts in the [guide](GUIDE.md#controls), and appear in the command palette. Command never types text into the terminal.

| Action | Keys |
|---|---|
| New tab or window | Cmd T, Cmd N |
| Close pane, tab or window | Cmd W, Cmd Option W, Cmd Shift W |
| Split right or below | Cmd D, Cmd Shift D |
| Next or previous pane | Cmd ], Cmd [ |
| Focus or swap a neighboring pane | Cmd Option arrow, add Shift to swap |
| Zoom the pane | Cmd Shift Enter |
| Next or previous tab | Cmd Shift ], Cmd Shift [ |
| Jump to a tab | Cmd 1 through 8, Cmd 9 for the last |
| Move the tab | Cmd Shift Left or Right |
| Copy, paste, select all | Cmd C, Cmd V, Cmd A |
| Find, older or newer match | Cmd F, Cmd G, Cmd Shift G |
| Clear screen and scrollback | Cmd K |
| Settings, reload configuration | Cmd comma, Cmd Shift comma |
| Command palette | Cmd Shift P |
| Tab overview | Cmd Shift \ |
| Inspector | Cmd Option I |
| Quick terminal | Cmd Shift Space |
| Previous or next prompt | Cmd Up, Cmd Down |
| Font size | Cmd +, Cmd -, Cmd 0 |
| Full screen | Cmd Enter, Ctrl Cmd F |
| Start or end of line, delete to start | Cmd Left, Cmd Right, Cmd Backspace |
| Previous or next word | Option Left, Option Right |

Cmd-click and Ctrl-click open links. Your own `[bindings]` use `super` for Command.

**Option key** · Option types symbols, as in other Mac apps. To use it as Alt or Meta, choose left, right or both under **Settings → Terminal → Option as Alt**, or set `macos_option_as_alt`.

## Quick terminal and global shortcuts

The panel opens below the menu bar on every space, also above full-screen apps. Hiding it returns to the previous app. Add a [global shortcut](GUIDE.md#global-shortcuts) to open it from anywhere.

```toml
[global_shortcuts]
toggle_quick_terminal = "LOGO+grave"
```

LOGO is Command and ALT is Option. No permission is needed. A registered shortcut no longer reaches other apps while Hioke runs. Hioke reports a shortcut that another app has reserved. The extra XF86 multimedia keys are not available.

## Notifications

macOS asks once whether Hioke may send notifications. Change it later in **System Settings → Notifications**. Clicking one returns to its pane. The bare executable shows alerts through Script Editor instead, and clicks don't lead back to Hioke.

## Differences from Linux

- **Primary selection** · macOS has none. Middle-click pastes the last text selected in the same Hioke process. Other apps don't see it.
- **Shells** · New panes run login shells, as macOS terminals do. Both `.zprofile` and `.zshrc` are read.
- **Shell integration** · Zsh and Bash 5.1 or newer work fully. The Bash 3.2 included with macOS marks prompts but not where output starts, so selecting command output and completion alerts don't work in it.
- **Local transfers** · Temporary files in `/tmp` or `$TMPDIR`, POSIX shared memory and an image folder are supported with the same checks as on Linux.
- **Transparency** · Needs no compositor support. The title bar and tab bar stay solid. Background blur uses the window server.
- **Accessibility** · Terminal text, tabs and settings are available to VoiceOver. Reading with VoiceOver itself has not been tested.
- **On-screen keyboard** · The palette command opens Apple's accessibility keyboard.
- **Checks** · Most scripts in `tools` need Xvfb and a private D-Bus. Use `make check` and `python3 tools/macos-check.py target/release/hioke`.
