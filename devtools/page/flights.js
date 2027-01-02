"use strict";
const OWL = { open: false, list: [], top: 0.45, sel: "", at: 0, play: false, last: 0, pov: false, paint: "gradient", busy: false, seq: 0, said: null, notes: [], geo: null, ui: null, draft: { text: "", kind: "exit", label: "", lift: 10 } };
const OWL_FPS = 60;
const OWL_WIDE = 0.35;
const OWL_CAMERA_COLOUR = "#ff7ad9";
const OWL_LINK_COLOUR = "#e8f0ff";

const owlFlight = () => OWL.list.find(f => f.id === OWL.sel) || null;
const owlLimit = (f, s) => f.cut !== null && s.f >= f.cut ? Math.max(OWL.top, s.speed) : OWL.top;
const owlShown =() => { const f = owlFlight(); return f && OWL.open && S.map && S.map.name === f.map ? f : null; };

function owlParse(text) {
  const out = [];
  String(text).split(/\r?\n/).forEach((raw, i) => {
    const line = raw.trim().replace(/^[[(]\s*|\s*[\])],?$/g, "");
    if (!line) return;
    const v = line.split(/[\s,]+/).filter(Boolean).map(Number);
    if (v.length !== 3 || !v.every(Number.isFinite)) throw new Error(`line ${i + 1} is not x, y, z: ${raw.trim()}`);
    out.push(v);
  });
  return out;
}

function owlMix(a, b, t) {
  return a.map((v, i) => v + (b[i] - v) * t);
}

function owlColour(s, paint, top) {
  const good = [80, 210, 120];
  if (paint === "speed") return s.speed > top + 0.005 ? [255, 70, 70] : owlMix([70, 110, 255], good, Math.min(1, s.speed / top));
  const t = Math.max(-1, Math.min(1, s.gradient_deg / 45));
  return t >= 0 ? owlMix(good, [255, 170, 40], t) : owlMix(good, [110, 90, 255], -t);
}

function owlSample(f, at) {
  const s = f.samples;
  let lo = 0, hi = s.length - 1;
  while (lo < hi) { const m = (lo + hi + 1) >> 1; if (s[m].f <= at) lo = m; else hi = m - 1; }
  const a = s[lo], b = s[lo + 1];
  if (!b || a.f === at || b.f === f.cut) return a;
  const t = (at - a.f) / (b.f - a.f), mix = (x, y) => x + (y - x) * t;
  return { f: at, owl: { pos: owlMix(a.owl.pos, b.owl.pos, t), rot: owlMix(a.owl.rot, b.owl.rot, t) }, link: { pos: owlMix(a.link.pos, b.link.pos, t) },
    camera: { pos: owlMix(a.camera.pos, b.camera.pos, t), look: owlMix(a.camera.look, b.camera.look, t), fov: mix(a.camera.fov, b.camera.fov), twist: mix(a.camera.twist, b.camera.twist) },
    speed: b.speed, gradient_deg: b.gradient_deg };
}

function owlAxes(c) {
  const unit = v => { const n = Math.hypot(...v) || 1; return v.map(x => x / n); };
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const f = unit(c.look.map((v, i) => v - c.pos[i])), side = cross(f, [0, 1, 0]);
  const r0 = Math.hypot(...side) > 1e-6 ? unit(side) : [1, 0, 0], u0 = cross(r0, f), cs = Math.cos(c.twist), sn = Math.sin(c.twist);
  return { e: c.pos, f, r: r0.map((v, i) => v * cs + u0[i] * sn), u: u0.map((v, i) => v * cs - r0[i] * sn), fov: c.fov };
}

function owlView() {
  const f = OWL.pov ? owlShown() : null;
  return f ? owlAxes(owlSample(f, OWL.at).camera) : null;
}

function owlBuild(f) {
  const face = { p: [], c: [] }, thin = { p: [], c: [] }, s = f.samples;
  const put = (g, p, c) => { g.p.push(...p); g.c.push(c[0], c[1], c[2], 255); };
  const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
  const link = rgb(OWL_LINK_COLOUR), cam = rgb(OWL_CAMERA_COLOUR);
  for (let i = 1; i < s.length; i++) {
    if (s[i].f === f.cut) continue;
    const a = s[i - 1], b = s[i], ca = owlColour(a, OWL.paint, owlLimit(f, a)), cb = owlColour(b, OWL.paint, owlLimit(f, b));
    const d = sub(b.owl.pos, a.owl.pos), n = Math.hypot(d[0], d[2]);
    const flat = n > 1e-6 ? [d[2] / n * OWL_WIDE, 0, -d[0] / n * OWL_WIDE] : [OWL_WIDE, 0, 0];
    for (const w of [flat, [0, OWL_WIDE, 0]]) {
      const q = [[add(a.owl.pos, w, 1), ca], [add(a.owl.pos, w, -1), ca], [add(b.owl.pos, w, 1), cb], [add(b.owl.pos, w, -1), cb]];
      for (const k of [0, 1, 2, 2, 1, 3]) put(face, ...q[k]);
    }
    put(thin, a.link.pos, link); put(thin, b.link.pos, link);
    put(thin, a.camera.pos, cam); put(thin, b.camera.pos, cam);
  }
  return { face, thin };
}

