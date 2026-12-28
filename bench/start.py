"""How long a program needs that does nothing but say hi, next to other languages. usage: start.py [zurvan] [most milliseconds]"""
import os,shutil,subprocess,sys,time
H=os.path.dirname(os.path.abspath(__file__)); T=os.path.join(H,'..','target','bench')+'/'; os.makedirs(T,exist_ok=True); X='.exe' if os.name=='nt' else ''; Z=os.path.abspath(sys.argv[1]) if len(sys.argv)>1 else 'E:/Zurvan/dist/zurvan.exe'
subprocess.run([Z,'build',H+'/empty.zur','-o',T+'empty_start'+X],check=True,stdout=subprocess.DEVNULL); C={'Zurvan (built)':[T+'empty_start'+X],'Zurvan (run)':[Z,'run',H+'/empty.zur']}
if shutil.which('rustc'): subprocess.run(['rustc','-O','-o',T+'empty_start_rs'+X,H+'/empty.rs'],check=True); C['Rust']=[T+'empty_start_rs'+X]
if shutil.which('node'): C['Node']=['node',H+'/empty.js']
C['Python']=[sys.executable,'-c','print("hi")']; R={k:[] for k in C}
for _ in range(25):
    for k,c in C.items(): t=time.perf_counter(); subprocess.run(c,capture_output=True,check=True); R[k].append((time.perf_counter()-t)*1000)
print('  '.join(f'{k} {sorted(v)[len(v)//2]:.1f} ms' for k,v in R.items()))
if os.environ.get('GITHUB_ACTIONS'): print('::notice title=start on '+sys.platform+'::'+'  '.join(f'{k} {sorted(v)[len(v)//2]:.1f} ms' for k,v in R.items()))
if len(sys.argv)>2 and sorted(R['Zurvan (built)'])[12]>float(sys.argv[2]): sys.exit('too slow')
