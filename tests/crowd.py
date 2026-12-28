"""A thousand visitors who all wait at the same time, on a few threads. usage: crowd.py [zurvan] [how many]"""
import asyncio,os,socket,subprocess,sys,tempfile,time
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; N=int(sys.argv[2]) if len(sys.argv)>2 else 1000
s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); d=tempfile.mkdtemp(); f=d+'/crowd.zur'
open(f,'w',encoding='utf8').write('''route GET "/" () -> str { "ready" }
route GET "/slow/{n}" (n: i64) -> str needs { Clock } { Clock.sleep_ms(3000); "{n}" }
fn main() fails { serve((Env.get("PORT") ?? "8080").to_i64() ?? 8080, app)? }
''')
log=open(d+'/log','w+'); p=subprocess.Popen([Z,'run',f],env=dict(os.environ,PORT=str(port),ZURVAN_CORES='2'),stderr=log)
def threads():
    if os.path.exists(f'/proc/{p.pid}/status'): return int(open(f'/proc/{p.pid}/status').read().split('Threads:')[1].split()[0])
    try: import psutil; return psutil.Process(p.pid).num_threads()
    except ImportError: return 0
async def get(path):
    r,w=await asyncio.open_connection('127.0.0.1',port); w.write(f'GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n'.encode()); b=await r.read(); w.close(); return b.split(b'\r\n\r\n',1)[-1].decode()
async def main():
    for _ in range(100):
        try: await get('/'); break
        except OSError: await asyncio.sleep(.1)
    t=time.time(); all=[asyncio.create_task(get(f'/slow/{i}')) for i in range(N)]; await asyncio.sleep(2); n=threads(); a=time.time(); assert await get('/')=='ready'; quick=time.time()-a
    r=await asyncio.gather(*all); el=time.time()-t; assert r==[str(i) for i in range(N)],[x for i,x in enumerate(r) if x!=str(i)][:3]
    assert el<15 and quick<1 and n<100,(el,quick,n); print(f'{N} waiting visitors answered in {el:.1f} s on {n} threads; a new one in between after {quick*1000:.0f} ms')
try: asyncio.run(main())
finally: p.kill()
