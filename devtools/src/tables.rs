use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::atomic::{AtomicU64, Ordering};

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::Res;
use ootrr_core::json::{self, Json, Limits as JL};
use ootrr_web::error::{Fail, Hr};

use crate::diff::{KINDS, hash_of};
use crate::goals::Tables;
use crate::human;
use crate::library::Library;
use crate::maps::{Def, vec3};
use crate::place::{age_of, base_of};

const BIG_JSON: JL = JL { depth: 64, bytes: 1 << 30 };
static KINDS_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn read_json_file(p: &P) -> Option<Json> {
    let text: String = fs::read_to_string(p).ok()?;
    ootrr_core::json::parse(&text).ok()
}

fn is_excluded_goal_reason(reason: &str) -> bool {
    reason.starts_with("replaced by custom copy")
        || reason.starts_with("out of scope:")
        || reason.starts_with("always-respawning")
}

fn flag(rec: Option<&Json>, field: &str) -> bool {
    rec.and_then(|r| r.get(field)).and_then(Json::as_bool) == Some(true)
}

fn placeable(rec: Option<&Json>) -> bool {
    flag(rec, "can_be_randomly_placed") || flag(rec, "can_be_hand_placed")
}

fn kind_classification(
    rec: Option<&Json>,
    k: &str,
    is_custom: bool,
    has_modkit: bool,
    standing: bool,
    count: i64,
    not_goal: &BS<String>,
) -> (bool, &'static str) {
    let reason: &str = rec.and_then(|r| r.get("cannot_be_placed_reason")).and_then(Json::as_str).unwrap_or("");
    let ktype: &str = rec.and_then(|r| r.get("type")).and_then(Json::as_str).unwrap_or("");
    let in_goal: bool = if placeable(rec) {
        true
    } else if k.contains("_Dictionary") || not_goal.contains(k) || is_excluded_goal_reason(reason) {
        false
    } else if has_modkit {
        standing || is_custom || ktype == "mimic"
    } else {
        ktype != "boss" && !k.contains("Skulltula_Gold") && !k.contains("Boss_") && (is_custom || count > 0)
    };
    let status: &'static str = if !in_goal {
        "out_of_scope"
    } else if placeable(rec) || (rec.is_none() && is_custom) {
        "ready"
    } else if reason.contains("FAIL") || reason.contains("broken") {
        "broken"
    } else {
        "needs_work"
    };
    (in_goal, status)
}

fn room_logic_status_of(rec: Option<&Json>, in_goal: bool) -> &'static str {
    if let Some(s) = rec.and_then(|r| r.get("room_logic_status")).and_then(Json::as_str) {
        match s {
            "ok" => return "ok",
            "untested" => return "untested",
            "blocked" => return "blocked",
            "out_of_scope" => return "out_of_scope",
            _ => {}
        }
    }
    if !in_goal {
        return "out_of_scope";
    }
    let Some(r) = rec else {
        return "untested";
    };
    let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
    let reason: &str = r.get("cannot_be_swapped_reason").and_then(Json::as_str).unwrap_or("");
    if swapped {
        "ok"
    } else if reason.starts_with("needs fixing:") || reason.contains("FAIL") {
        "blocked"
    } else {
        "untested"
    }
}

fn spot_geometry_status_of(rec: Option<&Json>) -> &'static str {
    match rec.and_then(|r| r.get("spot_geometry_status")).and_then(Json::as_str) {
        Some("verified") => "verified",
        Some("needs_fix") => "needs_fix",
        _ => "auto_captured",
    }
}

fn placement_status(rec: Option<&Json>, in_goal: bool) -> &'static str {
    if !in_goal {
        return "out of scope";
    }
    match room_logic_status_of(rec, in_goal) {
        "ok" => "swapped",
        "blocked" => "needs fixing",
        _ => "in scope, not yet",
    }
}

fn percent(done: i64, total: i64) -> f64 {
    if total > 0 { ((done as f64) * 1000.0 / (total as f64)).round() / 10.0 } else { 0.0 }
}

fn goal_counts<'a>(rows: impl Iterator<Item = (bool, bool, &'a str)>) -> Json {
    let (mut total, mut done, mut fixing, mut out): (i64, i64, i64, i64) = (0, 0, 0, 0);
    for (in_goal, is_done, reason) in rows {
        if !in_goal {
            out += 1;
            continue;
        }
        total += 1;
        if is_done {
            done += 1;
        } else if reason.starts_with("needs fixing:") || reason.contains("FAIL") || reason.contains("broken") {
            fixing += 1;
        }
    }
    Json::obj()
        .with("goal_total", Json::Int(total))
        .with("done", Json::Int(done))
        .with("remaining", Json::Int(total - done))
        .with("pct", Json::Num(percent(done, total)))
        .with("needs_fixing", Json::Int(fixing))
        .with("untested", Json::Int(total - done - fixing))
        .with("out_of_goal", Json::Int(out))
}

fn kinds_goal_summary(kinds: &[(String, Json)], standing: &BS<String>, not_goal: &BS<String>) -> Json {
    let count = |field: &str| -> Json { Json::Int(kinds.iter().filter(|(_, r)| flag(Some(r), field)).count() as i64) };
    goal_counts(kinds.iter().map(|(k, r)| {
        let custom: bool = r.get("source").and_then(Json::as_str) == Some("custom");
        let (in_goal, _): (bool, &str) = kind_classification(Some(r), k, custom, true, standing.contains(k), 0, not_goal);
        (in_goal, placeable(Some(r)), r.get("cannot_be_placed_reason").and_then(Json::as_str).unwrap_or(""))
    }))
    .with("can_be_randomly_placed", count("can_be_randomly_placed"))
    .with("can_be_hand_placed", count("can_be_hand_placed"))
}

fn gates_goal_summary(gates: &BM<String, Json>) -> Json {
    goal_counts(gates.values().map(|r| {
        let (in_goal, _, reason): (bool, &str, &str) = gate_eval(Some(r), r.get("map").and_then(Json::as_str).unwrap_or(""), true);
        (in_goal, r.get("can_be_swapped").and_then(Json::as_bool) == Some(true), reason)
    }))
}

pub fn placements_goal_summary(rows: &[Json]) -> Json {
    let mut goal_total: i64 = 0;
    let mut can_swap: i64 = 0;
    let mut rl_ok: i64 = 0;
    let mut rl_untested: i64 = 0;
    let mut rl_blocked: i64 = 0;
    let mut sg_verified: i64 = 0;
    let mut sg_auto: i64 = 0;
    let mut sg_needs_fix: i64 = 0;
    let mut both_done: i64 = 0;
    let mut out_total: i64 = 0;
    let mut out_vanilla_exc: i64 = 0;
    let mut out_extra: i64 = 0;
    let mut out_non_enemy: i64 = 0;
    let empty: BS<String> = BS::new();

    for r in rows {
        let kind: &str = r.get("kind").and_then(Json::as_str).unwrap_or("");
        let ig: bool = in_goal(Some(r), kind, &empty);
        if ig {
            goal_total += 1;
            let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
            let rl: &str = room_logic_status_of(Some(r), true);
            let sg: &str = spot_geometry_status_of(Some(r));
            if swapped || rl == "ok" {
                can_swap += 1;
            }
            match rl {
                "ok" => rl_ok += 1,
                "blocked" => rl_blocked += 1,
                _ => rl_untested += 1,
            }
            match sg {
                "verified" => sg_verified += 1,
                "needs_fix" => sg_needs_fix += 1,
                _ => sg_auto += 1,
            }
            if rl == "ok" && sg == "verified" {
                both_done += 1;
            }
        } else {
            out_total += 1;
            let src: &str = r.get("source").and_then(Json::as_str).unwrap_or("vanilla");
            let scope: &str = scope_of(Some(r), kind);
            if src == "vanilla" && scope == "enemy" {
                out_vanilla_exc += 1;
            }
            if src == "extra" {
                out_extra += 1;
            }
            if scope != "enemy" {
                out_non_enemy += 1;
            }
        }
    }

    Json::obj()
        .with("goal_total", Json::Int(goal_total))
        .with("done", Json::Int(can_swap))
        .with("can_be_swapped", Json::Int(can_swap))
        .with("remaining", Json::Int(goal_total - can_swap))
        .with("pct", Json::Num(percent(can_swap, goal_total)))
        .with(
            "room_logic",
            Json::obj()
                .with("ok", Json::Int(rl_ok))
                .with("untested", Json::Int(rl_untested))
                .with("blocked", Json::Int(rl_blocked)),
        )
        .with(
            "spot_geometry",
            Json::obj()
                .with("verified", Json::Int(sg_verified))
                .with("auto_captured", Json::Int(sg_auto))
                .with("needs_fix", Json::Int(sg_needs_fix)),
        )
        .with("both_ok_and_verified", Json::Int(both_done))
        .with(
            "out_of_goal",
            Json::obj()
                .with("total", Json::Int(out_total))
                .with("vanilla_enemy_exceptions", Json::Int(out_vanilla_exc))
                .with("extra", Json::Int(out_extra))
                .with("non_enemy_scope", Json::Int(out_non_enemy)),
        )
}

const GOAL_LOCKS: [&str; 1] = ["enemies"];
const KEPT: [&str; 4] = ["every guard is kept", "every guard is left", "kept room", "out of scope"];

fn gate_eval<'a>(mk_g: Option<&'a Json>, map: &str, default_is_gate: bool) -> (bool, &'static str, &'a str) {
    let Some(r) = mk_g else {
        let in_goal: bool = default_is_gate && map != "DreamWorld" && !map.starts_with("DreamWorld_");
        return (in_goal, if in_goal { "in scope, not yet" } else { "out of scope" }, "");
    };
    let locked: bool = r.get("locks").and_then(Json::as_arr).unwrap_or(&[]).iter().any(|l| l.get("type").and_then(Json::as_str).is_some_and(|t| GOAL_LOCKS.contains(&t)));
    let is_gate: bool = r.get("source").and_then(Json::as_str) == Some("extra") || locked;
    let swapped: bool = r.get("can_be_swapped").and_then(Json::as_bool) == Some(true);
    let reason: &str = r.get("cannot_be_swapped_reason").and_then(Json::as_str).unwrap_or("");
    let in_goal: bool = is_gate && (swapped || !KEPT.iter().any(|k| reason.starts_with(k)));
    let status: &'static str = if !in_goal {
        "out of scope"
    } else if swapped {
        "swapped"
    } else if reason.starts_with("needs fixing:") || reason.contains("FAIL") {
        "needs fixing"
    } else {
        "in scope, not yet"
    };
    (in_goal, status, reason)
}

