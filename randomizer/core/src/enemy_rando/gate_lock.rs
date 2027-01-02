use std::collections::{BTreeSet as Set, HashMap as Map};

use crate::byml::{Byml, Node};
use crate::catalog::{Catalog, Loc};
use crate::enemy_rando::data::{Age, Data, Gate, Kind as Ek, Source, Zone};
use crate::enemy_rando::kill_gen::{pairs, WEAPONS};
use crate::error::{Error as E, Res};
use crate::placement::hash_of;
use crate::romfs::Romfs;

pub const CHEST: &str = "Obj_TBox";
pub const NO_BAKE: &str = "_NoBake";
pub const GLASS: &str = "Glass";
pub const INVISIBLE: &str = "Invisible";
pub const ROOM: &str = "DefaultDungeonRoomIndex";
pub const CHILD_WEAPONS: [&str; 6] = ["sword", "bomb", "boomerang", "slingshot", "dins_fire", "shield"];
pub const ADULT_WEAPONS: [&str; 8] = ["sword", "bomb", "hammer", "hookshot", "dins_fire", "shield", "bow", "fire_arrows"];
pub const SWORD: &str = "sword";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Enemies,
}

pub const ENEMIES: &str = "enemies";
pub const SILVER_RUPEES: &str = "silver_rupees";
pub const KINDS: &[(&str, Kind)] = &[(ENEMIES, Kind::Enemies)];
pub const LOCKS: [&str; 10] = [ENEMIES, SILVER_RUPEES, "switch", "eye", "torches", "small_key", "boss_key", "puzzle", "other", "unknown"];
pub const TARGETS: [&str; 6] = ["door", "chest", "wall", "ice", "net", "other"];
pub const STYLES: [&str; 3] = ["enemy_barrier_01", "enemy_barrier_06", "enemy_barrier_08"];

#[derive(Clone, Debug, PartialEq)]
pub struct Lock {
    pub kind: Kind,
    pub guard_kind: Option<String>,
    pub more_kind: Option<String>,
    pub zone: Option<Zone>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Wall { name: String, map: String },
    Chest { name: String, map: String, chest: u64 },
}

impl Target {
    pub fn map(&self) -> &str {
        match self {
            Target::Wall { map, .. } | Target::Chest { map, .. } => map,
        }
    }

