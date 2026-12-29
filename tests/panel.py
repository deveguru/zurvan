"""The control panel on a real server, as a browser would use it, and what a broken-in panel could try. As root, with a site that
runs as a service and the panel installed. usage: panel.py ZURVAN SITE"""
import base64,hashlib,hmac,http.client,json,os,re,secrets,socket,struct,subprocess,sys,tempfile,time
from urllib.parse import urlencode,quote
Z,SITE=sys.argv[1:3]; run=lambda *a: subprocess.run(a,capture_output=True,text=True); n=0
P=int(re.search(r'control-panel\s+\S+\s+http://127\.0\.0\.1:(\d+)',run(Z,'service','list').stdout)[1]); HOME=f'/var/lib/private/zurvan/{SITE}'
def ok(name,good,more=''):
    global n; n+=1
    if not good: sys.exit(f'FAILED {name}: {str(more)[-900:]}')
def ask(m,p,v='',body=None,type_='application/x-www-form-urlencoded',**f):
    c=http.client.HTTPConnection('127.0.0.1',P,timeout=100); c.request(m,p,body if body is not None else urlencode(f) if f else None,{'cookie':'visit='+v,'content-type':type_}); a=c.getresponse(); b=a.read(); return a.status,{k.lower():x for k,x in a.getheaders()},b.decode(errors='replace'),b
