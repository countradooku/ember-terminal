#!/usr/bin/env python3
"""Exercise portal actions and notification routing on a private Xvfb and session bus."""
from pathlib import Path
import importlib.util
import json
import os
import subprocess as sp
import sys
import tempfile
import time

PORTAL = "org.freedesktop.portal.Desktop"
SHORTCUTS = "org.freedesktop.portal.GlobalShortcuts"
DESKTOP = "/org/freedesktop/portal/desktop"
NOTIFY = "org.freedesktop.Notifications"
ALERTS = "/org/freedesktop/Notifications"


def shell():
    import tty
    tty.setraw(0)
    title = str(os.getpid()).encode()
    os.write(1, b"\033]2;Pane-" + title + b"\007")
    while True:
        key = os.read(0, 64)
        if key == b"a":
            os.write(1, b"\033]777;notify;Done;" + title + b"\007")
        else:
            (Path.home() / ("input-" + title.decode())).write_bytes(key)


def run(binary):
    from gi.repository import Gio, GLib
    spec = importlib.util.spec_from_file_location("clip", Path(__file__).with_name("clipboard-check.py"))
    clip = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(clip)
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    nodes, alerts, sessions, bound, errors = [], [], [], [], []
    variant = GLib.Variant
    shortcuts = {"new_tab": "CTRL+ALT+t", "previous_tab": "LOGO+F7", "new_window": "LOGO+F8"}

    def signal(path, interface, name, args):
        bus.emit_signal(None, path, interface, name, args)

    def serve(conn, sender, path, interface, method, params, invocation):
        try:
            args = params.unpack()
            if method == "GetCapabilities":
                invocation.return_value(variant("(as)", (["actions"],)))
                return
            if method == "Notify":
                assert args[5] == ["default", "Show terminal"]
                alerts.append(args[4])
                invocation.return_value(variant("(u)", (len(alerts),)))
                return
            opts = args[-1]
            client = sender[1:].replace(".", "_")
            handle = DESKTOP + "/request/" + client + "/" + opts["handle_token"]
            code = 0
            if method == "CreateSession":
                session = DESKTOP + "/session/" + client + "/" + opts["session_handle_token"]
                sessions.append(session)
                result = {"session_handle": variant("s", session)}
            else:
                assert args[0] == sessions[-1] and args[2] == ""
                assert {k: v["preferred_trigger"] for k, v in args[1]} == shortcuts
                assert all(v["description"] for k, v in args[1])
                bound.append(args[0])
                # Simulate partial approval followed by denial on reload.
                code = int(len(bound) > 1)
                result = {"shortcuts": variant("a(sa{sv})", [("new_tab", {}), ("previous_tab", {})])}
            invocation.return_value(variant("(o)", (handle,)))
            signal(handle, "org.freedesktop.portal.Request", "Response",
                   variant("(ua{sv})", (code, result)))
        except Exception as exc:
            errors.append(exc)
            invocation.return_dbus_error("org.ember.Error", "Bad request")

    for name, path, interface, methods in [
        (PORTAL, DESKTOP, SHORTCUTS, [("CreateSession", ["a{sv}"], "o"),
                                    ("BindShortcuts", ["o", "a(sa{sv})", "s", "a{sv}"], "o")]),
        (NOTIFY, ALERTS, NOTIFY, [("GetCapabilities", [], "as"),
                                  ("Notify", ["s", "u", "s", "s", "s", "as", "a{sv}", "i"], "u")]),
    ]:
        xml = f'<node><interface name="{interface}">'
        for method, params, out in methods:
            xml += f'<method name="{method}">'
            xml += "".join(f'<arg type="{t}" direction="in"/>' for t in params)
            xml += f'<arg type="{out}" direction="out"/></method>'
        node = Gio.DBusNodeInfo.new_for_xml(xml + "</interface></node>")
        nodes.append(node)
        bus.register_object(path, node.interfaces[0], serve, None, None)
        Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, None, None)

    def activate(key, session=None):
        signal(DESKTOP, SHORTCUTS, "Activated", variant("(osta{sv})", (
            session or sessions[-1], key, 100, {"activation_token": variant("s", "test-token")})))

    def click(alert=1):
        signal(ALERTS, NOTIFY, "ActivationToken", variant("(us)", (alert, "test-click")))
        signal(ALERTS, NOTIFY, "ActionInvoked", variant("(us)", (alert, "default")))

    def wait(check, timeout=4):
        deadline = time.monotonic() + timeout
        while not check():
            if errors:
                raise errors[0]
            assert time.monotonic() < deadline, (sessions, bound, alerts, check)
            GLib.MainContext.default().iteration(False)
            time.sleep(.01)

    config = Path.home() / "settings.toml"

    def configure():
        config.write_text('desktop_notifications=true\nconfirm_close=false\nshell=' +
                          json.dumps([sys.executable, "-I", __file__, "--shell"]) +
                          '\n[bindings]\nf1="Reload configuration"\n[global_shortcuts]\n' +
                          "".join(f'{k}="{v}"\n' for k, v in shortcuts.items()))

    configure()
    proc = sp.Popen([binary, "--grid", "80x14", "--config", config])
    try:
        wait(lambda: bound)
        time.sleep(.5)
        ui, window = clip.isolated_window(proc)

        def title():
            name = sp.check_output(["xprop", "-id", hex(window), "_NET_WM_NAME"], text=True)
            return name.partition("Pane-")[2].split(" ")[0]

        wait(title)
        first = title()
        ui.press(window, "a")
        wait(lambda: alerts)
        assert alerts == [first], (alerts, first)
        activate("new_tab", "/other/session")
        activate("new_window")
        time.sleep(.3)
        assert title() == first and len(ui.windows()) == 1
        activate("new_tab")
        wait(lambda: title() and title() != first)
        second = title()
        time.sleep(1.05)  # OSC notifications are rate limited.
        click()
        wait(lambda: title() == first)
        ui.press(window, "z")
        wait(lambda: (Path.home() / ("input-" + first)).exists())
        activate("previous_tab")
        wait(lambda: title() == second)
        click()
        time.sleep(.4)
        assert title() == second
        ui.press(window, "a")
        wait(lambda: len(alerts) == 2)
        signal(ALERTS, NOTIFY, "NotificationClosed", variant("(uu)", (2, 2)))
        activate("previous_tab")
        wait(lambda: title() == first)
        click(2)
        signal(DESKTOP, SHORTCUTS, "ShortcutsChanged",
               variant("(oa(sa{sv}))", (sessions[-1], [("new_tab", {})])))
        activate("previous_tab")
        time.sleep(.4)
        assert title() == first
        shortcuts["new_tab"] = "CTRL+ALT+n"
        configure()
        ui.press(window, "F1")
        wait(lambda: len(bound) == 2)
        activate("new_tab")
        time.sleep(.4)
        assert title() == first
        ui.press(window, "x")
        wait(lambda: (Path.home() / ("input-" + first)).read_bytes() == b"x")
        print("Desktop shortcut approval, changes, denial, notification focus and dismissal passed")
    finally:
        proc.terminate()
        proc.wait(timeout=4)


if __name__ == "__main__":
    if sys.argv[1] == "--shell":
        shell()
    elif sys.argv[1] == "--inside":
        run(sys.argv[2])
    else:
        with tempfile.TemporaryDirectory(prefix="ember-desktop-") as home:
            env = dict(PATH=os.environ["PATH"], HOME=home, XDG_RUNTIME_DIR=home,
                       XDG_STATE_HOME=home, LANG="C.UTF-8", NO_AT_BRIDGE="1")
            if "VK_DRIVER_FILES" in os.environ:
                env["VK_DRIVER_FILES"] = os.environ["VK_DRIVER_FILES"]
            sp.run(["dbus-run-session", "--", "xvfb-run", "-a", "-s", "-screen 0 1600x1080x24 -nolisten tcp",
                    sys.executable, "-IB", __file__, "--inside",
                    str(Path(sys.argv[1]).resolve())], env=env, check=True, timeout=22)
