"""Random programs: both engines must agree on every result, message and printed line, and free all memory. usage: fuzz.py [zurvan] [programs] [seed] [file to write]. It also runs everything again without the shortcuts of the fast engine"""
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
def rec(v): return R.choice(['q','q',f'qs[{num("i64",0,v)} % 3]',f'Q {{ n: {num("i64",1,v)}, s: {st(1,v)}, l: l }}',f'(pick(qs, {num("i64",0,v)} % 4) ?? q)',f'made({num("i64",0,v)}, {st(0,v)})',f'(if {cond(1,v)} {{ q }} else {{ qs[1] }})'])
def var(v): return R.choice(['Zero',f'One({num("i64",1,v)})',f'Two({st(1,v)}, {rec(v)})','e'])
def fields(v):
    # records, variants, functions that change what they get, closures, lists of decimal numbers
    k=lambda:f'{num("i64",0,v)} % {R.choice([2,3,3,4])}'; o=R.choice(['q',f'qs[{k()}]'])
    return R.choice([f'{o}.n = {num("i64",1,v)}',f'{o}.s += {st(1,v)}',f'{o}.l.push({st(1,v)})',f'grow(mut {o}, {st(0,v)})',f'{o} = {rec(v)}',f'let kept = {rec(v)}; {o}.l.push("k"); {o}.n = wrap_sub({o}.n, kept.n); print(kept)',f'e = {var(v)}',f'q.n = kind({var(v)})',
        f'q.n = twice(|x| wrap_add(wrap_mul(x, 3), q.n), {num("i64",0,v)})',f'let more = |x: i64| Q {{ n: wrap_add(x, qs[0].n), s: q.s, l: qs[1].l }}; qs[{k()}] = more({num("i64",0,v)})',f'match pick(qs, {k()}) {{ Some(x) if x.n > 0 => {{ q = x }}, Some(x) => {{ qs[0].s = x.s }}, None => {{ q.s = "none" }} }}',
        f'blend(mut fs, gs, {fl(1,v)}, {k()})','gs = fs',f'fs[{num("i64",0,v)} % 8] = {fl(1,v)}',f'q.n = shift(mut qs, {k()})',f'for x in qs {{ if x.l.len() < 30 {{ q.l = x.l; qs[0].l.push(x.s) }} }}',f'if q.l.len() > 60 {{ q.l = q.l.slice(0, 3) }}',f'var w = q; for i in 0..{R.randint(0,5)} {{ w.n = wrap_add(w.n, i); w.l.push("w"); if w.n % 3 == 0 {{ q = w }} }}; print(w)',f'print("{{total(qs)}} {{q}} {{e}} {{fs}}")'])
def bodies(i):
    # things with places and speeds: fields next to each other, objects of one list, loops that turn a known number of times
    F='xyzuvwm'; T=[]
    def fe(d,js):
        if d<=0 or R.random()<.25: return R.choice([f'l[{R.choice(js)}].{R.choice(F)}' for _ in range(4)]+['k','0.5','2.0']+T[-6:]*2)
        return R.choice([f'({fe(d-1,js)} {R.choice("+-*/+-*")} {fe(d-1,js)})']*5+[f'({fe(d-1,js)} * {fe(d-1,js)} + 1.0).sqrt()'])
    def lines(js,p):
        o=[]; T.clear()
        for _ in range(R.randint(1,5)):
            c=R.random()
            if c<.35: n=f't{len(T)}'; o.append(f'{p}let {n} = {fe(2,js)}'); T.append(n)
            elif c<.7: # the same for several fields, as people write it
                fs=R.choice(['xy','xyz','uvw','uv','yz','zu']); j=R.choice(js); h=R.choice(js); g=R.choice(['uvw','xyz','xyz']); e=fe(1,js); op=R.choice(['+=','-=','=','*=']); o+=[f'{p}l[{j}].{a} {op} l[{h}].{b} * {e}' for a,b in zip(fs,g)]
            elif c<.8: n=f't{len(T)}'; j,h=R.choice(js),R.choice(js); o.append(f'{p}let {n} = 1.5 / ((l[{j}].x - l[{h}].x) * (l[{j}].x - l[{h}].x) + (l[{j}].y - l[{h}].y) * (l[{j}].y - l[{h}].y) + 0.25).sqrt()'); T.append(n)
            else: o.append(f'{p}l[{R.choice(js)}].{R.choice(F)} {R.choice(["+=","-=","="])} {fe(2,js)}')
        return o
    top=R.choice(['3','4','n','l.len()']); o=[f'fn ph{i}(mut l: List<B>, k: f64, n: i64) {{',f'    for i in 0..{top} {{']+(lines(['i'],' '*8) if R.random()<.5 else [])
    if R.random()<.7: o+=[f'        for j in {R.choice(["i + 1","0","1"])}..{top} {{']+lines(['i','j'],' '*12)+['        }']
    return '\n'.join(o+(lines(['i','0'],' '*8) if R.random()<.5 else [])+['    }','}'])
