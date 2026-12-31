import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");

function createFakeDom() {
  const winListeners = new Map();
  const docListeners = new Map();

  function addReg(reg, type, fn, cap) {
    if (!reg.has(type)) reg.set(type, []);
    reg.get(type).push({ fn, cap: !!cap });
  }

  function fireReg(reg, ev) {
    for (const item of (reg.get(ev.type) || []).slice()) {
      if (ev._stopImm) break;
      item.fn(ev);
    }
  }

  function makeEvent(init) {
    const ev = {
      type: "",
      button: 0,
      clientX: 0,
      clientY: 0,
      shiftKey: false,
      ctrlKey: false,
      metaKey: false,
      altKey: false,
      key: "",
      pointerId: 1,
      defaultPrevented: false,
      _stop: false,
      _stopImm: false,
      preventDefault() { ev.defaultPrevented = true; },
      stopPropagation() { ev._stop = true; },
      stopImmediatePropagation() { ev._stopImm = true; ev._stop = true; },
      ...(init || {}),
    };
    return ev;
  }

  let root = null;

  function mkEl(tag, props, ...kids) {
    const listeners = [];
    const styleObj = {};
    let text = "";
    const node = {
      tagName: String(tag).toUpperCase(),
      id: "",
      className: "",
      value: "",
      checked: false,
      disabled: false,
      hidden: false,
      title: "",
      type: "",
      placeholder: "",
      width: 800,
      height: 600,
      parentNode: null,
      children: [],
      dataset: {},
      attrs: {},
      setAttribute(k, v) {
        node.attrs[k] = String(v);
        if (k === "id") node.id = String(v);
        if (k.startsWith("data-")) {
          const dk = k.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
          node.dataset[dk] = String(v);
        }
      },
      getAttribute(k) { return node.attrs[k]; },
      setPointerCapture() {},
      focused: false,
      selected: false,
      focus() { node.focused = true; },
      select() { node.selected = true; },
      getBoundingClientRect() { return { left: 0, top: 0, width: node.width || 800, height: node.height || 600 }; },
      addEventListener(type, fn, cap) { listeners.push({ type, fn, cap: !!cap }); },
      dispatchEvent(init) {
        const ev = makeEvent({ target: node, ...(init || {}) });
        for (const l of listeners.slice()) {
          if (l.type === ev.type && l.cap) {
            l.fn(ev);
            if (ev._stopImm) return !ev.defaultPrevented;
          }
        }
        if (!ev._stop) {
          for (const l of listeners.slice()) {
            if (l.type === ev.type && !l.cap) {
              l.fn(ev);
              if (ev._stopImm) return !ev.defaultPrevented;
            }
          }
        }
        return !ev.defaultPrevented;
      },
      click() { node.dispatchEvent({ type: "click" }); },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          child.parentNode = node;
          node.children.push(child);
        }
      },
      replaceChildren(...args) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = "";
        node.append(...args);
      },
      querySelectorAll(sel) {
        const out = [];
        const walk = cur => {
          for (const ch of cur.children || []) {
            if (sel.startsWith(".") && String(ch.className || "").split(/\s+/).includes(sel.slice(1))) out.push(ch);
            else if (sel.startsWith("#") && ch.id === sel.slice(1)) out.push(ch);
            else if (sel === ch.tagName.toLowerCase()) out.push(ch);
            walk(ch);
          }
        };
        walk(node);
        return out;
      },
    };
    node.classList = {
      toggle(cls, on) {
        const set = new Set(String(node.className || "").split(/\s+/).filter(Boolean));
        if (on === undefined ? !set.has(cls) : !!on) set.add(cls);
        else set.delete(cls);
        node.className = [...set].join(" ");
      },
      add(cls) { node.classList.toggle(cls, true); },
      remove(cls) { node.classList.toggle(cls, false); },
      contains(cls) { return String(node.className || "").split(/\s+/).includes(cls); },
    };
    Object.defineProperty(node, "style", {
      enumerable: true,
      get() { return styleObj; },
      set(v) {
        if (typeof v === "string") styleObj.cssText = v;
        else if (v && typeof v === "object") Object.assign(styleObj, v);
      },
    });
    Object.defineProperty(node, "textContent", {
      enumerable: true,
      get() {
        if (node.children.length) return text + node.children.map(c => c.textContent).join("");
        return text;
      },
      set(v) {
        for (const c of node.children) c.parentNode = null;
        node.children = [];
        text = v === null || v === undefined ? "" : String(v);
      },
    });
    if (props) Object.assign(node, props);
    if (kids.length) node.append(...kids);
    return node;
  }

  root = mkEl("body", { dataset: { tab: "map" } });
  const gl = mkEl("canvas", { id: "gl", width: 800, height: 600 });
  const hzBtn = mkEl("button", { id: "hz-btn" }, mkEl("span", { id: "hz-badge" }));
  const hzPanel = mkEl("div", { id: "hz-panel" });
  const dtSubtabs = mkEl("div", { id: "dt-subtabs" },
    mkEl("button", { dataset: { sub: "kinds" }, textContent: "Enemy Kinds" }),
    mkEl("button", { dataset: { sub: "placements" }, textContent: "Enemy Placements" }),
    mkEl("button", { dataset: { sub: "gates" }, textContent: "Gates" }),
    mkEl("button", { dataset: { sub: "hazards" }, textContent: "Hazards" }),
  );
  const dtQ = mkEl("input", { id: "dt-q", type: "search" });
  const dtMap = mkEl("select", { id: "dt-map" });
  const dtClear = mkEl("button", { id: "dt-clear" });
  const dtStatus = mkEl("span", { id: "dt-status" });
  const dtSources = mkEl("span", { id: "dt-sources" });
  const dtGoalProgress = mkEl("div", { id: "dt-goal-progress" });
  const dtGoalbar = mkEl("div", { id: "dt-goalbar" });
  const dtTable = mkEl("div", { id: "dt-table" });
  const panelScores = mkEl("div", { id: "panel-scores" });
  root.append(gl, hzBtn, hzPanel, dtSubtabs, dtQ, dtMap, dtClear, dtStatus, dtSources, dtGoalProgress, dtGoalbar, dtTable, panelScores);

  function findById(node, id) {
    if (node.id === id) return node;
    for (const c of node.children) {
      const hit = findById(c, id);
      if (hit) return hit;
    }
    return null;
  }

  const document = {
    body: root,
    createElement: tag => mkEl(tag),
    createTextNode: txt => mkEl("#text", { textContent: String(txt) }),
    getElementById: id => findById(root, id),
    querySelectorAll(sel) {
      if (sel === "#dt-subtabs button") return dtSubtabs.children;
      return root.querySelectorAll(sel);
    },
    addEventListener: (type, fn, cap) => addReg(docListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(docListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  const windowObj = {
    addEventListener: (type, fn, cap) => addReg(winListeners, type, fn, cap),
    dispatchEvent: init => {
      const ev = makeEvent({ target: root, ...(init || {}) });
      fireReg(winListeners, ev);
      return !ev.defaultPrevented;
    },
  };

  return {
    windowObj,
    document,
    $: id => document.getElementById(id),
    el: (tag, props, ...kids) => {
      const e = Object.assign(document.createElement(tag), props || {});
      e.append(...kids);
      return e;
    },
    gl,
    hzBtn,
    hzPanel,
  };
}

function makeHazardServer(initialHazards, opts) {
  const cfg = opts || {};
  const state = {
    revNum: 1,
    itemRevNum: 1,
    hazards: JSON.parse(JSON.stringify(initialHazards || [])),
    calls: [],
    roomResult: "roomResult" in cfg ? cfg.roomResult : [2],
    roomFail: !!cfg.roomFail,
    tryStatus: cfg.tryStatus || { state: "ready", text: "Longshot is ready.", map: "SpiritTemple", selected_id: null, seq: 1 },
  };
  const docRev = () => `rev${String(state.revNum).padStart(13, "0")}`;
  const itemRev = h => h._rev || "irev000000000001";
  const strip = h => {
    const c = JSON.parse(JSON.stringify(h));
    delete c._rev;
    return c;
  };
  for (const h of state.hazards) h._rev = `irev${String(state.itemRevNum++).padStart(12, "0")}`;

  const summaryPayload = () => {
    const rows = state.hazards.map(h => {
      const c = strip(h);
      const maps = c.maps ? c.maps.slice() : (c.map ? [c.map] : []);
      return {
        id: c.id,
        kind: c.kind,
        map: maps.join(", "),
        maps,
        room: c.room ?? null,
        can_be_used: !!c.can_be_used,
        cannot_be_used_reason: c.cannot_be_used_reason ?? null,
        note: c.note ?? null,
        summary: c.kind,
        pos: c.pos || c.center || c.start || c.area || [],
        record: c,
      };
    });
    const by_kind = {};
    for (const k of ["giant_fireball", "sliding_spike", "orbit_spike", "flame_wall", "spinning_blade", "fireball_storm", "roaming_volvagia", "floor_spikes"]) {
      const matching = rows.filter(r => r.kind === k);
      const usable = matching.filter(r => r.can_be_used).length;
      by_kind[k] = { total: matching.length, can_be_used: usable, cannot_be_used: matching.length - usable };
    }
    const usable = rows.filter(r => r.can_be_used).length;
    return {
      sources: { modkit: true },
      kinds: [],
      placements: [],
      gates: [],
      hazards: { total: rows.length, can_be_used: usable, cannot_be_used: rows.length - usable, by_kind, rows },
    };
  };

  const fetch = async (url, opts) => {
    const method = (opts && opts.method) || "GET";
    const body = opts && opts.body ? JSON.parse(opts.body) : null;
    state.calls.push({ method, url, body });

    if (url.startsWith("/api/tables/summary")) {
      return { ok: true, status: 200, json: async () => summaryPayload() };
    }
    if (url.startsWith("/api/enemies/room")) {
      if (state.roomFail) return { ok: false, status: 500, json: async () => ({ error: "room lookup failed" }) };
      return { ok: true, status: 200, json: async () => ({ rooms: state.roomResult }) };
    }
    if (url.startsWith("/api/hazards/try") && method === "GET") {
      return { ok: true, status: 200, json: async () => state.tryStatus };
    }
    if (url.startsWith("/api/hazards/try")) {
      const staged = (body.hazards || []).map(h => h.id);
      return {
        ok: true,
        status: 200,
        json: async () => ({
          ok: true,
          map: body.map,
          selected_id: body.id,
          staged_ids: staged,
          mod_dir: "tmp/hazard-try",
          files_written: 3,
          preview_spot: [0, 1, 6],
          launched: true,
          message: `Launched ${body.id} on ${body.map}`,
        }),
      };
    }
    if (url.startsWith("/api/hazards/edit")) {
      if (body.rev !== docRev()) {
        return { ok: false, status: 409, json: async () => ({ error: "stale rev" }) };
      }
      if (body.op === "create") {
        const rec = JSON.parse(JSON.stringify(body.record));
        if (!rec.id) rec.id = `${String(rec.map || "map").toLowerCase()}_${rec.kind}_${state.hazards.length + 1}`;
        if (!rec.can_be_used && (!rec.cannot_be_used_reason || !String(rec.cannot_be_used_reason).trim())) {
          return { ok: false, status: 400, json: async () => ({ error: "cannot_be_used_reason required" }) };
        }
        rec._rev = `irev${String(state.itemRevNum++).padStart(12, "0")}`;
        state.hazards.push(rec);
        state.revNum++;
        return { ok: true, status: 200, json: async () => ({ op: "create", id: rec.id, record: strip(rec), rev: docRev(), item_rev: rec._rev, changed: true }) };
      }
      if (body.op === "update") {
        const rec = state.hazards.find(h => h.id === body.id);
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: "not found" }) };
        Object.assign(rec, body.record || {});
        for (const k of body.unset || []) delete rec[k];
        if (rec.can_be_used === true && rec.cannot_be_used_reason !== null && rec.cannot_be_used_reason !== undefined) {
          return { ok: false, status: 400, json: async () => ({ error: "cannot_be_used_reason must be null when usable" }) };
        }
        if (rec.can_be_used === false && (!rec.cannot_be_used_reason || !String(rec.cannot_be_used_reason).trim())) {
          return { ok: false, status: 400, json: async () => ({ error: "cannot_be_used_reason required" }) };
        }
        rec._rev = `irev${String(state.itemRevNum++).padStart(12, "0")}`;
        state.revNum++;
        return { ok: true, status: 200, json: async () => ({ op: "update", id: rec.id, record: strip(rec), rev: docRev(), item_rev: rec._rev, changed: true }) };
      }
      if (body.op === "delete") {
        const idx = state.hazards.findIndex(h => h.id === body.id);
        if (idx < 0) return { ok: false, status: 404, json: async () => ({ error: "not found" }) };
        state.hazards.splice(idx, 1);
        state.revNum++;
        return { ok: true, status: 200, json: async () => ({ op: "delete", id: body.id, record: null, rev: docRev(), item_rev: null, changed: true }) };
      }
    }
    if (url.startsWith("/api/hazards")) {
      const q = url.includes("?") ? new URLSearchParams(url.split("?")[1]) : new URLSearchParams();
      const map = q.get("map");
      const list = map ? state.hazards.filter(h => h.map === map || (Array.isArray(h.maps) && h.maps.includes(map))) : state.hazards;
      const revs = Object.fromEntries(list.map(h => [h.id, itemRev(h)]));
      return { ok: true, status: 200, json: async () => ({ version: 1, rev: docRev(), revs, hazards: list.map(strip) }) };
    }
    return { ok: true, status: 200, json: async () => ({}) };
  };

  return { state, fetch };
}

