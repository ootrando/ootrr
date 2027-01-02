"use strict";

const SZ_TIERS = ["XS", "S", "L", "XL"];
const SZ_LINEUP = ["XS", "S", "M", "L", "XL"];
const SZ_EXPONENTS = [
  ["hp_mult", 1.0],
  ["damage_mult", 0.60],
  ["speed_mult", -0.45],
  ["turn_speed_mult", -0.45],
  ["attack_interval_mult", 0.45],
  ["sight_mult", 0.30]
];
const SZ_STAT_LABELS = {
  hp_mult: "HP",
  damage_mult: "Damage",
  speed_mult: "Speed",
  turn_speed_mult: "Turn speed",
  attack_interval_mult: "Attack interval",
  sight_mult: "Sight"
};
const SZ_SMALL = [0.05, 0.999];
const SZ_LARGE = [1.001, 20];
const SZ_REC_LARGE = [1.001, 5];
const SZ_TRACK = [0.05, 5];
const SZ_PHYS = [0.35, 8];
const SZ_BLIND_LIFT = 1.5;
const SZ_FLOOR_LIFT = 0.5;
const SZ_DEFAULTS = { XS: 0.5, S: 0.75, L: 1.414, XL: 2 };
const SZ_SORTS = [
  ["size_asc", "Vanilla Size (small first)"],
  ["size_desc", "Vanilla Size (large first)"],
  ["name", "Name"],
  ["tuned", "Hand-tuned first"]
];
const SZ_OFF_TEXT = "Longshot is not connected, so spawning in a running game is off. Browsing, editing and Save still work.";
const SZ_MOD_TEXT = "The loaded game or mod does not have this cloned actor. Build a mod with feature-random-enemy-sizes from the saved enemy_sizes.json, load it in the game, then try again.";

const SZ = {
  loaded: false,
  loading: false,
  doc: null,
  error: "",
  q: "",
  tunedOnly: false,
  sort: "size_asc",
  kind: "",
  wantKind: "",
  edit: {},
  editGen: 0,
  saving: false,
  spawned: {},
  pending: {},
  flushRun: null,
  sent: 0,
  live: null,
  busy: false,
  freeze: true,
  statusText: "idle",
  statusKind: "",
  notice: "",
  noticeKind: "",
  helpOpen: false,
  statsOpen: false,
  pollMs: 500,
  pollMax: 120,
  retryMs: 80,
  ui: null,
  ed: null
};

const szById = id => (typeof document !== "undefined" ? document.getElementById(id) : null);

function szMk(tag, props, ...kids) {
  const e = document.createElement(tag);
  if (props) {
    for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (k === "value") e.value = v;
      else if (k === "title") e.title = v;
      else if (k === "checked") e.checked = !!v;
      else if (k === "disabled") e.disabled = !!v;
      else if (v !== null && v !== undefined) e.setAttribute(k, String(v));
    }
  }
  for (const c of kids) {
    if (c !== null && c !== undefined) {
      e.append(typeof c === "string" ? document.createTextNode(c) : c);
    }
  }
  return e;
}

function szR3(x) {
  const n = Number(x);
  if (!Number.isFinite(n)) return 0;
  const t = n * 16;
  if (Number.isInteger(t) && Math.abs(t % 2) === 1) {
    const lo = Math.floor(n * 1000);
    return (lo % 2 === 0 ? lo : lo + 1) / 1000 + 0;
  }
  return Number(n.toFixed(3)) + 0;
}

function szIsSmall(tier) {
  return tier === "XS" || tier === "S";
}

function szLimits(tier) {
  return szIsSmall(tier) ? SZ_SMALL : SZ_LARGE;
}

function szRecLimits(tier) {
  return szIsSmall(tier) ? SZ_SMALL : SZ_REC_LARGE;
}

function szBounds(row, tier) {
  const [lo, hi] = szRecLimits(tier);
  const l = row && row.limits && row.limits[tier];
  const num = v => (v !== null && v !== undefined && v !== "" && Number.isFinite(Number(v)) ? Number(v) : null);
  const a = l && num(l.min) !== null ? Math.max(lo, Math.min(hi, num(l.min))) : lo;
  const b = l && num(l.max) !== null ? Math.max(lo, Math.min(hi, num(l.max))) : hi;
  return [Math.min(a, b), b];
}

function szClampScale(tier, raw) {
  if (raw === null || raw === undefined || raw === "") return null;
  const n = Number(raw);
  if (!Number.isFinite(n)) return null;
  const [lo, hi] = szLimits(tier);
  return Math.max(lo, Math.min(hi, szR3(n)));
}

function szPos(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return 50;
  const v = Math.max(SZ_TRACK[0], Math.min(SZ_TRACK[1], n));
  if (v <= 1) return Math.log(v / SZ_TRACK[0]) / Math.log(1 / SZ_TRACK[0]) * 50;
  return 50 + Math.log(v) / Math.log(SZ_TRACK[1]) * 50;
}

function szScaleAt(pos) {
  const n = Number(pos);
  if (!Number.isFinite(n)) return 1;
  const p = Math.max(0, Math.min(100, n));
  const v = p <= 50 ? SZ_TRACK[0] * Math.pow(1 / SZ_TRACK[0], p / 50) : Math.pow(SZ_TRACK[1], (p - 50) / 50);
  return szR3(v);
}

function szPct(value) {
  return Number(szPos(value).toFixed(2)) + 0;
}

function szZones(bounds) {
  const [lo, hi] = bounds;
  const a = szPct(lo);
  const b = szPct(hi);
  return { low: [0, a], high: [b, Number((100 - b).toFixed(2)) + 0] };
}

function szOutside(bounds, value) {
  const n = Number(value);
  return Number.isFinite(n) && (n < bounds[0] || n > bounds[1]);
}

function szPreviewActor(row) {
  const base = row && typeof row.base === "string" ? row.base : "";
  return /^[A-Za-z0-9_]{1,80}$/.test(base) ? base : String((row && row.kind) || "");
}

const SZ_HP_UP_EXP = 0.35;

function szStatMults(scale) {
  const s = Number(scale);
  const out = {};
  for (const [key, exp] of SZ_EXPONENTS) {
    const p = key === "hp_mult" && s > 1 ? SZ_HP_UP_EXP : exp;
    out[key] = szR3(Math.pow(s, p));
  }
  return out;
}

function szAutoMid(xs, xl) {
  const mid = (tier, v) => (v === null || v === undefined || !Number.isFinite(Number(v)) ? null : szClampScale(tier, szR3(Math.sqrt(Number(v)))));
  return { S: mid("S", xs), L: mid("L", xl) };
}

function szBodySize(row) {
  return row && typeof row.body_size === "number" && Number.isFinite(row.body_size) ? row.body_size : null;
}

function szLabel(row) {
  return String((row && (row.name || row.kind)) || "");
}

