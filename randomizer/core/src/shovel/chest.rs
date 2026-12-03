use std::collections::BTreeSet as BS;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Cont, Entry, Flow, Kind as Ev, Val};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{action_slot, idx, push, set_bool, sound, DROP, HOLDER, SET};
use crate::dungeon_grant::{merge, OURS, ROOT_ENTRY};
use crate::dungeon_text::NAMES;
use crate::error::{Error as E, Res};
use crate::hints::languages;
use crate::msbt::{self, Msbt};
use crate::placement::hash_of;
use crate::progressive::{add_rows, Size, ANALYZED_TABLE, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::shovel::content::{put_texts, NAME};
use crate::shovel::{FLAG, ITEM};
use crate::slice::data::Data;
use crate::slice::edit::Edited;
use crate::staging::Out;

pub const ENTRY: &str = "Success_Shovel";
const SUBSTITUTE: &str = "Drop__DropActor_Substitute";
const GET_EVENT: &str = "GetEventName";

pub fn event_name(size: Size) -> String {
    let s: &str = match size {
        Size::Small => "Small",
        Size::Big => "Big",
    };
    format!("{OURS}Shovel_{s}")
}

pub fn placed(seed: &SeedFile) -> bool {
    seed.placements.values().any(|i| i == ITEM)
}

pub fn grants(d: &Data, seed: &SeedFile) -> Res<BS<u64>> {
    let mut out: BS<u64> = BS::new();
    for (loc, item) in &seed.placements {
        if item != ITEM {
            continue;
        }
        if !crate::slice::silver::chest_ok(d, loc) {
            return Err(E::Msg(format!("{ITEM} at {loc} is not in a chest this build can route, the Shovel can only be found in a chest")));
        }
        out.extend(d.cat.by_name(loc).ok_or_else(|| E::Msg(format!("{loc} is not in the catalog")))?.refs.iter().map(|r| r.hash));
    }
    Ok(out)
}

pub fn trap_hashes(d: &Data, seed: &SeedFile) -> Vec<u64> {
    seed.placements
        .iter()
        .filter(|(_, i)| *i == ITEM)
        .filter_map(|(l, _)| d.cat.by_name(l))
        .filter(|c| c.item == crate::slice::trap_chests::ACTOR)
        .flat_map(|c| c.refs.iter().map(|r| r.hash))
        .collect()
}

fn text<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn mark(y: &mut Byml, g: &BS<u64>, hit: &mut BS<u64>) -> Res<usize> {
    let traps: Vec<u64> = y
        .root
        .get("Actors")
        .and_then(|a| a.as_arr())
        .map(|l| l.iter().filter(|a| text(a, "Gyaml") == crate::slice::trap_chests::ACTOR).filter_map(hash_of).filter(|h| g.contains(h)).collect())
        .unwrap_or_default();
    for h in traps {
        crate::slice::trap_chests::open(y, h, crate::slice::silver::CONTENT)?;
    }
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return Ok(0);
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        let Some(h) = hash_of(a).filter(|h| g.contains(h)) else {
            continue;
        };
        let size: Size = Size::of_gyaml(text(a, "Gyaml"));
        let default: bool = crate::slice::banc::default_drop(h).is_some();
        let Some(dy) = a.get_mut("Dynamic").filter(|d| d.get(DROP).is_some() || default) else {
            continue;
        };
        dy.set(DROP, Node::Str(NAME.to_string()));
        if dy.get(SUBSTITUTE).is_some() {
            dy.set(SUBSTITUTE, Node::Str(NAME.to_string()));
        }
        dy.set(GET_EVENT, Node::Str(event_name(size)));
        hit.insert(h);
        n += 1;
    }
    Ok(n)
}

pub fn apply(file: &str, raw: &[u8], prev: Option<Edited>, g: &BS<u64>, hit: &mut BS<u64>) -> Res<Option<Edited>> {
    if g.is_empty() {
        return Ok(prev);
    }
    let mut y: Byml = match &prev {
        Some(e) => Byml::parse(&e.bytes)?,
        None => Byml::parse(raw)?,
    };
    if mark(&mut y, g, hit)? == 0 {
        return Ok(prev);
    }
    let bytes: Vec<u8> = y.write()?;
    Ok(Some(match prev {
        Some(mut e) => {
            e.bytes = bytes;
            e
        }
        None => Edited { file: file.to_string(), old_len: raw.len(), bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() },
    }))
}

