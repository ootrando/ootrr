"use strict";

const HZ_KINDS = [
  "giant_fireball",
  "sliding_spike",
  "orbit_spike",
  "flame_wall",
  "spinning_blade",
  "fireball_storm",
  "roaming_volvagia",
  "floor_spikes",
];

const HZ_LABELS = {
  giant_fireball: "Giant Fireball",
  sliding_spike: "Sliding Spike",
  orbit_spike: "Orbit Spike",
  flame_wall: "Flame Wall",
  spinning_blade: "Spinning Blade",
  fireball_storm: "Fireball Storm",
  roaming_volvagia: "Roaming Volvagia",
  floor_spikes: "Floor Spikes",
};

const HZ_COLORS = {
  giant_fireball: "#ff5722",
  sliding_spike: "#38bdf8",
  orbit_spike: "#a78bfa",
  flame_wall: "#fb923c",
  spinning_blade: "#facc15",
  fireball_storm: "#ef4444",
  roaming_volvagia: "#e879f9",
  floor_spikes: "#f43f5e",
};

const HZ_TWO_POINT_KINDS = new Set(["giant_fireball", "sliding_spike"]);
const HZ_POS_DRAG_MODES = new Set(["pos", "center", "area", "start", "axis", "xz"]);
const HZ_FIREBALL_LANE_RADIUS = 1.5;
const HZ_FLAME_BURN_RADIUS = 3.0;
const HZ_FLAME_SIGN_RADIUS = 7.0;
const HZ_FLAME_HALF_LEN = 1.875;
const HZ_FLAME_HALF_THICK = 0.3;
const HZ_FLAME_HEIGHT = 2.2;
const HZ_FLAME_HANDLE_DIST = 2.6;
const HZ_SPIKES_MIN = [-2.0, 0.0, -2.0];
const HZ_SPIKES_MAX = [2.0, 1.5, 2.0];
const HZ_SPIKES_HANDLE_DIST = 2.5;
const HZ_BLADE_SWEEP_RADIUS = 10.0;
const HZ_VOLVAGIA_BASE_RADIUS = 12.0;
const HZ_CIRCLE_EPS = 0.05;
const HZ_PREVIEW_OFFSET = 6.0;
const HZ_PREVIEW_LIFT = 0.5;

const HZ = {
  open: false,
  map: "",
  rev: "",
  revs: {},
  rows: [],
  sel: "",
  ptSel: "",
  addKind: "giant_fireball",
  placing: null,
  drag: null,
  hover: null,
  shift: false,
  mouse: null,
  raf: 0,
  busy: false,
  trying: false,
  onlySelected: false,
  msg: "",
  msgBad: false,
  tryStatus: "",
  tryBad: false,
  tryPollTimer: 0,
  loadSeq: 0,
  down: null,
};

function hzRound(v, scale = 100) {
  const n = Number(v);
  if (!Number.isFinite(n)) return 0;
  const r = Math.round(n * scale) / scale;
  return r === 0 ? 0 : r;
}

function hzVec3(p, scale = 100) {
  if (!Array.isArray(p) || p.length < 3) return [0, 0, 0];
  return [hzRound(p[0], scale), hzRound(p[1], scale), hzRound(p[2], scale)];
}

function hzCopy(v) {
  return v === null || v === undefined ? null : JSON.parse(JSON.stringify(v));
}

function hzSegmentInfo(start, end) {
  const s = hzVec3(start);
  const e = hzVec3(end);
  const dx = e[0] - s[0];
  const dy = e[1] - s[1];
  const dz = e[2] - s[2];
  const length = hzRound(Math.hypot(dx, dz), 1000);
  const yaw = length > 1e-6 ? hzRound(Math.atan2(dx, dz), 1000) : 0;
  const mid = [hzRound((s[0] + e[0]) * 0.5), hzRound((s[1] + e[1]) * 0.5), hzRound((s[2] + e[2]) * 0.5)];
  return { dx: hzRound(dx, 1000), dy: hzRound(dy, 1000), dz: hzRound(dz, 1000), length, yaw, mid };
}

function hzDragEndpoint(start, target, minLen = 0.5) {
  const s = hzVec3(start);
  const t = hzVec3(target);
  let dx = t[0] - s[0];
  let dz = t[2] - s[2];
  let dist = Math.hypot(dx, dz);
  let end = t.slice();
  if (dist < minLen) {
    if (dist < 1e-6) {
      dx = minLen;
      dz = 0;
    } else {
      dx = (dx / dist) * minLen;
      dz = (dz / dist) * minLen;
    }
    end = [hzRound(s[0] + dx), t[1], hzRound(s[2] + dz)];
    dist = minLen;
  }
  const info = hzSegmentInfo(s, end);
  return { start: s, end, length: info.length, yaw: info.yaw };
}

function hzOrbitShape(rx, rz) {
  const a = Math.max(0.1, hzRound(Math.abs(Number(rx) || 0), 100));
  const b = Math.max(0.1, hzRound(Math.abs(Number(rz) || 0), 100));
  const isCircle = Math.abs(a - b) < HZ_CIRCLE_EPS;
  return { shape: isCircle ? "circle" : "oval", radius_x: a, radius_z: b, isCircle };
}

function hzOrbitPoints(center, rx, rz, yaw = 0, segments = 16) {
  const c = hzVec3(center);
  const a = Math.max(0.1, Number(rx) || 1);
  const b = Math.max(0.1, Number(rz) || 1);
  const y = Number(yaw) || 0;
  const cy = Math.cos(y);
  const sy = Math.sin(y);
  const n = Math.max(8, Math.floor(segments) || 16);
  const pts = [];
  for (let i = 0; i < n; i++) {
    const t = (i / n) * Math.PI * 2;
    const lx = a * Math.cos(t);
    const lz = b * Math.sin(t);
    const wx = c[0] + lx * cy + lz * sy;
    const wz = c[2] - lx * sy + lz * cy;
    pts.push([hzRound(wx, 1000), c[1], hzRound(wz, 1000)]);
  }
  return pts;
}

function hzOrbitHandlePos(center, radius, yaw, axis) {
  const c = hzVec3(center);
  const r = Math.max(0.1, Number(radius) || 1);
  const y = Number(yaw) || 0;
  const cy = Math.cos(y);
  const sy = Math.sin(y);
  if (axis === "x") return [hzRound(c[0] + r * cy, 1000), c[1], hzRound(c[2] - r * sy, 1000)];
  return [hzRound(c[0] + r * sy, 1000), c[1], hzRound(c[2] + r * cy, 1000)];
}

function hzOrbitScaleFromPoint(center, yaw, pt, axis, minR = 0.5) {
  const c = hzVec3(center);
  const p = hzVec3(pt);
  const dx = p[0] - c[0];
  const dz = p[2] - c[2];
  const y = Number(yaw) || 0;
  const cy = Math.cos(y);
  const sy = Math.sin(y);
  const proj = axis === "x" ? (dx * cy - dz * sy) : (dx * sy + dz * cy);
  return hzRound(Math.max(minR, Math.abs(proj)), 100);
}

function hzVolvagiaHoles(center, scale = 1.0) {
  const c = hzVec3(center);
  const s = Math.max(0.1, Number(scale) || 1.0);
  const r = HZ_VOLVAGIA_BASE_RADIUS * s;
  const pts = [];
  for (let i = 0; i < 8; i++) {
    const a = (i / 8) * Math.PI * 2;
    pts.push([hzRound(c[0] + Math.cos(a) * r, 1000), c[1], hzRound(c[2] + Math.sin(a) * r, 1000)]);
  }
  return pts;
}

function hzFlameWallRings(pos) {
  return { center: hzVec3(pos), burnRadius: HZ_FLAME_BURN_RADIUS, signRadius: HZ_FLAME_SIGN_RADIUS };
}

function hzFlameWallGeom(pos, yaw = 0) {
  const c = hzVec3(pos);
  const y = Number(yaw) || 0;
  const cy = Math.cos(y);
  const sy = Math.sin(y);
  const ux = cy;
  const uz = -sy;
  const nx = sy;
  const nz = cy;
  const pt = (lx, ly, lz) => [
    hzRound(c[0] + lx * ux + lz * nx, 1000),
    hzRound(c[1] + ly, 1000),
    hzRound(c[2] + lx * uz + lz * nz, 1000),
  ];
  const bot = [
    pt(-HZ_FLAME_HALF_LEN, 0, -HZ_FLAME_HALF_THICK),
    pt(HZ_FLAME_HALF_LEN, 0, -HZ_FLAME_HALF_THICK),
    pt(HZ_FLAME_HALF_LEN, 0, HZ_FLAME_HALF_THICK),
    pt(-HZ_FLAME_HALF_LEN, 0, HZ_FLAME_HALF_THICK),
  ];
  const top = [
    pt(-HZ_FLAME_HALF_LEN, HZ_FLAME_HEIGHT, -HZ_FLAME_HALF_THICK),
    pt(HZ_FLAME_HALF_LEN, HZ_FLAME_HEIGHT, -HZ_FLAME_HALF_THICK),
    pt(HZ_FLAME_HALF_LEN, HZ_FLAME_HEIGHT, HZ_FLAME_HALF_THICK),
    pt(-HZ_FLAME_HALF_LEN, HZ_FLAME_HEIGHT, HZ_FLAME_HALF_THICK),
  ];
  return {
    p0: pt(-HZ_FLAME_HALF_LEN, 0, 0),
    p1: pt(HZ_FLAME_HALF_LEN, 0, 0),
    bot,
    top,
    handle: pt(HZ_FLAME_HANDLE_DIST, 0, 0),
    normal: [hzRound(nx, 1000), 0, hzRound(nz, 1000)],
  };
}

function hzFloorSpikesGeom(pos, yaw = 0, scale = 1.0) {
  const c = hzVec3(pos);
  const y = Number(yaw) || 0;
  const s = Math.max(0.1, Number(scale) || 1.0);
  const cy = Math.cos(y);
  const sy = Math.sin(y);
  const pt = (lx, ly, lz) => [
    hzRound(c[0] + (lx * cy + lz * sy) * s, 1000),
    hzRound(c[1] + ly * s, 1000),
    hzRound(c[2] + (-lx * sy + lz * cy) * s, 1000),
  ];
  const x0 = HZ_SPIKES_MIN[0], x1 = HZ_SPIKES_MAX[0];
  const y0 = HZ_SPIKES_MIN[1], y1 = HZ_SPIKES_MAX[1];
  const z0 = HZ_SPIKES_MIN[2], z1 = HZ_SPIKES_MAX[2];
  const bot = [pt(x0, y0, z0), pt(x1, y0, z0), pt(x1, y0, z1), pt(x0, y0, z1)];
  const top = [pt(x0, y1, z0), pt(x1, y1, z0), pt(x1, y1, z1), pt(x0, y1, z1)];
  return {
    bot,
    top,
    handle: pt(HZ_SPIKES_HANDLE_DIST, 0, 0),
  };
}

function hzValidateReadiness(canBeUsed, reason) {
  const usable = !!canBeUsed;
  if (usable) {
    return { ok: true, can_be_used: true, cannot_be_used_reason: null };
  }
  const trimmed = typeof reason === "string" ? reason.trim() : "";
  if (!trimmed) {
    return { ok: false, error: "cannot_be_used_reason is required when can_be_used is false" };
  }
  return { ok: true, can_be_used: false, cannot_be_used_reason: trimmed };
}

function hzNormalizePatch(patch) {
  const out = hzCopy(patch || {});
  if ("can_be_used" in out || "cannot_be_used_reason" in out) {
    const check = hzValidateReadiness(out.can_be_used, out.cannot_be_used_reason);
    if (!check.ok) return { ok: false, error: check.error };
    out.can_be_used = check.can_be_used;
    out.cannot_be_used_reason = check.cannot_be_used_reason;
  }
  return { ok: true, record: out };
}

function hzIsDungeonMap(mapName) {
  if (!mapName) return false;
  const s = String(mapName);
  if (/_(Child|Adult)(?:_|$)/.test(s)) return false;
  if (typeof S !== "undefined" && S && Array.isArray(S.maps)) {
    const m = S.maps.find(x => x && x.name === s);
    if (m && m.age) return false;
  }
  return true;
}

function hzPrimaryPos(rec) {
  if (!rec || typeof rec !== "object") return [0, 0, 0];
  for (const k of ["pos", "center", "start", "area"]) {
    if (Array.isArray(rec[k]) && rec[k].length === 3) return rec[k];
  }
  return [0, 0, 0];
}

function hzTargetPos(rec) {
  if (!rec || typeof rec !== "object") return [0, 0, 0];
  if (rec.kind === "sliding_spike" && Array.isArray(rec.start) && Array.isArray(rec.end)) {
    return [
      (Number(rec.start[0]) + Number(rec.end[0])) * 0.5,
      (Number(rec.start[1]) + Number(rec.end[1])) * 0.5,
      (Number(rec.start[2]) + Number(rec.end[2])) * 0.5,
    ];
  }
  return hzVec3(hzPrimaryPos(rec));
}

