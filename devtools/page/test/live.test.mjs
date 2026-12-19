import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const modPath = path.resolve(here, "..", "live.js");

function makeNode(tag, props = {}, ...kids) {
  const handlers = {};
  const node = {
    tag,
    parentNode: null,
    children: [],
    dataset: {},
    style: {},
    value: "",
    textContent: "",
    className: "",
    id: "",
    title: "",
    ...props,
    addEventListener(ev, fn) {
      (handlers[ev] = handlers[ev] || []).push(fn);
    },
    replaceChildren(...next) {
      for (const old of node.children) {
        if (old && old.parentNode === node) old.parentNode = null;
      }
      node.children = next.slice();
      for (const c of node.children) {
        if (c) c.parentNode = node;
      }
    },
  };
  if (kids.length) node.replaceChildren(...kids);
  return node;
}

function loadLive() {
  const code = fs.readFileSync(modPath, "utf8");
  const liveBox = makeNode("div", { id: "live" });
  const teleportBtn = makeNode("button", { id: "teleport" });
  const els = new Map([["live", liveBox], ["teleport", teleportBtn]]);
  const win = { LONGSHOT_MOD: true };
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    Set,
    Map,
    JSON,
    Error,
    Promise,
    TypeError,
    HOSTED: false,
    LIVE_BASE: "",
    S: { map: null, maps: [], foundChecks: null, t: [0, 0, 0], cutOn: false, cut: 0, wait: "" },
    P: { seed: false },
    window: win,
    document: {
      body: { dataset: { tab: "settings" } },
      querySelectorAll: () => [],
    },
    $: id => els.get(id) || null,
    el: makeNode,
    para: (text, cls = "") => makeNode("p", { textContent: text, className: cls }),
    button: (text, fn) => {
      const b = makeNode("button", { textContent: text });
      if (fn) b.addEventListener("click", fn);
      return b;
    },
    check: (_id, label) => makeNode("label", { textContent: label }),
    two: pos => (pos ? pos.join(",") : ""),
    touch: () => {},
    rebuild: () => {},
    cutShow: () => {},
    toast: () => {},
    post: async () => ({ ok: true }),
    get: async () => ({ ok: true, games: [] }),
    setInterval: () => 1,
    setTimeout,
    queueMicrotask,
  };
  sandbox.window = win;
  vm.createContext(sandbox);
  vm.runInContext(code, sandbox, { filename: "live.js" });
  return { ctx: sandbox, liveBox, L: vm.runInContext("L", sandbox) };
}

test("showLive preserves #live-pid-select DOM node and options across polls while Link moves", () => {
  const { ctx, liveBox, L } = loadLive();
  L.games = [{ pid: 101, user: "a" }, { pid: 202, user: "b" }];
  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [1, 2, 3], yaw: 90, pid: 101 };
  ctx.showLive();

  const firstRow = L.pidRow;
  const firstSel = L.pidSel;
  const firstOpt = firstSel.children[1];
  assert.ok(firstRow && firstSel);
  assert.equal(firstRow.parentNode, liveBox);
  assert.equal(firstSel.children.length, 3);
  assert.equal(firstOpt.textContent, "PID 101 (a) *");

  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [4, 5, 6], yaw: 180, pid: 101 };
  ctx.showLive();

  assert.equal(L.pidRow, firstRow);
  assert.equal(L.pidSel, firstSel);
  assert.equal(firstRow.parentNode, liveBox);
  assert.equal(L.pidSel.children[1], firstOpt);

  L.games = [{ pid: 101, user: "a" }, { pid: 202, user: "b" }, { pid: 303, user: "c" }];
  ctx.showLive();

  assert.equal(L.pidRow, firstRow);
  assert.equal(L.pidSel, firstSel);
  assert.equal(L.pidSel.children.length, 4);
  assert.equal(L.pidSel.children[3].textContent, "PID 303 (c)");
});

function texts(node) {
  const own = node.textContent ? [[node.className, node.textContent]] : [];
  return [...own, ...node.children.flatMap(c => (c && c.children ? texts(c) : []))];
}

function shown(now) {
  const { ctx, liveBox, L } = loadLive();
  L.now = { map: "KokiriForest_Child", child: true, pos: [1, 2, 3], yaw: 90, pid: 101, ...now };
  ctx.showLive();
  return texts(liveBox);
}