function loadHazardEnv(mockFetch) {
  const dom = createFakeDom();
  const frameObj = { w: 800, h: 600, e: [0, 50, 0], f: [0, -1, 0], r: [1, 0, 0], u: [0, 0, 1], ax: 5, k: 5 };
  const add = (a, b, k) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
  const project = (F, p) => {
    const dz = F.e[1] - p[1];
    if (dz <= 0.1) return null;
    return [(p[0] / dz * F.ax + 1) * F.w / 2, (1 - p[2] / dz * F.k) * F.h / 2];
  };
  const pickGround = (x, y) => {
    const dx = (x / frameObj.w * 2 - 1) / frameObj.ax;
    const dy = (1 - y / frameObj.h * 2) / frameObj.k;
    return [dx * frameObj.e[1], 0, dy * frameObj.e[1]];
  };

  const openedMaps = [];
  dom.windowObj.DevTools = {
    currentTab: () => "data",
    syncHash: () => {},
    switchTab: () => {},
    openMapActor: () => {},
  };
  dom.windowObj.mapview = {
    openMap: async name => { openedMaps.push(name); sandbox.S.map = { name }; },
  };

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
    URLSearchParams,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    requestAnimationFrame: fn => { fn(); return 1; },
    cancelAnimationFrame: () => {},
    devicePixelRatio: 1,
    window: dom.windowObj,
    document: dom.document,
    $: dom.$,
    el: dom.el,
    S: {
      map: { name: "SpiritTemple" },
      maps: [{ name: "SpiritTemple" }, { name: "HyruleField_Adult", age: "adult" }],
      t: [0, 0, 0],
    },
    add,
    frame: () => frameObj,
    project,
    pickGround,
    inCut: () => true,
    touch: () => {},
    changed: () => {},
    fetch: mockFetch,
  };

  vm.createContext(sandbox);
  for (const f of ["api.js", "undo.js", "hazard-edit.js", "data.js"]) {
    const code = fs.readFileSync(path.join(pageDir, f), "utf8");
    vm.runInContext(code, sandbox, { filename: f });
  }
  dom.document.dispatchEvent({ type: "DOMContentLoaded" });
  vm.runInContext(
    "this.HZ = HZ; this.UNDO = UNDO; this.undoRun = undoRun; this.redoRun = redoRun; this.hzTryInGame = hzTryInGame;",
    sandbox
  );
  sandbox._dom = dom;
  sandbox._openedMaps = openedMaps;
  return sandbox;
}

