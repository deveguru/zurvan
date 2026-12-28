"""Random programs: both engines must agree on every result, message and printed line, and free all memory. usage: fuzz.py [zurvan] [programs] [seed]. It also runs everything again without the shortcuts of the fast engine"""
import json,os,random,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; N=int(sys.argv[2]) if len(sys.argv)>2 else 300; seed=int(sys.argv[3]) if len(sys.argv)>3 else 1
R=random.Random(seed); K=['i8','i16','i32','i64','u8','u16','u32','u64']
def rng(k): b=int(k[1:]); return (0,2**b-1) if k[0]=='u' else (-2**(b-1),2**(b-1)-1)
def lit(k):
    a,b=rng(k); v=R.choice([0,1,2,3,7,b,b-1,a,a+1,R.randint(a,b),R.randint(max(a,-50),min(b,50))]); return f'id_{k}({v})'
def num(k,d,v):
    c=R.random(); mine=[n for n,t in v if t==k]
    if d>0 and R.random()<.12:
        x=R.random()
        if x<.6: return f'{R.choice(["wrap_add","wrap_sub","wrap_mul","bit_and","bit_or","bit_xor"])}({num(k,d-1,v)}, {num(k,d-1,v)})'
        return f'{R.choice(["wrap_shift_left","wrap_shift_right"])}({num(k,d-1,v)}, {num("i64",0,v)})'
    if d>0 and R.random()<.07:
        t=R.choice(K); a,b=rng(t); lo,hi=R.choice([(a,b),(max(a,-20),min(b,20))]); c=sorted(R.sample(range(lo,min(hi,lo+2**62)),R.choice([3,3,7]))) if hi-lo<2**62 else sorted({R.randint(a,b-1) for _ in range(5)}); arms=[f'..={c[0]} => {num(k,d-1,v)}']
        for x,y in zip(c,c[1:]): arms.append(f'{x+1 if x+1==y else str(x+1)+"..="+str(y)} => {num(k,0,v)}')
        return f'(match {num(t,d-1,v)} {{ {", ".join(arms)}, _ => {num(k,0,v)} }})'
    if d<=0 or c<.15: return R.choice(mine) if mine and R.random()<.7 else lit(k)
    if c<.6: return f'({num(k,d-1,v)} {R.choice("+-*/%")} {num(k,d-1,v)})'
    if c<.7: return f'{k}({num(R.choice(K),d-1,v)})'
    if c<.78: return f'(if {cond(d-1,v)} {{ {num(k,d-1,v)} }} else {{ {num(k,d-1,v)} }})'
    if c<.84 and k[0]=='i': return f'(-{num(k,d-1,v)})'
    if c<.9: return f'{k}({fl(d-1,v)})'
    if c<.95: return f'(match {num("i64",d-1,v)} {{ 0 => {num(k,d-1,v)}, n if n < 0 => {num(k,d-1,v)}, _ => {num(k,d-1,v)} }})'
    return f'({k}s[{num("i64",0,v)} % 3])'
def fl(d,v):
    if d<=0 or R.random()<.3: return R.choice(['id_f(0.0)','id_f(1.5)','id_f(-2.25)','id_f(1e300)',f'f64({num(R.choice(K),0,v)})'])
    return f'({fl(d-1,v)} {R.choice("+-*/%")} {fl(d-1,v)})'
def cond(d,v):
    if R.random()<.3 and d>0: return f'({cond(d-1,v)} {R.choice(["&&","||"])} {cond(d-1,v)})'
    if R.random()<.2: return f'({fl(d-1,v)} {R.choice(["<","<=","==",">",">=","!="])} {fl(d-1,v)})'
    if R.random()<.2: return f'({st(d-1,v)} {R.choice(["<","==","!="])} {st(d-1,v)})'
    k=R.choice(K); return f'({num(k,d-1,v)} {R.choice(["<","<=","==",">",">=","!="])} {num(k,d-1,v)})'
def st(d,v):
    s=[n for n,t in v if t=='str']
    if d<=0 or R.random()<.4: return R.choice(s+['"a"','"é"','""'])
    return R.choice([f'({st(d-1,v)} + {st(d-1,v)})',f'"{{{num(R.choice(K),d-1,v)}}}"',f'(if {cond(d-1,v)} {{ {st(d-1,v)} }} else {{ {st(d-1,v)} }})',f'(l.get({num("i64",0,v)} % 4) ?? {st(d-1,v)})',f'l[{num("i64",0,v)} % 3]'])
