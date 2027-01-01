use crate::bfevfl::idx;
use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::entr::layout::Layout;
use crate::entr::logic::{have, keeps, keys_fit, reach as reach_goal, Have};
use crate::entr::pools::find;
use crate::error::{Error as E, Res};
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rules::{Node as Rn, Rule};
use crate::settings::Settings;
use crate::slice::edit::Edited;
use crate::staging::Out;
use crate::start_state::{query_slot, slot};
use crate::world::{ExitId, LocId, Placement, RegionId, World};
use crate::logic_items::ItemId;

pub mod arena;

pub const SETTING: &str = "boss_shuffle";
pub const NUM: u16 = 217;
pub const OFF: &str = "off";
pub const AGE: &str = "age_restricted";
pub const FULL: &str = "full";
pub const KEY: &str = "Boss Door ";
pub const FROM: &str = "OOTRR_BossFrom";
pub const PREFIX: &str = "OOTRRBossShuffle";
pub const FLOW: &str = "Common_Dungeon_OpenShutterMove";
pub const ENTRIES: [&str; 2] = ["UnlockMoveToBoss", "PlaceHand_and_OpenBoss"];
const WARPS: [(&str, &str); 2] = [("Dm_SY_Ocarina", "EventReserveBancChange"), ("WarpEvent", "EventReserveBancChangeForFaroreWind")];
const CURRENT: &str = "Sequence_CurrentBanc";
const BOSS_EVENT: &str = "Common_Dungeon_OpenShutterMoveToPlusZ_Boss";
const BOSS_CHAIN: &str = "Common_Dungeon_OpenDoorChainLockMoveToPlusZ_Boss";
const PLAIN_EVENT: &str = "Common_Dungeon_OpenShutterMoveToPlusZ";
const GOHMA_SHUTTER: &str = "InsideTheDekuTree_BossArea_ShutIn";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Age,
    Full,
}

pub fn read(s: &Settings) -> Res<Mode> {
    match s.text(SETTING).unwrap_or(OFF) {
        OFF => Ok(Mode::Off),
        AGE => Ok(Mode::Age),
        FULL => Ok(Mode::Full),
        v => Err(E::Msg(format!("{SETTING} has no choice {v}"))),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub pos: [f32; 3],
    pub yaw: f32,
}

const fn at(x: f32, y: f32, z: f32, yaw: f32) -> Spot {
    Spot { pos: [x, y, z], yaw }
}

#[derive(Clone, Copy, Debug)]
pub struct Boss {
    pub dungeon: &'static str,
    pub map: &'static str,
    pub name: &'static str,
    pub room: &'static str,
    pub before: &'static [&'static str],
    pub child: bool,
    pub land: Spot,
    pub out: Spot,
    pub back: bool,
    pub gate_inside: bool,
}

