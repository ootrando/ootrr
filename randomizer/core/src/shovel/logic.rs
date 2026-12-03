use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::sync::OnceLock;

use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::shovel::{ITEM, SETTING};

pub const GROTTOS: &str = include_str!("../../../../data/logic/World/Overworld/Grottos.json");
pub const ON: &str = "true";
pub const OPENERS: [&str; 2] = ["can_open_bomb_grotto", "can_open_storm_grotto"];

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == SETTING && *v == ON)
}

pub fn regions() -> Res<Vec<String>> {
    let j: Json = crate::logic_json::parse(GROTTOS)?;
    let list: &[Json] = j.as_arr().ok_or(E::Format("shovel logic: the grotto file is not a list"))?;
    list.iter()
        .map(|r| r.get("region_name").and_then(|n| n.as_str()).map(str::to_string).ok_or(E::Format("shovel logic: a grotto region has no name")))
        .collect()
}

pub fn opened(rule: &str) -> bool {
    OPENERS.iter().any(|o| rule.contains(o))
}

pub fn inside() -> Res<BS<String>> {
    let names: BS<String> = regions()?.into_iter().collect();
    let mut out: BS<String> = BS::new();
    for t in crate::slice::world_files::all() {
        let j: Json = crate::logic_json::parse(t)?;
        for reg in j.as_arr().unwrap_or(&[]) {
            if reg.get("region_name").and_then(|r| r.as_str()).is_some_and(|r| names.contains(r)) {
                continue;
            }
            let Some(Json::Obj(locs)) = reg.get("locations") else {
                continue;
            };
            out.extend(locs.iter().filter(|(_, r)| r.as_str().is_some_and(opened)).map(|(l, _)| l.clone()));
        }
    }
    Ok(out)
}

pub type Sets = (BS<String>, BS<String>);

static SETS: OnceLock<Result<Sets, String>> = OnceLock::new();

pub fn sets() -> Res<&'static Sets> {
    SETS.get_or_init(|| regions().and_then(|r| Ok((r.into_iter().collect(), inside()?))).map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| E::Msg(e.clone()))
}

fn wrap(rule: &mut Json, what: &str) -> Res<()> {
    let Json::Str(s) = rule else {
        return Err(E::Msg(format!("shovel logic: the rule of {what} is not text")));
    };
    *s = format!("{ITEM} and ({s})");
    Ok(())
}

