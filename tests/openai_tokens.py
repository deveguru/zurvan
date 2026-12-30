"""Bpe.tiktoken of Zurvan against tiktoken of OpenAI: r50k, p50k, cl100k and o200k, on sentences that try the pattern
(spaces before words and numbers, contractions, new lines, code, Persian, emoji, special tokens) and on whole files of
this project; the same numbers and the same text back. Skipped without tiktoken or without its files.
usage: openai_tokens.py [zurvan]"""
import base64,json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
H=os.path.dirname(os.path.abspath(__file__)); R=os.path.join(H,'..')
if os.path.isdir(os.path.join(R,'target/models/tiktoken')): os.environ.setdefault('TIKTOKEN_CACHE_DIR',os.path.join(R,'target/models/tiktoken'))
try: import tiktoken
except ImportError: print('skipped: no tiktoken here'); sys.exit(0)
D=tempfile.mkdtemp(); NAMES=['r50k_base','p50k_base','cl100k_base','o200k_base']; files=[]
for n in NAMES:
    try: e=tiktoken.get_encoding(n)
    except Exception as x: print(f'skipped: the file of {n} does not come ({str(x)[:80]})'); sys.exit(0)
    p=f'{D}/{n}.tiktoken'; open(p,'w').write(''.join(f'{base64.b64encode(t).decode()} {r}\n' for t,r in e._mergeable_ranks.items())); files.append(p)
TESTS=["Hello world","  two spaces  before and after  ","I'm here, it's ok; they've   we'll'd 's","x  = 1   +  23456789\n\n\tif a:\n        return b\n",
 "زبان پارسی و سکوت، ۱۲۳۴ و 1234!","emoji 🐉🔥 and 漢字 and Ünïcödé","<|endoftext|>after special<|endoftext|>","line\r\nwindows\r\n\r\n  ","URL https://zurvan.guru/fa?q=1&x=2#end","CamelCaseWordsAndHTTPServer XMLHttpRequest",
 "trailing spaces   ","\n\n\n","a\n  b\n    c","1/2 3/4 path/to/file.zur","'quoted' \"double\" (paren) [brack] {brace}"]
for f in ['README.md','docs/guide.md','tests/run.py','crates/zurvan/src/lib/tensor.zur']: TESTS.append(open(os.path.join(R,f),encoding='utf8').read())
open(D+'/t.json','w',encoding='utf8').write(json.dumps(TESTS,ensure_ascii=False))
src='''fn main() needs { Fs, Env } {
    let tests: List<str> = Json.decode(Fs.read(Env.args()[0]) catch e { "[]" }) catch e { [] }
    for path in Env.args().slice(1, Env.args().len()) {
        let name = path.split("/").last() ?? ""
        let b = Bpe.tiktoken(Fs.read(path) catch e { "" }, name.replace(".tiktoken", "")) catch e { print("!{e}"); continue }
        let ids = b.encode_all(tests)
        print(Json.encode(["ids": Json.encode(ids), "back": Json.encode(ids.map(|x| b.decode(x)))]))
    }
}
'''
open(D+'/r.zur','w',encoding='utf8').write(src)
r=subprocess.run([Z,'run',D+'/r.zur',D+'/t.json',*files],capture_output=True,text=True,encoding='utf8')
out=r.stdout.strip().splitlines()
if r.returncode or len(out)!=len(files): print('FAILED to run',r.stdout[-1500:],r.stderr[-2500:]); sys.exit(1)
bad=0; n=0; total=0
for name,l in zip(NAMES,out):
    if l.startswith('!'): bad+=1; n+=1; print('FAILED',name,l); continue
    g=json.loads(l); ids=json.loads(g['ids']); back=json.loads(g['back']); e=tiktoken.get_encoding(name)
    for t,a,b in zip(TESTS,ids,back):
        w=e.encode(t,allowed_special='all'); n+=2; total+=len(w)
        if a!=w:
            bad+=1; k=next((i for i in range(min(len(a),len(w))) if a[i]!=w[i]),min(len(a),len(w)))
            print(f'FAILED {name}: {t[:40]!r}… at token {k}: zurvan {[e.decode([x]) for x in a[max(0,k-2):k+3]]} tiktoken {[e.decode([x]) for x in w[max(0,k-2):k+3]]}')
        if b!=e.decode(w): bad+=1; print(f'FAILED {name} back: {t[:40]!r}')
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of Bpe.tiktoken against tiktoken {tiktoken.__version__}: r50k, p50k, cl100k, o200k, {total} tokens the same')