pub const BOSSES: [Boss; 8] = [
    Boss {
        dungeon: "Deku Tree",
        map: "InsideTheDekuTree",
        name: "Queen Gohma",
        room: "Queen Gohma Boss Room",
        before: &["Deku Tree Before Boss"],
        child: true,
        land: at(-29.0, 52.98, 50.59, 0.0),
        out: at(-29.0, 53.0, 43.6, 180.0),
        back: true,
        gate_inside: false,
    },
    Boss {
        dungeon: "Dodongos Cavern",
        map: "DodongoCavern",
        name: "King Dodongo",
        room: "King Dodongo Boss Room",
        before: &["Dodongos Cavern Before Boss"],
        child: true,
        land: at(14.31, 92.41, -77.93, 90.0),
        out: at(7.3, 92.4, -77.94, -90.0),
        back: true,
        gate_inside: false,
    },
    Boss {
        dungeon: "Jabu Jabus Belly",
        map: "InsideJabuJabuBelly",
        name: "Barinade",
        room: "Barinade Boss Room",
        before: &["Jabu Jabus Belly Before Boss"],
        child: true,
        land: at(41.83, 99.31, -68.91, 159.6),
        out: at(39.39, 99.56, -62.34, -20.4),
        back: true,
        gate_inside: true,
    },
    Boss {
        dungeon: "Forest Temple",
        map: "ForestTemple",
        name: "Phantom Ganon",
        room: "Phantom Ganon Boss Room",
        before: &["Forest Temple Before Boss"],
        child: false,
        land: at(-0.04, 59.53, -44.86, 180.0),
        out: at(-0.04, 59.53, -37.86, 0.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Fire Temple",
        map: "FireTemple",
        name: "Volvagia",
        room: "Volvagia Boss Room",
        before: &["Fire Temple Before Boss", "Fire Temple Near Boss"],
        child: false,
        land: at(-43.02, 104.56, 0.0, -90.0),
        out: at(-36.0, 105.0, 0.0, 90.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Water Temple",
        map: "WaterTemple",
        name: "Morpha",
        room: "Morpha Boss Room",
        before: &["Water Temple Before Boss"],
        child: false,
        land: at(-4.5, 131.36, -75.18, 180.0),
        out: at(-4.5, 131.36, -68.18, 0.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Shadow Temple",
        map: "ShadowTemple",
        name: "Bongo Bongo",
        room: "Bongo Bongo Boss Room",
        before: &["Shadow Temple Before Boss"],
        child: false,
        land: at(-138.51, 42.01, 21.05, 0.0),
        out: at(-138.51, 42.0, 16.05, 180.0),
        back: false,
        gate_inside: false,
    },
    Boss {
        dungeon: "Spirit Temple",
        map: "SpiritTemple",
        name: "Twinrova",
        room: "Twinrova Boss Room",
        before: &["Spirit Temple Before Boss"],
        child: false,
        land: at(0.0, 135.0, -123.3, 180.0),
        out: at(0.0, 135.0, -116.3, 0.0),
        back: false,
        gate_inside: false,
    },
];
pub const DOOR_EDITS: [(&str, &str, u64, &str, &str, &str); 9] = [
    ("Deku Tree", "Banc/InsideTheDekuTree/InsideTheDekuTree_Static.bcett.byml.zs", 2271429267365535837, "ShutterEvent", "", BOSS_EVENT),
    ("Dodongos Cavern", "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs", 16871561526373450485, "ShutterEvent", "", BOSS_EVENT),
    ("Jabu Jabus Belly", "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs", 16960089353963703273, "NomralEvent", "Common_Dungeon_OpenShutterMoveToPlusZ_JabuJabu", BOSS_EVENT),
    ("Jabu Jabus Belly", "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly_Static.bcett.byml.zs", 16960089353963703273, "ShutterEvent", "Common_Dungeon_OpenShutterWithLockMoveToPlusZ_JabuJabu", BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "NomralEvent", "", BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "ShutterEvent", PLAIN_EVENT, BOSS_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 8544696912463075599, "OpenChainShutterEvent", "Common_Dungeon_OpenDoorChainLockMoveToPlusZ", BOSS_CHAIN),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 16853997340662105473, "NomralEvent", BOSS_EVENT, PLAIN_EVENT),
    ("Spirit Temple", "Banc/SpiritTemple/SpiritTemple_Static.bcett.byml.zs", 16853997340662105473, "ShutterEvent", BOSS_EVENT, PLAIN_EVENT),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub to: [usize; 8],
}

impl Pairing {
    pub fn vanilla() -> Pairing {
        Pairing { to: [0, 1, 2, 3, 4, 5, 6, 7] }
    }

    pub fn moved(&self) -> bool {
        self.to.iter().enumerate().any(|(i, t)| i != *t)
    }

    pub fn from(&self, b: usize) -> usize {
        self.to.iter().position(|t| *t == b).unwrap_or(b)
    }

    pub fn check(&self) -> Res<()> {
        let set: BS<usize> = self.to.iter().copied().collect();
        if set.len() != 8 || set.iter().any(|x| *x >= 8) {
            return Err(E::Format("the boss door pairing does not use every boss exactly once"));
        }
        Ok(())
    }

    pub fn to_map(&self) -> BM<String, String> {
        self.to.iter().enumerate().map(|(i, t)| (format!("{KEY}{}", BOSSES[i].dungeon), BOSSES[*t].dungeon.to_string())).collect()
    }

    pub fn from_map(m: &BM<String, String>) -> Res<Option<Pairing>> {
        let mut to: [Option<usize>; 8] = [None; 8];
        let mut any: bool = false;
        for (k, v) in m {
            let Some(door) = k.strip_prefix(KEY) else { continue };
            any = true;
            let i: usize = index(door).ok_or_else(|| E::Msg(format!("seed file: {door} has no boss door this build knows")))?;
            let t: usize = index(v).ok_or_else(|| E::Msg(format!("seed file: {v} has no boss this build knows")))?;
            to[i] = Some(t);
        }
        if !any {
            return Ok(None);
        }
        let p: Pairing = Pairing { to: std::array::from_fn(|i| to[i].unwrap_or(i)) };
        p.check()?;
        Ok(Some(p))
    }
}

pub fn index(dungeon: &str) -> Option<usize> {
    BOSSES.iter().position(|b| b.dungeon.eq_ignore_ascii_case(dungeon))
}

pub fn note(p: &Pairing) -> String {
    let rows: Vec<String> = (0..8).filter(|i| p.to[*i] != *i).map(|i| format!("{} -> {}", BOSSES[i].dungeon, BOSSES[p.to[i]].name)).collect();
    format!("Boss Shuffle: the boss doors lead to other bosses ({}). Each blue warp, and Return with Navi in a boss room, take Link back to the dungeon whose door he came through.", rows.join(", "))
}

#[derive(Clone, Debug)]
struct Orig {
    exit: ExitId,
    to: RegionId,
    rule: Rule,
}

#[derive(Clone, Debug)]
pub struct Wires {
    door: Vec<Vec<Orig>>,
    back: Vec<Option<Orig>>,
    room: Vec<RegionId>,
    before: Vec<RegionId>,
    warp: Vec<Orig>,
    land: Vec<RegionId>,
    /// The event that the dungeon of each boss door is done, held by the blue warp of the boss
    /// behind that door (the game ends the door's dungeon there, crate::entr::blue_warp).
    cleared: Vec<LocId>,
    warp_room: Vec<RegionId>,
    /// The Lake Hylia way into the Water Temple and the Iron Boots: when Morpha is not behind the
    /// Water Temple's boss door, that way also needs the boots (WATER_ENTRY).
    water: Option<(Orig, ItemId)>,
}

/// The exit whose rule tightens to the Iron Boots route when Morpha has moved.
pub const WATER_ENTRY: &str = "Lake Hylia -> Water Temple Lobby";

/// The logic event that the dungeon behind a boss door is done.
pub fn cleared(dungeon: &str) -> String {
    format!("{dungeon} Cleared")
}

fn move_loc(w: &mut World, l: LocId, to: RegionId) {
    let from: RegionId = w.locs[l].region;
    if from == to {
        return;
    }
    w.regions[from].locations.retain(|x| *x != l);
    w.regions[to].locations.push(l);
    w.locs[l].region = to;
}

fn orig(w: &World, e: ExitId) -> Orig {
    Orig { exit: e, to: w.exits[e].to, rule: w.exits[e].rule.clone() }
}

fn put(w: &mut World, o: &Orig) {
    w.exits[o.exit].to = o.to;
    w.exits[o.exit].rule = o.rule.clone();
}

pub fn wires(w: &World) -> Res<Wires> {
    let ex: crate::entr::logic::Wires = crate::entr::logic::wires(w)?;
    let region = |n: &str| w.region(n).ok_or_else(|| E::Msg(format!("boss shuffle: the logic has no region {n}")));
    let mut out: Wires = Wires { door: Vec::new(), back: Vec::new(), room: Vec::new(), before: Vec::new(), warp: Vec::new(), land: ex.land.clone(), cleared: Vec::new(), warp_room: Vec::new(), water: None };
    for b in BOSSES {
        let room: RegionId = region(b.room)?;
        let mut doors: Vec<Orig> = Vec::new();
        for n in b.before {
            let r: RegionId = region(n)?;
            doors.extend(w.regions[r].exits.iter().filter(|e| w.exits[**e].to == room).map(|e| orig(w, *e)));
        }
        if doors.is_empty() {
            return Err(E::Msg(format!("boss shuffle: no exit leads into {}", b.room)));
        }
        let back: Option<Orig> = w.regions[room].exits.iter().copied().find(|e| !w.regions[w.exits[*e].to].name.contains("Blue Warp")).map(|e| orig(w, e));
        out.door.push(doors);
        out.back.push(back);
        out.room.push(room);
        out.before.push(region(b.before[0])?);
    }
    for b in BOSSES {
        let d: usize = find(b.dungeon).ok_or(E::Format("boss shuffle: a boss dungeon is not in the entrance pool"))?;
        let e: ExitId = ex.warp.iter().find(|(x, _)| *x == d).map(|x| x.1).ok_or_else(|| E::Msg(format!("boss shuffle: {} has no blue warp exit", b.name)))?;
        out.warp.push(orig(w, e));
        let room: RegionId = w.exits[e].from;
        let want: String = format!("{} from {}", cleared(b.dungeon), w.regions[room].name);
        let l: LocId = w.locs.iter().position(|l| l.name == want && l.event.is_some()).ok_or_else(|| E::Msg(format!("boss shuffle: the logic has no event {want}")))?;
        out.cleared.push(l);
        out.warp_room.push(room);
    }
    let entry: Option<ExitId> = w.exits.iter().position(|e| e.name == WATER_ENTRY);
    let boots: Option<ItemId> = w.item("Iron_Boots").or_else(|| w.item("Iron Boots"));
    out.water = entry.zip(boots).map(|(e, b)| (orig(w, e), b));
    Ok(out)
}

fn and(a: &Rule, b: &Rule) -> Rule {
    if a.always {
        return b.clone();
    }
    if b.always {
        return a.clone();
    }
    Rule::new(Rn::And(vec![a.node.clone(), b.node.clone()]))
}

pub fn wire(w: &mut World, x: &Wires, p: &Pairing, l: Option<&Layout>) -> Res<()> {
    for o in x.door.iter().flatten().chain(x.back.iter().flatten()).chain(x.warp.iter()) {
        put(w, o);
    }
    let yes: Rule = Rule::truth(true);
    for (i, doors) in x.door.iter().enumerate() {
        let t: usize = p.to[i];
        if t == i {
            continue;
        }
        let inner: Rule = if BOSSES[t].gate_inside { x.door[t][0].rule.clone() } else { yes.clone() };
        for o in doors {
            w.exits[o.exit].to = x.room[t];
            w.exits[o.exit].rule = and(&o.rule, &inner);
        }
    }
    if let Some((o, boots)) = &x.water {
        w.exits[o.exit].rule = o.rule.clone();
        let water: usize = BOSSES.iter().position(|b| b.dungeon == "Water Temple").ok_or(E::Format("boss shuffle: the Water Temple is not a boss dungeon"))?;
        if p.to[water] != water {
            w.exits[o.exit].rule = and(&o.rule, &Rule::new(Rn::Has(*boots, 1)));
        }
    }
    for (d, l) in x.cleared.iter().enumerate() {
        move_loc(w, *l, x.warp_room[p.to[d]]);
    }
    for b in 0..BOSSES.len() {
        let src: usize = p.from(b);
        if src == b {
            continue;
        }
        if let Some(o) = &x.back[b] {
            w.exits[o.exit].to = x.before[src];
            w.exits[o.exit].rule = Rule::truth(BOSSES[b].back);
        }
        let d: usize = find(BOSSES[src].dungeon).ok_or(E::Format("boss shuffle: a boss dungeon is not in the entrance pool"))?;
        w.exits[x.warp[b].exit].to = x.land[l.map_or(d, |l| l.spot_of(d))];
    }
    w.reindex();
    Ok(())
}

fn roll(r: &mut Rng, m: Mode) -> Pairing {
    let groups: Vec<Vec<usize>> = match m {
        Mode::Age => vec![(0..8).filter(|i| BOSSES[*i].child).collect(), (0..8).filter(|i| !BOSSES[*i].child).collect()],
        _ => vec![(0..8).collect()],
    };
    let mut to: [usize; 8] = [0; 8];
    for g in groups {
        let mut left: Vec<usize> = g.clone();
        for i in g {
            let k: usize = r.below(left.len() as u64) as usize;
            to[i] = left.swap_remove(k);
        }
    }
    Pairing { to }
}

pub const TRIES: u32 = 300;

pub fn choose(s: &Settings, w: &mut World, seed: &str, pool: &Placement, free: &[LocId], l: Option<&Layout>) -> Res<Option<Pairing>> {
    let m: Mode = read(s)?;
    if m == Mode::Off {
        return Ok(None);
    }
    let x: Wires = wires(w)?;
    let h: Have = have(w, pool, free);
    let (won, base): (bool, Vec<bool>) = reach_goal(w, &h);
    if !won {
        return Err(E::Format("boss shuffle: the logic cannot reach the goal even before the boss doors move"));
    }
    let mut r: Rng = Rng::from_text(&format!("{seed}/bosses"));
    for _ in 0..TRIES {
        let p: Pairing = roll(&mut r, m);
        if !p.moved() {
            continue;
        }
        wire(w, &x, &p, l)?;
        let (ok, got): (bool, Vec<bool>) = reach_goal(w, &h);
        if ok && keeps(&base, &got) && keys_fit(w, &h) {
            return Ok(Some(p));
        }
    }
    wire(w, &x, &Pairing::vanilla(), l)?;
    Err(E::Msg(format!("boss shuffle: no boss door pairing kept the seed beatable in {TRIES} tries, try another seed text")))
}

pub fn restore(w: &mut World, m: &BM<String, String>) -> Res<()> {
    let Some(p) = Pairing::from_map(m)? else { return Ok(()) };
    let l: Option<Layout> = if m.keys().any(|k| crate::entr::gate_key(k)) { Some(Layout::from_map(m)?) } else { None };
    let x: Wires = wires(w)?;
    wire(w, &x, &p, l.as_ref())
}

pub fn rows(p: &Pairing) -> Vec<(String, String)> {
    BOSSES.iter().enumerate().map(|(i, b)| (b.dungeon.to_string(), BOSSES[p.to[i]].name.to_string())).collect()
}

pub fn spoiler(p: &Pairing) -> String {
    let mut t: String = String::from("Boss doors\n");
    for (door, boss) in rows(p) {
        t.push_str(&format!("  {door} -> {boss}\n"));
    }
    t.push('\n');
    t
}

fn cont(items: Vec<(&str, Val)>) -> Cont {
    Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
}

fn change(map: &str, s: &Spot) -> Cont {
    cont(vec![
        ("IsWaitEnd", Val::Bool(1)),
        ("IsStartOnEvent", Val::Bool(0)),
        ("NextBanc", Val::Str(map.to_string())),
        ("NextStartPos", Val::Str(String::new())),
        ("FadePattern", Val::Int(1)),
        ("BootEventName", Val::Str(String::new())),
        ("EventStarterName", Val::Str(String::new())),
        ("IsItemWarp", Val::Bool(0)),
        ("NextPosition", Val::Floats(s.pos.to_vec())),
        ("NextStartRot", Val::Floats(vec![0.0, s.yaw.to_radians(), 0.0])),
    ])
}

fn int(v: i32) -> Cont {
    cont(vec![("GameDataName", Val::Str(FROM.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Int(v))])
}

struct Slots {
    is_map: (u16, u16),
    is_int: (u16, u16),
    set_int: (u16, u16),
    leave: (u16, u16),
    go: (u16, u16),
}

fn slots(f: &mut Flow) -> Res<Slots> {
    Ok(Slots {
        is_map: query_slot(f, "GameDataActor", "EventQueryIsGameDataString64")?,
        is_int: query_slot(f, "GameDataActor", "EventQueryIsGameDataInt")?,
        set_int: slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?,
        leave: slot(f, "GameSystemActor", "EventTriggerLeaveGameSafetySection")?,
        go: slot(f, "GameSystemActor", "EventReserveBancChange")?,
    })
}

fn trip(f: &mut Flow, k: &Slots, v: i32, map: &str, s: &Spot) -> Res<u16> {
    let go: u16 = f.push_as(PREFIX, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(change(map, s)) })?;
    let leave: u16 = f.push_as(PREFIX, Kind::Action { next: go, actor: k.leave.0, act: k.leave.1, params: None })?;
    f.push_as(PREFIX, Kind::Action { next: leave, actor: k.set_int.0, act: k.set_int.1, params: Some(int(v)) })
}

fn two(yes: u16, no: u16) -> Vec<Case> {
    [Case { val: 0, ev: yes }, Case { val: 1, ev: no }].into_iter().filter(|c| c.ev != NONE).collect()
}

fn is_map(f: &mut Flow, k: &Slots, map: &str, yes: u16, no: u16) -> Res<u16> {
    let c: Cont = cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(CURRENT.to_string())), ("Value", Val::Str(map.to_string()))]);
    f.push_as(PREFIX, Kind::Switch { actor: k.is_map.0, query: k.is_map.1, cases: two(yes, no), params: Some(c) })
}

