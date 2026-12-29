"""Byte-level BPE of Zurvan against the `tokenizers` library of Hugging Face, both ways: Zurvan reads a tokenizer.json that the
library made, and the library reads one that Zurvan made. Every text must give the same numbers. usage: tokens.py [zurvan]
Without the library (pip install tokenizers) the check is skipped."""
import json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: from tokenizers import ByteLevelBPETokenizer, Tokenizer
except ImportError: print('no tokenizers library: skipped'); sys.exit(0)
D=tempfile.mkdtemp().replace('\\','/')
fa=['زبان زروان برای ساختن ایجنت، سرویس وب و بازی ساخته شده است.','سلام دنیا! امروز ۲۹ دسامبر ۲۰۲۶ است و هوا سرد است.','می‌خواهم یک کتابخانهٔ تازه بنویسم که داده‌ها را پاک کند.','این متن نیم‌فاصله، «گیومه» و ویرگول، دارد.']
en=["Hello world, it's a test of the tokenizer.","The quick brown fox jumps over the lazy dog 12345 times!","Don't you think   spaces\tand\ttabs\nand new lines\n\nmatter?","def main():\n    print('hi')  # code too"]
learn=(fa+en)*30
texts=fa+en+['🐉 dragons and 🔥 fire','mixed فارسی and English در یک line','  leading spaces','trailing spaces   ','\n\n\n','a\u200cb','ﷺ ٤٥٦ ۷۸۹ 123','<|end|> special <|end|>x']
open(D+'/learn.json','w',encoding='utf8').write(json.dumps(learn,ensure_ascii=False)); open(D+'/texts.json','w',encoding='utf8').write(json.dumps(texts,ensure_ascii=False))
# the reference makes a tokenizer.json
ref=ByteLevelBPETokenizer(); ref.train_from_iterator(learn,vocab_size=700,min_frequency=2,special_tokens=['<|end|>']); ref.save(D+'/ref.json')
open(D+'/main.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Fs }} {{
    let texts: List<str> = Json.decode(Fs.read("{D}/texts.json")?)?
    let theirs = Bpe.read(Fs.read("{D}/ref.json")?)?
    print(Json.encode(texts.map(|t| theirs.encode(t))))
    print(Json.encode(texts.map(|t| theirs.decode(theirs.encode(t)))))
    let learn: List<str> = Json.decode(Fs.read("{D}/learn.json")?)?
    let mine = Bpe.learn(learn, 700, ["<|end|>"])
    Fs.write("{D}/mine.json", mine.json())?
    print(Json.encode(texts.map(|t| mine.encode(t))))
}}''')
r=subprocess.run([Z,'run',D+'/main.zur'],capture_output=True,text=True,encoding='utf8',timeout=300)
if r.returncode: print('FAILED to run\n',r.stdout[-2000:],r.stderr[-3000:]); sys.exit(1)
out=[json.loads(l) for l in r.stdout.strip().split('\n')[-3:]]
bad=0
def same(a,b,what):
    global bad
    if a!=b: bad+=1; print('FAILED',what,'\n  zurvan ',a,'\n  library',b)
for t,z in zip(texts,out[0]): same(z,ref.encode(t).ids,f'reading the library\'s file: {t!r}')
for t,z in zip(texts,out[1]): same(z,t,f'back to text: {t!r}')
mine=Tokenizer.from_file(D+'/mine.json')
for t,z in zip(texts,out[2]): same(z,mine.encode(t).ids,f'the library reading Zurvan\'s file: {t!r}')
# Unigram, as SentencePiece models use it: the library learns one, Zurvan reads it and must cut every text the same way
from tokenizers import models, trainers, pre_tokenizers, decoders
u=Tokenizer(models.Unigram()); u.pre_tokenizer=pre_tokenizers.Metaspace(); u.decoder=decoders.Metaspace()
u.train_from_iterator(learn,trainers.UnigramTrainer(vocab_size=400,special_tokens=['<unk>','<|end|>'],unk_token='<unk>')); u.save(D+'/uni.json')
open(D+'/uni.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Fs }} {{
    let texts: List<str> = Json.decode(Fs.read("{D}/texts.json")?)?
    let u = Unigram.read(Fs.read("{D}/uni.json")?)?
    print(Json.encode(texts.map(|t| u.encode(t))))
    print(Json.encode(texts.map(|t| u.decode(u.encode(t)))))
}}''')
r=subprocess.run([Z,'run',D+'/uni.zur'],capture_output=True,text=True,encoding='utf8',timeout=300)
if r.returncode: print('FAILED to run Unigram\n',r.stdout[-2000:],r.stderr[-3000:]); sys.exit(1)
ue,ud=[json.loads(l) for l in r.stdout.strip().split('\n')[-2:]]
for t,z in zip(texts,ue): same(z,u.encode(t).ids,f'Unigram: {t!r}')
for t,z,i in zip(texts,ud,ue): same(z,u.decode(i),f'Unigram back to text: {t!r}')
if bad: sys.exit(1)
print(f'{len(texts)*5} checks: the same tokens as tokenizers {__import__("tokenizers").__version__}, byte-level BPE both ways and Unigram')
