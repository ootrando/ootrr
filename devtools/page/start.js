"use strict";
function applyLongshotGate(on, dataEdit) {
  window.LONGSHOT_MOD = !!on;
  const toolsOn = !!(on || dataEdit);
  for (const id of ["em-btn", "gs-btn", "sv-btn", "hz-btn"]) {
    const node = $(id);
    if (node) node.style.display = toolsOn ? "" : "none";
  }
  if (window.EditorModes && typeof window.EditorModes.refresh === "function") {
    window.EditorModes.refresh();
  }
  for (const studio of [window.RecolorStudio, window.ScaleStudio]) {
    if (studio && typeof studio.gateChanged === "function") studio.gateChanged();
  }
  if (typeof ftGateChanged === "function") ftGateChanged();
}
async function begin() {
  const info = await get("/api/info");
  applyLongshotGate(info.longshot_mod, info.data_edit);
  showGame(info);
  if (!HOSTED) { L.on = info.live; L.off = !info.live; }
  showLive();
  teleportShow();
  if (!info.open) { if (!/[#&]l?tab=/.test(location.hash)) ltabShow("settings"); for (const k of ["maps", "dfilters", "mods"]) $(k).textContent = "no game is open"; $("source").textContent = `OOTRR ${info.commit || "(commit not known)"}`; status(); return; }
  if (!await loadMaps()) return;
  const j = await get("/api/search");
  P.checks = j.checks; P.byName = new Map(j.checks.map(c => [c.n, c]));
  await useSeed(P.body);
  const h = readHash(), name = S.check;
  if (window.OwlFlights && window.OwlFlights.wants()) await window.OwlFlights.applyHash(h);
  else if (h.map) await openMap(h.map, h.view);
  if (name) { S.check = name; await openCheck(name); }
  if (D.want !== null) { depTab(true); if (D.want) depRoot(D.want); D.want = null; }
}
(async () => {
  readHash(); showFilters(); modeShow(); requestAnimationFrame(loop);
  try { await begin(); } catch (e) { fail(e.message); }
})();