function szSortKinds(kinds, sort) {
  const rows = (Array.isArray(kinds) ? kinds : []).slice();
  const byName = (a, b) => szLabel(a).toLowerCase().localeCompare(szLabel(b).toLowerCase()) || String(a.kind || "").localeCompare(String(b.kind || ""));
  const bySize = dir => (a, b) => {
    const x = szBodySize(a), y = szBodySize(b);
    if (x === null || y === null) return (Number(x === null) - Number(y === null)) || byName(a, b);
    return ((x - y) * dir) || byName(a, b);
  };
  if (sort === "name") rows.sort(byName);
  else if (sort === "tuned") rows.sort((a, b) => (Number(!!b.hand_tuned) - Number(!!a.hand_tuned)) || byName(a, b));
  else if (sort === "size_desc") rows.sort(bySize(-1));
  else rows.sort(bySize(1));
  return rows;
}

function szFilterKinds(kinds, query, tunedOnly) {
  const q = String(query || "").trim().toLowerCase();
  return (Array.isArray(kinds) ? kinds : []).filter(r => {
    if (!r || !r.kind) return false;
    if (tunedOnly && !r.hand_tuned) return false;
    if (!q) return true;
    const hay = [r.kind, r.name || ""];
    for (const t of SZ_TIERS) {
      const e = r.tiers && r.tiers[t];
      if (e && e.actor) hay.push(e.actor);
    }
    return hay.join(" ").toLowerCase().includes(q);
  });
}

function szTierSummary(row) {
  const parts = [];
  for (const t of SZ_TIERS) {
    const e = row && row.tiers && row.tiers[t];
    if (e && Number.isFinite(Number(e.scale))) parts.push(t + " " + szR3(e.scale));
  }
  return parts.length ? parts.join(" · ") : "no size tiers";
}

function szSizeText(row) {
  const d = szBodySize(row);
  return d === null ? "no body size" : d.toFixed(2) + " m";
}

function szSavedScale(saved) {
  const n = saved ? Number(saved.scale) : NaN;
  return saved && saved.scale !== null && Number.isFinite(n) && n > 0 ? szR3(n) : null;
}

function szEditFromRow(row) {
  const edit = {};
  for (const t of SZ_TIERS) {
    const scale = szSavedScale(row && row.tiers && row.tiers[t]);
    edit[t] = { on: scale !== null, scale: scale !== null ? scale : SZ_DEFAULTS[t] };
  }
  return edit;
}

function szSavePayload(row, edit) {
  if (!row || !row.kind) return null;
  const tiers = {};
  for (const t of SZ_TIERS) {
    const e = edit && edit[t];
    if (!e || !e.on) continue;
    const saved = szSavedScale(row.tiers && row.tiers[t]);
    if (saved !== null && saved === szR3(e.scale)) continue;
    const scale = szClampScale(t, e.scale);
    if (scale === null || saved === scale) continue;
    tiers[t] = { scale };
  }
  return Object.keys(tiers).length ? { kind: row.kind, tiers } : null;
}

function szLineupSpots(pos, yaw, widths) {
  if (!Array.isArray(pos) || pos.length !== 3 || pos.some(v => !Number.isFinite(Number(v)))) return null;
  const list = (Array.isArray(widths) ? widths : []).map(w => (Number.isFinite(Number(w)) && Number(w) > 0 ? Number(w) : 1));
  if (!list.length) return [];
  const deg = Number.isFinite(Number(yaw)) && yaw !== null ? Number(yaw) : 0;
  const rad = deg * Math.PI / 180;
  const fwd = [Math.sin(rad), Math.cos(rad)];
  const right = [Math.cos(rad), -Math.sin(rad)];
  const gap = 1;
  const total = list.reduce((a, w) => a + w, 0) + gap * (list.length - 1);
  const dist = Math.max(4, Math.max(...list) / 2 + 3);
  const out = [];
  let at = -total / 2;
  for (const w of list) {
    const side = at + w / 2;
    at += w + gap;
    out.push([
      szR3(Number(pos[0]) + fwd[0] * dist + right[0] * side),
      szR3(Number(pos[1])),
      szR3(Number(pos[2]) + fwd[1] * dist + right[1] * side)
    ]);
  }
  return out;
}

function szActorKey(a) {
  return String((a && (a.id || a.key)) || "");
}

function szActorName(a) {
  return String((a && (a.file || a.name || a.type)) || "");
}

function szActorMatches(a, name) {
  return !!a && !!name && (a.file === name || a.name === name || a.type === name);
}

function szPickSpawned(actors, name, seen, spot) {
  const fresh = (Array.isArray(actors) ? actors : []).filter(a => szActorMatches(a, name) && szActorKey(a) && !(seen && seen.has(szActorKey(a))));
  if (!fresh.length) return "";
  if (!spot) return szActorKey(fresh[0]);
  const far = a => {
    const p = a.pos;
    if (!Array.isArray(p) || p.length < 3) return Infinity;
    return Math.hypot(Number(p[0]) - spot[0], Number(p[1]) - spot[1], Number(p[2]) - spot[2]);
  };
  let best = fresh[0];
  for (const a of fresh) {
    if (far(a) < far(best)) best = a;
  }
  return szActorKey(best);
}

function szErrText(doc, fallback) {
  if (!doc) return fallback;
  if (typeof doc.error === "string") return doc.error;
  if (doc.error && typeof doc.error === "object") return doc.error.text || doc.error.message || doc.error.code || fallback;
  if (doc.detail) return String(doc.detail);
  if (doc.why) return String(doc.why);
  return fallback;
}

async function szApi(url, body) {
  const opts = body !== undefined
    ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), cache: "no-store" }
    : { method: "GET", cache: "no-store" };
  const r = await fetch(url, opts);
  let j = null;
  try { j = await r.json(); } catch { j = null; }
  if (!r.ok) {
    const err = new Error(szErrText(j, "HTTP " + r.status));
    err.status = r.status;
    throw err;
  }
  return j || {};
}

function szSleep(ms) {
  return new Promise(r => setTimeout(r, ms));
}

function szIsBusyError(e) {
  return !!e && e.status === 409 && /already running/i.test(String(e.message || ""));
}

async function szGameCall(body) {
  for (let attempt = 0; ; attempt++) {
    try {
      return await szApi("/api/recolor/game", body);
    } catch (e) {
      if (!szIsBusyError(e) || attempt >= 40) throw e;
      await szSleep(SZ.retryMs);
    }
  }
}

function szRow() {
  const kinds = SZ.doc && Array.isArray(SZ.doc.kinds) ? SZ.doc.kinds : [];
  return kinds.find(r => r && r.kind === SZ.kind) || null;
}

function szSetStatus(text, cls) {
  SZ.statusText = String(text || "");
  SZ.statusKind = cls || "";
  const el = SZ.ui && SZ.ui.status;
  if (!el) return;
  el.textContent = SZ.statusText;
  el.className = "rc-msg" + (cls ? " " + cls : "");
}

