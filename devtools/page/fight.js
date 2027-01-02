"use strict";
const FT = { enemy: "Enemy_C_MoblinClub", enemies: [], bases: [], enemyQuery: "", pickerOpen: false, enemyFilter: "all", showNonCombat: false, nearbyEnemies: [], creating: null, view: null, recipe: null, saved: null, open: [], past: [], next: [], want: null, busy: false, msg: null, tell: "", adding: null, addingBehavior: false, help: false, clip: null, mouse: null, sel: new Set(), anim: null, animTimer: null, animGone: false, aiGone: false, liveSig: "", dragging: false, untested: false, error: "", level: "", card: "", zoom: 1, fit: true, refit: true, pos: {}, loaded: false, loading: null, loadingEnemy: "", loadN: 0, ui: null, try: null, tryGone: false, tryAsk: false, tryTimer: null, tryN: 0 };
const FT_TRY_LINE = { done: "ft-ok", starting: "", changing: "", open: "", restart: "ft-note", failed: "ft-bad", other: "ft-note" };
const FT_TRY_OFF = ["starting", "changing", "off", "other"];
const FT_SVG = "http://www.w3.org/2000/svg";
const FT_BOX = { w: 210, gap: 80, row: 26, left: 30, top: 30, line: 18, chars: 26, head: 22, exit: 24, open: 32, pad: 10, band: 70 };
const FT_AGAIN = "↻ Loops while Link is spotted";
const FT_OV_LOW = new Set(["hit", "stunned", "dying"]);
const FT_V1_GRAPHS = new Set(["fight:LandBattle", "action:BasicAttack"]);
const FT_V1_FILES = new Set(["PerceptionReceiverParam", "GeneralCounterRef", "InterruptSeqParam", "LifeParameters"]);

function ftEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined && text !== null) e.textContent = String(text);
  return e;
}

function ftNum(v) {
  if (typeof v === "boolean") return v ? "yes" : "no";
  if (typeof v === "number") return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
  if (v === null || v === undefined) return "";
  if (Array.isArray(v)) return v.join(", ");
  return String(v);
}

function ftCopy(v) {
  return v === null || v === undefined ? v : JSON.parse(JSON.stringify(v));
}

function ftKey(v) {
  return JSON.stringify(v, (k, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.keys(x).sort().map(n => [n, x[n]])) : x));
}

function ftLines(text, n) {
  return text ? Math.max(1, Math.ceil(String(text).length / n)) : 0;
}

function ftInfBlocksNext(c) {
  const dur = ftDurInfo(c);
  if (!dur || dur.text !== "∞") return false;
  return (c.exits || []).some(e => e.to && e.to !== "end");
}

function ftTags(c) {
  const t = [];
  if (c.no_name) t.push("no name yet");
  if (c.card) t.push("added");
  if (c.fixed) t.push("locked");
  if (c.linked === false) t.push("does not run");
  if (ftInfBlocksNext(c)) t.push("⚠ ∞ blocks next");
  return t;
}

function ftHeadH(c) {
  const tags = ftTags(c).join("  ");
  return 8 + FT_BOX.head * (ftLines(c.title, 22) + (tags ? 1 : 0));
}

function ftSaysH(c) {
  return FT_BOX.line * ftLines(c.says, FT_BOX.chars) + (c.says ? 10 : 0);
}

function ftHeight(c) {
  return ftHeadH(c) + ftSaysH(c) + (c.exits || []).length * FT_BOX.exit + (c.open ? FT_BOX.open : 0) + FT_BOX.pad;
}

function ftExitY(c, i) {
  return ftHeadH(c) + ftSaysH(c) + i * FT_BOX.exit + FT_BOX.exit / 2;
}

function ftLevels() {
  return (FT.view && FT.view.levels) || [];
}

function ftOverview() {
  const o = FT.view && FT.view.overview;
  return o && (FT.level === "overview" || !FT.level) ? o : null;
}

function ftLevel() {
  if (ftOverview()) return null;
  const ls = ftLevels();
  return ls.find(l => l.id === FT.level) || ls[0] || null;
}

function ftLay() {
  const o = ftOverview(), lv = ftLevel();
  return o ? ftOvLayout(o) : lv ? ftLayout(lv) : null;
}

function ftIsOpen(open, level, card, exit) {
  return open.some(o => o.level === level && o.card === card && o.exit === exit);
}

function ftEvenWeights(n) {
  const k = Math.max(2, Math.min(8, Math.round(n)));
  const base = Math.floor(100 / k), rem = 100 - base * k;
  return Array.from({ length: k }, (_, i) => base + (i < rem ? 1 : 0));
}

function ftRebalanceWeights(ws, idx, nextVal) {
  const out = ws.slice();
  const v = Math.max(0, Math.min(100, Math.round(nextVal)));
  out[idx] = v;
  const rem = 100 - v;
  const others = out.map((_, i) => i).filter(i => i !== idx);
  const sum = others.reduce((a, i) => a + ws[i], 0);
  const raw = others.map(i => ({ i, val: sum > 0 ? (ws[i] * rem) / sum : rem / others.length }));
  let left = rem;
  for (const r of raw) { r.fl = Math.floor(r.val); r.fr = r.val - r.fl; left -= r.fl; }
  raw.sort((a, b) => b.fr - a.fr || a.i - b.i);
  for (let k = 0; k < left && k < raw.length; k++) raw[k].fl += 1;
  for (const r of raw) out[r.i] = r.fl;
  return out;
}

function ftCardWeights(c) {
  if (Array.isArray(c.weights) && c.weights.length >= 2) return c.weights.slice();
  const f = (c.fields || []).find(x => x.key === "chance");
  const raw = f && typeof f.value === "number" ? f.value : 50;
  const a = Math.max(0, Math.min(100, Math.round(raw)));
  return [a, 100 - a];
}

function ftExits(lv, c) {
  const pct = c.card === "at_random" ? ftCardWeights(c).map(w => w + "%") : null;
  const xs = (c.exits || []).map((e, i) => {
    let label = e.label;
    if (pct) {
      if (e.name === "if_true" || e.label === "yes") label = pct[0];
      else if (e.name === "if_false" || e.label === "no") label = pct[1];
      else if (pct[i] !== undefined) label = pct[i];
    }
    if (ftIsOpen(FT.open, lv.id, c.id, e.name)) return { ...e, label, to: null, cut: true };
    if (e.open && !e.to && e.edge && e.edge.exit === "+") return { ...e, label: "empty", empty: true };
    return label === e.label ? e : { ...e, label };
  });
  if (c.add_exit && FT.recipe) xs.push({ name: "+", label: "+ one more", to: null, more: true, edge: c.add_exit, locked: null });
  return xs;
}

function ftNodes(lv) {
  const s = lv.start || {};
  const start = { id: "start", kind: "start", title: s.label || "Start", says: lv.id === "fight" ? "While aggro" : "", fields: [], linked: true, start: s, exits: [{ name: "", label: "", to: s.to, open: !!s.open, locked: s.locked, edge: s.edge }] };
  const out = [{ ...start, exits: ftExits(lv, start) }];
  for (const c of lv.cards || []) out.push({ ...c, exits: ftExits(lv, c) });
  out.push({ id: "end", kind: "end", title: "End", says: "", fields: [], exits: [], linked: true });
  return out;
}

function ftPlaces(level) {
  return (FT.recipe && FT.recipe.layout && FT.recipe.layout[level]) || {};
}

function ftSpot(n) {
  return n.node ? ftKey(n.node) : n.id;
}

function ftHits(a, b) {
  const m = 12;
  return a.x < b.x + b.w + m && b.x < a.x + a.w + m && a.y < b.y + b.h + m && b.y < a.y + a.h + m;
}

function ftLayout(lv) {
  const nodes = ftNodes(lv), B = FT_BOX;
  const main = nodes.filter(n => n.linked !== false), loose = nodes.filter(n => n.linked === false);
  const inMain = new Set(main.map(n => n.id)), layer = new Map([["start", 0]]);
  for (let i = 0; i < main.length; i++) {
    for (const n of main) {
      if (!layer.has(n.id) || n.id === "end") continue;
      for (const e of n.exits || []) {
        if (!inMain.has(e.to) || e.to === "end" || e.to === "start") continue;
        layer.set(e.to, Math.max(layer.get(e.to) || 0, Math.min(layer.get(n.id) + 1, main.length)));
      }
    }
  }
  let last = 0;
  for (const n of main) {
    if (n.id === "end") continue;
    if (!layer.has(n.id)) layer.set(n.id, 1);
    last = Math.max(last, layer.get(n.id));
  }
  layer.set("end", last + 1);
  const cols = [];
  main.forEach((n, i) => { const k = layer.get(n.id); (cols[k] = cols[k] || []).push({ n, i }); });
  const box = new Map(), want = new Map();
  let bottom = B.top;
  cols.forEach((col, k) => {
    const x = B.left + k * (B.w + B.gap);
    const at = it => { const w = want.get(it.n.id); return w && w.length ? w.reduce((a, b) => a + b, 0) / w.length : null; };
    const items = col.map(it => ({ ...it, y: at(it) }));
    items.sort((a, b) => (a.y === null ? Infinity : a.y) - (b.y === null ? Infinity : b.y) || a.i - b.i);
    let y = B.top;
    for (const it of items) {
      const h = ftHeight(it.n), y0 = Math.max(y, it.y === null ? y : it.y - 15);
      box.set(it.n.id, { x, y: y0, w: B.w, h, node: it.n });
      (it.n.exits || []).forEach((e, j) => { if (e.to) (want.get(e.to) || want.set(e.to, []).get(e.to)).push(y0 + ftExitY(it.n, j)); });
      y = y0 + h + B.row;
      bottom = Math.max(bottom, y0 + h);
    }
  });
  const band = loose.length ? bottom + B.band : null;
  const lset = new Set(loose.map(n => n.id)), lk = new Map(loose.map(n => [n.id, 0])), ly = [];
  for (let i = 0; i < loose.length; i++) {
    for (const n of loose) for (const e of n.exits || []) if (lset.has(e.to) && e.to !== n.id) lk.set(e.to, Math.max(lk.get(e.to), Math.min(lk.get(n.id) + 1, loose.length)));
  }
  for (const n of loose) {
    const k = lk.get(n.id), y = ly[k] === undefined ? band : ly[k], h = ftHeight(n);
    box.set(n.id, { x: B.left + k * (B.w + B.gap), y, w: B.w, h, node: n });
    ly[k] = y + h + B.row;
  }
  const hand = ftPlaces(lv.id), kept = FT.pos[lv.id] || {}, fixed = [], fresh = [];
  for (const [id, r] of box) {
    const p = hand[id] || kept[ftSpot(r.node)];
    if (Array.isArray(p)) { r.x = Math.max(0, Number(p[0]) || 0); r.y = Math.max(0, Number(p[1]) || 0); fixed.push(r); }
    else fresh.push(r);
  }
  if (fixed.length) {
    for (const r of fresh) {
      for (let g = 0; g < 400 && fixed.some(o => ftHits(r, o)); g++) r.y += 20;
      fixed.push(r);
    }
  }
  const edges = [];
  for (const n of nodes) {
    const a = box.get(n.id);
    (n.exits || []).forEach((e, j) => {
      const b = e.to && e.to !== "start" ? box.get(e.to) : null;
      if (a && b) edges.push({ level: lv.id, from: n.id, exit: e.name, to: e.to, cuts: !!e.edge, a: [a.x + a.w, a.y + ftExitY(n, j)], b: [b.x, b.y + 15] });
    });
  }
  let w = 0, h = 0;
  for (const r of box.values()) { w = Math.max(w, r.x + r.w); h = Math.max(h, r.y + r.h); }
  return { box, edges, loose: loose.map(n => n.id), band, w: w + B.left, h: h + B.top };
}

function ftStH(s) {
  const loop = s.open && s.id === "fight";
  return ftHeadH(s) + ftSaysH(s) + (loop ? FT_BOX.line * ftLines(FT_AGAIN, FT_BOX.chars) + 6 : 0) + (s.open ? FT_BOX.open : 0) + FT_BOX.pad;
}

function ftOvLayout(o) {
  const B = FT_BOX, sts = o.states || [], ars = o.arrows || [];
  const top = sts.filter(s => !FT_OV_LOW.has(s.id));
  const low = sts.filter(s => FT_OV_LOW.has(s.id));
  const h0 = Math.max(0, ...top.map(ftStH));
  const rows = [B.top, B.top + h0 + 110], box = new Map();
  const wide = (a, b) => ars.some(ar => ar.title && ((ar.from === a.id && ar.to === b.id) || (ar.from === b.id && ar.to === a.id)));
  let x = B.left;
  top.forEach((s, i) => {
    box.set(s.id, { x, y: rows[0], w: B.w, h: ftStH(s), node: s });
    const next = top[i + 1];
    x += B.w + (next && wide(s, next) ? 260 : B.gap);
  });
  let lx = B.left;
  for (const s of low) {
    box.set(s.id, { x: lx, y: rows[1], w: B.w, h: ftStH(s), node: s });
    lx += B.w + B.gap;
  }
  const lines = [];
  ars.forEach((a, i) => {
    const p = box.get(a.from), q = box.get(a.to);
    if (!p || !q) return;
    const back = ars.slice(0, i).some(x => x.from === a.to && x.to === a.from);
    const y = p.y + (back ? Math.min(100, Math.min(p.h, q.h) - 16) : 28);
    let s, e;
    if (p.y === q.y) { const r = q.x > p.x; s = [r ? p.x + p.w : p.x, y]; e = [r ? q.x : q.x + q.w, y]; }
    else { s = [p.x + p.w / 2, p.y + p.h]; e = [q.x + q.w / 2, q.y]; }
    lines.push({ arrow: a, a: s, b: e, mid: [(s[0] + e[0]) / 2, (s[1] + e[1]) / 2] });
  });
  let w = 0, h = 0;
  for (const r of box.values()) { w = Math.max(w, r.x + r.w); h = Math.max(h, r.y + r.h); }
  return { box, lines, strip: low.length ? rows[1] - 30 : null, w: w + B.left, h: h + B.top };
}

function ftCurve(a, b) {
  const d = Math.max(40, Math.abs(b[0] - a[0]) / 2);
  return "M" + a[0] + "," + a[1] + " C" + (a[0] + d) + "," + a[1] + " " + (b[0] - d) + "," + b[1] + " " + b[0] + "," + b[1];
}

function ftHashParams() {
  const p = new URLSearchParams();
  if (FT.enemy && FT.enemy !== "Enemy_C_MoblinClub") p.set("enemy", FT.enemy);
  const lv = ftLevel();
  if (ftOverview()) p.set("level", "overview");
  else if (FT.level || lv) p.set("level", FT.level || lv.id);
  if (FT.card) p.set("card", FT.card);
  if (FT.untested) p.set("untested", "1");
  return p.toString();
}

function ftSync(push) {
  if (typeof window === "undefined" || !window.DevTools || !window.DevTools.syncHash) return;
  if (window.DevTools.currentTab() === "actor_mod" && window.DevTools.currentSub() === "behavior") window.DevTools.syncHash(!!push);
}

function ftFresh() {
  FT.fit = true;
  FT.refit = true;
  FT.pos = {};
}

function ftGo(level, card, push) {
  if (level !== FT.level) ftFresh();
  FT.level = level || "";
  FT.card = card || "";
  FT.addingBehavior = false;
  ftRender();
  ftSync(push);
}

function ftDirty() {
  return !!FT.recipe && (!!FT.want || FT.open.length > 0 || ftKey(FT.recipe) !== ftKey(FT.saved));
}

function ftShown() {
  const d = typeof window !== "undefined" && window.DevTools;
  return !!FT.ui && !!d && d.currentTab() === "actor_mod" && d.currentSub() === "behavior";
}

function ftTyping(n) {
  return !!n && (/^(INPUT|SELECT|TEXTAREA)$/.test(String(n.tagName || "")) || !!n.isContentEditable);
}

