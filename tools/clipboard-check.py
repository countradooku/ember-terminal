#!/usr/bin/env python3
"""Exercise the actual X11 clipboard and export bindings on a private Xvfb display."""
import ctypes as c
import importlib.util
import os
import json
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time

CONFIG = """
[bindings]
f1 = "Select all"
f2 = "Copy selection"
f3 = "copy_to_clipboard:vt"
f4 = "copy_to_clipboard:html"
f5 = "copy_to_clipboard:plain"
f6 = "search:needle"
f7 = "navigate_search:previous"
f8 = "end_search"
f9 = "adjust_selection:right"
f10 = "write_selection_file:copy"
f11 = "write_screen_file:paste"
f12 = "clear_screen"
"w escape" = "end_key_sequence"
"e" = "open_config:new_window"
"k" = "show_on_screen_keyboard"
"t" = "New tab"
"p" = "Previous tab"
"r" = "close_tab:right"
"o" = "close_tab:other"
"b" = "inspector:show"
"h" = "inspector:hide"
"y" = "performable:copy_to_clipboard:plain"
"i" = "unconsumed:set_surface_title:Demo"
"u" = "cursor_key:N,A"
"j" = "toggle_command_palette"
"l" = "copy_title_to_clipboard"
"""


def child():
    import tty
    tty.setraw(0)
    os.write(1,b"\033]2;Probe title\007")
    os.write(1, b"\033[?2004h\033[1;38;2;17;34;51m<mark>&\033[0m \033[8msecret\033[0m"
                b"\r\nneedle1\r\nneedle2\r\n")
    data = b""
    while len(data) < 4096:
        data += os.read(0, 512)
        (Path.home() / "paste").write_bytes(data)
        if data.endswith(b"N"):
            os.write(1,b"\033[?1h")


def isolated_window(proc):
    """Focus only a child owned by this test on a private Xvfb server."""
    if "xvfb-run." not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("Run the outer test to isolate the display")
    spec = importlib.util.spec_from_file_location("windows", Path(__file__).with_name("window-check.py"))
    ui = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ui)
    ui.app = proc
    x, ulong = ui.X, ui.L

    def windows():
        root, parent, count = ulong(), ulong(), c.c_uint()
        children = c.POINTER(ulong)()
        assert x.XQueryTree(ui.display, ui.root, c.byref(root), c.byref(parent),
                            c.byref(children), c.byref(count))
        ids = list(children[:count.value])
        x.XFree(children)
        return {wid for wid in ids if sp.run(["xprop", "-id", hex(wid), "_NET_WM_PID"],
                capture_output=True, text=True).stdout.strip().endswith("= " + str(ui.app.pid))}

    ui.windows = windows
    window = next(iter(ui.wait(windows)))
    x.XSetInputFocus(ui.display, ulong(window), 2, ulong(0))
    x.XSync(ui.display, 0)
    return ui, window


