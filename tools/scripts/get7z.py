import hashlib,json,subprocess,urllib.request,os
D='E:/Zurvan/tools/downloads/'; g=lambda u:urllib.request.urlopen(urllib.request.Request(u,headers={'User-Agent':'toolchain-setup'}),timeout=60).read()
r=json.loads(g('https://api.github.com/repos/ip7z/7zip/releases/latest'))
for a in r['assets']:
    n=a['name']
    if n=='7zr.exe' or n.endswith('-x64.exe'):
        d=g(a['browser_download_url']); h=hashlib.sha256(d).hexdigest(); assert a['digest']=='sha256:'+h,n
        open(D+n,'wb').write(d); print(n,len(d),'sha256 OK'); 
        if n!='7zr.exe': big=n
subprocess.run([D+'7zr.exe','x','-y','-oE:/Zurvan/tools/7zip',D+big],check=True,stdout=subprocess.DEVNULL); print(os.path.exists('E:/Zurvan/tools/7zip/7z.exe'))
