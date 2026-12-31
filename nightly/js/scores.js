import { h } from "./dom.js";
import { effective, enabled } from "./rules.js";
import { state } from "./store.js";

const NS = "http://www.w3.org/2000/svg";
const DICE = [
  ["path", { fill: "#f2eff9", d: "M32 6 55 19 32 32 9 19Z" }],
  ["path", { fill: "#b9b0ca", d: "M8 22 31 35V58L8 45Z" }],
  ["path", { fill: "#e4deee", d: "M56 22 33 35V58L56 45Z" }],
  ["ellipse", { fill: "#e83b56", cx: 32, cy: 19, rx: 5.3, ry: 3.3 }],
  ["ellipse", { fill: "#4c3d6e", cx: 15, cy: 33, rx: 2.7, ry: 4.1 }],
  ["ellipse", { fill: "#4c3d6e", cx: 24.5, cy: 47, rx: 2.7, ry: 4.1 }],
  ["ellipse", { fill: "#4c3d6e", cx: 50, cy: 31.5, rx: 2.6, ry: 4 }],
  ["ellipse", { fill: "#4c3d6e", cx: 44.5, cy: 40, rx: 2.6, ry: 4 }],
  ["ellipse", { fill: "#4c3d6e", cx: 39, cy: 48.5, rx: 2.6, ry: 4 }],
];
const FLAME = [
  ["path", { fill: "#e5391a", d: "M32 5C36.5 14.5 43.5 22 45.2 30 47.6 27.6 49.2 24.4 50 21.5 53.4 28.4 54 37.8 50.2 46.2 46.4 54.4 39.8 58.4 32 58.4 24.2 58.4 17.6 54.4 13.8 46.2 10 37.8 10.6 28.4 14 21.5 14.8 24.4 16.4 27.6 18.8 30 20.5 22 27.5 14.5 32 5Z" }],
  ["path", { fill: "#ffbb24", d: "M32 19.5C36.2 27.2 42.8 34.2 42.4 43.4 42 51 37.6 55.8 32 55.8 26.4 55.8 22 51 21.6 43.4 21.2 34.2 27.8 27.2 32 19.5Z" }],
];

export const SCORES = [
  { id: "randomness", label: "Randomness", shapes: DICE, tiers: ["Default", "Mild", "Standard", "Spicy", "Chaos", "Maximum"] },
  { id: "difficulty", label: "Difficulty", shapes: FLAME, tiers: ["Vanilla", "Mild", "Spicy", "Brutal", "Nightmare", "Inferno"] },
];
const TOP = 999;
const TIER_TOPS = [0, 30, 70, 110, 159];

function svg(shapes) {
  const el = document.createElementNS(NS, "svg");
  el.setAttribute("viewBox", "0 0 64 64");
  el.setAttribute("aria-hidden", "true");
  for (const [tag, attrs] of shapes) {
    const x = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) x.setAttribute(k, String(v));
    el.append(x);
  }
  return el;
}

function pill(kind, text) {
  return h("span", { class: `score score-${kind.id}` }, svg(kind.shapes), h("span", null, text));
}

function between(a, b, at, id) {
  const from = a[id] || 0;
  const n = (at - a.at) * ((b[id] || 0) - from);
  const span = b.at - a.at;
  return from + Math.sign(n) * Math.floor((Math.abs(n) + Math.floor(span / 2)) / span);
}

function points(ps, v, id) {
  const i = ps.findIndex((p) => v <= p.at);
  if (i === 0) return ps[0][id] || 0;
  if (i < 0) return ps[ps.length - 1][id] || 0;
  return between(ps[i - 1], ps[i], v, id);
}

function score_of(s, v, id) {
  if (s.kind === "number") return points(s.scores, v, id);
  if (s.scores.unticked) return (s.scores.unticked[id] || 0) * s.default.filter((x) => !v.includes(x)).length;
  if (s.scores.each) return (s.scores.each[id] || 0) * v.length;
  return (s.scores[String(v)] || {})[id] || 0;
}

function most(s, id) {
  if (s.kind === "toggle") return score_of(s, !s.default, id);
  const all = s.kind === "number" ? s.scores : Object.values(s.scores);
  return Math.max(...all.map((x) => x[id] || 0));
}

function scaled(n, most) {
  return most > 0 ? Math.floor((Math.max(0, Math.min(most, n)) * TOP + Math.floor(most / 2)) / most) : 0;
}

export function totals(schema, vals, plando = false) {
  const eff = effective(schema, vals);
  const on = schema.settings.filter((s) => s.scores && enabled(s, eff));
  const calc = (id) => scaled(on.reduce((n, s) => n + score_of(s, eff[s.id], id), 0), schema.score_most[id]);
  return {
    randomness: plando ? 0 : eff.logic_rules === "no_logic" ? TOP : calc("randomness"),
    difficulty: eff.damage_taken === "god" ? 0 : calc("difficulty"),
  };
}

export function tier(kind, n) {
  const i = TIER_TOPS.findIndex((top) => n <= top);
  return kind.tiers[i < 0 ? TIER_TOPS.length : i];
}

export function most_added(schema, s) {
  if (!s.scores) return [];
  return SCORES.map((kind) => ({ kind, n: scaled(most(s, kind.id), schema.score_most[kind.id]) })).filter((x) => x.n > 0);
}

export function with_scores(s, content) {
  return () => {
    const added = state.cosmetic.flair ? most_added(state.schema, s) : [];
    return added.length ? [h("div", { class: "scores" }, added.map((x) => pill(x.kind, `+${x.n}`))), content()] : content();
  };
}

export function draw_totals(btn, vals = state.vals) {
  btn.hidden = !state.cosmetic.flair;
  if (btn.hidden) return;
  const n = totals(state.schema, vals, state.plando.length > 0);
  btn.replaceChildren(...SCORES.map((kind) => pill(kind, String(n[kind.id]))));
  btn.setAttribute("aria-label", SCORES.map((kind) => `${kind.label} ${n[kind.id]}`).join(", "));
}

export function totals_tip() {
  return [h("div", { class: "tiptext" }, "Shuffling more raises Randomness. Harder fights raise Difficulty.")];
}
