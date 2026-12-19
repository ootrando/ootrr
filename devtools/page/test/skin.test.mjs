import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const skinPath = path.resolve(here, "..", "skin.js");

function loadSkin(extra) {
  const sandbox = {
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    Promise,
    Error,
    JSON,
    Set,
    setTimeout: () => 0,
    clearTimeout: () => {},
    ...(extra || {})
  };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(skinPath, "utf8"), sandbox, { filename: "skin.js" });
  sandbox.SK = vm.runInContext("SK", sandbox);
  return sandbox;
}

function later() {
  let go = null;
  const p = new Promise(r => { go = r; });
  return { p, go };
}

function ok(j) {
  return { ok: true, status: 200, json: async () => j };
}

function png(extra) {
  return ok({ w: 4, h: 4, png: "AAAA", blocks: 10, skipped: 0, changed: 3, empty: [], ...(extra || {}) });
}

function part(over) {
  return { rgb: "#aa2828", to: "#2828aa", hue: 0, pick: "hue", span: 25, lo: 0, hi: 1, empty: false, ...(over || {}) };
}

function ready(ctx) {
  const pics = [];
  ctx.skSetPic = (id, url) => pics.push([id, url]);
  ctx.SK.kind = "Enemy_X";
  ctx.SK.skin = "X_Alb";
  ctx.SK.beforeUrl = "blob:before";
  ctx.SK.afterUrl = "blob:before";
  ctx.SK.parts = [part()];
  return pics;
}

test("paint keeps one request in flight and sends the newest values when it returns", async () => {
  const gates = [later(), later(), later()];
  const sent = [];
  const ctx = loadSkin({
    fetch: (url, opt) => {
      sent.push({ url, body: JSON.parse(opt.body) });
      return gates[sent.length - 1].p;
    }
  });
  const pics = ready(ctx);
  const first = ctx.skPaint(false);
  ctx.SK.parts[0].to = "#111111";
  ctx.skPaint(false);
  ctx.SK.parts[0].to = "#222222";
  ctx.skPaint(false);
  ctx.SK.parts[0].to = "#333333";
  ctx.skPaint(true);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].url, "/api/skin/paint");
  assert.equal(sent[0].body.full, false);
  assert.equal(sent[0].body.skin, "X_Alb");
  gates[0].go(png());
  assert.equal(await first, true);
  await new Promise(r => setTimeout(r, 0));
  assert.equal(sent.length, 2);
  assert.equal(sent[1].body.parts[0].to, "#333333");
  assert.equal(sent[1].body.full, true);
  assert.equal(pics.length, 1);
  gates[1].go(png({ png: "BBBB" }));
  await new Promise(r => setTimeout(r, 0));
  assert.equal(sent.length, 2);
  assert.deepEqual(pics[1], ["sk-after", "data:image/png;base64,BBBB"]);
  assert.equal(ctx.SK.afterUrl, "data:image/png;base64,BBBB");
});

test("a drag of 5 changes with slow answers shows a picture before it ends and ends on the last values", async () => {
  const gates = [];
  const sent = [];
  const ctx = loadSkin({
    fetch: (url, opt) => {
      const g = later();
      gates.push(g);
      sent.push(JSON.parse(opt.body));
      return g.p;
    }
  });
  const pics = ready(ctx);
  const tick = () => new Promise(r => setTimeout(r, 0));
  const colours = ["#101010", "#202020", "#303030", "#404040", "#505050"];
  ctx.SK.parts[0].to = colours[0];
  ctx.skPaint(false);
  for (let i = 1; i < 4; i++) {
    ctx.SK.parts[0].to = colours[i];
    ctx.skPaint(false);
  }
  gates[0].go(png({ png: "P0" }));
  await tick();
  assert.deepEqual(pics, [["sk-after", "data:image/png;base64,P0"]]);
  ctx.SK.parts[0].to = colours[4];
  ctx.skPaint(true);
  assert.equal(sent.length, 2);
  assert.equal(sent[1].parts[0].to, colours[3]);
  gates[1].go(png({ png: "P1" }));
  await tick();
  assert.equal(sent.length, 3);
  assert.equal(sent[2].parts[0].to, colours[4]);
  assert.equal(sent[2].full, true);
  gates[2].go(png({ png: "P2" }));
  await tick();
  assert.equal(ctx.SK.afterUrl, "data:image/png;base64,P2");
  assert.equal(pics.length, 3);
});

test("an old preview answer never replaces a newer full one", async () => {
  const gates = [];
  const sent = [];
  const ctx = loadSkin({
    fetch: (url, opt) => {
      const g = later();
      gates.push(g);
      sent.push(JSON.parse(opt.body));
      return g.p;
    }
  });
  ready(ctx);
  ctx.skSetPic = () => {};
  const tick = () => new Promise(r => setTimeout(r, 0));
  ctx.skPaint(false);
  ctx.skPaint(true);
  assert.equal(sent.length, 1);
  gates[0].go(png({ png: "PREVIEW" }));
  await tick();
  assert.equal(sent.length, 2);
  assert.equal(sent[1].full, true);
  gates[1].go(png({ png: "FULL" }));
  await tick();
  assert.equal(ctx.SK.afterUrl, "data:image/png;base64,FULL");
  assert.equal(sent.length, 2);
});

test("an answer for a skin that was left and opened again is dropped", async () => {
  const slow = later();
  const ctx = loadSkin({ fetch: () => slow.p });
  const pics = ready(ctx);
  const first = ctx.skPaint(true);
  ctx.skClearPics();
  pics.length = 0;
  slow.go(png());
  assert.equal(await first, false);
  assert.equal(pics.length, 0);
  assert.equal(ctx.SK.afterUrl, "");
});

test("the empty marks, the skipped caption and an error wait for the same values", async () => {
  const slow = later();
  const ctx = loadSkin({ fetch: () => slow.p });
  const pics = ready(ctx);
  const marks = [];
  const caps = [];
  ctx.skMarkEmpty = l => marks.push(l);
  ctx.skById = id => (id === "sk-cap" ? { set textContent(t) { caps.push(t); } } : null);
  const first = ctx.skPaint(true);
  ctx.SK.parts[0].to = "#999999";
  slow.go(png({ empty: [0], skipped: 4 }));
  assert.equal(await first, true);
  assert.equal(pics.length, 1);
  assert.deepEqual(marks, []);
  assert.deepEqual(caps, []);
  const bad = later();
  const c2 = loadSkin({ fetch: () => bad.p });
  const p2 = ready(c2);
  const run = c2.skPaint(true);
  c2.SK.parts[0].to = "#999999";
  bad.go({ ok: false, status: 400, json: async () => ({ error: "boom" }) });
  await run;
  assert.equal(c2.SK.note, "");
  assert.equal(p2.length, 0);
});

test("Remove all parts during a request does not leave the late picture up", async () => {
  const gates = [];
  const ctx = loadSkin({
    fetch: () => {
      const g = later();
      gates.push(g);
      return g.p;
    }
  });
  ready(ctx);
  ctx.skSetPic = () => {};
  const tick = () => new Promise(r => setTimeout(r, 0));
  ctx.skPaint(true);
  ctx.SK.parts = [];
  ctx.skPaint(true);
  gates[0].go(png({ png: "OLDPARTS" }));
  await tick();
  assert.equal(gates.length, 2);
  gates[1].go(png({ png: "NOPARTS" }));
  await tick();
  assert.equal(ctx.SK.afterUrl, "data:image/png;base64,NOPARTS");
});

test("a paint answer for another opened skin is dropped", async () => {
  const slow = later();
  const ctx = loadSkin({ fetch: () => slow.p });
  const pics = ready(ctx);
  const first = ctx.skPaint(true);
  ctx.skClearPics();
  ctx.SK.skin = "Other_Alb";
  ctx.SK.parts = [];
  pics.length = 0;
  slow.go(png());
  assert.equal(await first, false);
  assert.equal(pics.length, 0);
});

test("a late skin picture for a skin no longer picked is dropped", async () => {
  const slow = later();
  const ctx = loadSkin();
  const pics = [];
  ctx.skSetPic = (id, url) => pics.push([id, url]);
  ctx.skLoadPic = name => (name === "One_Alb" ? slow.p : Promise.resolve("blob:two"));
  const first = ctx.skPick("One_Alb");
  const second = ctx.skPick("Two_Alb");
  assert.equal(await second, true);
  slow.go("blob:one");
  assert.equal(await first, false);
  assert.equal(ctx.SK.skin, "Two_Alb");
  assert.equal(ctx.SK.beforeUrl, "blob:two");
  assert.ok(!pics.some(p => p[1] === "blob:one"));
});

test("an answer for an enemy no longer picked is dropped", async () => {
  const slow = later();
  const fast = later();
  const ctx = loadSkin({ fetch: url => (url.includes("Enemy_A") ? slow.p : fast.p) });
  ctx.skSetPic = () => {};
  const loaded = [];
  ctx.skLoadPic = name => { loaded.push(name); return Promise.resolve("blob:" + name); };
  const first = ctx.skPickKind("Enemy_A");
  const second = ctx.skPickKind("Enemy_B");
  fast.go(ok({ skins: [{ name: "B_Alb", w: 4, h: 4 }] }));
  await second;
  slow.go(ok({ skins: [{ name: "A_Alb", w: 4, h: 4 }] }));
  assert.equal(await first, false);
  assert.equal(ctx.SK.kind, "Enemy_B");
  assert.deepEqual(loaded, ["B_Alb"]);
});

test("changing the enemy or skin clears the pictures and parts at once, and a failed load leaves them cleared with the server's sentence", async () => {
  const gate = later();
  const ctx = loadSkin({ fetch: () => gate.p });
  const pics = ready(ctx);
  ctx.skPickKind("Enemy_Y");
  assert.deepEqual(pics, [["sk-before", ""], ["sk-after", ""]]);
  assert.equal(ctx.SK.parts.length, 0);
  assert.equal(ctx.SK.beforeUrl, "");
  gate.go({ ok: false, status: 404, json: async () => ({ error: "the game has no model file Model/Y.bfres.zs" }) });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.SK.note, "the game has no model file Model/Y.bfres.zs");
  const pics2 = ready(ctx);
  ctx.skLoadPic = () => Promise.reject(new Error("Y_Alb can't be read as a picture"));
  const run = ctx.skPick("Z_Alb");
  assert.deepEqual(pics2, [["sk-before", ""], ["sk-after", ""]]);
  assert.equal(ctx.SK.beforeUrl, "");
  assert.equal(await run, false);
  assert.equal(ctx.SK.note, "Y_Alb can't be read as a picture");
  assert.equal(ctx.SK.afterUrl, "");
});

test("a failed paint empties the After picture and shows the server's sentence", async () => {
  const ctx = loadSkin({ fetch: async () => ({ ok: false, status: 400, json: async () => ({ error: "part 0: to must be a colour like #rrggbb" }) }) });
  const pics = ready(ctx);
  assert.equal(await ctx.skPaint(true), false);
  assert.deepEqual(pics, [["sk-after", ""]]);
  assert.equal(ctx.SK.note, "part 0: to must be a colour like #rrggbb");
});

test("the enemy list comes from /api/skins/enemies, and nothing loads until the card is shown", async () => {
  const asked = [];
  let seen = null;
  const card = {};
  const ctx = loadSkin({
    document: { getElementById: id => (id === "sk-card" ? card : null) },
    IntersectionObserver: function (cb) {
      seen = cb;
      this.observe = () => {};
      this.disconnect = () => {};
    },
    fetch: async url => {
      asked.push(url);
      return ok({ enemies: [{ kind: "Enemy_LikeLike", skins: 1 }] });
    }
  });
  ctx.skPickKind = async () => true;
  ctx.skRenderKinds = () => [{ kind: "Enemy_LikeLike" }];
  ctx.skFirstShown(ctx.skLoadKinds);
  assert.deepEqual(asked, []);
  seen([{ isIntersecting: false }]);
  assert.deepEqual(asked, []);
  seen([{ isIntersecting: true }]);
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(asked, ["/api/skins/enemies"]);
  assert.deepEqual(ctx.SK.kinds.map(k => k.kind), ["Enemy_LikeLike"]);
});

test("a click on the Before picture asks for the pixel and adds a part, at most 8", async () => {
  const asked = [];
  const ctx = loadSkin({
    fetch: async url => {
      asked.push(url);
      return ok({ rgb: "#aa2828", hue: 25.5, chroma: 0.1, light: 0.5, pick: "hue" });
    }
  });
  ready(ctx);
  ctx.SK.parts = [];
  ctx.skPaint = () => {};
  const ev = { clientX: 60, clientY: 30, currentTarget: { getBoundingClientRect: () => ({ left: 10, top: 10, width: 100, height: 100 }) } };
  assert.equal(await ctx.skClick(ev), true);
  assert.match(asked[0], /^\/api\/skin\/pixel\?skin=X_Alb&x=0\.5&y=0\.2/);
  const p = ctx.SK.parts[0];
  assert.deepEqual([p.to, p.rgb, p.span, p.lo, p.hi, p.pick], [null, "#aa2828", 15, 0, 1, "hue"]);
  while (ctx.SK.parts.length < 8) ctx.SK.parts.push(part());
  assert.equal(await ctx.skClick(ev), false);
  assert.equal(ctx.SK.parts.length, 8);
  assert.equal(asked.length, 1);
});

test("a part named in empty says it matches nothing", () => {
  const ctx = loadSkin();
  ctx.SK.parts = [part(), part(), part()];
  ctx.skMarkEmpty([1]);
  assert.deepEqual(ctx.SK.parts.map(p => p.empty), [false, true, false]);
});

test("after a full paint the page says how many blocks the build cannot recolour", () => {
  const ctx = loadSkin();
  ctx.SK.skin = "X_Alb";
  ctx.skSetPic = () => {};
  const caps = [];
  ctx.skById = id => (id === "sk-cap" ? { set textContent(t) { caps.push(t); } } : null);
  ctx.skPaintDone(true, { w: 4, h: 4, png: "AA", blocks: 200, skipped: 6, changed: 20, empty: [] }, true);
  ctx.skPaintDone(true, { w: 4, h: 4, png: "AA", blocks: 200, skipped: 0, changed: 20, empty: [] }, true);
  ctx.skPaintDone(false, { w: 4, h: 4, png: "AA", blocks: 0, skipped: 0, changed: 0, empty: [] }, true);
  assert.equal(caps.length, 2);
  assert.match(caps[0], /6 of 200 blocks/);
  assert.equal(caps[1], "");
});

test("a number box being typed in is not rewritten", () => {
  const a = { value: "" };
  const b = { value: "" };
  const ctx = loadSkin({ document: { activeElement: b } });
  ctx.skSyncPair(a, b, 40);
  assert.equal(a.value, "40");
  assert.equal(b.value, "");
});

test("Copy recipe gives enemy and the parts of every skin as JSON", () => {
  const ctx = loadSkin();
  ready(ctx);
  ctx.SK.parts = [part({ hue: 25.5, span: 30, lo: 0.2, hi: 0.9 }), part({ pick: "grey", to: "#00ff00" })];
  const j = JSON.parse(ctx.skRecipe());
  assert.deepEqual(Object.keys(j), ["enemy", "skins"]);
  assert.equal(j.enemy, "Enemy_X");
  assert.deepEqual(Object.keys(j.skins), ["X_Alb"]);
  assert.deepEqual(JSON.parse(JSON.stringify(j.skins.X_Alb[0])), { to: "#2828aa", pick: "hue", light: [0.2, 0.9], mid: 25.5, span: 30 });
  assert.deepEqual(JSON.parse(JSON.stringify(j.skins.X_Alb[1])), { to: "#00ff00", pick: "grey", light: [0, 1] });
});

test("Copy Rust gives one Tint line a part, and a grey part uses grey", () => {
  const ctx = loadSkin();
  ready(ctx);
  ctx.SK.parts = [part({ hue: 25.5, span: 30, lo: 0.2, hi: 0.9 }), part({ pick: "grey", to: "#00ff00" })];
  assert.equal(
    ctx.skRust(),
    "// X_Alb\nTint::new([40, 40, 170]).band(25.5, 30.0).chroma(3.0, 12.0).light(0.2, 0.9)\nTint::new([0, 255, 0]).grey(6.0, 18.0).light(0.0, 1.0)"
  );
});

