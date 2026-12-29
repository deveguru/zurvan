<p align="center"><a href="https://zurvan.guru/fa"><img src="docs/assets/hero.svg" alt="زُروان؛ یک زبان برای هر چه می‌سازید" width="100%"></a></p>

<p align="center">
<a href="https://zurvan.guru/fa/workshop"><img src="https://img.shields.io/badge/run_it_now-in_your_browser-f2bd4b?style=for-the-badge&labelColor=15062b" alt="همین حالا در مرورگر اجرا کنید"></a>
<a href="https://github.com/deveguru/zurvan/releases/latest"><img src="https://img.shields.io/github/v/release/deveguru/zurvan?style=for-the-badge&color=7a56b8&labelColor=15062b&label=release" alt="تازه‌ترین نسخه"></a>
<a href="https://github.com/deveguru/zurvan/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/deveguru/zurvan/ci.yml?branch=main&style=for-the-badge&labelColor=15062b&label=checks" alt="بررسی‌ها"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>فارسی</b> · <a href="https://zurvan.guru/fa">سایت</a> · <a href="docs/guide.md">زبان در یک صفحه</a> · <a href="docs/libraries.md">کتابخانه‌ها</a> · <a href="CHANGELOG.md">تازه‌ها</a> · <a href="docs/ROADMAP.md">نقشهٔ راه</a></p>

<div dir="rtl">

**زُروان برنامه را مثل Rust بررسی می‌کند، تقریباً مثل Python خوانده می‌شود و یک فایل به شما می‌دهد.** آن فایل روی سرور لینوکس، ویندوز، هاست اشتراکی قدیمی بدون ترمینال، یا داخل مرورگر اجرا می‌شود. ایجنت، مسیر وب، SQL و آزمون واژه‌های خود زبان‌اند، و کامپایلر از اولین حرف تا کد ماشین ساختهٔ خودش است.

| ۰٫۷۶ برابر | ۲٫۲ هزارم ثانیه | ۷۴ + ۳۸ | ۱ |
|:-:|:-:|:-:|:-:|
| زمان Rust، میانگین ۸ آزمون کوچک | از شروع تا کار، روی لینوکس | کتابخانهٔ آماده، و بخشی | فایل برای اجرا، بدون نصب |

## 𐏑 در مرورگر امتحان کنید

کل کامپایلر داخل یک صفحهٔ وب کار می‌کند؛ ۰٫۵ مگابایت فشرده. کد را عوض کنید، «اجرا» را بزنید و مرورگر خودتان آن را به WebAssembly تبدیل می‌کند: ایجنت، سرویس وب، شبکهٔ عصبی‌ای که جلوی چشم شما یاد می‌گیرد، بازی و صحنهٔ سه‌بعدی. هیچ سروری در کار نیست.

</div>

<p align="center"><a href="https://zurvan.guru/fa/workshop"><img src="docs/assets/workshop.webp" alt="کارگاه zurvan.guru؛ کد در یک طرف و صحنهٔ سه‌بعدی ساخته‌شده با آن در طرف دیگر" width="92%"></a></p>

<div dir="rtl">

## 𐏒 یک سرویس کامل

</div>

```zur
struct Product { name: str, price: i64 }
struct Question { text: str }

/// Finds the price of a product in toman.
tool fn price_of(name: str) -> i64 fails needs { Db } {
    let p: Product? = Sql.first("SELECT name, price FROM products WHERE name = ?", [Text(name)])?
    let found = p ?? fail "there is no {name}"
    found.price
}

agent Seller { model: "gpt-5-mini", system: "You sell tea.", tools: [price_of], budget: 5000 }

route POST "/ask" (body: Question) -> str fails needs { Db, Ai } { Seller.run(body.text)? }
```

<div dir="rtl">

یک پایگاه داده، یک ایجنت هوش مصنوعی، ابزاری که اجازه‌اش را دارد، سقفی که از آن رد نمی‌شود، و یک نشانی وب. امضای تابع می‌گوید `/ask` به پایگاه داده و هوش مصنوعی دست می‌زند؛ در آزمون، هر کدام را با `provide` می‌شود عوض کرد.

