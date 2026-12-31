#!/usr/bin/env python3
"""Compare real client detection and Kitty replies using temporary configurations."""
import base64
import json
import os
from pathlib import Path
import select
import subprocess as sp
import sys
import tempfile
import termios
import time
import tty

SCRIPT = Path(__file__).resolve()


def probe(client, log):
    result = {}
    detection = sp.run([client, "icat", "--stdin=no", "--detection-timeout=3", "--detect-support"],
                       stderr=sp.PIPE, timeout=6)
    result["detection"] = detection.stderr.decode(errors="replace").strip()
    assert detection.returncode == 0, result
    before = termios.tcgetattr(0)
    try:
        tty.setraw(0)
        def query(name, header, data=b""):
            seq = b"\033_G" + header.encode() + b";" + base64.b64encode(data) + b"\033\\\033[c"
            while seq:
                seq = seq[os.write(1, seq):]
            buf = b""
            deadline = time.monotonic() + 2
            while len(buf) < 2048 and not buf.endswith(b"c"):
                if time.monotonic() >= deadline or not select.select([0], [], [], 2)[0]:
                    raise TimeoutError(name, buf)
                buf += os.read(0, 2048)
            response, sep, _ = buf.rpartition(b"\033[?")
            assert sep, (name, buf)
            result[name] = response.decode(errors="replace")
        for fmt, pixel in [(8, b"\x01"), (16, b"\x01\xff"), (24, b"\xff\0\0"), (32, b"\xff\0\0\xff")]:
            query(str(fmt), f"a=q,f={fmt},s=1,v=1,i=10", pixel)
        query("features", "a=q,i=11,e=f,r=1,X=1")
        query("large", "a=T,i=12,C=1,f=24,s=128,v=128", b"\x44\xcc\xee" * 16384)
        query("place", "a=p,i=12,C=1")
        query("frame", "a=f,i=12,s=1,v=1,f=24", b"\x77\0\0")
        query("seek", "a=a,i=12,s=1,c=2")
        query("edit", "a=f,i=12,s=1,v=1,f=24,r=2", b"xyz")
        query("compose", "a=c,i=12,r=1,c=2,C=1")
        query("missing", "a=a,i=99,s=1")
    finally:
        termios.tcsetattr(0, termios.TCSANOW, before)
    log.write_text(json.dumps(result, indent=2))


def compare(ember, ghostty, client):
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        local = base / "local.toml"
        local.write_text("kitty_local_transfers=true\n")
        programs = {
            "ghostty": [ghostty, "--config-default-files=false", "--gtk-single-instance=false",
                        "--abnormal-command-exit-runtime=0", "--shell-integration=none"],
            "ember": [ember, "--no-config"],
            "ember-local": [ember, "--config", local],
        }
        for name, cmd in programs.items():
            dest = base / (name + ".json")
            sp.run([*cmd, "-e", sys.executable, "-IB", SCRIPT, "--child", client, dest],
                   env=dict(os.environ, XDG_CONFIG_HOME=tmp), check=True, timeout=18)
            result = json.loads(dest.read_text())
            if "error" in result:
                raise RuntimeError(result["error"])
            print(name, json.dumps(result), flush=True)
            if name.startswith("ember"):
                assert result["detection"] == ("stream" if name == "ember" else "memory")
                assert not result["seek"] and "ENOENT" in result["missing"]
                assert all(",r=2;OK" in result[k] for k in ("frame", "edit"))
                for key in result.keys() - {"detection", "missing", "seek"}:
                    assert result[key].endswith(";OK\033\\"), (name, key, result[key])


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        log = Path(sys.argv[3])
        try:
            probe(sys.argv[2], log)
        except Exception:
            import traceback
            log.write_text(json.dumps({"error": traceback.format_exc()}))
    else:
        compare(*sys.argv[1:])