function hzYawToward(from, to) {
  const dx = Number(to[0]) - Number(from[0]);
  const dz = Number(to[2]) - Number(from[2]);
  if (Math.hypot(dx, dz) <= 1e-4) return 0;
  const deg = ((Math.atan2(dx, dz) * 180 / Math.PI) % 360 + 360) % 360;
  return hzRound(deg, 100);
}

function hzStormRadius(rec) {
  if (rec && Number(rec.radius) > 0) return hzRound(Number(rec.radius), 100);
  if (rec && Array.isArray(rec.size) && rec.size.length >= 3) {
    return hzRound(Math.max(1.0, Math.max(Math.abs(Number(rec.size[0]) || 0), Math.abs(Number(rec.size[2]) || 0)) * 0.5), 100);
  }
  return 30.0;
}

function hzAutoPlaytest(row) {
  if (!row || typeof row !== "object") return null;
  let pos = null;
  if (row.kind === "giant_fireball" && Array.isArray(row.start) && Array.isArray(row.end)) {
    const dx = Number(row.end[0]) - Number(row.start[0]);
    const dz = Number(row.end[2]) - Number(row.start[2]);
    const len = Math.hypot(dx, dz);
    const ox = len > 1e-4 ? -dz / len : 0;
    const oz = len > 1e-4 ? dx / len : 1;
    pos = [Number(row.start[0]) + ox * HZ_PREVIEW_OFFSET, Number(row.start[1]) + HZ_PREVIEW_LIFT, Number(row.start[2]) + oz * HZ_PREVIEW_OFFSET];
  } else if (row.kind === "sliding_spike" && Array.isArray(row.start) && Array.isArray(row.end)) {
    const mx = (Number(row.start[0]) + Number(row.end[0])) * 0.5;
    const my = (Number(row.start[1]) + Number(row.end[1])) * 0.5;
    const mz = (Number(row.start[2]) + Number(row.end[2])) * 0.5;
    const dx = Number(row.end[0]) - Number(row.start[0]);
    const dz = Number(row.end[2]) - Number(row.start[2]);
    const len = Math.hypot(dx, dz);
    const ox = len > 1e-4 ? -dz / len : 0;
    const oz = len > 1e-4 ? dx / len : 1;
    pos = [mx + ox * HZ_PREVIEW_OFFSET, my + HZ_PREVIEW_LIFT, mz + oz * HZ_PREVIEW_OFFSET];
  } else if (row.kind === "orbit_spike" && Array.isArray(row.center)) {
    const r = Math.max(Number(row.radius_x) || 3.5, Number(row.radius_z) || 3.5) + HZ_PREVIEW_OFFSET;
    pos = [Number(row.center[0]), Number(row.center[1]) + HZ_PREVIEW_LIFT, Number(row.center[2]) + r];
  } else if (row.kind === "flame_wall" && Array.isArray(row.pos)) {
    const y = Number(row.yaw) || 0;
    pos = [Number(row.pos[0]) + Math.sin(y) * HZ_PREVIEW_OFFSET, Number(row.pos[1]) + HZ_PREVIEW_LIFT, Number(row.pos[2]) + Math.cos(y) * HZ_PREVIEW_OFFSET];
  } else if (row.kind === "spinning_blade" && Array.isArray(row.pos)) {
    pos = [Number(row.pos[0]), Number(row.pos[1]) + HZ_PREVIEW_LIFT, Number(row.pos[2]) + HZ_BLADE_SWEEP_RADIUS + 2.0];
  } else if (row.kind === "fireball_storm" && Array.isArray(row.area)) {
    const off = hzStormRadius(row) + HZ_PREVIEW_OFFSET;
    pos = [Number(row.area[0]), Number(row.area[1]) + HZ_PREVIEW_LIFT, Number(row.area[2]) + off];
  } else if (row.kind === "roaming_volvagia" && Array.isArray(row.center)) {
    const off = Math.max(10.0 * (Number(row.scale) || 1.0), HZ_PREVIEW_OFFSET);
    pos = [Number(row.center[0]), Number(row.center[1]) + HZ_PREVIEW_LIFT, Number(row.center[2]) + off];
  } else if (row.kind === "floor_spikes" && Array.isArray(row.pos)) {
    const y = Number(row.yaw) || 0;
    const off = 2.0 * (Number(row.scale) || 1.0) + 2.5;
    pos = [Number(row.pos[0]) + Math.sin(y) * off, Number(row.pos[1]) + HZ_PREVIEW_LIFT, Number(row.pos[2]) + Math.cos(y) * off];
  } else {
    const p = hzPrimaryPos(row);
    pos = [Number(p[0]), Number(p[1]) + HZ_PREVIEW_LIFT, Number(p[2]) + HZ_PREVIEW_OFFSET];
  }
  const rounded = hzVec3(pos);
  return { pos: rounded, yaw: hzYawToward(rounded, hzTargetPos(row)) };
}

function hzPlaytestOf(row) {
  if (!row || typeof row !== "object") return null;
  if (row.playtest && Array.isArray(row.playtest.pos) && row.playtest.pos.length === 3) {
    return { pos: hzVec3(row.playtest.pos), yaw: hzRound(Number(row.playtest.yaw) || 0, 100) };
  }
  return hzAutoPlaytest(row);
}

function hzRecordMaps(rec) {
  if (!rec || typeof rec !== "object") return [];
  if (Array.isArray(rec.maps) && rec.maps.length) return rec.maps.slice();
  if (typeof rec.map === "string" && rec.map) return [rec.map];
  return [];
}

function hzFilterRows(rows, opts) {
  const list = Array.isArray(rows) ? rows : [];
  const o = opts || {};
  const kind = o.kind && o.kind !== "all" ? String(o.kind) : "";
  const map = o.map ? String(o.map) : "";
  const ready = o.ready || "all";
  const q = String(o.q || "").trim().toLowerCase();
  return list.filter(r => {
    if (!r) return false;
    if (kind && r.kind !== kind) return false;
    if (map) {
      const maps = Array.isArray(r.maps) && r.maps.length ? r.maps : (r.map ? [r.map] : []);
      if (!maps.includes(map) && r.map !== map) return false;
    }
    if (ready === "usable" && !r.can_be_used) return false;
    if ((ready === "unusable" || ready === "cannot_be_used") && r.can_be_used) return false;
    if (q) {
      const hay = [
        r.id || "",
        r.kind || "",
        HZ_LABELS[r.kind] || "",
        r.map || "",
        Array.isArray(r.maps) ? r.maps.join(" ") : "",
        r.note || "",
        r.cannot_be_used_reason || "",
        r.summary || "",
      ].join(" ").toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });
}

function hzSummarizeRows(rows) {
  const list = Array.isArray(rows) ? rows : [];
  const byKind = {};
  for (const k of HZ_KINDS) byKind[k] = { total: 0, can_be_used: 0, cannot_be_used: 0 };
  let total = 0;
  let usable = 0;
  let unusable = 0;
  for (const r of list) {
    if (!r) continue;
    total++;
    const ok = !!r.can_be_used;
    if (ok) usable++;
    else unusable++;
    if (byKind[r.kind]) {
      byKind[r.kind].total++;
      if (ok) byKind[r.kind].can_be_used++;
      else byKind[r.kind].cannot_be_used++;
    }
  }
  return { total, can_be_used: usable, cannot_be_used: unusable, by_kind: byKind };
}

function hzDefaultRecord(kind, mapName, point, room, endPoint) {
  const p = hzVec3(point || [0, 0, 0]);
  const rec = {
    kind,
    map: mapName || "SpiritTemple",
    can_be_used: false,
    cannot_be_used_reason: "untested draft",
  };
  if (hzIsDungeonMap(rec.map) && typeof room === "number" && Number.isFinite(room)) {
    rec.room = Math.trunc(room);
  }
  if (kind === "giant_fireball") {
    const e = endPoint ? hzDragEndpoint(p, endPoint).end : [hzRound(p[0] + 8), p[1], p[2]];
    rec.start = p;
    rec.end = e;
    rec.speed = 7.0;
    rec.cooldown = 90.0;
  } else if (kind === "sliding_spike") {
    const e = endPoint ? hzDragEndpoint(p, endPoint).end : [hzRound(p[0] + 6), p[1], p[2]];
    rec.start = p;
    rec.end = e;
    rec.speed = 6.0;
  } else if (kind === "orbit_spike") {
    rec.center = p;
    rec.radius_x = 3.5;
    rec.radius_z = 3.5;
    rec.yaw = 0.0;
    rec.speed = 6.0;
    rec.reverse = true;
  } else if (kind === "flame_wall") {
    rec.pos = p;
    rec.yaw = 0.0;
  } else if (kind === "spinning_blade") {
    rec.pos = p;
    rec.speed = 55.0;
  } else if (kind === "fireball_storm") {
    rec.area = p;
    rec.radius = 30.0;
    rec.size = [60.0, 20.0, 60.0];
    rec.manager = [p[0], hzRound(p[1] + 5.0), p[2]];
    rec.volcano = [0.0, 1.0];
    rec.interval = 300.0;
    rec.interval_jitter = 5.0;
    rec.fall = 3.5;
    rec.pool_size = 10;
    rec.pool_jitter = 5;
  } else if (kind === "roaming_volvagia") {
    rec.center = p;
    rec.scale = 1.0;
    rec.lift = 0.0;
  } else if (kind === "floor_spikes") {
    rec.pos = p;
    rec.yaw = 0.0;
    rec.scale = 1.0;
  }
  return rec;
}

function hzAt(e) {
  const C = $("gl");
  const b = C.getBoundingClientRect();
  return [(e.clientX - b.left) * C.width / b.width, (e.clientY - b.top) * C.height / b.height];
}

function hzTyping(e) {
  const t = (e && e.target) || {};
  return /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName || "") || !!t.isContentEditable;
}

function hzPlane(x, y, py) {
  if (typeof frame !== "function" || typeof add !== "function") return null;
  const F = frame();
  const dx = (x / F.w * 2 - 1) / F.ax;
  const dy = (1 - y / F.h * 2) / F.k;
  const D = add(add(F.f, F.r, dx), F.u, dy);
  if (Math.abs(D[1]) < 1e-9) return null;
  const t = (py - F.e[1]) / D[1];
  return t > 0 ? add(F.e, D, t) : null;
}

function hzGround(x, y, fallbackY) {
  const g = typeof pickGround === "function" ? pickGround(x, y) : null;
  return g || hzPlane(x, y, fallbackY || 0);
}

function hzSelected() {
  return HZ.rows.find(r => r.id === HZ.sel) || null;
}

function hzSay(text, bad) {
  HZ.msg = text || "";
  HZ.msgBad = !!bad;
  hzRenderPanel();
}

function hzBadge() {
  const b = typeof $ === "function" ? $("hz-badge") : null;
  if (!b) return;
  b.textContent = HZ.rows.length ? String(HZ.rows.length) : "";
}

function hzDrawPolyline(F, g, pts, closed) {
  if (!pts || pts.length < 2) return;
  g.beginPath();
  let started = false;
  for (let i = 0; i < pts.length; i++) {
    const p = project(F, pts[i]);
    if (!p) { started = false; continue; }
    if (!started) { g.moveTo(p[0], p[1]); started = true; }
    else g.lineTo(p[0], p[1]);
  }
  if (closed && started) {
    const p0 = project(F, pts[0]);
    if (p0) g.lineTo(p0[0], p0[1]);
  }
  g.stroke();
}

function hzDrawCircle(F, g, center, radius, segments = 24) {
  const pts = hzOrbitPoints(center, radius, radius, 0, segments);
  hzDrawPolyline(F, g, pts, true);
}

function hzDrawDot(F, g, pt, r, fill, stroke) {
  const p = project(F, pt);
  if (!p) return null;
  const k = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
  g.fillStyle = fill;
  g.strokeStyle = stroke || "#000";
  g.lineWidth = 1.5 * k;
  g.beginPath();
  g.arc(p[0], p[1], r * k, 0, Math.PI * 2);
  g.fill();
  g.stroke();
  return p;
}

function hzDrawArrow(F, g, from, to, color) {
  const p1 = project(F, from);
  const p2 = project(F, to);
  if (!p1 || !p2) return;
  const k = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
  g.strokeStyle = color;
  g.beginPath();
  g.moveTo(p1[0], p1[1]);
  g.lineTo(p2[0], p2[1]);
  g.stroke();
  const dx = p2[0] - p1[0];
  const dy = p2[1] - p1[1];
  const len = Math.hypot(dx, dy);
  if (len < 6 * k) return;
  const ux = dx / len;
  const uy = dy / len;
  const hl = 8 * k;
  g.beginPath();
  g.moveTo(p2[0], p2[1]);
  g.lineTo(p2[0] - ux * hl - uy * hl * 0.5, p2[1] - uy * hl + ux * hl * 0.5);
  g.moveTo(p2[0], p2[1]);
  g.lineTo(p2[0] - ux * hl + uy * hl * 0.5, p2[1] - uy * hl - ux * hl * 0.5);
  g.stroke();
}

