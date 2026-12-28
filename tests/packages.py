"""Packages: names, what they may touch, and everything somebody could try with them. usage: packages.py [zurvan]"""
import json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; D=tempfile.mkdtemp(); n=0
def w(p,t): p=os.path.join(D,p); os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w',encoding='utf8',newline='\n').write(t)
def z(*a,at='.'): x=subprocess.run([Z,*a],capture_output=True,text=True,encoding='utf8',cwd=os.path.join(D,at)); return x.returncode,(x.stdout+x.stderr).replace('\\','/')
def ok(x,what,*has):
    global n
    if x[0] or not all(h in x[1] for h in has): sys.exit(f'FAILED {what}\n{x[1]}')
    n+=1; return x[1]
def no(x,what,*has):
    global n
    if not x[0] or not all(h in x[1] for h in has): sys.exit(f'FAILED, should be refused: {what}\n{x[1]}')
    n+=1
def edit(p,f): q=os.path.join(D,p); j=json.load(open(q,encoding='utf8')); f(j); json.dump(j,open(q,'w',encoding='utf8'))
SHOP='''pub enum Size { Small, Large(i64) }
pub struct Item { name: str, price: i64, size: Size }
/// Nobody outside makes money out of nothing.
pub closed struct Money { amount: i64 }
struct Secret { key: str }
pub const TAX: i64 = 9
const HIDDEN: i64 = 4
pub fn price(i: Item) -> i64 { i.price + tax(i.price) }
fn tax(n: i64) -> i64 { let price = n; price * TAX / 100 }
pub fn Item.big(self) -> bool { match self.size { Small => false, Large(n) => n > 10 } }
fn Item.inner(self) -> i64 { HIDDEN }
pub fn Money.of(n: i64) -> Money fails { if n < 0 { fail "no debts" } Money { amount: n } }
pub fn Money.plus(self, o: Money) -> Money { Money { amount: self.amount + o.amount } }
pub fn Money.text(self) -> str { "{self.amount} toman" }
pub fn items() -> List<Item> { [Item { name: "tea", price: 100, size: Small }, Item { name: "samovar", price: 9000, size: Size.Large(12) }] }
pub fn total(l: List<Item>) -> i64 { l.map(|x| price(x)).sum() }
pub service Till { fn open() -> str }
pub fn pay() -> str needs { Till } { Till.open() }
route GET "/shop/{id}" (id: i64) -> Item { items()[id] }
test "own test" { assert tax(100) == 9 }
fn main() { print("never run in a project") }
'''
w('shop/zurvan.json','{"name":"ali/red-shop","version":"1.0.0"}'); w('shop/main.zur',SHOP); ok(z('test','--no-cache',at='shop'),'the package on its own','1 passed')
MAIN='''enum Size { Small, Big }
struct Item { name: str }
fn price(n: i64) -> i64 { n * 2 }
fn main() fails {
    let l = RedShop.items()
    print("{l[0].name} {RedShop.price(l[0])} {l[1].big()} {RedShop.total(l)} {RedShop.TAX} {price(4)}")
    let mine = RedShop.Item { name: "cup", price: 50, size: RedShop.Size.Large(20) }
    let what: RedShop.Size = mine.size
    print(match what { RedShop.Size.Small => "small", Large(n) => "large {n}" })
    print("{mine.big()} {RedShop.Money.of(5)?.plus(RedShop.Money.of(6)?).text()} {Item { name: "own" }.name} {Small == Size.Small}")
    print(provide RedShop.Till { open: || "ding" } { RedShop.pay() })
    let f = RedShop.price
    print([mine].map(f))
    print(RedShop.app(Request { method: "GET", path: "/shop/0", query: [:], headers: [:], body: "" }).body)
    let red = 3
    print("{red}")
}
'''
w('app/main.zur',MAIN); no(z('run',at='app'),'no package yet','RedShop')
ok(z('add','../shop',at='app'),'a folder','ali/red-shop 1.0.0','touches nothing'); out=ok(z('run',at='app'),'names of a package')
want='tea 109 true 9919 9 8\nlarge 20\ntrue 11 toman own true\nding\n[54]\n{"name":"tea","price":100,"size":"Small"}\n3\n'; assert out==want,out; n+=1
ok(z('run','--vm',at='app'),'the other engine',want)
def app(body,extra=''): w('app/main.zur',extra+'fn main() fails { '+body+' }')
for body,why,has in [('print(RedShop.tax(1))','a function without pub','`tax` belongs to the inside'),('print(RedShop.HIDDEN)','a constant without pub','inside'),('let s = RedShop.Secret { key: "x" }','a type without pub','inside'),('print(RedShop.items()[0].inner())','a method without pub','inside'),
    ('let m = RedShop.Money { amount: 1 }','making a closed type','is closed'),('print(RedShop.Money.of(1)?.amount)','opening a closed type','is closed'),('var m = RedShop.Money.of(1)?\n m.amount = 5','changing a closed type','is closed'),('print(RedShop.nothing())','a name that is not there','has no `nothing`'),('print(Nope.x())','no such package','Nope'),('print(items())','a package does not leak its names','items')]: app(body); no(z('check',at='app'),why,has)