def body(d,v,ind,loop):
    v=list(v); o=[]
    for _ in range(R.randint(1,4)):
        c=R.random(); n=f'v{len(v)}_{R.randint(0,999)}'; k=R.choice(K); w=[x for x,t in v if t==k and x.startswith('v')]; p='    '*ind
        if R.random()<.3: o.append(p+fields(v)); continue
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
src=[f'fn id_{k}(x: {k}) -> {k} {{ x }}' for k in K]+['''fn id_f(x: f64) -> f64 { x }
struct B { x: f64, y: f64, z: f64, u: f64, v: f64, w: f64, m: f64 }
fn mk_b(i: i64) -> B { let k = f64(i); B { x: k * 1.5, y: 3.0 - k, z: k * k, u: 0.5, v: -k, w: 0.25 * k, m: 1.0 + k } }
struct Q { n: i64, s: str, l: List<str> }
enum E { Zero, One(i64), Two(str, Q) }
fn made(n: i64, s: str) -> Q { Q { n, s, l: [s] } }
fn grow(mut q: Q, x: str) { q.l.push(x); q.n = wrap_add(q.n, 1); if q.l.len() > 50 { q = made(0, x) } }
fn pick(l: List<Q>, i: i64) -> Q? { if i == 1 { return None }; l.get(i) }
fn kind(e: E) -> i64 { match e { Zero => 0, One(n) => wrap_add(n, 1), Two(s, q) => wrap_add(q.n, s.len() + q.l.len()) } }
fn twice(f: fn(i64) -> i64, x: i64) -> i64 { f(f(x)) }
fn blend(mut a: List<f64>, b: List<f64>, k: f64, at: i64) { for i in 0..b.len() { a[i + at] = a[i + at] * k + b[i] }; for i in 0..a.len() { a[i] = a[i] / 2.0 - k } }
fn shift(mut l: List<Q>, i: i64) -> i64 { let old = l[i]; for k in 0..l.len() { l[k].n = wrap_add(l[k].n, old.n); if k == i { l[k].s += "s" } }; old.n }
fn total(l: List<Q>) -> i64 { var t = 0; for q in l { t = wrap_add(t, q.n); for s in q.l { t = wrap_add(t, s.len()) } }; t }''']
for i in range(N):
    src.append(bodies(i)); a=[('a','i64'),('b',R.choice(K)),('s','str')]; ls='\n'.join(f'    var {k}s: List<{k}> = [{lit(k)}, {lit(k)}, {lit(k)}]' for k in K)
    src.append(f'fn go{i}(a: i64, b: {a[1][1]}, s: str) -> str {{\n    var l = ["x", s, "z"]\n    var m: Map<str, List<str>> = [:]\n    var im: Map<i64, i64> = [:]\n    var q = made(a, s)\n    var qs = [q, made(1, "b"), Q {{ n: -a, s: "", l: l }}]\n    var e = One(a)\n    var fs = [0.5, 1.5, -2.0, 4.0, 0.0, 8.25, 1.0, 3.0, -1.0, 2.0, 7.0]\n    var gs = fs.slice(0, 8)\n{ls}\n    var bs: List<B> = {R.choice(["(0).until(4).map(|i| mk_b(i))","[mk_b(0), mk_b(1), mk_b(2), mk_b(3)]","[mk_b(1), mk_b(1), mk_b(2), mk_b(a)]"])}\n    for _ in 0..{R.choice([1,3])} {{ ph{i}(mut bs, 0.125, 4) }}\n    let cs = {R.choice(["bs","bs.slice(0, 3)"])}\n    {R.choice(["bs[1] = bs[0]","bs[2] = bs[3]",""])}\n    ph{i}(mut bs, 0.25, 3)\n    print("{{bs}} {{cs}}")\n{body(2,a,1,False)}\n    "{{l}} {{m}} {{im}} {{i8s}} {{u16s}} {{i32s}} {{q}} {{qs}} {{e}} {{fs}} {{{num("i64",2,a)}}}"\n}}\ntest "f{i}" (a: i64 in -9..9, b: {a[1][1]}, s: str) {{ print(go{i}(a, b, s)) }}')
if len(sys.argv)>4: open(sys.argv[4],'w',encoding='utf8').write('\n'.join(src)); sys.exit(0) # only write the program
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
