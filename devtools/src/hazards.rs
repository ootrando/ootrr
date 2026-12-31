use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::difficulty::hazard_data as hd;
use ootrr_core::json::{self as jn, Json, Limits as JL};
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

use crate::records::{hash, num, rev};
use crate::warp;

pub const FILE: &str = "data/extra_hazards.json";
const BIG: JL = JL { depth: 64, bytes: 1 << 28 };
const ALLOWED_KEYS: [&str; 26] = [
    "id",
    "kind",
    "map",
    "maps",
    "dir",
    "room",
    "can_be_used",
    "cannot_be_used_reason",
    "note",
    "playtest",
    "start",
    "end",
    "center",
    "pos",
    "radius_x",
    "radius_z",
    "yaw",
    "speed",
    "cooldown",
    "reverse",
    "area",
    "size",
    "manager",
    "volcano",
    "anchors",
    "slug",
];
const EXTRA_KEYS: [&str; 9] = ["radius", "interval", "interval_jitter", "fall", "pool_size", "pool_jitter", "scale", "lift", "fake"];

pub fn path(root: &P) -> PB {
    root.join(FILE)
}

pub fn matches_map(rec: &Json, map: &str) -> bool {
    let fam: &str = warp::family(map);
    let hit = |m: &str| -> bool { m == map || (map == fam && warp::family(m) == fam) };
    if let Some(m) = rec.get("map").and_then(Json::as_str) {
        return hit(m);
    }
    if let Some(arr) = rec.get("maps").and_then(Json::as_arr) {
        return arr.iter().filter_map(Json::as_str).any(hit);
    }
    false
}

fn read_doc(p: &P) -> Hr<(String, i64, Vec<Json>)> {
    let text: String = fs::read_to_string(p).map_err(|e| Fail::new(409, &format!("the hazards file {} cannot be read: {e}", p.display())))?;
    let root: Json = jn::parse_with(&text, &BIG).map_err(|e| Fail::new(422, &format!("the hazards file is not valid JSON: {e}")))?;
    let ver: i64 = root.get("version").and_then(Json::as_i64).ok_or_else(|| Fail::new(422, "the hazards file has no integer version"))?;
    let items: Vec<Json> = root
        .get("hazards")
        .and_then(Json::as_arr)
        .ok_or_else(|| Fail::new(422, "the hazards file has no hazards array"))?
        .to_vec();
    Ok((text, ver, items))
}

fn is_allowed_key(k: &str) -> bool {
    ALLOWED_KEYS.contains(&k) || EXTRA_KEYS.contains(&k)
}

fn check_allowed_keys(items: &[Json]) -> Hr<()> {
    for (i, item) in items.iter().enumerate() {
        let obj: &[(String, Json)] = item.as_obj().ok_or_else(|| Fail::bad(&format!("hazards[{i}] must be an object")))?;
        for (k, _) in obj {
            if !is_allowed_key(k) {
                return Err(Fail::bad(&format!("unknown hazard field: {k}")));
            }
        }
    }
    Ok(())
}

fn check_plain_names(items: &[Json]) -> Hr<()> {
    for (i, item) in items.iter().enumerate() {
        if let Some(m) = item.get("map") {
            let s: &str = m.as_str().ok_or_else(|| Fail::bad(&format!("hazards[{i}].map must be a string")))?;
            if !warp::plain_name(s) {
                return Err(Fail::bad(&format!("invalid map name: {s}")));
            }
        }
        if let Some(maps) = item.get("maps") {
            let arr: &[Json] = maps.as_arr().ok_or_else(|| Fail::bad(&format!("hazards[{i}].maps must be an array")))?;
            for m in arr {
                let s: &str = m.as_str().ok_or_else(|| Fail::bad(&format!("hazards[{i}].maps entries must be strings")))?;
                if !warp::plain_name(s) {
                    return Err(Fail::bad(&format!("invalid map name: {s}")));
                }
            }
        }
        if let Some(d) = item.get("dir")
            && !matches!(d, Json::Null)
        {
            let s: &str = d.as_str().ok_or_else(|| Fail::bad(&format!("hazards[{i}].dir must be a string")))?;
            if !warp::plain_name(s) {
                return Err(Fail::bad(&format!("invalid dir name: {s}")));
            }
        }
    }
    Ok(())
}

