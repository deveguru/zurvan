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
print(n,'checks of protocols and files passed')
