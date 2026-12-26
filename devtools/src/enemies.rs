use std::collections::BTreeMap as BM;
use std::fs;
use std::path::Path as P;

use crate::crowd::{MAX_KINDS as MK, SPAWNS as SP, loads as ld};
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;

const KEEP: [&str; 13] = ["id", "hash", "origin", "gate", "kind", "pos", "rot_y", "age", "room", "scope", "always", "behavior", "alt_spot"];

fn behaviors(rows: &[Json]) -> Json {
    let mut by: Vec<(String, Vec<String>)> = Vec::new();
    for r in rows {
        let (Some(k), Some(b)) = (r.get("kind").and_then(Json::as_str), r.get("behavior").and_then(Json::as_str)) else {
            continue;
        };
        match by.iter_mut().find(|e| e.0 == k) {
            Some(e) => {
                if !e.1.iter().any(|x| x == b) {
                    e.1.push(b.to_string());
                }
            }
            None => by.push((k.to_string(), vec![b.to_string()])),
        }
    }
    let mut out: Json = Json::obj();
    for (k, mut v) in by {
        v.sort();
        out.put(&k, Json::strs(v.iter().map(String::as_str)));
    }
    out
}

pub fn placements(modkit: Option<&P>, map: &str) -> Res<Json> {
    let mk: &P = modkit.ok_or(Error::Format("the viewer was not started with --longshot-mod, so it has no enemy placements"))?;
    let text: String = fs::read_to_string(mk.join("data").join("enemy_placements.json"))?;
    let all: Json = ootrr_core::json::parse(&text)?;
    let rows: &[Json] = all.as_arr().ok_or(Error::Format("enemy_placements.json is not a list"))?;
    let mut out: Vec<Json> = Vec::new();
    for r in rows {
        if r.get("map").and_then(Json::as_str) != Some(map) {
            continue;
        }
        let mut o: Json = Json::obj();
        for k in KEEP {
            if let Some(v) = r.get(k) {
                o.put(k, v.clone());
            }
        }
        out.push(o);
    }
    Ok(Json::obj().with("map", map.into()).with("rows", Json::Arr(out)).with("behaviors", behaviors(rows)))
}

fn num(j: Option<&Json>) -> Json {
    match j.and_then(Json::as_f64) {
        Some(v) => Json::Num(v),
        None => Json::Null,
    }
}

fn hp(notes: Option<&Json>, local: Option<&Json>) -> Json {
    let from_notes: Option<&Json> = notes.and_then(|n| n.get("local")).and_then(|l| l.get("hp"));
    let from_local: Option<&Json> = local.and_then(|l| l.get("hp"));
    let old: Option<&Json> = notes.and_then(|n| n.get("old_table_3dec")).and_then(|o| o.get("hp")).and_then(|h| h.get("value"));
    num(from_notes.or(from_local).filter(|v| v.as_f64().is_some()).or(old))
}

#[cfg(test)]
pub fn kinds(modkit: Option<&P>) -> Res<Json> {
    kinds_with_local(modkit, modkit)
}

pub fn hand_placed(r: &Json) -> bool {
    r.get("can_be_hand_placed").or_else(|| r.get("can_be_placed")).and_then(Json::as_bool) == Some(true)
}

fn kind_rows(rk: &P) -> Res<Vec<(String, Json)>> {
    let text: String = fs::read_to_string(rk.join("data").join("enemy_kinds.json"))?;
    match ootrr_core::json::parse(&text)? {
        Json::Obj(rows) => Ok(rows),
        _ => Err(Error::Format("enemy_kinds.json is not an object")),
    }
}

