"""Tensor and Grad of Zurvan against PyTorch, in 64 bits: every operation, its slopes through broadcasting, batched matrices,
layer norm, embeddings and cross entropy, and then a small network trained with Adam from the same weights, step by step.
Skipped without torch (pip install torch). usage: autodiff.py [zurvan]"""
import json,os,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: import torch,numpy as np
except ImportError: print('skipped: no torch here'); sys.exit(0)
torch.set_default_dtype(torch.float64); rng=np.random.default_rng(7)
def lit(a): return '['+', '.join(f'{float(x):.17f}' for x in np.ravel(a))+']'
def zt(a): a=np.asarray(a); return f'Tensor.of("F64", {list(a.shape)}, {lit(a)})'
inputs={}
def make(name,shape,pos=False):
    a=rng.normal(size=shape); a=np.abs(a)+0.5 if pos else a; inputs[name]=a; return a
# (name, the inputs, the Zurvan lines that make `loss` from leaves of the same names, the same in torch)
CASES=[
 ('broadcast',[('a',(3,4)),('b',(4,)),('c',(3,1)),('d',(1,4),True)],'let loss = g.sum(g.div(g.mul(g.add(a, b), g.sub(a, c)), d))',lambda t:(((t['a']+t['b'])*(t['a']-t['c']))/t['d']).sum()),
 ('matmul',[('a',(2,3,4)),('b',(4,5)),('c',(2,5,3)),('e',(3,2))],'let loss = g.sum(g.matmul(g.matmul(g.matmul(a, b), c), e))',lambda t:(t['a']@t['b']@t['c']@t['e']).sum()),
 ('broadcast matrix',[('a',(3,4)),('b',(2,4,5))],'let loss = g.sum(g.tanh(g.matmul(a, b)))',lambda t:torch.tanh(t['a']@t['b']).sum()),
 ('functions',[('a',(4,5)),('p',(4,5),True)],'let loss = g.add(g.add(g.sum(g.exp(g.times(a, 0.3))), g.sum(g.log(p))), g.add(g.mean(g.relu(a)), g.add(g.sum(g.sigmoid(a)), g.add(g.sum(g.gelu(a)), g.sum(g.power(p, 1.7))))))',
  lambda t:torch.exp(t['a']*0.3).sum()+torch.log(t['p']).sum()+torch.relu(t['a']).mean()+torch.sigmoid(t['a']).sum()+torch.nn.functional.gelu(t['a'],approximate='tanh').sum()+(t['p']**1.7).sum()),
 ('axes',[('a',(2,3,4))],'let s = g.sum_axis(a, 1, true)\n    let loss = g.sum(g.mul(g.reshape(g.transpose(g.sub(a, s)), [6, 4]), g.reshape(g.sum_axis(a, -1, false), [6, 1])))',
  lambda t:((t['a']-t['a'].sum(1,keepdim=True)).transpose(-1,-2).reshape(6,4)*t['a'].sum(-1).reshape(6,1)).sum()),
 ('softmax and norm',[('a',(3,6)),('w',(6,))],'let loss = g.sum(g.mul(g.softmax(g.mul(g.normal_last(a, 0.00001), w)), w))',
  lambda t:(torch.softmax(torch.nn.functional.layer_norm(t['a'],(6,),eps=1e-5)*t['w'],-1)*t['w']).sum()),
 ('embedding and cross entropy',[('table',(7,5)),('w',(5,4))],'let loss = g.cross_entropy(g.matmul(g.rows(table, [3, 1, 3, 6]), w), [2, 0, 3, 1])',
  lambda t:torch.nn.functional.cross_entropy(t['table'][torch.tensor([3,1,3,6])]@t['w'],torch.tensor([2,0,3,1]))),
 ('squared error',[('a',(5,2)),('b',(5,2))],'let loss = g.mse(g.mul(a, a), b)',lambda t:((t['a']*t['a']-t['b'])**2).mean()),
]
prog=['fn main() {','    var out: Map<str, List<f64>> = [:]']
for name,ins,code,_ in CASES:
    prog.append('    if true {'); prog.append('        var g = Grad.new()')
    for i in ins:
        a=make(name+'/'+i[0],i[1],len(i)>2); prog.append(f'        let {i[0]} = g.leaf({zt(a)})')
    prog.append('        '+code.replace('\n','\n        ')); prog.append('        let s = g.back(loss)')
    prog.append(f'        out["{name}/loss"] = [g.value(loss).item()]')
    for i in ins: prog.append(f'        out["{name}/{i[0]}"] = s.of({i[0]}).values')
    prog.append('    }')