function hzDrawFireballLane(F, g, start, end, color, selected) {
  const info = hzSegmentInfo(start, end);
  const len = Math.max(info.length, 0.001);
  const nx = -info.dz / len * HZ_FIREBALL_LANE_RADIUS;
  const nz = info.dx / len * HZ_FIREBALL_LANE_RADIUS;
  const left = [[start[0] + nx, start[1], start[2] + nz], [end[0] + nx, end[1], end[2] + nz]];
  const right = [[start[0] - nx, start[1], start[2] - nz], [end[0] - nx, end[1], end[2] - nz]];
  const top = [[start[0], start[1] + HZ_FIREBALL_LANE_RADIUS, start[2]], [end[0], end[1] + HZ_FIREBALL_LANE_RADIUS, end[2]]];
  g.strokeStyle = color;
  hzDrawPolyline(F, g, left, false);
  hzDrawPolyline(F, g, right, false);
  hzDrawPolyline(F, g, top, false);
  hzDrawCircle(F, g, start, HZ_FIREBALL_LANE_RADIUS, 16);
  hzDrawCircle(F, g, end, HZ_FIREBALL_LANE_RADIUS, 16);
  hzDrawArrow(F, g, start, end, color);
  hzDrawDot(F, g, start, selected ? 7 : 5, color, "#fff");
  hzDrawDot(F, g, end, selected ? 6.5 : 4.5, "#fff", color);
}

function hzDrawOne(F, g, rec, selected) {
  const pos = hzPrimaryPos(rec);
  if (typeof inCut === "function" && !inCut(pos[1])) return;
  const k = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
  const color = HZ_COLORS[rec.kind] || "#ff9f1a";
  g.save();
  g.lineWidth = (selected ? 2.6 : 1.7) * k;
  if (!rec.can_be_used && typeof g.setLineDash === "function") g.setLineDash([6 * k, 4 * k]);
  g.strokeStyle = color;

  if (rec.kind === "giant_fireball" && rec.start && rec.end) {
    hzDrawFireballLane(F, g, rec.start, rec.end, color, selected);
  } else if (rec.kind === "sliding_spike" && rec.start && rec.end) {
    hzDrawArrow(F, g, rec.start, rec.end, color);
    hzDrawDot(F, g, rec.start, selected ? 7 : 5, color, "#fff");
    hzDrawDot(F, g, rec.end, selected ? 6.5 : 4.5, "#fff", color);
  } else if (rec.kind === "orbit_spike" && rec.center) {
    const pts = hzOrbitPoints(rec.center, rec.radius_x || 3.5, rec.radius_z || 3.5, rec.yaw || 0, 24);
    hzDrawPolyline(F, g, pts, true);
    hzDrawDot(F, g, rec.center, selected ? 7 : 5, color, "#fff");
    if (selected) {
      const hx = hzOrbitHandlePos(rec.center, rec.radius_x || 3.5, rec.yaw || 0, "x");
      const hz = hzOrbitHandlePos(rec.center, rec.radius_z || 3.5, rec.yaw || 0, "z");
      hzDrawPolyline(F, g, [rec.center, hx], false);
      hzDrawPolyline(F, g, [rec.center, hz], false);
      hzDrawDot(F, g, hx, 5.5, "#ff8080", "#000");
      hzDrawDot(F, g, hz, 5.5, "#80b8ff", "#000");
    }
  } else if (rec.kind === "flame_wall" && rec.pos) {
    const rings = hzFlameWallRings(rec.pos);
    const geom = hzFlameWallGeom(rec.pos, rec.yaw || 0);
    const isFake = !!rec.fake;
    const wallColor = isFake ? "#fbbf24" : color;
    if (!isFake) {
      g.strokeStyle = color;
      hzDrawCircle(F, g, rings.center, rings.burnRadius, 24);
    }
    if (typeof g.setLineDash === "function") g.setLineDash([5 * k, 4 * k]);
    g.strokeStyle = "#ffd166";
    hzDrawCircle(F, g, rings.center, rings.signRadius, 28);
    if (typeof g.setLineDash === "function") g.setLineDash(isFake ? [5 * k, 4 * k] : (rec.can_be_used ? [] : [6 * k, 4 * k]));
    g.strokeStyle = wallColor;
    hzDrawPolyline(F, g, geom.bot, true);
    hzDrawPolyline(F, g, geom.top, true);
    for (let i = 0; i < 4; i++) hzDrawPolyline(F, g, [geom.bot[i], geom.top[i]], false);
    hzDrawPolyline(F, g, [geom.p0, geom.p1], false);
    hzDrawDot(F, g, rec.pos, selected ? 7 : 5, wallColor, "#fff");
    if (selected) {
      hzDrawPolyline(F, g, [rec.pos, geom.handle], false);
      hzDrawDot(F, g, geom.handle, 5.5, "#fff", wallColor);
    }
  } else if (rec.kind === "floor_spikes" && rec.pos) {
    const geom = hzFloorSpikesGeom(rec.pos, rec.yaw || 0, rec.scale || 1.0);
    g.strokeStyle = color;
    hzDrawPolyline(F, g, geom.bot, true);
    hzDrawPolyline(F, g, geom.top, true);
    for (let i = 0; i < 4; i++) hzDrawPolyline(F, g, [geom.bot[i], geom.top[i]], false);
    hzDrawPolyline(F, g, [geom.bot[0], geom.bot[2]], false);
    hzDrawPolyline(F, g, [geom.bot[1], geom.bot[3]], false);
    hzDrawDot(F, g, rec.pos, selected ? 7 : 5, color, "#fff");
    if (selected) {
      hzDrawPolyline(F, g, [rec.pos, geom.handle], false);
      hzDrawDot(F, g, geom.handle, 5.5, "#fff", color);
    }
  } else if (rec.kind === "spinning_blade" && rec.pos) {
    hzDrawCircle(F, g, rec.pos, HZ_BLADE_SWEEP_RADIUS, 24);
    hzDrawPolyline(F, g, [
      [rec.pos[0] - HZ_BLADE_SWEEP_RADIUS, rec.pos[1], rec.pos[2]],
      [rec.pos[0] + HZ_BLADE_SWEEP_RADIUS, rec.pos[1], rec.pos[2]],
    ], false);
    hzDrawPolyline(F, g, [
      [rec.pos[0], rec.pos[1], rec.pos[2] - HZ_BLADE_SWEEP_RADIUS],
      [rec.pos[0], rec.pos[1], rec.pos[2] + HZ_BLADE_SWEEP_RADIUS],
    ], false);
    hzDrawDot(F, g, rec.pos, selected ? 7 : 5, color, "#fff");
  } else if (rec.kind === "fireball_storm" && rec.area) {
    const a = rec.area;
    const r = hzStormRadius(rec);
    hzDrawCircle(F, g, a, r, 28);
    hzDrawDot(F, g, a, selected ? 7 : 5, color, "#fff");
    if (selected) {
      const hr = [a[0] + r, a[1], a[2]];
      hzDrawPolyline(F, g, [a, hr], false);
      hzDrawDot(F, g, hr, 5.5, "#ff8080", "#000");
    }
    if (!rec.radius) {
      for (const anc of rec.anchors || []) {
        hzDrawDot(F, g, anc, selected ? 5.5 : 4, "#ffd166", "#000");
      }
    }
    if (Array.isArray(rec.volcano) && rec.volcano.length >= 2) {
      const vl = Math.hypot(rec.volcano[0], rec.volcano[1]) || 1;
      const tip = [a[0] + (rec.volcano[0] / vl) * 6, a[1], a[2] + (rec.volcano[1] / vl) * 6];
      hzDrawArrow(F, g, a, tip, "#ffd166");
    }
  } else if (rec.kind === "roaming_volvagia" && rec.center) {
    const scale = Number(rec.scale) || 1.0;
    const holes = hzVolvagiaHoles(rec.center, scale);
    hzDrawPolyline(F, g, holes, true);
    for (const h of holes) hzDrawDot(F, g, h, selected ? 4.5 : 3.5, "#ffd166", color);
    hzDrawDot(F, g, rec.center, selected ? 7.5 : 5.5, color, "#fff");
  }

  const lbl = project(F, pos);
  if (lbl) {
    g.font = `${(selected ? 12 : 10.5) * k}px system-ui, sans-serif`;
    const tag = rec.id + (rec.kind === "flame_wall" && rec.fake ? " [fake]" : "") + (rec.can_be_used ? "" : " [draft]");
    g.fillStyle = selected ? "#000d" : "#0009";
    const w = typeof g.measureText === "function" ? g.measureText(tag).width : tag.length * 6 * k;
    g.fillRect(lbl[0] + 8 * k, lbl[1] - 11 * k, w + 6 * k, 15 * k);
    g.fillStyle = selected ? "#fff" : color;
    g.fillText(tag, lbl[0] + 11 * k, lbl[1]);
  }
  g.restore();
}

function hzDrawPlaytest(F, g, rec) {
  const pt = hzPlaytestOf(rec);
  if (!pt || !Array.isArray(pt.pos)) return;
  const k = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
  const p = project(F, pt.pos);
  const top = project(F, [pt.pos[0], pt.pos[1] + 2.0, pt.pos[2]]);
  const yaw = (Number(pt.yaw) || 0) * Math.PI / 180;
  const tip = project(F, [pt.pos[0] + Math.sin(yaw) * 2.2, pt.pos[1] + 0.3, pt.pos[2] + Math.cos(yaw) * 2.2]);
  const sel = HZ.ptSel === rec.id;
  const dr = HZ.drag;
  const hv = !dr && HZ.hover && HZ.hover.id === rec.id ? HZ.hover : null;
  const hot = !!(hv && hv.playtest);
  const col = sel ? "#ffe066" : hot ? "#86efac" : "#22c55e";
  const isCustom = !!(rec.playtest && Array.isArray(rec.playtest.pos));
  const label = isCustom ? "Playtest" : "Playtest (auto)";
  g.save();
  if (p && top) {
    g.strokeStyle = col;
    g.lineWidth = 2.5 * k;
    if (typeof g.setLineDash === "function") g.setLineDash([]);
    g.beginPath();
    g.moveTo(p[0], p[1]);
    g.lineTo(top[0], top[1]);
    g.stroke();
    hzDrawDot(F, g, [pt.pos[0], pt.pos[1] + 2.0, pt.pos[2]], sel ? 6.5 : 5.5, col, "#000");
    if (typeof gedPillText === "function") {
      gedPillText(g, top[0], top[1] - 13 * k, label);
    } else {
      g.font = `${11 * k}px system-ui, sans-serif`;
      const w = typeof g.measureText === "function" ? g.measureText(label).width : label.length * 6 * k;
      g.fillStyle = "#000c";
      g.fillRect(top[0] - w * 0.5 - 4 * k, top[1] - 24 * k, w + 8 * k, 15 * k);
      g.fillStyle = "#fff";
      g.fillText(label, top[0] - w * 0.5, top[1] - 13 * k);
    }
  }
  if (p && tip) {
    g.strokeStyle = col;
    g.lineWidth = 2 * k;
    if (typeof g.setLineDash === "function") g.setLineDash([]);
    g.beginPath();
    g.moveTo(p[0], p[1]);
    g.lineTo(tip[0], tip[1]);
    g.stroke();
    hzDrawDot(F, g, [pt.pos[0] + Math.sin(yaw) * 2.2, pt.pos[1] + 0.3, pt.pos[2] + Math.cos(yaw) * 2.2], 3.5, col, "#000");
  }
  if (p) hzDrawDot(F, g, pt.pos, sel ? 5.5 : 4.5, col, "#fff");
  if (sel && typeof gizmoDraw === "function") {
    gizmoDraw(F, g, pt.pos, {
      rot: true,
      yaw,
      active: dr && dr.playtest ? (dr.mode === "turn" ? "yaw" : dr.mode === "xz" ? "xz" : dr.mode === "axis" ? dr.part : "") : "",
      hover: hv && hv.playtest ? (hv.mode === "turn" ? "yaw" : hv.mode === "xz" ? "xz" : hv.mode === "ground" ? "ground" : hv.mode === "axis" ? hv.part : "") : "",
    });
  }
  g.restore();
}