test("Copy recipe and Copy Rust cover every skin that has parts, the skin named first", () => {
  const ctx = loadSkin();
  ready(ctx);
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }, { name: "Z_Alb" }];
  ctx.SK.store = { Z_Alb: [part({ to: "#00ff00" })], Y_Alb: [] };
  ctx.SK.name = "Mine";
  const j = JSON.parse(ctx.skRecipe());
  assert.deepEqual(Object.keys(j), ["name", "enemy", "skins"]);
  assert.equal(j.name, "Mine");
  assert.equal(Object.keys(j.skins).join(","), "X_Alb,Z_Alb");
  const rust = ctx.skRust().split("\n");
  assert.deepEqual([rust[0], rust[2], rust[3]], ["// X_Alb", "", "// Z_Alb"]);
  assert.match(rust[4], /^Tint::new\(\[0, 255, 0\]\)/);
});

test("the copy buttons put the text on the clipboard and refuse with no part", async () => {
  const wrote = [];
  const ctx = loadSkin({ navigator: { clipboard: { writeText: async t => { wrote.push(t); } } } });
  ready(ctx);
  assert.equal(await ctx.skCopy(ctx.skRecipe(), "recipe"), true);
  assert.equal(JSON.parse(wrote[0]).enemy, "Enemy_X");
  ctx.SK.parts = [];
  assert.equal(await ctx.skCopy("x", "recipe"), false);
  assert.equal(wrote.length, 1);
});

test("the page does no colour maths any more", () => {
  const ctx = loadSkin();
  for (const gone of ["skTint", "skRepaint", "SK_LIN", "skCurve"]) assert.equal(typeof ctx[gone], "undefined", gone);
});

test("skin.js is plain DOM and the card has images, no canvas, and the new controls", () => {
  const src = fs.readFileSync(skinPath, "utf8");
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "<!--", "/*", "canvas"]) {
    assert.equal(src.includes(bad), false, bad);
  }
  assert.equal(/\beval\s*\(/.test(src), false);
  assert.equal(src.includes("//"), false);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.ok(html.includes('<script src="skin.js"></script>'));
  const from = html.indexOf('id="sk-card"');
  const card = html.slice(from, html.indexOf('<div class="rc-card"', from + 10));
  assert.equal(card.includes("canvas"), false);
  assert.ok(card.includes('<img id="sk-before"') && card.includes('<img id="sk-after"'));
  for (const id of ["sk-filter", "sk-enemy", "sk-skin", "sk-parts", "sk-original", "sk-clear", "sk-copy", "sk-copy-rust", "sk-status", "sk-cap", "sk-undo", "sk-redo", "sk-all", "sk-saved", "sk-load", "sk-save", "sk-save-as", "sk-remove", "sk-name", "sk-saved-msg", "sk-ask", "sk-ask-text", "sk-ask-yes", "sk-ask-no", "sk-before-wait", "sk-after-wait"]) {
    assert.ok(card.includes(`id="${id}"`), id);
  }
  for (const gone of ["sk-hue", "sk-gain", "sk-lift"]) assert.equal(html.includes(`id="${gone}`), false, gone);
  assert.ok(from > html.indexOf('id="panel-recolor"') && from < html.indexOf('id="rc-enemy-sel"'));
  const rs = fs.readFileSync(path.resolve(here, "..", "..", "src", "page.rs"), "utf8");
  assert.ok(rs.includes('("/skin.js"'));
});

test("the skin picture is read into a data address, and the card uses no blob address", async () => {
  const src = fs.readFileSync(skinPath, "utf8");
  for (const bad of ["blob:", "createObjectURL", "revokeObjectURL"]) assert.equal(src.includes(bad), false, bad);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  const from = html.indexOf('id="sk-card"');
  assert.equal(html.slice(from, html.indexOf('<div class="rc-card"', from + 10)).includes("blob:"), false);
  const asked = [];
  const ctx = loadSkin({
    fetch: async url => {
      asked.push(url);
      return { ok: true, status: 200, blob: async () => "BLOB" };
    },
    FileReader: function () {
      this.readAsDataURL = b => {
        this.result = "data:image/png;base64,from-" + b;
        this.onload();
      };
    }
  });
  assert.equal(await ctx.skLoadPic("X_Alb"), "data:image/png;base64,from-BLOB");
  assert.deepEqual(asked, ["/api/skin.png?name=X_Alb"]);
});

test("opening a skin sets the Skin list to it", async () => {
  const ctx = loadSkin();
  const seen = [];
  ctx.skRenderSkins = () => seen.push(ctx.SK.skin);
  ctx.skSetPic = () => {};
  ctx.skLoadPic = async () => "data:image/png;base64,AA";
  await ctx.skPick("Two_Alb");
  assert.ok(seen.length > 0);
  assert.ok(seen.every(s => s === "Two_Alb"));
});

function fakeDoc(over) {
  const box = { hidden: true, value: "", focus() {}, select() { this.selected = true; } };
  const document = {
    body: { appendChild: () => {}, removeChild: () => {} },
    getElementById: id => (id === "sk-copybox" ? box : null),
    createElement: () => ({ style: {}, setAttribute() {}, select() {} }),
    execCommand: () => true,
    ...(over || {})
  };
  return { box, document };
}

test("Copy tries the clipboard, then a hidden textarea, then a read-only box", async () => {
  const refuse = { clipboard: { writeText: async () => { throw new Error("refused"); } } };
  const a = fakeDoc();
  const c1 = loadSkin({ navigator: refuse, document: a.document });
  ready(c1);
  assert.equal(await c1.skCopy("T", "recipe"), true);
  assert.equal(a.box.hidden, true);
  const b = fakeDoc({ execCommand: () => false });
  const c2 = loadSkin({ navigator: refuse, document: b.document });
  ready(c2);
  const said = [];
  c2.skStatus = (t, cls) => said.push([t, cls]);
  assert.equal(await c2.skCopy("TEXT", "recipe"), false);
  assert.equal(b.box.hidden, false);
  assert.equal(b.box.value, "TEXT");
  assert.equal(b.box.selected, true);
  assert.match(said[0][0], /selected in the box/);
});

function liveCtx() {
  const sent = [];
  const gates = [];
  const ctx = loadSkin({
    fetch: (url, opt) => {
      if (url === "/api/skin/live") {
        sent.push(JSON.parse(opt.body));
        const g = later();
        gates.push(g);
        return g.p;
      }
      return Promise.resolve(png());
    }
  });
  ready(ctx);
  ctx.skSetPic = () => {};
  return { ctx, sent, gates };
}

const tickOf = () => new Promise(r => setTimeout(r, 0));

test("Show in game sends nothing while dragging or unticked, and the tick sends at once", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.skPaint(false);
  await ctx.skRelease();
  assert.equal(sent.length, 0);
  ctx.SK.live = false;
  ctx.skLiveSend();
  assert.equal(sent.length, 0);
  ctx.skLiveTick(true);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].op, "show");
  assert.equal(sent[0].skin, "X_Alb");
  assert.equal(sent[0].parts.length, 1);
  gates[0].go(ok({ ready: true, text: "Wrote X_Alb.png into the skin preview." }));
  await tickOf();
  ctx.skLiveTick(false);
  ctx.skRelease();
  assert.equal(sent.length, 1);
});

test("fix: a colour changed while Show in game is unticked says it is only on the page", async () => {
  const { ctx, sent } = liveCtx();
  const said = [];
  ctx.skLiveSay = (text, cls) => said.push([text, cls]);
  await ctx.skRelease();
  assert.equal(sent.length, 0);
  assert.match(said[0][0], /only on this page/);
  assert.equal(said[0][1], "bad");

  ctx.SK.parts[0].to = null;
  await ctx.skRelease();
  assert.equal(said.length, 1);
  await ctx.skLiveTick(true);
  assert.equal(sent.length, 0);
  assert.match(said.at(-1)[0], /choose a new colour/);
});

test("Show in game keeps one request in flight and the newest values win", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.live = true;
  ctx.SK.parts[0].to = "#111111";
  ctx.skLiveSend();
  ctx.SK.parts[0].to = "#222222";
  ctx.skLiveSend();
  ctx.SK.parts[0].to = "#333333";
  ctx.skLiveSend();
  assert.equal(sent.length, 1);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  assert.equal(sent.length, 2);
  assert.equal(sent[1].parts[0].to, "#333333");
  gates[1].go(ok({ ready: true, text: "b" }));
  await tickOf();
  assert.equal(sent.length, 2);
});

test("Put back sends clear and unticks, and a refusal sentence is shown", async () => {
  const { ctx, sent, gates } = liveCtx();
  const said = [];
  ctx.skLiveSay = (t, c) => said.push([t, c]);
  ctx.SK.live = true;
  const run = ctx.skPutBack();
  assert.deepEqual(sent, [{ op: "clear" }]);
  assert.equal(ctx.SK.live, false);
  gates[0].go({ ok: false, status: 409, json: async () => ({ error: "This game was started without the skin preview. Start it again from a playtest." }) });
  assert.equal(await run, false);
  assert.match(said[0][0], /started without the skin preview/);
});

test("a paint that ends later does not overwrite the copy message", async () => {
  const slow = later();
  const ctx = loadSkin({ fetch: () => slow.p });
  ready(ctx);
  const said = [];
  ctx.skStatus = t => said.push(t);
  const run = ctx.skPaint(true);
  slow.go(png());
  await run;
  assert.deepEqual(said, []);
});

function fresh(extra) {
  const ctx = loadSkin({ fetch: async () => png(), ...(extra || {}) });
  ctx.skSetPic = () => {};
  ctx.skLoadPic = async n => "data:image/png;base64," + n;
  ctx.SK.kind = "Enemy_X";
  ctx.SK.skin = "X_Alb";
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }, { name: "Z_Alb" }];
  ctx.SK.beforeUrl = "data:before";
  ctx.skHistReset();
  return ctx;
}

const tos = ctx => ctx.SK.parts.map(p => p.to).join(",");

test("undo and redo step back through releases, added parts, removed parts, and a new step drops the redo", async () => {
  const ctx = fresh();
  const put = to => {
    ctx.SK.parts.push(part({ to }));
    ctx.skRelease();
  };
  put("#111111");
  put("#222222");
  ctx.SK.parts[0].to = "#333333";
  ctx.skRelease();
  ctx.skRelease();
  ctx.SK.parts.splice(1, 1);
  ctx.skRelease();
  assert.equal(ctx.SK.hist.length, 5);
  assert.equal(tos(ctx), "#333333");
  assert.equal(await ctx.skUndo(), true);
  assert.equal(tos(ctx), "#333333,#222222");
  await ctx.skUndo();
  assert.equal(tos(ctx), "#111111,#222222");
  await ctx.skUndo();
  assert.equal(tos(ctx), "#111111");
  await ctx.skUndo();
  assert.equal(tos(ctx), "");
  assert.equal(await ctx.skUndo(), false);
  await ctx.skRedo();
  await ctx.skRedo();
  assert.equal(tos(ctx), "#111111,#222222");
  put("#444444");
  assert.equal(await ctx.skRedo(), false);
  assert.equal(tos(ctx), "#111111,#222222,#444444");
  assert.equal(ctx.SK.hist.length, 4);
});

test("undo keeps at most 100 steps", async () => {
  const ctx = fresh();
  for (let i = 0; i < 150; i++) {
    ctx.SK.parts = [part({ to: "#" + (0x100000 + i).toString(16) })];
    ctx.skRecord();
  }
  assert.equal(ctx.SK.hist.length, 101);
  let undone = 0;
  while (await ctx.skUndo()) undone += 1;
  assert.equal(undone, 100);
  assert.equal(tos(ctx), "#100031");
  let redone = 0;
  while (await ctx.skRedo()) redone += 1;
  assert.equal(redone, 100);
  assert.equal(tos(ctx), "#100095");
});

test("an undo of a part sends the new picture and the skins to the game", async () => {
  const sent = [];
  const ctx = fresh({ fetch: async (url, opt) => { sent.push([url, JSON.parse(opt.body)]); return png(); } });
  ctx.SK.live = true;
  ctx.SK.parts.push(part());
  ctx.skRelease();
  await tickOf();
  sent.length = 0;
  await ctx.skUndo();
  await tickOf();
  assert.ok(sent.some(s => s[0] === "/api/skin/paint" && s[1].parts.length === 0));
  assert.ok(sent.some(s => s[0] === "/api/skin/live" && s[1].skin === "X_Alb" && s[1].parts.length === 0));
});

test("changing skin inside one enemy keeps the parts of every skin", async () => {
  const ctx = fresh();
  ctx.SK.parts.push(part({ to: "#aa0000" }));
  await ctx.skSwitch("Y_Alb");
  assert.equal(ctx.SK.skin, "Y_Alb");
  assert.equal(ctx.SK.parts.length, 0);
  ctx.SK.parts.push(part({ to: "#00bb00" }));
  ctx.skRelease();
  await ctx.skSwitch("X_Alb");
  assert.equal(tos(ctx), "#aa0000");
  await ctx.skSwitch("Y_Alb");
  assert.equal(tos(ctx), "#00bb00");
  assert.equal(ctx.skUsed().join(","), "X_Alb,Y_Alb");
  await ctx.skSwitch("Z_Alb");
  assert.equal(ctx.skUsed().join(","), "X_Alb,Y_Alb");
  assert.equal(ctx.skSnap().includes("#aa0000") && ctx.skSnap().includes("#00bb00"), true);
});

test("changing the enemy forgets the parts and the steps of the old one", async () => {
  const ctx = fresh({ fetch: async url => (url.startsWith("/api/skins?") ? ok({ skins: [{ name: "B_Alb", w: 4, h: 4 }] }) : png()) });
  ctx.SK.parts.push(part());
  ctx.skRelease();
  assert.equal(ctx.SK.hist.length, 2);
  await ctx.skPickKind("Enemy_B");
  assert.equal(ctx.skUsed().length, 0);
  assert.equal(ctx.SK.hist.length, 1);
  assert.equal(ctx.SK.skin, "B_Alb");
});

test("Copy parts to all skins gives every skin the same parts, as separate copies, in one step", async () => {
  const ctx = fresh();
  assert.equal(ctx.skCopyAll(), false);
  ctx.SK.parts.push(part({ to: "#123456" }), part({ to: "#654321", empty: true }));
  ctx.skRelease();
  const before = ctx.SK.hist.length;
  assert.equal(ctx.skCopyAll(), true);
  assert.equal(ctx.SK.hist.length, before + 1);
  assert.equal(ctx.skUsed().join(","), "X_Alb,Y_Alb,Z_Alb");
  for (const n of ["Y_Alb", "Z_Alb"]) {
    assert.equal(ctx.SK.store[n].map(p => p.to).join(","), "#123456,#654321");
    assert.equal(ctx.SK.store[n].some(p => p.empty), false);
    assert.notEqual(ctx.SK.store[n][0], ctx.SK.parts[0]);
  }
  ctx.SK.store.Y_Alb[0].to = "#ffffff";
  assert.equal(tos(ctx), "#123456,#654321");
  await ctx.skUndo();
  assert.equal(ctx.skUsed().join(","), "X_Alb");
});

test("Ctrl+Z and Ctrl+Y undo and redo, but not while a text box has the cursor or the card is hidden", async () => {
  const ctx = fresh();
  ctx.SK.parts.push(part({ to: "#111111" }));
  ctx.skRelease();
  const ev = (key, target, more) => ({ ctrlKey: true, key, target, preventDefault() { this.stopped = true; }, ...(more || {}) });
  const typed = ev("z", { tagName: "INPUT", type: "text" });
  assert.equal(ctx.skKeyDown(typed), false);
  assert.equal(typed.stopped, undefined);
  assert.equal(ctx.skKeyDown(ev("z", { tagName: "INPUT", type: "number" })), false);
  assert.equal(ctx.skKeyDown(ev("z", { tagName: "TEXTAREA" })), false);
  assert.equal(ctx.skKeyDown({ key: "z", target: { tagName: "BODY" } }), false);
  assert.equal(tos(ctx), "#111111");
  const slider = ev("z", { tagName: "INPUT", type: "range" });
  assert.equal(ctx.skKeyDown(slider), true);
  assert.equal(slider.stopped, true);
  await tickOf();
  assert.equal(tos(ctx), "");
  assert.equal(ctx.skKeyDown(ev("y", { tagName: "BODY" })), true);
  await tickOf();
  assert.equal(tos(ctx), "#111111");
  await ctx.skUndo();
  assert.equal(ctx.skKeyDown(ev("Z", { tagName: "BODY" }, { shiftKey: true })), true);
  await tickOf();
  assert.equal(tos(ctx), "#111111");
  ctx.skById = id => (id === "sk-card" ? { offsetParent: null } : null);
  assert.equal(ctx.skKeyDown(ev("z", { tagName: "BODY" })), false);
  assert.equal(tos(ctx), "#111111");
});

