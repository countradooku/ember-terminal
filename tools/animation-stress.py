#!/usr/bin/env python3
"""Run as an Ember child with a new log path. Clears the viewport.

Fill the 32 MiB screen budget with 128 frames, check the next frame fails,
play a few frames, then delete and repeat. RSS is sampled after deletion.
"""
import argparse
import base64
import os
from pathlib import Path
import select
import termios
import time
import tty
import zlib


def command(keys, payload=b"", expected=b"OK"):
    msg = memoryview(b"\033_Gi=183," + keys + b";" + payload + b"\033\\")
    while msg:
        msg = msg[os.write(1, msg):]
    if expected is None:
        return
    reply = b""
    while len(reply) < 256 and not reply.endswith(b"\033\\"):
        if not select.select([0], [], [], 3)[0]:
            raise TimeoutError(keys)
        reply += os.read(0, 256)
    prefix = b"\033_Gi=183"
    if not reply.startswith(prefix) or not reply.partition(b";")[2].startswith(expected):
        raise RuntimeError(keys, reply)


def sample():
    parent = Path("/proc") / str(os.getppid())
    rss = next(line for line in (parent / "status").read_text().splitlines()
               if line.startswith("VmRSS:"))
    return int(rss.split()[1]), len(list((parent / "fd").iterdir()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--cycles", type=int, default=20)
    args = parser.parse_args()
    if args.cycles < 1:
        parser.error("--cycles must be positive")
    colors = [base64.b64encode(zlib.compress(bytes([n, 64, 255 - n]) * 256**2))
              for n in range(128)]
    with args.log.open("x") as log:
        saved = termios.tcgetattr(0)
        try:
            tty.setraw(0)
            os.write(1, b"\033[2J\033[H")
            for cycle in range(args.cycles):
                command(b"a=T,s=256,v=256,f=24,C=1,o=z", colors[0])
                for payload in colors[1:]:
                    command(b"a=f,s=256,v=256,f=24,z=12,o=z", payload)
                command(b"a=f,s=256,v=256,f=24,o=z", colors[0], b"ENOSPC")
                command(b"a=a,s=3,c=1,r=1,z=12", expected=None)
                time.sleep(.095)
                command(b"a=d,d=I", expected=None)
                command(b"a=a,s=1", expected=b"ENOENT")
                time.sleep(.05)
                print(cycle + 1, *sample(), file=log, flush=True)
            print("ok", file=log)
        finally:
            termios.tcsetattr(0, termios.TCSANOW, saved)
