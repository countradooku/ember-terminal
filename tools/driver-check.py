#!/usr/bin/env python3
"""Exercise a Vulkan driver on Wayland or X11 using fresh windows and PTYs."""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("--backend", choices=["wayland", "x11"], required=True)
parser.add_argument("--icd", type=Path, help="Trusted local Vulkan driver manifest")
parser.add_argument("--expect-adapter", help="Require a substring of the reported Vulkan adapter name")
args = parser.parse_args()
env = os.environ.copy()
env.pop("WAYLAND_SOCKET", None)
if args.backend == "wayland":
    env.pop("DISPLAY", None)
    if not env.get("WAYLAND_DISPLAY"):
        parser.error("WAYLAND_DISPLAY is missing")
else:
    env.pop("WAYLAND_DISPLAY", None)
    if not env.get("DISPLAY"):
        parser.error("DISPLAY is missing")
if args.icd:
    env["VK_DRIVER_FILES"] = str(args.icd.resolve(strict=True))
    env.pop("VK_ICD_FILENAMES", None)

with tempfile.TemporaryDirectory() as tmp:
    for name, result in [("unicode", "153 replies OK"), ("device", "ok")]:
        log = Path(tmp) / name
        child = Path(__file__).with_name(name + "-check.py").resolve()
        cmd = [args.binary.resolve(), "--no-config", "--grid", "78x24",
               "-e", sys.executable, "-I", child, log]
        process = subprocess.run(cmd, check=True, env=env, timeout=16,
                                 stderr=subprocess.PIPE, text=True)
        print(process.stderr.strip())
        if args.expect_adapter and not any("Hioke · Vulkan · " in line and args.expect_adapter in line
                                           for line in process.stderr.splitlines()):
            raise RuntimeError(f"Expected Vulkan adapter containing {args.expect_adapter!r}")
        output = log.read_text()
        if not output.strip().endswith(result) or "Vulkan" not in process.stderr:
            raise RuntimeError(output)
        print(args.backend, name, result)
