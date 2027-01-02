use crate::bfevfl::idx;
use crate::ainb::Ainb;
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Actor, Bf, Case, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::difficulty::ambush::{actor, euler, fresh, list};
use crate::difficulty::saved_flags::{presence, register_list};
use crate::dungeon_credit::{HOLDER, SET};
use crate::error::{Error, Res};
use crate::flow_locations::dict_id;
use crate::msbt::{self, Msbt};
use crate::qol::navi_return::CURRENT;
use crate::qol::owl_exit::{self, BASE_TABLE, EFFECTS, KAKARIKO, KAKARIKO_PLAYED, MARKET, MARKET_PLAYED, META_TABLE, ZORA, ZORA_PLAYED};
use crate::qol::owl_flight::EVENT;
use crate::qol::owl_land::{self, DMT, DMT_PLAYED, LAKE, LAKE_PLAYED};
use crate::qol::{edit_plain, edit_zs, stack, Have};
use crate::romfs::Romfs;
use crate::sarc;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const SETTING: &str = "owl_warps";
pub const NUM: u16 = 153;
pub const FILE: &str = "Event/EventFlow/Npc_Kaepora_DeathMountainTrail.bfevfl.zs";
pub const FLOW: &str = "Npc_Kaepora_DeathMountainTrail";
pub const MSG: &str = "EventFlowMsg/Npc_Kaepora_DeathMountainTrail.msbt";
pub const MSG_ID: &str = "EventFlowMsg/Npc_Kaepora_DeathMountainTrail";
pub const OWL: &str = "Npc_Kaepora_DeathMountainTrail";
pub const LAKE_OWL: &str = "Npc_Kaepora_LakeHylia";
pub const PRESENCE: &str = "Presence";
pub const SEED: &str = "ootrr owl warps";
pub const PREFIX: &str = "OOTRROwl";
pub const LABEL: &str = "OOTRR_Owl_";
pub const NOTE: &str = "In addition to Death Mountain Trail and Lake Hylia, Kaepora Gaebora can also be found in Kakariko Village, Hyrule Field, and Zora's Fountain. At each location, he offers Child Link a ride to the next, even if you've already had a ride before.";

pub const LAKE_FILE: &str = "Event/EventFlow/Npc_Kaepora_LakeHylia.bfevfl.zs";
pub const LAKE_FLOW: &str = "Npc_Kaepora_LakeHylia";
pub const DMT_FLAG: &str = "Ootrr_OwlCircuit_Dmt";
pub const LAKE_FLAG: &str = "Ootrr_OwlCircuit_LakeHylia";
pub const FOUNTAIN_FLAG: &str = "Ootrr_OwlCircuit_ZoraFountain";
pub const FLAGS: [&str; 3] = [DMT_FLAG, LAKE_FLAG, FOUNTAIN_FLAG];
pub const PLAYED: &[&str] = &[KAKARIKO_PLAYED, ZORA_PLAYED, MARKET_PLAYED, owl_land::ZORA_PLAYED, LAKE_PLAYED, DMT_PLAYED];
pub const TRUE: u32 = 0x8000_0001;

pub const KAKARIKO_SPOT: [f32; 3] = [-49.33, 118.84, 21.58];
pub const KAKARIKO_TURN: f32 = 2.1206;
pub const FOUNTAIN_AT: [f32; 3] = [18.83, 102.04, -50.40];
pub const FOUNTAIN_YAW: f32 = -58.7;

pub const FOUNTAIN_SPOT: [f32; 3] = [17.1, 105.2, 15.4];
pub const FOUNTAIN_TURN: f32 = -3.0369;
pub const LAKE_AT: [f32; 3] = [-289.35, 131.67, 548.19];
pub const LAKE_YAW: f32 = 176.8;

pub const MARKET_SPOT: [f32; 3] = [-25.37, 150.45, 47.35];
pub const MARKET_TURN: f32 = 1.1525;
pub const TRAIL_AT: [f32; 3] = [-11.93, 144.30, -12.28];
pub const TRAIL_YAW: f32 = -134.1;

pub const STAY: [(&str, &str); 2] = [("DeathMountainTrail", "DeathMountainTrail_Child"), ("HyruleField", "HyruleField_Child")];
pub const LAKE_LOGIC: &str = "Logic/HyruleField_LakeHylia_Child_Prefab_32f1.logic.module.ainb";
pub const LAKE_READ: &str = "GameDataNameBool";
pub const LAKE_ELEMENT: &str = "HoldGameDataGetBoolSimple";
pub const LEFT: &str = "HavePlayedEvent.Dm_TimeTemple_0086";
pub const NEVER: &str = "HavePlayedEvent.Dm_Ending_0000";
const STR: usize = 3;
pub const STAY_OWLS: [&str; 2] = [OWL, LAKE_OWL];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub name: &'static str,
    pub dir: &'static str,
    pub map: &'static str,
    pub at: [f32; 3],
    pub turn: f32,
    pub needs: &'static str,
    pub marks: Option<&'static str>,
    pub to: &'static str,
    pub land: [f32; 3],
    pub yaw: f32,
    pub ask: &'static str,
    pub exit_demo: Option<&'static str>,
    pub land_demo: Option<&'static str>,
}

