use crate::bfevfl::idx;
use std::path::Path as P;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::Ainb;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::entr::build::{actor, pick_like};
use crate::entr::data::{load, Cat, Door};
use crate::entr::layout::Layout;
use crate::entr::pools::{find, DUNGEONS};
use crate::error::{Error as E, Res};
use crate::gerudo_card::{multi_node, AND, BOOL, GET_BOOL, STEP_CHECK, TRUE_OUT};
use crate::open_world::ainb_edit::path as quest_path;
use crate::open_world::fortress::SET_STEP;
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};

pub const FLOW: &str = "Get_StoneOfWater";
pub const EAT: &str = "StoneOfWater_JabuJabuEat";
pub const MEET: &str = "StoneOfWater_MeetRuto";
pub const JABU: &str = "Jabu Jabus Belly";
pub const JABU_MAP: &str = "InsideJabuJabuBelly";
pub const MET: &str = "Meet_Ruto_First";
pub const FED: &str = "GaveFishToJabJab";
pub const ARRIVED: &str = "Step09";
pub const PREFIX: &str = "OOTRREntrJabu";
pub const PAST: &str = "Get_StoneOfWater_IsAfter_Step08_Exp";
pub const LIFTED: &str = "LiftUp_Ruto";
pub const CARRIED: &str = "Step11";
pub const RUTO: &str = "Logic/InsideJabuJabuBelly_Prefab_0b28.logic.module.ainb";

const SYSTEM: &str = "GameSystemActor";
const CHANGE: &str = "EventReserveBancChange";
const DATA: &str = "GameDataActor";
const SET_BOOL: &str = "EventTriggerSetGameDataBool";
const IS_BOOL: &str = "EventQueryIsGameDataBool";
const IS_EXP: &str = "EventQueryIsGameDataBoolExp";
const TEXT: usize = 3;
const CHALLENGE: &str = "ChallengeSystemActor";
const PROGRESS: &str = "EventExecuteProgressChallengeStep";
const TRUE: u32 = 0x8000_0001;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dest {
    pub banc: String,
    pub start: String,
    pub boot: String,
    pub first: Option<(String, String)>,
}

pub fn dest(rf: &mut Romfs, cat: &Cat, l: &Layout) -> Res<Option<Dest>> {
    l.check()?;
    let j: usize = find(JABU).ok_or(E::Format("entrance story: Jabu Jabu's Belly is not in the dungeon pool"))?;
    let d: usize = l.at[j];
    if d == j {
        return Ok(None);
    }
    let mouth: u64 = *DUNGEONS[j]
        .doors
        .iter()
        .find(|h| cat.door(**h).is_ok_and(|x| x.age == "child"))
        .ok_or(E::Format("entrance story: Jabu Jabu's mouth has no child entrance"))?;
    let src: u64 = pick_like(cat, mouth, DUNGEONS[d].doors)?;
    let door: &Door = cat.door(src)?;
    let y: Byml = Byml::parse(&rf.read_zs(&door.file)?)?;
    let n: &Node = actor(&y, src).ok_or_else(|| E::Msg(format!("entrance {src} was not found in {}, the game files differ", door.file)))?;
    let dy: &Node = n.get("Dynamic").ok_or(E::Format("entrance story: the entrance actor has no Dynamic map"))?;
    let s = |k: &str| -> Option<String> { dy.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty()).map(|v| v.to_string()) };
    let banc: String = s("NextBancParamNameChild").ok_or_else(|| E::Msg(format!("entrance {src} has no child destination")))?;
    let start: String = s("NextStartPosName").ok_or_else(|| E::Msg(format!("entrance {src} has no start position")))?;
    let first: Option<(String, String)> = match (s("InitEventName"), s("InitEventFlag")) {
        (Some(a), Some(b)) => Some((a, b)),
        (None, _) => None,
        (Some(a), None) => return Err(E::Msg(format!("entrance {src} plays {a} without a flag, the game files differ"))),
    };
    Ok(Some(Dest { banc, start, boot: s("NextEventName").unwrap_or_default(), first }))
}

fn push(f: &mut Flow, e: Event) -> Res<u16> {
    let at: u16 = idx(f.events.len())?;
    f.events.push(e);
    Ok(at)
}