test("changing the enemy with unsaved parts asks on the page first, and with none changes at once", async () => {
  const ctx = fresh();
  const picked = [];
  ctx.skPickKind = async k => {
    picked.push(k);
    return true;
  };
  await ctx.skRequestKind("Enemy_B");
  assert.deepEqual(picked, ["Enemy_B"]);
  ctx.SK.parts.push(part());
  ctx.skRelease();
  assert.equal(ctx.skDirty(), true);
  await ctx.skRequestKind("Enemy_C");
  assert.deepEqual(picked, ["Enemy_B"]);
  assert.equal(typeof ctx.SK.ask, "function");
  ctx.skAskDone(false);
  assert.equal(ctx.SK.ask, null);
  assert.deepEqual(picked, ["Enemy_B"]);
  await ctx.skRequestKind("Enemy_C");
  await ctx.skAskDone(true);
  assert.deepEqual(picked, ["Enemy_B", "Enemy_C"]);
  const src = fs.readFileSync(skinPath, "utf8");
  for (const bad of ["confirm(", "alert(", "prompt("]) assert.equal(src.includes(bad), false, bad);
});

function linkCtx() {
  const spawnList = [];
  const ctx = fresh({ window: { RecolorStudio: { pickKind: k => spawnList.push(k) } } });
  const picked = [];
  ctx.skPickKind = async k => {
    picked.push(k);
    ctx.SK.kind = k;
    return true;
  };
  ctx.SK.kinds = [{ kind: "Enemy_X" }, { kind: "Enemy_B" }];
  return { ctx, picked, spawnList };
}

test("bug: the Skin card takes the enemy that was spawned or picked in the game, and asks before it drops unsaved parts", async () => {
  const { ctx, picked } = linkCtx();
  await ctx.skFollow("Enemy_B");
  assert.deepEqual(picked, ["Enemy_B"]);
  await ctx.skFollow("Enemy_B");
  await ctx.skFollow("Npc_Navi");
  assert.deepEqual(picked, ["Enemy_B"]);
  ctx.SK.parts.push(part());
  ctx.skRelease();
  await ctx.skFollow("Enemy_X");
  assert.deepEqual(picked, ["Enemy_B"]);
  await ctx.skAskDone(true);
  assert.deepEqual(picked, ["Enemy_B", "Enemy_X"]);
});

test("feat: choosing an enemy in the Skin card, or loading its saved recolour, chooses it in the spawn list too", async () => {
  const { ctx, spawnList } = linkCtx();
  await ctx.skRequestKind("Enemy_B");
  assert.deepEqual(spawnList, ["Enemy_B"]);
  await ctx.skLoadRecipe({ name: "n", enemy: "Enemy_X", skins: {} });
  assert.deepEqual(spawnList, ["Enemy_B", "Enemy_X"]);
});

test("bug: the Skin card opens on the enemy spawned before its list had loaded, else on the Like Like, and tells the spawn list", async () => {
  for (const [spawned, want] of [["Enemy_B", "Enemy_B"], ["", "Enemy_LikeLike"], ["Npc_Navi", "Enemy_LikeLike"]]) {
    const { ctx, picked, spawnList } = linkCtx();
    ctx.SK.kind = "";
    ctx.SK.kinds = [];
    if (spawned) await ctx.skFollow(spawned);
    assert.deepEqual(picked, []);
    ctx.skRenderKinds = () => ctx.SK.kinds;
    ctx.skJson = async () => ({ enemies: [{ kind: "Enemy_X" }, { kind: "Enemy_LikeLike" }, { kind: "Enemy_B" }] });
    await ctx.skLoadKinds();
    assert.deepEqual(picked, [want]);
    assert.deepEqual(spawnList, [want]);
  }
});

test("bug: Cancel on the question puts the spawn list back on the Skin card's enemy", () => {
  const click = {};
  const spawnList = [];
  loadSkin({
    document: { getElementById: id => (id === "sk-ask-no" ? { addEventListener: (_e, fn) => { click.no = fn; } } : null), addEventListener() {} },
    window: { RecolorStudio: { pickKind: k => spawnList.push(k) } }
  }).SK.kind = "Enemy_X";
  spawnList.length = 0;
  click.no();
  assert.deepEqual(spawnList, ["Enemy_X"]);
});

function recipesCtx(handler) {
  const posts = [];
  const ctx = fresh({
    fetch: async (url, opt) => {
      if (url === "/api/skin/recipes") {
        const body = opt.method === "POST" ? JSON.parse(opt.body) : null;
        if (body) posts.push(body);
        return handler(body);
      }
      if (url.startsWith("/api/skins?")) return ok({ skins: [{ name: "W_Alb", w: 4, h: 4 }, { name: "Y_Alb", w: 4, h: 4 }] });
      return png();
    }
  });
  const ui = { "sk-name": { value: "Mine" }, "sk-saved": { value: "Old" } };
  ctx.skById = id => ui[id] || null;
  ctx.skRenderSaved = () => {};
  return { ctx, posts, ui };
}

test("without --longshot-mod the page says saving is off and sends nothing", async () => {
  const { ctx, posts, ui } = recipesCtx(async () => ({ ok: false, status: 404, json: async () => ({ error: "requires --longshot-mod" }) }));
  ui["sk-saved-msg"] = { textContent: "", className: "" };
  assert.equal(await ctx.skLoadRecipes(), false);
  assert.equal(ctx.SK.saving, false);
  assert.equal(ui["sk-saved-msg"].textContent, "Saving is off: DevTools was started without --longshot-mod.");
  ctx.SK.parts.push(part());
  assert.equal(await ctx.skSave(true, false), false);
  assert.equal(posts.length, 0);
});

test("Save as sends every skin with parts, asks before replacing a twin, and Save replaces the loaded name", async () => {
  let answer = { ok: false, status: 409, json: async () => ({ error: "A recolour named \"Mine\" is already saved." }) };
  const { ctx, posts, ui } = recipesCtx(async () => answer);
  ctx.SK.saving = true;
  ctx.SK.parts.push(part({ to: "#123456" }));
  ctx.skRelease();
  ctx.skCopyAll();
  assert.equal(await ctx.skSave(true, false), false);
  assert.equal(posts.length, 1);
  assert.equal(posts[0].op, "save");
  assert.equal(posts[0].replace, false);
  assert.equal(posts[0].recipe.name, "Mine");
  assert.equal(posts[0].recipe.enemy, "Enemy_X");
  assert.equal(Object.keys(posts[0].recipe.skins).join(","), "X_Alb,Y_Alb,Z_Alb");
  assert.equal(posts[0].recipe.skins.Y_Alb[0].rgb, "#aa2828");
  assert.equal(typeof ctx.SK.ask, "function");
  assert.equal(ctx.skDirty(), true);
  answer = ok({ recipes: [{ name: "Mine", enemy: "Enemy_X" }] });
  await ctx.skAskDone(true);
  assert.equal(posts.length, 2);
  assert.equal(posts[1].replace, true);
  assert.equal(ctx.SK.name, "Mine");
  assert.equal(ctx.skDirty(), false);
  ui["sk-name"].value = "Other";
  ctx.SK.parts[0].to = "#abcdef";
  ctx.skRelease();
  assert.equal(ctx.skDirty(), true);
  assert.equal(await ctx.skSave(false, false), true);
  assert.equal(posts[2].replace, true);
  assert.equal(posts[2].recipe.name, "Mine");
  assert.equal(ctx.skDirty(), false);
  ctx.SK.parts = [];
  ctx.SK.store = {};
  assert.equal(await ctx.skSave(false, false), false);
  assert.equal(posts.length, 3);
});

test("Remove asks once on the page and then sends remove", async () => {
  const { ctx, posts } = recipesCtx(async () => ok({ recipes: [] }));
  ctx.SK.saving = true;
  ctx.SK.recipes = [{ name: "Old", enemy: "Enemy_X" }];
  ctx.skRemoveClick();
  assert.equal(posts.length, 0);
  assert.equal(typeof ctx.SK.ask, "function");
  await ctx.skAskDone(true);
  assert.deepEqual(JSON.parse(JSON.stringify(posts)), [{ op: "remove", name: "Old" }]);
  assert.equal(ctx.SK.recipes.length, 0);
});

test("Load picks the enemy and all its parts, leaves out a skin the game lacks, and is one undo step", async () => {
  const { ctx } = recipesCtx(async () => ok({ recipes: [] }));
  ctx.SK.kinds = [{ kind: "Enemy_X" }, { kind: "Enemy_W" }];
  const saved = { name: "R", enemy: "Enemy_W", skins: {
    Y_Alb: [{ to: "#00ff00", pick: "hue", light: [0.1, 0.9], mid: 120, span: 20 }, { to: "#ff0000", pick: "grey", light: [0, 1], rgb: "#808080" }],
    Q_Alb: [{ to: "#0000ff", pick: "grey", light: [0, 1] }]
  } };
  const said = [];
  ctx.skStatus = (t, c) => said.push([t, c]);
  assert.equal(await ctx.skLoadRecipe(saved), true);
  assert.equal(ctx.SK.kind, "Enemy_W");
  assert.equal(ctx.SK.skin, "Y_Alb");
  assert.equal(ctx.SK.name, "R");
  assert.equal(tos(ctx), "#00ff00,#ff0000");
  assert.match(ctx.SK.parts[0].rgb, /^#[0-9a-f]{6}$/);
  assert.equal(ctx.SK.parts[1].rgb, "#808080");
  assert.equal(ctx.SK.parts[0].span, 20);
  assert.equal(ctx.skDirty(), false);
  assert.equal(ctx.SK.hist.length, 2);
  assert.match(said[said.length - 1][0], /no skin Q_Alb/);
  await ctx.skUndo();
  assert.equal(ctx.skUsed().length, 0);
  assert.equal(await ctx.skLoadRecipe({ name: "N", enemy: "Enemy_Nope", skins: {} }), false);
});

test("Show in game sends every skin that has parts, one request at a time, and a skin emptied is sent once more", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }, { name: "Z_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })], Z_Alb: [] };
  ctx.skLiveTick(true);
  assert.equal(sent.length, 1);
  assert.equal(sent[0].skin, "X_Alb");
  await tickOf();
  assert.equal(sent.length, 1);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  assert.equal(sent.length, 2);
  assert.equal(sent[1].skin, "Y_Alb");
  assert.equal(sent[1].parts[0].to, "#010101");
  gates[1].go(ok({ ready: true, text: "b" }));
  await tickOf();
  assert.equal(sent.length, 2);
  ctx.SK.store.Y_Alb = [];
  const again = ctx.skLiveSend();
  gates[2].go(ok({ ready: true, text: "c" }));
  await again;
  assert.deepEqual(sent.slice(2).map(s => [s.skin, s.parts.length]), [["Y_Alb", 0]]);
  await ctx.skLiveSend();
  assert.equal(sent.length, 3);
});

test("unticking and ticking again sends unchanged skins again, and a skin emptied since is sent with no parts", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })] };
  const run = ctx.skLiveTick(true);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  gates[1].go(ok({ ready: true, text: "b" }));
  await run;
  assert.equal(sent.length, 2);
  await ctx.skLiveTick(false);
  ctx.SK.store.Y_Alb = [];
  const again = ctx.skLiveTick(true);
  gates[2].go(ok({ ready: true, text: "c" }));
  await tickOf();
  gates[3].go(ok({ ready: true, text: "d" }));
  await again;
  assert.deepEqual(sent.slice(2).map(s => [s.skin, s.parts.length]), [["X_Alb", 1], ["Y_Alb", 0]]);
});

test("after a failed show the next send has all skins", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.skLiveSay = () => {};
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })] };
  const run = ctx.skLiveTick(true);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  gates[1].go({ ok: false, status: 500, json: async () => ({ error: "gone" }) });
  assert.equal(await run, false);
  ctx.SK.parts[0].to = "#333333";
  const next = ctx.skLiveSend();
  gates[2].go(ok({ ready: true, text: "c" }));
  await tickOf();
  gates[3].go(ok({ ready: true, text: "d" }));
  await next;
  assert.deepEqual(sent.slice(2).map(s => s.skin), ["X_Alb", "Y_Alb"]);
});

test("Put back waits for a show under way, sends clear last, and nothing follows it", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })] };
  ctx.skLiveTick(true);
  assert.equal(sent.length, 1);
  const back = ctx.skPutBack();
  await tickOf();
  assert.equal(sent.length, 1);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  assert.deepEqual(sent.map(s => s.op), ["show", "clear"]);
  gates[1].go(ok({ ready: true, text: "cleared" }));
  assert.equal(await back, true);
  await tickOf();
  ctx.skRelease();
  await tickOf();
  assert.deepEqual(sent.map(s => s.op), ["show", "clear"]);
  assert.equal(Object.keys(ctx.SK.liveSent).length, 0);
});

test("a refused clear shows the server's sentence and keeps the record, so a second Put back works", async () => {
  const { ctx, sent, gates } = liveCtx();
  const said = [];
  ctx.skLiveSay = (t, c) => said.push([t, c]);
  ctx.skLiveTick(true);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  assert.deepEqual(Object.keys(ctx.SK.liveSent), ["X_Alb"]);
  const first = ctx.skPutBack();
  await tickOf();
  gates[1].go({ ok: false, status: 409, json: async () => ({ error: "Not now." }) });
  assert.equal(await first, false);
  assert.equal(said[said.length - 1][0], "Not now.");
  assert.deepEqual(Object.keys(ctx.SK.liveSent), ["X_Alb"]);
  const second = ctx.skPutBack();
  await tickOf();
  gates[2].go(ok({ ready: true, text: "cleared" }));
  assert.equal(await second, true);
  assert.deepEqual(sent.map(s => s.op), ["show", "clear", "clear"]);
  assert.equal(Object.keys(ctx.SK.liveSent).length, 0);
});

test("Show in game sends only the skins whose parts changed since they were sent", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })] };
  ctx.skLiveTick(true);
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  gates[1].go(ok({ ready: true, text: "b" }));
  await tickOf();
  assert.equal(sent.length, 2);
  ctx.SK.parts[0].to = "#222222";
  const next = ctx.skLiveSend();
  gates[2].go(ok({ ready: true, text: "c" }));
  await next;
  assert.deepEqual(sent.slice(2).map(s => s.skin), ["X_Alb"]);
  await ctx.skLiveSend();
  assert.equal(sent.length, 3);
});

test("the Show in game loop ends when the enemy changes and sends nothing of the old enemy", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }];
  ctx.SK.store = { Y_Alb: [part({ to: "#010101" })] };
  ctx.skLiveTick(true);
  assert.equal(sent.length, 1);
  ctx.SK.kind = "Enemy_Other";
  ctx.SK.store = {};
  ctx.SK.liveSent = {};
  gates[0].go(ok({ ready: true, text: "a" }));
  await tickOf();
  await tickOf();
  assert.equal(sent.length, 1);
  assert.equal(sent.some(s => s.skin === "Y_Alb"), false);
});

test("Load says how many parts over 8 were left out and that saving again drops them", async () => {
  const { ctx } = recipesCtx(async () => ok({ recipes: [] }));
  ctx.SK.kinds = [{ kind: "Enemy_W" }];
  const many = [];
  for (let i = 0; i < 11; i++) many.push({ to: "#00ff00", pick: "grey", light: [0, 1], rgb: "#808080" });
  const said = [];
  ctx.skStatus = (t, c) => said.push([t, c]);
  assert.equal(await ctx.skLoadRecipe({ name: "R", enemy: "Enemy_W", skins: { Y_Alb: many } }), true);
  assert.equal(ctx.SK.parts.length, 8);
  assert.match(said[said.length - 1][0], /3 parts over 8 were left out; saving again drops them/);
  assert.equal(said[said.length - 1][1], "bad");
});

