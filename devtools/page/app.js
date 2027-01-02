"use strict";
const $ = id => document.getElementById(id);
const el = (tag, props, ...kids) => { const e = Object.assign(document.createElement(tag), props || {}); e.append(...kids); return e; };
const TAGS = {
  base: ["The game's own actors", "#8d99a8"],
  ootrr: ["Everything OOTRR adds or changes", "#ffffff"],
  enemy: ["Custom placed enemies", "#ff4d4d"],
  vanilla: ["Vanilla enemies", "#ff9db0"],
  gate: ["Gates", "#ff9f1a"],
  gold: ["Gold Skulltulas", "#ffd800"],
  skull: ["Other Skulltulas", "#d17bff"],
  other: ["OOTRR, other", "#3fd0ff"],
};
const FIXED = new Set(["enemy", "vanilla"]);
const COLOUR_ORDER = ["gate", "enemy", "gold", "skull", "other", "ootrr", "vanilla", "base"];
const LOOK = {
  xray: ["Actors through walls", true],
  labels: ["Names near the camera", true], boxes: ["Boxes round enemies", true], areas: ["Area trigger boxes", true], water: ["Water surfaces", false], mesh: ["Collision", true],
};
const NAMED_COLOUR = "#3cff9a";
const WALLS = {
  floor: ["Floor", "#7fa36b", true], steep: ["Steep slope", "#b08d57", true], wall: ["Wall", "#7086a8", true], ceiling: ["Ceiling", "#8c5a8a", false],
  moves: ["Moves or switches", "#d8b030", true], climb: ["Climbing surface", "#4fb3a5", true], hidden: ["Invisible wall", "#c77dd8", false],
  unknown: ["Not known to stop Link", "#c46a3a", true], soft: ["Doesn't stop Link", "#e673b8", false],
};
const WALL_BIT = Object.fromEntries(Object.keys(WALLS).map((k, i) => [k, 1 << i]));

const LABELS = { ootrr: "OOTRR name", loc: "RomFS localized", game: "Game's name", item: "Vanilla item", placed: "Placed item", hash: "Hash", none: "None" };
const VIS_KEY = "ootrr_map_vis_v1";
const VIS_DEF = { nodeSize: 1.0, shapes: false, cutActors: true, minimap: false, meshAlpha: 1.0, waterAlpha: 0.38, actorAlpha: 1.0, xrayAlpha: 0.38, boxAlpha: 1.0, linkAlpha: 0.85 };
function loadVis() {
  try {
    const raw = localStorage.getItem(VIS_KEY);
    if (!raw) return { ...VIS_DEF };
    const p = JSON.parse(raw);
    return { ...VIS_DEF, ...(p && typeof p === "object" ? p : {}) };
  } catch {
    return { ...VIS_DEF };
  }
}
function saveVis() {
  try { localStorage.setItem(VIS_KEY, JSON.stringify(S.vis)); } catch {}
}
const LOC_SUFFIXES = ["_Dictionary_Undefeated", "_Dictionary", "_Respawn", "_NoBake", "_Dream", "_Normal"];
function locNameOf(n) {
  const tbl = S.loc || (S.map && S.map.loc);
  if (!tbl || !n) return "";
  if (tbl[n]) return tbl[n];
  for (const suf of LOC_SUFFIXES) {
    if (n.endsWith(suf)) {
      const base = n.slice(0, -suf.length);
      if (tbl[base]) return tbl[base];
    }
  }
  return "";
}
const dataRows = r => (r.dn || []).map(d => S.map.named.src[d]);
const logicFirst = rows => [...rows.filter(s => s.lk), ...rows.filter(s => !s.lk)];
const distinct = list => [...new Set(list.filter(Boolean))];
const ootrrNames = r => distinct(logicFirst(dataRows(r)).map(s => s.lab));
function labelOf(r, kind = S.label) {
  if (kind === "none") return ["", false];
  if (kind === "game") return [r.n, false];
  if (kind === "loc") { const l = locNameOf(r.n); return l ? [l, false] : [r.n, true]; }
  if (kind === "hash") return r.h ? [r.h, false] : [r.n, true];
  if (kind === "placed") { const i = distinct(ootrrNames(r).map(placedItem)); return i.length ? [i.join(", "), false] : [r.n, true]; }
  const names = kind === "item" ? distinct(logicFirst(dataRows(r)).map(s => s.u ? "" : s.v)) : ootrrNames(r);
  if (!names.length) {
    const l = locNameOf(r.n);
    return l ? [l, !isEnemy(r.n)] : [r.n, !isEnemy(r.n)];
  }
  return [names[0] + (names.length > 1 ? ` (+${names.length - 1} more)` : ""), false];
}

const S = { label: "ootrr", maps: [], map: null, rows: [], shown: [], shownSet: new Set(), layerMatches: new Map(), tiles: [], mods: [], on: {}, modon: [], look: {}, q: "", cutOn: false, cut: 0, flOn: false, fl: 0, lo: 0, hi: 1, sel: -1, hover: -1, mode: "orbit",
  t: [0, 0, 0], d: 80, yaw: 0.6, pitch: -0.6, seq: 0, failed: [], empty: 0, loaded: 0, ms: 0, start: null,
  data: [], unmappable: [], dataOn: null, boxes: null, boxesWhy: "", boxesBusy: false, loc: null, locWhy: "", locBusy: false, water: null, waterMap: "", waterBusy: false, gameSeq: 0, multi: new Set(),
  vis: loadVis(), stack: { list: [], idx: 0, x: -999, y: -999, clientX: 0, clientY: 0 }, miniZoom: 1, miniBounds: null, miniArt: null };
for (const k in TAGS) S.on[k] = true;
for (const k of KINDS) S.on[kindTag(k.id)] = k.group === "Interesting" || k.id === "marker";
const allKeys = () => [...Object.keys(TAGS), ...KINDS.map(k => kindTag(k.id)), ...S.data.map(d => d.id)];
const tagLabel = t => t in TAGS ? TAGS[t][0] : KIND_BY_TAG[t] ? KIND_BY_TAG[t].label : dataLabel(t);
const dataLabel = id => { const d = S.data.find(x => x.id === id); return d ? d.label : id; };
for (const k in LOOK) S.look[k] = LOOK[k][1];
S.walls = Object.fromEntries(Object.keys(WALLS).map(k => [k, WALLS[k][2]]));
const wallMask = () => Object.keys(WALLS).reduce((m, k) => m | (S.walls[k] ? WALL_BIT[k] : 0), 0);

const cos = Math.cos, sin = Math.sin;
const fwd = () => [-sin(S.yaw) * cos(S.pitch), sin(S.pitch), -cos(S.yaw) * cos(S.pitch)];
const rightv = () => [cos(S.yaw), 0, -sin(S.yaw)];
function upv() { const f = fwd(), r = rightv(); return [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]]; }
const add = (a, b, k) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const eye = () => S.mode === "2d" ? [S.t[0], S.t[1] + 500, S.t[2]] : S.mode === "fly" ? S.t : add(S.t, fwd(), -S.d);
let FOV = 60 * Math.PI / 180;
function setFov(deg) {
  const d = Math.max(20, Math.min(120, Number(deg) || 60));
  FOV = d * Math.PI / 180;
  const el = $("fov");
  if (el && String(el.value) !== String(d)) el.value = String(d);
  if (typeof changed === "function") changed();
}
if ($("fov")) $("fov").addEventListener("change", e => setFov(e.target.value));
function frame() {
  const w = gl.canvas.width, h = gl.canvas.height, pov = window.OwlFlights ? window.OwlFlights.view() : null;
  if (S.mode === "2d" && !pov) {
    const e = [S.t[0], S.t[1] + 500, S.t[2]], f = [0, -1, 0], r = [cos(S.yaw), 0, -sin(S.yaw)], u = [-sin(S.yaw), 0, -cos(S.yaw)];
    const oh = Math.max(0.5, S.d * Math.tan(FOV / 2)), ow = oh * w / h, near = -4000, far = 6000, sz = 2 / (far - near);
    return { ortho: true, e, f, r, u, w, h, ow, oh, k: 1 / oh, ax: 1 / ow, near, far,
      m: new Float32Array([r[0] / ow, u[0] / oh, f[0] * sz, 0, r[1] / ow, u[1] / oh, f[1] * sz, 0, r[2] / ow, u[2] / oh, f[2] * sz, 0, 0, 0, -(far + near) / (far - near), 1]) };
  }
  const { e, f, r, u } = pov || { e: eye(), f: fwd(), r: rightv(), u: upv() };
  const k = 1 / Math.tan((pov ? pov.fov : FOV) / 2), near = pov || S.mode === "fly" ? 0.1 : Math.max(0.1, S.d * 0.01), far = 12000;
  return { ortho: false, e, f, r, u, w, h, k, ax: k * h / w, near, far,
    m: new Float32Array([r[0] * k * h / w, u[0] * k, f[0] * (far + near) / (far - near), f[0], r[1] * k * h / w, u[1] * k, f[1] * (far + near) / (far - near), f[1],
      r[2] * k * h / w, u[2] * k, f[2] * (far + near) / (far - near), f[2], 0, 0, -2 * far * near / (far - near), 0]) };
}
function project(F, p) {
  const v = sub(p, F.e), z = dot(v, F.f);
  if (F.ortho) return [(dot(v, F.r) / F.ow * 0.5 + 0.5) * F.w, (0.5 - dot(v, F.u) / F.oh * 0.5) * F.h, z];
  if (z < F.near) return null;
  return [(dot(v, F.r) * F.ax / z * 0.5 + 0.5) * F.w, (0.5 - dot(v, F.u) * F.k / z * 0.5) * F.h, z];
}

const gl = $("gl").getContext("webgl2", { antialias: true, preserveDrawingBuffer: false, powerPreference: "high-performance" });
function fail(text) { $("none").textContent = text; $("none").style.display = "block"; }
$("none").onclick = () => { $("none").style.display = "none"; };
if (!gl) { fail("This browser has no WebGL2, so the map can't be drawn."); throw new Error("no WebGL2"); }
function program(vs, fs) {
  const p = gl.createProgram();
  for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
    const s = gl.createShader(type); gl.shaderSource(s, "#version 300 es\nprecision highp float;\n" + src); gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    gl.attachShader(p, s);
  }
  gl.bindAttribLocation(p, 0, "a"); gl.bindAttribLocation(p, 1, "c"); gl.bindAttribLocation(p, 2, "sh"); gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  return new Proxy({ p }, { get: (o, n) => n === "p" ? o.p : (n in o ? o[n] : (o[n] = gl.getUniformLocation(p, n))) });
}
const hex = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16) / 255);
const vec = c => `vec3(${hex(c).map(v => v.toFixed(3)).join(",")})`;
const PM = program(`in vec4 a; uniform mat4 m; uniform vec3 lo, step_, e; out vec3 v; out float y; flat out int fl;
void main() { vec3 w = lo + a.xyz * step_; v = w - e; y = w.y; fl = int(a.w + 0.5); gl_Position = m * vec4(v, 1.0); }`,
`in vec3 v; in float y; flat in int fl; uniform float cut, flo, alpha; uniform int walls; out vec4 o;
void main() {
  if (y > cut || y < flo) discard;
  int s = fl & 3;
  vec3 n = normalize(cross(dFdx(v), dFdy(v))); if (dot(n, v) > 0.0) n = -n;
  float lit = 0.45 + 0.55 * abs(dot(n, normalize(vec3(0.35, 0.8, 0.5))));
  float up = gl_FrontFacing ? n.y : -n.y;
  int kind = s == 0 ? ${WALL_BIT.soft} : (fl & 32) != 0 ? ${WALL_BIT.hidden} : (fl & 16) != 0 ? ${WALL_BIT.climb} : s == 2 ? ${WALL_BIT.unknown} : (fl & 4) != 0 ? ${WALL_BIT.moves}
    : up > 0.766 ? ${WALL_BIT.floor} : up > 0.3 ? ${WALL_BIT.steep} : up < -0.3 ? ${WALL_BIT.ceiling} : ${WALL_BIT.wall};
  if ((walls & kind) == 0 || (up < -0.3 && (walls & ${WALL_BIT.ceiling}) == 0)) discard;
  vec3 c = up > 0.766 ? ${vec(WALLS.floor[1])} : up > 0.3 ? ${vec(WALLS.steep[1])} : up < -0.3 ? ${vec(WALLS.ceiling[1])} : ${vec(WALLS.wall[1])};
  if (kind == ${WALL_BIT.unknown}) c = mix(c, ${vec(WALLS.unknown[1])}, 0.7);
  else if (kind == ${WALL_BIT.moves}) c = mix(c, ${vec(WALLS.moves[1])}, 0.55);
  else if (kind == ${WALL_BIT.climb}) c = mix(c, ${vec(WALLS.climb[1])}, 0.7);
  else if (kind == ${WALL_BIT.hidden}) c = mix(c, ${vec(WALLS.hidden[1])}, 0.7);
  else if (kind == ${WALL_BIT.soft}) c = mix(c, ${vec(WALLS.soft[1])}, 0.5);
  float fog = clamp(length(v) / 3500.0, 0.0, 0.6);
  o = vec4(mix(c * lit, vec3(0.12, 0.14, 0.17), fog), alpha);
}`);
const PP = program(`in vec3 a; in vec4 c; in float sh; uniform mat4 m; uniform vec3 e; uniform float px; out vec3 col; flat out int vsh;
void main() { gl_Position = m * vec4(a - e, 1.0); gl_PointSize = px * (c.a > 0.75 ? 1.0 : c.a > 0.25 ? 0.6 : 1.7); col = c.rgb; vsh = int(sh + 0.5); }`,
`in vec3 col; flat in int vsh; uniform float alpha; uniform int useShapes; out vec4 o;
void main() {
  vec2 p = gl_PointCoord - 0.5;
  int sh = useShapes != 0 ? vsh : 0;
  bool edge = false;
  if (sh == 1) {
    float d = abs(p.x) + abs(p.y);
    if (d > 0.48) discard;
    edge = d > 0.36;
  } else if (sh == 2) {
    vec2 q = vec2(abs(p.x), -p.y + 0.08);
    if (q.y < -0.34 || q.x * 1.15 + q.y * 0.66 > 0.34) discard;
    edge = q.y < -0.24 || q.x * 1.15 + q.y * 0.66 > 0.25;
  } else if (sh == 3) {
    vec2 q = vec2(p.x, -p.y);
    float ang = atan(q.y, q.x);
    float r = length(q);
    float rad = 0.34 + 0.14 * cos(5.0 * ang - 1.5708);
    if (r > rad) discard;
    edge = r > rad * 0.73;
  } else if (sh == 4) {
    float d = max(abs(p.x), abs(p.y));
    if (d > 0.43) discard;
    edge = d > 0.32;
  } else if (sh == 5) {
    vec2 ap = abs(p);
    float d = max(ap.x * 0.866025 + ap.y * 0.5, ap.y);
    if (d > 0.44) discard;
    edge = d > 0.33;
  } else {
    float d = length(p);
    if (d > 0.5) discard;
    edge = d > 0.36;
  }
  o = vec4(edge ? col * 0.2 : col, alpha);
}`);
const PL = program(`in vec3 a; uniform mat4 m; uniform vec3 e; void main() { gl_Position = m * vec4(a - e, 1.0); }`, `out vec4 o; void main() { o = vec4(1.0, 1.0, 0.3, 1.0); }`);
const PB = program(`in vec3 a; in vec4 c; uniform mat4 m; uniform vec3 e; out vec3 col; void main() { gl_Position = m * vec4(a - e, 1.0); col = c.rgb; }`,
`in vec3 col; uniform float alpha; out vec4 o; void main() { o = vec4(col, alpha); }`);
const pointSet = () => {
  const p = { vao: gl.createVertexArray(), pos: gl.createBuffer(), col: gl.createBuffer(), shp: gl.createBuffer(), n: 0 };
  gl.bindVertexArray(p.vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, p.pos); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, p.col); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 4, gl.UNSIGNED_BYTE, true, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, p.shp); gl.enableVertexAttribArray(2); gl.vertexAttribPointer(2, 1, gl.FLOAT, false, 0, 0);
  return p;
};
const pts = pointSet(), ring = pointSet(), wire = pointSet();
const line = { vao: gl.createVertexArray(), buf: gl.createBuffer() };
gl.bindVertexArray(line.vao); gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
gl.bindVertexArray(null);

