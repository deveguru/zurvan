"""Checks the files that GitHub built for a release and signs the list that `zurvan update` trusts. usage: sign_release.py 0.3.0
The key is read from tools/secrets and never leaves this PC."""
import hashlib,json,os,subprocess,sys,time,urllib.request
v=sys.argv[1]; Z='E:/Zurvan/'; T=Z+f'target/release-{v}/'; os.makedirs(T,exist_ok=True); U=f'https://github.com/deveguru/zurvan/releases/download/v{v}/'; N=['zurvan-windows-x64.exe','zurvan-linux-x64']
def get(n): # goes on where a slow connection broke off; the sums below decide whether the file is right
    f=T+n
    if os.path.exists(f): return
    part=f+'.part'
    for i in range(40):
        have=os.path.getsize(part) if os.path.exists(part) else 0
        try:
            r=urllib.request.urlopen(urllib.request.Request(U+n,headers={'Range':f'bytes={have}-'} if have else {}),timeout=60)
            with open(part,'ab' if r.status==206 else 'wb') as o:
                while b:=r.read(1<<16): o.write(b)
            total=int((r.headers.get('Content-Range') or '/0').split('/')[1]) or int(r.headers['Content-Length'])
            if os.path.getsize(part)==total: os.replace(part,f); return
        except Exception as e: print(n,'again:',type(e).__name__,flush=True); time.sleep(2)
    sys.exit('download failed: '+n)
from concurrent.futures import ThreadPoolExecutor
with ThreadPoolExecutor(3) as ex: list(ex.map(get,N+['SHA256SUMS']))
sums={n:hashlib.sha256(open(T+n,'rb').read()).hexdigest() for n in N}; said=open(T+'SHA256SUMS').read(); assert all(f'{h}  {n}' in said for n,h in sums.items()),said
assert subprocess.run([T+N[0],'version'],capture_output=True,text=True).stdout.strip()==f'zurvan {v}'
# a release is measured with its own tests: those of the working folder may ask for what only the next one can do
S=T+'source/'; os.makedirs(S,exist_ok=True); tar=subprocess.run(['git','-C',Z,'archive',f'v{v}'],capture_output=True,check=True).stdout; subprocess.run(['tar','-xf','-','-C',S],input=tar,check=True)
r=subprocess.run([sys.executable,S+'tests/run.py',T+N[0]],timeout=600,capture_output=True,text=True,encoding='utf8'); print(r.stdout.strip().split('\n')[-1]); assert r.returncode==0,r.stdout
os.makedirs(Z+'release',exist_ok=True); L=Z+'release/latest.txt'; open(L,'w',newline='\n').write(f'version {v}\nuntil {int(time.time())+270*86400}\n'+''.join(f'{sums[n]}  {n}\n' for n in N))
subprocess.run([Z+'target/win/debug/examples/sign.exe','with',Z+'tools/secrets/release1.key',L],check=True); print(open(L).read())
