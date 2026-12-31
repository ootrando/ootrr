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
    const list = (reg.get(ev.type) || []).slice();
    for (const item of list) {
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
      repeat: false,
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
      title: "",
      type: "",
      placeholder: "",
      size: 0,
      width: 800,
      height: 600,
      parentNode: null,
      children: [],
      dataset: {},
      attrs: {},
      classList: { toggle() {}, add() {}, remove() {}, contains() { return false; } },
      setAttribute(k, v) { node.attrs[k] = String(v); },
      getAttribute(k) { return node.attrs[k]; },
      setPointerCapture() {},
      focus() {},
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
      contains(other) {
        let cur = other;
        while (cur) {
          if (cur === node) return true;
          cur = cur.parentNode;
        }
        return false;
      },
      querySelectorAll(sel) {
        const out = [];
        const walk = cur => {
          for (const ch of cur.children || []) {
            if (sel.startsWith(".") && String(ch.className || "").split(/\s+/).includes(sel.slice(1))) out.push(ch);
            else if (sel.startsWith("#") && ch.id === sel.slice(1)) out.push(ch);
            walk(ch);
          }
        };
        walk(node);
        return out;
      },
      remove() {
        if (!node.parentNode) return;
        const prev = node.parentNode.children;
        const idx = prev.indexOf(node);
        if (idx >= 0) prev.splice(idx, 1);
        node.parentNode = null;
      },
      append(...args) {
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const idx = prev.indexOf(child);
            if (idx >= 0) prev.splice(idx, 1);
          }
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
      before(...args) {
        const p = node.parentNode;
        if (!p) return;
        const idx = p.children.indexOf(node);
        if (idx < 0) return;
        const add = [];
        for (const a of args) {
          if (a === null || a === undefined || a === false) continue;
          const child = typeof a === "object" ? a : mkEl("#text", { textContent: String(a) });
          if (child.parentNode) {
            const prev = child.parentNode.children;
            const prevIdx = prev.indexOf(child);
            if (prevIdx >= 0) prev.splice(prevIdx, 1);
          }
          child.parentNode = p;
          add.push(child);
        }
        p.children.splice(idx, 0, ...add);
      },
    };
    Object.defineProperty(node, "isConnected", {
      enumerable: true,
      get() {
        let cur = node;
        while (cur) {
          if (cur === root) return true;
          cur = cur.parentNode;
        }
        return false;
      },
    });
    Object.defineProperty(node, "style", {
      enumerable: true,
      get() { return styleObj; },
      set(v) {
        if (typeof v === "string") {
          styleObj.cssText = v;
          for (const part of v.split(";")) {
            const idx = part.indexOf(":");
            if (idx < 0) continue;
            const k = part.slice(0, idx).trim().replace(/-([a-z])/g, (_, c) => c.toUpperCase());
            const val = part.slice(idx + 1).trim();
            if (k) styleObj[k] = val;
          }
        } else if (v && typeof v === "object") Object.assign(styleObj, v);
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
  const toastEl = mkEl("div", { id: "toast", style: "display:none" });
  const gedHud = mkEl("div", { id: "ged-hud" });
  const emBtn = mkEl("button", { id: "em-btn" });
  const emPanel = mkEl("div", { id: "em-panel" },
    mkEl("button", { id: "em-undo-btn", disabled: true, textContent: "Undo" }),
    mkEl("button", { id: "em-help-btn", textContent: "?" }),
    mkEl("div", { id: "em-help", hidden: true }),
    mkEl("div", { id: "em-place" }),
    mkEl("div", { id: "em-pal" }),
    mkEl("div", { id: "em-origins" }),
    mkEl("div", { id: "em-marks" }),
    mkEl("div", { id: "em-info" }),
    mkEl("select", { id: "em-fill" }),
    mkEl("span", { id: "em-fill-note" }),
  );
  const svPanel = mkEl("div", { id: "sv-panel" }, mkEl("div", { id: "sv-gates" }));
  root.append(gl, toastEl, gedHud, emBtn, emPanel, svPanel);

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
    getElementById: id => findById(root, id),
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
    emBtn,
  };
}

function loadApp(mockFetch, extra) {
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
    BigInt,
    Error,
    DataView,
    Uint8Array,
    TextDecoder,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    requestAnimationFrame: () => 1,
    cancelAnimationFrame: () => {},
    devicePixelRatio: 1,
    window: dom.windowObj,
    document: dom.document,
    $: dom.$,
    el: dom.el,
    S: {
      map: { name: "KokiriForest_Child" },
      maps: [{ name: "KokiriForest_Child", age: "child" }],
      look: { boxes: false },
    },
    drag: null,
    add,
    frame: () => frameObj,
    project,
    pickGround,
    pickHit: (x, y) => ({ at: pickGround(x, y), normal: [0, 1, 0] }),
    rightv: () => [1, 0, 0],
    fwd: () => [0, 0, 1],
    inCut: () => true,
    isEnemy: () => false,
    touch: () => {},
    rebuild: () => {},
    gsClose: () => {},
    svClose: () => {},
    cpButtons: () => {},
    fetch: mockFetch || (async () => ({ ok: true, status: 200, json: async () => ({}) })),
    ...(extra || {}),
  };

  vm.createContext(sandbox);
  for (const f of ["api.js", "enemies.js", "gate-edit.js", "undo.js", "move.js"]) {
    const code = fs.readFileSync(path.join(pageDir, f), "utf8");
    vm.runInContext(code, sandbox, { filename: f });
  }
  vm.runInContext(
    "this.EM = EM; this.GED = GED; this.UNDO = UNDO; this.MV = MV; this.undoBase = undoBase; this.emRec = emRec; this.gedRow = gedRow; this.gedKey = gedKey; this.emGuard = emGuard; this._setEmAim = v => { emAim = v; }; this._getEmAim = () => emAim;",
    sandbox
  );
  sandbox._dom = dom;
  sandbox._frame = frameObj;
  sandbox._project = p => project(frameObj, p);
  return sandbox;
}

const STYLE = "enemy_barrier_08";
function v2Gate(g) {
  if (!g || !g.wall) return g;
  const { wall, ...row } = g;
  const { zone = null, held = false, guard_kind = null, more_kind = null, ...t } = wall;
  return { source: "extra", ...row, targets: [{ kind: "wall", style: STYLE, ...t }], locks: [], can_have: { enemies: { guard_kind, more_kind, zone } }, can_be_used: !held, cannot_be_used_reason: held ? "held out of build" : null };
}
const wallOf = g => (g.targets || []).find(t => t.kind === "wall" && !t.hash);
const chestOf = g => ((g.targets || []).length === 1 && g.targets[0].kind === "chest" ? g.targets[0] : null);
const pad = n => String(n).padStart(2, "0");
function chestGate(map, c, twin, spot) {
  return {
    source: "extra", setting: "enemy_gates", map: map.replace(/_(Adult|Child).*$/, ""), room: c.room ?? null, module: null, timed: false,
    opens: { locations: [c.name], exits: [], entries: [] },
    watches: [{ placement: spot, reads: ["Dead", "Logic_Alive"], counted: true }],
    targets: [{ kind: "chest", name: c.name, map, hash: c.hash, pos: c.pos }],
    locks: [],
    can_have: { enemies: { guard_kind: "Enemy_Lizalfos", more_kind: null, zone: { center: c.pos, half: [8, 8], height: 8, yaw: 0 } } },
    can_be_swapped: true, cannot_be_swapped_reason: null, challenge: twin ? "zr_open_grotto_chest" : null, special: null, can_be_used: false, cannot_be_used_reason: "new chest gate: not verified yet",
  };
}

function makeServer(init) {
  const state = {
    placements: JSON.parse(JSON.stringify((init && init.placements) || [])),
    gates: Object.fromEntries(Object.entries(JSON.parse(JSON.stringify((init && init.gates) || {}))).map(([k, g]) => [k, v2Gate(g)])),
    pVer: 1,
    gVer: 1,
    pRev: 1,
    gRev: 1,
    calls: [],
    failPlacementEdit: (init && init.failPlacementEdit) || null,
    failGateEdit: (init && init.failGateEdit) || null,
    chests: JSON.parse(JSON.stringify((init && init.chests) || [])),
    failChest: (init && init.failChest) || null,
  };
  const pRevs = () => Object.fromEntries(state.placements.map(r => [r.id, r._rev || `pr${state.pRev}`]));
  const gRevs = () => Object.fromEntries(Object.entries(state.gates).map(([k, v]) => [k, v._rev || `gr${state.gRev}`]));
  const stripRev = r => {
    const c = JSON.parse(JSON.stringify(r));
    delete c._rev;
    return c;
  };
  const gateRows = map => {
    const base = map.replace(/_(Adult|Child).*$/, "");
    const tgt = g => wallOf(g) || chestOf(g);
    return Object.entries(state.gates)
      .filter(([, g]) => (tgt(g) ? tgt(g).map === map : (g.map === map || g.map === base)))
      .map(([id, g]) => ({
        id,
        name: (tgt(g) || {}).name ?? g.name ?? null,
        walls: (wallOf(g) || {}).walls || g.walls || [],
        chest: chestOf(g),
        shut_in: !!g.shut_in,
        zone: (g.can_have && g.can_have.enemies && g.can_have.enemies.zone) || null,
        held: tgt(g) ? g.can_be_used === false : null,
        spot: (wallOf(g) || {}).spot ?? null,
        watches: (g.watches || []).map(w => (typeof w === "string" ? w : w.placement)),
        opens: g.opens ?? null,
      }));
  };

  const fetch = async (url, opts) => {
    const method = (opts && opts.method) || "GET";
    const body = opts && opts.body ? JSON.parse(opts.body) : null;
    state.calls.push({ method, url, body });

    if (url.startsWith("/api/enemies/room")) {
      return { ok: true, status: 200, json: async () => ({ rooms: (body && Array.isArray(body.points) ? body.points : []).map(() => 0) }) };
    }

    if (url.startsWith("/api/placements/edit")) {
      if (state.failPlacementEdit) {
        const err = state.failPlacementEdit(body, state);
        if (err) return { ok: false, status: err.status || 409, json: async () => ({ error: err.error }) };
      }
      if (body.op === "delete") {
        const index = state.placements.findIndex(r => r.id === body.id);
        if (index < 0) return { ok: false, status: 404, json: async () => ({ error: `not found ${body.id}` }) };
        const [removed] = state.placements.splice(index, 1);
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ version: `pv${state.pVer}`, index, text: JSON.stringify(stripRev(removed)), changed: true }) };
      }
      if (body.op === "add") {
        const rec = JSON.parse(body.raw || JSON.stringify(body.record));
        rec._rev = `pr${++state.pRev}`;
        const idx = typeof body.index === "number" ? body.index : state.placements.length;
        state.placements.splice(idx, 0, rec);
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: rec.id, version: `pv${state.pVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "add") {
        let n = Math.max(0, ...Object.keys(state.gates).map(k => Number(k.replace("extra/gate_", "")) || 0)) + 1;
        const id = `extra/gate_${pad(n)}`;
        const rec = JSON.parse(body.raw || JSON.stringify(body.record));
        rec._rev = `gr${++state.gRev}`;
        state.gates[id] = rec;
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id, version: `gv${state.gVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "update") {
        const rec = state.placements.find(r => r.id === body.id);
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `not found ${body.id}` }) };
        Object.assign(rec, body.record || {});
        for (const k of body.unset || []) delete rec[k];
        rec._rev = `pr${++state.pRev}`;
        state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: rec.id, version: `pv${state.pVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
    }

    if (url.startsWith("/api/placements?")) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          version: `pv${state.pVer}`,
          revs: pRevs(),
          placements: state.placements.map(stripRev),
        }),
      };
    }

    if (url.startsWith("/api/enemies/placements?")) {
      return {
        ok: true,
        status: 200,
        json: async () => ({ rows: state.placements.map(stripRev), behaviors: {} }),
      };
    }

    if (url.startsWith("/api/enemies/gates?")) {
      const m = new URLSearchParams(url.split("?")[1]).get("map");
      return { ok: true, status: 200, json: async () => ({ map: m, rows: gateRows(m) }) };
    }

    if (url.startsWith("/api/gates/zone-new?")) {
      return { ok: true, status: 200, json: async () => ({ level: "ok", text: "ok", radius: 8, zone: { center: [2, 0, 2], half: [4, 4], height: 8, yaw: 0 } }) };
    }

    if (url.startsWith("/api/gates/zone-check?")) {
      return { ok: true, status: 200, json: async () => ({ level: "ok", text: "ok" }) };
    }

    if (url.startsWith("/api/gates/chests?")) {
      const m = new URLSearchParams(url.split("?")[1]).get("map");
      return { ok: true, status: 200, json: async () => ({ map: m, guard_kind: "Enemy_Lizalfos", chests: JSON.parse(JSON.stringify(state.chests)) }) };
    }

    if (url.startsWith("/api/gates/chest")) {
      if (state.failChest) {
        const err = state.failChest(body, state);
        if (err) return { ok: false, status: err.status || 400, json: async () => ({ error: err.error }) };
      }
      if (body.op === "add") {
        const c = state.chests.find(x => x.name === body.location);
        const maps = [body.map].concat(body.twin && c.twin ? [c.twin] : []);
        let n = Math.max(0, ...Object.keys(state.gates).map(k => Number(k.replace("extra/gate_", "")) || 0)) + 1;
        const ids = [], gates = {}, revs = {}, places = [];
        for (const m of maps) {
          const id = `extra/gate_${pad(n)}`, spot = `extra/gate/${pad(n)}/0`, rec = chestGate(m, c, maps.length > 1, spot);
          rec._rev = `gr${++state.gRev}`;
          state.gates[id] = rec;
          state.placements.push({ id: spot, kind: "Enemy_Lizalfos", origin: "hand", gate: id, pos: [c.pos[0] + 4, c.pos[1], c.pos[2]], rot_y: 0, age: m.endsWith("_Adult") ? "adult" : "child", room: c.room ?? null });
          ids.push(id); places.push(spot); gates[id] = stripRev(rec); revs[id] = rec._rev; n += 1;
        }
        state.gVer += 1; state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ ids, placements: places, gates, revs, version: `gv${state.gVer}`, placements_version: `pv${state.pVer}` }) };
      }
      if (body.op === "delete") {
        const h = chestOf(state.gates[body.id]).hash;
        const ids = Object.keys(state.gates).filter(k => chestOf(state.gates[k]) && chestOf(state.gates[k]).hash === h);
        for (const id of ids) delete state.gates[id];
        const gone = state.placements.filter(p => ids.includes(p.gate)).map(p => p.id);
        state.placements = state.placements.filter(p => !gone.includes(p.id));
        state.gVer += 1; state.pVer += 1;
        return { ok: true, status: 200, json: async () => ({ deleted: ids, placements: gone, version: `gv${state.gVer}`, placements_version: `pv${state.pVer}` }) };
      }
    }

    if (url.startsWith("/api/gates/edit")) {
      if (state.failGateEdit) {
        const err = state.failGateEdit(body, state);
        if (err) return { ok: false, status: err.status || 409, json: async () => ({ error: err.error }) };
      }
      if (body.op === "add") {
        let n = Math.max(0, ...Object.keys(state.gates).map(k => Number(k.replace("extra/gate_", "")) || 0)) + 1;
        const id = `extra/gate_${pad(n)}`;
        const rec = JSON.parse(body.raw || JSON.stringify(body.record));
        rec._rev = `gr${++state.gRev}`;
        state.gates[id] = rec;
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id, version: `gv${state.gVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "update") {
        const rec = state.gates[body.id];
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `gate ${body.id} missing` }) };
        Object.assign(rec, body.record || {});
        for (const k of body.unset || []) delete rec[k];
        rec._rev = `gr${++state.gRev}`;
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: body.id, version: `gv${state.gVer}`, rev: rec._rev, record: stripRev(rec), changed: true }) };
      }
      if (body.op === "delete") {
        const rec = state.gates[body.id];
        if (!rec) return { ok: false, status: 404, json: async () => ({ error: `gate ${body.id} missing` }) };
        delete state.gates[body.id];
        state.gVer += 1;
        return { ok: true, status: 200, json: async () => ({ id: body.id, version: `gv${state.gVer}`, rev: null, record: null, changed: true, text: JSON.stringify(stripRev(rec)) }) };
      }
    }

    if (url.startsWith("/api/gates?")) {
      const revs = gRevs();
      const gates = Object.fromEntries(Object.entries(state.gates).map(([k, v]) => [k, stripRev(v)]));
      return { ok: true, status: 200, json: async () => ({ version: `gv${state.gVer}`, revs, gates }) };
    }

    return { ok: true, status: 200, json: async () => ({}) };
  };

  return { state, fetch };
}