pub fn names(rk: &P) -> Res<BM<String, String>> {
    Ok(kind_rows(rk)?.into_iter().filter_map(|(k, r)| Some((k, r.get("name")?.as_str()?.to_string()))).collect())
}
pub fn kinds_with_local(repo: Option<&P>, modkit: Option<&P>) -> Res<Json> {
    let rk: &P = repo.ok_or(Error::Format("the viewer was not started with --longshot-mod, so it has no enemy kinds"))?;
    let rows: Vec<(String, Json)> = kind_rows(rk)?;
    let locals: Option<Json> = modkit
        .and_then(|mk| fs::read_to_string(mk.join("data").join("kinds_local.json")).ok())
        .and_then(|t| ootrr_core::json::parse(&t).ok());
    let local_kinds: Option<&Json> = locals.as_ref().and_then(|j| j.get("kinds"));
    let mut out: Vec<Json> = Vec::new();
    for (k, r) in &rows {
        if !hand_placed(r) {
            continue;
        }
        let body: Option<&Json> = r.get("body");
        let o: Json = Json::obj()
            .with("kind", k.as_str().into())
            .with("name", r.get("name").cloned().unwrap_or(Json::Null))
            .with("base", r.get("base").cloned().unwrap_or(Json::Null))
            .with("type", r.get("type").cloned().unwrap_or(Json::Null))
            .with("radius", num(body.and_then(|b| b.get("radius"))))
            .with("height", num(body.and_then(|b| b.get("height"))))
            .with("hp", hp(r.get("notes"), local_kinds.and_then(|lk| lk.get(k))))
            .with("rank", num(r.get("rank")))
            .with("can_guard", Json::Bool(r.get("can_guard").and_then(Json::as_bool).unwrap_or(true)))
            .with("cannot_guard_reason", r.get("cannot_guard_reason").cloned().unwrap_or(Json::Null));
        out.push(o);
    }
    let mut loads: Json = Json::obj();
    for (k, _) in SP {
        let l: Vec<Json> = ld(k).into_iter().map(Json::from).collect();
        loads.put(k, Json::Arr(l));
    }
    Ok(Json::obj().with("max_kinds", (MK as i64).into()).with("loads", loads).with("kinds", Json::Arr(out)))
}

