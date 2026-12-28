"""Start time and memory of the example service while idle and after 2000 requests."""
import ctypes,os,re,subprocess,sys,tempfile,time,urllib.request,statistics as st
Z='E:/Zurvan/dist/zurvan.exe'; T='E:/Zurvan/target/bench/'; os.makedirs(T,exist_ok=True); subprocess.run([Z,'build','E:/Zurvan/examples/hello.zur','-o',T+'hello.exe'],check=True,stdout=subprocess.DEVNULL); subprocess.run([Z,'build','E:/Zurvan/examples/shop.zur','-o',T+'shop.exe'],check=True,stdout=subprocess.DEVNULL)
t=[]
for _ in range(20): a=time.perf_counter(); subprocess.run([T+'hello.exe'],stdout=subprocess.DEVNULL); t.append((time.perf_counter()-a)*1000)
print(f'hello, whole run: median {st.median(t):.0f} ms ({min(t):.0f}-{max(t):.0f})')
p=subprocess.Popen([T+'shop.exe'],env=dict(os.environ,PORT='18733',ZURVAN_DB=tempfile.mkdtemp()+'/a.db'),stderr=subprocess.DEVNULL); op=urllib.request.build_opener(urllib.request.ProxyHandler({})); g=lambda: op.open('http://127.0.0.1:18733/products').read()
def mem(): return re.search(r'([\d,.]+) K',subprocess.run(['tasklist','/FI',f'PID eq {p.pid}'],capture_output=True,text=True).stdout)[1]
try:
    for _ in range(80):
        try: g(); break
        except OSError: time.sleep(.05)
    print('memory idle',mem(),'KB'); a=time.perf_counter()
    for _ in range(2000): g()
    print(f'2000 requests one after another: {(time.perf_counter()-a)/2:.2f} ms each; memory',mem(),'KB')
finally: p.kill()
