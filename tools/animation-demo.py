#!/usr/bin/env python3
"""Run in a fresh terminal. Demonstrate a client-independent Kitty animation."""
import base64
import sys
import time


def send(keys, color=None):
    data = b"" if color is None else base64.b64encode(bytes(color))
    sys.stdout.buffer.write(b"\033_Gi=73,q=2," + keys.encode() + b";" + data + b"\033\\")
    sys.stdout.buffer.flush()


print("\033[2J\033[H\033[?25l", end="", flush=True)
try:
    send("a=T,s=1,v=1,f=24,c=20,r=8,C=1", [255, 0, 0])
    send("a=f,s=1,v=1,f=24,z=250", [0, 255, 0])
    send("a=f,s=1,v=1,f=24,z=250", [0, 0, 255])
    send("a=a,s=3,r=1,z=250")
    time.sleep(2.5)
    send("a=a,s=1,c=2")
    time.sleep(0.65)
    send("a=c,r=3,c=2,C=1")
    time.sleep(0.65)
finally:
    send("a=d,d=I")
    print("\033[?25h", end="", flush=True)
