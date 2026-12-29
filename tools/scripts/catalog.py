"""Writes docs/catalog/libraries.json and docs/libraries.md: every library there is, from where it lives, so the list never says more
than the code. Three kinds:
  own   the libraries of Zurvan (crates/zurvan/src/lib and the prelude), "ready" when tests/ use them, otherwise "part"
  web   every part of the browser, from the official definitions (crates/zurvan/web/webapi.txt.gz), typed as `Web.*`
  known well-known libraries of other languages and what Zurvan has for them (docs/catalog/known.tsv, edited by hand)
usage: catalog.py"""
import collections, glob, gzip, json, os, re
R = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
rd = lambda p: open(os.path.join(R, p), encoding='utf8').read()
GROUPS = {'core': ('The core', 'هسته'), 'ai': ('AI', 'هوش مصنوعی'), 'data-ai': ('Data for models', 'داده برای مدل‌ها'), 'web': ('Web', 'وب'), 'data': ('Data', 'داده'), 'num': ('Numbers and science', 'محاسبات و علم'),
          'game': ('Games, 3D and pages', 'بازی، سه‌بعدی و صفحه'), 'media': ('Media', 'رسانه'), 'text': ('Text', 'متن'), 'time': ('Time', 'زمان'), 'sys': ('System and security', 'سیستم و امنیت'),
          'engine': ('Open engines', 'موتورهای متن‌باز'), 'office': ('Office', 'کارهای اداری'), 'chain': ('Blockchain', 'بلاک‌چین'), 'browser': ('The browser', 'مرورگر')}
FILE = {'prelude': 'core', 'text': 'text', 'math': 'num', 'time': 'time', 'data': 'data', 'persian': 'text', 'web': 'web', 'sys': 'sys', 'ai': 'ai', 'corpus': 'data-ai', 'science': 'num', 'ml': 'ai', 'formats': 'data',
        'site': 'web', 'game': 'game', 'js': 'browser', 'browser': 'game', 'net': 'sys', 'draw': 'media', 'office': 'office', 'tools': 'web', 'paper': 'office', 'chain': 'chain', 'engines': 'engine', 'encode': 'data', 'measure': 'num', 'sketch': 'data-ai', 'words': 'text', 'calendar': 'time'}
# own libraries that no row of known.tsv names
FA = {'AiMsg': 'پیام‌های گفتگو با مدل', 'Base58': 'رمزگذاری Base58', 'Bech32': 'نشانی‌های Bech32', 'Complex': 'عدد مختلط', 'Duration': 'مدت زمان', 'EthTx': 'تراکنش اتریوم', 'Event': 'رویدادهای صفحه',
      'Events': 'پاسخ پیوسته از سرور', 'Hex': 'بایت به هگز', 'Layer': 'لایهٔ شبکهٔ عصبی', 'List': 'فهرست', 'Map': 'نگاشت', 'Ml': 'ابزارهای یادگیری ماشین', 'Rect': 'مستطیل و برخورد', 'RedisReply': 'پاسخ Redis',
      'Rlp': 'رمزگذاری RLP', 'Scale': 'مقیاس‌دهی داده', 'Shape': 'شکل در سند', 'Socket': 'اتصال WebSocket', 'Stream': 'جریان شبکه', 'Task': 'کار هم‌زمان', 'TestDb': 'پایگاه دادهٔ آزمون', 'Url': 'نشانی وب'}
EN = {'AiMsg': 'Messages of a talk with a model', 'Base58': 'Base58 codes', 'Bech32': 'Bech32 addresses', 'Complex': 'Complex numbers', 'Duration': 'Lengths of time', 'EthTx': 'Ethereum transactions', 'Event': 'What happens in a page',
      'Events': 'Answers that go on from the server', 'Hex': 'Bytes as hex', 'Layer': 'Layers of a neural network', 'List': 'Lists', 'Map': 'Maps from keys to values', 'Ml': 'Tools of machine learning', 'Rect': 'Rectangles and hits',
      'RedisReply': 'Answers of Redis', 'Rlp': 'RLP codes', 'Scale': 'Scaling data', 'Shape': 'Shapes in documents', 'Socket': 'WebSocket connections', 'Stream': 'Network streams', 'Task': 'Work at the same time', 'TestDb': 'A database for tests', 'Url': 'Web addresses'}
