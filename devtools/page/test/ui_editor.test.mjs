import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");
const uiEditorPath = path.join(pageDir, "ui_editor.js");

function makeEl(tag) {
  const el = {
    tagName: tag.toUpperCase(),
    id: "",
    className: "",
    textContent: "",
    value: "",
    type: "",
    name: "",
    checked: false,
    disabled: false,
    hidden: false,
    inert: false,
    clientWidth: 1280,
    dataset: {},
    attrs: {},
    children: [],
    classList: { contains: c => String(el.className).split(/\s+/).includes(c) },
    setAttribute(k, v) {
      el.attrs[k] = String(v);
      if (k === "id") el.id = String(v);
      if (k === "class") el.className = String(v);
      if (k.startsWith("data-")) el.dataset[k.slice(5)] = String(v);
    },
    getAttribute(k) { return el.attrs[k]; },
    appendChild(child) { el.children.push(child); return child; },
    append(...nodes) { for (const n of nodes) el.children.push(n); },
    replaceChildren(...nodes) { el.children = [...nodes]; },
    querySelector(sel) {
      const wantTag = sel.startsWith(".") ? null : sel.toUpperCase();
      const wantCls = sel.startsWith(".") ? sel.slice(1) : null;
      const walk = node => {
        for (const c of node.children || []) {
          if (wantTag && c.tagName === wantTag) return c;
          if (wantCls && String(c.className || "").split(/\s+/).includes(wantCls)) return c;
          const found = walk(c);
          if (found) return found;
        }
        return null;
      };
      return walk(el);
    },
    matches() { return false; },
    blur() {}
  };
  return el;
}

function makeHarness(fetchImpl) {
  const byId = new Map();
  const reg = (id, tag = "div") => {
    const el = makeEl(tag);
    el.id = id;
    byId.set(id, el);
    return el;
  };
  for (const id of [
    "uie-setup", "uie-setup-title", "uie-setup-text", "uie-page", "uie-status",
    "uie-undo", "uie-redo", "uie-revert", "uie-save", "uie-thumbs", "uie-stage",
    "uie-note", "uie-limits", "uie-follow-box", "uie-follow", "uie-picked-name",
    "uie-f-x", "uie-f-y", "uie-f-size", "uie-together", "uie-group", "uie-ungroup",
    "uie-earlier", "uie-later", "uie-hide", "uie-row", "uie-column", "uie-gap",
    "uie-hidden-box", "uie-hidden-list", "uie-copy-from", "uie-scores", "uie-heights", "uie-times"
  ]) reg(id);
  byId.get("uie-together").checked = true;
  byId.get("uie-gap").value = "50";
  const storage = new Map();
  const listeners = {};
  const ctx = {
    window: null,
    document: {
      body: { dataset: { tab: "ui_editor" } },
      activeElement: { blur() {} },
      getElementById(id) {
        if (id === "uie-big") {
          const stage = byId.get("uie-stage");
          return stage.children.find(c => c.id === "uie-big") || null;
        }
        return byId.get(id) || null;
      },
      createElement: tag => makeEl(tag),
      createElementNS: (_ns, tag) => makeEl(tag),
      createTextNode: text => ({ textContent: text })
    },
    localStorage: {
      getItem: k => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v))
    },
    fetch: fetchImpl,
    Date,
    Math,
    Number,
    String,
    Object,
    Array,
    Set,
    JSON,
    addEventListener(ev, fn) { (listeners[ev] = listeners[ev] || []).push(fn); }
  };
  ctx.window = ctx;
  const code = fs.readFileSync(uiEditorPath, "utf8");
  vm.runInNewContext(code, ctx);
  return { ctx, byId, listeners };
}

function sampleLayout() {
  return {
    flair: {
      normal: {
        follow: true,
        pieces: {
          randomness_icon: { x: -1747, y: 796, size: 48 },
          randomness: { x: -1685, y: 796, size: 52 }
        }
      },
      pro: { follow: false, pieces: {} },
      master: { follow: false, pieces: {} },
      pause: { pieces: { play_time: { x: 960, y: 920, size: 52 } } },
      game_over: { pieces: {} },
      the_end: { pieces: {} }
    }
  };
}

test("feat: ui_editor.js has zero unsafe DOM sinks and zero comments", () => {
  const src = fs.readFileSync(uiEditorPath, "utf8");
  assert.doesNotMatch(src, /\b(innerHTML|outerHTML|insertAdjacentHTML|document\.write|eval\s*\()/);
  assert.doesNotMatch(src, /(^|[^:])\/\/|\/\*/m);
});

test("feat: UI Editor loads layout, edits, undoes, toggles follow, and saves", async () => {
  const posts = [];
  const { ctx, byId } = makeHarness(async (url, opts) => {
    assert.equal(url, "/api/ui/layout");
    if (!opts) {
      return {
        json: async () => ({
          ok: true,
          file: "data/flair_layout.json",
          make_assets: "",
          version: "v1",
          layout: sampleLayout()
        })
      };
    }
    posts.push(JSON.parse(opts.body));
    return { json: async () => ({ ok: true, version: "v2" }) };
  });

  await ctx.window.UIEditor.open();
  assert.equal(byId.get("uie-page").hidden, false);
  assert.equal(byId.get("uie-setup").hidden, true);
  assert.equal(byId.get("uie-thumbs").children.length, 6);
  assert.equal(ctx.window.UIEditor.unsaved(), false);

  byId.get("uie-follow").onchange();
  assert.equal(ctx.window.UIEditor.state().layout.normal.follow, false);
  assert.equal(ctx.window.UIEditor.unsaved(), true);
  assert.equal(byId.get("uie-save").disabled, false);

  await ctx.window.UIEditor.save();
  assert.equal(posts.length, 1);
  assert.equal(posts[0].version, "v1");
  assert.equal(posts[0].layout.flair.normal.follow, false);
  assert.equal(ctx.window.UIEditor.unsaved(), false);

  byId.get("uie-undo").onclick();
  assert.equal(ctx.window.UIEditor.state().layout.normal.follow, true);
  assert.equal(ctx.window.UIEditor.unsaved(), true);
});

test("feat: UI Editor shows setup instructions when assets are missing", async () => {
  const { ctx, byId } = makeHarness(async () => ({
    json: async () => ({
      ok: true,
      file: "data/flair_layout.json",
      make_assets: "python -I tools/flair_layout/make_assets.py",
      version: "v1",
      layout: sampleLayout()
    })
  }));
  await ctx.window.UIEditor.open();
  assert.equal(byId.get("uie-setup").hidden, false);
  assert.equal(byId.get("uie-page").hidden, true);
  assert.match(byId.get("uie-setup-text").textContent, /make_assets\.py/);
});