function szSetNotice(text, cls) {
  SZ.notice = String(text || "");
  SZ.noticeKind = cls || "";
  const el = SZ.ed && SZ.ed.notice;
  if (!el) return;
  el.textContent = SZ.notice;
  el.className = "sz-notice" + (cls ? " " + cls : "");
  el.hidden = !SZ.notice;
}

function szLiveWhy() {
  if (typeof window !== "undefined" && window.LONGSHOT_MOD === false) return SZ_OFF_TEXT;
  if (typeof HOSTED !== "undefined" && HOSTED) return "Spawning works from the program's own page, not the hosted one.";
  const st = SZ.live;
  if (!st) return "Checking for a running game...";
  if (!st.live) return st.why ? String(st.why) : "No running game is connected.";
  if (st.warp && st.warp.ok === false) return (st.warp.why ? String(st.warp.why) : "This game is not controllable") + ". Use the Control button above.";
  return "";
}

async function szProbeLive() {
  if (typeof window !== "undefined" && window.LONGSHOT_MOD === false) {
    SZ.live = null;
    szRenderLive();
    return null;
  }
  const shared = typeof window !== "undefined" && window.RecolorStudio && window.RecolorStudio.pollLive;
  try {
    SZ.live = shared ? await window.RecolorStudio.pollLive() : await szApi("/api/live?probe=1");
  } catch (e) {
    SZ.live = { live: false, why: e.message || "live probe failed" };
  }
  szRenderLive();
  return SZ.live;
}

function szSetLive(info) {
  SZ.live = info || null;
  szRenderLive();
}

async function szNearby() {
  const res = await szGameCall({ op: "nearby" });
  return Array.isArray(res.actors) ? res.actors : [];
}

async function szWatchJob(id) {
  for (let i = 0; i < SZ.pollMax; i++) {
    await szSleep(SZ.pollMs);
    const j = await szApi("/api/warp?id=" + encodeURIComponent(String(id)));
    if (j.state !== "running") return j;
  }
  return { ok: false, meaning: "the spawn is still running; stopped waiting for it" };
}

function szLandedAt(job, spot) {
  const at = job && job.at;
  return Array.isArray(at) && at.length === 3 && at.every(v => Number.isFinite(Number(v))) ? at.map(Number) : spot;
}

async function szSpawnOne(name, spot, seen) {
  const job = await szApi("/api/game/spawn", spot ? { kind: name, at: spot, ground: true } : { kind: name });
  const ground = job && typeof job.ground === "string" ? job.ground : "";
  const done = await szWatchJob(job.id);
  const line = done.line ? " (" + done.line + ")" : "";
  if (!done.ok) {
    return { key: "", ground, why: String(done.meaning || "the spawn failed") + line };
  }
  const key = szPickSpawned(await szNearby(), name, seen, szLandedAt(job, spot));
  return { key, ground, why: key ? "" : name + " did not appear in this scene" + line };
}

function szQueueScale(tier, value) {
  const keys = SZ.spawned[tier] || [];
  if (!keys.length) return Promise.resolve();
  for (const k of keys) SZ.pending[k] = value;
  return szFlush();
}

function szFlush() {
  if (!SZ.flushRun) {
    const run = szFlushLoop().finally(() => {
      if (SZ.flushRun === run) SZ.flushRun = null;
      if (!SZ.flushRun && Object.keys(SZ.pending).length) szFlush();
    });
    SZ.flushRun = run;
  }
  return SZ.flushRun;
}

async function szFlushLoop() {
  let tries = 0;
  while (true) {
    const keys = Object.keys(SZ.pending);
    if (!keys.length) break;
    const key = keys[0];
    const value = SZ.pending[key];
    delete SZ.pending[key];
    try {
      const res = await szApi("/api/recolor/game", { op: "set", key, param: "scale", value });
      tries = 0;
      if (res && res.ok === false) {
        szSetStatus(szErrText(res, "scale was not applied to " + key), "bad");
      } else {
        SZ.sent += 1;
        szSetStatus("scale " + value + " applied to [" + key + "]", "ok");
      }
    } catch (e) {
      if (szIsBusyError(e) && tries < 40) {
        tries += 1;
        if (!(key in SZ.pending)) SZ.pending[key] = value;
        await szSleep(SZ.retryMs);
      } else {
        tries = 0;
        szSetStatus(e.message || "scale was not applied to " + key, "bad");
      }
    }
  }
}

function szTierScale(tier) {
  if (tier === "M") return 1;
  const e = SZ.edit[tier];
  return e && e.on ? e.scale : null;
}

async function szSpawnVisual(tiers, lineup) {
  const row = szRow();
  if (!row || SZ.busy) return false;
  const list = tiers.filter(t => szTierScale(t) !== null);
  if (!list.length) {
    szSetStatus("That tier is omitted for this enemy. Drag its slider to add it first.", "bad");
    return false;
  }
  SZ.busy = true;
  szRenderLive();
  try {
    await szProbeLive();
    const why = szLiveWhy();
    if (why) {
      szSetStatus(why, "bad");
      return false;
    }
    const base = szBodySize(row) || 1;
    const spots = szLineupSpots(SZ.live.pos, SZ.live.yaw, list.map(t => base * szTierScale(t)));
    if (lineup && !spots) {
      szSetStatus("Link's position is not known yet, so the lineup cannot be placed. Move in the game and try again.", "bad");
      return false;
    }
    const seen = new Set((await szNearby()).map(szActorKey));
    if (lineup) {
      SZ.spawned = {};
      SZ.pending = {};
    }
    const moved = () => {
      if (SZ.kind === row.kind) return false;
      szSetStatus("stopped spawning " + row.kind + " because another enemy was picked", "bad");
      return true;
    };
    const actor = szPreviewActor(row);
    const shown = actor === row.kind ? row.kind : actor + " (the vanilla actor " + row.kind + " is cloned from)";
    let blind = false;
    for (let i = 0; i < list.length; i++) {
      const tier = list[i];
      if (moved()) return false;
      szSetStatus("spawning " + tier + " " + shown + " (" + (i + 1) + " of " + list.length + ")...");
      const got = await szSpawnOne(actor, spots ? spots[i] : null, seen);
      if (moved()) return false;
      if (!got.key) {
        szSetStatus(tier + ": " + got.why, "bad");
        return false;
      }
      blind = blind || got.ground === "link";
      seen.add(got.key);
      if (!SZ.spawned[tier]) SZ.spawned[tier] = [];
      SZ.spawned[tier].push(got.key);
      if (SZ.freeze) await szGameCall({ op: "freeze", key: got.key, on: true });
      if (moved()) return false;
      if (tier !== "M") {
        SZ.pending[got.key] = szTierScale(tier);
        await szFlush();
      }
      szRenderLive();
    }
    const note = blind ? " No map floor was found under some spots, so those were placed " + SZ_BLIND_LIFT + " m above Link's height." : "";
    szSetStatus((lineup ? "lineup spawned: " + list.join(", ") + ". Drag a slider to resize its actor live." : "spawned " + list[0] + " " + shown + " as a visual preview.") + note, "ok");
    return true;
  } catch (e) {
    szSetStatus(e.message || "spawn failed", "bad");
    return false;
  } finally {
    SZ.busy = false;
    szRenderLive();
  }
}

