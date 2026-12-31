(function () {
  "use strict";
  function mk(tag, attrs, ...kids) {
    const e = document.createElement(tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (k === "className") e.className = v;
        else if (k === "textContent") e.textContent = v;
        else if (k === "value" || k === "checked" || k === "disabled" || k === "selected") e[k] = v;
        else if (k === "style" && typeof v === "string") e.setAttribute("style", v);
        else if (v !== null && v !== undefined) e.setAttribute(k, v);
      }
    }
    for (const c of kids) if (c !== null && c !== undefined) e.append(typeof c === "string" ? document.createTextNode(c) : c);
    return e;
  }

  function btn(text, cls, fn, title) {
    const b = mk("button", { className: cls || "dt-btn", textContent: text, title: title || "" });
    if (typeof fn === "function") b.addEventListener("click", ev => { ev.stopPropagation(); fn(ev); });
    return b;
  }

  function isInside(node, root) {
    let cur = node;
    while (cur) {
      if (cur === root) return true;
      cur = cur.parentNode || cur.parent || null;
    }
    return false;
  }

  function debounce(fn, ms) {
    let t = 0;
    return function (...args) {
      clearTimeout(t);
      t = setTimeout(() => { t = 0; fn.apply(this, args); }, ms);
    };
  }

  function storeGet(key, fallback) {
    try {
      const v = typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
      return v === null ? fallback : v;
    } catch (_) {
      return fallback;
    }
  }

  function storeSet(key, val) {
    try {
      if (typeof localStorage !== "undefined") localStorage.setItem(key, String(val));
    } catch (_) {}
  }

  if (typeof window !== "undefined") {
    window.DtDom = { mk, btn, isInside, debounce, storeGet, storeSet };
  }
})();
