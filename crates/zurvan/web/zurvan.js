// Zurvan in a web page: starts the program, shows what it wants, and hands in what the visitor does.
const text = new TextDecoder(), bytes = new TextEncoder();

/// The whole browser for the program (`Js`): objects stay here and the program holds their numbers. `tell` hands in an event.
function bridge(libraries, tell) {
  const FAR = 2 ** 52, things = new Map(), numbers = new WeakMap(), all = globalThis; let next = FAR, limit = 2000, back, held, gone;
  const ended = globalThis.FinalizationRegistry ? new FinalizationRegistry(i => gone(i)) : null;
  const plain = v => v === null || typeof v === "string" || typeof v === "boolean" || typeof v === "number" && Number.isFinite(v);
  const number = v => { const o = typeof v === "object" || typeof v === "function"; let n = o ? numbers.get(v) : undefined; if (n === undefined || !things.has(n)) { n ??= next++; things.set(n, v); if (o) numbers.set(v, n) } return n };
  /// A value as the program holds it, and back.
  const out = v => v === undefined ? { id_: 0, json_: "null" } : plain(v) ? { id_: 0, json_: JSON.stringify(v) } : typeof v === "bigint" && v < 2n ** 53n && v > -(2n ** 53n) ? { id_: 0, json_: String(v) } : { id_: number(v), json_: "" };
  const thing = n => { if (!things.has(n)) throw new Error("this value of the browser is not there any more"); return things.get(n) };
  const open = v => {
    if (v === null || typeof v !== "object") return v; if (Array.isArray(v)) return v.map(open);
    if (typeof v.id_ === "number" && typeof v.json_ === "string") return v.id_ ? thing(v.id_) : open(JSON.parse(v.json_));
    // a field without a value is left out: that is what the browser takes for "not said"
    const o = {}; for (const k in v) if (v[k] !== null) o[k] = open(v[k]); return o;
  };
  const read = s => open(JSON.parse(s)), of = (id, s) => id ? thing(id) : read(s);
  const need = (o, n) => { if (o === undefined || o === null) throw new TypeError(`there is no value here, so it has no \`${String(n)}\``); return o };
  const base64 = v => { const b = v instanceof ArrayBuffer ? new Uint8Array(v) : ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : Uint8Array.from(v); let s = ""; for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode(...b.subarray(i, i + 32768)); return btoa(s) };
  const does = {
    window: () => all, object: () => ({}), bytes: (id, n, s) => Uint8Array.from(atob(s), c => c.charCodeAt(0)), load: (id, n) => import(/^[./]/.test(n) && all.document ? new URL(n, document.baseURI).href : n),
    library: (id, n) => { const l = libraries.get(n); if (!l) throw new Error(`the library ${n} is not part of this project: zurvan add npm:${n}`); if (l.__zurvan_failed) throw new Error(`the library ${n} does not start here: ${l.__zurvan_failed}`); return l },
    get: (id, n, s) => { const o = of(id, s), k = read(n); return need(o, k)[k] },
    set: (id, n, s) => { const [o, v] = read(s), k = read(n); need(o, k)[k] = v },
    call: (id, n, s) => { const [o, ...a] = read(s), f = need(o, n)[n]; if (typeof f !== "function") throw new TypeError(`\`${n}\` is ${f === undefined ? "not there" : "no function"}`); return Reflect.apply(f, o, a) },
    new: (id, n, s) => { const [f, ...a] = read(s); return Reflect.construct(f, a) }, run: (id, n, s) => { const [f, ...a] = read(s); return f(...a) }, is: (id, n, s) => { const [o, k] = read(s); return o instanceof k },
  };
  // answers that are no `Js` but a text
  const says = {
    plain: v => JSON.stringify(v) ?? "null", text: v => typeof v === "string" ? v : v === undefined || v === null ? "" : String(v), number: v => String(Number(v)), whole: v => String(typeof v === "bigint" ? v : Math.trunc(Number(v)) || 0), true: v => v ? "true" : "false",
    list: v => JSON.stringify(Array.from(v ?? [], out)), base64: v => base64(v ?? []),
  };
  return {
    things, get full() { return things.size >= limit }, connect: r => { ({ back, held, gone } = r) },
    ask: s => {
      const [what, id, name, given] = JSON.parse(s), n = Number(id);
      if (says[what]) try { return says[what](of(n, given)) } catch (e) { return what === "list" ? "[]" : "" }
      try { if (what === "tell") { let v = JSON.parse(given); if (v && typeof v === "object" && "id_" in v) { const o = open(v); v = typeof o === "string" ? o : plain(o) || o === undefined ? JSON.stringify(o ?? null) : out(o) } tell(name, typeof v === "string" ? v : JSON.stringify(v)); return JSON.stringify(out(null)) } return JSON.stringify(out(does[what](n, name, given))) }
      catch (e) { return "!" + (e?.name && e.name !== "Error" ? `${e.name}: ` : "") + (e?.message ?? String(e)) }
    },
    /// A function of the program as one of JavaScript.
    back: i => { const f = (...a) => { const s = back(i, JSON.stringify(a.map(out))); return s === undefined ? undefined : read(s) ?? undefined }; ended?.register(f, i); return String(number(f)) },
    /// Forgets what the program cannot reach any more; `waiting`: events that were not handed in yet.
    sweep: waiting => { const keep = new Set(held()); for (const m of waiting.matchAll(/id_\D{1,8}(\d{16,})/g)) keep.add(Number(m[1])); for (const k of things.keys()) if (!keep.has(k)) things.delete(k); limit = 2 * things.size + 2000 },
  };
}