SPEC = {'html': ('The page and its parts', 'صفحه و اجزای آن'), 'dom': ('The document tree and events', 'درخت سند و رویدادها'), 'webgpu': ('The graphics card', 'کارت گرافیک (WebGPU)'), 'webaudio': ('Sound', 'صدا (Web Audio)'),
        'webnn': ('Neural networks in the browser', 'شبکهٔ عصبی در مرورگر'), 'SVG': ('Vector drawings', 'طراحی برداری (SVG)'), 'webrtc': ('Calls between browsers', 'تماس بین مرورگرها (WebRTC)'), 'webcodecs': ('Encoding sound and video', 'رمزگذاری صدا و تصویر'),
        'webauthn': ('Signing in without a password', 'ورود بی‌رمز (WebAuthn)'), 'css-typed-om': ('Styles as values', 'استایل به‌شکل مقدار'), 'webxr': ('Virtual and augmented reality', 'واقعیت مجازی و افزوده'), 'webcrypto': ('Encryption', 'رمزنگاری'),
        'service-workers': ('Working offline', 'کار بدون اینترنت'), 'streams': ('Streams', 'جریان داده'), 'mediacapture-streams': ('Camera and microphone', 'دوربین و میکروفون'), 'bluetooth': ('Bluetooth devices', 'دستگاه‌های بلوتوث'),
        'usb': ('USB devices', 'دستگاه‌های USB'), 'webtransport': ('Fast streams to the server', 'جریان سریع به سرور'), 'speech-api': ('Speech', 'گفتار'), 'payment-request': ('Payments', 'پرداخت'), 'IndexedDB': ('A database in the browser', 'پایگاه داده مرورگر'),
        'wasm-js-api': ('WebAssembly', 'وب‌اسمبلی'), 'cssom': ('Style sheets', 'برگه‌های استایل'), 'web-animations': ('Animations', 'انیمیشن'), 'webgl1': ('3D drawing (WebGL)', 'رسم سه‌بعدی (WebGL)'), 'webgl2': ('3D drawing (WebGL 2)', 'رسم سه‌بعدی (WebGL 2)'),
        'webmidi': ('Musical instruments', 'سازهای موسیقی (MIDI)'), 'push-api': ('Push messages', 'پیام‌های اعلان'), 'notifications': ('Notifications', 'اعلان‌ها'), 'geolocation': ('Where the device is', 'موقعیت دستگاه'), 'fetch': ('Requests', 'درخواست‌ها'),
        'xhr': ('Old requests', 'درخواست‌های قدیمی'), 'websockets': ('Live connections', 'اتصال زنده'), 'url': ('Addresses', 'نشانی‌ها'), 'encoding': ('Text and bytes', 'متن و بایت'), 'fileapi': ('Files', 'فایل‌ها'), 'clipboard-apis': ('Clipboard', 'کلیپ‌بورد'),
        'gamepad': ('Game controllers', 'دستهٔ بازی'), 'webusb': ('USB devices', 'دستگاه‌های USB'), 'serial': ('Serial ports', 'درگاه سریال'), 'web-nfc': ('NFC', 'NFC'), 'screen-capture': ('Recording the screen', 'ضبط صفحه'), 'mediastream-recording': ('Recording media', 'ضبط رسانه'),
        'prompt-api': ('A language model of the browser', 'مدل زبانی مرورگر'), 'writing-assistance-apis': ('Writing help of the browser', 'کمک نوشتن مرورگر'), 'webmcp': ('Tools for agents in pages', 'ابزار ایجنت در صفحه'), 'fs': ('Files of the device', 'فایل‌های دستگاه'),
        'storage': ('Storage', 'فضای ذخیره'), 'performance-timeline': ('Measuring speed', 'سنجش سرعت'), 'intersection-observer': ('Seeing what is in view', 'آنچه دیده می‌شود'), 'resize-observer': ('Sizes that change', 'تغییر اندازه'), 'pointerevents': ('Mouse, pen and touch', 'ماوس، قلم و لمس'),
        'uievents': ('Keys and clicks', 'کلید و کلیک'), 'touch-events': ('Touch', 'لمس'), 'fullscreen': ('Full screen', 'تمام‌صفحه'), 'permissions': ('Permissions', 'اجازه‌ها'), 'web-share': ('Sharing', 'هم‌رسانی'), 'battery-status': ('Battery', 'باتری'),
        'orientation-sensor': ('Orientation sensors', 'حسگر جهت'), 'accelerometer': ('Motion sensors', 'حسگر حرکت'), 'credential-management': ('Saved sign-ins', 'ورودهای ذخیره‌شده'), 'fedcm': ('Signing in with other sites', 'ورود با سایت‌های دیگر'),
        'webrtc-stats': ('Statistics of calls', 'آمار تماس'), 'webrtc-encoded-transform': ('Changing calls on the way', 'پردازش تماس در مسیر'), 'webxrlayers': ('Layers in glasses', 'لایه‌های عینک'), 'filter-effects': ('Picture filters', 'فیلترهای تصویر'), 'geometry': ('Points and matrices', 'نقطه و ماتریس')}