function seedGateState(ctx, srv, mapName = "KokiriForest_Child") {
  const base = ctx.undoBase(mapName);
  ctx.EM.open = true;
  ctx.EM.name = mapName;
  ctx.EM.baseRows = srv.state.placements.map(r => ctx.emRec(r));
  ctx.emSyncRows();
  ctx.GED.ver = `gv${srv.state.gVer}`;
  ctx.GED.revs = Object.fromEntries(Object.keys(srv.state.gates).map(k => [k, srv.state.gates[k]._rev || "gr1"]));
  ctx.GED.recs = JSON.parse(JSON.stringify(srv.state.gates));
  ctx.EM.gates = Object.entries(srv.state.gates).map(([id, rec]) => ctx.gedRow(id, rec));
  return base;
}

test("1. zone yaw rotation handle rotates the zone, move/resize preserve yaw, and Reset 0° clears yaw", async () => {
  const srv = makeServer({
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Turned Gate",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
          spot: [0, 0, -2],
          zone: { center: [0, 0, 0], half: [2, 2], height: 8, yaw: Math.PI / 4 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const z0 = ctx.EM.gates[0].zone;
  const ringR = ctx.gizmoScale(ctx.frame(), z0.center) * 0.82;
  const turnVec = [Math.sin(z0.yaw) * ringR, Math.cos(z0.yaw) * ringR];
  const turnPt = ctx._project([z0.center[0] + turnVec[0], z0.center[1], z0.center[2] + turnVec[1]]);
  const turnHit = ctx.gedHandle(turnPt[0], turnPt[1]);
  assert.ok(turnHit);
  assert.equal(turnHit.mode, "turn");

  const cornerPt = ctx._project([0, 0, Math.SQRT2 * 2]);
  const cornerHit = ctx.gedHandle(cornerPt[0], cornerPt[1]);
  assert.ok(cornerHit);
  assert.equal(cornerHit.mode, "corner");

  ctx.GED.mg = "extra/gate_01";
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: cornerPt[0], clientY: cornerPt[1] });
  assert.equal(ctx.GED.drag, null);
  ctx.GED.mg = "";

  const gt = ctx.EM.gates.find(g => g.id === "extra/gate_01");
  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "move", from: JSON.parse(JSON.stringify(gt.zone)), start: [0, 0, 0] }, [1, 0, 1]);
  assert.ok(Math.abs(gt.zone.yaw - Math.PI / 4) < 1e-3);

  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "corner", corner: 2, from: JSON.parse(JSON.stringify(gt.zone)) }, [3, 0, 3]);
  assert.ok(Math.abs(gt.zone.yaw - Math.PI / 4) < 1e-3);

  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "turn", from: JSON.parse(JSON.stringify(gt.zone)) }, [gt.zone.center[0] + 5, 0, gt.zone.center[2]]);
  assert.ok(Math.abs(gt.zone.yaw - Math.PI / 2) < 0.05);

  gt.zone.yaw = Math.PI / 4;
  ctx.GED.chk["extra/gate_01"] = { key: ctx.gedKey(gt.zone), level: "ok", text: "ok" };
  ctx.emInfo();
  const note = ctx.$("ged-zone-note");
  const resetBtn = ctx.$("ged-zone-reset-yaw");
  assert.ok(resetBtn);
  assert.equal(note.textContent, "Zone: ok");
  assert.equal(note.style.color, "");

  resetBtn.dispatchEvent({ type: "click" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.gates["extra/gate_01"].can_have.enemies.zone.yaw, 0);
  assert.equal(ctx.EM.gates[0].zone.yaw, 0);
  assert.equal(ctx.$("ged-zone-reset-yaw"), null);
});

test("2. hovering an enemy while EM.gsel is set keeps Gate Editor controls and #ged-name intact", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Forest Exit",
          map: "KokiriForest_Child",
          walls: [[[0, 0, -3], [4, 0, -3]]],
          held: false,
          zone: { center: [2, 0, 2], half: [1, 1], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const nameInput = ctx.$("ged-name");
  const hoverBox = ctx.$("em-gate-hover");
  assert.ok(nameInput);
  assert.ok(hoverBox);
  assert.equal(hoverBox.style.display, "none");
  nameInput.value = "Unsaved Typed Gate";

  const p1Screen = ctx._project([0, 0, 0]);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: p1Screen[0], clientY: p1Screen[1] });
  assert.equal(ctx.EM.hover.id, "p1");
  assert.equal(ctx.$("ged-name"), nameInput);
  assert.equal(ctx.$("ged-name").value, "Unsaved Typed Gate");
  assert.equal(hoverBox.style.display, "");
  assert.equal(hoverBox.textContent, "Pointing at Enemy_Keese (hand, guard of extra/gate_01)");

  const emptyScreen = ctx._project([8, 0, 8]);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: emptyScreen[0], clientY: emptyScreen[1] });
  assert.equal(ctx.EM.hover, null);
  assert.equal(ctx.$("ged-name"), nameInput);
  assert.equal(ctx.$("ged-name").value, "Unsaved Typed Gate");
  assert.equal(hoverBox.style.display, "none");
  assert.equal(hoverBox.textContent, "");
});

test("3. emGuard and emGuards recognize both r.gate and watch-only placements", async () => {
  const srv = makeServer({
    placements: [
      { id: "p_direct", kind: "Enemy_Stalfos", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p_baba_1", kind: "Enemy_DekuBaba", origin: "vanilla", pos: [2, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p_other", kind: "Enemy_Keese", origin: "hand", pos: [4, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -2], [2, 0, -2]]], held: false },
      },
      "extra/gate_06": {
        map: "KokiriForest",
        watches: [{ placement: "p_baba_1", reads: ["Dead", "Logic_Alive"], counted: true }, { placement: "p_baba_2", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Deku Path", map: "KokiriForest_Child", walls: [[[2, 0, -2], [4, 0, -2]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const fillRow = { id: "p_baba_2", kind: "Enemy_DekuBaba", origin: "fill", fill: 1, pos: [3, 0, 0], rot_y: 0, age: "child", room: 0 };
  const draftRow = { id: "p_baba_2", kind: "Enemy_DekuBaba", origin: "preview", draft: true, pos: [3, 0, 0], rot_y: 0, age: "child", room: 0 };
  ctx.EM.fillRows = [fillRow];
  ctx.EM.previewRows = [draftRow];
  ctx.emSyncRows();

  const direct = ctx.EM.rows.find(r => r.id === "p_direct");
  const baba1 = ctx.EM.rows.find(r => r.id === "p_baba_1");
  const other = ctx.EM.rows.find(r => r.id === "p_other");
  const gate01 = ctx.EM.gates.find(g => g.id === "extra/gate_01");
  const gate06 = ctx.EM.gates.find(g => g.id === "extra/gate_06");

  assert.equal(ctx.emGuard(direct), true);
  assert.equal(ctx.emGuard(baba1), true);
  assert.equal(ctx.emGuard(other), false);
  assert.equal(ctx.emGuard(fillRow), false);
  assert.equal(ctx.emGuard(draftRow), false);

  assert.deepEqual(Array.from(ctx.emGuards(gate01), r => r.id), ["p_direct"]);
  assert.deepEqual(Array.from(ctx.emGuards(gate06), r => r.id), ["p_baba_1"]);
  assert.deepEqual(Array.from(ctx.emGuardOf(baba1)), ["extra/gate_06"]);
  assert.match(ctx.emHoverText(baba1), /guard of extra\/gate_06/);

  ctx.GED.mg = "extra/gate_06";
  await ctx.gedGuardToggle(gate06, baba1);
  assert.deepEqual(srv.state.gates["extra/gate_06"].watches.map(w => w.placement), ["p_baba_2"]);
  assert.equal(srv.state.calls.some(c => c.url.startsWith("/api/placements/edit")), false);
  await ctx.undoRun();
  assert.deepEqual(srv.state.gates["extra/gate_06"].watches.map(w => w.placement), ["p_baba_1", "p_baba_2"]);
  ctx.GED.mg = "";
});

test("4. gedRun / gedSync sync name and can_be_used, allow any guard to enable, and preserve Not saved across gedReload", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Old Name",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  let useCb = ctx.$("ged-held");
  assert.equal(useCb.checked, false);
  useCb.checked = true;
  useCb.dispatchEvent({ type: "change" });
  assert.equal(useCb.checked, false);
  assert.equal(ctx.GED.msg, "Cannot enable gate_01: add at least one guard first.");
  assert.equal(srv.state.calls.filter(c => c.url.startsWith("/api/gates/edit")).length, 0);

  wallOf(srv.state.gates["extra/gate_01"]).spot = [1, 0, 1];
  wallOf(ctx.GED.recs["extra/gate_01"]).spot = [1, 0, 1];
  ctx.EM.gates[0].spot = [1, 0, 1];
  ctx.EM.baseRows[0].gate = "extra/gate_01";
  ctx.emSyncRows();
  ctx.emInfo();
  useCb = ctx.$("ged-held");
  useCb.checked = true;
  useCb.dispatchEvent({ type: "change" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.EM.gates[0].held, false);
  assert.equal(ctx.GED.recs["extra/gate_01"].can_be_used, true);
  assert.equal(ctx.GED.recs["extra/gate_01"].cannot_be_used_reason, null);
  assert.equal(ctx.UNDO.steps.length, 1);

  await ctx.undoRun();
  assert.equal(ctx.EM.gates[0].held, true);
  assert.equal(ctx.GED.recs["extra/gate_01"].can_be_used, false);
  assert.equal(ctx.$("ged-held").checked, false);

  ctx.$("ged-name").value = "Renamed Gate";
  ctx.$("ged-name-save").dispatchEvent({ type: "click" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.EM.gates[0].name, "Renamed Gate");
  assert.equal(ctx.$("ged-name").value, "Renamed Gate");
  assert.equal(ctx.$("ged-msg").textContent, "Saved: renamed gate to Renamed Gate.");

  await ctx.undoRun();
  assert.equal(ctx.EM.gates[0].name, "Old Name");
  assert.equal(ctx.$("ged-name").value, "Old Name");

  srv.state.failGateEdit = () => ({ status: 409, error: "gate changed on disk" });
  await ctx.gedRun("extra/gate_01", { name: "Conflict Name" }, "renamed gate to Conflict Name");
  assert.equal(ctx.GED.msg, "Not saved: gate changed on disk");
  assert.equal(ctx.$("ged-msg").textContent, "Not saved: gate changed on disk");
  assert.ok(srv.state.calls.some(c => c.url.startsWith("/api/enemies/gates?")));
});

test("5. #gl pointerdown in move.js does not start MV.drag when GED.add, GED.nw, GED.mg, or GED.drag is active", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -4], [4, 0, -4]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const pt = ctx._project([0, 0, 0]);

  ctx.GED.add = { id: "extra/gate_01", p1: null };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.add = null;

  ctx.GED.nw = { name: "New Gate", map: "KokiriForest_Child", pts: [] };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.nw = null;

  ctx.EM.gsel = "extra/gate_01";
  ctx.GED.mg = "extra/gate_01";
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.mg = "";
  ctx.EM.gsel = "";

  ctx.GED.drag = { id: "extra/gate_01", wi: 0, end: 0, from: [[[0, 0, -4], [4, 0, -4]]], moved: false };
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.equal(ctx.MV.drag, null);
  ctx.GED.drag = null;

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: pt[0], clientY: pt[1] });
  assert.ok(ctx.MV.drag);
  assert.equal(ctx.MV.drag.kind, "move");
});