pub const RIDES: [Ride; 3] = [Ride {
    name: "kakariko_to_zora_fountain",
    dir: "KakarikoVillage",
    map: "KakarikoVillage_Child",
    at: KAKARIKO_SPOT,
    turn: KAKARIKO_TURN,
    needs: FOUNTAIN_FLAG,
    marks: None,
    to: "ZoraFountain_Child",
    land: FOUNTAIN_AT,
    yaw: FOUNTAIN_YAW,
    ask: "{3.0:0f0100}Hoo hoo, care for a flight to {0.3:0000}Zora's Fountain{0.3:ffff}?{5.1}\nMy wings can carry you straight past the falls.",
    exit_demo: Some(KAKARIKO),
    land_demo: Some(owl_land::ZORA),
}, Ride {
    name: "zora_fountain_to_lake_hylia",
    dir: "ZoraFountain",
    map: "ZoraFountain_Child",
    at: FOUNTAIN_SPOT,
    turn: FOUNTAIN_TURN,
    needs: LAKE_FLAG,
    marks: Some(FOUNTAIN_FLAG),
    to: "HyruleField_Child",
    land: LAKE_AT,
    yaw: LAKE_YAW,
    ask: "{3.0:0f0100}Hoo hoo, care for a flight to {0.3:0000}Lake Hylia{0.3:ffff}?{5.1}\nIt is a swift ride south along the river.",
    exit_demo: Some(ZORA),
    land_demo: Some(LAKE),
}, Ride {
    name: "market_to_death_mountain",
    dir: "HyruleField",
    map: "HyruleField_Child",
    at: MARKET_SPOT,
    turn: MARKET_TURN,
    needs: DMT_FLAG,
    marks: None,
    to: "DeathMountainTrail_Child",
    land: TRAIL_AT,
    yaw: TRAIL_YAW,
    ask: "{3.0:0f0100}Hoo hoo, care for a flight to {0.3:0000}Death Mountain{0.3:ffff}?{5.1}\nI can set you down along the mountain trail.",
    exit_demo: Some(MARKET),
    land_demo: Some(DMT),
}];

pub fn file(dir: &str, map: &str) -> String {
    format!("Banc/{dir}/{map}_Static.bcett.byml.zs")
}

pub fn dynamic(dir: &str, map: &str) -> String {
    format!("Banc/{dir}/{map}_Dynamic.bcett.byml.zs")
}

pub fn label(i: usize) -> String {
    format!("{LABEL}{i}")
}

pub fn files() -> Vec<String> {
    let mut out: Vec<String> = [FILE, LAKE_FILE, LAKE_LOGIC, BASE_TABLE, META_TABLE, EFFECTS].map(|f| f.to_string()).to_vec();
    for (d, m) in STAY {
        out.push(file(d, m));
    }
    for r in RIDES {
        let f: String = file(r.dir, r.map);
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

pub fn lake_logic(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let hits: Vec<usize> = a.find_els(LAKE_ELEMENT).into_iter().filter(|&i| a.in_str(i, LAKE_READ) == Some(LEFT)).collect();
    let [i] = hits.as_slice() else {
        return Err(Error::Format("owl warps: the Lake Hylia owl logic has no single Temple of Time owl check, the file is edited or differs"));
    };
    let g: usize = a.find_in(*i, STR, LAKE_READ).ok_or(Error::Format("owl warps: the Lake Hylia owl check has no flag input"))?;
    let o: u32 = a.pool.add(NEVER);
    a.set_in_val(STR, g, &o.to_le_bytes())?;
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)? != a {
        return Err(Error::Format("owl warps: the edited Lake Hylia owl logic does not parse back"));
    }
    Ok(out)
}

fn source(rf: &Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

pub fn keep(y: &mut Byml) -> Res<usize> {
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    let mut n: usize = 0;
    for a in acts.iter_mut() {
        let owl: bool = a.get("Gyaml").and_then(|g| g.as_str()).is_some_and(|g| STAY_OWLS.contains(&g));
        if owl && a.remove(PRESENCE) {
            n += 1;
        }
    }
    Ok(n)
}

pub fn place(y: &mut Byml, r: &Ride, raws: &[&[u8]]) -> Res<()> {
    let h: u64 = fresh(raws, &format!("{SEED} {}", r.name));
    let mut a: Node = actor(OWL, h, r.at, euler(0.0, r.turn));
    a.set(PRESENCE, presence(r.needs, true, false));
    list(y, "Actors")?.push(a);
    Ok(())
}

fn map_out(rf: &mut Romfs, have: Have, dir: &str, map: &str, f: impl FnOnce(&mut Byml, &[&[u8]]) -> Res<()>) -> Res<Out> {
    let p: String = file(dir, map);
    let z: Vec<u8> = source(rf, have, &p)?;
    let dict: u32 = dict_id(&z).unwrap_or(BANC_DICT);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let land: Vec<u8> = rf.zs.decompress(&source(rf, have, &dynamic(dir, map))?)?;
    let mut y: Byml = Byml::parse(&raw)?;
    f(&mut y, &[&raw, &land])?;
    let bytes: Vec<u8> = y.write()?;
    Ok(Out { path: p, old: raw.len(), new: bytes.len(), z: zs::compress_raw(&bytes, Some(dict))? })
}

pub fn stage_maps(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    let mut dirs: Vec<(&str, &str)> = STAY.to_vec();
    for r in RIDES {
        if !dirs.contains(&(r.dir, r.map)) {
            dirs.push((r.dir, r.map));
        }
    }
    for (dir, map) in dirs {
        let stays: bool = STAY.contains(&(dir, map));
        let here: Vec<Ride> = RIDES.iter().filter(|r| r.dir == dir && r.map == map).copied().collect();
        outs.push(map_out(rf, have, dir, map, |y, raws| {
            if stays && keep(y)? == 0 {
                return Err(Error::Format("owl warps: the map has no owl with a presence flag, the game files differ"));
            }
            for r in &here {
                place(y, r, raws)?;
            }
            Ok(())
        })?);
    }
    Ok(outs)
}

fn named(f: &Flow, name: &str) -> Res<usize> {
    f.events.iter().position(|e| e.name == name).ok_or(Error::Format("owl warps: the owl flow differs from the game's"))
}

fn two(yes: u16, no: u16) -> Vec<Case> {
    vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }]
}

