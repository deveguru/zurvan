"""Every example of the guide must compile."""
import re,subprocess,sys,tempfile,os
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; bad=0
B=re.findall(r'```zur\n(.*?)```',open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'../docs/guide.md'),encoding='utf8').read(),re.S)
for b in B:
    f=tempfile.NamedTemporaryFile('w',suffix='.zur',delete=False,encoding='utf8'); f.write(b); f.close(); r=subprocess.run([Z,'check',f.name],capture_output=True,text=True,encoding='utf8'); os.unlink(f.name)
    if r.returncode: bad+=1; print(r.stderr)
print(len(B)-bad,'of',len(B),'guide examples compile'); sys.exit(bad>0)