function szSpawnLineup() {
  return szSpawnVisual(SZ_LINEUP, true);
}

async function szSpawnPlaytest(tier) {
  const row = szRow();
  if (!row || SZ.busy) return false;
  const saved = row.tiers && row.tiers[tier];
  if (!saved || !saved.actor) {
    szSetNotice(tier + " is not saved for " + szLabel(row) + " yet. Save it, rebuild the mod with feature-random-enemy-sizes, and load that mod in the game.", "bad");
    return false;
  }
  const actor = String(saved.actor);
  SZ.busy = true;
  szRenderLive();
  try {
    await szProbeLive();
    const why = szLiveWhy();
    if (why) {
      szSetNotice(why, "bad");
      return false;
    }
    const spots = szLineupSpots(SZ.live.pos, SZ.live.yaw, [(szBodySize(row) || 1) * Number(saved.scale || 1)]);
    const seen = new Set((await szNearby()).map(szActorKey));
    szSetNotice("spawning " + actor + "...", "");
    const got = await szSpawnOne(actor, spots ? spots[0] : null, seen);
    if (!got.key) {
      szSetNotice(actor + " did not spawn: " + got.why + ". " + SZ_MOD_TEXT, "bad");
      return false;
    }
    const cur = szTierScale(tier);
    const stale = cur !== null && cur !== szR3(saved.scale) ? " The slider is at " + cur + ", which is not in the mod until you Save and rebuild." : "";
    szSetNotice("Spawned " + actor + " [" + got.key + "] with its real hitbox and stats at the saved scale " + szR3(saved.scale) + "." + stale, "ok");
    return true;
  } catch (e) {
    szSetNotice(e.message || "spawn failed", "bad");
    return false;
  } finally {
    SZ.busy = false;
    szRenderLive();
  }
}

function szSetTier(tier, raw, src) {
  const e = SZ.edit[tier];
  if (!e || !szRow()) return null;
  const v = szClampScale(tier, raw);
  if (v === null) return null;
  const was = e.on;
  e.on = true;
  e.scale = v;
  szSyncTier(tier, src);
  szSyncReadout();
  if (!was) szRenderLive();
  szQueueScale(tier, v);
  return v;
}

function szWakeTier(tier) {
  const e = SZ.edit[tier];
  if (!e || e.on || !szRow()) return;
  e.on = true;
  szSyncTier(tier, "slider");
  szSyncReadout();
  szRenderLive();
}

function szToggleTier(tier, on) {
  const e = SZ.edit[tier];
  const row = szRow();
  if (!e || !row) return;
  if (row.tiers && row.tiers[tier]) {
    e.on = true;
  } else {
    e.on = !!on;
    if (e.on && tier === "S" && SZ.edit.XS.on) e.scale = szAutoMid(SZ.edit.XS.scale, null).S;
    if (e.on && tier === "L" && SZ.edit.XL.on) e.scale = szAutoMid(null, SZ.edit.XL.scale).L;
  }
  szSyncTier(tier);
  szSyncReadout();
  szRenderLive();
}

function szApplyAuto() {
  const mid = szAutoMid(SZ.edit.XS && SZ.edit.XS.on ? SZ.edit.XS.scale : null, SZ.edit.XL && SZ.edit.XL.on ? SZ.edit.XL.scale : null);
  const done = [];
  if (mid.S !== null && SZ.edit.S && SZ.edit.S.on) {
    szSetTier("S", mid.S);
    done.push("S " + mid.S);
  }
  if (mid.L !== null && SZ.edit.L && SZ.edit.L.on) {
    szSetTier("L", mid.L);
    done.push("L " + mid.L);
  }
  szSetStatus(done.length ? "auto: " + done.join(", ") + " (not saved yet)" : "nothing to compute: XS and XL are both omitted", done.length ? "" : "bad");
  return mid;
}

function szRevert() {
  const row = szRow();
  if (!row) return;
  SZ.edit = szEditFromRow(row);
  SZ.editGen += 1;
  for (const t of SZ_TIERS) {
    szSyncTier(t);
    if (SZ.edit[t].on) szQueueScale(t, SZ.edit[t].scale);
  }
  szSyncReadout();
  szRenderLive();
  szSetStatus("reverted to the saved scales");
}

function szAdoptSaved(oldRow, newRow, before, gen) {
  if (SZ.editGen === gen) {
    if (JSON.stringify(SZ.edit) === before) SZ.edit = szEditFromRow(newRow);
    return;
  }
  const stale = szEditFromRow(oldRow);
  const fresh = szEditFromRow(newRow);
  for (const t of SZ_TIERS) {
    if (JSON.stringify(SZ.edit[t]) === JSON.stringify(stale[t])) SZ.edit[t] = fresh[t];
  }
}

async function szSave() {
  const row = szRow();
  if (!row || SZ.saving) return false;
  const payload = szSavePayload(row, SZ.edit);
  if (!payload) {
    szSetStatus("no scale changes to save", "");
    return false;
  }
  const before = JSON.stringify(SZ.edit);
  const gen = SZ.editGen;
  SZ.saving = true;
  szSyncReadout();
  szSetStatus("saving " + Object.keys(payload.tiers).join(", ") + "...");
  try {
    const res = await szApi("/api/enemies/sizes", payload);
    if (!res || res.ok === false) {
      szSetStatus(szErrText(res, "save failed"), "bad");
      return false;
    }
    if (res.kind && res.kind.kind && SZ.doc && Array.isArray(SZ.doc.kinds)) {
      const i = SZ.doc.kinds.findIndex(r => r && r.kind === res.kind.kind);
      if (i >= 0) SZ.doc.kinds[i] = res.kind;
    }
    if (res.kind && res.kind.kind === SZ.kind) szAdoptSaved(row, res.kind, before, gen);
    SZ.saving = false;
    szRenderList();
    szRenderEditor();
    szSetStatus("saved " + Object.keys(payload.tiers).join(", ") + " for " + szLabel(row) + " as hand-tuned in " + (res.path || "enemy_sizes.json") + ". Rebuild the mod to playtest the hitbox.", "ok");
    return true;
  } catch (e) {
    szSetStatus("save failed: " + (e.message || e), "bad");
    return false;
  } finally {
    SZ.saving = false;
    szSyncReadout();
  }
}

