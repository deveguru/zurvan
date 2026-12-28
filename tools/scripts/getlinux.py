"""Small official Alpine kernel + initramfs, only used to test Linux programs in QEMU."""
import hashlib,urllib.request
from concurrent.futures import ThreadPoolExecutor
D='E:/Zurvan/tools/linux-test/'; B='https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/netboot-3.25.1/'
def f(n):
    for i in range(4):
        try:
            r=urllib.request.urlopen(urllib.request.Request(B+n,headers={'User-Agent':'toolchain-setup'}),timeout=60); w=int(r.headers['Content-Length']); d=r.read(); assert len(d)==w
            open(D+n,'wb').write(d); return n,w,hashlib.sha256(d).hexdigest()
        except Exception as e: err=e
    return n,'FAILED',err
with ThreadPoolExecutor(2) as ex: print(*ex.map(f,['vmlinuz-virt','initramfs-virt']),sep='\n')
