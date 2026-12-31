#!/usr/bin/env python3
"""Exercise the quick terminal on a desktop. No keyboard events are injected.
Wayland requires layer-shell v4. X11 or XWayland requires xprop.
"""
import argparse, os, re, select, subprocess as sp, sys, tempfile, time, tty
from pathlib import Path

def child():
    tty.setraw(0)
    Path('pid').write_text(str(os.getpid()))
    while not Path('stop').exists():
        if Path('probe').exists():
            Path('probe').unlink()
            os.write(1, b'\r\n\033[36mEmber\033[0m   quick terminal    \033[6n')
            data=b''
            while not re.search(rb'\x1b\[\d+;\d+R', data):
                if not select.select([0],[],[],3)[0]:
                    raise RuntimeError('No DSR reply')
                data+=os.read(0,128)
            Path('reply').write_text(str(os.getpid()))
        time.sleep(.025)

def test(app, native, position, cycles, autohide):
    env=dict(os.environ)
    env.pop('DISPLAY' if native else 'WAYLAND_DISPLAY',None)
    owner=f'ember-check-{os.getpid()}'
    with tempfile.TemporaryDirectory() as d:
        base=Path(d)
        config=base/'settings.toml'
        config.write_text(f'quick_terminal_autohide={str(autohide).lower()}\nquick_terminal_size=23\nquick_terminal_position="{position}"\n')
        args=[app,'--class',owner,'--config',config]
        def control(mode):
            sp.run(args+['--quick-terminal='+mode],env=env,check=True,timeout=4)
        control('hide')
        trace=base/'trace'
        with trace.open('w') as log:
            proc=sp.Popen(args+['--quick-terminal','-e',sys.executable,'-I',Path(__file__).resolve(),'child'],
                          env=dict(env,WAYLAND_DEBUG='client') if native else env,
                          stderr=log,cwd=d)
        def wait(check):
            end=time.monotonic()+5
            while proc.poll() is None and time.monotonic()<end:
                if check():return
                time.sleep(.04)
            raise AssertionError(trace.read_text()[-1100:])
        def visible():
            if native:
                text=trace.read_text()
                return 'attach(wl_buffer' in text.rsplit('get_layer_surface(',1)[-1] and \
                    text.count('get_layer_surface(')>len(re.findall(r'layer_surface_v1#\d+\.destroy\(',text))
            for xid in sp.check_output(['xprop','-root','_NET_CLIENT_LIST'],env=env,text=True).partition('#')[2].strip().split(', '):
                if xid.startswith('0x'):
                    prop=sp.run(['xprop','-id',xid,'_NET_WM_PID'],env=env,capture_output=True,text=True)
                    if prop.stdout.strip().endswith(f'= {proc.pid}'):return True
            return False
        def probe():
            (base/'probe').touch()
            wait((base/'reply').exists)
            assert int((base/'reply').read_text())==pid
            (base/'reply').unlink()
        try:
            wait(lambda:visible() and (base/'pid').exists() and (base/'pid').stat().st_size>0)
            pid=int((base/'pid').read_text())
            probe()
            if native:
                text=trace.read_text()
                assert '.set_keyboard_interactivity(2)' in text
                side={'top':13,'bottom':14,'left':7,'right':11,'center':0}[position]
                assert f'.set_anchor({side})' in text
                width,height=map(int,re.search(r'layer_surface_v1#\d+\.configure\(\d+, (\d+), (\d+)\)',text).groups())
                w=0 if position in ('top','bottom') else width*23//100
                h=0 if position in ('left','right') else height*23//100
                assert f'.set_size({w}, {h})' in text
            for i in range(cycles):
                if i==0 and autohide:
                    other=sp.Popen([app,'--no-config','--grid','50x6','-e','sleep','1'],env=env)
                    try:wait(lambda:not visible())
                    finally:other.wait(timeout=5)
                else:
                    control('hide' if i%2==0 else 'toggle')
                    wait(lambda:not visible())
                probe()
                control('show' if i%2==0 else 'toggle')
                wait(visible)
                probe()
                if i in (0,cycles-1):
                    files=Path(f'/proc/{proc.pid}')
                    rss=next(v for v in (files/'status').read_text().splitlines() if v.startswith('VmRSS'))
                    print('Wayland' if native else 'X11', position, i+1, pid,rss,'fds',len(list((files/'fd').iterdir())), flush=True)
            control('hide')
            wait(lambda:not visible())
            (base/'stop').touch()
            assert proc.wait(timeout=6)==0
            print('Hidden child exit passed',flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)
if __name__=='__main__':
    if sys.argv[1:]==['child']:
        child()
    else:
        p=argparse.ArgumentParser(description=__doc__)
        p.add_argument('binary',type=Path)
        p.add_argument('--x11',action='store_true')
        p.add_argument('--autohide',action='store_true')
        p.add_argument('--position',choices=['top','bottom','left','right','center'],default='top')
        p.add_argument('--cycles',type=int,default=3)
        a=p.parse_args()
        test(a.binary.resolve(),not a.x11,a.position,a.cycles,a.autohide)
