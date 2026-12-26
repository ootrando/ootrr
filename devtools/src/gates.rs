use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::Json;
use ootrr_web::error::Hr;

use crate::records::{self as rs, Kind};

pub const FILE: &str = "data/gates.json";
pub(crate) const KIND: Kind = Kind { noun: "gate", plural: "gates", keyed: true, custom: "extra/gate_", fresh: "" };

pub fn path(modkit: &P) -> PB {
    modkit.join(FILE)
}

pub fn list(p: &P, map: Option<&str>) -> Hr<Json> {
    rs::list(p, KIND, map)
}

pub fn edit(p: &P, j: &Json) -> Hr<Json> {
    rs::edit(p, KIND, j)
}

pub fn edit_checked(p: &P, j: &Json, check: &mut dyn FnMut(&str, &str) -> Hr<()>) -> Hr<Json> {
    rs::edit_checked(p, KIND, j, check)
}

pub fn wall(rec: &Json) -> Option<&Json> {
    rec.get("targets")?.as_arr()?.iter().find(|t| t.get("kind").and_then(Json::as_str) == Some("wall") && t.get("hash").is_none())
}

pub fn chest(rec: &Json) -> Option<&Json> {
    match rec.get("targets")?.as_arr()? {
        [t] if t.get("kind").and_then(Json::as_str) == Some("chest") => Some(t),
        _ => None,
    }
}

pub fn target_map(rec: &Json) -> Option<&str> {
    wall(rec).or_else(|| chest(rec))?.get("map")?.as_str()
}

pub fn enemies(rec: &Json) -> Option<&Json> {
    rec.get("can_have")?.get("enemies")
}

pub fn held(rec: &Json) -> bool {
    rec.get("can_be_used").and_then(Json::as_bool) == Some(false)
}

pub fn cannot_be_used_reason(rec: &Json) -> Option<&str> {
    rec.get("cannot_be_used_reason").and_then(Json::as_str)
}

fn wall_map<'a>(key: &str, rec: &'a Json) -> Option<&'a str> {
    if key.starts_with("extra/") { target_map(rec) } else { wall(rec)?.get("map")?.as_str() }
}

pub fn matches_map(key: &str, rec: &Json, map: &str) -> bool {
    let gm: &str = rec.get("map").and_then(Json::as_str).unwrap_or("");
    if gm.is_empty() {
        return false;
    }
    let fam: &str = crate::warp::family(map);
    if gm != map && gm != fam && crate::warp::family(gm) != map {
        return false;
    }
    if map != fam {
        if let Some((prefix, _)) = key.split_once('/')
            && crate::warp::family(prefix) == fam
            && prefix != fam
            && prefix != map
        {
            return false;
        }
        if let Some(bm) = wall_map(key, rec) {
            return bm == map;
        }
    }
    true
}

