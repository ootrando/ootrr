import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";

const PAGE_DIR = path.resolve(import.meta.dirname, "..");

function readPage(rel) {
  return fs.readFileSync(path.join(PAGE_DIR, rel), "utf8");
}

test("V2-P1-091: screenRay and gizmoRay return accurate world positions in 2D ortho mode", () => {
  const appSrc = readPage("app.js");
  const gateSrc = readPage("gate-edit.js");
  const rayMatch = appSrc.match(/function screenRay\(F, x, y\) \{[\s\S]*?\n\}/);
  assert.ok(rayMatch, "screenRay helper must exist in app.js");
  const gizmoMatch = gateSrc.match(/function gizmoRay\(F, x, y\) \{[\s\S]*?\n\}/);
  assert.ok(gizmoMatch, "gizmoRay must exist in gate-edit.js");

  const ctx = vm.createContext({
    add: (a, b, s) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s],
    Math
  });
  vm.runInContext(rayMatch[0] + "\n" + gizmoMatch[0], ctx);

  const F = {
    ortho: true,
    w: 1000,
    h: 1000,
    ow: 50,
    oh: 50,
    ax: 1 / 50,
    k: 1 / 50,
    e: [10, 500, 20],
    f: [0, -1, 0],
    r: [1, 0, 0],
    u: [0, 0, -1]
  };
  const r = ctx.screenRay(F, 600, 500);
  assert.ok(Math.abs(r.o[0] - 20) < 1e-6, `expected ortho ray origin x=20, got ${r.o[0]}`);
  assert.ok(Math.abs(r.o[1] - 500) < 1e-6);
  assert.ok(Math.abs(r.o[2] - 20) < 1e-6);
  assert.deepEqual(r.d, [0, -1, 0]);

  const gr = ctx.gizmoRay(F, 600, 500);
  assert.ok(Math.abs(gr.o[0] - 20) < 1e-6, `expected gizmoRay ortho origin x=20, got ${gr.o[0]}`);
  assert.deepEqual(Array.from(gr.d), [0, -1, 0]);
});

test("V2-P1-105: loadMaps clears S.failed and S.empty before notes() runs with S.map = null", () => {
  const appSrc = readPage("app.js");
  const fnMatch = appSrc.match(/async function loadMaps\(\) \{[\s\S]*?\n\}/);
  assert.ok(fnMatch, "loadMaps must exist in app.js");
  assert.match(fnMatch[0], /S\.failed\s*=\s*\[\]/);
  assert.match(fnMatch[0], /S\.empty\s*=\s*0/);
  assert.match(fnMatch[0], /drop\(\)/);
});

test("V2-P1-106: svPoll re-arms SV.timer inside finally even when roomSeq changes mid-poll", async () => {
  const silverSrc = readPage("silver.js");
  const fnMatch = silverSrc.match(/async function svPoll\(\) \{[\s\S]*?\n\}/);
  assert.ok(fnMatch, "svPoll must exist in silver.js");
  let armed = 0;
  let resolveReq;
  const ctx = vm.createContext({
    SV: { editing: true, pollBusy: false, open: true, rec: { map: "HyruleField_Child" }, roomSeq: 1, since: 0, timer: 0, lastLost: 0, said: null },
    S: { map: { name: "HyruleField_Child" } },
    SV_POLL_MS: 250,
    document: { body: { dataset: { tab: "map" } } },
    svFamily: m => m,
    svStopEdit: () => {},
    svReq: () => new Promise(res => { resolveReq = res; }),
    setTimeout: () => { armed += 1; return 42; }
  });
  vm.runInContext(fnMatch[0], ctx);
  const p = ctx.svPoll();
  ctx.SV.roomSeq = 2;
  resolveReq({ enabled: true, events: [] });
  await p;
  assert.equal(ctx.SV.pollBusy, false);
  assert.equal(armed, 1, "svPoll must re-arm timer in finally after roomSeq mismatch");
  assert.equal(ctx.SV.timer, 42);
});

test("V2-P1-108: lwSave preserves newer text typed while save request is in flight", async () => {
  const lwSrc = readPage("logic-win.js");
  const fnMatch = lwSrc.match(/async function lwSave\(\) \{[\s\S]*?\n\}/);
  assert.ok(fnMatch, "lwSave must exist in logic-win.js");
  let resolvePost;
  let resetCalls = 0;
  const target = { kind: "location", id: "Deku Chest", region: "Kokiri Forest", rule: "True" };
  const ctx = vm.createContext({
    LW: { t: target, busy: false, raw: "has_sword", region: "Kokiri Forest", said: null },
    lwNorm: s => s.trim(),
    lwShow: () => {},
    lwReset: () => { resetCalls += 1; },
    toast: () => {},
    post: () => new Promise(res => { resolvePost = res; }),
    window: {}
  });
  vm.runInContext(fnMatch[0], ctx);
  const p = ctx.lwSave();
  ctx.LW.raw = "has_sword and has_shield";
  resolvePost({ rule: "has_sword", region: "Kokiri Forest", file: "Overworld/Kokiri Forest.json", moved_from: [] });
  await p;
  assert.equal(resetCalls, 0, "lwReset must not wipe newer in-flight text");
  assert.equal(ctx.LW.raw, "has_sword and has_shield");
  assert.match(ctx.LW.said.text, /kept newer edits/);
});

test("V2-P1-111: panel applyAll reloads FlagsStudio and graph frame", () => {
  const panelSrc = readPage("panel.js");
  const flagsSrc = readPage("flags.js");
  const shellSrc = readPage("shell.js");
  assert.match(panelSrc, /FlagsStudio\.reload/);
  assert.match(panelSrc, /DevTools\.reloadGraph/);
  assert.match(flagsSrc, /reload:\s*async function/);
  assert.match(shellSrc, /function reloadGraph\(\)/);
});

test("V2-P1-112 & V2-P1-117: cross-tab rank invalidation and out-of-goal placement deep links", () => {
  const dataSrc = readPage("data.js");
  const diffSrc = readPage("difficulty.js");
  assert.match(dataSrc, /DifficultyTab\.invalidateKinds/);
  assert.match(diffSrc, /DataStudio\.invalidate/);
  assert.match(diffSrc, /function invalidateKinds\(savedEdits\)/);
  assert.match(dataSrc, /D\.goal = p\.get\("goal"\) \|\| \(D\.sub === "placements" && !rawQ \? "goal" : "all"\)/);
});