function owlUpload(set, g) {
  gl.bindBuffer(gl.ARRAY_BUFFER, set.pos); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(g.p), gl.DYNAMIC_DRAW);
  gl.bindBuffer(gl.ARRAY_BUFFER, set.col); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(g.c), gl.DYNAMIC_DRAW);
  set.n = g.p.length / 3;
}

function owlFrustum(c) {
  const F = owlAxes(c), far = 5, h = Math.tan(c.fov / 2) * far, w = h * 16 / 9, out = { p: [], c: [] };
  const at = (x, y) => add(add(add(F.e, F.f, far), F.r, x * w), F.u, y * h), k = [at(-1, -1), at(1, -1), at(1, 1), at(-1, 1)];
  const seg = (a, b) => { out.p.push(...a, ...b); out.c.push(255, 122, 217, 255, 255, 122, 217, 255); };
  k.forEach((p, i) => { seg(F.e, p); seg(p, k[(i + 1) % 4]); });
  seg(c.pos, c.look);
  return out;
}

function owlLines(F) {
  const f = owlShown();
  if (!f) return;
  const g = OWL.geo || (OWL.geo = { face: pointSet(), thin: pointSet(), eye: pointSet(), of: null, paint: "" });
  if (g.of !== f || g.paint !== OWL.paint) { const b = owlBuild(f); owlUpload(g.face, b.face); owlUpload(g.thin, b.thin); g.of = f; g.paint = OWL.paint; }
  if (!OWL.pov) owlUpload(g.eye, owlFrustum(owlSample(f, OWL.at).camera));
  gl.useProgram(PB.p); gl.uniformMatrix4fv(PB.m, false, F.m); gl.uniform3fv(PB.e, F.e);
  gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
  for (const [set, shape, alpha] of OWL.pov ? [] : [[g.face, gl.TRIANGLES, 1], [g.thin, gl.LINES, 0.75], [g.eye, gl.LINES, 1]]) {
    if (!set.n) continue;
    gl.bindVertexArray(set.vao);
    gl.disable(gl.DEPTH_TEST); gl.depthMask(false); gl.uniform1f(PB.alpha, alpha * 0.3); gl.drawArrays(shape, 0, set.n);
    gl.enable(gl.DEPTH_TEST); gl.depthMask(true); gl.uniform1f(PB.alpha, alpha); gl.drawArrays(shape, 0, set.n);
  }
  gl.disable(gl.BLEND);
}

function owlWaypoints() {
  try { return owlParse(OWL.draft.text); } catch { return []; }
}

function owlMarks(F, c) {
  if (!OWL.open || !S.map) return;
  const z = devicePixelRatio, f = owlShown();
  const dot = (p, r, fill, text) => {
    const q = project(F, p); if (!q) return;
    c.beginPath(); c.arc(q[0], q[1], r * z, 0, 7); c.fillStyle = fill; c.fill(); c.lineWidth = 1.5 * z; c.strokeStyle = "#0b0f15"; c.stroke();
    if (text) { c.fillStyle = "#0b0f15"; c.fillText(text, q[0], q[1]); }
  };
  c.save(); c.font = `bold ${11 * z}px system-ui, sans-serif`; c.textAlign = "center"; c.textBaseline = "middle";
  if (f && f.clearance) for (const h of f.clearance.hits) if (!h.grounded) dot(h.at, 6, "#ff3b3b");
  if (!OWL.pov) owlWaypoints().forEach((p, i) => dot(p, 9, "#ffd23f", String(i + 1)));
  if (f) {
    const s = owlSample(f, OWL.at);
    dot(s.owl.pos, 8, "#ffb347", "O"); dot(s.link.pos, 7, "#6fe07f", "L");
    if (!OWL.pov) dot(s.camera.pos, 8, OWL_CAMERA_COLOUR, "C");
  }
  c.restore();
}

