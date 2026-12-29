"""Writes site/data.zur: the samples, the guide and the list of libraries, taken from where they are kept, so the site never
says something else than the repository. usage: site_data.py"""
import re
import glob,os,re
R=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..')
rd=lambda p:open(os.path.join(R,p),encoding='utf8').read()
q=lambda s:'"'+s.replace('\\','\\\\').replace('"','\\"').replace('{','\\{').replace('\n','\\n')+'"'
EN={'openai':'Models in the OpenAI format','anthropic':'The Anthropic format','Lemura SDK':'Models, vectors and pictures by Lemura','langchain':'Agents and tools','langgraph':'Workflows that go on after a crash','llama-index':'Answers from documents','faiss / chroma':'Search by meaning','rank-bm25':'Search by words','tiktoken':'Counting tokens','sentence-transformers':'Vectors with a local model','transformers':'Running a local model','whisper':'Speech to text','gTTS / edge-tts':'Text to speech','mcp':'Connecting tools by MCP','pydantic':'Checking data','instructor':'Structured output of a model',
'express / fastapi':'Server and routes','requests / axios':'Web requests','beautifulsoup':'Reading pages','scrapy':'Crawling sites','playwright':'Driving a browser','duckduckgo-search':'Web search','jinja2':'Templates','markdown':'Markdown to a page','pyjwt':'Signed tokens','passlib / bcrypt':'Passwords','express-session':'Sessions','cors / helmet':'Safe headers','express-rate-limit':'Rate limits','multer':'Uploads','socket.io / ws':'Live connections','feedparser':'RSS feeds','sitemap':'Sitemap','internetarchive / waybackpy':'The Internet Archive and old copies of pages','validator.js':'Checking mail and addresses','nodemailer':'Writing mail','payment gateways':'Payments with any gateway','requests-based SDKs':'Any service from a description: SMS, shops, models, messengers','PyGithub':'Searching and reading projects on GitHub','web3.py / ethers':'Ethereum and its relatives: keys, addresses, transactions, contracts','WebXR / A-Frame':'Virtual and augmented reality, hands and controllers','bitcoinlib / solana':'Addresses and keys of Bitcoin and Solana, recovery words','react':'User interface in the browser',
'sqlite3':'Database in a file','mysql':'MySQL and MariaDB','psycopg':'PostgreSQL','redis':'Redis','sqlalchemy':'Typed queries','alembic':'Database migrations','pandas':'Tables','csv':'CSV','json':'JSON','pyyaml':'YAML','toml':'TOML','lxml':'XML','openpyxl':'Excel','pypdf':'PDF','python-docx':'Word','python-pptx':'PowerPoint','protobuf':'Protobuf',
'numpy':'Matrices and vectors','scipy':'Equations and optimisation','statistics':'Statistics','scikit-learn':'Machine learning','sympy':'Symbolic algebra','decimal':'Exact numbers for money','networkx':'Graphs','heapq':'Priority queue','collections':'Queues and sets','random':'Random numbers, also repeatable','geopy':'Distances on the earth','matplotlib':'Charts','chart.js':'Charts in a page',
'three.js':'3D scenes in the browser','pygame / phaser':'2D games','box2d / pymunk':'Collisions and motion','glm':'Vectors and rotations','pathfinding':'Shortest way','noise':'Random land and textures','gsap (easing)':'The feel of motion','trimesh':'Surfaces, volume, OBJ and STL','WTForms':'Forms','next-seo':'Tags for search engines','workbox':'Apps that install and work offline','styled-components':'Making CSS',
'ffmpeg-python':'Video and sound','pillow':'Pictures','opencv':'Computer vision','wave':'Sound files','qrcode':'QR codes','regex':'Patterns','thefuzz':'Likeness of texts','difflib':'Difference of two texts','python-slugify':'Readable addresses','hazm':'Persian text','num2words':'Numbers in Persian words','babel / i18n':'Many languages',
'dateutil':'Dates','jdatetime':'Persian calendar','croniter':'Schedules','celery':'Background jobs','asyncio':'Tasks at the same time','multiprocessing':'Many cores','subprocess':'Running programs','pathlib':'Files','argparse':'Command line','python-dotenv':'Settings','logging / winston':'Logs','tenacity':'Trying again','cachetools':'Cache','uuid':'Identifiers','hashlib':'Hashes','cryptography':'Encryption','gzip':'Packing','zipfile':'Zip files','semver':'Versions','pytest':'Tests','hypothesis':'Tests by rules','paramiko':'SSH','prometheus':'Metrics'}
CAT={'هوش مصنوعی':'AI','وب':'Web','داده':'Data','محاسبات':'Numbers','بازی، سه‌بعدی و صفحهٔ وب':'Games, 3D and pages','رسانه':'Media','متن':'Text','زمان':'Time','سیستم و امنیت':'System and security'}
ST={'آماده':'ready','بخشی':'part','در نقشه':'plan'}
rows=[]; cat=''
for l in rd('docs/libraries.md').split('\n'):
    if l.startswith('## '): cat=l[3:].strip()
    c=[x.strip() for x in l.strip('|').split('|')]
    if len(c)==4 and c[3] in ST:
        code=re.findall(r'`([^`]+)`',c[2]); note=re.sub(r'`[^`]+`|[،()]|\s+',' ',c[2]).strip()
        rows.append((CAT[cat],cat,c[0],EN[c[0]],c[1],', '.join(code),'' if code else note,ST[c[3]]))