const plain = v => JSON.parse(JSON.stringify(v));

test("1. 2-point corner-1-anchored math computes giant_fireball lane length/yaw and sliding_spike segment", () => {
  const srv = makeHazardServer([]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzSegmentInfo, hzDragEndpoint } = ctx.window.HazardEditor;

  const seg = hzSegmentInfo([-4, 100, -4], [4, 100, 2]);
  assert.equal(seg.length, 10);
  assert.equal(Math.abs(seg.yaw - Math.atan2(8, 6)) < 1e-3, true);
  assert.deepEqual(plain(seg.mid), [0, 100, -1]);

  const dragged = hzDragEndpoint([1, 2, 3], [1, 2, 9]);
  assert.deepEqual(plain(dragged.start), [1, 2, 3]);
  assert.deepEqual(plain(dragged.end), [1, 2, 9]);
  assert.equal(dragged.length, 6);
  assert.equal(dragged.yaw, 0);

  const clamped = hzDragEndpoint([5, 0, 5], [5, 0, 5], 0.5);
  assert.deepEqual(plain(clamped.start), [5, 0, 5]);
  assert.equal(clamped.length, 0.5);
});

test("2. orbit_spike oval radius/yaw scaling and circle vs oval classification", () => {
  const srv = makeHazardServer([]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzOrbitShape, hzOrbitPoints, hzOrbitScaleFromPoint } = ctx.window.HazardEditor;

  assert.equal(hzOrbitShape(3.5, 3.52).shape, "circle");
  assert.equal(hzOrbitShape(3.5, 3.52).isCircle, true);
  assert.equal(hzOrbitShape(5.0, 2.5).shape, "oval");
  assert.equal(hzOrbitShape(5.0, 2.5).isCircle, false);

  const pts = hzOrbitPoints([10, 5, 20], 4, 2, 0, 16);
  assert.equal(pts.length, 16);
  assert.deepEqual(plain(pts[0]), [14, 5, 20]);
  assert.deepEqual(plain(pts[4]), [10, 5, 22]);

  const rxScaled = hzOrbitScaleFromPoint([0, 0, 0], Math.PI / 2, [0, 0, -6], "x");
  assert.equal(rxScaled, 6);
  const rzScaled = hzOrbitScaleFromPoint([0, 0, 0], Math.PI / 2, [4.5, 0, 0], "z");
  assert.equal(rzScaled, 4.5);
});

