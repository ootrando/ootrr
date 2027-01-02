import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

function load() {
  const window = {};
  vm.runInNewContext(fs.readFileSync(path.resolve(here, "..", "flights.js"), "utf8"), { window, $: () => null, location: { hash: "" }, URLSearchParams });
  return window.OwlFlights;
}
const plain = (v) => JSON.parse(JSON.stringify(v));
const sample = (f, x) => ({ f, owl: { pos: [x, 0, 0], rot: [0, 0, 0] }, link: { pos: [x, -1, 0] }, camera: { pos: [x, 2, 5], look: [x, 0, 0], fov: 0.6, twist: 0 }, speed: 0.2, gradient_deg: 0 });

test("feat: waypoints are read with commas, spaces or brackets, and a bad line is named", () => {
  const o = load();
  assert.deepEqual(plain(o.parse("1, 2, 3\n\n-4.5 5 6\n[7,8,9],\n(1, 2, 3)")), [[1, 2, 3], [-4.5, 5, 6], [7, 8, 9], [1, 2, 3]]);
  assert.throws(() => o.parse("1, 2, 3\n4, 5"), /line 2/);
  assert.throws(() => o.parse("1, 2, x"), /line 1/);
});

test("feat: a frame between samples is blended, and the cut between two shots is not", () => {
  const o = load();
  const f = { cut: 3, samples: [sample(0, 0), sample(2, 4), sample(3, 100), sample(4, 102)] };
  assert.equal(o.sample(f, 1).owl.pos[0], 2);
  assert.equal(o.sample(f, 2.5).owl.pos[0], 4);
  assert.equal(o.sample(f, 3.5).camera.pos[0], 101);
  assert.equal(o.sample(f, 4).owl.pos[0], 102);
});

test("feat: the cutscene view looks from the camera to its target with a level right side", () => {
  const v = plain(load().axes({ pos: [0, 0, 5], look: [0, 0, 0], fov: 0.6, twist: 0 }));
  const near = (a, b) => a.forEach((x, i) => assert.ok(Math.abs(x - b[i]) < 1e-9, `${a} ${b}`));
  near(v.f, [0, 0, -1]); near(v.r, [1, 0, 0]); near(v.u, [0, 1, 0]);
  assert.equal(v.fov, 0.6);
});

test("feat: a climb, a level glide, a dive and too much speed have their own colours", () => {
  const o = load(), c = (s, p) => plain(o.colour(s, p, 0.45));
  const [up, flat, down] = [45, 0, -45].map((g) => c({ gradient_deg: g, speed: 0.3 }, "gradient"));
  assert.ok(up[0] > up[2] && flat[1] > flat[0] && down[2] > down[1]);
  assert.deepEqual(c({ gradient_deg: 0, speed: 0.5 }, "speed"), [255, 70, 70]);
  assert.notDeepEqual(c({ gradient_deg: 0, speed: 0.44 }, "speed"), [255, 70, 70]);
});
