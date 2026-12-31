#!/usr/bin/env python3
"""Check real PTY dimensions and session geometry without injecting desktop input."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import tomllib

if sys.argv[1:] == ["child"]:
    time.sleep(.45)
    Path(os.environ["XDG_STATE_HOME"],"dims").write_text(json.dumps(list(os.get_terminal_size())))
    sys.exit(0)

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("binary",type=Path)
args.add_argument("--x11",action="store_true")
args.add_argument("--modes",action="store_true",help="Require a window manager with fullscreen and maximization")
opt=args.parse_args()
env=dict(os.environ)
env.pop("WAYLAND_DISPLAY" if opt.x11 else "DISPLAY",None)
with tempfile.TemporaryDirectory() as d:
    env["XDG_STATE_HOME"]=d
    base=Path(d)
    config=base/"config.toml"
    shell=[sys.executable,"-I",str(Path(__file__).resolve()),"child"]
    config.write_text(f"restore_session=true\nshell={json.dumps(shell)}\n")
    session=base/"hioke/last.toml"
    def run(*extra):
        (base/"dims").unlink(missing_ok=True)
        subprocess.run([opt.binary.resolve(),"--config",config,*extra],env=env,check=True,timeout=10)
        state=tomllib.loads(session.read_text())
        dims=json.loads((base/"dims").read_text())
        print(dims,state["window"],flush=True)
        return dims,state["window"]
    first,original=run("--grid","82x23")
    assert first==[82,23]
    again,restored=run()
    assert first==again and original["size"]==restored["size"]
    if opt.x11: assert original.get("position")==restored.get("position"), "X11 position drift"
    session.write_text(session.read_text().replace("[window]\n","[window]\nfont_size = 24.0\n"))
    zoomed,state=run()
    assert state["font_size"]==24 and zoomed[0]<first[0] and zoomed[1]<first[1]
    smaller,state=run("--grid","69x18")
    assert smaller==[69,18] and "font_size" not in state
    normal=session.read_text()
    if opt.modes:
        for mode in ("maximized","fullscreen"):
            session.write_text(normal.replace(mode+" = false",mode+" = true"))
            large,restored=run()
            assert restored[mode] and large[0]>smaller[0] and large[1]>smaller[1]
            assert restored["size"]==state["size"]
    config.write_text(config.read_text()+'tab_bar="auto"\nvertical_tabs=true\n')
    session.write_text(normal)
    assert run("--grid","82x23")[0]==first
    session.write_text(normal+"\n[[tabs]]"+normal.split("[[tabs]]")[1])
    assert run("--grid","82x23")[0]==first
    print("Geometry, zoom, auto tabs and grid override passed")