function drawHazards(F, g) {
  if (!HZ.open || !S.map || S.map.name !== HZ.map) return;
  for (const r of HZ.rows) {
    hzDrawOne(F, g, r, r.id === HZ.sel);
  }
  const sel = hzSelected();
  if (sel) {
    hzDrawPlaytest(F, g, sel);
    const spec = hzGizmoSpec(sel);
    if (spec && HZ.ptSel !== sel.id && typeof gizmoDraw === "function") {
      const dr = HZ.drag;
      const hv = !dr && HZ.hover && HZ.hover.id === sel.id && HZ.hover.gizmo ? HZ.hover : null;
      gizmoDraw(F, g, spec.origin, {
        rot: spec.rot,
        yaw: spec.yaw,
        active: dr && dr.gizmo ? (dr.mode === "turn" ? "yaw" : dr.mode === "xz" ? "xz" : dr.mode === "axis" ? dr.part : "") : "",
        hover: hv ? (hv.mode === "turn" ? "yaw" : hv.mode === "xz" ? "xz" : hv.mode === "ground" ? "ground" : hv.mode === "axis" ? hv.part : "") : "",
      });
    }
  }
  if (HZ.placing && HZ.placing.start && HZ.mouse) {
    const end = hzGround(HZ.mouse[0], HZ.mouse[1], HZ.placing.start[1]);
    if (end) {
      const color = HZ_COLORS[HZ.placing.kind] || "#ff9f1a";
      g.save();
      if (HZ.placing.kind === "giant_fireball") hzDrawFireballLane(F, g, HZ.placing.start, end, color, true);
      else hzDrawArrow(F, g, HZ.placing.start, end, color);
      g.restore();
    }
  }
}

function hzGizmoSpec(rec) {
  if (!rec || typeof rec !== "object") return null;
  const origin = hzVec3(hzPrimaryPos(rec));
  if (rec.kind === "giant_fireball" || rec.kind === "sliding_spike") {
    const yaw = (rec.start && rec.end) ? hzSegmentInfo(rec.start, rec.end).yaw : 0;
    return { origin, rot: true, yaw };
  }
  if (rec.kind === "orbit_spike" || rec.kind === "flame_wall" || rec.kind === "floor_spikes") {
    return { origin, rot: true, yaw: Number(rec.yaw) || 0 };
  }
  return { origin, rot: false, yaw: 0 };
}

function hzTranslateRec(rec, from, dx, dy, dz) {
  const shift = p => [hzRound(p[0] + dx), hzRound(p[1] + dy), hzRound(p[2] + dz)];
  if (rec.kind === "giant_fireball" || rec.kind === "sliding_spike") {
    if (Array.isArray(from.start)) rec.start = shift(from.start);
    if (Array.isArray(from.end)) rec.end = shift(from.end);
  } else if (rec.kind === "orbit_spike" || rec.kind === "roaming_volvagia") {
    if (Array.isArray(from.center)) rec.center = shift(from.center);
  } else if (rec.kind === "fireball_storm") {
    if (Array.isArray(from.area)) rec.area = shift(from.area);
    if (Array.isArray(from.manager)) rec.manager = shift(from.manager);
  } else if (Array.isArray(from.pos)) {
    rec.pos = shift(from.pos);
  }
}

function hzRotateRec(rec, from, deltaYaw, shiftKey) {
  if (rec.kind === "giant_fireball" || rec.kind === "sliding_spike") {
    if (!Array.isArray(from.start) || !Array.isArray(from.end)) return;
    const base = hzSegmentInfo(from.start, from.end);
    let targetYaw = base.yaw + deltaYaw;
    if (shiftKey) targetYaw = Math.round(targetYaw / (Math.PI / 12)) * (Math.PI / 12);
    const step = targetYaw - base.yaw;
    const c = Math.cos(step);
    const s = Math.sin(step);
    const dx = from.end[0] - from.start[0];
    const dz = from.end[2] - from.start[2];
    rec.end = [
      hzRound(from.start[0] + dx * c + dz * s),
      from.end[1],
      hzRound(from.start[2] - dx * s + dz * c),
    ];
  } else if (rec.kind === "orbit_spike" || rec.kind === "flame_wall" || rec.kind === "floor_spikes") {
    let yaw = (Number(from.yaw) || 0) + deltaYaw;
    if (shiftKey) yaw = Math.round(yaw / (Math.PI / 12)) * (Math.PI / 12);
    rec.yaw = hzRound(yaw, 1000);
  }
}

function hzApplyGizmoDrag(dr, m, shiftKey) {
  if (!dr || !dr.gizmo || !m) return;
  const rec = HZ.rows.find(r => r.id === dr.id);
  if (!rec || !dr.from) return;
  const orig = dr.origin || hzPrimaryPos(dr.from);
  if (dr.mode === "axis" && typeof gizmoAxisT === "function") {
    const t = gizmoAxisT(frame(), orig, dr.axis, m[0], m[1]);
    if (t === null || dr.t0 === null) return;
    let delta = t - dr.t0;
    if (shiftKey) delta = Math.round(delta * 2) / 2;
    hzTranslateRec(rec, dr.from, dr.axis[0] * delta, dr.axis[1] * delta, dr.axis[2] * delta);
  } else if (dr.mode === "xz") {
    const g = typeof gedPlaneSafe === "function" ? gedPlaneSafe(m[0], m[1], orig[1], orig, 150) : hzPlane(m[0], m[1], orig[1]);
    if (!g) return;
    let dx = g[0] - dr.start[0];
    let dz = g[2] - dr.start[2];
    if (Math.hypot(dx, dz) > 150) return;
    if (shiftKey) { dx = Math.round(dx * 2) / 2; dz = Math.round(dz * 2) / 2; }
    hzTranslateRec(rec, dr.from, dx, 0, dz);
  } else if (dr.mode === "turn" && typeof gizmoRingAngle === "function") {
    const ang = gizmoRingAngle(frame(), orig, m[0], m[1]);
    if (ang === null || typeof dr.a0 !== "number") return;
    hzRotateRec(rec, dr.from, ang - dr.a0, shiftKey);
  } else {
    return;
  }
  dr.moved = true;
}

async function hzSnapHazardToGround(idOrDrag) {
  const id = typeof idOrDrag === "string" ? idOrDrag : (idOrDrag && idOrDrag.id);
  const rec = HZ.rows.find(r => r.id === id);
  if (!rec) return null;
  const from = (idOrDrag && idOrDrag.from) ? hzCopy(idOrDrag.from) : hzCopy(rec);
  const orig = hzPrimaryPos(from);
  const hit = typeof gedSnapGround === "function" ? gedSnapGround(orig[0], orig[2], orig[1], true) : null;
  if (!hit) {
    hzSay("No ground found beneath hazard.", true);
    return null;
  }
  hzTranslateRec(rec, from, hit[0] - orig[0], hit[1] - orig[1], hit[2] - orig[2]);
  const patch = {};
  for (const k of ["start", "end", "center", "pos", "area", "manager"]) {
    if (k in rec) patch[k] = rec[k];
  }
  const room = await hzLookupRoom(HZ.map, hzPrimaryPos(rec));
  if (typeof room === "number" && Number.isFinite(room)) patch.room = room;
  return hzUpdate(rec.id, patch, [], `snapped ${rec.id} to ground`, from);
}

function hzHandlesOf(rec) {
  const out = [];
  if (!rec) return out;
  if (rec.kind === "giant_fireball" || rec.kind === "sliding_spike") {
    if (rec.start) out.push({ mode: "start", pt: rec.start });
    if (rec.end) out.push({ mode: "end", pt: rec.end });
  } else if (rec.kind === "orbit_spike") {
    if (rec.center) {
      out.push({ mode: "center", pt: rec.center });
      out.push({ mode: "rx", pt: hzOrbitHandlePos(rec.center, rec.radius_x || 3.5, rec.yaw || 0, "x") });
      out.push({ mode: "rz", pt: hzOrbitHandlePos(rec.center, rec.radius_z || 3.5, rec.yaw || 0, "z") });
    }
  } else if (rec.kind === "flame_wall") {
    if (rec.pos) {
      const geom = hzFlameWallGeom(rec.pos, rec.yaw || 0);
      out.push({ mode: "pos", pt: rec.pos });
      out.push({ mode: "yaw", pt: geom.handle });
    }
  } else if (rec.kind === "floor_spikes") {
    if (rec.pos) {
      const geom = hzFloorSpikesGeom(rec.pos, rec.yaw || 0, rec.scale || 1.0);
      out.push({ mode: "pos", pt: rec.pos });
      out.push({ mode: "yaw", pt: geom.handle });
    }
  } else if (rec.kind === "spinning_blade") {
    if (rec.pos) out.push({ mode: "pos", pt: rec.pos });
  } else if (rec.kind === "fireball_storm") {
    if (rec.area) {
      out.push({ mode: "area", pt: rec.area });
      const r = hzStormRadius(rec);
      out.push({ mode: "storm_radius", pt: [rec.area[0] + r, rec.area[1], rec.area[2]] });
    }
    if (!rec.radius) {
      (rec.anchors || []).forEach((anc, idx) => out.push({ mode: "anchor", idx, pt: anc }));
    }
  } else if (rec.kind === "roaming_volvagia") {
    if (rec.center) {
      out.push({ mode: "center", pt: rec.center });
      const r = HZ_VOLVAGIA_BASE_RADIUS * (Number(rec.scale) || 1.0);
      out.push({ mode: "scale", pt: [rec.center[0] + r, rec.center[1], rec.center[2]] });
    }
  }
  return out;
}

function hzPickHandle(x, y) {
  const rec = hzSelected();
  if (!rec || typeof frame !== "function" || typeof project !== "function") return null;
  const F = frame();
  const k = typeof devicePixelRatio === "number" ? devicePixelRatio : 1;
  const pt = hzPlaytestOf(rec);
  const hadCustom = !!(rec.playtest && Array.isArray(rec.playtest.pos));
  if (pt && HZ.ptSel === rec.id && typeof gizmoHit === "function") {
    const gh = gizmoHit(F, pt.pos, x, y, { rot: true });
    if (gh) {
      const from = hzCopy(rec);
      const ptFrom = hzCopy(pt);
      if (gh.part === "ground") return { id: rec.id, playtest: true, hadCustom, mode: "ground", part: "ground", from, ptFrom, moved: false };
      if (gh.part === "xz") {
        const g0 = typeof gedPlaneSafe === "function" ? gedPlaneSafe(x, y, pt.pos[1], pt.pos, 60) : hzPlane(x, y, pt.pos[1]);
        return g0 ? { id: rec.id, playtest: true, hadCustom, mode: "xz", part: "xz", from, ptFrom, start: g0, moved: false } : null;
      }
      if (gh.part === "yaw" && typeof gizmoRingAngle === "function") {
        return { id: rec.id, playtest: true, hadCustom, mode: "turn", part: "yaw", from, ptFrom, a0: gizmoRingAngle(F, pt.pos, x, y), moved: false };
      }
      if (typeof gizmoAxisT === "function") {
        return { id: rec.id, playtest: true, hadCustom, mode: "axis", part: gh.part, axis: gh.vec, from, ptFrom, t0: gizmoAxisT(F, pt.pos, gh.vec, x, y), moved: false };
      }
    }
  }
  if (pt) {
    const pp = project(F, pt.pos);
    const ptop = project(F, [pt.pos[0], pt.pos[1] + 2.0, pt.pos[2]]);
    const d1 = pp ? Math.hypot(pp[0] - x, pp[1] - y) : 1e9;
    const d2 = ptop ? Math.hypot(ptop[0] - x, ptop[1] - y) : 1e9;
    if (Math.min(d1, d2) < 12 * k) {
      const from = hzCopy(rec);
      const ptFrom = hzCopy(pt);
      if (HZ.ptSel !== rec.id) {
        return { id: rec.id, playtest: true, hadCustom, mode: "select", part: "select", from, ptFrom, moved: false };
      }
      const g0 = typeof gedPlaneSafe === "function" ? gedPlaneSafe(x, y, pt.pos[1], pt.pos, 40) : hzPlane(x, y, pt.pos[1]);
      if (!g0) return { id: rec.id, playtest: true, hadCustom, mode: "select", part: "select", from, ptFrom, moved: false };
      return { id: rec.id, playtest: true, hadCustom, mode: "xz", part: "xz", from, ptFrom, start: g0, moved: false };
    }
  }
  const spec = hzGizmoSpec(rec);
  if (spec && HZ.ptSel !== rec.id && typeof gizmoHit === "function") {
    const gh = gizmoHit(F, spec.origin, x, y, { rot: spec.rot });
    if (gh) {
      const from = hzCopy(rec);
      if (gh.part === "ground") return { id: rec.id, gizmo: true, mode: "ground", part: "ground", origin: spec.origin, from, moved: false };
      if (gh.part === "xz") {
        const g0 = typeof gedPlaneSafe === "function" ? gedPlaneSafe(x, y, spec.origin[1], spec.origin, 60) : hzPlane(x, y, spec.origin[1]);
        return g0 ? { id: rec.id, gizmo: true, mode: "xz", part: "xz", origin: spec.origin, start: g0, from, moved: false } : null;
      }
      if (gh.part === "yaw" && typeof gizmoRingAngle === "function") {
        return { id: rec.id, gizmo: true, mode: "turn", part: "yaw", origin: spec.origin, a0: gizmoRingAngle(F, spec.origin, x, y), from, moved: false };
      }
      if (typeof gizmoAxisT === "function") {
        return { id: rec.id, gizmo: true, mode: "axis", part: gh.part, axis: gh.vec, origin: spec.origin, t0: gizmoAxisT(F, spec.origin, gh.vec, x, y), from, moved: false };
      }
    }
  }
  const lim = 11 * k;
  let best = null;
  let bd = lim;
  for (const h of hzHandlesOf(rec)) {
    const p = project(F, h.pt);
    if (!p) continue;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = { id: rec.id, ...h, from: hzCopy(rec), moved: false }; }
  }
  return best;
}

