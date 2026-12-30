# Zurvan in one page

For people and for coding agents. Every block below is checked by `tests/guide.py`.

## Run

`zurvan new shop`, `zurvan run`, `zurvan check --json`, `zurvan test`, `zurvan build -o shop --target linux`. `zurvan show FILE FUNCTION` prints what the compiler makes of a function.
`zurvan guide lists` shows the parts of this page about a word. All `.zur` files of a folder are one program; there are no imports. A new line ends a statement.

## Basics

```zur
struct User { name: str, age: u8 }
enum Plan { Free, Paid(i64) }
const MAX: i64 = 60 * 60

fn price(p: Plan) -> i64 { match p { Free => 0, Paid(n) => n } }
fn User.greet(self) -> str { "Hello, {self.name}!" }
fn User.birthday(mut self) { self.age += 1 }

fn main() {
    let fixed = 1
    var u = User { name: "Sara", age: 30 }
    u.birthday()
    print("{u.greet()} {u.age + 1} {fixed} {price(Paid(5))} {MAX}")
    var seen: Map<str, List<i64>> = [:]
    seen["a"] = [1, 2]
    for i in 0..3 { seen["a"].push(i) }
    for k in seen.keys() { print("{k}: {seen[k]}") }
    print([3, 1, 2].filter(|x| x > 1).map(|x| x * 2).sorted())
}
```

- Types: `i8 i16 i32 i64 u8 u16 u32 u64 f64 bool str List<T> Map<K, V> T? fn(A) -> B`. Convert with `u8(x)`, `f64(x)`, `str(x)`; a number that does not fit stops the program, it never changes silently.
- Cases can be ranges, and the compiler knows when every number has a place: `match n { ..0 => "below", 0 => "zero", 1..=9 => "digit", 10.. => "more" }`. Several values: `1 | 5 => ...`.
- Hashes and codes use `wrap_add wrap_sub wrap_mul bit_and bit_or bit_xor wrap_shift_left wrap_shift_right`: one machine instruction each, and visible in the code.
- A `List<u8>` takes one byte for each element. `List.filled(1000, 0)` and `list.reserve(1000)` save moving it while it grows.
- Values are independent: after `let b = a`, changing `a` never changes `b`. No references, no lifetimes, no garbage collector.
- `let` is fixed, `var` can change. A parameter that the function changes is `mut`, and the caller writes `mut` too: `grow(mut list)`.
- In text, `{expr}` is filled in; a real brace is `\{`. Raw text: `r"..."`, `r#"..."#`.

## Missing values and errors

```zur
fn half(n: i64) -> i64 fails { if n % 2 != 0 { fail "{n} is odd" } n / 2 }
fn quarter(n: i64) -> i64 fails { half(half(n)?)? }
fn main() {
    let a = quarter(12) ?? 0
    let b = quarter(6) catch e { print(e); -1 }
    let first: i64? = [7, 8].first()
    if let Some(x) = first { print("{a} {b} {x}") }
}
```

`?` passes an error up, `??` gives a default, `catch e { }` handles it. An ignored error does not compile. Own error types: `fails MyError`.

## Services and tests

A function says what it touches: `needs { Fs }`. Built in: `Fs Clock Random Env Console Http Db Ai`. `provide` replaces a service.

```zur
fn page_size() -> i64 needs { Fs } { (Fs.read("size.txt") ?? "").trim().to_i64() ?? 25 }
test "size from a file" {
    provide Fs { read: |_| "50\n" } { assert page_size() == 50 }
}
test "every row has a page" (rows: i64 in 0..10000) {
    let pages = div_ceil(rows, 25)
    assert pages * 25 >= rows && (pages - 1) * 25 < rows
}
```

A test with parameters runs with 100 generated inputs and reports the smallest one that fails. Write rules from both sides: a silly solution must fail too.

## Agents

