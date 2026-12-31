"use strict";
const MV = { picked: new Set(), map: "", drag: null, aim: null, mouse: null, hoverMouse: null, hover: null, hoverAlt: null, shift: false, clip: [], raf: 0, names: {}, all: [], nmap: "", special: false };
const MV_NAME = /^[a-z][a-z0-9_]{0,47}$/;
const mvVanilla = rows => rows.filter(r => r.origin === "vanilla");
const mvPreview = rows => rows.filter(r => r.fill !== undefined || !!r.draft);
const mvReadOnly = r => r.origin === "vanilla" || r.fill !== undefined || !!r.draft;
function mvRefuse(rows, what) {
  const n = mvVanilla(rows).length, p = mvPreview(rows).length;
  if (!n && !p) return false;
  if (p && !n) {
    emSay(`${p === 1 ? "A fill or reshuffle preview enemy" : `${p} preview enemies`} can't be ${what}: it is preview-only and not saved in enemy_placements.json. Shift+click drops it from the selection.`, true);
    return true;
  }
  emSay(`${n === 1 ? "A vanilla enemy" : `${n} vanilla enemies`}${p ? ` (and ${p} preview)` : ""} can't be ${what}: it is the game's own and is only shown here. Shift+click drops it from the selection.`, true);
  return true;
}
function mvChange(r, set, un) {
  const s = { ...set };
  if (r.origin === "generated") s.origin = "hand";
  return { id: r.id, set: s, unset: (un || []).slice() };
}
const MV_TURN = Math.PI / 12;
const MV_COLOUR = "#ffe066";
const mvRound = (v, n) => Math.round(v * n) / n;
const mvPos = p => p.map(v => mvRound(v, 1000));
const mvAt = e => { const C = $("gl"), b = C.getBoundingClientRect(); return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height]; };
const mvTyping = e => /^(INPUT|TEXTAREA|SELECT)$/.test((e.target || {}).tagName || "") || !!(e.target || {}).isContentEditable;

function mvRows() {
  if (MV.map !== EM.name) { MV.picked = new Set(); MV.map = EM.name; }
  if (!MV.picked.size || !EM.open || !S.map || S.map.name !== EM.name || EM.why) return [];
  return EM.rows.filter(r => MV.picked.has(r.id));
}
function mvOne() { const rs = mvRows(); return rs.length === 1 ? rs[0] : null; }
function mvHint() {
  const n = mvRows().length;
  if (!n) return "";
  return `${n} selected. Drag moves on ground, drag X/Y/Z arrows to move in 3D, drag the cyan ring or Q/E to turn (Shift snaps), Ctrl+C/V copies/pastes, Delete removes, Ctrl+Z undoes.`;
}
function mvRefresh() { emPlaceLine(); emInfo(); if (typeof rebuild === "function" && S.look && S.look.boxes) rebuild(); touch(); }
function mvClear() { if (!MV.picked.size) return; MV.picked = new Set(); mvRefresh(); }
function mvTurn(a, d) {
  let v = (a + d) % (2 * Math.PI);
  if (v > Math.PI) v -= 2 * Math.PI;
  if (v <= -Math.PI) v += 2 * Math.PI;
  return mvRound(v, 1000);
}

const mvDeg = r => r.origin === "vanilla" || Math.abs(r.rot_y || 0) > 6.5;
const mvRad = r => mvDeg(r) ? (r.rot_y || 0) * Math.PI / 180 : (r.rot_y || 0);
function mvTurnVal(r, raw, d) {
  if (!mvDeg(r)) return mvTurn(raw, d);
  const v = (raw + d * 180 / Math.PI) % 360;
  return mvRound(v < 0 ? v + 360 : v, 10);
}

function mvPrimary() {
  for (const r of mvRows()) if (emShown(r) && !mvReadOnly(r)) return r;
  return null;
}

