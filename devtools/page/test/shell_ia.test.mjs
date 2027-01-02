import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const read = name => fs.readFileSync(path.join(pageDir, name), "utf8");

function makeDom() {
  const ids = new Map();
  const docListeners = {};
  const mkEl = (tag, id) => {
    const listeners = {};
    const node = {
      tagName: String(tag).toUpperCase(),
      children: [],
      parent: null,
      style: {},
      dataset: {},
      attributes: {},
      className: "",
      textContent: "",
      value: "",
      title: "",
      hidden: false,
      listeners,
      setAttribute(k, v) {
        node.attributes[k] = String(v);
        if (k === "id") { node.id = String(v); ids.set(node.id, node); }
      },
      addEventListener(type, fn) {
        (listeners[type] = listeners[type] || []).push(fn);
      },
      dispatch(type, ev) {
        const e = Object.assign({ target: node, stopPropagation() {}, preventDefault() {} }, ev || {});
        return (listeners[type] || []).map(fn => fn(e));
      },
      click() {
        return node.dispatch("click");
      },
      append(...kids) {
        for (const k of kids) {
          if (k === null || k === undefined) continue;
          if (typeof k === "object") k.parent = node;
          node.children.push(k);
        }
      },
      replaceChildren(...kids) {
        node.children = [];
        node.append(...kids);
      }
    };
    node.classList = {
      toggle(cls, on) {
        const set = new Set(node.className.split(/\s+/).filter(Boolean));
        if (on) set.add(cls); else set.delete(cls);
        node.className = [...set].join(" ");
      },
      add(cls) { node.classList.toggle(cls, true); },
      remove(cls) { node.classList.toggle(cls, false); },
      contains(cls) { return node.className.split(/\s+/).includes(cls); }
    };
    if (id) { node.id = id; ids.set(id, node); }
    return node;
  };
  const descendants = (root, tag, out) => {
    for (const c of root.children) {
      if (!c || typeof c !== "object" || !c.tagName) continue;
      if (c.tagName === tag) out.push(c);
      descendants(c, tag, out);
    }
    return out;
  };
  const doc = {
    body: { dataset: { tab: "map" } },
    createElement: tag => mkEl(tag),
    createTextNode: text => ({ nodeType: 3, textContent: String(text) }),
    getElementById: id => ids.get(id) || null,
    querySelectorAll(sel) {
      const m = /^#([\w-]+) (\w+)$/.exec(sel);
      const root = m ? ids.get(m[1]) : null;
      return root ? descendants(root, m[2].toUpperCase(), []) : [];
    },
    addEventListener(type, fn) {
      (docListeners[type] = docListeners[type] || []).push(fn);
    },
    dispatch(type, ev) {
      for (const fn of docListeners[type] || []) fn(ev || {});
    }
  };
  return { doc, mkEl, byId: id => doc.getElementById(id) };
}

function textOf(node) {
  if (typeof node === "string") return node;
  if (!node || typeof node !== "object") return "";
  if (node.nodeType === 3) return node.textContent;
  if (node.children && node.children.length) return node.children.map(textOf).join("");
  return node.textContent || "";
}

function subBar(dom, id, subs) {
  const bar = dom.mkEl("div", id);
  for (const s of subs) {
    const b = dom.mkEl("button");
    b.dataset.sub = s;
    bar.append(b);
  }
  return bar;
}

function loadShell(startHash, winExtra) {
  const dom = makeDom();
  for (const t of ["map", "data", "logic", "actor-mod", "romfs", "settings"]) {
    dom.mkEl("button", "tab-" + t);
    dom.mkEl("div", "panel-" + t);
  }
  for (const id of ["panel-files", "panel-graph", "panel-groups", "panel-flags", "panel-romfs-actors", "panel-recolor", "sc-panel", "panel-behavior", "panel-scores", "dt-table", "dt-goalbar"]) dom.mkEl("div", id);
  const romfsBar = subBar(dom, "romfs-subtabs", ["files", "graph", "groups", "flags", "actors"]);
  const actorBar = subBar(dom, "actor-mod-subtabs", ["color", "scale", "behavior"]);
  const bridge = { groups: [], kinds: [], openGroup(k) { bridge.groups.push(k); }, openKind(k) { bridge.kinds.push(k); } };
  const frame = dom.mkEl("iframe", "graph-frame");
  frame.contentWindow = { GraphBridge: bridge, location: { pathname: "/graph/logic-graphs.html" }, postMessage() {} };
  const calls = [];
  const studio = (name, params) => ({
    open(arg) { calls.push([name, "open", arg === undefined ? null : arg]); },
    applyHash(p) { calls.push([name, "applyHash", p.toString()]); },
    getHashParams: () => params.value
  });
  const params = { files: { value: "" }, groups: { value: "" }, flags: { value: "" }, actors: { value: "" }, color: { value: "" }, data: { value: "" } };
  const winListeners = {};
  const loc = { hash: startHash || "", pathname: "/", search: "" };
  const pushes = [];
  const history = {
    pushState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; pushes.push(url); },
    replaceState(_s, _t, url) { loc.hash = url.startsWith("#") ? url : ""; }
  };
  const win = Object.assign({
    innerWidth: 1280,
    location: loc,
    history,
    LONGSHOT_MOD: true,
    FilesStudio: studio("files", params.files),
    GroupsStudio: studio("groups", params.groups),
    FlagsStudio: studio("flags", params.flags),
    ActorsStudio: studio("actors", params.actors),
    RecolorStudio: studio("color", params.color),
    DataStudio: studio("data", params.data),
    addEventListener(type, fn) { (winListeners[type] = winListeners[type] || []).push(fn); },
    dispatchEvent() {},
    dispatch(type, ev) { for (const fn of winListeners[type] || []) fn(ev || {}); }
  }, winExtra || {});
  const sandbox = { document: dom.doc, window: win, location: loc, history, URLSearchParams, setTimeout, Event: function Event(type) { this.type = type; } };
  vm.createContext(sandbox);
  vm.runInContext(read("shell.js"), sandbox, { filename: "shell.js" });
  dom.doc.dispatch("DOMContentLoaded");
  const go = hash => { loc.hash = hash; win.dispatch("hashchange"); };
  const shown = id => dom.byId(id).style.display === "flex";
  const subOn = (bar, sub) => bar.children.find(b => b.dataset.sub === sub).classList.contains("on");
  return { dom, win, loc, calls, params, pushes, frame, bridge, go, shown, romfsBar, actorBar, subOn, dt: win.DevTools };
}

