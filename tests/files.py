"""Files to and from a running site: pictures, uploads, paths that try to leave the folder. usage: files.py [zurvan]"""
import os,socket,subprocess,sys,tempfile,time,http.client
Z=sys.argv[1] if len(sys.argv)>1 else 'E:/Zurvan/target/win/debug/zurvan.exe'; H=os.path.dirname(os.path.abspath(__file__)); d=tempfile.mkdtemp(); os.makedirs(d+'/s/img'); pic=bytes(range(256))*40; open(d+'/s/img/a.png','wb').write(pic); open(d+'/secret','w').write('no'); open(d+'/s/.env','w').write('no')
s=socket.socket(); s.bind(('127.0.0.1',0)); port=s.getsockname()[1]; s.close(); p=subprocess.Popen([Z,'run',H+'/files/main.zur'],env=dict(os.environ,PORT=str(port),FOLDER=d+'/s'),stderr=subprocess.DEVNULL); n=0
def call(m,u,b=None,h={}): c=http.client.HTTPConnection('127.0.0.1',port,timeout=20); c.request(m,u,b,h); r=c.getresponse(); return r.status,dict((k.lower(),v) for k,v in r.getheaders()),r.read()
def ok(c,w,got=''):
    global n
    if not c: p.kill(); print('FAILED',w,str(got)[:300]); sys.exit(1)
    n+=1
try:
    for _ in range(100):
        try: call('GET','/'); break
        except OSError: time.sleep(.1)
    a=call('GET','/static/img/a.png'); ok(a[0]==200 and a[2]==pic and a[1]['content-type']=='image/png' and '%bytes' not in a[1],'picture',a[1]); ok(call('GET','/static/img/a.png',h={'if-none-match':a[1]['etag']})[0]==304,'not again')
    for u in ('/static/../secret','/static/%2e%2e/secret','/static/..%2fsecret','/static/.env','/static/','/static','/static/img'): r=call('GET',u); ok(r[0]==404,'stays inside '+u,r)
    f=b'--Q\r\nContent-Disposition: form-data; name="title"\r\n\r\nmy\r\n--Q\r\nContent-Disposition: form-data; name="f"; filename="../x.bin"\r\nContent-Type: a/b\r\n\r\n'+pic+b'\r\n--Q--\r\n'
    r=call('POST','/upload',f,{'content-type':'multipart/form-data; boundary=Q'}); ok(r[0]==200 and r[2]==pic and "my%20x.bin" in r[1]['content-disposition'],'upload',r[:2]); ok(call('POST','/upload',f[:900],{'content-type':'multipart/form-data; boundary=Q'})[0]==400,'half an upload')
    # nobody can claim from outside that a text is packed data
    r=call('POST','/echo',b'aGk=',{'%bytes':'1'}); ok(r[2]==b'aGk=','claim',r)
finally: p.kill()
print(n,'checks with files passed')