function mvDraw(F, g) {
  const k = devicePixelRatio;
  const rows = mvRows();
  for (const r of rows) {
    if (!emShown(r)) continue;
    const p = project(F, r.pos); if (!p) continue;
    g.strokeStyle = MV_COLOUR; g.lineWidth = 2.5 * k;
    g.beginPath(); g.arc(p[0], p[1], 9 * k, 0, 7); g.stroke();
    if (mvReadOnly(r)) {
      const a = mvRad(r), q = project(F, [r.pos[0] + Math.sin(a) * 2, r.pos[1], r.pos[2] + Math.cos(a) * 2]);
      if (q) {
        const l = Math.hypot(q[0] - p[0], q[1] - p[1]);
        if (l > 1e-3) {
          const dx = (q[0] - p[0]) / l, dy = (q[1] - p[1]) / l;
          g.lineWidth = 2 * k; g.beginPath();
          g.moveTo(p[0] + dx * 9 * k, p[1] + dy * 9 * k);
          g.lineTo(p[0] + dx * 18 * k, p[1] + dy * 18 * k);
          g.stroke();
        }
      }
    }
  }
  const ref = mvPrimary();
  if (!ref || typeof gizmoDraw !== "function") return;
  const d = MV.drag;
  const active = d ? (d.kind === "turn" ? "yaw" : d.kind === "xz" ? "xz" : d.kind === "axis" ? d.part : "") : "";
  const hover = !d && MV.hover && MV.hover.r && MV.hover.r.id === ref.id ? MV.hover.part : "";
  gizmoDraw(F, g, ref.pos, { rot: true, yaw: mvRad(ref), active, hover });
  if (d && (d.kind === "axis" || d.kind === "turn") && typeof gedPillText === "function") {
    const p = project(F, ref.pos);
    if (p) {
      if (d.kind === "axis") gedPillText(g, p[0], p[1] - 18 * k, `${d.part.toUpperCase()} ${(d.delta || 0) >= 0 ? "+" : ""}${(d.delta || 0).toFixed(1)}m`);
      else gedPillText(g, p[0], p[1] - 18 * k, `${Math.round(mvRad(ref) * 180 / Math.PI)}°`);
    }
  }
}

function mvHitGizmo(x, y) {
  const ref = mvPrimary();
  if (!ref || typeof gizmoHit !== "function") return null;
  const gh = gizmoHit(frame(), ref.pos, x, y, { rot: true });
  return gh ? { r: ref, part: gh.part, vec: gh.vec } : null;
}

function mvPlane(x, y, py) {
  const { o, d: D } = screenRay(frame(), x, y);
  if (Math.abs(D[1]) < 1e-9) return null;
  const t = (py - o[1]) / D[1];
  return t > 0 ? add(o, D, t) : null;
}

function mvApplyDrag() {
  MV.raf = 0;
  const d = MV.drag, m = MV.mouse; if (!d || !m) return;
  if (d.kind === "alt") {
    const g = pickGround(m[0], m[1]); if (!g) return;
    d.ref.alt_spot = { ...d.ref.alt_spot, pos: [g[0], g[1], g[2]] };
  } else if (d.kind === "move") {
    const g = pickGround(m[0], m[1]); if (!g) return;
    const dl = [g[0] - d.g0[0], g[1] - d.g0[1], g[2] - d.g0[2]];
    for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) r.pos = [o.pos[0] + dl[0], o.pos[1] + dl[1], o.pos[2] + dl[2]]; }
  } else if (d.kind === "xz") {
    const ref = d.orig.get(d.ref.id);
    if (!ref || !d.g0) return;
    const g = mvPlane(m[0], m[1], ref.pos[1]); if (!g) return;
    let dx = g[0] - d.g0[0], dz = g[2] - d.g0[2];
    if (MV.shift) { dx = Math.round(dx * 2) / 2; dz = Math.round(dz * 2) / 2; }
    for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) r.pos = [o.pos[0] + dx, o.pos[1], o.pos[2] + dz]; }
  } else if (d.kind === "axis") {
    const ref = d.orig.get(d.ref.id);
    if (!ref || d.t0 === null || typeof gizmoAxisT !== "function") return;
    const t = gizmoAxisT(frame(), ref.pos, d.axis, m[0], m[1]);
    if (t === null) return;
    let delta = t - d.t0;
    if (MV.shift) delta = Math.round(delta * 2) / 2;
    d.delta = delta;
    for (const r of EM.rows) {
      const o = d.orig.get(r.id);
      if (o) r.pos = [o.pos[0] + d.axis[0] * delta, o.pos[1] + d.axis[1] * delta, o.pos[2] + d.axis[2] * delta];
    }
  } else {
    const ref = d.orig.get(d.ref.id);
    const ang = typeof gizmoRingAngle === "function" ? gizmoRingAngle(frame(), ref.pos, m[0], m[1]) : null;
    let delta = null;
    if (ang !== null && typeof d.a0 === "number") {
      delta = ang - d.a0;
    } else {
      const g = pickGround(m[0], m[1]) || mvPlane(m[0], m[1], ref.pos[1]); if (!g) return;
      const dx = g[0] - ref.pos[0], dz = g[2] - ref.pos[2];
      if (Math.hypot(dx, dz) < 0.3) return;
      delta = Math.atan2(dx, dz) - ref.rot;
    }
    if (MV.shift) {
      const snapped = Math.round((ref.rot + delta) / MV_TURN) * MV_TURN;
      delta = snapped - ref.rot;
    }
    for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) r.rot_y = mvTurnVal(r, o.raw, delta); }
  }
  d.moved = true; if (typeof rebuild === "function" && S.look && S.look.boxes) rebuild(); touch();
}