def own():
    # the Python tests hold whole Zurvan programs too
    tests = ''.join(open(f, encoding='utf8').read() for f in glob.glob(os.path.join(R, 'tests/*.zur')) + glob.glob(os.path.join(R, 'tests/*.py')) + glob.glob(os.path.join(R, 'examples/**/*.zur'), recursive=True))
    fa, en = {}, {}
    for l in rd('docs/catalog/known.tsv').splitlines()[1:]:
        c = l.split('\t')
        for n in re.findall(r'`([A-Z][A-Za-z0-9]*)', c[4]): fa.setdefault(n, c[3]); en.setdefault(n, c[2])
    out, seen = [], set()
    for f in ['crates/zurvan/src/prelude.zur'] + sorted(glob.glob(os.path.join(R, 'crates/zurvan/src/lib/*.zur'))):
        src = rd(f) if not os.path.isabs(f) else open(f, encoding='utf8').read(); base = os.path.basename(f)[:-4]; lines = src.split('\n'); count = collections.Counter(); doc = {}
        for i, l in enumerate(lines):
            m = re.match(r'(?:extern )?fn ([A-Z][A-Za-z0-9]*)\.([a-z][A-Za-z0-9_]*)', l) or re.match(r'(?:struct|enum|service) ([A-Z][A-Za-z0-9]*)\b()', l)
            if not m or m[1].endswith('_'): continue
            if m[2] and not m[2].endswith('_'): count[m[1]] += 1
            if m[1] not in doc:
                j, d = i - 1, []
                while j >= 0 and lines[j].startswith('///'): d.insert(0, lines[j][3:].strip()); j -= 1
                if d: doc[m[1]] = re.split(r'(?<=[.:])\s', ' '.join(d))[0]
        for n, k in count.items():
            if n in seen: continue
            seen.add(n); used = re.search(rf'\b{n}(\.[a-z]|<|\s*\{{| \{{)', tests) is not None
            # tested only without a model: they start and say what is missing, but have not written or heard anything yet
            if n in ('Llama', 'LlamaPlan', 'Whisper'): used = False
            out.append({'kind': 'own', 'group': FILE.get(base, 'core'), 'name': n, 'known': '', 'use': en.get(n) or EN.get(n) or doc.get(n, ''), 'use_fa': fa.get(n) or FA.get(n, ''), 'state': 'ready' if used else 'part', 'size': k, 'file': base})
    return out
def web():
    t = gzip.open(os.path.join(R, 'crates/zurvan/web/webapi.txt.gz'), 'rt', encoding='utf8').read().split('\n'); version = t[0]
    by = collections.defaultdict(lambda: {'things': [], 'fns': 0}); now = None
    for l in t[1:]:
        if l.startswith('#'): p = l[1:].split(' '); now = by[p[2]]; now['things'].append([p[0], 0])
        elif l and now is not None: now['fns'] += 1; now['things'][-1][1] += 1
    js = rd('tests/js.zur'); out = []
    for s, v in sorted(by.items(), key=lambda x: -x[1]['fns']):
        # the kinds with the most functions are the ones people look for: RTCPeerConnection, not RTCError
        main = [n for n, _ in sorted(v['things'], key=lambda t: (-t[1], t[0]))[:4]]; v['things'] = [n for n, _ in v['things']]; en, fa = SPEC.get(s, (f'The browser: {s}', f'رابط مرورگر: {s}'))
        out.append({'kind': 'web', 'group': 'browser', 'name': ', '.join(f'Web.{n}' for n in main), 'known': s, 'use': f'{en} ({len(v["things"])} kinds, {v["fns"]} functions)', 'use_fa': f'{fa} ({len(v["things"])} نوع، {v["fns"]} تابع)',
                    'state': 'ready' if any(re.search(rf'Web\.{n}\b', js) for n in v['things']) else 'part', 'size': v['fns'], 'file': ''})
    return out, version
