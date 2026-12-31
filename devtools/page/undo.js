"use strict";
const UNDO = { steps: [], redo: [], busy: false };
const UNDO_API = {
  placement: { list: "/api/placements", edit: "/api/placements/edit", noun: "enemy", rows: j => j.placements.map(r => [r.id, r]) },
  gate: { list: "/api/gates", edit: "/api/gates/edit", noun: "gate", rows: j => Object.entries(j.gates) },
  hazard: { list: "/api/hazards", edit: "/api/hazards/edit", noun: "hazard", rows: j => (j.hazards || []).map(r => [r.id, r]) },
};
const undoCopy = v => (v === null || v === undefined ? null : JSON.parse(JSON.stringify(v)));
const undoBase = n => (n || "").replace(/_(Adult|Child).*$/, "");
const undoLabel = n => (n === 1 ? "1 edit" : `${n} edits`);
const undoMapName = () => (typeof EM !== "undefined" && EM && EM.name) || (typeof S !== "undefined" && S && S.map && S.map.name) || "";
const undoOnlyGates = step => !!step && !step.batch && Array.isArray(step.recs) && step.recs.length > 0 && step.recs.every(r => r && r.kind === "gate");
const undoOnlyHazards = step => !!step && !step.batch && Array.isArray(step.recs) && step.recs.length > 0 && step.recs.every(r => r && r.kind === "hazard");

function undoSyncBtn() {
  if (typeof $ !== "function") return;
  const b = $("em-undo-btn");
  if (!b) return;
  const n = UNDO.steps.length;
  b.disabled = n === 0 || UNDO.busy;
  b.textContent = n ? `Undo (${n})` : "Undo";
  b.title = n ? `Undo: ${UNDO.steps[n - 1].label} (Ctrl+Z)` : "Nothing to undo (Ctrl+Z)";
}

function undoPush(label, recs) {
  if (!recs.length) return;
  UNDO.redo = [];
  UNDO.steps.push({ label, recs: recs.map(r => ({ kind: r.kind, map: r.map, id: r.id, before: undoCopy(r.before), after: undoCopy(r.after), rev: r.rev === undefined ? null : r.rev, at: r.at === undefined ? null : r.at, raw: r.raw === undefined ? null : r.raw })) });
  undoSyncBtn();
}

function undoBatch(label, map, done) {
  UNDO.steps.push({ label, recs: [], batch: { map, deleted: done.deleted.map(g => ({ id: g.id, index: g.index, text: g.text })), added: done.added.map(a => ({ id: a.id, rev: a.rev })) } });
  undoSyncBtn();
}

async function undoBatchRun(step) {
  const b = step.batch, cur = await get("/api/placements?map=" + encodeURIComponent(b.map)), ids = new Set(cur.placements.map(r => r.id));
  let why = "";
  for (const a of b.added) {
    if (!ids.has(a.id)) why = why || `enemy ${a.id} was deleted since then`;
    else if (cur.revs[a.id] !== a.rev) why = why || `enemy ${a.id} was changed since then`;
  }
  const again = new Set(b.added.map(a => a.id));
  for (const g of b.deleted) if (ids.has(g.id) && !again.has(g.id)) why = why || `enemy ${g.id} was added again since then`;
  if (why) throw new Error(why);
  const ops = b.added.map(a => ({ op: "delete", id: a.id, rev: a.rev })).concat(b.deleted.slice().reverse().map(g => ({ op: "add", index: g.index, raw: g.text })));
  await post("/api/placements/edit", { op: "batch", version: cur.version, ops });
  try { await mvReload(); } catch (e) { EM.baseRows = []; emSyncRows(); }
}

async function undoRead(recs) {
  const seen = {};
  for (const r of recs) {
    const key = r.kind + "|" + r.map;
    if (seen[key]) continue;
    const api = UNDO_API[r.kind], j = await get(api.list + "?map=" + encodeURIComponent(r.map));
    seen[key] = { ver: j.version, docRev: j.rev || "", revs: j.revs || {}, ids: new Set(api.rows(j).map(x => x[0])) };
  }
  return seen;
}

function undoCheck(recs, seen) {
  const done = new Set();
  for (const r of recs) {
    const k = r.kind + "|" + r.map + "|" + r.id;
    if (done.has(k)) continue;
    done.add(k);
    const s = seen[r.kind + "|" + r.map], noun = UNDO_API[r.kind].noun;
    if (r.after === null) {
      if (s.ids.has(r.id)) return `${noun} ${r.id} was added again since you deleted it`;
    } else if (!s.ids.has(r.id)) {
      return `${noun} ${r.id} was deleted since you edited it`;
    } else if (s.revs[r.id] !== r.rev) {
      return `${noun} ${r.id} was changed since you edited it`;
    }
  }
  return "";
}

