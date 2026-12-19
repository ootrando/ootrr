(function () {
  "use strict";
  const STORAGE_SAVED = "ootrr_map_queries_v1";
  const STORAGE_OVERRIDES = "ootrr_map_preset_overrides_v1";
  const STORAGE_LAYERS = "ootrr_map_layers_v1";
  const STORAGE_ISOLATE = "ootrr_map_layers_isolate_v1";
  const LAYER_PALETTE = ["#ff6b6b", "#4ade80", "#38bdf8", "#facc15", "#c084fc", "#fb923c", "#f472b6", "#2dd4bf", "#a3e635", "#818cf8"];
  const PRESET_GROUPS = [
    { id: "ootrr", label: "OOTRR Shuffled Locations (incl. Enemies)" },
    { id: "other_rando", label: "Other OoT Rando Types (in Remake)" },
    { id: "explore", label: "Exploration / Owl Object Map Presets" }
  ];
  const BUILTIN_PRESETS = [
    { id: "chests", group: "ootrr", label: "Chests", query: "name:Obj_TBox_* OR name:Obj_HrlCity_Shop_TBox_*", color: "#ffd23f" },
    { id: "pots", group: "ootrr", label: "Pots", query: "name:Obj_Pot_*", color: "#f59e0b" },
    { id: "flying_pots", group: "ootrr", label: "Flying Pots", query: "name:Enemy_FlyingPot*", color: "#fb923c" },
    { id: "crates", group: "ootrr", label: "Crates", query: "name:Obj_BrokenBox_*", color: "#d97706" },
    { id: "beehives", group: "ootrr", label: "Beehives", query: "name:Obj_Kokiri_Beehive*", color: "#eab308" },
    { id: "rocks", group: "ootrr", label: "Rocks (Liftable)", query: "name:Obj_LiftRock*", color: "#a8a29e" },
    { id: "grass", group: "ootrr", label: "Grass", query: "name:Obj_Plant_Grass*", color: "#4ade80" },
    { id: "gold_skulltulas", group: "ootrr", label: "Gold Skulltulas", query: "name:Enemy_Skulltula_Gold*", color: "#facc15" },
    { id: "business_scrubs", group: "ootrr", label: "Business Scrubs", query: "name:Enemy_Scrub_Business*", color: "#84cc16" },
    { id: "cows", group: "ootrr", label: "Cows", query: "name:Animal_Cow*", color: "#f8fafc" },
    { id: "hearts", group: "ootrr", label: "Freestanding Hearts", query: "name:Obj_Heart* OR name:HeartPieceAnchor* OR name:Obj_GerudoValley_Heart_Piece*", color: "#fb7185" },
    { id: "rupees", group: "ootrr", label: "Freestanding Rupees", query: "name:Obj_Rupee*", color: "#34d399" },
    { id: "silver_rupees", group: "ootrr", label: "Silver Rupees", query: "name:Obj_Rupee_Silver* OR name:Obj_RupeeToken_Silver*", color: "#7ce8ff" },
    { id: "small_keys", group: "ootrr", label: "Small Keys", query: "name:Obj_Dungeon_SmallKey*", color: "#fde047" },
    { id: "shops", group: "ootrr", label: "Shops & Merchants", query: "tag=shops OR tag=merchants OR name:Obj_Shop_*", color: "#c084fc" },
    { id: "enemies", group: "ootrr", label: "Enemies (All)", query: "name:Enemy_*", color: "#ff4d4d" },
    { id: "bosses", group: "ootrr", label: "Bosses & Minibosses", query: "name:Enemy_DungeonBoss_* OR name:Enemy_MiddleBoss_*", color: "#ef4444" },
    { id: "trees", group: "other_rando", label: "Trees", query: "name:Obj_Tree*", color: "#10b981" },
    { id: "gossip_stones", group: "other_rando", label: "Gossip Stones", query: "name:Obj_GossipStone*", color: "#a78bfa" },
    { id: "fairies", group: "other_rando", label: "Fairies", query: "name:Obj_Fairy* OR name:FairySpirit*", color: "#f472b6" },
    { id: "butterflies", group: "other_rando", label: "Butterflies", query: "name:Animal_Butterfly*", color: "#fbbf24" },
    { id: "frogs", group: "other_rando", label: "Frogs", query: "name:Animal_Frog*", color: "#22c55e" },
    { id: "fish", group: "other_rando", label: "Fish", query: "name:Animal_Fish*", color: "#38bdf8" },
    { id: "cuccos", group: "other_rando", label: "Cuccos", query: "name:Animal_Cucco* OR name:Animal_SuperCucco* OR name:Animal_FlockCucco*", color: "#fed7aa" },
    { id: "bean_spots", group: "other_rando", label: "Magic Bean Spots", query: "name:Obj_Plant_MagicBean*", color: "#65a30d" },
    { id: "all_skulltulas", group: "other_rando", label: "All Skulltulas", query: "name:Enemy_Skulltula* OR name:Enemy_Skullwalltula*", color: "#d17bff" },
    { id: "all_scrubs", group: "other_rando", label: "All Scrubs", query: "name:Enemy_Scrub*", color: "#4d7c0f" },
    { id: "great_fairies", group: "other_rando", label: "Triforce & Fairy Marks", query: "name:Obj_TriForcePoint*", color: "#e879f9" },
    { id: "poes", group: "other_rando", label: "Poes & Poe Sisters", query: "name:Enemy_Poe* OR name:Enemy_MiddleBoss_Poe_* OR name:Obj_Spirit_Poe*", color: "#818cf8" },
    { id: "start_pos", group: "explore", label: "Start Positions", query: "name=StartPos", color: "#39ff88" },
    { id: "warps", group: "explore", label: "Warp Points", query: "name:Obj_WarpPoint*", color: "#22d3ee" },
    { id: "doors", group: "explore", label: "Doors & Shutters", query: "kind=door", color: "#60a5fa" },
    { id: "switches", group: "explore", label: "Switches & Torches", query: "name:Obj_Switch*", color: "#f97316" },
    { id: "bomb_flowers", group: "explore", label: "Bomb Flowers", query: "name:Obj_BombFlower*", color: "#fb923c" },
    { id: "bombables", group: "explore", label: "Bombable Rocks & Walls", query: "name:Obj_BrokenRock* OR name:WallCrack*", color: "#fca5a5" },
    { id: "signs", group: "explore", label: "Signs & Stones", query: "name:Obj_*SignBoard*", color: "#cbd5e1" },
    { id: "npcs", group: "explore", label: "NPCs", query: "name:Npc_*", color: "#93c5fd" },
    { id: "triggers", group: "explore", label: "Triggers & Areas", query: "kind=trigger", color: "#38bdf8" },
    { id: "airwalls", group: "explore", label: "Invisible Walls", query: "kind=airwall", color: "#c77dd8" },
    { id: "ocarina", group: "explore", label: "Ocarina & Song Spots", query: "name:OcarinaPoint* OR name:SongOfThe*SensorActor OR name:Obj_SongOfTime* OR name:FairySpirit_AppearPoint_*Song OR name:Obj_TriForcePoint*", color: "#67e8f9" },
    { id: "ootrr_named", group: "explore", label: "OOTRR Data Checks", query: "tag=named", color: "#3cff9a" }
  ];
  const OPERATOR_HELP = [
    ["=term / field=val", "Exact full-field match (e.g. =Obj_Pot_A_01, =\"Fire Keese\", kind=enemy)"],
    ["\"exact text\"", "Match an exact phrase across all actor names, drops, and metadata"],
    ["a OR b", "Match either term (also accepts |)"],
    ["NOT a / -a", "Exclude matching actors"],
    ["(a OR b) c", "Group boolean expressions with parentheses"],
    ["Obj_Plant_*", "Wildcard matching (* for any text, ? for one character)"],
    ["hash:167579 / hash:0x...", "Match decimal or hexadecimal placement hash"],
    ["map:Kokiri", "Match map name or area"],
    ["kind:enemy / kind:chest", "Match actor category or OOTRR data kind"],
    ["name:Gohma", "Match Gyaml, localized RomFS name, Banc name, or OOTRR name"],
    ["drop:Rupee", "Match DropActor, DropTable, vanilla item, or placed item"],
    ["tag:gold / tag:pots", "Match map tags, data filters, or Static/Dynamic file"]
  ];

  const FIELDS = new Set(["hash", "map", "kind", "name", "drop", "tag", "file"]);
  const listeners = [];

  function readStore(key, fallback) {
    try {
      const raw = typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
      return raw ? JSON.parse(raw) : fallback;
    } catch {
      return fallback;
    }
  }

  function writeStore(key, val) {
    try {
      if (typeof localStorage !== "undefined") localStorage.setItem(key, JSON.stringify(val));
    } catch {}
  }

  function normColor(c, idx) {
    const s = String(c || "").trim();
    if (/^#[0-9a-fA-F]{6}$/.test(s)) return s.toLowerCase();
    if (/^#[0-9a-fA-F]{3}$/.test(s)) return "#" + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
    return LAYER_PALETTE[(idx || 0) % LAYER_PALETTE.length];
  }

  function makeId(prefix) {
    return prefix + "_" + Date.now().toString(36) + "_" + Math.random().toString(36).slice(2, 7);
  }

  function unquote(v) {
    if (v.length >= 2 && v.startsWith("\"") && v.endsWith("\"")) {
      return { val: v.slice(1, -1).replace(/\\"/g, "\""), quoted: true };
    }
    return { val: v, quoted: false };
  }

  function tokenize(raw) {
    const s = String(raw || "");
    const out = [];
    let i = 0;
    while (i < s.length) {
      while (i < s.length && /\s/.test(s[i])) i++;
      if (i >= s.length) break;
      const ch = s[i];
      if (ch === "(" || ch === ")") {
        out.push({ t: ch });
        i++;
        continue;
      }
      if (ch === "|") {
        if (s[i + 1] === "|") i += 2;
        else i++;
        out.push({ t: "OR" });
        continue;
      }
      if (ch === "&" && s[i + 1] === "&") {
        i += 2;
        out.push({ t: "AND" });
        continue;
      }
      if (ch === "\"") {
        i++;
        let val = "";
        while (i < s.length && s[i] !== "\"") {
          if (s[i] === "\\" && i + 1 < s.length) {
            val += s[i + 1];
            i += 2;
          } else {
            val += s[i++];
          }
        }
        if (i < s.length && s[i] === "\"") i++;
        if (val.length) out.push({ t: "TERM", field: "", val, quoted: true, exact: false });
        continue;
      }
      if (ch === "-" && i + 1 < s.length && !/\s/.test(s[i + 1])) {
        out.push({ t: "NOT" });
        i++;
        continue;
      }
      let start = i;
      while (i < s.length && !/\s/.test(s[i]) && s[i] !== "(" && s[i] !== ")" && s[i] !== "|") {
        if (s[i] === "\"") {
          i++;
          while (i < s.length && s[i] !== "\"") {
            if (s[i] === "\\" && i + 1 < s.length) i += 2;
            else i++;
          }
          if (i < s.length) i++;
        } else {
          i++;
        }
      }
      const word = s.slice(start, i);
      if (word === "OR") { out.push({ t: "OR" }); continue; }
      if (word === "AND") { out.push({ t: "AND" }); continue; }
      if (word === "NOT") { out.push({ t: "NOT" }); continue; }
      if (word.startsWith("=")) {
        const rest = word.slice(1);
        if (rest.length) {
          const u = unquote(rest);
          if (u.val.length) out.push({ t: "TERM", field: "", val: u.val, quoted: u.quoted, exact: true });
        }
        continue;
      }
      const colon = word.indexOf(":");
      const eq = word.indexOf("=");
      if (eq > 0 && (colon < 0 || eq < colon)) {
        const f = word.slice(0, eq).toLowerCase();
        if (FIELDS.has(f)) {
          const u = unquote(word.slice(eq + 1));
          if (u.val.length) out.push({ t: "TERM", field: f, val: u.val, quoted: u.quoted, exact: true });
          continue;
        }
      }
      if (colon > 0) {
        const f = word.slice(0, colon).toLowerCase();
        if (FIELDS.has(f)) {
          const u = unquote(word.slice(colon + 1));
          if (u.val.length) out.push({ t: "TERM", field: f, val: u.val, quoted: u.quoted, exact: false });
          continue;
        }
      }
      out.push({ t: "TERM", field: "", val: word, quoted: false, exact: false });
    }
    return out;
  }

  function parseQuery(raw) {
    const toks = tokenize(raw);
    if (!toks.length) return null;
    let pos = 0;
    const peek = () => toks[pos] || null;
    const take = () => toks[pos++] || null;

    function parseOr() {
      let left = parseAnd();
      while (peek() && peek().t === "OR") {
        take();
        const right = parseAnd();
        if (left && right) left = { op: "OR", left, right };
        else left = left || right;
      }
      return left;
    }

    function parseAnd() {
      let left = parseNot();
      while (peek() && peek().t !== "OR" && peek().t !== ")") {
        if (peek().t === "AND") take();
        const right = parseNot();
        if (left && right) left = { op: "AND", left, right };
        else left = left || right;
      }
      return left;
    }

    function parseNot() {
      if (peek() && peek().t === "NOT") {
        take();
        const inner = parseNot();
        return inner ? { op: "NOT", expr: inner } : null;
      }
      return parsePrimary();
    }

    function parsePrimary() {
      const tok = peek();
      if (!tok) return null;
      if (tok.t === "(") {
        take();
        const inner = parseOr();
        if (peek() && peek().t === ")") take();
        return inner;
      }
      if (tok.t === "TERM") {
        take();
        const lower = tok.val.toLowerCase();
        const exact = !!tok.exact;
        const wild = !tok.quoted && !exact && (lower.includes("*") || lower.includes("?"));
        return { op: "TERM", field: tok.field, val: lower, quoted: tok.quoted, exact, wild };
      }
      take();
      return null;
    }

    return parseOr();
  }

  function wildMatch(text, pat) {
    let ti = 0, pi = 0, star = -1, match = 0;
    while (ti < text.length) {
      if (pi < pat.length && (pat[pi] === "?" || pat[pi] === text[ti])) {
        ti++;
        pi++;
      } else if (pi < pat.length && pat[pi] === "*") {
        star = pi++;
        match = ti;
      } else if (star !== -1) {
        pi = star + 1;
        ti = ++match;
      } else {
        return false;
      }
    }
    while (pi < pat.length && pat[pi] === "*") pi++;
    return pi === pat.length;
  }

  function matchSingle(hay, term) {
    if (!hay) return false;
    if (term.exact) return hay === term.val;
    if (term.wild) return wildMatch(hay, term.val);
    return hay.includes(term.val);
  }

  function matchList(list, term) {
    for (let i = 0; i < list.length; i++) {
      if (matchSingle(list[i], term)) return true;
    }
    return false;
  }

  function stripHexZeros(s) {
    if (!s) return "";
    const out = s.replace(/^0+/, "");
    return out.length ? out : "0";
  }

  function hashToHex(h) {
    const s = String(h || "").trim();
    if (!s || !/^\d+$/.test(s)) return "";
    try {
      return "0x" + BigInt(s).toString(16).padStart(16, "0");
    } catch {
      return "";
    }
  }

  function evalTerm(term, ctx) {
    if (term.field === "hash") {
      const qNo = term.val.startsWith("0x") ? term.val.slice(2) : term.val;
      const qTrim = qNo ? stripHexZeros(qNo) : "";
      const h = ctx.hash || "";
      const hx = ctx.hex || "";
      const hxShort = ctx.hexShort || "";
      const hxNo = hx.startsWith("0x") ? hx.slice(2) : hx;
      const hxTrim = hxNo ? stripHexZeros(hxNo) : "";
      if (term.exact) {
        return (h.length > 0 && h === term.val)
          || (hx.length > 0 && hx === term.val)
          || (hxShort.length > 0 && hxShort === term.val)
          || (qTrim.length > 0 && hxTrim.length > 0 && hxTrim === qTrim);
      }
      if (term.wild) {
        return wildMatch(h, term.val)
          || wildMatch(hx, term.val)
          || (hxShort.length > 0 && wildMatch(hxShort, term.val))
          || (qNo.length > 0 && hxNo.length > 0 && wildMatch(hxNo, qNo))
          || (qTrim.length > 0 && hxTrim.length > 0 && wildMatch(hxTrim, qTrim));
      }
      return h.includes(term.val)
        || hx.includes(term.val)
        || (hxShort.length > 0 && hxShort.includes(term.val))
        || (qNo.length > 0 && hxNo.includes(qNo))
        || (qTrim.length > 0 && hxTrim.includes(qTrim));
    }
    if (term.field === "map") return matchList(ctx.maps, term);
    if (term.field === "kind") return matchList(ctx.kinds, term);
    if (term.field === "name") return matchList(ctx.names, term);
    if (term.field === "drop") return matchList(ctx.drops, term);
    if (term.field === "tag") return matchList(ctx.tags, term);
    if (term.field === "file") return matchList(ctx.files, term);
    if (term.exact) {
      return matchList(ctx.names, term) || matchList(ctx.drops, term) || matchList(ctx.kinds, term) || matchList(ctx.maps, term) || matchList(ctx.tags, term) || matchList(ctx.files, term) || (ctx.hash.length > 0 && ctx.hash === term.val) || (ctx.hex.length > 0 && ctx.hex === term.val) || (ctx.hexShort.length > 0 && ctx.hexShort === term.val);
    }
    if (term.wild) {
      return matchList(ctx.names, term) || matchList(ctx.drops, term) || matchList(ctx.kinds, term) || matchList(ctx.maps, term) || matchList(ctx.tags, term) || wildMatch(ctx.hash, term.val) || wildMatch(ctx.hex, term.val) || (ctx.hexShort.length > 0 && wildMatch(ctx.hexShort, term.val));
    }
    return ctx.all.includes(term.val);
  }

  function evalQuery(ast, ctx) {
    if (!ast) return true;
    if (ast.op === "AND") return evalQuery(ast.left, ctx) && evalQuery(ast.right, ctx);
    if (ast.op === "OR") return evalQuery(ast.left, ctx) || evalQuery(ast.right, ctx);
    if (ast.op === "NOT") return !evalQuery(ast.expr, ctx);
    return evalTerm(ast, ctx);
  }

  function makeContext(opts) {
    const norm = arr => (arr || []).filter(Boolean).map(x => String(x).toLowerCase());
    const hash = String(opts.hash || "").toLowerCase();
    const hex = (opts.hex || hashToHex(opts.hash)).toLowerCase();
    const hexNo = hex.startsWith("0x") ? hex.slice(2) : hex;
    const hexShort = hexNo ? "0x" + stripHexZeros(hexNo) : "";
    const names = norm([opts.gyaml, opts.loc, opts.banc, opts.inst, opts.was, ...(opts.ootrr || [])]);
    const maps = norm([opts.map, opts.area]);
    const kinds = norm(opts.kinds);
    const drops = norm(opts.drops);
    const tags = norm(opts.tags);
    const files = norm(opts.files);
    const all = [...names, hash, hex, hexShort, ...maps, ...kinds, ...drops, ...tags, ...files].filter(Boolean).join("\n");
    return { hash, hex, hexShort, names, maps, kinds, drops, tags, files, all };
  }

  let savedQueries = readStore(STORAGE_SAVED, []);
  if (!Array.isArray(savedQueries)) savedQueries = [];
  let presetOverrides = readStore(STORAGE_OVERRIDES, {});
  if (!presetOverrides || typeof presetOverrides !== "object" || Array.isArray(presetOverrides)) presetOverrides = {};
  let layers = readStore(STORAGE_LAYERS, []);
  if (!Array.isArray(layers)) layers = [];
  let isolateLayers = !!readStore(STORAGE_ISOLATE, false);

  function notify() {
    for (const fn of listeners) {
      try { fn(); } catch {}
    }
  }

  function onChange(fn) {
    listeners.push(fn);
    return () => {
      const idx = listeners.indexOf(fn);
      if (idx >= 0) listeners.splice(idx, 1);
    };
  }

  function getPresets() {
    return BUILTIN_PRESETS.map(p => {
      const ov = presetOverrides[p.id];
      return ov ? { ...p, label: ov.label || p.label, query: ov.query !== undefined ? ov.query : p.query, color: normColor(ov.color || p.color), customized: true } : { ...p, customized: false };
    });
  }

  function updatePresetOverride(id, patch) {
    const base = BUILTIN_PRESETS.find(p => p.id === id);
    if (!base) return null;
    const cur = presetOverrides[id] || {};
    const next = {
      label: patch.label !== undefined ? String(patch.label).trim() || base.label : (cur.label || base.label),
      query: patch.query !== undefined ? String(patch.query).trim() : (cur.query !== undefined ? cur.query : base.query),
      color: patch.color !== undefined ? normColor(patch.color) : (cur.color || base.color)
    };
    if (next.label === base.label && next.query === base.query && next.color === base.color) {
      delete presetOverrides[id];
    } else {
      presetOverrides[id] = next;
    }
    writeStore(STORAGE_OVERRIDES, presetOverrides);
    notify();
    return next;
  }

  function resetPreset(id) {
    delete presetOverrides[id];
    writeStore(STORAGE_OVERRIDES, presetOverrides);
    notify();
  }

  function resetAllPresets() {
    presetOverrides = {};
    writeStore(STORAGE_OVERRIDES, presetOverrides);
    notify();
  }

  function getSavedQueries() {
    return savedQueries.map(q => ({ ...q }));
  }

  function saveQuery(item) {
    const query = String(item.query || "").trim();
    if (!query) return null;
    const label = String(item.label || query).trim();
    const color = normColor(item.color, savedQueries.length);
    if (item.id) {
      const idx = savedQueries.findIndex(q => q.id === item.id);
      if (idx >= 0) {
        savedQueries[idx] = { id: item.id, label, query, color };
        writeStore(STORAGE_SAVED, savedQueries);
        notify();
        return { ...savedQueries[idx] };
      }
    }
    const created = { id: makeId("sq"), label, query, color };
    savedQueries.push(created);
    writeStore(STORAGE_SAVED, savedQueries);
    notify();
    return { ...created };
  }

  function deleteSavedQuery(id) {
    savedQueries = savedQueries.filter(q => q.id !== id);
    writeStore(STORAGE_SAVED, savedQueries);
    notify();
  }

  function getLayers() {
    return layers.map(l => ({ ...l, ast: parseQuery(l.query) }));
  }

  function addLayer(item) {
    const query = String(item.query || "").trim();
    if (!query) return null;
    const existing = layers.find(l => l.query === query);
    if (existing) {
      existing.enabled = true;
      if (item.label) existing.label = String(item.label).trim();
      if (item.color) existing.color = normColor(item.color);
      writeStore(STORAGE_LAYERS, layers);
      notify();
      return { ...existing };
    }
    const presetMatch = getPresets().find(p => p.query === query) || savedQueries.find(q => q.query === query);
    const label = String(item.label || (presetMatch && presetMatch.label) || query).trim();
    const color = normColor(item.color || (presetMatch && presetMatch.color), layers.length);
    const layer = { id: makeId("ly"), label, query, color, enabled: true };
    layers.push(layer);
    writeStore(STORAGE_LAYERS, layers);
    notify();
    return { ...layer };
  }

  function updateLayer(id, patch) {
    const l = layers.find(x => x.id === id);
    if (!l) return null;
    if (patch.label !== undefined) l.label = String(patch.label).trim() || l.query;
    if (patch.query !== undefined) l.query = String(patch.query).trim();
    if (patch.color !== undefined) l.color = normColor(patch.color);
    if (patch.enabled !== undefined) l.enabled = !!patch.enabled;
    writeStore(STORAGE_LAYERS, layers);
    notify();
    return { ...l };
  }

  function removeLayer(id) {
    layers = layers.filter(x => x.id !== id);
    if (!layers.length) {
      isolateLayers = false;
      writeStore(STORAGE_ISOLATE, false);
    }
    writeStore(STORAGE_LAYERS, layers);
    notify();
  }

  function clearLayers() {
    layers = [];
    isolateLayers = false;
    writeStore(STORAGE_LAYERS, layers);
    writeStore(STORAGE_ISOLATE, false);
    notify();
  }

  function getIsolate() {
    return isolateLayers;
  }

  function setIsolate(on) {
    isolateLayers = !!on;
    writeStore(STORAGE_ISOLATE, isolateLayers);
    notify();
  }

  function labelForQuery(query) {
    const q = String(query || "").trim();
    if (!q) return "";
    const sv = savedQueries.find(x => x.query === q);
    if (sv) return sv.label;
    const pr = getPresets().find(x => x.query === q);
    if (pr) return pr.label;
    return "";
  }

  function exportJson(format) {
    if (format === "owl") {
      return JSON.stringify({
        searchGroups: layers.map(l => ({ query: l.query, label: l.label, color: l.color, enabled: l.enabled !== false })),
        savedQueries: savedQueries.map(q => ({ label: q.label, query: q.query, color: q.color }))
      }, null, 2);
    }
    return JSON.stringify({
      version: 1,
      format: "ootrr-map-queries",
      saved: savedQueries,
      presetOverrides,
      layers
    }, null, 2);
  }

  function importJson(rawText) {
    const doc = JSON.parse(String(rawText || ""));
    let addedSaved = 0;
    let addedLayers = 0;
    let updatedPresets = 0;
    const addSavedEntry = entry => {
      if (!entry || typeof entry !== "object") return;
      const q = String(entry.query || entry.q || "").trim();
      if (!q) return;
      const label = String(entry.label || entry.name || q).trim();
      const color = normColor(entry.color, savedQueries.length);
      const existing = savedQueries.find(s => s.query === q && s.label === label);
      if (existing) {
        existing.color = color;
      } else {
        savedQueries.push({ id: makeId("sq"), label, query: q, color });
        addedSaved++;
      }
    };
    const addLayerEntry = entry => {
      if (!entry || typeof entry !== "object") return;
      const q = String(entry.query || entry.q || "").trim();
      if (!q) return;
      const label = String(entry.label || entry.name || q).trim();
      const color = normColor(entry.color, layers.length);
      const enabled = entry.enabled !== false;
      const existing = layers.find(l => l.query === q);
      if (existing) {
        existing.label = label;
        existing.color = color;
        existing.enabled = enabled;
      } else {
        layers.push({ id: makeId("ly"), label, query: q, color, enabled });
        addedLayers++;
      }
    };

    if (Array.isArray(doc)) {
      doc.forEach(addSavedEntry);
    } else if (doc && typeof doc === "object") {
      if (Array.isArray(doc.saved)) doc.saved.forEach(addSavedEntry);
      if (Array.isArray(doc.savedQueries)) doc.savedQueries.forEach(addSavedEntry);
      if (Array.isArray(doc.queries)) doc.queries.forEach(addSavedEntry);
      if (Array.isArray(doc.layers)) doc.layers.forEach(addLayerEntry);
      if (Array.isArray(doc.searchGroups)) {
        doc.searchGroups.forEach(g => {
          addLayerEntry(g);
          addSavedEntry(g);
        });
      }
      if (Array.isArray(doc.customSearchGroups)) {
        doc.customSearchGroups.forEach(g => {
          addLayerEntry(g);
          addSavedEntry(g);
        });
      }
      if (doc.presetOverrides && typeof doc.presetOverrides === "object" && !Array.isArray(doc.presetOverrides)) {
        for (const [id, ov] of Object.entries(doc.presetOverrides)) {
          if (BUILTIN_PRESETS.some(p => p.id === id) && ov && typeof ov === "object") {
            presetOverrides[id] = {
              label: String(ov.label || "").trim(),
              query: String(ov.query || "").trim(),
              color: normColor(ov.color)
            };
            updatedPresets++;
          }
        }
      }
    } else {
      throw new Error("Unsupported query JSON structure");
    }
    writeStore(STORAGE_SAVED, savedQueries);
    writeStore(STORAGE_LAYERS, layers);
    writeStore(STORAGE_OVERRIDES, presetOverrides);
    notify();
    return { addedSaved, addedLayers, updatedPresets };
  }

  function mk(tag, props, ...kids) {
    const e = document.createElement(tag);
    if (props) {
      for (const [k, v] of Object.entries(props)) {
        if (k === "className") e.className = v;
        else if (k === "textContent") e.textContent = v;
        else if (k === "value") e.value = v;
        else if (k === "checked") e.checked = !!v;
        else if (v !== null && v !== undefined) e.setAttribute(k, String(v));
      }
    }
    for (const c of kids) {
      if (c === null || c === undefined) continue;
      e.append(typeof c === "string" ? document.createTextNode(c) : c);
    }
    return e;
  }

  function fillPresetSelect(sel, placeholder) {
    if (!sel) return;
    const prev = sel.value;
    const kids = [mk("option", { value: "", textContent: placeholder || "Presets & Saved..." })];
    const saved = getSavedQueries();
    if (saved.length) {
      const grp = mk("optgroup", { label: "Saved Queries" });
      for (const q of saved) {
        grp.append(mk("option", { value: "saved:" + q.id, textContent: q.label + " (" + q.query + ")" }));
      }
      kids.push(grp);
    }
    const presets = getPresets();
    for (const g of PRESET_GROUPS) {
      const grp = mk("optgroup", { label: g.label });
      for (const p of presets.filter(x => x.group === g.id)) {
        grp.append(mk("option", { value: "preset:" + p.id, textContent: p.label }));
      }
      kids.push(grp);
    }
    sel.replaceChildren(...kids);
    if (prev && [...sel.options || sel.children].some(o => o.value === prev)) sel.value = prev;
  }

  function resolveSelectValue(val) {
    const s = String(val || "");
    if (s.startsWith("saved:")) {
      const id = s.slice(6);
      return getSavedQueries().find(q => q.id === id) || null;
    }
    if (s.startsWith("preset:")) {
      const id = s.slice(7);
      return getPresets().find(p => p.id === id) || null;
    }
    return null;
  }

  function renderOperatorHelp(popEl) {
    if (!popEl) return;
    const ul = mk("ul", {});
    for (const [syntax, desc] of OPERATOR_HELP) {
      ul.append(mk("li", {}, mk("code", { textContent: syntax }), " ", desc));
    }
    popEl.replaceChildren(
      mk("h4", { textContent: "Search Query Operators" }),
      ul
    );
  }

  function renderSettingsManager(box) {
    if (!box) return;
    const msg = mk("div", { className: "soft", textContent: "" });
    const setMsg = (t, cls) => { msg.textContent = t; msg.className = cls || "soft"; };
    const lblIn = mk("input", { type: "text", placeholder: "Friendly label (e.g. Grass)", value: "" });
    const qryIn = mk("input", { type: "text", placeholder: "Query (e.g. Obj_Plant_Grass)", value: "" });
    const colIn = mk("input", { type: "color", value: LAYER_PALETTE[savedQueries.length % LAYER_PALETTE.length] });
    const addBtn = mk("button", { className: "on", textContent: "Add Saved Query" });
    addBtn.addEventListener("click", () => {
      const q = qryIn.value.trim();
      if (!q) { setMsg("Enter a query first.", "set-err"); return; }
      saveQuery({ label: lblIn.value.trim() || q, query: q, color: colIn.value });
      lblIn.value = "";
      qryIn.value = "";
      setMsg("Saved query added.", "set-okmsg");
    });

    const savedList = mk("div", { className: "mq-list" });
    const saved = getSavedQueries();
    if (!saved.length) {
      savedList.append(mk("div", { className: "soft", textContent: "No custom saved queries yet. Add one above or click Save on the Map search bar." }));
    } else {
      for (const item of saved) {
        const lEdit = mk("input", { type: "text", value: item.label, title: "Friendly label" });
        const qEdit = mk("input", { type: "text", value: item.query, title: "Query string" });
        const cEdit = mk("input", { type: "color", value: normColor(item.color), title: "Layer color" });
        const bSave = mk("button", { className: "dt-btn", textContent: "Save" });
        bSave.addEventListener("click", () => {
          saveQuery({ id: item.id, label: lEdit.value, query: qEdit.value, color: cEdit.value });
          setMsg("Updated saved query.", "set-okmsg");
        });
        const bLayer = mk("button", { className: "dt-btn hot", textContent: "+ Map" });
        bLayer.addEventListener("click", () => {
          addLayer({ label: lEdit.value, query: qEdit.value, color: cEdit.value });
          setMsg("Added layer to Map.", "set-okmsg");
        });
        const bDel = mk("button", { className: "dt-btn", textContent: "Delete" });
        bDel.addEventListener("click", () => {
          deleteSavedQuery(item.id);
          setMsg("Deleted saved query.", "soft");
        });
        savedList.append(mk("div", { className: "mq-row" }, cEdit, lEdit, qEdit, bSave, bLayer, bDel));
      }
    }

    const presetDetails = mk("details", { className: "mq-presets-det" },
      mk("summary", { textContent: "Customize Built-in Presets (" + BUILTIN_PRESETS.length + ")" })
    );
    const resetAllBtn = mk("button", { className: "dt-btn", textContent: "Reset All Built-in Presets" });
    resetAllBtn.addEventListener("click", () => {
      resetAllPresets();
      setMsg("Reset all built-in presets to defaults.", "set-okmsg");
    });
    presetDetails.append(mk("div", { className: "row" }, resetAllBtn));
    const presets = getPresets();
    for (const g of PRESET_GROUPS) {
      presetDetails.append(mk("h4", { textContent: g.label }));
      for (const p of presets.filter(x => x.group === g.id)) {
        const lEdit = mk("input", { type: "text", value: p.label });
        const qEdit = mk("input", { type: "text", value: p.query });
        const cEdit = mk("input", { type: "color", value: normColor(p.color) });
        const bSave = mk("button", { className: "dt-btn", textContent: "Save" });
        bSave.addEventListener("click", () => {
          updatePresetOverride(p.id, { label: lEdit.value, query: qEdit.value, color: cEdit.value });
          setMsg("Updated preset " + p.label + ".", "set-okmsg");
        });
        const bReset = mk("button", { className: "dt-btn", textContent: "Reset" });
        bReset.disabled = !p.customized;
        bReset.addEventListener("click", () => {
          resetPreset(p.id);
          setMsg("Reset preset " + p.label + ".", "soft");
        });
        presetDetails.append(mk("div", { className: "mq-row" }, cEdit, lEdit, qEdit, bSave, bReset));
      }
    }

    const ioBox = mk("textarea", { className: "mq-io", rows: 4, placeholder: "Paste OOTRR query JSON or Owl Object Map objmap_save.json here to import..." });
    const expOotrr = mk("button", { className: "dt-btn", textContent: "Export OOTRR JSON" });
    expOotrr.addEventListener("click", () => {
      ioBox.value = exportJson("ootrr");
      setMsg("Exported OOTRR query JSON below.", "set-okmsg");
    });
    const expOwl = mk("button", { className: "dt-btn", textContent: "Export Owl objmap_save.json" });
    expOwl.addEventListener("click", () => {
      ioBox.value = exportJson("owl");
      setMsg("Exported Owl Object Map compatible JSON below.", "set-okmsg");
    });
    const impBtn = mk("button", { className: "dt-btn hot", textContent: "Import JSON" });
    impBtn.addEventListener("click", () => {
      try {
        const r = importJson(ioBox.value);
        setMsg("Imported " + r.addedSaved + " saved queries, " + r.addedLayers + " layers, " + r.updatedPresets + " preset overrides.", "set-okmsg");
      } catch (e) {
        setMsg("Import failed: " + (e.message || e), "set-err");
      }
    });
    const fileIn = mk("input", { type: "file", accept: ".json" });
    fileIn.style.display = "none";
    fileIn.addEventListener("change", async () => {
      const f = fileIn.files && fileIn.files[0];
      if (!f) return;
      try {
        const txt = await f.text();
        ioBox.value = txt;
        const r = importJson(txt);
        setMsg("Imported file: " + r.addedSaved + " saved, " + r.addedLayers + " layers, " + r.updatedPresets + " overrides.", "set-okmsg");
      } catch (e) {
        setMsg("File import failed: " + (e.message || e), "set-err");
      }
    });
    const fileBtn = mk("button", { className: "dt-btn", textContent: "Import File..." });
    fileBtn.addEventListener("click", () => fileIn.click());

    box.replaceChildren(
      mk("div", { className: "soft", textContent: "Manage friendly-labeled search queries, color-coded map layers, built-in presets, and Owl Object Map JSON import/export." }),
      mk("div", { className: "mq-row" }, colIn, lblIn, qryIn, addBtn),
      savedList,
      presetDetails,
      mk("div", { className: "row" }, expOotrr, expOwl, impBtn, fileBtn, fileIn),
      ioBox,
      msg
    );
  }

  window.MapQuery = {
    PRESET_GROUPS,
    BUILTIN_PRESETS,
    OPERATOR_HELP,
    LAYER_PALETTE,
    tokenize,
    parseQuery,
    evalQuery,
    wildMatch,
    hashToHex,
    makeContext,
    getPresets,
    updatePresetOverride,
    resetPreset,
    resetAllPresets,
    getSavedQueries,
    saveQuery,
    deleteSavedQuery,
    getLayers,
    addLayer,
    updateLayer,
    removeLayer,
    clearLayers,
    getIsolate,
    setIsolate,
    labelForQuery,
    exportJson,
    importJson,
    fillPresetSelect,
    resolveSelectValue,
    renderOperatorHelp,
    renderSettingsManager,
    onChange
  };
})();