fn reach(f: &Flow, entry: &str) -> Res<Vec<usize>> {
    let e = f.entries.iter().find(|e| e.name == entry).ok_or_else(|| E::Msg(format!("entrance story: {} has no entry {entry}, the game files differ", f.name)))?;
    Ok(f.reach([e.main].into_iter().chain(e.subs.iter().copied())).into_iter().map(usize::from).collect())
}

fn is(f: &Flow, i: usize, who: &str, what: &str) -> bool {
    match &f.events[i].kind {
        Kind::Action { actor, act, .. } => f.actors.get(*actor as usize).is_some_and(|a| a.name == who && a.actions.get(*act as usize).is_some_and(|x| x == what)),
        _ => false,
    }
}

fn text<'a>(e: &'a Event, k: &str) -> Option<&'a str> {
    match e.kind.params()?.get(k)? {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

fn set_text(e: &mut Event, k: &str, v: &str) -> Res<()> {
    let p: &mut Cont = e.kind.params_mut().ok_or(E::Format("entrance story: the map change has no parameters"))?;
    let x: &mut (String, Val) = p.items.iter_mut().find(|x| x.0 == k).ok_or_else(|| E::Msg(format!("entrance story: the map change has no {k}")))?;
    x.1 = Val::Str(v.to_string());
    Ok(())
}

fn repoint(f: &mut Flow, from: u16, to: u16) -> Res<usize> {
    if f.entries.iter().any(|e| e.main == from || e.subs.contains(&from)) {
        return Err(E::Format("entrance story: an entry starts at the map change"));
    }
    let mut n: usize = 0;
    for e in f.events.iter_mut().filter(|e| !e.name.starts_with(PREFIX)) {
        let mut hit = |x: &mut u16| {
            if *x == from {
                *x = to;
                n += 1;
            }
        };
        match &mut e.kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => hit(next),
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| hit(&mut c.ev)),
            Kind::Fork { join, forks } => {
                forks.iter_mut().for_each(&mut hit);
                hit(join);
            }
            Kind::Label { .. } => {}
        }
    }
    Ok(n)
}

fn set_bool(f: &mut Flow, name: &str, flag: &str, next: u16) -> Res<u16> {
    let (actor, act): (u16, u16) = slot(f, DATA, SET_BOOL)?;
    let items: Vec<(String, Val)> = vec![
        ("Index".to_string(), Val::Int(-1)),
        ("Value".to_string(), Val::Bool(TRUE)),
        ("GameDataName".to_string(), Val::Str(flag.to_string())),
    ];
    push(f, Event { name: name.to_string(), kind: Kind::Action { next, actor, act, params: Some(Cont { items }) } })
}

fn redirect(f: &mut Flow, d: &Dest) -> Res<()> {
    let hits: Vec<usize> = reach(f, EAT)?.into_iter().filter(|&i| is(f, i, SYSTEM, CHANGE) && text(&f.events[i], "NextBanc") == Some(JABU_MAP)).collect();
    let [change] = hits[..] else {
        return Err(E::Msg(format!("entrance story: {EAT} changes to {JABU_MAP} {} times, expected once", hits.len())));
    };
    let old: u16 = idx(change)?;
    for (k, v) in [("NextBanc", &d.banc), ("NextStartPos", &d.start), ("EventStarterName", &d.start), ("BootEventName", &d.boot)] {
        set_text(&mut f.events[change], k, v)?;
    }
    let mut head: u16 = old;
    if let Some((boot, flag)) = &d.first {
        let mut e: Event = f.events[change].clone();
        e.name = format!("{PREFIX}First");
        set_text(&mut e, "BootEventName", boot)?;
        let first: u16 = push(f, e)?;
        let (actor, query): (u16, u16) = query_slot(f, DATA, IS_BOOL)?;
        let items: Vec<(String, Val)> = vec![("Index".to_string(), Val::Int(-1)), ("GameDataName".to_string(), Val::Str(flag.clone()))];
        let cases: Vec<Case> = vec![Case { val: 0, ev: old }, Case { val: 1, ev: first }];
        head = push(f, Event { name: format!("{PREFIX}Seen"), kind: Kind::Switch { actor, query, cases, params: Some(Cont { items }) } })?;
    }
    let (actor, act): (u16, u16) = slot(f, CHALLENGE, PROGRESS)?;
    let items: Vec<(String, Val)> = vec![
        ("ChallengeName".to_string(), Val::Str(FLOW.to_string())),
        ("IsWaitEnd".to_string(), Val::Bool(TRUE)),
        ("StepName".to_string(), Val::Str(ARRIVED.to_string())),
        ("IsIgnoreChallengeProgressUI".to_string(), Val::Bool(TRUE)),
        ("IsIgnoreCompletedChallenge".to_string(), Val::Bool(TRUE)),
    ];
    let step: u16 = push(f, Event { name: format!("{PREFIX}Arrived"), kind: Kind::Action { next: head, actor, act, params: Some(Cont { items }) } })?;
    let (actor, query): (u16, u16) = query_slot(f, DATA, IS_EXP)?;
    let items: Vec<(String, Val)> = vec![("GameDataName".to_string(), Val::Str(PAST.to_string()))];
    let cases: Vec<Case> = vec![Case { val: 0, ev: head }, Case { val: 1, ev: step }];
    let past: u16 = push(f, Event { name: format!("{PREFIX}After08"), kind: Kind::Switch { actor, query, cases, params: Some(Cont { items }) } })?;
    if repoint(f, old, past)? == 0 {
        return Err(E::Format("entrance story: nothing leads to the swallow's map change"));
    }
    Ok(())
}