def test(binary, shell=None):
    if "xvfb-run." not in os.environ.get("XAUTHORITY", ""):
        raise RuntimeError("Run the outer test to isolate the display")
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk, Gio, GLib, Gtk
    clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
    def html():
        selection = clipboard.wait_for_contents(Gdk.Atom.intern("text/html", False))
        return selection.get_data().decode() if selection else None

    config = Path.home() / "config.toml"
    command = [binary, "--grid", "80x25", "--config", config]
    if shell:
        home = Path.home()
        (home / ".bashrc").write_text("PS1='test> '\nunset HISTFILE\n")
        (home / ".zshrc").write_text("PROMPT='test> '\nunset HISTFILE\n")
        if Path(shell).name == "zsh":
            modules = Path(shell).resolve().parents[1] / "lib64/zsh"
            if modules.is_dir():
                (home / ".zshenv").write_text('module_path=("' + str(modules) + '/$ZSH_VERSION" $module_path)\n')
        config.write_text("shell_integration=true\nshell_prompt_title=true\n"
                          "shell_prompt_cursor=true\nshell=" + json.dumps([shell]) +
                          '\n[bindings]\nf1="Select last command output"\n'
                          'f2="copy_to_clipboard:plain"\nf3="Copy tab title"\n')
    else:
        import shlex
        os.environ["VISUAL"] = shlex.join([sys.executable, "-I", __file__, "--editor", "one argument"])
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        xml = '<node><interface name="org.kde.kwin.VirtualKeyboard"><method name="forceActivate"/></interface></node>'
        node = Gio.DBusNodeInfo.new_for_xml(xml)
        keyboard = []
        def activate(conn, sender, path, interface, method, args, invocation):
            keyboard.append(method)
            invocation.return_value(None)
        bus.register_object("/VirtualKeyboard", node.interfaces[0], activate, None, None)
        Gio.bus_own_name_on_connection(bus, "org.kde.KWin", Gio.BusNameOwnerFlags.NONE, None, None)
        config.write_text(CONFIG)
        command.extend(["-e", sys.executable, "-I", __file__, "--child"])
    proc = sp.Popen(command, cwd=Path.home())
    try:
        time.sleep(.65)
        ui, window = isolated_window(proc)
        def keys(*numbers):
            for number in numbers:
                ui.press(window, "F" + str(number))

        if shell:
            ui.send(window, "pwd")
            time.sleep(.45)
            keys(1, 2)
            result = clipboard.wait_for_text()
            assert result and result.strip() == str(home), repr(result)
            if Path(shell).name != "fish":
                keys(3)
                assert clipboard.wait_for_text() == home.name
            print(Path(shell).name, "command output selection passed")
            return
        keys(1, 2)
        plain = clipboard.wait_for_text()
        assert "<mark>&" in plain and "secret" not in plain
        markup = html()
        assert "&lt;mark&gt;&amp;" in markup and "#112233" in markup and "secret" not in markup
        keys(3)
        vt = clipboard.wait_for_text()
        assert "38;2;17;34;51" in vt and vt.endswith("\033[0m") and "secret" not in vt
        keys(4)
        assert markup == html()
        keys(5)
        assert clipboard.wait_for_text() == plain and html() is None
        keys(6, 8, 9, 5)
        assert clipboard.wait_for_text() == "needle2", clipboard.wait_for_text()
        keys(6, 7, 8, 9, 5)
        assert clipboard.wait_for_text() == "needle1", clipboard.wait_for_text()
        keys(10)
        saved = Path(clipboard.wait_for_text())
        assert saved.is_relative_to(Path.home()) and saved.read_text() == "needle1"
        assert saved.stat().st_mode & 0o777 == 0o600
        keys(11)
        pasted = ui.wait(lambda: (Path.home() / "paste").read_bytes())
        assert pasted.startswith(b"\033[200~'") and pasted.endswith(b"'\033[201~")
        screen = Path(pasted[7:-7].decode())
        assert screen.is_relative_to(Path.home()) and screen.read_text() == plain
        keys(12, 1, 5)
        assert not clipboard.wait_for_text().strip()
        def press(*names):
            for name in names:
                ui.press(window, name)

        press("w", "Escape")
        assert (Path.home() / "paste").read_bytes() == pasted + b"w"
        press("y","i","l")
        assert clipboard.wait_for_text()=="Probe title"
        press("u","u","j","j","z")
        keys(1)
        press("y")
        assert (Path.home() / "paste").read_bytes()==pasted+b"wyiNAz"
        press("b", "b", "h", "h", "k")
        end = time.monotonic() + 2
        while not keyboard and time.monotonic() < end:
            GLib.MainContext.default().iteration(False)
            time.sleep(.01)
        assert keyboard == ["forceActivate"]
        press("e")
        editor = Path.home() / "editor"
        ui.wait(editor.exists)
        assert json.loads(editor.read_text()) == ["one argument", str(config)]
        ui.wait(lambda: ui.windows() == {window})

        def children():
            task = Path("/proc") / str(ui.app.pid) / "task"
            return {pid for f in task.glob("*/children") if f.exists() for pid in f.read_text().split()}

        ui.wait(lambda: len(children()) == 1)
        first = children()
        press("t", "t", "p", "r", "Escape")
        assert len(children()) == 3
        press("r", "Return")
        ui.wait(lambda: len(children()) == 2)
        press("p", "o", "Return")
        ui.wait(lambda: children() == first)
        print("Clipboard, search, exports, clear, prefix, keyboard, editor and tab groups passed")
    finally:
        proc.terminate()
        proc.wait(timeout=3)


if __name__ == "__main__":
    if sys.argv[1] == "--child":
        child()
    elif sys.argv[1] == "--editor":
        (Path.home() / "editor").write_text(json.dumps(sys.argv[2:]))
    elif sys.argv[1] == "--inside":
        test(sys.argv[2], *sys.argv[3:])
    else:
        with tempfile.TemporaryDirectory(prefix="hioke clip ") as home:
            env = dict(PATH=os.environ["PATH"], HOME=home, XDG_RUNTIME_DIR=home,
                       XDG_STATE_HOME=home, LANG="C.UTF-8", NO_AT_BRIDGE="1")
            if "VK_DRIVER_FILES" in os.environ:
                env["VK_DRIVER_FILES"] = os.environ["VK_DRIVER_FILES"]
            sp.run(["dbus-run-session", "--", "xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
                    sys.executable, "-IB", __file__, "--inside",
                    str(Path(sys.argv[1]).resolve()), *sys.argv[2:]], env=env, check=True, timeout=20)
