"use strict";
const EM_COLOUR = { vanilla: "#ff9db0", special: "#ffd800", hand: "#3cff9a", generated: "#3fd0ff", fill: "#d17bff", preview: "#5eead4" };
const EM_SPARE = ["#6ee7ff", "#ff7b72", "#ffffff"];
const EM_GUARD = "#ff9f1a", EM_LIGHT = "#ff4df0";
const EM = { open: false, helpOpen: false, name: "", placementsFor: "", loadingFor: "", loadPromise: null, baseRows: [], fill: "", fillRows: [], fills: [], fillsLoaded: false, fillsWhy: "", previewRows: [], previewDrop: new Set(), rows: [], seq: 0, off: new Set(), guards: true, altShow: true, why: "", hover: null, kinds: [], loads: {}, max: 0, kwhy: "", sel: new Set(), hi: "", allOpen: false, sort: "name", dir: 1, gates: [], gshow: true, gsel: "", gwhy: "", said: null, busy: false, target: "", goal: null, goalFor: "" };
function emSyncRows() { EM.rows = EM.baseRows.filter(r => !EM.previewDrop.has(r.id)).concat(EM.fillRows, EM.previewRows); }
const EM_GATE = "#c58bff", EM_HELD = "#8a8f99";
const EM_COLS = [
  ["name", "Kind"], ["type", "Type"], ["size", "Size r x h"], ["hp", "HP"], ["rank", "Rank"], ["count", "On map"],
];
const emLoads = k => EM.loads[k] || [k];
const emSortVal = (k, c, key) => {
  if (key === "name") return (k.name || k.kind).toLowerCase();
  if (key === "type") return k.type || "";
  if (key === "size") return k.radius == null ? null : k.radius * 1000 + (k.height || 0);
  if (key === "count") return c;
  return k[key] == null ? null : k[key];
};
function emSorted(list, counts) {
  const key = EM.sort, dir = EM.dir;
  return [...list].sort((a, b) => {
    const x = emSortVal(a, counts.get(a.kind) || 0, key), y = emSortVal(b, counts.get(b.kind) || 0, key);
    if (x === y) return a.kind < b.kind ? -1 : 1;
    if (x === null) return 1;
    if (y === null) return -1;
    return (x < y ? -1 : 1) * dir;
  });
}
const emFix = v => v == null ? "?" : String(+v.toFixed(2));

async function emLoadKinds() {
  try {
    const j = await get("/api/enemies/kinds");
    EM.kinds = Array.isArray(j.kinds) ? j.kinds : []; EM.loads = j.loads || {}; EM.max = j.max_kinds || 0; EM.kwhy = "";
  } catch (e) {
    EM.kinds = []; EM.kwhy = `Enemy kinds can't be read: ${e.message}`;
  }
  emShow(); if (S.look.boxes) rebuild();
}

function emPick1(k, ev) {
  if (ev.ctrlKey || ev.metaKey) { if (EM.sel.has(k)) EM.sel.delete(k); else EM.sel.add(k); }
  else EM.sel = new Set([k]);
  emShow();
}

function emLight(k) {
  EM.hi = EM.hi === k ? "" : k;
  emShow(); touch();
}

function emRow(k, counts, onMap) {
  const tr = el("tr", { className: (EM.sel.has(k.kind) ? "sel" : "") + (onMap && EM.hi === k.kind ? " hi" : "") });
  const n = counts.get(k.kind) || 0;
  const bar = k.rank == null ? el("span", { className: "soft", textContent: "-" })
    : el("span", { className: "bar", title: `rank ${k.rank} of 10` }, el("span", { style: `width:${Math.min(10, k.rank) * 10}%` }));
  tr.append(
    el("td", { title: k.kind }, el("div", { textContent: k.name || k.kind }), el("div", { className: "soft kid", textContent: k.kind })),
    el("td", {}, el("span", { className: "pill " + (k.type || ""), textContent: k.type || "?" })),
    el("td", { textContent: `${emFix(k.radius)} x ${emFix(k.height)}` }),
    el("td", { textContent: k.hp == null ? "?" : String(k.hp) }),
    el("td", {}, bar),
    el("td", { textContent: String(n) }),
  );
  if (onMap) {
    const b = el("button", { className: "em-place", textContent: "Place", title: "Place this kind (Ctrl+click adds kinds)" });
    b.addEventListener("click", ev => { ev.stopPropagation(); emPick1(k.kind, ev); });
    const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
    const db = dt && typeof dt.navLink === "function"
      ? dt.navLink("Data", "dt-btn", dt.hrefData("kinds", k.kind, { exact: true }), () => dt.openData("kinds", k.kind, { exact: true }), "Open this enemy kind in Data (Ctrl+click for new tab)")
      : null;
    if (db) db.style.marginLeft = "4px";
    tr.append(el("td", {}, b, db));
    tr.title = EM.hi === k.kind ? "Click to stop highlighting this kind" : "Click to highlight every placement of this kind";
    tr.addEventListener("click", () => emLight(k.kind));
  } else tr.addEventListener("click", ev => emPick1(k.kind, ev));
  return tr;
}

function emTable(list, counts, onMap) {
  const t = el("table", { className: "em-pal" });
  const head = el("tr", {});
  for (const [key, label] of EM_COLS) {
    const th = el("th", { textContent: label + (EM.sort === key ? (EM.dir > 0 ? " ▲" : " ▼") : ""), title: "sort by " + label });
    th.dataset.sort = key;
    th.addEventListener("click", () => { if (EM.sort === key) EM.dir = -EM.dir; else { EM.sort = key; EM.dir = key === "hp" || key === "rank" || key === "count" ? -1 : 1; } emShow(); });
    head.append(th);
  }
  if (onMap) head.append(el("th", { textContent: "", style: "cursor:default" }));
  t.append(el("thead", {}, head));
  const body = el("tbody", {});
  for (const k of emSorted(list, counts)) body.append(emRow(k, counts, onMap));
  t.append(body);
  return t;
}

function emPalette() {
  const box = $("em-pal");
  box.replaceChildren();
  if (EM.kwhy) { box.append(el("div", { className: "warn", textContent: EM.kwhy })); return; }
  if (!EM.kinds.length) { box.append(el("div", { className: "soft", textContent: "loading kinds..." })); return; }
  const counts = new Map(), seen = new Set();
  const here = S.map && S.map.name === EM.name && !EM.why;
  if (here) for (const r of EM.baseRows) {
    counts.set(r.kind, (counts.get(r.kind) || 0) + 1);
    for (const c of emLoads(r.kind)) seen.add(c);
  }
  const on = EM.kinds.filter(k => counts.has(k.kind));
  if (EM.hi && !counts.has(EM.hi)) EM.hi = "";
  if (here) {
    box.append(el("h3", { textContent: "On this map" }));
    emReshuffleRow(box);
    box.append(el("div", { id: "em-limit", title: "Distinct kinds on this map and age, the enemies they make counted too", textContent: `${seen.size} kinds` }));
    const hidden = [...seen].filter(c => !on.some(k => k.kind === c)).length;
    if (hidden) box.append(el("div", { className: "soft", textContent: `${hidden} of them are not placeable kinds (vanilla kinds and the enemies others make)` }));
    if (on.length) box.append(emTable(on, counts, true));
  }
  const all = el("details", { id: "em-all", open: EM.allOpen });
  all.addEventListener("toggle", () => { EM.allOpen = all.open; });
  all.append(el("summary", { id: "em-all-h", textContent: `All placeable (${EM.kinds.length} kinds)`, style: "margin-top:10px; font-weight:600; cursor:pointer" }));
  all.append(emTable(EM.kinds, counts, false));
  box.append(all);
}

const emOrigin = r => r.origin || "unknown";
const emWatchHas = (gt, id) => !!id && Array.isArray(gt.watches) && gt.watches.some(w => (typeof w === "string" ? w : w && w.placement) === id);
function emGuardOf(r) {
  const gs = new Set(r.gate ? [r.gate] : []);
  if (r.id && !r.draft && r.fill === undefined) for (const gt of EM.gates) if (emWatchHas(gt, r.id)) gs.add(gt.id);
  return [...gs];
}
const emGuard = r => !!r.gate || (!!r.id && !r.draft && r.fill === undefined && EM.gates.some(gt => emWatchHas(gt, r.id)));
function emOrigins() {
  const seen = new Set([...Object.keys(EM_COLOUR), ...EM.rows.map(emOrigin)]);
  return [...seen];
}
function emColour(o) {
  if (EM_COLOUR[o]) return EM_COLOUR[o];
  const extra = emOrigins().filter(x => !EM_COLOUR[x]).indexOf(o);
  return EM_SPARE[Math.max(0, extra) % EM_SPARE.length];
}
const emHex = h => { try { return BigInt(h).toString(16).padStart(16, "0"); } catch (e) { return ""; } };
const emPosKey = (n, p) => n + "|" + p.map(v => v.toFixed(1)).join(",");
function emIndex() {
  if (EM.idxFor !== EM.rows) {
    EM.idxFor = EM.rows; EM.byHash = new Map(); EM.byPos = new Map();
    for (const r of EM.rows) { EM.byHash.set(r.hash, r); EM.byPos.set(emPosKey(r.kind, r.pos), r); }
  }
}
function emBuiltHidden(r, tags) {
  if (!EM.off.size || !S.map || !(isEnemy(r.n) || tags.includes("enemy") || tags.includes("vanilla"))) return false;
  if (EM.name !== S.map.name || EM.placementsFor !== S.map.name) { emLoad(); return false; }
  if (EM.why) return false;
  emIndex();
  const m = EM.byHash.get(emHex(r.h)) || EM.byPos.get(emPosKey(r.n, r.p));
  return !!m && EM.off.has(emOrigin(m));
}
const emShown = r => !EM.off.has(emOrigin(r)) && (EM.guards || !emGuard(r)) && inCut(r.pos[1]);