tok=lambda t: re.search('name="csrf" value="([^"]+)"',t)[1]; vis=lambda a: re.search('visit=([0-9a-f]{64})',a[1]['set-cookie'])[1]
key=re.findall(r'/first\?key=[\w-]+',run('journalctl','-u','zurvan-app-control-panel','-o','cat','--no-pager').stdout)[-1]
a=ask('GET',key); v=vis(a); pw=secrets.token_urlsafe(16); ask('POST',key,v,csrf=tok(a[2]),email='t@example.com',password=pw); a=ask('POST','/login',v,csrf=tok(ask('GET','/login',v)[2]),email='t@example.com',password=pw); w=vis(a)
S=f'/server/{SITE}'; ok('the second step comes first',all(ask('GET',p,w)[1].get('location')=='/server/code' for p in ('/server',S,S+'/files',S+'/get?at=x',S+'/data',S+'/settings',S+'/domain')))
a=ask('GET','/server/code',w); s=re.search(r'<code dir="ltr">([A-Z2-7]{32})<',a[2])[1]
h=hmac.new(base64.b32decode(s),struct.pack('>Q',int(time.time())//30),hashlib.sha1).digest(); o=h[19]&15; code='%06d'%((struct.unpack('>I',h[o:o+4])[0]&0x7fffffff)%10**6)
ok('the digits open it',ask('POST','/server/code',w,csrf=tok(a[2]),code=code)[1].get('location')=='/server'); a=ask('GET','/server',w); T=tok(a[2]); ok('the server page',a[0]==200 and SITE in a[2],a)
post=lambda p,**f: ask('POST',S+p,w,csrf=T,**f)
# files
def send(at,files):
    b=b''.join(b'--Q\r\ncontent-disposition: form-data; name="%s"\r\n\r\n%s\r\n'%(k.encode(),x.encode()) for k,x in (('csrf',T),('at',at)))+b''.join(b'--Q\r\ncontent-disposition: form-data; name="file"; filename="%s"\r\ncontent-type: x/y\r\n\r\n%s\r\n'%(k.encode(),x) for k,x in files)+b'--Q--\r\n'; return ask('POST',S+'/upload',w,b,'multipart/form-data; boundary=Q')
post('/files',do='folder',at='',to='pic'); blob=os.urandom(300000); r=send('pic',[('عکس.bin',blob),('a.html',b'<script>alert(1)</script>\n')]); ok('an upload','a.html' in r[2] and r[0]==200,r[2])
r=ask('GET',S+'/get?at='+quote('pic/عکس.bin'),w); ok('and back, byte by byte',r[3]==blob and 'attachment' in r[1]['content-disposition'],r[:2]); m=os.stat(HOME); f=os.stat(HOME+'/pic/a.html'); ok('it belongs to the site',(f.st_uid,f.st_mode&0o77)==(m.st_uid,0),f)
r=ask('GET',S+'/file?at=pic/a.html',w); ok('a page is only shown as text','&lt;script&gt;' in r[2] and '<script>alert' not in r[2]); seen=re.search('name="seen" value="(\\d+)"',r[2])[1]
post('/file',at='pic/a.html',seen=seen,text='\r\none\r\ntwo'); ok('editing',open(HOME+'/pic/a.html').read()=='\none\ntwo'); r=post('/file',at='pic/a.html',seen='1',text='late'); ok('who comes late changes nothing','bad' in r[2] and open(HOME+'/pic/a.html').read()=='\none\ntwo')
post('/files',do='move',at='pic/a.html',to='b.txt'); post('/files',do='trash',at='b.txt'); bin=os.listdir(HOME+'/.trash'); ok('into the bin',len(bin)==1 and bin[0].endswith('-b.txt'),bin); post('/files',do='back',at='.trash/'+bin[0]); ok('and out of it',os.path.exists(HOME+'/b.txt')); ok('a new file takes nobody\'s place','bad' in post('/files',do='new',at='',to='b.txt')[2])
# out of the folder: by name and by a link that the site itself made
D=tempfile.mkdtemp(); secret=D+'/secret'; open(secret,'w').write('top secret'); os.chmod(D,0o755); os.chmod(secret,0o600); open(D+'/open','w').write('top secret'); os.chmod(D+'/open',0o644)
for i,t in enumerate((secret,D+'/open','/etc/passwd','/etc',D)): os.symlink(t,f'{HOME}/link{i}')
for p in ('../../../../etc/passwd','/etc/passwd','link0','link1','link2','link3/passwd','link4/open','site.db','./site.db','site.db-wal'):
    r=ask('GET',S+'/get?at='+quote(p),w); ok('no way to '+p,r[0]==404 and 'secret' not in r[2] and 'root:' not in r[2],r)
for i in range(5): send(f'link{i}',[('x',b'evil')]); send('',[(f'link{i}',b'evil')])
ok('and nothing was written outside',open(secret).read()==open(D+'/open').read()=='top secret' and 'evil' not in open('/etc/passwd').read() and not os.path.exists('/etc/x') and sorted(os.listdir(D))==['open','secret'])
# database, settings, domain
r=ask('GET',S+'/data',w); ok('tables',S+'/data?table=users' in r[2],r[2]); ok('rows','email' in ask('GET',S+'/data?table=users',w)[2]); ok('a question','<td>42</td>' in post('/data',sql='SELECT 6 * 7')[2])
for q in ('DELETE FROM users','DROP TABLE users',"ATTACH '/etc/passwd' AS x",'WITH RECURSIVE a(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM a) DELETE FROM users'): ok('not with '+q,'class="bad"' in post('/data',sql=q)[2])
r=post('/settings',do='set',key='MY_KEY',value='a "b" $HOME `x` \\'); pid=run('systemctl','show','-p','MainPID','--value',f'zurvan-app-{SITE}').stdout.strip(); env=open(f'/proc/{pid}/environ','rb').read().split(b'\0'); ok('a setting arrives as it is',b'MY_KEY=a "b" $HOME `x` \\' in env,[r[2][-400:],[e for e in env if b'MY_KEY' in e]])
r=ask('GET',S+'/settings',w)[2]; ok('and is not shown again','MY_KEY' in r and '$HOME' not in r)
for k,x in (('ZURVAN_HOST','0.0.0.0'),('PORT','80'),('LD_PRELOAD','/x'),('A','1\nPORT=80')): post('/settings',do='set',key=k,value=x)
e=open(f'/etc/zurvan/{SITE}.env').read(); ok('the server keeps its own',e.count('\n')==1 and 'PORT' not in e and os.stat(f'/etc/zurvan/{SITE}.env').st_mode&0o77==0); post('/settings',do='unset',key='MY_KEY'); ok('a setting goes',open(f'/etc/zurvan/{SITE}.env').read()=='')
ok('no domain without the terms','letsencrypt' in post('/domain',do='online',names='a.example.com')[2] and not os.path.exists('/etc/zurvan-gate/gate.json')); ok('no strange domain','is no domain' in post('/domain',do='online',names='a;b',agree='yes')[2])
do=lambda **f: ask('POST','/server/do',w,csrf=T,**f); timer=lambda: run('systemctl','is-active','zurvan-backup.timer').stdout.strip()
ok('the panel turned the daily backups on',timer()=='active'); do(do='daily',which='off'); ok('off',timer()!='active'); do(do='daily',which='on'); ok('and on',timer()=='active'); K=f'/var/backups/zurvan/{SITE}'; had=len(os.listdir(K)) if os.path.exists(K) else 0
r=run('systemctl','start','zurvan-backup.service'); ok('the nightly work really makes one',r.returncode==0 and len(os.listdir(K))==min(had+1,14),run('journalctl','-u','zurvan-backup','-n','9','-o','cat').stdout)
# whoever took over the panel still has only the list
def raw(q,body=b''):
    s=socket.socket(socket.AF_UNIX); s.settimeout(70); s.connect('/run/zurvan/helper.sock'); # hanging up is a refusal too
    try: s.sendall((q if isinstance(q,bytes) else json.dumps(q).encode())+b'\n'+body); s.shutdown(1); t=s.makefile('rb').readline()
    except OSError: t=b''
    return json.loads(t) if t else {'ok':False}
for q in ({'do':'read','name':'control-panel','path':'site.db'},{'do':'query','name':'control-panel','sql':'SELECT 1'},{'do':'set','name':'control-panel','which':'A','value':'1'},{'do':'read','name':'../../../etc','path':'passwd'},{'do':'files','name':'ssh','path':'/'},{'do':'write','name':SITE,'path':'x','bytes':99999999999},{'do':'write','name':SITE,'path':'x','bytes':10},{'do':'move','name':SITE,'path':'b.txt','to':'../b.txt'},{'do':'offline','name':'ssh','which':'x'},{'do':'inside','name':SITE},{'do':'set','name':SITE,'which':'A\nPORT','value':'1'},b'\xff\xfe',b'x'*20000): ok(f'refused: {str(q)[:90]}',raw(q,b'abc' if isinstance(q,dict) and 'bytes' in q else b'')['ok'] is False)
# works at their time
r=post('/works',do='plan',kind='daily',time='03:30',path='/'); U='/etc/systemd/system/zurvan-job-'+SITE+'-1'; ok('a work is planned','<td dir="ltr">/</td>' in r[2] and 'OnCalendar=*-*-* 03:30:00' in open(U+'.timer').read(),r[2][-900:]); ok('its timer runs',run('systemctl','is-active',f'zurvan-job-{SITE}-1.timer').stdout.strip()=='active')
def ended(i):
    for _ in range(40):
        if run('systemctl','show','--value','-p','ActiveState',f'zurvan-job-{SITE}-{i}.service').stdout.strip() in ('inactive','failed') and run('systemctl','show','--value','-p','ExecMainExitTimestamp',f'zurvan-job-{SITE}-{i}.service').stdout.strip() not in ('','n/a'): break
        time.sleep(.25)
    return run('systemctl','show','--value','-p','Result',f'zurvan-job-{SITE}-{i}.service').stdout.strip()
time.sleep(2); post('/works',do='now',id='1'); ok('and it reaches the site',ended(1)=='success',run('journalctl','-u',f'zurvan-job-{SITE}-1','-n','5','-o','cat').stdout); ok('the page says so','went well' in ask('GET',S+'/works',w)[2])
post('/works',do='plan',kind='every 15m',path='/nobody-here'); post('/works',do='now',id='2'); ok('a page that is not there is a failure',ended(2)!='success')
for q in ({'which':'daily 03:30\nUser=root','path':'/'},{'which':'daily 03:30','path':'/ --x'},{'which':'daily 03:30','path':'//bad.com'},{'which':'daily 03:30','path':'/$(id)'}): ok('not planned '+str(q),not raw({'do':'plan','name':SITE,**q})['ok'])
ok('no other unit',not raw({'do':'unplan','name':SITE,'which':'../ssh'})['ok'] and not raw({'do':'now','name':SITE,'which':'01'})['ok'] and not raw({'do':'plan','name':'control-panel','which':'daily 03:30','path':'/'})['ok'])
for i in '12': post('/works',do='unplan',id=i)
ok('and they go',not [x for x in os.listdir('/etc/systemd/system') if x.startswith('zurvan-job-')]); post('/settings',do='unset',key='JOB_KEY')
d=open('/var/log/zurvan-helper.log').read(); ok('the diary knows it all','pic/a.html' in d and 'MY_KEY' in d and '$HOME' not in d and 'evil' not in d); ok('and the page shows it','pic/a.html' in ask('GET','/server/diary',w)[2]); ok('the site still runs',http_ok:=run('systemctl','is-active',f'zurvan-app-{SITE}').stdout.strip()=='active')
for i in range(5):
    if os.path.lexists(f'{HOME}/link{i}'): os.remove(f'{HOME}/link{i}')
for x in ('open','secret'): os.remove(f'{D}/{x}')
os.rmdir(D); print(n,'checks of the panel passed')