function fakeEl(tag) {
  return {
    tag,
    children: [],
    on: {},
    dataset: {},
    style: {},
    addEventListener(t, f) { (this.on[t] = this.on[t] || []).push(f); },
    appendChild(c) { this.children.push(c); return c; },
    fire(t, ev) { for (const f of this.on[t] || []) f({ target: this, currentTarget: this, ...(ev || {}) }); }
  };
}

function walk(el, out) {
  const all = out || [];
  all.push(el);
  for (const c of el.children || []) walk(c, all);
  return all;
}

function clock() {
  const q = [];
  return {
    q,
    setTimeout: (f, ms) => { q.push({ f, ms, live: true }); return q.length; },
    clearTimeout: id => { if (q[id - 1]) q[id - 1].live = false; },
    run(ms) {
      for (const t of q.slice()) {
        if (t.live && t.ms === ms) {
          t.live = false;
          t.f();
        }
      }
    }
  };
}

function lookCtx(ids) {
  const t = clock();
  const picks = [];
  const gates = [];
  const ctx = loadSkin({
    setTimeout: t.setTimeout,
    clearTimeout: t.clearTimeout,
    document: { createElement: fakeEl, getElementById: id => (ids || {})[id] || null },
    fetch: (url, opt) => {
      if (url !== "/api/skin/pick") return Promise.resolve(png());
      picks.push(JSON.parse(opt.body));
      const g = later();
      gates.push(g);
      return g.p;
    }
  });
  const pics = ready(ctx);
  return { ctx, t, picks, gates, pics };
}

const over = (x, y) => ({ clientX: x, clientY: y, currentTarget: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }) } });
const befores = pics => pics.filter(p => p[0] === "sk-before").map(p => p[1]);

test("feat: a picked part has no new colour, says Choose a colour, and the After picture is asked without it until one is chosen", async () => {
  const paints = [];
  const ctx = loadSkin({
    document: { createElement: fakeEl, getElementById: () => null },
    fetch: async (url, opt) => {
      if (url.startsWith("/api/skin/pixel")) return ok({ rgb: "#aa2828", hue: 0, pick: "hue" });
      paints.push(JSON.parse(opt.body));
      return png();
    }
  });
  ready(ctx);
  ctx.SK.parts = [];
  assert.equal(await ctx.skClick(over(50, 50)), true);
  assert.equal(ctx.SK.parts[0].to, null);
  assert.equal(paints.length, 1);
  assert.equal("to" in paints[0].parts[0], false);
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  const els = walk(card);
  const col = els.find(e => e.type === "color");
  const ask = els.find(e => e.textContent === "Choose a colour");
  assert.equal(col.value, "#aa2828");
  assert.equal(ask.hidden, false);
  col.value = "#123456";
  col.fire("input");
  assert.equal(ctx.SK.parts[0].to, "#123456");
  assert.equal(ask.hidden, true);
  await tickOf();
  assert.equal(paints[paints.length - 1].parts[0].to, "#123456");
});

test("feat: a part with no colour keeps its place in the list and is not sent to the game", async () => {
  const { ctx, sent, gates } = liveCtx();
  ctx.SK.parts = [part({ to: null }), part({ to: "#00ff00" })];
  const bodies = JSON.parse(JSON.stringify(ctx.skBodies()));
  assert.equal("to" in bodies[0], false);
  assert.equal(bodies[1].to, "#00ff00");
  ctx.skLiveTick(true);
  assert.equal(sent.length, 1);
  assert.deepEqual(sent[0].parts.map(p => p.to), ["#00ff00"]);
  gates[0].go(ok({ ready: true, text: "a" }));
});

test("feat: Save, Copy recipe and Copy Rust refuse while a part has no colour, naming the skin and the part", async () => {
  const wrote = [];
  const { ctx, posts } = recipesCtx(async () => ok({ recipes: [] }));
  ctx.SK.saving = true;
  ctx.SK.parts = [part()];
  ctx.SK.store = { Y_Alb: [part(), part({ to: null })] };
  const said = [];
  const saidSaved = [];
  ctx.skStatus = t => said.push(t);
  ctx.skSayRecipes = t => saidSaved.push(t);
  ctx.navigator = { clipboard: { writeText: async t => { wrote.push(t); } } };
  assert.equal(await ctx.skCopy(ctx.skRecipe(), "recipe"), false);
  assert.equal(await ctx.skCopy(ctx.skRust(), "Rust lines"), false);
  assert.equal(await ctx.skSave(true, false), false);
  assert.equal(wrote.length, 0);
  assert.equal(posts.length, 0);
  assert.equal(said[0], "Part 2 of Y_Alb has no new colour yet. Choose one, or remove the part.");
  assert.equal(said[1], said[0]);
  assert.equal(saidSaved[0], said[0]);
});

test("feat: undo, redo and the unsaved check treat no colour as a value", async () => {
  const ctx = fresh();
  ctx.SK.parts.push(part({ to: null }));
  ctx.skRelease();
  assert.equal(ctx.SK.hist.length, 2);
  assert.equal(ctx.skDirty(), true);
  ctx.SK.parts[0].to = "#123456";
  ctx.skRelease();
  assert.equal(ctx.SK.hist.length, 3);
  await ctx.skUndo();
  assert.equal(ctx.SK.parts[0].to, null);
  await ctx.skRedo();
  assert.equal(ctx.SK.parts[0].to, "#123456");
});

test("feat: an old recipe loads unchanged", () => {
  const ctx = loadSkin();
  const old = [
    { to: "#5a7a3c", pick: "hue", light: [0.1, 0.9], mid: 24, span: 15, rgb: "#aa2828" },
    { to: "#00ff00", pick: "grey", light: [0, 1], rgb: "#808080" }
  ];
  const back = old.map(b => JSON.parse(JSON.stringify(ctx.skSaved(ctx.skFromBody(b)))));
  assert.deepEqual(back, old);
});

test("feat: while a picture loads both boxes say Loading, after 1.5 s they add the restart note, and an error leaves no Loading", async () => {
  const waits = { "sk-before-wait": { hidden: true, textContent: "" }, "sk-after-wait": { hidden: true, textContent: "" } };
  const t = clock();
  const ctx = loadSkin({ setTimeout: t.setTimeout, clearTimeout: t.clearTimeout });
  ctx.skById = id => waits[id] || null;
  ctx.skSetPic = () => {};
  const g1 = later();
  ctx.skLoadPic = () => g1.p;
  const run = ctx.skPick("X_Alb");
  for (const w of Object.values(waits)) assert.deepEqual([w.hidden, w.textContent], [false, "Loading"]);
  t.run(1500);
  for (const w of Object.values(waits)) assert.equal(w.textContent, "Loading. The first load after a restart takes about 10 seconds.");
  g1.go("data:image/png;base64,AA");
  await run;
  for (const w of Object.values(waits)) assert.equal(w.hidden, true);
  const g2 = later();
  ctx.skLoadPic = () => g2.p;
  const bad = ctx.skPick("Y_Alb");
  assert.equal(waits["sk-before-wait"].hidden, false);
  g2.go(Promise.reject(new Error("no such skin")));
  await bad;
  t.run(1500);
  for (const w of Object.values(waits)) assert.equal(w.hidden, true);
});

test("feat: a rest on the Before picture asks the pick once with the place and the starting Reach, and the newest place wins", async () => {
  const { ctx, t, picks, gates, pics } = lookCtx();
  ctx.skHover(over(10, 20));
  assert.equal(picks.length, 0);
  t.run(120);
  assert.equal(picks.length, 1);
  assert.deepEqual(JSON.parse(JSON.stringify(picks[0])), { skin: "X_Alb", parts: JSON.parse(JSON.stringify(ctx.skBodies())), at: [0.1, 0.2], reach: 15 });
  ctx.skHover(over(30, 30));
  t.run(120);
  ctx.skHover(over(40, 50));
  t.run(120);
  assert.equal(picks.length, 1);
  gates[0].go(png({ png: "OLD" }));
  await tickOf();
  assert.equal(picks.length, 2);
  assert.deepEqual(picks[1].at, [0.4, 0.5]);
  gates[1].go(png({ png: "NEW" }));
  await tickOf();
  assert.deepEqual(befores(pics), ["data:image/png;base64,NEW"]);
});

test("feat: with 8 parts a rest on the Before picture sends nothing", () => {
  const { ctx, t, picks } = lookCtx();
  while (ctx.SK.parts.length < 8) ctx.SK.parts.push(part());
  ctx.skHover(over(10, 20));
  t.run(120);
  assert.equal(picks.length, 0);
});

test("feat: leaving the picture, a click, another skin or a changed part count bring the plain picture back and drop the late answer", async () => {
  for (const leave of ["leave", "click", "skin", "parts"]) {
    const { ctx, t, picks, gates, pics } = lookCtx();
    ctx.skPaint = async () => true;
    ctx.skJson = async (url, body) => {
      if (url === "/api/skin/pick") {
        picks.push(body);
        const g = later();
        gates.push(g);
        return g.p.then(r => r.json());
      }
      return { rgb: "#aa2828", hue: 0, pick: "hue" };
    };
    ctx.skHover(over(10, 20));
    t.run(120);
    assert.equal(picks.length, 1, leave);
    if (leave === "leave") ctx.skPlain();
    if (leave === "click") await ctx.skClick(over(10, 20));
    if (leave === "skin") {
      ctx.skClearPics();
      assert.equal(ctx.SK.look, null);
      ctx.SK.beforeUrl = "data:other";
      ctx.skShowLook({ at: [0.1, 0.2], reach: 15 });
    }
    if (leave === "parts") ctx.SK.parts.push(part());
    gates[0].go(png({ png: "LATE" }));
    await tickOf();
    await tickOf();
    assert.equal(befores(pics).includes("data:image/png;base64,LATE"), false, leave);
    if (leave === "leave" || leave === "click") assert.equal(ctx.SK.look, null, leave);
    if (leave === "leave" || leave === "click") assert.equal(befores(pics)[0], "blob:before", leave);
  }
});

test("feat: a part's card shows what the part takes while the mouse is on it or a slider is dragged, and the plain picture returns on leave or release", async () => {
  const { ctx, picks, gates, pics } = lookCtx();
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  const reach = walk(card).find(e => e.type === "range");
  card.fire("mouseenter");
  assert.deepEqual(JSON.parse(JSON.stringify(picks[0])).part, 0);
  gates[0].go(png({ png: "PART" }));
  await tickOf();
  assert.deepEqual(befores(pics), ["data:image/png;base64,PART"]);
  card.fire("mouseleave");
  assert.equal(befores(pics)[1], "blob:before");
  card.fire("input", { target: reach });
  assert.equal(picks.length, 2);
  assert.equal(picks[1].part, 0);
  card.fire("mouseleave");
  assert.equal(befores(pics).length, 2);
  assert.equal(JSON.stringify(ctx.SK.look), "{\"part\":0}");
  card.fire("change", { target: reach });
  assert.equal(ctx.SK.look, null);
  assert.equal(befores(pics)[2], "blob:before");
  gates[1].go(png({ png: "LATE" }));
  await tickOf();
  assert.equal(befores(pics).length, 3);
  card.fire("mouseenter");
  card.fire("input", { target: reach });
  card.fire("change", { target: reach });
  assert.equal(JSON.stringify(ctx.SK.look), "{\"part\":0}");
  ctx.skRenderParts();
  assert.equal(ctx.SK.look, null);
});

test("feat: a refused pick shows the server's sentence and keeps the plain picture", async () => {
  const { ctx, t, gates, pics } = lookCtx();
  const said = [];
  ctx.skStatus = (s, c) => said.push([s, c]);
  ctx.skHover(over(10, 20));
  t.run(120);
  gates[0].go({ ok: false, status: 400, json: async () => ({ error: "part 3 does not exist" }) });
  await tickOf();
  assert.deepEqual(said.map(s => s.join("|")), ["part 3 does not exist|bad"]);
  assert.deepEqual(befores(pics), []);
});

test("feat: the enemy's skin list shows Loading too, and a failed or empty list leaves no Loading", async () => {
  const waits = { "sk-before-wait": { hidden: true, textContent: "" } };
  const gates = {};
  const ctx = loadSkin({
    fetch: url => {
      gates[url] = later();
      return gates[url].p;
    }
  });
  ctx.skById = id => waits[id] || null;
  ctx.skSetPic = () => {};
  for (const [kind, answer] of [["Enemy_A", ok({ skins: [] })], ["Enemy_B", { ok: false, status: 500, json: async () => ({ error: "no" }) }]]) {
    const run = ctx.skPickKind(kind);
    assert.equal(waits["sk-before-wait"].hidden, false, kind);
    gates["/api/skins?kind=" + kind].go(answer);
    await run;
    assert.equal(waits["sk-before-wait"].hidden, true, kind);
  }
  ctx.skPickKind("Enemy_C");
  ctx.skPickKind("");
  assert.equal(waits["sk-before-wait"].hidden, true);
});

function dragCtx() {
  const l = lookCtx();
  const doc = fakeEl("document");
  Object.assign(l.ctx.document, { on: doc.on, addEventListener: doc.addEventListener, fire: doc.fire });
  l.ctx.skFirstShown = () => {};
  l.ctx.skInit();
  l.ctx.SK.parts.push(part());
  const cards = [0, 1].map(i => l.ctx.skPartCard(l.ctx.SK.parts[i], i));
  return { ...l, doc: l.ctx.document, cards };
}

test("bug: a slider let go where it started, on the card or off it, or a cancelled pointer, brings the plain picture back and the next card is not stuck", () => {
  for (const end of ["pointerup", "pointercancel"]) {
    for (const where of ["on", "off"]) {
      const { ctx, doc, cards, pics } = dragCtx();
      const reach = walk(cards[0]).find(e => e.type === "range");
      const say = end + " " + where;
      cards[0].fire("mouseenter");
      cards[0].fire("input", { target: reach });
      if (where === "off") cards[0].fire("mouseleave");
      doc.fire(end);
      if (where === "on") {
        assert.equal(JSON.stringify(ctx.SK.look), "{\"part\":0}", say);
        cards[0].fire("mouseleave");
      }
      assert.equal(ctx.SK.look, null, say);
      assert.equal(befores(pics).at(-1), "blob:before", say);
      cards[1].fire("mouseenter");
      cards[1].fire("mouseleave");
      assert.equal(ctx.SK.look, null, say);
    }
  }
});

test("bug: a number box typed in and left without a change brings the plain picture back", () => {
  const { ctx, cards, pics } = dragCtx();
  const nb = walk(cards[0]).find(e => e.type === "number");
  cards[0].fire("mouseenter");
  cards[0].fire("input", { target: nb });
  cards[0].fire("mouseleave");
  assert.equal(JSON.stringify(ctx.SK.look), "{\"part\":0}");
  cards[0].fire("focusout", { target: nb });
  assert.equal(ctx.SK.look, null);
  assert.equal(befores(pics).at(-1), "blob:before");
});

test("bug: a pick answer that lands while a click waits for its pixel is taken down once the part is added", async () => {
  const { ctx, t, picks, gates, pics } = lookCtx();
  ctx.skPaint = async () => true;
  const px = later();
  ctx.skJson = async (url, body) => {
    if (url !== "/api/skin/pick") return px.p;
    picks.push(body);
    const g = later();
    gates.push(g);
    return g.p.then(r => r.json());
  };
  const click = ctx.skClick(over(10, 20));
  ctx.skHover(over(30, 30));
  t.run(120);
  assert.equal(picks.length, 1);
  gates[0].go(png({ png: "BETWEEN" }));
  await tickOf();
  await tickOf();
  assert.equal(befores(pics).at(-1), "data:image/png;base64,BETWEEN");
  px.go({ rgb: "#aa2828", hue: 0, pick: "hue" });
  assert.equal(await click, true);
  assert.equal(ctx.SK.parts.length, 2);
  assert.equal(ctx.SK.look, null);
  assert.equal(befores(pics).at(-1), "blob:before");
});