function mvRestore(d) {
  if (d.kind === "alt") {
    d.ref.alt_spot = d.origAlt;
    return;
  }
  for (const r of EM.rows) { const o = d.orig.get(r.id); if (o) { r.pos = o.pos; r.rot_y = o.raw; } }
  if (typeof rebuild === "function" && S.look && S.look.boxes) rebuild();
}

async function mvReload() {
  const name = S.map ? S.map.name : "";
  if (!name || name !== EM.name) return;
  const me = S.maps.find(m => m.name === name), age = me ? me.age : "";
  const j = await get("/api/enemies/placements?map=" + encodeURIComponent(undoBase(name)));
  if (EM.name === name) {
    EM.baseRows = j.rows.filter(r => !age || r.age === "both" || r.age === age);
    emSyncRows();
  }
}

function mvSync(rec) {
  const at = EM.baseRows.findIndex(x => x.id === rec.id);
  if (at < 0) return;
  EM.baseRows[at] = { ...EM.baseRows[at], ...emRec(rec) };
  for (const k of ["gate", "behavior", "alt_spot"]) if (!(k in rec)) delete EM.baseRows[at][k];
  emSyncRows();
}

async function mvNames() {
  const name = S.map ? S.map.name : "";
  if (!name || MV.nmap === name) return;
  MV.nmap = name;
  try {
    const j = await get("/api/enemies/placements?map=" + encodeURIComponent(undoBase(name)));
    MV.names = j.behaviors || {};
    MV.all = [...new Set(Object.values(MV.names).flat())].sort();
  } catch { MV.nmap = ""; return; }
  mvRefresh();
}

async function mvSave(label, changes, note) {
  if (EM.busy || UNDO.busy || !changes.length) { mvRefresh(); return; }
  const name = S.map.name, base = undoBase(name), entries = [];
  EM.busy = true; emSay(`Saving: ${label}...`);
  let bad = "", flipped = 0;
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(base));
    let ver = cur.version;
    const revs = cur.revs, old = new Map(cur.placements.map(r => [r.id, r]));
    const moved = changes.filter(c => c.set.pos);
    if (moved.length) {
      const rj = await post("/api/enemies/room", { map: name, points: moved.map(c => c.set.pos) });
      moved.forEach((c, i) => { c.set.room = rj.rooms[i]; });
    }
    for (const c of changes) {
      const o = old.get(c.id);
      if (!o) throw new Error(`enemy ${c.id} is no longer in the file`);
      const un = c.unset || [], keys = [...Object.keys(c.set), ...un, ...(c.set.pos ? ["spot"] : [])], before = {};
      for (const k of keys) if (k in o) before[k] = o[k];
      const body = { op: "update", id: c.id, version: ver, rev: revs[c.id], record: c.set, variant: name };
      if (un.length) body.unset = un;
      const j = await post("/api/placements/edit", body);
      ver = j.version;
      mvSync(j.record);
      if (o.origin === "generated" && j.record.origin !== "generated") flipped++;
      if (j.changed) {
        const after = {};
        for (const k of keys) after[k] = j.record[k];
        entries.push({ kind: "placement", map: base, id: c.id, before, after, rev: j.rev });
      }
    }
  } catch (e) {
    bad = e.message;
    try { await mvReload(); } catch (e2) { bad += ` (and the enemies can't be re-read: ${e2.message})`; }
  }
  if (entries.length) undoPush(label, entries);
  EM.busy = false;
  if (bad) emSay(`Not saved: ${bad}${entries.length ? ` (${entries.length} of ${changes.length} were saved and can be undone)` : ""}`, true);
  else {
    const tail = [flipped ? (flipped === 1 ? "It is now a hand-placed enemy." : `${flipped} are now hand-placed enemies.`) : "", note || ""].filter(Boolean).join(" ");
    emSay(`Saved: ${label}.${tail ? " " + tail : ""}`, !!note);
  }
  emShow(); mvRefresh();
  if (entries.length && typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") {
    window.DevTools.invalidateData();
  }
}