pub fn member(f: &mut Flow, actor: &str, name: &str, query: bool) -> Res<(u16, u16)> {
    let i: usize = f.actors.iter().position(|a| a.name == actor && a.sub.is_empty()).ok_or(Error::Format("owl warps: the owl flow lacks an actor it needs"))?;
    let a: &mut Actor = &mut f.actors[i];
    let l: &mut Vec<String> = if query { &mut a.queries } else { &mut a.actions };
    let j: usize = match l.iter().position(|s| s == name) {
        Some(j) => j,
        None => {
            l.push(name.to_string());
            l.len() - 1
        }
    };
    Ok((idx(i)?, idx(j)?))
}

fn with_next(k: &Kind, to: u16) -> Res<Kind> {
    match k.clone() {
        Kind::Action { actor, act, params, .. } => Ok(Kind::Action { next: to, actor, act, params }),
        Kind::Sub { params, flow, entry, .. } => Ok(Kind::Sub { next: to, params, flow, entry }),
        _ => Err(Error::Format("owl warps: an owl event is not an action or a sub call")),
    }
}

fn with_text(k: &Kind, text: &str, to: u16) -> Res<Kind> {
    let mut k: Kind = with_next(k, to)?;
    let Some(p) = k.params_mut() else {
        return Err(Error::Format("owl warps: the owl question has no parameters"));
    };
    let Some(i) = p.items.iter().position(|(n, _)| n == "MessageId") else {
        return Err(Error::Format("owl warps: the owl question has no message"));
    };
    p.items[i].1 = Val::Str(format!("{MSG_ID}:{text}"));
    Ok(k)
}

fn warp(r: &Ride) -> Cont {
    let items: Vec<(&str, Val)> = vec![
        ("FadePattern", Val::Int(1)),
        ("IsWaitEnd", Val::Bool(1)),
        ("NextPosition", Val::Floats(r.land.to_vec())),
        ("NextStartRot", Val::Floats(vec![0.0, r.yaw, 0.0])),
        ("BootEventName", Val::Str(r.land_demo.unwrap_or("").to_string())),
        ("IsStartOnEvent", Val::Bool(0)),
        ("NextBanc", Val::Str(r.to.to_string())),
        ("NextStartPos", Val::Str(String::new())),
        ("EventStarterName", Val::Str(String::new())),
        ("IsItemWarp", Val::Bool(0)),
    ];
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn mark(f: &mut Flow, flag: &str, next: u16) -> Res<u16> {
    let (actor, act): (u16, u16) = member(f, HOLDER, SET, false)?;
    let c: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Bool(TRUE)), ("GameDataName".to_string(), Val::Str(flag.to_string()))] };
    f.push_as(PREFIX, Kind::Action { next, actor, act, params: Some(c) })
}

fn demo(f: &mut Flow, name: &str, go: u16) -> Res<u16> {
    let [reset, fade, play]: [Kind; 3] = [f.events[named(f, "Event24")?].kind.clone(), f.events[named(f, "Event8")?].kind.clone(), f.events[named(f, "Event5")?].kind.clone()];
    let mut play: Kind = with_next(&play, go)?;
    let scene: Option<&mut Val> = play.params_mut().and_then(|p| p.items.iter_mut().find(|(k, _)| k == "EventName")).map(|x| &mut x.1);
    match scene {
        Some(v) if *v == Val::Str(EVENT.to_string()) => *v = Val::Str(name.to_string()),
        _ => return Err(Error::Format("owl warps: the owl's own flight is not where the game puts it")),
    }
    let play: u16 = f.push_as(PREFIX, play)?;
    let fade: u16 = f.push_as(PREFIX, with_next(&fade, play)?)?;
    match &reset {
        Kind::Sub { .. } => f.push_as(PREFIX, with_next(&reset, fade)?),
        _ => Err(Error::Format("owl warps: the owl's boarding line does not lead to a sub call")),
    }
}