ORDER=['start','agent','web','learn','rule','wrong','effects','data','science','path','persian','todo','pong','orbit']; have={os.path.basename(f)[:-4]:open(f,encoding='utf8').read() for f in glob.glob(os.path.join(R,'examples/tour/*.zur'))}
assert set(ORDER)==set(have),set(ORDER)^set(have)
o='// Made by tools/scripts/site_data.py from examples/tour, docs/guide.md and docs/libraries.md. Do not change it here.\nstruct Library { group: str, group_fa: str, known: str, use: str, use_fa: str, name: str, note: str, state: str }\n'
o+='fn libraries() -> List<Library> {\n    ['+',\n    '.join('Library { group: %s, group_fa: %s, known: %s, use: %s, use_fa: %s, name: %s, note: %s, state: %s }'%tuple(map(q,r)) for r in rows)+']\n}\n'
o+='fn sample(name: str) -> str {\n    match name {\n'+''.join(f'        {q(n)} => {q(have[n].rstrip())}\n' for n in ORDER)+'        _ => ""\n    }\n}\n'
o+='const GUIDE: str = '+q(rd('docs/guide.md'))+'\n'
# the race: bench/results.json holds what bench/compare.py measured on one machine
import json,math
M=json.load(open(os.environ.get('RESULTS',os.path.join(R,'bench/results.json')),encoding='utf8')); T=['Zurvan','Rust','Blood','Node']; P=['fib','sieve','words','trees','hash','nbody','matmul','queens']
val=lambda k,p,t: (lambda v: -1.0 if v is None else v/1048576 if k=='size' else float(v))(M[k].get(f'{p} {t}'))
def mean(k,t,by='Rust'):
    r=[val(k,p,t)/val(k,p,by) for p in P if val(k,p,t)>0 and val(k,p,by)>0]; return math.exp(sum(map(math.log,r))/len(r)) if r else None
fa=lambda x: x.translate(str.maketrans('0123456789.','۰۱۲۳۴۵۶۷۸۹٫')); L=[('work','Milliseconds of work, without the start of the program. Shorter is better.','هزارم ثانیه کار، بدون زمان شروع برنامه. کوتاه‌تر بهتر است.','ms'),('build','Milliseconds to build the program again after its text changed.','هزارم ثانیه برای ساختن دوبارهٔ برنامه، بعد از تغییر متنش.','ms'),('size','Megabytes of the finished program.','مگابایت برنامهٔ آماده.','MB'),('memory','Megabytes of memory at the highest point.','مگابایت حافظه در بالاترین نقطه.','MB')]
o+='const MACHINE: str = '+q(f"{M['machine']}, {', '.join(t+' '+re.search(r'[0-9]+[.][0-9.]+',M['versions'][t])[0]+(' (main branch)' if t=='Zurvan' else '') for t in T)}")+'\n'
z,b=mean('work','Zurvan'),mean('work','Zurvan','Blood'); zb,bb=mean('build','Zurvan'),mean('build','Zurvan','Blood')
far=lambda x,by,l: (f"{1/x:.1f} times faster than {by}" if x<.95 else f"{x:.1f} times slower than {by}" if x>1.05 else f"as fast as {by}") if l=='en' else fa(f"{1/x:.1f} برابر سریع‌تر از {by}" if x<.95 else f"{x:.1f} برابر کندتر از {by}" if x>1.05 else f"هم‌سرعت {by}")
W=[p for p in P if val('work',p,'Blood')>0]; won=sum(val('work',p,'Zurvan')<val('work',p,'Blood') for p in W)
S={t:M['total'][f'empty {t}'] for t in T}
o+='const START: str = '+q(f"{S['Zurvan']:.1f}")+'\n'+'const START_ALL: str = '+q(f"{S['Zurvan']:.1f} ms. Blood {S['Blood']:.1f}, Rust {S['Rust']:.1f}, Node.js {S['Node']:.0f}.")+'\n'
o+='const FAST: str = '+q(f'{z:.2f}')+'\n'
zs,zm=mean('size','Zurvan','Blood'),mean('memory','Zurvan','Blood')
o+='const SPEED: str = '+q(f"On average over eight small tests Zurvan is {far(z,'Rust','en')} and {far(b,'Blood','en')}. Building is {far(zb,'Rust','en')} and {far(bb,'Blood','en')}. The finished programs are {1/zs:.1f} times smaller than those of Blood, need {1/zm:.1f} times less memory, and no library on the computer. A web service with a database brings the full runtime: about 15 MB.")+'\n'
o+='const SPEED_FA: str = '+q(f"در میانگین هشت آزمون کوچک، زُروان {far(z,'Rust','fa')} و {far(b,'Blood','fa')} است. ساختن برنامه {far(zb,'Rust','fa')} و {far(bb,'Blood','fa')} است. برنامهٔ نهایی {fa(f'{1/zs:.1f}')} برابر کوچک‌تر از Blood است، {fa(f'{1/zm:.1f}')} برابر حافظهٔ کمتری می‌خواهد و به هیچ کتابخانه‌ای روی کامپیوتر نیاز ندارد. سرویس وب با پایگاه داده، لایهٔ کامل را می‌آورد: حدود ۱۵ مگابایت.")+'\n'
o+='fn measured() -> List<Race> {\n    ['+',\n    '.join(f"Race {{ id: {q(k)}, title: {q(e)}, title_fa: {q(f)}, unit: {q(u)}, lanes: [{', '.join('Lane { name: %s, values: [%s] }'%(q(p),', '.join(repr(round(val(k,p,t),3)) for t in T)) for p in P)}] }}" for k,e,f,u in L)+']\n}\n'
o+='const INSTALL: str = '+q(rd('install.sh'))+'\n'
open(os.path.join(R,'site/data.zur'),'w',encoding='utf8',newline='\n').write(o); print(len(rows),'libraries,',len(ORDER),'samples')
