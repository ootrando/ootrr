use std::f32::consts::PI;

use crate::ainb::Ainb;
use crate::bfevfl::flow::{Event, NONE};
use crate::bfevfl::{Actor, Bf, Case, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, euler, fresh, list};
use crate::error::{Error, Res};
use crate::flow_locations::dict_id;
use crate::msbt::{self, Msbt};
use crate::qol::navi_return::CURRENT;
use crate::qol::{edit_plain, edit_zs, Have};
use crate::romfs::Romfs;
use crate::sarc;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const SETTING: &str = "town_owls";
pub const NUM: u16 = 751;
pub const OLD: (u16, &str) = (153, "owl_warps");
pub const FILE: &str = "Event/EventFlow/Npc_Kaepora_DeathMountainTrail.bfevfl.zs";
pub const FLOW: &str = "Npc_Kaepora_DeathMountainTrail";
pub const MSG: &str = "EventFlowMsg/Npc_Kaepora_DeathMountainTrail.msbt";
pub const MSG_ID: &str = "EventFlowMsg/Npc_Kaepora_DeathMountainTrail";
pub const OWL: &str = "Npc_Kaepora_DeathMountainTrail";
pub const LAKE_OWL: &str = "Npc_Kaepora_LakeHylia";
pub const PRESENCE: &str = "Presence";
pub const SEED: &str = "ootrr owl warps";
pub const PREFIX: &str = "OOTRROwl";
pub const NOTE: &str = "The owls on the Death Mountain Trail and at Lake Hylia stay for the whole game. A new owl stands in Kokiri Forest, Hyrule Castle Town, Kakariko Village, Goron City, Zora's Domain and outside the Lake Hylia laboratory. Talking to one marks that place, and each owl takes you to the other marked places of your current age. Partly tested in the game.";

pub const KOKIRI_SPOT: [f32; 3] = [-77.51, 115.41, -41.68];
pub const KOKIRI_TURN: f32 = 0.84;

pub const MARKET_SPOT: [f32; 3] = [-5.5, 102.10, 58.5];
pub const MARKET_TURN: f32 = 2.84;
pub const MARKET_KID_SPOT: [f32; 3] = [-9.4, 102.10, 56.0];
pub const MARKET_KID_TURN: f32 = std::f32::consts::PI;

pub const GORON_SPOT: [f32; 3] = [-1.0, 116.00, 32.0];
pub const GORON_TURN: f32 = 0.69;

pub const LAKE_SPOT: [f32; 3] = [-167.5, 137.75, 408.0];
pub const LAKE_TURN: f32 = -1.256;
pub const LAKE_START: &str = "OOTRR_LakeHylia_Owl";
pub const LAKE_LAND: [f32; 3] = [-171.43, 137.75, 409.28];
pub const LAKE_LAND_TURN: f32 = 108.0;

pub const SEEN: &str = "OOTRR_OwlSeen.";

pub fn seen_flags() -> Vec<String> {
    TOWNS.iter().flat_map(|t| t.flags.iter().map(|f| f.to_string())).collect()
}

pub const SET_BOOL: &str = "EventTriggerSetGameDataBool";
const TRUE: u32 = 0x8000_0001;

pub const AHEAD: f32 = 3.0;
pub const SIDE: f32 = 3.0;
pub const START_POS: &str = "StartPos";
pub const SPOTS_VAR: &str = "OOTRR_OWL_SPOTS";

pub const PROMPT: &str = "OOTRR_Owl_Where";
pub const WHERE: &str = "{3.0:0f0000}I can carry you to any place you have been.\n{5.0}Where shall we go?";
pub const FIRST_ID: i32 = 8810;
pub const LEAVE_ID: i32 = 8820;
pub const MORE_ID: i32 = 8821;
pub const LEAVE: &str = "Never mind";
pub const MORE: &str = "More...";
pub const MAX: usize = 5;
pub const NEVER_ID: i32 = 0;
pub const ZERO_MSG: &str = "0000";
pub const YES_ID: i32 = 8822;
pub const FIT: usize = MAX - 1;
pub const PAGE: usize = MAX - 2;

pub fn town_id(i: usize) -> i32 {
    FIRST_ID + i as i32
}

pub const STAY: [(&str, &str); 2] = [("DeathMountainTrail", "DeathMountainTrail_Child"), ("HyruleField", "HyruleField_Child")];
pub const LAKE_LOGIC: &str = "Logic/HyruleField_LakeHylia_Child_Prefab_32f1.logic.module.ainb";
pub const LAKE_READ: &str = "GameDataNameBool";
pub const LAKE_ELEMENT: &str = "HoldGameDataGetBoolSimple";
pub const LEFT: &str = "HavePlayedEvent.Dm_TimeTemple_0086";
pub const NEVER: &str = "HavePlayedEvent.Dm_Ending_0000";
const STR: usize = 3;
pub const STAY_OWLS: [&str; 2] = [OWL, LAKE_OWL];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Fixed([f32; 3], f32),
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub map: &'static str,
    pub start: &'static str,
    pub alt: Option<(&'static str, &'static str)>,
    pub spot: Spot,
}