function undoBody(r, seen) {
  const s = seen[r.kind + "|" + r.map], version = s.ver;
  if (r.kind === "hazard") {
    if (r.before === null) return { op: "delete", id: r.id, rev: s.docRev };
    if (r.after === null) return { op: "create", rev: s.docRev, record: undoCopy(r.before) };
    const unset = Object.keys(r.after).filter(k => !(k in r.before) && k !== "id");
    return { op: "update", id: r.id, rev: s.docRev, record: undoCopy(r.before), unset };
  }
  if (r.before === null) return { op: "delete", id: r.id, version, rev: s.revs[r.id] };
  if (r.after === null) {
    const b = { op: "add", version, record: undoCopy(r.before) };
    if (r.kind === "gate") b.id = r.id;
    if (r.at !== null) b.index = r.at;
    if (r.raw !== null) b.raw = r.raw;
    return b;
  }
  const unset = Object.keys(r.after).filter(k => !(k in r.before) && k !== "id");
  return { op: "update", id: r.id, version, rev: s.revs[r.id], record: undoCopy(r.before), unset };
}

function undoMsg(text, bad, gateStep) {
  if (text) {
    if (typeof toast === "function") toast(text);
    else if (typeof $ === "function" && $("toast")) {
      const t = $("toast");
      t.textContent = text;
      t.style.display = "block";
    }
  }
  if (typeof HZ !== "undefined" && HZ.open) {
    if (typeof hzSay === "function") hzSay(text, bad);
    else { HZ.msg = text || ""; HZ.msgBad = !!bad; }
    return;
  }
  const emOpen = typeof EM !== "undefined" && EM.open;
  if (typeof GED !== "undefined" && (gateStep || !emOpen)) {
    GED.msg = text;
    if (typeof $ === "function" && $("ged-msg")) {
      $("ged-msg").textContent = text;
      $("ged-msg").className = bad ? "warn" : "soft";
    }
  }
  if (emOpen) {
    if (typeof emSay === "function" && (typeof $ !== "function" || $("em-place"))) emSay(text, bad);
    else EM.said = text ? { text, bad: !!bad } : null;
    return;
  }
  if (typeof SV !== "undefined" && SV.open) {
    if (typeof svSay === "function") svSay(text, bad);
    else SV.said = text ? { text, bad: !!bad } : null;
  }
}

function undoFinish() {
  undoSyncBtn();
  if (typeof EM !== "undefined" && EM.open) {
    if (typeof emShow === "function") emShow();
    if (typeof emInfo === "function") emInfo();
  }
  if (typeof HZ !== "undefined" && HZ.open && typeof hzRenderPanel === "function") hzRenderPanel();
  if (typeof gedRefresh === "function") gedRefresh();
  if (typeof touch === "function") touch();
  if (typeof window !== "undefined" && window.DevTools && typeof window.DevTools.invalidateData === "function") window.DevTools.invalidateData();
}

function undoSync(r, j) {
  if (r.kind === "hazard") {
    if (typeof hzSyncUndo === "function") hzSyncUndo(r, j);
    return;
  }
  if (r.kind === "placement") {
    const mapName = undoMapName();
    if (typeof EM !== "undefined" && mapName && undoBase(mapName) === r.map) {
      if (r.before === null) EM.baseRows = EM.baseRows.filter(x => x.id !== r.id);
      else {
        const row = emRec(j.record), at = EM.baseRows.findIndex(x => x.id === r.id);
        if (at >= 0) { EM.baseRows[at] = { ...EM.baseRows[at], ...row }; for (const k of ["gate", "behavior", "always"]) if (!(k in row)) delete EM.baseRows[at][k]; } else EM.baseRows.push(row);
      }
      emSyncRows();
      if (typeof rebuild === "function" && S.look && S.look.boxes) rebuild();
    }
    return;
  }
  if (typeof gedSync === "function") gedSync(r, j);
  if (typeof gedRefresh === "function") gedRefresh();
}