function owlFocus(f) {
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (const s of f.samples) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], s.owl.pos[k]); hi[k] = Math.max(hi[k], s.owl.pos[k]); }
  return { mode: "orbit", t: lo.map((v, k) => (v + hi[k]) / 2), d: Math.max(20, Math.hypot(...hi.map((v, k) => v - lo[k])) * 1.1), yaw: 0.6, pitch: -0.7 };
}

async function owlLoad() {
  const r = await get("/api/flights");
  const mine = OWL.list.filter(f => f.unsaved && !r.flights.some(x => x.id === f.id));
  OWL.list = r.flights.concat(mine); OWL.top = r.top_speed; OWL.notes = r.notes;
}

async function owlCheck(f) {
  if (f.clearance || f.checking) return;
  f.checking = true;
  try { f.clearance = (await get("/api/flights/clearance?id=" + encodeURIComponent(f.id))).clearance; } catch (e) { f.checkWhy = e.message; }
  f.checking = false;
  owlRead(); touch();
}

async function owlSelect(id, view) {
  const f = OWL.list.find(x => x.id === id);
  OWL.sel = f ? id : ""; OWL.at = 0; OWL.play = false;
  if (f && f.waypoints.length) Object.assign(OWL.draft, { text: f.waypoints.map(p => p.join(", ")).join("\n"), kind: f.kind, label: f.label });
  if (!f) OWL.pov = false;
  owlShow(); changed();
  if (!f) return;
  owlCheck(f);
  if (S.map && S.map.name === f.map) {
    if (!OWL.keepView) { Object.assign(S, view || owlFocus(f)); modeShow(); changed(); }
  } else await openMap(f.map, view || owlFocus(f));
}

async function owlSend(save, replace) {
  if (OWL.busy) return;
  let way;
  try { way = owlParse(OWL.draft.text); } catch (e) { OWL.said = { text: e.message, bad: true }; owlShow(); return; }
  if (!S.map) { OWL.said = { text: "Open the map this flight is for first.", bad: true }; owlShow(); return; }
  if (way.length < 2) { OWL.said = { text: "Give at least 2 waypoints.", bad: true }; owlShow(); return; }
  const body = { map: S.map.name, kind: OWL.draft.kind, label: OWL.draft.label.trim(), waypoints: way };
  if (replace) body.replace = true;
  OWL.busy = true; OWL.said = { text: save ? "Saving..." : "Making the path..." }; owlShow();
  let again = false;
  try {
    const f = await post(save ? "/api/flights/save" : "/api/flights/preview", body);
    const was = OWL.list.findIndex(x => x.id === f.id);
    f.unsaved = !save;
    if (was < 0) OWL.list.push(f); else OWL.list[was] = f;
    OWL.said = { text: save ? "Draft saved." : "Preview ready. It is not saved yet." };
    OWL.busy = false; OWL.keepView = true;
    try { await owlSelect(f.id); } finally { OWL.keepView = false; }
  } catch (e) {
    again = save && !replace && /already saved/.test(e.message);
    OWL.said = { text: e.message, bad: true };
  }
  OWL.busy = false; owlShow();
  if (again && confirm(`${OWL.said.text}. Replace it?`)) await owlSend(true, true);
}

function owlAddPoint() {
  const lift = Number(OWL.draft.lift) || 0;
  const p = S.ground ? [S.ground[0], S.ground[1] + lift, S.ground[2]] : S.t;
  const line = Array.from(p, v => v.toFixed(2)).join(", "), t = OWL.draft.text.replace(/\s+$/, "");
  OWL.draft.text = t ? `${t}\n${line}` : line;
  if (OWL.ui) OWL.ui.text.value = OWL.draft.text;
  touch();
}

function owlClear(f) {
  if (f.checkWhy) return ["Not checked: " + f.checkWhy, "warn"];
  const c = f.clearance;
  if (!c) return ["checking...", "soft"];
  const hits = c.hits.filter(h => !h.grounded), low = c.low.filter(r => !r.grounded);
  const span = r => `${r.who} ${r.from === r.to ? r.from : `${r.from}-${r.to}`} (${r.least.toFixed(1)} m)`;
  if (hits.length) return [`${hits.length} terrain hits: ${[...new Set(hits.map(h => h.who))].join(", ")}, first at frame ${Math.min(...hits.map(h => h.frame))}`, "warn"];
  if (low.length) return [`Closer than ${c.limit} m at frames: ${low.slice(0, 5).map(span).join("; ")}${low.length > 5 ? `; ${low.length - 5} more` : ""}`, "warn"];
  return ["Clear", "ok"];
}