pub fn not_goal(data: &P) -> BS<String> {
    let mut out: BS<String> = BS::new();
    if let Some(gr) = read_json_file(&data.join("goal-rules.json"))
        && let Some(Json::Obj(ng)) = gr.get("not_goal")
    {
        for (k, _) in ng {
            out.insert(k.clone());
        }
    }
    out
}

pub fn scope_of<'a>(rec: Option<&'a Json>, gy: &str) -> &'a str {
    rec.and_then(|r| r.get("scope")).and_then(Json::as_str).unwrap_or_else(|| {
        if gy.contains("Skulltula_Gold") { "gold_skulltula" } else if gy.contains("Boss_") { "boss" } else { "enemy" }
    })
}

pub fn in_goal(rec: Option<&Json>, gy: &str, not_goal: &BS<String>) -> bool {
    if let Some(b) = rec.and_then(|r| r.get("in_goal")).and_then(Json::as_bool) {
        return b;
    }
    let scope: &str = scope_of(rec, gy);
    let reason: &str = rec.and_then(|r| r.get("cannot_be_swapped_reason")).and_then(Json::as_str).unwrap_or("");
    if let Some(r) = rec {
        scope == "enemy"
            && (r.get("can_be_swapped").and_then(Json::as_bool) == Some(true)
                || reason.starts_with("untested")
                || reason.starts_with("needs fixing:")
                || reason.starts_with("not ready")
                || reason.starts_with("live FAIL")
                || reason.starts_with("needs live"))
    } else {
        scope == "enemy" && !not_goal.contains(gy)
    }
}

fn alt_pos_of(rec: Option<&Json>) -> Json {
    let Some(arr) = rec.and_then(|r| r.get("alt_spot")).and_then(|a| a.get("pos")).and_then(Json::as_arr) else {
        return Json::Null;
    };
    if arr.len() != 3 {
        return Json::Null;
    }
    let mut out: Vec<Json> = Vec::with_capacity(3);
    for v in arr {
        let Some(n) = v.as_f64() else {
            return Json::Null;
        };
        out.push(Json::Num((n * 100.0).round() / 100.0));
    }
    Json::Arr(out)
}

fn fit_counts(from: &Tables) -> HM<String, (usize, Vec<String>)> {
    let mut out: HM<String, (usize, Vec<String>)> = HM::new();
    let (Some(k_json), Some(p_json)) = (&from.kinds, &from.placements) else {
        return out;
    };
    let Ok(ed) = ootrr_core::enemy_rando::data::Data::parse(&k_json.to_string(), &p_json.to_string(), "{}") else {
        return out;
    };
    let rand_kinds: Vec<(&str, &ootrr_core::enemy_rando::data::Kind)> = ed
        .kinds
        .iter()
        .filter(|(_, k)| k.can_be_randomly_placed)
        .map(|(n, k)| (n.as_str(), k))
        .collect();
    for p in &ed.placements {
        let mut names: Vec<String> = rand_kinds
            .iter()
            .filter(|(n, k)| *n != p.kind.as_str() && ootrr_core::enemy_rando::data::fits(k, p))
            .map(|(n, _)| (*n).to_string())
            .collect();
        names.sort();
        let entry: (usize, Vec<String>) = (names.len(), names);
        if let Some(h) = p.hash {
            out.insert(format!("{h:016x}"), entry.clone());
        }
        out.insert(p.id.to_lowercase(), entry);
    }
    out
}

pub fn kind_fits(from: &Tables, not_goal: &BS<String>, data_dir: Option<&std::path::Path>, kind_name: &str) -> Res<Json> {
    let (Some(k_json), Some(p_json)) = (&from.kinds, &from.placements) else {
        return Err(ootrr_core::error::Error::Msg("enemy_kinds.json or enemy_placements.json not loaded".to_string()));
    };
    let ed: ootrr_core::enemy_rando::data::Data =
        ootrr_core::enemy_rando::data::Data::parse(&k_json.to_string(), &p_json.to_string(), "{}")
            .map_err(|e| ootrr_core::error::Error::Msg(e.to_string()))?;
    let kind: &ootrr_core::enemy_rando::data::Kind = ed
        .kind(kind_name)
        .ok_or_else(|| ootrr_core::error::Error::Msg(format!("unknown enemy kind: {kind_name}")))?;

    let sizes_json: Option<Json> = data_dir
        .map(|d| d.join("enemy_sizes.json"))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| ootrr_core::json::parse(&s).ok());
    let kind_tiers: Option<&Json> = sizes_json.as_ref().and_then(|j| j.get("kinds")).and_then(|k| k.get(kind_name));
    let scale_min: f64 = kind.scale.map_or(0.5, |s| s.min);
    let scale_max: f64 = kind.scale.map_or(2.0, |s| s.max);
    let tier_scale = |tier: &str, fallback: f64| -> f64 {
        kind_tiers
            .and_then(|t| t.get(tier))
            .and_then(|e| e.get("scale"))
            .and_then(Json::as_f64)
            .unwrap_or(fallback)
    };
    let tiers_def: [(&str, f64); 5] = [
        ("XS", tier_scale("XS", scale_min)),
        ("S", tier_scale("S", scale_min.sqrt())),
        ("M", 1.0),
        ("L", tier_scale("L", scale_max.sqrt())),
        ("XL", tier_scale("XL", scale_max)),
    ];

    let mut raw_by_hex: HM<String, &Json> = HM::new();
    if let Some(arr) = p_json.as_arr() {
        for r in arr {
            if let Some(h) = r.get("hash").and_then(Json::as_str) {
                raw_by_hex.insert(h.to_lowercase(), r);
            }
        }
    }
    let vanilla_goal: Vec<(&ootrr_core::enemy_rando::data::Placement, String)> = ed
        .placements
        .iter()
        .filter_map(|p| {
            let h: u64 = p.hash?;
            let hex: String = format!("{h:016x}");
            let rec: Option<&Json> = raw_by_hex.get(&hex).copied();
            let src: &str = rec.and_then(|r| r.get("source")).and_then(Json::as_str).unwrap_or("vanilla");
            if src != "vanilla" {
                return None;
            }
            if !in_goal(rec, &p.kind, not_goal) {
                return None;
            }
            Some((p, hex))
        })
        .collect();

    let total_in_goal: usize = vanilla_goal.len();
    let mut tiers_out: Vec<Json> = Vec::with_capacity(5);
    for (tier, sc) in tiers_def {
        let mut ids: Vec<String> = Vec::new();
        for (p, hex) in &vanilla_goal {
            if p.kind != kind_name && ootrr_core::enemy_rando::data::resolve_spot(kind, p, sc).is_some() {
                ids.push(hex.clone());
            }
        }
        tiers_out.push(
            Json::obj()
                .with("tier", tier.into())
                .with("scale", Json::Num((sc * 1000.0).round() / 1000.0))
                .with("count", Json::Int(ids.len() as i64))
                .with("ids", Json::strs(ids.iter().map(String::as_str))),
        );
    }
    Ok(Json::obj()
        .with("kind", kind_name.into())
        .with("total_in_goal", Json::Int(total_in_goal as i64))
        .with("tiers", Json::Arr(tiers_out)))
}

fn with_fit_fields(row: Json, fit: Option<&(usize, Vec<String>)>) -> Json {
    match fit {
        Some((n, kinds)) => row
            .with("can_fit", Json::Int(*n as i64))
            .with("can_fit_kinds", Json::strs(kinds.iter().map(String::as_str))),
        None => row,
    }
}

fn with_goal_fields(row: Json, rec: Option<&Json>, gy: &str, in_goal: bool) -> Json {
    let text = |f: &str, or: &'static str| -> Json { rec.and_then(|r| r.get(f)).and_then(Json::as_str).unwrap_or(or).into() };
    row.with("scope", scope_of(rec, gy).into())
        .with("source", text("source", "vanilla"))
        .with("in_goal", in_goal.into())
        .with("can_be_swapped", rec.and_then(|r| r.get("can_be_swapped")).and_then(Json::as_bool).unwrap_or(false).into())
        .with("room_logic_status", room_logic_status_of(rec, in_goal).into())
        .with("spot_geometry_status", spot_geometry_status_of(rec).into())
        .with("status", placement_status(rec, in_goal).into())
        .with("reason", text("cannot_be_swapped_reason", ""))
        .with("room", rec.and_then(|r| r.get("room")).cloned().unwrap_or(Json::Null))
        .with("age", text("age", ""))
        .with("origin", text("origin", "vanilla"))
        .with("spot", rec.and_then(|r| r.get("spot")).cloned().unwrap_or(Json::Null))
        .with("alt_spot_info", rec.and_then(|r| r.get("alt_spot")).and_then(|a| a.get("spot")).cloned().unwrap_or(Json::Null))
        .with("alt_pos", alt_pos_of(rec))
}

fn added_row(defs: &[Def], rec: &Json, not_goal: &BS<String>) -> Json {
    let text = |f: &str| -> &str { rec.get(f).and_then(Json::as_str).unwrap_or("") };
    let (gy, base, age): (&str, &str, &str) = (text("kind"), text("map"), text("age"));
    let fits = |d: &&Def| -> bool { !d.variant && base_of(&d.base) == base && (age == "both" || [age, "both"].contains(&age_of(&d.base))) };
    let def: Option<&Def> = defs.iter().find(fits);
    let map_raw: &str = def.map_or(base, |d| d.base.as_str());
    let row: Json = Json::obj()
        .with("hash", "".into())
        .with("hex", "".into())
        .with("id", text("id").into())
        .with("kind", gy.into())
        .with("kind_label", human::actor_name(gy).into())
        .with("map", map_raw.into())
        .with("map_label", human::map_name(map_raw).into())
        .with("area", def.map_or(base, |d| d.area.as_str()).into())
        .with("file", "".into());
    with_goal_fields(row, Some(rec), gy, in_goal(Some(rec), gy, not_goal))
        .with("pos", rec.get("pos").cloned().unwrap_or(Json::Arr(Vec::new())))
        .with("groups", Json::Arr(Vec::new()))
}

fn hazard_pos(rec: &Json) -> Json {
    for key in ["pos", "center", "start", "area"] {
        if let Some(v) = rec.get(key)
            && v.as_arr().is_some_and(|a| a.len() == 3)
        {
            return v.clone();
        }
    }
    Json::Arr(Vec::new())
}