impl Site {
    pub fn maps(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = vec![self.map];
        if let Some((_, m)) = self.alt {
            v.push(m);
        }
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Town {
    pub name: &'static str,
    pub dir: &'static str,
    pub flags: [&'static str; 2],
    pub kid: Site,
    pub grown: Site,
}

impl Town {
    pub fn site(&self, adult: bool) -> &Site {
        if adult { &self.grown } else { &self.kid }
    }
}

const fn site(map: &'static str, start: &'static str) -> Site {
    Site { map, start, alt: None, spot: Spot::Beside }
}

pub const TOWNS: [Town; 6] = [
    Town {
        name: "Kokiri Forest",
        dir: "KokiriForest",
        flags: ["OOTRR_OwlSeen.KokiriForest_Child", "OOTRR_OwlSeen.KokiriForest_Adult"],
        kid: Site { map: "KokiriForest_Child", start: "LostWoodBridge_FrontOfHyruleField", alt: None, spot: Spot::Fixed(KOKIRI_SPOT, KOKIRI_TURN) },
        grown: Site { map: "KokiriForest_Adult", start: "LostWoodBridge_FrontOfHyruleField", alt: None, spot: Spot::Fixed(KOKIRI_SPOT, KOKIRI_TURN) },
    },
    Town {
        name: "Hyrule Castle Town",
        dir: "Market",
        flags: ["OOTRR_OwlSeen.Market_Child", "OOTRR_OwlSeen.Market_Adult"],
        kid: Site { map: "Market_Child", start: "Market_Entrance", alt: None, spot: Spot::Fixed(MARKET_KID_SPOT, MARKET_KID_TURN) },
        grown: Site { map: "Market_Adult", start: "Market_Entrance", alt: None, spot: Spot::Fixed(MARKET_SPOT, MARKET_TURN) },
    },
    Town {
        name: "Kakariko Village",
        dir: "KakarikoVillage",
        flags: ["OOTRR_OwlSeen.KakarikoVillage_Child", "OOTRR_OwlSeen.KakarikoVillage_Adult"],
        kid: site("KakarikoVillage_Child", "KakarikoVillage_Entrance"),
        grown: Site { map: "KakarikoVillage_Adult", start: "KakarikoVillage_Entrance", alt: Some(("Sequence_IsAlternative_KakarikoAdult", "KakarikoVillage_Adult_Alternative")), spot: Spot::Beside },
    },
    Town {
        name: "Goron City",
        dir: "GoronCity",
        flags: ["OOTRR_OwlSeen.GoronCity_Child", "OOTRR_OwlSeen.GoronCity_Adult"],
        kid: Site { map: "GoronCity_Child", start: "GoronCity_MountainTrailSide", alt: None, spot: Spot::Fixed(GORON_SPOT, GORON_TURN) },
        grown: Site { map: "GoronCity_Adult", start: "GoronCity_MountainTrailSide", alt: None, spot: Spot::Fixed(GORON_SPOT, GORON_TURN) },
    },
    Town {
        name: "Zora's Domain",
        dir: "ZoraDomain",
        flags: ["OOTRR_OwlSeen.ZoraDomain_Child", "OOTRR_OwlSeen.ZoraDomain_Adult"],
        kid: site("ZoraDomain_Child", "ZoraDomain_FromZoraRiver"),
        grown: Site { map: "ZoraDomain_Adult", start: "ZoraDomain_FromZoraRiver", alt: Some(("Sequence_IsAlternative_ZoraDomainAdult", "ZoraDomain_Adult_Alternative")), spot: Spot::Beside },
    },
    Town {
        name: "Lake Hylia",
        dir: "HyruleField",
        flags: ["OOTRR_OwlSeen.LakeHylia_Child", "OOTRR_OwlSeen.LakeHylia_Adult"],
        kid: Site { map: "HyruleField_Child", start: LAKE_START, alt: None, spot: Spot::Fixed(LAKE_SPOT, LAKE_TURN) },
        grown: Site { map: "HyruleField_Adult", start: LAKE_START, alt: None, spot: Spot::Fixed(LAKE_SPOT, LAKE_TURN) },
    },
];

pub fn owl_maps() -> Vec<(&'static str, Town, Site)> {
    let mut out: Vec<(&'static str, Town, Site)> = Vec::new();
    for t in TOWNS {
        for adult in [false, true] {
            let s: Site = *t.site(adult);
            for m in s.maps() {
                out.push((m, t, s));
            }
        }
    }
    out
}

pub fn file(dir: &str, map: &str) -> String {
    format!("Banc/{dir}/{map}_Static.bcett.byml.zs")
}

pub fn dynamic(dir: &str, map: &str) -> String {
    format!("Banc/{dir}/{map}_Dynamic.bcett.byml.zs")
}

pub fn files() -> Vec<String> {
    let mut out: Vec<String> = vec![FILE.to_string(), LAKE_LOGIC.to_string()];
    for (d, m) in STAY {
        out.push(file(d, m));
    }
    for (m, t, _) in owl_maps() {
        let f: String = file(t.dir, m);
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

fn num(n: &Node) -> Option<f32> {
    match n {
        Node::F32(v) => Some(*v),
        Node::F64(v) => Some(*v as f32),
        Node::I32(v) => Some(*v as f32),
        _ => None,
    }
}

fn vec3(n: Option<&Node>) -> Option<[f32; 3]> {
    let a: &[Node] = n?.as_arr()?;
    Some([num(a.first()?)?, num(a.get(1)?)?, num(a.get(2)?)?])
}

pub fn arrival(root: &Node, start: &str) -> Option<([f32; 3], f32)> {
    let acts: &[Node] = root.get("Actors")?.as_arr()?;
    let a: &Node = acts.iter().find(|a| a.get("Gyaml").and_then(|g| g.as_str()) == Some(START_POS) && a.get("Name").and_then(|n| n.as_str()) == Some(start))?;
    let at: [f32; 3] = vec3(a.get("Translate"))?;
    let yaw: f32 = vec3(a.get("Rotate")).map_or(0.0, |r| r[1]);
    Some((at, yaw))
}

pub fn beside_by(at: [f32; 3], yaw: f32, ahead: f32, side: f32) -> ([f32; 3], f32) {
    let (s, c): (f32, f32) = yaw.sin_cos();
    ([at[0] + s * ahead + c * side, at[1], at[2] + c * ahead - s * side], yaw + PI)
}

pub fn beside(at: [f32; 3], yaw: f32) -> ([f32; 3], f32) {
    beside_by(at, yaw, AHEAD, SIDE)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Abs([f32; 3], f32),
    Near { start: String, ahead: f32, side: f32, turn: f32 },
}

pub fn parse_spots(text: &str) -> Res<Vec<(String, Place)>> {
    let mut out: Vec<(String, Place)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line: &str = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        let bad = || Error::Msg(format!("owl spots line {}: `{line}` is not `<Map> abs X Y Z [turn]` or `<Map> near <StartPos> [ahead side [turn]]`", n + 1));
        let at = |i: usize| -> Res<Option<f32>> {
            match w.get(i) {
                None => Ok(None),
                Some(s) => s.parse::<f32>().ok().filter(|v| v.is_finite()).map(Some).ok_or_else(bad),
            }
        };
        let map: &str = w.first().copied().ok_or_else(bad)?;
        if !owl_maps().iter().any(|(m, _, _)| *m == map) {
            let known: Vec<&str> = owl_maps().iter().map(|(m, _, _)| *m).collect();
            return Err(Error::Msg(format!("owl spots line {}: {map} is not a town with an owl ({})", n + 1, known.join(", "))));
        }
        let place: Place = match w.get(1).copied() {
            Some("abs") => {
                if w.len() < 5 || w.len() > 6 {
                    return Err(bad());
                }
                Place::Abs([at(2)?.ok_or_else(bad)?, at(3)?.ok_or_else(bad)?, at(4)?.ok_or_else(bad)?], at(5)?.unwrap_or(0.0).to_radians())
            }
            Some("near") => {
                if w.len() < 3 || w.len() > 6 {
                    return Err(bad());
                }
                Place::Near { start: w[2].to_string(), ahead: at(3)?.unwrap_or(AHEAD), side: at(4)?.unwrap_or(SIDE), turn: at(5)?.unwrap_or(0.0).to_radians() }
            }
            _ => return Err(bad()),
        };
        out.push((map.to_string(), place));
    }
    Ok(out)
}

pub fn spots() -> Res<Vec<(String, Place)>> {
    match std::env::var_os(SPOTS_VAR) {
        None => Ok(Vec::new()),
        Some(p) => {
            let text: String = std::fs::read_to_string(&p).map_err(|e| Error::Msg(format!("owl spots: could not read {}: {e}", p.to_string_lossy())))?;
            parse_spots(&text)
        }
    }
}

pub fn spot(map: &str, site: &Site, y: &Byml, land: &Byml, over: &[(String, Place)]) -> Res<([f32; 3], f32)> {
    let find = |start: &str| -> Res<([f32; 3], f32)> {
        arrival(&y.root, start).or_else(|| arrival(&land.root, start)).ok_or_else(|| Error::Msg(format!("owl warps: {map} has no StartPos named {start}, so its owl has nowhere to stand; give the town a spot")))
    };
    match over.iter().rev().find(|(m, _)| m == map).map(|(_, p)| p) {
        Some(Place::Abs(at, turn)) => Ok((*at, *turn)),
        Some(Place::Near { start, ahead, side, turn }) => {
            let (at, yaw): ([f32; 3], f32) = find(start)?;
            let (o, face): ([f32; 3], f32) = beside_by(at, yaw, *ahead, *side);
            Ok((o, face + turn))
        }
        None => match site.spot {
            Spot::Fixed(at, turn) => Ok((at, turn)),
            Spot::Beside => {
                let (at, yaw): ([f32; 3], f32) = find(site.start)?;
                Ok(beside(at, yaw))
            }
        },
    }
}

pub const MARKER: &str = "Obj_Rupee_Gold";
pub const MARKER_UP: f32 = 2.7;

fn unless(flag: &str) -> Node {
    Node::Map(vec![("FlagName".to_string(), Node::Str(flag.to_string())), ("IsCheckLazy".to_string(), Node::Bool(false)), ("IsNegation".to_string(), Node::Bool(true))])
}

pub fn place(y: &mut Byml, land: &Byml, map: &str, site: &Site, seen: Option<&str>, raws: &[&[u8]], over: &[(String, Place)]) -> Res<()> {
    let (at, turn): ([f32; 3], f32) = spot(map, site, y, land, over)?;
    eprintln!("owl in {map}: stands at [{:.2}, {:.2}, {:.2}] facing {:.0} degrees", at[0], at[1], at[2], euler(0.0, turn)[1].to_degrees());
    let h: u64 = fresh(raws, &format!("{SEED} {map}"));
    let a: Node = actor(OWL, h, at, euler(0.0, turn));
    list(y, "Actors")?.push(a);
    if let Some(flag) = seen {
        let hm: u64 = fresh(raws, &format!("{SEED} {map} marker"));
        let mut m: Node = actor(MARKER, hm, [at[0], at[1] + MARKER_UP, at[2]], [0.0, 0.0, 0.0]);
        m.set(PRESENCE, unless(flag));
        list(y, "Actors")?.push(m);
    }
    Ok(())
}

fn map_out(rf: &mut Romfs, have: Have, dir: &str, map: &str, f: impl FnOnce(&mut Byml, &Byml, &[&[u8]]) -> Res<()>) -> Res<Out> {
    let p: String = file(dir, map);
    let z: Vec<u8> = source(rf, have, &p)?;
    let dict: u32 = dict_id(&z).unwrap_or(BANC_DICT);
    let raw: Vec<u8> = rf.zs.decompress(&z)?;
    let land: Vec<u8> = rf.zs.decompress(&source(rf, have, &dynamic(dir, map))?)?;
    let mut y: Byml = Byml::parse(&raw)?;
    let ly: Byml = Byml::parse(&land)?;
    f(&mut y, &ly, &[&raw, &land])?;
    let bytes: Vec<u8> = y.write()?;
    Ok(Out { path: p, old: raw.len(), new: bytes.len(), z: zs::compress_raw(&bytes, Some(dict))? })
}

pub fn stage_maps(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let over: Vec<(String, Place)> = spots()?;
    let mut outs: Vec<Out> = Vec::new();
    let mut dirs: Vec<(&str, &str)> = STAY.to_vec();
    let owls: Vec<(&'static str, Town, Site)> = owl_maps();
    for (m, t, _) in &owls {
        if !dirs.contains(&(t.dir, *m)) {
            dirs.push((t.dir, *m));
        }
    }
    for (dir, map) in dirs {
        let stays: bool = STAY.contains(&(dir, map));
        let here: Vec<(Site, &str)> = owls.iter().filter(|(m, t, _)| t.dir == dir && *m == map).map(|(m, t, s)| (*s, t.flags[usize::from(t.grown.maps().contains(m))])).collect();
        outs.push(map_out(rf, have, dir, map, |y, land, raws| {
            if stays && keep(y)? == 0 {
                return Err(Error::Format("owl warps: the map has no owl with a presence flag, the game files differ"));
            }
            for (s, flag) in &here {
                place(y, land, map, s, Some(flag), raws, &over)?;
            }
            Ok(())
        })?);
    }
    Ok(outs)
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|&x| x != NONE).ok_or(Error::Format("owl warps: too many events in the flow"))
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx(f.events.len())?;
    f.events.push(Event { name: format!("{PREFIX}{i}"), kind });
    Ok(i)
}

fn named(f: &Flow, name: &str) -> Res<usize> {
    f.events.iter().position(|e| e.name == name).ok_or(Error::Format("owl warps: the owl flow differs from the game's"))
}

fn two(yes: u16, no: u16) -> Vec<Case> {
    vec![Case { val: 0, ev: yes }, Case { val: 1, ev: no }]
}

fn member(f: &mut Flow, actor: &str, name: &str, query: bool) -> Res<(u16, u16)> {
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

fn put(c: &mut Cont, key: &str, v: Val) {
    match c.items.iter().position(|(n, _)| n == key) {
        Some(i) => c.items[i].1 = v,
        None => c.items.push((key.to_string(), v)),
    }
}

fn with_menu(k: &Kind, ids: &[i32], to: u16) -> Res<Kind> {
    let mut k: Kind = with_text(k, PROMPT, to)?;
    let Some(p) = k.params_mut() else {
        return Err(Error::Format("owl warps: the owl question has no parameters"));
    };
    put(p, "ChoiceNumber", Val::Int(ids.len() as i32));
    for n in 0..4 {
        put(p, &format!("ChoiceLabel{}", n + 1), Val::Int(ids.get(n).copied().unwrap_or(0)));
    }
    put(p, "ChoiceDefaultNo", Val::Int(0));
    put(p, "ChoiceCancelNo", Val::Int(ids.len() as i32 - 1));
    Ok(k)
}

fn warp(banc: &str, start: &str) -> Cont {
    let items: Vec<(&str, Val)> = vec![
        ("FadePattern", Val::Int(1)),
        ("IsWaitEnd", Val::Bool(1)),
        ("NextPosition", Val::Floats(vec![0.0, 0.0, 0.0])),
        ("NextStartRot", Val::Floats(vec![0.0, 0.0, 0.0])),
        ("BootEventName", Val::Str(String::new())),
        ("IsStartOnEvent", Val::Bool(0)),
        ("NextBanc", Val::Str(banc.to_string())),
        ("NextStartPos", Val::Str(start.to_string())),
        ("EventStarterName", Val::Str(String::new())),
        ("IsItemWarp", Val::Bool(0)),
    ];
    let mut c: Cont = Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() };
    if start == LAKE_START {
        put(&mut c, "NextStartPos", Val::Str(String::new()));
        put(&mut c, "NextPosition", Val::Floats(LAKE_LAND.to_vec()));
        put(&mut c, "NextStartRot", Val::Floats(vec![0.0, LAKE_LAND_TURN, 0.0]));
    }
    c
}

fn string(k: &str, v: &str) -> (String, Val) {
    (k.to_string(), Val::Str(v.to_string()))
}

#[derive(Clone, Copy, Debug)]
enum Opt {
    Town(usize),
    Leave,
    More(u16),
}

struct Menus {
    offer: Kind,
    two: (u16, u16),
    four: (u16, u16),
    eight: (u16, u16),
    seen: (u16, u16),
    decline: u16,
    sure: [Vec<u16>; 2],
}

fn menu(f: &mut Flow, m: &Menus, age: usize, opts: &[Opt]) -> Res<u16> {
    if !(2..=MAX).contains(&opts.len()) {
        return Err(Error::Format("owl warps: a menu holds two to five answers"));
    }
    if opts.len() > 4 && !opts[4..].iter().all(|o| matches!(o, Opt::Leave)) {
        return Err(Error::Format("owl warps: only Never mind can be the fifth answer"));
    }
    let mut ids: Vec<i32> = Vec::new();
    let mut cases: Vec<Case> = Vec::new();
    for (n, o) in opts.iter().enumerate() {
        let (id, ev): (i32, u16) = match *o {
            Opt::Town(i) => (town_id(i), m.sure[age][i]),
            Opt::Leave if n >= 4 => (NEVER_ID, m.decline),
            Opt::Leave => (LEAVE_ID, m.decline),
            Opt::More(p) => (MORE_ID, p),
        };
        ids.push(id);
        cases.push(Case { val: n as u32, ev });
    }
    let (actor, query): (u16, u16) = match opts.len() {
        2 => m.two,
        3 | 4 => m.four,
        _ => m.eight,
    };
    let pick: u16 = push(f, Kind::Switch { actor, query, cases, params: None })?;
    let question: Kind = with_menu(&m.offer, &ids, pick)?;
    push(f, question)
}

fn pages(f: &mut Flow, m: &Menus, age: usize, have: &[usize]) -> Res<u16> {
    if have.len() > FIT {
        let rest: u16 = pages(f, m, age, &have[PAGE..])?;
        let mut o: Vec<Opt> = have[..PAGE].iter().map(|&i| Opt::Town(i)).collect();
        o.push(Opt::More(rest));
        o.push(Opt::Leave);
        return menu(f, m, age, &o);
    }
    let mut o: Vec<Opt> = have.iter().map(|&i| Opt::Town(i)).collect();
    o.push(Opt::Leave);
    menu(f, m, age, &o)
}

fn tree(f: &mut Flow, m: &Menus, age: usize, to: &[usize], been: &mut Vec<usize>) -> Res<u16> {
    let Some((&d, rest)) = to.split_first() else {
        return if been.is_empty() { Ok(m.decline) } else { pages(f, m, age, been) };
    };
    been.push(d);
    let yes: u16 = tree(f, m, age, rest, been)?;
    been.pop();
    let no: u16 = tree(f, m, age, rest, been)?;
    push(f, Kind::Switch { actor: m.seen.0, query: m.seen.1, cases: two(yes, no), params: Some(flag_params(TOWNS[d].flags[age])) })
}

fn flag_params(flag: &str) -> Cont {
    Cont { items: vec![string("GameDataName", flag), ("Index".to_string(), Val::Int(-1))] }
}

pub fn patch_in(f: &mut Flow) -> Res<usize> {
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(Error::Format("owl warps: the owl flow is already edited"));
    }
    let before: usize = f.events.len();
    for e in f.events.iter_mut() {
        let Some(p) = e.kind.params_mut() else { continue };
        let k: i32 = match p.get("ChoiceNumber") {
            Some(Val::Int(k)) => *k,
            _ => 0,
        };
        for j in 1..=k.min(4) {
            let key: String = format!("ChoiceLabel{j}");
            if p.get(&key) == Some(&Val::Int(0)) {
                put(p, &key, Val::Int(YES_ID));
            }
        }
    }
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
    let cur: (u16, u16) = member(f, "GameDataActor", "EventQueryIsGameDataString64", true)?;
    let seen: (u16, u16) = member(f, "GameDataActor", "EventQueryIsGameDataBool", true)?;
    let four: (u16, u16) = member(f, "GameSystemActor", "EventQueryTalkChoice4", true)?;
    let eight: (u16, u16) = member(f, "GameSystemActor", "EventQueryTalkChoice8", true)?;
    let w: (u16, u16) = member(f, "GameSystemActor", "EventReserveBancChange", false)?;
    let mark: (u16, u16) = member(f, "GameDataActor", SET_BOOL, false)?;
    let two_q: (u16, u16) = match &f.events[choice].kind {
        Kind::Switch { actor, query, .. } => (*actor, *query),
        _ => return Err(Error::Format("owl warps: the owl's answer is not a switch")),
    };
    let yes_kind: Kind = f.events[yes].kind.clone();
    let boarding_kind: Kind = f.events[boarding].kind.clone();
    let mut sure: [Vec<u16>; 2] = [Vec::new(), Vec::new()];
    for age in 0..2 {
        for t in TOWNS.iter() {
            let s: &Site = t.site(age == 1);
            let go: u16 = push(f, Kind::Action { next: NONE, actor: w.0, act: w.1, params: Some(warp(s.map, s.start)) })?;
            let after: u16 = match s.alt {
                Some((flag, other)) => {
                    let go_other: u16 = push(f, Kind::Action { next: NONE, actor: w.0, act: w.1, params: Some(warp(other, s.start)) })?;
                    push(f, Kind::Switch { actor: seen.0, query: seen.1, cases: two(go_other, go), params: Some(flag_params(flag)) })?
                }
                None => go,
            };
            let board: u16 = push(f, with_next(&boarding_kind, after)?)?;
            let sy: u16 = push(f, with_next(&yes_kind, board)?)?;
            for e in f.entries.iter_mut().filter(|e| e.name == "Talk") {
                if !e.subs.contains(&sy) {
                    e.subs.push(sy);
                }
            }
            sure[age].push(sy);
        }
    }
    let m: Menus = Menus { offer: f.events[offer].kind.clone(), two: two_q, four, eight, seen, decline: idx(decline)?, sure };
    let mut tail: u16 = idx(offer)?;
    for age in 0..2 {
        for (si, from) in TOWNS.iter().enumerate() {
            let others: Vec<usize> = (0..TOWNS.len()).filter(|&d| d != si).collect();
            let menu: u16 = tree(f, &m, age, &others, &mut Vec::new())?;
            let set: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), string("GameDataName", from.flags[age]), ("Value".to_string(), Val::Bool(TRUE))] };
            let next: u16 = push(f, Kind::Action { next: menu, actor: mark.0, act: mark.1, params: Some(set) })?;
            for map in from.site(age == 1).maps() {
                let here: Cont = Cont { items: vec![("Index".to_string(), Val::Int(-1)), string("GameDataName", CURRENT), string("Value", map)] };
                tail = push(f, Kind::Switch { actor: cur.0, query: cur.1, cases: two(next, tail), params: Some(here) })?;
            }
        }
    }
    match &mut f.events[mask].kind {
        Kind::Sub { next, .. } => *next = tail,
        _ => return Err(Error::Format("owl warps: the owl's mask talk is not a sub call")),
    }
    Ok(f.events.len() - before)
}

pub fn patch_flow(b: &mut Bf) -> Res<usize> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(Error::Format("owl warps: the Death Mountain owl flow is not in the file"))?;
    patch_in(f)
}

