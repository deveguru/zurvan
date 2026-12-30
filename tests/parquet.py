"""Parquet of Zurvan against pyarrow, both ways: files that Arrow writes with every compression (none, Snappy, gzip, Zstandard,
LZ4), pages of version 1 and 2, with and without a dictionary, with DELTA_BINARY_PACKED, DELTA_LENGTH_BYTE_ARRAY,
DELTA_BYTE_ARRAY and BYTE_STREAM_SPLIT, many pages and row groups, missing values, Persian text, bytes, dates and times;
and files that Zurvan writes, read back by Arrow. Skipped without pyarrow. usage: parquet.py [zurvan]"""
import datetime,json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: import pyarrow as pa,pyarrow.parquet as pq
except ImportError: print('skipped: no pyarrow here'); sys.exit(0)
D=tempfile.mkdtemp(); bad=0; n=0
def ok(c,what):
    global bad,n; n+=1
    if not c: bad+=1; print('FAILED',what)
N=3000
base=pa.table({
 'i64':pa.array([i*7919-10**9 if i%13 else None for i in range(N)],pa.int64()),'i32':pa.array([(i*31)%70000-35000 for i in range(N)],pa.int32()),
 'i8':pa.array([i%120-60 for i in range(N)],pa.int8()),'f64':pa.array([i/7.0 if i%11 else None for i in range(N)],pa.float64()),'f32':pa.array([i*0.5 for i in range(N)],pa.float32()),
 'b':pa.array([i%3==0 if i%17 else None for i in range(N)],pa.bool_()),'s':pa.array([('سلام '+str(i%50)) if i%19 else None for i in range(N)],pa.string()),
 'pre':pa.array([f'https://zurvan.guru/fa/page/{i:06d}' for i in range(N)],pa.string()),'raw':pa.array([bytes([i%256,255,0]) for i in range(N)],pa.binary()),
 'day':pa.array([datetime.date(2026,1,1)+datetime.timedelta(days=i) for i in range(N)],pa.date32()),'at':pa.array([i*1000 for i in range(N)],pa.timestamp('ms')),
})
want={c:base.column(c).to_pylist() for c in base.column_names}
def asz(c,v):
    if v is None: return None
    if c=='raw': import base64; return base64.b64encode(v).decode()
    if c=='day': return (v-datetime.date(1970,1,1)).days
    if c=='at': return int(v.timestamp()*1000) if v.tzinfo else int((v-datetime.datetime(1970,1,1)).total_seconds()*1000)
    return v
FILES=[]
for comp in ['none','snappy','gzip','zstd','lz4']:
    for ver in ['1.0','2.0']:
        for dic in [True,False]:
            p=f'{D}/{comp}-{ver}-{dic}.parquet'; pq.write_table(base,p,compression=comp,data_page_version=ver,use_dictionary=dic,data_page_size=4096,row_group_size=1100); FILES.append(p)
p=f'{D}/delta.parquet'; pq.write_table(base,p,use_dictionary=False,data_page_version='2.0',column_encoding={'i64':'DELTA_BINARY_PACKED','i32':'DELTA_BINARY_PACKED','s':'DELTA_LENGTH_BYTE_ARRAY','pre':'DELTA_BYTE_ARRAY','f64':'BYTE_STREAM_SPLIT','f32':'BYTE_STREAM_SPLIT'},compression='zstd'); FILES.append(p)
nested=f'{D}/nested.parquet'; pq.write_table(pa.table({'id':[1,2,3],'tags':[['a'],[],['b','c']],'who':[{'n':1},{'n':2},{'n':3}]}),nested)
src='''fn main() needs { Fs, Env } {
    for path in Env.args() {
        let d = Fs.read_bytes(path) catch e { print("!{e}"); continue }
        if path.ends_with("nested.parquet") {
            let info = Parquet.info(d) catch e { print("!{e}"); continue }
            let why = (Parquet.read(d) catch e { [Column.texts("{e}", [])] }).map(|c| c.name)
            let some = Parquet.read_columns(d, ["id"]) catch e { [] }
            print(Json.encode(["nested": "{info.columns.map(|c| c.name + ":" + c.kind + ":" + str(c.nested))}", "why": "{why}", "id": "{some.map(|c| c.numbers())}"]))
            continue
        }
        let cols = Parquet.read(d) catch e { print("!{e}"); continue }
        var out: Map<str, List<str>> = [:]
        for c in cols { var v: List<str> = []; for r in 0..c.len() { v.push(if c.is_missing(r) { "\\0" } else { c.text(r) }) }; out[c.name] = v }
        print(Json.encode(out))
    }
}
'''
open(D+'/r.zur','w',encoding='utf8').write(src)
r=subprocess.run([Z,'run',D+'/r.zur',*FILES,nested],capture_output=True,text=True,encoding='utf8')
lines=r.stdout.strip().splitlines()
if r.returncode or len(lines)!=len(FILES)+1: print('FAILED to read',r.stdout[-1500:],r.stderr[-2500:]); sys.exit(1)
for p,l in zip(FILES,lines):
    if l.startswith('!'): ok(False,f'{os.path.basename(p)}: {l}'); continue
    got=json.loads(l)
    for c in base.column_names:
        exp=[None if v is None else str(asz(c,v)) for v in want[c]]; g=[None if v=='\u0000' else v for v in got.get(c,[])]
        if c in ('f64','f32'): same=len(g)==len(exp) and all((a is None and b is None) or (a is not None and b is not None and abs(float(a)-float(b))<1e-9*max(1,abs(float(b)))) for a,b in zip(g,exp))
        elif c=='b': same=g==[None if v is None else v.lower() for v in exp]
        else: same=g==exp
        ok(same,f'{os.path.basename(p)} column {c}: {g[:3]} … is not {exp[:3]} …')