fn mark(f: &mut Flow) -> Res<()> {
    let hits: Vec<usize> = reach(f, MEET)?.into_iter().filter(|&i| is(f, i, DATA, SET_BOOL) && text(&f.events[i], "GameDataName") == Some(MET)).collect();
    let [met] = hits[..] else {
        return Err(E::Msg(format!("entrance story: {MEET} sets {MET} {} times, expected once", hits.len())));
    };
    let Kind::Action { next, .. } = f.events[met].kind else {
        return Err(E::Format("entrance story: the Ruto meeting flag is not an action"));
    };
    let fed: u16 = set_bool(f, &format!("{PREFIX}Fed"), FED, next)?;
    if let Kind::Action { next, .. } = &mut f.events[met].kind {
        *next = fed;
    }
    Ok(())
}

pub fn patch(b: &mut Bf, d: &Dest) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("entrance story: Get_StoneOfWater has no flow of its name"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Format("entrance story: Get_StoneOfWater already follows the shuffle"));
    }
    redirect(f, d)?;
    mark(f)
}

fn read(a: &mut Ainb, el: usize, out: &str) -> Res<(usize, u16)> {
    let j: i16 = a.read_out(el, BOOL, out)?;
    Ok((el, u16::try_from(j).map_err(|_| E::Format("entrance story: bad output index"))?))
}

pub fn heal(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(SET_STEP).is_empty() {
        return Err(E::Format("entrance story: Ruto's logic already sets a quest step"));
    }
    let quest: String = quest_path(FLOW);
    let lifts: Vec<usize> = a.find_els(GET_BOOL).into_iter().filter(|&i| a.in_str(i, "GameDataNameBool") == Some(LIFTED)).collect();
    let steps: Vec<usize> = a.find_els(STEP_CHECK).into_iter().filter(|&i| a.in_str(i, "ChallengeName") == Some(quest.as_str()) && a.in_str(i, "ChallengeStepName") == Some(CARRIED)).collect();
    let ([lift], [step]) = (&lifts[..], &steps[..]) else {
        return Err(E::Format("entrance story: Ruto's logic does not read her lift flag and Step11 once each, the game files differ"));
    };
    let srcs: [(usize, u16); 2] = [read(&mut a, *lift, "Bool")?, read(&mut a, *step, "IsBefore")?];
    let gate: usize = multi_node(&mut a, AND, "ootrr entrance story ruto gate", &srcs)?;
    let name: Vec<u8> = a.pool.add(&quest).to_le_bytes().to_vec();
    let to: Vec<u8> = a.pool.add(CARRIED).to_le_bytes().to_vec();
    let mut s: Spec = Spec::node(SET_STEP, "ootrr entrance story ruto step")
        .prop(BOOL, "IgnoreStepComplete", vec![0; 4])
        .linked(BOOL, "IsDrive", gate, TRUE_OUT)
        .constant(TEXT, "ChallengeName", name)
        .constant(TEXT, "StepName", to);
    s.role = QUERY;
    a.add_node(&s)?;
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || !crate::ainb::audit(&back).is_empty() {
        return Err(E::Format("entrance story: Ruto's patched logic does not read back"));
    }
    Ok(out)
}