function hzApplyPlaytestDrag(dr, m, shiftKey) {
  if (!dr || !dr.playtest || dr.mode === "select" || !m) return;
  const rec = HZ.rows.find(r => r.id === dr.id);
  if (!rec) return;
  const pt = hzCopy(dr.ptFrom);
  if (dr.mode === "axis" && typeof gizmoAxisT === "function") {
    const t = gizmoAxisT(frame(), dr.ptFrom.pos, dr.axis, m[0], m[1]);
    if (t === null || dr.t0 === null) return;
    let delta = t - dr.t0;
    if (shiftKey) delta = Math.round(delta * 2) / 2;
    pt.pos = [
      hzRound(dr.ptFrom.pos[0] + dr.axis[0] * delta),
      hzRound(dr.ptFrom.pos[1] + dr.axis[1] * delta),
      hzRound(dr.ptFrom.pos[2] + dr.axis[2] * delta),
    ];
  } else if (dr.mode === "xz") {
    const g = typeof gedPlaneSafe === "function" ? gedPlaneSafe(m[0], m[1], dr.ptFrom.pos[1], dr.ptFrom.pos, 150) : hzPlane(m[0], m[1], dr.ptFrom.pos[1]);
    if (!g) return;
    let dx = g[0] - dr.start[0];
    let dz = g[2] - dr.start[2];
    if (Math.hypot(dx, dz) > 150) return;
    if (shiftKey) { dx = Math.round(dx * 2) / 2; dz = Math.round(dz * 2) / 2; }
    pt.pos = [hzRound(dr.ptFrom.pos[0] + dx), dr.ptFrom.pos[1], hzRound(dr.ptFrom.pos[2] + dz)];
  } else if (dr.mode === "turn" && typeof gizmoRingAngle === "function") {
    const ang = gizmoRingAngle(frame(), dr.ptFrom.pos, m[0], m[1]);
    if (ang === null || typeof dr.a0 !== "number") return;
    let yaw = (Number(dr.ptFrom.yaw) || 0) * Math.PI / 180 + (ang - dr.a0);
    if (shiftKey) yaw = Math.round(yaw / (Math.PI / 12)) * (Math.PI / 12);
    pt.yaw = hzRound(((yaw * 180 / Math.PI) % 360 + 360) % 360, 100);
  } else {
    return;
  }
  rec.playtest = pt;
  dr.moved = true;
}

function hzSnapPlaytestToGround(h) {
  const rec = HZ.rows.find(r => r.id === h.id);
  if (!rec) return null;
  const pt = hzCopy(h.ptFrom || hzPlaytestOf(rec));
  if (!pt) return null;
  const hit = typeof gedSnapGround === "function" ? gedSnapGround(pt.pos[0], pt.pos[2], pt.pos[1], true) : null;
  if (!hit) {
    hzSay("No ground found beneath playtest point.", true);
    return null;
  }
  pt.pos = [hzRound(hit[0]), hzRound(hit[1] + HZ_PREVIEW_LIFT), hzRound(hit[2])];
  rec.playtest = pt;
  return hzUpdate(rec.id, { playtest: pt }, [], `snapped playtest spawn of ${rec.id} to ground`, h.from);
}

function hzSetPlaytestAt(rec, hitPos) {
  if (!rec || !Array.isArray(hitPos) || hitPos.length < 3) return null;
  const pos = [hzRound(hitPos[0]), hzRound(hitPos[1] + HZ_PREVIEW_LIFT), hzRound(hitPos[2])];
  const yaw = hzYawToward(pos, hzTargetPos(rec));
  HZ.ptSel = rec.id;
  return hzUpdate(rec.id, { playtest: { pos, yaw } }, [], `set playtest spawn for ${rec.id}`);
}

function hzResetPlaytest(id) {
  return hzUpdate(id, { playtest: null }, [], `reset playtest spawn of ${id} to auto`);
}

function hzPickHazard(x, y) {
  if (typeof frame !== "function" || typeof project !== "function") return null;
  const F = frame();
  const lim = 14 * (typeof devicePixelRatio === "number" ? devicePixelRatio : 1);
  let best = null;
  let bd = lim;
  for (const r of HZ.rows) {
    const p = project(F, hzPrimaryPos(r));
    if (!p) continue;
    const d = Math.hypot(p[0] - x, p[1] - y);
    if (d < bd) { bd = d; best = r; }
  }
  return best;
}

function hzApplyDragToRec(dr, g) {
  const rec = HZ.rows.find(r => r.id === dr.id);
  if (!rec || !g) return;
  const pt = hzVec3(g);
  if (dr.mode === "start") {
    rec.start = pt;
  } else if (dr.mode === "end") {
    const dragged = hzDragEndpoint(dr.from.start, pt);
    rec.start = dragged.start;
    rec.end = dragged.end;
  } else if (dr.mode === "center") {
    rec.center = pt;
  } else if (dr.mode === "pos") {
    rec.pos = pt;
  } else if (dr.mode === "rx") {
    rec.radius_x = hzOrbitScaleFromPoint(dr.from.center, dr.from.yaw || 0, pt, "x");
  } else if (dr.mode === "rz") {
    rec.radius_z = hzOrbitScaleFromPoint(dr.from.center, dr.from.yaw || 0, pt, "z");
  } else if (dr.mode === "yaw") {
    const dx = pt[0] - dr.from.pos[0];
    const dz = pt[2] - dr.from.pos[2];
    if (Math.hypot(dx, dz) > 0.2) rec.yaw = hzRound(Math.atan2(-dz, dx), 1000);
  } else if (dr.mode === "area") {
    const dx = pt[0] - dr.from.area[0];
    const dy = pt[1] - dr.from.area[1];
    const dz = pt[2] - dr.from.area[2];
    rec.area = pt;
    if (Array.isArray(dr.from.manager)) {
      rec.manager = hzVec3([dr.from.manager[0] + dx, dr.from.manager[1] + dy, dr.from.manager[2] + dz]);
    }
  } else if (dr.mode === "storm_radius") {
    const r = hzRound(Math.max(1.0, Math.hypot(pt[0] - dr.from.area[0], pt[2] - dr.from.area[2])), 100);
    rec.radius = r;
    const h = (Array.isArray(dr.from.size) && Number(dr.from.size[1]) > 0) ? Number(dr.from.size[1]) : 20.0;
    rec.size = [hzRound(r * 2, 100), h, hzRound(r * 2, 100)];
  } else if (dr.mode === "anchor" && Array.isArray(rec.anchors)) {
    rec.anchors[dr.idx] = pt;
  } else if (dr.mode === "scale") {
    const d = Math.hypot(pt[0] - dr.from.center[0], pt[2] - dr.from.center[2]);
    rec.scale = hzRound(Math.max(0.25, d / HZ_VOLVAGIA_BASE_RADIUS), 100);
  }
  dr.moved = true;
}

async function hzLookupRoom(mapName, pt) {
  if (!hzIsDungeonMap(mapName)) return null;
  try {
    const rj = await post("/api/enemies/room", { map: mapName, points: [pt] });
    if (rj && Array.isArray(rj.rooms) && typeof rj.rooms[0] === "number" && Number.isFinite(rj.rooms[0])) return rj.rooms[0];
  } catch {}
  return null;
}

async function hzLoad(mapName) {
  const m = mapName || (typeof S !== "undefined" && S && S.map ? S.map.name : "");
  const seq = ++HZ.loadSeq;
  HZ.map = m;
  if (!m) {
    HZ.rows = [];
    HZ.rev = "";
    HZ.revs = {};
    HZ.sel = "";
    hzBadge();
    hzRenderPanel();
    return;
  }
  try {
    const j = await get("/api/hazards?map=" + encodeURIComponent(m));
    if (seq !== HZ.loadSeq) return;
    HZ.rev = j.rev || "";
    HZ.revs = j.revs || {};
    HZ.rows = Array.isArray(j.hazards) ? j.hazards : [];
    if (HZ.sel && !HZ.rows.some(r => r.id === HZ.sel)) HZ.sel = HZ.rows[0] ? HZ.rows[0].id : "";
    if (!HZ.sel && HZ.rows.length) HZ.sel = HZ.rows[0].id;
  } catch (e) {
    if (seq !== HZ.loadSeq) return;
    HZ.rows = [];
    HZ.msg = `Could not load hazards: ${e.message}`;
    HZ.msgBad = true;
  }
  hzBadge();
  hzRenderPanel();
  if (typeof touch === "function") touch();
}

function hzSyncUndo(r, j) {
  if (!r) return;
  if (j && j.rev) HZ.rev = j.rev;
  if (r.map !== HZ.map) return;
  if (r.before === null) {
    HZ.rows = HZ.rows.filter(x => x.id !== r.id);
    delete HZ.revs[r.id];
    if (HZ.sel === r.id) HZ.sel = HZ.rows[0] ? HZ.rows[0].id : "";
  } else if (j && j.record) {
    const idx = HZ.rows.findIndex(x => x.id === r.id);
    if (idx >= 0) HZ.rows[idx] = j.record;
    else HZ.rows.push(j.record);
    HZ.revs[r.id] = j.item_rev || "";
    HZ.sel = r.id;
  }
  hzBadge();
  hzRenderPanel();
  if (typeof touch === "function") touch();
}

async function hzCreate(record, label) {
  if (HZ.busy) return null;
  const norm = hzNormalizePatch(record);
  if (!norm.ok) { hzSay(norm.error, true); return null; }
  HZ.busy = true;
  try {
    if (!HZ.rev) {
      const cur = await get("/api/hazards?map=" + encodeURIComponent(HZ.map));
      HZ.rev = cur.rev || "";
    }
    const j = await post("/api/hazards/edit", { op: "create", rev: HZ.rev, record: norm.record });
    HZ.rev = j.rev;
    HZ.revs[j.id] = j.item_rev;
    HZ.rows.push(j.record);
    HZ.sel = j.id;
    if (typeof undoPush === "function") {
      undoPush(label || `created ${j.id}`, [{ kind: "hazard", map: HZ.map, id: j.id, before: null, after: j.record, rev: j.item_rev }]);
    }
    HZ.msg = `Saved: created ${j.id}.`;
    HZ.msgBad = false;
    hzBadge();
    hzRenderPanel();
    if (typeof touch === "function") touch();
    return j.record;
  } catch (e) {
    HZ.msg = `Not saved: ${e.message}`;
    HZ.msgBad = true;
    await hzLoad(HZ.map);
    return null;
  } finally {
    HZ.busy = false;
  }
}

async function hzUpdate(id, patch, unset, label, beforeOverride) {
  if (HZ.busy) return null;
  const cur = HZ.rows.find(r => r.id === id);
  if (!cur) return null;
  const norm = hzNormalizePatch(patch);
  if (!norm.ok) { hzSay(norm.error, true); return null; }
  const before = beforeOverride ? hzCopy(beforeOverride) : hzCopy(cur);
  HZ.busy = true;
  try {
    const body = { op: "update", id, rev: HZ.rev, record: norm.record };
    if (Array.isArray(unset) && unset.length) body.unset = unset;
    const j = await post("/api/hazards/edit", body);
    HZ.rev = j.rev;
    HZ.revs[id] = j.item_rev;
    const idx = HZ.rows.findIndex(r => r.id === id);
    if (idx >= 0) HZ.rows[idx] = j.record;
    if (j.changed && typeof undoPush === "function") {
      undoPush(label || `updated ${id}`, [{ kind: "hazard", map: HZ.map, id, before, after: j.record, rev: j.item_rev }]);
    }
    HZ.msg = `Saved: ${label || `updated ${id}`}.`;
    HZ.msgBad = false;
    hzBadge();
    hzRenderPanel();
    if (typeof touch === "function") touch();
    return j.record;
  } catch (e) {
    HZ.msg = `Not saved: ${e.message}`;
    HZ.msgBad = true;
    await hzLoad(HZ.map);
    return null;
  } finally {
    HZ.busy = false;
  }
}