fn push_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn is_scalar(v: &Json) -> bool {
    matches!(v, Json::Null | Json::Bool(_) | Json::Int(_) | Json::Num(_) | Json::Str(_))
}

fn push_indent(out: &mut String, lvl: usize) {
    out.push('\n');
    for _ in 0..lvl {
        out.push_str("  ");
    }
}

fn format_json(v: &Json, lvl: usize, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(n) => out.push_str(&n.to_string()),
        Json::Num(f) => out.push_str(&num(*f)),
        Json::Str(s) => push_str(s, out),
        Json::Arr(a) if a.is_empty() => out.push_str("[]"),
        Json::Obj(m) if m.is_empty() => out.push_str("{}"),
        Json::Arr(a) if a.iter().all(is_scalar) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                format_json(x, lvl, out);
            }
            out.push(']');
        }
        Json::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_indent(out, lvl + 1);
                format_json(x, lvl + 1, out);
            }
            push_indent(out, lvl);
            out.push(']');
        }
        Json::Obj(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_indent(out, lvl + 1);
                push_str(k, out);
                out.push_str(": ");
                format_json(x, lvl + 1, out);
            }
            push_indent(out, lvl);
            out.push('}');
        }
    }
}

pub fn format_doc(version: i64, items: &[Json]) -> String {
    let doc: Json = Json::obj().with("version", Json::Int(version)).with("hazards", Json::Arr(items.to_vec()));
    let mut out: String = String::new();
    format_json(&doc, 0, &mut out);
    out.push('\n');
    out
}

fn save_atomic(p: &P, text: &str) -> Hr<()> {
    let tmp: PB = p.with_extension(format!("json.{}.tmp", std::process::id()));
    let res: std::io::Result<()> = fs::write(&tmp, text.as_bytes()).and_then(|_| fs::rename(&tmp, p));
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(Fail::new(500, &format!("the hazards file {} was not saved: {e}", p.display())));
    }
    Ok(())
}

fn next_id(items: &[Json], rec: &Json) -> String {
    let kind: &str = rec.get("kind").and_then(Json::as_str).unwrap_or("hazard");
    let raw_map: &str = rec
        .get("map")
        .and_then(Json::as_str)
        .or_else(|| rec.get("maps").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_str))
        .unwrap_or("map");
    let mut prefix: String = String::new();
    for b in raw_map.bytes() {
        if b.is_ascii_alphanumeric() {
            prefix.push((b as char).to_ascii_lowercase());
        } else if !prefix.ends_with('_') {
            prefix.push('_');
        }
    }
    let prefix: &str = prefix.trim_matches('_');
    let base: String = if prefix.is_empty() { kind.to_string() } else { format!("{prefix}_{kind}") };
    let mut n: u32 = 1;
    loop {
        let cand: String = format!("{base}_{n:02}");
        let taken: bool = items.iter().any(|x| x.get("id").and_then(Json::as_str) == Some(cand.as_str()));
        if !taken {
            return cand;
        }
        n += 1;
    }
}

fn payload_record<'a>(j: &'a Json) -> Option<&'a Json> {
    j.get("record").or_else(|| j.get("hazard"))
}

pub fn list(p: &P, map: Option<&str>) -> Hr<Json> {
    let (text, ver, items): (String, i64, Vec<Json>) = read_doc(p)?;
    let mut out: Vec<Json> = Vec::new();
    let mut revs: Json = Json::obj();
    for item in items {
        if let Some(m) = map
            && !matches_map(&item, m)
        {
            continue;
        }
        if let Some(id) = item.get("id").and_then(Json::as_str) {
            revs.put(id, rev(&item).into());
        }
        out.push(item);
    }
    Ok(Json::obj()
        .with("version", Json::Int(ver))
        .with("rev", hash(text.as_bytes()).into())
        .with("revs", revs)
        .with("hazards", Json::Arr(out)))
}