function boxSeen(F, c) {
  let l = 0, r = 0, t = 0, b = 0, n = 0;
  for (let i = 0; i < 8; i++) {
    const v = [c[i & 1 ? 5 : 2] - F.e[0], c[i & 2 ? 6 : 3] - F.e[1], c[i & 4 ? 7 : 4] - F.e[2]];
    const z = dot(v, F.f);
    if (F.ortho) {
      const x = dot(v, F.r), y = dot(v, F.u);
      if (x < -F.ow) l++; if (x > F.ow) r++; if (y > F.oh) t++; if (y < -F.oh) b++;
    } else {
      const x = dot(v, F.r) * F.ax, y = dot(v, F.u) * F.k;
      if (x < -z) l++; if (x > z) r++; if (y > z) t++; if (y < -z) b++; if (z < F.near) n++;
    }
  }
  return l < 8 && r < 8 && t < 8 && b < 8 && n < 8;
}
function draw() {
  const F = frame();
  gl.viewport(0, 0, F.w, F.h); gl.clearColor(0.12, 0.14, 0.17, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL); gl.depthMask(true); gl.disable(gl.BLEND);
  let drawn = 0;
  if (S.look.mesh && S.vis.meshAlpha > 0.001) {
    gl.useProgram(PM.p); gl.uniformMatrix4fv(PM.m, false, F.m); gl.uniform3fv(PM.e, F.e);
    gl.uniform1f(PM.cut, S.cutOn ? S.cut : 1e9); gl.uniform1f(PM.flo, S.cutOn && S.flOn ? S.fl : -1e9); gl.uniform1i(PM.walls, wallMask());
    gl.uniform1f(PM.alpha, S.vis.meshAlpha);
    if (S.vis.meshAlpha < 0.999) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
    for (const t of S.tiles) {
      const c = t.chunks.filter(k => boxSeen(F, k));
      if (!c.length) continue;
      gl.bindVertexArray(t.vao); gl.uniform3fv(PM.lo, t.lo); gl.uniform3fv(PM.step_, t.step);
      for (let i = 0; i < c.length;) {
        let n = c[i][1], j = i + 1;
        while (j < c.length && c[j][0] === c[i][0] + n) n += c[j++][1];
        gl.drawElements(gl.TRIANGLES, n, gl.UNSIGNED_INT, c[i][0] * 4); drawn += n / 3; i = j;
      }
    }
    if (S.vis.meshAlpha < 0.999) { gl.depthMask(true); gl.disable(gl.BLEND); }
  }
  if (S.look.water && S.water && S.water.length && S.vis.waterAlpha > 0.001) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, S.water, gl.DYNAMIC_DRAW);
    gl.vertexAttrib4f(1, 0.18, 0.62, 1.0, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform1f(PB.alpha, S.vis.waterAlpha); gl.drawArrays(gl.TRIANGLES, 0, S.water.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  const s = S.rows[S.sel];
  if (s && s.was && s.s.includes("moved")) {
    gl.useProgram(PL.p); gl.uniformMatrix4fv(PL.m, false, F.m); gl.uniform3fv(PL.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([...s.was.p, ...s.p]), gl.DYNAMIC_DRAW);
    gl.disable(gl.DEPTH_TEST); gl.drawArrays(gl.LINES, 0, 2); gl.enable(gl.DEPTH_TEST);
  }
  const ties = linkLines(F, s);
  if (ties.length && S.vis.linkAlpha > 0.001) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, ties, gl.DYNAMIC_DRAW); gl.vertexAttrib4f(1, 0.55, 0.85, 1, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    if (S.look.xray && S.vis.xrayAlpha > 0.001) { gl.disable(gl.DEPTH_TEST); gl.uniform1f(PB.alpha, Math.min(S.vis.linkAlpha, S.vis.xrayAlpha)); gl.drawArrays(gl.LINES, 0, ties.length / 3); gl.enable(gl.DEPTH_TEST); }
    gl.uniform1f(PB.alpha, S.vis.linkAlpha); gl.drawArrays(gl.LINES, 0, ties.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  const sbox = s ? selectedBoxLines(s) : null;
  if (sbox && sbox.length && S.vis.boxAlpha > 0.001) {
    gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e); gl.bindVertexArray(line.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, line.buf); gl.bufferData(gl.ARRAY_BUFFER, sbox, gl.DYNAMIC_DRAW); gl.vertexAttrib4f(1, 1, 0.68, 0.2, 1);
    gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    if (S.vis.xrayAlpha > 0.001) { gl.disable(gl.DEPTH_TEST); gl.uniform1f(PB.alpha, Math.min(S.vis.boxAlpha, S.vis.xrayAlpha)); gl.drawArrays(gl.LINES, 0, sbox.length / 3); gl.enable(gl.DEPTH_TEST); }
    gl.uniform1f(PB.alpha, S.vis.boxAlpha); gl.drawArrays(gl.LINES, 0, sbox.length / 3);
    gl.depthMask(true); gl.disable(gl.BLEND);
  }
  const sz = Math.max(0.5, Math.min(2.5, Number(S.vis.nodeSize) || 1));
  for (const [set, px, mainAlpha] of [[wire, 0, S.vis.boxAlpha], [ring, 20, S.vis.actorAlpha], [pts, 11, S.vis.actorAlpha]]) {
    if (!set.n || mainAlpha <= 0.001) continue;
    const G = px ? PP : PB, shape = px ? gl.POINTS : gl.LINES;
    gl.useProgram(G.p); gl.uniformMatrix4fv(G.m, false, F.m); gl.uniform3fv(G.e, F.e);
    if (px) { gl.uniform1f(G.px, px * sz * devicePixelRatio); gl.uniform1i(G.useShapes, S.vis.shapes ? 1 : 0); }
    gl.bindVertexArray(set.vao);
    if (S.look.xray && S.vis.xrayAlpha > 0.001) {
      gl.disable(gl.DEPTH_TEST); gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.uniform1f(G.alpha, Math.min(mainAlpha, S.vis.xrayAlpha)); gl.drawArrays(shape, 0, set.n);
      gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.disable(gl.BLEND);
    }
    if (mainAlpha < 0.999) { gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); }
    gl.uniform1f(G.alpha, mainAlpha); gl.drawArrays(shape, 0, set.n);
    if (mainAlpha < 0.999) { gl.depthMask(true); gl.disable(gl.BLEND); }
  }
  if (window.OwlFlights) window.OwlFlights.drawLines(F);
  gl.bindVertexArray(null);
  labels(F);
  if (window.OwlFlights) window.OwlFlights.drawMarks(F, l2);
  drawMinimap(F);
  return drawn;
}
const l2 = $("labels").getContext("2d");
function labels(F) {
  l2.clearRect(0, 0, F.w, F.h);
  S.drawnLabels = [];
  const boxOf = (r, p, strong) => {
    const [name, dim] = labelOf(r);
    if (!name) return null;
    l2.font = `${(strong ? 13 : 11) * devicePixelRatio}px system-ui, sans-serif`;
    const t = name + (r.s && !r.s.includes("edited") ? ` (${r.s.join(", ")})` : ""), w = l2.measureText(t).width, x = p[0] + 9 * devicePixelRatio, y = p[1] + 4 * devicePixelRatio;
    return { r, t, dim, strong, x, y, w };
  };
  const put = b => {
    l2.font = `${(b.strong ? 13 : 11) * devicePixelRatio}px system-ui, sans-serif`;
    l2.fillStyle = b.strong ? "#000d" : "#0008"; l2.fillRect(b.x - 3, b.y - 12 * devicePixelRatio, b.w + 6, 16 * devicePixelRatio);
    l2.fillStyle = b.dim ? (b.strong ? "#b8c0cc" : "#7d8794") : b.strong ? "#fff" : TAGS[b.r.col][1]; l2.fillText(b.t, b.x, b.y);
    S.drawnLabels.push({ text: b.t, dim: b.dim, strong: b.strong });
  };
  if (S.look.labels && S.map && S.label !== "none") {
    const near = [];
    const maxD = F.ortho ? 1e9 : 60;
    if (!F.ortho || S.d < 140) {
      for (const i of S.shown) { const r = S.rows[i]; if (visibleY(r)) { const p = project(F, r.p); if (p && p[2] < maxD && p[0] > 0 && p[0] < F.w && p[1] > 0 && p[1] < F.h) near.push([p, r, labelOf(r)[1] ? 1 : 0]); } }
    }
    near.sort((a, b) => a[2] - b[2] || a[0][2] - b[0][2]);
    const taken = [];
    for (const [p, r] of near.slice(0, 150)) {
      if (taken.length >= 40) break;
      const b = boxOf(r, p, false);
      if (!b || taken.some(q => b.x < q.x + q.w + 8 && q.x < b.x + b.w + 8 && Math.abs(q.y - b.y) < 16 * devicePixelRatio)) continue;
      taken.push(b); put(b);
    }
    if (typeof EM === "object" && EM && EM.open && EM.name === S.map.name && !EM.why && Array.isArray(EM.rows)) {
      const seenHashes = new Set(taken.map(b => b.r && b.r.h).filter(Boolean));
      const emNear = [];
      for (const r of EM.rows) {
        if (!r || !r.pos || (typeof emShown === "function" && !emShown(r))) continue;
        if (r.hash && seenHashes.has(r.hash)) continue;
        if (!visibleY({ p: r.pos })) continue;
        const p = project(F, r.pos);
        if (p && p[2] < 60 && p[0] > 0 && p[0] < F.w && p[1] > 0 && p[1] < F.h) emNear.push([p, r]);
      }
      emNear.sort((a, b) => a[0][2] - b[0][2]);
      for (const [p, r] of emNear) {
        if (taken.length >= 60) break;
        const kinfo = Array.isArray(EM.kinds) ? EM.kinds.find(k => k.kind === r.kind) : null;
        const baseName = S.label === "game" ? r.kind : (kinfo && kinfo.name ? kinfo.name : r.kind);
        const isG = typeof emGuard === "function" && emGuard(r);
        const t = isG ? `${baseName} [guard]` : baseName;
        l2.font = `${11 * devicePixelRatio}px system-ui, sans-serif`;
        const w = l2.measureText(t).width, x = p[0] + 9 * devicePixelRatio, y = p[1] + 4 * devicePixelRatio;
        if (taken.some(q => x < q.x + q.w + 8 && q.x < x + w + 8 && Math.abs(q.y - y) < 16 * devicePixelRatio)) continue;
        const col = isG ? (typeof EM_GUARD === "string" ? EM_GUARD : "#ff9f1a") : ((typeof EM_COLOUR === "object" && typeof emOrigin === "function" && EM_COLOUR[emOrigin(r)]) || "#f08c40");
        l2.fillStyle = "#0008"; l2.fillRect(x - 3, y - 12 * devicePixelRatio, w + 6, 16 * devicePixelRatio);
        l2.fillStyle = col; l2.fillText(t, x, y);
        const b = { r: { col: "enemy" }, t, dim: false, strong: false, x, y, w };
        taken.push(b);
        S.drawnLabels.push({ text: t, dim: false, strong: false });
      }
    }
  }
  for (const i of new Set([S.sel, S.hover])) {
    const r = S.rows[i]; if (!r || !S.shown.includes(i)) continue;
    const p = project(F, r.p); if (!p) continue;
    l2.strokeStyle = "#fff"; l2.lineWidth = 2 * devicePixelRatio; l2.beginPath(); l2.arc(p[0], p[1], 10 * devicePixelRatio, 0, 7); l2.stroke(); const b = boxOf(r, p, true); if (b) put(b);
  }
  if (S.multi && S.multi.size) {
    l2.strokeStyle = "#ff9f1a"; l2.lineWidth = 2.5 * devicePixelRatio;
    for (const mi of S.multi) {
      const mr = S.rows[mi]; if (!mr) continue;
      const mp = project(F, mr.p); if (!mp) continue;
      l2.beginPath(); l2.arc(mp[0], mp[1], 12 * devicePixelRatio, 0, 7); l2.stroke();
    }
  }
  drawEnemyDots(F, l2); drawGs(F, l2); drawSilver(F, l2); if (typeof drawHazards === "function") drawHazards(F, l2); if (window.LogicEditor && window.LogicEditor.drawUncovered) window.LogicEditor.drawUncovered(F, l2); compass(F); drawLink(F);
  if (S.ground) { const p = project(F, S.ground); if (p) { l2.strokeStyle = "#ff0"; l2.lineWidth = 2 * devicePixelRatio; l2.beginPath(); l2.moveTo(p[0] - 9, p[1]); l2.lineTo(p[0] + 9, p[1]); l2.moveTo(p[0], p[1] - 9); l2.lineTo(p[0], p[1] + 9); l2.stroke(); } }
}
const AXES = [[[1, 0, 0], "+X", "#ff8080"], [[0, 1, 0], "+Y", "#9be38a"], [[0, 0, 1], "+Z", "#80b8ff"]];
function compass(F) {
  const k = devicePixelRatio, x = F.w - 140 * k, y = F.h - 60 * k;
  l2.fillStyle = "#0009"; l2.beginPath(); l2.arc(x, y, 52 * k, 0, 7); l2.fill();
  l2.font = `bold ${12 * k}px system-ui, sans-serif`; l2.textAlign = "center"; l2.textBaseline = "middle"; l2.lineWidth = 2 * k;
  for (const [a, name, colour] of AXES) {
    const [dx, dy] = axisOnScreen(F, a);
    l2.strokeStyle = l2.fillStyle = colour;
    l2.beginPath(); l2.moveTo(x, y); l2.lineTo(x + dx * 30 * k, y + dy * 30 * k); l2.stroke();
    if (Math.hypot(dx, dy) > 0.2) l2.fillText(name, x + dx * 41 * k, y + dy * 41 * k);
  }
  l2.textAlign = "left"; l2.textBaseline = "alphabetic";
}
const axisOnScreen = (F, a) => [dot(a, F.r), -dot(a, F.u)];
const inCut = y => !S.cutOn || (y <= S.cut + 2 && (!S.flOn || y >= S.fl - 2));
const visibleY = r => !S.vis.cutActors || inCut(r.p[1]);

