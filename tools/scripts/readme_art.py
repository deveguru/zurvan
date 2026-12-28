"""Draws the pictures of the front page: docs/assets/{hero,terminal,speed,wall,h-*}.svg. Letters become shapes, so they look the
same everywhere. usage: readme_art.py (needs fonttools, numpy, opencv)"""
import math,os,random
import cv2,numpy as np
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
R=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..'); A=os.path.join(R,'docs','assets'); F=os.path.join(R,'site','static','fonts'); S=os.path.join(R,'site','static')
fonts={}
def font(n):
    if n not in fonts: fonts[n]=TTFont(os.path.join(F,n+'.woff2'))
    return fonts[n]
def word(t,f,size,x=0,y=0,gap=0):
    """The outline of a line of text, and its width."""
    f=font(f); g=f.getGlyphSet(); m=f.getBestCmap(); k=size/f['head'].unitsPerEm; o=[]; at=x
    for c in t:
        n=m.get(ord(c),'.notdef'); p=SVGPathPen(g,ntos=lambda v:f'{v:.1f}'.rstrip('0').rstrip('.') if size<100 else f'{v:.0f}'); g[n].draw(TransformPen(p,(k,0,0,-k,at,y))); o.append(p.getCommands()); at+=g[n].width*k+gap
    return ''.join(o),at-x-gap
GOLD='<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f6d27a"/><stop offset=".38" stop-color="#cf9430"/><stop offset=".62" stop-color="#9c661d"/><stop offset=".84" stop-color="#dca746"/><stop offset="1" stop-color="#ab731f"/></linearGradient>'
def sheen(w,dur,i='s'): return f'<linearGradient id="{i}" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="{w*.3:.0f}" y2="{w*.08:.0f}"><stop offset="0" stop-color="#fff6d2" stop-opacity="0"/><stop offset=".5" stop-color="#fff6d2" stop-opacity=".95"/><stop offset="1" stop-color="#fff6d2" stop-opacity="0"/><animateTransform attributeName="gradientTransform" type="translate" values="{-w*.4:.0f} 0;{w*1.1:.0f} 0;{w*1.1:.0f} 0" keyTimes="0;.62;1" dur="{dur}s" repeatCount="indefinite"/></linearGradient>'
def save(n,s): open(os.path.join(A,n),'w',encoding='utf8',newline='\n').write(s); print(n,f'{len(s)/1e3:.0f} KB')
def wall(w,y,step=60):
    d=''.join(f'M{x} {y+14}h8v-4h5v-4h5v-4h5v-2h14v2h5v4h5v4h5v4h8' for x in range(0,w,step)); n=''.join(f'M{x+30} {y+5}l3 0-3 7-3-7z' for x in range(0,w,step)); return f'<path d="{d}" fill="none" stroke="#c58a2a"/><path d="{n}" fill="#c58a2a"/>'
def face(name,cx,cy,r,turns):
    """One line from the middle outward. Its width is the light of the picture; pieces of the same width are one path."""
    im=cv2.imread(os.path.join(S,name+'.webp'),0).astype(np.float32)/255; z=im.shape[0]; n=turns*turns*3; q=np.sqrt(np.linspace(0,1,n)); a=q*turns*2*math.pi; x=cx+q*r*np.cos(a); y=cy+q*r*np.sin(a); im=cv2.GaussianBlur(im,(0,0),1.1); t=im[np.clip((z/2+q*z*.49*np.sin(a)).astype(int),0,z-1),np.clip((z/2+q*z*.49*np.cos(a)).astype(int),0,z-1)]
    lv=np.clip((t*7.99).astype(int),0,7); o=[[] for _ in range(8)]; i=0
    while i<n-1:
        j=i
        while j<n-1 and lv[j]==lv[i]: j+=1
        o[lv[i]].append('M'+' '.join(f'{x[k]:.1f} {y[k]:.1f}' for k in range(i,j+1))); i=j
    pitch=r/turns; return ''.join(f'<path d="{"".join(p)}" stroke-width="{pitch*(.14+.86*(k/7)):.2f}"/>' for k,p in enumerate(o) if p)
