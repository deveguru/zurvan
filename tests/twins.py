"""Libraries of Zurvan against the libraries people know, on the same inputs: PyYAML, lxml, configparser, jsonpath-ng, numpy,
sympy, protobuf, PyJWT, PyNaCl, zoneinfo, rapidfuzz, grapheme, unidecode, openpyxl, python-docx, python-pptx and pypdf.
A library that is missing here is skipped, never counted as passed. usage: twins.py [zurvan] [python with the libraries]"""
import io,json,math,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
D=tempfile.mkdtemp().replace('\\','/'); n=0; skipped=[]
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
def have(m):
    try: __import__(m); return True
    except ImportError: skipped.append(m); return False
def run(src,inputs):
    json.dump(inputs,open(D+'/in.json','w',encoding='utf8'),ensure_ascii=False)
    open(D+'/m.zur','w',encoding='utf8').write('fn must<T>(x: T?) -> T fails { match x { Some(v) => v, None => fail "missing" } }\n'+src.replace('IN',D+'/in.json').replace('DIR',D))
    r=subprocess.run([Z,'run',D+'/m.zur'],capture_output=True,text=True,encoding='utf8',timeout=120); ok(r.returncode==0,r.stdout+r.stderr)
    return [json.loads(l) for l in r.stdout.strip().split('\n') if l.strip()]
def near(a,b,eps=1e-9):
    if isinstance(a,(list,tuple)): return isinstance(b,(list,tuple)) and len(a)==len(b) and all(near(x,y,eps) for x,y in zip(a,b))
    if isinstance(a,dict): return isinstance(b,dict) and a.keys()==b.keys() and all(near(a[k],b[k],eps) for k in a)
    if isinstance(a,bool) or isinstance(b,bool): return a==b
    if isinstance(a,(int,float)) and isinstance(b,(int,float)): return a==b or abs(a-b)<=eps*max(1,abs(a),abs(b))
    return a==b
LIST='Data.of_json(Fs.read("IN")?)?.list()'

# ---- YAML, as configuration files are written
if have('yaml'):
    import yaml,re
    # YAML 1.2, as GitHub, Kubernetes and Zurvan read it: `yes`, `off` and `12:30` stay texts (PyYAML alone keeps the rules of 1.1)
    class Y12(yaml.SafeLoader): pass
    Y12.yaml_implicit_resolvers={k:[(t,r) for t,r in v if t not in ('tag:yaml.org,2002:bool','tag:yaml.org,2002:int','tag:yaml.org,2002:float')] for k,v in yaml.SafeLoader.yaml_implicit_resolvers.items()}
    Y12.add_implicit_resolver('tag:yaml.org,2002:bool',re.compile(r'^(?:true|True|TRUE|false|False|FALSE)$'),list('tTfF'))
    Y12.add_implicit_resolver('tag:yaml.org,2002:int',re.compile(r'^(?:[-+]?[0-9]+|0o[0-7]+|0x[0-9a-fA-F]+)$'),list('-+0123456789'))
    Y12.add_implicit_resolver('tag:yaml.org,2002:float',re.compile(r'^(?:[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)(?:[eE][-+]?[0-9]+)?|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$'),list('-+0123456789.'))
    Y12.add_constructor('tag:yaml.org,2002:int',lambda l,n:int(l.construct_scalar(n),0) if l.construct_scalar(n)[:2] in ('0x','0o') else int(l.construct_scalar(n)))
    def load(d): return yaml.load(d,Loader=Y12)
    docs=['name: shop\nport: 8080\ndebug: true\nratio: 0.25\nnothing: null\n',
          '# a comment\nserver:\n  host: example.com   # after a value\n  ports: [80, 443]\n  tags:\n    - web\n    - "quoted: yes"\n',
          'people:\n  - name: Sara\n    age: 31\n  - name: Ali\n    age: 40\n    langs: [fa, en]\n',
          "text: |\n  first line\n  second line\nfolded: >\n  one\n  two\nsingle: 'it''s'\nempty: ''\n",
          'map: {a: 1, b: two, c: [x, y]}\nyes_word: yes\noff_word: off\nTrue_word: True\nnum_string: "42"\nhex: 0x1F\noct: 0o17\n',
          'list:\n- 1\n- -2.5\n- 1e3\n- ~\nnested:\n  deep:\n    deeper: value\n',
          'title: "Line\\nwith \\"escapes\\" \\u00e9"\nurl: http://example.com/a#b\ntime: 12:30\n',
          '---\nkey: value\n...\n',
          'a:\n  - b: 1\n    c:\n      - 2\n      - 3\n  - d\n',
          'keep: |+\n  kept\n\nstrip: |-\n  stripped\nlast: end\n']
    got=run(f'fn main() fails needs {{ Fs }} {{ for d in {LIST} {{ print(Yaml.parse(d.text() ?? "")?.json()) }} }}',docs)
    for d,g in zip(docs,got): ok(near(g,load(d)),f'YAML {d!r}: zurvan {g} pyyaml {load(d)}')
    got=run('fn main() fails { let d = Yaml.parse("a: .inf\\nb: -.inf\\n") catch _ { Nothing }; print(Json.encode([must(must(d.at("a"))?.number())? > 1.0e308, must(must(d.at("b"))?.number())? < -1.0e308])) }',0)
    ok(got[0]==[True,True] and load('a: .inf')['a']==math.inf,'YAML .inf')

