(function () {
  "use strict";
  const D = { loaded: false, loading: false, sub: "kinds", q: "", map: "", goal: "all", sort: "", asc: true, data: null, checks: [] };
  const byId = id => document.getElementById(id);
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

  async function ensureLoaded() {
    if (D.loaded || D.loading) return;
    D.loading = true;
    const status = byId("dt-status");
    if (status) status.textContent = "Loading live tables from romfs...";
    try {
      const [r, cr] = await Promise.all([
        fetch("/api/tables/summary", { cache: "no-store" }),
        fetch("/api/search", { cache: "no-store" }).catch(() => null)
      ]);
      if (!r.ok) throw new Error("HTTP " + r.status);
      D.data = await r.json();
      const cj = (cr && cr.ok) ? await cr.json() : {};
      D.checks = Array.isArray(cj) ? cj : (cj.checks || []);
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
      s.mod ? mk("span", { className: "dt-pill mod", textContent: "mod: " + s.mod }) : null,
      s.modkit ? mk("span", { className: "dt-pill mk", textContent: "modkit goal & notes" }) : mk("span", { className: "dt-pill dim", textContent: "standalone" })
    );
  }

  function fillMaps() {
    const sel = byId("dt-map");
    if (!sel || !D.data) return;
    const maps = new Set();
    (D.data.placements || []).forEach(p => { if (p.map) maps.add(p.map); });
    (D.data.groups || []).forEach(g => { if (g.map) maps.add(g.map); });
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
    ["hammer", "Hammer"], ["dins_fire", "Din's Fire"], ["hookshot", "Hookshot"], ["shield", "Shield"], ["bow", "Bow"]
  ];

  function killCell(r, w) {
    const v = r.kills && r.kills[w];
    if (v === true) return mk("span", { className: "dt-pill ok", textContent: "yes" });
    if (v === false) return mk("span", { className: "dt-pill dim", textContent: "no" });
    return mk("span", { className: "soft", textContent: "—" });
  }

  function passGoal(r) {
    if (D.goal === "all") return true;
    if (D.goal === "goal" || D.goal === "kills") return !!r.in_goal;
    if (D.goal === "out") return !r.in_goal;
    if (D.goal === "done") return r.status === "placed" || r.status === "swapped";
    if (D.goal === "fix") return r.status === "needs fixing";
    if (D.goal === "todo") return r.status === "in scope, not yet";
    if (D.goal === "custom") return !!r.custom;
    return true;
  }

  function statusPill(st) {
    const cls = st === "placed" || st === "swapped" ? "ok" : st === "needs fixing" ? "mod" : st === "in scope, not yet" ? "mk" : "dim";
    return mk("span", { className: "dt-pill " + cls, textContent: st || "-" });
  }

  function goalPill(v) {
    return mk("span", { className: "dt-pill " + (v ? "ok" : "dim"), textContent: v ? "in goal" : "out" });
  }

  function tableSpec() {
    const q = D.q.trim().toLowerCase(), mp = D.map;
    if (D.sub === "kinds") {
      const base = D.data.kinds || [];
      let rows = base.filter(r => passGoal(r) && (!q || (r.kind + " " + r.name + " " + r.family + " " + r.base + " " + r.status + " " + r.reason + " " + (r.can_kill || "") + " " + (r.pairs || "")).toLowerCase().includes(q)));
      if (D.goal === "kills") {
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
              btn("Placements", "dt-btn", () => window.DevTools.openData("placements", r.kind), "Filter Placements to this enemy kind")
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
          { k: "status", l: "Status", fmt: r => statusPill(r.status) },
          { k: "custom", l: "Source", fmt: r => mk("span", { className: "dt-pill " + (r.custom ? "mod" : "dim"), textContent: r.custom ? "custom" : "vanilla" }) },
          { k: "family", l: "Family" },
          { k: "rank", l: "Rank", fmt: r => r.rank ? String(r.rank) : "" },
          { k: "placements", l: "Count" },
          { k: "reason", l: "Note" },
          { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
            btn("Pack / AI", "dt-btn hot", () => window.DevTools.openGraphKind(r.kind), "Open actor pack & Blueprint AI graphs"),
            btn("Placements", "dt-btn", () => window.DevTools.openData("placements", r.kind), "Filter Placements to this enemy kind")
          ) }
        ],
        rows
      };
    }
    if (D.sub === "placements") {
      const base = D.data.placements || [];
      let rows = base.filter(r => passGoal(r) && (!mp || r.map === mp) && (!q || (r.kind + " " + r.map + " " + r.hash + " " + r.scope + " " + r.status + " " + r.reason + " " + (r.groups || []).join(" ")).toLowerCase().includes(q)));
      return {
        base,
        cols: [
          { k: "kind", l: "Enemy Kind" },
          { k: "map", l: "Map" },
          { k: "in_goal", l: "Goal", fmt: r => goalPill(r.in_goal) },
          { k: "status", l: "Status", fmt: r => statusPill(r.status) },
          { k: "scope", l: "Scope", fmt: r => mk("span", { className: "dt-pill dim", textContent: r.scope || "enemy" }) },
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
    if (D.sub === "groups") {
      const base = D.data.groups || [];
      let rows = base.filter(r => passGoal(r) && (!mp || r.map === mp) && (!q || (r.logic + " " + r.map + " " + r.enemies + " " + r.key).toLowerCase().includes(q)));
      return {
        base,
        cols: [
          { k: "map", l: "Map" },
          { k: "logic", l: "Logic Module" },
          { k: "in_goal", l: "Gate", fmt: r => goalPill(r.in_goal) },
          { k: "status", l: "Status", fmt: r => statusPill(r.status) },
          { k: "enemies", l: "Enemies" },
          { k: "refs", l: "Actors" },
          { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
            btn("Graph", "dt-btn hot", () => window.DevTools.openGraph(r.key, {}), "Open AiGroup in Graph"),
            btn("Map", "dt-btn", () => window.DevTools.openMapActor(r.map, "", {}), "Open this map in 3D Map")
          ) }
        ],
        rows
      };
    }
    const base = Array.isArray(D.checks) ? D.checks : [];
    let rows = base.filter(c => (!mp || (c.maps || []).includes(mp)) && (!q || (c.n + " " + c.area + " " + (c.h || []).join(" ")).toLowerCase().includes(q)));
    return {
      base: null,
      cols: [
        { k: "n", l: "Check" },
        { k: "area", l: "Area" },
        { k: "maps", l: "Maps", fmt: r => (r.maps || []).join(", ") },
        { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
          btn("Map", "dt-btn hot", () => { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(r.n); }, "Show check on 3D Map"),
          btn("Logic", "dt-btn", () => window.DevTools.openLogic({ sub: "deps", dep: "check:" + r.n }), "Show dependency tree in Logic tab")
        ) }
      ],
      rows
    };
  }

  function renderGoalStrip(base) {
    const box = byId("dt-goalbar");
    if (!box) return;
    if (!base) { box.style.display = "none"; return; }
    box.style.display = "flex";
    const cGoal = base.filter(r => r.in_goal).length;
    const cDone = base.filter(r => r.status === "placed" || r.status === "swapped").length;
    const cFix = base.filter(r => r.status === "needs fixing").length;
    const cTodo = base.filter(r => r.status === "in scope, not yet").length;
    const cOut = base.length - cGoal;
    const cCust = base.filter(r => r.custom).length;
    const chips = [
      ["all", "All (" + base.length + ")"],
      ["goal", "In Goal (" + cGoal + ")"],
      ["done", (D.sub === "kinds" ? "Placed" : "Swapped") + " (" + cDone + ")"],
      ["fix", "Needs Fixing (" + cFix + ")"],
      ["todo", "Not Yet (" + cTodo + ")"],
      ["out", "Out of Scope (" + cOut + ")"]
    ];
    if (D.sub === "kinds" && cCust) chips.push(["custom", "Custom (" + cCust + ")"]);
    if (D.sub === "kinds") chips.push(["kills", "Kill Tracker (" + cGoal + ")"]);
    box.replaceChildren(...chips.map(([k, label]) => {
      const b = mk("button", { className: "dt-chip" + (D.goal === k ? " on" : ""), textContent: label });
      b.addEventListener("click", () => { D.goal = k; render(); syncHash(true); });
      return b;
    }));
  }

  function render() {
    const wrap = byId("dt-table"), status = byId("dt-status");
    if (!wrap || !D.data) return;
    document.querySelectorAll("#dt-subtabs button").forEach(b => b.classList.toggle("on", b.dataset.sub === D.sub));
    const spec = tableSpec();
    renderGoalStrip(spec.base);
    let rows = spec.rows.slice();
    if (D.sort) {
      const col = spec.cols.find(c => c.k === D.sort);
      const val = col && col.sortVal ? col.sortVal : r => r[D.sort];
      rows.sort((a, b) => (D.asc ? 1 : -1) * cmp(val(a), val(b)));
    }
    const shown = rows.slice(0, 400);
    if (status) status.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " rows";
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
    if (D.goal && D.goal !== "all") p.set("goal", D.goal);
    if (D.q) p.set("q", D.q);
    if (D.map) p.set("map", D.map);
    if (D.sort) { p.set("sort", D.sort); if (!D.asc) p.set("asc", "0"); }
    return p.toString();
  }

  async function applyHash(p) {
    const validSubs = new Set(["kinds", "placements", "gates", "checks"]);
    const sub = p.get("sub") || "kinds";
    D.sub = validSubs.has(sub) ? sub : "kinds";
    D.goal = p.get("goal") || "all";
    D.q = p.get("q") || "";
    D.map = p.get("map") || "";
    D.sort = p.get("sort") || "";
    D.asc = p.get("asc") !== "0";
    const q = byId("dt-q"), mp = byId("dt-map");
    if (q) q.value = D.q;
    if (mp) mp.value = D.map;
    await ensureLoaded();
    if (mp) mp.value = D.map;
    render();
  }

  function initDataTab() {
    document.querySelectorAll("#dt-subtabs button").forEach(b => {
      b.addEventListener("click", () => { D.sub = b.dataset.sub; D.goal = "all"; D.sort = ""; D.asc = true; render(); syncHash(true); });
    });
    const q = byId("dt-q"), mp = byId("dt-map"), clr = byId("dt-clear");
    if (q) q.addEventListener("input", () => { D.q = q.value; render(); syncHash(false); });
    if (mp) mp.addEventListener("change", () => { D.map = mp.value; render(); syncHash(false); });
    if (clr) clr.addEventListener("click", () => { D.q = ""; D.map = ""; D.goal = "all"; if (q) q.value = ""; if (mp) mp.value = ""; render(); syncHash(false); });
  }

  window.DataStudio = {
    open: async function (sub, filter) {
      if (sub) D.sub = sub;
      if (filter !== undefined) { D.q = String(filter || ""); const q = byId("dt-q"); if (q) q.value = D.q; }
      await ensureLoaded();
      render();
      syncHash(false);
    },
    getHashParams,
    applyHash,
    reload: function () { D.loaded = false; return ensureLoaded(); }
  };
  document.addEventListener("DOMContentLoaded", initDataTab);
})();
