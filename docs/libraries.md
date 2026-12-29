# بیش از ۱۰۰ کتابخانهٔ پرکاربرد دنیا و جواب زُروان

کتابخانه‌ها با خود زُروان نوشته شده‌اند و در `crates/zurvan/src/lib/` هستند. نصب نمی‌خواهند و فقط وقتی استفاده شوند وارد برنامه می‌شوند.

«آماده» یعنی آزمون سبز دارد، نه اینکه همهٔ امکانات کتابخانهٔ اصلی را دارد.

از 120 مورد: **75 آماده**، 38 بخشی، 7 در نقشه.

## هوش مصنوعی

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| openai | کار با مدل‌ها در قالب OpenAI | `OpenAi` | آماده |
| anthropic | قالب Anthropic | `Anthropic` | آماده |
| Lemura SDK | مدل، بردار و عکس با لمورا | `OpenAi.lemura()`، `Anthropic.lemura()`، سرویس `Ai` | بخشی |
| langchain | زنجیرهٔ ابزار و ایجنت | `agent`، `tool` در خود زبان | آماده |
| langgraph | گراف کار با ادامه بعد از قطعی | `Flow` | آماده |
| llama-index | پاسخ از روی سند | `Docs`، `Rag.ask` | آماده |
| faiss / chroma | جستجوی معنایی | `Rag.nearest` (در حافظه) | بخشی |
| rank-bm25 | جستجوی کلمه‌ای | `Docs.search` | آماده |
| tiktoken | شمارش توکن |  | در نقشه |
| sentence-transformers | بردار با مدل محلی |  | در نقشه |
| transformers | اجرای مدل محلی |  | در نقشه |
| whisper | گفتار به متن | `OpenAi.hear` (از راه لمورا یا OpenAI) | بخشی |
| gTTS / edge-tts | متن به گفتار | `OpenAi.speak` (از راه لمورا یا OpenAI) | بخشی |
| mcp | اتصال ابزارها با MCP | `Mcp`، `McpServer` | آماده |
| pydantic | بررسی داده | نوع‌های زبان و `Json.decode` | آماده |
| instructor | خروجی ساخت‌یافته از مدل | `Json.schema` و `Json.decode` | آماده |

## وب

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| express / fastapi | سرور و مسیر | `route`، `serve` | آماده |
| requests / axios | درخواست وب | `Http` | آماده |
| beautifulsoup | استخراج از صفحه | `Html`، `Page.read` | بخشی |
| scrapy | خزیدن یک یا چند سایت، و گرفتن انبوه فایل | `Crawl`، `Fetch`، `Page.pictures` | آماده |
| playwright | کنترل مرورگر |  | در نقشه |
| duckduckgo-search | جستجوی وب | از راه لمورا | در نقشه |
| jinja2 | قالب | `Template`، متن با `{}` | آماده |
| markdown | مارک‌داون به صفحه | `Markdown` | آماده |
| pyjwt | توکن امضاشده | `Jwt` | آماده |
| passlib / bcrypt | رمز عبور | `Password` (Argon2id) | آماده |
| express-session | نشست | `Session` | آماده |
| cors / helmet | هدرهای امنیتی | `Response.share`، `Response.guard` | آماده |
| express-rate-limit | محدودیت نرخ | `Limit` | آماده |
| multer | بارگذاری فایل | `Request.sent`، `Upload` | آماده |
| socket.io / ws | ارتباط زنده | `Response.socket`، `Response.events`، `Topic` (از نسخهٔ بعد) | بخشی |
| feedparser | خوراک RSS | `Feed` | آماده |
| sitemap | نقشهٔ سایت | `Sitemap` | آماده |
| internetarchive / waybackpy | آرشیو اینترنت و نسخه‌های قدیمی صفحه‌ها | `Archive`، `OldPage` | آماده |
| validator.js | بررسی ایمیل و نشانی | `Check` | آماده |
| nodemailer | ارسال ایمیل | `Mail.write`، `Mail.send` | آماده |
| payment gateways | پرداخت با هر درگاه، از روی یک توصیف JSON | `Gateway`، `Webhook` | بخشی |
| requests-based SDKs | هر سرویس با آدرس، از روی توصیف: پیامک، ترب، باسلام، مدل‌ها، پیام‌رسان‌ها | `Connector` | آماده |
| PyGithub | جستجو و خواندن پروژه‌های GitHub | `GitHub` | بخشی |
| WebXR / A-Frame | واقعیت مجازی و افزوده، دست و کنترلر | `Three.run_xr`، `Xr`، `Hand` | آماده |
| web3.py / ethers | زنجیره‌های سازگار با اتریوم: کلید، آدرس، تراکنش، قرارداد | `Eth`، `Abi`، `Rpc` | بخشی |
| bitcoinlib / solana | آدرس و کلید بیت‌کوین و سولانا، واژه‌های بازیابی | `Bitcoin`، `Solana`، `Words`، `Key` | بخشی |
| react | رابط کاربری | `App`، `El` (در خود مرورگر، با WebAssembly) | بخشی |