pub fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    patch_flow(&mut b)?;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(Error::Format("owl warps: the written flow does not parse back to the edited model"));
    }
    Ok(out)
}

fn add(m: &mut Msbt, name: &str, text: &str) -> Res<()> {
    if m.find(name).is_some() {
        return Err(Error::Msg(format!("owl warps: the owl texts already hold message {name}")));
    }
    m.put_markup(name, text)?;
    Ok(())
}

pub fn apply_text(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let mut m: Msbt = msbt::parse(&sarc::get(&es, MSG).ok_or(Error::Format("owl warps: the language archive has no owl texts"))?.data)?;
    add(&mut m, PROMPT, WHERE)?;
    for (i, t) in TOWNS.iter().enumerate() {
        add(&mut m, &town_id(i).to_string(), t.name)?;
    }
    add(&mut m, &LEAVE_ID.to_string(), LEAVE)?;
    add(&mut m, &MORE_ID.to_string(), MORE)?;
    let yes: Vec<u8> = m.raw(ZERO_MSG).ok_or(Error::Format("owl warps: the owl texts have no answer 0000"))?.to_vec();
    if m.find(&YES_ID.to_string()).is_some() {
        return Err(Error::Msg(format!("owl warps: the owl texts already hold message {YES_ID}")));
    }
    m.add_raw(&YES_ID.to_string(), yes)?;
    m.set_markup(ZERO_MSG, LEAVE)?;
    sarc::set(&mut es, MSG, m.write()?);
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>) -> Res<()> {
    outs.push(edit_zs(rf, have, FILE, patch)?);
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
    use crate::bfevfl::flow::Entry;
    use crate::qol::Opts;

    fn root() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn data(name: &str) -> String {
        std::fs::read_to_string(format!("{}/../../data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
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

    #[derive(Debug)]
    struct Walk {
        said: Vec<String>,
        to: Option<(String, String)>,
        menus: Vec<Vec<i32>>,
        queries: Vec<String>,
    }

    fn walk(f: &Flow, map: &str, been: &[&str], picks: &[usize]) -> Option<Walk> {
        let mut i: u16 = f.entries.iter().find(|e| e.name == "Talk")?.main;
        let mut w: Walk = Walk { said: Vec::new(), to: None, menus: Vec::new(), queries: Vec::new() };
        let mut shown: Vec<i32> = Vec::new();
        for _ in 0..1200 {
            if i == NONE {
                return Some(w);
            }
            let e: &Event = f.events.get(i as usize)?;
            if let Some(m) = message(&e.kind) {
                w.said.push(m);
            }
            if let Some(p) = e.kind.params() {
                if let Some(Val::Int(k)) = p.get("ChoiceNumber") {
                    if *k > 0 {
                        shown = (1..=*k).map(|j| match p.get(&format!("ChoiceLabel{j}")) {
                            Some(Val::Int(v)) => *v,
                            _ => NEVER_ID,
                        }).collect();
                    }
                }
            }
            match &e.kind {
                Kind::Switch { actor, query, cases, params } => {
                    let q: String = name(f, *actor, *query, true);
                    let pick: usize = match q.as_str() {
                        "GameDataActor.EventQueryIsGameDataString64" => {
                            let c: &Cont = params.as_ref()?;
                            if c.get("Value") == Some(&Val::Str(map.to_string())) { 0 } else { 1 }
                        }
                        "GameDataActor.EventQueryIsGameDataBool" => {
                            let c: &Cont = params.as_ref()?;
                            match c.get("GameDataName") {
                                Some(Val::Str(s)) if been.contains(&s.as_str()) => 0,
                                Some(Val::Str(_)) => 1,
                                _ => return None,
                            }
                        }
                        "GameSystemActor.EventQueryTalkChoice2" | "GameSystemActor.EventQueryTalkChoice4" | "GameSystemActor.EventQueryTalkChoice8" => {
                            let n: usize = w.menus.len();
                            w.menus.push(shown.clone());
                            w.queries.push(q.clone());
                            let p: usize = picks.get(n).copied().unwrap_or(shown.len().checked_sub(1)?);
                            if p >= shown.len() {
                                return None;
                            }
                            p
                        }
                        _ => return None,
                    };
                    i = cases.iter().find(|c| c.val as usize == pick)?.ev;
                }
                Kind::Action { next, actor, act, params } => {
                    if name(f, *actor, *act, false) == "GameSystemActor.EventReserveBancChange" {
                        let c: &Cont = params.as_ref()?;
                        let s = |k: &str| match c.get(k) {
                            Some(Val::Str(s)) => s.clone(),
                            _ => String::new(),
                        };
                        w.to = Some((s("NextBanc"), s("NextStartPos")));
                        return Some(w);
                    }
                    i = *next;
                }
                Kind::Sub { next, .. } => i = *next,
                _ => return None,
            }
        }
        None
    }

    fn actor_of(name: &str, actions: &[&str], queries: &[&str]) -> Actor {
        Actor { name: name.to_string(), sub: String::new(), arg: String::new(), actions: actions.iter().map(|s| s.to_string()).collect(), queries: queries.iter().map(|s| s.to_string()).collect(), params: None, ep: 0, cut: 0 }
    }

    fn event(name: &str, kind: Kind) -> Event {
        Event { name: name.to_string(), kind }
    }

    fn talk(text: &str, next: u16, yes_no: bool) -> Kind {
        let mut items: Vec<(String, Val)> = vec![("MessageId".to_string(), Val::Str(format!("{MSG_ID}:{text}")))];
        if yes_no {
            items.push(("ChoiceNumber".to_string(), Val::Int(2)));
            items.push(("ChoiceLabel1".to_string(), Val::Int(9998)));
            items.push(("ChoiceLabel2".to_string(), Val::Int(9999)));
            items.push(("ChoiceLabel3".to_string(), Val::Int(0)));
            items.push(("ChoiceLabel4".to_string(), Val::Int(0)));
            items.push(("ChoiceDefaultNo".to_string(), Val::Int(0)));
            items.push(("ChoiceCancelNo".to_string(), Val::Int(1)));
        }
        Kind::Action { next, actor: 2, act: 0, params: Some(Cont { items }) }
    }

    fn vanilla() -> Flow {
        let events: Vec<Event> = vec![
            event("Event0", Kind::Sub { next: 4, params: None, flow: String::new(), entry: "Talk_05".to_string() }),
            event("Event13", talk("Talk_04", 2, true)),
            event("Event14", Kind::Switch { actor: 1, query: 0, cases: two(0, 3), params: None }),
            event("Event54", talk("Talk_06", NONE, false)),
            event("Event15", talk("Talk_boarding", NONE, false)),
            event("Event41", Kind::Sub { next: 1, params: None, flow: String::new(), entry: "Mask_All".to_string() }),
        ];
        Flow {
            name: FLOW.to_string(),
            actors: vec![actor_of("GameDataActor", &[], &["EventQueryIsGameDataString64"]), actor_of("GameSystemActor", &[], &["EventQueryTalkChoice2"]), actor_of(OWL, &["EventTalk"], &[])],
            events,
            entries: vec![Entry { name: "Talk".to_string(), subs: vec![0], vars: Vec::new(), main: 5, pad: 0 }],
        }
    }

    fn ends_with(said: &[String], text: &str) -> bool {
        said.last().is_some_and(|s| s.ends_with(&format!(":{text}")))
    }

    fn ride(t: usize, adult: bool, alt: bool) -> Option<(String, String)> {
        let s: &Site = TOWNS[t].site(adult);
        let map: &str = if alt { s.alt.unwrap().1 } else { s.map };
        let start: &str = if s.start == LAKE_START { "" } else { s.start };
        Some((map.to_string(), start.to_string()))
    }

    fn all_flags() -> Vec<&'static str> {
        TOWNS.iter().flat_map(|t| t.flags).collect()
    }

    fn check_rides(f: &Flow) {
        let all: Vec<&str> = all_flags();
        for adult in [false, true] {
            for (si, t) in TOWNS.iter().enumerate() {
                for map in t.site(adult).maps() {
                    let others: Vec<usize> = (0..TOWNS.len()).filter(|&d| d != si).collect();
                    for (p, &d) in others.iter().enumerate() {
                        let picks: Vec<usize> = if p < PAGE { vec![p] } else { vec![PAGE, p - PAGE] };
                        let w: Walk = walk(f, map, &all, &picks).unwrap();
                        assert_eq!(w.to, ride(d, adult, false), "{map} to {}", TOWNS[d].name);
                        assert!(w.menus.iter().any(|m| m.contains(&town_id(d))), "{map} does not list {}", TOWNS[d].name);
                        if let Some((flag, _)) = TOWNS[d].site(adult).alt {
                            let mut with: Vec<&str> = all.clone();
                            with.push(flag);
                            let w: Walk = walk(f, map, &with, &picks).unwrap();
                            assert_eq!(w.to, ride(d, adult, true), "{map} to {} once changed", TOWNS[d].name);
                        }
                    }
                    let w: Walk = walk(f, map, &all, &[0]).unwrap();
                    assert!(!w.menus[0].contains(&town_id(si)), "{map} lists itself");
                    let w: Walk = walk(f, map, &all, &[]).unwrap();
                    assert!(w.to.is_none() && ends_with(&w.said, "Talk_06"), "{map} does not say goodbye");
                    let w: Walk = walk(f, map, &[], &[]).unwrap();
                    assert!(w.to.is_none() && w.menus.is_empty() && ends_with(&w.said, "Talk_06"), "{map} offers an unvisited town");
                }
            }
        }
    }

    #[test]
    fn the_table_names_each_town_once_and_the_setting_is_a_new_number() {
        for t in TOWNS.iter() {
            assert_eq!(TOWNS.iter().filter(|x| x.name == t.name).count(), 1);
            assert_eq!(TOWNS.iter().filter(|x| x.flags == t.flags).count(), 1);
            assert_ne!(t.flags[0], t.flags[1]);
            assert!(t.kid.alt.is_none());
            for adult in [false, true] {
                let s: &Site = t.site(adult);
                assert!(s.map.ends_with(if adult { "_Adult" } else { "_Child" }), "{}", s.map);
                for m in s.maps() {
                    assert!(m.starts_with(t.dir));
                    assert_eq!(owl_maps().iter().filter(|(x, _, _)| *x == m).count(), 1, "{m}");
                    assert!(files().contains(&file(t.dir, m)));
                }
                if let Some((_, m)) = s.alt {
                    assert_eq!(m, format!("{}_Alternative", s.map));
                }
            }
        }
        assert_eq!(owl_maps().len(), 2 * TOWNS.len() + 2);
        assert!(town_id(TOWNS.len() - 1) < LEAVE_ID && LEAVE_ID != MORE_ID);
        assert!(WHERE.starts_with("{3.0:0f0000}") && WHERE.contains("{5.0}"));
        assert_eq!(TOWNS[0].kid.spot, Spot::Fixed(KOKIRI_SPOT, KOKIRI_TURN));
        assert_eq!(TOWNS[0].grown.spot, TOWNS[0].kid.spot);
        assert_eq!(TOWNS[2].kid.spot, TOWNS[2].grown.spot);
        assert_eq!(seen_flags().len(), 2 * TOWNS.len());
        for t in TOWNS.iter() {
            assert!(t.flags[0].starts_with(SEEN) && t.flags[0].ends_with("_Child") && t.flags[1] == t.flags[0].replace("_Child", "_Adult"), "{:?}", t.flags);
        }
        assert_eq!(NUM, 751);
        assert!(files().contains(&FILE.to_string()));
        assert_eq!(files().len(), 2 + STAY.len() + owl_maps().len() - 1);
    }

    #[test]
    fn the_flags_and_arrival_points_are_the_games() {
        let flags: String = data("flags.json");
        let entrances: String = data("entrances.json");
        for t in TOWNS {
            for fl in t.flags {
                assert!(!flags.contains(&format!("\"name\":\"{fl}\"")), "{fl} is already a game flag");
            }
            for adult in [false, true] {
                let s: &Site = t.site(adult);
                if let Some((flag, _)) = s.alt {
                    assert!(flags.contains(&format!("\"name\":\"{flag}\"")), "{flag} is not a flag");
                }
                if s.start == LAKE_START {
                    continue;
                }
                let map: String = format!("\"{}\":\"{}\"", if adult { "adult" } else { "child" }, s.map);
                let start: String = format!("\"start\":\"{}\"", s.start);
                assert!(entrances.lines().any(|l| l.contains(&map) && l.contains(&start)), "{} is not an arrival of {}", s.start, s.map);
            }
        }
    }

    fn v3(a: [f32; 3]) -> Node {
        Node::Arr(a.iter().map(|x| Node::F32(*x)).collect())
    }

    #[test]
    fn an_owl_stands_beside_the_arrival_point_and_faces_it() {
        let pos = |name: &str, at: [f32; 3], yaw: f32| {
            let mut a: Node = Node::Map(Vec::new());
            a.set("Gyaml", Node::Str(START_POS.to_string()));
            a.set("Name", Node::Str(name.to_string()));
            a.set("Translate", v3(at));
            a.set("Rotate", v3([0.0, yaw, 0.0]));
            a
        };
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(vec![pos("Other", [9.0, 9.0, 9.0], 1.0), pos("Here", [10.0, 2.0, -4.0], 0.0)]));
        let (at, yaw): ([f32; 3], f32) = arrival(&root, "Here").unwrap();
        assert_eq!((at, yaw), ([10.0, 2.0, -4.0], 0.0));
        assert!(arrival(&root, "Missing").is_none());
        let (o, turn): ([f32; 3], f32) = beside(at, yaw);
        assert_eq!(o[1], at[1]);
        assert!((o[0] - (at[0] + SIDE)).abs() < 1e-4 && (o[2] - (at[2] + AHEAD)).abs() < 1e-4);
        assert!((turn - PI).abs() < 1e-4);
        let (o2, _): ([f32; 3], f32) = beside(at, 1.3);
        let d = |p: [f32; 3]| ((p[0] - at[0]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
        assert!((d(o) - d(o2)).abs() < 1e-4);
        let (o3, _): ([f32; 3], f32) = beside_by(at, 0.0, 5.0, -2.0);
        assert!((o3[0] - (at[0] - 2.0)).abs() < 1e-4 && (o3[2] - (at[2] + 5.0)).abs() < 1e-4);
    }

    #[test]
    fn the_spots_file_moves_an_owl_where_it_says() {
        let text: &str = "# my owls\nMarket_Child abs 12.5 3 -40.25 90   # by the fountain\n\nGoronCity_Child near GoronCity_CraterSide 4 -2 180\nZoraDomain_Child near ZoraDomain_FromZoraRiver\nKakarikoVillage_Adult_Alternative abs 1 2 3\nMarket_Adult near Market_Entrance 1 1\n";
        let s: Vec<(String, Place)> = parse_spots(text).unwrap();
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], ("Market_Child".to_string(), Place::Abs([12.5, 3.0, -40.25], 90f32.to_radians())));
        assert_eq!(s[1].1, Place::Near { start: "GoronCity_CraterSide".to_string(), ahead: 4.0, side: -2.0, turn: 180f32.to_radians() });
        assert_eq!(s[2].1, Place::Near { start: "ZoraDomain_FromZoraRiver".to_string(), ahead: AHEAD, side: SIDE, turn: 0.0 });
        assert_eq!(s[3].0, "KakarikoVillage_Adult_Alternative");
        for bad in ["Nowhere_Child abs 1 2 3", "Market_Child abs 1 2", "Market_Child abs 1 2 x", "Market_Child abs 1 2 3 4 5", "Market_Child near", "Market_Child sideways 1", "Market_Child"] {
            assert!(parse_spots(bad).is_err(), "{bad}");
        }
        assert!(parse_spots("").unwrap().is_empty());
        let start = |n: &str| {
            let mut a: Node = Node::Map(Vec::new());
            a.set("Gyaml", Node::Str(START_POS.to_string()));
            a.set("Name", Node::Str(n.to_string()));
            a.set("Translate", v3([1.0, 2.0, 3.0]));
            a.set("Rotate", v3([0.0, 0.0, 0.0]));
            a
        };
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(vec![start("GoronCity_CraterSide"), start(TOWNS[3].kid.start)]));
        let y: Byml = Byml { root, version: 7, big: false };
        let over: Vec<(String, Place)> = vec![("GoronCity_Child".to_string(), Place::Abs([0.0; 3], 0.0)), s[1].clone()];
        let (at, _): ([f32; 3], f32) = spot("GoronCity_Child", &TOWNS[3].kid, &y, &y, &over).unwrap();
        assert!((at[0] - (1.0 - 2.0)).abs() < 1e-4 && (at[2] - (3.0 + 4.0)).abs() < 1e-4);
        let beside_site: Site = Site { spot: Spot::Beside, ..TOWNS[3].kid };
        assert_eq!(spot("GoronCity_Child", &beside_site, &y, &y, &[]).unwrap().0, beside([1.0, 2.0, 3.0], 0.0).0);
        assert_eq!(spot("GoronCity_Child", &TOWNS[3].kid, &y, &y, &[]).unwrap(), (GORON_SPOT, GORON_TURN));
        assert!(spot("ZoraDomain_Child", &TOWNS[4].kid, &y, &y, &[]).is_err());
        assert_eq!(spot("Market_Adult", &TOWNS[1].grown, &y, &y, &[]).unwrap(), (MARKET_SPOT, MARKET_TURN));
        let kak: &Site = &TOWNS[2].grown;
        assert_eq!(spot("KakarikoVillage_Adult_Alternative", kak, &y, &y, &s).unwrap().0, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn the_flow_patch_shows_a_menu_of_the_visited_towns_and_each_path_ends_in_a_ride_or_a_goodbye() {
        let mut f: Flow = vanilla();
        let n: usize = patch_in(&mut f).unwrap();
        assert!(n > 0 && patch_in(&mut f).is_err());
        let mask: usize = named(&f, "Event41").unwrap();
        assert!(matches!(f.events[mask].kind, Kind::Sub { .. }));
        for e in f.entries.iter().filter(|e| e.name == "Talk") {
            assert_eq!(e.subs.len(), 1 + 2 * TOWNS.len());
            for s in &e.subs {
                assert!(matches!(f.events[*s as usize].kind, Kind::Sub { .. }));
            }
        }
        let mut menus: usize = 0;
        for e in f.events.iter().filter(|e| e.name.starts_with(PREFIX)) {
            let Some(p) = e.kind.params() else { continue };
            let Some(Val::Int(k)) = p.get("ChoiceNumber") else { continue };
            menus += 1;
            assert!((2..=5).contains(k), "{k} answers");
            for j in 1..=4 {
                let Some(Val::Int(v)) = p.get(&format!("ChoiceLabel{j}")) else { panic!("no label {j}") };
                assert_eq!(*v != 0, j <= *k, "label {j} of {k}");
            }
            assert_eq!(p.get("ChoiceCancelNo"), Some(&Val::Int(k - 1)));
            assert_eq!(p.get("ChoiceDefaultNo"), Some(&Val::Int(0)));
            assert!(message(&e.kind).unwrap().ends_with(PROMPT));
        }
        assert!(menus > 0);
        check_rides(&f);
        let kid: Vec<&str> = TOWNS.iter().map(|t| t.flags[0]).collect();
        let w: Walk = walk(&f, TOWNS[2].grown.map, &kid, &[]).unwrap();
        assert!(w.menus.is_empty() && w.to.is_none() && ends_with(&w.said, "Talk_06"));
        let w: Walk = walk(&f, TOWNS[2].kid.map, &kid, &[0]).unwrap();
        assert!(!w.menus.is_empty() && w.to.is_some());
        for t in TOWNS.iter() {
            let sets: usize = f
                .events
                .iter()
                .filter(|e| match &e.kind {
                    Kind::Action { actor, act, params: Some(p), .. } => name(&f, *actor, *act, false) == format!("GameDataActor.{SET_BOOL}") && p.get("GameDataName").is_some_and(|g| t.flags.iter().any(|fl| *g == Val::Str(fl.to_string()))) && p.get("Value") == Some(&Val::Bool(TRUE)),
                    _ => false,
                })
                .count();
            assert_eq!(sets, 2, "{}", t.name);
        }
        let all: Vec<&str> = all_flags();
        let k: &str = TOWNS[2].kid.map;
        let (t0, t1, t3, t4, t5): (i32, i32, i32, i32, i32) = (town_id(0), town_id(1), town_id(3), town_id(4), town_id(5));
        let first: Vec<i32> = vec![t0, t1, t3, MORE_ID, NEVER_ID];
        let w: Walk = walk(&f, k, &all, &[1]).unwrap();
        assert_eq!(w.menus, vec![first.clone()]);
        assert_eq!(w.queries, vec!["GameSystemActor.EventQueryTalkChoice8".to_string()]);
        assert!(w.to == ride(1, false, false) && ends_with(&w.said, "Talk_boarding"));
        let w: Walk = walk(&f, k, &all, &[3, 1]).unwrap();
        assert_eq!(w.menus, vec![first.clone(), vec![t4, t5, LEAVE_ID]]);
        assert_eq!(w.to, ride(5, false, false));
        let w: Walk = walk(&f, k, &all, &[]).unwrap();
        assert!(w.to.is_none() && ends_with(&w.said, "Talk_06") && w.menus.len() == 1);
        let four: Vec<&str> = vec![TOWNS[0].flags[0], TOWNS[1].flags[0], TOWNS[3].flags[0], TOWNS[4].flags[0]];
        let w: Walk = walk(&f, k, &four, &[3]).unwrap();
        assert_eq!(w.menus, vec![vec![t0, t1, t3, t4, NEVER_ID]]);
        assert_eq!(w.to, ride(4, false, false));
        let w: Walk = walk(&f, k, &[TOWNS[1].flags[0], TOWNS[4].flags[0]], &[1]).unwrap();
        assert_eq!(w.menus, vec![vec![t1, t4, LEAVE_ID]]);
        assert_eq!(w.queries, vec!["GameSystemActor.EventQueryTalkChoice4".to_string()]);
        assert_eq!(w.to, ride(4, false, false));
        let w: Walk = walk(&f, k, &[TOWNS[1].flags[0]], &[0]).unwrap();
        assert_eq!(w.menus, vec![vec![t1, LEAVE_ID]]);
        assert_eq!(w.queries, vec!["GameSystemActor.EventQueryTalkChoice2".to_string()]);
        assert_eq!(w.to, ride(1, false, false));
        let a: &str = TOWNS[2].grown.map;
        let w: Walk = walk(&f, a, &all, &[2]).unwrap_or_else(|| panic!("adult walk"));
        assert!(w.to.as_ref().is_some_and(|t| t.0.contains("_Adult")), "{:?}", w.to);
        let w: Walk = walk(&f, TOWNS[2].grown.alt.unwrap().1, &all, &[3, 0]).unwrap();
        assert_eq!(w.to, ride(4, true, false));
        let mut changed: Vec<&str> = all.clone();
        changed.push(TOWNS[4].grown.alt.unwrap().0);
        let w: Walk = walk(&f, TOWNS[2].grown.alt.unwrap().1, &changed, &[3, 0]).unwrap();
        assert_eq!(w.to, ride(4, true, true));
        assert_eq!(w.to.unwrap().0, "ZoraDomain_Adult_Alternative");
        let w: Walk = walk(&f, "DeathMountainTrail_Child", &all, &[0]).unwrap();
        assert!(w.said[0].ends_with(":Talk_04") && w.menus == vec![vec![9998, 9999]] && w.to.is_none());
        let w: Walk = walk(&f, "DeathMountainTrail_Child", &all, &[1]).unwrap();
        assert!(ends_with(&w.said, "Talk_06") && w.to.is_none());
    }

    #[test]
    fn the_owl_flow_offers_every_ride_in_the_game() {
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
        check_rides(f);
        let w: Walk = walk(f, "DeathMountainTrail_Child", &all_flags(), &[0]).unwrap();
        assert!(w.said[0].ends_with(":Talk_04") && w.to.map(|t| t.0) == Some("KakarikoVillage_Child".to_string()));
    }

    #[test]
    fn the_maps_keep_the_two_owls_and_gain_the_new_ones() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage_maps(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), files().len() - 2);
        for o in &outs {
            let was: Byml = rf.read_byml(&o.path).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let owls = |y: &Byml, n: &str| -> Vec<bool> { y.root.get("Actors").and_then(|a| a.as_arr()).unwrap().iter().filter(|a| a.get("Gyaml").and_then(|g| g.as_str()) == Some(n)).map(|a| a.get(PRESENCE).is_some()).collect() };
            for n in STAY_OWLS {
                assert!(owls(&now, n).iter().all(|p| !p));
            }
            let extra: usize = owls(&now, OWL).len() - owls(&was, OWL).len();
            assert_eq!(extra, owl_maps().iter().filter(|(m, t, _)| file(t.dir, m) == o.path).count(), "{}", o.path);
            assert_eq!(now.root.get("Actors").and_then(|a| a.as_arr()).unwrap().len(), was.root.get("Actors").and_then(|a| a.as_arr()).unwrap().len() + 2 * extra, "an owl and its marker each");
        }
    }

    #[test]
    #[ignore]
    fn print_the_towns_for_placing_owls() {
        let Some(root) = root() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (m, t, s) in owl_maps() {
            let st: Byml = rf.read_byml(&file(t.dir, m)).unwrap();
            let dy: Byml = rf.read_byml(&dynamic(t.dir, m)).unwrap();
            println!("== {} ({m})", t.name);
            let (at, turn): ([f32; 3], f32) = spot(m, &s, &st, &dy, &[]).unwrap();
            println!("owl now: [{:.2}, {:.2}, {:.2}] facing {:.0} deg; lands you on {}", at[0], at[1], at[2], turn.to_degrees(), s.start);
            for (label, y) in [("static", &st), ("dynamic", &dy)] {
                for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap() {
                    let g: &str = a.get("Gyaml").and_then(|g| g.as_str()).unwrap_or("");
                    let Some(p) = vec3(a.get("Translate")) else { continue };
                    if g == START_POS {
                        let nm: &str = a.get("Name").and_then(|n| n.as_str()).unwrap_or("?");
                        let yaw: f32 = vec3(a.get("Rotate")).map_or(0.0, |r| r[1]);
                        println!("  start {nm}: [{:.2}, {:.2}, {:.2}] yaw {:.0} ({label})", p[0], p[1], p[2], yaw.to_degrees());
                    } else if g.starts_with("Npc_") || g.starts_with("Obj_Shop") {
                        println!("  {g}: [{:.2}, {:.2}, {:.2}] ({label})", p[0], p[1], p[2]);
                    }
                }
            }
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
        assert!(off.iter().all(|o| o.path != FILE));
        let on: Vec<Out> = crate::qol::stage(&mut rf, &Opts { owls: true, ..Opts::default() }, &none).unwrap();
        for f in files() {
            assert!(on.iter().any(|o| o.path == f), "{f} not staged");
        }
        let langs: usize = crate::hints::languages(&rf).unwrap().len();
        assert_eq!(on.len() - off.len(), files().len() + langs);
        for l in crate::hints::languages(&rf).unwrap() {
            let o: &Out = on.iter().find(|o| o.path == l).unwrap();
            let es: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let owl: Msbt = msbt::parse(&sarc::get(&es, MSG).unwrap().data).unwrap();
            assert!(owl.find(PROMPT).is_some(), "{l} lacks the owl prompt");
            for i in 0..TOWNS.len() {
                assert!(owl.find(&town_id(i).to_string()).is_some(), "{l} lacks owl answer {i}");
            }
            assert!(owl.find(&LEAVE_ID.to_string()).is_some() && owl.find(&MORE_ID.to_string()).is_some(), "{l}");
            assert!(owl.find(&YES_ID.to_string()).is_some() && owl.find(ZERO_MSG).is_some(), "{l}");
        }
    }
}