function owlRead() {
  const ui = OWL.ui, f = owlFlight();
  if (!ui || !OWL.open || !f || !ui.stats) return;
  const s = owlSample(f, OWL.at), m = f.metrics, fast = (v, top = OWL.top) => v > top + 0.005 ? "warn" : "ok", deg = v => `${v > 0 ? "+" : ""}${v.toFixed(1)}\u00b0`;
  const [text, cls] = owlClear(f), c = f.clearance, least = who => c && c[who] ? `${who} ${c[who].least_ground.toFixed(1)} m` : "";
  const rows = [
    ["Distance", `${m.length.toFixed(1)} m`], ["Duration", `${f.frames} frames, ${(f.frames / OWL_FPS).toFixed(1)} s`],
    ["Peak speed", `${m.max_speed.toFixed(3)} u/f`, fast(m.max_speed)], ["Average speed", `${m.avg_speed.toFixed(3)} u/f`], ["Speed now", `${s.speed.toFixed(3)} u/f`, fast(s.speed, owlLimit(f, s))],
    ["Gradient range", `${deg(m.min_gradient_deg)} to ${deg(m.max_gradient_deg)}`], ["Gradient now", deg(s.gradient_deg)],
    ["Terrain", text, cls], ["Least height", ["owl", "link", "camera"].map(least).filter(Boolean).join(", ") || "not known"],
  ];
  ui.stats.replaceChildren(...rows.flatMap(([k, v, cl]) => [el("span", { className: "soft", textContent: k }), el("span", { className: cl || "", textContent: v })]));
  ui.notes.replaceChildren(...[...f.warnings, ...(c ? c.notes : [])].map(t => el("div", { className: "warn", textContent: t })));
  ui.slider.value = String(Math.round(OWL.at)); ui.frame.textContent = `Frame ${Math.round(OWL.at)} of ${f.frames - 1}`;
  ui.play.textContent = OWL.play ? "Pause" : "Play";
}

function owlTick(now) {
  if (!OWL.play) return;
  const f = owlShown();
  if (!f) { OWL.play = false; owlRead(); return; }
  OWL.at = Math.min(f.frames - 1, OWL.at + Math.min(0.1, (now - OWL.last) / 1000) * OWL_FPS); OWL.last = now;
  if (OWL.at >= f.frames - 1) OWL.play = false;
  owlRead(); touch();
  if (OWL.play) requestAnimationFrame(owlTick);
}

function owlPlay() {
  const f = owlShown();
  if (!f) return;
  OWL.play = !OWL.play;
  if (OWL.play) { if (OWL.at >= f.frames - 1) OWL.at = 0; OWL.last = performance.now(); requestAnimationFrame(owlTick); }
  owlRead();
}

function owlPlayer(f) {
  const ui = OWL.ui, key = OWL.paint === "speed" ? "linear-gradient(90deg, #466eff, #50d278 90%, #ff4646 90%)" : "linear-gradient(90deg, #6e5aff, #50d278, #ffaa28)";
  ui.slider = el("input", { type: "range", min: "0", max: String(f.frames - 1), step: "1", oninput: () => { OWL.play = false; OWL.at = Number(ui.slider.value); owlRead(); touch(); } });
  ui.slider.setAttribute("aria-label", "Frame");
  ui.frame = el("span", { className: "soft" }); ui.play = el("button", { onclick: owlPlay }); ui.stats = el("div", { className: "owl-dl" }); ui.notes = el("div");
  const pov = el("input", { type: "checkbox", checked: OWL.pov, onchange: () => { OWL.pov = pov.checked; touch(); } });
  const paint = el("select", { onchange: () => { OWL.paint = paint.value; owlShow(); touch(); } }, el("option", { value: "gradient", textContent: "Colour by gradient" }), el("option", { value: "speed", textContent: "Colour by speed" }));
  paint.value = OWL.paint;
  const ends = OWL.paint === "speed" ? ["slow", `${OWL.top} u/f`, "too fast"] : ["dive 45\u00b0", "level", "climb 45\u00b0"];
  return el("section", {}, ui.slider, el("div", { className: "row" }, ui.play, ui.frame), el("label", {}, pov, "Cutscene Camera POV"), paint,
    el("div", { className: "owl-key", style: `background:${key}` }), el("div", { className: "row soft", style: "justify-content:space-between;margin-top:2px" }, ...ends.map(t => el("span", { textContent: t }))), ui.stats, ui.notes);
}

