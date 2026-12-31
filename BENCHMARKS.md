# Ember 0.7.0 performance notes

Test machine running Fedora 45 KDE Wayland with a Ryzen 9 7950X, Radeon RX 7900 XTX and RADV. Ember used the release profile with SIMD and the default 90 ms cursor animation. The [Fedora package of Ghostty](https://ghostty.org/docs/install/binary#fedora) identified itself as 1.4.0-2.fc45 with fast optimization, GTK and OpenGL 4.6. Both ran with DISPLAY unset.

## PTY throughput

Medians in MiB/s. Round 1 ran Ghostty first. Round 2 ran Ember first. The combined column pools 14 timed samples per application per case. The percentage compares the two combined medians. [First round](benchmark-results.json) and [reverse order](benchmark-reverse.json) include every timed sample.

| Input | Ember 1 | Ember 2 | Ember combined | Ghostty 1 | Ghostty 2 | Ghostty combined | Difference |
|---|---:|---:|---:|---:|---:|---:|---:|
| ASCII | 138.48 | 150.48 | 149.18 | 131.68 | 136.88 | 133.39 | +11.8% |
| ANSI | 120.24 | 122.00 | 120.69 | 95.96 | 102.80 | 100.88 | +19.6% |
| UNICODE | 134.82 | 138.38 | 136.61 | 132.10 | 138.45 | 135.23 | +1.0% |

Ember recorded cursor report medians of 16.79, 13.0 µs across rounds (p95 values of 21.45, 20.74 µs). Its highest sampled resident memory was 90.7 MiB.

Ghostty recorded cursor report medians of 25.66, 19.36 µs across rounds (p95 values of 37.13, 22.47 µs). Its highest sampled resident memory was 177.4 MiB.

The desktop remained in use. CPU load, scheduling, thermal state and compositor activity were uncontrolled. Treat the measured differences as specific to these runs.

## What was measured

Both processes opened a 120 × 36 grid with Hack (16 logical pixels in Ember, 12 points in Ghostty), 10,000 rows of history, and no user configuration. Ghostty shell integration was disabled. The same Python child entered raw mode and requested 220 cursor position reports, discarding the first 20. Each bulk case had one warm-up and seven timed transfers of about 48 MiB. The writer repeats lines in batches near 64 KiB, then waits for a cursor position report to confirm that the terminal has processed the stream.

This measures writing, PTY transfer and terminal parsing under display load. A cursor reply can precede presentation. These numbers cannot predict input-to-photon latency, frame pacing, complex interactive applications or startup time. The memory samples come from the parent process's VmRSS after each bulk transfer, including warm-ups. They include shared pages and exclude dedicated GPU memory. Samples can miss peaks.

Run on a Wayland desktop with a sufficiently large display and Ghostty supporting --scrollback-limit-lines.

```sh
cargo build --release --locked
env -u DISPLAY python3 bench.py --mib 48 --runs 7 --ember ./target/release/ember --ghostty /path/to/ghostty
for app in ember ghostty
do
    env -u DISPLAY python3 bench.py --only "$app" --mib 48 --runs 7 --ember ./target/release/ember --ghostty /path/to/ghostty
done
```

## Implementation checks

- The fifteen-crate workspace passed 62 release tests with the default features and 62 with the portable parser. The additional ignored throughput experiment can be run with `cargo test -p ember-term --test engine --release --locked -- --ignored --nocapture`.
- During development a control-byte microbenchmark on this CPU favored wide 1.8 on some short inputs. A 64-byte scan took 1.92 ns with wide and 3.22 ns with intrinsics. At 4 KiB the times were 110.40 and 51.76 ns respectively. Early whole-parser comparisons were close. Ember uses handwritten short and long paths with baseline SSE2 on x86-64, runtime checks for AVX2, AVX-512F/BW and VL tails, plus AArch64 NEON. NEON correctness was tested under QEMU. Native ARM performance remains unmeasured.
- During 0.1 development, a UI edit rebuilt in 0.99 seconds in a warm development build. An unchanged build took 0.09 seconds. Both measurements exclude initial dependency compilation.
- In a 0.1 X11 session test, closing three panes brought the PTY worker count from four to one. After each ten additional tab open/close cycles, the process had one PTY worker, 31 file descriptors and 67,564, 67,564 and 67,568 KiB resident respectively. This short check preceded the final Wayland input-method change. It cannot rule out leaks.
- On native Wayland, a 1.3-second shell test of Ember 0.1 with two cursor moves produced 37 frame submissions and three IME position updates. No new frame was submitted during the last half-second of idle time. The default blinking setting was off.


## Release checks for 0.7.0

The benchmarked x86-64 executable has SHA-256 `968766ba17bc02ab74dbb858b5b9deec106fc42c8763ba828f3ba260c1e8cadd`. Clippy passed with warnings denied. The 77 default release tests and 77 portable release tests passed. Two AArch64 scanner tests ran under QEMU. The optional COLRv1 test rendered nine emoji sequences using a local Noto Color Emoji font.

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
env -u DISPLAY ./target/release/ember --no-config -e python3 tools/device-check.py /tmp/ember-device-results.txt
env -u DISPLAY ./target/release/ember --no-config -e python3 tools/image-stress.py /tmp/ember-memory-results.txt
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
- An isolated D-Bus service switched Ember on native Wayland from Daylight to Graphite. A child verified the initial preference, mode 2031, an unsolicited color-scheme update and both OSC 11 background values.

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
python3 -I tools/geometry-check.py ./target/release/ember --modes
python3 -I tools/geometry-check.py ./target/release/ember --modes --x11
python3 -I tools/window-check.py ./target/release/ember --cycles 15 --wayland
env -u DISPLAY python3 -I tools/portal-check.py ./target/release/ember
python3 -I tools/notification-check.py ./target/release/ember
python3 -I tools/quick-check.py ./target/release/ember --autohide --cycles 5
python3 -I tools/quick-check.py ./target/release/ember --x11 --position bottom --cycles 3
```
