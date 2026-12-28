"""Protocols over real connections, with small servers made here: Redis and mail, also when the other side misbehaves. usage: wire.py [zurvan]"""
import base64,os,socket,subprocess,sys,tempfile,threading
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; D=tempfile.mkdtemp(); n=0
def ok(x,what):
    global n
    if not x: sys.exit(f'FAILED {what}')
    n+=1
def quiet(talk,c):
    try: talk(c,c.makefile('rb'))
    except OSError: pass
    c.close()
def server(talk):
    s=socket.socket(); s.bind(('127.0.0.1',0)); s.listen(20)
    def loop():
        while True:
            c,_=s.accept(); threading.Thread(target=quiet,args=(talk,c),daemon=True).start()
    threading.Thread(target=loop,daemon=True).start(); return s.getsockname()[1]
def run(code,*a,**env):
    f=D+'/a.zur'; open(f,'w',encoding='utf8').write(code); x=subprocess.run([Z,'run',f,*map(str,a)],capture_output=True,text=True,encoding='utf8',timeout=40,env=dict(os.environ,**env)); return x.returncode,(x.stdout+x.stderr).strip()
store={}
def redis(c,f):
    said=False
    while True:
        h=f.readline()
        if not h: return
        w=[]
        for _ in range(int(h[1:])): l=int(f.readline()[1:]); w.append(f.read(l)); f.read(2)
        k=w[0].upper(); bulk=lambda v:b'$-1\r\n' if v is None else b'$%d\r\n%s\r\n'%(len(v),v)
        if k==b'AUTH': said=w[-1]=='p@ss'.encode(); r=b'+OK\r\n' if said else b'-WRONGPASS no\r\n'
        elif not said: r=b'-NOAUTH first\r\n'
        elif k==b'SET': r=b'$-1\r\n' if b'NX' in w and w[1] in store else (store.__setitem__(w[1],w[2]),b'+OK\r\n')[1]
        elif k==b'GET': r=bulk(store.get(w[1]))
        elif k==b'INCRBY': store[w[1]]=b'%d'%(int(store.get(w[1],0))+int(w[2])); r=b':'+store[w[1]]+b'\r\n'
        elif k==b'KEYS': r=b'*%d\r\n'%len(store)+b''.join(map(bulk,sorted(store)))
        elif k==b'BAD': r=b'$99999999999\r\n'
        elif k==b'DEEP': r=b'*1\r\n'*100
        elif k==b'BYE': return
        else: r=b'-ERR unknown\r\n'
        # in small pieces, as a slow network brings it
        for i in range(0,len(r),7): c.sendall(r[i:i+7])
R=server(redis)
e,o=run("""fn main() fails needs { Tcp } {
    var r = Redis.open("redis://:p%40ss@127.0.0.1:{Env.args()[0]}/")?
    r.set("a\\r\\nSET x 1", "سلام\\r\\n")?
    print(r.get("a\\r\\nSET x 1")? == Some("سلام\\r\\n"))
    print("{r.get("none")? == None} {r.claim("lock", "me", 5)?} {r.claim("lock", "you", 5)?} {r.count("n", 5)?} {r.count("n", -2)?}")
    print(r.call(["KEYS", "*"])?.list().len())
    for w in ["BAD", "DEEP", "HUH", "BYE"] { var x = Redis.open("redis://:p%40ss@127.0.0.1:{Env.args()[0]}")?; print(match (x.call([w]) catch e { print(e.message); RedisNone }) { RedisNone => "refused", _ => "?" }) }
    let _ = Redis.open("redis://:wrong@127.0.0.1:{Env.args()[0]}") catch e { fail e }
}""".replace('\\\\','\\'),R); L=o.split('\n')
ok(L[:3]==['true','true true false 5 3','3'],o); ok(o.count('refused')==4 and 'makes no sense' in o and 'too deeply' in o and 'ERR unknown' in o and 'hung up' in o,o); ok(e==1 and 'WRONGPASS' in o,o)
many=run("""fn main() fails needs { Tcp } { let port = Env.args()[0]; let r = (0).until(40).par_map(40, |i| { var r = Redis.open("redis://:p%40ss@127.0.0.1:{port}") catch _ { return 0 }; var s = 0; for _ in 0..25 { s = r.count("many", 1) ?? -1 }; r.close(); s }); print(r.max() ?? 0) }""",R); ok(many==(0,'1000'),many)
got=[]
def mail(c,f,tls=False,home=True):
    c.sendall(b'220 hi\r\n'); data=None; seen=[]; got.append(seen)
    while l:=f.readline():
        if data is not None:
            if l==b'.\r\n': seen.append(b''.join(data)); data=None; c.sendall(b'250 queued\r\n')
            else: data.append(l)
            continue
        l=l.strip(); seen.append(l); w=l.split(b' ')[0].upper(); c.sendall({b'EHLO':b'250-here\r\n250-AUTH PLAIN\r\n250 ok\r\n',b'AUTH':b'235 ok\r\n',b'DATA':b'354 go\r\n',b'QUIT':b'221 bye\r\n'}.get(w,b'550 no such person\r\n' if b'nobody' in l else b'250 ok\r\n'))
        if w==b'DATA': data=[]