nl=json.loads(lines[-1]); ok('tags' in nl['why'] and 'lists or records' in nl['why'],'a column of lists says its name: '+nl['why']); ok(nl['id']=='[[1.0, 2.0, 3.0]]','the other columns of such a file: '+nl['id'])
ok('tags.list.element:text:true' in nl['nested'] or 'tags.list.item:text:true' in nl['nested'],'nested columns are marked: '+nl['nested'])
# Zurvan writes, Arrow reads
wsrc='''fn main() needs { Fs, Env } {
    let n = 2500
    var ints: List<i64> = []
    var fl: List<f64> = []
    var tx: List<str> = []
    var bo: List<bool> = []
    var bl: List<Bytes> = []
    var miss: List<bool> = []
    for i in 0..n { ints.push(i * 1000003 - 5); fl.push(f64(i) / 3.0); tx.push("بیداری {i % 40}"); bo.push(i % 4 == 1); bl.push(Bytes.from_list([u8(i % 256), u8(7)])); miss.push(i % 9 == 0) }
    var t = Column.texts("text", tx)
    t.missing = miss
    let cols = [Column.ints("int", ints), Column.floats("float", fl), t, Column.bools("bool", bo), Column.blobs("bytes", bl)]
    for c in ["none", "snappy", "gzip"] {
        let path = Env.args()[0] + "/z-" + c + ".parquet"
        Fs.write_bytes(path, Parquet.write(cols, c) catch e { print("!{e}"); Bytes.of("") }) catch e { print("!{e}") }
        let back = Parquet.read(Fs.read_bytes(path) catch e { Bytes.of("") }) catch e { print("!{e}"); [] }
        print("{c} {back.len()} {back.map(|x| x.len())} {(back.get(2) ?? t).text(10)}")
    }
}
'''
open(D+'/w.zur','w',encoding='utf8').write(wsrc)
r=subprocess.run([Z,'run',D+'/w.zur',D],capture_output=True,text=True,encoding='utf8')
ok(r.returncode==0 and r.stdout.count(' 5 [2500, 2500, 2500, 2500, 2500] بیداری 10')==3,'Zurvan reads its own files: '+r.stdout+r.stderr[-800:])
for c in ['none','snappy','gzip']:
    p=f'{D}/z-{c}.parquet'
    try:
        t=pq.read_table(p); m=pq.ParquetFile(p).metadata
        ok(t.num_rows==2500 and t.column_names==['int','float','text','bool','bytes'],f'Arrow opens z-{c}: {t.schema}')
        ok(t.column('int').to_pylist()==[i*1000003-5 for i in range(2500)] and t.column('float').to_pylist()==[i/3.0 for i in range(2500)],f'z-{c}: numbers')
        ok(t.column('text').to_pylist()==[None if i%9==0 else f'بیداری {i%40}' for i in range(2500)] and str(t.schema.field('text').type)=='string',f'z-{c}: texts with missing ones')
        ok(t.column('bool').to_pylist()==[i%4==1 for i in range(2500)] and t.column('bytes').to_pylist()==[bytes([i%256,7]) for i in range(2500)],f'z-{c}: yes/no and bytes')
        ok(m.row_group(0).column(0).compression.lower()==('uncompressed' if c=='none' else c),f'z-{c}: compression {m.row_group(0).column(0).compression}')
    except Exception as e: ok(False,f'Arrow cannot read z-{c}: {e}')
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of Parquet against pyarrow {pa.__version__}: {len(FILES)} files by Arrow (5 compressions, pages 1 and 2, dictionaries, DELTA, BYTE_STREAM_SPLIT) and 3 by Zurvan')