function emRenderFillBar() {
  const sel = $("em-fill"), note = $("em-fill-note");
  if (!sel) return;
  const keep = EM.fill;
  const key = EM.fills.map(f => `${f.index}:${f.count}`).join(",");
  if (sel.dataset.key !== key) {
    sel.dataset.key = key;
    sel.replaceChildren(el("option", { value: "", textContent: "None" }));
    for (const f of EM.fills) sel.append(el("option", { value: String(f.index), textContent: `Fill ${f.index} (${f.count})` }));
  }
  sel.value = EM.fills.some(f => String(f.index) === keep) ? keep : "";
  if (sel.value !== keep) { EM.fill = ""; EM.fillRows = []; emSyncRows(); }
  if (note) note.textContent = EM.fillsWhy || (EM.fillRows.length ? `${EM.fillRows.length} shown` : "");
}

async function emLoadFills() {
  try {
    const j = await get("/api/enemies/fills");
    EM.fills = j.fills || [];
    EM.fillsWhy = "";
    EM.fillsLoaded = true;
  } catch (e) {
    EM.fills = [];
    EM.fillsWhy = `Fills unavailable: ${e.message}`;
  }
  emRenderFillBar();
}

async function emFillSelect(val) {
  const want = String(val || "");
  EM.fill = want;
  mvClear();
  if (EM.hover && EM.hover.fill !== undefined) EM.hover = null;
  if (!want || !S.map || S.map.name !== EM.name) {
    EM.fillRows = [];
    EM.fillsWhy = "";
    emSyncRows();
    emRenderFillBar();
    emShow();
    if (S.look.boxes) rebuild();
    touch();
    return;
  }
  const name = S.map.name, seq = EM.seq, base = name.replace(/_(Adult|Child).*$/, ""), me = (S.maps || []).find(m => m.name === name), age = me ? me.age : "";
  try {
    const fj = await get(`/api/enemies/fill?index=${encodeURIComponent(want)}&map=${encodeURIComponent(base)}`);
    if (seq !== EM.seq || EM.name !== name || EM.fill !== want) return;
    EM.fillRows = fj.rows.filter(r => !age || r.age === "both" || r.age === age);
    EM.fillsWhy = "";
  } catch (e) {
    if (seq !== EM.seq || EM.name !== name || EM.fill !== want) return;
    EM.fillRows = [];
    EM.fillsWhy = `Fill ${want} failed: ${e.message}`;
  }
  emSyncRows();
  emRenderFillBar();
  emShow();
  if (S.look.boxes) rebuild();
  touch();
}

async function emLoad() {
  const name = S.map ? S.map.name : "";
  if ((!EM.open && !EM.off.size) || !name || (name === EM.name && name === EM.placementsFor)) return;
  if (EM.loadingFor === name && EM.loadPromise) return EM.loadPromise;
  const seq = ++EM.seq;
  if (typeof GED !== "undefined") GED.loadSeq++;
  const sameGates = name === EM.name && (EM.gates.length > 0 || (typeof GED !== "undefined" && !!GED.ver));
  const keepGsel = sameGates ? EM.gsel : "";
  EM.name = name; EM.placementsFor = ""; EM.target = ""; EM.goal = null; EM.goalFor = ""; emGoalLoad(name); EM.hi = ""; EM.baseRows = []; EM.fillRows = []; EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows();
  if (!sameGates) { EM.gates = []; EM.gsel = ""; EM.gwhy = ""; }
  EM.why = "loading..."; emShow();
  const p = (async () => {
    const base = name.replace(/_(Adult|Child).*$/, ""), me = (S.maps || []).find(m => m.name === name), age = me ? me.age : "";
    try {
      const j = await get("/api/enemies/placements?map=" + encodeURIComponent(base));
      if (seq !== EM.seq || EM.name !== name) return;
      EM.baseRows = j.rows.filter(r => !age || r.age === "both" || r.age === age); EM.placementsFor = name; EM.why = "";
      const wantFill = EM.fill;
      if (wantFill !== "") {
        try {
          const fj = await get(`/api/enemies/fill?index=${encodeURIComponent(wantFill)}&map=${encodeURIComponent(base)}`);
          if (seq !== EM.seq || EM.name !== name) return;
          if (EM.fill === wantFill) {
            EM.fillRows = fj.rows.filter(r => !age || r.age === "both" || r.age === age);
            EM.fillsWhy = "";
          }
        } catch (fe) {
          if (seq !== EM.seq || EM.name !== name) return;
          if (EM.fill === wantFill) {
            EM.fillRows = [];
            EM.fillsWhy = `Fill ${wantFill} failed: ${fe.message}`;
          }
        }
      }
      emSyncRows();
      try {
        const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(name));
        if (seq !== EM.seq || EM.name !== name) return;
        EM.gates = gj.rows || []; EM.gwhy = "";
        await gedLoad(base);
        if (seq !== EM.seq || EM.name !== name) return;
        if (keepGsel) {
          const all = typeof gedAllGates === "function" ? gedAllGates() : EM.gates;
          if (all.some(g => g.id === keepGsel)) EM.gsel = keepGsel;
        }
      } catch (e) {
        if (seq !== EM.seq || EM.name !== name) return;
        EM.gates = []; EM.gwhy = `Gates can't be read: ${e.message}`;
      }
    } catch (e) {
      if (seq !== EM.seq || EM.name !== name) return;
      EM.placementsFor = "";
      EM.baseRows = []; EM.fillRows = []; EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows(); EM.why = `Enemy placements can't be read: ${e.message}`;
    }
    if (seq !== EM.seq || EM.name !== name) return;
    emShow(); emInfo(); rebuild();
  })().finally(() => {
    if (EM.loadPromise === p) { EM.loadPromise = null; EM.loadingFor = ""; }
  });
  EM.loadingFor = name;
  EM.loadPromise = p;
  return p;
}

function emCheck(box, colour, text, count, on, flip, guard) {
  const cb = el("input", { type: "checkbox", checked: on });
  cb.addEventListener("change", () => { flip(cb.checked); emShow(); touch(); });
  const d = el("span", { className: "dot" + (guard ? " guard" : "") });
  if (!guard) d.style.background = colour;
  box.append(el("label", {}, cb, d, el("span", { textContent: text }), el("span", { className: "n", textContent: String(count) })));
}

function emPlaceLine() {
  const box = $("em-place");
  box.replaceChildren();
  if (EM.sel.size) {
    const names = [...EM.sel].map(k => { const r = EM.kinds.find(x => x.kind === k); return r && r.name ? r.name : k; });
    box.append(el("div", { textContent: `Placing: ${names.join(", ")}. Click the floor to put one there, or press and drag to aim it; Ctrl+click adds kinds (one is picked at random each time); Esc stops.` }));
  }
  const hint = mvHint();
  if (hint) box.append(el("div", { textContent: hint }));
  mvPlaceOpt(box);
  cpButtons(box);
  if (EM.said) box.append(el("div", { className: EM.said.bad ? "warn" : "soft", textContent: EM.said.text }));
}

function emHelpShow() {
  const btn = $("em-help-btn"), box = $("em-help");
  if (!btn || !box) return;
  btn.classList.toggle("on", EM.helpOpen);
  box.hidden = !EM.helpOpen;
  if (!EM.helpOpen) { box.replaceChildren(); return; }
  const k = txt => el("kbd", { textContent: txt });
  box.replaceChildren(
    el("h4", { textContent: "Shortcuts & Editing" }),
    el("ul", {},
      el("li", {}, el("b", { textContent: "Add:" }), " pick a kind in ", el("b", { textContent: "Placement" }), " and click the floor, or ", el("b", { textContent: "Right-click" }), " ground"),
      el("li", {}, el("b", { textContent: "Select:" }), " click an enemy (", k("Shift+Click"), " for multi-select)"),
      el("li", {}, el("b", { textContent: "Move:" }), " drag on the floor, or drag X/Y/Z arrows for 3D movement; drag amber diamonds to move ", el("code", { textContent: "alt_spot" }), "s"),
      el("li", {}, el("b", { textContent: "Rotate:" }), " drag the cyan ring or press ", k("Q"), " / ", k("E"), " (", k("Shift"), " snaps 15° / 0.5m)"),
      el("li", {}, el("b", { textContent: "Copy / Delete:" }), " ", k("Ctrl+C"), " / ", k("Ctrl+V"), " duplicates; ", k("Delete"), " / ", k("Backspace"), " removes"),
      el("li", {}, el("b", { textContent: "Undo / Cancel:" }), " ", k("Ctrl+Z"), " undoes the last enemy or gate edit; ", k("Esc"), " cancels any active drag, tool, or menu")
    ),
    el("h4", { textContent: "Gate Guards & Walls" }),
    el("ul", {},
      el("li", {}, el("b", { textContent: "Edit guards:" }), " select a custom gate and click ", el("b", { textContent: "Edit guards" }), " — click enemies to attach/detach (cyan = guard, dashed = free, grey = locked), right-click a guard in the list to detach, ", k("Esc"), " ends"),
      el("li", {}, el("b", { textContent: "Default kind (" }), el("code", { textContent: "guard_kind" }), el("b", { textContent: "):" }), " fallback enemy kind used for the gate's guards; kinds with ", el("code", { textContent: "can_guard: false" }), " show a warning"),
      el("li", {}, el("b", { textContent: "Walls & Zones:" }), " drag X/Y/Z arrows, cyan yaw ring, or white wall ends & zone corners; ", el("b", { textContent: "Right-click" }), " a gate for quick actions"),
      el("li", {}, el("b", { textContent: "Try in game:" }), " builds this map's gates from disk and launches Longshot at the gate or right-clicked spot")
    ),
    el("h4", { textContent: "Sources" }),
    el("ul", {},
      el("li", {},
        el("b", { textContent: "Reads from: " }),
        el("code", { textContent: "RomFS" }),
        el("span", { textContent: ", " }),
        el("code", { textContent: "<longshot_mod>/data/{enemy_kinds,enemy_placements,gates,goal-rules}.json" }),
        el("span", { textContent: ", " }),
        el("code", { textContent: "enemy_extras/*.tsv.zs" })
      ),
      el("li", {},
        el("b", { textContent: "Writes to: " }),
        el("code", { textContent: "<longshot_mod>/data/{enemy_placements,gates}.json" })
      )
    )
  );
}

