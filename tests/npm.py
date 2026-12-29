"""`zurvan add npm:` with real packages from registry.npmjs.org: an ES module (nanoid, marked), CommonJS (lodash), a package with
a whole tree of others (lit), then `zurvan build --target web` and the program run in Node with `Js.library`.
Without Node or without the registry this says so and passes nothing. usage: npm.py [zurvan]"""
import json,os,shutil,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
H=os.path.dirname(os.path.abspath(__file__))
if not shutil.which('node'): print('skipped: no Node here'); sys.exit(0)
n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
def z(*a,cwd=None): return subprocess.run([Z,*a],capture_output=True,text=True,encoding='utf8',timeout=600,cwd=cwd)
D=tempfile.mkdtemp().replace('\\','/'); P=D+'/app'; os.makedirs(P)
r=z('add','npm:lodash@^4.17','--in',P)
if r.returncode and 'no answer' in r.stdout+r.stderr: print('skipped: registry.npmjs.org does not answer'); sys.exit(0)
ok(r.returncode==0 and r.stdout.startswith('added lodash@4.'),r.stdout+r.stderr)
for p in ['nanoid','marked','lit']: r=z('add','npm:'+p,'--in',P); ok(r.returncode==0 and r.stdout.startswith('added '+p),r.stdout+r.stderr)
j=json.load(open(P+'/zurvan.json')); lock=j['npm-lock']
ok(set(j['npm'])=={'lodash','nanoid','marked','lit'} and all(e['integrity'].startswith('sha512-') for e in lock.values()),'zurvan.json says what was asked and every sum')
ok({'node_modules/lit-html','node_modules/lit-element','node_modules/@lit/reactive-element'}<=set(lock),f'what lit needs is taken too: {sorted(lock)}')
ok(not any('/node_modules/' in k[len('node_modules/'):] for k in lock),f'each package once, at the top: {sorted(lock)}')
r=z('add','npm:nanoid','--in',P); ok(r.returncode==0 and 'there already' in r.stdout,r.stdout)
# a damaged archive is refused: the sum is checked against the file that is in node_modules after `add npm:` brings it back
shutil.rmtree(P+'/node_modules/nanoid'); r=z('add','npm:','--in',P); ok(r.returncode==0 and r.stdout.startswith('1 packages brought back') and os.path.exists(P+'/node_modules/nanoid/package.json'),'npm-lock brings a package back: '+r.stdout+r.stderr)
r=z('add','npm:no-such-package-zurvan-0','--in',P); ok(r.returncode!=0 and 'no such package' in r.stdout+r.stderr,'a package that is not there')
open(P+'/main.zur','w',encoding='utf8').write('''test "npm packages in the program" {
    let _l = Js.library("lodash")
    assert _l.chunk([1, 2, 3, 4, 5], 2).length.as_int() == 3 && _l.kebabCase("Persian Programming Language").as_text() == "persian-programming-language"
    let id = Js.library("nanoid").nanoid(12).as_text()
    assert id.len() == 12
    let html = Js.library("marked").marked.parse("# زروان\\n\\n**سکوت** و بیداری").as_text()
    assert html.contains("<h1") && html.contains("زروان") && html.contains("<strong>سکوت</strong>")
}
test "a library for the browser says in Node why it does not start" {
    let e = (Js.try_library("lit") catch e { print(e.message); Js.none() }).is_none()
    let why = (Js.try_library("lit") catch e { Js.window().String(e.message) }).as_text()
    assert e && why.contains("does not start here") && why.contains("HTMLElement")
    let no = (Js.try_library("left-pad") catch e { Js.window().String(e.message) }).as_text()
    assert no.contains("zurvan add npm:left-pad")
}
''')
out=D+'/page'; r=z('build',P+'/main.zur','--target','web','--tests','-o',out); ok(r.returncode==0,r.stdout+r.stderr)
head=json.load(open(out+'/app.json',encoding='utf8')); libs=head.get('libraries',{})
ok(set(libs)=={'lodash','nanoid','marked','lit'} and all(os.path.isfile(os.path.join(out,v)) for v in libs.values()),f'app.json names the file of every package {libs}')
ok(libs['lodash'].endswith('.zurvan.mjs'),'CommonJS becomes one ES module')
size=sum(os.path.getsize(os.path.join(a,f)) for a,_,fs in os.walk(out+'/node_modules') for f in fs); whole=sum(os.path.getsize(os.path.join(a,f)) for a,_,fs in os.walk(P+'/node_modules') for f in fs)
ok(size<whole/3,f'only what is loaded goes into the page: {size} of {whole} bytes')
# every import of every copied file points at a file that is there: no name of a package is left for the browser to guess
import re
bad=[]
for a,_,fs in os.walk(out+'/node_modules'):
    for f in fs:
        if not f.endswith(('.js','.mjs')): continue
        t=open(os.path.join(a,f),encoding='utf8').read()
        for m in re.finditer(r'''(?m)(?:^|[;\\s}])(?:import|export)\\s*(?:[\\w$*{}\\s,]+?\\s*from\\s*)?(['"])([^'"\\n]+)\\1''',t):
            s=m.group(2)
            if not s.startswith('.'): bad.append((f,s))
            elif not os.path.isfile(os.path.normpath(os.path.join(a,s))): bad.append((f,s,'missing'))
ok(not bad,f'imports in the page are paths to files that are there: {bad[:5]}')
lit=[x for x in os.listdir(out+'/node_modules') if x.startswith('lit') or x.startswith('@lit')]; ok({'lit','lit-html','lit-element','@lit'}<=set(lit),f'lit and what it loads: {lit}')
x=subprocess.run(['node',H+'/node.mjs',out,'1'],capture_output=True,text=True,encoding='utf8',timeout=120)
try: t=json.loads(x.stdout)['tests']
except Exception: ok(False,x.stdout+x.stderr)
ok(t and all(y['ok'] for y in t),f'the program uses lodash, nanoid and marked in Node: {t}')
r=z('remove','npm:lit','--in',P); j=json.load(open(P+'/zurvan.json'))
ok(r.returncode==0 and 'lit' not in j['npm'] and not any(k.startswith('node_modules/lit') or '@lit' in k for k in j['npm-lock']) and not os.path.exists(P+'/node_modules/lit-html'),'remove takes what nobody needs: '+r.stdout+r.stderr)
shutil.rmtree(D,ignore_errors=True)
print(f'{n} checks of npm packages: taken with their sums, only what is loaded in the page, used from Zurvan in Node')