## 𐏒𐏑 پیش از کاربر، خودش می‌پرسد

</div>

<p align="center"><img src="docs/assets/terminal.svg" alt="بررسی، حالت فراموش‌شده را پیدا می‌کند؛ آزمون، کوچک‌ترین ورودی خراب را؛ و ساخت، یک فایل می‌دهد" width="100%"></p>

<div dir="rtl">

| | |
|---|---|
| **حالت و خطای فراموش‌شده** | کامپایل نمی‌شود: هر `match` کامل است و هر خطا یا بالا می‌رود، یا رسیدگی می‌شود، یا جایگزین دارد |
| **حافظه** | بدون زباله‌روب و بدون نوشتن طول عمر؛ مقدارها مستقل‌اند و فوری آزاد می‌شوند |
| **اثرها** | `needs { Db, Http }` بخشی از امضای تابع است و کامپایلر آن را بررسی می‌کند |
| **عددها** | بی‌صدا عوض نمی‌شوند؛ عددی که جا نشود برنامه را نگه می‌دارد |
| **آزمون قاعده‌محور** | با صد ورودی اجرا می‌شود و کوچک‌ترین ورودی خراب را نشان می‌دهد |
| **دو موتور** | برنامه‌های تصادفی باید روی هر دو یک جواب، یک پیام و یک حافظه بدهند: تا امروز بیش از ۱۰۰ هزار |

## 𐏒𐏒 چقدر سریع است

</div>

<p align="center"><img src="docs/assets/speed.svg" alt="هشت آزمون کوچک به هزارم ثانیه برای زُروان، Rust و Node" width="100%"></p>

<div dir="rtl">

زُروان به طور میانگین (هندسی) **۰٫۷۶ برابر** زمان Rust لازم دارد و Node ۱٫۳۷ برابر. با احتیاط بخوانید: این‌ها برنامه‌های کوچک‌اند، بدون زمان شروع، روی یک کامپیوتر ویندوز. زُروان جایی می‌برد که حافظه و نقشه مهم است و در کار عددی خالص تا ۱٫۶ برابر کندتر است. بستن همین فاصله کار امروز ماست. خودتان اجرا کنید: `python bench/run.py`.

## 𐏒𐏒𐏑 داخلش چه هست