test("3. flame_wall orientation/rings, floor_spikes geom, roaming_volvagia 8-hole ring, and dungeon vs overworld room defaults", () => {
  const srv = makeHazardServer([]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzFlameWallRings, hzFlameWallGeom, hzFloorSpikesGeom, hzVolvagiaHoles, hzDefaultRecord } = ctx.window.HazardEditor;

  const rings = hzFlameWallRings([1, 2, 3]);
  assert.equal(rings.burnRadius, 3.0);
  assert.equal(rings.signRadius, 7.0);

  const fw0 = hzFlameWallGeom([0, 0, 0], 0);
  assert.deepEqual(plain(fw0.p0), [-1.875, 0, 0]);
  assert.deepEqual(plain(fw0.p1), [1.875, 0, 0]);
  assert.deepEqual(plain(fw0.handle), [2.6, 0, 0]);

  const fw90 = hzFlameWallGeom([0, 0, 0], Math.PI / 2);
  assert.equal(Math.abs(fw90.p1[0]) < 1e-3, true);
  assert.equal(Math.abs(fw90.p1[2] + 1.875) < 1e-3, true);
  assert.equal(Math.abs(fw90.handle[2] + 2.6) < 1e-3, true);

  const sp = hzFloorSpikesGeom([10, 5, 20], 0, 0.5);
  assert.equal(sp.bot.length, 4);
  assert.equal(sp.top.length, 4);
  assert.deepEqual(plain(sp.handle), [11.25, 5, 20]);

  const holes = hzVolvagiaHoles([0, 10, 0], 1.5);
  assert.equal(holes.length, 8);
  assert.equal(Math.hypot(holes[0][0], holes[0][2]), 18);

  const dungeonRec = hzDefaultRecord("flame_wall", "SpiritTemple", [1, 2, 3], 4);
  assert.equal(dungeonRec.room, 4);
  assert.equal(dungeonRec.can_be_used, false);
  assert.equal(dungeonRec.cannot_be_used_reason, "untested draft");

  const spikeRec = hzDefaultRecord("floor_spikes", "ShadowTemple", [1, 2, 3], 5);
  assert.equal(spikeRec.kind, "floor_spikes");
  assert.equal(spikeRec.room, 5);
  assert.equal(spikeRec.scale, 1.0);
  assert.equal(spikeRec.yaw, 0.0);

  const overworldRec = hzDefaultRecord("flame_wall", "HyruleField_Adult", [1, 2, 3], 0);
  assert.equal("room" in overworldRec, false);
});

test("4. can_be_used / cannot_be_used_reason validation and payload normalization", () => {
  const srv = makeHazardServer([]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzValidateReadiness, hzNormalizePatch } = ctx.window.HazardEditor;

  assert.deepEqual(plain(hzValidateReadiness(true, "ignored")), { ok: true, can_be_used: true, cannot_be_used_reason: null });
  assert.equal(hzValidateReadiness(false, "   ").ok, false);
  assert.deepEqual(plain(hzValidateReadiness(false, "  blocks door  ")), { ok: true, can_be_used: false, cannot_be_used_reason: "blocks door" });

  assert.equal(hzNormalizePatch({ can_be_used: false, cannot_be_used_reason: "" }).ok, false);
  assert.deepEqual(plain(hzNormalizePatch({ can_be_used: true, cannot_be_used_reason: "old" })), {
    ok: true,
    record: { can_be_used: true, cannot_be_used_reason: null },
  });
});

