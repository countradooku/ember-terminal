import os,tty,select,time
tty.setraw(0)
def check(b,r):
    os.write(1,b);answer=b'';end=time.time()+2
    while len(answer)<len(r) and time.time()<end and select.select([0],[],[],1)[0]:
        answer+=os.read(0,128)
    print(repr(answer),file=log,flush=True)
    assert answer==r,(r,answer)
import sys
with open(sys.argv[1],"x") as log:
    check(b'\x1b[?996n',b'\x1b[?997;1n')
    check(b'\x1b[?2031h\x1b[?2031$p',b'\x1b[?2031;1$y')
    check(b'\x1b[16t',b'\x1b[6;21;10t')
    check(b'\x1b[c',b'\x1b[?62;4c')
    check(b'\x1b_Gi=3456,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\',b'\x1b_Gi=3456;OK\x1b\\')
    check(b'\x1b_Ga=q,i=42,e=T,C=1,U=1\x1b\\',b'\x1b_Gi=42,e=T,C=1,U=1;OK\x1b\\')
    check(b'\x1b_Ga=T,i=82,p=3,U=1,c=8,r=4,s=1,v=1,f=24;AAAA\x1b\\',b'\x1b_Gi=82,p=3;OK\x1b\\')
    check(b'\x1b_Ga=p,i=82,p=4,P=82,Q=3,H=1,V=-1\x1b\\',b'\x1b_Gi=82,p=4;OK\x1b\\')
    check(b'\x1b_Ga=d,d=I,i=82,p=3\x1b\\\x1b_Ga=p,i=82\x1b\\',b'\x1b_Gi=82;ENOENT:image not found\x1b\\')
    for op in (b'f', b'a', b'c'):
        check(b'\x1b_Ga=q,i=7,e='+op+b'\x1b\\', b'\x1b_Gi=7,e='+op+b';OK\x1b\\')
    for command in (b'a=T,s=1,v=1,f=24;/wAA', b'a=f,s=1,v=1,f=24;AP8A',
                    b'a=a,r=1,z=30,s=3,v=2', b'a=a,s=1,c=2', b'a=c,r=2,c=1,C=1'):
        request = b'\x1b_Gi=7,' + command + b'\x1b\\'
        if command.startswith(b'a=a,'):
            check(request + b'\x1b[c', b'\x1b[?62;4c')
        elif command.startswith(b'a=f,'):
            check(request, b'\x1b_Gi=7,r=2;OK\x1b\\')
        else:
            check(request, b'\x1b_Gi=7;OK\x1b\\')
    check(b'\x1b_Ga=d,i=7,d=F,r=2\x1b\\\x1b_Ga=a,i=7,c=2\x1b\\',
          b'\x1b_Gi=7;ENOENT:image or frame not found\x1b\\')
    for code,initial in [(80,2),(1070,1),(8452,2)]:
        cmd=f'\x1b[?{code}'.encode()
        check(cmd+b'$p',cmd+f';{initial}$y'.encode())
        for enabled in (1,2,initial):
            check(cmd+(b'h' if enabled==1 else b'l')+cmd+b'$p',cmd+f';{enabled}$y'.encode())
    check(b'\x1b[?1;1;0S',b'\x1b[?1;0;1024S')
    check(b'\x1b[?1;3;600S',b'\x1b[?1;0;600S')
    check(b'\x1b[?1;3;1025S',b'\x1b[?1;3S')
    check(b'\x1b[?1;1S',b'\x1b[?1;0;600S')
    check(b'\x1b[?1;4S',b'\x1b[?1;0;1024S')
    check(b'\x1b[?1;2S',b'\x1b[?1;0;1024S')
    check(b'\x1b[?2;3;40;60S',b'\x1b[?2;0;40;60S')
    check(b'\x1b[?2;1S',b'\x1b[?2;0;40;60S')
    w,h=os.get_terminal_size()
    check(b'\x1b[?2;2S',f'\x1b[?2;0;{10*w};{21*h}S'.encode())
    check(b'\x1b[?2;1;0S',f'\x1b[?2;0;{10*w};{21*h}S'.encode())
    check(b'\x1b[?80h\x1b[4;6H\x1bP2;1q!40~\x1b\\\x1b[6n',b'\x1b[4;6R')
    check(b'\x1b[?80l\x1b[?8452h\x1bP2;1q!40~\x1b\\\x1b[6n',b'\x1b[5;10R')
    print("ok",file=log)