# a network of two layers, trained with Adam from the same weights on the same examples, 30 steps
X=rng.normal(size=(16,3)); Y=(X[:,0]*X[:,1]>0).astype(int); W1=rng.normal(size=(3,8))*0.5; B1=np.zeros(8); W2=rng.normal(size=(8,2))*0.5; B2=np.zeros(2)
prog+=[f'    let x = {zt(X)}',f'    var ws = [{zt(W1)}, {zt(B1)}, {zt(W2)}, {zt(B2)}]','    var opt = Adam.of(0.05)','    opt.decay = 0.01','    var losses: List<f64> = []',
 '    for step in 0..30 {','        var g = Grad.new()','        let i = g.leaf(x)','        var p: List<Node> = []','        for w in ws { p.push(g.leaf(w)) }',
 '        let h = g.gelu(g.add(g.matmul(i, p[0]), p[1]))','        let loss = g.cross_entropy(g.add(g.matmul(h, p[2]), p[3]), '+str(list(map(int,Y)))+')',
 '        losses.push(g.value(loss).item())','        let s = g.back(loss)','        var sl: List<Tensor> = []','        for n in p { sl.push(s.of(n)) }','        ws = opt.step(ws, sl)','    }',
 '    out["train/losses"] = losses','    out["train/w1"] = ws[0].values','    out["train/b2"] = ws[3].values','    print(Json.encode(out))','}']
D=tempfile.mkdtemp(); open(D+'/main.zur','w',encoding='utf8').write('\n'.join(prog)+'\n')
r=subprocess.run([Z,'run',D+'/main.zur'],capture_output=True,text=True,encoding='utf8')
if r.returncode: print('FAILED to run',r.stdout[-2000:],r.stderr[-3000:]); sys.exit(1)
got=json.loads(r.stdout.strip().splitlines()[-1]); bad=0; n=0
def same(label,z,t,tol=1e-9):
    global bad,n; n+=1; z=np.asarray(z,dtype=float); t=np.asarray(t,dtype=float).ravel()
    if z.shape!=t.shape or not np.allclose(z,t,rtol=tol,atol=tol): bad+=1; print('FAILED',label,'\n  zurvan',z[:6],'\n  torch ',t[:6])
for name,ins,_,f in CASES:
    t={i[0]:torch.tensor(inputs[name+'/'+i[0]],requires_grad=True) for i in ins}; loss=f(t); loss.backward()
    same(name+' value',got[name+'/loss'],[loss.item()])
    for i in ins: same(f'{name}: slope of {i[0]}',got[name+'/'+i[0]],t[i[0]].grad.numpy())
ws=[torch.tensor(w,requires_grad=True) for w in (W1,B1,W2,B2)]; opt=torch.optim.AdamW(ws,lr=0.05,weight_decay=0.01); losses=[]
for step in range(30):
    opt.zero_grad(); h=torch.nn.functional.gelu(torch.tensor(X)@ws[0]+ws[1],approximate='tanh'); loss=torch.nn.functional.cross_entropy(h@ws[2]+ws[3],torch.tensor(Y)); losses.append(loss.item()); loss.backward(); opt.step()
same('Adam: the loss of every step',got['train/losses'],losses,1e-7); same('Adam: the first weights after 30 steps',got['train/w1'],ws[0].detach().numpy(),1e-7); same('Adam: the last bias',got['train/b2'],ws[3].detach().numpy(),1e-7)
if got['train/losses'][-1]>=got['train/losses'][0]*0.7: bad+=1; print('FAILED the network did not learn',got['train/losses'][0],got['train/losses'][-1])
if bad: print(f'{bad} of {n} checks FAILED'); sys.exit(1)
print(f'{n} checks of Tensor and Grad against PyTorch in 64 bits: broadcasting, batched matrices, functions, axes, softmax, layer norm, embeddings, cross entropy, AdamW (loss {losses[0]:.3f} to {losses[-1]:.3f})')