test("5. hazard editor CRUD, undo/redo transitions, and Try in game", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r0_spike",
      kind: "orbit_spike",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      center: [0, 100, -6],
      radius_x: 3.5,
      radius_z: 3.5,
      yaw: 0,
      speed: 6,
      reverse: true,
    },
  ]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzLoad, hzCreate, hzUpdate, hzDelete } = ctx.window.HazardEditor;

  ctx.HZ.open = true;
  await hzLoad("SpiritTemple");
  assert.equal(ctx.HZ.rows.length, 1);

  const created = await hzCreate({
    id: "spirit_r2_slide",
    kind: "sliding_spike",
    map: "SpiritTemple",
    room: 2,
    can_be_used: false,
    cannot_be_used_reason: "untested draft",
    start: [0, 100, 0],
    end: [6, 100, 0],
    speed: 5,
  }, "placed sliding spike");
  assert.equal(created.id, "spirit_r2_slide");
  assert.equal(ctx.HZ.rows.length, 2);
  assert.equal(ctx.UNDO.steps.length, 1);

  await ctx.undoRun();
  assert.equal(ctx.HZ.rows.length, 1);
  assert.equal(ctx.UNDO.redo.length, 1);

  await ctx.redoRun();
  assert.equal(ctx.HZ.rows.length, 2);
  assert.equal(ctx.HZ.rows[1].id, "spirit_r2_slide");

  await hzUpdate("spirit_r2_slide", { speed: 9.5 }, [], "set speed");
  assert.equal(ctx.HZ.rows.find(r => r.id === "spirit_r2_slide").speed, 9.5);
  await ctx.undoRun();
  assert.equal(ctx.HZ.rows.find(r => r.id === "spirit_r2_slide").speed, 5);
  await ctx.redoRun();
  assert.equal(ctx.HZ.rows.find(r => r.id === "spirit_r2_slide").speed, 9.5);

  ctx.HZ.sel = "spirit_r2_slide";
  ctx.HZ.onlySelected = true;
  await ctx.hzTryInGame();
  ctx.window.HazardEditor.hzStopTryPoll();
  const tryCall = srv.state.calls.find(c => c.method === "POST" && c.url === "/api/hazards/try");
  assert.ok(tryCall);
  assert.equal(tryCall.body.id, "spirit_r2_slide");
  assert.equal(tryCall.body.only_selected, true);
  assert.equal(tryCall.body.hazards.length, 1);
  assert.match(ctx.HZ.tryStatus, /Launched spirit_r2_slide on SpiritTemple/);
  ctx.HZ.trying = false;

  await hzDelete("spirit_r2_slide");
  assert.equal(ctx.HZ.rows.length, 1);
  await ctx.undoRun();
  assert.equal(ctx.HZ.rows.length, 2);

  const rec = ctx.HZ.rows.find(r => r.id === "spirit_r2_slide");
  const preDrag = JSON.parse(JSON.stringify(rec));
  rec.end = [12, 100, 3];
  await ctx.hzUpdate("spirit_r2_slide", { end: [12, 100, 3] }, [], "dragged spirit_r2_slide", preDrag);
  assert.deepEqual(ctx.HZ.rows.find(r => r.id === "spirit_r2_slide").end, [12, 100, 3]);
  await ctx.undoRun();
  assert.deepEqual(ctx.HZ.rows.find(r => r.id === "spirit_r2_slide").end, preDrag.end);
});

test("6. Data Table filtering, per-kind summary counts, inline readiness edit, and Open in Map", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r0_fire",
      kind: "giant_fireball",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      start: [-4, 100, -4],
      end: [5, 100, -4],
      note: "hallway lane",
    },
    {
      id: "hf_adult_volvagia",
      kind: "roaming_volvagia",
      map: "HyruleField_Adult",
      can_be_used: false,
      cannot_be_used_reason: "needs flight check",
      center: [-36, 148, 120],
      scale: 1.0,
    },
    {
      id: "shadow_r5_blade",
      kind: "spinning_blade",
      map: "ShadowTemple",
      room: 5,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [83.9, 87.19, -7.5],
      speed: 55,
    },
  ]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzFilterRows, hzSummarizeRows } = ctx.window.HazardEditor;

  const sampleRows = [
    { id: "spirit_r0_fire", kind: "giant_fireball", map: "SpiritTemple", maps: ["SpiritTemple"], can_be_used: true, cannot_be_used_reason: null, note: "hallway lane" },
    { id: "hf_adult_volvagia", kind: "roaming_volvagia", map: "HyruleField_Adult", maps: ["HyruleField_Adult"], can_be_used: false, cannot_be_used_reason: "needs flight check", note: null },
    { id: "shadow_r5_blade", kind: "spinning_blade", map: "ShadowTemple", maps: ["ShadowTemple"], can_be_used: true, cannot_be_used_reason: null, note: null },
  ];

  assert.equal(hzFilterRows(sampleRows, { kind: "giant_fireball" }).length, 1);
  assert.equal(hzFilterRows(sampleRows, { map: "HyruleField_Adult" }).length, 1);
  assert.equal(hzFilterRows(sampleRows, { ready: "usable" }).length, 2);
  assert.equal(hzFilterRows(sampleRows, { ready: "unusable" }).length, 1);
  assert.equal(hzFilterRows(sampleRows, { q: "flight check" }).length, 1);
  assert.equal(hzFilterRows(sampleRows, { q: "hallway" }).length, 1);

  const sum = hzSummarizeRows(sampleRows);
  assert.equal(sum.total, 3);
  assert.equal(sum.can_be_used, 2);
  assert.equal(sum.cannot_be_used, 1);
  assert.equal(sum.by_kind.giant_fireball.can_be_used, 1);
  assert.equal(sum.by_kind.roaming_volvagia.cannot_be_used, 1);
  assert.equal(sum.by_kind.sliding_spike.total, 0);

  await ctx.window.DataStudio.open("hazards");
  assert.match(ctx.$("dt-goal-progress").textContent, /2 \/ 3 usable/);
  assert.match(ctx.$("dt-status").textContent, /3 hazards/);

  const buttons = ctx.$("dt-table").querySelectorAll("button");
  assert.equal(buttons.some(b => b.textContent === "Set Unusable"), false);

  const cbs = ctx.$("dt-table").querySelectorAll(".dt-hz-can");
  assert.equal(cbs.length, 3);
  cbs[1].checked = true;
  cbs[1].dispatchEvent({ type: "change" });
  await new Promise(r => setTimeout(r, 10));
  assert.equal(srv.state.hazards.find(h => h.id === "hf_adult_volvagia").can_be_used, true);
  assert.equal(srv.state.hazards.find(h => h.id === "hf_adult_volvagia").cannot_be_used_reason, null);
  assert.match(ctx.$("dt-goal-progress").textContent, /3 \/ 3 usable/);

  const cbs2 = ctx.$("dt-table").querySelectorAll(".dt-hz-can");
  cbs2[0].checked = false;
  cbs2[0].dispatchEvent({ type: "change" });
  await new Promise(r => setTimeout(r, 10));
  assert.equal(srv.state.hazards.find(h => h.id === "spirit_r0_fire").can_be_used, false);
  assert.equal(srv.state.hazards.find(h => h.id === "spirit_r0_fire").cannot_be_used_reason, "needs work");
  const reasons = ctx.$("dt-table").querySelectorAll(".dt-hz-reason");
  const r0 = reasons.find(el => el.dataset.hzId === "spirit_r0_fire");
  assert.ok(r0);
  assert.equal(r0.value, "needs work");
  assert.equal(r0.focused, true);
  assert.equal(r0.selected, true);

  r0.value = "too fast in hallway";
  r0.dispatchEvent({ type: "change" });
  await new Promise(r => setTimeout(r, 10));
  assert.equal(srv.state.hazards.find(h => h.id === "spirit_r0_fire").cannot_be_used_reason, "too fast in hallway");

  await ctx.window.openMapHazard("HyruleField_Adult", "hf_adult_volvagia");
  assert.equal(ctx.HZ.open, true);
  assert.equal(ctx.HZ.sel, "hf_adult_volvagia");
  assert.deepEqual(ctx._openedMaps, ["HyruleField_Adult"]);
});