async function mvDelete() {
  const rows = mvRows();
  if (!rows.length || EM.busy || UNDO.busy || mvRefuse(rows, "deleted")) return;
  const name = S.map.name, base = undoBase(name), entries = [], deletedGuards = [];
  const label = rows.length === 1 ? `deleted ${rows[0].kind}` : `deleted ${rows.length} enemies`;
  EM.busy = true; emSay(`Saving: ${label}...`);
  let bad = "";
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(base));
    let ver = cur.version;
    const revs = cur.revs, old = new Map(cur.placements.map(r => [r.id, r]));
    for (const r of rows) {
      const o = old.get(r.id);
      if (!o) throw new Error(`enemy ${r.id} is no longer in the file`);
      const j = await post("/api/placements/edit", { op: "delete", id: r.id, version: ver, rev: revs[r.id] });
      ver = j.version;
      entries.push({ kind: "placement", map: base, id: r.id, before: o, after: null, rev: null, at: j.index, raw: j.text });
      const gate = o.gate || (typeof emGuardOf === "function" ? emGuardOf(r)[0] : "");
      if (gate) deletedGuards.push({ id: r.id, gate });
      EM.baseRows = EM.baseRows.filter(x => x.id !== r.id);
      emSyncRows();
      MV.picked.delete(r.id);
    }
  } catch (e) {
    bad = e.message;
    try { await mvReload(); } catch (e2) { bad += ` (and the enemies can't be re-read: ${e2.message})`; }
  }
  let undoRecs = entries;
  if (deletedGuards.length && typeof gedDropWatches === "function") {
    try {
      const dropped = await gedDropWatches(base, deletedGuards);
      if (Array.isArray(dropped) && dropped.length) {
        undoRecs = [...entries, ...dropped];
      }
    } catch (e) {
      bad = bad ? `${bad}; gate watches were not updated: ${e.message}` : `gate watches were not updated: ${e.message}`;
    }
  }
  if (undoRecs.length) undoPush(label, undoRecs);
  EM.busy = false;
  if (bad) emSay(`Not saved: ${bad}${entries.length ? ` (${entries.length} of ${rows.length} were deleted and can be undone)` : ""}`, true);
  else emSay(`Deleted ${entries.length}. Ctrl+Z brings them back.`);
  EM.hover = null; emShow(); mvRefresh();
  if (entries.length && typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") {
    window.DevTools.invalidateData();
  }
}

function mvCommit(d) {
  if (d.kind === "alt") {
    const nextAlt = { ...d.ref.alt_spot, pos: mvPos(d.ref.alt_spot.pos) };
    delete nextAlt.spot;
    mvSave(`moved alt_spot for ${d.ref.kind}`, [{ id: d.ref.id, set: { alt_spot: nextAlt } }]);
    return;
  }
  const rows = mvRows();
  if (d.kind === "move" || d.kind === "axis" || d.kind === "xz") mvSave(rows.length === 1 ? `moved ${rows[0].kind}` : `moved ${rows.length} enemies`, rows.map(r => mvChange(r, { pos: mvPos(r.pos) })));
  else mvSave(rows.length === 1 ? `turned ${rows[0].kind}` : `turned ${rows.length} enemies`, rows.map(r => mvChange(r, { rot_y: r.rot_y })));
}

function mvStart(e, kind, ref, extra) {
  const rows = mvRows();
  if (mvRefuse(rows, kind === "turn" ? "turned" : "moved")) return;
  const orig = new Map(rows.map(r => [r.id, { pos: r.pos.slice(), rot: mvRad(r), raw: r.rot_y || 0 }]));
  const [x, y] = mvAt(e);
  let g0 = null, t0 = null, a0 = null;
  if (kind === "move") {
    g0 = pickGround(x, y);
    if (!g0) { emSay("No floor under that click (the Collision layer must be on), so it can't be dragged.", true); return; }
  } else if (kind === "xz") {
    g0 = mvPlane(x, y, ref.pos[1]);
    if (!g0) return;
  } else if (kind === "axis" && extra && typeof gizmoAxisT === "function") {
    t0 = gizmoAxisT(frame(), ref.pos, extra.vec, x, y);
  } else if (kind === "turn" && typeof gizmoRingAngle === "function") {
    a0 = gizmoRingAngle(frame(), ref.pos, x, y);
  }
  MV.shift = !!e.shiftKey;
  MV.drag = { kind, g0, t0, a0, part: extra ? extra.part : "", axis: extra ? extra.vec : null, delta: 0, orig, ref, moved: false, x0: e.clientX, y0: e.clientY, far: kind === "axis" || kind === "turn" || kind === "xz" };
  MV.mouse = [x, y];
  try { $("gl").setPointerCapture(e.pointerId); } catch {}
}

function mvStartAim(r) {
  if (!r || mvRefuse([r], "turned")) return;
  MV.picked = new Set([r.id]);
  MV.map = EM.name;
  MV.aim = { id: r.id, pos: r.pos.slice(), rot: mvRad(r), raw: r.rot_y || 0 };
  emSay(`Aiming ${r.kind}: move cursor and left-click to set facing (Esc cancels).`);
  mvRefresh();
}

async function mvDuplicate(r) {
  if (!r || EM.busy || UNDO.busy || !S.map || mvRefuse([r], "duplicated")) return;
  const pos = [mvRound(r.pos[0] + 1.5, 1000), mvRound(r.pos[1], 1000), mvRound(r.pos[2], 1000)];
  await emPlace(0, 0, { h: { at: pos, normal: [0, 1, 0] }, kind: r.kind, yaw: mvRad(r) });
}