def body(d,v,ind,loop):
    v=list(v); o=[]
    for _ in range(R.randint(1,4)):
        c=R.random(); n=f'v{len(v)}_{R.randint(0,999)}'; k=R.choice(K); w=[x for x,t in v if t==k and x.startswith('v')]; p='    '*ind
        if c<.25: o.append(f'{p}var {n}: {k} = {num(k,2,v)}'); v.append((n,k))
        elif c<.35: o.append(f'{p}var {n} = {st(2,v)}'); v.append((n,'str'))
        elif c<.45 and w: o.append(f'{p}{R.choice(w)} {R.choice(["=","+=","-=","*="])} {num(k,2,v)}')
        elif c<.52: o.append(f'{p}l.push({st(2,v)})')
        elif c<.58: o.append(f'{p}l[{num("i64",0,v)} % 3] = {st(2,v)}')
        elif c<.60: o.append(f'{p}m[{st(1,v)}] = l')
        elif c<.61: o.append(f'{p}let _ = m.remove({st(1,v)})')
        elif c<.62: o.append(f'{p}let {n}m = m; m[{st(1,v)}] = {n}m.get({st(1,v)}) ?? l')
        elif c<.64: o.append(f'{p}{k}s.push({num(k,1,v)})' if R.random()<.5 else p+R.choice([f'{k}s[{num("i64",0,v)} % 3] = {num(k,1,v)}',f'{k}s.reverse()',f'{k}s.sort()',f'if {k}s.len() < 200 {{ {k}s.append({k}s) }}',f'{k}s.insert({num("i64",0,v)} % 4, {num(k,1,v)})',f'im[{num("i64",1,v)}] = {k}s.len()',f'let _ = im.remove({num("i64",0,v)})',f'print("{{im}} {{{k}s}} {{{k}s.max()}}")']))
        elif c<.70: o.append(f'{p}let {n} = l; l = {n}.map(|x| x + {st(1,v)}); if l.len() > 40 {{ l = l.slice(0, 5) }}')
        elif c<.78 and d>0: o.append(f'{p}for i{ind} in 0..{R.randint(0,4)} {{\n{body(d-1,v+[(f"i{ind}","i64")],ind+1,True)}\n{p}}}')
        elif c<.88 and d>0: o.append(f'{p}if {cond(2,v)} {{\n{body(d-1,v,ind+1,loop)}\n{p}}} else {{\n{body(d-1,v,ind+1,loop)}\n{p}}}')
        elif c<.91 and loop: o.append(f'{p}if {cond(1,v)} {{ {R.choice(["break","continue"])} }}')
        elif c<.94: o.append(f'{p}if {cond(1,v)} {{ return {st(1,v)} }}')
        else: o.append(f'{p}print("{{{num(k,2,v)}}} {{l}}")')
    return '\n'.join(o)
src=[f'fn id_{k}(x: {k}) -> {k} {{ x }}' for k in K]+['fn id_f(x: f64) -> f64 { x }']
for i in range(N):
    a=[('a','i64'),('b',R.choice(K)),('s','str')]; ls='\n'.join(f'    var {k}s: List<{k}> = [{lit(k)}, {lit(k)}, {lit(k)}]' for k in K)
    src.append(f'fn go{i}(a: i64, b: {a[1][1]}, s: str) -> str {{\n    var l = ["x", s, "z"]\n    var m: Map<str, List<str>> = [:]\n    var im: Map<i64, i64> = [:]\n{ls}\n{body(2,a,1,False)}\n    "{{l}} {{m}} {{im}} {{i8s}} {{u16s}} {{i32s}} {{{num("i64",2,a)}}}"\n}}\ntest "f{i}" (a: i64 in -9..9, b: {a[1][1]}, s: str) {{ print(go{i}(a, b, s)) }}')
f=tempfile.NamedTemporaryFile('w',suffix='.zur',delete=False,encoding='utf8'); f.write('\n'.join(src)); f.close()
def go(w): r=subprocess.run([Z,'test','--both','--json','--runs','12','--no-cache',f.name],capture_output=True,text=True,encoding='utf8',env=dict(os.environ,ZURVAN_WITHOUT=w)); return r
from concurrent.futures import ThreadPoolExecutor
with ThreadPoolExecutor(2) as ex: r,q=ex.map(go,['','all'])
try: t=json.loads(r.stdout)
except Exception: print(r.stdout[:3000],r.stderr[:3000],'program kept in',f.name,'exit',r.returncode); sys.exit(1)
if 'tests' not in t: print(json.dumps(t['errors'][:4],indent=1),'program kept in',f.name); sys.exit(1)
if q.stdout!=r.stdout: # the shortcuts of the fast engine may never change an answer
    try: d=next((x,y) for x,y in zip(t['tests'],json.loads(q.stdout)['tests']) if x!=y)
    except Exception: d=(q.stdout[:900],q.stderr[:900])
    print('other answer without shortcuts:',str(d)[:3000],'program kept in',f.name); sys.exit(1)
bad=[x for x in t['tests'] if not x['ok'] and ('disagree' in x['message'] or 'internal' in x['message'])]
for x in bad[:4]: print(x['name'],x['at'],x['message'][:900])
ran=sum(x['ok'] for x in t['tests'])
if bad: print('program kept in',f.name)
else: os.unlink(f.name)
print(f'{N} random programs (seed {seed}): {ran} ran to the end, {N-ran-len(bad)} stopped the same way on both engines, {len(bad)} problem(s)'); sys.exit(bool(bad))
