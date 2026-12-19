"use strict";
const FT = { enemy: "Enemy_C_MoblinClub", view: null, recipe: null, saved: null, open: [], past: [], next: [], want: null, busy: false, msg: null, tell: "", adding: null, untested: false, error: "", level: "", card: "", zoom: 1, fit: true, refit: true, pos: {}, loaded: false, loading: null, ui: null, try: null, tryGone: false, tryAsk: false, tryTimer: null, tryN: 0 };
const FT_TRY_LINE = { done: "ft-ok", starting: "", changing: "", open: "", restart: "ft-note", failed: "ft-bad", other: "ft-note" };
const FT_TRY_OFF = ["starting", "changing", "off", "other"];
const FT_SVG = "http://www.w3.org/2000/svg";
const FT_BOX = { w: 210, gap: 80, row: 26, left: 30, top: 30, line: 18, chars: 26, head: 22, exit: 24, open: 32, pad: 10, band: 70 };
const FT_AGAIN = "↻ Again and again, until he loses Link";
const FT_OV = { appears: [30, 0], waiting: [320, 0], fight: [790, 0], hit: [30, 1], stunned: [320, 1], dying: [610, 1] };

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

function ftTags(c) {
  const t = [];
  if (c.no_name) t.push("no name yet");
  if (c.card) t.push("added");
  if (c.fixed) t.push("locked");
  if (c.linked === false) t.push("does not run");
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

function ftExits(lv, c) {
  const xs = (c.exits || []).map(e => {
    if (ftIsOpen(FT.open, lv.id, c.id, e.name)) return { ...e, to: null, cut: true };
    if (e.open && !e.to && e.edge && e.edge.exit === "+") return { ...e, label: "empty", empty: true };
    return e;
  });
  if (c.add_exit && FT.recipe) xs.push({ name: "+", label: "+ one more", to: null, more: true, edge: c.add_exit, locked: null });
  return xs;
}

function ftNodes(lv) {
  const s = lv.start || {};
  const start = { id: "start", kind: "start", title: s.label || "Start", says: lv.id === "fight" ? "When he notices Link" : "", fields: [], linked: true, start: s, exits: [{ name: "", label: "", to: s.to, open: !!s.open, locked: s.locked, edge: s.edge }] };
  const out = [{ ...start, exits: ftExits(lv, start) }];
  for (const c of lv.cards || []) out.push({ ...c, exits: ftExits(lv, c) });
  out.push({ id: "end", kind: "end", title: "End", says: lv.id === "fight" ? "Back to Start, so long as he notices Link" : "", fields: [], exits: [], linked: true });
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
  return ftHeadH(s) + ftSaysH(s) + (s.open ? FT_BOX.line * ftLines(FT_AGAIN, FT_BOX.chars) + 6 + FT_BOX.open : 0) + FT_BOX.pad;
}

function ftOvLayout(o) {
  const B = FT_BOX, sts = o.states || [], ars = o.arrows || [];
  const h0 = Math.max(0, ...sts.filter(s => FT_OV[s.id] && !FT_OV[s.id][1]).map(ftStH));
  const rows = [B.top, B.top + h0 + 110], box = new Map();
  let more = 3;
  for (const s of sts) {
    const at = FT_OV[s.id] || [B.left + 290 * more++, 1];
    box.set(s.id, { x: at[0], y: rows[at[1]], w: B.w, h: ftStH(s), node: s });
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
  const low = [...box.values()].some(r => r.y === rows[1]);
  return { box, lines, strip: low ? rows[1] - 30 : null, w: w + B.left, h: h + B.top };
}

function ftCurve(a, b) {
  const d = Math.max(40, Math.abs(b[0] - a[0]) / 2);
  return "M" + a[0] + "," + a[1] + " C" + (a[0] + d) + "," + a[1] + " " + (b[0] - d) + "," + b[1] + " " + b[0] + "," + b[1];
}

function ftHashParams() {
  const p = new URLSearchParams();
  const lv = ftLevel();
  if (ftOverview()) p.set("level", "overview");
  else if (FT.level || lv) p.set("level", FT.level || lv.id);
  if (FT.card) p.set("card", FT.card);
  if (FT.untested) p.set("untested", "1");
  return p.toString();
}

function ftSync(push) {
  if (typeof window === "undefined" || !window.DevTools || !window.DevTools.syncHash) return;
  if (window.DevTools.currentTab() === "actor_mod" && window.DevTools.currentSub() === "fight") window.DevTools.syncHash(!!push);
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
  ftRender();
  ftSync(push);
}

function ftDirty() {
  return !!FT.recipe && (!!FT.want || FT.open.length > 0 || ftKey(FT.recipe) !== ftKey(FT.saved));
}

function ftShown() {
  const d = typeof window !== "undefined" && window.DevTools;
  return !!FT.ui && !!d && d.currentTab() === "actor_mod" && d.currentSub() === "fight";
}

function ftTyping(n) {
  return !!n && (/^(INPUT|SELECT|TEXTAREA)$/.test(String(n.tagName || "")) || !!n.isContentEditable);
}

function ftKeys(e) {
  if (!ftShown()) return;
  const typing = ftTyping(e.target) || ftTyping(document.activeElement);
  if (e.key === "Escape" && !typing) {
    if (FT.adding) { FT.adding = null; ftRender(); } else if (FT.card) ftGo(FT.level, "", true);
    return;
  }
  if (typing || !(e.ctrlKey || e.metaKey)) return;
  const k = String(e.key).toLowerCase();
  if (k === "z" && !e.shiftKey) { e.preventDefault(); ftUndo(); }
  else if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); ftRedo(); }
}

