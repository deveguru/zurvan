"""The door of a server: certificates, https, and handing requests to the site. usage: gate.py ZURVAN [pebble]
Without `pebble` a certificate made here stands in place of a real one. With it, a real authority for tests (Let's Encrypt's
Pebble) runs at https://localhost:14000 and makes them; it must look for sites on port 5002, and ZURVAN_ACME_CA must name its root."""
import http.client,http.server,json,os,shutil,socket,ssl,subprocess,sys,tempfile,threading,time
Z=os.path.abspath(sys.argv[1]); real='pebble' in sys.argv; D=tempfile.mkdtemp()+'/'; n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',str(why)[:1500],open(D+'log',errors='replace').read()[-2500:]); sys.exit(1)
def free(): s=socket.socket(); s.bind(('127.0.0.1',0)); p=s.getsockname()[1]; s.close(); return p
class Site(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*a): pass
    def do_GET(self):
        if self.headers.get('Upgrade')=='echo':
            self.wfile.write(b'HTTP/1.1 101 Switching Protocols\r\nConnection: upgrade\r\nUpgrade: echo\r\n\r\n'); self.wfile.flush(); b=self.connection.recv(100); self.connection.sendall(b[::-1]); self.close_connection=True; return
        b=json.dumps({'path':self.path,'headers':{k.lower():v for k,v in self.headers.items()}}).encode(); self.send_response(200); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_POST(self):
        b=self.rfile.read(int(self.headers['Content-Length'])); self.send_response(201); self.send_header('Transfer-Encoding','chunked'); self.end_headers()
        for c in (b[:1000],b[1000:]): self.wfile.write(b'%x\r\n%s\r\n'%(len(c),c))
        self.wfile.write(b'0\r\n\r\n')
site=http.server.ThreadingHTTPServer(('127.0.0.1',0),Site); threading.Thread(target=site.serve_forever,daemon=True).start()
low,high=(5002,5001) if real else (free(),free()); N=['shop.test.example','www.shop.test.example']; dead='dead.test.example'
os.makedirs(D+'data'); sites=[{'names':N,'port':site.server_port}]+([] if real else [{'names':[dead],'port':free()}]); json.dump({'agreed':True,'authority':'https://localhost:14000/dir','sites':sites},open(D+'list','w'))
def certificate(names,days):
    f=D+'data/'+names[0]; env=dict(os.environ,MSYS_NO_PATHCONV='1')
    r=subprocess.run(['openssl','req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-keyout',f+'.k','-out',f+'.pem','-days',str(days),'-subj','/CN=x','-addext','subjectAltName='+','.join('DNS:'+x for x in names)],capture_output=True,text=True,env=env); assert r.returncode==0,r.stderr
    subprocess.run(['openssl','pkcs8','-topk8','-nocrypt','-in',f+'.k','-outform','DER','-out',f+'.key'],check=True,capture_output=True,env=env); open(f+'.names','w').write(' '.join(names))
if not real:
    if not shutil.which('openssl'): print('no openssl here: skipped'); sys.exit(0)
    certificate(N,90); certificate([dead],90)
log=open(D+'log','wb'); g=subprocess.Popen([Z,'gate',D+'list',D+'data','--http',str(low),'--https',str(high)],stdout=log,stderr=log)
def rest(s):
    b=b''
    while True:
        try: c=s.recv(9000)
        except (ssl.SSLEOFError,ConnectionResetError): break
        if not c: break
        b+=c
    return b
