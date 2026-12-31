"use strict";
const GED = { ver: "", revs: {}, recs: {}, off: "", drag: null, add: null, down: null, mouse: null, hover: null, shift: false, raf: 0, msg: "", busy: false, busyPromise: null, chk: {}, asking: false, mg: "", mgDown: null, nw: null, nwDown: null, nwMsg: "", nwOpen: false, cp: null, host: null, mode: "enemies", onUseForSilver: null, loadSeq: 0, loadingFor: "", tryAge: "", tryAgeMap: "", tryBusy: false, tryState: "", tryMsg: "", tryTimer: 0, tryPin: null, wallSel: null, ptSel: "", delArm: "", delTimer: 0, toastTimer: 0, filter: "all" };
const GED_SPAWN_LIFT = 0.5;
const GIZMO_AXES = [
  { part: "x", vec: [1, 0, 0], color: "#ff5252", hot: "#ff8a80", label: "X" },
  { part: "y", vec: [0, 1, 0], color: "#4ade80", hot: "#86efac", label: "Y" },
  { part: "z", vec: [0, 0, 1], color: "#60a5fa", hot: "#93c5fd", label: "Z" },
];
const GIZMO_RING_SEGS = 24;
const GED_BAD = "#ff4d4d";
const GED_CHEST = "#ffb000";
let gedWrapEl = null;
let gedNewEl = null;
const gedR = v => Math.round(v * 100) / 100;
const gedCopy = w => (w === undefined ? undefined : JSON.parse(JSON.stringify(w)));
const gedAt = e => { const C = $("gl"), b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
const gedTyping = e => /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "") || !!(e.target || {}).isContentEditable;
const gedMapName = () => (typeof S !== "undefined" && S.map ? S.map.name : "");
function gedToast(text) {
  if (!text) return;
  if (typeof toast === "function") { toast(text); return; }
  const t = $("toast");
  if (t) {
    t.textContent = text;
    t.style.display = "block";
    if (GED.toastTimer) clearTimeout(GED.toastTimer);
    GED.toastTimer = setTimeout(() => { t.style.display = "none"; GED.toastTimer = 0; }, 5000);
  }
}
function gedCursor(cur) {
  const gl = $("gl");
  if (gl && gl.style) gl.style.cursor = cur || "";
}
function gedHoverKey(h) {
  if (!h) return "";
  if (h.cam) return `${h.id}:cam:${h.cam}`;
  if (h.playtest) return `${h.id}:pt:${h.mode || ""}:${h.part || ""}`;
  return h.zone ? `${h.id}:z:${h.mode}:${h.part || ""}:${h.corner ?? ""}` : `${h.id}:w:${h.wi}:${h.end}:${h.mode || ""}:${h.part || ""}`;
}
function gedZoneBad(gt) {
  if (!gt) return null;
  if (Array.isArray(gt.zone_warnings) && gt.zone_warnings.length) {
    return { level: "warn", text: gt.zone_warnings.join("; ") };
  }
  const c = GED.chk[gt.id];
  if (c && c.level && c.level !== "ok") return c;
  return null;
}
function gedDisarmDel() {
  if (GED.delTimer) { clearTimeout(GED.delTimer); GED.delTimer = 0; }
  if (!GED.delArm) return false;
  GED.delArm = "";
  return true;
}
function gedHudShow() {
  const hud = $("ged-hud");
  if (!hud) return;
  let tag = "", text = "", onDone = null;
  if (GED.mg) {
    tag = "Manage guards";
    text = "Click enemies to attach/detach (cyan = guard, dashed = free, grey = locked)";
    onDone = () => gedMgOff("Stopped managing guards.");
  } else if (GED.add) {
    tag = "Add wall";
    text = GED.add.p1 ? "Click the second end of the wall on the floor" : "Click the first end of the wall on the floor";
    onDone = () => { gedAddOff(); GED.msg = "Add wall cancelled."; emInfo(); gedHudShow(); touch(); };
  } else if (GED.nw) {
    const n = (GED.nw.pts || []).length;
    tag = "New wall gate";
    text = n === 0 ? "Click the first end of the wall on the floor"
      : n === 1 ? "Click the second end of the wall on the floor"
      : "Click the floor on the side the guards will stand";
    onDone = () => gedNewOff("New gate cancelled.");
  } else if (typeof MV !== "undefined" && MV.aim) {
    tag = "Aim enemy";
    text = "Move cursor to aim, left-click to save";
    onDone = () => {
      const a = MV.aim; MV.aim = null;
      const r = EM.rows.find(x => x.id === a.id);
      if (r) r.rot_y = a.raw;
      if (typeof emSay === "function") emSay("Aim cancelled.");
      if (typeof mvRefresh === "function") mvRefresh();
      gedHudShow();
    };
  }
  if (!tag) {
    hud.className = "";
    hud.style.display = "none";
    hud.replaceChildren();
    return;
  }
  const doneBtn = el("button", { type: "button", id: "ged-hud-done", textContent: "Done (Esc)" });
  doneBtn.addEventListener("click", () => { if (onDone) onDone(); });
  hud.replaceChildren(
    el("span", { className: "ged-hud-tag", textContent: tag }),
    el("span", { textContent: text }),
    doneBtn
  );
  hud.className = "open";
  hud.style.display = "flex";
}
const GED_STYLE = "enemy_barrier_08";
const GED_ENEMIES = ["guard_kind", "more_kind", "zone"];
const gedWallAt = rec => (rec && Array.isArray(rec.targets) ? rec.targets.findIndex(t => t && t.kind === "wall" && !t.hash) : -1);
const gedIsUnused = rec => !!(rec && rec.can_be_used === false);
function gedWall(rec) {
  const i = gedWallAt(rec);
  if (i < 0) return null;
  const e = (rec.can_have && rec.can_have.enemies) || {};
  return { ...rec.targets[i], guard_kind: e.guard_kind ?? null, more_kind: e.more_kind ?? null, zone: e.zone ?? null, held: gedIsUnused(rec), can_be_used: !gedIsUnused(rec), cannot_be_used_reason: rec.cannot_be_used_reason ?? null };
}
const gedChestAt = rec => (rec && Array.isArray(rec.targets) && rec.targets.length === 1 && rec.targets[0] && rec.targets[0].kind === "chest" ? 0 : -1);
function gedChest(rec) {
  const i = gedChestAt(rec);
  if (i < 0) return null;
  const e = (rec.can_have && rec.can_have.enemies) || {};
  return { ...rec.targets[i], guard_kind: e.guard_kind ?? null, more_kind: e.more_kind ?? null, zone: e.zone ?? null, held: gedIsUnused(rec), can_be_used: !gedIsUnused(rec), cannot_be_used_reason: rec.cannot_be_used_reason ?? null };
}
const gedTarget = rec => gedWall(rec) || gedChest(rec);
const gedEnemies = rec => (rec && rec.can_have && rec.can_have.enemies) || {};
const gedIsChest = (id, rec) => String(id || "").startsWith("extra/gate_") && !gedWall(rec) && !!gedChest(rec);
function gedFocus(p) {
  if (!p || typeof S === "undefined") return;
  S.t = p.slice();
  if (S.mode !== "orbit") { S.mode = "orbit"; if (typeof modeShow === "function") modeShow(); }
  S.d = Math.min(S.d || 14, 14);
  if (typeof changed === "function") changed();
}
function gedWallParts(rec) {
  const unused = gedIsUnused(rec);
  const out = {
    targets: gedCopy((rec && rec.targets) || []),
    can_have: gedCopy((rec && rec.can_have) || {}),
    can_be_used: !unused,
    cannot_be_used_reason: unused ? ((rec && rec.cannot_be_used_reason) || "held out of build") : null,
  };
  if (rec && "cameras" in rec) out.cameras = gedCopy(rec.cameras);
  if (rec && "playtest" in rec) out.playtest = gedCopy(rec.playtest);
  return out;
}
function gedWallRecord(rec, patch) {
  const chest = gedWallAt(rec) < 0 && gedChestAt(rec) >= 0;
  const out = gedWallParts(rec), i = chest ? gedChestAt(rec) : Math.max(0, gedWallAt(rec));
  const t = chest ? { ...out.targets[i] } : { kind: "wall", style: GED_STYLE, ...(out.targets[i] || {}) };
  const e = { guard_kind: null, more_kind: null, ...(out.can_have.enemies || {}) };
  for (const [k, v] of Object.entries(patch)) {
    if (k === "held") {
      out.can_be_used = !v;
      out.cannot_be_used_reason = v ? (out.cannot_be_used_reason || "held out of build") : null;
    } else if (k === "can_be_used") {
      out.can_be_used = !!v;
      if (out.can_be_used) out.cannot_be_used_reason = null;
      else if (!out.cannot_be_used_reason) out.cannot_be_used_reason = "held out of build";
    } else if (k === "cannot_be_used_reason") {
      out.cannot_be_used_reason = v || null;
    } else if (k === "cameras" || k === "playtest" || k === "watches" || k === "can_be_swapped" || k === "cannot_be_swapped_reason") out[k] = gedCopy(v);
    else if (GED_ENEMIES.includes(k)) e[k] = gedCopy(v);
    else t[k] = gedCopy(v);
  }
  out.targets[i] = t;
  out.can_have.enemies = e;
  return out;
}
function gedActive() {
  const m = gedMapName();
  if (!m) return false;
  if (GED.mode === "enemies") return !!EM.open && m === EM.name;
  if (GED.mode === "silver") return typeof SV !== "undefined" && !!SV.open && EM.name === m;
  return false;
}
function gedGatesVisible() {
  const m = gedMapName();
  if (!m) return false;
  if (EM.open && EM.gshow && m === EM.name) return true;
  if (GED.mode === "silver" && typeof SV !== "undefined" && SV.open && EM.name === m) return true;
  return false;
}
function gedMatchesMap(id, rec, mapName) {
  if (!rec || !mapName) return false;
  const fam = undoBase(mapName);
  const gm = rec.map || "";
  if (!gm) return false;
  if (gm !== mapName && gm !== fam && undoBase(gm) !== mapName) return false;
  if (mapName !== fam) {
    const slash = id.indexOf("/");
    if (slash > 0) {
      const prefix = id.slice(0, slash);
      if (undoBase(prefix) === fam && prefix !== fam && prefix !== mapName) return false;
    }
    const w = id.startsWith("extra/") ? gedTarget(rec) : gedWall(rec);
    if (w && w.map) return w.map === mapName;
  }
  return true;
}
function gedAllGates() {
  const mapName = gedMapName() || EM.name;
  const out = [];
  const seen = new Set();
  for (const gt of EM.gates || []) {
    if (!gt || !gt.id || seen.has(gt.id)) continue;
    seen.add(gt.id);
    out.push(gt);
  }
  const extra = [];
  for (const [id, rec] of Object.entries(GED.recs || {})) {
    if (seen.has(id) || !gedMatchesMap(id, rec, mapName)) continue;
    if (id.startsWith("extra/") && (!gedTarget(rec) || gedTarget(rec).map !== mapName)) continue;
    seen.add(id);
    extra.push(gedRow(id, rec));
  }
  extra.sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return out.concat(extra);
}
function gedSel() {
  if (!gedGatesVisible()) return null;
  return gedAllGates().find(g => g.id === EM.gsel) || null;
}
function gedPlaneY(gt) {
  const ys = (gt.walls || []).flatMap(w => [w[0][1], w[1][1]]);
  return ys.length ? ys.reduce((a, b) => a + b, 0) / ys.length : 0;
}
function gedPlane(x, y, py) {
  const { o, d: D } = screenRay(frame(), x, y);
  if (Math.abs(D[1]) < 1e-9) return null;
  const t = (py - o[1]) / D[1];
  return t > 0 ? add(o, D, t) : null;
}
function gedPlaneSafe(x, y, py, refPos, maxDist) {
  const { o, d: D } = screenRay(frame(), x, y);
  const dlen = Math.hypot(D[0], D[1], D[2]) || 1;
  if (Math.abs(D[1]) / dlen < 0.03) return null;
  const t = (py - o[1]) / D[1];
  if (!(t > 0)) return null;
  const hit = add(o, D, t);
  if (refPos && maxDist && Math.hypot(hit[0] - refPos[0], hit[2] - refPos[2]) > maxDist) return null;
  return hit;
}
function gedGround(x, y, py) {
  return pickGround(x, y) || gedPlane(x, y, py);
}
const gedPoint = g => [gedR(g[0]), gedR(g[1]), gedR(g[2])];

const gedAxes = z => { const y = z.yaw || 0; return [[Math.cos(y), -Math.sin(y)], [Math.sin(y), Math.cos(y)]]; };
const GED_SIGNS = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
function gedInside(q, x, y) {
  let in_ = false;
  for (let i = 0, j = q.length - 1; i < q.length; j = i++) {
    if ((q[i][1] > y) !== (q[j][1] > y) && x < (q[j][0] - q[i][0]) * (y - q[i][1]) / (q[j][1] - q[i][1]) + q[i][0]) in_ = !in_;
  }
  return in_;
}

async function gedLoad(base, seq) {
  let nextVer = "", nextRevs = {}, nextRecs = {}, nextOff = "";
  try {
    const j = await get("/api/gates?map=" + encodeURIComponent(base));
    nextVer = j.version; nextRevs = j.revs; nextRecs = j.gates; nextOff = "";
  } catch (e) {
    nextOff = `Wall edits are off: ${e.message}`;
  }
  if (seq !== undefined && seq !== GED.loadSeq) return;
  GED.ver = nextVer; GED.revs = nextRevs; GED.recs = nextRecs; GED.off = nextOff;
  GED.drag = null; GED.add = null; GED.mg = ""; GED.mgDown = null; GED.msg = ""; GED.chk = {}; GED.nw = null; GED.nwDown = null; GED.nwMsg = ""; GED.wallSel = null;
}
async function gedReload() {
  const m = EM.name || gedMapName();
  const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(m));
  EM.gates = gj.rows;
  await gedLoad(undoBase(m));
}
async function gedLoadMap(mapName) {
  if (!mapName) return;
  if (GED.loadingFor === mapName) return;
  GED.loadingFor = mapName;
  const seq = ++GED.loadSeq;
  const changed = EM.name !== mapName;
  EM.name = mapName;
  if (changed) {
    EM.gsel = "";
    EM.gates = [];
    EM.gwhy = "";
    GED.filter = "all";
    GED.wallSel = null;
    GED.ptSel = "";
    GED.cp = null;
    GED.nw = null;
    GED.nwOpen = false;
    GED.nwMsg = "";
    if (GED.tryPin && GED.tryPin.map !== mapName) GED.tryPin = null;
    if (EM.placementsFor !== mapName) {
      EM.baseRows = [];
      EM.fillRows = [];
      EM.previewRows = [];
      EM.previewDrop = new Set();
      if (typeof emSyncRows === "function") emSyncRows();
      EM.why = "";
    }
  }
  const base = undoBase(mapName);
  try {
    const gj = await get("/api/enemies/gates?map=" + encodeURIComponent(mapName));
    if (seq !== GED.loadSeq || EM.name !== mapName) return;
    EM.gates = gj.rows || [];
    EM.gwhy = "";
  } catch (e) {
    if (seq !== GED.loadSeq || EM.name !== mapName) return;
    EM.gates = [];
    EM.gwhy = `Gates can't be read: ${e.message}`;
  }
  await gedLoad(base, seq);
  if (seq === GED.loadSeq && GED.loadingFor === mapName) GED.loadingFor = "";
  if (seq !== GED.loadSeq || EM.name !== mapName) return;
  gedRefresh();
  if (typeof touch === "function") touch();
}

async function gedCommit(id, patch, what) {
  const rec = GED.recs[id];
  if (!rec || !GED.ver) throw new Error(GED.off || "this gate's file entry was not read: reload the map");
  if (patch.walls && !patch.walls.length) throw new Error("a gate keeps at least one wall");
  const before = gedWallParts(rec);
  const j = await post("/api/gates/edit", { op: "update", id, version: GED.ver, rev: GED.revs[id], record: gedWallRecord(rec, patch) });
  GED.ver = j.version; GED.revs[id] = j.rev; GED.recs[id] = j.record;
  if (what && j.changed) undoPush(what, [{ kind: "gate", map: undoBase(EM.name || gedMapName()), id, before, after: gedWallParts(j.record), rev: j.rev }]);
  return gedTarget(j.record);
}
async function gedRun(id, patch, what) {
  GED.busy = true;
  let p;
  p = (async () => {
    try {
      await gedCommit(id, patch, what);
      const gt = EM.gates.find(g => g.id === id);
      if (gt && GED.recs[id]) gedAssignRow(gt, id, GED.recs[id]);
      GED.msg = `Saved: ${what}.`;
    } catch (e) {
      let msg = `Not saved: ${e.message}`;
      try { await gedReload(); } catch (e2) { msg += ` (and the gates can't be re-read: ${e2.message})`; }
      GED.msg = msg;
    }
    GED.busy = false;
    if (GED.busyPromise === p) GED.busyPromise = null;
    gedToast(GED.msg); emInfo(); touch();
    if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") window.DevTools.invalidateData();
  })();
  GED.busyPromise = p;
  return p;
}

const gedKey = z => [GED.ver, z.center[0], z.center[2], z.half[0], z.half[1], z.yaw || 0].join(",");
async function gedAsk(gt, key) {
  GED.asking = true;
  const z = gt.zone, q = `id=${encodeURIComponent(gt.id)}&center=${z.center[0]},${z.center[2]}&half=${z.half[0]},${z.half[1]}&yaw=${z.yaw || 0}`;
  try { GED.chk[gt.id] = { key, ...(await get("/api/gates/zone-check?" + q)) }; }
  catch (e) { GED.chk[gt.id] = { key, level: "error", text: `The zone was not checked: ${e.message}` }; }
  GED.asking = false; gedNote();
  const list = $("ged-list") || gedById(gedWrapEl, "ged-list");
  if (list && gedActive()) gedRenderList(list);
  touch();
}
function gedWarn(gt) {
  if (!gt.zone || !GED.ver || !GED.recs[gt.id]) return null;
  const c = GED.chk[gt.id], key = gedKey(gt.zone);
  if (gt.chest) {
    if (!c || c.key !== key) GED.chk[gt.id] = { key, level: "ok", text: "a chest gate has no wall for the zone to cross." };
    return GED.chk[gt.id];
  }
  if ((!c || c.key !== key) && !GED.asking && !(GED.drag && !GED.drag.zone && GED.drag.id === gt.id)) gedAsk(gt, key);
  return c || null;
}
function gedNote() {
  const gt = gedSel();
  if (!gt) return;
  const badObj = gedZoneBad(gt);
  const c = GED.chk[gt.id];
  const bad = !!badObj;
  const box = $("ged-zone-note") || gedById(gedWrapEl, "ged-zone-note");
  if (box && box.dataset.id === gt.id) {
    box.textContent = badObj ? "Warning: " + badObj.text : c ? "Zone: " + c.text : "Zone: checking...";
    box.style.color = bad ? GED_BAD : "";
    box.className = bad ? "" : "soft";
  }
  const banner = $("ged-zone-banner") || gedById(gedWrapEl, "ged-zone-banner");
  if (banner && banner.dataset.id === gt.id) {
    banner.textContent = badObj ? `Zone warning: ${badObj.text}` : "";
    banner.style.display = badObj ? "" : "none";
  }
}

