(function () {
  "use strict";
  const PAGE = 500;
  const F = {
    kids: new Map(),
    open: new Set(),
    path: "",
    q: "",
    hits: [],
    more: false,
    searchErr: "",
    notice: "",
    picked: null,
    noticeAsked: null,
    timer: null,
    seq: 0,
    shownFor: null,
    detailSeq: 0,
    mods: [],
    mod: undefined,
    changed: false,
    kidsFor: "",
    infoAsked: null,
    counting: false,
    polling: false,
    changesErr: "",
    rootTotal: 0
  };
  const BYML_OPEN = 2;
  const ACTOR_PAGE = 200;
  const ACTOR_KEYS = new Set(["Gyaml", "DropActor", "ItemName", "ActorName"]);
  const ACTOR_RE = /^(Enemy|Obj|TBox|Npc|Item|FldObj|DgnObj|Animal|Weapon|Armor|Area|Effect|Gimmick|Dungeon|Switch|Tag|Dm)_[A-Za-z0-9_]+$/;
  const HASH_KEYS = new Set(["Hash", "ID", "Src", "Dst"]);
  const HASH_VAL_RE = /^\d{10,}$/;
  const HASH_IN_KEY_RE = /\[hash=(\d{10,})\]/;
  const AINB_RE = /^(Logic|AI|Sequence)\/[^\s"']+\.ainb$/;
  const EVFLOW_RE = /^Event\/EventFlow\/([^\s"']+)\.bfevfl$/;
  const ROMFS_RE = /^(Pack|Banc|Component|GameParameter|Mals|UI)\/[^\s"']+$/;
  const POLL_MS = 2000;
  const SAID = { added: "Added by the mod", removed: "Removed by the mod", changed: "Changed by the mod" };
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

  function isActive() {
    const dt = typeof window !== "undefined" ? window.DevTools : null;
    return !!(dt && dt.currentTab() === "romfs" && dt.currentSub && dt.currentSub() === "files");
  }

  function syncHash(push) {
    if (isActive()) window.DevTools.syncHash(!!push);
  }

  async function getJson(url) {
    const r = await fetch(url, { cache: "no-store" });
    let body = null;
    try { body = await r.json(); } catch {}
    if (!r.ok) throw new Error((body && body.error) || "HTTP " + r.status);
    return body;
  }

  function isFolder(n) {
    return n.kind === "folder" || n.kind === "archive";
  }

  function curMod() {
    if (!F.mods.length) return null;
    return F.mod === undefined || (F.mod !== null && F.mod >= F.mods.length) ? 0 : F.mod;
  }

  function modParam() {
    if (!F.mods.length) return "";
    const m = curMod();
    return "&mod=" + (m === null ? "none" : m);
  }

  function modQuery() {
    const q = modParam();
    return q && curMod() !== null && F.changed ? q + "&changed=1" : q;
  }

  function modLabel(p) {
    const seg = String(p).split(/[\\/]/).filter(Boolean);
    const last = seg.pop() || String(p);
    return last.toLowerCase() === "romfs" && seg.length ? seg.pop() : last;
  }

  async function loadMods() {
    try {
      const j = await getJson("/api/info");
      F.mods = ((j && j.mod_paths) || []).map(modLabel);
    } catch {
      F.mods = [];
    }
    const pick = byId("files-mod");
    if (pick) pick.replaceChildren(mk("option", { value: "none", textContent: "Game only" }), ...F.mods.map((n, i) => mk("option", { value: String(i), textContent: "Mod " + i + ": " + n })));
  }

  function badgeOf(below) {
    if (!below) return "";
    const out = [];
    if (below.added) out.push("+" + below.added);
    if (below.changed) out.push("~" + below.changed);
    return out.join(" ");
  }

  function startPoll() {
    if (F.polling) return;
    F.polling = true;
    setTimeout(pollCount, POLL_MS);
  }

  async function pollCount() {
    let j = null;
    try {
      j = await getJson("/api/romfs/list?path=" + modQuery());
    } catch (e) {
      F.changesErr = e.message || String(e);
    }
    if (j && j.counting) {
      setTimeout(pollCount, POLL_MS);
      return;
    }
    F.polling = false;
    await reloadTree();
  }

  async function reloadTree() {
    const paths = ["", ...F.open];
    F.kids.clear();
    for (const p of paths) await loadPage(p, false);
    F.shownFor = null;
    render();
  }

  async function loadPage(path, more) {
    if (F.kidsFor !== modQuery()) {
      F.kids.clear();
      F.kidsFor = modQuery();
    }
    const have = F.kids.get(path);
    if (have && !have.err && !more) return have;
    const keep = have && !have.err ? have.nodes : [];
    try {
      const page = await getJson("/api/romfs/list?path=" + encodeURIComponent(path) + (keep.length ? "&from=" + keep.length : "") + modQuery());
      const next = { nodes: keep.concat(page.nodes || []), total: page.total || 0, err: "" };
      F.kids.set(path, next);
      if (path === "" && !F.changed) {
        F.rootTotal = next.nodes.reduce((a, n) => a + (Number(n.count) || 0), 0);
      }
      F.counting = !!page.counting;
      F.changesErr = page.changes_error ? String(page.changes_error) : "";
      if (F.counting) startPoll();
      return next;
    } catch (e) {
      const next = { nodes: keep, total: have ? have.total : 0, err: e.message || String(e) };
      F.kids.set(path, next);
      return next;
    }
  }

  async function loadNotice() {
    try {
      const j = await getJson("/api/romfs/layout");
      F.notice = j && j.error ? String(j.error) : "";
    } catch (e) {
      F.notice = "romfs-layout.json: " + (e.message || e);
    }
  }

  function pad(depth) {
    return "padding-left:" + (8 + depth * 16) + "px";
  }

  async function toggleNode(n) {
    F.path = n.path;
    if (F.open.has(n.path)) F.open.delete(n.path);
    else {
      F.open.add(n.path);
      render();
      await loadPage(n.path, false);
    }
    render();
    syncHash(true);
  }

  function pickNode(n) {
    F.path = n.path;
    render();
    syncHash(true);
  }

  function changeClass(c) {
    return SAID[c] ? " fx-" + c : "";
  }

  function rowOf(n, depth, dup) {
    const fold = isFolder(n);
    const badge = badgeOf(n.below);
    const label = n.readable || n.real_name;
    const row = mk("div", { className: "fx-row" + (n.path === F.path ? " on" : "") + (n.unchecked ? " fx-unchecked" : "") + changeClass(n.change), title: n.path, style: pad(depth), "data-path": n.path },
      mk("span", { className: "fx-arrow", textContent: fold ? (F.open.has(n.path) ? "▾" : "▸") : "" }),
      mk("span", { className: "fx-name", textContent: label }),
      dup && n.real_name && n.real_name !== label ? mk("span", { className: "fx-disambig", textContent: n.real_name }) : null,
      badge ? mk("span", { className: "fx-badge", textContent: badge }) : null,
      n.count !== null && n.count !== undefined ? mk("span", { className: "fx-count", textContent: String(n.count) }) : null,
      n.description ? mk("span", { className: "fx-desc", textContent: n.description }) : null
    );
    row.addEventListener("click", () => (fold ? toggleNode(n) : pickNode(n)));
    if (n.path === F.path) F.picked = row;
    return row;
  }

  function addRows(out, path, depth) {
    const k = F.kids.get(path);
    if (!k) {
      out.push(mk("div", { className: "fx-row fx-wait", style: pad(depth), textContent: "Loading..." }));
      return;
    }
    const counts = new Map();
    for (const n of k.nodes) {
      const label = n.readable || n.real_name || "";
      counts.set(label, (counts.get(label) || 0) + 1);
    }
    for (const n of k.nodes) {
      const label = n.readable || n.real_name || "";
      out.push(rowOf(n, depth, (counts.get(label) || 0) > 1));
      if (isFolder(n) && F.open.has(n.path)) addRows(out, n.path, depth + 1);
    }
    if (k.err) out.push(mk("div", { className: "fx-row fx-err", style: pad(depth), textContent: k.err }));
    const left = k.total - k.nodes.length;
    if (left > 0 && !k.err) {
      const more = mk("div", { className: "fx-row fx-more", style: pad(depth), textContent: "Show " + Math.min(PAGE, left) + " more (" + left + " not shown)" });
      more.addEventListener("click", async () => { await loadPage(path, true); render(); });
      out.push(more);
    }
  }

  function renderHits() {
    const box = byId("files-hits"), status = byId("files-status");
    if (!box) return;
    const q = F.q.trim();
    box.hidden = q.length < 2;
    if (status) status.textContent = q.length === 1 ? "Type 2 letters or more to search" : "";
    if (box.hidden) { box.replaceChildren(); return; }
    let head = F.hits.length + (F.hits.length === 1 ? " file" : " files") + (F.more ? " (the first " + F.hits.length + ")" : "");
    if (F.searchErr) head = "Search failed: " + F.searchErr;
    else if (!F.hits.length) head = "No file matches";
    box.replaceChildren(mk("div", { className: "fx-hits-head", textContent: head }), ...F.hits.map(h => {
      const row = mk("div", { className: "fx-row fx-hit" + (h.path === F.path ? " on" : "") + changeClass(h.change), title: h.path },
        mk("span", { className: "fx-name", textContent: h.readable || h.path }),
        mk("span", { className: "fx-hit-path", textContent: h.path })
      );
      row.addEventListener("click", async () => { await reveal(h.path); syncHash(true); });
      return row;
    }));
  }

  function renderBar() {
    const pick = byId("files-mod"), only = byId("files-only"), box = byId("files-changed"), counting = byId("files-counting");
    const m = curMod();
    if (pick) {
      pick.hidden = !F.mods.length;
      pick.value = m === null ? "none" : String(m);
    }
    if (only) only.hidden = m === null;
    if (box) box.checked = F.changed;
    if (counting) {
      const text = m === null ? "" : F.changesErr ? "Could not count changes: " + F.changesErr : F.counting ? "Counting changes..." : "";
      counting.hidden = !text;
      counting.textContent = text;
    }
    const summary = byId("files-summary");
    if (summary) {
      const root = F.kids.get("");
      if (!root || root.err) {
        summary.textContent = "";
      } else {
        const shown = root.nodes.reduce((a, n) => a + (Number(n.count) || 0), 0);
        const total = F.rootTotal || shown;
        let added = 0, changed = 0;
        for (const n of root.nodes) {
          if (n.below) {
            added += Number(n.below.added) || 0;
            changed += Number(n.below.changed) || 0;
          }
        }
        const fmt = n => Number(n).toLocaleString("en-US");
        if (m === null) {
          summary.textContent = "Showing " + fmt(total) + " files";
        } else if (F.counting || F.changesErr) {
          summary.textContent = total ? fmt(total) + " files" : "";
        } else {
          const modTotal = added + changed;
          const parts = [];
          if (added) parts.push(fmt(added) + " added");
          parts.push(fmt(changed) + " modified");
          summary.textContent = F.changed
            ? (F.rootTotal
              ? "Showing " + fmt(modTotal) + " of " + fmt(F.rootTotal) + " files (" + parts.join(", ") + ")"
              : "Showing " + fmt(modTotal) + " files (" + parts.join(", ") + ")")
            : "Showing " + fmt(total) + " files (" + parts.join(", ") + ")";
        }
      }
    }
  }

  function render() {
    const tree = byId("files-tree"), note = byId("files-notice");
    if (note) {
      note.hidden = !F.notice;
      note.textContent = F.notice ? "No folder descriptions: " + F.notice : "";
    }
    renderBar();
    renderHits();
    if (F.path + modParam() !== F.shownFor) loadDetails(F.path);
    if (!tree) return;
    const out = [];
    F.picked = null;
    addRows(out, "", 0);
    tree.replaceChildren(...out);
  }

  function fmtBytes(n) {
    return Number(n).toLocaleString("en-US") + " bytes";
  }

  function routeLabel(r) {
    const p = new URLSearchParams(String(r).replace(/^#/, ""));
    const g = { ai: "AI graph", seq: "Logic graph", kind: "Actor graphs", evflow: "Event flow" };
    if (p.get("g")) return "Graph: " + (g[p.get("g").split(":")[0]] || p.get("g"));
    if (p.get("sub") === "groups") return "AiGroups: " + p.get("map");
    if (p.get("map")) return "Map: " + p.get("map");
    const tab = p.get("tab") || "";
    if (p.get("sub")) return tab.charAt(0).toUpperCase() + tab.slice(1) + ": " + p.get("sub");
    return r;
  }

  function factRows(d) {
    const rows = [];
    const add = (label, value, cls) => {
      if (value !== null && value !== undefined && value !== "") rows.push(mk("tr", null, mk("th", { textContent: label }), mk("td", { className: cls || null, textContent: String(value) })));
    };
    const desc = d.description || "";
    add("Description", desc, desc.startsWith("Not checked:") ? "fx-unchecked-text" : null);
    add("Source", d.source);
    add("Edited by", d.edited_by);
    add("Format", d.format);
    if (d.kind !== "folder") {
      add("Size", d.size === d.unpacked ? fmtBytes(d.size) : fmtBytes(d.size) + " packed, " + fmtBytes(d.unpacked) + " unpacked");
      add("Dictionary", d.dict === null || d.dict === undefined ? "none" : d.dict);
      add("Size table (game)", d.rst === null || d.rst === undefined ? "no entry" : fmtBytes(d.rst));
    } else {
      add("Files below", d.count);
      if (d.folders && d.folders.length) add("Folders", d.folders.join(", "));
      if (d.examples && d.examples.length) add("Examples", d.examples.join(", "));
    }
    return mk("table", { className: "fx-facts" }, ...rows);
  }

  function mapOf(path) {
    const s = String(path || "");
    if (!s.startsWith("Banc/")) return "";
    const parts = s.split("/");
    return parts.length >= 2 ? parts[1] : "";
  }

  function actorKindOf(v, key) {
    if (typeof v !== "string") return "";
    if (ACTOR_RE.test(v)) return v;
    if (key && ACTOR_KEYS.has(key) && /^[A-Za-z][A-Za-z0-9_]+$/.test(v) && v !== "None" && v !== "Default") return v;
    return "";
  }

  function fileRefOf(v) {
    if (typeof v !== "string") return null;
    const ev = EVFLOW_RE.exec(v);
    if (ev) return { path: v, graph: "evflow:" + ev[1] };
    if (AINB_RE.test(v)) return { path: v, graph: "seq:" + v };
    if (ROMFS_RE.test(v)) return { path: v, graph: "" };
    return null;
  }

  function hashValOf(v, key) {
    if (!key || !HASH_KEYS.has(key)) return "";
    const s = typeof v === "number" ? String(v) : typeof v === "string" ? v : "";
    return HASH_VAL_RE.test(s) ? s : "";
  }

  function linkChip(label, title, onClick) {
    const b = mk("button", { type: "button", className: "fx-chip", title, textContent: label });
    b.addEventListener("click", e => { e.stopPropagation(); onClick(); });
    return b;
  }

  function openPack(kind) {
    reveal("Pack/Actor/" + kind + ".pack.zs").then(() => syncHash(true));
  }

  function openGraphKey(gKey) {
    location.hash = "#tab=romfs&sub=graph&g=" + encodeURIComponent(gKey) + modParam();
  }

  function openOnMap(mapName, hash, pos) {
    const dt = typeof window !== "undefined" ? window.DevTools : null;
    if (dt && dt.openMapActor) dt.openMapActor(mapName, String(hash), pos ? { pos } : {});
    else location.hash = "#tab=map&map=" + encodeURIComponent(mapName);
  }

  function valueChips(v, key, ctx) {
    const out = [];
    const kind = actorKindOf(v, key);
    if (kind) {
      out.push(linkChip("file", "Open Pack/Actor/" + kind + ".pack.zs", () => openPack(kind)));
      out.push(linkChip("graph", "Open actor pack graph for " + kind, () => openGraphKey("kind:" + kind)));
      return out;
    }
    const ref = fileRefOf(v);
    if (ref) {
      out.push(linkChip("file", "Open " + ref.path, () => { reveal(ref.path).then(() => syncHash(true)); }));
      if (ref.graph) out.push(linkChip("graph", "Open graph " + ref.graph, () => openGraphKey(ref.graph)));
      return out;
    }
    const h = ctx && ctx.map ? hashValOf(v, key) : "";
    if (h) out.push(linkChip("map", "Show actor " + h + " on " + ctx.map + " map", () => openOnMap(ctx.map, h, ctx.pos)));
    return out;
  }

  function bymlNode(key, v, depth, ctx) {
    if (v !== null && typeof v === "object") {
      const arr = Array.isArray(v);
      const nextCtx = !arr && Array.isArray(v.Translate) && v.Translate.length === 3 ? { map: ctx ? ctx.map : "", pos: v.Translate } : ctx;
      const entries = arr ? v.map((x, i) => [String(i), x]) : Object.entries(v);
      const box = mk("details", { className: "fx-byml", open: depth < BYML_OPEN ? "" : null },
        mk("summary", null, mk("span", { className: "fx-key", textContent: key }), mk("span", { className: "fx-count", textContent: (arr ? " [" : " {") + entries.length + (arr ? "]" : "}") })));
      for (const [k, x] of entries) box.append(bymlNode(k, x, depth + 1, nextCtx));
      return box;
    }
    const chips = valueChips(v, key, ctx);
    return mk("div", { className: "fx-byml-leaf" }, mk("span", { className: "fx-key", textContent: key + ": " }), mk("span", { textContent: JSON.stringify(v) }), ...chips);
  }

  function fmtPos(t) {
    if (!Array.isArray(t) || t.length !== 3) return "";
    return t.map(n => Number(n).toFixed(1)).join(", ");
  }

  function actorExtra(a) {
    const skip = new Set(["Gyaml", "Name", "Hash", "Translate", "Rotate", "Scale", "SRTHash", "Phive", "Bakeable"]);
    const parts = [];
    for (const [k, v] of Object.entries(a)) {
      if (skip.has(k)) continue;
      if (k === "Dynamic" && v && typeof v === "object" && !Array.isArray(v)) {
        for (const [dk, dv] of Object.entries(v)) parts.push([dk, dv]);
      } else {
        parts.push([k, v]);
      }
    }
    return parts;
  }

  function actorsTable(actors, mapName) {
    const filter = mk("input", { type: "search", placeholder: "Filter actors (Gyaml, Name, Hash...)", className: "fx-filter" });
    const body = mk("tbody");
    const moreBox = mk("div");
    let shown = ACTOR_PAGE;
    const renderRows = () => {
      const q = filter.value.trim().toLowerCase();
      const hits = q ? actors.filter(a => {
        const s = (a.Gyaml || "") + " " + (a.Name || "") + " " + (a.Hash || "") + " " + (a.Dynamic ? JSON.stringify(a.Dynamic) : "");
        return s.toLowerCase().includes(q);
      }) : actors;
      const slice = hits.slice(0, shown);
      body.replaceChildren(...slice.map(a => {
        const ctx = { map: mapName, pos: Array.isArray(a.Translate) && a.Translate.length === 3 ? a.Translate : null };
        const gyaml = a.Gyaml === undefined || a.Gyaml === null ? "" : String(a.Gyaml);
        const hash = a.Hash === undefined || a.Hash === null ? "" : String(a.Hash);
        const extras = actorExtra(a);
        const extraTd = mk("td");
        extras.forEach(([ek, ev], idx) => {
          if (idx > 0) extraTd.append(document.createTextNode("  "));
          extraTd.append(mk("span", { className: "fx-key", textContent: ek + "=" }), document.createTextNode(typeof ev === "string" ? ev : JSON.stringify(ev)), ...valueChips(ev, ek, ctx));
        });
        return mk("tr", null,
          mk("td", null, gyaml, ...valueChips(gyaml, "Gyaml", ctx)),
          mk("td", { textContent: a.Name ? String(a.Name) : "" }),
          mk("td", null, hash, ...valueChips(hash, "Hash", ctx)),
          mk("td", { className: "fx-num", textContent: fmtPos(a.Translate) }),
          extraTd
        );
      }));
      const left = hits.length - slice.length;
      if (left > 0) {
        const b = mk("button", { type: "button", className: "dt-linkbtn", textContent: "Show " + Math.min(ACTOR_PAGE, left) + " more (" + left + " not shown)" });
        b.addEventListener("click", () => { shown += ACTOR_PAGE; renderRows(); });
        moreBox.replaceChildren(b);
      } else {
        moreBox.replaceChildren();
      }
    };
    filter.addEventListener("input", () => { shown = ACTOR_PAGE; renderRows(); });
    renderRows();
    return mk("div", null,
      filter,
      mk("div", { className: "fx-actors-wrap" },
        mk("table", { className: "fx-list" },
          mk("thead", null, mk("tr", null,
            mk("th", { textContent: "Gyaml" }),
            mk("th", { textContent: "Name" }),
            mk("th", { textContent: "Hash" }),
            mk("th", { textContent: "Translate" }),
            mk("th", { textContent: "Dynamic / Props" })
          )),
          body
        )
      ),
      moreBox
    );
  }

  function hexLines(bytes) {
    const s = String(bytes || ""), out = [];
    for (let at = 0; at < s.length; at += 32) {
      const line = s.slice(at, at + 32).match(/../g).join(" ");
      out.push((at / 2).toString(16).padStart(4, "0") + "  " + line);
    }
    return out.join("\n");
  }

  function msbtTable(labels) {
    const filter = mk("input", { type: "search", placeholder: "Filter labels and text", className: "fx-filter" });
    const body = mk("tbody");
    const fill = () => {
      const f = filter.value.trim().toLowerCase();
      const hit = labels.filter(r => !f || r.label.toLowerCase().includes(f) || r.text.toLowerCase().includes(f));
      body.replaceChildren(...hit.map(r => mk("tr", null, mk("td", { className: "fx-key", textContent: r.label }), mk("td", { className: "fx-msg", textContent: r.text }))));
    };
    filter.addEventListener("input", fill);
    fill();
    return [filter, mk("table", { className: "fx-list" }, mk("thead", null, mk("tr", null, mk("th", { textContent: "Label" }), mk("th", { textContent: "Text" }))), body)];
  }

  function previewOf(d) {
    const p = d.preview;
    if (!p) return [];
    const head = mk("h4", { textContent: "Preview" });
    if (p.kind === "byml") {
      const out = [head];
      const ctx = { map: mapOf(d.path), pos: null };
      if (p.truncated) out.push(mk("div", { className: "fx-note", textContent: "Too big to show whole: the top " + BYML_OPEN + " levels only." }));
      const actors = p.root && typeof p.root === "object" && !Array.isArray(p.root) && Array.isArray(p.root.Actors) && p.root.Actors.length && typeof p.root.Actors[0] === "object" ? p.root.Actors : null;
      if (actors) {
        const host = mk("div");
        const bTree = mk("button", { type: "button", className: "dt-linkbtn fx-mode-btn on", textContent: "Tree" });
        const bTable = mk("button", { type: "button", className: "dt-linkbtn fx-mode-btn", textContent: "Actors table (" + actors.length + ")" });
        const show = mode => {
          bTree.className = "dt-linkbtn fx-mode-btn" + (mode === "tree" ? " on" : "");
          bTable.className = "dt-linkbtn fx-mode-btn" + (mode === "table" ? " on" : "");
          host.replaceChildren(mode === "table" ? actorsTable(actors, ctx.map) : bymlNode("root", p.root, 0, ctx));
        };
        bTree.addEventListener("click", () => show("tree"));
        bTable.addEventListener("click", () => show("table"));
        show("tree");
        out.push(mk("div", { className: "fx-mode-bar" }, bTree, bTable), host);
      } else {
        out.push(bymlNode("root", p.root, 0, ctx));
      }
      return out;
    }
    if (p.kind === "sarc") {
      const rows = (p.members || []).map(m => {
        const tr = mk("tr", { className: "fx-member", title: d.path + "/" + m.name }, mk("td", { textContent: m.name }), mk("td", { className: "fx-num", textContent: fmtBytes(m.size) }));
        tr.addEventListener("click", async () => { await reveal(d.path + "/" + m.name); syncHash(true); });
        return tr;
      });
      return [head, mk("table", { className: "fx-list" }, mk("thead", null, mk("tr", null, mk("th", { textContent: (p.members || []).length + " members" }), mk("th", { textContent: "Size" }))), mk("tbody", null, ...rows))];
    }
    if (p.kind === "msbt") return [head, ...msbtTable(p.labels || [])];
    if (p.kind === "image") return [head, mk("div", { className: "fx-note", textContent: p.name + ", " + p.w + " x " + p.h }), mk("img", { className: "fx-img", src: "data:image/png;base64," + p.png, alt: p.name })];
    if (p.kind === "graph") {
      const parts = [["flows", "Flows"], ["entries", "Entry points"], ["nodes", "Nodes"]].filter(([k]) => p[k] !== undefined && p[k] !== null);
      return [head, mk("table", { className: "fx-facts" }, ...parts.map(([k, l]) => mk("tr", null, mk("th", { textContent: l }), mk("td", { textContent: String(p[k]) }))))];
    }
    if (p.kind === "hex") {
      const out = [mk("h4", { textContent: "First 256 bytes" })];
      if (p.note) out.push(mk("div", { className: "fx-note", textContent: "Could not read as its format: " + p.note }));
      out.push(mk("pre", { className: "fx-hex", textContent: hexLines(p.bytes) }));
      return out;
    }
    return [];
  }

  function viewerButtons(routes) {
    if (!routes || !routes.length) return [];
    return [mk("div", { className: "fx-viewers" }, ...routes.map(r => {
      const b = mk("button", { className: "dt-linkbtn", title: r, textContent: routeLabel(r) });
      b.addEventListener("click", () => { location.hash = r; });
      return b;
    }))];
  }

  function pathBar(path) {
    const parts = String(path || "").split("/").filter(Boolean);
    const wrap = mk("div", { className: "fx-path" });
    let acc = "";
    parts.forEach((seg, idx) => {
      if (idx > 0) wrap.append(document.createTextNode("/"));
      acc = acc ? acc + "/" + seg : seg;
      if (idx === parts.length - 1) {
        wrap.append(document.createTextNode(seg));
      } else {
        const target = acc;
        const b = mk("button", { type: "button", className: "fx-crumb", title: "Open " + target, textContent: seg });
        b.addEventListener("click", () => { reveal(target).then(() => syncHash(true)); });
        wrap.append(b);
      }
    });
    if (path) {
      const cp = mk("button", { type: "button", className: "fx-chip", title: "Copy path", textContent: "copy" });
      cp.addEventListener("click", () => {
        if (typeof navigator !== "undefined" && navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(path).catch(() => {});
        }
        cp.textContent = "copied";
        setTimeout(() => { cp.textContent = "copy"; }, 1200);
      });
      wrap.append(cp);
    }
    return wrap;
  }

  function detailsView(d, changes) {
    return [
      mk("h3", { className: "fx-title", textContent: d.readable || d.real_name }),
      pathBar(d.path),
      factRows(d),
      ...viewerButtons(d.viewers),
      ...(changes || []),
      ...previewOf(d)
    ];
  }

  function cellText(v) {
    if (v === null || v === undefined) return "";
    return typeof v === "string" ? v : JSON.stringify(v);
  }

  function diffTable(heads, rows) {
    return mk("table", { className: "fx-list fx-diff" }, mk("thead", null, mk("tr", null, ...heads.map(h => mk("th", { textContent: h })))), mk("tbody", null, ...rows));
  }

  function diffRow(change, cells) {
    return mk("tr", { className: changeClass(change).trim() },...cells.map(c => mk("td", { textContent: cellText(c) })));
  }

  function sizeOf(n) {
    return n === null || n === undefined ? "" : fmtBytes(n);
  }

  function bymlDiffKeyCell(key, mapName) {
    const td = mk("td", { textContent: cellText(key) });
    if (mapName) {
      const m = HASH_IN_KEY_RE.exec(String(key || ""));
      if (m) td.append(linkChip("map", "Show actor " + m[1] + " on " + mapName + " map", () => openOnMap(mapName, m[1], null)));
    }
    return td;
  }

  function bymlDiffValCell(val, key, ctx) {
    const td = mk("td", { textContent: cellText(val) });
    const leafKey = String(key || "").split(".").pop();
    const chips = valueChips(val, leafKey, ctx);
    for (const c of chips) td.append(c);
    return td;
  }

  function diffBody(path, d) {
    if (d.kind === "byml") {
      const mapName = mapOf(path);
      const ctx = { map: mapName, pos: null };
      const keys = d.keys || [];
      const makeRow = r => mk("tr", { className: changeClass(r.change).trim() },
        bymlDiffKeyCell(r.key, mapName),
        bymlDiffValCell(r.game, r.key, ctx),
        bymlDiffValCell(r.mod, r.key, ctx)
      );
      const out = [];
      if (keys.length > 15) {
        const filter = mk("input", { type: "search", placeholder: "Filter " + keys.length + " changed keys...", className: "fx-filter" });
        const body = mk("tbody");
        const fill = () => {
          const q = filter.value.trim().toLowerCase();
          const hit = q ? keys.filter(r => (cellText(r.key) + " " + cellText(r.game) + " " + cellText(r.mod)).toLowerCase().includes(q)) : keys;
          body.replaceChildren(...hit.map(makeRow));
        };
        filter.addEventListener("input", fill);
        fill();
        out.push(filter, mk("table", { className: "fx-list fx-diff" }, mk("thead", null, mk("tr", null, ...["Key", "Game", "Mod"].map(h => mk("th", { textContent: h })))), body));
      } else {
        out.push(diffTable(["Key", "Game", "Mod"], keys.map(makeRow)));
      }
      if (d.more) out.push(mk("div", { className: "fx-note", textContent: d.more + " more changed keys not shown" }));
      return out;
    }
    if (d.kind === "sarc") {
      return [diffTable(["Member", "Change", "Game", "Mod"], (d.members || []).map(m => {
        const tr = diffRow(m.change, [m.name, m.change, sizeOf(m.game), sizeOf(m.mod)]);
        tr.setAttribute("title", m.path);
        tr.classList.add("fx-member");
        tr.addEventListener("click", async () => { await reveal(m.path); syncHash(true); });
        return tr;
      }))];
    }
    if (d.kind === "msbt") return [diffTable(["Label", "Game", "Mod"], (d.labels || []).map(r => diffRow(r.change, [r.label, r.game, r.mod])))];
    if (d.kind === "graph") {
      const g = d.game || {}, m = d.mod || {};
      const parts = [["flows", "Flows"], ["entries", "Entry points"], ["nodes", "Nodes"]].filter(([k]) => g[k] !== undefined || m[k] !== undefined);
      return [diffTable(["", "Game", "Mod"], parts.map(([k, l]) => diffRow(g[k] === m[k] ? "" : "changed", [l, g[k], m[k]]))), ...viewerButtons(d.viewers)];
    }
    if (d.kind === "hex") {
      const g = d.game || {}, m = d.mod || {};
      const out = [diffTable(["", "Game", "Mod"], [diffRow("", ["Size", sizeOf(g.size), sizeOf(m.size)]), diffRow("", ["Hash", g.hash, m.hash])])];
      if (d.note) out.push(mk("div", { className: "fx-note", textContent: "Could not compare as its format: " + d.note }));
      return out;
    }
    return [mk("div", { className: "fx-note", textContent: "No view for this change: " + path })];
  }

  function changesView(j) {
    const out = [mk("h4", { textContent: "Changes" })];
    if (j.same) return out.concat(mk("div", { className: "fx-note", textContent: "Same as the game." }));
    out.push(mk("div", { className: "fx-note" + changeClass(j.change), textContent: SAID[j.change] || String(j.change) }));
    if (j.change !== "changed") return out.concat(previewOf({ path: j.path, preview: j.change === "added" ? j.mod : j.game }));
    return out.concat(diffBody(j.path, j.diff || {}));
  }

  function findNode(path) {
    for (const k of F.kids.values()) {
      const n = k.nodes.find(x => x.path === path);
      if (n) return n;
    }
    return null;
  }

  async function loadDiff(path) {
    const m = curMod(), n = findNode(path);
    if (m === null || !n || !SAID[n.change]) return null;
    try {
      return changesView(await getJson("/api/romfs/diff?path=" + encodeURIComponent(path) + "&mod=" + m));
    } catch (e) {
      return [mk("h4", { textContent: "Changes" }), mk("div", { className: "fx-err", textContent: e.message || String(e) })];
    }
  }

  async function loadDetails(path) {
    F.shownFor = path + modParam();
    const box = byId("files-details");
    const mine = ++F.detailSeq;
    if (!box) return;
    if (!path) { box.replaceChildren(); return; }
    box.replaceChildren(mk("div", { className: "fx-wait", textContent: "Loading..." }));
    const [file, diff] = await Promise.all([getJson("/api/romfs/file?path=" + encodeURIComponent(path) + modParam()).then(d => ({ d }), e => ({ e })), loadDiff(path)]);
    const view = file.e ? [mk("div", { className: "fx-err", textContent: file.e.message || String(file.e) })] : detailsView(file.d, diff);
    if (mine === F.detailSeq) box.replaceChildren(...view);
  }

  async function reveal(path) {
    const parts = path.split("/").filter(Boolean);
    let at = "", last = null;
    for (const part of parts) {
      const p = at ? at + "/" + part : part;
      let k = await loadPage(at, false);
      let n = k.nodes.find(x => x.path === p);
      while (!n && !k.err && k.nodes.length < k.total) {
        k = await loadPage(at, true);
        n = k.nodes.find(x => x.path === p);
      }
      if (!n) break;
      if (at) F.open.add(at);
      at = p;
      last = n;
    }
    if (last && isFolder(last)) {
      F.open.add(last.path);
      await loadPage(last.path, false);
    }
    F.path = path;
    render();
    if (F.picked && F.picked.scrollIntoView) F.picked.scrollIntoView({ block: "center" });
  }

  async function runSearch() {
    const q = F.q.trim();
    const mine = ++F.seq;
    if (q.length < 2) {
      F.hits = [];
      F.more = false;
      F.searchErr = "";
      renderHits();
      return;
    }
    try {
      const j = await getJson("/api/romfs/search?q=" + encodeURIComponent(q) + modQuery());
      if (mine !== F.seq) return;
      F.hits = (j && j.hits) || [];
      F.more = !!(j && j.more);
      F.searchErr = "";
    } catch (e) {
      if (mine !== F.seq) return;
      F.hits = [];
      F.more = false;
      F.searchErr = e.message || String(e);
    }
    renderHits();
  }

  async function startFiles() {
    if (!F.noticeAsked) F.noticeAsked = loadNotice();
    if (!F.infoAsked) F.infoAsked = loadMods();
    await Promise.all([F.noticeAsked, F.infoAsked]);
    await loadPage("", false);
  }

  function getHashParams() {
    const out = [];
    if (F.path) out.push("path=" + encodeURIComponent(F.path).split("%2F").join("/"));
    if (F.q) out.push("q=" + encodeURIComponent(F.q));
    const m = curMod();
    if (F.mods.length) out.push("mod=" + (m === null ? "none" : m));
    if (m !== null && F.changed) out.push("changed=1");
    return out.join("&");
  }

  function modOf(v) {
    if (v === null) return undefined;
    if (v === "none" || v === "") return null;
    const i = Number(v);
    return Number.isInteger(i) && i >= 0 ? i : undefined;
  }

  async function applyHash(p) {
    F.mod = modOf(p.get("mod"));
    F.changed = p.get("changed") === "1";
    F.q = p.get("q") || "";
    const q = byId("files-q");
    if (q) q.value = F.q;
    await startFiles();
    await runSearch();
    const path = p.get("path") || "";
    if (path) await reveal(path);
    else render();
  }

  async function open(path) {
    await startFiles();
    if (path) await reveal(String(path));
    else render();
    syncHash(false);
  }

  function visibleNodes(path, out) {
    const k = F.kids.get(path);
    if (!k) return;
    for (const n of k.nodes) {
      out.push(n);
      if (isFolder(n) && F.open.has(n.path)) visibleNodes(n.path, out);
    }
  }

  async function onTreeKey(e) {
    if (!["ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft"].includes(e.key)) return;
    const list = [];
    visibleNodes("", list);
    if (!list.length) return;
    e.preventDefault();
    const idx = list.findIndex(n => n.path === F.path);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const next = idx < 0 ? 0 : Math.max(0, Math.min(list.length - 1, idx + (e.key === "ArrowDown" ? 1 : -1)));
      pickNode(list[next]);
      if (F.picked && F.picked.scrollIntoView) F.picked.scrollIntoView({ block: "nearest" });
      return;
    }
    if (idx < 0) return;
    const cur = list[idx];
    if (e.key === "ArrowRight") {
      if (isFolder(cur) && !F.open.has(cur.path)) await toggleNode(cur);
      else if (isFolder(cur) && idx + 1 < list.length && list[idx + 1].path.startsWith(cur.path + "/")) {
        pickNode(list[idx + 1]);
        if (F.picked && F.picked.scrollIntoView) F.picked.scrollIntoView({ block: "nearest" });
      }
      return;
    }
    if (isFolder(cur) && F.open.has(cur.path)) {
      await toggleNode(cur);
    } else if (cur.path.includes("/")) {
      const parPath = cur.path.slice(0, cur.path.lastIndexOf("/"));
      const par = list.find(n => n.path === parPath);
      if (par) {
        pickNode(par);
        if (F.picked && F.picked.scrollIntoView) F.picked.scrollIntoView({ block: "nearest" });
      }
    }
  }

  function initFiles() {
    const q = byId("files-q");
    if (!q) return;
    q.addEventListener("input", () => {
      F.q = q.value;
      clearTimeout(F.timer);
      F.timer = setTimeout(runSearch, 250);
      syncHash(false);
    });
    const pick = byId("files-mod"), box = byId("files-changed"), tree = byId("files-tree");
    if (pick) pick.addEventListener("change", () => changeView(() => { F.mod = modOf(pick.value); }));
    if (box) box.addEventListener("change", () => changeView(() => { F.changed = !!box.checked; }));
    if (tree) tree.addEventListener("keydown", onTreeKey);
  }

  async function changeView(set) {
    set();
    syncHash(true);
    await Promise.all([reloadTree(), runSearch()]);
  }

  window.FilesStudio = { open, applyHash, getHashParams };
  document.addEventListener("DOMContentLoaded", initFiles);
})();
