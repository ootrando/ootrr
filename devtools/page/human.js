(function () {
  "use strict";
  const MAP_TAGS = { Child: "Child", Adult: "Adult", MQ: "MQ", Alternative: "Alt", Static: "Static", Dynamic: "Dynamic" };
  const SMALL = new Set(["Of", "The", "And", "In", "To"]);
  const MAP_OVERRIDES = {
    InsideJabuJabuBelly: "Inside Jabu-Jabu's Belly",
    InsideGanonCastle: "Ganon's Castle",
    GanonTower: "Ganon's Tower",
    GanonCastleExterior: "Ganon's Castle Exterior",
    ZorasDomain: "Zora's Domain",
    ZoraDomain: "Zora's Domain",
    ZorasFountain: "Zora's Fountain",
    ZoraFountain: "Zora's Fountain",
    ZorasRiver: "Zora's River",
    ZoraRiver: "Zora's River",
    LinkHouse: "Link's House",
    LinksHouse: "Link's House",
    DodongoCavern: "Dodongo's Cavern",
    DodongosCavern: "Dodongo's Cavern",
    DekuTree: "Inside the Deku Tree",
    BottomOfTheWell: "Bottom of the Well",
    TempleOfTime: "Temple of Time",
    ChamberOfSages: "Chamber of Sages",
    GerudoTrainingGround: "Gerudo Training Ground",
    LonLonRanch: "Lon Lon Ranch",
    DeathMountainTrail: "Death Mountain Trail",
    DeathMountainCrater: "Death Mountain Crater"
  };
  const EXPAND = {
    Mps: "m/s", Deg: "deg", Rad: "rad", Dist: "distance", Pos: "position", Rot: "rotation",
    Vel: "velocity", Dir: "direction", Dmg: "damage", Anim: "animation", Anm: "animation",
    AS: "animation", BB: "blackboard", Cct: "character", F32: "number", S32: "integer",
    Param: "param", Max: "max", Min: "min", Sec: "seconds", Num: "count", Info: "info",
    Obj: "object", Tg: "target", H: "horizontal", V: "vertical"
  };
  const TEX_SUFFIXES = [
    ["_Alb", "Albedo"], ["_Nrm", "Normal"], ["_Rgh", "Roughness"], ["_Emm", "Emissive"],
    ["_Emi", "Emissive"], ["_Mtl", "Metallic"], ["_Msk", "Mask"], ["_Ao", "AO"], ["_Spm", "Specular"]
  ];
  const ORIGIN_LABELS = {
    vanilla: "Vanilla",
    special: "Special",
    hand: "Hand-placed",
    generated: "Generated",
    fill: "Fill",
    preview: "Preview"
  };
  const SCOPE_LABELS = {
    enemy: "Enemy",
    boss: "Boss",
    miniboss: "Miniboss",
    mimic: "Mimic",
    ordinary: "Ordinary",
    dream_world: "Dream World",
    gold_skulltula: "Gold Skulltula",
    gold_skulltulas: "Gold Skulltulas",
    scrub: "Scrub",
    "named-exception": "Named exception"
  };
  const STATUS_LABELS = {
    needs_fix: "Needs fix",
    auto_captured: "Auto-captured",
    out_of_scope: "Out of scope",
    needs_work: "Needs work"
  };

  function splitWords(key) {
    const s = String(key || "");
    const words = [];
    let cur = "";
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      if (ch === "_" || ch === "-" || ch === "." || ch === " ") {
        if (cur) { words.push(cur); cur = ""; }
        continue;
      }
      const prev = i > 0 ? s[i - 1] : "";
      const next = i + 1 < s.length ? s[i + 1] : "";
      const isUp = ch >= "A" && ch <= "Z";
      const isLow = ch >= "a" && ch <= "z";
      const isDig = ch >= "0" && ch <= "9";
      const prevUp = prev >= "A" && prev <= "Z";
      const prevLow = prev >= "a" && prev <= "z";
      const prevDig = prev >= "0" && prev <= "9";
      const nextLow = next >= "a" && next <= "z";
      const split = cur && (
        (isUp && prevLow) ||
        (isUp && prevUp && nextLow) ||
        (isDig && (prevUp || prevLow) && cur !== "F" && cur !== "S" && cur !== "Vec" && cur !== "U") ||
        ((isUp || isLow) && prevDig && cur !== "3D" && cur !== "2D")
      );
      if (split) { words.push(cur); cur = ""; }
      cur += ch;
    }
    if (cur) words.push(cur);
    return words;
  }

  function titleWords(s) {
    return splitWords(s)
      .map((w, i) => (i > 0 && SMALL.has(w) ? w.toLowerCase() : w))
      .join(" ");
  }

  function field(key) {
    const s = String(key || "").trim();
    if (!s) return "";
    if (/^0x[0-9a-fA-F]+$/.test(s)) return s;
    const raw = splitWords(s);
    if (!raw.length) return s;
    return raw.map((w, i) => {
      const exp = EXPAND[w] || w;
      const isAcro = exp === w && /^[A-Z0-9]{1,3}$/.test(w);
      if (i === 0) {
        if (isAcro) return w;
        return exp.charAt(0).toUpperCase() + exp.slice(1).toLowerCase();
      }
      return isAcro ? w : exp.toLowerCase();
    }).join(" ");
  }

  function unit(key) {
    const leaf = String(key || "").split("/").pop() || "";
    if (leaf.endsWith("Mps") || (leaf.endsWith("Speed") && leaf.includes("Mps"))) return "m/s";
    if (leaf.endsWith("Deg") || leaf.endsWith("Degree") || leaf.endsWith("Degree180") || leaf.endsWith("Angle")) return "°";
    if (leaf.endsWith("Rad")) return "rad";
    if (leaf.endsWith("Frame") || leaf.endsWith("Frames") || leaf.endsWith("FrameTime")) return "frames";
    if (leaf.endsWith("Sec") || leaf.endsWith("Second") || leaf.endsWith("Seconds")) return "s";
    if (/(Dist|Distance|Range|Radius|Length|Height|Width)$/.test(leaf)) return "m";
    return "";
  }

  function map(raw) {
    const clean = String(raw || "").trim();
    if (!clean) return "";
    const parts = clean.split("_");
    const tags = [];
    const body = [];
    for (const p of parts) {
      if (MAP_TAGS[p]) tags.push(MAP_TAGS[p]);
      else if (p) body.push(p);
    }
    const joined = body.join("_");
    const base = MAP_OVERRIDES[joined] || titleWords(joined);
    return tags.length ? base + " (" + tags.join(", ") + ")" : base;
  }

  function actorFallback(gyaml) {
    const clean = String(gyaml || "").trim();
    if (!clean) return "";
    const trimmed = clean.replace(/^(Enemy_C_|Enemy_|Npc_|DgnObj_|FldObj_|Obj_|Weapon_|Item_)/, "");
    return titleWords(trimmed) || clean;
  }

  function material(raw) {
    const clean = String(raw || "").trim();
    if (!clean) return "";
    return field(clean.replace(/^(Mt_|M_|Mat_)/, ""));
  }

  function texture(raw) {
    const clean = String(raw || "").trim();
    if (!clean) return "";
    for (const [suf, lbl] of TEX_SUFFIXES) {
      if (clean.endsWith(suf)) {
        return actorFallback(clean.slice(0, -suf.length)) + " (" + lbl + ")";
      }
    }
    return actorFallback(clean);
  }

  function scope(raw) {
    const s = String(raw || "").trim();
    return SCOPE_LABELS[s] || field(s);
  }

  function origin(raw) {
    const s = String(raw || "").trim();
    return ORIGIN_LABELS[s] || field(s);
  }

  function status(raw) {
    const s = String(raw || "").trim();
    return STATUS_LABELS[s] || field(s);
  }

  function engineFold(rows, label) {
    const det = document.createElement("details");
    det.className = "hn-fold";
    const sum = document.createElement("summary");
    sum.textContent = label || "Engine details";
    det.appendChild(sum);
    const tbl = document.createElement("table");
    tbl.className = "hn-fold-tbl";
    for (const [k, v] of rows) {
      if (v === null || v === undefined || v === "") continue;
      const tr = document.createElement("tr");
      const td1 = document.createElement("td");
      td1.textContent = k;
      const td2 = document.createElement("td");
      td2.textContent = String(v);
      tr.append(td1, td2);
      tbl.appendChild(tr);
    }
    det.appendChild(tbl);
    return det;
  }

  window.HumanNames = {
    field, unit, map, actorFallback, material, texture, scope, origin, status, engineFold
  };
})();