let dirty = true, last = 0;
const keys = new Set();
const touch = () => { dirty = true; };
function size() {
  const w = Math.max(1, Math.round($("view").clientWidth * devicePixelRatio)), h = Math.max(1, Math.round($("view").clientHeight * devicePixelRatio));
  for (const c of [$("gl"), $("labels")]) if (c.width !== w || c.height !== h) { c.width = w; c.height = h; dirty = true; }
}
function move(dt) {
  const k = { w: [0, 1], s: [0, -1], a: [-1, 0], d: [1, 0] };
  let x = 0, z = 0, y = 0;
  for (const n in k) if (keys.has(n)) { x += k[n][0]; z += k[n][1]; }
  if (keys.has("e")) y++; if (keys.has("q")) y--;
  if (!x && !y && !z) return;
  const speed = (S.mode === "fly" ? 18 : Math.max(8, S.d * 0.6)) * (keys.has("shift") ? 5 : 1) * dt;
  if (S.mode === "2d") {
    const r = [cos(S.yaw), 0, -sin(S.yaw)], u = [-sin(S.yaw), 0, -cos(S.yaw)];
    S.t = add(add(S.t, r, x * speed), u, z * speed);
    if (y) S.d = Math.max(0.5, Math.min(6000, S.d * Math.pow(1.6, -y * dt)));
    changed();
    return;
  }
  const f = S.mode === "fly" ? fwd() : [-sin(S.yaw), 0, -cos(S.yaw)];
  S.t = add(add(add(S.t, f, z * speed), rightv(), x * speed), [0, 1, 0], y * speed);
  changed();
}
function loop(now) {
  move(Math.min(0.1, (now - last) / 1000)); last = now; size();
  if (dirty) { dirty = false; const a = performance.now(); S.drawn = draw(); S.ms = performance.now() - a; status(); }
  requestAnimationFrame(loop);
}
function bench(n = 60) {
  size(); const px = new Uint8Array(4), t = []; let d = 0;
  for (let i = 0; i < n; i++) { const a = performance.now(); S.yaw += 0.0001; d = draw(); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); t.push(performance.now() - a); }
  t.sort((a, b) => a - b); dirty = true;
  return { frames: n, median_ms: +t[n >> 1].toFixed(2), worst_ms: +t[n - 1].toFixed(2), triangles: d, canvas: [gl.canvas.width, gl.canvas.height] };
}

function addTile(id, buf) {
  const dv = new DataView(buf);
  if (dv.getUint32(0, false) !== 0x4D565431) throw new Error("not a tile of the viewer");
  const ln = dv.getUint32(4, true), h = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 8, ln)));
  if (!h.tris) return null;
  const t = { id, lo: h.lo, step: h.step, chunks: h.chunks, tris: h.tris, v: new Uint16Array(buf, 8 + ln, h.verts * 4), ix: new Uint32Array(buf, 8 + ln + h.verts * 8, h.tris * 3),
    surfs: h.surfs || null, surfnote: h.surfnote || "", sf: h.surfs ? new Uint16Array(buf, 8 + ln + h.verts * 8 + h.tris * 12, h.tris) : null };
  t.vao = gl.createVertexArray(); t.vb = gl.createBuffer(); t.ib = gl.createBuffer();
  gl.bindVertexArray(t.vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, t.vb); gl.bufferData(gl.ARRAY_BUFFER, t.v, gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 4, gl.UNSIGNED_SHORT, false, 8, 0);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, t.ib); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, t.ix, gl.STATIC_DRAW);
  gl.bindVertexArray(null);
  return t;
}
function drop() { for (const t of S.tiles) { gl.deleteVertexArray(t.vao); gl.deleteBuffer(t.vb); gl.deleteBuffer(t.ib); } S.tiles = []; }
async function openMap(name, view, keep) {
  const seq = ++S.seq, began = performance.now();
  if (S.check && !keep) { const c = typeof P !== "undefined" && P.byName.get(S.check); if (!c || !c.maps.includes(name)) S.check = ""; }
  if (typeof svOnMapChange === "function") svOnMapChange("");
  if (typeof hzOnMapChange === "function") hzOnMapChange("");
  if (window.LogicEditor && window.LogicEditor.onMapChange) window.LogicEditor.onMapChange("");
  if (window.EditorModes && window.EditorModes.onMapChange) window.EditorModes.onMapChange("");
  drop(); S.map = null; S.rows = []; S.shown = []; S.shownSet = new Set(); S.layerMatches = new Map(); S.sel = S.hover = -1; S.ground = null; S.failed = []; S.empty = S.loaded = 0; S.loadMs = 0; S.wait = name; S.water = null; S.waterMap = ""; S.miniBounds = null; S.miniZoom = 1; S.miniArt = null; hideStackPop(); S.stack.list = [];
  $("card").style.display = $("none").style.display = "none"; listMaps(); rebuild(); absentShow(); loadMinimapArt(name, seq);
  let m;
  try { m = await get("/api/map?name=" + encodeURIComponent(name)); } catch (e) { if (seq === S.seq) { S.wait = ""; listMaps(); fail(`${name} can't be shown: ${e.message}`); status(); } return; }
  if (seq !== S.seq) return;
  S.map = m; S.rows = m.rows; S.wait = "";
  for (const r of S.rows) { r.col = COLOUR_ORDER.find(t => r.tags.includes(t)); r.kind = kindOfRow(r); }
  kindCheck();
  const ps = S.rows.map(r => r.p), mid = k => { const v = ps.map(p => p[k]).sort((a, b) => a - b); return v.length ? v[v.length >> 1] : 0; };
  const st = S.rows.find(r => r.n === "StartPos");
  S.start = { t: st ? st.p.slice() : [mid(0), mid(1), mid(2)], d: 70, yaw: 0.6, pitch: -0.7, mode: "orbit" };
  Object.assign(S, view || S.start); S.t = S.t.slice();
  const ys = ps.map(p => p[1]).sort((a, b) => a - b);
  S.lo = ys.length ? ys[0] - 5 : 0; S.hi = ys.length ? ys[ys.length - 1] + 20 : 100;
  if (!(S.cutOn && S.cut >= S.lo && S.cut <= S.hi)) { S.cutOn = false; S.cut = S.hi; }
  if (!(S.cutOn && S.flOn && S.fl >= S.lo && S.fl < S.cut)) { S.flOn = false; S.fl = S.lo; }
  cutShow(); rebuild(); showMods(); notes(); absentShow(); modeShow(); changed(); needLoc();
  if (typeof svOnMapChange === "function") svOnMapChange(m.name);
  if (typeof hzOnMapChange === "function") hzOnMapChange(m.name);
  if (window.LogicEditor && window.LogicEditor.onMapChange) window.LogicEditor.onMapChange(m.name);
  if (window.EditorModes && window.EditorModes.onMapChange) window.EditorModes.onMapChange(m.name);
  const mid2 = t => t.tile && m.tiles.length > 1 ? Math.hypot(t.at[0] + 125 - S.t[0], t.at[2] + 125 - S.t[2]) : 0;
  const todo = m.tiles.slice().sort((a, b) => mid2(a) - mid2(b));
  const batch = m.tiles.length > 64 ? 8 : 4;
  const work = async () => {
    while (seq === S.seq && todo.length) {
      const ids = todo.splice(0, batch).map(t => t.id);
      let got;
      try { got = await fetchTiles(name, ids, () => seq === S.seq); }
      catch (e) { got = ids.map(id => ({ id, why: e.message })); }
      if (seq !== S.seq) return;
      for (const g of got) {
        if (g.why) S.failed.push(g.why);
        else { const x = addTile(g.id, g.buf); if (x) { S.tiles.push(x); S.miniBounds = null; } else S.empty++; }
        S.loaded++;
      }
      touch(); status();
    }
  };
  await Promise.all(Array.from({ length: PARALLEL }, work));
  if (seq !== S.seq) return;
  S.loadMs = performance.now() - began;
  if (!S.tiles.length) fail(`NO COLLISION FOR THIS MAP. Its actors are shown, its ground isn't. ${S.failed[0] || "The game's collision file holds no triangle."}`);
  else if (S.failed.length) fail(`ONLY PART OF THIS MAP'S GROUND IS SHOWN: ${S.failed.length} of its ${m.tiles.length} tiles can't be read. All its actors are shown. (Click to hide this.)`);
  notes(); touch(); status();
}
function absentShow() {
  const m = S.map && S.map.named, box = $("absent");
  if (!S.dataReady || !S.data.length) { box.style.display = "none"; return; }
  box.style.display = "block";
  const line = t => el("div", { textContent: t }), item = t => el("li", { textContent: t });
  const lines = [], rows = [];
  const g = m && m.logic;
  if (g) lines.push(line(g.known ? `${g.with} of ${g.with + g.without} data rows of this map have a logic entry, ${g.without} have none` : "The logic can't be read (see the notes): no check shows what it needs"));
  if (m) for (const a of m.absent) {
    const s = m.src[a.d];
    rows.push(item(`${a.f.filter(f => f !== "named").map(dataLabel).join(", ") || "OOTRR's own names"}: ${s.n}${s.v ? " (" + s.v + ")" : ""} [${s.k}, ${s.f}]${s.t ? " - " + s.t : ""}`));
  }
  const kinds = [...new Set(S.unmappable.map(u => u.k))];
  const un = k => el("ol", {}, ...S.unmappable.filter(u => k === undefined || u.k === k).map(u => item(`${u.f.filter(f => f !== "named").map(dataLabel).join(", ") || "OOTRR's own names"}: ${u.n} [${u.k}, ${u.file}]`)));
  const none = el("details", {}, el("summary", { textContent: `Not on any map (${S.unmappable.length})` }), el("div", { className: "soft", textContent: "These data rows have no actor and no map at all, so no map can show them. They are the same on every map." }),
    ...(kinds.length > 1 ? kinds.flatMap(k => [el("div", { className: "soft", textContent: `${k} (${S.unmappable.filter(u => u.k === k).length})` }), un(k)]) : [un()]));
  box.replaceChildren(el("summary", { textContent: `Named by the data, not placed on this map (${m ? m.absent.length : 0})` }),
    ...lines, ...(m ? (rows.length ? [el("ol", {}, ...rows)] : [line("none: every row of the data that belongs to this map has an actor on it")]) : [line("no map is open")]),
    none);
}
function notes() {
  const out = [...(S.notes || []), ...(S.map ? S.map.notes : [])];
  if (S.failed.length) out.unshift(`No collision for ${S.failed.length} of ${S.map.tiles.length} ${S.map.tiles.length > 1 ? "tiles" : "files"}: ${[...new Set(S.failed)].slice(0, 3).join(" | ")}`);
  if (S.empty) out.unshift(`${S.empty} of ${S.map.tiles.length} tiles hold no triangle`);
  if (S.boxesWhy) out.unshift(S.boxesWhy);
  if (S.locWhy) out.unshift(S.locWhy);
  const seen = S.rows.filter(r => r.m !== undefined).length, said = S.map ? S.map.totals.reduce((n, t) => n + t.rows, 0) : 0;
  if (seen !== said) out.unshift(`The comparison found ${said} OOTRR rows and ${seen} arrived: some are missing from the page`);
  $("notes").replaceChildren(...out.map(t => el("div", { textContent: t })));
  $("notesum").textContent = `Notes (${out.length})`; $("notebox").style.display = out.length ? "" : "none";
}

const markOf = r => { const n = ootrrNames(r), out = []; if (P.seedChecks && n.some(x => P.seedChecks.has(x))) out.push("check");
  if (P.reached && n.some(x => P.reached.has(x))) out.push("reach"); if (S.foundChecks && (n.some(x => S.foundChecks.has(x)) || dataRows(r).some(s => S.foundChecks.has(`${s.k}:${r.h}`)))) out.push("got"); return out; };