pub fn apply(files: &mut [Json]) -> Res<usize> {
    let names: Vec<String> = regions()?;
    let within: BS<String> = inside()?;
    let mut entered: BM<String, usize> = names.iter().map(|n| (n.clone(), 0)).collect();
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(list) = f else {
            continue;
        };
        for reg in list.iter_mut() {
            if reg.get("region_name").and_then(|r| r.as_str()).is_some_and(|r| entered.contains_key(r)) {
                continue;
            }
            let Json::Obj(fields) = reg else {
                continue;
            };
            for (k, v) in fields.iter_mut() {
                let Json::Obj(items) = v else {
                    continue;
                };
                match k.as_str() {
                    "exits" => {
                        for (to, rule) in items.iter_mut() {
                            if let Some(c) = entered.get_mut(to) {
                                wrap(rule, to)?;
                                *c += 1;
                                n += 1;
                            }
                        }
                    }
                    "locations" => {
                        for (loc, rule) in items.iter_mut() {
                            if within.contains(loc) {
                                wrap(rule, loc)?;
                                n += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some((r, c)) = entered.iter().find(|(_, c)| **c != 1) {
        return Err(E::Msg(format!("shovel logic: the grotto {r} is entered by {c} exits instead of one")));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic_items::ItemId;
    use crate::logic_json::parse;
    use crate::search::{explore, Search};
    use crate::settings::{Settings, Value};
    use crate::shovel::ITEM;
    use crate::slice::data::Data;
    use crate::slice::fill::vanilla_place;
    use crate::slice::logic::{spec, world_with};
    use crate::slice::support::plan;
    use crate::spots::overrides::{apply_with, Over};
    use crate::world::{Placement, RegionId, World};
    use std::collections::{BTreeMap as BM, BTreeSet as BS};

    const HELPERS: [&str; 2] = ["can_open_bomb_grotto", "can_open_storm_grotto"];
    const ON: [(&str, &str); 1] = [("shuffle_shovel", "true")];
    const GRAVES: [&str; 4] = ["Graveyard Shield Grave", "Graveyard Heart Piece Grave", "Graveyard Royal Familys Tomb", "Graveyard Dampes Grave"];
    const INSIDE: [&str; 10] = [
        "HF Storms Grotto Near Kakariko Redead Chest",
        "Kak Hole Beehive 1",
        "Kak Hole Beehive 2",
        "Kak Hole Beehive 3",
        "Kak Hole Beehive 4",
        "Kak Hole Beehive 5",
        "Kak Hole Beehive 6",
        "Kak Hole Beehive 7",
        "SFM Wolfos Grotto Chest",
        "SFM Time Block Grotto Chest",
    ];

    type Key = (String, String, String);

    fn wrap(old: &str) -> String {
        format!("{ITEM} and ({old})")
    }

    fn grottos() -> Vec<String> {
        let j: Json = parse(GROTTOS).unwrap();
        j.as_arr().unwrap().iter().map(|r| r.get("region_name").unwrap().as_str().unwrap().to_string()).collect()
    }

    fn files() -> Vec<Json> {
        crate::slice::world_files::all().into_iter().map(|t| parse(t).unwrap()).collect()
    }

    fn rules(fs: &[Json]) -> BM<Key, String> {
        let mut out: BM<Key, String> = BM::new();
        for f in fs {
            for r in f.as_arr().unwrap() {
                let reg: String = r.get("region_name").unwrap().as_str().unwrap().to_string();
                for sec in ["locations", "events", "exits"] {
                    for (k, v) in r.get(sec).and_then(|x| x.as_obj()).unwrap_or(&[]) {
                        let t: String = v.as_str().map(|s| s.to_string()).unwrap_or_else(|| format!("{v:?}"));
                        out.insert((reg.clone(), sec.to_string(), k.clone()), t);
                    }
                }
            }
        }
        out
    }

    fn named(rule: &str) -> bool {
        HELPERS.iter().any(|h| rule.contains(h))
    }

    fn expect(before: &BM<Key, String>, g: &[String]) -> BM<Key, String> {
        let mut out: BM<Key, String> = BM::new();
        for ((reg, sec, k), v) in before {
            let gate: bool = sec == "exits" && g.contains(k);
            let inside: bool = sec == "locations" && !g.contains(reg) && named(v);
            let t: String = if gate || inside { wrap(v) } else { v.clone() };
            out.insert((reg.clone(), sec.clone(), k.clone()), t);
        }
        out
    }

    fn diff(a: &BM<Key, String>, b: &BM<Key, String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (k, v) in a {
            if b.get(k) != Some(v) {
                out.push(format!("{k:?}: want {v:?}, got {:?}", b.get(k)));
            }
        }
        for k in b.keys().filter(|k| !a.contains_key(*k)) {
            out.push(format!("{k:?}: unexpected"));
        }
        out
    }

    fn every_but(w: &World, skip: &str) -> Vec<ItemId> {
        let mut out: Vec<ItemId> = Vec::new();
        for (i, n) in w.items.names.iter().enumerate() {
            if w.items.adv[i] && n != skip {
                out.extend([i; 3]);
            }
        }
        out
    }

    fn reached(w: &World, s: &Search) -> BS<String> {
        (0..w.locs.len()).filter(|l| s.loc_access(*l)).map(|l| w.locs[l].name.clone()).collect()
    }

    fn exits_of<'a>(fs: &'a mut [Json], region: &str) -> &'a mut Vec<(String, Json)> {
        for f in fs.iter_mut() {
            let Json::Arr(rs) = f else { continue };
            for r in rs.iter_mut() {
                let hit: bool = r.get("region_name").and_then(|x| x.as_str()) == Some(region);
                let Json::Obj(fields) = r else { continue };
                if !hit {
                    continue;
                }
                if let Some((_, Json::Obj(ex))) = fields.iter_mut().find(|(k, _)| k == "exits") {
                    return ex;
                }
            }
        }
        panic!("no exits for {region}")
    }

    fn plan_of(on: bool) -> Vec<(&'static str, &'static str)> {
        let mut s: Settings = Settings::default();
        s.set("shuffle_chests", Value::s("all")).unwrap();
        s.set(crate::shovel::SETTING, Value::Bool(on)).unwrap();
        plan(&s).unwrap().logic()
    }

    #[test]
    fn wanted_is_true_only_for_the_shovel_setting_set_to_true() {
        assert!(wanted(&ON));
        assert!(wanted(&[("skull_rules", "strict"), ("shuffle_shovel", "true")]));
        assert!(!wanted(&[]));
        assert!(!wanted(&[("shuffle_shovel", "false")]));
        assert!(!wanted(&[("shuffle_shovel", "on")]));
        assert!(!wanted(&[("other", "true")]));
        assert!(wanted(&plan_of(true)));
        assert!(!wanted(&plan_of(false)));
    }

    #[test]
    fn the_ten_grotto_locations_outside_the_grotto_file_need_the_shovel_after_spec() {
        let d: Data = Data::load().unwrap();
        let g: Vec<String> = grottos();
        let off: BM<Key, String> = rules(&spec(&d, &[]).unwrap().regions);
        let on: BM<Key, String> = rules(&spec(&d, &ON).unwrap().regions);
        let mut inside: Vec<String> = off.iter().filter(|((reg, sec, _), v)| sec == "locations" && !g.contains(reg) && named(v)).map(|((_, _, k), _)| k.clone()).collect();
        inside.sort();
        let mut want: Vec<String> = INSIDE.iter().map(|s| s.to_string()).collect();
        want.sort();
        assert_eq!(inside, want);
        let bad: Vec<String> = diff(&expect(&off, &g), &on);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        let twice: String = format!("{ITEM} and ({ITEM} and");
        for ((_, _, k), v) in &on {
            assert!(!v.starts_with(&twice), "{k}: {v}");
        }
    }

    #[test]
    fn apply_wraps_the_34_grotto_exits_and_the_10_inside_locations_and_nothing_else() {
        let g: Vec<String> = grottos();
        assert_eq!(g.len(), 34);
        let mut fs: Vec<Json> = files();
        let before: BM<Key, String> = rules(&fs);
        let gates: Vec<(Key, String)> = before.iter().filter(|((_, sec, k), _)| sec == "exits" && g.contains(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        assert_eq!(gates.len(), 34);
        assert_eq!(gates.iter().filter(|(_, v)| v.trim() == "True").count(), 7);
        let n: usize = apply(&mut fs).unwrap();
        assert_eq!(n, 44);
        let after: BM<Key, String> = rules(&fs);
        let bad: Vec<String> = diff(&expect(&before, &g), &after);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        for (k, v) in &gates {
            assert_eq!(after.get(k), Some(&wrap(v)), "{k:?}");
        }
    }

    #[test]
    fn a_rule_override_on_a_grotto_location_keeps_the_shovel_wrap() {
        let mut fs: Vec<Json> = files();
        crate::spots::inject(&mut fs, &ON).unwrap();
        let ov: Vec<Over> = vec![
            Over { name: "Kak Hole Beehive 3".to_string(), region: None, rule: Some("can_break_hole_beehive".to_string()), reason: "test".to_string() },
            Over { name: "SFM Wolfos Grotto Chest".to_string(), region: None, rule: Some("can_open_storm_grotto and can_use(Kokiri_Sword)".to_string()), reason: "test".to_string() },
        ];
        assert_eq!(apply_with(&mut fs, &ov).unwrap(), 2);
        apply(&mut fs).unwrap();
        let r: BM<Key, String> = rules(&fs);
        let at = |reg: &str, name: &str| -> Option<String> { r.get(&(reg.to_string(), "locations".to_string(), name.to_string())).cloned() };
        assert_eq!(at("Kakariko Village", "Kak Hole Beehive 3"), Some(wrap("can_break_hole_beehive")));
        assert_eq!(at("SFM Entryway", "SFM Wolfos Grotto Chest"), Some(wrap("can_open_storm_grotto and can_use(Kokiri_Sword)")));
    }

    #[test]
    fn the_shovel_is_the_last_shipped_item_and_an_advancement_item() {
        let d: Data = Data::load().unwrap();
        let last: &crate::slice::data::Item = d.items.last().unwrap();
        assert_eq!(last.name, ITEM);
        assert_eq!(last.kind, "Item");
        assert!(last.adv);
        assert_eq!(d.items.iter().filter(|i| i.name == ITEM).count(), 1);
    }

    #[test]
    fn without_the_shovel_no_grotto_is_reachable_and_with_it_the_world_is_unchanged() {
        let d: Data = Data::load().unwrap();
        let off: World = world_with(&d, &[]).unwrap();
        let on: World = world_with(&d, &ON).unwrap();
        let shovel: ItemId = on.item(ITEM).unwrap();
        let p: Placement = vanilla_place(&on, &d).unwrap();
        let bare: Search = explore(&on, &p, &every_but(&on, ITEM));
        let mut lost: Vec<String> = Vec::new();
        for n in grottos() {
            let r: RegionId = on.region(&n).unwrap();
            if bare.region_reached(r, None) {
                lost.push(format!("region {n}"));
            }
            for l in &on.regions[r].locations {
                if bare.loc_access(*l) {
                    lost.push(on.locs[*l].name.clone());
                }
            }
        }
        for n in INSIDE {
            if bare.loc_access(on.loc(n).unwrap()) {
                lost.push(n.to_string());
            }
        }
        assert!(lost.is_empty(), "{lost:?}");
        let mut all: Vec<ItemId> = every_but(&on, ITEM);
        all.push(shovel);
        let full: Search = explore(&on, &p, &all);
        let base: Search = explore(&off, &vanilla_place(&off, &d).unwrap(), &every_but(&off, ITEM));
        assert_eq!(reached(&on, &full), reached(&off, &base));
        assert!(full.won());
    }

    #[test]
    fn the_graves_are_reached_without_the_shovel_as_before() {
        let d: Data = Data::load().unwrap();
        let off: World = world_with(&d, &[]).unwrap();
        let on: World = world_with(&d, &ON).unwrap();
        assert!(on.item(ITEM).is_some());
        let a: Search = explore(&on, &vanilla_place(&on, &d).unwrap(), &every_but(&on, ITEM));
        let b: Search = explore(&off, &vanilla_place(&off, &d).unwrap(), &every_but(&off, ITEM));
        for g in GRAVES {
            let ra: RegionId = on.region(g).unwrap();
            let rb: RegionId = off.region(g).unwrap();
            assert!(b.region_reached(rb, None), "{g}");
            assert!(a.region_reached(ra, None), "{g}");
            let la: BS<String> = on.regions[ra].locations.iter().filter(|l| a.loc_access(**l)).map(|l| on.locs[*l].name.clone()).collect();
            let lb: BS<String> = off.regions[rb].locations.iter().filter(|l| b.loc_access(**l)).map(|l| off.locs[*l].name.clone()).collect();
            assert_eq!(la, lb, "{g}");
            assert!(!lb.is_empty(), "{g}");
        }
    }

    #[test]
    fn with_the_setting_off_the_spec_is_the_same_as_without_the_pass() {
        let d: Data = Data::load().unwrap();
        let base: Vec<(&str, &str)> = plan_of(false);
        assert!(!wanted(&base));
        assert!(!base.iter().any(|(k, _)| *k == "shuffle_shovel"));
        let mut off: Vec<(&str, &str)> = base.clone();
        off.push(("shuffle_shovel", "false"));
        assert!(!wanted(&off));
        let on: Vec<(&str, &str)> = plan_of(true);
        let plain: Vec<Json> = spec(&d, &base).unwrap().regions;
        assert_eq!(spec(&d, &off).unwrap().regions, plain);
        assert_ne!(spec(&d, &on).unwrap().regions, plain);
        assert_eq!(spec(&d, &[("shuffle_shovel", "false")]).unwrap().regions, spec(&d, &[]).unwrap().regions);
        let names = |w: &World| -> Vec<String> { w.regions.iter().map(|r| r.name.clone()).collect() };
        let locs = |w: &World| -> Vec<String> { w.locs.iter().map(|l| format!("{} {:?}", l.name, l.rule.node)).collect() };
        let exits = |w: &World| -> Vec<String> { w.exits.iter().map(|x| format!("{} {:?}", x.name, x.rule.node)).collect() };
        for (x, y) in [(off.as_slice(), base.as_slice()), (&[("shuffle_shovel", "false")][..], &[][..])] {
            let a: World = world_with(&d, x).unwrap();
            let b: World = world_with(&d, y).unwrap();
            assert_eq!(names(&a), names(&b));
            assert_eq!(locs(&a), locs(&b));
            assert_eq!(exits(&a), exits(&b));
        }
        let c: World = world_with(&d, &on).unwrap();
        let b: World = world_with(&d, &base).unwrap();
        assert_ne!(exits(&c), exits(&b));
    }

    #[test]
    fn a_grotto_with_no_entering_exit_is_an_error_naming_it() {
        let mut fs: Vec<Json> = files();
        let ex: &mut Vec<(String, Json)> = exits_of(&mut fs, "Hyrule Field");
        let i: usize = ex.iter().position(|(k, _)| k == "HF Open Grotto").unwrap();
        ex.remove(i);
        let e: String = apply(&mut fs).unwrap_err().to_string();
        assert!(e.contains("HF Open Grotto"), "{e}");
    }

    #[test]
    fn a_grotto_with_two_entering_exits_is_an_error_naming_it() {
        let mut fs: Vec<Json> = files();
        let ex: &mut Vec<(String, Json)> = exits_of(&mut fs, "Kakariko Village");
        ex.push(("HF Open Grotto".to_string(), Json::Str("True".to_string())));
        let e: String = apply(&mut fs).unwrap_err().to_string();
        assert!(e.contains("HF Open Grotto"), "{e}");
    }

    fn mentions(rule: &str, name: &str) -> bool {
        let under: String = name.replace(' ', "_");
        let quoted: bool = ['\'', '"'].iter().any(|q| rule.contains(&format!("{q}{name}{q}")));
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let word: bool = rule.match_indices(under.as_str()).any(|(i, _)| edge(rule[..i].chars().last()) && edge(rule[i + under.len()..].chars().next()));
        quoted || word
    }

    #[test]
    fn outside_the_grotto_file_no_rule_names_a_grotto_region() {
        let g: Vec<String> = grottos();
        let mut hits: Vec<String> = Vec::new();
        for t in crate::slice::world_files::all().into_iter().filter(|t| *t != GROTTOS) {
            for ((reg, sec, k), v) in rules(&[parse(t).unwrap()]) {
                for n in g.iter().filter(|n| mentions(&v, n)) {
                    hits.push(format!("{reg} {sec} {k}: {n}"));
                }
            }
        }
        assert!(hits.is_empty(), "{hits:?}");
    }
}
