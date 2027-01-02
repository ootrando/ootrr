import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const src = fs.readFileSync(path.resolve(here, "..", "fight.js"), "utf8");

function makeDom() {
  const ids = new Map();
  const mk = (tag, ns) => {
    const node = {
      tagName: String(tag).toUpperCase(), namespaceURI: ns || "", children: [], style: {}, dataset: {}, attributes: {},
      className: "", textContent: "", title: "", disabled: false, tabIndex: 0, listeners: {},
      setAttribute(k, v) { node.attributes[k] = String(v); },
      addEventListener(t, fn) { (node.listeners[t] = node.listeners[t] || []).push(fn); },
      fire(t, ev) { for (const fn of node.listeners[t] || []) fn(Object.assign({ target: node, key: "", stopPropagation() {}, preventDefault() {} }, ev || {})); },
      append(...kids) { for (const k of kids) if (k !== null && k !== undefined) { node.children.push(k); k.parentNode = node; } },
      replaceChildren(...kids) { node.children = []; node.append(...kids); },
      remove() { if (node.parentNode) node.parentNode.children = node.parentNode.children.filter(k => k !== node); },
      contains(x) { for (let n = x; n; n = n.parentNode) if (n === node) return true; return false; },
      closest(sel) { for (let n = node; n; n = n.parentNode) if ((" " + n.className + " ").includes(" " + sel.slice(1) + " ")) return n; return null; },
      getBoundingClientRect() { return { left: 0, top: 0 }; }
    };
    let html = "";
    Object.defineProperty(node, "innerHTML", { get: () => html, set: v => { html = v; node.parsedHtml = true; } });
    return node;
  };
  const root = mk("div");
  ids.set("ft-root", root);
  const dom = { hit: null };
  const doc = {
    createElement: t => mk(t),
    createElementNS: (ns, t) => mk(t, ns),
    getElementById: id => ids.get(id) || null,
    elementFromPoint: () => dom.hit
  };
  return { doc, root, dom };
}

function walk(n, out = []) {
  for (const c of (n && n.children) || []) { out.push(c); walk(c, out); }
  return out;
}

function textOf(n) {
  if (!n || typeof n !== "object") return String(n || "");
  return String(n.textContent || "") + (n.children || []).map(textOf).join(" ");
}

const reply = a => ({ ok: a.status === 200, status: a.status, json: async () => a.body });

function load(answer, route, tries, live) {
  const { doc, root, dom } = makeDom();
  doc.activeElement = { tagName: "BODY" };
  const hashes = [], calls = [], globals = {}, gets = [], timers = [];
  const win = {};
  const ctx = {
    console, Math, Number, String, Array, Object, Promise, Error, JSON, Set, Map, URLSearchParams,
    document: doc, window: win,
    addEventListener(t, fn) { (globals[t] = globals[t] || []).push(fn); },
    removeEventListener(t, fn) { globals[t] = (globals[t] || []).filter(f => f !== fn); },
    setTimeout(fn, ms) { const t = { fn, ms, on: true }; timers.push(t); return t; },
    clearTimeout(t) { if (t) t.on = false; },
    fetch: async (url, opts) => {
      if (!opts && url === "/api/behavior/try") {
        gets.push(url);
        return reply(tries ? await tries() : { status: 404, body: { error: "not found" } });
      }
      if (!opts && url === "/api/behavior/enemies") {
        if (live) {
          const custom = await live(url, null);
          if (custom) return reply(custom);
        }
        return reply({ status: 404, body: { error: "not found" } });
      }
      if (opts && (url === "/api/recolor/game" || url === "/api/behavior/live" || url === "/api/behavior/create")) {
        if (live) {
          const body = JSON.parse(opts.body);
          const custom = await live(url, body);
          if (custom) { calls.push({ url, body }); return reply(custom); }
        }
        return reply({ status: 404, body: { error: "not found" } });
      }
      if (!opts) return reply(answer);
      const body = JSON.parse(opts.body), recipe = body.recipe;
      calls.push({ url, recipe, body });
      return reply(await (route ? route(url, recipe) : ok(view())));
    }
  };
  win.DevTools = { currentTab: () => "actor_mod", currentSub: () => "behavior", syncHash: p => hashes.push(win.FightStudio.getHashParams() + (p ? " push" : "")) };
  vm.createContext(ctx);
  vm.runInContext(src, ctx, { filename: "fight.js" });
  ctx.FT = vm.runInContext("FT", ctx);
  Object.defineProperty(ctx, "globals", { value: globals, enumerable: false });
  return { ctx, root, win, hashes, calls, globals, dom, doc, gets, timers };
}

const G = id => ({ class: "C_" + id, guid: "g" + id });
const field = (over) => ({ key: "k", name: "Frames", unit: "frames", value: 40, choices: [], read_only: null, fixed: null, not_tried: true, tried: "no", note: null, set: null, ...(over || {}) });
const exit = (name, label, to, over) => ({ name, label, to, open: false, locked: null, ...(over || {}) });
const card = (id, kind, title, exits, over) => ({ id, kind, title, says: "Does " + title, no_name: false, game_name: "G_" + id, card: null, node: G(id), nodes: [1], exits: exits.map(e => (e.edge === undefined ? { ...e, edge: { node: G(id), exit: e.name } } : e)), fields: [], linked: true, fixed: null, open: null, remove: { ok: true, node: G(id), reason: null }, add_exit: null, ...(over || {}) });
const DEG = Math.PI / 180;
const angle = () => field({ key: "angle", name: "Angle", unit: "°", value: 10, not_tried: false, scale: DEG, set: { in: "fight:F", node: G("q"), value: "Range" } });

function view(over) {
  return {
    format: 1, enemy: "Enemy_X", base: "Enemy_Y", enemy_name: "Test Foe",
    levels: [
      {
        id: "fight", title: "Fight", graph: "fight:F",
        start: { name: "", label: "Start", to: "q", open: false, edge: { from: "start" }, locked: null },
        cards: [
          card("q", "question", "Is it near?", [exit("a", "yes", "hit"), exit("b", "no", "idle")], { fields: [angle()] }),
          card("hit", "action", "Hit", [exit("done", "done", "end")], { open: "inner" }),
          card("idle", "action", "Idle", [exit("done", "done", "rest")]),
          card("rest", "wait", "Rest", [exit("done", "done", "end")], { fields: [field()] }),
          card("lost", "action", "Lonely", [exit("done", "done", "end")], { linked: false }),
          card("lost2", "action", "Lonely too", [exit("done", "done", "rest")], { linked: false })
        ],
        folded: [{ name: "QueryThing", says: "", class: "QueryThing", no_name: true, count: 1, nodes: [9] }]
      },
      {
        id: "inner", title: "Inside the hit", graph: "action:Hit",
        start: { name: "", label: "The hit begins", to: "all", open: false, edge: null, locked: "Kept as is." },
        cards: [
          card("all", "all", "Together", [exit("#0", "a", "x1"), exit("#1", "b", "x2"), exit("#2", "c", "x3"), exit("done", "done", "end", { locked: "Goes on by itself.", edge: null })]),
          card("x1", "action", "One", []),
          card("x2", "action", "Two", []),
          card("x3", "modifier", "ExecuteSomethingRaw", [], { no_name: true, says: "from frame 21 on", fields: [field({ name: "From", value: 21 })] })
        ],
        folded: []
      }
    ],
    swing_error: null,
    addable: {
      checked_animations: true,
      cards: [
        { card: "turn_to_link", name: "Turn to Link", kind: "action", says: "Turn on the spot", usable: true, reason: null, tested: false, fields: [] },
        { card: "run_to_link", name: "Run to Link", kind: "action", says: "Run until he is close", usable: false, reason: "He has no animation for it (Run).", tested: false, fields: [] },
        { card: "wait_frames", name: "Wait", kind: "wait", says: "Stand and do nothing", usable: true, reason: null, tested: true, fields: [] }
      ]
    },
    changes: ["In the fight: one thing changed."],
    refusal: null,
    ...(over || {})
  };
}

const val = (name, unit, file, paths, over) => ({ name, unit, value: 4, base: 4, changed: false, not_tried: true, tried: "no", scale: 1, set: { file, paths }, read_only: null, ...(over || {}) });
const OVR = () => ({
  id: "overview", title: "Overview", error: null,
  states: [
    { id: "appears", title: "He appears", kind: "lock", says: "The map loads.", open: null, values: [], read_only: [] },
    { id: "waiting", title: "Waiting", kind: "wait", says: "Stands still.", open: null, values: [], read_only: [{ name: "Game's name", text: "Wait" }] },
    { id: "fight", title: "Fight", kind: "act", says: "What he does.", open: "fight", values: [], read_only: [] },
    { id: "dying", title: "Dying", kind: "lock", says: "His life is gone.", open: null, values: [val("Life", "", "LifeParameters", ["MaxLife"], { value: 1, base: 1 })], read_only: [{ name: "Opening this card", text: "later version" }] }
  ],
  arrows: [
    { id: "begins", from: "appears", to: "waiting", title: null, says: null, values: [], read_only: [] },
    { id: "notices", from: "waiting", to: "fight", title: "Notices Link", says: "Waiting goes to Fight.", values: [val("Sees up to", "m above", "PerceptionReceiverParam", ["S/Max", "S/CloseMax"]), val("Gives up after", "", "GeneralCounterRef", ["C/Counter"], { value: 30, base: 30, read_only: "Not written yet." })], read_only: [] },
    { id: "loses", from: "fight", to: "waiting", title: "Loses Link", says: "Fight goes back.", values: [val("Or below him by", "m below", "PerceptionReceiverParam", ["S/Min", "S/CloseMin"], { scale: -1 })], read_only: [{ name: "Link leaves the room", text: "in dungeons" }] }
  ]
});
const withOv = over => view({ overview: OVR(), ...(over || {}) });
const recipe = changes => ({ format: 1, enemy: "Enemy_X", base: "Enemy_Y", changes: changes || [] });
const ok = (v, r) => ({ status: 200, body: { view: v, recipe: r || recipe() } });

function overlap(a, b) {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

test("feat: the layout puts no two cards on one another and every link joins two cards", () => {
  const { ctx } = load(ok(view()));
  for (const lv of view().levels) {
    const lay = ctx.ftLayout(lv);
    const boxes = [...lay.box.entries()];
    assert.equal(boxes.length, lv.cards.length + 2, lv.id);
    for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) assert.ok(!overlap(boxes[i][1], boxes[j][1]), `${lv.id}: ${boxes[i][0]} covers ${boxes[j][0]}`);
    const want = ctx.ftNodes(lv).flatMap(n => (n.exits || []).filter(e => e.to).map(e => n.id + ">" + e.to)).sort();
    assert.deepEqual(lay.edges.map(e => e.from + ">" + e.to).sort(), want, lv.id);
    for (const e of lay.edges) {
      const a = lay.box.get(e.from), b = lay.box.get(e.to);
      assert.ok(a && b, e.from + ">" + e.to);
      assert.equal(e.a[0], a.x + a.w);
      assert.ok(e.a[1] > a.y && e.a[1] < a.y + a.h, "exit inside its card " + e.from);
      assert.equal(e.b[0], b.x);
      assert.ok(e.b[1] > b.y && e.b[1] < b.y + b.h, "entry inside its card " + e.to);
    }
  }
});

test("feat: cards run left to right from Start, and a card nothing leads to sits apart and says so", async () => {
  const { ctx, root } = load(ok(view()));
  const lay = ctx.ftLayout(view().levels[0]);
  for (const e of lay.edges) if (!["lost", "lost2"].includes(e.from)) assert.ok(lay.box.get(e.to).x > lay.box.get(e.from).x, e.from + ">" + e.to);
  const main = ["start", "q", "hit", "idle", "rest", "end"].map(id => lay.box.get(id));
  const bottom = Math.max(...main.map(b => b.y + b.h));
  for (const id of lay.loose) assert.ok(lay.box.get(id).y > bottom, id);
  assert.equal(lay.loose.join(), "lost,lost2");
  await ctx.ftOpen();
  const cardEl = walk(root).find(n => n.dataset && n.dataset.id === "lost");
  assert.match(textOf(cardEl), /does not run/);
  assert.doesNotMatch(textOf(root), /Nothing leads to these cards, so they do not run/);
});

test("feat: the address keeps the level and the selected card, and reading it back gives the same view", async () => {
  const a = load(ok(view()));
  await a.ctx.ftOpen();
  const hit = walk(a.root).find(n => n.dataset && n.dataset.id === "hit");
  const open = walk(hit).find(n => n.className === "ft-openbtn");
  open.fire("click");
  assert.equal(a.ctx.FT.level, "inner");
  const x3 = walk(a.root).find(n => n.dataset && n.dataset.id === "x3");
  x3.fire("click");
  const p = a.win.FightStudio.getHashParams();
  assert.equal(p, "level=inner&card=x3");
  assert.equal(a.hashes.at(-1), "level=inner&card=x3 push");
  const b = load(ok(view()));
  await b.win.FightStudio.applyHash(new URLSearchParams(p));
  assert.equal(b.ctx.FT.level, "inner");
  assert.equal(b.ctx.FT.card, "x3");
  assert.equal(b.win.FightStudio.getHashParams(), p);
  assert.match(textOf(b.ctx.FT.ui.side), /ExecuteSomethingRaw/);
  const back = walk(b.ctx.FT.ui.bar).find(n => n.tagName === "BUTTON" && n.textContent === "Fight");
  back.fire("click");
  assert.equal(b.win.FightStudio.getHashParams(), "level=fight");
});

test("feat: a selected card shows its values with units, not tried, its notes and its game nodes folded away", async () => {
  const { ctx, win } = load(ok(view()));
  await win.FightStudio.applyHash(new URLSearchParams("level=fight&card=rest"));
  const side = textOf(ctx.FT.ui.side);
  assert.match(side, /Frames \(frames\)/);
  assert.match(side, /not tried/);
  const fold = walk(ctx.FT.ui.side).find(n => n.tagName === "DETAILS");
  assert.match(textOf(fold), /C_rest grest/);
  const outside = walk(ctx.FT.ui.side).filter(n => !walk(fold).includes(n) && n !== fold).map(n => n.textContent).join(" ");
  assert.doesNotMatch(outside, /C_rest|G_rest/);
  await win.FightStudio.applyHash(new URLSearchParams("level=inner&card=all"));
  assert.match(textOf(ctx.FT.ui.side), /Goes on by itself\./);
});

