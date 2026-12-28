// The desk: code that can be changed, and what it does. Text programs run in a worker, so that they can be stopped;
// programs with a screen run in a frame of their own.
const words = /"(?:[^"\\]|\\.)*"|\/\/[^\n]*|\b(?:fn|let|var|const|struct|enum|tool|agent|route|service|test|assert|provide|match|if|else|for|while|in|return|fails|fail|needs|catch|mut|self|POST|GET)\b/g, safe = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const paint = t => { let o = "", at = 0; for (const m of t.matchAll(words)) { o += safe(t.slice(at, m.index)) + `<span class="${m[0][0] === '"' ? "s" : m[0].startsWith("//") ? "c" : "k"}">${safe(m[0])}</span>`; at = m.index + m[0].length } return o + safe(t.slice(at)) + "\n" };
const fa = document.documentElement.lang === "fa", say = (e, f) => fa ? f : e, LONG = 10_000, stamp = new URL(import.meta.url).search;
const pack = s => btoa(String.fromCharCode(...new TextEncoder().encode(s))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""), unpack = s => new TextDecoder().decode(Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0)));
let worker = null, taker = null;
const helper = () => { if (!worker) { worker = new Worker("/static/play/worker.js" + stamp, { type: "module" }); worker.onmessage = e => taker?.(e.data); worker.onerror = () => { taker?.({ kind: "wrong", text: say("The compiler could not be loaded.", "کامپایلر بارگذاری نشد.") }); taker?.({ kind: "end", code: 1 }); worker = null } } return worker };

for (const b of document.querySelectorAll(".bench")) {
  const $ = s => b.querySelector(s), box = $("textarea"), back = $(".edit code"), out = $(".out"), took = $(".took"), edit = $(".edit"), kept = new Map([...b.querySelectorAll("template")].map(t => [t.dataset.code, t.content.textContent])); let timer = 0, frame = null, name = [...kept.keys()][0];
  const show = () => { back.innerHTML = paint(box.value); box.style.width = Math.max(edit.clientWidth, back.parentElement.scrollWidth) + "px"; box.style.height = Math.max(edit.clientHeight, back.parentElement.scrollHeight) + "px" };
  const put = (kind, text) => { const near = out.scrollHeight - out.scrollTop - out.clientHeight < 40, s = document.createElement("span"); s.className = kind; s.textContent = kind === "out" ? text : text + "\n"; out.append(s); if (near && kind === "out") out.scrollTop = out.scrollHeight };
  const clear = () => { clearTimeout(timer); frame?.remove(); frame = null; out.hidden = false; out.textContent = ""; took.textContent = ""; b.classList.remove("busy"); $(".stop").hidden = true };
  const stop = why => { worker?.terminate(); worker = null; taker = null; clearTimeout(timer); b.classList.remove("busy"); $(".stop").hidden = true; put("wrong", why) };
  const run = tests => {
    if (b.classList.contains("busy")) return; clear(); const source = box.value;
    if (!tests && /\b(App\.|Stage\.|Three\.run)/.test(source)) { // it wants a screen
      out.hidden = true; frame = document.createElement("iframe"); frame.title = say("The running program", "برنامهٔ در حال اجرا"); frame.src = "/static/play/frame.html" + stamp; const mine = frame; const hear = e => { if (e.source !== mine.contentWindow) return; if (e.data === "ready") mine.contentWindow.postMessage({ source }, location.origin); else if (e.data.wrong) { removeEventListener("message", hear); clear(); put("wrong", e.data.wrong) } else if (e.data.compile) took.textContent = `${say("compiled in", "کامپایل در")} ${e.data.compile} ms` }; addEventListener("message", hear); $(".said").append(frame); return }
    b.classList.add("busy"); $(".stop").hidden = false; const mark = {}; b.mark = mark; if (taker) { worker?.terminate(); worker = null }
    const w = helper(); took.textContent = say("loading…", "بارگذاری…");
    taker = m => { if (b.mark !== mark) return; if (m.kind === "ready") { took.textContent = ""; timer = setTimeout(() => stop(say("Stopped after ten seconds.", "بعد از ده ثانیه متوقف شد.")), LONG) } else if (m.kind === "end") { clearTimeout(timer); taker = null; b.classList.remove("busy"); $(".stop").hidden = true; if (m.compile !== undefined) took.textContent = `${say("compiled", "کامپایل")} ${Math.max(1, Math.round(m.compile))} ms · ${say("ran", "اجرا")} ${m.run < 1 ? "<1" : Math.round(m.run)} ms`; if (!out.textContent) put("log", say("It ran and printed nothing.", "اجرا شد و چیزی ننوشت.")) } else put(m.kind, m.text) };
    w.postMessage({ source, tests });
  };
  $(".run").addEventListener("click", () => run(false)); $(".tests").addEventListener("click", () => run(true)); $(".stop").addEventListener("click", () => stop(say("Stopped.", "متوقف شد.")));
  box.addEventListener("input", show); addEventListener("resize", show);
  box.addEventListener("keydown", e => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); run(false) } else if (e.key === "Tab" && !e.shiftKey && !e.ctrlKey && !box.dataset.leave) { e.preventDefault(); document.execCommand("insertText", false, "    ") } else if (e.key === "Escape") box.dataset.leave = "1" }); box.addEventListener("focus", () => delete box.dataset.leave);
  const first = out.textContent; for (const t of b.querySelectorAll("[data-sample]")) t.addEventListener("click", () => { if (b.classList.contains("busy")) stop(""); kept.set(name, box.value); name = t.dataset.sample; b.querySelectorAll("[data-sample]").forEach(x => x.setAttribute("aria-pressed", x === t)); box.value = kept.get(name); edit.scrollTo(0, 0); clear(); out.textContent = say("Press Run.", "اجرا را بزنید."); show(); edit.dispatchEvent(new Event("scroll")) });
  const share = document.querySelector(".share"); if (share) { try { const m = location.hash.match(/^#code=([\w-]+)$/); if (m) box.value = unpack(m[1]) } catch { } share.addEventListener("click", async () => { history.replaceState(null, "", "#code=" + pack(box.value)); const old = share.textContent; try { await navigator.clipboard.writeText(location.href); share.textContent = share.dataset.done } catch { } setTimeout(() => share.textContent = old, 1600) }) }
  show(); document.fonts?.ready.then(show);
}