const modOn = i => S.modon[i] !== false;
function kindCheck() {
  const base = S.rows.filter(r => r.tags.includes("base")), seen = {};
  for (const r of base) seen[r.kind] = (seen[r.kind] || 0) + 1;
  const sum = KINDS.reduce((s, k) => s + (seen[k.id] || 0), 0);
  S.kindSum = { rows: base.length, sum, ok: sum === base.length };
  if (!S.kindSum.ok) console.warn(`mapview: the sub-type counts add up to ${sum}, but the map has ${base.length} game actors`, seen);
  else console.info(`mapview: sub-type counts add up to ${sum} of ${base.length} game actors`);
}
function rowTags(r) {
  const nf = [...(r.nf || []), ...markOf(r)], own = r.tags.map(t => t === "base" ? kindTag(r.kind) : t);
  if (r.m !== undefined) return modOn(r.m) ? [...own, ...nf] : [];
  if ((r.by || []).some(modOn)) return [];
  return Object.keys(r.gate || {}).some(i => modOn(+i)) ? [...own, "gate", ...nf] : [...own, ...nf];
}
const isData = t => !(t in TAGS) && !isKindTag(t);
function fillSet(set, pos, col, shp) {
  const n = pos.length / 3;
  gl.bindBuffer(gl.ARRAY_BUFFER, set.pos); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(pos), gl.DYNAMIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, set.col); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(col), gl.DYNAMIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, set.shp); gl.bufferData(gl.ARRAY_BUFFER, shp ? new Float32Array(shp) : new Float32Array(n), gl.DYNAMIC_DRAW);
  set.n = n;
}
function shapeOfActor(r, tags) {
  if (tags.includes("gold") || tags.includes("skull")) return 3;
  if (tags.includes("enemy") || tags.includes("vanilla") || r.kind === "enemy") return 2;
  if (tags.includes("gate") || r.kind === "door" || r.kind === "trigger" || r.kind === "airwall") return 4;
  if (r.kind === "item" || tags.includes("chests") || tags.includes("freestanding") || tags.includes("pots")) return 1;
  if (r.kind === "npc" || tags.includes("cows") || tags.includes("scrubs") || tags.includes("shops")) return 5;
  return 0;
}
const isEnemy = n => n.startsWith("Enemy_");
function actorQueryCtx(r, tags) {
  const names = ootrrNames(r), src = dataRows(r), loc = locNameOf(r.n);
  const t = tags || rowTags(r);
  const drops = [r.drop, r.dtab, r.dsub, r.dchk, ...names.map(placedItem), ...src.map(s => s.u ? "" : s.v)];
  const kinds = [r.kind, kindLabel(r.kind), ...src.map(s => s.k)];
  if (window.MapQuery && window.MapQuery.makeContext) {
    return window.MapQuery.makeContext({
      gyaml: r.n, loc, ootrr: [...names, r.check, ...src.flatMap(s => [s.n, s.o])],
      banc: r.bn || "", inst: r.in || "", was: r.was && r.was.n, hash: r.h || "",
      map: S.map ? S.map.name : "", area: S.map ? S.map.area : "",
      kinds, drops, tags: t, files: [r.f || ""]
    });
  }
  return null;
}
const searchText = r => {
  const names = ootrrNames(r), src = dataRows(r);
  return [r.n, locNameOf(r.n), r.bn, r.in, r.h, r.check, kindLabel(r.kind), r.was && r.was.n, labelOf(r)[0], ...names, ...names.map(placedItem), ...src.flatMap(s => [s.n, s.o])].filter(Boolean).join("\n").toLowerCase();
};
const isArea = n => n === "Area" || n.endsWith("Area") || n.startsWith("Area") || n.includes("AirWall");
function areaBox(r) {
  if (!r || !r.sc || r.sc.length !== 3 || !isArea(r.n)) return null;
  const [sx, sy, sz] = r.sc.map(v => Math.max(0.25, Math.abs(v)));
  return [[-sx, -sy, -sz], [sx, sy, sz]];
}
function selectedBoxLines(r) {
  const b = areaBox(r) || enemyBox(r);
  return b ? new Float32Array(boxLines(r, b)) : null;
}
function enemyBox(r) {
  const b = S.boxes; if (!b || !isEnemy(r.n)) return null;
  const own = r.m !== undefined && b.mods[r.m]; return (own && own[r.n]) || b.game[r.n] || null;
}
function emKindBox(kind) {
  const b = S.boxes;
  if (b && b.game && b.game[kind]) return b.game[kind];
  const k = EM.kinds && EM.kinds.find(x => x.kind === kind);
  if (k && k.base && b && b.game && b.game[k.base]) return b.game[k.base];
  if (k && k.radius > 0 && k.height > 0) return [[-k.radius, 0, -k.radius], [k.radius, k.height, k.radius]];
  return null;
}
function turned(v, r) {
  const [cx, cy, cz] = r.map(cos), [sx, sy, sz] = r.map(sin);
  const y1 = cx * v[1] - sx * v[2], z1 = sx * v[1] + cx * v[2], x2 = cy * v[0] + sy * z1, z2 = cy * z1 - sy * v[0];
  return [cz * x2 - sz * y1, sz * x2 + cz * y1, z2];
}
const EDGES = [0, 1, 2, 3].flatMap(i => [[i, i | 4]]).concat([0, 1, 4, 5].map(i => [i, i | 2]), [0, 2, 4, 6].map(i => [i, i | 1]));
function boxLines(r, b) {
  const at = [0, 1, 2, 3, 4, 5, 6, 7].map(i => add(r.p, turned([b[i & 1][0], b[i >> 1 & 1][1], b[i >> 2][2]], r.r && r.r.length === 3 ? r.r : [0, 0, 0]), 1));
  return EDGES.flatMap(([i, j]) => [...at[i], ...at[j]]);
}
async function needBoxes() {
  if (S.boxes || S.boxesBusy || !S.dataReady) return;
  const seq = S.gameSeq; S.boxesBusy = true; S.boxesWhy = "";
  try { const b = await get("/api/boxes"); if (seq === S.gameSeq) S.boxes = b; } catch (e) { if (seq === S.gameSeq) { S.boxes = { game: {}, mods: [] }; S.boxesWhy = `The enemies' sizes can't be read, so no box is drawn: ${e.message}`; } }
  S.boxesBusy = false;
  if (seq !== S.gameSeq) return needBoxes();
  notes(); rebuild();
}
async function needLoc() {
  if (S.loc || S.locBusy || !S.dataReady) return;
  const seq = S.gameSeq; S.locBusy = true; S.locWhy = "";
  try {
    const j = await get("/api/romfs/loc");
    if (seq === S.gameSeq) {
      S.loc = j && j.loc ? j.loc : {};
      if (j && Array.isArray(j.unread) && j.unread.length) {
        S.locWhy = `Some localized name files couldn't be read (${j.unread.length}): ${j.unread.slice(0, 3).join(" | ")}`;
      }
    }
  } catch (e) {
    if (seq === S.gameSeq) {
      S.loc = {};
      S.locWhy = `Localized actor names can't be read: ${e.message}`;
    }
  }
  S.locBusy = false;
  if (seq !== S.gameSeq) return needLoc();
  notes(); rebuild();
  if (S.sel >= 0 && S.rows[S.sel]) select(S.sel);
  if (window.MapActorsPanel && window.MapActorsPanel.refresh) window.MapActorsPanel.refresh();
}
async function needWater() {
  if (!S.map || S.waterBusy || S.waterMap === S.map.name) return;
  const name = S.map.name;
  S.waterBusy = true;
  try {
    const j = await get("/api/water?map=" + encodeURIComponent(name) + "&mesh=1");
    if (S.map && S.map.name === name) {
      S.water = Array.isArray(j.tris) && j.tris.length ? new Float32Array(j.tris) : new Float32Array(0);
      S.waterMap = name;
      touch();
    }
  } catch (_) {
    if (S.map && S.map.name === name) { S.water = new Float32Array(0); S.waterMap = name; }
  } finally {
    S.waterBusy = false;
  }
}
function rebuild() {
  if (S.look.boxes) needBoxes();
  if (S.look.water) needWater();
  const n = Object.fromEntries(allKeys().map(k => [k, 0])), tot = { ...n }, qRaw = S.q.trim(), q = qRaw.toLowerCase();
  const ast = window.MapQuery && qRaw ? window.MapQuery.parseQuery(qRaw) : null;
  const allLayers = window.MapQuery ? window.MapQuery.getLayers() : [];
  const activeLayers = allLayers.filter(l => l.enabled !== false && l.ast);
  const isolate = !!(window.MapQuery && window.MapQuery.getIsolate() && activeLayers.length);
  const layerCounts = Object.fromEntries(allLayers.map(l => [l.id, 0]));
  const pos = [], col = [], shp = [], rpos = [], rcol = [], rshp = [], rc = hex(NAMED_COLOUR), wpos = [], wcol = [];
  S.shown = []; S.layerMatches = new Map();
  let found = 0, unnamed = 0, above = 0, noBox = 0, byOrigin = 0;
  S.rows.forEach((r, i) => {
    const tags = rowTags(r); for (const t of tags) tot[t]++;
    const ctx = (ast || allLayers.length) ? actorQueryCtx(r, tags) : null;
    const hits = [];
    if (ctx && allLayers.length) {
      for (const ly of allLayers) {
        if (ly.ast && window.MapQuery.evalQuery(ly.ast, ctx)) {
          layerCounts[ly.id]++;
          if (ly.enabled !== false) hits.push(ly);
        }
      }
    }
    if (hits.length) S.layerMatches.set(i, hits);
    const qMatch = !qRaw || (ast && ctx ? window.MapQuery.evalQuery(ast, ctx) : searchText(r).includes(q));
    if (qMatch) { for (const t of tags) n[t]++; }
    const forced = hits.length > 0;
    if (isolate && !forced) return;
    if (!forced) {
      if (!qMatch) { if (tags.some(t => S.on[t])) unnamed++; return; }
      if (!tags.some(t => S.on[t])) return;
      if (emBuiltHidden(r, tags)) { byOrigin++; return; }
    }
    if (!visibleY(r)) { above++; return; }
    found++; r.col = COLOUR_ORDER.find(t => tags.includes(t)) || "base"; S.shown.push(i);
    const sh = shapeOfActor(r, tags);
    pos.push(...r.p); shp.push(sh);
    const c = forced ? hex(hits[0].color) : hex(TAGS[r.col][1]);
    if (!forced && tags.includes("got")) { c[0] *= 0.45; c[1] *= 0.45; c[2] *= 0.45; }
    col.push(c[0] * 255, c[1] * 255, c[2] * 255, forced ? 255 : r.col === "base" ? 128 : 255);
    if (S.look.boxes && S.boxes && !S.boxesWhy && isEnemy(r.n)) {
      const b = enemyBox(r);
      if (!b) noBox++; else { const l = boxLines(r, b); wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(c[0] * 255, c[1] * 255, c[2] * 255, 255); }
    }
    if (S.look.areas && isArea(r.n)) {
      const ab = areaBox(r);
      if (ab) { const l = boxLines(r, ab); wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(94, 200, 255, 190); }
    }
    if (forced) {
      rpos.push(...r.p); rcol.push(c[0] * 255, c[1] * 255, c[2] * 255, 255); rshp.push(sh);
    } else if (tags.some(t => isData(t) && S.on[t])) {
      rpos.push(...r.p); rcol.push(rc[0] * 255, rc[1] * 255, rc[2] * 255, 255); rshp.push(sh);
    }
  });
  S.shownSet = new Set(S.shown);
  if (S.look.boxes && S.boxes && !S.boxesWhy && EM.open && S.map && S.map.name === EM.name && !EM.why) {
    for (const r of EM.rows) {
      if (emOrigin(r) === "vanilla" || !emShown(r)) continue;
      const b = emKindBox(r.kind);
      if (!b) noBox++; else {
        const l = boxLines({ p: r.pos, r: [0, r.rot_y || 0, 0] }, b), c = hex(emColour(emOrigin(r)));
        wpos.push(...l); for (let k = 0; k < l.length; k += 3) wcol.push(c[0] * 255, c[1] * 255, c[2] * 255, 255);
      }
    }
  }
  fillSet(pts, pos, col, shp); fillSet(ring, rpos, rcol, rshp); fillSet(wire, wpos, wcol);
  for (const k of allKeys()) {
    const e = $("n_" + k); if (!e) continue;
    e.textContent = S.map ? (q ? `${n[k]} / ${tot[k]}` : `${n[k]}`) + (absentOf(k) ? ` (+${absentOf(k)} not placed)` : "") : "";
    const dead = S.map && !tot[k] && !absentOf(k) && !S.mods.length && !(k === "got" && S.foundChecks), box = e.parentElement; if (box) box.style.display = dead ? "none" : "";
  }
  for (const g of document.querySelectorAll("#filters .kgroup")) { const ks = [...g.querySelectorAll("label")]; g.style.display = ks.length && ks.every(l => l.style.display === "none") ? "none" : ""; }
  $("qn").textContent = S.map ? (q ? `${found} of ${S.rows.length} actors shown` : `${found} actors shown`) + (unnamed ? `, ${unnamed} hidden by the search` : "") + (byOrigin ? `, ${byOrigin} hidden by the origin boxes` : "") + (S.map && EM.off.size && EM.name === S.map.name && EM.why && !EM.why.startsWith("loading") ? `, the origin boxes hide nothing: ${EM.why}` : "") + (above ? `, ${above} hidden outside the height slice` : "") + (noBox ? `, ${noBox} enemies with no box: no size found for them` : "") : "";
  renderLayerBar(layerCounts);
  updateQueryLabel();
  if (window.MapActorsPanel && window.MapActorsPanel.refresh) window.MapActorsPanel.refresh();
  touch();
}
function updateQueryLabel() {
  const lbl = $("q-lbl");
  if (!lbl || !window.MapQuery) return;
  const friendly = window.MapQuery.labelForQuery(S.q);
  if (friendly && friendly !== S.q.trim()) {
    lbl.textContent = friendly;
    lbl.style.display = "inline-block";
  } else {
    lbl.textContent = "";
    lbl.style.display = "none";
  }
}
function renderLayerBar(counts) {
  const bar = $("layer-bar");
  if (!bar || !window.MapQuery) return;
  const list = window.MapQuery.getLayers();
  if (!list.length) {
    bar.style.display = "none";
    bar.replaceChildren();
    return;
  }
  bar.style.display = "flex";
  const pills = list.map(ly => {
    const chk = el("input", { type: "checkbox", checked: ly.enabled !== false, title: "Toggle layer visibility" });
    chk.addEventListener("change", () => window.MapQuery.updateLayer(ly.id, { enabled: chk.checked }));
    const col = el("input", { type: "color", value: ly.color, title: "Layer color" });
    col.addEventListener("input", () => window.MapQuery.updateLayer(ly.id, { color: col.value }));
    const cnt = counts && counts[ly.id] !== undefined ? ` (${counts[ly.id]})` : "";
    const txt = el("span", { textContent: ly.label + cnt, title: "Query: " + ly.query });
    txt.style.cursor = "pointer";
    txt.addEventListener("click", () => { S.q = ly.query; $("q").value = ly.query; rebuild(); changed(); });
    const rm = el("button", { textContent: "×", title: "Remove layer" });
    rm.addEventListener("click", () => window.MapQuery.removeLayer(ly.id));
    const pill = el("span", { className: "ly-pill" }, chk, col, txt, rm);
    pill.style.borderColor = ly.enabled !== false ? ly.color : "var(--line)";
    return pill;
  });
  const iso = el("input", { type: "checkbox", id: "layer-isolate", checked: window.MapQuery.getIsolate() });
  iso.addEventListener("change", () => window.MapQuery.setIsolate(iso.checked));
  const isoLbl = el("label", { title: "Show only actors matching active Map Layers" }, iso, el("span", { textContent: "Isolate groups" }));
  const clr = el("button", { className: "dt-btn", textContent: "Clear layers" });
  clr.addEventListener("click", () => window.MapQuery.clearLayers());
  bar.replaceChildren(el("span", { className: "dt-lbl", textContent: "Layers" }), ...pills, isoLbl, clr);
}
function renderViewVis() {
  const box = $("view-vis");
  if (!box) return;
  const slider = (id, label, val, min, max, step, fmt, set) => {
    const out = el("span", { className: "vis-val", textContent: fmt(val) });
    const inp = el("input", { type: "range", id, min, max, step, value: val });
    inp.addEventListener("input", () => {
      const v = +inp.value;
      out.textContent = fmt(v);
      set(v);
      saveVis();
      touch();
    });
    return el("div", { className: "vis-sl" }, el("span", { textContent: label }), inp, out);
  };
  const pct = v => Math.round(v * 100) + "%";
  const shapesKey = el("div", { className: "vis-shapes-key" },
    el("span", { textContent: "● Circle: Other / Land" }),
    el("span", { textContent: "◆ Diamond: Chest / Item / Pot" }),
    el("span", { textContent: "▲ Triangle: Enemy" }),
    el("span", { textContent: "★ Star: Skulltula" }),
    el("span", { textContent: "■ Square: Door / Gate / Area" }),
    el("span", { textContent: "⬡ Hexagon: NPC / Animal" })
  );
  shapesKey.style.display = S.vis.shapes ? "grid" : "none";
  const autoCutOn = window.liveAutoCut ? window.liveAutoCut.get() : true;
  const resetBtn = el("button", { className: "dt-btn", textContent: "Reset visual settings" });
  resetBtn.addEventListener("click", () => {
    Object.assign(S.vis, VIS_DEF);
    saveVis();
    syncVisUi();
    rebuild();
  });
  box.replaceChildren(
    el("h4", { textContent: "Nodes & Shapes" }),
    slider("v_nodesize", "Node size", S.vis.nodeSize, 0.5, 2.5, 0.1, v => v.toFixed(1) + "x", v => { S.vis.nodeSize = v; }),
    check("v_shapes", "Shapes by actor type", S.vis.shapes, v => { S.vis.shapes = v; shapesKey.style.display = v ? "grid" : "none"; saveVis(); touch(); }),
    shapesKey,
    el("h4", { textContent: "Elevation & Minimap" }),
    check("v_cutactors", "Clip actors by elevation", S.vis.cutActors, v => { S.vis.cutActors = v; saveVis(); syncVisUi(); rebuild(); }),
    check("v_autocut", "Auto-cut elevation to Link", autoCutOn, v => { if (window.liveAutoCut) window.liveAutoCut.set(v); }),
    check("v_minimap", "2D corner minimap (in 3D)", S.vis.minimap, v => { S.vis.minimap = v; saveVis(); syncVisUi(); touch(); }),
    el("h4", { textContent: "Opacity" }),
    slider("v_mesh_a", "Collision mesh", S.vis.meshAlpha, 0, 1, 0.05, pct, v => { S.vis.meshAlpha = v; }),
    slider("v_water_a", "Water surfaces", S.vis.waterAlpha, 0, 1, 0.05, pct, v => { S.vis.waterAlpha = v; }),
    slider("v_actor_a", "Actors", S.vis.actorAlpha, 0, 1, 0.05, pct, v => { S.vis.actorAlpha = v; }),
    slider("v_xray_a", "X-Ray through walls", S.vis.xrayAlpha, 0, 1, 0.05, pct, v => { S.vis.xrayAlpha = v; }),
    slider("v_box_a", "Boxes & areas", S.vis.boxAlpha, 0, 1, 0.05, pct, v => { S.vis.boxAlpha = v; }),
    slider("v_link_a", "Link lines", S.vis.linkAlpha, 0, 1, 0.05, pct, v => { S.vis.linkAlpha = v; }),
    el("div", { className: "row" }, resetBtn)
  );
}
function syncVisUi() {
  const ca = $("cutactors"); if (ca) ca.checked = S.vis.cutActors;
  const vca = $("v_cutactors"); if (vca) vca.checked = S.vis.cutActors;
  const mb = $("minimap-btn"); if (mb) mb.className = S.vis.minimap ? "on" : "";
  const vm = $("v_minimap"); if (vm) vm.checked = S.vis.minimap;
  const mm = $("minimap"); if (mm) mm.style.display = S.vis.minimap && S.mode !== "2d" && S.map ? "block" : "none";
}
function check(id, text, on, set, extra) {
  const i = el("input", { type: "checkbox", checked: on, id });
  i.addEventListener("change", () => { set(i.checked); i.blur(); changed(); });
  return el("label", {}, i, ...(extra || []), el("span", { textContent: text }));
}
const absentOf = k => S.map && S.map.named ? S.map.named.absent.filter(a => a.f.includes(k)).length : 0;
function showFilters() {
  const setAll = v => { for (const k of allKeys().filter(x => !FIXED.has(x))) { S.on[k] = v(k); const c = $("f_" + k); if (c) c.checked = S.on[k]; } rebuild(); changed(); };
  const buttons = () => {
    const d = el("div", { className: "row" });
    for (const [t, v] of [["Everything", () => true], ["Only interesting", k => isKindTag(k) ? KIND_BY_TAG[k].group === "Interesting" : k in TAGS], ["None", () => false], ["Only OOTRR", k => k === "ootrr"]]) {
      const b = el("button", { textContent: t }); b.addEventListener("click", () => setAll(v)); d.append(b);
    }
    return d;
  };
  const kindRow = k => {
    const t = kindTag(k.id), l = check("f_" + t, k.label, S.on[t], v => { S.on[t] = v; rebuild(); }, [el("span", { className: "dot" })]);
    l.querySelector(".dot").style.background = TAGS.base[1]; l.append(el("span", { className: "n", id: "n_" + t })); return l;
  };
  const kindGroups = () => [el("h4", { textContent: "The game's own actors, by kind" }), ...KIND_GROUPS.map(g => el("div", { className: "kgroup" }, el("h5", { textContent: g + (g === "Interesting" ? " (on by default)" : g === "Markers and triggers" ? "" : " (off by default)") }), ...KINDS.filter(k => k.group === g).map(kindRow)))];
  $("filters").replaceChildren(buttons(), ...kindGroups(), el("h4", { textContent: "OOTRR and other kinds" }), ...Object.keys(TAGS).filter(k => k !== "base" && !FIXED.has(k)).map(k => {
    const l = check("f_" + k, TAGS[k][0], S.on[k], v => { S.on[k] = v; rebuild(); }, [Object.assign(el("span", { className: "dot" }), {})]);
    l.querySelector(".dot").style.background = TAGS[k][1]; l.append(el("span", { className: "n", id: "n_" + k })); return l;
  }));
  $("dfilters").replaceChildren(...(S.data.length ? [
    el("div", { className: "soft", textContent: "Named by OOTRR's data (a green ring; shown with any of the switches above that are on). One actor can be in several." }),
    ...S.data.map(f => {
      const l = check("f_" + f.id, f.label, S.on[f.id], v => { S.on[f.id] = v; rebuild(); }, [Object.assign(el("span", { className: "dot" }), {})]);
      l.querySelector(".dot").style.cssText = `background:${NAMED_COLOUR};border-radius:50%`; l.title = f.why; l.append(el("span", { className: "n", id: "n_" + f.id })); return l;
    }),
    (() => { const b = el("button", { textContent: "Only what the data names" }); b.title = "Everything above off, every data filter on";
      b.addEventListener("click", () => setAll(k => isData(k))); return el("div", { className: "row" }, b); })()] : [el("div", { className: "soft", textContent: S.dataReady ? "The filters of the data files are NOT available: see Notes." : "connecting..." })]));
  $("look").replaceChildren(...Object.keys(LOOK).filter(k => k !== "mesh").map(k => check("l_" + k, LOOK[k][0], S.look[k], v => { S.look[k] = v; rebuild(); })));
  $("collision").replaceChildren(check("l_mesh", LOOK.mesh[0], S.look.mesh, v => { S.look.mesh = v; legendState(); rebuild(); }));
  $("legend").replaceChildren(...Object.keys(WALLS).map(k => {
    const l = check("w_" + k, WALLS[k][0], S.walls[k], v => { S.walls[k] = v; touch(); }, [el("span", { className: "dot" })]);
    l.querySelector(".dot").style.background = WALLS[k][1]; return l;
  }));
  legendState();
  renderViewVis();
  syncVisUi();
}
function legendState() {
  $("legend").className = S.look.mesh ? "" : "off";
  for (const i of $("legend").querySelectorAll("input")) i.disabled = !S.look.mesh;
}
function showMods() {
  $("modbox").style.display = S.mods.length ? "" : "none";
  if (!S.mods.length) return;
  const t = S.map ? S.map.totals : [];
  $("mods").replaceChildren(...S.mods.map((m, i) => {
    const l = check("m_" + i, m.name, modOn(i), v => { S.modon[i] = v; rebuild(); });
    const x = t[i]; l.append(el("span", { className: "n", textContent: x ? `+${x.added} moved ${x.moved} renamed ${x.changed} edited ${x.edited} -${x.removed}` : "" })); return l;
  }));
}
const cutFrac = v => (S.hi - v) / (S.hi - S.lo || 1);
function cutShow() {
  if (S.flOn && !(S.fl < S.cut)) { S.flOn = false; S.fl = S.lo; }
  const fl = S.flOn ? S.fl : S.lo, a = cutFrac(S.cut) * 100, b = cutFrac(fl) * 100;
  $("cuton").checked = S.cutOn; $("cutv").textContent = S.cutOn ? S.cut.toFixed(0) : "off"; $("cutfv").textContent = S.cutOn && S.flOn ? S.fl.toFixed(0) : "off";
  $("cutbox").className = S.cutOn ? (S.flOn ? "" : "nofl") : "off"; $("cuthi").textContent = S.hi.toFixed(0); $("cutlo").textContent = S.lo.toFixed(0);
  $("cuth").style.top = a + "%"; $("cutf").style.top = b + "%"; $("cutband").style.top = a + "%"; $("cutband").style.height = Math.max(0, b - a) + "%";
}
const cutDrag = { m: null };
const cutVal = e => { const b = $("cut").getBoundingClientRect(); return S.hi - Math.min(1, Math.max(0, (e.clientY - b.top) / (b.height || 1))) * (S.hi - S.lo); };
const cutGap = () => (S.hi - S.lo) * 0.01;
function cutSet(top, fl) {
  S.cutOn = true; S.cut = Math.min(S.hi, Math.max(S.lo, top));
  if (fl === null) S.flOn = false;
  else { S.fl = Math.max(S.lo, Math.min(fl, S.cut - cutGap())); S.flOn = S.fl > S.lo + cutGap() / 2; }
  cutShow(); rebuild(); changed();
}
$("cut").addEventListener("pointerdown", e => {
  if (e.button !== 0 || !(S.hi > S.lo)) return;
  const b = $("cut").getBoundingClientRect(), py = f => b.top + f * b.height, v = cutVal(e);
  const pt = py(cutFrac(S.cut)), pf = py(cutFrac(S.flOn ? S.fl : S.lo));
  const dt = Math.abs(e.clientY - pt), df = Math.abs(e.clientY - pf);
  let m;
  if (Math.min(dt, df) <= 7) m = dt < df || (dt === df && e.clientY < pt) ? "top" : "fl";
  else if (S.cutOn && S.flOn && e.clientY > pt && e.clientY < pf) m = "band";
  else m = e.clientY < pt || !S.flOn ? "top" : "fl";
  cutDrag.m = m; cutDrag.v0 = v; cutDrag.t0 = S.cut; cutDrag.f0 = S.flOn ? S.fl : S.lo; cutDrag.fon = S.flOn;
  $("cut").setPointerCapture(e.pointerId); e.preventDefault(); cutMove(e, true);
});
function cutMove(e, first) {
  if (!cutDrag.m) return;
  const v = cutVal(e);
  if (cutDrag.m === "top") cutSet(S.flOn ? Math.max(v, S.fl + cutGap()) : v, S.flOn ? S.fl : null);
  else if (cutDrag.m === "fl") cutSet(S.cutOn ? S.cut : S.hi, v);
  else if (!first) {
    const d = Math.max(S.lo - cutDrag.f0, Math.min(S.hi - cutDrag.t0, v - cutDrag.v0));
    S.cutOn = true; S.cut = cutDrag.t0 + d; S.fl = cutDrag.f0 + d; S.flOn = true; cutShow(); rebuild(); changed();
  }
}
$("cut").addEventListener("pointermove", e => cutMove(e, false));
$("cut").addEventListener("pointerup", () => { cutDrag.m = null; });
$("cut").addEventListener("pointercancel", () => { cutDrag.m = null; });
$("cuton").addEventListener("change", () => { S.cutOn = $("cuton").checked; cutShow(); rebuild(); changed(); });
if ($("cutactors")) $("cutactors").addEventListener("change", () => { S.vis.cutActors = $("cutactors").checked; saveVis(); syncVisUi(); rebuild(); });
$("q").addEventListener("input", () => { S.q = $("q").value; rebuild(); changed(); });
function wireQueryBar() {
  if (!window.MapQuery) return;
  const pre = $("q-presets");
  const opBtn = $("q-op-btn");
  const opPop = $("q-op-pop");
  const addBtn = $("q-add-layer");
  const saveBtn = $("q-save");
  const mqBox = $("map-queries");
  const refreshAll = () => {
    if (pre) window.MapQuery.fillPresetSelect(pre, "Presets & Saved...");
    if (mqBox) window.MapQuery.renderSettingsManager(mqBox);
    rebuild();
  };
  if (pre) {
    window.MapQuery.fillPresetSelect(pre, "Presets & Saved...");
    pre.addEventListener("change", () => {
      if (!pre.value) return;
      const item = window.MapQuery.resolveSelectValue(pre.value);
      if (!item) return;
      S.q = item.query;
      $("q").value = item.query;
      rebuild();
      changed();
    });
  }
  if (addBtn) {
    addBtn.addEventListener("click", () => {
      const q = S.q.trim();
      if (!q) { toast("Enter a search query or pick a preset first."); return; }
      const picked = pre && pre.value ? window.MapQuery.resolveSelectValue(pre.value) : null;
      const lbl = (picked && picked.query === q ? picked.label : window.MapQuery.labelForQuery(q)) || q;
      window.MapQuery.addLayer({ label: lbl, query: q, color: picked ? picked.color : undefined });
      toast(`Added layer "${lbl}" to Map`);
    });
  }
  if (saveBtn) {
    saveBtn.addEventListener("click", () => {
      const q = S.q.trim();
      if (!q) { toast("Enter a search query first."); return; }
      const def = window.MapQuery.labelForQuery(q) || q;
      const label = window.prompt("Friendly label for saved query:", def);
      if (label === null) return;
      const clean = label.trim() || q;
      window.MapQuery.saveQuery({ label: clean, query: q });
      toast(`Saved query "${clean}"`);
    });
  }
  if (opBtn && opPop) {
    opBtn.addEventListener("click", e => {
      e.stopPropagation();
      const open = opPop.hidden;
      opPop.hidden = !open;
      opBtn.classList.toggle("on", open);
      if (open) window.MapQuery.renderOperatorHelp(opPop);
      else opPop.replaceChildren();
    });
    document.addEventListener("click", e => {
      if (!opPop.hidden && !opPop.contains(e.target) && e.target !== opBtn) {
        opPop.hidden = true;
        opBtn.classList.remove("on");
        opPop.replaceChildren();
      }
    });
  }
  if (mqBox) window.MapQuery.renderSettingsManager(mqBox);
  window.MapQuery.onChange(refreshAll);
}
wireQueryBar();
$("mapq").addEventListener("input", listMaps);
if ($("map-dream")) $("map-dream").addEventListener("change", listMaps);
function isDreamMap(m) {
  return m.area === "DreamWorld" || m.name.endsWith("Stage") || m.name.startsWith("Demo_") || m.name === "BossRushIntervalRoom" || m.name === "EnemyMuseum";
}
function mapGroupBase(name) {
  return name.replace(/_(Child|Adult)(_.*)?$/, "");
}
function mapVariantLabel(name) {
  const m = name.match(/_(Child|Adult)(?:_(.*))?$/);
  if (!m) return "";
  if (!m[2]) return m[1];
  if (m[2] === "Alternative") return m[1] + " Alt";
  if (m[2] === "WithLakeHyliaDrained") return "Drained";
  if (m[2] === "FixedBridge") return "FixedBridge";
  return m[2];
}
function mapVariantRank(name) {
  if (name.endsWith("_Child")) return 0;
  if (name.endsWith("_Adult")) return 1;
  return 2;
}
function updateMapBtn() {
  const btn = $("mapbtn");
  if (!btn) return;
  const now = S.map ? S.map.name : S.wait;
  btn.textContent = (now || "Map") + " ▾";
  btn.title = now ? `Current map: ${now} (click to switch)` : "Switch map";
}
function listMaps() {
  updateMapBtn();
  const hnMap = m => (typeof window !== "undefined" && window.HumanNames && window.HumanNames.map(m)) || m;
  const q = $("mapq").value.toLowerCase().split(/\s+/).filter(Boolean), now = S.map ? S.map.name : S.wait;
  const showDream = !!($("map-dream") && $("map-dream").checked) || q.length > 0;
  const rows = S.maps.filter(m => {
    if (!showDream && isDreamMap(m) && m.name !== now) return false;
    return q.every(w => (hnMap(m.name) + " " + m.name + " " + m.area + " " + m.age).toLowerCase().includes(w));
  });
  const groups = new Map();
  for (const m of rows) {
    const base = mapGroupBase(m.name);
    if (!groups.has(base)) groups.set(base, []);
    groups.get(base).push(m);
  }
  const items = [];
  for (const [base, list] of groups) {
    list.sort((a, b) => mapVariantRank(a.name) - mapVariantRank(b.name) || a.name.localeCompare(b.name));
    const hasNow = list.some(m => m.name === now);
    if (list.length === 1) {
      const m = list[0];
      const lbl = mapVariantLabel(m.name);
      const tag = (lbl || m.age) + (m.mods.length ? " *" : "");
      const d = el("div", { className: "map-row" + (m.name === now ? " on" : ""), title: m.variant ? `${m.name} (same files as ${m.variant})` : `${m.name} (${m.area})` },
        el("span", { className: "map-name", textContent: hnMap(m.name) }),
        tag ? el("span", { className: "map-vars" }, el("span", { className: "map-var" + (m.name === now ? " on" : ""), textContent: tag })) : "");
      d.addEventListener("click", () => openMap(m.name));
      items.push(d);
    } else {
      const vars = el("span", { className: "map-vars" }, ...list.map(m => {
        const b = el("button", {
          type: "button",
          className: "map-var" + (m.name === now ? " on" : ""),
          textContent: (mapVariantLabel(m.name) || m.name) + (m.mods.length ? " *" : ""),
          title: m.variant ? `${m.name} (the same files as ${m.variant})` : m.name,
        });
        b.addEventListener("click", ev => { ev.stopPropagation(); openMap(m.name); });
        return b;
      }));
      const d = el("div", { className: "map-row" + (hasNow ? " on" : ""), title: list[0].area || base },
        el("span", { className: "map-name", textContent: hnMap(base) }),
        vars);
      d.addEventListener("click", () => {
        const cur = list.find(m => m.name === now);
        openMap((cur || list[0]).name);
      });
      items.push(d);
    }
  }
  $("maps").replaceChildren(...items);
  if (!items.length) $("maps").textContent = S.maps.length ? "no map has that name" : "connecting...";
  const on = $("maps").querySelector(".on");
  if (on) $("maps").scrollTop = on.offsetTop - $("maps").offsetTop - 60;
}
function status() {
  const hnMap = m => (typeof window !== "undefined" && window.HumanNames && window.HumanNames.map(m)) || m;
  if (!S.map) { $("status").textContent = S.wait ? `loading ${hnMap(S.wait)}...` : "pick a map"; return; }
  const total = S.map.tiles.length, e = eye();
  $("status").textContent = `${hnMap(S.map.name)}: ${S.loaded < total ? `loading ${S.loaded} of ${total}, ` : ""}${S.tiles.reduce((n, t) => n + t.tris, 0).toLocaleString("en")} triangles` +
    `${S.loadMs ? `, loaded in ${(S.loadMs / 1000).toFixed(1)} s` : ""} | ${S.shown.length} actors | camera ${e.map(v => v.toFixed(2)).join(", ")}`;
}