test("feat: with no card selected the fight level's panel says the enemy's values are on the Overview and holds none of them", async () => {
  const { ctx } = load(ok(withOv()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const side = textOf(ctx.FT.ui.side);
  assert.match(side, /Test Foe/);
  assert.match(side, /Sight distance, sight angle, stuns, and Max HP live on the Overview tab\./);
  assert.doesNotMatch(side, /Sees up to|Life/);
  assert.ok(!walk(ctx.FT.ui.side).some(n => n.tagName === "INPUT"));
  assert.match(side, /In the fight: one thing changed\./);
});

test("feat: a refusal and a swing error from the server are shown, and a change that changed nothing shows no note", async () => {
  const { ctx } = load(ok(view({ refusal: { kind: "no_match", change: 2, card: null, exit: null, count: 0, text: "No node matches." }, notes: [{ change: 0, text: "Kept the old value." }], swing_error: "The swing file is odd." })));
  await ctx.ftOpen();
  const notes = textOf(ctx.FT.ui.notes);
  assert.match(notes, /Refused \(change 3\): No node matches\./);
  assert.doesNotMatch(notes, /Kept the old value|Note on change/);
  assert.match(notes, /Attack graph unavailable: The swing file is odd\./);
  assert.doesNotMatch(notes, /Read only for now|Editing comes next/);
});

test("feat: a recipe the server refuses before any view is shown as its refusal", async () => {
  const { ctx } = load({ status: 422, body: { refusal: { kind: "format", change: null, text: "Format 2 is not known." } } });
  await ctx.ftOpen();
  assert.match(textOf(ctx.FT.ui.notes), /Refused: Format 2 is not known\./);
});

test("feat: a name missing from the names file shows the game's name tagged no name yet", async () => {
  const { ctx, root } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=inner"));
  const el = walk(root).find(n => n.dataset && n.dataset.id === "x3");
  assert.match(textOf(el), /ExecuteSomethingRaw/);
  assert.match(textOf(el), /no name yet/);
  assert.match(textOf(el), /from frame 21 on/);
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  assert.match(textOf(ctx.FT.ui.side), /QueryThing/);
  assert.match(textOf(walk(ctx.FT.ui.side).find(n => n.tagName === "DETAILS" && /Hidden engine nodes/.test(textOf(n)))), /unnamed/);
});

test("feat: text from the server is never read as HTML", async () => {
  const v = view({ changes: ["<img src=x onerror=alert(1)>"], enemy_name: "<b>Foe</b>" });
  v.levels[0].cards[1].title = "<script>bad()</script>";
  const { ctx, root } = load(ok(v));
  await ctx.ftOpen();
  const all = walk(root);
  assert.ok(all.every(n => !n.parsedHtml));
  assert.ok(all.some(n => n.textContent === "<script>bad()</script>"));
  assert.ok(all.some(n => n.textContent === "<img src=x onerror=alert(1)>"));
  assert.doesNotMatch(src, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function/);
});

const flush = async () => { for (let i = 0; i < 6; i++) await new Promise(r => setImmediate(r)); };
const byId = (root, id) => walk(root).find(n => n.dataset && n.dataset.id === id);
const button = (root, text) => walk(root).find(n => n.tagName === "BUTTON" && textOf(n).trim() === text) || walk(root).find(n => n.tagName === "BUTTON" && textOf(n).trim().startsWith(text));
const pins = (root, id) => walk(byId(root, id)).filter(n => /ft-out/.test(n.className));
const fireAll = (g, t, ev) => { for (const fn of [...(g[t] || [])]) fn({ type: t, ...ev }); };
const later = () => { let done; const p = new Promise(r => { done = r; }); return { p, done }; };
const plain = v => JSON.parse(JSON.stringify(v));
const linkQ = (exit, to) => ({ op: "link", in: "fight:F", from: G("q"), exit, to });
const key = (ctx, k, target) => fireAll(ctx.globals, "keydown", { key: k, ctrlKey: true, target: target || ctx.FT.ui.root, preventDefault() {} });

test("feat: a value the server leaves to fill shows as the server sent it", async () => {
  const v = view();
  v.levels[1].cards[3].says = "from frame {From} on";
  const { ctx, root } = load(ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=inner"));
  assert.match(textOf(byId(root, "x3")), /from frame \{From\} on/);
});

test("feat: linking an exit from the details panel sends one link and draws the server's answer", async () => {
  const { ctx, calls } = load(ok(view()), () => ok(view({ changes: ["Answer drawn."] })));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=q"));
  const sel = walk(ctx.FT.ui.side).find(n => n.tagName === "SELECT");
  assert.equal(sel.value, "hit");
  sel.value = "end";
  sel.fire("change");
  await flush();
  assert.deepEqual(calls.map(c => c.url), ["/api/behavior/check"]);
  assert.deepEqual(plain(calls[0].recipe.changes), [linkQ("a", "end")]);
  assert.deepEqual(plain(ctx.FT.recipe.changes), [linkQ("a", "end")]);
  assert.match(textOf(ctx.FT.ui.side), /Answer drawn\./);
});

test("feat: a drag from an exit's pin to a card links them, and a drop on empty space adds a card linked to that exit in one step", async () => {
  const { ctx, root, calls, globals, dom } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&untested=1"));
  pins(root, "q")[0].fire("pointerdown", { clientX: 10, clientY: 10 });
  fireAll(globals, "pointermove", { clientX: 200, clientY: 90 });
  dom.hit = walk(byId(root, "rest")).find(n => n.className === "ft-says");
  fireAll(globals, "pointerup", { clientX: 200, clientY: 90 });
  await flush();
  assert.deepEqual(plain(calls[0].recipe.changes), [linkQ("a", G("rest"))]);
  pins(ctx.FT.ui.root, "q")[1].fire("pointerdown", { clientX: 10, clientY: 10 });
  fireAll(globals, "pointermove", { clientX: 300, clientY: 200 });
  dom.hit = ctx.FT.ui.canvas;
  fireAll(globals, "pointerup", { clientX: 300, clientY: 200 });
  assert.equal(calls.length, 1);
  assert.match(textOf(ctx.FT.ui.side), /Add card/);
  assert.match(textOf(ctx.FT.ui.side), /Connects after “no” of “Is it near\?”/);
  button(ctx.FT.ui.side, "Turn to Link").fire("click");
  await flush();
  assert.equal(calls.length, 2);
  assert.deepEqual(plain(calls[1].recipe.changes), [linkQ("a", G("rest")), { op: "add", in: "fight:F", id: "turn", card: "turn_to_link" }, linkQ("b", "turn")]);
  assert.deepEqual(plain(calls[1].recipe.layout), { fight: { turn: [300, 200] } });
});

test("feat: clicking a wire unlinks it on the page only: red, Save off naming it, and in no request", async () => {
  const { ctx, root, calls, globals } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  assert.match(textOf(ctx.FT.ui.bar), /No changes since the last save\./);
  const wire = walk(ctx.FT.ui.canvas).find(n => n.ftEdge && n.ftEdge.from === "q" && n.ftEdge.exit === "b");
  ctx.FT.ui.stage.fire("pointerdown", { target: wire, clientX: 5, clientY: 5 });
  fireAll(globals, "pointerup", { clientX: 5, clientY: 5 });
  assert.equal(calls.length, 0);
  assert.match(pins(ctx.FT.ui.root, "q")[1].className, /ft-open/);
  assert.ok(!walk(ctx.FT.ui.canvas).some(n => n.ftEdge && n.ftEdge.from === "q" && n.ftEdge.exit === "b"));
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  assert.match(textOf(ctx.FT.ui.bar), /Link the exit “no” of “Is it near\?” before you save\./);
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=q"));
  const input = walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  input.value = "20";
  input.fire("change");
  await flush();
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0].recipe.changes.map(c => c.op), ["set"]);
  assert.equal(ctx.FT.open.length, 1);
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  const picks = walk(ctx.FT.ui.side).filter(n => n.tagName === "SELECT");
  assert.deepEqual(picks.map(p => p.value), ["hit", ""]);
  assert.match(pins(root, "q")[1].className, /ft-open/);
});

test("feat: Add card lists only cards tried in the game unless the address says untested=1, and an unusable card is off with its reason", async () => {
  const { ctx, win, calls } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  button(ctx.FT.ui.bar, "Add card").fire("click");
  let side = textOf(ctx.FT.ui.side);
  assert.match(side, /Wait/);
  assert.doesNotMatch(side, /Turn to Link|Run to Link|untested/);
  await win.FightStudio.applyHash(new URLSearchParams("level=fight&untested=1"));
  assert.equal(win.FightStudio.getHashParams(), "level=fight&untested=1");
  side = textOf(ctx.FT.ui.side);
  assert.match(side, /Turn to Link\s+untested/);
  const run = button(ctx.FT.ui.side, "Run to Link");
  assert.ok(run.disabled);
  assert.match(textOf(run), /He has no animation for it \(Run\)\./);
  run.fire("click");
  assert.equal(calls.length, 0);
  button(ctx.FT.ui.side, "Wait").fire("click");
  await flush();
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "add", in: "fight:F", id: "wait", card: "wait_frames" }]);
});

test("feat: taking a card out sends its own remove, and a card the user added that nothing leads to leaves with every change naming it", async () => {
  const { ctx, root, calls } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  walk(byId(root, "idle")).find(n => n.className === "ft-del").fire("click");
  await flush();
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "remove", in: "fight:F", node: G("idle") }]);
  const v = view();
  v.levels[0].cards.push(card("turn", "action", "Turn to Link", [], { card: "turn_to_link", node: "turn", linked: false, remove: { ok: false, node: "turn", reason: "Not in a row." } }));
  v.levels[0].cards[2].remove = { ok: false, node: G("idle"), reason: "He runs it from elsewhere." };
  const other = { op: "set", in: "fight:F", node: G("q"), value: "Range", to: 1 };
  const rec = { ...recipe([{ op: "add", in: "fight:F", id: "turn", card: "turn_to_link" }, other, { op: "set", in: "fight:F", node: "turn", value: "speed", to: 2 }]), layout: { fight: { turn: [5, 5], q: [1, 1] } } };
  const b = load(ok(v, rec));
  await b.ctx.ftApplyHash(new URLSearchParams("level=fight&card=idle"));
  assert.match(textOf(b.ctx.FT.ui.side), /Locked: He runs it from elsewhere\./);
  assert.ok(!walk(byId(b.root, "idle")).some(n => n.className === "ft-del"));
  await b.ctx.ftApplyHash(new URLSearchParams("level=fight&card=turn"));
  button(b.ctx.FT.ui.side, "Remove card").fire("click");
  await flush();
  assert.deepEqual(plain(b.calls[0].recipe.changes), [other]);
  assert.deepEqual(plain(b.calls[0].recipe.layout), { fight: { q: [1, 1] } });
});

test("feat: a value is sent in the game's unit when left, and a second change of the same value replaces the first", async () => {
  const { ctx, calls } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=q"));
  const input = () => walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  assert.equal(input().value, "10");
  input().value = "20";
  input().fire("change");
  await flush();
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "set", in: "fight:F", node: G("q"), value: "Range", to: 20 * DEG }]);
  input().value = "30";
  input().fire("keydown", { key: "Enter" });
  input().fire("change");
  await flush();
  assert.deepEqual(plain(ctx.FT.recipe.changes), [{ op: "set", in: "fight:F", node: G("q"), value: "Range", to: 30 * DEG }]);
  input().value = "abc";
  input().fire("change");
  await flush();
  assert.equal(calls.length, 2);
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=rest"));
  assert.ok(!walk(ctx.FT.ui.side).some(n => n.tagName === "INPUT"));
});

test("feat: a second link of the same exit replaces the first, unless a change between them names a card it links to", async () => {
  const { ctx } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftLinkTo("fight", "q", "a", "idle");
  await ctx.ftLinkTo("fight", "q", "a", "rest");
  assert.deepEqual(plain(ctx.FT.recipe.changes), [linkQ("a", G("rest"))]);
  await ctx.ftAddCard({ level: "fight" }, view().addable.cards[2]);
  const v = view();
  v.levels[0].cards.push(card("wait", "wait", "Wait", [], { card: "wait_frames", node: "wait", linked: false }));
  ctx.FT.view = v;
  await ctx.ftLinkTo("fight", "q", "a", "wait");
  assert.deepEqual(plain(ctx.FT.recipe.changes), [linkQ("a", G("rest")), { op: "add", in: "fight:F", id: "wait", card: "wait_frames" }, linkQ("a", "wait")]);
});

test("feat: Undo returns the exact earlier recipe and Redo the later one, also by Ctrl+Z and Ctrl+Y, but not while typing", async () => {
  const { ctx, calls } = load(ok(view()), () => ok(view({ changes: ["after " + calls.length] })));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const r0 = plain(ctx.FT.recipe), v0 = ctx.FT.view;
  await ctx.ftLinkTo("fight", "q", "a", "end");
  const r1 = plain(ctx.FT.recipe), v1 = ctx.FT.view;
  await ctx.ftSetField(angle(), 5);
  const r2 = plain(ctx.FT.recipe);
  ctx.ftMove("fight", "q", [7, 8]);
  const r3 = plain(ctx.FT.recipe);
  assert.deepEqual(r3.layout, { fight: { q: [7, 8] } });
  button(ctx.FT.ui.bar, "Undo").fire("click");
  assert.deepEqual(plain(ctx.FT.recipe), r2);
  key(ctx, "z");
  assert.deepEqual(plain(ctx.FT.recipe), r1);
  assert.equal(ctx.FT.view, v1);
  key(ctx, "z", { tagName: "INPUT" });
  assert.deepEqual(plain(ctx.FT.recipe), r1);
  key(ctx, "z");
  assert.deepEqual(plain(ctx.FT.recipe), r0);
  assert.equal(ctx.FT.view, v0);
  assert.ok(button(ctx.FT.ui.bar, "Undo").disabled);
  key(ctx, "y");
  assert.deepEqual(plain(ctx.FT.recipe), r1);
  button(ctx.FT.ui.bar, "Redo").fire("click");
  assert.deepEqual(plain(ctx.FT.recipe), r2);
  key(ctx, "y");
  assert.deepEqual(plain(ctx.FT.recipe), r3);
  assert.equal(calls.length, 2);
});

test("feat: a refused edit is taken back: the recipe and drawing stay and the server's words are shown", async () => {
  const answers = [
    ok(view({ levels: [], refusal: { kind: "loop", change: 0, text: "This link makes a loop." } })),
    { status: 422, body: { refusal: { kind: "shape", change: null, text: "id x is taken" } } }
  ];
  const { ctx, root } = load(ok(view()), () => answers.shift());
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const r0 = plain(ctx.FT.recipe), v0 = ctx.FT.view, cards0 = walk(root).filter(n => n.dataset && n.dataset.id).map(n => n.dataset.id);
  await ctx.ftLinkTo("fight", "q", "a", "q");
  assert.deepEqual(plain(ctx.FT.recipe), r0);
  assert.equal(ctx.FT.view, v0);
  assert.deepEqual(walk(root).filter(n => n.dataset && n.dataset.id).map(n => n.dataset.id), cards0);
  assert.match(textOf(ctx.FT.ui.notes), /taken back\. Refused \(change 1\): This link makes a loop\./);
  await ctx.ftLinkTo("fight", "q", "b", "end");
  assert.deepEqual(plain(ctx.FT.recipe), r0);
  assert.match(textOf(ctx.FT.ui.notes), /Refused: id x is taken/);
  assert.equal(ctx.FT.past.length, 0);
});