def plain(req): s=socket.create_connection(('127.0.0.1',low),timeout=20); s.sendall(req); return rest(s)
def tls(name): return ssl._create_unverified_context().wrap_socket(socket.create_connection(('127.0.0.1',high),timeout=20),server_hostname=name)
def ask(req,name=N[0]): s=tls(name); s.sendall(req); return rest(s)
first=lambda b: b.split(b'\r\n')[0]
try:
    for _ in range(100):
        try: socket.create_connection(('127.0.0.1',high),timeout=1).close(); break
        except OSError: time.sleep(.1)
    if real:
        for _ in range(240):
            if os.path.exists(D+f'data/{N[0]}.pem'): break
            time.sleep(.25)
        ok(os.path.exists(D+f'data/{N[0]}.pem'),'a certificate from the authority')
        t=subprocess.run(['openssl','x509','-in',D+f'data/{N[0]}.pem','-noout','-text'],capture_output=True,text=True).stdout; ok(all('DNS:'+x in t for x in N) and 'Pebble' in t,t)
    a=plain(f'GET /a?b=1 HTTP/1.1\r\nHost: {N[1]}\r\nConnection: close\r\n\r\n'.encode()); ok(first(a).startswith(b'HTTP/1.1 308') and f'location: https://{N[1]}/a?b=1'.encode() in a,a)
    ok(b' 421 ' in first(plain(b'GET / HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n')),'another name on port 80')
    ok(b' 404 ' in first(plain(b'GET /.well-known/acme-challenge/x HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n')),'an unknown proof')
    a=ask(f'GET /a%20b?c=1 HTTP/1.1\r\nHost: {N[0]}\r\nX-Forwarded-For: 6.6.6.6\r\nX-Real-IP: 6.6.6.6\r\nForwarded: for=6.6.6.6\r\nX-Secret: 1\r\nConnection: close, X-Secret\r\n\r\n'.encode()); j=json.loads(a.split(b'\r\n\r\n',1)[1]); h=j['headers']
    ok(j['path']=='/a%20b?c=1' and h['host']==N[0] and h['x-forwarded-for']=='127.0.0.1' and h['x-forwarded-proto']=='https' and '6.6.6.6' not in str(h) and 'x-secret' not in h,j)
    b=os.urandom(300_000); s=tls(N[0]); s.sendall(f'POST /up HTTP/1.1\r\nHost: {N[0]}\r\nContent-Length: {len(b)}\r\n\r\n'.encode()+b); r=http.client.HTTPResponse(s); r.begin(); ok(r.status==201 and r.read()==b,'a large body there and back')
    s.sendall(f'GET /second HTTP/1.1\r\nHost: {N[0]}\r\nConnection: close\r\n\r\n'.encode()); r=http.client.HTTPResponse(s); r.begin(); ok(json.loads(r.read())['path']=='/second','two requests on one line')
    s=tls(N[0]); s.sendall(f'GET /ws HTTP/1.1\r\nHost: {N[0]}\r\nConnection: Upgrade\r\nUpgrade: echo\r\n\r\n'.encode()); a=s.recv(999); ok(b' 101 ' in first(a),a); s.sendall(b'abc'); ok(s.recv(9)==b'cba','both ways after an upgrade')
    ok(b' 421 ' in first(ask(b'GET / HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n')),'another name inside')
    ok(b' 400 ' in first(ask(f'POST / HTTP/1.1\r\nHost: {N[0]}\r\nContent-Length: 5\r\nContent-Length: 6\r\nConnection: close\r\n\r\nhello!'.encode())),'two lengths')
    try: tls('unknown.example'); known=True
    except (ssl.SSLError,OSError): known=False
    ok(not known,'a name without a certificate')
    if not real: ok(b' 502 ' in first(ask(f'GET / HTTP/1.1\r\nHost: {dead}\r\nConnection: close\r\n\r\n'.encode(),dead)),'a site that is off')
    t=[]
    def many():
        for _ in range(20): t.append(b' 200 ' in first(ask(f'GET / HTTP/1.1\r\nHost: {N[0]}\r\nConnection: close\r\n\r\n'.encode())))
    T=[threading.Thread(target=many) for _ in range(8)]; [x.start() for x in T]; [x.join() for x in T]; ok(len(t)==160 and all(t),t.count(False)); ok(g.poll() is None,'the door is still open')
finally: g.kill(); g.wait()
print(n,'checks of the door passed'+(' with a real authority' if real else ''))