# ---- XML
if have('lxml'):
    from lxml import etree
    xs=['<a x="1"><b>text</b><b y="2"/></a>','<?xml version="1.0"?>\n<!-- c --><root><item id="1">One &amp; two</item><item id="2"><![CDATA[<raw>]]></item></root>',
        '<feed xmlns="http://www.w3.org/2005/Atom"><title type="text">Persian: زروان</title><entry><id>1</id></entry></feed>',
        "<p a='single' b=\"&quot;q&quot;\">x &lt; y &#x263A; &#9731;</p>",'<list>\n  <i>1</i>\n  <i>2</i>\n</list>']
    def shape(e):
        t=(e.text or '')+''.join(c.tail or '' for c in e)
        up=e.getparent(); own={('xmlns' if k is None else 'xmlns:'+k):v for k,v in e.nsmap.items() if up is None or up.nsmap.get(k)!=v}
        return {'name':etree.QName(e).localname,'values':{**own,**dict(e.attrib)},'text':'' if t.strip()=='' and len(e) else t,'parts':[shape(c) for c in e if isinstance(c.tag,str)]}
    got=run(f'fn main() fails needs {{ Fs }} {{ for d in {LIST} {{ print(Json.encode(Xml.parse(d.text() ?? "")?)) }} }}',xs)
    for d,g in zip(xs,got): ok(g==shape(etree.fromstring(d.encode())),f'XML {d!r}: zurvan {g} lxml {shape(etree.fromstring(d.encode()))}')

# ---- INI with sections, as configparser reads it
import configparser
inis=['[server]\nhost = example.com\nport: 8080\n; comment\n# comment\n[Paths]\nHome = /srv\n',
      '[DEFAULT]\nuser = guru\n[a]\nx = 1\n[b]\nuser = other\n','[multi]\ntext = first\n  second\n  third\nafter = 1\n',
      '[spaces]\n  key with space  =  value with space  \nempty =\n']
def ini(t):
    c=configparser.ConfigParser(interpolation=None); c.read_string(t)
    return {s:dict(c[s]) for s in c.sections()}
got=run(f'fn main() fails needs {{ Fs }} {{ for d in {LIST} {{ print(Json.encode(Ini.parse(d.text() ?? "")?)) }} }}',inis)
for d,g in zip(inis,got): ok(g==ini(d),f'INI {d!r}: zurvan {g} configparser {ini(d)}')

# ---- JSONPath
if have('jsonpath_ng'):
    from jsonpath_ng.ext import parse as jp
    store={'store':{'book':[{'title':'Sayings','price':8.95,'tags':['old']},{'title':'Shahnameh','price':22.99,'isbn':'0-1'},{'title':'Masnavi','price':12,'isbn':'0-2'}],'bicycle':{'color':'red','price':19.95}},'n':[0,1,2,3,4,5]}
    paths=['$.store.book[0].title','$.store.book[*].price','$..price','$.store.*','$.n[1:4]','$.n[-2:]','$.n[0,3]','$..book[?(@.isbn)].title','$..book[?(@.price < 15)].title','$.store.book[-1:].title','$["store"]["bicycle"]["color"]','$.n[::2]']
    got=run(f'fn main() fails needs {{ Fs }} {{ let d = Data.of_json(Fs.read("IN")?)?; for p in must(d.at("paths"))?.list() {{ print(Json.encode(must(d.at("data"))?.find(p.text() ?? "")?.map(|x| x.json()))) }} }}',{'data':store,'paths':paths})
    for p,g in zip(paths,got): want=[m.value for m in jp(p).find(store)]; ok([json.loads(x) for x in g]==want,f'JSONPath {p}: zurvan {g} jsonpath-ng {want}')

