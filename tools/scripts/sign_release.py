"""Checks the files that GitHub built for a release and signs the list that `zurvan update` trusts. usage: sign_release.py 0.3.0
The key is read from tools/secrets and never leaves this PC."""
import hashlib,json,os,subprocess,sys,time,urllib.request
v=sys.argv[1]; Z='E:/Zurvan/'; T=Z+f'target/release-{v}/'; os.makedirs(T,exist_ok=True); U=f'https://github.com/deveguru/zurvan/releases/download/v{v}/'; N=['zurvan-windows-x64.exe','zurvan-linux-x64']
for n in N+['SHA256SUMS']:
    if not os.path.exists(T+n): d=urllib.request.urlopen(U+n,timeout=120).read(); open(T+n,'wb').write(d)
sums={n:hashlib.sha256(open(T+n,'rb').read()).hexdigest() for n in N}; said=open(T+'SHA256SUMS').read(); assert all(f'{h}  {n}' in said for n,h in sums.items()),said
assert subprocess.run([T+N[0],'version'],capture_output=True,text=True).stdout.strip()==f'zurvan {v}'
r=subprocess.run([sys.executable,Z+'tests/run.py',T+N[0]],capture_output=True,text=True,encoding='utf8'); print(r.stdout.strip().split('\n')[-1]); assert r.returncode==0,r.stdout
os.makedirs(Z+'release',exist_ok=True); L=Z+'release/latest.txt'; open(L,'w',newline='\n').write(f'version {v}\nuntil {int(time.time())+270*86400}\n'+''.join(f'{sums[n]}  {n}\n' for n in N))
subprocess.run([Z+'target/win/debug/examples/sign.exe','with',Z+'tools/secrets/release1.key',L],check=True); print(open(L).read())