test("bug: while the enemy list loads both boxes say Loading, the first skin carries it on with one timer, and a failed or empty list leaves no Loading", async () => {
  for (const answer of ["ok", "fail", "empty"]) {
    const waits = { "sk-before-wait": { hidden: true, textContent: "" }, "sk-after-wait": { hidden: true, textContent: "" }, "sk-enemy": fakeEl("select") };
    const t = clock();
    const gates = {};
    const ctx = loadSkin({ setTimeout: t.setTimeout, clearTimeout: t.clearTimeout, document: { createElement: fakeEl } });
    ctx.skById = id => waits[id] || null;
    ctx.skSetPic = () => {};
    ctx.skJson = url => {
      gates[url] = later();
      return gates[url].p;
    };
    const pic = later();
    ctx.skLoadPic = () => pic.p;
    const run = ctx.skLoadKinds();
    for (const id of ["sk-before-wait", "sk-after-wait"]) assert.deepEqual([waits[id].hidden, waits[id].textContent], [false, "Loading"], answer);
    const list = gates["/api/skins/enemies"];
    if (answer === "fail") list.go(Promise.reject(new Error("no")));
    else list.go({ enemies: answer === "empty" ? [] : [{ kind: "Enemy_LikeLike" }] });
    if (answer !== "ok") {
      assert.equal(await run, false, answer);
      assert.equal(waits["sk-before-wait"].hidden, true, answer);
      continue;
    }
    await tickOf();
    gates["/api/skins?kind=Enemy_LikeLike"].go({ skins: [{ name: "A_Alb", w: 4, h: 4 }] });
    await tickOf();
    assert.equal(waits["sk-before-wait"].hidden, false);
    assert.equal(t.q.filter(x => x.ms === 1500).length, 1);
    t.run(1500);
    assert.equal(waits["sk-after-wait"].textContent, "Loading. The first load after a restart takes about 10 seconds.");
    pic.go("data:image/png;base64,AA");
    assert.equal(await run, true);
    assert.equal(waits["sk-before-wait"].hidden, true);
  }
});

test("bug: a picture box with no picture hides the broken-image icon and alt text and keeps its size and frame", () => {
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.ok(html.includes(".sk-pic img:not([src]) { visibility: hidden; }"));
  assert.ok(html.includes('<img id="sk-before" alt="') && html.includes('<img id="sk-after" alt="'));
  const box = html.match(/\.sk-box \{[^}]*\}/)[0];
  for (const k of ["background:", "border:"]) assert.ok(box.includes(k), k);
});

function areaCtx(extra) {
  const sent = [];
  const img = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 100, height: 100 }) };
  const els = { "sk-before": img, "sk-area": { hidden: true, style: {} }, "sk-draw": { hidden: true } };
  const ctx = fresh({
    document: { createElement: fakeEl, getElementById: id => els[id] || null },
    fetch: async (url, opt) => {
      sent.push([url, opt && opt.body ? JSON.parse(opt.body) : null]);
      if (url.startsWith("/api/skin/pixel")) return ok({ rgb: "#112233", hue: 200, pick: "hue" });
      return png();
    },
    ...(extra || {})
  });
  ctx.SK.parts.push(part());
  ctx.skHistReset();
  const ptr = (type, x, y, target) => ({ type, clientX: x, clientY: y, target: target || img, pointerId: 1, button: 0 });
  const drag = (pts, target) => {
    ctx.skDown(ptr("pointerdown", pts[0][0], pts[0][1], target));
    for (const q of pts.slice(1)) ctx.skMove(ptr("pointermove", q[0], q[1]));
    const end = pts[pts.length - 1];
    return ctx.skUp(ptr("pointerup", end[0], end[1]));
  };
  const paints = () => sent.filter(s => s[0] === "/api/skin/paint").map(s => s[1]);
  const area = () => JSON.stringify(ctx.SK.parts[0].area || null);
  return { ctx, sent, els, ptr, drag, paints, area, box: { dataset: { h: "move" } }, handle: h => ({ dataset: { h } }) };
}

const buttonOf = (card, text) => walk(card).find(e => e.tag === "button" && e.textContent === text);

test("feat: Draw area arms the part, a drag draws its box, the small paint follows the drag, and the release is one step with a full paint", async () => {
  const { ctx, els, drag, paints, area } = areaCtx();
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  assert.equal(buttonOf(card, "Whole skin").hidden, true);
  buttonOf(card, "Draw area").fire("click");
  assert.equal(ctx.SK.arm, 0);
  assert.equal(els["sk-draw"].hidden, false);
  assert.equal(buttonOf(ctx.skPartCard(ctx.SK.parts[0], 0), "Drawing area").className, "sk-on");
  ctx.SK.parts.push(part({ area: [0.8, 0.8, 0.9, 0.9] }));
  ctx.skPartCard(ctx.SK.parts[1], 1).fire("mouseenter");
  drag([[10, 20], [30, 40], [60, 70]]);
  await tickOf();
  await tickOf();
  assert.equal(area(), "[0.1,0.2,0.6,0.7]");
  assert.equal(ctx.SK.arm, -1);
  assert.equal(els["sk-draw"].hidden, true);
  assert.equal(els["sk-area"].hidden, false);
  assert.deepEqual([els["sk-area"].style.left, els["sk-area"].style.top, els["sk-area"].style.width], ["10%", "20%", "50%"]);
  assert.equal(ctx.SK.hist.length, 2);
  const p = paints();
  assert.equal(p[0].full, false);
  assert.equal(JSON.stringify(p[0].parts[0].area), "[0.1,0.2,0.3,0.4]");
  assert.equal(p[p.length - 1].full, true);
  assert.equal(JSON.stringify(p[p.length - 1].parts[0].area), "[0.1,0.2,0.6,0.7]");
  assert.equal(buttonOf(ctx.skPartCard(ctx.SK.parts[0], 0), "Whole skin").hidden, false);
});

test("feat: a box under 2 % of a side is no box, sends nothing and drawing stays armed", async () => {
  const { ctx, els, drag, sent, area } = areaCtx();
  ctx.skArm(0);
  drag([[10, 10], [60, 11.5]]);
  drag([[10, 10], [11, 60]]);
  await tickOf();
  assert.equal(area(), "null");
  assert.equal(ctx.SK.arm, 0);
  assert.equal(els["sk-draw"].hidden, false);
  assert.equal(els["sk-area"].hidden, true);
  assert.equal(ctx.SK.hist.length, 1);
  assert.equal(sent.length, 0);
  drag([[10, 10], [40, 40], [10.5, 40]]);
  assert.equal(area(), "null");
  assert.equal(ctx.SK.arm, 0);
  assert.equal(ctx.SK.hist.length, 1);
});

test("feat: the box stops at the picture's edge and a release outside it ends the drag there", async () => {
  const { ctx, drag, ptr, area, paints } = areaCtx();
  ctx.skArm(0);
  ctx.skDown(ptr("pointerdown", 50, 50));
  ctx.skMove(ptr("pointermove", 70, 70));
  ctx.skUp(ptr("pointerup", 150, -30));
  assert.equal(area(), "[0.5,0,1,0.5]");
  ctx.SK.show = 0;
  drag([[70, 20], [-500, 900]], { dataset: { h: "move" } });
  assert.equal(area(), "[0,0.5,0.5,1]");
  await tickOf();
  const before = [paints().length, ctx.SK.hist.length];
  drag([[20, 70], [-50, 99]], { dataset: { h: "move" } });
  await tickOf();
  assert.deepEqual([paints().length, ctx.SK.hist.length], before);
});

test("feat: removing a part, or an undo that takes it away, ends drawing and showing its box", async () => {
  const { ctx, els } = areaCtx();
  ctx.SK.parts.push(part(), part({ area: [0.1, 0.1, 0.3, 0.3] }));
  ctx.skRelease();
  ctx.skArm(1);
  ctx.SK.show = 2;
  buttonOf(ctx.skPartCard(ctx.SK.parts[0], 0), "Remove").fire("click");
  assert.deepEqual([ctx.SK.arm, ctx.SK.show, els["sk-area"].hidden], [-1, -1, true]);
  ctx.skArm(1);
  await ctx.skUndo();
  await ctx.skUndo();
  assert.equal(ctx.SK.parts.length, 1);
  assert.deepEqual([ctx.SK.arm, els["sk-draw"].hidden], [-1, true]);
});

test("feat: a drag inside the box moves it, kept on the picture, and undo and redo walk the moves", async () => {
  const { ctx, drag, box, area } = areaCtx();
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.skHistReset();
  ctx.SK.show = 0;
  drag([[20, 20], [30, 25]], box);
  assert.equal(area(), "[0.2,0.15,0.4,0.35]");
  drag([[30, 30], [200, 200]], box);
  assert.equal(area(), "[0.8,0.8,1,1]");
  assert.equal(ctx.SK.hist.length, 3);
  await ctx.skUndo();
  assert.equal(JSON.stringify(ctx.SK.parts[0].area), "[0.2,0.15,0.4,0.35]");
  await ctx.skUndo();
  assert.equal(JSON.stringify(ctx.SK.parts[0].area), "[0.1,0.1,0.3,0.3]");
  await ctx.skRedo();
  assert.equal(JSON.stringify(ctx.SK.parts[0].area), "[0.2,0.15,0.4,0.35]");
});

test("feat: the four corner handles resize the box, a corner past the other side turns it round, and a box under 2 % keeps the last size", () => {
  const { ctx, drag, handle, area } = areaCtx();
  ctx.SK.parts[0].area = [0.2, 0.2, 0.6, 0.6];
  ctx.SK.show = 0;
  drag([[60, 60], [80, 90]], handle("se"));
  assert.equal(area(), "[0.2,0.2,0.8,0.9]");
  drag([[20, 20], [10, 5]], handle("nw"));
  assert.equal(area(), "[0.1,0.05,0.8,0.9]");
  drag([[80, 5], [70, 10]], handle("ne"));
  assert.equal(area(), "[0.1,0.1,0.7,0.9]");
  drag([[10, 90], [30, 80]], handle("sw"));
  assert.equal(area(), "[0.3,0.1,0.7,0.8]");
  drag([[70, 80], [50, 80], [30.5, 80]], handle("se"));
  assert.equal(area(), "[0.3,0.1,0.5,0.8]");
  drag([[50, 80], [20, 0]], handle("se"));
  assert.equal(area(), "[0.2,0,0.3,0.1]");
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  const h = html.match(/\.sk-handle \{[^}]*\}/)[0];
  const edge = html.match(/\.sk-area \{[^}]*border: (\d+)px/)[1];
  assert.ok(h.includes("width: 12px") && h.includes("height: 12px"));
  for (const c of ["nw", "ne", "sw", "se"]) {
    assert.ok(html.includes(`<span class="sk-handle" data-h="${c}"></span>`), c);
    assert.match(html, new RegExp(`\\.sk-handle\\[data-h="${c}"\\] \\{ [a-z]+: -${edge}px; [a-z]+: -${edge}px;`), c);
  }
});

test("feat: a press and release under 4 px picks a colour, inside a box too, and a drag never picks or previews", async () => {
  const t = clock();
  const { ctx, drag, box, sent, ptr, area } = areaCtx({ setTimeout: t.setTimeout, clearTimeout: t.clearTimeout });
  ctx.SK.parts[0].area = [0.1, 0.1, 0.5, 0.5];
  ctx.SK.show = 0;
  assert.equal(await drag([[20, 20], [22, 22]], box), true);
  assert.match(sent[0][0], /^\/api\/skin\/pixel\?skin=X_Alb&x=0\.22&y=0\.22/);
  assert.equal(ctx.SK.parts.length, 2);
  assert.equal(area(), "[0.1,0.1,0.5,0.5]");
  sent.length = 0;
  drag([[60, 60], [90, 90]]);
  assert.equal(ctx.skDown({ ...ptr("pointerdown", 60, 60), button: 2 }), false);
  ctx.skHover(ptr("mousemove", 60, 60));
  ctx.SK.look = { at: [0.6, 0.6], reach: 15 };
  ctx.skDown(ptr("pointerdown", 60, 60));
  t.run(120);
  ctx.skMove(ptr("pointermove", 90, 90));
  assert.equal(ctx.SK.look, null);
  assert.equal(ctx.skHover(ptr("mousemove", 90, 90)), false);
  t.run(120);
  ctx.skUp(ptr("pointercancel", 90, 90));
  await tickOf();
  assert.deepEqual(sent, []);
  assert.equal(ctx.SK.parts.length, 2);
});

test("feat: a press takes the pointer and stops the browser's image drag", () => {
  const { ctx } = areaCtx();
  const took = [];
  let stopped = 0;
  ctx.skDown({ type: "pointerdown", clientX: 5, clientY: 5, pointerId: 7, button: 0, target: {}, currentTarget: { setPointerCapture: id => took.push(id) }, preventDefault: () => { stopped += 1; } });
  assert.deepEqual(took, [7]);
  assert.equal(stopped, 1);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.ok(html.includes('<img id="sk-before" alt="The skin as the game has it" draggable="false">'));
  const src = fs.readFileSync(skinPath, "utf8");
  for (const t of ["pointerdown", "pointermove", "pointerup", "pointercancel", "lostpointercapture", "dragstart"]) assert.ok(src.includes(`"${t}"`), t);
});

test("feat: a cancelled or lost pointer picks nothing and leaves the box where the last move put it, and a lost capture after a release does nothing", async () => {
  const { ctx, sent, ptr, box, area } = areaCtx();
  for (const t of ["pointercancel", "lostpointercapture"]) {
    ctx.skDown(ptr("pointerdown", 50, 50));
    ctx.skUp(ptr(t, 50, 50));
    assert.equal(ctx.SK.grab, null, t);
  }
  await tickOf();
  assert.deepEqual(sent, []);
  assert.equal(ctx.SK.parts.length, 1);
  ctx.skArm(0);
  ctx.skDown(ptr("pointerdown", 10, 10));
  ctx.skUp(ptr("pointercancel", 60, 60));
  assert.equal(area(), "null");
  assert.equal(ctx.SK.arm, 0);
  ctx.skArm(-1);
  ctx.SK.show = 0;
  for (const t of ["pointercancel", "lostpointercapture"]) {
    ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
    ctx.skDown(ptr("pointerdown", 20, 20, box));
    ctx.skMove(ptr("pointermove", 30, 30));
    ctx.skUp(ptr(t, 80, 80));
    assert.equal(area(), "[0.2,0.2,0.4,0.4]", t);
  }
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.skDown(ptr("pointerdown", 20, 20, box));
  ctx.skUp(ptr("pointerup", 40, 40));
  assert.equal(area(), "[0.3,0.3,0.5,0.5]");
  const steps = ctx.SK.hist.length;
  assert.equal(ctx.skUp(ptr("lostpointercapture", 90, 90)), false);
  assert.equal(area(), "[0.3,0.3,0.5,0.5]");
  assert.equal(ctx.SK.hist.length, steps);
});

test("feat: a second finger or pen does not take over a drag", async () => {
  const { ctx, ptr, box, area, sent } = areaCtx();
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.SK.show = 0;
  const other = (type, x, y) => ({ ...ptr(type, x, y), pointerId: 2 });
  ctx.skDown(ptr("pointerdown", 20, 20, box));
  assert.equal(ctx.skDown(other("pointerdown", 60, 60)), false);
  ctx.skMove(other("pointermove", 90, 90));
  assert.equal(area(), "[0.1,0.1,0.3,0.3]");
  ctx.skUp(other("pointerup", 90, 90));
  ctx.skUp(other("pointercancel", 90, 90));
  assert.notEqual(ctx.SK.grab, null);
  ctx.skMove(ptr("pointermove", 30, 30));
  ctx.skUp(ptr("pointerup", 30, 30));
  assert.equal(area(), "[0.2,0.2,0.4,0.4]");
  await tickOf();
  assert.equal(sent.some(s => s[0].startsWith("/api/skin/pixel")), false);
});