/// Loads runtime and program. `ask` answers what the program wants from the page. Also works in Node, for tests.
/// `libraries`: JavaScript libraries by name; `tell(id, value)` hands in what callbacks say.
export async function load(files, ask, libraries = new Map(), tell = () => { }) {
  let rt, prog, reply = null, deep = 0; const far = bridge(libraries, tell);
  const mem = () => new Uint8Array(rt.memory.buffer);
  const give = s => { const b = typeof s === "string" ? bytes.encode(s) : s, p = rt.z_alloc(b.length); mem().set(b, p); return [p, b.length] };
  const js = {
    js_now: () => Date.now(),
    js_random: (p, n) => { for (let i = 0; i < n; i += 65536) crypto.getRandomValues(mem().subarray(p, Math.min(p + n, p + i + 65536)).subarray(i)) },
    js_call: (f, a, n) => prog.enter(f, a, n),
    js_ask: (what, p, n) => { const s = text.decode(mem().slice(p, p + n)), r = what === 20 ? far.ask(s) : what === 21 ? far.back(Number(s)) : ask(what, s); if (r === undefined || r === null) return -1; reply = bytes.encode(r); return reply.length },
    js_take: p => mem().set(reply, p),
  };
  rt = (await WebAssembly.instantiate(files.runtime, { js })).instance.exports;
  if (!rt.z_load(...give(files.head))) throw new Error("the program was built for another runtime");
  const place = v => new WebAssembly.Global({ value: "i32" }, v);
  prog = (await WebAssembly.instantiate(files.app, { z: { ...rt, ctx: place(rt.z_ctx()), strs: place(rt.z_strs()), buf: place(rt.z_buf()) } })).instance.exports;
  // the page itself ends a function that calls itself without end; after that nothing here can be trusted any more
  let dead = false; const outer = f => { deep++; try { return f() } finally { if (!--deep && !dead && far.full) queueMicrotask(() => { if (!deep && !dead) far.sweep(waiting()) }) } }; let waiting = () => "";
  far.connect({
    back: (i, s) => { if (dead) return; if (deep) { const n = rt.z_back(i, ...give(s)); if (n < 0) throw new Error("the program stopped"); return text.decode(mem().slice(rt.z_out(), rt.z_out() + n)) } return safe(() => { const n = rt.z_back(i, ...give(s)); if (n < 0 || rt.z_after()) { dead = true; return } return text.decode(mem().slice(rt.z_out(), rt.z_out() + n)) }) },
    held: () => { const n = rt.z_held(); return JSON.parse(text.decode(mem().slice(rt.z_out(), rt.z_out() + n))) }, gone: i => { if (!dead) rt.z_unback(i) },
  });
  const safe = f => { if (dead) return 101; try { return outer(f) } catch (e) { dead = true; ask(4, e instanceof RangeError ? "stopped: too many nested calls (does a function call itself without end?)" : `stopped: ${e.message}`); return 101 } };
  return {
    far, get busy() { return deep > 0 }, wait: f => { waiting = f },
    main: () => safe(() => rt.z_main()), event: e => safe(() => rt.z_event(...give(JSON.stringify(e)))),
    test: (i, runs, seed) => { const n = outer(() => rt.z_test(i, runs, seed)); return n ? JSON.parse(text.decode(mem().slice(rt.z_out(), rt.z_out() + n))) : null },
  };
}