```zur
/// Finds the price of a product in toman.
tool fn price_of(name: str) -> i64 fails { if name == "tea" { 120000 } else { fail "no product {name}" } }
agent Seller { model: "gpt-5-mini", system: "You sell tea.", tools: [price_of], budget: 5000 }
fn main() fails { print(Seller.run("How much is tea?")?) }
```

The line above a tool is what the model reads. Every agent has a `budget` in tokens. The default AI is Lemura (`LEMURA_API_KEY`). In tests: `provide Ai { chat: |request| ... }`. `ZURVAN_RECORD=file` keeps the calls, `ZURVAN_REPLAY=file` repeats them for free.

## Web and data

```zur
struct Note { id: i64, text: str }
struct NewNote { text: str }
route GET "/notes" () -> List<Note> fails needs { Db } { Sql.all("SELECT id, text FROM notes", [])? }
route POST "/notes" (body: NewNote) -> str fails needs { Db } { Sql.exec("INSERT INTO notes(text) VALUES(?)", [Text(body.text)])?; "ok" }
fn main() fails {
    Sql.exec("CREATE TABLE IF NOT EXISTS notes(id INTEGER PRIMARY KEY, text TEXT)", [])?
    serve(8080, app)?
}
```

Values from the path and the query are parameters by name; JSON goes into `body`. Always pass values with `?`, never inside the SQL text. `Html { text: "...{x.escape()}" }` is a page. `Docs.add(source, text)` and `Docs.search(question, 5)` search documents and name the source. The database file is `ZURVAN_DB`. The same program also works as a CGI program.

The database is SQLite (a file) or MySQL (`mysql://user:password@host/name`), from `ZURVAN_DB`. `Sql.transaction(|| { ... })` keeps all or nothing.

A whole site: `zurvan new shop --with shop,blog --lang en` (pieces: users, blog, shop, form, docs, assistant; `zurvan with NAME` adds one). Its look is light, and dark where the device is dark; every colour is a variable at the top of `look()` in main.zur, and `COLOR` changes the colour of buttons and links. With `--url https://shop.example` (or `ADDRESS` in main.zur later) every page carries what search engines read: canonical address, description, Open Graph, the facts of the site and a sitemap; management pages are never listed. On a Linux server `zurvan service add shop` keeps it running, `zurvan service online shop example.com --agree` gives it its domain with https, and `zurvan panel` installs a control panel.

A test with a database: `let m = TestDb.new()` and then `provide Db { run: |s, a| m.run(s, a), change: |s, a| m.change(s, a), kind: || "sqlite" } { ... }`.

Other services: `Connector.read(json)?.call("code", ["to": phone, "code": code], ["key": key])?`; descriptions are in `examples/services`, those of payment gateways (`Gateway`) in `examples/gateways`.

Every answer says `X-Powered-By: Zurvan`, and pages made with `Site` have a `generator`, so that tools like Wappalyzer can tell what a site is made with. Set `r.headers["x-powered-by"]` yourself to change it, or to "" to take it away.

## At the same time

```zur
fn main() fails needs { Clock } {
    let squares = (1).until(9).par_map(0, |x| x * x)
    let task = spawn(|| squares.sum())
    let results: Channel<i64> = channel(10)
    let worker = spawn(|| { for i in 0..3 { let _ = results.send(i) }; results.close() })
    while let Some(x) = results.receive() { print(x) }
    worker.wait()?
    print("{task.wait()?} {race([|| "a", || { Clock.sleep_ms(1000); "b" }])} {within(100, || 7) ?? 0}")
}
```

Tasks share nothing; values are copied in and out. `Channel.select([a, b])` takes the next value of either. `supervise(5, || work())` starts work again after a mistake.

## Answers that go on

```zur
route GET "/clock" () -> Response needs { Clock } {
    Response.events(|to| { while to.send("{Clock.now_ms()}") { Clock.sleep_ms(1000) } })
}
route GET "/room" (req: Request) -> Response {
    Response.socket(req, |s| {
        let room = Topic.join("room")
        while let Some(p) = Channel.select([s.inbox, room]) {
            if p.index == 0 { let _ = Topic.send("room", p.value) } else { let _ = s.send(p.value) }
        }
    })
}
fn main() fails { serve(8080, app)? }
```

