import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const apiSrc = fs.readFileSync(path.resolve(here, "../api.js"), "utf8");

function packTile(id, payload) {
  const idBytes = new TextEncoder().encode(id);
  const body = new Uint8Array(payload);
  const buf = new ArrayBuffer(12 + idBytes.length + body.length);
  const dv = new DataView(buf);
  dv.setUint32(0, idBytes.length, true);
  dv.setUint32(4, 1, true);
  dv.setUint32(8, body.length, true);
  new Uint8Array(buf, 12, idBytes.length).set(idBytes);
  new Uint8Array(buf, 12 + idBytes.length, body.length).set(body);
  return buf;
}

function loadApi(fetchImpl) {
  const ctx = {
    fetch: fetchImpl,
    setTimeout,
    TextDecoder,
    TextEncoder,
    DataView,
    Uint8Array,
    ArrayBuffer,
    Error,
    Promise,
    encodeURIComponent,
  };
  vm.createContext(ctx);
  vm.runInContext(apiSrc, ctx);
  return ctx;
}

test("bug: fetchTiles retries transient network and 503 failures and returns tiles", async () => {
  let calls = 0;
  const ctx = loadApi(async () => {
    calls++;
    if (calls === 1) throw new TypeError("Failed to fetch");
    if (calls === 2) {
      return { ok: false, status: 503, json: async () => ({ error: "too many connections" }) };
    }
    return { ok: true, status: 200, arrayBuffer: async () => packTile("T0", [1, 2, 3, 4]) };
  });
  const got = await ctx.fetchTiles("DeathMountainTrail_Adult", ["T0"], () => true, [1, 1]);
  assert.equal(calls, 3);
  assert.equal(got.length, 1);
  assert.equal(got[0].id, "T0");
  assert.equal(got[0].buf.byteLength, 4);
});

test("bug: fetchTiles does not retry 4xx client errors", async () => {
  let calls = 0;
  const ctx = loadApi(async () => {
    calls++;
    return { ok: false, status: 400, json: async () => ({ error: "bad request" }) };
  });
  await assert.rejects(
    () => ctx.fetchTiles("DeathMountainTrail_Adult", ["T0"], () => true, [1, 1]),
    /bad request/,
  );
  assert.equal(calls, 1);
});

test("bug: fetchTiles stops retrying when map load is superseded", async () => {
  let calls = 0;
  let active = true;
  const ctx = loadApi(async () => {
    calls++;
    active = false;
    throw new TypeError("Failed to fetch");
  });
  await assert.rejects(
    () => ctx.fetchTiles("DeathMountainTrail_Adult", ["T0"], () => active, [1, 1]),
    /Failed to fetch/,
  );
  assert.equal(calls, 1);
});