function ftKeys(e) {
  if (!ftShown()) return;
  if (FT.creating) {
    if (e.key === "Escape") ftCloseCreateModal();
    return;
  }
  if (FT.pickerOpen) {
    if (e.key === "Escape") {
      FT.pickerOpen = false;
      ftDrawBar();
    }
    return;
  }
  const typing = ftTyping(e.target) || ftTyping(document.activeElement);
  if (e.key === "Escape" && !typing) {
    if (FT.help) { FT.help = false; ftRender(); } else if (FT.addingBehavior) { FT.addingBehavior = false; ftRender(); } else if (FT.adding) { FT.adding = null; ftRender(); } else if (FT.card) ftGo(FT.level, "", true);
    return;
  }
  if (typing) return;
  if ((e.key === "Delete" || e.key === "Backspace") && (FT.sel.size || FT.card)) {
    const lv = ftLevel();
    if (!lv) return;
    const ids = FT.sel.size ? [...FT.sel] : [FT.card];
    const target = ids.map(id => ftNodes(lv).find(n => n.id === id)).find(c => c && ftCanRemove(lv, c));
    if (target) { e.preventDefault(); FT.sel.delete(target.id); ftRemove(lv.id, target.id); }
    return;
  }
  if (!(e.ctrlKey || e.metaKey)) return;
  const k = String(e.key).toLowerCase();
  if (k === "z" && !e.shiftKey) { e.preventDefault(); ftUndo(); }
  else if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); ftRedo(); }
  else if (k === "c" && FT.card) {
    const lv = ftLevel(), c = lv && ftNodes(lv).find(n => n.id === FT.card);
    if (c && c.card) {
      e.preventDefault();
      const vals = {};
      for (const f of c.fields || []) if (f.set && !f.read_only && !f.fixed && f.value !== null && f.value !== undefined) vals[f.key] = ftStore(f.value, f.scale);
      if (c.card === "at_random" && Array.isArray(c.weights) && c.weights.length >= 2) { delete vals.chance; vals.weights = c.weights.join(","); }
      if ((c.card === "stand_still" || c.card === "look_around") && typeof c.duration === "number" && c.duration > 0) vals.duration = c.duration;
      FT.clip = { card: c.card, title: c.title, values: vals };
      FT.tell = "Copied “" + c.title + "” — press Ctrl+V to paste under cursor.";
      ftDrawNotes();
    }
  } else if (k === "v" && FT.clip && FT.recipe) {
    const lv = ftLevel();
    if (lv) {
      e.preventDefault();
      const clip = FT.clip;
      const at = FT.mouse ? [Math.max(0, Math.round(FT.mouse[0] - FT_BOX.w / 2)), Math.max(0, Math.round(FT.mouse[1] - 20))] : null;
      ftEdit(s => {
        const id = ftNewId(s.recipe, clip.card);
        const ch = { op: "add", in: lv.graph, id, card: clip.card };
        if (Object.keys(clip.values || {}).length) ch.values = ftCopy(clip.values);
        s.recipe.changes.push(ch);
        if (at) { const L = s.recipe.layout = s.recipe.layout || {}; (L[lv.id] = L[lv.id] || {})[id] = at; }
        return s;
      });
    }
  }
}

function ftBuild() {
  if (FT.ui) return FT.ui;
  const root = document.getElementById("ft-root");
  if (!root) return null;
  const ui = { root, bar: ftEl("div", "ft-bar"), notes: ftEl("div", "ft-notes"), stage: ftEl("div", "ft-stage"), sizer: ftEl("div", "ft-sizer"), canvas: ftEl("div", "ft-canvas"), side: ftEl("aside", "ft-side"), svg: null, wires: [] };
  const mid = ftEl("div", "ft-mid");
  ui.sizer.append(ui.canvas);
  ui.stage.append(ui.sizer);
  ui.modal = ftEl("div", "ft-modal-host");
  mid.append(ui.stage, ui.side, ui.notes, ui.modal);
  root.replaceChildren(ui.bar, mid);
  root.tabIndex = -1;
  addEventListener("keydown", ftKeys);
  ui.stage.addEventListener("pointermove", e => {
    const rect = ui.canvas.getBoundingClientRect();
    FT.mouse = [(e.clientX - rect.left) / FT.zoom, (e.clientY - rect.top) / FT.zoom];
  });
  ui.stage.addEventListener("wheel", e => {
    e.preventDefault();
    const rect = ui.stage.getBoundingClientRect();
    const mx = e.clientX - rect.left, my = e.clientY - rect.top;
    const cx = (ui.stage.scrollLeft + mx) / FT.zoom, cy = (ui.stage.scrollTop + my) / FT.zoom;
    const nz = Math.min(2, Math.max(0.3, FT.zoom * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
    FT.zoom = nz;
    FT.fit = false;
    ftDrawCanvas();
    ftDrawBar();
    ui.stage.scrollLeft = Math.max(0, cx * nz - mx);
    ui.stage.scrollTop = Math.max(0, cy * nz - my);
  }, { passive: false });
  ui.stage.addEventListener("contextmenu", e => { if (e.target === ui.stage || e.target === ui.sizer || e.target === ui.canvas || (e.target && e.target.namespaceURI === FT_SVG)) e.preventDefault(); });
  ui.stage.addEventListener("pointerdown", e => ftPan(e));
  addEventListener("beforeunload", e => { if (ftDirty()) { e.preventDefault(); e.returnValue = ""; } });
  if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => {
    const lay = FT.fit && ftLay();
    if (lay && ui.stage.clientWidth && ftFitZoom(lay) !== FT.zoom) { FT.refit = true; ftDrawCanvas(); ftDrawBar(); }
  }).observe(ui.stage);
  FT.ui = ui;
  return ui;
}

function ftDrag(e, move, done) {
  const x0 = e.clientX, y0 = e.clientY;
  let moved = false;
  FT.dragging = true;
  const mv = m => {
    if (Math.abs(m.clientX - x0) + Math.abs(m.clientY - y0) > 4) moved = true;
    move(m, m.clientX - x0, m.clientY - y0);
  };
  const up = m => {
    FT.dragging = false;
    removeEventListener("pointermove", mv);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", up);
    done(m, moved && m.type !== "pointercancel");
  };
  addEventListener("pointermove", mv);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", up);
}

function ftPan(e) {
  const ui = FT.ui, t = e.target;
  if (!ui || (t !== ui.stage && t !== ui.sizer && t !== ui.canvas && !(t && t.namespaceURI === FT_SVG))) return;
  const doPan = e.button === 1 || e.button === 2 || e.shiftKey || !!ftOverview();
  if (doPan) {
    const l0 = ui.stage.scrollLeft, t0 = ui.stage.scrollTop;
    ftDrag(e, (m, dx, dy) => { ui.stage.scrollLeft = l0 - dx; ui.stage.scrollTop = t0 - dy; }, (m, moved) => {
      if (moved) return;
      if (t && t.ftEdge) ftUnlink(t.ftEdge.level, t.ftEdge.from, t.ftEdge.exit);
      else { FT.sel.clear(); if (FT.card) ftGo(FT.level, "", true); else ftDrawCanvas(); }
    });
    return;
  }
  const rect = ui.canvas.getBoundingClientRect();
  const pt = m => [(m.clientX - rect.left) / FT.zoom, (m.clientY - rect.top) / FT.zoom];
  const p0 = pt(e);
  let box = null;
  ftDrag(e, m => {
    const p1 = pt(m);
    const x = Math.min(p0[0], p1[0]), y = Math.min(p0[1], p1[1]), w = Math.abs(p1[0] - p0[0]), h = Math.abs(p1[1] - p0[1]);
    if (!box) { box = ftEl("div", "ft-selbox"); ui.canvas.append(box); }
    Object.assign(box.style, { left: x + "px", top: y + "px", width: w + "px", height: h + "px" });
  }, (m, moved) => {
    if (box && box.remove) box.remove();
    if (!moved) {
      if (t && t.ftEdge) ftUnlink(t.ftEdge.level, t.ftEdge.from, t.ftEdge.exit);
      else { FT.sel.clear(); if (FT.card) ftGo(FT.level, "", true); else ftDrawCanvas(); }
      return;
    }
    const p1 = pt(m), x0 = Math.min(p0[0], p1[0]), y0 = Math.min(p0[1], p1[1]), x1 = Math.max(p0[0], p1[0]), y1 = Math.max(p0[1], p1[1]);
    FT.sel.clear();
    const lay = ftLay();
    if (lay) {
      for (const r of lay.box.values()) {
        if (r.node.id === "end" || r.node.id === "start") continue;
        if (r.x < x1 && r.x + r.w > x0 && r.y < y1 && r.y + r.h > y0) FT.sel.add(r.node.id);
      }
    }
    if (FT.sel.size === 1) FT.card = [...FT.sel][0];
    ftRender();
  });
}

function ftZoom(z) {
  FT.zoom = Math.min(2, Math.max(0.3, z));
  FT.fit = false;
  ftDrawCanvas();
  ftDrawBar();
}

function ftFitZoom(lay) {
  const s = FT.ui && FT.ui.stage;
  const w = s && s.clientWidth, h = s && s.clientHeight;
  if (!w || !h) return 1;
  return Math.min(1, Math.max(0.5, Math.min((w - 20) / lay.w, (h - 20) / lay.h)));
}

function ftBlock() {
  return ftFault() || (ftDirty() ? "" : "No changes since the last save.");
}

function ftTryBlock() {
  const t = FT.try;
  return ftFault() || (FT_TRY_OFF.includes(t.state) ? t.text || t.state : "");
}

function ftFault() {
  if (!FT.recipe) return "There is no behavior to save.";
  if (FT.loading) return "Loading behavior…";
  if (FT.busy || FT.want) return "Checking your last change…";
  const o = FT.open[0];
  if (o) return o.label ? "Link the exit “" + o.label + "” of “" + o.title + "” before you save." : "Link “" + o.title + "” before you save.";
  if (FT.view && FT.view.refusal) return "This behavior is refused, so it cannot be saved: " + (FT.view.refusal.text || FT.view.refusal.kind || "");
  return "";
}

function ftButton(text, title, off, fn) {
  const b = ftEl("button", "", text);
  if (title) b.title = title;
  b.disabled = !!off;
  b.addEventListener("click", fn);
  return b;
}

function ftIsNonCombat(x) {
  if (!x) return false;
  if (typeof x.non_combat === "boolean") return x.non_combat;
  const id = String(x.enemy || "");
  return !id.startsWith("Enemy_C_") && (id.includes("_Dictionary") || id.endsWith("_Haribote") || id.endsWith("_Dummy") || id.endsWith("_EffectLocater") || id.endsWith("_ClimaxOnly") || id.endsWith("_Leaf"));
}

function ftFilteredEnemies() {
  const q = String(FT.enemyQuery || "").trim().toLowerCase();
  const words = q ? q.split(/\s+/).filter(Boolean) : [];
  const f = FT.enemyFilter || "all";
  return FT.enemies.filter(x => {
    if (!FT.showNonCombat && ftIsNonCombat(x)) return false;
    const inPlace = !!(x.in_place || (x.enemy && x.enemy === x.base));
    if (f === "edited" && !x.has_recipe) return false;
    if (f === "vanilla" && !inPlace) return false;
    if (f === "custom" && inPlace) return false;
    if (f === "bosses" && x.kind_type !== "boss" && x.kind_type !== "miniboss") return false;
    if (!words.length) return true;
    const hay = [x.name, x.family, x.enemy, x.base, x.kind_type].filter(Boolean).join(" ").toLowerCase();
    return words.every(w => hay.includes(w));
  });
}

function ftVariantLabel(x, fam) {
  const inPlace = !!(x.in_place || (x.enemy && x.enemy === x.base));
  const rawName = String(x.name || x.enemy || "");
  if (!inPlace) {
    const shortId = String(x.enemy || "").replace(/^Enemy_C_/, "");
    return "Custom: " + (shortId || rawName);
  }
  const f = String(fam || "").trim();
  if (f && rawName.toLowerCase() === f.toLowerCase()) return "Base";
  if (f && rawName.toLowerCase().startsWith(f.toLowerCase())) {
    const rest = rawName.slice(f.length).replace(/^[\s\-:(]+/, "").replace(/\)$/, "").trim();
    if (rest) return rest;
  }
  return rawName;
}

function ftGroupedEnemies(list) {
  const map = new Map();
  for (const x of list) {
    const fam = String(x.family || x.name || x.enemy || "");
    const key = fam.toLowerCase();
    if (!map.has(key)) map.set(key, { family: fam, items: [] });
    map.get(key).items.push(x);
  }
  const groups = Array.from(map.values());
  groups.sort((a, b) => a.family.localeCompare(b.family));
  for (const g of groups) {
    g.items.sort((a, b) => {
      const ai = (a.in_place || a.enemy === a.base) ? 0 : 1;
      const bi = (b.in_place || b.enemy === b.base) ? 0 : 1;
      if (ai !== bi) return ai - bi;
      return String(a.name || a.enemy).localeCompare(String(b.name || b.enemy)) || String(a.enemy).localeCompare(String(b.enemy));
    });
  }
  return groups;
}

function ftConfirmDiscard() {
  if (!ftDirty()) return true;
  const ask = (typeof window !== "undefined" && typeof window.confirm === "function")
    ? (msg => window.confirm(msg))
    : (typeof confirm === "function" ? confirm : null);
  if (!ask) return true;
  return !!ask("Discard unsaved changes to " + (ftEnemyDisplayName() || FT.enemy) + "?");
}

function ftResetForEnemy(enemyId) {
  FT.loadN++;
  FT.enemy = enemyId;
  FT.level = "";
  FT.card = "";
  FT.msg = null;
  FT.tell = "";
  FT.error = "";
  FT.paused = undefined;
  FT.adding = null;
  FT.addingBehavior = false;
  FT.view = null;
  FT.recipe = null;
  FT.saved = null;
  FT.open = [];
  FT.past = [];
  FT.next = [];
  FT.want = null;
  FT.sel.clear();
  FT.anim = null;
  FT.liveSig = "";
  FT.loaded = false;
  ftFresh();
}

function ftBarHasFocus() {
  const bar = FT.ui && FT.ui.bar;
  if (!bar) return false;
  const ae = typeof document !== "undefined" ? document.activeElement : null;
  return !!(ae && bar.contains && bar.contains(ae));
}

function ftSelectEnemy(enemyId) {
  FT.pickerOpen = false;
  if (!enemyId || enemyId === FT.enemy) {
    ftDrawBar();
    return;
  }
  if (!ftConfirmDiscard()) {
    ftDrawBar();
    return;
  }
  ftResetForEnemy(enemyId);
  ftSync(true);
  ftLoad();
}

function ftExtractNearbyEnemies(actors) {
  if (!Array.isArray(actors) || !FT.enemies.length) return [];
  const byId = new Map(FT.enemies.map(e => [e.enemy, e]));
  const seen = new Set();
  const out = [];
  for (const a of actors) {
    if (!a) continue;
    const id = [a.name, a.file, a.type].find(v => typeof v === "string" && byId.has(v));
    if (!id || seen.has(id)) continue;
    const entry = byId.get(id);
    if (ftIsNonCombat(entry)) continue;
    seen.add(id);
    out.push(entry);
  }
  return out;
}

async function ftJumpToLiveEnemy() {
  if (FT.nearbyEnemies.length) {
    const target = FT.nearbyEnemies.find(e => e.enemy !== FT.enemy) || FT.nearbyEnemies[0];
    ftSelectEnemy(target.enemy);
    return;
  }
  const r = await ftLiveCall("/api/recolor/game", { op: "nearby" }, false);
  if (r && r.ok) {
    const j = await r.json();
    FT.nearbyEnemies = ftExtractNearbyEnemies(j && j.actors);
    if (FT.nearbyEnemies.length) {
      const target = FT.nearbyEnemies.find(e => e.enemy !== FT.enemy) || FT.nearbyEnemies[0];
      ftSelectEnemy(target.enemy);
      return;
    }
  }
  FT.msg = { ok: false, text: "No live enemy found near Link in the running game." };
  ftDrawNotes();
}

function ftFillPickerList(listEl) {
  listEl.replaceChildren();
  const groups = ftGroupedEnemies(ftFilteredEnemies());
  if (!groups.length) {
    const empty = ftEl("div", "ft-picker-row ft-picker-meta", FT.enemies.length ? "No enemies match this filter." : "Loading enemies…");
    listEl.append(empty);
    return;
  }
  for (const g of groups) {
    if (g.items.length === 1) {
      const x = g.items[0];
      const inPlace = !!(x.in_place || (x.enemy && x.enemy === x.base));
      const row = ftEl("div", "ft-picker-row ft-single" + (x.enemy === FT.enemy ? " on" : ""));
      row.title = x.enemy;
      row.dataset.enemy = x.enemy;
      row.append(
        ftEl("span", "", x.name || x.enemy),
        ftEl("span", "ft-picker-meta", (inPlace ? "Vanilla" : "Custom") + (x.has_recipe ? " *" : ""))
      );
      row.addEventListener("click", () => ftSelectEnemy(x.enemy));
      listEl.append(row);
      continue;
    }
    const row = ftEl("div", "ft-picker-row");
    const head = ftEl("div", "ft-picker-head");
    head.append(
      ftEl("span", "", g.family),
      ftEl("span", "ft-picker-meta", g.items.length + " variants")
    );
    const vars = ftEl("div", "ft-picker-vars");
    for (const x of g.items) {
      const lbl = ftVariantLabel(x, g.family) + (x.has_recipe ? " *" : "");
      const btn = ftEl("button", "ft-var-btn" + (x.enemy === FT.enemy ? " on" : "") + (x.has_recipe ? " ft-edited" : ""), lbl);
      btn.type = "button";
      btn.title = (x.name || x.enemy) + " (" + x.enemy + ")";
      btn.dataset.enemy = x.enemy;
      btn.addEventListener("click", () => ftSelectEnemy(x.enemy));
      vars.append(btn);
    }
    row.append(head, vars);
    listEl.append(row);
  }
}

function ftHumanTitle(t) {
  const s = String(t || "");
  if (!s) return "";
  return s
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .replace(/\bsmallhit\b/gi, "Small Hit")
    .replace(/\blandbattle\b/gi, "Land Battle")
    .replace(/\bdowndamage\b/gi, "Down Damage")
    .replace(/\bairdive\b/gi, "Air Dive")
    .replace(/\bchancetime\b/gi, "Chance Time")
    .replace(/\bfirebreathattack\b/gi, "Fire Breath Attack")
    .replace(/\brockfallattack\b/gi, "Rockfall Attack")
    .replace(/\bfallrockjumpout\b/gi, "Fall Rock Jump Out")
    .replace(/\brangedattack\b/gi, "Ranged Attack")
    .replace(/\bjumpout\b/gi, "Jump Out")
    .replace(/\blockonwait\b/gi, "Lock-On Wait")
    .replace(/\bspinattack\b/gi, "Spin Attack")
    .replace(/\blightchemical\b/gi, "Light Chemical")
    .replace(/\breturnfromdamage\b/gi, "Return From Damage")
    .replace(/\breturntohomeposition\b/gi, "Return To Home")
    .replace(/\bwalkbackwards\b/gi, "Walk Backwards");
}

function ftEnemyDisplayName() {
  const rec = FT.enemies.find(x => x.enemy === FT.enemy);
  if (rec && rec.name) return rec.name;
  return (FT.view && FT.view.enemy_name) || FT.enemy || "";
}

function ftEnemySubtitle() {
  const rec = FT.enemies.find(x => x.enemy === FT.enemy);
  const parts = [];
  if (FT.enemy && FT.enemy !== ftEnemyDisplayName()) parts.push(FT.enemy);
  if (rec && rec.base && rec.base !== FT.enemy) parts.push("base: " + rec.base);
  else if ((rec && rec.base === FT.enemy) || (FT.recipe && FT.recipe.enemy === FT.recipe.base)) parts.push("in-place vanilla");
  return parts.join(" · ");
}

function ftSuggestEnemyId(baseId) {
  const s = String(baseId || "").replace(/^Enemy_/, "").replace(/_/g, "");
  return s ? "Enemy_C_" + s : "";
}

function ftFilteredBases(query) {
  const q = String(query || "").trim().toLowerCase();
  if (!q) return FT.bases;
  return FT.bases.filter(b =>
    String(b.name || "").toLowerCase().includes(q) ||
    String(b.id || "").toLowerCase().includes(q)
  );
}

function ftOpenCreateModal() {
  const first = FT.bases.length ? FT.bases[0].id : "";
  FT.creating = { query: "", base: first, enemy: first ? ftSuggestEnemyId(first) : "", touched: false, error: "", busy: false };
  ftDrawCreateModal();
}

function ftCloseCreateModal() {
  if (!FT.creating) return;
  FT.creating = null;
  ftDrawCreateModal();
}

async function ftSubmitCreate() {
  const cr = FT.creating;
  if (!cr || cr.busy) return;
  const base = String(cr.base || "").trim();
  const enemy = String(cr.enemy || "").trim();
  if (!base) { cr.error = "Choose a vanilla base enemy."; ftDrawCreateModal(); return; }
  if (!/^Enemy_C_[A-Za-z0-9_]{1,56}$/.test(enemy)) {
    cr.error = "Name must start with Enemy_C_ and use only letters, digits, or underscores.";
    ftDrawCreateModal();
    return;
  }
  if (!ftConfirmDiscard()) return;
  cr.busy = true;
  cr.error = "";
  ftDrawCreateModal();
  try {
    const r = await fetch("/api/behavior/create", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ enemy, base })
    });
    let j = null;
    try { j = await r.json(); } catch { j = null; }
    if (!r.ok) {
      cr.busy = false;
      cr.error = (j && j.error) || ("Create failed (" + r.status + ")");
      ftDrawCreateModal();
      return;
    }
    FT.creating = null;
    FT.help = false;
    ftResetForEnemy(enemy);
    const createN = FT.loadN;
    FT.tell = "Created " + enemy + ".";
    await ftLoadEnemies(true);
    if (createN !== FT.loadN || FT.enemy !== enemy) return;
    if (j && j.view && j.recipe) {
      FT.view = j.view;
      FT.recipe = j.recipe;
      FT.saved = ftCopy(FT.recipe);
      FT.open = [];
      FT.pos = {};
      FT.refit = true;
      FT.past = [];
      FT.next = [];
      FT.loaded = true;
      ftSync(true);
      ftRender();
    } else {
      FT.loaded = false;
      ftSync(true);
      await ftLoad();
    }
  } catch (e) {
    cr.busy = false;
    cr.error = String((e && e.message) || e);
    ftDrawCreateModal();
  }
}