/// Changes only what is different, so that fields keep their text, their focus and the place of the cursor.
function same(old, now) {
  if (old.nodeType === 3) { if (old.data !== now.data) old.data = now.data; return }
  for (const a of [...old.attributes]) if (!now.hasAttribute(a.name)) old.removeAttribute(a.name);
  for (const a of now.attributes) if (old.getAttribute(a.name) !== a.value) old.setAttribute(a.name, a.value);
  if (old.tagName === "INPUT") { const v = now.getAttribute("value"); if (v !== null && old.value !== v) old.value = v; old.checked = now.hasAttribute("checked") }
  inside(old, now);
  if (old.tagName === "TEXTAREA" && old.value !== now.textContent) old.value = now.textContent;
}
function inside(old, now) {
  const named = new Map(); for (const k of old.children) if (k.id) named.set(k.id, k);
  let at = old.firstChild;
  for (const n of [...now.childNodes]) {
    // the same thing at another place moves there
    const known = n.id && named.get(n.id);
    if (known && known !== at) { old.insertBefore(known, at); at = known }
    if (at && at.nodeType === n.nodeType && at.nodeName === n.nodeName && (at.id || "") === (n.id || "")) { same(at, n); at = at.nextSibling }
    else old.insertBefore(n, at);
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next }
}

/// The npm packages of the program (`zurvan add npm:NAME`), from the paths that app.json gives beside `base`; a CommonJS package
/// gives what its module.exports is.
export async function libs(head, base) {
  const all = JSON.parse(text.decode(head)).libraries ?? {};
  // one that cannot start here (a library for the browser in Node) says so when the program asks for it, not before
  return new Map(await Promise.all(Object.entries(all).map(async ([n, u]) => { try { const m = await import(new URL(u, base).href); return [n, m.__zurvan_cjs ? m.default : m] } catch (e) { return [n, { __zurvan_failed: String(e?.message ?? e) }] } })));
}
const get = async u => { const r = await fetch(new URL(u, import.meta.url)); if (!r.ok) throw new Error(`${u}: ${r.status}`); return new Uint8Array(await r.arrayBuffer()) };
/// `given`: the three files, when the page has them already.
export async function start(root, given) {
  const [app, runtime, head] = given ?? await Promise.all([get("./app.wasm"), get("./runtime.wasm"), get("./app.json")]);
  let p, stage = null, sound = null;
  // one event after the other, also when the program itself makes the browser send one
  const line = []; let due = false; const flow = () => { due = false; while (line.length) { if (p.busy) return later(); p.event(line.shift()) } }, later = e => { if (e) line.push(e); if (!due) { due = true; queueMicrotask(flow) } }, send = e => { if (p.busy || line.length) later(e); else p.event(e) };
  const event = (kind, id, value = "", key = "", x = 0, y = 0) => ({ kind, id, value: String(value), key, x, y });
  const ask = (what, s) => {
    const a = () => JSON.parse(s);
    switch (what) {
      case 0: console.log(s.replace(/\n$/, "")); return;
      case 1: console.warn(s); return;
      case 2: { const t = document.createElement("template"); t.innerHTML = s; inside(root, t.content); return }
      case 3: stage.draw(JSON.parse(s)); return;
      case 4: console.error(s); root.dispatchEvent(new CustomEvent("zurvan-stop", { detail: s, bubbles: true })); if (stage) stage.end(); return;
      case 5: stage = s.startsWith("zurvan-three") ? space(root, JSON.parse(s.slice(s.indexOf("{"))), i => p.event(i), s.slice(12, s.indexOf("{")).replace("+", "").split(",").filter(Boolean)) : flat(root, i => p.event(i)); return;
      case 6: { const [k, v] = a(); try { localStorage.setItem(k, v) } catch { console.warn("nothing can be kept here") } return }
      case 7: try { return localStorage.getItem(s) } catch { return null }
      case 8: try { localStorage.removeItem(a()[0]) } catch { } return;
      case 9: document.title = a()[0]; return;
      case 10: { const u = new URL(a()[0], location.href); if (/^(https?|mailto|tel):$/.test(u.protocol)) location.href = u.href; return }
      case 11: { const [id, method, url, body] = a(); fetch(url, { method, body: method === "GET" ? undefined : body, headers: method === "GET" ? {} : { "content-type": "application/json" } }).then(async r => later(event("answer", id, await r.text(), "", r.status)), () => later(event("answer", id))); return }
      case 12: { const [id, ms] = a(); setTimeout(() => send(event("timer", id)), Number(ms)); return }
      case 13: navigator.clipboard?.writeText(a()[0]); return;
      case 14: { const [f, s2, v, shape] = a(); sound ??= new AudioContext(); const o = sound.createOscillator(), g = sound.createGain(), t = sound.currentTime; o.type = ["sine", "square", "sawtooth", "triangle"].includes(shape) ? shape : "sine"; o.frequency.value = Number(f); g.gain.setValueAtTime(Math.min(1, Number(v)), t); g.gain.exponentialRampToValueAtTime(.0001, t + Number(s2)); o.connect(g).connect(sound.destination); o.start(t); o.stop(t + Number(s2)); return }
    }
  };
  const libraries = await libs(head, import.meta.url);
  p = await load({ app, runtime, head }, ask, libraries, (id, v) => later(event("told", id, v))); p.wait(() => line.map(e => e.value).join());
  for (const kind of ["click", "input", "change", "submit", "keydown"]) root.addEventListener(kind, e => {
    const name = kind === "keydown" ? "key" : kind, t = e.target.closest?.(`[data-on-${name}]`); if (!t) return; if (kind === "submit") e.preventDefault();
    const f = kind === "submit" ? JSON.stringify(Object.fromEntries([...new FormData(t)].filter(x => typeof x[1] === "string"))) : t.type === "checkbox" ? (t.checked ? "true" : "") : t.value ?? t.dataset.value ?? "";
    send(event(name, t.getAttribute(`data-on-${name}`), f, e.key ?? "", e.clientX ?? 0, e.clientY ?? 0));
  });
  addEventListener("popstate", () => send(event("address", "", location.pathname + location.search)));
  const r = p.main(); if (stage) stage.go(); return r;
}

