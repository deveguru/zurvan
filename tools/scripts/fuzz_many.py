"""Many random programs at low priority. usage: fuzz_many.py PROGRAM FIRST_SEED BATCHES (200 programs each)"""
import subprocess,sys,time
from concurrent.futures import ThreadPoolExecutor
z,a,n=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]); t=time.time(); done=[0,0]
def one(s):
    r=subprocess.run([sys.executable,'E:/Zurvan/tests/fuzz.py',z,'200',str(s)],capture_output=True,text=True,encoding='utf8',creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    done[0]+=200
    if r.returncode: done[1]+=1; print('SEED',s,(r.stdout+r.stderr)[:2500],flush=True)
with ThreadPoolExecutor(3) as ex: list(ex.map(one,range(a,a+n)))
print(done[0],'programs,',done[1],'bad batches,',f'{time.time()-t:.0f}s'); sys.exit(bool(done[1]))