function ftDrawCreateModal() {
  const ui = FT.ui;
  if (!ui || !ui.modal) return;
  ui.modal.replaceChildren();
  const cr = FT.creating;
  if (!cr) return;
  const bg = ftEl("div", "ft-modal-bg");
  bg.addEventListener("click", e => { if (e.target === bg) ftCloseCreateModal(); });
  const box = ftEl("div", "ft-modal");
  const hdr = ftEl("div", "ft-side-head");
  hdr.append(ftEl("h3", "", "New Custom Enemy"), ftButton("×", "Close (Esc)", false, ftCloseCreateModal));
  const search = ftEl("input", "ft-new-search");
  search.type = "search";
  search.placeholder = "Filter vanilla bases (" + FT.bases.length + ")…";
  search.value = cr.query;
  const sel = ftEl("select", "ft-new-base");
  sel.size = 6;
  const nameIn = ftEl("input", "ft-new-enemy");
  nameIn.type = "text";
  nameIn.placeholder = "Enemy_C_DarkGohma";
  nameIn.value = cr.enemy;
  const errEl = ftEl("div", "ft-new-err ft-bad", cr.error || "");
  if (!cr.error) errEl.style.display = "none";
  const createBtn = ftButton(cr.busy ? "Creating…" : "Create", "Create custom enemy behavior file", cr.busy, ftSubmitCreate);
  createBtn.className = "ft-save";
  const fillBases = () => {
    const list = ftFilteredBases(cr.query);
    sel.replaceChildren();
    for (const b of list) {
      const o = ftEl("option", "", (b.name || b.id) + " (" + b.id + ")");
      o.value = b.id;
      sel.append(o);
    }
    if (list.length && !list.some(b => b.id === cr.base)) {
      cr.base = list[0].id;
      if (!cr.touched) {
        cr.enemy = ftSuggestEnemyId(cr.base);
        nameIn.value = cr.enemy;
      }
    }
    sel.value = cr.base;
  };
  fillBases();
  search.addEventListener("input", () => {
    cr.query = search.value;
    fillBases();
  });
  sel.addEventListener("change", () => {
    cr.base = sel.value;
    if (!cr.touched) {
      cr.enemy = ftSuggestEnemyId(cr.base);
      nameIn.value = cr.enemy;
    }
  });
  nameIn.addEventListener("input", () => {
    cr.enemy = nameIn.value;
    cr.touched = true;
    if (cr.error) { cr.error = ""; errEl.textContent = ""; errEl.style.display = "none"; }
  });
  nameIn.addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); ftSubmitCreate(); } });
  const baseLab = ftEl("label", "", "Vanilla base enemy");
  baseLab.append(search, sel);
  const nameLab = ftEl("label", "", "Custom enemy ID");
  nameLab.append(nameIn);
  const acts = ftEl("div", "ft-modal-actions");
  acts.append(ftButton("Cancel", "Close (Esc)", cr.busy, ftCloseCreateModal), createBtn);
  box.append(hdr, baseLab, nameLab, errEl, acts);
  bg.append(box);
  ui.modal.append(bg);
}

function ftLivePillInfo(a) {
  const clip = ftPrimaryAnim(a);
  const brain = a.brainVerb && a.brainVerb.name ? a.brainVerb.name : "";
  const verb = (a.actionVerb && a.actionVerb.name) || (typeof a.behaviour === "string" ? a.behaviour : "");
  const parts = [];
  if (brain && verb) parts.push(brain + " › " + verb);
  else if (verb) parts.push(FT.aiGone ? "In game: " + verb : verb);
  else if (brain) parts.push(brain);
  if (clip && typeof clip.frame === "number") {
    const fr = typeof clip.total_frames === "number" && clip.total_frames > 0
      ? Math.round(clip.frame) + "/" + Math.round(clip.total_frames)
      : clip.frame.toFixed(1);
    parts.push((clip.name ? clip.name + " " : "") + "f " + fr);
  } else if (typeof a.frame === "number") {
    parts.push((parts.length ? "f " : "Anim f ") + a.frame.toFixed(1));
  }
  const label = parts.length ? parts.join(" · ") : "In game";
  let title;
  if (!brain && !verb && !clip) {
    title = typeof a.frame === "number"
      ? "Nearest " + FT.enemy + " animation frame"
      : "Spawned " + FT.enemy + " found nearby (use Pause/Resume to freeze; full AI-node tracing requires Longshot feat/fight-debugger)";
  } else {
    const tipParts = [FT.enemy + (a.key ? " (" + a.key + ")" : "")];
    if (brain) tipParts.push("BrainVerb: " + brain + (typeof a.brainVerb.id === "number" ? " (" + a.brainVerb.id + ")" : ""));
    if (verb) tipParts.push("ActionVerb: " + verb + (a.actionVerb && typeof a.actionVerb.id === "number" ? " (" + a.actionVerb.id + ")" : ""));
    if (clip && clip.name) tipParts.push("Anim: " + clip.name + (typeof clip.frame === "number" ? " f " + clip.frame.toFixed(1) : "") + (typeof clip.total_frames === "number" ? "/" + clip.total_frames.toFixed(0) : ""));
    if (FT.aiGone) tipParts.push("full AI-node tracing requires Longshot feat/fight-debugger");
    title = tipParts.join(" · ");
  }
  return { label, title };
}

function ftDrawBar() {
  const ui = FT.ui, lv = ftLevel(), ov = ftOverview(), all = FT.view && FT.view.overview;
  ui.bar.replaceChildren();
  ui.livePill = null;
  if (FT.enemies.length > 1) {
    const wrap = ftEl("div", "ft-picker-wrap");
    const cur = FT.enemies.find(x => x.enemy === FT.enemy);
    const curInPlace = !!(cur && (cur.in_place || cur.enemy === cur.base));
    const btn = ftEl("button", "ft-who-btn");
    btn.type = "button";
    btn.title = cur ? cur.enemy : FT.enemy;
    btn.disabled = !!(FT.busy || FT.want);
    btn.append(
      ftEl("span", "", (cur && cur.name) || ftEnemyDisplayName()),
      ftEl("span", "ft-who-tag", curInPlace ? "Vanilla" : "Custom"),
      ftEl("span", "", "▾")
    );
    btn.addEventListener("click", ev => {
      ev.stopPropagation();
      FT.pickerOpen = !FT.pickerOpen;
      ftDrawBar();
    });
    wrap.append(btn);
    if (FT.pickerOpen) {
      const pop = ftEl("div", "ft-picker");
      pop.addEventListener("click", ev => ev.stopPropagation());
      const q = ftEl("input", "ft-search");
      q.type = "search";
      q.placeholder = "Search enemies by name, family, or ID…";
      q.value = FT.enemyQuery;
      const listEl = ftEl("div", "ft-picker-list");
      q.addEventListener("input", () => {
        FT.enemyQuery = q.value;
        ftFillPickerList(listEl);
      });
      const tabs = ftEl("div", "ft-picker-tabs");
      for (const [key, label] of [["all", "All"], ["edited", "Edited"], ["vanilla", "Vanilla"], ["custom", "Custom"], ["bosses", "Bosses"]]) {
        const t = ftEl("button", "ft-picker-tab" + ((FT.enemyFilter || "all") === key ? " on" : ""), label);
        t.type = "button";
        t.dataset.filter = key;
        t.addEventListener("click", () => {
          FT.enemyFilter = key;
          for (const ch of tabs.children) if (ch.className && ch.className.includes("ft-picker-tab")) ch.className = "ft-picker-tab" + (ch.dataset.filter === key ? " on" : "");
          ftFillPickerList(listEl);
        });
        tabs.append(t);
      }
      const chkLbl = ftEl("label", "ft-picker-chk");
      const chk = ftEl("input", "");
      chk.type = "checkbox";
      chk.checked = !!FT.showNonCombat;
      chk.addEventListener("change", () => {
        FT.showNonCombat = !!chk.checked;
        ftFillPickerList(listEl);
      });
      chkLbl.append(chk, ftEl("span", "", "Non-combat"));
      tabs.append(chkLbl);
      pop.append(q, tabs);
      if (FT.nearbyEnemies.length) {
        const liveRow = ftEl("div", "ft-picker-live");
        liveRow.append(ftEl("span", "ft-picker-live-lbl", "Live in game:"));
        for (const ne of FT.nearbyEnemies) {
          const nb = ftEl("button", "ft-var-btn" + (ne.enemy === FT.enemy ? " on" : ""), ne.name || ne.enemy);
          nb.type = "button";
          nb.title = ne.enemy;
          nb.dataset.enemy = ne.enemy;
          nb.addEventListener("click", () => ftSelectEnemy(ne.enemy));
          liveRow.append(nb);
        }
        pop.append(liveRow);
      }
      ftFillPickerList(listEl);
      pop.append(listEl);
      wrap.append(pop);
    }
    ui.bar.append(wrap);
    const otherLive = FT.nearbyEnemies.find(e => e.enemy !== FT.enemy);
    if (otherLive) {
      const jb = ftButton("↗ Live: " + (otherLive.name || otherLive.enemy), "Jump to the active enemy in the running game (" + otherLive.enemy + ")", !!(FT.busy || FT.want), () => ftSelectEnemy(otherLive.enemy));
      jb.className = "ft-live-jump";
      ui.bar.append(jb);
    } else if (FT.nearbyEnemies.some(e => e.enemy === FT.enemy)) {
      const hereLive = ftEl("span", "ft-live-here", "● Live");
      hereLive.title = "Editing the active enemy near Link";
      ui.bar.append(hereLive);
    } else if (!FT.animGone) {
      const fb = ftButton("↗ Active", "Jump to the active enemy near Link in the running game", !!(FT.busy || FT.want), ftJumpToLiveEnemy);
      fb.className = "ft-live-find";
      ui.bar.append(fb);
    }
  } else {
    ui.bar.append(ftEl("b", "ft-who", ftEnemyDisplayName()));
  }
  const addNew = ftButton("+ New", "Create a new custom enemy from a vanilla base", false, ftOpenCreateModal);
  addNew.className = "ft-new-btn";
  ui.bar.append(addNew);
  if (FT.recipe) {
    const mode = ftEl("select", "ft-mode");
    mode.setAttribute("aria-label", "Behavior mode");
    mode.title = "Preview and edit behavior cards. This does not change the seed setting.";
    for (const label of ["Normal", "Enhanced"]) mode.append(ftEl("option", "", label));
    mode.value = FT.paused ? "Enhanced" : "Normal";
    mode.disabled = !!(FT.want || FT.busy);
    mode.addEventListener("change", () => ftPreview(mode.value === "Enhanced" ? [] : undefined));
    ui.bar.append(mode);
  }
  const crumb = ftEl("nav", "ft-crumb"), here = ov ? "overview" : lv && lv.id;
  const allSteps = (all ? [{ id: "overview", title: all.title || "Overview" }] : []).concat(ftLevels());
  const coreIds = new Set(["overview", "fight", "swing", "basic_attack", "brain", "utility", "action_root"]);
  const compact = allSteps.length > 7;
  const primary = compact
    ? allSteps.filter((s, idx) => idx < 2 || coreIds.has(s.id) || s.id === here)
    : allSteps;
  const primarySet = new Set(primary.map(s => s.id));
  const extra = compact ? allSteps.filter(s => !primarySet.has(s.id)) : [];
  primary.forEach((s, i) => {
    const label = s.id === "overview" || s.id === "fight" ? s.title : ftHumanTitle(s.title);
    const b = ftEl("button", s.id === here ? "on" : "", label);
    b.addEventListener("click", () => ftGo(s.id, "", true));
    crumb.append(...(i ? [ftEl("span", "soft", " › ")] : []), b);
  });
  if (extra.length) {
    const pick = ftEl("select", "ft-graph-pick");
    pick.title = "Open another graph on this enemy (" + extra.length + " more)";
    const ph = ftEl("option", "", "More graphs (" + extra.length + ")…");
    ph.value = "";
    pick.append(ph);
    for (const s of extra) {
      const o = ftEl("option", "", ftHumanTitle(s.title));
      o.value = s.id;
      pick.append(o);
    }
    pick.value = "";
    pick.addEventListener("change", () => {
      if (pick.value) ftGo(pick.value, "", true);
    });
    crumb.append(ftEl("span", "soft", " · "), pick);
  }
  ui.bar.append(crumb);
  if (!lv && !ov) return;
  const fixed = ov ? "Overview states and transitions are fixed — open a level to edit its graph" : "";
  if (!FT.recipe) ui.bar.append(ftEl("span", "ft-sp"));
  else {
    const why = ftBlock(), st = ftEl("span", "ft-state soft", why || "Unsaved changes.");
    st.title = st.textContent;
    ui.bar.append(st);
    ui.bar.append(
      ftButton("Add card", fixed || "Add a card to this graph", !!ov, () => { if (lv) { FT.help = false; FT.addingBehavior = false; FT.adding = { level: lv.id }; ftRender(); } }),
      ftButton("Undo", "Undo (Ctrl+Z)", !FT.past.length && !FT.want, ftUndo),
      ftButton("Redo", "Redo (Ctrl+Y)", !FT.next.length || !!FT.want, ftRedo),
      ftButton("Revert", "Discard all unsaved changes", !ftDirty(), ftBack),
      ftButton("Tidy up", fixed || "Reset card positions", !!ov, () => { if (lv) ftTidy(lv.id); })
    );
    const save = ftButton("Save", why || "Save recipe (and update test mod if attached)", !!why, ftSave);
    save.className = "ft-save";
    ui.bar.append(save);
    if (FT.try) {
      const off = ftTryBlock();
      const tb = ftButton("Try in game", off || "Auto-saves and reloads this behavior in the running game (no need to click Save first)", !!off, () => ftTry(false));
      tb.className = "ft-try";
      ui.bar.append(tb);
    }
  }
  const out = ftEl("button", "", "−"), inn = ftEl("button", "", "+"), fit = ftEl("button", FT.fit ? "on" : "", "Fit");
  out.title = "Zoom out (Ctrl + scroll)";
  inn.title = "Zoom in (Ctrl + scroll)";
  fit.title = "Fit graph in view";
  out.addEventListener("click", () => ftZoom(FT.zoom / 1.2));
  inn.addEventListener("click", () => ftZoom(FT.zoom * 1.2));
  fit.addEventListener("click", () => { FT.fit = true; FT.refit = true; ftDrawCanvas(); ftDrawBar(); });
  const help = ftEl("button", FT.help ? "on" : "", "? Help");
  help.title = "Enemy Behavior user guide";
  help.addEventListener("click", () => { FT.help = !FT.help; if (FT.help) { FT.adding = null; FT.addingBehavior = false; } ftRender(); });
  if (FT.anim) {
    const a = FT.anim;
    const info = ftLivePillInfo(a);
    const pill = ftEl("span", "ft-live-pill", info.label);
    pill.title = info.title;
    ui.livePill = pill;
    const frz = ftButton(a.frozen ? "Resume" : "Pause", "Freeze/unfreeze nearest " + FT.enemy + " in-game", false, ftToggleFreeze);
    ui.bar.append(pill, frz);
    if (!FT.aiGone && a.key) {
      const s1 = ftButton("+1f", "Advance " + FT.enemy + " by 1 frame (auto-freezes)", false, () => ftStepFrames(1));
      s1.className = "ft-live-step";
      const s5 = ftButton("+5f", "Advance " + FT.enemy + " by 5 frames (auto-freezes)", false, () => ftStepFrames(5));
      s5.className = "ft-live-step";
      ui.bar.append(s1, s5);
    }
  }
  ui.bar.append(ftEl("span", "soft", "Zoom " + Math.round(FT.zoom * 100) + "%"), out, inn, fit, help);
}