const gizmoDot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const gizmoSub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
function gizmoRay(F, x, y) {
  const r = typeof screenRay === "function"
    ? screenRay(F, x, y)
    : (F.ortho
      ? { o: add(add(F.e, F.r, (x / F.w * 2 - 1) * F.ow), F.u, (1 - y / F.h * 2) * F.oh), d: F.f }
      : { o: F.e, d: add(add(F.f, F.r, (x / F.w * 2 - 1) / F.ax), F.u, (1 - y / F.h * 2) / F.k) });
  const l = Math.hypot(r.d[0], r.d[1], r.d[2]) || 1;
  return { o: r.o, d: [r.d[0] / l, r.d[1] / l, r.d[2] / l] };
}
function gizmoScale(F, origin) {
  if (!F || !origin) return 0;
  const depth = gizmoDot(gizmoSub(origin, F.e), F.f);
  if (depth <= 0.1) return 0;
  return Math.max(1.2, Math.min(25, depth * 0.14));
}
function gizmoAxisT(F, origin, axis, x, y) {
  const r = gizmoRay(F, x, y);
  const w = gizmoSub(r.o, origin);
  const b = gizmoDot(r.d, axis);
  const denom = 1 - b * b;
  if (Math.abs(denom) < 1e-4) return null;
  const dd = gizmoDot(r.d, w), e = gizmoDot(axis, w);
  return (e - b * dd) / denom;
}
function gizmoRingAngle(F, origin, x, y) {
  const r = gizmoRay(F, x, y);
  if (Math.abs(r.d[1]) < 1e-6) return null;
  const t = (origin[1] - r.o[1]) / r.d[1];
  if (t <= 0) return null;
  const hit = add(r.o, r.d, t);
  const dx = hit[0] - origin[0], dz = hit[2] - origin[2];
  if (Math.hypot(dx, dz) < 0.05) return null;
  return Math.atan2(dx, dz);
}
function gizmoSegDist(px, py, ax, ay, bx, by) {
  const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy;
  if (l2 < 1e-6) return Math.hypot(px - ax, py - ay);
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / l2));
  return Math.hypot(px - (ax + dx * t), py - (ay + dy * t));
}
function gizmoRingPts(F, origin, radius) {
  const pts = [];
  for (let i = 0; i <= GIZMO_RING_SEGS; i++) {
    const a = (i / GIZMO_RING_SEGS) * Math.PI * 2;
    pts.push(project(F, [origin[0] + Math.sin(a) * radius, origin[1], origin[2] + Math.cos(a) * radius]));
  }
  return pts;
}
function gizmoPiePts(F, origin, r) {
  const o = project(F, origin);
  if (!o) return null;
  const pts = [o];
  for (let i = 0; i <= 8; i++) {
    const a = (i / 8) * (Math.PI / 2);
    const p = project(F, [origin[0] + Math.cos(a) * r, origin[1], origin[2] + Math.sin(a) * r]);
    if (!p) return null;
    pts.push(p);
  }
  return pts;
}
function gizmoHit(F, origin, x, y, opts) {
  const len = gizmoScale(F, origin);
  if (!len) return null;
  const o = project(F, origin);
  if (!o) return null;
  const k = devicePixelRatio;
  if (Math.hypot(x - o[0], y - o[1]) < 8 * k) return null;
  let best = null, bd = 10 * k;
  for (const ax of GIZMO_AXES) {
    const tip = project(F, add(origin, ax.vec, len));
    if (!tip) continue;
    const d = gizmoSegDist(x, y, o[0], o[1], tip[0], tip[1]);
    if (d < bd) { bd = d; best = { part: ax.part, vec: ax.vec, dist: d }; }
  }
  const gTip = project(F, add(origin, [0, -1, 0], len * 0.45));
  if (gTip) {
    const gd = Math.min(Math.hypot(x - gTip[0], y - gTip[1]), gizmoSegDist(x, y, o[0], o[1], gTip[0], gTip[1]));
    if (gd < bd) { bd = gd; best = { part: "ground", vec: [0, -1, 0], dist: gd }; }
  }
  if (best) return best;
  const pie = gizmoPiePts(F, origin, len * 0.48);
  if (pie && gedInside(pie, x, y)) {
    return { part: "xz", vec: [0, 1, 0], dist: 0 };
  }
  if (opts && opts.rot) {
    const pts = gizmoRingPts(F, origin, len * 0.82);
    let rbd = 9 * k;
    for (let i = 0; i < GIZMO_RING_SEGS; i++) {
      const p1 = pts[i], p2 = pts[i + 1];
      if (!p1 || !p2) continue;
      const d = gizmoSegDist(x, y, p1[0], p1[1], p2[0], p2[1]);
      if (d < rbd) { rbd = d; best = { part: "yaw", vec: [0, 1, 0], dist: d }; }
    }
  }
  return best;
}
function gizmoDraw(F, g, origin, opts) {
  const len = gizmoScale(F, origin);
  if (!len) return;
  const o = project(F, origin);
  if (!o) return;
  const k = devicePixelRatio;
  const active = (opts && opts.active) || "";
  const hover = (opts && opts.hover) || "";
  const pie = gizmoPiePts(F, origin, len * 0.48);
  if (pie) {
    const on = active === "xz", hot = hover === "xz";
    g.fillStyle = on ? "rgba(255,224,102,0.52)" : hot ? "rgba(251,191,36,0.45)" : "rgba(245,158,11,0.28)";
    g.strokeStyle = on ? "#ffe066" : hot ? "#fde68a" : "#fbbf24";
    g.lineWidth = (on ? 2.5 : hot ? 2 : 1.5) * k;
    g.setLineDash([]);
    g.beginPath();
    pie.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1]));
    g.closePath();
    g.fill();
    g.stroke();
  }
  if (opts && opts.rot) {
    const r = len * 0.82;
    const pts = gizmoRingPts(F, origin, r);
    const on = active === "yaw", hot = hover === "yaw";
    g.strokeStyle = on ? "#ffe066" : hot ? "#9be7ff" : "#3fd0ff";
    g.lineWidth = (on ? 3 : hot ? 2.5 : 2) * k;
    g.setLineDash([]);
    g.beginPath();
    let started = false;
    for (const p of pts) {
      if (!p) { started = false; continue; }
      if (!started) { g.moveTo(p[0], p[1]); started = true; }
      else g.lineTo(p[0], p[1]);
    }
    g.stroke();
    const yaw = opts.yaw || 0;
    const fp = project(F, [origin[0] + Math.sin(yaw) * r, origin[1], origin[2] + Math.cos(yaw) * r]);
    const ft = project(F, [origin[0] + Math.sin(yaw) * (r * 1.18), origin[1], origin[2] + Math.cos(yaw) * (r * 1.18)]);
    if (fp) {
      if (ft) {
        g.strokeStyle = on ? "#ffe066" : "#fff";
        g.lineWidth = 2 * k;
        g.beginPath(); g.moveTo(fp[0], fp[1]); g.lineTo(ft[0], ft[1]); g.stroke();
      }
      gedDot(g, fp, on ? 5.5 : 4.5, on ? "#ffe066" : hot ? "#9be7ff" : "#3fd0ff", false);
    }
  }
  const gTip = project(F, add(origin, [0, -1, 0], len * 0.45));
  if (gTip) {
    const on = active === "ground", hot = hover === "ground";
    const col = on ? "#ffe066" : hot ? "#99f6e4" : "#2dd4bf";
    g.strokeStyle = col;
    g.fillStyle = col;
    g.lineWidth = (on ? 3 : hot ? 2.5 : 2) * k;
    g.setLineDash([]);
    g.beginPath(); g.moveTo(o[0], o[1]); g.lineTo(gTip[0], gTip[1]); g.stroke();
    const dx = gTip[0] - o[0], dy = gTip[1] - o[1], l = Math.hypot(dx, dy);
    if (l > 3 * k) {
      const ux = dx / l, uy = dy / l, hl = 7 * k, hw = 4 * k;
      g.beginPath();
      g.moveTo(gTip[0], gTip[1]);
      g.lineTo(gTip[0] - ux * hl - uy * hw, gTip[1] - uy * hl + ux * hw);
      g.lineTo(gTip[0] - ux * hl + uy * hw, gTip[1] - uy * hl - ux * hw);
      g.closePath();
      g.fill();
      g.beginPath();
      g.moveTo(gTip[0] - uy * 6 * k, gTip[1] + ux * 6 * k);
      g.lineTo(gTip[0] + uy * 6 * k, gTip[1] - ux * 6 * k);
      g.stroke();
    }
  }
  for (const ax of GIZMO_AXES) {
    const tip = project(F, add(origin, ax.vec, len));
    if (!tip) continue;
    const on = active === ax.part, hot = hover === ax.part;
    const col = on ? "#ffe066" : hot ? ax.hot : ax.color;
    g.strokeStyle = col;
    g.fillStyle = col;
    g.lineWidth = (on ? 3.5 : hot ? 3 : 2.5) * k;
    g.setLineDash([]);
    g.beginPath(); g.moveTo(o[0], o[1]); g.lineTo(tip[0], tip[1]); g.stroke();
    const dx = tip[0] - o[0], dy = tip[1] - o[1], l = Math.hypot(dx, dy);
    if (l > 4 * k) {
      const ux = dx / l, uy = dy / l, hl = 9 * k, hw = 4.5 * k;
      g.beginPath();
      g.moveTo(tip[0], tip[1]);
      g.lineTo(tip[0] - ux * hl - uy * hw, tip[1] - uy * hl + ux * hw);
      g.lineTo(tip[0] - ux * hl + uy * hw, tip[1] - uy * hl - ux * hw);
      g.closePath();
      g.fill();
      if (typeof g.fillText === "function") {
        g.font = `700 ${10 * k}px system-ui, sans-serif`;
        g.textAlign = "center";
        g.textBaseline = "middle";
        g.strokeStyle = "#000";
        g.lineWidth = 3 * k;
        const lx = tip[0] + ux * 10 * k, ly = tip[1] + uy * 10 * k;
        if (typeof g.strokeText === "function") g.strokeText(ax.label, lx, ly);
        g.fillStyle = col;
        g.fillText(ax.label, lx, ly);
      }
    }
  }
}

function gedWallMid(w) {
  return typeof emWallSpan === "function"
    ? emWallSpan(w).mid
    : [(w[0][0] + w[1][0]) / 2, w[0][1], (w[0][2] + w[1][2]) / 2];
}
function gedDrawWallPreview(F, g, p1, p2) {
  if (typeof emWallSpan !== "function") return null;
  const s = emWallSpan([p1, p2]);
  if (s.len <= 0.05) return s;
  const k = devicePixelRatio;
  const te0 = emUp(s.e0, 3), te1 = emUp(s.e1, 3);
  const quad = [s.e0, s.e1, te1, te0].map(v => project(F, v));
  if (quad.every(Boolean)) {
    g.fillStyle = "rgba(255,224,102,0.20)";
    g.beginPath(); quad.forEach((q, i) => i ? g.lineTo(q[0], q[1]) : g.moveTo(q[0], q[1])); g.closePath(); g.fill();
  }
  g.setLineDash([]);
  g.strokeStyle = "#ffe066"; g.lineWidth = 2 * k;
  emLine(F, g, s.e0, s.e1); emLine(F, g, te0, te1);
  for (let pi = 0; pi <= s.n; pi++) {
    const off = pi * 4.0;
    const b = [s.e0[0] + s.dx * off, s.y, s.e0[2] + s.dz * off];
    emLine(F, g, b, emUp(b, 3));
  }
  return s;
}
function gedWallAngle(w) {
  return Math.atan2(w[1][0] - w[0][0], w[1][2] - w[0][2]);
}
function gedWallPanels(w) {
  const len = Math.hypot(w[1][0] - w[0][0], w[1][2] - w[0][2]);
  return Math.max(1, Math.ceil(len / 4.0));
}
function gedWallWithPanels(w, panels) {
  const n = Math.max(1, Math.round(panels));
  const dx = w[1][0] - w[0][0], dz = w[1][2] - w[0][2];
  const len = Math.hypot(dx, dz) || 1;
  const ux = dx / len, uz = dz / len;
  const dist = n * 4.0 - 0.02;
  return [
    w[0].slice(),
    [gedR(w[0][0] + ux * dist), w[0][1], gedR(w[0][2] + uz * dist)],
  ];
}
function gedWallTip(w) {
  if (typeof emWallSpan === "function") return emWallSpan(w).e1;
  return [w[1][0], w[0][1], w[1][2]];
}
function gedWallSelValid(gt) {
  const ws = GED.wallSel;
  if (!gt || !ws || ws.id !== gt.id || !Array.isArray(gt.walls)) return null;
  if (!gt.walls[ws.wi] || !gt.walls[ws.wi][0]) return null;
  return { id: ws.id, wi: ws.wi, end: 0 };
}
function gedWallSelPos(gt, ws) {
  return gt.walls[ws.wi][0];
}
function gedPlaytestOf(gt) {
  if (!gt) return null;
  if (gt.playtest && Array.isArray(gt.playtest.pos)) return gt.playtest;
  return gedAutoPlaytest(gt);
}
function gedHitCamera(F, gt, x, y) {
  if (!gt || !gt.cameras) return null;
  const lim = 16 * devicePixelRatio;
  for (const kind of ["trigger", "unlock"]) {
    const cam = gt.cameras[kind];
    if (!cam || !Array.isArray(cam.pos)) continue;
    const p = project(F, cam.pos);
    if (p && Math.hypot(p[0] - x, p[1] - y) < lim) return { id: gt.id, cam: kind, mode: "cam", view: cam };
  }
  return null;
}

function gedHandle(x, y) {
  if (GED.mg || (typeof emPlacing === "function" && emPlacing())) return null;
  const gt = gedSel();
  if (!gt || !GED.recs[gt.id]) return null;
  const F = frame(), lim = 10 * devicePixelRatio;
  const camHit = gedHitCamera(F, gt, x, y);
  if (camHit) return camHit;
  const pt = gedPlaytestOf(gt);
  const hadCustomPt = !!(gt.playtest && Array.isArray(gt.playtest.pos));
  if (pt && GED.ptSel === gt.id) {
    const gh = gizmoHit(F, pt.pos, x, y, { rot: true });
    if (gh) {
      const from = gedCopy(pt);
      if (gh.part === "ground") return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "ground", part: "ground", from, moved: false };
      if (gh.part === "xz") {
        const g0 = gedPlaneSafe(x, y, pt.pos[1], pt.pos, 60);
        return g0 ? { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "xz", part: "xz", from, start: g0, moved: false } : null;
      }
      if (gh.part === "yaw") return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "turn", part: "yaw", from, a0: gizmoRingAngle(F, pt.pos, x, y), moved: false };
      return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "axis", part: gh.part, axis: gh.vec, from, t0: gizmoAxisT(F, pt.pos, gh.vec, x, y), moved: false };
    }
  }
  if (pt) {
    const pp = project(F, pt.pos);
    const ptop = project(F, [pt.pos[0], pt.pos[1] + 2.0, pt.pos[2]]);
    const d1 = pp ? Math.hypot(pp[0] - x, pp[1] - y) : 1e9;
    const d2 = ptop ? Math.hypot(ptop[0] - x, ptop[1] - y) : 1e9;
    if (Math.min(d1, d2) < 12 * devicePixelRatio) {
      if (GED.ptSel !== gt.id) {
        return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "select", part: "select", from: gedCopy(pt), moved: false };
      }
      const g0 = gedPlaneSafe(x, y, pt.pos[1], pt.pos, 40);
      if (!g0) return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "select", part: "select", from: gedCopy(pt), moved: false };
      return { id: gt.id, playtest: true, hadCustom: hadCustomPt, mode: "xz", part: "xz", from: gedCopy(pt), start: g0, moved: false };
    }
  }
  const ws = gedWallSelValid(gt);
  if (ws) {
    const wpt = gedWallSelPos(gt, ws);
    const gh = gizmoHit(F, wpt, x, y, { rot: true });
    if (gh) {
      if (gh.part === "ground") return { id: gt.id, wi: ws.wi, end: 0, mode: "ground", part: "ground", from: gedCopy(gt.walls), moved: false };
      if (gh.part === "xz") {
        const g0 = gedPlaneSafe(x, y, wpt[1], wpt, 80);
        return g0 ? { id: gt.id, wi: ws.wi, end: 0, mode: "xz", part: "xz", from: gedCopy(gt.walls), start: g0, moved: false } : null;
      }
      if (gh.part === "yaw") {
        return { id: gt.id, wi: ws.wi, end: 0, mode: "turn", part: "yaw", from: gedCopy(gt.walls), a0: gizmoRingAngle(F, wpt, x, y), moved: false };
      }
      return {
        id: gt.id, wi: ws.wi, end: 0, mode: "axis", part: gh.part, axis: gh.vec,
        from: gedCopy(gt.walls), t0: gizmoAxisT(F, wpt, gh.vec, x, y), moved: false,
      };
    }
  }
  let best = null, bd = lim;
  (gt.walls || []).forEach((w, wi) => {
    const p0 = project(F, w[0]);
    if (p0) {
      const d0 = Math.hypot(p0[0] - x, p0[1] - y);
      if (d0 < bd) {
        bd = d0;
        const already = ws && ws.wi === wi;
        const g0 = already ? gedPlaneSafe(x, y, w[0][1], w[0], 60) : null;
        best = g0
          ? { id: gt.id, wi, end: 0, mode: "xz", part: "xz", from: gedCopy(gt.walls), start: g0, moved: false }
          : { id: gt.id, wi, end: 0, mode: "select", part: "select", from: gedCopy(gt.walls), moved: false };
      }
    }
    const tip = gedWallTip(w), p1 = project(F, tip);
    if (p1) {
      const d1 = Math.hypot(p1[0] - x, p1[1] - y);
      if (d1 < bd) {
        bd = d1;
        best = { id: gt.id, wi, end: 1, mode: "len", part: "len", from: gedCopy(gt.walls), moved: false };
      }
    }
  });
  if (best || !gt.zone) return best;
  const z = gt.zone, from = gedCopy(z), base = { id: gt.id, zone: true, from, moved: false };
  emZone(z).forEach((c, i) => {
    const p = project(F, c); if (!p) return;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = { ...base, mode: "corner", corner: i }; }
  });
  if (best) return best;
  const gh = gizmoHit(F, z.center, x, y, { rot: true });
  if (gh) {
    if (gh.part === "ground") return { ...base, mode: "ground", part: "ground" };
    if (gh.part === "xz") {
      const g0 = gedPlaneSafe(x, y, z.center[1], z.center, 80);
      return g0 ? { ...base, mode: "move", part: "xz", start: g0 } : null;
    }
    if (gh.part === "yaw") {
      return { ...base, mode: "turn", part: "yaw", a0: gizmoRingAngle(F, z.center, x, y) };
    }
    return { ...base, mode: "axis", part: gh.part, axis: gh.vec, t0: gizmoAxisT(F, z.center, gh.vec, x, y) };
  }
  if (emPlacing() || emPick(x, y)) return null;
  const floor = emZone(z).map(c => project(F, c)), top = emZone(z).map(c => project(F, emUp(c, z.height)));
  if ((floor.every(Boolean) && gedInside(floor, x, y)) || (top.every(Boolean) && gedInside(top, x, y))) {
    const g = gedPlane(x, y, z.center[1]);
    if (g) return { ...base, mode: "move", start: g };
  }
  return null;
}
function gedZoneDrag(dr, g, shiftKey) {
  const gt = EM.gates.find(x => x.id === dr.id); if (!gt) return;
  const f = dr.from, z = gedCopy(f), [u, v] = gedAxes(f);
  if (dr.mode === "move") {
    z.center = [gedR(f.center[0] + g[0] - dr.start[0]), f.center[1], gedR(f.center[2] + g[2] - dr.start[2])];
    z.yaw = f.yaw || 0;
  } else if (dr.mode === "turn") {
    const dx = g[0] - f.center[0], dz = g[2] - f.center[2];
    if (Math.hypot(dx, dz) < 0.2) return;
    let yaw = typeof dr.a0 === "number" ? (f.yaw || 0) + (Math.atan2(dx, dz) - dr.a0) : Math.atan2(dx, dz);
    yaw = ((yaw + Math.PI) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI) - Math.PI;
    if (shiftKey) {
      const step = Math.PI / 12;
      yaw = Math.round(yaw / step) * step;
    }
    z.yaw = gedR(yaw);
  } else {
    const s = GED_SIGNS[(dr.corner + 2) % 4], o = [f.center[0] + s[0] * f.half[0] * u[0] + s[1] * f.half[1] * v[0], f.center[2] + s[0] * f.half[0] * u[1] + s[1] * f.half[1] * v[1]];
    const own = GED_SIGNS[dr.corner];
    const dx = g[0] - o[0], dz = g[2] - o[1];
    let a = dx * u[0] + dz * u[1], b = dx * v[0] + dz * v[1];
    a = (Math.sign(a) || own[0]) * Math.max(Math.abs(a), 1); b = (Math.sign(b) || own[1]) * Math.max(Math.abs(b), 1);
    z.half = [gedR(Math.abs(a) / 2), gedR(Math.abs(b) / 2)];
    z.center = [gedR(o[0] + (a * u[0] + b * v[0]) / 2), f.center[1], gedR(o[1] + (a * u[1] + b * v[1]) / 2)];
    z.yaw = f.yaw || 0;
  }
  gt.zone = z; dr.moved = true;
}
function gedAddOff() { if (GED.add) { GED.add = null; GED.mouse = null; gedCursor(""); } }
function gedRestoreDrag() {
  if (GED.raf) { cancelAnimationFrame(GED.raf); GED.raf = 0; }
  const dr = GED.drag;
  if (!dr) return null;
  const gt = gedAllGates().find(g => g.id === dr.id) || EM.gates.find(g => g.id === dr.id);
  if (gt && dr.from) {
    if (dr.playtest) gt.playtest = dr.hadCustom ? gedCopy(dr.from) : null;
    else if (dr.zone) gt.zone = gedCopy(dr.from);
    else gt.walls = gedCopy(dr.from);
  }
  GED.drag = null;
  GED.mouse = null;
  gedCursor("");
  return dr;
}
function gedCancelTools() {
  gedDisarmDel();
  gedRestoreDrag();
  GED.down = null; GED.mouse = null; GED.hover = null;
  gedAddOff();
  GED.mg = ""; GED.mgDown = null;
  GED.nw = null; GED.nwDown = null; GED.nwMsg = ""; GED.nwOpen = false; GED.cp = null;
  GED.msg = "";
  gedCursor("");
  if ($("ged-new") || gedNewEl) gedNewShow();
  gedHudShow();
}
function gedMove() {
  GED.raf = 0;
  const m = GED.mouse; if (!m) return;
  const dr = GED.drag;
  if (dr && dr.playtest) {
    if (dr.mode === "select") return;
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const pt = gedCopy(dr.from);
    if (dr.mode === "axis") {
      const t = gizmoAxisT(frame(), dr.from.pos, dr.axis, m[0], m[1]);
      if (t === null || dr.t0 === null) return;
      let delta = t - dr.t0;
      if (GED.shift) delta = Math.round(delta * 2) / 2;
      pt.pos = [gedR(dr.from.pos[0] + dr.axis[0] * delta), gedR(dr.from.pos[1] + dr.axis[1] * delta), gedR(dr.from.pos[2] + dr.axis[2] * delta)];
      dr.delta = delta;
    } else if (dr.mode === "xz") {
      const g = gedPlaneSafe(m[0], m[1], dr.from.pos[1], dr.from.pos, 150);
      if (!g) return;
      let dx = g[0] - dr.start[0], dz = g[2] - dr.start[2];
      if (Math.hypot(dx, dz) > 150) return;
      if (GED.shift) { dx = Math.round(dx * 2) / 2; dz = Math.round(dz * 2) / 2; }
      pt.pos = [gedR(dr.from.pos[0] + dx), dr.from.pos[1], gedR(dr.from.pos[2] + dz)];
    } else if (dr.mode === "turn") {
      const ang = gizmoRingAngle(frame(), dr.from.pos, m[0], m[1]);
      if (ang === null || typeof dr.a0 !== "number") return;
      let yaw = (dr.from.yaw || 0) * Math.PI / 180 + (ang - dr.a0);
      if (GED.shift) yaw = Math.round(yaw / (Math.PI / 12)) * (Math.PI / 12);
      pt.yaw = gedR(((yaw * 180 / Math.PI) % 360 + 360) % 360);
    }
    gt.playtest = pt; dr.moved = true;
  } else if (dr && dr.zone && dr.mode === "axis") {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const t = gizmoAxisT(frame(), dr.from.center, dr.axis, m[0], m[1]);
    if (t === null || dr.t0 === null) return;
    let delta = t - dr.t0;
    if (GED.shift) delta = Math.round(delta * 2) / 2;
    const z = gedCopy(dr.from);
    z.center = [
      gedR(dr.from.center[0] + dr.axis[0] * delta),
      gedR(dr.from.center[1] + dr.axis[1] * delta),
      gedR(dr.from.center[2] + dr.axis[2] * delta),
    ];
    gt.zone = z; dr.moved = true; dr.delta = delta;
  } else if (dr && dr.zone) {
    const g = gedPlane(m[0], m[1], dr.from.center[1]);
    if (g) gedZoneDrag(dr, g, GED.shift);
  } else if (dr && dr.mode === "select") {
    return;
  } else if (dr && dr.mode === "axis") {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const orig = dr.from[dr.wi][0];
    const t = gizmoAxisT(frame(), orig, dr.axis, m[0], m[1]);
    if (t === null || dr.t0 === null) return;
    let delta = t - dr.t0;
    if (GED.shift) delta = Math.round(delta * 2) / 2;
    const w0 = dr.from[dr.wi][0], w1 = dr.from[dr.wi][1];
    const ny = gedR(w0[1] + dr.axis[1] * delta);
    gt.walls[dr.wi][0] = [gedR(w0[0] + dr.axis[0] * delta), ny, gedR(w0[2] + dr.axis[2] * delta)];
    gt.walls[dr.wi][1] = [gedR(w1[0] + dr.axis[0] * delta), ny, gedR(w1[2] + dr.axis[2] * delta)];
    dr.moved = true; dr.delta = delta;
  } else if (dr && dr.mode === "xz") {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const orig = dr.from[dr.wi][0];
    const g = gedPlaneSafe(m[0], m[1], orig[1], orig, 150);
    if (!g) return;
    let dx = g[0] - dr.start[0], dz = g[2] - dr.start[2];
    if (Math.hypot(dx, dz) > 150) return;
    if (GED.shift) { dx = Math.round(dx * 2) / 2; dz = Math.round(dz * 2) / 2; }
    const w0 = dr.from[dr.wi][0], w1 = dr.from[dr.wi][1];
    gt.walls[dr.wi][0] = [gedR(w0[0] + dx), w0[1], gedR(w0[2] + dz)];
    gt.walls[dr.wi][1] = [gedR(w1[0] + dx), w0[1], gedR(w1[2] + dz)];
    dr.moved = true;
  } else if (dr && dr.mode === "turn") {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const w0 = dr.from[dr.wi][0];
    const ang = gizmoRingAngle(frame(), w0, m[0], m[1]);
    if (ang === null || typeof dr.a0 !== "number") return;
    const baseYaw = gedWallAngle(dr.from[dr.wi]);
    let yaw = baseYaw + (ang - dr.a0);
    if (GED.shift) yaw = Math.round(yaw / (Math.PI / 12)) * (Math.PI / 12);
    const len = gedWallPanels(dr.from[dr.wi]) * 4.0 - 0.02;
    gt.walls[dr.wi][0] = w0.slice();
    gt.walls[dr.wi][1] = [gedR(w0[0] + Math.sin(yaw) * len), w0[1], gedR(w0[2] + Math.cos(yaw) * len)];
    dr.moved = true; dr.yaw = yaw;
  } else if (dr && dr.mode === "len") {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const w0 = dr.from[dr.wi][0], w1 = dr.from[dr.wi][1];
    const g = gedPlaneSafe(m[0], m[1], w0[1], w0, 200);
    if (!g) return;
    const dx = w1[0] - w0[0], dz = w1[2] - w0[2];
    const baseLen = Math.hypot(dx, dz) || 1;
    const ux = dx / baseLen, uz = dz / baseLen;
    const proj = (g[0] - w0[0]) * ux + (g[2] - w0[2]) * uz;
    const panels = Math.max(1, Math.min(30, Math.round(proj / 4.0)));
    if (panels === gedWallPanels(dr.from[dr.wi])) return;
    gt.walls[dr.wi] = gedWallWithPanels(dr.from[dr.wi], panels);
    dr.moved = true; dr.panels = panels;
  } else if (dr) {
    const gt = EM.gates.find(g => g.id === dr.id); if (!gt) return;
    const old = gt.walls[dr.wi][dr.end], g = gedGround(m[0], m[1], old[1]);
    if (!g) return;
    gt.walls[dr.wi][dr.end] = gedPoint(g); dr.moved = true;
  }
  touch();
}
function gedSnapEntityToGround(h) {
  const gt = EM.gates.find(g => g.id === h.id); if (!gt) return;
  if (h.playtest) {
    const pt = gedCopy(h.from);
    const hit = gedSnapGround(pt.pos[0], pt.pos[2], pt.pos[1], true);
    if (!hit) { gedToast("No ground found beneath playtest point."); return; }
    pt.pos = gedPoint(hit);
    gt.playtest = pt;
    gedRun(gt.id, { playtest: pt }, "snapped playtest spawn to ground");
    return;
  }
  if (h.zone) {
    const z = gedCopy(h.from);
    const hit = gedSnapGround(z.center[0], z.center[2], z.center[1], true);
    if (!hit) { gedToast("No ground found beneath trigger zone."); return; }
    z.center = [z.center[0], gedR(hit[1]), z.center[2]];
    gt.zone = z;
    gedRun(gt.id, { zone: z }, "snapped trigger zone to ground");
    return;
  }
  const ws = gedCopy(h.from);
  const p = ws[h.wi][0], hit = gedSnapGround(p[0], p[2], p[1], true);
  if (!hit) { gedToast("No ground found beneath wall."); return; }
  ws[h.wi][0] = gedPoint(hit);
  ws[h.wi][1][1] = ws[h.wi][0][1];
  gt.walls = ws;
  gedRun(gt.id, { walls: ws }, `snapped wall ${h.wi + 1} to ground`);
}
function gedJumpToCamera(view, label) {
  if (!view || !Array.isArray(view.pos) || typeof S === "undefined") return;
  if (typeof setFov === "function") setFov(50);
  S.mode = "fly";
  S.t = view.pos.slice();
  S.yaw = view.yaw || 0;
  S.pitch = view.pitch || 0;
  if (typeof modeShow === "function") modeShow();
  if (typeof changed === "function") changed();
  gedToast(`Viewing ${label} camera POV (FOV 50°)`);
}
function gedQueue(e) { GED.mouse = gedAt(e); if (!GED.raf) GED.raf = requestAnimationFrame(gedMove); }
const GED_WHAT = { move: "moved the trigger zone", axis: "moved the trigger zone", corner: "resized the trigger zone", turn: "rotated the trigger zone" };

