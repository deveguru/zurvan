"""WebDataset of Zurvan against the `webdataset` library: shards that it writes (plain and gzip) read by Zurvan, and shards
that Zurvan writes read by it, examples with keys in folders and endings with dots. Skipped without webdataset.
usage: webdataset.py [zurvan]"""
import io,json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
sys.path=[p for p in sys.path if os.path.abspath(p or '.')!=os.path.dirname(os.path.abspath(__file__))]
try: import webdataset as wds
except ImportError: print('skipped: no webdataset here'); sys.exit(0)
D=tempfile.mkdtemp(); bad=0; n=0; os.chdir(D)  # the library takes C:\ for an address
def ok(c,what):
    global bad,n; n+=1
    if not c: bad+=1; print('FAILED',what)
samples=[{'__key__':f'part{i%3}/{i:05d}','txt':f'سکوت و بیداری {i}'.encode(),'json':json.dumps({'n':i}).encode(),'seg.png':bytes([i%256])*(i+1)} for i in range(60)]
for gz in (False,True):
    p='a.tar'+('.gz' if gz else ''); w=wds.TarWriter(p,compress=gz)
    for s in samples: w.write(s)
    w.close()
src='''fn main() needs { Fs, Env } {
    let dir = Env.args()[0]
    for name in ["a.tar", "a.tar.gz"] {
        let s = WebDataset.read(Fs.read_bytes(dir + "/" + name) catch e { Bytes.of("") }) catch e { print("!{e}"); continue }
        print(Json.encode(s.map(|x| [x.key, x.text("txt"), x.text("json"), "{(x.parts.get("seg.png") ?? Bytes.of("")).len()}", ",".join(x.parts.keys().sorted())])))
    }
    var mine: List<Sample> = []
    for i in 0..25 { mine.push(Sample { key: "z/{i}", parts: ["txt": Bytes.of("زروان {i}"), "cls": Bytes.of("{i % 4}"), "seg.bin": Bytes.from_list([u8(i), u8(7)])] }) }
    Fs.write_bytes(dir + "/z.tar", WebDataset.write(mine, false) catch e { Bytes.of("") }) catch e { print("!{e}") }
    Fs.write_bytes(dir + "/z.tar.gz", WebDataset.write(mine, true) catch e { Bytes.of("") }) catch e { print("!{e}") }
    print("{(WebDataset.write([Sample { key: "a.b", parts: [:] }], false) catch e { Bytes.of("{e}") }).text() ?? ""}")
}
'''
open(D+'/r.zur','w',encoding='utf8').write(src)
r=subprocess.run([Z,'run',D+'/r.zur',D],capture_output=True,text=True,encoding='utf8'); out=r.stdout.strip().splitlines()
if r.returncode or len(out)!=3: print('FAILED to run',r.stdout[-1500:],r.stderr[-2500:]); sys.exit(1)
want=[[s['__key__'],s['txt'].decode(),s['json'].decode(),str(len(s['seg.png'])),'json,seg.png,txt'] for s in samples]
for name,l in zip(['a.tar','a.tar.gz'],out[:2]): ok(not l.startswith('!') and json.loads(l)==want,f'{name}: {l[:300]}')
ok('no dot' in out[2],'a key with a dot is refused: '+out[2])
for name in ['z.tar','z.tar.gz']:
    try:
        got=list(wds.WebDataset(name,shardshuffle=False,empty_check=False))
        ok(len(got)==25 and [g['__key__'] for g in got]==[f'z/{i}' for i in range(25)],f'{name}: keys {[g["__key__"] for g in got][:4]}')
        ok([g['txt'] for g in got]==[f'زروان {i}'.encode() for i in range(25)] and [g['cls'] for g in got]==[str(i%4).encode() for i in range(25)] and [g['seg.bin'] for g in got]==[bytes([i,7]) for i in range(25)],f'{name}: the parts')
    except Exception as e: ok(False,f'webdataset cannot read {name}: {e}')
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of WebDataset against webdataset: shards plain and gzip, both ways')