fn hazard_geom_summary(rec: &Json) -> String {
    let kind: &str = rec.get("kind").and_then(Json::as_str).unwrap_or("");
    let num = |k: &str| rec.get(k).and_then(Json::as_f64);
    let dist_xz = |a: &str, b: &str| -> Option<f64> {
        let pa: &[Json] = rec.get(a).and_then(Json::as_arr)?;
        let pb: &[Json] = rec.get(b).and_then(Json::as_arr)?;
        let dx: f64 = pb.first()?.as_f64()? - pa.first()?.as_f64()?;
        let dz: f64 = pb.get(2)?.as_f64()? - pa.get(2)?.as_f64()?;
        Some(dx.hypot(dz))
    };
    match kind {
        "giant_fireball" => {
            let d: f64 = dist_xz("start", "end").unwrap_or(0.0);
            let sp: f64 = num("speed").unwrap_or(7.0);
            let cd: f64 = num("cooldown").unwrap_or(90.0);
            format!("{d:.1}m, speed {sp:.1}, cd {cd:.0}")
        }
        "sliding_spike" => {
            let d: f64 = dist_xz("start", "end").unwrap_or(0.0);
            let sp: f64 = num("speed").unwrap_or(6.0);
            format!("{d:.1}m, speed {sp:.1}")
        }
        "orbit_spike" => {
            let rx: f64 = num("radius_x").unwrap_or(0.0);
            let rz: f64 = num("radius_z").unwrap_or(0.0);
            let sp: f64 = num("speed").unwrap_or(6.0);
            if (rx - rz).abs() < 0.05 {
                format!("r={rx:.1}m, speed {sp:.1}")
            } else {
                format!("{rx:.1}x{rz:.1}m, speed {sp:.1}")
            }
        }
        "flame_wall" => {
            let yaw: f64 = num("yaw").unwrap_or(0.0);
            let fake: bool = rec.get("fake").and_then(Json::as_bool).unwrap_or(false);
            if fake {
                format!("yaw {yaw:.2}, fake")
            } else {
                format!("yaw {yaw:.2}")
            }
        }
        "spinning_blade" => {
            let sp: f64 = num("speed").unwrap_or(55.0);
            format!("speed {sp:.1}")
        }
        "fireball_storm" => {
            let n: usize = rec.get("anchors").and_then(Json::as_arr).map_or(0, <[Json]>::len);
            let iv: f64 = num("interval").unwrap_or(45.0);
            format!("{n} anchors, every {iv:.0}f")
        }
        "roaming_volvagia" => {
            let sc: f64 = num("scale").unwrap_or(1.0);
            format!("scale {sc:.2}")
        }
        "floor_spikes" => {
            let yaw: f64 = num("yaw").unwrap_or(0.0);
            let sc: f64 = num("scale").unwrap_or(1.0);
            format!("yaw {yaw:.2}, scale {sc:.2}")
        }
        _ => String::new(),
    }
}

pub fn hazards_summary(doc: Option<&Json>) -> Json {
    const KINDS_LIST: [&str; 8] = [
        "giant_fireball",
        "sliding_spike",
        "orbit_spike",
        "flame_wall",
        "spinning_blade",
        "fireball_storm",
        "roaming_volvagia",
        "floor_spikes",
    ];
    let items: &[Json] = doc
        .and_then(|d| d.get("hazards"))
        .and_then(Json::as_arr)
        .unwrap_or(&[]);
    let mut total: i64 = 0;
    let mut usable: i64 = 0;
    let mut unusable: i64 = 0;
    let mut by_kind: BM<&str, (i64, i64, i64)> = KINDS_LIST.iter().map(|k| (*k, (0, 0, 0))).collect();
    let mut rows: Vec<Json> = Vec::with_capacity(items.len());
    for rec in items {
        let id: &str = rec.get("id").and_then(Json::as_str).unwrap_or("");
        let kind: &str = rec.get("kind").and_then(Json::as_str).unwrap_or("");
        let can: bool = rec.get("can_be_used").and_then(Json::as_bool).unwrap_or(false);
        let reason: Json = rec.get("cannot_be_used_reason").cloned().unwrap_or(Json::Null);
        let note: Json = rec.get("note").cloned().unwrap_or(Json::Null);
        let room: Json = rec.get("room").cloned().unwrap_or(Json::Null);
        let maps: Vec<String> = if let Some(m) = rec.get("map").and_then(Json::as_str) {
            vec![m.to_string()]
        } else {
            rec.get("maps")
                .and_then(Json::as_arr)
                .map(|a| a.iter().filter_map(Json::as_str).map(str::to_string).collect())
                .unwrap_or_default()
        };
        let map_label: String = maps.join(", ");
        total += 1;
        if can {
            usable += 1;
        } else {
            unusable += 1;
        }
        if let Some(entry) = by_kind.get_mut(kind) {
            entry.0 += 1;
            if can {
                entry.1 += 1;
            } else {
                entry.2 += 1;
            }
        }
        rows.push(
            Json::obj()
                .with("id", id.into())
                .with("kind", kind.into())
                .with("map", map_label.as_str().into())
                .with("maps", Json::strs(maps.iter().map(String::as_str)))
                .with("room", room)
                .with("can_be_used", Json::Bool(can))
                .with("cannot_be_used_reason", reason)
                .with("note", note)
                .with("summary", hazard_geom_summary(rec).as_str().into())
                .with("pos", hazard_pos(rec))
                .with("record", rec.clone()),
        );
    }
    let mut kind_obj: Json = Json::obj();
    for k in KINDS_LIST {
        let (kt, ku, kn): (i64, i64, i64) = by_kind.get(k).copied().unwrap_or((0, 0, 0));
        kind_obj.put(
            k,
            Json::obj()
                .with("total", Json::Int(kt))
                .with("can_be_used", Json::Int(ku))
                .with("cannot_be_used", Json::Int(kn)),
        );
    }
    Json::obj()
        .with("total", Json::Int(total))
        .with("can_be_used", Json::Int(usable))
        .with("cannot_be_used", Json::Int(unusable))
        .with("by_kind", kind_obj)
        .with("rows", Json::Arr(rows))
}

