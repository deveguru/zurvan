"""safetensors of Zurvan against the safetensors library of Hugging Face, both ways and with every kind of number.
Skipped without the library (pip install safetensors numpy). usage: tensors.py [zurvan]"""
import json,os,subprocess,sys,tempfile,warnings
warnings.filterwarnings("ignore", "overflow encountered")
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: import numpy as np; from safetensors.numpy import save_file, load_file; from safetensors import safe_open
except ImportError: print('no safetensors library: skipped'); sys.exit(0)
D=tempfile.mkdtemp().replace('\\','/'); n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
vals=[0.0,1.0,-2.5,0.1,3.4e38,1e-40,65504.0,65520.0,1e-8,-0.0,123456.789]
save_file({'f32':np.array(vals,dtype=np.float32).reshape(11,1),'f64':np.array(vals,dtype=np.float64),'f16':np.array(vals,dtype=np.float16),'i64':np.array([-2**40,0,7],dtype=np.int64),'i32':np.array([[-5,6],[7,-8]],dtype=np.int32),'i8':np.array([-128,127],dtype=np.int8),'u8':np.array([0,255],dtype=np.uint8),'b':np.array([True,False])},D+'/py.safetensors',metadata={'by':'python','زبان':'fa'})
open(D+'/main.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Fs }} {{
    let t = Safetensors.read(Fs.read_bytes("{D}/py.safetensors")?)?
    print(Json.encode(t.keys().sorted().map(|k| [k, t[k].kind, Json.encode(t[k].shape), Json.encode(t[k].values.map(|v| Float.bits(v)))])))
    print(Json.encode(Safetensors.about(Fs.read_bytes("{D}/py.safetensors")?)?))
    let vals = [0.0, 1.0, -2.5, 0.1, 3.4e38, 1e-40, 65504.0, 65520.0, 1e-8, -0.0, 123456.789]
    Fs.write_bytes("{D}/zur.safetensors", Safetensors.write(["f32": Tensor.of("F32", [11, 1], vals), "f16": Tensor.of("F16", [11], vals), "bf16": Tensor.of("BF16", [11], vals), "f64": Tensor.of("F64", [11], vals), "i64": Tensor.of("I64", [3], [-1099511627776.0, 0.0, 7.0]), "u8": Tensor.of("U8", [2], [0.0, 255.0]), "b": Tensor.of("BOOL", [2], [1.0, 0.0])], ["by": "zurvan"])?)?
}}''')
r=subprocess.run([Z,'run',D+'/main.zur'],capture_output=True,text=True,encoding='utf8',timeout=120); ok(r.returncode==0,'run '+r.stdout[-800:]+r.stderr[-2000:])
lines=r.stdout.strip().split('\n'); got=json.loads(lines[-2]); about=json.loads(lines[-1]); py=load_file(D+'/py.safetensors')
for k,kind,shape,bits in got:
    a=py[k]; ok(list(a.shape)==json.loads(shape),f'shape of {k}')
    want=[np.float64(x).view(np.int64).item() for x in a.astype(np.float64).ravel()]
    ok(json.loads(bits)==want,f'values of {k} ({kind})\n  zurvan  {json.loads(bits)}\n  library {want}')
ok(about=={'by':'python','زبان':'fa'},f'metadata {about}')
# numpy has no bfloat16, so the tensors are taken one by one and that one is left to torch
with safe_open(D+'/zur.safetensors','np') as f: z={k:f.get_tensor(k) for k in f.keys() if k!='bf16'}
ref=np.array(vals)
ok(np.array_equal(z['f32'].view(np.uint32),ref.astype(np.float32).reshape(11,1).view(np.uint32)),'F32 written as numpy rounds it')
ok(np.array_equal(z['f16'].view(np.uint16),ref.astype(np.float16).view(np.uint16)),f'F16 written as numpy rounds it {z["f16"]} {ref.astype(np.float16)}')
ok(np.array_equal(z['f64'].view(np.uint64),ref.view(np.uint64)),'F64'); ok(z['i64'].tolist()==[-2**40,0,7] and z['u8'].tolist()==[0,255] and z['b'].tolist()==[True,False],'whole numbers and flags')
try:
    import torch; from safetensors.torch import load_file as tload; t=tload(D+'/zur.safetensors'); ok(torch.equal(t['bf16'],torch.tensor(vals,dtype=torch.float64).to(torch.bfloat16)),f'BF16 written as torch rounds it {t["bf16"]}')
except ImportError: pass
with safe_open(D+'/zur.safetensors','np') as f: ok(f.metadata()=={'by':'zurvan'},'metadata written')
print(f'{n} checks: the same tensors as safetensors {__import__("safetensors").__version__}, both ways')