function ftRefusal(r) {
  const at = typeof r.change === "number" ? " (change " + (r.change + 1) + ")" : "";
  return "Refused" + at + ": " + (r.text || r.kind || "");
}

function ftRefusedAt(r, rec) {
  const ch = r && rec && typeof r.change === "number" ? (rec.changes || [])[r.change] : null, ov = FT.view && FT.view.overview;
  if (ch && ch.op === "data" && ov) {
    for (const o of (ov.states || []).concat(ov.arrows || [])) {
      const x = (o.values || []).find(v => v.set && v.set.file === ch.file && (v.set.paths || []).includes(ch.path));
      if (x) return "“" + o.title + "”, “" + x.name + "”";
    }
  }
  if (!r || !r.card) return null;
  for (const lv of ftLevels()) {
    for (const c of ftNodes(lv)) {
      const n = c.node, k = typeof n === "string" ? n : n ? n.class + ":" + n.guid : "";
      if (c.id !== r.card && k !== r.card) continue;
      const e = r.exit === undefined || r.exit === null ? null : c.exits.find(x => x.name === r.exit);
      return "“" + c.title + "”" + (e ? ", exit “" + (e.label || e.name) + "”" : "");
    }
  }
  return null;
}

function ftSaid(lead, r, error, rec) {
  const d = ftEl("div", "ft-bad"), where = ftRefusedAt(r, rec);
  if (!where) {
    d.textContent = (lead ? lead + ". " : "") + (r ? ftRefusal(r) : error || "");
    return d;
  }
  d.append(ftEl("div", "", (lead ? lead + ": " : "") + where + "."), ftEl("div", "ft-small", ftRefusal(r)));
  return d;
}

function ftDrawNotes() {
  const ui = FT.ui, v = FT.view || {};
  ui.notes.replaceChildren();
  const m = FT.msg, g = m && m.game;
  if (m) ui.notes.append(m.bad ? ftSaid(m.lead, m.refusal, m.error, m.recipe) : ftEl("div", "ft-ok", m.text + (g && g.written ? " " + g.text : "")));
  if (g && !g.written) ui.notes.append(ftEl("div", "ft-note", g.text));
  const t = FT.try, tc = t && FT_TRY_LINE[t.state];
  if (typeof tc === "string" && t.text) {
    const d = ftEl("div", tc, t.text), off = ftFault();
    if (t.restart) d.append(ftButton("Restart game", off || "Save this behavior and start the game again with it", !!off, () => ftTry(true)));
    ui.notes.append(d);
  }
  if (FT.tell) ui.notes.append(ftEl("div", "ft-note", FT.tell));
  if (FT.error) ui.notes.append(ftEl("div", "ft-bad", "The behavior could not be read: " + FT.error));
  if (v.refusal) ui.notes.append(ftSaid("", v.refusal, null, FT.recipe));
  if (v.swing_error && FT.enemy === "Enemy_C_MoblinClub") ui.notes.append(ftEl("div", "ft-bad", "Attack graph unavailable: " + v.swing_error));
  if (v.overview && v.overview.error) ui.notes.append(ftEl("div", "ft-bad", "The overview could not be shown: " + v.overview.error));
}

function ftKind(k) {
  return "ft-k-" + String(k || "other").replace(/[^a-z_]/g, "");
}

function ftPinDrag(ev, lv, c, e) {
  ev.stopPropagation();
  const ui = FT.ui, rect = ui.canvas.getBoundingClientRect();
  const pt = m => [(m.clientX - rect.left) / FT.zoom, (m.clientY - rect.top) / FT.zoom];
  const a = pt(ev), line = document.createElementNS(FT_SVG, "path");
  line.setAttribute("class", "ft-wire ft-pull");
  if (ui.svg) ui.svg.append(line);
  ftDrag(ev, m => line.setAttribute("d", ftCurve(a, pt(m))), (m, moved) => {
    if (line.remove) line.remove();
    if (!moved) return;
    const hit = document.elementFromPoint(m.clientX, m.clientY);
    const to = hit && hit.closest ? hit.closest(".ft-card") : null;
    if (to) { if (to.dataset.id !== "start") ftLinkTo(lv.id, c.id, e.name, to.dataset.id); }
    else if (hit && ui.stage.contains(hit)) { FT.adding = { level: lv.id, card: c.id, exit: e.name, at: pt(m).map(Math.round) }; ftRender(); }
  });
}

function ftHeadDrag(ev, lv, c, d) {
  if (!FT.recipe) return;
  const l0 = parseFloat(d.style.left) || 0, t0 = parseFloat(d.style.top) || 0;
  const wires = FT.ui.wires.filter(w => w.edge.from === c.id || w.edge.to === c.id);
  let at = [l0, t0];
  const put = () => {
    d.style.left = at[0] + "px";
    d.style.top = at[1] + "px";
    const by = (p, mine) => (mine ? [p[0] + at[0] - l0, p[1] + at[1] - t0] : p);
    for (const { edge, paths } of wires) {
      const line = ftCurve(by(edge.a, edge.from === c.id), by(edge.b, edge.to === c.id));
      for (const p of paths) p.setAttribute("d", line);
    }
  };
  ftDrag(ev, (m, dx, dy) => {
    at = [Math.max(0, Math.round(l0 + dx / FT.zoom)), Math.max(0, Math.round(t0 + dy / FT.zoom))];
    put();
  }, (m, moved) => {
    if (moved) ftMove(lv.id, c.id, at);
    else { at = [l0, t0]; put(); }
  });
}

function ftDurInfo(c) {
  if (typeof c.duration === "number" && c.duration > 0) {
    return { text: (c.duration / 60).toFixed(1) + "s", tip: c.duration + " frames @ 60 fps" };
  }
  const fs = c.fields || [];
  const val = k => { const f = fs.find(x => x.key === k || x.name.toLowerCase() === k); return f && typeof f.value === "number" ? f.value : null; };
  if (c.card === "wait_frames" || c.game_name === "ExecuteGenericCounter") {
    const fr = val("frames");
    if (fr !== null) return { text: (fr / 60).toFixed(1) + "s", tip: fr + " frames @ 60 fps" };
  }
  if (c.card === "turn_while") {
    const a = val("from"), b = val("to");
    if (a !== null && b !== null && b >= a) return { text: ((b - a) / 60).toFixed(1) + "s", tip: "Frames " + a + "–" + b + " (" + (b - a) + " frames @ 60 fps)" };
  }
  if (c.title === "Swing the club") return { text: "1.3s", tip: "75 frames @ 60 fps" };
  const verb = ftCardVerb(c);
  const isLoopVerb = verb === 40 || verb === 73 || (verb === null && (c.title === "Stand still" || c.title === "Look around"));
  if (isLoopVerb) {
    const rp = fs.find(f => f.key === "ResultPolicy");
    if (rp && rp.value === 0) return null;
    return { text: "∞", tip: "Loops until interrupted (set Duration > 0 to limit)" };
  }
  return null;
}

function ftCardVerb(c) {
  for (const f of (c && c.fields) || []) {
    if ((f.key === "ActionVerb" || f.name === "ActionVerb") && typeof f.value === "number" && Number.isInteger(f.value) && f.value >= 0 && f.value <= 281) {
      return f.value;
    }
  }
  return null;
}

function ftPrimaryAnim(anim) {
  if (!anim || !Array.isArray(anim.animations) || !anim.animations.length) return null;
  return anim.animations.find(x => x && x.slot === 0) || anim.animations[0] || null;
}

function ftActiveCardIds(lv, anim) {
  const out = new Set();
  if (!lv || !anim) return out;
  const gname = String(lv.graph || "");
  const isAction = gname.startsWith("action:");
  const activeNodes = new Set();
  if (Array.isArray(anim.graphs)) {
    const verbMatch = !isAction || (() => {
      const want = gname.slice(7).toLowerCase();
      const got = ((anim.actionVerb && anim.actionVerb.name) || anim.behaviour || "").toLowerCase();
      return !got || !want || got === want;
    })();
    if (verbMatch) {
      for (const g of anim.graphs) {
        if (!g || !Array.isArray(g.modules)) continue;
        const okRole = isAction ? g.role === "action" : (g.role === "brain" || g.role === "brain_override");
        if (!okRole) continue;
        for (const m of g.modules) {
          const ns = (m && Array.isArray(m.active_nodes)) ? m.active_nodes : [];
          const hot = ns.filter(x => x && (x.state === undefined || x.state > 0));
          for (const x of hot.length ? hot : ns) {
            if (x && typeof x.node_index === "number") activeNodes.add(x.node_index);
          }
        }
      }
    }
  }
  const verbId = anim.actionVerb && typeof anim.actionVerb.id === "number" ? anim.actionVerb.id : null;
  for (const c of lv.cards || []) {
    if (Array.isArray(c.nodes) && c.nodes.some(n => activeNodes.has(n))) {
      out.add(c.id);
    } else if (!isAction && verbId !== null && ftCardVerb(c) === verbId) {
      out.add(c.id);
    }
  }
  return out;
}

function ftActiveOverviewState(ov, anim) {
  if (!ov || !anim || !anim.brainVerb || !anim.brainVerb.name) return "";
  const b = String(anim.brainVerb.name).toLowerCase();
  const ids = new Set((ov.states || []).map(s => s.id));
  if (b.includes("battle") && ids.has("fight")) return "fight";
  if ((b === "wait" || b === "wander") && ids.has("idle")) return "idle";
  if ((b.includes("alert") || b.includes("discover") || b.includes("search")) && ids.has("alert")) return "alert";
  if (b.includes("damage") && ids.has("hit")) return "hit";
  if (b.includes("stun") && ids.has("stunned")) return "stunned";
  if (b.includes("dead") && ids.has("dying")) return "dying";
  if (b.includes("return") && ids.has("return")) return "return";
  return "";
}

function ftCardEl(lv, c, r, live) {
  const d = ftEl("div", "ft-card " + ftKind(c.kind) + (FT.card === c.id || FT.sel.has(c.id) ? " ft-on" : "") + (live ? " ft-live-on" : "") + (c.linked === false ? " ft-loose" : ""));
  d.dataset.id = c.id;
  Object.assign(d.style, { left: r.x + "px", top: r.y + "px", width: r.w + "px", height: r.h + "px" });
  const head = ftEl("div", "ft-head");
  head.style.height = ftHeadH(c) + "px";
  const titleEl = ftEl("div", "ft-title", c.title);
  if (live) titleEl.append(ftEl("span", "ft-live-badge", "LIVE"));
  head.append(titleEl);
  const dur = ftDurInfo(c);
  if (dur) {
    const b = ftEl("span", "ft-dur", dur.text);
    b.title = dur.tip;
    head.append(b);
  }
  head.addEventListener("pointerdown", ev => ftHeadDrag(ev, lv, c, d));
  const verb = ftCardVerb(c);
  if (FT.anim && FT.anim.key && !FT.aiGone && verb !== null) {
    const pb = ftButton("▶", "Play “" + c.title + "” in game (ActionVerb " + verb + ")", false, ev => { ev.stopPropagation(); ftInvokeVerb(verb, c.title); });
    pb.className = "ft-play-btn";
    head.append(pb);
  }
  if (ftCanRemove(lv, c)) {
    const x = ftButton("×", "Take this card out", false, ev => { ev.stopPropagation(); ftRemove(lv.id, c.id); });
    x.className = "ft-del";
    head.append(x);
  }
  const tags = ftTags(c);
  if (tags.length) {
    const t = ftEl("div", "ft-tags");
    for (const x of tags) {
      const sp = ftEl("span", "ft-tag" + (x.startsWith("⚠") ? " ft-tag-warn" : ""), x);
      if (x.startsWith("⚠")) sp.title = "Loops until interrupted — downstream cards will not run unless Duration > 0";
      t.append(sp);
    }
    head.append(t);
  }
  d.append(head);
  if (c.says) {
    const p = ftEl("div", "ft-says", c.says);
    p.style.height = ftSaysH(c) + "px";
    d.append(p);
  }
  if (c.id !== "start") d.append(ftEl("span", "ft-pin ft-in"));
  for (const e of c.exits || []) {
    const row = ftEl("div", "ft-exit" + (e.cut ? " ft-cut" : ""), e.label);
    row.style.height = FT_BOX.exit + "px";
    const pin = ftEl("span", "ft-pin ft-out" + (e.more || e.empty ? " ft-more" : e.open || !e.to ? " ft-open" : "") + (e.locked ? " ft-fixed" : ""));
    if (e.locked) {
      pin.title = "Locked exit (" + e.locked + ")";
    } else if (!e.to && !e.more && !e.empty) {
      const tip = e.edge && FT.recipe ? "Branch ends here — drag to link another card" : "Branch ends here";
      const cue = ftEl("span", "ft-exit-end", "ends");
      cue.title = tip;
      row.append(cue);
      pin.title = tip;
    } else if (e.edge && FT.recipe) {
      pin.title = "Drag to a card to link this exit";
    }
    if (e.edge && FT.recipe) {
      pin.addEventListener("pointerdown", ev => ftPinDrag(ev, lv, c, e));
    }
    row.append(pin);
    if (e.locked) row.title = e.locked;
    d.append(row);
  }
  if (c.open) {
    const to = ftLevels().find(l => l.id === c.open);
    const b = ftEl("button", "ft-openbtn", "Inside: " + (to ? to.title : c.open) + " ›");
    b.disabled = !to;
    b.addEventListener("click", e => { e.stopPropagation(); ftGo(c.open, "", true); });
    d.append(b);
  }
  if (c.id !== "end") {
    d.tabIndex = 0;
    d.addEventListener("click", () => ftGo(FT.level, c.id, true));
    d.addEventListener("keydown", e => { if (e.key === "Enter" && e.target === d) ftGo(FT.level, c.id, true); });
    if (c.open) d.addEventListener("dblclick", () => ftGo(c.open, "", true));
  }
  return d;
}