The page reads the first with `new EventSource("/clock")` and talks to the second with `new WebSocket(...)`. When the visitor leaves, `send` gives `false`, `inbox` closes, and the work has ten seconds to end. Shared hosting has no WebSocket; use events there.

## Packages

`zurvan add https://example.com/shop.zpack`, or a folder, or a name from the signed list. Its names are used as `Shop.price(...)`, `Shop.Item { ... }` and `Shop.Size.Large(3)`. `zurvan packages` shows what each one may touch.

To write one, put `{"name": "ali/shop", "version": "1.0.0"}` into `zurvan.json` and `pub` before what others may use; `zurvan pack` makes the file. A `pub closed struct Money { amount: i64 }` can be held by everybody but only made and opened by the package. What needs `Http`, `Fs`, `Db` or another service must be allowed: `zurvan add ali/shop --allow Http`, or only a part of it: `--allow Http:api.example.com,Fs:data`.

## Shared hosting

`zurvan deploy shop --to myhost` puts a program on a cPanel host without a terminal. The account is in `~/.zurvan/hosts.json`:

```json
{ "myhost": { "server": "example.com", "user": "me", "token": "...", "folder": "public_html/shop", "url": "https://example.com/shop/", "env": { "ZURVAN_DB": "mysql://..." } } }
```

## Pages, forms and files

`El` builds a page and makes every text safe. `Form` shows the questions and checks the answers with the same rules.

```zur
fn sign_up() -> Form { Form { fields: [Field.of("name", "Name", "text"), Field.of("age", "Age", "number").from(18.0).to(120.0)] } }
fn page(body: List<El>) -> Html { Site.of("en", "Sign up").page(body) }
route GET "/" () -> Html { page([El.of("h1").say("Hello"), sign_up().show("/", "Send", "", [:], [:])]) }
route POST "/" (req: Request) -> Html {
    let bad = sign_up().check(req.form())
    page(if bad.is_empty() { [El.of("p").say("Welcome!")] } else { [sign_up().show("/", "Send", "", req.form(), bad)] })
}
route GET "/static/{path...}" (req: Request, path: str) -> Response needs { Fs } { Site.file(req, "static", path) }
route POST "/photo" (req: Request) -> str fails { let sent = req.sent()?; "{sent.files.len()} file(s)" }
```

`Seo.page(SeoPage.of(title, about, url))` gives a page every tag search engines read, `Seo.software`, `Seo.article` and the others its facts of schema.org, and `Seo.check(html)` says what a page still lacks; `Site.page` gives every picture without `alt` one. `Csrf` protects forms, `Response.guard` sets safe headers, `Migrate.run` brings the database to its newest form, `Jobs` keeps work that must not get lost.

## In the browser

`zurvan build app --target web -o out` makes a page: the program runs in the browser as WebAssembly. State goes in, a new state comes out; both functions are plain, so tests need no browser.

```zur
fn view(n: i64) -> El { El.of("p").say("{n} ").add(El.of("button").on("click", "more").say("+")) }
fn change(n: i64, e: Event) -> i64 { if e.id == "more" { n + 1 } else { n } }
fn main() { App.run(0, view, change) }
test "one more" { assert change(1, Event { kind: "click", id: "more", value: "", key: "", x: 0.0, y: 0.0 }) == 2 }
```

Everything else of the browser is there in two ways. `Js` takes the names of MDN as they are, and a function written in place becomes a callback. `Web.*` is the same with types, from the official definitions: a wrong name or type is found before the program runs.

