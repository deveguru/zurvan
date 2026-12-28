"""Run a heavy CPU job politely next to the GPU work of the other projects on this PC.
usage: zrun.py [--need GB] -- command ...
- never touches the GPU; low CPU priority (children inherit it); at most 4 compiler jobs, fewer when RAM is short
- one heavy Zurvan job at a time
- waits for enough free RAM before starting; stops its own job (exit 75) if RAM gets critical, so Windows never freezes
Builds continue from what is already compiled, so running the same command again resumes the work."""
import ctypes,msvcrt,os,subprocess,sys,time
class M(ctypes.Structure): _fields_=[('n',ctypes.c_ulong),('load',ctypes.c_ulong)]+[(k,ctypes.c_ulonglong) for k in('tp','ap','tc','ac','tv','av','ae')]
def free():
    m=M(); m.n=ctypes.sizeof(M); ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m)); return min(m.ap,m.ac)/2**30
a=sys.argv[1:]; need=3.5
if a[:1]==['--need']: need=float(a[1]); a=a[2:]
if a[:1]==['--']: a=a[1:]
if not a: sys.exit(__doc__)
os.makedirs('E:/Zurvan/target',exist_ok=True); lock=open('E:/Zurvan/target/zrun.lock','a+'); t=time.time(); said=0
def wait(why):
    global said
    if time.time()-t>900: sys.exit(f'zrun: gave up after 15 min, {why}')
    if not said: print('zrun: waiting,',why,flush=True); said=1
    time.sleep(3)
while True:
    try: lock.seek(0); msvcrt.locking(lock.fileno(),msvcrt.LK_NBLCK,1); break
    except OSError: wait('another Zurvan job is running')
while free()<need: wait(f'{free():.1f} GB free, {need} needed')
jobs=max(1,min(4,int((free()-1.5)/0.9)))
env=dict(os.environ,CARGO_BUILD_JOBS=str(jobs)); low=free()
p=subprocess.Popen(a,env=env,creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS); bad=0
while p.poll() is None:
    time.sleep(.5); f=free(); low=min(low,f); bad=bad+1 if f<1.2 else 0
    if bad>=4:
        subprocess.run(['taskkill','/PID',str(p.pid),'/T','/F'],stdout=subprocess.DEVNULL); print(f'zrun: stopped, only {f:.1f} GB free',flush=True); sys.exit(75)
print(f'zrun: jobs {jobs}, lowest free RAM {low:.1f} GB, {time.time()-t:.0f}s, exit {p.returncode}',flush=True); sys.exit(p.returncode)