function mvCopy() {
  const rows = mvRows().filter(r => r.fill === undefined && !r.draft);
  if (!rows.length) return false;
  MV.clip = rows.map(r => ({ kind: r.kind, pos: r.pos.slice(), yaw: mvRad(r) }));
  emSay(`Copied ${rows.length === 1 ? rows[0].kind : `${rows.length} enemies`}. Ctrl+V pastes.`);
  return true;
}

async function mvPaste() {
  if (!MV.clip.length || EM.busy || UNDO.busy || !S.map || S.map.name !== EM.name || EM.why) return false;
  const items = MV.clip.slice();
  const anchor = items[0].pos;
  const ground = MV.hoverMouse && typeof pickGround === "function" ? pickGround(MV.hoverMouse[0], MV.hoverMouse[1]) : null;
  const base = ground ? ground : [anchor[0] + 1.5, anchor[1], anchor[2]];
  for (const it of items) {
    const pos = [
      mvRound(base[0] + (it.pos[0] - anchor[0]), 1000),
      mvRound(base[1] + (it.pos[1] - anchor[1]), 1000),
      mvRound(base[2] + (it.pos[2] - anchor[2]), 1000),
    ];
    await emPlace(0, 0, { h: { at: pos, normal: [0, 1, 0] }, kind: it.kind, yaw: it.yaw });
  }
  return true;
}

$("gl").addEventListener("pointerdown", e => {
  if (MV.aim) {
    if (e.button === 0) {
      e.stopImmediatePropagation(); e.preventDefault(); emDown = null;
      const a = MV.aim; MV.aim = null;
      const r = EM.rows.find(x => x.id === a.id);
      if (r) mvSave(`turned ${r.kind}`, [mvChange(r, { rot_y: r.rot_y })]);
      return;
    }
    const a = MV.aim; MV.aim = null;
    const r = EM.rows.find(x => x.id === a.id);
    if (r) r.rot_y = a.raw;
    emSay("Aim cancelled."); mvRefresh();
    return;
  }
  if (e.button !== 0 || !EM.open || EM.busy || UNDO.busy || MV.drag || emPlacing() || (typeof HZ !== "undefined" && HZ.open) || (typeof GED !== "undefined" && (GED.add || GED.nw || GED.mg || GED.drag)) || !S.map || S.map.name !== EM.name || EM.why) return;
  const [x, y] = mvAt(e), gh = mvHitGizmo(x, y);
  const altHit = !gh && typeof emPickAlt === "function" ? emPickAlt(x, y) : null;
  if (altHit) {
    if (altHit.fill !== undefined || altHit.draft) {
      emSay("Preview alt_spot is read-only and cannot be dragged.", true);
      return;
    }
    e.stopImmediatePropagation(); e.preventDefault(); emDown = null; $("gl").focus();
    EM.gsel = ""; EM.said = null;
    MV.picked = new Set([altHit.id]); MV.map = EM.name;
    MV.drag = { kind: "alt", ref: altHit, origAlt: structuredClone(altHit.alt_spot), moved: false, x0: e.clientX, y0: e.clientY, far: false };
    MV.mouse = [x, y];
    try { $("gl").setPointerCapture(e.pointerId); } catch {}
    mvRefresh();
    return;
  }
  const hit = (gh && gh.r) || emPick(x, y);
  if (!hit) return;
  e.stopImmediatePropagation(); e.preventDefault(); emDown = null; $("gl").focus();
  EM.gsel = ""; EM.said = null;
  if (gh) {
    if (gh.part === "ground") {
      const rows = mvRows().filter(r => !mvReadOnly(r));
      const changes = [];
      for (const r of rows) {
        const hit = typeof gedSnapGround === "function" ? gedSnapGround(r.pos[0], r.pos[2], r.pos[1], true) : null;
        if (hit) { r.pos = mvPos(hit); changes.push(mvChange(r, { pos: r.pos })); }
      }
      if (changes.length) mvSave(changes.length === 1 ? `snapped ${rows[0].kind} to ground` : `snapped ${changes.length} enemies to ground`, changes);
      else emSay("No ground found beneath selection.");
      mvRefresh();
      return;
    }
    mvStart(e, gh.part === "yaw" ? "turn" : gh.part === "xz" ? "xz" : "axis", gh.r, gh);
    mvRefresh();
    return;
  }
  if (e.shiftKey) { if (MV.picked.has(hit.id)) MV.picked.delete(hit.id); else MV.picked.add(hit.id); mvRefresh(); return; }
  if (!MV.picked.has(hit.id)) MV.picked = new Set([hit.id]);
  MV.map = EM.name;
  mvStart(e, "move", hit);
  mvRefresh();
}, true);

