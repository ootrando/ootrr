use std::collections::BTreeMap as Tree;
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::OnceLock;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::catalog::{Catalog, Loc};
use ootrr_core::difficulty::gates::chest_sources;
use ootrr_core::enemy_rando::data::{self as ed, Age, Data};
use ootrr_core::enemy_rando::gate_lock::{self as gl, Facts};
use ootrr_core::json::{self as js, Json};
use ootrr_core::placement::hash_of;
use ootrr_core::romfs::Romfs;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};

pub const GUARD: &str = "Enemy_Lizalfos";
pub const SETTING: &str = "enemy_gates";
const HALF: f64 = 8.0;
const HEIGHT: f64 = 8.0;
const STEP: f64 = 4.0;
const READS: [&str; 2] = ["Dead", "Logic_Alive"];
const GATE: &str = "extra/gate_";
const SPOT: &str = "extra/gate/";

pub struct Files {
    pub kinds: String,
    pub places: String,
    pub gates: String,
    pub places_at: PB,
    pub gates_at: PB,
}

impl Files {
    pub fn read(root: &P) -> Option<Files> {
        let d: PB = root.join("data");
        let places_at: PB = d.join("enemy_placements.json");
        let gates_at: PB = d.join("gates.json");
        let places: String = fs::read_to_string(&places_at).ok()?;
        let gates: String = fs::read_to_string(&gates_at).ok()?;
        let kinds: String = fs::read_to_string(d.join("enemy_kinds.json")).unwrap_or_else(|_| ed::KINDS.to_string());
        Some(Files { kinds, places, gates, places_at, gates_at })
    }
}

pub struct Game {
    rf: Romfs,
    facts: Vec<(String, Facts)>,
}

impl Game {
    pub fn new(rf: Romfs) -> Game {
        Game { rf, facts: Vec::new() }
    }

    fn facts(&mut self, cat: &Catalog, map: &str) -> Result<&Facts, String> {
        let at: usize = match self.facts.iter().position(|(m, _)| m == map) {
            Some(i) => i,
            None => {
                let f: Facts = Facts::read_files(&mut self.rf, cat, &chest_sources(map)).map_err(|e| e.to_string())?;
                self.facts.push((map.to_string(), f));
                self.facts.len() - 1
            }
        };
        self.facts.get(at).map(|x| &x.1).ok_or_else(|| "no facts".to_string())
    }
}

fn catalog() -> Result<&'static Catalog, String> {
    static CAT: OnceLock<Result<Catalog, String>> = OnceLock::new();
    CAT.get_or_init(|| Catalog::parse(ootrr_core::slice::data::CATALOG_JSON).map_err(|e| e.to_string())).as_ref().map_err(String::clone)
}

pub fn verdict(kinds: &str, places: &str, gates: &str, game: Option<&mut Game>, only: &[String]) -> Result<(), String> {
    let d: Data = Data::parse(kinds, places, gates).map_err(|e| e.to_string())?;
    let chests: Vec<&String> = only.iter().filter(|id| d.gate(id).and_then(|g| g.target.as_ref()).is_some_and(|t| t.chest().is_some())).collect();
    if chests.is_empty() {
        return Ok(());
    }
    let g: &mut Game = game.ok_or_else(|| "a chest gate is checked against the game files, and no game folder is open".to_string())?;
    let cat: &Catalog = catalog()?;
    for id in chests {
        let Some(dg) = d.gate(id) else {
            continue;
        };
        let Some(map) = dg.target.as_ref().map(|t| t.map().to_string()) else {
            continue;
        };
        let f: &Facts = g.facts(cat, &map)?;
        if let Some(y) = gl::game(&d, cat, f, dg) {
            return Err(gl::refused(&format!("{} {id}", ed::GATES_FILE), y).to_string());
        }
    }
    Ok(())
}

fn changed(old: &str, new: &str) -> Vec<String> {
    let (o, n): (Json, Json) = (js::parse(old).unwrap_or(Json::Null), js::parse(new).unwrap_or(Json::Null));
    n.as_obj().unwrap_or(&[]).iter().filter(|(k, v)| o.get(k) != Some(v)).map(|(k, _)| k.clone()).collect()
}

pub fn has_chest(text: &str, ids: &[String]) -> bool {
    let all: Json = js::parse(text).unwrap_or(Json::Null);
    ids.iter().any(|id| all.get(id).and_then(crate::gates::chest).is_some())
}

pub fn changed_ids(old: &str, new: &str) -> Vec<String> {
    changed(old, new)
}

pub fn guarded(kinds: &str, old: (&str, &str), new: (&str, &str), game: Option<&mut Game>) -> Hr<()> {
    let only: Vec<String> = changed(old.1, new.1);
    match verdict(kinds, new.0, new.1, game, &only) {
        Ok(()) => Ok(()),
        Err(m) => {
            let before: Option<String> = Data::parse(kinds, old.0, old.1).err().map(|e| e.to_string());
            if before.as_deref() == Some(m.as_str()) {
                Ok(())
            } else {
                Err(Fail::bad(&format!("not saved, the build would refuse it: {m}")))
            }
        }
    }
}

fn base_of(map: &str) -> &str {
    crate::place::base_of(map)
}

