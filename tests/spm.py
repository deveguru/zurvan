"""SentencePiece of Zurvan against the `sentencepiece` library: models trained here (Unigram and BPE, with NFKC rules or none,
with bytes for unknown letters, with user defined pieces, as Llama 2 sets it), the same numbers for every sentence and the same
text back. Skipped without sentencepiece (pip install sentencepiece). usage: spm.py [zurvan]"""
import json,os,random,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: import sentencepiece as spm
except ImportError: print('skipped: no sentencepiece here'); sys.exit(0)
D=tempfile.mkdtemp(); random.seed(5)
words='the language of silence and awakening runs fast agents web data model token piece learn train write read files columns zurvan guru dragon'.split()+'زبان سکوت بیداری برنامه داده مدل توکن نوشتن خواندن پرونده ستون زروان گورو اژدها سریع'.split()
lines=[' '.join(random.choice(words)+random.choice(['','s','ing','ها','ی','.',',']) for _ in range(random.randint(3,14))) for _ in range(4000)]
open(D+'/c.txt','w',encoding='utf8').write('\n'.join(lines))
CONFIGS={
 'unigram':dict(model_type='unigram',vocab_size=400),
 'unigram-bytes':dict(model_type='unigram',vocab_size=500,byte_fallback=True,user_defined_symbols=['<tool>','زروان']),
 'bpe-llama':dict(model_type='bpe',vocab_size=500,byte_fallback=True,normalization_rule_name='identity',remove_extra_whitespaces=False,add_dummy_prefix=True,split_digits=True),
 'bpe-nfkc':dict(model_type='bpe',vocab_size=450),
}
for name,c in CONFIGS.items(): spm.SentencePieceTrainer.train(input=D+'/c.txt',model_prefix=f'{D}/{name}',character_coverage=1.0,hard_vocab_limit=False,minloglevel=2,**c)
TESTS=['the language of silence','  زبان   سکوت  و بیداری  ','ＡＢＣ fullwidth ① and ﬁ ligature','emoji 🐉 and 漢字 unseen','<tool> زروان runs <tool>x','tabs\tand\nnew lines',
 'numbers 12345 and 3.14','','   ','agents agents agents learn learning learned','زروانها و گوروی سریع','Mixed زبان and model داده.', 'x'*3+' '+'ـ'*4, 'ok'+chr(0x200c)+'نیم‌فاصله']
open(D+'/t.json','w',encoding='utf8').write(json.dumps(TESTS,ensure_ascii=False))
src='''fn main() needs { Fs, Env } {
    let tests: List<str> = Json.decode(Fs.read(Env.args()[0]) catch e { "[]" }) catch e { [] }
    for path in Env.args().slice(1, Env.args().len()) {
        let m = SentencePiece.read(Fs.read_bytes(path) catch e { Bytes.of("") }) catch e { print("!{e}"); continue }
        var out: List<List<i64>> = []
        var back: List<str> = []
        for t in tests { let ids = m.encode(t); out.push(ids); back.push(m.decode(ids)) }
        print(Json.encode(["ids": Json.encode(out), "back": Json.encode(back), "size": "{m.pieces.len()}"]))
    }
}
'''
open(D+'/r.zur','w',encoding='utf8').write(src)
paths=[f'{D}/{n}.model' for n in CONFIGS]
r=subprocess.run([Z,'run',D+'/r.zur',D+'/t.json',*paths],capture_output=True,text=True,encoding='utf8')
out=r.stdout.strip().splitlines()
if r.returncode or len(out)!=len(paths): print('FAILED to run',r.stdout[-1500:],r.stderr[-2500:]); sys.exit(1)
bad=0; n=0
for name,l in zip(CONFIGS,out):
    if l.startswith('!'): bad+=1; n+=1; print('FAILED',name,l); continue
    g=json.loads(l); ids=json.loads(g['ids']); back=json.loads(g['back']); sp=spm.SentencePieceProcessor(model_file=f'{D}/{name}.model')
    n+=1
    if int(g['size'])!=sp.get_piece_size(): bad+=1; print('FAILED',name,'pieces',g['size'],sp.get_piece_size())
    for t,a,b in zip(TESTS,ids,back):
        e=sp.encode(t); n+=2
        if a!=e: bad+=1; print(f'FAILED {name}: {t!r}\n  zurvan {a} {[sp.id_to_piece(i) for i in a]}\n  library {e} {[sp.id_to_piece(i) for i in e]}')
        if b!=sp.decode(e): bad+=1; print(f'FAILED {name} back: {t!r}: {b!r} is not {sp.decode(e)!r}')
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of SentencePiece against the library {spm.__version__}: Unigram and BPE, NFKC and none, bytes for unknown letters, user defined pieces')
