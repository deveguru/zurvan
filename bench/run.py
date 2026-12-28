"""Speed next to Rust and Node. usage: run.py [runs] [zurvan]
Every program runs as a whole; the time of an empty program is measured too and taken away, so that `work` is what the
code itself needs. The fastest run counts, because other work on the PC can only make a run slower."""
import json,math,os,random,subprocess,sys,time
H=os.path.dirname(os.path.abspath(__file__)); T=os.path.join(H,'..','target','bench')+'/'; os.makedirs(T,exist_ok=True); X='.exe' if os.name=='nt' else ''
N=int(sys.argv[1]) if len(sys.argv)>1 else 11; Z=sys.argv[2] if len(sys.argv)>2 else 'E:/Zurvan/dist/zurvan.exe'; os.chdir(H)
P=['empty','fib','sieve','words','trees','hash','nbody','matmul','queens']; C={}
for p in P:
    if not os.path.exists(T+p+'_rs'+X) or os.path.getmtime(T+p+'_rs'+X)<os.path.getmtime(p+'.rs'): subprocess.run(['rustc','-O','-o',T+p+'_rs'+X,p+'.rs'],check=True)
    subprocess.run([Z,'build',p+'.zur','-o',T+p+'_zur'+X],check=True,stdout=subprocess.DEVNULL)
    C[p]={'Rust':[T+p+'_rs'+X],'Zurvan':[T+p+'_zur'+X],'Node':['node',p+'.js']}
jobs=[(p,l) for p in P for l in C[p] for _ in range(N)]; random.shuffle(jobs); R={}; O={}
for p,l in jobs: t=time.perf_counter(); o=subprocess.run(C[p][l],capture_output=True,text=True).stdout.strip(); R.setdefault((p,l),[]).append((time.perf_counter()-t)*1000); O.setdefault(p,set()).add(o)
assert all(len(o)==1 for o in O.values()),O
B={k:min(v) for k,v in R.items()}; W={(p,l):max(B[p,l]-B['empty',l],.1) for p in P[1:] for l in C[p]}
print('start:  '+'  '.join(f"{l} {B['empty',l]:.1f} ms" for l in C['empty']))
for p in P[1:]: print(f'{p:8}','  '.join(f'{l} {W[p,l]:6.1f} ms' for l in C[p]),f"  Zurvan/Rust {W[p,'Zurvan']/W[p,'Rust']:.2f}")
for l in ('Zurvan','Node'): print(f'{l} takes on average (geometric)',f"{math.exp(sum(math.log(W[p,l]/W[p,'Rust']) for p in P[1:])/len(P[1:])):.2f} times the time of Rust")
json.dump({f'{p} {l}':round(v,2) for (p,l),v in W.items()},open(T+'last.json','w'))