test("feat: one check runs at a time and a late answer never overwrites a newer edit", async () => {
  const waits = [];
  const { ctx, calls } = load(ok(view()), () => { const w = later(); waits.push(w); return w.p; });
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const v0 = ctx.FT.view;
  const a = ctx.ftLinkTo("fight", "q", "a", "end");
  ctx.ftSetField(angle(), 5);
  await flush();
  assert.equal(calls.length, 1);
  assert.match(textOf(ctx.FT.ui.bar), /Checking your last change/);
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  waits[0].done(ok(view({ changes: ["late"] })));
  await flush();
  assert.equal(ctx.FT.view, v0);
  assert.equal(calls.length, 2);
  assert.deepEqual(plain(calls[1].recipe.changes), [linkQ("a", "end"), { op: "set", in: "fight:F", node: G("q"), value: "Range", to: 5 * DEG }]);
  waits[1].done(ok(view({ changes: ["newest"] })));
  await a;
  assert.deepEqual(plain(ctx.FT.recipe.changes), plain(calls[1].recipe.changes));
  assert.deepEqual(plain(ctx.FT.view.changes), ["newest"]);
  const r1 = plain(ctx.FT.recipe), v1 = ctx.FT.view;
  const c = ctx.ftLinkTo("fight", "q", "b", "end");
  key(ctx, "z");
  waits[2].done(ok(view({ changes: ["undone"] })));
  await c;
  assert.deepEqual(plain(ctx.FT.recipe), r1);
  assert.equal(ctx.FT.view, v1);
});

test("feat: Save is off until something changed, saves the recipe and says so, and Back to the saved fight returns to it", async () => {
  const { ctx, calls, globals } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const r0 = plain(ctx.FT.recipe);
  assert.ok(button(ctx.FT.ui.bar, "Revert").disabled);
  const leave = { returnValue: "x", stopped: false, preventDefault() { this.stopped = true; } };
  const unload = () => { for (const fn of globals.beforeunload) fn(leave); };
  unload();
  assert.equal(leave.stopped, false);
  await ctx.ftLinkTo("fight", "q", "a", "end");
  unload();
  assert.equal(leave.stopped, true);
  const save = button(ctx.FT.ui.bar, "Save");
  assert.ok(!save.disabled);
  save.fire("click");
  await flush();
  assert.equal(calls[1].url, "/api/behavior/save");
  assert.deepEqual(plain(calls[1].recipe), plain(ctx.FT.recipe));
  assert.match(textOf(ctx.FT.ui.notes), /Saved\./);
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  const r1 = plain(ctx.FT.recipe);
  await ctx.ftLinkTo("fight", "q", "b", "end");
  button(ctx.FT.ui.bar, "Revert").fire("click");
  await flush();
  assert.deepEqual(plain(calls.at(-1).recipe), r1);
  assert.deepEqual(plain(ctx.FT.recipe), r1);
  assert.notDeepEqual(r1, r0);
});

test("feat: a refused save writes nothing on the page and says the server's words", async () => {
  const { ctx } = load(ok(view()), url => (url.endsWith("save") ? { status: 422, body: { view: view(), refusal: { kind: "open", change: null, text: "An exit is open." } } } : ok(view())));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftLinkTo("fight", "q", "a", "end");
  await ctx.ftSave();
  assert.match(textOf(ctx.FT.ui.notes), /Not saved\. Refused: An exit is open\./);
  assert.ok(!button(ctx.FT.ui.bar, "Save").disabled);
});

test("feat: after Saved. the page says what the save did to the test mod, as a warning when the mod was not changed, and the fight still counts as saved", async () => {
  const say = async game => {
    const { ctx } = load(ok(view()), url => (url.endsWith("save") ? { status: 200, body: { view: view(), recipe: recipe(), game } } : ok(view())));
    await ctx.ftApplyHash(new URLSearchParams("level=fight"));
    await ctx.ftLinkTo("fight", "q", "a", "end");
    await ctx.ftSave();
    assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
    return walk(ctx.FT.ui.notes).filter(n => n.parentNode === ctx.FT.ui.notes).map(n => [n.className, n.textContent]);
  };
  assert.deepEqual(await say({ written: true, text: "The test mod now holds this fight." }), [["ft-ok", "Saved. The test mod now holds this fight."]]);
  assert.deepEqual(await say({ written: false, text: "The test mod was not changed. No game folder." }), [["ft-ok", "Saved."], ["ft-note", "The test mod was not changed. No game folder."]]);
  assert.deepEqual(await say(null), [["ft-ok", "Saved."]]);
});

test("bug: a long message never moves the canvas: notes lie over it without catching the pointer, and the bar's own line cuts short with the whole text on hover", async () => {
  const answers = [openExit("turn", "InsideRange"), openExit("turn", "OutsideRange"), ok(view())];
  const { ctx, root } = load(ok(view()), () => answers.shift());
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftAddCard({ level: "fight", card: "q", exit: "b", at: [400, 400] }, view().addable.cards[0]);
  const ui = ctx.FT.ui, mid = root.children[1];
  assert.deepEqual(root.children.map(n => n.className), ["ft-bar", "ft-mid"]);
  assert.equal(ui.notes.parentNode, mid);
  assert.doesNotMatch(textOf(ui.bar), /Every answer/);
  const st = walk(ui.bar).find(n => n.className === "ft-state soft");
  assert.equal(st.title, st.textContent);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  const rule = sel => (html.match(new RegExp("\\n\\" + sel + " \\{([^}]*)\\}")) || [])[1] || "";
  assert.match(rule(".ft-mid"), /position: relative/);
  for (const p of [/position: absolute/, /pointer-events: none/]) assert.match(rule(".ft-notes"), p);
  for (const p of [/flex: 1 1 0/, /min-width: 0/, /white-space: nowrap/, /text-overflow: ellipsis/]) assert.match(rule(".ft-state"), p);
});

const tryIs = (state, text, restart) => ({ state, text: text === undefined ? "The game says " + state + "." : text, restart: !!restart });
const tried = (t, over) => ({ status: 200, body: { view: view(), recipe: recipe(), try: t, ...(over || {}) } });
const tryLine = notes => walk(notes).filter(n => n.parentNode === notes && /The game says/.test(n.textContent)).map(n => [n.className, n.textContent]);
const runTimer = timers => { const t = timers.filter(x => x.on).at(-1); t.on = false; return t.fn(); };

async function tryPage(state, route, restart) {
  const now = { t: tryIs(state, undefined, restart) };
  const page = load(ok(view()), route || (url => (url.endsWith("try") ? tried(tryIs("starting")) : ok(view()))), () => ({ status: 200, body: now.t }));
  await page.ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  return { ...page, now };
}

test("feat: one press of Try in game saves and posts the recipe, also with nothing changed, and counts as a save", async () => {
  const { ctx, calls } = await tryPage("idle");
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  const tb = button(ctx.FT.ui.bar, "Try in game");
  assert.ok(!tb.disabled);
  tb.fire("click");
  await flush();
  assert.equal(calls[0].url, "/api/behavior/try");
  assert.deepEqual(plain(calls[0].body), { recipe: plain(ctx.FT.recipe), restart: false });
  await ctx.ftLinkTo("fight", "q", "a", "end");
  assert.ok(!button(ctx.FT.ui.bar, "Save").disabled);
  ctx.FT.try = tryIs("idle");
  await ctx.ftTry(false);
  assert.deepEqual(plain(calls.at(-1).recipe), plain(ctx.FT.recipe));
  assert.ok(button(ctx.FT.ui.bar, "Save").disabled);
  assert.match(textOf(ctx.FT.ui.notes), /Saved\./);
});

test("feat: Try in game is off with the server's reason while the game starts, changes, is off or is someone else's, and off with the fight's fault", async () => {
  for (const s of ["starting", "changing", "off", "other"]) {
    const { ctx } = await tryPage(s);
    const tb = button(ctx.FT.ui.bar, "Try in game");
    assert.ok(tb.disabled, s);
    assert.equal(tb.title, "The game says " + s + ".");
  }
  for (const s of ["idle", "open", "done", "restart", "failed"]) {
    const { ctx } = await tryPage(s);
    assert.ok(!button(ctx.FT.ui.bar, "Try in game").disabled, s);
  }
  const { ctx } = await tryPage("idle");
  ctx.FT.open = [{ title: "Hit", label: "" }];
  ctx.ftDrawBar();
  const tb = button(ctx.FT.ui.bar, "Try in game");
  assert.ok(tb.disabled);
  assert.equal(tb.title, "Link “Hit” before you save.");
});

test("feat: the notes say the server's words about the try, in the colour of its state, and nothing when idle or off", async () => {
  const want = { done: "ft-ok", starting: "", changing: "", open: "", restart: "ft-note", failed: "ft-bad", other: "ft-note", idle: null, off: null };
  for (const [s, cls] of Object.entries(want)) {
    const { ctx } = await tryPage(s);
    assert.deepEqual(tryLine(ctx.FT.ui.notes), cls === null ? [] : [[cls, "The game says " + s + "."]], s);
  }
});

test("feat: Restart game in the notes posts the recipe with restart, and is the one thing in the notes that catches the pointer", async () => {
  const { ctx, calls } = await tryPage("restart", undefined, true);
  const rb = button(ctx.FT.ui.notes, "Restart game");
  assert.ok(rb && !rb.disabled);
  rb.fire("click");
  await flush();
  assert.equal(calls[0].url, "/api/behavior/try");
  assert.equal(calls[0].body.restart, true);
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.match(html, /\n\.ft-notes button \{[^}]*pointer-events: auto/);
  assert.match(html, /\n\.ft-notes \{[^}]*pointer-events: none/);
});

test("feat: the page asks the game's state once on opening, every second while it starts or changes, every five seconds otherwise, and never off screen", async () => {
  const { ctx, win, gets, timers, now } = await tryPage("idle");
  assert.equal(gets.length, 1);
  assert.deepEqual(timers.filter(t => t.on).map(t => t.ms), [5000]);
  now.t = tryIs("starting");
  await runTimer(timers);
  await flush();
  assert.equal(gets.length, 2);
  assert.deepEqual(timers.filter(t => t.on).map(t => t.ms), [1000]);
  win.DevTools.currentSub = () => "color";
  await runTimer(timers);
  await flush();
  assert.equal(gets.length, 2);
  assert.equal(timers.filter(t => t.on).length, 0);
  win.DevTools.currentSub = () => "behavior";
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.equal(gets.length, 3);
  assert.equal(timers.filter(t => t.on).length, 1);
});

test("feat: an edit made while the try is on its way stays unsaved, and the saved fight is the one that was sent", async () => {
  const waits = [];
  const { ctx, calls } = await tryPage("idle", url => {
    if (!url.endsWith("try")) return ok(view());
    const w = later();
    waits.push(w);
    return w.p;
  });
  const sent = plain(ctx.FT.recipe);
  const press = ctx.ftTry(false);
  await flush();
  const edit = ctx.ftLinkTo("fight", "q", "a", "end");
  await flush();
  waits[0].done(tried(tryIs("starting")));
  await press;
  await edit;
  await flush();
  assert.deepEqual(plain(calls[0].recipe), sent);
  assert.deepEqual(plain(ctx.FT.saved), sent);
  assert.equal(ctx.FT.recipe.changes.length, 1);
  assert.ok(!button(ctx.FT.ui.bar, "Save").disabled);
});

test("feat: a refused try says Not tried with the server's words and leaves the fight unsaved", async () => {
  const { ctx } = await tryPage("idle", url => (url.endsWith("try") ? { status: 422, body: { view: view(), refusal: { kind: "open", change: null, text: "An exit is open." } } } : ok(view())));
  await ctx.ftLinkTo("fight", "q", "a", "end");
  await ctx.ftTry(false);
  assert.match(textOf(ctx.FT.ui.notes), /Not tried\. Refused: An exit is open\./);
  assert.ok(!button(ctx.FT.ui.bar, "Save").disabled);
});

test("feat: a failed ask for the game's state shows no red line and asks again at the next tick", async () => {
  const { ctx, gets, timers } = load(ok(view()), undefined, async () => { throw new Error("socket closed"); });
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.equal(walk(ctx.FT.ui.notes).filter(n => n.className === "ft-bad").length, 0);
  assert.deepEqual(timers.filter(t => t.on).map(t => t.ms), [5000]);
  await runTimer(timers);
  await flush();
  assert.equal(gets.length, 2);
});

test("feat: a server without the try route shows no Try in game button and is not asked again", async () => {
  const { ctx, gets, timers } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.ok(button(ctx.FT.ui.bar, "Save"));
  assert.equal(button(ctx.FT.ui.bar, "Try in game"), undefined);
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.equal(gets.length, 1);
  assert.equal(timers.filter(t => t.on).length, 0);
});

test("bug: a poll answer asked before a press was answered does not turn the button back on", async () => {
  let hold = null;
  const { ctx, timers } = load(ok(view()), url => (url.endsWith("try") ? tried(tryIs("changing")) : ok(view())), () => (hold ? hold.p : { status: 200, body: tryIs("open") }));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  hold = later();
  const poll = runTimer(timers);
  await flush();
  await ctx.ftTry(false);
  assert.equal(ctx.FT.try.state, "changing");
  hold.done({ status: 200, body: tryIs("open") });
  await poll;
  await flush();
  assert.equal(ctx.FT.try.state, "changing");
  assert.ok(button(ctx.FT.ui.bar, "Try in game").disabled);
});

test("feat: a poll with the same state and text draws nothing, and a changed one redraws only the bar and the notes", async () => {
  const { ctx, timers, now } = await tryPage("open");
  const ui = ctx.FT.ui, bar = ui.bar.children, notes = ui.notes.children, side = ui.side.children, canvas = ui.canvas.children;
  await runTimer(timers);
  await flush();
  assert.equal(ui.bar.children, bar);
  assert.equal(ui.notes.children, notes);
  now.t = tryIs("done");
  await runTimer(timers);
  await flush();
  assert.notEqual(ui.bar.children, bar);
  assert.deepEqual(tryLine(ui.notes), [["ft-ok", "The game says done."]]);
  assert.equal(ui.side.children, side);
  assert.equal(ui.canvas.children, canvas);
});

test("feat: moving a card by its head keeps its place in the layout, sends no check, and Undo puts it back", async () => {
  const { ctx, root, calls, globals } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const r0 = plain(ctx.FT.recipe);
  const el = byId(root, "idle"), x0 = parseFloat(el.style.left), y0 = parseFloat(el.style.top);
  walk(el).find(n => n.className === "ft-head").fire("pointerdown", { clientX: 0, clientY: 0 });
  fireAll(globals, "pointermove", { clientX: 50, clientY: 20 });
  fireAll(globals, "pointerup", { clientX: 50, clientY: 20 });
  assert.deepEqual(plain(ctx.FT.recipe.layout), { fight: { idle: [x0 + 50, y0 + 20] } });
  assert.equal(calls.length, 0);
  const box = ctx.ftLayout(ctx.FT.view.levels[0]).box.get("idle");
  assert.deepEqual([box.x, box.y], [x0 + 50, y0 + 20]);
  assert.equal(parseFloat(byId(ctx.FT.ui.root, "idle").style.left), x0 + 50);
  ctx.ftUndo();
  assert.deepEqual(plain(ctx.FT.recipe), r0);
});