$("gl").addEventListener("pointerdown", e => {
  GED.down = [e.clientX, e.clientY, e.button];
  GED.shift = !!e.shiftKey;
  if (e.button !== 0 || GED.busy || GED.add || GED.nw || GED.mg || (typeof emPlacing === "function" && emPlacing()) || !gedGatesVisible()) return;
  const h = gedHandle(...gedAt(e));
  if (!h) return;
  if (h.mode === "cam") {
    e.stopImmediatePropagation(); e.preventDefault(); emDown = null;
    gedJumpToCamera(h.view, h.cam);
    return;
  }
  if (h.mode === "ground") {
    e.stopImmediatePropagation(); e.preventDefault(); emDown = null;
    gedSnapEntityToGround(h);
    return;
  }
  if (h.playtest) { GED.ptSel = h.id; GED.wallSel = null; }
  else if (!h.zone) { GED.wallSel = { id: h.id, wi: h.wi, end: 0 }; GED.ptSel = ""; }
  else { GED.ptSel = ""; }
  GED.drag = h; emDown = null; GED.mouse = gedAt(e);
  gedCursor("grabbing");
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
  e.stopImmediatePropagation(); e.preventDefault(); $("gl").focus();
  touch();
}, true);
$("gl").addEventListener("pointermove", e => {
  GED.shift = !!e.shiftKey;
  if (GED.drag) {
    gedCursor("grabbing");
    gedQueue(e);
    e.stopImmediatePropagation();
    return;
  }
  if (GED.add || GED.nw) {
    gedCursor("crosshair");
    GED.mouse = gedAt(e);
    touch();
    return;
  }
  if (typeof MV !== "undefined" && MV.aim) {
    gedCursor("crosshair");
    return;
  }
  if (GED.mg) {
    gedCursor("pointer");
    return;
  }
  if (gedGatesVisible() && gedSel()) {
    const prev = gedHoverKey(GED.hover);
    const h = gedHandle(...gedAt(e));
    GED.hover = h;
    gedCursor(h ? "pointer" : "");
    if (gedHoverKey(h) !== prev) touch();
  } else if (GED.hover) {
    GED.hover = null;
    gedCursor("");
    touch();
  } else {
    gedCursor("");
  }
}, true);
$("gl").addEventListener("pointercancel", () => {
  GED.down = null; GED.mgDown = null; GED.nwDown = null;
  if (GED.drag) {
    gedRestoreDrag();
    touch();
  }
}, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.down; GED.down = null;
  if (GED.drag) {
    const dr = GED.drag; GED.drag = null; emDown = null;
    gedCursor("");
    e.stopImmediatePropagation();
    const gt = EM.gates.find(g => g.id === dr.id);
    if (gt && dr.moved && dr.playtest) gedRun(dr.id, { playtest: gedCopy(gt.playtest) }, dr.mode === "turn" ? "rotated playtest spawn" : "moved playtest spawn");
    else if (gt && dr.moved && dr.zone) gedRun(dr.id, { zone: gedCopy(gt.zone) }, GED_WHAT[dr.mode]);
    else if (gt && dr.moved) gedRun(dr.id, { walls: gedCopy(gt.walls) }, dr.mode === "turn" ? `rotated wall ${dr.wi + 1}` : dr.mode === "len" ? `set wall ${dr.wi + 1} length to ${dr.panels} panels` : `moved wall ${dr.wi + 1}`);
    else touch();
    return;
  }
  const gt = GED.add && gedSel();
  if (GED.add && (!gt || gt.id !== GED.add.id)) { gedAddOff(); gedHudShow(); return; }
  if (!gt || !d || d[2] !== 0 || e.button !== 0 || Math.abs(e.clientX - d[0]) + Math.abs(e.clientY - d[1]) >= 4) return;
  e.stopImmediatePropagation(); emDown = null; drag = null;
  const [x, y] = gedAt(e), g = gedGround(x, y, GED.add.p1 ? GED.add.p1[1] : gedPlaneY(gt));
  if (!g) { GED.msg = "No floor there: click on the floor."; emInfo(); touch(); return; }
  if (!GED.add.p1) { GED.add.p1 = gedPoint(g); GED.msg = "Click the second end of the new wall."; emInfo(); gedHudShow(); touch(); return; }
  const p2 = gedPoint(g), p1 = GED.add.p1;
  if (Math.hypot(p2[0] - p1[0], p2[2] - p1[2]) < 0.1) { GED.msg = "That is the same spot: click somewhere else for the second end."; emInfo(); touch(); return; }
  gedAddOff();
  gedHudShow();
  gedRun(gt.id, { walls: [...gedCopy(gt.walls), [p1, p2]] }, `added wall ${gt.walls.length + 1}`);
}, true);
window.addEventListener("keydown", e => {
  if (e.key !== "Escape" || gedTyping(e)) return;
  if ($("em-ctx")) {
    if (typeof emCtxClose === "function") emCtxClose();
    e.stopImmediatePropagation();
    return;
  }
  if (gedDisarmDel()) {
    gedRefresh();
    e.stopImmediatePropagation();
    return;
  }
  if (GED.drag) {
    const dr = gedRestoreDrag();
    GED.msg = dr.playtest ? "Playtest change cancelled." : dr.zone ? "Zone change cancelled." : "Wall change cancelled.";
    emInfo(); gedHudShow(); touch();
    e.stopImmediatePropagation();
    return;
  }
  if (GED.add) {
    gedAddOff(); GED.msg = "Add wall cancelled."; emInfo(); gedHudShow(); touch();
    e.stopImmediatePropagation();
    return;
  }
  if (GED.nw) {
    gedNewOff("New gate cancelled.");
    e.stopImmediatePropagation();
    return;
  }
  if (GED.mg) {
    gedMgOff("Stopped managing guards.");
    e.stopImmediatePropagation();
    return;
  }
  if (GED.cp) {
    gedChestOff("Chest picker closed.");
    e.stopImmediatePropagation();
    return;
  }
  if (typeof MV !== "undefined" && MV.aim) {
    const a = MV.aim; MV.aim = null;
    const r = EM.rows.find(x => x.id === a.id);
    if (r) r.rot_y = a.raw;
    if (typeof emSay === "function") emSay("Aim cancelled.");
    if (typeof mvRefresh === "function") mvRefresh();
    gedHudShow();
    e.stopImmediatePropagation();
    return;
  }
  if (typeof EM !== "undefined" && EM.open && (EM.sel.size || EM.hi)) {
    if (EM.sel.size) { EM.sel = new Set(); EM.said = null; emShow(); }
    else { EM.hi = ""; emShow(); touch(); }
    e.stopImmediatePropagation();
    return;
  }
  if (typeof MV !== "undefined" && typeof mvRows === "function" && mvRows().length) {
    mvClear();
    e.stopImmediatePropagation();
    return;
  }
  if (typeof EM !== "undefined" && EM.gsel && gedGatesVisible()) {
    EM.gsel = "";
    emInfo(); touch();
    e.stopImmediatePropagation();
  }
});

const GED_READS = ["Dead", "Logic_Alive"];
const GED_MG = "#00e5ff";
function gedWatchedBy(id, exceptId) {
  if (!id) return "";
  for (const [gid, rec] of Object.entries(GED.recs || {})) {
    if (gid === exceptId || !rec || !Array.isArray(rec.watches)) continue;
    if (rec.watches.some(w => (typeof w === "string" ? w : w && w.placement) === id)) return gid;
  }
  return "";
}
function gedCanGuard(r, gid) {
  return r.fill === undefined && !r.draft && (!r.gate || r.gate === gid) && !gedWatchedBy(r.id, gid);
}
function gedMg() {
  if (!GED.mg) return null;
  const gt = gedSel();
  if (gt && gt.id === GED.mg) return gt;
  GED.mg = ""; GED.mgDown = null; GED.msg = ""; emInfo(); touch();
  return null;
}
function gedMgSay(text) { GED.msg = text; gedToast(text); emInfo(); touch(); }
function gedMgOff(text) { GED.mg = ""; GED.mgDown = null; GED.msg = text || ""; gedCursor(""); emInfo(); gedHudShow(); touch(); }

async function gedPlacementWrite(id, on, gid, ver, rev) {
  const body = { op: "update", id, version: ver, rev };
  if (on) body.record = { gate: gid }; else { body.record = {}; body.unset = ["gate"]; }
  return post("/api/placements/edit", body);
}

async function gedSetWatches(id, base, version, rev, watches) {
  const j = await post("/api/gates/edit", { op: "update", id, version, rev, record: { watches } });
  gedSync({ id, map: base }, j);
  return j;
}

async function gedRollbackWatches(base, wrote, version) {
  const lost = [];
  let ver = version;
  for (const w of wrote.slice().reverse()) {
    try {
      const j = await gedSetWatches(w.id, base, ver, w.rev, w.before);
      ver = j.version;
    } catch (e) {
      lost.push(`${w.id} (${e.message})`);
    }
  }
  return lost;
}

async function gedDropWatches(base, guards) {
  const ids = new Set(Array.from(guards || [], g => (typeof g === "string" ? g : g && g.id)).filter(Boolean));
  if (!ids.size) return [];
  const gj = await get("/api/gates?map=" + encodeURIComponent(base));
  let ver = gj.version;
  const wrote = [];
  try {
    for (const [gid, cur] of Object.entries(gj.gates || {})) {
      if (!cur || !Array.isArray(cur.watches) || !cur.watches.length) continue;
      const next = cur.watches.filter(w => !ids.has(w && w.placement));
      if (next.length === cur.watches.length) continue;
      const j = await gedSetWatches(gid, base, ver, gj.revs[gid], next);
      ver = j.version;
      if (j.changed) wrote.push({ id: gid, before: cur.watches, after: next, rev: j.rev });
    }
  } catch (e) {
    const lost = await gedRollbackWatches(base, wrote, ver);
    throw new Error(lost.length
      ? `${e.message} (and these gates could not have their watches put back: ${lost.join(", ")}; reload the map and check them)`
      : `${e.message}${wrote.length ? " (the gate watches were put back as they were; nothing changed)" : ""}`);
  }
  return wrote.map(w => ({
    kind: "gate",
    map: base,
    id: w.id,
    before: { watches: w.before },
    after: { watches: w.after },
    rev: w.rev,
  }));
}

async function gedGuardToggle(gt, r) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name || gedMapName());
  const watched = typeof emWatchHas === "function" && emWatchHas(gt, r.id);
  const on = !(r.gate === gid || watched);
  if (!gid.startsWith("extra/gate_")) { gedMgSay("Only a custom gate (extra/gate_NN) can have its guards changed here."); return; }
  if (!GED.recs[gid] || !GED.ver) { gedMgSay(GED.off || "This gate's file entry was not read: reload the map."); return; }
  if (r.fill !== undefined || r.draft) { gedMgSay(`${r.kind} is a preview enemy: preview enemies can't guard a gate.`); return; }
  const other = gedWatchedBy(r.id, gid);
  if (on && other) { gedMgSay(`${r.kind} is already watched by ${other.replace("extra/", "")}.`); return; }
  if (r.gate && r.gate !== gid) { gedMgSay(`${r.kind} already guards ${r.gate.replace("extra/", "")}: manage that gate to release it first.`); return; }
  const label = on ? `made ${r.kind} a guard of ${name}` : `took ${r.kind} off ${name}`;
  GED.busy = true; EM.busy = true; GED.msg = `Saving: ${label}...`; emInfo(); touch();
  let first = null, done = false, bad = "";
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base)), cur = gj.gates[gid];
    if (!cur) throw new Error(`gate ${gid} is no longer in the gate file`);
    if (on) {
      for (const [ogid, orec] of Object.entries(gj.gates || {})) {
        if (ogid !== gid && orec && Array.isArray(orec.watches) && orec.watches.some(w => w && w.placement === r.id)) {
          throw new Error(`${r.kind} is already watched by ${ogid}`);
        }
      }
    }
    const curWatched = Array.isArray(cur.watches) && cur.watches.some(w => w && w.placement === r.id);
    const watches = (cur.watches || []).filter(w => w.placement !== r.id);
    if (on) watches.push({ placement: r.id, reads: GED_READS.slice(), counted: true });
    if (r.origin === "vanilla") {
      if (!on && !curWatched) throw new Error(`${r.kind} no longer guards ${name}`);
    } else {
      const pj = await get("/api/placements?map=" + encodeURIComponent(base)), old = pj.placements.find(x => x.id === r.id);
      if (!old) throw new Error(`enemy ${r.id} is no longer in the file`);
      if (on && old.gate && old.gate !== gid) throw new Error(`${r.kind} now guards ${old.gate}`);
      if (!on && old.gate && old.gate !== gid) throw new Error(`${r.kind} now guards ${old.gate}`);
      if (!on && old.gate !== gid && !curWatched) throw new Error(`${r.kind} no longer guards ${name}`);
      const touchPlacement = on || old.gate === gid;
      if (touchPlacement) {
        first = await gedPlacementWrite(r.id, on, gid, pj.version, pj.revs[r.id]);
        const br = EM.baseRows.find(x => x.id === r.id);
        if (br) { if (on) br.gate = gid; else delete br.gate; }
        if (on) r.gate = gid; else delete r.gate;
        emSyncRows();
      }
    }
    let second = null;
    try {
      second = await gedSetWatches(gid, base, gj.version, gj.revs[gid], watches);
    } catch (e) {
      bad = e.message;
      if (first) {
        try {
          await gedPlacementWrite(r.id, !on, gid, first.version, first.rev);
          const br = EM.baseRows.find(x => x.id === r.id);
          if (br) { if (on) delete br.gate; else br.gate = gid; }
          if (on) delete r.gate; else r.gate = gid;
          emSyncRows();
          bad = `${e.message} (the enemy was put back as it was; nothing changed)`;
        } catch (e2) {
          bad = `${e.message} (and the enemy could not be put back: ${e2.message}; reload the map and check ${r.id})`;
        }
      }
      throw new Error(bad);
    }
    const recs = [];
    if (first) recs.push({ kind: "placement", map: base, id: r.id, before: on ? {} : { gate: gid }, after: on ? { gate: gid } : {}, rev: first.rev });
    if (second.changed) recs.push({ kind: "gate", map: base, id: gid, before: "watches" in cur ? { watches: cur.watches } : {}, after: { watches }, rev: second.rev });
    undoPush(label, recs);
    done = true;
  } catch (e) {
    bad = e.message;
    if (first && !done) { try { await mvReload(); } catch {} }
  }
  GED.busy = false; EM.busy = false;
  GED.msg = done ? `Saved: ${label}.` : `Not saved: ${bad}`;
  gedToast(GED.msg);
  emShow(); emInfo(); touch();
}

