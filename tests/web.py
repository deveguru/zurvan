"""Runs the example service for real: server, database, wrong input, a crash, many users at once, and CGI. usage: web.py [zurvan] """
import json,os,socket,subprocess,sys,tempfile,time,urllib.request,urllib.error
from concurrent.futures import ThreadPoolExecutor
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; S=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','examples','shop.zur')
s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); d=tempfile.mkdtemp(); env=dict(os.environ,PORT=str(port),ZURVAN_DB=d+'/shop.db'); env.pop('LEMURA_API_KEY',None)
op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
def call(m,p,b=None):
    r=urllib.request.Request(f'http://127.0.0.1:{port}{p}',method=m,data=None if b is None else (b if isinstance(b,bytes) else json.dumps(b).encode()))
    try: x=op.open(r,timeout=20); return x.status,x.read().decode()
    except urllib.error.HTTPError as e: return e.code,e.read().decode()
log=open(d+'/log','w+'); p=subprocess.Popen([Z,'run',S],env=env,stderr=log)
n=0
def eq(a,b,what):
    global n
    if a!=b: p.kill(); print('FAILED',what,'\n got',a,'\nwant',b); sys.exit(1)
    n+=1
try:
    for _ in range(100):
        try: call('GET','/'); break
        except OSError: time.sleep(.1)
    eq(call('POST','/products',{'name':'چای','price':120000}),(201,'{"id":1,"name":"چای","price":120000}'),'create')
    eq((call('HEAD','/products/1'),call('HEAD','/products/2')[0]),((200,''),404),'only the head');
    eq(call('GET','/products/1')[0],200,'read'); eq(call('GET','/products/2'),(404,'{"error":"no product 2"}'),'missing'); eq(call('GET','/products/x')[0],400,'bad id')
    eq(call('POST','/products',{'name':'x'}),(400,'{"error":"price: missing"}'),'missing field'); eq(call('POST','/products',b'{oops')[0],400,'bad json'); eq(call('POST','/products',b'\xff\xfe')[0],415,'not text')
    eq(call('GET','/products?name=%27%3B%20DROP%20TABLE%20products%3B--'),(200,'[]'),'sql injection'); eq(json.loads(call('GET','/products?name=%DA%86')[1])[0]['name'],'چای','persian query')
    eq(json.loads(call('POST','/search',{'text':'بازگشت کالا چند روز'})[1])[0]['source'],'بازگشت','document search')
    eq(op.open(f'http://127.0.0.1:{port}/').headers['X-Powered-By'],'Zurvan','what it is made with')
    eq(call('GET','/crash'),(500,'{"error":"internal error"}'),'crash'); eq(call('GET','/')[0],200,'alive after a crash'); eq(call('POST','/ask',{'text':'hi'}),(500,'{"error":"internal error"}'),'no key')
    t=time.time()
    with ThreadPoolExecutor(32) as ex: r=list(ex.map(lambda i:call('POST','/products',{'name':f'p{i}','price':i})[0],range(400)))
    eq(r,[201]*400,'400 writes at once'); eq(len(json.loads(call('GET','/products')[1])),401,'no write lost'); el=time.time()-t
    q=subprocess.run([Z,'run',S],env=dict(env,GATEWAY_INTERFACE='CGI/1.1',REQUEST_METHOD='GET',PATH_INFO='/products/1',QUERY_STRING=''),capture_output=True); eq(q.stdout.decode().replace('\r',''),'Status: 200\ncontent-type: application/json\nx-powered-by: Zurvan\n\n{"id":1,"name":"چای","price":120000}','cgi')
    log.flush(); print(n,'web checks passed; 400 writes in',round(el,2),'s')
finally: p.kill()