function hashText() {
  const n = v => +v.toFixed(3), p = new URLSearchParams();
  if (S.map) p.set("map", S.map.name);
  const flight = window.OwlFlights ? window.OwlFlights.hashId() : "";
  if (flight) p.set("flight", flight);
  p.set("cam", [S.mode, ...S.t.map(n), n(S.d), n(S.yaw), n(S.pitch)].join(","));
  p.set("show", Object.keys(TAGS).filter(k => k !== "base" && !FIXED.has(k) && S.on[k]).join(","));
  p.set("kinds", KINDS.filter(k => S.on[kindTag(k.id)]).map(k => k.id).join(","));
  if (S.data.length) p.set("named", S.data.filter(d => S.on[d.id]).map(d => d.id).join(","));
  p.set("look", Object.keys(LOOK).filter(k => S.look[k]).join(","));
  p.set("walls", Object.keys(WALLS).filter(k => S.walls[k]).join(","));
  if (S.check) p.set("check", S.check);
  if (S.mods.length) p.set("mods", S.mods.map((m, i) => modOn(i) ? 1 : 0).join(""));
  if (S.cutOn && S.cut !== L.cut) p.set("cut", n(S.cut));
  if (S.cutOn && S.flOn) p.set("floor", n(S.fl));
  if (S.q) p.set("q", S.q);
  if (S.ltab !== "map") p.set("ltab", S.ltab);
  p.set("label", S.label);
  if (typeof EM !== "undefined" && EM.open) {
    p.set("em", "1");
    if (typeof MV !== "undefined" && MV.picked && MV.picked.size === 1) {
      const pid = [...MV.picked][0];
      if (pid) p.set("placement", pid);
    }
    if (EM.gsel) p.set("gate", EM.gsel);
  }
  if (D.on) { p.set("tab", "deps"); if (D.root) p.set("dep", D.root); }
  return "#" + p;
}
let linkTimer = 0;
function changed() {
  touch();
  if (S.map && !linkTimer) linkTimer = setTimeout(() => {
    linkTimer = 0;
    if (S.map && (!window.DevTools || window.DevTools.currentTab() === "map")) history.replaceState(null, "", hashText());
  }, 300);
}
function readHash() {
  if (window.DevTools && window.DevTools.parseHashTab && window.DevTools.parseHashTab(location.hash) !== "map") {
    return { map: null, view: null };
  }
  const p = new URLSearchParams(location.hash.slice(1)), c = (p.get("cam") || "").split(",");
  if (p.has("show")) { const l = p.get("show").split(","); for (const k in TAGS) if (!FIXED.has(k)) S.on[k] = l.includes(k); if (!p.has("kinds")) for (const k of KINDS) S.on[kindTag(k.id)] = l.includes("base"); }
  if (p.has("kinds")) { const l = p.get("kinds").split(","); for (const k of KINDS) S.on[kindTag(k.id)] = l.includes(k.id); }
  S.dataOn = p.has("named") ? p.get("named").split(",") : [];
  for (const d of S.data) S.on[d.id] = S.dataOn.includes(d.id);
  if (p.has("look")) { const l = p.get("look").split(","); for (const k in LOOK) S.look[k] = l.includes(k); }
  if (p.has("walls")) { const l = p.get("walls").split(","); for (const k in WALLS) S.walls[k] = l.includes(k); }
  S.check = p.get("check") || "";
  D.want = p.get("tab") === "deps" ? p.get("dep") || "" : null;
  if (p.has("mods")) S.modon = [...p.get("mods")].map(v => v === "1");
  S.q = p.get("q") || ""; $("q").value = S.q;
  ltabShow(p.get("ltab"));
  S.label = Object.hasOwn(LABELS, p.get("label")) ? p.get("label") : "ootrr"; $("label").value = S.label;
  S.cutOn = p.has("cut") && isFinite(+p.get("cut")); if (S.cutOn) S.cut = +p.get("cut");
  S.flOn = S.cutOn && p.has("floor") && isFinite(+p.get("floor")); if (S.flOn) S.fl = +p.get("floor");
  const v = c.slice(1).map(Number);
  return { map: p.get("map"), view: v.length === 6 && v.every(isFinite) && ["orbit", "fly", "2d"].includes(c[0]) ? { mode: c[0], t: v.slice(0, 3), d: Math.max(0.5, v[3]), yaw: v[4], pitch: v[5] } : null };
}
function applyMapHash() {
  const h = readHash(); showFilters(); rebuild(); showMods();
  if (S.maps.length && window.OwlFlights && window.OwlFlights.wants()) window.OwlFlights.applyHash(h);
  else if (h.map && S.maps.length && (!S.map || h.map !== S.map.name)) openMap(h.map, h.view);
  else { if (h.view) { Object.assign(S, h.view); modeShow(); cutShow(); touch(); } if (S.sel >= 0) select(S.sel); }
}
$("label").append(...Object.entries(LABELS).map(([value, text]) => el("option", { value, textContent: "Names: " + text })));
$("label").addEventListener("change", () => { S.label = $("label").value; $("label").blur(); rebuild(); if (S.sel >= 0) select(S.sel); changed(); });
async function copy(text, b) {
  let ok = true;
  try { await navigator.clipboard.writeText(text); } catch {
    const a = el("textarea", { value: text }); document.body.append(a); a.select(); ok = document.execCommand("copy"); a.remove();
  }
  const was = b.dataset.t || b.textContent; b.dataset.t = was; b.textContent = ok ? "Copied" : "Couldn't copy: " + text; setTimeout(() => { b.textContent = was; }, 1500);
}