pub fn all_found(g: &BS<u64>, hit: &BS<u64>) -> Res<()> {
    match g.iter().find(|h| !hit.contains(h)) {
        Some(h) => Err(E::Msg(format!("chest {h} that holds the Shovel was not found in the scenes, the game files differ"))),
        None => Ok(()),
    }
}

pub fn credit(f: &mut Flow) -> Res<()> {
    if f.entries.iter().any(|e| e.name == ENTRY) {
        return Ok(());
    }
    let pad: u16 = f.entries.iter().find(|e| e.name == ROOT_ENTRY).map(|e| e.pad).ok_or(E::Format("shovel: the chest flow has no Success_ entry"))?;
    let (a, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let give: u16 = idx(f.events.len())?;
    let c: Cont = Cont { items: vec![("ContentName".to_string(), Val::Str(NAME.to_string())), ("IsMiniGame".to_string(), Val::Bool(0))] };
    push(f, Ev::Sub { next: NONE, params: Some(c), flow: String::new(), entry: ROOT_ENTRY.to_string() })?;
    let flag: u16 = push(f, Ev::Action { next: give, actor: a, act: set, params: Some(set_bool(FLAG.to_string())) })?;
    f.entries.push(Entry { name: ENTRY.to_string(), subs: vec![give], vars: Vec::new(), main: flag, pad });
    Ok(())
}

fn flow_file(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("shovel: the flow file has no flow"))?;
    credit(f)?;
    if let Some(m) = sound(f).first() {
        return Err(E::Msg(format!("shovel: the chest flow is broken after the new entry, {m}")));
    }
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(E::Format("shovel: the written flow does not parse back to the edited model"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, on: bool) -> Res<()> {
    if !on {
        return Ok(());
    }
    for path in [BIG_FLOW, SMALL_FLOW] {
        merge(rf, outs, path, flow_file)?;
    }
    for table in [SETTING_TABLE, ANALYZED_TABLE] {
        let analyzed: bool = table == ANALYZED_TABLE;
        merge(rf, outs, table, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            for size in [Size::Small, Size::Big] {
                let rows: Vec<(String, Option<String>)> = vec![(event_name(size), if analyzed { None } else { Some(ENTRY.to_string()) })];
                add_rows(&mut y, size.template(), &rows)?;
            }
            y.write()
        })?;
    }
    Ok(())
}

pub fn text_file(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &sarc::Entry = sarc::get(&es, NAMES).ok_or_else(|| E::Msg(format!("the language archive has no {NAMES}")))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    put_texts(&mut m)?;
    sarc::set(&mut es, NAMES, m.write()?);
    sarc::write(&es)
}

pub fn stage_text(rf: &mut Romfs, more: &mut Vec<Out>, on: bool) -> Res<()> {
    if !on {
        return Ok(());
    }
    for l in languages(rf)? {
        merge(rf, more, &l, text_file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as BM, HashMap as HM};
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfevfl::flow::NONE;
    use crate::bfevfl::{Actor, Bf, Cont, Entry, Event, Kind as Ev, Val};
    use crate::byml::{Byml, Node};
    use crate::dungeon_credit::{sound, DROP, HOLDER, SET};
    use crate::dungeon_grant::ROOT_ENTRY;
    use crate::placement::hash_of;
    use crate::progressive::{ANALYZED_TABLE, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
    use crate::settings::{Settings, Value};
    use crate::shovel::content::{NAME, TEXT};
    use crate::shovel::{FLAG, ITEM, SETTING};
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    const SUB: &str = "Drop__DropActor_Substitute";

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn with(on: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(on)).unwrap();
        s
    }

    fn shovel_loc(f: &SeedFile) -> String {
        let at: Vec<String> = f.placements.iter().filter(|(_, i)| i.as_str() == ITEM).map(|(l, _)| l.clone()).collect();
        assert_eq!(at.len(), 1, "{at:?}");
        at[0].clone()
    }

    fn text<'a>(n: &'a Node, k: &str) -> &'a str {
        n.get(k).and_then(|v| v.as_str()).unwrap_or("")
    }

    fn actor(y: &Byml, h: u64) -> Node {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().find(|a| hash_of(a) == Some(h)).cloned().unwrap()
    }

    fn base() -> Flow {
        let a = |n: &str, acts: &[&str]| Actor {
            name: n.to_string(),
            sub: String::new(),
            arg: String::new(),
            actions: acts.iter().map(|s| s.to_string()).collect(),
            queries: Vec::new(),
            params: None,
            ep: 0xFFFF,
            cut: 1,
        };
        Flow {
            name: "Dm_SY_Treasurebox".to_string(),
            actors: vec![a("GameSystemActor", &["EventWait"])],
            events: vec![Event { name: "Event0".to_string(), kind: Ev::Action { next: NONE, actor: 0, act: 0, params: None } }],
            entries: vec![Entry { name: ROOT_ENTRY.to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 3 }],
        }
    }

    fn param(c: &Option<Cont>, k: &str) -> Option<Val> {
        c.as_ref().and_then(|c| c.get(k)).cloned()
    }

    fn walk(f: &Flow) -> (Vec<String>, Vec<String>) {
        let e: &Entry = f.entries.iter().find(|e| e.name == ENTRY).unwrap_or_else(|| panic!("no {ENTRY} entry"));
        let mut i: u16 = e.main;
        let mut set: Vec<String> = Vec::new();
        let mut order: Vec<String> = Vec::new();
        let mut steps: usize = 0;
        while i != NONE {
            steps += 1;
            assert!(steps < 50, "the entry loops");
            match &f.events[i as usize].kind {
                Ev::Action { next, actor, act, params } => {
                    let a: &Actor = &f.actors[*actor as usize];
                    assert_eq!(a.name, HOLDER, "only flag writes before the get");
                    assert_eq!(a.actions[*act as usize], SET);
                    assert_eq!(param(params, "Value"), Some(Val::Bool(1)));
                    let Some(Val::Str(n)) = param(params, "GameDataName") else { panic!("no GameDataName") };
                    set.push(n.clone());
                    order.push(format!("set {n}"));
                    i = *next;
                }
                Ev::Sub { next, params, flow, entry } => {
                    assert!(flow.is_empty());
                    assert_eq!(entry, ROOT_ENTRY);
                    assert_eq!(param(params, "ContentName"), Some(Val::Str(NAME.to_string())));
                    assert_eq!(*next, NONE, "the entry ends on the game's own Success_ call");
                    order.push("get".to_string());
                    i = *next;
                }
                k => panic!("unexpected event {k:?}"),
            }
        }
        (set, order)
    }

    #[test]
    fn event_names_are_ootrr_shovel_small_and_big() {
        assert_eq!(event_name(Size::Small), "OOTRR_Shovel_Small");
        assert_eq!(event_name(Size::Big), "OOTRR_Shovel_Big");
    }

    #[test]
    fn grants_hold_the_catalog_refs_of_the_chest_that_holds_the_shovel() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(true), "shovel grants", &GenOpts::default()).unwrap();
        let loc: String = shovel_loc(&g.seed_file);
        let want: BS<u64> = d.cat.by_name(&loc).unwrap().refs.iter().map(|r| r.hash).collect();
        assert!(!want.is_empty(), "{loc}");
        assert_eq!(grants(&d, &g.seed_file).unwrap(), want, "{loc}");
    }

    #[test]
    fn grants_refuse_the_shovel_at_a_spot_that_is_not_a_routable_chest() {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(true), "shovel grants", &GenOpts::default()).unwrap();
        let loc: String = shovel_loc(&g.seed_file);
        let bad: &str = "Song from Impa";
        assert!(!crate::slice::silver::chest_ok(&d, bad));
        let mut f: SeedFile = g.seed_file.clone();
        let held: String = f.placements.get(bad).cloned().unwrap_or_else(|| "Rupees (5)".to_string());
        f.placements.insert(loc.clone(), held);
        f.placements.insert(bad.to_string(), ITEM.to_string());
        let e: String = grants(&d, &f).unwrap_err().to_string();
        assert!(e.contains(bad), "{e}");
    }

    #[test]
    fn grants_are_empty_without_the_shovel() {
        let d: Data = Data::load().unwrap();
        for s in [Settings::default(), with(false)] {
            let g: Generated = generate_data(&d, &s, "shovel grants off", &GenOpts::default()).unwrap();
            assert!(grants(&d, &g.seed_file).unwrap().is_empty());
        }
    }

    #[test]
    fn all_found_fails_when_a_granted_chest_was_not_found() {
        let g: BS<u64> = BS::from([7, 9]);
        assert!(all_found(&g, &BS::from([7])).is_err());
        assert!(all_found(&g, &BS::new()).is_err());
        all_found(&g, &BS::from([7, 9])).unwrap();
        all_found(&BS::new(), &BS::new()).unwrap();
    }

    fn routed(rf: &mut Romfs, h: u64, file: &str) -> Node {
        let raw: Vec<u8> = rf.read_zs(file).unwrap();
        let g: BS<u64> = BS::from([h]);
        let mut hit: BS<u64> = BS::new();
        let e: Edited = apply(file, &raw, None, &g, &mut hit).unwrap().unwrap_or_else(|| panic!("{h} in {file} was not edited"));
        assert_eq!(e.file, file);
        assert_eq!(e.old_len, raw.len());
        assert_eq!(hit, g, "{h} in {file}");
        all_found(&g, &hit).unwrap();
        let a: Node = actor(&Byml::parse(&e.bytes).unwrap(), h);
        let dy: &Node = a.get("Dynamic").unwrap();
        assert_eq!(text(dy, DROP), NAME, "{h} in {file}");
        assert_eq!(text(dy, "GetEventName"), event_name(Size::of_gyaml(text(&a, "Gyaml"))), "{h} in {file}");
        a
    }

    #[test]
    fn apply_routes_a_plain_chest_to_the_shovel_content_and_event() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut n: usize = 0;
        for name in ["KF Midos Top Left Chest", "Deku Tree Map Chest"] {
            for x in &d.cat.by_name(name).unwrap().refs {
                for f in &x.files {
                    routed(&mut rf, x.hash, f);
                    n += 1;
                }
            }
        }
        assert!(n >= 2);
    }

    #[test]
    fn apply_turns_a_trap_chest_into_a_plain_shovel_chest() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut n: usize = 0;
        for name in crate::slice::trap_chests::NAMES {
            let c: &crate::catalog::Loc = d.cat.by_name(name).unwrap();
            assert_eq!(c.item, crate::slice::trap_chests::ACTOR, "{name}");
            for x in &c.refs {
                for f in &x.files {
                    let a: Node = routed(&mut rf, x.hash, f);
                    assert_eq!(text(&a, "Gyaml"), crate::slice::trap_chests::CHEST, "{name}");
                    n += 1;
                }
            }
        }
        assert!(n >= crate::slice::trap_chests::NAMES.len());
    }

    #[test]
    fn apply_also_routes_the_substitute_content_of_a_chest_that_has_one() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut by_file: BM<String, BS<u64>> = BM::new();
        for l in d.cat.locs.iter().filter(|l| l.kind == "chest") {
            for x in &l.refs {
                for f in &x.files {
                    by_file.entry(f.clone()).or_default().insert(x.hash);
                }
            }
        }
        let mut n: usize = 0;
        for (f, hs) in &by_file {
            let y: Byml = Byml::parse(&rf.read_zs(f).unwrap()).unwrap();
            let none: Vec<Node> = Vec::new();
            let subs: Vec<u64> = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&none).iter().filter(|a| a.get("Dynamic").is_some_and(|d| d.get(SUB).is_some())).filter_map(hash_of).filter(|h| hs.contains(h)).collect();
            for h in subs {
                let a: Node = routed(&mut rf, h, f);
                assert_eq!(text(a.get("Dynamic").unwrap(), SUB), NAME, "{h} in {f}");
                n += 1;
            }
        }
        assert!(n > 0, "no chest with a substitute content was found");
    }

    #[test]
    fn apply_with_no_grant_leaves_the_file_alone() {
        let Some(r) = root() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let x: &crate::catalog::Ref = &d.cat.by_name("KF Midos Top Left Chest").unwrap().refs[0];
        let raw: Vec<u8> = rf.read_zs(&x.files[0]).unwrap();
        let mut hit: BS<u64> = BS::new();
        assert!(apply(&x.files[0], &raw, None, &BS::new(), &mut hit).unwrap().is_none());
        assert!(hit.is_empty());
    }

    #[test]
    fn credit_adds_one_entry_that_sets_the_flag_then_gives_the_shovel() {
        let mut f: Flow = base();
        credit(&mut f).unwrap();
        assert!(sound(&f).is_empty(), "{:?}", sound(&f));
        assert_eq!(f.entries.iter().filter(|e| e.name == ENTRY).count(), 1);
        let e: &Entry = f.entries.iter().find(|e| e.name == ENTRY).unwrap();
        assert_eq!(e.pad, 3);
        let (set, order): (Vec<String>, Vec<String>) = walk(&f);
        assert_eq!(set, vec![FLAG.to_string()]);
        assert_eq!(order, vec![format!("set {FLAG}"), "get".to_string()]);
        let once: Flow = f.clone();
        credit(&mut f).unwrap();
        assert_eq!(f, once);
    }

    #[test]
    fn credit_on_the_game_chest_flows_is_sound_and_writes_back_the_same_model() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        for path in [BIG_FLOW, SMALL_FLOW] {
            let mut b: Bf = Bf::parse(&rf.read_zs(path).unwrap()).unwrap();
            let before: usize = b.flows[0].entries.len();
            credit(&mut b.flows[0]).unwrap();
            credit(&mut b.flows[0]).unwrap();
            let f: &Flow = &b.flows[0];
            assert_eq!(f.entries.len(), before + 1, "{path}");
            assert!(sound(f).is_empty(), "{path} {:?}", sound(f));
            let (set, order): (Vec<String>, Vec<String>) = walk(f);
            assert_eq!(set, vec![FLAG.to_string()], "{path}");
            assert_eq!(order.last().map(|s| s.as_str()), Some("get"), "{path}");
            let out: Vec<u8> = b.write().unwrap();
            assert_eq!(Bf::parse(&out).unwrap(), b, "{path}");
        }
    }

    fn rows_of(rf: &mut Romfs, outs: &[Out], path: &str) -> Vec<Node> {
        let o: &Out = outs.iter().find(|o| o.path == path).unwrap_or_else(|| panic!("{path} not staged"));
        let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        y.root.as_arr().unwrap().to_vec()
    }

    #[test]
    fn stage_on_adds_the_entry_to_both_chest_flows_and_rows_for_both_sizes() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, &mut outs, true).unwrap();
        let paths: BS<String> = outs.iter().map(|o| o.path.clone()).collect();
        assert_eq!(paths, [BIG_FLOW, SMALL_FLOW, SETTING_TABLE, ANALYZED_TABLE].iter().map(|s| s.to_string()).collect::<BS<String>>());
        for path in [BIG_FLOW, SMALL_FLOW] {
            let o: &Out = outs.iter().find(|o| o.path == path).unwrap();
            let b: Bf = Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            assert!(b.flows[0].entries.iter().any(|e| e.name == ENTRY), "{path}");
            assert!(sound(&b.flows[0]).is_empty(), "{path}");
        }
        let set: Vec<Node> = rows_of(&mut rf, &outs, SETTING_TABLE);
        let seen: Vec<Node> = rows_of(&mut rf, &outs, ANALYZED_TABLE);
        for size in [Size::Small, Size::Big] {
            let n: String = event_name(size);
            let row: Vec<&Node> = set.iter().filter(|x| text(x, "__RowId") == n).collect();
            assert_eq!(row.len(), 1, "{n} in {SETTING_TABLE}");
            assert_eq!(text(row[0], "EntryPointName"), ENTRY, "{n}");
            assert_eq!(seen.iter().filter(|x| text(x, "__RowId") == n).count(), 1, "{n} in {ANALYZED_TABLE}");
        }
    }

    #[test]
    fn stage_and_stage_text_off_stage_nothing() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, &mut outs, false).unwrap();
        stage_text(&mut rf, &mut outs, false).unwrap();
        assert!(outs.is_empty(), "{:?}", outs.iter().map(|o| o.path.clone()).collect::<Vec<String>>());
    }

    #[test]
    fn stage_text_on_puts_the_shovel_lines_in_every_language() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut more: Vec<Out> = Vec::new();
        stage_text(&mut rf, &mut more, true).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert!(!langs.is_empty());
        let got: BS<String> = more.iter().map(|o| o.path.clone()).collect();
        assert_eq!(got, langs.iter().cloned().collect::<BS<String>>());
        let mut said: HM<String, String> = HM::new();
        for o in &more {
            let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let m: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
            for sfx in ["_Name", "_GetMessage", "_GetCaption"] {
                assert!(m.raw(&format!("{NAME}{sfx}")).is_some(), "{} {NAME}{sfx}", o.path);
            }
            said.insert(o.path.clone(), crate::msbt::to_markup(&m.text(&format!("{NAME}_GetMessage")).unwrap()));
        }
        for (p, t) in &said {
            assert_eq!(t, TEXT, "{p}");
        }
    }
}