test("feat: Whole skin asks the card's preview again and drops a late answer made with the old area, and undo takes the preview down", async () => {
  const gates = [];
  const picks = [];
  const { ctx } = areaCtx({
    fetch: (url, opt) => {
      if (url !== "/api/skin/pick") return Promise.resolve(png());
      picks.push(JSON.parse(opt.body));
      const g = later();
      gates.push(g);
      return g.p;
    }
  });
  const pics = [];
  ctx.skSetPic = (id, u) => pics.push([id, u]);
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.skHistReset();
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  card.fire("mouseenter");
  assert.equal(picks.length, 1);
  buttonOf(card, "Whole skin").fire("click");
  gates[0].go(png({ png: "OLD" }));
  await tickOf();
  await tickOf();
  assert.equal(befores(pics).includes("data:image/png;base64,OLD"), false);
  assert.equal(picks.length, 2);
  assert.equal("area" in picks[1].parts[0], false);
  gates[1].go(png({ png: "NEW" }));
  await tickOf();
  assert.equal(befores(pics).at(-1), "data:image/png;base64,NEW");
  card.fire("mouseenter");
  await ctx.skUndo();
  assert.equal(JSON.stringify(ctx.SK.parts[0].area), "[0.1,0.1,0.3,0.3]");
  gates[2].go(png({ png: "LATE" }));
  await tickOf();
  assert.equal(befores(pics).includes("data:image/png;base64,LATE"), false);
  assert.equal(befores(pics).at(-1), "data:before");
});

test("feat: a drag that ends where it began is no step, and Whole skin is one step that undo takes back", async () => {
  const { ctx, drag, box, paints, area } = areaCtx();
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.skHistReset();
  ctx.SK.show = 0;
  drag([[20, 20], [40, 40], [20, 20]], box);
  await tickOf();
  await tickOf();
  assert.equal(ctx.SK.hist.length, 1);
  assert.equal(paints().at(-1).full, true);
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  buttonOf(card, "Whole skin").fire("click");
  assert.equal(area(), "null");
  assert.equal(ctx.SK.hist.length, 2);
  await tickOf();
  assert.equal("area" in paints().at(-1).parts[0], false);
  await ctx.skUndo();
  assert.equal(area(), "[0.1,0.1,0.3,0.3]");
  await ctx.skRedo();
  assert.equal(area(), "null");
});

test("feat: the box shows while the mouse is on the part's card and on to the picture, until another part's card or a new pick", async () => {
  const { ctx, els, drag } = areaCtx();
  ctx.SK.parts.push(part());
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  const cards = [0, 1].map(i => ctx.skPartCard(ctx.SK.parts[i], i));
  cards[0].fire("mouseenter");
  assert.equal(els["sk-area"].hidden, false);
  cards[0].fire("mouseleave");
  assert.equal(els["sk-area"].hidden, false);
  cards[1].fire("mouseenter");
  assert.equal(els["sk-area"].hidden, true);
  cards[0].fire("mouseenter");
  await drag([[50, 50], [50, 51]]);
  assert.equal(ctx.SK.parts.length, 3);
  assert.equal(ctx.SK.show, -1);
  assert.equal(els["sk-area"].hidden, true);
});

test("feat: a second press of Draw area, Escape, or a change of skin or enemy ends drawing and no box carries over", async () => {
  const { ctx, els } = areaCtx({ });
  const card = ctx.skPartCard(ctx.SK.parts[0], 0);
  buttonOf(card, "Draw area").fire("click");
  buttonOf(card, "Draw area").fire("click");
  assert.equal(ctx.SK.arm, -1);
  ctx.skArm(0);
  assert.equal(ctx.skKeyDown({ key: "Escape" }), true);
  assert.equal(ctx.SK.arm, -1);
  assert.equal(els["sk-draw"].hidden, true);
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.SK.store.Y_Alb = [part({ area: [0.5, 0.5, 0.7, 0.7] })];
  for (const go of [() => ctx.skSwitch("Y_Alb"), () => ctx.skPickKind("Enemy_B")]) {
    ctx.skArm(0);
    ctx.SK.show = 0;
    ctx.skBoxUi();
    assert.equal(els["sk-area"].hidden, false);
    await go();
    assert.deepEqual([ctx.SK.arm, ctx.SK.show, els["sk-area"].hidden, els["sk-draw"].hidden], [-1, -1, true, true]);
    await ctx.skSwitch("X_Alb");
  }
});

test("feat: Copy parts to all skins gives the copies no area and the shown skin keeps its own", () => {
  const { ctx } = areaCtx();
  ctx.SK.parts[0].area = [0.1, 0.1, 0.3, 0.3];
  ctx.skCopyAll();
  for (const n of ["Y_Alb", "Z_Alb"]) assert.equal(ctx.SK.store[n][0].area, null, n);
  const j = JSON.parse(ctx.skRecipe());
  assert.deepEqual(j.skins.X_Alb[0].area, [0.1, 0.1, 0.3, 0.3]);
  assert.equal("area" in j.skins.Y_Alb[0], false);
});

test("feat: an area is saved, copied and loaded back, and a part without one sends no area key", async () => {
  const { ctx, posts } = recipesCtx(async () => ok({ recipes: [{ name: "Mine", enemy: "Enemy_X" }] }));
  ctx.SK.saving = true;
  ctx.SK.parts.push(part({ area: [0.1, 0.2, 0.5, 0.6] }), part());
  assert.equal(await ctx.skSave(true, false), true);
  const saved = posts[0].recipe.skins.X_Alb;
  assert.deepEqual(saved[0].area, [0.1, 0.2, 0.5, 0.6]);
  assert.equal("area" in saved[1], false);
  assert.deepEqual(JSON.parse(ctx.skRecipe()).skins.X_Alb[0].area, [0.1, 0.2, 0.5, 0.6]);
  ctx.SK.kinds = [{ kind: "Enemy_X" }, { kind: "Enemy_W" }];
  await ctx.skLoadRecipe({ name: "Mine", enemy: "Enemy_W", skins: { Y_Alb: saved } });
  assert.equal(JSON.stringify(ctx.SK.parts[0].area), "[0.1,0.2,0.5,0.6]");
  assert.equal(ctx.SK.parts[1].area, null);
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.skBodies())), [
    { to: "#2828aa", pick: "hue", light: [0, 1], mid: 0, span: 25, area: [0.1, 0.2, 0.5, 0.6] },
    { to: "#2828aa", pick: "hue", light: [0, 1], mid: 0, span: 25 }
  ]);
  assert.equal(ctx.skFromBody({ pick: "grey", area: [0.5, 0.1, 0.2, 0.9] }).area, null);
});

test("feat: Copy Rust puts an only-inside line before a part with an area", () => {
  const ctx = loadSkin();
  ready(ctx);
  ctx.SK.parts = [part({ area: [0.1, 0.25, 0.5, 1] }), part({ pick: "grey", to: "#00ff00" })];
  assert.equal(
    ctx.skRust(),
    "// X_Alb\n// only inside [0.1, 0.25, 0.5, 1.0]\nTint::new([40, 40, 170]).band(0.0, 25.0).chroma(3.0, 12.0).light(0.0, 1.0)\nTint::new([0, 255, 0]).grey(6.0, 18.0).light(0.0, 1.0)"
  );
});

const MATS = [
  { name: "Mt_Eye", strength: 2, locked: false },
  { name: "Mt_Body", strength: 0.5, locked: false },
  { name: "Mt_Flame", strength: 1, locked: true }
];

function glowEls() {
  const rows = fakeEl("div");
  Object.defineProperty(rows, "firstChild", { get() { return this.children[0]; } });
  rows.removeChild = c => rows.children.splice(rows.children.indexOf(c), 1);
  return {
    "sk-glow": { hidden: true },
    "sk-glow-none": { hidden: true },
    "sk-glow-rows": rows,
    "sk-glow-msg": { textContent: "", className: "" }
  };
}

function glowCtx(extra) {
  const els = glowEls();
  const ctx = fresh({ document: { createElement: fakeEl, getElementById: id => els[id] || null }, ...(extra || {}) });
  ctx.SK.mats = MATS.map(m => ({ ...m }));
  ctx.skRenderGlow();
  return { ctx, els };
}

function glowRow(els, name) {
  const row = els["sk-glow-rows"].children.find(r => r.dataset.material === name);
  const [label, dot, reset, why] = row.children;
  const [lab, sl, nb] = label.children;
  return { row, lab, sl, nb, dot, reset, why };
}

function slide(el, v, done) {
  el.value = String(v);
  el.fire("input");
  if (done) el.fire("change");
}

function gameCtx(rc) {
  const sets = [];
  const gates = [];
  const g = glowCtx({
    RC: rc,
    rcErrText: (d, f) => (d && d.error) || f,
    rcApiJson: (url, body) => {
      sets.push({ url, body: JSON.parse(JSON.stringify(body)) });
      const l = later();
      gates.push(l);
      return l.p;
    }
  });
  g.ctx.SK.parts = [];
  return { ...g, sets, gates, all: async () => { for (let i = 0; i < 20; i++) { for (const l of gates) l.go({ ok: true }); await tickOf(); } } };
}

test("feat: glow pictures stand after the skins, marked glow, and an enemy with glow and no skin still gets the Glow rows", async () => {
  const els = glowEls();
  const opts = [];
  els["sk-skin"] = { appendChild: o => opts.push(o.textContent), set value(v) {} };
  const ctx = loadSkin({
    document: { createElement: fakeEl, getElementById: id => els[id] || null },
    fetch: async url => {
      if (url === "/api/skins?kind=Enemy_A") return ok({ skins: [{ name: "A_Emc", w: 8, h: 8, glow: true }, { name: "A_Alb", w: 16, h: 16 }], materials: MATS });
      if (url === "/api/skins?kind=Enemy_B") return ok({ skins: [], materials: [MATS[0]] });
      return png();
    }
  });
  ctx.skSetPic = () => {};
  ctx.skLoadPic = async n => "data:" + n;
  await ctx.skPickKind("Enemy_A");
  assert.deepEqual(opts.slice(-2), ["A_Alb (16 x 16)", "A_Emc (8 x 8) glow"]);
  assert.equal(ctx.SK.skin, "A_Alb");
  assert.equal(els["sk-glow-rows"].children.length, 3);
  ctx.SK.glow = { Mt_Eye: 9 };
  await ctx.skPickKind("Enemy_B");
  assert.deepEqual({ ...ctx.SK.glow }, {});
  assert.equal(els["sk-glow"].hidden, false);
  assert.equal(els["sk-glow-rows"].children.length, 1);
  assert.equal(els["sk-glow-rows"].children[0].dataset.material, "Mt_Eye");
});

test("feat: an enemy with nothing that glows says so in one line and shows no rows", async () => {
  const els = glowEls();
  const ctx = loadSkin({
    document: { createElement: fakeEl, getElementById: id => els[id] || null },
    fetch: async url => (url.startsWith("/api/skins?") ? ok({ skins: [], materials: [] }) : png())
  });
  ctx.skSetPic = () => {};
  const run = ctx.skPickKind("Enemy_A");
  assert.equal(els["sk-glow"].hidden, true);
  await run;
  assert.equal(els["sk-glow"].hidden, false);
  assert.equal(els["sk-glow-none"].hidden, false);
  assert.equal(els["sk-glow-rows"].children.length, 0);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.match(html, /id="sk-glow-none"[^>]*>This enemy has nothing that glows\.</);
  ctx.SK.mats = [MATS[0]];
  ctx.skRenderGlow();
  assert.equal(els["sk-glow-none"].hidden, true);
});

test("feat: Copy parts to all skins copies skins to skins and glow pictures to glow pictures", () => {
  const ctx = fresh();
  ctx.SK.skins = [{ name: "X_Alb" }, { name: "Y_Alb" }, { name: "X_Emc", glow: true }, { name: "Y_Emc", glow: true }];
  ctx.SK.parts.push(part({ to: "#123456" }));
  ctx.skCopyAll();
  assert.equal(ctx.skUsed().join(","), "X_Alb,Y_Alb");
  ctx.skSwitch("X_Emc");
  ctx.SK.parts.push(part({ to: "#654321" }));
  ctx.skCopyAll();
  assert.equal(ctx.skUsed().join(","), "X_Alb,X_Emc,Y_Alb,Y_Emc");
  assert.equal(ctx.SK.store.Y_Emc[0].to, "#654321");
  assert.equal(ctx.SK.store.Y_Alb[0].to, "#123456");
});

test("feat: a glow row has the name, a 0 to 40 slider, a number box, a dot when changed and Reset, and a drag is one undo step", async () => {
  const { ctx, els } = glowCtx();
  const r = glowRow(els, "Mt_Eye");
  assert.equal(r.lab.textContent, "Mt_Eye");
  assert.deepEqual([r.sl.type, r.sl.min, r.sl.max, r.nb.type, r.nb.value], ["range", "0", "40", "number", "2"]);
  assert.equal(r.dot.hidden, true);
  const steps = ctx.SK.hist.length;
  slide(r.sl, 5);
  slide(r.sl, 9);
  assert.equal(ctx.SK.hist.length, steps);
  assert.equal(r.dot.hidden, false);
  slide(r.sl, 12, true);
  assert.equal(ctx.SK.hist.length, steps + 1);
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
  assert.equal(r.nb.value, "12");
  r.reset.fire("click");
  assert.deepEqual({ ...ctx.SK.glow }, {});
  assert.equal(r.dot.hidden, true);
  assert.equal(r.nb.value, "2");
  assert.equal(ctx.SK.hist.length, steps + 2);
  await ctx.skUndo();
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
  assert.equal(glowRow(els, "Mt_Eye").nb.value, "12");
  assert.equal(glowRow(els, "Mt_Eye").dot.hidden, false);
  await ctx.skUndo();
  assert.deepEqual({ ...ctx.SK.glow }, {});
  await ctx.skRedo();
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
});

test("feat: a locked material is greyed with its controls off and says his animation sets this glow", () => {
  const { els } = glowCtx();
  const r = glowRow(els, "Mt_Flame");
  assert.match(r.row.className, /sk-locked/);
  assert.deepEqual([r.sl.disabled, r.nb.disabled, r.reset.disabled], [true, true, true]);
  assert.equal(r.why.textContent, "His animation sets this glow.");
  const open = glowRow(els, "Mt_Eye");
  assert.deepEqual([open.sl.disabled, open.nb.disabled, open.reset.disabled, open.why], [undefined, undefined, false, undefined]);
});

test("feat: a game strength over 40 shows its real value, counts as unchanged, is held to 40 once changed, and Reset brings it back", () => {
  const { ctx, els } = glowCtx();
  ctx.SK.mats = [{ name: "Mt_Eye_Out", strength: 300, locked: false }];
  ctx.skRenderGlow();
  const r = glowRow(els, "Mt_Eye_Out");
  assert.equal(r.nb.value, "300");
  assert.equal(r.dot.hidden, true);
  assert.equal(ctx.skDirty(), false);
  slide(r.nb, 300, true);
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye_Out: 40 });
  assert.equal(r.nb.value, "40");
  r.reset.fire("click");
  assert.deepEqual({ ...ctx.SK.glow }, {});
  assert.equal(r.nb.value, "300");
  assert.equal(r.dot.hidden, true);
});

test("feat: Save, Copy recipe and Copy Rust take a glow with no part, and the unsaved check counts it", async () => {
  const posts = [];
  const { ctx, els } = glowCtx({
    navigator: { clipboard: { writeText: async () => {} } },
    fetch: async (url, opt) => {
      if (url === "/api/skin/recipes") {
        posts.push(JSON.parse(opt.body));
        return ok({ recipes: [] });
      }
      return png();
    }
  });
  els["sk-name"] = { value: "Glowy" };
  ctx.SK.saving = true;
  ctx.skRenderSaved = () => {};
  assert.equal(await ctx.skSave(true, false), false);
  slide(glowRow(els, "Mt_Eye").sl, 7.5, true);
  slide(glowRow(els, "Mt_Body").nb, 3, true);
  assert.equal(ctx.skDirty(), true);
  assert.deepEqual(JSON.parse(ctx.skRecipe()), { enemy: "Enemy_X", skins: {}, glow: { Mt_Body: 3, Mt_Eye: 7.5 } });
  assert.equal(ctx.skRust(), "// glow strength of Mt_Body: 3.0\n// glow strength of Mt_Eye: 7.5");
  assert.equal(await ctx.skCopy(ctx.skRecipe(), "recipe"), true);
  assert.equal(await ctx.skSave(true, false), true);
  assert.deepEqual(JSON.parse(JSON.stringify(posts[0].recipe)), { name: "Glowy", enemy: "Enemy_X", skins: {}, glow: { Mt_Body: 3, Mt_Eye: 7.5 } });
  assert.equal(ctx.skDirty(), false);
  ctx.SK.parts.push(part());
  assert.equal(ctx.skRust().split("\n\n")[1], "// glow strength of Mt_Body: 3.0\n// glow strength of Mt_Eye: 7.5");
});