pub fn stage(rf: &mut Romfs, seed: &SeedFile, late: &mut Vec<Out>, work: &P) -> Res<()> {
    let cat: Cat = load()?;
    let src: [usize; 8] = crate::boss_shuffle::sources(&seed.entrances)?;
    if !seed.entrances.keys().any(|k| crate::entr::gate_key(k)) {
        return crate::entr::blue_warp::stage(rf, &cat, &Layout::vanilla(), &src, late, work);
    }
    let l: Layout = Layout::from_map(&seed.entrances)?;
    crate::entr::lake::stage(rf, &l, late, work)?;
    crate::entr::blue_warp::stage(rf, &cat, &l, &src, late, work)?;
    let Some(d) = dest(rf, &cat, &l)? else {
        return Ok(());
    };
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch(b, &d))?;
    crate::open_world::kokiri::stage_plain(rf, late, work, RUTO, heal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet as BS;
    use crate::entr::build::{moves, vals, Move};
    use crate::entr::layout::ages_fit;
    use crate::entr::mode;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use std::path::PathBuf as PB;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(Romfs::open(&p).unwrap())
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn water(rf: &mut Romfs) -> Bf {
        Bf::parse(&rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap()).unwrap()
    }

    fn flow(b: &Bf) -> &Flow {
        b.flows.iter().find(|f| f.name == FLOW).unwrap()
    }

    fn changes(f: &Flow, entry: &str) -> Vec<(String, String, String)> {
        let t = |e: &Event, k: &str| text(e, k).unwrap_or("").to_string();
        reach(f, entry)
            .unwrap()
            .into_iter()
            .filter(|&i| is(f, i, SYSTEM, CHANGE))
            .map(|i| (t(&f.events[i], "NextBanc"), t(&f.events[i], "NextStartPos"), t(&f.events[i], "BootEventName")))
            .collect()
    }

    fn writes(f: &Flow, entry: &str) -> Vec<String> {
        reach(f, entry).unwrap().into_iter().filter(|&i| is(f, i, DATA, SET_BOOL)).filter_map(|i| text(&f.events[i], "GameDataName").map(|s| s.to_string())).collect()
    }

    fn named(f: &Flow, n: &str) -> usize {
        f.events.iter().position(|e| e.name == format!("{PREFIX}{n}")).unwrap()
    }

    fn nexts(e: &Event) -> Vec<usize> {
        match &e.kind {
            Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => vec![*next as usize],
            Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter().map(|c| c.ev as usize).collect(),
            Kind::Fork { join, forks } => forks.iter().chain([join]).map(|x| *x as usize).collect(),
            Kind::Label { .. } => Vec::new(),
        }
    }

    fn swapped(d: usize) -> Layout {
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find(JABU).unwrap(), d);
        l
    }

    #[test]
    fn a_layout_that_keeps_jabu_in_place_needs_no_story_edit() {
        let Some(mut rf) = real() else {
            return;
        };
        let c: Cat = load().unwrap();
        assert_eq!(dest(&mut rf, &c, &Layout::vanilla()).unwrap(), None);
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find("Fire Temple").unwrap(), find("Water Temple").unwrap());
        assert_eq!(dest(&mut rf, &c, &l).unwrap(), None);
    }

    #[test]
    fn the_swallow_leads_where_the_mouth_leads_for_every_dungeon_that_fits() {
        let Some(mut rf) = real() else {
            return;
        };
        let c: Cat = load().unwrap();
        let j: usize = find(JABU).unwrap();
        let mouth: u64 = DUNGEONS[j].doors[0];
        let vanilla: Bf = water(&mut rf);
        let first: Vec<(String, String, String)> = changes(flow(&vanilla), EAT);
        assert_eq!(first, vec![(JABU_MAP.to_string(), "InsideJabuJabuBelly_FromZoraFountain".to_string(), "Get_StoneOfWater_ArriveJabuJabuBelly".to_string())]);
        let mut tried: usize = 0;
        for d in (0..DUNGEONS.len()).filter(|d| *d != j) {
            let l: Layout = swapped(d);
            if !ages_fit(&c, &l).unwrap().is_empty() {
                continue;
            }
            tried += 1;
            let x: Dest = dest(&mut rf, &c, &l).unwrap().unwrap();
            let mv: Vec<Move> = moves(&c, &l).unwrap();
            let src: u64 = mv.iter().find(|m| m.0 == mouth).unwrap().1;
            let file: String = c.door(src).unwrap().file.clone();
            let y: Byml = Byml::parse(&rf.read_zs(&file).unwrap()).unwrap();
            let v = vals(actor(&y, src).unwrap());
            let got = |k: &str| v.iter().find(|x| x.0 == k).and_then(|x| x.1.as_ref()).and_then(|n| n.as_str()).unwrap_or("").to_string();
            assert_eq!((x.banc.clone(), x.start.clone(), x.boot.clone()), (got("NextBancParamNameChild"), got("NextStartPosName"), got("NextEventName")), "{}", DUNGEONS[d].name);
            assert_eq!(x.banc, DUNGEONS[d].map);
            assert!(mv.contains(&(DUNGEONS[d].back, DUNGEONS[j].back)), "{} leads back to the fountain", DUNGEONS[d].name);
            let mut b: Bf = vanilla.clone();
            patch(&mut b, &x).unwrap();
            let back: Bf = Bf::parse(&b.write().unwrap()).unwrap();
            assert_eq!(back, b);
            let f: &Flow = flow(&b);
            let all: Vec<(String, String, String)> = changes(f, EAT);
            assert!(all.iter().all(|(m, s, _)| *m == x.banc && *s == x.start), "{all:?}");
            let boots: BS<String> = all.iter().map(|a| a.2.clone()).collect();
            let want: BS<String> = [Some(x.boot.clone()), x.first.as_ref().map(|a| a.0.clone())].into_iter().flatten().collect();
            assert_eq!(boots, want, "{}", DUNGEONS[d].name);
            assert_eq!(all.len(), 1 + usize::from(x.first.is_some()));
            let steps: Vec<usize> = reach(f, EAT).unwrap().into_iter().filter(|&i| is(f, i, CHALLENGE, PROGRESS) && text(&f.events[i], "StepName") == Some(ARRIVED)).collect();
            assert_eq!(steps.len(), 1);
            let old: usize = reach(flow(&vanilla), EAT).unwrap().into_iter().find(|&i| is(flow(&vanilla), i, SYSTEM, CHANGE)).unwrap();
            let head: usize = if x.first.is_some() { named(f, "Seen") } else { old };
            let past: usize = named(f, "After08");
            assert_eq!(text(&f.events[past], "GameDataName"), Some("Get_StoneOfWater_IsAfter_Step08_Exp"));
            let Kind::Switch { actor, query, cases, .. } = &f.events[past].kind else { panic!("not a switch") };
            let a: &crate::bfevfl::Actor = &f.actors[*actor as usize];
            assert_eq!((a.name.as_str(), a.queries[*query as usize].as_str()), (DATA, IS_EXP));
            let got: Vec<(u32, usize)> = cases.iter().map(|k| (k.val, k.ev as usize)).collect();
            assert_eq!(got, vec![(0, head), (1, steps[0])], "{}", DUNGEONS[d].name);
            assert!(matches!(&f.events[steps[0]].kind, Kind::Action { next, .. } if *next as usize == head));
            let into = |f: &Flow, to: usize| -> Vec<String> { f.events.iter().filter(|e| nexts(e).contains(&to)).map(|e| e.name.clone()).collect() };
            assert_eq!(into(f, past), into(flow(&vanilla), old), "every way to the map change asks first");
            assert_eq!(into(f, steps[0]), vec![format!("{PREFIX}After08")]);
            assert!(into(f, old).iter().all(|n| n.starts_with(PREFIX)));
            assert!(writes(f, EAT).contains(&FED.to_string()));
            let met: Vec<String> = writes(f, MEET);
            assert!(met.contains(&FED.to_string()) && !met.contains(&"HavePlayedEvent.Dm_Zora_0010".to_string()), "{met:?}");
            assert!(patch(&mut b, &x).is_err());
        }
        assert!(tried >= 2, "{tried}");
    }

    #[test]
    fn the_deku_tree_behind_the_mouth_plays_its_first_arrival_until_it_has_played() {
        let Some(mut rf) = real() else {
            return;
        };
        let c: Cat = load().unwrap();
        let x: Dest = dest(&mut rf, &c, &swapped(find("Deku Tree").unwrap())).unwrap().unwrap();
        assert_eq!(x.first, Some(("InsideTheDekuTree_Arrive".to_string(), "HavePlayedEvent.Dm_Deku_0000".to_string())));
        let mut b: Bf = water(&mut rf);
        patch(&mut b, &x).unwrap();
        let f: &Flow = flow(&b);
        let seen: &Event = f.events.iter().find(|e| e.name == format!("{PREFIX}Seen")).unwrap();
        assert_eq!(text(seen, "GameDataName"), Some("HavePlayedEvent.Dm_Deku_0000"));
        let Kind::Switch { cases, .. } = &seen.kind else { panic!("not a switch") };
        let boot = |ev: u16| text(&f.events[ev as usize], "BootEventName").unwrap().to_string();
        let got: Vec<(u32, String)> = cases.iter().map(|k| (k.val, boot(k.ev))).collect();
        assert_eq!(got, vec![(0, x.boot.clone()), (1, "InsideTheDekuTree_Arrive".to_string())]);
    }

    fn seed_with(pairs: &[(&str, &str)], text: &str) -> Generated {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, Value::s(v)).unwrap();
        }
        generate_data(&Data::load().unwrap(), &s, text, &GenOpts::default()).unwrap()
    }

    #[test]
    fn the_build_step_stages_only_the_blue_warps_with_the_shuffle_off_and_the_swallow_with_it_on() {
        let Some(mut rf) = real() else {
            return;
        };
        let work: &P = P::new("no such work folder");
        let off: Generated = seed_with(&[], "story off");
        let mut late: Vec<Out> = Vec::new();
        stage(&mut rf, &off.seed_file, &mut late, work).unwrap();
        let scene_path: String = format!("Event/EventFlow/{}.bfevfl.zs", crate::entr::blue_warp::SCENE_WARPS[0].0);
        let tables: Vec<&str> = crate::entr::blue_warp::STARTS.into_iter().enumerate().filter(|(n, f)| *n == 0 || rf.has(f).unwrap()).map(|(_, f)| f).collect();
        let mut want_off: Vec<&str> = tables.clone();
        want_off.extend([crate::story_skip::ENDING_FILE, scene_path.as_str()]);
        assert_eq!(late.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), want_off);
        late.clear();
        let j: usize = find(JABU).unwrap();
        let mut on: Generated = seed_with(&[(mode::SETTING, "dungeons")], "story1");
        on.seed_file.entrances = swapped(find("Deku Tree").unwrap()).to_map();
        stage(&mut rf, &on.seed_file, &mut late, work).unwrap();
        let l: Layout = Layout::from_map(&on.seed_file.entrances).unwrap();
        let flow_path: String = format!("Event/EventFlow/{FLOW}.bfevfl.zs");
        let mut want_paths: Vec<&str> = tables;
        want_paths.extend([crate::story_skip::ENDING_FILE, scene_path.as_str(), flow_path.as_str(), RUTO]);
        if crate::entr::lake::moved(&l).unwrap() {
            want_paths.insert(0, crate::entr::lake::MODULE);
        }
        let paths: Vec<&str> = late.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths, want_paths);
        let fl: &Out = late.iter().find(|o| o.path == flow_path).unwrap();
        let b: Bf = Bf::parse(&rf.zs.decompress(&fl.z).unwrap()).unwrap();
        let want: &str = DUNGEONS[l.at[j]].map;
        assert!(changes(flow(&b), EAT).iter().all(|(m, ..)| m == want));
    }

    #[test]
    fn a_ruto_who_can_be_lifted_before_step_11_moves_the_quest_to_step_11() {
        let Some(rf) = real() else {
            return;
        };
        let raw: Vec<u8> = rf.read(RUTO).unwrap();
        let was: Ainb = Ainb::parse(&raw).unwrap();
        let out: Vec<u8> = heal(&raw).unwrap();
        let a: Ainb = Ainb::parse(&out).unwrap();
        assert_eq!(a.write().unwrap(), out);
        assert_eq!(crate::ainb::audit(&a), Vec::<String>::new());
        assert_eq!((was.els.len(), a.els.len()), (4, 6));
        assert_eq!(a.in_str(1, "GameDataNameBool"), Some("LiftUp_Ruto"));
        assert_eq!((a.in_str(3, "ChallengeName"), a.in_str(3, "ChallengeStepName")), (Some(quest_path(FLOW).as_str()), Some("Step11")));
        let reads = |a: &Ainb, i: usize, j: usize| -> bool { a.out_word(i, BOOL, j).unwrap() & crate::ainb::build::LINKED != 0 };
        assert!(!reads(&was, 3, 1) && reads(&a, 3, 1), "IsBefore is read");
        assert!(reads(&a, 1, 0) && reads(&a, 3, 0) && !reads(&a, 3, 2));
        assert_eq!(a.el_name(4), "OperateAND");
        assert_eq!(crate::gerudo_card::multi_of(&a, 4), vec![(1, 0), (3, 1)]);
        assert_eq!(crate::gerudo_card::queries(&a, 4), vec![a.query_pos(1).unwrap() as u16, a.query_pos(3).unwrap() as u16]);
        assert_eq!(a.input(BOOL, a.find_in(4, BOOL, "UpdateOnce").unwrap()).unwrap().val[0], 0);
        assert!(reads(&a, 4, 1));
        assert_eq!(a.el_name(5), "TriggerChallengeSetStep");
        assert_eq!((a.in_str(5, "ChallengeName"), a.in_str(5, "StepName")), (Some(quest_path(FLOW).as_str()), Some("Step11")));
        let drive: crate::ainb::Input = a.input(BOOL, a.find_in(5, BOOL, "IsDrive").unwrap()).unwrap();
        assert_eq!((drive.src, drive.plug), (4, 1));
        assert_eq!(crate::gerudo_card::queries(&a, 5), vec![a.query_pos(4).unwrap() as u16]);
        for i in 0..was.els.len() {
            assert_eq!((&a.els[i][..0x14], &a.els[i][0x18..]), (&was.els[i][..0x14], &was.els[i][0x18..]), "element {i}");
        }
        assert!(heal(&out).is_err(), "a second patch is refused");
    }

    #[test]
    fn the_new_step_write_has_the_shape_of_the_games_own() {
        let Some(rf) = real() else {
            return;
        };
        let own: Ainb = Ainb::parse(&rf.read("Logic/BottomOfTheWell_Level_Room_01_Prefab_818e.logic.module.ainb").unwrap()).unwrap();
        let new: Ainb = Ainb::parse(&heal(&rf.read(RUTO).unwrap()).unwrap()).unwrap();
        for name in [SET_STEP, AND] {
            let (i, j): (usize, usize) = (own.find_els(name)[0], new.find_els(name)[0]);
            assert_eq!((own.el_type(i), own.role(i)), (new.el_type(j), new.role(j)), "{name}");
            let shape = |a: &Ainb, e: usize| -> Vec<Vec<(usize, String, bool)>> { a.slots(e).iter().map(|v| v.iter().map(|s| (s.k, s.name.to_string(), s.src == -1)).collect()).collect() };
            assert_eq!(shape(&own, i), shape(&new, j), "{name}");
            let plugs = |a: &Ainb, e: usize| -> Vec<Vec<String>> { (0..a.params[e].pl.len()).map(|g| a.params[e].group(g).iter().map(|p| a.pool.get(p.b).unwrap_or("").to_string()).collect()).collect() };
            assert_eq!(plugs(&own, i), plugs(&new, j), "{name}");
        }
        let flags = |a: &Ainb| -> Vec<u32> { a.slots(a.find_els(SET_STEP)[0])[1].iter().map(|s| s.flags).collect() };
        assert_eq!(flags(&own), flags(&new));
    }

    #[test]
    fn rutos_logic_grows_its_size_table_entry() {
        let Some(mut rf) = real() else {
            return;
        };
        let mut late: Vec<Out> = Vec::new();
        crate::open_world::kokiri::stage_plain(&mut rf, &mut late, P::new("no such work folder"), RUTO, heal).unwrap();
        let mut t: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let old: u32 = t.get(RUTO).unwrap();
        crate::staging::grow_out(&mut rf, &mut t, &late[0]).unwrap();
        assert!(t.get(RUTO).unwrap() as usize >= old as usize + late[0].new - late[0].old, "{old}");
    }

    #[test]
    fn a_shuffle_that_keeps_jabu_in_place_stages_neither_his_flow_nor_rutos_logic() {
        let Some(mut rf) = real() else {
            return;
        };
        let mut g: Generated = seed_with(&[(mode::SETTING, "dungeons")], "story kept");
        let mut l: Layout = Layout::vanilla();
        l.at.swap(find("Fire Temple").unwrap(), find("Water Temple").unwrap());
        g.seed_file.entrances = l.to_map();
        let mut late: Vec<Out> = Vec::new();
        stage(&mut rf, &g.seed_file, &mut late, P::new("no such work folder")).unwrap();
        assert!(!late.is_empty());
        let flow_path: String = format!("Event/EventFlow/{FLOW}.bfevfl.zs");
        assert!(late.iter().all(|o| o.path != flow_path && o.path != RUTO));
    }
}
