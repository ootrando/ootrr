(function () {
  "use strict";
  const DIFF_SUB = "enemy_rando_difficulty";
  const UI_SUB = "score_manager";
  const LEGACY_UI_SUB = "ui_manager";
  const VALID_SUBS = new Set(["kinds", "placements", "gates", DIFF_SUB, UI_SUB]);
  const D = {
    loaded: false,
    loading: false,
    sub: "kinds",
    q: "",
    map: "",
    goal: "all",
    pool: "all",
    status: "all",
    gateScope: "all",
    kills: false,
    sort: "",
    asc: true,
    data: null,
    helpOpen: false
  };
  const byId = id => document.getElementById(id);
  const TABLES_FROM = " at the git ref named by \"goals\" in <longshot_mod>/data/enemy-tables-source.json (a Data path you set wins), ";
  const HELP_SOURCES = {
    kinds: {
      reads: [
        { code: "RomFS" }, " (active ", { code: "--mod" }, "), ",
        { code: "{enemy_kinds,enemy_placements}.json" }, TABLES_FROM, { code: "<longshot_mod>/data/goal-rules.json" },
        " · API: ", { code: "GET /api/tables/summary" }, " (", { code: "kinds_goal" }, ") · CLI: ",
        { code: "python -I modkit/tools/data/goal_status.py summary" }
      ],
      writes: ["Read-only (edit ranks in Enemy Rando Difficulty)"]
    },
    placements: {
      reads: [
        { code: "RomFS" }, " (active ", { code: "--mod" }, "), ",
        { code: "enemy_placements.json" }, TABLES_FROM, { code: "<longshot_mod>/data/goal-rules.json" }, " · API: ",
        { code: "GET /api/tables/summary" }, " (", { code: "placements_goal" }, ") · CLI: ",
        { code: "python -I modkit/tools/data/check_enemy_data.py --goals" }
      ],
      writes: ["Read-only (edit spots in Map -> Enemies)"]
    },
    gates: {
      reads: [
        { code: "{gates,enemy_placements}.json" }, TABLES_FROM, { code: "RomFS" }, " (AiGroups) · API: ",
        { code: "GET /api/tables/summary" }, " (", { code: "gates_goal" }, ") · CLI: ",
        { code: "python -I modkit/tools/data/goal_status.py summary" }
      ],
      writes: ["Read-only (edit barriers & guards in Map -> Enemies)"]
    },
    enemy_rando_difficulty: {
      reads: [
        { code: "<data>/{enemy_mode_weights,enemy_kinds,enemy_placements,goal-rules}.json" }
      ],
      writes: [
        { code: "<data>/enemy_mode_weights.json" }, ", ",
        { code: "<data>/enemy_kinds.json" }, " (ranks)"
      ]
    },
    score_manager: {
      reads: [
        "Compiled ", { code: "ootrr_core" }, " settings schema & menu, ",
        { code: "<data>/setting_scores.json" }
      ],
      writes: [{ code: "<data>/setting_scores.json" }]
    }
  };

  function setFilterBarHidden(hidden) {
    for (const id of ["dt-q", "dt-map", "dt-clear"]) {
      const el = byId(id);
      if (el) {
        el.hidden = !!hidden;
        if (el.style) el.style.display = hidden ? "none" : "";
      }
    }
    const gb = byId("dt-goalbar");
    if (gb && hidden && gb.style) gb.style.display = "none";
    const gp = byId("dt-goal-progress");
    if (gp && hidden) {
      gp.hidden = true;
      if (gp.style) gp.style.display = "none";
    }
  }

  const mk = (tag, props, ...kids) => {
    const e = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (v !== null && v !== undefined) e.setAttribute(k, v);
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  };

  function btn(text, cls, fn, title) {
    const b = mk("button", { className: cls || "dt-btn", textContent: text, title: title || "" });
    b.addEventListener("click", e => { e.stopPropagation(); fn(); });
    return b;
  }

  function isInside(node, root) {
    let cur = node;
    while (cur) {
      if (cur === root) return true;
      cur = cur.parentNode || cur.parent || null;
    }
    return false;
  }

  function helpPartsText(parts) {
    return parts.map(p => (typeof p === "string" ? p : p.code)).join("");
  }

  function renderHelpParts(parts) {
    return parts.map(p => (typeof p === "string" ? p : mk("code", { textContent: p.code })));
  }

  function renderHelp() {
    const helpBtn = byId("dt-help-btn"), pop = byId("dt-help");
    if (!helpBtn || !pop) return;
    const spec = HELP_SOURCES[D.sub] || HELP_SOURCES.kinds;
    helpBtn.title = "Sources — Reads from: " + helpPartsText(spec.reads) + "; Writes to: " + helpPartsText(spec.writes);
    if (helpBtn.classList && typeof helpBtn.classList.toggle === "function") helpBtn.classList.toggle("on", D.helpOpen);
    pop.hidden = !D.helpOpen;
    if (!D.helpOpen) {
      pop.replaceChildren();
      return;
    }
    pop.replaceChildren(
      mk("h4", { textContent: "Sources" }),
      mk("ul", {},
        mk("li", {}, mk("b", { textContent: "Reads from: " }), ...renderHelpParts(spec.reads)),
        mk("li", {}, mk("b", { textContent: "Writes to: " }), ...renderHelpParts(spec.writes))
      )
    );
  }

  async function ensureLoaded() {
    if (D.loaded || D.loading) return;
    D.loading = true;
    const status = byId("dt-status");
    if (status) status.textContent = "Loading live tables from romfs...";
    try {
      const r = await fetch("/api/tables/summary", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      D.data = await r.json();
      D.loaded = true;
      fillMaps();
      renderSources();
      render();
    } catch (e) {
      if (status) status.textContent = "Could not load tables: " + (e.message || e);
    } finally {
      D.loading = false;
    }
  }

  function renderSources() {
    const box = byId("dt-sources");
    if (!box || !D.data) return;
    const s = D.data.sources || {};
    box.replaceChildren(
      mk("span", { className: "dt-pill ok", textContent: "romfs live" }),
      ...(s.mod ? [mk("span", { className: "dt-pill mod", textContent: "mod: " + s.mod })] : []),
      s.modkit ? mk("span", { className: "dt-pill mk", textContent: "modkit goal & notes" }) : mk("span", { className: "dt-pill dim", textContent: "standalone" })
    );
  }

  function fillMaps() {
    const sel = byId("dt-map");
    if (!sel || !D.data) return;
    const maps = new Set();
    (D.data.placements || []).forEach(p => { if (p.map) maps.add(p.map); });
    (D.data.gates || []).forEach(g => { if (g.map) maps.add(g.map); });
    sel.replaceChildren(mk("option", { value: "", textContent: "All maps" }), ...[...maps].sort().map(m => mk("option", { value: m, textContent: m })));
    sel.value = D.map;
  }

  function cmp(a, b) {
    if (typeof a === "number" && typeof b === "number") return a - b;
    if (typeof a === "boolean" && typeof b === "boolean") return (a ? 1 : 0) - (b ? 1 : 0);
    return String(a || "").localeCompare(String(b || ""));
  }

  const WEAPONS = [
    ["sword", "Sword"], ["bomb", "Bomb"], ["boomerang", "Boomerang"], ["stick", "Stick"], ["slingshot", "Slingshot"],
    ["hammer", "Hammer"], ["dins_fire", "Din's Fire"], ["hookshot", "Hookshot"], ["shield", "Shield"], ["bow", "Bow"], ["fire_arrow", "Fire Arrow"]
  ];

  function killCell(r, w) {
    const v = r.kills && r.kills[w];
    if (v === true) return mk("span", { className: "dt-pill ok", textContent: "yes" });
    if (v === false) return mk("span", { className: "dt-pill dim", textContent: "no" });
    return mk("span", { className: "soft", textContent: "—" });
  }

  function passPool(r) {
    if (D.pool === "all") return true;
    if (D.pool === "goal") return !!r.in_goal;
    if (D.pool === "remaining") return !!r.in_goal && r.status !== "ready";
    if (D.pool === "random") return !!r.can_be_randomly_placed;
    if (D.pool === "hand") return !!r.can_be_hand_placed;
    if (D.pool === "custom") return !!r.custom;
    return true;
  }

  function passKindStatus(r) {
    if (D.status === "all") return true;
    return r.status === D.status;
  }

  function passGoal(r) {
    if (D.goal === "all") return true;
    if (D.goal === "goal" || D.goal === "kills") return !!r.in_goal;
    if (D.goal === "remaining") return !!r.in_goal && !r.can_be_swapped;
    if (D.goal === "rl_untested") return !!r.in_goal && r.room_logic_status === "untested";
    if (D.goal === "rl_blocked") return !!r.in_goal && r.room_logic_status === "blocked";
    if (D.goal === "sg_auto") return !!r.in_goal && r.spot_geometry_status === "auto_captured";
    if (D.goal === "sg_fix") return !!r.in_goal && r.spot_geometry_status === "needs_fix";
    if (D.goal === "out") return !r.in_goal;
    if (D.goal === "done") return r.status === "placed" || r.status === "swapped";
    if (D.goal === "fix") return r.status === "needs fixing";
    if (D.goal === "todo") return r.status === "in scope, not yet";
    if (D.goal === "custom") return !!r.custom;
    return true;
  }

  function roomLogicPill(st) {
    if (st === "ok") return mk("span", { className: "dt-pill ok", textContent: "ok" });
    if (st === "blocked") return mk("span", { className: "dt-pill bad", textContent: "blocked" });
    if (st === "untested") return mk("span", { className: "dt-pill warn", textContent: "untested" });
    return mk("span", { className: "dt-pill dim", textContent: st || "out_of_scope" });
  }

  function spotGeometryPill(st) {
    if (st === "verified") return mk("span", { className: "dt-pill ok", textContent: "verified" });
    if (st === "needs_fix") return mk("span", { className: "dt-pill bad", textContent: "needs_fix" });
    return mk("span", { className: "dt-pill dim", textContent: st || "auto_captured" });
  }

  const GOALS = {
    placements: {
      title: "Swappable Placements Goal", key: "placements_goal", cli: "check_enemy_data.py --goals",
      stats: (g, total) => [
        "Room Logic: " + g.room_logic.ok + "/" + total + " (untested " + g.room_logic.untested + ", blocked " + g.room_logic.blocked + ")",
        "Spot Geometry: " + g.spot_geometry.verified + "/" + total + " (auto " + g.spot_geometry.auto_captured + ", needs_fix " + g.spot_geometry.needs_fix + ")",
        "Both: " + g.both_ok_and_verified + "/" + total
      ]
    },
    kinds: {
      title: "Placeable Kinds Goal", key: "kinds_goal", cli: "goal_status.py kinds --todo",
      stats: g => [...todoStats(g), "Randomly: " + g.can_be_randomly_placed, "By hand: " + g.can_be_hand_placed]
    },
    gates: { title: "Swappable Gates Goal", key: "gates_goal", cli: "goal_status.py gates --todo", stats: todoStats }
  };

  function todoStats(g) {
    return ["To do: " + g.remaining + " (needs fixing " + g.needs_fixing + ", untested " + g.untested + ")"];
  }

  function isAdded(r) {
    return r.source === "extra";
  }

  function goalSourceText() {
    const from = (D.data.sources || {}).tables || "";
    const editors = D.data.editors || "";
    const parts = [];
    if (from) parts.push("From " + from);
    if (editors && editors !== from) parts.push("Map editors read and save " + editors);
    return parts.join(" · ");
  }

  function renderGoalProgress() {
    const box = byId("dt-goal-progress");
    if (!box) return;
    const spec = GOALS[D.sub];
    const g = spec && D.data && D.data[spec.key];
    if (!g) {
      box.hidden = true;
      if (box.style) box.style.display = "none";
      box.replaceChildren();
      return;
    }
    const counted = typeof g.goal_total === "number";
    const head = [];
    if (counted) {
      const pct = Number(g.pct || 0);
      const fill = mk("div", { className: "dt-gp-fill" });
      if (fill.style) fill.style.width = Math.max(0, Math.min(100, pct)) + "%";
      head.push(
        mk("span", { className: "dt-gp-title", textContent: spec.title + ": " + g.done + " / " + g.goal_total + " (" + pct.toFixed(1) + "%)" }),
        mk("div", { className: "dt-gp-track" }, fill),
        mk("div", { className: "dt-gp-meta" }, ...spec.stats(g, g.goal_total).map(s => mk("span", { className: "dt-gp-stat", textContent: s })))
      );
    } else {
      head.push(mk("span", { className: "dt-gp-title", textContent: spec.title + ": " + (g.no_data || "no goal data") }));
    }
    box.hidden = false;
    if (box.style) box.style.display = "flex";
    box.replaceChildren(
      ...head,
      mk("span", { className: "dt-gp-cli" },
        "CLI: ", mk("code", { textContent: spec.cli }),
        " · API: ", mk("code", { textContent: "/api/tables/summary" })
      ),
      mk("div", { className: "dt-gp-src", textContent: goalSourceText() })
    );
  }

  function passGateScope(r) {
    if (D.gateScope === "all") return true;
    if (D.gateScope === "custom") return !!r.custom;
    if (D.gateScope === "vanilla") return !r.custom;
    if (D.gateScope === "held") return !!r.held;
    if (D.gateScope === "goal" || D.gateScope === "in_goal") return !!r.in_goal;
    if (D.gateScope === "out" || D.gateScope === "out_of_scope") return !r.in_goal;
    return true;
  }

  const STATUS_LABELS = { ready: "ready", needs_work: "needs work", broken: "broken", out_of_scope: "out of scope" };

  function statusPill(st) {
    const cls = st === "ready" || st === "placed" || st === "swapped" ? "ok"
      : st === "broken" ? "warn"
      : st === "needs_work" || st === "needs fixing" ? "mod"
      : st === "in scope, not yet" ? "mk" : "dim";
    return mk("span", { className: "dt-pill " + cls, textContent: STATUS_LABELS[st] || st || "-" });
  }

  function placedText(r) {
    const ways = [r.can_be_randomly_placed ? "random" : "", r.can_be_hand_placed ? "hand" : ""].filter(Boolean);
    return ways.join(" + ") || "no";
  }

  function placedPill(r) {
    const t = placedText(r);
    return mk("span", { className: "dt-pill " + (t === "no" ? "dim" : "ok"), textContent: t });
  }

  function poolOf(raw) {
    return { rando: "goal", spawnable: "goal" }[raw] || raw || "all";
  }

  function goalPill(v) {
    return mk("span", { className: "dt-pill " + (v ? "ok" : "dim"), textContent: v ? "in goal" : "out" });
  }

  function openGateMap(r) {
    if (typeof window !== "undefined" && typeof window.openMapGate === "function") {
      window.openMapGate(r.map, r.id);
    } else if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.openMapActor === "function") {
      window.DevTools.openMapActor(r.map, null, "gate");
    } else if (typeof openMapActor === "function") {
      openMapActor(r.map, null, "gate");
    }
  }

  function tableSpec() {
    const q = D.q.trim().toLowerCase(), mp = D.map;
    if (D.sub === "kinds") {
      const base = D.data.kinds || [];
      let rows = base.filter(r => passPool(r) && passKindStatus(r) && (!q || (r.kind + " " + r.name + " " + r.family + " " + r.base + " " + r.status + " " + (STATUS_LABELS[r.status] || "") + " " + (placedText(r) === "no" ? "" : placedText(r)) + " " + r.reason + " " + (r.can_kill || "") + " " + (r.pairs || "")).toLowerCase().includes(q)));
      if (D.kills) {
        return {
          base,
          cols: [
            { k: "name", l: "Name" },
            { k: "kind", l: "Actor Kind" },
            ...WEAPONS.map(([w, lbl]) => ({ k: "k_" + w, l: lbl, sortVal: r => { const v = r.kills && r.kills[w]; return v === true ? 2 : v === false ? 1 : 0; }, fmt: r => killCell(r, w) })),
            { k: "pairs", l: "Pairs" },
            { k: "can_kill", l: "can_kill", fmt: r => r.can_kill ? mk("span", { textContent: r.can_kill }) : mk("span", { className: "dt-pill warn", textContent: "no can_kill" }) },
            { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
              btn("Pack / AI", "dt-btn hot", () => window.DevTools.openGraphKind(r.kind), "Open actor pack & Blueprint AI graphs"),
              btn("Placements", "dt-btn", () => window.DevTools.openData("placements", r.kind), "Filter Enemy Placements to this enemy kind")
            ) }
          ],
          rows
        };
      }
      return {
        base,
        cols: [
          { k: "name", l: "Name" },
          { k: "kind", l: "Actor Kind" },
          { k: "in_goal", l: "Goal", fmt: r => goalPill(r.in_goal) },
          { k: "placed", l: "Placeable", sortVal: placedText, fmt: placedPill },
          { k: "status", l: "Status", fmt: r => statusPill(r.status) },
          { k: "custom", l: "Source", fmt: r => mk("span", { className: "dt-pill " + (r.custom ? "mod" : "dim"), textContent: r.custom ? "custom" : "vanilla" }) },
          { k: "family", l: "Family" },
          { k: "rank", l: "Rank", fmt: r => r.rank ? String(r.rank) : "" },
          { k: "placements", l: "Count" },
          { k: "reason", l: "Note" },
          { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
            btn("Pack / AI", "dt-btn hot", () => window.DevTools.openGraphKind(r.kind), "Open actor pack & Blueprint AI graphs"),
            btn("Placements", "dt-btn", () => window.DevTools.openData("placements", r.kind), "Filter Enemy Placements to this enemy kind")
          ) }
        ],
        rows
      };
    }
    if (D.sub === "placements") {
      const base = D.data.placements || [];
      let rows = base.filter(r => passGoal(r) && (!mp || r.map === mp) && (!q || (r.kind + " " + r.map + " " + r.hash + " " + (r.id || "") + " " + r.scope + " " + (isAdded(r) ? "added" : "") + " " + r.status + " " + (r.room_logic_status || "") + " " + (r.spot_geometry_status || "") + " " + r.reason + " " + (r.groups || []).join(" ")).toLowerCase().includes(q)));
      return {
        base,
        cols: [
          { k: "kind", l: "Enemy Kind" },
          { k: "map", l: "Map" },
          { k: "in_goal", l: "Goal", fmt: r => goalPill(r.in_goal) },
          { k: "room_logic_status", l: "Room Logic", fmt: r => roomLogicPill(r.room_logic_status) },
          { k: "spot_geometry_status", l: "Spot Geometry", fmt: r => spotGeometryPill(r.spot_geometry_status) },
          { k: "scope", l: "Scope", fmt: r => mk("div", {},
            mk("span", { className: "dt-pill dim", textContent: r.scope || "enemy" }),
            ...(isAdded(r) ? [" ", mk("span", { className: "dt-pill mod", textContent: "added", title: "OOTRR adds this enemy: it is not in the game files. " + (r.id || "") })] : [])
          ) },
          { k: "pos", l: "Position", fmt: r => (r.pos || []).map(v => Number(v).toFixed(1)).join(", ") },
          { k: "reason", l: "Note" },
          { k: "_act", l: "Open in", nosort: true, fmt: r => {
            const g0 = (r.groups || [])[0];
            return mk("div", { className: "dt-acts" },
              btn("Map", "dt-btn hot", () => window.DevTools.openMapActor(r.map, r.hash, { pos: r.pos }), "Focus this enemy on the 3D Map"),
              g0 ? btn("Graph", "dt-btn", () => window.DevTools.openGraph(g0, { actorHash: r.hash }), "Open its AiGroup in Graph") : null,
              btn("Pack", "dt-btn", () => window.DevTools.openGraphKind(r.kind), "Open enemy Pack & AI graphs")
            );
          } }
        ],
        rows
      };
    }
    if (D.sub === "gates") {
      const base = D.data.gates || [];
      let rows = base.filter(r => passGateScope(r) && (!mp || r.map === mp) && (!q || (
        (r.id || "") + " " + (r.name || "") + " " + (r.map || "") + " "
        + (r.custom ? "custom" : "vanilla") + " " + (r.held ? "held" : "") + " "
        + (r.status || "") + " " + (r.reason || "") + " "
        + (r.sources || []).join(" ") + " " + (r.graph_key || "")
      ).toLowerCase().includes(q)));
      return {
        base,
        cols: [
          { k: "id", l: "Gate (ID / Name)", sortVal: r => String(r.id || r.name || ""), fmt: r => r.name
            ? mk("div", {}, mk("div", { textContent: r.id || "" }), mk("div", { className: "soft", textContent: r.name }))
            : mk("span", { textContent: r.id || "" }) },
          { k: "map", l: "Map" },
          { k: "type", l: "Type", sortVal: r => (r.custom ? 2 : 0) + (r.held ? 1 : 0), fmt: r => mk("div", { className: "dt-acts" },
            mk("span", { className: "dt-pill " + (r.custom ? "mod" : "dim"), textContent: r.custom ? "Custom" : "Vanilla" }),
            r.held ? mk("span", { className: "dt-pill warn", textContent: "Held" }) : null
          ) },
          { k: "guards", l: "Guards", sortVal: r => Number(r.guards) || 0, fmt: r => String(r.guards !== undefined && r.guards !== null ? r.guards : 0) },
          { k: "walls", l: "Walls / Zone", sortVal: r => (Number(r.walls) || 0) * 2 + (r.has_zone ? 1 : 0), fmt: r => {
            const w = Number(r.walls) || 0;
            if (!w && !r.has_zone) return mk("span", { className: "soft", textContent: "—" });
            const parts = [];
            if (w) parts.push(w + (w === 1 ? " wall" : " walls"));
            if (r.has_zone) parts.push("zone");
            return mk("span", { textContent: parts.join(" · ") });
          } },
          { k: "status", l: "Status", fmt: r => r.reason
            ? mk("div", {}, statusPill(r.status), " ", mk("span", { className: "soft", textContent: r.reason }))
            : statusPill(r.status) },
          { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
            btn("Map", "dt-btn hot", () => openGateMap(r), "Focus this gate on the 3D Map"),
            (!r.custom && r.graph_key) ? btn("Graph", "dt-btn", () => window.DevTools && window.DevTools.openGraph && window.DevTools.openGraph(r.graph_key, {}), "Open AiGroup in Graph") : null
          ) }
        ],
        rows
      };
    }
    return { base: null, cols: [], rows: [] };
  }

  function renderGoalStrip(base) {
    const box = byId("dt-goalbar");
    if (!box) return;
    if (!base) { box.style.display = "none"; return; }
    box.style.display = "flex";
    if (D.sub === "kinds") {
      const byStatus = base.filter(passKindStatus);
      const byPool = base.filter(passPool);
      const cGoal = byStatus.filter(r => r.in_goal).length;
      const cLeft = byStatus.filter(r => r.in_goal && r.status !== "ready").length;
      const cRandom = byStatus.filter(r => r.can_be_randomly_placed).length;
      const cHand = byStatus.filter(r => r.can_be_hand_placed).length;
      const cCust = byStatus.filter(r => r.custom).length;
      const poolChips = [
        ["all", "All (" + byStatus.length + ")"],
        ["goal", "In Goal (" + cGoal + ")"],
        ["remaining", "Remaining (" + cLeft + ")"],
        ["random", "Randomly Placed (" + cRandom + ")"],
        ["hand", "Hand Placed (" + cHand + ")"]
      ];
      if (base.some(r => r.custom) || D.pool === "custom") poolChips.push(["custom", "Custom (" + cCust + ")"]);
      const cReady = byPool.filter(r => r.status === "ready").length;
      const cWork = byPool.filter(r => r.status === "needs_work").length;
      const cBroken = byPool.filter(r => r.status === "broken").length;
      const cOut = byPool.filter(r => r.status === "out_of_scope").length;
      const statusChips = [
        ["all", "All (" + byPool.length + ")"],
        ["ready", "Ready (" + cReady + ")"],
        ["needs_work", "Needs Work (" + cWork + ")"],
        ["broken", "Broken (" + cBroken + ")"],
        ["out_of_scope", "Out of Scope (" + cOut + ")"]
      ];
      const nodes = [
        mk("span", { className: "dt-lbl", textContent: "Show" }),
        ...poolChips.map(([k, label]) => {
          const b = mk("button", { className: "dt-chip" + (D.pool === k ? " on" : ""), textContent: label });
          b.addEventListener("click", () => { D.pool = k; render(); syncHash(true); });
          return b;
        }),
        mk("span", { className: "dt-sep" }),
        mk("span", { className: "dt-lbl", textContent: "Status" }),
        ...statusChips.map(([k, label]) => {
          const b = mk("button", { className: "dt-chip" + (D.status === k ? " on" : ""), textContent: label });
          b.addEventListener("click", () => { D.status = k; render(); syncHash(true); });
          return b;
        }),
        mk("span", { className: "dt-sep" })
      ];
      const kb = mk("button", { className: "dt-chip" + (D.kills ? " on" : ""), textContent: "Kill Tracker" });
      kb.addEventListener("click", () => {
        D.kills = !D.kills;
        if (D.kills && D.pool === "all") D.pool = "goal";
        render();
        syncHash(true);
      });
      nodes.push(kb);
      box.replaceChildren(...nodes);
      return;
    }
    if (D.sub === "gates") {
      const cCustom = base.filter(r => r.custom).length;
      const cVanilla = base.length - cCustom;
      const cHeld = base.filter(r => r.held).length;
      const cGoal = base.filter(r => r.in_goal).length;
      const cOut = base.length - cGoal;
      const chips = [
        ["all", "All (" + base.length + ")"],
        ["custom", "Custom (" + cCustom + ")"],
        ["vanilla", "Vanilla (" + cVanilla + ")"],
        ["held", "Held (" + cHeld + ")"],
        ["goal", "In Goal (" + cGoal + ")"],
        ["out", "Out of Scope (" + cOut + ")"]
      ];
      box.replaceChildren(
        mk("span", { className: "dt-lbl", textContent: "Scope" }),
        ...chips.map(([k, label]) => {
          const b = mk("button", { className: "dt-chip" + (D.gateScope === k ? " on" : ""), textContent: label });
          b.addEventListener("click", () => { D.gateScope = k; render(); syncHash(true); });
          return b;
        })
      );
      return;
    }
    const inGoalRows = base.filter(r => r.in_goal);
    const cGoal = inGoalRows.length;
    const cRem = inGoalRows.filter(r => !r.can_be_swapped).length;
    const cRlUntested = inGoalRows.filter(r => r.room_logic_status === "untested").length;
    const cRlBlocked = inGoalRows.filter(r => r.room_logic_status === "blocked").length;
    const cSgAuto = inGoalRows.filter(r => r.spot_geometry_status === "auto_captured").length;
    const cSgFix = inGoalRows.filter(r => r.spot_geometry_status === "needs_fix").length;
    const cOut = base.length - cGoal;
    const chipBtn = ([k, label]) => {
      const b = mk("button", { className: "dt-chip" + (D.goal === k ? " on" : ""), textContent: label });
      b.addEventListener("click", () => { D.goal = k; render(); syncHash(true); });
      return b;
    };
    box.replaceChildren(
      mk("span", { className: "dt-lbl", textContent: "Goal" }),
      chipBtn(["goal", "In Goal (" + cGoal + ")"]),
      chipBtn(["remaining", "Remaining (" + cRem + ")"]),
      mk("span", { className: "dt-sep" }),
      mk("span", { className: "dt-lbl", textContent: "Room Logic" }),
      chipBtn(["rl_untested", "Untested (" + cRlUntested + ")"]),
      chipBtn(["rl_blocked", "Blocked (" + cRlBlocked + ")"]),
      mk("span", { className: "dt-sep" }),
      mk("span", { className: "dt-lbl", textContent: "Spot Geometry" }),
      chipBtn(["sg_auto", "Auto (" + cSgAuto + ")"]),
      chipBtn(["sg_fix", "Needs Fix (" + cSgFix + ")"]),
      mk("span", { className: "dt-sep" }),
      chipBtn(["out", "Out of Scope (" + cOut + ")"]),
      chipBtn(["all", "All (" + base.length + ")"])
    );
  }

  function render() {
    const wrap = byId("dt-table"), status = byId("dt-status"), scoresPanel = byId("panel-scores");
    if (!wrap) return;
    document.querySelectorAll("#dt-subtabs button").forEach(b => b.classList.toggle("on", b.dataset.sub === D.sub));
    const isDiff = D.sub === DIFF_SUB;
    const isUi = D.sub === UI_SUB;
    setFilterBarHidden(isDiff || isUi);
    renderHelp();
    if (isUi) {
      if (status) status.textContent = "";
      if (wrap.style) wrap.style.display = "none";
      if (scoresPanel && scoresPanel.style) scoresPanel.style.display = "flex";
      if (typeof window !== "undefined" && window.ScoreFrame && typeof window.ScoreFrame.open === "function") {
        return window.ScoreFrame.open();
      }
      return null;
    }
    if (scoresPanel && scoresPanel.style) scoresPanel.style.display = "none";
    if (wrap.style) wrap.style.display = "";
    if (isDiff) {
      if (status) status.textContent = "";
      if (typeof window !== "undefined" && window.DifficultyTab && window.DifficultyTab.render) {
        return window.DifficultyTab.render(wrap);
      }
      return null;
    }
    if (!D.data) return;
    const spec = tableSpec();
    renderGoalProgress();
    renderGoalStrip(spec.base);
    let rows = spec.rows.slice();
    if (D.sort) {
      const col = spec.cols.find(c => c.k === D.sort);
      const val = col && col.sortVal ? col.sortVal : r => r[D.sort];
      rows.sort((a, b) => (D.asc ? 1 : -1) * cmp(val(a), val(b)));
    }
    const shown = rows.slice(0, 400);
    const units = { kinds: ["kind", "kinds"], placements: ["placement", "placements"], gates: ["gate", "gates"] };
    const pair = units[D.sub] || ["row", "rows"];
    const unit = shown.length === 1 && rows.length === 1 ? pair[0] : pair[1];
    if (status) status.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " " + unit;
    const thead = mk("thead", {}, mk("tr", {}, ...spec.cols.map(c => {
      const th = mk("th", { textContent: c.l + (D.sort === c.k ? (D.asc ? " ▲" : " ▼") : "") });
      if (!c.nosort) { th.className = "sortable"; th.addEventListener("click", () => { if (D.sort === c.k) D.asc = !D.asc; else { D.sort = c.k; D.asc = true; } render(); syncHash(false); }); }
      return th;
    })));
    const tbody = mk("tbody", {}, ...shown.map(r => mk("tr", {}, ...spec.cols.map(c => {
      const val = c.fmt ? c.fmt(r) : (r[c.k] === undefined || r[c.k] === null ? "" : String(r[c.k]));
      return mk("td", {}, val);
    }))));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  function syncHash(push) {
    if (window.DevTools && window.DevTools.currentTab() === "data") window.DevTools.syncHash(!!push);
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (D.sub && D.sub !== "kinds") p.set("sub", D.sub);
    if (D.sub === DIFF_SUB || D.sub === UI_SUB) return p.toString();
    if (D.sub === "kinds") {
      if (D.pool && D.pool !== "all") p.set("pool", D.pool);
      if (D.status && D.status !== "all") p.set("status", D.status);
      if (D.kills) p.set("kills", "1");
    } else if (D.sub === "gates") {
      if (D.gateScope && D.gateScope !== "all") p.set("scope", D.gateScope);
    } else if (D.sub === "placements") {
      if (D.goal && D.goal !== "goal") p.set("goal", D.goal);
    } else if (D.goal && D.goal !== "all") {
      p.set("goal", D.goal);
    }
    if (D.q) p.set("q", D.q);
    if (D.map) p.set("map", D.map);
    if (D.sort) { p.set("sort", D.sort); if (!D.asc) p.set("asc", "0"); }
    return p.toString();
  }

  function normSub(raw) {
    const s = String(raw || "").toLowerCase();
    return s === LEGACY_UI_SUB ? UI_SUB : s;
  }

  function openGroups(filter) {
    if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.openRomfs === "function") {
      window.DevTools.openRomfs("groups", filter);
      return true;
    }
    return false;
  }

  async function applyHash(p) {
    const rawSub = normSub(p.get("sub") || "kinds");
    if (rawSub === "checks") {
      const qVal = p.get("q") || "";
      if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.openLogic === "function") {
        window.DevTools.openLogic("data_checks", qVal);
        return;
      }
    }
    if (rawSub === "groups" && openGroups(p.get("q") || undefined)) return;
    D.sub = VALID_SUBS.has(rawSub) ? rawSub : "kinds";
    D.goal = p.get("goal") || (D.sub === "placements" ? "goal" : "all");
    D.pool = poolOf(p.get("pool"));
    D.status = p.get("status") || "all";
    D.gateScope = p.get("scope") || p.get("goal") || "all";
    D.kills = p.get("kills") === "1";
    if (D.sub === "kinds" && !p.get("pool") && !p.get("status") && D.goal !== "all") {
      if (D.goal === "goal") D.pool = "goal";
      else if (D.goal === "kills") { D.pool = "goal"; D.kills = true; }
      else if (D.goal === "custom") D.pool = "custom";
      else if (D.goal === "done") D.status = "ready";
      else if (D.goal === "fix") D.status = "needs_work";
      else if (D.goal === "todo") D.status = "needs_work";
      else if (D.goal === "out") D.status = "out_of_scope";
    }
    D.q = p.get("q") || "";
    D.map = p.get("map") || "";
    D.sort = p.get("sort") || "";
    D.asc = p.get("asc") !== "0";
    const q = byId("dt-q"), mp = byId("dt-map");
    if (q) q.value = D.q;
    if (mp) mp.value = D.map;
    if (rawSub === "checks") syncHash(false);
    if (D.sub === DIFF_SUB || D.sub === UI_SUB) {
      return await render();
    }
    await ensureLoaded();
    if (mp) mp.value = D.map;
    return render();
  }

  function initDataTab() {
    document.querySelectorAll("#dt-subtabs button").forEach(b => {
      if (b.dataset.sub === DIFF_SUB) b.hidden = false;
      b.addEventListener("click", async () => {
        D.sub = b.dataset.sub;
        D.goal = D.sub === "placements" ? "goal" : "all";
        D.pool = "all";
        D.status = "all";
        D.gateScope = "all";
        D.kills = false;
        D.sort = "";
        D.asc = true;
        if (D.sub !== DIFF_SUB && D.sub !== UI_SUB && !D.loaded) await ensureLoaded();
        render();
        syncHash(true);
      });
    });
    const q = byId("dt-q"), mp = byId("dt-map"), clr = byId("dt-clear");
    if (q) q.addEventListener("input", () => { D.q = q.value; render(); syncHash(false); });
    if (mp) mp.addEventListener("change", () => { D.map = mp.value; render(); syncHash(false); });
    if (clr) clr.addEventListener("click", () => {
      D.q = ""; D.map = ""; D.goal = D.sub === "placements" ? "goal" : "all"; D.pool = "all"; D.status = "all"; D.gateScope = "all"; D.kills = false;
      if (q) q.value = "";
      if (mp) mp.value = "";
      render();
      syncHash(false);
    });
    const helpBtn = byId("dt-help-btn"), helpPop = byId("dt-help");
    if (helpBtn && helpPop) {
      renderHelp();
      helpBtn.addEventListener("click", e => {
        if (e && e.stopPropagation) e.stopPropagation();
        D.helpOpen = !D.helpOpen;
        renderHelp();
      });
      if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
        document.addEventListener("click", e => {
          if (!D.helpOpen) return;
          const t = e && e.target;
          if (isInside(t, helpBtn) || isInside(t, helpPop)) return;
          D.helpOpen = false;
          renderHelp();
        });
        document.addEventListener("keydown", e => {
          if (e && e.key === "Escape" && D.helpOpen) {
            D.helpOpen = false;
            renderHelp();
          }
        });
      }
      if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
        window.addEventListener("keydown", e => {
          if (e && e.key === "Escape" && D.helpOpen) {
            D.helpOpen = false;
            renderHelp();
          }
        });
      }
    }
  }

  window.DataStudio = {
    open: async function (sub, filter) {
      const want = sub ? normSub(sub) : "";
      if (want === "checks") {
        if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.openLogic === "function") {
          window.DevTools.openLogic("data_checks", filter !== undefined ? String(filter || "") : "");
          return;
        }
        sub = "kinds";
      }
      if (want === "groups" && openGroups(filter)) return;
      const nextSub = sub ? (VALID_SUBS.has(want) ? want : "kinds") : D.sub;
      if (nextSub !== D.sub) {
        D.sub = nextSub;
        D.goal = D.sub === "placements" ? "goal" : "all";
        D.pool = "all";
        D.status = "all";
        D.gateScope = "all";
        D.kills = false;
        D.sort = "";
        D.asc = true;
      }
      if (filter !== undefined) { D.q = String(filter || ""); const q = byId("dt-q"); if (q) q.value = D.q; }
      if (D.sub === DIFF_SUB || D.sub === UI_SUB) {
        await render();
        syncHash(false);
        return;
      }
      await ensureLoaded();
      render();
      syncHash(false);
    },
    openSearch: function (q) {
      if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.openLogic === "function") {
        window.DevTools.openLogic("data_checks", q === undefined || q === null ? "" : String(q));
        return null;
      }
      return window.DataStudio.open("kinds", q);
    },
    getHashParams,
    applyHash,
    reload: function () {
      D.loaded = false;
      const diffPromise = (typeof window !== "undefined" && window.DifficultyTab && window.DifficultyTab.reload)
        ? Promise.resolve(window.DifficultyTab.reload())
        : Promise.resolve(null);
      if (D.sub === UI_SUB) {
        const scoresPromise = (typeof window !== "undefined" && window.ScoreFrame && window.ScoreFrame.reload)
          ? Promise.resolve(window.ScoreFrame.reload())
          : Promise.resolve(null);
        return Promise.all([diffPromise, scoresPromise]);
      }
      return diffPromise.then(() => {
        if (D.sub === DIFF_SUB) {
          return render();
        }
        return ensureLoaded();
      });
    }
  };
  document.addEventListener("DOMContentLoaded", initDataTab);
})();