test("6. mvDelete detaches deleted guard IDs from gate watches, records combined undo step, and handles errors", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p2", kind: "Enemy_Stalfos", origin: "hand", gate: "extra/gate_01", pos: [1, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p3", kind: "Enemy_DekuBaba", origin: "hand", pos: [2, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [{ placement: "p1", reads: ["Dead", "Logic_Alive"], counted: true }, { placement: "p2", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -2], [2, 0, -2]]], held: false },
      },
      "extra/gate_06": {
        map: "KokiriForest",
        watches: [{ placement: "p3", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Gate 6", map: "KokiriForest_Child", walls: [[[2, 0, -2], [4, 0, -2]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.MV.map = "KokiriForest_Child";
  ctx.MV.picked = new Set(["p1", "p3"]);

  await ctx.mvDelete();
  assert.deepEqual(Array.from(ctx.EM.baseRows, r => r.id), ["p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), ["p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_06"].watches, w => w.placement), []);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_01").watches), ["p2"]);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_06").watches), []);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.deepEqual(
    Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`),
    ["placement:p1", "placement:p3", "gate:extra/gate_01", "gate:extra/gate_06"]
  );
  assert.equal(ctx.EM.said.text, "Deleted 2. Ctrl+Z brings them back.");

  await ctx.undoRun();
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.deepEqual(Array.from(ctx.EM.baseRows, r => r.id).sort(), ["p1", "p2", "p3"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), ["p1", "p2"]);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_06"].watches, w => w.placement), ["p3"]);
  assert.deepEqual(Array.from(ctx.EM.gates.find(g => g.id === "extra/gate_01").watches), ["p1", "p2"]);

  ctx.MV.picked = new Set(["p1", "p2"]);
  const secondId = ctx.mvRows()[1].id;
  const firstId = ctx.mvRows()[0].id;
  srv.state.failPlacementEdit = body => (body.op === "delete" && body.id === secondId ? { status: 409, error: `${secondId} conflict` } : null);
  await ctx.mvDelete();
  assert.equal(ctx.EM.said.bad, true);
  assert.equal(ctx.EM.said.text, `Not saved: ${secondId} conflict (1 of 2 were deleted and can be undone)`);
  assert.deepEqual(Array.from(srv.state.gates["extra/gate_01"].watches, w => w.placement), [secondId]);
  assert.deepEqual(Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`), [`placement:${firstId}`, "gate:extra/gate_01"]);
  await ctx.undoRun();
  srv.state.failPlacementEdit = null;

  srv.state.failGateEdit = () => ({ status: 500, error: "gate write failed" });
  ctx.MV.picked = new Set(["p1"]);
  await ctx.mvDelete();
  assert.equal(ctx.EM.said.bad, true);
  assert.match(ctx.EM.said.text, /gate write failed.*\(1 of 1 were deleted and can be undone\)/);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.deepEqual(Array.from(ctx.UNDO.steps[0].recs, r => `${r.kind}:${r.id}`), ["placement:p1"]);
});

test("7. closing #em-btn clears active GED.add, GED.mg, and GED.nw via gedCancelTools", () => {
  const srv = makeServer({
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emShow();

  ctx.GED.add = { id: "extra/gate_01", p1: [1, 0, 1] };
  ctx.GED.mg = "extra/gate_01";
  ctx.GED.nw = { name: "New", map: "KokiriForest_Child", pts: [[0, 0, 0]] };
  ctx.GED.msg = "Working";
  ctx.EM.sel = new Set(["Enemy_Keese"]);

  ctx._dom.emBtn.dispatchEvent({ type: "click" });
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.GED.mg, "");
  assert.equal(ctx.GED.nw, null);
  assert.equal(ctx.GED.msg, "");
  assert.equal(ctx.EM.sel.size, 0);
});

test("8. Ctrl+Z respects drag/aim/new-gate guards, cancels GED.add/GED.mg before undo, and undoSync clears always", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "special", always: true, pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Old", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);

  ctx.undoPush("edit 1", [{ kind: "gate", map: "KokiriForest", id: "extra/gate_01", before: { targets: [{ kind: "wall", style: STYLE, name: "Old" }] }, after: { targets: [{ kind: "wall", style: STYLE, name: "New" }] }, rev: "gr1" }]);
  wallOf(srv.state.gates["extra/gate_01"]).name = "New";

  ctx.MV.drag = { kind: "move" };
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx.MV.drag = null;

  ctx._setEmAim({ kind: "Enemy_Keese" });
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx._setEmAim(null);

  ctx.GED.nw = { name: "Draft", map: "KokiriForest_Child", pts: [[0, 0, 0]] };
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.ok(ctx.GED.nw);
  ctx.GED.nw = null;

  ctx.GED.add = { id: "extra/gate_01", p1: [1, 0, 1] };
  ctx.GED.mg = "extra/gate_01";
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.GED.mg, "");
  assert.equal(ctx.UNDO.steps.length, 0);

  ctx.undoSync(
    { kind: "placement", map: "KokiriForest", id: "p1", before: { origin: "generated" } },
    { record: { id: "p1", kind: "Enemy_Keese", origin: "generated", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 } }
  );
  assert.equal("always" in ctx.EM.baseRows[0], false);
  assert.equal(ctx.EM.baseRows[0].origin, "generated");
});

test("9. window.openMapGate switches to Map, closes SV/GS, opens Enemies, loads gates, and selects gateId", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate One", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false },
      },
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate Two", map: "KokiriForest_Child", walls: [[[6, 0, 0], [8, 0, 0]]], held: true },
      },
    },
  });
  let tab = "data";
  let tabOpts = null;
  let svOpen = true;
  let gsOpen = true;
  let loadedMap = "";
  const ctx = loadApp(srv.fetch, {
    S: {
      map: { name: "LostWoods" },
      maps: [
        { name: "KokiriForest_Child", age: "child", area: "Kokiri Forest" },
        { name: "LostWoods", age: "child", area: "Lost Woods" },
      ],
      look: { boxes: false },
    },
    DevTools: {
      switchTab(next, opts) { tab = next; tabOpts = opts; },
    },
    loadMap: async name => {
      loadedMap = name;
      ctx.S.map = { name };
    },
    svClose: () => { svOpen = false; },
    gsClose: () => { gsOpen = false; },
  });
  assert.equal(typeof ctx._dom.windowObj.openMapGate, "function");

  await ctx._dom.windowObj.openMapGate("KokiriForest", "extra/gate_02");
  assert.equal(tab, "map");
  assert.deepEqual(JSON.parse(JSON.stringify(tabOpts)), { push: true });
  assert.equal(loadedMap, "KokiriForest_Child");
  assert.equal(svOpen, false);
  assert.equal(gsOpen, false);
  assert.equal(ctx.EM.open, true);
  assert.equal(ctx.EM.gshow, true);
  assert.equal(ctx.EM.name, "KokiriForest_Child");
  assert.equal(ctx.EM.gsel, "extra/gate_02");
  assert.equal(ctx.GED.mode, "enemies");
  assert.equal(ctx.GED.host, ctx.$("em-panel"));

  const items = ctx.$("ged-list").querySelectorAll(".ged-item");
  assert.deepEqual(items.map(x => x.title), ["extra/gate_01", "extra/gate_02"]);
  assert.equal(items[0].className.split(/\s+/).includes("on"), false);
  assert.equal(items[1].className.split(/\s+/).includes("on"), true);
  assert.equal(ctx.$("ged-name").value, "Gate Two");
  assert.ok(ctx.$("ged-mg"));
});

test("10. drawEnemyDots and emPickGate in silver mode draw and pick gates without drawing enemy dots", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [8, 0, 8], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Gate One",
          map: "KokiriForest_Child",
          walls: [[[0, 0, -4], [4, 0, -4]]],
          held: false,
          zone: { center: [2, 0, -2], half: [1, 1], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.open = false;
  ctx.EM.gshow = false;
  ctx.SV = { open: true };
  ctx.gedMount(ctx.$("sv-gates"), { mode: "silver" });

  const arcs = [];
  const texts = [];
  let lineMoves = 0;
  const gSpy = {
    globalAlpha: 1,
    strokeStyle: "",
    fillStyle: "",
    lineWidth: 1,
    font: "",
    textAlign: "",
    textBaseline: "",
    setLineDash() {},
    beginPath() {},
    closePath() {},
    moveTo() { lineMoves++; },
    lineTo() {},
    rect() {},
    arc(x, y, r) { arcs.push([Math.round(x), Math.round(y), r]); },
    stroke() {},
    fill() {},
    strokeText(t, x, y) { texts.push({ t, x, y }); },
    fillText() {},
  };

  ctx.drawEnemyDots(ctx._frame, gSpy);
  assert.ok(lineMoves > 0);
  assert.equal(texts.some(x => x.t === "gate_01"), true);

  const enemyPt = ctx._project([8, 0, 8]);
  assert.equal(arcs.some(([x, y]) => Math.hypot(x - enemyPt[0], y - enemyPt[1]) < 2), false);
  assert.equal(ctx.emPick(enemyPt[0], enemyPt[1]), null);

  const gatePt = ctx._project([2, 2, -4]);
  const picked = ctx.emPickGate(gatePt[0], gatePt[1]);
  assert.ok(picked);
  assert.equal(picked.id, "extra/gate_01");

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: gatePt[0], clientY: gatePt[1] });
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: gatePt[0], clientY: gatePt[1] });
  assert.equal(ctx.EM.gsel, "extra/gate_01");
  assert.equal(ctx.EM.open, false);

  ctx.SV.open = false;
  texts.length = 0;
  lineMoves = 0;
  ctx.drawEnemyDots(ctx._frame, gSpy);
  assert.equal(lineMoves, 0);
  assert.equal(texts.length, 0);
  assert.equal(ctx.emPickGate(gatePt[0], gatePt[1]), null);
});

test("11. Ctrl+Z in silver mode undoes gate edits cleanly and refuses non-gate undo steps", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", gate: "extra/gate_01", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [{ placement: "p1", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Old Name", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: true },
      },
    },
  });
  const svState = { open: true, said: null };
  const ctx = loadApp(srv.fetch, {
    SV: svState,
    svSay(text, bad) { svState.said = text ? { text, bad: !!bad } : null; },
  });
  seedGateState(ctx, srv);
  ctx.EM.open = false;
  ctx.gedMount(ctx.$("sv-gates"), { mode: "silver" });
  ctx.EM.gsel = "extra/gate_01";
  ctx.gedRefresh();

  ctx.$("ged-name").value = "New Silver Name";
  ctx.$("ged-name-save").click();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(wallOf(srv.state.gates["extra/gate_01"]).name, "New Silver Name");

  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.equal(wallOf(srv.state.gates["extra/gate_01"]).name, "Old Name");
  assert.equal(ctx.EM.gates[0].name, "Old Name");
  assert.equal(ctx.$("ged-name").value, "Old Name");
  assert.equal(ctx.$("ged-msg").textContent, "Undone: renamed gate to New Silver Name.");
  assert.equal(svState.said.text, "Undone: renamed gate to New Silver Name.");
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.$("em-panel").className, "");

  ctx.GED.add = { id: "extra/gate_01", p1: [0, 0, 0] };
  ctx.$("ged-name").value = "Second Name";
  ctx.$("ged-name-save").click();
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.UNDO.steps.length, 1);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(ctx.GED.add, null);
  assert.equal(ctx.UNDO.steps.length, 0);
  assert.equal(wallOf(srv.state.gates["extra/gate_01"]).name, "Old Name");

  ctx.undoPush("moved Enemy_Keese", [
    { kind: "placement", map: "KokiriForest", id: "p1", before: { pos: [0, 0, 0] }, after: { pos: [5, 0, 5] }, rev: "pr1" },
  ]);
  const callsBefore = srv.state.calls.length;
  const placementsBefore = JSON.stringify(srv.state.placements);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.calls.length, callsBefore);
  assert.equal(JSON.stringify(srv.state.placements), placementsBefore);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(svState.said.bad, true);
  assert.match(svState.said.text, /Open Enemies to undo it/);
  assert.match(ctx.$("ged-msg").textContent, /Open Enemies to undo it/);
  assert.equal(ctx.EM.open, false);
  assert.equal(ctx.$("em-panel").className, "");

  ctx.UNDO.steps.pop();
  ctx.undoPush("deleted gate gate_01 and cleared 1 guard", [
    { kind: "placement", map: "KokiriForest", id: "p1", before: { gate: "extra/gate_01" }, after: {}, rev: "pr1" },
    { kind: "gate", map: "KokiriForest", id: "extra/gate_01", before: v2Gate({ map: "KokiriForest", wall: { name: "Old Name" } }), after: null },
  ]);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "z" });
  await new Promise(r => setTimeout(r, 0));
  assert.equal(srv.state.calls.length, callsBefore);
  assert.equal(ctx.UNDO.steps.length, 1);
  assert.equal(svState.said.bad, true);

  ctx.UNDO.steps.pop();
  ctx.EM.name = "";
  ctx.EM.open = true;
  ctx.undoSync(
    { kind: "placement", map: "KokiriForest", id: "p1", before: { pos: [0, 0, 0] } },
    { record: { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [1, 0, 2], rot_y: 0, age: "child", room: 0 } }
  );
  assert.deepEqual(Array.from(ctx.EM.baseRows[0].pos), [1, 0, 2]);
});

test("12. gedLoadMap ignores stale in-flight /api/gates response from previous map", async () => {
  let resolveSlowGate = null;
  const ctx = loadApp(async url => {
    if (url === "/api/enemies/gates?map=MapA_Child") {
      return { ok: true, status: 200, json: async () => ({ rows: [] }) };
    }
    if (url === "/api/gates?map=MapA") {
      return new Promise(r => { resolveSlowGate = r; });
    }
    if (url === "/api/enemies/gates?map=MapB_Child") {
      return { ok: true, status: 200, json: async () => ({ rows: [{ id: "extra/gate_02", name: "Gate B", walls: [], held: true }] }) };
    }
    if (url === "/api/gates?map=MapB") {
      return {
        ok: true,
        status: 200,
        json: async () => ({ version: "vB", revs: { "extra/gate_02": "rB" }, gates: { "extra/gate_02": v2Gate({ map: "MapB", wall: { name: "Gate B" } }) } }),
      };
    }
    throw new Error("unexpected " + url);
  });
  const pA = ctx.gedLoadMap("MapA_Child");
  await new Promise(r => setTimeout(r, 0));
  const pB = ctx.gedLoadMap("MapB_Child");
  await pB;
  assert.equal(ctx.GED.ver, "vB");
  assert.ok(ctx.GED.recs["extra/gate_02"]);
  resolveSlowGate({
    ok: true,
    status: 200,
    json: async () => ({ version: "vA", revs: { "extra/gate_01": "rA" }, gates: { "extra/gate_01": v2Gate({ map: "MapA", wall: { name: "Gate A" } }) } }),
  });
  await pA;
  assert.equal(ctx.GED.ver, "vB");
  assert.equal(ctx.GED.recs["extra/gate_01"], undefined);
  assert.ok(ctx.GED.recs["extra/gate_02"]);
});