test("feat: a recipe without glow loads and copies as before, and a glow for a missing or locked material is left out and named", async () => {
  const { ctx } = glowCtx({ fetch: async url => (url.startsWith("/api/skins?") ? ok({ skins: [{ name: "X_Alb", w: 4, h: 4 }], materials: MATS }) : png()) });
  ctx.SK.kinds = [{ kind: "Enemy_X" }];
  ctx.SK.skins = [{ name: "X_Alb", w: 4, h: 4 }];
  const said = [];
  ctx.skStatus = (t, c) => said.push([t, c]);
  const old = { name: "Old", enemy: "Enemy_X", skins: { X_Alb: [{ to: "#00ff00", pick: "grey", light: [0, 1], rgb: "#808080" }] } };
  ctx.SK.glow = { Mt_Eye: 9 };
  assert.equal(await ctx.skLoadRecipe(old), true);
  assert.deepEqual({ ...ctx.SK.glow }, {});
  assert.deepEqual(Object.keys(JSON.parse(ctx.skRecipe())), ["name", "enemy", "skins"]);
  assert.deepEqual(said[said.length - 1], ["Loaded Old.", "ok"]);
  const g = { name: "G", enemy: "Enemy_X", skins: {}, glow: { Mt_Eye: 4, Mt_Gone: 3, Mt_Flame: 2 } };
  assert.equal(await ctx.skLoadRecipe(g), true);
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 4 });
  assert.equal(ctx.skDirty(), false);
  const [msg, cls] = said[said.length - 1];
  assert.equal(cls, "bad");
  assert.match(msg, /no glow material Mt_Gone, so its strength was left out/);
  assert.match(msg, /His animation sets the glow of Mt_Flame, so its strength was left out/);
  await ctx.skUndo();
  assert.deepEqual({ ...ctx.SK.glow }, {});
});

test("feat: with Show in game ticked a changed strength goes to the picked enemy, and one back at the game's value is set to it, never reset", async () => {
  const rc = { key: "12.3", doc: { file: "Enemy_X" } };
  const { ctx, els, sets, all } = gameCtx(rc);
  const r = glowRow(els, "Mt_Eye");
  slide(r.sl, 6, true);
  assert.equal(sets.length, 0);
  ctx.skLiveTick(true);
  await all();
  assert.deepEqual(sets.map(s => s.body), [{ op: "set", key: "12.3", material: "Mt_Eye", param: "ns_emission_intensity", value: 6 }]);
  assert.equal(sets[0].url, "/api/recolor/game");
  assert.match(els["sk-glow-msg"].textContent, /Enemy_X \[12\.3\]/);
  slide(r.sl, 8);
  assert.equal(sets.length, 1);
  slide(r.sl, 8, true);
  await all();
  assert.equal(sets[1].body.value, 8);
  r.reset.fire("click");
  await all();
  assert.deepEqual(sets[2].body, { op: "set", key: "12.3", material: "Mt_Eye", param: "ns_emission_intensity", value: 2 });
  assert.equal(sets.length, 3);
  await ctx.skUndo();
  await all();
  assert.deepEqual([sets[3].body.material, sets[3].body.value], ["Mt_Eye", 8]);
  slide(glowRow(els, "Mt_Body").sl, 1, true);
  await all();
  assert.equal(sets.length, 5);
  const pb = ctx.skPutBack();
  await all();
  assert.equal(await pb, true);
  const back = sets.slice(5).map(s => s.body);
  assert.deepEqual(back.map(b => [b.material, b.value]).sort(), [["Mt_Body", 0.5], ["Mt_Eye", 2]]);
  assert.ok(sets.every(s => s.body.op === "set"));
  assert.equal(ctx.SK.live, false);
});

test("feat: with nobody picked, or one of another enemy, the page says so and sends nothing, and one picked later gets every changed strength", async () => {
  const rc = { key: "", doc: null };
  const { ctx, els, sets, all } = gameCtx(rc);
  slide(glowRow(els, "Mt_Eye").sl, 6, true);
  slide(glowRow(els, "Mt_Body").sl, 4, true);
  ctx.skLiveTick(true);
  await all();
  assert.equal(sets.length, 0);
  assert.equal(els["sk-glow-msg"].textContent, "Glow strength shows on one enemy: pick one with Scan Nearby first.");
  rc.key = "7.1";
  rc.doc = { file: "Enemy_Other" };
  slide(glowRow(els, "Mt_Eye").sl, 7, true);
  await all();
  assert.equal(sets.length, 0);
  assert.match(els["sk-glow-msg"].textContent, /Enemy_Other, not Enemy_X/);
  rc.key = "9.9";
  rc.doc = { file: "Enemy_X" };
  slide(glowRow(els, "Mt_Eye").sl, 8, true);
  await all();
  assert.deepEqual(sets.map(s => [s.body.key, s.body.material, s.body.value]), [["9.9", "Mt_Eye", 8], ["9.9", "Mt_Body", 4]]);
  ctx.skLiveTick(false);
  assert.equal(els["sk-glow-msg"].textContent, "");
  ctx.skLiveTick(true);
  await all();
  assert.equal(sets.length, 4);
});

test("feat: a refused glow strength shows the game's sentence and the next change sends every changed strength again", async () => {
  const rc = { key: "9.9", doc: { file: "Enemy_X" } };
  const { ctx, els, sets, gates, all } = gameCtx(rc);
  ctx.SK.live = true;
  slide(glowRow(els, "Mt_Body").sl, 4, true);
  await all();
  slide(glowRow(els, "Mt_Eye").sl, 6, true);
  gates[1].go({ ok: false, error: "actor 9.9 is gone" });
  await all();
  assert.equal(els["sk-glow-msg"].textContent, "actor 9.9 is gone");
  assert.equal(els["sk-glow-msg"].className, "rc-msg bad");
  slide(glowRow(els, "Mt_Eye").sl, 7, true);
  await all();
  assert.deepEqual(sets.slice(2).map(s => [s.body.material, s.body.value]), [["Mt_Eye", 7], ["Mt_Body", 4]]);
});

test("bug: an enemy switched while a glow strength is on its way sends none of the new enemy's strengths to the old enemy", async () => {
  const rc = { key: "9.9", doc: { file: "Enemy_X" } };
  const { ctx, sets, all } = gameCtx(rc);
  ctx.SK.live = true;
  ctx.SK.glow = { Mt_Eye: 6, Mt_Body: 4 };
  ctx.skGlowSend();
  await tickOf();
  assert.equal(sets.length, 1);
  ctx.SK.kind = "Enemy_Y";
  ctx.SK.glow = { Mt_Body: 33 };
  await all();
  assert.deepEqual(sets.map(s => [s.body.key, s.body.material, s.body.value]), [["9.9", "Mt_Eye", 6]]);
});

test("feat: Show in game unticked while a glow strength is on its way sends no more strengths", async () => {
  const rc = { key: "9.9", doc: { file: "Enemy_X" } };
  const { ctx, sets, all } = gameCtx(rc);
  ctx.SK.live = true;
  ctx.SK.glow = { Mt_Eye: 6, Mt_Body: 4 };
  ctx.skGlowSend();
  await tickOf();
  assert.equal(sets.length, 1);
  ctx.skLiveTick(false);
  await all();
  assert.equal(sets.length, 1);
});

test("feat: dragging or setting a glow strength repaints no skin picture", () => {
  let paints = 0;
  const { ctx, els } = glowCtx();
  ctx.skPaint = () => { paints += 1; };
  slide(glowRow(els, "Mt_Eye").sl, 5);
  slide(glowRow(els, "Mt_Eye").nb, 9);
  slide(glowRow(els, "Mt_Eye").sl, 12, true);
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
  assert.equal(paints, 0);
});

test("feat: a recipe for an enemy with glow and no skins loads its glow and asks for no skin picture", async () => {
  const { ctx } = glowCtx({ fetch: async url => (url.startsWith("/api/skins?") ? ok({ skins: [], materials: MATS }) : png()) });
  const pics = [];
  ctx.skLoadPic = async n => { pics.push(n); return "data:" + n; };
  ctx.SK.kinds = [{ kind: "Enemy_X" }];
  ctx.SK.skins = [];
  ctx.SK.skin = "";
  const said = [];
  ctx.skStatus = (t, c) => said.push([t, c]);
  assert.equal(await ctx.skLoadRecipe({ name: "G", enemy: "Enemy_X", skins: {}, glow: { Mt_Eye: 4 } }), true);
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 4 });
  assert.deepEqual(pics, []);
  assert.deepEqual(said[said.length - 1], ["Loaded G.", "ok"]);
});

test("feat: a refused Put back keeps the glow strengths it could not put back, and a second Put back sends them again", async () => {
  const rc = { key: "9.9", doc: { file: "Enemy_X" } };
  const { ctx, els, sets, gates, all } = gameCtx(rc);
  ctx.SK.live = true;
  slide(glowRow(els, "Mt_Eye").sl, 6, true);
  await all();
  ctx.skJson = async () => ({ text: "" });
  const pb = ctx.skPutBack();
  await tickOf();
  await tickOf();
  gates[gates.length - 1].go({ ok: false, error: "no game" });
  await all();
  assert.equal(await pb, false);
  assert.equal(els["sk-glow-msg"].textContent, "no game");
  const n = sets.length;
  const pb2 = ctx.skPutBack();
  await all();
  assert.equal(await pb2, true);
  assert.deepEqual(sets.slice(n).map(s => [s.body.key, s.body.material, s.body.value]), [["9.9", "Mt_Eye", 2]]);
});

test("feat: a question is scrolled into view", () => {
  const { ctx, els } = glowCtx();
  const seen = [];
  els["sk-ask"] = { hidden: true, scrollIntoView(o) { seen.push([this.hidden, o.block]); } };
  ctx.skAsk("Drop them?", "Change enemy", () => true);
  assert.deepEqual(seen, [[false, "nearest"]]);
});

test("fix: Put back forgets an enemy that is gone and still puts back the next one", async () => {
  const rc = { key: "9.9", doc: { file: "Enemy_X" } };
  const { ctx, sets } = gameCtx(rc);
  ctx.SK.glowSent = { "1.1": { Mt_Eye: { v: 6, base: 2 }, Mt_Arm: { v: 6, base: 2 } }, "9.9": { Mt_Eye: { v: 6, base: 2 } } };
  ctx.skJson = async () => ({ text: "" });
  const tried = [];
  ctx.skGlowSet = async (key, m, v) => {
    tried.push([key, m, v]);
    if (key === "1.1") throw new Error("recolor command failed (code 1): longshot_ctl: not_found: no actor 1.1 listed: gone, or never was");
  };
  assert.equal(await ctx.skPutBack(), true);
  assert.deepEqual(tried, [["1.1", "Mt_Eye", 2], ["9.9", "Mt_Eye", 2]]);
  assert.deepEqual(Object.keys(ctx.SK.glowSent), []);
  assert.equal(sets.length, 0);
});

test("feat: Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z work on an enemy with glow rows and no skins", async () => {
  const { ctx, els } = glowCtx();
  ctx.SK.skins = [];
  ctx.SK.skin = "";
  ctx.skHistReset();
  slide(glowRow(els, "Mt_Eye").sl, 12, true);
  const ev = (key, more) => ({ ctrlKey: true, key, target: { tagName: "BODY" }, preventDefault() {}, ...(more || {}) });
  assert.equal(ctx.skKeyDown(ev("z")), true);
  await tickOf();
  assert.deepEqual({ ...ctx.SK.glow }, {});
  assert.equal(ctx.skKeyDown(ev("y")), true);
  await tickOf();
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
  await ctx.skUndo();
  assert.equal(ctx.skKeyDown(ev("Z", { shiftKey: true })), true);
  await tickOf();
  assert.deepEqual({ ...ctx.SK.glow }, { Mt_Eye: 12 });
});

test("feat: a glow row wraps in a 360 px wide page with nothing wider than the card, and each Reset names its material", () => {
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  const rules = html.match(/\.sk-glow[^{]*\{[^}]*\}/g);
  assert.match(rules.find(r => r.startsWith(".sk-glow-row .rc-ctrl {")), /flex-wrap: wrap;.*min-width: 0;/);
  for (const r of rules) {
    for (const [, v] of r.matchAll(/(?:min-width|flex-basis|width|flex: \d+ \d+):? (\d+)px/g)) assert.ok(Number(v) <= 300, r);
  }
  for (const sel of [".sk-glow-row .sk-lab {", ".sk-glow-row input[type=range] {"]) assert.match(rules.find(r => r.startsWith(sel)), /min-width: 0;/, sel);
  const { els } = glowCtx();
  assert.deepEqual(MATS.map(m => glowRow(els, m.name).reset.ariaLabel), MATS.map(m => "Reset the glow strength of " + m.name));
});

const STALE = "custom_enemy_skins.json changed since you read it. Reload and try again.";
const BEAMOS_WHY = "Enemy_C_BeamosLongRange cannot take a recolour: part of its grey is set in its materials, so the picture on the page would be wrong.";

function modList(over) {
  return {
    folder: "W/data",
    file: "custom_enemy_skins.json",
    version: "v1",
    problem: null,
    in_mod: [{ enemy: "Enemy_C_Anubis", name: "Old", saved: "same" }],
    ...(over || {})
  };
}

function modFor() {
  return modList({ enemies: [
    { enemy: "Enemy_C_Anubis", has: "Old", why: null },
    { enemy: "Enemy_C_BeamosLongRange", has: null, why: BEAMOS_WHY },
    { enemy: "Enemy_C_Leever", has: null, why: null }
  ] });
}

function refused(status, error) {
  return { ok: false, status, json: async () => ({ error }) };
}

function modBox() {
  const el = fakeEl("div");
  Object.defineProperty(el, "firstChild", { get() { return this.children[0]; } });
  el.removeChild = c => el.children.splice(el.children.indexOf(c), 1);
  return el;
}

function modCtx(answer) {
  const calls = [];
  const els = {
    "sk-use": fakeEl("button"),
    "sk-saved": Object.assign(fakeEl("select"), { value: "Moss" }),
    "sk-use-list": modBox(),
    "sk-in-mod": modBox(),
    "sk-mod-msg": { textContent: "", className: "" },
    "sk-mod-dirty": { hidden: true, textContent: "" }
  };
  let seen = null;
  const ctx = fresh({
    RC: { kindNames: { Enemy_C_Anubis: "Anubis (green)", Enemy_C_BeamosLongRange: "Beamos (long range)" } },
    document: { createElement: fakeEl, getElementById: id => els[id] || null, addEventListener() {} },
    IntersectionObserver: function (cb) {
      seen = cb;
      this.observe = () => {};
      this.disconnect = () => {};
    },
    fetch: async (url, opt) => {
      if (!url.startsWith("/api/skin/mod")) return png();
      const body = opt.method === "POST" ? JSON.parse(opt.body) : null;
      calls.push(body ? { post: body } : { get: url });
      return answer(url, body, calls.length);
    }
  });
  ctx.SK.saving = true;
  ctx.SK.mod = null;
  const card = { id: "sk-card" };
  els["sk-card"] = card;
  ctx.skInit();
  return { ctx, els, calls, show: () => seen([{ isIntersecting: true }]) };
}

const kidsText = el => (el.children || []).map(c => c.textContent);
const pickRows = els => els["sk-use-list"].children.slice(1);
const posts = calls => calls.filter(c => c.post).map(c => JSON.parse(JSON.stringify(c.post)));

