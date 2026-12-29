<p align="center"><a href="https://zurvan.guru"><img src="docs/assets/hero.svg" alt="Zurvan. One language runs through everything you build." width="100%"></a></p>

<p align="center">
<a href="https://zurvan.guru/workshop"><img src="https://img.shields.io/badge/run_it_now-in_your_browser-f2bd4b?style=for-the-badge&labelColor=15062b" alt="Run it now in your browser"></a>
<a href="https://github.com/deveguru/zurvan/releases/latest"><img src="https://img.shields.io/github/v/release/deveguru/zurvan?style=for-the-badge&color=7a56b8&labelColor=15062b&label=release" alt="newest release"></a>
<a href="https://github.com/deveguru/zurvan/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/deveguru/zurvan/ci.yml?branch=main&style=for-the-badge&labelColor=15062b&label=checks" alt="checks"></a>
<img src="https://img.shields.io/badge/linux_·_windows_·_browser-15062b?style=for-the-badge" alt="Linux, Windows, browser">
</p>

<p align="center"><b>English</b> · <a href="README.fa.md">فارسی</a> · <a href="https://zurvan.guru">Site</a> · <a href="docs/guide.md">The language in one page</a> · <a href="docs/libraries.md">Libraries</a> · <a href="CHANGELOG.md">What is new</a> · <a href="docs/ROADMAP.md">Roadmap</a></p>

**Zurvan checks your program like Rust, reads almost like Python, and hands you one file.** That file runs on a Linux server, on Windows, on old shared hosting without a terminal, or in the browser. Agents, web routes, SQL and tests are words of the language, and the compiler is its own, from the first letter to the machine code.

| 0.76× | 2.2 ms | 75 + 38 | 1 |
|:-:|:-:|:-:|:-:|
| the time of Rust, mean of 8 small tests | from start to work, on Linux | libraries ready, and in part | file to run, nothing to install |

<img src="docs/assets/h-1.svg" alt="1. Try it in your browser" height="46">

The whole compiler works inside a web page, 0.5 MB packed. Change the code, press Run, and your own browser turns it into WebAssembly: an agent, a web service, a neural network that learns while you watch, a game, a scene in space. No server takes part.

<p align="center"><a href="https://zurvan.guru/workshop"><img src="docs/assets/workshop.webp" alt="The workshop of zurvan.guru: code on the left, a scene in space made by it on the right" width="92%"></a></p>

<img src="docs/assets/h-2.svg" alt="2. A whole service" height="46">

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

A database, an AI agent, a tool it may use, a limit it cannot cross, and a web address. The signature says that `/ask` touches the database and the AI; in a test, `provide` swaps either of them.

```console
$ curl -d '{"text":"How much is tea?"}' http://127.0.0.1:8080/ask
One pack of tea is 120,000 toman.
$ curl -d '{"txt":"oops"}' http://127.0.0.1:8080/ask
{"error":"text: missing"}
```

<img src="docs/assets/h-3.svg" alt="3. It asks before your users do" height="46">

<p align="center"><img src="docs/assets/terminal.svg" alt="zurvan check finds a forgotten case, zurvan test finds the smallest input that fails, zurvan build makes one file" width="100%"></p>

| | |
|---|---|
| **Forgotten cases and errors** | do not compile: every `match` is complete, every error is passed on, handled or replaced |
| **Memory** | no garbage collector, no lifetimes to write; values are independent and freed at once |
| **Effects** | `needs { Db, Http }` is part of the signature, and the compiler checks it |
| **Numbers** | never change silently; what does not fit stops the program |
| **Tests with rules** | run with a hundred inputs and show the smallest one that fails |
| **Two engines** | random programs must give the same answer, message and memory on both: more than 100,000 so far |

<img src="docs/assets/h-4.svg" alt="4. How fast" height="46">

<p align="center"><img src="docs/assets/speed.svg" alt="Eight small tests in milliseconds: fib 66, 127 and 226; sieve 19, 70, 128; words 56, 89, 38; trees 93, 306, 84; hash 54, 46, 50; nbody 19, 12, 27; matmul 20, 14, 100; queens 18, 11, 20 for Zurvan, Rust and Node" width="100%"></p>

On average (geometric mean) Zurvan needs **0.76 times** the time of Rust and Node 1.37 times. Read that with care: these are small programs, without start-up, on one Windows PC. Zurvan wins where memory and maps matter, and is up to 1.6 times slower where only numbers count. Closing that gap is what we work on now. Run them yourself: `python bench/run.py`.

<details><summary><b>How the compiler works</b></summary>

```
text ─ parse ─ check ─ register code ─ optimizer ─┬─ x86-64 machine code   Linux and Windows, same bytes
                                                  ├─ WebAssembly           the browser
                                                  └─ reference engine      the judge in every test
```

