import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");

function makeMiniDom() {
  class El {
    constructor(tag) {
      this.tagName = tag.toUpperCase();
      this.attrs = {};
      this.children = [];
      this.parentNode = null;
      this.listeners = {};
      this.style = {};
      this.dataset = {};
      this.className = "";
      this.textContent = "";
      this.value = "";
      this.checked = false;
      this.disabled = false;
      this.hidden = false;
    }
    setAttribute(k, v) { this.attrs[k] = String(v); if (k === "id") this.id = String(v); }
    getAttribute(k) { return this.attrs[k]; }
    append(...nodes) {
      for (const n of nodes) {
        if (n === null || n === undefined) continue;
        const child = typeof n === "string" ? { textContent: n, parentNode: this } : n;
        child.parentNode = this;
        this.children.push(child);
      }
    }
    addEventListener(ev, fn) { (this.listeners[ev] ||= []).push(fn); }
    dispatchEvent(ev) {
      for (const fn of this.listeners[ev.type] || []) fn(ev);
    }
  }
  const document = {
    createElement: tag => new El(tag),
    createTextNode: txt => ({ textContent: String(txt), parentNode: null }),
  };
  return { El, document };
}

test("1. DtDom & DtTable handle 0, null, booleans, value/checked, and keyboard sortHeader", () => {
  const { document } = makeMiniDom();
  const ctx = { window: {}, document, localStorage: undefined, setTimeout, clearTimeout };
  ctx.window = ctx;
  vm.runInNewContext(fs.readFileSync(path.join(pageDir, "dom.js"), "utf8"), ctx);
  vm.runInNewContext(fs.readFileSync(path.join(pageDir, "table.js"), "utf8"), ctx);

  const { mk, isInside } = ctx.DtDom;
  const { cmp, sortHeader } = ctx.DtTable;

  const cb = mk("input", { type: "checkbox", checked: true, value: "yes" });
  assert.equal(cb.checked, true);
  assert.equal(cb.value, "yes");

  const wrap = mk("div", {}, cb);
  assert.equal(isInside(cb, wrap), true);
  assert.equal(isInside(wrap, cb), false);

  assert.equal(cmp(0, 1) < 0, true);
  assert.equal(cmp(0, null) < 0, true, "0 sorts before null");
  assert.equal(cmp(null, 0) > 0, true, "null sorts last");
  assert.equal(cmp(false, true) < 0, true);
  assert.equal(cmp("a2", "a10") < 0, true);

  let toggled = 0;
  const th = sortHeader("Can Fit", true, true, () => { toggled++; });
  assert.equal(th.getAttribute("aria-sort"), "ascending");
  assert.equal(th.getAttribute("tabindex"), "0");
  let prevented = false;
  th.dispatchEvent({ type: "keydown", key: "Enter", preventDefault: () => { prevented = true; } });
  assert.equal(prevented, true);
  assert.equal(toggled, 1);
});

test("2. navLink allows Ctrl+click native new tab and intercepts normal left click", () => {
  const { document } = makeMiniDom();
  const shellSrc = fs.readFileSync(path.join(pageDir, "shell.js"), "utf8");
  const ctx = {
    window: {},
    document: {
      ...document,
      getElementById: () => null,
      querySelectorAll: () => [],
      addEventListener: () => {},
      body: { dataset: {} },
    },
    location: { hash: "" },
    history: { pushState: () => {}, replaceState: () => {} },
    URLSearchParams,
    Event: class { constructor(t) { this.type = t; } },
    setTimeout,
    clearTimeout,
  };
  ctx.window = ctx;
  ctx.window.addEventListener = () => {};
  ctx.window.dispatchEvent = () => {};
  vm.runInNewContext(shellSrc, ctx);

  assert.equal(typeof ctx.DevTools.openMapPlacement, "function");
  assert.equal(typeof ctx.DevTools.openMapGate, "function");
  assert.equal(typeof ctx.DevTools.invalidateData, "function");

  const href = ctx.DevTools.hrefMapPlacement("DesertColossus_Child", {
    id: "p1",
    hex: "3f3006c86431b57b",
    focus: "alt",
    pos: [-132.0, 76.9, -38.0],
  });
  assert.match(href, /map=DesertColossus_Child/);
  assert.match(href, /placement=p1/);
  assert.match(href, /focus=alt/);
  assert.match(href, /em=1/);

  let clicked = 0;
  const a = ctx.DevTools.navLink("Alt", "dt-btn", href, () => { clicked++; }, "tip");
  assert.equal(a.tagName, "A");
  assert.equal(a.href, href);

  let normalPrevented = false;
  a.dispatchEvent({ type: "click", button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, preventDefault: () => { normalPrevented = true; }, stopPropagation: () => {} });
  assert.equal(normalPrevented, true);
  assert.equal(clicked, 1);

  let ctrlPrevented = false;
  a.dispatchEvent({ type: "click", button: 0, ctrlKey: true, metaKey: false, shiftKey: false, altKey: false, preventDefault: () => { ctrlPrevented = true; }, stopPropagation: () => {} });
  assert.equal(ctrlPrevented, false, "Ctrl+click must not preventDefault so browser opens new tab");
  assert.equal(clicked, 1);
});

test("3. index.html groups Map toolbar and spells out Skulltulas and Silver Rupees while keeping all IDs", () => {
  const html = fs.readFileSync(path.join(pageDir, "index.html"), "utf8");
  for (const id of ["mapbtn", "q", "act-btn", "em-btn", "gs-btn", "sv-btn", "lw-btn", "edmode-btn", "unc-btn"]) {
    assert.ok(html.includes(`id="${id}"`), `missing id="${id}"`);
  }
  assert.match(html, /id="gs-btn"[^>]*>Skulltulas /);
  assert.match(html, /id="sv-btn"[^>]*>Silver Rupees /);
  assert.ok(html.includes('src="dom.js"'));
  assert.ok(html.includes('src="table.js"'));
});