function ftStateEl(s, r, live) {
  const d = ftEl("div", "ft-card ft-still " + ftKind(s.kind) + (FT.card === s.id ? " ft-on" : "") + (live ? " ft-live-on" : ""));
  d.dataset.id = s.id;
  Object.assign(d.style, { left: r.x + "px", top: r.y + "px", width: r.w + "px", height: r.h + "px" });
  const head = ftEl("div", "ft-head");
  head.style.height = ftHeadH(s) + "px";
  const titleEl = ftEl("div", "ft-title", s.title);
  if (live) titleEl.append(ftEl("span", "ft-live-badge", "LIVE"));
  head.append(titleEl);
  d.append(head);
  if (s.says) {
    const p = ftEl("div", "ft-says", s.says);
    p.style.height = ftSaysH(s) + "px";
    d.append(p);
  }
  if (s.open) {
    const to = ftLevels().find(l => l.id === s.open);
    const label = s.open === "fight" ? "Open the fight ›" : "Open " + ftHumanTitle(to ? to.title : s.open) + " ›";
    const b = ftEl("button", "ft-openbtn", label);
    b.disabled = !to;
    b.addEventListener("click", e => { e.stopPropagation(); ftGo(s.open, "", true); });
    if (s.id === "fight") d.append(ftEl("div", "ft-again", FT_AGAIN));
    d.append(b);
  }
  d.tabIndex = 0;
  d.addEventListener("click", () => ftGo(FT.level, s.id, true));
  d.addEventListener("keydown", e => { if (e.key === "Enter" && e.target === d) ftGo(FT.level, s.id, true); });
  return d;
}

function ftDrawOverview(svg, lay) {
  const ui = FT.ui, line = (d, on) => { const p = document.createElementNS(FT_SVG, "path"); p.setAttribute("d", d); p.setAttribute("class", "ft-wire" + (on ? " ft-on" : "")); svg.append(p); };
  for (const l of lay.lines) {
    const on = FT.card === l.arrow.id, [a, b] = [l.a, l.b], n = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const u = [(b[0] - a[0]) / n, (b[1] - a[1]) / n], k = [b[0] - 9 * u[0], b[1] - 9 * u[1]];
    line("M" + a + " L" + b, on);
    line("M" + [k[0] - 6 * u[1], k[1] + 6 * u[0]] + " L" + b + " L" + [k[0] + 6 * u[1], k[1] - 6 * u[0]], on);
  }
  ui.canvas.append(svg);
  if (lay.strip !== null) {
    const t = ftEl("div", "ft-band", "From any state, when hit or defeated:");
    Object.assign(t.style, { left: FT_BOX.left + "px", top: lay.strip + "px" });
    ui.canvas.append(t);
  }
  const liveState = ftActiveOverviewState(ftOverview(), FT.anim);
  for (const r of lay.box.values()) ui.canvas.append(ftStateEl(r.node, r, r.node.id === liveState));
  for (const l of lay.lines) {
    if (!l.arrow.title) continue;
    const b = ftButton(l.arrow.title, l.arrow.says || "", false, () => ftGo(FT.level, l.arrow.id, true));
    b.className = "ft-pill" + (FT.card === l.arrow.id ? " ft-on" : "");
    Object.assign(b.style, { left: l.mid[0] + "px", top: l.mid[1] + "px" });
    ui.canvas.append(b);
  }
}

function ftDrawCanvas() {
  const ui = FT.ui, lv = ftLevel(), ov = ftOverview();
  ui.canvas.replaceChildren();
  ui.svg = null;
  ui.wires = [];
  const lay = ftLay();
  if (!lay) {
    ui.sizer.style.width = ui.sizer.style.height = "0px";
    return;
  }
  if (lv) FT.pos[lv.id] = Object.fromEntries([...lay.box.values()].map(r => [ftSpot(r.node), [r.x, r.y]]));
  if (FT.fit && FT.refit) {
    FT.zoom = ftFitZoom(lay);
    if (ui.stage.clientWidth) FT.refit = false;
  }
  Object.assign(ui.canvas.style, { width: lay.w + "px", height: lay.h + "px", transform: "scale(" + FT.zoom + ")" });
  Object.assign(ui.sizer.style, { width: Math.ceil(lay.w * FT.zoom) + "px", height: Math.ceil(lay.h * FT.zoom) + "px" });
  const svg = document.createElementNS(FT_SVG, "svg");
  svg.setAttribute("class", "ft-wires");
  svg.setAttribute("width", String(lay.w));
  svg.setAttribute("height", String(lay.h));
  ui.svg = svg;
  if (ov) return ftDrawOverview(svg, lay);
  const liveSet = ftActiveCardIds(lv, FT.anim);
  for (const e of lay.edges) {
    if (e.to === "end") continue;
    const p = document.createElementNS(FT_SVG, "path");
    p.setAttribute("d", ftCurve(e.a, e.b));
    const isLiveEdge = liveSet.has(e.to) && (e.from === "start" || liveSet.has(e.from));
    p.setAttribute("class", "ft-wire" + (FT.card && (e.from === FT.card || e.to === FT.card) ? " ft-on" : "") + (isLiveEdge ? " ft-wire-live" : ""));
    svg.append(p);
    const paths = [p];
    ui.wires.push({ edge: e, paths });
    if (e.cuts && FT.recipe) {
      const hit = document.createElementNS(FT_SVG, "path");
      hit.setAttribute("d", ftCurve(e.a, e.b));
      hit.setAttribute("class", "ft-hit");
      hit.ftEdge = e;
      svg.append(hit);
      paths.push(hit);
    }
  }
  ui.canvas.append(svg);
  for (const r of lay.box.values()) if (r.node.id !== "end") ui.canvas.append(ftCardEl(lv, r.node, r, liveSet.has(r.node.id)));
}

function ftRow(name, value, tags) {
  const r = ftEl("div", "ft-row");
  r.append(ftEl("span", "ft-k", name));
  for (const t of tags || []) r.append(t);
  r.append(value && typeof value === "object" ? value : ftEl("span", "ft-v", value));
  return r;
}

function ftUntried(text) {
  const t = ftEl("span", "ft-untried", text || "not tried");
  t.title = "Nobody has seen this change anything in the game yet";
  return t;
}

function ftLock(reason) {
  const t = ftEl("span", "ft-lock", "🔒");
  t.title = "Read only: " + reason;
  return t;
}

function ftFold(title, rows) {
  const d = ftEl("details", "ft-fold");
  d.append(ftEl("summary", "", title));
  for (const [k, v] of rows) d.append(ftRow(k, v));
  return d;
}

function ftNode(n) {
  if (!n) return "";
  if (typeof n === "string") return n;
  return [n.class, n.guid].filter(Boolean).join(" ");
}

function ftInput(v, choices, done, type) {
  let el;
  if (choices && choices.length) {
    el = ftEl("select", "ft-input");
    choices.forEach((c, i) => { const o = ftEl("option", "", ftNum(c)); o.value = String(i); el.append(o); });
    el.value = String(choices.findIndex(c => c === v));
    el.addEventListener("change", () => { const c = choices[Number(el.value)]; if (c !== undefined) done(c); });
    return el;
  }
  el = ftEl("input", "ft-input");
  if (type === "str_list" || Array.isArray(v)) {
    el.type = "text";
    el.className = "ft-input ft-input-list";
    el.placeholder = "BasicAttack, LargeAttack";
    el.value = Array.isArray(v) ? v.join(", ") : String(v || "");
    el.addEventListener("keydown", e => { if (e.key === "Enter" && el.blur) el.blur(); });
    el.addEventListener("change", () => {
      const items = String(el.value).split(",").map(s => s.trim()).filter(Boolean);
      done(items);
    });
    return el;
  }
  if (typeof v === "boolean") {
    el.type = "checkbox";
    el.checked = v;
    el.addEventListener("change", () => done(!!el.checked));
    return el;
  }
  const shown = ftNum(v);
  el.type = typeof v === "number" ? "number" : "text";
  if (typeof v === "number") el.step = "any";
  el.value = shown;
  el.addEventListener("keydown", e => { if (e.key === "Enter" && el.blur) el.blur(); });
  el.addEventListener("change", () => {
    if (typeof v !== "number") return done(String(el.value));
    const n = Number(el.value);
    if (String(el.value).trim() === "" || !Number.isFinite(n)) { el.value = shown; return; }
    done(n);
  });
  return el;
}

function ftStore(v, scale) {
  return typeof v === "number" && typeof scale === "number" && scale !== 1 ? v * scale : v;
}

function ftField(f) {
  const s = ftEl("div", "ft-field");
  const edit = !FT.paused && !f.read_only && !f.fixed && f.set && FT.recipe;
  const value = edit ? ftInput(f.value, f.choices, x => ftSetField(f, x)) : ftNum(f.value);
  const tags = [];
  if (f.not_tried) tags.push(ftUntried());
  if (f.read_only) tags.push(ftLock(f.read_only));
  s.append(ftRow(f.name + (f.unit ? " (" + f.unit + ")" : ""), value, tags));
  if (f.read_only) s.append(ftEl("div", "ft-why", "Read only: " + f.read_only));
  if (f.fixed) s.append(ftEl("div", "ft-why", "Fixed: " + f.fixed));
  if (!edit && f.choices && f.choices.length) s.append(ftEl("div", "ft-why", "One of: " + f.choices.map(ftNum).join(", ")));
  if (f.note) s.append(ftEl("div", "ft-why", f.note));
  return s;
}

function ftNameOf(n, all) {
  return all.filter(x => x.title === n.title).length > 1 && n.says ? n.title + " – " + n.says : n.title;
}

function ftExitPick(lv, c, e) {
  const all = ftNodes(lv).filter(n => n.id !== "start");
  const sel = ftEl("select", "ft-input");
  const none = ftEl("option", "", e.more ? "link one more card…" : e.empty ? "empty" : "not linked");
  none.value = "";
  sel.append(none);
  for (const n of all) {
    const o = ftEl("option", "", ftNameOf(n, all));
    o.value = n.id;
    sel.append(o);
  }
  sel.value = e.to || "";
  sel.addEventListener("change", () => (sel.value ? ftLinkTo(lv.id, c.id, e.name, sel.value) : ftUnlink(lv.id, c.id, e.name)));
  return sel;
}

function ftSideCard(s, c, lv) {
  const head = ftEl("h2", "", c.title);
  for (const t of ftTags(c)) head.append(ftEl("span", "ft-tag" + (t.startsWith("⚠") ? " ft-tag-warn" : ""), t));
  s.append(head);
  if (c.says) s.append(ftEl("div", "soft", c.says));
  if (c.linked === false) s.append(ftEl("div", "ft-why", "Nothing leads to this card, so it does not run."));
  if (ftInfBlocksNext(c)) s.append(ftEl("div", "ft-why ft-warn", "⚠ This card has an ∞ duration (loops until interrupted), so downstream cards linked from its exit will not run unless you give it a finite duration (> 0 frames)."));
  if (c.open) {
    const to = ftLevels().find(l => l.id === c.open);
    if (to) {
      const b = ftEl("button", "ft-go", "Open: " + to.title);
      b.addEventListener("click", () => ftGo(c.open, "", true));
      s.append(b);
    }
  }
  const sideVerb = ftCardVerb(c);
  if (FT.anim && FT.anim.key && !FT.aiGone && sideVerb !== null) {
    const pb = ftButton("▶ Play in game", "Trigger ActionVerb " + sideVerb + " on nearest " + FT.enemy, false, () => ftInvokeVerb(sideVerb, c.title));
    pb.className = "ft-play-side";
    s.append(pb);
  }
  if (c.card === "at_random" && FT.recipe) {
    const ws = ftCardWeights(c);
    s.append(ftEl("h4", "", "Outcomes (100% total)"));
    ws.forEach((w, i) => {
      const wrap = ftEl("div", "ft-wrow");
      const dec = ftButton("−", "Decrease outcome " + (i + 1) + " by 1%", w <= 0, () => ftSetWeights(lv, c, ftRebalanceWeights(ws, i, w - 1), -1));
      const inp = ftEl("input", "ft-input");
      inp.type = "number";
      inp.min = "0";
      inp.max = "100";
      inp.step = "1";
      inp.value = String(w);
      inp.style.width = "54px";
      inp.addEventListener("change", () => {
        const n = Number(inp.value);
        if (!Number.isFinite(n)) { inp.value = String(w); return; }
        ftSetWeights(lv, c, ftRebalanceWeights(ws, i, n), -1);
      });
      const inc = ftButton("+", "Increase outcome " + (i + 1) + " by 1%", w >= 100, () => ftSetWeights(lv, c, ftRebalanceWeights(ws, i, w + 1), -1));
      wrap.append(dec, inp, ftEl("span", "soft", "%"), inc);
      if (ws.length > 2) {
        const rm = ftButton("×", "Remove outcome " + (i + 1), false, () => ftSetWeights(lv, c, ftEvenWeights(ws.length - 1), i));
        wrap.append(rm);
      }
      s.append(ftRow("Outcome " + (i + 1), wrap));
    });
    const acts = ftEl("div", "ft-wrow");
    acts.append(
      ftButton("+ Add outcome", ws.length >= 8 ? "Maximum 8 outcomes" : "Add another outcome (re-distributes evenly)", ws.length >= 8, () => ftSetWeights(lv, c, ftEvenWeights(ws.length + 1), -1)),
      ftButton("Even split", "Distribute all outcomes evenly", false, () => ftSetWeights(lv, c, ftEvenWeights(ws.length), -1))
    );
    s.append(acts);
  } else if ((c.card === "stand_still" || c.card === "look_around") && FT.recipe) {
    const dur = typeof c.duration === "number" ? c.duration : 0;
    s.append(ftEl("h4", "", "Values"));
    const inp = ftInput(dur, null, x => ftSetDuration(lv, c, x));
    s.append(ftRow("Duration (frames)", inp));
    s.append(ftEl("div", "ft-why", dur > 0 ? (dur / 60).toFixed(1) + "s at 60 fps. Set to 0 to loop until interrupted." : "0 = ∞ (loops until interrupted). Set > 0 to end after N frames."));
  } else if (c.fields && c.fields.length) {
    s.append(ftEl("h4", "", "Values"));
    const primary = [];
    const advanced = [];
    for (const f of c.fields) {
      if (c.fields.length > 4 && f.not_tried && !f.changed) advanced.push(f);
      else primary.push(f);
    }
    if (!primary.length && advanced.length) {
      primary.push(...advanced.splice(0, 2));
    }
    for (const f of primary) s.append(ftField(f));
    if (advanced.length) {
      const fold = ftEl("details", "ft-fold");
      fold.append(ftEl("summary", "", "Advanced engine params (" + advanced.length + ")"));
      for (const f of advanced) fold.append(ftField(f));
      s.append(fold);
    }
  }
  if (c.exits && c.exits.length) {
    s.append(ftEl("h4", "", "Exits"));
    const by = new Map(ftNodes(lv).map(n => [n.id, n]));
    for (const e of c.exits) {
      const to = e.to ? by.get(e.to) : null;
      const row = ftRow(e.label || "next", e.edge && FT.recipe ? ftExitPick(lv, c, e) : to ? "→ " + to.title : "not linked");
      if (e.cut) row.className += " ft-cut";
      s.append(row);
      if (e.locked) s.append(ftEl("div", "ft-why", e.locked));
    }
  }
  const locked = c.fixed || (c.start && c.start.locked);
  if (locked) s.append(ftEl("h4", "", "Locked"), ftEl("div", "ft-why", locked));
  if (ftCanRemove(lv, c)) s.append(ftEl("h4", "", "Remove"), ftButton("Remove card", "", false, () => ftRemove(lv.id, c.id)));
  else if (c.remove) s.append(ftEl("h4", "", "Remove"), ftEl("div", "ft-why", "Locked: " + (c.remove.reason || "")));
  const rows = [];
  if (c.game_name) rows.push(["Engine class", c.game_name]);
  if (c.node) rows.push(["Node", ftNode(c.node)]);
  if (c.nodes && c.nodes.length) rows.push(["Node indices", c.nodes.join(", ")]);
  if (c.card) rows.push(["Card template", c.card]);
  for (const e of c.exits || []) if (e.edge) rows.push(["Exit " + (e.label || "next"), e.edge.from ? e.edge.from : ftNode(e.edge.node) + " " + (e.edge.exit || "")]);
  for (const f of c.fields || []) if (f.set) rows.push([f.name, ftNode(f.set.node) + " " + (f.set.value || "")]);
  if (rows.length) s.append(ftFold("Engine details", rows));
}

function ftOvVal(path) {
  const ov = FT.view && FT.view.overview;
  if (!ov) return null;
  for (const o of (ov.arrows || []).concat(ov.states || [])) {
    const hit = (o.values || []).find(v => v.set && (v.set.paths || []).includes(path));
    if (hit) return hit;
  }
  return null;
}

function ftOvValue(s, x) {
  const unit = !x.unit ? "" : x.unit.startsWith("°") ? x.unit : " " + x.unit;
  const edit = !FT.paused && x.set && !x.read_only && FT.recipe;
  const value = edit ? ftInput(x.value, x.choices, y => ftSetData(x, y)) : ftNum(x.value) + unit;
  const tags = [];
  if (x.not_tried) tags.push(ftUntried());
  if (x.read_only) tags.push(ftLock(x.read_only));
  s.append(ftRow(x.name + (edit && x.unit ? " (" + x.unit + ")" : ""), value, tags));
  if (x.changed) s.append(ftEl("div", "ft-why", "Default: " + ftNum(x.base) + unit));
  if (x.read_only) s.append(ftEl("div", "ft-why", "Read only: " + x.read_only));
  if (x.note) s.append(ftEl("div", "ft-why", x.note));
  if (x.set && (x.set.paths || []).includes("SightParam/TrackHorizontalRange")) {
    const sight = ftOvVal("SightParam/DiscoverHorizontalRange");
    if (sight && typeof sight.value === "number" && typeof x.value === "number" && sight.value > x.value) {
      s.append(ftEl("div", "ft-why", "Warning: Lose-sight distance is lower than Sight distance — enemy may immediately drop aggro."));
    }
  }
}