pub fn patch_flow(b: &mut Bf) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("owl warps: the Death Mountain owl flow is not in the file"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("owl warps: the owl flow is already edited"));
    }
    let before: usize = f.events.len();
    let mask: usize = named(f, "Event41")?;
    let offer: usize = named(f, "Event13")?;
    let choice: usize = named(f, "Event14")?;
    let decline: usize = named(f, "Event54")?;
    let yes: usize = named(f, "Event0")?;
    let boarding: usize = named(f, "Event15")?;
    match &f.events[mask].kind {
        Kind::Sub { entry, .. } if entry == "Mask_All" => {}
        _ => return Err(Error::Format("owl warps: the owl's mask talk is not where the game puts it, the flow is already edited or differs")),
    }
    let q: (u16, u16) = member(f, "GameDataActor", "EventQueryIsGameDataString64", true)?;
    let w: (u16, u16) = member(f, "GameSystemActor", "EventReserveBancChange", false)?;
    let mut tail: u16 = mark(f, DMT_FLAG, idx(offer)?)?;
    for (i, r) in RIDES.iter().enumerate().rev() {
        let go: u16 = f.push_as(PREFIX, Kind::Action { next: NONE, actor: w.0, act: w.1, params: Some(warp(r)) })?;
        let mut calls: Vec<u16> = Vec::new();
        let leave: u16 = match r.exit_demo {
            Some(name) => {
                let first: u16 = demo(f, name, go)?;
                calls.push(first);
                first
            }
            None => go,
        };
        let board: u16 = f.push_as(PREFIX, with_next(&f.events[boarding].kind.clone(), leave)?)?;
        let sure: u16 = f.push_as(PREFIX, with_next(&f.events[yes].kind.clone(), board)?)?;
        let (actor, query, params): (u16, u16, Option<Cont>) = match &f.events[choice].kind {
            Kind::Switch { actor, query, params, .. } => (*actor, *query, params.clone()),
            _ => return Err(Error::Format("owl warps: the owl's answer is not a switch")),
        };
        let pick: u16 = f.push_as(PREFIX, Kind::Switch { actor, query, cases: two(sure, idx(decline)?), params })?;
        let ask: u16 = f.push_as(PREFIX, with_text(&f.events[offer].kind.clone(), &label(i), pick)?)?;
        let first: u16 = match r.marks {
            Some(flag) => mark(f, flag, ask)?,
            None => ask,
        };
        let c: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("GameDataName".to_string(), Val::Str(CURRENT.to_string())), ("Value".to_string(), Val::Str(r.map.to_string()))] };
        tail = f.push_as(PREFIX, Kind::Switch { actor: q.0, query: q.1, cases: two(first, tail), params: Some(c) })?;
        calls.push(sure);
        for e in f.entries.iter_mut().filter(|e| e.name == "Talk") {
            for c in &calls {
                if !e.subs.contains(c) {
                    e.subs.push(*c);
                }
            }
        }
    }
    match &mut f.events[mask].kind {
        Kind::Sub { next, .. } => *next = tail,
        _ => return Err(Error::Format("owl warps: the owl's mask talk is not a sub call")),
    }
    Ok(f.events.len() - before)
}

pub fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    patch_flow(&mut b)?;
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

pub fn patch_lake(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == LAKE_FLOW).ok_or(Error::Format("owl warps: the Lake Hylia owl flow is not in the file"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("owl warps: the Lake Hylia owl flow is already edited"));
    }
    let at: usize = f.entries.iter().position(|e| e.name == "Talk").ok_or(Error::Format("owl warps: the Lake Hylia owl flow has no talk"))?;
    let main: u16 = f.entries[at].main;
    f.entries[at].main = mark(f, LAKE_FLAG, main)?;
    b.write_checked()
}

