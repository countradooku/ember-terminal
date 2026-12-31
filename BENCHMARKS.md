# Hioke 0.11.0 performance notes

The throughput and stress measurements below were made before the project was renamed from Ember and before the macOS port. The JSON files use the new project key with the original samples. The renamed Linux build passed 113 release tests in each parser configuration.

Test machine running Fedora 45 KDE Wayland with a Ryzen 9 7950X, Radeon RX 7900 XTX and RADV. Hioke used the release profile with SIMD and the default 90 ms cursor animation. The [Fedora package of Ghostty](https://ghostty.org/docs/install/binary#fedora) identified itself as 1.4.0-2.fc45 with fast optimization, GTK and OpenGL 4.6. Both ran with DISPLAY unset.

## PTY throughput

Medians in MiB/s. Round 1 ran Ghostty first. Round 2 ran Hioke first. The combined column pools 14 timed samples per application per case. The percentage compares the two combined medians. [First round](benchmark-results.json) and [reverse order](benchmark-reverse.json) include every timed sample.

| Input | Hioke 1 | Hioke 2 | Hioke combined | Ghostty 1 | Ghostty 2 | Ghostty combined | Difference |
|---|---:|---:|---:|---:|---:|---:|---:|
| ASCII | 158.74 | 155.91 | 157.41 | 137.92 | 136.90 | 137.07 | +14.8% |
| ANSI | 127.07 | 126.02 | 126.55 | 102.73 | 105.17 | 103.78 | +21.9% |
| UNICODE | 157.44 | 152.63 | 152.63 | 142.21 | 140.30 | 142.19 | +7.3% |

Hioke recorded cursor report medians of 12.9, 16.47 µs across rounds (p95 values of 18.1, 19.9 µs). Its highest sampled resident memory was 91.0 MiB.

Ghostty recorded cursor report medians of 21.32, 23.8 µs across rounds (p95 values of 29.04, 30.21 µs). Its highest sampled resident memory was 177.7 MiB.

The desktop remained in use. CPU load, scheduling, thermal state and compositor activity were uncontrolled. Treat the measured differences as specific to these runs.

## What was measured

Both processes opened a 120 × 36 grid with Hack (16 logical pixels in Hioke, 12 points in Ghostty), 10,000 rows of history, and no user configuration. Ghostty shell integration was disabled. The same Python child entered raw mode and requested 220 cursor position reports, discarding the first 20. Each bulk case had one warm-up and seven timed transfers of about 48 MiB. The writer repeats lines in batches near 64 KiB, then waits for a cursor position report to confirm that the terminal has processed the stream.

This measures writing, PTY transfer and terminal parsing under display load. A cursor reply can precede presentation. These numbers cannot predict input-to-photon latency, frame pacing, complex interactive applications or startup time. The memory samples come from the parent process's VmRSS after each bulk transfer, including warm-ups. They include shared pages and exclude dedicated GPU memory. Samples can miss peaks.

Run on a Wayland desktop with a sufficiently large display and Ghostty supporting --scrollback-limit-lines.

```sh
cargo build --release --locked
env -u DISPLAY python3 bench.py --mib 48 --runs 7 --hioke ./target/release/hioke --ghostty /path/to/ghostty
for app in hioke ghostty
do
    env -u DISPLAY python3 bench.py --only "$app" --mib 48 --runs 7 --hioke ./target/release/hioke --ghostty /path/to/ghostty
done
```

## Kitty image parsing

The [parser experiment](tests/engine.rs) repeatedly replaces a 512 × 384 RGBA image with the same ID. Each sample sends 96 packets with 1 MiB of synthetic Base64 data per packet after a single warm-up. Rates count encoded bytes. The test runs in memory and excludes file access, PTY transfer and display.

| Hioke implementation | Three samples in MiB/s | Median in MiB/s |
|---|---|---:|
| Earlier 0.11 development build with byte-at-a-time parsing and scalar Base64 | 265.30, 267.14, 269.72 | 267.14 |
| 0.11.0 with bulk payload scanning and SIMD Base64 | 2963.57, 3103.54, 3091.09 | 3091.09 |

The two changes together improved this particular parser benchmark by 11.6×. This comparison does not isolate the effect of SIMD. Use the PTY results above for the comparison with Ghostty.

```sh
cargo test --release --locked --test engine kitty_throughput -- --ignored --nocapture
```

## Implementation checks

- The original 20-crate workspace passed 109 release tests with the default features and 109 with the portable parser. Run both ignored throughput experiments with `cargo test -p hioke-term --test engine --release --locked -- --ignored --nocapture`.
- During development a control-byte microbenchmark on this CPU favored wide 1.8 on some short inputs. A 64-byte scan took 1.92 ns with wide and 3.22 ns with intrinsics. At 4 KiB the times were 110.40 and 51.76 ns respectively. Early whole-parser comparisons were close. Hioke uses handwritten short and long paths with baseline SSE2 on x86-64, runtime checks for AVX2, AVX-512F/BW and VL tails, plus AArch64 NEON. NEON correctness was tested under QEMU. Native ARM performance remains unmeasured.
- During 0.1 development, a UI edit rebuilt in 0.99 seconds in a warm development build. An unchanged build took 0.09 seconds. Both measurements exclude initial dependency compilation.
- In a 0.1 X11 session test, closing three panes brought the PTY worker count from four to one. After each ten additional tab open/close cycles, the process had one PTY worker, 31 file descriptors and 67,564, 67,564 and 67,568 KiB resident respectively. This short check preceded the final Wayland input-method change. It cannot rule out leaks.
- On native Wayland, a 1.3-second shell test of Hioke 0.1 with two cursor moves produced 37 frame submissions and three IME position updates. No new frame was submitted during the last half-second of idle time. The default blinking setting was off.


## Release checks for 0.11.0

The benchmarked x86-64 executable has SHA-256 `2443ab2cb6f1fe6c65ebac04ecd07a5a56c2bb613baffc0fc0e64468e130ab6b`. Both release suites passed, along with formatting, Clippy with warnings denied, desktop entry and example configuration validation. Two AArch64 scanner tests passed under QEMU. The color renderer suite passed with Noto Color Emoji.

- The [Kitty comparison](COMPATIBILITY.md#kitty-client-comparison) used Ghostty 1.4.0 and kitten 0.48.2. The [transport test](tools/transport-check.py) ran with local transfers disabled and enabled on both software drivers. It checked the displayed GIF colors, placement reuse, indexed palette updates and cleanup of disposable files and shared memory.
- A [private AT-SPI client](tools/accessibility-check.py) raised the image budget from 32 to 36 MiB, enabled and disabled local transfers and saved Settings. It also checked the terminal caret, RTL geometry, selection, image labels, inspector and palette editing. This tests programmatic access. A full workflow with Orca remains unverified.
- Bash, user-local Zsh and Fish passed command output selection. The private desktop checks covered clipboard actions, shortcut registration, notification focus and dismissal. A separate set of tests during development exercised live preview, cancel and save, vertical tab restoration, hover focus and cleanup of six jobs that ignored hangup.
- Wayland and X11 both passed geometry and restoration of three windows with four fresh shells. A running shell kept its PID through detaching, transferring and merging. After 1, 5 and 10 XWayland window cycles RSS reached 74,344, 74,636 and 75,160 KiB with 60 descriptors. The Wayland quick terminal retained its shell while hidden and observed its exit.
- The [Kitty and Sixel stress test](tools/image-stress.py) ran 300 upload and deletion cycles on RADV Wayland. RSS ranged from 63,824 to 64,140 KiB with 37 descriptors at the six sampling points.
- Each [animation cycle](tools/animation-stress.py) loaded 128 frames, checked rejection of frame 129 at the 32 MiB budget and confirmed deletion. Over 500 cycles on lavapipe, post-deletion RSS ranged from 144,096 to 145,680 KiB with 19 descriptors throughout. On RADV Wayland RSS rose from 64,796 to 67,376 KiB over 20 cycles with 37 descriptors. These short process measurements cannot rule out leaks or quantify GPU memory.

### Driver matrix

The [driver test](tools/driver-check.py) ran the Unicode and device checks in fresh processes. Every pass includes 153 text and cursor replies plus Kitty and Sixel exchanges. The [pixel test](tools/layout-check.py) compared Arabic ink across foreground and background changes, checked four Kitty z values around the layer boundaries, and measured the holes left by partial Sixel erasures. The animation test required three full red, green and blue frame sequences.

| Vulkan adapter | Wayland protocols | X11 protocols | Pixels and animation |
|---|---|---|---|
| Radeon RX 7900 XTX · RADV NAVI31 | Pass | Pass | Pass on XWayland |
| Ryzen 9 7950X integrated Radeon · RADV RAPHAEL_MENDOCINO | Pass | Pass | Pass on XWayland |
| Mesa lavapipe · LLVM 23.1.8 | Pass | Pass | Pass on Xvfb |
| SwiftShader · Subzero | Pass | Pass | Pass on Xvfb |

All four adapters ran on one machine. For RADV, the test used [Mesa GPU selection](https://docs.mesa3d.org/envvars.html#envvar-DRI_PRIME) and verified the device reported by Hioke. Xvfb lacked DRI3 for hardware presentation, so physical GPU pixel checks sampled the new XWayland test windows. The private software tests also dragged over Hebrew and read the primary selection in logical order, then tested animation pause and composition. No Wayland screen capture was performed.

## Release checks for 0.10.0

The benchmarked x86-64 executable has SHA-256 `c006344371c91439c59552bad9fdea32617158cf4a3b2e8058662242b64e194b`. Both release test suites, formatting, Clippy with warnings denied, desktop entry and example configuration validation passed. Two AArch64 scanner tests passed under QEMU. The color renderer suite passed with Noto Color Emoji. The [action check](tools/action-check.py) covered 88 Ghostty names and 80 valid Hioke binding examples, with 72 mapped and eight partial operations.

- A [private desktop bus](tools/desktop-check.py) granted two of three requested shortcuts, removed one and denied a replacement session. Rejected actions and signals for other sessions had no effect. Clicking a notification focused the original tab and the child received the next key. Dismissed and repeated clicks did nothing.
- The [AT-SPI test](tools/accessibility-check.py) selected one Chinese character in a palette query, replaced it via keyboard input, repositioned the caret, edited the query and activated the matching command. It also checked RTL geometry, terminal selection, image labels, inspector controls and saving Settings.
- The [clipboard test](tools/clipboard-check.py) exercised conditional copy, forwarding a key through a binding, copying an OSC title under an overridden label, toggling the palette and sending different strings in normal and application cursor modes.
- Both geometry checks passed. Three windows with four fresh PTYs restored on Wayland and X11. A shell kept its PID during tab moves and merges. After 1, 5 and 10 window cycles the XWayland process reported 74,672, 75,088 and 75,456 KiB RSS with 60 descriptors. The quick terminal passed hide, show and hidden child exit tests on Wayland.
- The Wayland [image stress test](tools/image-stress.py) ran 300 upload and deletion cycles on the discrete GPU. RSS was 63,684 KiB at cycle 50 and 63,688 KiB at cycle 300 with 37 descriptors throughout the samples.

- The [animation stress test](tools/animation-stress.py) loaded 128 frames per cycle, verified rejection of the next frame and deleted the image. Over 500 cycles on lavapipe, post-deletion RSS ranged from 144,296 to 145,112 KiB with 19 descriptors in every sample. On RADV Wayland, 20 cycles ranged from 64,772 to 66,068 KiB with 37 descriptors. These are process samples. Dedicated GPU usage, slow leaks and long-running memory behavior require separate testing.
- The private desktop checks covered live settings previews, cancel and save, command output in Bash, user-local Zsh and Fish, prefix replay, hover focus and vertical tabs. The vertical session test restored three shells automatically and reached six after a manual restore. All six hangup-resistant jobs were reaped after exiting.

## Release checks for 0.9.0

The benchmarked x86-64 executable has SHA-256 `1a629ed05b3c7859c26fe033a9466fb31258ae2fffecca7bc35fbc818a81adca`. Formatting, Clippy with warnings denied, default and portable release tests, desktop validation and example configuration validation passed. The two AArch64 scanner tests passed under QEMU. The color renderer suite also passed with the installed Noto Color Emoji font. The action inventory still covered 88 Ghostty names and 80 valid Hioke binding examples.

### Interaction and resource use

- The [AT-SPI client](tools/accessibility-check.py) verified right-to-left character coordinates, selected and cleared Hebrew text, read a Kitty image label, changed a command palette query and activated a filtered result. It also checked the caret, concealed text, tabs, inspector controls, the bidirectional setting and a saved history change. The test ran against a private desktop bus.
- The [animation stress test](tools/animation-stress.py) ran 500 cycles with lavapipe on Xvfb. Every cycle loaded 128 frames to fill the 32 MiB screen budget, checked rejection of the next frame, animated, deleted, checked the ID was gone and sampled the parent. RSS was 151,804 KiB for 373 samples and 151,676 KiB for 127. There were 19 open descriptors at all 500 samples. A separate [300-cycle Kitty and Sixel test](tools/image-stress.py) on RADV Wayland recorded 63,944–63,948 KiB with 37 descriptors every 50 cycles.
- An XWayland shell kept its PID through detaching, transferring and merging. After 1, 5 and 10 window cycles the process reported 74,460, 74,948 and 75,244 KiB RSS with 60 descriptors. The increase needs longer observation. All six hangup-resistant jobs were reaped after release in a separate Xvfb test. A Wayland quick terminal retained its child for three hide/show cycles and observed its exit while hidden.
- Three windows with four fresh shells restored on both display backends. Both geometry tests passed. The vertical tab test restored three PTYs automatically and reached six after manual restore. Live preview, cancel and save, keyboard sequences and tables, hover focus, overview, OSC 7 and private notification checks also passed.

These samples cannot rule out leaks, capture dedicated GPU memory or predict behavior on other devices. See [reproduction commands](COMPATIBILITY.md#reproduce).

## Release checks for 0.8.0

The earlier x86-64 executable had SHA-256 `f5bf23b90ef2c762f3eedf801f6d8d5d54ed4f9d5be85a59be638918076d2ac4`. Formatting, Clippy with warnings denied, both release test configurations, desktop entry validation and example configuration validation passed. The two AArch64 scanner tests passed under QEMU. The color renderer suite also passed with the installed Noto Color Emoji font.

### Unicode performance

In an earlier 0.8 build, the mixed Unicode case ran at 134.16 MiB/s versus Ghostty’s 141.92 MiB/s. Some math symbols triggered unnecessary grapheme boundary checks. Hioke now batches U+27C0 through U+27FF. A test covers every scalar in this range with six preceding sequences. The test also checks an arrow outside the range that can join an emoji. The parser-only experiment increased from a median of 302.1 to 393.1 MiB/s across three trials of each build. The 0.8.0 comparison used fresh whole-terminal runs for both applications after this change. System load can differ between runs.

### Integration checks

- The [action comparison](docs/actions.md) covers the 88 names printed by Ghostty 1.4.0. All 80 Hioke binding examples passed configuration validation.
- On both native Wayland and X11 via XWayland, RADV, lavapipe and SwiftShader each passed all 153 Unicode replies and the device, Kitty and Sixel exchanges. A separate [Unicode demo](tools/unicode-demo.py) displayed joined text and color emoji on lavapipe. These cursor checks cannot certify every glyph position.
- An [AT-SPI client](tools/accessibility-check.py) read text and the caret, checked concealment, opened a tab, switched to VT events, paused, resumed, cleared and closed the inspector, and saved a change to the history limit. No human screen-reader session was attempted.
- On private Xvfb displays, lavapipe and SwiftShader each displayed at least three complete RGB animation cycles, a pause on green and a composited blue frame. On RADV Wayland, 20 cycles filled the 32 MiB screen budget with 128 frames, rejected frame 129 and released the data. RSS after deletion ranged from 62,904 to 63,676 KiB with 37 descriptors. Samples every 50 cycles in a separate 300-cycle image test ranged from 63,876 to 63,880 KiB with 37 descriptors.
- The [clipboard check](tools/clipboard-check.py) read plain, HTML, mixed and VT selections with a separate GTK client. It checked concealment, regex navigation, selection adjustment, private file permissions, path paste, clear screen, prefix replay, editor arguments, grouped tab closure and a simulated KWin keyboard request. Isolated Bash, user-local Zsh and Fish sessions selected the output of `pwd`. A private D-Bus service received the expected command status and elapsed time. The default configuration sent no alerts.
- Live preview, cancel and save, vertical tabs, hover focus, key tables, overview, OSC 7 and quick terminal settings passed on Xvfb. The session test restored three PTYs automatically and reached six after manual restore. All six hangup-resistant jobs were reaped after the test released them.
- On XWayland, the first window move test timed out waiting for the destination to gain focus. A retry passed, including PID continuity through moves and ten open/close cycles. After cycles 1, 5 and 10, RSS was 74,148, 74,544 and 75,012 KiB with 60 descriptors. The increase needs longer observation. Three windows with four fresh shells restored on both display backends. Both geometry tests passed. A native Wayland quick terminal kept its child across three cycles and observed its exit while hidden.

The memory checks are short samples and exclude dedicated GPU memory. See [reproduction commands and coverage limits](COMPATIBILITY.md#reproduce).

## Release checks for 0.7.0

The earlier x86-64 executable had SHA-256 `968766ba17bc02ab74dbb858b5b9deec106fc42c8763ba828f3ba260c1e8cadd`. Clippy passed with warnings denied. The 77 default release tests and 77 portable release tests passed. Two AArch64 scanner tests ran under QEMU. The optional COLRv1 test rendered nine emoji sequences using a local Noto Color Emoji font.

### Display and driver coverage

Each cell marked **Pass** covers two fresh processes, one running [153 text and cursor checks](tools/unicode-check.py) and the other running [terminal device and graphics exchanges](tools/device-check.py). The width and right-margin expectations came from Ghostty 1.4.0 with default settings, then with private mode 2027 explicitly off and on. These tests establish grid behavior for the samples. Comparing individual glyph outlines requires separate visual inspection.

| Vulkan driver | Wayland | X11 via XWayland |
|---|---|---|
| AMD RADV on Radeon RX 7900 XTX | Pass | Pass |
| Mesa lavapipe, LLVM 23.1.8 | Pass | Pass |
| SwiftShader, Subzero | Pass | Pass |

X11 uses the XCB surface extension. The original Xlib path failed to create a SwiftShader surface. The two software drivers ran on the same host as RADV. Physical hardware coverage remains limited to one GPU.

### Integration and resource use

- In a private Xvfb session on both software drivers, the [framebuffer check](tools/animation-check.py) observed three full red, green and blue cycles, a pause on green and a change to blue from composition. Unit tests cover gapless frames, loop limits, edits, chunks, alpha blending, invalid rectangles, deletion and the frame cap.
- The [Linux accessibility test](tools/accessibility-check.py) read a multicodepoint emoji and caret, confirmed concealed content was absent, opened another tab and used Settings to increase scrollback from 10,000 to 11,000 lines. It verified the value on disk after Save. This tests programmatic access. A full screen reader session remains unverified.
- On RADV Wayland, [20 animation cycles](tools/animation-stress.py) each filled a 32 MiB screen budget with 128 frames, verified rejection of frame 129, played briefly and deleted the image. After deletion, resident memory went from 64,516 KiB at cycle 1 to 65,292 KiB at cycle 7 and 65,296 KiB at cycles 16–20. Every sample had 37 descriptors. In a separate 300-cycle Kitty and Sixel upload test, RSS was 63,748 KiB after 50 cycles and 63,752 KiB at each subsequent 50-cycle sample, with 37 descriptors. Neither test measures peak VRAM or rules out leaks.
- Window tests restored three windows and four shells on both display backends. On X11 a live shell survived moves, merging and ten window cycles. Descriptor counts were 60 at cycles 1, 5 and 10. Normal geometry survived maximize and fullscreen. The Wayland quick terminal retained its shell while hidden and handled a child exit. Private X11 checks covered vertical tabs, auto-hide, hover focus, preview and cancel, key sequences, shell exit and automatic and manual session loading.

See the [test commands and limitations](COMPATIBILITY.md#reproduce).

## Graphics and session checks in 0.6.0

The 0.6.0 executable had SHA-256 `2052062dc2d47862b594d13bc5dfc110c8e77082a38f05d6698e648f5d8dea4e`. A launch of Ghostty on the locked desktop stopped before its benchmark child started. The table includes both completed rounds on the unlocked desktop. No samples came from the stalled launch.

- A native Wayland test checked device replies including Sixel modes, palette capacity, raster geometry and cursor placement. In 300 upload and deletion cycles with display and scrollback erase, resident memory was 60,904 KiB at cycle 50 and 60,908 KiB at cycles 100, 150, 200, 250 and 300. All six samples showed 33 descriptors. GPU memory was outside this measurement.
- Native Wayland and XWayland restored an 82 × 23 grid, changed to 58 × 14 with 24 px text, accepted a 69 × 18 override, and preserved normal size through maximize and fullscreen. The X11 outer position was stable on KWin. On the locked desktop XWayland reported fullscreen before the expected resize occurred. The complete check passed on the unlocked desktop.
- An isolated Xvfb display with software Vulkan exercised image preview, cancel, invalid paths, saving JPEG tiles, removal, auto-hiding vertical or horizontal tabs, focus on hover and overview navigation. Automatic restore launched three PTYs, then manually appending the saved workspace brought the total to six. Input tests compared exact bytes for matched, unmatched and expired sequences, application cursor keys, Kitty release events and read-only input.
- The release checks also ran Clippy with warnings denied, both scanner tests on AArch64 under QEMU, formatting checks and validation of the example configuration and desktop entry.

## Graphics and session checks in 0.5.0

A native Wayland run made 300 cycles of a 256 × 256 RGB upload, a Sixel image and a Kitty deletion. The application returned cursor reports between uploads. The six checks after groups of 50 cycles showed 58,068, 58,072, 58,072, 58,072, 58,072 and 58,124 KiB of RSS with 33 open descriptors throughout. This exercises repeated use and cleanup. It does not measure total GPU memory or exclude other memory problems.

A second native test verified replies for dark mode, mode 2031, character cell dimensions, device attributes, a direct Kitty graphics query, virtual placement capability, creation of a virtual parent and relative child, and cascading deletion. The device test expects the default font on a 1× display with 10 × 21 pixel cells. To repeat these on a desktop with DISPLAY unset, pass an unused output path for each log.

```sh
env -u DISPLAY ./target/release/hioke --no-config -e python3 tools/device-check.py /tmp/hioke-device-results.txt
env -u DISPLAY ./target/release/hioke --no-config -e python3 tools/image-stress.py /tmp/hioke-memory-results.txt
```

Across versions 0.4 and 0.5, X11 integration checks exercised the Settings page, a local Zsh 5.9.2 executable, read-only mode, remapped keys, scrollback export, both image protocols, vertical tabs, and restoration from disk. Automatic restore brought back two tabs with three PTYs. Appending a manual snapshot produced six PTYs. Test state and user configuration were kept separate.


## Additional 0.5.0 verification

The 0.5.0 release binary had SHA-256 `0a04d77f222ef672ee2ce69d0e7f32e2d9416fefb338e4dd03177ca3dac0d7bf`. The packaging check validated the desktop entry and staged an installation under a temporary build directory.

- A Python child retained its PID through tab detachment, moving one live pane into an existing window, merging windows, detaching again and closing a separate window. The child answered six messages. Its exported scrollback retained the first of 60 history lines. The test also canceled Close all, restored a saved window group and restarted the application on X11 and Wayland. Both restarts launched four shells from a three-window snapshot.
- After 1, 5 and 10 extra window open/close cycles, two remaining windows held three PTY workers and 56 descriptors. Resident memory was 71,168, 71,604 and 72,104 KiB. That increase warrants longer tests.
- Six jobs ignored SIGHUP in a private Xvfb session with software Vulkan. After each tab closed, one PTY worker and 22 descriptors remained. The jobs kept running until the test released them. All six disappeared from /proc on exit. The [regression test](tests/pty_close.rs) also covers a child waiting for the PTY master to close before exiting.
- Automatic restore succeeded with three PTYs. On one XWayland run the subsequent manual shortcut did not add the expected panes. The cause was undetermined. The same test passed on an isolated X server and on a second desktop run with six PTYs after the shortcut.
- The quick terminal passed top, bottom, left, right and center placement checks on KDE Wayland. The test read layer shell anchor and size requests from the protocol trace. A child replied from the same PID while hidden and visible, then exited while hidden. Across five top-panel cycles including focus-loss auto-hide, sampled RSS changed from 58,284 to 58,392 KiB with 36 descriptors. Three X11 bottom-panel cycles reported 61,240 and 61,236 KiB with 34 descriptors. The X11 check covered visibility and process continuity, without measuring placement.
- A private X server exercised overview filtering, arrow navigation and clicking a thumbnail. Saved tab indices matched all three selections. A separate test inherited a percent-encoded directory with a space, showed progress indicators, and saved the bottom position, 45% depth and disabled auto-hide through Settings.
- A private desktop notification service received no messages by default. With alerts enabled it received one notification for a burst of 64, then a later message with markup escaped. Progress updates did not generate alerts.
- An isolated D-Bus service switched Hioke on native Wayland from Daylight to Graphite. A child verified the initial preference, mode 2031, an unsolicited color-scheme update and both OSC 11 background values.

## Earlier checks in 0.4 and 0.3

- An X11 UI test saved both desktop presets and opened the inspector on two images with 528 KiB of decoded data.
- A held test command used a custom title, class and starting directory, displayed exit code 42, then closed on Enter. A nested one-shot table created a split and returned to the parent table. Bound keys then changed font size, sent text and set pane, tab and window names. All three names appeared in the saved session.
- The same generated scene rendered directly and through an isolated tmux 3.8 server with passthrough enabled. [Screenshot](docs/images/tmux.png) shows an intact image, a second copy with text between separate image spans and a smaller relative image. Unit tests cover the high image ID byte, inferred positions, clip coalescing, enter/leave alternate screen, reference cycles, invalid parents, deletion and feature queries during an upload.
- Synthetic events delivered only to the test X11 window exercised a two-key split sequence, a modal resize table and a manual save. The snapshot contained the expected left/above ordering and both adjusted ratios.
- The opt-in startup wrappers ran with isolated dotfiles for Bash and user-local Zsh. Each ran a probe function and the action to select its output. The selection covered the output line alone. A separate test verified Kitty keydown, keyup and keyboard mode reports.
- A 1.3-second native Wayland test at 120 × 36 recorded 38 buffer attachments and three IME position updates. After the cursor glide one more frame arrived about 355 ms later. No sustained idle redraw loop was observed in this short run.
- An earlier 0.3 transparency smoke test with a 78% background and two font features ran on Wayland and X11 during development. Both Vulkan surfaces exposed premultiplied alpha. Compositor blending and font substitutions have not been compared pixel by pixel.
- In 0.3, four interactive tabs showed distinct icons for Bash, Nano, top and Python in [vertical](docs/images/vertical-tabs.png) and [horizontal](docs/images/horizontal-tabs.png) layouts. A separate run that invoked programs directly inside Bash startup files kept shell icons. Identity uses the foreground process group leader and never inspects command arguments.

## Repeating the desktop tests

These checks open temporary windows. Run on a desktop with XWayland and native Wayland, Python 3.11+, Bash, xprop, PyGObject and dbus-run-session. The window test uses the test process’s X11 window IDs and checks focus. Leave focus with the test windows. Drop `--wayland` on an X11-only system. The theme and alert tests each use a private session bus. The native quick terminal test requires layer shell v4 or newer.

```sh
python3 -I tools/geometry-check.py ./target/release/hioke --modes
python3 -I tools/geometry-check.py ./target/release/hioke --modes --x11
python3 -I tools/window-check.py ./target/release/hioke --cycles 15 --wayland
env -u DISPLAY python3 -I tools/portal-check.py ./target/release/hioke
python3 -I tools/notification-check.py ./target/release/hioke
python3 -I tools/quick-check.py ./target/release/hioke --autohide --cycles 5
python3 -I tools/quick-check.py ./target/release/hioke --x11 --position bottom --cycles 3
```
