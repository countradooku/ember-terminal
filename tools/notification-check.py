#!/usr/bin/env python3
"""Check OSC notifications on a private D-Bus without posting any desktop alerts."""
from pathlib import Path
import subprocess as sp
import os, sys, tempfile, time

SCRIPT=Path(__file__).resolve()

def probe():
    time.sleep(.2)
    os.write(1,b'\033]9;Build complete\007'*64)
    time.sleep(1.3)
    os.write(1,b'\033]9;4;1;73\033\\\033]9;4;8;80\007')
    os.write(1,b'\033]777;notify;Tests;3 < 4 & ok; stage 2\033\\')
    time.sleep(1.2)
    os.write(1,b'\033]133;D;11\007\033]133;C\007\033]133;D;0\007')
    os.write(1,b'\033]133;C;cmdline_url=ignored\007')
    time.sleep(.35)
    os.write(1,b'\033]133;D;3\007\033]133;D;3\007')
    time.sleep(.55)

def check(binary,enabled):
    from gi.repository import Gio, GLib
    name='org.freedesktop.Notifications'
    xml='<node><interface name="'+name+'"><method name="Notify">'
    xml+=''.join('<arg type="'+t+'" direction="in"/>' for t in ('s','u','s','s','s','as','a{sv}','i'))
    xml+='<arg type="u" direction="out"/></method></interface></node>'
    bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    node=Gio.DBusNodeInfo.new_for_xml(xml)
    received=[]
    def notify(conn,sender,path,iface,method,args,invocation):
        app,replace,icon,summary,body,actions,hints,expire=args.unpack()
        received.append((app,summary,body,actions))
        invocation.return_value(GLib.Variant('(u)',(len(received),)))
    obj=bus.register_object('/org/freedesktop/Notifications',node.interfaces[0],notify,None,None)
    owner=Gio.bus_own_name_on_connection(bus,name,Gio.BusNameOwnerFlags.NONE,None,None)
    with tempfile.TemporaryDirectory() as tmp:
        base=Path(tmp)
        config=base/'settings.toml'
        config.write_text(('desktop_notifications=true\nnotify_on_command_finish="always"\n'
                           'notify_on_command_finish_after_ms=200\n'
                           'notify_on_command_finish_action="both"\n') if enabled else '')
        loop=GLib.MainLoop()
        proc=sp.Popen([binary,'--config',config,'--grid','70x10','-e',sys.executable,'-I',SCRIPT,'probe'],cwd=base)
        end=time.monotonic()+10
        def poll():
            if proc.poll() is not None or time.monotonic()>end:
                loop.quit()
                return False
            return True
        GLib.timeout_add(50,poll)
        try:
            loop.run()
        finally:
            Gio.bus_unown_name(owner)
            bus.unregister_object(obj)
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=4)
        print('Enabled',enabled,'messages',received,flush=True)
        assert proc.returncode==0
        if enabled:
            _, heading, body, actions = received.pop()
            assert heading == 'Ember · Command finished' and not actions
            assert body.startswith('Command exited with status 3 after ') and 'ignored' not in body
        assert received==([('Ember','Ember · Build complete','',[]),
                           ('Ember','Ember · Tests','3 &lt; 4 &amp; ok; stage 2',[])] if enabled else [])
if __name__=='__main__':
    if sys.argv[1]=='probe':
        probe()
    elif sys.argv[1]=='private':
        check(Path(sys.argv[2]),sys.argv[3]=='on')
    else:
        for mode in ('off','on'):
            sp.run(['dbus-run-session','--',sys.executable,'-I',SCRIPT,'private',Path(sys.argv[1]).resolve(),mode],check=True)