function szOpenSettings() {
  if (typeof window !== "undefined" && window.DevTools && window.DevTools.switchTab) {
    window.DevTools.switchTab("settings", { push: true });
  }
}

function szSyncHash(push) {
  if (typeof window !== "undefined" && window.DevTools && window.DevTools.currentTab && window.DevTools.currentTab() === "actor_mod" && window.DevTools.currentSub && window.DevTools.currentSub() === "scale") {
    window.DevTools.syncHash(!!push);
  }
}

function szSelect(kind, push) {
  const old = szRow();
  const dropped = old ? szSavePayload(old, SZ.edit) : null;
  const lost = dropped ? "discarded unsaved " + Object.keys(dropped.tiers).join(", ") + " for " + szLabel(old) : "";
  if (SZ.kind !== kind) {
    SZ.spawned = {};
    SZ.pending = {};
    SZ.notice = "";
    SZ.noticeKind = "";
  }
  SZ.kind = kind || "";
  SZ.edit = szEditFromRow(szRow());
  SZ.editGen += 1;
  szRenderList();
  szRenderEditor();
  szSyncHash(!!push);
  if (lost) szSetStatus(lost, "");
}

function szShownRows() {
  const kinds = SZ.doc && Array.isArray(SZ.doc.kinds) ? SZ.doc.kinds : [];
  return szSortKinds(szFilterKinds(kinds, SZ.q, SZ.tunedOnly), SZ.sort);
}

function szRenderBanner() {
  const box = SZ.ui && SZ.ui.banner;
  if (!box) return;
  const missing = !!SZ.doc && SZ.doc.found === false;
  if (!missing && !SZ.error) {
    box.hidden = true;
    box.replaceChildren();
    return;
  }
  box.hidden = false;
  if (missing) {
    const where = SZ.doc.path ? "enemy_sizes.json was not found at " + SZ.doc.path + "." : "No Data path is set, so enemy_sizes.json cannot be found.";
    const btn = szMk("button", { id: "sc-open-settings", type: "button", textContent: "Open Settings (Data path)" });
    btn.addEventListener("click", szOpenSettings);
    box.replaceChildren(
      szMk("b", { textContent: "No enemy sizes to edit. " }),
      szMk("span", { textContent: where + " Point the Data path at an ootrr worktree or data folder that has enemy_sizes.json. " }),
      btn
    );
    return;
  }
  const retry = szMk("button", { id: "sc-retry", type: "button", textContent: "Retry" });
  retry.addEventListener("click", () => szLoad(true));
  box.replaceChildren(szMk("b", { textContent: "Could not load enemy sizes. " }), szMk("span", { textContent: SZ.error + " " }), retry);
}

function szRenderList() {
  const ui = SZ.ui;
  if (!ui) return;
  const total = SZ.doc && Array.isArray(SZ.doc.kinds) ? SZ.doc.kinds.length : 0;
  const rows = szShownRows();
  ui.count.textContent = SZ.loading ? "loading..." : rows.length + " of " + total + " enemies";
  const items = rows.map(r => {
    const head = szMk("div", { className: "sz-item-head" },
      szMk("span", { className: "sz-item-name", textContent: szLabel(r) }),
      r.hand_tuned ? szMk("span", { className: "sz-pill", textContent: "hand-tuned" }) : null,
      szMk("span", { className: "sz-item-size", textContent: szSizeText(r) })
    );
    const item = szMk("div", { className: "sz-item" + (r.kind === SZ.kind ? " on" : ""), title: r.kind },
      head,
      szMk("div", { className: "rc-sub", textContent: szTierSummary(r) })
    );
    item.dataset.kind = r.kind;
    item.addEventListener("click", () => szSelect(r.kind, false));
    return item;
  });
  if (!items.length && !SZ.loading) {
    items.push(szMk("div", { className: "soft", textContent: total ? "No enemy matches the filter." : "No enemies listed." }));
  }
  ui.list.replaceChildren(...items);
}

function szRangeText(bounds) {
  const [lo, hi] = bounds;
  return lo === hi ? "only " + lo : lo + " to " + hi;
}

function szBoundsWhy(row, tier, bounds) {
  const base = szBodySize(row);
  const side = szIsSmall(tier) ? tier + " stays below 1." : tier + " stays above 1.";
  const track = " The track is logarithmic from " + SZ_TRACK[0] + " to " + SZ_TRACK[1] + " with 1 on the center line. Grey parts are outside the recommended range; you can still drag and save there.";
  if (base === null) return side + " This enemy has no vanilla body size, so no size range is recommended." + track;
  const small = szIsSmall(tier);
  const meters = " keeps this " + base.toFixed(2) + " m enemy from " + SZ_PHYS[0] + " m to " + SZ_PHYS[1] + " m.";
  if (small && base <= SZ_PHYS[0]) return side + " This " + base.toFixed(2) + " m enemy is already " + SZ_PHYS[0] + " m or smaller, so any " + tier + " is smaller than recommended." + track;
  return side + " Recommended: " + szRangeText(bounds) + meters + track;
}

function szWarnText(row, tier, scale) {
  const bounds = szBounds(row, tier);
  if (!szOutside(bounds, scale)) return "";
  const v = Number(scale);
  const base = szBodySize(row);
  const end = " Save still takes it.";
  if (base !== null && v < bounds[0] && base * v < SZ_PHYS[0]) {
    return tier + " " + v + "x makes this " + base.toFixed(2) + " m enemy " + (base * v).toFixed(2) + " m, under the recommended " + SZ_PHYS[0] + " m smallest." + end;
  }
  if (base !== null && v > bounds[1] && base * v > SZ_PHYS[1]) {
    return tier + " " + v + "x makes this " + base.toFixed(2) + " m enemy " + (base * v).toFixed(2) + " m, over the recommended " + SZ_PHYS[1] + " m largest." + end;
  }
  return tier + " " + v + "x is outside the recommended " + szRangeText(bounds) + " for this enemy." + end;
}

function szTagTip(tier, saved, on) {
  if (saved) return tier + " is saved in enemy_sizes.json. It cannot be removed here.";
  if (on) return tier + " is added but not saved. Click to drop it again.";
  return tier + " is not in this enemy yet. Drag its slider or click here to add it. Save writes it with the default cloned actor name.";
}

