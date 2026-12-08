(function () {
  "use strict";
  const D = { loaded: false, loading: false, sub: "kinds", q: "", map: "", sort: "", asc: true, data: null };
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
      D.checks = (cr && cr.ok) ? await cr.json() : [];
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
      s.modkit ? mk("span", { className: "dt-pill mk", textContent: "modkit notes" }) : mk("span", { className: "dt-pill dim", textContent: "standalone (no modkit)" })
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
    return String(a || "").localeCompare(String(b || ""));
  }

  function tableSpec() {
    const q = D.q.trim().toLowerCase(), mp = D.map;
    if (D.sub === "kinds") {
      let rows = (D.data.kinds || []).filter(r => !q || (r.kind + " " + r.name + " " + r.family + " " + r.base).toLowerCase().includes(q));
      return {
        cols: [
          { k: "name", l: "Name" },
          { k: "kind", l: "Actor Kind" },
          { k: "custom", l: "Source", fmt: r => mk("span", { className: "dt-pill " + (r.custom ? "mod" : "dim"), textContent: r.custom ? "custom" : "vanilla" }) },
          { k: "placements", l: "Placements" },
          { k: "maps", l: "Maps" },
          { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
            btn("Pack / AI", "dt-btn hot", () => window.DevTools.openGraphKind(r.kind), "Open actor pack & Blueprint AI graphs"),
            btn("Placements", "dt-btn", () => window.DevTools.openData("placements", r.kind), "Filter Placements to this enemy kind")
          ) }
        ],
        rows
      };
    }
    if (D.sub === "placements") {
      let rows = (D.data.placements || []).filter(r => (!mp || r.map === mp) && (!q || (r.kind + " " + r.map + " " + r.hash + " " + (r.groups || []).join(" ")).toLowerCase().includes(q)));
      return {
        cols: [
          { k: "kind", l: "Enemy Kind" },
          { k: "map", l: "Map" },
          { k: "file", l: "Layer", fmt: r => mk("span", { className: "dt-pill dim", textContent: r.file }) },
          { k: "pos", l: "Position", fmt: r => (r.pos || []).map(v => Number(v).toFixed(1)).join(", ") },
          { k: "hash", l: "Hash" },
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
      let rows = (D.data.groups || []).filter(r => (!mp || r.map === mp) && (!q || (r.logic + " " + r.map + " " + r.enemies + " " + r.key).toLowerCase().includes(q)));
      return {
        cols: [
          { k: "map", l: "Map" },
          { k: "logic", l: "Logic Module" },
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
    const checks = Array.isArray(D.checks) ? D.checks : [];
    let rows = checks.filter(c => (!mp || (c.maps || []).includes(mp)) && (!q || (c.n + " " + c.area + " " + (c.h || []).join(" ")).toLowerCase().includes(q)));
    return {
      cols: [
        { k: "n", l: "Check" },
        { k: "area", l: "Area" },
        { k: "maps", l: "Maps", fmt: r => (r.maps || []).join(", ") },
        { k: "_act", l: "Open in", nosort: true, fmt: r => mk("div", { className: "dt-acts" },
          btn("Map", "dt-btn hot", () => { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(r.n); }, "Show check on 3D Map"),
          btn("Deps", "dt-btn", () => { window.DevTools.switchTab("map"); if (typeof depShow === "function") depShow("check:" + r.n); }, "Show dependency tree")
        ) }
      ],
      rows
    };
  }

  function render() {
    const wrap = byId("dt-table"), status = byId("dt-status");
    if (!wrap || !D.data) return;
    document.querySelectorAll("#dt-subtabs button").forEach(b => b.classList.toggle("on", b.dataset.sub === D.sub));
    const spec = tableSpec();
    let rows = spec.rows.slice();
    if (D.sort) rows.sort((a, b) => (D.asc ? 1 : -1) * cmp(a[D.sort], b[D.sort]));
    const shown = rows.slice(0, 400);
    if (status) status.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " rows";
    const thead = mk("thead", {}, mk("tr", {}, ...spec.cols.map(c => {
      const th = mk("th", { textContent: c.l + (D.sort === c.k ? (D.asc ? " ▲" : " ▼") : "") });
      if (!c.nosort) { th.className = "sortable"; th.addEventListener("click", () => { if (D.sort === c.k) D.asc = !D.asc; else { D.sort = c.k; D.asc = true; } render(); }); }
      return th;
    })));
    const tbody = mk("tbody", {}, ...shown.map(r => mk("tr", {}, ...spec.cols.map(c => {
      const val = c.fmt ? c.fmt(r) : (r[c.k] === undefined || r[c.k] === null ? "" : String(r[c.k]));
      return mk("td", {}, val);
    }))));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  function initDataTab() {
    document.querySelectorAll("#dt-subtabs button").forEach(b => {
      b.addEventListener("click", () => { D.sub = b.dataset.sub; D.sort = ""; D.asc = true; render(); });
    });
    const q = byId("dt-q"), mp = byId("dt-map"), clr = byId("dt-clear");
    if (q) q.addEventListener("input", () => { D.q = q.value; render(); });
    if (mp) mp.addEventListener("change", () => { D.map = mp.value; render(); });
    if (clr) clr.addEventListener("click", () => { D.q = ""; D.map = ""; if (q) q.value = ""; if (mp) mp.value = ""; render(); });
  }

  window.DataStudio = {
    open: async function (sub, filter) {
      if (sub) D.sub = sub;
      if (filter !== undefined) { D.q = String(filter || ""); const q = byId("dt-q"); if (q) q.value = D.q; }
      await ensureLoaded();
      render();
    },
    reload: function () { D.loaded = false; return ensureLoaded(); }
  };
  document.addEventListener("DOMContentLoaded", initDataTab);
})();