pub fn gates(modkit: Option<&P>, map: &str) -> Res<Json> {
    let mk: &P = modkit.ok_or(Error::Format("the viewer was not started with --longshot-mod, so it has no gates"))?;
    let text: String = fs::read_to_string(mk.join("data").join("gates.json"))?;
    let all: Json = ootrr_core::json::parse(&text)?;
    let Json::Obj(rows) = &all else {
        return Err(Error::Format("gates.json is not an object"));
    };
    let mut out: Vec<Json> = Vec::new();
    for (k, r) in rows {
        let chest: Option<&Json> = crate::gates::chest(r);
        let Some(b) = crate::gates::wall(r).or(chest) else {
            continue;
        };
        if k.starts_with("extra/") && b.get("map").and_then(Json::as_str) == Some(map) {
            let mut o: Json = Json::obj().with("id", k.as_str().into());
            o.put("name", b.get("name").cloned().unwrap_or(Json::Null));
            o.put("walls", if chest.is_some() { Json::Arr(Vec::new()) } else { b.get("walls").cloned().unwrap_or(Json::Null) });
            o.put("chest", chest.cloned().unwrap_or(Json::Null));
            o.put("cameras", r.get("cameras").cloned().unwrap_or(Json::Null));
            o.put("playtest", r.get("playtest").cloned().unwrap_or(Json::Null));
            o.put("zone", crate::gates::enemies(r).and_then(|e| e.get("zone")).cloned().unwrap_or(Json::Null));
            let is_held: bool = crate::gates::held(r);
            o.put("held", Json::Bool(is_held));
            o.put("can_be_used", Json::Bool(!is_held));
            o.put("cannot_be_used_reason", crate::gates::cannot_be_used_reason(r).map(Json::from).unwrap_or(Json::Null));
            o.put("spot", b.get("spot").cloned().unwrap_or(Json::Null));
            let watches: Vec<Json> = r
                .get("watches")
                .and_then(Json::as_arr)
                .map(|a| a.iter().filter_map(|w| w.get("placement").and_then(Json::as_str).map(Json::from)).collect())
                .unwrap_or_default();
            o.put("watches", Json::Arr(watches));
            o.put("opens", r.get("opens").cloned().unwrap_or(Json::Null));
            out.push(o);
        }
    }
    Ok(Json::obj().with("map", map.into()).with("rows", Json::Arr(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_every_enemy_kind_with_a_name_lends_it_to_its_actor_pack() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-kind-names-{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(d.join("data").join("enemy_kinds.json"), r#"{"A":{"name":"Armos","can_be_hand_placed":true},"B":{"name":"Boss","can_be_hand_placed":false},"C":{}}"#).unwrap();
        let n: BM<String, String> = names(&d).unwrap();
        assert_eq!(n, BM::from([("A".to_string(), "Armos".to_string()), ("B".to_string(), "Boss".to_string())]));
        fs::write(d.join("data").join("enemy_kinds.json"), "[]").unwrap();
        assert!(names(&d).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn fix_an_enemy_file_with_the_old_field_name_still_lists_its_enemies() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-kinds-old-name-{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(
            d.join("data").join("enemy_kinds.json"),
            r#"{"A":{"can_be_placed":true},"B":{"can_be_placed":false},"C":{"can_be_placed":true,"can_be_hand_placed":false},"D":{"can_be_hand_placed":true}}"#,
        )
        .unwrap();
        let j: Json = kinds(Some(&d)).unwrap();
        let got: Vec<&str> = j.get("kinds").and_then(Json::as_arr).unwrap().iter().filter_map(|k| k.get("kind")?.as_str()).collect();
        assert_eq!(got, ["A", "D"]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn only_the_custom_gates_of_the_asked_map_come_back() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("em14_{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(
            d.join("data").join("gates.json"),
            r#"{"extra/gate_01":{"opens":{"exits":["a"]},"watches":[{"placement":"p1","reads":["Dead"],"counted":true}],"targets":[{"kind":"wall","style":"enemy_barrier_08","name":"N","map":"M1_Child","walls":[[[0,0,0],[1,0,0]]],"spot":[2,3,4]}],"locks":[],"can_have":{"enemies":{"guard_kind":null,"more_kind":null,"zone":{"center":[0,0,0],"half":[1,1],"height":8,"yaw":0}}},"can_be_used":false,"cannot_be_used_reason":"test"},"extra/gate_02":{"opens":null,"targets":[{"kind":"wall","style":"enemy_barrier_08","map":"M2_Child"}]},"extra/gate_03":{"targets":[{"kind":"wall","hash":"00000000000000aa","style":"enemy_barrier_08","map":"M1_Child"}]},"Real/x":{"targets":[{"kind":"wall","style":"enemy_barrier_08","map":"M1_Child"}]},"Real/y":{"opens":null},"extra/gate_04":{"opens":{"locations":["C"],"exits":[],"entries":[]},"watches":[],"targets":[{"kind":"chest","name":"C","map":"M1_Child","hash":"00000000000000cc","pos":[1,2,3]}],"locks":[],"can_have":{"enemies":{"guard_kind":"Enemy_Lizalfos","more_kind":null,"zone":{"center":[1,2,3],"half":[8,8],"height":8,"yaw":0}}},"can_be_used":false,"cannot_be_used_reason":"test"},"extra/gate_05":{"targets":[{"kind":"chest","name":"C","map":"M1_Adult","hash":"00000000000000cc"}]}}"#,
        )
        .unwrap();
        let j: Json = gates(Some(&d), "M1_Child").unwrap();
        let rows: &[Json] = j.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 2, "the wall gate and this age's chest gate");
        let chest: &Json = &rows[1];
        assert_eq!(chest.get("id").and_then(Json::as_str), Some("extra/gate_04"));
        assert_eq!(chest.get("chest").and_then(|c| c.get("hash")).and_then(Json::as_str), Some("00000000000000cc"));
        assert_eq!((chest.get("name").and_then(Json::as_str), chest.get("walls")), (Some("C"), Some(&Json::Arr(Vec::new()))));
        assert!(chest.get("zone").is_some_and(|z| *z != Json::Null) && chest.get("held") == Some(&Json::Bool(true)));
        assert_eq!(rows[0].get("chest"), Some(&Json::Null));
        assert_eq!(rows[0].get("id").and_then(Json::as_str), Some("extra/gate_01"));
        assert_eq!(rows[0].get("held").and_then(Json::as_bool), Some(true));
        assert_eq!(rows[0].get("watches"), Some(&Json::strs(["p1"])));
        assert_eq!(rows[0].get("spot"), Some(&Json::Arr(vec![Json::Int(2), Json::Int(3), Json::Int(4)])));
        assert!(rows[0].get("zone").is_some_and(|z| *z != Json::Null));
        assert!(gates(None, "M1_Child").is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn kinds_are_the_placeable_ones_with_the_randomizers_limit_and_companions() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("em03_{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(
            d.join("data").join("enemy_kinds.json"),
            r#"{"Enemy_Keese":{"name":"Keese","type":"ordinary","rank":2,"can_be_randomly_placed":true,"can_be_hand_placed":true,"body":{"radius":0.5,"height":0.4},"notes":{"local":{"hp":1}}},"Enemy_X":{"can_be_randomly_placed":false,"can_be_hand_placed":false},"Enemy_Y":{"name":"Y","type":"mimic","can_be_randomly_placed":false,"can_be_hand_placed":true,"notes":{"old_table_3dec":{"hp":{"value":3}}}}}"#,
        )
        .unwrap();
        let j: Json = kinds(Some(&d)).unwrap();
        let ks: &[Json] = j.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(ks.len(), 2);
        assert_eq!(ks[0].get("hp").and_then(Json::as_f64), Some(1.0));
        assert_eq!(ks[1].get("hp").and_then(Json::as_f64), Some(3.0));
        assert!(ks[1].get("rank").is_some_and(|r| *r == Json::Null));
        assert_eq!(j.get("max_kinds").and_then(Json::as_i64), Some(MK as i64));
        let l: &[Json] = j.get("loads").and_then(|l| l.get("Enemy_Keese")).and_then(Json::as_arr).unwrap();
        assert_eq!(l.len(), ld("Enemy_Keese").len());
        assert!(l.len() > 1);
        assert!(kinds(None).is_err());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_the_asked_map_comes_back_with_the_fields_the_page_reads() {
        let d: std::path::PathBuf = std::env::temp_dir().join(format!("em02_{}", std::process::id()));
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(
            d.join("data").join("enemy_placements.json"),
            r#"[{"id":"a","map":"M1","origin":"hand","gate":"extra/gate_01","pos":[1,2,3],"spot":{"x":1}},{"id":"b","map":"M2","origin":"vanilla","pos":[0,0,0]}]"#,
        )
        .unwrap();
        let j: Json = placements(Some(&d), "M1").unwrap();
        let rows: &[Json] = j.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("origin").and_then(Json::as_str), Some("hand"));
        assert!(rows[0].get("spot").is_none());
        assert!(rows[0].get("map").is_none());
        assert_eq!(placements(Some(&d), "M3").unwrap().get("rows").and_then(Json::as_arr).map(<[Json]>::len), Some(0));
        assert!(placements(None, "M1").is_err());
        fs::write(
            d.join("data").join("enemy_placements.json"),
            r#"[{"id":"a","map":"M1","kind":"K","behavior":"zz","always":true},{"id":"b","map":"M2","kind":"K","behavior":"aa"},{"id":"c","map":"M2","kind":"K","behavior":"aa"},{"id":"d","map":"M1","kind":"L"}]"#,
        )
        .unwrap();
        let j: Json = placements(Some(&d), "M1").unwrap();
        assert_eq!(j.get("behaviors"), Some(&Json::obj().with("K", Json::strs(["aa", "zz"]))));
        assert_eq!(j.get("rows").and_then(Json::as_arr).and_then(|r| r[0].get("always")).and_then(Json::as_bool), Some(true));
        fs::remove_dir_all(&d).unwrap();
    }
}