pub fn summary(lib: &mut Library, from: &Tables, not_goal: &BS<String>, can_save_kinds: bool) -> Res<Json> {
    let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };
    let modkit_kinds: Option<&Json> = from.kinds.as_ref();
    let mut modkit_placements: HM<String, Json> = HM::new();
    let mut gate_placements: HM<String, BS<String>> = HM::new();
    let mut modkit_gates: BM<String, Json> = BM::new();
    let mut standing_kinds: BS<String> = BS::new();
    let all_rows: &[Json] = from.placements.as_ref().and_then(Json::as_arr).unwrap_or(&[]);
    for row in all_rows {
        if row.get("scope").and_then(Json::as_str) == Some("enemy")
            && let Some(k) = row.get("kind").and_then(Json::as_str)
        {
            standing_kinds.insert(k.to_string());
        }
        if let Some(gid) = row.get("gate").and_then(Json::as_str).filter(|s| !s.is_empty())
            && let Some(pid) = row
                .get("id")
                .and_then(Json::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| row.get("hash").and_then(Json::as_str).filter(|s| !s.is_empty()))
        {
            gate_placements.entry(gid.to_string()).or_default().insert(pid.to_string());
        }
        if let Some(h) = row.get("hash").and_then(Json::as_str) {
            modkit_placements.insert(h.to_lowercase(), row.clone());
        }
    }
    if let Some(Json::Obj(gt)) = &from.gates {
        for (k, v) in gt {
            modkit_gates.insert(k.clone(), v.clone());
        }
    }
    let has_modkit: bool = modkit_kinds.is_some() || !modkit_placements.is_empty() || !modkit_gates.is_empty();
    let fits_by_key: HM<String, (usize, Vec<String>)> = fit_counts(from);

    let has_goal: bool = from.has_placements_goal();
    let mut kind_counts: BM<String, i64> = BM::new();
    let mut kind_maps: BM<String, Vec<String>> = BM::new();
    let mut placements: Vec<Json> = Vec::new();
    let mut aigroups: Vec<Json> = Vec::new();
    let mut matched_group_keys: HM<String, String> = HM::new();

    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    for d in defs {
        let mut docs: Vec<(String, Node)> = Vec::new();
        for k in KINDS {
            let rel: String = d.banc_rel(k);
            let modded: Option<Node> = active_mod
                .and_then(|mi| lib.mods.get(mi).cloned())
                .and_then(|m| m.read(&rel).ok().flatten())
                .and_then(|b| lib.fs.unpack(&b).ok())
                .and_then(|u| Byml::view(&u).ok());
            if let Some(n) = modded {
                docs.push((rel, n));
            } else if let Ok(n) = lib.fs.view(&rel) {
                docs.push((rel, n));
            }
        }

        let mut actor_groups: HM<u64, Vec<String>> = HM::new();
        let mut actor_kind: HM<u64, String> = HM::new();
        for (_, doc) in &docs {
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if let (Some(h), Some(gy)) = (hash_of(a), a.get("Gyaml").and_then(Node::as_str)) {
                    actor_kind.insert(h, gy.to_string());
                }
            }
        }

        for (rel, doc) in &docs {
            let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
            for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(logic) = g.get("Logic").and_then(Node::as_str) else {
                    continue;
                };
                let gh: u64 = hash_of(g).unwrap_or(0);
                let gkey: String = format!("{file_stem}#{gh}");
                let mut foes: BM<String, i64> = BM::new();
                let mut refs_n: i64 = 0;
                for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
                    let rh: Option<u64> = match r.get("Reference") {
                        Some(Node::U64(h)) => Some(*h),
                        Some(Node::I64(h)) => Some(*h as u64),
                        _ => None,
                    };
                    if let Some(h) = rh {
                        refs_n += 1;
                        actor_groups.entry(h).or_default().push(gkey.clone());
                        if let Some(gy) = actor_kind.get(&h)
                            && gy.starts_with("Enemy_")
                        {
                            *foes.entry(gy.clone()).or_insert(0) += 1;
                        }
                    }
                }
                let raw_stem: &str = logic.rsplit('/').next().unwrap_or(logic);
                let stem: &str = raw_stem.strip_suffix(".ainb").or_else(|| raw_stem.strip_suffix(".ain")).unwrap_or(raw_stem);
                let mod_stem: &str = stem.strip_suffix(".logic.root").or_else(|| stem.strip_suffix(".logic.module")).unwrap_or(stem);
                let area_key: String = format!("{}/{mod_stem}", d.area);
                let base_key: String = format!("{}/{mod_stem}", d.base);
                let matched_key: Option<&str> = if modkit_gates.contains_key(&area_key) {
                    Some(area_key.as_str())
                } else if modkit_gates.contains_key(&base_key) {
                    Some(base_key.as_str())
                } else {
                    None
                };
                if let Some(gk) = matched_key {
                    matched_group_keys.entry(gk.to_string()).or_insert_with(|| gkey.clone());
                }
                if !foes.is_empty() || stem.contains("Gate") || stem.contains("Defeat") {
                    let foe_str: String = foes.iter().map(|(k, v)| if *v > 1 { format!("{k} x{v}") } else { k.clone() }).collect::<Vec<_>>().join(", ");
                    let foe_human: String = foes
                        .iter()
                        .map(|(k, v)| {
                            let nm: String = human::actor_name(k);
                            if *v > 1 { format!("{nm} ×{v}") } else { nm }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let mk_g: Option<&Json> = matched_key.and_then(|k| modkit_gates.get(k));
                    let (gate_in_goal, gate_status, _): (bool, &str, &str) = gate_eval(mk_g, &d.base, stem.contains("Gate") || stem.contains("Defeat"));
                    let has_enemies: bool = !foes.is_empty();
                    aigroups.push(
                        Json::obj()
                            .with("key", gkey.as_str().into())
                            .with("map", d.base.as_str().into())
                            .with("map_label", human::map_name(&d.base).into())
                            .with("area", d.area.as_str().into())
                            .with("logic", stem.into())
                            .with("logic_label", human::module_name(stem).into())
                            .with("refs", Json::Int(refs_n))
                            .with("enemies", foe_str.into())
                            .with("enemies_label", foe_human.into())
                            .with("enemy_count", Json::Int(foes.values().sum()))
                            .with("in_gates", Json::Bool(mk_g.is_some()))
                            .with("has_enemies", Json::Bool(has_enemies))
                            .with("in_goal", gate_in_goal.into())
                            .with("status", gate_status.into()),
                    );
                }
            }
        }

        for (rel, doc) in &docs {
            let file_kind: &str = if rel.ends_with("_Static.bcett.byml.zs") { "Static" } else { "Dynamic" };
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(gy) = a.get("Gyaml").and_then(Node::as_str) else {
                    continue;
                };
                if !gy.starts_with("Enemy_") {
                    continue;
                }
                let h: u64 = hash_of(a).unwrap_or(0);
                let hex_h: String = format!("{h:016x}");
                *kind_counts.entry(gy.to_string()).or_insert(0) += 1;
                let km: &mut Vec<String> = kind_maps.entry(gy.to_string()).or_default();
                if !km.contains(&d.base) {
                    km.push(d.base.clone());
                }
                let pos: [f64; 3] = vec3(a.get("Translate")).unwrap_or([0.0; 3]);
                let gkeys: Vec<Json> = actor_groups.get(&h).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
                let mk_p: Option<&Json> = modkit_placements.get(&hex_h);
                let in_goal: bool = (mk_p.is_some() || !has_goal) && in_goal(mk_p, gy, not_goal);
                let row: Json = Json::obj()
                    .with("hash", h.to_string().into())
                    .with("hex", hex_h.as_str().into())
                    .with("kind", gy.into())
                    .with("kind_label", human::actor_name(gy).into())
                    .with("map", d.base.as_str().into())
                    .with("map_label", human::map_name(&d.base).into())
                    .with("area", d.area.as_str().into())
                    .with("file", file_kind.into());
                let base_row: Json = with_goal_fields(row, mk_p, gy, in_goal)
                    .with("pos", Json::Arr(pos.iter().map(|v| Json::Num((v * 100.0).round() / 100.0)).collect()))
                    .with("groups", Json::Arr(gkeys));
                placements.push(with_fit_fields(base_row, fits_by_key.get(&hex_h)));
            }
        }
    }

    placements.extend(all_rows.iter().filter(|r| r.get("source").and_then(Json::as_str) == Some("extra")).map(|r| {
        let key: String = r.get("id").and_then(Json::as_str).unwrap_or("").to_lowercase();
        with_fit_fields(added_row(&lib.defs, r, not_goal), fits_by_key.get(&key))
    }));

    let mut kinds_out: Vec<Json> = Vec::new();
    let mut all_kinds: BM<String, bool> = BM::new();
    for k in kind_counts.keys() {
        all_kinds.insert(k.clone(), false);
    }
    if let Some(Json::Obj(mk)) = modkit_kinds {
        for (k, v) in mk {
            let custom: bool = v.get("source").and_then(Json::as_str) == Some("custom");
            all_kinds.entry(k.clone()).or_insert(custom);
        }
    }
    if let Ok(files) = lib.fs.list("Pack/Actor") {
        for f in files {
            if let Some(stem) = f.strip_prefix("Pack/Actor/").and_then(|s| s.strip_suffix(".pack.zs"))
                && stem.starts_with("Enemy_")
            {
                all_kinds.entry(stem.to_string()).or_insert(false);
            }
        }
    }
    for m in &lib.mods {
        for e in fs::read_dir(m.root.join("Pack").join("Actor")).into_iter().flatten().flatten() {
            let nm: String = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = nm.strip_suffix(".pack.zs")
                && stem.starts_with("Enemy_")
            {
                let custom: bool = lib.fs.read_opt(&format!("Pack/Actor/{stem}.pack.zs")).ok().flatten().is_none();
                all_kinds.insert(stem.to_string(), custom);
            }
        }
    }

    for (k, custom) in all_kinds {
        let mk_rec: Option<&Json> = modkit_kinds.and_then(|j| j.get(&k));
        let is_custom: bool = custom || mk_rec.and_then(|r| r.get("source")).and_then(Json::as_str) == Some("custom");
        let name: String = mk_rec.and_then(|r| r.get("name")).and_then(Json::as_str).map(str::to_string).unwrap_or_else(|| k.trim_start_matches("Enemy_").replace('_', " "));
        let family: &str = mk_rec.and_then(|r| r.get("family")).and_then(Json::as_str).unwrap_or("");
        let base: &str = mk_rec.and_then(|r| r.get("base")).and_then(Json::as_str).unwrap_or("");
        let rank: i64 = mk_rec.and_then(|r| r.get("rank")).and_then(Json::as_i64).unwrap_or(0);
        let movement: &str = mk_rec.and_then(|r| r.get("movement")).and_then(Json::as_str).unwrap_or("");
        let reason: &str = mk_rec.and_then(|r| r.get("cannot_be_placed_reason")).and_then(Json::as_str).unwrap_or("");
        let can_be_invisible: Json = match mk_rec.and_then(|r| r.get("can_be_invisible")) {
            Some(Json::Bool(b)) => Json::Bool(*b),
            _ => Json::Null,
        };
        let cannot_be_invisible_reason: &str = mk_rec.and_then(|r| r.get("cannot_be_invisible_reason")).and_then(Json::as_str).unwrap_or("");
        let enhanced: &str = mk_rec.and_then(|r| r.get("enhanced")).and_then(Json::as_str).unwrap_or("todo");
        let in_json: bool = mk_rec.is_some();
        let count: i64 = *kind_counts.get(&k).unwrap_or(&0);
        let (in_goal, status): (bool, &'static str) =
            kind_classification(mk_rec, &k, is_custom, has_modkit, standing_kinds.contains(&k), count, not_goal);
        let can_kill: &str = mk_rec.and_then(|r| r.get("can_kill")).and_then(Json::as_str).unwrap_or("");
        let pairs: String = mk_rec
            .and_then(|r| r.get("dies_by_combo"))
            .and_then(Json::as_arr)
            .map(|combos| {
                combos
                    .iter()
                    .filter_map(Json::as_arr)
                    .map(|pair| pair.iter().filter_map(Json::as_str).collect::<Vec<_>>().join(" + "))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let mut kills_obj: Json = Json::obj();
        for (w, field) in [
            ("sword", "dies_by_sword"),
            ("bomb", "dies_by_bomb"),
            ("boomerang", "dies_by_boomerang"),
            ("stick", "dies_by_stick"),
            ("slingshot", "dies_by_slingshot"),
            ("hammer", "dies_by_hammer"),
            ("dins_fire", "dies_by_dins_fire"),
            ("hookshot", "dies_by_hookshot"),
            ("shield", "dies_by_shield"),
            ("bow", "dies_by_bow"),
            ("fire_arrow", "dies_by_fire_arrows"),
        ] {
            let v: Json = match mk_rec.and_then(|r| r.get(field)) {
                Some(Json::Bool(b)) => Json::Bool(*b),
                _ => Json::Null,
            };
            kills_obj = kills_obj.with(w, v);
        }
        let maps: &[String] = kind_maps.get(&k).map_or(&[][..], Vec::as_slice);
        kinds_out.push(
            Json::obj()
                .with("kind", k.as_str().into())
                .with("name", name.into())
                .with("can_kill", can_kill.into())
                .with("pairs", pairs.into())
                .with("kills", kills_obj)
                .with("custom", is_custom.into())
                .with("base", base.into())
                .with("family", family.into())
                .with("rank", Json::Int(rank))
                .with("movement", movement.into())
                .with("can_be_randomly_placed", flag(mk_rec, "can_be_randomly_placed").into())
                .with("can_be_hand_placed", flag(mk_rec, "can_be_hand_placed").into())
                .with("can_guard", mk_rec.and_then(|r| r.get("can_guard")).and_then(Json::as_bool).unwrap_or(true).into())
                .with("cannot_guard_reason", mk_rec.and_then(|r| r.get("cannot_guard_reason")).and_then(Json::as_str).unwrap_or("").into())
                .with("in_goal", in_goal.into())
                .with("status", status.into())
                .with("reason", reason.into())
                .with("can_be_invisible", can_be_invisible)
                .with("cannot_be_invisible_reason", cannot_be_invisible_reason.into())
                .with("enhanced", enhanced.into())
                .with("in_json", Json::Bool(in_json))
                .with("record", mk_rec.cloned().unwrap_or(Json::Null))
                .with("placements", Json::Int(count))
                .with("maps", Json::Int(maps.len() as i64)),
        );
    }

    let mut gates_out: Vec<Json> = Vec::with_capacity(modkit_gates.len());
    for (id, rec) in &modkit_gates {
        let custom: bool = id.starts_with("extra/");
        let wall: Option<&Json> = crate::gates::wall(rec);
        let name: &str = wall.and_then(|b| b.get("name")).and_then(Json::as_str).unwrap_or("");
        let rec_map: &str = rec.get("map").and_then(Json::as_str).unwrap_or("");
        let wall_map: Option<&str> = wall.and_then(|b| b.get("map")).and_then(Json::as_str).filter(|s| !s.is_empty());
        let prefix: Option<&str> = if !custom { id.split_once('/').map(|(p, _)| p).filter(|s| !s.is_empty()) } else { None };
        let map: &str = wall_map.or(prefix).unwrap_or(rec_map);
        let held: bool = crate::gates::held(rec);
        let walls: usize = wall.and_then(|b| b.get("walls")).and_then(Json::as_arr).map_or(0, |w| w.len());
        let has_zone: bool = crate::gates::enemies(rec).and_then(|e| e.get("zone")).is_some_and(|z| !matches!(z, Json::Null));
        let mut guard_ids: BS<&str> = BS::new();
        if let Some(pls) = gate_placements.get(id.as_str()) {
            for p in pls {
                guard_ids.insert(p.as_str());
            }
        }
        for w in rec.get("watches").and_then(Json::as_arr).unwrap_or(&[]) {
            if let Some(p) = w.get("placement").and_then(Json::as_str).filter(|s| !s.is_empty()) {
                guard_ids.insert(p);
            }
        }
        let guards: usize = guard_ids.len();
        let eval_map: &str = if rec_map.is_empty() { map } else { rec_map };
        let (in_goal, status, reason): (bool, &str, &str) = gate_eval(Some(rec), eval_map, true);
        let graph_key: Option<&str> = matched_group_keys.get(id.as_str()).map(String::as_str);
        let gate_sources: Json = match graph_key {
            Some(_) => Json::strs(["gates.json", "romfs"]),
            None => Json::strs(["gates.json"]),
        };
        let graph_key_json: Json = graph_key.map_or(Json::Null, Json::from);
        let guard_ids_json: Json = Json::strs(guard_ids.iter().copied());
        let guard_kind_json: Json = crate::gates::enemies(rec).and_then(|e| e.get("guard_kind")).cloned().unwrap_or(Json::Null);
        let opens_json: Json = rec.get("opens").cloned().unwrap_or(Json::Null);
        let cannot_use_json: Json = rec.get("cannot_be_used_reason").cloned().unwrap_or(Json::Null);
        let can_swap: bool = rec.get("can_be_swapped").and_then(Json::as_bool).unwrap_or(false);
        let cannot_swap_json: Json = rec.get("cannot_be_swapped_reason").cloned().unwrap_or(Json::Null);
        let room_json: Json = rec.get("room").cloned().unwrap_or(Json::Null);
        let setting_json: Json = rec.get("setting").cloned().unwrap_or(Json::Null);
        let special_json: Json = rec.get("special").cloned().unwrap_or(Json::Null);
        let timed: bool = rec.get("timed").and_then(Json::as_bool).unwrap_or(false);
        let cameras_json: Json = rec.get("cameras").cloned().unwrap_or(Json::Null);
        let playtest_json: Json = rec.get("playtest").cloned().unwrap_or(Json::Null);
        let targets_json: Json = rec.get("targets").cloned().unwrap_or(Json::Arr(Vec::new()));
        gates_out.push(
            Json::obj()
                .with("id", id.as_str().into())
                .with("name", name.into())
                .with("map", map.into())
                .with("custom", Json::Bool(custom))
                .with("held", Json::Bool(held))
                .with("can_be_used", Json::Bool(!held))
                .with("cannot_be_used_reason", cannot_use_json)
                .with("can_be_swapped", Json::Bool(can_swap))
                .with("cannot_be_swapped_reason", cannot_swap_json)
                .with("opens", opens_json)
                .with("walls", Json::Int(walls as i64))
                .with("has_zone", Json::Bool(has_zone))
                .with("guards", Json::Int(guards as i64))
                .with("guard_ids", guard_ids_json)
                .with("guard_kind", guard_kind_json)
                .with("room", room_json)
                .with("setting", setting_json)
                .with("special", special_json)
                .with("timed", Json::Bool(timed))
                .with("cameras", cameras_json)
                .with("playtest", playtest_json)
                .with("targets", targets_json)
                .with("in_goal", Json::Bool(in_goal))
                .with("status", status.into())
                .with("reason", reason.into())
                .with("sources", gate_sources)
                .with("graph_key", graph_key_json),
        );
    }

    let placements_goal: Json = if from.has_placements_goal() { placements_goal_summary(all_rows) } else { from.no_goal() };
    let kinds_goal: Json = if from.has_kinds_goal() {
        kinds_goal_summary(modkit_kinds.and_then(Json::as_obj).unwrap_or(&[]), &standing_kinds, not_goal)
    } else {
        from.no_goal()
    };
    let gates_goal: Json = if from.has_gates_goal() { gates_goal_summary(&modkit_gates) } else { from.no_goal() };
    let hazards: Json = hazards_summary(from.hazards.as_ref());
    let sources: Json = Json::obj()
        .with("romfs", true.into())
        .with("mod", lib.mods.first().map(|m| Json::from(m.name.as_str())).unwrap_or(Json::Null))
        .with("modkit", has_modkit.into())
        .with("tables", from.source.as_str().into())
        .with("can_save_kinds", Json::Bool(can_save_kinds));
    Ok(Json::obj()
        .with("sources", sources)
        .with("placements_goal", placements_goal)
        .with("kinds_goal", kinds_goal)
        .with("gates_goal", gates_goal)
        .with("kinds", Json::Arr(kinds_out))
        .with("placements", Json::Arr(placements))
        .with("groups", Json::Arr(aigroups))
        .with("gates", Json::Arr(gates_out))
        .with("hazards", hazards))
}

fn set_obj_field(pairs: &mut Vec<(String, Json)>, key: &str, val: Option<Json>) {
    if let Some(pos) = pairs.iter().position(|(k, _)| k == key) {
        match val {
            Some(v) => pairs[pos].1 = v,
            None => {
                pairs.remove(pos);
            }
        }
    } else if let Some(v) = val {
        pairs.push((key.to_string(), v));
    }
}

fn apply_kind_edit(id: &str, pairs: &mut Vec<(String, Json)>, patch: &[(String, Json)]) -> Hr<bool> {
    let mut changed: bool = false;
    for (field, val) in patch {
        match field.as_str() {
            "name" | "family" => {
                let s: &str = val.as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| Fail::bad(&format!("{id}.{field} must be a non-empty string")))?;
                let next: Json = Json::Str(s.to_string());
                if pairs.iter().find(|(k, _)| k == field).map(|(_, v)| v) != Some(&next) {
                    set_obj_field(pairs, field, Some(next));
                    changed = true;
                }
            }
            "rank" => match val {
                Json::Null => {
                    if pairs.iter().any(|(k, _)| k == "rank") {
                        set_obj_field(pairs, "rank", None);
                        changed = true;
                    }
                }
                _ => {
                    let n: i64 = val.as_i64().ok_or_else(|| Fail::bad(&format!("{id}.rank must be an integer 1..=10 or null")))?;
                    if !(1..=10).contains(&n) {
                        return Err(Fail::bad(&format!("{id}.rank must be from 1 to 10")));
                    }
                    let next: Json = Json::Int(n);
                    if pairs.iter().find(|(k, _)| k == "rank").map(|(_, v)| v) != Some(&next) {
                        set_obj_field(pairs, "rank", Some(next));
                        changed = true;
                    }
                }
            },
            "can_be_invisible" => {
                let b: bool = val.as_bool().ok_or_else(|| Fail::bad(&format!("{id}.can_be_invisible must be true or false")))?;
                let next: Json = Json::Bool(b);
                if pairs.iter().find(|(k, _)| k == "can_be_invisible").map(|(_, v)| v) != Some(&next) {
                    set_obj_field(pairs, "can_be_invisible", Some(next));
                    changed = true;
                }
                if b && pairs.iter().any(|(k, _)| k == "cannot_be_invisible_reason") {
                    set_obj_field(pairs, "cannot_be_invisible_reason", None);
                    changed = true;
                }
            }
            "cannot_be_invisible_reason" | "cannot_be_placed_reason" => {
                let text: Option<String> = match val {
                    Json::Null => None,
                    Json::Str(s) => {
                        let t: &str = s.trim();
                        if t.is_empty() { None } else { Some(t.to_string()) }
                    }
                    _ => return Err(Fail::bad(&format!("{id}.{field} must be a string or null"))),
                };
                let next: Option<Json> = text.map(Json::Str);
                if pairs.iter().find(|(k, _)| k == field).map(|(_, v)| v) != next.as_ref() {
                    set_obj_field(pairs, field, next);
                    changed = true;
                }
            }
            "enhanced" => {
                let s: &str = val.as_str().ok_or_else(|| Fail::bad(&format!("{id}.enhanced must be todo, wip, or done")))?;
                if !matches!(s, "todo" | "wip" | "done") {
                    return Err(Fail::bad(&format!("{id}.enhanced must be todo, wip, or done")));
                }
                let next: Json = Json::Str(s.to_string());
                if pairs.iter().find(|(k, _)| k == "enhanced").map(|(_, v)| v) != Some(&next) {
                    set_obj_field(pairs, "enhanced", Some(next));
                    changed = true;
                }
            }
            _ => return Err(Fail::bad(&format!("unsupported editable enemy kind field: {field}"))),
        }
    }
    let invis_true: bool = pairs.iter().find(|(k, _)| k == "can_be_invisible").and_then(|(_, v)| v.as_bool()) == Some(true);
    if invis_true && pairs.iter().any(|(k, _)| k == "cannot_be_invisible_reason") {
        set_obj_field(pairs, "cannot_be_invisible_reason", None);
        changed = true;
    }
    let invis_false: bool = pairs.iter().find(|(k, _)| k == "can_be_invisible").and_then(|(_, v)| v.as_bool()) == Some(false);
    let has_invis_why: bool = pairs.iter().find(|(k, _)| k == "cannot_be_invisible_reason").and_then(|(_, v)| v.as_str()).is_some_and(|s| !s.trim().is_empty());
    if invis_false && !has_invis_why {
        return Err(Fail::bad(&format!("{id}: cannot_be_invisible_reason is required when can_be_invisible is false")));
    }
    let placed_false: bool = pairs.iter().find(|(k, _)| k == "can_be_hand_placed").and_then(|(_, v)| v.as_bool()) == Some(false);
    let has_placed_why: bool = pairs.iter().find(|(k, _)| k == "cannot_be_placed_reason").and_then(|(_, v)| v.as_str()).is_some_and(|s| !s.trim().is_empty());
    if placed_false && !has_placed_why {
        return Err(Fail::bad(&format!("{id}: cannot_be_placed_reason is required when can_be_hand_placed is false")));
    }
    Ok(changed)
}

pub fn save_kinds(data_dir: Option<&P>, body: &Json) -> Hr<Json> {
    let data: &P = data_dir.ok_or_else(|| Fail::new(404, "no data folder is open for enemy_kinds.json"))?;
    let edits_obj: &[(String, Json)] = body.get("edits").and_then(Json::as_obj).ok_or_else(|| Fail::bad("edits object is required"))?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let kinds_path: PB = data.join("enemy_kinds.json");
    let raw: String = fs::read_to_string(&kinds_path).map_err(|e| Fail::new(422, &format!("enemy_kinds.json: {e}")))?;
    let mut doc: Json = json::parse_with(&raw, &BIG_JSON).map_err(|e| Fail::new(422, &format!("enemy_kinds.json: {e}")))?;
    let Json::Obj(ref mut records) = doc else {
        return Err(Fail::new(422, "enemy_kinds.json must be a JSON object"));
    };
    let mut saved: usize = 0;
    for (id, patch_j) in edits_obj {
        let patch: &[(String, Json)] = patch_j.as_obj().ok_or_else(|| Fail::bad(&format!("edits.{id} must be an object")))?;
        let rec: &mut Json = records
            .iter_mut()
            .find(|(k, _)| k == id)
            .map(|(_, v)| v)
            .ok_or_else(|| Fail::bad(&format!("unknown enemy kind: {id}")))?;
        let Json::Obj(pairs) = rec else {
            return Err(Fail::new(422, &format!("enemy_kinds.json entry {id} is not an object")));
        };
        if apply_kind_edit(id, pairs, patch)? {
            saved += 1;
        }
    }
    if saved > 0 {
        let mut out: String = doc.pretty();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        let seq: u64 = KINDS_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp: PB = kinds_path.with_file_name(format!(".enemy_kinds.json.{}.{seq}.tmp", std::process::id()));
        fs::write(&tmp, out.as_bytes()).map_err(|e| Fail::new(500, &format!("failed to write enemy_kinds.json: {e}")))?;
        if let Err(e) = fs::rename(&tmp, &kinds_path) {
            let _ = fs::remove_file(&tmp);
            return Err(Fail::new(500, &format!("failed to save enemy_kinds.json: {e}")));
        }
    }
    Ok(Json::obj()
        .with("ok", Json::Bool(true))
        .with("saved", Json::Int(saved as i64))
        .with("path", kinds_path.to_string_lossy().as_ref().into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_json_file_returns_none() {
        assert!(read_json_file(P::new("no-such-file-12345.json")).is_none());
    }

    #[test]
    fn kind_and_placement_status_follow_goal_rules() {
        let empty: BS<String> = BS::new();
        let kind = |random: bool, hand: bool, reason: &str| {
            Json::obj().with("can_be_randomly_placed", random.into()).with("can_be_hand_placed", hand.into()).with("cannot_be_placed_reason", reason.into())
        };
        assert_eq!(kind_classification(None, "Enemy_Foo", false, true, false, 0, &empty), (false, "out_of_scope"));
        assert_eq!(kind_classification(Some(&kind(false, false, "needs fixing: despawns")), "Enemy_Foo", false, true, true, 1, &empty), (true, "needs_work"));
        assert_eq!(kind_classification(Some(&kind(false, false, "handson-7 FAIL")), "Enemy_Foo", true, true, false, 0, &empty), (true, "broken"));
        for (random, hand) in [(true, true), (true, false), (false, true)] {
            assert_eq!(kind_classification(Some(&kind(random, hand, "")), "Enemy_Foo", false, true, false, 0, &empty), (true, "ready"), "{random} {hand}");
        }
        let mimic: Json = kind(false, false, "a mimic").with("type", "mimic".into());
        assert_eq!(kind_classification(Some(&mimic), "Enemy_FlyingPot", false, true, false, 0, &empty), (true, "needs_work"));
        assert_eq!(kind_classification(Some(&mimic), "Enemy_FlyingPot_Dictionary", false, true, false, 0, &empty), (false, "out_of_scope"));
        let boss: Json = kind(false, false, "untested").with("type", "boss".into());
        assert_eq!(kind_classification(Some(&boss), "Enemy_DungeonBoss_Gohma", false, true, false, 0, &empty), (false, "out_of_scope"));
        let ok: Json = Json::obj().with("can_be_swapped", true.into());
        assert_eq!(placement_status(Some(&ok), true), "swapped");
    }

    #[test]
    fn excluded_goal_reasons_are_filtered() {
        assert!(is_excluded_goal_reason("replaced by custom copy Enemy_C_Keese"));
        assert!(is_excluded_goal_reason("out of scope: boss"));
        assert!(is_excluded_goal_reason("always-respawning hazard"));
        assert!(!is_excluded_goal_reason("needs fixing: despawns"));
        assert!(!is_excluded_goal_reason(""));
    }

    #[test]
    fn gate_eval_shares_scope_and_status_rules() {
        let row = |src: &str, lock: &str, can: bool, why: Option<&str>| -> Json {
            ootrr_core::json::parse(&format!(r#"{{"source":"{src}","locks":[{lock}],"can_be_swapped":{can},"cannot_be_swapped_reason":{}}}"#, why.map_or("null".to_string(), |w| format!("\"{w}\"")))).unwrap()
        };
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"enemies"}"#, true, None)), "HyruleField", false), (true, "swapped", ""));
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"silver_rupees"}"#, false, Some("the silver rupee shuffle does not handle this room yet"))), "IceCavern", false), (false, "out of scope", "the silver rupee shuffle does not handle this room yet"));
        assert_eq!(gate_eval(Some(&row("extra", "", false, Some("needs fixing: held"))), "LostWood", false), (true, "needs fixing", "needs fixing: held"));
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"enemies"},{"type":"switch"}"#, false, Some("handson-7 FAIL"))), "Jabu", false).1, "needs fixing");
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"small_key"}"#, false, Some("not this work"))), "ForestTemple", true), (false, "out of scope", "not this work"));
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"enemies"}"#, false, Some("kept room: story fight"))), "DeathMountainCrater", true).0, false);
        assert_eq!(gate_eval(Some(&row("vanilla", r#"{"type":"enemies"}"#, true, None)), "DreamWorld", true), (true, "swapped", ""));
        assert_eq!(gate_eval(None, "DreamWorld", true), (false, "out of scope", ""));
        assert_eq!(gate_eval(None, "KokiriForest", true), (true, "in scope, not yet", ""));
        assert_eq!(gate_eval(None, "KokiriForest", false), (false, "out of scope", ""));
    }

    #[test]
    fn the_gate_goal_of_the_real_data_counts_as_goal_status_does() {
        let all: Json = ootrr_core::json::parse(ootrr_core::enemy_rando::data::GATES).unwrap();
        let rows: Vec<(bool, &str, &str)> = all.as_obj().unwrap().iter().map(|(_, r)| gate_eval(Some(r), "", true)).collect();
        let goal: usize = rows.iter().filter(|r| r.0).count();
        let done: usize = rows.iter().filter(|r| r.1 == "swapped").count();
        let fixing: usize = rows.iter().filter(|r| r.1 == "needs fixing").count();
        println!("GATES GOAL {done} / {goal} done, {fixing} needs fixing, {} untested, {} out of scope", goal - done - fixing, rows.len() - goal);
        assert!(done <= goal && goal <= rows.len() && done > 0);
    }

    #[test]
    fn kinds_and_gates_goals_count_what_is_done_and_what_is_left() {
        let kind = |random: bool, hand: bool, reason: &str| {
            Json::obj().with("can_be_randomly_placed", random.into()).with("can_be_hand_placed", hand.into()).with("cannot_be_placed_reason", reason.into())
        };
        let kinds: Vec<(String, Json)> = vec![
            ("Enemy_Keese".into(), kind(true, true, "")),
            ("Enemy_Wolfos".into(), kind(false, false, "needs fixing: freezes")),
            ("Enemy_Amos".into(), kind(false, false, "untested")),
            ("Enemy_C_New".into(), kind(true, true, "").with("source", "custom".into())),
            ("Enemy_HandOnly".into(), kind(false, true, "untested")),
            ("Enemy_Excluded".into(), kind(true, true, "")),
            ("Enemy_Old".into(), kind(false, false, "replaced by custom copy")),
            ("Enemy_Nowhere".into(), kind(true, true, "")),
        ];
        let standing: BS<String> = ["Enemy_Keese", "Enemy_Wolfos", "Enemy_Amos", "Enemy_HandOnly", "Enemy_Excluded", "Enemy_Old"].iter().map(|s| s.to_string()).collect();
        let not_goal: BS<String> = BS::from(["Enemy_Excluded".to_string()]);
        let n = |g: &Json, f: &str| g.get(f).and_then(Json::as_i64).unwrap();
        let g: Json = kinds_goal_summary(&kinds, &standing, &not_goal);
        assert_eq!((n(&g, "done"), n(&g, "goal_total"), n(&g, "needs_fixing"), n(&g, "untested"), n(&g, "out_of_goal")), (5, 7, 1, 1, 1));
        assert_eq!((n(&g, "can_be_randomly_placed"), n(&g, "can_be_hand_placed")), (4, 5));
        assert_eq!(g.get("pct").and_then(Json::as_f64), Some(71.4));

        let gate = |is_gate: bool, swapped: bool, reason: &str| {
            let locks: Vec<Json> = if is_gate { vec![Json::obj().with("type", "enemies".into())] } else { Vec::new() };
            Json::obj().with("map", "KokiriForest".into()).with("source", "vanilla".into()).with("locks", Json::Arr(locks)).with("can_be_swapped", swapped.into()).with("cannot_be_swapped_reason", reason.into())
        };
        let gates: BM<String, Json> = BM::from([
            ("a".to_string(), gate(true, true, "")),
            ("b".to_string(), gate(true, false, "needs fixing: every guard is kept for its own reason")),
            ("c".to_string(), gate(true, false, "live FAIL (s1)")),
            ("d".to_string(), gate(true, false, "untested")),
            ("e".to_string(), gate(true, false, "every guard is left as it is")),
            ("f".to_string(), gate(true, false, "kept room: a cutscene")),
            ("g".to_string(), gate(false, true, "")),
        ]);
        let g: Json = gates_goal_summary(&gates);
        assert_eq!((n(&g, "done"), n(&g, "goal_total"), n(&g, "needs_fixing"), n(&g, "untested"), n(&g, "out_of_goal")), (1, 4, 2, 1, 3));
        assert_eq!(gate_eval(gates.get("c"), "KokiriForest", true).1, "needs fixing");
    }

    #[test]
    fn summary_splits_gates_and_groups_and_deduplicates_guards() {
        use std::path::PathBuf as PB;
        use ootrr_core::zs::compress_raw;
        use crate::actors::Actors;

        let root: PB = std::env::temp_dir().join(format!("ootrr-devtools-tables-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game: PB = root.join("game");
        let data_d: PB = root.join("data");
        fs::create_dir_all(&data_d).unwrap();

        let write_banc = |area: &str, body: &str, actors: Vec<Node>, groups: Vec<Node>| {
            let doc: Byml = Byml {
                root: Node::Map(vec![
                    ("Actors".into(), Node::Arr(actors)),
                    ("AiGroups".into(), Node::Arr(groups)),
                ]),
                version: 7,
                big: false,
            };
            let rel: PB = game.join(format!("Banc/{area}/{body}_Static.bcett.byml.zs"));
            fs::create_dir_all(rel.parent().unwrap()).unwrap();
            fs::write(rel, compress_raw(&doc.write().unwrap(), None).unwrap()).unwrap();
        };

        let actor = |h: u64, gy: &str| {
            Node::Map(vec![
                ("Gyaml".into(), Node::Str(gy.to_string())),
                ("Hash".into(), Node::U64(h)),
                ("Translate".into(), Node::Arr(vec![Node::F32(1.0), Node::F32(2.0), Node::F32(3.0)])),
            ])
        };
        let group = |h: u64, logic: &str, refs: &[u64]| {
            let rs: Vec<Node> = refs.iter().map(|r| Node::Map(vec![("Reference".into(), Node::U64(*r))])).collect();
            Node::Map(vec![
                ("Hash".into(), Node::U64(h)),
                ("Logic".into(), Node::Str(logic.to_string())),
                ("References".into(), Node::Arr(rs)),
            ])
        };

        write_banc(
            "BottomOfTheWell",
            "BottomOfTheWell",
            vec![actor(101, "Enemy_DeadHand")],
            vec![
                group(1, "Logic/Root/Dungeon/BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.root.ain", &[101]),
                group(2, "Logic/Module/Room/Custom_Gate_Room.logic.module.ainb", &[]),
            ],
        );
        write_banc(
            "DeathMountainCrater",
            "DeathMountainCrater_Adult",
            vec![actor(201, "Enemy_Dinolfos")],
            vec![group(3, "Logic/Module/Hole/HidingHole_Level_Hole_25_Prefab_784f.logic.module.ain", &[201])],
        );

        let gates_json: &str = r#"{
            "BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c": {
                "map": "BottomOfTheWell",
                "locks": [{"type": "enemies"}],
                "can_be_swapped": true,
                "cannot_be_swapped_reason": null,
                "watches": [{"placement": "101"}, {"placement": "102"}]
            },
            "DeathMountainCrater_Adult/HidingHole_Level_Hole_25_Prefab_784f": {
                "map": "DeathMountainCrater",
                "locks": [{"type": "small_key"}],
                "can_be_swapped": false,
                "cannot_be_swapped_reason": "not a gate: test",
                "watches": [{"placement": "201"}]
            },
            "extra/gate_05": {
                "source": "extra",
                "map": "ZoraRiver",
                "watches": [{"placement": "extra/gate/05/0"}, {"placement": "extra/gate/05/1"}],
                "targets": [{
                    "kind": "wall",
                    "style": "enemy_barrier_08",
                    "name": "River barrier",
                    "map": "ZoraRiver_Child",
                    "walls": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0]]]
                }],
                "locks": [],
                "can_have": {"enemies": {"guard_kind": null, "more_kind": null, "zone": {"center": [0.0, 0.0, 0.0], "half": [1.0, 1.0], "height": 4.0, "yaw": 0.0}}},
                "can_be_swapped": true,
                "cannot_be_swapped_reason": null,
                "can_be_used": true,
                "cannot_be_used_reason": null
            },
            "extra/gate_07": {
                "source": "extra",
                "map": "LostWood",
                "watches": [{"placement": "extra/gate/07/0"}],
                "targets": [{
                    "kind": "wall",
                    "style": "enemy_barrier_08",
                    "name": "Held barrier",
                    "map": "",
                    "walls": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]]
                }],
                "locks": [],
                "can_have": {"enemies": {"guard_kind": null, "more_kind": null, "zone": null}},
                "can_be_swapped": false,
                "cannot_be_swapped_reason": "needs fixing: held",
                "can_be_used": false,
                "cannot_be_used_reason": "needs fixing: held"
            }
        }"#;
        fs::write(data_d.join("gates.json"), gates_json).unwrap();

        let placements_json: &str = r#"[
            {"id": "extra/gate/05/0", "hash": null, "scope": "enemy", "kind": "Enemy_Tektite_Blue", "gate": "extra/gate_05"},
            {"id": "extra/gate/05/2", "hash": null, "scope": "enemy", "kind": "Enemy_Tektite_Blue", "gate": "extra/gate_05"},
            {"id": "extra/gate/07/0", "hash": null, "scope": "enemy", "kind": "Enemy_Wolfos", "gate": "extra/gate_07"}
        ]"#;
        fs::write(data_d.join("enemy_placements.json"), placements_json).unwrap();

        let defs: Vec<Def> = vec![
            Def { base: "BottomOfTheWell".into(), area: "BottomOfTheWell".into(), body: "BottomOfTheWell".into(), tiles: BS::new(), variant: false },
            Def { base: "DeathMountainCrater_Adult".into(), area: "DeathMountainCrater".into(), body: "DeathMountainCrater_Adult".into(), tiles: BS::new(), variant: false },
        ];
        let mut lib: Library = Library { fs: crate::files::tests::folder(&game), defs, mods: Vec::new(), actors: Actors::default() };
        let res: Json = summary(&mut lib, &Tables::folder(&data_d), &BS::new(), false).unwrap();

        let shown: String = format!("no goal data in {}", crate::gs::shown(&data_d));
        assert_eq!(res.get("placements_goal").and_then(|g| g.get("no_data")).and_then(Json::as_str), Some(shown.as_str()));
        assert_eq!(res.get("kinds_goal").and_then(|g| g.get("no_data")).and_then(Json::as_str), Some(shown.as_str()));
        assert_eq!(res.get("gates_goal").and_then(|g| g.get("goal_total")).and_then(Json::as_i64), Some(3));

        let groups: &[Json] = res.get("groups").and_then(Json::as_arr).unwrap();
        assert_eq!(groups.len(), 3);
        let by_key = |k: &str| -> &Json {
            groups.iter().find(|r| r.get("key").and_then(Json::as_str) == Some(k)).unwrap()
        };
        let botw_grp: &Json = by_key("BottomOfTheWell/BottomOfTheWell_Static#1");
        assert_eq!(botw_grp.get("in_gates"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("has_enemies"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(botw_grp.get("status").and_then(Json::as_str), Some("swapped"));
        assert_eq!(botw_grp.get("logic").and_then(Json::as_str), Some("BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.root"));

        let custom_grp: &Json = by_key("BottomOfTheWell/BottomOfTheWell_Static#2");
        assert_eq!(custom_grp.get("in_gates"), Some(&Json::Bool(false)));
        assert_eq!(custom_grp.get("has_enemies"), Some(&Json::Bool(false)));
        assert_eq!(custom_grp.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(custom_grp.get("status").and_then(Json::as_str), Some("in scope, not yet"));

        let dmc_grp: &Json = by_key("DeathMountainCrater/DeathMountainCrater_Adult_Static#3");
        assert_eq!(dmc_grp.get("in_gates"), Some(&Json::Bool(true)));
        assert_eq!(dmc_grp.get("has_enemies"), Some(&Json::Bool(true)));
        assert_eq!(dmc_grp.get("in_goal"), Some(&Json::Bool(false)));
        assert_eq!(dmc_grp.get("status").and_then(Json::as_str), Some("out of scope"));

        let gates: &[Json] = res.get("gates").and_then(Json::as_arr).unwrap();
        assert_eq!(gates.len(), 4);
        let gate_of = |id: &str| -> &Json {
            gates.iter().find(|r| r.get("id").and_then(Json::as_str) == Some(id)).unwrap()
        };

        let g_botw: &Json = gate_of("BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c");
        assert_eq!(g_botw.get("custom"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("name").and_then(Json::as_str), Some(""));
        assert_eq!(g_botw.get("map").and_then(Json::as_str), Some("BottomOfTheWell"));
        assert_eq!(g_botw.get("held"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("walls").and_then(Json::as_i64), Some(0));
        assert_eq!(g_botw.get("has_zone"), Some(&Json::Bool(false)));
        assert_eq!(g_botw.get("guards").and_then(Json::as_i64), Some(2));
        assert_eq!(g_botw.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(g_botw.get("status").and_then(Json::as_str), Some("swapped"));
        assert_eq!(g_botw.get("reason").and_then(Json::as_str), Some(""));
        assert_eq!(g_botw.get("sources"), Some(&Json::strs(["gates.json", "romfs"])));
        assert_eq!(g_botw.get("graph_key").and_then(Json::as_str), Some("BottomOfTheWell/BottomOfTheWell_Static#1"));

        let g_dmc: &Json = gate_of("DeathMountainCrater_Adult/HidingHole_Level_Hole_25_Prefab_784f");
        assert_eq!(g_dmc.get("map").and_then(Json::as_str), Some("DeathMountainCrater_Adult"));
        assert_eq!(g_dmc.get("in_goal"), Some(&Json::Bool(false)));
        assert_eq!(g_dmc.get("status").and_then(Json::as_str), Some("out of scope"));
        assert_eq!(g_dmc.get("reason").and_then(Json::as_str), Some("not a gate: test"));
        assert_eq!(g_dmc.get("sources"), Some(&Json::strs(["gates.json", "romfs"])));
        assert_eq!(g_dmc.get("graph_key").and_then(Json::as_str), Some("DeathMountainCrater/DeathMountainCrater_Adult_Static#3"));

        let g_ex5: &Json = gate_of("extra/gate_05");
        assert_eq!(g_ex5.get("custom"), Some(&Json::Bool(true)));
        assert_eq!(g_ex5.get("name").and_then(Json::as_str), Some("River barrier"));
        assert_eq!(g_ex5.get("map").and_then(Json::as_str), Some("ZoraRiver_Child"));
        assert_eq!(g_ex5.get("held"), Some(&Json::Bool(false)));
        assert_eq!(g_ex5.get("walls").and_then(Json::as_i64), Some(2));
        assert_eq!(g_ex5.get("has_zone"), Some(&Json::Bool(true)));
        assert_eq!(g_ex5.get("guards").and_then(Json::as_i64), Some(3));
        assert_eq!(g_ex5.get("sources"), Some(&Json::strs(["gates.json"])));
        assert_eq!(g_ex5.get("graph_key"), Some(&Json::Null));

        let g_ex7: &Json = gate_of("extra/gate_07");
        assert_eq!(g_ex7.get("custom"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("map").and_then(Json::as_str), Some("LostWood"));
        assert_eq!(g_ex7.get("held"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("walls").and_then(Json::as_i64), Some(1));
        assert_eq!(g_ex7.get("has_zone"), Some(&Json::Bool(false)));
        assert_eq!(g_ex7.get("guards").and_then(Json::as_i64), Some(1));
        assert_eq!(g_ex7.get("in_goal"), Some(&Json::Bool(true)));
        assert_eq!(g_ex7.get("status").and_then(Json::as_str), Some("needs fixing"));
        assert_eq!(g_ex7.get("reason").and_then(Json::as_str), Some("needs fixing: held"));
        assert_eq!(g_ex7.get("sources"), Some(&Json::strs(["gates.json"])));
        assert_eq!(g_ex7.get("graph_key"), Some(&Json::Null));

        let goal_rows: &str = r#"[
            {"id": "a", "hash": "0000000000000065", "source": "vanilla", "scope": "enemy", "kind": "Enemy_DeadHand", "can_be_swapped": true, "spot_geometry_status": "verified"},
            {"id": "b", "hash": null, "source": "extra", "map": "DeathMountainCrater", "age": "adult", "pos": [1.0, 2.0, 3.0], "scope": "enemy", "kind": "Enemy_Wolfos", "can_be_swapped": true, "spot_geometry_status": "verified"}
        ]"#;
        fs::write(data_d.join("enemy_placements.json"), goal_rows).unwrap();
        let res: Json = summary(&mut lib, &Tables::folder(&data_d), &BS::new(), false).unwrap();
        let g: &Json = res.get("placements_goal").unwrap();
        assert_eq!(g.get("goal_total").and_then(Json::as_i64), Some(2));
        let rows: &[Json] = res.get("placements").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.iter().filter(|r| r.get("in_goal").and_then(Json::as_bool) == Some(true)).count(), 2);
        let added: &Json = rows.iter().find(|r| r.get("source").and_then(Json::as_str) == Some("extra")).unwrap();
        assert_eq!(added.get("id").and_then(Json::as_str), Some("b"));
        assert_eq!(added.get("map").and_then(Json::as_str), Some("DeathMountainCrater_Adult"));
        assert_eq!(added.get("status").and_then(Json::as_str), Some("swapped"));
        assert_eq!(added.get("pos").and_then(Json::as_arr).map(<[Json]>::len), Some(3));
        let goal_of = |hex: &str| -> Option<bool> {
            rows.iter().find(|r| r.get("hex").and_then(Json::as_str) == Some(hex)).and_then(|r| r.get("in_goal")).and_then(Json::as_bool)
        };
        assert_eq!(goal_of("0000000000000065"), Some(true));
        assert_eq!(goal_of("00000000000000c9"), Some(false));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn placements_goal_summary_matches_canonical_counts() {
        let rows: Vec<Json> = vec![
            Json::obj()
                .with("kind", "Enemy_Keese".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "ok".into())
                .with("spot_geometry_status", "verified".into()),
            Json::obj()
                .with("kind", "Enemy_Stalfos".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "ok".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Anubis".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "untested".into())
                .with("spot_geometry_status", "needs_fix".into()),
            Json::obj()
                .with("kind", "Enemy_Moblin".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", true.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "blocked".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Keese".into())
                .with("source", "vanilla".into())
                .with("scope", "enemy".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "auto_captured".into()),
            Json::obj()
                .with("kind", "Enemy_Wolfos".into())
                .with("source", "extra".into())
                .with("scope", "enemy".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", true.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "verified".into()),
            Json::obj()
                .with("kind", "Enemy_Skulltula_Gold".into())
                .with("source", "vanilla".into())
                .with("scope", "gold_skulltula".into())
                .with("in_goal", false.into())
                .with("can_be_swapped", false.into())
                .with("room_logic_status", "out_of_scope".into())
                .with("spot_geometry_status", "auto_captured".into()),
        ];

        let g: Json = placements_goal_summary(&rows);
        assert_eq!(g.get("goal_total").and_then(Json::as_i64), Some(4));
        assert_eq!(g.get("can_be_swapped").and_then(Json::as_i64), Some(2));
        assert_eq!(g.get("remaining").and_then(Json::as_i64), Some(2));
        assert_eq!(g.get("pct").and_then(Json::as_f64), Some(50.0));
        assert_eq!(g.get("both_ok_and_verified").and_then(Json::as_i64), Some(1));
        let rl: &Json = g.get("room_logic").unwrap();
        assert_eq!(rl.get("ok").and_then(Json::as_i64), Some(2));
        assert_eq!(rl.get("untested").and_then(Json::as_i64), Some(1));
        assert_eq!(rl.get("blocked").and_then(Json::as_i64), Some(1));
        let sg: &Json = g.get("spot_geometry").unwrap();
        assert_eq!(sg.get("verified").and_then(Json::as_i64), Some(1));
        assert_eq!(sg.get("auto_captured").and_then(Json::as_i64), Some(2));
        assert_eq!(sg.get("needs_fix").and_then(Json::as_i64), Some(1));
        let oo: &Json = g.get("out_of_goal").unwrap();
        assert_eq!(oo.get("total").and_then(Json::as_i64), Some(3));
        assert_eq!(oo.get("vanilla_enemy_exceptions").and_then(Json::as_i64), Some(1));
        assert_eq!(oo.get("extra").and_then(Json::as_i64), Some(1));
        assert_eq!(oo.get("non_enemy_scope").and_then(Json::as_i64), Some(1));
    }

    #[test]
    fn hazards_summary_counts_embedded_data_and_per_kind_readiness() {
        let embedded: Json = ootrr_core::json::parse(ootrr_core::difficulty::hazard_data::JSON).unwrap();
        let sum: Json = hazards_summary(Some(&embedded));
        let total: i64 = sum.get("total").and_then(Json::as_i64).unwrap();
        let usable: i64 = sum.get("can_be_used").and_then(Json::as_i64).unwrap();
        let unusable: i64 = sum.get("cannot_be_used").and_then(Json::as_i64).unwrap();
        assert!(total > 0);
        assert_eq!(usable + unusable, total);
        let bk: &Json = sum.get("by_kind").unwrap();
        assert!(bk.get("orbit_spike").is_some());
        assert!(bk.get("fireball_storm").is_some());
        assert!(bk.get("roaming_volvagia").is_some());
        assert!(bk.get("floor_spikes").is_some());
        assert_eq!(sum.get("rows").and_then(Json::as_arr).map(|r| r.len() as i64), Some(total));

        let mixed: Json = ootrr_core::json::parse(
            r#"{"version":1,"hazards":[{"id":"a","kind":"sliding_spike","map":"SpiritTemple","room":0,"can_be_used":false,"cannot_be_used_reason":"draft","start":[0,0,0],"end":[4,0,0]},{"id":"b","kind":"flame_wall","map":"FireTemple","room":1,"can_be_used":true,"cannot_be_used_reason":null,"pos":[0,0,0],"yaw":0.5,"fake":true},{"id":"c","kind":"floor_spikes","map":"ShadowTemple","room":5,"can_be_used":true,"cannot_be_used_reason":null,"pos":[1,2,3],"yaw":0.0,"scale":0.8}]}"#,
        )
        .unwrap();
        let msum: Json = hazards_summary(Some(&mixed));
        assert_eq!(msum.get("total").and_then(Json::as_i64), Some(3));
        assert_eq!(msum.get("can_be_used").and_then(Json::as_i64), Some(2));
        assert_eq!(msum.get("cannot_be_used").and_then(Json::as_i64), Some(1));
        assert_eq!(msum.get("by_kind").and_then(|k| k.get("sliding_spike")).and_then(|k| k.get("cannot_be_used")).and_then(Json::as_i64), Some(1));
        assert_eq!(msum.get("by_kind").and_then(|k| k.get("floor_spikes")).and_then(|k| k.get("can_be_used")).and_then(Json::as_i64), Some(1));
        let mrows: &[Json] = msum.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(mrows[1].get("summary").and_then(Json::as_str), Some("yaw 0.50, fake"));
        assert_eq!(mrows[2].get("summary").and_then(Json::as_str), Some("yaw 0.00, scale 0.80"));
    }

    #[test]
    fn feat_save_kinds_updates_invisible_fields_and_validates_reason() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-devtools-save-kinds-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path: PB = dir.join("enemy_kinds.json");
        fs::write(&path, r#"{"Enemy_Keese":{"name":"Keese","family":"Keese","rank":2,"can_be_invisible":true}}"#).unwrap();

        let bad_missing_reason: Json = Json::obj().with(
            "edits",
            Json::obj().with("Enemy_Keese", Json::obj().with("can_be_invisible", Json::Bool(false))),
        );
        assert!(save_kinds(Some(&dir), &bad_missing_reason).is_err());

        let disable_body: Json = Json::obj().with(
            "edits",
            Json::obj().with(
                "Enemy_Keese",
                Json::obj()
                    .with("can_be_invisible", Json::Bool(false))
                    .with("cannot_be_invisible_reason", "annoying in dark rooms".into())
                    .with("rank", Json::Int(3)),
            ),
        );
        let res: Json = save_kinds(Some(&dir), &disable_body).unwrap();
        assert_eq!(res.get("saved").and_then(Json::as_i64), Some(1));
        let disk: Json = read_json_file(&path).unwrap();
        let row: &Json = disk.get("Enemy_Keese").unwrap();
        assert_eq!(row.get("can_be_invisible").and_then(Json::as_bool), Some(false));
        assert_eq!(row.get("cannot_be_invisible_reason").and_then(Json::as_str), Some("annoying in dark rooms"));
        assert_eq!(row.get("rank").and_then(Json::as_i64), Some(3));

        let enable_body: Json = Json::obj().with(
            "edits",
            Json::obj().with("Enemy_Keese", Json::obj().with("can_be_invisible", Json::Bool(true))),
        );
        let res2: Json = save_kinds(Some(&dir), &enable_body).unwrap();
        assert_eq!(res2.get("saved").and_then(Json::as_i64), Some(1));
        let disk2: Json = read_json_file(&path).unwrap();
        let row2: &Json = disk2.get("Enemy_Keese").unwrap();
        assert_eq!(row2.get("can_be_invisible").and_then(Json::as_bool), Some(true));
        assert!(row2.get("cannot_be_invisible_reason").is_none());

        let bad_clear_placed_why: Json = Json::obj().with(
            "edits",
            Json::obj().with("Enemy_Keese", Json::obj().with("cannot_be_placed_reason", "".into())),
        );
        fs::write(&path, r#"{"Enemy_Keese":{"name":"Keese","family":"Keese","rank":2,"can_be_invisible":true,"can_be_hand_placed":false,"cannot_be_placed_reason":"test"}}"#).unwrap();
        assert!(save_kinds(Some(&dir), &bad_clear_placed_why).is_err());

        let bad_enhanced: Json = Json::obj().with(
            "edits",
            Json::obj().with("Enemy_Keese", Json::obj().with("enhanced", "invalid".into())),
        );
        assert!(save_kinds(Some(&dir), &bad_enhanced).is_err());

        let set_enhanced: Json = Json::obj().with(
            "edits",
            Json::obj().with("Enemy_Keese", Json::obj().with("enhanced", "done".into())),
        );
        let res3: Json = save_kinds(Some(&dir), &set_enhanced).unwrap();
        assert_eq!(res3.get("saved").and_then(Json::as_i64), Some(1));
        let disk3: Json = read_json_file(&path).unwrap();
        assert_eq!(disk3.get("Enemy_Keese").and_then(|r| r.get("enhanced")).and_then(Json::as_str), Some("done"));

        let _ = fs::remove_dir_all(&dir);
    }
}
