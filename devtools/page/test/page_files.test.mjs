import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const pageDir = path.resolve(here, "..");

function problems(dir) {
  const out = [];
  const html = fs.readFileSync(path.join(dir, "index.html"), "utf8");
  const seen = new Map();
  const names = html.split('src="').slice(1).map((s) => s.split('"')[0]);
  for (const f of names) {
    const file = path.join(dir, f);
    if (!fs.existsSync(file)) {
      out.push(`missing ${f}`);
      continue;
    }
    for (const l of fs.readFileSync(file, "utf8").split(/\r?\n/)) {
      const m = /^(?:async )?function ([A-Za-z0-9_$]+)\(/.exec(l);
      if (!m) continue;
      if (seen.has(m[1])) out.push(`${m[1]} again in ${f}, first in ${seen.get(m[1])}`);
      else seen.set(m[1], f);
    }
  }
  return { out, names, seen };
}

function copy(extra) {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), "page-files-"));
  fs.cpSync(pageDir, d, { recursive: true, filter: (s) => !s.includes(`${path.sep}test`) });
  extra(d);
  return d;
}

test("feat: no two of the page's scripts name a function alike", () => {
  const r = problems(pageDir);
  assert.deepEqual(r.out, []);
  assert.ok(r.seen.has("poll"));
});

test("feat: the page holds every file it names", () => {
  const r = problems(pageDir);
  assert.equal(r.names.length, 38);
  assert.ok(r.names.includes("dom.js"));
  assert.ok(r.names.includes("table.js"));
  assert.ok(r.names.includes("human.js"));
  assert.ok(r.names.includes("lighting.js"));
  assert.ok(r.names.includes("files.js"));
  assert.deepEqual(r.out.filter((x) => x.startsWith("missing")), []);
});

test("feat: a duplicate function in two scripts is caught", () => {
  const d = copy((d) => {
    fs.appendFileSync(path.join(d, "scale.js"), "\nfunction poll() {}\n");
  });
  const r = problems(d);
  assert.ok(r.out.some((x) => x.startsWith("poll again in")), r.out.join());
});

test("feat: a script the page names but the folder lacks is caught", () => {
  const d = copy((d) => fs.rmSync(path.join(d, "scale.js")));
  assert.deepEqual(problems(d).out, ["missing scale.js"]);
});
