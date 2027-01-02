(function () {
  "use strict";
  const F = {
    loaded: false, loading: false,
    rows: [], types: {}, total: 0, named: 0,
    q: "", filter: "all", sort: "name", asc: true,
    activeFlag: ""
  };
  const byId = id => document.getElementById(id);
  const mk = (tag, props, ...kids) => {
    if (typeof window !== "undefined" && window.DtDom && window.DtDom.mk) return window.DtDom.mk(tag, props, ...kids);
    const e = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (v !== null && v !== undefined) e.setAttribute(k, v);
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  };

  function syncHash(push) {
    if (window.DevTools && window.DevTools.currentTab() === "romfs" && window.DevTools.currentSub && window.DevTools.currentSub() === "flags") window.DevTools.syncHash(!!push);
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (F.q) p.set("q", F.q);
    if (F.filter && F.filter !== "all") p.set("filter", F.filter);
    if (F.activeFlag) p.set("flag", F.activeFlag);
    return p.toString();
  }

  const W = {
    timer: 0, busy: false, since: 0, run: -1, pid: null, state: "", why: "", missed: 0,
    flags: new Map(), values: new Map(), byHex: new Map(), hidden: new Set(), origin: new Map(), failed: new Set(), held: false,
    log: [], lines: [], i: 0, got: 0,
    paused: false, quiet: true, bools: false, saved: false, timeline: false, sinceMark: false, drawn: ""
  };
  const POLL_MS = 500, NOISY_N = 12, NOISY_MS = 15000, HOT_MS = 5000, KEEP = 12, FEED_MAX = 200, WANT_MAX = 64, LOG_MAX = 2000;

  function shownValue(v, ty) {
    if (v === null || v === undefined) return "?";
    if (ty === "Bool") return v === true || v === 1 ? "true" : "false";
    return String(v);
  }

  function resetFeed() {
    W.flags.clear();
    W.hidden.clear();
    W.log = [];
    W.lines = [];
    W.missed = 0;
  }

  function addLine(text, mark) {
    W.lines.push({ i: ++W.i, t: Date.now(), text, mark });
  }

  function addMark(label) {
    addLine(label ? "Mark: " + label : "Mark", true);
  }

  function lastMark() {
    const m = W.lines.filter(l => l.mark).pop();
    return m ? m.i : 0;
  }

  function takeLive(j) {
    if (W.pid !== null && j.pid !== null && j.pid !== W.pid) { addLine("new game", false); W.since = 0; W.values.clear(); }
    if (j.run !== W.run) W.values.clear();
    if (j.pid !== null) W.pid = j.pid;
    W.run = j.run;
    W.state = j.state;
    W.why = j.why || "";
    W.missed = j.missed || 0;
    if (j.seq < W.since) W.since = 0;
    let fresh = 0;
    for (const c of j.changes || []) {
      if (c.seq <= W.since) continue;
      const r = W.byHex.get(c.hex), ty = r ? r.ty : "";
      const old = c.old === null || c.old === undefined ? null : shownValue(c.old, ty), now = shownValue(c.new, ty);
      W.values.set(c.hex, c.new);
      if (old === now) continue;
      let f = W.flags.get(c.hex);
      if (!f) {
        f = { hex: c.hex, name: r && r.name ? r.name : "", label: r && r.label ? r.label : "", ty, save: !!(r && r.save), n: 0, t: 0, past: [] };
        W.flags.set(c.hex, f);
        fresh++;
      }
      const e = { i: ++W.i, t: c.t, hex: c.hex, old, now, map: c.map || "", pos: c.pos || null };
      Object.assign(f, { n: f.n + 1, t: e.t, i: e.i, old, now, map: e.map });
      f.past.push(e);
      if (f.past.length > KEEP) f.past.shift();
      W.log.push(e);
      if (W.log.length > LOG_MAX) W.log.shift();
    }
    for (const [k, v] of Object.entries(j.values || {})) W.values.set(k, v);
    W.since = j.seq;
    return fresh;
  }

  function isNoisy(f) {
    return f.past.length >= NOISY_N && f.past[f.past.length - 1].t - f.past[f.past.length - NOISY_N].t < NOISY_MS;
  }

  function feedRows() {
    const keep = f => !W.hidden.has(f.hex) && (!W.bools || f.ty === "Bool") && (!W.saved || f.save);
    const all = [...W.flags.values()].filter(keep);
    for (const f of all) if (isNoisy(f)) f.noisy = true;
    const from = W.sinceMark ? lastMark() : 0, show = f => keep(f) && (!W.quiet || !f.noisy);
    const rows = W.timeline
      ? W.log.filter(e => e.i > from && show(W.flags.get(e.hex))).reverse()
      : all.filter(f => f.i > from && show(f)).sort((a, b) => b.i - a.i);
    return { rows, noisy: all.filter(f => f.noisy).length, lines: W.lines.filter(l => l.i >= from).reverse() };
  }

  function liveLabel() {
    if (W.state === "on") return "Live: game " + W.pid;
    if (W.state === "restarting") return "Live: restarting";
    return "Live: " + (W.why || "connecting");
  }

  function posText(p) {
    return Array.isArray(p) && p.length === 3 ? p.map(v => Number(v).toFixed(1)).join(", ") : "";
  }

  function originOf(d) {
    return (d.writers || [])[0] || (d.readers || [])[0] || false;
  }

  function askOrigin(hex) {
    if (W.origin.has(hex)) return;
    W.origin.set(hex, null);
    return fetch("/api/flags/detail?q=" + encodeURIComponent(hex), { cache: "no-store" })
      .then(r => { if (r.status === 404) return {}; if (!r.ok) throw new Error("HTTP " + r.status); return r.json(); })
      .then(d => { W.origin.set(hex, originOf(d)); W.got++; }, () => { W.failed.add(hex); });
  }

  function originCell(hex) {
    askOrigin(hex);
    const o = W.origin.get(hex), go = o ? refGo(o) : null;
    if (!o) return mk("td", { className: "soft", textContent: o === null ? "…" : "" });
    const b = mk("button", { className: "dt-btn", textContent: o.label, title: o.kind + ": " + (o.detail || "") });
    if (go) b.addEventListener("click", e => { e.stopPropagation(); go(); });
    return mk("td", {}, b);
  }

  function clock(t) {
    const d = new Date(t), p = (n, w) => String(n).padStart(w, "0");
    return p(d.getHours(), 2) + ":" + p(d.getMinutes(), 2) + ":" + p(d.getSeconds(), 2) + "." + p(d.getMilliseconds(), 3);
  }

  function openFlag(key) {
    F.activeFlag = key;
    render();
    loadDetail(key);
    syncHash(true);
  }

  function toggle(label, on, title, act) {
    const b = mk("button", { className: "dt-chip" + (on ? " on" : ""), textContent: label, title });
    b.addEventListener("click", () => { act(); renderFeed(true); });
    return b;
  }

  function renderFeed(force) {
    const bar = byId("fl-feed-bar"), box = byId("fl-feed-rows");
    if (!bar || !box || !F.loaded) return;
    const { rows, noisy, lines } = feedRows(), marked = lastMark() > 0;
    const key = JSON.stringify([W.state, W.why, W.pid, W.missed, W.paused, W.quiet, W.bools, W.saved, W.timeline, W.sinceMark, W.hidden.size, noisy, rows.length, W.i, W.got]);
    if (!force && (W.paused || W.held || key === W.drawn)) return;
    W.drawn = key;
    bar.replaceChildren(
      mk("strong", { textContent: "Changed while you play (" + rows.length + ")" }),
      toggle(W.paused ? "Resume" : "Pause", W.paused, "Stop redrawing this list; changes are still recorded", () => { W.paused = !W.paused; }),
      toggle("Clear", false, "Empty this list", resetFeed),
      toggle("Timeline", W.timeline, "One row per change, in order, with map and position (last " + LOG_MAX + ")", () => { W.timeline = !W.timeline; }),
      toggle("Bool only", W.bools, "Show only true/false flags", () => { W.bools = !W.bools; }),
      toggle("Saved only", W.saved, "Show only flags the save file keeps", () => { W.saved = !W.saved; }),
      toggle("Hide noisy (" + noisy + ")", W.quiet, "Hide flags that changed " + NOISY_N + " times within " + NOISY_MS / 1000 + " seconds, such as timers", () => { W.quiet = !W.quiet; }),
      marked ? toggle("Since mark", W.sinceMark, "Hide changes from before the last mark", () => { W.sinceMark = !W.sinceMark; }) : null,
      W.hidden.size ? toggle("Unhide " + W.hidden.size, false, "Show the flags you hid", () => W.hidden.clear()) : null,
      W.missed ? mk("span", { className: "warn", textContent: W.missed + " changes missed", title: "More flags changed at once than the game reports in one sample" }) : null
    );
    for (const c of [...bar.childNodes]) if (c.nodeType === 3) c.remove();
    if (!rows.length && !lines.length) {
      box.replaceChildren(mk("div", { className: "soft", textContent: W.state === "on" ? "Connected. Flags appear here as the game changes them." : W.why || "Connecting to the game..." }));
      return;
    }
    const items = [...rows.slice(0, W.timeline ? LOG_MAX : FEED_MAX), ...lines].sort((a, b) => b.i - a.i);
    box.replaceChildren(mk("table", { className: "dt-grid" }, mk("tbody", {}, ...items.map(it => {
      if (it.text) return mk("tr", { className: "fl-line" }, mk("td", { colspan: "8", textContent: clock(it.t) + "  " + it.text }));
      const f = W.flags.get(it.hex);
      const hide = mk("button", { className: "dt-btn", textContent: "Hide", title: "Leave this flag out of the list" });
      hide.addEventListener("click", e => { e.stopPropagation(); W.hidden.add(f.hex); renderFeed(true); });
      const tr = mk("tr", { title: f.past.map(p => clock(p.t) + "  " + (p.old === null ? "first seen" : p.old) + " → " + p.now).join("\n") },
        mk("td", { className: "soft", textContent: clock(it.t) }),
        mk("td", { className: f.name ? "" : "soft", textContent: f.label || f.name || f.hex, title: f.name || f.hex }),
        mk("td", {}, mk("span", { className: "dt-pill " + (f.ty === "Bool" ? "ok" : "dim"), textContent: f.ty || "unknown" })),
        mk("td", {}, mk("span", { className: "soft", textContent: (it.old === null ? "first seen" : it.old) + " → " }), mk("strong", { textContent: it.now })),
        originCell(f.hex),
        mk("td", { className: "soft", textContent: (typeof window !== "undefined" && window.HumanNames && window.HumanNames.map(it.map)) || it.map, title: it.map || "Link's map at the change" }),
        mk("td", { className: "soft", textContent: W.timeline ? posText(it.pos) : f.n > 1 ? "×" + f.n : "" }),
        mk("td", {}, hide)
      );
      tr.style.cursor = "pointer";
      tr.addEventListener("click", () => openFlag(f.name || f.hex));
      return tr;
    }))));
  }

  function liveText(r) {
    return W.values.has(r.hex) ? shownValue(W.values.get(r.hex), r.ty) : "—";
  }

  function paintLive() {
    const wrap = byId("fl-table");
    if (!wrap) return;
    const now = Date.now();
    for (const td of wrap.querySelectorAll("td[data-live]")) {
      const hex = td.getAttribute("data-live"), r = W.byHex.get(hex), f = W.flags.get(hex);
      if (!r) continue;
      const s = liveText(r);
      if (td.textContent !== s) td.textContent = s;
      td.className = f && now - f.t < HOT_MS ? "fl-hot" : s === "—" ? "soft" : "";
    }
    const d = byId("fl-live-one"), one = activeRow();
    if (d && one) d.textContent = "Live: " + liveText(one);
  }

  function activeRow() {
    return F.activeFlag ? F.rows.find(r => r.name === F.activeFlag || r.hex === F.activeFlag) : null;
  }

  function wanted() {
    const wrap = byId("fl-table"), out = [], one = activeRow();
    if (one) out.push(one.hex);
    if (!wrap) return out;
    const box = wrap.getBoundingClientRect();
    for (const td of wrap.querySelectorAll("td[data-live]")) {
      if (out.length >= WANT_MAX) break;
      const b = td.getBoundingClientRect(), hex = td.getAttribute("data-live"), r = W.byHex.get(hex);
      if (b.bottom < box.top) continue;
      if (b.top > box.bottom) break;
      if (r && r.ty !== "BoolExp" && !out.includes(hex)) out.push(hex);
    }
    return out;
  }

  function watching() {
    return F.loaded && window.DevTools && window.DevTools.currentTab() === "romfs" && window.DevTools.currentSub() === "flags";
  }

  async function pollLive() {
    if (W.busy || !watching()) return;
    W.busy = true;
    for (const hex of W.failed) { W.failed.delete(hex); W.origin.delete(hex); askOrigin(hex); }
    try {
      const r = await fetch("/api/flags/live?since=" + W.since + "&flags=" + wanted().join(","), { cache: "no-store" });
      if (r.status === 404) throw new Error("Live flags need DevTools started with --longshot-mod");
      if (!r.ok) throw new Error("HTTP " + r.status);
      const fresh = takeLive(await r.json());
      if (fresh && F.filter === "changed" && !W.paused) render();
    } catch (e) {
      W.state = "off";
      W.why = e.message || String(e);
    } finally {
      W.busy = false;
    }
    renderMeta();
    renderFeed(false);
    paintLive();
  }

  function startLive() {
    if (!W.timer) W.timer = setInterval(pollLive, POLL_MS);
    pollLive();
  }

  async function ensureLoaded() {
    if (F.loaded || F.loading) return;
    F.loading = true;
    const st = byId("fl-status");
    if (st) st.textContent = "Indexing GameDataList, Logic, Banc, Challenges, and EventFlows...";
    try {
      const r = await fetch("/api/flags/summary", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const j = await r.json();
      F.rows = j.rows || [];
      F.types = j.types || {};
      F.total = j.total || F.rows.length;
      F.named = j.named || 0;
      W.byHex = new Map(F.rows.map(r => [r.hex, r]));
      F.loaded = true;
      renderMeta();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
      renderFeed(true);
      startLive();
    } catch (e) {
      if (st) st.textContent = "Could not load flags: " + (e.message || e);
    } finally {
      F.loading = false;
    }
  }

  function renderMeta() {
    const box = byId("fl-meta");
    if (!box) return;
    box.replaceChildren(
      mk("span", { className: "dt-pill ok", textContent: F.total + " flags (" + F.named + " named)" }),
      mk("span", { className: "dt-pill " + (W.state === "on" ? "ok" : W.state === "restarting" ? "mod" : "dim"), textContent: liveLabel(), title: "Read through Longshot's HTTP server, read-only. BoolExp flags have no live value." })
    );
  }

  function passFilter(r) {
    if (F.filter === "changed") return W.flags.has(r.hex);
    if (F.filter === "named") return !!r.name;
    if (F.filter === "Bool") return r.ty === "Bool";
    if (F.filter === "BoolExp") return r.ty === "BoolExp";
    if (F.filter === "other") return r.ty !== "Bool" && r.ty !== "BoolExp";
    if (F.filter === "writers") return r.writers > 0;
    if (F.filter === "readers") return r.readers > 0;
    if (F.filter === "evflow") return (r.sources || []).includes("evflow");
    if (F.filter === "banc") return (r.sources || []).includes("banc");
    return true;
  }

  function renderChips() {
    const bar = byId("fl-chips");
    if (!bar) return;
    const chips = [
      ["all", "All (" + F.rows.length + ")"],
      ["changed", "Changed"],
      ["named", "Named (" + F.named + ")"],
      ["Bool", "Bool (" + (F.types.Bool || 0) + ")"],
      ["BoolExp", "BoolExp (" + (F.types.BoolExp || 0) + ")"],
      ["other", "Int / Other"],
      ["writers", "Has Writers"],
      ["readers", "Has Readers"],
      ["evflow", "EventFlow"],
      ["banc", "Banc Actors"]
    ];
    bar.replaceChildren(...chips.map(([k, lbl]) => {
      const b = mk("button", { className: "dt-chip" + (F.filter === k ? " on" : ""), textContent: lbl });
      b.addEventListener("click", () => { F.filter = k; render(); syncHash(true); });
      return b;
    }));
  }

  function cmp(a, b) {
    if (typeof window !== "undefined" && window.DtTable && window.DtTable.cmp) return window.DtTable.cmp(a, b);
    if (typeof a === "number" && typeof b === "number") return a - b;
    return String(a || "").localeCompare(String(b || ""));
  }

  function render() {
    const wrap = byId("fl-table"), st = byId("fl-status");
    if (!wrap || !F.loaded) return;
    renderChips();
    const q = F.q.trim().toLowerCase();
    let rows = F.rows.filter(r => passFilter(r) && (!q || ((r.label || "") + " " + r.name + " " + r.hex + " " + r.hash + " " + r.ty).toLowerCase().includes(q)));
    rows.sort((a, b) => {
      if (F.sort === "name") {
        const an = a.label || a.name || "~" + a.hex, bn = b.label || b.name || "~" + b.hex;
        return (F.asc ? 1 : -1) * an.localeCompare(bn);
      }
      if (F.sort === "live") return (F.asc ? 1 : -1) * cmp(liveText(a), liveText(b));
      return (F.asc ? 1 : -1) * cmp(a[F.sort], b[F.sort]);
    });
    const shown = rows.slice(0, 400);
    if (st) st.textContent = shown.length + (rows.length > shown.length ? " of " + rows.length : "") + " flags";
    const cols = [
      { k: "name", l: "Name / Hash" },
      { k: "ty", l: "Type" },
      { k: "default", l: "Default" },
      { k: "writers", l: "Writers" },
      { k: "readers", l: "Readers" },
      { k: "live", l: "Live" }
    ];
    const thead = mk("thead", {}, mk("tr", {}, ...cols.map(c => {
      const th = mk("th", { className: "sortable", textContent: c.l + (F.sort === c.k ? (F.asc ? " ▲" : " ▼") : "") });
      th.addEventListener("click", () => { if (F.sort === c.k) F.asc = !F.asc; else { F.sort = c.k; F.asc = c.k === "name"; } render(); });
      return th;
    })));
    const tbody = mk("tbody", {}, ...shown.map(r => {
      const key = r.name || r.hex;
      const tr = mk("tr", { className: F.activeFlag && (F.activeFlag === r.name || F.activeFlag === r.hex) ? "fl-sel" : "" },
        mk("td", { title: r.name ? r.name + " (" + r.hex + ")" : r.hex }, r.name ? mk("span", { textContent: r.label || r.name }) : mk("span", { className: "soft", textContent: r.hex })),
        mk("td", {}, mk("span", { className: "dt-pill " + (r.ty === "BoolExp" ? "mod" : r.ty === "Bool" ? "ok" : "dim"), textContent: r.ty })),
        mk("td", { textContent: r.default === null || r.default === undefined ? "" : String(r.default) }),
        mk("td", { textContent: r.writers ? String(r.writers) : "" }),
        mk("td", { textContent: r.readers ? String(r.readers) : "" }),
        mk("td", { "data-live": r.hex, textContent: liveText(r) })
      );
      tr.style.cursor = "pointer";
      tr.addEventListener("click", () => openFlag(key));
      return tr;
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
  }

  const REF_BTN = { banc: "Map", logic: "Graph", evflow: "EventFlow", boolexp: "Inspect" };

  function refGo(r) {
    if (r.kind === "banc" && r.map && r.actor_hash) return () => window.DevTools.openMapActor(r.map, r.actor_hash);
    if (r.kind === "logic" && r.graph_key) return () => window.DevTools.openGraph(r.graph_key);
    if (r.kind === "evflow" && r.evflow) return () => window.DevTools.openEventFlow(r.evflow);
    if (r.kind === "boolexp") return () => { F.activeFlag = r.label; loadDetail(r.label); syncHash(true); };
    return null;
  }

  function refCard(r) {
    const act = [], go = refGo(r);
    if (go) {
      const b = mk("button", { className: "dt-btn" + (r.kind === "banc" ? " hot" : ""), textContent: REF_BTN[r.kind] });
      b.addEventListener("click", go);
      act.push(b);
    }
    return mk("div", { className: "fl-ref", title: r.label + (r.detail ? " — " + r.detail : "") },
      mk("div", {},
        mk("span", { className: "dt-pill dim", textContent: r.kind }),
        " ",
        mk("strong", { textContent: r.label_human || r.label }),
        mk("div", { className: "soft", textContent: r.detail_human || r.detail })
      ),
      mk("div", { className: "dt-acts" }, ...act)
    );
  }

  async function loadDetail(key) {
    const box = byId("fl-detail");
    if (!box) return;
    box.replaceChildren(mk("div", { className: "soft", textContent: "Loading " + key + "..." }));
    try {
      const r = await fetch("/api/flags/detail?q=" + encodeURIComponent(key), { cache: "no-store" });
      if (!r.ok) throw new Error("Flag not found: " + key);
      const d = await r.json();
      const parts = [
        mk("h3", { textContent: d.label || d.name || d.hex, title: d.name || d.hex }),
        mk("div", { className: "row" },
          mk("span", { className: "dt-pill ok", textContent: d.ty }),
          mk("span", { className: "dt-pill dim", textContent: d.hex + " (" + d.hash + ")" }),
          d.save ? mk("span", { className: "dt-pill mod", textContent: "saved" }) : null,
          mk("span", { className: "dt-pill dim", id: "fl-live-one", textContent: "Live: " + liveText(d) })
        ),
        (typeof window !== "undefined" && window.HumanNames && window.HumanNames.engineFold && d.name) ? window.HumanNames.engineFold([["Flag name", d.name], ["Hash (hex)", d.hex], ["Hash (dec)", String(d.hash)]], "Engine details") : null
      ].filter(Boolean);
      if (d.exp_op || (d.exp_args && d.exp_args.length)) {
        parts.push(mk("h3", { textContent: "BoolExp (" + (d.exp_op || "Expr") + ")" }));
        const args = mk("div", { className: "row" }, ...(d.exp_args || []).map(a => {
          const b = mk("button", { className: "dt-btn", textContent: a.label || a.name || a.hex, title: a.name || a.hex });
          b.addEventListener("click", () => { F.activeFlag = a.name || a.hex; loadDetail(F.activeFlag); syncHash(true); });
          return b;
        }));
        parts.push(args);
      }
      parts.push(mk("h3", { textContent: "Writers (" + (d.writers || []).length + ")" }));
      if (d.writers && d.writers.length) parts.push(...d.writers.map(refCard));
      else parts.push(mk("div", { className: "soft", textContent: "No static writers found in Logic / EventFlows." }));

      parts.push(mk("h3", { textContent: "Readers (" + (d.readers || []).length + ")" }));
      if (d.readers && d.readers.length) parts.push(...d.readers.map(refCard));
      else parts.push(mk("div", { className: "soft", textContent: "No static readers found in Banc / Logic / EventFlows / Challenges." }));

      box.replaceChildren(...parts);
    } catch (e) {
      box.replaceChildren(mk("div", { className: "warn", textContent: e.message || String(e) }));
    }
  }

  function initFlagsTab() {
    const q = byId("fl-q"), clr = byId("fl-clear");
    if (q) q.addEventListener("input", () => { F.q = q.value; render(); syncHash(false); });
    if (clr) clr.addEventListener("click", () => { F.q = ""; F.filter = "all"; if (q) q.value = ""; render(); syncHash(false); });
    const lbl = byId("fl-mark-label"), mark = byId("fl-mark");
    const put = () => { addMark(lbl ? lbl.value.trim() : ""); if (lbl) lbl.value = ""; renderFeed(true); };
    if (mark) mark.addEventListener("click", put);
    if (lbl) lbl.addEventListener("keydown", e => { if (e.key === "Enter") put(); });
    const feed = byId("fl-feed-rows");
    if (feed) feed.addEventListener("mousedown", () => { W.held = true; });
    const release = () => { if (W.held) { W.held = false; setTimeout(() => renderFeed(false), 0); } };
    for (const t of ["mouseup", "dragend", "pointercancel", "blur"]) window.addEventListener(t, release);
  }

  window.FlagsStudio = {
    open: async function (flagQuery) {
      if (flagQuery) {
        F.activeFlag = String(flagQuery);
        F.q = String(flagQuery);
        const q = byId("fl-q");
        if (q) q.value = F.q;
      }
      await ensureLoaded();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
      syncHash(false);
    },
    reload: async function () {
      F.loaded = false;
      F.rows = [];
      F.types = {};
      W.byHex = new Map();
      const active = typeof document !== "undefined" && document.body && document.body.dataset && document.body.dataset.tab === "flags";
      if (active) {
        await ensureLoaded();
        render();
        if (F.activeFlag) loadDetail(F.activeFlag);
      }
    },
    getHashParams,
    live: { W, takeLive, feedRows, shownValue, addMark, askOrigin, liveLabel, renderFeed },
    applyHash: async function (p) {
      F.q = p.get("q") || "";
      F.filter = p.get("filter") || "all";
      F.activeFlag = p.get("flag") || "";
      const q = byId("fl-q");
      if (q) q.value = F.q;
      await ensureLoaded();
      render();
      if (F.activeFlag) loadDetail(F.activeFlag);
    }
  };
  document.addEventListener("DOMContentLoaded", initFlagsTab);
})();