fn is_from(f: &mut Flow, k: &Slots, v: i32, yes: u16, no: u16) -> Res<u16> {
    let cases: Vec<Case> = [Case { val: 0, ev: no }, Case { val: 1, ev: yes }, Case { val: 2, ev: no }].into_iter().filter(|c| c.ev != NONE).collect();
    f.push_as(PREFIX, Kind::Switch { actor: k.is_int.0, query: k.is_int.1, cases, params: Some(int(v)) })
}

fn act_name(f: &Flow, i: u16) -> Option<(&str, &str)> {
    match &f.events.get(usize::from(i))?.kind {
        Kind::Action { actor, act, .. } => {
            let a = f.actors.get(usize::from(*actor))?;
            Some((a.name.as_str(), a.actions.get(usize::from(*act))?.as_str()))
        }
        _ => None,
    }
}

const OPEN: (&str, &str) = ("DoorShutter_EventStarter", "EventDoorOpen");

fn branch_opens(f: &Flow, mut i: u16) -> bool {
    let mut seen: BS<u16> = BS::new();
    while i != NONE && seen.insert(i) {
        if act_name(f, i) == Some(OPEN) {
            return true;
        }
        i = match f.events.get(usize::from(i)).map(|e| &e.kind) {
            Some(Kind::Action { next, .. } | Kind::Sub { next, .. }) => *next,
            _ => NONE,
        };
    }
    false
}

pub fn cut(f: &Flow, entry: &str) -> Res<u16> {
    let main: u16 = f.entries.iter().find(|e| e.name == entry).map(|e| e.main).ok_or_else(|| E::Msg(format!("boss shuffle: {FLOW} has no entry {entry}, the game files differ")))?;
    let mut seen: BS<u16> = BS::new();
    let mut opened: bool = false;
    let mut i: u16 = main;
    while i != NONE {
        if !seen.insert(i) {
            return Err(E::Msg(format!("boss shuffle: the main thread of {entry} loops")));
        }
        let kind: &Kind = &f.events.get(usize::from(i)).ok_or(E::Format("boss shuffle: an event index is out of range"))?.kind;
        match act_name(f, i) {
            Some(OPEN) => opened = true,
            Some((_, "EventWait")) if opened => return Ok(i),
            _ => {}
        }
        i = match kind {
            Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => *next,
            Kind::Fork { join, forks } => {
                opened |= forks.iter().any(|b| branch_opens(f, *b));
                *join
            }
            _ => return Err(E::Msg(format!("boss shuffle: the main thread of {entry} branches, the game files differ"))),
        };
    }
    Err(E::Msg(format!("boss shuffle: {entry} has no wait after the door opens, the game files differ")))
}

pub fn patch_doors(b: &mut Bf, p: &Pairing) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("boss shuffle: the boss door flow is missing"))?;
    if f.events.iter().any(|e| e.name.starts_with(PREFIX)) {
        return Err(E::Format("boss shuffle: the boss door flow already carries the shuffle"));
    }
    let cuts: Vec<u16> = ENTRIES.iter().map(|e| cut(f, e)).collect::<Res<_>>()?;
    let k: Slots = slots(f)?;
    for c in cuts {
        let Kind::Action { next: rest, .. } = f.events[usize::from(c)].kind else {
            return Err(E::Format("boss shuffle: the wait after the door opens is not an action"));
        };
        let mut head: u16 = rest;
        for d in (0..8).rev() {
            let t: usize = p.to[d];
            if t == d {
                continue;
            }
            let on: u16 = trip(f, &k, d as i32 + 1, BOSSES[t].map, &BOSSES[t].land)?;
            let here: u16 = if BOSSES[d].back {
                let src: usize = p.from(d);
                let home: u16 = trip(f, &k, 0, BOSSES[src].map, &BOSSES[src].out)?;
                is_from(f, &k, src as i32 + 1, home, on)?
            } else {
                on
            };
            head = is_map(f, &k, BOSSES[d].map, here, head)?;
        }
        if let Kind::Action { next, .. } = &mut f.events[usize::from(c)].kind {
            *next = head;
        }
    }
    Ok(())
}

/// Behind every boss door, once it opens, a fight Link left unfinished is undone
/// (arena::undo_fight): each boss in its own room by its quest, and each boss in `moved` by its
/// arena flags. Navi's trip lets Link leave a fight before the kill, which left the boss gone for
/// good. The undo cannot run on the trip itself: clearing the flags while Link stands in the
/// arena brings back the trigger that starts the fight, which then fires under him before the map
/// changes. At the door, outside the room, a fight still marked as underway is always one left.
pub fn patch_door_undo(b: &mut Bf, moved: &[usize]) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == FLOW).ok_or(E::Format("boss shuffle: the boss door flow is missing"))?;
    crate::qol::navi_return::system_actor(f, "ChallengeSystemActor")?;
    let cuts: Vec<u16> = ENTRIES.iter().map(|e| cut(f, e)).collect::<Res<_>>()?;
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    for c in cuts {
        let Kind::Action { next: rest, .. } = f.events[usize::from(c)].kind else {
            return Err(E::Format("boss shuffle: the wait after the door opens is not an action"));
        };
        let mut head: u16 = rest;
        for d in (0..8).rev() {
            head = arena::undo_fight(f, d, false, head)?;
        }
        for d in moved.iter().rev() {
            head = arena::undo_fight(f, *d, true, head)?;
        }
        let open: Cont = cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(GOHMA_SHUTTER.to_string())), ("Value", Val::Bool(0))]);
        head = f.push_as(PREFIX, Kind::Action { next: head, actor: set.0, act: set.1, params: Some(open) })?;
        if let Kind::Action { next, .. } = &mut f.events[usize::from(c)].kind {
            *next = head;
        }
    }
    Ok(())
}