pub fn map_mismatch_owner(key: &str, rec: &Json, map: &str) -> String {
    let gm: &str = rec.get("map").and_then(Json::as_str).unwrap_or("");
    let fam: &str = crate::warp::family(map);
    if (gm == map || gm == fam || crate::warp::family(gm) == map) && map != fam {
        if let Some((prefix, _)) = key.split_once('/')
            && crate::warp::family(prefix) == fam
            && prefix != fam
            && prefix != map
        {
            return prefix.to_string();
        }
        if let Some(bm) = wall_map(key, rec) {
            return bm.to_string();
        }
    }
    gm.to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ootrr_core::json;
    use ootrr_web::error::Fail;

    use super::*;
    use crate::records::{record_text, rev};

    const X: &str = " \"extra/gate_01\": {\r\n  \"source\": \"extra\",\r\n  \"map\": \"M\",\r\n  \"room\": null,\r\n  \"targets\": [\r\n   {\r\n    \"kind\": \"wall\",\r\n    \"style\": \"enemy_barrier_08\",\r\n    \"radius\": 10.0\r\n   }\r\n  ],\r\n  \"can_have\": {\r\n   \"enemies\": {\r\n    \"zone\": {\r\n     \"center\": [\r\n      -6.4,\r\n      103.81,\r\n      -53.4\r\n     ],\r\n     \"half\": [\r\n      10.0,\r\n      10.0\r\n     ],\r\n     \"height\": 8.0,\r\n     \"yaw\": 0.0\r\n    }\r\n   }\r\n  },\r\n  \"notes\": {\r\n   \"why\": \"caf\u{e9} \\\"kept\\\"\"\r\n  }\r\n }";
    const Y: &str = " \"extra/gate_02\": {\r\n  \"map\": \"N\",\r\n  \"timed\": false,\r\n  \"watches\": []\r\n }";
    const V: &str = " \"Stage/Stage_1\": {\r\n  \"map\": \"D\",\r\n  \"notes\": {}\r\n }";

    fn file(recs: &[&str]) -> String {
        if recs.is_empty() {
            return "{}\r\n".to_string();
        }
        format!("{{\r\n{}\r\n}}\r\n", recs.join(",\r\n"))
    }

    fn dir(n: &str, text: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-gates-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        fs::write(path(&d), text).unwrap();
        d
    }

    fn version(p: &P) -> String {
        list(p, None).unwrap().get("version").and_then(Json::as_str).unwrap().to_string()
    }

    fn ask(p: &P, req: &str) -> Hr<Json> {
        edit(p, &json::parse(req).unwrap())
    }

    fn on_disk(p: &P) -> String {
        fs::read_to_string(p).unwrap()
    }

    #[test]
    fn a_gate_written_back_is_the_python_writer_s_bytes() {
        for r in [X, Y, V] {
            let (k, v): (&str, &str) = r.trim_start().split_once(": ").unwrap();
            let rec: Json = json::parse(v).unwrap();
            assert_eq!(format!(" {k}: {}", record_text(&rec, "\r\n")), r);
        }
    }

    #[test]
    fn the_list_is_keyed_by_id_and_can_be_cut_to_one_map() {
        let d: PB = dir("list", &file(&[X, Y, V]));
        let p: PB = path(&d);
        let all: Json = list(&p, None).unwrap();
        let g: &[(String, Json)] = all.get("gates").and_then(Json::as_obj).unwrap();
        assert_eq!(g.iter().map(|e| e.0.as_str()).collect::<Vec<&str>>(), ["extra/gate_01", "extra/gate_02", "Stage/Stage_1"]);
        assert_eq!(all.get("revs").and_then(|r| r.get("extra/gate_02")).and_then(Json::as_str), Some(rev(&g[1].1).as_str()));
        let one: Json = list(&p, Some("N")).unwrap();
        assert_eq!(one.get("gates").and_then(Json::as_obj).map(<[(String, Json)]>::len), Some(1));
        assert_eq!(one.get("version"), all.get("version"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_update_changes_only_the_touched_gate_and_keeps_its_notes_and_the_other_records() {
        let t: String = file(&[X, Y, V]);
        let d: PB = dir("update", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"extra/gate_01\",\"version\":\"{v}\",\"record\":{{\"room\":3,\"targets\":[{{\"kind\":\"wall\",\"style\":\"enemy_barrier_08\",\"radius\":12}}],\"can_have\":{{\"enemies\":{{\"zone\":{{\"center\":[-6,100,-53.4],\"half\":[20,10],\"height\":8,\"yaw\":0}}}}}}}}}}")).unwrap();
        let after: String = on_disk(&p);
        let (pre, post): (usize, usize) = (t.find(X).unwrap(), t.len() - t.find(X).unwrap() - X.len());
        assert_eq!(after[..pre], t[..pre]);
        assert_eq!(after[after.len() - post..], t[t.len() - post..]);
        assert!(after.contains(Y) && after.contains(V));
        assert!(after.contains("\"radius\": 12.0\r\n") && after.contains("-6.0,\r\n      100.0,\r\n      -53.4") && after.contains("\"room\": 3,"), "{after}");
        assert!(after.contains("\"notes\": {\r\n   \"why\": \"caf\u{e9} \\\"kept\\\"\"\r\n  }\r\n },\r\n \"extra/gate_02\""));
        let rec: &Json = out.get("record").unwrap();
        assert_eq!(rec.get("notes"), json::parse(X.trim_start().split_once(": ").unwrap().1).unwrap().get("notes"));
        assert_eq!(out.get("rev").and_then(Json::as_str), Some(rev(rec).as_str()));
        assert_eq!(out.get("version").and_then(Json::as_str), Some(version(&p).as_str()));
        assert!(!p.with_extension("json.tmp").exists());
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"extra/gate_02\",\"version\":\"{v}\",\"unset\":[\"watches\",\"timed\"]}}")).unwrap();
        let rec: &Json = out.get("record").unwrap();
        assert!(rec.get("watches").is_none() && rec.get("timed").is_none() && rec.get("map").is_some());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_update_that_changes_nothing_leaves_the_file_byte_identical() {
        let t: String = file(&[X, Y, V]);
        let d: PB = dir("same", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let rec: Json = json::parse(X.trim_start().split_once(": ").unwrap().1).unwrap();
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"extra/gate_01\",\"version\":\"{v}\",\"record\":{rec}}}")).unwrap();
        assert_eq!(out.get("changed"), Some(&Json::Bool(false)));
        assert_eq!(on_disk(&p), t);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn add_appends_one_gate_under_the_next_free_custom_id_or_the_one_asked_for() {
        let t: String = file(&[X, V, " \"extra/gate_09\": {\r\n  \"map\": \"Q\"\r\n }"]);
        let d: PB = dir("add", &t);
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"map\":\"R\",\"held\":true}}}}")).unwrap();
        assert_eq!(out.get("id").and_then(Json::as_str), Some("extra/gate_10"));
        assert!(on_disk(&p).ends_with(",\r\n \"extra/gate_10\": {\r\n  \"map\": \"R\",\r\n  \"held\": true\r\n }\r\n}\r\n"));
        assert!(on_disk(&p).starts_with(t.trim_end_matches("\r\n}\r\n")));
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"add\",\"id\":\"extra/gate_30\",\"version\":\"{v}\",\"record\":{{\"map\":\"S\"}}}}")).unwrap();
        assert_eq!(out.get("record").and_then(|r| r.get("map")).and_then(Json::as_str), Some("S"));
        let v: String = version(&p);
        let dup: Fail = ask(&p, &format!("{{\"op\":\"add\",\"id\":\"extra/gate_30\",\"version\":\"{v}\",\"record\":{{}}}}")).unwrap_err();
        assert!(dup.status == 409 && dup.msg.contains("exists"), "{dup:?}");
        fs::remove_dir_all(&d).unwrap();
        let d: PB = dir("add-empty", &file(&[]));
        let p: PB = path(&d);
        let v: String = version(&p);
        let out: Json = ask(&p, &format!("{{\"op\":\"add\",\"version\":\"{v}\",\"record\":{{\"map\":\"R\"}}}}")).unwrap();
        assert_eq!(out.get("id").and_then(Json::as_str), Some("extra/gate_01"));
        assert_eq!(on_disk(&p), "{\r\n \"extra/gate_01\": {\r\n  \"map\": \"R\"\r\n }\r\n}\r\n");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn delete_takes_a_custom_gate_first_middle_last_or_only_and_a_vanilla_one_is_refused() {
        let d: PB = dir("delete", &file(&[X]));
        let p: PB = path(&d);
        let del = |id: &str| {
            let v: String = version(&p);
            ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"{id}\",\"version\":\"{v}\"}}"))
        };
        assert_eq!(del("extra/gate_01").unwrap().get("record"), Some(&Json::Null));
        assert_eq!(on_disk(&p), file(&[]));
        for (id, left) in [("extra/gate_01", [Y, V]), ("extra/gate_02", [X, V])] {
            fs::write(&p, file(&[X, Y, V])).unwrap();
            del(id).unwrap();
            assert_eq!(on_disk(&p), file(&left), "{id}");
        }
        fs::write(&p, file(&[V, X])).unwrap();
        del("extra/gate_01").unwrap();
        assert_eq!(on_disk(&p), file(&[V]));
        fs::write(&p, file(&[X, Y, V])).unwrap();
        assert_eq!(del("extra/gate_77").unwrap_err().status, 404);
        let before: String = on_disk(&p);
        assert_eq!(del("Stage/Stage_1").unwrap_err().status, 400);
        let v: String = version(&p);
        assert_eq!(ask(&p, &format!("{{\"op\":\"update\",\"id\":\"Stage/Stage_1\",\"version\":\"{v}\",\"record\":{{\"map\":\"Z\"}}}}")).unwrap_err().status, 400);
        assert_eq!(ask(&p, &format!("{{\"op\":\"add\",\"id\":\"Stage/Stage_2\",\"version\":\"{v}\",\"record\":{{}}}}")).unwrap_err().status, 400);
        assert_eq!(on_disk(&p), before);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_changed_on_disk_is_reapplied_when_the_gate_is_unchanged_and_refused_when_it_changed() {
        let d: PB = dir("stale", &file(&[X, Y, V]));
        let p: PB = path(&d);
        let seen: Json = list(&p, None).unwrap();
        let v: String = seen.get("version").and_then(Json::as_str).unwrap().to_string();
        let rv = |id: &str| seen.get("revs").and_then(|r| r.get(id)).and_then(Json::as_str).unwrap().to_string();
        let other: String = V.replace("\"D\"", "\"E\"");
        fs::write(&p, file(&[X, Y, &other])).unwrap();
        let out: Json = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"extra/gate_02\",\"version\":\"{v}\",\"rev\":\"{}\",\"record\":{{\"timed\":true}}}}", rv("extra/gate_02"))).unwrap();
        assert_eq!(out.get("reapplied"), Some(&Json::Bool(true)));
        assert!(on_disk(&p).contains(&other) && on_disk(&p).contains("\"timed\": true"));
        let moved: Fail = ask(&p, &format!("{{\"op\":\"update\",\"id\":\"extra/gate_02\",\"version\":\"{v}\",\"rev\":\"{}\",\"record\":{{\"timed\":false}}}}", rv("extra/gate_02"))).unwrap_err();
        assert!(moved.status == 409 && moved.msg.contains("gate extra/gate_02 changed on disk since you read it"), "{moved:?}");
        let norev: Fail = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"extra/gate_01\",\"version\":\"{v}\"}}")).unwrap_err();
        assert!(norev.status == 409 && norev.msg.contains("no rev"), "{norev:?}");
        let before: String = on_disk(&p);
        fs::write(&p, file(&[Y, V])).unwrap();
        let gone: Fail = ask(&p, &format!("{{\"op\":\"delete\",\"id\":\"extra/gate_01\",\"version\":\"{v}\",\"rev\":\"{}\"}}", rv("extra/gate_01"))).unwrap_err();
        assert!(gone.status == 409 && gone.msg.contains("deleted on disk"), "{gone:?}");
        fs::write(&p, before).unwrap();
        let raced: Fail = ask(&p, &format!("{{\"op\":\"add\",\"id\":\"extra/gate_02\",\"version\":\"{v}\",\"record\":{{}}}}")).unwrap_err();
        assert!(raced.status == 409 && raced.msg.contains("added on disk"), "{raced:?}");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_broken_file_or_request_is_refused_without_writing() {
        let d: PB = dir("broken", "[{\"id\":\"a\"}]");
        let p: PB = path(&d);
        assert_eq!(ask(&p, "{\"op\":\"delete\",\"id\":\"extra/gate_01\",\"version\":\"x\"}").unwrap_err().status, 422);
        fs::write(&p, "{\"extra/gate_01\":{},\"extra/gate_01\":{}}").unwrap();
        assert!(ask(&p, "{\"op\":\"delete\",\"id\":\"extra/gate_01\",\"version\":\"x\"}").unwrap_err().msg.contains("twice"));
        fs::write(&p, "{\"extra/gate_01\":3}").unwrap();
        assert_eq!(ask(&p, "{\"op\":\"delete\",\"id\":\"extra/gate_01\",\"version\":\"x\"}").unwrap_err().status, 422);
        fs::write(&p, file(&[X])).unwrap();
        for b in ["{\"op\":\"move\",\"version\":\"x\"}", "{\"op\":\"add\",\"version\":\"x\",\"record\":[]}", "{\"op\":\"add\",\"record\":{}}", "{\"op\":\"add\",\"version\":\"x\",\"id\":3,\"record\":{}}"] {
            assert_eq!(ask(&p, b).unwrap_err().status, 400, "{b}");
        }
        assert_eq!(on_disk(&p), file(&[X]));
        fs::remove_dir_all(&d).unwrap();
    }

    fn names(j: &Json, f: &str) -> Vec<String> {
        j.get(f).and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
    }

    fn keys(j: &Json) -> Vec<String> {
        j.as_obj().unwrap_or(&[]).iter().map(|e| e.0.clone()).collect()
    }

    fn against_the_schema(rec: &Json) -> Vec<String> {
        let s: Json = json::parse(include_str!("../../data/schemas/gates.schema.json")).unwrap();
        let defs: &Json = s.get("$defs").unwrap();
        let gate: &Json = defs.get("gate").unwrap();
        let mut bad: Vec<String> = Vec::new();
        let extra: &Json = &gate.get("allOf").and_then(Json::as_arr).unwrap()[2];
        assert_eq!(extra.get("if").and_then(|i| i.get("properties")).and_then(|p| p.get("source")).and_then(|x| x.get("const")).and_then(Json::as_str), Some("extra"));
        let mut need: Vec<String> = names(gate, "required");
        need.extend(names(extra.get("then").unwrap(), "required"));
        let props: Vec<String> = keys(gate.get("properties").unwrap());
        bad.extend(need.iter().filter(|f| rec.get(f).is_none()).map(|f| format!("row lacks {f}")));
        bad.extend(keys(rec).into_iter().filter(|f| !props.contains(f)).map(|f| format!("row has {f}, which the schema does not know")));
        if rec.get("locks").and_then(Json::as_arr).is_none_or(|l| !l.is_empty()) {
            bad.push("a custom row's locks are not []".to_string());
        }
        let ts: &[Json] = rec.get("targets").and_then(Json::as_arr).unwrap_or(&[]);
        let at: &Json = defs.get("actor_target").unwrap();
        let built: &Json = &at.get("allOf").and_then(Json::as_arr).unwrap()[1];
        let styles: Vec<String> = names(at.get("properties").and_then(|p| p.get("style")).unwrap(), "enum");
        match ts {
            [t] => {
                let mut want: Vec<String> = names(at, "required");
                want.extend(names(built.get("then").unwrap(), "required"));
                want.push("style".to_string());
                bad.extend(want.iter().filter(|f| t.get(f).is_none()).map(|f| format!("wall lacks {f}")));
                let tp: Vec<String> = keys(at.get("properties").unwrap());
                bad.extend(keys(t).into_iter().filter(|f| !tp.contains(f)).map(|f| format!("wall has {f}, which the schema does not know")));
                if !t.get("style").and_then(Json::as_str).is_some_and(|x| styles.iter().any(|y| y == x)) {
                    bad.push("wall style is not one of the enemy barriers".to_string());
                }
            }
            _ => bad.push(format!("a custom row has {} targets, not 1", ts.len())),
        }
        let en: &Json = gate.get("properties").and_then(|p| p.get("can_have")).and_then(|c| c.get("properties")).and_then(|p| p.get("enemies")).unwrap();
        match enemies(rec) {
            Some(e) => {
                bad.extend(names(en, "required").iter().filter(|f| e.get(f).is_none()).map(|f| format!("can_have.enemies lacks {f}")));
                bad.extend(keys(e).into_iter().filter(|f| !keys(en.get("properties").unwrap()).contains(f)).map(|f| format!("can_have.enemies has {f}")));
                let z: &Json = e.get("zone").unwrap_or(&Json::Null);
                bad.extend(names(defs.get("zone").unwrap(), "required").iter().filter(|f| z.get(f).is_none()).map(|f| format!("zone lacks {f}")));
            }
            None => bad.push("can_have has no enemies".to_string()),
        }
        bad
    }

    #[test]
    fn a_wall_saved_the_way_the_editor_saves_it_is_schema_v2_keeps_its_other_fields_and_still_loads() {
        use ootrr_core::enemy_rando::data as ed;
        let all: Json = json::parse(ed::GATES).unwrap();
        let (id, cur): &(String, Json) = all.as_obj().unwrap().iter().find(|(k, r)| k.starts_with("extra/gate_") && wall(r).is_some()).unwrap();
        assert_eq!(against_the_schema(cur), Vec::<String>::new(), "{id} on disk");
        let d: PB = dir("wall-v2", ed::GATES);
        let p: PB = path(&d);
        let mut t: Json = wall(cur).unwrap().clone();
        t.put("name", "the test wall".into());
        t.put("radius", Json::Num(11.5));
        let mut e: Json = enemies(cur).unwrap().clone();
        let mut z: Json = e.get("zone").unwrap().clone();
        z.put("height", Json::Num(9.0));
        e.put("zone", z);
        let mut can: Json = cur.get("can_have").unwrap().clone();
        can.put("enemies", e);
        let rec: Json = Json::obj()
            .with("targets", Json::Arr(vec![t]))
            .with("can_have", can)
            .with("can_be_used", Json::Bool(!held(cur)))
            .with("cannot_be_used_reason", cannot_be_used_reason(cur).map(Json::from).unwrap_or(Json::Null));
        let req: Json = Json::obj().with("op", "update".into()).with("id", id.as_str().into()).with("version", version(&p).as_str().into()).with("record", rec);
        let out: Json = edit(&p, &req).unwrap();
        let saved: &Json = out.get("record").unwrap();
        assert_eq!(out.get("changed"), Some(&Json::Bool(true)));
        assert_eq!(against_the_schema(saved), Vec::<String>::new(), "{id} saved");
        for (f, x) in cur.as_obj().unwrap() {
            if !["targets", "can_have", "can_be_used", "cannot_be_used_reason"].contains(&f.as_str()) {
                assert_eq!(saved.get(f), Some(x), "{f}");
            }
        }
        assert_eq!(keys(saved), keys(cur));
        assert_eq!(wall(saved).and_then(|w| w.get("style")), wall(cur).and_then(|w| w.get("style")));
        assert_eq!(wall(saved).and_then(|w| w.get("walls")), wall(cur).and_then(|w| w.get("walls")));
        let text: String = fs::read_to_string(&p).unwrap();
        let left: Json = json::parse(&text).unwrap();
        for (k, r) in all.as_obj().unwrap().iter().filter(|(k, _)| k != id) {
            assert_eq!(left.get(k), Some(r), "{k}");
        }
        let loaded: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &text).unwrap();
        let b: &ed::Barrier = loaded.gate(id).and_then(|g| g.barrier.as_ref()).unwrap();
        assert_eq!((b.name.as_str(), b.radius, b.zone.as_ref().map(|z| z.height)), ("the test wall", 11.5, Some(9.0)));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_game_wall_with_a_hash_is_not_a_built_wall() {
        let r: Json = json::parse(r#"{"map":"KokiriForest","targets":[{"kind":"wall","style":"enemy_barrier_01","hash":"00000000000000aa","map":"KokiriForest_Adult"}],"can_have":{"enemies":{"guard_kind":null,"more_kind":null,"zone":null}},"can_be_used":false,"cannot_be_used_reason":"test"}"#).unwrap();
        assert!(wall(&r).is_none());
        assert!(enemies(&r).is_some() && held(&r));
        assert!(matches_map("KokiriForest/x", &r, "KokiriForest_Child"));
    }

    #[test]
    fn overworld_child_and_adult_gates_match_by_prefix_and_barrier_map() {
        let kf_child: Json = json::parse(r#"{"map":"KokiriForest"}"#).unwrap();
        let kf_barrier: Json = json::parse(r#"{"map":"KokiriForest","targets":[{"kind":"wall","style":"enemy_barrier_08","map":"KokiriForest_Child"}]}"#).unwrap();
        let wt: Json = json::parse(r#"{"map":"WaterTemple"}"#).unwrap();
        assert!(matches_map("KokiriForest_Child/hole_1", &kf_child, "KokiriForest_Child"));
        assert!(!matches_map("KokiriForest_Child/hole_1", &kf_child, "KokiriForest_Adult"));
        assert!(matches_map("KokiriForest_Child/hole_1", &kf_child, "KokiriForest"));
        assert!(matches_map("extra/gate_06", &kf_barrier, "KokiriForest_Child"));
        assert!(!matches_map("extra/gate_06", &kf_barrier, "KokiriForest_Adult"));
        assert!(!matches_map("WaterTemple/g", &wt, "KokiriForest_Child"));
        assert_eq!(map_mismatch_owner("KokiriForest_Adult/hole_bad", &kf_child, "KokiriForest_Child"), "KokiriForest_Adult");
        assert_eq!(map_mismatch_owner("extra/gate_06", &kf_barrier, "KokiriForest_Adult"), "KokiriForest_Child");
        assert_eq!(map_mismatch_owner("WaterTemple/g", &wt, "KokiriForest_Child"), "WaterTemple");
    }
}