$("gl").addEventListener("pointermove", e => {
  MV.hoverMouse = mvAt(e);
  MV.shift = !!e.shiftKey;
  if (MV.aim) {
    const a = MV.aim, r = EM.rows.find(x => x.id === a.id);
    if (r) {
      const m = mvAt(e), g = pickGround(m[0], m[1]) || mvPlane(m[0], m[1], a.pos[1]);
      if (g) {
        const dx = g[0] - a.pos[0], dz = g[2] - a.pos[2];
        if (Math.hypot(dx, dz) >= 0.3) {
          r.rot_y = mvTurnVal(r, a.raw, Math.atan2(dx, dz) - a.rot);
          touch();
        }
      }
    }
    return;
  }
  const d = MV.drag;
  if (!d) {
    let changed = false;
    if (EM.open && S.map && S.map.name === EM.name && !EM.why) {
      const prevAlt = MV.hoverAlt ? MV.hoverAlt.id : "";
      MV.hoverAlt = typeof emPickAlt === "function" ? emPickAlt(...MV.hoverMouse) : null;
      const nextAlt = MV.hoverAlt ? MV.hoverAlt.id : "";
      if (nextAlt !== prevAlt) changed = true;
      if (MV.hoverAlt && typeof gedCursor === "function") gedCursor("grab");
      if (mvPrimary()) {
        const prev = MV.hover ? `${MV.hover.r.id}:${MV.hover.part}` : "";
        const gh = mvHitGizmo(...MV.hoverMouse);
        MV.hover = gh;
        const next = gh ? `${gh.r.id}:${gh.part}` : "";
        if (gh && typeof gedCursor === "function") gedCursor("pointer");
        if (next !== prev) changed = true;
      } else if (MV.hover) {
        MV.hover = null;
        changed = true;
      }
    } else if (MV.hover || MV.hoverAlt) {
      MV.hover = null;
      MV.hoverAlt = null;
      changed = true;
    }
    if (changed) touch();
    return;
  }
  e.stopImmediatePropagation();
  if (!d.far) { if (Math.abs(e.clientX - d.x0) + Math.abs(e.clientY - d.y0) < 4) return; d.far = true; }
  MV.mouse = mvAt(e);
  if (!MV.raf) MV.raf = requestAnimationFrame(mvApplyDrag);
}, true);

$("gl").addEventListener("pointerup", e => {
  const d = MV.drag; if (!d) return;
  MV.drag = null; emDown = null;
  e.stopImmediatePropagation();
  if (MV.raf) { cancelAnimationFrame(MV.raf); MV.raf = 0; mvApplyDrag(); }
  if (d.moved) mvCommit(d); else touch();
}, true);

$("gl").addEventListener("pointercancel", () => {
  const d = MV.drag; if (!d) return;
  MV.drag = null; mvRestore(d); touch();
}, true);

window.addEventListener("keydown", e => {
  if (e.altKey || mvTyping(e) || !EM.open || document.body.dataset.tab !== "map") return;
  const k = (e.key || "").toLowerCase();
  if (e.ctrlKey || e.metaKey) {
    if (k === "c" && mvRows().length) {
      e.preventDefault(); e.stopImmediatePropagation();
      mvCopy();
    } else if (k === "v" && MV.clip.length) {
      e.preventDefault(); e.stopImmediatePropagation();
      if (!MV.drag) mvPaste();
    }
    return;
  }
  const rows = mvRows(); if (!rows.length) return;
  if (e.key === "Escape") {
    if (MV.aim) {
      const a = MV.aim; MV.aim = null;
      const r = EM.rows.find(x => x.id === a.id);
      if (r) r.rot_y = a.raw;
      emSay("Aim cancelled."); mvRefresh(); return;
    }
    mvClear(); return;
  }
  if ((k === "q" || k === "e") && (typeof S === "undefined" || S.mode !== "fly")) {
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.repeat || MV.drag) return;
    const d = k === "q" ? MV_TURN : -MV_TURN;
    if (mvRefuse(rows, "turned")) return;
    mvSave(rows.length === 1 ? `turned ${rows[0].kind}` : `turned ${rows.length} enemies`, rows.map(r => mvChange(r, { rot_y: mvTurnVal(r, r.rot_y || 0, d) })));
  } else if (e.key === "Delete" || e.key === "Backspace") {
    e.preventDefault(); e.stopImmediatePropagation();
    if (!MV.drag) mvDelete();
  }
}, true);

function mvSwitch(r, on) {
  const un = [];
  if (!on && r.behavior) un.push("behavior");
  const set = on ? { origin: "special", always: true } : { origin: "hand", always: !!r.gate };
  mvSave(on ? `${r.kind} always appears` : `${r.kind} is hand-placed`, [{ id: r.id, set, unset: un }]);
}

