(function () {
  "use strict";

  const LT_DEBOUNCE_MS = 150;
  const LT_POLL_MS = 2000;
  const LT_MAX_FACTOR = 16.0;

  const LT_GROUPS = [
    {
      name: "all",
      label: "All lighting & fog",
      desc: "Scales all 18 environment rows together.",
      max: 3.0,
      members: [
        "bgdif", "skysun", "hemi", "ambient", "skybounce", "skyadhoc",
        "fogcolor", "vfogmainlight", "vfog1emission", "vfog2emission",
        "vfog1emissioncolor", "vfog2emissioncolor", "vfog1mie", "vfog2mie",
        "vfog1near", "vfog2near", "vfog1far", "vfog2far"
      ]
    },
    {
      name: "sky",
      label: "Sky baked light",
      desc: "Scales skybounce + skyadhoc together.",
      max: 4.0,
      members: ["skybounce", "skyadhoc"]
    },
    {
      name: "vfogemission",
      label: "Volumetric fog emission",
      desc: "Scales vfog1emission + vfog2emission together.",
      max: 4.0,
      members: ["vfog1emission", "vfog2emission"]
    }
  ];

  const LT_ROW_META = {
    bgdif:              { section: "core", kind: "float", label: "Background Diffuse (Sun/Moon)", desc: "Main directional diffuse light on world geometry." },
    skysun:             { section: "core", kind: "alpha", label: "Sky Sun Intensity", desc: "Sun intensity (alpha channel); swatch shows live sun RGB." },
    hemi:               { section: "core", kind: "float", label: "Hemisphere Ambient", desc: "Top/bottom sky-ground fill light on world & actors." },
    ambient:            { section: "core", kind: "float", label: "Global Ambient", desc: "Overall ambient multiplier." },
    skybounce:          { section: "core", kind: "float", group: "sky", label: "Sky Bounce Scale", desc: "Baked sky bounce light contribution." },
    skyadhoc:           { section: "core", kind: "float", group: "sky", label: "Sky Adhoc Scale", desc: "Baked adhoc sky fill contribution." },
    fogcolor:           { section: "fog",  kind: "rgb",   label: "Distance Fog Color", desc: "Horizon / distance fog RGB (brightness scaled)." },
    vfogmainlight:      { section: "fog",  kind: "float", label: "Vol Fog Main Light", desc: "Directional sunlight/moonlight scattering inside volume fog." },
    vfog1emission:      { section: "fog",  kind: "float", group: "vfogemission", label: "Vol Fog 1 Emission", desc: "Near volumetric fog self-glow intensity." },
    vfog2emission:      { section: "fog",  kind: "float", group: "vfogemission", label: "Vol Fog 2 Emission", desc: "Far volumetric fog self-glow intensity." },
    vfog1emissioncolor: { section: "fog",  kind: "rgb",   label: "Vol Fog 1 Emission Color", desc: "Near volume fog emission RGB (brightness scaled)." },
    vfog2emissioncolor: { section: "fog",  kind: "rgb",   label: "Vol Fog 2 Emission Color", desc: "Far volume fog emission RGB (brightness scaled)." },
    vfog1mie:           { section: "fog",  kind: "float", label: "Vol Fog 1 Mie", desc: "Near volume fog forward scattering." },
    vfog2mie:           { section: "fog",  kind: "float", label: "Vol Fog 2 Mie", desc: "Far volume fog forward scattering." },
    vfog1near:          { section: "fog",  kind: "float", label: "Vol Fog 1 Near Density", desc: "Near layer density close to camera." },
    vfog2near:          { section: "fog",  kind: "float", label: "Vol Fog 2 Near Density", desc: "Far layer near density." },
    vfog1far:           { section: "fog",  kind: "float", label: "Vol Fog 1 Far Density", desc: "Near layer far density." },
    vfog2far:           { section: "fog",  kind: "float", label: "Vol Fog 2 Far Density", desc: "Far layer far density." }
  };

  const LT_CORE_ORDER = ["bgdif", "skysun", "hemi", "ambient", "skybounce", "skyadhoc"];
  const LT_FOG_ORDER = [
    "fogcolor", "vfogmainlight", "vfog1emission", "vfog2emission",
    "vfog1emissioncolor", "vfog2emissioncolor", "vfog1mie", "vfog2mie",
    "vfog1near", "vfog2near", "vfog1far", "vfog2far"
  ];
  const LT_ALL_KEYS = LT_CORE_ORDER.concat(LT_FOG_ORDER);

  const LT_PRESETS = {
    reset: {},
    nosun: { bgdif: 0, skysun: 0 },
    moody: { bgdif: 0, skysun: 0, hemi: 0.15, skybounce: 0.15, skyadhoc: 0.15, vfogmainlight: 0.25, fogcolor: 0.2 },
    pitch: Object.fromEntries(LT_ALL_KEYS.map(k => [k, 0]))
  };

  const LT_DEAD_HAND_OPTIONS = [
    { value: "0", label: "0 - Linked Safe (no Dead Hands)" },
    { value: "1", label: "1 - Small (1 Dead Hand)" },
    { value: "2", label: "2 - Medium (2 Dead Hands)" },
    { value: "3", label: "3 - Large (3 Dead Hands)" }
  ];

  const LT_TIERS = [
    { key: "super", label: "Super Dark" },
    { key: "medium", label: "Medium Dark" },
    { key: "little", label: "Little Dark" },
    { key: "normal", label: "Normal" }
  ];

  const LT = {
    isOpen: false,
    built: false,
    configLoaded: false,
    savedConfig: null,
    draftConfig: null,
    configPath: "",
    editable: false,
    selectedArea: "default",
    selectedPalette: "",
    selectedPid: "",
    previewTier: "super",
    live: {
      connected: false,
      reason: "checking game...",
      games: [],
      targetPid: null,
      pid: null,
      map: "",
      have: false,
      frame: 0,
      palettes: [],
      values: []
    },
    activeEdit: 0,
    timers: {},
    pollHandle: null,
    polling: false
  };

  const byId = id => (typeof document !== "undefined" ? document.getElementById(id) : null);

  function mk(tag, attrs, ...kids) {
    const node = document.createElement(tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (v === undefined || v === null || v === false) continue;
        if (k === "className") node.className = v;
        else if (k === "text") node.textContent = String(v);
        else if (k === "style" && typeof v === "object") Object.assign(node.style, v);
        else if (k === "dataset" && typeof v === "object") Object.assign(node.dataset, v);
        else if (k === "disabled" || k === "hidden" || k === "checked") node[k] = !!v;
        else if (k === "value") node.value = String(v);
        else node.setAttribute(k, String(v));
      }
    }
    for (const c of kids) {
      if (c === undefined || c === null || c === false) continue;
      if (typeof c === "string" || typeof c === "number") {
        node.appendChild(document.createTextNode(String(c)));
      } else {
        node.appendChild(c);
      }
    }
    return node;
  }

  function cloneJson(v) {
    return JSON.parse(JSON.stringify(v));
  }

  function extractConfig(res) {
    const out = { version: res.version || 2 };
    if (Array.isArray(res.bgm_candidates)) out.bgm_candidates = res.bgm_candidates;
    out.default = res.default || { storm: false, hands: { max_active: 3, interval_frames: 300 }, factors: {} };
    out.areas = res.areas || {};
    return cloneJson(out);
  }

  function clamp(v, lo, hi) {
    const n = Number(v);
    if (!Number.isFinite(n)) return lo;
    return Math.min(hi, Math.max(lo, n));
  }

  function round4(v) {
    const n = Number(v);
    if (!Number.isFinite(n)) return 0;
    const r = Math.round(n * 10000) / 10000;
    return r === 0 ? 0 : r;
  }

  function fmtNum(v) {
    if (v === null || v === undefined || !Number.isFinite(Number(v))) return "-";
    const n = Number(v);
    const a = Math.abs(n);
    if (a >= 100) return String(Math.round(n * 10) / 10);
    if (a >= 10) return n.toFixed(2);
    return n.toFixed(3);
  }

  function smartStep(base) {
    const a = Math.abs(base || 0);
    if (a >= 1000) return 10;
    if (a >= 100) return 1;
    if (a >= 10) return 0.1;
    if (a >= 1) return 0.05;
    return 0.01;
  }

  function linToSrgbByte(c) {
    const x = clamp(c, 0, 1);
    const s = x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
    return Math.round(clamp(s, 0, 1) * 255);
  }

  function srgbByteToLin(b) {
    const s = clamp(b / 255, 0, 1);
    return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  }

  function rgbToHex(arr) {
    if (!Array.isArray(arr) || arr.length < 3) return "#000000";
    const r = Number(arr[0]) || 0;
    const g = Number(arr[1]) || 0;
    const b = Number(arr[2]) || 0;
    const peak = Math.max(r, g, b, 1.0);
    return "#" + [r / peak, g / peak, b / peak]
      .map(c => linToSrgbByte(c).toString(16).padStart(2, "0"))
      .join("");
  }

  function hexToLinLum(hex) {
    const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || "");
    if (!m) return 0;
    const r = srgbByteToLin(parseInt(m[1], 16));
    const g = srgbByteToLin(parseInt(m[2], 16));
    const b = srgbByteToLin(parseInt(m[3], 16));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  function rgbLum(arr) {
    if (!Array.isArray(arr) || arr.length < 3) return 0;
    return 0.2126 * (Number(arr[0]) || 0) + 0.7152 * (Number(arr[1]) || 0) + 0.0722 * (Number(arr[2]) || 0);
  }

  function fmtRgb(arr) {
    if (!Array.isArray(arr) || arr.length < 3) return "-";
    return "[" + arr.slice(0, 3).map(x => Number(x).toFixed(2)).join(", ") + "]";
  }

  function errText(doc, fallback) {
    if (!doc) return fallback || "request failed";
    if (typeof doc.error === "string") return doc.error;
    if (doc.error && typeof doc.error === "object") return doc.error.message || doc.error.text || JSON.stringify(doc.error);
    if (doc.reason) return String(doc.reason);
    return fallback || "request failed";
  }

  async function apiJson(url, body) {
    const opts = body !== undefined
      ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body), cache: "no-store" }
      : { method: "GET", cache: "no-store" };
    const r = await fetch(url, opts);
    let j = null;
    try { j = await r.json(); } catch { j = null; }
    if (!r.ok) {
      const err = new Error(errText(j, "HTTP " + r.status));
      err.status = r.status;
      err.doc = j;
      throw err;
    }
    return j || {};
  }

  function setStatus(text, cls) {
    const el = byId("lt-status");
    if (!el) return;
    el.textContent = String(text || "");
    el.className = "rc-msg" + (cls ? " " + cls : "");
  }

  function currentPidNum() {
    if (!LT.selectedPid) return null;
    const n = Number(LT.selectedPid);
    return Number.isInteger(n) && n > 0 ? n : null;
  }

  function withPid(obj) {
    const p = currentPidNum();
    return p ? Object.assign({}, obj, { pid: p }) : Object.assign({}, obj);
  }

  function getEntry(cfg, areaKey) {
    if (!cfg) return null;
    if (areaKey === "default") return cfg.default;
    return (cfg.areas && cfg.areas[areaKey]) || null;
  }

  function defaultHandsOf(cfg) {
    const h = cfg && cfg.default && cfg.default.hands;
    return {
      max_active: h && Number.isInteger(h.max_active) ? h.max_active : 3,
      interval_frames: h && Number.isInteger(h.interval_frames) ? h.interval_frames : 300
    };
  }

  function getActiveFactorMap(cfg, areaKey, palKey) {
    const entry = getEntry(cfg, areaKey);
    if (!entry) return {};
    if (areaKey !== "default" && palKey) {
      if (!entry.palette_overrides) entry.palette_overrides = {};
      if (!entry.palette_overrides[palKey]) entry.palette_overrides[palKey] = {};
      return entry.palette_overrides[palKey];
    }
    if (!entry.factors) entry.factors = {};
    return entry.factors;
  }

  function effectiveFactorsForApply(cfg, areaKey, palKey) {
    const out = {};
    const defFactors = (cfg && cfg.default && cfg.default.factors) || {};
    if (areaKey === "default") {
      return Object.assign(out, defFactors);
    }
    const area = (cfg && cfg.areas && cfg.areas[areaKey]) || null;
    if (!area) return Object.assign(out, defFactors);
    const base = area.factors && Object.keys(area.factors).length ? area.factors : defFactors;
    Object.assign(out, base);
    if (palKey && area.palette_overrides && area.palette_overrides[palKey]) {
      Object.assign(out, area.palette_overrides[palKey]);
    }
    return out;
  }

  function computeTierFactors(cfg, areaKey, palKey, tier) {
    if (tier === "normal") return {};
    const base = effectiveFactorsForApply(cfg, areaKey, palKey);
    const out = {};
    for (const [k, raw] of Object.entries(base)) {
      const s = Number(raw);
      const directSun = k === "bgdif" || k === "skysun";
      const step = tier === "super"
        ? 0.0
        : tier === "medium"
          ? (directSun ? 0.04 : 0.35)
          : tier === "little"
            ? (directSun ? 0.20 : 0.65)
            : 1.0;
      out[k] = step === 0.0 ? round4(s) : round4(s + step * (1.0 - s));
    }
    if (areaKey !== "default" && (tier === "medium" || tier === "little")) {
      const area = (cfg && cfg.areas && cfg.areas[areaKey]) || null;
      const ov = area && area.tier_overrides && area.tier_overrides[tier];
      if (ov && typeof ov === "object") {
        for (const [k, v] of Object.entries(ov)) {
          out[k] = round4(Number(v));
        }
      }
    }
    return out;
  }

  function liveOnlyFactors(factors) {
    const out = {};
    for (const [k, v] of Object.entries(factors || {})) {
      if (LT_ALL_KEYS.includes(k)) out[k] = v;
    }
    return out;
  }

  function effectiveDeadHands(cfg, areaKey) {
    if (!cfg || areaKey === "default") return 3;
    const area = cfg.areas && cfg.areas[areaKey];
    if (!area) return 1;
    const dh = Number(area.dead_hands ?? 1);
    if (dh >= 1) return dh;
    const host = area.cursed_by && cfg.areas && cfg.areas[area.cursed_by];
    return host ? Number(host.dead_hands ?? 1) : 1;
  }

  function hostAreasList(cfg, excludeKey) {
    const out = [];
    if (!cfg || !cfg.areas) return out;
    for (const [k, a] of Object.entries(cfg.areas)) {
      if (k === excludeKey) continue;
      if (Number(a.dead_hands ?? 1) >= 1) out.push([k, a]);
    }
    return out;
  }

  function areasLinkedTo(cfg, hostKey) {
    const out = [];
    if (!cfg || !cfg.areas) return out;
    for (const [k, a] of Object.entries(cfg.areas)) {
      if (a && a.cursed_by === hostKey) out.push(k);
    }
    return out;
  }

  function handsEqual(a, b) {
    if (!a && !b) return true;
    if (!a || !b) return false;
    return Number(a.max_active) === Number(b.max_active) && Number(a.interval_frames) === Number(b.interval_frames);
  }

  function countFactorDiffs(a, b) {
    const keys = new Set(Object.keys(a || {}).concat(Object.keys(b || {})));
    let n = 0;
    for (const k of keys) {
      const av = (a && k in a) ? Number(a[k]) : 1.0;
      const bv = (b && k in b) ? Number(b[k]) : 1.0;
      if (Math.abs(av - bv) > 0.0005) n++;
    }
    return n;
  }

  function countConfigDiffs() {
    if (!LT.savedConfig || !LT.draftConfig) return 0;
    let diffs = 0;
    if (!!LT.savedConfig.default.storm !== !!LT.draftConfig.default.storm) diffs++;
    if (!handsEqual(LT.savedConfig.default.hands, LT.draftConfig.default.hands)) diffs++;
    diffs += countFactorDiffs(LT.savedConfig.default.factors, LT.draftConfig.default.factors);
    const areaKeys = new Set(
      Object.keys(LT.savedConfig.areas || {}).concat(Object.keys(LT.draftConfig.areas || {}))
    );
    for (const ak of areaKeys) {
      const sa = LT.savedConfig.areas && LT.savedConfig.areas[ak];
      const da = LT.draftConfig.areas && LT.draftConfig.areas[ak];
      if (!sa || !da) { diffs++; continue; }
      if (!!sa.storm !== !!da.storm) diffs++;
      if (Number(sa.dead_hands ?? 1) !== Number(da.dead_hands ?? 1)) diffs++;
      if ((sa.cursed_by || "") !== (da.cursed_by || "")) diffs++;
      if ((sa.bgm || "auto") !== (da.bgm || "auto")) diffs++;
      if (!handsEqual(sa.hands, da.hands)) diffs++;
      diffs += countFactorDiffs(sa.factors, da.factors);
      const tierKeys = new Set(
        Object.keys(sa.tier_overrides || {}).concat(Object.keys(da.tier_overrides || {}))
      );
      for (const tk of tierKeys) {
        const st = sa.tier_overrides && sa.tier_overrides[tk];
        const dt = da.tier_overrides && da.tier_overrides[tk];
        if (!st || !dt) { diffs++; continue; }
        diffs += countFactorDiffs(st, dt);
      }
      const palKeys = new Set(
        Object.keys(sa.palette_overrides || {}).concat(Object.keys(da.palette_overrides || {}))
      );
      for (const pk of palKeys) {
        const sp = sa.palette_overrides && sa.palette_overrides[pk];
        const dp = da.palette_overrides && da.palette_overrides[pk];
        if (!sp || !dp) { diffs++; continue; }
        diffs += countFactorDiffs(sp, dp);
      }
    }
    return diffs;
  }

  function stripPalettePrefix(s) {
    const p = "WorldMgr/ResEnvPalette/";
    const str = String(s || "");
    return str.startsWith(p) ? str.slice(p.length) : str;
  }

  function findAreaForLive(cfg, mapName, palettes) {
    if (!cfg || !cfg.areas) return null;
    const m = String(mapName || "").trim();
    if (m) {
      for (const [key, area] of Object.entries(cfg.areas)) {
        if (Array.isArray(area.maps) && area.maps.includes(m)) return key;
      }
    }
    const palNames = (palettes || [])
      .map(p => stripPalettePrefix(p && (p.res || p.name)))
      .filter(Boolean);
    for (const pn of palNames) {
      for (const [key, area] of Object.entries(cfg.areas)) {
        for (const pref of (area.palettes || [])) {
          if (pref && pn.startsWith(pref)) return key;
        }
      }
    }
    return null;
  }

  function guardEdit(el) {
    el.addEventListener("pointerdown", () => { LT.activeEdit++; });
    const dec = () => { LT.activeEdit = Math.max(0, LT.activeEdit - 1); };
    el.addEventListener("pointerup", dec);
    el.addEventListener("pointercancel", dec);
    el.addEventListener("focus", () => { LT.activeEdit++; });
    el.addEventListener("blur", dec);
  }

  function scheduleLiveSet(name, factor) {
    if (!LT.live.connected) return;
    const f = clamp(factor, 0, LT_MAX_FACTOR);
    clearTimeout(LT.timers[name]);
    LT.timers[name] = setTimeout(async () => {
      try {
        const res = await apiJson("/api/lighting/live/set", withPid({ name, factor: round4(f) }));
        if (res && res.ok === false) {
          setStatus(res.error || "live set failed", "bad");
        } else {
          setStatus("live: " + name + " = " + round4(f) + "x", "ok");
          setTimeout(pollLive, 140);
        }
      } catch (e) {
        setStatus(e.message || String(e), "bad");
      }
    }, LT_DEBOUNCE_MS);
  }

  function setDraftFactor(name, factor) {
    if (!LT.draftConfig) return;
    const f = round4(clamp(factor, 0, LT_MAX_FACTOR));
    const map = getActiveFactorMap(LT.draftConfig, LT.selectedArea, LT.selectedPalette);
    if (Math.abs(f - 1.0) <= 0.0005) {
      delete map[name];
    } else {
      map[name] = f;
    }
    updateSaveBar();
    renderTierBar();
    renderAllRows();
    scheduleLiveSet(name, f);
  }

  function setDraftGroup(groupObj, factor) {
    if (!LT.draftConfig) return;
    const f = round4(clamp(factor, 0, LT_MAX_FACTOR));
    const map = getActiveFactorMap(LT.draftConfig, LT.selectedArea, LT.selectedPalette);
    for (const m of groupObj.members) {
      if (Math.abs(f - 1.0) <= 0.0005) {
        delete map[m];
      } else {
        map[m] = f;
      }
    }
    updateSaveBar();
    renderTierBar();
    renderAllRows();
    scheduleLiveSet(groupObj.name, f);
  }

  async function applyTierPreview(tier) {
    if (!LT.draftConfig) return;
    LT.previewTier = tier;
    renderTierBar();
    const factors = liveOnlyFactors(computeTierFactors(LT.draftConfig, LT.selectedArea, LT.selectedPalette, tier));
    const keys = Object.keys(factors);
    const tierInfo = LT_TIERS.find(t => t.key === tier);
    const label = tierInfo ? tierInfo.label : tier;
    if (!LT.live.connected) {
      setStatus("tier preview: " + label + " (offline, " + keys.length + " factors)", "ok");
      return;
    }
    setStatus("applying tier preview '" + label + "'...", "");
    try {
      if (tier === "normal" || !keys.length) {
        await apiJson("/api/lighting/live/reset", withPid({}));
        setStatus("tier preview: " + label + " (1.0x vanilla)", "ok");
      } else {
        const res = await apiJson("/api/lighting/live/batch", withPid({ factors, reset_first: true }));
        if (res && res.ok === false) setStatus(errText(res, "tier preview failed"), "bad");
        else setStatus("tier preview: " + label + " (" + (res.applied || []).length + " factors)", "ok");
      }
    } catch (e) {
      setStatus(e.message || String(e), "bad");
    } finally {
      setTimeout(pollLive, 160);
    }
  }

  async function applyPreset(key) {
    if (!LT.draftConfig) return;
    const preset = LT_PRESETS[key];
    if (!preset) return;
    const map = getActiveFactorMap(LT.draftConfig, LT.selectedArea, LT.selectedPalette);
    for (const k of Object.keys(map)) delete map[k];
    for (const [k, v] of Object.entries(preset)) {
      if (Math.abs(v - 1.0) > 0.0005) map[k] = round4(v);
    }
    updateSaveBar();
    renderTierBar();
    renderAllRows();
    if (!LT.live.connected) {
      setStatus("applied preset '" + key + "' to draft (offline)", "ok");
      return;
    }
    setStatus("applying preset '" + key + "'...", "");
    try {
      if (key === "reset") {
        await apiJson("/api/lighting/live/reset", withPid({}));
        setStatus("reset to 1.0x", "ok");
      } else if (key === "pitch") {
        await apiJson("/api/lighting/live/batch", withPid({ factors: { all: 0 }, reset_first: false }));
        setStatus("applied Pitch Black", "ok");
      } else {
        const res = await apiJson("/api/lighting/live/batch", withPid({ factors: preset, reset_first: true }));
        if (res && res.ok === false) setStatus(errText(res, "preset failed"), "bad");
        else setStatus("applied preset '" + key + "' (" + (res.applied || []).length + " rows)", "ok");
      }
    } catch (e) {
      setStatus(e.message || String(e), "bad");
    } finally {
      setTimeout(pollLive, 160);
    }
  }

  async function applySavedAreaToGame() {
    if (!LT.live.connected || !LT.savedConfig) return;
    const eff = liveOnlyFactors(computeTierFactors(LT.savedConfig, LT.selectedArea, LT.selectedPalette, LT.previewTier));
    const keys = Object.keys(eff);
    setStatus("applying saved area to game...", "");
    try {
      if (LT.previewTier === "normal" || !keys.length) {
        await apiJson("/api/lighting/live/reset", withPid({}));
        setStatus("applied saved area (1.0x vanilla)", "ok");
      } else {
        const res = await apiJson("/api/lighting/live/batch", withPid({ factors: eff, reset_first: true }));
        if (res && res.ok === false) setStatus(errText(res, "apply failed"), "bad");
        else setStatus("applied saved area (" + (res.applied || []).length + " factors)", "ok");
      }
    } catch (e) {
      setStatus(e.message || String(e), "bad");
    } finally {
      setTimeout(pollLive, 160);
    }
  }

  async function resetGameOnly() {
    if (!LT.live.connected) return;
    setStatus("resetting game lighting...", "");
    try {
      await apiJson("/api/lighting/live/reset", withPid({}));
      setStatus("game lighting reset to 1.0x", "ok");
    } catch (e) {
      setStatus(e.message || String(e), "bad");
    } finally {
      setTimeout(pollLive, 160);
    }
  }

  async function setGameTime(hour) {
    if (!LT.live.connected) return;
    setStatus("setting time " + hour + "h...", "");
    try {
      const res = await apiJson("/api/lighting/live/time", withPid({ hour }));
      if (res && res.ok === false) setStatus(errText(res, "time set failed"), "bad");
      else setStatus("time -> " + hour + ":00", "ok");
    } catch (e) {
      setStatus(e.message || String(e), "bad");
    } finally {
      setTimeout(pollLive, 250);
    }
  }

  async function saveConfig() {
    if (!LT.draftConfig || !LT.editable) return;
    setStatus("saving darkness_config.json...", "");
    try {
      const res = await apiJson("/api/lighting/config", LT.draftConfig);
      LT.savedConfig = extractConfig(res);
      LT.draftConfig = cloneJson(LT.savedConfig);
      LT.configPath = res.path || LT.configPath;
      LT.editable = !!res.editable;
      updateSaveBar();
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      setStatus("saved to " + (LT.configPath || "darkness_config.json"), "ok");
    } catch (e) {
      setStatus("save failed: " + (e.message || e), "bad");
    }
  }

  function revertConfig() {
    if (!LT.savedConfig) return;
    LT.draftConfig = cloneJson(LT.savedConfig);
    if (LT.selectedArea !== "default" && !(LT.draftConfig.areas && LT.draftConfig.areas[LT.selectedArea])) {
      LT.selectedArea = "default";
      LT.selectedPalette = "";
    }
    if (LT.selectedPalette) {
      const area = getEntry(LT.draftConfig, LT.selectedArea);
      if (!area || !area.palette_overrides || !area.palette_overrides[LT.selectedPalette]) {
        LT.selectedPalette = "";
      }
    }
    updateSaveBar();
    renderAreaSelectors();
    renderTierBar();
    renderAllRows();
    setStatus("reverted unsaved edits", "");
  }

  function updateSaveBar() {
    const diffs = countConfigDiffs();
    const badge = byId("lt-dirty-badge");
    const saveBtn = byId("lt-save-btn");
    const revBtn = byId("lt-revert-btn");
    const applyBtn = byId("lt-apply-saved-btn");
    const rstGameBtn = byId("lt-reset-game-btn");
    const pathEl = byId("lt-config-path");

    if (badge) {
      if (diffs > 0) {
        badge.textContent = diffs + (diffs === 1 ? " unsaved change" : " unsaved changes");
        badge.className = "lt-badge warn";
      } else {
        badge.textContent = "Saved";
        badge.className = "lt-badge ok";
      }
    }
    if (saveBtn) {
      saveBtn.disabled = !LT.editable || diffs === 0;
      saveBtn.title = LT.editable ? "Write changes to darkness_config.json" : "Read-only (no editable --data directory)";
    }
    if (revBtn) revBtn.disabled = diffs === 0;
    if (applyBtn) applyBtn.disabled = !LT.live.connected || !LT.savedConfig;
    if (rstGameBtn) rstGameBtn.disabled = !LT.live.connected;
    if (pathEl) {
      pathEl.textContent = LT.configPath ? LT.configPath : "(embedded read-only config)";
    }
  }

  function renderTierBar() {
    const root = byId("panel-lighting");
    if (!root || !LT.draftConfig) return;
    const effDh = effectiveDeadHands(LT.draftConfig, LT.selectedArea);
    for (const btn of root.querySelectorAll("[data-lt-tier]")) {
      const tk = btn.dataset.ltTier;
      btn.classList.toggle("on", tk === LT.previewTier);
      const used = tk === "super" || tk === "normal" || (tk === "medium" && effDh >= 2) || (tk === "little" && effDh >= 3);
      btn.title = used
        ? "Preview " + btn.textContent + " factors live"
        : "Not used by a " + effDh + "-Dead-Hand area, click to preview anyway";
    }
    const summary = byId("lt-tier-summary");
    if (summary) {
      const factors = computeTierFactors(LT.draftConfig, LT.selectedArea, LT.selectedPalette, LT.previewTier);
      const entries = Object.entries(factors);
      const area = LT.selectedArea !== "default" ? getEntry(LT.draftConfig, LT.selectedArea) : null;
      const hasCustom = !!(area && area.tier_overrides && area.tier_overrides[LT.previewTier] && Object.keys(area.tier_overrides[LT.previewTier]).length);
      if (LT.previewTier === "normal") {
        summary.textContent = "Normal (1.00x vanilla, curse cleared)";
      } else if (!entries.length) {
        summary.textContent = LT.previewTier + " (no overrides, 1.00x vanilla)";
      } else {
        const preview = entries.slice(0, 5).map(([k, v]) => k + " " + Number(v).toFixed(2) + "x").join(", ");
        const more = entries.length > 5 ? " +" + (entries.length - 5) + " more" : "";
        const srcTag = LT.previewTier === "super"
          ? "base"
          : hasCustom
            ? "custom override"
            : LT.previewTier === "medium" ? "auto med" : "auto lit";
        summary.textContent = srcTag + ": " + preview + more;
      }
    }
  }

  function renderLiveHeader() {
    const dot = byId("lt-dot");
    const conn = byId("lt-conn");
    const banner = byId("lt-offline-banner");
    const pidSel = byId("lt-pid-select");
    const palsBox = byId("lt-pals");
    const jumpBtn = byId("lt-jump-live");
    const live = LT.live;

    if (dot) dot.className = "rc-dot " + (live.connected ? "ok" : "bad");
    if (conn) {
      if (live.connected) {
        const parts = [];
        if (live.pid) parts.push("PID " + live.pid);
        if (live.map) parts.push(live.map);
        parts.push(live.have ? ("frame " + (live.frame || 0)) : "hooks armed");
        conn.textContent = parts.join(" · ");
      } else {
        conn.textContent = live.reason || "no running game connected";
      }
    }
    if (banner) {
      if (live.connected) {
        banner.hidden = true;
      } else {
        banner.hidden = false;
        banner.textContent = "Offline mode (" + (live.reason || "no Longshot game connected") + ") - you can still edit and save data/darkness_config.json. Live game actions are disabled.";
      }
    }

    if (pidSel) {
      const prev = LT.selectedPid;
      pidSel.replaceChildren();
      pidSel.appendChild(mk("option", { value: "", text: "Auto" + (live.targetPid ? " (PID " + live.targetPid + ")" : "") }));
      const seen = new Set();
      for (const g of (live.games || [])) {
        if (!g || !g.pid || seen.has(g.pid)) continue;
        seen.add(g.pid);
        const tag = g.user ? " (" + g.user + ")" : g.takeover ? " (takeover)" : g.pipe ? " (pipe)" : "";
        pidSel.appendChild(mk("option", { value: String(g.pid), text: "PID " + g.pid + tag + (live.pid === g.pid ? " *" : "") }));
      }
      if (prev && !seen.has(Number(prev))) {
        pidSel.appendChild(mk("option", { value: prev, text: "PID " + prev }));
      }
      pidSel.value = prev;
    }

    if (palsBox) {
      palsBox.replaceChildren();
      const list = live.connected ? (live.palettes || []) : [];
      if (!live.connected) {
        palsBox.appendChild(mk("span", { className: "rc-msg", text: "Connect a Longshot game to see live blended palettes and drawn values." }));
      } else if (!list.length) {
        palsBox.appendChild(mk("span", { className: "rc-msg", text: "No blended palettes captured yet." }));
      } else {
        for (const p of list) {
          const el = mk("span", { className: "lt-pal" + (p.demo ? " demo" : ""), title: p.res || "" },
            mk("span", { text: (p.name || "(unnamed)") + (p.demo ? " [demo]" : "") })
          );
          if (p.res) {
            el.appendChild(mk("small", { text: stripPalettePrefix(p.res) }));
          }
          palsBox.appendChild(el);
        }
      }
    }

    if (jumpBtn) {
      const matched = live.connected ? findAreaForLive(LT.draftConfig, live.map, live.palettes) : null;
      jumpBtn.disabled = !matched;
      if (matched) {
        const area = LT.draftConfig && LT.draftConfig.areas && LT.draftConfig.areas[matched];
        jumpBtn.textContent = "Jump to live area (" + ((area && area.label) || matched) + ")";
        jumpBtn.dataset.area = matched;
      } else {
        jumpBtn.textContent = "Jump to live area";
        jumpBtn.dataset.area = "";
      }
    }

    for (const btn of document.querySelectorAll("#panel-lighting [data-lt-hour]")) {
      btn.disabled = !live.connected;
    }
    updateSaveBar();
  }

  function renderAreaSelectors() {
    const areaSel = byId("lt-area-select");
    const palSel = byId("lt-pal-select");
    const addPalBtn = byId("lt-add-pal-btn");
    const rmPalBtn = byId("lt-rm-pal-btn");
    const stormChk = byId("lt-storm-chk");
    const dhSel = byId("lt-dead-hands-select");
    const cbSel = byId("lt-cursed-by-select");
    const bgmSel = byId("lt-bgm-select");
    const handsMax = byId("lt-hands-max");
    const handsInt = byId("lt-hands-interval");
    const handsClr = byId("lt-hands-clear");
    const areaMeta = byId("lt-area-meta");
    if (!areaSel || !LT.draftConfig) return;

    areaSel.replaceChildren();
    areaSel.appendChild(mk("option", { value: "default", text: "default - Default Fallback" }));

    const areas = LT.draftConfig.areas || {};
    for (const [key, area] of Object.entries(areas)) {
      const dh = Number(area.dead_hands ?? 1);
      const dhTag = dh === 0 ? "linked" : dh + "DH";
      const customCnt = Object.keys(area.factors || {}).length;
      const ovCnt = Object.keys(area.palette_overrides || {}).length;
      const fTag = customCnt || ovCnt ? customCnt + "f" + (ovCnt ? ", " + ovCnt + "ov" : "") : "default";
      areaSel.appendChild(mk("option", {
        value: key,
        text: (area.label || key) + " [" + key + "] (" + dhTag + ", " + fTag + ")"
      }));
    }
    if (LT.selectedArea !== "default" && !areas[LT.selectedArea]) {
      LT.selectedArea = "default";
      LT.selectedPalette = "";
    }
    areaSel.value = LT.selectedArea;

    const entry = getEntry(LT.draftConfig, LT.selectedArea);
    if (stormChk && entry) {
      stormChk.checked = !!entry.storm;
    }

    const isArea = LT.selectedArea !== "default" && !!entry;
    if (palSel) {
      palSel.replaceChildren();
      palSel.appendChild(mk("option", { value: "", text: isArea ? "(Area base factors)" : "(N/A for default)" }));
      palSel.disabled = !isArea;
      if (isArea) {
        const ovs = entry.palette_overrides || {};
        for (const pk of Object.keys(ovs)) {
          palSel.appendChild(mk("option", {
            value: pk,
            text: "Palette: " + pk + " (" + Object.keys(ovs[pk] || {}).length + "f)"
          }));
        }
        if (LT.selectedPalette && !ovs[LT.selectedPalette]) LT.selectedPalette = "";
        palSel.value = LT.selectedPalette;
      } else {
        LT.selectedPalette = "";
      }
    }
    if (addPalBtn) addPalBtn.disabled = !isArea;
    if (rmPalBtn) rmPalBtn.disabled = !isArea || !LT.selectedPalette;

    if (dhSel) {
      dhSel.disabled = !isArea;
      dhSel.value = isArea ? String(Number(entry.dead_hands ?? 1)) : "1";
    }

    if (cbSel) {
      cbSel.replaceChildren();
      const isLinked = isArea && Number(entry.dead_hands ?? 1) === 0;
      cbSel.disabled = !isLinked;
      if (!isLinked) {
        cbSel.appendChild(mk("option", { value: "", text: isArea ? "(Host area)" : "(N/A for default)" }));
        cbSel.value = "";
      } else {
        const hosts = hostAreasList(LT.draftConfig, LT.selectedArea);
        for (const [hk, ha] of hosts) {
          cbSel.appendChild(mk("option", {
            value: hk,
            text: (ha.label || hk) + " (" + Number(ha.dead_hands ?? 1) + "DH)"
          }));
        }
        cbSel.value = entry.cursed_by || (hosts[0] ? hosts[0][0] : "");
      }
    }

    if (bgmSel) {
      bgmSel.replaceChildren();
      bgmSel.appendChild(mk("option", { value: "auto", text: "Auto (seed-selected)" }));
      for (const track of (LT.draftConfig.bgm_candidates || [])) {
        bgmSel.appendChild(mk("option", { value: track, text: track }));
      }
      bgmSel.disabled = !isArea;
      bgmSel.value = isArea ? (entry.bgm || "auto") : "auto";
    }

    const defH = defaultHandsOf(LT.draftConfig);
    if (handsMax && handsInt) {
      if (!isArea) {
        handsMax.value = String(defH.max_active);
        handsMax.placeholder = String(defH.max_active);
        handsInt.value = String(defH.interval_frames);
        handsInt.placeholder = String(defH.interval_frames);
        if (handsClr) handsClr.disabled = true;
      } else if (entry.hands) {
        handsMax.value = String(entry.hands.max_active);
        handsMax.placeholder = String(defH.max_active);
        handsInt.value = String(entry.hands.interval_frames);
        handsInt.placeholder = String(defH.interval_frames);
        if (handsClr) handsClr.disabled = false;
      } else {
        handsMax.value = "";
        handsMax.placeholder = String(defH.max_active) + " (default)";
        handsInt.value = "";
        handsInt.placeholder = String(defH.interval_frames) + " (default)";
        if (handsClr) handsClr.disabled = true;
      }
    }

    if (areaMeta && entry) {
      if (LT.selectedArea === "default") {
        areaMeta.textContent = "Fallback multipliers and roaming hand defaults applied to areas without overrides.";
      } else {
        const maps = (entry.maps || []).join(", ") || "none";
        const pals = (entry.palettes || []).join(", ") || "none";
        const dh = Number(entry.dead_hands ?? 1);
        const linkNote = dh === 0 && entry.cursed_by
          ? " · Cursed by: " + entry.cursed_by
          : " · Dead Hands: " + dh;
        const emptyNote = !Object.keys(entry.factors || {}).length && !LT.selectedPalette
          ? " · Inherits default factors"
          : "";
        areaMeta.textContent = "Maps: " + maps + " · Palettes: " + pals + linkNote + emptyNote;
      }
    }
  }

  function liveRowMap() {
    const out = {};
    if (LT.live.connected) {
      for (const r of (LT.live.values || [])) {
        if (r && r.name) out[r.name] = r;
      }
    }
    return out;
  }

  function renderGroups() {
    const box = byId("lt-groups");
    if (!box) return;
    const factors = getActiveFactorMap(LT.draftConfig, LT.selectedArea, LT.selectedPalette);
    for (const g of LT_GROUPS) {
      let row = box.querySelector('[data-lt-group="' + g.name + '"]');
      if (!row) {
        const rng = mk("input", { type: "range", min: "0", max: String(g.max), step: "0.05", value: "1" });
        const num = mk("input", { type: "number", className: "lt-num", min: "0", max: "16", step: "0.05", value: "1" });
        const zeroBtn = mk("button", { type: "button", className: "lt-mini zero", title: "Zero (0x)", text: "0" });
        const rstBtn = mk("button", { type: "button", className: "lt-mini rst", title: "Reset (1x)", text: "↺" });
        row = mk("div", { className: "lt-srow", dataset: { ltGroup: g.name } },
          mk("div", { className: "lt-shead" },
            mk("span", { className: "lt-sname" },
              mk("b", { text: g.label }),
              mk("span", { className: "lt-skey", text: g.name })
            ),
            mk("span", { className: "lt-badge", text: "group" })
          ),
          mk("div", { className: "lt-sdesc", text: g.desc }),
          mk("div", { className: "lt-sctrl" }, rng, num, zeroBtn, rstBtn)
        );
        guardEdit(rng);
        guardEdit(num);
        rng.addEventListener("input", () => {
          num.value = Number(rng.value).toFixed(2);
          setDraftGroup(g, Number(rng.value));
        });
        num.addEventListener("keydown", e => { if (e.key === "Enter") num.blur(); });
        num.addEventListener("change", () => {
          const f = clamp(parseFloat(num.value) || 0, 0, LT_MAX_FACTOR);
          num.value = f.toFixed(2);
          rng.value = String(clamp(f, 0, g.max));
          setDraftGroup(g, f);
        });
        zeroBtn.addEventListener("click", () => {
          rng.value = "0"; num.value = "0.00"; setDraftGroup(g, 0);
        });
        rstBtn.addEventListener("click", () => {
          rng.value = "1"; num.value = "1.00"; setDraftGroup(g, 1);
        });
        box.appendChild(row);
      }
      if (LT.activeEdit === 0) {
        const vals = g.members.map(m => (m in factors ? Number(factors[m]) : 1.0));
        const allSame = vals.every(v => Math.abs(v - vals[0]) < 0.001);
        const show = allSame ? vals[0] : 1.0;
        const rng = row.querySelector('input[type="range"]');
        const num = row.querySelector(".lt-num");
        rng.value = String(clamp(show, 0, g.max));
        num.value = show.toFixed(2);
      }
    }
  }

  function renderValueRow(container, name, liveItem, draftFactor) {
    const meta = LT_ROW_META[name] || { kind: "float", label: name, desc: "" };
    const isRgb = meta.kind === "rgb";
    const isAlpha = meta.kind === "alpha";
    const isLive = LT.live.connected && !!liveItem;
    const hasRaw = isLive && liveItem.raw !== null && liveItem.raw !== undefined;
    const rawScalar = isAlpha
      ? (hasRaw && Array.isArray(liveItem.raw) ? Number(liveItem.raw[3]) : null)
      : (!isRgb && hasRaw ? Number(liveItem.raw) : null);
    const drawnScalar = isAlpha
      ? (isLive && Array.isArray(liveItem.drawn) ? Number(liveItem.drawn[3]) : null)
      : (!isRgb && isLive && liveItem.drawn !== null && liveItem.drawn !== undefined ? Number(liveItem.drawn) : null);
    const rawPeak = isRgb && hasRaw && Array.isArray(liveItem.raw)
      ? Math.max(Number(liveItem.raw[0]) || 0, Number(liveItem.raw[1]) || 0, Number(liveItem.raw[2]) || 0)
      : 0;
    const rawIsZero = hasRaw && (isRgb ? rawPeak <= 1e-6 : Math.abs(rawScalar || 0) <= 1e-6);
    const factor = Number(draftFactor);
    const modified = Math.abs(factor - 1.0) > 0.0005;

    let row = container.querySelector('[data-lt-name="' + name + '"]');
    if (!row) {
      const picker = isRgb ? mk("input", { type: "color", className: "lt-picker", title: "Adjust brightness via RGB picker" }) : null;
      const rng = mk("input", { type: "range", min: "0", max: "4", step: "0.05", value: "1" });
      const num = mk("input", { type: "number", className: "lt-num", min: "0", max: "16", step: "0.05", value: "1" });
      const zeroBtn = mk("button", { type: "button", className: "lt-mini zero", title: "Zero (0x)", text: "0" });
      const rstBtn = mk("button", { type: "button", className: "lt-mini rst", title: "Reset to 1.0x", text: "↺" });
      row = mk("div", { className: "lt-srow", dataset: { ltName: name } },
        mk("div", { className: "lt-shead" },
          mk("span", { className: "lt-sname" },
            mk("span", { className: "sun-swatch" }),
            mk("b", { text: meta.label }),
            mk("span", { className: "lt-skey", text: name })
          ),
          mk("span", { className: "rbadges" })
        ),
        mk("div", { className: "lt-sdesc", text: meta.desc }),
        mk("div", { className: "lt-smeta" },
          mk("span", { className: "mleft" }),
          mk("span", { className: "mright" })
        ),
        mk("div", { className: "lt-sctrl" + (isRgb ? " rgb" : "") }, picker, rng, num, zeroBtn, rstBtn)
      );

      guardEdit(rng);
      guardEdit(num);
      if (picker) guardEdit(picker);

      rng.addEventListener("input", () => {
        const ctx = row._ctx;
        if (!ctx) return;
        if (!ctx.useLiveScalar) {
          const f = clamp(Number(rng.value), 0, LT_MAX_FACTOR);
          num.value = f.toFixed(2);
          setDraftFactor(name, f);
        } else {
          const target = Number(rng.value);
          num.value = fmtNum(target);
          setDraftFactor(name, target / ctx.rawScalar);
        }
      });

      num.addEventListener("keydown", e => { if (e.key === "Enter") num.blur(); });
      num.addEventListener("change", () => {
        const ctx = row._ctx;
        if (!ctx) return;
        const typed = Math.max(0, parseFloat(num.value) || 0);
        if (!ctx.useLiveScalar) {
          const f = clamp(typed, 0, LT_MAX_FACTOR);
          num.value = f.toFixed(2);
          if (f > Number(rng.max)) rng.max = String(Math.min(LT_MAX_FACTOR, Math.ceil(f)));
          rng.value = String(clamp(f, 0, Number(rng.max)));
          setDraftFactor(name, f);
        } else {
          const f = clamp(typed / ctx.rawScalar, 0, LT_MAX_FACTOR);
          const actual = ctx.rawScalar * f;
          num.value = fmtNum(actual);
          if (actual > Number(rng.max)) rng.max = String(actual);
          rng.value = String(actual);
          setDraftFactor(name, f);
        }
      });

      if (picker) {
        picker.addEventListener("input", () => {
          const ctx = row._ctx;
          if (!ctx || !ctx.liveItem || !Array.isArray(ctx.liveItem.raw)) return;
          const raw = ctx.liveItem.raw;
          const peak = Math.max(Number(raw[0]) || 0, Number(raw[1]) || 0, Number(raw[2]) || 0, 1.0);
          const normRaw = [raw[0] / peak, raw[1] / peak, raw[2] / peak];
          const baseLum = rgbLum(normRaw);
          if (baseLum <= 1e-6) return;
          const pickedLum = hexToLinLum(picker.value);
          const f = clamp(pickedLum / baseLum, 0, LT_MAX_FACTOR);
          num.value = f.toFixed(2);
          rng.value = String(clamp(f, 0, Number(rng.max)));
          setDraftFactor(name, f);
        });
      }

      zeroBtn.addEventListener("click", () => setDraftFactor(name, 0));
      rstBtn.addEventListener("click", () => setDraftFactor(name, 1.0));
      container.appendChild(row);
    }

    const liveDisabled = isLive && (!hasRaw || rawIsZero);
    const useLiveScalar = isLive && !isRgb && hasRaw && !rawIsZero;
    row._ctx = { liveItem, rawScalar, useLiveScalar };
    row.className = "lt-srow" + (modified ? " mod" : "") + (liveDisabled ? " dim" : "");

    const sunSw = row.querySelector(".sun-swatch");
    sunSw.replaceChildren();
    if (isAlpha && hasRaw) {
      sunSw.appendChild(mk("span", {
        className: "lt-swatch",
        style: { background: rgbToHex(liveItem.drawn || liveItem.raw) },
        title: "Sun RGB " + fmtRgb(liveItem.raw)
      }));
    }

    const badges = row.querySelector(".rbadges");
    badges.replaceChildren();
    const addBadge = (txt, cls) => {
      badges.appendChild(mk("span", { className: "lt-badge" + (cls ? " " + cls : ""), text: txt }));
    };
    if (isLive && !hasRaw) {
      addBadge("inactive here", "warn");
    } else if (isLive && rawIsZero) {
      addBadge("base = 0 (cannot scale)", "warn");
    } else {
      if (isRgb && hasRaw && rawPeak > 1.001) addBadge("HDR " + rawPeak.toFixed(2) + "x");
      addBadge(factor.toFixed(2) + "x", modified ? "mod" : "");
    }
    if (isLive && liveItem.factor !== undefined && Math.abs(Number(liveItem.factor) - factor) > 0.01) {
      addBadge("game " + Number(liveItem.factor).toFixed(2) + "x");
    }

    const mleft = row.querySelector(".mleft");
    const mright = row.querySelector(".mright");
    if (!isLive) {
      mleft.textContent = "config factor: " + factor.toFixed(2) + "x (offline)";
      mright.textContent = isRgb ? "scales brightness · hue needs Longshot RGB" : (meta.group ? "group: " + meta.group : "");
    } else if (!hasRaw) {
      mleft.textContent = "not queried in this area";
      mright.textContent = "";
    } else if (isRgb) {
      const rawHex = rgbToHex(liveItem.raw);
      const drawnHex = rgbToHex(liveItem.drawn || liveItem.raw);
      mleft.replaceChildren(
        document.createTextNode("base "),
        mk("span", { className: "lt-swatch sm", style: { background: rawHex } }),
        document.createTextNode(" " + fmtRgb(liveItem.raw) + " -> "),
        mk("span", { className: "lt-swatch sm", style: { background: drawnHex } }),
        document.createTextNode(" " + fmtRgb(liveItem.drawn))
      );
      mright.textContent = "scales brightness · hue needs Longshot RGB";
    } else if (isAlpha) {
      mleft.textContent = "base " + fmtNum(rawScalar) + " -> drawn " + fmtNum(drawnScalar);
      mright.textContent = "sun rgb " + fmtRgb(liveItem.raw);
    } else {
      mleft.textContent = "base " + fmtNum(rawScalar) + " -> drawn " + fmtNum(drawnScalar);
      mright.textContent = meta.group ? "group: " + meta.group : "";
    }

    const rng = row.querySelector('input[type="range"]');
    const num = row.querySelector(".lt-num");
    const picker = row.querySelector(".lt-picker");
    const zeroBtn = row.querySelector(".zero");
    const rstBtn = row.querySelector(".rst");

    rng.disabled = liveDisabled;
    num.disabled = liveDisabled;
    if (picker) picker.disabled = !isLive || liveDisabled;
    zeroBtn.disabled = liveDisabled;
    rstBtn.disabled = !modified;

    if (LT.activeEdit === 0) {
      if (useLiveScalar) {
        const curDrawn = drawnScalar !== null ? drawnScalar : rawScalar * factor;
        const maxSlider = Math.max(rawScalar * 4, curDrawn || 0);
        const step = smartStep(rawScalar);
        rng.min = "0";
        rng.max = String(maxSlider);
        rng.step = String(step);
        rng.value = String(curDrawn);
        num.min = "0";
        num.max = String(rawScalar * LT_MAX_FACTOR);
        num.step = String(step);
        num.value = fmtNum(curDrawn);
      } else {
        rng.min = "0";
        rng.max = String(Math.max(4, Math.ceil(factor)));
        rng.step = "0.05";
        rng.value = String(factor);
        num.min = "0";
        num.max = String(LT_MAX_FACTOR);
        num.step = "0.05";
        num.value = factor.toFixed(2);
        if (picker && isLive && hasRaw) {
          picker.value = rgbToHex(liveItem.drawn || liveItem.raw);
        }
      }
    }
  }

  function renderAllRows() {
    if (!LT.draftConfig) return;
    renderGroups();
    const factors = getActiveFactorMap(LT.draftConfig, LT.selectedArea, LT.selectedPalette);
    const liveMap = liveRowMap();
    const coreBox = byId("lt-core-rows");
    const fogBox = byId("lt-fog-rows");
    if (coreBox) {
      for (const name of LT_CORE_ORDER) {
        const f = name in factors ? Number(factors[name]) : 1.0;
        renderValueRow(coreBox, name, liveMap[name] || null, f);
      }
    }
    if (fogBox) {
      for (const name of LT_FOG_ORDER) {
        const f = name in factors ? Number(factors[name]) : 1.0;
        renderValueRow(fogBox, name, liveMap[name] || null, f);
      }
    }
  }

  async function loadConfig() {
    try {
      const res = await apiJson("/api/lighting/config");
      LT.savedConfig = extractConfig(res);
      LT.draftConfig = cloneJson(LT.savedConfig);
      LT.configPath = res.path || "";
      LT.editable = !!res.editable;
      LT.configLoaded = true;
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      updateSaveBar();
      setStatus("loaded " + (LT.configPath || "darkness_config.json"), "");
    } catch (e) {
      setStatus("could not load darkness_config.json: " + (e.message || e), "bad");
    }
  }

  async function pollLive() {
    if (LT.polling) return;
    LT.polling = true;
    try {
      const p = currentPidNum();
      const url = p ? ("/api/lighting/live?pid=" + p) : "/api/lighting/live";
      const res = await apiJson(url);
      LT.live = {
        connected: !!res.connected,
        reason: res.reason || "",
        games: Array.isArray(res.games) ? res.games : [],
        targetPid: res.targetPid ?? null,
        pid: res.pid ?? null,
        map: res.map || "",
        have: !!res.have,
        frame: res.frame || 0,
        palettes: Array.isArray(res.palettes) ? res.palettes : [],
        values: Array.isArray(res.values) ? res.values : []
      };
      renderLiveHeader();
      if (LT.draftConfig && LT.activeEdit === 0) renderAllRows();
    } catch (e) {
      LT.live.connected = false;
      LT.live.reason = e.message || String(e);
      renderLiveHeader();
    } finally {
      LT.polling = false;
    }
  }

  function updateHandsField() {
    if (!LT.draftConfig) return;
    const maxEl = byId("lt-hands-max");
    const intEl = byId("lt-hands-interval");
    if (!maxEl || !intEl) return;
    const defH = defaultHandsOf(LT.draftConfig);
    const maxRaw = String(maxEl.value || "").trim();
    const intRaw = String(intEl.value || "").trim();
    if (LT.selectedArea === "default") {
      const m = Math.max(0, Math.round(parseFloat(maxRaw) || 0));
      const iv = Math.max(1, Math.round(parseFloat(intRaw) || 1));
      LT.draftConfig.default.hands = { max_active: m, interval_frames: iv };
      maxEl.value = String(m);
      intEl.value = String(iv);
    } else {
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry) return;
      if (!maxRaw && !intRaw) {
        delete entry.hands;
      } else {
        const m = maxRaw ? Math.max(0, Math.round(parseFloat(maxRaw) || 0)) : (entry.hands ? entry.hands.max_active : defH.max_active);
        const iv = intRaw ? Math.max(1, Math.round(parseFloat(intRaw) || 1)) : (entry.hands ? entry.hands.interval_frames : defH.interval_frames);
        entry.hands = { max_active: m, interval_frames: iv };
        maxEl.value = String(m);
        intEl.value = String(iv);
      }
      const clr = byId("lt-hands-clear");
      if (clr) clr.disabled = !entry.hands;
    }
    updateSaveBar();
  }

  function buildDom() {
    if (LT.built) return;
    const root = byId("panel-lighting");
    if (!root) return;
    LT.built = true;

    const dhSel = mk("select", { id: "lt-dead-hands-select", title: "Dead Hand count or Linked Safe" },
      ...LT_DEAD_HAND_OPTIONS.map(o => mk("option", { value: o.value, text: o.label }))
    );

    const tierBtns = LT_TIERS.map(t => mk("button", {
      type: "button",
      className: t.key === LT.previewTier ? "on" : "",
      dataset: { ltTier: t.key },
      text: t.label
    }));

    const wrap = mk("div", { className: "lt-wrap" },
      mk("div", { className: "rc-bar" },
        mk("div", { className: "rc-row" },
          mk("strong", { text: "Lighting & Extra Darkness" }),
          mk("span", { id: "lt-dot", className: "rc-dot" }),
          mk("span", { id: "lt-conn", className: "rc-msg", text: "checking game..." }),
          mk("select", { id: "lt-pid-select", title: "Select Longshot PID" },
            mk("option", { value: "", text: "Auto" })
          ),
          mk("button", { id: "lt-refresh-live", type: "button", text: "Refresh Live" })
        ),
        mk("span", { id: "lt-status", className: "rc-msg", text: "idle" })
      ),
      mk("div", { id: "lt-offline-banner", className: "lt-banner", hidden: true }),
      mk("div", { className: "rc-card" },
        mk("div", { className: "rc-row", style: { justifyContent: "space-between" } },
          mk("strong", { text: "Blended Palettes" }),
          mk("button", { id: "lt-jump-live", type: "button", className: "dt-linkbtn", disabled: true, text: "Jump to live area" })
        ),
        mk("div", { id: "lt-pals", className: "lt-pals" })
      ),
      mk("div", { className: "rc-card" },
        mk("div", { className: "rc-row", style: { justifyContent: "space-between" } },
          mk("div", { className: "rc-row" },
            mk("label", { className: "lt-lbl" }, "Area ", mk("select", { id: "lt-area-select" })),
            mk("label", { className: "lt-lbl" }, "Override ", mk("select", { id: "lt-pal-select" })),
            mk("button", { id: "lt-add-pal-btn", type: "button", text: "+ Add Override" }),
            mk("button", { id: "lt-rm-pal-btn", type: "button", disabled: true, text: "Remove Override" }),
            mk("label", { className: "lt-chk" }, mk("input", { id: "lt-storm-chk", type: "checkbox" }), " Thunderstorm outdoors (storm)")
          ),
          mk("span", { id: "lt-dirty-badge", className: "lt-badge ok", text: "Saved" })
        ),
        mk("div", { className: "rc-row" },
          mk("label", { className: "lt-lbl" }, "Size Tier ", dhSel),
          mk("label", { className: "lt-lbl" }, "Cursed By ", mk("select", { id: "lt-cursed-by-select", disabled: true })),
          mk("label", { className: "lt-lbl" }, "Spooky BGM ", mk("select", { id: "lt-bgm-select", disabled: true })),
          mk("label", { className: "lt-lbl" }, "Hands Max ", mk("input", { id: "lt-hands-max", type: "number", className: "lt-num", min: "0", max: "20", step: "1", style: { width: "68px" } })),
          mk("label", { className: "lt-lbl" }, "Interval (f) ", mk("input", { id: "lt-hands-interval", type: "number", className: "lt-num", min: "1", max: "3600", step: "30", style: { width: "80px" } })),
          mk("button", { id: "lt-hands-clear", type: "button", disabled: true, text: "Use Default Hands" })
        ),
        mk("div", { id: "lt-add-pal-row", className: "rc-row", hidden: true },
          mk("input", { id: "lt-add-pal-input", type: "text", placeholder: "Palette name (e.g. KokiriForest_Night)...", style: { width: "260px" } }),
          mk("button", { id: "lt-add-pal-ok", type: "button", className: "on", text: "Add" }),
          mk("button", { id: "lt-add-pal-cancel", type: "button", text: "Cancel" })
        ),
        mk("div", { id: "lt-area-meta", className: "rc-msg" }),
        mk("div", { className: "rc-row" },
          mk("button", { id: "lt-save-btn", type: "button", className: "warpbtn", disabled: true, text: "Save to darkness_config.json" }),
          mk("button", { id: "lt-revert-btn", type: "button", disabled: true, text: "Revert" }),
          mk("button", { id: "lt-apply-saved-btn", type: "button", className: "dt-linkbtn", disabled: true, text: "Apply saved area to game" }),
          mk("button", { id: "lt-reset-game-btn", type: "button", disabled: true, text: "Reset game (1x)" }),
          mk("span", { id: "lt-config-path", className: "rc-msg", style: { marginLeft: "auto" } })
        )
      ),
      mk("div", { className: "rc-card" },
        mk("div", { className: "rc-row", id: "lt-tier-bar" },
          mk("strong", { text: "Tier Preview" }),
          ...tierBtns,
          mk("span", { id: "lt-tier-summary", className: "rc-msg", style: { marginLeft: "8px" } })
        )
      ),
      mk("div", { className: "rc-card" },
        mk("div", { className: "rc-row" },
          mk("strong", { text: "Quick Presets" }),
          mk("button", { type: "button", dataset: { ltPreset: "reset" }, text: "Reset (1x)" }),
          mk("button", { type: "button", dataset: { ltPreset: "nosun" }, text: "No Sun" }),
          mk("button", { type: "button", dataset: { ltPreset: "moody" }, className: "on", text: "Moody Dark" }),
          mk("button", { type: "button", dataset: { ltPreset: "pitch" }, text: "Pitch Black" }),
          mk("span", { style: { flex: "1" } }),
          mk("strong", { text: "Time" }),
          mk("button", { type: "button", dataset: { ltHour: "6" }, disabled: true, text: "Dawn 6h" }),
          mk("button", { type: "button", dataset: { ltHour: "12" }, disabled: true, text: "Noon 12h" }),
          mk("button", { type: "button", dataset: { ltHour: "18" }, disabled: true, text: "Dusk 18h" }),
          mk("button", { type: "button", dataset: { ltHour: "0" }, disabled: true, text: "Night 0h" })
        )
      ),
      mk("div", { className: "lt-sec", text: "Quick Groups (Multiplier)" }),
      mk("div", { id: "lt-groups", className: "lt-grid" }),
      mk("div", { className: "lt-sec", text: "Core Lighting & Sky" }),
      mk("div", { id: "lt-core-rows", className: "lt-grid" }),
      mk("div", { className: "lt-sec", text: "Distance & Volumetric Fog" }),
      mk("div", { id: "lt-fog-rows", className: "lt-grid" })
    );

    root.replaceChildren(wrap);

    byId("lt-pid-select").addEventListener("change", e => {
      LT.selectedPid = e.target.value || "";
      pollLive();
    });
    byId("lt-refresh-live").addEventListener("click", pollLive);

    byId("lt-jump-live").addEventListener("click", e => {
      const area = e.currentTarget.dataset.area;
      if (!area) return;
      LT.selectedArea = area;
      LT.selectedPalette = "";
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      syncHash();
    });

    byId("lt-area-select").addEventListener("change", e => {
      LT.selectedArea = e.target.value || "default";
      LT.selectedPalette = "";
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      syncHash();
    });

    byId("lt-pal-select").addEventListener("change", e => {
      LT.selectedPalette = e.target.value || "";
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
    });

    byId("lt-dead-hands-select").addEventListener("change", e => {
      if (LT.selectedArea === "default") return;
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry) return;
      const nextDh = Math.max(0, Math.min(3, Number(e.target.value) || 0));
      if (nextDh === 0) {
        const dependents = areasLinkedTo(LT.draftConfig, LT.selectedArea);
        if (dependents.length) {
          setStatus("cannot set to Linked Safe while cursed_by points here (" + dependents.join(", ") + ")", "bad");
          e.target.value = String(Number(entry.dead_hands ?? 1));
          return;
        }
        const hosts = hostAreasList(LT.draftConfig, LT.selectedArea);
        if (!hosts.length) {
          setStatus("no host area available for cursed_by", "bad");
          e.target.value = String(Number(entry.dead_hands ?? 1));
          return;
        }
        entry.dead_hands = 0;
        if (!entry.cursed_by || !hosts.some(([hk]) => hk === entry.cursed_by)) {
          entry.cursed_by = hosts[0][0];
        }
      } else {
        entry.dead_hands = nextDh;
        delete entry.cursed_by;
      }
      renderAreaSelectors();
      renderTierBar();
      updateSaveBar();
    });

    byId("lt-cursed-by-select").addEventListener("change", e => {
      if (LT.selectedArea === "default") return;
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry || Number(entry.dead_hands ?? 1) !== 0) return;
      const val = String(e.target.value || "").trim();
      if (val) entry.cursed_by = val;
      renderAreaSelectors();
      renderTierBar();
      updateSaveBar();
    });

    byId("lt-bgm-select").addEventListener("change", e => {
      if (LT.selectedArea === "default") return;
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry) return;
      entry.bgm = e.target.value || "auto";
      updateSaveBar();
    });

    const handsMaxEl = byId("lt-hands-max");
    const handsIntEl = byId("lt-hands-interval");
    guardEdit(handsMaxEl);
    guardEdit(handsIntEl);
    handsMaxEl.addEventListener("change", updateHandsField);
    handsIntEl.addEventListener("change", updateHandsField);
    byId("lt-hands-clear").addEventListener("click", () => {
      if (LT.selectedArea === "default") return;
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry) return;
      delete entry.hands;
      renderAreaSelectors();
      updateSaveBar();
    });

    byId("lt-add-pal-btn").addEventListener("click", () => {
      const row = byId("lt-add-pal-row");
      const inp = byId("lt-add-pal-input");
      if (!row || !inp) return;
      const firstLive = LT.live.connected && LT.live.palettes && LT.live.palettes[0];
      if (firstLive && (firstLive.res || firstLive.name)) {
        inp.value = stripPalettePrefix(firstLive.res || firstLive.name);
      } else {
        inp.value = "";
      }
      row.hidden = false;
      inp.focus();
    });

    byId("lt-add-pal-cancel").addEventListener("click", () => {
      const row = byId("lt-add-pal-row");
      if (row) row.hidden = true;
    });

    byId("lt-add-pal-ok").addEventListener("click", () => {
      const inp = byId("lt-add-pal-input");
      const row = byId("lt-add-pal-row");
      const name = String((inp && inp.value) || "").trim();
      if (!name || LT.selectedArea === "default") return;
      const area = getEntry(LT.draftConfig, LT.selectedArea);
      if (!area) return;
      if (!area.palette_overrides) area.palette_overrides = {};
      if (!area.palette_overrides[name]) area.palette_overrides[name] = {};
      LT.selectedPalette = name;
      if (row) row.hidden = true;
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      updateSaveBar();
    });

    byId("lt-rm-pal-btn").addEventListener("click", () => {
      if (LT.selectedArea === "default" || !LT.selectedPalette) return;
      const area = getEntry(LT.draftConfig, LT.selectedArea);
      if (area && area.palette_overrides) {
        delete area.palette_overrides[LT.selectedPalette];
      }
      LT.selectedPalette = "";
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      updateSaveBar();
    });

    byId("lt-storm-chk").addEventListener("change", e => {
      const entry = getEntry(LT.draftConfig, LT.selectedArea);
      if (!entry) return;
      entry.storm = !!e.target.checked;
      updateSaveBar();
    });

    byId("lt-save-btn").addEventListener("click", saveConfig);
    byId("lt-revert-btn").addEventListener("click", revertConfig);
    byId("lt-apply-saved-btn").addEventListener("click", applySavedAreaToGame);
    byId("lt-reset-game-btn").addEventListener("click", resetGameOnly);

    for (const btn of root.querySelectorAll("[data-lt-tier]")) {
      btn.addEventListener("click", () => applyTierPreview(btn.dataset.ltTier));
    }
    for (const btn of root.querySelectorAll("[data-lt-preset]")) {
      btn.addEventListener("click", () => applyPreset(btn.dataset.ltPreset));
    }
    for (const btn of root.querySelectorAll("[data-lt-hour]")) {
      btn.addEventListener("click", () => setGameTime(Number(btn.dataset.ltHour)));
    }
  }

  function syncHash() {
    if (typeof window !== "undefined" && window.DevTools && window.DevTools.currentTab() === "lighting") {
      window.DevTools.syncHash(false);
    }
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (LT.selectedArea && LT.selectedArea !== "default") p.set("area", LT.selectedArea);
    return p.toString();
  }

  function applyHash(params) {
    const p = params instanceof URLSearchParams ? params : new URLSearchParams(String(params || ""));
    const area = (p.get("area") || "").trim();
    if (area) LT.selectedArea = area;
    open();
  }

  function open() {
    buildDom();
    LT.isOpen = true;
    if (!LT.configLoaded) loadConfig();
    else {
      renderAreaSelectors();
      renderTierBar();
      renderAllRows();
      updateSaveBar();
    }
    pollLive();
    if (!LT.pollHandle) {
      LT.pollHandle = setInterval(() => {
        if (LT.isOpen && LT.activeEdit === 0) pollLive();
      }, LT_POLL_MS);
    }
  }

  function close() {
    LT.isOpen = false;
    if (LT.pollHandle) {
      clearInterval(LT.pollHandle);
      LT.pollHandle = null;
    }
  }

  if (typeof window !== "undefined") {
    window.LightingStudio = {
      open,
      close,
      applyHash,
      getHashParams,
      computeTierFactors,
      _state: LT
    };
  }
})();