## داده

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| sqlite3 | پایگاه دادهٔ فایلی | `Sql` | آماده |
| mysql | MySQL و MariaDB | `Sql` | آماده |
| psycopg | PostgreSQL |  | در نقشه |
| redis | Redis | `Redis` | آماده |
| sqlalchemy | پرس‌وجوی نوع‌دار | `Sql.all` به struct | بخشی |
| alembic | مهاجرت پایگاه داده | `Migrate` | آماده |
| pandas | جدول | `Table` | بخشی |
| csv | CSV | `Csv` | آماده |
| json | JSON | `Json` | آماده |
| pyyaml | YAML | `Yaml` (بدون لنگر و برچسب) | بخشی |
| toml | TOML | `Toml` | آماده |
| lxml | XML | `Xml` | بخشی |
| openpyxl | اکسل | `Xlsx` | بخشی |
| pypdf | ساختن PDF و خواندن متنش | `Pdf` (رمزدار و اسکن نه) | بخشی |
| python-docx | Word | `Word` | بخشی |
| python-pptx | پاورپوینت | `Slides` | بخشی |
| protobuf | Protobuf | `Proto` (بدون فایل طرح) | بخشی |

## محاسبات

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| numpy | ماتریس و بردار | `Matrix` (وارون، دترمینان، بردار ویژه)، `Vector` | بخشی |
| scipy | حل معادله و بهینه‌سازی | `Solve`، `Fft`، `Curve`، `Poly`، `Dist`، `Hypothesis` | بخشی |
| statistics | آمار | `Stats` | آماده |
| scikit-learn | یادگیری ماشین | `Net`، `Forest`، `Tree`، `Boost`، `Linear`، `Logistic`، `Knn`، `KMeans`، `Bayes`، `Pca`، `Judge` | آماده |
| sympy | جبر نمادین | `Sym` (ساده کردن، مشتق، محاسبه) | بخشی |
| decimal | عدد دقیق پول | `Decimal` | آماده |
| networkx | گراف | `Graph` | بخشی |
| heapq | صف اولویت | `Heap` | آماده |
| collections | صف و مجموعه | `Queue`، `Set` | آماده |
| random | عدد تصادفی | `Random`، `Rng` (قابل تکرار) | آماده |
| geopy | فاصله روی زمین | `Geo` | آماده |
| matplotlib | نمودار | `Chart` (SVG) | بخشی |
| chart.js | نمودار وب | `Chart` (SVG) | بخشی |

## بازی، سه‌بعدی و صفحهٔ وب

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| three.js | صحنهٔ سه‌بعدی در مرورگر | `Three`، `Scene3`، `Thing3` (خود three.js کنار صفحه لازم است) | بخشی |
| pygame / phaser | بازی دوبعدی | `Stage`، `Draw`، `Input` | بخشی |
| box2d / pymunk | برخورد و حرکت | `World`، `Body` (بدون چرخش) | بخشی |
| glm | بردار و چرخش | `Vec2`، `Vec3`، `Turn` | آماده |
| pathfinding | کوتاه‌ترین راه | `Grid.path` | آماده |
| noise | زمین و بافت تصادفی | `Noise` | آماده |
| gsap (easing) | حس حرکت | `Ease` | بخشی |
| trimesh | سطح، حجم، OBJ و STL | `Mesh` | بخشی |
| WTForms | فرم و بررسی آن | `Form`، `Field`، `Csrf` | آماده |
| next-seo | برچسب‌های موتور جستجو | `Seo` | آماده |
| workbox | برنامهٔ قابل نصب و بدون شبکه | `Pwa` | بخشی |
| styled-components | ساخت CSS | `Css` | بخشی |

## رسانه

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| ffmpeg-python | ویدیو و صدا | `Media` | بخشی |
| pillow | تصویر | `Picture`، `Media.resize` | بخشی |
| opencv | بینایی | `Picture.edges`، `Picture.blur` | بخشی |
| wave | فایل صدا | `Wav` | آماده |
| qrcode | QR | `Qr` (نسخهٔ ۱ تا ۱۰) | آماده |

## متن

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| regex | الگو | `Regex` | آماده |
| thefuzz | شباهت متن | `Text.likeness` | آماده |
| difflib | تفاوت دو متن | `Text.diff` | آماده |
| python-slugify | نشانی خوانا | `Text.slug` | آماده |
| hazm | فارسی | `Persian.normalize` | بخشی |
| num2words | عدد به حروف | `Persian.words` | آماده |
| babel / i18n | چندزبانگی | `Lang` | آماده |

## زمان

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| dateutil | تاریخ | `Date`، `DateTime` | آماده |
| jdatetime | تاریخ شمسی | `Jalali` | آماده |
| croniter | زمان‌بندی | `Cron` | آماده |
| celery | صف کار پس‌زمینه | `Jobs` | آماده |

## سیستم و امنیت

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| asyncio | کارهای هم‌زمان | `spawn`، `race`، `Channel` | آماده |
| multiprocessing | چند هسته | `par_map` | آماده |
| subprocess | اجرای برنامه | `Process` | آماده |
| pathlib | فایل | `Fs` | آماده |
| argparse | خط فرمان | `Args` | آماده |
| python-dotenv | تنظیمات | `Settings` | آماده |
| logging / winston | گزارش | `Log` | آماده |
| tenacity | تلاش دوباره | `Retry` | آماده |
| cachetools | کش | `Cache` | آماده |
| uuid | شناسه | `Uuid` | آماده |
| hashlib | درهم‌سازی | `Hash` | آماده |
| cryptography | رمزنگاری دوطرفه | `Secret` (AES-256-GCM) | بخشی |
| gzip | فشرده‌سازی | `Bytes.gzip` | آماده |
| zipfile | فایل zip | `Zip` | آماده |
| semver | نسخه | `Version` | آماده |
| pytest | آزمون | `test` در زبان | آماده |
| hypothesis | آزمون قاعده‌محور | `test` با ورودی | آماده |
| paramiko | SSH |  | در نقشه |
| prometheus | سنجه | `Metrics` | آماده |
