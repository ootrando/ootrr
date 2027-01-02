use std::fs;
use std::io::{ErrorKind as IK, Write as _};
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::{self, Json, Limits as JL};
use ootrr_web::error::{Fail, Hr};

use crate::gs;

const BIG: JL = JL { depth: 64, bytes: 1 << 30 };
const SIZES_FILE: &str = "enemy_sizes.json";
const KINDS_FILE: &str = "enemy_kinds.json";
const TIERS: [&str; 4] = ["XS", "S", "L", "XL"];
const EXPONENTS: [(&str, f64); 6] = [
    ("hp_mult", 1.0),
    ("damage_mult", 0.60),
    ("speed_mult", -0.45),
    ("turn_speed_mult", -0.45),
    ("attack_interval_mult", 0.45),
    ("sight_mult", 0.30),
];
const HP_UP_EXP: f64 = 0.35;
const SCALE_MIN: f64 = 0.05;
const SCALE_MAX: f64 = 5.0;
const SAVE_MAX: f64 = 20.0;
const SMALL_TOP: f64 = 0.999;
const LARGE_LOW: f64 = 1.001;
const PHYS_MIN: f64 = 0.35;
const PHYS_MAX: f64 = 8.0;

fn r3(x: f64) -> f64 {
    format!("{x:.3}").parse::<f64>().unwrap_or(x) + 0.0
}

