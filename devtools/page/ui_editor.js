(function () {
  "use strict";
  const SVG_NS = "http://www.w3.org/2000/svg";
  const $ = id => document.getElementById(id);
  const HALF_W = 1920, HALF_H = 1080, SIZES = [16, 400];
  const PAIRS = { randomness: "Randomness", difficulty: "Difficulty", game_overs: "Game Overs" };
  const PIECES = [...Object.keys(PAIRS).flatMap(p => [p + "_icon", p]), "play_time"];
  const HEIGHTS = [
    { label: "3 hearts", move: 32, bg: "normal-828" },
    { label: "Magic, or 2 rows", move: -28, bg: "normal-828", note: "There is no picture of this height: the hearts shown are 3 hearts." },
    { label: "2 rows and magic", move: -88, bg: "normal-708" }
  ];
  const PLAY = { icon: 48, number: 52, time: 52 }, MENU = { icon: 60, number: 56, time: 52 };
  const SCREENS = [
    { id: "normal", name: "Normal", original: PLAY, alpha: 0.85 },
    { id: "pro", name: "Pro", original: PLAY, alpha: 0.85 },
    { id: "master", name: "Master", original: PLAY, alpha: 0.85 },
    { id: "pause", name: "Pause", original: MENU, alpha: 0.63 },
    { id: "game_over", name: "Game Over", original: MENU, alpha: 1 },
    { id: "the_end", name: "The End", original: MENU, alpha: 1, spacing: 2 }
  ];
  const SCORES = [["0", "0", "0"], ["150", "147", "1"], ["999", "999", "999"]];
  const TIMES = ["0:00", "99:59"];
  const CHOICES = {
    scores: SCORES.map(s => s.join(" / ")),
    heights: HEIGHTS.map(h => h.label),
    times: TIMES
  };

  let state = { layout: null, hidden: {}, groups: {} };
  let saved = "", savedHidden = {}, version = "", file = "";
  let screen = SCREENS[0], picked = new Set(), guides = [], wrong = null, message = null;
  let show = { scores: 1, heights: 2, times: 0 };
  let past = [], future = [], lastKind = "", lastTime = 0;
  let drag = null, wired = false, loaded = false, loading = false;

  const copy = v => JSON.parse(JSON.stringify(v));
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const isIcon = piece => piece.endsWith("_icon");
  const pairOf = piece => piece.replace("_icon", "");
  const partner = piece => isIcon(piece) ? pairOf(piece) : piece + "_icon";
  const pieceName = piece => piece === "play_time" ? "Play time" : PAIRS[pairOf(piece)] + (isIcon(piece) ? " icon" : " number");
  const places = (s = screen) => state.layout[s.id].pieces;
  const follows = (s = screen) => state.layout[s.id].follow;
  const moveOf = s => follows(s) ? HEIGHTS[show.heights].move : 0;
  const originalSize = piece => screen.original[piece === "play_time" ? "time" : isIcon(piece) ? "icon" : "number"];
  const round2 = v => Math.round(v * 100) / 100;
  const floor2 = v => Math.floor(v * 100 + 1e-6) / 100;
  const ceil2 = v => Math.ceil(v * 100 - 1e-6) / 100;

  function svgEl(tag, attrs, text) {
    const el = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (v !== undefined && v !== null) el.setAttribute(k, String(v));
      }
    }
    if (text !== undefined) el.textContent = String(text);
    return el;
  }

  function box(piece, p) {
    const [w, h] = isIcon(piece) ? [1, 1] : piece === "play_time" ? [2.42, 0.7] : [1.5, 0.7];
    return { x0: p.x, x1: p.x + w * p.size, y0: p.y - h * p.size / 2, y1: p.y + h * p.size / 2 };
  }

  function around(L, pieces) {
    const all = pieces.map(p => box(p, L[p]));
    return {
      x0: Math.min(...all.map(b => b.x0)),
      x1: Math.max(...all.map(b => b.x1)),
      y0: Math.min(...all.map(b => b.y0)),
      y1: Math.max(...all.map(b => b.y1))
    };
  }

  function limits() {
    const moves = follows() ? HEIGHTS.map(h => h.move) : [0];
    return { x0: -HALF_W, x1: HALF_W, y0: -HALF_H - Math.min(...moves), y1: HALF_H - Math.max(...moves) };
  }

  function free(b) {
    const l = limits();
    return { x: [ceil2(l.x0 - b.x0), floor2(l.x1 - b.x1)], y: [ceil2(l.y0 - b.y0), floor2(l.y1 - b.y1)] };
  }

  function inside(b, dx, dy) {
    const { x, y } = free(b);
    return [clamp(round2(dx), ...x), clamp(round2(dy), ...y)];
  }

  function move(L, pieces, dx, dy) {
    for (const p of pieces) {
      L[p].x = round2(L[p].x + dx);
      L[p].y = round2(L[p].y + dy);
    }
  }

  const PARTS = [p => groupOf(p) || pairOf(p), pairOf, p => p];
  function keep(L, pieces, parts = PARTS) {
    if (!pieces.length) return;
    const b = around(L, pieces), { x, y } = free(b), [part, ...finer] = parts;
    if (!part || x[0] <= x[1] && y[0] <= y[1]) return move(L, pieces, ...inside(b, 0, 0));
    for (const name of new Set(pieces.map(part))) keep(L, pieces.filter(p => part(p) === name), finer);
  }

  function scale(L, pieces, k) {
    const b = around(L, pieces), l = limits(), sizes = pieces.map(p => L[p].size);
    k = clamp(k, SIZES[0] / Math.min(...sizes), Math.min(SIZES[1] / Math.max(...sizes), (l.x1 - l.x0) / (b.x1 - b.x0), (l.y1 - l.y0) / (b.y1 - b.y0)));
    for (const p of pieces) {
      const o = L[p];
      o.x = round2(b.x0 + (o.x - b.x0) * k);
      o.y = round2(b.y1 + (o.y - b.y1) * k);
      o.size = round2(o.size * k);
    }
    keep(L, pieces);
  }

  function arrangement(L) {
    const list = Object.keys(PAIRS).map(name => {
      const pieces = [name + "_icon", name].filter(p => L[p]);
      return pieces.length && { name, pieces, mid: L[pieces[0]].y, ...around(L, pieces) };
    }).filter(Boolean);
    const spread = f => Math.max(...list.map(f)) - Math.min(...list.map(f));
    const row = list.length < 2 || spread(p => p.x0) >= spread(p => p.mid);
    list.sort((a, b) => row ? a.x0 - b.x0 : b.mid - a.mid);
    const gaps = list.slice(1).map((p, i) => row ? p.x0 - list[i].x1 : list[i].y0 - p.y1);
    return { list, row, gaps, cross: list.map(p => row ? p.mid : p.x0) };
  }

  function lay(L, list, row, gaps, cross, start) {
    list.forEach((p, i) => {
      const dx = row ? start - p.x0 : cross[i] - p.x0;
      const dy = row ? cross[i] - p.mid : start - p.y1;
      move(L, p.pieces, dx, dy);
      start += row ? p.x1 - p.x0 + gaps[i] : -(p.y1 - p.y0 + gaps[i]);
    });
  }

  function layAll(row) {
    const gap = Number($("uie-gap").value);
    edit(L => {
      const { list } = arrangement(L), first = list[0];
      if (first) lay(L, list, row, list.map(() => gap), list.map(() => row ? first.mid : first.x0), row ? first.x0 : first.y1);
    });
  }

  function pickedPair() {
    const names = new Set(chosen().map(pairOf));
    return names.size === 1 && !names.has("play_time") ? [...names][0] : "";
  }

  function shift(by) {
    const name = pickedPair();
    edit(L => {
      const { list, row, gaps, cross } = arrangement(L), at = list.findIndex(p => p.name === name), start = row ? list[0].x0 : list[0].y1;
      list.splice(at + by, 0, ...list.splice(at, 1));
      lay(L, list, row, [...gaps, 0], cross, start);
    });
  }

  const chosen = () => PIECES.filter(p => picked.has(p) && places()[p]);
  const groups = () => state.groups[screen.id] || [];
  const groupOf = piece => groups().find(g => g.includes(piece));

  function together(piece) {
    const pair = $("uie-together").checked && !groupOf(partner(piece)) ? [piece, partner(piece)] : [piece];
    return (groupOf(piece) || pair).filter(p => places()[p]);
  }

  const groupsWithout = pieces => groups().map(g => g.filter(p => !pieces.includes(p))).filter(g => g.length > 1);

  function group() {
    const pieces = chosen();
    edit(() => { state.groups[screen.id] = [...groupsWithout(pieces), pieces]; });
  }

  function ungroup() {
    edit(() => { state.groups[screen.id] = groups().filter(g => !g.some(p => picked.has(p))); });
  }

  const asText = () => state.layout ? JSON.stringify(ordered(state.layout)) : "";
  const unsaved = () => !!state.layout && asText() !== saved;

  function remember(before) {
    past.push(before);
    future = [];
    lastKind = "";
    wrong = message = null;
  }

  function edit(act, kind = "") {
    const before = JSON.stringify(state);
    act(places());
    if (JSON.stringify(state) !== before) {
      if (!kind || kind !== lastKind || Date.now() - lastTime > 800) remember(before);
      lastKind = kind;
      lastTime = Date.now();
    }
    render();
  }

  function step(from, to) {
    if (!from.length || drag) return;
    to.push(JSON.stringify(state));
    state = JSON.parse(from.pop());
    lastKind = "";
    wrong = message = null;
    render();
  }

  async function ask(options) {
    const page = $("uie-page");
    if (page) page.inert = true;
    try {
      const res = await fetch("/api/ui/layout", options);
      return await res.json();
    } catch {
      return { ok: false, error: "No answer: DevTools is not running. Start it again, then Save; this page still has your changes." };
    } finally {
      if (page) page.inert = false;
    }
  }

  function ordered(layout) {
    return {
      flair: Object.fromEntries(SCREENS.map(({ id }) => {
        const { follow, pieces } = layout[id];
        const entry = { pieces: Object.fromEntries(PIECES.filter(p => pieces[p]).map(p => [p, { x: pieces[p].x, y: pieces[p].y, size: pieces[p].size }])) };
        if (follow !== undefined) return [id, { follow, pieces: entry.pieces }];
        return [id, entry];
      }))
    };
  }

  function took(got) {
    state.layout = got.layout.flair;
    state.hidden = copy(savedHidden);
    saved = asText();
    version = got.version;
  }

  function refused(got) {
    const there = SCREENS.find(s => s.id === got.screen);
    wrong = got.piece ? got : null;
    message = wrong ? `${there.name}, ${pieceName(got.piece)}: ${got.error.split(": ").slice(1).join(": ")}` : got.error;
    if (there && there !== screen) choose(there);
    else render();
  }

  async function save() {
    const sent = asText();
    if (!sent || sent === saved) return;
    lastKind = "";
    const got = await ask({
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ layout: JSON.parse(sent), version })
    });
    if (!got.ok) return refused(got);
    saved = sent;
    savedHidden = copy(state.hidden);
    version = got.version;
    message = wrong = null;
    render();
  }

  async function revert() {
    const got = await ask();
    if (!got.ok) return refused(got);
    const before = JSON.stringify(state);
    took(got);
    if (JSON.stringify(state) !== before) remember(before);
    message = null;
    render();
  }

  function raise(id, by) {
    const pieces = state.layout[id].pieces, hidden = state.hidden[id] || (state.hidden[id] = {});
    for (const L of [pieces, hidden]) move(L, Object.keys(L), 0, by);
  }

  function toggleFollow() {
    edit(L => {
      const up = moveOf(screen);
      state.layout[screen.id].follow = !follows();
      raise(screen.id, up - moveOf(screen));
      keep(L, Object.keys(L));
    });
  }

  function copyFrom(from) {
    edit(() => {
      state.layout[screen.id].pieces = copy(places(from));
      state.hidden[screen.id] = copy(state.hidden[from.id] || {});
      state.groups[screen.id] = copy(state.groups[from.id] || []);
      raise(screen.id, moveOf(from) - moveOf(screen));
      keep(places(), Object.keys(places()));
    });
    picked = new Set();
    render();
  }

  function hidePicked() {
    const pieces = chosen();
    edit(L => {
      for (const p of pieces) {
        (state.hidden[screen.id] || (state.hidden[screen.id] = {}))[p] = L[p];
        delete L[p];
      }
      state.groups[screen.id] = groupsWithout(pieces);
    });
  }

  function lostPlace(L, piece) {
    const other = L[partner(piece)];
    if (!other) return { x: 0, y: 0, size: originalSize(piece) };
    const size = clamp(round2(originalSize(piece) * other.size / originalSize(partner(piece))), ...SIZES);
    return { x: round2(isIcon(piece) ? other.x - size - 14 : other.x + other.size + 14), y: other.y, size };
  }

  function unhide(pieces) {
    const { id } = screen;
    edit(L => {
      for (const p of pieces) {
        L[p] = (state.hidden[id] && state.hidden[id][p]) || lostPlace(L, p);
        if (state.hidden[id]) delete state.hidden[id][p];
        keep(L, [p]);
      }
    });
    picked = new Set(pieces);
    render();
  }

  function rectEl(cls, b, up, more) {
    const attrs = Object.assign({ class: cls, x: b.x0, y: -(b.y1 + up), width: b.x1 - b.x0, height: b.y1 - b.y0 }, more || {});
    return svgEl("rect", attrs);
  }

  function shown(piece) {
    const t = [...SCORES[show.scores], TIMES[show.times]];
    return t[piece === "play_time" ? 3 : Object.keys(PAIRS).indexOf(piece)];
  }

  function picture(s) {
    return "/api/ui/asset/bg-" + (s.id === "normal" ? HEIGHTS[show.heights].bg : s.id) + ".png";
  }

  function makeSvg(id) {
    const svg = svgEl("svg", Object.assign({ viewBox: `${-HALF_W} ${-HALF_H} ${2 * HALF_W} ${2 * HALF_H}` }, id ? { id } : {}));
    svg.appendChild(svgEl("image", { class: "bg", x: -HALF_W, y: -HALF_H, width: 2 * HALF_W, height: 2 * HALF_H, preserveAspectRatio: "none" }));
    svg.appendChild(svgEl("g", { class: "pieces" }));
    svg.appendChild(svgEl("g", { class: "over" }));
    return svg;
  }

  function draw(svg, s) {
    const bg = svg.querySelector(".bg");
    const href = picture(s);
    if (bg.getAttribute("href") !== href) bg.setAttribute("href", href);
    const layer = svg.querySelector(".pieces");
    const L = places(s), up = moveOf(s);
    const nodes = [];
    for (const p of PIECES) {
      if (!L[p]) continue;
      const { x, y, size } = L[p];
      if (isIcon(p)) {
        nodes.push(svgEl("image", { href: "/api/ui/asset/" + p + ".png", x, y: -(y + up) - size / 2, width: size, height: size, preserveAspectRatio: "none" }));
      } else {
        nodes.push(svgEl("text", {
          x,
          y: -(y + up - 0.35 * size),
          fill: "rgb(255,253,227)",
          opacity: s.alpha,
          style: `font-family:FlairNumber;font-size:${size}px;font-kerning:none;text-rendering:geometricPrecision;letter-spacing:${s.spacing || 0}px`
        }, shown(p)));
      }
    }
    layer.replaceChildren(...nodes);
  }

  const unit = () => 2 * HALF_W / (($("uie-big") && $("uie-big").clientWidth) || 1280);

  function drawOverlay(svg) {
    const L = places(), up = moveOf(screen), sel = chosen();
    const nodes = [];
    for (const p of PIECES) {
      if (L[p]) nodes.push(rectEl("hit", box(p, L[p]), up, { "data-piece": p }));
    }
    for (const p of sel) {
      nodes.push(rectEl(isIcon(p) ? "picked" : "picked room", box(p, L[p]), up));
    }
    if (wrong && wrong.screen === screen.id && L[wrong.piece]) {
      const b = box(wrong.piece, L[wrong.piece]), m = 6 * unit();
      nodes.push(rectEl("wrong", {
        x0: clamp(b.x0, -HALF_W, HALF_W - m),
        x1: clamp(b.x1, m - HALF_W, HALF_W),
        y0: clamp(b.y0, -HALF_H - up, HALF_H - up - m),
        y1: clamp(b.y1, m - HALF_H - up, HALF_H - up)
      }, up));
    }
    for (const g of guides) {
      nodes.push(svgEl("line", g.axis === "x"
        ? { class: "guide", x1: g.v, x2: g.v, y1: -HALF_H, y2: HALF_H }
        : { class: "guide", x1: -HALF_W, x2: HALF_W, y1: -(g.v + up), y2: -(g.v + up) }));
    }
    if (sel.length) {
      const b = around(L, sel), r = 5 * unit();
      nodes.push(svgEl("rect", { class: "handle", x: Math.min(b.x1, HALF_W - 2 * r), y: Math.min(-(b.y0 + up), HALF_H - 2 * r), width: 2 * r, height: 2 * r }));
    }
    svg.querySelector(".over").replaceChildren(...nodes);
  }

  function limitLines() {
    const play = follows() !== undefined;
    return [
      play && "Flair shows here only while Subtitles are on.",
      play && "The mod shows one row in Normal, Pro and Master: a layout in which they differ cannot be built yet.",
      follows() && "The hearts move Flair up and down, so it stops before the top and bottom edges.",
      follows() && "With 2 rows of hearts and magic it stops 40 of 720 pixels below the top.",
      follows() && "With 3 hearts it stops 40 of 720 pixels above the bottom.",
      !follows() && "Flair can use the full screen.",
      play && "On 21:9 screens Flair at the left edge stays at that edge, as the hearts do. Other places: not tried.",
      screen.id === "pause" && "On 21:9 screens the menu fills only the middle 16:9, and Flair stays inside it.",
      screen.id === "pause" && "All tabs of Pause share this layout.",
      "Size x stops at about 0.3 and 7, and where Flair would leave the screen.",
      "The icon art is 36 pixels, so large icons look blurry.",
      "Numbers are left-aligned, with room for 999. Their colour is fixed."
    ].filter(Boolean);
  }

  function render() {
    if (!state.layout) return;
    try {
      localStorage.setItem("flair-groups " + file, JSON.stringify(state.groups));
    } catch {}
    const thumbs = $("uie-thumbs"), copyBox = $("uie-copy-from");
    SCREENS.forEach((s, i) => {
      const b = thumbs.children[i];
      if (b) {
        draw(b.querySelector("svg"), s);
        b.setAttribute("aria-pressed", String(s === screen));
      }
      if (copyBox.children[i]) copyBox.children[i].hidden = s === screen;
    });
    const big = $("uie-big");
    draw(big, screen);
    drawOverlay(big);
    $("uie-note").textContent = screen.id === "normal" ? HEIGHTS[show.heights].note || "" : "";
    $("uie-follow-box").hidden = follows() === undefined;
    $("uie-follow").checked = !!follows();

    const L = places(), sel = chosen(), lead = L[sel[0]], pair = pickedPair();
    const { list, gaps, cross } = arrangement(L), place = list.findIndex(p => p.name === pair);
    const own = sel.length ? groupOf(sel[0]) : null;
    const grouped = !!own && sel.every(p => own.includes(p)) && sel.length === together(sel[0]).length;
    $("uie-picked-name").textContent = !sel.length ? "Click a piece to select it"
      : sel.length === 1 ? pieceName(sel[0])
      : `${pair ? PAIRS[pair] : `${grouped ? "Group of " : ""}${sel.length} pieces`} (x, y, size of ${pieceName(sel[0])})`;
    $("uie-group").disabled = sel.length < 2 || grouped;
    $("uie-ungroup").disabled = !sel.some(groupOf);
    $("uie-limits").replaceChildren(...limitLines().map(l => {
      const li = document.createElement("li");
      li.textContent = l;
      return li;
    }));
    for (const k of ["x", "y", "size"]) {
      const inp = $("uie-f-" + k);
      inp.value = !lead ? "" : k === "size" ? (lead.size / originalSize(sel[0])).toFixed(2) : String(lead[k]);
      inp.disabled = !lead;
    }
    $("uie-hide").disabled = !lead;
    $("uie-earlier").disabled = !pair || place < 1;
    $("uie-later").disabled = !pair || place === list.length - 1;
    $("uie-row").disabled = $("uie-column").disabled = $("uie-gap").disabled = list.length < 2;
    const even = v => Math.max(...v) - Math.min(...v) <= 1;
    if (gaps.length && even(gaps) && even(cross)) $("uie-gap").value = String(Math.round(gaps[0]));

    const gone = PIECES.filter(p => !L[p]), listed = [];
    for (const p of gone) {
      if ($("uie-together").checked && gone.includes(partner(p))) {
        if (isIcon(p)) listed.push([PAIRS[pairOf(p)], [p, partner(p)]]);
      } else {
        listed.push([pieceName(p), [p]]);
      }
    }
    $("uie-hidden-box").hidden = !listed.length;
    $("uie-hidden-list").replaceChildren(...listed.map(([name, pieces]) => {
      const b = document.createElement("button");
      b.textContent = "Show " + name;
      b.onclick = () => unhide(pieces);
      return b;
    }));
    $("uie-heights").hidden = screen.id !== "normal" && !follows();

    const st = $("uie-status");
    st.className = message ? "bad" : unsaved() ? "unsaved" : "";
    st.textContent = message ? "Not done: " + message : unsaved() ? "Unsaved changes" : "Saved in " + file;
    $("uie-undo").disabled = !past.length;
    $("uie-redo").disabled = !future.length;
    $("uie-save").disabled = $("uie-revert").disabled = !unsaved();
    if (message) $("uie-revert").disabled = false;
  }

  function choose(s) {
    screen = s;
    picked = new Set();
    guides = [];
    render();
  }

  function point(e) {
    const p = new DOMPoint(e.clientX, e.clientY).matrixTransform($("uie-big").getScreenCTM().inverse());
    return { x: p.x, y: -p.y };
  }

  function snap(b, parts, others, d, axis) {
    const lines = r => [r[axis + 0], (r[axis + 0] + r[axis + 1]) / 2, r[axis + 1]];
    let best = null;
    for (const t of others.flatMap(lines)) {
      for (const m of [b, ...parts].flatMap(lines)) {
        const off = t - (m + d);
        if (Math.abs(off) <= 6 * unit() && (!best || Math.abs(off) < Math.abs(best.off))) best = { off, v: t, axis };
      }
    }
    return best;
  }

  function dragTo(e) {
    const now = point(e), start = JSON.parse(drag.before).layout[screen.id].pieces, L = places(), { pieces } = drag;
    for (const p of pieces) L[p] = Object.assign({}, start[p]);
    guides = [];
    const b = around(L, pieces);
    let dx = Math.round(now.x - drag.from.x), dy = Math.round(now.y - drag.from.y);
    if (drag.size) {
      const w = b.x1 - b.x0, h = b.y1 - b.y0, l = limits();
      scale(L, pieces, Math.min(1 + (dx * w - dy * h) / (w * w + h * h), (l.x1 - b.x0) / w, (b.y1 - l.y0) / h));
    } else {
      if (!e.altKey) {
        const others = PIECES.filter(p => L[p] && !pieces.includes(p)).map(p => box(p, L[p]));
        const parts = pieces.map(p => box(p, L[p]));
        const sx = snap(b, parts, others, dx, "x"), sy = snap(b, parts, others, dy, "y");
        if (sx) dx += sx.off;
        if (sy) dy += sy.off;
        guides = [sx, sy].filter(Boolean);
      }
      move(L, pieces, ...inside(b, dx, dy));
    }
    render();
  }

  function pointerDown(e) {
    if (e.button || drag) return;
    const piece = e.target && e.target.dataset ? e.target.dataset.piece : "";
    const size = e.target && e.target.classList ? e.target.classList.contains("handle") : false;
    const whole = piece ? together(piece) : null;
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
    if (!piece && !size) {
      if (!e.shiftKey) picked = new Set();
      return render();
    }
    if (piece && e.shiftKey) {
      const gone = picked.has(piece);
      for (const p of whole) {
        if (gone) picked.delete(p);
        else picked.add(p);
      }
      return render();
    }
    if (piece && !picked.has(piece)) picked = new Set(whole);
    drag = { before: JSON.stringify(state), from: point(e), pieces: chosen(), piece, size, whole, x: e.clientX, y: e.clientY, moved: false };
    if ($("uie-big").setPointerCapture) $("uie-big").setPointerCapture(e.pointerId);
    render();
  }

  function pointerMove(e) {
    if (!drag) return;
    drag.moved = drag.moved || Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 2;
    if (drag.moved) dragTo(e);
  }

  function pointerUp(e) {
    if (!drag) return;
    const { before, moved, size, whole } = drag;
    drag = null;
    guides = [];
    lastKind = "";
    if (e.type === "pointercancel") state = JSON.parse(before);
    else if (!moved && !size) picked = new Set(whole);
    else if (JSON.stringify(state) !== before) remember(before);
    render();
  }

  function secondPress(e) {
    if (e.detail > 1 && drag && drag.piece) drag.whole = [drag.piece];
  }

  const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };

  function keyDown(e) {
    if (document.body.dataset.tab !== "ui_editor" || !state.layout) return;
    if ($("uie-page").inert) return e.preventDefault();
    if (e.key === "Alt" && drag) return e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      const key = e.key.toLowerCase();
      const act = {
        s: save,
        z: () => e.shiftKey ? step(future, past) : step(past, future),
        y: () => step(future, past),
        a: () => { if (!drag) picked = new Set(PIECES); render(); }
      }[key];
      if (!act || key === "a" && e.target && e.target.matches && e.target.matches("input[type=number]")) return;
      e.preventDefault();
      if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
      return act();
    }
    const way = ARROWS[e.key], sel = chosen();
    if (!way || !sel.length || drag || e.altKey || (e.target && e.target.matches && e.target.matches("input:not([type=checkbox])"))) return;
    e.preventDefault();
    edit(L => move(L, sel, ...inside(around(L, sel), ...way.map(v => v * (e.shiftKey ? 10 : 1)))), "arrows");
  }

  function typed(k) {
    const v = Number($("uie-f-" + k).value), sel = chosen();
    if (!$("uie-f-" + k).value || (k === "size" && v <= 0) || !sel.length) return render();
    edit(L => {
      const lead = L[sel[0]];
      if (k === "size") scale(L, sel, v * originalSize(sel[0]) / lead.size);
      else move(L, sel, k === "x" ? v - lead.x : 0, k === "y" ? v - lead.y : 0);
    });
  }

  function wire() {
    if (wired) return;
    wired = true;
    const thumbs = $("uie-thumbs"), copyBox = $("uie-copy-from");
    thumbs.replaceChildren(...SCREENS.map(s => {
      const b = document.createElement("button");
      b.className = "uie-thumb";
      b.appendChild(makeSvg(""));
      const sp = document.createElement("span");
      sp.textContent = s.name;
      b.appendChild(sp);
      b.onclick = () => choose(s);
      return b;
    }));
    copyBox.replaceChildren(...SCREENS.map(s => {
      const b = document.createElement("button");
      b.textContent = s.name;
      b.onclick = () => copyFrom(s);
      return b;
    }));
    const big = makeSvg("uie-big");
    $("uie-stage").replaceChildren(big);
    for (const [name, labels] of Object.entries(CHOICES)) {
      const fs = $("uie-" + name);
      labels.forEach((label, i) => {
        const l = document.createElement("label"), r = document.createElement("input");
        r.type = "radio";
        r.name = "uie-" + name;
        r.checked = show[name] === i;
        r.onchange = () => { show[name] = i; render(); };
        l.append(r, document.createTextNode(label));
        fs.appendChild(l);
      });
    }
    for (const k of ["x", "y", "size"]) $("uie-f-" + k).onchange = () => typed(k);
    $("uie-gap").onchange = () => layAll(arrangement(places()).row);
    $("uie-row").onclick = () => layAll(true);
    $("uie-column").onclick = () => layAll(false);
    $("uie-earlier").onclick = () => shift(-1);
    $("uie-later").onclick = () => shift(1);
    $("uie-group").onclick = group;
    $("uie-ungroup").onclick = ungroup;
    $("uie-together").onchange = render;
    $("uie-hide").onclick = hidePicked;
    $("uie-follow").onchange = toggleFollow;
    $("uie-undo").onclick = () => step(past, future);
    $("uie-redo").onclick = () => step(future, past);
    $("uie-save").onclick = save;
    $("uie-revert").onclick = revert;
    big.onpointerdown = pointerDown;
    big.onpointermove = pointerMove;
    big.onpointerup = big.onpointercancel = pointerUp;
    big.onmousedown = secondPress;
    window.addEventListener("keydown", keyDown);
    window.addEventListener("beforeunload", e => { if (unsaved()) e.preventDefault(); });
    if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => { if (!drag) render(); }).observe(big);
  }

  async function open() {
    if (loaded || loading) {
      if (loaded) render();
      return;
    }
    loading = true;
    const got = await ask();
    loading = false;
    const problem = got.ok
      ? (got.make_assets ? ["The pictures are not made yet. Run this in modkit, then reload this tab:", got.make_assets] : null)
      : ["The layout cannot be opened.", got.error || "Unknown error"];
    if (problem) {
      $("uie-setup").hidden = false;
      $("uie-page").hidden = true;
      $("uie-setup-title").textContent = problem[0];
      $("uie-setup-text").textContent = problem[1];
      return;
    }
    $("uie-setup").hidden = true;
    took(got);
    file = got.file;
    try {
      state.groups = JSON.parse(localStorage.getItem("flair-groups " + file) || "{}");
    } catch {
      state.groups = {};
    }
    $("uie-page").hidden = false;
    wire();
    loaded = true;
    render();
  }

  window.UIEditor = {
    open,
    save,
    revert,
    choose: id => { const s = SCREENS.find(x => x.id === id); if (s) choose(s); },
    state: () => state,
    unsaved
  };
})();