$("gl").addEventListener("pointerdown", e => {
  GED.mgDown = null;
  const gt = gedMg();
  if (!gt || e.button !== 0 || GED.busy || EM.busy || UNDO.busy || GED.drag) return;
  const r = emPick(...gedAt(e));
  if (!r) return;
  GED.mgDown = { id: r.id, x: e.clientX, y: e.clientY };
  emDown = null; e.stopImmediatePropagation(); e.preventDefault(); $("gl").focus();
}, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.mgDown; if (!d) return;
  GED.mgDown = null; emDown = null; e.stopImmediatePropagation();
  const gt = gedMg(), r = gt && EM.rows.find(x => x.id === d.id);
  if (!r || Math.abs(e.clientX - d.x) + Math.abs(e.clientY - d.y) >= 4) return;
  gedGuardToggle(gt, r);
}, true);
function gedMgDraw(F, g) {
  const gt = gedMg(); if (!gt) return;
  const k = devicePixelRatio;
  for (const r of EM.rows) {
    if (!emShown(r) || r.fill !== undefined || r.draft) continue;
    const p = project(F, r.pos); if (!p) continue;
    if (r.gate === gt.id || (typeof emWatchHas === "function" && emWatchHas(gt, r.id))) {
      g.fillStyle = GED_MG + "55"; g.strokeStyle = GED_MG; g.lineWidth = 3.5 * k;
      g.beginPath(); g.arc(p[0], p[1], 13 * k, 0, 7); g.fill(); g.stroke();
    } else if (gedCanGuard(r, gt.id)) {
      g.strokeStyle = "#fff"; g.lineWidth = 1.5 * k; g.setLineDash([3 * k, 3 * k]);
      g.beginPath(); g.arc(p[0], p[1], 10 * k, 0, 7); g.stroke(); g.setLineDash([]);
    } else {
      g.strokeStyle = "#8a8f99"; g.fillStyle = "#8a8f9933"; g.lineWidth = 1.5 * k; g.setLineDash([2 * k, 2 * k]);
      g.beginPath(); g.arc(p[0], p[1], 10 * k, 0, 7); g.fill(); g.stroke(); g.setLineDash([]);
    }
  }
}

function gedPillText(g, x, y, text) {
  if (!text || typeof g.fillText !== "function") return;
  const k = devicePixelRatio;
  g.font = `600 ${11 * k}px system-ui, sans-serif`;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.strokeStyle = "#000";
  g.lineWidth = 3.5 * k;
  if (typeof g.strokeText === "function") g.strokeText(text, x, y);
  g.fillStyle = "#ffe066";
  g.fillText(text, x, y);
}

function gedDot(g, p, r, fill, square) {
  const k = devicePixelRatio;
  g.fillStyle = fill; g.strokeStyle = "#000"; g.lineWidth = 1.5 * k; g.beginPath();
  if (square) g.rect(p[0] - r * k, p[1] - r * k, 2 * r * k, 2 * r * k); else g.arc(p[0], p[1], r * k, 0, 7);
  g.fill(); g.stroke();
}
function gedDrawWarn(F, g) {
  const k = devicePixelRatio;
  for (const gt of EM.gates) {
    const c = gedWarn(gt);
    if (!c || c.level === "ok" || !emGateOn(gt)) continue;
    const z = emZone(gt.zone), h = gt.zone.height, pb = z.map(v => project(F, v)), pt = z.map(v => project(F, emUp(v, h)));
    g.strokeStyle = GED_BAD; g.fillStyle = GED_BAD + "40"; g.lineWidth = 2.5 * k; g.setLineDash([]);
    for (const q of [pb, pt]) {
      if (!q.every(Boolean)) continue;
      g.beginPath(); q.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1])); g.closePath(); g.fill(); g.stroke();
    }
    for (let i = 0; i < 4; i++) emLine(F, g, z[i], emUp(z[i], h));
  }
}
function gedDrawTryPin(F, g) {
  const pin = GED.tryPin;
  if (!pin || pin.map !== (gedMapName() || EM.name || "")) return;
  const k = devicePixelRatio;
  const p = project(F, pin.pos);
  const top = project(F, [pin.pos[0], pin.pos[1] + 2.2, pin.pos[2]]);
  if (!p) return;
  if (top) {
    g.strokeStyle = "#4ade80";
    g.lineWidth = 2.5 * k;
    g.setLineDash([]);
    g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(top[0], top[1]); g.stroke();
    gedDot(g, top, 5.5, "#4ade80", false);
    gedPillText(g, top[0], top[1] - 13 * k, "Try spawn");
  }
  gedDot(g, p, 4.5, "#22c55e", false);
}
function gedCamBasis(view) {
  const sy = Math.sin(view.yaw || 0), cy = Math.cos(view.yaw || 0);
  const sp = Math.sin(view.pitch || 0), cp = Math.cos(view.pitch || 0);
  const f = [-sy * cp, sp, -cy * cp];
  const r = [cy, 0, -sy];
  const u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
  return { f, r, u };
}
function gedDrawCamera(F, g, view, label, color, hot) {
  if (!view || !Array.isArray(view.pos)) return;
  const k = devicePixelRatio, pos = view.pos;
  const { f, r, u } = gedCamBasis(view);
  const pt = (df, dr, du) => [
    pos[0] + f[0] * df + r[0] * dr + u[0] * du,
    pos[1] + f[1] * df + r[1] * dr + u[1] * du,
    pos[2] + f[2] * df + r[2] * dr + u[2] * du,
  ];
  const seg = (a, b) => {
    const p1 = project(F, a), p2 = project(F, b);
    if (!p1 || !p2) return;
    g.beginPath(); g.moveTo(p1[0], p1[1]); g.lineTo(p2[0], p2[1]); g.stroke();
  };
  const s = Math.max(0.6, Math.min(2.2, (gizmoScale(F, pos) || 2) * 0.25));
  g.strokeStyle = hot ? "#ffe066" : color;
  g.lineWidth = (hot ? 2.5 : 1.75) * k;
  g.setLineDash([]);
  const bw = 0.55 * s, bh = 0.4 * s, bl = 0.85 * s;
  const b00 = pt(-bl, -bw, -bh), b10 = pt(-bl, bw, -bh), b11 = pt(-bl, bw, bh), b01 = pt(-bl, -bw, bh);
  const f00 = pt(0, -bw, -bh), f10 = pt(0, bw, -bh), f11 = pt(0, bw, bh), f01 = pt(0, -bw, bh);
  for (const [a, b] of [[b00, b10], [b10, b11], [b11, b01], [b01, b00], [f00, f10], [f10, f11], [f11, f01], [f01, f00], [b00, f00], [b10, f10], [b11, f11], [b01, f01]]) seg(a, b);
  const lw = 0.35 * s, lh = 0.26 * s, ll = 0.35 * s;
  const l00 = pt(ll, -lw, -lh), l10 = pt(ll, lw, -lh), l11 = pt(ll, lw, lh), l01 = pt(ll, -lw, lh);
  for (const [a, b] of [[f00, l00], [f10, l10], [f11, l11], [f01, l01], [l00, l10], [l10, l11], [l11, l01], [l01, l00]]) seg(a, b);
  for (const rz of [-0.62 * s, -0.22 * s]) {
    const rr = 0.24 * s, cy = bh + rr;
    let prev = null;
    for (let i = 0; i <= 12; i++) {
      const a = (i / 12) * Math.PI * 2;
      const q = pt(rz + Math.cos(a) * rr, 0, cy + Math.sin(a) * rr);
      if (prev) seg(prev, q);
      prev = q;
    }
  }
  const fd = 4.2 * s, fw = 2.4 * s, fh = 1.5 * s;
  const c00 = pt(fd, -fw, -fh), c10 = pt(fd, fw, -fh), c11 = pt(fd, fw, fh), c01 = pt(fd, -fw, fh);
  if (typeof g.save === "function") g.save();
  if ("globalAlpha" in g) g.globalAlpha = hot ? 0.9 : 0.45;
  g.strokeStyle = hot ? "#ffe066" : color;
  g.lineWidth = (hot ? 2 : 1.25) * k;
  g.setLineDash([6 * k, 5 * k]);
  for (const [a, b] of [[pos, c00], [pos, c10], [pos, c11], [pos, c01], [c00, c10], [c10, c11], [c11, c01], [c01, c00]]) seg(a, b);
  if (typeof g.restore === "function") g.restore();
  g.setLineDash([]);
  const p = project(F, pt(0, 0, bh + 0.65 * s));
  if (p) gedPillText(g, p[0], p[1] - 6 * k, label);
}
function gedDrawPlaytest(F, g, gt, dr, hv) {
  const pt = gedPlaytestOf(gt);
  if (!pt || !Array.isArray(pt.pos)) return;
  const k = devicePixelRatio;
  const p = project(F, pt.pos);
  const top = project(F, [pt.pos[0], pt.pos[1] + 2.0, pt.pos[2]]);
  const yaw = (pt.yaw || 0) * Math.PI / 180;
  const tip = project(F, [pt.pos[0] + Math.sin(yaw) * 2.2, pt.pos[1] + 0.3, pt.pos[2] + Math.cos(yaw) * 2.2]);
  const sel = GED.ptSel === gt.id;
  const hot = hv && hv.playtest;
  const col = sel ? "#ffe066" : hot ? "#86efac" : "#22c55e";
  if (p && top) {
    g.strokeStyle = col; g.lineWidth = 2.5 * k; g.setLineDash([]);
    g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(top[0], top[1]); g.stroke();
    gedDot(g, top, sel ? 6.5 : 5.5, col, false);
    gedPillText(g, top[0], top[1] - 13 * k, gt.playtest ? "Playtest" : "Playtest (auto)");
  }
  if (p && tip) {
    g.strokeStyle = col; g.lineWidth = 2 * k; g.setLineDash([]);
    g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(tip[0], tip[1]); g.stroke();
    gedDot(g, tip, 3.5, col, false);
  }
  if (p) gedDot(g, p, sel ? 5.5 : 4.5, col, true);
  if (sel && GED.recs[gt.id]) {
    gizmoDraw(F, g, pt.pos, {
      rot: true,
      yaw,
      active: dr && dr.playtest ? (dr.mode === "turn" ? "yaw" : dr.mode === "xz" ? "xz" : dr.mode === "axis" ? dr.part : "") : "",
      hover: hv && hv.playtest ? (hv.mode === "turn" ? "yaw" : hv.mode === "xz" ? "xz" : hv.mode === "ground" ? "ground" : hv.mode === "axis" ? hv.part : "") : "",
    });
  }
}
function gedDraw(F, g) {
  gedDrawWarn(F, g);
  gedDrawTryPin(F, g);
  if (GED.mode !== "silver") gedMgDraw(F, g);
  gedNewDraw(F, g);
  const gt = gedSel(); if (!gt) return;
  const dr = GED.drag, hv = !dr && GED.hover && GED.hover.id === gt.id ? GED.hover : null;
  const k = devicePixelRatio;
  if (gt.cameras) {
    if (gt.cameras.trigger) gedDrawCamera(F, g, gt.cameras.trigger, "Trigger cam", "#fb923c", hv && hv.cam === "trigger");
    if (gt.cameras.unlock) gedDrawCamera(F, g, gt.cameras.unlock, "Unlock cam", "#22d3ee", hv && hv.cam === "unlock");
  }
  const zoneLocked = GED.mg === gt.id || (typeof emPlacing === "function" && emPlacing());
  if (!zoneLocked) gedDrawPlaytest(F, g, gt, dr, hv);
  if (gt.chest && gt.chest.pos) {
    const p = project(F, gt.chest.pos);
    if (p) gedDot(g, p, 8, GED_CHEST, true);
  }
  if (gt.zone && GED.recs[gt.id] && !zoneLocked) {
    emZone(gt.zone).forEach((c, i) => {
      const p = project(F, c); if (!p) return;
      const on = dr && dr.zone && dr.mode === "corner" && dr.corner === i;
      const hot = hv && hv.zone && hv.mode === "corner" && hv.corner === i;
      gedDot(g, p, on ? 6.5 : hot ? 6 : 4.5, on ? "#ffe066" : hot ? "#9be7ff" : "#fff", true);
    });
    const z = gt.zone;
    gizmoDraw(F, g, z.center, {
      rot: true,
      yaw: z.yaw || 0,
      active: dr && dr.zone ? (dr.mode === "turn" ? "yaw" : dr.part === "xz" ? "xz" : dr.mode === "axis" ? dr.part : "") : "",
      hover: hv && hv.zone ? (hv.mode === "turn" ? "yaw" : hv.part === "xz" ? "xz" : hv.mode === "ground" ? "ground" : hv.mode === "axis" ? hv.part : "") : "",
    });
    if (dr && dr.zone) {
      const cp = project(F, z.center);
      if (cp) {
        if (dr.mode === "turn") gedPillText(g, cp[0], cp[1] - 16 * k, `${Math.round((z.yaw || 0) * 180 / Math.PI)}°`);
        else if (dr.mode === "axis") gedPillText(g, cp[0], cp[1] - 16 * k, `${dr.part.toUpperCase()} ${(dr.delta || 0) >= 0 ? "+" : ""}${(dr.delta || 0).toFixed(1)}m`);
        else if (dr.mode === "corner" || dr.mode === "move") gedPillText(g, cp[0], cp[1] - 12 * k, `${(2 * z.half[0]).toFixed(1)} × ${(2 * z.half[1]).toFixed(1)}m`);
      }
    }
  }
  const ws = gedWallSelValid(gt);
  (gt.walls || []).forEach((w, wi) => {
    const p0 = project(F, w[0]);
    if (p0) {
      const sel = ws && ws.wi === wi;
      const on = dr && !dr.zone && !dr.playtest && dr.wi === wi && dr.end === 0;
      const hot = hv && !hv.zone && !hv.playtest && hv.wi === wi && hv.end === 0;
      const r = (on ? 7 : sel ? 6.5 : hot ? 6.5 : 5.5) * k;
      g.fillStyle = on || sel ? "#ffe066" : hot ? "#9be7ff" : "#fff";
      g.strokeStyle = "#000"; g.lineWidth = 2 * k;
      g.beginPath(); g.rect(p0[0] - r, p0[1] - r, r * 2, r * 2); g.fill(); g.stroke();
    }
    const tip = gedWallTip(w), p1 = project(F, tip);
    if (p1) {
      const on = dr && !dr.zone && !dr.playtest && dr.wi === wi && dr.mode === "len";
      const hot = hv && !hv.zone && !hv.playtest && hv.wi === wi && hv.mode === "len";
      const r = (on ? 6.5 : hot ? 6 : 4.5) * k;
      g.fillStyle = on ? "#ffe066" : hot ? "#9be7ff" : "rgba(15,23,42,0.85)";
      g.strokeStyle = on ? "#000" : hot ? "#000" : "#ffe066";
      g.lineWidth = 2 * k;
      g.beginPath(); g.arc(p1[0], p1[1], r, 0, Math.PI * 2); g.fill(); g.stroke();
    }
  });
  if (ws && GED.recs[gt.id] && !zoneLocked) {
    const pt = gedWallSelPos(gt, ws);
    const w = gt.walls[ws.wi];
    gizmoDraw(F, g, pt, {
      rot: true,
      yaw: gedWallAngle(w),
      active: dr && !dr.zone && !dr.playtest ? (dr.mode === "turn" ? "yaw" : dr.mode === "xz" ? "xz" : dr.mode === "axis" ? dr.part : "") : "",
      hover: hv && !hv.zone && !hv.playtest ? (hv.mode === "turn" ? "yaw" : hv.mode === "xz" ? "xz" : hv.mode === "ground" ? "ground" : hv.mode === "axis" ? hv.part : "") : "",
    });
    if (dr && !dr.zone && !dr.playtest) {
      const pp = project(F, pt);
      if (pp && dr.mode === "axis") gedPillText(g, pp[0], pp[1] - 16 * k, `${dr.part.toUpperCase()} ${(dr.delta || 0) >= 0 ? "+" : ""}${(dr.delta || 0).toFixed(1)}m (${pt[1].toFixed(1)}y)`);
      else if (pp && dr.mode === "turn") gedPillText(g, pp[0], pp[1] - 16 * k, `${Math.round(((dr.yaw || 0) * 180 / Math.PI + 360) % 360)}°`);
    }
  }
  if (dr && !dr.zone && dr.mode !== "axis" && gt.walls && gt.walls[dr.wi]) {
    const w = gt.walls[dr.wi];
    const m = gedWallMid(w);
    const mp = project(F, [m[0], m[1] + 0.5, m[2]]);
    const len = Math.hypot(w[1][0] - w[0][0], w[1][2] - w[0][2]);
    const n = Math.max(1, Math.ceil(len / 4.0));
    if (mp) gedPillText(g, mp[0], mp[1] - 12 * k, `${len.toFixed(1)}m (${n} × 4m)`);
  }
  if (GED.add && GED.add.p1) {
    const p = project(F, GED.add.p1);
    if (p) gedDot(g, p, 6, "#ffe066", false);
    if (GED.mouse) {
      const cur = gedGround(GED.mouse[0], GED.mouse[1], GED.add.p1[1]);
      if (cur) {
        const s = gedDrawWallPreview(F, g, GED.add.p1, cur);
        const cp = project(F, cur);
        if (p && cp) {
          g.setLineDash([6 * k, 4 * k]);
          g.strokeStyle = "#ffe066"; g.lineWidth = 2 * k;
          g.beginPath(); g.moveTo(p[0], p[1]); g.lineTo(cp[0], cp[1]); g.stroke();
          g.setLineDash([]);
          const len = s ? s.len : Math.hypot(cur[0] - GED.add.p1[0], cur[2] - GED.add.p1[2]);
          const n = s ? s.n : Math.max(1, Math.ceil(len / 4.0));
          gedPillText(g, (p[0] + cp[0]) / 2, (p[1] + cp[1]) / 2 - 12 * k, `${len.toFixed(1)}m (${n} × 4m)`);
        }
      }
    }
  }
}