function pickActors(x, y) {
  const F = frame();
  const rad = Math.max(12, 11 * (Number(S.vis.nodeSize) || 1) + 2) * devicePixelRatio;
  const hits = [];
  for (const i of S.shown) {
    const r = S.rows[i]; if (!visibleY(r)) continue;
    const p = project(F, r.p); if (!p) continue;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d > rad) continue;
    const k = (r.s && r.s.includes("removed") ? 4 : r.col === "base" ? 2 : 0) * devicePixelRatio;
    hits.push({ i, score: d + k, z: p[2], d });
  }
  hits.sort((a, b) => (Math.abs(a.score - b.score) > 1 ? a.score - b.score : a.z - b.z) || a.i - b.i);
  return hits.slice(0, 24).map(h => h.i);
}
function pickActor(x, y) {
  const hits = pickActors(x, y);
  return hits.length ? hits[0] : -1;
}
function pickGround(x, y) {
  const h = pickHit(x, y);
  return h ? h.at : null;
}
function screenRay(F, x, y) {
  if (F.ortho) {
    const ox = (x / F.w * 2 - 1) * F.ow, oy = (1 - y / F.h * 2) * F.oh;
    return { o: add(add(F.e, F.r, ox), F.u, oy), d: F.f };
  }
  const dx = (x / F.w * 2 - 1) / F.ax, dy = (1 - y / F.h * 2) / F.k;
  return { o: F.e, d: add(add(F.f, F.r, dx), F.u, dy) };
}
function pickHit(x, y) {
  const F = frame();
  const { o: O, d: D } = screenRay(F, x, y);
  let best = 1e9, bn = null, bt = null, bk = -1;
  if (!S.look.mesh) return null;
  for (const t of S.tiles) for (const c of t.chunks) {
    let a = F.near, b = best;
    for (let k = 0; k < 3; k++) { const i = 1 / D[k], p = (c[2 + k] - O[k]) * i, q = (c[5 + k] - O[k]) * i; a = Math.max(a, Math.min(p, q)); b = Math.min(b, Math.max(p, q)); }
    if (!(a <= b)) continue;
    const P = k => { const j = t.ix[k] * 4; return [t.lo[0] + t.v[j] * t.step[0], t.lo[1] + t.v[j + 1] * t.step[1], t.lo[2] + t.v[j + 2] * t.step[2]]; };
    for (let k = c[0]; k < c[0] + c[1]; k += 3) {
      if ((t.v[t.ix[k] * 4 + 3] & 3) === 0 && !S.walls.soft) continue;
      const A = P(k), e1 = sub(P(k + 1), A), e2 = sub(P(k + 2), A), n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
      const den = dot(n, D); if (Math.abs(den) < 1e-12) continue;
      const s = dot(n, sub(A, O)) / den; if (s < F.near || s >= best) continue;
      const q = sub(add(O, D, s), A), d00 = dot(e1, e1), d01 = dot(e1, e2), d11 = dot(e2, e2), d20 = dot(q, e1), d21 = dot(q, e2), m = d00 * d11 - d01 * d01;
      const v = (d11 * d20 - d01 * d21) / m, w = (d00 * d21 - d01 * d20) / m;
      if (!(v >= -1e-6 && w >= -1e-6 && v + w <= 1 + 1e-6)) continue;
      if (!S.walls.ceiling && n[1] / Math.hypot(...n) < -0.3) continue;
      if (S.cutOn && (O[1] + D[1] * s > S.cut || (S.flOn && O[1] + D[1] * s < S.fl))) continue;
      best = s; bn = n; bt = t; bk = k;
    }
  }
  if (!(best < 1e9)) return null;
  const nl = Math.hypot(...bn) || 1, toward = dot(bn, D) > 0 ? -1 : 1;
  return { at: add(O, D, best), normal: bn.map(v => toward * v / nl), up: bn[1] / nl, fl: bt.v[bt.ix[bk] * 4 + 3], surf: bt.sf ? bt.surfs[bt.sf[bk / 3]] : null, surfnote: bt.surfnote };
}
function wallKind(fl, up) {
  const s = fl & 3;
  return s === 0 ? "soft" : fl & 32 ? "hidden" : fl & 16 ? "climb" : s === 2 ? "unknown" : fl & 4 ? "moves"
    : up > 0.766 ? "floor" : up > 0.3 ? "steep" : up < -0.3 ? "ceiling" : "wall";
}
const surfaceWord = up => up > 0.3 ? "Floor" : up < -0.3 ? "Ceiling" : "Wall";
function surfaceCard(h) {
  card("Surface", [], h.at, null, true); $("card").lastChild.remove();
  const sec = (head, rows) => { const dl = el("dl"); for (const [k, v] of rows) if (v) dl.append(el("dt", { textContent: k }), el("dd", { textContent: v })); return [el("h4", { textContent: head }), dl]; };
  const [mat, owner] = h.surf || [null, null];
  $("card").append(...sec("Surface", [["Surface", surfaceWord(h.up)], ["Class", WALLS[wallKind(h.fl, h.up)][0]], ["Material", mat], ["Owner", owner]]),
    ...(h.surfnote ? [el("div", { className: "soft", textContent: h.surfnote })] : []), ...sec("Position", [["Position", two(h.at)]]));
}
const two = p => p.map(v => v.toFixed(2)).join(", ");
const BIG = 160;
function rawBox(t) { return el("details", { className: "small" }, el("summary", { textContent: "logic text" }), el("code", { textContent: t })); }
function nodeEl(n) {
  if (n.loop) return el("div", { className: "leaf", textContent: `${n.n} (this word is part of its own meaning, so it is not opened again)` });
  const body = [];
  if (n.plain && n.plain !== n.n) body.push(n.plain.length > BIG
    ? el("details", { className: "small" }, el("summary", { textContent: "what it means (long)" }), el("div", { className: "mean", textContent: n.plain }))
    : el("div", { className: "mean", textContent: n.plain }));
  body.push(...n.kids.map(nodeEl));
  if (n.cut) body.push(el("div", { className: "leaf", textContent: "The words inside this one are not listed here." }));
  if (n.raw) body.push(rawBox(n.raw));
  if (!body.length) return el("div", { className: "leaf", textContent: n.n });
  return el("details", { className: "node" }, el("summary", { textContent: n.n }), el("div", { className: "body" }, ...body));
}
function pathBox(p, i, n) {
  const line = (t, className = "") => el("div", { textContent: t, className });
  const box = el("div", { className: "path" });
  if (n > 1) box.append(line(`Path ${i + 1} of ${n}`, "soft"));
  box.append(line(`Area: ${p.area}${p.scene && p.scene !== p.area ? ", in " + p.scene : ""}`));
  const tree = p.tree || [];
  if (p.parts && p.parts.length) box.append(line(p.all ? "Needs all of:" : "Needs one of:"), el("ol", {}, ...p.parts.map((t, k) => el("li", {}, tree[k] ? nodeEl({ ...tree[k], n: t }) : el("span", { textContent: t })))));
  else {
    box.append(line(p.plain === "nothing is needed" ? "Needs: nothing else" : p.plain ? `Needs: ${p.plain}` : "Needs: not explained, see the logic text"));
    if (tree[0] && tree[0].kids.length) box.append(...tree[0].kids.map(nodeEl));
  }
  if (p.when) box.append(line(`${p.when}`, "when"));
  if (p.note) box.append(line(p.note, "when"));
  if (p.unexplained.length) box.append(line(`Not explained: ${p.unexplained.join(", ")}`, "odd"));
  box.append(rawBox(p.rule));
  return box;
}
function needsOf(r) {
  const rows = dataRows(r);
  if (!rows.length) return null;
  const known = S.map.named.logic.known, seen = new Set(), out = [];
  for (const s of rows) {
    if (!s.l.length || seen.has(s.lk)) continue;
    seen.add(s.lk);
    out.push(el("h4", { textContent: `To get ${s.lk}` }), ...s.l.map((p, i) => pathBox(p, i, s.l.length)));
  }
  if (!out.length) out.push(el("h4", { textContent: "What it needs" }), el("div", { className: "odd", textContent: known ? "No logic for this location." : "The logic can't be read: see the notes." }));
  else out.push(el("div", { className: "soft", textContent: "How to get to the area has rules of its own, not shown here." }));
  return el("div", { id: "needs" }, ...out);
}
function card(title, rows, pos, needs, warp) {
  const dl = el("dl"); for (const [k, v] of rows) if (v !== "" && v !== undefined) dl.append(el("dt", { textContent: k }), el("dd", { textContent: v }));
  const b = el("button", { textContent: "Copy position", id: "copypos" }); b.addEventListener("click", () => copy(two(pos), b));
  const g = el("button", { textContent: "Go there" }); g.addEventListener("click", () => { if (S.mode === "fly") { S.t = add(pos, fwd(), -8); } else { S.t = pos.slice(); S.d = Math.min(S.d, 20); } changed(); });
  const c = el("button", { textContent: "Close" }); c.addEventListener("click", () => { S.sel = -1; S.ground = null; S.check = ""; S.stack.list = []; hideStackPop(); $("card").style.display = "none"; changed(); });
  const enemyRow = rows.find(([k, v]) => (k === "Actor" || k === "Kind") && String(v || "").startsWith("Enemy_"));
  const enemyKind = enemyRow ? String(enemyRow[1]) : "";
  $("card").replaceChildren(el("b", { textContent: title }), el("div", { className: "row" }, b, g, c), ...(warp && !HOSTED && window.LONGSHOT_MOD ? [warpBox(pos, enemyKind)] : []), ...(needs ? [needs] : []), dl); $("card").style.display = "block";
}
const GROUP_WORDS = { ai: "AI group", same: "simultaneous group", far: "far-delete group" };
function linkedOf(r) {
  if (!r || !S.map || !r.h) return [];
  if (S.linked && S.linked.row === r && S.linked.rows === S.rows) return S.linked.list;
  if (S.hashAt !== S.rows) { S.hashAt = S.rows; S.byHash = new Map(); S.rows.forEach((q, i) => { if (q.h && !S.byHash.has(q.h)) S.byHash.set(q.h, i); }); }
  const out = new Map(), put = (h, k) => { if (h === r.h) return; const o = out.get(h) || { h, kinds: [] }; if (!o.kinds.includes(k)) o.kinds.push(k); out.set(h, o); };
  for (const l of r.links || []) put(l.h, l.d === "to" ? `${l.k}, this points at it` : `${l.k}, it points at this`);
  for (const g of r.groups || []) { const q = S.map.groups[g]; for (const h of q.m) put(h, `${GROUP_WORDS[q.k] || q.k}${q.n ? " " + q.n : ""}`); }
  const list = [...out.values()].map(o => ({ ...o, i: S.byHash.get(o.h) })).filter(o => o.i !== undefined);
  S.linked = { row: r, rows: S.rows, list };
  return list;
}
function linkLines(F, r) {
  if (!r || S.sel < 0) return new Float32Array(0);
  const v = [];
  for (const o of linkedOf(r)) {
    const b = S.rows[o.i].p, d = sub(b, r.p), len = Math.hypot(d[0], d[1], d[2]);
    if (len < 0.01) continue;
    const mid = add(r.p, d, 0.5), step = Math.max(0.05, Math.hypot(mid[0] - F.e[0], mid[1] - F.e[1], mid[2] - F.e[2]) * 0.012), n = Math.min(400, Math.ceil(len / step));
    for (let k = 0; k < n; k++) { const a = k * len / n, e = a + len / n * 0.4; v.push(r.p[0] + d[0] * a / len, r.p[1] + d[1] * a / len, r.p[2] + d[2] * a / len, r.p[0] + d[0] * e / len, r.p[1] + d[1] * e / len, r.p[2] + d[2] * e / len); }
  }
  return new Float32Array(v);
}
function linkedEl(r) {
  const list = linkedOf(r);
  if (!list.length) return null;
  const items = list.map(o => { const q = S.rows[o.i], b = el("button", { textContent: labelOf(q)[0] || q.n, title: "Select this actor" }); b.addEventListener("click", () => select(o.i)); return el("li", {}, b, el("span", { className: "soft", textContent: ` ${o.h}: ${o.kinds.join("; ")}` })); });
  const box = el("details", { id: "linked" }, el("summary", { textContent: `Linked actors (${list.length})` }), el("ol", {}, ...items));
  box.open = list.length <= 8;
  return box;
}
function hideStackPop() {
  const p = $("stack-pop");
  if (p) { p.style.display = "none"; p.replaceChildren(); }
}
function showStackPop(clientX, clientY) {
  const pop = $("stack-pop");
  if (!pop || S.stack.list.length < 2) { hideStackPop(); return; }
  const closeBtn = el("button", { textContent: "×", title: "Close stacked list" });
  closeBtn.style.padding = "0 5px";
  closeBtn.addEventListener("click", e => { e.stopPropagation(); hideStackPop(); });
  const head = el("div", { className: "sp-head" }, el("span", { textContent: `Stacked actors (${S.stack.list.length}), Tab to cycle` }), closeBtn);
  const items = S.stack.list.map((rowIdx, pos) => {
    const r = S.rows[rowIdx];
    const dot = el("span", { className: "dot" });
    const ly = S.layerMatches.get(rowIdx);
    dot.style.background = (ly && ly[0] && ly[0].color) || (TAGS[r.col] ? TAGS[r.col][1] : "#8d99a8");
    const name = labelOf(r)[0] || r.n;
    const sub = [r.n !== name ? r.n : "", "Y " + r.p[1].toFixed(1)].filter(Boolean).join(" | ");
    const item = el("div", { className: "sp-item" + (rowIdx === S.sel ? " on" : "") },
      dot,
      el("span", { className: "sp-name", textContent: name }),
      el("span", { className: "sp-sub", textContent: sub })
    );
    item.addEventListener("click", e => {
      e.stopPropagation();
      S.stack.idx = pos;
      select(rowIdx);
      showStackPop(S.stack.clientX, S.stack.clientY);
    });
    return item;
  });
  pop.replaceChildren(head, ...items);
  pop.style.display = "block";
  const w = pop.offsetWidth || 320, h = pop.offsetHeight || 200;
  const lx = Math.max(8, Math.min(Math.round(clientX + 14), window.innerWidth - w - 10));
  const ly = Math.max(8, Math.min(Math.round(clientY + 14), window.innerHeight - h - 10));
  pop.style.left = lx + "px";
  pop.style.top = ly + "px";
}
function cycleStack(step) {
  if (S.stack.list.length < 2) return false;
  S.stack.idx = (S.stack.idx + step + S.stack.list.length) % S.stack.list.length;
  select(S.stack.list[S.stack.idx]);
  const pop = $("stack-pop");
  if (pop && pop.style.display === "block") showStackPop(S.stack.clientX, S.stack.clientY);
  return true;
}
function select(i) {
  S.sel = i; S.ground = null; const r = S.rows[i];
  const src = S.map && S.map.named ? S.map.named.src : [], dlab = d => { const x = S.data.find(q => q.id === d); return x ? x.label + (x.setting ? ` (${x.setting})` : "") : d; };
  const title = labelOf(r)[0] || labelOf(r, "ootrr")[0], names = ootrrNames(r); S.check = names[0] || "";
  const loc = locNameOf(r.n);
  const hx = window.MapQuery && window.MapQuery.hashToHex ? window.MapQuery.hashToHex(r.h) : "";
  const logicName = names[0] || r.check || "";
  if (logicName && typeof lwSelect === "function") lwSelect({ kind: "location", id: logicName, label: logicName });
  const hnAct = x => locNameOf(x) || (typeof window !== "undefined" && window.HumanNames && window.HumanNames.actorFallback(x)) || x;
  const hnFld = x => (typeof window !== "undefined" && window.HumanNames && window.HumanNames.field(x)) || x;
  const dropSummary = [r.drop ? `Drop actor: ${hnAct(r.drop)} (${r.drop})` : "", r.dtab ? `Drop table: ${hnFld(r.dtab)} (${r.dtab})` : "", r.dsub ? `Substitute: ${hnAct(r.dsub)}` : "", r.dchk ? `Check actor: ${hnAct(r.dchk)}` : ""].filter(Boolean).join("\n");
  card(title, [["game's name", title !== r.n ? r.n : ""], ["RomFS name", loc && loc !== title ? loc : ""], ["Banc name", r.bn || ""], ["Instance name", r.in || ""],
    ["hash", r.h ? (hx ? `${r.h} (${hx})` : r.h) : "none in the file"], ["position", two(r.p) + (r.nopos ? " (none in the file)" : "")], ["base drop", dropSummary], ["category", rowTags(r).filter(t => !isData(t)).map(tagLabel).join("; ")],
    ["named by the data", (r.dn || []).map(d => { const s = src[d]; return `${s.f}: ${s.n}${s.o && s.o !== s.n ? " / " + s.o : ""}${s.v ? " (vanilla: " + s.v + ")" : ""} [${s.k}]${s.t ? " - " + s.t : ""}${s.u ? " - the data has no logic location for it" : ""}`; }).join("\n")],
    ["data filters", (r.nf || []).map(dlab).join("\n")],
    ["mod", r.m !== undefined ? S.mods[r.m].name : "none (the game's own)"], ["what it does", r.s ? r.s.join(", ") : ""],
    ["was at", r.was && r.s.includes("moved") ? two(r.was.p) : ""], ["was named", r.was && r.was.n !== r.n ? hnAct(r.was.n) + ` (${r.was.n})` : ""], ["changed", (r.keys || []).map(hnFld).join(", ")],
    ["gate", rowTags(r).includes("gate") ? r.gatename : ""], ["check", r.check], ["file", r.f], ["turn", r.r ? r.r.join(", ") : ""], ["size", enemyBox(r) ? enemyBox(r)[1].map((v, i) => (v - enemyBox(r)[0][i]).toFixed(2)).join(" by ") : ""]], r.p, needsOf(r));
  if (S.stack.list.length > 1 && S.stack.list.includes(i)) {
    S.stack.idx = S.stack.list.indexOf(i);
    const prevBtn = el("button", { textContent: "Prev" }); prevBtn.addEventListener("click", () => cycleStack(-1));
    const nextBtn = el("button", { textContent: "Next" }); nextBtn.addEventListener("click", () => cycleStack(1));
    const listBtn = el("button", { textContent: "List" }); listBtn.addEventListener("click", e => { e.stopPropagation(); showStackPop(S.stack.clientX || 260, S.stack.clientY || 140); });
    const sw = el("div", { className: "card-stack" }, el("strong", { textContent: `Stacked ${S.stack.idx + 1} / ${S.stack.list.length}` }), prevBtn, nextBtn, listBtn);
    $("card").prepend(sw);
  }
  const lines = stateLines(names); if (lines.length) $("card").querySelector(".row").after(...lines);
  $("card").querySelector(".row").append(...copies(names[0], r.h, r.p));
  if (window.DevTools) {
    const dt = window.DevTools;
    const mkNav = (label, href, fn, title) => typeof dt.navLink === "function"
      ? dt.navLink(label, "dt-linkbtn", href, fn, title)
      : (() => { const b = el("button", { className: "dt-linkbtn", textContent: label, title: title || "" }); b.addEventListener("click", fn); return b; })();
    const nav = el("div", { className: "row dt-navrow" });
    for (const gi of r.groups || []) {
      const g = S.map && S.map.groups && S.map.groups[gi];
      if (!g || g.k !== "ai") continue;
      const gLbl = g.n ? ((typeof window !== "undefined" && window.HumanNames && window.HumanNames.field(g.n.replace(/\.logic\.module$/, ""))) || g.n) : "AiGroup";
      nav.append(mkNav("Graph: " + gLbl, dt.hrefGraph ? dt.hrefGraph("", { map: S.map.area, actorHash: r.h }) : "#", () => dt.openGraph("", { hash: g.h, logic: g.n, map: S.map.area, actorHash: r.h }), "Open AiGroup in Graph (Ctrl+click for new tab)"));
    }
    if (r.n) {
      nav.append(mkNav(isEnemy(r.n) ? "Graph: Enemy Pack / AI" : "Graph: Actor Pack", dt.hrefGraphKind ? dt.hrefGraphKind(r.n) : "#", () => dt.openGraphKind(r.n), "Open Actor Pack in Graph (Ctrl+click for new tab)"));
    }
    if (isEnemy(r.n)) {
      const qVal = hx || r.h || r.n;
      nav.append(mkNav("Data: Placement", dt.hrefData ? dt.hrefData("placements", qVal, { exact: true }) : "#", () => dt.openData("placements", qVal, { exact: true }), "Open this placement in Data (Ctrl+click for new tab)"));
      nav.append(mkNav("Data: Kind", dt.hrefData ? dt.hrefData("kinds", r.n, { exact: true }) : "#", () => dt.openData("kinds", r.n, { exact: true }), "Open this enemy kind in Data (Ctrl+click for new tab)"));
    } else if (r.h && (r.groups || []).length) {
      nav.append(mkNav("RomFS: AiGroups", "#", () => dt.openRomfs("groups", S.map ? S.map.name : "")));
    }
    if (rowTags(r).includes("gate") && r.gatename) {
      nav.append(mkNav("Data: Gate", dt.hrefData ? dt.hrefData("gates", r.gatename, { exact: true }) : "#", () => dt.openData("gates", r.gatename, { exact: true }), "Open this gate in Data (Ctrl+click for new tab)"));
    }
    if (nav.childNodes.length) $("card").querySelector(".row").after(nav);
  }
  if (typeof EM !== "undefined" && EM.open && typeof MV !== "undefined" && !S._syncingFromEm && r.h) {
    const match = (EM.rows || []).find(p => p.hash && (String(p.hash) === String(r.h) || (hx && String(p.hash).toLowerCase() === hx.toLowerCase())));
    if (match && (!MV.picked || MV.picked.size !== 1 || !MV.picked.has(match.id))) {
      MV.picked = new Set([match.id]);
      MV.map = EM.name;
      if (typeof mvRefresh === "function") mvRefresh();
    }
  }
  const lk = linkedEl(r); if (lk) $("card").append(lk);
  if (window.CrossMap && window.CrossMap.attachCard && S.map && r.h) {
    window.CrossMap.attachCard($("card"), S.map.name, r);
  }
  if (window.MapActorsPanel && window.MapActorsPanel.refresh) window.MapActorsPanel.refresh();
  changed();
}
async function refreshMapActors(keepHash) {
  if (!S.map) return;
  const name = S.map.name;
  try {
    const [m, sj] = await Promise.all([
      get("/api/map?name=" + encodeURIComponent(name)),
      get("/api/search").catch(() => null)
    ]);
    if (!S.map || S.map.name !== name) return;
    S.map.named = m.named;
    S.map.loc = m.loc || S.map.loc || {};
    S.map.rows = m.rows;
    S.rows = m.rows;
    for (const r of S.rows) { r.col = COLOUR_ORDER.find(t => r.tags.includes(t)); r.kind = kindOfRow(r); }
    kindCheck();
    if (sj && sj.checks && typeof P !== "undefined") {
      P.checks = sj.checks;
      P.byName = new Map(sj.checks.map(c => [c.n, c]));
      if (typeof showFound === "function") showFound();
    }
    rebuild();
    absentShow();
    if (window.LogicEditor && window.LogicEditor.onMapActorsRefreshed) window.LogicEditor.onMapActorsRefreshed();
    if (keepHash) {
      const idx = S.rows.findIndex(r => r.h === String(keepHash));
      if (idx >= 0) select(idx);
    }
  } catch (e) {
    fail(`Map reload failed: ${e.message}`);
  }
}
function updateMultiBar() {
  const bar = $("msel-bar"), cnt = $("msel-cnt");
  if (!bar || !cnt) return;
  const n = S.multi ? S.multi.size : 0;
  bar.style.display = n ? "inline-flex" : "none";
  cnt.textContent = n + " selected";
}
function clearMulti() { if (S.multi) S.multi.clear(); updateMultiBar(); touch(); }
if ($("msel-clear")) $("msel-clear").addEventListener("click", clearMulti);
if ($("msel-edit")) $("msel-edit").addEventListener("click", () => {
  const hashes = [...S.multi].map(i => S.rows[i] && S.rows[i].h).filter(Boolean);
  if (hashes.length && window.DevTools) window.DevTools.openLogic({ sub: "edit", hashes });
});
function click(x, y, shift, clientX, clientY) {
  const hits = pickActors(x, y);
  if (hits.length) {
    const i = hits[0];
    if (shift && S.multi) {
      if (S.multi.has(i)) S.multi.delete(i); else S.multi.add(i);
      updateMultiBar(); touch();
      return;
    }
    if (hits.length > 1) {
      const sameSpot = Math.hypot(x - S.stack.x, y - S.stack.y) <= 6 * devicePixelRatio && S.stack.list.length === hits.length && S.stack.list[0] === hits[0];
      if (sameSpot) {
        S.stack.idx = (S.stack.idx + 1) % hits.length;
      } else {
        S.stack = { list: hits, idx: 0, x, y, clientX: clientX || 260, clientY: clientY || 140 };
      }
      select(S.stack.list[S.stack.idx]);
      showStackPop(S.stack.clientX, S.stack.clientY);
      return;
    }
    S.stack.list = [];
    hideStackPop();
    return select(i);
  }
  S.stack.list = [];
  hideStackPop();
  const h = pickHit(x, y), g = h ? h.at : null; S.sel = -1; S.ground = g;
  if (h) surfaceCard(h); else $("card").style.display = "none";
  touch();
}