const ends = p => { const n = p.attributes.d.match(/-?[\d.]+/g).map(Number); return { a: n.slice(0, 2), b: n.slice(6, 8) }; };

test("bug: while a card is dragged its lines follow it before the drop, the others stay, and a cancelled drag puts both back", async () => {
  for (const zoom of [1, 0.5]) {
    const { ctx, root, globals } = load(ok(view()));
    await ctx.ftApplyHash(new URLSearchParams("level=fight"));
    ctx.ftZoom(zoom);
    const edges = plain(ctx.ftLayout(ctx.FT.view.levels[0]).edges).filter(e => e.to !== "end");
    const wires = () => walk(root).filter(n => n.className === "" && /^ft-wire/.test(n.attributes.class || "") && n.attributes.d);
    const hits = () => walk(root).filter(n => n.attributes && n.attributes.class === "ft-hit");
    const first = wires().map(ends), firstHits = hits().map(ends);
    assert.equal(first.length, edges.length);
    assert.equal(firstHits.length, edges.length);
    const el = byId(root, "idle"), left = el.style.left, top = el.style.top;
    walk(el).find(n => n.className === "ft-head").fire("pointerdown", { clientX: 0, clientY: 0 });
    fireAll(globals, "pointermove", { clientX: 50, clientY: 20 });
    const by = [50 / zoom, 20 / zoom], add = p => [p[0] + by[0], p[1] + by[1]];
    const want = edges.map((e, i) => ({ a: e.from === "idle" ? add(first[i].a) : first[i].a, b: e.to === "idle" ? add(first[i].b) : first[i].b }));
    assert.ok(edges.some(e => e.from === "idle") && edges.some(e => e.to === "idle") && edges.some(e => e.from !== "idle" && e.to !== "idle"));
    assert.deepEqual(wires().map(ends), want);
    assert.deepEqual(hits().map(ends), want);
    fireAll(globals, "pointercancel", { type: "pointercancel", clientX: 50, clientY: 20 });
    assert.deepEqual(wires().map(ends), first);
    assert.deepEqual(hits().map(ends), firstHits);
    assert.deepEqual([el.style.left, el.style.top], [left, top]);
    assert.equal(ctx.FT.recipe.layout, undefined);
  }
});

test("feat: Start and End of the fight say when it begins and that it repeats, and the swing keeps its own", async () => {
  const { ctx, root } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  assert.match(textOf(byId(root, "start")), /While aggro/);
  assert.equal(byId(root, "end"), undefined);
  ctx.ftGo("inner", "", false);
  assert.doesNotMatch(textOf(byId(root, "start")), /While aggro/);
});

const openExit = (card, exit) => ok(view({ refusal: { kind: "open_exit", change: 0, card, exit, count: 0, text: "fight:F: the added card " + card + " runs, and its exit " + exit + " leads nowhere" } }));

test("feat: a card added into a wire whose exits lead nowhere gets them linked to where the wire led, in one step, and the page says so", async () => {
  const answers = [openExit("turn", "InsideRange"), openExit("turn", "OutsideRange"), ok(view())];
  const { ctx, calls } = load(ok(view()), () => answers.shift());
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftAddCard({ level: "fight", card: "q", exit: "b", at: [400, 400] }, view().addable.cards[0]);
  assert.equal(calls.length, 3);
  const add = { op: "add", in: "fight:F", id: "turn", card: "turn_to_link" };
  const fill = exit => ({ op: "link", in: "fight:F", from: "turn", exit, to: G("idle") });
  assert.deepEqual(plain(calls[2].recipe.changes), [add, linkQ("b", "turn"), fill("InsideRange"), fill("OutsideRange")]);
  assert.deepEqual(plain(ctx.FT.recipe.changes), plain(calls[2].recipe.changes));
  assert.equal(ctx.FT.past.length, 1);
  assert.match(textOf(ctx.FT.ui.notes), /Every answer of “Turn to Link” leads to “Idle” for now\./);
  ctx.ftUndo();
  assert.deepEqual(plain(ctx.FT.recipe.changes), []);
  let n = 0;
  const b = load(ok(view()), () => openExit("turn", "E" + n++));
  await b.ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await b.ctx.ftAddCard({ level: "fight", card: "q", exit: "b" }, view().addable.cards[0]);
  assert.equal(b.calls.length, 7);
  assert.deepEqual(plain(b.ctx.FT.recipe.changes), []);
  assert.match(textOf(b.ctx.FT.ui.notes), /taken back/);
  const c = load(ok(view()), () => openExit("other", "X"));
  await c.ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await c.ctx.ftAddCard({ level: "fight", card: "q", exit: "b" }, view().addable.cards[0]);
  assert.equal(c.calls.length, 1);
  const d = load(ok(view()), () => openExit("wait", "X"));
  await d.ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await d.ctx.ftAddCard({ level: "fight" }, view().addable.cards[2]);
  assert.equal(d.calls.length, 1);
});

const fillSim = recipe => {
  for (const a of recipe.changes.filter(c => c.op === "add")) {
    for (const e of ["In", "Out"]) if (!recipe.changes.some(c => c.op === "link" && c.from === a.id && c.exit === e)) return openExit(a.id, e);
  }
  return ok(view());
};

function holdCheck(at) {
  const held = later();
  let n = 0;
  return { held, route: (url, rec) => (n++ === at ? held.p.then(() => fillSim(rec)) : fillSim(rec)) };
}

const fillsOf = (changes, id) => changes.filter(c => c.op === "link" && c.from === id).map(c => [c.exit, c.to]);

test("bug: a value edit made while an added card is checked keeps both, with the card's exits filled", async () => {
  const { held, route } = holdCheck(0);
  const { ctx } = load(ok(view()), route);
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const add = ctx.ftAddCard({ level: "fight", card: "q", exit: "b" }, view().addable.cards[0]);
  await flush();
  const edit = ctx.ftSetField(angle(), 5);
  held.done();
  await Promise.all([add, edit]);
  await flush();
  const ch = plain(ctx.FT.recipe.changes);
  assert.doesNotMatch(textOf(ctx.FT.ui.notes), /taken back/);
  assert.ok(ch.some(c => c.op === "set"));
  assert.deepEqual(fillsOf(ch, "turn"), [["In", G("idle")], ["Out", G("idle")]]);
  assert.match(textOf(ctx.FT.ui.notes), /Every answer of “Turn to Link” leads to “Idle” for now\./);
  ctx.ftUndo();
  assert.deepEqual(plain(ctx.FT.recipe.changes), []);
});

test("bug: two cards added into two wires in quick succession each get their own exits filled to their own wire's end, and the page names both", async () => {
  const { held, route } = holdCheck(0);
  const { ctx } = load(ok(view()), route);
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const one = ctx.ftAddCard({ level: "fight", card: "q", exit: "b" }, view().addable.cards[0]);
  await flush();
  const two = ctx.ftAddCard({ level: "fight", card: "q", exit: "a" }, view().addable.cards[0]);
  held.done();
  await Promise.all([one, two]);
  await flush();
  const ch = plain(ctx.FT.recipe.changes), ids = ch.filter(c => c.op === "add").map(c => c.id);
  assert.equal(ids.length, 2);
  assert.deepEqual(fillsOf(ch, ids[0]), [["In", G("idle")], ["Out", G("idle")]]);
  assert.deepEqual(fillsOf(ch, ids[1]), [["In", G("hit")], ["Out", G("hit")]]);
  const notes = textOf(ctx.FT.ui.notes);
  assert.match(notes, /leads to “Idle” for now\./);
  assert.match(notes, /leads to “Hit” for now\./);
});

test("feat: an added card taken out while it is checked wins over its fill: no fill is kept and the page does not name it", async () => {
  const { held, route } = holdCheck(1);
  const { ctx } = load(ok(view()), route);
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const add = ctx.ftAddCard({ level: "fight", card: "q", exit: "b" }, view().addable.cards[0]);
  await flush();
  const out = ctx.ftEdit(s => { s.recipe.changes = s.recipe.changes.filter(c => c.id !== "turn" && c.from !== "turn" && c.to !== "turn"); return s; });
  held.done();
  await Promise.all([add, out]);
  await flush();
  assert.deepEqual(plain(ctx.FT.recipe.changes), []);
  assert.doesNotMatch(textOf(ctx.FT.ui.notes), /Every answer|taken back/);
});

test("feat: Ctrl+Z and Ctrl+Y work with the focus on the page body, but not in a text box or on another sub-tab", async () => {
  const { ctx, win, doc } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftLinkTo("fight", "q", "a", "end");
  const body = { tagName: "BODY" };
  doc.activeElement = { tagName: "INPUT" };
  key(ctx, "z", body);
  assert.equal(ctx.FT.recipe.changes.length, 1);
  win.DevTools.currentSub = () => "color";
  doc.activeElement = body;
  key(ctx, "z", body);
  assert.equal(ctx.FT.recipe.changes.length, 1);
  win.DevTools.currentSub = () => "behavior";
  key(ctx, "z", body);
  assert.equal(ctx.FT.recipe.changes.length, 0);
  key(ctx, "y", body);
  assert.equal(ctx.FT.recipe.changes.length, 1);
});

function boxes(root) {
  return Object.fromEntries(walk(root).filter(n => n.dataset && n.dataset.id && /ft-card/.test(n.className)).map(n => [n.dataset.id, ["left", "top", "width", "height"].map(k => parseFloat(n.style[k]))]));
}

test("feat: after an edit, undo or redo every card on screen keeps its place and the zoom stays; a new card lands on free ground; Tidy up lays out again", async () => {
  const grown = view();
  grown.levels[0].cards[2].exits[0].to = "new";
  grown.levels[0].cards.push(card("new", "action", "New", [exit("done", "done", "rest")]));
  const { ctx, root } = load(ok(view()), () => ok(grown));
  ctx.ftBuild();
  Object.assign(ctx.FT.ui.stage, { clientWidth: 1000, clientHeight: 700 });
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const b0 = boxes(root), z0 = ctx.FT.zoom;
  await ctx.ftLinkTo("fight", "q", "a", "end");
  const b1 = boxes(root);
  assert.equal(ctx.FT.zoom, z0);
  for (const [id, b] of Object.entries(b0)) assert.deepEqual(b1[id].slice(0, 2), b.slice(0, 2), id);
  const nb = b1.new, box = b => ({ x: b[0], y: b[1], w: b[2], h: b[3] });
  for (const [id, b] of Object.entries(b1)) if (id !== "new") assert.ok(!overlap(box(nb), box(b)), "new covers " + id);
  ctx.ftUndo();
  assert.equal(ctx.FT.zoom, z0);
  for (const [id, b] of Object.entries(boxes(root))) assert.deepEqual(b.slice(0, 2), b1[id].slice(0, 2), id);
  ctx.ftRedo();
  for (const [id, b] of Object.entries(boxes(root))) assert.deepEqual(b.slice(0, 2), b1[id].slice(0, 2), id);
  ctx.ftMove("fight", "q", [900, 900]);
  const steps = ctx.FT.past.length;
  button(ctx.FT.ui.bar, "Tidy up").fire("click");
  assert.equal(ctx.FT.recipe.layout, undefined);
  assert.equal(ctx.FT.past.length, steps + 1);
  const fresh = ctx.ftLayout(ctx.FT.view.levels[0]);
  ctx.FT.pos = {};
  const want = ctx.ftLayout(ctx.FT.view.levels[0]);
  for (const [id, r] of want.box) assert.deepEqual([fresh.box.get(id).x, fresh.box.get(id).y], [r.x, r.y], id);
  assert.notDeepEqual(boxes(root).rest.slice(0, 2), b1.rest.slice(0, 2));
  ctx.ftUndo();
  assert.deepEqual(plain(ctx.FT.recipe.layout), { fight: { q: [900, 900] } });
});

test("feat: cards nothing leads to are ordered along their links, left to right", () => {
  const v = view();
  v.levels[0].cards.push(card("still", "action", "Stand still", [exit("done", "done", "end")], { linked: false }));
  v.levels[0].cards.push(card("look", "action", "Look around", [exit("done", "done", "still")], { linked: false }));
  const { ctx } = load(ok(v));
  const lay = ctx.ftLayout(v.levels[0]);
  assert.ok(lay.box.get("still").x > lay.box.get("look").x);
  const boxesL = [...lay.box.values()];
  for (let i = 0; i < boxesL.length; i++) for (let j = i + 1; j < boxesL.length; j++) assert.ok(!overlap(boxesL[i], boxesL[j]));
});

test("feat: an empty place the server leaves after a card is taken out is drawn dashed and called empty, not red, and can be linked", async () => {
  const v = view();
  v.levels[1].cards[0].exits.splice(3, 0, exit("#3", "d", null, { open: true, edge: { node: G("all"), exit: "+" } }));
  const { ctx, root, calls } = load(ok(v), () => ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=inner"));
  const pin = pins(root, "all")[3];
  assert.match(pin.className, /ft-more/);
  assert.doesNotMatch(pin.className, /ft-open/);
  assert.match(textOf(pin.parentNode), /empty/);
  assert.match(textOf(ctx.FT.ui.bar), /No changes since the last save\./);
  await ctx.ftLinkTo("inner", "all", "#3", "x1");
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "link", in: "action:Hit", from: G("all"), exit: "+", to: G("x1") }]);
});

test("feat: in the Add card list the not-tried tag stands apart from the card's name", async () => {
  const { ctx } = load(ok(view()));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&untested=1"));
  button(ctx.FT.ui.bar, "Add card").fire("click");
  const tag = walk(button(ctx.FT.ui.side, "Turn to Link")).find(n => n.className === "ft-untried");
  assert.equal(tag.parentNode.className, "ft-addname");
  assert.equal(tag.parentNode.children[0].textContent, "Turn to Link");
  const html = fs.readFileSync(path.resolve(here, "..", "index.html"), "utf8");
  assert.match(html, /\.ft-addname \{[^}]*display: flex;[^}]*gap: [^;]*10px/);
});

test("feat: a refusal that names a card and exit on screen starts with their names, the server's words in small print under it", async () => {
  const r = { kind: "open_exit", change: 0, card: "C_q:gq", exit: "b", count: 0, text: "fight:F: the card runs, and its exit b leads nowhere" };
  const answers = [ok(view({ refusal: r })), ok(view({ refusal: { ...r, card: "hit", exit: null } }))];
  const { ctx } = load(ok(view()), () => answers.shift());
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await ctx.ftLinkTo("fight", "q", "a", "end");
  const bad = walk(ctx.FT.ui.notes).find(n => n.className === "ft-bad");
  assert.equal(bad.children[0].textContent, "That change was taken back: “Is it near?”, exit “no”.");
  assert.equal(bad.children[1].className, "ft-small");
  assert.match(bad.children[1].textContent, /Refused \(change 1\): fight:F: the card runs/);
  await ctx.ftLinkTo("fight", "q", "a", "end");
  assert.equal(walk(ctx.FT.ui.notes).find(n => n.className === "ft-bad").children[0].textContent, "That change was taken back: “Hit”.");
});