function ftBuild() {
  if (FT.ui) return FT.ui;
  const root = document.getElementById("ft-root");
  if (!root) return null;
  const ui = { root, bar: ftEl("div", "ft-bar"), notes: ftEl("div", "ft-notes"), stage: ftEl("div", "ft-stage"), sizer: ftEl("div", "ft-sizer"), canvas: ftEl("div", "ft-canvas"), side: ftEl("aside", "ft-side"), svg: null, wires: [] };
  const mid = ftEl("div", "ft-mid");
  ui.sizer.append(ui.canvas);
  ui.stage.append(ui.sizer);
  mid.append(ui.stage, ui.side, ui.notes);
  root.replaceChildren(ui.bar, mid);
  root.tabIndex = -1;
  addEventListener("keydown", ftKeys);
  ui.stage.addEventListener("wheel", e => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    ftZoom(FT.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
  }, { passive: false });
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
  const mv = m => {
    if (Math.abs(m.clientX - x0) + Math.abs(m.clientY - y0) > 4) moved = true;
    move(m, m.clientX - x0, m.clientY - y0);
  };
  const up = m => {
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
  const l0 = ui.stage.scrollLeft, t0 = ui.stage.scrollTop;
  ftDrag(e, (m, dx, dy) => { ui.stage.scrollLeft = l0 - dx; ui.stage.scrollTop = t0 - dy; }, (m, moved) => {
    if (moved) return;
    if (t && t.ftEdge) ftUnlink(t.ftEdge.level, t.ftEdge.from, t.ftEdge.exit);
    else if (FT.card) ftGo(FT.level, "", true);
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
  if (!FT.recipe) return "There is no fight to save.";
  if (FT.busy || FT.want) return "Checking your last change…";
  const o = FT.open[0];
  if (o) return o.label ? "Link the exit “" + o.label + "” of “" + o.title + "” before you save." : "Link “" + o.title + "” before you save.";
  if (FT.view && FT.view.refusal) return "This fight is refused, so it cannot be saved: " + (FT.view.refusal.text || FT.view.refusal.kind || "");
  return "";
}

function ftButton(text, title, off, fn) {
  const b = ftEl("button", "", text);
  if (title) b.title = title;
  b.disabled = !!off;
  b.addEventListener("click", fn);
  return b;
}

function ftDrawBar() {
  const ui = FT.ui, lv = ftLevel(), ov = ftOverview(), all = FT.view && FT.view.overview;
  ui.bar.replaceChildren();
  ui.bar.append(ftEl("b", "ft-who", (FT.view && FT.view.enemy_name) || ""));
  const crumb = ftEl("nav", "ft-crumb"), here = ov ? "overview" : lv && lv.id;
  (all ? [{ id: "overview", title: all.title || "Overview" }] : []).concat(ftLevels()).forEach((s, i) => {
    const b = ftEl("button", s.id === here ? "on" : "", s.title);
    b.addEventListener("click", () => ftGo(s.id, "", true));
    crumb.append(...(i ? [ftEl("span", "soft", " › ")] : []), b);
  });
  ui.bar.append(crumb);
  if (!lv && !ov) return;
  const fixed = ov ? "The overview's states and arrows are fixed" : "";
  if (!FT.recipe) ui.bar.append(ftEl("span", "ft-sp"));
  else {
    const why = ftBlock(), st = ftEl("span", "ft-state soft", why || "Your changes are not saved yet.");
    st.title = st.textContent;
    ui.bar.append(st);
    ui.bar.append(
      ftButton("Add card", fixed || "Add a card to this level", !!ov, () => { if (lv) { FT.adding = { level: lv.id }; ftRender(); } }),
      ftButton("Undo", "Undo (Ctrl+Z)", !FT.past.length && !FT.want, ftUndo),
      ftButton("Redo", "Redo (Ctrl+Y)", !FT.next.length || !!FT.want, ftRedo),
      ftButton("Back to the saved fight", "Drop every change since the last save", !ftDirty(), ftBack),
      ftButton("Tidy up", fixed || "Lay out this level again, also the cards you moved", !!ov, () => { if (lv) ftTidy(lv.id); })
    );
    const save = ftButton("Save", why || "Save this fight for the next build", !!why, ftSave);
    save.className = "ft-save";
    ui.bar.append(save);
    if (FT.try) {
      const off = ftTryBlock();
      ui.bar.append(ftButton("Try in game", off || "Save this fight and try it in the game", !!off, () => ftTry(false)));
    }
  }
  const out = ftEl("button", "", "−"), inn = ftEl("button", "", "+"), fit = ftEl("button", FT.fit ? "on" : "", "Fit");
  out.title = "Zoom out (or Ctrl + mouse wheel)";
  inn.title = "Zoom in (or Ctrl + mouse wheel)";
  fit.title = "Fit the whole level in view";
  out.addEventListener("click", () => ftZoom(FT.zoom / 1.2));
  inn.addEventListener("click", () => ftZoom(FT.zoom * 1.2));
  fit.addEventListener("click", () => { FT.fit = true; FT.refit = true; ftDrawCanvas(); ftDrawBar(); });
  ui.bar.append(ftEl("span", "soft", "Zoom " + Math.round(FT.zoom * 100) + "%"), out, inn, fit);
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
    if (t.restart) d.append(ftButton("Restart game", off || "Save this fight and start the game again with it", !!off, () => ftTry(true)));
    ui.notes.append(d);
  }
  if (FT.tell) ui.notes.append(ftEl("div", "ft-note", FT.tell));
  if (FT.error) ui.notes.append(ftEl("div", "ft-bad", "The fight could not be read: " + FT.error));
  if (v.refusal) ui.notes.append(ftSaid("", v.refusal, null, FT.recipe));
  if (v.swing_error) ui.notes.append(ftEl("div", "ft-bad", "The inside of his swing could not be shown: " + v.swing_error));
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

function ftCardEl(lv, c, r) {
  const d = ftEl("div", "ft-card " + ftKind(c.kind) + (FT.card === c.id ? " ft-on" : "") + (c.linked === false ? " ft-loose" : ""));
  d.dataset.id = c.id;
  Object.assign(d.style, { left: r.x + "px", top: r.y + "px", width: r.w + "px", height: r.h + "px" });
  const head = ftEl("div", "ft-head");
  head.style.height = ftHeadH(c) + "px";
  head.append(ftEl("div", "ft-title", c.title));
  head.addEventListener("pointerdown", ev => ftHeadDrag(ev, lv, c, d));
  if (ftCanRemove(lv, c)) {
    const x = ftButton("×", "Take this card out", false, ev => { ev.stopPropagation(); ftRemove(lv.id, c.id); });
    x.className = "ft-del";
    head.append(x);
  }
  const tags = ftTags(c);
  if (tags.length) {
    const t = ftEl("div", "ft-tags");
    for (const x of tags) t.append(ftEl("span", "ft-tag", x));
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
    if (e.edge && FT.recipe) {
      pin.title = "Drag to a card to link this exit";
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

function ftStateEl(s, r) {
  const d = ftEl("div", "ft-card ft-still " + ftKind(s.kind) + (FT.card === s.id ? " ft-on" : ""));
  d.dataset.id = s.id;
  Object.assign(d.style, { left: r.x + "px", top: r.y + "px", width: r.w + "px", height: r.h + "px" });
  const head = ftEl("div", "ft-head");
  head.style.height = ftHeadH(s) + "px";
  head.append(ftEl("div", "ft-title", s.title));
  d.append(head);
  if (s.says) {
    const p = ftEl("div", "ft-says", s.says);
    p.style.height = ftSaysH(s) + "px";
    d.append(p);
  }
  if (s.open) {
    const to = ftLevels().find(l => l.id === s.open);
    const b = ftEl("button", "ft-openbtn", "Open the " + (to ? to.title : s.open).toLowerCase() + " ›");
    b.disabled = !to;
    b.addEventListener("click", e => { e.stopPropagation(); ftGo(s.open, "", true); });
    d.append(ftEl("div", "ft-again", FT_AGAIN), b);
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
    const t = ftEl("div", "ft-band", "From any state, when something hits him:");
    Object.assign(t.style, { left: FT_BOX.left + "px", top: lay.strip + "px" });
    ui.canvas.append(t);
  }
  for (const r of lay.box.values()) ui.canvas.append(ftStateEl(r.node, r));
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
  for (const e of lay.edges) {
    const p = document.createElementNS(FT_SVG, "path");
    p.setAttribute("d", ftCurve(e.a, e.b));
    p.setAttribute("class", "ft-wire" + (FT.card && (e.from === FT.card || e.to === FT.card) ? " ft-on" : ""));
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
  if (lay.band !== null) {
    const t = ftEl("div", "ft-band", "Nothing leads to these cards, so they do not run:");
    Object.assign(t.style, { left: FT_BOX.left + "px", top: (lay.band - 30) + "px" });
    ui.canvas.append(t);
  }
  for (const r of lay.box.values()) ui.canvas.append(ftCardEl(lv, r.node, r));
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

function ftInput(v, choices, done) {
  let el;
  if (choices && choices.length) {
    el = ftEl("select", "ft-input");
    choices.forEach((c, i) => { const o = ftEl("option", "", ftNum(c)); o.value = String(i); el.append(o); });
    el.value = String(choices.findIndex(c => c === v));
    el.addEventListener("change", () => { const c = choices[Number(el.value)]; if (c !== undefined) done(c); });
    return el;
  }
  el = ftEl("input", "ft-input");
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
  const edit = !f.read_only && !f.fixed && f.set && FT.recipe;
  const value = edit ? ftInput(f.value, f.choices, x => ftSetField(f, x)) : ftNum(f.value);
  s.append(ftRow(f.name + (f.unit ? " (" + f.unit + ")" : ""), value, f.not_tried ? [ftUntried()] : []));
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
  for (const t of ftTags(c)) head.append(ftEl("span", "ft-tag", t));
  s.append(head);
  if (c.says) s.append(ftEl("div", "soft", c.says));
  if (c.linked === false) s.append(ftEl("div", "ft-why", "Nothing leads to this card, so it does not run."));
  if (c.open) {
    const to = ftLevels().find(l => l.id === c.open);
    if (to) {
      const b = ftEl("button", "ft-go", "Open: " + to.title);
      b.addEventListener("click", () => ftGo(c.open, "", true));
      s.append(b);
    }
  }
  if (c.fields && c.fields.length) {
    s.append(ftEl("h4", "", "Values"));
    for (const f of c.fields) s.append(ftField(f));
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
  if (ftCanRemove(lv, c)) s.append(ftEl("h4", "", "Can it be taken out?"), ftButton("Take it out", "", false, () => ftRemove(lv.id, c.id)));
  else if (c.remove) s.append(ftEl("h4", "", "Can it be taken out?"), ftEl("div", "ft-why", "No. " + (c.remove.reason || "")));
  const rows = [];
  if (c.game_name) rows.push(["Game's name", c.game_name]);
  if (c.node) rows.push(["Node", ftNode(c.node)]);
  if (c.nodes && c.nodes.length) rows.push(["Node numbers", c.nodes.join(", ")]);
  if (c.card) rows.push(["Made from", c.card]);
  for (const e of c.exits || []) if (e.edge) rows.push(["Exit " + (e.label || "next"), e.edge.from ? e.edge.from : ftNode(e.edge.node) + " " + (e.edge.exit || "")]);
  for (const f of c.fields || []) if (f.set) rows.push([f.name + " is", ftNode(f.set.node) + " " + (f.set.value || "")]);
  if (rows.length) s.append(ftFold("What the game runs here", rows));
}

function ftOvValue(s, x) {
  const unit = !x.unit ? "" : x.unit.startsWith("°") ? x.unit : " " + x.unit;
  const edit = x.set && !x.read_only && FT.recipe;
  const value = edit ? ftInput(x.value, x.choices, y => ftSetData(x, y)) : ftNum(x.value) + unit;
  s.append(ftRow(x.name + (edit && x.unit ? " (" + x.unit + ")" : ""), value, x.not_tried ? [ftUntried()] : []));
  if (x.changed) s.append(ftEl("div", "ft-why", "The game's own: " + ftNum(x.base) + unit));
  if (x.read_only) s.append(ftEl("div", "ft-why", "Read only: " + x.read_only));
}

function ftOvPick(o) {
  return (o.states || []).find(x => x.id === FT.card) || (o.arrows || []).find(x => x.id === FT.card && x.title) || null;
}

function ftSideOverview(s, o) {
  const x = ftOvPick(o);
  if (!x) {
    s.append(ftEl("h2", "", (FT.view && FT.view.enemy_name) || ""));
    s.append(ftEl("div", "soft", "His whole life on one page. Click an arrow's name to change what causes it. Click a state for its values. Open the Fight state to change what he does."));
    return;
  }
  s.append(ftEl("h2", "", x.title));
  if (x.says) s.append(ftEl("div", "soft", x.says));
  const to = x.open && ftLevels().find(l => l.id === x.open);
  if (to) s.append(ftButton("Open the " + to.title.toLowerCase(), "", false, () => ftGo(x.open, "", true)));
  if ((x.values || []).length) s.append(ftEl("h4", "", "Values"));
  for (const v of x.values || []) ftOvValue(s, v);
  if ((x.read_only || []).length) s.append(ftEl("h4", "", "Read only"));
  for (const r of x.read_only || []) s.append(ftRow(r.name, r.text));
  const rows = (x.values || []).filter(v => v.set).map(v => [v.name, v.set.file + " " + (v.set.paths || []).join(", ")]);
  if (rows.length) s.append(ftFold("Where these live in the game's files", rows));
}

function ftSideEnemy(s, lv) {
  const v = FT.view || {};
  s.append(ftEl("h2", "", v.enemy_name || ""));
  s.append(ftEl("div", "soft", "Click a card to see its values."));
  if (v.overview) s.append(ftEl("div", "ft-why", "What he notices, his life and what stuns him are on the Overview."));
  if (lv && lv.graph) s.append(ftFold("Where this level lives in the game's files", [["This level's graph", lv.graph]]));
  const fold = (lv && lv.folded) || [];
  if (fold.length) {
    const d = ftEl("details", "ft-fold");
    d.append(ftEl("summary", "", "Parts of this level not drawn as cards (" + fold.length + ")"));
    for (const f of fold) {
      const r = ftRow(f.name, f.count > 1 ? f.count + " nodes" : "1 node", f.no_name ? [ftEl("span", "ft-tag", "no name yet")] : []);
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
  s.append(ftEl("h2", "", "Add a card"));
  const from = lv && a.card !== undefined ? ftNodes(lv).find(n => n.id === a.card) : null;
  const e = from && from.exits.find(x => x.name === a.exit);
  if (from && e) s.append(ftEl("div", "soft", "It comes after " + (e.label ? "“" + e.label + "” of " : "") + "“" + from.title + "”."));
  const list = ftAddable();
  if (!list.length) s.append(ftEl("div", "ft-why", "No card can be added yet: none has been tried in the game."));
  for (const c of list) {
    const b = ftEl("button", "ft-addcard");
    const top = ftEl("div", "ft-addname");
    top.append(ftEl("b", "", c.name));
    if (c.tested === false) top.append(ftUntried("not tried in the game"));
    b.append(top);
    if (c.says) b.append(ftEl("div", "ft-why", c.says));
    if (!c.usable) b.append(ftEl("div", "ft-why", c.reason || ""));
    b.disabled = !c.usable;
    b.addEventListener("click", () => ftAddCard(a, c));
    s.append(b);
  }
  s.append(ftButton("Cancel", "", false, () => { FT.adding = null; ftRender(); }));
}

function ftDrawSide() {
  const ui = FT.ui, lv = ftLevel(), ov = ftOverview(), s = ui.side, v = FT.view || {};
  s.replaceChildren();
  const c = lv && FT.card ? ftNodes(lv).find(n => n.id === FT.card && n.id !== "end") : null;
  if (FT.adding && FT.recipe && lv) ftSideAdd(s);
  else if (ov) ftSideOverview(s, ov);
  else if (c) ftSideCard(s, c, lv);
  else if (FT.view) ftSideEnemy(s, lv);
  const ch = v.changes || [];
  s.append(ftEl("h4", "", "Changes from the game's own (" + ch.length + ")"));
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
  return ftEdit(s => { ftPutLink(s.recipe.changes, ch); return ftShut(s, level, card, exit); });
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
  for (const x of recipe.changes || []) if (x.op === "add") taken.add(x.id);
  for (const l of ftLevels()) for (const c of l.cards || []) taken.add(c.id);
  if (!taken.has(base)) return base;
  let n = 2;
  while (taken.has(base + n)) n++;
  return base + n;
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

function ftSetField(f, shown) {
  const to = ftStore(shown, f.scale), k = f.set;
  return ftEdit(s => {
    ftPut(s.recipe.changes, { op: "set", in: k.in, node: k.node, value: k.value, to }, x => x.op === "set" && x.in === k.in && x.value === k.value && ftKey(x.node) === ftKey(k.node));
    return s;
  });
}

function ftSetData(x, shown) {
  if (typeof x.scale === "number" && x.scale < 0 && typeof shown === "number" && shown < 0) {
    FT.msg = { bad: true, lead: "That change was taken back", error: "“" + x.name + "” is a distance below him, 0 or more." };
    FT.tell = "";
    ftRender();
    return Promise.resolve();
  }
  const to = ftStore(shown, x.scale), k = x.set, back = ftKey(shown) === ftKey(x.base);
  const mine = y => y.op === "data" && y.file === k.file && k.paths.includes(y.path) && (y.mode || "set") === "set";
  return ftEdit(s => {
    if (back) s.recipe.changes = s.recipe.changes.filter(y => !mine(y));
    else for (const path of k.paths) ftPut(s.recipe.changes, { op: "data", file: k.file, path, to }, y => mine(y) && y.path === path);
    return s;
  });
}

function ftMove(level, card, at) {
  return ftLocal(s => { const L = s.recipe.layout = s.recipe.layout || {}; (L[level] = L[level] || {})[card] = at; return s; });
}

function ftPush() {
  FT.past.push({ recipe: FT.recipe, view: FT.view, open: FT.open });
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

function ftEdit(f) {
  if (!FT.recipe) return Promise.resolve();
  const base = FT.want || { recipe: FT.recipe, open: FT.open };
  const s = f({ recipe: ftCopy(base.recipe), open: ftCopy(base.open), fills: ftCopy(base.fills) || [] });
  FT.msg = null;
  FT.tell = "";
  FT.adding = null;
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

async function ftPost(url, recipe, more) {
  try {
    const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ recipe, ...more }) });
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
  const a = await ftPost("/api/fight/check", w.recipe);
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
  FT.view = st.view;
  FT.open = st.open;
  FT.msg = null;
  FT.tell = "";
  FT.adding = null;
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
  FT.next.push({ recipe: FT.recipe, view: FT.view, open: FT.open });
  ftSet(p);
}

function ftRedo() {
  if (FT.want) return;
  const n = FT.next.pop();
  if (!n) return;
  FT.past.push({ recipe: FT.recipe, view: FT.view, open: FT.open });
  ftSet(n);
}

function ftBack() {
  return ftEdit(() => ({ recipe: ftCopy(FT.saved), open: [] }));
}

function ftSave() {
  return ftBlock() ? undefined : ftSend("/api/fight/save", "Not saved");
}

function ftTry(restart) {
  return !FT.try || (restart ? ftFault() : ftTryBlock()) ? undefined : ftSend("/api/fight/try", "Not tried", { restart });
}

async function ftSend(url, lead, more) {
  const rec = FT.recipe;
  FT.busy = true;
  ftDrawBar();
  const a = await ftPost(url, rec, more);
  FT.busy = false;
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
    const r = await fetch("/api/fight/try");
    if (r.status === 404) {
      FT.tryGone = true;
      FT.try = null;
      return ftDrawBar();
    }
    const j = await r.json(), t = FT.try;
    if (n === FT.tryN && j && typeof j.state === "string" && (!t || t.state !== j.state || t.text !== j.text || t.restart !== j.restart)) {
      FT.try = j;
      ftDrawBar();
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
  FT.error = "";
  try {
    const r = await fetch("/api/fight/view?enemy=" + encodeURIComponent(FT.enemy));
    let j = null;
    try { j = await r.json(); } catch { j = null; }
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
    FT.error = String((e && e.message) || e);
  }
  FT.loaded = true;
  ftRender();
}

function ftOpen() {
  ftBuild();
  if (!FT.tryTimer) ftTryPoll();
  if (!FT.loaded) {
    if (!FT.loading) FT.loading = ftLoad().finally(() => { FT.loading = null; });
    ftRender();
    return FT.loading;
  }
  ftRender();
  return Promise.resolve();
}

function ftApplyHash(params) {
  const p = params instanceof URLSearchParams ? params : new URLSearchParams(String(params || ""));
  const level = p.get("level") || "";
  if (level !== FT.level) ftFresh();
  FT.level = level;
  FT.card = p.get("card") || "";
  FT.untested = p.get("untested") === "1";
  return ftOpen();
}

if (typeof window !== "undefined") {
  window.FightStudio = { open: ftOpen, applyHash: ftApplyHash, getHashParams: ftHashParams };
}
