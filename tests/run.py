"""All language checks. usage: run.py [zurvan program]"""
import json,subprocess,sys,tempfile,os
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__)); Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
r=lambda *a:subprocess.run([Z,*a],capture_output=True,text=True,encoding='utf8')
def core(f): x=r('test',f'{H}/{f}.zur','--both','--runs','300'); return x.returncode==0,f+' on both engines',x.stdout+x.stderr
def mode(w): x=subprocess.run([Z,'test',f'{H}/core.zur','--both','--runs','100','--no-cache'],capture_output=True,text=True,encoding='utf8',env=dict(os.environ,ZURVAN_WITHOUT=w)); return x.returncode==0,'core without '+w,x.stdout+x.stderr
def light(_):
    try: x=subprocess.run([Z,'test',H+'/light.zur','--no-cache'],capture_output=True,text=True,encoding='utf8',timeout=90); return x.returncode==0,'light tasks',x.stdout+x.stderr+f' exit {x.returncode}'
    except subprocess.TimeoutExpired as e: return False,'light tasks',f'not finished after 90 s {e.stdout}'
def crowd(_): x=subprocess.run([sys.executable,H+"/crowd.py",Z],capture_output=True,text=True,encoding="utf8",timeout=90); return x.returncode==0,"crowd: "+x.stdout.strip(),x.stdout+x.stderr
def live_web(_): x=subprocess.run([sys.executable,H+"/live_web.py",Z],capture_output=True,text=True,encoding="utf8",timeout=90); return x.returncode==0,"live answers: "+x.stdout.strip()[-80:],x.stdout+x.stderr
def live_zur(_): x=r("test",H+"/live.zur","--both","--no-cache"); return x.returncode==0,"live answers on both engines",x.stdout+x.stderr
def packages(_): x=subprocess.run([sys.executable,H+"/packages.py",Z],capture_output=True,text=True,encoding="utf8",timeout=120); return x.returncode==0,"packages: "+x.stdout.strip()[-60:],x.stdout+x.stderr
def wire(_): x=subprocess.run([sys.executable,H+'/wire.py',Z],capture_output=True,text=True,encoding='utf8',timeout=120); return x.returncode==0,'protocols: '+x.stdout.strip()[-60:],x.stdout+x.stderr
def tools(_): x=subprocess.run([sys.executable,H+'/tools.py',Z],capture_output=True,text=True,encoding='utf8',timeout=240); return x.returncode==0,'tools: '+x.stdout.strip()[-60:],x.stdout+x.stderr
def built(_):
    # a new project, exactly as a person starts: made, tested, built, and the built file runs without the language
    d=tempfile.mkdtemp(); X='.exe' if os.name=='nt' else ''; a=r('new',d+'/hello'); b=r('test',d+'/hello'); c=r('build',d+'/hello','-o',d+'/app'+X); x=subprocess.run([d+'/app'+X],capture_output=True,text=True,encoding='utf8') if c.returncode==0 else c
    return a.returncode==b.returncode==0 and x.stdout.strip()=='Hello, Zurvan!','a new project from start to built file',''.join(y.stdout+y.stderr for y in (a,b,c,x))
def examples(_):
    E=H+'/../examples'; bad=[(f,x.stdout+x.stderr) for f in sorted(os.listdir(E)) if f not in ('tour','gateways','services') for x in [r('test',E+'/'+f,'--both')] if x.returncode]; g=tempfile.mkdtemp()+'/g.zur'; open(g,'w').write('fn main() fails needs { Fs, Env } { for f in Env.args() { let _ = Gateway.read(Fs.read(f)?)? } }'); x=r('run',g,*[E+'/gateways/'+f for f in os.listdir(E+'/gateways') if f.endswith('.json')]); bad+=[('gateways',x.stdout+x.stderr)] if x.returncode else []; open(g,'w').write('fn main() fails needs { Fs, Env } { for f in Env.args() { let _ = Connector.read(Fs.read(f)?)? } }'); x=r('run',g,*[E+'/services/'+f for f in os.listdir(E+'/services') if f.endswith('.json')]); bad+=[('services',x.stdout+x.stderr)] if x.returncode else []; T=E+'/tour/'; bad+=[(f,x.stdout+x.stderr) for f in sorted(os.listdir(T)) for x in [r('test',T+f)] if x.returncode!=(f in ('wrong.zur','rule.zur'))]; return not bad,'tests of the examples',str(bad)
def replay(_): x=subprocess.run([sys.executable,H+'/live.py','replay',Z],capture_output=True,text=True,encoding='utf8'); return x.returncode==0,'recorded talk with Lemura',x.stdout+x.stderr
def bridge(_):
    """The bridge to the browser and the typed web, run in Node: every test of tests/js.zur must pass there."""
    import shutil,tempfile
    if not shutil.which('node'): return True,'browser bridge: no Node here, skipped',''
    d=tempfile.mkdtemp(); b=r('build',f'{H}/js.zur','--target','web','--tests','-o',d)
    if b.returncode: return False,'browser bridge: build',b.stdout+b.stderr
    n=subprocess.run(['node',H+'/node.mjs',d,'1'],capture_output=True,text=True,encoding='utf8',timeout=120); shutil.rmtree(d,ignore_errors=True)
    try: t=json.loads(n.stdout)['tests']
    except Exception: return False,'browser bridge',n.stdout+n.stderr
    bad=[x for x in t if not x['ok']]; return not bad and len(t)>=6,f'browser bridge: {len(t)-len(bad)} of {len(t)} in Node','\n'.join(x['name']+': '+x['message'] for x in bad)