    pub fn chest(&self) -> Option<u64> {
        match self {
            Target::Chest { chest, .. } => Some(*chest),
            Target::Wall { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Shape,
    NoLock,
    UnknownLock,
    NotAChest,
    Invisible,
    HiddenByTheGame,
    NamedInARoomGraph,
    MoreThanOneId,
    NoHiddenVersion,
    NotItsId,
    Taken,
    OneAgeOnly,
    NoZone,
    NoGuard,
    OtherRoom,
    NoKillRule,
    NothingBeatsIt,
    GuardsFixed,
    OpensNothing,
}

pub const WHYS: &[(Why, &str, u8, &str)] = &[
    (Why::Shape, "shape", 1, "its targets do not fit its source: a custom gate shuts one chest or one built wall (v1: a barrier or a target, not both), a vanilla gate has a lock"),
    (Why::NoLock, "no_lock", 1, "nothing can open its target"),
    (Why::UnknownLock, "unknown_lock", 1, "it names a kind of lock the build does not know"),
    (Why::NotAChest, "not_a_chest", 2, "no chest with that id stands in the game files"),
    (Why::Invisible, "invisible", 2, "the chest is invisible"),
    (Why::HiddenByTheGame, "hidden_by_the_game", 2, "the game already hides the chest"),
    (Why::NamedInARoomGraph, "named_in_a_room_graph", 2, "a room's logic graph names the chest"),
    (Why::MoreThanOneId, "more_than_one_id", 2, "the chest has more than one id"),
    (Why::NoHiddenVersion, "no_hidden_version", 2, "the chest's model has no hidden version"),
    (Why::NotItsId, "not_its_id", 2, "opens.locations is not the one chest of that id on the target's map"),
    (Why::Taken, "taken", 3, "another gate already shuts this chest"),
    (Why::OneAgeOnly, "one_age_only", 4, "the chest stands in both ages' maps and only one has a record"),
    (Why::NoZone, "no_zone", 5, "it has no zone"),
    (Why::NoGuard, "no_guard", 5, "it has no guard"),
    (Why::OtherRoom, "other_room", 5, "a guard stands in another dungeon room than the chest"),
    (Why::NoKillRule, "no_kill_rule", 5, "a guard's kind has no kill rule"),
    (Why::NothingBeatsIt, "nothing_beats_it", 5, "Link at that map's age has nothing that beats a guard"),
    (Why::GuardsFixed, "guards_fixed", 6, "can_be_swapped is false"),
    (Why::OpensNothing, "opens_nothing", 7, "it is not held and opens nothing"),
];

pub fn code(y: Why) -> &'static str {
    WHYS.iter().find(|w| w.0 == y).map_or("", |w| w.1)
}

pub fn refused(w: &str, y: Why) -> E {
    let (_, c, n, t): (Why, &str, u8, &str) = *WHYS.iter().find(|x| x.0 == y).unwrap_or(&WHYS[0]);
    E::Msg(format!("enemy data: {w}: refused {c} (refusal {n}): {t}"))
}

pub fn map_age(map: &str) -> Age {
    if map.contains("_Child") {
        Age::Child
    } else if map.contains("_Adult") {
        Age::Adult
    } else {
        Age::Both
    }
}

fn age_of(map: &str, loc: Option<&Loc>) -> Age {
    match (map_age(map), loc.map(|l| l.age.as_str())) {
        (Age::Both, Some("child")) => Age::Child,
        (Age::Both, Some("adult")) => Age::Adult,
        (a, _) => a,
    }
}

pub fn map_of(file: &str) -> &str {
    let stem: &str = file.rsplit('/').next().unwrap_or(file);
    let stem: &str = stem.split('.').next().unwrap_or(stem);
    stem.strip_suffix("_Dynamic").or_else(|| stem.strip_suffix("_Static")).unwrap_or(stem)
}

fn opens_any(g: &Gate) -> bool {
    g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))
}

fn beats(k: &Ek, age: Age) -> bool {
    let ws: &[&str] = match age {
        Age::Child => &CHILD_WEAPONS,
        Age::Adult => &ADULT_WEAPONS,
        Age::Both => return beats(k, Age::Child) || beats(k, Age::Adult),
    };
    let has = |i: usize| ws.contains(&WEAPONS[i].0);
    (0..WEAPONS.len()).any(|i| has(i) && WEAPONS[i].1(&k.dies_by) == Some(true)) || pairs(&[k]).iter().any(|p| p.iter().all(|i| has(*i)))
}

pub fn guard_kinds(d: &Data, g: &Gate, l: &Lock) -> Vec<(String, Option<i64>)> {
    g.watches
        .iter()
        .filter_map(|w| d.placement(&w.placement))
        .enumerate()
        .map(|(j, p)| {
            let k: Option<&String> = if j == 0 { l.guard_kind.as_ref() } else { l.more_kind.as_ref().or(l.guard_kind.as_ref()) };
            (k.cloned().unwrap_or_else(|| p.kind.clone()), p.room)
        })
        .collect()
}

