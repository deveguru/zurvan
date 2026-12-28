"""Answers that go on, over a real connection: events come at once, a WebSocket echoes, a room reaches everybody, and work
ends when its visitor leaves. The WebSocket is spoken by hand here. usage: live_web.py [zurvan]"""
import base64,hashlib,os,socket,struct,subprocess,sys,tempfile,time
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; d=tempfile.mkdtemp(); f=d+'/live.zur'; s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); n=0
open(f,'w',encoding='utf8').write('''route GET "/" () -> str { "ready" }
route GET "/count" () -> Response needs { Clock } { Response.events(|to| { for i in 1..=3 { let _ = to.send("سلام {i}"); Clock.sleep_ms(400) } }) }
route GET "/ever" () -> Response needs { Clock, Fs } { Response.events(|to| { Fs.write("DIR/ever", "on") catch _ {}; while to.send("x") { Clock.sleep_ms(50) }; Fs.write("DIR/ever", "off") catch _ {} }) }
route GET "/bad" () -> Response { Response.events(|to| { let _ = to.send("one"); let xs = [1]; let _ = to.send("{xs[7]}") }) }
route GET "/echo" (req: Request) -> Response { Response.socket(req, |s| { while let Some(m) = s.receive() { if m == "bye" { return }; let _ = s.send("you said {m}") } }) }
route GET "/room/{name}" (req: Request, name: str) -> Response {
    Response.socket(req, |s| {
        let room = Topic.join("room")
        let _ = s.send("welcome {name}")
        while let Some(p) = Channel.select([s.inbox, room]) {
            if p.index == 1 { let _ = s.send(p.value) } else { let _ = Topic.send("room", "{name}: {p.value}") }
            if p.value == "leave" { return }
        }
    })
}
fn main() fails { serve((Env.get("PORT") ?? "8080").to_i64() ?? 8080, app)? }
'''.replace('DIR',d.replace('\\','/')))
log=open(d+'/log','w+',encoding='utf8'); p=subprocess.Popen([Z,'run',f],env=dict(os.environ,PORT=str(port)),stderr=log)
def ok(x,what):
    global n
    if not x: log.flush(); print('FAILED',what,open(d+'/log',encoding='utf8').read()[-900:],flush=True); sys.exit(1)
    n+=1
def ask(path,more='',v='1.1'):
    c=socket.create_connection(('127.0.0.1',port),timeout=10); c.sendall(f'GET {path} HTTP/{v}\r\nHost: here.ir\r\n{more}\r\n'.encode()); h=b''
    while b'\r\n\r\n' not in h: b=c.recv(1); assert b,h; h+=b
    return c,h.decode()
class WS:
    def __init__(s,path,origin='https://here.ir'):
        k=base64.b64encode(os.urandom(16)).decode(); s.c,s.h=ask(path,f'Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {k}\r\nOrigin: {origin}\r\n'); s.good=base64.b64encode(hashlib.sha1((k+'258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode() in s.h
    def raw(s,op,b):
        m=os.urandom(4); l=len(b); s.c.sendall(bytes([0x80|op])+(bytes([0x80|l]) if l<126 else bytes([0xFE])+struct.pack('>H',l) if l<65536 else bytes([0xFF])+struct.pack('>Q',l))+m+bytes(x^m[i%4] for i,x in enumerate(b)))
    def say(s,t): s.raw(1,t.encode())
    def take(s,k):
        b=b''
        while len(b)<k: x=s.c.recv(k-len(b)); assert x,'closed'; b+=x
        return b
    def hear(s):
        a,l=s.take(2); l&=127; l=struct.unpack('>H',s.take(2))[0] if l==126 else struct.unpack('>Q',s.take(8))[0] if l==127 else l; b=s.take(l); return (a&15,b.decode() if a&15==1 else b)
try:
    for _ in range(100):
        ok(p.poll() is None,'the program does not start')
        try: ask('/')[0].close(); break
        except OSError: time.sleep(.1)
    c,h=ask('/count','Connection: close\r\n','1.0'); t=time.time(); at=[]; b=b''; ok('text/event-stream' in h and '%live' not in h,'head of events')
    while x:=c.recv(4096): b+=x; at.append(time.time()-t)
    ok(b.decode()==''.join(f'data: سلام {i}\n\n' for i in (1,2,3)),b); ok(at[0]<.3 and at[-1]>.6,('events come one by one',at))
    c,h=ask('/bad','','1.0'); b=b''
    while x:=c.recv(4096): b+=x
    ok(b==b'data: one\n\n','a mistake ends the answer'); log.flush(); ok('a live answer stopped' in open(d+'/log',encoding='utf8').read(),'and is written down')
    c,h=ask('/ever'); c.recv(100); ok(open(d+'/ever').read()=='on','work has begun'); c.close(); t=time.time()
    while open(d+'/ever').read()!='off' and time.time()-t<8: time.sleep(.05)
    ok(open(d+'/ever').read()=='off','work ends when the visitor leaves')
    w=WS('/echo'); ok(w.good,w.h); big='سلام '*20000
    for m in ('hi','',big): w.say(m); ok(w.hear()==(1,'you said '+m),'echo of '+m[:9])
    w.raw(9,b'p'); ok(w.hear()==(10,b'p'),'ping'); w.say('bye'); ok(w.hear()[0]==8,'the program ends it')
    ok('403' in WS('/echo','https://evil.ir').h.split('\r\n')[0],'other sites are refused'); ok('426' in ask('/echo')[1].split('\r\n')[0],'no WebSocket asked for')
    w=WS('/echo'); w.raw(1,b'\xff\xfe'); 
    try: ok(w.hear()[0]==8,'broken text')
    except (AssertionError,OSError): n+=1
    a,b=WS('/room/a'),WS('/room/b'); ok(a.hear()[1]=='welcome a' and b.hear()[1]=='welcome b','welcome'); a.say('hello'); ok(a.hear()[1]==b.hear()[1]=='a: hello','everybody hears'); a.c.close(); time.sleep(.3); b.say('still here'); ok(b.hear()[1]=='b: still here','one left, the room lives')
    all=[WS('/echo') for _ in range(200)]
    for i,w in enumerate(all): w.say(str(i))
    ok([w.hear()[1] for w in all]==[f'you said {i}' for i in range(200)],'200 at once'); ok(ask('/')[1].startswith('HTTP/1.1 200'),'alive'); print(n,'checks of live answers passed')
finally: p.kill()