function loadMinimapArt(name, seq) {
  get("/api/minimap?map=" + encodeURIComponent(name)).then(info => {
    if (seq !== S.seq || !info || !info.found || !info.url) return;
    const img = new Image();
    img.onload = () => {
      if (seq !== S.seq) return;
      S.miniArt = { img, cx: info.cx, cz: info.cz, spanX: info.span_x, spanZ: info.span_z };
      S.miniBounds = null;
      touch();
    };
    img.src = info.url;
  }).catch(() => {});
}

function minimapBounds() {
  if (S.miniArt) {
    return { cx: S.miniArt.cx, cz: S.miniArt.cz, span: Math.max(S.miniArt.spanX, S.miniArt.spanZ) * 1.04 };
  }
  if (S.miniBounds) return S.miniBounds;
  let minX = Infinity, maxX = -Infinity, minZ = Infinity, maxZ = -Infinity;
  for (const t of S.tiles) {
    for (const c of t.chunks) {
      if (c[2] < minX) minX = c[2];
      if (c[5] > maxX) maxX = c[5];
      if (c[4] < minZ) minZ = c[4];
      if (c[7] > maxZ) maxZ = c[7];
    }
  }
  if (!isFinite(minX)) {
    for (const r of S.rows) {
      if (r.p[0] < minX) minX = r.p[0];
      if (r.p[0] > maxX) maxX = r.p[0];
      if (r.p[2] < minZ) minZ = r.p[2];
      if (r.p[2] > maxZ) maxZ = r.p[2];
    }
  }
  if (!isFinite(minX)) return { cx: 0, cz: 0, span: 100 };
  const cx = (minX + maxX) * 0.5, cz = (minZ + maxZ) * 0.5;
  const span = Math.max(20, Math.max(maxX - minX, maxZ - minZ) * 1.12);
  S.miniBounds = { cx, cz, span };
  return S.miniBounds;
}
function minimapFrame() {
  const b = minimapBounds();
  const z = Math.max(1, Math.min(12, S.miniZoom || 1));
  const span = b.span / z;
  const cx = z > 1.01 ? S.t[0] : b.cx;
  const cz = z > 1.01 ? S.t[2] : b.cz;
  return { cx, cz, span };
}
function drawMinimap(F) {
  const cv = $("minimap");
  if (!cv) return;
  const show = !!(S.vis.minimap && S.mode !== "2d" && S.map);
  cv.style.display = show ? "block" : "none";
  if (!show) return;
  const dpr = devicePixelRatio || 1;
  const sizePx = Math.round(200 * dpr);
  if (cv.width !== sizePx || cv.height !== sizePx) { cv.width = sizePx; cv.height = sizePx; }
  const ctx = cv.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, sizePx, sizePx);
  const mf = minimapFrame();
  const toX = wx => ((wx - mf.cx) / mf.span + 0.5) * sizePx;
  const toY = wz => ((wz - mf.cz) / mf.span + 0.5) * sizePx;
  ctx.strokeStyle = "#ffffff12";
  ctx.lineWidth = 1;
  for (let i = 1; i < 4; i++) {
    const p = sizePx * i / 4;
    ctx.beginPath(); ctx.moveTo(p, 0); ctx.lineTo(p, sizePx); ctx.moveTo(0, p); ctx.lineTo(sizePx, p); ctx.stroke();
  }
  if (S.miniArt && S.miniArt.img && S.miniArt.img.complete) {
    const a = S.miniArt;
    const x1 = toX(a.cx - a.spanX * 0.5), y1 = toY(a.cz - a.spanZ * 0.5);
    const w = (a.spanX / mf.span) * sizePx, h = (a.spanZ / mf.span) * sizePx;
    ctx.drawImage(a.img, x1, y1, w, h);
  } else {
    ctx.fillStyle = "#5f748f55";
    for (const t of S.tiles) {
      for (const c of t.chunks) {
        const x1 = toX(c[2]), x2 = toX(c[5]), y1 = toY(c[4]), y2 = toY(c[7]);
        if (x2 < 0 || x1 > sizePx || y2 < 0 || y1 > sizePx) continue;
        ctx.fillRect(x1, y1, Math.max(1.5, x2 - x1), Math.max(1.5, y2 - y1));
      }
    }
  }
  for (const i of S.shown) {
    const r = S.rows[i];
    const px = toX(r.p[0]), py = toY(r.p[2]);
    if (px < -4 || px > sizePx + 4 || py < -4 || py > sizePx + 4) continue;
    const ly = S.layerMatches.get(i);
    ctx.fillStyle = (ly && ly[0] && ly[0].color) || (TAGS[r.col] ? TAGS[r.col][1] : "#8d99a8");
    const rad = ly ? 3 * dpr : (r.col === "base" ? 1.6 : 2.3) * dpr;
    ctx.beginPath(); ctx.arc(px, py, rad, 0, 7); ctx.fill();
  }
  if (S.sel >= 0 && S.rows[S.sel]) {
    const sr = S.rows[S.sel], sx = toX(sr.p[0]), sy = toY(sr.p[2]);
    ctx.strokeStyle = "#fff"; ctx.lineWidth = 1.8 * dpr;
    ctx.beginPath(); ctx.arc(sx, sy, 5 * dpr, 0, 7); ctx.stroke();
  }
  if (typeof L !== "undefined" && L.now && L.now.moving && S.map && L.now.map === S.map.name) {
    const lx = toX(L.now.pos[0]), ly = toY(L.now.pos[2]);
    ctx.fillStyle = "#39ff88"; ctx.beginPath(); ctx.arc(lx, ly, 4 * dpr, 0, 7); ctx.fill();
  }
  const ex = toX(F.e[0]), ey = toY(F.e[2]);
  const fx = F.f[0], fz = F.f[2], fl = Math.hypot(fx, fz) || 1;
  ctx.strokeStyle = "#6aa0ff"; ctx.fillStyle = "#6aa0ff"; ctx.lineWidth = 1.6 * dpr;
  ctx.beginPath(); ctx.moveTo(ex, ey); ctx.lineTo(ex + fx / fl * 16 * dpr, ey + fz / fl * 16 * dpr); ctx.stroke();
  ctx.beginPath(); ctx.arc(ex, ey, 3.2 * dpr, 0, 7); ctx.fill();
  ctx.fillStyle = "#9aa3b2"; ctx.font = `bold ${10 * dpr}px system-ui, sans-serif`;
  ctx.fillText("N", sizePx - 14 * dpr, 13 * dpr);
}
(function wireMinimap() {
  const cv = $("minimap");
  if (!cv) return;
  let st = null, clickTimer = null;
  const cancelClick = () => { if (clickTimer !== null) { clearTimeout(clickTimer); clickTimer = null; } };
  const jumpAt = (e, mf) => {
    if (!S.map) return;
    const b = cv.getBoundingClientRect();
    const u = (e.clientX - b.left) / (b.width || 1) - 0.5;
    const v = (e.clientY - b.top) / (b.height || 1) - 0.5;
    S.t = [mf.cx + u * mf.span, S.t[1], mf.cz + v * mf.span];
    changed();
  };
  cv.addEventListener("pointerdown", e => {
    if (e.button !== 0 || !S.map) return;
    cancelClick();
    const mf = minimapFrame();
    const zoomed = (S.miniZoom || 1) > 1.01;
    st = { mf, zoomed, map: S.map, sx: e.clientX, sy: e.clientY, startT: S.t.slice(), dragged: false };
    try { cv.setPointerCapture(e.pointerId); } catch {}
    if (!zoomed) jumpAt(e, mf);
  });
  cv.addEventListener("pointermove", e => {
    if (!st || !S.map) return;
    const dx = e.clientX - st.sx, dy = e.clientY - st.sy;
    if (!st.zoomed) {
      jumpAt(e, st.mf);
      return;
    }
    if (!st.dragged && Math.hypot(dx, dy) < 4) return;
    st.dragged = true;
    const b = cv.getBoundingClientRect();
    const wx = -dx / (b.width || 1) * st.mf.span;
    const wz = -dy / (b.height || 1) * st.mf.span;
    S.t = [st.startT[0] + wx, st.startT[1], st.startT[2] + wz];
    changed();
  });
  const end = e => {
    if (!st) return;
    const cur = st;
    st = null;
    if (cur.zoomed && !cur.dragged && S.map === cur.map) {
      const pt = { clientX: e.clientX, clientY: e.clientY };
      cancelClick();
      clickTimer = setTimeout(() => {
        clickTimer = null;
        if (S.map === cur.map) jumpAt(pt, cur.mf);
      }, 220);
    }
  };
  cv.addEventListener("pointerup", end);
  cv.addEventListener("pointercancel", () => { cancelClick(); st = null; });
  cv.addEventListener("dblclick", e => {
    e.preventDefault();
    cancelClick();
    st = null;
    if (!S.map) return;
    S.miniZoom = 1;
    touch();
  });
  cv.addEventListener("wheel", e => {
    e.preventDefault();
    const k = Math.sign(e.deltaY);
    S.miniZoom = Math.max(1, Math.min(12, (S.miniZoom || 1) * (k > 0 ? 1 / 1.25 : 1.25)));
    touch();
  }, { passive: false });
})();

