"""llama.cpp and whisper.cpp with real models, on the processor only: SmolLM2-135M (GGUF, Q8_0) and Whisper tiny.en, and the
speech of John F. Kennedy that comes with whisper.cpp. The models are looked for in ZURVAN_MODELS (default: target/models);
`python tests/models.py --get` fetches them (about 180 MB). Without models or engines this says so and passes nothing.
usage: models.py [zurvan] [--get]"""
import os,subprocess,sys,tempfile,time,urllib.request
Z=next((a for a in sys.argv[1:] if not a.startswith('--')),'E:/Zurvan/target/win/debug/zurvan.exe')
R=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
M=os.environ.get('ZURVAN_MODELS',os.path.join(R,'target','models')).replace('\\','/')
FILES={'SmolLM2-135M-Instruct-Q8_0.gguf':'https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/resolve/main/SmolLM2-135M-Instruct-Q8_0.gguf',
       'ggml-tiny.en-q5_1.bin':'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en-q5_1.bin',
       'jfk.wav':'https://raw.githubusercontent.com/ggml-org/whisper.cpp/master/samples/jfk.wav'}
if '--get' in sys.argv:
    os.makedirs(M,exist_ok=True)
    for f,u in FILES.items():
        if not os.path.exists(f'{M}/{f}'): urllib.request.urlretrieve(u,f'{M}/{f}.part'); os.replace(f'{M}/{f}.part',f'{M}/{f}')
missing=[f for f in FILES if not os.path.exists(f'{M}/{f}')]
if missing: print(f'skipped: no {", ".join(missing)} in {M} (models.py --get fetches them)'); sys.exit(0)
eng=subprocess.run([Z,'engine','list'],capture_output=True,text=True,encoding='utf8').stdout
have={l.split()[0] for l in eng.splitlines() if l.strip() and 'not here' not in l}
if not {'llama','whisper'}<=have: print('skipped: `zurvan engine add llama` and `zurvan engine add whisper` are needed'); sys.exit(0)
n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
D=tempfile.mkdtemp().replace('\\','/')
open(D+'/m.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Process, Fs, Env }} {{
    let m = "{M}/SmolLM2-135M-Instruct-Q8_0.gguf"
    print(Llama.write(m, "The capital of France is", LlamaPlan.of(8))?)
    print(Llama.write(m, "The capital of France is", LlamaPlan.of(8))?)
    var hot = LlamaPlan.of(8)
    hot.heat = 0.9
    hot.seed = 7
    print(Llama.write(m, "Once upon a time", hot)?)
    print(Llama.write(m, "Once upon a time", hot)?)
    print(Llama.chat(m, "You answer in one short sentence.", "What is the capital of France?", LlamaPlan.of(24))?)
    print(Whisper.hear("{M}/ggml-tiny.en-q5_1.bin", "{M}/jfk.wav", "en")?)
    print(Whisper.srt("{M}/ggml-tiny.en-q5_1.bin", "{M}/jfk.wav", "en")?.replace("\\n", " | "))
    print(Llama.write("{M}/no-model.gguf", "x", LlamaPlan.of(2)) catch e {{ "missing: {{e}}" }})
}}''')
t=time.time(); r=subprocess.run([Z,'run',D+'/m.zur'],capture_output=True,text=True,encoding='utf8',timeout=600); took=time.time()-t
ok(r.returncode==0,r.stdout+r.stderr); l=r.stdout.strip().split('\n')
ok('Paris' in l[0],f'llama.cpp knows the capital of France: {l[0]!r}'); ok(l[0]==l[1],'the same seed gives the same text')
ok(l[2]==l[3] and l[2],'with heat the same seed gives the same text too'); ok('[end of text]' not in ''.join(l) and 'EOF' not in ''.join(l),'what the program says about the end is no part of the answer')
ok('Paris' in l[4],f'a chat answer with the template of the model: {l[4]!r}')
w=l[5].lower().replace(',','').replace('.','')
ok('ask not what your country can do for you' in w and 'what you can do for your country' in w,f'whisper.cpp hears Kennedy: {l[5]!r}')
ok(l[6].startswith('1 | 00:00:00,000 --> ') and 'country' in l[6],f'subtitles with times: {l[6]!r}'); ok(l[7].startswith('missing: llama: there is no model'),l[7])
print(f'{n} checks with real models on the processor ({took:.1f} s): llama.cpp writes and chats, whisper.cpp hears and writes subtitles')