function szSyncTier(tier, src) {
  const c = SZ.ed && SZ.ed.tiers[tier];
  const e = SZ.edit[tier];
  const row = szRow();
  if (!c || !e) return;
  const saved = !!(row && row.tiers && row.tiers[tier]);
  const bounds = szBounds(row, tier);
  const zones = szZones(bounds);
  c.wrap.classList.toggle("off", !e.on);
  c.tag.classList.toggle("on", e.on);
  c.tag.title = szTagTip(tier, saved, e.on);
  c.low.style.left = zones.low[0] + "%";
  c.low.style.width = zones.low[1] + "%";
  c.high.style.left = zones.high[0] + "%";
  c.high.style.width = zones.high[1] + "%";
  const why = szBoundsWhy(row, tier, bounds);
  c.slider.title = why;
  c.num.title = why;
  if (src !== "slider" || szScaleAt(c.slider.value) !== e.scale) c.slider.value = String(szPct(e.scale));
  if (src !== "typing") c.num.value = String(e.scale);
  const warn = e.on ? szWarnText(row, tier, e.scale) : "";
  c.warn.hidden = !warn;
  c.warn.title = warn;
  c.note.textContent = warn;
  c.note.hidden = !warn;
}

function szSyncReadout() {
  const ed = SZ.ed;
  const row = szRow();
  if (!ed || !row) return;
  const base = szBodySize(row);
  for (const t of SZ_LINEUP) {
    const scale = szTierScale(t);
    const mults = scale === null ? null : szStatMults(scale);
    for (const [key] of SZ_EXPONENTS) {
      const cell = ed.cells[key][t];
      if (cell) cell.textContent = mults ? String(mults[key]) : "—";
    }
    const sc = ed.scaleCells[t];
    if (sc) sc.textContent = scale === null ? "omitted" : String(scale);
    const sz = ed.sizeCells[t];
    if (sz) sz.textContent = scale === null || base === null ? "—" : (base * scale).toFixed(2) + " m";
  }
  const payload = szSavePayload(row, SZ.edit);
  ed.dirty.textContent = payload ? "unsaved: " + Object.keys(payload.tiers).join(", ") : "no unsaved changes";
  ed.saveBtn.disabled = !payload || SZ.saving;
}

function szRenderLive() {
  const ed = SZ.ed;
  if (!ed) return;
  const why = szLiveWhy();
  const row = szRow();
  for (const b of ed.visualBtns) {
    const t = b.dataset.tier;
    const off = !!why || SZ.busy || (t !== "lineup" && szTierScale(t) === null);
    b.disabled = off;
    b.title = why || (SZ.busy ? "A spawn is running." : b.dataset.tip);
  }
  for (const b of ed.playBtns) {
    const t = b.dataset.tier;
    const saved = row && row.tiers && row.tiers[t];
    b.disabled = !!why || SZ.busy;
    b.title = why || (SZ.busy ? "A spawn is running." : saved && saved.actor ? "Spawns " + saved.actor + " from the loaded mod." : t + " is not saved for this enemy yet.");
  }
  for (const n of ed.liveNotes) {
    n.textContent = why;
    n.hidden = !why;
  }
  const parts = SZ_LINEUP.filter(t => (SZ.spawned[t] || []).length).map(t => t + " [" + SZ.spawned[t].join(", ") + "]");
  ed.spawnedInfo.textContent = parts.length ? "Spawned previews: " + parts.join(" · ") + ". Dragging a slider resizes them live." : "No preview spawned yet.";
}

function szTierRow(tier) {
  const [lo, hi] = szLimits(tier);
  const tag = szMk("button", { type: "button", id: "sc-tag-" + tier, className: "sz-tag", textContent: tier });
  const slider = szMk("input", { type: "range", id: "sc-sl-" + tier, min: 0, max: 100, step: 0.01 });
  const num = szMk("input", { type: "number", id: "sc-num-" + tier, min: lo, max: hi, step: 0.001, className: "sz-num" });
  const low = szMk("div", { className: "sz-block", id: "sc-low-" + tier });
  const high = szMk("div", { className: "sz-block", id: "sc-high-" + tier });
  const one = szMk("div", { className: "sz-one", id: "sc-one-" + tier, title: "1x, the vanilla size" });
  one.style.left = szPct(1) + "%";
  const oneTag = szMk("span", { className: "sz-one-tag", textContent: "1x" });
  oneTag.style.left = szPct(1) + "%";
  const warn = szMk("span", { className: "sz-warn", id: "sc-warn-" + tier, textContent: "⚠" });
  warn.hidden = true;
  const note = szMk("div", { className: "sz-notice bad sz-tier-note", id: "sc-note-" + tier });
  note.hidden = true;
  const wrap = szMk("div", { className: "sz-tier-wrap", id: "sc-tier-" + tier },
    szMk("div", { className: "sz-tier" },
      tag,
      szMk("div", { className: "sz-track" }, slider, low, high, one, oneTag),
      num,
      szMk("span", { className: "sz-x", textContent: "x" }),
      warn
    ),
    note
  );
  tag.addEventListener("click", () => {
    const e = SZ.edit[tier];
    if (e) szToggleTier(tier, !e.on);
  });
  slider.addEventListener("pointerdown", () => szWakeTier(tier));
  slider.addEventListener("input", () => szSetTier(tier, szScaleAt(slider.value), "slider"));
  num.addEventListener("input", () => szSetTier(tier, num.value, "typing"));
  num.addEventListener("change", () => { if (szSetTier(tier, num.value) === null) szSyncTier(tier); });
  SZ.ed.tiers[tier] = { wrap, tag, slider, num, low, high, one, warn, note };
  return wrap;
}

function szStatsBox() {
  const box = szMk("details", { id: "sc-stats", className: "sz-stats" },
    szMk("summary", { textContent: "Stat multipliers" }),
    szReadoutTable(),
    szMk("div", { className: "rc-sub", textContent: "M is the vanilla enemy at scale 1. The six multipliers are computed from each scale, as Save writes them." })
  );
  if (SZ.statsOpen) box.open = true;
  box.addEventListener("toggle", () => { SZ.statsOpen = !!box.open; });
  return box;
}

function szReadoutTable() {
  const ed = SZ.ed;
  const head = szMk("tr", {}, szMk("th", { textContent: "Multiplier" }), ...SZ_LINEUP.map(t => szMk("th", { textContent: t })));
  const line = (label, store) => szMk("tr", {}, szMk("td", { textContent: label }), ...SZ_LINEUP.map(t => {
    const td = szMk("td", { textContent: "" });
    store[t] = td;
    return td;
  }));
  const rows = [line("Scale", ed.scaleCells), line("Body size", ed.sizeCells)];
  for (const [key] of SZ_EXPONENTS) {
    ed.cells[key] = {};
    rows.push(line(SZ_STAT_LABELS[key] + " (" + key + ")", ed.cells[key]));
  }
  return szMk("table", { id: "sc-readout", className: "sz-table" }, szMk("thead", {}, head), szMk("tbody", {}, ...rows));
}

function szSpawnButton(list, tier, text, tip, run) {
  const b = szMk("button", { type: "button", className: "rc-mini", textContent: text });
  b.dataset.tier = tier;
  b.dataset.tip = tip;
  b.addEventListener("click", run);
  list.push(b);
  return b;
}