function ftOvPick(o) {
  return (o.states || []).find(x => x.id === FT.card) || (o.arrows || []).find(x => x.id === FT.card && x.title) || null;
}

function ftBehaviorCards() {
  return (FT.view && Array.isArray(FT.view.behavior_cards) && FT.view.behavior_cards) || [];
}

function ftRenderBehaviorCards(s, o) {
  const active = (o && Array.isArray(o.behaviors) && o.behaviors) || [];
  const catalog = ftBehaviorCards();
  const edits = FT.paused && FT.recipe ? FT.recipe.enhanced || [] : [];
  if (!active.length && !catalog.length && !edits.length) return;
  s.append(ftEl("h4", "", "Behavior cards (" + active.length + ")"));
  for (const e of edits) {
    if (active.some(b => b.id === e.id)) continue;
    const box = ftEl("div", "ft-bh");
    box.append(ftEl("b", "", (FT.paused.includes(e.id) ? "Paused: " : "Disabled: ") + e.id));
    ftEditControls(box, e);
    s.append(box);
  }
  for (const b of active) {
    const delta = edits.find(x => x.id === b.id);
    const paused = FT.paused?.includes(b.id);
    const box = ftEl("div", "ft-bh");
    const head = ftEl("div", "ft-bh-head");
    head.append(ftEl("b", "", b.name || b.card));
    if (FT.paused) {
      head.append(ftEl("span", "soft", paused ? "Paused" : !delta ? "Inherited" : delta.op === "behavior" ? "Added" : "Overridden"));
    } else if (FT.recipe) {
      const rm = ftButton("×", "Remove behavior card", false, () => ftRemoveBehavior(b.id));
      head.append(rm);
    }
    box.append(head);
    if (delta) ftEditControls(box, delta);
    if (FT.paused && !paused && delta?.op !== "behavior") {
      box.append(ftButton("Disable", "Suppress this card in Enhanced only", false, () => ftRemoveBehavior(b.id, b.card)));
    }
    if (b.summary) box.append(ftEl("div", "ft-why", b.summary));
    for (const p of b.params || []) {
      const edit = !!FT.recipe && !paused;
      const val = edit ? ftInput(p.value, p.choices || null, x => ftSetBehaviorParam(b, p, x), p.type) : ftNum(p.value);
      const tags = p.not_tried ? [ftUntried()] : [];
      box.append(ftRow((p.name || p.key) + (p.unit ? " (" + p.unit + ")" : ""), val, tags));
      if (!paused && delta?.op === "override" && Object.hasOwn(delta.values, p.key)) {
        box.append(ftButton("Reset", "Use the current Normal value for " + (p.name || p.key), false, () => ftResetBehavior(b.id, p.key)));
      }
      if (p.note) box.append(ftEl("div", "ft-why", p.note));
      if (p.changed) box.append(ftEl("div", "ft-why", "Default: " + ftNum(p.default) + (p.unit ? " " + p.unit : "")));
    }
    s.append(box);
  }
  if (FT.recipe && catalog.length) {
    s.append(ftButton("+ Add behavior card", "Add a reusable behavior card to this enemy", false, () => {
      FT.help = false;
      FT.adding = null;
      FT.addingBehavior = true;
      ftRender();
    }));
  }
}

function ftSideAddBehavior(s) {
  const hdr = ftEl("div", "ft-side-head");
  hdr.append(ftEl("h2", "", "Add behavior card"), ftButton("×", "Close", false, () => { FT.addingBehavior = false; ftRender(); }));
  s.append(hdr);
  const list = ftBehaviorCards();
  if (!list.length) {
    s.append(ftEl("div", "ft-why", "No behavior cards available."));
    s.append(ftButton("Cancel", "", false, () => { FT.addingBehavior = false; ftRender(); }));
    return;
  }
  const q = ftEl("input", "ft-drawer-search");
  q.type = "search";
  q.placeholder = "Search " + list.length + " behavior cards…";
  const host = ftEl("div", "ft-drawer-list");
  const drawList = () => {
    host.replaceChildren();
    const term = String(q.value || "").trim().toLowerCase();
    const filtered = !term ? list : list.filter(d =>
      String(d.name || "").toLowerCase().includes(term) ||
      String(d.id || "").toLowerCase().includes(term) ||
      String(d.summary || "").toLowerCase().includes(term) ||
      String(d.category || "").toLowerCase().includes(term)
    );
    if (!filtered.length) {
      host.append(ftEl("div", "ft-why", "No behavior cards match “" + q.value + "”."));
      return;
    }
    const byCat = new Map();
    for (const def of filtered) {
      const cat = def.category || "Behavior Cards";
      if (!byCat.has(cat)) byCat.set(cat, []);
      byCat.get(cat).push(def);
    }
    for (const [cat, items] of byCat) {
      if (byCat.size > 1) host.append(ftEl("h4", "", cat + " (" + items.length + ")"));
      for (const def of items) {
        const b = ftEl("button", "ft-addcard ft-k-modifier");
        const top = ftEl("div", "ft-addname");
        top.append(ftEl("b", "", def.name || def.id));
        b.append(top);
        if (def.summary) b.append(ftEl("div", "ft-why", def.summary));
        b.addEventListener("click", () => ftAddBehaviorCard(def));
        host.append(b);
      }
    }
  };
  q.addEventListener("input", drawList);
  drawList();
  s.append(q, host, ftButton("Cancel", "", false, () => { FT.addingBehavior = false; ftRender(); }));
}

function ftRenderActionRoot(s, rows, asFold) {
  if (!Array.isArray(rows) || !rows.length) return;
  const host = asFold ? ftEl("details", "ft-fold") : s;
  if (asFold) host.append(ftEl("summary", "", "Action Root (" + rows.length + ")"));
  else host.append(ftEl("h4", "", "Action Root"));
  for (const r of rows) {
    host.append(ftEl("h4", "", r.row));
    for (const f of r.fields || []) host.append(ftField(f));
  }
  if (asFold) s.append(host);
}

function ftRenderBlackboard(s, bb) {
  if (!Array.isArray(bb) || !bb.length) return;
  s.append(ftEl("h4", "", "Blackboard (" + bb.length + ")"));
  for (const e of bb) {
    s.append(ftField({
      key: e.key,
      name: e.key,
      unit: "",
      value: e.value,
      choices: [],
      scale: 1,
      read_only: e.read_only,
      fixed: null,
      not_tried: e.not_tried,
      note: e.type ? "Type: " + e.type : null,
      set: e.set
    }));
  }
}

function ftSideHelp(s) {
  s.append(ftEl("h2", "", "Enemy Behavior Guide"));
  s.append(ftEl("div", "soft", "Edit how an enemy spots Link, fights, and reacts — without writing code."));
  const sections = [
    ["1. Overview (States, Behavior Cards, Sight & HP)", "Edit Sight distance, Sight angle, Lose-sight distance, Stun immunities, Max HP, and reusable Behavior cards right in the side panel (or click any state/arrow to filter). Click any openable state to inspect its graph."],
    ["2. Graph Levels (Idle, Fight, Utility, Interrupts)", "Switch between levels in the breadcrumb bar. Drag a circle exit socket (right edge of a card) onto another card to connect it, or drop on empty space to add a new card. Click a wire to disconnect it."],
    ["3. Circle (○) vs Square (□) Sockets", "Circle sockets (○) are editable links you can drag or disconnect. Square sockets (□) are fixed engine exits — leaf actions like 'Look around' or 'Swing the club' have no outgoing slot of their own in the game's graph, so when they finish, control automatically returns to End and loops back to Start."],
    ["4. Action Root & Blackboard", "Safe scalar/bool/string parameters on Action Root rows and per-level Blackboard entries can be tweaked directly. Unverified values show a 'not tried' badge; pointer and instance-param slots show a read-only lock."],
    ["5. Shortcuts, Save & Try in game", "Drag card headers to move; drag empty canvas to pan; Ctrl + scroll to zoom; Ctrl+Z / Ctrl+Y undo/redo; Ctrl+C / Ctrl+V copy & paste added cards; Delete / Backspace removes the selected card. You do NOT need to click Save before Try in game — Try in game auto-saves and reloads live."],
  ];
  for (const [h, body] of sections) {
    s.append(ftEl("h4", "", h), ftEl("div", "ft-why", body));
  }
  s.append(ftButton("Close guide", "", false, () => { FT.help = false; ftRender(); }));
}

function ftSideOverview(s, o) {
  const x = ftOvPick(o);
  if (!x) {
    s.append(ftEl("h2", "", ftEnemyDisplayName()));
    const sub = ftEnemySubtitle();
    if (sub) s.append(ftEl("div", "ft-why", sub));
    s.append(ftEl("div", "soft", "Edit detection, lose-sight, stuns, HP, and behavior cards below — or click a box/arrow on the diagram to filter. Click any openable state to edit its graph."));
    ftRenderBehaviorCards(s, o);
    const groups = (o.arrows || []).filter(a => a.title && (a.values || []).length).concat((o.states || []).filter(st => (st.values || []).length));
    for (const g of groups) {
      s.append(ftEl("h4", "", g.title));
      for (const v of g.values || []) ftOvValue(s, v);
    }
    ftRenderActionRoot(s, FT.view && FT.view.action_root, true);
    return;
  }
  s.append(ftEl("h2", "", x.title));
  if (x.says) s.append(ftEl("div", "soft", x.says));
  const to = x.open && ftLevels().find(l => l.id === x.open);
  if (to) s.append(ftButton("Open " + to.title, "", false, () => ftGo(x.open, "", true)));
  if ((x.values || []).length) s.append(ftEl("h4", "", "Settings"));
  for (const v of x.values || []) ftOvValue(s, v);
  if ((x.read_only || []).length) s.append(ftEl("h4", "", "Read only"));
  for (const r of x.read_only || []) s.append(ftRow(r.name, r.text));
  const rows = (x.values || []).filter(v => v.set).map(v => [v.name, v.set.file + " " + (v.set.paths || []).join(", ")]);
  if (rows.length) s.append(ftFold("Game files", rows));
}

function ftSideEnemy(s, lv) {
  const v = FT.view || {};
  s.append(ftEl("h2", "", ftEnemyDisplayName()));
  const sub = ftEnemySubtitle();
  if (sub) s.append(ftEl("div", "ft-why", sub));
  s.append(ftEl("div", "soft", "Click any card to inspect or edit its settings and exits."));
  if (v.overview) {
    s.append(ftEl("div", "ft-why", "Sight distance, sight angle, stuns, and Max HP live on the Overview tab."));
    s.append(ftButton("Edit Sight, HP & Stuns (Overview)", "", false, () => ftGo("overview", "", true)));
  }
  if (lv && lv.id === "action_root") ftRenderActionRoot(s, v.action_root, false);
  ftRenderBlackboard(s, lv && lv.blackboard);
  if (lv && lv.graph) s.append(ftFold("Game file", [["Graph", lv.graph]]));
  const fold = (lv && lv.folded) || [];
  if (fold.length) {
    const d = ftEl("details", "ft-fold");
    d.append(ftEl("summary", "", "Hidden engine nodes (" + fold.length + ")"));
    for (const f of fold) {
      const r = ftRow(f.name, f.count > 1 ? f.count + " nodes" : "1 node", f.no_name ? [ftEl("span", "ft-tag", "unnamed")] : []);
      d.append(r);
      if (f.says) d.append(ftEl("div", "ft-why", f.says));
      d.append(ftEl("div", "ft-why", f.class + ": " + (f.nodes || []).join(", ")));
    }
    s.append(d);
  }
}

function ftAddable() {
  return ((FT.view && FT.view.addable && FT.view.addable.cards) || []).filter(a => a.tested !== false || FT.untested);
}

function ftSideAdd(s) {
  const a = FT.adding, lv = ftLevels().find(l => l.id === a.level);
  const hdr = ftEl("div", "ft-side-head");
  hdr.append(ftEl("h2", "", "Add card"), ftButton("×", "Close", false, () => { FT.adding = null; ftRender(); }));
  s.append(hdr);
  const from = lv && a.card !== undefined ? ftNodes(lv).find(n => n.id === a.card) : null;
  const e = from && from.exits.find(x => x.name === a.exit);
  if (from && e) s.append(ftEl("div", "soft", "Connects after " + (e.label ? "“" + e.label + "” of " : "") + "“" + from.title + "”."));
  const list = ftAddable();
  if (!list.length) {
    s.append(ftEl("div", "ft-why", "No tested cards available yet."));
    s.append(ftButton("Cancel", "", false, () => { FT.adding = null; ftRender(); }));
    return;
  }
  const q = ftEl("input", "ft-drawer-search");
  q.type = "search";
  q.placeholder = "Search cards…";
  const host = ftEl("div", "ft-drawer-list");
  const drawList = () => {
    host.replaceChildren();
    const term = String(q.value || "").trim().toLowerCase();
    const filtered = !term ? list : list.filter(c =>
      String(c.name || "").toLowerCase().includes(term) ||
      String(c.says || "").toLowerCase().includes(term) ||
      String(c.card || c.id || "").toLowerCase().includes(term)
    );
    const groups = [["question", "Logic / Conditions"], ["action", "Actions"], ["wait", "Timing"], ["modifier", "Modifiers"]];
    const seen = new Set();
    for (const [gk, title] of groups) {
      const items = filtered.filter(c => c.kind === gk);
      if (!items.length) continue;
      host.append(ftEl("h4", "", title));
      for (const c of items) {
        seen.add(c);
        const b = ftEl("button", "ft-addcard " + ftKind(c.kind));
        const top = ftEl("div", "ft-addname");
        top.append(ftEl("b", "", c.name));
        if (c.tested === false) top.append(ftUntried("untested"));
        b.append(top);
        if (c.says) b.append(ftEl("div", "ft-why", c.says));
        if (!c.usable) b.append(ftEl("div", "ft-why", c.reason || ""));
        b.disabled = !c.usable;
        b.addEventListener("click", () => ftAddCard(a, c));
        host.append(b);
      }
    }
    for (const c of filtered.filter(x => !seen.has(x))) {
      const b = ftEl("button", "ft-addcard " + ftKind(c.kind));
      const top = ftEl("div", "ft-addname");
      top.append(ftEl("b", "", c.name));
      if (c.tested === false) top.append(ftUntried("untested"));
      b.append(top);
      if (c.says) b.append(ftEl("div", "ft-why", c.says));
      if (!c.usable) b.append(ftEl("div", "ft-why", c.reason || ""));
      b.disabled = !c.usable;
      b.addEventListener("click", () => ftAddCard(a, c));
      host.append(b);
    }
  };
  q.addEventListener("input", drawList);
  drawList();
  s.append(q, host, ftButton("Cancel", "", false, () => { FT.adding = null; ftRender(); }));
}

function ftDrawSide() {
  const ui = FT.ui, lv = ftLevel(), ov = ftOverview(), s = ui.side, v = FT.view || {};
  s.replaceChildren();
  const c = lv && FT.card ? ftNodes(lv).find(n => n.id === FT.card && n.id !== "end") : null;
  if (FT.help) ftSideHelp(s);
  else if (FT.addingBehavior && FT.recipe) ftSideAddBehavior(s);
  else if (FT.adding && FT.recipe && lv) ftSideAdd(s);
  else if (ov) ftSideOverview(s, ov);
  else if (c) ftSideCard(s, c, lv);
  else if (FT.view) ftSideEnemy(s, lv);
  const ch = v.changes || [];
  s.append(ftEl("h4", "", "Changes (" + ch.length + ")"));
  const ol = ftEl("ol", "ft-changes");
  for (const t of ch) ol.append(ftEl("li", "", t));
  s.append(ol);
}

function ftRender() {
  const ui = ftBuild();
  if (!ui) return;
  const lv = ftLevel(), ov = ftOverview();
  if (FT.card && (ov ? !ftOvPick(ov) : lv && !ftNodes(lv).some(n => n.id === FT.card && n.id !== "end"))) FT.card = "";
  ftDrawNotes();
  ftDrawCanvas();
  ftDrawBar();
  ftDrawSide();
  ftDrawCreateModal();
}

function ftFind(level, card, exit) {
  const lv = ftLevels().find(l => l.id === level);
  const c = lv && ftNodes(lv).find(n => n.id === card);
  const e = c && c.exits.find(x => x.name === exit);
  return e ? { lv, c, e } : null;
}

function ftNames(ch, ref) {
  if (ch.op === "add" && ch.id === ref) return true;
  return ["from", "to", "node", "source"].some(k => ch[k] !== undefined && ftKey(ch[k]) === ftKey(ref));
}

function ftPut(chs, ch, same) {
  const i = chs.findIndex(same);
  if (i >= 0) chs[i] = ch;
  else chs.push(ch);
}

