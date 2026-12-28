"""Run one static Linux program in a tiny QEMU Linux. usage: run_linux.py PROGRAM [cpu] [name=file ...], extra files land in /"""
import gzip,subprocess,sys,os
T='E:/Zurvan/tools/'; W='E:/Zurvan/target/linux-run/'; os.makedirs(W,exist_ok=True)
def ent(name,data,mode,i):
    n=name.encode()+b'\0'; h=b'070701'+b''.join(b'%08X'%x for x in(i,mode,0,0,1,0,len(data),0,0,0,0,len(n),0))
    b=h+n; b+=b'\0'*(-len(b)%4); return b+data+b'\0'*(-len(data)%4)
init=b'''#!/bin/busybox sh
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t devtmpfs dev /dev
/bin/busybox ifconfig lo 127.0.0.1 up
/bin/busybox uname -a
/prog
/bin/busybox echo "EXIT=$?"
/bin/busybox poweroff -f
'''
extra=sys.argv[3:]
c=ent('init',init,0o100755,900001)+ent('prog',open(sys.argv[1],'rb').read(),0o100755,900002)+b''.join(ent(x.split('=',1)[0],open(x.split('=',1)[1],'rb').read(),0o100755,900010+i) for i,x in enumerate(extra))+ent('TRAILER!!!',b'',0,0)
c+=b'\0'*(-len(c)%512)
open(W+'initrd','wb').write(open(T+'linux-test/initramfs-virt','rb').read()+gzip.compress(c,1))
cpu=sys.argv[2] if len(sys.argv)>2 else 'qemu64'
r=subprocess.run([T+'qemu/qemu-system-x86_64.exe','-m','768','-cpu',cpu,'-display','none','-no-reboot','-net','none','-kernel',T+'linux-test/vmlinuz-virt','-initrd',W+'initrd','-append','console=ttyS0 quiet panic=-1','-serial','file:'+W+'out.txt'],timeout=90)
o=open(W+'out.txt',encoding='utf8',errors='replace').read(); print(o[-1500:]); sys.exit(0 if 'EXIT=0' in o else 1)
