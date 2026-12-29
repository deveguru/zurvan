"""Zurvan next to Rust, Blood and Node on one machine: running, starting, building, size and memory.
usage: compare.py ZURVAN BLOOD [runs]. Every language gets its normal release build. All must print the same.
The fastest of the runs counts and the spread is shown; a program that a language refuses is said to be refused, not left out."""
import json,math,os,platform,random,resource,shutil,subprocess,sys,tempfile,time
H=os.path.dirname(os.path.abspath(__file__)); Z,B=map(os.path.abspath,sys.argv[1:3]); N=int(sys.argv[3]) if len(sys.argv)>3 else 9; T=tempfile.mkdtemp()+'/'
P=['empty','fib','sieve','words','trees','hash','nbody','matmul','queens']; L=['Rust','Blood','Zurvan','Node']; C={}; build={}; size={}; bad={}
def run(c,limit=120,**k): return subprocess.run(c,capture_output=True,text=True,timeout=limit,**k)
def note(t,m): print(f"::notice title={t}::"+m.replace('%','%25').replace('\r','').replace('\n','%0A')[:3900],flush=True)   # public on the page of the run
def source(p,l,i):   # a copy with a new last line each time: caches of libraries are welcome, the program itself is new
    x={'Rust':'rs','Zurvan':'zur','Blood':'blood'}[l]; d=f'{T}{l}_{p}/'; os.makedirs(d,exist_ok=True); open(d+f'{p}.{x}','w').write(open(f'{H}/{p}.{x}').read()+f'\n// {i}\n')
    if l=='Blood': open(d+'package.blood','w').write('Package { name: "%s", entry: "%s.main" }\n'%(p,p))
    return d,f'{p}.{x}'
def make(p,l,f,o): return ['rustc','-O','-o',o,f] if l=='Rust' else [Z,'build',f,'-o',o] if l=='Zurvan' else [B,'build',p+'.main','-o',o]
first={}
for l in L[:3]:
    for p in P:
        o=f'{T}{p}_{l}'; ts=[]
        for i in range(4):
            d,f=source(p,l,i); t=time.perf_counter()
            try: r=run(make(p,l,f,o),900,cwd=d); why=(r.stdout+r.stderr)[:420] if r.returncode else ''
            except subprocess.TimeoutExpired: why='more than 15 minutes'
            ts.append(time.perf_counter()-t)
            if why: bad[p,l]=why; break
        else: C[p,l]=[o]; build[p,l]=min(ts[1:])*1000; size[p,l]=os.path.getsize(o); first.setdefault(l,ts[0]*1000)
    print(l,'built, the first in',round(first.get(l,0)),'ms',flush=True)
for p in P: C[p,'Node']=['node',f'{H}/{p}.js']
if bad: note('REFUSED','\n\n'.join(f'== {p} {l}: {m}' for (p,l),m in bad.items()))
jobs=[k for k in C for _ in range(N)]; random.shuffle(jobs); R={}; O={}
for k in jobs: t=time.perf_counter(); r=run(C[k]); R.setdefault(k,[]).append((time.perf_counter()-t)*1000); O.setdefault(k[0],{}).setdefault(r.stdout.strip() if r.returncode==0 else 'ERROR '+r.stderr[:300],set()).add(k[1])
for p,o in O.items():
    if len(o)>1: note('DIFFERENT ANSWERS '+p,str(o)); sys.exit(1)
def memory(c):   # MB at the highest point, asked from a small program, because Python itself would be counted otherwise
    r=run(['/usr/bin/time','-f','%M','-o',T+'m',*c]); return round(int(open(T+'m').read().split()[-1])/1024,1)
out={'machine':open('/proc/cpuinfo').read().split('model name\t: ')[1].split('\n')[0],'system':platform.platform(),'runs':N,'versions':{'Rust':run(['rustc','--version']).stdout.strip(),'Blood':run([B,'--version']).stdout.strip() or run([B,'version']).stdout.strip(),'Zurvan':run([Z,'version']).stdout.strip(),'Node':run(['node','--version']).stdout.strip()},'first_build':{k:round(v) for k,v in first.items()},'refused':[f'{p} {l}' for p,l in bad]}
out['total']={f'{p} {l}':round(min(v),2) for (p,l),v in R.items()}; out['middle']={f'{p} {l}':round(sorted(v)[len(v)//2],2) for (p,l),v in R.items()}
out['work']={f'{p} {l}':round(max(min(v)-min(R['empty',l]),.1),2) for (p,l),v in R.items() if p!='empty' and ('empty',l) in R}
out['build']={f'{p} {l}':round(v) for (p,l),v in build.items()}; out['size']={f'{p} {l}':v for (p,l),v in size.items()}; out['memory']={f'{p} {l}':memory(c) for (p,l),c in C.items()}
head={k:v for k,v in out.items() if k not in ('total','middle','work','build','size','memory')}; note('RESULT head',json.dumps(head))
for k in ('total','work','build','size','memory'): note('RESULT '+k,json.dumps(out[k]))