const pill = (root, t) => walk(root).find(n => /\bft-pill\b/.test(n.className) && n.textContent === t);

test("feat: the page opens on the Overview with steps Overview, Fight and the swing, his states as cards and the arrows' names as buttons", async () => {
  const { ctx, root, win } = load(ok(withOv()));
  await win.FightStudio.applyHash(new URLSearchParams(""));
  const steps = walk(ctx.FT.ui.bar).find(n => n.className === "ft-crumb");
  assert.deepEqual(walk(steps).filter(n => n.tagName === "BUTTON").map(n => n.textContent + (n.className === "on" ? "*" : "")), ["Overview*", "Fight", "Inside the hit"]);
  assert.equal(win.FightStudio.getHashParams(), "level=overview");
  for (const id of ["appears", "waiting", "fight", "dying"]) assert.ok(byId(root, id), id);
  assert.ok(!byId(root, "q"));
  assert.deepEqual(walk(root).filter(n => /\bft-pill\b/.test(n.className)).map(n => n.tagName + " " + n.textContent), ["BUTTON Notices Link", "BUTTON Loses Link"]);
  assert.equal(walk(ctx.FT.ui.svg).filter(n => /ft-wire/.test(n.attributes.class)).length, 6);
  assert.match(textOf(ctx.FT.ui.side), /Edit detection, lose-sight, stuns, HP, and behavior cards below/);
  button(ctx.FT.ui.bar, "+").fire("click");
  assert.equal(ctx.FT.ui.canvas.style.transform, "scale(1.2)");
  assert.ok(byId(root, "fight"));
});

test("feat: an arrow's name or a state shows its sentence, values and read-only rows, the address keeps it across a reload, and Open the fight goes one level in", async () => {
  const a = load(ok(withOv()));
  await a.ctx.ftOpen();
  pill(a.root, "Loses Link").fire("click");
  const side = textOf(a.ctx.FT.ui.side);
  assert.match(side, /Fight goes back\./);
  assert.match(side, /Or below him by \(m below\)/);
  assert.match(side, /Link leaves the room in dungeons/);
  assert.match(side, /S\/Min, S\/CloseMin/);
  assert.equal(a.hashes.at(-1), "level=overview&card=loses push");
  const b = load(ok(withOv()));
  await b.win.FightStudio.applyHash(new URLSearchParams("level=overview&card=loses"));
  assert.match(textOf(b.ctx.FT.ui.side), /Fight goes back\./);
  assert.match(pill(b.root, "Loses Link").className, /ft-on/);
  byId(b.root, "dying").fire("keydown", { key: "Enter" });
  assert.equal(b.ctx.FT.card, "dying");
  assert.match(textOf(b.ctx.FT.ui.side), /His life is gone\.[\s\S]*Life[\s\S]*Opening this card later version/);
  pill(a.root, "Notices Link").fire("click");
  assert.match(textOf(a.ctx.FT.ui.side), /Gives up after[\s\S]*Read only: Not written yet\./);
  assert.ok(!walk(a.ctx.FT.ui.side).some(n => n.tagName === "INPUT" && n.value === "30"));
  walk(byId(b.root, "fight")).find(n => n.tagName === "BUTTON" && n.textContent.startsWith("Open the fight")).fire("click");
  assert.equal(b.win.FightStudio.getHashParams(), "level=fight");
  assert.ok(byId(b.root, "q"));
});

test("feat: a value kept in two places sends one change per place, is one step for Undo, and back at the game's own leaves no change", async () => {
  const { ctx, calls } = load(ok(withOv()), () => ok(withOv()));
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=notices"));
  const input = () => walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  input().value = "5";
  input().fire("change");
  await flush();
  input().value = "6";
  input().fire("change");
  await flush();
  const six = [{ op: "data", file: "PerceptionReceiverParam", path: "S/Max", to: 6 }, { op: "data", file: "PerceptionReceiverParam", path: "S/CloseMax", to: 6 }];
  assert.deepEqual(plain(calls.at(-1).recipe.changes), six);
  assert.deepEqual(plain(ctx.FT.recipe.changes), six);
  button(ctx.FT.ui.bar, "Undo").fire("click");
  assert.deepEqual(plain(ctx.FT.recipe.changes), six.map(c => ({ ...c, to: 5 })));
  button(ctx.FT.ui.bar, "Redo").fire("click");
  input().value = "4";
  input().fire("change");
  await flush();
  assert.deepEqual(plain(ctx.FT.recipe.changes), []);
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=loses"));
  input().value = "3";
  input().fire("change");
  await flush();
  assert.deepEqual(plain(ctx.FT.recipe.changes).map(c => c.path + "=" + c.to), ["S/Min=-3", "S/CloseMin=-3"]);
  const before = calls.length;
  input().value = "-3";
  input().fire("change");
  await flush();
  assert.equal(calls.length, before);
  assert.deepEqual(plain(ctx.FT.recipe.changes).map(c => c.path + "=" + c.to), ["S/Min=-3", "S/CloseMin=-3"]);
  assert.match(textOf(ctx.FT.ui.notes), /“Or below him by” must be 0 or greater\./);
});

test("feat: on the Overview nothing is dragged, linked or added, Undo and Save work, and a refused value change names the value", async () => {
  const answers = [ok(withOv({ refusal: { kind: "range", change: 0, card: null, exit: null, count: 0, text: "Too high." } }))];
  const { ctx, root, calls } = load(ok(withOv()), url => answers.shift() || ok(withOv()));
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=notices"));
  assert.ok(!walk(root).some(n => /ft-pin|ft-del|ft-hit/.test(n.className)));
  assert.ok(walk(root).filter(n => n.dataset && n.dataset.id).every(n => walk(n).concat([n]).every(x => !x.listeners.pointerdown)));
  assert.ok(button(ctx.FT.ui.bar, "Add card").disabled);
  assert.ok(button(ctx.FT.ui.bar, "Tidy up").disabled);
  const input = () => walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  input().value = "9";
  input().fire("change");
  await flush();
  const bad = walk(ctx.FT.ui.notes).find(n => n.className === "ft-bad");
  assert.equal(bad.children[0].textContent, "That change was taken back: “Notices Link”, “Sees up to”.");
  assert.match(bad.children[1].textContent, /Refused \(change 1\): Too high\./);
  assert.deepEqual(plain(ctx.FT.recipe.changes), []);
  input().value = "7";
  input().fire("change");
  await flush();
  const save = button(ctx.FT.ui.bar, "Save");
  assert.ok(!save.disabled);
  save.fire("click");
  await flush();
  assert.equal(calls.at(-1).url, "/api/behavior/save");
  assert.deepEqual(plain(calls.at(-1).recipe.changes).map(c => c.path + "=" + c.to), ["S/Max=7", "S/CloseMax=7"]);
  assert.match(textOf(ctx.FT.ui.notes), /Saved\./);
  assert.ok(!button(ctx.FT.ui.bar, "Undo").disabled);
});

test("feat: the Overview's error is shown, and its text from the server is never read as HTML", async () => {
  const o = OVR();
  o.states[1].title = "<b>Wait</b>";
  o.arrows[1].title = "<img src=x onerror=alert(1)>";
  o.arrows[1].says = "<i>says</i>";
  o.arrows[1].read_only = [{ name: "<u>n</u>", text: "<s>t</s>" }];
  const { ctx, root } = load(ok(view({ overview: o })));
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=notices"));
  const all = walk(root);
  assert.ok(all.every(n => !n.parsedHtml));
  for (const t of ["<b>Wait</b>", "<img src=x onerror=alert(1)>", "<i>says</i>", "<u>n</u>", "<s>t</s>"]) assert.ok(all.some(n => n.textContent === t), t);
  const e = load(ok(view({ overview: { ...OVR(), error: "<b>no graph</b>", states: [], arrows: [] } })));
  await e.ctx.ftOpen();
  assert.match(textOf(e.ctx.FT.ui.notes), /The overview could not be shown: <b>no graph<\/b>/);
});

test("feat: N-way weighted At random defaults to 50/50, adds outcomes evenly, and rebalances on nudge", async () => {
  const v = view();
  const rnd = card("r1", "question", "At random", [exit("if_true", "50%", "hit"), exit("if_false", "50%", "idle")], { card: "at_random", node: "r1", weights: [50, 50] });
  v.levels[0].cards.push(rnd);
  const rec = recipe([{ op: "add", in: "fight:F", id: "r1", card: "at_random" }, { op: "link", in: "fight:F", from: "r1", exit: "if_true", to: G("hit") }, { op: "link", in: "fight:F", from: "r1", exit: "if_false", to: G("idle") }]);
  const { ctx, calls } = load(ok(v, rec), () => ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=r1"));
  assert.deepEqual(ctx.ftEvenWeights(3), [34, 33, 33]);
  assert.deepEqual(ctx.ftEvenWeights(4), [25, 25, 25, 25]);
  assert.deepEqual(ctx.ftRebalanceWeights([34, 33, 33], 0, 50), [50, 25, 25]);
  assert.equal(ctx.ftRebalanceWeights([34, 33, 33], 0, 35).reduce((a, b) => a + b, 0), 100);
  button(ctx.FT.ui.side, "+ Add outcome").fire("click");
  await flush();
  const add = calls[0].recipe.changes.find(x => x.op === "add" && x.id === "r1");
  assert.equal(add.values.weights, "34,33,33");
  const links = calls[0].recipe.changes.filter(x => x.op === "link" && x.from === "r1").map(x => x.exit);
  assert.deepEqual(links, ["o0", "o1", "o2"]);
});

test("feat: Stand still and Look around support optional duration frames and badge", async () => {
  const v = view();
  v.levels[0].cards.push(card("s1", "action", "Stand still", [exit("done", "done", "end")], { card: "stand_still", node: "s1", duration: 0 }));
  v.levels[0].cards.push(card("l1", "action", "Look around", [exit("done", "done", "end")], { card: "look_around", node: "l1", duration: 90 }));
  const rec = recipe([{ op: "add", in: "fight:F", id: "s1", card: "stand_still" }, { op: "add", in: "fight:F", id: "l1", card: "look_around", values: { duration: 90 } }]);
  const { ctx, root, calls } = load(ok(v, rec), () => ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=s1"));
  assert.match(textOf(byId(root, "s1")), /∞/);
  assert.match(textOf(byId(root, "l1")), /1\.5s/);
  const inp = walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  inp.value = "60";
  inp.fire("change");
  await flush();
  const add = calls[0].recipe.changes.find(x => x.op === "add" && x.id === "s1");
  assert.equal(add.values.duration, 60);
});

test("feat: raising Sight distance above Lose-sight distance auto-bumps Lose-sight and warns when inverted", async () => {
  const o = OVR();
  o.arrows[1].values = [{ name: "Sight distance", unit: "m", value: 28, base: 28, changed: false, not_tried: true, scale: 1, set: { file: "PerceptionReceiverParam", paths: ["SightParam/DiscoverHorizontalRange"] }, read_only: null }];
  o.arrows[2].values = [{ name: "Lose-sight distance", unit: "m", value: 28.5, base: 28.5, changed: false, not_tried: true, scale: 1, set: { file: "PerceptionReceiverParam", paths: ["SightParam/TrackHorizontalRange"] }, read_only: null }];
  const { ctx, calls } = load(ok(view({ overview: o })), () => ok(view({ overview: o })));
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=notices"));
  const inp = walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT");
  inp.value = "50";
  inp.fire("change");
  await flush();
  const ps = calls[0].recipe.changes.map(c => c.path + "=" + c.to);
  assert.deepEqual(ps, ["SightParam/DiscoverHorizontalRange=50", "SightParam/TrackHorizontalRange=50.5"]);
  o.arrows[1].values[0].value = 50;
  o.arrows[2].values[0].value = 20;
  await ctx.ftApplyHash(new URLSearchParams("level=overview&card=loses"));
  assert.match(textOf(ctx.FT.ui.side), /Warning: Lose-sight distance is lower than Sight distance/);
});

test("feat: dynamic multi-level Overview lays out utility and extra states without overlap and builds dynamic breadcrumbs", async () => {
  const o = OVR();
  o.states.push(
    { id: "utility", title: "Utility", kind: "wait", says: "Utility logic.", open: "utility", values: [], read_only: [] },
    { id: "enraged", title: "Enraged", kind: "act", says: "Boss phase 2.", open: null, values: [], read_only: [] }
  );
  const v = view({ overview: o });
  v.levels.push(
    { id: "brain:wait", title: "Brain: Wait", graph: "brain:Wait", start: { name: "", label: "Start", to: "end", open: false, edge: null, locked: null }, cards: [], folded: [] },
    { id: "utility", title: "Utility", graph: "utility", start: { name: "", label: "Start", to: "end", open: false, edge: null, locked: null }, cards: [], folded: [] },
    { id: "action_root", title: "Action Root", graph: "action_root", start: { name: "", label: "Start", to: "end", open: false, edge: null, locked: null }, cards: [], folded: [] },
    { id: "interrupt:die", title: "Interrupt: Die", graph: "interrupt:die", start: { name: "", label: "Start", to: "end", open: false, edge: null, locked: null }, cards: [], folded: [] }
  );
  const { ctx, root } = load(ok(v));
  await ctx.ftApplyHash(new URLSearchParams(""));
  const crumb = walk(ctx.FT.ui.bar).find(n => n.className === "ft-crumb");
  assert.deepEqual(
    walk(crumb).filter(n => n.tagName === "BUTTON").map(n => n.textContent),
    ["Overview", "Fight", "Inside the hit", "Brain: Wait", "Utility", "Action Root", "Interrupt: Die"]
  );
  const lay = ctx.ftOvLayout(o);
  const rects = [...lay.box.values()];
  assert.equal(rects.length, 6);
  for (let i = 0; i < rects.length; i++) {
    for (let j = i + 1; j < rects.length; j++) {
      assert.equal(overlap(rects[i], rects[j]), false, rects[i].node.id + " overlaps " + rects[j].node.id);
    }
  }
  assert.ok(byId(root, "utility"));
  assert.ok(byId(root, "enraged"));
  walk(byId(root, "utility")).find(n => n.tagName === "BUTTON").fire("click");
  assert.equal(ctx.FT.level, "utility");
});

test("feat: Overview behavior cards can be added, edited with params, and removed", async () => {
  const bhDef = {
    id: "clamp_hp",
    name: "Clamp starting HP",
    summary: "Caps HP at a fixed maximum.",
    params: [{ key: "max_hp", name: "Max HP", unit: "HP", type: "s32", default: 12, not_tried: true, tried: "no" }]
  };
  const makeView = (active) => {
    const o = OVR();
    o.behaviors = active;
    return view({ overview: o, behavior_cards: [bhDef] });
  };
  const activeCard = {
    id: "clamp",
    card: "clamp_hp",
    name: "Clamp starting HP",
    summary: "Caps HP at a fixed maximum.",
    values: { max_hp: 12 },
    params: [{ key: "max_hp", name: "Max HP", unit: "HP", type: "s32", value: 12, default: 12, changed: false, not_tried: true, tried: "no" }]
  };
  const answers = [ok(makeView([activeCard])), ok(makeView([{ ...activeCard, values: { max_hp: 20 } }])), ok(makeView([]))];
  const { ctx, calls } = load(ok(makeView([])), () => answers.shift() || ok(makeView([])));
  await ctx.ftApplyHash(new URLSearchParams("level=overview"));
  button(ctx.FT.ui.side, "+ Add behavior card").fire("click");
  const pick = walk(ctx.FT.ui.side).find(n => n.tagName === "BUTTON" && /Clamp starting HP/.test(textOf(n)));
  assert.ok(pick);
  pick.fire("click");
  await flush();
  assert.equal(calls[0].recipe.format, 2);
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "behavior", id: "clamp", card: "clamp_hp", values: { max_hp: 12 } }]);
  assert.match(textOf(ctx.FT.ui.side), /Clamp starting HP[\s\S]*not tried/);
  const inp = walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT" && n.value === "12");
  assert.ok(inp);
  inp.value = "20";
  inp.fire("change");
  await flush();
  assert.deepEqual(plain(calls[1].recipe.changes), [{ op: "behavior", id: "clamp", card: "clamp_hp", values: { max_hp: 20 } }]);
  const rm = walk(ctx.FT.ui.side).find(n => n.tagName === "BUTTON" && n.textContent === "×");
  assert.ok(rm);
  rm.fire("click");
  await flush();
  assert.deepEqual(plain(calls[2].recipe.changes), []);
});

