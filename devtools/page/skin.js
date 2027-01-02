const SK = {
  kinds: [],
  kind: "",
  asked: "",
  skins: [],
  skin: "",
  note: "",
  parts: [],
  store: {},
  hist: [],
  at: 0,
  savedKey: "",
  name: "",
  recipes: [],
  saving: false,
  ask: null,
  askMod: false,
  original: false,
  beforeUrl: "",
  afterUrl: "",
  flight: false,
  pending: null,
  loaded: false,
  live: false,
  liveFlight: false,
  liveAgain: false,
  liveSent: {},
  liveRun: null,
  gen: 0,
  waiting: "",
  waitTimer: 0,
  look: null,
  lookFlight: false,
  lookAgain: false,
  hoverTimer: 0,
  over: -1,
  drag: false,
  arm: -1,
  show: -1,
  grab: null,
  mats: null,
  glow: {},
  glowSent: {},
  glowFlight: false,
  glowAgain: false,
  glowRun: null,
  mod: null,
  modFor: "",
  modReadFor: "",
  modBusy: false,
  modSend: false,
  modAgain: false,
  modGen: 0
};

const SK_MAX_PARTS = 8;
const SK_SAVING_OFF = "Saving is off: DevTools was started without --longshot-mod.";
const SK_REST_MS = 120;
const SK_SLOW_MS = 1500;
const SK_LOADING = "Loading";
const SK_SLOW = "Loading. The first load after a restart takes about 10 seconds.";
const SK_STEPS = 100;
const SK_DEFAULT_KIND = "Enemy_LikeLike";
const SK_REACH = { min: 5, max: 90, step: 1, start: 15 };
const SK_LIGHT = { min: 0, max: 1, step: 0.01 };
const SK_REM = "/".repeat(2) + " ";
const SK_TEXT_TYPES = ["", "text", "number", "search", "email", "url", "tel", "password"];
const SK_MIN_BOX = 0.02;
const SK_CLICK_PX = 4;
const SK_GLOW = { min: 0, max: 40, step: 0.01 };
const SK_GLOW_PARAM = "ns_emission_intensity";
const SK_LOCKED = "His animation sets this glow.";
const SK_NO_PICK = "Glow strength shows on one enemy: pick one with Scan Nearby first.";

function skById(id) {
  return typeof document === "undefined" ? null : document.getElementById(id);
}

function skClear(el) {
  if (!el) return;
  while (el.firstChild) el.removeChild(el.firstChild);
}

function skEl(tag, props, kids) {
  const el = document.createElement(tag);
  for (const k of Object.keys(props || {})) el[k] = props[k];
  for (const c of kids || []) el.appendChild(c);
  return el;
}

function skNum(n) {
  const v = Math.round(Number(n) * 100) / 100;
  return Number.isInteger(v) ? v.toFixed(1) : String(v);
}

function skClamp(v, lo, hi) {
  const n = Number(v);
  if (!Number.isFinite(n)) return lo;
  return Math.min(hi, Math.max(lo, n));
}

