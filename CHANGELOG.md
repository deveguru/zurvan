# What is new

## Next

- **A new mark:** the hourglass of Zurvan with two golden arrows that point outwards, for a language that grows. It is in the head of the site, the icon of the tab and of `.zur` files in VS Code, the pictures shown when the site is shared, and the icon for tools that tell what a site is made with.

## 0.7.0 — 30 December 2026

Tensors that learn and the graphics card, the files of data sets and the tokens of big models, npm, the whole browser tested in Chrome, and the second part of the control panel.

Programs built with 0.6.0 keep running.

- **The graphics card of NVIDIA without its toolkit:** `Gpu.find()` and `Tensor.matmul_gpu` talk to the driver itself (nvcuda.dll on Windows, libcuda.so.1 on Linux) and give it a kernel written in PTX, matrices in tiles of 16×16 in the shared memory of the card, in 32 bits. On an RTX 3060: 2048×2048 in 48 ms with the copies, the processor 281 ms. Without a card it fails with the reason, nothing else changes.
- **Files of data sets, and tokens of every big model:** `Parquet.read`, `read_columns`, `table`, `info` and `Parquet.write` with typed `Column`s: every encoding of a page (PLAIN, dictionaries, RLE, DELTA_BINARY_PACKED, DELTA_LENGTH_BYTE_ARRAY, DELTA_BYTE_ARRAY, BYTE_STREAM_SPLIT), pages 1 and 2, missing values, Snappy, gzip, LZ4 and Zstandard (written: Snappy, gzip, none); 250 checks against pyarrow both ways. `Warc.read`, `Warc.write`, `WarcRecord.http` for Common Crawl (177 checks against warcio). `WebDataset.read` and `write` for tar shards. `SentencePiece.read` takes `tokenizer.model` (Unigram and BPE, the NFKC rules inside the model, bytes for unknown letters, user defined pieces): 116 checks against the sentencepiece library. `Bpe.tiktoken(file, name)` for r50k, p50k, cl100k and o200k: 79 708 tokens the same as tiktoken. `Bytes.gunzip` reads files of many gzip members.
- **Tensors and slopes:** `Tensor` computes now: any shape, broadcasting as numpy, `matmul` of one or many matrices on every core (in an optimised build about 80 % of numpy with OpenBLAS at 512 and 1024), axes, softmax, layer norm, GELU, rows of an embedding. `Grad` remembers the steps and gives the slope of every value (`back`, `of`), with cross entropy and squared error; `Adam` (and AdamW with `decay`). The same in the compiled program, the VM and a page. `tests/autodiff.py`: 30 checks against PyTorch in 64 bits, and a network trained with AdamW from the same weights, step by step; `tests/tensor.zur` against differences.
- **The web in a real Chrome:** `tests/browser.py` opens `tests/browser.zur` in Chrome or Edge without a window, with a made-up camera and microphone and WebGL/WebGPU drawn by the processor, and reads 26 checks: the camera and its picture, MediaRecorder, WebRTC data and video between two connections, a WebGPU shader, a VP8 frame of WebCodecs, WebGL 2, OfflineAudioContext, ECDSA signing, gzip streams, IndexedDB, workers and channels, locks, observers, Intl with the Persian calendar, WebAssembly; then lit, marked and three.js from `zurvan add npm:` in the same browser. The catalog counts a part of the web as ready when this test uses it (416 ready).
- **npm in a project:** `zurvan add npm:lodash` (also `npm:three@0.170`, `npm:@scope/name@^2`) takes a package and the packages it needs from registry.npmjs.org, checks each against its sha512 sum and keeps it in `node_modules`; `zurvan.json` remembers what was asked for and every version with its sum (`npm-lock`), `zurvan add npm:` brings them back, `zurvan remove npm:lit` takes away what nobody needs. `zurvan build --target web` takes only the files the libraries load (ES modules with every package name turned into a path, CommonJS packages made into one ES module), and `Js.library("lodash")` gives them in the page and in Node; `Js.try_library` with a mistake to catch. `tests/npm.py`: lodash, nanoid, marked and lit with its whole tree.
- **Models on this computer, tested with real ones:** `Llama.write` and the new `Llama.chat` (the chat template of the model, an instruction and a question) with SmolLM2-135M, `Whisper.hear` and the new `Whisper.srt` (subtitles with times) with Whisper tiny.en, on the processor only: `tests/models.py` (`--get` fetches the models, 180 MB). Mended: plain writing no longer falls into the chat mode of llama.cpp, `[end of text]` and `> EOF by user` are no part of an answer, and subtitles have the same line breaks on Windows.
- **Libraries held against the ones people know:** `tests/twins.py` gives Zurvan and PyYAML, lxml, configparser, jsonpath-ng, numpy, sympy, protobuf, PyJWT, libsodium, zoneinfo, rapidfuzz, grapheme, unidecode, openpyxl, python-docx, python-pptx and pypdf the same inputs: 115 checks, and CI installs them so that nothing is skipped. New: `Ini.parse` (sections, as configparser), `Data.find` (JSONPath with filters and slices), `Text.ratio`, `Text.ratio_sorted`, `Text.ratio_set`. Mended on the way: `&#x263A;` in XML and HTML, YAML 1.2 words (`True`, `0x1F`, `0o17`, `.inf`, `|+`, `...`), the line breaks that only indent XML, real lists in Word files, `Text.latin` letter for letter as unidecode in Latin, Cyrillic and Greek.
- **Every time zone of the world:** the IANA database (edition 2026e, 598 zones and their history, 37 KB packed) is inside the program; `Zone.offset`, `Zone.local`, `Zone.names()` and `Zone.version()` read it, also in a page. `python tools/scripts/timezones.py` takes a new edition.
- **A new look for sites made by `zurvan new`:** light, and dark where the device is dark; a header that stays at the top, cards, a first page with the way to what the site offers, forms and tables that look finished, the same on phones. All colours are variables, `COLOR` changes the main one.
- **Search engines from the first day:** `zurvan new NAME --url https://...` gives every page its canonical address, description, Open Graph, the facts of the site, robots.txt with the sitemap and a `/sitemap.xml`; management and sign-in pages are never listed.
- **The control panel, second part:** the files of a site (look, edit, upload, download, move, a bin before anything is gone), its database to look at with questions that can only read, its domains with https, and its settings, whose values are never shown again. All of it is done by a child process that has the rights of this one site and sees nothing but its folder, so neither a path nor a link leads out of it.
- **Backups by themselves:** `zurvan service daily` makes one of every site each night and keeps the last 14; the control panel turns it on. `zurvan service backup --all` does it now.
- `P { a: 1, ..f() }` takes any value after `..`, not only a name.
- Works at their time: `zurvan service plan shop daily 03:30 /works/clean` (also `every 15m`, `weekly fri 03:30`, `monthly 1 03:30`), `works`, `now`, `unplan`, and a page for them in the panel. The site knows by `req.scheduled()` that the server asked and not a visitor.
- `ZURVAN_LISTEN=unix:/run/name/name.sock`: a program listens on a socket in the file system, for its own user and group only.
- Faster: lists of a known length and small loops are written out, two decimal numbers in one register, two divisions or square roots at once, maps that look at eight places together, texts from pieces straight into their place, counting in a map with one look, lists that grow without going to memory for every element.
- **The whole browser:** `Js` reaches everything a page can do with the names of MDN, and hands functions of the program to the browser as callbacks. `Web.*` is the same with types: 2123 kinds and 15207 functions made from the official definitions of W3C and WHATWG (`@webref/idl`), from WebRTC and WebGPU to WebCodecs, WebXR and WebAuthn. A wrong name is found before the program runs, with the right one beside it; a program takes in only what it names.
- **Data for models:** `Corpus` cleans text, applies quality rules in the spirit of Gopher and C4, finds the language, hides mail addresses, telephone and card numbers, IBANs, national codes and IP addresses, and writes JSONL in shards. `MinHash` finds near copies. `Bpe` learns, reads and writes byte-level BPE tokenizers and gives exactly the tokens of the `tokenizers` library (`tests/tokens.py` checks it both ways).
- **Search engines:** `Seo.page` writes every tag that Google, Bing and apps read (canonical address, robots, description, keywords, Open Graph with locale and picture text, the cards of X, every language with `x-default`, times of articles). schema.org by `Seo.website`, `organization`, `person`, `article`, `product`, `software`, `breadcrumbs`, `faq` and `Seo.thing` for any other. `Seo.check` reviews a finished page rule by rule (title, description, one h1, order of headings, pictures without alt, links without words, noindex, broken JSON-LD). `Site.page` gives every picture without `alt` one from its file name. `Sitemap.pages` with days and languages. zurvan.guru uses all of it and is named the Persian Programming Language.
- **Open engines:** `zurvan engine list | add | update | where` takes Blender, ffmpeg, Godot, llama.cpp, whisper.cpp, pandoc and three.js from their makers, checks the sums they publish, keeps them outside of projects and brings them up to date; the new version is used only after it started. `Blender` makes glTF, OBJ, FBX, STL, USD and pictures from files and from the `Scene3` of a game, and runs Python inside Blender; `Godot`, `Pandoc`, `Llama`, `Whisper` and `Office` (LibreOffice) do the same for their engines, and `--target web` brings three.js along.
- **New libraries with their standards as tests:** `Float` (the bits of numbers, rounding to 32 and 16 bits as IEEE 754 does), `MsgPack`, `Cbor` (RFC 8949), `Tar`, `Safetensors` (the same as the library of Hugging Face, both ways), `Fraction`, `Units`, `Humanize`, `Bloom`, `SimHash`, `UserAgent`, `Keywords`, `Readability`, `Emoji`, `Hijri`, `Ical` (RFC 5545), `VCard`, `Holidays.iran`, `Persian.number`, `English`, `Ansi`, `Text.latin`, `IndexNow`, `Barcode` (EAN-13), `Unigram` (the tokens of SentencePiece models, the same as `tokenizers`), `Highlight`, `Spell`, `Persian.stem`, `Text.graphemes`, `Access`, `Zone`, `Svg.small`, `Exif` (checked with Pillow, both byte orders) and `Mqtt`. `f64.abs()` and `i64.abs()`.
- **1021 libraries in one list:** `tools/scripts/catalog.py` makes it from the code: 162 libraries of Zurvan, 314 parts of the browser and 545 well-known libraries with what Zurvan has for each; 285 of them ready.
- MySQL: a connection that the server closed because nobody used it is opened again without anybody noticing. Before, a program that stays in memory on a shared host answered with errors after a quiet while.
- `HEAD` is answered like `GET`, without the body; it was "not found" before.
- `Migrate.run` in two copies of a program that start at the same moment: the second one goes on instead of stopping.
- The language stays open source; Zurvan OS and products built with Zurvan are projects of their own.