test("feat: Enhanced pauses are session-only and resetting the last override restores inheritance", async () => {
  const base = { op: "behavior", id: "finish", card: "attack_chain", values: { recovery: 50, gap: 6 } };
  const r = { ...recipe(), format: 2, changes: [base] };
  const show = value => ok(view({ overview: { ...OVR(), behaviors: [{ ...base, params: [{ key: "recovery", value }] }] } }), r);
  const answers = [50, 40, 50, 40, 50];
  const { ctx, calls } = load(show(50), () => show(answers.shift()));
  await ctx.ftApplyHash(new URLSearchParams("level=overview"));
  const mode = walk(ctx.FT.ui.bar).find(n => n.className === "ft-mode");
  mode.value = "Enhanced";
  mode.fire("change");
  await flush();
  assert.match(textOf(ctx.FT.ui.side), /Inherited/);
  const field = walk(ctx.FT.ui.side).find(n => n.tagName === "INPUT" && n.value === "50");
  field.value = "40";
  field.fire("change");
  await flush();
  assert.deepEqual(plain(calls[1].recipe.enhanced), [{ op: "override", id: "finish", card: "attack_chain", values: { recovery: 40 } }]);
  for (const label of ["Pause", "Resume", "Reset"]) {
    button(ctx.FT.ui.side, label).fire("click");
    await flush();
  }
  assert.deepEqual(plain(calls[2].body.paused), ["finish"]);
  assert.deepEqual(plain(calls[2].recipe), plain(calls[1].recipe));
  assert.deepEqual(plain(calls[4].recipe), r);
  assert.match(textOf(ctx.FT.ui.side), /Inherited/);
});

