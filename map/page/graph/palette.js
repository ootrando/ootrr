// palette.js: the search box as a command palette for the Logic Graphs page.
// One query searches every index entry: enemy kinds, AI graphs, map logic groups, maps, flags, events, and (as it is read) the node text.
// Results come in groups, ranked; Up/Down move, Enter picks, Esc closes, "/" focuses the box from anywhere. No innerHTML: data only becomes text.
// logic-graphs.js gives it the data (Palette.init) and gets the choice back (opts.pick).
(function () {
  'use strict';
  var PER = 5;   // rows shown per group before "show all"
  var GROUPS = [   // the fixed order of the groups
    { id: 'kind', title: 'Actor packs' },
    { id: 'ai', title: 'AI graphs' },
    { id: 'seq', title: 'Sequence & AI' },
    { id: 'evflow', title: 'EventFlows' },
    { id: 'map', title: 'Map logic' },
    { id: 'maps', title: 'Maps' },
    { id: 'gate', title: 'Gates' },
    { id: 'gatemap', title: 'Whole maps' },
    { id: 'flag', title: 'Flags' },
    { id: 'event', title: 'Events' },
    { id: 'deep', title: 'In node text' }
  ];
  var opts = null, items = null, shownRows = [], active = 0, expanded = {}, isOpen = false, panel = null, lastQuery = '';

  function el(tag, attrs) {
    var e = document.createElement(tag), a = attrs || {};
    Object.keys(a).forEach(function (k) { if (k === 'text') e.textContent = a[k]; else e.setAttribute(k, a[k]); });
    for (var i = 2; i < arguments.length; i++) { if (arguments[i]) e.appendChild(arguments[i]); }
    return e;
  }
  function words(s) {   // lowercase words, split at non-letters and at camel-case humps ("IceCavern_Room01" gives ice, cavern, room01)
    return String(s || '').replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase().split(/[^a-z0-9]+/).filter(function (w) { return !!w; });
  }
  function collapse(s) { return String(s || '').toLowerCase().replace(/[^a-z0-9]+/g, ''); }
  function hayOf(parts) { var t = parts.filter(function (p) { return !!p; }).join(' ').toLowerCase(); return t + ' ' + collapse(t); }
  // The query: words, "quoted phrases" (one token, the words in a row) and -word (an entry holding it is left out and it adds nothing to the score).
  function parse(q) {
    var pos = [], neg = [], re = /(-?)"([^"]*)"?|(\S+)/g, m, src = String(q || '').toLowerCase(), n = 0;
    while ((m = re.exec(src)) !== null && n++ < 200) {
      var isNeg = false, t;
      if (m[3] !== undefined) { t = m[3]; if (t.charAt(0) === '-' && t.length > 1) { isNeg = true; t = t.slice(1); } }
      else { isNeg = m[1] === '-'; t = m[2]; }
      t = t.replace(/\s+/g, ' ').replace(/^ | $/g, '');
      if (t) (isNeg ? neg : pos).push(t);
    }
    return { pos: pos, neg: neg };
  }
  function tokens(q) { return parse(q).pos; }
  function excluded(hay, neg) {
    for (var i = 0; i < neg.length; i++) { var c = collapse(neg[i]); if (hay.indexOf(neg[i]) >= 0 || (c && hay.indexOf(c) >= 0)) return true; }
    return false;
  }

  // ---- the entries: built once from the index
  function logicName(g) { return String(g.logic || g.file || g.key).replace(/\.logic\.module$/, ''); }
  function build(src) {
    var out = [];
    (src.groups || []).forEach(function (g) {
      var t = g.type || 'map';
      if (t !== 'map' && t !== 'kind' && t !== 'ai' && t !== 'seq' && t !== 'evflow' && t !== 'gate' && t !== 'gatemap') return;
      if (t === 'gate') {   // a gate (its title is "<map> room N - <module>"): picking one opens its group, as the gate= link does
        out.push({ grp: 'gate', key: g.key, label: g.title || g.key, sub: (g.verdict || '?') + ' · gate', primary: words(g.title || g.key), hay: hayOf([g.title, g.key, g.map, g.verdict]), custom: false, map: g.map });
      } else if (t === 'gatemap') {   // every gate of a map drawn together
        var cn = g.counts || {};
        out.push({ grp: 'gatemap', key: g.key, label: g.map + ': every gate of the map', sub: Object.keys(cn).sort().map(function (v) { return cn[v] + ' ' + v; }).join(', '), primary: words(g.map + ' whole map every gate'), hay: hayOf([g.title, g.key, g.map, 'whole map']), custom: false, map: g.map });
      } else if (t === 'kind') {
        var cat = g.category ? g.category + ' · ' : '';
        out.push({ grp: 'kind', key: g.key, label: g.title || g.kind, sub: (g.custom ? 'custom copy · ' : '') + cat + g.kind, primary: words((g.title || '') + ' ' + g.kind), hay: hayOf([g.title, g.kind, g.category]), custom: !!g.custom });
      } else if (t === 'ai') {
        out.push({ grp: 'ai', key: g.key, label: g.title || g.file, sub: g.kind, primary: words((g.title || g.file) + ' ' + g.kind), hay: hayOf([g.title, g.file, g.kind]), custom: false });
      } else if (t === 'seq') {
        out.push({ grp: 'seq', key: g.key, label: g.title || g.file, sub: (g.folder || 'Sequence') + ' · ' + (g.file || ''), primary: words((g.title || '') + ' ' + (g.file || '')), hay: hayOf([g.title, g.file, g.folder]), custom: false });
      } else if (t === 'evflow') {
        out.push({ grp: 'evflow', key: g.key, label: g.title || g.file, sub: 'EventFlow · ' + (g.file || ''), primary: words((g.title || '') + ' ' + (g.file || '')), hay: hayOf([g.title, g.file]), custom: false });
      } else {
        var en = Object.keys(g.enemies || {}), c = g.counts || {};
        out.push({
          grp: 'map', key: g.key, label: logicName(g) + (g.room === null || g.room === undefined ? '' : '  · room ' + g.room),
          sub: g.map + ' · ' + (c.nodes || 0) + ' nodes' + (g.gates && g.gates.length ? ' · gate' : '') + (en.length ? ' · ' + en.slice(0, 3).join(', ') : ''),
          primary: words(logicName(g) + ' ' + (g.gates || []).join(' ') + ' ' + en.join(' ')), hay: hayOf([logicName(g), g.map, g.file, g.key].concat(g.gates || [], en)), custom: false, map: g.map
        });
        ['flags', 'events'].forEach(function (f) {   // only when the index entry carries them
          if (!Array.isArray(g[f])) return;
          g[f].forEach(function (x) { var s = typeof x === 'string' ? x : (x && (x.name || x.id)); if (s) out.push({ grp: f === 'flags' ? 'flag' : 'event', key: g.key, label: String(s), sub: g.map + ' · ' + logicName(g), primary: words(s), hay: hayOf([s]), custom: false }); });
        });
      }
    });
    Object.keys(src.maps || {}).forEach(function (m) {
      var n = src.maps[m] || {};
      out.push({ grp: 'maps', key: m, label: m, sub: (n.groups || 0) + ' groups', primary: words(m), hay: hayOf([m]), custom: false });
    });
    return out;
  }

  // ---- the ranking. A whole word of the title/name beats a start of a word, which beats a part of a word, which beats a match only
  // in the rest (the map name, the file, the key). A custom copy of a kind goes before the game's own kinds.
  function phraseScore(it, tk) {   // a quoted phrase: its words in a row in the title words (100). The rest of the entry is not searched: its fields run together, so a phrase would match across two of them.
    return (' ' + it.primary.join(' ') + ' ').indexOf(' ' + tk + ' ') >= 0 ? 100 : -1;
  }
  function tokenScore(it, tk) {
    if (tk.indexOf(' ') >= 0) return phraseScore(it, tk);
    if (it.primary.indexOf(tk) >= 0) return 100;
    for (var i = 0; i < it.primary.length; i++) if (it.primary[i].indexOf(tk) === 0) return 60;
    for (var j = 0; j < it.primary.length; j++) if (it.primary[j].indexOf(tk) >= 0) return 40;
    return it.hay.indexOf(tk) >= 0 ? 10 : -1;
  }
  function score(it, tks) {
    var sum = 0;
    for (var i = 0; i < tks.length; i++) { var s = tokenScore(it, tks[i]); if (s < 0) return -1; sum += s; }
    return sum / tks.length + (it.custom ? 5 : 0);
  }
  function search(q) {   // -> { grpId: [item sorted] } for the non-empty groups, plus the deep group from the node text read so far
    var pq = parse(q), tks = pq.pos, neg = pq.neg, res = {};
    if (!tks.length || !items) return res;
    var seen = {};
    items.forEach(function (it) {
      if (opts && opts.filter && !opts.filter(it)) return;   // the page's filters (the Filters popover)
      var s = score(it, tks); if (s < 0 || excluded(it.hay, neg)) return;
      (res[it.grp] = res[it.grp] || []).push({ it: it, s: s });
      if (it.grp === 'map') seen[it.key] = 1;
    });
    var deep = opts && opts.deep;
    if (deep) {
      (opts.source().groups || []).forEach(function (g) {
        if ((g.type && g.type !== 'map') || seen[g.key]) return;
        if (opts.filter && !opts.filter({ grp: 'deep', key: g.key })) return;
        var t = deep(g.key); if (!t) return;
        for (var i = 0; i < tks.length; i++) if (t.indexOf(tks[i]) < 0) return;
        for (var j = 0; j < neg.length; j++) if (t.indexOf(neg[j]) >= 0) return;
        (res.deep = res.deep || []).push({ it: { grp: 'deep', key: g.key, label: logicName(g) + (g.room === null || g.room === undefined ? '' : '  · room ' + g.room), sub: g.map }, s: 0 });
      });
    }
    Object.keys(res).forEach(function (k) { res[k].sort(function (a, b) { return b.s - a.s || (a.it.label < b.it.label ? -1 : a.it.label > b.it.label ? 1 : 0); }); });
    return res;
  }

  // ---- the panel
  function place() {
    var r = opts.input.getBoundingClientRect();
    panel.style.left = Math.max(4, r.left) + 'px'; panel.style.top = (r.bottom + 2) + 'px';
    panel.style.width = Math.min(window.innerWidth - 12, Math.max(560, r.width)) + 'px';
    panel.style.maxHeight = Math.max(160, window.innerHeight - r.bottom - 16) + 'px';
  }
  function render() {
    var res = search(lastQuery), keep = shownRows[active] ? shownRows[active].id : null;
    panel.replaceChildren(); shownRows = [];
    var any = false;
    GROUPS.forEach(function (g) {
      var list = res[g.id]; if (!list || !list.length) return;
      any = true;
      var open = !!expanded[g.id], n = open ? list.length : Math.min(PER, list.length);
      panel.appendChild(el('div', { class: 'pal-h', text: g.title + ' (' + list.length + ')' }));
      for (var i = 0; i < n; i++) addRow(list[i].it);
      if (list.length > PER) addRow({ grp: g.id, more: true, label: open ? 'show fewer' : 'show all ' + list.length, sub: '' });
    });
    if (!any) {
      var d = opts.deepState ? opts.deepState() : null;
      panel.appendChild(el('div', { class: 'pal-none', text: tokens(lastQuery).length ? 'Nothing matches' + (d && d.done < d.total ? ' yet (the node text is still being read: ' + d.done + ' of ' + d.total + ' maps)' : '') + '.' : 'Type to search kinds, AI graphs, map logic, maps and node text.' }));
    } else if (opts.deepState) {
      var ds = opts.deepState();
      if (ds && ds.started && ds.done < ds.total) panel.appendChild(el('div', { class: 'pal-none', text: 'Node text: ' + ds.done + ' of ' + ds.total + ' maps read so far.' }));
    }
    active = 0;
    for (var k = 0; k < shownRows.length; k++) if (keep && shownRows[k].id === keep) { active = k; break; }
    mark(false);
  }
  function addRow(it) {
    var id = it.grp + '|' + (it.more ? 'more' : it.key);
    var row = el('div', { class: 'pal-r' + (it.more ? ' pal-more' : '') + (it.custom ? ' pal-custom' : ''), role: 'option', 'data-id': id },
      el('span', { class: 'pal-l', text: it.label }), it.sub ? el('span', { class: 'pal-s', text: it.sub }) : null);
    var idx = shownRows.length;
    row.addEventListener('mousedown', function (e) { e.preventDefault(); });
    row.addEventListener('click', function () { active = idx; choose(); });
    row.addEventListener('mousemove', function () { if (active !== idx) { active = idx; mark(false); } });
    panel.appendChild(row); shownRows.push({ id: id, it: it, row: row });
  }
  function mark(scroll) {
    shownRows.forEach(function (r, i) { r.row.className = r.row.className.replace(/ pal-on/g, '') + (i === active ? ' pal-on' : ''); r.row.setAttribute('aria-selected', i === active ? 'true' : 'false'); });
    var r = shownRows[active]; if (r && scroll !== false && r.row.scrollIntoView) r.row.scrollIntoView({ block: 'nearest' });
  }
  function choose() {
    var r = shownRows[active]; if (!r) return;
    if (r.it.more) { expanded[r.it.grp] = !expanded[r.it.grp]; render(); return; }
    var it = r.it; close(); opts.pick({ grp: it.grp, key: it.key, label: it.label });
  }
  function open(q) {
    if (!opts) return;
    if (!items) items = build(opts.source());
    if (typeof q === 'string') { lastQuery = q; if (opts.input.value !== q) opts.input.value = q; } else lastQuery = opts.input.value;
    if (!isOpen) { expanded = {}; isOpen = true; panel.hidden = false; place(); }
    render();
  }
  function close() { if (!panel) return; isOpen = false; panel.hidden = true; }
  function refresh() { if (isOpen) { items = items || (opts ? build(opts.source()) : null); render(); } }   // the node text read so far grew

  function init(o) {
    opts = o; items = null;
    panel = el('div', { id: 'pal', role: 'listbox', hidden: 'hidden', 'aria-label': 'search results' });
    document.body.appendChild(panel);
    var inp = opts.input;
    inp.setAttribute('autocomplete', 'off'); inp.setAttribute('aria-controls', 'pal');
    inp.addEventListener('input', function () { if (inp.value.trim()) open(inp.value); else close(); });
    inp.addEventListener('focus', function () { if (inp.value.trim() && !isOpen) open(inp.value); });
    inp.addEventListener('keydown', function (e) {
      if (e.key === 'Escape') { if (isOpen) { close(); e.preventDefault(); } return; }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (!isOpen) { open(inp.value); return; }
        if (!shownRows.length) return;
        active = (active + (e.key === 'ArrowDown' ? 1 : -1) + shownRows.length) % shownRows.length; mark(true); return;
      }
      if (e.key === 'Enter' && isOpen) { e.preventDefault(); choose(); }
    });
    document.addEventListener('mousedown', function (e) { if (isOpen && e.target !== inp && !panel.contains(e.target)) close(); });
    window.addEventListener('resize', function () { if (isOpen) place(); });
    document.addEventListener('keydown', function (e) {   // "/" from anywhere but a field
      if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey) return;
      var t = e.target, tag = t && t.tagName ? t.tagName.toLowerCase() : '';
      if (tag === 'input' || tag === 'textarea' || tag === 'select' || (t && t.isContentEditable)) return;
      e.preventDefault(); inp.focus(); inp.select();
      if (inp.value.trim()) open(inp.value);
    });
  }

  window.Palette = { init: init, open: open, close: close, refresh: refresh, search: search, isOpen: function () { return isOpen; } };
})();
