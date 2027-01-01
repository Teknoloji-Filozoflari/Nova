# GEÇİCİ: kabuğu sahte terminalde açar, Ctrl+G'ye basar, tar örneğini seçer.
import os,pty,select,struct,fcntl,termios,sys,time,re
sh=sys.argv[1]; here=os.path.dirname(os.path.abspath(__file__))
cmd={'bash':['bash','--noprofile','--rcfile',here+'/ayar.bash','-i'],
     'zsh':['zsh','-f','-i'],'fish':['fish','-N','-i']}[sh]
pid,fd=pty.fork()
if pid==0:
    os.environ['TERM']='xterm-256color'; os.execvp(cmd[0],cmd)
fcntl.ioctl(fd,termios.TIOCSWINSZ,struct.pack('HHHH',40,110,0,0))
out=b''
def read(t):
    global out
    end=time.time()+t
    while time.time()<end:
        if select.select([fd],[],[],.1)[0]:
            try: d=os.read(fd,65536)
            except OSError: return
            out+=d
            if b'\x1b[6n' in d: os.write(fd,b'\x1b[1;1R')
            if b'\x1b[c' in d or b'\x1b[0c' in d: os.write(fd,b'\x1b[?1;2c')
def send(s,t): os.write(fd,s.encode()); read(t)
read(3)
if sh!='bash': send(f'source {here}/ayar.{sh}\r',2)
send('echo BAS',.5); send(' ',.5); send('\x07',6); n=len(out); send('tar',2); send('\r',2); send('\r',3); send('\r',2)
last=re.sub(r'\x1b\[[0-9;?]*[a-zA-Z]','',out[n:].decode(errors='replace'))
ok='BAS tar -xzf project.tar.gz' in last
print(sh,'Ctrl+G satıra yazdı:',ok)
if not ok: print(repr(last[-1500:]))
os.write(fd,b'exit\r')
