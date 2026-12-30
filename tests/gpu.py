"""Tensor.matmul_gpu on the NVIDIA card against Tensor.matmul: odd sizes, a batch, and the time of large matrices. It takes the
card's turn first where the machine shares its card (lemuraedit.gpu); without a card or driver it is skipped.
usage: gpu.py [zurvan]"""
import contextlib,os,subprocess,sys
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
H=os.path.dirname(os.path.abspath(__file__))
turn=contextlib.nullcontext()
if os.path.isdir(r'D:\LemuraAI\LemuraVideoEditor'):
    sys.path.insert(0,r'D:\LemuraAI\LemuraVideoEditor')
    from lemuraedit import gpu
    turn=gpu.Slot("zurvan gpu test", need_mb=900, need_ram_mb=1500)
with turn:
    r=subprocess.run([Z,'run',os.path.join(H,'gpu.zur')],capture_output=True,text=True,encoding='utf8',timeout=900)
out=r.stdout.strip().splitlines()
if r.returncode or not out: print('FAILED to run',r.stdout[-1500:],r.stderr[-2000:]); sys.exit(1)
if out[0].startswith('no card'): print('skipped:',out[0]); sys.exit(0)
bad=[l for l in out[1:] if not l.endswith('true')]
if bad: print('FAILED','\n'.join(bad)); sys.exit(1)
print(f'{len(out)-1} checks of the graphics card ({out[0][5:]}): '+'; '.join(l for l in out if l.startswith(('1024','2048'))))