function marked(now) {
  const { ctx, L } = loadLive();
  const drawn = [];
  ctx.S.map = { name: "KokiriForest_Child" };
  ctx.project = (_f, p) => [p[0], p[2]];
  ctx.devicePixelRatio = 1;
  ctx.l2 = { beginPath() {}, arc() {}, fill() {}, moveTo() {}, lineTo() {}, stroke() {}, fillText: t => drawn.push(t) };
  L.now = { map: "KokiriForest_Child", pos: [1, 2, 3], yaw: null, ...now };
  ctx.drawLink({});
  return drawn.length > 0;
}

const says = (rows, cls, part) => rows.some(([c, t]) => c === cls && t.includes(part));

test("a placed Link is drawn with his position and no note", () => {
  const rows = shown({ moving: true, link: "placed", stopped: false });
  assert.ok(says(rows, "", "KokiriForest_Child, child at 1,2,3"));
  assert.ok(!rows.some(([c]) => c === "warn"));
  assert.ok(!rows.some(([, t]) => t.includes("Waiting")));
  assert.ok(marked({ moving: true, link: "placed" }));
});

test("a load is named in the status line and is no warning", () => {
  const rows = shown({ moving: false, link: "loading", stopped: false });
  assert.ok(says(rows, "", "Loading KokiriForest_Child..."));
  assert.ok(!rows.some(([c, t]) => c === "warn" || t.includes("Waiting")));
  assert.ok(!marked({ moving: false, link: "loading" }));
});

test("a position that hasn't changed yet gets a soft line, also from a program that sends no link key", () => {
  for (const now of [{ moving: false, link: "waiting", stopped: false }, { moving: false }]) {
    const rows = shown(now);
    assert.ok(says(rows, "soft", "Waiting for Link's position on this map. He appears when it changes."));
    assert.ok(!rows.some(([c]) => c === "warn"));
  }
});

test("a game that stopped responding is the only warning, and Link stays drawn", () => {
  const rows = shown({ moving: true, link: "placed", stopped: true });
  assert.deepEqual(rows.filter(([c]) => c === "warn").map(([, t]) => t), ["The game has stopped responding. Link is shown where he was last seen."]);
  const hidden = shown({ moving: false, link: "waiting", stopped: true });
  assert.deepEqual(hidden.filter(([c]) => c === "warn").map(([, t]) => t), ["The game has stopped responding."]);
  assert.ok(marked({ moving: true, link: "placed", stopped: true }));
});

test("the Actor Modifier tab is told about a game that starts after the page opened", async () => {
  const { ctx, L } = loadLive();
  const game = { live: true, pid: 101, map: "HyruleField_Child", pos: [0, 0, 0], moving: false, warp: { ok: false, why: "not user's own" } };
  const asked = [];
  const told = [];
  ctx.fetch = async url => { asked.push(url); return { ok: true, json: async () => game }; };
  ctx.warpShow = () => {};
  ctx.showLive = () => {};
  ctx.window.RecolorStudio = { setLive: j => told.push(j) };
  L.on = true;

  ctx.document.body.dataset.tab = "data";
  await ctx.poll();
  assert.deepEqual(asked, ["/api/live"]);
  assert.equal(told.length, 0);

  ctx.document.body.dataset.tab = "actor_mod";
  await ctx.poll();
  assert.equal(asked[1], "/api/live?probe=1");
  assert.equal(told[0], game);
});

test("follow respects L.autoCut toggle without overriding manual elevation slice when disabled", () => {
  const { ctx, L } = loadLive();
  ctx.S.map = { name: "KokiriForest_Child" };
  ctx.S.maps = [{ name: "KokiriForest_Child" }];
  L.follow = true;
  L.autoCut = true;
  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [10, 20, 30], yaw: 0, pid: 101 };
  ctx.follow();
  assert.deepEqual(ctx.S.t, [10, 20, 30]);
  assert.equal(ctx.S.cutOn, true);
  assert.equal(ctx.S.cut, 24);

  ctx.window.liveAutoCut.set(false);
  assert.equal(L.autoCut, false);
  assert.equal(ctx.S.cutOn, false);

  ctx.S.cutOn = true;
  ctx.S.cut = 50;
  L.now = { map: "KokiriForest_Child", child: true, moving: true, pos: [15, 25, 35], yaw: 90, pid: 101 };
  ctx.follow();
  assert.deepEqual(ctx.S.t, [15, 25, 35]);
  assert.equal(ctx.S.cutOn, true);
  assert.equal(ctx.S.cut, 50, "manual cut must remain untouched when autoCut is off");
});
