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
      parentNode: null,
      style: {},
      dataset: {},
      attributes: {},
      className: "",
      textContent: "",
      value: "",
      checked: false,
      disabled: false,
      hidden: false,
      title: "",
      listeners,
      setAttribute(k, v) {
        node.attributes[k] = String(v);
        if (k === "id") { node.id = String(v); ids.set(node.id, node); }
        if (k === "value") node.value = String(v);
        if (k === "title") node.title = String(v);
      },
      addEventListener(type, fn) {
        (listeners[type] = listeners[type] || []).push(fn);
      },
      dispatch(type, ev) {
        const e = Object.assign({ target: node, stopPropagation() {}, preventDefault() {} }, ev || {});
        return (listeners[type] || []).map(fn => fn(e));
      },
      click() { return node.dispatch("click"); },
      contains(target) {
        if (target === node) return true;
        return node.children.some(c => c && typeof c.contains === "function" && c.contains(target));
      },
      querySelector(sel) {
        const tag = sel.toUpperCase();
        for (const c of node.children) {
          if (!c || typeof c !== "object") continue;
          if (c.tagName === tag) return c;
          if (c.querySelector) {
            const hit = c.querySelector(sel);
            if (hit) return hit;
          }
        }
        return null;
      },
      append(...kids) {
        for (const k of kids) {
          if (k === null || k === undefined) continue;
          if (typeof k === "object") k.parentNode = node;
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
  const doc = {
    createElement: tag => mkEl(tag),
    createTextNode: text => ({ nodeType: 3, textContent: String(text) }),
    getElementById: id => ids.get(id) || null,
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    dispatch(type, ev) { for (const fn of docListeners[type] || []) fn(ev || {}); }
  };
  return { doc, mkEl, byId: id => doc.getElementById(id) };
}

function textOf(node) {
  if (typeof node === "string") return node;
  if (!node || typeof node !== "object") return "";
  if (node.nodeType === 3) return node.textContent;
  if (node.children && node.children.length) return node.children.map(textOf).join(" ");
  return node.textContent || "";
}

function makeStorage() {
  const store = new Map();
  return {
    getItem: k => (store.has(k) ? store.get(k) : null),
    setItem: (k, v) => { store.set(k, String(v)); },
    removeItem: k => { store.delete(k); },
    _store: store
  };
}

function loadQuery(storage) {
  const dom = makeDom();
  const win = {};
  const ls = storage || makeStorage();
  const sandbox = { document: dom.doc, window: win, localStorage: ls, BigInt, URLSearchParams, Date, Math, Set, Map, JSON, RegExp, Error };
  vm.createContext(sandbox);
  vm.runInContext(read("query.js"), sandbox, { filename: "query.js" });
  return { dom, win, ls, MQ: win.MapQuery };
}

test("Phase 3 scripts and index.html contain zero unsafe DOM sinks and zero comments", () => {
  for (const name of ["query.js", "actors_view.js", "app.js", "live.js", "shell.js", "index.html"]) {
    const src = read(name);
    for (const bad of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "<!--"]) {
      assert.equal(src.includes(bad), false, name + " must not contain " + bad);
    }
    assert.equal(/\beval\s*\(/.test(src), false, name + " must not call eval");
  }
  for (const name of ["query.js", "actors_view.js", "shell.js"]) {
    const src = read(name);
    assert.equal(src.includes("//"), false, name + " must not contain //");
    assert.equal(src.includes("/*"), false, name + " must not contain /*");
  }
  assert.equal(new RegExp("^\\s*" + "/" + "/", "m").test(read("live.js")), false, "live.js must not contain line comments");
  assert.equal(read("live.js").includes("/*"), false, "live.js must not contain block comments");
});

test("MapQuery parses quotes, OR, NOT, parens, wildcards, and field prefixes accurately", () => {
  const { MQ } = loadQuery();
  const grass1 = MQ.makeContext({
    gyaml: "Obj_Plant_Grass_A_01",
    loc: "Grass",
    ootrr: ["KF Grass 1"],
    hash: "16757992849254467386",
    map: "KokiriForest_Child",
    area: "KokiriForest",
    kinds: ["prop", "Props", "grass"],
    drops: ["Obj_Rupee_Green", "Recovery Heart"],
    tags: ["base", "grass", "named"],
    files: ["Dynamic"]
  });
  const grass3 = MQ.makeContext({
    gyaml: "Obj_Plant_Grass_A_03",
    loc: "Grass",
    hash: "9988776655",
    map: "HyruleField_Child",
    kinds: ["prop"],
    drops: ["Obj_DekuSeed"],
    tags: ["base"],
    files: ["Static"]
  });
  const enemy = MQ.makeContext({
    gyaml: "Enemy_Keese_Fire",
    loc: "Fire Keese",
    banc: "Keese_01",
    inst: "Room2_Keese",
    hash: "123456789",
    map: "DodongoCavern_Main",
    kinds: ["enemy", "Enemies"],
    drops: ["Obj_Heart"],
    tags: ["base", "vanilla", "enemy"],
    files: ["Dynamic"]
  });

  const evalS = (q, ctx) => MQ.evalQuery(MQ.parseQuery(q), ctx);
  assert.equal(evalS("Obj_Plant_Grass", grass1), true);
  assert.equal(evalS("Obj_Plant_Grass", grass3), true);
  assert.equal(evalS("Obj_Plant_Grass", enemy), false);
  assert.equal(evalS("Obj_Plant_Grass*A_03", grass3), true);
  assert.equal(evalS("Obj_Plant_Grass*A_03", grass1), false);
  assert.equal(evalS("\"Fire Keese\"", enemy), true);
  assert.equal(evalS("\"Fire Keese\"", grass1), false);
  assert.equal(evalS("Obj_Plant_Grass OR Enemy_Keese*", enemy), true);
  assert.equal(evalS("Obj_Plant_Grass NOT A_03", grass1), true);
  assert.equal(evalS("Obj_Plant_Grass NOT A_03", grass3), false);
  assert.equal(evalS("Obj_Plant_Grass -HyruleField", grass1), true);
  assert.equal(evalS("Obj_Plant_Grass -HyruleField", grass3), false);
  assert.equal(evalS("(kind:enemy OR map:Kokiri*) NOT drop:DekuSeed", enemy), true);
  assert.equal(evalS("(kind:enemy OR map:Kokiri*) NOT drop:DekuSeed", grass1), true);
  assert.equal(evalS("(kind:enemy OR map:Kokiri*) NOT drop:DekuSeed", grass3), false);
  assert.equal(evalS("hash:167579928492", grass1), true);
  assert.equal(evalS("hash:" + MQ.hashToHex("16757992849254467386").slice(0, 10), grass1), true);
  assert.equal(evalS("drop:Rupee_Green", grass1), true);
  assert.equal(evalS("name:Room2_Keese", enemy), true);
  assert.equal(evalS("tag:named", grass1), true);
  assert.equal(evalS("tag:named", grass3), false);
  assert.equal(evalS("file:Static", grass3), true);
  assert.equal(evalS("file:Static", grass1), false);

  assert.equal(evalS("=Obj_Plant_Grass_A_01", grass1), true);
  assert.equal(evalS("=Obj_Plant_Grass", grass1), false);
  assert.equal(evalS("=Obj_Plant_Grass_A_01", grass3), false);
  assert.equal(evalS("=\"Fire Keese\"", enemy), true);
  assert.equal(evalS("=\"Keese\"", enemy), false);
  assert.equal(evalS("kind=enemy", enemy), true);
  assert.equal(evalS("kind=enem", enemy), false);
  assert.equal(evalS("name=\"KF Grass 1\"", grass1), true);
  assert.equal(evalS("name=\"KF Grass\"", grass1), false);
  assert.equal(evalS("Obj_Plant_Grass -=Obj_Plant_Grass_A_03", grass1), true);
  assert.equal(evalS("Obj_Plant_Grass -=Obj_Plant_Grass_A_03", grass3), false);
  assert.equal(evalS("hash=123456789", enemy), true);
  assert.equal(evalS("hash=12345", enemy), false);
  assert.equal(evalS("hash=" + MQ.hashToHex("123456789"), enemy), true);

  const leadZero = MQ.makeContext({ gyaml: "Obj_TBox_A_01", hash: "953656643520508876", kinds: ["item"], tags: ["base"] });
  assert.equal(MQ.hashToHex("953656643520508876"), "0x0d3c11aa22bb33cc");
  assert.equal(evalS("hash=0x0d3c11aa22bb33cc", leadZero), true);
  assert.equal(evalS("hash=0xd3c11aa22bb33cc", leadZero), true);
  assert.equal(evalS("hash=d3c11aa22bb33cc", leadZero), true);
  assert.equal(evalS("hash:0x0d3c1*", leadZero), true);
  assert.equal(evalS("hash:0xd3c1*", leadZero), true);
  assert.equal(evalS("hash:0xd3c1", leadZero), true);
  assert.equal(evalS("=0xd3c11aa22bb33cc", leadZero), true);
  assert.equal(evalS("0xd3c1*", leadZero), true);
  assert.equal(evalS("hash=0xd3c11aa22bb33cd", leadZero), false);
  const noHash = MQ.makeContext({ gyaml: "Obj_TBox_A_01", kinds: ["item"], tags: ["base"] });
  assert.equal(evalS("hash=0x0", noHash), false);

  const airWall = MQ.makeContext({ gyaml: "AirWallEnemy_NavMeshCut", kinds: ["airwall"], tags: ["base"] });
  const dmBoss = MQ.makeContext({ gyaml: "Dm_Enemy_DungeonBoss_Volvagia", kinds: ["other"], tags: ["base"] });
  const pedestal = MQ.makeContext({ gyaml: "Obj_TBoxPedestal_A_01", kinds: ["prop"], tags: ["base"] });
  const realChest = MQ.makeContext({ gyaml: "Obj_TBox_A_01", kinds: ["item"], tags: ["base"] });
  const enemiesPreset = MQ.getPresets().find(p => p.id === "enemies").query;
  const chestsPreset = MQ.getPresets().find(p => p.id === "chests").query;
  const rupeesPreset = MQ.getPresets().find(p => p.id === "rupees").query;
  assert.equal(evalS(enemiesPreset, enemy), true);
  assert.equal(evalS(enemiesPreset, airWall), false, "Enemies preset excludes AirWallEnemy_*");
  assert.equal(evalS(enemiesPreset, dmBoss), false, "Enemies preset excludes Dm_Enemy_*");
  assert.equal(evalS(chestsPreset, realChest), true);
  assert.equal(evalS(chestsPreset, pedestal), false, "Chests preset excludes Obj_TBoxPedestal_*");
  assert.equal(evalS(rupeesPreset, grass1), false, "Rupees preset excludes containers that drop Obj_Rupee_Green");

  const gfPreset = MQ.getPresets().find(p => p.id === "great_fairies").query;
  const startPreset = MQ.getPresets().find(p => p.id === "start_pos").query;
  const signsPreset = MQ.getPresets().find(p => p.id === "signs").query;
  const ocarinaPreset = MQ.getPresets().find(p => p.id === "ocarina").query;
  assert.equal(evalS(gfPreset, MQ.makeContext({ gyaml: "Obj_TriForcePoint_A_01" })), true);
  assert.equal(evalS(startPreset, MQ.makeContext({ gyaml: "StartPos" })), true);
  assert.equal(evalS(startPreset, MQ.makeContext({ gyaml: "EventRequestActor", banc: "CrumblingGanonCastle_StartPos" })), false);
  assert.equal(evalS(signsPreset, MQ.makeContext({ gyaml: "Obj_SignBoard_A_01" })), true);
  assert.equal(evalS(signsPreset, MQ.makeContext({ gyaml: "Obj_Kokiri_Signboard_GuideAction_A_01" })), true);
  assert.equal(evalS(ocarinaPreset, MQ.makeContext({ gyaml: "OcarinaPoint" })), true);
  assert.equal(evalS(ocarinaPreset, MQ.makeContext({ gyaml: "SongOfTheSunSensorActor" })), true);
  assert.equal(evalS(ocarinaPreset, MQ.makeContext({ gyaml: "Obj_SongOfTimeBlock_A_01" })), true);
  assert.equal(evalS(ocarinaPreset, MQ.makeContext({ gyaml: "FairySpirit_AppearPoint_SunSong" })), true);
  const allPresetQueries = MQ.getPresets().map(p => p.query).join(" ");
  for (const dead of ["Dm_Npc_GreatFairy", "Obj_HrlCity_SignBoard", "Obj_HrlField_StoneSignBoard", "OcarinaPoint_"]) {
    assert.equal(allPresetQueries.includes(dead), false, "presets must not contain dead pattern " + dead);
  }
});

test("MapQuery provides 3 preset groups, customization, saved queries, map layers, and Owl JSON import/export", () => {
  const storage = makeStorage();
  const { dom, MQ } = loadQuery(storage);
  assert.deepEqual(Array.from(MQ.PRESET_GROUPS, g => g.id), ["ootrr", "other_rando", "explore"]);
  const presets = MQ.getPresets();
  const grass = presets.find(p => p.id === "grass");
  assert.equal(grass.label, "Grass");
  assert.equal(grass.query, "name:Obj_Plant_Grass*");
  assert.ok(presets.some(p => p.group === "ootrr" && p.id === "enemies"), "OOTRR group includes Enemies");
  assert.ok(presets.some(p => p.group === "ootrr" && p.query.includes("Obj_BrokenBox")), "Crates uses verified Obj_BrokenBox");
  assert.ok(presets.some(p => p.group === "ootrr" && p.query.includes("Animal_Cow")), "Cows uses verified Animal_Cow");

  MQ.updatePresetOverride("grass", { label: "All Grass", color: "#00ff00" });
  assert.equal(MQ.getPresets().find(p => p.id === "grass").label, "All Grass");
  MQ.resetPreset("grass");
  assert.equal(MQ.getPresets().find(p => p.id === "grass").label, "Grass");

  const saved = MQ.saveQuery({ label: "My Pots", query: "Obj_Pot NOT Dream", color: "#ff8800" });
  assert.equal(MQ.getSavedQueries().length, 1);
  assert.equal(MQ.labelForQuery("Obj_Pot NOT Dream"), "My Pots");

  const ly = MQ.addLayer({ label: "My Pots", query: "Obj_Pot NOT Dream", color: "#ff8800" });
  assert.equal(MQ.getLayers().length, 1);
  MQ.setIsolate(true);
  assert.equal(MQ.getIsolate(), true);
  MQ.updateLayer(ly.id, { enabled: false });
  assert.equal(MQ.getLayers()[0].enabled, false);

  const owlJson = MQ.exportJson("owl");
  const owlParsed = JSON.parse(owlJson);
  assert.equal(owlParsed.searchGroups.length, 1);
  assert.equal(owlParsed.savedQueries.length, 1);

  const fresh = loadQuery(makeStorage());
  const res = fresh.MQ.importJson(JSON.stringify({
    searchGroups: [{ label: "Owl Chests", query: "Obj_TBox", color: "#ffd23f", enabled: true }],
    savedQueries: [{ label: "Owl Grass", query: "Obj_Plant_Grass", color: "#4ade80" }]
  }));
  assert.equal(res.addedLayers, 1);
  assert.equal(res.addedSaved, 2);
  assert.equal(fresh.MQ.getLayers()[0].label, "Owl Chests");

  const box = dom.mkEl("div", "map-queries");
  MQ.renderSettingsManager(box);
  assert.match(textOf(box), /Customize Built-in Presets.*Export Owl objmap_save\.json/);

  MQ.deleteSavedQuery(saved.id);
  assert.equal(MQ.getSavedQueries().length, 0);
  MQ.clearLayers();
  assert.equal(MQ.getLayers().length, 0);
  assert.equal(MQ.getIsolate(), false);
});

test("ActorsStudio and MapActorsPanel render dual names, Owl queries, summary mode, and jump actions", async () => {
  const dom = makeDom();
  for (const [id, tag] of [
    ["act-btn", "button"], ["act-panel", "div"], ["q", "input"],
    ["ra-q", "input"], ["ra-op-btn", "button"], ["ra-op-pop", "div"],
    ["ra-presets", "select"], ["ra-map", "select"], ["ra-kind", "select"],
    ["ra-clear", "button"], ["ra-status", "span"], ["ra-help-btn", "button"],
    ["ra-help", "div"], ["ra-chips", "div"], ["ra-table", "div"]
  ]) {
    dom.mkEl(tag, id);
  }
  const ls = makeStorage();
  const jumped = [];
  const selected = [];
  const win = {
    DevTools: {
      currentTab: () => "romfs",
      currentSub: () => "actors",
      syncHash() {},
      openMapActor(m, h) { jumped.push([m, h]); },
      openGraphKind(g) { jumped.push(["graph", g]); }
    },
    mapview: {
      S: {
        map: { name: "KokiriForest_Child", area: "KokiriForest", loc: { Obj_Plant_Grass_A_01: "Grass", Enemy_Keese: "Keese" } },
        rows: [
          { n: "Obj_Plant_Grass_A_01", h: "111", f: "Dynamic", p: [1, 2, 3], bn: "Grass_01", in: "KF_Grass_1", drop: "Obj_Rupee_Green", kind: "prop", tags: ["base"] },
          { n: "Enemy_Keese", h: "222", f: "Dynamic", p: [10, 5, -4], kind: "enemy", tags: ["base", "vanilla"] }
        ],
        shown: [0, 1],
        shownSet: new Set([0, 1]),
        sel: -1,
        t: [0, 0, 0],
        d: 40
      },
      ootrrNamesOf: r => (r.h === "111" ? ["KF Grass 1"] : []),
      actorQueryCtx: r => win.MapQuery.makeContext({ gyaml: r.n, loc: win.mapview.S.map.loc[r.n] || "", ootrr: r.h === "111" ? ["KF Grass 1"] : [], hash: r.h, map: "KokiriForest_Child", kinds: [r.kind], drops: [r.drop || ""] }),
      layerMatchesOf: () => [],
      tagColorOf: () => "#4ade80",
      revealActor() {},
      select(i) { selected.push(i); }
    },
    dispatchEvent() {}
  };
  const payload = {
    maps: ["KokiriForest_Child", "DodongoCavern_Main"],
    variants: { KokiriForest_Night: "KokiriForest_Child" },
    gyamls: ["Obj_Plant_Grass_A_01", "Enemy_Keese"],
    loc: { Obj_Plant_Grass_A_01: "Grass", Enemy_Keese: "Keese" },
    mals: "Mals/USen.Product.110.sarc.zs",
    total: 2,
    unread: ["Banc/Bad/Bad_Static.bcett.byml.zs: corrupt file"],
    rows: [
      { mi: 0, gi: 0, f: "D", h: "111", p: [1, 2, 3], bn: "Grass_01", in: "KF_Grass_1", chk: "KF Grass 1", k: "grass", v: "Recovery Heart", dr: "Obj_Rupee_Green" },
      { mi: 1, gi: 1, f: "D", h: "222", p: [10, 5, -4] }
    ]
  };
  const sandbox = {
    document: dom.doc,
    window: win,
    localStorage: ls,
    BigInt,
    URLSearchParams,
    Event: function Event(t) { this.type = t; },
    fetch: async url => {
      assert.equal(url, "/api/romfs/actors");
      return { ok: true, status: 200, json: async () => payload };
    }
  };
  vm.createContext(sandbox);
  vm.runInContext(read("kinds.js"), sandbox, { filename: "kinds.js" });
  vm.runInContext(read("query.js"), sandbox, { filename: "query.js" });
  vm.runInContext(read("actors_view.js"), sandbox, { filename: "actors_view.js" });
  dom.doc.dispatch("DOMContentLoaded");

  await win.ActorsStudio.open();
  assert.match(textOf(dom.byId("ra-table")), /Warning: 1 file could not be read.*Bad_Static\.bcett\.byml\.zs: corrupt file/);
  assert.match(textOf(dom.byId("ra-table")), /Base maps only: 1 flag-switched variant map/);
  assert.match(textOf(dom.byId("ra-map")), /All base maps \(2\)/);
  assert.match(textOf(dom.byId("ra-table")), /KF Grass 1.*Grass.*Obj_Plant_Grass_A_01.*Grass_01.*KokiriForest_Child/);
  assert.match(textOf(dom.byId("ra-table")), /Keese.*Enemy_Keese.*DodongoCavern_Main/);

  await win.ActorsStudio.applyHash(new URLSearchParams("q=Obj_Plant_Grass&scope=named"));
  assert.equal(dom.byId("ra-status").textContent, "1-1 of 1 actors");

  await win.ActorsStudio.applyHash(new URLSearchParams("scope=summary"));
  assert.match(textOf(dom.byId("ra-table")), /Enemy_Keese.*Obj_Plant_Grass_A_01/);

  win.MapActorsPanel.toggle(true);
  assert.equal(win.MapActorsPanel.isOpen(), true);
  assert.match(textOf(dom.byId("act-panel")), /KF Grass 1.*Obj_Plant_Grass_A_01.*Keese/);
  const listItems = dom.byId("act-list").children;
  assert.equal(listItems.length, 2);
  listItems[0].click();
  assert.equal(selected.length, 1);
});

test("app.js and index.html expose 2D ortho mode, minimap, elevation actor toggle, opacity, shapes, and overlap selection", () => {
  const app = read("app.js");
  const html = read("index.html");
  for (const tok of [
    "nodeSize", "useShapes", "cutActors", "meshAlpha", "waterAlpha", "actorAlpha", "xrayAlpha", "boxAlpha", "linkAlpha",
    "pickActors", "showStackPop", "cycleStack", "card-stack", "drawMinimap", "S.mode === \"2d\"", "ortho: true", "needLoc", "/api/romfs/loc"
  ]) {
    assert.ok(app.includes(tok), "app.js includes " + tok);
  }
  for (const id of [
    "q-presets", "q-add-layer", "q-save", "q-op-btn", "layer-bar", "act-btn", "act-panel",
    "mode2d", "minimap-btn", "minimap", "stack-pop", "cutactors", "view-vis", "panel-romfs-actors", "map-queries"
  ]) {
    assert.ok(html.includes('id="' + id + '"'), "index.html defines #" + id);
  }
});
