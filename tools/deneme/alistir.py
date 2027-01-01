# her alıştırma: hazırla → denetle (0 olmalı) → çözüm → denetle (1 olmalı) → temizle
import tomllib,subprocess,sys
field=sys.argv[1]; d=tomllib.load(open('assets/content/drills.toml','rb'))[field]
def sh(s,**k): return subprocess.run(['sh','-c',s],capture_output=True,text=True,**k)
def check(x):
    s=f"{d['setup']}\n{d['probe']} || exit 9\n"+"".join(f"if {{ {c['run']}; }} >/dev/null; then echo 1; else echo 0; fi\n" for c in x['checks'])
    r=sh(s); return r.stdout.split(), r.stderr.strip()
for x in d['drills']:
    p=sh(f"{d['setup']}\n{d['probe']} || exit 9\n{d['clean']}\n{x['prepare']}")
    import time; time.sleep(.5)
    a=check(x); r=subprocess.run(['bash','--noprofile','--norc','-c',"\n".join(x['solution'])],capture_output=True,text=True)
    b=check(x); c=sh(d['setup']+"\n"+d['clean'])
    print(x['id'],'hazırla',p.returncode,p.stderr.strip()[-200:],'| önce',a,'| çözüm',r.returncode,r.stderr[-200:],'| sonra',b,'| temizlik',c.returncode,c.stderr)