test("feat: action_root and blackboard params emit v2 ops and show read-only lock icons on IsInstanceParam fields", async () => {
  const v = view({
    action_root: [
      {
        row: "Run",
        fields: [
          field({ key: "Speed", name: "Speed", unit: "m/s", value: 4.5, scale: 1, not_tried: true, set: { op: "action_root", row: "Run", prop: "Speed" } }),
          field({ key: "InstPtr", name: "InstPtr", unit: "", value: "ptr", scale: 1, read_only: "Instance parameter (set by map placement)", set: null })
        ]
      }
    ]
  });
  v.levels.push({
    id: "action_root",
    title: "Action Root",
    graph: "action_root",
    start: { name: "", label: "Start", to: "end", open: false, edge: null, locked: null },
    cards: [],
    folded: [],
    blackboard: [
      { key: "AlertRadius", type: "f32", value: 15, read_only: null, not_tried: true, tried: "no", set: { op: "blackboard", in: "action_root", key: "AlertRadius" } },
      { key: "IsHomeLocked", type: "bool", value: true, read_only: "Instance parameter (IsInstanceParam)", not_tried: true, tried: "no", set: null }
    ]
  });
  const { ctx, calls } = load(ok(v), () => ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=action_root"));
  const sideText = textOf(ctx.FT.ui.side);
  assert.match(sideText, /Action Root/);
  assert.match(sideText, /Blackboard \(2\)/);
  assert.match(sideText, /not tried/);
  const locks = walk(ctx.FT.ui.side).filter(n => n.className === "ft-lock");
  assert.equal(locks.length, 2);
  assert.match(locks[1].title, /IsInstanceParam/);
  const inputs = walk(ctx.FT.ui.side).filter(n => n.tagName === "INPUT");
  assert.equal(inputs.length, 2);
  inputs[0].value = "6.5";
  inputs[0].fire("change");
  await flush();
  assert.equal(calls[0].recipe.format, 2);
  assert.deepEqual(plain(calls[0].recipe.changes), [{ op: "action_root", row: "Run", prop: "Speed", to: 6.5 }]);
  inputs[1].value = "25";
  inputs[1].fire("change");
  await flush();
  assert.deepEqual(plain(calls[1].recipe.changes), [
    { op: "action_root", row: "Run", prop: "Speed", to: 6.5 },
    { op: "blackboard", in: "action_root", key: "AlertRadius", to: 25 }
  ]);
});

test("feat: grouped enemy picker filters out non-combat junk, groups variants, and jumps to live enemy", async () => {
  const enemies = [
    { enemy: "Enemy_IronKnuckle_White", base: "Enemy_IronKnuckle_White", name: "Iron Knuckle (White)", family: "Iron Knuckle", kind_type: "miniboss", has_recipe: true, in_place: true, non_combat: false },
    { enemy: "Enemy_IronKnuckle_Silver", base: "Enemy_IronKnuckle_Silver", name: "Iron Knuckle (Silver)", family: "Iron Knuckle", kind_type: "miniboss", has_recipe: false, in_place: true, non_combat: false },
    { enemy: "Enemy_C_KnuckleWhite", base: "Enemy_IronKnuckle_White", name: "Custom Iron Knuckle (White)", family: "Iron Knuckle", kind_type: "miniboss", has_recipe: true, in_place: false, non_combat: false },
    { enemy: "Enemy_IronKnuckle_White_Dictionary", base: "Enemy_IronKnuckle_White_Dictionary", name: "Iron Knuckle (White)", family: "Iron Knuckle", kind_type: "miniboss", has_recipe: false, in_place: true, non_combat: true },
    { enemy: "Enemy_C_MoblinClub", base: "Enemy_Moblin_Club", name: "Club Moblin", family: "Moblin", kind_type: "ordinary", has_recipe: true, in_place: false, non_combat: false }
  ];
  const { ctx } = load(ok(view()), null, null, (url, body) => {
    if (url === "/api/recolor/game" && body && body.op === "nearby") {
      return { status: 200, body: { actors: [{ name: "Enemy_IronKnuckle_White", key: "ik-1" }] } };
    }
    return null;
  });
  ctx.FT.enemies = enemies;
  await ctx.ftOpen();
  const whoBtn = walk(ctx.FT.ui.bar).find(n => n.className === "ft-who-btn");
  assert.ok(whoBtn);
  whoBtn.fire("click");
  const pop = walk(ctx.FT.ui.bar).find(n => n.className === "ft-picker");
  assert.ok(pop);
  const listEl = walk(pop).find(n => n.className === "ft-picker-list");
  const vars = walk(listEl).filter(n => n.className && n.className.includes("ft-var-btn"));
  assert.deepEqual(vars.map(v => v.dataset.enemy), ["Enemy_IronKnuckle_Silver", "Enemy_IronKnuckle_White", "Enemy_C_KnuckleWhite"]);
  assert.ok(!vars.some(v => v.dataset.enemy === "Enemy_IronKnuckle_White_Dictionary"));
  const search = walk(pop).find(n => n.className === "ft-search");
  search.value = "moblin";
  search.fire("input");
  const rows = walk(listEl).filter(n => n.className && n.className.includes("ft-single"));
  assert.deepEqual(rows.map(r => r.dataset.enemy), ["Enemy_C_MoblinClub"]);
  const jumpBtn = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-jump" || n.className === "ft-live-find");
  assert.ok(jumpBtn);
  jumpBtn.fire("click");
  await flush();
  assert.equal(ctx.FT.enemy, "Enemy_IronKnuckle_White");
});

test("bug: editing a v2 graph or v2 data file on a format-1 recipe promotes recipe.format to 2 while v1 edits stay format 1", async () => {
  const o = OVR();
  o.states[0].values = [val("Return to home", "", "EnemyCommonParam", ["IsReturnToHomePosition"], { value: true, base: true })];
  const v = view({ overview: o });
  v.levels[0].graph = "fight:LandBattle";
  v.levels.push({
    id: "brain",
    title: "Brain",
    graph: "brain",
    start: { name: "", label: "Start", to: "b1", open: false, edge: { from: "start" }, locked: null },
    cards: [card("b1", "action", "Wait", [exit("done", "done", "end")], { fields: [field({ key: "t", name: "Time", value: 10, set: { in: "brain", node: G("b1"), value: "Time" } })] })],
    folded: []
  });
  const a = load(ok(v, recipe()), () => ok(v));
  await a.ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await a.ctx.ftLinkTo("fight", "q", "a", "end");
  assert.equal(a.calls[0].recipe.format, 1);
  await a.ctx.ftApplyHash(new URLSearchParams("level=brain"));
  await a.ctx.ftLinkTo("brain", "b1", "done", "end");
  assert.equal(a.calls[1].recipe.format, 2);
  const b = load(ok(v, recipe()), () => ok(v));
  await b.ctx.ftApplyHash(new URLSearchParams("level=overview&card=appears"));
  const cb = walk(b.ctx.FT.ui.side).find(n => n.tagName === "INPUT" && n.type === "checkbox");
  assert.ok(cb);
  cb.checked = false;
  cb.fire("change");
  await flush();
  assert.equal(b.calls[0].recipe.format, 2);
  assert.deepEqual(plain(b.calls[0].recipe.changes), [{ op: "data", file: "EnemyCommonParam", path: "IsReturnToHomePosition", to: false }]);
});

test("feat: toolbar shows Anim f <frame> when frame is known and In game with clear tooltip when absent", async () => {
  const { ctx } = load(ok(view()));
  await ctx.ftOpen();
  ctx.FT.anim = { frame: null, frozen: false };
  ctx.ftDrawBar();
  let pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.ok(pill);
  assert.equal(pill.textContent, "In game");
  assert.doesNotMatch(pill.textContent, /Anim: live/);
  assert.match(pill.title, /Spawned Enemy_C_MoblinClub found nearby/);
  assert.match(pill.title, /feat\/fight-debugger/);
  ctx.FT.anim = { frame: 12.34, frozen: true };
  ctx.ftDrawBar();
  pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.equal(pill.textContent, "Anim f 12.3");
  assert.match(pill.title, /animation frame/);
});

test("feat: infinity-duration card linked to another card warns on card and inspector, cleared when finite or linked to end", async () => {
  const v = view();
  v.levels[0].cards = [
    card("look", "action", "Look around", [exit("done", "done", "stand")], { card: "look_around", duration: 0 }),
    card("stand", "action", "Stand still", [exit("done", "done", "end")], { card: "stand_still", duration: 0 }),
    card("finite", "action", "Look around", [exit("done", "done", "stand")], { card: "look_around", duration: 90 })
  ];
  v.levels[0].start.to = "look";
  const { ctx, root } = load(ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=look"));
  const lookEl = walk(root).find(n => n.dataset && n.dataset.id === "look");
  const standEl = walk(root).find(n => n.dataset && n.dataset.id === "stand");
  const finiteEl = walk(root).find(n => n.dataset && n.dataset.id === "finite");
  assert.match(textOf(lookEl), /⚠ ∞ blocks next/);
  assert.doesNotMatch(textOf(standEl), /⚠ ∞ blocks next/);
  assert.doesNotMatch(textOf(finiteEl), /⚠ ∞ blocks next/);
  const warnNote = walk(ctx.FT.ui.side).find(n => n.className.includes("ft-warn"));
  assert.ok(warnNote);
  assert.match(textOf(warnNote), /loops until interrupted/);
  assert.match(textOf(warnNote), /finite duration/);
});

test("bug: vanilla Look around with ResultPolicy 0 is finite and does not warn infinity blocks next", async () => {
  const v = view();
  v.levels[0].cards = [
    card("look", "action", "Look around", [exit("done", "done", "stand")], {
      fields: [{ key: "ResultPolicy", name: "Result policy", unit: "", value: 0 }]
    }),
    card("stand", "action", "Stand still", [exit("done", "done", "end")], {
      fields: [{ key: "ResultPolicy", name: "Result policy", unit: "", value: 2 }]
    })
  ];
  v.levels[0].start.to = "look";
  const { ctx, root } = load(ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=look"));
  const lookEl = walk(root).find(n => n.dataset && n.dataset.id === "look");
  assert.doesNotMatch(textOf(lookEl), /∞/);
  assert.doesNotMatch(textOf(lookEl), /⚠ ∞ blocks next/);
});

test("feat: locked exits label square pin with reason and unlinked editable exits show ends cue and tooltip", async () => {
  const v = view();
  v.levels[0].cards = [
    card("c1", "action", "Mixed Exits", [
      exit("fixed", "fixed", "end", { locked: "Engine returns to End.", edge: null }),
      exit("open_end", "next", null, { open: true, locked: null })
    ])
  ];
  v.levels[0].start.to = "c1";
  const { ctx, root } = load(ok(v));
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  const c1 = walk(root).find(n => n.dataset && n.dataset.id === "c1");
  const rows = walk(c1).filter(n => n.className.includes("ft-exit") && !n.className.includes("ft-exit-end"));
  assert.equal(rows.length, 2);
  const fixedPin = walk(rows[0]).find(n => n.className.includes("ft-pin"));
  assert.match(fixedPin.className, /ft-fixed/);
  assert.equal(fixedPin.title, "Locked exit (Engine returns to End.)");
  const openPin = walk(rows[1]).find(n => n.className.includes("ft-pin"));
  const endsCue = walk(rows[1]).find(n => n.className === "ft-exit-end");
  assert.ok(endsCue);
  assert.equal(endsCue.textContent, "ends");
  assert.match(openPin.className, /ft-open/);
  assert.equal(openPin.title, "Branch ends here — drag to link another card");
});

test("feat: live debugger highlights active cards/wires, shows brain/action/frame pill, steps frames, and plays action verbs", async () => {
  const v = view();
  v.levels[0].graph = "fight:LandBattle";
  v.levels[0].cards = [
    card("q1", "question", "In front?", [exit("yes", "yes", "act1"), exit("no", "no", "act2")], { nodes: [4] }),
    card("act1", "action", "Swing club", [exit("done", "done", "end")], {
      nodes: [12],
      fields: [field({ key: "ActionVerb", name: "ActionVerb", value: 112 })]
    }),
    card("act2", "action", "Stand still", [exit("done", "done", "end")], {
      nodes: [18],
      fields: [field({ key: "ActionVerb", name: "ActionVerb", value: 40 })]
    })
  ];
  v.levels[0].start.to = "q1";
  const aiPayload = {
    ok: true,
    key: "103.1",
    brain_verb: { id: 12, name: "LandBattle", status: 0, is_new: false },
    action_verb: { id: 112, name: "BasicAttack" },
    animations: [{ slot: 0, name: "AttackSwing", rate: 1.0, frame: 7.0, start_frame: 0.0, end_frame: 22.0, total_frames: 22.0 }],
    graphs: [
      { role: "brain", name: "Enemy_X.brain", active_cmd: 0, modules: [{ index: 0, active_nodes: [{ node_index: 4, state: 3, status: 0 }] }] },
      { role: "action", name: "Enemy_X.action.root", active_cmd: 0, modules: [{ index: 0, active_nodes: [{ node_index: 52, state: 3, status: 0 }] }] }
    ]
  };
  const { ctx, root, calls } = load(ok(v), null, null, (url, body) => {
    if (url === "/api/recolor/game" && body.op === "nearby") {
      return { status: 200, body: { ok: true, actors: [{ key: "103.1", file: "Enemy_C_MoblinClub", behaviour: "BasicAttack" }] } };
    }
    if (url === "/api/behavior/live" && body.op === "ai") return { status: 200, body: aiPayload };
    if (url === "/api/behavior/live" && body.op === "step") return { status: 200, body: { ok: true, key: "103.1", frames: body.frames, frozen: true } };
    if (url === "/api/behavior/live" && body.op === "invoke_verb") return { status: 200, body: { ok: true, applied: true, result: 0, seen_verb: body.verb } };
    return null;
  });
  await ctx.ftApplyHash(new URLSearchParams("level=fight&card=act1"));
  await flush();
  const pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.ok(pill);
  assert.equal(pill.textContent, "LandBattle › BasicAttack · AttackSwing f 7/22");

  const q1 = walk(root).find(n => n.dataset && n.dataset.id === "q1");
  const act1 = walk(root).find(n => n.dataset && n.dataset.id === "act1");
  const act2 = walk(root).find(n => n.dataset && n.dataset.id === "act2");
  assert.match(q1.className, /ft-live-on/);
  assert.match(act1.className, /ft-live-on/);
  assert.doesNotMatch(act2.className, /ft-live-on/);
  assert.match(textOf(q1), /LIVE/);

  const liveWires = walk(ctx.FT.ui.svg).filter(n => (n.attributes.class || "").includes("ft-wire-live"));
  assert.equal(liveWires.length, 2);

  const step1 = walk(ctx.FT.ui.bar).find(n => n.tagName === "BUTTON" && n.textContent === "+1f");
  const step5 = walk(ctx.FT.ui.bar).find(n => n.tagName === "BUTTON" && n.textContent === "+5f");
  assert.ok(step1 && step5);
  step1.fire("click");
  await new Promise(r => setImmediate(r));
  assert.ok(calls.some(c => c.url === "/api/behavior/live" && c.body.op === "step" && c.body.key === "103.1" && c.body.frames === 1));
  assert.equal(ctx.FT.anim.frozen, true);

  const playBtn = walk(act1).find(n => n.tagName === "BUTTON" && n.className.includes("ft-play-btn"));
  assert.ok(playBtn);
  playBtn.fire("click");
  await new Promise(r => setImmediate(r));
  assert.ok(calls.some(c => c.url === "/api/behavior/live" && c.body.op === "invoke_verb" && c.body.key === "103.1" && c.body.verb === 112));
  assert.match(ctx.FT.tell, /Triggered “Swing club” \(verb 112\)/);

  const sidePlay = walk(ctx.FT.ui.side).find(n => n.tagName === "BUTTON" && n.className.includes("ft-play-side"));
  assert.ok(sidePlay);
});

test("feat: live debugger falls back cleanly to In game pill when /api/behavior/live returns 501", async () => {
  const v = view();
  v.levels[0].cards = [
    card("act1", "action", "Swing club", [exit("done", "done", "end")], {
      fields: [field({ key: "ActionVerb", name: "ActionVerb", value: 112 })]
    })
  ];
  v.levels[0].start.to = "act1";
  const { ctx, root } = load(ok(v), null, null, (url, body) => {
    if (url === "/api/recolor/game" && body.op === "nearby") {
      return { status: 200, body: { ok: true, actors: [{ key: "103.1", file: "Enemy_C_MoblinClub", behaviour: "BasicAttack" }] } };
    }
    if (url === "/api/behavior/live") return { status: 501, body: { error: "unsupported" } };
    return null;
  });
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.equal(ctx.FT.aiGone, true);
  const pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.ok(pill);
  assert.equal(pill.textContent, "In game: BasicAttack");
  assert.equal(walk(ctx.FT.ui.bar).find(n => n.tagName === "BUTTON" && n.textContent === "+1f"), undefined);
  assert.equal(walk(root).find(n => n.className && n.className.includes("ft-play-btn")), undefined);
});

test("feat: live debugger matches ls4ctl actors payload with id and name fields", async () => {
  const v = view();
  v.levels[0].cards = [
    card("act1", "action", "Swing club", [exit("done", "done", "end")], {
      fields: [field({ key: "ActionVerb", name: "ActionVerb", value: 112 })]
    })
  ];
  v.levels[0].start.to = "act1";
  const calls = [];
  const { ctx } = load(ok(v), null, null, (url, body) => {
    calls.push({ url, body });
    if (url === "/api/recolor/game" && body.op === "nearby") {
      return { status: 200, body: { ok: true, actors: [{ id: "103.1", name: "Enemy_C_MoblinClub" }] } };
    }
    if (url === "/api/behavior/live" && body.op === "ai") {
      return {
        status: 200,
        body: {
          ok: true,
          brain_verb: { id: 12, name: "LandBattle" },
          action_verb: { id: 112, name: "BasicAttack" },
          graphs: [],
          animations: [{ slot: 0, name: "AttackSwing", frame: 4.0, total_frames: 20.0 }]
        }
      };
    }
    return null;
  });
  await ctx.ftApplyHash(new URLSearchParams("level=fight"));
  await flush();
  assert.ok(calls.some(c => c.url === "/api/behavior/live" && c.body.op === "ai" && c.body.key === "103.1"));
  assert.equal(ctx.FT.anim.key, "103.1");
  const pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.equal(pill.textContent, "LandBattle › BasicAttack · AttackSwing f 4/20");
});

test("feat: + New modal filters vanilla bases, posts to /api/behavior/create, and opens the new custom enemy", async () => {
  let enemyList = [{ enemy: "Enemy_C_MoblinClub", base: "Enemy_Moblin_Club", name: "Moblin Club", has_recipe: true }];
  const bases = [
    { id: "Enemy_DungeonBoss_Gohma", name: "Queen Gohma" },
    { id: "Enemy_Keese", name: "Keese" },
    { id: "Enemy_Moblin_Club", name: "Moblin" }
  ];
  const createdView = view({ enemy: "Enemy_C_DarkGohma", base: "Enemy_DungeonBoss_Gohma", enemy_name: "DarkGohma" });
  const createdRecipe = { format: 2, enemy: "Enemy_C_DarkGohma", base: "Enemy_DungeonBoss_Gohma", changes: [] };
  const { ctx, root, calls, globals } = load(ok(view()), null, null, (url, body) => {
    if (url === "/api/behavior/enemies") return { status: 200, body: { enemies: enemyList, bases } };
    if (url === "/api/behavior/create") {
      enemyList = enemyList.concat([{ enemy: body.enemy, base: body.base, name: "DarkGohma", has_recipe: true }]);
      return { status: 200, body: { ok: true, enemy: body.enemy, base: body.base, view: createdView, recipe: createdRecipe } };
    }
    return null;
  });
  await ctx.ftOpen();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.FT.bases.length, 3);
  const newBtn = walk(ctx.FT.ui.bar).find(n => n.className === "ft-new-btn");
  assert.ok(newBtn, "+ New button should render in toolbar");
  assert.equal(newBtn.textContent, "+ New");
  newBtn.fire("click");
  const search = walk(root).find(n => n.className === "ft-new-search");
  const baseSel = walk(root).find(n => n.className === "ft-new-base");
  const nameIn = walk(root).find(n => n.className === "ft-new-enemy");
  assert.ok(search && baseSel && nameIn);
  assert.equal(baseSel.children.length, 3);
  search.value = "gohma";
  search.fire("input");
  assert.equal(baseSel.children.length, 1);
  assert.equal(baseSel.children[0].value, "Enemy_DungeonBoss_Gohma");
  nameIn.value = "Enemy_C_DarkGohma";
  nameIn.fire("input");
  const createBtn = walk(root).find(n => n.tagName === "BUTTON" && n.textContent === "Create");
  assert.ok(createBtn);
  createBtn.fire("click");
  await new Promise(r => setTimeout(r, 0));
  const post = calls.find(c => c.url === "/api/behavior/create");
  assert.deepEqual(post.body, { enemy: "Enemy_C_DarkGohma", base: "Enemy_DungeonBoss_Gohma" });
  assert.equal(ctx.FT.creating, null);
  assert.equal(ctx.FT.enemy, "Enemy_C_DarkGohma");
  assert.equal(ctx.FT.recipe.format, 2);
  assert.equal(ctx.FT.enemies.length, 2);
  newBtn.fire("click");
  assert.ok(ctx.FT.creating);
  for (const fn of globals.keydown || []) fn({ key: "Escape", target: nameIn, preventDefault() {} });
  assert.equal(ctx.FT.creating, null);
});

test("feat: Add card drawer groups move-editor questions and actions and filters by card ID", async () => {
  const v = view({
    addable: {
      checked_animations: true,
      cards: [
        { card: "is_brain_verb", name: "Is brain state?", kind: "question", says: "True when in brain state", usable: true, reason: null, tested: true, fields: [] },
        { card: "wall_hit", name: "Hit a wall?", kind: "question", says: "True when hitting a wall", usable: true, reason: null, tested: true, fields: [] },
        { card: "shoot_aimed_projectile", name: "Shoot aimed projectile", kind: "action", says: "Aim and shoot", usable: true, reason: null, tested: true, fields: [] },
        { card: "face_home", name: "Shockwave follows facing", kind: "modifier", says: "Shockwave follows facing", usable: true, reason: null, tested: true, fields: [] }
      ]
    }
  });
  const { ctx, root } = load(ok(v));
  await ctx.ftOpen();
  const addBtn = walk(root).find(n => n.tagName === "BUTTON" && n.textContent === "Add card");
  addBtn.fire("click");
  const sideText = textOf(ctx.FT.ui.side);
  assert.match(sideText, /Logic \/ Conditions/);
  assert.match(sideText, /Actions/);
  assert.match(sideText, /Modifiers/);
  assert.match(sideText, /Is brain state\?/);
  assert.match(sideText, /Shoot aimed projectile/);
  assert.match(sideText, /Shockwave follows facing/);
  const search = walk(ctx.FT.ui.side).find(n => n.className === "ft-drawer-search");
  search.value = "wall_hit";
  search.fire("input");
  const filtered = textOf(ctx.FT.ui.side);
  assert.match(filtered, /Hit a wall\?/);
  assert.doesNotMatch(filtered, /Shoot aimed projectile/);
});

test("feat: ftAnimPoll skips /api/recolor/game when RecolorStudio is present and no game is live", async () => {
  const calls = [];
  const { ctx } = load(ok(view()), null, null, (url, body) => {
    calls.push({ url, body });
    if (url === "/api/recolor/game" && body.op === "nearby") {
      return { status: 200, body: { ok: true, actors: [{ key: "103.1", file: "Enemy_C_MoblinClub", behaviour: "BasicAttack" }] } };
    }
    return null;
  });
  ctx.window.RecolorStudio = { pollLive() {} };
  await ctx.ftOpen();
  await flush();
  assert.equal(calls.filter(c => c.url === "/api/recolor/game").length, 0);
  ctx.window.FightStudio.setLive({ live: false });
  await flush();
  assert.equal(calls.filter(c => c.url === "/api/recolor/game").length, 0);
  ctx.window.FightStudio.setLive({ live: true });
  await flush();
  assert.equal(calls.filter(c => c.url === "/api/recolor/game").length, 1);
  ctx.window.FightStudio.setLive({ live: false });
  assert.equal(ctx.FT.anim, null);
});

test("feat: ftDurInfo keys infinity badge on ActionVerb 40/73 and excludes verb 72", async () => {
  const { ctx } = load(ok(view()));
  assert.equal(ctx.ftDurInfo(card("v72", "action", "Look around", [], { fields: [field({ key: "ActionVerb", value: 72 }), field({ key: "ResultPolicy", value: 1 })] })), null);
  assert.equal(ctx.ftDurInfo(card("v73", "action", "Look around", [], { fields: [field({ key: "ActionVerb", value: 73 }), field({ key: "ResultPolicy", value: 1 })] })).text, "∞");
  assert.equal(ctx.ftDurInfo(card("v73_rp0", "action", "Look around", [], { fields: [field({ key: "ActionVerb", value: 73 }), field({ key: "ResultPolicy", value: 0 })] })), null);
  assert.equal(ctx.ftDurInfo(card("v40", "action", "Stand still", [], { fields: [field({ key: "ActionVerb", value: 40 })] })).text, "∞");
});

test("feat: in-place vanilla enemy labels cleanly and round-trips Normal -> Enhanced -> Normal", async () => {
  const vanillaRec = {
    format: 2,
    enemy: "Enemy_IronKnuckle_White",
    base: "Enemy_IronKnuckle_White",
    changes: [],
    enhanced: [
      { op: "behavior", id: "feint", card: "feint", values: { command: "BasicAttack", variation: "Feint", chance: 30, at: 17, hold: 24, mode: "sway" } }
    ]
  };
  const feintCard = {
    id: "feint",
    card: "feint",
    name: "Attack feint",
    summary: "Two-move feint.",
    values: { command: "BasicAttack", variation: "Feint", chance: 30, at: 17, hold: 24, mode: "sway" },
    params: [
      { key: "command", name: "Attack command", unit: "", type: "str", value: "BasicAttack", default: "BasicAttack", choices: [] },
      { key: "variation", name: "Variation name", unit: "", type: "str", value: "Feint", default: "Feint", choices: [] },
      { key: "chance", name: "Feint chance", unit: "%", type: "s32", value: 30, default: 30, choices: [] },
      { key: "at", name: "Wind-up frame", unit: "frames", type: "s32", value: 17, default: 17, choices: [] },
      { key: "hold", name: "Hold length", unit: "frames", type: "s32", value: 24, default: 24, choices: [] },
      { key: "mode", name: "Hold style", unit: "", type: "str", value: "sway", default: "sway", choices: ["sway", "freeze"] }
    ]
  };
  const makeV = enhanced => view({
    enemy: "Enemy_IronKnuckle_White",
    base: "Enemy_IronKnuckle_White",
    enemy_name: "White Iron Knuckle",
    overview: { ...OVR(), behaviors: enhanced ? [feintCard] : [] }
  });
  const answers = [ok(makeV(true), vanillaRec), ok(makeV(false), vanillaRec)];
  const { ctx, calls } = load(ok(makeV(false), vanillaRec), () => answers.shift());
  ctx.FT.enemy = "Enemy_IronKnuckle_White";
  ctx.FT.enemies = [
    { enemy: "Enemy_IronKnuckle_White", base: "Enemy_IronKnuckle_White", name: "White Iron Knuckle", has_recipe: true, in_place: true },
    { enemy: "Enemy_C_KnuckleWhite", base: "Enemy_IronKnuckle_White", name: "White Iron Knuckle", has_recipe: true, in_place: false }
  ];
  await ctx.ftApplyHash(new URLSearchParams("enemy=Enemy_IronKnuckle_White&level=overview"));
  const whoBtn = walk(ctx.FT.ui.bar).find(n => n.className === "ft-who-btn");
  assert.ok(whoBtn);
  assert.match(textOf(whoBtn), /White Iron Knuckle/);
  assert.match(textOf(whoBtn), /Vanilla/);
  assert.match(textOf(ctx.FT.ui.side), /in-place vanilla/);
  assert.doesNotMatch(textOf(ctx.FT.ui.side), /Attack feint/);
  const mode = walk(ctx.FT.ui.bar).find(n => n.className === "ft-mode");
  mode.value = "Enhanced";
  mode.fire("change");
  await flush();
  assert.deepEqual(plain(calls[0].body.paused), []);
  assert.match(textOf(ctx.FT.ui.side), /Attack feint/);
  const modeSel = walk(ctx.FT.ui.side).find(n => n.tagName === "SELECT");
  assert.ok(modeSel);
  assert.deepEqual(modeSel.children.map(o => o.textContent), ["sway", "freeze"]);
  mode.value = "Normal";
  mode.fire("change");
  await flush();
  assert.equal(calls[1].body.paused, undefined);
  assert.doesNotMatch(textOf(ctx.FT.ui.side), /Attack feint/);
  assert.equal(ctx.FT.paused, undefined);
});

test("feat: attack_chain str_list steps input parses comma-separated commands and pairs with trigger", async () => {
  const chainCard = {
    id: "combo",
    card: "attack_chain",
    name: "Attack Chain",
    summary: "Custom chain.",
    values: { move: "Any: opening after basic attack", trigger: "", steps: [], gap: 6, recovery: 36 },
    params: [
      { key: "move", name: "Sequence", unit: "", type: "str", value: "Any: opening after basic attack", default: "Any: opening after basic attack", choices: ["Any: opening after basic attack"] },
      { key: "trigger", name: "Trigger action", unit: "", type: "str", value: "", default: "", choices: [] },
      { key: "steps", name: "Chain steps", unit: "", type: "str_list", value: [], default: [], choices: [] },
      { key: "gap", name: "Between actions", unit: "frames", type: "s32", value: 6, default: 6, choices: [] },
      { key: "recovery", name: "Opening", unit: "frames", type: "s32", value: 36, default: 36, choices: [] }
    ]
  };
  const rec = { format: 2, enemy: "Enemy_IronKnuckle_White", base: "Enemy_IronKnuckle_White", changes: [{ op: "behavior", id: "combo", card: "attack_chain", values: { gap: 6, recovery: 36 } }] };
  const v = view({ enemy: "Enemy_IronKnuckle_White", base: "Enemy_IronKnuckle_White", overview: { ...OVR(), behaviors: [chainCard] } });
  const { ctx, calls } = load(ok(v, rec), () => ok(v, rec));
  await ctx.ftApplyHash(new URLSearchParams("level=overview"));
  const stepsInp = walk(ctx.FT.ui.side).find(n => n.className === "ft-input ft-input-list");
  assert.ok(stepsInp);
  stepsInp.value = "BasicAttack, LargeAttack";
  stepsInp.fire("change");
  await flush();
  assert.deepEqual(plain(calls[0].recipe.changes[0].values.steps), ["BasicAttack", "LargeAttack"]);
  assert.equal(calls[0].recipe.changes[0].values.trigger, "BasicAttack");
});

test("bug: switching enemies ignores a slow earlier view response and never saves the wrong enemy", async () => {
  const deferred = {};
  const makeDef = () => {
    let resolve;
    const p = new Promise(r => { resolve = r; });
    return { p, resolve };
  };
  const { ctx, win, calls } = load(ok(view()), () => ok(view()));
  ctx.fetch = async (url, opts) => {
    if (!opts && url.startsWith("/api/behavior/view?enemy=")) {
      const enemy = decodeURIComponent(url.split("enemy=")[1]);
      const d = makeDef();
      (deferred[enemy] = deferred[enemy] || []).push(d);
      return reply(await d.p);
    }
    if (!opts) return reply({ status: 404, body: { error: "not found" } });
    const body = JSON.parse(opts.body);
    calls.push({ url, recipe: body.recipe, body });
    return reply(ok(view({ enemy: body.recipe.enemy }), body.recipe));
  };
  const openA = win.FightStudio.applyHash("enemy=Enemy_A");
  ctx.ftSelectEnemy("Enemy_B");
  assert.equal(ctx.FT.enemy, "Enemy_B");
  assert.equal(ctx.FT.recipe, null);
  assert.equal(ctx.ftSave(), undefined);
  assert.equal(calls.length, 0);
  const viewA = view({ enemy: "Enemy_A", enemy_name: "Enemy A" });
  const recA = { format: 1, enemy: "Enemy_A", base: "Enemy_Y", changes: [] };
  const viewB = view({ enemy: "Enemy_B", enemy_name: "Enemy B" });
  const recB = { format: 1, enemy: "Enemy_B", base: "Enemy_Y", changes: [] };
  deferred.Enemy_B[0].resolve(ok(viewB, recB));
  await flush();
  assert.equal(ctx.FT.enemy, "Enemy_B");
  assert.equal(ctx.FT.view.enemy, "Enemy_B");
  assert.equal(ctx.FT.recipe.enemy, "Enemy_B");
  deferred.Enemy_A[0].resolve(ok(viewA, recA));
  await openA;
  await flush();
  assert.equal(ctx.FT.enemy, "Enemy_B");
  assert.equal(ctx.FT.view.enemy, "Enemy_B");
  assert.equal(ctx.FT.recipe.enemy, "Enemy_B");
  assert.equal(ctx.FT.saved.enemy, "Enemy_B");
  const openC = win.FightStudio.applyHash("enemy=Enemy_C");
  const viewC = view({ enemy: "Enemy_C", enemy_name: "Enemy C" });
  const recC = { format: 1, enemy: "Enemy_C", base: "Enemy_Y", changes: [] };
  assert.equal(deferred.Enemy_C.length, 1);
  deferred.Enemy_C[0].resolve(ok(viewC, recC));
  await openC;
  assert.equal(ctx.FT.enemy, "Enemy_C");
  assert.equal(ctx.FT.recipe.enemy, "Enemy_C");
});

test("bug: switching enemies via picker, hash, or create asks before discarding unsaved edits", async () => {
  const recA = { format: 1, enemy: "Enemy_A", base: "Enemy_Y", changes: [] };
  const recB = { format: 1, enemy: "Enemy_B", base: "Enemy_Y", changes: [] };
  const viewA = view({ enemy: "Enemy_A", enemy_name: "Enemy A" });
  const viewB = view({ enemy: "Enemy_B", enemy_name: "Enemy B" });
  const fetched = [];
  const { ctx, win, calls, hashes } = load(ok(viewA, recA), (url, r) => ok(viewA, r));
  ctx.fetch = async (url, opts) => {
    if (!opts && url.startsWith("/api/behavior/view?enemy=")) {
      const enemy = decodeURIComponent(url.split("enemy=")[1]);
      fetched.push(enemy);
      return reply(enemy === "Enemy_B" ? ok(viewB, recB) : ok(viewA, recA));
    }
    if (!opts) return reply({ status: 404, body: { error: "not found" } });
    const body = JSON.parse(opts.body);
    calls.push({ url, recipe: body.recipe, body });
    return reply(ok(viewA, body.recipe));
  };
  await win.FightStudio.applyHash("enemy=Enemy_A");
  ctx.FT.recipe.changes.push({ op: "set", in: "fight:F", node: G("q"), value: "Range", to: 99 });
  assert.equal(ctx.ftDirty(), true);
  const prompts = [];
  win.confirm = msg => { prompts.push(msg); return false; };
  ctx.ftSelectEnemy("Enemy_B");
  assert.equal(prompts.length, 1);
  assert.match(prompts[0], /Discard unsaved changes/);
  assert.equal(ctx.FT.enemy, "Enemy_A");
  assert.equal(ctx.ftDirty(), true);
  assert.equal(ctx.FT.recipe.changes.length, 1);
  assert.deepEqual(fetched, ["Enemy_A"]);
  const hashesBefore = hashes.length;
  await win.FightStudio.applyHash("enemy=Enemy_B&level=fight");
  assert.equal(prompts.length, 2);
  assert.equal(ctx.FT.enemy, "Enemy_A");
  assert.equal(ctx.ftDirty(), true);
  assert.ok(hashes.length > hashesBefore);
  assert.match(hashes[hashes.length - 1], /enemy=Enemy_A/);
  ctx.FT.bases = [{ id: "Enemy_Y", name: "Base Y" }];
  ctx.ftOpenCreateModal();
  ctx.FT.creating.base = "Enemy_Y";
  ctx.FT.creating.enemy = "Enemy_C_NewFoe";
  await ctx.ftSubmitCreate();
  assert.equal(prompts.length, 3);
  assert.equal(ctx.FT.enemy, "Enemy_A");
  assert.equal(calls.filter(c => c.url === "/api/behavior/create").length, 0);
  win.confirm = () => true;
  ctx.ftSelectEnemy("Enemy_B");
  await flush();
  assert.equal(ctx.FT.enemy, "Enemy_B");
  assert.equal(ctx.FT.recipe.enemy, "Enemy_B");
  assert.equal(ctx.ftDirty(), false);
  assert.deepEqual(fetched, ["Enemy_A", "Enemy_B"]);
});

test("bug: live poll does not steal bar focus or let Backspace delete a card while picker is open", async () => {
  let frame = 12.5;
  const removable = card("added_1", "action", "Added Move", [exit("done", "done", "end")], {
    card: "wait",
    node: "added_1",
    remove: { ok: true, node: "added_1", reason: null }
  });
  const baseV = view({ enemy: "Enemy_C_MoblinClub", enemy_name: "Club Moblin" });
  baseV.levels[0].cards.push(removable);
  const baseRec = { format: 1, enemy: "Enemy_C_MoblinClub", base: "Enemy_Moblin", changes: [{ op: "add", in: "fight:F", id: "added_1", card: "wait" }] };
  const liveHandler = (url, body) => {
    if (url === "/api/behavior/enemies") {
      return {
        status: 200,
        body: {
          enemies: [
            { enemy: "Enemy_C_MoblinClub", base: "Enemy_Moblin", name: "Club Moblin", has_recipe: true, in_place: false },
            { enemy: "Enemy_Stalfos", base: "Enemy_Stalfos", name: "Stalfos", has_recipe: false, in_place: true }
          ],
          bases: []
        }
      };
    }
    if (url === "/api/recolor/game" && body && body.op === "nearby") {
      return {
        status: 200,
        body: { actors: [{ id: "k1", name: "Enemy_C_MoblinClub", anim_frame: frame, behaviour: "BasicAttack" }] }
      };
    }
    if (url === "/api/behavior/live" && body && body.op === "ai") {
      return {
        status: 200,
        body: {
          brain_verb: { id: 1, name: "LandBattle" },
          action_verb: { id: 2, name: "BasicAttack" },
          animations: [{ name: "Swing", frame, total_frames: 40 }],
          graphs: []
        }
      };
    }
    return null;
  };
  const { ctx, win, doc, globals, calls } = load(ok(baseV, baseRec), () => ok(baseV, baseRec), null, liveHandler);
  await win.FightStudio.open();
  await flush();
  ctx.FT.card = "added_1";
  ctx.FT.pickerOpen = true;
  ctx.ftDrawBar();
  const search = walk(ctx.FT.ui.bar).find(n => n.className === "ft-search");
  assert.ok(search);
  doc.activeElement = search;
  await ctx.ftAnimPoll();
  assert.equal(ctx.FT.ui.bar.contains(search), true);
  doc.activeElement = { tagName: "BODY" };
  const checksBefore = calls.filter(c => c.url === "/api/behavior/check").length;
  for (const fn of globals.keydown || []) fn({ key: "Backspace", target: doc.activeElement, preventDefault() {} });
  await flush();
  assert.equal(calls.filter(c => c.url === "/api/behavior/check").length, checksBefore);
  ctx.FT.pickerOpen = false;
  ctx.ftDrawBar();
  const pauseBtn = walk(ctx.FT.ui.bar).find(n => n.tagName === "BUTTON" && n.textContent === "Pause");
  const pill = walk(ctx.FT.ui.bar).find(n => n.className === "ft-live-pill");
  assert.ok(pauseBtn);
  assert.ok(pill);
  doc.activeElement = pauseBtn;
  frame = 24.0;
  await ctx.ftAnimPoll();
  assert.equal(ctx.FT.ui.bar.contains(pauseBtn), true);
  assert.match(pill.textContent, /24\/40/);
  doc.activeElement = { tagName: "BODY" };
  for (const fn of globals.keydown || []) fn({ key: "Backspace", target: doc.activeElement, preventDefault() {} });
  await flush();
  assert.equal(calls.filter(c => c.url === "/api/behavior/check").length, checksBefore + 1);
});

test("feat: fight.js contains zero comments and zero unsafe DOM sinks", () => {
  for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write"]) {
    assert.equal(src.includes(bad), false, "fight.js must not contain " + bad);
  }
  assert.equal(/\beval\s*\(/.test(src), false, "fight.js must not call eval");
  assert.equal(src.includes("/*"), false, "fight.js must not contain block comments");
  const stripped = src.replace(/https?:\/\/[^\s"']+/g, "");
  assert.equal(stripped.includes("//"), false, "fight.js must not contain line comments");
});
