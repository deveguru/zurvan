"""Open engines for real: `zurvan engine` finds and registers them, and `Blender` turns a Zurvan scene into files and pictures.
The picture is checked by its colours: the red box, the green ball and the floor must be where the camera sees them.
Skipped where Blender is not installed. usage: engines.py [zurvan]"""
import json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; D=tempfile.mkdtemp().replace('\\','/'); env=dict(os.environ,ZURVAN_ENGINES=os.environ.get('ZURVAN_ENGINES',D+'/engines')); n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
r=lambda *a:subprocess.run([Z,*a],capture_output=True,text=True,encoding='utf8',env=env,timeout=300)
l=r('engine','list'); ok(l.returncode==0 and 'blender' in l.stdout and 'three' in l.stdout,'list '+l.stdout+l.stderr)
w=r('engine','where','blender')
if w.returncode:
    known=[p for p in [os.environ.get('ZURVAN_BLENDER',''),'C:/ProgramData/BldBox/blender-test/blender.exe','C:/Program Files/Blender Foundation/Blender 4.5/blender.exe','/usr/bin/blender'] if p and os.path.isfile(p)]
    if not known: print(f'{n} checks; no Blender here: the rest is skipped'); sys.exit(0)
    a=r('engine','add','blender','--from',known[0]); ok(a.returncode==0 and 'is in use' in a.stdout,'add --from '+a.stdout+a.stderr); w=r('engine','where','blender')
