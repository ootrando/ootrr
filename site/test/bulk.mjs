import assert from "node:assert/strict";
import { bulk_set, effective, needs_met } from "../../web/assets/js/rules.js";

const tog = (id, deps = [], def = false) => ({ id, kind: "toggle", default: def, deps });
const schema = {
  settings: [
    tog("a"),
    tog("b", [{ on: "a", is: true }]),
    tog("c"),
    tog("x", [{ on: "c", is: false }]),
    { id: "m", kind: "multi", default: [], deps: [], choices: [{ id: "p" }, { id: "q" }] },
    { id: "n", kind: "number", default: 1, min: 0, max: 5, deps: [] },
  ],
};
const ids = ["a", "b", "c", "x", "m", "n"];

let r = bulk_set(schema, {}, ids, true);
let eff = effective(schema, r.vals);
assert.equal(eff.a, true);
assert.equal(eff.b, true);
assert.equal(eff.c, true);
assert.equal(eff.x, false);
assert.deepEqual(eff.m, ["p", "q"]);
assert.equal(eff.n, 1);
assert.deepEqual(r.skipped, ["x"]);

r = bulk_set(schema, r.vals, ids, false);
eff = effective(schema, r.vals);
assert.equal(eff.a, false);
assert.equal(eff.b, false);
assert.equal(eff.c, false);
assert.deepEqual(eff.m, []);
assert.deepEqual(r.skipped, []);

r = bulk_set(schema, {}, ["a", "zzz"], true);
assert.deepEqual(effective(schema, r.vals).a, true);
const lock = "starting_age!=adult|door_of_time_condition!=stones";
for (const age of ["child", "adult", "random"]) {
  for (const door of ["vanilla", "stones", "song", "open"]) {
    assert.equal(needs_met(lock, { starting_age: age, door_of_time_condition: door }), !(age === "adult" && door === "stones"), `${age} ${door}`);
  }
}
assert.equal(needs_met("door_of_time_condition!=vanilla", { door_of_time_condition: "vanilla" }), false);
assert.equal(needs_met("door_of_time_condition!=vanilla", { door_of_time_condition: "stones" }), true);
assert.equal(needs_met("starting_age=adult", { starting_age: "adult" }), true);
assert.equal(needs_met("starting_age=adult", { starting_age: "child" }), false);
assert.equal(needs_met("!skip_child_zelda", { skip_child_zelda: true }), false);
assert.equal(needs_met("!skip_child_zelda", { skip_child_zelda: false }), true);
assert.equal(needs_met("!skip_child_zelda", {}), true);
assert.equal(needs_met("plant_beans", { plant_beans: true }), true);
assert.equal(needs_met("plant_beans", { plant_beans: false }), false);
assert.equal(needs_met("plant_beans", {}), false);
console.log("bulk ok");
