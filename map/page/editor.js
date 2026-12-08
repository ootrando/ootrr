(function () {
  "use strict";
  const E = {
    loaded: false, loading: false, sub: "edit",
    rows: [], files: [], q: "", kind: "", file: "", ver: "", area: "",
    selected: new Set(), editing: null
  };
  const byId = id => document.getElementById(id);
  const mk = (tag, props, ...kids) => {
    const e = document.createElement(tag);
    if (props) for (const [k, v] of Object.entries(props)) {
      if (k === "className") e.className = v;
      else if (k === "textContent") e.textContent = v;
      else if (k === "checked") e.checked = !!v;
      else if (k === "value") e.value = v;
      else if (v !== null && v !== undefined) e.setAttribute(k, v);
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  };
  const rowKey = r => r.file + "#" + r.idx;

  async function ensureLoaded(force) {
    if ((E.loaded && !force) || E.loading) return;
    E.loading = true;
    const st = byId("le-status");
    if (st) st.textContent = "Loading repo data/ catalogs...";
    try {
      const r = await fetch("/api/editor/catalog", { cache: "no-store" });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const j = await r.json();
      E.rows = j.rows || [];
      E.files = j.files || [];
      E.loaded = true;
      fillSelects();
      render();
    } catch (e) {
      if (st) st.textContent = "Catalog load failed: " + (e.message || e);
    } finally {
      E.loading = false;
    }
  }

  function fillSelects() {
    const kinds = new Set(), areas = new Set();
    E.rows.forEach(r => { if (r.kind) kinds.add(r.kind); if (r.area) areas.add(r.area); });
    const fk = byId("le-kind"), fa = byId("le-area"), ff = byId("le-file");
    if (fk) { fk.replaceChildren(mk("option", { value: "", textContent: "All kinds" }), ...[...kinds].sort().map(k => mk("option", { value: k, textContent: k }))); fk.value = E.kind; }
    if (fa) { fa.replaceChildren(mk("option", { value: "", textContent: "All areas" }), ...[...areas].sort().map(a => mk("option", { value: a, textContent: a }))); fa.value = E.area; }
    if (ff) { ff.replaceChildren(mk("option", { value: "", textContent: "All files" }), ...E.files.map(f => mk("option", { value: f, textContent: f }))); ff.value = E.file; }
  }

  function filtered() {
    const q = E.q.trim().toLowerCase();
    return E.rows.filter(r => {
      if (E.kind && r.kind !== E.kind) return false;
      if (E.area && r.area !== E.area) return false;
      if (E.file && r.file !== E.file) return false;
      if (E.ver === "verified" && !r.verified) return false;
      if (E.ver === "unverified" && r.verified) return false;
      if (E.ver === "pooled" && r.status !== "pooled") return false;
      if (E.ver === "likely" && r.status !== "likely" && r.status !== "guess") return false;
      if (E.ver === "conf" && r.conf !== "item" && r.conf !== "forced") return false;
      if (q && !(r.name + " " + r.area + " " + r.kind + " " + r.region + " " + r.rule + " " + (r.hashes || []).join(" ")).toLowerCase().includes(q)) return false;
      return true;
    });
  }

  function pillClass(st) {
    if (st === "verified") return "dt-pill ok";
    if (st === "pooled") return "dt-pill mod";
    if (st === "likely" || st === "guess") return "dt-pill warn";
    if (st === "item" || st === "forced") return "dt-pill mk";
    return "dt-pill dim";
  }

  function selectedRows() {
    const byK = new Map(E.rows.map(r => [rowKey(r), r]));
    return [...E.selected].map(k => byK.get(k)).filter(Boolean);
  }

  function updateBatchBar() {
    const bar = byId("le-batch"), cnt = byId("le-selcnt"), prev = byId("le-preview");
    const list = selectedRows();
    if (!bar) return;
    bar.style.display = list.length ? "flex" : "none";
    if (cnt) cnt.textContent = list.length + " selected";
    const pat = (byId("le-pat") && byId("le-pat").value.trim()) || "";
    const start = Math.max(0, parseInt((byId("le-start") && byId("le-start").value) || "1", 10) || 1);
    if (prev) {
      if (pat) {
        const sample = list.slice(0, 3).map((_, i) => pat + " " + (start + i)).join(", ") + (list.length > 3 ? ", ..." : "");
        prev.textContent = "Preview: " + sample;
      } else {
        prev.textContent = "Enter a base name to enumerate, or mark Verified / Unverified.";
      }
    }
  }

  async function postEdits(edits, msg) {
    const st = byId("le-status");
    if (st) st.textContent = "Saving " + edits.length + " edit(s) to repo data/...";
    try {
      const r = await fetch("/api/editor/apply", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ edits })
      });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error || ("HTTP " + r.status));
      if (st) st.textContent = (msg || "Saved") + " (" + j.updated + " row(s) in " + (j.files || []).join(", ") + ")";
      await ensureLoaded(true);
    } catch (e) {
      if (st) st.textContent = "Save failed: " + (e.message || e);
    }
  }

  function openEditDrawer(row) {
    E.editing = row;
    const box = byId("le-drawer");
    if (!box) return;
    if (!row) { box.style.display = "none"; return; }
    box.style.display = "flex";
    const fName = mk("input", { type: "text", value: row.name });
    const fArea = mk("input", { type: "text", value: row.area });
    const fKind = mk("input", { type: "text", value: row.kind });
    const fConf = mk("select", {}, ...["", "item", "forced", "pool"].map(v => mk("option", { value: v, textContent: v || "(none)" })));
    fConf.value = row.conf || "";
    const fGrade = mk("select", {}, ...["", "confirmed", "likely", "guess"].map(v => mk("option", { value: v, textContent: v || "(none)" })));
    fGrade.value = row.grade || "";
    const fVer = mk("input", { type: "checkbox", checked: row.verified });
    const fReg = mk("input", { type: "text", value: row.region || "" });
    const fRule = mk("input", { type: "text", value: row.rule || "" });

    const saveBtn = mk("button", { className: "on", textContent: "Save to " + row.file });
    saveBtn.addEventListener("click", () => {
      postEdits([{
        file: row.file, idx: row.idx,
        name: fName.value.trim(), area: fArea.value.trim(), kind: fKind.value.trim(),
        conf: fConf.value, grade: fGrade.value, verified: fVer.checked,
        region: fReg.value.trim(), rule: fRule.value.trim()
      }], "Updated " + fName.value.trim());
    });
    const closeBtn = mk("button", { textContent: "Close" });
    closeBtn.addEventListener("click", () => openEditDrawer(null));
    const mapBtn = mk("button", { className: "dt-btn hot", textContent: "Show on Map" });
    mapBtn.addEventListener("click", () => {
      if (row.hashes && row.hashes[0]) window.DevTools.openMapActor(row.folder || "", row.hashes[0], {});
      else { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(row.name); }
    });
    const field = (label, inp) => mk("div", { className: "le-field" }, mk("label", { className: "soft", textContent: label }), inp);
    box.replaceChildren(
      mk("div", { className: "le-dhead" }, mk("b", { textContent: "Edit location" }), mk("span", { className: "dt-pill dim", textContent: row.file + " #" + row.idx }), closeBtn),
      mk("div", { className: "le-dbody" },
        field("Name", fName),
        field("Area", fArea),
        field("Kind", fKind),
        mk("label", { className: "le-chk" }, fVer, "Verified / Confirmed"),
        field("Confidence (conf)", fConf),
        field("Grade", fGrade),
        field("Region", fReg),
        field("Rule", fRule),
        mk("div", { className: "soft", textContent: "Hashes: " + ((row.hashes || []).join(", ") || "(none)") }),
        mk("div", { className: "soft", textContent: "Evidence: " + ((row.ev || []).join(", ") || "(none)") }),
        mk("div", { className: "row" }, saveBtn, mapBtn)
      )
    );
  }

  function render() {
    const wrap = byId("le-table"), st = byId("le-status");
    if (!wrap) return;
    document.querySelectorAll("#logic-subtabs button").forEach(b => b.classList.toggle("on", b.dataset.sub === E.sub));
    byId("le-wrap").style.display = E.sub === "edit" ? "flex" : "none";
    byId("deps").style.display = E.sub === "deps" ? "block" : "none";
    if (st) st.style.display = E.sub === "edit" ? "" : "none";
    if (E.sub !== "edit" || !E.loaded) return;

    const list = filtered();
    const shown = list.slice(0, 350);
    const verN = list.filter(r => r.verified).length;
    if (st) st.textContent = shown.length + (list.length > shown.length ? " of " + list.length : "") + " rows (" + verN + " verified, " + (list.length - verN) + " unverified)";

    const allChk = mk("input", { type: "checkbox", title: "Select all shown rows" });
    allChk.checked = shown.length > 0 && shown.every(r => E.selected.has(rowKey(r)));
    allChk.addEventListener("change", () => {
      shown.forEach(r => { if (allChk.checked) E.selected.add(rowKey(r)); else E.selected.delete(rowKey(r)); });
      updateBatchBar(); render();
    });

    const thead = mk("thead", {}, mk("tr", {},
      mk("th", {}, allChk),
      mk("th", { textContent: "Name" }),
      mk("th", { textContent: "Area" }),
      mk("th", { textContent: "Kind" }),
      mk("th", { textContent: "Status" }),
      mk("th", { textContent: "Region / Rule" }),
      mk("th", { textContent: "File" }),
      mk("th", { textContent: "Actions" })
    ));

    const tbody = mk("tbody", {}, ...shown.map(r => {
      const k = rowKey(r);
      const cb = mk("input", { type: "checkbox", checked: E.selected.has(k) });
      cb.addEventListener("change", () => {
        if (cb.checked) E.selected.add(k); else E.selected.delete(k);
        updateBatchBar();
      });
      const bEdit = mk("button", { className: "dt-btn hot", textContent: "Edit" });
      bEdit.addEventListener("click", () => openEditDrawer(r));
      const bMap = mk("button", { className: "dt-btn", textContent: "Map" });
      bMap.addEventListener("click", () => {
        if (r.hashes && r.hashes[0]) window.DevTools.openMapActor(r.folder || "", r.hashes[0], {});
        else { window.DevTools.switchTab("map"); if (typeof openCheck === "function") openCheck(r.name); }
      });
      const bDeps = mk("button", { className: "dt-btn", textContent: "Deps" });
      bDeps.addEventListener("click", () => { E.sub = "deps"; render(); if (typeof depShow === "function") depShow("check:" + r.name); });
      return mk("tr", { className: E.selected.has(k) ? "le-sel" : "" },
        mk("td", {}, cb),
        mk("td", { textContent: r.name }),
        mk("td", { textContent: r.area }),
        mk("td", {}, mk("span", { className: "dt-pill dim", textContent: r.kind })),
        mk("td", {}, mk("span", { className: pillClass(r.status), textContent: r.status })),
        mk("td", { className: "soft", textContent: [r.region, r.rule].filter(Boolean).join(" · ") }),
        mk("td", { className: "soft", textContent: r.file.replace(".json", "") }),
        mk("td", {}, mk("div", { className: "dt-acts" }, bEdit, bMap, bDeps))
      );
    }));
    wrap.replaceChildren(mk("table", { className: "dt-grid" }, thead, tbody));
    updateBatchBar();
  }

  function syncHash(push) {
    if (window.DevTools && window.DevTools.currentTab() === "logic") window.DevTools.syncHash(!!push);
  }

  function getHashParams() {
    const p = new URLSearchParams();
    if (E.sub === "deps") {
      p.set("sub", "deps");
      if (typeof D !== "undefined" && D.root) p.set("dep", D.root);
      return p.toString();
    }
    if (E.q) p.set("q", E.q);
    if (E.kind) p.set("kind", E.kind);
    if (E.area) p.set("area", E.area);
    if (E.file) p.set("file", E.file);
    if (E.ver) p.set("ver", E.ver);
    return p.toString();
  }

  async function applyHash(p) {
    const sub = p.get("sub") === "deps" || p.get("tab") === "deps" ? "deps" : "edit";
    E.sub = sub;
    E.q = p.get("q") || "";
    E.kind = p.get("kind") || "";
    E.area = p.get("area") || "";
    E.file = p.get("file") || "";
    E.ver = p.get("ver") || "";
    if (byId("le-q")) byId("le-q").value = E.q;
    if (byId("le-ver")) byId("le-ver").value = E.ver;
    await ensureLoaded(false);
    if (byId("le-kind")) byId("le-kind").value = E.kind;
    if (byId("le-area")) byId("le-area").value = E.area;
    if (byId("le-file")) byId("le-file").value = E.file;
    render();
    if (sub === "deps") {
      const dep = p.get("dep") || "";
      if (typeof D !== "undefined") D.on = true;
      if (dep) {
        if (typeof P !== "undefined" && P.checks && P.checks.length && typeof depRoot === "function") depRoot(dep);
        else if (typeof D !== "undefined") D.want = dep;
      }
    }
  }

  function initEditor() {
    document.querySelectorAll("#logic-subtabs button").forEach(b => {
      b.addEventListener("click", () => { E.sub = b.dataset.sub; render(); syncHash(true); });
    });
    const bind = (id, key, ev) => {
      const e = byId(id);
      if (e) e.addEventListener(ev || "change", () => { E[key] = e.value; render(); syncHash(false); });
    };
    bind("le-q", "q", "input"); bind("le-kind", "kind"); bind("le-area", "area"); bind("le-file", "file"); bind("le-ver", "ver");
    const pat = byId("le-pat"), st = byId("le-start");
    if (pat) pat.addEventListener("input", updateBatchBar);
    if (st) st.addEventListener("input", updateBatchBar);

    const clr = byId("le-clear");
    if (clr) clr.addEventListener("click", () => {
      E.q = E.kind = E.area = E.file = E.ver = "";
      ["le-q", "le-kind", "le-area", "le-file", "le-ver"].forEach(id => { const x = byId(id); if (x) x.value = ""; });
      render();
      syncHash(false);
    });

    const qUnvGs = byId("le-preset-gs");
    if (qUnvGs) qUnvGs.addEventListener("click", () => {
      E.kind = "gs"; E.ver = "unverified";
      if (byId("le-kind")) byId("le-kind").value = "gs";
      if (byId("le-ver")) byId("le-ver").value = "unverified";
      render();
      syncHash(true);
    });

    const bRename = byId("le-apply-name");
    if (bRename) bRename.addEventListener("click", () => {
      const list = selectedRows(), p = (byId("le-pat").value || "").trim();
      const start = Math.max(0, parseInt(byId("le-start").value || "1", 10) || 1);
      if (!list.length || !p) return;
      const edits = list.map((r, i) => ({ file: r.file, idx: r.idx, name: p + " " + (start + i) }));
      postEdits(edits, "Batch renamed " + edits.length + " locations");
    });

    const bVer = byId("le-apply-ver");
    if (bVer) bVer.addEventListener("click", () => {
      const list = selectedRows();
      if (!list.length) return;
      postEdits(list.map(r => ({ file: r.file, idx: r.idx, verified: true })), "Marked verified");
    });

    const bUnv = byId("le-apply-unver");
    if (bUnv) bUnv.addEventListener("click", () => {
      const list = selectedRows();
      if (!list.length) return;
      postEdits(list.map(r => ({ file: r.file, idx: r.idx, verified: false })), "Marked unverified");
    });

    const bClearSel = byId("le-clearsel");
    if (bClearSel) bClearSel.addEventListener("click", () => { E.selected.clear(); updateBatchBar(); render(); });
  }

  window.LogicEditor = {
    open: async function (opts) {
      opts = opts || {};
      if (opts.sub) E.sub = opts.sub;
      await ensureLoaded(false);
      if (opts.hashes && opts.hashes.length) {
        E.sub = "edit";
        E.selected.clear();
        const want = new Set(opts.hashes.map(String));
        E.rows.forEach(r => { if ((r.hashes || []).some(h => want.has(String(h)))) E.selected.add(rowKey(r)); });
        E.q = ""; if (byId("le-q")) byId("le-q").value = "";
        if (opts.area) { E.area = opts.area; if (byId("le-area")) byId("le-area").value = opts.area; }
      }
      render();
      syncHash(false);
    },
    getHashParams,
    applyHash
  };
  document.addEventListener("DOMContentLoaded", initEditor);
})();