function emShow() {
  if ($("em-btn")) $("em-btn").className = EM.open ? "on" : "";
  if ($("em-panel")) $("em-panel").className = EM.open ? "open" : "";
  if (EM.open) {
    if ($("em-panel") && typeof gedMount === "function") gedMount($("em-panel"), { mode: "enemies" });
    else if (typeof gedRefresh === "function") gedRefresh();
  } else if ((typeof GED === "undefined" || GED.mode !== "silver") && typeof gedMount === "function") {
    gedMount(null);
  }
  emHelpShow();
  if (typeof undoSyncBtn === "function") undoSyncBtn();
  emRenderFillBar();
  if ($("em-place")) emPlaceLine();
  if ($("em-pal")) emPalette();
  const org = $("em-origins"), marks = $("em-marks");
  if (!org || !marks) return;
  org.replaceChildren(); marks.replaceChildren();
  if (EM.why) { org.append(el("div", { className: EM.why.startsWith("loading") ? "soft" : "warn", textContent: EM.why })); return; }
  if (!S.map) { org.append(el("div", { className: "soft", textContent: "pick a map" })); return; }
  const count = o => EM.rows.filter(r => emOrigin(r) === o).length;
  for (const o of emOrigins()) emCheck(org, emColour(o), (typeof window !== "undefined" && window.HumanNames && window.HumanNames.origin(o)) || o, count(o), !EM.off.has(o), on => { if (on) EM.off.delete(o); else EM.off.add(o); rebuild(); });
  emCheck(marks, EM_GUARD, "guards (ringed)", EM.rows.filter(emGuard).length, EM.guards, on => { EM.guards = on; if (S.look.boxes) rebuild(); }, true);
  const altRows = EM.rows.filter(r => r.alt_spot && Array.isArray(r.alt_spot.pos) && r.alt_spot.pos.length === 3);
  emCheck(marks, "#f59e0b", "alt spots (diamond)", altRows.length, EM.altShow !== false, on => { EM.altShow = on; touch(); }, false);
  if (EM.gwhy) marks.append(el("div", { className: "warn", textContent: EM.gwhy }));
  else emCheck(marks, EM_GATE, "gates (walls, zone, lines)", EM.gates.length, EM.gshow, on => { EM.gshow = on; }, false);
  if (altRows.length) {
    const det = el("details", { className: "em-alt-list", style: "margin-top:6px" },
      el("summary", { className: "soft", style: "cursor:pointer;font-size:11.5px", textContent: `Alt spots on this map (${altRows.length})` })
    );
    const ul = el("div", { style: "display:flex;flex-direction:column;gap:2px;margin-top:4px;max-height:140px;overflow:auto;" });
    for (const ar of altRows) {
      const b = el("button", {
        type: "button",
        className: "dt-btn",
        style: "text-align:left;justify-content:space-between;display:flex;gap:6px;",
        title: `Focus alt_spot for ${ar.kind} (${ar.id})`,
        textContent: `${ar.kind.replace(/^Enemy_/, "")} · ${ar.alt_spot.pos.map(v => Number(v).toFixed(1)).join(", ")}`
      });
      b.addEventListener("click", () => {
        EM.altShow = true;
        if (typeof MV !== "undefined") { MV.picked = new Set([ar.id]); MV.map = EM.name; }
        EM.gsel = "";
        emFocusPoint(ar.alt_spot.pos, 14);
        emShow();
        if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
        touch();
      });
      ul.append(b);
    }
    det.append(ul);
    marks.append(det);
  }
  org.append(el("div", { className: "soft", textContent: `${EM.rows.length} placements, ${EM.rows.filter(emShown).length} drawn` }));
}

function emZone(z) {
  const c = z.yaw ? Math.cos(z.yaw) : 1, s = z.yaw ? Math.sin(z.yaw) : 0, [cx, cy, cz] = z.center, [hw, hd] = z.half;
  return [[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]].map(([x, d]) => [cx + x * c + d * s, cy, cz - x * s + d * c]);
}
const emUp = (p, h) => [p[0], p[1] + h, p[2]];
function emWallSpan(w) {
  const len = Math.hypot(w[1][0] - w[0][0], w[1][2] - w[0][2]);
  const dx = len > 1e-6 ? (w[1][0] - w[0][0]) / len : 1;
  const dz = len > 1e-6 ? (w[1][2] - w[0][2]) / len : 0;
  const n = Math.max(1, Math.ceil(len / 4.0));
  const y = w[0][1];
  const e0 = [w[0][0], y, w[0][2]];
  const e1 = [w[0][0] + dx * n * 4.0, y, w[0][2] + dz * n * 4.0];
  const mid = [w[0][0] + dx * n * 2.0, y, w[0][2] + dz * n * 2.0];
  return { len, dx, dz, n, y, e0, e1, mid };
}
function emAnchor(gt) {
  if (gt.zone) return [gt.zone.center[0], gt.zone.center[1] + gt.zone.height / 2, gt.zone.center[2]];
  const w = gt.walls && gt.walls[0];
  if (!w) return null;
  const m = emWallSpan(w).mid;
  return [m[0], m[1] + 2, m[2]];
}
function emLine(F, g, a, b) {
  const p = project(F, a), q = project(F, b);
  if (!p || !q) return;
  g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(q[0], q[1]); g.stroke();
}
function emGateOn(gt) { return inCut((emAnchor(gt) || [0, 0, 0])[1]); }
function emSegDist(x, y, p, q) {
  const dx = q[0] - p[0], dy = q[1] - p[1], l = dx * dx + dy * dy;
  const t = l ? Math.max(0, Math.min(1, ((x - p[0]) * dx + (y - p[1]) * dy) / l)) : 0;
  return Math.hypot(x - p[0] - t * dx, y - p[1] - t * dy);
}
function emGateEdges(gt) {
  const out = [];
  for (const w of gt.walls || []) out.push([w[0], w[1]], [emUp(w[0], 3), emUp(w[1], 3)]);
  if (gt.zone) { const z = emZone(gt.zone), h = gt.zone.height; for (let i = 0; i < 4; i++) out.push([z[i], z[(i + 1) % 4]], [emUp(z[i], h), emUp(z[(i + 1) % 4], h)]); }
  return out;
}
function emGuards(gt) { return EM.rows.filter(r => r.gate === gt.id || (!r.draft && r.fill === undefined && emWatchHas(gt, r.id))); }

const EM_WALL_CUT = new Map();
function emWallMeshCut(w) {
  if (typeof S === "undefined" || !S || !Array.isArray(S.tiles) || !S.tiles.length) return [];
  const s = emWallSpan(w);
  if (s.len <= 0.05) return [];
  const L = s.n * 4.0, H = 3.0;
  const x0 = s.e0[0], y0 = s.y, z0 = s.e0[2], ux = s.dx, uz = s.dz, nx = -uz, nz = ux;
  const key = `${(S.map && S.map.name) || ""}|${S.tiles.length}|${x0.toFixed(2)},${y0.toFixed(2)},${z0.toFixed(2)}|${s.e1[0].toFixed(2)},${s.e1[2].toFixed(2)}|${s.n}`;
  if (EM_WALL_CUT.has(key)) return EM_WALL_CUT.get(key);
  const minX = Math.min(x0, s.e1[0]) - 0.05, maxX = Math.max(x0, s.e1[0]) + 0.05;
  const minY = y0 - 0.05, maxY = y0 + H + 0.05;
  const minZ = Math.min(z0, s.e1[2]) - 0.05, maxZ = Math.max(z0, s.e1[2]) + 0.05;
  const out = [];
  for (const t of S.tiles) {
    if (!t || !t.chunks || !t.v || !t.ix) continue;
    const lo = t.lo, st = t.step, v = t.v, ix = t.ix;
    for (const c of t.chunks) {
      if (c[5] < minX || c[2] > maxX || c[6] < minY || c[3] > maxY || c[7] < minZ || c[4] > maxZ) continue;
      const end = c[0] + c[1];
      for (let k = c[0]; k < end; k += 3) {
        const i0 = ix[k] * 4, i1 = ix[k + 1] * 4, i2 = ix[k + 2] * 4;
        const ay = lo[1] + v[i0 + 1] * st[1], by = lo[1] + v[i1 + 1] * st[1], cy = lo[1] + v[i2 + 1] * st[1];
        if ((ay < minY && by < minY && cy < minY) || (ay > maxY && by > maxY && cy > maxY)) continue;
        const ax = lo[0] + v[i0] * st[0], az = lo[2] + v[i0 + 2] * st[2];
        const bx = lo[0] + v[i1] * st[0], bz = lo[2] + v[i1 + 2] * st[2];
        const cx = lo[0] + v[i2] * st[0], cz = lo[2] + v[i2 + 2] * st[2];
        const da = (ax - x0) * nx + (az - z0) * nz;
        const db = (bx - x0) * nx + (bz - z0) * nz;
        const dc = (cx - x0) * nx + (cz - z0) * nz;
        if ((da > 0 && db > 0 && dc > 0) || (da < 0 && db < 0 && dc < 0)) continue;
        const pts = [];
        const addEdge = (px, py, pz, dp, qx, qy, qz, dq) => {
          if (dp === 0 && dq === 0) return;
          if ((dp > 0 && dq > 0) || (dp < 0 && dq < 0)) return;
          const r = dp / (dp - dq);
          pts.push([px + (qx - px) * r, py + (qy - py) * r, pz + (qz - pz) * r]);
        };
        addEdge(ax, ay, az, da, bx, by, bz, db);
        addEdge(bx, by, bz, db, cx, cy, cz, dc);
        addEdge(cx, cy, cz, dc, ax, ay, az, da);
        if (pts.length < 2) continue;
        const p0 = pts[0], p1 = pts[pts.length === 2 ? 1 : (Math.hypot(pts[1][0] - p0[0], pts[1][1] - p0[1], pts[1][2] - p0[2]) > 1e-4 ? 1 : 2)];
        const u1 = (p0[0] - x0) * ux + (p0[2] - z0) * uz, h1 = p0[1] - y0;
        const u2 = (p1[0] - x0) * ux + (p1[2] - z0) * uz, h2 = p1[1] - y0;
        let t0 = 0, t1 = 1;
        const du = u2 - u1, dh = h2 - h1;
        const clip = (p, q) => {
          if (Math.abs(p) < 1e-9) return q >= 0;
          const r = q / p;
          if (p < 0) { if (r > t1) return false; if (r > t0) t0 = r; }
          else { if (r < t0) return false; if (r < t1) t1 = r; }
          return true;
        };
        if (clip(-du, u1) && clip(du, L - u1) && clip(-dh, h1) && clip(dh, H - h1) && t1 > t0 + 1e-4) {
          out.push([
            [p0[0] + (p1[0] - p0[0]) * t0, p0[1] + (p1[1] - p0[1]) * t0, p0[2] + (p1[2] - p0[2]) * t0],
            [p0[0] + (p1[0] - p0[0]) * t1, p0[1] + (p1[1] - p0[1]) * t1, p0[2] + (p1[2] - p0[2]) * t1],
          ]);
        }
      }
    }
  }
  if (EM_WALL_CUT.size > 64) EM_WALL_CUT.clear();
  EM_WALL_CUT.set(key, out);
  return out;
}