function ftPutLink(chs, ch) {
  let i = -1;
  if (ch.exit !== "+") chs.forEach((x, j) => { if (x.op === "link" && x.in === ch.in && ftKey(x.from) === ftKey(ch.from) && x.exit === ch.exit) i = j; });
  const used = i >= 0 && chs.slice(i + 1).some(x => [chs[i].to, ch.to].some(r => r !== "end" && ftNames(x, r)));
  if (i >= 0 && !used) chs[i] = ch;
  else chs.push(ch);
}

function ftLinkOf(lv, edge, to) {
  if (edge.from === "start") return { op: "link", in: lv.graph, from: "start", to };
  return { op: "link", in: lv.graph, from: edge.node, exit: edge.exit, to };
}

function ftShut(s, level, card, exit) {
  s.open = s.open.filter(o => !(o.level === level && o.card === card && o.exit === exit));
  return s;
}

function ftLinkTo(level, card, exit, to) {
  const f = ftFind(level, card, exit);
  if (!f || !f.e.edge || !FT.recipe || to === "start") return Promise.resolve();
  const was = FT.open.find(o => o.level === level && o.card === card && o.exit === exit);
  if (was && was.was === to) return ftLocal(s => ftShut(s, level, card, exit));
  const t = ftNodes(f.lv).find(n => n.id === to);
  if (!t) return Promise.resolve();
  const ch = ftLinkOf(f.lv, f.e.edge, to === "end" ? "end" : t.node);
  return ftEdit(s => {
    for (const ex of t.exits || []) {
      if (ex.edge && (ex.open || !ex.to)) {
        ftPutLink(s.recipe.changes, ftLinkOf(f.lv, ex.edge, "end"));
        s.open = ftShut(s, level, t.id, ex.name).open.concat([{ level, card: t.id, exit: ex.name, label: ex.label, title: t.title, was: "end" }]);
      }
    }
    ftPutLink(s.recipe.changes, ch);
    return ftShut(s, level, card, exit);
  });
}

function ftUnlink(level, card, exit) {
  const f = ftFind(level, card, exit);
  if (!f || !f.e.edge || !f.e.to || !FT.recipe) return Promise.resolve();
  const o = { level, card, exit, label: f.e.label, title: f.c.title, was: f.e.to };
  return ftLocal(s => { s.open = ftShut(s, level, card, exit).open.concat([o]); return s; });
}

function ftNewId(recipe, card) {
  const base = String(card).split("_")[0].replace(/[^A-Za-z0-9]/g, "") || "card";
  const taken = new Set(["start", "end"]);
  for (const x of recipe.enhanced || []) taken.add(x.id);
  for (const x of recipe.changes || []) if (x.op === "add" || x.op === "behavior") taken.add(x.id);
  for (const l of ftLevels()) for (const c of l.cards || []) taken.add(c.id);
  if (!taken.has(base)) return base;
  let n = 2;
  while (taken.has(base + n)) n++;
  return base + n;
}

function ftAddBehaviorCard(def) {
  if (!def || !FT.recipe) return Promise.resolve();
  return ftEdit(s => {
    const id = ftNewId(s.recipe, def.id);
    const vals = {};
    for (const p of def.params || []) {
      if (p.default !== undefined && p.default !== null) vals[p.key] = p.default;
    }
    const ch = { op: "behavior", id, card: def.id };
    if (Object.keys(vals).length) ch.values = vals;
    (FT.paused ? (s.recipe.enhanced ||= []) : s.recipe.changes).push(ch);
    return s;
  });
}

function ftEditControls(box, delta) {
  const paused = FT.paused.includes(delta.id);
  box.append(ftButton(paused ? "Resume" : "Pause", "Only for this preview and test build", FT.busy, () =>
    ftPreview(paused ? FT.paused.filter(id => id !== delta.id) : FT.paused.concat(delta.id))));
  if (!paused) box.append(ftButton(delta.op === "behavior" ? "Remove" : "Reset card", "Discard this Enhanced edit", false, () => ftResetBehavior(delta.id)));
}

function ftResetBehavior(id, key) {
  return ftEdit(s => {
    const e = s.recipe.enhanced.find(x => x.id === id);
    if (key) delete e.values[key];
    if (!key || !Object.keys(e.values).length) s.recipe.enhanced = s.recipe.enhanced.filter(x => x.id !== id);
    if (!s.recipe.enhanced.length) delete s.recipe.enhanced;
    return s;
  });
}

function ftRemoveBehavior(id, fallbackCard) {
  if (!FT.recipe) return Promise.resolve();
  return ftEdit(s => {
    if (FT.paused) {
      const base = s.recipe.changes.find(x => x.op === "behavior" && x.id === id);
      s.recipe.enhanced = (s.recipe.enhanced || []).filter(x => x.id !== id);
      s.recipe.enhanced.push({ op: "disable", id, card: base ? base.card : fallbackCard });
      return s;
    }
    s.recipe.changes = s.recipe.changes.filter(x => !(x.op === "behavior" && x.id === id));
    return s;
  });
}

function ftSetBehaviorParam(b, p, val) {
  if (!FT.recipe) return Promise.resolve();
  return ftEdit(s => {
    const edits = FT.paused ? (s.recipe.enhanced ||= []) : s.recipe.changes;
    let ch = edits.find(x => x.id === b.id && (x.op === "behavior" || x.op === "override"));
    if (!ch) {
      ch = { op: FT.paused ? "override" : "behavior", id: b.id, card: b.card, values: FT.paused ? {} : ftCopy(b.values || {}) };
      edits.push(ch);
    }
    const next = Object.assign({}, ch.values || {}, { [p.key]: val });
    if (b.card === "attack_chain") {
      const curSteps = next.steps !== undefined ? next.steps : (b.values && b.values.steps);
      const curTrigger = next.trigger !== undefined ? next.trigger : (b.values && b.values.trigger);
      if (p.key === "trigger") {
        const t = String(val || "").trim();
        next.trigger = t;
        if (t && (!Array.isArray(curSteps) || !curSteps.length)) next.steps = [t];
        else if (!t) next.steps = [];
      } else if (p.key === "steps") {
        const list = Array.isArray(val) ? val : [];
        next.steps = list;
        if (list.length && !String(curTrigger || "").trim()) next.trigger = list[0];
        else if (!list.length) next.trigger = "";
      }
    }
    ch.values = next;
    return s;
  });
}

function ftAddCard(a, c) {
  const lv = ftLevels().find(l => l.id === a.level);
  if (!lv || !c.usable || !FT.recipe) return Promise.resolve();
  const f = a.card !== undefined ? ftFind(a.level, a.card, a.exit) : null;
  const old = f && f.e.to ? ftNodes(lv).find(n => n.id === f.e.to) : null;
  return ftEdit(s => {
    const id = ftNewId(s.recipe, c.card);
    s.recipe.changes.push({ op: "add", in: lv.graph, id, card: c.card });
    if (f && f.e.edge) {
      ftPutLink(s.recipe.changes, ftLinkOf(lv, f.e.edge, id));
      ftShut(s, a.level, a.card, a.exit);
      s.fills.push({ id, in: lv.graph, to: !old || old.id === "end" ? "end" : old.node, name: c.name, title: old ? old.title : "End", tries: 0 });
    }
    if (a.at) { const L = s.recipe.layout = s.recipe.layout || {}; (L[lv.id] = L[lv.id] || {})[id] = a.at; }
    return s;
  });
}

function ftLoneAdd(lv, c) {
  return !!c.card && typeof c.node === "string" && !!FT.recipe && FT.recipe.changes.some(x => x.op === "add" && x.id === c.node) && !ftNodes(lv).some(n => n.exits.some(e => e.to === c.id));
}

function ftCanRemove(lv, c) {
  return !!FT.recipe && c.id !== "start" && c.id !== "end" && (ftLoneAdd(lv, c) || !!(c.remove && c.remove.ok));
}

function ftRemove(level, card) {
  const lv = ftLevels().find(l => l.id === level);
  const c = lv && ftNodes(lv).find(n => n.id === card);
  if (!c || !ftCanRemove(lv, c)) return Promise.resolve();
  if (ftLoneAdd(lv, c)) {
    return ftEdit(s => {
      s.recipe.changes = s.recipe.changes.filter(x => !ftNames(x, c.node));
      for (const l of Object.values(s.recipe.layout || {})) delete l[card];
      s.open = s.open.filter(o => o.card !== card);
      return s;
    });
  }
  return ftEdit(s => { s.recipe.changes.push({ op: "remove", in: lv.graph, node: c.remove.node }); return s; });
}

function ftSetWeights(lv, c, nextWs, dropIdx) {
  const oldLen = ftCardWeights(c).length, newLen = nextWs.length;
  const oldIdx = name => (name === "if_true" ? 0 : name === "if_false" ? 1 : /^o\d+$/.test(name) ? Number(name.slice(1)) : -1);
  const nameOf = i => (newLen === 2 ? (i === 0 ? "if_true" : "if_false") : "o" + i);
  return ftEdit(s => {
    const add = s.recipe.changes.find(x => x.op === "add" && x.in === lv.graph && x.id === c.node);
    if (!add) return s;
    add.values = Object.assign({}, add.values || {}, { weights: nextWs.join(",") });
    delete add.values.chance;
    const kept = [];
    const seen = new Set();
    for (const x of s.recipe.changes) {
      if (x.op === "set" && x.in === lv.graph && x.node === c.node && x.value === "chance") continue;
      if (x.op === "link" && x.in === lv.graph && x.from === c.node) {
        const oi = oldIdx(x.exit || "");
        if (oi < 0 || oi === dropIdx) continue;
        const ni = dropIdx >= 0 && oi > dropIdx ? oi - 1 : oi;
        if (ni >= newLen) continue;
        const ex = nameOf(ni);
        kept.push({ ...x, exit: ex });
        seen.add(ex);
        continue;
      }
      kept.push(x);
    }
    for (let i = 0; i < newLen; i++) {
      const ex = nameOf(i);
      if (!seen.has(ex)) {
        kept.push({ op: "link", in: lv.graph, from: c.node, exit: ex, to: "end" });
        if (i >= oldLen) s.open = ftShut(s, lv.id, c.id, ex).open.concat([{ level: lv.id, card: c.id, exit: ex, label: nextWs[i] + "%", title: c.title, was: "end" }]);
      }
    }
    s.recipe.changes = kept;
    return s;
  });
}

function ftSetDuration(lv, c, frames) {
  const dur = Math.max(0, Number(frames) || 0);
  return ftEdit(s => {
    const add = s.recipe.changes.find(x => x.op === "add" && x.in === lv.graph && x.id === c.node);
    if (!add) return s;
    const vals = Object.assign({}, add.values || {});
    if (dur > 0) vals.duration = dur;
    else delete vals.duration;
    if (Object.keys(vals).length) add.values = vals;
    else delete add.values;
    return s;
  });
}

function ftSetField(f, shown) {
  const to = ftStore(shown, f.scale), k = f.set;
  return ftEdit(s => {
    if (k.op === "action_root") {
      ftPut(s.recipe.changes, { op: "action_root", row: k.row, prop: k.prop, to }, x => x.op === "action_root" && x.row === k.row && x.prop === k.prop);
    } else if (k.op === "blackboard") {
      ftPut(s.recipe.changes, { op: "blackboard", in: k.in, key: k.key, to }, x => x.op === "blackboard" && x.in === k.in && x.key === k.key);
    } else {
      ftPut(s.recipe.changes, { op: "set", in: k.in, node: k.node, value: k.value, to }, x => x.op === "set" && x.in === k.in && x.value === k.value && ftKey(x.node) === ftKey(k.node));
    }
    return s;
  });
}

function ftSetData(x, shown) {
  if (typeof x.scale === "number" && x.scale < 0 && typeof shown === "number" && shown < 0) {
    FT.msg = { bad: true, lead: "Invalid value", error: "“" + x.name + "” must be 0 or greater." };
    FT.tell = "";
    ftRender();
    return Promise.resolve();
  }
  const to = ftStore(shown, x.scale), k = x.set, back = ftKey(shown) === ftKey(x.base);
  const mine = y => y.op === "data" && y.file === k.file && k.paths.includes(y.path) && (y.mode || "set") === "set";
  let bump = null;
  if (k.file === "PerceptionReceiverParam" && k.paths.includes("SightParam/DiscoverHorizontalRange") && typeof shown === "number") {
    const lose = ftOvVal("SightParam/TrackHorizontalRange");
    if (lose && typeof lose.value === "number" && shown > lose.value) bump = Math.round((shown + 0.5) * 100) / 100;
  }
  return ftEdit(s => {
    if (back) s.recipe.changes = s.recipe.changes.filter(y => !mine(y));
    else for (const path of k.paths) ftPut(s.recipe.changes, { op: "data", file: k.file, path, to }, y => mine(y) && y.path === path);
    if (bump !== null) {
      const lp = "SightParam/TrackHorizontalRange";
      ftPut(s.recipe.changes, { op: "data", file: k.file, path: lp, to: bump }, y => y.op === "data" && y.file === k.file && y.path === lp && (y.mode || "set") === "set");
    }
    return s;
  }).then(() => {
    if (bump !== null && !FT.msg) {
      FT.tell = "Also raised Lose-sight distance to " + bump + " m so the enemy doesn't immediately drop aggro.";
      ftDrawNotes();
    }
  });
}

function ftMove(level, card, at) {
  return ftLocal(s => { const L = s.recipe.layout = s.recipe.layout || {}; (L[level] = L[level] || {})[card] = at; return s; });
}

function ftSnapshot() {
  return { recipe: FT.recipe, view: FT.view, open: FT.open, paused: FT.paused };
}

function ftPush() {
  FT.past.push(ftSnapshot());
  if (FT.past.length > 200) FT.past.shift();
  FT.next = [];
}

function ftLocal(f) {
  FT.msg = null;
  FT.tell = "";
  ftPush();
  const s = f({ recipe: ftCopy(FT.recipe), open: ftCopy(FT.open) });
  FT.recipe = s.recipe;
  FT.open = s.open;
  if (FT.want) { const w = f(FT.want); FT.want.recipe = w.recipe; FT.want.open = w.open; }
  ftRender();
  return Promise.resolve();
}

function ftNeedsV2(recipe) {
  if (!recipe) return false;
  if (recipe.enhanced?.length) return true;
  if (recipe.enemy && recipe.enemy === recipe.base) return true;
  if (typeof recipe.base === "string" && recipe.base.startsWith("Obj_")) return true;
  for (const ch of recipe.changes || []) {
    if (ch.op === "blackboard" || ch.op === "action_root" || ch.op === "behavior") return true;
    if (typeof ch.in === "string" && !FT_V1_GRAPHS.has(ch.in)) return true;
    if (ch.op === "data" && typeof ch.file === "string" && !FT_V1_FILES.has(ch.file)) return true;
  }
  return false;
}

function ftEdit(f) {
  if (!FT.recipe) return Promise.resolve();
  const base = FT.want || { recipe: FT.recipe, open: FT.open };
  const s = f({ recipe: ftCopy(base.recipe), open: ftCopy(base.open), fills: ftCopy(base.fills) || [] });
  if (FT.paused && JSON.stringify(s.recipe.changes) !== JSON.stringify(base.recipe.changes) && JSON.stringify(s.recipe) !== JSON.stringify(FT.saved)) {
    FT.tell = "Switch to Normal for graph and base data edits. Enhanced edits behavior cards only.";
    ftRender();
    return Promise.resolve();
  }
  if (ftNeedsV2(s.recipe)) s.recipe.format = Math.max(s.recipe.format || 1, 2);
  FT.msg = null;
  FT.tell = "";
  FT.adding = null;
  FT.addingBehavior = false;
  FT.want = s;
  ftRender();
  return ftPump();
}

function ftKeep(open, view) {
  return open.filter(o => {
    const lv = (view.levels || []).find(l => l.id === o.level);
    const c = lv && (o.card === "start" ? { exits: [{ name: "", to: (lv.start || {}).to }] } : (lv.cards || []).find(x => x.id === o.card));
    const e = c && (c.exits || []).find(x => x.name === o.exit);
    return !!e && e.to === o.was;
  });
}

async function ftPreview(paused) {
  if (FT.busy || FT.want) return;
  const rec = FT.recipe;
  FT.busy = true;
  ftDrawBar();
  const a = await ftPost("/api/behavior/check", rec, { paused });
  FT.busy = false;
  if (rec !== FT.recipe || FT.want) {
    ftDrawBar();
    return ftPump();
  }
  if (a.status === 200 && a.view && !a.refusal) {
    FT.paused = paused;
    FT.view = a.view;
    FT.msg = null;
    FT.tell = paused?.length ? "Paused edits affect this session only." : "";
    FT.level = FT.view.overview ? "overview" : FT.level;
    FT.card = "";
    FT.addingBehavior = false;
    FT.open = ftKeep(FT.open, a.view);
  } else FT.msg = { bad: true, lead: "Preview unavailable", refusal: a.refusal, error: a.error };
  ftRender();
  return ftPump();
}