pub fn patch_endings(b: &mut Bf) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == crate::story_skip::ENDING_FLOW).ok_or(E::Format("boss shuffle: the dungeon ending flow is missing"))?;
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?;
    for (_, entry) in crate::story_skip::BOSS_WARPS {
        let n: usize = f.entries.iter().position(|e| e.name == entry).ok_or_else(|| E::Msg(format!("boss shuffle: the ending flow has no {entry}")))?;
        let old: u16 = f.entries[n].main;
        let clear: u16 = f.push_as(PREFIX, Kind::Action { next: old, actor: set.0, act: set.1, params: Some(int(0)) })?;
        f.entries[n].main = clear;
    }
    Ok(())
}

fn patch_warp(b: &mut Bf, flow: &str, act: &str) -> Res<()> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == flow).ok_or_else(|| E::Msg(format!("boss shuffle: the {flow} flow is missing")))?;
    let at: Vec<usize> = (0..f.events.len()).filter(|i| idx(*i).is_ok_and(|i| act_name(f, i) == Some(("GameSystemActor", act)))).collect();
    if at.is_empty() {
        return Err(E::Msg(format!("boss shuffle: {flow} has no {act}, the game files differ")));
    }
    let set: (u16, u16) = slot(f, "GameDataActor", "EventTriggerSetGameDataInt")?;
    for i in at {
        crate::debug_names::before(f, i, Kind::Action { next: idx(i)?, actor: set.0, act: set.1, params: Some(int(0)) })?;
    }
    Ok(())
}

pub fn patch_navi(b: &mut Bf, p: &Pairing) -> Res<()> {
    use crate::qol::navi_return as nr;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == nr::FLOW).ok_or(E::Format("boss shuffle: the NaviHint flow is missing"))?;
    let e: usize = f.entries.iter().position(|e| e.name == nr::ENTRY).ok_or(E::Format("boss shuffle: NaviHint has no NaviHint_Field entry"))?;
    let old: u16 = f.entries[e].main;
    let k: Slots = slots(f)?;
    let talk: (u16, u16) = slot(f, "Npc_Navi", "EventTalk")?;
    let choice: (u16, u16) = query_slot(f, "GameSystemActor", "EventQueryTalkChoice2")?;
    let stay: u16 = (0..f.events.len()).find(|i| nr::is_nothing(f, *i)).map(idx).transpose()?.ok_or(E::Format("boss shuffle: NaviHint has no do-nothing event"))?;
    let mut head: u16 = old;
    for d in (0..8).rev() {
        let t: usize = p.to[d];
        if t == d {
            continue;
        }
        let (_, banc, start) = nr::DUNGEONS.iter().find(|x| x.0 == BOSSES[d].map).copied().ok_or_else(|| E::Msg(format!("boss shuffle: Return with Navi has no start for {}", BOSSES[d].map)))?;
        let go: u16 = f.push_as(PREFIX, Kind::Action { next: NONE, actor: k.go.0, act: k.go.1, params: Some(nr::warp(banc, start)) })?;
        let leave: u16 = f.push_as(PREFIX, Kind::Action { next: go, actor: k.leave.0, act: k.leave.1, params: None })?;
        let clear: u16 = f.push_as(PREFIX, Kind::Action { next: leave, actor: k.set_int.0, act: k.set_int.1, params: Some(int(0)) })?;
        let pick: u16 = f.push_as(PREFIX, Kind::Switch { actor: choice.0, query: choice.1, cases: vec![Case { val: 0, ev: clear }, Case { val: 1, ev: stay }], params: None })?;
        let ask: u16 = f.push_as(PREFIX, Kind::Action { next: pick, actor: talk.0, act: talk.1, params: Some(nr::talk(nr::ASK_DUNGEON)) })?;
        let in_room: u16 = is_map(f, &k, BOSSES[t].map, ask, head)?;
        head = is_from(f, &k, d as i32 + 1, in_room, head)?;
    }
    f.entries[e].main = head;
    Ok(())
}

/// Adds the moved arenas' flags and `OOTRR_BossFrom`, the boss door Link came through. The
/// door is kept in the save: loading a game in a moved boss's room must still send Link back
/// to the dungeon he came from, with Navi or the room's way out.
pub fn add_flag(raw: &[u8], p: &Pairing) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    arena::add_rows(&mut y, &arena::moved(p))?;
    crate::ap::saved::add_ints(&mut y, &[FROM.to_string()])?;
    y.write()
}

/// The door event keys of the moved doors (DOOR_EDITS) and the presences of a moved boss's room
/// (arena::patch_map) on top of the map edits so far.
pub fn apply_maps(rf: &mut Romfs, p: &Pairing, edits: &mut Vec<Edited>) -> Res<usize> {
    let moved: BS<&str> = (0..8).filter(|i| p.to[*i] != *i).map(|i| BOSSES[i].dungeon).collect();
    let mut by_file: BM<&str, Vec<(u64, &str, &str, &str)>> = BM::new();
    for (d, file, hash, key, from, to) in DOOR_EDITS {
        if !moved.contains(d) {
            continue;
        }
        by_file.entry(file).or_default().push((hash, key, from, to));
    }
    let rooms: Vec<usize> = arena::moved(p).into_iter().filter(|b| !arena::ARENAS[*b].maps.is_empty()).collect();
    for b in &rooms {
        for m in arena::ARENAS[*b].maps {
            by_file.entry(m).or_default();
        }
    }
    let order: BM<String, Vec<String>> = if rooms.is_empty() { BM::new() } else { arena::orders(rf)? };
    let mut n: usize = 0;
    for (file, list) in by_file {
        let at: Option<usize> = edits.iter().position(|e| e.file == file);
        let (raw, old): (Vec<u8>, usize) = match at {
            Some(i) => (edits[i].bytes.clone(), edits[i].old_len),
            None => {
                let b: Vec<u8> = rf.read_zs(file)?;
                let len: usize = b.len();
                (b, len)
            }
        };
        let mut y: Byml = Byml::parse(&raw)?;
        let actors: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or_else(|| E::Msg(format!("boss shuffle: {file} has no actors")))?;
        for (h, key, from, to) in list.iter().copied() {
            let a: &mut Node = actors.iter_mut().find(|a| crate::placement::hash_of(a) == Some(h)).ok_or_else(|| E::Msg(format!("boss shuffle: door {h} is not in {file}, the game files differ")))?;
            let dy: &mut Node = a.get_mut("Dynamic").ok_or_else(|| E::Msg(format!("boss shuffle: door {h} has no Dynamic map")))?;
            match dy.get(key) {
                None if from.is_empty() => {}
                Some(Node::Str(v)) if v == from => {}
                other => return Err(E::Msg(format!("boss shuffle: door {h} {key} is {other:?}, expected {from}, the game files differ"))),
            }
            dy.set(key, Node::Str(to.to_string()));
            n += 1;
        }
        for b in rooms.iter().filter(|b| arena::ARENAS[**b].maps.contains(&file)) {
            let a: &arena::Arena = &arena::ARENAS[*b];
            let o: &[String] = order.get(a.quest).ok_or_else(|| E::Msg(format!("boss shuffle: no step order for {}", a.quest)))?;
            let k: usize = arena::patch_map(&mut y, a, o)?;
            if k == 0 {
                return Err(E::Msg(format!("boss shuffle: {file} reads nothing of the {} room, the game files differ", a.tag)));
            }
            n += k;
        }
        let bytes: Vec<u8> = y.write()?;
        match at {
            Some(i) => edits[i].bytes = bytes,
            None => edits.push(Edited { file: file.to_string(), old_len: old, bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }),
        }
    }
    Ok(n)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, p: &Pairing, navi: bool) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, FLOW, |b| patch_doors(b, p))?;
    crate::story_skip::stage_late(rf, late, work, crate::story_skip::ENDING_FLOW, patch_endings)?;
    for (flow, act) in WARPS {
        crate::story_skip::stage_late(rf, late, work, flow, |b| patch_warp(b, flow, act))?;
    }
    if navi {
        crate::story_skip::stage_late(rf, late, work, crate::qol::navi_return::FLOW, |b| patch_navi(b, p))?;
    }
    arena::stage(rf, late, work, p)?;
    crate::story_skip::stage_late_file(rf, late, work, crate::chest_slot::LIST, |raw| {
        let raw: Vec<u8> = add_flag(raw, p)?;
        let mut y: Byml = Byml::parse(&raw)?;
        crate::start_defaults::apply(&mut y, &crate::boss_kills::moved_edits(&arena::moved(p)))?;
        y.write()
    })
}