fn age_word(map: &str) -> &'static str {
    match gl::map_age(map) {
        Age::Child => "child",
        Age::Adult => "adult",
        Age::Both => "both",
    }
}

fn on_map(l: &Loc, map: &str) -> Option<u64> {
    l.refs.iter().find(|r| r.files.iter().any(|f| gl::map_of(f) == map)).map(|r| r.hash)
}

fn twin_of(l: &Loc, map: &str) -> Option<String> {
    let me: Age = gl::map_age(map);
    if me == Age::Both {
        return None;
    }
    let mut out: Vec<&str> = l.refs.iter().flat_map(|r| r.files.iter()).map(|f| gl::map_of(f)).filter(|m| *m != map && (m.ends_with("_Child") || m.ends_with("_Adult")) && gl::map_age(m) != me && base_of(m) == base_of(map)).collect();
    out.sort_unstable();
    out.first().map(|m| m.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub pos: [f64; 3],
    pub room: Option<i64>,
}

fn room_of(a: &Node) -> Option<i64> {
    match a.get("Dynamic")?.get(gl::ROOM)? {
        Node::I32(x) => Some(i64::from(*x)),
        Node::U32(x) => Some(i64::from(*x)),
        Node::I64(x) => Some(*x),
        _ => None,
    }
}

fn pos_of(a: &Node) -> [f64; 3] {
    let t: Vec<f64> = a.get("Translate").and_then(|t| t.as_arr()).map(|t| t.iter().filter_map(|x| if let Node::F32(v) = x { Some(f64::from(*v)) } else { None }).collect()).unwrap_or_default();
    match t.as_slice() {
        [x, y, z] => [r3(*x), r3(*y), r3(*z)],
        _ => [0.0; 3],
    }
}

fn r3(v: f64) -> f64 {
    let r: f64 = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

pub fn spots(rf: &mut Romfs, map: &str) -> Result<Tree<u64, Spot>, String> {
    let mut out: Tree<u64, Spot> = Tree::new();
    for f in chest_sources(map).iter().filter(|f| gl::map_of(f) == map) {
        let y: Byml = rf.read_byml(f).map_err(|e| e.to_string())?;
        for a in y.root.get("Actors").and_then(|x| x.as_arr()).unwrap_or(&[]) {
            let g: &str = a.get("Gyaml").and_then(|x| x.as_str()).unwrap_or("");
            if let Some(h) = hash_of(a).filter(|_| g.starts_with(gl::CHEST)) {
                out.insert(h, Spot { pos: pos_of(a), room: room_of(a) });
            }
        }
    }
    Ok(out)
}

fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    s.split('_').filter(|p| !p.is_empty()).collect::<Vec<&str>>().join("_")
}

fn next_free(gates: &Json, places: &Json) -> u32 {
    let g: u32 = gates.as_obj().unwrap_or(&[]).iter().filter_map(|(k, _)| k.strip_prefix(GATE).and_then(|n| n.parse::<u32>().ok())).max().unwrap_or(0);
    let p: u32 = places.as_arr().unwrap_or(&[]).iter().filter_map(|r| r.get("id").and_then(Json::as_str)).filter_map(|id| id.strip_prefix(SPOT).and_then(|r| r.split('/').next()).and_then(|n| n.parse::<u32>().ok())).max().unwrap_or(0);
    g.max(p) + 1
}

fn nums(v: &[f64]) -> Json {
    Json::Arr(v.iter().map(|x| Json::Num(*x)).collect())
}

pub struct Side {
    pub map: String,
    pub spot: Spot,
}

pub struct Draft {
    pub gates: Vec<(String, Json)>,
    pub places: Vec<Json>,
}

pub fn draft(gates: &Json, places: &Json, loc: &str, hash: u64, sides: &[Side], guard: &str) -> Draft {
    let first: u32 = next_free(gates, places);
    let challenge: Json = if sides.len() > 1 { slug(loc).into() } else { Json::Null };
    let mut out: Draft = Draft { gates: Vec::new(), places: Vec::new() };
    for (i, s) in sides.iter().enumerate() {
        let n: u32 = first + i as u32;
        let id: String = format!("{GATE}{n:02}");
        let spot: String = format!("{SPOT}{n:02}/0");
        let room: Json = s.spot.room.map_or(Json::Null, Json::Int);
        let p: [f64; 3] = s.spot.pos;
        let zone: Json = Json::obj().with("center", nums(&p)).with("half", nums(&[HALF, HALF])).with("height", Json::Num(HEIGHT)).with("yaw", Json::Num(0.0));
        let watch: Json = Json::obj().with("placement", spot.as_str().into()).with("reads", Json::strs(READS)).with("counted", Json::Bool(true));
        let target: Json = Json::obj().with("kind", "chest".into()).with("name", loc.into()).with("map", s.map.as_str().into()).with("hash", format!("{hash:016x}").into()).with("pos", nums(&p));
        let rec: Json = Json::obj()
            .with("source", "extra".into())
            .with("setting", SETTING.into())
            .with("map", base_of(&s.map).into())
            .with("room", room.clone())
            .with("module", Json::Null)
            .with("timed", Json::Bool(false))
            .with("opens", Json::obj().with("locations", Json::strs([loc])).with("exits", Json::Arr(Vec::new())).with("entries", Json::Arr(Vec::new())))
            .with("watches", Json::Arr(vec![watch]))
            .with("targets", Json::Arr(vec![target]))
            .with("locks", Json::Arr(Vec::new()))
            .with("can_have", Json::obj().with("enemies", Json::obj().with("guard_kind", guard.into()).with("more_kind", Json::Null).with("zone", zone)))
            .with("can_be_swapped", Json::Bool(true))
            .with("cannot_be_swapped_reason", Json::Null)
            .with("challenge", challenge.clone())
            .with("special", Json::Null)
            .with("can_be_used", Json::Bool(false))
            .with("cannot_be_used_reason", "new chest gate: not verified yet".into());
        let place: Json = Json::obj()
            .with("id", spot.as_str().into())
            .with("hash", Json::Null)
            .with("source", "extra".into())
            .with("setting", SETTING.into())
            .with("shuffle", Json::Bool(true))
            .with("map", base_of(&s.map).into())
            .with("room", room)
            .with("age", age_word(&s.map).into())
            .with("kind", guard.into())
            .with("scale", Json::Null)
            .with("scope", "enemy".into())
            .with("pos", nums(&[r3(p[0] + STEP), p[1], p[2]]))
            .with("rot_y", Json::Num(0.0))
            .with("spot", Json::Null)
            .with("drop", Json::obj().with("location", Json::Null))
            .with("can_be_swapped", Json::Bool(true))
            .with("cannot_be_swapped_reason", Json::Null)
            .with("spot_geometry_status", "verified".into())
            .with("always", Json::Bool(true))
            .with("origin", "hand".into())
            .with("gate", id.as_str().into())
            .with("soul_exempt", Json::Bool(false));
        out.gates.push((id, rec));
        out.places.push(place);
    }
    out
}

pub fn with_draft(f: &Files, d: &Draft) -> Hr<(String, String)> {
    let mut gates: Json = js::parse(&f.gates)?;
    let mut places: Json = js::parse(&f.places)?;
    for (id, r) in &d.gates {
        gates.put(id, r.clone());
    }
    if let Json::Arr(a) = &mut places {
        a.extend(d.places.iter().cloned());
    }
    Ok((places.to_string(), gates.to_string()))
}

fn sides(rf: &mut Romfs, l: &Loc, map: &str, here: Spot, twin: bool) -> Vec<Side> {
    let mut out: Vec<Side> = vec![Side { map: map.to_string(), spot: here }];
    if let Some(t) = twin_of(l, map).filter(|_| twin) {
        let hash: Option<u64> = on_map(l, &t);
        let there: Spot = hash.and_then(|h| spots(rf, &t).ok().and_then(|s| s.get(&h).copied())).unwrap_or(here);
        out.push(Side { map: t, spot: there });
    }
    out
}

fn tail(m: &str) -> (Json, Json) {
    match m.split_once("refused ") {
        Some((_, after)) => (after.split(' ').next().unwrap_or("").into(), after.into()),
        None => (Json::Null, m.into()),
    }
}

pub fn chests(f: &Files, game: &mut Game, map: &str, guard: &str) -> Hr<Json> {
    let cat: &Catalog = catalog().map_err(|e| Fail::new(500, &e))?;
    let broken: Option<String> = Data::parse(&f.kinds, &f.places, &f.gates).err().map(|e| e.to_string());
    let here: Tree<u64, Spot> = spots(&mut game.rf, map).map_err(|e| Fail::new(422, &e))?;
    let gates: Json = js::parse(&f.gates)?;
    let places: Json = js::parse(&f.places)?;
    let mut rows: Vec<Json> = Vec::new();
    for l in cat.of_kind("chest") {
        let Some(h) = on_map(l, map) else {
            continue;
        };
        let spot: Spot = here.get(&h).copied().unwrap_or(Spot { pos: [0.0; 3], room: None });
        let ss: Vec<Side> = sides(&mut game.rf, l, map, spot, true);
        let twin: Json = ss.get(1).map_or(Json::Null, |s| s.map.as_str().into());
        let d: Draft = draft(&gates, &places, &l.name, h, &ss, guard);
        let ids: Vec<String> = d.gates.iter().map(|g| g.0.clone()).collect();
        let (p, g): (String, String) = with_draft(f, &d)?;
        let why: Option<String> = match &broken {
            Some(b) => Some(b.clone()),
            None => verdict(&f.kinds, &p, &g, Some(game), &ids).err(),
        };
        let (code, text): (Json, Json) = why.as_deref().map_or((Json::Null, Json::Null), tail);
        rows.push(
            Json::obj()
                .with("name", l.name.as_str().into())
                .with("hash", format!("{h:016x}").into())
                .with("room", spot.room.map_or(Json::Null, Json::Int))
                .with("pos", nums(&spot.pos))
                .with("twin", twin)
                .with("ok", Json::Bool(why.is_none()))
                .with("code", code)
                .with("why", text)
                .with("message", why.map_or(Json::Null, Json::from)),
        );
    }
    let mut out: Json = Json::obj().with("map", map.into()).with("guard_kind", guard.into()).with("chests", Json::Arr(rows));
    if let Some(b) = broken {
        out.put("broken", b.into());
    }
    Ok(out)
}

fn op(kind: &str, version: &str) -> Json {
    Json::obj().with("op", kind.into()).with("version", version.into())
}

fn write_all(f: &Files, places: &[Json], gates: &[Json]) -> Hr<()> {
    let new_places: String = crate::records::apply_ops(&f.places, crate::placements::KIND, places, true)?;
    let new_gates: String = crate::records::apply_ops(&f.gates, crate::gates::KIND, gates, false)?;
    let _g: crate::data_lock::FileLock = crate::data_lock::hold_for(&f.places_at)?;
    let disk_places: String = fs::read_to_string(&f.places_at).map_err(|e| Fail::new(409, &format!("the placements file cannot be read: {e}")))?;
    let disk_gates: String = fs::read_to_string(&f.gates_at).map_err(|e| Fail::new(409, &format!("the gates file cannot be read: {e}")))?;
    if crate::records::hash(disk_places.as_bytes()) != crate::records::hash(f.places.as_bytes())
        || crate::records::hash(disk_gates.as_bytes()) != crate::records::hash(f.gates.as_bytes())
    {
        return Err(Fail::new(409, "the gate or enemy file changed on disk since you read it; reload the map and try again"));
    }
    let writes: Vec<(PB, String)> = vec![(f.places_at.clone(), new_places), (f.gates_at.clone(), new_gates)];
    crate::editor::commit_files(&writes).map_err(|e| Fail::new(500, &format!("failed to save chest gate files: {e}")))
}

pub fn add(f: &Files, game: &mut Game, j: &Json) -> Hr<Json> {
    stale(f, j)?;
    let map: &str = body::text(j, "map")?;
    let name: &str = body::text(j, "location")?;
    let guard: &str = body::opt_text(j, "guard_kind")?.unwrap_or(GUARD);
    let twin: bool = j.get("twin").and_then(Json::as_bool) != Some(false);
    let cat: &Catalog = catalog().map_err(|e| Fail::new(500, &e))?;
    let l: &Loc = cat.by_name(name).filter(|l| l.kind == "chest").ok_or_else(|| Fail::bad(&format!("{name} is not a chest")))?;
    let h: u64 = on_map(l, map).ok_or_else(|| Fail::bad(&format!("{name} does not stand on {map}")))?;
    let here: Tree<u64, Spot> = spots(&mut game.rf, map).map_err(|e| Fail::new(422, &e))?;
    let spot: Spot = here.get(&h).copied().ok_or_else(|| Fail::new(422, &format!("{name} has no chest in the game files of {map}")))?;
    let ss: Vec<Side> = sides(&mut game.rf, l, map, spot, twin);
    let d: Draft = draft(&js::parse(&f.gates)?, &js::parse(&f.places)?, name, h, &ss, guard);
    let (p, g): (String, String) = with_draft(f, &d)?;
    guarded(&f.kinds, (&f.places, &f.gates), (&p, &g), Some(game))?;
    let pops: Vec<Json> = d.places.iter().map(|r| op("add", "").with("record", r.clone())).collect();
    let gops: Vec<Json> = d.gates.iter().map(|(id, r)| op("add", "").with("id", id.as_str().into()).with("record", r.clone())).collect();
    write_all(f, &pops, &gops)?;
    answer(f, d.gates.iter().map(|x| x.0.clone()).collect(), d.places.iter().filter_map(|x| x.get("id").and_then(Json::as_str).map(str::to_string)).collect())
}

fn stale(f: &Files, j: &Json) -> Hr<()> {
    let (gv, pv): (&str, &str) = (body::text(j, "version")?, body::text(j, "placements_version")?);
    if gv != crate::records::hash(f.gates.as_bytes()) || pv != crate::records::hash(f.places.as_bytes()) {
        return Err(Fail::new(409, "the gate or enemy file changed on disk since you read it; reload the map and try again"));
    }
    Ok(())
}

fn answer(f: &Files, gates: Vec<String>, places: Vec<String>) -> Hr<Json> {
    let g: Json = crate::gates::list(&f.gates_at, None)?;
    let p: Json = crate::placements::list(&f.places_at, None)?;
    let recs: Vec<(String, Json)> = gates.iter().map(|id| (id.clone(), g.get("gates").and_then(|x| x.get(id)).cloned().unwrap_or(Json::Null))).collect();
    let revs: Vec<(String, Json)> = gates.iter().map(|id| (id.clone(), g.get("revs").and_then(|x| x.get(id)).cloned().unwrap_or(Json::Null))).collect();
    Ok(Json::obj()
        .with("ids", Json::Arr(gates.iter().map(|s| s.as_str().into()).collect()))
        .with("placements", Json::Arr(places.iter().map(|s| s.as_str().into()).collect()))
        .with("gates", Json::Obj(recs))
        .with("revs", Json::Obj(revs))
        .with("version", g.get("version").cloned().unwrap_or(Json::Null))
        .with("placements_version", p.get("version").cloned().unwrap_or(Json::Null)))
}

pub fn twins(gates: &Json, id: &str) -> Vec<String> {
    let all: &[(String, Json)] = gates.as_obj().unwrap_or(&[]);
    let hash: Option<&Json> = all.iter().find(|(k, _)| k == id).and_then(|(_, r)| crate::gates::chest(r)).and_then(|t| t.get("hash"));
    match hash {
        None => Vec::new(),
        Some(h) => all.iter().filter(|(k, r)| k.starts_with(GATE) && crate::gates::chest(r).and_then(|t| t.get("hash")) == Some(h)).map(|(k, _)| k.clone()).collect(),
    }
}

pub fn delete(f: &Files, game: &mut Game, j: &Json) -> Hr<Json> {
    stale(f, j)?;
    let id: &str = body::text(j, "id")?;
    let mut gates: Json = js::parse(&f.gates)?;
    let mut places: Json = js::parse(&f.places)?;
    let ids: Vec<String> = twins(&gates, id);
    if ids.is_empty() {
        return Err(Fail::bad(&format!("{id} is not a custom chest gate")));
    }
    let spots: Vec<String> = ids.iter().filter_map(|g| g.strip_prefix(GATE)).map(|n| format!("{SPOT}{n}/")).collect();
    if let Json::Obj(m) = &mut gates {
        m.retain(|(k, _)| !ids.contains(k));
    }
    let mut gone: Vec<String> = Vec::new();
    let mut freed: Vec<String> = Vec::new();
    if let Json::Arr(a) = &mut places {
        a.retain(|r| {
            let pid: &str = r.get("id").and_then(Json::as_str).unwrap_or("");
            let drop: bool = spots.iter().any(|s| pid.starts_with(s.as_str()));
            if drop {
                gone.push(pid.to_string());
            }
            !drop
        });
        for r in a.iter_mut() {
            if r.get("gate").and_then(Json::as_str).is_some_and(|g| ids.iter().any(|x| x == g))
                && let Json::Obj(m) = r
            {
                m.retain(|(k, _)| k != "gate");
                freed.extend(m.iter().find(|(k, _)| k == "id").and_then(|(_, v)| v.as_str()).map(str::to_string));
            }
        }
    }
    let (p, g): (String, String) = (places.to_string(), gates.to_string());
    guarded(&f.kinds, (&f.places, &f.gates), (&p, &g), Some(game))?;
    let mut pops: Vec<Json> = gone.iter().map(|id| op("delete", "").with("id", id.as_str().into())).collect();
    pops.extend(freed.iter().map(|id| op("update", "").with("id", id.as_str().into()).with("record", Json::obj()).with("unset", Json::strs(["gate"]))));
    let gops: Vec<Json> = ids.iter().map(|id| op("delete", "").with("id", id.as_str().into())).collect();
    write_all(f, &pops, &gops)?;
    let mut out: Json = answer(f, Vec::new(), Vec::new())?;
    out.put("deleted", Json::Arr(ids.iter().map(|s| s.as_str().into()).collect()));
    out.put("placements", Json::Arr(gone.iter().map(|s| s.as_str().into()).collect()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZR: &str = "ZR Open Grotto Chest";
    const ZR_CHILD: &str = "ZoraRiver_Child";
    const ZR_ADULT: &str = "ZoraRiver_Adult";
    const WELL: &str = "BottomOfTheWell";

    fn repo() -> PB {
        PB::from(env!("CARGO_MANIFEST_DIR")).join("..")
    }

    #[test]
    fn bug_write_all_refuses_concurrent_edit_without_overwriting_disk() {
        let d: PB = copy("concurrent-refuse");
        let f: Files = Files::read(&d).unwrap();
        let sentinel: String = format!("{}\n", f.gates);
        fs::write(&f.gates_at, &sentinel).unwrap();
        let err: Fail = write_all(&f, &[], &[]).unwrap_err();
        assert_eq!(err.status, 409);
        assert_eq!(fs::read_to_string(&f.gates_at).unwrap(), sentinel);
        let _ = fs::remove_dir_all(&d);
    }

    fn copy(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-chest-gates-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data")).unwrap();
        for f in ["gates.json", "enemy_placements.json", "enemy_kinds.json"] {
            fs::copy(repo().join("data").join(f), d.join("data").join(f)).unwrap();
        }
        d
    }

    fn freed(n: &str, g: &mut Game) -> (PB, Files) {
        let d: PB = copy(n);
        let f: Files = Files::read(&d).unwrap();
        let all: Json = js::parse(&f.gates).unwrap();
        let zr: Option<String> = all
            .as_obj()
            .and_then(|o| o.iter().find(|(k, r)| k.starts_with(GATE) && r.get("opens").and_then(|x| x.get("locations")).and_then(Json::as_arr).is_some_and(|ls| ls.iter().any(|l| l.as_str() == Some(ZR)))).map(|(k, _)| k.clone()));
        if let Some(id) = zr {
            let gone: Json = delete(&f, g, &ask(&f, &[("id", id.into())])).unwrap();
            assert_eq!(gone.get("deleted").and_then(Json::as_arr).map(<[Json]>::len), Some(2), "the live ZR chest gate and its twin");
            let f: Files = Files::read(&d).unwrap();
            return (d, f);
        }
        (d, f)
    }

    fn game() -> Option<Game> {
        let p: PB = std::env::var_os("OOTRR_ROMFS").map(PB::from)?;
        if p.is_dir() { Some(Game::new(Romfs::open(&p).unwrap())) } else { None }
    }

    fn ask(f: &Files, more: &[(&str, Json)]) -> Json {
        let mut j: Json = Json::obj().with("version", crate::records::hash(f.gates.as_bytes()).into()).with("placements_version", crate::records::hash(f.places.as_bytes()).into());
        for (k, v) in more {
            j.put(k, v.clone());
        }
        j
    }

    fn row<'a>(list: &'a Json, name: &str) -> &'a Json {
        list.get("chests").and_then(Json::as_arr).unwrap().iter().find(|r| r.get("name").and_then(Json::as_str) == Some(name)).unwrap()
    }

    #[test]
    fn a_draft_is_one_schema_v2_chest_record_and_guard_per_age_sharing_one_challenge() {
        let gates: Json = js::parse(r#"{"extra/gate_07": {}, "Stage/x": {}}"#).unwrap();
        let places: Json = js::parse(r#"[{"id": "extra/gate/09/0"}, {"id": "abc"}]"#).unwrap();
        let sides: Vec<Side> = vec![Side { map: ZR_CHILD.into(), spot: Spot { pos: [1.0, 2.0, 3.0], room: None } }, Side { map: ZR_ADULT.into(), spot: Spot { pos: [1.0, 2.0, 3.5], room: None } }];
        let d: Draft = draft(&gates, &places, ZR, 0x7aa8_0000_0000_0001, &sides, GUARD);
        let ids: Vec<&str> = d.gates.iter().map(|g| g.0.as_str()).collect();
        assert_eq!(ids, ["extra/gate_10", "extra/gate_11"], "the next id after both gates and orphan guard spots");
        let (_, c): &(String, Json) = &d.gates[0];
        let keys: Vec<&str> = c.as_obj().unwrap().iter().map(|e| e.0.as_str()).collect();
        assert_eq!(keys, ["source", "setting", "map", "room", "module", "timed", "opens", "watches", "targets", "locks", "can_have", "can_be_swapped", "cannot_be_swapped_reason", "challenge", "special", "can_be_used", "cannot_be_used_reason"]);
        assert_eq!(c.get("map").and_then(Json::as_str), Some("ZoraRiver"));
        assert_eq!(c.get("opens"), Some(&js::parse(r#"{"locations": ["ZR Open Grotto Chest"], "exits": [], "entries": []}"#).unwrap()));
        assert_eq!(c.get("targets"), Some(&js::parse(r#"[{"kind": "chest", "name": "ZR Open Grotto Chest", "map": "ZoraRiver_Child", "hash": "7aa8000000000001", "pos": [1.0, 2.0, 3.0]}]"#).unwrap()));
        assert_eq!(c.get("locks"), Some(&Json::Arr(Vec::new())));
        let e: &Json = c.get("can_have").and_then(|x| x.get("enemies")).unwrap();
        assert_eq!(e.get("guard_kind").and_then(Json::as_str), Some(GUARD));
        assert_eq!(e.get("zone"), Some(&js::parse(r#"{"center": [1.0, 2.0, 3.0], "half": [8.0, 8.0], "height": 8.0, "yaw": 0.0}"#).unwrap()));
        assert_eq!(c.get("can_be_used"), Some(&Json::Bool(false)));
        assert_eq!(c.get("challenge").and_then(Json::as_str), Some("zr_open_grotto_chest"));
        assert_eq!(d.gates[1].1.get("challenge"), c.get("challenge"));
        assert_eq!(d.gates[1].1.get("targets").and_then(|t| t.as_arr()).and_then(|t| t[0].get("map")).and_then(Json::as_str), Some(ZR_ADULT));
        let p: &Json = &d.places[1];
        assert_eq!((p.get("id").and_then(Json::as_str), p.get("gate").and_then(Json::as_str), p.get("age").and_then(Json::as_str)), (Some("extra/gate/11/0"), Some("extra/gate_11"), Some("adult")));
        assert_eq!(p.get("pos"), Some(&js::parse("[5.0, 2.0, 3.5]").unwrap()));
        let one: Draft = draft(&gates, &places, ZR, 1, &sides[..1], GUARD);
        assert_eq!(one.gates[0].1.get("challenge"), Some(&Json::Null));
    }

    #[test]
    fn a_chest_gate_s_twins_are_the_custom_records_with_its_hash() {
        let g: Json = js::parse(r#"{"extra/gate_30": {"targets": [{"kind": "chest", "hash": "00000000000000aa", "map": "A_Child"}]}, "extra/gate_31": {"targets": [{"kind": "chest", "hash": "00000000000000aa", "map": "A_Adult"}]}, "extra/gate_32": {"targets": [{"kind": "chest", "hash": "00000000000000bb", "map": "A_Adult"}]}, "extra/gate_33": {"targets": [{"kind": "wall"}]}}"#).unwrap();
        assert_eq!(twins(&g, "extra/gate_31"), ["extra/gate_30", "extra/gate_31"]);
        assert_eq!(twins(&g, "extra/gate_32"), ["extra/gate_32"]);
        assert!(twins(&g, "extra/gate_33").is_empty());
    }

    #[test]
    fn a_wall_gate_saved_through_the_build_check_keeps_its_other_fields_and_playtest_updates() {
        let d: PB = copy("wall");
        let f: Files = Files::read(&d).unwrap();
        let all: Json = js::parse(&f.gates).unwrap();
        let (id, cur): &(String, Json) = all.as_obj().unwrap().iter().find(|(k, r)| k.starts_with(GATE) && crate::gates::wall(r).is_some() && r.get("playtest").is_none() && r.get("opens").is_some_and(|o| *o != Json::Null)).unwrap();
        let mut check = |old: &str, new: &str| -> Hr<()> { guarded(&f.kinds, (&f.places, old), (&f.places, new), None) };
        let ver = |p: &P| crate::records::hash(fs::read_to_string(p).unwrap().as_bytes());
        for pt in [Json::obj().with("pos", Json::Arr(vec![Json::Num(1.0), Json::Num(2.0), Json::Num(3.0)])).with("yaw", Json::Num(45.0)), Json::Null] {
            let req: Json = Json::obj().with("op", "update".into()).with("id", id.as_str().into()).with("version", ver(&f.gates_at).into()).with("record", Json::obj().with("playtest", pt.clone()));
            let out: Json = crate::gates::edit_checked(&f.gates_at, &req, &mut check).unwrap();
            let saved: &Json = out.get("record").unwrap();
            assert_eq!(saved.get("playtest"), Some(&pt));
            for (k, v) in cur.as_obj().unwrap() {
                assert_eq!(saved.get(k), Some(v), "{id} {k}");
            }
            let left: Json = js::parse(&fs::read_to_string(&f.gates_at).unwrap()).unwrap();
            for (k, r) in all.as_obj().unwrap().iter().filter(|(k, _)| k != id) {
                assert_eq!(left.get(k), Some(r), "{k}");
            }
        }
        let before: String = fs::read_to_string(&f.gates_at).unwrap();
        let req: Json = Json::obj().with("op", "update".into()).with("id", id.as_str().into()).with("version", ver(&f.gates_at).into()).with("record", Json::obj().with("can_be_used", Json::Bool(true)).with("cannot_be_used_reason", Json::Null).with("opens", Json::Null));
        let no: Fail = crate::gates::edit_checked(&f.gates_at, &req, &mut check).unwrap_err();
        println!("WALL refusal: {}", no.msg);
        assert!(no.status == 400 && no.msg.contains(&format!("{} {id}: refused opens_nothing (refusal 7)", ed::GATES_FILE)), "{no:?}");
        assert_eq!(fs::read_to_string(&f.gates_at).unwrap(), before);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_file_the_build_refuses_already_still_takes_an_edit_that_adds_no_new_refusal() {
        let broken: &str = r#"{"extra/gate_01": {"map": "M"}}"#;
        let fixed: &str = r#"{"extra/gate_01": {"map": "N"}}"#;
        assert!(guarded(ed::KINDS, (ed::PLACEMENTS, broken), (ed::PLACEMENTS, fixed), None).is_ok());
        let no: Fail = guarded(ed::KINDS, (ed::PLACEMENTS, ed::GATES), (ed::PLACEMENTS, broken), None).unwrap_err();
        assert_eq!(no.status, 400);
    }

    #[test]
    fn feat_the_chest_list_gives_every_chest_of_a_map_the_builds_own_refusal() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let f: Files = Files::read(&repo()).unwrap();
        let cat: &Catalog = catalog().unwrap();
        let data: Data = Data::parse(&f.kinds, &f.places, &f.gates).unwrap();
        let mut seen: Vec<String> = Vec::new();
        for map in [WELL, ZR_CHILD, "InsideTheDekuTree"] {
            let list: Json = chests(&f, &mut g, map, GUARD).unwrap();
            assert!(list.get("broken").is_none(), "{list}");
            let facts: Facts = Facts::read_files(&mut g.rf, cat, &chest_sources(map)).unwrap();
            for r in list.get("chests").and_then(Json::as_arr).unwrap() {
                let name: &str = r.get("name").and_then(Json::as_str).unwrap();
                let code: &str = r.get("code").and_then(Json::as_str).unwrap_or("ok");
                println!("CHEST {map} {name}: {code} room {} twin {}", r.get("room").unwrap(), r.get("twin").unwrap());
                let l: &Loc = cat.by_name(name).unwrap();
                let taken: bool = data.gates.values().any(|g| g.opens.as_ref().is_some_and(|o| o.locations.contains(&l.name)));
                let want: &str = if l.refs.len() > 1 { "more_than_one_id" } else if taken { "taken" } else { gl::chest_why(&facts, l).map_or("ok", gl::code) };
                assert_eq!(code, want, "{name}: the loader's refusals come before the game files' ones, as in the build");
                if want != "ok" {
                    assert!(r.get("message").and_then(Json::as_str).unwrap().contains(&format!("refused {code} (refusal ")), "{r}");
                }
                assert_eq!(r.get("hash").and_then(Json::as_str).map(str::len), Some(16));
                seen.push(code.to_string());
            }
        }
        let zr: Json = chests(&f, &mut g, ZR_CHILD, GUARD).unwrap();
        let r: &Json = row(&zr, ZR);
        let zr_taken: bool = data.gates.values().any(|g| g.opens.as_ref().is_some_and(|o| o.locations.iter().any(|l| l == ZR)));
        assert_eq!((r.get("ok"), r.get("code").and_then(Json::as_str), r.get("twin").and_then(Json::as_str)), (Some(&Json::Bool(!zr_taken)), zr_taken.then_some("taken"), Some(ZR_ADULT)));
        for want in ["ok", "invisible", "taken", "named_in_a_room_graph"] {
            assert!(seen.iter().any(|c| c == want), "no {want} among {seen:?}");
        }
    }

    #[test]
    fn feat_a_chest_gate_for_the_zr_open_grotto_chest_and_its_twin_is_saved_checked_and_deleted() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (d, f): (PB, Files) = freed("zr", &mut g);
        let out: Json = add(&f, &mut g, &ask(&f, &[("map", ZR_CHILD.into()), ("location", ZR.into())])).unwrap();
        let ids: Vec<String> = out.get("ids").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).map(str::to_string).collect();
        assert_eq!(ids.len(), 2);
        let after: Files = Files::read(&d).unwrap();
        let data: Data = Data::parse(&after.kinds, &after.places, &after.gates).unwrap();
        let maps: Vec<String> = ids.iter().map(|id| data.gate(id).unwrap().target.as_ref().unwrap().map().to_string()).collect();
        assert_eq!(maps, [ZR_CHILD, ZR_ADULT]);
        verdict(&after.kinds, &after.places, &after.gates, Some(&mut g), &ids).unwrap();
        let recs: Json = js::parse(&after.gates).unwrap();
        let c: Vec<&Json> = ids.iter().map(|id| recs.get(id).unwrap()).collect();
        assert_eq!(c[0].get("challenge"), c[1].get("challenge"));
        assert_eq!(c[0].get("can_be_used"), Some(&Json::Bool(false)));
        for id in &ids {
            let n: &str = id.strip_prefix(GATE).unwrap();
            assert!(data.placement(&format!("{SPOT}{n}/0")).is_some_and(|p| p.gate.as_deref() == Some(id.as_str())), "{id}");
        }
        let old: Json = js::parse(&f.gates).unwrap();
        for (k, r) in old.as_obj().unwrap() {
            assert_eq!(recs.get(k), Some(r), "{k}");
        }
        if let Some(keep) = std::env::var_os("OOTRR_CHEST_GATE_OUT") {
            let to: PB = PB::from(keep);
            fs::create_dir_all(&to).unwrap();
            for n in ["gates.json", "enemy_placements.json"] {
                fs::copy(d.join("data").join(n), to.join(n)).unwrap();
            }
            println!("KEPT {}", to.display());
        }
        let again: Fail = add(&after, &mut g, &ask(&after, &[("map", ZR_ADULT.into()), ("location", ZR.into())])).unwrap_err();
        println!("ZR again: {}", again.msg);
        assert!(again.msg.contains("refused taken (refusal 3)"), "{again:?}");
        let gone: Json = delete(&after, &mut g, &ask(&after, &[("id", ids[1].as_str().into())])).unwrap();
        assert_eq!(gone.get("deleted").and_then(Json::as_arr).map(<[Json]>::len), Some(2));
        assert_eq!(fs::read_to_string(&f.gates_at).unwrap(), f.gates, "the gate file is back byte for byte");
        assert_eq!(fs::read_to_string(&f.places_at).unwrap(), f.places, "the enemy file is back byte for byte");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_a_chest_gate_the_build_refuses_is_not_saved_and_gives_the_builds_reason() {
        let Some(mut g) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (d, f): (PB, Files) = freed("refused", &mut g);
        let cat: &Catalog = catalog().unwrap();
        let data: Data = Data::parse(&f.kinds, &f.places, &f.gates).unwrap();
        let free = |l: &Loc| l.refs.len() == 1 && !data.gates.values().any(|g| g.opens.as_ref().is_some_and(|o| o.locations.contains(&l.name)));
        let mut hidden: Option<(&str, &Loc)> = None;
        for m in [WELL, "InsideTheDekuTree", "DodongoCavern", "ForestTemple", "FireTemple", "WaterTemple", "ShadowTemple", "SpiritTemple", "IceCavern", "GerudoTrainingGround", "InsideGanonCastle"] {
            let facts: Facts = Facts::read_files(&mut g.rf, cat, &chest_sources(m)).unwrap();
            if let Some(l) = cat.of_kind("chest").find(|l| on_map(l, m).is_some() && free(l) && gl::chest_why(&facts, l) == Some(gl::Why::HiddenByTheGame)) {
                hidden = Some((m, l));
                break;
            }
        }
        let (hm, hl): (&str, &Loc) = hidden.unwrap();
        let cases: [(&str, &str, bool, &str); 3] = [(WELL, "Bottom of the Well Invisible Gap Chest", true, "invisible"), (hm, hl.name.as_str(), true, "hidden_by_the_game"), (ZR_CHILD, ZR, false, "one_age_only")];
        for (map, loc, twin, want) in cases {
            let no: Fail = add(&f, &mut g, &ask(&f, &[("map", map.into()), ("location", loc.into()), ("twin", Json::Bool(twin))])).unwrap_err();
            println!("REFUSED {loc}: {}", no.msg);
            assert!(no.status == 400 && no.msg.contains(&format!("refused {want} (refusal ")), "{loc}: {no:?}");
            let list: Json = chests(&f, &mut g, map, GUARD).unwrap();
            if twin {
                assert_eq!(row(&list, loc).get("code").and_then(Json::as_str), Some(want), "{loc}: the list and the save agree");
            }
        }
        assert_eq!(fs::read_to_string(&f.gates_at).unwrap(), f.gates);
        assert_eq!(fs::read_to_string(&f.places_at).unwrap(), f.places);
        fs::remove_dir_all(&d).unwrap();
    }
}