test("index.html lays out Map, Data, Logic, Actor Modifier, RomFS, Settings with their sub-tabs", () => {
  const html = read("index.html");
  const tabs = html.slice(html.indexOf('<div id="tabs">'), html.indexOf('<div id="panel-map">'));
  const tabIds = [...tabs.matchAll(/<button id="tab-([a-z-]+)"[^>]*>([^<]+)</g)].map(m => [m[1], m[2]]);
  assert.deepEqual(tabIds, [["map", "Map"], ["data", "Data"], ["logic", "Logic"], ["actor-mod", "Actor Modifier"], ["lighting", "Lighting"], ["ui-editor", "UI Editor"], ["romfs", "RomFS"], ["settings", "Settings"]]);
  const subs = id => {
    const m = new RegExp('<div id="' + id + '"[^>]*>(.*?)</div>').exec(html);
    assert.ok(m, id + " exists");
    return [...m[1].matchAll(/data-sub="([a-z_]+)">([^<]+)</g)].map(x => [x[1], x[2]]);
  };
  assert.deepEqual(subs("dt-subtabs"), [["kinds", "Enemy Kinds"], ["placements", "Enemy Placements"], ["gates", "Gates"], ["hazards", "Hazards"], ["enemy_rando_difficulty", "Enemy Rando Difficulty"], ["score_manager", "Score Manager"]]);
  assert.deepEqual(subs("romfs-subtabs"), [["files", "Files"], ["graph", "Graph"], ["groups", "AiGroups"], ["flags", "Flags"], ["actors", "Actors"]]);
  assert.match(html, /<button class="on" data-sub="files">Files</);
  assert.deepEqual(subs("actor-mod-subtabs"), [["color", "Color"], ["scale", "Scale"], ["behavior", "Enemy Behavior"]]);
  const order = ['id="panel-romfs"', 'id="panel-files"', 'id="files-notice"', 'id="files-tree"', 'id="files-details"', 'id="panel-graph"', 'id="graph-frame"', 'id="panel-groups"', 'id="rg-table"', 'id="panel-flags"', 'id="fl-table"', 'id="panel-romfs-actors"', 'id="ra-table"', 'id="panel-actor-mod"', 'id="sc-panel"', 'id="panel-recolor"', 'id="rc-params-grid"', 'id="panel-settings"'];
  const at = order.map(s => html.indexOf(s));
  assert.equal(at.includes(-1), false, "every RomFS and Actor Modifier container exists");
  assert.deepEqual(at, [...at].sort((a, b) => a - b), "containers nest in the expected order");
  for (const gone of ['id="tab-graph"', 'id="tab-flags"', 'id="tab-recolor"', "UI Manager", 'data-sub="ui_manager"']) {
    assert.equal(html.includes(gone), false, gone + " is gone");
  }
  assert.ok(html.includes('<script src="groups.js"></script>'));
  assert.ok(html.includes('<script src="files.js"></script>'));
});

test("shell.js, files.js, groups.js and index.html stay pure DOM with zero comments", () => {
  for (const name of ["shell.js", "files.js", "groups.js", "index.html"]) {
    const src = read(name);
    for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "<!--"]) {
      assert.equal(src.includes(bad), false, name + " must not contain " + bad);
    }
    assert.equal(/\beval\s*\(/.test(src), false, name + " must not call eval");
  }
  for (const name of ["shell.js", "files.js", "groups.js"]) {
    assert.equal(read(name).includes("//"), false, name + " must not contain line comments");
    assert.equal(read(name).includes("/*"), false, name + " must not contain block comments");
  }
  const style = /<style>([\s\S]*?)<\/style>/.exec(read("index.html"));
  assert.ok(style, "index.html has a style block");
  assert.equal(style[1].includes("/*"), false, "index.html CSS must not contain block comments");
});

test("parseHashTab maps new and legacy hashes onto the six top-level tabs", () => {
  const { dt } = loadShell("");
  const cases = {
    "#tab=romfs": "romfs", "#tab=romfs&sub=flags": "romfs", "#tab=graph&g=x": "romfs", "#tab=flags&q=x": "romfs",
    "#tab=data&sub=groups": "romfs", "#g=x": "romfs", "#logic-graphs?g=x": "romfs", "#enemy-tables?sub=groups": "romfs",
    "#tab=data": "data", "#tab=scores": "data", "#tab=data&sub=ui_manager": "data", "#tab=data&sub=score_manager": "data",
    "#tab=actor_mod": "actor_mod", "#tab=actor_mod&sub=scale": "actor_mod", "#tab=recolor&kind=Enemy_Beamos": "actor_mod",
    "#tab=logic": "logic", "#tab=settings": "settings", "#tab=map": "map", "": "map"
  };
  for (const [hash, tab] of Object.entries(cases)) assert.equal(dt.parseHashTab(hash), tab, hash);
});

