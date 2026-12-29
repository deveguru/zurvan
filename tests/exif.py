"""EXIF of Zurvan against photos that Pillow writes (little-endian) and one written by hand (big-endian). usage: exif.py [zurvan]"""
import io,json,os,struct,subprocess,sys,tempfile
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'
try: from PIL import Image
except ImportError: print('no Pillow: skipped'); sys.exit(0)
D=tempfile.mkdtemp().replace('\\','/'); n=0
def ok(x,why):
    global n; n+=1
    if not x: print('FAILED',why); sys.exit(1)
im=Image.new('RGB',(64,48),(200,30,30)); e=Image.Exif(); e[0x010F]='Canon'; e[0x0110]='EOS R6'; e[0x0112]=6; e[0x0132]='2026:12:30 10:00:00'
e.get_ifd(0x8769)[0x9003]='2026:12:29 08:15:30'; g=e.get_ifd(0x8825); g[1]='N'; g[2]=(35.0,41.0,24.36); g[3]='E'; g[4]=(51.0,23.0,20.0)
im.save(D+'/a.jpg',exif=e.tobytes()); Image.new('RGB',(10,20)).save(D+'/plain.jpg')
# big-endian TIFF by hand: Make, Orientation and a GPS block in the southern and western half
def ifd(entries,base_extra):
    out=struct.pack('>H',len(entries)); data=b''; off=base_extra+2+12*len(entries)+4
    for tag,kind,count,val in entries:
        if isinstance(val,bytes) and len(val)>4: out+=struct.pack('>HHII',tag,kind,count,off+len(data)); data+=val
        elif isinstance(val,bytes): out+=struct.pack('>HHI',tag,kind,count)+val.ljust(4,b'\0')
        else: out+=struct.pack('>HHIHH',tag,kind,count,val,0) if kind==3 else struct.pack('>HHII',tag,kind,count,val)
    return out+b'\0\0\0\0'+data
gps_at=8+2+12*3+4+len(b'Nikon\0')
gps=ifd([(1,2,2,b'S\0'),(2,5,3,struct.pack('>6I',33,1,52,1,3009,100)),(3,2,2,b'W\0'),(4,5,3,struct.pack('>6I',151,1,12,1,0,1))],gps_at)
tiff=b'MM\0*'+struct.pack('>I',8)+ifd([(0x010F,2,6,b'Nikon\0'),(0x0112,3,1,3),(0x8825,4,1,gps_at)],8)+gps
buf=io.BytesIO(); Image.new('RGB',(30,40)).save(buf,'JPEG'); j=buf.getvalue(); app=b'Exif\0\0'+tiff
open(D+'/b.jpg','wb').write(j[:2]+b'\xff\xe1'+struct.pack('>H',len(app)+2)+app+j[2:])
open(D+'/m.zur','w',encoding='utf8').write(f'''fn main() fails needs {{ Fs }} {{
    for f in ["a", "b", "plain"] {{ print(Json.encode(Exif.read(Fs.read_bytes("{D}/{{f}}.jpg")?)?)) }}
    print(Exif.read(Bytes.of("not a picture")) catch e {{ print(e.message); Exif {{ make: "", model: "", orientation: 0, taken: "", latitude: None, longitude: None, width: 0, height: 0 }} }})
}}''')
r=subprocess.run([Z,'run',D+'/m.zur'],capture_output=True,text=True,encoding='utf8',timeout=60); ok(r.returncode==0,r.stdout+r.stderr)
l=r.stdout.strip().split('\n'); a,b,p=[json.loads(x) for x in l[:3]]
ok(a['make']=='Canon' and a['model']=='EOS R6' and a['orientation']==6 and a['taken']=='2026:12:29 08:15:30' and (a['width'],a['height'])==(64,48),f'Pillow photo {a}')
ok(abs(a['latitude']-(35+41/60+24.36/3600))<1e-9 and abs(a['longitude']-(51+23/60+20/3600))<1e-9,f'place {a}')
ok(b['make']=='Nikon' and b['orientation']==3 and abs(b['latitude']+(33+52/60+30.09/3600))<1e-9 and abs(b['longitude']+(151+12/60))<1e-9 and (b['width'],b['height'])==(30,40),f'big-endian {b}')
ok(p['make']=='' and p.get('latitude') is None and (p['width'],p['height'])==(10,20),f'without EXIF {p}'); ok('EXIF: this is no JPEG' in r.stdout,'not a picture')
print(f'{n} checks: EXIF as Pillow writes it, also big-endian')
