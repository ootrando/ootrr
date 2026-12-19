import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const src = fs.readFileSync(path.resolve(here, "..", "graph", "logic-graphs.js"), "utf8");

function any(over = {}) {
  const f = function () {};
  return new Proxy(f, {
    get(t, k) {
      if (k in over) return over[k];
      if (k === "then") return undefined;
      if (k === Symbol.toPrimitive) return () => "";
      if (typeof k === "symbol") return undefined;
      if (!(k in t) || k === "length" || k === "name") t[k] = any();
      return t[k];
    },
    set(t, k, v) { t[k] = v; return true; },
    apply() { return any(); },
  });
}

const INDEX = {
  maps: {},
  groups: [
    { key: "seq:Logic/x.ainb", type: "seq", file: "Logic/x.ainb", map: "", classes: {} },
    { key: "Enemy_T", type: "kind", kind: "Enemy_T", map: "", classes: {} },
  ],
};

function boot(hash) {
  const calls = [];
  const listeners = {};
  const location = { hash, pathname: "/graph/logic-graphs.html", search: "" };
  const answer = body => Promise.resolve({ ok: true, status: 200, text: () => Promise.resolve(JSON.stringify(body)), json: () => Promise.resolve(body) });
  const ctx = {
    document: any({ getElementById: () => any(), createElement: () => any(), createTextNode: () => any(), body: any(), addEventListener() {} }),
    location,
    history: any(),
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    NodeGraph: any(),
    PackView: any({ attach: () => any({ isKey: () => false, active: () => false }) }),
    LiveGraph: any(),
    Palette: any(),
    setTimeout: () => 0,
    clearTimeout() {},
    setInterval: () => 0,
    clearInterval() {},
    console,
    fetch(url) {
      calls.push(url);
      if (url.endsWith("index.json")) return answer(INDEX);
      if (url.startsWith("/api/status")) return answer({ services: [] });
      const graph = { nodes: [], wires: [] };
      if (url.includes("/ai")) return answer({ graphs: { "AI/t.ainb": graph } });
      if (url.startsWith("/api/graph/")) return answer(graph);
      return new Promise(() => {});
    },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
  };
  ctx.window = ctx;
  ctx.parent = ctx;
  vm.runInNewContext(src, ctx);
  const settle = () => new Promise(r => setImmediate(r));
  const go = async h => {
    location.hash = h;
    for (const fn of listeners.hashchange || []) fn();
    await settle();
  };
  return { calls, settle, go };
}

const loads = calls => calls.filter(u => u.startsWith("/api/graph/") || u.startsWith("/data/logic-graphs/ai/"));

test("bug: the graph viewer drops mod= from its address and shows the default mod's graph", async () => {
  const g = boot("#g=evflow:Animal_Cow&mod=1");
  for (let i = 0; i < 5; i++) await g.settle();
  assert.deepEqual(loads(g.calls), ["/api/graph/eventflow?name=Animal_Cow&mod=1"]);
  await g.go("#g=seq:Logic/x.ainb&mod=1");
  await g.go("#g=ai:Enemy_T:AI/t.ainb&mod=1");
  await g.go("#g=ai:Enemy_T:AI/t.ainb&mod=none");
  await g.go("#g=ai:Enemy_T:AI/t.ainb");
  assert.deepEqual(loads(g.calls).slice(1), [
    "/api/graph/ainb?path=Logic%2Fx.ainb&mod=1",
    "/api/graph/ai?kind=Enemy_T&mod=1",
    "/api/graph/ai?kind=Enemy_T&mod=none",
    "/data/logic-graphs/ai/Enemy_T.json",
  ]);
});

test("bug: unlisted seq: Logic .ainb graphs fail to open from RomFS > Files", async () => {
  const g = boot("#g=seq:Logic/FireTemple_Level_Room_02_Prefab_f1d5.logic.module.ainb&mod=0");
  for (let i = 0; i < 5; i++) await g.settle();
  assert.deepEqual(loads(g.calls), [
    "/api/graph/ainb?path=Logic%2FFireTemple_Level_Room_02_Prefab_f1d5.logic.module.ainb&mod=0",
  ]);
});
