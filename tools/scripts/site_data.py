"""Writes site/data.zur: the samples, the guide and the list of libraries, taken from where they are kept, so the site never
says something else than the repository. usage: site_data.py"""
import glob,os,re
R=os.path.join(os.path.dirname(os.path.abspath(__file__)),'..','..')
rd=lambda p:open(os.path.join(R,p),encoding='utf8').read()
q=lambda s:'"'+s.replace('\\','\\\\').replace('"','\\"').replace('{','\\{').replace('\n','\\n')+'"'
EN={'openai':'Models in the OpenAI format','anthropic':'The Anthropic format','Lemura SDK':'Models, vectors and pictures by Lemura','langchain':'Agents and tools','langgraph':'Workflows that go on after a crash','llama-index':'Answers from documents','faiss / chroma':'Search by meaning','rank-bm25':'Search by words','tiktoken':'Counting tokens','sentence-transformers':'Vectors with a local model','transformers':'Running a local model','whisper':'Speech to text','gTTS / edge-tts':'Text to speech','mcp':'Connecting tools by MCP','pydantic':'Checking data','instructor':'Structured output of a model',
'express / fastapi':'Server and routes','requests / axios':'Web requests','beautifulsoup':'Reading pages','scrapy':'Crawling sites','playwright':'Driving a browser','duckduckgo-search':'Web search','jinja2':'Templates','markdown':'Markdown to a page','pyjwt':'Signed tokens','passlib / bcrypt':'Passwords','express-session':'Sessions','cors / helmet':'Safe headers','express-rate-limit':'Rate limits','multer':'Uploads','socket.io / ws':'Live connections','feedparser':'RSS feeds','sitemap':'Sitemap','internetarchive / waybackpy':'The Internet Archive and old copies of pages','validator.js':'Checking mail and addresses','nodemailer':'Writing mail','payment gateways':'Payments with any gateway','react':'User interface in the browser',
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
open(os.path.join(R,'site/data.zur'),'w',encoding='utf8',newline='\n').write(o); print(len(rows),'libraries,',len(ORDER),'samples')
