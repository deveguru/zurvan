"""The tools around the language: whole sites from pieces, the server for coding agents, the look at the hardware. usage: tools.py [zurvan]"""
import http.client,json,os,re,socket,subprocess,sys,tempfile,time
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; D=tempfile.mkdtemp(); n=0
def r(*a,**k): return subprocess.run([Z,*a],capture_output=True,text=True,encoding='utf8',timeout=100,cwd=D,**k)
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',str(why)[:1500]); sys.exit(1)
# every piece alone and all of them, in both languages
for name,ask,lang in [('page','page','en'),('blog','blog','fa'),('shop','shop','en'),('form','form','fa'),('assistant','assistant','en'),('server','server','fa'),('all','blog,shop,form,assistant','fa')]:
    x=r('new',name,'--with',ask,'--lang',lang); ok(x.returncode==0,x.stderr); x=r('test',name,'--no-cache'); ok(x.returncode==0 and ' 0 failed' in x.stdout,x.stdout+x.stderr)
# a piece that comes later leaves your own changes alone
p=D+'/blog/blog.zur'; s=open(p,encoding='utf8').read(); open(p,'w',encoding='utf8').write(s+'// mine\n'); x=r('with','shop','--at','blog'); ok(x.stdout.strip()=='added shop' and open(p,encoding='utf8').read().endswith('// mine\n'),x.stdout+x.stderr); x=r('check','blog'); ok(x.returncode==0,x.stderr)
for bad in (['new','page','--with','blog'],['new','x','--with','nothing'],['new','y','--with','blog','--lang','de'],['with','blog','--at','nowhere']): x=r(*bad); ok(x.returncode==2,x.stdout+x.stderr)
# as a person uses it: start, first account, sign in, write, and nobody else may
s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); log=open(D+'/log','w+b'); env=dict(os.environ,PORT=str(port),ZURVAN_DB=D+'/site.db'); srv=subprocess.Popen([Z,'run','all'],cwd=D,stdout=log,stderr=log,env=env)
def ask(m,path,visit='',**f):
    from urllib.parse import urlencode; c=http.client.HTTPConnection('127.0.0.1',port,timeout=20); c.request(m,path,urlencode(f) if f else None,{'cookie':'visit='+visit}); a=c.getresponse(); return a.status,{k.lower():v for k,v in a.getheaders()},a.read().decode('utf8')
try:
    for _ in range(100):
        try: a=ask('GET','/health'); break
        except OSError: time.sleep(.1)
    ok(a[2]=='ok',a); log.flush(); key=re.search(r'/first\?key=[\w-]+',open(D+'/log',encoding='utf8').read())[0]
    a=ask('GET',key); v=re.search('visit=([0-9a-f]{64})',a[1]['set-cookie'])[1]; tok=lambda t: re.search('name="csrf" value="([^"]+)"',t)[1]
    ok(ask('POST',key,'',email='a@b.ir',password='long enough 1')[0]>=400,'a form without its token'); a=ask('POST',key,v,csrf=tok(a[2]),email='a@b.ir',password='long enough 1'); ok(a[0]==303,a); ok(ask('GET',key,v)[0]==404,'the first link works once')
    a=ask('POST','/login',v,csrf=tok(ask('GET','/login',v)[2]),email='a@b.ir',password='long enough 1'); ok(a[0]==303 and 'HttpOnly' in a[1]['set-cookie'] and 'Secure' in a[1]['set-cookie'],a); w=re.search('visit=([0-9a-f]{64})',a[1]['set-cookie'])[1]; ok(w!=v,'a new key after signing in')
    a=ask('POST','/admin/blog/0',w,csrf=tok(ask('GET','/admin/blog',w)[2]),title='سلام',text='**hi** <script>alert(1)</script>'); ok(a[0]==303,a); from urllib.parse import quote; a=ask('GET','/blog/'+quote('سلام')); ok('<strong>hi</strong>' in a[2] and '<script>alert' not in a[2] and "default-src 'self'" in a[1]['content-security-policy'],a)
    for path in ('/admin','/admin/users','/admin/shop','/admin/orders','/admin/messages','/admin/docs'): ok(ask('GET',path,v)[0]==303 and ask('GET',path,w)[0]==200,path)
finally: srv.kill(); srv.wait()
# the server for coding agents
def mcp(*m,extra=()): x=subprocess.run([Z,'mcp',*extra],input='\n'.join(x if isinstance(x,str) else json.dumps(x) for x in m)+'\n',capture_output=True,text=True,encoding='utf8',timeout=60); return [json.loads(l) for l in x.stdout.splitlines()]
call=lambda i,t,**a: {'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':t,'arguments':a}}
a=mcp({'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-06-18'}},{'jsonrpc':'2.0','method':'notifications/initialized'},call(2,'check',code='fn main() { let x: i64 = "a" }'),call(3,'test',code='fn main() {}\ntest "a" { assert 1 + 1 == 2 }'),call(4,'test',code='fn main() {}\ntest "b" needs { Fs } { assert Fs.exists("x") }'),call(5,'run',code='fn main() { print("hi") }'),call(6,'library',word='Csv'),call(7,'known',word='redis'),call(8,'guide',word='agents'),'no json',{'jsonrpc':'2.0','id':9,'method':'nothing'})
ok([x.get('id') for x in a]==[1,2,3,4,5,6,7,8,None,9],a); T=lambda x: x['result']['content'][0]['text']
ok(a[1]['result']['isError'] and 'expected `i64`' in T(a[1]) and not a[2]['result']['isError'] and a[3]['result']['isError'] and 'real services' in T(a[3]),a[:4]); ok('error' in a[4] and 'Csv' in T(a[5]) and 'Redis' in T(a[6]) and 'agent' in T(a[7]) and a[8]['error']['code']==-32700 and a[9]['error']['code']==-32601,a[4:])
a=mcp(call(1,'run',code='fn main() { print("hi") }'),call(2,'run',code='fn main() { panic("no") }'),extra=('--allow-run',)); ok(T(a[0]).strip()=='hi' and a[1]['result']['isError'],a)
h=json.loads(r('hardware','--json').stdout); ok(h['seen']['memory_mb']>0 and h['plan']['cores']>=1 and h['plan']['why'],h)
print(n,'checks of the tools passed')