def script(n):
    x=subprocess.run([sys.executable,f'{H}/{n}.py',Z],capture_output=True,text=True,encoding='utf8'); return x.returncode==0,n+': '+x.stdout.strip().split('\n')[-1],x.stdout+x.stderr
def fmt(_):
    import shutil
    d=tempfile.mkdtemp(); fs=['core','agents','fails']; out=''
    for f in fs:
        s=open(f'{H}/{f}.zur',encoding='utf8').read(); open(f'{d}/{f}.zur','w',encoding='utf8').write('\n'.join(('   '+l.strip()+'  ' if '"' not in l else l) for l in s.split('\n')))
    a=r('fmt',d); b=r('fmt','--check',d); c=r('test',d+'/core.zur','--no-cache'); same=all(''.join(open(f'{d}/{f}.zur',encoding='utf8').read().split())==''.join(open(f'{H}/{f}.zur',encoding='utf8').read().split()) for f in fs); shutil.rmtree(d)
    return b.returncode==0 and c.returncode==0 and same,'fmt',a.stdout+a.stderr+b.stdout+c.stdout+str(same)
def dbtest(_):
    d=tempfile.mkdtemp(); x=subprocess.run([Z,'test',H+'/db.zur'],capture_output=True,text=True,encoding='utf8',env=dict(os.environ,ZURVAN_DB=d+'/t.db')); return x.returncode==0,'database',x.stdout+x.stderr
def fails(vm):
    x=r('test',H+'/fails.zur','--json','--no-cache',*vm)
    try: t=json.loads(x.stdout)['tests']
    except Exception: return False,'fails',x.stdout+x.stderr
    bad=[f"{a['name']}: {a['message'] or 'passed'}" for a in t if a['ok'] or a['name'].split(' => ')[1] not in a['message']]
    return not bad,f'{len(t)} expected failures {vm}','\n'.join(bad)
def error(l):
    n,code,src=l.rstrip('\n').split('|',2); f=tempfile.NamedTemporaryFile('w',suffix='.zur',delete=False,encoding='utf8'); f.write(src); f.close()
    x=r('check','--json',f.name); os.unlink(f.name)
    try: e=json.loads(x.stdout)['errors']
    except Exception: return False,'error: '+n,x.stdout+x.stderr
    return bool(e) and e[0]['code']==code,'error: '+n,json.dumps(e,ensure_ascii=False)
with ThreadPoolExecutor(4) as ex:
    fs=[ex.submit(tools,0),ex.submit(script,'built'),ex.submit(script,'gate'),ex.submit(replay,0),ex.submit(examples,0),ex.submit(built,0),ex.submit(core,'core'),ex.submit(core,'agents'),ex.submit(core,'lib'),ex.submit(core,'science'),ex.submit(core,'formats'),ex.submit(core,'site'),ex.submit(core,'corpus'),ex.submit(core,'libs2'),ex.submit(core,'encode'),ex.submit(core,'measure'),ex.submit(core,'words'),ex.submit(core,'text2'),ex.submit(core,'seo'),ex.submit(core,'tensor'),ex.submit(script,'autodiff'),ex.submit(script,'parquet'),ex.submit(script,'warc'),ex.submit(script,'spm'),ex.submit(script,'openai_tokens'),ex.submit(script,'webdataset'),ex.submit(script,'gpu'),ex.submit(script,'exif'),ex.submit(script,'tensors'),ex.submit(script,'engines'),ex.submit(script,'tokens'),ex.submit(script,'twins'),ex.submit(script,'models'),ex.submit(script,'npm'),ex.submit(script,'browser'),ex.submit(bridge,0),ex.submit(core,'game'),ex.submit(core,'more'),ex.submit(core,'chain'),ex.submit(wire,0),ex.submit(light,0),ex.submit(crowd,0),ex.submit(packages,0),ex.submit(live_web,0),ex.submit(live_zur,0),ex.submit(script,'guide'),ex.submit(fmt,0),ex.submit(dbtest,0),ex.submit(script,'web'),ex.submit(script,'page'),ex.submit(script,'files'),ex.submit(fails,()),ex.submit(fails,('--vm',))]+[ex.submit(mode,w) for w in ('inline','thread','values','hoist','scalar','count','pack','alloc','push','uniq','switch','lists','pairs','polls','unroll','sizes','short','less','all')]+[ex.submit(error,l) for l in open(H+'/errors/list.txt',encoding='utf8') if l.strip()]
    R=[f.result() for f in fs]
for ok,n,o in R:
    if not ok:
        print('FAILED',n,'\n',o[:3000])
        if os.environ.get('GITHUB_ACTIONS'): print(f'::error title={n[:80]}::'+o[:1500].replace('%','%25').replace('\r','').replace('\n','%0A'))
print(sum(x[0] for x in R),'of',len(R),'checks passed'); sys.exit(not all(x[0] for x in R))
