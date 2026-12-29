"""Fetches what the workflow `compare` measured for a commit from its public page into bench/results.json. usage: results.py SHA"""
import json,os,sys,urllib.request as u
R=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..'); h=lambda x: json.loads(u.urlopen(u.Request('https://api.github.com/repos/deveguru/zurvan/'+x,headers={'User-Agent':'zurvan'}),timeout=30).read())
r=next(r for r in h('actions/runs?per_page=20')['workflow_runs'] if r['name']=='compare' and r['head_sha'].startswith(sys.argv[1])); assert r['conclusion']=='success',(r['status'],r['conclusion'])
o={}
for j in h(f"actions/runs/{r['id']}/jobs")['jobs']:
    for a in h(f"check-runs/{j['id']}/annotations?per_page=50"):
        t=a.get('title') or ''
        if t=='RESULT head': o.update(json.loads(a['message']))
        elif t.startswith('RESULT '): o[t[7:]]=json.loads(a['message'])
assert all(k in o for k in ('machine','versions','work','build','size','memory')),list(o); o['commit']=r['head_sha']; o['page']=r['html_url']; json.dump(o,open(os.path.join(R,'bench/results.json'),'w',encoding='utf8',newline='\n'),indent=1,sort_keys=True); print(o['machine'],o['versions'],o['refused'])
for k in ('work','build','size','memory'):
    print(k); [print(f'  {p:7}',*(f"{t} {o[k].get(f'{p} {t}','-')!s:>9}" for t in ('Zurvan','Rust','Blood','Node'))) for p in ('empty','fib','sieve','words','trees','hash','nbody','matmul','queens')]