/// The clock of a game and what the player does.
function loop(canvas, input, size) {
  const held = new Set(), fresh = new Set(); let x = 0, y = 0, down = false, clicked = false, last = 0, on = true, other = null, more = null;
  const key = e => e.key.length === 1 ? e.key.toLowerCase() : e.key;
  addEventListener("keydown", e => { if (/^(input|textarea|select)$/i.test(e.target.tagName)) return; if (!e.repeat) fresh.add(key(e)); held.add(key(e)); if (/^(Arrow|\s$|Page)/.test(e.key)) e.preventDefault() });
  addEventListener("keyup", e => held.delete(key(e))); addEventListener("blur", () => { held.clear(); down = false });
  const at = e => { const r = canvas.getBoundingClientRect(); x = e.clientX - r.left; y = e.clientY - r.top };
  canvas.style.touchAction = "none"; canvas.addEventListener("pointermove", at); canvas.addEventListener("pointerdown", e => { at(e); down = clicked = true; canvas.setPointerCapture(e.pointerId) }); addEventListener("pointerup", () => down = false); addEventListener("pointercancel", () => down = false);
  const frame = t => { if (!on || other && t !== undefined && !other.now) return; const [width, height] = size(); const step = last ? Math.min((t - last) / 1000, .05) : 0; last = t; input({ step, time: t / 1000, keys: [...held], pressed: [...fresh], x, y, down, clicked, width, height, ...more?.() }); fresh.clear(); clicked = false; if (!other) requestAnimationFrame(frame) };
  // `lead`: somebody else, such as glasses, says when the next picture is due; `tell` adds to what the program hears
  return { go: () => requestAnimationFrame(frame), end: () => on = false, tell: f => more = f, lead: o => { other = o; last = 0; if (!o) requestAnimationFrame(frame) }, turn: t => { other.now = true; frame(t); other && (other.now = false) } };
}
function surface(root) { const c = document.createElement("canvas"); c.style.cssText = "display:block;width:100%;height:100%"; if (!root.style.height && root.clientHeight < 50) { root.style.height = "100vh"; document.body.style.margin = "0" } root.append(c); return c }
function flat(root, input) {
  const c = surface(root), g = c.getContext("2d"), pictures = new Map(); let w = 0, h = 0;
  const size = () => { const r = devicePixelRatio || 1; if (w !== c.clientWidth || h !== c.clientHeight || c.width !== Math.round(w * r)) { w = c.clientWidth; h = c.clientHeight; c.width = Math.round(w * r); c.height = Math.round(h * r) } g.setTransform(r, 0, 0, r, 0, 0); return [w, h] };
  const picture = u => { let i = pictures.get(u); if (!i) { i = new Image(); i.src = u; pictures.set(u, i) } return i };
  const how = {
    Fill: s => { g.fillStyle = s; g.fillRect(0, 0, w, h) }, Box: ([x, y, a, b, s]) => { g.fillStyle = s; g.fillRect(x, y, a, b) }, Ball: ([x, y, r, s]) => { g.fillStyle = s; g.beginPath(); g.arc(x, y, Math.max(0, r), 0, 7); g.fill() },
    Stroke: ([a, b, x, y, t, s]) => { g.strokeStyle = s; g.lineWidth = t; g.beginPath(); g.moveTo(a, b); g.lineTo(x, y); g.stroke() }, Shape: ([p, s]) => { g.fillStyle = s; g.beginPath(); for (let i = 0; i + 1 < p.length; i += 2) g.lineTo(p[i], p[i + 1]); g.closePath(); g.fill() },
    Label: ([x, y, z, t, s]) => { g.fillStyle = s; g.font = `${z}px system-ui, sans-serif`; g.textBaseline = "top"; g.fillText(t, x, y) }, Picture: ([u, x, y, a, b, r]) => { const i = picture(u); if (!i.complete || !i.naturalWidth) return; g.save(); g.translate(x, y); g.rotate(r); g.drawImage(i, -a / 2, -b / 2, a, b); g.restore() },
  };
  return { ...loop(c, input, size), draw: l => { for (const d of l) for (const k in d) how[k](d[k]) } };
}