async function hzDelete(id) {
  if (HZ.busy) return false;
  const cur = HZ.rows.find(r => r.id === id);
  if (!cur) return false;
  const before = hzCopy(cur);
  HZ.busy = true;
  try {
    const j = await post("/api/hazards/edit", { op: "delete", id, rev: HZ.rev });
    HZ.rev = j.rev;
    delete HZ.revs[id];
    HZ.rows = HZ.rows.filter(r => r.id !== id);
    if (HZ.sel === id) HZ.sel = HZ.rows[0] ? HZ.rows[0].id : "";
    if (typeof undoPush === "function") {
      undoPush(`deleted ${id}`, [{ kind: "hazard", map: HZ.map, id, before, after: null, rev: null }]);
    }
    HZ.msg = `Deleted ${id}. Ctrl+Z brings it back.`;
    HZ.msgBad = false;
    hzBadge();
    hzRenderPanel();
    if (typeof touch === "function") touch();
    return true;
  } catch (e) {
    HZ.msg = `Not deleted: ${e.message}`;
    HZ.msgBad = true;
    await hzLoad(HZ.map);
    return false;
  } finally {
    HZ.busy = false;
  }
}

function hzStopTryPoll() {
  if (HZ.tryPollTimer) {
    clearTimeout(HZ.tryPollTimer);
    HZ.tryPollTimer = 0;
  }
}

async function hzPollTryStatus() {
  hzStopTryPoll();
  try {
    const st = await get("/api/hazards/try");
    if (!st || typeof st !== "object") {
      HZ.trying = false;
      hzRenderPanel();
      return st;
    }
    if (st.state === "failed") {
      HZ.tryStatus = st.text || "Try in game failed.";
      HZ.tryBad = true;
      HZ.trying = false;
      hzRenderPanel();
      return st;
    }
    if (st.state === "ready") {
      HZ.tryStatus = st.text || HZ.tryStatus || "Longshot is ready.";
      HZ.tryBad = false;
      HZ.trying = false;
      hzRenderPanel();
      return st;
    }
    if (st.state === "starting") {
      if (st.text) HZ.tryStatus = st.text;
      HZ.tryBad = false;
      hzRenderPanel();
      if (HZ.open && HZ.trying) {
        HZ.tryPollTimer = setTimeout(() => { hzPollTryStatus(); }, 1500);
      }
      return st;
    }
    HZ.tryStatus = "";
    HZ.tryBad = false;
    HZ.trying = false;
    hzRenderPanel();
    return st;
  } catch (e) {
    HZ.tryStatus = `Try status check failed: ${e.message}`;
    HZ.tryBad = true;
    HZ.trying = false;
    hzRenderPanel();
    return null;
  }
}

async function hzTryInGame() {
  const rec = hzSelected();
  if (!rec || HZ.trying) return;
  hzStopTryPoll();
  HZ.trying = true;
  HZ.tryStatus = `Building preview mod for ${rec.id}...`;
  HZ.tryBad = false;
  hzRenderPanel();
  try {
    const body = {
      map: HZ.map,
      id: rec.id,
      hazard: rec,
      hazards: HZ.onlySelected ? [rec] : HZ.rows,
      only_selected: !!HZ.onlySelected,
    };
    const res = await post("/api/hazards/try", body);
    const count = Array.isArray(res.staged_ids) ? res.staged_ids.length : 1;
    HZ.tryStatus = res.message || `Ready (${count} hazard${count === 1 ? "" : "s"} staged).`;
    HZ.tryBad = !res.ok;
    if (res.ok && res.launched) {
      HZ.tryPollTimer = setTimeout(() => { hzPollTryStatus(); }, 1500);
    } else {
      HZ.trying = false;
    }
  } catch (e) {
    HZ.tryStatus = `Try in game failed: ${e.message}`;
    HZ.tryBad = true;
    HZ.trying = false;
  }
  hzRenderPanel();
}

function hzFocus(rec) {
  if (!rec || typeof S === "undefined" || !S) return;
  const p = hzPrimaryPos(rec);
  S.t = [p[0], p[1], p[2]];
  if (typeof changed === "function") changed();
  else if (typeof touch === "function") touch();
}

function hzClose() {
  if (!HZ.open) return;
  HZ.open = false;
  HZ.placing = null;
  HZ.drag = null;
  HZ.hover = null;
  HZ.ptSel = "";
  hzStopTryPoll();
  if (HZ.raf) { cancelAnimationFrame(HZ.raf); HZ.raf = 0; }
  hzRenderPanel();
  if (typeof touch === "function") touch();
}

function hzToggle() {
  if (!HZ.open) {
    if (typeof EM !== "undefined" && EM.open && typeof $ === "function" && $("em-btn")) $("em-btn").click();
    if (typeof gsClose === "function") gsClose();
    if (typeof svClose === "function") svClose();
    HZ.open = true;
    const cur = typeof S !== "undefined" && S && S.map ? S.map.name : "";
    hzLoad(cur);
  } else {
    hzClose();
  }
}

function hzOnMapChange(nextMap) {
  HZ.placing = null;
  HZ.drag = null;
  HZ.hover = null;
  HZ.ptSel = "";
  if (!nextMap) {
    HZ.map = "";
    HZ.rows = [];
    HZ.sel = "";
    hzBadge();
    if (HZ.open) hzRenderPanel();
    return;
  }
  if (HZ.open) hzLoad(nextMap);
  else HZ.map = nextMap;
}

function hzNumInput(val, step, onChange, title) {
  const inp = el("input", { type: "number", step: String(step || "0.1"), value: val === undefined || val === null ? "" : String(val), style: "width:72px", title: title || "" });
  if (onChange) inp.addEventListener("change", () => onChange(Number(inp.value)));
  return inp;
}

function hzVecRow(label, vec, onApply, title) {
  const v = hzVec3(vec);
  const tip = title || "";
  const ix = hzNumInput(v[0], "0.1", null, tip);
  const iy = hzNumInput(v[1], "0.1", null, tip);
  const iz = hzNumInput(v[2], "0.1", null, tip);
  const fire = () => onApply([hzRound(ix.value), hzRound(iy.value), hzRound(iz.value)]);
  ix.addEventListener("change", fire);
  iy.addEventListener("change", fire);
  iz.addEventListener("change", fire);
  return el("div", { className: "row hz-field", title: tip }, el("span", { className: "soft", style: "width:54px", textContent: label, title: tip }), ix, iy, iz);
}

