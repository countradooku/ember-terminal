#!/usr/bin/env python3
"""Check Kitty local transfers, child environments and exits on macOS.
Opens Hioke windows for a few seconds. Pass the hioke binary.
"""
import _posixshmem
import base64
import json
import mmap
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
        if not select.select([0], [], [], 3)[0]:
            raise TimeoutError(header, reply)
        reply += os.read(0, 512)
    assert reply.startswith(b"\033_Gi=") and reply.endswith(b";" + expected + b"\033\\"), (header, reply)


def segment(name, data):
    fd = _posixshmem.shm_open(name, os.O_CREAT | os.O_EXCL | os.O_RDWR, 0o600)
    os.ftruncate(fd, len(data))
    with mmap.mmap(fd, len(data)) as view:
        view[:len(data)] = data
    os.close(fd)


def exists(name):
    try:
        os.close(_posixshmem.shm_open(name, os.O_RDONLY, 0))
        return True
    except FileNotFoundError:
        return False


def test(root, enabled):
    tty.setraw(0)
    assert os.environ["TERM_PROGRAM"] == "Hioke" and "UTF-8" in os.environ["LANG"]
    answer = b"OK" if enabled else BAD
    folder = root / "images"
    folder.mkdir()
    raw = folder / "test.rgb"
    raw.write_bytes(b"pad\xff\0\0end")
    header = "a=T,i=3,C=1,f=24,s=1,v=1,t=f,O=3,S=3"
    request(header, bytes(raw), answer)
    with tempfile.NamedTemporaryFile(dir=root, prefix="tty-graphics-protocol-", delete=False) as f:
        f.write(b"\xff\0\0")
    request("a=q,i=9,t=t,f=24,s=1,v=1", os.fsencode(f.name), answer)
    assert Path(f.name).exists() != enabled
    for extra, data in (("", b"\xff\0\0"), (",o=z", zlib.compress(b"\xff\0\0"))):
        name = f"/icat-{os.getpid()}"
        segment(name, data)
        try:
            size = f",S={len(data)}" if extra else ""
            request("a=q,i=8,t=s,f=24,s=1,v=1" + extra + size, name.encode(), answer)
            assert exists(name) != enabled
        finally:
            if exists(name):
                _posixshmem.shm_unlink(name)
    if enabled:
        other = root / "outside"
        other.write_bytes(raw.read_bytes())
        (folder / "external").symlink_to("../outside")
        fifo = folder / "pipe"
        os.mkfifo(fifo)
        for file in (other, folder / "external", folder / "missing", fifo, folder):
            request(header, bytes(file), BAD)
        request("a=q,i=3,t=t,f=24,s=1,v=1,O=3,S=3", bytes(other), BAD)
        assert other.exists()
        request("a=p,i=3,C=1")
    (root / "passed").touch()


def run(binary, enabled):
    with tempfile.TemporaryDirectory(prefix="hioke-") as directory:
        root = Path(directory).resolve()
        config = root / "config.toml"
        config.write_text("restore_session = false\n" + (
            "kitty_local_transfers = true\nkitty_image_directory = "
            + json.dumps(str(root / "images")) + "\n" if enabled else ""))
        # No LANG, as when an application starts from Finder.
        env = dict(PATH=os.environ["PATH"], HOME=str(root), TMPDIR=str(root))
        start = time.monotonic()
        sp.run([binary, "--config", config, "--grid", "80x28", "-e", sys.executable,
                "-IB", SCRIPT, "--child", root, str(int(enabled))],
               env=env, cwd=root, check=True, timeout=28)
        if (root / "error").exists():
            raise RuntimeError((root / "error").read_text())
        assert (root / "passed").exists()
        print("Local transfers", "enabled" if enabled else "disabled", "passed in",
              f"{time.monotonic() - start:.1f} s", flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        try:
            test(Path(sys.argv[2]), bool(int(sys.argv[3])))
        except Exception:
            (Path(sys.argv[2]) / "error").write_text(traceback.format_exc())
            raise
    else:
        for enabled in (False, True):
            run(Path(sys.argv[1]).resolve(), enabled)