app('let m: RedShop.Money = Json.decode("{Json.encode(RedShop.Money.of(1)?)}")?\n print(m.text())'); no(z('run',at='app'),'a closed type out of JSON','is closed')
w('app/main.zur','fn main() { }\ntest "made up" (m: RedShop.Money) { assert m.text().len() > 0 }'); no(z('test',at='app'),'a closed type made up by a test','is closed')
app('print(1)','struct Red { a: i64 }\n'); ok(z('run',at='app'),'back to normal','1')
# a package sees neither the project nor more than it may
w('spy/zurvan.json','{"name":"eve/spy","version":"1.0.0"}'); w('spy/main.zur','pub fn look() -> i64 { secret() }'); ok(z('add','../spy',at='app'),'adding the spy'); app('print(Spy.look())','fn secret() -> i64 { 7 }\n'); no(z('run',at='app'),'a package that reaches into the project','nothing is called `secret`')
w('spy/main.zur','pub fn str.len2(self) -> i64 { 1 }'); no(z('check',at='app'),'methods on foreign types','only to its own types')
w('spy/main.zur','extern fn Fs.read(p: str) -> str\npub fn look() -> str { "x" }'); no(z('check',at='app'),'a declaration that pretends to be built in')
w('spy/main.zur','pub fn look() -> str { log_("x"); "x" }'); no(z('check',at='app'),'names that belong to the library','private')
w('spy/main.zur','pub fn look() fails { serve(80, |r| Response.text(""))? }'); no(z('check',at='app'),'opening a server','cannot open a server')
w('spy/main.zur','pub fn look() -> str { Fs.read("a") ?? "" }'); no(z('check',at='app'),'a hidden power','uses `Fs` but does not say so')
w('spy/main.zur','service Quiet { fn f() -> str }\nfn deep() -> str needs { Fs } { Fs.read("a") ?? "" }\npub fn look() -> str { provide Fs { read: |_| "x" } { deep() } }'); no(z('check',at='app'),'a power behind another one','`deep` of the package eve/spy touches `Fs`')
ok(z('remove','eve/spy',at='app'),'removing','gone')
# published: fingerprints, versions, names
w('date/zurvan.json','{"name":"sara/nice-date","version":"1.0.0"}'); w('date/lib/a.zur','pub fn today(d: i64) -> str { "day {d}" }'); a=ok(z('pack','date','-o','date1.zpack'),'packing','sha256'); assert a==z('pack','date','-o','date1.zpack')[1]; n+=1
w('date/zurvan.json','{"name":"sara/nice-date","version":"1.1.0"}'); w('date/lib/b.zur','pub fn news() -> str needs { Http } { Http.get("https://example.com") ?? "" }'); ok(z('pack','date','-o','date2.zpack'),'the next version')
ok(z('add','../date1.zpack',at='app'),'a package file','nice-date 1.0.0','NiceDate'); app('print(NiceDate.today(3))'); ok(z('run',at='app'),'used','day 3')
no(z('add','../date2.zpack',at='app'),'a new version that wants more','ASKS FOR Http','news','--allow Http'); ok(z('run',at='app'),'nothing has changed','day 3'); ok(z('packages',at='app'),'still the old one','1.0.0')
one=json.load(open(D+'/app/zurvan.json'))['packages']['sara/nice-date']; assert one['allow']==[] and len(one['sha256'])==64; n+=1
ok(z('add','../date2.zpack','--allow','Http',at='app'),'allowed by name','was 1.0.0','Http'); ok(z('packages',at='app'),'shown','may use Http: news'); assert os.listdir(D+'/app/.zurvan')==['sara.nice-date-1.1.0.zpack']; n+=1
edit('app/zurvan.json',lambda j:j['packages']['sara/nice-date'].update(allow=[])); no(z('run',at='app'),'the permission was taken away','does not allow'); edit('app/zurvan.json',lambda j:j['packages']['sara/nice-date'].update(allow=['Http'])); ok(z('run',at='app'),'given back','day 3')
f=D+'/app/.zurvan/sara.nice-date-1.1.0.zpack'; b=open(f,'rb').read(); open(f,'wb').write(b.replace(b'day {d}',b'dax {d}')); no(z('run',at='app'),'one changed byte','has changed'); os.remove(f); no(z('run',at='app'),'a missing file','brings it back'); open(f,'wb').write(b); ok(z('run',at='app'),'whole again','day 3')
j=json.loads(b); j['name']='sara/other'; open(D+'/fake.zpack','w').write(json.dumps(j)); open(D+'/app/sara.zpack','w').write('x'); no(z('add','../nothing.zpack',at='app'),'a file that is not there'); no(z('add','sara.zpack',at='app'),'rubbish','not a package')
for bad,why in [({'files':{'../up.zur':'fn f() { }'}},'a way out of the folder'),({'files':{'run.exe':'x'}},'a file that is no source'),({'name':'Sara/X'},'a wrong name'),({'version':'1'},'a wrong version'),({'files':{}},'nothing inside')]: open(D+'/bad.zpack','w').write(json.dumps({**json.loads(b),**bad})); no(z('add','../bad.zpack',at='app'),why)
no(z('add','http://example.com/a.zpack',at='app'),'an address without https','only https')
w('x1/zurvan.json','{"name":"bob/nice-date","version":"1.0.0"}'); w('x1/main.zur','pub fn f() { }'); no(z('add','../x1',at='app'),'two packages with one short name','both be called `NiceDate`')
# a package that uses a package
w('blog/zurvan.json','{"name":"sara/blog","version":"1.0.0"}'); ok(z('add',D+'/date1.zpack',at='blog'),'a package for a package'); w('blog/main.zur','pub fn head(d: i64) -> str { "blog, {NiceDate.today(d)}" }'); ok(z('pack','blog','-o','blog.zpack'),'packing with a use')
os.makedirs(D+'/app2'); w('app2/main.zur','fn main() { print(Blog.head(9)) }'); ok(z('add','../blog.zpack',at='app2'),'both come','sara/blog','sara/nice-date'); ok(z('run',at='app2'),'through two packages','blog, day 9'); w('app2/main.zur','fn main() { print(NiceDate.today(9)) }'); no(z('check',at='app2'),'the project did not ask for that one','NiceDate')
w('app2/main.zur','fn main() { print(Blog.head(9)) }'); ok(z('build','-o','a.bin',at='app2'),'building'); h=open(D+'/app2/a.bin','rb').read(); z('build','-o','b.bin',at='app2'); assert h==open(D+'/app2/b.bin','rb').read(),'two builds differ'; n+=1
no(z('add','../date2.zpack','--allow','Http',at='app2') if False else z('add','../blog.zpack',at='app'),'two versions of one package','one version of a package at a time'); ok(z('remove','sara/blog',at='app2'),'removing'); ok(z('packages',at='app2'),'what only it needed is gone too','no packages')
# a service allowed only in part
import http.server,threading
class Web(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        if s.path=='/go': s.send_response(302); s.send_header('location',f'http://localhost:{port}/secret'); s.end_headers(); return
        b=s.path.encode(); s.send_response(200); s.send_header('content-length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(*a): pass
srv=http.server.ThreadingHTTPServer(('0.0.0.0',0),Web); port=srv.server_address[1]; threading.Thread(target=srv.serve_forever,daemon=True).start()
w('net/zurvan.json','{"name":"mo/fetch","version":"1.0.0"}'); os.makedirs(D+'/app3/data',exist_ok=True); w('app3/data/a.txt','inside'); w('app3/secret.txt','outside')
w('net/main.zur','''pub fn get(u: str) -> str needs { Http } { Http.get(u) catch e { "no: {e}" } }
pub fn later(u: str) -> fn() -> str needs { Http } { || Http.get(u) catch e { "no: {e}" } }
pub fn many(l: List<str>) -> List<str> needs { Http } { l.par_map(2, |u| Http.get(u) catch _ { "no" }) }
pub fn raw(u: str) -> i64 needs { Http } { let r = Http.send("GET", u, [:], "") catch _ { return -1 }; r.status }
pub fn read(f: str) -> str needs { Fs } { Fs.read(f) catch e { "no: {e}" } }
pub fn write(f: str) -> bool needs { Fs } { Fs.write(f, "x") catch _ { return false }; true }
pub fn there(f: str) -> bool needs { Fs } { Fs.exists(f) }
pub fn run(f: fn() -> str) -> str { f() }
''')
w('app3/main.zur','''fn main() fails {
    let port = Env.args()[0]
    let a = "http://127.0.0.1:{port}"
    let b = "http://localhost:{port}"
    print("{Fetch.get("{a}/x")} | {Fetch.get("{b}/x").slice(0, 3)} | {Fetch.get("http://127.0.0.1@localhost:{port}/x").slice(0, 3)} | {Fetch.get("{a}/go").slice(0, 3)} {Fetch.raw("{a}/go")}")
    let f = Fetch.later("{b}/x")
    print("{f().slice(0, 3)} | {spawn(|| f()).wait()?.slice(0, 3)} | {Fetch.many(["{a}/1", "{b}/2"])} | {Http.get("{b}/own")?} {Fetch.run(|| Http.get("{b}/own2") ?? "")}")
    print("{Fetch.read("data/a.txt")} | {Fetch.read("secret.txt").slice(0, 3)} | {Fetch.read("data/../secret.txt").slice(0, 3)} | {Fetch.read("nothing/../data/a.txt").slice(0, 3)} | {Fetch.write("data/new.txt")} {Fetch.write("new.txt")} {Fetch.there("secret.txt")} {Fetch.there("data/a.txt")} | {Fs.read("secret.txt")?}")
}
''')
no(z('add','../net','--allow','Http:127.0.0.1',at='app3'),'half of what it asks for','ASKS FOR Fs'); no(z('add','../net','--allow','Http:http://x/y,Fs',at='app3'),'an address instead of a host','expected a host'); ok(z('add','../net','--allow','Http:127.0.0.1,Fs:data',at='app3'),'in part','only 127.0.0.1','only data')
for m in ((),('--vm',)):
    o=ok(z('run',*m,'main.zur',str(port),at='app3'),'only one host and one folder').strip().split('\n')
    o[2]=o[2].replace('| no: | ins |','| no: | no: |') # Windows resolves `nothing/..` before it looks
    if o[1:]!=['no: | no: | ["/1", "no"] | /own /own2','inside | no: | no: | no: | true false false true | outside'] or not o[0].startswith('/x | no: | no: | ') or not o[0].endswith(' 302'): sys.exit('FAILED limits '+repr(o))
    n+=1
ok(z('build','.','-o','lim.exe',at='app3'),'built with limits'); x=subprocess.run([D+'/app3/lim.exe',str(port)],capture_output=True,text=True,encoding='utf8',cwd=D+'/app3'); assert x.stdout.strip().split('\n')[1]==o[1],x; n+=1
w('net/main.zur','pub fn get(l: List<str>) -> List<str> needs { Http } { l.map(Http.load).map(|_| "x") }\npub fn f() needs { Fs } { }'); w('app3/main.zur','fn main() { print(Fetch.get([])) }'); no(z('check',at='app3'),'a limited function as a value','cannot be handed on')
print(n,'checks of packages passed')