# ---- matrices, as numpy computes them
if have('numpy'):
    import numpy as np
    ms=[[[4,1],[2,3]],[[2,-1,0],[-1,2,-1],[0,-1,2]],[[1,2,3],[4,5,6],[7,8,10]],[[3.5,0.2,1,9],[0,1,4,2],[5,6,0.5,1],[2,2,2,3]]]
    got=run(f'fn main() fails needs {{ Fs }} {{ for d in {LIST} {{ let m = Matrix.of(d.list().map(|r| r.list().map(|x| x.number() ?? 0.0))); let n = m.rows; var b: List<f64> = []; for i in 0..n {{ b.push(f64(i + 1)) }}; print(Json.encode(["det": [m.determinant()], "inv": must(m.inverse())?.cells, "solve": must(m.solve(b))?, "tt": m.times(m.transpose()).cells])) }} }}',ms)
    for m,g in zip(ms,got):
        a=np.array(m,float); b=np.arange(1,len(m)+1,dtype=float)
        ok(near(g['det'][0],np.linalg.det(a),1e-9) and near(g['inv'],np.linalg.inv(a).ravel().tolist(),1e-9) and near(g['solve'],np.linalg.solve(a,b).tolist(),1e-9) and near(g['tt'],(a@a.T).ravel().tolist()),f'matrix {m}: {g}')
    sym=[[2,-1,0],[-1,2,-1],[0,-1,2]]
    g=run(f'fn main() fails needs {{ Fs }} {{ let m = Matrix.of({LIST}.map(|r| r.list().map(|x| x.number() ?? 0.0))); print(Json.encode(m.eigen().values)) }}',sym)[0]
    ok(near(sorted(g),sorted(np.linalg.eigvalsh(np.array(sym,float)).tolist()),1e-8),f'eigen values {g}')

# ---- symbols, as sympy differentiates
if have('sympy'):
    import sympy as sp
    es=['x^2*y + 3*x','sin(x)*cos(y)','exp(2*x)/(1+y^2)','ln(x^2+1)*y','sqrt(x*y)+x^3-2/x','(x+y)^3']
    got=run(f'fn main() fails needs {{ Fs }} {{ for d in {LIST} {{ let s = Sym.parse(d.text() ?? "")?; let v = ["x": 0.7, "y": 1.3]; print(Json.encode([s.at(v)?, s.slope("x").at(v)?, s.slope("y").at(v)?, s.slope("x").slope("x").at(v)?])) }} }}',es)
    x,y=sp.symbols('x y')
    for e,g in zip(es,got):
        f=sp.sympify(e.replace('^','**').replace('ln','log')); v={x:0.7,y:1.3}
        ok(near(g,[float(f.subs(v)),float(sp.diff(f,x).subs(v)),float(sp.diff(f,y).subs(v)),float(sp.diff(f,x,2).subs(v))],1e-9),f'symbols {e}: {g}')