| | |
|---|---|
| **ایجنت و هوش مصنوعی** | ابزار، سقف توکن، گراف کاری که بعد از قطعی ادامه می‌دهد، پاسخ از سندهای شما با منبع، MCP ⁿ، صدا ⁿ، قالب OpenAI و Anthropic، و [لمورا](https://lemura.ir) به‌صورت پیش‌فرض |
| **وب** | مسیر، فرم، نشست، JWT، بارگذاری، هدر امن، سئو، پاسخ زنده و WebSocket ⁿ، ایمیل ⁿ، پرداخت با [هر درگاهی](examples/gateways) ⁿ |
| **داده** | SQLite، MySQL، Redis ⁿ، مهاجرت، صف کاری که چیزی گم نمی‌کند، CSV، JSON، YAML، TOML، XML، اکسل، Word ⁿ، پاورپوینت ⁿ، PDF ⁿ، Protobuf ⁿ، QR |
| **یادگیری و علم** | شبکهٔ عصبی، جنگل تصادفی، بوستینگ، خوشه‌بندی، ماتریس، فوریه، معادله، فرمول ⁿ، آمار، نمودار ⁿ |
| **صفحه و سه‌بعدی** | برنامه، بازی دوبعدی، فیزیک، مسیریابی، نویز، سطح، [three.js](https://threejs.org)، تصویر ⁿ |
| **هم‌زمانی** | ده‌ها هزار کار سبک ⁿ، کانال، `select`، مهلت، ناظر |
| **گردآوری** | خزندهٔ مؤدب برای چند سایت هم‌زمان ⁿ، و گرفتن هزاران تصویر یا فایل بدون تکراری ⁿ |
| **فارسی** | تاریخ شمسی، عدد به حروف، تومان، یکدست کردن متن، کد ملی، کارت و شبا |
| **اینترنت آزاد** | آرشیو اینترنت ⁿ، و عبور همهٔ اتصال‌ها از تور با یک تنظیم ⁿ |

ⁿ در نسخهٔ بعد؛ همین حالا روی شاخهٔ `main` هست. [فهرست کامل](docs/libraries.md) ۱۱۹ کتابخانهٔ معروف، صادقانه می‌گوید چه چیزی نیمه‌کاره است و چه نیست.

**بسته‌ها** ⁿ فضای نام خودشان را دارند و فقط اجازه‌هایی که شما بدهید. نسخهٔ تازه‌ای که ناگهان اینترنت بخواهد ساخته نمی‌شود، مگر با `--allow Http`.

## 𐏒𐏒𐏒 شروع کنید

</div>

```sh
# Linux
curl -L -o zurvan https://github.com/deveguru/zurvan/releases/latest/download/zurvan-linux-x64 && chmod +x zurvan
```
```powershell
# Windows
curl.exe -L -o zurvan.exe https://github.com/deveguru/zurvan/releases/latest/download/zurvan-windows-x64.exe
```
```sh
zurvan new hello
zurvan run hello
zurvan test hello
zurvan build hello -o hello-server --target linux
zurvan build game --target web -o out
zurvan deploy hello --to myhost
zurvan update
```

<div dir="rtl">

| ببینید | |
|---|---|
| [`examples/shop.zur`](examples/shop.zur) | سرویسی با پایگاه داده، جستجو و فروشندهٔ هوش مصنوعی |
| [`examples/learn.zur`](examples/learn.zur) | شبکهٔ عصبی و جنگلی که گل‌ها را از هم تشخیص می‌دهند |
| [`examples/todo`](examples/todo/main.zur) · [`pong`](examples/pong/main.zur) · [`orbit`](examples/orbit/main.zur) | یک برنامه، یک بازی و یک صحنهٔ سه‌بعدی |
| [`examples/tour`](examples/tour) | چهارده نمونهٔ کارگاه |

## 𐏒𐏒𐏒𐏑 الان کجاست

> [!WARNING]
> زُروان جوان است. زبان ممکن است هنوز عوض شود، کسی از بیرون امنیتش را بررسی نکرده و برای فروشگاه مشتری زود است.

**هنوز نیست:** PostgreSQL، کد ماشین برای ARM (آنجا موتور مرجعِ کندتر کار می‌کند)، سرور ویرایشگر، گوشی و مک. [نقشهٔ راه](docs/ROADMAP.md) می‌گوید چه چیزی کی می‌آید. هدف پشت این کار **Zurvan OS** است: اول برای سرور و بعد برای همه، بر پایهٔ همین زبان. تصویر اولیه [همین حالا بوت می‌شود](os).

یک سایت کامل: `zurvan new shop --with shop,blog,assistant --lang fa`. روی سرور لینوکس: `zurvan service add shop` و برای دامنه با https: `zurvan service online shop example.com --agree`. هر دو روی `main` هستند و با نسخهٔ بعد می‌آیند.

**کاملاً بازمتن** با مجوز [MIT یا Apache 2.0](LICENSE.md)، هر کدام را که خواستید. [CONTRIBUTING.md](CONTRIBUTING.md) می‌گوید از کجا شروع کنید و کامپایلر چطور ساخته می‌شود. مشکل امنیتی را [از این راه](SECURITY.md) بگویید.

</div>

<p align="center"><img src="docs/assets/wall.svg" alt="" width="100%"></p>
<p align="center">ساختهٔ <b>Guru DragonBlood</b> · <a href="https://zurvan.guru/fa">zurvan.guru</a><br><i>زُروان نام کهن ایرانیِ زمان بی‌کران است.</i></p>