function drawGates(F, g) {
  const k = devicePixelRatio;
  for (const gt of EM.gates) {
    if (!emGateOn(gt)) continue;
    const held = !!gt.held, colour = held ? EM_HELD : EM_GATE, sel = EM.gsel === gt.id;
    g.setLineDash(held ? [8 * k, 6 * k] : []);
    g.strokeStyle = colour; g.lineWidth = (sel ? 4 : 2.5) * k;
    for (const w of gt.walls || []) {
      const s = emWallSpan(w);
      if (s.len > 0.05) {
        const te0 = emUp(s.e0, 3), te1 = emUp(s.e1, 3);
        const quad = [s.e0, s.e1, te1, te0].map(v => project(F, v));
        if (quad.every(Boolean)) {
          g.fillStyle = held ? "rgba(138,143,153,0.16)" : (sel ? "rgba(255,224,102,0.22)" : "rgba(197,139,255,0.16)");
          g.beginPath(); quad.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.fill();
        }
        g.strokeStyle = held ? "#9ca3af" : (sel ? "#ffe066" : colour);
        g.lineWidth = (sel ? 2.5 : 1.75) * k;
        emLine(F, g, s.e0, s.e1); emLine(F, g, te0, te1);
        for (let pi = 0; pi <= s.n; pi++) {
          const off = pi * 4.0;
          const b = [s.e0[0] + s.dx * off, s.y, s.e0[2] + s.dz * off];
          emLine(F, g, b, emUp(b, 3));
        }
        if (sel) {
          const cuts = emWallMeshCut(w);
          if (cuts.length) {
            g.setLineDash([]);
            g.strokeStyle = "#000"; g.lineWidth = 4.5 * k;
            for (const [a, b] of cuts) emLine(F, g, a, b);
            g.strokeStyle = "#00ffaa"; g.lineWidth = 2.5 * k;
            for (const [a, b] of cuts) emLine(F, g, a, b);
          }
        }
      }
    }
    if (gt.zone) {
      const z = emZone(gt.zone), h = gt.zone.height, pb = z.map(v => project(F, v)), pt = z.map(v => project(F, emUp(v, h)));
      g.setLineDash(held ? [8 * k, 5 * k] : []);
      g.strokeStyle = held ? (sel ? "#ffe066" : "#cbd5e1") : (sel ? "#ffe066" : "#d8b4fe");
      g.lineWidth = (sel ? 3 : 2.25) * k;
      if (pt.every(Boolean)) {
        g.fillStyle = held ? "rgba(203,213,225,0.14)" : (sel ? "rgba(255,224,102,0.16)" : "rgba(197,139,255,0.18)");
        g.beginPath(); pt.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.fill(); g.stroke();
      }
      if (pb.every(Boolean)) { g.lineWidth = (sel ? 2.5 : 2) * k; g.beginPath(); pb.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.stroke(); }
      g.lineWidth = (sel ? 2.5 : 2) * k;
      for (let i = 0; i < 4; i++) emLine(F, g, z[i], emUp(z[i], h));
    }
    if (gt.zone && gt.walls && gt.walls.length) {
      const zc = emAnchor(gt);
      if (zc) {
        for (const w of gt.walls) {
          const wm = emUp(emWallSpan(w).mid, 1.5);
          g.setLineDash([6 * k, 5 * k]); g.strokeStyle = sel ? "rgba(255,224,102,0.72)" : "rgba(232,121,249,0.52)"; g.lineWidth = (sel ? 2 : 1.5) * k;
          emLine(F, g, wm, zc);
        }
      }
    }
    const a = emAnchor(gt);
    if (a && EM.open) {
      for (const r of emGuards(gt)) {
        if (!emShown(r)) continue;
        g.setLineDash([6 * k, 5 * k]); g.strokeStyle = sel ? "rgba(56,189,248,0.72)" : "rgba(56,189,248,0.48)"; g.lineWidth = 1.5 * k;
        emLine(F, g, a, r.pos);
      }
    }
    g.setLineDash([]);
    const ap = a && project(F, a);
    if (ap) {
      g.fillStyle = colour; g.strokeStyle = "#000"; g.lineWidth = 1 * k;
      g.beginPath(); g.moveTo(ap[0], ap[1] - 8 * k); g.lineTo(ap[0] + 7 * k, ap[1]); g.lineTo(ap[0], ap[1] + 8 * k); g.lineTo(ap[0] - 7 * k, ap[1]); g.closePath(); g.fill(); g.stroke();
      g.font = `${11 * k}px system-ui, sans-serif`; g.textAlign = "left"; g.textBaseline = "middle"; g.fillStyle = "#fff"; g.strokeStyle = "#000"; g.lineWidth = 3 * k;
      const t = (held ? "held " : "") + gt.id.replace("extra/", "");
      g.strokeText(t, ap[0] + 11 * k, ap[1]); g.fillText(t, ap[0] + 11 * k, ap[1]);
    }
  }
  g.setLineDash([]);
}

function emPickGate(x, y) {
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && !!S.map && S.map.name === EM.name);
  if (!gatesOn) return null;
  const F = frame();
  let best = null, bd = 10 * devicePixelRatio;
  for (const gt of EM.gates) {
    if (!emGateOn(gt)) continue;
    const a = emAnchor(gt), ap = a && project(F, a);
    if (ap) { const d = Math.hypot(ap[0] - x, ap[1] - y); if (d < bd) { bd = d; best = gt; } }
    for (const [u, v] of emGateEdges(gt)) {
      const p = project(F, u), q = project(F, v); if (!p || !q) continue;
      const d = emSegDist(x, y, p, q);
      if (d < bd) { bd = d; best = gt; }
    }
  }
  return best;
}

function emOpens(o) {
  if (!o) return "nothing the logic names";
  const parts = [];
  if (o.locations && o.locations.length) parts.push("checks: " + o.locations.join(", "));
  if (o.exits && o.exits.length) parts.push("exits: " + o.exits.join(", "));
  if (o.entries && o.entries.length) parts.push("entries: " + o.entries.join(", "));
  return parts.length ? parts.join("; ") : "nothing the logic names";
}

function emHoverText(r) {
  if (!r) return "";
  const gids = emGuardOf(r);
  const tag = r.draft ? ", reshuffle preview" : r.fill !== undefined ? `, fill ${r.fill} preview` : "";
  return `Pointing at ${r.kind} (${emOrigin(r)}${gids.length ? ", guard of " + gids.join(", ") : ""}${tag})`;
}

function emGateInfo(gt) {
  const box = $("em-info");
  if (box) {
    box.replaceChildren();
    box.textContent = "Select an enemy or right-click the map to place one.";
  }
  if (typeof gedRefresh === "function") gedRefresh();
}

function drawEnemyDots(F, g) {
  if (!S.map) return;
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && S.map.name === EM.name);
  if (!EM.open && !gatesOn) return;
  if (EM.open && S.map.name !== EM.name) { emLoad(); return; }
  if (gatesOn) { drawGates(F, g); if (typeof gedDraw === "function") gedDraw(F, g); }
  if (!EM.open) return;
  const k = devicePixelRatio;
  for (const r of EM.rows) {
    if (!emShown(r)) continue;
    const lit = EM.hi && r.kind === EM.hi;
    g.globalAlpha = EM.hi && !lit ? 0.18 : 1;
    if (EM.altShow !== false && r.alt_spot && Array.isArray(r.alt_spot.pos) && r.alt_spot.pos.length === 3) {
      const aOffs = (r.alt_spot.spot && Array.isArray(r.alt_spot.spot.offers)) ? r.alt_spot.spot.offers : [];
      const aAnchors = aOffs.map(o => o && o.anchor);
      const isUwAlt = aAnchors.includes("underwater") && !aAnchors.includes("floor");
      const hasAirAlt = aAnchors.includes("air") || (!isUwAlt && aAnchors.length === 0);
      const altCol = isUwAlt ? "#38bdf8" : "#f59e0b";
      g.setLineDash([4 * k, 4 * k]);
      g.strokeStyle = altCol;
      g.lineWidth = 1.5 * k;
      emLine(F, g, r.pos, r.alt_spot.pos);
      g.setLineDash([]);
      const ap = project(F, r.alt_spot.pos);
      if (ap && ap[0] >= -20 && ap[0] <= F.w + 20 && ap[1] >= -20 && ap[1] <= F.h + 20) {
        const s = 5.5 * k;
        g.fillStyle = altCol; g.strokeStyle = "#000"; g.lineWidth = 1 * k;
        g.beginPath();
        g.moveTo(ap[0], ap[1] - s);
        g.lineTo(ap[0] + s, ap[1]);
        g.lineTo(ap[0], ap[1] + s);
        g.lineTo(ap[0] - s, ap[1]);
        g.closePath();
        g.fill(); g.stroke();
        if (hasAirAlt) {
          const airPos = [r.alt_spot.pos[0], r.alt_spot.pos[1] + 1.0, r.alt_spot.pos[2]];
          const airP = project(F, airPos);
          if (airP && airP[0] >= -20 && airP[0] <= F.w + 20 && airP[1] >= -20 && airP[1] <= F.h + 20) {
            g.setLineDash([2 * k, 2 * k]);
            g.strokeStyle = "#fbbf24";
            g.lineWidth = 1.2 * k;
            g.beginPath(); g.moveTo(ap[0], ap[1]); g.lineTo(airP[0], airP[1]); g.stroke();
            g.setLineDash([]);
            g.fillStyle = "#fde68a"; g.strokeStyle = "#000"; g.lineWidth = 1 * k;
            g.beginPath(); g.arc(airP[0], airP[1], 3.2 * k, 0, 7); g.fill(); g.stroke();
          }
        }
        const altActive = (typeof MV !== "undefined" && ((MV.hoverAlt && MV.hoverAlt.id === r.id) || (MV.drag && MV.drag.kind === "alt" && MV.drag.ref && MV.drag.ref.id === r.id)));
        if (altActive) {
          g.strokeStyle = "#fff"; g.lineWidth = 2 * k;
          g.beginPath(); g.arc(ap[0], ap[1], 9.5 * k, 0, 7); g.stroke();
        }
      }
    }
    const p = project(F, r.pos);
    if (!p || p[0] < -20 || p[0] > F.w + 20 || p[1] < -20 || p[1] > F.h + 20) { g.globalAlpha = 1; continue; }
    g.fillStyle = emColour(emOrigin(r)); g.strokeStyle = "#000"; g.lineWidth = 1 * k;
    g.beginPath(); g.arc(p[0], p[1], 4.5 * k, 0, 7); g.fill(); g.stroke();
    if (emGuard(r)) { g.strokeStyle = EM_GUARD; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 8 * k, 0, 7); g.stroke(); }
    if (r.draft) { g.setLineDash([4 * k, 3 * k]); g.strokeStyle = "#3fd0ff"; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 8.5 * k, 0, 7); g.stroke(); g.setLineDash([]); }
    if (lit) { g.strokeStyle = EM_LIGHT; g.lineWidth = 2.5 * k; g.beginPath(); g.arc(p[0], p[1], 10 * k, 0, 7); g.stroke(); }
    g.globalAlpha = 1;
  }
  mvDraw(F, g);
  emDrawAim(F, g);
  if (EM.hover) {
    const p = project(F, EM.hover.pos);
    if (p) { g.strokeStyle = "#fff"; g.lineWidth = 2 * k; g.beginPath(); g.arc(p[0], p[1], 11 * k, 0, 7); g.stroke(); }
  }
}