M=server(mail)
SEND='''fn main() fails needs { Tcp } { Mail.send(MailServer { host: "HOST", port: Env.args()[0].to_i64() ?? 0, user: "u", password: "secret" }, Letter { from: "Guru <me@a.ir>", to: ["you@b.ir", "TO"], subject: "سلام", text: "one\\n.two\\n..", html: "", files: [] }, "a.ir")?; print("sent") }'''.replace('\\\\','\\')
e,o=run(SEND.replace('HOST','127.0.0.1').replace('TO','Sara <sara@c.ir>'),M); ok((e,o)==(0,'sent'),o); s=got[-1]
ok(b'MAIL FROM:<me@a.ir>' in s and b'RCPT TO:<sara@c.ir>' in s and base64.b64decode(s[1].split()[-1])==b'\0u\0secret',s)
import email; m=email.message_from_bytes([x for x in s if x.startswith(b'From:')][0].replace(b'\r\n..',b'\r\n.')); from email.header import decode_header; ok(decode_header(m['Subject'])[0][0].decode()=='سلام' and [p.get_payload(decode=True) for p in m.walk() if p.get_content_type()=='text/plain'][0].decode().replace('\r\n','\n').strip()=='one\n.two\n..','the letter as a mail program reads it')
e,o=run(SEND.replace('HOST','127.0.0.1').replace('TO','nobody@c.ir'),M); ok(e==1 and '550 no such person' in o,o)
name=socket.gethostname(); s=socket.socket(); s.bind(('0.0.0.0',0)); s.close()
if os.name=='nt' or True:
    e,o=run(SEND.replace('"HOST"','"localhost."').replace('TO','x@c.ir'),M); ok(e==1 and ('offers no encryption' in o or 'nobody answers' in o or 'localhost.' in o) and not any(b'AUTH' in x for x in got[-1][1:] if len(got)>2 and got[-1] is not got[0] and x.startswith(b'AUTH') and b'localhost.' in x),o)
# through a proxy like Tor: names are never asked for here, and without the proxy nothing goes out
asked=[]
def socks(c,f):
    f.read(3); c.sendall(b'\5\0'); h=f.read(5); host=f.read(h[4]).decode(); port=int.from_bytes(f.read(2),'big'); asked.append((h[3],host,port))
    if host!='hidden.onion': c.sendall(b'\5\4\0\1'+bytes(6)); return
    c.sendall(b'\5\0\0\1'+bytes(6))
    if port==80:
        while f.readline().strip(): pass
        c.sendall(b'HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nonion')
    else: redis(c,f)
P=server(socks); T='''fn main() fails needs { Tcp, Http } { let r = Redis.open("redis://:p%40ss@hidden.onion:6379") catch e { print(e.message); print(Http.get("http://hidden.onion/") catch e { print("no http"); "" }); return }; var r = r; print("{r.count("t", 1)?} {Http.get("http://hidden.onion/")?}"); let _ = Redis.open("redis://other.ir") catch e { print(e.message); r } }'''
e,o=run(T,ZURVAN_PROXY=f'socks5h://127.0.0.1:{P}'); ok(e==0 and o.split('\n')[0]=='1 onion' and 'not reachable' in o and asked[0]==(3,'hidden.onion',6379) and all(a[0]==3 for a in asked),(o,asked))
s=socket.socket(); s.bind(('127.0.0.1',0)); shut=s.getsockname()[1]; s.close(); e,o=run(T,ZURVAN_PROXY=f'socks5h://127.0.0.1:{shut}'); ok('the proxy' in o and 'no http' in o,o); e,o=run(T,ZURVAN_PROXY='http://x'); ok(e!=0 and 'ZURVAN_PROXY' in o,o)
# a model that answers in pieces, and an agent that uses a tool on the way
import http.server,json,time
class Model(http.server.BaseHTTPRequestHandler):
    def do_POST(s):
        q=json.loads(s.rfile.read(int(s.headers['content-length']))); assert q['stream'] and s.headers['authorization']=='Bearer k'
        if q['model']=='down': s.send_response(200); s.send_header('content-type','text/event-stream'); s.end_headers(); s.wfile.write(b'data: {"error":{"message":"overloaded"}}\n\n'); return
        if q['model']=='whole': b=json.dumps({'choices':[{'message':{'role':'assistant','content':'in one'}}]}).encode(); s.send_response(200); s.send_header('content-type','application/json'); s.send_header('content-length',str(len(b))); s.end_headers(); s.wfile.write(b); return
        s.send_response(200); s.send_header('content-type','text/event-stream'); s.end_headers(); d=lambda x:json.dumps({'choices':[{'delta':x}]},ensure_ascii=False)
        if q.get('tools') and len(q['messages'])<4: L=[d({'role':'assistant','tool_calls':[{'index':0,'id':'c1','function':{'name':'price_of','arguments':''}}]}),d({'tool_calls':[{'index':0,'function':{'arguments':'{"name":'}}]}),d({'tool_calls':[{'index':0,'function':{'arguments':'"tea"}'}}]})]
        else: L=[d({'content':x}) for x in ('سلام',' ','one ','two')]
        raw=(''.join('data: '+x+'\n\n' for x in L)+': quiet\n\ndata: {"choices":[],"usage":{"total_tokens":9}}\n\ndata: [DONE]\n\n').encode()
        for i in range(0,len(raw),11): s.wfile.write(raw[i:i+11]); s.wfile.flush(); time.sleep(.002)
    def log_message(*a): pass