function szRenderEditor() {
  const box = SZ.ui && SZ.ui.editor;
  if (!box) return;
  const row = szRow();
  if (!row) {
    SZ.ed = null;
    box.replaceChildren(szMk("div", { className: "soft", textContent: SZ.doc && SZ.doc.found === false ? "" : "Pick an enemy on the left to edit its size tiers." }));
    return;
  }
  const ed = { tiers: {}, cells: {}, scaleCells: {}, sizeCells: {}, visualBtns: [], playBtns: [], liveNotes: [] };
  SZ.ed = ed;
  const title = szMk("div", { className: "rc-row" },
    szMk("strong", { textContent: szLabel(row) }),
    szMk("span", { className: "rc-pname", textContent: row.kind }),
    szMk("span", { className: "rc-msg", textContent: "vanilla size " + szSizeText(row) }),
    row.hand_tuned ? szMk("span", { className: "sz-pill", textContent: "hand-tuned" }) : null
  );
  const autoBtn = szMk("button", { type: "button", id: "sc-auto", textContent: "Auto S/L from XS/XL", title: "Sets S to the square root of XS and L to the square root of XL, rounded to 3 decimals." });
  autoBtn.addEventListener("click", szApplyAuto);
  const revertBtn = szMk("button", { type: "button", id: "sc-revert", textContent: "Revert" });
  revertBtn.addEventListener("click", szRevert);
  ed.saveBtn = szMk("button", { type: "button", id: "sc-save", className: "warpbtn", textContent: "Save", title: "Writes the changed tier scales to enemy_sizes.json and marks them hand-tuned." });
  ed.saveBtn.addEventListener("click", szSave);
  ed.dirty = szMk("span", { id: "sc-dirty", className: "rc-msg" });
  const tierCard = szMk("div", { className: "rc-card" },
    title,
    ...SZ_TIERS.map(szTierRow),
    szMk("div", { className: "rc-row" }, autoBtn, revertBtn, ed.saveBtn, ed.dirty),
    szStatsBox()
  );

  const freeze = szMk("input", { type: "checkbox", id: "sc-freeze", checked: SZ.freeze });
  freeze.addEventListener("change", () => { SZ.freeze = !!freeze.checked; });
  const visualNote = szMk("div", { className: "sz-notice bad" });
  ed.liveNotes.push(visualNote);
  ed.spawnedInfo = szMk("div", { id: "sc-spawned", className: "rc-sub" });
  const visualRow = szMk("div", { className: "rc-row" },
    ...SZ_LINEUP.map(t => szSpawnButton(ed.visualBtns, t, "Spawn " + t, "Spawns the vanilla " + szPreviewActor(row) + " on the floor in front of Link and scales its model to the " + t + " value.", () => szSpawnVisual([t], false))),
    szSpawnButton(ed.visualBtns, "lineup", "Spawn Lineup (XS–XL)", "Spawns all five sizes side by side in front of Link.", szSpawnLineup),
    szMk("label", { className: "rc-kind sz-check", title: "Freezes each preview so it stands still." }, freeze, " Freeze previews")
  );
  const previewActor = szPreviewActor(row);
  const visualCard = szMk("div", { className: "rc-card" },
    szMk("div", { className: "rc-row" }, szMk("strong", { textContent: "Visual preview" }), szMk("span", { className: "rc-msg", textContent: "Instant, no mod rebuild. Model scale only: hitbox and stats stay vanilla." })),
    previewActor !== row.kind ? szMk("div", { id: "sc-preview-actor", className: "rc-sub", textContent: row.kind + " is a custom enemy that only a mod adds, so previews spawn " + previewActor + ", the vanilla actor it is cloned from." }) : null,
    visualRow,
    visualNote,
    ed.spawnedInfo
  );

  const playNote = szMk("div", { className: "sz-notice bad" });
  ed.liveNotes.push(playNote);
  ed.notice = szMk("div", { id: "sc-notice", className: "sz-notice" });
  const playCard = szMk("div", { className: "rc-card" },
    szMk("div", { className: "rc-row" }, szMk("strong", { textContent: "Playtest hitbox" }), szMk("span", { className: "rc-msg", textContent: "Real scaled hitbox and stats. Needs a loaded mod built with feature-random-enemy-sizes from the saved file." })),
    szMk("div", { className: "rc-row" }, ...SZ_TIERS.map(t => szSpawnButton(ed.playBtns, t, "Spawn " + t + " clone", "", () => szSpawnPlaytest(t)))),
    playNote,
    ed.notice
  );

  box.replaceChildren(tierCard, visualCard, playCard);
  for (const t of SZ_TIERS) szSyncTier(t);
  szSyncReadout();
  szRenderLive();
  szSetNotice(SZ.notice, SZ.noticeKind);
}

function szRenderHelp() {
  const ui = SZ.ui;
  if (!ui) return;
  ui.helpBtn.classList.toggle("on", SZ.helpOpen);
  ui.helpPop.hidden = !SZ.helpOpen;
  if (!SZ.helpOpen) {
    ui.helpPop.replaceChildren();
    return;
  }
  const code = text => szMk("code", { textContent: text });
  ui.helpPop.replaceChildren(
    szMk("h4", { textContent: "Sources" }),
    szMk("ul", {},
      szMk("li", {}, szMk("b", { textContent: "Reads from: " }), code("<Data path>/enemy_sizes.json"), " through ", code("GET /api/enemies/sizes"), ". Names and vanilla sizes come from ", code("enemy_kinds.json"), " beside it."),
      szMk("li", {}, szMk("b", { textContent: "Writes to: " }), code("<Data path>/enemy_sizes.json"), " through ", code("POST /api/enemies/sizes"), ". Save marks the changed tiers hand-tuned, recomputes their six multipliers and keeps overrides and weights.")
    ),
    szMk("h4", { textContent: "Spawn modes" }),
    szMk("ul", {},
      szMk("li", {}, szMk("b", { textContent: "Visual preview: " }), "spawns the vanilla enemy through ", code("/api/game/spawn"), " and sets its model scale through ", code("/api/recolor/game"), ". A custom ", code("Enemy_C_*"), " kind spawns its vanilla ", code("base"), " actor instead. Instant, uses unsaved slider values, and needs no mod rebuild. The hitbox and stats stay vanilla."),
      szMk("li", {}, szMk("b", { textContent: "Where they land: " }), "each spot in front of Link is moved onto the map's floor there, ", String(SZ_FLOOR_LIFT), " m above it, from the map's collision. With no floor found, it goes ", String(SZ_BLIND_LIFT), " m above Link's height."),
      szMk("li", {}, szMk("b", { textContent: "Playtest hitbox: " }), "spawns the cloned ", code("Enemy_C_<Tier>_<Stem>"), " actor from the loaded mod, with its real scaled hitbox and stats. It shows the scale the mod was built with, so Save and rebuild first.")
    ),
    szMk("div", { className: "soft", textContent: "Both modes use the game picked in the PID selector above." })
  );
}