function emPickAlt(x, y) {
  if (!EM.open || EM.altShow === false || !S.map || S.map.name !== EM.name) return null;
  const F = frame();
  let best = null, bd = (10 * devicePixelRatio) ** 2;
  for (const r of EM.rows) {
    if (!emShown(r) || !r.alt_spot || !Array.isArray(r.alt_spot.pos) || r.alt_spot.pos.length !== 3) continue;
    const p = project(F, r.alt_spot.pos); if (!p) continue;
    const d = (p[0] - x) ** 2 + (p[1] - y) ** 2;
    if (d < bd) { bd = d; best = r; }
  }
  return best;
}

function emPick(x, y) {
  if (!EM.open || !S.map || S.map.name !== EM.name) return null;
  const F = frame();
  let best = null, bd = (10 * devicePixelRatio) ** 2;
  for (const r of EM.rows) {
    if (!emShown(r)) continue;
    const p = project(F, r.pos); if (!p) continue;
    const d = (p[0] - x) ** 2 + (p[1] - y) ** 2;
    if (d < bd) { bd = d; best = r; }
  }
  return best;
}

function emSyncSections() {
  const sp = $("em-sec-place"), sg = $("em-sec-gates");
  if (!sp && !sg) return;
  const hasEnemy = (typeof mvRows === "function" && mvRows().length > 0) || EM.sel.size > 0;
  const hasGate = !hasEnemy && !!EM.gsel;
  const next = hasEnemy ? "enemy" : hasGate ? "gate" : "";
  if (next && next !== EM.lastSec) {
    if (next === "enemy" && sp) sp.open = true;
    if (next === "gate") {
      if (sg) sg.open = true;
      if (sp) sp.open = false;
    }
  }
  EM.lastSec = next;
}

function emInfo() {
  const box = $("em-info");
  if (!EM.open) {
    if (box) box.textContent = "";
    if (typeof gedRefresh === "function") gedRefresh();
    return;
  }
  emSyncSections();
  const r = EM.hover || mvOne();
  const gates = typeof gedAllGates === "function" ? gedAllGates() : EM.gates;
  if (!mvOne() && EM.gsel) { const gt = gates.find(x => x.id === EM.gsel); if (gt) { emGateInfo(gt); return; } }
  if (box) {
    const gids = r ? emGuardOf(r) : [];
    const tag = r ? (r.draft ? ", reshuffle preview" : r.fill !== undefined ? `, fill ${r.fill} preview` : "") : "";
    box.textContent = r ? `${r.kind} (${emOrigin(r)}${gids.length ? ", guard of " + gids.join(", ") : ""}${tag}) age ${r.age}, room ${r.room}, at ${r.pos.map(v => v.toFixed(1)).join(", ")}${r.behavior ? ", behaviour " + r.behavior : ""}` : "Select an enemy or right-click the map to place one.";
    mvControls(box);
  }
  if (typeof gedRefresh === "function") gedRefresh();
}

const EM_KEEP = ["id", "hash", "origin", "gate", "kind", "pos", "rot_y", "age", "room", "scope", "always", "behavior", "alt_spot"];
const emRec = r => Object.fromEntries(EM_KEEP.filter(k => k in r).map(k => [k, r[k]]));
const emPlacing = () => EM.open && EM.sel.size > 0 && !!S.map && S.map.name === EM.name && !EM.why;
function emSay(text, bad) { EM.said = text ? { text, bad: !!bad } : null; emPlaceLine(); }

function emReshuffleRow(box) {
  const goal = EM.goalFor === EM.name ? EM.goal : null;
  const n = el("input", { id: "em-target", type: "number", min: "0", step: "1", value: EM.target !== "" ? EM.target : goal === null ? "" : String(10 * goal), placeholder: "10 x in goal", style: "width:6em", title: goal === null ? "How many enemies this map and age should hold in all. Empty: 10 x its vanilla enemies in the goal." : `How many enemies this map and age should hold in all. ${goal} of its vanilla enemies are in the goal, so the default is ${10 * goal}. Not saved.` });
  n.addEventListener("input", () => { EM.target = n.value; });
  const b = el("button", { id: "em-reshuffle-btn", textContent: "Reshuffle random", disabled: EM.busy || UNDO.busy, title: "Preview fresh random generated enemies for this map and age (read-only preview, does not write enemy_placements.json)." });
  b.addEventListener("click", emReshuffle);
  const row = el("div", { id: "em-reshuffle", style: "margin:4px 0 6px" }, b, el("span", { className: "soft", textContent: " target " }), n);
  if (EM.previewRows.length || EM.previewDrop.size) {
    const clr = el("button", { id: "em-clear-preview-btn", textContent: "Clear preview", style: "margin-left:6px" });
    clr.addEventListener("click", () => { EM.previewRows = []; EM.previewDrop = new Set(); emSyncRows(); mvClear(); if (EM.hover && EM.hover.draft) EM.hover = null; emSay(""); emShow(); touch(); });
    row.append(clr);
  }
  box.append(row);
}

async function emGoalLoad(name) {
  try {
    const j = await get("/api/enemies/goal?map=" + encodeURIComponent(name));
    if (EM.name !== name) return;
    EM.goal = j.in_goal === undefined ? null : j.in_goal; EM.goalFor = name; emPalette();
  } catch (e) { if (EM.name === name) { EM.goal = null; EM.goalFor = name; } }
}

async function emReshuffle() {
  if (EM.busy || UNDO.busy || !S.map) return;
  const name = S.map.name, seq = EM.seq, t = ($("em-target") || {}).value;
  const body = { map: name };
  if (t !== undefined && String(t).trim() !== "") body.target = Number(t);
  EM.busy = true; emSay(`Previewing reshuffle for ${name}...`); emPalette();
  try {
    const plan = await post("/api/enemies/reshuffle", body);
    if (seq !== EM.seq || EM.name !== name) return;
    const ops = (plan.batch && Array.isArray(plan.batch.ops)) ? plan.batch.ops : [];
    EM.previewDrop = new Set(ops.filter(o => o.op === "delete" && o.id).map(o => o.id));
    EM.previewRows = ops.filter(o => o.op === "add" && o.record).map(o => ({ ...emRec(o.record), origin: "preview", id: `preview:${o.record.id}`, draft: true }));
    mvClear();
    if (EM.hover && (EM.hover.draft || EM.previewDrop.has(EM.hover.id))) EM.hover = null;
    emSyncRows();
    const notes = plan.notes.length ? ` ${plan.notes.join(". ")}.` : "";
    emSay(`${plan.line}.${notes} Preview only (not saved to enemy_placements.json).`, plan.placed < plan.random);
  } catch (e) {
    if (seq === EM.seq && EM.name === name) emSay(`Preview failed: ${e.message}`, true);
  } finally {
    EM.busy = false;
    emShow();
    touch();
  }
}

const emPickKind = () => { const ks = [...EM.sel]; return ks[Math.floor(Math.random() * ks.length)]; };

async function emPlace(x, y, aim) {
  if (EM.busy) return;
  const h = aim ? aim.h : pickHit(x, y);
  if (!h) { emSay("No floor under that click (the Collision layer must be on).", true); return; }
  const kind = aim ? aim.kind : emPickKind(), name = S.map.name, body = { map: name, kind, pos: h.at, normal: h.normal };
  const turned = aim && aim.yaw !== null;
  if (turned) body.rot_y = Math.round(aim.yaw * 1000) / 1000;
  EM.busy = true; emSay(`Placing ${kind}...`);
  try {
    const j = await post("/api/enemies/place", body);
    if (EM.name === name) { EM.baseRows.push(emRec(j.record)); emSyncRows(); }
    undoPush(`placed ${kind}`, [{ kind: "placement", map: undoBase(name), id: j.record.id, before: null, after: j.record, rev: j.rev }]);
    const kept = turned && Math.abs(j.record.rot_y - body.rot_y) > 0.002;
    emSay(`Placed ${kind}, room ${j.record.room === null ? "none" : j.record.room}, at ${j.record.pos.map(v => v.toFixed(1)).join(", ")}.` + (kept ? " It faces out of the wall: a wall kind takes its facing from the wall, so the drag did not turn it." : "") + (j.warning ? " " + j.warning : ""), !!j.warning);
    emShow(); if (typeof rebuild === "function" && S.look && S.look.boxes) rebuild(); touch();
    if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") window.DevTools.invalidateData();
  } catch (e) { emSay(e.message, true); }
  EM.busy = false;
}

