import test from "node:test";
import assert from "node:assert/strict";

import { encode, load } from "../../../web/assets/js/colors_string.js";
import { color_request, state } from "../../../web/assets/js/store.js";

test("container cosmetics share strings preserve defaults, picks, and relative locks", async () => {
  const id = "container_pot_major_body";
  const cos = state.cosmetic;
  state.info = null;
  assert.equal(await encode(cos), "OOTRRC1-AAA");

  state.info = { color_parts: [
    { id: "hair" },
    { id, default_locked: true, default_color: "#112233" },
  ] };
  assert.deepEqual(color_request(cos), { colors: "off", color_parts: {} });
  assert.equal(await encode(cos), "OOTRRC1-AAA");

  const parts = { hair: "#abc123", [id]: "#123456" };
  const locks = { hair: true, [id]: false };
  const saved = await encode({ parts, locks, reroll: true, style: "shared" });
  assert.equal(await load(cos, saved), 0);
  assert.deepEqual(cos.parts, parts);
  assert.deepEqual(cos.locks, locks);
  assert.equal(cos.reroll, true);
  assert.equal(cos.style, "shared");

  assert.equal(await load(cos, "OOTRRC1-F9NlQAESDAmrDyoLmYQBAA"), 0);
  assert.deepEqual(cos.parts, parts);
  assert.deepEqual(cos.locks, locks);

  state.info = null;
  assert.equal(await load(cos, saved), 1);
  assert.deepEqual(cos.parts, {});
  assert.deepEqual(cos.locks, {});
});