## 0.6.0 — 29 December 2026

Four runtimes instead of one, services of a server with https, a control panel, whole sites from pieces, packages, and a long list of libraries.

Programs built with an older version keep running. Build them again to get the smaller size.

- **Packages.** `zurvan add ali/shop` brings code of other people; it is used as `Shop.price(...)`. Only what is `pub` can be seen, and a `closed struct` is made and opened only by its package. A package touches files, the network or a model only when the project allows it by name (`--allow Http`), and a new version that wants more is refused. The content has a fingerprint; one changed byte stops the build. `zurvan pack` makes a package.
- **New in the library:** `Redis`, `Mail.send`, `Mcp` (a server for tools, and calling one), `Crawl`, `Gateway`, `Chart`, `Picture`, `Sym`, `Proto`, `Word`, `Metrics`, `Archive`, speech with `OpenAi.hear` and `OpenAi.speak`, and `Stream` for protocols of your own.
- **Payments with any gateway:** `Gateway` knows only what all of them share; each one is a description in JSON (`examples/gateways`), so no company is part of the language.
- **Office files:** `Slides` writes and reads PowerPoint, `Pdf.write` makes PDF with your font and with joined Persian letters, `Pdf.text` reads the text of a PDF.
- **Gathering:** `Crawl.sites` reads many sites at once, `Page.pictures` finds the pictures, `Fetch.files` gets thousands of files, each content once, and goes on where it stopped.
- **Words of a model as they come:** `Ai.live`, `Ai.ask_live`, and `.live(...)` of every agent, also while it uses tools.
- **A package can be allowed a service only in part:** `--allow Http:api.example.com,Fs:data`. It cannot follow a redirect to another host, hand the limit off to a task, or leave the folder.
- **A whole site from pieces:** `zurvan new shop --with shop,blog,assistant --lang fa` writes ordinary Zurvan code with its tests: people, blog, shop, contact form, searchable texts, an AI assistant. `zurvan with NAME` adds a piece later and never touches your files.
- **Programs as services of a Linux server:** `zurvan service add`, `list`, `log`, `backup`, `restore`, `remove`, `address`. Every site runs under a user of its own without any rights; a new version that does not answer is taken back.
- **Sites say what they are made with:** `X-Powered-By: Zurvan` and a `generator` in the page, without the version. `docs/detect` holds the fingerprint for Wappalyzer and similar tools.
- **Glasses:** `Three.run_xr` shows a scene in virtual reality or in the visitor's own room (WebXR), with head, controllers and bare hands; everybody else sees the ordinary picture. Models play their movements (`play`), and sounds stand somewhere in space. `examples/room` is a small one.
- **Block chains:** keys, recovery words, addresses, transactions and contracts for Bitcoin, Ethereum and its relatives, and Solana, tested with the examples of the standards. No network is built in, and nobody outside has reviewed it.
- **A domain with https by itself:** `zurvan service online shop example.com --agree` opens the ports 80 and 443, gets a certificate from Let's Encrypt (or another ACME authority), renews it, and hands every request to its site, WebSockets included. A web server that is there already is left alone.
- Backups and going back to one never touch the files of a site as root: a child process gives root away first and sees nothing but the folder of that site.
- **Installing with one line** on Linux: `curl -fsSL https://zurvan.guru/install.sh | sh`. The signature of the release is checked first.
- **A control panel, first part:** `zurvan panel` installs it on a Linux server: load, sites, logs, backups and going back to one. It is written in Zurvan and has no rights of its own; a small helper does a closed list of works by name and writes down each one. Signing in needs the six digits of an authenticator app (`Totp` in the library).
- `Tcp.open("unix:/run/x.sock", ...)` opens a door on the same computer.
- **`zurvan hardware`** looks at the computer and says what Zurvan makes of it, with the reason for every decision. Services get their limits from it.
- **Every program gets the smallest runtime that is enough for it.** The compiler carries four and chooses by itself. A program for Linux that computes and prints is 90 KB and needs 280 KB of memory (before: 14.7 MB and 16 MB). It talks to Linux directly and needs no library at all, not even libc. With files, tasks and JSON it is 1.3 MB; the network and databases bring the full one.
- Loops over lists of numbers work on eight at once where the processor can (AVX, found out at the start): twice as fast for matrices, with the same results to the last digit.
- `(0).until(n).map(f)` makes no list of numbers in between; memory for small programs no longer comes in pieces of 2 MB.
- **Packages straight from GitHub:** `zurvan add github:owner/repo@tag`, fixed to one commit. `GitHub` in the library searches and reads open source projects.
- **`zurvan mcp`:** the compiler as a tool server for coding agents: look things up, check, test.
- **Any service from a description:** `Connector`, with 21 descriptions in `examples/services`: SMS, shops, models, messengers. A fifth payment gateway, Aqaye Pardakht.
- **`TestDb`:** an empty database in memory for tests.
- **Open source** under MIT or Apache 2.0, with a page for people who want to take part.
- Many writers of one SQLite file now stand in line instead of getting an error on a slow disk.
- `Http` can send and receive files. `ZURVAN_PROXY=socks5h://127.0.0.1:9050` sends every request of `Http` and `Tcp` through Tor, names too; without the proxy nothing goes out.
- A program's own type or service always wins over a library function with the same name.