function szInside(node, root) {
  for (let n = node; n; n = n.parentNode) {
    if (n === root) return true;
  }
  return false;
}

function szBuild() {
  const panel = szById("sc-panel");
  if (!panel || SZ.ui) return;
  const ui = {};
  ui.status = szMk("span", { id: "sc-status", className: "rc-msg", textContent: SZ.statusText });
  ui.helpBtn = szMk("button", { id: "sc-help-btn", className: "src-help-btn", type: "button", title: "Sources: enemy_sizes.json, GET and POST /api/enemies/sizes, and the two spawn modes", textContent: "?" });
  ui.helpPop = szMk("div", { id: "sc-help", className: "src-help-pop" });
  ui.helpPop.hidden = true;
  ui.banner = szMk("div", { id: "sc-banner", className: "sz-banner" });
  ui.banner.hidden = true;
  ui.q = szMk("input", { id: "sc-q", type: "search", placeholder: "Filter enemies (name, kind, sized actor)...", value: SZ.q });
  ui.tuned = szMk("input", { id: "sc-tuned", type: "checkbox", checked: SZ.tunedOnly });
  ui.sort = szMk("select", { id: "sc-sort", title: "Sort the enemy list" }, ...SZ_SORTS.map(([value, textContent]) => szMk("option", { value, textContent })));
  ui.sort.value = SZ.sort;
  ui.count = szMk("span", { id: "sc-count", className: "rc-msg" });
  ui.list = szMk("div", { id: "sc-list", className: "sz-list" });
  ui.editor = szMk("div", { id: "sc-editor", className: "sz-editor" });
  ui.q.addEventListener("input", () => { SZ.q = ui.q.value || ""; szRenderList(); });
  ui.tuned.addEventListener("change", () => { SZ.tunedOnly = !!ui.tuned.checked; szRenderList(); });
  ui.sort.addEventListener("change", () => { SZ.sort = ui.sort.value || "size_asc"; szRenderList(); });
  ui.helpBtn.addEventListener("click", e => {
    if (e && e.stopPropagation) e.stopPropagation();
    SZ.helpOpen = !SZ.helpOpen;
    szRenderHelp();
  });
  const closeHelp = () => {
    if (!SZ.helpOpen) return;
    SZ.helpOpen = false;
    szRenderHelp();
  };
  document.addEventListener("click", e => {
    const t = e && e.target;
    if (szInside(t, ui.helpBtn) || szInside(t, ui.helpPop)) return;
    closeHelp();
  });
  document.addEventListener("keydown", e => { if (e && e.key === "Escape") closeHelp(); });
  panel.replaceChildren(szMk("div", { className: "sz-wrap" },
    szMk("div", { className: "rc-bar" },
      szMk("div", { className: "rc-row" }, szMk("strong", { textContent: "Enemy Scale" }), szMk("span", { className: "rc-msg", textContent: "Size tiers for Random Enemy Sizes" })),
      szMk("div", { className: "rc-row" }, ui.status, szMk("div", { className: "src-help-wrap" }, ui.helpBtn, ui.helpPop))
    ),
    ui.banner,
    szMk("div", { className: "sz-cols" },
      szMk("div", { className: "rc-card sz-pick" },
        szMk("div", { className: "rc-row" }, ui.q, ui.sort),
        szMk("div", { className: "rc-row" }, szMk("label", { className: "rc-kind sz-check", title: "Show only enemies with a hand-tuned tier" }, ui.tuned, " Hand-tuned only"), ui.count),
        ui.list
      ),
      ui.editor
    )
  ));
  SZ.ui = ui;
}

function szRenderAll() {
  szRenderBanner();
  szRenderList();
  szRenderEditor();
}

async function szLoad(force) {
  if (SZ.loading) return;
  if (SZ.loaded && !force) return;
  SZ.loading = true;
  SZ.error = "";
  szRenderList();
  try {
    const doc = await szApi("/api/enemies/sizes");
    SZ.doc = doc && typeof doc === "object" ? doc : { found: false, path: null, kinds: [] };
    if (!Array.isArray(SZ.doc.kinds)) SZ.doc.kinds = [];
    SZ.loaded = true;
    szSetStatus(SZ.doc.found === false ? "enemy_sizes.json not found" : "loaded " + SZ.doc.kinds.length + " enemies from " + (SZ.doc.path || "enemy_sizes.json"), SZ.doc.found === false ? "bad" : "");
  } catch (e) {
    SZ.doc = null;
    SZ.loaded = false;
    SZ.error = e.message || String(e);
    szSetStatus("could not load enemy sizes", "bad");
  } finally {
    SZ.loading = false;
  }
  const want = SZ.wantKind || SZ.kind;
  SZ.wantKind = "";
  const kinds = SZ.doc ? SZ.doc.kinds : [];
  const keep = kinds.some(r => r && r.kind === want) ? want : "";
  const first = keep || (szShownRows()[0] || {}).kind || "";
  if (first !== SZ.kind) {
    SZ.spawned = {};
    SZ.pending = {};
  }
  SZ.kind = first;
  SZ.edit = szEditFromRow(szRow());
  SZ.editGen += 1;
  szRenderAll();
}

function szParseHash(params) {
  const p = params instanceof URLSearchParams ? params : new URLSearchParams(String(params || ""));
  const raw = (p.get("kind") || "").trim();
  return { kind: /^[A-Za-z0-9_]{1,80}$/.test(raw) ? raw : "" };
}

function szGetHashParams() {
  const p = new URLSearchParams();
  if (SZ.kind) p.set("kind", SZ.kind);
  return p.toString();
}

async function szOpen(opts) {
  const o = opts || {};
  szBuild();
  if (o.kind) SZ.wantKind = String(o.kind);
  if (!SZ.loaded) {
    await szLoad(false);
  } else if (SZ.wantKind) {
    const want = SZ.wantKind;
    SZ.wantKind = "";
    if (SZ.doc && SZ.doc.kinds.some(r => r && r.kind === want)) szSelect(want, false);
  }
  szProbeLive();
  if (typeof window !== "undefined" && window.RecolorStudio && window.RecolorStudio.refreshGames && window.LONGSHOT_MOD !== false) {
    window.RecolorStudio.refreshGames();
  }
}

function szApplyHash(params) {
  return szOpen({ kind: szParseHash(params).kind || undefined });
}

function szReload() {
  if (!SZ.ui) {
    SZ.loaded = false;
    return Promise.resolve();
  }
  return szLoad(true);
}

if (typeof document !== "undefined" && typeof window !== "undefined") {
  window.ScaleStudio = {
    open: szOpen,
    applyHash: szApplyHash,
    getHashParams: szGetHashParams,
    reload: szReload,
    setLive: szSetLive,
    gateChanged: szRenderLive
  };
}
