"""Fastest of 7 runs of our own programs, for comparing two builds. usage: quick.py [zurvan] [names...]"""
import os,subprocess,sys,time
H=os.path.dirname(os.path.abspath(__file__))+'/'; Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/dist/zurvan.exe'; T='E:/Zurvan/target/bench/'
for b in sys.argv[2:] or ['fib','sieve','words','trees','hash','nbody']:
    subprocess.run([Z,'build',H+b+'.zur','-o',T+b+'_q.exe'],check=True,stdout=subprocess.DEVNULL); t=[]
    for _ in range(7): a=time.perf_counter(); subprocess.run([T+b+'_q.exe'],stdout=subprocess.DEVNULL,check=True); t.append((time.perf_counter()-a)*1000)
    print(b,f'{min(t):.0f}',end='  ',flush=True)
print()