test("feat: the RomFS tab opens on Files, and a files hash opens the tree at its path", () => {
  const s = loadShell("#tab=romfs");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/files");
  assert.equal(s.shown("panel-romfs") && s.shown("panel-files"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-groups") || s.shown("panel-flags"), false);
  assert.equal(s.subOn(s.romfsBar, "files") && !s.subOn(s.romfsBar, "graph"), true);
  assert.equal(s.frame.src, undefined, "the graph frame waits until Graph is opened");

  s.go("#tab=romfs&sub=files&path=Banc/Graveyard");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/files");
  assert.deepEqual(s.calls.at(-1), ["files", "applyHash", "tab=romfs&sub=files&path=Banc%2FGraveyard"]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=files&path=Banc/Graveyard");

  s.go("#tab=romfs&g=abc");
  assert.equal(s.dt.currentSub(), "graph", "an old graph link with no sub still opens Graph");

  s.go("#tab=romfs&sub=bogus");
  assert.equal(s.dt.currentSub(), "files");

  s.dt.openRomfs("files", "Banc");
  assert.equal(s.dt.currentSub(), "files");
  assert.deepEqual(s.calls.at(-1), ["files", "open", "Banc"]);
});

test("RomFS routes graph, groups and flags sub-tabs", () => {
  const s = loadShell("#tab=romfs&sub=graph");
  assert.equal(s.dt.currentTab(), "romfs");
  assert.equal(s.dt.currentSub(), "graph");
  assert.equal(s.dom.doc.body.dataset.tab, "romfs");
  assert.equal(s.dom.byId("tab-romfs").classList.contains("on"), true);
  assert.equal(s.shown("panel-romfs") && s.shown("panel-graph"), true);
  assert.equal(s.shown("panel-files") || s.shown("panel-groups") || s.shown("panel-flags") || s.shown("panel-map"), false);
  assert.equal(s.subOn(s.romfsBar, "graph"), true);
  assert.equal(s.frame.src, "/graph/logic-graphs.html");

  s.go("#tab=romfs&sub=groups&scope=enemies&q=Deku");
  assert.equal(s.dt.currentSub(), "groups");
  assert.equal(s.shown("panel-groups"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-flags") || s.shown("panel-files"), false);
  assert.equal(s.subOn(s.romfsBar, "groups") && !s.subOn(s.romfsBar, "graph"), true);
  assert.deepEqual(s.calls.at(-1), ["groups", "applyHash", "tab=romfs&sub=groups&scope=enemies&q=Deku"]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=enemies&q=Deku");

  s.go("#tab=romfs&sub=flags&q=Boss");
  assert.equal(s.dt.currentSub(), "flags");
  assert.equal(s.shown("panel-flags"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-groups") || s.shown("panel-romfs-actors"), false);
  assert.deepEqual(s.calls.at(-1), ["flags", "applyHash", "tab=romfs&sub=flags&q=Boss"]);

  s.go("#tab=romfs&sub=actors&q=Grass");
  assert.equal(s.dt.currentSub(), "actors");
  assert.equal(s.shown("panel-romfs-actors"), true);
  assert.equal(s.shown("panel-graph") || s.shown("panel-groups") || s.shown("panel-flags"), false);
  assert.deepEqual(s.calls.at(-1), ["actors", "applyHash", "tab=romfs&sub=actors&q=Grass"]);

  s.go("#tab=romfs&sub=graph&g=abc");
  assert.equal(s.dt.currentSub(), "graph");
  assert.equal(s.shown("panel-graph"), true);

  s.win.dispatch("message", { source: s.frame.contentWindow, data: { t: "ootrr-table", v: 1, op: "state", s: "g=abc&n=2", push: false } });
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph&g=abc&n=2");
});

test("RomFS and Actor Modifier tab and sub-tab clicks push explicit sub hashes", () => {
  const s = loadShell("");
  s.params.files.value = "path=Banc";
  s.dom.byId("tab-romfs").click();
  assert.deepEqual(s.calls.at(-1), ["files", "open", null]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=files&path=Banc");
  s.romfsBar.children[1].click();
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");
  s.params.groups.value = "scope=gates";
  s.romfsBar.children[2].click();
  assert.deepEqual(s.calls.at(-1), ["groups", "open", null]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=gates");
  s.params.flags.value = "q=Boss";
  s.romfsBar.children[3].click();
  assert.deepEqual(s.calls.at(-1), ["flags", "open", null]);
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags&q=Boss");
  s.dom.byId("tab-data").click();
  s.dom.byId("tab-romfs").click();
  assert.equal(s.dt.currentSub(), "flags", "RomFS remembers its last sub-tab");

  s.dom.byId("tab-actor-mod").click();
  assert.equal(s.dt.currentTab(), "actor_mod");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color");
  assert.deepEqual(s.calls.at(-1), ["color", "open", null]);
  assert.equal(s.shown("panel-actor-mod") && s.shown("panel-recolor"), true);
  assert.equal(s.shown("sc-panel") || s.shown("panel-romfs"), false);
  s.actorBar.children[1].click();
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=scale");
  assert.equal(s.shown("sc-panel"), true);
  assert.equal(s.shown("panel-recolor"), false);
  assert.equal(s.subOn(s.actorBar, "scale") && !s.subOn(s.actorBar, "color"), true);
  assert.deepEqual(s.pushes.slice(-2), ["#tab=actor_mod&sub=color", "#tab=actor_mod&sub=scale"]);
});

test("The Enemy Behavior sub-tab opens its studio, keeps the studio's address, and redirects legacy fight hashes", () => {
  const calls = [];
  const s = loadShell("", { FightStudio: { open: () => calls.push("open"), applyHash: p => calls.push("hash " + p), getHashParams: () => "level=swing" } });
  s.dt.openActorMod("behavior");
  assert.equal(s.shown("panel-behavior"), true);
  assert.equal(s.shown("sc-panel") || s.shown("panel-recolor"), false);
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=behavior&level=swing");
  assert.ok(calls.includes("open"));
  s.go("#tab=actor_mod&sub=fight&level=overview");
  assert.equal(s.dt.currentSub(), "behavior");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=behavior&level=overview");
});

test("Actor Modifier routes color and scale, defaults to color, and stays open without LONGSHOT_MOD", () => {
  const scaleCalls = [];
  const s = loadShell("#tab=actor_mod");
  assert.equal(s.dt.currentTab(), "actor_mod");
  assert.equal(s.dt.currentSub(), "color");
  assert.equal(s.dom.byId("tab-actor-mod").classList.contains("on"), true);
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=actor_mod"]);

  s.go("#tab=actor_mod&sub=scale");
  assert.equal(s.dt.currentSub(), "scale");
  assert.equal(s.shown("sc-panel"), true);
  assert.equal(s.shown("panel-recolor"), false);

  s.go("#tab=actor_mod&sub=color&kind=Enemy_Beamos");
  assert.equal(s.dt.currentSub(), "color");
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=actor_mod&sub=color&kind=Enemy_Beamos"]);

  s.dt.switchTab("map");
  s.params.color.value = "kind=Enemy_Keese";
  s.dt.openRecolor("Enemy_Keese");
  assert.deepEqual(JSON.parse(JSON.stringify(s.calls.at(-1))), ["color", "open", { kind: "Enemy_Keese" }]);
  s.dt.syncHash(false);
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color&kind=Enemy_Keese");
  s.dt.openActorMod("scale");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=scale");

  const off = loadShell("", { LONGSHOT_MOD: false, ScaleStudio: { open(arg) { scaleCalls.push(arg === undefined ? null : arg); }, getHashParams: () => "kind=Enemy_Keese" } });
  off.dt.switchTab("actor_mod");
  assert.equal(off.dt.currentTab(), "actor_mod");
  assert.equal(off.shown("panel-actor-mod"), true);
  off.dt.openActorMod("scale");
  assert.equal(off.dt.currentTab() + "/" + off.dt.currentSub(), "actor_mod/scale");
  assert.equal(off.shown("sc-panel"), true);
  assert.equal(off.loc.hash, "#tab=actor_mod&sub=scale&kind=Enemy_Keese");
  off.dt.openScale("Enemy_Keese");
  assert.deepEqual(JSON.parse(JSON.stringify(scaleCalls)), [null, { kind: "Enemy_Keese" }]);
  off.dt.openRecolor("Enemy_Keese");
  assert.equal(off.dt.currentTab() + "/" + off.dt.currentSub(), "actor_mod/color");
});

test("every legacy hash redirects to its new tab and sub-tab", () => {
  const s = loadShell("#tab=graph&g=abc&n=2");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph&g=abc&n=2");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");

  s.go("#tab=graph");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");

  s.go("#tab=flags&q=Boss&flag=IsDead");
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags&q=Boss&flag=IsDead");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/flags");
  assert.equal(s.shown("panel-flags"), true);
  assert.deepEqual(s.calls.at(-1), ["flags", "applyHash", "tab=flags&q=Boss&flag=IsDead"]);

  s.go("#tab=flags");
  assert.equal(s.loc.hash, "#tab=romfs&sub=flags");

  s.go("#tab=data&sub=groups&scope=gates&q=Deku");
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups&scope=gates&q=Deku");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/groups");
  assert.equal(s.shown("panel-groups"), true);
  assert.equal(s.shown("panel-data"), false);
  assert.deepEqual(s.calls.at(-1), ["groups", "applyHash", "tab=data&sub=groups&scope=gates&q=Deku"]);

  s.go("#tab=data&sub=groups");
  assert.equal(s.loc.hash, "#tab=romfs&sub=groups");

  s.go("#tab=scores");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.equal(s.dt.currentSub(), "");
  assert.equal(s.shown("panel-data"), true);
  assert.equal(s.shown("panel-romfs"), false);
  assert.deepEqual(s.calls.at(-1), ["data", "applyHash", "sub=score_manager"]);

  s.go("#tab=map");
  s.go("#tab=data&sub=ui_manager");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.deepEqual(s.calls.at(-1), ["data", "applyHash", "sub=score_manager"]);

  s.go("#tab=recolor&kind=Enemy_Beamos");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color&kind=Enemy_Beamos");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "actor_mod/color");
  assert.equal(s.shown("panel-recolor"), true);
  assert.deepEqual(s.calls.at(-1), ["color", "applyHash", "tab=recolor&kind=Enemy_Beamos"]);

  s.go("#tab=recolor");
  assert.equal(s.loc.hash, "#tab=actor_mod&sub=color");

  for (const [legacy, want] of [["graph", "romfs/graph"], ["flags", "romfs/flags"], ["recolor", "actor_mod/color"]]) {
    s.dt.switchTab("map");
    s.dt.switchTab(legacy);
    assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), want, "switchTab(" + legacy + ")");
  }
});

test("DevTools.openGraph, openGraphKind, openFlag, openRomfs, openData and openScores land on the new tabs", () => {
  const s = loadShell("");
  s.dt.openGraph("map:Deku:1", {});
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");
  assert.equal(s.loc.hash, "#tab=romfs&sub=graph");
  assert.equal(s.shown("panel-romfs") && s.shown("panel-graph"), true);
  assert.equal(s.frame.src, "/graph/logic-graphs.html");
  s.frame.dispatch("load");
  assert.deepEqual(s.bridge.groups, ["map:Deku:1"]);

  s.dt.switchTab("map");
  s.dt.openGraphKind("Enemy_Keese");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/graph");
  assert.deepEqual(s.bridge.kinds, ["Enemy_Keese"]);

  s.dt.openFlag("IsDead");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/flags");
  assert.deepEqual(s.calls.at(-1), ["flags", "open", "IsDead"]);

  s.dt.openGraph("map:Forest:2", {});
  assert.equal(s.dt.currentSub(), "graph", "openGraph leaves the Flags sub-tab");
  assert.deepEqual(s.bridge.groups, ["map:Deku:1", "map:Forest:2"]);

  s.dt.openData("groups", "Deku");
  assert.equal(s.dt.currentTab() + "/" + s.dt.currentSub(), "romfs/groups");
  assert.deepEqual(s.calls.at(-1), ["groups", "open", "Deku"]);
  s.dt.openRomfs("groups", "Forest");
  assert.deepEqual(s.calls.at(-1), ["groups", "open", "Forest"]);
  s.dt.openRomfs("flags", "Boss");
  assert.deepEqual(s.calls.at(-1), ["flags", "open", "Boss"]);

  s.dt.openData("ui_manager");
  assert.equal(s.dt.currentTab(), "data");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.deepEqual(s.calls.at(-1), ["data", "open", "score_manager"]);
  s.dt.switchTab("map");
  s.dt.openScores();
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
  assert.deepEqual(s.calls.at(-1), ["data", "open", "score_manager"]);
  s.dt.switchTab("map");
  s.dt.switchTab("scores");
  assert.equal(s.loc.hash, "#tab=data&sub=score_manager");
});

function loadGroups() {
  const dom = makeDom();
  const ui = {};
  for (const [key, tag] of [["q", "input"], ["map", "select"], ["clear", "button"], ["status", "span"], ["sources", "span"], ["help-btn", "button"], ["help", "div"], ["chips", "div"], ["table", "div"]]) {
    ui[key] = dom.mkEl(tag, "rg-" + key);
  }
  const state = { tab: "romfs", sub: "groups", syncs: [], graphs: [], fetches: 0 };
  const win = {
    DevTools: {
      currentTab: () => state.tab,
      currentSub: () => state.sub,
      syncHash: push => state.syncs.push(!!push),
      openGraph: key => state.graphs.push(key)
    }
  };
  const payload = {
    sources: { mod: "testmod" },
    groups: [
      { map: "Deku", stem: "Room1Logic", enemies: "Deku Baba", actors: 4, in_gates: true, has_enemies: true, graph_key: "map:Deku:1" },
      { map: "Forest", stem: "EmptyGroup", enemies: "", actors: 2, in_gates: false, has_enemies: false, graph_key: "map:Forest:2" }
    ]
  };
  const sandbox = {
    document: dom.doc,
    window: win,
    URLSearchParams,
    fetch: async url => {
      assert.equal(url, "/api/tables/summary");
      state.fetches++;
      return { ok: true, status: 200, json: async () => payload };
    }
  };
  vm.createContext(sandbox);
  vm.runInContext(read("groups.js"), sandbox, { filename: "groups.js" });
  dom.doc.dispatch("DOMContentLoaded");
  return { dom, ui, state, studio: win.GroupsStudio };
}

test("groups.js renders the AiGroups table in the RomFS pane with scope, search, sort and hash state", async () => {
  const g = loadGroups();
  await Promise.all([g.studio.open(), g.studio.open()]);
  assert.equal(g.state.fetches, 1, "concurrent opens share one fetch");
  assert.equal(g.ui.status.textContent, "2 AiGroups");
  assert.match(textOf(g.ui.chips), /All \(2\).*Has Enemies \(1\).*In Gates \(1\)/);
  assert.match(textOf(g.ui.table), /Map.*Logic Module.*Enemies.*Actors.*In Gates.*Open in.*Room1Logic.*EmptyGroup/);
  assert.match(textOf(g.ui.sources), /romfs live.*mod: testmod/);
  assert.equal(g.studio.getHashParams(), "");

  await g.studio.applyHash(new URLSearchParams("tab=romfs&sub=groups&scope=enemies"));
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "scope=enemies");
  await g.studio.applyHash(new URLSearchParams("scope=in_gates&sort=actors&asc=0"));
  assert.equal(g.studio.getHashParams(), "scope=gates&sort=actors&asc=0");
  await g.studio.applyHash(new URLSearchParams("goal=bogus"));
  assert.equal(g.ui.status.textContent, "2 AiGroups");

  await g.studio.open("forest");
  assert.equal(g.ui.q.value, "forest");
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "q=forest");
  assert.doesNotMatch(textOf(g.ui.table), /Room1Logic/);

  g.ui.clear.click();
  assert.equal(g.ui.status.textContent, "2 AiGroups");
  const chips = g.ui.chips.children.filter(c => c.tagName === "BUTTON");
  chips[2].click();
  assert.equal(g.ui.status.textContent, "1 AiGroup");
  assert.equal(g.studio.getHashParams(), "scope=gates");
  assert.equal(g.state.syncs.at(-1), true);

  const firstRow = g.ui.table.children[0].children[1].children[0];
  const acts = firstRow.children.at(-1).children[0];
  assert.equal(acts.children[0].textContent, "Graph");
  acts.children[0].click();
  assert.deepEqual(g.state.graphs, ["map:Deku:1"]);

  g.ui["help-btn"].click();
  assert.equal(g.ui.help.hidden, false);
  assert.match(textOf(g.ui.help), /Reads from:.*AiGroups.*gates\.json.*Writes to: Read-only/);
  g.dom.doc.dispatch("keydown", { key: "Escape" });
  assert.equal(g.ui.help.hidden, true);

  await g.studio.reload();
  assert.equal(g.state.fetches, 2);
  g.state.sub = "flags";
  const syncsBefore = g.state.syncs.length;
  await g.studio.reload();
  await g.studio.open();
  assert.equal(g.state.fetches, 3, "an inactive reload defers the fetch to the next open");
  assert.equal(g.state.syncs.length, syncsBefore, "hash sync stays off while another sub-tab is active");
});

function loadFiles(api) {
  const dom = makeDom();
  const ui = {};
  for (const [key, tag] of [["q", "input"], ["status", "span"], ["mod", "select"], ["only", "label"], ["changed", "input"], ["counting", "span"], ["notice", "div"], ["hits", "div"], ["tree", "div"], ["details", "div"]]) {
    ui[key] = dom.mkEl(tag, "files-" + key);
  }
  for (const key of ["notice", "hits", "mod", "only", "counting"]) ui[key].hidden = true;
  const state = { syncs: [], urls: [], typed: null, scrolled: [] };
  const mkEl = dom.doc.createElement;
  dom.doc.createElement = tag => {
    const e = mkEl(tag);
    e.scrollIntoView = () => state.scrolled.push(e.attributes["data-path"]);
    return e;
  };
  const win = { DevTools: { currentTab: () => "romfs", currentSub: () => "files", syncHash: push => state.syncs.push(!!push) } };
  const sandbox = {
    document: dom.doc,
    window: win,
    location: state.loc = { hash: "" },
    URLSearchParams,
    encodeURIComponent,
    setTimeout: fn => { state.typed = fn(); return 1; },
    clearTimeout() {},
    fetch: async url => {
      state.urls.push(url);
      const u = new URL(url, "http://x");
      const [status, body] = api(u.pathname, u.searchParams);
      return { ok: status === 200, status, json: async () => body };
    }
  };
  vm.createContext(sandbox);
  vm.runInContext(read("files.js"), sandbox, { filename: "files.js" });
  dom.doc.dispatch("DOMContentLoaded");
  const rows = () => dom.byId("files-tree").children;
  const row = p => rows().find(r => r.attributes["data-path"] === p);
  const click = node => Promise.all(node.click());
  return { dom, ui, state, studio: win.FilesStudio, rows, row, click, sandbox };
}

function fakeRomfs(path, q) {
  const folder = (p, count, description, unchecked) => ({ path: p, real_name: p.split("/").pop(), readable: p.split("/").pop(), kind: "folder", size: null, count, description, unchecked });
  const file = p => ({ path: p, real_name: p.split("/").pop(), readable: "Readable " + p.split("/").pop(), kind: "file", size: 5, count: null, description: null, unchecked: false });
  if (path === "/api/romfs/layout") return [200, { error: "romfs-layout.json: json: expected a value" }];
  if (path === "/api/romfs/search") {
    return [200, { hits: q.get("q") === "grave" ? [{ path: "Banc/Graveyard/G_Child_Static.bcett.byml.zs", readable: "Graveyard (child, static)" }] : [], more: false }];
  }
  const p = q.get("path"), from = Number(q.get("from") || 0);
  if (p === "") return [200, { nodes: [folder("Banc", 502, "Maps and their actors.", false), folder("Pack", 9, "Not checked: actor packs.", true)], total: 2, from: 0 }];
  if (p === "Banc" && from === 0) return [200, { nodes: Array.from({ length: 500 }, (_, i) => file("Banc/a" + String(i).padStart(3, "0") + ".bin")), total: 501, from: 0 }];
  if (p === "Banc" && from === 500) return [200, { nodes: [folder("Banc/Graveyard", 1, null, false)], total: 501, from: 500 }];
  if (p === "Banc/Graveyard") return [200, { nodes: [file("Banc/Graveyard/G_Child_Static.bcett.byml.zs")], total: 1, from: 0 }];
  return [404, { error: "the game has no folder or archive " + p }];
}

test("feat: Files shows each folder with its count and description, greys unchecked ones, and names a bad layout file", async () => {
  const f = loadFiles(fakeRomfs);
  await f.studio.open();
  assert.deepEqual(f.rows().map(r => r.attributes["data-path"]), ["Banc", "Pack"]);
  assert.match(textOf(f.row("Banc")), /Banc.*502.*Maps and their actors\./);
  assert.equal(f.row("Banc").attributes.title, "Banc");
  assert.equal(f.row("Pack").classList.contains("fx-unchecked"), true);
  assert.equal(f.row("Banc").classList.contains("fx-unchecked"), false);
  assert.equal(f.ui.notice.hidden, false);
  assert.match(f.ui.notice.textContent, /romfs-layout\.json: json: expected a value/);
});

test("feat: a folder opens on click, 500 at a time, with its real path on hover", async () => {
  const f = loadFiles(fakeRomfs);
  await f.studio.open();
  await f.click(f.row("Banc"));
  assert.equal(f.rows().length, 2 + 500 + 1);
  assert.equal(f.row("Banc/a000.bin").attributes.title, "Banc/a000.bin");
  assert.equal(textOf(f.row("Banc/a000.bin")).includes("Readable a000.bin"), true);
  const more = f.rows().find(r => r.classList.contains("fx-more"));
  assert.match(more.textContent, /^Show 1 more/);
  assert.equal(f.studio.getHashParams(), "path=Banc");
  assert.equal(f.state.syncs.at(-1), true);
  await f.click(more);
  assert.ok(f.row("Banc/Graveyard"));
  assert.equal(f.rows().some(r => r.classList.contains("fx-more")), false);
  assert.ok(f.state.urls.includes("/api/romfs/list?path=Banc&from=500"));
  await f.click(f.row("Banc"));
  assert.deepEqual(f.rows().map(r => r.attributes["data-path"]), ["Banc", "Pack"], "a second click closes it");
});

test("feat: a search hit opens the tree down to the file and the hash keeps path and q", async () => {
  const f = loadFiles(fakeRomfs);
  await f.studio.open();
  f.ui.q.value = "grave";
  f.ui.q.dispatch("input");
  await f.state.typed;
  assert.equal(f.ui.hits.hidden, false);
  assert.match(textOf(f.ui.hits), /1 file.*Graveyard \(child, static\).*Banc\/Graveyard\/G_Child_Static\.bcett\.byml\.zs/);
  const hit = f.ui.hits.children.find(c => c.classList.contains("fx-hit"));
  await f.click(hit);
  const target = "Banc/Graveyard/G_Child_Static.bcett.byml.zs";
  assert.ok(f.row(target), "every parent folder was opened");
  assert.equal(f.row(target).classList.contains("on"), true);
  assert.deepEqual(f.state.scrolled, [target], "the opened file is scrolled into view");
  assert.equal(f.studio.getHashParams(), "path=" + target + "&q=grave");
  f.ui.q.value = "g";
  f.ui.q.dispatch("input");
  await f.state.typed;
  assert.equal(f.ui.hits.hidden, true);
});

test("feat: a files hash opens the tree at its path, and a refused list shows its reason", async () => {
  const f = loadFiles(fakeRomfs);
  await f.studio.applyHash(new URLSearchParams("tab=romfs&sub=files&path=Banc/Graveyard&q=grave"));
  assert.ok(f.row("Banc/Graveyard/G_Child_Static.bcett.byml.zs"), "the folder in the hash is open");
  assert.equal(f.row("Banc/Graveyard").classList.contains("on"), true);
  assert.equal(f.ui.q.value, "grave");
  assert.equal(f.ui.hits.hidden, false);

  const gone = loadFiles((p, q) => (p === "/api/romfs/list" ? [409, { error: "no game folder is open" }] : fakeRomfs(p, q)));
  await gone.studio.open();
  assert.match(textOf(gone.dom.byId("files-tree")), /no game folder is open/);
});

const settle = async () => { for (let i = 0; i < 6; i++) await new Promise(r => setImmediate(r)); };
const kids = (node, tag) => node.children.filter(c => c && c.tagName === tag);
const findAll = (node, pred, out = []) => {
  for (const c of (node && node.children) || []) {
    if (!c || typeof c !== "object" || !c.tagName) continue;
    if (pred(c)) out.push(c);
    findAll(c, pred, out);
  }
  return out;
};
const MAP = "Banc/Graveyard/G_Child_Static.bcett.byml.zs";
const PACK = "Tek.pack.zs";

function fakeDetails(path, q) {
  if (path !== "/api/romfs/file") {
    if (path === "/api/romfs/list" && q.get("path") === "") return [200, { nodes: [{ path: "Banc", readable: "Banc", kind: "folder", count: 1 }, { path: PACK, readable: "Red Tektite", kind: "archive", count: 2 }], total: 2, from: 0 }];
    if (path === "/api/romfs/list" && q.get("path") === PACK) return [200, { nodes: [{ path: PACK + "/AI", readable: "AI", kind: "folder", count: 1 }], total: 1, from: 0 }];
    if (path === "/api/romfs/list" && q.get("path") === PACK + "/AI") return [200, { nodes: [{ path: PACK + "/AI/x.ainb", readable: "x.ainb", kind: "member" }], total: 1, from: 0 }];
    return fakeRomfs(path, q);
  }
  const p = q.get("path");
  const base = { path: p, real_name: p.split("/").pop(), readable: "Readable " + p.split("/").pop(), description: null, source: null, edited_by: null, format: null, size: 8, unpacked: 8, dict: null, rst: null, viewers: [] };
  if (p === MAP) return [200, Object.assign(base, { kind: "file", readable: "Graveyard (child, static)", description: "Not checked: one map.", source: "slice/banc.rs", edited_by: "gates.rs", format: "BYML", size: 40, unpacked: 1234, dict: 3, rst: 4096,
    viewers: ["#map=G_Child", "#tab=romfs&sub=groups&map=G_Child", "#tab=data&sub=kinds&q=G"],
    preview: { kind: "byml", truncated: false, root: { Actors: [{ Gyaml: "Enemy_Tektite", Hash: 12, Phive: { Placement: { ID: 7 } } }], Version: 1 } } })];
  if (p === PACK) return [200, Object.assign(base, { kind: "archive", preview: { kind: "sarc", members: [{ name: "AI/x.ainb", size: 12 }, { name: "Component/y.bgyml", size: 3 }] } })];
  if (p === PACK + "/AI/x.ainb") return [200, Object.assign(base, { kind: "member", viewers: ["#tab=romfs&sub=graph&g=ai:Tek:AI/x.ainb"], preview: { kind: "graph", nodes: 9 } })];
  if (p === "Mals/USen.Product.110.sarc.zs/Npc.msbt") return [200, Object.assign(base, { kind: "member", preview: { kind: "msbt", labels: [{ label: "Hello", text: "Hi {0.3:ff}you" }, { label: "Bye", text: "See you" }] } })];
  if (p === "UI/Tex/Icon/Fish.bntx.zs") return [200, Object.assign(base, { kind: "file", preview: { kind: "image", name: "Fish", w: 8, h: 4, png: "iVBORw0KGgo" } })];
  if (p === "Phive/Shape/x.phsh.zs") return [200, Object.assign(base, { kind: "file", preview: { kind: "hex", bytes: Array.from({ length: 20 }, (_, i) => i.toString(16).padStart(2, "0")).join(""), note: "format: not an ainb 0x408" } })];
  if (p === "Banc") return [200, { kind: "folder", path: "Banc", real_name: "Banc", readable: "Banc", description: "Maps and their actors.", folders: ["Graveyard", "Kakariko"], examples: ["Banc/Graveyard/G_Child_Static.bcett.byml.zs"], count: 2 }];
  return [404, { error: "the game has no file or folder " + p }];
}

async function filesAt(path) {
  const f = loadFiles(fakeDetails);
  await f.studio.open(path);
  await settle();
  return f;
}

test("feat: a file's details panel shows its name, path, row facts, sizes, dictionary and the game's size-table entry", async () => {
  const f = await filesAt(MAP);
  const d = f.ui.details;
  assert.equal(kids(d, "H3")[0].textContent, "Graveyard (child, static)");
  assert.equal(textOf(findAll(d, n => n.className === "fx-path")[0]), MAP + "copy");
  const facts = Object.fromEntries(findAll(d, n => n.tagName === "TR").filter(r => r.children[0].tagName === "TH").map(r => [r.children[0].textContent, r.children[1].textContent]));
  assert.deepEqual(facts, { Description: "Not checked: one map.", Source: "slice/banc.rs", "Edited by": "gates.rs", Format: "BYML", Size: "40 bytes packed, 1,234 bytes unpacked", Dictionary: "3", "Size table (game)": "4,096 bytes" });
  assert.equal(findAll(d, n => n.className === "fx-unchecked-text")[0].textContent, "Not checked: one map.");
  assert.equal(f.studio.getHashParams(), "path=" + MAP);
});

test("feat: a BYML preview renders as a tree folded below level 2", async () => {
  const f = await filesAt(MAP);
  const boxes = findAll(f.ui.details, n => n.tagName === "DETAILS");
  const opened = boxes.map(b => [textOf(b.children[0]), b.attributes.open === ""]);
  assert.deepEqual(opened, [["root {2}", true], ["Actors [1]", true], ["0 {3}", false], ["Phive {1}", false], ["Placement {1}", false]]);
  const leaves = findAll(f.ui.details, n => n.className === "fx-byml-leaf").map(textOf);
  assert.deepEqual(leaves, ['Gyaml: "Enemy_Tektite"filegraph', "Hash: 12", "ID: 7", "Version: 1"]);
});

test("feat: each viewer route is a button that sets the page hash", async () => {
  const f = await filesAt(MAP);
  const vbar = findAll(f.ui.details, n => n.className === "fx-viewers")[0];
  const bs = findAll(vbar, n => n.tagName === "BUTTON");
  assert.deepEqual(bs.map(b => [b.textContent, b.attributes.title]), [["Map: G_Child", "#map=G_Child"], ["AiGroups: G_Child", "#tab=romfs&sub=groups&map=G_Child"], ["Data: kinds", "#tab=data&sub=kinds&q=G"]]);
  bs[1].click();
  assert.equal(f.state.loc.hash, "#tab=romfs&sub=groups&map=G_Child");
});

test("feat: Banc BYML preview offers an Actors table toggle with inline file and graph links", async () => {
  const f = await filesAt(MAP);
  const modeBtns = findAll(f.ui.details, n => n.className && n.className.includes("fx-mode-btn"));
  assert.deepEqual(modeBtns.map(b => b.textContent), ["Tree", "Actors table (1)"]);
  modeBtns[1].click();
  const tds = findAll(f.ui.details, n => n.tagName === "TD").map(textOf);
  assert.ok(tds.some(t => t.includes("Enemy_Tektite") && t.includes("file") && t.includes("graph")));
});

test("feat: an archive lists its members, and a member row selects that member in the tree with its graph button", async () => {
  const f = await filesAt(PACK);
  const rows = findAll(f.ui.details, n => n.className === "fx-member");
  assert.deepEqual(rows.map(textOf), ["AI/x.ainb12 bytes", "Component/y.bgyml3 bytes"]);
  await f.click(rows[0]);
  await settle();
  const m = PACK + "/AI/x.ainb";
  assert.equal(f.row(m).classList.contains("on"), true);
  assert.equal(f.studio.getHashParams(), "path=" + m);
  assert.match(textOf(f.ui.details), /Nodes9/);
  const vbar = findAll(f.ui.details, n => n.className === "fx-viewers")[0];
  const b = findAll(vbar, n => n.tagName === "BUTTON");
  assert.deepEqual(b.map(x => x.textContent), ["Graph: AI graph"]);
  b[0].click();
  assert.equal(f.state.loc.hash, "#tab=romfs&sub=graph&g=ai:Tek:AI/x.ainb");
  const crumbs = findAll(f.ui.details, n => n.className === "fx-crumb");
  assert.deepEqual(crumbs.map(c => c.textContent), ["Tek.pack.zs", "AI"]);
});

test("feat: a text file lists labels and text with a filter box", async () => {
  const f = await filesAt("Mals/USen.Product.110.sarc.zs/Npc.msbt");
  const body = findAll(f.ui.details, n => n.tagName === "TBODY")[0];
  assert.deepEqual(body.children.map(textOf), ["HelloHi {0.3:ff}you", "ByeSee you"]);
  const box = findAll(f.ui.details, n => n.className === "fx-filter")[0];
  box.value = "see";
  box.dispatch("input");
  assert.deepEqual(body.children.map(textOf), ["ByeSee you"]);
});

test("feat: a texture shows as a picture, and other files as 16-byte hex lines with the codec note", async () => {
  const i = await filesAt("UI/Tex/Icon/Fish.bntx.zs");
  const img = findAll(i.ui.details, n => n.tagName === "IMG")[0];
  assert.equal(img.attributes.src, "data:image/png;base64,iVBORw0KGgo");
  assert.match(textOf(i.ui.details), /Fish, 8 x 4/);
  const h = await filesAt("Phive/Shape/x.phsh.zs");
  const pre = findAll(h.ui.details, n => n.tagName === "PRE")[0];
  assert.equal(pre.textContent, "0000  00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f\n0010  10 11 12 13");
  assert.match(textOf(h.ui.details), /format: not an ainb 0x408/);
});

test("feat: a folder's panel shows its description, folder names and examples, and a missing path its reason", async () => {
  const f = await filesAt("Banc");
  assert.match(textOf(f.ui.details), /Maps and their actors\..*Files below2.*FoldersGraveyard, Kakariko.*ExamplesBanc\/Graveyard\/G_Child_Static/);
  const g = await filesAt("Nope/x.bin");
  assert.match(textOf(g.ui.details), /the game has no file or folder Nope\/x\.bin/);
});

const MEMBER = PACK + "/AI/x.ainb";

function fakeMods(log) {
  return (path, q) => {
    const m = q.get("mod"), on = m !== null && m !== "none", only = q.get("changed") === "1";
    const node = (p, kind, change, below) => ({ path: p, real_name: p.split("/").pop(), readable: p.split("/").pop(), kind, count: kind === "file" || kind === "member" ? null : 2, change: on ? change : "none", below: on ? below || null : null });
    if (path === "/api/info") return [200, { mod_paths: ["builds/seed-a/romfs", "builds/seed-b"] }];
    if (path === "/api/romfs/list") {
      const p = q.get("path");
      if (p === "") {
        log.roots = (log.roots || 0) + 1;
        const nodes = [node("Banc", "folder", "none", { added: 1, changed: 3 }), node(PACK, "archive", "changed", { added: 0, changed: 1 }), node("Mals", "folder", "none", { added: 0, changed: 0 })];
        return [200, { nodes: only ? nodes.slice(0, 2) : nodes, total: only ? 2 : 3, from: 0, counting: on && log.roots <= (log.countFor || 0), changes_error: null }];
      }
      if (p === "Banc") return [200, { nodes: [node(MAP, "file", "changed"), node("Banc/New.bin", "file", "added"), node("Banc/Text.msbt", "file", "changed"), node("Banc/Shape.bin", "file", "changed")], total: 4, from: 0 }];
      if (p === PACK) return [200, { nodes: [node(MEMBER, "member", "changed"), node(PACK + "/Gone.bgyml", "member", "removed")], total: 2, from: 0 }];
    }
    if (path === "/api/romfs/diff") {
      const p = q.get("path"), d = diff => [200, { path: p, same: false, change: "changed", diff }];
      if (p === MAP) return d({ kind: "byml", keys: [{ key: "Actors/12/Gyaml", change: "changed", game: "Enemy_Tektite", mod: "Enemy_Keese" }, { key: "Actors/99", change: "added", game: null, mod: { Gyaml: "X" } }], more: 3 });
      if (p === PACK) return d({ kind: "sarc", members: [{ name: "AI/x.ainb", path: MEMBER, change: "changed", game: 12, mod: 14 }, { name: "Gone.bgyml", path: PACK + "/Gone.bgyml", change: "removed", game: 3, mod: null }] });
      if (p === MEMBER) return d({ kind: "graph", game: { kind: "graph", nodes: 9 }, mod: { kind: "graph", nodes: 11 }, viewers: ["#tab=romfs&sub=graph&g=ai:Tek:AI/x.ainb&mod=" + m] });
      if (p === "Banc/Text.msbt") return d({ kind: "msbt", labels: [{ label: "Hello", change: "changed", game: "Hi", mod: "Hey" }] });
      if (p === "Banc/Shape.bin") return d({ kind: "hex", game: { size: 16, hash: "0badf00d" }, mod: { size: 20, hash: "cafebabe" }, note: null });
      if (p === "Banc/New.bin") return [200, { path: p, same: false, change: "added", mod: { kind: "hex", bytes: "0a0b" } }];
    }
    const [st, j] = fakeDetails(path, q);
    if (path === "/api/romfs/file" && st === 404 && on) {
      const p = q.get("path");
      return [200, { kind: "file", path: p, real_name: p.split("/").pop(), readable: "Mod's " + p.split("/").pop(), description: null, source: null, edited_by: null, format: null, size: 2, unpacked: 2, dict: null, rst: null, viewers: [], preview: { kind: "hex", bytes: "0a0b", note: null } }];
    }
    return [st, j];
  };
}

async function modsAt(hash, log) {
  const f = loadFiles(fakeMods(log || {}));
  await f.studio.applyHash(new URLSearchParams(hash));
  await settle();
  return f;
}

const listCalls = f => f.state.urls.filter(u => u.startsWith("/api/romfs/list"));
const diffBody = f => kids(findAll(f.ui.details, n => n.className === "fx-list fx-diff")[0], "TBODY")[0];
const diffRows = f => diffBody(f).children.map(r => [r.className, ...r.children.map(c => c.textContent)]);

test("bug: the details request carries the mod but not the Changed only toggle, which that route ignores", async () => {
  const f = await modsAt("tab=romfs&sub=files&path=" + MAP + "&mod=1&changed=1");
  const calls = f.state.urls.filter(u => u.startsWith("/api/romfs/file"));
  assert.deepEqual(calls, ["/api/romfs/file?path=" + encodeURIComponent(MAP) + "&mod=1"]);
});

test("feat: the mod and Changed only choices round-trip through the hash and reach every list call", async () => {
  const f = await modsAt("tab=romfs&sub=files&path=Banc&mod=1&changed=1");
  assert.equal(f.studio.getHashParams(), "path=Banc&mod=1&changed=1");
  assert.ok(listCalls(f).length >= 2);
  assert.deepEqual(listCalls(f).filter(u => !u.endsWith("&mod=1&changed=1")), [], "every list call carries the mod and the toggle");
  assert.equal(f.ui.mod.hidden, false);
  assert.equal(f.ui.mod.value, "1");
  assert.deepEqual(f.ui.mod.children.map(o => o.textContent), ["Game only", "Mod 0: seed-a", "Mod 1: seed-b"]);
  assert.equal(f.ui.only.hidden, false);
  assert.equal(f.ui.changed.checked, true);
  assert.deepEqual(f.rows().map(r => r.attributes["data-path"]).slice(0, 2), ["Banc", MAP], "Changed only drops the folder with nothing changed below");
  assert.equal(f.row("Mals"), undefined);
  f.ui.mod.value = "none";
  const before = listCalls(f).length;
  await Promise.all(f.ui.mod.dispatch("change"));
  assert.equal(f.studio.getHashParams(), "path=Banc&mod=none");
  assert.equal(f.state.syncs.at(-1), true);
  assert.equal(f.ui.only.hidden, true, "the toggle hides with the game alone");
  assert.deepEqual(listCalls(f).slice(before).map(u => u.split("&").slice(1).join("&")), ["mod=none", "mod=none"]);
  const plain = await modsAt("tab=romfs&sub=files&path=Banc");
  assert.equal(plain.studio.getHashParams(), "path=Banc&mod=0", "with mods loaded and none named, mod 0 is shown");
  plain.ui.changed.checked = true;
  await Promise.all(plain.ui.changed.dispatch("change"));
  assert.equal(plain.studio.getHashParams(), "path=Banc&mod=0&changed=1");
  const none = loadFiles(fakeRomfs);
  await none.studio.open();
  assert.equal(none.ui.mod.hidden, true, "no loaded mod, no picker");
  assert.equal(none.ui.only.hidden, true);
});

test("feat: added files show green, changed amber, removed members struck, and folders and archives count changes below", async () => {
  const f = await modsAt("tab=romfs&sub=files&path=" + PACK + "/Gone.bgyml&mod=0");
  const badge = p => findAll(f.row(p), n => n.className === "fx-badge").map(n => n.textContent);
  assert.deepEqual(badge("Banc"), ["+1 ~3"]);
  assert.deepEqual(badge(PACK), ["~1"]);
  assert.deepEqual(badge("Mals"), [], "no badge when nothing below changed");
  assert.equal(f.row(PACK).classList.contains("fx-changed"), true);
  assert.equal(f.row(PACK + "/Gone.bgyml").classList.contains("fx-removed"), true);
  assert.equal(f.row(MEMBER).classList.contains("fx-changed"), true);
  assert.equal(f.row("Banc").classList.contains("fx-changed"), false);
  await f.click(f.row("Banc"));
  assert.equal(f.row("Banc/New.bin").classList.contains("fx-added"), true);
});

test("feat: while changes are counted the page says so, asks again, and marks the tree once counted", async () => {
  const log = { countFor: 2 };
  const f = loadFiles(fakeMods(log));
  const waits = [];
  f.sandbox.setTimeout = (fn, ms) => { waits.push([fn, ms]); return 1; };
  await f.studio.applyHash(new URLSearchParams("tab=romfs&sub=files&mod=0"));
  assert.equal(f.ui.counting.hidden, false);
  assert.equal(f.ui.counting.textContent, "Counting changes...");
  assert.deepEqual(waits.map(w => w[1]), [2000]);
  await waits[0][0]();
  assert.deepEqual(waits.map(w => w[1]), [2000, 2000], "still counting: asks again in 2 s");
  assert.equal(f.ui.counting.hidden, false);
  await waits[1][0]();
  await settle();
  assert.equal(waits.length, 2, "counted: no more asking");
  assert.equal(f.ui.counting.hidden, true);
  assert.deepEqual(findAll(f.row("Banc"), n => n.className === "fx-badge").map(n => n.textContent), ["+1 ~3"]);
  assert.deepEqual(f.state.urls.filter(u => u.startsWith("/api/romfs/list?path=&")), Array(4).fill("/api/romfs/list?path=&mod=0"));
});

test("feat: a changed map's details show a key table with game and mod values and how many more", async () => {
  const f = await modsAt("tab=romfs&sub=files&path=" + MAP + "&mod=0");
  assert.match(textOf(f.ui.details), /Graveyard \(child, static\).*ChangesChanged by the mod/);
  assert.deepEqual(diffRows(f), [["fx-changed", "Actors/12/Gyaml", "Enemy_Tektite", "Enemy_Keese"], ["fx-added", "Actors/99", "", '{"Gyaml":"X"}']]);
  assert.match(textOf(f.ui.details), /3 more changed keys not shown/);
  assert.ok(f.state.urls.includes("/api/romfs/diff?path=" + encodeURIComponent(MAP) + "&mod=0"));
  const game = await modsAt("tab=romfs&sub=files&path=" + MAP + "&mod=none");
  assert.equal(game.state.urls.some(u => u.startsWith("/api/romfs/diff")), false, "the game alone asks for no diff");
  assert.doesNotMatch(textOf(game.ui.details), /Changes/);
});

test("feat: a changed pack lists added, removed and changed members, and a member opens its own diff with a viewer button for the mod", async () => {
  const f = await modsAt("tab=romfs&sub=files&path=" + PACK + "&mod=1");
  assert.deepEqual(diffRows(f), [["fx-changed fx-member", "AI/x.ainb", "changed", "12 bytes", "14 bytes"], ["fx-removed fx-member", "Gone.bgyml", "removed", "3 bytes", ""]]);
  assert.match(textOf(f.ui.details), /ChangesChanged by the mod.*Preview2 members/, "the changes come before the preview");
  const tr = diffBody(f).children[0];
  await f.click(tr);
  await settle();
  assert.equal(f.studio.getHashParams(), "path=" + MEMBER + "&mod=1");
  assert.deepEqual(diffRows(f), [["fx-changed", "Nodes", "9", "11"]]);
  const b = findAll(f.ui.details, n => n.tagName === "BUTTON").at(-1);
  b.click();
  assert.equal(f.state.loc.hash, "#tab=romfs&sub=graph&g=ai:Tek:AI/x.ainb&mod=1");
});

test("feat: text shows a diff per label, other files their sizes and hashes, and an added file its preview", async () => {
  const t = await modsAt("tab=romfs&sub=files&path=Banc/Text.msbt&mod=0");
  assert.deepEqual(diffRows(t), [["fx-changed", "Hello", "Hi", "Hey"]]);
  const h = await modsAt("tab=romfs&sub=files&path=Banc/Shape.bin&mod=0");
  assert.deepEqual(diffRows(h), [["", "Size", "16 bytes", "20 bytes"], ["", "Hash", "0badf00d", "cafebabe"]]);
  const a = await modsAt("tab=romfs&sub=files&path=Banc/New.bin&mod=0");
  assert.match(textOf(a.ui.details), /ChangesAdded by the modFirst 256 bytes0000  0a 0b/);
});

test("bug: a file the mod adds shows no details panel, only its path and the diff", async () => {
  const a = await modsAt("tab=romfs&sub=files&path=Banc/New.bin&mod=0");
  assert.ok(a.state.urls.includes("/api/romfs/file?path=" + encodeURIComponent("Banc/New.bin") + "&mod=0"), "the details are asked with the mod");
  assert.equal(kids(a.ui.details, "H3")[0].textContent, "Mod's New.bin");
  assert.equal(findAll(a.ui.details, n => n.className === "fx-err").length, 0);
  assert.match(textOf(a.ui.details), /Size2 bytes/);
  const g = await modsAt("tab=romfs&sub=files&path=Banc/New.bin&mod=none");
  assert.match(textOf(g.ui.details), /the game has no file or folder Banc\/New\.bin/, "the game alone still says the file is missing");
});
