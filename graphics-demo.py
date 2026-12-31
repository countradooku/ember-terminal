#!/usr/bin/env python3
"""Display a generated scene via Kitty PNG and Sixel using the Python standard library."""
import base64, itertools, math, os, struct, sys, zlib
w,h=352,192
rgb=[bytes.fromhex(c) for c in '252544 34315e 4d4278 745593 a1689a db8292 ed9986 ffba84 ffe4a0 1c203c 14182e 101426 674682 392c57 ae648b ffd5a1'.split()]
def pixel(x,y):
    if y<125:
        if y>110+9*math.sin(x/16)+7*math.sin(x/8)+4*math.cos(x/5): return 9
        if y>99+14*math.sin(x/28)+6*math.cos(x/7)+5*math.sin(x/15): return 13
        if y>88+11*math.cos(x/27)+4*math.sin(x/9)+3*math.sin(x/5): return 12
        if (x-226)**2+(y-74)**2<33**2: return 8
        if y<55 and (x*29+y*413+x*y*3)%887==1:return 15
        return min(7,y//14)
    if y>138+x/5+3*math.sin(x/5) or y>144+(w-x)/5+5*math.cos(x/11):return 11
    if y%4==0 and abs(x-224+14*math.sin(y*3))<29+15*math.cos(y*33):return 15 if y<145 else 14
    return [13,12,13,9,13,9][(y//2+x//23)%6] if y<164 else 9
pixels=[[pixel(x,y) for x in range(w)] for y in range(h)]
def chunk(tag,body):
    return struct.pack('>I',len(body))+tag+body+struct.pack('>I',zlib.crc32(tag+body))
def landscape():
    raw=b''.join(b'\0'+b''.join(rgb[n] for n in row) for row in pixels)
    png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(raw))+chunk(b'IEND',b'')
    return png
def kitty(placement="C=1"):
    data=base64.b64encode(landscape())
    for i in range(0,len(data),4096):
        keys=f'a=T,i=100,f=100,q=2,{placement},' if i==0 else ''
        yield f'\x1b_G{keys}m={int(i+4096<len(data))};'.encode()+data[i:i+4096]+b'\x1b\\'
def sixel():
    yield f'\x1bP0;1q"1;1;{w};{h}'.encode()
    for i,color in enumerate(rgb):
        yield (f'#{i};2;'+ ';'.join(str(round(c*100/255)) for c in color)).encode()
    for y in range(0,h,6):
        if y:yield b'-'
        for color in sorted(set(itertools.chain(*pixels[y:y+6]))):
            yield f'$#{color}'.encode()
            codes=[63+sum((pixels[y+dy][x]==color)<<dy for dy in range(6)) for x in range(w)]
            for val, group in itertools.groupby(codes):
                n=len(list(group))
                yield (f'!{n}'.encode()+bytes([val])) if n>=4 else bytes([val])*n
    yield b'\x1b\\'
def virtual(out):
    # Only APC uploads need passthrough. The text grid belongs to the host app.
    def send(command):
        if os.environ.get('TMUX'):
            command=b'\033Ptmux;'+command.replace(b'\033',b'\033\033')+b'\033\\'
        out.write(command)
    out.write(b'\033[2J\033[H\033[2;4H\033[1;36mEmber\033[0m    Kitty graphics   /   Unicode placeholders')
    out.write(b'\033[4;4HFull image\033[4;44HText cutout')
    for command in kitty("U=1,c=34,r=10,p=3"):
        send(command)
    for command in kitty("P=100,Q=3,H=1,V=11,c=12,r=4,p=8"):
        send(command.replace(b'i=100,',b'i=101,'))
    marks=[chr(x) for x in (0x305,0x30d,0x30e,0x310,0x312,0x33d,0x33e,0x33f,0x346,0x34a,0x34b,0x34c,0x350,0x351,0x352,0x357,0x35b,0x363,0x364,0x365,0x366,0x367,0x368,0x369,0x36a,0x36b,0x36c,0x36d,0x36e,0x36f)]
    for y in range(10):
        for x in (4,44):
            row='\U0010eeee'+marks[y]+'\U0010eeee'*33
            if x==44 and 3<=y<=6:
                row=row[:9]+'\033[0;1;36m'+['                  ','    Live text     ','    in a pane     ','                  '][y-3]+'\033[0;38;5;100m'+'\U0010eeee'+marks[y]+marks[26]+'\U0010eeee'*7
            out.write(f'\033[{6+y};{x}H\033[38;5;100m{row}\033[0m'.encode())
    out.write(b'\033[18;20H\033[1mRelative placement\033[0m\033[19;20HAnchored to the first image\033[22;1H')
    out.flush()

if __name__=='__main__':
    if len(sys.argv)==3 and sys.argv[1]=="--png":
        with open(sys.argv[2],"xb") as f: f.write(landscape())
        sys.exit()
    if not sys.stdout.isatty():sys.exit('Run inside a graphical terminal')
    cols,rows=os.get_terminal_size()
    if cols<79 or rows<17:sys.exit('Use a larger terminal for this demo')
    out=sys.stdout.buffer
    if '--virtual' in sys.argv:
        virtual(out)
        sys.exit()
    left = max(1, (cols-76)//2+1)
    top = max(1, (rows-17)//2+1)
    def at(y, x=0):
        return f'\x1b[{top+y};{left+x}H'.encode()
    out.write(b'\x1b[2J\x1b[H\x1b]2;Graphics\x07')
    out.write(at(0)+b'\x1b[1;36mEmber\x1b[0m    Inline graphics   \x1b[90m/   352 x 192 px\x1b[0m')
    out.write(at(2)+b'\x1b[1mKitty   \x1b[0;90mPNG  /  direct transfer\x1b[0m')
    out.write(at(2,40)+b'\x1b[1mSixel   \x1b[0;90m16 colors\x1b[0m')
    out.write(at(4)+b''.join(kitty())+at(4,40)+b''.join(sixel()))
    out.write(at(15)+b"\r")
    out.flush()
