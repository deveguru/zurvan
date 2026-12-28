# بیش از ۱۰۰ کتابخانهٔ پرکاربرد دنیا و جواب زُروان

کتابخانه‌ها با خود زُروان نوشته شده‌اند و در `crates/zurvan/src/lib/` هستند. نصب نمی‌خواهند و فقط وقتی استفاده شوند وارد برنامه می‌شوند.

«آماده» یعنی آزمون سبز دارد، نه اینکه همهٔ امکانات کتابخانهٔ اصلی را دارد.

از ۱۰۱ مورد: **۵۳ آماده**، ۱۱ بخشی، ۳۷ در نقشه.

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
| whisper | گفتار به متن | از راه لمورا | در نقشه |
| gTTS / edge-tts | متن به گفتار | از راه لمورا | در نقشه |
| mcp | اتصال ابزارها با MCP |  | در نقشه |
| pydantic | بررسی داده | نوع‌های زبان و `Json.decode` | آماده |
| instructor | خروجی ساخت‌یافته از مدل | `Json.schema` و `Json.decode` | آماده |

## وب

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| express / fastapi | سرور و مسیر | `route`، `serve` | آماده |
| requests / axios | درخواست وب | `Http` | آماده |
| beautifulsoup | استخراج از صفحه | `Html`، `Page.read` | بخشی |
| scrapy | خزیدن سایت |  | در نقشه |
| playwright | کنترل مرورگر |  | در نقشه |
| duckduckgo-search | جستجوی وب | از راه لمورا | در نقشه |
| jinja2 | قالب | `Template`، متن با `{}` | آماده |
| markdown | مارک‌داون به صفحه | `Markdown` | آماده |
| pyjwt | توکن امضاشده | `Jwt` | آماده |
| passlib / bcrypt | رمز عبور | `Password` (Argon2id) | آماده |
| express-session | نشست | `Session` | آماده |
| cors / helmet | هدرهای امنیتی |  | در نقشه |
| express-rate-limit | محدودیت نرخ | `Limit` | آماده |
| multer | بارگذاری فایل |  | در نقشه |
| socket.io / ws | ارتباط زنده |  | در نقشه |
| feedparser | خوراک RSS | `Feed` | آماده |
| sitemap | نقشهٔ سایت | `Sitemap` | آماده |
| validator.js | بررسی ایمیل و نشانی | `Check` | آماده |
| nodemailer | ارسال ایمیل |  | در نقشه |
| stripe / درگاه پرداخت | پرداخت |  | در نقشه |
| react | رابط کاربری |  | در نقشه |

## داده

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| sqlite3 | پایگاه دادهٔ فایلی | `Sql` | آماده |
| mysql | MySQL و MariaDB | `Sql` | آماده |
| psycopg | PostgreSQL |  | در نقشه |
| redis | Redis |  | در نقشه |
| sqlalchemy | پرس‌وجوی نوع‌دار | `Sql.all` به struct | بخشی |
| alembic | مهاجرت پایگاه داده |  | در نقشه |
| pandas | جدول | `Table` | بخشی |
| csv | CSV | `Csv` | آماده |
| json | JSON | `Json` | آماده |
| pyyaml | YAML |  | در نقشه |
| toml | TOML |  | در نقشه |
| lxml | XML | `Feed` فقط برای خوراک | در نقشه |
| openpyxl | اکسل |  | در نقشه |
| pypdf | PDF |  | در نقشه |
| python-docx | Word |  | در نقشه |
| protobuf | Protobuf |  | در نقشه |

## محاسبات

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| numpy | ماتریس و بردار | `Matrix`، `Vector` | بخشی |
| scipy | حل معادله و بهینه‌سازی | `Matrix.solve` | بخشی |
| statistics | آمار | `Stats` | آماده |
| scikit-learn | یادگیری ماشین | خط برازش در `Stats` | در نقشه |
| sympy | جبر نمادین |  | در نقشه |
| decimal | عدد دقیق پول | `Decimal` | آماده |
| networkx | گراف | `Graph` | بخشی |
| heapq | صف اولویت | `Heap` | آماده |
| collections | صف و مجموعه | `Queue`، `Set` | آماده |
| random | عدد تصادفی | `Random` | آماده |
| geopy | فاصله روی زمین | `Geo` | آماده |
| matplotlib | نمودار | بعد از گفتگوی طراحی | در نقشه |
| chart.js | نمودار وب | بعد از گفتگوی طراحی | در نقشه |

## رسانه

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| ffmpeg-python | ویدیو و صدا | `Media` | بخشی |
| pillow | تصویر | `Media.resize` | بخشی |
| opencv | بینایی |  | در نقشه |
| wave | فایل صدا | `Wav` | آماده |
| qrcode | QR |  | در نقشه |

## متن

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| regex | الگو | `Regex` | آماده |
| thefuzz | شباهت متن | `Text.likeness` | آماده |
| difflib | تفاوت دو متن | `Text.diff` | آماده |
| python-slugify | نشانی خوانا | `Text.slug` | آماده |
| hazm | فارسی | `Persian.normalize` | بخشی |
| num2words | عدد به حروف | `Persian.words` | آماده |
| babel / i18n | چندزبانگی |  | در نقشه |

## زمان

| کتابخانهٔ معروف | کار | در زُروان | وضعیت |
|---|---|---|---|
| dateutil | تاریخ | `Date`، `DateTime` | آماده |
| jdatetime | تاریخ شمسی | `Jalali` | آماده |
| croniter | زمان‌بندی | `Cron` | آماده |
| celery | صف کار پس‌زمینه |  | در نقشه |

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
| cryptography | رمزنگاری دوطرفه |  | در نقشه |
| gzip | فشرده‌سازی | `Bytes.gzip` | آماده |
| zipfile | فایل zip |  | در نقشه |
| semver | نسخه | `Version` | آماده |
| pytest | آزمون | `test` در زبان | آماده |
| hypothesis | آزمون قاعده‌محور | `test` با ورودی | آماده |
| paramiko | SSH |  | در نقشه |
| prometheus | سنجه |  | در نقشه |