test("7. room lookup returns null on miss/failure, drag preserves room on null/non-position drags, creation falls back to 0 with message", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r5_wall",
      kind: "flame_wall",
      map: "SpiritTemple",
      room: 5,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [1, 100, 2],
      yaw: 0.25,
    },
  ], { roomResult: [null] });
  const ctx = loadHazardEnv(srv.fetch);
  const { hzLoad, hzLookupRoom, hzCommitDrag, hzPlaceAt } = ctx.window.HazardEditor;

  ctx.HZ.open = true;
  await hzLoad("SpiritTemple");

  assert.equal(await hzLookupRoom("SpiritTemple", [1, 100, 2]), null);
  srv.state.roomFail = true;
  assert.equal(await hzLookupRoom("SpiritTemple", [1, 100, 2]), null);
  srv.state.roomFail = false;

  const rec = ctx.HZ.rows[0];
  const beforePos = JSON.parse(JSON.stringify(rec));
  rec.pos = [3, 100, 4];
  await hzCommitDrag({ id: rec.id, mode: "pos", from: beforePos, moved: true });
  assert.equal(srv.state.hazards[0].room, 5);

  const roomCallsBeforeYaw = srv.state.calls.filter(c => c.url === "/api/enemies/room").length;
  srv.state.roomResult = [9];
  const beforeYaw = JSON.parse(JSON.stringify(ctx.HZ.rows[0]));
  ctx.HZ.rows[0].yaw = 1.1;
  await hzCommitDrag({ id: rec.id, mode: "yaw", from: beforeYaw, moved: true });
  assert.equal(srv.state.calls.filter(c => c.url === "/api/enemies/room").length, roomCallsBeforeYaw);
  assert.equal(srv.state.hazards[0].room, 5);

  srv.state.roomResult = [null];
  const created = await hzPlaceAt("flame_wall", "SpiritTemple", [10, 100, 10], null);
  assert.equal(created.room, 0);
  assert.match(ctx.HZ.msg, /room 0/i);
  assert.equal(ctx.HZ.msgBad, true);
});

test("8. hzSyncUndo ignores other-map rows while updating rev, blocked hazard undo names Hazards, and try status poll shows failure", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r0_wall",
      kind: "flame_wall",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [0, 100, 0],
      yaw: 0,
    },
    {
      id: "fire_r1_wall",
      kind: "flame_wall",
      map: "FireTemple",
      room: 1,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [5, 20, 5],
      yaw: 0,
    },
  ], { tryStatus: { state: "failed", text: "failed: spinup over budget", map: "SpiritTemple", selected_id: "spirit_r0_wall", seq: 1 } });
  const ctx = loadHazardEnv(srv.fetch);
  const { hzLoad, hzSyncUndo, hzPollTryStatus, hzStopTryPoll, hzDefaultRecord } = ctx.window.HazardEditor;

  ctx.HZ.open = true;
  await hzLoad("SpiritTemple");
  assert.equal(ctx.HZ.rows.length, 1);
  assert.equal(ctx.HZ.sel, "spirit_r0_wall");

  hzSyncUndo(
    { kind: "hazard", map: "FireTemple", id: "fire_r1_wall", before: { id: "fire_r1_wall" }, after: null },
    { rev: "rev9999999999999", item_rev: "irev99", record: { id: "fire_r1_wall", map: "FireTemple" } }
  );
  assert.equal(ctx.HZ.rev, "rev9999999999999");
  assert.equal(ctx.HZ.rows.length, 1);
  assert.equal(ctx.HZ.rows[0].id, "spirit_r0_wall");
  assert.equal(ctx.HZ.sel, "spirit_r0_wall");

  await ctx.hzTryInGame();
  hzStopTryPoll();
  await hzPollTryStatus();
  assert.equal(ctx.HZ.tryBad, true);
  assert.equal(ctx.HZ.tryStatus, "failed: spinup over budget");
  assert.equal(ctx.HZ.trying, false);

  ctx.HZ.open = false;
  ctx.UNDO.steps.push({ label: "edited spirit_r0_wall", recs: [{ kind: "hazard", map: "SpiritTemple", id: "spirit_r0_wall", before: {}, after: {} }] });
  let capturedMsg = "";
  const origUndoMsg = ctx.undoMsg;
  ctx.undoMsg = (t) => { capturedMsg = t; };
  await ctx.undoRun();
  ctx.undoMsg = origUndoMsg;
  assert.match(capturedMsg, /Hazards/);
  assert.doesNotMatch(capturedMsg, /Enemies/);

  const slideDef = hzDefaultRecord("sliding_spike", "SpiritTemple", [0, 0, 0], 0);
  assert.equal(slideDef.speed, 6.0);
  const stormDef = hzDefaultRecord("fireball_storm", "HyruleField_Adult", [0, 0, 0], null);
  assert.equal(stormDef.radius, 30.0);
  assert.equal(stormDef.interval, 300.0);
  assert.equal(stormDef.interval_jitter, 5.0);
  assert.equal(stormDef.fall, 3.5);
  assert.equal(stormDef.pool_size, 10);
  assert.equal(stormDef.pool_jitter, 5);
  const fbDef = hzDefaultRecord("giant_fireball", "SpiritTemple", [0, 0, 0], 0);
  assert.equal(fbDef.speed, 7.0);
  assert.equal(fbDef.cooldown, 90.0);
});