pub fn record(d: &Data, cat: Option<&Catalog>, g: &Gate) -> Option<Why> {
    if g.source != Source::Extra {
        return None;
    }
    if !g.held && !opens_any(g) {
        return Some(Why::OpensNothing);
    }
    let Some((map, h)) = g.target.as_ref().and_then(|t| t.chest().map(|h| (t.map(), h))) else {
        return None;
    };
    if !g.can_be_swapped {
        return Some(Why::GuardsFixed);
    }
    let cat: &Catalog = cat?;
    let o: &crate::enemy_rando::data::Opens = g.opens.as_ref()?;
    let loc: Option<&Loc> = match o.locations.as_slice() {
        [n] if o.exits.is_empty() && o.entries.is_empty() => cat.by_name(n).filter(|l| l.kind == "chest"),
        _ => None,
    };
    let Some(loc) = loc.filter(|l| l.refs.iter().any(|r| r.hash == h && r.files.iter().any(|f| map_of(f) == map))) else {
        return Some(Why::NotItsId);
    };
    if loc.refs.len() > 1 {
        return Some(Why::MoreThanOneId);
    }
    let me: Age = age_of(map, Some(loc));
    for other in d.gates.values().filter(|x| x.id != g.id) {
        let twin: Option<(&str, u64)> = other.target.as_ref().and_then(|t| t.chest().map(|c| (t.map(), c)));
        let same_age_twin: bool = twin.is_some_and(|(m, c)| c == h && age_of(m, Some(loc)) == me);
        let other_age_twin: bool = twin.is_some_and(|(m, c)| c == h && age_of(m, Some(loc)) != me);
        let names: bool = other.opens.as_ref().is_some_and(|x| x.locations.contains(&loc.name));
        if same_age_twin || (names && !other_age_twin) {
            return Some(Why::Taken);
        }
    }
    let ages: Vec<Age> = loc.refs.iter().flat_map(|r| r.files.iter()).map(|f| age_of(map_of(f), Some(loc))).filter(|a| *a != Age::Both).collect();
    let have: Vec<Age> = d.gates.values().filter_map(|x| x.target.as_ref()).filter(|t| t.chest() == Some(h)).map(|t| age_of(t.map(), Some(loc))).collect();
    if ages.iter().any(|a| *a != me) && ages.iter().any(|a| !have.contains(a)) {
        return Some(Why::OneAgeOnly);
    }
    let l: &Lock = g.can_have.iter().find(|l| l.kind == Kind::Enemies)?;
    if l.zone.is_none() {
        return Some(Why::NoZone);
    }
    let guards: Vec<(String, Option<i64>)> = guard_kinds(d, g, l);
    if guards.is_empty() {
        return Some(Why::NoGuard);
    }
    for (k, _) in &guards {
        let Some(kind) = d.kind(k).filter(|x| x.can_kill.is_some()) else {
            return Some(Why::NoKillRule);
        };
        if !beats(kind, me) {
            return Some(Why::NothingBeatsIt);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub map: String,
    pub gyaml: String,
    pub room: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub at: Map<u64, Vec<Seen>>,
    pub named: Set<u64>,
    pub hideable: Set<String>,
}

fn room_of(a: &Node) -> Option<i64> {
    match a.get("Dynamic")?.get(ROOM)? {
        Node::I32(x) => Some(i64::from(*x)),
        Node::U32(x) => Some(i64::from(*x)),
        Node::I64(x) => Some(*x),
        _ => None,
    }
}

impl Facts {
    pub fn read(rf: &mut Romfs, cat: &Catalog) -> Res<Facts> {
        let files: Vec<String> = rf.list("Banc")?.into_iter().filter(|x| x.ends_with(".bcett.byml.zs")).collect();
        Facts::read_files(rf, cat, &files)
    }

    pub fn read_files(rf: &mut Romfs, cat: &Catalog, files: &[String]) -> Res<Facts> {
        let want: Set<u64> = cat.of_kind("chest").flat_map(|l| l.refs.iter().map(|r| r.hash)).collect();
        let mut f: Facts = Facts::default();
        for file in files {
            let y: Byml = rf.read_byml(file)?;
            for a in y.root.get("Actors").and_then(|x| x.as_arr()).unwrap_or(&[]) {
                let Some(h) = hash_of(a).filter(|h| want.contains(h)) else {
                    continue;
                };
                let g: &str = a.get("Gyaml").and_then(|x| x.as_str()).unwrap_or("");
                f.at.entry(h).or_default().push(Seen { map: map_of(file).to_string(), gyaml: g.to_string(), room: room_of(a) });
            }
            for grp in y.root.get("AiGroups").and_then(|x| x.as_arr()).unwrap_or(&[]) {
                for r in grp.get("References").and_then(|x| x.as_arr()).unwrap_or(&[]) {
                    if let Some(Node::U64(h)) = r.get("Reference") {
                        if want.contains(h) {
                            f.named.insert(*h);
                        }
                    }
                }
            }
        }
        let kinds: Set<String> = f.at.values().flatten().map(|s| s.gyaml.clone()).filter(|g| g.starts_with(CHEST) && !g.ends_with(NO_BAKE)).collect();
        for g in kinds {
            if rf.has(&format!("Pack/Actor/{g}{NO_BAKE}.pack.zs"))? {
                f.hideable.insert(g);
            }
        }
        Ok(f)
    }
}

pub fn chest_why(f: &Facts, loc: &Loc) -> Option<Why> {
    let seen: Vec<&Seen> = loc.refs.iter().flat_map(|r| f.at.get(&r.hash).into_iter().flatten()).filter(|s| s.gyaml.starts_with(CHEST)).collect();
    if seen.is_empty() {
        return Some(Why::NotAChest);
    }
    if seen.iter().any(|s| s.gyaml.contains(GLASS)) || loc.name.contains(INVISIBLE) {
        return Some(Why::Invisible);
    }
    if seen.iter().any(|s| s.gyaml.ends_with(NO_BAKE)) {
        return Some(Why::HiddenByTheGame);
    }
    if loc.refs.iter().any(|r| f.named.contains(&r.hash)) {
        return Some(Why::NamedInARoomGraph);
    }
    if loc.refs.len() > 1 {
        return Some(Why::MoreThanOneId);
    }
    if seen.iter().any(|s| !f.hideable.contains(&s.gyaml)) {
        return Some(Why::NoHiddenVersion);
    }
    None
}

pub fn game(d: &Data, cat: &Catalog, f: &Facts, g: &Gate) -> Option<Why> {
    let (map, h): (&str, u64) = g.target.as_ref().and_then(|t| t.chest().map(|h| (t.map(), h)))?;
    let loc: &Loc = g.opens.as_ref().and_then(|o| o.locations.first()).and_then(|n| cat.by_name(n))?;
    if let Some(y) = chest_why(f, loc) {
        return Some(y);
    }
    let room: Option<i64> = f.at.get(&h).into_iter().flatten().find(|s| s.map == map).and_then(|s| s.room);
    let l: &Lock = g.can_have.iter().find(|l| l.kind == Kind::Enemies)?;
    if room.is_some() && guard_kinds(d, g, l).iter().any(|(_, r)| *r != room) {
        return Some(Why::OtherRoom);
    }
    None
}

pub fn pick<'a>(d: &'a Data, g: &'a Gate) -> Option<&'a Lock> {
    let at: Option<&String> = g.opens.as_ref().and_then(|o| o.locations.first());
    let peers: Vec<&Gate> = match at {
        Some(n) if g.target.as_ref().is_some_and(|t| t.chest().is_some()) => d.gates.values().filter(|x| x.opens.as_ref().is_some_and(|o| o.locations.contains(n))).collect(),
        _ => vec![g],
    };
    let k: Kind = KINDS.iter().map(|(_, k)| *k).find(|k| peers.iter().all(|p| p.can_have.iter().any(|l| l.kind == *k)))?;
    g.can_have.iter().find(|l| l.kind == k)
}

pub fn rule(d: &Data, g: &Gate, l: &Lock, by: &Map<&str, &str>) -> Res<Set<String>> {
    match l.kind {
        Kind::Enemies => crate::slice::enemy_rules::kills(d, g, by),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::plan::Pick as Pk;
    use crate::json::{self as js, Json as J};
    use crate::slice::enemy_rules::Term;

    const FIXTURES: &str = include_str!("../../../../data/schemas/gates.refusals.json");

    fn cat() -> Catalog {
        Catalog::parse(crate::slice::data::CATALOG_JSON).unwrap()
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn reason_of(e: &str) -> String {
        e.split("refused ").nth(1).and_then(|r| r.split(' ').next()).unwrap_or(e).to_string()
    }

    fn put_all(o: &mut J, set: Option<&J>) {
        for (k, v) in set.and_then(J::as_obj).unwrap_or(&[]) {
            o.put(k, v.clone());
        }
    }

    pub(crate) fn expand(c: &J) -> (J, J) {
        let Some(base) = c.get("base").and_then(J::as_str) else {
            return (c.get("gates").unwrap().clone(), c.get("placements").unwrap().clone());
        };
        let b: J = cases().into_iter().find(|x| x.get("case").and_then(J::as_str) == Some(base)).unwrap();
        let (mut gates, mut places): (J, J) = expand(&b);
        let id: String = named(c, "id");
        let J::Obj(gs) = &mut gates else { panic!("gates is not an object") };
        if let Some(r) = c.get("remove").and_then(J::as_str) {
            gs.retain(|(k, _)| k != r);
        }
        let subject: &mut J = &mut gs.iter_mut().find(|(k, _)| *k == id).unwrap().1;
        if let (Some(drop), J::Obj(m)) = (c.get("drop").and_then(J::as_arr), &mut *subject) {
            m.retain(|(k, _)| !drop.iter().any(|d| d.as_str() == Some(k.as_str())));
        }
        put_all(subject, c.get("set"));
        let copy: J = subject.clone();
        if let Some(n) = c.get("copy_as").and_then(J::as_str) {
            gs.push((n.to_string(), copy));
        }
        for (k, v) in c.get("set_other").and_then(J::as_obj).unwrap_or(&[]) {
            put_all(&mut gs.iter_mut().find(|(g, _)| g == k).unwrap().1, Some(v));
        }
        if let J::Arr(ps) = &mut places {
            for p in ps.iter_mut() {
                put_all(p, c.get("set_placement"));
            }
        }
        (gates, places)
    }

    fn case_data(c: &J) -> Res<Data> {
        let (gates, places): (J, J) = expand(c);
        Data::parse(crate::enemy_rando::data::KINDS, &places.to_string(), &gates.to_string())
    }

    pub(crate) fn cases() -> Vec<J> {
        js::parse(FIXTURES).unwrap().get("cases").and_then(|x| x.as_arr()).unwrap().to_vec()
    }

    fn named(c: &J, k: &str) -> String {
        c.get(k).and_then(|x| x.as_str()).unwrap().to_string()
    }

    #[test]
    fn feat_every_refusal_has_a_fixture_and_the_loader_gives_its_reason() {
        let mut met: Set<String> = Set::new();
        let mut wrong: Vec<String> = Vec::new();
        let mut facts: Option<Facts> = None;
        let cat: Catalog = cat();
        for c in cases() {
            let (name, id, want): (String, String, String) = (named(&c, "case"), named(&c, "id"), named(&c, "expect"));
            let got: String = match case_data(&c) {
                Err(e) => reason_of(&e.to_string()),
                Ok(d) => {
                    let g: &Gate = d.gate(&id).unwrap();
                    let needs_game: bool = c.get("game").and_then(J::as_bool).unwrap_or(false);
                    match (needs_game, dump()) {
                        (true, None) => {
                            eprintln!("skipped {name}: set OOTRR_ROMFS");
                            continue;
                        }
                        (true, Some(root)) => {
                            if facts.is_none() {
                                facts = Some(Facts::read(&mut Romfs::open(&root).unwrap(), &cat).unwrap());
                            }
                            game(&d, &cat, facts.as_ref().unwrap(), g).map_or("ok".to_string(), |y| code(y).to_string())
                        }
                        (false, _) => "ok".to_string(),
                    }
                }
            };
            println!("FIXTURE {name}: {got}");
            if got != want {
                wrong.push(format!("{name}: got {got}, want {want}"));
            }
            met.insert(want);
        }
        assert!(wrong.is_empty(), "fixtures that give another reason: {wrong:#?}");
        let missing: Vec<&str> = WHYS.iter().map(|w| w.1).filter(|c| !met.contains(*c)).collect();
        assert!(dump().is_none() || missing.is_empty(), "no fixture for {missing:?}");
        assert!(met.contains("ok"));
    }

    #[test]
    fn feat_fifty_one_of_the_196_chests_can_take_a_gate_the_live_ones_are_taken_and_the_three_named_ones_are_refused() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let cat: Catalog = cat();
        let f: Facts = Facts::read(&mut Romfs::open(&root).unwrap(), &cat).unwrap();
        let d: &Data = crate::enemy_rando::data::data().unwrap();
        let mut by: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        let mut why_of: Map<String, &str> = Map::new();
        let locs: Vec<&Loc> = cat.of_kind("chest").collect();
        for l in &locs {
            let taken: bool = d.gates.values().any(|g| g.opens.as_ref().is_some_and(|o| o.locations.contains(&l.name)));
            let y: Option<Why> = chest_why(&f, l).or(if taken { Some(Why::Taken) } else { None });
            let c: &str = y.map_or("ok", code);
            *by.entry(c).or_default() += 1;
            why_of.insert(l.name.clone(), c);
        }
        println!("CHESTS {} by reason: {by:?}", locs.len());
        assert_eq!(locs.len(), 196);
        assert_eq!((by.get("ok"), by.get("taken")), (Some(&52), Some(&2)));
        assert_eq!((why_of["HF South Poe Chest"], why_of["ZR Open Grotto Chest"]), ("taken", "ok"));
        assert_eq!(why_of["HF Paradox Chest"], "no_hidden_version");
        assert_eq!(why_of["Kak Windmill Roof Chest"], "more_than_one_id");
        assert_eq!(why_of["LW Bridge Bean Chest Above Scrub"], "more_than_one_id");
    }

    fn both_ages() -> Data {
        case_data(&cases().into_iter().find(|c| named(c, "case") == "ok both ages").unwrap()).unwrap()
    }

    fn picked<'a>(g: &'a Gate, k: &'a str) -> Map<&'a str, &'a str> {
        g.watches.iter().map(|w| (w.placement.as_str(), k)).collect()
    }

    #[test]
    fn feat_a_lock_asks_for_what_kills_its_picked_guards() {
        let d: &Data = crate::enemy_rando::data::data().unwrap();
        let g: &Gate = d.gate("extra/gate_20").unwrap();
        let l: &Lock = pick(d, g).unwrap();
        let armos: Set<String> = rule(d, g, l, &picked(g, "Enemy_Amos")).unwrap();
        println!("RULE gate 15 with an Armos: {armos:?}");
        assert_eq!(armos, Set::from(["can_kill_armos".to_string()]));
        assert!(rule(d, g, l, &Map::new()).unwrap().is_empty(), "no pick asks nothing");
        let mut fixed: Gate = g.clone();
        fixed.can_be_swapped = false;
        assert!(rule(d, &fixed, l, &picked(g, "Enemy_Amos")).unwrap().is_empty(), "fixed guards ask nothing");
    }

    #[test]
    fn feat_both_ages_of_one_chest_get_the_same_kind_of_lock_or_none() {
        let mut both: Data = both_ages();
        let ks: Vec<Kind> = both.gates.values().map(|g| pick(&both, g).unwrap().kind).collect();
        assert_eq!(ks, [Kind::Enemies, Kind::Enemies]);
        both.gates.get_mut("extra/gate_42").unwrap().can_have.clear();
        assert_eq!(pick(&both, both.gate("extra/gate_41").unwrap()), None, "the adult's record offers no enemies lock, so the child's gets none either");
    }

    #[test]
    fn feat_a_chest_gate_takes_its_age_from_its_map_and_the_two_ages_rules_join_with_or() {
        let mut both: Data = both_ages();
        for p in both.placements.iter_mut() {
            p.age = Age::Both;
        }
        let ages: Vec<Age> = ["extra/gate_41", "extra/gate_42"].iter().map(|id| crate::slice::enemy_rules::gate_age(&both, both.gate(id).unwrap())).collect();
        assert_eq!(ages, [Age::Child, Age::Adult]);
        let picks: Vec<Pk> = [("extra/gate/41/0", "Enemy_Amos"), ("extra/gate/42/0", "Enemy_Stalfos")].iter().map(|(id, k)| Pk { id: id.to_string(), map: "KokiriForest".to_string(), hash: 0, from: String::new(), to: k.to_string() }).collect();
        let ts: Vec<Term> = crate::slice::enemy_rules::terms_mode_for(&picks, None, &both, crate::enemy_souls::Mode::Off).unwrap();
        let mut files: Vec<crate::logic_json::Json> = vec![crate::logic_json::parse(r#"[{"region_name": "A", "locations": {"KF Kokiri Sword Chest": "True"}}]"#).unwrap()];
        crate::slice::enemy_rules::apply(&mut files, &ts).unwrap();
        let got: String = files[0].as_arr().and_then(|r| r[0].get("locations")).and_then(|x| x.get("KF Kokiri Sword Chest")).and_then(|x| x.as_str()).unwrap().to_string();
        println!("RULE KF Kokiri Sword Chest: {got}");
        assert_eq!(got, "(True) and ((is_child and ((can_kill_armos))) or (is_adult and ((can_kill_stalfos))))");
    }

    #[test]
    fn feat_one_map_age_for_every_map_with_a_gate_or_a_chest() {
        let d: &Data = crate::enemy_rando::data::data().unwrap();
        let gated: Set<String> = d.gates.values().filter_map(|g| g.target.as_ref()).map(|t| t.map().to_string()).collect();
        for m in &gated {
            let old: Age = if m.ends_with("_Child") { Age::Child } else if m.ends_with("_Adult") { Age::Adult } else { Age::Both };
            assert_eq!(map_age(m), old, "{m}: a wall gate's age changes");
        }
        let mut maps: Set<String> = gated.clone();
        for l in cat().of_kind("chest") {
            for f in l.refs.iter().flat_map(|r| r.files.iter()) {
                let m: &str = map_of(f);
                let ok: &[&str] = match map_age(m) {
                    Age::Child => &["child", "both"],
                    Age::Adult => &["adult", "both"],
                    Age::Both => &["child", "adult", "both"],
                };
                assert!(ok.contains(&l.age.as_str()), "{} is {} on {m}", l.name, l.age);
                maps.insert(m.to_string());
            }
        }
        let apart: Vec<&String> = maps.iter().filter(|m| map_age(m) != Age::Both && !m.ends_with("_Child") && !m.ends_with("_Adult")).collect();
        println!("MAPS {} with gates {}, aged by a name inside: {apart:?}", maps.len(), gated.len());
        assert_eq!(map_age("KakarikoVillage_Adult_Alternative"), Age::Adult);
    }

    #[test]
    fn feat_a_guard_beaten_only_by_a_pair_counts_when_one_age_holds_both_weapons() {
        let d: &Data = crate::enemy_rando::data::data().unwrap();
        let dancer: &Ek = &d.kinds["Enemy_C_FlareDancer"];
        let octo: &Ek = &d.kinds["Enemy_C_BigOcto"];
        assert!(beats(dancer, Age::Adult) && beats(dancer, Age::Child) && beats(dancer, Age::Both));
        assert!(beats(octo, Age::Adult) && beats(octo, Age::Child) && beats(octo, Age::Both));
        let mut split: Ek = dancer.clone();
        split.dies_by_combo = vec![["slingshot", "hammer"]];
        assert!(!beats(&split, Age::Both), "a slingshot and a hammer are never in one age's hands");
        let mut child_only: Ek = split.clone();
        child_only.dies_by_combo = vec![["boomerang", "sword"]];
        assert!(beats(&child_only, Age::Child) && !beats(&child_only, Age::Adult));
    }
}
