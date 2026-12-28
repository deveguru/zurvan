"""Whole program time, median of N runs, the order is mixed. Other work on this PC makes the numbers a little unsteady."""
import os,random,statistics as st,subprocess,sys,time
H=os.path.dirname(os.path.abspath(__file__)); T='E:/Zurvan/target/bench/'; os.makedirs(T,exist_ok=True); Z=os.environ.get('ZURVAN','E:/Zurvan/dist/zurvan.exe'); N=int(sys.argv[1]) if len(sys.argv)>1 else 10; os.chdir(H)
P=['fib','sieve','words','trees','hash','nbody']; C={}
for p in P:
    subprocess.run(['rustc','-O','-o',T+p+'_rs.exe',p+'.rs'],check=True); subprocess.run([Z,'build',p+'.zur','-o',T+p+'_zur.exe'],check=True,stdout=subprocess.DEVNULL)
    C[p]={'Rust':[T+p+'_rs.exe'],'Zurvan':[T+p+'_zur.exe'],'Node':['node',p+'.js'],**({'Python':[sys.executable,p+'.py']} if p in ('fib','sieve','words') else {})}
jobs=[(p,l) for p in P for l in C[p] for _ in range(2 if (p,l)==('fib','Python') else N)]; random.shuffle(jobs); R={}; O={}
for p,l in jobs: t=time.perf_counter(); o=subprocess.run(C[p][l],capture_output=True,text=True).stdout.strip(); R.setdefault((p,l),[]).append((time.perf_counter()-t)*1000); O.setdefault(p,set()).add(o)
assert all(len(o)==1 for o in O.values()),O
for p in P: print(p,'  '.join(f'{l} {st.median(R[p,l]):.0f} ms ({min(R[p,l]):.0f}-{max(R[p,l]):.0f})' for l in C[p]))
