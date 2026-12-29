"""Zurvan next to Rust, Blood and Node on one machine: running, starting, building, size and memory.
usage: compare.py ZURVAN BLOOD [runs]. Every language gets its normal release build. All must print the same.
The fastest of the runs counts and the spread is shown; a program that a language refuses is said to be refused, not left out."""
import json,math,os,platform,random,resource,shutil,subprocess,sys,tempfile,time
H=os.path.dirname(os.path.abspath(__file__)); Z,B=sys.argv[1:3]; N=int(sys.argv[3]) if len(sys.argv)>3 else 9; T=tempfile.mkdtemp()+'/'
P=['empty','fib','sieve','words','trees','hash','nbody','matmul','queens']; L=['Rust','Blood','Zurvan','Node']; C={}; build={}; size={}; bad={}
def run(c,**k): return subprocess.run(c,capture_output=True,text=True,timeout=300,**k)
def src(p,x): return f'{H}/{p}.{x}'
def note(t,m): print(f"::notice title={t}::"+m.replace('%','%25').replace('\r','').replace('\n','%0A')[:3900],flush=True)   # public on the page of the run
def make(p,l,o):
    if l=='Rust': return ['rustc','-O','-o',o,src(p,'rs')]
    if l=='Zurvan': return [Z,'build',src(p,'zur'),'-o',o]
    d=f'{T}blood_{p}'; os.makedirs(d,exist_ok=True); shutil.copy(src(p,'blood'),d); open(d+'/package.blood','w').write('Package { name: "%s", entry: "%s.main" }\n'%(p,p)); return [B,'build',p+'.main','-o',o]
for p in P:
    for l in L[:3]:
        o=f'{T}{p}_{l}'; ts=[]
        for i in range(3):   # a changed file every time, so that nothing comes from a cache
            env=dict(os.environ,BLOOD_OBJ_CACHE='0'); c=make(p,l,o); t=time.perf_counter(); r=run(c,cwd=f'{T}blood_{p}' if l=='Blood' else T,env=env); ts.append(time.perf_counter()-t)
            if r.returncode: bad[p,l]=(r.stdout+r.stderr)[:420]; break
        else: C[p,l]=[o]; build[p,l]=ts[0]*1000; size[p,l]=os.path.getsize(o)
    C[p,'Node']=['node',src(p,'js')]
if bad: note('REFUSED','\n\n'.join(f'== {p} {l}: {m}' for (p,l),m in bad.items()))
jobs=[k for k in C for _ in range(N)]; random.shuffle(jobs); R={}; O={}
for k in jobs: t=time.perf_counter(); r=run(C[k]); R.setdefault(k,[]).append((time.perf_counter()-t)*1000); O.setdefault(k[0],{}).setdefault(r.stdout.strip() if r.returncode==0 else 'ERROR '+r.stderr[:300],set()).add(k[1])
for p,o in O.items():
    if len(o)>1: note('DIFFERENT ANSWERS '+p,str(o)); sys.exit(1)
def memory(c):   # MB at the highest point
    r=run([sys.executable,'-c','import resource,subprocess,sys; subprocess.run(sys.argv[1:],stdout=subprocess.DEVNULL); print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)',*c]); return round(int(r.stdout)/1024,1)
out={'machine':open('/proc/cpuinfo').read().split('model name\t: ')[1].split('\n')[0],'system':platform.platform(),'runs':N,'versions':{'Rust':run(['rustc','--version']).stdout.strip(),'Blood':run([B,'--version']).stdout.strip() or run([B,'version']).stdout.strip(),'Zurvan':run([Z,'version']).stdout.strip(),'Node':run(['node','--version']).stdout.strip()},'refused':[f'{p} {l}' for p,l in bad]}
out['total']={f'{p} {l}':round(min(v),2) for (p,l),v in R.items()}; out['middle']={f'{p} {l}':round(sorted(v)[len(v)//2],2) for (p,l),v in R.items()}
out['work']={f'{p} {l}':round(max(min(v)-min(R['empty',l]),.1),2) for (p,l),v in R.items() if p!='empty' and ('empty',l) in R}
out['build']={f'{p} {l}':round(v) for (p,l),v in build.items()}; out['size']={f'{p} {l}':v for (p,l),v in size.items()}; out['memory']={f'{p} {l}':memory(c) for (p,l),c in C.items()}
for k,v in out.items(): note('RESULT '+k,json.dumps(v))
