# Zurvan (زُروان)

زبان برنامه‌نویسی برای ایجنت‌ها، هوش مصنوعی و وب. سازنده: **Guru DragonBlood**، <https://zurvan.guru>

نسخهٔ 0.4.0 است: کار می‌کند و آزمون دارد، ولی هنوز آزمایشی است و برای سایت مشتری زود است.

*Zurvan is an experimental programming language for agents, AI and the web: values without references, effects in the signature, property tests, agents, routes and SQL in the language, and one static program file that even runs on old shared hosting. Guide in English: [docs/guide.md](docs/guide.md).*

## شروع

```
dist\zurvan.exe new hello
dist\zurvan.exe run hello
dist\zurvan.exe test hello
dist\zurvan.exe build hello -o hello-linux --target linux
dist\zurvan.exe deploy hello --to myhost
dist\zurvan.exe update
```

## کجا چیست

| مسیر | محتوا |
|---|---|
| `TECHNICAL_SPEC.md` | سند فنی، نقشهٔ راه و وضعیت دقیق |
| `docs/guide.md` | راهنمای یک‌صفحه‌ای زبان، برای آدم و ایجنت |
| `docs/libraries.md` | بیش از ۱۰۰ کتابخانهٔ معروف دنیا و جواب زُروان |
| `examples/` | نمونه‌ها؛ `shop.zur` یک سرویس کامل است |
| `crates/core/` | هستهٔ کوچک زمان اجرا، بدون نیاز به سیستم‌عامل |
| `crates/zurvan/` | خود زبان (Rust) و کتابخانهٔ پایه (`prelude.zur`) |
| `tests/run.py` | همهٔ آزمون‌ها؛ `tests/fuzz.py` مقایسهٔ دو موتور با برنامهٔ تصادفی |
| `bench/` | مقایسهٔ سرعت |
| `editors/vscode/` | افزونهٔ VS Code |
| `dist/` | فایل نهایی ویندوز و لینوکس |
| `os/` | اولین تصویر Zurvan OS؛ `python os/build.py test` آن را در کامپیوتر مجازی بالا می‌آورد |
| `tools/` | ابزارها؛ کار سنگین فقط با `tools/scripts/zrun.py` |

آزمون سریع: `bash tools/scripts/dev.sh`، ساخت نهایی: `bash tools/scripts/release.sh`.