let emDown = null, emAim = null;
const emXY = e => { const b = $("gl").getBoundingClientRect(); return [(e.clientX - b.left) * $("gl").width / b.width, (e.clientY - b.top) * $("gl").height / b.height]; };
function emYaw(a, e) {
  const g = pickHit(...emXY(e));
  if (g && Math.hypot(g.at[0] - a.h.at[0], g.at[2] - a.h.at[2]) > 0.05) return Math.atan2(g.at[0] - a.h.at[0], g.at[2] - a.h.at[2]);
  const dx = e.clientX - a.x0, dy = e.clientY - a.y0, r = rightv(), f = fwd(), fl = Math.hypot(f[0], f[2]) || 1;
  return Math.atan2(r[0] * dx - f[0] / fl * dy, r[2] * dx - f[2] / fl * dy);
}
function emDrawAim(F, g) {
  if (!emAim || emAim.yaw === null) return;
  const k = devicePixelRatio, a = emAim.h.at, s = Math.sin(emAim.yaw), c = Math.cos(emAim.yaw);
  const at = d => [a[0] + s * d, a[1] + 0.3, a[2] + c * d], p = project(F, [a[0], a[1] + 0.3, a[2]]), q = project(F, at(3));
  if (!p || !q) return;
  g.strokeStyle = "#fff"; g.lineWidth = 3 * k; g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(q[0], q[1]); g.stroke();
  const l = project(F, [at(2.3)[0] - c * 0.5, a[1] + 0.3, at(2.3)[2] + s * 0.5]), r = project(F, [at(2.3)[0] + c * 0.5, a[1] + 0.3, at(2.3)[2] - s * 0.5]);
  if (l && r) { g.beginPath(); g.moveTo(l[0], l[1]); g.lineTo(q[0], q[1]); g.lineTo(r[0], r[1]); g.stroke(); }
}
$("gl").addEventListener("pointerdown", e => {
  if (e.button !== 0 || e.shiftKey || !EM.open || EM.busy || !emPlacing()) return;
  const h = pickHit(...emXY(e));
  if (!h) return;
  e.stopImmediatePropagation(); e.preventDefault(); emDown = null; $("gl").focus();
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
  emAim = { h, kind: emPickKind(), x0: e.clientX, y0: e.clientY, yaw: null };
}, true);
$("gl").addEventListener("pointermove", e => {
  if (!emAim) return;
  e.stopImmediatePropagation();
  if (emAim.yaw === null && Math.abs(e.clientX - emAim.x0) + Math.abs(e.clientY - emAim.y0) < 4) return;
  emAim.yaw = emYaw(emAim, e); touch();
}, true);
$("gl").addEventListener("pointerup", e => {
  const a = emAim; if (!a) return;
  emAim = null; e.stopImmediatePropagation();
  if (a.yaw !== null) a.yaw = emYaw(a, e);
  emPlace(0, 0, a); touch();
}, true);
$("gl").addEventListener("pointercancel", () => { if (emAim) { emAim = null; touch(); } }, true);
function emCtxClose() {
  const m = $("em-ctx");
  if (m) m.remove();
}

function emCtxItem(menu, label, fn, disabled) {
  const b = el("button", { type: "button", textContent: label, disabled: !!disabled });
  b.addEventListener("click", () => { emCtxClose(); fn(); });
  menu.append(b);
}

function emCtxCopy(text) {
  if (typeof navigator !== "undefined" && navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(text).catch(() => {});
  }
  emSay(`Copied coordinates: ${text}`);
}