test("9. Data Table reason input in-flight guard prevents duplicate concurrent POSTs", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r0_fire",
      kind: "giant_fireball",
      map: "SpiritTemple",
      room: 0,
      can_be_used: false,
      cannot_be_used_reason: "needs work",
      start: [-4, 100, -4],
      end: [5, 100, -4],
    },
  ]);
  const ctx = loadHazardEnv(srv.fetch);
  await ctx.window.DataStudio.open("hazards");
  const inp = ctx.$("dt-table").querySelectorAll(".dt-hz-reason")[0];
  assert.ok(inp);
  inp.value = "clips wall";
  const editsBefore = srv.state.calls.filter(c => c.url === "/api/hazards/edit").length;
  inp.dispatchEvent({ type: "keydown", key: "Enter" });
  inp.dispatchEvent({ type: "change" });
  inp.dispatchEvent({ type: "blur" });
  await new Promise(r => setTimeout(r, 20));
  const editsAfter = srv.state.calls.filter(c => c.url === "/api/hazards/edit").length;
  assert.equal(editsAfter - editsBefore, 1);
  assert.equal(srv.state.hazards[0].cannot_be_used_reason, "clips wall");
});

test("10. Playtest spawn actor: hzAutoPlaytest, hzPlaytestOf, set/reset custom playtest, and undo/redo", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_r0_wall",
      kind: "flame_wall",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [0, 100, 0],
      yaw: 0,
    },
  ]);
  const ctx = loadHazardEnv(srv.fetch);
  const { hzLoad, hzAutoPlaytest, hzPlaytestOf, hzSetPlaytestAt, hzResetPlaytest } = ctx.window.HazardEditor;

  ctx.HZ.open = true;
  await hzLoad("SpiritTemple");
  const row = ctx.HZ.rows[0];

  const autoFw = hzAutoPlaytest(row);
  assert.deepEqual(plain(autoFw.pos), [0, 100.5, 6]);
  assert.equal(autoFw.yaw, 180);
  assert.deepEqual(plain(hzPlaytestOf(row)), plain(autoFw));

  const autoSp = hzAutoPlaytest({ kind: "floor_spikes", pos: [0, 10, 0], yaw: Math.PI / 2, scale: 1.0 });
  assert.deepEqual(plain(autoSp.pos), [4.5, 10.5, 0]);
  assert.equal(autoSp.yaw, 270);

  assert.equal(ctx.$("hz-pt-reset"), null);
  assert.match(ctx.$("hz-pt-pos").textContent, /Auto/);

  await hzSetPlaytestAt(row, [4, 100, 0]);
  const updated = ctx.HZ.rows[0];
  assert.deepEqual(plain(updated.playtest), { pos: [4, 100.5, 0], yaw: 270 });
  assert.deepEqual(plain(hzPlaytestOf(updated)), { pos: [4, 100.5, 0], yaw: 270 });
  assert.ok(ctx.$("hz-pt-reset"));
  assert.doesNotMatch(ctx.$("hz-pt-pos").textContent, /Auto/);

  await ctx.undoRun();
  assert.equal(ctx.HZ.rows[0].playtest, undefined);
  assert.deepEqual(plain(hzPlaytestOf(ctx.HZ.rows[0])), plain(autoFw));

  await ctx.redoRun();
  assert.deepEqual(plain(ctx.HZ.rows[0].playtest), { pos: [4, 100.5, 0], yaw: 270 });

  await hzResetPlaytest(row.id);
  assert.equal(ctx.HZ.rows[0].playtest, null);
  assert.deepEqual(plain(hzPlaytestOf(ctx.HZ.rows[0])), plain(autoFw));
  assert.equal(ctx.$("hz-pt-reset"), null);

  await ctx.undoRun();
  assert.deepEqual(plain(ctx.HZ.rows[0].playtest), { pos: [4, 100.5, 0], yaw: 270 });
});