test("feat: Use in the mod reads the chosen recolour, lists its custom enemies by the page's names with the id in the title, greys one that cannot with its reason beside it, and says what one wears now", async () => {
  const { els, calls } = modCtx(url => ok(url.includes("?recipe=") ? modFor() : modList()));
  els["sk-use"].fire("click");
  await tickOf();
  assert.deepEqual(calls, [{ get: "/api/skin/mod?recipe=Moss" }]);
  const list = els["sk-use-list"];
  assert.equal(list.hidden, false);
  assert.equal(list.children[0].textContent, "Use Moss in the mod for:");
  const rows = pickRows(els).map(r => ({ name: r.children[0].textContent, title: r.children[0].title, off: r.children[0].disabled, note: r.children[1].textContent }));
  assert.deepEqual(rows, [
    { name: "Anubis (green)", title: "Enemy_C_Anubis", off: false, note: "Wears Old now." },
    { name: "Beamos (long range)", title: "Enemy_C_BeamosLongRange", off: true, note: BEAMOS_WHY },
    { name: "Enemy_C_Leever", title: "Enemy_C_Leever", off: false, note: "" }
  ]);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.match(html, /<button id="sk-use" disabled>Use in the mod<\/button>/);
  const rules = html.match(/[^\n]*\.sk-mod-row[^{]*\{[^}]*\}/g);
  assert.match(rules.find(r => r.startsWith(".sk-mod-row .rc-msg")), /flex: 1 1 120px; min-width: 0; overflow-wrap: anywhere;/);
  assert.match(rules.find(r => r.startsWith(".sk-mod-row button:disabled")), /opacity: 0.5;/);
});

test("feat: an enemy that wears nothing is written at once with the version read, one that wears a recolour asks Replace it? first, and so does the server's own Replace question", async () => {
  let post = ok(modList({ version: "v2" }));
  const { ctx, els, calls } = modCtx((url, body) => (body ? post : ok(modFor())));
  await ctx.skUseClick();
  pickRows(els)[2].children[0].fire("click");
  await tickOf();
  assert.deepEqual(posts(calls), [{ op: "use", recipe: "Moss", enemy: "Enemy_C_Leever", version: "v1" }]);
  assert.equal(els["sk-use-list"].hidden, true);
  await ctx.skUseClick();
  pickRows(els)[0].children[0].fire("click");
  await tickOf();
  assert.equal(posts(calls).length, 1);
  assert.equal(typeof ctx.SK.ask, "function");
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls)[1], { op: "use", recipe: "Moss", enemy: "Enemy_C_Anubis", replace: true, version: "v1" });
  await ctx.skUseClick();
  post = refused(409, "Enemy_C_Leever wears \"Sand\" in the mod. Replace it with \"Moss\"?");
  pickRows(els)[2].children[0].fire("click");
  await tickOf();
  assert.equal(posts(calls).length, 3);
  assert.equal(typeof ctx.SK.ask, "function");
  assert.equal(els["sk-mod-msg"].textContent, "Enemy_C_Leever wears \"Sand\" in the mod. Replace it with \"Moss\"?");
  post = ok(modList());
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls)[3], { op: "use", recipe: "Moss", enemy: "Enemy_C_Leever", replace: true, version: "v1" });
});

test("feat: In the mod shows each enemy, its recolour and Take out, a newer saved one adds Update, a removed one says so with no Update, and Take out asks first", async () => {
  const listed = modList({ in_mod: [
    { enemy: "Enemy_C_Anubis", name: "Moss", saved: "same" },
    { enemy: "Enemy_C_Leever", name: "Sand", saved: "newer" },
    { enemy: "Enemy_C_PoeBig", name: "Ghost", saved: "gone" }
  ] });
  const { ctx, els, calls, show } = modCtx(() => ok(listed));
  show();
  await tickOf();
  assert.deepEqual(calls, [{ get: "/api/skin/mod" }]);
  const rows = els["sk-in-mod"].children;
  assert.deepEqual(rows.map(kidsText), [
    ["Anubis (green)", "Moss", "Take out"],
    ["Enemy_C_Leever", "Sand", "The saved one is newer.", "Update", "Take out"],
    ["Enemy_C_PoeBig", "Ghost", "The saved one was removed. The mod keeps its copy.", "Take out"]
  ]);
  assert.equal(rows[0].children[0].title, "Enemy_C_Anubis");
  rows[1].children[3].fire("click");
  await tickOf();
  assert.deepEqual(posts(calls), [{ op: "use", recipe: "Sand", enemy: "Enemy_C_Leever", replace: true, version: "v1" }]);
  els["sk-in-mod"].children[0].children[2].fire("click");
  assert.equal(posts(calls).length, 1);
  assert.equal(typeof ctx.SK.ask, "function");
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls)[1], { op: "take_out", enemy: "Enemy_C_Anubis", version: "v1" });
});

test("feat: a stale version reads the list again, says so, and sends nothing by itself", async () => {
  const { ctx, els, calls } = modCtx((url, body) => (body ? refused(409, STALE) : ok(modFor())));
  await ctx.skUseClick();
  pickRows(els)[2].children[0].fire("click");
  for (let i = 0; i < 5; i++) await tickOf();
  assert.deepEqual(calls.map(c => c.get || c.post.op), ["/api/skin/mod?recipe=Moss", "use", "/api/skin/mod?recipe=Moss"]);
  assert.equal(els["sk-mod-msg"].textContent, "The mod's file changed since the page read it, so the page read it again. Choose again.");
  assert.equal(els["sk-use-list"].hidden, false);
  assert.equal(ctx.SK.ask, null);
});

test("feat: a write says where it went and when it shows, every refusal shows the server's sentence, and the file's problem shows as it is", async () => {
  const dark = "custom enemy skins: Enemy_C_DarkLink cannot take a recolour: it wears the skins of Link.";
  let post = ok(modList({ folder: "C:/mods/ootrr/data" }));
  const none = "The folder has no custom_enemy_skins.json yet: Use in the mod makes it.";
  const nope = "No recolour named \"Nope\" is saved.";
  const { ctx, els } = modCtx((url, body) => (body ? post : url.includes("Nope") ? refused(404, nope) : ok(url.includes("?") ? modFor() : modList({ problem: none, in_mod: [] }))));
  await ctx.skReadMod("");
  assert.deepEqual(els["sk-in-mod"].children.map(c => [c.textContent, c.className]), [[none, "rc-msg bad"]]);
  await ctx.skUseClick();
  pickRows(els)[2].children[0].fire("click");
  await tickOf();
  assert.equal(els["sk-mod-msg"].textContent, "Written to C:/mods/ootrr/data. The colour shows after the next build of the mod.");
  assert.equal(els["sk-mod-msg"].className, "rc-msg ok");
  for (const [status, text] of [[422, dark], [404, "No recolour named \"Moss\" is saved."], [403, "the mod's recolours are changed from this program's own page only"]]) {
    await ctx.skUseClick();
    post = refused(status, text);
    pickRows(els)[2].children[0].fire("click");
    await tickOf();
    assert.deepEqual([els["sk-mod-msg"].textContent, els["sk-mod-msg"].className], [text, "rc-msg bad"]);
    assert.equal(ctx.SK.ask, null);
  }
  els["sk-saved"].value = "Nope";
  await ctx.skUseClick();
  assert.deepEqual([els["sk-mod-msg"].textContent, els["sk-mod-msg"].className, els["sk-use-list"].hidden], [nope, "rc-msg bad", true]);
});

test("feat: with unsaved changes to the recolour being used the card says the mod gets it as last saved", async () => {
  const { ctx, els } = modCtx(url => ok(url.includes("?") ? modFor() : modList()));
  ctx.SK.name = "Moss";
  ctx.SK.parts.push(part());
  ctx.skRelease();
  assert.equal(els["sk-mod-dirty"].hidden, true);
  await ctx.skUseClick();
  assert.deepEqual([els["sk-mod-dirty"].hidden, els["sk-mod-dirty"].textContent], [false, "The mod gets Moss as last saved."]);
  ctx.SK.savedKey = ctx.skSnap();
  ctx.skRelease();
  ctx.skHistUi();
  assert.equal(els["sk-mod-dirty"].hidden, true);
  ctx.SK.parts[0].to = "#123123";
  ctx.skRelease();
  assert.equal(els["sk-mod-dirty"].hidden, false);
  els["sk-saved"].value = "Rust";
  els["sk-saved"].fire("change");
  assert.equal(els["sk-mod-dirty"].hidden, true);
});

test("feat: while the list is read the buttons are off and the card says so, a late answer for another recolour is dropped, and a second press sends nothing", async () => {
  const gates = [];
  const { ctx, els, calls } = modCtx(() => {
    const g = later();
    gates.push(g);
    return g.p;
  });
  els["sk-use"].fire("click");
  els["sk-use"].fire("click");
  assert.equal(calls.length, 1);
  assert.equal(els["sk-use"].disabled, true);
  assert.equal(els["sk-mod-msg"].textContent, "Reading which custom enemies can wear Moss. The first read takes about 3 seconds.");
  els["sk-saved"].value = "Rust";
  els["sk-saved"].fire("change");
  assert.equal(els["sk-use"].disabled, false);
  els["sk-use"].fire("click");
  assert.deepEqual(calls.map(c => c.get), ["/api/skin/mod?recipe=Moss", "/api/skin/mod?recipe=Rust"]);
  gates[0].go(ok(modFor()));
  await tickOf();
  assert.equal(els["sk-use-list"].hidden, true);
  assert.equal(els["sk-use"].disabled, true);
  gates[1].go(ok(modFor()));
  await tickOf();
  assert.equal(els["sk-use-list"].children[0].textContent, "Use Rust in the mod for:");
  const b = pickRows(els)[2].children[0];
  b.fire("click");
  b.fire("click");
  assert.equal(posts(calls).length, 1);
  assert.equal(pickRows(els)[2].children[0].disabled, true);
  assert.equal(els["sk-use"].disabled, true);
  ctx.skReadMod("");
  assert.equal(calls.length, 3);
  gates[2].go(ok(modList()));
  await tickOf();
  assert.deepEqual(calls.map(c => c.get || c.post.op), ["/api/skin/mod?recipe=Moss", "/api/skin/mod?recipe=Rust", "use", "/api/skin/mod"]);
  gates[3].go(ok(modList()));
  await tickOf();
  assert.equal(els["sk-use"].disabled, false);
  assert.equal(els["sk-mod-msg"].textContent, "Written to W/data. The colour shows after the next build of the mod.");
});

test("feat: an empty mod list, a recolour no custom enemy can wear and no recolour picked each say so in one line", async () => {
  const { ctx, els, calls } = modCtx(() => ok(modList({ in_mod: [], enemies: [] })));
  await ctx.skReadMod("");
  assert.deepEqual(els["sk-in-mod"].children.map(c => c.textContent), ["No custom enemy wears a recolour in the mod."]);
  await ctx.skUseClick();
  assert.deepEqual(els["sk-use-list"].children.map(c => c.textContent), ["No custom enemy can wear Moss."]);
  els["sk-saved"].value = "";
  assert.equal(ctx.skUseClick(), false);
  assert.equal(els["sk-mod-msg"].textContent, "Pick a saved recolour first.");
  assert.equal(calls.length, 2);
});

test("feat: In the mod is read again after a save or a removal of a saved recolour, and Use in the mod is off while saving is off", async () => {
  const { ctx, els, calls } = modCtx(() => ok(modList()));
  ctx.SK.saving = false;
  ctx.skRenderSaved();
  assert.equal(els["sk-use"].disabled, true);
  await ctx.skLoadRecipes();
  assert.equal(els["sk-use"].disabled, false);
  ctx.SK.parts.push(part());
  ctx.skRelease();
  ctx.SK.name = "Moss";
  await ctx.skSave(false, false);
  await tickOf();
  await ctx.skRemoveRecipe("Moss");
  await tickOf();
  assert.deepEqual(calls, [{ get: "/api/skin/mod" }, { get: "/api/skin/mod" }]);
});

test("bug: a question of the mod list sends the version of the list it was asked on, names both recolours, and a read of the list or another pick closes it", async () => {
  let post = ok(modList({ version: "v3" }));
  const { ctx, els, calls } = modCtx((url, body) => (body ? post : ok(url.includes("?") ? modFor() : modList())));
  const ask = () => [typeof ctx.SK.ask, els["sk-ask-text"].textContent];
  els["sk-ask"] = { hidden: true };
  els["sk-ask-text"] = { textContent: "" };
  await ctx.skUseClick();
  pickRows(els)[0].children[0].fire("click");
  assert.deepEqual(ask(), ["function", "Anubis (green) wears Old in the mod. Replace it with Moss?"]);
  ctx.SK.mod = Object.assign({}, ctx.SK.mod, { version: "v2" });
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls), [{ op: "use", recipe: "Moss", enemy: "Enemy_C_Anubis", replace: true, version: "v1" }]);
  await ctx.skReadMod("");
  els["sk-in-mod"].children[0].children[2].fire("click");
  assert.equal(typeof ctx.SK.ask, "function");
  ctx.SK.mod = Object.assign({}, ctx.SK.mod, { version: "v2" });
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls)[1], { op: "take_out", enemy: "Enemy_C_Anubis", version: "v1" });
  await ctx.skReadMod("");
  els["sk-in-mod"].children[0].children[2].fire("click");
  await ctx.skReadMod("");
  assert.equal(ctx.SK.ask, null);
  await ctx.skUseClick();
  pickRows(els)[0].children[0].fire("click");
  els["sk-saved"].value = "Rust";
  els["sk-saved"].fire("change");
  assert.equal(ctx.SK.ask, null);
  els["sk-saved"].value = "Moss";
  ctx.skRemoveClick();
  await ctx.skReadMod("");
  els["sk-saved"].fire("change");
  assert.equal(typeof ctx.SK.ask, "function");
  ctx.skAskDone(false);
  await ctx.skUseClick();
  post = refused(409, "Enemy_C_Leever wears \"Sand\" in the mod. Replace it with \"Moss\"?");
  pickRows(els)[2].children[0].fire("click");
  await tickOf();
  assert.equal(typeof ctx.SK.ask, "function");
  ctx.SK.mod = Object.assign({}, ctx.SK.mod, { version: "v5" });
  post = ok(modList());
  await ctx.skAskDone(true);
  assert.deepEqual(posts(calls)[3], { op: "use", recipe: "Moss", enemy: "Enemy_C_Leever", replace: true, version: "v1" });
});

test("bug: picking another saved recolour while the plain list is read keeps its answer, and a save during a read for a recolour reads again for it", async () => {
  const gates = [];
  const { ctx, els, calls } = modCtx(() => {
    const g = later();
    gates.push(g);
    return g.p;
  });
  ctx.skReadMod("");
  els["sk-saved"].value = "Rust";
  els["sk-saved"].fire("change");
  gates[0].go(ok(modList()));
  await tickOf();
  assert.deepEqual(els["sk-in-mod"].children.map(kidsText), [["Anubis (green)", "Old", "Take out"]]);
  els["sk-use"].fire("click");
  await ctx.skRemoveRecipe("Old");
  assert.deepEqual(calls.map(c => c.get), ["/api/skin/mod", "/api/skin/mod?recipe=Rust", "/api/skin/mod?recipe=Rust"]);
  gates[1].go(ok(modList()));
  gates[2].go(ok(modFor()));
  await tickOf();
  assert.equal(els["sk-use-list"].children[0].textContent, "Use Rust in the mod for:");
  els["sk-use"].fire("click");
  ctx.SK.parts.push(part());
  ctx.skRelease();
  ctx.SK.name = "Moss";
  await ctx.skSave(false, false);
  assert.deepEqual(calls.slice(3).map(c => c.get), ["/api/skin/mod?recipe=Rust", "/api/skin/mod?recipe=Rust"]);
});

test("bug: without --longshot-mod the read of the mod says saving is off, as the saved list does, and another 404 shows the server's sentence", async () => {
  let answer = refused(404, "requires --longshot-mod");
  const { ctx, els } = modCtx(() => answer);
  await ctx.skReadMod("");
  assert.deepEqual([els["sk-mod-msg"].textContent, els["sk-mod-msg"].className], ["Saving is off: DevTools was started without --longshot-mod.", "rc-msg bad"]);
  answer = refused(404, "no enemy data folder found");
  await ctx.skReadMod("");
  assert.equal(els["sk-mod-msg"].textContent, "no enemy data folder found");
});