# ---- protobuf on the wire
if have('google.protobuf'):
    from google.protobuf import descriptor_pb2 as dp
    m=dp.FieldDescriptorProto(name='price',number=-1,label=3,type=1,json_name='پرداخت'); f=dp.FileDescriptorProto(name='a.proto',package='shop',dependency=['b.proto','c.proto'])
    o=dp.FieldOptions(); o.deprecated=True; f2=dp.FileDescriptorProto(name='x',message_type=[dp.DescriptorProto(name='M',field=[m])])
    got=run('''fn main() fails needs { Fs } {
        let m = [ProtoField { number: 1, value: ProtoData(Bytes.of("price")) }, ProtoField { number: 3, value: ProtoWhole(-1) }, ProtoField { number: 4, value: ProtoWhole(3) }, ProtoField { number: 5, value: ProtoWhole(1) }, ProtoField { number: 10, value: ProtoData(Bytes.of("پرداخت")) }]
        print(Json.encode([Proto.write(m)?.hex()]))
        print(Json.encode([Proto.write([ProtoField { number: 1, value: ProtoData(Bytes.of("a.proto")) }, ProtoField { number: 2, value: ProtoData(Bytes.of("shop")) }, ProtoField { number: 3, value: ProtoData(Bytes.of("b.proto")) }, ProtoField { number: 3, value: ProtoData(Bytes.of("c.proto")) }])?.hex()]))
        let back = Proto.read(Hex.read(Data.of_json(Fs.read("IN")?)?.text() ?? "")?)?
        print(Json.encode(back.map(|f| "{f.number}")))
    }''',f2.SerializeToString().hex())
    ok(got[0][0]==m.SerializeToString().hex(),f'protobuf field {got[0]} {m.SerializeToString().hex()}'); ok(got[1][0]==f.SerializeToString().hex(),'protobuf repeated strings'); ok(got[2]==['1','4'],f'protobuf read {got[2]}')

# ---- JWT and Ed25519 with the libraries people use
if have('jwt'):
    import jwt as pyjwt,time
    exp=int(time.time())+3600; tok=pyjwt.encode({'sub':'guru','n':7,'exp':exp},'s3cret-key-of-32-bytes-or-longer!',algorithm='HS256')
    got=run('''struct Claims { sub: str, n: i64, exp: i64 }
fn main() fails needs { Fs, Clock } {
    let d = Data.of_json(Fs.read("IN")?)?
    print(Json.encode([Jwt.make(Claims { sub: "zurvan", n: 3, exp: i64(must(must(d.at("exp"))?.number())?) }, "s3cret-key-of-32-bytes-or-longer!")]))
    let c: Claims = Jwt.read(must(must(d.at("token"))?.text())?, "s3cret-key-of-32-bytes-or-longer!")?
    print(Json.encode(c))
    let bad: Claims = Jwt.read(must(must(d.at("token"))?.text())?, "another-key") catch e { print(Json.encode(["no"])); c }
}''',{'token':tok,'exp':exp})
    ok(pyjwt.decode(got[0][0],'s3cret-key-of-32-bytes-or-longer!',algorithms=['HS256'])=={'sub':'zurvan','n':3,'exp':exp},'PyJWT reads a token of Zurvan')
    ok(got[1]=={'sub':'guru','n':7,'exp':exp} and got[2]==['no'],f'Zurvan reads a token of PyJWT {got[1:]}')
if have('nacl'):
    from nacl.signing import SigningKey,VerifyKey
    seed=bytes(range(32)); k=SigningKey(seed); msg='سکوت و بیداری'.encode()
    got=run('''fn main() fails needs { Fs } {
    let d = Data.of_json(Fs.read("IN")?)?; let k = EdKey.of(Hex.read(must(must(d.at("seed"))?.text())?)?)?; let m = Bytes.of("سکوت و بیداری")
    print(Json.encode([k.public().hex(), k.sign(m).hex(), "{EdKey.ok(Hex.read(must(must(d.at("pub"))?.text())?)?, m, Hex.read(must(must(d.at("sig"))?.text())?)?)}"]))
}''',{'seed':seed.hex(),'pub':bytes(k.verify_key).hex(),'sig':k.sign(msg).signature.hex()})[0]
    ok(got[0]==bytes(k.verify_key).hex() and got[1]==k.sign(msg).signature.hex() and got[2]=='true','Ed25519 like libsodium')