const SCHEMA = JSON.parse(fs.readFileSync(path.resolve(pageDir, "..", "..", "data", "schemas", "gates.schema.json"), "utf8"));
function schemaFaults(row) {
  const gate = SCHEMA.$defs.gate, at = SCHEMA.$defs.actor_target, extra = gate.allOf[2];
  assert.equal(extra.if.properties.source.const, "extra");
  const out = [];
  for (const f of [...gate.required, ...extra.then.required]) if (!(f in row)) out.push(`row lacks ${f}`);
  for (const f of Object.keys(row)) if (!(f in gate.properties)) out.push(`row has ${f}`);
  if (!Array.isArray(row.locks) || row.locks.length) out.push("locks is not []");
  if (!Array.isArray(row.targets) || row.targets.length !== 1) out.push("not one target");
  const t = (row.targets || [])[0] || {};
  for (const f of [...at.required, ...at.allOf[1].then.required, "style"]) if (!(f in t)) out.push(`wall lacks ${f}`);
  for (const f of Object.keys(t)) if (!(f in at.properties)) out.push(`wall has ${f}`);
  if (!at.properties.style.enum.includes(t.style)) out.push(`style ${t.style}`);
  const en = gate.properties.can_have.properties.enemies, e = (row.can_have || {}).enemies || {};
  for (const f of en.required) if (!(f in e)) out.push(`can_have.enemies lacks ${f}`);
  for (const f of Object.keys(e)) if (!(f in en.properties)) out.push(`can_have.enemies has ${f}`);
  for (const f of SCHEMA.$defs.zone.required) if (!e.zone || !(f in e.zone)) out.push(`zone lacks ${f}`);
  if (typeof row.can_be_used !== "boolean") out.push("can_be_used is not true or false");
  if (row.can_be_used && row.cannot_be_used_reason !== null) out.push("cannot_be_used_reason must be null when can_be_used is true");
  if (!row.can_be_used && (typeof row.cannot_be_used_reason !== "string" || !row.cannot_be_used_reason)) out.push("cannot_be_used_reason must be non-empty string when can_be_used is false");
  return out;
}

test("13. a wall saved by the editor is Schema v2, keeps its style, guard kind and every other field, and a new gate is Schema v2", async () => {
  const row = {
    source: "extra", setting: "enemy_gates", map: "KokiriForest", room: 4, module: null, timed: false,
    opens: { locations: ["KF Midos Top Left Chest"], exits: [], entries: [] },
    watches: [{ placement: "extra/gate/01/0", reads: ["Dead", "Logic_Alive"], counted: true }],
    targets: [{ kind: "wall", style: "enemy_barrier_06", name: "Old", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], sink: 0.5, radius: 10.0, loose: [[1, 0, 1]], scale: 1.5, closed_forest_only: true }],
    locks: [],
    can_have: { enemies: { guard_kind: "Enemy_Keese", more_kind: "Enemy_Wolfos", zone: { center: [2, 0, 3], half: [2, 2], height: 8, yaw: 0 } } },
    can_be_swapped: true, cannot_be_swapped_reason: null, challenge: "kf_test", special: null, can_be_used: true, cannot_be_used_reason: null,
  };
  assert.deepEqual(schemaFaults(row), []);
  const srv = makeServer({ gates: { "extra/gate_01": row } });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  await ctx.gedRun("extra/gate_01", { name: "New" }, "renamed gate to New");
  await ctx.gedRun("extra/gate_01", { zone: { center: [2, 0, 4], half: [3, 2], height: 9, yaw: 0 } }, "moved the zone");
  await ctx.gedRun("extra/gate_01", { walls: [[[0, 0, 0], [5, 0, 0]]] }, "moved the far end of wall 1");
  await ctx.gedRun("extra/gate_01", { can_be_used: false, cannot_be_used_reason: "not ready" }, "disabled the gate (not used)");
  const sent = srv.state.calls.filter(c => c.url.startsWith("/api/gates/edit")).map(c => c.body);
  assert.equal(sent.length, 4);
  for (const b of sent) assert.deepEqual(Object.keys(b.record).sort(), ["can_be_used", "can_have", "cannot_be_used_reason", "targets"]);
  const saved = JSON.parse(JSON.stringify(srv.state.gates["extra/gate_01"]));
  delete saved._rev;
  assert.deepEqual(schemaFaults(saved), []);
  assert.deepEqual(saved, {
    ...row,
    targets: [{ ...row.targets[0], name: "New", walls: [[[0, 0, 0], [5, 0, 0]]] }],
    can_have: { enemies: { ...row.can_have.enemies, zone: { center: [2, 0, 4], half: [3, 2], height: 9, yaw: 0 } } },
    can_be_used: false,
    cannot_be_used_reason: "not ready",
  });
  assert.equal(ctx.EM.gates[0].name, "New");
  assert.equal(ctx.EM.gates[0].held, true);
  await ctx.undoRun();
  assert.equal(srv.state.gates["extra/gate_01"].can_be_used, true);
  assert.equal(wallOf(srv.state.gates["extra/gate_01"]).style, "enemy_barrier_06");

  const fresh = JSON.parse(ctx.gedNewText("the path", "KokiriForest", "KokiriForest_Child", [0, 0, 0], [4, 0, 0], [2, 0, 3], { center: [2, -1, 13], half: [10, 10], height: 8, yaw: 0, radius: 10 }));
  assert.deepEqual(schemaFaults(fresh), []);
  assert.equal(fresh.targets[0].style, "enemy_barrier_08");
  assert.deepEqual(fresh.targets[0].spot, [2, 0, 3]);
  assert.equal(fresh.can_be_used, false);
  assert.equal(fresh.can_be_swapped, false);
  assert.ok(!("barrier" in fresh) && !("is_gate" in fresh) && !("guards_can_be_swapped" in fresh));
  assert.equal(ctx.gedRow("extra/gate_02", fresh).held, true);
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.gedRow("extra/gate_02", fresh).zone)), fresh.can_have.enemies.zone);
});

const ZR = { name: "ZR Open Grotto Chest", room: null, hash: "7aa8000000000001", pos: [10, 0, 20], twin: "ZoraRiver_Adult", ok: true, code: null, why: null };
const ZR_SHUT = { name: "ZR Hidden Chest", room: 2, hash: "7aa8000000000002", pos: [0, 0, 0], twin: null, ok: false, code: "invisible", why: "invisible (refusal 2): the chest is invisible" };
const ZR_ONE = { name: "ZR Lone Chest", room: null, hash: "7aa8000000000003", pos: [-5, 0, 5], twin: null, ok: true, code: null, why: null };
const ZR_S = { map: { name: "ZoraRiver_Child" }, maps: [{ name: "ZoraRiver_Child", age: "child" }], look: { boxes: false } };
const settle = async () => { for (let i = 0; i < 40; i++) await new Promise(r => setTimeout(r, 0)); };
const texts = node => node.textContent;

async function openPicker(init) {
  const srv = makeServer({ chests: [ZR, ZR_SHUT, ZR_ONE], ...(init || {}) });
  const ctx = loadApp(srv.fetch, { S: JSON.parse(JSON.stringify(ZR_S)) });
  seedGateState(ctx, srv, "ZoraRiver_Child");
  ctx.emShow();
  ctx.emInfo();
  const go = ctx.$("ged-chest-go");
  assert.ok(go, "a + Chest gate button stands beside + Wall gate");
  assert.equal(go.textContent, "+ Chest gate");
  assert.equal(go.disabled, false);
  go.dispatchEvent({ type: "click" });
  await settle();
  return { srv, ctx };
}

test("14. New chest gate lists the map's chests with room and greys out the ones the build refuses with its reason", async () => {
  const { srv, ctx } = await openPicker();
  assert.ok(srv.state.calls.some(c => c.url === "/api/gates/chests?map=ZoraRiver_Child"));
  const rows = ctx.$("ged-chest-list").querySelectorAll(".ged-chest");
  assert.equal(rows.length, 3);
  assert.match(texts(rows[0]), /ZR Open Grotto Chest/);
  assert.match(texts(rows[0]), /Also stands on ZoraRiver_Adult/);
  assert.equal(rows[0].querySelectorAll(".ged-chest-pick").length, 1);
  assert.match(rows[1].className, /\boff\b/);
  assert.equal(rows[1].style.opacity, "0.5");
  assert.match(texts(rows[1]), /ZR Hidden Chest \(room 2\)/);
  assert.equal(rows[1].querySelectorAll(".ged-chest-why")[0].textContent, "Can't take a gate: invisible (refusal 2): the chest is invisible");
  assert.equal(rows[1].querySelectorAll(".ged-chest-pick").length, 0, "a refused chest has no pick button");
  assert.equal(ctx.$("ged-chest-go").textContent, "Close chest picker");
  ctx.$("ged-chest-go").dispatchEvent({ type: "click" });
  assert.equal(ctx.GED.cp, null);
  assert.equal(ctx.$("ged-chest-list").querySelectorAll(".ged-chest").length, 0);
});

test("15. picking a chest in both ages asks first, then makes both held gates, lists the chest gate with a badge and frames it", async () => {
  const { srv, ctx } = await openPicker();
  const first = ctx.$("ged-chest-list").querySelectorAll(".ged-chest")[0];
  first.querySelectorAll(".ged-chest-pick")[0].dispatchEvent({ type: "click" });
  assert.equal(srv.state.calls.filter(c => c.url === "/api/gates/chest").length, 0, "nothing is saved before the twin prompt is answered");
  assert.match(ctx.$("ged-chest-ask").textContent, /also stands on ZoraRiver_Adult\. The build needs a gate on both maps/);
  ctx.$("ged-chest-both").dispatchEvent({ type: "click" });
  await settle();
  const sent = srv.state.calls.filter(c => c.url === "/api/gates/chest").map(c => c.body);
  assert.equal(sent.length, 1);
  assert.deepEqual({ ...sent[0], version: "", placements_version: "" }, { op: "add", map: "ZoraRiver_Child", location: "ZR Open Grotto Chest", twin: true, version: "", placements_version: "" });
  assert.ok(sent[0].version && sent[0].placements_version);
  const child = srv.state.gates["extra/gate_01"], adult = srv.state.gates["extra/gate_02"];
  assert.equal(chestOf(child).map, "ZoraRiver_Child");
  assert.equal(chestOf(adult).map, "ZoraRiver_Adult");
  assert.equal(child.challenge, adult.challenge);
  assert.deepEqual(child.opens.locations, ["ZR Open Grotto Chest"]);
  assert.deepEqual(child.locks, []);
  assert.equal(child.can_be_used, false);
  assert.deepEqual(child.can_have.enemies.zone.center, [10, 0, 20]);
  assert.ok(ctx.GED.recs["extra/gate_01"] && ctx.GED.recs["extra/gate_02"]);
  assert.deepEqual(ctx.EM.gates.map(g => g.id), ["extra/gate_01"], "only this map's gate is listed");
  assert.equal(ctx.EM.gsel, "extra/gate_01");
  assert.deepEqual(Array.from(ctx.S.t), [10, 0, 20], "the camera is on the chest");
  assert.equal(ctx.GED.cp, null);
  assert.match(ctx.GED.msg, /added chest gate gate_01 on ZoraRiver_Child and gate_02 on ZoraRiver_Adult, each with one Enemy_Lizalfos\. It starts held/);
  ctx.emInfo();
  const item = ctx.$("ged-list").querySelectorAll(".ged-item")[0];
  assert.ok(item.querySelectorAll(".ged-chest-pill").length === 1 && /Held/.test(texts(item)));
  assert.match(ctx.$("ged-chest-head").textContent, /Chest ZR Open Grotto Chest/);
  assert.match(ctx.$("ged-chest-where").textContent, /Shares zr_open_grotto_chest with the other age's gate/);
  assert.equal(ctx.$("ged-held").checked, false, "newly created held chest gate starts with Can be used unchecked");
  assert.equal(ctx.$("ged-shut-in"), null, "shut in is a wall gate's field");
  assert.ok(ctx.$("ged-zone-h") && ctx.$("ged-mg"));
  assert.match(ctx.$("ged-zone-note").textContent, /no wall for the zone to cross/);
  assert.equal(srv.state.calls.filter(c => c.url.startsWith("/api/gates/zone-check")).length, 0);
  ctx.S.t = [0, 0, 0];
  item.dispatchEvent({ type: "click" });
  assert.deepEqual(Array.from(ctx.S.t), [10, 0, 20], "selecting a chest gate frames its chest");
});

test("16. a chest with no twin is gated at once, and a save the build refuses shows the build's reason", async () => {
  const refuse = "not saved, the build would refuse it: enemy data: data/gates.json extra/gate_01: refused other_room (refusal 5): a guard stands in another dungeon room than the chest";
  const { srv, ctx } = await openPicker({ failChest: b => (b.op === "add" && b.location === "ZR Lone Chest" ? { status: 400, error: refuse } : null) });
  ctx.$("ged-chest-list").querySelectorAll(".ged-chest")[2].querySelectorAll(".ged-chest-pick")[0].dispatchEvent({ type: "click" });
  await settle();
  assert.equal(srv.state.calls.filter(c => c.url === "/api/gates/chest").length, 1, "no twin prompt for a one-map chest");
  assert.equal(srv.state.calls.find(c => c.url === "/api/gates/chest").body.twin, false);
  assert.equal(ctx.$("ged-chest-msg").textContent, `Not saved: ${refuse}`);
  assert.deepEqual(Object.keys(srv.state.gates), []);
  srv.state.failChest = null;
  ctx.$("ged-chest-list").querySelectorAll(".ged-chest")[2].querySelectorAll(".ged-chest-pick")[0].dispatchEvent({ type: "click" });
  await settle();
  assert.deepEqual(Object.keys(srv.state.gates), ["extra/gate_01"]);
  assert.equal(srv.state.gates["extra/gate_01"].challenge, null);
});

test("17. Delete chest gate removes it, its other age's gate and their guards in one save", async () => {
  const { srv, ctx } = await openPicker();
  ctx.$("ged-chest-list").querySelectorAll(".ged-chest")[0].querySelectorAll(".ged-chest-pick")[0].dispatchEvent({ type: "click" });
  ctx.$("ged-chest-both").dispatchEvent({ type: "click" });
  await settle();
  ctx.emInfo();
  const del = ctx.$("ged-del");
  assert.equal(del.textContent, "Delete chest gate");
  del.dispatchEvent({ type: "click" });
  assert.equal(del.textContent, "Confirm delete? (permanent)", "first click arms confirmation");
  assert.equal(Object.keys(srv.state.gates).length, 2, "first click does not delete");
  del.dispatchEvent({ type: "click" });
  await settle();
  const sent = srv.state.calls.filter(c => c.url === "/api/gates/chest").map(c => c.body);
  assert.equal(sent[1].op, "delete");
  assert.equal(sent[1].id, "extra/gate_01");
  assert.deepEqual(Object.keys(srv.state.gates), []);
  assert.equal(srv.state.placements.length, 0);
  assert.deepEqual(ctx.EM.gates, []);
  assert.equal(ctx.GED.recs["extra/gate_02"], undefined);
  assert.match(ctx.GED.msg, /deleted chest gate gate_01 and gate_02 and 2 guards made with it/);
});

test("18. feat: Set Camera Trigger/Unlock saves viewport POV, clicking camera jumps to POV, Playtest defaults to far side of trigger, and chest picker clears on map change", async () => {
  const row = {
    source: "extra", setting: "enemy_gates", map: "KokiriForest", room: null, module: null, timed: false,
    opens: { locations: [], exits: ["KF Outside Deku Tree -> Deku Tree Lobby"], entries: [] },
    watches: [], targets: [{ kind: "wall", style: "enemy_barrier_08", name: "Path", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], sink: 0, radius: 10, loose: [], scale: 1, closed_forest_only: false }],
    locks: [], can_have: { enemies: { guard_kind: null, more_kind: null, zone: { center: [2, 0, 6], half: [2, 2], height: 8, yaw: 0 } } },
    can_be_swapped: true, cannot_be_swapped_reason: null, challenge: null, special: null, can_be_used: true, cannot_be_used_reason: null,
  };
  const srv = makeServer({ gates: { "extra/gate_01": row } });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();
  assert.equal(ctx.$("ged-shut-in"), null, "shut_in checkbox is removed");
  ctx.S.mode = "fly";
  ctx.S.t = [10, 5, 12];
  ctx.S.yaw = 0.75;
  ctx.S.pitch = -0.25;
  ctx.eye = () => ctx.S.t;
  ctx.$("ged-cam-trigger").click();
  await settle();
  const savedCam = srv.state.gates["extra/gate_01"].cameras.trigger;
  assert.deepEqual(savedCam, { pos: [10, 5, 12], yaw: 0.75, pitch: -0.25 });
  ctx.S.t = [0, 0, 0]; ctx.S.yaw = 0; ctx.S.pitch = 0;
  ctx.gedJumpToCamera(savedCam, "trigger");
  assert.deepEqual(ctx.S.t, [10, 5, 12]);
  assert.equal(ctx.S.yaw, 0.75);
  assert.equal(ctx.S.pitch, -0.25);
  const autoPt = ctx.gedAutoPlaytest(ctx.EM.gates[0]);
  assert.ok(autoPt.pos[2] > 6, `auto playtest spawns on far side of trigger (z > 6), got z=${autoPt.pos[2]}`);
  ctx.GED.cp = { map: "KokiriForest_Child", rows: [], ask: "", msg: "" };
  await ctx.gedLoadMap("LostWood_Child");
  assert.equal(ctx.GED.cp, null, "chest picker clears when changing maps");
});

