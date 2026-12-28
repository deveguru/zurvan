# Zurvan in one page

For people and for coding agents. Every block below is checked by `tests/guide.py`.

## Run

`zurvan new shop`, `zurvan run`, `zurvan check --json`, `zurvan test`, `zurvan build -o shop --target linux`.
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

## Shared hosting

`zurvan deploy shop --to myhost` puts a program on a cPanel host without a terminal. The account is in `~/.zurvan/hosts.json`:

```json
{ "myhost": { "server": "example.com", "user": "me", "token": "...", "folder": "public_html/shop", "url": "https://example.com/shop/", "env": { "ZURVAN_DB": "mysql://..." } } }
```

## Libraries

No installation: `Csv Html Markdown Template Text Regex Table Stats Matrix Vector Decimal Math Geo Date DateTime Jalali Cron Set Queue Heap Graph Cache Jwt Session Limit Password Hash Bytes Check Feed Sitemap Page Uuid Url Args Settings Log Retry Version Media Wav Persian OpenAi Anthropic Rag Flow`. See [libraries.md](libraries.md) and the sources in `crates/zurvan/src/lib/`.