function mvBehavior(r, text) {
  const name = text.trim();
  if (name === (r.behavior || "")) return;
  if (name && !MV_NAME.test(name)) { emSay("A behaviour name is lower case letters, digits and underscores, starting with a letter (48 at most).", true); mvRefresh(); return; }
  let note = "";
  if (name && !(MV.names[r.kind] || []).includes(name)) {
    note = MV.all.includes(name)
      ? `Warning: ${name} is not used by ${r.kind} anywhere in the data yet; check the randomizer's code handles it for this kind.`
      : `Warning: ${name} is a new behaviour, not in the data yet; the randomizer needs new code for it.`;
  }
  const un = name ? [] : ["behavior"];
  mvSave(name ? `${r.kind} behaviour ${name}` : `${r.kind} behaviour none`, [{ id: r.id, set: name ? { behavior: name } : {}, unset: un }], note);
  if (name) { MV.names[r.kind] = [...new Set([...(MV.names[r.kind] || []), name])].sort(); MV.all = [...new Set([...MV.all, name])].sort(); }
}

function mvControls(box) {
  const r = mvOne();
  if (!r || (EM.hover && EM.hover.id !== r.id)) return;
  mvNames();
  const part = el("div", { id: "mv-controls" });
  if (r.origin === "vanilla") {
    part.append(el("div", { className: "soft", textContent: "Vanilla: original spot can't be moved, turned or deleted." }));
  } else if (r.fill !== undefined || r.draft) {
    part.append(el("div", { className: "soft", textContent: r.draft ? "Reshuffle preview: read-only (not written to enemy_placements.json)." : `Fill ${r.fill} preview: read-only (not stored in enemy_placements.json).` }));
  } else {
    if (Array.isArray(EM.kinds) && EM.kinds.length) {
      const sel = el("select", { id: "mv-kind", style: "max-width:210px", disabled: EM.busy || UNDO.busy });
      const known = EM.kinds.some(k => k.kind === r.kind);
      if (!known) sel.append(el("option", { value: r.kind, textContent: r.kind }));
      for (const k of EM.kinds) sel.append(el("option", { value: k.kind, textContent: k.name ? `${k.name} (${k.kind})` : k.kind }));
      sel.value = r.kind;
      sel.addEventListener("change", () => {
        if (!sel.value || sel.value === r.kind) return;
        mvSave(`changed ${r.kind} to ${sel.value}`, [mvChange(r, { kind: sel.value })]);
      });
      part.append(el("div", { style: "margin:4px 0" }, el("span", { textContent: "Kind: " }), sel));
    }
    const aimBtn = el("button", { id: "mv-aim-btn", textContent: "Aim", disabled: EM.busy || UNDO.busy, title: "Click the map to aim this enemy's facing" });
    aimBtn.addEventListener("click", () => mvStartAim(r));
    const dupBtn = el("button", { id: "mv-dup-btn", textContent: "Duplicate", disabled: EM.busy || UNDO.busy, title: "Place a copy of this enemy nearby" });
    dupBtn.addEventListener("click", () => mvDuplicate(r));
    const delBtn = el("button", { id: "mv-del-btn", textContent: "Delete", disabled: EM.busy || UNDO.busy, title: "Delete this enemy placement (Ctrl+Z undoes)" });
    delBtn.addEventListener("click", () => mvDelete());
    part.append(el("div", { className: "row", style: "margin:4px 0;gap:4px" }, aimBtn, dupBtn, delBtn));
    const cb = el("input", { type: "checkbox", id: "mv-always", checked: r.origin === "special" });
    cb.addEventListener("change", () => mvSwitch(r, cb.checked));
    part.append(el("label", { title: "A special enemy appears at every extras amount. Off makes it a hand-placed one." }, cb, el("span", { textContent: " Always appears" })));
    if (r.origin === "special") {
      const list = el("datalist", { id: "mv-behaviors" });
      const mine = MV.names[r.kind] || [];
      for (const n of [...mine, ...MV.all.filter(n => !mine.includes(n))]) list.append(el("option", { value: n }));
      const inp = el("input", { type: "text", id: "mv-behavior", value: r.behavior || "", placeholder: "none", size: 18 });
      inp.setAttribute("list", "mv-behaviors");
      inp.addEventListener("change", () => mvBehavior(r, inp.value));
      part.append(el("div", {}, el("span", { textContent: "Behaviour: " }), inp, list));
    } else if (r.origin === "generated") {
      part.append(el("div", { className: "soft", textContent: "Generated: moving or turning it makes it hand-placed." }));
    }
  }
  if (r.fill === undefined && !r.draft) {
    const hasAlt = !!(r.alt_spot && Array.isArray(r.alt_spot.pos) && r.alt_spot.pos.length === 3);
    const altBox = el("div", { id: "mv-alt-box", style: "margin:6px 0 4px;padding:6px 8px;border:1px solid rgba(245,158,11,0.35);border-radius:6px;background:rgba(245,158,11,0.06);" });
    const altBtns = [];
    if (hasAlt) {
      altBox.append(el("div", { style: "font-size:11.5px;margin-bottom:4px;", textContent: `Alt placement: ${r.alt_spot.pos.map(v => Number(v).toFixed(2)).join(", ")}` }));
      const goAlt = el("button", { id: "mv-go-alt", className: "dt-btn", textContent: "Go to alt", title: "Focus camera on alt_spot diamond" });
      goAlt.addEventListener("click", () => {
        EM.altShow = true;
        if (typeof emFocusPoint === "function") emFocusPoint(r.alt_spot.pos, 14);
        emShow(); touch();
      });
      const goOrig = el("button", { id: "mv-go-orig", className: "dt-btn", textContent: "Go to original", title: "Focus camera on original enemy position" });
      goOrig.addEventListener("click", () => {
        if (typeof emFocusPoint === "function") emFocusPoint(r.pos, 16);
        touch();
      });
      const rmAlt = el("button", { id: "mv-rm-alt", className: "dt-btn danger", textContent: "Remove alt spot", disabled: EM.busy || UNDO.busy, title: "Remove alt_spot (Ctrl+Z undoes)" });
      rmAlt.addEventListener("click", () => mvSave(`removed alt_spot for ${r.kind}`, [{ id: r.id, set: {}, unset: ["alt_spot"] }]));
      altBtns.push(goAlt, goOrig, rmAlt);
    } else {
      altBox.append(el("div", { className: "soft", style: "font-size:11.5px;margin-bottom:4px;", textContent: "No alt placement set." }));
      const addAlt = el("button", { id: "mv-add-alt", className: "dt-btn", textContent: "Add alt spot", disabled: EM.busy || UNDO.busy, title: "Create an alt_spot diamond nearby (drag it to adjust, Ctrl+Z undoes)" });
      addAlt.addEventListener("click", () => {
        EM.altShow = true;
        const seedPos = mvPos([r.pos[0] + 1.5, r.pos[1], r.pos[2]]);
        mvSave(`added alt_spot for ${r.kind}`, [{ id: r.id, set: { alt_spot: { pos: seedPos } } }]);
      });
      altBtns.push(addAlt);
    }
    altBox.append(el("div", { className: "row", style: "gap:4px;flex-wrap:wrap;" }, ...altBtns));
    part.append(altBox);
  }
  const dt = typeof window !== "undefined" ? window.DevTools : null;
  if (dt && typeof dt.navLink === "function") {
    const rowQ = r.hash || r.id || r.kind;
    const links = el("div", { className: "row", style: "margin:4px 0;gap:4px" },
      dt.navLink("Open in Data", "dt-btn", dt.hrefData("placements", rowQ, { exact: true }), () => dt.openData("placements", rowQ, { exact: true }), "Open this placement in Data (Ctrl+click for new tab)"),
      dt.navLink("Kind in Data", "dt-btn", dt.hrefData("kinds", r.kind, { exact: true }), () => dt.openData("kinds", r.kind, { exact: true }), "Open this enemy kind in Data (Ctrl+click for new tab)")
    );
    part.append(links);
  }
  box.append(part);
}

