"""Builds the runtimes for web pages, without and with `Regex`, and puts them, packed, where the compiler takes them from."""
import gzip,os,subprocess,sys
R=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..'); T=os.environ.get('CARGO_TARGET_DIR',os.path.join(R,'target'))
for name,more in (('runtime',[]),('runtime-patterns',['--features','patterns'])):
    c=['cargo','build','--profile','web','--target','wasm32-unknown-unknown','-p','zurvan-page','--message-format','short',*more]
    if os.path.exists('E:/Zurvan/tools/scripts/zrun.py'): c=[sys.executable,'E:/Zurvan/tools/scripts/zrun.py','--']+c
    r=subprocess.run(c,cwd=R,capture_output=True,text=True,encoding='utf8')
    if r.returncode: print('\n'.join([l for l in r.stderr.split('\n') if 'error' in l][:40]) or r.stderr[-3000:]); sys.exit(1)
    b=open(os.path.join(T,'wasm32-unknown-unknown','web','zurvan_page.wasm'),'rb').read(); z=gzip.compress(b,9,mtime=0); open(os.path.join(R,'crates','zurvan','web',name+'.wasm.gz'),'wb').write(z); print(f'{name} {len(b)/1e3:.0f} KB, packed {len(z)/1e3:.0f} KB')