test("19. right-click context menu is target-aware (ground, enemy, gate) and ignores right-drag", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Forest Gate",
          map: "KokiriForest_Child",
          walls: [[[4, 0, 0], [8, 0, 0]]],
          held: true,
          spot: [6, 0, 2],
          zone: { center: [6, 0, 4], half: [2, 2], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gshow = true;

  const gl = ctx._dom.gl;
  gl.dispatchEvent({ type: "pointerdown", button: 2, clientX: 50, clientY: 50 });
  gl.dispatchEvent({ type: "pointerup", button: 2, clientX: 80, clientY: 50 });
  assert.equal(ctx.$("em-ctx"), null, "right-drag pan does not open menu");

  const enemyPt = ctx._project([0, 0, 0]);
  gl.dispatchEvent({ type: "pointerdown", button: 2, clientX: enemyPt[0], clientY: enemyPt[1] });
  gl.dispatchEvent({ type: "pointerup", button: 2, clientX: enemyPt[0], clientY: enemyPt[1] });
  let menu = ctx.$("em-ctx");
  assert.ok(menu);
  assert.match(menu.textContent, /Enemy_Keese/);
  assert.match(menu.textContent, /Aim at cursor/);
  assert.match(menu.textContent, /Duplicate/);

  const gatePt = ctx._project([6, 4, 4]);
  gl.dispatchEvent({ type: "pointerdown", button: 2, clientX: gatePt[0], clientY: gatePt[1] });
  gl.dispatchEvent({ type: "pointerup", button: 2, clientX: gatePt[0], clientY: gatePt[1] });
  menu = ctx.$("em-ctx");
  assert.ok(menu);
  assert.match(menu.textContent, /Gate gate_01/);
  assert.match(menu.textContent, /Add wall/);

  gl.dispatchEvent({ type: "pointerdown", button: 2, clientX: 20, clientY: 20 });
  gl.dispatchEvent({ type: "pointerup", button: 2, clientX: 20, clientY: 20 });
  menu = ctx.$("em-ctx");
  assert.ok(menu);
  assert.match(menu.textContent, /New wall gate here/);
  assert.match(menu.textContent, /Copy coordinates/);

  ctx._dom.document.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.$("em-ctx"), null);
});

test("20. collapsible Placement and Gates sections auto-expand based on selection", () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Forest Gate",
          map: "KokiriForest_Child",
          walls: [[[4, 0, 0], [8, 0, 0]]],
          held: true,
          spot: [6, 0, 2],
          zone: { center: [6, 0, 4], half: [2, 2], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const emPanel = ctx.$("em-panel");
  const sp = ctx.el("details", { id: "em-sec-place", open: false });
  const sg = ctx.el("details", { id: "em-sec-gates", open: false });
  const gatesSlot = ctx.el("div", { id: "em-gates" });
  sg.append(gatesSlot);
  emPanel.append(sp, sg);

  ctx.MV.picked = new Set(["p1"]);
  ctx.MV.map = "KokiriForest_Child";
  ctx.EM.gsel = "";
  ctx.emInfo();
  assert.equal(sp.open, true);
  assert.equal(sg.open, false);

  ctx.MV.picked = new Set();
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();
  assert.equal(sg.open, true);
  assert.equal(gatesSlot.parentNode, sg);
});

test("21. moving/deleting enemies rebuilds enemy outline boxes and drawGates connects wall to trigger zone", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Forest Gate",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: false,
          spot: [2, 0, 2],
          zone: { center: [2, 0, 6], half: [2, 2], height: 8, yaw: 0 },
        },
      },
    },
  });
  let rebuilds = 0;
  const ctx = loadApp(srv.fetch, { rebuild: () => { rebuilds++; } });
  seedGateState(ctx, srv);
  ctx.S.look.boxes = true;
  ctx.MV.picked = new Set(["p1"]);
  ctx.MV.map = "KokiriForest_Child";

  ctx.MV.drag = { kind: "move", g0: [0, 0, 0], orig: new Map([["p1", { pos: [0, 0, 0], rot: 0, raw: 0 }]]), ref: ctx.EM.rows[0], moved: false };
  ctx.MV.mouse = [410, 310];
  ctx.mvApplyDrag();
  assert.ok(rebuilds >= 1, "dragging an enemy rebuilds outline boxes");
  ctx.MV.drag = null;

  const beforeDel = rebuilds;
  await ctx.mvDelete();
  assert.ok(rebuilds > beforeDel, "deleting an enemy rebuilds outline boxes");

  const dashes = [];
  let lines = 0;
  const fakeG = {
    setLineDash(d) { dashes.push(d.slice()); },
    beginPath() {},
    moveTo() {},
    lineTo() { lines++; },
    closePath() {},
    fill() {},
    stroke() {},
    strokeText() {},
    fillText() {},
  };
  ctx.drawGates(ctx.frame(), fakeG);
  assert.ok(dashes.some(d => d.length === 2 && d[0] === 6 && d[1] === 5), "drawGates uses subtle [6, 5] dash for wall-to-zone connector");
  assert.ok(lines > 0);
  const sp = ctx.emWallSpan([[10, 5, 0], [11.5, 2, 0]]);
  assert.equal(sp.n, 1, "1.5m drag gives 1 panel");
  assert.deepEqual(Array.from(sp.e0), [10, 5, 0], "panel near edge locks to w[0] and w[0].y");
  assert.deepEqual(Array.from(sp.e1), [14, 5, 0], "panel far edge extends 4m from w[0] along w[0]->w[1]");
  assert.deepEqual(Array.from(sp.mid), [12, 5, 0], "wall midpoint sits at center of placed n*4m panels");
});

test("22. feat: unattached vanilla enemies can be attached and detached watch-only while enemies watched by another gate are blocked", async () => {
  const srv = makeServer({
    placements: [
      { id: "v_free", kind: "Enemy_Dekubaba", origin: "vanilla", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "v_taken_vanilla", kind: "Enemy_Keese", origin: "vanilla", pos: [2, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "v_taken_custom", kind: "Enemy_Stalfos", origin: "vanilla", pos: [4, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -4], [4, 0, -4]]], held: false },
      },
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [{ placement: "v_taken_custom", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Gate 2", map: "KokiriForest_Child", walls: [[[4, 0, -4], [8, 0, -4]]], held: false },
      },
      "KokiriForest/room_0": {
        map: "KokiriForest",
        watches: [{ placement: "v_taken_vanilla", reads: ["Dead", "Logic_Alive"], counted: true }],
        targets: [],
        locks: [],
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const vFree = ctx.EM.rows.find(r => r.id === "v_free");
  const vVanilla = ctx.EM.rows.find(r => r.id === "v_taken_vanilla");
  const vCustom = ctx.EM.rows.find(r => r.id === "v_taken_custom");
  const gate01 = ctx.EM.gates.find(g => g.id === "extra/gate_01");

  assert.equal(ctx.gedCanGuard(vFree, "extra/gate_01"), true);
  assert.equal(ctx.gedCanGuard(vVanilla, "extra/gate_01"), false);
  assert.equal(ctx.gedCanGuard(vCustom, "extra/gate_01"), false);
  assert.equal(ctx.gedCanGuard(vCustom, "extra/gate_02"), true);

  ctx.GED.mg = "extra/gate_01";
  await ctx.gedGuardToggle(gate01, vFree);
  assert.deepEqual(srv.state.gates["extra/gate_01"].watches.map(w => w.placement), ["v_free"]);
  assert.equal(srv.state.calls.some(c => c.url.startsWith("/api/placements/edit")), false);
  assert.equal(srv.state.calls.some(c => c.url.startsWith("/api/placements?")), false);
  assert.deepEqual(Array.from(ctx.emGuards(gate01), r => r.id), ["v_free"]);

  await ctx.gedGuardToggle(gate01, vVanilla);
  assert.match(ctx.GED.msg, /already watched by KokiriForest\/room_0/);
  assert.deepEqual(srv.state.gates["extra/gate_01"].watches.map(w => w.placement), ["v_free"]);

  await ctx.undoRun();
  assert.deepEqual(srv.state.gates["extra/gate_01"].watches, []);

  ctx.EM.gsel = "extra/gate_01";
  const ptFree = ctx._project(vFree.pos);
  ctx.emCtxOpen(ptFree[0], ptFree[1], ptFree[0], ptFree[1]);
  const attachBtn = ctx.$("em-ctx").children.find(b => b.textContent === "Attach to gate_01");
  assert.ok(attachBtn && !attachBtn.disabled, "unattached vanilla enemy has enabled Attach to gate_01");
  attachBtn.click();
  await new Promise(r => setTimeout(r, 0));
  assert.deepEqual(srv.state.gates["extra/gate_01"].watches.map(w => w.placement), ["v_free"]);

  ctx.emCtxOpen(ptFree[0], ptFree[1], ptFree[0], ptFree[1]);
  const detachBtn = ctx.$("em-ctx").children.find(b => b.textContent === "Detach from gate_01");
  assert.ok(detachBtn && !detachBtn.disabled, "attached vanilla enemy has enabled Detach from gate_01");

  const ptTaken = ctx._project(vVanilla.pos);
  ctx.emCtxOpen(ptTaken[0], ptTaken[1], ptTaken[0], ptTaken[1]);
  const blockedAttach = ctx.$("em-ctx").children.find(b => b.textContent.startsWith("Attach to "));
  assert.equal(blockedAttach, undefined, "vanilla enemy already watched by a vanilla gate is not offered Attach");
});

test("23. feat: Ctrl+C / Ctrl+V copies and pastes selected enemies and Backspace deletes them", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Stalfos", origin: "hand", pos: [1, 0, 2], rot_y: 0.5, age: "child", room: 0 },
    ],
    gates: {},
  });
  let seq = 2;
  const wrappedFetch = async (url, init) => {
    if (url === "/api/enemies/place") {
      const b = JSON.parse(init.body);
      const rec = { id: `p${seq++}`, kind: b.kind, origin: "hand", pos: b.pos, rot_y: b.rot_y || 0, age: "child", room: 0, _rev: `rev-p${seq}` };
      srv.state.placements.push(rec);
      return { ok: true, status: 200, json: async () => ({ record: rec, rev: rec._rev }) };
    }
    return srv.fetch(url, init);
  };
  const ctx = loadApp(wrappedFetch);
  seedGateState(ctx, srv);
  ctx.MV.map = "KokiriForest_Child";
  ctx.MV.picked = new Set(["p1"]);

  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "c" });
  assert.equal(ctx.MV.clip.length, 1);
  assert.equal(ctx.MV.clip[0].kind, "Enemy_Stalfos");

  ctx._dom.windowObj.dispatchEvent({ type: "keydown", ctrlKey: true, key: "v" });
  await new Promise(r => setTimeout(r, 20));
  assert.equal(ctx.EM.baseRows.length, 2, "Ctrl+V pastes a copy of the selected enemy");

  const pasted = ctx.EM.baseRows.find(r => r.id !== "p1");
  ctx.MV.picked = new Set([pasted.id]);
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Backspace" });
  await new Promise(r => setTimeout(r, 20));
  assert.equal(ctx.EM.baseRows.length, 1, "Backspace deletes the selected enemy");
});

