"""The same tests as WebAssembly: every answer, message and printed line must be the one of the machine code. Needs Node.
usage: page.py [zurvan] [random programs] [seed]"""
import json,os,shutil,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__)); Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; N=int(sys.argv[2]) if len(sys.argv)>2 else 200; seed=int(sys.argv[3]) if len(sys.argv)>3 else 1
if not shutil.which('node'): print('no Node here, pages not checked'); sys.exit(0)
r=lambda *a:subprocess.run(a,capture_output=True,text=True,encoding='utf8'); NOT=('does not work in a web page','not supported on this platform')
def one(a):
    f,runs=a; d=tempfile.mkdtemp(); b=r(Z,'build',f,'--target','web','--tests','-o',d)
    if b.returncode: return False,f+' build',b.stderr
    n=r('node',H+'/node.mjs',d,str(runs)); shutil.rmtree(d,ignore_errors=True)
    try: w=json.loads(n.stdout)['tests']; v=json.loads(r(Z,'test',f,'--json','--no-cache','--runs',str(runs)).stdout)['tests']
    except Exception as e: return False,f,(n.stderr+n.stdout)[-2000:]
    skip=[x for x in w if any(t in x['message'] for t in NOT)]; bad=[(x,y) for x,y in zip(w,v) if x not in skip and (x['ok'],x['message'],x['output'])!=(y['ok'],y['message'],y['output']) and not (x['message']=='too many nested calls'==y['message'][:21])]
    return not bad and len(w)==len(v),f'{os.path.basename(f)}: {len(w)-len(skip)} of {len(v)}','\n'.join(f"{x['name']}\n  page: {x['ok']} {x['message'][:300]} {x['output'][:300]}\n  here: {y['ok']} {y['message'][:300]} {y['output'][:300]}" for x,y in bad[:4])
made=[]
for k in range(max(1,N//100)):
    f=tempfile.NamedTemporaryFile('w',suffix='.zur',delete=False,encoding='utf8'); f.close(); r(sys.executable,H+'/fuzz.py',Z,'100',str(seed*1000+k),f.name); made.append(f.name)
with ThreadPoolExecutor(3) as ex: R=list(ex.map(one,[(f'{H}/{n}.zur',60) for n in ('core','fails','lib','science','formats','site','game','encode','measure','corpus','words','text2','seo')]+[(f,12) for f in made]))
for ok,n,o in R:
    if not ok: print('FAILED',n,o)
if all(x[0] for x in R): [os.unlink(f) for f in made]
print(sum(x[0] for x in R),'of',len(R),'programs answer the same in a page'); sys.exit(not all(x[0] for x in R))
