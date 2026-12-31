#!/usr/bin/env python3
"""Exercise Kitty local transfers on a private Xvfb with temporary fixtures.
Optionally pass a kitten binary to check actual icat auto-detection and display.
"""
import base64
import json
import os
from pathlib import Path
import select
import subprocess as sp
import sys
import tempfile
import time
import traceback
import tty
import zlib

SCRIPT = Path(__file__).resolve()
BAD = b"EBADF:Failed to read image file"


def request(header, payload=b"", expected=b"OK"):
    data = b"\033_G" + header.encode() + b";" + base64.b64encode(payload).rstrip(b"=") + b"\033\\"
    os.write(1, data)
    reply = b""
    while len(reply) < 512 and not reply.endswith(b"\033\\"):
        if not select.select([0], [], [], 2)[0]:
            raise TimeoutError(header, reply)
        reply += os.read(0, 512)
    assert reply.startswith(b"\033_Gi=") and reply.endswith(b";" + expected + b"\033\\"), (header, reply)


def test(root, enabled, client):
    if "xvfb-run." not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("The pixel checks need a private display")
    from PIL import Image, ImageGrab
    tty.setraw(0)

    def pixel(x=45, y=65):
        return ImageGrab.grab(bbox=(x, y, x+1, y+1), xdisplay=os.environ["DISPLAY"]).getpixel((0, 0))

    def colors(expected):
        end = time.monotonic() + 4
        seen = ""
        while time.monotonic() < end:
            rgb = pixel()
            c = {(255, 0, 0): "R", (0, 255, 0): "G", (0, 0, 255): "B"}.get(rgb, "")
            if c and not seen.endswith(c):
                seen += c
            if expected in seen:
                return
            time.sleep(.035)
        raise AssertionError((seen, expected, rgb))

    os.write(1, b"\033[?25l\033[H\033]4;1;#ff0000\007")
    request("a=T,i=51,f=8,s=1,v=1,c=8,r=2,C=1", bytes([1]))
    colors("R")
    os.write(1, b"\033]4;1;#00ff00\007")
    colors("G")
    request("a=T,i=52,f=16,s=1,v=1,c=8,r=2,C=1", bytes([21, 255]))
    colors("B")
    request("a=T,i=52,f=16,s=1,v=1,c=8,r=2,C=1", bytes([21, 0]))
    colors("G")
    os.write(1, b"\033_Ga=d,d=A\033\\")
    folder = root / "images"
    folder.mkdir()
    raw = folder / "test.rgb"
    raw.write_bytes(b"pad\xff\0\0end")
    header = "a=T,i=3,C=1,f=24,s=1,v=1,t=f,O=3,S=3"
    request(header, bytes(raw), b"OK" if enabled else BAD)
    assert raw.read_bytes() == b"pad\xff\0\0end"
    with tempfile.NamedTemporaryFile(dir=root, prefix="tty-graphics-protocol-", delete=False) as f:
        f.write(b"\xff\0\0")
    request("a=q,i=9,t=t,f=24,s=1,v=1", os.fsencode(f.name), b"OK" if enabled else BAD)
    assert Path(f.name).exists() != enabled
    with tempfile.NamedTemporaryFile(dir="/dev/shm", prefix="icat-", delete=False) as f:
        f.write(zlib.compress(b"\xff\0\0"))
    item = Path(f.name)
    try:
        request("a=q,i=8,t=s,f=24,o=z,s=1,v=1", b"/" + item.name.encode(), b"OK" if enabled else BAD)
        assert item.exists() != enabled
    finally:
        item.unlink(missing_ok=True)
    if enabled:
        link = folder / "link"
        link.symlink_to(raw.name)
        request(header, bytes(link))
        request("a=q,i=3,t=f,f=24,s=1,v=1,S=12", bytes(raw), BAD)
        request("a=f,i=3,f=24,s=1,v=1,t=f,O=3,S=3,z=200", bytes(raw))
        os.write(1,b"\033_Ga=a,i=3,s=1,c=2\033\\")
        assert not select.select([0],[],[],.1)[0]
        request("a=p,i=3,C=1")
        # A local read must fail uniformly and never block on a FIFO.
        other = root / "outside"
        other.write_bytes(raw.read_bytes())
        escaped = folder / "external"
        escaped.symlink_to("../outside")
        fifo = folder / "pipe"
        os.mkfifo(fifo)
        for file in (other, escaped, folder / "missing", fifo, folder):
            request(header, bytes(file), BAD)
        request("a=q,i=3,t=t,f=24,s=1,v=1,O=3,S=3", bytes(other), BAD)
        assert other.exists()
        request("a=p,i=3,C=1")

    if client:
        def icat(*args):
            p = sp.run([client, "icat", "--stdin=no", "--detection-timeout=3", *args],
                       stderr=sp.PIPE, timeout=7)
            assert p.returncode == 0, (args, p.stderr)
            return p.stderr.strip()
        mode = icat("--detect-support")
        assert mode == (b"memory" if enabled else b"stream"), mode
        for i, method in enumerate(["stream", "detect"] + (["file", "memory"] if enabled else []), 20):
            icat("--transfer-mode=" + method, "--image-id=" + str(i),
                 "--place=16x5@0x0", SCRIPT.parents[1] / "docs/images/graphics.png")
            request(f"a=p,i={i},C=1")
            os.write(1, f"\033_Ga=d,d=I,i={i}\033\\".encode())
        frames = [Image.new("RGB", (80, 42), c) for c in ("red", "lime", "blue")]
        animation = folder / "test.gif"
        frames[0].save(animation, save_all=True, append_images=frames[1:], duration=180, loop=0)
        for i, method in enumerate(["stream"] + (["file", "memory"] if enabled else []), 90):
            os.write(1, b"\033[H\033_Ga=d,d=A\033\\")
            icat("--transfer-mode=" + method, "--image-id=" + str(i),
                 "--place=8x2@0x0", animation)
            colors("RGBRGB")
            assert not select.select([0],[],[],.1)[0], "unexpected reply to icat"
    (root / "passed").touch()


def run(binary, enabled, client):
    with tempfile.TemporaryDirectory(prefix="ember-transport-") as directory:
        root = Path(directory)
        config = root / "config.toml"
        config.write_text('kitty_local_transfers=true\nkitty_image_directory=' +
                          json.dumps(str(root / "images")) + '\n' if enabled else "")
        env = dict(PATH=os.environ["PATH"], HOME=directory, XDG_RUNTIME_DIR=directory,
                   TMPDIR=directory, LANG="C.UTF-8", NO_AT_BRIDGE="1")
        if "VK_DRIVER_FILES" in os.environ:
            env["VK_DRIVER_FILES"] = os.environ["VK_DRIVER_FILES"]
        cmd = ["xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
               binary, "--config", config, "--grid", "80x28", "-e", sys.executable,
               "-IB", SCRIPT, "--child", root, str(int(enabled)), client]
        sp.run(cmd, env=env, cwd=root, check=True, timeout=28)
        if (root / "error").exists():
            raise RuntimeError((root / "error").read_text())
        assert (root / "passed").exists()
        print("Kitty transports passed", "enabled" if enabled else "disabled",
              "including kitten icat" if client else "with protocol fixtures", flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        try:
            test(Path(sys.argv[2]), bool(int(sys.argv[3])), sys.argv[4])
        except Exception:
            (Path(sys.argv[2]) / "error").write_text(traceback.format_exc())
            raise
    else:
        for enabled in (False, True):
            run(Path(sys.argv[1]).resolve(), enabled,
                str(Path(sys.argv[2]).resolve()) if len(sys.argv) > 2 else "")
