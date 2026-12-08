(function () {
  "use strict";
  let currentTab = "map";
  let graphLoaded = false;
  let pendingGraphCb = null;

  const byId = id => document.getElementById(id);

  function closeMapPops() {
    document.querySelectorAll(".m-pop").forEach(p => { p.style.display = "none"; });
    document.querySelectorAll("#map-ribbon button[data-pop]").forEach(b => b.classList.remove("on"));
  }

  function toggleMapPop(btn) {
    const id = btn.dataset.pop, pop = byId(id);
    if (!pop) return;
    const wasOpen = pop.style.display === "block";
    closeMapPops();
    if (wasOpen) return;
    const r = btn.getBoundingClientRect();
    pop.style.display = "block";
    const w = pop.offsetWidth || 320;
    pop.style.top = Math.round(r.bottom + 4) + "px";
    pop.style.left = Math.max(8, Math.min(Math.round(r.left), window.innerWidth - w - 10)) + "px";
    btn.classList.add("on");
  }

  function switchTab(tab) {
    currentTab = tab;
    closeMapPops();
    const tabs = ["map", "graph", "data", "logic", "settings"];
    document.body.dataset.tab = tab;
    tabs.forEach(t => {
      const b = byId("tab-" + t), p = byId("panel-" + t);
      if (b) b.classList.toggle("on", t === tab);
      if (p) p.style.display = t === tab ? "flex" : "none";
    });
    if (tab === "graph") ensureGraphFrame();
    if (tab === "data" && window.DataStudio) window.DataStudio.open();
    if (tab === "logic" && window.LogicEditor) window.LogicEditor.open();
    if (tab === "map" && window.mapview && window.mapview.draw) {
      setTimeout(() => { window.dispatchEvent(new Event("resize")); window.mapview.draw(); }, 20);
    }
  }

  function ensureGraphFrame(cb) {
    const f = byId("graph-frame");
    if (cb) pendingGraphCb = cb;
    if (!graphLoaded) {
      graphLoaded = true;
      f.addEventListener("load", () => {
        if (pendingGraphCb) { const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn); }
      }, { once: true });
      f.src = "/graph/logic-graphs.html";
      return;
    }
    if (pendingGraphCb && f.contentWindow && f.contentWindow.location && f.contentWindow.location.pathname.includes("logic-graphs")) {
      const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn);
    }
  }

  function runOnBridge(cb) {
    const f = byId("graph-frame");
    const w = f && f.contentWindow;
    if (!w) return;
    if (w.GraphBridge) { cb(w.GraphBridge); return; }
    w._pendingBridge = cb;
  }

  async function openMapActor(mapName, actorHash, opts) {
    opts = opts || {};
    switchTab("map");
    if (!window.mapview) return;
    const mv = window.mapview;
    if (mapName && (!mv.S.map || (mv.S.map.name !== mapName && mv.S.map.area !== mapName))) {
      const target = (mv.S.maps || []).find(m => m.name === mapName) || (mv.S.maps || []).find(m => m.area === mapName);
      if (target) await mv.openMap(target.name, undefined, true);
    }
    if (actorHash) {
      const hStr = String(actorHash);
      const i = (mv.S.rows || []).findIndex(r => r.h === hStr);
      if (i >= 0) {
        if (typeof reveal === "function") reveal(i);
        mv.S.t = mv.S.rows[i].p.slice();
        mv.S.d = Math.min(mv.S.d || 30, 28);
        mv.select(i);
        return;
      }
    }
    if (opts.pos && opts.pos.length === 3) {
      mv.S.t = opts.pos.slice();
      mv.S.d = Math.min(mv.S.d || 30, 28);
      mv.draw();
    }
  }

  function openGraph(key, opts) {
    switchTab("graph");
    ensureGraphFrame(b => b.openGroup(key, opts || {}));
  }

  function openGraphKind(kind) {
    switchTab("graph");
    ensureGraphFrame(b => b.openKind(kind));
  }

  function openData(sub, filter) {
    switchTab("data");
    if (window.DataStudio) window.DataStudio.open(sub, filter);
  }

  function openLogic(opts) {
    opts = opts || {};
    switchTab("logic");
    if (window.LogicEditor) window.LogicEditor.open(opts);
    if (opts.dep && typeof depRoot === "function") depRoot(opts.dep);
  }

  window.DevTools = {
    switchTab,
    openMapActor,
    openGraph,
    openGraphKind,
    openData,
    openLogic,
    closeMapPops,
    currentTab: () => currentTab
  };

  document.addEventListener("DOMContentLoaded", () => {
    ["map", "graph", "data", "logic", "settings"].forEach(t => {
      const b = byId("tab-" + t);
      if (b) b.addEventListener("click", () => switchTab(t));
    });
    document.querySelectorAll("#map-ribbon button[data-pop]").forEach(b => {
      b.addEventListener("click", e => { e.stopPropagation(); toggleMapPop(b); });
    });
    document.addEventListener("click", e => {
      if (!e.target.closest || (!e.target.closest(".m-pop") && !e.target.closest("#map-ribbon button[data-pop]"))) closeMapPops();
    });
    window.addEventListener("keydown", e => { if (e.key === "Escape") closeMapPops(); });
    const mapsEl = byId("maps");
    if (mapsEl) mapsEl.addEventListener("click", () => setTimeout(closeMapPops, 40));
  });
})();
