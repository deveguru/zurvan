// One line, from the middle outward, draws every face. Only its width changes. (After Claude Mellan, 1649.)
// Scrolling rewrites the line: what the pen has passed shows the next face, the rest still the one before.
const VERT = `#version 300 es
precision highp float;
in float n; uniform float count, turns, pen, reach; uniform vec2 size, middle, touch; uniform float push; uniform sampler2D from, to; out float at; out float far; flat out float half_;
void main() {
  float i = floor(n / 2.), side = mod(n, 2.) * 2. - 1., s = i / count, q = sqrt(s), a = q * turns * 6.2831853;
  vec2 d = vec2(cos(a), sin(a)); vec2 uv = .5 + d * q * .497;
  float tone = s < pen ? texture(to, uv).r : texture(from, uv).r;
  float pitch = 1. / turns, w = pitch * (.10 + .84 * tone) * .5;
  vec2 p = d * q; vec2 t = p - touch; float r = length(t); p += normalize(t + 1e-5) * push * .05 * exp(-r * r * 26.);
  // half the width in points of the screen, with one more for a soft edge: thin lines become faint instead of broken
  half_ = w * reach; float grow = half_ + 1.; far = side * grow; p += d * far / reach; at = s;
  vec2 px = middle + p * reach; gl_Position = vec4(px.x / size.x * 2. - 1., 1. - px.y / size.y * 2., 0., 1.);
}`;
const FRAG = `#version 300 es
precision highp float;
in float at; in float far; flat in float half_; uniform float pen, grown; uniform vec3 ink, gold; out vec4 o;
void main() { if (at > grown) discard; float near = smoothstep(.0045, 0., abs(at - min(pen, grown))) * step(.0005, pen) * step(pen, .9995); near = max(near, smoothstep(.006, 0., grown - at) * step(grown, .999)); float a = clamp(half_ + .5 - abs(far), 0., 1.) * clamp(half_ * 2., 0., 1.); a = max(a, near * clamp(1.2 - abs(far) * .6, 0., 1.)); o = vec4(mix(ink, gold, near) * a, a); }`;

export async function line(canvas, faces) {
  const g = canvas.getContext("webgl2", { antialias: false, alpha: true, premultipliedAlpha: true, powerPreference: "low-power" }); if (!g || g.getParameter(g.MAX_VERTEX_TEXTURE_IMAGE_UNITS) < 2) return null;
  const part = (k, s) => { const x = g.createShader(k); g.shaderSource(x, s); g.compileShader(x); if (!g.getShaderParameter(x, g.COMPILE_STATUS)) throw new Error(g.getShaderInfoLog(x)); return x };
  const p = g.createProgram(); g.attachShader(p, part(g.VERTEX_SHADER, VERT)); g.attachShader(p, part(g.FRAGMENT_SHADER, FRAG)); g.linkProgram(p); if (!g.getProgramParameter(p, g.LINK_STATUS)) throw new Error(g.getProgramInfoLog(p)); g.useProgram(p);
  const U = n => g.getUniformLocation(p, n), u = Object.fromEntries(["count", "turns", "pen", "reach", "size", "middle", "touch", "push", "from", "to", "grown", "ink", "gold"].map(n => [n, U(n)]));
  const tex = await Promise.all(faces.map(async f => { const i = new Image(); i.src = f; await i.decode(); const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); g.texImage2D(g.TEXTURE_2D, 0, g.R8, g.RED, g.UNSIGNED_BYTE, i); for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v); return t }));
  let count = 0; const s = { from: 0, to: 0, pen: 0, grown: 1, x: 0, y: 0, reach: 100, touch: [9, 9], push: 0 };
  const buf = g.createBuffer(), loc = g.getAttribLocation(p, "n"); g.bindBuffer(g.ARRAY_BUFFER, buf); g.enableVertexAttribArray(loc); g.vertexAttribPointer(loc, 1, g.FLOAT, false, 0, 0); g.uniform1i(u.from, 0); g.uniform1i(u.to, 1); g.uniform3f(u.ink, .965, .878, .71); g.uniform3f(u.gold, 1., .74, .25);
  g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA); let turns = 0;
  const draw = () => {
    const r = Math.min(devicePixelRatio || 1, 2), w = Math.round((s.box || canvas.clientWidth) * r), h = Math.round((s.box || canvas.clientHeight) * r); if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h }
    // about four points between two rounds: fine enough for a face, wide enough to see the line
    const t = Math.round(Math.max(76, Math.min(150, s.reach / (r > 1.4 ? 3.5 : 4.1)))); if (t !== turns) { turns = t; count = Math.round(turns * turns * 13); const a = new Float32Array(count * 2); for (let i = 0; i < a.length; i++) a[i] = i; g.bufferData(g.ARRAY_BUFFER, a, g.STATIC_DRAW) }
    g.viewport(0, 0, w, h); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT); g.uniform1f(u.count, count - 1); g.uniform1f(u.turns, turns); g.uniform1f(u.pen, s.pen); g.uniform1f(u.grown, s.grown); g.uniform1f(u.reach, s.reach * r); g.uniform2f(u.size, w, h); g.uniform2f(u.middle, s.x * r, s.y * r); g.uniform2f(u.touch, ...s.touch); g.uniform1f(u.push, s.push);
    g.activeTexture(g.TEXTURE0); g.bindTexture(g.TEXTURE_2D, tex[s.from]); g.activeTexture(g.TEXTURE1); g.bindTexture(g.TEXTURE_2D, tex[s.to]); g.drawArrays(g.TRIANGLE_STRIP, 0, Math.max(4, Math.ceil(count * Math.min(1, s.grown + .001)) * 2));
  };
  return { s, draw, get turns() { return turns } };
}