function owlMaker() {
  const ui = OWL.ui, d = OWL.draft;
  ui.text = el("textarea", { value: d.text, placeholder: "x, y, z", spellcheck: false, oninput: () => { d.text = ui.text.value; touch(); } });
  ui.text.setAttribute("aria-label", "Waypoints, one per line");
  const kind = el("select", { onchange: () => { d.kind = kind.value; } }, el("option", { value: "exit", textContent: "Exit flight" }), el("option", { value: "landing", textContent: "Landing drop-off" }));
  kind.value = d.kind;
  const label = el("input", { type: "text", value: d.label, placeholder: "Route name", maxLength: 60, oninput: () => { d.label = label.value; } });
  const lift = el("input", { type: "number", value: String(d.lift), step: "1", style: "width:64px", oninput: () => { d.lift = lift.value; } });
  const b = (textContent, onclick) => el("button", { textContent, onclick, disabled: OWL.busy });
  return el("section", {}, el("h3", { textContent: "New path" }), el("div", { className: "soft", textContent: "One owl position per line, on the open map. A landing ends where the owl lets go." }), ui.text,
    el("div", { className: "row" }, b("Add current map cursor / camera target", owlAddPoint)),
    el("label", { title: "Added to the ground point you clicked. A camera target is used as it is." }, "Height above clicked ground", lift, "m"), kind, label,
    el("div", { className: "row" }, b("Preview Path", () => owlSend(false)), b("Save Draft", () => owlSend(true))),
    OWL.said ? el("div", { className: OWL.said.bad ? "warn" : "soft", textContent: OWL.said.text }) : "");
}

function owlShow() {
  const btn = $("owl-btn"), panel = $("owl-panel");
  if (!btn || !panel) return;
  btn.classList.toggle("on", OWL.open); panel.className = OWL.open ? "open" : "";
  if (!OWL.open) return;
  const keep = panel.scrollTop, f = owlFlight();
  OWL.ui = {};
  const pick = el("select", { onchange: () => owlSelect(pick.value).catch(e => { OWL.said = { text: e.message, bad: true }; owlShow(); }) }, el("option", { value: "", textContent: "Choose a flight" }),
    ...OWL.list.map(x => el("option", { value: x.id, textContent: `${x.label} (${x.kind}${x.unsaved ? ", not saved" : x.vanilla ? "" : ", draft"})` })));
  pick.value = OWL.sel; pick.setAttribute("aria-label", "Flight");
  panel.replaceChildren(el("h3", { textContent: "Owl Flights" }), pick, ...OWL.notes.map(t => el("div", { className: "warn", textContent: t })), ...(f ? [owlPlayer(f)] : []), owlMaker());
  owlRead(); panel.scrollTop = keep;
}

async function owlOpen(on, fromHash) {
  OWL.open = on; OWL.play = false; if (!on) OWL.pov = false;
  owlShow(); if (!fromHash) changed();
  if (!on || OWL.list.some(f => f.vanilla)) return;
  try { await owlLoad(); } catch (e) { OWL.said = { text: "The flights can't be read: " + e.message, bad: true }; }
  owlShow();
}

function owlHashWant() {
  return new URLSearchParams(location.hash.slice(1)).get("flight") || "";
}

async function owlApplyHash(h) {
  const id = owlHashWant();
  if (!id) {
    await owlSelect("");
    if (h.map && (!S.map || S.map.name !== h.map)) await openMap(h.map, h.view);
    else if (h.view) { Object.assign(S, h.view); modeShow(); changed(); }
    return;
  }
  await owlOpen(true, true);
  if (OWL.list.some(f => f.id === id)) return owlSelect(id, h.view);
  OWL.said = OWL.said || { text: `There is no flight ${id}.`, bad: true }; owlShow();
  if (h.map && (!S.map || S.map.name !== h.map)) await openMap(h.map, h.view);
}

window.OwlFlights = {
  view: owlView, drawLines: owlLines, drawMarks: owlMarks, applyHash: owlApplyHash,
  wants: () => { const id = owlHashWant(); return id ? !(OWL.open && id === OWL.sel) : !!(OWL.open && OWL.sel && !owlFlight()?.unsaved); },
  hashId: () => { const f = owlShown(); return f && !f.unsaved ? f.id : ""; },
  parse: owlParse, sample: owlSample, axes: owlAxes, colour: owlColour,
};
if ($("owl-btn")) $("owl-btn").addEventListener("click", () => owlOpen(!OWL.open));