function skHex(s) {
  const m = /^#([0-9a-fA-F]{6})$/.exec(String(s || ""));
  if (!m) return [0, 0, 0];
  const v = parseInt(m[1], 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

function skGuessRgb(grey, hue) {
  if (grey) return "#808080";
  const f = n => {
    const k = (n + hue / 60) % 6;
    const v = 0.7 - 0.42 * Math.max(0, Math.min(k, 4 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, "0");
  };
  return "#" + f(5) + f(3) + f(1);
}

function skBody(p) {
  const o = p.to ? { to: p.to } : {};
  o.pick = p.pick;
  o.light = [p.lo, p.hi];
  if (p.pick === "hue") {
    o.mid = p.hue;
    o.span = p.span;
  }
  if (p.area) o.area = p.area.slice();
  return o;
}

function skArea(a) {
  if (!Array.isArray(a) || a.length !== 4) return null;
  const v = a.map(n => skClamp(n, 0, 1));
  return v[0] < v[2] && v[1] < v[3] ? v : null;
}

function skSaved(p) {
  const o = skBody(p);
  o.rgb = p.rgb;
  return o;
}

function skFromBody(b) {
  const grey = b.pick === "grey";
  const light = Array.isArray(b.light) ? b.light : [0, 1];
  const hue = grey ? 0 : skClamp(b.mid, 0, 360);
  const rgb = /^#[0-9a-fA-F]{6}$/.test(String(b.rgb || "")) ? String(b.rgb) : skGuessRgb(grey, hue);
  return {
    rgb,
    to: b.to ? String(b.to) : null,
    hue,
    pick: grey ? "grey" : "hue",
    span: grey ? SK_REACH.start : skClamp(b.span, SK_REACH.min, SK_REACH.max),
    lo: skClamp(light[0], 0, 1),
    hi: skClamp(light[1], 0, 1),
    area: skArea(b.area),
    empty: false
  };
}

function skBodies() {
  return SK.parts.map(skBody);
}

function skKey() {
  return JSON.stringify([SK.kind, SK.skin, skBodies()]);
}

function skStash() {
  if (SK.skin) SK.store[SK.skin] = SK.parts;
}

function skMap() {
  const m = Object.assign({}, SK.store);
  if (SK.skin) m[SK.skin] = SK.parts;
  return m;
}

function skUsed() {
  const m = skMap();
  return Object.keys(m).filter(k => m[k].length > 0).sort();
}

function skGlowObj() {
  const o = {};
  for (const k of Object.keys(SK.glow).sort()) o[k] = SK.glow[k];
  return o;
}

function skHasAny() {
  return skUsed().length > 0 || Object.keys(SK.glow).length > 0;
}

function skMissing() {
  const m = skMap();
  for (const k of skUsed()) {
    const i = m[k].findIndex(p => !p.to);
    if (i >= 0) return "Part " + (i + 1) + " of " + k + " has no new colour yet. Choose one, or remove the part.";
  }
  return "";
}

function skSnap() {
  const m = skMap();
  const out = {};
  for (const k of skUsed()) out[k] = m[k].map(skSaved);
  return JSON.stringify({ skins: out, glow: skGlowObj() });
}

function skRecipeObj(saved) {
  const m = skMap();
  const skins = {};
  for (const k of skUsed()) skins[k] = m[k].map(saved ? skSaved : skBody);
  const o = {};
  if (SK.name) o.name = SK.name;
  o.enemy = SK.kind;
  o.skins = skins;
  if (Object.keys(SK.glow).length) o.glow = skGlowObj();
  return o;
}

function skRecipe() {
  return JSON.stringify(skRecipeObj(false), null, 2);
}

function skRustLine(p) {
  const c = skHex(p.to);
  const head = "Tint::new([" + c.join(", ") + "])";
  const mid = p.pick === "grey" ? ".grey(6.0, 18.0)" : ".band(" + skNum(p.hue) + ", " + skNum(p.span) + ").chroma(3.0, 12.0)";
  const line = head + mid + ".light(" + skNum(p.lo) + ", " + skNum(p.hi) + ")";
  return p.area ? SK_REM + "only inside [" + p.area.map(skNum).join(", ") + "]\n" + line : line;
}

function skRust() {
  const m = skMap();
  const out = skUsed().map(k => SK_REM + k + "\n" + m[k].map(skRustLine).join("\n"));
  const g = skGlowObj();
  const lines = Object.keys(g).map(k => SK_REM + "glow strength of " + k + ": " + skNum(g[k]));
  if (lines.length) out.push(lines.join("\n"));
  return out.join("\n\n");
}

function skStatus(text, cls) {
  const el = skById("sk-status");
  if (!el) return;
  el.textContent = text;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function skSetPic(id, url) {
  const el = skById(id);
  if (!el) return;
  if (url) el.src = url;
  else el.removeAttribute("src");
}

function skDrawAfter() {
  skSetPic("sk-after", SK.original ? SK.beforeUrl : SK.afterUrl);
}

function skShowWait() {
  for (const id of ["sk-before-wait", "sk-after-wait"]) {
    const el = skById(id);
    if (!el) continue;
    el.textContent = SK.waiting;
    el.hidden = !SK.waiting;
  }
}

function skLoading(on) {
  if (on && SK.waiting) return;
  clearTimeout(SK.waitTimer);
  SK.waiting = on ? SK_LOADING : "";
  if (on) {
    SK.waitTimer = setTimeout(() => {
      if (!SK.waiting) return;
      SK.waiting = SK_SLOW;
      skShowWait();
    }, SK_SLOW_MS);
  }
  skShowWait();
}

function skPlain() {
  clearTimeout(SK.hoverTimer);
  SK.look = null;
  skSetPic("sk-before", SK.beforeUrl);
}

function skLookKey() {
  return JSON.stringify([SK.gen, SK.look, SK.parts.length, SK.parts.map(p => p.area || null)]);
}

async function skLook() {
  if (SK.lookFlight) {
    SK.lookAgain = true;
    return false;
  }
  SK.lookFlight = true;
  let shown = false;
  for (;;) {
    SK.lookAgain = false;
    if (!SK.look || !SK.skin || !SK.beforeUrl) break;
    const key = skLookKey();
    let res = null;
    let err = null;
    try {
      res = await skJson("/api/skin/pick", Object.assign({ skin: SK.skin, parts: skBodies() }, SK.look));
    } catch (e) {
      err = e;
    }
    if (SK.look && key === skLookKey()) {
      if (err) skStatus(String(err.message || err), "bad");
      else {
        skSetPic("sk-before", "data:image/png;base64," + res.png);
        shown = true;
      }
    }
    if (!SK.lookAgain) break;
  }
  SK.lookFlight = false;
  return shown;
}

function skShowLook(want) {
  clearTimeout(SK.hoverTimer);
  SK.look = want;
  return skLook();
}

function skAt(ev) {
  const el = skById("sk-before") || ev.currentTarget || ev.target;
  const r = el.getBoundingClientRect();
  if (!r.width || !r.height) return null;
  return [skClamp((ev.clientX - r.left) / r.width, 0, 1), skClamp((ev.clientY - r.top) / r.height, 0, 1)];
}

function skHover(ev) {
  clearTimeout(SK.hoverTimer);
  if (!SK.skin || !SK.beforeUrl || SK.grab) return false;
  const at = skAt(ev);
  if (!at) return false;
  SK.hoverTimer = setTimeout(() => {
    if (SK.parts.length < SK_MAX_PARTS) skShowLook({ at, reach: SK_REACH.start });
  }, SK_REST_MS);
  return true;
}

function skClearPics() {
  SK.gen += 1;
  clearTimeout(SK.hoverTimer);
  SK.look = null;
  SK.beforeUrl = "";
  SK.afterUrl = "";
  SK.pending = null;
  SK.arm = -1;
  SK.show = -1;
  SK.grab = null;
  skSetPic("sk-before", "");
  skSetPic("sk-after", "");
  const cap = skById("sk-cap");
  if (cap) cap.textContent = "";
  skBoxUi();
}

function skRenderSkins() {
  const sel = skById("sk-skin");
  const row = skById("sk-skin-row");
  if (row) row.hidden = SK.skins.length < 2;
  if (!sel) return;
  skClear(sel);
  for (const s of SK.skins) {
    const o = document.createElement("option");
    o.value = s.name;
    const lbl = (typeof window !== "undefined" && window.HumanNames && window.HumanNames.texture(s.name)) || s.name;
    o.textContent = lbl + " (" + s.w + " x " + s.h + ")" + (s.glow ? " glow" : "");
    o.title = s.name;
    sel.appendChild(o);
  }
  sel.value = SK.skin;
}

function skSyncPair(a, b, v) {
  if (a && (typeof document === "undefined" || document.activeElement !== a)) a.value = String(v);
  if (b && (typeof document === "undefined" || document.activeElement !== b)) b.value = String(v);
}

function skField(p, key, label, lim, after, drag, done) {
  const sl = skEl("input", { type: "range", min: String(lim.min), max: String(lim.max), step: String(lim.step), value: String(p[key]) });
  const nb = skEl("input", { type: "number", min: String(lim.min), max: String(lim.max), step: String(lim.step), value: String(p[key]) });
  nb.style.width = "70px";
  const set = (el, final) => {
    if (el.value === "" || !Number.isFinite(Number(el.value))) return;
    p[key] = skClamp(el.value, lim.min, lim.max);
    if (after) after();
    skSyncPair(sl, nb, p[key]);
    if (final) (done || skRelease)();
    else (drag || skPaint)(false);
  };
  for (const el of [sl, nb]) {
    el.addEventListener("input", () => set(el, false));
    el.addEventListener("change", () => {
      if (el.value === "") el.value = String(p[key]);
      set(el, true);
    });
  }
  const row = skEl("label", { className: "rc-ctrl" }, [skEl("span", { className: "sk-lab", textContent: label }), sl, nb]);
  return { row, inputs: [sl, nb], sync: () => skSyncPair(sl, nb, p[key]) };
}

function skGlowRow(m) {
  const h = { v: m.name in SK.glow ? SK.glow[m.name] : m.strength };
  const dot = skEl("span", { className: "sk-dot", title: "Changed", hidden: !(m.name in SK.glow) });
  const matLabel = (typeof window !== "undefined" && window.HumanNames && window.HumanNames.material(m.name)) || m.name;
  const f = skField(h, "v", matLabel, SK_GLOW, () => {
    if (h.v === m.strength) delete SK.glow[m.name];
    else SK.glow[m.name] = h.v;
    dot.hidden = !(m.name in SK.glow);
  }, () => {}, skGlowDone);
  f.row.title = m.name;
  const reset = skEl("button", { textContent: "Reset", ariaLabel: "Reset the glow strength of " + m.name, disabled: !!m.locked });
  reset.addEventListener("click", () => {
    delete SK.glow[m.name];
    h.v = m.strength;
    dot.hidden = true;
    f.sync();
    skGlowDone();
  });
  const kids = [f.row, dot, reset];
  if (m.locked) {
    for (const el of f.inputs) el.disabled = true;
    kids.push(skEl("span", { className: "sk-lab", textContent: SK_LOCKED }));
  }
  const row = skEl("div", { className: "rc-row sk-glow-row" + (m.locked ? " sk-locked" : "") }, kids);
  row.dataset.material = m.name;
  return row;
}

function skRenderGlow() {
  const box = skById("sk-glow");
  if (box) box.hidden = !SK.mats;
  const none = skById("sk-glow-none");
  if (none) none.hidden = !SK.mats || SK.mats.length > 0;
  const rows = skById("sk-glow-rows");
  if (!rows) return;
  skClear(rows);
  for (const m of SK.mats || []) rows.appendChild(skGlowRow(m));
}

function skGlowDone() {
  skRecord();
  return skGlowSend();
}

function skPartCard(p, i) {
  const swatch = skEl("span", { className: "sk-swatch", title: "Picked " + p.rgb });
  swatch.style.background = p.rgb;
  const col = skEl("input", { type: "color", value: p.to || p.rgb });
  const ask = skEl("span", { className: "sk-lab", textContent: "Choose a colour", hidden: !!p.to });
  col.addEventListener("input", () => {
    p.to = col.value;
    ask.hidden = true;
    skPaint(false);
  });
  col.addEventListener("change", () => {
    p.to = col.value;
    ask.hidden = true;
    skRelease();
  });
  const rm = skEl("button", { textContent: "Remove" });
  rm.addEventListener("click", () => {
    SK.parts.splice(i, 1);
    SK.arm = -1;
    SK.show = -1;
    skRenderParts();
    skRelease();
  });
  const draw = skEl("button", { textContent: "Draw area" });
  draw.dataset.draw = "1";
  draw.addEventListener("click", () => {
    SK.show = i;
    skArm(SK.arm === i ? -1 : i);
  });
  const whole = skEl("button", { textContent: "Whole skin" });
  whole.dataset.whole = "1";
  whole.addEventListener("click", () => {
    p.area = null;
    skBoxUi();
    if (SK.look) skLook();
    skRelease();
  });
  skDrawButtons(draw, whole, p, i);
  const kind = p.pick === "grey" ? "A grey part" : "Colour " + Math.round(p.hue) + " degrees";
  const kids = [
    skEl("div", { className: "rc-row" }, [
      skEl("strong", { textContent: "Part " + (i + 1) }),
      skEl("span", { className: "sk-lab", textContent: "Picked" }),
      swatch,
      skEl("span", { className: "sk-lab", textContent: kind }),
      skEl("span", { className: "sk-lab", textContent: "Becomes" }),
      col,
      ask,
      rm
    ]),
    skEl("div", { className: "rc-row" }, [draw, whole])
  ];
  if (p.pick === "hue") kids.push(skField(p, "span", "Reach (how far from the picked colour, 5 to 90)", SK_REACH, null).row);
  const dark = skField(p, "lo", "Darkest (0 to 1)", SK_LIGHT, () => {
    if (p.lo > p.hi) p.hi = p.lo;
    light.sync();
  });
  const light = skField(p, "hi", "Lightest (0 to 1)", SK_LIGHT, () => {
    if (p.hi < p.lo) p.lo = p.hi;
    dark.sync();
  });
  kids.push(dark.row);
  kids.push(light.row);
  const gone = skEl("div", { className: "rc-msg bad", textContent: "This part matches nothing.", hidden: !p.empty });
  gone.dataset.gone = "1";
  kids.push(gone);
  const card = skEl("div", { className: "sk-part" }, kids);
  card.dataset.index = String(i);
  card.addEventListener("mouseenter", () => {
    SK.over = i;
    SK.show = i;
    skBoxUi();
    skShowLook({ part: i });
  });
  card.addEventListener("mouseleave", () => {
    SK.over = -1;
    if (!SK.drag) skPlain();
  });
  card.addEventListener("input", ev => {
    if (ev.target === col) return;
    SK.drag = true;
    skShowLook({ part: i });
  });
  card.addEventListener("change", ev => {
    if (ev.target !== col) skDragEnd();
  });
  card.addEventListener("focusout", skDragEnd);
  return card;
}

function skDragEnd() {
  if (!SK.drag) return;
  SK.drag = false;
  if (!SK.look || SK.look.part !== SK.over) skPlain();
}

function skRenderParts() {
  SK.over = -1;
  SK.drag = false;
  if (SK.look) skPlain();
  skBoxUi();
  const box = skById("sk-parts");
  if (!box) return;
  skClear(box);
  SK.parts.forEach((p, i) => box.appendChild(skPartCard(p, i)));
  const hint = skById("sk-hint");
  if (hint) hint.hidden = SK.parts.length > 0 || !SK.skin;
  const add = skById("sk-count");
  if (add) add.textContent = SK.parts.length + " of " + SK_MAX_PARTS + " parts";
}

function skDrawButtons(draw, whole, p, i) {
  if (draw) {
    draw.textContent = SK.arm === i ? "Drawing area" : "Draw area";
    draw.className = SK.arm === i ? "sk-on" : "";
  }
  if (whole) whole.hidden = !p.area;
}

function skBoxUi() {
  if (!SK.parts[SK.arm]) SK.arm = -1;
  const p = SK.parts[SK.arm >= 0 ? SK.arm : SK.show];
  const a = p && SK.beforeUrl ? p.area : null;
  const el = skById("sk-area");
  if (el) {
    el.hidden = !a;
    const pc = v => skRound(v * 100) + "%";
    if (a) {
      el.style.left = pc(a[0]);
      el.style.top = pc(a[1]);
      el.style.width = pc(a[2] - a[0]);
      el.style.height = pc(a[3] - a[1]);
    }
  }
  const line = skById("sk-draw");
  if (line) line.hidden = SK.arm < 0;
  const box = skById("sk-parts");
  if (!box || !box.children) return;
  for (const card of Array.from(box.children)) {
    if (!card.querySelector) continue;
    const i = Number(card.dataset.index);
    if (SK.parts[i]) skDrawButtons(card.querySelector("[data-draw]"), card.querySelector("[data-whole]"), SK.parts[i], i);
  }
}

function skArm(i) {
  SK.arm = i;
  skBoxUi();
  return SK.arm === i;
}

function skRound(v) {
  return Math.round(v * 10000) / 10000;
}

function skShape(g, at) {
  const dx = at[0] - g.at[0];
  const dy = at[1] - g.at[1];
  if (g.mode === "move") {
    const o = g.orig;
    const mx = skClamp(dx, -o[0], 1 - o[2]);
    const my = skClamp(dy, -o[1], 1 - o[3]);
    return [o[0] + mx, o[1] + my, o[2] + mx, o[3] + my].map(skRound);
  }
  const x = skClamp(g.from[0] + dx, 0, 1);
  const y = skClamp(g.from[1] + dy, 0, 1);
  const a = [Math.min(g.anchor[0], x), Math.min(g.anchor[1], y), Math.max(g.anchor[0], x), Math.max(g.anchor[1], y)].map(skRound);
  return a[2] - a[0] < SK_MIN_BOX || a[3] - a[1] < SK_MIN_BOX ? null : a;
}

function skDown(ev) {
  if (ev.button || SK.grab || !SK.skin || !SK.beforeUrl) return false;
  const at = skAt(ev);
  if (!at) return false;
  const i = SK.arm >= 0 ? SK.arm : SK.show;
  const p = SK.parts[i] || null;
  const o = p ? p.area : null;
  const h = (ev.target && ev.target.dataset && ev.target.dataset.h) || "";
  const mode = SK.arm >= 0 && p ? "draw" : o && h ? h : "click";
  const c = o ? { nw: [2, 3, 0, 1], ne: [0, 3, 2, 1], sw: [2, 1, 0, 3], se: [0, 1, 2, 3] }[mode] : null;
  const anchor = c ? [o[c[0]], o[c[1]]] : at;
  const from = c ? [o[c[2]], o[c[3]]] : at;
  clearTimeout(SK.hoverTimer);
  SK.grab = { id: ev.pointerId, mode, p, at, x: ev.clientX, y: ev.clientY, orig: o, anchor, from, moved: false, painted: false, box: null };
  const t = ev.currentTarget;
  if (t && t.setPointerCapture && ev.pointerId !== undefined) t.setPointerCapture(ev.pointerId);
  if (ev.preventDefault) ev.preventDefault();
  return true;
}

function skMove(ev) {
  const g = SK.grab;
  if (!g || ev.pointerId !== g.id) return false;
  if (!g.moved && Math.hypot(ev.clientX - g.x, ev.clientY - g.y) < SK_CLICK_PX) return false;
  if (!g.moved) {
    g.moved = true;
    skPlain();
  }
  if (g.mode === "click") return false;
  const at = skAt(ev);
  if (!at) return false;
  const a = skShape(g, at);
  if (g.mode === "draw") g.box = a;
  const next = a || (g.mode === "draw" ? g.orig : g.p.area);
  if (JSON.stringify(next) === JSON.stringify(g.p.area)) return false;
  g.p.area = next;
  g.painted = true;
  skBoxUi();
  skPaint(false);
  return true;
}

function skUp(ev) {
  const g = SK.grab;
  if (!g || ev.pointerId !== g.id) return false;
  const up = ev.type === "pointerup";
  if (up) skMove(ev);
  SK.grab = null;
  if (!g.moved) return up ? skClick(ev) : false;
  if (g.mode === "click") return false;
  if (g.box) {
    SK.show = SK.parts.indexOf(g.p);
    skArm(-1);
  }
  if (!g.painted) return false;
  return skRelease();
}

function skMarkEmpty(list) {
  const box = skById("sk-parts");
  const set = new Set(Array.isArray(list) ? list : []);
  SK.parts.forEach((p, i) => {
    p.empty = set.has(i);
  });
  if (!box || !box.children) return;
  for (const card of Array.from(box.children)) {
    const g = card.querySelector ? card.querySelector("[data-gone]") : null;
    const idx = Number(card.dataset && card.dataset.index);
    if (g) g.hidden = !set.has(idx);
  }
}

async function skJson(url, body) {
  const opt = body === undefined
    ? { method: "GET", cache: "no-store" }
    : { method: "POST", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) };
  const r = await fetch(url, opt);
  let j = null;
  try { j = await r.json(); } catch { j = null; }
  if (!r.ok) {
    const e = new Error(j && j.error ? String(j.error) : "the server answered " + r.status);
    e.status = r.status;
    throw e;
  }
  return j || {};
}

async function skLoadPic(name) {
  const r = await fetch("/api/skin.png?name=" + encodeURIComponent(name), { method: "GET", cache: "no-store" });
  if (!r.ok) {
    let j = null;
    try { j = await r.json(); } catch { j = null; }
    throw new Error(j && j.error ? String(j.error) : "the server answered " + r.status);
  }
  return skDataUrl(await r.blob());
}

function skDataUrl(blob) {
  return new Promise((resolve, reject) => {
    const fr = new FileReader();
    fr.onload = () => resolve(String(fr.result));
    fr.onerror = () => reject(new Error("the skin picture could not be read"));
    fr.readAsDataURL(blob);
  });
}

function skPaintDone(full, res, same) {
  SK.afterUrl = "data:image/png;base64," + res.png;
  skDrawAfter();
  if (!same) return;
  skMarkEmpty(res.empty);
  const cap = skById("sk-cap");
  if (!full) return;
  const skipped = Number(res.skipped) || 0;
  const text = skipped > 0
    ? "The build cannot recolour " + skipped + " of " + (Number(res.blocks) || 0) + " blocks of this skin, so those stay as they are."
    : "";
  if (cap) cap.textContent = text;
}

async function skPaint(full) {
  if (!SK.skin) return false;
  if (SK.flight) {
    SK.pending = { full: !!full || !!(SK.pending && SK.pending.full) };
    return false;
  }
  SK.flight = true;
  const key = skKey();
  const gen = SK.gen;
  const want = !!full;
  let res = null;
  let err = null;
  try {
    res = await skJson("/api/skin/paint", { skin: SK.skin, parts: skBodies(), full: want });
  } catch (e) {
    err = e;
  }
  SK.flight = false;
  const same = key === skKey();
  const open = gen === SK.gen;
  const next = SK.pending;
  SK.pending = null;
  let shown = false;
  if (open && err && same) {
    SK.afterUrl = "";
    skSetPic("sk-after", "");
    SK.note = String(err.message || err);
    skStatus(SK.note, "bad");
  } else if (open && !err) {
    skPaintDone(want, res, same);
    shown = true;
  }
  if (next) skPaint(next.full);
  return shown;
}

function skLiveSay(text, cls) {
  const el = skById("sk-live-msg");
  if (!el) return;
  el.textContent = text;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function skLiveNames() {
  const all = Array.from(new Set(skUsed().concat(Object.keys(SK.liveSent))));
  return all.filter(n => n === SK.skin).concat(all.filter(n => n !== SK.skin));
}

function skLiveStale(sent) {
  for (const k of Object.keys(sent)) sent[k] = null;
}

const skColoured = () => Object.values(skMap()).some(parts => parts.some(p => p.to));

async function skLiveSend() {
  if (!SK.live || !SK.skin) {
    if (SK.skin && skColoured()) skLiveSay("This colour is only on this page. Tick Show in game to send it to the game.", "bad");
    return false;
  }
  if (SK.liveFlight) {
    SK.liveAgain = true;
    return false;
  }
  SK.liveFlight = true;
  const run = skLiveRound();
  SK.liveRun = run;
  return run;
}

async function skLiveRound() {
  let ok = false;
  for (;;) {
    SK.liveAgain = false;
    const kind = SK.kind;
    const sent = SK.liveSent;
    const names = skLiveNames();
    const map = skMap();
    const todo = [];
    for (const name of names) {
      const parts = (map[name] || []).filter(p => p.to).map(skBody);
      const key = JSON.stringify(parts);
      if (parts.length ? sent[name] !== key : name in sent) todo.push({ name, parts, key });
    }
    ok = names.length > 0;
    let text = "";
    let wrote = 0;
    for (const t of todo) {
      if (!SK.live || SK.kind !== kind) {
        ok = false;
        break;
      }
      try {
        const res = await skJson("/api/skin/live", { op: "show", skin: t.name, parts: t.parts });
        if (t.parts.length) sent[t.name] = t.key;
        else delete sent[t.name];
        text = String(res.text || "");
        wrote += 1;
      } catch (e) {
        skLiveStale(sent);
        skLiveSay(String(e.message || e), "bad");
        ok = false;
        break;
      }
    }
    if (ok && wrote) {
      skLiveSay(wrote > 1 ? "Wrote " + wrote + " skin pictures into the skin preview. The game picks them up in a few seconds." : text, "ok");
    } else if (!names.length) {
      skLiveSay("Nothing to show yet: pick a part first.", "");
    } else if (ok && !skColoured()) {
      skLiveSay("Nothing to show yet: choose a new colour beside Becomes.", "bad");
    }
    if (!(SK.liveAgain && SK.live)) break;
  }
  SK.liveFlight = false;
  return ok;
}

function skGlowSay(text, cls) {
  const el = skById("sk-glow-msg");
  if (!el) return;
  el.textContent = text;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function skPicked() {
  return typeof RC === "undefined" || !RC.key || !RC.doc ? null : RC;
}

function skGlowSet(key, material, value) {
  return rcApiJson("/api/recolor/game", { op: "set", key, material, param: SK_GLOW_PARAM, value }).then(res => {
    if (res && res.ok === false) throw new Error(rcErrText(res, "the game refused the glow strength"));
    return res;
  });
}

function skGlowStale() {
  for (const k of Object.keys(SK.glowSent)) {
    for (const m of Object.keys(SK.glowSent[k])) SK.glowSent[k][m].v = null;
  }
}

function skGlowSend() {
  if (!SK.live) return Promise.resolve(false);
  if (SK.glowFlight) {
    SK.glowAgain = true;
    return Promise.resolve(false);
  }
  SK.glowFlight = true;
  SK.glowRun = skGlowRounds();
  return SK.glowRun;
}

async function skGlowRounds() {
  let ok = false;
  for (;;) {
    SK.glowAgain = false;
    ok = await skGlowRound();
    if (!(SK.glowAgain && SK.live)) break;
  }
  SK.glowFlight = false;
  return ok;
}

async function skGlowRound() {
  const rc = skPicked();
  const kind = SK.kind;
  const changed = Object.keys(SK.glow);
  if (!rc) {
    if (changed.length) skGlowSay(SK_NO_PICK, "bad");
    return false;
  }
  const file = String(rc.doc.file || "");
  if (file !== kind) {
    if (changed.length) skGlowSay("The enemy picked under Scan Nearby is " + (file || "unknown") + ", not " + kind + ", so no glow strength was sent.", "bad");
    return false;
  }
  const key = rc.key;
  const sent = SK.glowSent[key] || {};
  SK.glowSent[key] = sent;
  let wrote = 0;
  for (const m of SK.mats || []) {
    if (!SK.live || SK.kind !== kind) return false;
    const want = m.name in SK.glow ? SK.glow[m.name] : m.strength;
    if (!(m.name in SK.glow) && !(m.name in sent)) continue;
    if (sent[m.name] && sent[m.name].v === want) continue;
    try {
      await skGlowSet(key, m.name, want);
    } catch (e) {
      skGlowStale();
      skGlowSay(String(e.message || e), "bad");
      return false;
    }
    sent[m.name] = { v: want, base: m.strength };
    wrote += 1;
  }
  if (wrote) skGlowSay("Sent the glow strength to " + file + " [" + key + "].", "ok");
  return true;
}

async function skGlowBack() {
  if (SK.glowRun) await SK.glowRun;
  let back = 0;
  for (const key of Object.keys(SK.glowSent)) {
    const sent = SK.glowSent[key];
    for (const m of Object.keys(sent)) {
      try {
        await skGlowSet(key, m, sent[m].base);
      } catch (e) {
        if (String(e.message || e).includes("not_found: no actor")) break;
        skGlowSay(String(e.message || e), "bad");
        return false;
      }
      delete sent[m];
      back += 1;
    }
    delete SK.glowSent[key];
  }
  if (back) skGlowSay("Put back the game's glow strength.", "ok");
  return true;
}

function skHistUi() {
  const u = skById("sk-undo");
  const r = skById("sk-redo");
  if (u) u.disabled = SK.at <= 0;
  if (r) r.disabled = SK.at >= SK.hist.length - 1;
  skModDirty();
}

function skHistReset() {
  SK.hist = [skSnap()];
  SK.at = 0;
  SK.savedKey = SK.hist[0];
  skHistUi();
}

function skRecord() {
  const key = skSnap();
  if (key === SK.hist[SK.at]) return false;
  SK.hist.splice(SK.at + 1);
  SK.hist.push(key);
  while (SK.hist.length > SK_STEPS + 1) SK.hist.shift();
  SK.at = SK.hist.length - 1;
  skHistUi();
  return true;
}

function skRestore(key) {
  const doc = JSON.parse(key);
  SK.store = {};
  for (const k of Object.keys(doc.skins)) SK.store[k] = doc.skins[k].map(skFromBody);
  SK.parts = SK.store[SK.skin] || [];
  SK.glow = Object.assign({}, doc.glow);
}

async function skStep(d) {
  const to = SK.at + d;
  if (to < 0 || to >= SK.hist.length) return false;
  SK.at = to;
  skRestore(SK.hist[to]);
  skHistUi();
  skRenderParts();
  skRenderGlow();
  skPaint(true);
  skLiveSend();
  skGlowSend();
  return true;
}

function skUndo() {
  return skStep(-1);
}

function skRedo() {
  return skStep(1);
}

function skRelease() {
  skRecord();
  skPaint(true);
  return skLiveSend();
}

function skTyping(el) {
  if (!el) return false;
  const tag = String(el.tagName || "").toLowerCase();
  if (tag === "textarea" || el.isContentEditable) return true;
  return tag === "input" && SK_TEXT_TYPES.includes(String(el.type || "").toLowerCase());
}

function skCardOn() {
  if (!SK.skin && !(SK.mats || []).length) return false;
  const card = skById("sk-card");
  if (!card || card.offsetParent === undefined) return true;
  return card.offsetParent !== null;
}

function skKeyDown(ev) {
  if (ev && ev.key === "Escape" && SK.arm >= 0) return skArm(-1);
  if (!ev || !(ev.ctrlKey || ev.metaKey) || ev.altKey) return false;
  const k = String(ev.key || "").toLowerCase();
  const redo = k === "y" || (k === "z" && !!ev.shiftKey);
  const undo = k === "z" && !ev.shiftKey;
  if (!undo && !redo) return false;
  if (!skCardOn() || skTyping(ev.target)) return false;
  ev.preventDefault();
  skStep(redo ? 1 : -1);
  return true;
}

function skDirty() {
  return skHasAny() && skSnap() !== SK.savedKey;
}

function skAsk(text, yes, fn, mod) {
  SK.ask = fn;
  SK.askMod = !!mod;
  const box = skById("sk-ask");
  if (!box) return;
  const t = skById("sk-ask-text");
  if (t) t.textContent = text;
  const y = skById("sk-ask-yes");
  if (y) y.textContent = yes;
  box.hidden = false;
  box.scrollIntoView?.({ block: "nearest" });
}

function skAskDone(go) {
  const fn = SK.ask;
  SK.ask = null;
  const box = skById("sk-ask");
  if (box) box.hidden = true;
  if (go && fn) return fn();
  return false;
}

async function skLiveTick(on) {
  SK.live = !!on;
  if (!SK.live) {
    skLiveSay("", "");
    skGlowSay("", "");
    return false;
  }
  skLiveStale(SK.liveSent);
  skGlowStale();
  skGlowSend();
  return skLiveSend();
}

async function skPutBack() {
  SK.live = false;
  SK.liveAgain = false;
  const tick = skById("sk-live");
  if (tick) tick.checked = false;
  if (SK.liveRun) {
    try {
      await SK.liveRun;
    } catch (e) {
      SK.liveFlight = false;
    }
  }
  let ok = false;
  try {
    const res = await skJson("/api/skin/live", { op: "clear" });
    SK.liveSent = {};
    skLiveSay(String(res.text || ""), "ok");
    ok = true;
  } catch (e) {
    skLiveSay(String(e.message || e), "bad");
  }
  return (await skGlowBack()) && ok;
}

async function skClick(ev) {
  if (!SK.skin || !SK.beforeUrl) return false;
  skPlain();
  if (SK.parts.length >= SK_MAX_PARTS) {
    skStatus("Eight parts is the most. Remove one to pick another.", "bad");
    return false;
  }
  const at = skAt(ev);
  if (!at) return false;
  const [x, y] = at;
  const skin = SK.skin;
  let px = null;
  try {
    px = await skJson("/api/skin/pixel?skin=" + encodeURIComponent(skin) + "&x=" + x + "&y=" + y);
  } catch (e) {
    if (SK.skin !== skin) return false;
    skStatus(String(e.message || e), "bad");
    return false;
  }
  if (SK.skin !== skin || SK.parts.length >= SK_MAX_PARTS) return false;
  SK.parts.push({
    rgb: px.rgb,
    to: null,
    hue: Number(px.hue) || 0,
    pick: px.pick === "grey" ? "grey" : "hue",
    span: SK_REACH.start,
    lo: 0,
    hi: 1,
    empty: false
  });
  SK.show = -1;
  skRenderParts();
  skRelease();
  return true;
}

function skCopyAll() {
  if (!SK.skin || !SK.parts.length) {
    skStatus("Pick a part first.", "bad");
    return false;
  }
  const glow = SK.skins.some(s => s.name === SK.skin && s.glow);
  for (const s of SK.skins) {
    if (s.name !== SK.skin && !!s.glow === glow) SK.store[s.name] = SK.parts.map(p => Object.assign({}, p, { empty: false, area: null }));
  }
  skStatus(glow ? "Every glow picture of this enemy has these parts now." : "Every skin of this enemy has these parts now.", "ok");
  skRelease();
  return true;
}

async function skPick(name) {
  SK.skin = name;
  SK.parts = SK.store[name] || [];
  SK.note = "";
  skClearPics();
  skRenderSkins();
  skRenderParts();
  skStatus("Loading " + name + "...", "");
  skLoading(true);
  let url = "";
  try {
    url = await skLoadPic(name);
  } catch (e) {
    if (SK.skin !== name) return false;
    skLoading(false);
    SK.note = String(e.message || e);
    skStatus(SK.note, "bad");
    return false;
  }
  if (SK.skin !== name) return false;
  skLoading(false);
  SK.beforeUrl = url;
  SK.afterUrl = url;
  const s = SK.skins.find(k => k.name === name);
  for (const id of ["sk-before", "sk-after"]) {
    const img = skById(id);
    if (img && img.style && s) img.style.aspectRatio = s.w + " / " + s.h;
  }
  skSetPic("sk-before", url);
  skDrawAfter();
  skRenderParts();
  skStatus(name + (s ? ": " + s.w + " x " + s.h : ""), "ok");
  if (SK.parts.length) skPaint(true);
  return true;
}

function skSwitch(name) {
  skStash();
  return skPick(name);
}

function skShowName() {
  const box = skById("sk-name");
  if (box) box.value = SK.name;
}

async function skPickKind(kind) {
  SK.kind = kind;
  SK.skins = [];
  SK.skin = "";
  SK.parts = [];
  SK.store = {};
  SK.glow = {};
  SK.mats = null;
  SK.name = "";
  SK.liveSent = {};
  SK.note = "";
  skHistReset();
  skShowName();
  skClearPics();
  skRenderSkins();
  skRenderParts();
  skRenderGlow();
  skGlowSay("", "");
  skLoading(!!kind);
  if (!kind) return false;
  let res = null;
  try {
    res = await skJson("/api/skins?kind=" + encodeURIComponent(kind));
  } catch (e) {
    if (SK.kind !== kind) return false;
    skLoading(false);
    SK.note = String(e.message || e);
    skStatus(SK.note, "bad");
    return false;
  }
  if (SK.kind !== kind) return false;
  const all = Array.isArray(res.skins) ? res.skins : [];
  SK.skins = all.filter(s => !s.glow).concat(all.filter(s => s.glow));
  SK.mats = Array.isArray(res.materials) ? res.materials.filter(m => m && m.name) : [];
  SK.note = SK.skins.length ? "" : "This enemy has no skin the page can show.";
  skRenderSkins();
  skRenderGlow();
  if (!SK.skins.length) {
    skLoading(false);
    skStatus(SK.note, "bad");
    return true;
  }
  return skPick(SK.skins[0].name);
}

function skPickEnemyBox(kind) {
  const sel = skById("sk-enemy");
  if (sel) sel.value = kind;
}

function skTellSpawnList(kind) {
  if (typeof window !== "undefined") window.RecolorStudio?.pickKind?.(kind);
}

function skChangeKind(kind) {
  skPickEnemyBox(kind);
  skTellSpawnList(kind);
  return skPickKind(kind);
}

function skFollow(kind) {
  if (!SK.kinds.length) SK.asked = kind;
  if (kind === SK.kind || !SK.kinds.some(k => k.kind === kind)) return Promise.resolve(false);
  const f = skById("sk-filter");
  if (f) f.value = "";
  skRenderKinds();
  return skRequestKind(kind);
}

function skRequestKind(kind) {
  if (kind === SK.kind) return Promise.resolve(false);
  if (skDirty()) {
    skAsk("These parts are not saved. Changing the enemy drops them.", "Change enemy", () => skChangeKind(kind));
    skPickEnemyBox(SK.kind);
    return Promise.resolve(false);
  }
  return skChangeKind(kind);
}

function skMatches() {
  const q = String((skById("sk-filter") || { value: "" }).value || "").trim().toLowerCase();
  return SK.kinds.filter(k => !q || String(k.kind).toLowerCase().includes(q) || String(k.name || "").toLowerCase().includes(q));
}

function skRenderKinds() {
  const sel = skById("sk-enemy");
  if (!sel) return [];
  const rows = skMatches();
  skClear(sel);
  for (const k of rows) {
    const o = document.createElement("option");
    o.value = k.kind;
    o.textContent = k.name && k.name !== k.kind ? k.name + " (" + k.kind + ")" : k.kind;
    sel.appendChild(o);
  }
  if (!rows.length) {
    skStatus("No enemy matches that filter.", "bad");
    return rows;
  }
  sel.value = rows.some(k => k.kind === SK.kind) ? SK.kind : rows[0].kind;
  return rows;
}

async function skLoadKinds() {
  SK.loaded = true;
  skLoading(true);
  try {
    const res = await skJson("/api/skins/enemies");
    SK.kinds = Array.isArray(res.enemies) ? res.enemies.filter(k => k && k.kind) : [];
  } catch (e) {
    skLoading(false);
    SK.note = "The enemy list could not be loaded: " + String(e.message || e);
    skStatus(SK.note, "bad");
    return false;
  }
  const rows = skRenderKinds();
  if (!rows.length) {
    skLoading(false);
    return false;
  }
  const first = [SK.asked, SK_DEFAULT_KIND].find(w => rows.some(k => k.kind === w)) || rows[0].kind;
  return skChangeKind(first);
}

function skSayRecipes(text, cls) {
  const el = skById("sk-saved-msg");
  if (!el) return;
  el.textContent = text;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function skRenderSaved() {
  const sel = skById("sk-saved");
  if (sel) {
    skClear(sel);
    for (const r of SK.recipes) {
      const o = document.createElement("option");
      o.value = r.name;
      o.textContent = r.name + " (" + r.enemy + ")";
      sel.appendChild(o);
    }
    if (SK.name && SK.recipes.some(r => r.name === SK.name)) sel.value = SK.name;
  }
  for (const id of ["sk-load", "sk-save", "sk-save-as", "sk-remove", "sk-name", "sk-saved"]) {
    const el = skById(id);
    if (el) el.disabled = !SK.saving;
  }
  skRenderMod();
}

function skFailText(e) {
  return e.status === 404 && String(e.message).includes("--longshot-mod") ? SK_SAVING_OFF : String(e.message || e);
}

async function skLoadRecipes() {
  try {
    const res = await skJson("/api/skin/recipes");
    SK.saving = true;
    SK.recipes = Array.isArray(res.recipes) ? res.recipes : [];
    skSayRecipes("", "");
  } catch (e) {
    SK.saving = false;
    SK.recipes = [];
    skSayRecipes(skFailText(e), "bad");
  }
  skRenderSaved();
  return SK.saving;
}

function skSelected() {
  const sel = skById("sk-saved");
  return sel ? String(sel.value || "") : "";
}

async function skSave(asNew, replace) {
  if (!SK.saving) {
    skSayRecipes(SK_SAVING_OFF, "bad");
    return false;
  }
  if (!skHasAny()) {
    skStatus("Pick a part or change a glow strength first.", "bad");
    return false;
  }
  const miss = skMissing();
  if (miss) {
    skSayRecipes(miss, "bad");
    return false;
  }
  const box = skById("sk-name");
  const typed = box ? String(box.value || "").trim() : "";
  const name = asNew ? typed : SK.name || typed;
  if (!name) {
    skSayRecipes("Type a name first.", "bad");
    return false;
  }
  const again = !!replace || (!asNew && name === SK.name);
  const recipe = skRecipeObj(true);
  recipe.name = name;
  const key = skSnap();
  try {
    const res = await skJson("/api/skin/recipes", { op: "save", recipe, replace: again });
    SK.recipes = Array.isArray(res.recipes) ? res.recipes : [];
    SK.name = name;
    SK.savedKey = key;
    skShowName();
    skRenderSaved();
    skSayRecipes("Saved " + name + ".", "ok");
    skReadMod(SK.modReadFor);
    return true;
  } catch (e) {
    const msg = String(e.message || e);
    if (e.status === 409 && !again && msg.includes("is already saved")) {
      skAsk("A recolour named " + name + " is saved already. Replace it?", "Replace", () => skSave(asNew, true));
      return false;
    }
    skSayRecipes(msg, "bad");
    return false;
  }
}

async function skLoadRecipe(r) {
  const enemy = String(r.enemy || "");
  if (enemy !== SK.kind || !SK.skins.length) {
    if (!SK.kinds.some(k => k.kind === enemy)) {
      skSayRecipes("This game has no enemy named " + enemy + ".", "bad");
      return false;
    }
    const f = skById("sk-filter");
    if (f) f.value = "";
    skRenderKinds();
    await skChangeKind(enemy);
    if (SK.kind !== enemy) return false;
  }
  const have = new Set(SK.skins.map(s => s.name));
  const doc = r.skins && typeof r.skins === "object" ? r.skins : {};
  const store = {};
  const dropped = [];
  let over = 0;
  for (const k of Object.keys(doc)) {
    if (!have.has(k)) {
      dropped.push(k);
      continue;
    }
    const list = Array.isArray(doc[k]) ? doc[k] : [];
    over += Math.max(0, list.length - SK_MAX_PARTS);
    store[k] = list.slice(0, SK_MAX_PARTS).map(skFromBody);
  }
  const mats = new Map((SK.mats || []).map(m => [m.name, m]));
  const want = r.glow && typeof r.glow === "object" ? r.glow : {};
  const glow = {};
  const noMat = [];
  const locked = [];
  for (const k of Object.keys(want)) {
    const m = mats.get(k);
    const v = skClamp(want[k], SK_GLOW.min, SK_GLOW.max);
    if (!m) noMat.push(k);
    else if (m.locked) locked.push(k);
    else if (v !== m.strength) glow[k] = v;
  }
  const target = SK.skins.map(s => s.name).find(n => store[n] && store[n].length) || SK.skin;
  SK.store = store;
  SK.skin = target;
  SK.parts = store[target] || [];
  SK.glow = glow;
  SK.name = String(r.name || "");
  skShowName();
  skRecord();
  SK.savedKey = skSnap();
  if (target) await skPick(target);
  skRenderParts();
  skRenderGlow();
  skLiveSend();
  skGlowSend();
  skSayRecipes("", "");
  const its = n => (n === 1 ? "its strength was" : "their strengths were");
  let msg = "Loaded " + SK.name + ".";
  if (dropped.length) msg += " This game has no skin " + dropped.join(", ") + ", so those parts were left out.";
  if (over) msg += " " + over + (over === 1 ? " part" : " parts") + " over " + SK_MAX_PARTS + " " + (over === 1 ? "was" : "were") + " left out; saving again drops " + (over === 1 ? "it" : "them") + ".";
  if (noMat.length) msg += " This enemy has no glow material " + noMat.join(", ") + ", so " + its(noMat.length) + " left out.";
  if (locked.length) msg += " His animation sets the glow of " + locked.join(", ") + ", so " + its(locked.length) + " left out.";
  skStatus(msg, dropped.length || over || noMat.length || locked.length ? "bad" : "ok");
  return true;
}

function skLoadClick() {
  const name = skSelected();
  const r = SK.recipes.find(x => x.name === name);
  if (!r) {
    skSayRecipes("Pick a saved recolour first.", "bad");
    return false;
  }
  if (skDirty()) {
    skAsk("These parts are not saved. Loading " + name + " replaces them.", "Load", () => skLoadRecipe(r));
    return false;
  }
  return skLoadRecipe(r);
}

async function skRemoveRecipe(name) {
  try {
    const res = await skJson("/api/skin/recipes", { op: "remove", name });
    SK.recipes = Array.isArray(res.recipes) ? res.recipes : [];
    if (SK.name === name) {
      SK.name = "";
      SK.savedKey = "";
      skShowName();
    }
    skRenderSaved();
    skSayRecipes("Removed " + name + ".", "ok");
    skReadMod(SK.modReadFor);
    return true;
  } catch (e) {
    skSayRecipes(String(e.message || e), "bad");
    return false;
  }
}

function skRemoveClick() {
  const name = skSelected();
  if (!name) {
    skSayRecipes("Pick a saved recolour first.", "bad");
    return false;
  }
  skAsk("Remove the saved recolour " + name + "? This cannot be undone.", "Remove", () => skRemoveRecipe(name));
  return true;
}

function skEnemyName(kind) {
  const n = typeof RC === "undefined" ? "" : (RC.kindNames || {})[kind];
  return String(n || kind);
}

function skModSay(text, cls) {
  const el = skById("sk-mod-msg");
  if (!el) return;
  el.textContent = text;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function skModDirty() {
  const el = skById("sk-mod-dirty");
  if (!el) return;
  const n = SK.name;
  const inMod = ((SK.mod || {}).in_mod || []).some(r => r.name === n);
  el.hidden = !(n && (SK.modFor === n || inMod) && skDirty());
  el.textContent = el.hidden ? "" : "The mod gets " + n + " as last saved.";
}

function skModButton(text, title, off, fn) {
  const b = skEl("button", { textContent: text, title, disabled: off });
  b.addEventListener("click", fn);
  return b;
}

function skModText(text, cls) {
  return skEl("span", { className: "rc-msg" + (cls ? " " + cls : ""), textContent: text });
}

function skRenderMod() {
  const m = SK.mod || {};
  const off = SK.modBusy;
  const use = skById("sk-use");
  if (use) use.disabled = !SK.saving || off;
  const pick = skById("sk-use-list");
  if (pick) {
    skClear(pick);
    pick.hidden = !SK.modFor;
    const all = SK.modFor && Array.isArray(m.enemies) ? m.enemies : [];
    if (SK.modFor) pick.appendChild(skModText(all.length ? "Use " + SK.modFor + " in the mod for:" : "No custom enemy can wear " + SK.modFor + "."));
    for (const e of all) {
      const note = e.why ? String(e.why) : e.has ? "Wears " + e.has + " now." : "";
      const b = skModButton(skEnemyName(e.enemy), e.enemy, off || !!e.why, () => skUseOn(e));
      pick.appendChild(skEl("div", { className: "rc-row sk-mod-row" }, [b, skModText(note, "")]));
    }
  }
  skModDirty();
  const list = skById("sk-in-mod");
  if (!list) return;
  skClear(list);
  const rows = Array.isArray(m.in_mod) ? m.in_mod : [];
  if (m.problem) list.appendChild(skModText(String(m.problem), "bad"));
  else if (SK.mod && !rows.length) list.appendChild(skModText("No custom enemy wears a recolour in the mod.", ""));
  for (const r of rows) {
    const kids = [skEl("span", { className: "sk-lab", textContent: skEnemyName(r.enemy), title: r.enemy }), skModText(r.name, "")];
    if (r.saved === "newer") {
      kids.push(skModText("The saved one is newer.", "bad"));
      kids.push(skModButton("Update", "Write the saved " + r.name + " to the mod again", off, () => skModSend({ op: "use", recipe: r.name, enemy: r.enemy, replace: true, version: m.version })));
    }
    if (r.saved === "gone") kids.push(skModText("The saved one was removed. The mod keeps its copy.", ""));
    kids.push(skModButton("Take out", "Take " + r.name + " out of the mod", off, () => skTakeOut(r)));
    list.appendChild(skEl("div", { className: "rc-row sk-mod-row" }, kids));
  }
}

function skModAskClose() {
  if (SK.ask && SK.askMod) skAskDone(false);
}

async function skReadMod(recipe) {
  skModAskClose();
  if (SK.modSend) {
    SK.modAgain = true;
    return false;
  }
  const gen = ++SK.modGen;
  SK.modBusy = true;
  SK.modFor = "";
  SK.modReadFor = recipe;
  skRenderMod();
  skModSay(recipe ? "Reading which custom enemies can wear " + recipe + ". The first read takes about 3 seconds." : "Reading the mod's recolours.", "");
  let res = null;
  let err = "";
  try {
    res = await skJson("/api/skin/mod" + (recipe ? "?recipe=" + encodeURIComponent(recipe) : ""));
  } catch (e) {
    err = skFailText(e);
  }
  if (gen !== SK.modGen) return false;
  SK.modBusy = false;
  SK.modReadFor = "";
  if (res) {
    SK.mod = res;
    SK.modFor = recipe;
  }
  skRenderMod();
  skModSay(err, err ? "bad" : "");
  return !!res;
}

function skUseClick() {
  const name = skSelected();
  if (SK.modBusy) return false;
  if (!name) {
    skModSay("Pick a saved recolour first.", "bad");
    return false;
  }
  return skReadMod(name);
}

function skSavedPicked() {
  skModAskClose();
  if (SK.modSend || !SK.modFor && !SK.modReadFor) return false;
  SK.modGen += 1;
  SK.modBusy = false;
  SK.modFor = "";
  SK.modReadFor = "";
  skRenderMod();
  skModSay("", "");
  return true;
}

function skUseOn(e) {
  const body = { op: "use", recipe: SK.modFor, enemy: e.enemy, version: SK.mod.version };
  if (!e.has) return skModSend(body);
  skAsk(skEnemyName(e.enemy) + " wears " + e.has + " in the mod. Replace it with " + SK.modFor + "?", "Replace", () => skModSend(Object.assign(body, { replace: true })), true);
  return false;
}

function skTakeOut(r) {
  const body = { op: "take_out", enemy: r.enemy, version: SK.mod.version };
  skAsk("Take " + r.name + " out of the mod for " + skEnemyName(r.enemy) + "? The saved recolour stays.", "Take out", () => skModSend(body), true);
  return false;
}

async function skModSend(body) {
  if (SK.modBusy || !SK.mod) return false;
  const was = SK.modFor;
  SK.modSend = true;
  SK.modBusy = true;
  skRenderMod();
  skModSay("Writing to the mod.", "");
  let res = null;
  let err = null;
  try {
    res = await skJson("/api/skin/mod", body);
  } catch (e) {
    err = e;
  }
  SK.modSend = false;
  SK.modBusy = false;
  if (res) {
    SK.mod = res;
    SK.modFor = "";
  }
  skRenderMod();
  const msg = err ? String(err.message || err) : "";
  const stale = !!err && err.status === 409 && msg.includes("changed since you read it");
  if (SK.modAgain || stale) {
    SK.modAgain = false;
    await skReadMod(res ? "" : was);
  }
  if (res) skModSay("Written to " + res.folder + ". The colour shows after the next build of the mod.", "ok");
  else if (stale) skModSay("The mod's file changed since the page read it, so the page read it again. Choose again.", "bad");
  else skModSay(msg, "bad");
  if (err && err.status === 409 && !stale && !body.replace && / in the mod\. Replace it with .*\?$/.test(msg)) {
    const again = Object.assign({}, body, { replace: true, version: SK.mod.version });
    skAsk(msg, "Replace", () => skModSend(again), true);
  }
  return !!res;
}

async function skCopy(text, what) {
  if (!skHasAny()) {
    skStatus("Pick a part or change a glow strength first.", "bad");
    return false;
  }
  const miss = skMissing();
  if (miss) {
    skStatus(miss, "bad");
    return false;
  }
  const box = skById("sk-copybox");
  if (box) box.hidden = true;
  let done = false;
  try {
    await navigator.clipboard.writeText(text);
    done = true;
  } catch {
    done = skExecCopy(text);
  }
  if (done) {
    skStatus("Copied the " + what + ".", "ok");
    return true;
  }
  if (box) {
    box.value = text;
    box.hidden = false;
    box.focus();
    box.select();
  }
  skStatus("This page may not use the clipboard. The text is selected in the box below: press Ctrl+C to copy it.", "bad");
  return false;
}

function skExecCopy(text) {
  if (typeof document === "undefined" || !document.body || !document.execCommand) return false;
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try {
    ok = !!document.execCommand("copy");
  } catch {
    ok = false;
  }
  document.body.removeChild(ta);
  return ok;
}

function skFirstShown(fn) {
  const card = skById("sk-card");
  if (!card || typeof IntersectionObserver === "undefined") {
    fn();
    return;
  }
  const ob = new IntersectionObserver(es => {
    if (!es.some(e => e.isIntersecting)) return;
    ob.disconnect();
    fn();
  });
  ob.observe(card);
}

function skInit() {
  const pic = skById("sk-before-box");
  pic?.addEventListener("pointerdown", skDown);
  pic?.addEventListener("pointermove", skMove);
  pic?.addEventListener("pointerup", skUp);
  pic?.addEventListener("pointercancel", skUp);
  pic?.addEventListener("lostpointercapture", skUp);
  pic?.addEventListener("mousemove", skHover);
  pic?.addEventListener("mouseleave", skPlain);
  skById("sk-before")?.addEventListener("dragstart", e => e.preventDefault());
  skById("sk-original")?.addEventListener("change", e => {
    SK.original = !!e.target.checked;
    skDrawAfter();
  });
  skById("sk-clear")?.addEventListener("click", () => {
    SK.parts = [];
    skRenderParts();
    SK.afterUrl = SK.beforeUrl;
    skDrawAfter();
    skRelease();
  });
  skById("sk-undo")?.addEventListener("click", skUndo);
  skById("sk-redo")?.addEventListener("click", skRedo);
  skById("sk-all")?.addEventListener("click", skCopyAll);
  skById("sk-live")?.addEventListener("change", e => skLiveTick(e.target.checked));
  skById("sk-putback")?.addEventListener("click", skPutBack);
  skById("sk-copy")?.addEventListener("click", () => skCopy(skRecipe(), "recipe"));
  skById("sk-copy-rust")?.addEventListener("click", () => skCopy(skRust(), "Rust lines"));
  skById("sk-filter")?.addEventListener("input", () => {
    const rows = skRenderKinds();
    if (rows.length && !rows.some(k => k.kind === SK.kind)) skRequestKind(rows[0].kind);
  });
  skById("sk-enemy")?.addEventListener("change", e => skRequestKind(e.target.value));
  skById("sk-skin")?.addEventListener("change", e => skSwitch(e.target.value));
  skById("sk-load")?.addEventListener("click", skLoadClick);
  skById("sk-save")?.addEventListener("click", () => skSave(false, false));
  skById("sk-save-as")?.addEventListener("click", () => skSave(true, false));
  skById("sk-remove")?.addEventListener("click", skRemoveClick);
  skById("sk-use")?.addEventListener("click", skUseClick);
  skById("sk-saved")?.addEventListener("change", skSavedPicked);
  skById("sk-ask-yes")?.addEventListener("click", () => skAskDone(true));
  skById("sk-ask-no")?.addEventListener("click", () => {
    skAskDone(false);
    const f = skById("sk-filter");
    if (f) f.value = "";
    skRenderKinds();
    skTellSpawnList(SK.kind);
  });
  if (typeof document !== "undefined") {
    document.addEventListener("keydown", skKeyDown);
    for (const t of ["pointerup", "pointercancel"]) document.addEventListener(t, skDragEnd);
  }
  skRenderSaved();
  skFirstShown(() => {
    skLoadKinds();
    skLoadRecipes();
    skReadMod("");
  });
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  window.SkinCard = { init: skInit, follow: skFollow };
  skInit();
}
