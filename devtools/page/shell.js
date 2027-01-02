(function () {
  "use strict";
  const TABS = ["map", "data", "logic", "actor_mod", "lighting", "ui_editor", "romfs", "settings"];
  const SUBS = { romfs: ["files", "graph", "groups", "flags", "actors"], actor_mod: ["color", "scale", "behavior"] };
  const SUB_PANES = {
    romfs: { files: "panel-files", graph: "panel-graph", groups: "panel-groups", flags: "panel-flags", actors: "panel-romfs-actors" },
    actor_mod: { color: "panel-recolor", scale: "sc-panel", behavior: "panel-behavior" }
  };
  const SUB_BARS = { romfs: "romfs-subtabs", actor_mod: "actor-mod-subtabs" };
  const LEGACY_TABS = { graph: ["romfs", "graph"], flags: ["romfs", "flags"], recolor: ["actor_mod", "color"] };
  const SCORE_SUB = "score_manager";
  const SCORE_HASH = "#tab=data&sub=" + SCORE_SUB;
  const subState = { romfs: "files", actor_mod: "color" };
  let currentTab = "map";
  let graphLoaded = false;
  let graphReady = false;
  let graphState = "";
  let pendingGraphState = null;
  let pendingGraphCb = null;
  let lastAppliedHash = null;

  const byId = id => document.getElementById(id);
  const domId = t => t.split("_").join("-");
  const GRAPH_KEYS = new Set(["m", "g", "n", "f", "fm", "fg", "fe", "ff", "fk", "fs", "fd", "fv", "gate", "gv", "gm", "nb", "no", "c", "gd", "h", "d"]);

  function validSub(tab, sub) {
    const s = String(sub || "").toLowerCase();
    return SUBS[tab] && SUBS[tab].includes(s) ? s : "";
  }

  function restParams(params) {
    const out = new URLSearchParams();
    for (const [k, v] of params.entries()) {
      if (k !== "tab" && k !== "sub") out.append(k, v);
    }
    return out.toString();
  }

  function subHash(tab, sub, rest) {
    return "#tab=" + tab + "&sub=" + sub + (rest ? "&" + rest : "");
  }

  function normalizeDataChecks(params) {
    const hp = new URLSearchParams();
    hp.set("sub", "data_checks");
    for (const [k, v] of params.entries()) {
      if (k !== "tab" && k !== "sub") hp.append(k, v);
    }
    return { tab: "logic", sub: "", graph: "", params: hp, rewriteHash: "#tab=logic&" + hp.toString() };
  }

  function scoreRoute() {
    return { tab: "data", sub: "", graph: "", params: new URLSearchParams("sub=" + SCORE_SUB), rewriteHash: SCORE_HASH };
  }

  function dataRoute(params) {
    const sub = (params.get("sub") || "").toLowerCase();
    if (sub === "checks") return normalizeDataChecks(params);
    if (sub === "groups") {
      return { tab: "romfs", sub: "groups", graph: "", params, rewriteHash: subHash("romfs", "groups", restParams(params)) };
    }
    if (sub === "ui_manager") return scoreRoute();
    return { tab: "data", sub: "", graph: "", params };
  }

  function parseHash(raw) {
    let s = String(raw || "").replace(/^#/, "");
    if (!s) return { tab: "map", sub: "", graph: "", params: new URLSearchParams() };
    const qm = s.indexOf("?");
    if (qm >= 0) {
      const head = s.slice(0, qm).toLowerCase(), tail = s.slice(qm + 1);
      if (head === "logic-graphs" || head === "graph" || head === "gate-graphs") {
        return { tab: "romfs", sub: "graph", graph: tail, params: new URLSearchParams(tail) };
      }
      if (head === "enemy-tables" || head === "data") {
        return dataRoute(new URLSearchParams(tail));
      }
      if (head === "kills") {
        const p = new URLSearchParams(tail);
        p.set("sub", "kinds");
        p.set("goal", "kills");
        return { tab: "data", sub: "", graph: "", params: p };
      }
    }
    if (s === "kills") {
      const p = new URLSearchParams();
      p.set("sub", "kinds");
      p.set("goal", "kills");
      return { tab: "data", sub: "", graph: "", params: p };
    }
    const p = new URLSearchParams(s);
    const t = (p.get("tab") || "").toLowerCase();
    if (t === "graph") {
      const gp = new URLSearchParams(s);
      gp.delete("tab");
      const g = gp.toString();
      return { tab: "romfs", sub: "graph", graph: g, params: p, rewriteHash: subHash("romfs", "graph", g) };
    }
    if (t === "romfs") {
      const sub = validSub("romfs", p.get("sub")) || ([...p.keys()].some(k => GRAPH_KEYS.has(k)) ? "graph" : "files");
      return { tab: "romfs", sub, graph: sub === "graph" ? restParams(p) : "", params: p };
    }
    if (t === "flags") {
      return { tab: "romfs", sub: "flags", graph: "", params: p, rewriteHash: subHash("romfs", "flags", restParams(p)) };
    }
    if (t === "scores") return scoreRoute();
    if (t === "data") return dataRoute(p);
    if (t === "recolor") {
      return { tab: "actor_mod", sub: "color", graph: "", params: p, rewriteHash: subHash("actor_mod", "color", restParams(p)) };
    }
    if (t === "behavior" || t === "fight") {
      return { tab: "actor_mod", sub: "behavior", graph: "", params: p, rewriteHash: subHash("actor_mod", "behavior", restParams(p)) };
    }
    if (t === "actor_mod") {
      const rawSub = (p.get("sub") || "").toLowerCase();
      if (rawSub === "fight") {
        return { tab: "actor_mod", sub: "behavior", graph: "", params: p, rewriteHash: subHash("actor_mod", "behavior", restParams(p)) };
      }
      return { tab: "actor_mod", sub: validSub("actor_mod", rawSub) || "color", graph: "", params: p };
    }
    if (t === "logic" || t === "settings" || t === "map" || t === "ui_editor" || t === "lighting") {
      return { tab: t, sub: "", graph: "", params: p };
    }
    if (t === "deps") {
      const lp = new URLSearchParams(s);
      lp.set("sub", "deps");
      return { tab: "logic", sub: "", graph: "", params: lp };
    }
    if ((p.get("ltab") || "").toLowerCase() === "settings") {
      return { tab: "settings", sub: "", graph: "", params: p };
    }
    if (!p.has("map") && !p.has("cam")) {
      for (const k of p.keys()) {
        if (GRAPH_KEYS.has(k)) return { tab: "romfs", sub: "graph", graph: s, params: p };
      }
    }
    return { tab: "map", sub: "", graph: "", params: p };
  }

  function writeHash(h, push) {
    const next = h ? (h.startsWith("#") ? h : "#" + h) : "";
    if (next === location.hash) { lastAppliedHash = next; return; }
    lastAppliedHash = next;
    const url = next || (location.pathname + location.search);
    try {
      if (push) history.pushState(null, "", url);
      else history.replaceState(null, "", url);
    } catch {
      try { location.hash = next; } catch {}
    }
  }

  function subParams(tab, sub) {
    if (tab === "romfs" && sub === "graph") return graphState;
    if (tab === "romfs" && sub === "files") return window.FilesStudio && window.FilesStudio.getHashParams ? window.FilesStudio.getHashParams() : "";
    if (tab === "romfs" && sub === "groups") return window.GroupsStudio && window.GroupsStudio.getHashParams ? window.GroupsStudio.getHashParams() : "";
    if (tab === "romfs" && sub === "flags") return window.FlagsStudio && window.FlagsStudio.getHashParams ? window.FlagsStudio.getHashParams() : "";
    if (tab === "romfs" && sub === "actors") return window.ActorsStudio && window.ActorsStudio.getHashParams ? window.ActorsStudio.getHashParams() : "";
    if (tab === "actor_mod" && sub === "color") return window.RecolorStudio && window.RecolorStudio.getHashParams ? window.RecolorStudio.getHashParams() : "";
    if (tab === "actor_mod" && sub === "scale") return window.ScaleStudio && window.ScaleStudio.getHashParams ? window.ScaleStudio.getHashParams() : "";
    if (tab === "actor_mod" && sub === "behavior") return window.FightStudio ? window.FightStudio.getHashParams() : "";
    return "";
  }

  function syncHash(push) {
    if (currentTab === "map") {
      if (window.mapview && window.mapview.S && window.mapview.S.map && window.mapview.hashText) {
        writeHash(window.mapview.hashText(), push);
      } else {
        writeHash("#tab=map", push);
      }
      return;
    }
    if (SUBS[currentTab]) {
      const sub = subState[currentTab];
      writeHash(subHash(currentTab, sub, subParams(currentTab, sub)), push);
      return;
    }
    if (currentTab === "data") {
      const s = window.DataStudio && window.DataStudio.getHashParams ? window.DataStudio.getHashParams() : "";
      writeHash(s ? "#tab=data&" + s : "#tab=data", push);
      return;
    }
    if (currentTab === "logic") {
      const s = window.LogicEditor && window.LogicEditor.getHashParams ? window.LogicEditor.getHashParams() : "";
      writeHash(s ? "#tab=logic&" + s : "#tab=logic", push);
      return;
    }
    if (currentTab === "lighting") {
      const s = window.LightingStudio && window.LightingStudio.getHashParams ? window.LightingStudio.getHashParams() : "";
      writeHash(s ? "#tab=lighting&" + s : "#tab=lighting", push);
      return;
    }
    if (currentTab === "settings") {
      writeHash("#tab=settings", push);
    }
  }

  function postGraph(op, s) {
    const f = byId("graph-frame");
    const w = f && f.contentWindow;
    if (!w) return;
    try { w.postMessage({ t: "ootrr-parent", v: 1, op, s: String(s || "") }, "*"); } catch {}
  }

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

  function showScoreManagerFallback() {
    const gb = byId("dt-goalbar");
    if (gb) gb.style.display = "none";
    const tbl = byId("dt-table");
    if (tbl) tbl.style.display = "none";
    const ps = byId("panel-scores");
    if (ps) ps.style.display = "flex";
    if (window.ScoreFrame && window.ScoreFrame.open) window.ScoreFrame.open();
  }

  function showSub(tab, sub) {
    const next = validSub(tab, sub) || subState[tab];
    subState[tab] = next;
    SUBS[tab].forEach(s => {
      const p = byId(SUB_PANES[tab][s]);
      if (p) p.style.display = s === next ? "flex" : "none";
    });
    document.querySelectorAll("#" + SUB_BARS[tab] + " button").forEach(b => b.classList.toggle("on", b.dataset.sub === next));
  }

  function openSub(tab) {
    const sub = subState[tab];
    if (tab === "romfs" && sub === "files" && window.FilesStudio) window.FilesStudio.open();
    if (tab === "romfs" && sub === "groups" && window.GroupsStudio) window.GroupsStudio.open();
    if (tab === "romfs" && sub === "flags" && window.FlagsStudio) window.FlagsStudio.open();
    if (tab === "romfs" && sub === "actors" && window.ActorsStudio) window.ActorsStudio.open();
    if (tab === "actor_mod" && sub === "color" && window.RecolorStudio) window.RecolorStudio.open();
    if (tab === "actor_mod" && sub === "scale" && window.ScaleStudio) window.ScaleStudio.open();
    if (tab === "actor_mod" && sub === "behavior" && window.FightStudio) window.FightStudio.open();
  }

  function switchTab(tab, opts) {
    opts = opts || {};
    if (tab === "scores") {
      switchTab("data", { skipHash: true, skipOpen: true });
      if (!opts.skipOpen) {
        if (window.DataStudio && window.DataStudio.open) window.DataStudio.open(SCORE_SUB);
        else showScoreManagerFallback();
      }
      if (!opts.skipHash) writeHash(SCORE_HASH, !!opts.push);
      return;
    }
    let sub = opts.sub;
    if (LEGACY_TABS[tab]) {
      sub = LEGACY_TABS[tab][1];
      tab = LEGACY_TABS[tab][0];
    }
    currentTab = tab;
    closeMapPops();
    document.body.dataset.tab = tab;
    TABS.forEach(t => {
      const b = byId("tab-" + domId(t)), p = byId("panel-" + domId(t));
      if (b) b.classList.toggle("on", t === tab);
      if (p) p.style.display = t === tab ? "flex" : "none";
    });
    if (tab !== "data") {
      const ps = byId("panel-scores");
      if (ps) ps.style.display = "none";
    }
    if (SUBS[tab]) showSub(tab, sub);
    if (tab === "romfs" && subState.romfs === "graph") ensureGraphFrame();
    if (SUBS[tab] && !opts.skipOpen) openSub(tab);
    if (tab === "data" && window.DataStudio && !opts.skipOpen) window.DataStudio.open();
    if (tab === "logic" && window.LogicEditor && !opts.skipOpen) window.LogicEditor.open();
    if (tab !== "lighting" && window.LightingStudio && window.LightingStudio.close) window.LightingStudio.close();
    if (tab === "lighting" && window.LightingStudio && !opts.skipOpen) window.LightingStudio.open();
    if (tab === "ui_editor" && window.UIEditor && !opts.skipOpen) window.UIEditor.open();
    if (tab === "map" && window.mapview && window.mapview.draw) {
      setTimeout(() => { window.dispatchEvent(new Event("resize")); window.mapview.draw(); }, 20);
    }
    if (!opts.skipHash) syncHash(!!opts.push);
  }

  function reloadGraph() {
    const f = byId("graph-frame");
    if (!f) return;
    graphReady = false;
    const active = currentTab === "romfs" && romfsSub === "graph";
    if (active) {
      graphLoaded = true;
      f.src = "/graph/logic-graphs.html?t=" + Date.now();
    } else if (graphLoaded) {
      graphLoaded = false;
      f.src = "about:blank";
    }
  }

  function ensureGraphFrame(cb) {
    const f = byId("graph-frame");
    if (cb) pendingGraphCb = cb;
    if (!f) return;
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

  function applySubRoute(r) {
    if (r.tab === "romfs" && r.sub === "graph") {
      graphState = r.graph;
      switchTab("romfs", { sub: "graph", skipHash: true });
      if (graphReady) postGraph("link", r.graph);
      else { pendingGraphState = r.graph; ensureGraphFrame(); }
      return;
    }
    switchTab(r.tab, { sub: r.sub, skipHash: true, skipOpen: true });
    if (currentTab !== r.tab) return;
    const studio = r.sub === "files" ? window.FilesStudio : r.sub === "groups" ? window.GroupsStudio : r.sub === "flags" ? window.FlagsStudio : r.sub === "actors" ? window.ActorsStudio : r.sub === "color" ? window.RecolorStudio : r.sub === "scale" ? window.ScaleStudio : r.sub === "behavior" ? window.FightStudio : null;
    if (studio && studio.applyHash) studio.applyHash(r.params);
    else if (studio) studio.open();
  }

  function applyHashRoute(raw, isInit) {
    const h = String(raw || "");
    if (!isInit && h === lastAppliedHash) return;
    lastAppliedHash = h;
    const r = parseHash(h);
    if (SUBS[r.tab]) {
      applySubRoute(r);
      if (r.rewriteHash && currentTab === r.tab) writeHash(r.rewriteHash, false);
      return;
    }
    if (r.tab === "data") {
      switchTab("data", { skipHash: true, skipOpen: true });
      if (window.DataStudio && window.DataStudio.applyHash) window.DataStudio.applyHash(r.params);
      else if (window.DataStudio) window.DataStudio.open();
      else if ((r.params.get("sub") || "").toLowerCase() === SCORE_SUB) showScoreManagerFallback();
      if (r.rewriteHash) writeHash(r.rewriteHash, false);
      return;
    }
    if (r.tab === "logic") {
      switchTab("logic", { skipHash: true, skipOpen: true });
      if (window.LogicEditor && window.LogicEditor.applyHash) window.LogicEditor.applyHash(r.params);
      else if (window.LogicEditor) window.LogicEditor.open();
      if (r.rewriteHash) writeHash(r.rewriteHash, false);
      return;
    }
    if (r.tab === "lighting") {
      switchTab("lighting", { skipHash: true, skipOpen: true });
      if (window.LightingStudio && window.LightingStudio.applyHash) window.LightingStudio.applyHash(r.params);
      else if (window.LightingStudio) window.LightingStudio.open();
      return;
    }
    if (r.tab === "settings") {
      switchTab("settings", { skipHash: true });
      return;
    }
    switchTab("map", { skipHash: true });
    if (!isInit && window.mapview && window.mapview.applyMapHash) window.mapview.applyMapHash();
    const mp = r.params;
    const targetMap = mp.get("map") || "";
    const targetPlacement = mp.get("placement") || "";
    const targetGate = mp.get("gate") || "";
    const targetFocus = mp.get("focus") || "";
    const wantEm = mp.get("em") === "1";
    if (targetPlacement || targetGate || wantEm) {
      const runTarget = () => {
        if (targetPlacement) openMapPlacement(targetMap, { id: targetPlacement, hash: targetPlacement, focus: targetFocus });
        else if (targetGate) openMapGate(targetMap, targetGate);
        else if (wantEm && typeof window.emOpenPanel === "function") window.emOpenPanel({ clearPlace: false });
      };
      if (isInit) setTimeout(runTarget, 120);
      else runTarget();
    }
  }

  let mapJumpSeq = 0;

  function resolveMapName(maps, mapName) {
    if (!mapName) return "";
    const list = Array.isArray(maps) ? maps : [];
    const target = list.find(m => m.name === mapName)
      || list.find(m => m.area === mapName)
      || list.find(m => m.name.replace(/_(Adult|Child).*$/, "") === mapName);
    return target ? target.name : mapName;
  }

  function showMapToast(msg) {
    const t = byId("toast");
    if (!t || !msg) return;
    t.textContent = msg;
    t.style.display = "block";
    clearTimeout(t._timer);
    t._timer = setTimeout(() => { t.style.display = "none"; }, 3200);
  }

  function nextMapJumpSeq() {
    mapJumpSeq += 1;
    return mapJumpSeq;
  }

  function isMapJumpCurrent(seq) {
    return seq === mapJumpSeq;
  }

  async function openMapActor(mapName, actorHash, opts) {
    opts = opts || {};
    const seq = nextMapJumpSeq();
    switchTab("map", { push: true });
    if (!window.mapview) return;
    const mv = window.mapview;
    if (mapName) {
      const want = resolveMapName(mv.S.maps, mapName);
      const cur = mv.S.map;
      const already = cur && (cur.name === want || cur.name === mapName || cur.area === mapName);
      if (!already && want) {
        await mv.openMap(want, undefined, true);
        if (!isMapJumpCurrent(seq)) return;
      }
    }
    const wantPos = (opts.focusPos && opts.focusPos.length === 3) ? opts.focusPos
      : (opts.preferPos && opts.pos && opts.pos.length === 3) ? opts.pos : null;
    if (actorHash) {
      const hStr = String(actorHash);
      const i = (mv.S.rows || []).findIndex(r => r.h === hStr);
      if (i >= 0) {
        if (typeof reveal === "function") reveal(i);
        mv.S.t = (wantPos || mv.S.rows[i].p).slice();
        mv.S.d = Math.min(mv.S.d || 30, wantPos ? 18 : 28);
        mv.select(i);
        if (wantPos && mv.draw) mv.draw();
        syncHash(false);
        return;
      }
    }
    if (wantPos || (opts.pos && opts.pos.length === 3)) {
      const pt = wantPos || opts.pos;
      mv.S.t = pt.slice();
      mv.S.d = Math.min(mv.S.d || 30, wantPos ? 18 : 28);
      mv.draw();
      syncHash(false);
      return;
    }
    if (actorHash) showMapToast(`Actor ${actorHash} not found on ${mv.S.map ? mv.S.map.name : mapName || "this map"}.`);
  }

  async function openMapPlacement(mapName, opts) {
    opts = opts || {};
    if (typeof window.openMapPlacement === "function") {
      return window.openMapPlacement(mapName, opts);
    }
    return openMapActor(mapName, opts.hash || "", { pos: opts.pos, preferPos: opts.focus === "alt" });
  }

  async function openMapGate(mapName, gateId) {
    if (typeof window.openMapGate === "function") {
      return window.openMapGate(mapName, gateId);
    }
    return openMapActor(mapName, null, {});
  }

  function hrefMapPlacement(mapName, opts) {
    opts = opts || {};
    const p = new URLSearchParams();
    if (mapName) p.set("map", mapName);
    const idOrHash = opts.id || opts.hex || opts.hash || "";
    if (idOrHash) p.set("placement", String(idOrHash));
    if (opts.focus) p.set("focus", String(opts.focus));
    p.set("em", "1");
    const pt = opts.pos;
    if (Array.isArray(pt) && pt.length === 3) {
      p.set("cam", ["orbit", ...pt.map(v => +Number(v).toFixed(3)), 12, 0.8, -0.5].join(","));
    }
    return "#" + p.toString();
  }

  function hrefMapGate(mapName, gateId) {
    const p = new URLSearchParams();
    if (mapName) p.set("map", mapName);
    if (gateId) p.set("gate", String(gateId));
    p.set("em", "1");
    return "#" + p.toString();
  }

  function hrefData(sub, filter, opts) {
    opts = opts || {};
    const p = new URLSearchParams();
    p.set("tab", "data");
    if (sub) p.set("sub", String(sub));
    if (filter) p.set("q", String(filter));
    if (opts.exact) p.set("goal", "all");
    else if (opts.goal) p.set("goal", String(opts.goal));
    if (opts.map) p.set("map", String(opts.map));
    return "#" + p.toString();
  }

  function hrefGraph(key, opts) {
    opts = opts || {};
    const gp = new URLSearchParams();
    if (key) gp.set("g", String(key));
    if (opts.map) gp.set("m", String(opts.map));
    if (opts.actorHash) gp.set("a", String(opts.actorHash));
    return subHash("romfs", "graph", gp.toString());
  }

  function hrefGraphKind(kind) {
    const gp = new URLSearchParams();
    if (kind) gp.set("k", String(kind));
    return subHash("romfs", "graph", gp.toString());
  }

  function navLink(label, cls, href, onClick, title) {
    const a = document.createElement("a");
    a.className = cls || "dt-btn";
    a.href = href || "#";
    a.textContent = label;
    if (title) a.title = title;
    a.addEventListener("click", e => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      if (typeof onClick === "function") onClick(e);
    });
    return a;
  }

  function invalidateData() {
    if (window.DataStudio && typeof window.DataStudio.invalidate === "function") {
      window.DataStudio.invalidate();
    }
  }

  function showGraph(cb) {
    if (!graphReady) { graphState = ""; pendingGraphState = ""; }
    switchTab("romfs", { sub: "graph", push: true });
    ensureGraphFrame(cb);
  }

  function openGraph(key, opts) {
    showGraph(b => b.openGroup(key, opts || {}));
  }

  function openGraphKind(kind) {
    showGraph(b => b.openKind(kind));
  }

  function openEventFlow(name) {
    showGraph(b => b.openEventFlow(name));
  }

  function openFlag(query) {
    switchTab("romfs", { sub: "flags", push: true, skipOpen: true });
    if (window.FlagsStudio) window.FlagsStudio.open(query);
  }

  function openRomfs(sub, filter) {
    const next = validSub("romfs", sub) || "graph";
    if (next === "flags") { openFlag(filter); return; }
    if (next === "groups") {
      switchTab("romfs", { sub: "groups", push: true, skipOpen: true });
      if (window.GroupsStudio) window.GroupsStudio.open(filter);
      return;
    }
    if (next === "files") {
      switchTab("romfs", { sub: "files", push: true, skipOpen: true });
      if (window.FilesStudio) window.FilesStudio.open(filter);
      return;
    }
    switchTab("romfs", { sub: "graph", push: true });
  }

  function openData(sub, filter, opts) {
    if (sub === "checks") {
      openLogic("data_checks", filter);
      return;
    }
    if (sub === "groups") {
      openRomfs("groups", filter);
      return;
    }
    if (sub === "ui_manager") sub = SCORE_SUB;
    const isScore = sub === SCORE_SUB;
    switchTab("data", { push: true, skipOpen: true, skipHash: isScore });
    if (window.DataStudio) {
      if (isScore) writeHash(SCORE_HASH, true);
      window.DataStudio.open(sub, filter, opts);
    } else if (isScore) {
      showScoreManagerFallback();
      writeHash(SCORE_HASH, true);
    }
  }

  function openLogic(opts, filter) {
    if (typeof opts === "string") {
      const sub = opts;
      opts = filter !== undefined ? { sub, q: String(filter || "") } : { sub };
    } else {
      opts = opts || {};
    }
    const isChecks = opts.sub === "data_checks" && !(window.LogicEditor && window.LogicEditor.getHashParams);
    switchTab("logic", { push: true, skipOpen: true, skipHash: isChecks });
    if (isChecks) {
      const hp = new URLSearchParams();
      hp.set("sub", "data_checks");
      if (opts.q) hp.set("q", opts.q);
      writeHash("#tab=logic&" + hp.toString(), true);
    }
    if (window.LogicEditor) window.LogicEditor.open(opts);
    if (opts.dep && typeof depRoot === "function") depRoot(opts.dep);
  }

  function openActorMod(sub) {
    switchTab("actor_mod", { sub: validSub("actor_mod", sub) || "color", push: true });
  }

  function openScale(kind) {
    switchTab("actor_mod", { sub: "scale", push: true, skipOpen: true });
    if (window.ScaleStudio) window.ScaleStudio.open(kind ? { kind } : {});
  }

  function openRecolor(kind) {
    switchTab("actor_mod", { sub: "color", push: true, skipOpen: true });
    if (window.RecolorStudio) window.RecolorStudio.open(kind ? { kind } : {});
  }

  function openScores() {
    openData(SCORE_SUB);
  }

  function openUiEditor() {
    switchTab("ui_editor", { push: true });
  }

  function openLighting(area) {
    switchTab("lighting", { push: true, skipOpen: true });
    if (window.LightingStudio) {
      if (area && window.LightingStudio.applyHash) window.LightingStudio.applyHash(new URLSearchParams({ area }));
      else window.LightingStudio.open();
    }
  }

  window.addEventListener("message", ev => {
    const f = byId("graph-frame");
    if (!f || ev.source !== f.contentWindow) return;
    const m = ev.data;
    if (!m || typeof m !== "object" || m.t !== "ootrr-table" || m.v !== 1) return;
    if (m.op === "ready") {
      graphReady = true;
      const initStr = pendingGraphState !== null ? pendingGraphState : graphState;
      pendingGraphState = null;
      postGraph("init", initStr);
      if (pendingGraphCb) { const fn = pendingGraphCb; pendingGraphCb = null; runOnBridge(fn); }
      return;
    }
    if (m.op === "state") {
      graphState = String(m.s || "");
      if (currentTab === "romfs" && subState.romfs === "graph") {
        writeHash(subHash("romfs", "graph", graphState), !!m.push);
      }
    }
  });

  window.addEventListener("hashchange", () => applyHashRoute(location.hash, false));
  window.addEventListener("popstate", () => applyHashRoute(location.hash, false));

  window.DevTools = {
    switchTab,
    resolveMapName,
    nextMapJumpSeq,
    isMapJumpCurrent,
    showMapToast,
    openMapActor,
    openMapPlacement,
    openMapGate,
    hrefMapPlacement,
    hrefMapGate,
    hrefData,
    hrefGraph,
    hrefGraphKind,
    navLink,
    invalidateData,
    reloadGraph,
    openGraph,
    openGraphKind,
    openEventFlow,
    openData,
    openFlag,
    openLogic,
    openRomfs,
    openActorMod,
    openRecolor,
    openScale,
    openScores,
    openUiEditor,
    openLighting,
    closeMapPops,
    syncHash,
    parseHashTab: raw => parseHash(raw).tab,
    currentTab: () => currentTab,
    currentSub: () => (SUBS[currentTab] ? subState[currentTab] : "")
  };

  document.addEventListener("DOMContentLoaded", () => {
    TABS.forEach(t => {
      const b = byId("tab-" + domId(t));
      if (b) b.addEventListener("click", () => switchTab(t, { push: true }));
    });
    Object.keys(SUB_BARS).forEach(tab => {
      document.querySelectorAll("#" + SUB_BARS[tab] + " button").forEach(b => {
        b.addEventListener("click", () => switchTab(tab, { sub: b.dataset.sub, push: true }));
      });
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
    if (location.hash) applyHashRoute(location.hash, true);
  });
})();