function mvPlaceOpt(box) {
  if (!emPlacing()) return;
  const cb = el("input", { type: "checkbox", id: "mv-place-special", checked: MV.special });
  cb.addEventListener("change", () => { MV.special = cb.checked; });
  box.append(el("label", { title: "The enemies you place are special: they always appear." }, cb, el("span", { textContent: " Place as special (always appears)" })));
}

const mvPlaceFirst = emPlace;
emPlace = async function (...a) {
  const n = UNDO.steps.length;
  await mvPlaceFirst(...a);
  if (!MV.special || UNDO.steps.length !== n + 1) return;
  const step = UNDO.steps[n], rec = step.recs[0];
  if (step.recs.length !== 1 || rec.kind !== "placement" || rec.before !== null || !rec.after) return;
  EM.busy = true;
  try {
    const cur = await get("/api/placements?map=" + encodeURIComponent(rec.map));
    const j = await post("/api/placements/edit", { op: "update", id: rec.id, version: cur.version, rev: cur.revs[rec.id], record: { origin: "special", always: true } });
    rec.after = undoCopy(j.record); rec.rev = j.rev; step.label = step.label.replace("placed", "placed special");
    mvSync(j.record);
    emSay(`Placed ${rec.after.kind} as a special enemy (always appears).`);
  } catch (e) { emSay(`Placed, but not made special: ${e.message}`, true); }
  EM.busy = false; emShow(); mvRefresh();
};