let drag = null;
const C = $("gl"), at = e => { const b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
C.addEventListener("contextmenu", e => e.preventDefault());
C.addEventListener("pointerdown", e => { C.focus(); try { C.setPointerCapture(e.pointerId); } catch {} drag = { x: e.clientX, y: e.clientY, far: 0, pan: e.button !== 0 || e.shiftKey, b: e.button }; });
C.addEventListener("pointermove", e => {
  if (!drag) { const i = pickActor(...at(e)); if (i !== S.hover) { S.hover = i; touch(); } return; }
  const dx = e.clientX - drag.x, dy = e.clientY - drag.y; drag.x = e.clientX; drag.y = e.clientY; drag.far += Math.abs(dx) + Math.abs(dy);
  if (drag.far < 4) return;
  if (S.mode === "2d") {
    if (drag.pan) {
      S.yaw -= dx * 0.006;
    } else {
      const oh = Math.max(0.5, S.d * Math.tan(FOV / 2));
      const k = 2 * oh / (C.clientHeight || 1);
      const r = [cos(S.yaw), 0, -sin(S.yaw)], u = [-sin(S.yaw), 0, -cos(S.yaw)];
      S.t = add(add(S.t, r, -dx * k), u, dy * k);
    }
    changed();
    return;
  }
  if (drag.pan) { const k = (S.mode === "fly" ? 20 : S.d) * 2 * Math.tan(FOV / 2) / C.clientHeight; S.t = add(add(S.t, rightv(), -dx * k), upv(), dy * k); }
  else { const k = S.mode === "fly" ? 0.003 : 0.006; S.yaw -= dx * k; S.pitch = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, S.pitch - dy * k)); }
  changed();
});
C.addEventListener("pointerup", e => { if (drag && drag.far < 4 && drag.b === 0 && !gsClick(...at(e), e.shiftKey) && !svClick(...at(e), e.shiftKey) && !(typeof EM !== "undefined" && EM.open && typeof emPickGate === "function" && emPickGate(...at(e))) && !(window.LogicEditor && window.LogicEditor.uncoveredClick && window.LogicEditor.uncoveredClick(...at(e)))) click(...at(e), e.shiftKey, e.clientX, e.clientY); drag = null; });
C.addEventListener("pointercancel", () => { drag = null; });
C.addEventListener("wheel", e => {
  e.preventDefault(); const k = Math.sign(e.deltaY);
  if (S.mode === "fly") S.t = add(S.t, fwd(), -k * 6 * (e.shiftKey ? 5 : 1)); else S.d = Math.max(0.5, Math.min(6000, S.d * (k > 0 ? 1.15 : 1 / 1.15)));
  changed();
}, { passive: false });
function setMode(m) {
  if (m === S.mode) return;
  if (m === "fly" && S.mode === "orbit") S.t = eye();
  else if (S.mode === "fly" && m !== "fly") S.t = add(S.t, fwd(), S.d);
  S.mode = m;
  if (m === "2d") S.pitch = -Math.PI / 2;
  modeShow(); syncVisUi(); changed();
}
function modeShow() {
  $("orbit").className = S.mode === "orbit" ? "on" : "";
  $("fly").className = S.mode === "fly" ? "on" : "";
  if ($("mode2d")) $("mode2d").className = S.mode === "2d" ? "on" : "";
}
function topDown() { if (S.mode === "2d") { S.yaw = 0; changed(); return; } setMode("orbit"); S.yaw = 0; S.pitch = -Math.PI / 2; changed(); }
$("orbit").addEventListener("click", () => setMode("orbit"));
$("fly").addEventListener("click", () => setMode("fly"));
if ($("mode2d")) $("mode2d").addEventListener("click", () => setMode("2d"));
if ($("minimap-btn")) $("minimap-btn").addEventListener("click", () => { S.vis.minimap = !S.vis.minimap; saveVis(); syncVisUi(); touch(); });
$("top").addEventListener("click", topDown);
$("reset").addEventListener("click", () => { if (S.start) { Object.assign(S, S.start); S.t = S.start.t.slice(); modeShow(); syncVisUi(); changed(); } });
$("link").addEventListener("click", () => { history.replaceState(null, "", hashText()); copy(location.href, $("link")); });
$("campos").addEventListener("click", () => copy(two(eye()), $("campos")));
const typing = e => e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement || Boolean(e.target && e.target.isContentEditable) || document.body.dataset.tab !== "map";
document.addEventListener("click", e => {
  const pop = $("stack-pop");
  if (pop && pop.style.display === "block" && !pop.contains(e.target) && e.target !== C && !($("card") && $("card").contains(e.target))) {
    hideStackPop();
  }
});
window.addEventListener("keydown", e => {
  if (e.key === "Escape") { hideStackPop(); return; }
  if (typing(e) || e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.key === "Tab" && S.stack.list.length > 1) {
    e.preventDefault();
    cycleStack(e.shiftKey ? -1 : 1);
    return;
  }
  const k = e.key.toLowerCase(); keys.add(k);
  if (e.repeat) return;
  move(0.03);
  if (k === "f") setMode(S.mode === "fly" ? "orbit" : "fly"); else if (k === "2") setMode(S.mode === "2d" ? "orbit" : "2d"); else if (k === "t") topDown(); else if (k === "r") $("reset").click();
});
window.addEventListener("keyup", e => keys.delete(e.key.toLowerCase()));
window.addEventListener("blur", () => keys.clear());
C.addEventListener("webglcontextlost", e => { e.preventDefault(); fail("The graphics card dropped this page. Reload it."); });

async function loadMaps() {
  S.seq++; drop(); S.rows = []; S.failed = []; S.empty = 0;
  S.dataReady = false; S.map = null; S.gameSeq++; S.boxes = null; S.boxesWhy = ""; S.loc = null; S.locWhy = "";
  let r;
  try { r = await get("/api/maps"); } catch (e) { fail(`The list of maps can't be read: ${e.message}`); $("maps").textContent = "none"; return false; }
  S.maps = r.maps; S.mods = r.mods; S.notes = r.notes; S.data = [{ id: "check", setting: "", label: "Checks with these settings", why: "What the chosen settings or seed make a check" }, { id: "reach", setting: "", label: "Can be reached", why: "What the logic says can be reached with the chosen items" },
    { id: "got", setting: "", label: "Collected in the running game", why: "Needs a running game" }, ...r.named.filters.filter(f => !f.setting)]; S.unmappable = r.named.unmappable;
  $("source").textContent = `Names and rules from OOTRR ${r.source.text || "(commit not known)"}`;
  S.dataReady = true; for (const d of S.data) S.on[d.id] = (S.dataOn || []).includes(d.id);
  $("none").style.display = "none";
  showFilters(); listMaps(); showMods(); notes(); status(); absentShow(); rebuild();
  return true;
}
window.mapview = { S, bench, frame, project, inCut, visibleY, touch, pickActor, pickActors, pickGround, pickHit, openMap, refreshMapActors, two, labelOf, locNameOf, ootrrNamesOf: ootrrNames, actorQueryCtx, layerMatchesOf: i => S.layerMatches.get(i) || [], tagColorOf: r => (TAGS[r.col] ? TAGS[r.col][1] : "#8d99a8"), revealActor: i => typeof reveal === "function" ? reveal(i) : [], select, draw, hashText, applyMapHash, syncVisUi, setMode, cycleStack };