- **Light tasks.** A task no longer takes a thread. Tens of thousands can wait at the same time, a long calculation makes room for others, and a call without any loop can be stopped too. `ZURVAN_CORES` and `ZURVAN_THREADS` set the limits.
- **Answers that go on.** `Response.events` (server-sent events), `Response.live` (text piece by piece) and `Response.socket` (WebSocket). All of them are channels, so `Channel.select` waits for a visitor and for anything else at once. `Topic.join` and `Topic.send` reach everybody in a room. Sockets refuse pages of other sites.
- **The compiler runs inside a web page** (`crates/play`, 0.5 MB packed): every sample on [zurvan.guru](https://zurvan.guru) can be changed and run there, without a server.
- In a page, `List.par_map` works (one after the other) and routes can be tested; what needs a computer says so.
- Memory pages are cut from larger pieces: the `trees` benchmark went from 277 to 242 ms, the others stayed the same.

## 0.5.2 — 29 December 2026

- `zurvan build` and `zurvan deploy` stopped with an internal error for every project that has tests. Fixed, and now checked with a new project from `zurvan new` to the finished file.
- A failing test really shows the smallest input: mistakes at every 25th number, for example, were reported with a much larger one.
- `zurvan deploy` also puts the folder `static` on the host, only what changed, and accepts a web folder that holds nothing but the host's own files. Sites with https send visitors of the plain address there.

## 0.5.1 — 28 December 2026

- `zurvan test --both` could crash at the very end, after all results, when a test had given up a task: the program was freed while that task still looked at it. This is the first published build of 0.5.

## 0.5.0 — 28 December 2026

**Zurvan has its own compiler.** Cranelift is gone. The optimizer, the x86-64 code generator and the WebAssembly generator are our own, and built programs carry finished machine code.

- Faster: eight small tests need 0.76 times the time of Rust on average, and up to 1.6 times where only numbers count; the front page says how to read that.
- `zurvan build --target web`: apps (`App`), flat games (`Stage`) and scenes in space (`Three`) in the browser.
- `zurvan show FILE FUNCTION` prints what the compiler makes of a function.
- New libraries: neural networks, forests and other learning; Fourier, roots, minimum, differential equations, distributions and hypothesis tests; YAML, TOML, XML, zip, Excel, QR codes; pages, forms, uploads, static files, safe headers, languages, SEO, migrations, a job queue; 2D physics, path finding, noise, meshes.
- Web: answers and uploads may be any data, not only text; a route can end with `{path...}`.
- `Secret.close` and `Secret.open` hide data with AES-256-GCM.
- Programs built with an older version keep running; build them again to get the new speed.

## 0.4.0 — 28 December 2026

- A small core without an operating system, with compact lists: a `List<u8>` takes one byte for each element.
- Ranges in patterns, wrapping arithmetic, faster and safer maps.
- Tested with the real Lemura.

## 0.3.0 — 28 December 2026

- Signed updates: `zurvan update` accepts only files from a list signed with a key that is not on GitHub.
- Endless loops can be cancelled.