test("24. feat: Try in game button with Child/Adult dropdown posts /api/gates/try and updates status", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_09": {
        map: "LostWood",
        watches: [],
        wall: {
          name: "Lost Woods small room",
          map: "LostWood_Child",
          walls: [[[-4.5, 100, 2], [-4.5, 100, -2]]],
          held: false,
          spot: [0.3, 100, -4.3],
          zone: { center: [0.4, 98.9, 1.0], half: [4.8, 0.5], height: 8, yaw: 0 },
        },
      },
    },
  });
  let tryBody = null;
  const wrappedFetch = async (url, init) => {
    if (url === "/api/gates/try" && init && init.method === "POST") {
      tryBody = JSON.parse(init.body);
      return { ok: true, status: 200, json: async () => ({ state: "open", text: "Launched Longshot on LostWood_Adult (adult).", busy: false }) };
    }
    return srv.fetch(url, init);
  };
  const ctx = loadApp(wrappedFetch);
  seedGateState(ctx, srv, "LostWood_Child");
  ctx.S.map = { name: "LostWood_Child" };
  ctx.EM.gsel = "extra/gate_09";
  ctx.gedRefresh();

  const ageSel = ctx.$("ged-try-age");
  assert.equal(ageSel.value, "child", "defaults to child on *_Child map");
  ageSel.value = "adult";
  ageSel.dispatchEvent({ type: "change" });

  ctx.$("ged-try-btn").click();
  await new Promise(r => setTimeout(r, 20));
  assert.ok(tryBody, "POST /api/gates/try was sent");
  assert.equal(tryBody.map, "LostWood_Child");
  assert.equal(tryBody.age, "adult");
  assert.equal(tryBody.gate_id, "extra/gate_09");
  assert.equal(tryBody.pos.length, 3);
  assert.match(ctx.GED.tryMsg, /Launched Longshot/);
});

test("25. bug: right-click ground -> New wall gate here initializes GED.nw with map and pts and creates gate cleanly", async () => {
  const srv = makeServer({ placements: [], gates: {} });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.emShow();

  const gl = ctx._dom.gl;
  const p1 = ctx._project([0, 0, 0]);
  gl.dispatchEvent({ type: "pointerdown", button: 2, clientX: p1[0], clientY: p1[1] });
  gl.dispatchEvent({ type: "pointerup", button: 2, clientX: p1[0], clientY: p1[1] });
  const menu = ctx.$("em-ctx");
  assert.ok(menu);
  const newBtn = menu.children.find(b => b.textContent === "New wall gate here");
  assert.ok(newBtn && !newBtn.disabled);
  newBtn.click();

  assert.ok(ctx.GED.nw, "GED.nw initialized");
  assert.equal(ctx.GED.nw.map, "KokiriForest_Child");
  assert.equal(ctx.GED.nw.name, "new gate");
  assert.equal(ctx.GED.nw.pts.length, 1);

  const p2 = ctx._project([4, 0, 0]);
  gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: p2[0], clientY: p2[1] });
  gl.dispatchEvent({ type: "pointerup", button: 0, clientX: p2[0], clientY: p2[1] });
  assert.ok(ctx.GED.nw, "second click does not abort with 'the map changed'");
  assert.equal(ctx.GED.nw.pts.length, 2);

  const spot = ctx._project([2, 0, 3]);
  gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: spot[0], clientY: spot[1] });
  gl.dispatchEvent({ type: "pointerup", button: 0, clientX: spot[0], clientY: spot[1] });
  await settle();
  assert.equal(ctx.GED.nw, null);
  assert.ok(srv.state.gates["extra/gate_01"], "wall gate was created via /api/gates/edit");
});

test("26. bug: chest gate Can be used checkbox reflects can_be_used (c.held) and toggles cleanly", async () => {
  const { srv, ctx } = await openPicker();
  ctx.$("ged-chest-list").querySelectorAll(".ged-chest")[2].querySelectorAll(".ged-chest-pick")[0].dispatchEvent({ type: "click" });
  await settle();
  ctx.emInfo();
  const cb = ctx.$("ged-held");
  assert.equal(cb.checked, false, "held chest gate (can_be_used: false) shows unchecked");

  cb.checked = true;
  cb.dispatchEvent({ type: "change" });
  await settle();
  assert.equal(srv.state.gates["extra/gate_01"].can_be_used, true);
  assert.equal(ctx.$("ged-held").checked, true);
});

test("27. bug: right-click enemy targets previously selected custom gate and gate context menu offers Try in game", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[4, 0, 0], [6, 0, 0]]], held: true, zone: { center: [5, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 2", map: "KokiriForest_Child", walls: [[[-6, 0, 0], [-4, 0, 0]]], held: true, zone: { center: [-5, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
    },
  });
  let tryBody = null;
  const wrappedFetch = async (url, init) => {
    if (url === "/api/gates/try" && init && init.method === "POST") {
      tryBody = JSON.parse(init.body);
      return { ok: true, status: 200, json: async () => ({ busy: false, text: "Launched." }) };
    }
    return srv.fetch(url, init);
  };
  const ctx = loadApp(wrappedFetch);
  seedGateState(ctx, srv);
  ctx.EM.gshow = true;
  ctx.EM.gsel = "extra/gate_02";

  const enemyPt = ctx._project([0, 0, 0]);
  ctx.emCtxOpen(enemyPt[0], enemyPt[1], enemyPt[0], enemyPt[1]);
  let menu = ctx.$("em-ctx");
  assert.ok(menu.children.some(b => b.textContent === "Attach to gate_02"), "targets previously selected gate_02 instead of gate_01");

  const gatePt = ctx._project([-5, 4, 2]);
  ctx.emCtxOpen(gatePt[0], gatePt[1], gatePt[0], gatePt[1]);
  menu = ctx.$("em-ctx");
  const tryBtn = menu.children.find(b => b.textContent.startsWith("Try in game"));
  assert.ok(tryBtn, "gate context menu includes Try in game");
  tryBtn.click();
  await settle();
  assert.ok(tryBody);
  assert.equal(tryBody.gate_id, "extra/gate_02");
});

test("28. bug: openMapGate focuses camera on selected gate", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate Two", map: "KokiriForest_Child", walls: [[[6, 0, 0], [8, 0, 0]]], held: true },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  await ctx._dom.windowObj.openMapGate("KokiriForest_Child", "extra/gate_02");
  assert.deepEqual(Array.from(ctx.S.t), [8, 2, 0], "camera target S.t focused on gate anchor (center of 1x4m panel starting at x=6)");
});

test("29. feat: two-click confirmation for Delete gate in panel and context menu with blur and Esc disarm", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[4, 0, 0], [8, 0, 0]]], held: true, zone: { center: [6, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const del = ctx.$("ged-del");
  assert.equal(del.textContent, "Delete gate");
  del.click();
  assert.equal(del.textContent, "Confirm delete?");
  assert.ok(srv.state.gates["extra/gate_01"], "first click does not delete");

  del.dispatchEvent({ type: "blur" });
  assert.equal(del.textContent, "Delete gate", "blur disarms delete");
  assert.equal(ctx.GED.delArm, "");

  del.click();
  assert.equal(ctx.GED.delArm, "extra/gate_01");
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.GED.delArm, "", "Escape disarms delete");
  assert.equal(ctx.EM.gsel, "extra/gate_01", "Escape only disarms delete, keeping selection");

  const gatePt = ctx._project([6, 4, 2]);
  ctx.emCtxOpen(gatePt[0], gatePt[1], gatePt[0], gatePt[1]);
  const ctxDel = ctx.$("em-ctx").children.find(b => b.textContent === "Delete gate");
  assert.ok(ctxDel);
  ctxDel.click();
  assert.equal(ctxDel.textContent, "Confirm delete?");
  assert.ok(ctx.$("em-ctx"), "first click keeps context menu open");
  assert.ok(srv.state.gates["extra/gate_01"]);
  ctxDel.click();
  await settle();
  assert.equal(ctx.$("em-ctx"), null);
  assert.equal(srv.state.gates["extra/gate_01"], undefined, "second click deletes gate");
});

test("30. bug: Escape and pointercancel restore wall and zone drags and Escape cancels only topmost layer", () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: false, zone: { center: [2, 0, 4], half: [2, 2], height: 8, yaw: 0 } },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  const gt = ctx.EM.gates[0];

  ctx.GED.drag = { id: "extra/gate_01", wi: 0, end: 1, from: [[[0, 0, 0], [4, 0, 0]]], moved: true };
  gt.walls[0][1] = [9, 0, 9];
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.GED.drag, null);
  assert.deepEqual(Array.from(gt.walls[0][1]), [4, 0, 0], "Escape restores wall drag");

  ctx.GED.drag = { id: "extra/gate_01", wi: 0, end: 1, from: [[[0, 0, 0], [4, 0, 0]]], moved: true };
  gt.walls[0][1] = [7, 0, 7];
  ctx._dom.gl.dispatchEvent({ type: "pointercancel" });
  assert.equal(ctx.GED.drag, null);
  assert.deepEqual(Array.from(gt.walls[0][1]), [4, 0, 0], "pointercancel restores wall drag");

  ctx.GED.mg = "extra/gate_01";
  const gatePt = ctx._project([2, 4, 4]);
  ctx.emCtxOpen(gatePt[0], gatePt[1], gatePt[0], gatePt[1]);
  assert.ok(ctx.$("em-ctx"));
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.$("em-ctx"), null, "1st Escape closes context menu");
  assert.equal(ctx.GED.mg, "extra/gate_01", "1st Escape preserves Manage Guards");
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.GED.mg, "", "2nd Escape exits Manage Guards");
  assert.equal(ctx.EM.gsel, "extra/gate_01", "2nd Escape preserves gate selection");
  ctx._dom.windowObj.dispatchEvent({ type: "keydown", key: "Escape" });
  assert.equal(ctx.EM.gsel, "", "3rd Escape clears gate selection");
});

test("31. feat: above-the-fold Gate Inspector collapses Placement, uses compact + Wall/+ Chest bar, shows ! Zone pill/banner and routes messages to #toast", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Warn Gate", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: true, zone: { center: [2, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  const emPanel = ctx.$("em-panel");
  const sp = ctx.el("details", { id: "em-sec-place", open: true });
  const sg = ctx.el("details", { id: "em-sec-gates", open: false });
  const gatesSlot = ctx.el("div", { id: "em-gates" });
  sg.append(gatesSlot);
  emPanel.append(sp, sg);

  ctx.EM.gates[0].zone_warnings = ["zone crosses the wall"];
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  assert.equal(sp.open, false, "Placement auto-collapses when a gate is selected");
  assert.equal(sg.open, true, "Gates auto-expands when a gate is selected");
  assert.doesNotMatch(ctx.$("em-info").textContent, /Gate gate_01/, "Placement does not duplicate gate summary");

  const wrap = ctx.$("ged-wrap");
  const newIdx = wrap.children.indexOf(ctx.$("ged-new"));
  const listIdx = wrap.children.indexOf(ctx.$("ged-list"));
  assert.ok(newIdx >= 0 && newIdx < listIdx, "compact + Wall/+ Chest bar sits above #ged-list");
  assert.equal(ctx.$("ged-new-drawer").style.display, "none", "drawer is collapsed by default");
  ctx.$("ged-wall-toggle").click();
  assert.equal(ctx.$("ged-new-drawer").style.display, "", "clicking + Wall gate expands drawer inline");

  const pills = ctx.$("ged-list").querySelectorAll(".ged-zone-pill");
  assert.equal(pills.length, 1);
  assert.equal(pills[0].textContent, "! Zone");
  const banner = ctx.$("ged-zone-banner");
  assert.ok(banner && banner.style.display === "");
  assert.match(banner.textContent, /zone crosses the wall/);

  await ctx.gedRun("extra/gate_01", { name: "Renamed" }, "renamed gate to Renamed");
  assert.equal(ctx.$("toast").style.display, "block");
  assert.match(ctx.$("toast").textContent, /Saved: renamed gate to Renamed/);

  ctx.MV.picked = new Set(["p1"]);
  ctx.MV.map = "KokiriForest_Child";
  ctx.EM.gsel = "";
  ctx.emInfo();
  assert.equal(sp.open, true, "Placement auto-expands when an enemy is selected");
});