```zur
fn view(n: i64) -> El { El.of("p").say("{n}") }
fn change(n: i64, e: Event) -> i64 {
    let web = Js.window()
    if e.kind == "click" { web.navigator.clipboard.writeText("{n}") }
    let u = Web.URL.new("https://zurvan.guru/fa?n=1")
    n + ((u.searchParams().get("n") ?? "0").to_i64() ?? 0)
}
fn main() { App.run(0, view, change) }
```

Libraries of npm: `zurvan add npm:marked` keeps the package and what it needs in `node_modules`, each checked against its sum, and `zurvan build --target web` takes into the page only the files it loads; then `Js.library("marked").marked.parse(text)` (CommonJS packages too, as one ES module). `zurvan add npm:` brings everything in `zurvan.json` back on another computer.

`Browser` keeps values, fetches addresses, sets timers and plays tones. `Stage.run(start, step, draw)` is a flat game, `Three.run(start, meshes, step, scene)` one in space. Open the folder through a web server, not as a file.

## Open engines

`zurvan engine add blender` takes an engine from its makers, checks its sum and keeps it in `~/.zurvan/engines`; `zurvan engine update` brings the newest and switches over only after it started. Also there: ffmpeg, Godot, llama.cpp, whisper.cpp, pandoc and three.js; `zurvan engine add NAME --from PATH` takes one that is already installed.

Models on this computer, on the processor unless `gpu_layers` says otherwise: `Llama.write(model, "The capital of France is", LlamaPlan.of(8))` goes on from a text, `Llama.chat(model, "Answer in one sentence.", question, plan)` answers with the chat template inside the GGUF file, the same `seed` gives the same text; `Whisper.hear(model, "talk.wav", "fa")` writes what is said in a 16 kHz WAV file and `Whisper.srt` gives subtitles with their times.

```zur
fn main() fails needs { Process, Env, Fs } {
    Blender.convert("chair.fbx", "chair.glb")?
    Blender.render("chair.glb", "chair.png", RenderPlan.of(800, 600))?
    print(Pandoc.text("# Hello", "markdown", "html")?)
    print(Godot.version()?)
}
```

`Blender.scene` turns the `Scene3` of a game into a Blender file, a model or a picture. `Process.run("engine:NAME", ...)` runs any engine that was chosen with `zurvan engine`.

## Data for models

```zur
fn main() {
    let pages = ["<p>Hello, world. This is   a page.</p>", "Hello, world. This is a page.", "Something else entirely, with other words in it."]
    let clean = pages.map(|p| Corpus.clean(p))
    let kept = MinHash.keep(clean, 0.8)
    print("{kept} {Corpus.language(clean[2]).code} {Corpus.private("call 09121234567")}")
    let t = Bpe.learn(clean, 300, ["<|end|>"])
    print(t.decode(t.encode("Hello<|end|>")))
}
```

`Corpus.quality` applies rules in the spirit of Gopher and C4, `Corpus.shards` writes JSONL files. `Bpe.read` takes the `tokenizer.json` of a model and gives the same tokens as the `tokenizers` library.

The files of data sets are read and written as the libraries of Python do it, and their tests compare both ways:

```zur
fn main() fails {
    let cols = [Column.texts("text", ["سکوت", "بیداری"]), Column.ints("n", [1, 2])]
    let back = Parquet.read(Parquet.write(cols, "snappy")?)?
    let page = Warc.record("response", "https://zurvan.guru", "2026-12-30T10:00:00Z", "application/http; msgtype=response", Bytes.of("HTTP/1.1 200 OK\r\n\r\nhi"))
    let shard = WebDataset.write([Sample { key: "a/1", parts: ["txt": Bytes.of("hi")] }], false)?
    print("{back[0].text(1)} {Warc.read(Warc.write([page], true))?.len()} {WebDataset.read(shard)?.len()}")
}
```

`Parquet` (Arrow, pandas, Spark, Hugging Face: Snappy, gzip, LZ4, Zstandard, every encoding of a page), `Warc` (Common Crawl, gzip by record), `WebDataset` (tar shards), `SentencePiece.read` (the `tokenizer.model` of Llama 2, Mistral, T5, Gemma) and `Bpe.tiktoken(file, "o200k_base")` (the tokens of OpenAI) give what pyarrow, warcio, webdataset, sentencepiece and tiktoken give.