function gedSec(title, count, open, ...children) {
  const sum = el("summary", {}, el("span", { textContent: title }));
  if (count !== null && count !== undefined && count !== "") {
    sum.append(el("span", { className: "ged-sec-cnt", textContent: String(count) }));
  }
  const body = el("div", { className: "ged-sec-body" }, ...children.filter(Boolean));
  return el("details", { className: "ged-sec", open: open !== false }, sum, body);
}
function gedProp(label, ...values) {
  return el("div", { className: "ged-prop" },
    el("div", { className: "ged-prop-k", textContent: label }),
    el("div", { className: "ged-prop-v" }, ...values.filter(Boolean))
  );
}
function gedVecInput(tag, axisCls, id, value, step, title, set) {
  const i = el("input", { type: "number", id, value: String(value), step: String(step), title, disabled: GED.busy });
  i.addEventListener("change", () => {
    const v = Number(i.value);
    if (!Number.isFinite(v)) { GED.msg = `${tag} must be a number.`; emInfo(); return; }
    set(v);
  });
  return el("div", { className: `ged-vcell ${axisCls}`, title },
    el("span", { className: "ged-vtag", textContent: tag }),
    i
  );
}
function gedZoneControls(gt, box) {
  const z = gt.zone;
  if (!z) {
    box.append(gedSec("Trigger Zone", "none", true,
      el("div", { className: "warn", textContent: "This gate has no trigger zone in the gate file." })));
    return;
  }
  const yaw = z.yaw || 0, deg = Math.round(yaw * 180 / Math.PI), turned = Math.abs(yaw) > 1e-4;
  const sizeVec = el("div", { className: "ged-vec3" },
    gedVecInput("W", "ax-x", "ged-zone-w", gedR(2 * z.half[0]), 0.5, "Full width of the trigger zone (2 x half[0])", v => {
      if (v < 1) { GED.msg = "Zone width must be at least 1."; emInfo(); return; }
      const c = gedCopy(gedEnemies(GED.recs[gt.id]).zone);
      c.half = [gedR(v / 2), c.half[1]];
      gedRun(gt.id, { zone: c }, `set the zone width to ${gedR(v)}`);
    }),
    gedVecInput("D", "ax-y", "ged-zone-d", gedR(2 * z.half[1]), 0.5, "Full depth of the trigger zone (2 x half[1])", v => {
      if (v < 1) { GED.msg = "Zone depth must be at least 1."; emInfo(); return; }
      const c = gedCopy(gedEnemies(GED.recs[gt.id]).zone);
      c.half = [c.half[0], gedR(v / 2)];
      gedRun(gt.id, { zone: c }, `set the zone depth to ${gedR(v)}`);
    }),
    gedVecInput("H", "ax-z", "ged-zone-h", z.height, 0.5, "How tall the zone is, from its floor up", v => {
      if (v < 0.5) { GED.msg = "The zone is at least 0.5 tall."; emInfo(); return; }
      gedRun(gt.id, { zone: { ...gedCopy(gedEnemies(GED.recs[gt.id]).zone), height: gedR(v) } }, `set the zone height to ${gedR(v)}`);
    })
  );
  let rst = null;
  if (turned) {
    rst = el("button", { id: "ged-zone-reset-yaw", className: "ged-icon-btn", textContent: "↺", disabled: GED.busy, title: "Reset zone yaw to 0°" });
    rst.addEventListener("click", () => {
      const c = gedCopy(gedEnemies(GED.recs[gt.id]).zone);
      c.yaw = 0;
      gedRun(gt.id, { zone: c }, "reset the zone rotation");
    });
  }
  const fyVec = el("div", { className: "ged-vec2" },
    gedVecInput("Y", "ax-y", "ged-zone-y", z.center[1], 0.1, "Height of the zone's floor", v => {
      const c = gedCopy(gedEnemies(GED.recs[gt.id]).zone);
      c.center = [c.center[0], gedR(v), c.center[2]];
      gedRun(gt.id, { zone: c }, `set the zone floor to ${gedR(v)}`);
    }),
    gedVecInput("Yaw", "ax-yaw", "ged-zone-yaw", deg, 5, "Trigger zone rotation around Y in degrees", v => {
      const c = gedCopy(gedEnemies(GED.recs[gt.id]).zone);
      c.yaw = gedR(v * Math.PI / 180);
      gedRun(gt.id, { zone: c }, `set the zone yaw to ${v} deg`);
    }),
    rst || el("span", {})
  );
  const note = el("div", { id: "ged-zone-note", className: "soft", style: "font-size:11px" });
  note.dataset.id = gt.id;
  box.append(gedSec("Trigger Zone", `${(2 * z.half[0]).toFixed(0)}×${(2 * z.half[1]).toFixed(0)}m`, true,
    gedProp("Size (m)", sizeVec),
    gedProp("Floor / Yaw", fyVec),
    note
  ));
  gedWarn(gt);
  gedNote();
}

function gedGuardItemCtx(e, gt, r, custom) {
  e.preventDefault();
  e.stopPropagation();
  if (typeof emCtxClose === "function") emCtxClose();
  const menu = el("div", { id: "em-ctx" });
  menu.append(el("div", { className: "ctx-head", textContent: `${r.kind} (${r.id})` }));
  const addItem = (label, fn, disabled) => {
    const b = el("button", { type: "button", textContent: label, disabled: !!disabled });
    b.addEventListener("click", () => { if (typeof emCtxClose === "function") emCtxClose(); fn(); });
    menu.append(b);
  };
  addItem("Focus in view", () => { if (r.pos) gedFocus(r.pos); });
  addItem("Select actor", () => {
    if (typeof MV !== "undefined") { MV.picked = new Set([r.id]); MV.map = EM.name; }
    if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
    touch();
  });
  if (custom && typeof gedGuardToggle === "function") {
    menu.append(el("div", { className: "ctx-sep" }));
    addItem(`Detach from ${gt.id.replace("extra/", "")}`, () => gedGuardToggle(gt, r), GED.busy || EM.busy);
  }
  document.body.append(menu);
  const pad = 6, mw = menu.offsetWidth || 200, mh = menu.offsetHeight || 120;
  menu.style.left = Math.max(pad, Math.min(e.clientX, window.innerWidth - mw - pad)) + "px";
  menu.style.top = Math.max(pad, Math.min(e.clientY, window.innerHeight - mh - pad)) + "px";
}

function gedGuardControls(gt, box) {
  const rec = GED.recs[gt.id], on = GED.mg === gt.id, custom = gt.id.startsWith("extra/gate_");
  const bk = rec && rec.can_have && rec.can_have.enemies && rec.can_have.enemies.guard_kind;
  const gs = typeof emGuards === "function" ? emGuards(gt) : [];
  const kindInfo = k => (EM.kinds || []).find(x => x.kind === k);
  const badGuards = [];
  if (bk) { const ki = kindInfo(bk); if (ki && ki.can_guard === false) badGuards.push(`${bk} (${ki.cannot_guard_reason || "cannot guard"})`); }
  const ul = el("ul", { id: "ged-guard-list", className: "ged-guard-ul" });
  for (const r of gs) {
    const ki = kindInfo(r.kind);
    const isBad = !!(ki && ki.can_guard === false);
    if (isBad) {
      const label = `${r.kind} (${ki.cannot_guard_reason || "cannot guard"})`;
      if (!badGuards.includes(label)) badGuards.push(label);
    }
    const shortId = r.id.startsWith("extra/hand/") ? r.id.slice("extra/hand/".length, "extra/hand/".length + 8) + "…" : (r.id.startsWith("extra/") ? r.id.slice("extra/".length) : r.id);
    const li = el("li", {
      className: "ged-guard-li" + (isBad ? " bad" : ""),
      title: `${r.kind} (${r.id}) — click to focus & select, right-click to detach`,
    },
      el("span", { className: "ged-guard-dot" }),
      el("span", { className: "ged-guard-name", textContent: r.kind.replace(/^Enemy_/, "") }),
      el("span", { className: "ged-guard-id", textContent: shortId })
    );
    li.addEventListener("click", () => {
      if (r.pos) gedFocus(r.pos);
      if (typeof MV !== "undefined") { MV.picked = new Set([r.id]); MV.map = EM.name; }
      if (typeof mvRefresh === "function") mvRefresh(); else emInfo();
      touch();
    });
    li.addEventListener("contextmenu", e => gedGuardItemCtx(e, gt, r, custom));
    ul.append(li);
  }
  const listNode = gs.length
    ? ul
    : el("div", { id: "ged-guard-list", className: "soft", style: "font-size:11.5px", textContent: "No guards attached yet." });
  const warnNode = badGuards.length
    ? el("div", { className: "warn", id: "ged-guard-warn", style: "font-size:11.5px", textContent: `Not recommended as guard: ${badGuards.join(", ")}` })
    : null;
  const b = el("button", {
    id: "ged-mg",
    className: on ? "on" : "",
    textContent: on ? "Done editing guards" : "Edit guards",
    disabled: GED.busy || !custom,
    title: custom ? "Click enemies on the map to attach or detach them (trigger zone is locked while editing). Right-click any guard to detach. Esc ends." : "Only a custom gate can have its guards changed here",
  });
  b.addEventListener("click", () => {
    if (on) { gedMgOff("Stopped managing guards."); return; }
    gedAddOff(); EM.sel = new Set(); mvClear();
    GED.mg = gt.id; GED.msg = "Click enemies to attach/detach guards (trigger zone locked). Esc ends.";
    emShow(); emInfo(); touch();
  });
  const kindRow = bk ? gedProp("Default kind", el("span", { id: "ged-guard-kind", className: "soft", textContent: bk.replace(/^Enemy_/, "") })) : null;
  box.append(gedSec("Guards", gs.length, true, kindRow, listNode, warnNode, el("div", { className: "row", style: "margin-top:2px" }, b)));
}

const gedF = v => (Number.isInteger(v) ? v.toFixed(1) : String(v));
const gedPt = p => "[" + p.map(gedF).join(", ") + "]";
const gedRow = (id, rec) => {
  const w = gedWall(rec), c = !w && gedIsChest(id, rec) ? gedChest(rec) : null, b = w || c || {};
  const watches = rec && Array.isArray(rec.watches) ? rec.watches.map(w => (typeof w === "string" ? w : w && w.placement)).filter(Boolean) : [];
  const chest = c ? { name: c.name ?? null, map: c.map ?? null, hash: c.hash ?? null, pos: c.pos ? gedCopy(c.pos) : (c.zone ? gedCopy(c.zone.center) : null) } : null;
  return { id, name: b.name ?? null, walls: gedCopy((w && w.walls) || []), zone: b.zone ? gedCopy(b.zone) : null, held: w || c ? b.held : null, spot: w && w.spot ? gedCopy(w.spot) : null, watches, opens: rec ? (rec.opens ?? null) : null, chest, cameras: rec && rec.cameras ? gedCopy(rec.cameras) : null, playtest: rec && rec.playtest ? gedCopy(rec.playtest) : null };
};
function gedAssignRow(gt, id, rec) { Object.assign(gt, gedRow(id, rec)); }

function gedSync(r, j) {
  GED.ver = j.version;
  const mapName = EM.name || gedMapName();
  const here = !!mapName && undoBase(mapName) === r.map;
  if (j.record === null) {
    delete GED.revs[r.id]; delete GED.recs[r.id]; delete GED.chk[r.id];
    if (here) { EM.gates = EM.gates.filter(g => g.id !== r.id); if (EM.gsel === r.id) EM.gsel = ""; if (GED.mg === r.id) GED.mg = ""; if (GED.add && GED.add.id === r.id) gedAddOff(); }
    return;
  }
  GED.revs[r.id] = j.rev; GED.recs[r.id] = j.record;
  if (!here) return;
  const gt = EM.gates.find(g => g.id === r.id);
  if (gt) {
    if (gedTarget(j.record)) gedAssignRow(gt, r.id, j.record);
    else { EM.gates = EM.gates.filter(g => g.id !== r.id); if (EM.gsel === r.id) EM.gsel = ""; if (GED.mg === r.id) GED.mg = ""; }
  } else if (gedTarget(j.record) && gedTarget(j.record).map === mapName) EM.gates.push(gedRow(r.id, j.record));
}

function gedNewText(name, base, map, a, b, spot, z) {
  const pt = gedAutoPlaytest({ walls: [[a, b]], zone: z, spot });
  const zone = `{"center": ${gedPt(z.center)}, "half": ${gedPt(z.half)}, "height": ${gedF(z.height)}, "yaw": ${gedF(z.yaw)}}`;
  const wall = `{"kind": "wall", "style": "${GED_STYLE}", "name": ${JSON.stringify(name)}, "map": ${JSON.stringify(map)}, "walls": [[${gedPt(a)}, ${gedPt(b)}]], "sink": 0.0, "radius": ${gedF(z.radius)}, "loose": [], "scale": 1.0, "closed_forest_only": false, "spot": ${gedPt(spot)}}`;
  const playtest = pt ? `, "playtest": {"pos": ${gedPt(pt.pos)}, "yaw": ${gedF(pt.yaw)}}` : "";
  return `{"source": "extra", "setting": "enemy_gates", "map": ${JSON.stringify(base)}, "room": null, "module": null, "timed": false, "opens": null, "watches": [], "targets": [${wall}], "locks": [], "can_have": {"enemies": {"guard_kind": null, "more_kind": null, "zone": ${zone}}}, "can_be_swapped": false, "cannot_be_swapped_reason": "new gate: not verified yet", "challenge": null, "special": null${playtest}, "can_be_used": false, "cannot_be_used_reason": "new gate: not verified yet"}`;
}

function gedById(root, id) {
  if (!root) return null;
  if (root.id === id) return root;
  for (const c of root.children || []) {
    const hit = gedById(c, id);
    if (hit) return hit;
  }
  return null;
}
function gedDetach(node) {
  if (!node || !node.parentNode) return;
  if (typeof node.remove === "function") node.remove();
  else {
    const p = node.parentNode, i = p.children ? p.children.indexOf(node) : -1;
    if (i >= 0) p.children.splice(i, 1);
    node.parentNode = null;
  }
}
function gedNewReady() { return gedActive() && (GED.mode === "silver" || !EM.why) && !EM.gwhy && !!GED.ver && !GED.off; }
function gedNewSay(text) { GED.nwMsg = text; gedNewShow(); gedHudShow(); touch(); }
function gedNewOff(text) { GED.nw = null; GED.nwDown = null; GED.nwOpen = false; GED.mouse = null; GED.nwMsg = text || ""; gedCursor(""); gedNewShow(); gedHudShow(); touch(); }
function gedNewShow() {
  const wrap = $("ged-wrap") || gedWrapEl;
  let box = $("ged-new") || gedNewEl;
  if (!gedActive()) {
    if (box) { box.style.display = "none"; gedDetach(box); }
    return;
  }
  if (!box) {
    const wtog = el("button", { id: "ged-wall-toggle", textContent: "+ Wall gate" });
    wtog.addEventListener("click", () => {
      if (GED.nw) { gedNewOff("New gate cancelled."); return; }
      GED.cp = null;
      GED.nwOpen = !GED.nwOpen;
      GED.nwMsg = "";
      gedNewShow();
      if (GED.nwOpen) {
        const inpEl = gedById(box, "ged-new-name");
        if (inpEl && inpEl.focus) inpEl.focus();
      }
      touch();
    });
    const inp = el("input", { type: "text", id: "ged-new-name", placeholder: "Place name, e.g. the path to the lake", style: "width:100%;margin:3px 0" });
    const go = el("button", { id: "ged-new-go", textContent: "Start placing" });
    go.addEventListener("click", () => {
      if (GED.nw) { gedNewOff("New gate cancelled."); return; }
      const name = inp.value.trim();
      if (!name || !gedNewReady() || GED.busy || EM.busy) return;
      gedAddOff(); if (GED.mg) gedMgOff(""); GED.cp = null; EM.sel = new Set(); if (typeof mvClear === "function") mvClear();
      if (EM.open && typeof emShow === "function") emShow();
      GED.nwOpen = true;
      GED.nw = { name, map: gedMapName() || EM.name, pts: [] }; GED.nwMsg = "Click the first end of the wall on the floor.";
      gedNewShow(); gedHudShow(); touch();
    });
    inp.addEventListener("input", gedNewShow);
    inp.addEventListener("keydown", e => { if (e.key === "Enter" && !go.disabled) { e.preventDefault(); go.click(); } });
    const cgo = el("button", { id: "ged-chest-go", textContent: "+ Chest gate" });
    cgo.addEventListener("click", () => {
      if (GED.cp) { gedChestOff("Chest picker closed."); return; }
      if (!gedNewReady() || GED.busy || EM.busy || GED.nw) return;
      GED.nwOpen = false;
      gedChestOpen();
    });
    const bar = el("div", { id: "ged-new-bar" }, wtog, cgo);
    const wallForm = el("div", { id: "ged-new-wall" }, inp, el("div", {}, go));
    const drawer = el("div", { id: "ged-new-drawer" }, wallForm, el("div", { id: "ged-new-msg", className: "soft" }), el("div", { id: "ged-chest-list", style: "max-height:240px;overflow-y:auto" }));
    box = el("div", { id: "ged-new" }, bar, drawer);
    gedNewEl = box;
  }
  if (wrap) {
    const list = gedById(wrap, "ged-list");
    if (list && box.parentNode !== wrap) list.before(box);
    else if (!list && box.parentNode !== wrap) wrap.append(box);
  } else if ($("em-info") && box.parentNode !== $("em-info").parentNode) {
    $("em-info").before(box);
  }
  const wtog = gedById(box, "ged-wall-toggle"), wallForm = gedById(box, "ged-new-wall"), drawer = gedById(box, "ged-new-drawer");
  const inp = gedById(box, "ged-new-name"), go = gedById(box, "ged-new-go"), msg = gedById(box, "ged-new-msg"), ready = gedNewReady();
  box.style.display = "";
  const showWall = !!(GED.nwOpen || GED.nw);
  if (wtog) {
    wtog.textContent = GED.nw ? "Cancel wall gate" : "+ Wall gate";
    wtog.className = showWall ? "on" : "";
    wtog.disabled = GED.nw ? false : !(ready && !GED.busy && !EM.busy);
    wtog.title = ready ? "Create a new wall gate on this map" : (GED.off || EM.gwhy || "Open a map first");
  }
  if (wallForm) wallForm.style.display = showWall ? "" : "none";
  inp.disabled = !!GED.nw;
  go.textContent = GED.nw ? "Cancel new gate" : "Start placing";
  go.disabled = GED.nw ? false : !(ready && inp.value.trim() && !GED.busy && !EM.busy);
  go.title = ready ? "Type the place name, press this, then click the two ends of the wall and once on the side the guards stand" : (GED.off || EM.gwhy || "Open a map first");
  msg.textContent = GED.nwMsg;
  msg.style.display = GED.nwMsg ? "" : "none";
  const cgo = gedById(box, "ged-chest-go"), clist = gedById(box, "ged-chest-list");
  if (cgo) {
    cgo.style.display = GED.mode === "silver" ? "none" : "";
    cgo.textContent = GED.cp ? "Close chest picker" : "+ Chest gate";
    cgo.className = GED.cp ? "on" : "";
    cgo.disabled = GED.cp ? false : !(ready && !GED.busy && !EM.busy && !GED.nw);
    cgo.title = ready ? "List this map's chests and put a gate on one; chests the build refuses are greyed out with the reason" : (GED.off || EM.gwhy || "Open a map first");
  }
  if (clist) {
    clist.style.display = GED.cp ? "" : "none";
    gedChestRender(clist);
  }
  if (drawer) drawer.style.display = (showWall || GED.cp || GED.nwMsg) ? "" : "none";
  gedHudShow();
}

async function gedChestOpen() {
  const map = gedMapName() || EM.name;
  gedAddOff(); if (GED.mg) gedMgOff("");
  GED.cp = { map, rows: null, ask: "", msg: "Reading this map's chests..." };
  gedNewShow(); touch();
  let rows = [], text = "";
  try {
    const j = await get("/api/gates/chests?map=" + encodeURIComponent(map));
    rows = j.chests || [];
    text = j.broken ? `The build refuses the gate file already: ${j.broken}` : rows.length ? "Pick a chest. Greyed-out chests can't take a gate; the reason is under each." : "No chests on this map.";
  } catch (e) {
    text = `The chests can't be read: ${e.message}`;
  }
  if (!GED.cp || GED.cp.map !== map) return;
  GED.cp.rows = rows; GED.cp.msg = text;
  gedNewShow(); touch();
}
function gedChestOff(text) { GED.cp = null; GED.nwMsg = text || ""; gedNewShow(); touch(); }
function gedChestRender(list) {
  list.replaceChildren();
  const cp = GED.cp;
  if (!cp) return;
  list.append(el("div", { id: "ged-chest-msg", className: "soft", textContent: cp.msg }));
  for (const c of cp.rows || []) {
    const room = c.room === null || c.room === undefined ? "" : ` (room ${c.room})`;
    const row = el("div", { className: "ged-chest" + (c.ok ? "" : " off"), style: "padding:3px 6px;border-bottom:1px solid #242a34;" + (c.ok ? "" : "opacity:0.5") });
    row.dataset.name = c.name;
    const head = el("div", { style: "display:flex;align-items:center;justify-content:space-between;gap:6px" }, el("span", { textContent: c.name + room, style: "font-weight:600" }));
    if (Array.isArray(c.pos) && c.pos.length === 3) {
      const go = el("button", { className: "ged-chest-goto", textContent: "Go to", title: "Move the camera to this chest on the map" });
      go.addEventListener("click", () => { gedFocus(c.pos); touch(); });
      head.append(go);
    }
    row.append(head);
    if (c.twin) row.append(el("div", { className: "soft", textContent: `Also stands on ${c.twin}` }));
    if (!c.ok) {
      row.append(el("div", { className: "warn ged-chest-why", textContent: `Can't take a gate: ${c.why || c.message || "refused"}` }));
    } else if (cp.ask === c.name) {
      const both = el("button", { id: "ged-chest-both", textContent: "Make both gates", disabled: GED.busy });
      const no = el("button", { id: "ged-chest-cancel", textContent: "Cancel", style: "margin-left:6px" });
      both.addEventListener("click", () => gedChestMake(c));
      no.addEventListener("click", () => { cp.ask = ""; gedNewShow(); touch(); });
      row.append(el("div", { id: "ged-chest-ask", className: "warn", textContent: `This chest also stands on ${c.twin}. The build needs a gate on both maps, so both are made now and share one challenge.` }), el("div", {}, both, no));
    } else {
      const pick = el("button", { className: "ged-chest-pick", textContent: c.twin ? "Gate this chest (both ages)" : "Gate this chest", disabled: GED.busy, title: "Make a held gate with one guard and a zone round the chest" });
      pick.addEventListener("click", () => {
        if (c.twin) { cp.ask = c.name; gedNewShow(); touch(); return; }
        gedChestMake(c);
      });
      row.append(pick);
    }
    list.append(row);
  }
}
async function gedChestMake(c) {
  const cp = GED.cp;
  if (!cp || GED.busy) return;
  const map = cp.map, base = undoBase(map);
  GED.busy = true; cp.ask = ""; cp.msg = `Saving a gate for ${c.name}...`;
  gedNewShow(); touch();
  let j = null, bad = "";
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base));
    const pj = await get("/api/placements?map=" + encodeURIComponent(base));
    j = await post("/api/gates/chest", { op: "add", map, location: c.name, twin: !!c.twin, version: gj.version, placements_version: pj.version });
  } catch (e) { bad = e.message; }
  GED.busy = false;
  if (!j) {
    if (GED.cp) GED.cp.msg = `Not saved: ${bad}`;
    gedToast(`Not saved: ${bad}`);
    gedNewShow(); emInfo(); touch();
    return;
  }
  GED.ver = j.version;
  for (const id of j.ids) { GED.recs[id] = j.gates[id]; GED.revs[id] = j.revs[id]; }
  const here = (gedMapName() || EM.name) === map;
  const mine = j.ids.find(id => (gedChest(j.gates[id]) || {}).map === map) || j.ids[0];
  if (here) {
    for (const id of j.ids) if ((gedChest(j.gates[id]) || {}).map === map && !EM.gates.some(g => g.id === id)) EM.gates.push(gedRow(id, j.gates[id]));
    EM.gsel = mine;
  }
  if (typeof mvReload === "function") { try { await mvReload(); } catch {} }
  const names = j.ids.map(id => `${id.replace("extra/", "")} on ${(gedChest(j.gates[id]) || {}).map}`).join(" and ");
  const kind = (gedEnemies(j.gates[mine]).guard_kind) || "guard";
  GED.cp = null;
  GED.nwMsg = `Added ${names}.`;
  GED.msg = `Saved: added chest gate ${names}, each with one ${kind}. It starts held: check the guard and the zone, then untick Held.`;
  gedToast(GED.msg);
  const sel = gedSel();
  if (sel && sel.chest) gedFocus(sel.chest.pos);
  gedRefresh(); emInfo(); touch();
}

