"use strict";
const CP = { sending: false };
const CP_SWAP = { Child: "Adult", Adult: "Child" };


function cpTargets() {
  const rows = mvRows(), me = S.map ? S.maps.find(m => m.name === S.map.name) : null;
  if (!rows.length || rows.some(mvReadOnly) || !me || (me.age !== "child" && me.age !== "adult")) return [];
  if (rows.some(r => r.age !== me.age)) return [];
  const base = typeof mapGroupBase === "function" ? mapGroupBase(me.name) : me.name.replace(/_(Child|Adult)(_.*)?$/, "");
  const rank = typeof mapVariantRank === "function" ? mapVariantRank : (n => n.endsWith("_Child") ? 0 : n.endsWith("_Adult") ? 1 : 2);
  const labelOf = n => (typeof mapVariantLabel === "function" && mapVariantLabel(n)) || (n.endsWith("_Adult") ? "adult" : n.endsWith("_Child") ? "child" : n);
  return S.maps
    .filter(m => m && m.name && m.name !== me.name && (typeof mapGroupBase === "function" ? mapGroupBase(m.name) : m.name.replace(/_(Child|Adult)(_.*)?$/, "")) === base)
    .slice()
    .sort((a, b) => rank(a.name) - rank(b.name) || a.name.localeCompare(b.name))
    .map(m => ({ to: m.name, age: m.age || (m.name.includes("_Adult") ? "adult" : "child"), label: labelOf(m.name) }));
}

function cpTarget() {
  return cpTargets()[0] || null;
}

function cpButtons(box) {
  const list = cpTargets(); if (!list.length) return;
  const wrap = el("div", { style: "display:flex;gap:4px;flex-wrap:wrap;" });
  list.forEach((t, idx) => {
    const b = el("button", { ...(idx === 0 ? { id: "cp-copy" } : {}), textContent: `Copy to ${t.label}`, title: `Put a separate copy of the selected enemies on ${t.to} at the same spot, held the way its kind is: on the ground, 3 units above it for fliers, 1 for water kinds, or on the same wall or ceiling.` });
    b.addEventListener("click", () => cpRun(t));
    wrap.append(b);
  });
  box.append(wrap);
}

async function cpRun(target) {
  const t = target || cpTarget();
  if (!t || EM.busy || UNDO.busy || MV.drag || CP.sending) return;
  const rows = mvRows();
  if (!rows.length || rows.some(mvReadOnly)) return;
  const name = S.map.name, base = undoBase(name), lbl = t.label || t.age;
  const label = rows.length === 1 ? `copied ${rows[0].kind} to ${lbl}` : `copied ${rows.length} enemies to ${lbl}`;
  CP.sending = true; EM.busy = true; emSay(`Copying to ${lbl}...`);
  const entries = [];
  let bad = "";
  try {
    const made = [];
    for (const r of rows) {
      try { made.push((await post("/api/enemies/copy-age", { map: name, to: t.to, id: r.id })).record); }
      catch (e) { throw new Error(`${r.kind} at ${r.pos.map(v => v.toFixed(1)).join(", ")} was not copied: ${e.message}`); }
    }
    let ver = (await get("/api/placements?map=" + encodeURIComponent(base))).version;
    for (const rec of made) {
      const j = await post("/api/placements/edit", { op: "add", version: ver, record: rec });
      ver = j.version;
      entries.push({ kind: "placement", map: base, id: j.record.id, before: null, after: j.record, rev: j.rev });
    }
  } catch (e) { bad = e.message; }
  if (entries.length) undoPush(label, entries);
  CP.sending = false; EM.busy = false;
  if (bad) emSay(entries.length ? `Only ${entries.length} of ${rows.length} were copied (Ctrl+Z removes them): ${bad}` : `Nothing was copied: ${bad}`, true);
  else emSay(`Copied ${entries.length} to ${t.to}. Open it to see ${entries.length === 1 ? "it" : "them"}; Ctrl+Z removes ${entries.length === 1 ? "it" : "them"}.`);
  emShow(); mvRefresh();
}