test("11. spinning_blade uses 10m sweep radius and +12m auto playtest offset, and fireball_storm uses radius, jitter, and tooltips", async () => {
  const srv = makeHazardServer([
    {
      id: "gtg_blade",
      kind: "spinning_blade",
      map: "GerudoTrainingGround",
      room: 3,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [-2.1, 99.25, -8.77],
      speed: 55,
    },
    {
      id: "gtg_storm",
      kind: "fireball_storm",
      map: "GerudoTrainingGround",
      room: 3,
      can_be_used: false,
      cannot_be_used_reason: "draft",
      area: [10, 100, 20],
      radius: 12,
      interval: 60,
      interval_jitter: 0.5,
      fall: 3.5,
    },
  ]);
  const ctx = loadHazardEnv(srv.fetch);
  const { HZ_BLADE_SWEEP_RADIUS, hzLoad, hzAutoPlaytest, hzStormRadius, hzDefaultRecord } = ctx.window.HazardEditor;

  assert.equal(HZ_BLADE_SWEEP_RADIUS, 10);
  const autoBlade = hzAutoPlaytest({ kind: "spinning_blade", pos: [-2.1, 99.25, -8.77], speed: 55 });
  assert.deepEqual(plain(autoBlade.pos), [-2.1, 99.75, 3.23]);
  assert.equal(autoBlade.yaw, 180);

  const defStorm = hzDefaultRecord("fireball_storm", "GerudoTrainingGround", [1, 2, 3], 3);
  assert.equal(defStorm.radius, 30);
  assert.equal(defStorm.interval, 300);
  assert.equal(defStorm.interval_jitter, 5);
  assert.equal(defStorm.fall, 3.5);
  assert.equal(defStorm.pool_size, 10);
  assert.equal(defStorm.pool_jitter, 5);
  assert.equal("anchors" in defStorm, false);
  assert.equal(hzStormRadius({ size: [30, 20, 18] }), 15);
  assert.equal(hzStormRadius({ radius: 8, size: [30, 20, 18] }), 8);

  ctx.HZ.open = true;
  ctx.S.map = { name: "GerudoTrainingGround" };
  await hzLoad("GerudoTrainingGround");
  assert.equal(ctx.$("hz-try-btn").textContent, "Try in game");

  ctx.HZ.sel = "gtg_storm";
  ctx.hzRenderPanel();
  const insp = ctx.$("hz-inspector");
  const inputs = insp.querySelectorAll("input");
  assert.ok(inputs.some(i => /random variation/i.test(i.title || "")));
  assert.ok(inputs.some(i => /fall from the sky/i.test(i.title || "")));
  assert.ok(inputs.some(i => /radius in meters/i.test(i.title || "")));
});

test("12. 3D gizmo spec, axis lift/translate, yaw rotation, and snap-to-ground across hazard kinds", async () => {
  const srv = makeHazardServer([
    {
      id: "spirit_fb",
      kind: "giant_fireball",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      start: [0, 100, 0],
      end: [0, 100, 6],
      speed: 7,
      cooldown: 90,
    },
    {
      id: "spirit_spikes",
      kind: "floor_spikes",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [2, 102.5, 4],
      yaw: 0,
      scale: 1.0,
    },
    {
      id: "spirit_blade",
      kind: "spinning_blade",
      map: "SpiritTemple",
      room: 0,
      can_be_used: true,
      cannot_be_used_reason: null,
      pos: [5, 101, -3],
      speed: 55,
    },
  ], { roomResult: [3] });
  const ctx = loadHazardEnv(srv.fetch);
  const { hzLoad, hzGizmoSpec, hzTranslateRec, hzRotateRec, hzApplyGizmoDrag, hzSnapHazardToGround } = ctx.window.HazardEditor;

  ctx.HZ.open = true;
  await hzLoad("SpiritTemple");

  const fb = ctx.HZ.rows.find(r => r.id === "spirit_fb");
  const sp = ctx.HZ.rows.find(r => r.id === "spirit_spikes");
  const bl = ctx.HZ.rows.find(r => r.id === "spirit_blade");

  assert.deepEqual(plain(hzGizmoSpec(fb)), { origin: [0, 100, 0], rot: true, yaw: 0 });
  assert.deepEqual(plain(hzGizmoSpec(sp)), { origin: [2, 102.5, 4], rot: true, yaw: 0 });
  assert.deepEqual(plain(hzGizmoSpec(bl)), { origin: [5, 101, -3], rot: false, yaw: 0 });

  const fbFrom = JSON.parse(JSON.stringify(fb));
  hzTranslateRec(fb, fbFrom, 1.5, 2.0, -0.5);
  assert.deepEqual(plain(fb.start), [1.5, 102, -0.5]);
  assert.deepEqual(plain(fb.end), [1.5, 102, 5.5]);

  const fbRotFrom = JSON.parse(JSON.stringify(fb));
  hzRotateRec(fb, fbRotFrom, Math.PI / 2, false);
  assert.deepEqual(plain(fb.start), [1.5, 102, -0.5]);
  assert.deepEqual(plain(fb.end), [7.5, 102, -0.5]);

  ctx.gizmoAxisT = (_F, _orig, _axis, _x, y) => (300 - y) / 10;
  ctx.gizmoRingAngle = (_F, _orig, x) => x / 100;
  const spFrom = JSON.parse(JSON.stringify(sp));
  const liftDrag = { id: sp.id, gizmo: true, mode: "axis", part: "y", axis: [0, 1, 0], origin: spFrom.pos, t0: 0, from: spFrom, moved: false };
  hzApplyGizmoDrag(liftDrag, [400, 287], true);
  assert.equal(liftDrag.moved, true);
  assert.deepEqual(plain(sp.pos), [2, 104, 4]);

  const turnFrom = JSON.parse(JSON.stringify(sp));
  const turnDrag = { id: sp.id, gizmo: true, mode: "turn", part: "yaw", origin: turnFrom.pos, a0: 0, from: turnFrom, moved: false };
  hzApplyGizmoDrag(turnDrag, [50, 300], true);
  assert.equal(turnDrag.moved, true);
  assert.ok(Math.abs(sp.yaw - Math.PI / 6) < 0.01);

  ctx.gedSnapGround = (x, z) => [x, 100.0, z];
  await hzSnapHazardToGround(sp.id);
  assert.deepEqual(plain(ctx.HZ.rows.find(r => r.id === "spirit_spikes").pos), [2, 100, 4]);
  assert.equal(ctx.HZ.rows.find(r => r.id === "spirit_spikes").room, 3);

  await ctx.undoRun();
  assert.deepEqual(plain(ctx.HZ.rows.find(r => r.id === "spirit_spikes").pos), [2, 104, 4]);
});
