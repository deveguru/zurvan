"""tests/browser.zur in a real Chrome without a window: a made-up camera and microphone, WebGL and WebGPU drawn by the processor
(SwiftShader, so the graphics card is never used), served from 127.0.0.1 so that the page is a secure place. The page sends what
every check says to this server. Without Chrome or Edge this says so and passes nothing. usage: browser.py [zurvan] [--show]"""
import http.server,json,os,shutil,subprocess,sys,tempfile,threading
Z=next((a for a in sys.argv[1:] if not a.startswith('--')),'E:/Zurvan/target/win/debug/zurvan.exe')
H=os.path.dirname(os.path.abspath(__file__))
def find():
    for p in [os.environ.get('CHROME',''),r'C:\Program Files\Google\Chrome\Application\chrome.exe',r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe','/usr/bin/google-chrome','/usr/bin/chromium','/usr/bin/chromium-browser','/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']:
        if p and os.path.isfile(p): return p
    return shutil.which('google-chrome') or shutil.which('chromium')
C=find()
if not C: print('skipped: no Chrome or Edge here'); sys.exit(0)
D=tempfile.mkdtemp(); page=D+'/page'
b=subprocess.run([Z,'build',H+'/browser.zur','--target','web','-o',page],capture_output=True,text=True,encoding='utf8')
if b.returncode: print('FAILED build',b.stdout+b.stderr); sys.exit(1)
def open_page(page,wait=60):
    got={}; done=threading.Event()
    class S(http.server.SimpleHTTPRequestHandler):
        def __init__(s,*a,**k): super().__init__(*a,directory=page,**k)
        def log_message(s,*a): pass
        def end_headers(s): s.send_header('cache-control','no-store'); super().end_headers()
        def do_GET(s):
            if s.path=='/ping': s.send_response(200); s.send_header('content-type','text/plain'); s.end_headers(); s.wfile.write(b'pong'); return
            super().do_GET()
        def do_POST(s):
            n=int(s.headers.get('content-length',0)); got.update(json.loads(s.rfile.read(n) or b'{}')); s.send_response(200); s.end_headers(); s.wfile.write(b'ok'); done.set()
    http.server.SimpleHTTPRequestHandler.extensions_map['.wasm']='application/wasm'; http.server.SimpleHTTPRequestHandler.extensions_map['.mjs']='text/javascript'
    srv=http.server.ThreadingHTTPServer(('127.0.0.1',0),S); threading.Thread(target=srv.serve_forever,daemon=True).start()
    url=f'http://127.0.0.1:{srv.server_address[1]}/index.html'
    flags=['--no-first-run','--no-default-browser-check','--disable-extensions','--disable-background-networking','--disable-sync',f'--user-data-dir={tempfile.mkdtemp()}',
           '--use-fake-device-for-media-stream','--use-fake-ui-for-media-stream','--autoplay-policy=no-user-gesture-required',
           '--use-angle=swiftshader','--enable-unsafe-swiftshader','--enable-unsafe-webgpu','--use-webgpu-adapter=swiftshader','--enable-features=WebGPUService,Vulkan','--enable-logging=stderr','--v=0']
    if '--show' not in sys.argv: flags.insert(0,'--headless=new')
    log=open(D+'/chrome.log','w',encoding='utf8',errors='replace')
    p=subprocess.Popen([C,*flags,url],stdout=log,stderr=subprocess.STDOUT)
    done.wait(wait); p.kill(); p.wait(); srv.shutdown(); log.close()
    if not got:
        t=open(D+'/chrome.log',encoding='utf8',errors='replace').read(); print('FAILED the page sent nothing; what Chrome said:'); print('\n'.join(l for l in t.splitlines() if 'CONSOLE' in l or 'rror' in l)[-3000:]); sys.exit(1)
    return got
got=open_page(page)
CHECKS=['dom','mutation','canvas','webgl','crypto','sign','intl','compress','indexeddb','audio','camera','picture','record','webrtc','rtc-media','webgpu','webcodecs','worker','channel','animation','fetch','locks','storage','observers','wasm','typed']
for c in CHECKS: print(f'  {c:10} {got.get(c,"(no answer)")}')
bad=[c for c in CHECKS if not str(got.get(c,'')).startswith('ok')]
if bad: print('FAILED',', '.join(bad)); sys.exit(1)
# libraries of npm in the browser: lit (a whole tree of ES modules made for the browser), marked, and three.js drawing with WebGL
P=D+'/app'; os.makedirs(P); npm=[]
for x in ['lit','marked','three']:
    r=subprocess.run([Z,'add','npm:'+x,'--in',P],capture_output=True,text=True,encoding='utf8',timeout=600)
    if r.returncode: npm=None; print('  npm: the registry does not answer, the libraries of npm are not checked here:',(r.stdout+r.stderr).strip()[:200]); break
if npm is not None:
    shutil.copy(H+'/browser_npm.zur',P+'/main.zur'); b=subprocess.run([Z,'build',P+'/main.zur','--target','web','-o',D+'/npmpage'],capture_output=True,text=True,encoding='utf8')
    if b.returncode: print('FAILED build of the npm page',b.stdout+b.stderr); sys.exit(1)
    g2=open_page(D+'/npmpage'); NPM=['lit','marked','three']
    for c in NPM: print(f'  {c:10} {g2.get(c,"(no answer)")}')
    bad=[c for c in NPM if not str(g2.get(c,'')).startswith('ok')]
    if bad: print('FAILED',', '.join(bad)); sys.exit(1)
    CHECKS+=NPM
shutil.rmtree(D,ignore_errors=True)
print(f'{len(CHECKS)} checks of the web in a real {os.path.basename(C)}: camera, WebRTC, WebGPU, WebCodecs, WebGL, audio, workers, storage, crypto'+(', and lit, marked and three.js from npm' if npm is not None else ''))
