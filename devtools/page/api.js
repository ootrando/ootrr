"use strict";
const PARALLEL = 4;
const HOSTED = false;
const LIVE_BASE = "";

async function said(r) {
  let e = `the viewer answered ${r.status}`;
  try { e = (await r.json()).error || e; } catch { e = `the viewer answered ${r.status}`; }
  const err = new Error(e);
  err.status = r.status;
  return err;
}
async function get(url, kind = "json") {
  const r = await fetch(url);
  if (!r.ok) throw await said(r);
  return kind === "json" ? r.json() : r.arrayBuffer();
}
async function fetchTiles(name, ids, ok, delays = [150, 400]) {
  const url = `/api/tiles?map=${encodeURIComponent(name)}&ids=${encodeURIComponent(ids.join(","))}`;
  for (let i = 0; ; i++) {
    try {
      return unpackTiles(await get(url, "buffer"));
    } catch (e) {
      const retryable = !e || !e.status || e.status >= 500;
      if (!retryable || i >= delays.length || (ok && !ok())) throw e;
      await new Promise(r => setTimeout(r, delays[i]));
      if (ok && !ok()) throw e;
    }
  }
}
async function post(url, body) {
  const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  if (!r.ok) throw await said(r);
  return r.json();
}
function unpackTiles(buf) {
  const dv = new DataView(buf), out = [], text = new TextDecoder();
  for (let o = 0; o < buf.byteLength;) {
    const n = dv.getUint32(o, true), ok = dv.getUint32(o + 4, true), len = dv.getUint32(o + 8, true);
    const id = text.decode(new Uint8Array(buf, o + 12, n)), from = o + 12 + n;
    if (from + len > buf.byteLength) throw new Error("the tiles' answer is cut short");
    if (ok) out.push({ id, buf: buf.slice(from, from + len) });
    else out.push({ id, why: text.decode(new Uint8Array(buf, from, len)) });
    o = from + len;
  }
  return out;
}
async function openGame(game, update, mods, dataDir) {
  const body = { game, update, mods };
  if (dataDir !== undefined) body.data_dir = dataDir;
  return post("/api/open", body);
}
async function validatePath(field, value, game, update) {
  return post("/api/settings/validate", { field, value: value || "", game: game || "", update: update || "" });
}
async function saveExtraPaths(dataDir) {
  return post("/api/settings/paths", { data_dir: dataDir || "" });
}
async function pickPath(start, title, file) {
  const body = { start, title, file: !!file };
  if (file) body.kind = "package";
  const r = await post("/api/pick", body);
  return r.path || "";
}
async function readModSeed(i) { return (await get("/api/mod-seed?mod=" + i)).seed; }
