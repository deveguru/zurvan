"""WARC of Zurvan against warcio, the reader of Common Crawl: files that warcio writes (gzip by record and plain), read by Zurvan,
and files that Zurvan writes, read back by warcio. Skipped without warcio (pip install warcio). usage: warc.py [zurvan]"""
import hashlib,io,json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: from warcio.warcwriter import WARCWriter; from warcio.statusandheaders import StatusAndHeaders; from warcio.archiveiterator import ArchiveIterator
except ImportError: print('skipped: no warcio here'); sys.exit(0)
D=tempfile.mkdtemp(); bad=0; n=0
def ok(c,what):
    global bad,n; n+=1
    if not c: bad+=1; print('FAILED',what)
pages=[(f'https://zurvan.guru/fa/page/{i}',('<html><body><h1>زروان</h1>'+'سکوت و بیداری '*(i*37%200)+'</body></html>').encode()) for i in range(40)]
want=[]
for gz in (True,False):
    p=f'{D}/a{"gz" if gz else ""}.warc'+('.gz' if gz else ''); f=open(p,'wb'); w=WARCWriter(f,gzip=gz)
    w.write_record(w.create_warcinfo_record('a.warc',{'software':'warcio','format':'WARC File Format 1.1'}))
    for u,b in pages:
        h=StatusAndHeaders('200 OK',[('Content-Type','text/html; charset=utf-8'),('X-Test','yes')],protocol='HTTP/1.1')
        w.write_record(w.create_warc_record(u,'response',payload=io.BytesIO(b),http_headers=h))
        w.write_record(w.create_warc_record(u,'request',payload=io.BytesIO(b''),http_headers=StatusAndHeaders('GET / HTTP/1.1',[('Host','zurvan.guru')],is_http_request=True)))
    w.write_record(w.create_warc_record('urn:x:data','resource',payload=io.BytesIO(bytes(range(256))*5),warc_content_type='application/octet-stream'))
    f.close()
    recs=[]
    for r in ArchiveIterator(open(p,'rb'),arc2warc=False):
        raw=r.raw_stream.read(); recs.append({'kind':r.rec_type,'url':r.rec_headers.get_header('WARC-Target-URI') or '','id':r.rec_headers.get_header('WARC-Record-ID'),'date':r.rec_headers.get_header('WARC-Date'),'len':int(r.rec_headers.get_header('Content-Length'))})
    want.append((p,recs))
src='''fn main() needs { Fs, Env } {
    for path in Env.args() {
        let d = Fs.read_bytes(path) catch e { print("!{e}"); continue }
        let rs = Warc.read(d) catch e { print("!{e}"); continue }
        var out: List<Map<str, str>> = []
        for r in rs {
            var m: Map<str, str> = ["kind": r.kind, "url": r.url, "id": r.id, "date": r.date, "len": "{r.body.len()}", "sum": Hash.sha256(r.body)]
            if r.kind == "response" { let a = r.http() catch e { HttpAnswer { status: -1, head: [:], body: Bytes.of("{e}") } }; m["status"] = "{a.status}"; m["type"] = a.head.get("content-type") ?? ""; m["page"] = Hash.sha256(a.body) }
            out.push(m)
        }
        print(Json.encode(out))
    }
    let a = Warc.record("warcinfo", "", "2026-12-30T10:00:00Z", "application/warc-fields", Bytes.of("software: zurvan\\r\\n"))
    var list = [a]
    for i in 0..30 {
        let page = Bytes.of("HTTP/1.1 200 OK\\r\\nContent-Type: text/html\\r\\n\\r\\n<p>بیداری {i}</p>")
        list.push(Warc.record("response", "https://zurvan.guru/{i}", "2026-12-30T10:00:{10 + i}Z", "application/http; msgtype=response", page))
    }
    let dir = Env.get("OUT") ?? "."
    Fs.write_bytes(dir + "/z.warc.gz", Warc.write(list, true)) catch e { print("!{e}") }
    Fs.write_bytes(dir + "/z.warc", Warc.write(list, false)) catch e { print("!{e}") }
    print("{(Warc.read(Warc.write(list, true)) catch e { [] }).len()} {list[3].id}")
}
'''
open(D+'/r.zur','w',encoding='utf8').write(src)
r=subprocess.run([Z,'run',D+'/r.zur',*[p for p,_ in want]],capture_output=True,text=True,encoding='utf8',env=dict(os.environ,OUT=D))
lines=r.stdout.strip().splitlines()
if r.returncode or len(lines)!=3: print('FAILED to run',r.stdout[-1500:],r.stderr[-2500:]); sys.exit(1)
for (p,recs),l in zip(want,lines):
    if l.startswith('!'): ok(False,f'{os.path.basename(p)}: {l}'); continue
    got=json.loads(l); ok(len(got)==len(recs),f'{os.path.basename(p)}: {len(got)} records, warcio has {len(recs)}')
    for g,w in zip(got,recs): ok(g['kind']==w['kind'] and g['url']==w['url'] and g['id']==w['id'] and g['date']==w['date'] and int(g['len'])==w['len'],f'{os.path.basename(p)}: {g} is not {w}')
    resp=[g for g in got if g['kind']=='response']
    ok(all(g['status']=='200' and g['type']=='text/html; charset=utf-8' for g in resp),f'{os.path.basename(p)}: the HTTP heads')
    ok([g['page'] for g in resp]==[hashlib.sha256(b).hexdigest() for _,b in pages],f'{os.path.basename(p)}: the pages inside')
ok(lines[2].startswith('31 <urn:uuid:'),'Zurvan reads what it writes: '+lines[2])
for name in ('z.warc.gz','z.warc'):
    try:
        rs=list((r.rec_type,r.rec_headers.get_header('WARC-Target-URI'),r.rec_headers.get_header('WARC-Record-ID'),r.content_stream().read()) for r in ArchiveIterator(open(f'{D}/{name}','rb')))
        ok(len(rs)==31 and rs[0][0]=='warcinfo' and all(x[0]=='response' for x in rs[1:]),f'warcio reads {name}: {[x[0] for x in rs][:4]}')
        ok([x[1] for x in rs[1:]]==[f'https://zurvan.guru/{i}' for i in range(30)] and len(set(x[2] for x in rs))==31,f'{name}: addresses and ids')
        ok([x[3] for x in rs[1:]]==[f'<p>بیداری {i}</p>'.encode() for i in range(30)],f'{name}: warcio finds the pages behind their HTTP heads')
    except Exception as e: ok(False,f'warcio cannot read {name}: {e}')
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of WARC against warcio: gzip by record and plain, both ways')