test("32. feat: on-canvas HUD banner, dynamic cursor, rubber-band preview, Shift-snap 15° yaw, drag readouts, and locked grey ring in Manage Guards", () => {
  const srv = makeServer({
    placements: [
      { id: "p_free", kind: "Enemy_Keese", origin: "hand", pos: [0, 0, 0], rot_y: 0, age: "child", room: 0 },
      { id: "p_other", kind: "Enemy_Stalfos", origin: "hand", gate: "extra/gate_02", pos: [3, 0, 0], rot_y: 0, age: "child", room: 0 },
    ],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, -4], [4, 0, -4]]], held: false, zone: { center: [2, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
      "extra/gate_02": {
        map: "KokiriForest",
        watches: [{ placement: "p_other", reads: ["Dead", "Logic_Alive"], counted: true }],
        wall: { name: "Gate 2", map: "KokiriForest_Child", walls: [[[6, 0, -4], [8, 0, -4]]], held: false },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const hud = ctx.$("ged-hud");
  assert.equal(hud.style.display, "none", "HUD hidden when idle");

  ctx.GED.mg = "extra/gate_01";
  ctx.gedHudShow();
  assert.equal(hud.className, "open");
  assert.match(hud.textContent, /Manage guards/);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: 100, clientY: 100 });
  assert.equal(ctx._dom.gl.style.cursor, "pointer", "pointer cursor in Manage Guards");

  const strokes = [];
  const texts = [];
  const dashes = [];
  const fakeG = {
    strokeStyle: "",
    fillStyle: "",
    lineWidth: 1,
    font: "",
    textAlign: "",
    textBaseline: "",
    setLineDash(d) { dashes.push(d.slice()); },
    beginPath() {},
    closePath() {},
    moveTo() {},
    lineTo() {},
    rect() {},
    arc() {},
    stroke() { strokes.push(this.strokeStyle); },
    fill() {},
    strokeText() {},
    fillText(t) { texts.push(t); },
  };
  ctx.gedMgDraw(ctx.frame(), fakeG);
  assert.ok(strokes.includes("#8a8f99"), "locked enemy watched by another gate gets grey ring in Manage Guards");

  ctx.$("ged-hud-done").click();
  assert.equal(ctx.GED.mg, "", "Done (Esc) button exits Manage Guards");
  assert.equal(hud.style.display, "none");

  ctx.GED.add = { id: "extra/gate_01", p1: [0, 0, -4] };
  ctx.gedHudShow();
  assert.match(hud.textContent, /Add wall/);
  const curPt = ctx._project([4, 0, -4]);
  ctx._dom.gl.dispatchEvent({ type: "pointermove", clientX: curPt[0], clientY: curPt[1] });
  assert.equal(ctx._dom.gl.style.cursor, "crosshair", "crosshair cursor in Add wall");
  ctx.gedDraw(ctx.frame(), fakeG);
  assert.ok(dashes.some(d => d.length === 2 && d[0] === 6 && d[1] === 4), "dashed rubber-band line drawn in GED.add");
  assert.ok(texts.some(t => /4\.0m/.test(t)), "live length readout drawn on rubber-band");
  ctx.GED.add = null;

  const gt = ctx.EM.gates[0];
  const zFrom = JSON.parse(JSON.stringify(gt.zone));
  ctx.gedZoneDrag({ id: "extra/gate_01", zone: true, mode: "turn", from: zFrom }, [zFrom.center[0] + 2, 0, zFrom.center[2] + 5], true);
  const snappedDeg = Math.round(gt.zone.yaw * 180 / Math.PI);
  assert.equal(snappedDeg % 15, 0, `Shift-drag snaps yaw to 15° increment (got ${snappedDeg}°)`);
});

test("33. bug: Try in game styles failed/open/busy states via tryState, flushes dirty #ged-name before POST, handles y === 0 and snaps to ground, and appears on vanilla gates", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Old Name",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
          spot: [2, 0, 2],
          zone: { center: [2, 5, 2], half: [2, 2], height: 8, yaw: 0 },
        },
      },
      "KokiriForest/vanilla_01": {
        source: "vanilla",
        map: "KokiriForest",
        watches: [],
        targets: [],
      },
    },
  });
  let pollResp = { state: "failed", busy: false, text: "save_maker failed: bad map" };
  let tryOrder = [];
  const wrappedFetch = async (url, init) => {
    if (url.startsWith("/api/gates/edit")) tryOrder.push("edit");
    if (url === "/api/gates/try" && init && init.method === "POST") {
      tryOrder.push("try");
      return { ok: true, status: 200, json: async () => ({ state: "busy", busy: true, text: "Building..." }) };
    }
    if (url === "/api/gates/try") {
      return { ok: true, status: 200, json: async () => pollResp };
    }
    return srv.fetch(url, init);
  };
  const ctx = loadApp(wrappedFetch, {
    pickGround: (x, y) => {
      const dx = (x / 800 * 2 - 1) / 5;
      const dy = (1 - y / 600 * 2) / 5;
      return [dx * 50, 0, dy * 50];
    },
  });
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const sp = ctx.gedTrySpot(ctx.EM.gates.find(g => g.id === "extra/gate_01"));
  assert.equal(sp.pos[1], 0.5, "y === 0 from spot/ground gets +0.5 safe spawn lift instead of falling back to center[1] + 1");

  const nameInp = ctx.$("ged-name");
  nameInp.value = "Flushed Name";
  nameInp.dispatchEvent({ type: "input" });
  ctx.$("ged-try-btn").click();
  await settle();
  assert.deepEqual(tryOrder, ["edit", "try"], "flushes dirty #ged-name before POST /api/gates/try");
  assert.equal(wallOf(srv.state.gates["extra/gate_01"]).name, "Flushed Name");
  assert.equal(ctx.$("ged-try-msg").className, "soft", "busy state renders as .soft");

  await ctx.gedTryPoll();
  assert.equal(ctx.GED.tryState, "failed");
  assert.equal(ctx.$("ged-try-msg").className, "warn", "async backend error renders as .warn, not .soft");

  pollResp = { state: "open", busy: false, text: "Launched Longshot on KokiriForest_Child." };
  await ctx.gedTryPoll();
  assert.equal(ctx.GED.tryState, "open");
  assert.equal(ctx.$("ged-try-msg").className, "ok", "open state renders as .ok");

  ctx.EM.gsel = "KokiriForest/vanilla_01";
  ctx.emInfo();
  assert.ok(ctx.$("ged-try-btn"), "Try in game button appears on vanilla gates");
  assert.ok(ctx.$("ged-try-age"), "Child/Adult dropdown appears on vanilla gates");
});

test("34. feat: ? Help modal lists Shortcuts & Editing above Sources", () => {
  const srv = makeServer({ placements: [], gates: {} });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.$("em-help-btn").click();
  const box = ctx.$("em-help");
  assert.equal(box.hidden, false);
  const txt = box.textContent;
  const idxShort = txt.indexOf("Shortcuts & Editing");
  const idxSrc = txt.indexOf("Sources");
  assert.ok(idxShort >= 0 && idxSrc > idxShort, "Shortcuts & Editing appears above Sources");
  assert.match(txt, /Ctrl\+C/);
  assert.match(txt, /Ctrl\+Z/);
  assert.match(txt, /Delete/);
  assert.match(txt, /Edit guards/);
  assert.match(txt, /guard_kind/);
  assert.match(txt, /alt_spot/);
  assert.match(txt, /Try in game/);
});

test("35. feat: Undo button in #em-panel header shows count & top step label and undoMsg routes gate undos to #toast and #ged-msg", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Gate 1", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: true, zone: { center: [2, 0, 2], half: [2, 2], height: 8, yaw: 0 } },
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emShow();
  ctx.emInfo();

  const ubtn = ctx.$("em-undo-btn");
  assert.equal(ubtn.disabled, true);
  assert.equal(ubtn.textContent, "Undo");

  await ctx.gedRun("extra/gate_01", { name: "Gate One" }, "renamed gate to Gate One");
  assert.equal(ubtn.disabled, false);
  assert.equal(ubtn.textContent, "Undo (1)");
  assert.match(ubtn.title, /renamed gate to Gate One/);

  ubtn.click();
  await settle();
  assert.equal(ubtn.disabled, true);
  assert.equal(ubtn.textContent, "Undo");
  assert.equal(ctx.$("toast").style.display, "block");
  assert.match(ctx.$("toast").textContent, /Undone: renamed gate to Gate One/);
  assert.match(ctx.$("ged-msg").textContent, /Undone: renamed gate to Gate One/);
});

test("36. feat: gate list shows Custom/Vanilla badges, filter bar when mixed, Width/Depth zone inputs with undo, and dirty-aware Rename + Auto-saved badge", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: { name: "Custom Gate", map: "KokiriForest_Child", walls: [[[0, 0, 0], [4, 0, 0]]], held: true, zone: { center: [2, 0, 2], half: [2, 3], height: 8, yaw: 0 } },
      },
      "KokiriForest/vanilla_01": {
        source: "vanilla",
        map: "KokiriForest",
        watches: [],
        targets: [],
      },
    },
  });
  const ctx = loadApp(srv.fetch);
  seedGateState(ctx, srv);
  ctx.EM.gates[0].zone_warnings = ["zone crosses wall"];
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const list = ctx.$("ged-list");
  assert.equal(list.querySelectorAll(".ged-custom-pill").length, 1);
  assert.equal(list.querySelectorAll(".ged-vanilla-pill").length, 1);

  const fbar = ctx.$("ged-filter");
  assert.equal(fbar.style.display, "flex", "filter bar visible when both custom and vanilla gates exist");
  const filterBtns = fbar.children;
  filterBtns.find(b => b.dataset.filter === "custom").click();
  assert.equal(list.querySelectorAll(".ged-item").length, 1);
  filterBtns.find(b => b.dataset.filter === "vanilla").click();
  assert.equal(list.querySelectorAll(".ged-item").length, 1);
  filterBtns.find(b => b.dataset.filter === "warn").click();
  assert.equal(list.querySelectorAll(".ged-item").length, 1);
  filterBtns.find(b => b.dataset.filter === "all").click();
  assert.equal(list.querySelectorAll(".ged-item").length, 2);

  assert.ok(ctx.$("ged-autosave"), "Auto-saved badge shown in #ged-edit");
  const renameBtn = ctx.$("ged-name-save");
  assert.equal(renameBtn.textContent, "Rename");
  assert.equal(renameBtn.disabled, true, "Rename disabled when unchanged");
  const nameInp = ctx.$("ged-name");
  nameInp.value = "Updated Gate";
  nameInp.dispatchEvent({ type: "input" });
  assert.equal(renameBtn.disabled, false, "Rename enabled when #ged-name differs");

  const wInp = ctx.$("ged-zone-w");
  const dInp = ctx.$("ged-zone-d");
  assert.equal(wInp.value, "4");
  assert.equal(dInp.value, "6");
  wInp.value = "10";
  wInp.dispatchEvent({ type: "change" });
  await settle();
  assert.equal(srv.state.gates["extra/gate_01"].can_have.enemies.zone.half[0], 5);
  assert.equal(ctx.UNDO.steps.length, 1);
  await ctx.undoRun();
  assert.equal(srv.state.gates["extra/gate_01"].can_have.enemies.zone.half[0], 2);

  dInp.value = "8";
  dInp.dispatchEvent({ type: "change" });
  await settle();
  assert.equal(srv.state.gates["extra/gate_01"].can_have.enemies.zone.half[1], 4);
});

test("37. feat: 3D gizmo X/Y/Z axis drag moves selected enemy off-ground and yaw ring rotates with Shift snap", async () => {
  const srv = makeServer({
    placements: [
      { id: "p1", map: "KokiriForest", age: "both", kind: "Enemy_Wolfos", pos: [0, 0, 0], rot_y: 0, origin: "hand", room: 0 },
    ],
    gates: {},
  });
  const ctx = loadApp(srv.fetch, { pickGround: () => null });
  seedGateState(ctx, srv);
  ctx.MV.picked = new Set(["p1"]);
  ctx.MV.map = "KokiriForest_Child";

  const F = ctx.frame();
  const len = ctx.gizmoScale(F, [0, 0, 0]);
  assert.ok(len >= 1.2, "gizmoScale returns positive world length");

  const xMid = ctx._project([len * 0.6, 0, 0]);
  const ghX = ctx.mvHitGizmo(xMid[0], xMid[1]);
  assert.ok(ghX && ghX.part === "x", "hits X axis arrow on selected enemy");

  const xEnd = ctx._project([len * 0.6 + 3, 0, 0]);
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: xMid[0], clientY: xMid[1] });
  assert.ok(ctx.MV.drag && ctx.MV.drag.kind === "axis" && ctx.MV.drag.part === "x", "starts 3D axis drag even when pickGround returns null");
  ctx.MV.mouse = [xEnd[0], xEnd[1]];
  ctx.mvApplyDrag();
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: xEnd[0], clientY: xEnd[1] });
  await settle();
  const r1 = ctx.EM.rows.find(r => r.id === "p1");
  assert.ok(Math.abs(r1.pos[0] - 3) < 0.2, `X axis drag moved enemy by ~+3m (got ${r1.pos[0]})`);
  assert.equal(r1.pos[1], 0, "X axis drag keeps Y unchanged");
  assert.equal(r1.pos[2], 0, "X axis drag keeps Z unchanged");

  const ringR = ctx.gizmoScale(F, r1.pos) * 0.82;
  const rStart = ctx._project([r1.pos[0] + ringR * Math.SQRT1_2, r1.pos[1], r1.pos[2] + ringR * Math.SQRT1_2]);
  const ghYaw = ctx.mvHitGizmo(rStart[0], rStart[1]);
  assert.ok(ghYaw && ghYaw.part === "yaw", "hits Yaw ring on selected enemy");

  const rEnd = ctx._project([r1.pos[0] + ringR * Math.SQRT1_2, r1.pos[1], r1.pos[2] - ringR * Math.SQRT1_2]);
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: rStart[0], clientY: rStart[1], shiftKey: true });
  assert.ok(ctx.MV.drag && ctx.MV.drag.kind === "turn", "starts yaw ring drag");
  ctx.MV.shift = true;
  ctx.MV.mouse = [rEnd[0], rEnd[1]];
  ctx.mvApplyDrag();
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: rEnd[0], clientY: rEnd[1], shiftKey: true });
  await settle();
  assert.ok(Math.abs(r1.rot_y - Math.PI / 2) < 0.05, `Yaw ring rotated enemy by ~90° (got ${r1.rot_y})`);
});