## Data and learning

```zur
fn main() {
    var rng = Rng.of(1)
    let x = (0).until(100).map(|i| [f64(i % 10), f64(i / 10)])
    let y = x.map(|r| if r[0] + r[1] > 9.0 { 1.0 } else { 0.0 })
    let s = Ml.split(x, y, 0.2, mut rng)
    let tree = Tree.learn(s.train_x, s.train_y, TreePlan { classes: 2, depth: 6, smallest: 1, features: 0 }, mut rng)
    print(Judge.accuracy(s.test_y, s.test_x.map(|r| tree.guess(r))) > 0.6)
    print(Solve.root(|v| v * v - 2.0, 0.0, 2.0) ?? 0.0)
}
```

`Rng` repeats: the same start gives the same numbers on every computer.

Tensors of any shape broadcast as in numpy; `Grad` remembers the steps and gives every slope, as PyTorch does (`tests/autodiff.py` compares them in 64 bits):

```zur
fn main() {
    let x = Tensor.grid([[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]])
    var ws = [Tensor.random([2, 8], 1, 1.0), Tensor.zeros([8]), Tensor.random([8, 2], 2, 1.0), Tensor.zeros([2])]
    var opt = Adam.of(0.05)
    for step in 0..300 {
        var g = Grad.new()
        var p: List<Node> = []
        for w in ws { p.push(g.leaf(w)) }
        let h = g.relu(g.add(g.matmul(g.leaf(x), p[0]), p[1]))
        let loss = g.cross_entropy(g.add(g.matmul(h, p[2]), p[3]), [0, 1, 1, 0])
        let s = g.back(loss)
        ws = opt.step(ws, p.map(|n| s.of(n)))
    }
    print(ws[0].shape)
}
```

Name a step with `let` before `g.back` takes it. Matrices are multiplied on every core; the weights go to `Safetensors.write`.


On a machine with an NVIDIA card, `Tensor.matmul_gpu` multiplies on the card (32 bits), through its driver alone: no CUDA toolkit to install. `Gpu.find()` says which card is there, or why there is none.

## Libraries

No installation: `Csv Html Markdown Template Text Regex Table Stats Matrix Vector Decimal Math Geo Date DateTime Jalali Cron Set Queue Heap Graph Cache Jwt Session Limit Password Hash Bytes Check Feed Sitemap Page Uuid Url Args Settings Log Retry Version Media Wav Persian OpenAi Anthropic Rag Flow Rng Complex Fft Solve Curve Poly Dist Hypothesis Ml Judge Scale Linear Logistic Knn KMeans Tree Forest Boost Net Bayes Pca Data Yaml Toml Ini Xml Zone Zip Xlsx Qr El Css Form Site Csrf Upload Seo Lang Pwa Migrate Jobs Mail Vec2 Vec3 Turn World Grid Noise Ease Mesh App Browser Stage Three`. See [libraries.md](libraries.md) and the sources in `crates/zurvan/src/lib/`.

They give the answers of the libraries people know, and `tests/twins.py` holds them against those libraries on the same inputs: YAML 1.2 as PyYAML reads it, XML as lxml, `Ini.parse` as configparser, `data.find("$..book[?(@.price < 15)].title")` as jsonpath-ng, `Matrix` as numpy, `Sym` as sympy, `Proto` byte for byte as protobuf, `Jwt` with PyJWT, `EdKey` with libsodium, `Zone.offset` as zoneinfo (all 598 zones of the IANA database and their history are inside the program), `Text.ratio`, `ratio_sorted` and `ratio_set` as rapidfuzz, `Text.graphemes` as grapheme, `Text.latin` as unidecode, and Excel, Word, PowerPoint and PDF files that openpyxl, python-docx, python-pptx and pypdf open, and the other way round.
