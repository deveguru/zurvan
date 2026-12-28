"""Tiny cPanel client. The account is read from tools/secrets/host.json, which never leaves this PC."""
import json,os,ssl,urllib.parse,urllib.request,uuid
A=json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'../secrets/host.json')))
op=urllib.request.build_opener(urllib.request.ProxyHandler({}))
def _go(path,data=None,ct=None):
    r=urllib.request.Request(f"https://{A.get('server',A['domain'])}:2083/{path}",data=data,headers={'Authorization':f"cpanel {A['user']}:{A['token']}",'User-Agent':'zurvan-deploy',**({'Content-Type':ct} if ct else {})})
    return json.load(op.open(r,timeout=60))
def uapi(mod,fn,**k): return _go(f'execute/{mod}/{fn}',urllib.parse.urlencode(k).encode())
def api2(mod,fn,**k): return _go('json-api/cpanel',urllib.parse.urlencode(dict(cpanel_jsonapi_user=A['user'],cpanel_jsonapi_apiversion=2,cpanel_jsonapi_module=mod,cpanel_jsonapi_func=fn,**k)).encode())
def upload(d,name,data):
    b=uuid.uuid4().hex; p=''.join(f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n' for k,v in dict(dir=d,overwrite=1).items()).encode()
    return _go('execute/Fileman/upload_files',p+f'--{b}\r\nContent-Disposition: form-data; name="file-1"; filename="{name}"\r\nContent-Type: application/octet-stream\r\n\r\n'.encode()+data+f'\r\n--{b}--\r\n'.encode(),f'multipart/form-data; boundary={b}')