function emCtxOpen(clientX, clientY, x, y) {
  emCtxClose();
  const hzMode = typeof HZ !== "undefined" && HZ.open && !!HZ.sel && !!S.map && S.map.name === HZ.map;
  if (hzMode && !EM.open) {
    const hit = typeof pickHit === "function" ? pickHit(x, y) : null;
    const menu = el("div", { id: "em-ctx" });
    menu.append(el("div", { className: "ctx-head", textContent: hit ? `Ground ${hit.at.map(v => v.toFixed(1)).join(", ")}` : "Empty space" }));
    if (hit && typeof hzSetPlaytestAt === "function") {
      emCtxItem(menu, "Set try spawn here", () => {
        const rec = typeof hzSelected === "function" ? hzSelected() : null;
        if (rec) hzSetPlaytestAt(rec, hit.at);
      }, HZ.busy || HZ.trying);
    }
    if (hit) {
      menu.append(el("div", { className: "ctx-sep" }));
      emCtxItem(menu, "Copy coordinates", () => emCtxCopy(hit.at.map(v => Number(v.toFixed(2))).join(", ")));
    }
    const vw = (typeof window !== "undefined" && window.innerWidth) || 1200;
    const vh = (typeof window !== "undefined" && window.innerHeight) || 800;
    menu.style.left = Math.max(4, Math.min(clientX, vw - 220)) + "px";
    menu.style.top = Math.max(4, Math.min(clientY, vh - 220)) + "px";
    document.body.append(menu);
    return;
  }
  if (!EM.open || !S.map || S.map.name !== EM.name || EM.why) return;
  const menu = el("div", { id: "em-ctx" });
  const altR = emPickAlt(x, y);
  if (altR) {
    if (typeof MV !== "undefined") { MV.picked = new Set([altR.id]); MV.map = EM.name; }
    EM.gsel = "";
    if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
    const isPrev = altR.fill !== undefined || altR.draft;
    menu.append(el("div", { className: "ctx-head", textContent: `Alt spot: ${altR.kind}` }));
    emCtxItem(menu, "Go to original spot", () => { emFocusPoint(altR.pos, 16); touch(); }, false);
    emCtxItem(menu, "Remove alt spot", () => {
      if (typeof mvSave === "function") mvSave(`removed alt_spot for ${altR.kind}`, [{ id: altR.id, set: {}, unset: ["alt_spot"] }]);
    }, isPrev || EM.busy || (typeof UNDO !== "undefined" && UNDO.busy));
    emCtxItem(menu, "Copy alt coordinates", () => emCtxCopy(altR.alt_spot.pos.map(v => Number(v).toFixed(3)).join(", ")), false);
    const dt = typeof window !== "undefined" ? window.DevTools : null;
    if (dt && typeof dt.openData === "function") {
      emCtxItem(menu, "Open in Data", () => dt.openData("placements", altR.hash || altR.id || altR.kind, { exact: true }), false);
    }
    document.body.append(menu);
    const pad = 6, mw = menu.offsetWidth || 210, mh = menu.offsetHeight || 140;
    menu.style.left = Math.max(pad, Math.min(clientX, window.innerWidth - mw - pad)) + "px";
    menu.style.top = Math.max(pad, Math.min(clientY, window.innerHeight - mh - pad)) + "px";
    return;
  }
  const r = emPick(x, y);
  const gt = !r ? emPickGate(x, y) : null;
  if (r) {
    const prevGsel = EM.gsel;
    if (typeof MV !== "undefined") { MV.picked = new Set([r.id]); MV.map = EM.name; }
    EM.gsel = "";
    if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
    const ro = typeof mvReadOnly === "function" && mvReadOnly(r);
    menu.append(el("div", { className: "ctx-head", textContent: `${r.kind} (${emOrigin(r)})` }));
    emCtxItem(menu, "Move (drag on map)", () => { emSay(`Drag ${r.kind} on the map to move it.`); $("gl").focus(); }, ro);
    emCtxItem(menu, "Aim at cursor", () => { if (typeof mvStartAim === "function") mvStartAim(r); }, ro);
    emCtxItem(menu, "Change kind…", () => {
      const sp = $("em-sec-place"); if (sp) sp.open = true;
      const sel = $("mv-kind"); if (sel && sel.focus) sel.focus();
    }, ro);
    if (typeof GED !== "undefined" && !GED.off && typeof gedGuardToggle === "function") {
      const editableGuard = r.fill === undefined && !r.draft;
      const gids = emGuardOf(r);
      const curGt = gids.length ? EM.gates.find(g => g.id === gids[0]) : null;
      if (curGt && curGt.id.startsWith("extra/gate_")) {
        emCtxItem(menu, `Detach from ${curGt.id.replace("extra/", "")}`, () => gedGuardToggle(curGt, r), !editableGuard || GED.busy);
      } else if (!gids.length) {
        const targetGt = (prevGsel && EM.gates.find(g => g.id === prevGsel && g.id.startsWith("extra/gate_")))
          || EM.gates.find(g => g.id.startsWith("extra/gate_"));
        if (targetGt && (typeof gedCanGuard !== "function" || gedCanGuard(r, targetGt.id))) {
          emCtxItem(menu, `Attach to ${targetGt.id.replace("extra/", "")}`, () => gedGuardToggle(targetGt, r), !editableGuard || GED.busy);
        }
      }
    }
    menu.append(el("div", { className: "ctx-sep" }));
    emCtxItem(menu, "Duplicate", () => { if (typeof mvDuplicate === "function") mvDuplicate(r); }, ro || EM.busy);
    emCtxItem(menu, "Delete", () => { if (typeof mvDelete === "function") mvDelete(); }, ro || EM.busy);
  } else if (gt) {
    if (typeof mvClear === "function") mvClear();
    EM.gsel = gt.id; emInfo(); touch();
    const rec = typeof GED !== "undefined" && GED.recs ? GED.recs[gt.id] : null;
    const custom = gt.id.startsWith("extra/gate_") && !!rec;
    const isChest = custom && typeof gedIsChest === "function" && gedIsChest(gt.id, rec);
    menu.append(el("div", { className: "ctx-head", textContent: `Gate ${gt.id.replace("extra/", "")}${gt.held ? " (held)" : ""}` }));
    if (custom) {
      emCtxItem(menu, GED.mg === gt.id ? "Stop managing guards" : "Add / manage guards", () => {
        const sg = $("em-sec-gates"); if (sg) sg.open = true;
        if (GED.mg === gt.id) gedMgOff("Stopped managing guards.");
        else { gedAddOff(); GED.mg = gt.id; GED.msg = "Click enemies on the map to add or remove them as guards. Esc stops."; emInfo(); if (typeof gedHudShow === "function") gedHudShow(); touch(); }
      }, GED.busy);
      if (!isChest) {
        emCtxItem(menu, "Add wall", () => {
          const sg = $("em-sec-gates"); if (sg) sg.open = true;
          GED.add = { id: gt.id, p1: null }; GED.msg = "Click the first end of the new wall on the floor."; emInfo(); if (typeof gedHudShow === "function") gedHudShow(); touch();
        }, GED.busy);
        const w = typeof gedWall === "function" ? gedWall(rec) : null;
        const twin = typeof gedTwinMap === "function" ? gedTwinMap((w && w.map) || S.map.name) : null;
        if (twin) emCtxItem(menu, `Copy to ${twin.age}`, () => { gedAddOff(); gedCopyToAge(gt); }, GED.busy || EM.busy);
      }
      emCtxItem(menu, gt.held ? "Enable gate (can be used)" : "Disable gate (not used)", () => {
        const use = !!gt.held;
        if (use && !emGuards(gt).length) {
          GED.msg = `Cannot enable ${gt.id.replace("extra/", "")}: add at least one guard first.`;
          if (typeof gedToast === "function") gedToast(GED.msg);
          emInfo(); return;
        }
        const reason = use ? null : ((rec && rec.cannot_be_used_reason) || "not ready yet");
        gedRun(gt.id, { can_be_used: use, cannot_be_used_reason: reason }, use ? "enabled the gate (can_be_used)" : "disabled the gate (not used)");
      }, GED.busy);
      if (typeof gedTryInGame === "function") {
        const age = typeof gedTryAge === "function" ? gedTryAge() : "child";
        emCtxItem(menu, `Try in game (${age === "adult" ? "Adult" : "Child"})`, () => {
          const sg = $("em-sec-gates"); if (sg) sg.open = true;
          const sp = typeof gedTrySpot === "function" ? gedTrySpot(gt) : { pos: [0, 0, 0], yaw: 0 };
          gedTryInGame({ map: S.map.name, age, pos: sp.pos, yaw: sp.yaw, gate_id: gt.id });
        }, GED.tryBusy || GED.busy);
      }
      menu.append(el("div", { className: "ctx-sep" }));
      const delLabel = isChest ? "Delete chest gate" : "Delete gate";
      const delArmLabel = isChest ? "Confirm delete? (permanent)" : "Confirm delete?";
      const delBtn = el("button", { type: "button", textContent: delLabel, disabled: !!(GED.busy || EM.busy) });
      let ctxArmed = false, ctxTimer = 0;
      const disarmCtx = () => {
        if (ctxTimer) { clearTimeout(ctxTimer); ctxTimer = 0; }
        ctxArmed = false;
        delBtn.textContent = delLabel;
        delBtn.className = "";
      };
      delBtn.addEventListener("blur", () => { if (ctxArmed) disarmCtx(); });
      delBtn.addEventListener("click", () => {
        if (!ctxArmed) {
          ctxArmed = true;
          delBtn.textContent = delArmLabel;
          delBtn.className = "ged-del-arm";
          ctxTimer = setTimeout(disarmCtx, 4000);
          return;
        }
        if (ctxTimer) { clearTimeout(ctxTimer); ctxTimer = 0; }
        emCtxClose();
        gedAddOff();
        if (isChest) gedChestDelete(gt); else gedDelete(gt);
      });
      menu.append(delBtn);
    } else {
      emCtxItem(menu, "Vanilla gate (read-only)", () => {}, true);
      if (typeof gedTryInGame === "function") {
        const age = typeof gedTryAge === "function" ? gedTryAge() : "child";
        emCtxItem(menu, `Try in game (${age === "adult" ? "Adult" : "Child"})`, () => {
          const sg = $("em-sec-gates"); if (sg) sg.open = true;
          const sp = typeof gedTrySpot === "function" ? gedTrySpot(gt) : { pos: [0, 0, 0], yaw: 0 };
          gedTryInGame({ map: S.map.name, age, pos: sp.pos, yaw: sp.yaw, gate_id: gt.id });
        }, GED.tryBusy || GED.busy);
      }
    }
  } else {
    const hit = typeof pickHit === "function" ? pickHit(x, y) : null;
    menu.append(el("div", { className: "ctx-head", textContent: hit ? `Ground ${hit.at.map(v => v.toFixed(1)).join(", ")}` : "Empty space" }));
    if (EM.sel.size > 0) {
      const k = emPickKind();
      emCtxItem(menu, `Place ${k} here`, () => { if (hit) emPlace(x, y, { h: hit, kind: k, yaw: null }); }, !hit || EM.busy);
    }
    emCtxItem(menu, "Place enemy here…", () => {
      const se = $("em-sec-extra"); if (se) se.open = true;
      const al = $("em-all"); if (al) al.open = true;
      emSay("Pick an enemy kind in Extra Enemies, then left-click the floor to place it.");
    });
    if (typeof GED !== "undefined" && !GED.off) {
      emCtxItem(menu, "New wall gate here", () => {
        const sg = $("em-sec-gates"); if (sg) sg.open = true;
        gedCancelTools();
        const nameEl = $("ged-new-name");
        const name = (nameEl && nameEl.value && nameEl.value.trim()) || "new gate";
        GED.nwOpen = true;
        GED.nw = { name, map: S.map.name, pts: hit ? [gedPoint(hit.at)] : [] };
        GED.nwMsg = hit ? "Click the second end of the wall." : "Click the first end of the wall on the floor.";
        gedNewShow(); if (typeof gedHudShow === "function") gedHudShow(); touch();
      }, !hit || GED.busy);
      emCtxItem(menu, "New chest gate…", () => {
        const sg = $("em-sec-gates"); if (sg) sg.open = true;
        if (typeof gedChestOpen === "function") gedChestOpen();
      }, GED.busy);
      if (hit && (typeof gedSetTryPin === "function" || (typeof HZ !== "undefined" && HZ.open && HZ.sel && typeof hzSetPlaytestAt === "function"))) {
        emCtxItem(menu, "Set try spawn here", () => {
          if (typeof HZ !== "undefined" && HZ.open && HZ.sel && typeof hzSetPlaytestAt === "function") {
            const rec = typeof hzSelected === "function" ? hzSelected() : null;
            if (rec) hzSetPlaytestAt(rec, hit.at);
            return;
          }
          const sg = $("em-sec-gates"); if (sg) sg.open = true;
          const gt = typeof gedSel === "function" ? gedSel() : null;
          gedSetTryPin(hit.at, gt);
        }, GED.tryBusy);
      }
      if (hit && typeof gedTryInGame === "function") {
        const age = typeof gedTryAge === "function" ? gedTryAge() : "child";
        emCtxItem(menu, `Try in game here (${age === "adult" ? "Adult" : "Child"})`, () => {
          const sg = $("em-sec-gates"); if (sg) sg.open = true;
          const gt = typeof gedSel === "function" ? gedSel() : null;
          if (typeof gedSetTryPin === "function") gedSetTryPin(hit.at, gt);
          const sp = typeof gedTrySpot === "function" ? gedTrySpot(gt) : { pos: [hit.at[0], hit.at[1] + 0.5, hit.at[2]], yaw: 0 };
          gedTryInGame({ map: S.map.name, age, pos: sp.pos, yaw: sp.yaw, gate_id: EM.gsel || null });
        }, GED.tryBusy);
      }
    }
    if (hit) {
      menu.append(el("div", { className: "ctx-sep" }));
      emCtxItem(menu, "Copy coordinates", () => emCtxCopy(hit.at.map(v => Number(v.toFixed(2))).join(", ")));
    }
  }
  const vw = (typeof window !== "undefined" && window.innerWidth) || 1200;
  const vh = (typeof window !== "undefined" && window.innerHeight) || 800;
  menu.style.left = Math.max(4, Math.min(clientX, vw - 220)) + "px";
  menu.style.top = Math.max(4, Math.min(clientY, vh - 220)) + "px";
  document.body.append(menu);
}

document.addEventListener("pointerdown", e => {
  const m = $("em-ctx");
  if (m && !m.contains(e.target)) emCtxClose();
}, true);
document.addEventListener("keydown", e => {
  if (e.key !== "Escape") return;
  if ($("em-ctx")) {
    emCtxClose();
    e.stopImmediatePropagation();
    e.stopPropagation();
    return;
  }
  if (!EM.open || !(EM.sel.size || EM.hi) || /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "")) return;
  if (typeof GED !== "undefined" && (GED.drag || GED.add || GED.nw || GED.mg || GED.cp || GED.delArm)) return;
  if (typeof MV !== "undefined" && MV.aim) return;
  if (EM.sel.size) { EM.sel = new Set(); EM.said = null; emShow(); e.stopImmediatePropagation(); e.stopPropagation(); }
  else { EM.hi = ""; emShow(); touch(); e.stopImmediatePropagation(); e.stopPropagation(); }
});

