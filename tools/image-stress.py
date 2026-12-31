import os,base64,time,tty,select,re
tty.setraw(0)
def send(b):
    v=memoryview(b)
    while v:v=v[os.write(1,v):]
def mark():
    send(b'\x1b[6n'); reply=b''
    while not reply.endswith(b'R') and select.select([0],[],[],3)[0]:reply+=os.read(0,128)
    assert reply.endswith(b'R')
def sample():
    p=f'/proc/{os.getppid()}'
    return re.search(r'VmRSS:\s*(\d+)',open(p+'/status').read()).group(1),len(os.listdir(p+'/fd'))
def picture(n):
    payload=base64.b64encode(bytes([n%255,60,120])*256*256)
    command=b'a=T,i=959,s=256,v=256,f=24,C=1,q=2,'
    for i in range(0,len(payload),4096):
        send(b'\x1b_G'+command+(b'm=1;' if i+4096<len(payload) else b'm=0;')+payload[i:i+4096]+b'\x1b\\')
        command=b''
    mark()
import sys
with open(sys.argv[1],"x") as log:
    for k in range(6):
        for i in range(50):
            picture(k*50+i)
            send(b'\x1bP0;1q#2;2;100;0;0!250~-!250~\x1b\\')
            time.sleep(.007)
            send(b'\x1b_Ga=d,d=A\x1b\\\x1b[2J\x1b[3J\x1b[H')
        mark();time.sleep(.2);print(50*(k+1),sample(),file=log,flush=True)