/// Scenes of `Three`: things are made once and then only moved.
function space(root, meshes, input, modes = []) {
  const c = surface(root); let T = null, view, scene, eye, models, wait = null, rig, ear = null, glasses = null, clock = 0; const things = new Map(), lights = [];
  const v = a => new T.Vector3(a.x, a.y, a.z);
  const shape = d => {
    const { x, y, z } = d.size;
    switch (d.kind) {
      case "ball": return new T.SphereGeometry(1, 32, 20); case "tube": return new T.CylinderGeometry(.5, .5, 1, 32); case "cone": return new T.ConeGeometry(.5, 1, 32); case "ring": return new T.TorusGeometry(x, y, 16, 48); case "plane": return new T.PlaneGeometry(1, 1).rotateX(-Math.PI / 2);
      case "mesh": { const m = meshes[d.source], g = new T.BufferGeometry(); if (!m) { console.warn(`there is no mesh called ${d.source}`); return g } const p = []; for (const f of m.faces) for (const i of f) p.push(m.points[i].x, m.points[i].y, m.points[i].z); g.setAttribute("position", new T.Float32BufferAttribute(p, 3)); g.computeVertexNormals(); return g }
      default: return new T.BoxGeometry(1, 1, 1);
    }
  };
  const drop = o => { o.userData.sound?.stop(); scene.remove(o); o.traverse(k => { k.geometry?.dispose(); k.material?.dispose?.() }) };
  const make = async d => {
    const o = d.kind === "model" || d.kind === "sound" ? new T.Group() : new T.Mesh(shape(d), new T.MeshStandardMaterial()); o.userData.key = `${d.kind} ${d.source} ${d.kind === "ring" ? d.size.x + " " + d.size.y : ""}`; o.castShadow = o.receiveShadow = true; scene.add(o); things.set(d.id, o);
    if (d.kind === "model") { models ??= import("three/addons/loaders/GLTFLoader.js").then(m => new m.GLTFLoader()); try { const m = await (await models).loadAsync(d.source); o.add(m.scene); m.scene.traverse(k => { if (k.isMesh) k.castShadow = k.receiveShadow = true }); o.userData.moves = m.animations; o.userData.mixer = new T.AnimationMixer(m.scene) } catch { console.warn(`${d.source} could not be loaded`) } }
    // a browser plays nothing before somebody has touched the page
    if (d.kind === "sound") { if (!ear) { ear = new T.AudioListener(); eye.add(ear) } const n = new T.PositionalAudio(ear); o.add(n); o.userData.sound = n; new T.AudioLoader().load(d.source, b => { n.setBuffer(b); n.setLoop(true); const play = () => { if (things.get(d.id) === o && !n.isPlaying) ear.context.resume().then(() => n.play()) }; if (ear.context.state === "running") play(); else for (const k of ["pointerdown", "keydown"]) addEventListener(k, play, { once: true }) }, undefined, () => console.warn(`${d.source} could not be loaded`)) } return o;
  };
  const size = () => { const w = c.clientWidth, h = c.clientHeight; if (view && (w !== view.w || h !== view.h)) { view.setPixelRatio(Math.min(devicePixelRatio || 1, 2)); view.setSize(w, h, false); view.w = w; view.h = h; eye.aspect = w / h } return [w, h] };
  const draw = s => {
    if (!T) { wait = s; return } if (!glasses) size(); scene.background = s.back && glasses?.mode !== "ar" ? new T.Color(s.back) : null; const time = performance.now() / 1000, gone = clock ? Math.min(time - clock, .1) : 0; clock = time;
    // with glasses the head moves the camera, and the program moves the ground under it
    if (glasses) { rig.position.copy(v(s.eye.at)); rig.rotation.set(0, Math.atan2(s.eye.at.x - s.eye.to.x, s.eye.at.z - s.eye.to.z), 0) } else { rig.position.set(0, 0, 0); rig.rotation.set(0, 0, 0); eye.position.copy(v(s.eye.at)); eye.fov = s.eye.wide; eye.updateProjectionMatrix(); eye.lookAt(v(s.eye.to)) }
    s.lights.forEach((l, i) => { if (lights[i]?.userData.kind !== l.kind) { if (lights[i]) scene.remove(lights[i]); lights[i] = l.kind === "sun" ? new T.DirectionalLight() : l.kind === "lamp" ? new T.PointLight() : new T.AmbientLight(); lights[i].userData.kind = l.kind; if (l.kind === "sun") { lights[i].castShadow = true; lights[i].shadow.bias = -.0004; lights[i].shadow.normalBias = .03; Object.assign(lights[i].shadow.camera, { left: -30, right: 30, top: 30, bottom: -30, far: 200 }) } scene.add(lights[i]) } lights[i].color.set(l.color); lights[i].intensity = l.power; lights[i].position.copy(v(l.at)) });
    while (lights.length > s.lights.length) scene.remove(lights.pop());
    const now = new Set();
    for (const d of s.things) {
      now.add(d.id); let o = things.get(d.id); if (o && o.userData.key !== `${d.kind} ${d.source} ${d.kind === "ring" ? d.size.x + " " + d.size.y : ""}`) { drop(o); things.delete(d.id); o = null } if (!o) { make(d); o = things.get(d.id) }
      o.position.copy(v(d.at)); o.quaternion.set(d.turn.x, d.turn.y, d.turn.z, d.turn.w); if (d.kind === "ball") o.scale.setScalar(d.size.x); else if (d.kind !== "ring" && d.kind !== "sound") o.scale.copy(v(d.size));
      const u = o.userData; if (u.sound) { u.sound.setRefDistance(Math.max(.01, d.size.x)); u.sound.setVolume(Math.max(0, Math.min(1, d.clear))) }
      if (u.mixer) { if (u.play !== d.play) { u.play = d.play; u.mixer.stopAllAction(); const m = u.moves.find(m => m.name === d.play); if (m) u.mixer.clipAction(m).play(); else if (d.play) console.warn(`${d.source} has no movement ${d.play}; it has ${u.moves.map(m => m.name).join(", ") || "none"}`) } u.mixer.update(gone) }
      if (o.material) { o.material.color.set(d.color); o.material.roughness = d.rough; o.material.metalness = d.metal; o.material.emissive.set(d.color).multiplyScalar(d.glow); o.material.opacity = d.clear; o.material.transparent = d.clear < 1 }
    }
    for (const [id, o] of things) if (!now.has(id)) { drop(o); things.delete(id) } view.render(scene, eye);
  };
  import("three").then(m => { T = m; view = new T.WebGLRenderer({ canvas: c, antialias: true, alpha: modes.includes("ar") }); view.shadowMap.enabled = true; scene = new T.Scene(); eye = new T.PerspectiveCamera(50, 1, .1, 2000); rig = new T.Group(); rig.add(eye); scene.add(rig); if (modes.length) enter(); if (wait) draw(wait) }, () => root.dispatchEvent(new CustomEvent("zurvan-stop", { detail: "three.module.js is missing next to this page", bubbles: true })));
  const run = loop(c, input, size), hands = [];
  /// What the program hears of the glasses, in the places of its own scene.
  if (modes.length) run.tell(() => {
    const p = o => ({ x: o.x, y: o.y, z: o.z }), zero = { x: 0, y: 0, z: 0 }; if (!glasses) return { xr: { on: false, mode: "", head: zero, look: zero, hands: [] } }; rig.updateMatrixWorld(true); const head = view.xr.getCamera(), a = new T.Vector3(), b = new T.Vector3(); head.getWorldPosition(a); head.getWorldDirection(b);
    const all = []; for (const h of hands) { const i = h.userData.source; if (!i || !h.visible) continue; const g = i.gamepad, x = g?.axes ?? [], at = new T.Vector3(), way = new T.Vector3(0, 0, -1); h.getWorldPosition(at); way.applyQuaternion(h.getWorldQuaternion(new T.Quaternion())); all.push({ side: i.handedness, at: p(at), way: p(way), trigger: Math.max(g?.buttons[0]?.value ?? 0, h.userData.trigger ?? 0), grip: Math.max(g?.buttons[1]?.value ?? 0, h.userData.grip ?? 0), across: x[2] ?? x[0] ?? 0, along: x[3] ?? x[1] ?? 0 }) }
    return { xr: { on: true, mode: glasses.mode, head: p(a), look: p(b), hands: all } };
  });
  /// The buttons that lead into the glasses, only where there are some.
  async function enter() {
    const x = navigator.xr; if (!x) return; view.xr.enabled = true; const fa = document.documentElement.lang === "fa"; for (const n of [0, 1]) { const h = view.xr.getController(n); h.addEventListener("connected", e => h.userData.source = e.data); h.addEventListener("disconnected", () => { h.userData.source = null; h.userData.trigger = h.userData.grip = 0 }); /* bare hands and phones have no buttons, they only say that something is chosen */ for (const [k, n] of [["select", "trigger"], ["squeeze", "grip"]]) { h.addEventListener(k + "start", () => h.userData[n] = 1); h.addEventListener(k + "end", () => h.userData[n] = 0) } rig.add(h); hands.push(h) }
    const bar = document.createElement("div"); bar.style.cssText = "position:absolute;bottom:16px;left:0;right:0;display:flex;gap:12px;justify-content:center;pointer-events:none"; if (getComputedStyle(root).position === "static") root.style.position = "relative";
    for (const mode of modes) { if (!await x.isSessionSupported(`immersive-${mode}`).catch(() => false)) continue; const b = document.createElement("button"); b.type = "button"; b.className = `zurvan-${mode}`; b.textContent = mode === "vr" ? (fa ? "ورود به واقعیت مجازی" : "Enter VR") : (fa ? "دیدن در اتاق خودتان" : "View in your room"); b.style.cssText = "pointer-events:auto;font:inherit;padding:.6em 1.2em;cursor:pointer"; bar.append(b);
      b.addEventListener("click", async () => { try { const s = await x.requestSession(`immersive-${mode}`, { optionalFeatures: ["local-floor", "hand-tracking"] }); s.addEventListener("end", () => { glasses = null; view.setAnimationLoop(null); bar.style.display = "flex"; view.w = 0; run.lead(null) }); try { await view.xr.setSession(s) } catch { view.xr.setReferenceSpaceType("local"); await view.xr.setSession(s) } glasses = { mode }; bar.style.display = "none"; run.lead({ now: false }); view.setAnimationLoop(t => run.turn(t)) } catch (e) { console.warn(`the glasses could not be started: ${e.message}`) } }) }
    if (bar.children.length) root.append(bar);
  }
  return { ...run, draw };
}
/// One scene that does not change.
export function still(root, scene) { const s = space(root, {}, () => s.draw(scene)); s.go() }
