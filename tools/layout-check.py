#!/usr/bin/env python3
"""Check glyph coverage, pointer mapping, image layering and Sixel cuts on private Xvfb."""
import ctypes as c
import importlib.util
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def child():
    def put(row, col, text):
        print(f"\x1b[{row};{col}H{text}", end="")

    print("\x1b[?25l\x1b[2J\x1b[38;2;255;255;255;48;2;0;0;0m", end="")
    put(1, 1, "العربية")
    put(2, 1, "الع\x1b[48;2;0;0;255mرب\x1b[48;2;0;0;0mية")
    put(3, 1, "الع\x1b[38;2;255;0;0mرب\x1b[38;2;255;255;255mية")
    put(4, 1, "\x1b[0mA אבג Z")
    for n, z in enumerate((-1073741825, -1073741824, -1, 0)):
        col = 1 + 6*n
        for row in (6, 7):
            put(row, col, "\x1b[48;2;0;0;255m    \x1b[0m")
        put(6, col, f"\x1b_Ga=T,f=24,i={n+1},c=4,r=2,C=1,q=2,s=1,v=1,z={z};/wAA\x1b\\")
    put(9, 1, "\x1bP2;1q\"1;1;80;42#2;2;0;100;0" + "-".join(["!80~"]*7) + "\x1b\\")
    put(9, 3, "\x1b[2X")
    put(10, 5, "\x1b[K")
    put(12, 1, "\x1b_Ga=T,f=24,i=73,c=8,r=4,C=1,q=2,s=1,v=1;/wAA\x1b\\")
    for color in ("AP8A", "AAD/"):
        print(f"\x1b_Ga=f,f=24,i=73,z=250,q=2,s=1,v=1;{color}\x1b\\",end="")
    print("\x1b_Ga=a,i=73,q=2,s=3,r=1,z=250\x1b\\",end="")
    sys.stdout.flush()
    time.sleep(20)


def verify_pixels(screen):
    # The red channel is unchanged across text tints and backgrounds.
    # Altering word shaping or drawing a later background over a glyph would change coverage.
    ink = [screen.crop((0, i*21, 70, (i+1)*21)).getchannel("R").tobytes() for i in range(3)]
    assert max(ink[0]) > 120
    assert ink[0] == ink[1] == ink[2], [sum(row) for row in ink]
    assert screen.getpixel((25, 21))[2] == 255
    assert max(screen.crop((20, 42, 40, 63)).getchannel("G").tobytes()) == 0
    layers = [screen.getpixel((20+60*n, 125)) for n in range(4)]
    assert layers == [(0, 0, 255)] + [(255, 0, 0)]*3, layers
    masks = ["".join("1" if screen.getpixel((col*10+5, row*21+10)) == (0, 255, 0)
                     else "0" for col in range(8)) for row in (8, 9)]
    assert masks == ["11001111", "11110000"], masks

def check(binary):
    if "xvfb-run." not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("Run the outer test to isolate the display")
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk, Gtk
    from PIL import ImageGrab
    spec = importlib.util.spec_from_file_location("clip", Path(__file__).with_name("clipboard-check.py"))
    clip = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(clip)
    config = Path.home() / "settings.toml"
    config.write_text('bidi=true\npadding=8\nfont="Hack"\nfont_size=16.0\nline_height=1.32\n')
    proc = sp.Popen([binary, "--grid", "76x22", "--config", config, "-e",
                     sys.executable, "-I", __file__, "--child"])
    try:
        time.sleep(.8)
        ui, window = clip.isolated_window(proc)
        x, y, sub = c.c_int(), c.c_int(), ui.L()
        assert ui.X.XTranslateCoordinates(ui.display, ui.L(window), ui.root, 8, 45,
                                          c.byref(x), c.byref(y), c.byref(sub))
        left, top = x.value, y.value
        screen = ImageGrab.grab(bbox=(left, top, left+380, top+220), xdisplay=os.environ["DISPLAY"])
        verify_pixels(screen)
        fake = c.CDLL("libXtst.so.6")
        assert window in ui.windows()
        for col, down in [(21, 1), (48, 0)]:
            assert fake.XTestFakeMotionEvent(ui.display, -1, left+col, top+73, ui.L(0))
            ui.X.XSync(ui.display, 0)
            time.sleep(.13)
            assert fake.XTestFakeButtonEvent(ui.display, 1, down, ui.L(0))
            ui.X.XSync(ui.display, 0)
            time.sleep(.13)
        selected = Gtk.Clipboard.get(Gdk.SELECTION_PRIMARY).wait_for_text()
        assert selected == "אבג", repr(selected)
        print("Joined glyph coverage, RTL drag and copy, four z layers and Sixel cuts passed")
    finally:
        proc.terminate()
        proc.wait(timeout=4)


def hardware(binary):
    """Sample only the test child's X11 window. No input or clipboard operations."""
    from PIL import Image
    from io import BytesIO

    spec = importlib.util.spec_from_file_location("ui", Path(__file__).with_name("window-check.py"))
    ui = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ui)
    with tempfile.TemporaryDirectory() as home:
        env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home, XDG_STATE_HOME=home)
        env.pop("WAYLAND_DISPLAY",None)
        env.pop("WAYLAND_SOCKET",None)
        config = Path(home) / "settings.toml"
        config.write_text('bidi=true\npadding=8\nfont="Hack"\nfont_size=16.0\nline_height=1.32\n')
        ui.app = sp.Popen([binary, "--grid", "76x22", "--config", config, "-e",
                           sys.executable, "-I", __file__, "--child"], env=env)
        try:
            window = next(iter(ui.wait(ui.windows)))
            time.sleep(.65)
            assert window in ui.windows()
            png = sp.check_output(["import", "-window", str(window), "png:-"],timeout=5)
            verify_pixels(Image.open(BytesIO(png)).convert("RGB").crop((8,45,388,265)))
            x = ui.X
            x.XGetImage.restype = c.c_void_p
            colors = {0xff0000: "R", 0x00ff00: "G", 0x0000ff: "B"}
            sequence = ""
            end = time.monotonic()+3
            while time.monotonic()<end:
                assert ui.app.poll() is None
                raw = x.XGetImage(ui.display, ui.L(window), 44, 310, 1, 1, ui.L(-1), 2)
                if not raw:
                    raise RuntimeError("Cannot sample test window")
                pixel = x.XGetPixel(c.c_void_p(raw), 0, 0) & 0xFFFFFF
                x.XDestroyImage(c.c_void_p(raw))
                color = colors.get(pixel)
                if color and not sequence.endswith(color):
                    sequence += color
                if "RGBRGBRGB" in sequence:
                    break
                time.sleep(.04)
            assert "RGBRGBRGB" in sequence, sequence
            print("Hardware window glyph coverage, z layers, Sixel and animation passed", sequence)
        finally:
            ui.end()


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        child()
    elif sys.argv[1] == "--x11":
        hardware(sys.argv[2])
    elif sys.argv[1] == "--inside":
        check(sys.argv[2])
    else:
        with tempfile.TemporaryDirectory() as home:
            env = dict(PATH=os.environ["PATH"], HOME=home, XDG_RUNTIME_DIR=home,
                       LANG="C.UTF-8", NO_AT_BRIDGE="1")
            for name in ("VK_DRIVER_FILES", "DRI_PRIME"):
                if name in os.environ:
                    env[name] = os.environ[name]
            sp.run(["xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
                    sys.executable, "-IB", __file__, "--inside", str(Path(sys.argv[1]).resolve())],
                   env=env, check=True, timeout=16)
