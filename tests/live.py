"""The real Lemura test. usage: live.py [replay] [zurvan]. The key: LEMURA_API_KEY, or tools/secrets/lemura.key (never in the repository)."""
import os,subprocess,sys,tempfile
H=os.path.dirname(os.path.abspath(__file__)); a=sys.argv[1:]; replay=a[:1]==['replay']; a=a[1:] if replay else a; Z=a[0] if a else 'E:/Zurvan/dist/zurvan.exe'
e=dict(os.environ,ZURVAN_DB=tempfile.mkdtemp()+'/t.db'); R=H+'/live/recording.jsonl'
if replay: e['ZURVAN_REPLAY']=R; e.pop('LEMURA_API_KEY',None)
else:
    if 'LEMURA_API_KEY' not in e: e['LEMURA_API_KEY']=open(H+'/../tools/secrets/lemura.key').read().strip()
    if os.path.exists(R): os.unlink(R)
    e['ZURVAN_RECORD']=R
x=subprocess.run([Z,'run',H+'/live'],capture_output=True,text=True,encoding='utf8',env=e); o=x.stdout+x.stderr
k=e.get('LEMURA_API_KEY') or '-'; assert k=='-' or (k not in o and (replay or k not in open(R,encoding='utf8').read())),'the key is in the output'
if not replay: # keep only what the language reads: prices and details of the service do not belong in a public file
    import json
    def cut(l): q,a=json.loads(l); j=json.loads(a); return json.dumps([q,json.dumps({'choices':[{'message':{k:v for k,v in c['message'].items() if k in('role','content','tool_calls')}} for c in j['choices']],'usage':{'total_tokens':j['usage']['total_tokens']}},ensure_ascii=False)],ensure_ascii=False)
    L=[cut(l) for l in open(R,encoding='utf8')]; open(R,'w',encoding='utf8',newline='\n').write('\n'.join(L)+'\n')
print(o); want=['ask: Tehran','persian: تهران','570000','["rules.txt"]']+([] if replay else ['same true','refused:']); bad=[w for w in want if w not in o]
print('live:','ok' if not bad and x.returncode==0 else f'missing {bad}'); sys.exit(bool(bad) or x.returncode)
