"""The time zones of the IANA database (from Python's tzdata package) in the short form that Zurvan carries inside the program:
crates/zurvan/data/tz.txt.gz, one line per zone:  NAME <tab> offsets in seconds <tab> moments of change <tab> the rule after the last change
Moments are the seconds since 1970 as differences to the moment before, each with the number of its offset: 'delta:index'.
usage: python timezones.py   (needs: pip install tzdata)"""
import gzip,os,struct,zoneinfo,tzdata
R=os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
src=os.path.join(os.path.dirname(tzdata.__file__),'zoneinfo')
def read(b):
    assert b[:4]==b'TZif'
    def counts(o): return struct.unpack('>6l',b[o+20:o+44])
    isut,isstd,leap,times,types,chars=counts(0)
    o=44+times*5+types*6+chars+leap*8+isstd+isut                    # the block of version 1, with 32 bits, is passed over
    assert b[o:o+4]==b'TZif'; isut,isstd,leap,times,types,chars=counts(o); o+=44
    t=struct.unpack(f'>{times}q',b[o:o+8*times]); o+=8*times
    idx=list(b[o:o+times]); o+=times
    off=[struct.unpack('>lBB',b[o+6*i:o+6*i+6])[0] for i in range(types)]; o+=6*types+chars+leap*12+isstd+isut
    footer=b[o:].strip(b'\n').decode()
    return off,t,idx,footer
lines=[]
for name in sorted(zoneinfo.available_timezones()):
    off,t,idx,footer=read(open(os.path.join(src,name),'rb').read())
    prev=0; ch=[]
    for a,i in zip(t,idx): ch.append(f'{a-prev}:{i}'); prev=a
    lines.append('\t'.join([name,','.join(map(str,off)),' '.join(ch),footer]))
os.makedirs(os.path.join(R,'crates/zurvan/data'),exist_ok=True)
data=('#'+tzdata.IANA_VERSION+'\n'+'\n'.join(lines)+'\n').encode()
open(os.path.join(R,'crates/zurvan/data/tz.txt.gz'),'wb').write(gzip.compress(data,9,mtime=0))
print(len(lines),'zones of tzdata',tzdata.IANA_VERSION,len(data),'bytes,',len(gzip.compress(data,9)),'packed')