async function ftPost(url, recipe, more) {
  try {
    const paused = FT.paused?.filter(id => recipe.enhanced?.some(e => e.id === id));
    const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ recipe, paused, ...more }) });
    let j = null;
    try { j = await r.json(); } catch { j = null; }
    if (j && (j.view || j.refusal)) return { status: r.status, view: j.view || null, refusal: j.refusal || (j.view && j.view.refusal) || null, game: j.game || null, try: j.try || null };
    return { status: r.status, error: (j && j.error) || "the viewer answered " + r.status };
  } catch (e) {
    return { status: 0, error: String((e && e.message) || e) };
  }
}

async function ftPump() {
  if (FT.busy || !FT.want) return;
  const w = FT.want;
  FT.busy = true;
  ftDrawBar();
  const a = await ftPost("/api/behavior/check", w.recipe);
  FT.busy = false;
  const r = a.refusal, fills = (w.fills || []).filter(x => w.recipe.changes.some(c => c.op === "add" && c.id === x.id));
  const f = r && r.kind === "open_exit" && r.exit ? fills.find(x => x.id === r.card) : null;
  if (FT.want === w && f && f.tries < 6) {
    f.tries++;
    w.recipe.changes.push({ op: "link", in: f.in, from: f.id, exit: r.exit, to: f.to });
    return ftPump();
  }
  if (FT.want === w) {
    FT.want = null;
    if (a.status === 200 && a.view && !r) {
      ftPush();
      FT.recipe = w.recipe;
      FT.view = a.view;
      FT.open = ftKeep(w.open, a.view);
      FT.tell = fills.filter(x => x.tries).map(x => "Every answer of “" + x.name + "” leads to “" + x.title + "” for now.").join(" ");
    } else FT.msg = { bad: true, lead: "That change was taken back", refusal: r, error: a.error, recipe: w.recipe };
    ftRender();
  } else ftDrawBar();
  return ftPump();
}

function ftTidy(level) {
  FT.pos = {};
  FT.fit = true;
  FT.refit = true;
  const L = FT.recipe && FT.recipe.layout;
  if (!L || !L[level] || !Object.keys(L[level]).length) return ftRender();
  ftLocal(s => {
    if (!s.recipe.layout) return s;
    delete s.recipe.layout[level];
    if (!Object.keys(s.recipe.layout).length) delete s.recipe.layout;
    return s;
  });
}

function ftSet(st) {
  FT.recipe = st.recipe;
  FT.paused = st.paused;
  FT.view = st.view;
  FT.open = st.open;
  FT.msg = null;
  FT.tell = "";
  FT.adding = null;
  FT.addingBehavior = false;
  ftRender();
}

function ftUndo() {
  if (FT.want) {
    FT.want = null;
    FT.msg = null;
    FT.tell = "";
    ftRender();
    return;
  }
  const p = FT.past.pop();
  if (!p) return;
  FT.next.push(ftSnapshot());
  ftSet(p);
}

function ftRedo() {
  if (FT.want) return;
  const n = FT.next.pop();
  if (!n) return;
  FT.past.push(ftSnapshot());
  ftSet(n);
}

function ftBack() {
  return ftEdit(() => ({ recipe: ftCopy(FT.saved), open: [] }));
}

function ftSave() {
  return ftBlock() ? undefined : ftSend("/api/behavior/save", "Not saved");
}

function ftTry(restart) {
  return !FT.try || (restart ? ftFault() : ftTryBlock()) ? undefined : ftSend("/api/behavior/try", "Not tried", { restart });
}

async function ftSend(url, lead, more) {
  const rec = FT.recipe;
  const enemy = FT.enemy;
  const loadN = FT.loadN;
  FT.busy = true;
  ftDrawBar();
  const a = await ftPost(url, rec, more);
  FT.busy = false;
  if (FT.loadN !== loadN || FT.enemy !== enemy) {
    if (!FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
    return ftPump();
  }
  if (a.status === 200 && a.view && !a.refusal) {
    FT.saved = ftCopy(rec);
    FT.msg = { bad: false, text: "Saved.", game: a.game };
  } else FT.msg = { bad: true, lead, refusal: a.refusal, error: a.error, recipe: rec };
  if (a.try && typeof a.try.state === "string") {
    FT.try = a.try;
    FT.tryN++;
    ftTryNext(true);
  }
  ftRender();
  return ftPump();
}

async function ftTryPoll() {
  FT.tryTimer = null;
  if (FT.tryGone || FT.tryAsk || !ftShown()) return;
  FT.tryAsk = true;
  const n = FT.tryN;
  try {
    const r = await fetch("/api/behavior/try");
    if (r.status === 404) {
      FT.tryGone = true;
      FT.try = null;
      if (!FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
      return;
    }
    const j = await r.json(), t = FT.try;
    if (n === FT.tryN && j && typeof j.state === "string" && (!t || t.state !== j.state || t.text !== j.text || t.restart !== j.restart)) {
      FT.try = j;
      if (!FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
      ftDrawNotes();
    }
  } catch {
  } finally {
    FT.tryAsk = false;
  }
  ftTryNext(false);
}

function ftTryNext(now) {
  if (now && FT.tryTimer) clearTimeout(FT.tryTimer);
  if (now) FT.tryTimer = null;
  if (FT.tryGone || FT.tryTimer || typeof setTimeout !== "function") return;
  const fast = FT.try && (FT.try.state === "starting" || FT.try.state === "changing");
  FT.tryTimer = setTimeout(ftTryPoll, fast ? 1000 : 5000);
}

async function ftLoad() {
  const n = ++FT.loadN;
  const enemy = FT.enemy;
  FT.error = "";
  FT.paused = undefined;
  const p = (async () => {
    try {
      const r = await fetch("/api/behavior/view?enemy=" + encodeURIComponent(enemy));
      let j = null;
      try { j = await r.json(); } catch { j = null; }
      if (n !== FT.loadN || enemy !== FT.enemy) return;
      if (j && j.view) FT.view = j.view;
      else if (j && j.refusal) FT.view = { levels: [], refusal: j.refusal, changes: [] };
      else FT.error = (j && j.error) || "the viewer answered " + r.status;
      FT.recipe = j && j.view && j.recipe ? j.recipe : null;
      FT.saved = ftCopy(FT.recipe);
      FT.open = [];
      FT.pos = {};
      FT.refit = true;
      FT.past = [];
      FT.next = [];
    } catch (e) {
      if (n !== FT.loadN || enemy !== FT.enemy) return;
      FT.error = String((e && e.message) || e);
    }
    if (n !== FT.loadN || enemy !== FT.enemy) return;
    if (FT.loading === p) {
      FT.loading = null;
      FT.loadingEnemy = "";
    }
    FT.loaded = true;
    ftRender();
  })();
  FT.loading = p;
  FT.loadingEnemy = enemy;
  return p.finally(() => {
    if (FT.loading === p) {
      FT.loading = null;
      FT.loadingEnemy = "";
    }
  });
}

async function ftLoadEnemies(force) {
  if (FT.enemies.length && !force) return;
  try {
    const r = await fetch("/api/behavior/enemies");
    if (!r.ok) return;
    const j = await r.json();
    if (j && Array.isArray(j.bases)) FT.bases = j.bases;
    if (j && Array.isArray(j.enemies) && j.enemies.length) {
      FT.enemies = j.enemies;
      if (FT.ui && !FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
    }
    if (FT.creating && FT.ui) ftDrawCreateModal();
  } catch {
  }
}

function ftLiveSignature(a) {
  if (!a) return "";
  const bv = a.brainVerb ? a.brainVerb.id + ":" + a.brainVerb.name : "";
  const av = a.actionVerb ? a.actionVerb.id + ":" + a.actionVerb.name : a.behaviour || "";
  const gs = Array.isArray(a.graphs)
    ? a.graphs.map(g => g.role + ":" + (g.modules || []).map(m => (m.active_nodes || []).map(n => n.node_index + "/" + n.state).join(",")).filter(Boolean).join(";")).join("|")
    : "";
  return a.key + "|" + bv + "|" + av + "|" + gs;
}

function ftGateChanged() {
  if (typeof window !== "undefined" && window.LONGSHOT_MOD === true) {
    FT.animGone = false;
    if (ftShown() && !FT.animTimer) ftAnimPoll();
  } else if (typeof window !== "undefined" && window.LONGSHOT_MOD === false) {
    FT.animGone = true;
  }
}

function ftSetLive(info) {
  const on = !!(info && info.live && (!info.warp || info.warp.ok !== false));
  FT.live = on;
  if (!on) {
    if (FT.animTimer) { clearTimeout(FT.animTimer); FT.animTimer = null; }
    if (FT.anim) {
      FT.anim = null;
      FT.liveSig = "";
      ftDrawBar();
      if (!FT.dragging) ftDrawCanvas();
      ftDrawSide();
    }
    return;
  }
  if (!FT.animGone && ftShown() && !FT.animTimer) ftAnimPoll();
}

async function ftAnimPoll() {
  FT.animTimer = null;
  if (typeof window !== "undefined" && typeof applyLongshotGate === "function" && window.LONGSHOT_MOD !== true) {
    if (window.LONGSHOT_MOD === false) FT.animGone = true;
    return;
  }
  if (typeof window !== "undefined" && window.RecolorStudio && !FT.live) return;
  if (FT.animGone || !ftShown() || typeof fetch !== "function") return;
  const trying = FT.try && (FT.try.state === "starting" || FT.try.state === "changing");
  if (trying) {
    if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 1000);
    return;
  }
  const pollEnemy = FT.enemy;
  try {
    const r = await ftLiveCall("/api/recolor/game", { op: "nearby" }, true);
    if (FT.enemy !== pollEnemy) {
      if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 500);
      return;
    }
    if (!r) {
      if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 500);
      return;
    }
    if (r.status === 404) {
      FT.animGone = true;
      return;
    }
    if (r.status === 409 && typeof window !== "undefined" && window.RecolorStudio) {
      FT.live = false;
      return;
    }
    if (r.ok) {
      const j = await r.json();
      if (FT.enemy !== pollEnemy) {
        if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 500);
        return;
      }
      const actors = j && Array.isArray(j.actors) ? j.actors : [];
      const nextNearby = ftExtractNearbyEnemies(actors);
      const nearbyChanged = nextNearby.map(e => e.enemy).join(",") !== FT.nearbyEnemies.map(e => e.enemy).join(",");
      FT.nearbyEnemies = nextNearby;
      const hit = actors.find(a => a && (a.name === FT.enemy || a.file === FT.enemy || a.type === FT.enemy));
      if (hit) {
        const prev = FT.anim;
        const hitKey = hit.id || hit.key || "";
        const behaviour = typeof hit.behaviour === "string" ? hit.behaviour : (typeof hit.behavior === "string" ? hit.behavior : "");
        const next = {
          key: hitKey,
          behaviour,
          frame: typeof hit.anim_frame === "number" ? hit.anim_frame : (typeof hit.animFrame === "number" ? hit.animFrame : null),
          frozen: prev && prev.key === hitKey ? prev.frozen : false,
          brainVerb: prev && prev.key === hitKey ? prev.brainVerb : null,
          actionVerb: prev && prev.key === hitKey ? prev.actionVerb : null,
          animations: prev && prev.key === hitKey ? prev.animations : null,
          graphs: prev && prev.key === hitKey ? prev.graphs : null
        };
        if (!FT.aiGone && hitKey) {
          try {
            const ar = await ftLiveCall("/api/behavior/live", { op: "ai", key: hitKey }, true);
            if (FT.enemy !== pollEnemy) {
              if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 500);
              return;
            }
            if (!ar) {
            } else if (ar.status === 404 || ar.status === 501) {
              FT.aiGone = true;
            } else if (ar.ok) {
              const aj = await ar.json();
              if (FT.enemy !== pollEnemy) {
                if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, 500);
                return;
              }
              if (aj && typeof aj === "object") {
                next.brainVerb = aj.brain_verb || null;
                next.actionVerb = aj.action_verb || null;
                next.animations = Array.isArray(aj.animations) ? aj.animations : null;
                next.graphs = Array.isArray(aj.graphs) ? aj.graphs : null;
                const clip = ftPrimaryAnim(next);
                if (clip && typeof clip.frame === "number") next.frame = clip.frame;
                if (next.actionVerb && next.actionVerb.name) next.behaviour = next.actionVerb.name;
              }
            }
          } catch {
          }
        }
        FT.anim = next;
        if (FT.pickerOpen || ftBarHasFocus()) {
          if (FT.ui && FT.ui.livePill) {
            const info = ftLivePillInfo(next);
            FT.ui.livePill.textContent = info.label;
            FT.ui.livePill.title = info.title;
          }
        } else {
          ftDrawBar();
        }
        const sig = ftLiveSignature(next);
        if (sig !== FT.liveSig && !FT.dragging) {
          FT.liveSig = sig;
          ftDrawCanvas();
        }
        if (!prev) ftDrawSide();
      } else if (FT.anim) {
        FT.anim = null;
        FT.liveSig = "";
        if (!FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
        if (!FT.dragging) ftDrawCanvas();
        ftDrawSide();
      } else if (nearbyChanged) {
        if (!FT.pickerOpen && !ftBarHasFocus()) ftDrawBar();
      }
    }
  } catch {
  }
  if (typeof setTimeout === "function") FT.animTimer = setTimeout(ftAnimPoll, FT.anim && !FT.aiGone ? 500 : 1000);
}

function ftLiveCall(url, body, isPoll) {
  if (!isPoll) FT.liveCmds = (FT.liveCmds || 0) + 1;
  const run = () => {
    if (isPoll && FT.liveCmds > 0) return Promise.resolve(null);
    return fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  };
  const p = (FT.liveQueue || Promise.resolve()).then(run, run);
  FT.liveQueue = p.then(() => {}, () => {});
  if (!isPoll) return p.finally(() => { FT.liveCmds = Math.max(0, (FT.liveCmds || 1) - 1); });
  return p;
}

async function ftToggleFreeze() {
  if (!FT.anim || !FT.anim.key) return;
  const on = !FT.anim.frozen;
  const url = FT.aiGone ? "/api/recolor/game" : "/api/behavior/live";
  try {
    const r = await ftLiveCall(url, { op: "freeze", key: FT.anim.key, on }, false);
    if (r && r.ok) {
      FT.anim.frozen = on;
      ftDrawBar();
    }
  } catch {
  }
}

async function ftStepFrames(frames) {
  if (!FT.anim || !FT.anim.key || FT.aiGone) return;
  try {
    const r = await ftLiveCall("/api/behavior/live", { op: "step", key: FT.anim.key, frames }, false);
    if (!r) return;
    if (r.status === 501) {
      FT.tell = "Frame stepping is not supported by the running Longshot build.";
      ftDrawNotes();
      return;
    }
    if (r.ok) {
      FT.anim.frozen = true;
      if (FT.animTimer) clearTimeout(FT.animTimer);
      FT.animTimer = null;
      await ftAnimPoll();
    }
  } catch {
  }
}

async function ftInvokeVerb(verb, title) {
  if (!FT.anim || !FT.anim.key || FT.aiGone) return;
  try {
    const r = await ftLiveCall("/api/behavior/live", { op: "invoke_verb", key: FT.anim.key, verb }, false);
    if (!r) return;
    if (r.status === 501) {
      FT.tell = "Playing action verbs is not supported by the running Longshot build.";
      ftDrawNotes();
      return;
    }
    if (r.ok) {
      FT.tell = "Triggered “" + (title || "Action") + "” (verb " + verb + ") in game.";
      ftDrawNotes();
      if (FT.animTimer) clearTimeout(FT.animTimer);
      FT.animTimer = null;
      await ftAnimPoll();
    } else {
      let err = "verb " + verb + " was refused (" + r.status + ")";
      try { const j = await r.json(); if (j && j.error) err = j.error; } catch {}
      FT.tell = "Could not play “" + (title || "Action") + "”: " + err;
      ftDrawNotes();
    }
  } catch {
  }
}

function ftOpen() {
  ftBuild();
  ftLoadEnemies();
  if (typeof window !== "undefined" && window.RecolorStudio && window.RecolorStudio.pollLive) window.RecolorStudio.pollLive();
  if (!FT.tryTimer) ftTryPoll();
  if (!FT.animTimer) ftAnimPoll();
  if (!FT.loaded) {
    if (!FT.loading || FT.loadingEnemy !== FT.enemy) ftLoad();
    ftRender();
    return FT.loading;
  }
  ftRender();
  return Promise.resolve();
}

function ftApplyHash(params) {
  const p = params instanceof URLSearchParams ? params : new URLSearchParams(String(params || ""));
  const enemy = p.get("enemy") || "";
  if (enemy && enemy !== FT.enemy) {
    if (!ftConfirmDiscard()) {
      ftSync(false);
      return Promise.resolve();
    }
    ftResetForEnemy(enemy);
  }
  const level = p.get("level") || "";
  if (level !== FT.level) ftFresh();
  FT.level = level;
  FT.card = p.get("card") || "";
  FT.untested = p.get("untested") === "1";
  return ftOpen();
}

if (typeof window !== "undefined") {
  window.FightStudio = { open: ftOpen, applyHash: ftApplyHash, getHashParams: ftHashParams, setLive: ftSetLive };
  window.BehaviorStudio = window.FightStudio;
}