async function gedNewMake() {
  const nw = GED.nw, [a, b, spot] = nw.pts, base = undoBase(nw.map), q = p => encodeURIComponent(p.join(","));
  GED.nw = null; GED.busy = true; GED.nwMsg = "Placing the zone and saving...";
  gedNewShow(); touch();
  let id = "", done = false, bad = "";
  try {
    const z = await get(`/api/gates/zone-new?a=${q(a)}&b=${q(b)}&spot=${q(spot)}`);
    const gj = await get("/api/gates?map=" + encodeURIComponent(base));
    const j = await post("/api/gates/edit", { op: "add", version: gj.version, raw: gedNewText(nw.name, base, nw.map, a, b, spot, { ...z.zone, radius: z.radius }) });
    id = j.id;
    GED.ver = j.version; GED.revs[id] = j.rev; GED.recs[id] = j.record;
    if ((EM.name || gedMapName()) === nw.map) { EM.gates.push(gedRow(id, j.record)); EM.gsel = id; }
    undoPush(`added gate ${id.replace("extra/", "")}`, [{ kind: "gate", map: base, id, before: null, after: j.record, rev: j.rev }]);
    GED.msg = `Saved: added gate ${id.replace("extra/", "")}. It starts held and opens nothing. ${z.level === "ok" ? "" : "Warning: " + z.text}`;
    done = true;
  } catch (e) { bad = e.message; }
  GED.busy = false;
  GED.nwOpen = false;
  GED.mouse = null;
  gedCursor("");
  GED.nwMsg = done ? `Added ${id.replace("extra/", "")}.` : `Not saved: ${bad}`;
  gedToast(done ? GED.msg : GED.nwMsg);
  gedNewShow(); emInfo(); touch();
}

$("gl").addEventListener("pointerdown", e => { GED.nwDown = gedActive() && GED.nw ? [e.clientX, e.clientY, e.button] : null; }, true);
$("gl").addEventListener("pointerup", e => {
  const d = GED.nwDown; GED.nwDown = null;
  const nw = GED.nw;
  if (!gedActive() || !nw || !d) return;
  const mapName = gedMapName();
  if (!mapName || nw.map !== mapName || EM.name !== mapName) { gedNewOff("New gate cancelled: the map changed."); return; }
  if (d[2] !== 0 || e.button !== 0 || Math.abs(e.clientX - d[0]) + Math.abs(e.clientY - d[1]) >= 4 || GED.busy) return;
  e.stopImmediatePropagation(); emDown = null; drag = null;
  const g = pickGround(...gedAt(e));
  if (!g) { gedNewSay("No floor there: click on the floor (the Collision layer must be on)."); return; }
  const p = gedPoint(g);
  if (nw.pts.length === 1 && Math.hypot(p[0] - nw.pts[0][0], p[2] - nw.pts[0][2]) < 0.1) { gedNewSay("That is the same spot: click somewhere else for the second end."); return; }
  nw.pts.push(p);
  if (nw.pts.length === 1) { gedNewSay("Click the second end of the wall."); return; }
  if (nw.pts.length === 2) { gedNewSay("Now click on the floor on the side the guards will stand."); return; }
  const [a, b, s] = nw.pts, n = [-(b[2] - a[2]), b[0] - a[0]], dist = Math.abs(n[0] * (s[0] - a[0]) + n[1] * (s[2] - a[2])) / Math.hypot(n[0], n[1]);
  if (dist < 0.1) { nw.pts.pop(); gedNewSay("That is on the wall's line: click on one side of it."); return; }
  gedNewMake();
}, true);
function gedNewDraw(F, g) {
  const nw = GED.nw, mapName = gedMapName(); if (!gedActive() || !nw || nw.map !== mapName) return;
  const k = devicePixelRatio, ps = nw.pts.map(p => project(F, p));
  if (nw.pts.length >= 2) {
    gedDrawWallPreview(F, g, nw.pts[0], nw.pts[1]);
    if (ps[0] && ps[1]) { g.strokeStyle = "#ffe066"; g.lineWidth = 2 * k; emLine(F, g, nw.pts[0], nw.pts[1]); }
  }
  if (nw.pts.length === 1 && ps[0] && GED.mouse) {
    const cur = gedGround(GED.mouse[0], GED.mouse[1], nw.pts[0][1]);
    const s = cur ? gedDrawWallPreview(F, g, nw.pts[0], cur) : null;
    const cp = cur && project(F, cur);
    if (cp) {
      g.setLineDash([6 * k, 4 * k]);
      g.strokeStyle = "#ffe066"; g.lineWidth = 2 * k;
      g.beginPath(); g.moveTo(ps[0][0], ps[0][1]); g.lineTo(cp[0], cp[1]); g.stroke();
      g.setLineDash([]);
      const len = s ? s.len : Math.hypot(cur[0] - nw.pts[0][0], cur[2] - nw.pts[0][2]);
      const n = s ? s.n : Math.max(1, Math.ceil(len / 4.0));
      gedPillText(g, (ps[0][0] + cp[0]) / 2, (ps[0][1] + cp[1]) / 2 - 12 * k, `${len.toFixed(1)}m (${n} × 4m)`);
    }
  } else if (nw.pts.length === 2 && GED.mouse) {
    const mid = gedWallMid([nw.pts[0], nw.pts[1]]);
    const mp = project(F, mid);
    const cur = gedGround(GED.mouse[0], GED.mouse[1], mid[1]);
    const cp = cur && project(F, cur);
    if (mp && cp) {
      g.setLineDash([4 * k, 4 * k]);
      g.strokeStyle = GED_MG; g.lineWidth = 2 * k;
      g.beginPath(); g.moveTo(mp[0], mp[1]); g.lineTo(cp[0], cp[1]); g.stroke();
      g.setLineDash([]);
    }
  }
  ps.forEach((p, i) => { if (p) gedDot(g, p, 6, i < 2 ? "#ffe066" : GED_MG, i === 2); });
}

async function gedDelete(gt) {
  const gid = gt.id, name = gid.replace("extra/", ""), base = undoBase(EM.name || gedMapName());
  if (!gid.startsWith("extra/gate_")) { GED.msg = "Only a custom gate (extra/gate_NN) can be deleted here."; emInfo(); return; }
  GED.busy = true; EM.busy = true; GED.msg = `Deleting ${name}...`; emInfo(); touch();
  const wrote = [];
  let ok = false, bad = "", pv = "", nGuards = 0;
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base)), cur = gj.gates[gid];
    if (!cur) throw new Error(`gate ${gid} is no longer in the gate file`);
    const pj = await get("/api/placements?map=" + encodeURIComponent(base)), guards = pj.placements.filter(p => p.gate === gid);
    pv = pj.version; nGuards = guards.length;
    for (const p of guards) {
      const w = await gedPlacementWrite(p.id, false, gid, pv, pj.revs[p.id]);
      pv = w.version; wrote.push({ id: p.id, rev: w.rev });
    }
    let d;
    try {
      d = await post("/api/gates/edit", { op: "delete", id: gid, version: gj.version, rev: gj.revs[gid] });
    } catch (e) {
      bad = e.message;
      const lost = [];
      for (const w of wrote.slice().reverse()) {
        try { const r = await gedPlacementWrite(w.id, true, gid, pv, w.rev); pv = r.version; } catch (e2) { lost.push(`${w.id} (${e2.message})`); }
      }
      throw new Error(lost.length ? `${bad} (and these enemies could not be put back as guards: ${lost.join(", ")}; reload the map and check them)` : `${bad}${wrote.length ? " (the guards were put back as they were; nothing changed)" : ""}`);
    }
    const recs = wrote.map(w => ({ kind: "placement", map: base, id: w.id, before: { gate: gid }, after: {}, rev: w.rev }));
    recs.push({ kind: "gate", map: base, id: gid, before: cur, after: null, at: d.index, raw: d.text });
    undoPush(`deleted gate ${name}${nGuards ? ` and cleared ${nGuards} guard${nGuards === 1 ? "" : "s"}` : ""}`, recs);
    for (const w of wrote) { const r = (EM.baseRows || []).find(x => x.id === w.id); if (r) delete r.gate; }
    if (typeof emSyncRows === "function") emSyncRows();
    gedSync({ id: gid, map: base }, { record: null, version: d.version });
    ok = true;
  } catch (e) {
    bad = e.message;
    if (wrote.length && typeof mvReload === "function") { try { await mvReload(); } catch {} }
  }
  GED.busy = false; EM.busy = false;
  GED.msg = ok ? `Saved: deleted gate ${name}${nGuards ? ` and cleared the gate of ${nGuards} guard${nGuards === 1 ? "" : "s"}` : ""}.` : `Not saved: ${bad}`;
  gedToast(GED.msg);
  if (EM.open && typeof emShow === "function") emShow();
  if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") window.DevTools.invalidateData();
  emInfo(); touch();
}
async function gedChestDelete(gt) {
  const gid = gt.id, base = undoBase(EM.name || gedMapName());
  GED.busy = true; EM.busy = true; GED.msg = `Deleting ${gid.replace("extra/", "")}...`; emInfo(); touch();
  let j = null, bad = "";
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base));
    const pj = await get("/api/placements?map=" + encodeURIComponent(base));
    j = await post("/api/gates/chest", { op: "delete", id: gid, version: gj.version, placements_version: pj.version });
    for (const id of j.deleted || []) gedSync({ id, map: base }, { record: null, version: j.version });
  } catch (e) { bad = e.message; }
  if (typeof mvReload === "function") { try { await mvReload(); } catch {} }
  GED.busy = false; EM.busy = false;
  const names = j ? (j.deleted || []).map(x => x.replace("extra/", "")).join(" and ") : "";
  const n = j ? (j.placements || []).length : 0;
  GED.msg = j ? `Saved: deleted chest gate ${names} and ${n} guard${n === 1 ? "" : "s"} made with it. Ctrl+Z does not bring it back.` : `Not saved: ${bad}`;
  gedToast(GED.msg);
  if (EM.open && typeof emShow === "function") emShow();
  if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") window.DevTools.invalidateData();
  emInfo(); touch();
}

function gedDefaultAge(mapName) {
  return String(mapName || gedMapName() || "").endsWith("_Adult") ? "adult" : "child";
}
function gedTryAge() {
  const m = gedMapName() || EM.name || "";
  if (GED.tryAgeMap !== m) { GED.tryAgeMap = m; GED.tryAge = gedDefaultAge(m); }
  return GED.tryAge || gedDefaultAge(m);
}
function gedSnapGround(x, z, refY, wide) {
  if (typeof S !== "undefined" && Array.isArray(S.tiles) && S.tiles.length) {
    const topY = refY + (wide ? 6 : 4), botY = refY - (wide ? 60 : 0.5);
    let bestY = null, bestDiff = Infinity;
    for (const t of S.tiles) {
      for (const c of t.chunks || []) {
        if (x < c[2] || x > c[5] || z < c[4] || z > c[7] || topY < c[3] || botY > c[6]) continue;
        const P = k => { const j = t.ix[k] * 4; return [t.lo[0] + t.v[j] * t.step[0], t.lo[1] + t.v[j + 1] * t.step[1], t.lo[2] + t.v[j + 2] * t.step[2]]; };
        for (let k = c[0]; k < c[0] + c[1]; k += 3) {
          if ((t.v[t.ix[k] * 4 + 3] & 3) === 0) continue;
          const A = P(k), B = P(k + 1), C = P(k + 2);
          const e1x = B[0] - A[0], e1z = B[2] - A[2], e2x = C[0] - A[0], e2z = C[2] - A[2];
          const det = e1x * e2z - e1z * e2x;
          if (Math.abs(det) < 1e-9) continue;
          const qx = x - A[0], qz = z - A[2];
          const u = (qx * e2z - qz * e2x) / det, v = (e1x * qz - e1z * qx) / det;
          if (!(u >= -1e-5 && v >= -1e-5 && u + v <= 1 + 1e-5)) continue;
          const e1y = B[1] - A[1], e2y = C[1] - A[1];
          const ny = e1z * e2x - e1x * e2z;
          const nx = e1y * e2z - e1z * e2y, nz = e1x * e2y - e1y * e2x;
          const nl = Math.hypot(nx, ny, nz) || 1;
          if (Math.abs(ny) / nl < 0.3) continue;
          const hy = A[1] + u * e1y + v * e2y;
          if (hy < botY || hy > topY) continue;
          const diff = Math.abs(hy - refY);
          if (diff < bestDiff) { bestDiff = diff; bestY = hy; }
        }
      }
    }
    if (bestY !== null) return [x, bestY, z];
  }
  if (typeof pickGround === "function" && typeof project === "function" && typeof frame === "function") {
    const F = frame();
    const sp = F && project(F, [x, refY, z]);
    if (sp && sp[0] >= 0 && sp[0] <= F.w && sp[1] >= 0 && sp[1] <= F.h) {
      const g = pickGround(sp[0], sp[1]);
      if (g && Math.hypot(g[0] - x, g[2] - z) < 2.5 && g[1] >= refY - 0.5 && g[1] <= refY + 4) return g;
    }
  }
  return null;
}
function gedSetTryPin(pos, gt) {
  const map = gedMapName() || EM.name || "";
  if (!map || !Array.isArray(pos) || pos.length < 3) return null;
  const p = gedPoint(pos);
  let yaw = 0;
  const target = gt && gt.zone && gt.zone.center ? gt.zone.center
    : (gt && Array.isArray(gt.walls) && gt.walls.length ? [(gt.walls[0][0][0] + gt.walls[0][1][0]) / 2, gt.walls[0][0][1], (gt.walls[0][0][2] + gt.walls[0][1][2]) / 2] : null);
  if (target) yaw = gedR(Math.atan2(target[0] - p[0], target[2] - p[2]) * 180 / Math.PI);
  GED.tryPin = { map, pos: p, yaw };
  gedToast(`Try spawn set at ${p.map(v => v.toFixed(1)).join(", ")}`);
  gedRefresh();
  touch();
  return GED.tryPin;
}
function gedClearTryPin() {
  if (!GED.tryPin) return;
  GED.tryPin = null;
  gedRefresh();
  touch();
}
function gedAutoPlaytest(gt) {
  if (gt && gt.zone && Array.isArray(gt.zone.center)) {
    const z = gt.zone, c = z.center;
    const baseY = (gt.spot && gt.spot[1] != null) ? gt.spot[1]
      : (gt.chest && gt.chest.pos && gt.chest.pos[1] != null) ? gt.chest.pos[1]
      : (c[1] != null ? c[1] : 0);
    const y = z.yaw || 0;
    const dirs = [];
    let farDir = null;
    if (Array.isArray(gt.walls) && gt.walls.length && gt.walls[0].length >= 2) {
      const wm = gedWallMid(gt.walls[0]);
      const fx = c[0] - wm[0], fz = c[2] - wm[2], fl = Math.hypot(fx, fz);
      if (fl > 0.1) {
        const ux = fx / fl, uz = fz / fl;
        farDir = [ux, uz];
        const [ax, az] = gedAxes(z);
        for (const ang of [0, 0.55, -0.55, 1.2, -1.2]) {
          const ca = Math.cos(ang), sa = Math.sin(ang);
          const dx = ux * ca - uz * sa, dz = ux * sa + uz * ca;
          const reach = Math.abs(dx * ax[0] + dz * ax[1]) * (z.half[0] || 2) + Math.abs(dx * az[0] + dz * az[1]) * (z.half[1] || 2);
          dirs.push([dx, dz, reach + 2.5]);
        }
      }
    }
    if (!dirs.length) {
      const defDist = Math.max(z.half[0] || 2, z.half[1] || 2) + 2.5;
      for (const [dx, dz] of [[-Math.sin(y), -Math.cos(y)], [Math.sin(y), Math.cos(y)], [-Math.cos(y), Math.sin(y)], [Math.cos(y), -Math.sin(y)]]) {
        dirs.push([dx, dz, defDist]);
      }
    }
    for (const [dx, dz, dist] of dirs) {
      const cx = c[0] + dx * dist, cz = c[2] + dz * dist;
      const hit = gedSnapGround(cx, cz, baseY);
      if (hit) {
        const px = gedR(hit[0]), py = gedR(hit[1]), pz = gedR(hit[2]);
        const yaw = gedR(((Math.atan2(c[0] - px, c[2] - pz) * 180 / Math.PI) % 360 + 360) % 360);
        return { pos: [px, py, pz], yaw };
      }
    }
    const [dx, dz, dist] = dirs[0];
    const px = gedR(c[0] + dx * dist), pz = gedR(c[2] + dz * dist), py = gedR(baseY);
    const yaw = gedR(((Math.atan2(c[0] - px, c[2] - pz) * 180 / Math.PI) % 360 + 360) % 360);
    return { pos: [px, py, pz], yaw };
  }
  if (gt && Array.isArray(gt.walls) && gt.walls.length) {
    const w = gt.walls[0], mid = gedWallMid(w);
    const wx = w[1][0] - w[0][0], wz = w[1][2] - w[0][2], wl = Math.hypot(wx, wz) || 1;
    const nx = -wz / wl, nz = wx / wl;
    for (const s of [1, -1]) {
      const cx = mid[0] + nx * 3 * s, cz = mid[2] + nz * 3 * s;
      const hit = gedSnapGround(cx, cz, mid[1]);
      if (hit) {
        const px = gedR(hit[0]), py = gedR(hit[1]), pz = gedR(hit[2]);
        const yaw = gedR(((Math.atan2(mid[0] - px, mid[2] - pz) * 180 / Math.PI) % 360 + 360) % 360);
        return { pos: [px, py, pz], yaw };
      }
    }
    const px = gedR(mid[0] + nx * 3), py = gedR(mid[1]), pz = gedR(mid[2] + nz * 3);
    const yaw = gedR(((Math.atan2(mid[0] - px, mid[2] - pz) * 180 / Math.PI) % 360 + 360) % 360);
    return { pos: [px, py, pz], yaw };
  }
  return null;
}
function gedTrySpot(gt) {
  const curMap = gedMapName() || EM.name || "";
  if (GED.tryPin && GED.tryPin.map === curMap) {
    const p = GED.tryPin.pos;
    return { pos: [p[0], gedR(p[1] + GED_SPAWN_LIFT), p[2]], yaw: GED.tryPin.yaw || 0 };
  }
  if (gt && gt.playtest && Array.isArray(gt.playtest.pos)) {
    const p = gt.playtest.pos;
    return { pos: [p[0], gedR(p[1] + GED_SPAWN_LIFT), p[2]], yaw: gt.playtest.yaw || 0 };
  }
  const auto = gedAutoPlaytest(gt);
  if (auto) return { pos: [auto.pos[0], gedR(auto.pos[1] + GED_SPAWN_LIFT), auto.pos[2]], yaw: auto.yaw };
  if (gt && gt.spot) return { pos: [gt.spot[0], gedR(gt.spot[1] + GED_SPAWN_LIFT), gt.spot[2]], yaw: 0 };
  if (gt && gt.chest && gt.chest.pos) return { pos: [gt.chest.pos[0], gedR(gt.chest.pos[1] + GED_SPAWN_LIFT), gt.chest.pos[2]], yaw: 0 };
  if (typeof S !== "undefined" && Array.isArray(S.t)) return { pos: [S.t[0], gedR(S.t[1] + GED_SPAWN_LIFT), S.t[2]], yaw: 0 };
  return { pos: [0, GED_SPAWN_LIFT, 0], yaw: 0 };
}
function gedTryStopPoll() {
  if (GED.tryTimer) { clearTimeout(GED.tryTimer); GED.tryTimer = 0; }
}
async function gedTryPoll() {
  GED.tryTimer = 0;
  try {
    const j = await get("/api/gates/try");
    GED.tryState = j.state || (j.busy ? "busy" : "idle");
    GED.tryBusy = !!j.busy;
    GED.tryMsg = j.text || "";
    gedRefresh();
    if (GED.tryBusy) GED.tryTimer = setTimeout(gedTryPoll, 900);
  } catch (e) {
    GED.tryState = "failed";
    GED.tryBusy = false;
    GED.tryMsg = `Try status error: ${e.message}`;
    gedRefresh();
  }
}
async function gedTryInGame(opts) {
  if (GED.tryBusy) return;
  const map = (opts && opts.map) || gedMapName() || EM.name || "";
  if (!map) return;
  const age = (opts && opts.age) || gedTryAge();
  const pos = (opts && opts.pos) || [0, 0, 0];
  const yaw = (opts && typeof opts.yaw === "number") ? opts.yaw : 0;
  const gate_id = (opts && opts.gate_id) || null;
  const nameInp = $("ged-name");
  const dirtyName = nameInp ? nameInp.value.trim() : "";
  GED.tryBusy = true;
  GED.tryState = "busy";
  GED.tryMsg = `Starting Try in game (${age})...`;
  gedTryStopPoll();
  gedRefresh();
  try {
    if (GED.busyPromise) await GED.busyPromise;
    const selId = gate_id || EM.gsel;
    if (dirtyName && selId && GED.recs[selId]) {
      const w = gedWall(GED.recs[selId]);
      if (w && dirtyName !== (w.name || "")) {
        await gedRun(selId, { name: dirtyName }, `renamed gate to ${dirtyName}`);
      }
    }
    if (GED.busyPromise) await GED.busyPromise;
    const j = await post("/api/gates/try", { map, age, pos, yaw, gate_id });
    GED.tryState = j.state || (j.busy ? "busy" : "open");
    GED.tryBusy = !!j.busy;
    GED.tryMsg = j.text || "Building...";
    gedRefresh();
    if (GED.tryBusy) GED.tryTimer = setTimeout(gedTryPoll, 900);
  } catch (e) {
    GED.tryState = "failed";
    GED.tryBusy = false;
    GED.tryMsg = `Try in game failed: ${e.message}`;
    gedToast(GED.tryMsg);
    gedRefresh();
  }
}
function gedTryControls(gt, box) {
  const age = gedTryAge();
  const sel = el("select", { id: "ged-try-age", disabled: GED.tryBusy, title: "Drop into Longshot as Child or Adult Link" },
    el("option", { value: "child", textContent: "Child" }),
    el("option", { value: "adult", textContent: "Adult" })
  );
  sel.value = age;
  sel.addEventListener("change", () => { GED.tryAge = sel.value; GED.tryAgeMap = gedMapName() || EM.name || ""; });
  const btn = el("button", { id: "ged-try-btn", className: "warpbtn", textContent: GED.tryBusy ? "Launching..." : "Playtest", disabled: GED.tryBusy || GED.busy, title: "Build this map's gates live from disk, bake an arsenal save at this gate, and launch Longshot" });
  btn.addEventListener("click", () => {
    const sp = gedTrySpot(gt);
    gedTryInGame({ map: gedMapName() || EM.name, age: sel.value, pos: sp.pos, yaw: sp.yaw, gate_id: gt ? gt.id : null });
  });
  const rows = [gedProp("Test", btn, sel)];
  const rec = gt && GED.recs[gt.id];
  if (gt && rec && (gedWall(rec) || gedIsChest(gt.id, rec))) {
    const pt = gedPlaytestOf(gt);
    const isCustomPt = !!(gt.playtest && Array.isArray(gt.playtest.pos));
    const anc = typeof emAnchor === "function" ? emAnchor(gt) : null;
    const dist = pt && anc ? Math.hypot(pt.pos[0] - anc[0], pt.pos[2] - anc[2]) : 0;
    const far = isCustomPt && dist > 100;
    const ptText = pt
      ? (far ? `⚠ ${Math.round(dist)}m away` : `${isCustomPt ? "" : "Auto · "}${pt.pos[0].toFixed(1)}, ${pt.pos[1].toFixed(1)}, ${pt.pos[2].toFixed(1)}`)
      : "none";
    const ptLbl = el("span", { id: "ged-pt-pos", className: far ? "warn" : "soft", style: "font-size:11px;font-variant-numeric:tabular-nums", textContent: ptText, title: pt ? `Playtest spawn at ${pt.pos.map(v => v.toFixed(2)).join(", ")}` : "" });
    const ptFocus = el("button", { id: "ged-pt-focus", className: "ged-icon-btn", textContent: "Focus", disabled: !pt, title: "Select playtest actor and focus camera on it" });
    ptFocus.addEventListener("click", () => {
      if (!pt) return;
      GED.ptSel = gt.id; GED.wallSel = null;
      gedFocus(pt.pos); touch();
    });
    let ptReset = null;
    if (isCustomPt) {
      ptReset = el("button", { id: "ged-pt-reset", className: "ged-icon-btn", textContent: "↺", disabled: GED.busy, title: "Reset playtest spawn back to automatic position" });
      ptReset.addEventListener("click", () => gedRun(gt.id, { playtest: null }, "reset playtest spawn to auto"));
    }
    rows.push(gedProp("Playtest", ptLbl, ptFocus, ptReset));
  }
  const curMap = gedMapName() || EM.name || "";
  if (GED.tryPin && GED.tryPin.map === curMap) {
    const clr = el("button", { id: "ged-try-pin-clear", className: "ged-icon-btn", textContent: "×", title: "Clear custom try spawn pin (return to auto spawn)" });
    clr.addEventListener("click", () => gedClearTryPin());
    rows.push(el("div", { id: "ged-try-pin-info", className: "ok", style: "font-size:11px;display:flex;align-items:center;gap:6px" },
      el("span", { textContent: `Spawn pin: ${GED.tryPin.pos.map(v => v.toFixed(1)).join(", ")}` }), clr));
  }
  if (GED.tryMsg) {
    const st = GED.tryState;
    const cls = st === "failed" || (!st && (GED.tryMsg.startsWith("Try in game failed") || GED.tryMsg.startsWith("A Longshot game")))
      ? "warn"
      : st === "open" ? "ok" : "soft";
    rows.push(el("div", { id: "ged-try-msg", className: cls, style: "font-size:11.5px", textContent: GED.tryMsg }));
  }
  if (gt && rec && (gedWall(rec) || gedIsChest(gt.id, rec))) {
    const cams = (rec && rec.cameras) || {};
    const camBtns = [];
    for (const [kind, label] of [["trigger", "Trigger"], ["unlock", "Unlock"]]) {
      const cur = cams[kind];
      const b = el("button", {
        id: `ged-cam-${kind}`,
        className: cur ? "on" : "",
        textContent: label,
        disabled: GED.busy,
        title: `Save the current viewport position and angle as this gate's ${label.toLowerCase()} cutscene camera`,
      });
      b.addEventListener("click", () => {
        if (typeof S === "undefined") return;
        if (typeof setFov === "function") setFov(50);
        const e = typeof eye === "function" ? eye() : (typeof frame === "function" && frame() && frame().e) || S.t;
        if (!Array.isArray(e)) return;
        const view = { pos: gedPoint(e), yaw: gedR(S.yaw || 0), pitch: gedR(S.pitch || 0) };
        const next = gedCopy((GED.recs[gt.id] && GED.recs[gt.id].cameras) || {});
        next[kind] = view;
        gedRun(gt.id, { cameras: next }, `set ${kind} camera`);
      });
      camBtns.push(b);
      if (cur) {
        const clr = el("button", { id: `ged-cam-${kind}-clear`, className: "ged-icon-btn", textContent: "×", disabled: GED.busy, title: `Clear custom ${label.toLowerCase()} camera` });
        clr.addEventListener("click", () => {
          const next = gedCopy((GED.recs[gt.id] && GED.recs[gt.id].cameras) || {});
          next[kind] = null;
          gedRun(gt.id, { cameras: next }, `cleared ${kind} camera`);
        });
        camBtns.push(clr);
      }
    }
    rows.splice(1, 0, gedProp("Cameras", ...camBtns));
  }
  box.append(gedSec("Playtest & Cameras", null, true, ...rows));
}

