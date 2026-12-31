import assert from "node:assert/strict";
import { build_index, search } from "../../web/assets/js/search.js";

const schema = {
  settings: [
    { id: "enemy_gates", label: "Enemy Gates", tip: "Barriers block paths.", kind: "toggle", choices: [] },
    { id: "shuffle_entrances", label: "Shuffle Dungeon Entrances", tip: "", kind: "choice", choices: [{ id: "off", label: "Off" }] },
    { id: "plain_other", label: "Gates Elsewhere", tip: "", kind: "toggle", choices: [] },
  ],
};
const gate_note = "Cannot be used with shuffled overworld entrances.";
const er_note = "With Enemy Gates on, gates in front of dungeons are left out.";
const view = { label: "Dungeon Entrances", tip: "", opts: [{ label: "Off" }, { label: "On" }] };
const pages = [
  { id: "difficulty", label: "Difficulty", sections: [{ label: "Enemies", ids: ["enemy_gates", "plain_other"], notes: { enemy_gates: gate_note } }] },
  { id: "world", label: "World", sections: [{ label: "Entrances", ids: ["shuffle_entrances"], items: [{ id: "shuffle_entrances", view }], notes: { shuffle_entrances: er_note } }] },
];
const index = build_index(schema, pages, []);

const plain = search(index, "enemy gates").find((x) => x.id === "enemy_gates");
assert.equal(plain.always, gate_note, "feat: a plain row found by search carries its always-visible note");
const viewed = search(index, "dungeon entrances").find((x) => x.id === "shuffle_entrances");
assert.ok(viewed.view, "the dungeon entrances hit is a view row");
assert.equal(viewed.always, er_note, "feat: a view row found by search carries its always-visible note");
assert.equal(search(index, "elsewhere").find((x) => x.id === "plain_other").always, "", "a row with no note carries none");

console.log("search: notes carried for plain and view rows");
