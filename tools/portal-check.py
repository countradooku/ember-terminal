#!/usr/bin/env python3
"""Exercise the desktop theme watcher on an isolated bus. Needs dbus-run-session
and PyGObject. Only the test subprocess sees simulated desktop settings."""
from pathlib import Path
import os, select, subprocess, sys, tempfile, time, tty

SCRIPT = Path(__file__).resolve()

def probe(base):
    tty.setraw(0)
    def receive():
        if not select.select([0],[],[],2)[0]:
            raise RuntimeError('No theme report')
        answer=os.read(0,128)
        print(repr(answer),file=log,flush=True)
        return answer
    def bg(value):
        os.write(1,b'\033]11;?\007')
        response=receive().lower()
        assert value in response
    with (base/'replies').open('x') as log:
        for _ in range(40):
            os.write(1,b'\033[?996n')
            if receive()==b'\033[?997;2n':
                break
            time.sleep(.05)
        else:
            raise RuntimeError('Initial light preference missing')
        bg(b'f6f6/f5f5/f1f1')
        os.write(1,b'\033[?2031h\033[?2031$p')
        assert receive()==b'\033[?2031;1$y'
        (base/'switch').touch()
        assert receive()==b'\033[?997;1n'
        bg(b'0808/0909/0a0a')
        (base/'pass').touch()

def service(binary):
    from gi.repository import Gio, GLib
    name='org.freedesktop.portal.Desktop'
    path='/org/freedesktop/portal/desktop'
    interface='org.freedesktop.portal.Settings'
    xml=f'''<node><interface name="{interface}"><method name="ReadOne">
            <arg type="s" direction="in"/><arg type="s" direction="in"/>
            <arg type="v" direction="out"/></method></interface></node>'''
    bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    node=Gio.DBusNodeInfo.new_for_xml(xml)
    def read(conn,sender,p,i,m,params,invocation):
        assert params.unpack()==('org.freedesktop.appearance','color-scheme')
        invocation.return_value(GLib.Variant('(v)',(GLib.Variant('u',2),)))
    bus.register_object(path,node.interfaces[0],read,None,None)
    owner=Gio.bus_own_name_on_connection(bus,name,Gio.BusNameOwnerFlags.NONE,None,None)
    with tempfile.TemporaryDirectory() as tmp:
        base=Path(tmp)
        config=base/'settings.toml'
        config.write_text('light_theme="Daylight"\ndark_theme="Graphite"\n')
        loop=GLib.MainLoop()
        proc=subprocess.Popen([binary,'--config',config,'--grid','86x22','-e',
                               sys.executable,'-I',SCRIPT,'probe',tmp],cwd=base)
        end=time.monotonic()+10
        def poll():
            if proc.poll() is not None or time.monotonic()>end:
                loop.quit()
                return False
            if (base/'switch').exists():
                (base/'switch').unlink()
                value=GLib.Variant('(ssv)',('org.freedesktop.appearance','color-scheme',GLib.Variant('u',1)))
                bus.emit_signal(None,path,interface,'SettingChanged',value)
            return True
        GLib.timeout_add(50,poll)
        try:
            loop.run()
        finally:
            Gio.bus_unown_name(owner)
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=4)
        print((base/'replies').read_text())
        assert (base/'pass').exists() and proc.returncode==0
        print("Desktop light → dark switch, mode 2031 and OSC 11 passed")

if __name__=='__main__':
    if len(sys.argv)==2:
        subprocess.run(['dbus-run-session','--',sys.executable,'-I',SCRIPT,'private',Path(sys.argv[1]).resolve()],check=True)
    elif sys.argv[1]=='probe':
        probe(Path(sys.argv[2]))
    elif sys.argv[1]=='private':
        service(Path(sys.argv[2]))

