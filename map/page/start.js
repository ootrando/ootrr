"use strict";
async function begin() {
  const info = await get("/api/info");
  showGame(info);
  if (!HOSTED) { L.on = info.live; L.off = !info.live; }
  showLive();
  if (!info.open) { if (!new URLSearchParams(location.hash.slice(1)).has("ltab")) ltabShow("settings"); for (const k of ["maps", "dfilters", "mods"]) $(k).textContent = "no game is open"; $("source").textContent = `OOTRR ${info.commit || "(commit not known)"}`; status(); return; }
  if (!await loadMaps()) return;
  const j = await get("/api/search");
  P.checks = j.checks; P.byName = new Map(j.checks.map(c => [c.n, c]));
  await useSeed(P.body);
  const h = readHash(), name = S.check;
  if (h.map) await openMap(h.map, h.view);
  if (name) { S.check = name; await openCheck(name); }
  if (D.want !== null) { depTab(true); if (D.want) depRoot(D.want); D.want = null; }
}
(async () => {
  readHash(); showFilters(); modeShow(); requestAnimationFrame(loop);
  try { await begin(); } catch (e) { fail(e.message); }
})();
