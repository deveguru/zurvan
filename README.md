<p align="center"><img src="docs/assets/banner.svg" alt="Zurvan: one language for agents, the web, data and games" width="100%"></p>

<p align="center">
<a href="https://github.com/deveguru/zurvan/actions/workflows/ci.yml"><img src="https://github.com/deveguru/zurvan/actions/workflows/ci.yml/badge.svg" alt="checks"></a>
<a href="https://github.com/deveguru/zurvan/releases/latest"><img src="https://img.shields.io/github/v/release/deveguru/zurvan?color=2dd4bf&label=release" alt="newest release"></a>
<img src="https://img.shields.io/badge/runs%20on-Linux%20%7C%20Windows%20%7C%20browser-fb923c" alt="Linux, Windows, browser">
</p>

<p align="center"><b>English</b> · <a href="README.fa.md">فارسی</a> · <a href="docs/guide.md">The language in one page</a> · <a href="docs/libraries.md">Libraries</a> · <a href="CHANGELOG.md">What is new</a></p>

Zurvan is a programming language with agents, web routes, SQL and tests built in. It checks your program like Rust does, reads almost like Python, and turns it into **one file** that runs on a Linux server, on Windows, on old shared hosting without a terminal, or in the browser.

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

That is a web service with a database, an AI agent, a tool the agent may use, and a limit on what it may spend. The compiler knows that `/ask` touches the database and the AI, because the signature says so.

## Why

- **It tells you before it breaks.** A forgotten error, a missing case, a value that may not be there: none of them compile.
- **No garbage collector, no lifetimes.** Values are independent. Memory is freed the moment nobody needs it, and you never write a word about it.
- **You see what a function touches.** `needs { Db, Http }` is part of the signature. In a test, `provide` swaps any of them.
- **Tests that look for the mistake themselves.** Give a test parameters, and it runs with a hundred inputs and shows you the smallest one that fails.
- **Messages for people and for coding agents.** Every mistake says what, where and how to fix it, also as JSON.

## Its own compiler

Since version 0.5 every step from text to machine code is our own: no LLVM, no linker, no C compiler on your computer.

```
text ─ parse ─ check ─ register code ─ optimizer ─┬─ x86-64 machine code   Linux and Windows, same bytes
                                                  ├─ WebAssembly           the browser
                                                  └─ reference engine      the judge in every test
```

The optimizer puts functions and closures in place, removes objects that never leave a function, moves work out of loops, drops reference counting that changes nothing, and lets simple number loops work on several elements at once. `zurvan show FILE FUNCTION` prints what it made.

**How we know it is right:** random programs run on the reference engine and as machine code, and results, messages, printed lines and freed memory must be the same. The same programs also run as WebAssembly.

### Speed

Time of the work itself, without starting the program; the fastest of several runs on an Intel i5-14600K under Windows 10. Rust is compiled with `-O`.

| Test | What it does | Rust | Zurvan | Node |
|---|---|---:|---:|---:|
| `fib` | recursive calls | 127 ms | **66 ms** | 226 ms |
| `sieve` | a list of 5 million flags | 70 ms | **19 ms** | 128 ms |
| `words` | 1 million map updates with text keys | 89 ms | **56 ms** | 38 ms |
| `trees` | 60 trees of 131,071 nodes | 306 ms | **93 ms** | 84 ms |
| `hash` | 60 MB through a byte hash | 46 ms | **54 ms** | 50 ms |
| `nbody` | five bodies, 500,000 steps | 12 ms | **19 ms** | 27 ms |
| `matmul` | four 300×300 matrix products | 14 ms | **20 ms** | 100 ms |
| `queens` | 11 queens | 11 ms | **18 ms** | 20 ms |

On these eight tests Zurvan needs on average (geometric mean) **0.76 times** the time of Rust; Node needs 1.37 times. Read that with care: these are small programs. Zurvan wins where memory or text maps matter (Rust uses the slower memory manager of Windows here, and a safer but slower hash), and loses up to 1.6 times in pure number work. Run them yourself: `python bench/run.py`.

A built program is up in **2.2 ms** on Linux (an empty Rust program: 1.0, Node: 30), measured on GitHub's servers.

## In the browser

`zurvan build app --target web -o out` makes a page. State goes in, a new state comes out:

```zur
fn view(n: i64) -> El { El.of("p").say("{n} ").add(El.of("button").on("click", "more").say("+")) }
fn change(n: i64, e: Event) -> i64 { if e.id == "more" { n + 1 } else { n } }
fn main() { App.run(0, view, change) }
```

The same way there are flat games (`Stage`) and scenes in space (`Three`, shown with [three.js](https://threejs.org)):

<p align="center"><img src="docs/assets/orbit.png" alt="A scene in space made with Zurvan: three planets around a sun, above a land made of noise" width="80%"></p>

## Libraries, all inside

Nothing to install, and only what you use goes into your program.

| | |
|---|---|
| **Agents and AI** | agents with tools and budgets, workflows that survive a restart, RAG with sources, OpenAI and Anthropic formats, [Lemura](https://lemura.ir) by default |
| **Web** | routes, pages, forms, sessions, JWT, uploads, static files, safe headers, CSRF, SEO, languages, sitemaps, feeds, installable apps |
| **Data** | SQLite, MySQL, migrations, a job queue that loses nothing, tables, CSV, JSON, YAML, TOML, XML, Excel, zip, QR codes |
| **Machine learning** | neural networks, forests, boosting, linear and logistic models, k-means, naive Bayes, PCA, and the marks to judge them |
| **Science** | matrices, eigenvalues, Fourier, roots, integrals, minimum, differential equations, distributions, hypothesis tests |
| **Games and space** | 2D physics, path finding, noise, vectors, turns, meshes with OBJ and STL, canvas, three.js |
| **Text and time** | patterns, Markdown, templates, diff, fuzzy search, Persian, dates, the Persian calendar, cron |

[The full list](docs/libraries.md) also says honestly what is only partly there and what is missing.

## Start

Take the program for your system from [the newest release](https://github.com/deveguru/zurvan/releases/latest). It is one file.

```
zurvan new hello
zurvan run hello
zurvan test hello
zurvan build hello -o hello-server --target linux
zurvan deploy hello --to myhost
zurvan update
```

Then look at the examples:

| | |
|---|---|
| [`examples/shop.zur`](examples/shop.zur) | a service with database, search and an AI seller |
| [`examples/learn.zur`](examples/learn.zur) | a neural network and a forest learn to tell flowers apart |
| [`examples/todo`](examples/todo/main.zur) | an app in the browser that keeps its data |
| [`examples/pong`](examples/pong/main.zur) | a small game |
| [`examples/orbit`](examples/orbit/main.zur) | a scene in space |

## Where it stands

Version 0.5 is experimental. It works and it is tested hard, but it is young: the language may still change, nobody outside has reviewed its security, and it is too early for a customer's site. Not there yet: PostgreSQL, WebSocket, tasks in the ten thousands, packages from others, ARM machine code (there the slower reference engine runs), an editor server. [The roadmap](docs/ROADMAP.md) says what comes when.

The goal behind it is **Zurvan OS**: a system for servers first, then for everyone, with this language as its base. A first image already boots, see [`os/`](os).

## Take part

[CONTRIBUTING.md](CONTRIBUTING.md) shows how the compiler is built and what a change needs. Problems and ideas are welcome in the issues; security problems go [this way](SECURITY.md).

Made by **Guru DragonBlood** · [zurvan.guru](https://zurvan.guru)

*Zurvan is the old Persian name for time without end.*