function hzRenderInspector(rec) {
  if (!rec) return el("div", { className: "soft", style: "margin-top:8px", textContent: "Select a hazard above or place a new one on the map." });
  const box = el("div", { className: "hz-card", id: "hz-inspector" });
  const dungeon = hzIsDungeonMap(HZ.map || rec.map);

  const head = el("div", { className: "row", style: "justify-content:space-between;margin-top:0" },
    el("strong", { textContent: rec.id }),
    el("span", { className: "hz-pill", style: `border-color:${HZ_COLORS[rec.kind] || "#888"};color:${HZ_COLORS[rec.kind] || "#ccc"}`, textContent: HZ_LABELS[rec.kind] || rec.kind })
  );
  box.append(head);

  const mapText = hzRecordMaps(rec).join(", ");
  box.append(el("div", { className: "soft", style: "font-size:11.5px;margin-top:2px", textContent: `Map: ${mapText}` }));

  if (dungeon) {
    const roomTip = "Dungeon room index where this hazard spawns (auto-detected on placement)";
    const roomIn = hzNumInput(rec.room ?? 0, "1", v => {
      if (Number.isFinite(v)) hzUpdate(rec.id, { room: Math.trunc(v) }, [], `set room of ${rec.id}`);
    }, roomTip);
    box.append(el("div", { className: "row hz-field", title: roomTip },
      el("span", { className: "soft", style: "width:54px", textContent: "Room" }),
      roomIn,
      el("span", { className: "soft", style: "font-size:11px", textContent: "auto-filled on dungeons" })
    ));
  }

  const canCb = el("input", { type: "checkbox", id: "hz-can-be-used", checked: !!rec.can_be_used, title: "Include this hazard in the Extra Hazards randomizer pool" });
  const reasonIn = el("input", { type: "text", id: "hz-reason", value: rec.cannot_be_used_reason || "", placeholder: "Required when not usable", style: "flex:1;min-width:120px", title: "Reason this hazard is held out of the randomizer pool" });
  const readyBtn = el("button", { id: "hz-ready-save", textContent: "Apply" });
  const applyReadiness = () => {
    const patch = canCb.checked
      ? { can_be_used: true, cannot_be_used_reason: null }
      : { can_be_used: false, cannot_be_used_reason: reasonIn.value };
    hzUpdate(rec.id, patch, [], `updated readiness of ${rec.id}`);
  };
  canCb.addEventListener("change", () => {
    if (canCb.checked) {
      reasonIn.value = "";
      applyReadiness();
    } else if (reasonIn.value.trim()) {
      applyReadiness();
    } else {
      hzSay("Enter a cannot_be_used_reason before marking unusable.", true);
    }
  });
  readyBtn.addEventListener("click", applyReadiness);
  box.append(
    el("div", { className: "row hz-field" },
      el("label", { title: "Include this hazard in the Extra Hazards randomizer pool" }, canCb, "can_be_used"),
      reasonIn,
      readyBtn
    )
  );

  if (rec.kind === "giant_fireball" || rec.kind === "sliding_spike") {
    const seg = hzSegmentInfo(rec.start, rec.end);
    box.append(
      hzVecRow("Start", rec.start, v => hzUpdate(rec.id, { start: v }, [], `moved start of ${rec.id}`), "Starting position [X, Y, Z]"),
      hzVecRow("End", rec.end, v => hzUpdate(rec.id, { end: v }, [], `moved end of ${rec.id}`), "Target / end position [X, Y, Z]"),
      el("div", { className: "soft", style: "font-size:11.5px;margin-top:3px", textContent: `Length: ${seg.length.toFixed(2)} m · Yaw: ${(seg.yaw * 180 / Math.PI).toFixed(1)} deg` })
    );
    const speedTip = "Travel speed in meters per second";
    const spIn = hzNumInput(rec.speed ?? (rec.kind === "giant_fireball" ? 7.0 : 6.0), "0.5", v => {
      if (v > 0) hzUpdate(rec.id, { speed: hzRound(v, 100) }, [], `set speed of ${rec.id}`);
    }, speedTip);
    const row = el("div", { className: "row hz-field" }, el("span", { className: "soft", textContent: "Speed", title: speedTip }), spIn);
    if (rec.kind === "giant_fireball") {
      const cdTip = "Frames between fireballs at 30 fps (90 = 3.0 s)";
      const cdIn = hzNumInput(rec.cooldown ?? 90.0, "5", v => {
        if (v > 0) hzUpdate(rec.id, { cooldown: hzRound(v, 100) }, [], `set cooldown of ${rec.id}`);
      }, cdTip);
      row.append(el("span", { className: "soft", textContent: "Cooldown", title: cdTip }), cdIn);
    }
    box.append(row);
  } else if (rec.kind === "orbit_spike") {
    const shape = hzOrbitShape(rec.radius_x, rec.radius_z);
    const rxTip = "Orbit radius along local X axis in meters";
    const rzTip = "Orbit radius along local Z axis in meters";
    const yawTip = "Horizontal rotation in radians around the Y axis";
    const speedTip = "Travel speed along the orbit path in m/s";
    const revTip = "Orbit counter-clockwise when checked";
    box.append(
      hzVecRow("Center", rec.center, v => hzUpdate(rec.id, { center: v }, [], `moved center of ${rec.id}`), "Center position [X, Y, Z] of the spike orbit"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Rx", title: rxTip }),
        hzNumInput(rec.radius_x ?? 3.5, "0.25", v => { if (v > 0) hzUpdate(rec.id, { radius_x: hzRound(v, 100) }, [], `set radius_x of ${rec.id}`); }, rxTip),
        el("span", { className: "soft", textContent: "Rz", title: rzTip }),
        hzNumInput(rec.radius_z ?? 3.5, "0.25", v => { if (v > 0) hzUpdate(rec.id, { radius_z: hzRound(v, 100) }, [], `set radius_z of ${rec.id}`); }, rzTip),
        el("span", { className: "hz-pill", textContent: shape.shape })
      ),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Yaw", title: yawTip }),
        hzNumInput(rec.yaw ?? 0, "0.1", v => hzUpdate(rec.id, { yaw: hzRound(v, 1000) }, [], `set yaw of ${rec.id}`), yawTip),
        el("span", { className: "soft", textContent: "Speed", title: speedTip }),
        hzNumInput(rec.speed ?? 6.0, "0.5", v => { if (v > 0) hzUpdate(rec.id, { speed: hzRound(v, 100) }, [], `set speed of ${rec.id}`); }, speedTip),
        (() => {
          const cb = el("input", { type: "checkbox", checked: rec.reverse !== undefined ? !!rec.reverse : true, title: revTip });
          cb.addEventListener("change", () => hzUpdate(rec.id, { reverse: cb.checked }, [], `set reverse of ${rec.id}`));
          return el("label", { title: revTip }, cb, "Reverse");
        })()
      )
    );
  } else if (rec.kind === "flame_wall") {
    const yawTip = "Horizontal rotation in radians around the Y axis";
    const fakeTip = "Shows the 7 m proximity omen without flaring or blocking Link";
    const fakeCb = el("input", { type: "checkbox", id: "hz-fake", checked: !!rec.fake, title: fakeTip });
    fakeCb.addEventListener("change", () => hzUpdate(rec.id, { fake: fakeCb.checked }, [], `set fake=${fakeCb.checked} on ${rec.id}`));
    box.append(
      hzVecRow("Pos", rec.pos, v => hzUpdate(rec.id, { pos: v }, [], `moved ${rec.id}`), "Center position [X, Y, Z] of the flame wall"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", style: "width:54px", textContent: "Yaw", title: yawTip }),
        hzNumInput(rec.yaw ?? 0, "0.1", v => hzUpdate(rec.id, { yaw: hzRound(v, 1000) }, [], `rotated ${rec.id}`), yawTip),
        el("label", { title: fakeTip }, fakeCb, "Fake (dud)"),
        el("span", { className: "soft", style: "font-size:11px", textContent: rec.fake ? "Omen 7m (no flare)" : "Burn 3m · Sign 7m" })
      )
    );
  } else if (rec.kind === "floor_spikes") {
    const scale = Number(rec.scale) || 1.0;
    const yawTip = "Horizontal rotation in radians around the Y axis";
    const scaleTip = "Uniform size multiplier (1.0 = 4 m × 4 m spike bed)";
    box.append(
      hzVecRow("Pos", rec.pos, v => hzUpdate(rec.id, { pos: v }, [], `moved ${rec.id}`), "Center position [X, Y, Z] of the spike bed"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Yaw", title: yawTip }),
        hzNumInput(rec.yaw ?? 0, "0.1", v => hzUpdate(rec.id, { yaw: hzRound(v, 1000) }, [], `rotated ${rec.id}`), yawTip),
        el("span", { className: "soft", textContent: "Scale", title: scaleTip }),
        hzNumInput(scale, "0.1", v => { if (v > 0) hzUpdate(rec.id, { scale: hzRound(v, 100) }, [], `set scale of ${rec.id}`); }, scaleTip)
      )
    );
  } else if (rec.kind === "spinning_blade") {
    const speedTip = "Spin speed in degrees per second";
    box.append(
      hzVecRow("Pos", rec.pos, v => hzUpdate(rec.id, { pos: v }, [], `moved ${rec.id}`), "Center hub position [X, Y, Z] (10 m sweep radius)"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", style: "width:54px", textContent: "Speed", title: speedTip }),
        hzNumInput(rec.speed ?? 55.0, "5", v => { if (v > 0) hzUpdate(rec.id, { speed: hzRound(v, 100) }, [], `set speed of ${rec.id}`); }, speedTip)
      )
    );
  } else if (rec.kind === "fireball_storm") {
    const r = hzStormRadius(rec);
    const intervalSec = hzRound((Number(rec.interval) || 300.0) / 30.0, 100);
    const jitterSec = hzRound(rec.interval_jitter !== undefined && rec.interval_jitter !== null ? Number(rec.interval_jitter) : 5.0, 100);
    const poolSize = Math.max(1, Math.min(25, Math.round(Number(rec.pool_size) || 10)));
    const poolJitter = Math.max(0, Math.min(25, Math.round(rec.pool_jitter !== undefined && rec.pool_jitter !== null ? Number(rec.pool_jitter) : 5)));
    const radTip = "Radius in meters where fireballs land at random each volley (also sets trigger area)";
    const intTip = "Average seconds between volleys (stored as 30 fps frames)";
    const jitTip = "Random variation (± seconds) applied to Interval each volley";
    const fallTip = "Seconds a fireball takes to fall from the sky to impact (warning shadow time)";
    const poolTip = "Average fireballs launched per volley (1–25)";
    const poolJitTip = "Random variation (± fireballs) applied to volley count each volley";
    box.append(
      hzVecRow("Center", rec.area, v => hzUpdate(rec.id, { area: v }, [], `moved center of ${rec.id}`), "Center [X, Y, Z] of the fireball storm"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Radius (m)", title: radTip }),
        hzNumInput(r, "0.5", v => {
          if (v > 0) {
            const nr = hzRound(v, 100);
            const h = (Array.isArray(rec.size) && Number(rec.size[1]) > 0) ? Number(rec.size[1]) : 20.0;
            const unset = Array.isArray(rec.anchors) ? ["anchors"] : [];
            hzUpdate(rec.id, { radius: nr, size: [hzRound(nr * 2, 100), h, hzRound(nr * 2, 100)] }, unset, `set radius of ${rec.id}`);
          }
        }, radTip),
        el("span", { className: "soft", textContent: "Fall (s)", title: fallTip }),
        hzNumInput(rec.fall ?? 3.5, "0.5", v => { if (v > 0) hzUpdate(rec.id, { fall: hzRound(v, 100) }, [], `set fall of ${rec.id}`); }, fallTip)
      ),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Interval (s)", title: intTip }),
        hzNumInput(intervalSec, "0.1", v => { if (v > 0) hzUpdate(rec.id, { interval: hzRound(v * 30.0, 100) }, [], `set interval of ${rec.id}`); }, intTip),
        el("span", { className: "soft", textContent: "± (s)", title: jitTip }),
        hzNumInput(jitterSec, "0.1", v => { if (v >= 0) hzUpdate(rec.id, { interval_jitter: hzRound(v, 100) }, [], `set jitter of ${rec.id}`); }, jitTip)
      ),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Pool", title: poolTip }),
        hzNumInput(poolSize, "1", v => {
          const n = Math.max(1, Math.min(25, Math.round(v)));
          if (Number.isFinite(n)) hzUpdate(rec.id, { pool_size: n }, [], `set pool_size of ${rec.id}`);
        }, poolTip),
        el("span", { className: "soft", textContent: "±", title: poolJitTip }),
        hzNumInput(poolJitter, "1", v => {
          const n = Math.max(0, Math.min(25, Math.round(v)));
          if (Number.isFinite(n)) hzUpdate(rec.id, { pool_jitter: n }, [], `set pool_jitter of ${rec.id}`);
        }, poolJitTip)
      )
    );
  } else if (rec.kind === "roaming_volvagia") {
    const scale = Number(rec.scale) || 1.0;
    const scaleTip = "Multiplier on the 12 m hole ring radius";
    const liftTip = "Vertical offset above center in meters";
    box.append(
      hzVecRow("Center", rec.center, v => hzUpdate(rec.id, { center: v }, [], `moved ${rec.id}`), "Center [X, Y, Z] of Volvagia's 8-hole ring"),
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", textContent: "Scale", title: scaleTip }),
        hzNumInput(scale, "0.1", v => { if (v > 0) hzUpdate(rec.id, { scale: hzRound(v, 100) }, [], `set scale of ${rec.id}`); }, scaleTip),
        el("span", { className: "soft", textContent: "Lift", title: liftTip }),
        hzNumInput(rec.lift ?? 0, "0.5", v => hzUpdate(rec.id, { lift: hzRound(v, 100) }, [], `set lift of ${rec.id}`), liftTip),
        el("span", { className: "soft", style: "font-size:11px", textContent: `Ring r=${(HZ_VOLVAGIA_BASE_RADIUS * scale).toFixed(1)}m` })
      )
    );
  }

  const noteIn = el("input", { type: "text", id: "hz-note", value: rec.note || "", placeholder: "Optional note...", style: "flex:1" });
  const noteBtn = el("button", { textContent: "Save note" });
  noteBtn.addEventListener("click", () => {
    const val = noteIn.value.trim();
    if (val) hzUpdate(rec.id, { note: val }, [], `updated note of ${rec.id}`);
    else hzUpdate(rec.id, {}, ["note"], `cleared note of ${rec.id}`);
  });
  box.append(el("div", { className: "row hz-field" }, el("span", { className: "soft", style: "width:42px", textContent: "Note" }), noteIn, noteBtn));

  const pt = hzPlaytestOf(rec);
  const isCustomPt = !!(rec.playtest && Array.isArray(rec.playtest.pos));
  if (pt) {
    const ptText = `${isCustomPt ? "" : "Auto · "}${pt.pos[0].toFixed(1)}, ${pt.pos[1].toFixed(1)}, ${pt.pos[2].toFixed(1)} · ${Math.round(pt.yaw)}°`;
    const ptFocus = el("button", { id: "hz-pt-focus", textContent: "Focus", title: "Select playtest actor and focus camera on it" });
    ptFocus.addEventListener("click", () => {
      HZ.ptSel = rec.id;
      if (typeof S !== "undefined" && S) {
        S.t = pt.pos.slice();
        if (typeof changed === "function") changed();
        else if (typeof touch === "function") touch();
      }
    });
    let ptReset = null;
    if (isCustomPt) {
      ptReset = el("button", { id: "hz-pt-reset", disabled: HZ.busy, textContent: "Reset playtest", title: "Reset playtest spawn back to automatic position" });
      ptReset.addEventListener("click", () => hzResetPlaytest(rec.id));
    }
    box.append(
      el("div", { className: "row hz-field" },
        el("span", { className: "soft", style: "width:54px", textContent: "Playtest" }),
        el("span", { id: "hz-pt-pos", className: "soft", style: "font-size:11px;font-variant-numeric:tabular-nums;flex:1", textContent: ptText }),
        ptFocus,
        ...(ptReset ? [ptReset] : [])
      )
    );
  }

  const onlyCb = el("input", { type: "checkbox", checked: !!HZ.onlySelected });
  onlyCb.addEventListener("change", () => { HZ.onlySelected = onlyCb.checked; });
  const tryBtn = el("button", {
    id: "hz-try-btn",
    className: "warpbtn",
    disabled: HZ.trying,
    title: "Build a temporary mod and launch Longshot at the Playtest spawn",
    textContent: HZ.trying ? "Launching..." : "Try in game",
  });
  tryBtn.addEventListener("click", hzTryInGame);
  const focusBtn = el("button", { textContent: "Focus" });
  focusBtn.addEventListener("click", () => hzFocus(rec));
  const snapBtn = el("button", { id: "hz-snap-ground-btn", disabled: HZ.busy, textContent: "Ground", title: "Snap hazard to ground directly beneath it" });
  snapBtn.addEventListener("click", () => hzSnapHazardToGround(rec.id));
  const delBtn = el("button", { id: "hz-del-btn", style: "color:#ff8787;border-color:#ff6b6b88", textContent: "Delete" });
  delBtn.addEventListener("click", () => hzDelete(rec.id));
  box.append(
    el("div", { className: "row", style: "margin-top:8px" }, tryBtn, el("label", {}, onlyCb, "Only selected"), snapBtn, focusBtn, delBtn)
  );
  if (HZ.tryStatus) {
    box.append(el("div", { id: "hz-try-status", className: "hz-banner" + (HZ.tryBad ? " bad" : " ok"), textContent: HZ.tryStatus }));
  }
  return box;
}