def hero():
    W,H=1280,500; random.seed(7); name,nw=word('Zurvan','IMFellDoublePica400',176,70,214); av,aw=word('𐬥𐬀𐬎𐬎𐬭𐬰','Avestan',34,0,0,4); one,_=word('One language runs through everything you build.','IMFellDoublePica400i',35,76,282)
    small,_=word('Agents  ·  Web  ·  Data  ·  Learning  ·  Games  ·  one file, its own compiler','AlegreyaSans500',23,77,330); sign,_=word('Guru DragonBlood','IMFellDoublePica400i',24,77,436)
    dust=''.join(f'<circle cx="{(x:=random.randrange(W))}" cy="{(y:=random.randrange(20,H-20))}" r="{random.choice([1,1.4,2,2.6])}" fill="{random.choice(["#ffd27a","#ffd27a","#a878ff"])}"><animate attributeName="opacity" values=".1;.85;.1" dur="{random.uniform(4,9):.1f}s" begin="-{random.uniform(0,9):.1f}s" repeatCount="indefinite"/><animateTransform attributeName="transform" type="translate" values="0 0;{random.randrange(-26,26)} {random.randrange(-34,-8)};0 0" dur="{random.uniform(14,28):.0f}s" repeatCount="indefinite"/></circle>' for _ in range(46))
    def wave(k,ph): return 'M'+' '.join(f'{x} {H-52+k*6+math.sin(x*.006*(1+k*.2)+ph+k)*(8+3*k)*math.sin(math.pi*x/W)**1.2+math.sin(x*.043+ph*2)*2.4:.1f}' for x in range(0,W+1,20))
    waves=''.join(f'<path fill="none" stroke="{"#f2bd4b" if k%3==0 else "#9668f0"}" stroke-opacity=".45" d="{wave(k,0)}"><animate attributeName="d" values="{";".join(wave(k,p*math.pi/2) for p in range(5))}" dur="{11+k*2}s" repeatCount="indefinite"/></path>' for k in range(4))
    cx,cy,r=1010,236,205; pic=face('guru',cx,cy,r,72)
    save('hero.svg',f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" role="img" aria-label="Zurvan. One language runs through everything you build."><defs><path id="n" d="{name}"/>{GOLD}{sheen(W*.6,9)}<radialGradient id="b" cx=".78" cy=".4" r=".9"><stop offset="0" stop-color="#2a1150"/><stop offset=".55" stop-color="#170730"/><stop offset="1" stop-color="#0b0318"/></radialGradient><filter id="l" x="-10%" y="-30%" width="120%" height="170%"><feGaussianBlur stdDeviation="9"/></filter><clipPath id="c"><rect width="{W}" height="{H}" rx="14"/></clipPath><clipPath id="d"><circle cx="{cx}" cy="{cy}" r="{r+4}"><animate attributeName="r" values="0;{r+4}" dur="5s" calcMode="spline" keySplines=".2 .1 .3 1" keyTimes="0;1"/></circle></clipPath></defs><g clip-path="url(#c)"><rect width="{W}" height="{H}" fill="url(#b)"/>{dust}{waves}<g clip-path="url(#d)" fill="none" stroke="#f6e0b5" stroke-linecap="round">{pic}</g><use href="#n" fill="#ff9d1c" filter="url(#l)"><animate attributeName="opacity" values=".35;.8;.5;.35" dur="6s" repeatCount="indefinite"/></use><use href="#n" fill="url(#g)"/><use href="#n" fill="url(#s)"/><g transform="translate({70+nw+26:.0f} 208)"><path d="{av}" fill="#a884f0"/></g><path d="{one}" fill="#f6ecd6"/><path d="{small}" fill="#c5b3e0"/><path d="{sign}" fill="#f2bd4b"/>{wall(W,H-15)}</g></svg>')
def heading(n,t,f='IMFellDoublePica400',size=44):
    p,w=word(t,f,size); num='𐏓'*(n//10)+'𐏒'*(n%10//2)+'𐏑'*(n%2); q,qw=word(num,'OldPersian',26,0,0,3); W=int(w+qw+44); H=int(size*1.35); base=H*.74; x,qx=qw+26,4
    save(f'h-{n}.svg',f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}"><defs>{GOLD}{sheen(W,8)}<path id="n" d="{p}"/></defs><g transform="translate({qx:.0f} {base-2:.0f})"><path d="{q}" fill="#8f62e0"/></g><g transform="translate({x:.0f} {base:.0f})"><use href="#n" fill="url(#g)"/><use href="#n" fill="url(#s)"/></g></svg>')
def terminal():
    L=[('$ zurvan check shop','p'),('error[missing_case]: no case for `Sent`','e'),(' --> shop/main.zur:5:5','m'),('5 |     match s { Waiting => "waiting", Paid => "paid" }','t'),('  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^','e'),('  = help: add it, or cover the rest with `_ => ...`','h'),('','m'),('$ zurvan test shop','p'),('FAILED  no empty last page','e'),('    assert failed: 25 < 25','t'),('    smallest input that fails: (25)','h'),('','m'),('$ zurvan build shop -o shop-server --target linux','p'),('shop-server (12.2 MB, linux)','g')]
    C=dict(p='#f2bd4b',e='#ffb4a3',m='#a78fd0',t='#f6ecd6',h='#c5b3e0',g='#a8e0c8'); e=lambda s:s.replace('&','&amp;').replace('<','&lt;'); W,H=1000,372; T=26; at=.1; o=''
    for i,(t,c) in enumerate(L):
        if c=='p': at+=.9
        a=at/T; at+=.16
        if t: o+=f'<text x="34" y="{66+i*21}" fill="{C[c]}" xml:space="preserve" opacity="1">{e(t)}<animate attributeName="opacity" values="0;0;1;1;0" keyTimes="0;{a:.4f};{a+.008:.4f};.985;1" dur="{T}s" repeatCount="indefinite"/></text>'
    st='M0 15h5v-5h5v-5h5v-5H%dv5h5v5h5v5h5V%dh-5v5h-5v5h-5v5H15v-5h-5v-5H5v-5H0z'%(W-15,H-15); save('terminal.svg',f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" role="img" aria-label="zurvan check finds a forgotten case; zurvan test finds the smallest input that fails; zurvan build makes one file for Linux" font-family="ui-monospace, SFMono-Regular, Menlo, Consolas, monospace" font-size="15"><path d="{st}" fill="#0b0318" stroke="#94601a" stroke-width="1.5"/><path d="M30 26l9 5-9 5 3-5z" fill="#f2bd4b"/><path d="M46 26l9 5-9 5 3-5z" fill="#a884f0"/><path d="M62 26l9 5-9 5 3-5z" fill="#5b3a8c"/>{o}</svg>')
def speed():
    D=[('fib',66,127,226),('sieve',19,70,128),('words',56,89,38),('trees',93,306,84),('hash',54,46,50),('nbody',19,12,27),('matmul',20,14,100),('queens',18,11,20)]; W,H=1000,404; o=''; col=('#e0a93a','#7a56b8','#4b7f78'); st='M0 15h5v-5h5v-5h5v-5H%dv5h5v5h5v5h5V%dh-5v5h-5v5h-5v5H15v-5h-5v-5H5v-5H0z'%(W-15,H-15)
    for i,(n,*v) in enumerate(D):
        y=62+i*41; o+=f'<text x="30" y="{y+19}" fill="#f6ecd6" font-family="ui-monospace, Consolas, monospace">{n}</text>'
        for k,x in enumerate(v): w=x/306*760; o+=f'<rect x="112" y="{y+k*10}" width="{w:.0f}" height="8" fill="{col[k]}"><animate attributeName="width" from="0" to="{w:.0f}" dur="1.4s" begin="{i*.08:.2f}s" calcMode="spline" keySplines=".2 .8 .2 1" keyTimes="0;1"/></rect><text x="{120+w:.0f}" y="{y+k*10+8}" font-size="10.5" fill="#c5b3e0">{x}</text>'
    k=''.join(f'<rect x="{112+i*110}" y="28" width="11" height="11" fill="{col[i]}"/><text x="{129+i*110}" y="38" fill="#f6ecd6">{t}</text>' for i,t in enumerate(('Zurvan','Rust -O','Node.js')))
    save('speed.svg',f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" role="img" aria-label="Eight small tests in milliseconds, shorter is better" font-family="system-ui, sans-serif" font-size="14"><path d="{st}" fill="#12052a" stroke="#94601a" stroke-width="1.5"/>{k}<text x="{W-30}" y="38" text-anchor="end" fill="#a78fd0">milliseconds, shorter is better</text>{o}</svg>')
if __name__=='__main__':
    hero(); terminal(); speed(); save('wall.svg',f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 16" width="1200" height="16">{wall(1200,0)}</svg>')
    for i,t in enumerate(('Try it in your browser','A whole service','It asks before your users do','How fast','What is inside','Begin','Where it stands')): heading(i+1,t)
