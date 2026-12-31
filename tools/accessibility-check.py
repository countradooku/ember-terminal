#!/usr/bin/env python3
"""AT-SPI smoke test under a private Xvfb and session bus, on Linux.

Requires Python 3.11+, PyGObject, AT-SPI 2, gdbus, xprop, dbus-run-session and xvfb-run.
"""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import tomllib


def isolated(binary):
    with tempfile.TemporaryDirectory() as home:
        env = dict(PATH=os.environ["PATH"], HOME=home, XDG_RUNTIME_DIR=home,
                   GSETTINGS_BACKEND="memory", LANG="C.UTF-8")
        if "VK_DRIVER_FILES" in os.environ:
            env["VK_DRIVER_FILES"] = os.environ["VK_DRIVER_FILES"]
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
                        "dbus-run-session", "--", sys.executable, "-I", __file__,
                        "--inside", str(Path(binary).resolve())], env=env, check=True, timeout=30)


def test(binary):
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi, GLib

    Atspi.init()
    desktop = Atspi.get_desktop(0)
    assert desktop.get_child_count() == 0

    def nodes(parent):
        for i in range(parent.get_child_count()):
            child = parent.get_child_at_index(i)
            if child:
                yield child
                yield from nodes(child)

    def wait(name, role=False):
        for _ in range(60):
            time.sleep(.075)
            while GLib.MainContext.default().iteration(False):
                pass
            try:
                for obj in nodes(desktop):
                    if (obj.get_role_name() if role else obj.get_name()) == name:
                        return obj
            except GLib.Error:
                pass  # the previous tree may disappear when a tab switches
            if proc.poll() is not None:
                raise RuntimeError(proc.returncode)
        raise TimeoutError(name)

    def click(name):
        button = wait(name)
        if not Atspi.Action.do_action(button, 0):
            raise RuntimeError(name)
        print("Activated", name, flush=True)

    config = Path.home() / "settings.toml"
    command = [sys.executable, "-I", __file__, "--child"]
    with config.open("x") as f:
        print("bidi = true", file=f)
        print("shell =", json.dumps(command), file=f)
        print('[bindings]\nf1 = "inspector:show"', file=f)
    proc = subprocess.Popen([binary, "--config", config])
    try:
        terminal = wait("terminal", True)
        time.sleep(.6)
        body = Atspi.Text.get_text(terminal, 0, -1)
        assert "Hello 👩🏾‍💻" in body and "okay" in body and "do-not-say" not in body
        assert terminal.get_caret_offset() == body.index("\n") + 1
        assert "test אבג 42 end" in body
        a = body.index("אבג")
        coords = Atspi.CoordType.WINDOW
        xs = [terminal.get_character_extents(a + i, coords).x for i in range(3)]
        assert xs[0] > xs[1] > xs[2], xs
        assert terminal.add_selection(a, a+3)
        time.sleep(.25)
        selected = Atspi.Text.get_selection(terminal, 0)
        assert (selected.start_offset,selected.end_offset) == (a,a+3)
        assert terminal.remove_selection(0)
        time.sleep(.25)
        assert terminal.get_n_selections() == 0
        picture = wait("Kitty image, 1 by 1 pixels")
        assert picture.get_role_name() == "image"
        click("New tab")
        time.sleep(.4)
        assert sum(n.get_role_name() == "page tab" for n in nodes(desktop)) == 2
        spec = importlib.util.spec_from_file_location("clip", Path(__file__).with_name("clipboard-check.py"))
        clip = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(clip)
        ui, window = clip.isolated_window(proc)
        click("Command palette")
        prompt = wait("Command")
        assert Atspi.EditableText.set_text_contents(prompt, "inspec漢 vt")
        time.sleep(.3)
        assert prompt.add_selection(6, 7)
        time.sleep(.25)
        selected = Atspi.Text.get_selection(prompt, 0)
        assert (selected.start_offset, selected.end_offset) == (6, 7)
        ui.press(window, "t")
        assert Atspi.Text.get_text(prompt, 0, -1) == "inspect vt"
        assert prompt.set_caret_offset(7)
        time.sleep(.25)
        assert prompt.get_caret_offset() == 7
        ui.press(window, "Left")
        ui.press(window, "Delete")
        assert Atspi.Text.get_text(prompt, 0, -1) == "inspec vt"
        ui.press(window, "t")
        assert Atspi.Text.get_text(prompt, 0, -1) == "inspect vt"
        click("Inspect VT events")
        click("Cells")
        click("Close inspector")
        ui.press(window, "F1")
        for control in ("VT events", "Pause", "Resume", "Clear", "Cells", "Close inspector"):
            click(control)
        click("Settings")
        click("Bidirectional text, On")
        click("Bidirectional text, Off")
        wait("Bidirectional text, On")
        click("Terminal settings")
        click("Next History lines")
        wait("History lines, 11000")
        click("Workspace settings")
        click("Next Image storage")
        wait("Image storage, 36 MiB")
        click("Local transfers, Off")
        click("Local transfers, On")
        wait("Local transfers, Off")
        click("Save")
        wait("terminal", True)
        data = tomllib.loads(config.read_text())
        assert data["bidi"] and data["scrollback"] == 11000 and data["shell"] == command
        assert data["image_storage_mib"] == 36 and not data.get("kitty_local_transfers", False)
        print("AT-SPI text, caret, concealment, RTL geometry, selection, image, palette, inspector and settings passed")
    finally:
        proc.terminate()
        proc.wait(timeout=3)


if __name__ == "__main__":
    if sys.argv[1:] == ["--child"]:
        print("Hello 👩🏾‍💻 \x1b[8mdo-not-say\x1b[0m okay", flush=True)
        print("\x1b[3;1Htest אבג 42 end\x1b[4;1H\x1b_Ga=T,i=1,s=1,v=1,f=24,C=1,q=2;AQID\x1b\\\x1b[2;1H",end="",flush=True)
        time.sleep(24)
    elif sys.argv[1:2] == ["--inside"]:
        if (os.getenv("GSETTINGS_BACKEND") != "memory"
                or not os.getenv("DBUS_SESSION_BUS_ADDRESS", "").startswith("unix:path=/tmp/dbus-")
                or os.getenv("HOME") != os.getenv("XDG_RUNTIME_DIR")):
            raise RuntimeError("Run the outer test to isolate the session")
        subprocess.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus",
                        "--object-path", "/org/a11y/bus", "--method",
                        "org.freedesktop.DBus.Properties.Set", "org.a11y.Status",
                        "IsEnabled", "<true>"], check=True)
        # Some systems normally activate the registry via the desktop systemd instance.
        reg = next((Path(p) / "at-spi2-registryd" for p in ("/usr/libexec", "/usr/lib",
                    "/usr/lib/at-spi2-core") if (Path(p) / "at-spi2-registryd").is_file()), None)
        service = subprocess.Popen([reg]) if reg else None
        try:
            time.sleep(.4)
            test(sys.argv[2])
        finally:
            if service:
                service.terminate()
                service.wait(timeout=3)
    else:
        isolated(sys.argv[1])
