#!/usr/bin/env python3
"""Multiwindow integration check. Run on a Linux desktop, with X11 or XWayland.
Synthetic key events are sent only to windows of the child process. All test
shells, configuration and saved state are isolated under a temporary directory.
"""
import argparse
import ctypes as c
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time
import tomllib

X = c.CDLL("libX11.so.6")
I, L, P = c.c_int, c.c_ulong, c.c_void_p
class Key(c.Structure):
    _fields_ = [('type', I), ('serial', L), ('sent', I), ('display', P),
                ('window', L), ('root', L), ('sub', L), ('time', L), ('x', I),
                ('y', I), ('xr', I), ('yr', I), ('state', c.c_uint),
                ('code', c.c_uint), ('same', I), ('pad', L * 24)]
X.XOpenDisplay.restype = P
X.XDefaultRootWindow.restype = L
display = P(X.XOpenDisplay(None))
if not display:
    raise SystemExit("X11 or XWayland required")
root = L(X.XDefaultRootWindow(display))

def active():
    target = L()
    revert = I()
    X.XGetInputFocus(display,c.byref(target),c.byref(revert))
    return target.value if target.value in windows() else None

def close_background(window):
    assert window in windows()
    class Message(c.Structure):
        _fields_ = [('type',I),('serial',L),('sent',I),('display',P),('window',L),
                    ('atom',L),('fmt',I),('data',L*5),('pad',L*20)]
    msg = Message()
    msg.type, msg.display, msg.window, msg.fmt = 33, display, window, 32
    msg.atom = X.XInternAtom(display,b'WM_PROTOCOLS',0)
    msg.data[0] = X.XInternAtom(display,b'WM_DELETE_WINDOW',0)
    X.XSendEvent(display,L(window),0,L(0),c.byref(msg))
    X.XFlush(display)

def press(window, name, release=True):
    wait(lambda:active()==window)
    for down in ([True, False] if release else [True]):
        event = Key()
        event.type = 2 if down else 3
        event.display = display
        event.window = window
        event.root = root
        event.same = 1
        event.code = X.XKeysymToKeycode(display, X.XStringToKeysym(name.encode()))
        assert event.code
        X.XSendEvent(display, L(window), 0, L(1 if down else 2), c.byref(event))
        X.XFlush(display)
        time.sleep(.025)
    time.sleep(.055)

def windows():
    prop = sp.check_output(['xprop','-root','_NET_CLIENT_LIST'], text=True)
    found = set()
    for window in prop.partition('#')[2].strip().split(', '):
        if not window.startswith('0x'):
            continue
        info = sp.run(['xprop','-id',window,'_NET_WM_PID'], capture_output=True, text=True)
        if info.stdout.strip().endswith('= '+str(app.pid)):
            found.add(int(window, 16))
    return found

def workers():
    return sum((task/'comm').read_text().startswith('pty-')
               for task in Path(f'/proc/{app.pid}/task').iterdir())

def wait(test, timeout=5):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        assert app.poll() is None, "Ember exited early"
        try:
            if result := test():
                return result
        except FileNotFoundError:
            pass
        time.sleep(.05)
    raise RuntimeError(f"Check timed out, {windows()=}, {workers()=}")

def send(window, text):
    for ch in text:
        press(window, ch)
    press(window, 'Return')

def group():
    with (base/'ember/last.toml').open('rb') as f:
        return tomllib.load(f)

def start():
    return sp.Popen([binary, '--grid', '88x24', '--config',base/'settings.toml'],
                    env=env, cwd=base)

def end():
    if app.poll() is None:
        app.terminate()
        app.wait(timeout=5)

def screenshot(window, name):
    if args.captures:
        assert window in windows()
        time.sleep(.35)
        sp.run(['import','-window',str(window),args.captures/(name+'.png')],check=True)

def log():
    return (base/'live.log').read_text().splitlines()

def ping(window, text):
    send(window,text)
    wait(lambda: log()[-1]==f'{child} {text}')
    assert Path(f'/proc/{child}').exists()
    print("Child",child,"answered",text,flush=True)

commands = [
    "New tab", "Split right", "Move tab to new window", "Move pane to window",
    "Merge all windows", "Export scrollback", "Save all windows", "Restore saved windows",
    "Close all windows", "New window", "Close window", "Move pane to new window"
]