def known():
    out = []
    for l in rd('docs/catalog/known.tsv').splitlines()[1:]:
        g, k, e, f, z, s = l.split('\t'); out.append({'kind': 'known', 'group': g, 'name': ', '.join(re.findall(r'`([^`]+)`', z)), 'known': k, 'use': e, 'use_fa': f, 'state': s, 'note': re.sub(r'`[^`]+`|[،,()]', ' ', z).strip(), 'size': 0, 'file': ''})
    return out
o, (w, version) = own(), web(); k = known(); all = o + w + k
for x in all: assert x['state'] in ('ready', 'part', 'plan') and x['group'] in GROUPS, x
json.dump({'groups': GROUPS, 'web_version': version, 'libraries': all}, open(os.path.join(R, 'docs/catalog/libraries.json'), 'w', encoding='utf8'), ensure_ascii=False, indent=0)
n = lambda l, s=None: sum(1 for x in l if s is None or x['state'] == s)
fa = lambda x: str(x).translate(str.maketrans('0123456789', '۰۱۲۳۴۵۶۷۸۹'))
ST = {'ready': 'آماده', 'part': 'بخشی', 'plan': 'در نقشه'}
md = [f'# کتابخانه‌های زُروان: {fa(len(all))} مورد', '', 'این فهرست را `tools/scripts/catalog.py` از خود کد می‌سازد؛ دستی عوض نکنید. «آماده» یعنی آزمونش در `tests/` سبز است، نه اینکه همهٔ امکانات کتابخانهٔ معروف را دارد. «بخشی» یعنی کار می‌کند ولی کامل یا آزموده نیست، و «در نقشه» یعنی هنوز نیست.', '',
      f'- **کتابخانه‌های خود زُروان:** {fa(len(o))} ({fa(n(o, "ready"))} آماده، {fa(n(o, "part"))} بخشی) با {fa(sum(x["size"] for x in o))} تابع، در `crates/zurvan/src/lib/`.',
      f'- **همهٔ مرورگر، با نوع:** {fa(len(w))} بخش از تعریف‌های رسمی W3C و WHATWG ({version})، {fa(sum(x["size"] for x in w))} تابع، به‌صورت `Web.*`. برنامه فقط آنچه را نام می‌برد می‌گیرد.',
      f'- **کتابخانه‌های معروف و جواب زُروان:** {fa(len(k))} ({fa(n(k, "ready"))} آماده، {fa(n(k, "part"))} بخشی، {fa(n(k, "plan"))} در نقشه). فهرست در `docs/catalog/known.tsv` است.', '']
md += ['## کتابخانه‌های خود زُروان', '', '| نام | کار | تابع | وضعیت |', '|---|---|---|---|'] + [f"| `{x['name']}` | {x['use_fa'] or x['use']} | {fa(x['size'])} | {ST[x['state']]} |" for x in sorted(o, key=lambda x: (x['group'], x['name']))] + ['']
md += ['## مرورگر', '', '| بخش | کار | نمونه | وضعیت |', '|---|---|---|---|'] + [f"| {x['known']} | {x['use_fa']} | `{x['name'].split(', ')[0]}` | {ST[x['state']]} |" for x in w] + ['']
for g in GROUPS:
    rows = [x for x in k if x['group'] == g]
    if rows: md += [f'## {GROUPS[g][1]}', '', '| کتابخانهٔ معروف | کار | در زُروان | وضعیت |', '|---|---|---|---|'] + [f"| {x['known']} | {x['use_fa']} | {', '.join(f'`{n}`' for n in x['name'].split(', ') if n) or x['note']} | {ST[x['state']]} |" for x in rows] + ['']
open(os.path.join(R, 'docs/libraries.md'), 'w', encoding='utf8', newline='\n').write('\n'.join(md))
print(len(all), 'libraries:', len(o), 'own,', len(w), 'web,', len(k), 'known;', n(all, 'ready'), 'ready,', n(all, 'part'), 'part,', n(all, 'plan'), 'planned')