function gedWireDelete(b, gt, isChest) {
  const baseLabel = isChest ? "Delete chest gate" : "Delete gate";
  const armLabel = isChest ? "Confirm delete? (permanent)" : "Confirm delete?";
  const sync = () => {
    const armed = GED.delArm === gt.id;
    b.textContent = armed ? armLabel : baseLabel;
    b.className = armed ? "ged-del-arm" : "";
  };
  sync();
  b.addEventListener("blur", () => {
    if (GED.delArm === gt.id) { gedDisarmDel(); sync(); }
  });
  b.addEventListener("click", () => {
    if (GED.delArm !== gt.id) {
      gedDisarmDel();
      GED.delArm = gt.id;
      sync();
      GED.delTimer = setTimeout(() => { if (gedDisarmDel()) sync(); }, 4000);
      return;
    }
    gedDisarmDel();
    gedAddOff();
    if (isChest) gedChestDelete(gt); else gedDelete(gt);
  });
}

function gedChestControls(gt, box) {
  const rec = GED.recs[gt.id], c = gedChest(rec) || {};
  const loc = (rec.opens && Array.isArray(rec.opens.locations) && rec.opens.locations[0]) || c.name || "";
  const room = rec.room === null || rec.room === undefined ? "" : `, room ${rec.room}`;
  box.append(el("div", { id: "ged-chest-head", style: "margin-top:4px;font-weight:600" }, el("span", { className: "dt-pill", textContent: "Chest" }), el("span", { textContent: ` ${loc}` })));
  box.append(el("div", { className: "soft", id: "ged-chest-where", textContent: `On ${c.map || "?"}${room}${rec.challenge ? `. Shares ${rec.challenge} with the other age's gate.` : "."}` }));
  const look = el("button", { id: "ged-chest-look", textContent: "Show chest", disabled: !(gt.chest && gt.chest.pos), title: "Move the camera to the chest" });
  look.addEventListener("click", () => gedFocus(gt.chest && gt.chest.pos));
  box.append(el("div", { style: "margin-top:4px" }, look));
  gedHeldBox(gt, box, !!c.held);
  gedTryControls(gt, box);
  const banner = el("div", { id: "ged-zone-banner", className: "ged-zone-banner", style: "display:none" });
  banner.dataset.id = gt.id;
  box.append(banner);
  gedZoneControls(gt, box);
  if (GED.mode !== "silver") gedGuardControls(gt, box);
  const del = el("button", { id: "ged-del", textContent: "Delete chest gate", disabled: GED.busy || EM.busy, title: "Remove this gate, its gate on the other age's map, and the guards made with them. Ctrl+Z does not undo it." });
  gedWireDelete(del, gt, true);
  box.append(el("div", { className: "ged-footer" }, del));
  box.append(el("div", { id: "ged-msg", className: "soft", style: "font-size:11px;margin-top:4px", textContent: GED.msg || "Drag inside the zone to move it, a corner to resize, or the cyan ring to rotate." }));
}

function gedDeleteControls(gt, box) {
  const custom = gt.id.startsWith("extra/gate_"), n = typeof emGuards === "function" ? emGuards(gt).length : (gt.watches || []).length;
  const b = el("button", { id: "ged-del", textContent: "Delete gate", disabled: GED.busy || EM.busy || !custom, title: custom ? `Remove this gate and clear the gate of its ${n} guard${n === 1 ? "" : "s"} (the enemies stay). Ctrl+Z undoes it.` : "Only a custom gate can be deleted here" });
  gedWireDelete(b, gt, false);
  box.append(el("div", { className: "ged-footer" }, b));
}

function gedVariantLabel(mapName) {
  if (typeof mapVariantLabel === "function") {
    const lbl = mapVariantLabel(mapName);
    if (lbl) return lbl;
  }
  const m = String(mapName || "").match(/_(Child|Adult)(?:_(.*))?$/);
  if (!m) return String(mapName || "");
  if (!m[2]) return m[1].toLowerCase();
  if (m[2] === "Alternative") return m[1] + " Alt";
  if (m[2] === "WithLakeHyliaDrained") return "Drained";
  if (m[2] === "FixedBridge") return "FixedBridge";
  return m[2];
}

function gedTwinMap(mapName) {
  if (!mapName) return null;
  const to = mapName.replace(/_(Child|Adult)$/, (_, a) => "_" + (a === "Child" ? "Adult" : "Child"));
  if (to === mapName) return null;
  if (typeof S === "object" && S && Array.isArray(S.maps) && S.maps.length && !S.maps.some(m => m.name === to)) return null;
  const age = to.endsWith("_Adult") ? "adult" : "child";
  return { to, age, label: gedVariantLabel(to) };
}

function gedTwinMaps(mapName) {
  if (!mapName) return [];
  const base = typeof mapGroupBase === "function" ? mapGroupBase(mapName) : mapName.replace(/_(Child|Adult)(_.*)?$/, "");
  if (typeof S === "object" && S && Array.isArray(S.maps) && S.maps.length) {
    const list = S.maps
      .filter(m => m && m.name && m.name !== mapName && (typeof mapGroupBase === "function" ? mapGroupBase(m.name) : m.name.replace(/_(Child|Adult)(_.*)?$/, "")) === base)
      .slice();
    const rank = typeof mapVariantRank === "function" ? mapVariantRank : (n => n.endsWith("_Child") ? 0 : n.endsWith("_Adult") ? 1 : 2);
    list.sort((a, b) => rank(a.name) - rank(b.name) || a.name.localeCompare(b.name));
    return list.map(m => ({
      to: m.name,
      age: m.age || (m.name.includes("_Adult") ? "adult" : "child"),
      label: gedVariantLabel(m.name),
    }));
  }
  const one = gedTwinMap(mapName);
  return one ? [one] : [];
}

function gedTwinStatus(gt, rec, twin) {
  if (!rec || !twin) return null;
  const w = gedWall(rec);
  if (!w) return null;
  const name = (w.name || "").trim().toLowerCase();
  const anchor = (r, rw) => {
    if (rw && Array.isArray(rw.walls) && rw.walls.length) return gedWallMid(rw.walls[0]);
    const ez = gedEnemies(r).zone;
    return ez && Array.isArray(ez.center) ? ez.center : null;
  };
  const myA = anchor(rec, w);
  let bestId = "", bestRec = null, bestScore = 1e9;
  for (const [id, r] of Object.entries(GED.recs || {})) {
    if (id === gt.id || !id.startsWith("extra/gate_")) continue;
    const rw = gedWall(r);
    if (!rw || rw.map !== twin.to) continue;
    const rName = (rw.name || "").trim().toLowerCase();
    if (name && rName && name === rName) { bestId = id; bestRec = r; bestScore = 0; break; }
    const oA = anchor(r, rw);
    if (myA && oA) {
      const d = Math.hypot(myA[0] - oA[0], myA[2] - oA[2]);
      if (d <= 6.0 && d < bestScore) { bestScore = d; bestId = id; bestRec = r; }
    }
  }
  if (!bestRec) {
    const lbl = twin.label || twin.age;
    return { state: "missing", label: `Not on ${lbl}`, cls: "ged-twin-miss", title: `No matching gate found on ${twin.to}` };
  }
  const near = (a, b, eps = 0.06) => Math.abs((Number(a) || 0) - (Number(b) || 0)) <= eps;
  const arrNear = (a, b) => Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, i) => near(v, b[i]));
  const tw = gedWall(bestRec);
  const diffs = [];
  if ((w.name || "").trim() !== (tw.name || "").trim()) diffs.push("name");
  const w1 = w.walls || [], w2 = tw.walls || [];
  if (w1.length !== w2.length || w1.some((seg, i) => !arrNear(seg[0], w2[i][0]) || !arrNear(seg[1], w2[i][1]))) diffs.push("walls");
  const z1 = gedEnemies(rec).zone, z2 = gedEnemies(bestRec).zone;
  if (!!z1 !== !!z2 || (z1 && z2 && (!arrNear(z1.center, z2.center) || !arrNear(z1.half, z2.half) || !near(z1.height, z2.height) || !near(z1.yaw || 0, z2.yaw || 0)))) diffs.push("zone");
  const c1 = rec.cameras || {}, c2 = bestRec.cameras || {};
  const camDiff = k => !!c1[k] !== !!c2[k] || (c1[k] && c2[k] && (!arrNear(c1[k].pos, c2[k].pos) || !near(c1[k].yaw, c2[k].yaw) || !near(c1[k].pitch, c2[k].pitch)));
  if (camDiff("trigger") || camDiff("unlock")) diffs.push("cameras");
  const p1 = rec.playtest, p2 = bestRec.playtest;
  if (!!p1 !== !!p2 || (p1 && p2 && (!arrNear(p1.pos, p2.pos) || !near(p1.yaw, p2.yaw, 1)))) diffs.push("playtest");
  if (gedIsUnused(rec) !== gedIsUnused(bestRec)) diffs.push("enabled");
  const shortId = bestId.replace("extra/", "");
  if (!diffs.length) {
    return { state: "same", id: bestId, label: `Matches ${shortId}`, cls: "ged-twin-same", title: `Identical to ${shortId} on ${twin.to}` };
  }
  return { state: "diff", id: bestId, diffs, label: `Differs (${diffs.join(", ")})`, cls: "ged-twin-diff", title: `Differs from ${shortId} on ${twin.to}: ${diffs.join(", ")}` };
}

async function gedCopyToAge(gt, targetTwin) {
  const rec = GED.recs[gt.id], w = gedWall(rec);
  const srcMap = (w && w.map) || (typeof S === "object" && S.map && S.map.name) || "";
  const twin = targetTwin || gedTwinMap(srcMap) || gedTwinMaps(srcMap)[0] || null;
  if (!rec || !w || !twin || GED.busy || EM.busy || UNDO.busy) return;
  const lbl = twin.label || twin.age;
  const base = undoBase(srcMap);
  const guards = typeof emGuards === "function" ? emGuards(gt).filter(r => r && !r.draft && r.fill === undefined) : [];
  const existing = gedTwinStatus(gt, rec, twin);
  const existingId = existing && existing.id && GED.recs[existing.id] ? existing.id : "";
  GED.busy = true; EM.busy = true;
  GED.msg = existingId ? `Syncing ${gt.id} -> ${existingId} (${twin.to})...` : `Copying ${gt.id} to ${twin.to}...`;
  emInfo();
  const entries = [];
  try {
    const gj = await get("/api/gates?map=" + encodeURIComponent(base));
    if (existingId && gj.gates && gj.gates[existingId]) {
      const twinRec = gj.gates[existingId];
      const before = gedWallParts(twinRec);
      const next = gedCopy(twinRec);
      const srcEz = gedEnemies(rec);
      if (Array.isArray(next.targets) && next.targets[0]) {
        next.targets[0].name = w.name;
        next.targets[0].walls = gedCopy(w.walls);
        if (w.spot !== undefined) next.targets[0].spot = gedCopy(w.spot);
        next.targets[0].map = twin.to;
      }
      if (!next.can_have) next.can_have = {};
      if (!next.can_have.enemies) next.can_have.enemies = {};
      if (srcEz.zone !== undefined) next.can_have.enemies.zone = gedCopy(srcEz.zone);
      if (rec.cameras !== undefined) next.cameras = gedCopy(rec.cameras); else delete next.cameras;
      if (rec.playtest !== undefined) next.playtest = gedCopy(rec.playtest); else delete next.playtest;
      const hasWatches = Array.isArray(next.watches) && next.watches.length > 0;
      if (hasWatches) {
        next.can_be_used = !gedIsUnused(rec);
        next.cannot_be_used_reason = rec.cannot_be_used_reason ?? null;
      }
      const unset = ["cameras", "playtest"].filter(k => k in twinRec && !(k in next));
      const payload = { op: "update", id: existingId, version: gj.version, rev: gj.revs[existingId], record: next };
      if (unset.length) payload.unset = unset;
      const upd = await post("/api/gates/edit", payload);
      GED.ver = upd.version; GED.revs[existingId] = upd.rev; GED.recs[existingId] = upd.record;
      undoPush(`synced ${gt.id} to ${existingId} (${lbl})`, [{ kind: "gate", map: base, id: existingId, before, after: gedWallParts(upd.record), rev: upd.rev }]);
      GED.msg = `Synced ${gt.id.replace("extra/", "")} to ${existingId.replace("extra/", "")} (${twin.to}).`;
    } else {
      const draft = gedCopy(rec);
      draft.watches = [];
      delete draft.held;
      draft.can_be_used = false;
      draft.cannot_be_used_reason = "new gate: not verified yet";
      draft.can_be_swapped = false;
      draft.cannot_be_swapped_reason = "new gate: not verified yet";
      if (Array.isArray(draft.targets) && draft.targets[0]) draft.targets[0].map = twin.to;
      const added = await post("/api/gates/edit", { op: "add", version: gj.version, raw: JSON.stringify(draft) });
      const newId = added.id;
      let gver = added.version, grev = added.rev;
      entries.push({ kind: "gate", map: base, id: newId, before: null, after: added.record, rev: grev });
      const nn = newId.startsWith("extra/gate_") ? newId.slice("extra/gate_".length) : "";
      const copiedIds = [];
      if (guards.length && nn) {
        let pver = (await get("/api/placements?map=" + encodeURIComponent(base))).version;
        for (let idx = 0; idx < guards.length; idx++) {
          const g = guards[idx];
          const cp = (await post("/api/enemies/copy-age", { map: srcMap, to: twin.to, id: g.id })).record;
          cp.id = `extra/gate/${nn}/${idx}`;
          cp.gate = newId;
          cp.setting = "enemy_gates";
          cp.origin = "hand";
          const pj = await post("/api/placements/edit", { op: "add", version: pver, record: cp });
          pver = pj.version;
          copiedIds.push(pj.record.id);
          entries.push({ kind: "placement", map: base, id: pj.record.id, before: null, after: pj.record, rev: pj.rev });
        }
      }
      const watches = copiedIds.map(pid => ({ placement: pid, reads: ["Dead", "Logic_Alive"], counted: true }));
      const finalPatch = { watches, can_be_used: !!copiedIds.length, cannot_be_used_reason: copiedIds.length ? null : "new gate: no guards copied" };
      if (copiedIds.length) {
        finalPatch.can_be_swapped = true;
        finalPatch.cannot_be_swapped_reason = null;
      }
      const upd = await post("/api/gates/edit", { op: "update", id: newId, version: gver, rev: grev, record: gedWallRecord(added.record, finalPatch) });
      entries[0].after = upd.record;
      entries[0].rev = upd.rev;
      GED.ver = upd.version; GED.revs[newId] = upd.rev; GED.recs[newId] = upd.record;
      undoPush(`copied ${gt.id} to ${lbl}`, entries);
      GED.msg = `Copied ${gt.id} to ${twin.to} as ${newId} (${copiedIds.length ? `active, ${copiedIds.length} guard${copiedIds.length === 1 ? "" : "s"}` : "held, no guards to copy"}). Switch to ${twin.to} to tweak it.`;
    }
  } catch (e) {
    GED.msg = `Copy to ${lbl} failed: ${e.message}`;
  }
  GED.busy = false; EM.busy = false; gedToast(GED.msg); emInfo(); touch();
}

function gedMetaControls(gt, box) {
  const rec = GED.recs[gt.id], b = gedWall(rec) || {};
  const savedName = b.name || "";
  const inp = el("input", { type: "text", id: "ged-name", value: savedName, placeholder: "Place name", disabled: GED.busy });
  const saveBtn = el("button", { id: "ged-name-save", textContent: "Rename", disabled: true, title: "Rename this gate (enabled when changed)" });
  const syncRename = () => {
    const curRec = GED.recs[gt.id], curName = ((curRec && gedWall(curRec)) || {}).name || "";
    const next = inp.value.trim();
    saveBtn.disabled = GED.busy || !next || next === curName;
  };
  const saveName = () => {
    if (GED.busy || !inp.isConnected) return;
    const curRec = GED.recs[gt.id], curName = ((curRec && gedWall(curRec)) || {}).name || "";
    const next = inp.value.trim();
    if (next === curName) return;
    if (!next) { GED.msg = "Place name cannot be empty."; emInfo(); return; }
    gedRun(gt.id, { name: next }, `renamed gate to ${next}`);
  };
  inp.addEventListener("input", syncRename);
  saveBtn.addEventListener("click", saveName);
  inp.addEventListener("change", saveName);
  inp.addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); saveName(); } });
  const rows = [gedProp("Place", inp, saveBtn)];
  const dt = typeof window !== "undefined" ? window.DevTools : null;
  if (dt && typeof dt.navLink === "function") {
    rows.push(el("div", { className: "row", style: "margin:2px 0;gap:4px" },
      dt.navLink("Open in Data", "dt-btn", dt.hrefData("gates", gt.id, { exact: true }), () => dt.openData("gates", gt.id, { exact: true }), "Open this gate in Data (Ctrl+click for new tab)")
    ));
  }
  const twins = gedTwinMaps(b.map || (typeof S === "object" && S.map && S.map.name) || "");
  if (twins.length && gt.id.startsWith("extra/gate_")) {
    const list = el("div", { className: "ged-twin-list", style: "display:flex;flex-direction:column;gap:4px;" });
    twins.forEach((twin, idx) => {
      const st = gedTwinStatus(gt, rec, twin);
      const hasTwin = !!(st && st.id);
      const lbl = twin.label || twin.age;
      const cpBtn = el("button", {
        ...(idx === 0 ? { id: "ged-copy-age" } : {}),
        className: "ged-copy-variant",
        textContent: hasTwin ? `Sync to ${lbl}` : `Copy to ${lbl}`,
        disabled: GED.busy || EM.busy || (st && st.state === "same"),
        title: hasTwin
          ? `Update ${st.id.replace("extra/", "")} on ${twin.to} to match this gate's walls, zone, cameras, and playtest spawn`
          : `Create an active copy of this wall gate, trigger zone, and guards on ${twin.to}`,
      });
      cpBtn.dataset.to = twin.to;
      cpBtn.addEventListener("click", () => { gedAddOff(); gedCopyToAge(gt, twin); });
      const badge = st ? el("span", { ...(idx === 0 ? { id: "ged-copy-age-status" } : {}), className: `dt-pill ${st.cls}`, textContent: st.label, title: st.title }) : null;
      list.append(el("div", { style: "display:flex;align-items:center;gap:6px;flex-wrap:wrap;" }, cpBtn, badge));
    });
    rows.push(gedProp("Copy to", list));
  }
  const heldWrap = el("div", {});
  gedHeldBox(gt, heldWrap, !!b.held);
  rows.push(heldWrap);
  box.append(gedSec("General", null, true, ...rows));
}

