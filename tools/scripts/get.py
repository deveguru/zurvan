"""Download the toolchain files in parallel, resume on failure, verify official hashes."""
import hashlib,json,re,sys,time,urllib.request
from concurrent.futures import ThreadPoolExecutor
D='E:/Zurvan/tools/downloads/'
def op(u,h={}): return urllib.request.urlopen(urllib.request.Request(u,headers={'User-Agent':'toolchain-setup',**h}),timeout=60)
def txt(u): return op(u).read().decode()
def rng(u,a,b):
    for i in range(8):
        try:
            d=op(u,{'Range':f'bytes={a}-{b}'}).read()
            if len(d)==b-a+1: return d
        except Exception as e: err=e
        time.sleep(2)
    raise SystemExit(f'failed {u} {a}')
def fetch(name,u,algo,want):
    n=int(op(u,{'Range':'bytes=0-0'}).headers['Content-Range'].split('/')[1]); c=4<<20; t=time.time()
    with ThreadPoolExecutor(6) as ex: d=b''.join(ex.map(lambda a:rng(u,a,min(a+c,n)-1),range(0,n,c)))
    got=hashlib.new(algo,d).hexdigest(); ok=got==want.lower()
    if ok: open(D+name,'wb').write(d)
    print(name,n,algo,'OK' if ok else f'BAD {got} != {want}',f'{time.time()-t:.0f}s',flush=True); return ok
J=[]
b='https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
J.append(('rustup-init.exe',b,'sha256',txt(b+'.sha256').split()[0]))
r=json.loads(txt('https://api.github.com/repos/skeeto/w64devkit/releases/tags/v2.12.1'))
a=next(x for x in r['assets'] if x['name']=='w64devkit-x64-2.12.1.7z.exe'); J.append((a['name'],a['browser_download_url'],'sha256',a['digest'].split(':')[1]))
q='https://qemu.weilnetz.de/w64/qemu-w64-setup-20261218'
J.append(('qemu-w64-setup-20261218.exe',q+'.exe','sha512',txt(q+'.sha512').split()[0]))
z=json.loads(txt('https://ziglang.org/download/index.json')); v=max((k for k in z if k!='master'),key=lambda k:tuple(map(int,k.split('.')))); w=z[v]['x86_64-windows']
print('zig',v,w['size']); J.append((w['tarball'].split('/')[-1],w['tarball'],'sha256',w['shasum']))
with ThreadPoolExecutor(4) as ex: R=list(ex.map(lambda j:fetch(*j),J))
print('ALL OK' if all(R) else 'PROBLEM'); sys.exit(not all(R))