function hzRenderPanel() {
  const btn = typeof $ === "function" ? $("hz-btn") : null;
  const panel = typeof $ === "function" ? $("hz-panel") : null;
  if (btn && btn.classList && typeof btn.classList.toggle === "function") btn.classList.toggle("on", HZ.open);
  if (!panel) return;
  if (panel.classList && typeof panel.classList.toggle === "function") panel.classList.toggle("open", HZ.open);
  if (!HZ.open) { panel.replaceChildren(); return; }

  const undoBtn = el("button", { id: "hz-undo-btn", disabled: typeof UNDO === "undefined" || !UNDO.steps.length, textContent: "Undo" });
  undoBtn.addEventListener("click", () => { if (typeof undoRun === "function") undoRun(); });
  const redoBtn = el("button", { id: "hz-redo-btn", disabled: typeof UNDO === "undefined" || !UNDO.redo || !UNDO.redo.length, textContent: "Redo" });
  redoBtn.addEventListener("click", () => { if (typeof redoRun === "function") redoRun(); });
  const head = el("div", { className: "em-head" },
    el("h3", { textContent: `Extra Hazards (${HZ.rows.length})` }),
    el("div", { className: "row", style: "margin-top:0" }, undoBtn, redoBtn)
  );

  const kindSel = el("select", { id: "hz-add-kind" },
    ...HZ_KINDS.map(k => el("option", { value: k, textContent: HZ_LABELS[k] }))
  );
  kindSel.value = HZ.addKind;
  kindSel.addEventListener("change", () => { HZ.addKind = kindSel.value; });
  const placeBtn = el("button", { id: "hz-place-btn", className: HZ.placing ? "on" : "dt-linkbtn", textContent: HZ.placing ? "Cancel Place" : "+ Place on Map" });
  placeBtn.addEventListener("click", () => {
    HZ.placing = HZ.placing ? null : { kind: HZ.addKind, start: null };
    hzRenderPanel();
    if (typeof touch === "function") touch();
  });
  const addBar = el("div", { className: "row" }, kindSel, placeBtn);

  const hint = HZ.placing
    ? el("div", { className: "hz-banner", textContent: HZ_TWO_POINT_KINDS.has(HZ.placing.kind)
        ? (HZ.placing.start ? `Click end point for ${HZ_LABELS[HZ.placing.kind]} (Esc cancels).` : `Click start point for ${HZ_LABELS[HZ.placing.kind]} (Esc cancels).`)
        : `Click floor to place ${HZ_LABELS[HZ.placing.kind]} (Esc cancels).` })
    : null;

  const list = el("div", { id: "hz-list" });
  if (!HZ.rows.length) {
    list.append(el("div", { className: "soft", style: "padding:6px 8px", textContent: HZ.map ? `No hazards on ${HZ.map}.` : "Open a map to view hazards." }));
  } else {
    for (const r of HZ.rows) {
      const item = el("div", { className: "hz-item" + (r.id === HZ.sel ? " on" : "") },
        el("span", { className: "dot", style: `background:${HZ_COLORS[r.kind] || "#ff9f1a"}` }),
        el("span", { style: "flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap", textContent: r.id }),
        el("span", { className: "hz-pill", textContent: r.kind }),
        el("span", { className: "hz-pill " + (r.can_be_used ? "ok" : "warn"), textContent: r.can_be_used ? "ready" : "draft" })
      );
      item.addEventListener("click", () => { if (HZ.sel !== r.id) HZ.ptSel = ""; HZ.sel = r.id; hzRenderPanel(); if (typeof touch === "function") touch(); });
      list.append(item);
    }
  }

  const msgEl = HZ.msg ? el("div", { id: "hz-msg", className: "hz-banner" + (HZ.msgBad ? " bad" : " ok"), textContent: HZ.msg }) : null;
  panel.replaceChildren(...[head, addBar, hint, list, msgEl, hzRenderInspector(hzSelected())].filter(Boolean));
}

async function openMapHazard(mapName, hazardId) {
  const dt = typeof DevTools !== "undefined" ? DevTools : (typeof window !== "undefined" ? window.DevTools : null);
  if (dt && typeof dt.switchTab === "function") dt.switchTab("map", { push: true });
  if (mapName) {
    const maps = typeof S !== "undefined" && S && Array.isArray(S.maps) ? S.maps : [];
    const target = maps.find(m => m.name === mapName)
      || maps.find(m => m.area === mapName)
      || maps.find(m => m.name.replace(/_(Adult|Child).*$/, "") === mapName);
    const want = target ? target.name : mapName;
    const cur = typeof S !== "undefined" && S && S.map ? S.map : null;
    if (!cur || cur.name !== want) {
      if (typeof openMap === "function") await openMap(want, undefined, true);
      else if (typeof window !== "undefined" && window.mapview && typeof window.mapview.openMap === "function") await window.mapview.openMap(want, undefined, true);
    }
  }
  if (typeof EM !== "undefined" && EM.open && typeof $ === "function" && $("em-btn")) $("em-btn").click();
  if (typeof gsClose === "function") gsClose();
  if (typeof svClose === "function") svClose();
  HZ.open = true;
  await hzLoad(typeof S !== "undefined" && S && S.map ? S.map.name : mapName);
  if (hazardId && HZ.rows.some(r => r.id === hazardId)) HZ.sel = hazardId;
  const sel = hzSelected();
  if (sel) hzFocus(sel);
  hzRenderPanel();
  if (typeof touch === "function") touch();
}

async function hzPlaceAt(kind, mapName, startPt, endPt) {
  const looked = await hzLookupRoom(mapName, startPt);
  const dungeon = hzIsDungeonMap(mapName);
  const room = (typeof looked === "number" && Number.isFinite(looked)) ? looked : (dungeon ? 0 : null);
  const rec = hzDefaultRecord(kind, mapName, startPt, room, endPt);
  const created = await hzCreate(rec, `placed ${HZ_LABELS[kind]}`);
  if (created && dungeon && looked === null) {
    hzSay(`Saved: created ${created.id}. Room lookup failed — defaulted to room 0; verify Room in inspector.`, true);
  }
  return created;
}

async function hzCommitDrag(dr) {
  if (!dr || !dr.moved) return null;
  const rec = HZ.rows.find(r => r.id === dr.id);
  if (!rec) return null;
  if (dr.playtest) {
    return hzUpdate(dr.id, { playtest: hzCopy(rec.playtest) }, [], dr.mode === "turn" ? "rotated playtest spawn" : "moved playtest spawn", dr.from);
  }
  const patch = {};
  for (const k of ["start", "end", "center", "pos", "radius", "radius_x", "radius_z", "yaw", "area", "size", "manager", "anchors", "scale"]) {
    if (k in rec) patch[k] = rec[k];
  }
  const unset = (dr.mode === "storm_radius" && Array.isArray(dr.from && dr.from.anchors)) ? ["anchors"] : [];
  if (unset.length) delete patch.anchors;
  if (HZ_POS_DRAG_MODES.has(dr.mode)) {
    const room = await hzLookupRoom(HZ.map, hzPrimaryPos(rec));
    if (typeof room === "number" && Number.isFinite(room)) patch.room = room;
  }
  return hzUpdate(dr.id, patch, unset, `edited ${dr.id}`, dr.from);
}

function hzRestoreDrag() {
  if (HZ.raf) { cancelAnimationFrame(HZ.raf); HZ.raf = 0; }
  const dr = HZ.drag;
  HZ.drag = null;
  if (!dr) return;
  const rec = HZ.rows.find(r => r.id === dr.id);
  if (!rec) return;
  if (dr.playtest) {
    if (dr.hadCustom && dr.from && "playtest" in dr.from) rec.playtest = hzCopy(dr.from.playtest);
    else delete rec.playtest;
  } else if (dr.from) {
    Object.assign(rec, hzCopy(dr.from));
  }
}

function hzBindEvents() {
  if (typeof $ !== "function") return;
  const btn = $("hz-btn");
  if (btn) btn.addEventListener("click", hzToggle);
  const gl = $("gl");
  if (!gl) return;

  gl.addEventListener("pointerdown", e => {
    if (!HZ.open || e.button !== 0 || HZ.busy || !S.map || S.map.name !== HZ.map) return;
    const [x, y] = hzAt(e);
    if (HZ.placing) {
      e.stopImmediatePropagation();
      e.preventDefault();
      const g = hzGround(x, y, HZ.placing.start ? HZ.placing.start[1] : 0);
      if (!g) { hzSay("No floor under click.", true); return; }
      if (HZ_TWO_POINT_KINDS.has(HZ.placing.kind) && !HZ.placing.start) {
        HZ.placing.start = hzVec3(g);
        hzRenderPanel();
        if (typeof touch === "function") touch();
        return;
      }
      const kind = HZ.placing.kind;
      const startPt = HZ.placing.start || hzVec3(g);
      const endPt = HZ.placing.start ? hzVec3(g) : null;
      HZ.placing = null;
      hzPlaceAt(kind, HZ.map, startPt, endPt);
      return;
    }
    const h = hzPickHandle(x, y);
    if (h) {
      e.stopImmediatePropagation();
      e.preventDefault();
      if (h.playtest && h.mode === "ground") {
        hzSnapPlaytestToGround(h);
        return;
      }
      if (h.gizmo && h.mode === "ground") {
        hzSnapHazardToGround(h);
        return;
      }
      HZ.ptSel = h.playtest ? h.id : "";
      HZ.drag = h;
      HZ.mouse = [x, y];
      HZ.shift = !!e.shiftKey;
      try { gl.setPointerCapture(e.pointerId); } catch {}
      if (typeof touch === "function") touch();
      return;
    }
    HZ.down = [e.clientX, e.clientY, e.button];
  }, true);

  gl.addEventListener("pointermove", e => {
    if (!HZ.open) return;
    HZ.shift = !!e.shiftKey;
    if (HZ.placing && HZ.placing.start) {
      HZ.mouse = hzAt(e);
      if (typeof touch === "function") touch();
      return;
    }
    if (!HZ.drag) {
      if (hzSelected()) {
        const [hx, hy] = hzAt(e);
        const nextHover = hzPickHandle(hx, hy);
        const prevKey = HZ.hover ? `${HZ.hover.id}:${!!HZ.hover.playtest}:${!!HZ.hover.gizmo}:${HZ.hover.mode}:${HZ.hover.part || ""}` : "";
        const nextKey = nextHover ? `${nextHover.id}:${!!nextHover.playtest}:${!!nextHover.gizmo}:${nextHover.mode}:${nextHover.part || ""}` : "";
        HZ.hover = nextHover;
        if (prevKey !== nextKey && typeof touch === "function") touch();
      }
      return;
    }
    e.stopImmediatePropagation();
    HZ.mouse = hzAt(e);
    if (!HZ.raf) {
      HZ.raf = requestAnimationFrame(() => {
        HZ.raf = 0;
        if (!HZ.drag || !HZ.mouse) return;
        if (HZ.drag.playtest) {
          hzApplyPlaytestDrag(HZ.drag, HZ.mouse, HZ.shift);
        } else if (HZ.drag.gizmo) {
          hzApplyGizmoDrag(HZ.drag, HZ.mouse, HZ.shift);
        } else {
          const py = HZ.drag.pt ? HZ.drag.pt[1] : 0;
          const g = hzGround(HZ.mouse[0], HZ.mouse[1], py);
          if (g) hzApplyDragToRec(HZ.drag, g);
        }
        if (typeof touch === "function") touch();
      });
    }
  }, true);

  gl.addEventListener("pointercancel", () => {
    if (!HZ.open || !HZ.drag) return;
    hzRestoreDrag();
    if (typeof touch === "function") touch();
  }, true);

  gl.addEventListener("pointerup", e => {
    if (!HZ.open) return;
    if (HZ.drag) {
      const dr = HZ.drag;
      HZ.drag = null;
      e.stopImmediatePropagation();
      if (HZ.raf) { cancelAnimationFrame(HZ.raf); HZ.raf = 0; }
      if (dr.moved) {
        hzCommitDrag(dr);
      } else if (typeof touch === "function") {
        touch();
      }
      return;
    }
    if (HZ.down && HZ.down[2] === 0 && Math.abs(e.clientX - HZ.down[0]) + Math.abs(e.clientY - HZ.down[1]) < 4) {
      const [x, y] = hzAt(e);
      const hit = hzPickHazard(x, y);
      if (hit) {
        if (HZ.sel !== hit.id) HZ.ptSel = "";
        HZ.sel = hit.id;
        hzRenderPanel();
        if (typeof touch === "function") touch();
      }
    }
    HZ.down = null;
  }, true);

  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    window.addEventListener("keydown", e => {
      if (!HZ.open || hzTyping(e)) return;
      if (e.key === "Escape") {
        if (HZ.drag) {
          hzRestoreDrag();
          hzSay("Edit cancelled.", false);
          if (typeof touch === "function") touch();
        } else if (HZ.placing) {
          HZ.placing = null;
          hzRenderPanel();
          if (typeof touch === "function") touch();
        }
      }
    });
  }
}

if (typeof window !== "undefined") {
  window.openMapHazard = openMapHazard;
  window.HazardEditor = {
    HZ,
    HZ_KINDS,
    HZ_LABELS,
    HZ_COLORS,
    HZ_BLADE_SWEEP_RADIUS,
    hzSegmentInfo,
    hzDragEndpoint,
    hzOrbitShape,
    hzOrbitPoints,
    hzOrbitScaleFromPoint,
    hzVolvagiaHoles,
    hzFlameWallRings,
    hzFlameWallGeom,
    hzFloorSpikesGeom,
    hzValidateReadiness,
    hzNormalizePatch,
    hzFilterRows,
    hzSummarizeRows,
    hzDefaultRecord,
    hzStormRadius,
    hzPrimaryPos,
    hzTargetPos,
    hzYawToward,
    hzAutoPlaytest,
    hzPlaytestOf,
    hzSetPlaytestAt,
    hzResetPlaytest,
    hzDrawPlaytest,
    hzGizmoSpec,
    hzTranslateRec,
    hzRotateRec,
    hzApplyGizmoDrag,
    hzSnapHazardToGround,
    hzPickHandle,
    hzApplyPlaytestDrag,
    hzSnapPlaytestToGround,
    hzCreate,
    hzUpdate,
    hzDelete,
    hzLoad,
    hzClose,
    hzToggle,
    hzLookupRoom,
    hzPlaceAt,
    hzCommitDrag,
    hzSyncUndo,
    hzPollTryStatus,
    hzStopTryPoll,
    openMapHazard,
  };
}

hzBindEvents();
