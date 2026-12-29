"""Finished programs do the same as the ones that are only run, whatever runtime they got. usage: built.py [zurvan]"""
import os,subprocess,sys,tempfile
from concurrent.futures import ThreadPoolExecutor
Z=os.path.abspath(sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'); H=os.path.dirname(os.path.abspath(__file__)); X='.exe' if os.name=='nt' else ''; D=tempfile.mkdtemp()+'/'
f=open(Z,'rb'); f.seek(-16,2); packed=f.read()==b'ZURVAN-RUNTIMES1'
P={  # name: (program, arguments, is it small)
'text':('fn main() { print("سلام {1.5} {[1, 2]} {Some("x")}"); var m: Map<str, List<i64>> = [:]; for i in 0..50 { m["k{i % 7}"] = (m.get("k{i % 7}") ?? []).concat([i]) }; print(m); print("a-b-c".split("-").reversed()) }',[],1),
'numbers':('fn main() { print(1.0 / 3.0); print((2.0).sqrt().fixed(5)); print(1e300 * 1e10); print((7).until(12).map(|x| x * x).sum()); print(0.1 + 0.2); print("3.25e2".to_f64()); print((1.5).sin() + (2.0).pow(0.5)) }',[],1),
'stops':('fn main() { let l = [1, 2]; let i = l.len() + 3; print("before"); print(l[i]) }',[],1),
'overflow':('fn f(x: i64) -> i64 { x * 9223372036854775807 }\nfn main() { print(f(1)); print(f(3)) }',[],1),
'fails':('fn main() fails { print("on the way"); fail "no more tea" }',[],1),
'arguments':('fn main() needs { Env, Fs, Clock } { print(Env.args()); print(Env.get("ZURVAN_TEST_X")); print(Fs.exists("no such file")); print(Clock.now_ms() > 1000000) }',['a b','سلام'],1),
'files':('fn main() fails needs { Fs, Env } { let p = Env.args()[0]; Fs.write(p, "one\\ntwo")?; Fs.append(p, "\\nthree")?; print(Fs.read(p)?.lines()); Fs.remove(p)?; print(Fs.read(p) catch _ { "gone" }) }',['%DIR%x.txt'],1),
'tasks':('fn main() fails { let c = channel(3); let t = spawn(|| { for i in 0..5 { let _ = c.send(i) }; c.close(); 7 }); var s = 0; while true { match c.receive() { Some(x) => { s += x }, None => { break } } }; print("{s} {t.wait()?}"); print([1, 2, 3].par_map(2, |x| x * 10)) }',[],1),
'deep':('fn down(n: i64) -> i64 { if n == 0 { 0 } else { 1 + down(n - 1) } }\nfn main() { print(down(200000)) }',[],1),
'endless':('fn down(n: i64) -> i64 { 1 + down(n + 1) }\nfn main() { print("go"); print(down(0)) }',[],1),
'json':('struct P { name: str, n: i64? }\nfn main() fails { let p: P = Json.decode("{Json.encode(P { name: "a\\"", n: Some(4) })}")?; print(p); print(Hash.sha256(Bytes.of("abc"))) }',[],1),
'patterns':('fn main() { print(Regex.replace("[0-9]+", "a12b3", "#")) }',[],0),
}
def one(n):
    s,a,small=P[n]; p=f'{D}{n}.zur'; open(p,'w',encoding='utf8').write(s); a=[x.replace('%DIR%',D+n) for x in a]; e=dict(os.environ,ZURVAN_TEST_X='here'); r=lambda *c: (lambda x:(x.returncode,x.stdout,x.stderr))(subprocess.run([*c],capture_output=True,timeout=60,env=e))
    b=r(Z,'build',p,'-o',D+n+X); 
    if b[0]: return n,'not built: '+(b[1]+b[2]).decode()
    x,y=r(Z,'run',p,*a),r(D+n+X,*a); size=os.path.getsize(D+n+X)
    if x!=y: return n,f'run {x}\nbuilt {y}'
    if packed and (size<3_000_000)!=bool(small): return n,f'{size} bytes: the wrong runtime'
    return n,None
with ThreadPoolExecutor(4) as ex: bad=[(n,w) for n,w in ex.map(one,P) if w]
for n,w in bad: print('FAILED',n,w[:1500])
print(len(P)-len(bad),'of',len(P),'finished programs do the same'+(', the small ones with the small runtime' if packed else '')); sys.exit(bool(bad))
