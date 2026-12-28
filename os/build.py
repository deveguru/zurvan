"""Makes the start image of Zurvan OS: one Zurvan program and three drivers. usage: build.py [test]"""
import gzip,json,os,re,subprocess,sys,time,urllib.request,zlib
Z='E:/Zurvan/'; T=Z+'target/os/'; os.makedirs(T,exist_ok=True)
def entry(name,data,mode,i,dev=(0,0)):
    n=name.encode()+b'\0'; h=b'070701'+b''.join(b'%08X'%x for x in(i,mode,0,0,1,0,len(data),0,0,dev[0],dev[1],len(n),0)); b=h+n; b+=b'\0'*(-len(b)%4); return b+data+b'\0'*(-len(data)%4)
raw=zlib.decompressobj(31).decompress(open(Z+'tools/linux-test/initramfs-virt','rb').read()); ko={}; i=0
while raw[i:i+6]==b'070701':
    f=[int(raw[i+6+8*k:i+14+8*k],16) for k in range(13)]; n=raw[i+110:i+109+f[11]].decode(); j=(i+110+f[11]+3)&~3; m=re.search(r'/(failover|net_failover|virtio_net)\.ko$',n)
    if m: ko[m[1]]=raw[j:j+f[6]]
    i=(j+f[6]+3)&~3
assert len(ko)==3,ko.keys()
subprocess.run([Z+'dist/zurvan.exe','build',Z+'os/init.zur','-o',T+'init','--target','linux'],check=True)
D=0o40755; out=b''.join(entry(d,b'',D,10+k) for k,d in enumerate(['dev','proc','sys','data','drivers']))+entry('dev/console',b'',0o20600,30,(5,1))+entry('dev/null',b'',0o20666,31,(1,3))+entry('init',open(T+'init','rb').read(),0o100755,40)+b''.join(entry(f'drivers/{k}.ko',v,0o100644,50+x) for x,(k,v) in enumerate(ko.items()))+entry('TRAILER!!!',b'',0,0)
open(T+'zurvan-os.img','wb').write(gzip.compress(out,6)); print(f"zurvan-os.img {os.path.getsize(T+'zurvan-os.img')/1e6:.1f} MB")
if sys.argv[1:]==['test']:
    port=18080; p=subprocess.Popen([Z+'tools/qemu/qemu-system-x86_64.exe','-m','256','-cpu','qemu64','-display','none','-no-reboot','-kernel',Z+'tools/linux-test/vmlinuz-virt','-initrd',T+'zurvan-os.img','-append','console=ttyS0 quiet panic=-1 ZURVAN_HOST=0.0.0.0 ZURVAN_DB=/data/os.db HOME=/data','-netdev',f'user,id=n,hostfwd=tcp:127.0.0.1:{port}-:80','-device','virtio-net-pci,netdev=n','-serial','file:'+T+'console.txt'])
    op=urllib.request.build_opener(urllib.request.ProxyHandler({})); u=f'http://127.0.0.1:{port}'; ok=False
    try:
        for _ in range(80):
            try: s=json.load(op.open(u+'/',timeout=3)); ok=True; break
            except Exception: time.sleep(.5)
            if p.poll() is not None: break
        if ok:
            print(json.dumps(s)); print('files:',op.open(u+'/files',timeout=5).read().decode()); assert s['first_program'] and s['programs']==1,s
            try: op.open(urllib.request.Request(u+'/power-off',method='POST'),timeout=5); raise SystemExit('power-off without confirmation')
            except urllib.error.HTTPError as e: assert e.code==403
            try: op.open(urllib.request.Request(u+'/power-off',method='POST',headers={'x-confirm':'yes'}),timeout=5)
            except Exception: pass
            print('powered off by itself, exit',p.wait(20))
    finally:
        if p.poll() is None: p.kill()
    print(''.join(c for c in open(T+'console.txt',encoding='utf8',errors='replace').read()[-900:] if c.isprintable() or c=='\n')); sys.exit(not ok)