def setup():
    (base/'settings.toml').write_text('restore_session=true\nconfirm_close=false\nshell='+
        json.dumps(['/bin/bash','--noprofile','--rcfile',str(base/'startup'),'-i'])+
        '\n[bindings]\n'+''.join(f'"f{i}"="{name}"\n' for i,name in enumerate(commands,1)))
    (base/'startup').write_text(r"""unset HISTFILE
PS1='\[\e[1;36m\]ember\[\e[0;33m\] ❯ \[\e[0m\]'
live() { python3 -I live.py; }
""")
    (base/'live.py').write_text(r"""import os
pid=os.getpid()
for i in range(60):
    print(f'History line {i:02} from process {pid}')
print('\033[2J\033[H\033[1;36mLive process\033[0m',pid)
with open('live.log','x') as out:
    print(pid,file=out,flush=True)
    while True:
        text=input('> ')
        print(pid,text,file=out,flush=True)
        print(f'\033[32mReceived\033[0m  {text}  ·  PID {pid}')
""")

def migrate():
    global child
    first = wait(lambda: next(iter(windows()),None))
    wait(lambda: workers()==1)
    press(first,'F1')
    wait(lambda: workers()==2)
    press(first,'F2')
    wait(lambda: workers()==3)
    time.sleep(.25)
    send(first,'live')
    child = int(wait(lambda:log())[0])
    ping(first,'before')
    press(first,'F3')
    second = wait(lambda: next(iter(windows()-{first}),None))
    wait(lambda: len(group().get('windows',[]))==2)
    assert workers()==3
    assert group()['windows'][1]['tabs'][0]['layout']==[-100000,0,1]
    ping(second,'detached')
    screenshot(second,'detached')
    press(second,'F6')
    output = wait(lambda:next((base/'ember').glob('export-*.txt'),None))
    data = output.read_text()
    assert f'History line 00 from process {child}' in data and 'detached' in data
    press(second,'F4')
    press(second,'Return')
    ping(first,'transferred')
    assert workers()==3
    press(first,'F5')
    wait(lambda:windows()=={first})
    ping(first,'merged')
    screenshot(first,'merged')
    press(first,'F12')
    second = wait(lambda: next(iter(windows()-{first}),None))
    ping(second,'again')
    if args.cycles:
        for i in range(args.cycles):
            original=windows()
            press(second,'F10')
            third=wait(lambda:next(iter(windows()-original),None))
            wait(lambda:workers()==4)
            press(third,'F11',False)
            wait(lambda:windows()==original and workers()==3)
            if i==0 or (i+1)%5==0:
                proc=Path(f'/proc/{app.pid}')
                rss=next(v for v in (proc/'status').read_text().splitlines() if v.startswith('VmRSS'))
                print(i+1,rss,'fds',len(list((proc/'fd').iterdir())),flush=True)
    press(second,'F7')
    wait(lambda:(base/'ember/windows.toml').exists())
    original = windows()
    press(second,'F10')
    third = wait(lambda:next(iter(windows()-original),None))
    wait(lambda:workers()==4)
    press(third,'F11',False)
    wait(lambda:windows()==original and workers()==3)
    ping(second,'survived')
    press(second,'F8')
    wait(lambda:len(windows())==4 and workers()==6)
    latest=wait(lambda:active() if active() not in original else None)
    press(latest,'F9')
    press(latest,'Escape')
    assert len(windows())==4
    close_background(first)
    wait(lambda:first not in windows() and workers()==4)
    assert Path(f'/proc/{child}').exists()
    press(latest,'F9')
    press(latest,'Return',False)
    assert app.wait(timeout=6)==0
    assert len(group()['windows'])==3
    print("Close, cancel and group save passed",flush=True)

def restore():
    wait(lambda:len(windows())==3 and workers()==4)
    print("Automatic restore passed with three windows and four PTYs",flush=True)
    current=wait(active)
    press(current,'F9')
    press(current,'Return',False)
    assert app.wait(timeout=6)==0

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary',type=Path)
    parser.add_argument('--captures',type=Path)
    parser.add_argument('--cycles',type=int,default=0,help='Additional window open/close cycles')
    parser.add_argument('--wayland',action='store_true',help='Also verify group restore on native Wayland')
    args=parser.parse_args()
    binary=args.binary.resolve()
    with tempfile.TemporaryDirectory() as tmp:
        base=Path(tmp)
        env=dict(os.environ,XDG_STATE_HOME=tmp, HOME=tmp, XDG_CONFIG_HOME=tmp)
        env.pop('WAYLAND_DISPLAY',None)
        setup()
        for test in (migrate, restore):
            app=start()
            try:
                test()
            finally:
                end()
        if args.wayland:
            env['WAYLAND_DISPLAY']=os.environ['WAYLAND_DISPLAY']
            env.pop('DISPLAY',None)
            (base/'startup').write_text('unset HISTFILE\nstty size >"native-$$"\nsleep 1.5\nexit\n')
            app=start()
            try:
                wait(lambda:len(list(base.glob('native-*')))==4)
                assert app.wait(timeout=8)==0
                print("Native Wayland restored all four shells")
            finally:
                end()