pub fn edit(p: &P, j: &Json) -> Hr<Json> {
    let raw_op: &str = body::text(j, "op")?;
    let op: &str = match raw_op {
        "add" | "create" => "create",
        "update" => "update",
        "delete" => "delete",
        _ => return Err(Fail::bad("op must be create, add, update, or delete")),
    };
    let given_rev: &str = body::opt_text(j, "rev")?
        .or(body::opt_text(j, "version")?)
        .ok_or_else(|| Fail::bad("rev is required"))?;
    let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
    let (text, ver, mut items): (String, i64, Vec<Json>) = read_doc(p)?;
    let cur_rev: String = hash(text.as_bytes());
    if given_rev != cur_rev {
        return Err(Fail::new(409, "extra_hazards.json changed on disk since you read it; reload and try again"));
    }
    let (id, saved): (String, Option<Json>) = match op {
        "create" => {
            let rec: &Json = payload_record(j).filter(|r| matches!(r, Json::Obj(_))).ok_or_else(|| Fail::bad("record must be an object"))?;
            let mut created: Json = rec.clone();
            let id: String = match created.get("id") {
                None | Some(Json::Null) => next_id(&items, &created),
                Some(Json::Str(s)) if !s.is_empty() => s.clone(),
                Some(_) => return Err(Fail::bad("id must be a non-empty string")),
            };
            if items.iter().any(|x| x.get("id").and_then(Json::as_str) == Some(id.as_str())) {
                return Err(Fail::new(409, &format!("hazard {id} already exists")));
            }
            created.put("id", id.as_str().into());
            if created.get("can_be_used").is_none() {
                created.put("can_be_used", Json::Bool(false));
                if created.get("cannot_be_used_reason").is_none() {
                    created.put("cannot_be_used_reason", "untested draft".into());
                }
            } else if created.get("can_be_used").and_then(Json::as_bool) == Some(true) && created.get("cannot_be_used_reason").is_none() {
                created.put("cannot_be_used_reason", Json::Null);
            }
            items.push(created.clone());
            (id, Some(created))
        }
        "update" => {
            let id: &str = body::text(j, "id")?;
            let idx: usize = items
                .iter()
                .position(|x| x.get("id").and_then(Json::as_str) == Some(id))
                .ok_or_else(|| Fail::new(404, &format!("no hazard has id {id}")))?;
            let set: &[(String, Json)] = match payload_record(j) {
                None => &[],
                Some(Json::Obj(m)) => m,
                Some(_) => return Err(Fail::bad("record must be an object")),
            };
            let unset: Vec<&str> = match j.get("unset") {
                None => Vec::new(),
                Some(Json::Arr(a)) => a
                    .iter()
                    .map(|x| x.as_str().ok_or_else(|| Fail::bad("unset must be a list of field names")))
                    .collect::<Hr<Vec<&str>>>()?,
                Some(_) => return Err(Fail::bad("unset must be a list of field names")),
            };
            if set.iter().any(|(k, v)| k == "id" && v.as_str() != Some(id)) || unset.contains(&"id") {
                return Err(Fail::bad("an update cannot change or remove id"));
            }
            let mut next: Json = items[idx].clone();
            let sets_map: bool = set.iter().any(|(k, _)| k == "map");
            let sets_maps: bool = set.iter().any(|(k, _)| k == "maps");
            if sets_map && sets_maps {
                return Err(Fail::bad("set either map or maps, not both"));
            }
            if let Json::Obj(m) = &mut next {
                if sets_map {
                    m.retain(|(k, _)| k != "maps");
                }
                if sets_maps {
                    m.retain(|(k, _)| k != "map");
                }
            }
            let explicit_reason: bool = set.iter().any(|(k, _)| k == "cannot_be_used_reason");
            for (k, v) in set {
                next.put(k, v.clone());
            }
            if !explicit_reason && next.get("can_be_used").and_then(Json::as_bool) == Some(true) {
                next.put("cannot_be_used_reason", Json::Null);
            }
            if let Json::Obj(m) = &mut next {
                m.retain(|(k, _)| !unset.contains(&k.as_str()));
            }
            items[idx] = next.clone();
            (id.to_string(), Some(next))
        }
        "delete" => {
            let id: &str = body::text(j, "id")?;
            let idx: usize = items
                .iter()
                .position(|x| x.get("id").and_then(Json::as_str) == Some(id))
                .ok_or_else(|| Fail::new(404, &format!("no hazard has id {id}")))?;
            items.remove(idx);
            (id.to_string(), None)
        }
        _ => return Err(Fail::bad("op must be create, add, update, or delete")),
    };
    check_allowed_keys(&items)?;
    check_plain_names(&items)?;
    let formatted: String = format_doc(ver, &items);
    hd::parse(&formatted).map_err(|e| Fail::bad(&e.to_string()))?;
    let changed: bool = formatted != text;
    if changed {
        save_atomic(p, &formatted)?;
    }
    let after_rev: String = hash(formatted.as_bytes());
    let (rec_out, item_rev): (Json, Json) = match saved {
        Some(r) => {
            let ir: Json = rev(&r).into();
            (r, ir)
        }
        None => (Json::Null, Json::Null),
    };
    Ok(Json::obj()
        .with("op", op.into())
        .with("id", id.as_str().into())
        .with("record", rec_out)
        .with("rev", after_rev.as_str().into())
        .with("item_rev", item_rev)
        .with("changed", changed.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
  "version": 1,
  "hazards": [
    {
      "id": "spirit_r0_spike",
      "kind": "orbit_spike",
      "map": "SpiritTemple",
      "room": 0,
      "can_be_used": true,
      "cannot_be_used_reason": null,
      "center": [0.0, 100.25, -6.0],
      "radius_x": 3.5,
      "radius_z": 3.5,
      "yaw": 0.0,
      "speed": 6.0,
      "reverse": true
    },
    {
      "id": "hf_adult_volvagia",
      "kind": "roaming_volvagia",
      "map": "HyruleField_Adult",
      "dir": "HyruleField",
      "can_be_used": true,
      "cannot_be_used_reason": null,
      "center": [-36.0, 148.2, 120.0],
      "scale": 1.0,
      "lift": 0.0
    }
  ]
}
"#;

    fn temp_file(name: &str, text: &str) -> (PB, PB) {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-hazards-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        let f: PB = path(&dir);
        fs::write(&f, text).unwrap();
        (dir, f)
    }

    fn ask(p: &P, req: &str) -> Hr<Json> {
        edit(p, &jn::parse(req).unwrap())
    }

    #[test]
    fn list_loads_hazards_returns_rev_and_filters_by_map() {
        let (dir, f): (PB, PB) = temp_file("list", SAMPLE);
        let all: Json = list(&f, None).unwrap();
        assert_eq!(all.get("version").and_then(Json::as_i64), Some(1));
        let rv: &str = all.get("rev").and_then(Json::as_str).unwrap();
        assert_eq!(rv.len(), crate::records::SHORT);
        assert_eq!(all.get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        let spirit: Json = list(&f, Some("SpiritTemple")).unwrap();
        assert_eq!(spirit.get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let hf_child: Json = list(&f, Some("HyruleField_Child")).unwrap();
        assert_eq!(hf_child.get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
        let hf_fam: Json = list(&f, Some("HyruleField")).unwrap();
        assert_eq!(hf_fam.get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edit_supports_create_update_delete_and_rejects_stale_revs() {
        let (dir, f): (PB, PB) = temp_file("crud", SAMPLE);
        let rv: String = list(&f, None).unwrap().get("rev").and_then(Json::as_str).unwrap().to_string();

        let created: Json = ask(
            &f,
            &format!(
                r#"{{"op":"create","rev":"{rv}","record":{{"id":"fire_r1_wall","kind":"flame_wall","map":"FireTemple","room":1,"can_be_used":false,"cannot_be_used_reason":"untested draft","pos":[1.0,2.0,3.0],"yaw":0.5}}}}"#
            ),
        )
        .unwrap();
        assert_eq!(created.get("op").and_then(Json::as_str), Some("create"));
        assert_eq!(created.get("id").and_then(Json::as_str), Some("fire_r1_wall"));
        assert_eq!(created.get("changed"), Some(&Json::Bool(true)));
        let rv2: String = created.get("rev").and_then(Json::as_str).unwrap().to_string();
        assert_ne!(rv, rv2);

        let stale: Fail = ask(
            &f,
            &format!(r#"{{"op":"delete","id":"fire_r1_wall","rev":"{rv}"}}"#),
        )
        .unwrap_err();
        assert_eq!(stale.status, 409);

        let toggled: Json = ask(
            &f,
            &format!(r#"{{"op":"update","id":"fire_r1_wall","rev":"{rv2}","record":{{"can_be_used":true}}}}"#),
        )
        .unwrap();
        assert_eq!(toggled.get("record").and_then(|r| r.get("can_be_used")), Some(&Json::Bool(true)));
        assert_eq!(toggled.get("record").and_then(|r| r.get("cannot_be_used_reason")), Some(&Json::Null));
        let rv3: String = toggled.get("rev").and_then(Json::as_str).unwrap().to_string();

        let deleted: Json = ask(&f, &format!(r#"{{"op":"delete","id":"fire_r1_wall","rev":"{rv3}"}}"#)).unwrap();
        assert_eq!(deleted.get("record"), Some(&Json::Null));
        assert_eq!(list(&f, None).unwrap().get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edit_enforces_readiness_tuple_and_single_volvagia_per_map() {
        let (dir, f): (PB, PB) = temp_file("validate", SAMPLE);
        let rv: String = list(&f, None).unwrap().get("rev").and_then(Json::as_str).unwrap().to_string();

        let no_reason: Fail = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv}","record":{{"can_be_used":false,"cannot_be_used_reason":""}}}}"#),
        )
        .unwrap_err();
        assert_eq!(no_reason.status, 400);

        let true_with_reason: Fail = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv}","record":{{"can_be_used":true,"cannot_be_used_reason":"still set"}}}}"#),
        )
        .unwrap_err();
        assert_eq!(true_with_reason.status, 400);

        let second_volvagia: Fail = ask(
            &f,
            &format!(r#"{{"op":"create","rev":"{rv}","record":{{"id":"hf_adult_volvagia_2","kind":"roaming_volvagia","map":"HyruleField_Adult","can_be_used":false,"cannot_be_used_reason":"draft","center":[10.0,148.0,120.0]}}}}"#),
        )
        .unwrap_err();
        assert_eq!(second_volvagia.status, 400);
        assert!(second_volvagia.msg.contains("roaming_volvagia"), "{}", second_volvagia.msg);

        let unknown_field: Fail = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv}","record":{{"bogus":123}}}}"#),
        )
        .unwrap_err();
        assert_eq!(unknown_field.status, 400);

        assert_eq!(fs::read_to_string(&f).unwrap(), SAMPLE);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edit_rejects_non_plain_map_and_dir_names() {
        let (dir, f): (PB, PB) = temp_file("plain-names", SAMPLE);
        let rv: String = list(&f, None).unwrap().get("rev").and_then(Json::as_str).unwrap().to_string();

        for bad in ["../Evil", "a/b", "a\\b", ""] {
            let bad_esc: String = bad.replace('\\', "\\\\");
            let bad_map: Fail = ask(
                &f,
                &format!(
                    r#"{{"op":"create","rev":"{rv}","record":{{"id":"bad_map_1","kind":"flame_wall","map":"{bad_esc}","room":0,"can_be_used":false,"cannot_be_used_reason":"draft","pos":[0.0,0.0,0.0],"yaw":0.0}}}}"#
                ),
            )
            .unwrap_err();
            assert_eq!(bad_map.status, 400, "map={bad:?}");

            let bad_dir: Fail = ask(
                &f,
                &format!(
                    r#"{{"op":"update","id":"hf_adult_volvagia","rev":"{rv}","record":{{"dir":"{bad_esc}"}}}}"#
                ),
            )
            .unwrap_err();
            assert_eq!(bad_dir.status, 400, "dir={bad:?}");
        }

        assert_eq!(fs::read_to_string(&f).unwrap(), SAMPLE);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edit_accepts_valid_playtest_and_null_reset_and_rejects_invalid() {
        let (dir, f): (PB, PB) = temp_file("playtest", SAMPLE);
        let rv: String = list(&f, None).unwrap().get("rev").and_then(Json::as_str).unwrap().to_string();

        let set_pt: Json = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv}","record":{{"playtest":{{"pos":[1.5,100.5,-2.0],"yaw":135.0}}}}}}"#),
        )
        .unwrap();
        assert_eq!(
            set_pt.get("record").and_then(|r| r.get("playtest")).and_then(|p| p.get("yaw")).and_then(Json::as_f64),
            Some(135.0)
        );
        let rv2: String = set_pt.get("rev").and_then(Json::as_str).unwrap().to_string();

        let bad_pt: Fail = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv2}","record":{{"playtest":{{"pos":[1.0,2.0],"yaw":0.0}}}}}}"#),
        )
        .unwrap_err();
        assert_eq!(bad_pt.status, 400);

        let cleared: Json = ask(
            &f,
            &format!(r#"{{"op":"update","id":"spirit_r0_spike","rev":"{rv2}","record":{{"playtest":null}}}}"#),
        )
        .unwrap();
        assert_eq!(cleared.get("record").and_then(|r| r.get("playtest")), Some(&Json::Null));
        fs::remove_dir_all(&dir).unwrap();
    }
}
