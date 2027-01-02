import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";

const pageDir = path.resolve(import.meta.dirname, "..");

function loadHuman() {
  const code = fs.readFileSync(path.join(pageDir, "human.js"), "utf8");
  const ctx = { window: {}, document: { createElement: tag => ({ tag, className: "", textContent: "", children: [], append(...ks) { this.children.push(...ks); }, appendChild(k) { this.children.push(k); return k; } }) } };
  vm.runInNewContext(code, ctx);
  return ctx.window.HumanNames;
}

test("feat: HumanNames formats maps, actors, fields, units, materials, textures, and pills", () => {
  const H = loadHuman();
  assert.equal(H.map("KokiriForest_Child"), "Kokiri Forest (Child)");
  assert.equal(H.map("BottomOfTheWell_MQ"), "Bottom of the Well (MQ)");
  assert.equal(H.map("InsideJabuJabuBelly"), "Inside Jabu-Jabu's Belly");
  assert.equal(H.field("SpeedMps"), "Speed m/s");
  assert.equal(H.field("albedo_color"), "Albedo color");
  assert.equal(H.field("0x1a2b3c4d"), "0x1a2b3c4d");
  assert.equal(H.unit("SpeedMps"), "m/s");
  assert.equal(H.unit("SightRange"), "m");
  assert.equal(H.unit("TurnAngle"), "°");
  assert.equal(H.actorFallback("Obj_Heart_Piece"), "Heart Piece");
  assert.equal(H.material("Mt_Body"), "Body");
  assert.equal(H.material("Mt_Eye_00"), "Eye 00");
  assert.equal(H.texture("Enemy_LikeLike_Alb"), "Like Like (Albedo)");
  assert.equal(H.texture("Enemy_Stalfos_Nrm"), "Stalfos (Normal)");
  assert.equal(H.scope("dream_world"), "Dream World");
  assert.equal(H.origin("hand"), "Hand-placed");
  assert.equal(H.status("needs_fix"), "Needs fix");
  const fold = H.engineFold([["Engine class", "BoolSelector"], ["Empty", ""]], "Engine details");
  assert.equal(fold.tag, "details");
  assert.equal(fold.children[0].textContent, "Engine details");
  assert.equal(fold.children[1].children.length, 1);
});