function gedHeldBox(gt, box, held) {
  const rec = GED.recs[gt.id];
  const cb = el("input", { type: "checkbox", id: "ged-held", checked: !held, disabled: GED.busy, title: "Unchecked gates (can_be_used: false) stay gray and dashed and are not built into seeds" });
  cb.addEventListener("change", () => {
    const use = cb.checked;
    if (use) {
      const nGuards = typeof emGuards === "function" ? emGuards(gt).length : (gt.watches || []).length;
      if (!nGuards) {
        cb.checked = false;
        GED.msg = `Cannot enable ${gt.id.replace("extra/", "")}: add at least one guard first.`;
        gedToast(GED.msg);
        emInfo();
        return;
      }
    }
    const reason = use ? null : ((rec && rec.cannot_be_used_reason) || "not ready yet");
    gedRun(gt.id, { can_be_used: use, cannot_be_used_reason: reason }, use ? "enabled the gate (can_be_used)" : "disabled the gate (not used)");
  });
  box.append(el("label", { style: "display:block;margin-top:4px" }, cb, el("span", { textContent: " Can be used (built in seeds)" })));
  if (held) {
    const rInp = el("input", { type: "text", id: "ged-unused-reason", value: (rec && rec.cannot_be_used_reason) || "", placeholder: "Why this gate cannot be used yet", disabled: GED.busy, style: "width:100%;margin:2px 0 4px" });
    rInp.addEventListener("change", () => {
      const next = rInp.value.trim();
      if (!next) { GED.msg = "cannot_be_used_reason cannot be empty when can_be_used is false."; emInfo(); return; }
      gedRun(gt.id, { can_be_used: false, cannot_be_used_reason: next }, "updated cannot_be_used_reason");
    });
    box.append(el("div", { className: "soft", style: "font-size:11px" }, el("span", { textContent: "Reason: " }), rInp));
  }
}

function gedControls(gt, box) {
  const rec = GED.recs[gt.id];
  if (GED.off || !rec) {
    box.append(el("div", { textContent: "Walls", style: "font-weight:600;margin-top:6px" }));
    box.append(el("div", { className: "warn", textContent: GED.off || "This gate is not in the gate file: its walls can't be edited." }));
    gedTryControls(gt, box);
    return;
  }
  if (gedIsChest(gt.id, rec)) {
    gedChestControls(gt, box);
    return;
  }
  if (!gedWall(rec)) {
    box.append(el("div", { className: "soft", style: "margin-top:4px", textContent: "Vanilla gate: walls and zone are only edited on custom gates (extra/gate_*)." }));
    gedTryControls(gt, box);
    if (GED.mode !== "silver") gedGuardControls(gt, box);
    return;
  }
  gedMetaControls(gt, box);
  gedTryControls(gt, box);
  const banner = el("div", { id: "ged-zone-banner", className: "ged-zone-banner", style: "display:none" });
  banner.dataset.id = gt.id;
  box.append(banner);
  const walls = gt.walls || [];
  const wallRows = walls.map((w, i) => {
    const pieces = gedWallPanels(w);
    const setPanels = nextN => {
      const n = Math.max(1, Math.min(30, nextN));
      if (n === pieces) return;
      const next = walls.map((seg, j) => (j === i ? gedWallWithPanels(seg, n) : gedCopy(seg)));
      gedRun(gt.id, { walls: next }, `set wall ${i + 1} to ${n} panel${n === 1 ? "" : "s"}`);
    };
    const dec = el("button", { className: "ged-icon-btn", textContent: "−", disabled: pieces <= 1 || GED.busy, title: "Remove one 4m panel" });
    dec.addEventListener("click", () => setPanels(pieces - 1));
    const inc = el("button", { className: "ged-icon-btn", textContent: "+", disabled: pieces >= 30 || GED.busy, title: "Add one 4m panel" });
    inc.addEventListener("click", () => setPanels(pieces + 1));
    const b = el("button", { className: "ged-rm ged-icon-btn", textContent: "×", disabled: walls.length <= 1 || GED.busy, title: walls.length <= 1 ? "A gate keeps at least one wall" : "Remove this wall" });
    b.addEventListener("click", () => {
      if (walls.length <= 1) { GED.msg = "A gate keeps at least one wall."; emInfo(); return; }
      gedAddOff();
      gedRun(gt.id, { walls: walls.filter((_, j) => j !== i).map(gedCopy) }, `removed wall ${i + 1}`);
    });
    return el("div", { className: "ged-wall-row" },
      el("span", { textContent: `Wall ${i + 1} · ${pieces * 4}m (${pieces} × 4m)` }),
      el("span", { style: "display:inline-flex;gap:3px;align-items:center" }, dec, inc, b)
    );
  });
  const a = el("button", { id: "ged-add", textContent: GED.add ? "Cancel add wall" : "+ Add wall", disabled: GED.busy, title: "Click the floor twice: the two ends of the new wall" });
  a.addEventListener("click", () => {
    if (GED.add) { gedAddOff(); GED.msg = "Add wall cancelled."; } else { GED.add = { id: gt.id, p1: null }; GED.msg = "Click the first end of the new wall on the floor."; }
    emInfo(); touch();
  });
  box.append(gedSec("Walls", walls.length, true, ...wallRows, el("div", { className: "row", style: "margin-top:2px" }, a)));
  gedZoneControls(gt, box);
  if (GED.mode !== "silver") gedGuardControls(gt, box);
  gedDeleteControls(gt, box);
  box.append(el("div", { id: "ged-msg", className: "soft", style: "font-size:11px;margin-top:4px", textContent: GED.msg || "Drag wall ends or zone handles to edit; changes auto-save on release." }));
}
function gedEnsureSlot() {
  if (GED.host) {
    const info = $("em-info");
    if (GED.host.id === "em-panel" || (info && info.parentNode === GED.host)) {
      let slot = $("em-gates");
      if (!slot) slot = el("div", { id: "em-gates" });
      const sec = $("em-sec-gates");
      if (sec && slot.parentNode === sec) return slot;
      if (info) {
        const idx = GED.host.children ? Array.prototype.indexOf.call(GED.host.children, info) : -1;
        const sidx = GED.host.children ? Array.prototype.indexOf.call(GED.host.children, slot) : -1;
        if (slot.parentNode !== GED.host || sidx !== idx - 1) info.before(slot);
      } else if (slot.parentNode !== GED.host) {
        GED.host.append(slot);
      }
      return slot;
    }
    return GED.host;
  }
  if (EM.open && $("em-info")) {
    const info = $("em-info");
    let slot = $("em-gates");
    if (!slot) slot = el("div", { id: "em-gates" });
    const sec = $("em-sec-gates");
    if (sec && slot.parentNode === sec) return slot;
    const p = info.parentNode;
    if (p) {
      const idx = p.children ? Array.prototype.indexOf.call(p.children, info) : -1;
      const sidx = p.children ? Array.prototype.indexOf.call(p.children, slot) : -1;
      if (slot.parentNode !== p || sidx !== idx - 1) info.before(slot);
    }
    return slot;
  }
  return null;
}
function gedRenderFilter(bar, gates) {
  if (!bar) return;
  const custom = gates.filter(g => String(g.id || "").startsWith("extra/gate_")).length;
  const vanilla = gates.length - custom;
  const warns = gates.filter(g => !!gedZoneBad(g)).length;
  const show = gates.length > 4 || (custom > 0 && vanilla > 0);
  if (!show) {
    GED.filter = "all";
    bar.style.display = "none";
    bar.replaceChildren();
    return;
  }
  bar.style.display = "flex";
  const opts = [
    ["all", `All (${gates.length})`],
    ["custom", `Custom (${custom})`],
    ["vanilla", `Vanilla (${vanilla})`],
    ["warn", `Warnings (${warns})`],
  ];
  bar.replaceChildren(...opts.map(([key, label]) => {
    const b = el("button", { type: "button", className: "dt-chip" + (GED.filter === key ? " on" : ""), textContent: label });
    b.dataset.filter = key;
    b.addEventListener("click", () => {
      GED.filter = key;
      const wrap = $("ged-wrap") || gedWrapEl;
      const list = $("ged-list") || gedById(wrap, "ged-list");
      gedRenderFilter(bar, gedAllGates());
      if (list) gedRenderList(list);
    });
    return b;
  }));
}
function gedRenderList(list) {
  list.replaceChildren();
  const allGates = gedAllGates();
  const wrap = $("ged-wrap") || gedWrapEl;
  const fbar = $("ged-filter") || gedById(wrap, "ged-filter");
  gedRenderFilter(fbar, allGates);
  if (!allGates.length) {
    list.append(el("div", { className: "soft", style: "padding:4px 6px", textContent: EM.gwhy || "no gates on this map" }));
    return;
  }
  const gates = allGates.filter(gt => {
    const isCustom = String(gt.id || "").startsWith("extra/gate_");
    if (GED.filter === "custom") return isCustom;
    if (GED.filter === "vanilla") return !isCustom;
    if (GED.filter === "warn") return !!gedZoneBad(gt);
    return true;
  });
  if (!gates.length) {
    list.append(el("div", { className: "soft", style: "padding:4px 6px", textContent: "No gates match this filter." }));
    return;
  }
  for (const gt of gates) {
    const on = EM.gsel === gt.id;
    const isCustom = String(gt.id || "").startsWith("extra/gate_");
    const item = el("div", {
      className: "ged-item" + (on ? " on" : ""),
      title: gt.id,
      style: "display:flex;align-items:center;justify-content:space-between;gap:6px;padding:4px 7px;cursor:pointer;border-bottom:1px solid #242a34;" + (on ? "background:#1e2a3a;outline:1px solid var(--hot);" : "")
    });
    const left = el("div", { style: "min-width:0;overflow:hidden" },
      el("div", { textContent: gt.id.replace("extra/", ""), style: "font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis" }),
      el("div", { className: "soft", textContent: gt.name || "(no name)", style: "font-size:11px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis" })
    );
    const tags = el("div", { style: "display:flex;gap:4px;flex:none;align-items:center" });
    const badZone = gedZoneBad(gt);
    if (badZone) tags.append(el("span", { className: "dt-pill ged-zone-pill", textContent: "! Zone", title: badZone.text }));
    tags.append(el("span", { className: "dt-pill " + (isCustom ? "ged-custom-pill" : "dim ged-vanilla-pill"), textContent: isCustom ? "Custom" : "Vanilla" }));
    if (gt.chest) tags.append(el("span", { className: "dt-pill ged-chest-pill", textContent: "Chest" }));
    if (gt.held) tags.append(el("span", { className: "dt-pill warn", textContent: "Held" }));
    if (GED.mode !== "silver") {
      const n = typeof emGuards === "function" ? emGuards(gt).length : (gt.watches || []).length;
      tags.append(el("span", { className: "dt-pill dim", textContent: `${n} guard${n === 1 ? "" : "s"}` }));
    }
    item.append(left, tags);
    item.addEventListener("click", () => {
      if (typeof MV !== "undefined" && MV.picked && MV.picked.size) MV.picked = new Set();
      if (EM.gsel !== gt.id) gedDisarmDel();
      EM.gsel = gt.id;
      const focusPt = (gt.chest && gt.chest.pos) || (typeof emAnchor === "function" && emAnchor(gt));
      if (focusPt) gedFocus(focusPt);
      gedRefresh();
      if (typeof emInfo === "function") emInfo();
      if (typeof touch === "function") touch();
    });
    list.append(item);
  }
}
function gedRefresh() {
  const slot = gedEnsureSlot();
  let wrap = $("ged-wrap") || gedWrapEl;
  if (!slot) {
    if (wrap) {
      wrap.style.display = "none";
      const list = gedById(wrap, "ged-list"), edit = gedById(wrap, "ged-edit");
      if (list) list.replaceChildren();
      if (edit) edit.replaceChildren();
      gedDetach($("ged-new") || gedNewEl);
    }
    if ($("em-gates")) $("em-gates").style.display = "none";
    return;
  }
  slot.style.display = "";
  if ($("em-gates") && slot !== $("em-gates")) $("em-gates").style.display = "none";
  if (!wrap) {
    wrap = el("div", { id: "ged-wrap", style: "margin-top:8px" },
      el("h3", { textContent: "Gates on this map" }),
      el("div", { id: "ged-filter", style: "display:none" }),
      el("div", { id: "ged-list", style: "max-height:180px;overflow-y:auto;margin-top:4px;border:1px solid var(--line);border-radius:5px;background:var(--bg)" }),
      el("div", { id: "ged-edit" })
    );
    gedWrapEl = wrap;
  }
  if (wrap.parentNode !== slot) {
    gedDetach(wrap);
    slot.append(wrap);
  }
  const active = gedActive();
  wrap.style.display = active || EM.open ? "" : "none";
  const list = gedById(wrap, "ged-list"), edit = gedById(wrap, "ged-edit");
  if (!active) {
    if (list) list.replaceChildren(el("div", { className: "soft", style: "padding:4px 6px", textContent: EM.gwhy || (gedMapName() ? "loading gates..." : "pick a map") }));
    gedDetach($("ged-new") || gedNewEl);
    if (edit) edit.replaceChildren();
    return;
  }
  gedRenderList(list);
  gedNewShow();
  const gt = gedSel();
  edit.replaceChildren();
  if (gt) {
    const isCustom = String(gt.id || "").startsWith("extra/gate_");
    const head = el("div", { className: "ged-det-head" },
      el("div", { className: "ged-det-title" },
        el("span", { textContent: `Gate ${gt.id.replace("extra/", "")}${gt.held ? " (held)" : ""}` })
      )
    );
    if (isCustom && GED.recs[gt.id]) {
      head.append(el("span", { id: "ged-autosave", className: "dt-pill ged-autosave-pill", textContent: "Auto-saved", title: "Every change saves straight to gates.json (Ctrl+Z undoes)" }));
    }
    edit.append(head);
    if (typeof emOpens === "function") edit.append(el("div", { className: "ged-det-sub", textContent: "Opens: " + emOpens(gt.opens) }));
    const hv = el("div", { id: "em-gate-hover", className: "soft", textContent: typeof emHoverText === "function" ? emHoverText(EM.hover) : "", style: EM.hover ? "margin-top:2px" : "display:none;margin-top:2px" });
    hv.dataset.gid = gt.id;
    edit.append(hv);
    if (GED.mode === "silver") {
      const srBtn = el("button", {
        id: "ged-sr-use",
        className: "on",
        textContent: "Use as SR target",
        disabled: GED.busy,
        title: "Use this gate as the Silver Rupee room target"
      });
      srBtn.addEventListener("click", () => {
        if (typeof GED.onUseForSilver === "function") GED.onUseForSilver(gt.id);
      });
      edit.append(el("div", { className: "row", style: "margin:4px 0 6px" }, srBtn));
    }
    gedControls(gt, edit);
  }
  gedHudShow();
}
function gedMount(host, opts) {
  const nextHost = host || null;
  const nextMode = (opts && opts.mode) || "enemies";
  const nextUse = (opts && opts.onUseForSilver) || null;
  if (GED.host !== nextHost || GED.mode !== nextMode) gedCancelTools();
  GED.host = nextHost;
  GED.mode = nextMode;
  GED.onUseForSilver = nextUse;
  if (GED.host && typeof S !== "undefined" && S.map) {
    if (EM.name !== S.map.name || (!GED.ver && !GED.off && !EM.gwhy && EM.why !== "loading...")) gedLoadMap(S.map.name);
  }
  gedRefresh();
}
