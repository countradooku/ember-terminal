#!/usr/bin/env python3
"""Check displayed colors in an isolated Xvfb. Needs Pillow with XCB support."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def check(binary):
    from PIL import ImageGrab
    if "xvfb-run." not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("Run the outer test to isolate the display")
    child = Path(__file__).with_name("animation-demo.py").resolve()
    command = [binary, "--no-config", "--grid", "55x18", "-e", sys.executable, "-I", child]
    colors = {(255, 0, 0): "R", (0, 255, 0): "G", (0, 0, 255): "B"}
    changes = []
    proc = subprocess.Popen(command)
    start = time.monotonic()
    try:
        while proc.poll() is None and time.monotonic() - start < 10:
            capture = ImageGrab.grab(bbox=(60, 90, 61, 91), xdisplay=os.environ["DISPLAY"])
            color = colors.get(capture.getpixel((0, 0)))
            if color and (not changes or changes[-1][0] != color):
                changes.append((color, round(time.monotonic() - start, 3)))
            time.sleep(.035)
        assert proc.wait(timeout=2) == 0
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=3)
    print(changes)
    sequence = "".join(c for c, t in changes)
    assert sequence.startswith("RGBRGBRGB")
    assert sequence.endswith("GB") and changes[-1][1] - changes[-2][1] > .55


if __name__ == "__main__":
    if sys.argv[1] == "--inside":
        check(sys.argv[2])
    else:
        with tempfile.TemporaryDirectory() as home:
            env = dict(PATH=os.environ["PATH"], HOME=home, XDG_RUNTIME_DIR=home,
                       LANG="C.UTF-8")
            for name in ("VK_DRIVER_FILES", "DRI_PRIME"):
                if name in os.environ:
                    env[name] = os.environ[name]
            subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
                            sys.executable, "-I", __file__, "--inside",
                            str(Path(sys.argv[1]).resolve())], env=env, check=True, timeout=16)
