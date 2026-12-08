(function () {
  "use strict";
  let currentTab = "map";
  let graphLoaded = false;

  const byId = id => document.getElementById(id);

  function switchTab(tab) {
    currentTab = tab;
    const isMap = tab === "map", isGraph = tab === "graph", isData = tab === "data";
    document.body.dataset.tab = tab;
    byId("tab-map").classList.toggle("on", isMap);
    byId("tab-graph").classList.toggle("on", isGraph);
    byId("tab-data").classList.toggle("on", isData);
    byId("side").style.display = isMap ? "" : "none";
    byId("app").classList.toggle("full-pane", !isMap);
    byId("view").style.display = isMap ? "" : "none";
    byId("deps").style.display = "none";
    byId("panel-graph").style.display = isGraph ? "flex" : "none";
    byId("panel-data").style.display = isData ? "flex" : "none";
    if (isGraph) ensureGraphFrame();
    if (isData && window.DataStudio) window.DataStudio.open();
    if (isMap && window.mapview && window.mapview.draw) setTimeout(() => { window.dispatchEvent(new Event("resize")); window.mapview.draw(); }, 20);
  }

  let pendingGraphCb = null;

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

  window.DevTools = {
    switchTab,
    openMapActor,
    openGraph,
    openGraphKind,
    openData,
    currentTab: () => currentTab
  };

  document.addEventListener("DOMContentLoaded", () => {
    const tm = byId("tab-map"), tg = byId("tab-graph"), td = byId("tab-data");
    if (tm) tm.addEventListener("click", () => switchTab("map"));
    if (tg) tg.addEventListener("click", () => switchTab("graph"));
    if (td) td.addEventListener("click", () => switchTab("data"));
  });
})();