ok(w.returncode==0 and w.stdout.strip(),'where '+w.stderr)
bad=r('engine','add','nothing'); ok(bad.returncode and 'there is no engine' in bad.stderr,'unknown engine '+bad.stderr)
open(D+'/main.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Process, Env, Fs }} {{
    let up = Vec3.of(0.0, 1.0, 0.0)
    let s = Scene3 {{ eye: Eye {{ at: Vec3.of(0.0, 2.0, 5.0), to: Vec3.of(0.0, 0.5, 0.0), wide: 40.0 }}, lights: [Light3 {{ kind: "sun", at: Vec3.of(2.0, 6.0, 4.0), color: "#fff", power: 2.5 }}, Light3 {{ kind: "sky", at: up, color: "#fff", power: 0.4 }}], back: "#000",
        things: [Thing3.of("floor", "plane", Vec3.of(0.0, 0.0, 0.0), Vec3.of(8.0, 1.0, 8.0), "#808080"), Thing3.of("box", "box", Vec3.of(-1.0, 0.5, 0.0), Vec3.of(1.0, 1.0, 1.0), "#e00000"), Thing3.of("ball", "ball", Vec3.of(1.0, 0.5, 0.0), Vec3.of(0.5, 0.5, 0.5), "#00c000")] }}
    Blender.scene(s, "{D}/s.glb", RenderPlan.of(1, 1))?
    Blender.convert("{D}/s.glb", "{D}/s.obj")?
    Blender.convert("{D}/s.obj", "{D}/s.fbx")?
    Blender.scene(s, "{D}/s.png", RenderPlan {{ samples: 12, ..RenderPlan.of(160, 120) }})?
    Blender.render("{D}/s.fbx", "{D}/m.png", RenderPlan {{ samples: 4, ..RenderPlan.of(80, 60) }})?
    print(Json.encode([Blender.version()?, Json.encode(Blender.info("{D}/s.glb")?), Json.encode(Blender.info("{D}/s.fbx")?), Blender.run("zurvan_result = zurvan_input * 2", 21)?]))
    Blender.convert("{D}/s.glb", "{D}/s.xyz") catch e {{ print(e.message) }}
}}''')
x=r('run',D+'/main.zur'); ok(x.returncode==0,'run\n'+x.stdout[-1500:]+x.stderr[-2500:])
v,glb,fbx,twice=json.loads(x.stdout.strip().split('\n')[-2]); glb=json.loads(glb); fbx=json.loads(fbx)
ok(v[0].isdigit(),'version '+v); ok(twice=='42','python in Blender '+twice)
names=lambda i:sorted(t['name'] for t in i['things'] if t['kind']=='MESH'); ok(names(glb)==['ball','box','floor'],f'things in glTF {glb}'); ok(len(names(fbx))==3,f'things after OBJ and FBX {fbx}')
box=[t for t in glb['things'] if t['name']=='box'][0]; ok(all(abs(a-1)<1e-4 for a in box['size']),f'size of the box {box}')
ok('cannot write .xyz' in x.stdout,'unknown format '+x.stdout[-300:])
from PIL import Image
im=Image.open(D+'/s.png').convert('RGB'); ok(im.size==(160,120),'size of the picture')
def mean(x0,y0,x1,y1):
    p=[im.getpixel((x,y)) for x in range(x0,x1) for y in range(y0,y1)]; return [sum(c[i] for c in p)/len(p) for i in range(3)]
# the box is left of the middle, the ball right, the floor below: as the camera looks from the front
b=mean(44,52,60,68); g=mean(100,58,116,70); f=mean(70,104,90,116)
ok(b[0]>2*b[1] and b[0]>2*b[2],f'red box where it stands {b}'); ok(g[1]>2*g[0] and g[1]>1.5*g[2],f'green ball where it stands {g}'); ok(abs(f[0]-f[1])<12 and abs(f[1]-f[2])<12 and f[0]>20,f'grey floor {f}')
ok(Image.open(D+'/m.png').size==(80,60),'a model gets a camera and a light')
done=['Blender '+v]
have=lambda e: r('engine','where',e).returncode==0
others=f'''fn main() fails needs {{ Process, Env, Fs }} {{
    let out: Map<str, str> = [:]
    var o = out
    if Env.get("T_PANDOC") != None {{
        o["md"] = Pandoc.text("# سلام\n\nA *small* text.", "markdown", "html")?
        Fs.write("{D}/a.md", "# Title\n\nSome **bold** words.")?
        Pandoc.convert("{D}/a.md", "{D}/a.docx")?
        o["docx"] = (Fs.read_bytes("{D}/a.docx")?).slice(0, 2).text() ?? ""
    }}
    if Env.get("T_FFMPEG") != None {{
        Fs.write_bytes("{D}/t.wav", Wav.tone(440.0, 1.5, 16000))?
        Media.convert("{D}/t.wav", ["-b:a", "64k"], "{D}/t.mp3")?
        o["mp3"] = "{{Media.info("{D}/t.mp3")?.seconds}}"
    }}
    if Env.get("T_GODOT") != None {{ o["godot"] = Godot.script("{D}/game", "res://main.gd")?.lines().find(|l| l.starts_with("sum=")) ?? "" }}
    if Env.get("T_LLAMA") != None {{ o["llama"] = Llama.write("{D}/none.gguf", "hi", LlamaPlan.of(4)) catch e {{ "error: {{e}}" }} }}
    if Env.get("T_WHISPER") != None {{ o["whisper"] = Whisper.hear("{D}/none.bin", "{D}/none.wav", "fa") catch e {{ "error: {{e}}" }} }}
    print(Json.encode(o))
}}'''
os.makedirs(D+'/game',exist_ok=True); open(D+'/game/project.godot','w').write('config_version=5\n[application]\nconfig/name="t"\n'); open(D+'/game/main.gd','w').write('extends SceneTree\nfunc _init():\n\tprint("sum=", 20 + 22)\n\tquit()\n')
open(D+'/o.zur','w',encoding='utf8').write(others)
for e in ['pandoc','ffmpeg','godot','llama','whisper']:
    if have(e): env['T_'+e.upper()]='1'
x=r('run',D+'/o.zur'); ok(x.returncode==0,'other engines\n'+x.stdout[-1500:]+x.stderr[-2000:]); o=json.loads(x.stdout.strip().split('\n')[-1])
if 'md' in o: ok('<h1' in o['md'] and 'سلام' in o['md'] and '<em>small</em>' in o['md'],'pandoc text '+o['md']); ok(o['docx']=='PK','pandoc writes a Word file'); done.append('pandoc')
if 'mp3' in o: ok(abs(float(o['mp3'])-1.5)<0.1,'ffmpeg through Media '+o['mp3']); done.append('ffmpeg')
if 'godot' in o: ok(o['godot']=='sum=42','godot runs a script '+o['godot']); done.append('Godot')
if 'llama' in o: ok(o['llama'].startswith('error: llama') and 'none.gguf' in o['llama'],'llama.cpp says what is missing '+o['llama']); done.append('llama.cpp')
if 'whisper' in o: ok(o['whisper'].startswith('error: whisper'),'whisper.cpp says what is missing '+o['whisper']); done.append('whisper.cpp')
if have('three'):
    open(D+'/w.zur','w',encoding='utf8').write('fn step(s: i64, i: Input) -> i64 { s + 1 }\nfn scene(s: i64) -> Scene3 { Scene3 { eye: Eye { at: Vec3.of(0.0, 1.0, 4.0), to: Vec3.of(0.0, 0.0, 0.0), wide: 50.0 }, lights: [], things: [Thing3.of("b", "box", Vec3.of(0.0, 0.0, 0.0), Vec3.of(1.0, 1.0, 1.0), "#f00")], back: "#000" } }\nfn main() { Three.run(0, [:], step, scene) }\n')
    b=r('build',D+'/w.zur','--target','web','-o',D+'/web'); ok(b.returncode==0,'web build '+b.stderr); page=open(D+'/web/index.html',encoding='utf8').read()
    m=[f for f in ('three.module.min.js','three.module.js') if os.path.isfile(D+'/web/'+f)]; ok(m and f'./{m[0]}' in page and any(os.path.isfile(D+'/web/'+c) for c in ('three.core.min.js','three.core.js')),'three.js comes with the page'); done.append('three.js')
print(f'{n} checks: {", ".join(done)}')