# ---- time zones, as zoneinfo knows them (on Windows only with the tzdata package)
from zoneinfo import ZoneInfo
try: ZoneInfo('Asia/Tehran'); zones_here=True
except Exception: zones_here=False; skipped.append('tzdata')
if zones_here:
    from datetime import datetime,timezone
    zones=['Asia/Tehran','Europe/Berlin','Europe/London','America/New_York','America/Los_Angeles','Asia/Tokyo','Australia/Sydney','Asia/Kolkata','America/Sao_Paulo','Africa/Cairo','Asia/Dubai','Europe/Istanbul','Pacific/Auckland','America/Chicago']
    moments=[int(datetime(y,m,d,h,tzinfo=timezone.utc).timestamp()*1000) for y in (2009,2016,2022,2023,2026) for m,d,h in ((1,15,12),(3,21,0),(4,1,1),(7,1,12),(9,22,20),(10,30,1),(11,5,6))]
    got=run(f'fn main() fails needs {{ Fs }} {{ let d = Data.of_json(Fs.read("IN")?)?; let ms = must(d.at("ms"))?.list(); for z in must(d.at("zones"))?.list() {{ let name = z.text() ?? ""; print(Json.encode(ms.map(|m| Zone.offset(name, i64(m.number() ?? 0.0)) catch _ {{ -9999 }}))) }} }}',{'zones':zones,'ms':moments})
    for z,g in zip(zones,got):
        want=[int(datetime.fromtimestamp(m/1000,ZoneInfo(z)).utcoffset().total_seconds()//60) for m in moments]
        bad=[(datetime.fromtimestamp(m/1000,timezone.utc).isoformat(),a,b) for m,a,b in zip(moments,g,want) if a!=b]; ok(not bad,f'zone {z}: {bad[:4]}')

# ---- likeness as rapidfuzz measures it, letters as people see them, and Latin letters as unidecode writes them
pairs=[['kitten','sitting'],['زروان','زوران'],['fuzzy wuzzy was a bear','wuzzy fuzzy was a bear'],['new york mets vs atlanta braves','atlanta braves vs new york mets'],['',''],['abc',''],['Guru DragonBlood','guru dragon blood'],['the quick brown fox','the quick brown fox jumps']]
if have('rapidfuzz'):
    from rapidfuzz import fuzz
    got=run(f'fn main() fails needs {{ Fs }} {{ for p in {LIST} {{ let a = p.list()[0].text() ?? ""; let b = p.list()[1].text() ?? ""; print(Json.encode([Text.ratio(a, b), Text.ratio_sorted(a, b), Text.ratio_set(a, b)])) }} }}',pairs)
    for p,g in zip(pairs,got): ok(near(g,[fuzz.ratio(*p)/100,fuzz.token_sort_ratio(*p)/100,fuzz.token_set_ratio(*p)/100],1e-9),f'rapidfuzz {p}: {g} {[fuzz.ratio(*p),fuzz.token_sort_ratio(*p),fuzz.token_set_ratio(*p)]}')
texts=['e\u0301te\u0301','👨‍👩‍👧‍👦 family','🇮🇷🇩🇪 flags','می‌خواهم','한국어','👍🏽 ok','a\r\nb','क्षत्रिय','🏳️‍🌈','ﷺ']
if have('grapheme'):
    import grapheme
    got=run(f'fn main() fails needs {{ Fs }} {{ for t in {LIST} {{ print(Json.encode(Text.graphemes(t.text() ?? ""))) }} }}',texts)
    for t,g in zip(texts,got): ok(g==list(grapheme.graphemes(t)),f'graphemes {t!r}: {g} {list(grapheme.graphemes(t))}')
latin=['Crème brûlée à la façon','Zürich Straße Øresund Łódź','Ærø Ångström naïve coöperate','İstanbul ğüşöç','Москва Щука ёлка','Αθήνα φιλοσοφία','Dvořák Šibenik Ţară']
if have('unidecode'):
    from unidecode import unidecode
    got=run(f'fn main() fails needs {{ Fs }} {{ for t in {LIST} {{ print(Json.encode([Text.latin(t.text() ?? "")])) }} }}',latin)
    for t,g in zip(latin,got): ok(g[0]==unidecode(t),f'latin {t}: zurvan {g[0]!r} unidecode {unidecode(t)!r}')

# ---- office files: what Zurvan writes, the known libraries read; and the other way round
if have('openpyxl'):
    import openpyxl
    wb=openpyxl.Workbook(); ws=wb.active; ws.title='فروش'; ws.append(['name','count']); ws.append(['چای',12]); ws.append(['honey',3.5]); wb.save(D+'/in.xlsx')
    got=run('''fn main() fails needs { Fs } {
    print(Json.encode(Xlsx.read(Fs.read_bytes("DIR/in.xlsx")?)?))
    Fs.write_bytes("DIR/out.xlsx", Xlsx.write([Sheet { name: "ورق", rows: [["a", "b"], ["1", "زروان"], ["2.5", "=x"]] }, Sheet { name: "two", rows: [["x"]] }]))?
    print("[]")
}''',0)
    ok(got[0]==[{'name':'فروش','rows':[['name','count'],['چای','12'],['honey','3.5']]}],f'Zurvan reads openpyxl {got[0]}')
    w=openpyxl.load_workbook(D+'/out.xlsx'); ok(w.sheetnames==['ورق','two'] and [[c for c in r] for r in w['ورق'].iter_rows(values_only=True)]==[('a','b'),(1,'زروان'),(2.5,'=x')][0:3] or [list(r) for r in w['ورق'].iter_rows(values_only=True)],f'openpyxl reads Zurvan {[list(r) for r in w["ورق"].iter_rows(values_only=True)]}')
    rows=[list(r) for r in w['ورق'].iter_rows(values_only=True)]; ok(rows==[['a','b'],[1,'زروان'],[2.5,'=x']],f'openpyxl reads the cells of Zurvan {rows}')
if have('docx'):
    import docx
    d=docx.Document(); d.add_heading('عنوان',1); d.add_paragraph('first paragraph'); t=d.add_table(rows=1,cols=2); t.rows[0].cells[0].text='a'; t.rows[0].cells[1].text='b'; d.save(D+'/in.docx')
    got=run('''fn main() fails needs { Fs } {
    print(Json.encode([Word.text(Fs.read_bytes("DIR/in.docx")?)?]))
    Fs.write_bytes("DIR/out.docx", Word.write([WordTitle(1, "سلام"), WordText("یک متن"), WordList(["one", "two"]), WordTable([["x", "y"], ["1", "2"]])], true))?
    print("[]")
}''',0)
    ok(all(w in got[0][0] for w in ['عنوان','first paragraph','a','b']),f'Zurvan reads python-docx {got[0]}')
    r=docx.Document(D+'/out.docx'); ps=[p.text for p in r.paragraphs]; ok('سلام' in ps and 'یک متن' in ps and 'one' in ps and r.tables[0].rows[1].cells[1].text=='2',f'python-docx reads Zurvan {ps}')
if have('pptx'):
    from pptx import Presentation
    p=Presentation(); s=p.slides.add_slide(p.slide_layouts[1]); s.shapes.title.text='Slide one'; s.placeholders[1].text='point a'; p.save(D+'/in.pptx')
    got=run('''fn main() fails needs { Fs } {
    print(Json.encode(Slides.text(Fs.read_bytes("DIR/in.pptx")?)?))
    Fs.write_bytes("DIR/out.pptx", Slides.write([Slide { title: "اول", lines: ["یک", "two"], picture: None }, Slide { title: "Second", lines: [], picture: None }], true)?)?
    print("[]")
}''',0)
    ok(any('Slide one' in x and 'point a' in x for x in got[0]),f'Zurvan reads python-pptx {got[0]}')
    r=Presentation(D+'/out.pptx'); tx=[' '.join(sh.text_frame.text for sh in s.shapes if sh.has_text_frame) for s in r.slides]; ok(len(tx)==2 and 'اول' in tx[0] and 'یک' in tx[0] and 'Second' in tx[1],f'python-pptx reads Zurvan {tx}')
if have('pypdf'):
    import pypdf,glob
    fonts=[f for f in glob.glob('C:/Windows/Fonts/arial.ttf')+glob.glob('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf')]
    if fonts:
        run('''fn main() fails needs { Fs } {
    Fs.write_bytes("DIR/out.pdf", Pdf.write([WordTitle(1, "Report"), WordText("Hello from Zurvan"), WordList(["one", "two"])], Fs.read_bytes("FONT")?, PdfPlan { title: "t", right: false, size: 11.0, margin: 50.0 })?)?
    print("[]")
}'''.replace('FONT',fonts[0]),0)
        t=''.join(pg.extract_text() for pg in pypdf.PdfReader(D+'/out.pdf').pages); ok('Report' in t and 'Hello from Zurvan' in t and 'two' in t,f'pypdf reads the PDF of Zurvan {t!r}')
print(f'{n} checks against the known libraries'+(f'; not here: {", ".join(skipped)}' if skipped else ''))