pub fn sources(m: &BM<String, String>) -> Res<[usize; 8]> {
    let p: Pairing = Pairing::from_map(m)?.unwrap_or_else(Pairing::vanilla);
    Ok(std::array::from_fn(|b| p.from(b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slice::data::Data;

    fn region_of(w: &World, x: &Wires, d: usize) -> String {
        w.regions[w.locs[x.cleared[d]].region].name.clone()
    }

    /// A dungeon is done in logic at the blue warp of the boss behind its door, never at its own
    /// boss's warp (the game ends the door's dungeon there, crate::entr::blue_warp), and the
    /// vanilla pairing puts every event back.
    #[test]
    fn a_dungeon_is_cleared_at_the_warp_of_the_boss_behind_its_door() {
        let d: Data = Data::load().unwrap();
        let mut w: World = crate::slice::logic::world(&d).unwrap();
        let x: Wires = wires(&w).unwrap();
        for (b, boss) in BOSSES.iter().enumerate() {
            assert_eq!(w.locs[x.cleared[b]].name, format!("{} from {}", cleared(boss.dungeon), region_of(&w, &x, b)));
            assert!(region_of(&w, &x, b).ends_with("Blue Warp"), "{}", region_of(&w, &x, b));
        }
        let vanilla: Vec<String> = (0..BOSSES.len()).map(|b| region_of(&w, &x, b)).collect();
        let (water, boots): (Orig, ItemId) = x.water.clone().expect("the Water Temple entrance and the Iron Boots");
        let rule = |w: &World| format!("{:?}", w.exits[water.exit].rule.node);
        let plain: String = rule(&w);
        let tight: String = format!("{:?}", and(&water.rule, &Rule::new(Rn::Has(boots, 1))).node);
        let p: Pairing = Pairing { to: [1, 2, 0, 4, 5, 6, 7, 3] };
        for _ in 0..2 {
            wire(&mut w, &x, &p, None).unwrap();
            for door in 0..BOSSES.len() {
                assert_eq!(region_of(&w, &x, door), vanilla[p.to[door]], "{}", BOSSES[door].dungeon);
                let r: RegionId = w.locs[x.cleared[door]].region;
                assert_eq!(w.regions[r].locations.iter().filter(|l| **l == x.cleared[door]).count(), 1);
            }
            assert_eq!(rule(&w), tight, "Morpha moved, the Water Temple needs the Iron Boots");
        }
        for (r, reg) in w.regions.iter().enumerate() {
            for l in &reg.locations {
                assert_eq!(w.locs[*l].region, r, "{}", w.locs[*l].name);
            }
        }
        wire(&mut w, &x, &Pairing::vanilla(), None).unwrap();
        assert_eq!((0..BOSSES.len()).map(|b| region_of(&w, &x, b)).collect::<Vec<String>>(), vanilla);
        assert_eq!(rule(&w), plain, "Morpha home, the Water Temple rule is back");
    }

    /// A boss room only holds its boss's kill. Anything that stands for the dungeon being done
    /// (the lake refilled, Gorons freed, ...) must be the "<Dungeon> Cleared" event, which wire
    /// moves to the door's dungeon; an event in the room would travel with the boss instead.
    #[test]
    fn boss_rooms_hold_no_dungeon_state_events() {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world(&d).unwrap();
        for b in BOSSES {
            let r: RegionId = w.region(b.room).unwrap();
            for l in &w.regions[r].locations {
                let n: &str = &w.locs[*l].name;
                if w.locs[*l].event.is_some() {
                    assert!(n.starts_with(&format!("Defeat {} from ", b.name)), "{}: event {n} moves with the boss", b.room);
                }
            }
        }
    }

    #[test]
    fn bug_the_item_index_follows_the_exit_rules_after_wire() {
        let d: Data = Data::load().unwrap();
        let mut w: World = crate::slice::logic::world(&d).unwrap();
        let x: Wires = wires(&w).unwrap();
        let p: Pairing = Pairing { to: [1, 2, 0, 4, 5, 6, 7, 3] };
        let barinade: usize = index("Jabu Jabus Belly").unwrap();
        let morpha: usize = index("Water Temple").unwrap();
        assert!(p.to[barinade] != barinade && p.to[morpha] != morpha);
        for pairing in [&p, &Pairing::vanilla()] {
            wire(&mut w, &x, pairing, None).unwrap();
            let mut missing: Vec<String> = Vec::new();
            let mut rules: usize = 0;
            for (e, ex) in w.exits.iter().enumerate() {
                if ex.rule.always || ex.rule.never {
                    continue;
                }
                for dep in &ex.rule.deps {
                    rules += 1;
                    if !w.users[*dep].contains(&(e as u32)) {
                        missing.push(format!("{} under item {}", ex.name, dep));
                    }
                }
            }
            assert!(rules > 0);
            assert!(missing.is_empty(), "exits missing from the item index: {missing:?}");
        }
    }

    #[test]
    fn bug_the_jabu_ending_writes_complete_with_no_question_when_barinade_is_moved() {
        let path: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !path.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", path.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&path).unwrap();
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-barinade-ending-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let mut late: Vec<Out> = Vec::new();
        crate::boss_souls::door::stage(&mut rf, &mut late, &work).unwrap();
        crate::story_skip::stage_late_file(&mut rf, &mut late, &work, crate::chest_slot::LIST, |raw| {
            let mut y: Byml = Byml::parse(raw)?;
            crate::start_defaults::apply(&mut y, &crate::boss_kills::edits())?;
            y.write()
        })
        .unwrap();
        let p: Pairing = Pairing { to: [1, 2, 0, 4, 5, 6, 7, 3] };
        let jabu: usize = index("Jabu Jabus Belly").unwrap();
        assert!(p.to[jabu] != jabu);
        stage(&mut rf, &mut late, &work, &p, false).unwrap();
        std::fs::remove_dir_all(&work).unwrap();
        let file: String = format!("Event/EventFlow/{}.bfevfl.zs", crate::story_skip::ENDING_FLOW);
        let z: Vec<u8> = late.iter().find(|o| o.path == file).unwrap().z.clone();
        let b: Bf = Bf::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == crate::story_skip::ENDING_FLOW).unwrap();
        let mut asked: Vec<String> = Vec::new();
        let mut complete: usize = 0;
        for (i, e) in f.events.iter().enumerate() {
            let Some(c) = e.kind.params() else { continue };
            let names: Vec<&str> = c.items.iter().flat_map(|(_, v)| v.strings()).collect();
            if names.iter().any(|s| s.contains("BigOctoDefeat") || s.starts_with("OOTRR_Barinade")) {
                asked.push(format!("event {i}: {names:?}"));
            }
            if names.iter().any(|s| s.contains("Get_StoneOfWater")) && names.contains(&"Complete") {
                complete += 1;
            }
        }
        assert!(complete >= 1, "{complete}");
        assert!(asked.is_empty(), "{asked:#?}");
    }

    #[test]
    fn door_edits_touch_each_door_field_once() {
        let mut seen = std::collections::BTreeSet::new();
        for (_, file, h, key, _, _) in DOOR_EDITS {
            assert!(seen.insert((file, h, key)), "{file}: door {h} {key} is edited twice in DOOR_EDITS");
        }
    }

    /// The world gates that wait on a dungeon ask whether that dungeon is done, not whether its
    /// own boss fell somewhere. Only the vanilla Door of Time, Light Arrows Cutscene and Rainbow
    /// Bridge read boss kills (crate::boss_kills follows a moved boss to its new arena).
    #[test]
    fn world_gates_wait_on_cleared_dungeons_and_not_on_bosses() {
        let helpers: String = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/logic/LogicHelpers.json")).unwrap();
        let goals: [&str; 3] = ["door_of_time_condition == 'vanilla'", "lacs_condition == 'vanilla'", "bridge == 'vanilla'"];
        let names: [&str; 8] = ["Queen Gohma", "King Dodongo", "Barinade", "Phantom Ganon", "Volvagia", "Morpha", "Bongo Bongo", "Twinrova"];
        for boss in names {
            for line in helpers.lines().filter(|l| l.contains(&format!("'Defeat {boss}'"))) {
                assert!(goals.iter().any(|g| line.contains(g)), "{boss}: {line}");
            }
        }
        for dungeon in ["Deku Tree", "Dodongos Cavern"] {
            assert!(helpers.contains(&format!("'{}'", cleared(dungeon))), "{dungeon}");
        }
        let mut files: Vec<std::path::PathBuf> = Vec::new();
        let mut todo: Vec<std::path::PathBuf> = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/logic/World"))];
        while let Some(dir) = todo.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p: std::path::PathBuf = e.unwrap().path();
                if p.is_dir() {
                    todo.push(p);
                } else if p.extension().is_some_and(|x| x == "json") {
                    files.push(p);
                }
            }
        }
        assert!(files.len() > 20, "{}", files.len());
        let mut seen: usize = 0;
        for f in &files {
            let text: String = std::fs::read_to_string(f).unwrap();
            let home: bool = f.file_name().is_some_and(|n| n == "Bosses.json");
            for boss in names {
                for line in text.lines().filter(|l| l.contains(&format!("'Defeat {boss}'"))) {
                    seen += 1;
                    let key: &str = line.trim().trim_start_matches('"').split('"').next().unwrap_or("");
                    let own: bool = key == boss || key == format!("{boss} Blue Warp") || key.ends_with("Heart");
                    assert!(home && own, "{boss} in {}: {line}", f.display());
                }
            }
        }
        assert!(seen >= 16, "{seen}");
    }

    const ADULT: [(&str, &str); 3] = [("open_forest", "open"), ("starting_age", "adult"), ("open_door_of_time", "open")];

    fn event_of(w: &World, boss: &str) -> LocId {
        let at: String = format!("Defeat {boss} from ");
        w.locs.iter().position(|l| l.event.is_some() && l.name.starts_with(&at)).unwrap()
    }

    fn lake_checks(w: &World) -> Vec<LocId> {
        ["LH Sun", "ZD Near Diving Minigame Pot 1", "ZD (Complete Water Temple) Near Diving Minigame Adult Pot 1"]
            .iter()
            .map(|n| w.locs.iter().position(|l| l.name == *n).unwrap())
            .collect()
    }

    fn reach(d: &Data, w: &World, locs: &[LocId]) -> Vec<bool> {
        let vanilla: Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let pool: Vec<ItemId> = w.real.iter().filter_map(|l| vanilla.get(*l)).collect();
        let mut s: crate::search::Search = crate::search::Search::new(w);
        s.add_all(&pool);
        s.settle(&Placement::new(w.locs.len()), true);
        locs.iter().map(|l| s.loc_access(*l)).collect()
    }

    fn lake(d: &Data, w: &World, p: &Pairing, x: &Wires, lost: &str) -> Vec<bool> {
        let mut w: World = w.clone();
        wire(&mut w, x, p, None).unwrap();
        let l: LocId = event_of(&w, lost);
        w.locs[l].rule = Rule::truth(false);
        reach(d, &w, &lake_checks(&w))
    }

    #[test]
    fn bug_the_lake_waits_for_morphas_room_after_the_water_door_is_cleared() {
        let d: Data = Data::load().unwrap();
        let mut w: World = crate::slice::logic::world_with(&d, &ADULT).unwrap();
        let x: Wires = wires(&w).unwrap();
        let water: usize = index("Water Temple").unwrap();
        let forest: usize = index("Forest Temple").unwrap();
        let p: Pairing = Pairing { to: [0, 1, 2, water, 4, forest, 6, 7] };
        wire(&mut w, &x, &p, None).unwrap();
        for o in &x.door[forest] {
            w.exits[o.exit].rule = Rule::truth(false);
        }
        w.reindex();
        let mut locs: Vec<LocId> = vec![x.cleared[water], event_of(&w, "Morpha")];
        locs.extend(lake_checks(&w));
        assert_eq!(reach(&d, &w, &locs), vec![true, false, true, true, true], "the Water door cleared, Morpha's room shut, then the lake checks");
    }

    #[test]
    fn bug_the_lake_waits_for_the_boss_behind_the_water_door_and_not_for_morpha() {
        let d: Data = Data::load().unwrap();
        let w: World = crate::slice::logic::world_with(&d, &ADULT).unwrap();
        let x: Wires = wires(&w).unwrap();
        let water: usize = index("Water Temple").unwrap();
        let forest: usize = index("Forest Temple").unwrap();
        let p: Pairing = Pairing { to: [0, 1, 2, water, 4, forest, 6, 7] };
        p.check().unwrap();
        assert_eq!(BOSSES[p.to[water]].name, "Phantom Ganon");
        assert_eq!(lake(&d, &w, &Pairing::vanilla(), &x, "Twinrova"), vec![true; 3]);
        assert_eq!(lake(&d, &w, &p, &x, "Phantom Ganon"), vec![false; 3], "Morpha beaten behind the Forest door, the Water door's boss not");
        assert_eq!(lake(&d, &w, &p, &x, "Morpha"), vec![true; 3], "the Water door's boss beaten and its warp reached");
        assert_eq!(lake(&d, &w, &Pairing::vanilla(), &x, "Morpha"), vec![false; 3], "vanilla: Morpha is the Water door's boss");
    }

    #[test]
    fn bug_the_jabu_door_keeps_its_own_rule_with_any_boss_behind_it() {
        let d: Data = Data::load().unwrap();
        let mut w: World = crate::slice::logic::world(&d).unwrap();
        let x: Wires = wires(&w).unwrap();
        let jabu: usize = index("Jabu Jabus Belly").unwrap();
        assert!(x.door[jabu].iter().any(|o| !o.rule.always && !o.rule.never));
        for t in (0..BOSSES.len()).filter(|t| *t != jabu) {
            let mut to: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
            to[jabu] = t;
            to[t] = jabu;
            let p: Pairing = Pairing { to };
            p.check().unwrap();
            wire(&mut w, &x, &p, None).unwrap();
            for o in &x.door[jabu] {
                assert_eq!(w.exits[o.exit].to, x.room[t], "{}", BOSSES[t].name);
                assert_eq!(format!("{:?}", w.exits[o.exit].rule.node), format!("{:?}", o.rule.node), "{}", BOSSES[t].name);
            }
        }
    }

    struct Stacked {
        moved: std::path::PathBuf,
        home: std::path::PathBuf,
        p: Pairing,
    }

    static STACKED: std::sync::OnceLock<Option<Stacked>> = std::sync::OnceLock::new();

    fn stacked() -> Option<&'static Stacked> {
        STACKED
            .get_or_init(|| {
                let r: std::path::PathBuf = ootrr_game::test_romfs::path();
                let on: bool = std::env::var(ootrr_game::test_romfs::TESTS).is_ok_and(|v| v.split(',').any(|g| matches!(g.trim(), "all" | "boss_shuffle")));
                if !on || !r.join("Pack").join("ZsDic.pack.zs").is_file() {
                    eprintln!("skipped: two whole builds, set OOTRR_ROMFS and OOTRR_TESTS=all");
                    return None;
                }
                let d: Data = Data::load().unwrap();
                let mut s: Settings = crate::boss_souls::seeds::tests::plando_settings();
                let yes: crate::settings::Value = crate::settings::Value::Bool(true);
                for (k, v) in [(SETTING, crate::settings::Value::s(FULL)), (crate::qol::NAVI, crate::settings::Value::s("dungeons")), (crate::difficulty::MINIBOSSES, yes.clone()), (crate::difficulty::MINIONS, yes)] {
                    s.set(k, v).unwrap();
                }
                let opts: crate::slice::generate::GenOpts = crate::slice::generate::GenOpts::default();
                let g: crate::slice::generate::Generated = (0..20).find_map(|n| crate::slice::generate::generate_data(&d, &s, &format!("boss doors stacked {n}"), &opts).ok()).expect("a seed text that generates");
                let p: Pairing = Pairing { to: [1, 2, 0, 4, 5, 6, 7, 3] };
                let load: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/boss_shuffle_stacked");
                let _ = std::fs::remove_dir_all(&load);
                let build = |name: &str, q: &Pairing| -> std::path::PathBuf {
                    let mut seed: crate::settings::seed::SeedFile = g.seed_file.clone();
                    seed.entrances.retain(|k, _| !k.starts_with(KEY));
                    seed.entrances.extend(q.to_map());
                    crate::slice::edit::build_for(&seed, &r, &load.join(name), name, crate::modpack::Host::Longshot).unwrap().root.join("romfs")
                };
                Some(Stacked { moved: build("moved", &p), home: build("home", &Pairing::vanilla()), p })
            })
            .as_ref()
    }

    fn built(rf: &mut Romfs, root: &std::path::Path, path: &str) -> Vec<u8> {
        let at: std::path::PathBuf = root.join(path);
        if at.is_file() {
            rf.zs.decompress(&std::fs::read(&at).unwrap()).unwrap()
        } else {
            rf.read_zs(path).unwrap()
        }
    }

    fn text_of(f: &Flow, i: u16, k: &str) -> Option<String> {
        match f.events[usize::from(i)].kind.params()?.get(k)? {
            Val::Str(s) => Some(s.clone()),
            _ => None,
        }
    }

    fn short_of(f: &Flow, from: u16, stop: &str) -> BS<u16> {
        let mut seen: BS<u16> = BS::new();
        let mut todo: Vec<u16> = vec![from];
        while let Some(i) = todo.pop() {
            if i == NONE || !seen.insert(i) || f.events[usize::from(i)].name.starts_with(stop) {
                continue;
            }
            todo.extend(f.events[usize::from(i)].kind.nexts());
        }
        seen
    }

    fn opens_gohma_shutter(f: &Flow, entry: &str) -> bool {
        let mut i: u16 = cut(f, entry).unwrap();
        while let Kind::Action { next, params, .. } = &f.events[usize::from(i)].kind {
            let name: Option<(&str, &str)> = act_name(f, i);
            if name == Some(("GameSystemActor", "EventReserveBancChange")) {
                return false;
            }
            let get = |k: &str| -> Option<&Val> { params.as_ref().and_then(|c| c.get(k)) };
            if name == Some(("GameDataActor", "EventTriggerSetGameDataBool")) && get("GameDataName") == Some(&Val::Str("InsideTheDekuTree_BossArea_ShutIn".to_string())) {
                return get("Value") == Some(&Val::Bool(0)) && get("Index") == Some(&Val::Int(-1));
            }
            if *next == NONE {
                return false;
            }
            i = *next;
        }
        false
    }

    #[test]
    fn bug_gohma_shutter_flag_clears_at_boss_door() {
        let path: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !path.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", path.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&path).unwrap();
        let raw: Vec<u8> = rf.read_zs(&format!("Event/EventFlow/{FLOW}.bfevfl.zs")).unwrap();
        for moved in [&[][..], &[0][..]] {
            let mut b: Bf = Bf::parse(&raw).unwrap();
            patch_door_undo(&mut b, moved).unwrap();
            let f: &Flow = b.flows.iter().find(|f| f.name == FLOW).unwrap();
            let shut: Vec<&str> = ENTRIES.into_iter().filter(|e| !opens_gohma_shutter(f, e)).collect();
            assert!(shut.is_empty(), "moved {moved:?}: Gohma's shutter stays shut after {shut:?}");
        }
    }

    #[test]
    fn feat_the_boss_door_flow_keeps_the_trips_the_fight_undo_and_both_ganon_door_gates_in_a_whole_build() {
        let Some(st) = stacked() else { return };
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let bf: Bf = Bf::parse(&built(&mut rf, &st.moved, &format!("Event/EventFlow/{FLOW}.bfevfl.zs"))).unwrap();
        let f: &Flow = bf.flows.iter().find(|f| f.name == FLOW).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let ganon: u16 = f.entries.iter().find(|e| e.name == crate::ganon_door::ENTRY).unwrap().main;
        let intro: String = format!("call {}:{}", crate::boss_souls::ganon_door::CALL.0, crate::boss_souls::ganon_door::CALL.1);
        let with: BS<String> = crate::boss_souls::ganon_door::tests::reached(f, ganon, true);
        let without: BS<String> = crate::boss_souls::ganon_door::tests::reached(f, ganon, false);
        if !with.contains(&intro) || without.contains(&intro) {
            bad.push("boss souls: the Ganon door no longer plays the intro only with the soul".to_string());
        }
        if !crate::ganon_door::tests::asked(f).iter().any(|a| a == crate::boss_souls::GANON_FLAG) {
            bad.push("ganon door: the Ganon door no longer asks for the soul before it opens".to_string());
        }
        let moved: Vec<usize> = arena::moved(&st.p);
        let want: BS<String> = (0..8).filter(|d| st.p.to[*d] != *d).flat_map(|d| std::iter::once(BOSSES[st.p.to[d]].map).chain(BOSSES[d].back.then(|| BOSSES[st.p.from(d)].map))).map(str::to_string).collect();
        for entry in ENTRIES {
            let main: u16 = f.entries.iter().find(|e| e.name == entry).unwrap().main;
            let all: BS<u16> = f.reach([main]);
            let trip = |i: &u16| f.events[usize::from(*i)].name.starts_with(PREFIX) && act_name(f, *i) == Some(("GameSystemActor", "EventReserveBancChange"));
            let maps: BS<String> = all.iter().filter(|i| trip(*i)).filter_map(|i| text_of(f, *i, "NextBanc")).collect();
            if maps != want {
                bad.push(format!("boss shuffle: {entry} trips to {maps:?}, not {want:?}"));
            }
            let asks: BS<String> = all.iter().filter(|i| f.events[usize::from(**i)].name.starts_with("OOTRRFight")).filter_map(|i| text_of(f, *i, "GameDataName")).collect();
            for (b, a) in arena::ARENAS.iter().enumerate() {
                let need: Vec<String> = std::iter::once(format!("Step_{}", a.quest)).chain(moved.contains(&b).then(|| arena::flag(a.tag, 1))).collect();
                for n in need.into_iter().filter(|n| !asks.contains(n)) {
                    bad.push(format!("fight undo: {entry} never asks {n}"));
                }
            }
            if short_of(f, main, "OOTRRFight").iter().any(trip) {
                bad.push(format!("{entry} reaches a boss trip before the fight undo"));
            }
            if !opens_gohma_shutter(f, entry) {
                bad.push(format!("{entry} does not always reopen Gohma's shutter"));
            }
        }
        assert_eq!(crate::dungeon_credit::sound(f), Vec::<String>::new());
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn navi_trip(f: &Flow, map: &str, from: i32) -> Option<(String, String)> {
        let mut i: u16 = f.entries.iter().find(|e| e.name == crate::qol::navi_return::ENTRY).unwrap().main;
        for _ in 0..500 {
            if i == NONE {
                return None;
            }
            let at: u16 = i;
            let get = |k: &str| -> Option<Val> { f.events[usize::from(at)].kind.params().and_then(|c| c.get(k)).cloned() };
            match &f.events[usize::from(i)].kind {
                Kind::Switch { actor, query, cases, .. } => {
                    let a: &crate::bfevfl::Actor = &f.actors[usize::from(*actor)];
                    let val: u32 = match (a.name.as_str(), a.queries[usize::from(*query)].as_str()) {
                        ("GameDataActor", "EventQueryIsGameDataString64") => u32::from(get("Value") != Some(Val::Str(map.to_string()))),
                        ("GameDataActor", "EventQueryIsGameDataInt") => u32::from(get("Value") == Some(Val::Int(from))),
                        ("GameSystemActor", "EventQueryTalkChoice2") => 0,
                        ("ChallengeSystemActor", "EventQueryMiniGameTimerIsCounting") => 1,
                        q => panic!("NaviHint asks {q:?}"),
                    };
                    i = cases.iter().find(|c| c.val == val)?.ev;
                }
                Kind::Action { next, .. } => {
                    if act_name(f, i).is_some_and(|x| x.1 == "EventReserveBancChange") {
                        return Some((text_of(f, i, "NextBanc")?, text_of(f, i, "NextStartPos")?));
                    }
                    i = *next;
                }
                k => panic!("NaviHint runs {k:?}"),
            }
        }
        panic!("the NaviHint walk does not end");
    }

    #[test]
    fn feat_navi_offers_the_door_dungeon_in_a_moved_boss_room_and_every_other_dungeon_entrance_in_a_whole_build() {
        let Some(st) = stacked() else { return };
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let bf: Bf = Bf::parse(&built(&mut rf, &st.moved, crate::qol::navi_return::FILE)).unwrap();
        let f: &Flow = bf.flows.iter().find(|f| f.name == crate::qol::navi_return::FLOW).unwrap();
        let entrance = |map: &str| -> Option<(String, String)> { crate::qol::navi_return::DUNGEONS.iter().find(|x| x.0 == map).map(|x| (x.1.to_string(), x.2.to_string())) };
        let mut bad: Vec<String> = Vec::new();
        for (map, _, _) in crate::qol::navi_return::DUNGEONS {
            if navi_trip(f, map, 0) != entrance(map) {
                bad.push(format!("navi return: {map} sends Link to {:?}, not its entrance", navi_trip(f, map, 0)));
            }
        }
        for d in (0..8).filter(|d| st.p.to[*d] != *d) {
            let room: &str = BOSSES[st.p.to[d]].map;
            if navi_trip(f, room, d as i32 + 1) != entrance(BOSSES[d].map) {
                bad.push(format!("boss shuffle: {room} entered by the {} door sends Link to {:?}", BOSSES[d].dungeon, navi_trip(f, room, d as i32 + 1)));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn door_trip(f: &Flow, entry: &str, map: &str, from: i32) -> Option<(String, Val)> {
        let Kind::Action { next, .. } = f.events[usize::from(cut(f, entry).ok()?)].kind else { return None };
        let mut i: u16 = next;
        for _ in 0..2000 {
            if i == NONE {
                return None;
            }
            let at: u16 = i;
            let get = |k: &str| -> Option<Val> { f.events[usize::from(at)].kind.params().and_then(|c| c.get(k)).cloned() };
            match &f.events[usize::from(i)].kind {
                Kind::Switch { actor, query, cases, .. } => {
                    let val: u32 = match f.actors[usize::from(*actor)].queries[usize::from(*query)].as_str() {
                        "EventQueryIsGameDataString64" => u32::from(get("Value") != Some(Val::Str(map.to_string()))),
                        "EventQueryIsGameDataInt" => u32::from(get("Value") == Some(Val::Int(from))),
                        _ => 1,
                    };
                    i = cases.iter().find(|c| c.val == val)?.ev;
                }
                Kind::Action { next, .. } => {
                    if act_name(f, i).is_some_and(|x| x.1 == "EventReserveBancChange") {
                        return Some((text_of(f, i, "NextBanc")?, get("NextPosition")?));
                    }
                    i = *next;
                }
                Kind::Sub { next, .. } | Kind::Join { next } => i = *next,
                _ => return None,
            }
        }
        None
    }

    fn door_flow(st: &Stacked) -> Flow {
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let bf: Bf = Bf::parse(&built(&mut rf, &st.moved, &format!("Event/EventFlow/{FLOW}.bfevfl.zs"))).unwrap();
        bf.flows.into_iter().find(|f| f.name == FLOW).unwrap()
    }

    fn back_doors(p: &Pairing) -> Vec<usize> {
        let v: Vec<usize> = (0..8).filter(|d| BOSSES[*d].back && p.to[*d] != *d).collect();
        assert_eq!(v.len(), 3, "the stacked pairing moves every child door");
        v
    }

    fn after_warp(st: &Stacked, flow: &str, entry: &str, from: i32) -> Vec<i32> {
        use crate::flow_extra::sim::{run_from, sim, Scene};
        use crate::flow_sim::state::{State, V};
        let r: std::path::PathBuf = ootrr_game::test_romfs::path();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let f: Flow = Bf::parse(&built(&mut rf, &st.moved, &format!("Event/EventFlow/{flow}.bfevfl.zs"))).unwrap().flows.into_iter().find(|f| f.name == flow).unwrap();
        let mut m: crate::flow_sim::run::Sim = sim(&r, std::collections::HashMap::from([(flow.to_string(), f)])).unwrap();
        for q in ["EventQueryPlayerIsAbleWarp", "EventQueryPlayerIsEnoughMPFaroreWindWarp"] {
            m.opts.answers.insert(q.to_string(), 0);
        }
        let mut s: State = State::new();
        s.v.insert(m.db.reg(FROM), V::I(i64::from(from)));
        let sc: Scene = Scene { flow: flow.to_string(), entry: entry.to_string(), set: Vec::new(), own: Vec::new() };
        let fins: Vec<crate::flow_sim::run::Fin> = run_from(&mut m, &sc, s).unwrap();
        fins.iter().filter(|x| x.m.trans.iter().any(|t| t.starts_with("scene:"))).map(|x| x.m.writes.get(FROM).map_or(from, |v| v.parse::<i32>().unwrap())).collect()
    }

    #[test]
    fn bug_a_child_boss_door_after_a_song_or_farores_wind_out_of_a_moved_boss_room_leads_home_instead_of_to_its_boss() {
        let Some(st) = stacked() else { return };
        let f: Flow = door_flow(st);
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let nb: Bf = Bf::parse(&built(&mut rf, &st.moved, crate::qol::navi_return::FILE)).unwrap();
        let nf: &Flow = nb.flows.iter().find(|f| f.name == crate::qol::navi_return::FLOW).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for d in back_doors(&st.p) {
            let src: usize = st.p.from(d);
            let t: usize = st.p.to[d];
            let want: Option<(String, Val)> = Some((BOSSES[t].map.to_string(), Val::Floats(BOSSES[t].land.pos.to_vec())));
            let home: Option<(String, String)> = crate::qol::navi_return::DUNGEONS.iter().find(|x| x.0 == BOSSES[d].map).map(|x| (x.1.to_string(), x.2.to_string()));
            assert!(home.is_some(), "{} has no Navi return", BOSSES[d].map);
            for (flow, entry) in [("Dm_SY_Ocarina", "OcarinaWarp"), ("WarpEvent", "FaroreWind")] {
                let left: Vec<i32> = after_warp(st, flow, entry, src as i32 + 1);
                assert!(!left.is_empty(), "{flow}:{entry} never changes the map");
                let off: usize = left.iter().filter(|v| navi_trip(nf, BOSSES[d].map, **v) != home).count();
                eprintln!("{} dungeon, Navi, after {flow}: {off} of {} ways lead elsewhere than its entrance", BOSSES[d].dungeon, left.len());
                if off > 0 {
                    bad.push(format!("Navi in {} after {flow} out of {}'s room: {off} of {} ways lead elsewhere than its entrance", BOSSES[d].dungeon, BOSSES[d].name, left.len()));
                }
                for entry in ENTRIES {
                    let wrong: usize = left.iter().filter(|v| door_trip(&f, entry, BOSSES[d].map, **v) != want).count();
                    eprintln!("{} door, {entry}, after {flow}: {wrong} of {} ways lead elsewhere than {}", BOSSES[d].dungeon, left.len(), BOSSES[t].name);
                    if wrong > 0 {
                        bad.push(format!("{} door ({entry}) after {flow} out of {}'s room: {wrong} of {} ways lead elsewhere than {}", BOSSES[d].dungeon, BOSSES[d].name, left.len(), BOSSES[t].name));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn feat_a_child_boss_door_opened_in_a_moved_boss_room_leads_home_and_the_door_is_kept_in_the_save() {
        let Some(st) = stacked() else { return };
        let f: Flow = door_flow(st);
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let list: Byml = Byml::parse(&built(&mut rf, &st.moved, crate::chest_slot::LIST)).unwrap();
        let ints: &[Node] = list.root.get("Data").and_then(|d| d.get("Int")).and_then(|a| a.as_arr()).unwrap();
        assert!(ints.contains(&crate::ap::saved::int_row(FROM)), "{FROM} is not kept in the save");
        let mut bad: Vec<String> = Vec::new();
        for d in back_doors(&st.p) {
            let src: usize = st.p.from(d);
            let want: Option<(String, Val)> = Some((BOSSES[src].map.to_string(), Val::Floats(BOSSES[src].out.pos.to_vec())));
            for entry in ENTRIES {
                let got: Option<(String, Val)> = door_trip(&f, entry, BOSSES[d].map, src as i32 + 1);
                if got != want {
                    bad.push(format!("{} door ({entry}) in {}'s room sends Link to {got:?}, not {want:?}", BOSSES[d].dungeon, BOSSES[d].name));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn swaps(n: &Node, path: &str, a: &arena::Arena, order: &[String], out: &mut Vec<String>) {
        match n {
            Node::Map(m) => m.iter().for_each(|(k, v)| swaps(v, &format!("{path}.{k}"), a, order, out)),
            Node::Arr(v) => v.iter().enumerate().for_each(|(i, x)| swaps(x, &format!("{path}[{i}]"), a, order, out)),
            Node::Str(s) => out.extend(arena::read_exp(a, order, s).unwrap().map(|new| format!("{path}: {s} -> {new}"))),
            _ => {}
        }
    }

    #[test]
    fn feat_the_door_maps_change_only_by_the_door_keys_and_room_flags_over_every_other_edit_in_a_whole_build() {
        let Some(st) = stacked() else { return };
        let mut rf: Romfs = Romfs::open(&ootrr_game::test_romfs::path()).unwrap();
        let order: BM<String, Vec<String>> = arena::orders(&mut rf).unwrap();
        let files: BS<&str> = DOOR_EDITS.iter().map(|e| e.1).chain(arena::ARENAS.iter().flat_map(|a| a.maps.iter().copied())).collect();
        let mut bad: Vec<String> = Vec::new();
        let mut ours: usize = 0;
        for file in files {
            let home: Byml = Byml::parse(&built(&mut rf, &st.home, file)).unwrap();
            let moved: Byml = Byml::parse(&built(&mut rf, &st.moved, file)).unwrap();
            let actors: &[Node] = home.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
            let mut want: Vec<String> = Vec::new();
            for (d, _, h, key, from, to) in DOOR_EDITS.iter().filter(|e| e.1 == file && st.p.to[index(e.0).unwrap()] != index(e.0).unwrap()) {
                let at: usize = actors.iter().position(|a| crate::placement::hash_of(a) == Some(*h)).unwrap_or_else(|| panic!("{d}: door {h} is not in {file}"));
                let p: String = format!(".Actors[{at}].Dynamic.{key}");
                want.push(if from.is_empty() { format!("{p}: added") } else { format!("{p}: {from} -> {to}") });
            }
            for b in arena::moved(&st.p).into_iter().filter(|b| arena::ARENAS[*b].maps.contains(&file)) {
                swaps(&home.root, "", &arena::ARENAS[b], &order[arena::ARENAS[b].quest], &mut want);
            }
            let mut got: Vec<String> = Vec::new();
            crate::entrance_swap::diff(&home.root, &moved.root, "", &mut got);
            want.sort();
            got.sort();
            ours += want.len();
            if want.is_empty() || got != want {
                bad.push(format!("{file}: the build changed {got:#?}, the door edits on top of the others change {want:#?}"));
            }
            if file.ends_with("_Static.bcett.byml.zs") && Byml::parse(&rf.read_zs(file).unwrap()).unwrap().root == home.root {
                bad.push(format!("{file}: no other edit reached it, the test proves nothing there"));
            }
        }
        assert!(ours >= DOOR_EDITS.len(), "{ours}");
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