test("38. feat: 3D gizmo on selected wall endpoint and trigger zone translates X/Y/Z off-ground", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Gate 1",
          map: "KokiriForest_Child",
          walls: [[[0, 0, 0], [4, 0, 0]]],
          held: true,
          zone: { center: [2, 0, 2], half: [2, 2], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch, { pickGround: () => null });
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const w0 = ctx._project([0, 0, 0]);
  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: w0[0], clientY: w0[1] });
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: w0[0], clientY: w0[1] });
  assert.deepEqual(JSON.parse(JSON.stringify(ctx.GED.wallSel)), { id: "extra/gate_01", wi: 0, end: 0 }, "clicking wall endpoint selects it for 3D gizmo");

  const F = ctx.frame();
  const len = ctx.gizmoScale(F, [0, 0, 0]);
  const xStart = ctx._project([len * 0.6, 0, 0]);
  const xEnd = ctx._project([len * 0.6 + 2.5, 0, 0]);
  const hWallX = ctx.gedHandle(xStart[0], xStart[1]);
  assert.ok(hWallX && !hWallX.zone && hWallX.mode === "axis" && hWallX.part === "x", "hits X arrow on selected wall endpoint");

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: xStart[0], clientY: xStart[1] });
  ctx.GED.mouse = [xEnd[0], xEnd[1]];
  ctx.gedMove();
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: xEnd[0], clientY: xEnd[1] });
  await settle();
  const savedWall = wallOf(srv.state.gates["extra/gate_01"]).walls[0][0];
  assert.ok(Math.abs(savedWall[0] - 2.5) < 0.2, `wall endpoint X moved by ~+2.5m off-ground (got ${savedWall[0]})`);

  ctx.GED.wallSel = null;
  const zLen = ctx.gizmoScale(F, [2, 0, 2]);
  const zxStart = ctx._project([2 + zLen * 0.6, 0, 2]);
  const zxEnd = ctx._project([2 + zLen * 0.6 + 3, 0, 2]);
  const hZoneX = ctx.gedHandle(zxStart[0], zxStart[1]);
  assert.ok(hZoneX && hZoneX.zone && hZoneX.mode === "axis" && hZoneX.part === "x", "hits X arrow on selected trigger zone");

  ctx._dom.gl.dispatchEvent({ type: "pointerdown", button: 0, clientX: zxStart[0], clientY: zxStart[1] });
  ctx.GED.mouse = [zxEnd[0], zxEnd[1]];
  ctx.gedMove();
  ctx._dom.gl.dispatchEvent({ type: "pointerup", button: 0, clientX: zxEnd[0], clientY: zxEnd[1] });
  await settle();
  const savedCenter = srv.state.gates["extra/gate_01"].can_have.enemies.zone.center;
  assert.ok(Math.abs(savedCenter[0] - 5) < 0.2, `zone center X moved by ~+3m via 3D gizmo (got ${savedCenter[0]})`);
});

test("39. bug: Try in game lifts spawn Y by +0.5, rejects sub-floor hits, and honors Set try spawn here pin", async () => {
  const srv = makeServer({
    placements: [],
    gates: {
      "extra/gate_01": {
        map: "KokiriForest",
        watches: [],
        wall: {
          name: "Gate 1",
          map: "KokiriForest_Child",
          walls: [[[0, 100.3, 0], [4, 100.3, 0]]],
          held: true,
          spot: [2, 100.3, -2],
          zone: { center: [2, 100.3, 2], half: [2, 2], height: 8, yaw: 0 },
        },
      },
    },
  });
  const ctx = loadApp(srv.fetch, {
    pickGround: () => [2, 99.2, -2.5],
  });
  seedGateState(ctx, srv);
  ctx.EM.gsel = "extra/gate_01";
  ctx.emInfo();

  const gt = ctx.EM.gates.find(g => g.id === "extra/gate_01");
  const autoSp = ctx.gedTrySpot(gt);
  assert.equal(autoSp.pos[1], 100.8, "rejects sub-floor 99.2 hit (< refY - 0.5) and lifts baseY 100.3 by +0.5 to 100.8");

  ctx.gedSetTryPin([12.5, 101.0, -8.25], gt);
  assert.ok(ctx.$("ged-try-pin-info"), "shows Spawn pin indicator in Gate Editor");
  const pinSp = ctx.gedTrySpot(gt);
  assert.deepEqual(JSON.parse(JSON.stringify(pinSp.pos)), [12.5, 101.5, -8.25], "gedTrySpot uses marked try pin with +0.5 Y lift");

  ctx.$("ged-try-pin-clear").click();
  assert.equal(ctx.GED.tryPin, null, "clear button removes try pin");
  assert.equal(ctx.$("ged-try-pin-info"), null, "Spawn pin indicator hidden after clear");
});

test("40. feat: View -> Props and other -> Unreferenced classifies unreferenced StartPos/markers and Markers is on by default", () => {
  const kindsSrc = fs.readFileSync(path.join(pageDir, "kinds.js"), "utf8");
  const kctx = vm.createContext({});
  vm.runInContext(kindsSrc + "\nthis._KINDS = KINDS; this._kindOfRow = kindOfRow;", kctx);
  const unrefEntry = kctx._KINDS.find(k => k.id === "unreferenced");
  assert.ok(unrefEntry, "KINDS includes unreferenced");
  assert.equal(unrefEntry.label, "Unreferenced");
  assert.equal(unrefEntry.group, "Props and other");

  assert.equal(kctx._kindOfRow({ n: "StartPos", bn: "LostWood_Entrance" }), "marker");
  assert.equal(kctx._kindOfRow({ n: "StartPos", bn: "EntrancePos" }), "unreferenced");
  assert.equal(kctx._kindOfRow({ n: "StartPos", bn: "" }), "unreferenced");
  assert.equal(kctx._kindOfRow({ n: "StartPos", bn: "EntrancePos", links: [{ h: "1" }] }), "marker");
  assert.equal(kctx._kindOfRow({ n: "DestinationAnchor" }), "unreferenced");
  assert.equal(kctx._kindOfRow({ n: "DestinationAnchor", groups: [0] }), "marker");
  assert.equal(kctx._kindOfRow({ n: "Enemy_Wolfos" }), "enemy");

  const appSrc = fs.readFileSync(path.join(pageDir, "app.js"), "utf8");
  assert.match(appSrc, /k\.group === "Interesting" \|\| k\.id === "marker"/, "Markers, anchors and events is ticked by default");
});

test("41. feat: Gate Inspector Unreal-style layout, twin diff badge, clickable guard list, zone lock in Edit guards, and playtest safe drag", () => {
  const srv = makeServer({ placements: [], gates: {} });
  const ctx = loadApp(srv.fetch);
  ctx.S.maps = [{ name: "HyruleField_Child" }, { name: "HyruleField_Adult" }];
  ctx.S.map = { name: "HyruleField_Child" };
  ctx.EM.name = "HyruleField_Child";
  ctx.EM.open = true;
  ctx.GED.ver = "v1";
  const childRec = {
    source: "extra", setting: "enemy_gates", map: "HyruleField",
    opens: { exits: ["Hyrule Field -> Lon Lon Ranch"], locations: [], entries: [] },
    watches: [{ placement: "extra/hand/abc1234567890000", reads: ["Dead", "Logic_Alive"], counted: true }],
    targets: [{ kind: "wall", style: "enemy_counter", name: "Lon Lon North", map: "HyruleField_Child", walls: [[[0, 10, 0], [8, 10, 0]]], sink: 0, radius: 4, loose: [], scale: 1, closed_forest_only: false, spot: [4, 10, 4] }],
    locks: [],
    can_have: { enemies: { guard_kind: "Enemy_Stalfos", more_kind: null, zone: { center: [4, 10, 4], half: [10, 10], height: 8, yaw: 0 } } },
    can_be_used: true, cannot_be_used_reason: null,
    playtest: { pos: [-200, 10, 800], yaw: 0 },
  };
  const adultSame = JSON.parse(JSON.stringify(childRec));
  adultSame.targets[0].map = "HyruleField_Adult";
  ctx.GED.recs = { "extra/gate_20": childRec, "extra/gate_28": adultSame };
  ctx.EM.gates = [ctx.gedRow("extra/gate_20", childRec)];
  ctx.EM.rows = [{ id: "extra/hand/abc1234567890000", kind: "Enemy_Peahat", pos: [3, 10, 5], gate: "extra/gate_20", origin: "hand" }];
  ctx.EM.gsel = "extra/gate_20";
  ctx.gedRefresh();

  const badge1 = ctx.$("ged-copy-age-status");
  assert.ok(badge1, "shows twin status badge next to Copy to adult");
  assert.match(badge1.textContent, /Matches gate_28/);

  adultSame.targets[0].walls = [[[0, 10, 0], [12, 10, 0]]];
  ctx.gedRefresh();
  const badge2 = ctx.$("ged-copy-age-status");
  assert.match(badge2.textContent, /Differs \(walls\)/);

  const guardList = ctx.$("ged-guard-list");
  const guardItems = guardList.querySelectorAll(".ged-guard-li");
  assert.equal(guardItems.length, 1, "renders 1 clickable guard item");
  assert.match(guardItems[0].textContent, /Peahat/);
  assert.equal(ctx.$("ged-del-guard"), null, "no Delete guard button");

  assert.match(ctx.$("ged-pt-pos").textContent, /away/);
  assert.ok(ctx.$("ged-pt-reset"), "shows Reset button for custom playtest spawn");

  ctx.GED.mg = "extra/gate_20";
  assert.equal(ctx.gedHandle(100, 100), null, "gedHandle returns null in Edit guards mode");
  ctx.GED.mg = "";
});

test("42. bug: wall panel count round-trips over all 360 angles, wall ground-snap flattens w[1].y, and Sync sends unset for cleared cameras/playtest", async () => {
  const srv = makeServer({ placements: [], gates: {} });
  const ctx = loadApp(srv.fetch, { pickGround: () => [0, 12.5, 0] });
  for (let deg = 0; deg < 360; deg++) {
    const rad = deg * Math.PI / 180;
    const base = [[10, 5, 10], [10 + Math.sin(rad) * 4, 5, 10 + Math.cos(rad) * 4]];
    for (let n = 1; n <= 10; n++) {
      const w = ctx.gedWallWithPanels(base, n);
      assert.equal(ctx.gedWallPanels(w), n, `angle=${deg} n=${n} round-trips cleanly`);
    }
  }
  const childRec = {
    source: "extra", setting: "enemy_gates", map: "HyruleField",
    opens: { exits: ["Hyrule Field -> Lon Lon Ranch"], locations: [], entries: [] },
    watches: [{ placement: "extra/hand/a1", reads: ["Dead", "Logic_Alive"], counted: true }],
    targets: [{ kind: "wall", style: "enemy_counter", name: "Lon Lon", map: "HyruleField_Child", walls: [[[0, 10, 0], [3.98, 8, 0]]], sink: 0, radius: 4, loose: [], scale: 1, closed_forest_only: false, spot: [2, 10, 2] }],
    locks: [],
    can_have: { enemies: { guard_kind: "Enemy_Stalfos", more_kind: null, zone: { center: [2, 10, 2], half: [5, 5], height: 8, yaw: 0 } } },
    can_be_used: true, cannot_be_used_reason: null,
  };
  const adultRec = JSON.parse(JSON.stringify(childRec));
  adultRec.targets[0].map = "HyruleField_Adult";
  adultRec.cameras = { trigger: { pos: [1, 2, 3], yaw: 0, pitch: 0 } };
  adultRec.playtest = { pos: [4, 5, 6], yaw: 90 };
  srv.state.gates = { "extra/gate_20": childRec, "extra/gate_30": adultRec };
  ctx.S.maps = [{ name: "HyruleField_Child" }, { name: "HyruleField_Adult" }];
  ctx.S.map = { name: "HyruleField_Child" };
  ctx.EM.name = "HyruleField_Child";
  ctx.EM.open = true;
  ctx.GED.ver = "gv1";
  ctx.GED.revs = { "extra/gate_20": "r1", "extra/gate_30": "r1" };
  ctx.GED.recs = { "extra/gate_20": childRec, "extra/gate_30": adultRec };
  ctx.EM.gates = [ctx.gedRow("extra/gate_20", childRec)];
  ctx.EM.gsel = "extra/gate_20";
  await ctx.gedCopyToAge(ctx.EM.gates[0]);
  assert.equal("cameras" in srv.state.gates["extra/gate_30"], false, "Sync clears cameras via unset");
  assert.equal("playtest" in srv.state.gates["extra/gate_30"], false, "Sync clears playtest via unset");
});

test("43. feat: Copy to lists all map variations (e.g. GerudoValley FixedBridge) and copies to chosen variant", async () => {
  const srv = makeServer({ placements: [], gates: {} });
  const ctx = loadApp(srv.fetch);
  const gvRec = {
    source: "extra", setting: "enemy_gates", map: "GerudoValley",
    opens: { exits: ["Gerudo Valley -> Gerudo Fortress"], locations: [], entries: [] },
    watches: [],
    targets: [{ kind: "wall", style: "enemy_counter", name: "GV Bridge", map: "GerudoValley_Adult", walls: [[[0, 10, 0], [8, 10, 0]]], sink: 0, radius: 4, loose: [], scale: 1, closed_forest_only: false, spot: [4, 10, 4] }],
    locks: [],
    can_have: { enemies: { guard_kind: "Enemy_Stalfos", more_kind: null, zone: { center: [4, 10, 4], half: [5, 5], height: 8, yaw: 0 } } },
    can_be_used: true, cannot_be_used_reason: null,
  };
  srv.state.gates = { "extra/gate_12": gvRec };
  ctx.S.maps = [
    { name: "GerudoValley_Child", age: "child" },
    { name: "GerudoValley_Adult", age: "adult" },
    { name: "GerudoValley_Adult_FixedBridge", age: "adult" },
  ];
  ctx.S.map = { name: "GerudoValley_Adult" };
  ctx.EM.name = "GerudoValley_Adult";
  ctx.EM.open = true;
  ctx.GED.ver = "gv1";
  ctx.GED.revs = { "extra/gate_12": "r1" };
  ctx.GED.recs = { "extra/gate_12": gvRec };
  ctx.EM.gates = [ctx.gedRow("extra/gate_12", gvRec)];
  ctx.EM.gsel = "extra/gate_12";

  const twins = ctx.gedTwinMaps("GerudoValley_Adult");
  assert.deepEqual(twins.map(t => t.to), ["GerudoValley_Child", "GerudoValley_Adult_FixedBridge"]);
  assert.equal(twins[1].label, "FixedBridge");

  await ctx.gedCopyToAge(ctx.EM.gates[0], twins[1]);
  const addedId = Object.keys(srv.state.gates).find(k => k !== "extra/gate_12");
  assert.ok(addedId, "created copied gate");
  assert.equal(srv.state.gates[addedId].targets[0].map, "GerudoValley_Adult_FixedBridge");
});