$("gl").addEventListener("pointerdown", e => { emDown = [e.clientX, e.clientY, e.button]; });
$("gl").addEventListener("pointerup", e => {
  const gatesOn = typeof gedGatesVisible === "function" ? gedGatesVisible() : (EM.open && EM.gshow && !!S.map && S.map.name === EM.name);
  const hzOn = typeof HZ !== "undefined" && HZ.open && !!HZ.sel && !!S.map && S.map.name === HZ.map;
  if ((EM.open || hzOn) && emDown && emDown[2] === 2 && e.button === 2 && Math.abs(e.clientX - emDown[0]) + Math.abs(e.clientY - emDown[1]) < 4) {
    const b = $("gl").getBoundingClientRect(), x = (e.clientX - b.left) * $("gl").width / b.width, y = (e.clientY - b.top) * $("gl").height / b.height;
    emCtxOpen(e.clientX, e.clientY, x, y);
    return;
  }
  if ((!EM.open && !gatesOn) || !emDown || emDown[2] !== 0 || Math.abs(e.clientX - emDown[0]) + Math.abs(e.clientY - emDown[1]) >= 4) return;
  const b = $("gl").getBoundingClientRect(), x = (e.clientX - b.left) * $("gl").width / b.width, y = (e.clientY - b.top) * $("gl").height / b.height;
  if (EM.open && emPlacing()) { emPlace(x, y); return; }
  if (EM.open && emPick(x, y)) return;
  if (!EM.open && typeof SV !== "undefined" && SV.open && (SV.switchMode || (typeof svPickMarker === "function" && svPickMarker(x, y)))) return;
  if (EM.open && !e.shiftKey && typeof mvClear === "function") mvClear();
  const gt = emPickGate(x, y);
  EM.gsel = gt ? gt.id : ""; emInfo(); touch();
});
function emOpenPanel(opts) {
  opts = opts || {};
  if (typeof svClose === "function") svClose();
  if (typeof hzClose === "function") hzClose();
  if (typeof gsClose === "function") gsClose();
  EM.open = true;
  EM.hover = null;
  if (opts.clearPlace) EM.sel = new Set();
  if (opts.clearPicked && typeof mvClear === "function") mvClear();
  if (opts.gatesOn) EM.gshow = true;
  if (!EM.kinds.length) emLoadKinds();
  if (!EM.fillsLoaded && (typeof window === "undefined" || window.LONGSHOT_MOD)) emLoadFills();
}
if (typeof window !== "undefined") window.emOpenPanel = emOpenPanel;

$("em-btn").addEventListener("click", () => {
  if (!EM.open) {
    emOpenPanel();
  } else {
    EM.open = false;
    EM.hover = null;
    emCtxClose();
    if (typeof gedCancelTools === "function") gedCancelTools();
    EM.sel = new Set();
    EM.said = null;
    mvClear();
    emAim = null;
  }
  emInfo(); emShow(); emLoad();
  if (S.look.boxes) rebuild();
  touch();
});
if ($("em-help-btn")) $("em-help-btn").addEventListener("click", () => { EM.helpOpen = !EM.helpOpen; emHelpShow(); });
if ($("em-fill")) $("em-fill").addEventListener("change", e => emFillSelect(e.target.value));
$("gl").addEventListener("pointermove", e => {
  if (!EM.open) return;
  const b = $("gl").getBoundingClientRect(), r = emPick((e.clientX - b.left) * $("gl").width / b.width, (e.clientY - b.top) * $("gl").height / b.height);
  if (r !== EM.hover) {
    EM.hover = r;
    const hv = $("em-gate-hover");
    if (!mvOne() && EM.gsel && hv && hv.dataset.gid === EM.gsel) {
      hv.textContent = emHoverText(r);
      hv.style.display = r ? "" : "none";
    } else emInfo();
    touch();
  }
});
async function emEnsureMap(mapName, seq) {
  const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
  if (!mapName) return true;
  const maps = typeof S !== "undefined" && S && Array.isArray(S.maps) ? S.maps : [];
  const want = dt && typeof dt.resolveMapName === "function"
    ? dt.resolveMapName(maps, mapName)
    : ((maps.find(m => m.name === mapName) || maps.find(m => m.area === mapName) || maps.find(m => m.name.replace(/_(Adult|Child).*$/, "") === mapName) || {}).name || mapName);
  const cur = typeof S !== "undefined" && S && S.map ? S.map : null;
  const already = cur && (cur.name === want || cur.name === mapName || cur.area === mapName || cur.name.replace(/_(Adult|Child).*$/, "") === mapName);
  if (!already) {
    if (typeof loadMap === "function") await loadMap(want);
    else if (typeof openMap === "function") await openMap(want, undefined, true);
    else if (typeof window !== "undefined" && window.mapview && typeof window.mapview.openMap === "function") await window.mapview.openMap(want, undefined, true);
  }
  if (seq && dt && typeof dt.isMapJumpCurrent === "function" && !dt.isMapJumpCurrent(seq)) return false;
  return true;
}

function emMatchRow(opts) {
  const wantId = opts.id ? String(opts.id) : "";
  const wantHex = opts.hex ? String(opts.hex).toLowerCase() : "";
  const wantHash = opts.hash ? String(opts.hash).toLowerCase() : "";
  const toHex = h => {
    if (!h) return "";
    const s = String(h).trim();
    if (/^[0-9a-f]{16}$/i.test(s)) return s.toLowerCase();
    if (typeof window !== "undefined" && window.MapQuery && typeof window.MapQuery.hashToHex === "function") {
      return String(window.MapQuery.hashToHex(s) || "").toLowerCase();
    }
    try { return BigInt(s).toString(16).padStart(16, "0"); } catch { return s.toLowerCase(); }
  };
  const normWant = wantHex || (wantHash ? toHex(wantHash) : "");
  return (EM.rows || []).find(r => {
    if (wantId && r.id === wantId) return true;
    if (wantId && r.hash && String(r.hash).toLowerCase() === wantId.toLowerCase()) return true;
    if (normWant && r.hash && toHex(r.hash) === normWant) return true;
    if (wantHash && r.hash && String(r.hash).toLowerCase() === wantHash) return true;
    return false;
  }) || null;
}

function emFocusPoint(pt, dist) {
  if (!Array.isArray(pt) || pt.length !== 3) return;
  if (typeof gedFocus === "function") {
    gedFocus(pt);
    if (typeof S !== "undefined" && S && dist) S.d = Math.min(S.d || dist, dist);
    return;
  }
  if (typeof S !== "undefined" && S) {
    S.mode = "orbit";
    S.t = pt.slice();
    S.d = Math.min(S.d || (dist || 18), dist || 18);
  }
}

async function openMapPlacement(mapName, opts) {
  opts = opts || {};
  const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
  const seq = dt && typeof dt.nextMapJumpSeq === "function" ? dt.nextMapJumpSeq() : 0;
  if (dt && typeof dt.switchTab === "function") dt.switchTab("map", { push: true });
  if (!(await emEnsureMap(mapName, seq))) return;
  emOpenPanel({ clearPlace: true });
  EM.gsel = "";
  await emLoad();
  if (seq && dt && typeof dt.isMapJumpCurrent === "function" && !dt.isMapJumpCurrent(seq)) return;
  const r = emMatchRow(opts);
  if (r) {
    if (EM.orig && r.origin in EM.orig) EM.orig[r.origin] = true;
    if (r.gate) EM.gshow = true;
    if (typeof S !== "undefined" && S && S.cutOn) {
      const y1 = r.pos ? r.pos[1] : null;
      const y2 = (r.alt_spot && r.alt_spot.pos) ? r.alt_spot.pos[1] : null;
      const needOff = (y1 !== null && (y1 > S.cut || (S.flOn && y1 < S.fl))) || (y2 !== null && (y2 > S.cut || (S.flOn && y2 < S.fl)));
      if (needOff) {
        S.cutOn = false;
        if (typeof cutShow === "function") cutShow();
      }
    }
    if (typeof MV !== "undefined") {
      MV.picked = new Set([r.id]);
      MV.map = EM.name;
    }
    const wantAlt = opts.focus === "alt" && r.alt_spot && Array.isArray(r.alt_spot.pos) && r.alt_spot.pos.length === 3;
    const targetPt = wantAlt ? r.alt_spot.pos : r.pos;
    if (r.hash && typeof S !== "undefined" && S && Array.isArray(S.rows) && typeof select === "function") {
      const idx = S.rows.findIndex(a => a.h && (String(a.h) === String(r.hash) || (window.MapQuery && window.MapQuery.hashToHex && String(window.MapQuery.hashToHex(a.h)).toLowerCase() === String(r.hash).toLowerCase())));
      if (idx >= 0) {
        S._syncingFromEm = true;
        try { select(idx); } finally { S._syncingFromEm = false; }
      }
    }
    emFocusPoint(targetPt, wantAlt ? 14 : 18);
    emShow();
    if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
    if (typeof gedRefresh === "function") gedRefresh();
    if (typeof changed === "function") changed();
    if (typeof touch === "function") touch();
    return;
  }
  if (Array.isArray(opts.pos) && opts.pos.length === 3) {
    emFocusPoint(opts.pos, opts.focus === "alt" ? 14 : 18);
  }
  if (dt && typeof dt.showMapToast === "function") {
    dt.showMapToast(`Placement ${opts.id || opts.hex || opts.hash || ""} not found on ${EM.name || mapName || "this map"}.`);
  }
  emShow();
  emInfo();
  if (typeof touch === "function") touch();
}
if (typeof window !== "undefined") window.openMapPlacement = openMapPlacement;

async function openMapGate(mapName, gateId) {
  const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
  const seq = dt && typeof dt.nextMapJumpSeq === "function" ? dt.nextMapJumpSeq() : 0;
  if (dt && typeof dt.switchTab === "function") dt.switchTab("map", { push: true });
  if (!(await emEnsureMap(mapName, seq))) return;
  emOpenPanel({ clearPlace: true, clearPicked: true, gatesOn: true });
  await emLoad();
  if (seq && dt && typeof dt.isMapJumpCurrent === "function" && !dt.isMapJumpCurrent(seq)) return;
  EM.gsel = "";
  if (gateId) {
    const all = typeof gedAllGates === "function" ? gedAllGates() : EM.gates;
    const gt = all.find(g => g.id === gateId || g.id === "extra/" + gateId);
    if (gt) {
      EM.gsel = gt.id;
      const focusPt = (gt.chest && gt.chest.pos) || (typeof emAnchor === "function" && emAnchor(gt));
      if (focusPt) emFocusPoint(focusPt, 22);
    } else if (dt && typeof dt.showMapToast === "function") {
      dt.showMapToast(`Gate ${gateId} not found on ${EM.name || mapName || "this map"}.`);
    }
  }
  emShow();
  emInfo();
  if (typeof gedRefresh === "function") gedRefresh();
  if (typeof changed === "function") changed();
  if (typeof touch === "function") touch();
}
if (typeof window !== "undefined") window.openMapGate = openMapGate;