No LLVM, no linker, no C compiler on your computer. The optimizer puts functions and closures in place, removes objects that never leave a function, moves work out of loops, drops counting that changes nothing, and lets simple number loops work on several elements at once. `zurvan show FILE FUNCTION` prints what it made.
</details>

<img src="docs/assets/h-5.svg" alt="5. What is inside" height="46">

| | |
|---|---|
| **Agents and AI** | tools, token budgets, workflows that survive a restart, answers from your documents with sources, MCP ⁿ, speech ⁿ, OpenAI and Anthropic formats, [Lemura](https://lemura.ir) by default |
| **Web** | routes, forms, sessions, JWT, uploads, safe headers, SEO, live events and WebSockets ⁿ, mail ⁿ, payments with [any gateway](examples/gateways) ⁿ |
| **Data** | SQLite, MySQL, Redis ⁿ, migrations, a job queue that loses nothing, CSV, JSON, YAML, TOML, XML, Excel, Word ⁿ, PowerPoint ⁿ, PDF ⁿ, Protobuf ⁿ, QR |
| **Learning and science** | neural networks, forests, boosting, clusters, matrices, Fourier, equations, formulas ⁿ, statistics, charts ⁿ |
| **Screen and space** | apps, 2D games, physics, path finding, noise, meshes, [three.js](https://threejs.org), pictures ⁿ |
| **At the same time** | tens of thousands of light tasks ⁿ, channels, `select`, deadlines, supervision |
| **Gathering** | a polite crawler for many sites at once ⁿ, and fetching thousands of pictures or files without a double ⁿ |
| **Freedom** | the Internet Archive ⁿ, and every connection through Tor with one setting ⁿ |

ⁿ in the next version; it is on `main` already. [The full list](docs/libraries.md) of 120 well-known libraries also says what is only partly there and what is missing.

**Packages** ⁿ have a name space of their own and only the powers you allow. A new version that suddenly wants the network does not build:

```console
$ zurvan add sara/nice-date
error: nothing was added, because it asks for more than is allowed

sara/nice-date 1.1.0 (was 1.0.0)
  ASKS FOR Http     news  (lib/b.zur:1:29)

  help: if that is right: zurvan add sara/nice-date --allow Http
```

<img src="docs/assets/h-6.svg" alt="6. Begin" height="46">

```sh
# Linux
curl -L -o zurvan https://github.com/deveguru/zurvan/releases/latest/download/zurvan-linux-x64 && chmod +x zurvan
```
```powershell
# Windows
curl.exe -L -o zurvan.exe https://github.com/deveguru/zurvan/releases/latest/download/zurvan-windows-x64.exe
```
```sh
zurvan new hello                                       # a project with its first test
zurvan run hello
zurvan test hello
zurvan build hello -o hello-server --target linux      # one file, also from Windows
zurvan build game --target web -o out                  # a page
zurvan deploy hello --to myhost                        # cPanel, without a terminal
zurvan update                                          # signed
```

For a coding agent: *“Read https://raw.githubusercontent.com/deveguru/zurvan/main/docs/guide.md and write a notes service in Zurvan, with tests.”* All mistakes also come as JSON: `zurvan check --json`.

| Look at | |
|---|---|
| [`examples/shop.zur`](examples/shop.zur) | a service with a database, search and an AI seller |
| [`examples/learn.zur`](examples/learn.zur) | a neural network and a forest learn to tell flowers apart |
| [`examples/todo`](examples/todo/main.zur) · [`pong`](examples/pong/main.zur) · [`orbit`](examples/orbit/main.zur) | an app, a game and a scene in space |
| [`examples/tour`](examples/tour) | the fourteen samples of the workshop |

<img src="docs/assets/h-7.svg" alt="7. Where it stands" height="46">

> [!WARNING]
> Zurvan is young. The language may still change, nobody outside has reviewed its security, and it is too early for a customer's shop.

**Not there yet:** PostgreSQL, machine code for ARM (there the slower reference engine runs), an editor server, phones and Mac. [The roadmap](docs/ROADMAP.md) says what comes when. The goal behind it is **Zurvan OS**, for servers first and then for everyone, with this language as its base; a first image [already boots](os).

A whole site: `zurvan new shop --with shop,blog,assistant`. On a Linux server: `zurvan service add shop`, then `zurvan service online shop example.com --agree` for its domain with https. Both are on `main` and come with the next version.

**Open source** under [MIT or Apache 2.0](LICENSE.md), as you like. [CONTRIBUTING.md](CONTRIBUTING.md) shows where to begin, how the compiler is built and what a change needs. Security problems go [this way](SECURITY.md).

<p align="center"><img src="docs/assets/wall.svg" alt="" width="100%"></p>
<p align="center">Made by <b>Guru DragonBlood</b> · <a href="https://zurvan.guru">zurvan.guru</a><br><i>Zurvan is the old Persian name for time without end.</i></p>