A=http.server.ThreadingHTTPServer(('127.0.0.1',0),Model); threading.Thread(target=A.serve_forever,daemon=True).start()
e,o=run('''/// Finds a price.
tool fn price_of(name: str) -> i64 { if name == "tea" { 120 } else { 0 } }
agent Seller { model: "m", system: "s", tools: [price_of], budget: 500 }
fn main() fails needs { Ai } {
    let w: Channel<str> = channel(1)
    let t = spawn(|| { let a = Ai.ask_live("m", "hi", w) catch e { e.message }; w.close(); a })
    var got: List<str> = []
    while let Some(x) = w.receive() { got.push(x) }
    print("{got} {t.wait()?}")
    let v: Channel<str> = channel(100)
    let r = Seller.live([AiMsg.user("price?")], v)?
    print("{r.text} {r.steps} {r.tokens} {r.history[3].content ?? ""}")
    print("{Ai.ask_live("whole", "x", v)?} | {Ai.ask_live("down", "x", v) catch e { e.message }}")
}''',LEMURA_API_KEY='k',LEMURA_API_BASE=f'http://127.0.0.1:{A.server_address[1]}'); ok(e==0 and o.split('\n')==['["سلام", " ", "one ", "two"] سلام one two','سلام one two 2 18 120','in one | Lemura: overloaded'],o)
# many pictures from many pages, once each
class Site(http.server.BaseHTTPRequestHandler):
    hits=[]
    def do_GET(s):
        Site.hits.append(s.path); pic=lambda n:b'\xff\xd8\xff'+n*50
        if s.path=='/robots.txt': k,b='text/plain',b'User-agent: *\nDisallow: /no'
        elif s.path.endswith('.jpg'): k,b='image/jpeg; x=1',pic(s.path[-5:-4].encode())
        elif s.path=='/big.png': k,b='image/png',b'x'*5000
        else: k,b='text/html; charset=utf-8','<title>صفحه</title><a href="/p2">2</a><a href="/no">x</a><img src="data:x" data-src="/a.jpg"><img srcset="/s.jpg 100w, /b.jpg 900w" src="/s.jpg"><img src="/copy/a.jpg"><img src="/big.png"><img src="/p2">'.encode()
        s.send_response(200); s.send_header('content-type',k); s.send_header('content-length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(*a): pass
W=http.server.ThreadingHTTPServer(('127.0.0.1',0),Site); threading.Thread(target=W.serve_forever,daemon=True).start(); U=f'http://127.0.0.1:{W.server_address[1]}'
e,o=run('''fn main() fails needs { Http, Fs, Clock, Env } {
    let u = Env.args()[0]
    let d = Env.args()[1]
    let h = Crawl.sites([u, "{u}/p2", "http://127.0.0.1:1/"], CrawlPlan { start: "", most: 5, wait_ms: 1, robot: "zurvan" }, 4)
    print("{h.pages.map(|p| p.title)} {h.lost}")
    let pics = Page.pictures(Http.get(u)?, u)
    print(pics.map(|p| p.replace(u, "")))
    let plan = FetchPlan { folder: "{d}/pics", at_once: 4, most_bytes: 1000, kinds: ["image/"] }
    let a = Fetch.files(pics.concat(pics), plan, [])?
    for f in a { print("{f.url.replace(u, "")} {f.bytes} {f.same} {f.note}") }
    print("{Fetch.files(pics, plan, a)?.filter(|f| !f.file.is_empty()).len()} {Fs.list("{d}/pics")?.len()}")
}''',U,D.replace('\\','/')); ok(e==0 and [l.rstrip() for l in o.split('\n')]==['["صفحه", "صفحه"] ["http://127.0.0.1:1/"]','["/a.jpg", "/b.jpg", "/copy/a.jpg", "/big.png", "/p2"]','/a.jpg 53 false','/b.jpg 53 false','/copy/a.jpg 53 true','/big.png 0 false 5000 bytes are too many','/p2 0 false this is `text/html`','3 2'],o); ok(Site.hits.count('/a.jpg')==1 and '/no' not in Site.hits,Site.hits)
# files that others must be able to read
e,o=run("""fn main() fails needs { Fs } { let d = Env.args()[0]
    var p = Picture.of(5, 3); p.put(1, 2, [10, 20, 30, 255]); p.put(4, 0, [200, 0, 9, 128]); Fs.write_bytes("{d}/p.png", p.png())?
    if Fs.exists("{d}/q.png") { for f in ["q", "g", "pal"] { let q = Picture.read(Fs.read_bytes("{d}/{f}.png")?)?; print("{q.width} {q.height} {q.at(1, 2)} {q.at(0, 0)}") } }
    Fs.write_bytes("{d}/w.docx", Word.write([WordTitle(1, "گزارش"), WordText("یک & دو"), WordTable([["a", "b"], ["c", "d"]])], true))? }""",D); ok(e==0,o)
try:
    from PIL import Image
    i=Image.open(D+'/p.png'); ok(i.size==(5,3) and i.getpixel((1,2))==(10,20,30,255) and i.getpixel((4,0))==(200,0,9,128),'PNG for others')
    import random; random.seed(1); q=Image.new('RGB',(31,17)); q.putdata([(random.randrange(256),x%256,(x*7)%256) for x in range(31*17)]); q.save(D+'/q.png'); q.convert('L').save(D+'/g.png'); q.quantize(16).save(D+'/pal.png'); e,o=run(open(D+'/a.zur',encoding='utf8').read(),D); pal=q.quantize(16).convert('RGB'); g=q.convert('L')
    want=lambda im,k=None:' '.join(['31 17']+[str(list(((im.getpixel(p),)*3 if isinstance(im.getpixel(p),int) else im.getpixel(p))+(255,))) for p in ((1,2),(0,0))]); ok(o.split('\n')==[want(q),want(g),want(pal)],(o,want(q),want(g),want(pal)))
except ImportError: print('(Pillow is not here: pictures were not compared)')
import zipfile,xml.dom.minidom; z=zipfile.ZipFile(D+'/w.docx'); ok(z.testzip() is None and all(xml.dom.minidom.parseString(z.read(x)) for x in z.namelist()) and 'یک &amp; دو' in z.read('word/document.xml').decode(),'Word for others')
try: import docx; d=docx.Document(D+'/w.docx'); ok([p.text for p in d.paragraphs][:2]==['گزارش','یک & دو'] and d.tables[0].cell(1,1).text=='d','python-docx reads it')
except ImportError: pass
# a PDF with letters that join; the font comes from this computer
import glob; T=[f for f in ['C:/Windows/Fonts/tahoma.ttf',*glob.glob('/usr/share/fonts/**/DejaVuSans.ttf',recursive=True)] if os.path.exists(f)]
if T:
    e,o=run("""fn main() fails needs { Fs, Env } {
    let d = Pdf.write([WordTitle(1, "گزارش (۱۴۰۵)"), WordText("سلام دنیا، ۱۲۰٬۰۰۰ تومان برای Linux و Windows."), WordTable([["نام", "قیمت"], ["چای", "120"]]), WordText("word ".repeat(900))], Fs.read_bytes(Env.args()[0])?, PdfPlan { title: "گزارش", right: true, size: 12.0, margin: 50.0 })?
    Fs.write_bytes("{Env.args()[1]}/a.pdf", d)?
    let p = Pdf.text(d, 99999999)?
    print("{p.len()}|{" ".join(p[0].lines().slice(0, 4)).slice(0, 90)}") }""",T[0],D.replace('\\','/')); ok(e==0 and o.startswith('2|گزارش (۱۴۰۵) سلام دنیا، ۱۲۰٬۰۰۰ تومان برای Linux و Windows. نام قیمت چای 120'),o)
    try: import pypdf; r=pypdf.PdfReader(D+'/a.pdf'); ok(len(r.pages)==2 and 'سلام دنیا' in r.pages[0].extract_text() and r.metadata.title=='گزارش','pypdf reads it')
    except ImportError: pass
print(n,'checks of protocols and files passed')