async function undoApplyStep(fromStack, toStack, verb) {
  if (UNDO.busy) return;
  if (!fromStack.length) { undoMsg(`Nothing to ${verb}.`); undoFinish(); return; }
  const step = fromStack[fromStack.length - 1];
  const isGate = !!step && Array.isArray(step.recs) && step.recs.some(r => r && r.kind === "gate");
  const emOpen = typeof EM !== "undefined" && !!EM.open;
  const hzOpen = typeof HZ !== "undefined" && !!HZ.open;
  if (!emOpen && !undoOnlyGates(step) && !(hzOpen && undoOnlyHazards(step))) {
    const what = undoOnlyHazards(step) ? "hazards. Open Hazards" : "enemy placements. Open Enemies";
    undoMsg(`Not ${verb === "undo" ? "undone" : "redone"}: "${step.label}" changes ${what} to ${verb} it.`, true, isGate);
    undoFinish();
    return;
  }
  UNDO.busy = true;
  undoSyncBtn();
  const todo = step.recs.slice().reverse();
  let done = 0;
  if (step.batch && verb === "undo") {
    try {
      await undoBatchRun(step);
      fromStack.pop();
      undoMsg(`Undone: ${step.label}.`, false, false);
    } catch (e) {
      undoMsg(`Not undone, nothing was changed: ${e.message}. The edit stays in the list.`, true, false);
    }
    UNDO.busy = false; undoFinish();
    return;
  }
  try {
    const seen = await undoRead(todo), why = undoCheck(todo, seen);
    if (why) {
      undoMsg(`Not ${verb === "undo" ? "undone" : "redone"}, nothing was changed: ${why}. The edit stays in the list.`, true, isGate);
      UNDO.busy = false; undoFinish();
      return;
    }
    const inverseRecs = [];
    for (const r of todo) {
      const j = await post(UNDO_API[r.kind].edit, undoBody(r, seen));
      done++;
      const sk = seen[r.kind + "|" + r.map];
      if (r.kind === "hazard") {
        sk.docRev = j.rev;
        sk.revs[r.id] = j.item_rev || null;
      } else {
        sk.ver = j.version;
        sk.revs[r.id] = j.rev;
      }
      undoSync(r, j);
      inverseRecs.push({
        kind: r.kind,
        map: r.map,
        id: r.id,
        before: undoCopy(r.after),
        after: undoCopy(r.before),
        rev: r.kind === "hazard" ? (j.item_rev || null) : (j.rev || null),
        at: r.at,
        raw: r.raw,
      });
    }
    fromStack.pop();
    if (toStack) toStack.push({ label: step.label, recs: inverseRecs.reverse() });
    undoMsg(`${verb === "undo" ? "Undone" : "Redone"}: ${step.label}.`, false, isGate);
  } catch (e) {
    if (done) {
      step.recs = todo.slice(done).reverse();
      undoMsg(`Only part of "${step.label}" was ${verb === "undo" ? "undone" : "redone"} (${done} of ${todo.length} records): ${e.message}`, true, isGate);
    } else {
      undoMsg(`Not ${verb === "undo" ? "undone" : "redone"}, nothing was changed: ${e.message}`, true, isGate);
    }
  }
  UNDO.busy = false; undoFinish();
}

async function undoRun() {
  return undoApplyStep(UNDO.steps, UNDO.redo, "undo");
}

async function redoRun() {
  return undoApplyStep(UNDO.redo, UNDO.steps, "redo");
}

if (typeof $ === "function" && $("em-undo-btn")) {
  $("em-undo-btn").addEventListener("click", () => {
    const ged = typeof GED !== "undefined" ? GED : null;
    if (UNDO.busy || (typeof EM !== "undefined" && EM.busy) || (ged && (ged.busy || ged.drag || ged.nw))) return;
    if (ged && (ged.add || ged.mg) && typeof gedCancelTools === "function") gedCancelTools();
    undoRun();
  });
}

window.addEventListener("keydown", e => {
  const key = (e.key || "").toLowerCase();
  const isUndo = (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && key === "z";
  const isRedo = (e.ctrlKey || e.metaKey) && !e.altKey && ((e.shiftKey && key === "z") || (!e.shiftKey && key === "y"));
  if (!isUndo && !isRedo) return;
  const t = e.target || {};
  if (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName || "") || t.isContentEditable) return;
  const ged = typeof GED !== "undefined" ? GED : null;
  const emOpen = typeof EM !== "undefined" && !!EM.open;
  const emBusy = typeof EM !== "undefined" && !!EM.busy;
  const hzOpen = typeof HZ !== "undefined" && !!HZ.open;
  const hzBusy = typeof HZ !== "undefined" && !!(HZ.busy || HZ.drag);
  if (!(emOpen || hzOpen || (typeof gedActive === "function" && gedActive())) || UNDO.busy || emBusy || hzBusy || (typeof MV !== "undefined" && MV.drag) || (typeof emAim !== "undefined" && emAim) || (ged && (ged.busy || ged.drag || ged.nw))) return;
  e.preventDefault();
  if (ged && (ged.add || ged.mg) && typeof gedCancelTools === "function") gedCancelTools();
  if (isRedo) redoRun();
  else undoRun();
});