fn stat_mults(scale: f64) -> [(&'static str, f64); 6] {
    EXPONENTS.map(|(k, e)| {
        let p: f64 = if k == "hp_mult" && scale > 1.0 { HP_UP_EXP } else { e };
        (k, r3(scale.powf(p)))
    })
}

fn body_size(kind: &Json) -> Option<f64> {
    let body: &Json = kind.get("body")?;
    let radius: f64 = body.get("radius").and_then(Json::as_f64)?;
    let height: f64 = body.get("height").and_then(Json::as_f64)?;
    let d: f64 = (2.0 * radius).max(height);
    (d.is_finite() && d > 0.0).then_some(d)
}

fn limits(d: Option<f64>, tier: &str) -> (f64, f64) {
    if tier == "XS" || tier == "S" {
        let lo: f64 = d.map_or(SCALE_MIN, |d| SCALE_MIN.max(r3(PHYS_MIN / d)));
        (lo.min(SMALL_TOP), SMALL_TOP)
    } else {
        let hi: f64 = d.map_or(SCALE_MAX, |d| SCALE_MAX.min(r3(PHYS_MAX / d)));
        (LARGE_LOW, hi.max(LARGE_LOW))
    }
}

fn limits_json(d: Option<f64>) -> Json {
    let mut out: Json = Json::obj();
    for t in TIERS {
        let (lo, hi): (f64, f64) = limits(d, t);
        out.put(t, Json::obj().with("min", Json::Num(lo)).with("max", Json::Num(hi)));
    }
    out
}

fn base_of(row: Option<&Json>) -> Json {
    row.and_then(|r| r.get("base")).and_then(Json::as_str).filter(|b| !b.is_empty()).map_or(Json::Null, Json::from)
}

fn sized_actor(base: &str, tier: &str) -> String {
    let s: &str = base.strip_prefix("Enemy_").unwrap_or(base);
    let stem: &str = s.strip_prefix("C_").unwrap_or(s);
    format!("Enemy_C_{tier}_{stem}")
}

fn default_overrides() -> Json {
    Json::obj().with("color_frame", Json::Null).with("hp", Json::Null).with("damage", Json::Null).with("pins", Json::obj())
}

fn read_opt(p: &P) -> Hr<Option<Json>> {
    let shown: String = gs::shown(p);
    match fs::read_to_string(p) {
        Ok(text) => json::parse_with(&text, &BIG).map(Some).map_err(|e| Fail::new(422, &format!("{shown} is not valid JSON: {e}"))),
        Err(e) if e.kind() == IK::NotFound => Ok(None),
        Err(e) => Err(Fail::new(500, &format!("failed to read {shown}: {e}"))),
    }
}

fn is_hand_tuned(entry: &Json) -> bool {
    entry.get("hand_tuned").and_then(Json::as_bool) == Some(true)
}

fn tier_out(entry: &Json) -> Json {
    let mut out: Json = Json::obj().with("actor", entry.get("actor").cloned().unwrap_or(Json::Null)).with("scale", entry.get("scale").cloned().unwrap_or(Json::Null));
    for (k, _) in EXPONENTS {
        out.put(k, entry.get(k).cloned().unwrap_or(Json::Null));
    }
    out.with("overrides", entry.get("overrides").cloned().unwrap_or_else(default_overrides)).with("hand_tuned", is_hand_tuned(entry).into())
}

fn kind_out(kind: &str, tiers: &Json, kinds: Option<&Json>) -> Json {
    let row: Option<&Json> = kinds.and_then(|k| k.get(kind));
    let mut shown: Json = Json::obj();
    let mut tuned: bool = false;
    for t in TIERS {
        if let Some(e) = tiers.get(t) {
            tuned = tuned || is_hand_tuned(e);
            shown.put(t, tier_out(e));
        }
    }
    let d: Option<f64> = row.and_then(body_size);
    Json::obj()
        .with("kind", kind.into())
        .with("name", row.and_then(|r| r.get("name")).cloned().unwrap_or(Json::Null))
        .with("base", base_of(row))
        .with("body_size", d.map_or(Json::Null, Json::Num))
        .with("hand_tuned", tuned.into())
        .with("limits", limits_json(d))
        .with("tiers", shown)
}

pub fn load(data_dir: Option<&P>) -> Hr<Json> {
    let Some(d) = data_dir else {
        return Ok(Json::obj().with("found", false.into()).with("path", Json::Null).with("weights", Json::Null).with("kinds", Json::Arr(Vec::new())));
    };
    let path: PB = d.join(SIZES_FILE);
    let shown: String = gs::shown(&path);
    let Some(doc) = read_opt(&path)? else {
        return Ok(Json::obj().with("found", false.into()).with("path", shown.into()).with("weights", Json::Null).with("kinds", Json::Arr(Vec::new())));
    };
    let rows: &[(String, Json)] = doc.get("kinds").and_then(Json::as_obj).ok_or_else(|| Fail::new(422, &format!("{shown} has no kinds object")))?;
    let kinds: Option<Json> = read_opt(&d.join(KINDS_FILE))?;
    let out: Vec<Json> = rows.iter().map(|(k, tiers)| kind_out(k, tiers, kinds.as_ref())).collect();
    Ok(Json::obj().with("found", true.into()).with("path", shown.into()).with("weights", doc.get("weights").cloned().unwrap_or(Json::Null)).with("kinds", Json::Arr(out)))
}

fn parse_scale(tier: &str, v: &Json) -> Hr<f64> {
    let raw: f64 = v.get("scale").and_then(Json::as_f64).ok_or_else(|| Fail::bad(&format!("{tier} needs a numeric scale")))?;
    if !raw.is_finite() || !(SCALE_MIN..=SAVE_MAX).contains(&raw) {
        return Err(Fail::bad(&format!("{tier} scale must be from {SCALE_MIN} to {SAVE_MAX}")));
    }
    let s: f64 = r3(raw);
    let small: bool = tier == "XS" || tier == "S";
    if small && s >= 1.0 {
        return Err(Fail::bad(&format!("{tier} scale must be below 1.0")));
    }
    if !small && s <= 1.0 {
        return Err(Fail::bad(&format!("{tier} scale must be above 1.0")));
    }
    Ok(s)
}

fn parse_edits(body: &Json) -> Hr<Vec<(&'static str, f64)>> {
    let given: &[(String, Json)] = body.get("tiers").and_then(Json::as_obj).ok_or_else(|| Fail::bad("tiers must be an object"))?;
    if let Some((k, _)) = given.iter().find(|(k, _)| !TIERS.contains(&k.as_str())) {
        return Err(Fail::bad(&format!("{k} is not a size tier: use XS, S, L or XL")));
    }
    let mut out: Vec<(&'static str, f64)> = Vec::new();
    for t in TIERS {
        let hits: Vec<&Json> = given.iter().filter(|(k, _)| k == t).map(|(_, v)| v).collect();
        match hits.as_slice() {
            [] => {}
            [v] => out.push((t, parse_scale(t, v)?)),
            _ => return Err(Fail::bad(&format!("{t} is given twice"))),
        }
    }
    if out.is_empty() {
        return Err(Fail::bad("tiers must give a scale for at least one of XS, S, L, XL"));
    }
    Ok(out)
}

fn retuned(kind: &str, tier: &str, old: Option<&Json>, scale: f64) -> Json {
    let mut e: Json = match old {
        Some(x) if x.as_obj().is_some() => x.clone(),
        _ => Json::obj().with("actor", sized_actor(kind, tier).into()),
    };
    e.put("scale", Json::Num(scale));
    for (k, m) in stat_mults(scale) {
        e.put(k, Json::Num(m));
    }
    if e.get("overrides").is_none() {
        e.put("overrides", default_overrides());
    }
    e.put("hand_tuned", true.into());
    e
}

fn in_tier_order(tiers: Json) -> Json {
    let Json::Obj(mut rows) = tiers else {
        return tiers;
    };
    rows.sort_by_key(|(k, _)| TIERS.iter().position(|t| t == k).unwrap_or(TIERS.len()));
    Json::Obj(rows)
}

fn write_synced(tmp: &P, text: &str) -> std::io::Result<()> {
    let mut f: fs::File = fs::File::create(tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn write_rename(path: &P, text: &str) -> Hr<()> {
    let seq: u64 = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp: PB = path.with_extension(format!("json.{}.{seq}.tmp", std::process::id()));
    let done: std::io::Result<()> = write_synced(&tmp, text).and_then(|()| fs::rename(&tmp, path));
    if let Err(e) = done {
        let _ = fs::remove_file(&tmp);
        return Err(Fail::new(500, &format!("failed to save {}: {e}", gs::shown(path))));
    }
    Ok(())
}

pub fn save(data_dir: Option<&P>, body: &Json) -> Hr<Json> {
    let kind: &str = body.get("kind").and_then(Json::as_str).filter(|k| !k.is_empty()).ok_or_else(|| Fail::bad("kind must be an enemy kind name"))?;
    let edits: Vec<(&'static str, f64)> = parse_edits(body)?;
    let d: &P = data_dir.ok_or_else(|| Fail::new(404, "no Data path is set"))?;
    let path: PB = d.join(SIZES_FILE);
    let _g: crate::data_lock::FileLock = crate::data_lock::hold_for(&path)?;
    let shown: String = gs::shown(&path);
    let mut doc: Json = read_opt(&path)?.ok_or_else(|| Fail::new(404, &format!("{shown} was not found")))?;
    let mut all: Json = doc.get("kinds").filter(|k| k.as_obj().is_some()).cloned().ok_or_else(|| Fail::new(422, &format!("{shown} has no kinds object")))?;
    let mut tiers: Json = all.get(kind).filter(|t| t.as_obj().is_some()).cloned().ok_or_else(|| Fail::new(404, &format!("{kind} has no entry in {SIZES_FILE}")))?;
    let kinds: Option<Json> = read_opt(&d.join(KINDS_FILE))?;
    for (t, s) in edits {
        let e: Json = retuned(kind, t, tiers.get(t), s);
        tiers.put(t, e);
    }
    let tiers: Json = in_tier_order(tiers);
    let shown_kind: Json = kind_out(kind, &tiers, kinds.as_ref());
    all.put(kind, tiers);
    doc.put("kinds", all);
    let mut text: String = doc.pretty();
    text.push('\n');
    write_rename(&path, &text)?;
    Ok(Json::obj().with("ok", true.into()).with("path", shown.into()).with("kind", shown_kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PY: [(f64, [f64; 6]); 12] = [
        (0.05, [0.05, 0.166, 3.85, 3.85, 0.26, 0.407]),
        (0.35, [0.35, 0.533, 1.604, 1.604, 0.623, 0.73]),
        (0.4, [0.4, 0.577, 1.51, 1.51, 0.662, 0.76]),
        (0.632, [0.632, 0.759, 1.229, 1.229, 0.813, 0.871]),
        (0.949, [0.949, 0.969, 1.024, 1.024, 0.977, 0.984]),
        (1.001, [1.0, 1.001, 1.0, 1.0, 1.0, 1.0]),
        (1.234, [1.076, 1.134, 0.91, 0.91, 1.099, 1.065]),
        (1.581, [1.174, 1.316, 0.814, 0.814, 1.229, 1.147]),
        (2.5, [1.378, 1.733, 0.662, 0.662, 1.51, 1.316]),
        (3.333, [1.524, 2.059, 0.582, 0.582, 1.719, 1.435]),
        (7.777, [2.05, 3.424, 0.397, 0.397, 2.517, 1.85]),
        (20.0, [2.853, 6.034, 0.26, 0.26, 3.85, 2.456]),
    ];
    const KEYS: [&str; 6] = ["hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult"];

    fn dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-sizes-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn tier_text(actor: &str, scale: &str, m: [&str; 6], overrides: &str, last: bool) -> String {
        let tier: &str = actor.split('_').nth(2).unwrap();
        let mut out: String = format!("      \"{tier}\": {{\n        \"actor\": \"{actor}\",\n        \"scale\": {scale},\n");
        for (k, v) in KEYS.iter().zip(m) {
            out.push_str(&format!("        \"{k}\": {v},\n"));
        }
        out.push_str(&format!("        \"overrides\": {overrides}\n      }}{}\n", if last { "" } else { "," }));
        out
    }

    fn plain() -> &'static str {
        "{\n          \"color_frame\": null,\n          \"hp\": null,\n          \"damage\": null,\n          \"pins\": {}\n        }"
    }

    fn pinned() -> &'static str {
        "{\n          \"color_frame\": 3,\n          \"hp\": 12,\n          \"damage\": null,\n          \"pins\": {\n            \"Speed\": 1.5\n          }\n        }"
    }

    fn fixture() -> String {
        let mut out: String = String::from("{\n  \"version\": 1,\n  \"weights\": {\n    \"XS\": 5,\n    \"S\": 15,\n    \"M\": 50,\n    \"L\": 22,\n    \"XL\": 8\n  },\n  \"kinds_from\": \"ootrr@abc123\",\n  \"kinds\": {\n    \"Enemy_Amos\": {\n");
        out.push_str(&tier_text("Enemy_C_XS_Amos", "0.4", ["0.4", "0.577", "1.51", "1.51", "0.662", "0.76"], plain(), false));
        out.push_str(&tier_text("Enemy_C_S_Amos", "0.632", ["0.632", "0.759", "1.229", "1.229", "0.813", "0.871"], plain(), false));
        out.push_str(&tier_text("Enemy_C_L_Amos", "1.581", ["1.581", "1.316", "0.814", "0.814", "1.229", "1.147"], pinned(), false));
        out.push_str(&tier_text("Enemy_C_XL_Amos", "2.5", ["2.5", "1.733", "0.662", "0.662", "1.51", "1.316"], plain(), true));
        out.push_str("    },\n    \"Enemy_C_MoblinClub\": {\n");
        out.push_str(&tier_text("Enemy_C_L_MoblinClub", "1.581", ["1.581", "1.316", "0.814", "0.814", "1.229", "1.147"], plain(), false));
        out.push_str(&tier_text("Enemy_C_XL_MoblinClub", "2.5", ["2.5", "1.733", "0.662", "0.662", "1.51", "1.316"], plain(), true));
        out.push_str("    }\n  }\n}\n");
        out
    }

    fn kinds_text() -> &'static str {
        r#"{"Enemy_Amos":{"name":"Armos","base":null,"body":{"radius":0.85,"height":1.925,"rise":0.55}},"Enemy_C_MoblinClub":{"name":"Club Moblin","base":"Enemy_Moblin_Club","body":{"radius":1.5,"height":2.0}},"Enemy_NoBody":{"name":"Ghost"}}"#
    }

    fn seeded(n: &str) -> PB {
        let d: PB = dir(n);
        fs::write(d.join(SIZES_FILE), fixture()).unwrap();
        fs::write(d.join(KINDS_FILE), kinds_text()).unwrap();
        d
    }

    fn row<'a>(j: &'a Json, kind: &str) -> &'a Json {
        j.get("kinds").and_then(Json::as_arr).unwrap().iter().find(|r| r.get("kind").and_then(Json::as_str) == Some(kind)).unwrap()
    }

    #[test]
    fn stat_curve_matches_gen_enemy_sizes_rounding() {
        for (scale, want) in PY {
            let got: [(&str, f64); 6] = stat_mults(scale);
            for (i, k) in KEYS.iter().enumerate() {
                assert_eq!(got[i].0, *k);
                assert_eq!(got[i].1.to_bits(), want[i].to_bits(), "{k} at scale {scale}");
            }
        }
        assert_eq!(r3(0.0625), 0.062);
        assert_eq!(r3(1.0005), 1.0);
        assert_eq!(r3(2.6745), 2.675);
        assert_eq!(r3(0.1235), 0.123);
        assert_eq!(r3(1.2345), 1.234);
        assert!(r3(-0.0001).is_sign_positive());
    }

    #[test]
    fn body_size_is_the_larger_of_width_and_height() {
        let kinds: Json = json::parse(kinds_text()).unwrap();
        assert_eq!(body_size(kinds.get("Enemy_Amos").unwrap()), Some(1.925));
        assert_eq!(body_size(kinds.get("Enemy_C_MoblinClub").unwrap()), Some(3.0));
        assert_eq!(body_size(kinds.get("Enemy_NoBody").unwrap()), None);
        assert_eq!(body_size(&json::parse(r#"{"body":{"radius":0,"height":0}}"#).unwrap()), None);
        assert_eq!(body_size(&json::parse(r#"{"body":{"radius":"1","height":2}}"#).unwrap()), None);
        assert_eq!(sized_actor("Enemy_Stalfos", "XS"), "Enemy_C_XS_Stalfos");
        assert_eq!(sized_actor("Enemy_C_MoblinClub", "XL"), "Enemy_C_XL_MoblinClub");
    }

    fn lim(j: &Json, tier: &str) -> (f64, f64) {
        let t: &Json = j.get("limits").and_then(|l| l.get(tier)).unwrap();
        (t.get("min").and_then(Json::as_f64).unwrap(), t.get("max").and_then(Json::as_f64).unwrap())
    }

    #[test]
    fn limits_keep_a_sized_enemy_between_the_generators_physical_floor_and_ceiling() {
        assert_eq!(limits(None, "XS"), (0.05, 0.999));
        assert_eq!(limits(None, "S"), (0.05, 0.999));
        assert_eq!(limits(None, "L"), (1.001, 5.0));
        assert_eq!(limits(None, "XL"), (1.001, 5.0));
        assert_eq!(limits(Some(1.925), "XS"), (0.182, 0.999));
        assert_eq!(limits(Some(1.925), "XL"), (1.001, 4.156));
        assert_eq!(limits(Some(4.0), "XS"), (0.087, 0.999));
        assert_eq!(limits(Some(4.0), "L"), (1.001, 2.0));
        assert_eq!(limits(Some(20.0), "S"), (0.05, 0.999));
        assert_eq!(limits(Some(1.0), "XL"), (1.001, 5.0));
        assert_eq!(limits(Some(0.2), "XS"), (0.999, 0.999));
        assert_eq!(limits(Some(12.0), "XL"), (1.001, 1.001));
    }

    #[test]
    fn every_scale_the_generator_writes_is_inside_the_limits() {
        for i in 1..=400 {
            let d: f64 = f64::from(i) * 0.05;
            let xs: f64 = (0.35 / d).max(0.40).min(1.0);
            let xl: f64 = (8.0 / d).min(2.50).max(1.0);
            let mut made: Vec<(&str, f64)> = Vec::new();
            if xs < 0.95 {
                made.push(("XS", r3(xs)));
                made.push(("S", r3(xs.sqrt())));
            }
            if r3(xl) > 1.0 {
                made.push(("L", r3(xl.sqrt())));
                made.push(("XL", r3(xl)));
            }
            for (t, s) in made {
                let (lo, hi): (f64, f64) = limits(Some(d), t);
                assert!(lo <= s && s <= hi, "{t} {s} for a {d} m body is outside {lo}..{hi}");
            }
        }
    }

    #[test]
    fn load_gives_each_kind_its_vanilla_base_and_tier_limits() {
        let d: PB = seeded("limits");
        let j: Json = load(Some(&d)).unwrap();
        let club: &Json = row(&j, "Enemy_C_MoblinClub");
        assert_eq!(club.get("base").and_then(Json::as_str), Some("Enemy_Moblin_Club"));
        assert_eq!(lim(club, "XS"), (0.117, 0.999));
        assert_eq!(lim(club, "XL"), (1.001, 2.667));
        let amos: &Json = row(&j, "Enemy_Amos");
        assert_eq!(amos.get("base"), Some(&Json::Null));
        assert_eq!(lim(amos, "S"), (0.182, 0.999));
        assert_eq!(lim(amos, "L"), (1.001, 4.156));
        let keys: Vec<&str> = amos.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["kind", "name", "base", "body_size", "hand_tuned", "limits", "tiers"]);
        fs::remove_file(d.join(KINDS_FILE)).unwrap();
        let bare: Json = load(Some(&d)).unwrap();
        assert_eq!(row(&bare, "Enemy_C_MoblinClub").get("base"), Some(&Json::Null));
        assert_eq!(lim(row(&bare, "Enemy_C_MoblinClub"), "XL"), (1.001, 5.0));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn save_takes_a_scale_past_the_kinds_recommended_limits() {
        let d: PB = seeded("past");
        let res: Json = save(Some(&d), &json::parse(r#"{"kind":"Enemy_C_MoblinClub","tiers":{"XS":{"scale":0.1},"XL":{"scale":7.5}}}"#).unwrap()).unwrap();
        let club: &Json = res.get("kind").unwrap();
        assert_eq!(lim(club, "XL"), (1.001, 2.667));
        assert_eq!(club.get("tiers").and_then(|t| t.get("XL")).and_then(|e| e.get("scale")).and_then(Json::as_f64), Some(7.5));
        assert_eq!(club.get("tiers").and_then(|t| t.get("XS")).and_then(|e| e.get("scale")).and_then(Json::as_f64), Some(0.1));
        save(Some(&d), &json::parse(r#"{"kind":"Enemy_C_MoblinClub","tiers":{"XL":{"scale":20.0}}}"#).unwrap()).unwrap();
        let disk: Json = json::parse(&fs::read_to_string(d.join(SIZES_FILE)).unwrap()).unwrap();
        assert_eq!(disk.get("kinds").and_then(|k| k.get("Enemy_C_MoblinClub")).and_then(|c| c.get("XL")).and_then(|e| e.get("hp_mult")), Some(&Json::Num(2.853)));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tiny_enemy_keeps_its_recommended_small_range_at_0_999_and_still_saves_small_tiers() {
        let d: PB = dir("tiny");
        fs::write(d.join(SIZES_FILE), "{\"version\":1,\"kinds\":{\"Enemy_Tailpasaran\":{\"L\":{\"actor\":\"Enemy_C_L_Tailpasaran\",\"scale\":2.965},\"XL\":{\"actor\":\"Enemy_C_XL_Tailpasaran\",\"scale\":4.145}}}}").unwrap();
        fs::write(d.join(KINDS_FILE), r#"{"Enemy_Tailpasaran":{"name":"Tailpasaran","body":{"radius":0.13,"height":0.26}}}"#).unwrap();
        let j: Json = load(Some(&d)).unwrap();
        let tail: &Json = row(&j, "Enemy_Tailpasaran");
        assert_eq!(tail.get("body_size").and_then(Json::as_f64), Some(0.26));
        assert_eq!(lim(tail, "XS"), (0.999, 0.999));
        assert_eq!(lim(tail, "XL"), (1.001, 5.0));
        let res: Json = save(Some(&d), &json::parse(r#"{"kind":"Enemy_Tailpasaran","tiers":{"XS":{"scale":0.5},"S":{"scale":0.75}}}"#).unwrap()).unwrap();
        let tiers: &Json = res.get("kind").and_then(|k| k.get("tiers")).unwrap();
        let order: Vec<&str> = tiers.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(order, TIERS);
        assert_eq!(tiers.get("XS").and_then(|e| e.get("scale")).and_then(Json::as_f64), Some(0.5));
        assert_eq!(tiers.get("S").and_then(|e| e.get("actor")).and_then(Json::as_str), Some("Enemy_C_S_Tailpasaran"));
        assert_eq!(tiers.get("XL").and_then(|e| e.get("scale")).and_then(Json::as_f64), Some(4.145));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_fixture_is_in_the_generators_own_format() {
        let text: String = fixture();
        let mut again: String = json::parse(&text).unwrap().pretty();
        again.push('\n');
        assert_eq!(again, text);
    }

    #[test]
    fn load_reports_a_missing_file_with_its_path() {
        let d: PB = dir("missing");
        let j: Json = load(Some(&d)).unwrap();
        assert_eq!(j.get("found"), Some(&Json::Bool(false)));
        assert!(j.get("path").and_then(Json::as_str).unwrap().ends_with("/enemy_sizes.json"));
        assert_eq!(j.get("kinds"), Some(&Json::Arr(Vec::new())));
        let none: Json = load(None).unwrap();
        assert_eq!(none.get("found"), Some(&Json::Bool(false)));
        assert_eq!(none.get("path"), Some(&Json::Null));
        fs::write(d.join(SIZES_FILE), "{").unwrap();
        assert_eq!(load(Some(&d)).unwrap_err().status, 422);
        fs::write(d.join(SIZES_FILE), "{\"version\":1}").unwrap();
        assert_eq!(load(Some(&d)).unwrap_err().status, 422);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn load_joins_names_and_body_sizes() {
        let d: PB = seeded("join");
        let j: Json = load(Some(&d)).unwrap();
        assert_eq!(j.get("found"), Some(&Json::Bool(true)));
        assert_eq!(j.get("weights").and_then(|w| w.get("M")).and_then(Json::as_i64), Some(50));
        assert_eq!(j.get("kinds").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        let amos: &Json = row(&j, "Enemy_Amos");
        assert_eq!(amos.get("name").and_then(Json::as_str), Some("Armos"));
        assert_eq!(amos.get("body_size").and_then(Json::as_f64), Some(1.925));
        assert_eq!(amos.get("hand_tuned"), Some(&Json::Bool(false)));
        let tiers: Vec<&str> = amos.get("tiers").and_then(Json::as_obj).unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(tiers, TIERS);
        let l: &Json = amos.get("tiers").and_then(|t| t.get("L")).unwrap();
        let keys: Vec<&str> = l.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["actor", "scale", "hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult", "overrides", "hand_tuned"]);
        assert_eq!(l.get("actor").and_then(Json::as_str), Some("Enemy_C_L_Amos"));
        assert_eq!(l.get("overrides").and_then(|o| o.get("hp")).and_then(Json::as_i64), Some(12));
        let club: &Json = row(&j, "Enemy_C_MoblinClub");
        assert_eq!(club.get("body_size").and_then(Json::as_f64), Some(3.0));
        assert!(club.get("tiers").and_then(|t| t.get("XS")).is_none());
        fs::remove_file(d.join(KINDS_FILE)).unwrap();
        let bare: Json = load(Some(&d)).unwrap();
        assert_eq!(row(&bare, "Enemy_Amos").get("name"), Some(&Json::Null));
        assert_eq!(row(&bare, "Enemy_Amos").get("body_size"), Some(&Json::Null));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn save_recomputes_stats_and_keeps_everything_else() {
        let d: PB = seeded("save");
        let body: Json = json::parse(r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.2341},"XL":{"scale":3.333}}}"#).unwrap();
        let res: Json = save(Some(&d), &body).unwrap();
        assert_eq!(res.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(res.get("kind").and_then(|k| k.get("hand_tuned")), Some(&Json::Bool(true)));
        assert!(!d.join("enemy_sizes.json.tmp").exists());
        let text: String = fs::read_to_string(d.join(SIZES_FILE)).unwrap();
        assert!(text.ends_with("}\n") && !text.contains('\r'));
        let doc: Json = json::parse(&text).unwrap();
        let before: Json = json::parse(&fixture()).unwrap();
        assert_eq!(doc.get("version"), before.get("version"));
        assert_eq!(doc.get("weights"), before.get("weights"));
        assert_eq!(doc.get("kinds_from"), before.get("kinds_from"));
        let top: Vec<&str> = doc.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(top, ["version", "weights", "kinds_from", "kinds"]);
        let pick = |j: &Json, kind: &str| j.get("kinds").and_then(|k| k.get(kind)).cloned().unwrap();
        assert_eq!(pick(&doc, "Enemy_C_MoblinClub"), pick(&before, "Enemy_C_MoblinClub"));
        let amos: Json = pick(&doc, "Enemy_Amos");
        let was: Json = pick(&before, "Enemy_Amos");
        assert_eq!(amos.get("XS"), was.get("XS"));
        assert_eq!(amos.get("S"), was.get("S"));
        assert!(amos.get("hand_tuned").is_none());
        let l: &Json = amos.get("L").unwrap();
        assert_eq!(l.get("actor"), was.get("L").and_then(|e| e.get("actor")));
        assert_eq!(l.get("overrides"), was.get("L").and_then(|e| e.get("overrides")));
        assert_eq!(l.get("hand_tuned"), Some(&Json::Bool(true)));
        assert_eq!(l.get("scale"), Some(&Json::Num(1.234)));
        for (i, k) in KEYS.iter().enumerate() {
            assert_eq!(l.get(k), Some(&Json::Num(PY[6].1[i])), "{k}");
            assert_eq!(amos.get("XL").and_then(|e| e.get(k)), Some(&Json::Num(PY[9].1[i])), "{k}");
        }
        let keys: Vec<&str> = l.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["actor", "scale", "hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult", "overrides", "hand_tuned"]);
        let reloaded: Json = load(Some(&d)).unwrap();
        assert_eq!(row(&reloaded, "Enemy_Amos").get("hand_tuned"), Some(&Json::Bool(true)));
        assert_eq!(row(&reloaded, "Enemy_C_MoblinClub").get("hand_tuned"), Some(&Json::Bool(false)));
        assert_eq!(Some(row(&reloaded, "Enemy_Amos")), res.get("kind"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn save_adds_a_missing_small_tier_in_tier_order() {
        let d: PB = seeded("add");
        let body: Json = json::parse(r#"{"kind":"Enemy_C_MoblinClub","tiers":{"S":{"scale":0.949}}}"#).unwrap();
        save(Some(&d), &body).unwrap();
        let doc: Json = json::parse(&fs::read_to_string(d.join(SIZES_FILE)).unwrap()).unwrap();
        let club: &Json = doc.get("kinds").and_then(|k| k.get("Enemy_C_MoblinClub")).unwrap();
        let order: Vec<&str> = club.as_obj().unwrap().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(order, ["S", "L", "XL"]);
        let s: &Json = club.get("S").unwrap();
        assert_eq!(s.get("actor").and_then(Json::as_str), Some("Enemy_C_S_MoblinClub"));
        assert_eq!(s.get("overrides"), Some(&default_overrides()));
        assert_eq!(s.get("damage_mult"), Some(&Json::Num(0.969)));
        assert_eq!(club.get("L").and_then(|e| e.get("hand_tuned")), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn save_rejects_bad_requests_without_touching_the_file() {
        let d: PB = seeded("bad");
        let bad: [(&str, u16); 14] = [
            (r#"{}"#, 400),
            (r#"{"kind":"Enemy_Amos"}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{}}"#, 400),
            (r#"{"kind":"","tiers":{"L":{"scale":1.5}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"M":{"scale":1.5}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":"1.5"}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"L":1.5}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":0.049}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":20.001}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":-2}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":1.2}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.0004}}}"#, 400),
            (r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.5},"XL":{"scale":0}}}"#, 400),
            (r#"{"kind":"Enemy_Nope","tiers":{"L":{"scale":1.5}}}"#, 404),
        ];
        for (text, status) in bad {
            assert_eq!(save(Some(&d), &json::parse(text).unwrap()).unwrap_err().status, status, "{text}");
        }
        assert_eq!(save(Some(&d), &Json::obj().with("kind", "Enemy_Amos".into()).with("tiers", Json::obj().with("L", Json::obj().with("scale", Json::Num(f64::NAN))))).unwrap_err().status, 400);
        assert_eq!(fs::read_to_string(d.join(SIZES_FILE)).unwrap(), fixture());
        let ok: Json = json::parse(r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.5}}}"#).unwrap();
        assert_eq!(save(None, &ok).unwrap_err().status, 404);
        fs::remove_file(d.join(SIZES_FILE)).unwrap();
        assert_eq!(save(Some(&d), &ok).unwrap_err().status, 404);
        assert!(!d.join(SIZES_FILE).exists());
        let _ = fs::remove_dir_all(&d);
    }
}