pub fn apply_text(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let mut m: Msbt = msbt::parse(&sarc::get(&es, MSG).ok_or(Error::Format("owl warps: the language archive has no owl texts"))?.data)?;
    for (i, r) in RIDES.iter().enumerate() {
        m.put_markup(&label(i), r.ask)?;
    }
    sarc::set(&mut es, MSG, m.write()?);
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>) -> Res<()> {
    outs.push(edit_zs(rf, have, FILE, patch)?);
    outs.push(edit_zs(rf, have, LAKE_FILE, patch_lake)?);
    stack(rf, outs, have, LIST, |raw| register_list(raw, &[&FLAGS, PLAYED].concat()))?;
    owl_exit::stage(rf, have, outs)?;
    owl_land::stage(rf, have, outs)?;
    outs.push(edit_plain(rf, have, LAKE_LOGIC, lake_logic)?);
    outs.extend(stage_maps(rf, have)?);
    for l in crate::hints::languages(rf)? {
        match outs.iter().position(|o| o.path == l) {
            Some(i) => {
                let id: Option<u32> = dict_id(&outs[i].z);
                let raw: Vec<u8> = rf.zs.decompress(&outs[i].z)?;
                let text: Vec<u8> = apply_text(&raw)?;
                outs[i] = Out { path: l, old: outs[i].old, new: text.len(), z: zs::compress_raw(&text, id)? };
            }
            None => outs.push(edit_zs(rf, have, &l, apply_text)?),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bfevfl::Event;
    use crate::difficulty::saved_flags::has;
    use crate::progressive::{ANALYZED_TABLE, SETTING_TABLE};
    use crate::qol::navi_return::{Mode, EARLY};
    use crate::qol::Opts;

    const ASKED: &str = "asked";
    const OTHER: &str = "Ootrr_Another_Feature";

    fn list_of(rf: &mut Romfs, outs: &[Out]) -> Byml {
        let hits: Vec<&Out> = outs.iter().filter(|o| o.path == LIST).collect();
        assert_eq!(hits.len(), 1);
        Byml::parse(&rf.zs.decompress(&hits[0].z).unwrap()).unwrap()
    }

    fn row(y: &Byml, name: &str) -> Node {
        let h: Node = Node::U32(crate::difficulty::saved_flags::hash(name));
        y.root.get("Data").and_then(|d| d.get("Bool")).and_then(|l| l.as_arr()).unwrap().iter().find(|b| b.get("Hash") == Some(&h)).unwrap().clone()
    }

    fn root() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn name(f: &Flow, a: u16, q: u16, query: bool) -> String {
        let x: &Actor = &f.actors[a as usize];
        format!("{}.{}", x.name, if query { &x.queries[q as usize] } else { &x.actions[q as usize] })
    }

    fn message(k: &Kind) -> Option<String> {
        match k.params()?.get("MessageId") {
            Some(Val::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }

    fn walk(f: &Flow, map: &str, yes: bool) -> Option<(Vec<String>, Option<Cont>)> {
        walk_known(f, map, yes, false)
    }

    fn walk_known(f: &Flow, map: &str, yes: bool, known: bool) -> Option<(Vec<String>, Option<Cont>)> {
        let mut i: u16 = f.entries.iter().find(|e| e.name == "Talk")?.main;
        let mut said: Vec<String> = Vec::new();
        for _ in 0..200 {
            if i == NONE {
                return Some((said, None));
            }
            let e: &Event = f.events.get(i as usize)?;
            if let Some(m) = message(&e.kind) {
                said.push(m);
            }
            match &e.kind {
                Kind::Switch { actor, query, cases, params } => {
                    let q: String = name(f, *actor, *query, true);
                    let pick: usize = match q.as_str() {
                        "GameDataActor.EventQueryIsGameDataString64" => {
                            let c: &Cont = params.as_ref()?;
                            if c.get("Value") == Some(&Val::Str(map.to_string())) { 0 } else { 1 }
                        }
                        "GameSystemActor.EventQueryTalkChoice2" => {
                            said.push(ASKED.to_string());
                            if yes { 0 } else { 1 }
                        }
                        "GameDataActor.EventQueryHavePlayedEvent" | "GameDataActor.EventQueryIsGameDataBool" => if known { 0 } else { 1 },
                        _ => return None,
                    };
                    i = cases.iter().find(|c| c.val as usize == pick)?.ev;
                }
                Kind::Action { next, actor, act, params } => {
                    match name(f, *actor, *act, false).as_str() {
                        "GameSystemActor.EventReserveBancChange" => return Some((said, params.clone())),
                        "GameDataActor.EventTriggerSetGameDataBool" => {
                            let c: &Cont = params.as_ref()?;
                            if let Some(Val::Str(flag)) = c.get("GameDataName")
                                && FLAGS.contains(&flag.as_str())
                            {
                                assert_eq!((c.get("Index"), c.get("Value")), (Some(&Val::Int(-1)), Some(&Val::Bool(TRUE))));
                                said.push(flag.clone());
                            }
                        }
                        "EventSystemActor.EventTransition" => {
                            if let Some(Val::Str(scene)) = params.as_ref()?.get("EventName") {
                                said.push(scene.clone());
                            }
                        }
                        _ => {}
                    }
                    i = *next;
                }
                Kind::Sub { next, .. } => i = *next,
                _ => return None,
            }
        }
        None
    }

    #[test]
    fn the_table_names_each_ride_once_and_the_setting_is_a_new_number() {
        for (i, r) in RIDES.iter().enumerate() {
            assert_eq!(RIDES.iter().filter(|x| x.name == r.name).count(), 1);
            assert!(r.map.starts_with(r.dir) && r.map.ends_with("_Child"));
            assert!(label(i).starts_with(LABEL));
        }
        assert_eq!(RIDES[0].at, KAKARIKO_SPOT);
        assert_eq!(NUM, 153);
        for f in [FILE, LAKE_FILE, LAKE_LOGIC] {
            assert!(files().contains(&f.to_string()), "{f}");
        }
        assert!(!files().contains(&LIST.to_string()));
        assert!(!files().contains(&SETTING_TABLE.to_string()) && !files().contains(&ANALYZED_TABLE.to_string()));
        assert_eq!(files().len(), 10);
        assert_eq!(RIDES.map(|r| r.exit_demo), [Some(KAKARIKO), Some(ZORA), Some(MARKET)]);
        assert_eq!(RIDES.map(|r| (r.exit_demo, r.map, r.at)), owl_exit::EXITS.map(|x| (Some(x.name), x.map, x.at)));
        assert_eq!(RIDES.map(|r| (r.land_demo, r.to, r.land)), owl_land::LANDINGS.map(|x| (Some(x.name), x.map, x.at)));
    }

    #[test]
    fn each_stop_flies_to_the_next_and_is_unlocked_by_the_owl_it_flies_to() {
        let stops: Vec<(&str, &str, &str, Option<&str>)> = RIDES.iter().map(|r| (r.map, r.to, r.needs, r.marks)).collect();
        assert_eq!(stops, vec![
            ("KakarikoVillage_Child", "ZoraFountain_Child", FOUNTAIN_FLAG, None),
            ("ZoraFountain_Child", "HyruleField_Child", LAKE_FLAG, Some(FOUNTAIN_FLAG)),
            ("HyruleField_Child", "DeathMountainTrail_Child", DMT_FLAG, None),
        ]);
        for flag in FLAGS {
            assert!(flag.starts_with(crate::difficulty::saved_flags::PREFIX));
            assert_eq!(RIDES.iter().filter(|r| r.needs == flag).count(), 1);
        }
        assert_eq!(RIDES.map(|r| r.land), [FOUNTAIN_AT, LAKE_AT, TRAIL_AT]);
    }

    #[test]
    fn the_questions_highlight_the_place_and_fit_two_lines() {
        for (r, place) in RIDES.iter().zip(["Zora's Fountain", "Lake Hylia", "Death Mountain"]) {
            assert!(r.ask.starts_with(&format!("{{3.0:0f0100}}Hoo hoo, care for a flight to {{0.3:0000}}{place}{{0.3:ffff}}?{{5.1}}\n")), "{}", r.name);
            let plain: String = r.ask.split('{').map(|s| s.split_once('}').map_or(s, |x| x.1)).collect();
            assert_eq!(plain.lines().count(), 2, "{}", r.name);
            assert!(plain.lines().all(|l| l.chars().count() <= 50), "{plain}");
            assert_eq!(msbt::to_markup(&msbt::from_markup(r.ask).unwrap()), r.ask);
        }
    }

    #[test]
    fn the_owl_flow_offers_every_ride_and_each_path_ends_in_the_games_own_way() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&rf.read(FILE).unwrap()).unwrap();
        let out: Vec<u8> = patch(&raw).unwrap();
        assert!(patch(&out).is_err());
        let b: Bf = Bf::parse(&out).unwrap();
        let f: &Flow = &b.flows[0];
        let mask: usize = named(f, "Event41").unwrap();
        for e in f.entries.iter().filter(|e| e.name == "Talk") {
            for s in &e.subs {
                assert!(matches!(f.events[*s as usize].kind, Kind::Sub { .. }));
            }
        }
        assert!(matches!(f.events[mask].kind, Kind::Sub { .. }));
        for (i, r) in RIDES.iter().enumerate() {
            let mut start: Vec<String> = r.marks.iter().map(|m| m.to_string()).collect();
            start.extend([format!("{MSG_ID}:{}", label(i)), ASKED.to_string()]);
            let (said, to) = walk(f, r.map, true).unwrap();
            assert_eq!(said, [start.clone(), vec![format!("{MSG_ID}:Talk_05")], r.exit_demo.iter().map(|d| d.to_string()).collect()].concat(), "{}", r.name);
            let to: Cont = to.unwrap();
            assert_eq!(to.get("NextBanc"), Some(&Val::Str(r.to.to_string())));
            assert_eq!(to.get("NextStartPos"), Some(&Val::Str(String::new())));
            assert_eq!(to.get("NextPosition"), Some(&Val::Floats(r.land.to_vec())));
            assert_eq!(to.get("NextStartRot"), Some(&Val::Floats(vec![0.0, r.yaw, 0.0])));
            assert_eq!(to.get("BootEventName"), r.land_demo.map(|d| Val::Str(d.to_string())).as_ref());
            let (said, to) = walk(f, r.map, false).unwrap();
            assert_eq!(said, [start, vec![format!("{MSG_ID}:Talk_06")]].concat(), "{}", r.name);
            assert!(to.is_none());
        }
        let start: Vec<String> = vec![DMT_FLAG.to_string(), format!("{MSG_ID}:Talk_04"), ASKED.to_string()];
        let (said, to) = walk(f, "DeathMountainTrail_Child", true).unwrap();
        assert_eq!(said, [start.clone(), vec![format!("{MSG_ID}:Talk_05"), "Dm_DeathMtTrail_0030".to_string()]].concat());
        let to: Cont = to.unwrap();
        assert_eq!(to.get("NextBanc"), Some(&Val::Str("KakarikoVillage_Child".to_string())));
        assert_eq!(to.get("BootEventName"), Some(&Val::Str("Dm_DeathMtTrail_0035".to_string())));
        for (k, v) in &warp(&RIDES[0]).items {
            assert_eq!(to.get(k).map(Val::kind), Some(v.kind()), "{k}");
        }
        let (said, to) = walk(f, "DeathMountainTrail_Child", false).unwrap();
        assert_eq!(said, [start, vec![format!("{MSG_ID}:Talk_06")]].concat());
        assert!(to.is_none());
    }

    #[test]
    fn feat_the_new_flight_starts_by_the_steps_of_the_games_own_flight() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let b: Bf = Bf::parse(&patch(&rf.read_zs(FILE).unwrap()).unwrap()).unwrap();
        let f: &Flow = &b.flows[0];
        let steps = |from: usize| -> Vec<Kind> {
            let mut out: Vec<Kind> = Vec::new();
            let mut i: u16 = from as u16;
            while i != NONE {
                let k: &Kind = &f.events[usize::from(i)].kind;
                if let Kind::Sub { .. } = k {
                    assert!(f.entries.iter().find(|e| e.name == "Talk").unwrap().subs.contains(&i));
                }
                out.push(with_next(k, NONE).unwrap());
                i = k.nexts()[0];
                if out.len() == 5 {
                    break;
                }
            }
            out
        };
        let board: Kind = with_next(&f.events[named(f, "Event15").unwrap()].kind, NONE).unwrap();
        let game: Vec<Kind> = steps(named(f, "Event15").unwrap());
        for name in [KAKARIKO, ZORA, MARKET] {
            let plays = |v: &[Kind]| v.iter().any(|k| k.params().and_then(|p| p.get("EventName")) == Some(&Val::Str(name.to_string())));
            let ours: Vec<Vec<Kind>> = (0..f.events.len()).filter(|i| f.events[*i].name.starts_with(PREFIX) && matches!(f.events[*i].kind, Kind::Action { .. }) && with_next(&f.events[*i].kind, NONE).unwrap() == board).map(steps).filter(|v| plays(v)).collect();
            assert_eq!(ours.len(), 1, "{name}");
            assert_eq!((game.len(), ours[0].len()), (5, 5));
            assert_eq!(game[..3], ours[0][..3]);
            let mut scene: Kind = game[3].clone();
            for (k, v) in &mut scene.params_mut().unwrap().items {
                if k == "EventName" {
                    *v = Val::Str(name.to_string());
                }
            }
            assert_eq!(scene, ours[0][3]);
        }
    }

    #[test]
    fn the_lake_owl_sets_his_flag_first_and_then_talks_as_in_the_game() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&rf.read(LAKE_FILE).unwrap()).unwrap();
        let out: Vec<u8> = patch_lake(&raw).unwrap();
        assert!(patch_lake(&out).is_err());
        let (was, now): (Bf, Bf) = (Bf::parse(&raw).unwrap(), Bf::parse(&out).unwrap());
        let (a, b): (&Flow, &Flow) = (&was.flows[0], &now.flows[0]);
        assert_eq!(b.events.len(), a.events.len() + 1);
        assert_eq!(&b.events[..a.events.len()], &a.events[..]);
        let talk = |f: &Flow| f.entries.iter().find(|e| e.name == "Talk").unwrap().clone();
        assert_eq!(talk(a).subs, talk(b).subs);
        assert_eq!(b.events[talk(b).main as usize].kind.nexts(), vec![talk(a).main]);
        for known in [false, true] {
            for yes in [false, true] {
                let (before, _) = walk_known(a, "HyruleField_Child", yes, known).unwrap();
                let (after, _) = walk_known(b, "HyruleField_Child", yes, known).unwrap();
                assert_eq!(after, [vec![LAKE_FLAG.to_string()], before.clone()].concat());
                assert!(before.contains(&ASKED.to_string()));
                assert_eq!(before.iter().any(|s| s == "Dm_LakeHrl_0011"), yes);
            }
        }
    }

    #[test]
    fn the_flags_join_a_list_another_feature_already_edited() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let other: Out = edit_zs(&mut rf, &none, LIST, |raw| register_list(raw, &[OTHER])).unwrap();
        let worked: Vec<u8> = other.z.clone();
        let from_work = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(worked.clone()) } else { None } };
        let old: usize = other.old;
        let mut staged: Vec<Out> = vec![other];
        stage(&mut rf, &none, &mut staged).unwrap();
        assert_eq!(staged[0].old, old);
        let mut fresh_outs: Vec<Out> = Vec::new();
        stage(&mut rf, &from_work, &mut fresh_outs).unwrap();
        let vanilla: Byml = rf.read_byml(LIST).unwrap();
        for outs in [&staged, &fresh_outs] {
            let y: Byml = list_of(&mut rf, outs);
            for flag in [&FLAGS, PLAYED, &[OTHER]].concat() {
                assert!(has(&y, flag) && !has(&vanilla, flag), "{flag}");
                assert_eq!(row(&y, flag).get("DefaultValue"), Some(&Node::Bool(false)));
            }
        }
    }

    #[test]
    fn the_maps_keep_the_two_owls_and_gain_the_three_locked_ones() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage_maps(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), 4);
        for o in &outs {
            let was: Byml = rf.read_byml(&o.path).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let owls = |y: &Byml| -> Vec<Node> { y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().filter(|a| a.get("Gyaml").and_then(|g| g.as_str()).is_some_and(|g| STAY_OWLS.contains(&g))).cloned().collect() };
            assert_eq!(owls(&was).len(), STAY.iter().filter(|(d, m)| file(d, m) == o.path).count());
            for a in owls(&was) {
                let trail: bool = a.get("Gyaml").and_then(|g| g.as_str()) == Some(OWL);
                assert_eq!(a.get(PRESENCE).unwrap().get("IsCheckLazy"), Some(&Node::Bool(trail)), "{}", o.path);
            }
            let ride: Option<&Ride> = RIDES.iter().find(|r| file(r.dir, r.map) == o.path);
            let locked: Vec<Node> = owls(&now).into_iter().filter(|a| a.get(PRESENCE).is_some()).collect();
            let extra: usize = owls(&now).len() - owls(&was).len();
            assert_eq!(extra, usize::from(ride.is_some()));
            assert_eq!(locked.len(), extra);
            if let Some(r) = ride {
                assert_eq!(locked[0].get(PRESENCE), Some(&presence(r.needs, true, false)));
                assert_eq!(locked[0].get("Gyaml").and_then(|g| g.as_str()), Some(OWL));
                assert_eq!(locked[0].get("Translate"), actor(OWL, 1, r.at, euler(0.0, r.turn)).get("Translate"));
                assert_eq!(locked[0].get("Rotate"), actor(OWL, 1, r.at, euler(0.0, r.turn)).get("Rotate"));
            }
            assert_eq!(now.root.get("Actors").and_then(|a| a.as_arr()).unwrap().len(), was.root.get("Actors").and_then(|a| a.as_arr()).unwrap().len() + extra);
        }
    }

    #[test]
    fn the_lake_logic_reads_another_flag_and_nothing_else_changes() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(LAKE_LOGIC).unwrap();
        let out: Vec<u8> = lake_logic(&raw).unwrap();
        assert!(lake_logic(&out).is_err());
        let (a, b): (Ainb, Ainb) = (Ainb::parse(&raw).unwrap(), Ainb::parse(&out).unwrap());
        assert_eq!(a.els, b.els);
        let reads = |x: &Ainb| -> Vec<String> { x.find_els(LAKE_ELEMENT).into_iter().filter_map(|i| x.in_str(i, LAKE_READ).map(|s| s.to_string())).collect() };
        let (before, after): (Vec<String>, Vec<String>) = (reads(&a), reads(&b));
        assert_eq!(before.len(), after.len());
        assert!(before.contains(&LEFT.to_string()) && !after.contains(&LEFT.to_string()) && after.contains(&NEVER.to_string()));
        assert_eq!(before.iter().zip(&after).filter(|(x, y)| x != y).count(), 1);
    }

    #[test]
    fn the_game_builds_with_the_owls_and_without() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let off: Vec<Out> = crate::qol::stage(&mut rf, &Opts::default(), &none).unwrap();
        assert!(off.iter().all(|o| !files().contains(&o.path)));
        let on: Vec<Out> = crate::qol::stage(&mut rf, &Opts { owls: true, ..Opts::default() }, &none).unwrap();
        for f in files() {
            assert!(on.iter().any(|o| o.path == f), "{f} not staged");
        }
        let langs: usize = crate::hints::languages(&rf).unwrap().len();
        let clones: Vec<String> = [owl_exit::clones(), owl_land::clones()].concat();
        assert!(off.iter().all(|o| !clones.contains(&o.path)) && clones.iter().all(|c| on.iter().any(|o| o.path == *c)));
        assert_eq!(on.len() - off.len(), files().len() + 3 + clones.len() + langs);
        let alone: Byml = list_of(&mut rf, &on);
        assert!(FLAGS.iter().all(|f| has(&alone, f)));
        let both: Vec<Out> = crate::qol::stage(&mut rf, &Opts { owls: true, navi: Mode::Everywhere, ..Opts::default() }, &none).unwrap();
        let joined: Byml = list_of(&mut rf, &both);
        assert!(FLAGS.iter().all(|f| has(&joined, f)));
        for early in EARLY {
            assert_eq!(row(&joined, early).get("DefaultValue"), Some(&Node::Bool(true)), "{early}");
        }
        let mut paths: Vec<&String> = both.iter().map(|o| &o.path).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), both.len());
        for l in crate::hints::languages(&rf).unwrap() {
            let o: &Out = both.iter().find(|o| o.path == l).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let owl: Msbt = msbt::parse(&sarc::get(&es, MSG).unwrap().data).unwrap();
            let navi: Msbt = msbt::parse(&sarc::get(&es, crate::qol::navi_return::MSG).unwrap().data).unwrap();
            assert!((0..RIDES.len()).all(|i| owl.find(&label(i)).is_some()) && navi.find(crate::qol::navi_return::ASK_CHILD).is_some(), "{l}");
        }
    }
}
