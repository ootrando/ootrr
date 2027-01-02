use std::collections::HashMap as Map;
use std::sync::OnceLock as Once;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::Byml;
use crate::enemy_rando::data as ed;
use crate::enemy_rando::gate_lock::{self as gl, Lock, Target};
use crate::enemy_rando::write::Put as Pt;
use crate::difficulty::encounters::KNIGHT;
use crate::gates::locks::enemies::*;
use crate::gates::scene::{self as gs, Scene};
use crate::gates::targets::chest::*;
use crate::gates::targets::wall::*;
use crate::difficulty::saved_flags;
use crate::difficulty::wake;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::gerudo_card::{bool_node, multi_node, AND as AND_PLAIN, OR as OR_PLAIN};
use crate::murmur::murmur3_32;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const PREFIX: &str = "Gimmick_EnemyGate_";
pub const GRAPH: &str = "Logic/Gimmick_AllDay_Skulltula_115c.logic.module.ainb";
pub const NODE: &str = "ActorLogicSimpleActor";
pub const NAME: &str = "InstanceName";
pub const CREATE: &str = "Logic_Create";
pub const DELETE: &str = "Logic_Delete";
pub const RESPAWN: &str = "RespawnTrigger";
pub const INT: usize = 0;
pub const BOOL: usize = 1;
pub const STR: usize = 3;
pub const SEED: &str = "ootrr enemy gates";
pub const AREA: &str = "Area";
pub const AREA_NODE: &str = "ActorLogicAreaActor";
pub const HIT_NODE: &str = "HoldActorObserverBySensorHitInfo";
pub const AND_NODE: &str = "OperateANDFixInputTrue";
pub const SWORD_AND: &str = crate::gerudo_card::AND;
pub const SWORD: &str = "IsGet.Weapon_Sword_Kokiri";
pub const POINTER: &str = "const void";
pub const SHARED: [&str; 2] = ["FarDeleteGroups", "SimultaneousGroups"];
pub const DELAY_NODE: &str = "HoldGeneralDelayBool";
pub const SETTLE_FRAMES: f32 = 180.0;
pub const F32: usize = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub id: u8,
    pub key: String,
    pub name: String,
    pub map: String,
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub spot: [f32; 3],
    pub more: Vec<[f32; 3]>,
    pub spot_kinds: Vec<String>,
    pub spot_ids: Vec<String>,
    pub also: Vec<([f32; 3], [f32; 3])>,
    pub sink: f32,
    pub radius: f32,
    pub new_kind: String,
    pub more_kind: String,
    pub loose: Vec<[f32; 3]>,
    pub scale: f32,
    pub closed_forest_only: bool,
    pub held: bool,
    pub beyond_dungeon_door: bool,
    pub cameras: ed::GateCameras,
    pub zone: Option<([f32; 3], [f32; 3], f32)>,
    pub watched_vanilla: Vec<u64>,
    pub target: Target,
    pub lock: Lock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shuffle {
    Off,
    Dungeons,
    Wide,
}

impl Shuffle {
    pub fn from_setting(v: &str) -> Shuffle {
        match v {
            "off" => Shuffle::Off,
            "dungeons" => Shuffle::Dungeons,
            _ => Shuffle::Wide,
        }
    }
}

fn f3(p: [f64; 3]) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn traced(g: &ed::Gate) -> bool {
    g.by_enemies() && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))
}

pub fn build(d: &ed::Data) -> Res<Vec<Gate>> {
    let mut out: Vec<Gate> = Vec::new();
    for (id, dg) in d.gates.iter() {
        let Some(t) = &dg.target else {
            continue;
        };
        let w: String = format!("{} {id}", ed::GATES_FILE);
        let n: u8 = id.strip_prefix("extra/gate_").and_then(|s| s.parse().ok()).ok_or_else(|| E::Msg(format!("{w}: a custom gate is named extra/gate_NN")))?;
        let l: &Lock = gl::pick(d, dg).ok_or_else(|| E::Msg(format!("{w}: no lock this build knows")))?;
        let mut spots: Vec<[f32; 3]> = Vec::new();
        let mut spot_kinds: Vec<String> = Vec::new();
        let mut seen_spots: Vec<String> = Vec::new();
        while let Some(p) = d.placement(&format!("extra/gate/{n:02}/{}", spots.len())) {
            seen_spots.push(format!("extra/gate/{n:02}/{}", spots.len()));
            spots.push(f3(p.pos));
            spot_kinds.push(p.kind.clone());
        }
        let mut watched_vanilla: Vec<u64> = Vec::new();
        let mut first_vanilla_pos: Option<[f32; 3]> = None;
        for gw in &dg.watches {
            let Some(p) = d.placement(&gw.placement) else {
                continue;
            };
            if p.source == ed::Source::Vanilla {
                if let Some(h) = p.hash {
                    watched_vanilla.push(h);
                    if first_vanilla_pos.is_none() {
                        first_vanilla_pos = Some(f3(p.pos));
                    }
                }
            } else if !seen_spots.contains(&gw.placement) {
                seen_spots.push(gw.placement.clone());
                spots.push(f3(p.pos));
                spot_kinds.push(p.kind.clone());
            }
        }
        let new_kind: String = spot_kinds
            .iter()
            .find(|k| !k.is_empty())
            .cloned()
            .or_else(|| l.guard_kind.clone())
            .unwrap_or_default();
        let own: Option<[f32; 3]> = match &dg.barrier {
            Some(b) if dg.held || l.guard_kind.is_none() => b.spot.or(first_vanilla_pos),
            Some(_) => None,
            None => l.zone.as_ref().map(|z| f3(z.center)).or(first_vanilla_pos),
        };
        let (spot, more): (&[f32; 3], &[[f32; 3]]) = match (spots.split_first(), own.as_ref()) {
            (Some((s, m)), _) => (s, m),
            (None, Some(s)) => (s, &[]),
            (None, None) => return Err(E::Msg(format!("{w}: no watched guard placement for the first guard"))),
        };
        let ((a, b0), rest, sink, radius, loose, scale, closed): (([f64; 3], [f64; 3]), &[([f64; 3], [f64; 3])], f64, f64, &[[f64; 3]], f64, bool) = match &dg.barrier {
            Some(b) => {
                let Some((first, rest)) = b.walls.split_first() else {
                    return Err(E::Msg(format!("{w}: barrier walls is empty")));
                };
                (*first, rest, b.sink, b.radius, b.loose.as_slice(), b.scale, b.closed_forest_only)
            }
            None => {
                let c: [f64; 3] = spot.map(f64::from);
                ((c, c), &[][..], 0.0, f64::from(RADIUS), &[][..], 1.0, false)
            }
        };
        out.push(Gate {
            id: n,
            key: id.clone(),
            name: match t {
                Target::Wall { name, .. } | Target::Chest { name, .. } => name.clone(),
            },
            map: t.map().to_string(),
            a: f3(a),
            b: f3(b0),
            spot: *spot,
            more: more.to_vec(),
            spot_kinds,
            spot_ids: seen_spots,
            also: rest.iter().map(|(x, y)| (f3(*x), f3(*y))).collect(),
            sink: sink as f32,
            radius: radius as f32,
            new_kind,
            more_kind: l.more_kind.clone().unwrap_or_default(),
            loose: loose.iter().map(|p| f3(*p)).collect(),
            scale: scale as f32,
            closed_forest_only: closed,
            held: dg.held || !traced(dg),
            beyond_dungeon_door: dg.beyond_dungeon_door,
            cameras: dg.cameras,
            zone: l.zone.as_ref().map(|z| (f3(z.center), [z.half[0] as f32, z.height as f32, z.half[1] as f32], z.yaw as f32)),
            watched_vanilla,
            target: t.clone(),
            lock: l.clone(),
        });
    }
    Ok(out)
}

pub fn table() -> Res<&'static [Gate]> {
    static T: Once<Result<Vec<Gate>, String>> = Once::new();
    match T.get_or_init(|| ed::data().and_then(build).map_err(|e| e.to_string())) {
        Ok(v) => Ok(v.as_slice()),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

pub fn all() -> &'static [Gate] {
    table().unwrap_or(&[])
}

pub fn dir_of(g: &Gate) -> &str {
    folder(&g.map)
}

fn folder(map: &str) -> &str {
    map.split('_').next().unwrap_or(map)
}

pub fn file(g: &Gate, kind: &str) -> String {
    map_file(&g.map, kind)
}

pub(crate) fn map_file(map: &str, kind: &str) -> String {
    format!("Banc/{}/{map}_{kind}.bcett.byml.zs", folder(map))
}

pub fn variants(map: &str) -> Vec<&'static str> {
    crate::sot_swap::AREAS.iter().filter(|a| a.adult == map).filter_map(|a| a.alt.map(|x| x.1)).collect()
}

pub fn flag_of(g: &Gate) -> String {
    match g.target.chest() {
        Some(h) => saved_flags::name(CHEST_KIND, dir_of(g), h),
        None => saved_flags::name(SAVED_KIND, &g.map, u64::from(g.id)),
    }
}

pub fn makes(g: &Gate) -> bool {
    !g.new_kind.is_empty()
}

pub(crate) fn spot_id(g: &Gate, j: usize) -> String {
    match g.spot_ids.get(j) {
        Some(id) => id.clone(),
        None => format!("extra/gate/{:02}/{j}", g.id),
    }
}

pub fn spot_kind(g: &Gate, j: usize) -> &str {
    match g.spot_kinds.get(j).map(String::as_str).filter(|k| !k.is_empty()) {
        Some(k) => k,
        None => if j == 0 || g.more_kind.is_empty() { &g.new_kind } else { &g.more_kind },
    }
}

pub fn bare(id: &str) -> bool {
    id.strip_prefix("extra/gate/").and_then(|r| r.split('/').next()).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| all().iter().any(|g| g.id == n && !makes(g)))
}

pub fn turn(g: &Gate) -> f32 {
    turn_from(g, g.spot)
}

pub fn turn_from(g: &Gate, at: [f32; 3]) -> f32 {
    let m: [f32; 3] = mid(g);
    (m[0] - at[0]).atan2(m[2] - at[2])
}

pub const MARKET_EXIT: u8 = 11;

pub fn active(g: &Gate, forest_open: bool, mido_gone: bool, entrances: Shuffle) -> bool {
    let shuffle_ok: bool = match (entrances, g.target.chest()) {
        (Shuffle::Off, _) => true,
        (Shuffle::Dungeons, None) => !g.beyond_dungeon_door,
        (Shuffle::Dungeons, Some(_)) => gl::map_age(&g.map) != ed::Age::Both,
        (Shuffle::Wide, _) => false,
    };
    shuffle_ok && !(g.closed_forest_only && (forest_open || mido_gone))
}

pub fn shuffle_note(entrances: Shuffle) -> Option<String> {
    note_of(all(), entrances)
}

fn note_of(gates: &[Gate], entrances: Shuffle) -> Option<String> {
    let off = |chest: Option<bool>| -> String { gates.iter().filter(|g| !g.held && chest.is_none_or(|c| g.target.chest().is_some() == c) && !active(g, false, false, entrances)).map(|g| format!("{} (gate {})", g.name, g.id)).collect::<Vec<String>>().join(", ") };
    match entrances {
        Shuffle::Off => None,
        Shuffle::Dungeons => {
            let chests: String = off(Some(true));
            let more: String = if chests.is_empty() { String::new() } else { format!(" These chest gates are left out, as their chest is in or behind a dungeon: {chests}.") };
            Some(format!("Because dungeon entrances are shuffled, these gates are left out, as a dungeon door lies beyond them: {}.{more}", off(Some(false))))
        }
        Shuffle::Wide => Some(format!("Because overworld entrances are shuffled, every gate is left out: {}.", off(None))),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub module: String,
    pub graph: String,
    pub guards: Vec<String>,
    pub modes: Vec<Mode>,
    pub hands: Vec<String>,
    pub area: String,
    pub counters: Vec<(usize, String)>,
    pub sword: bool,
    pub soul_flags: Vec<Option<String>>,
    pub soul: Option<String>,
}

pub fn id_for(gyaml: &str, seed: &str, taken: &[String]) -> String {
    let mut n: u32 = murmur3_32(seed.as_bytes(), 0) & 0xffff;
    let mut id: String = format!("{gyaml}_{n:04x}");
    while taken.contains(&id) {
        n = (n + 1) & 0xffff;
        id = format!("{gyaml}_{n:04x}");
    }
    id
}

pub fn names(g: &Gate, kinds: &[String], modes: &[Mode], hand_kinds: &[String]) -> Plan {
    let mut taken: Vec<String> = Vec::new();
    let mut guards: Vec<String> = Vec::new();
    for (j, k) in kinds.iter().enumerate() {
        let id: String = id_for(k, &format!("{SEED} gate {} guard {j}", g.id), &taken);
        taken.push(id.clone());
        guards.push(id);
    }
    let mut hands: Vec<String> = Vec::new();
    for (j, k) in hand_kinds.iter().enumerate() {
        let id: String = id_for(k, &format!("{SEED} gate {} hand {j}", g.id), &taken);
        taken.push(id.clone());
        hands.push(id);
    }
    let area: String = id_for(AREA, &format!("{SEED} gate {} area", g.id), &taken);
    taken.push(area.clone());
    let mut counters: Vec<(usize, String)> = Vec::new();
    for j in 0..kinds.len() {
        for i in 0..count(g) {
            let id: String = id_for(BARRIER, &format!("{SEED} gate {} barrier {j} {i}", g.id), &taken);
            taken.push(id.clone());
            counters.push((j, id));
        }
    }
    let tag: u32 = murmur3_32(format!("{SEED} gate {} module", g.id).as_bytes(), 0) & 0xffff;
    let name: String = format!("{PREFIX}{:02}_{tag:04x}", g.id);
    Plan { module: format!("Logic/Module/{PREFIX}{:02}/{name}.logic.module.ain", g.id), graph: format!("Logic/{name}.logic.module.ainb"), guards, modes: modes.to_vec(), hands, area, counters, sword: false, soul_flags: Vec::new(), soul: None }
}

fn named(a: &Ainb, id: &str) -> Vec<usize> {
    (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id)).collect()
}

fn delay(a: &mut Ainb, seed: &str, from: usize, plug: i16, frames: f32) -> Res<usize> {
    let mut s: Spec = Spec::node(DELAY_NODE, seed)
        .prop(BOOL, "NoEventPause", 0u32.to_le_bytes().to_vec())
        .idle(INT, "DelayBoolValue", 1u32.to_le_bytes().to_vec())
        .linked(BOOL, "Bool", from, plug)
        .constant(F32, "Frame", frames.to_le_bytes().to_vec())
        .out(BOOL, "Bool");
    s.role = QUERY;
    a.add_node(&s)
}

fn kept(a: &mut Ainb, area: &str, beaten: usize) -> Res<(usize, usize)> {
    let unbeaten: usize = multi_node(a, OR_PLAIN, &format!("{SEED} {area} unbeaten"), &[(beaten, 0)])?;
    let fresh: usize = gs::one_input(a, gs::LATCH, &format!("{SEED} {area} fresh"), unbeaten, 0)?;
    let before: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {area} beaten before"), &[(beaten, 0), (fresh, 0)])?;
    Ok((fresh, before))
}

pub(crate) fn fresh_ids(a: &Ainb, p: &Plan) -> Res<()> {
    for id in p.guards.iter().chain(p.hands.iter()).chain(std::iter::once(&p.area)).chain(p.counters.iter().map(|(_, c)| c)) {
        if !named(a, id).is_empty() {
            return Err(E::Msg(format!("enemy gates: the graph already has a node named {id}")));
        }
    }
    Ok(())
}

pub(crate) fn checked(a: &Ainb) -> Res<()> {
    let bad: Vec<String> = audit(a);
    if bad.is_empty() { Ok(()) } else { Err(E::Msg(format!("the gate graph no longer checks out: {}", bad.join(", ")))) }
}

fn zone(a: &mut Ainb, p: &Plan) -> Res<(usize, Option<(usize, u16)>)> {
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let area_name: Vec<u8> = a.pool.add(&p.area).to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();
    let seed_a: String = format!("{SEED} {} node", p.area);
    let seed_h: String = format!("{SEED} {} hit", p.area);
    let seed_i: String = format!("{SEED} {} inside", p.area);
    let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
        .prop(STR, "AddLayer", empty)
        .prop(STR, NAME, area_name)
        .prop(STR, "Layer", player.clone())
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero.clone())
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .out_ptr("SensorHitInfo", POINTER);
    area.role = QUERY;
    let area_at: usize = a.add_node(&area)?;
    let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
        .prop(BOOL, "NoEventPause", zero.clone())
        .idle(INT, "ActorNum", one.clone())
        .idle(BOOL, "IsRecordContactActorLink", zero.clone())
        .idle(BOOL, "SendMessage", zero.clone())
        .constant(STR, "ActorName", player)
        .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
        .out(BOOL, "IsHit")
        .spare(BOOL, "IsNotHit")
        .spare_ptr("ContactActorLinkPtr", POINTER);
    hit.role = QUERY;
    let hit_at: usize = a.add_node(&hit)?;
    let mut gates_on: Vec<(usize, u16)> = Vec::new();
    if p.sword {
        gates_on.push((bool_node(a, SWORD, &format!("{SEED} {} sword", p.area))?, 0));
    }
    if let Some(ref sf) = p.soul {
        gates_on.push((bool_node(a, sf, &format!("{SEED} {} soul", p.area))?, 0));
    }
    let armed: Option<(usize, u16)> = match gates_on.as_slice() {
        [] => None,
        &[one] => Some(one),
        many => Some((multi_node(a, SWORD_AND, &format!("{SEED} {} armed", p.area), many)?, 1)),
    };
    let mut inside: Spec = Spec::node(AND_NODE, &seed_i)
        .linked(BOOL, "BoolMulti", hit_at, 0)
        .idle(BOOL, "UpdateOnce", zero.clone())
        .spare(BOOL, "False")
        .out(BOOL, "True");
    inside.role = QUERY;
    let held_at: usize = a.add_node(&inside)?;
    Ok((held_at, armed))
}

pub fn wire(a: &mut Ainb, p: &Plan) -> Res<usize> {
    fresh_ids(a, p)?;
    let (held_at, sword): (usize, Option<(usize, u16)>) = zone(a, p)?;
    let soul_at: Option<usize> = match p.soul_flags.iter().find_map(|f| f.as_deref()) {
        Some(f) => Some(bool_node(a, f, &format!("{SEED} {} soul", p.area))?),
        None => None,
    };
    let armed: Option<(usize, u16)> = match (sword, soul_at) {
        (Some(w), Some(s)) => Some((multi_node(a, SWORD_AND, &format!("{SEED} {} armed", p.area), &[w, (s, 0)])?, 1)),
        (Some(w), None) => Some(w),
        (None, Some(s)) => Some((s, 0)),
        (None, None) => None,
    };
    let inside_at: usize = match armed {
        Some(s) => multi_node(a, SWORD_AND, &format!("{SEED} {} inside sword", p.area), &[(held_at, 1), s])?,
        None => held_at,
    };
    let mut at: Vec<usize> = Vec::new();
    for (j, id) in p.guards.iter().enumerate() {
        at.push(actor_node(a, id, p.modes[j], inside_at, armed, true, None)?);
    }
    let done: Vec<(usize, i16)> = if p.counters.is_empty() { Vec::new() } else { guards_done(a, p, &at)? };
    for id in &p.hands {
        actor_node(a, id, Mode::Trigger, inside_at, armed, false, None)?;
    }
    for (j, id) in &p.counters {
        barrier_node(a, id, done[*j], inside_at, None)?;
    }
    checked(a)?;
    Ok(p.guards.len() + p.hands.len() + p.counters.len() + 3)
}

pub(crate) struct Fight {
    pub(crate) lock: usize,
    pub(crate) before: usize,
    pub(crate) open: gs::Signal,
}

pub(crate) fn fight(a: &mut Ainb, p: &Plan, flag: &str, lock: &Scene, shown: &Scene) -> Res<Fight> {
    let (held_at, armed): (usize, Option<(usize, u16)>) = zone(a, p)?;
    let beaten: usize = saved_flags::logic_get(a, flag, &format!("{SEED} {} beaten", p.area))?;
    let (fresh, before): (usize, usize) = kept(a, &p.area, beaten)?;
    let mut ins: Vec<(usize, u16)> = vec![(held_at, 1), (fresh, 1)];
    if let Some(s) = armed {
        ins.push(s);
        for (j, sf) in p.soul_flags.iter().enumerate() {
            if let Some(f) = sf {
                ins.push((bool_node(a, f, &format!("{SEED} {} enter soul", p.guards[j]))?, 0));
            }
        }
    }
    let enter: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} enter", p.area), &ins)?;
    let quiet: usize = gs::quiet(a, &format!("{SEED} {}", p.area))?;
    let go: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} enter loud", p.area), &[(enter, 1), (quiet, 0)])?;
    let calm: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} enter quiet", p.area), &[(enter, 1), (quiet, 1)])?;
    let l: gs::Signal = gs::lock(a, lock, (go, 1), &[(calm, 1)])?;
    let mut at: Vec<usize> = Vec::new();
    for (j, id) in p.guards.iter().enumerate() {
        at.push(actor_node(a, id, p.modes[j], l.latch, armed, true, Some(before))?);
    }
    let done: Vec<(usize, i16)> = guards_done(a, p, &at)?;
    for id in &p.hands {
        actor_node(a, id, Mode::Trigger, l.latch, armed, false, Some(before))?;
    }
    let settled: usize = delay(a, &format!("{SEED} {} settled", p.area), l.latch, 1, SETTLE_FRAMES)?;
    let mut all: Vec<(usize, u16)> = vec![(settled, 0)];
    all.extend(done.iter().map(|&(n, plug)| (n, plug as u16)));
    let dead: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} all dead", p.area), &all)?;
    let won: usize = gs::one_input(a, gs::LATCH, &format!("{SEED} {} won", p.area), dead, 1)?;
    saved_flags::logic_set(a, flag, &format!("{SEED} {} save", p.area), won, 1)?;
    let go_open: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} win loud", p.area), &[(won, 1), (quiet, 0)])?;
    let calm_open: usize = multi_node(a, AND_PLAIN, &format!("{SEED} {} win quiet", p.area), &[(won, 1), (quiet, 1)])?;
    let o: gs::Signal = gs::open(a, shown, (go_open, 1), &[(calm_open, 1)])?;
    Ok(Fight { lock: l.latch, before, open: o })
}

pub(crate) fn source(rf: &mut Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

pub(crate) struct Loaded {
    pub(crate) map: String,
    pub(crate) path_s: String,
    pub(crate) path_d: String,
    pub(crate) dict_s: u32,
    pub(crate) dict_d: u32,
    pub(crate) raw_s: Vec<u8>,
    pub(crate) raw_d: Vec<u8>,
    pub(crate) ys: Byml,
    pub(crate) yd: Byml,
    pub(crate) moved: bool,
}

pub(crate) fn load(rf: &mut Romfs, have: Have, map: &str) -> Res<Loaded> {
    let (ps, pd): (String, String) = (map_file(map, "Static"), map_file(map, "Dynamic"));
    let zs_s: Vec<u8> = source(rf, have, &ps)?;
    let zs_d: Vec<u8> = source(rf, have, &pd)?;
    let raw_s: Vec<u8> = rf.zs.decompress(&zs_s)?;
    let raw_d: Vec<u8> = rf.zs.decompress(&zs_d)?;
    Ok(Loaded { map: map.to_string(), path_s: ps, path_d: pd, dict_s: dict_id(&zs_s).unwrap_or(BANC_DICT), dict_d: dict_id(&zs_d).unwrap_or(BANC_DICT), ys: Byml::parse(&raw_s)?, yd: Byml::parse(&raw_d)?, raw_s, raw_d, moved: false })
}

pub(crate) fn loaded(rf: &mut Romfs, have: Have, maps: &mut Vec<Loaded>, map: &str) -> Res<usize> {
    match maps.iter().position(|m| m.map == map) {
        Some(i) => Ok(i),
        None => {
            maps.push(load(rf, have, map)?);
            Ok(maps.len() - 1)
        }
    }
}

pub fn stage(rf: &mut Romfs, have: Have, gates: &[Gate]) -> Res<Vec<Out>> {
    stage_with_kinds(rf, have, gates, &Map::new())
}

pub fn stage_with_kinds(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>) -> Res<Vec<Out>> {
    Ok(stage_with_puts(rf, have, gates, overrides)?.0)
}

pub fn stage_with_puts(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>) -> Res<(Vec<Out>, Vec<Pt>)> {
    stage_with_souls(rf, have, gates, overrides, false)
}

pub fn stage_with_souls(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>, souls: bool) -> Res<(Vec<Out>, Vec<Pt>)> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    stage_with_mode(rf, have, gates, overrides, mode)
}

pub fn stage_with_mode(rf: &mut Romfs, have: Have, gates: &[Gate], overrides: &Map<String, String>, mode: crate::enemy_souls::Mode) -> Res<(Vec<Out>, Vec<Pt>)> {
    stage_in(rf, have, ed::data()?, gates, overrides, mode)
}

pub fn stage_in(rf: &mut Romfs, have: Have, d: &ed::Data, gates: &[Gate], overrides: &Map<String, String>, mode: crate::enemy_souls::Mode) -> Res<(Vec<Out>, Vec<Pt>)> {
    let ed_data: Option<&ed::Data> = if mode.on() { Some(d) } else { None };
    let mut maps: Vec<Loaded> = Vec::new();
    let mut plans: Vec<(Plan, String, Scene, Scene)> = Vec::new();
    let mut chests: Vec<Chest> = Vec::new();
    let mut puts: Vec<Pt> = Vec::new();
    if gates.iter().any(|g| g.target.chest().is_some()) {
        let cat: crate::catalog::Catalog = crate::catalog::Catalog::parse(crate::slice::data::CATALOG_JSON)?;
        for g in gates.iter().filter(|g| g.target.chest().is_some()) {
            checked_chest(rf, d, &cat, g)?;
        }
    }
    for g in gates {
        if let Some(h) = g.target.chest() {
            chests.extend(stage_chest(rf, have, ed_data, g, h, overrides, mode, &mut maps, &mut puts)?);
            continue;
        }
        let at: usize = loaded(rf, have, &mut maps, &g.map)?;
        let m: &mut Loaded = &mut maps[at];
        let mut yd: Byml = m.yd.clone();
        let raws: [&[u8]; 2] = [&m.raw_s, &m.raw_d];
        let Some(found) = resolve_with(&m.ys, &mut yd, &raws, g, overrides)? else {
            continue;
        };
        if found.add.iter().any(|n| actors(&m.yd).iter().any(|a| hash_of(a) == hash_of(n))) {
            m.moved = true;
        }
        m.yd = yd;
        puts.extend(puts_of(g, &found, &m.path_s)?);
        let soul_flags: Vec<Option<String>> = match ed_data {
            Some(d) => guard_souls(d, g, &found, mode, overrides),
            None => Vec::new(),
        };
        let plan: Plan = place_with(&mut m.ys, &raws, g, &found, &soul_flags)?;
        let (lock, wall): (Scene, Scene) = gs::place_gate(&mut m.ys, &m.yd, &raws, g, &found, &plan)?;
        plans.push((plan, flag_of(g), lock, wall));
    }
    let mut outs: Vec<Out> = Vec::new();
    for m in &maps {
        let bs: Vec<u8> = m.ys.write()?;
        outs.push(Out { path: m.path_s.clone(), old: m.raw_s.len(), new: bs.len(), z: zs::compress_raw(&bs, Some(m.dict_s))? });
        if m.moved {
            let bd: Vec<u8> = m.yd.write()?;
            outs.push(Out { path: m.path_d.clone(), old: m.raw_d.len(), new: bd.len(), z: zs::compress_raw(&bd, Some(m.dict_d))? });
        }
    }
    if plans.is_empty() && chests.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    crate::custom_enemies::anchors::attach(rf, overrides.values().map(String::as_str), &mut outs)?;
    let mut flags: Vec<&str> = plans.iter().map(|(_, f, _, _)| f.as_str()).collect();
    for c in &chests {
        if !flags.contains(&c.flag.as_str()) {
            flags.push(&c.flag);
        }
    }
    outs.push(crate::qol::edit_zs(rf, have, crate::chest_slot::LIST, |raw| saved_flags::register_list(raw, &flags))?);
    let was: Vec<u8> = source(rf, have, GRAPH)?;
    for (p, f, lock, wall) in &plans {
        let mut a: Ainb = Ainb::parse(&was)?;
        wire_gate(&mut a, p, f, lock, wall)?;
        let g: Vec<u8> = a.write()?;
        outs.push(Out { path: p.graph.clone(), old: 0, new: g.len(), z: g });
    }
    for c in &chests {
        if outs.iter().any(|o| o.path == c.plan.graph) {
            continue;
        }
        let mut a: Ainb = Ainb::parse(&was)?;
        wire_chest(&mut a, &c.plan, &c.flag, &c.lock, &c.scene, c.hash)?;
        let g: Vec<u8> = a.write()?;
        outs.push(Out { path: c.plan.graph.clone(), old: 0, new: g.len(), z: g });
    }
    if (gates.iter().any(|x| x.new_kind == KNIGHT || x.spot_kinds.iter().any(|k| k == KNIGHT)) || overrides.values().any(|k| k == KNIGHT)) && have(wake::PACK).is_none() {
        outs.extend(wake::stage(rf, have)?);
    }
    if ed_data.is_some() && plans.iter().any(|(p, _, _, _)| p.soul_flags.iter().any(|f| f.is_some())) {
        outs.extend(stage_barrier_soul_pack(rf, have)?);
    }
    Ok((outs, puts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Node;
    use crate::difficulty::ambush::{actor, euler, text, vec3};
    use crate::difficulty::encounters::{HAND, RING};
    use crate::enemy_souls::souls::FLAG_PREFIX as FP;
    use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
    use crate::pickup_pack::tag::{Table, TAG};
    use crate::sarc::{self, Entry};

    #[test]
    fn saved_flag_names_stay_the_same_so_old_saves_keep_their_beaten_gates() {
        let by_key = |k: &str| -> &Gate { table().unwrap().iter().find(|g| g.key == k).unwrap() };
        assert_eq!(SAVED_KIND, "Gate");
        assert_eq!(CHEST_KIND, "Chest");
        assert_eq!(flag_of(by_key("extra/gate_01")), "Ootrr_Gate_SacredForestMeadow_Child_0000000000000001");
        assert_eq!(flag_of(by_key("extra/gate_24")), "Ootrr_Chest_HyruleField_10266fe15a73cb29");
        assert_eq!(flag_of(by_key("extra/gate_25")), "Ootrr_Gate_DeathMountainTrail_Child_0000000000000019");
    }

    fn gs() -> &'static [Gate] {
        table().unwrap()
    }

    fn ws() -> Vec<&'static Gate> {
        gs().iter().filter(|g| g.target.chest().is_none()).collect()
    }

    static G: std::sync::LazyLock<Gate> = std::sync::LazyLock::new(|| Gate { id: 9, key: "extra/gate_9".to_string(), name: "t".to_string(), map: "T_Child".to_string(), a: [0.0, 5.0, 0.0], b: [6.0, 6.0, 0.0], spot: [3.0, 5.0, 10.0], more: Vec::new(), spot_kinds: Vec::new(), spot_ids: Vec::new(), also: Vec::new(), sink: 0.0, radius: RADIUS, new_kind: "Enemy_New".to_string(), more_kind: String::new(), loose: Vec::new(), scale: 1.0, closed_forest_only: false, held: false, beyond_dungeon_door: false, cameras: ed::GateCameras::default(), zone: None, watched_vanilla: Vec::new(), target: Target::Wall { name: String::new(), map: String::new() }, lock: Lock { kind: gl::Kind::Enemies, guard_kind: None, more_kind: None, zone: None } });

    #[test]
    fn a_gate_from_the_editor_parses_and_is_held_out() {
        let g99: &str = r#""extra/gate_99": {"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": null, "watches": [], "targets": [{"kind": "wall", "style": "enemy_barrier_08", "name": "t19", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "loose": [], "scale": 1.0, "closed_forest_only": false, "spot": [-6.5, 114.5, -70.0]}], "locks": [], "can_have": {"enemies": {"guard_kind": null, "more_kind": null, "zone": {"center": [-6.4, 103.81, -53.4], "half": [10.0, 10.0], "height": 8.0, "yaw": 0.0}}}, "can_be_swapped": false, "cannot_be_swapped_reason": "new gate, no guard yet", "challenge": null, "special": null, "can_be_used": false, "cannot_be_used_reason": "new gate, no guard yet"}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let text: String = format!("{base},\n{g99}\n}}");
        let d: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &text).unwrap();
        let b: &ed::Barrier = d.gates["extra/gate_99"].barrier.as_ref().unwrap();
        assert_eq!(b.spot, Some([-6.5, 114.5, -70.0]));
        assert!(b.held && b.guard_kind.is_none());
        let real: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, ed::GATES).unwrap();
        assert!(real.gates.values().all(|g| g.barrier.as_ref().is_none_or(|b| b.spot.is_none() || b.guard_kind.is_none() || !g.watches.is_empty())));
        let built: Vec<Gate> = build(&d).unwrap();
        let old: Vec<Gate> = build(&real).unwrap();
        assert_eq!(built.len(), old.len() + 1);
        let n: &Gate = built.iter().find(|g| g.id == 99).unwrap();
        assert!(n.held && !makes(n) && n.spot == [-6.5, 114.5, -70.0]);
        assert_eq!(area_yaw(n), 0.0);
        assert!(built.iter().filter(|g| g.id != 99).zip(old.iter()).all(|(x, y)| x.id == y.id && x.spot == y.spot && x.held == y.held));
    }

    #[test]
    fn bug_extra_hand_watched_guard_alongside_numbered_guard_is_not_dropped() {
        let base_g: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let base_p: &str = ed::PLACEMENTS.trim_end().strip_suffix(']').unwrap().trim_end();
        let g96: &str = r#""extra/gate_96": {"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": {"locations": ["Somewhere"], "exits": [], "entries": []}, "watches": [{"placement": "extra/gate/96/0", "reads": ["Dead", "Logic_Alive"], "counted": true}, {"placement": "extra/hand/test96hand000001", "reads": ["Dead", "Logic_Alive"], "counted": true}], "targets": [{"kind": "wall", "style": "enemy_barrier_08", "name": "t96", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "loose": [], "scale": 1.0, "closed_forest_only": false}], "locks": [], "can_have": {"enemies": {"guard_kind": "Enemy_Scrub_Mad", "more_kind": null, "zone": null}}, "can_be_swapped": false, "cannot_be_swapped_reason": "test gate", "challenge": null, "special": null, "can_be_used": true, "cannot_be_used_reason": null}"#;
        let p96: &str = r#"{"id": "extra/gate/96/0", "hash": null, "source": "extra", "setting": "enemy_gates", "shuffle": true, "map": "SacredForestMeadow", "room": null, "age": "child", "kind": "Enemy_Scrub_Mad", "scale": null, "scope": "enemy", "pos": [1.0, 2.0, 3.0], "rot_y": 0.0, "spot": {"offers": [{"anchor": "floor", "clear_radius": 1.0, "headroom": 12.0}], "floor_drop": 0.0, "water_depth": null, "nearest_open": null, "has_voids": false, "offers_from": "point", "water_near": false}, "drop": {"location": null}, "can_be_swapped": false, "cannot_be_swapped_reason": "test", "always": true, "origin": "hand", "gate": "extra/gate_96", "soul_exempt": false}, {"id": "extra/hand/test96hand000001", "hash": null, "source": "extra", "setting": "more_enemies", "shuffle": true, "map": "SacredForestMeadow", "room": null, "age": "child", "kind": "Enemy_Scrub_Mad", "scale": null, "scope": "enemy", "pos": [4.0, 5.0, 6.0], "rot_y": 0.0, "spot": {"offers": [{"anchor": "floor", "clear_radius": 1.0, "headroom": 12.0}], "floor_drop": 0.0, "water_depth": null, "nearest_open": null, "has_voids": false, "offers_from": "point", "water_near": false}, "drop": {"location": null}, "can_be_swapped": false, "cannot_be_swapped_reason": "test", "always": false, "origin": "hand", "gate": "extra/gate_96"}"#;
        let d: ed::Data = ed::Data::parse(ed::KINDS, &format!("{base_p},\n{p96}\n]"), &format!("{base_g},\n{g96}\n}}")).unwrap();
        let built: Vec<Gate> = build(&d).unwrap();
        let g: &Gate = built.iter().find(|x| x.id == 96).unwrap();
        assert_eq!(g.spot, [1.0, 2.0, 3.0]);
        assert_eq!(g.more, vec![[4.0, 5.0, 6.0]]);
    }

    #[test]
    fn bug_watched_placement_kind_overrides_stale_gate_guard_kind() {
        let base_g: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let base_p: &str = ed::PLACEMENTS.trim_end().strip_suffix(']').unwrap().trim_end();
        let g95: &str = r#""extra/gate_95": {"source": "extra", "setting": "enemy_gates", "map": "LostWood", "room": null, "module": null, "timed": false, "opens": {"locations": ["Somewhere"], "exits": [], "entries": []}, "watches": [{"placement": "extra/gate/95/1", "reads": ["Dead", "Logic_Alive"], "counted": true}, {"placement": "extra/gate/95/2", "reads": ["Dead", "Logic_Alive"], "counted": true}], "targets": [{"kind": "wall", "style": "enemy_barrier_08", "name": "t95", "map": "LostWood_Adult", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "loose": [], "scale": 1.0, "closed_forest_only": false}], "locks": [], "can_have": {"enemies": {"guard_kind": "Enemy_Stalfos", "more_kind": null, "zone": null}}, "can_be_swapped": false, "cannot_be_swapped_reason": "test gate", "challenge": null, "special": null, "can_be_used": true, "cannot_be_used_reason": null}"#;
        let p95: &str = r#"{"id": "extra/gate/95/1", "hash": null, "source": "extra", "setting": "enemy_gates", "shuffle": true, "map": "LostWood", "room": null, "age": "adult", "kind": "Enemy_Wolfos", "scale": null, "scope": "enemy", "pos": [1.0, 2.0, 3.0], "rot_y": 0.0, "spot": {"offers": [{"anchor": "floor", "clear_radius": 1.0, "headroom": 12.0}], "floor_drop": 0.0, "water_depth": null, "nearest_open": null, "has_voids": false, "offers_from": "point", "water_near": false}, "drop": {"location": null}, "can_be_swapped": false, "cannot_be_swapped_reason": "test", "always": true, "origin": "hand", "gate": "extra/gate_95", "soul_exempt": false}, {"id": "extra/gate/95/2", "hash": null, "source": "extra", "setting": "enemy_gates", "shuffle": true, "map": "LostWood", "room": null, "age": "adult", "kind": "Enemy_Lizalfos", "scale": null, "scope": "enemy", "pos": [4.0, 5.0, 6.0], "rot_y": 0.0, "spot": {"offers": [{"anchor": "floor", "clear_radius": 1.0, "headroom": 12.0}], "floor_drop": 0.0, "water_depth": null, "nearest_open": null, "has_voids": false, "offers_from": "point", "water_near": false}, "drop": {"location": null}, "can_be_swapped": false, "cannot_be_swapped_reason": "test", "always": true, "origin": "hand", "gate": "extra/gate_95", "soul_exempt": false}"#;
        let d: ed::Data = ed::Data::parse(ed::KINDS, &format!("{base_p},\n{p95}\n]"), &format!("{base_g},\n{g95}\n}}")).unwrap();
        let built: Vec<Gate> = build(&d).unwrap();
        let g: &Gate = built.iter().find(|x| x.id == 95).unwrap();
        assert_eq!(g.new_kind, "Enemy_Wolfos");
        assert_eq!(g.spot_kinds, vec!["Enemy_Wolfos".to_string(), "Enemy_Lizalfos".to_string()]);
        assert_eq!(spot_kind(g, 0), "Enemy_Wolfos");
        assert_eq!(spot_kind(g, 1), "Enemy_Lizalfos");
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        let found: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
        let kinds: Vec<&str> = found.guards.iter().map(|n| text(n, "Gyaml")).collect();
        assert_eq!(kinds, vec!["Enemy_Wolfos", "Enemy_Lizalfos"]);
    }

    #[test]
    fn feat_the_wall_gates_load_through_target_and_lock_to_what_their_barrier_says() {
        let d: &ed::Data = ed::data().unwrap();
        let walls: Vec<&Gate> = all().iter().filter(|g| g.target.chest().is_none()).collect();
        let expected_walls: usize = d.gates.values().filter(|g| g.barrier.is_some()).count();
        assert!(!walls.is_empty() && walls.len() == expected_walls);
        for g in walls {
            let b: &ed::Barrier = d.gates[&format!("extra/gate_{:02}", g.id)].barrier.as_ref().unwrap();
            let zone: Option<([f32; 3], [f32; 3], f32)> = b.zone.as_ref().map(|z| (f3(z.center), [z.half[0] as f32, z.height as f32, z.half[1] as f32], z.yaw as f32));
            assert_eq!((g.name.as_str(), g.map.as_str(), g.a, g.b, g.sink, g.radius, g.scale, g.closed_forest_only), (b.name.as_str(), b.map.as_str(), f3(b.walls[0].0), f3(b.walls[0].1), b.sink as f32, b.radius as f32, b.scale as f32, b.closed_forest_only), "gate {}", g.id);
            let want_kind: &str = g.spot_kinds.iter().find(|k| !k.is_empty()).map(String::as_str).or(b.guard_kind.as_deref()).unwrap_or("");
            assert_eq!((g.new_kind.as_str(), g.more_kind.as_str(), g.zone, g.also.len(), g.loose.len()), (want_kind, b.more_kind.as_deref().unwrap_or(""), zone, b.walls.len() - 1, b.loose.len()), "gate {}", g.id);
            assert_eq!((g.lock.kind, g.target.map()), (gl::Kind::Enemies, b.map.as_str()));
        }
    }

    #[test]
    fn feat_a_chest_gate_is_in_the_gate_table_and_its_id_is_a_known_changed_gate() {
        let c: crate::json::Json = crate::json::parse(include_str!("../../../../data/schemas/gates.refusals.json")).unwrap();
        let case: &crate::json::Json = c.get("cases").and_then(|x| x.as_arr()).unwrap().iter().find(|x| x.get("case").and_then(|v| v.as_str()) == Some("ok one age")).unwrap();
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let rec: String = case.get("gates").unwrap().to_string();
        let rec: &str = rec.trim().strip_prefix('{').unwrap().strip_suffix('}').unwrap();
        let places: String = case.get("placements").unwrap().to_string();
        let mine: &str = places.trim().strip_prefix('[').unwrap().strip_suffix(']').unwrap();
        let pl: String = format!("{},{mine}]", ed::PLACEMENTS.trim_end().strip_suffix(']').unwrap());
        let d: ed::Data = ed::Data::parse(ed::KINDS, &pl, &format!("{base},\n{rec}\n}}")).unwrap();
        let built: Vec<Gate> = build(&d).unwrap();
        let chests: Vec<&Gate> = built.iter().filter(|g| g.target.chest().is_some()).collect();
        let base_built: Vec<Gate> = build(&ed::Data::parse(ed::KINDS, ed::PLACEMENTS, ed::GATES).unwrap()).unwrap();
        let base_chests: usize = base_built.iter().filter(|g| g.target.chest().is_some()).count();
        assert_eq!((built.len(), chests.len()), (base_built.len() + 1, base_chests + 1));
        let g: &Gate = chests.iter().copied().find(|g| g.id == 40).unwrap();
        let id: String = crate::enemy_rando::plan::gate_id(g.id);
        assert!(built.iter().any(|x| crate::enemy_rando::plan::gate_id(x.id) == id) && d.gates.contains_key(&id), "{id}");
        assert_eq!((g.lock.kind, g.new_kind.as_str()), (gl::Kind::Enemies, "Enemy_Stalfos"));
        assert!(active(g, false, false, Shuffle::Off));
    }

    #[test]
    fn a_gate_whose_logic_entry_is_not_traced_is_never_built() {
        let d: &ed::Data = ed::data().unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { gates: true, ..Default::default() };
        let gl: Vec<Gate> = o.gate_list();
        assert!(o.gates() && !gl.is_empty());
        let ids: Vec<u8> = gl.iter().map(|g| g.id).collect();
        let picks: Vec<crate::enemy_rando::plan::Pick> = crate::difficulty::gate_picks(&o, "untraced", &[]).unwrap();
        let ts: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_with(&picks, &ids, d).unwrap();
        for g in &gl {
            let gid: String = format!("extra/gate_{:02}", g.id);
            assert!(traced(&d.gates[&gid]), "{gid} is built but its opens is not traced");
            assert!(ts.iter().any(|t| t.gate == gid && !t.term.is_empty() && !(t.locations.is_empty() && t.exits.is_empty())), "{gid} is built but adds nothing to the logic");
        }
        for g in gs() {
            let dg: &ed::Gate = &d.gates[&format!("extra/gate_{:02}", g.id)];
            assert_eq!(g.held, dg.barrier.as_ref().map_or(dg.held, |b| b.held) || !traced(dg), "gate {}", g.id);
            assert!(!g.held || !ids.contains(&g.id), "gate {}", g.id);
        }
        let none: &str = "null";
        let empty: &str = r#"{"locations": [], "exits": [], "entries": []}"#;
        let named: &str = r#"{"locations": ["Somewhere"], "exits": [], "entries": []}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        for (opens, held) in [(none, true), (empty, true), (named, false)] {
            let g97: String = format!(r#""extra/gate_97": {{"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": {opens}, "watches": [], "targets": [{{"kind": "wall", "style": "enemy_barrier_08", "name": "t97", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "loose": [], "scale": 1.0, "closed_forest_only": false, "spot": [-6.5, 114.5, -70.0]}}], "locks": [], "can_have": {{"enemies": {{"guard_kind": null, "more_kind": null, "zone": null}}}}, "can_be_swapped": false, "cannot_be_swapped_reason": "test gate", "challenge": null, "special": null, "can_be_used": true, "cannot_be_used_reason": null}}"#);
            let t: Res<ed::Data> = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &format!("{base},\n{g97}\n}}"));
            if opens != named {
                let e: String = t.unwrap_err().to_string();
                assert!(e.contains("extra/gate_97") && e.contains("refused opens_nothing"), "{e}");
                continue;
            }
            let built: Vec<Gate> = build(&t.unwrap()).unwrap();
            assert_eq!(built.iter().find(|g| g.id == 97).unwrap().held, held, "opens {opens}");
        }
    }

    #[test]
    fn the_trigger_area_uses_the_zone_yaw_when_set_and_stays_level_at_zero() {
        assert_eq!(area_yaw(&G), 0.0);
        let f: Found = found_two();
        let mut y_none: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_none, &[], &G, &f).unwrap();
        let mut y_zero: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let z0: Gate = Gate { zone: Some((area_at(&G), area_size(&G), 0.0)), ..G.clone() };
        place(&mut y_zero, &[], &z0, &f).unwrap();
        let a_none: &Node = actors(&y_none).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        let a_zero: &Node = actors(&y_zero).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_none, "Rotate"), Some([0.0, 0.0, 0.0]));
        assert_eq!(a_none, a_zero);

        let g98: &str = r#""extra/gate_98": {"source": "extra", "setting": "enemy_gates", "map": "SacredForestMeadow", "room": null, "module": null, "timed": false, "opens": null, "watches": [], "targets": [{"kind": "wall", "style": "enemy_barrier_08", "name": "t98", "map": "SacredForestMeadow_Child", "walls": [[[-8.13, 114.46, -82.57], [-5.03, 114.47, -82.57]]], "sink": 0.0, "radius": 10.0, "loose": [], "scale": 1.0, "closed_forest_only": false, "spot": [-6.5, 114.5, -70.0]}], "locks": [], "can_have": {"enemies": {"guard_kind": null, "more_kind": null, "zone": {"center": [-6.4, 103.81, -53.4], "half": [10.0, 10.0], "height": 8.0, "yaw": 0.75}}}, "can_be_swapped": false, "cannot_be_swapped_reason": "test gate", "challenge": null, "special": null, "can_be_used": false, "cannot_be_used_reason": "test gate"}"#;
        let base: &str = ed::GATES.trim_end().strip_suffix('}').unwrap().trim_end();
        let src: String = format!("{base},\n{g98}\n}}");
        let d: ed::Data = ed::Data::parse(ed::KINDS, ed::PLACEMENTS, &src).unwrap();
        let built: Vec<Gate> = build(&d).unwrap();
        let g: &Gate = built.iter().find(|x| x.id == 98).unwrap();
        assert_eq!(area_yaw(g), 0.75);
        let mut y_rot: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_rot, &[], g, &f).unwrap();
        let a_rot: &Node = actors(&y_rot).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_rot, "Rotate"), Some([0.0, 0.75, 0.0]));

        let wide: Gate = Gate { zone: Some((area_at(&G), area_size(&G), 2.0)), ..G.clone() };
        assert_eq!(area_yaw(&wide), 2.0);
        let mut y_wide: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        place(&mut y_wide, &[], &wide, &f).unwrap();
        let a_wide: &Node = actors(&y_wide).iter().find(|a| text(a, "Gyaml") == AREA).unwrap();
        assert_eq!(vec3(a_wide, "Rotate"), Some(euler(0.0, 2.0)));
    }

    fn foe(kind: &str, h: u64, at: [f32; 3], flag: bool) -> Node {
        let mut a: Node = actor(kind, h, at, [0.0; 3]);
        if flag {
            a.set("Presence", Node::Map(vec![("FlagName".to_string(), Node::Str("F".to_string()))]));
        }
        a
    }

    fn map(acts: Vec<Node>, groups: bool) -> Byml {
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(acts));
        if groups {
            root.set("AiGroups", Node::Arr(vec![Node::Map(vec![("Hash".to_string(), Node::U64(u64::MAX))])]));
            root.set("FarDeleteGroups", Node::Arr(Vec::new()));
            root.set("SimultaneousGroups", Node::Arr(Vec::new()));
        }
        Byml { root, version: 7, big: false }
    }

    fn found_two() -> Found {
        let a: Node = foe("Enemy_X", 10, [3.0, 5.0, 9.0], false);
        let b: Node = foe("Enemy_X", 11, [4.0, 5.0, 9.0], false);
        Found { guards: vec![a, b], modes: vec![Mode::Trigger, Mode::Never], add: Vec::new(), ring: Vec::new() }
    }

    #[test]
    fn the_barrier_pieces_cover_every_wall_and_a_margin_on_each_side() {
        for g in gs().iter() {
            let mut total: usize = 0;
            for (a, b) in walls(g) {
                let ps: Vec<[f32; 3]> = wall_pieces(a, b, g.sink);
                let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
                assert_eq!(ps.len(), wall_count(a, b));
                total += ps.len();
                let d: [f32; 2] = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
                let along = |p: [f32; 3]| (p[0] - a[0]) * d[0] + (p[2] - a[2]) * d[1];
                let lo: f32 = ps.iter().map(|p| along(*p)).fold(f32::MAX, f32::min) - WIDTH / 2.0;
                let hi: f32 = ps.iter().map(|p| along(*p)).fold(f32::MIN, f32::max) + WIDTH / 2.0;
                assert!(lo.abs() < 1e-3 && hi >= len - 1e-3, "gate {}", g.id);
                assert!(ps.windows(2).all(|w| (dist(w[0], w[1]) - WIDTH).abs() < 1e-3));
                assert!(ps.iter().all(|p| (p[1] - (a[1] - g.sink)).abs() < 1e-4));
            }
            assert_eq!(pieces(g).len(), total);
            assert_eq!(count(g), total);
        }
        let one: Gate = Gate { a: [0.0, 5.0, 0.0], b: [2.0, 5.0, 0.0], ..G.clone() };
        assert_eq!(count(&one), 1);
        let multi: Gate = Gate { a: [0.0, 5.0, 0.0], b: [10.0, 5.0, 0.0], also: vec![([0.0, 5.0, 2.0], [2.0, 5.0, 2.0])], ..G.clone() };
        assert_eq!(count(&multi), wall_count(multi.a, multi.b) + 1);
        assert!(ws().into_iter().all(|g| count(g) >= 1));
        assert!(gs().iter().filter(|g| g.target.chest().is_some()).all(|g| walls(g).is_empty() && count(g) == 0 && pieces(g).is_empty()));
    }

    #[test]
    fn the_field_barrier_sits_half_a_unit_lower_and_the_rest_do_not_move() {
        let level: Gate = Gate { sink: 0.0, ..G.clone() };
        let sunk: Gate = Gate { sink: 0.5, ..G.clone() };
        let p0: Vec<([f32; 3], f32)> = pieces(&level);
        let p1: Vec<([f32; 3], f32)> = pieces(&sunk);
        assert!(!p0.is_empty() && p0.len() == p1.len());
        for ((a, ya), (b, yb)) in p0.iter().zip(p1.iter()) {
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[2] - b[2]).abs() < 1e-4 && (ya - yb).abs() < 1e-4);
            assert!((a[1] - b[1] - 0.5).abs() < 1e-4);
        }
        for g in gs().iter() {
            assert!(g.sink >= 0.0, "gate {}", g.id);
        }
        let g25: &Gate = gs().iter().find(|g| g.id == 25).unwrap();
        assert!((g25.sink - 0.6).abs() < 1e-4);
    }

    #[test]
    fn the_trigger_box_lies_wholly_on_the_guard_side_of_every_wall() {
        for g in gs().iter() {
            let h: [f32; 2] = area_half(g);
            let ctr: [f32; 2] = area_box(g).0;
            assert!(h[0] >= SMALLEST && h[1] >= SMALLEST && h[0] <= g.radius && h[1] <= g.radius, "gate {}", g.id);
            for (a, b) in walls(g) {
                let (n, d): ([f32; 2], f32) = wall_side(a, b, g.spot);
                assert!(d > 0.0, "gate {}", g.id);
                for sx in [-1.0f32, 1.0] {
                    for sz in [-1.0f32, 1.0] {
                        let c: [f32; 2] = [ctr[0] + sx * h[0], ctr[1] + sz * h[1]];
                        let side: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]);
                        assert!(side >= INSET - 1e-3, "gate {} corner {sx} {sz}", g.id);
                    }
                }
            }
        }
        let far: Gate = Gate { a: [0.0, 5.0, 0.0], b: [6.0, 5.0, 0.0], spot: [3.0, 5.0, 4.0], ..G.clone() };
        assert!(area_half(&far)[1] <= 3.0 + 1e-3);
        assert_eq!(area_half(&G), [RADIUS, 9.0]);
    }

    #[test]
    fn a_zone_s_room_is_its_nearest_corner_turned_as_the_game_turns_the_barrier_pieces() {
        for g in gs().iter() {
            let (c, h): ([f32; 2], [f32; 2]) = area_box(g);
            for (a, b) in walls(g) {
                let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
                let old: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - n[0].abs() * h[0] - n[1].abs() * h[1];
                assert_eq!(zone_room(a, b, g.spot, c, h, 0.0).to_bits(), old.to_bits(), "gate {}", g.id);
            }
        }
        let (a, b, spot): ([f32; 3], [f32; 3], [f32; 3]) = ([0.0, 5.0, 0.0], [6.0, 5.0, 3.0], [-1.0, 5.0, 9.0]);
        let (n, _): ([f32; 2], f32) = wall_side(a, b, spot);
        for yaw in [0.0f32, 0.3, -0.7, 1.2, 2.9, -2.2] {
            let (s, k): (f32, f32) = yaw.sin_cos();
            let (c, h): ([f32; 2], [f32; 2]) = ([1.0, 8.0], [3.0, 1.5]);
            let mut least: f32 = f32::MAX;
            for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p: [f32; 2] = [c[0] + x * h[0] * k + z * h[1] * s, c[1] - x * h[0] * s + z * h[1] * k];
                least = least.min(n[0] * (p[0] - a[0]) + n[1] * (p[1] - a[2]));
            }
            assert!((zone_room(a, b, spot, c, h, yaw) - least).abs() < 1e-4, "yaw {yaw}");
        }
        let t: f32 = wall_yaw(a, b, spot);
        let m: [f32; 2] = [(a[0] + b[0]) / 2.0, (a[2] + b[2]) / 2.0];
        let half: [f32; 2] = [(b[0] - a[0]).hypot(b[2] - a[2]) / 2.0, 0.0];
        assert!(zone_room(a, b, spot, m, half, t).abs() < 1e-4);
        assert!(zone_room(a, b, spot, m, half, -t) < -1.0);
        assert!(zone_room(a, b, spot, [m[0] - n[0] * 5.0, m[1] - n[1] * 5.0], [1.0, 1.0], 0.0) < 0.0);
        assert!(is_clear(INSET) && !is_clear(INSET - 0.01));
    }

    #[test]
    fn the_room_gate_shuts_both_doors_on_one_guard_and_the_gerudo_gate_has_two_skeletons() {
        let room: Gate = Gate { also: vec![([0.0, 5.0, 4.0], [4.0, 5.0, 4.0]), ([6.0, 5.0, 0.0], [6.0, 5.0, 4.0])], new_kind: SKELETON_GUARD.to_string(), more: vec![[5.0, 5.0, 10.0], [7.0, 5.0, 10.0]], ..G.clone() };
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], &room).unwrap().unwrap();
        assert_eq!(f.guards.len(), 3);
        let plan: Plan = names(&room, &[SKELETON_GUARD.to_string(), SKELETON_GUARD.to_string(), SKELETON_GUARD.to_string()], &f.modes, &[]);
        assert_eq!(plan.counters.len(), count(&room) * f.guards.len());
        let pair: Gate = Gate { new_kind: SKELETON_GUARD.to_string(), more: vec![[6.0, 5.0, 10.0]], ..G.clone() };
        let two: Found = resolve(&ys, &mut yd, &[], &pair).unwrap().unwrap();
        assert_eq!(two.guards.len(), 2);
        assert!((dist(pair.spot, pair.more[0]) - 3.0).abs() < 0.1);
    }

    #[test]
    fn the_scrub_and_dodongo_gates_make_their_own_guard_and_leave_the_vanilla_ones_alone() {
        for id in [1u8, 2] {
            let g: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            assert!(makes(g));
            let ys: Byml = map(vec![foe(&g.new_kind, 1, g.spot, false)], true);
            let mut yd: Byml = map(vec![foe(&g.new_kind, 2, g.spot, false)], false);
            let f: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
            assert_eq!(f.modes, vec![Mode::Trigger; 1 + g.more.len()]);
            assert_eq!(actors(&yd).len(), 1);
            assert!(f.guards.iter().all(|n| hash_of(n) != Some(1) && hash_of(n) != Some(2)));
        }
        assert_eq!(gs().iter().filter(|g| !makes(g)).map(|g| g.id).collect::<Vec<u8>>(), vec![6]);
        assert_eq!(gs()[0].new_kind, SCRUB_GUARD);
        assert_eq!(gs()[1].new_kind, "Enemy_C_Dodongo");
    }

    #[test]
    fn the_barrier_runs_along_the_marked_wall() {
        let g: &Gate = &gs()[0];
        let want: f32 = (-(g.b[2] - g.a[2])).atan2(g.b[0] - g.a[0]);
        assert!((yaw(g) - want).abs() < 1e-3);
        let (s, c): (f32, f32) = yaw(&G).sin_cos();
        assert!((c - 1.0).abs() < 1e-3 && s.abs() < 1e-3);
        let turned: Gate = Gate { a: [0.0, 0.0, 0.0], b: [0.0, 0.0, 4.0], ..G.clone() };
        let (s, c): (f32, f32) = yaw(&turned).sin_cos();
        assert!(c.abs() < 1e-3 && (s - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_gates_follow_the_forest_and_entrance_settings() {
        assert!(gs().iter().all(|g| active(g, false, false, Shuffle::Off)));
        assert!(gs().iter().all(|g| !active(g, false, false, Shuffle::Wide)));
        assert!(gs().iter().all(|g| active(g, false, false, Shuffle::Dungeons) == !g.beyond_dungeon_door));
        let closed_n: usize = gs().iter().filter(|g| g.closed_forest_only).count();
        assert_eq!(gs().iter().filter(|g| active(g, true, false, Shuffle::Off)).count(), gs().len() - closed_n);
        assert_eq!(gs().iter().filter(|g| active(g, false, true, Shuffle::Off)).count(), gs().len() - closed_n);
        let closed_gate: Gate = Gate { closed_forest_only: true, ..G.clone() };
        assert!(active(&closed_gate, false, false, Shuffle::Off));
        assert!(!active(&closed_gate, true, false, Shuffle::Off));
        assert!(!active(&closed_gate, false, true, Shuffle::Off));
        let behind: Gate = Gate { beyond_dungeon_door: true, ..G.clone() };
        assert!(active(&behind, false, false, Shuffle::Off));
        assert!(!active(&behind, false, false, Shuffle::Dungeons));
        assert!(active(&G, false, false, Shuffle::Dungeons));
        assert_eq!(Shuffle::from_setting("off"), Shuffle::Off);
        assert_eq!(Shuffle::from_setting("dungeons"), Shuffle::Dungeons);
        assert_eq!(Shuffle::from_setting("everything"), Shuffle::Wide);
        assert_eq!(Shuffle::from_setting("nonsense"), Shuffle::Wide);
        assert!(shuffle_note(Shuffle::Off).is_none());
        let n: String = shuffle_note(Shuffle::Dungeons).unwrap();
        for g in ws() {
            let tag: String = format!("(gate {})", g.id);
            assert_eq!(n.contains(&tag), g.beyond_dungeon_door, "{tag}: {n}");
        }
        let w: String = shuffle_note(Shuffle::Wide).unwrap();
        for g in ws() {
            let tag: String = format!("(gate {})", g.id);
            assert!(w.contains(&tag), "{tag}: {w}");
        }
    }

    fn side(a: [f32; 3], b: [f32; 3], p: [f64; 3]) -> bool {
        let dx: f64 = (b[0] - a[0]) as f64;
        let dz: f64 = (b[2] - a[2]) as f64;
        dx * (p[2] - a[2] as f64) - dz * (p[0] - a[0] as f64) > 0.0
    }

    #[test]
    fn a_gate_is_left_out_exactly_when_a_dungeon_door_lies_beyond_its_wall() {
        let j: crate::json::Json = crate::json::parse(crate::entr::data::CATALOG).unwrap();
        let mut beyond: Vec<u8> = Vec::new();
        for e in j.get("entrances").and_then(|v| v.as_arr()).unwrap() {
            if e.get("cat").and_then(|v| v.as_str()) != Some("dungeon") {
                continue;
            }
            let map: &str = e.get("map").and_then(|v| v.as_str()).unwrap();
            let pos: Vec<f64> = e.get("pos").and_then(|v| v.as_arr()).unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let p: [f64; 3] = [pos[0], pos[1], pos[2]];
            for g in gs().iter().filter(|g| g.map == map) {
                let guard: [f64; 3] = [g.spot[0] as f64, g.spot[1] as f64, g.spot[2] as f64];
                let mut walls: Vec<([f32; 3], [f32; 3])> = vec![(g.a, g.b)];
                walls.extend_from_slice(&g.also);
                if walls.iter().any(|(a, b)| side(*a, *b, p) != side(*a, *b, guard)) {
                    beyond.push(g.id);
                }
            }
        }
        beyond.sort();
        beyond.dedup();
        let marked: Vec<u8> = all().iter().filter(|g| g.beyond_dungeon_door).map(|g| g.id).collect();
        assert!(!marked.is_empty());
        assert_eq!(beyond, marked);
    }

    #[test]
    fn the_barrier_faces_the_guard_side_whatever_order_the_ends_were_marked_in() {
        for g in ws() {
            assert!(faces_guards(g), "gate {}", g.id);
            let flipped: Gate = Gate { a: g.b, b: g.a, ..g.clone() };
            assert!(faces_guards(&flipped), "gate {} flipped", g.id);
        }
    }

    #[test]
    fn the_trigger_area_is_a_box_round_the_guard_spot_and_the_arrival_point_is_outside_it() {
        for g in ws() {
            let c: [f32; 3] = area_at(g);
            let s: [f32; 3] = area_size(g);
            if g.zone.is_none() {
                assert!(c[0] - s[0] / 2.0 < g.spot[0] && g.spot[0] < c[0] + s[0] / 2.0, "gate {}", g.id);
                assert!(c[1] < g.spot[1] && g.spot[1] < c[1] + s[1], "gate {}", g.id);
            }
            let m: [f32; 3] = mid(g);
            let far: [f32; 3] = approach(g, 13.0);
            assert!(dist([far[0], 0.0, far[2]], [m[0], 0.0, m[2]]) > dist([g.spot[0], 0.0, g.spot[2]], [m[0], 0.0, m[2]]), "gate {}", g.id);
            assert!(dist([far[0], 0.0, far[2]], [g.spot[0], 0.0, g.spot[2]]) > g.radius, "gate {}", g.id);
        }
    }

    #[test]
    fn guards_are_the_enemies_near_the_spot_flagged_ones_included_and_the_harmless_scrubs_left_out() {
        let acts: Vec<Node> = vec![
            foe("Enemy_X", 1, [3.0, 5.0, 12.0], false),
            foe("Enemy_X", 2, [3.0, 5.0, 30.0], false),
            foe("Enemy_X", 3, [3.0, 5.0, 11.0], true),
            foe("Enemy_Scrub_Mad_Leaf", 4, [3.0, 5.0, 10.0], false),
            foe("Enemy_Scrub_Business", 6, [3.0, 5.0, 10.0], false),
            foe("Rock", 5, [3.0, 5.0, 10.0], false),
        ];
        let y: Byml = map(acts, true);
        let got: Vec<u64> = near_guards(&y, G.spot).iter().filter_map(hash_of).collect();
        assert_eq!(got, vec![1, 3]);
    }

    #[test]
    fn guards_in_the_dynamic_map_move_to_the_static_one() {
        let ys: Byml = map(vec![foe("Enemy_X", 1, [3.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(vec![foe("Enemy_X", 2, [3.0, 5.0, 8.0], false), foe("Enemy_X", 3, [60.0, 5.0, 8.0], false)], false);
        let old: Gate = Gate { new_kind: String::new(), ..G.clone() };
        let f: Found = resolve(&ys, &mut yd, &[], &old).unwrap().unwrap();
        assert_eq!(f.modes, vec![Mode::Always, Mode::Always]);
        assert_eq!(f.guards.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![1, 2]);
        assert_eq!(f.add.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![2]);
        assert_eq!(actors(&yd).iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![3]);
    }

    #[test]
    fn a_new_guard_is_added_where_none_stands_and_only_if_the_gate_names_a_kind() {
        let ys: Byml = map(vec![foe("Enemy_X", 1, [40.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], &G).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(f.modes, vec![Mode::Trigger]);
        assert_eq!(f.add, f.guards);
        assert_eq!(text(&f.guards[0], "Gyaml"), "Enemy_New");
        assert_eq!(vec3(&f.guards[0], "Translate"), Some(G.spot));
        let none: Gate = Gate { new_kind: String::new(), ..G.clone() };
        assert_eq!(resolve(&ys, &mut yd, &[], &none).unwrap(), None);
    }

    #[test]
    fn an_existing_guard_that_a_vanilla_group_owns_is_never_created_a_second_time() {
        let mut ys: Byml = map(vec![foe("Enemy_X", 1, [3.0, 5.0, 12.0], false), foe("Enemy_X", 2, [4.0, 5.0, 12.0], false)], true);
        let mut r: Node = Node::Map(Vec::new());
        r.set("Reference", Node::U64(2));
        let mut grp: Node = Node::Map(Vec::new());
        grp.set("Hash", Node::U64(5));
        grp.set("References", Node::Arr(vec![r]));
        ys.root.get_mut("AiGroups").unwrap().as_arr_mut().unwrap().push(grp);
        let mut yd: Byml = map(Vec::new(), false);
        let old: Gate = Gate { new_kind: String::new(), ..G.clone() };
        let f: Found = resolve(&ys, &mut yd, &[], &old).unwrap().unwrap();
        assert_eq!(f.guards.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![1, 2]);
        assert_eq!(f.modes, vec![Mode::Always, Mode::Never]);
        assert!(f.add.is_empty());
    }

    #[test]
    fn a_gate_that_makes_its_guards_makes_every_marked_one_and_leaves_vanilla_enemies_alone() {
        let ys: Byml = map(vec![foe("Enemy_Other", 1, [3.0, 5.0, 9.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let two: Gate = Gate { more: vec![[8.0, 5.0, 14.0]], ..G.clone() };
        let f: Found = resolve(&ys, &mut yd, &[], &two).unwrap().unwrap();
        assert_eq!(f.guards.len(), 2);
        assert_eq!(f.modes, vec![Mode::Trigger, Mode::Trigger]);
        assert_eq!(vec3(&f.guards[0], "Translate"), Some(two.spot));
        assert_eq!(vec3(&f.guards[1], "Translate"), Some([8.0, 5.0, 14.0]));
        assert!(f.guards.iter().all(|n| text(n, "Gyaml") == "Enemy_New"));
        assert_ne!(hash_of(&f.guards[0]), hash_of(&f.guards[1]));
        assert_eq!(f.add.len(), 2);
        let gate5: &Gate = gs().iter().find(|g| g.id == 5).unwrap();
        assert_eq!(gate5.more.len(), 2);
    }

    #[test]
    fn feat_watched_vanilla_guards_resolve_exact_hashes_and_mix_with_added_guards() {
        let ys: Byml = map(vec![foe("Enemy_NearUnwatched", 1, [3.0, 5.0, 10.0], false), foe("Enemy_FarWatched", 2, [40.0, 5.0, 40.0], false)], true);
        let mut yd: Byml = map(vec![foe("Enemy_DynWatched", 3, [50.0, 5.0, 50.0], false)], false);
        let pure: Gate = Gate { new_kind: String::new(), watched_vanilla: vec![2, 3], ..G.clone() };
        let f: Found = resolve(&ys, &mut yd, &[], &pure).unwrap().unwrap();
        assert_eq!(f.guards.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![2, 3]);
        assert_eq!(f.modes, vec![Mode::Always, Mode::Always]);
        assert_eq!(f.add.iter().filter_map(hash_of).collect::<Vec<u64>>(), vec![3]);
        assert!(puts_of(&pure, &f, "Banc/T/T_Child_Static.bcett.byml.zs").unwrap().is_empty());

        let mut yd2: Byml = map(vec![foe("Enemy_DynWatched", 3, [50.0, 5.0, 50.0], false)], false);
        let mixed: Gate = Gate { watched_vanilla: vec![2, 3], ..G.clone() };
        let fm: Found = resolve(&ys, &mut yd2, &[], &mixed).unwrap().unwrap();
        assert_eq!(fm.guards.len(), 3);
        assert_eq!(fm.modes, vec![Mode::Trigger, Mode::Always, Mode::Always]);
        assert_eq!(text(&fm.guards[0], "Gyaml"), "Enemy_New");
        assert_eq!(hash_of(&fm.guards[1]), Some(2));
        assert_eq!(hash_of(&fm.guards[2]), Some(3));
        let pts: Vec<Pt> = puts_of(&mixed, &fm, "Banc/T/T_Child_Static.bcett.byml.zs").unwrap();
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].id, "extra/gate/09/0");
    }

    #[test]
    fn each_guard_gets_its_own_stack_of_barrier_pieces_and_one_graph_group() {
        let mut y: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let f: Found = found_two();
        let plan: Plan = place(&mut y, &[], &G, &f).unwrap();
        assert_eq!(plan, names(&G, &["Enemy_X".to_string(), "Enemy_X".to_string()], &f.modes, &[]));
        assert!(plan.module.starts_with("Logic/Module/Gimmick_EnemyGate_09/") && plan.graph.starts_with("Logic/Gimmick_EnemyGate_09_"));
        assert_eq!(plan.guards.len(), 2);
        assert_eq!(plan.counters.len(), 2 * count(&G));
        let acts: &[Node] = actors(&y);
        let bars: Vec<&Node> = acts.iter().filter(|a| text(a, "Gyaml") == BARRIER).collect();
        assert_eq!(bars.len(), plan.counters.len());
        assert_eq!(acts.len(), 2 + bars.len());
        let areas: Vec<&Node> = acts.iter().filter(|a| text(a, "Gyaml") == AREA).collect();
        assert_eq!(areas.len(), 1);
        assert_eq!(vec3(areas[0], "Translate"), Some(area_at(&G)));
        assert_eq!(vec3(areas[0], "Scale"), Some(area_size(&G)));
        assert_eq!(vec3(areas[0], "Rotate"), Some([0.0, 0.0, 0.0]));
        for (b, (j, _)) in bars.iter().zip(plan.counters.iter()) {
            let l: &Node = &b.get("Links").unwrap().as_arr().unwrap()[0];
            assert_eq!(l.get("Src"), b.get("Hash"));
            assert_eq!(l.get("Dst"), f.guards[*j].get("Hash"));
            assert_eq!(text(l, "Name"), "Reference");
            assert!(b.get("Presence").is_none());
        }
        let ps: Vec<([f32; 3], f32)> = pieces(&G);
        for (n, b) in bars.iter().enumerate() {
            assert_eq!(vec3(b, "Translate"), Some(ps[n % ps.len()].0));
        }
        let mut hs: Vec<u64> = acts.iter().filter_map(hash_of).collect();
        hs.extend(f.guards.iter().filter_map(hash_of));
        let all: usize = hs.len();
        hs.sort();
        hs.dedup();
        assert_eq!(hs.len(), all);
        let gs: &[Node] = y.root.get("AiGroups").unwrap().as_arr().unwrap();
        assert_eq!(gs.len(), 2);
        assert!(gs.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])));
        let g: &Node = gs.iter().find(|g| text(g, "Logic") == plan.module).unwrap();
        let rs: &[Node] = g.get("References").unwrap().as_arr().unwrap();
        let ids: Vec<String> = rs.iter().map(|r| text(r, "Id").to_string()).collect();
        let want: Vec<String> = plan.guards.iter().cloned().chain(std::iter::once(plan.area.clone())).chain(plan.counters.iter().map(|(_, c)| c.clone())).collect();
        assert_eq!(ids, want);
        for name in SHARED {
            assert_eq!(y.root.get(name).unwrap().as_arr().unwrap().len(), 1);
        }
        let back: Byml = Byml::parse(&y.write().unwrap()).unwrap();
        assert_eq!(back.root, y.root);
    }

    #[test]
    fn a_new_guard_is_appended_once_and_one_already_in_the_map_is_refused() {
        let mut y: Byml = map(vec![actor("Other", 1, [0.0; 3], [0.0; 3])], true);
        let n: Node = foe("Enemy_New", 77, G.spot, false);
        let f: Found = Found { guards: vec![n.clone()], modes: vec![Mode::Trigger], add: vec![n], ring: Vec::new() };
        place(&mut y, &[], &G, &f).unwrap();
        assert_eq!(actors(&y).iter().filter(|a| text(a, "Gyaml") == "Enemy_New").count(), 1);
        assert!(place(&mut y, &[], &Gate { id: 8, ..G.clone() }, &f).is_err());
    }

    #[test]
    fn names_stay_distinct_and_stable() {
        let a: String = id_for("Enemy_X", "s", &[]);
        assert_eq!(a, id_for("Enemy_X", "s", &[]));
        assert_ne!(a, id_for("Enemy_X", "s", &[a.clone()]));
        assert!(a.starts_with("Enemy_X_") && a.len() == "Enemy_X_".len() + 4);
        let p: Plan = names(&G, &["Enemy_X".to_string()], &[Mode::Trigger], &["Hand_X".to_string()]);
        let mut all: Vec<String> = p.guards.clone();
        all.extend(p.counters.iter().map(|(_, c)| c.clone()));
        all.push(p.area.clone());
        all.extend(p.hands.iter().cloned());
        let n: usize = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn out_map(outs: &[Out], rf: &mut Romfs, path: &str) -> Byml {
        let o: &Out = outs.iter().find(|o| o.path == path).unwrap();
        Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap()
    }

    #[test]
    fn the_game_files_take_every_gate_and_the_graph_grows_to_match() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &none, gs()).unwrap();
        let mut maps: Vec<&str> = gs().iter().map(|g| g.map.as_str()).collect();
        maps.sort();
        maps.dedup();
        for map in maps {
            let mine: Vec<&Gate> = gs().iter().filter(|g| g.map == map).collect();
            let chests: usize = mine.iter().filter(|g| g.target.chest().is_some()).count();
            let mut bare: usize = 0;
            let path: String = file(mine[0], "Static");
            let was: Byml = rf.read_byml(&path).unwrap();
            let now: Byml = out_map(&outs, &mut rf, &path);
            let count_of = |y: &Byml, k: &str| actors(y).iter().filter(|a| text(a, "Gyaml") == k).count();
            let old_groups: Vec<Option<u64>> = was.root.get("AiGroups").unwrap().as_arr().unwrap().iter().map(hash_of).collect();
            let gs: &[Node] = now.root.get("AiGroups").unwrap().as_arr().unwrap();
            assert!(gs.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])), "{map}");
            let added: Vec<&Node> = gs.iter().filter(|x| text(x, "Logic").starts_with("Logic/Module/Gimmick_EnemyGate_") && !old_groups.contains(&hash_of(x))).collect();
            assert_eq!(added.len(), mine.len(), "{map}");
            let mut bars: usize = 0;
            for grp in added {
                let ids: Vec<&str> = grp.get("References").unwrap().as_arr().unwrap().iter().map(|r| text(r, "Id")).collect();
                assert_eq!(ids.iter().filter(|i| i.starts_with("Area_")).count(), 1, "{map}");
                let guards: usize = ids.iter().filter(|i| i.starts_with("Enemy_")).count();
                let counters: usize = ids.iter().filter(|i| i.starts_with(BARRIER)).count();
                assert!(guards >= 1, "{map}");
                if counters == 0 {
                    bare += 1;
                }
                bars += counters;
            }
            assert_eq!(bare, chests, "{map}: only a chest gate has no barrier");
            assert_eq!(count_of(&now, BARRIER), count_of(&was, BARRIER) + bars, "{map}");
            assert_eq!(count_of(&now, AREA), count_of(&was, AREA) + mine.len(), "{map}");
            assert_eq!(&actors(&now)[..actors(&was).len()], actors(&was), "{map}: old actors untouched");
            let hs: Vec<u64> = actors(&now).iter().filter_map(hash_of).collect();
            let mut u: Vec<u64> = hs.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), hs.len(), "{map}");
            let back: Byml = Byml::parse(&now.write().unwrap()).unwrap();
            assert_eq!(back.root, now.root, "{map}");
        }
        let needs_wake: bool = gs().iter().any(|g| g.new_kind == KNIGHT || g.spot_kinds.iter().any(|k| k == KNIGHT));
        assert_eq!(outs.iter().any(|o| o.path == wake::PACK), needs_wake);
        let first_gate: &Gate = &gs()[0];
        let mut knight_ovr: Map<String, String> = Map::new();
        knight_ovr.insert(format!("extra/gate/{:02}/0", first_gate.id), KNIGHT.to_string());
        let (with_knight, _): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, std::slice::from_ref(first_gate), &knight_ovr, crate::enemy_souls::Mode::Off).unwrap();
        assert!(with_knight.iter().any(|o| o.path == wake::PACK));
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let old: Ainb = Ainb::parse(&raw).unwrap();
        let graphs: Vec<&Out> = outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")).collect();
        assert_eq!(graphs.len(), gs().len());
        assert!(graphs.iter().all(|o| o.old == 0));
        assert!(!outs.iter().any(|o| o.path == GRAPH), "the shared vanilla graph is left alone");
        let mut paths: Vec<&str> = graphs.iter().map(|o| o.path.as_str()).collect();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), gs().len());
        for o in graphs {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            assert!(a.els.len() > old.els.len());
            assert!(audit(&a).is_empty());
            let and_create = |i: usize| -> bool {
                let c: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap();
                c.src >= 0 && c.plug == 1 && a.el_name(c.src as usize) == gs::LATCH
            };
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            let gate: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            let counters: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME).is_some_and(|n| n.starts_with(BARRIER))).collect();
            assert_eq!(counters.is_empty(), gate.target.chest().is_some(), "gate {id}");
            for i in counters {
                let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, FINISH).unwrap()).unwrap();
                assert_eq!((a.el_name(x.src as usize), x.plug), (gs::LATCH, 1));
                assert!(and_create(i));
            }
            let foes: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == NODE && a.prop_str(i, NAME).is_some_and(|n| n.starts_with("Enemy_"))).collect();
            assert!(!foes.is_empty());
            let mut created: usize = 0;
            let mut vanilla: usize = 0;
            for i in foes {
                let c: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap();
                if and_create(i) {
                    created += 1;
                } else {
                    assert!(c.src < 0, "gate {id}: an existing guard is not created by the trigger");
                    vanilla += 1;
                }
            }
            if makes(gate) {
                let want_created: usize = 1 + gate.more.len() + if gate.new_kind == HAND { 4 } else { 0 };
                assert_eq!(created, want_created, "gate {id}: each added guard is created by the trigger that raises the barrier");
                assert_eq!(vanilla, gate.watched_vanilla.len(), "gate {id}: each watched vanilla guard is left alone");
            } else {
                assert_eq!(created, 0, "gate {id}: an existing guard is not created by the trigger");
                assert!(vanilla > 0, "gate {id}: an existing guard is present");
            }
        }
        let mut table: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            assert!(table.get(&o.path).is_none());
            assert_eq!(crate::staging::grow_out(&mut rf, &mut table, o).unwrap(), 1);
            assert!(table.get(&o.path).is_some_and(|n| n as usize > o.new), "{}", o.path);
        }
        let again: Vec<Out> = stage(&mut rf, &none, gs()).unwrap();
        assert!(outs.iter().zip(again.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
    }

    #[test]
    fn feat_no_gate_waits_for_the_kokiri_sword() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &none, gs()).unwrap();
        let mut reads: Vec<u8> = Vec::new();
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            if (0..a.els.len()).any(|i| a.el_name(i) == crate::gerudo_card::GET_BOOL && a.in_str(i, "GameDataNameBool") == Some(SWORD)) {
                reads.push(id);
            }
        }
        assert!(reads.is_empty(), "no gate reads the Kokiri Sword flag: {reads:?}");
    }

    #[test]
    fn the_barrier_class_and_the_guard_kind_exist_in_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        assert!(rf.read("Pack/Actor/Obj_EnemyCounter_A_08.pack.zs").is_ok());
        assert!(rf.read(&format!("Pack/Actor/{ZORA_GUARD}.pack.zs")).is_ok());
        for k in gs().iter().flat_map(|g| [g.new_kind.as_str(), g.more_kind.as_str()]).filter(|k| !k.is_empty() && *k != LEEVER_GUARD && *k != LEEVER_GIANT) {
            let o: &str = crate::custom_enemies::origin(k);
            assert!(rf.read(&format!("Pack/Actor/{o}.pack.zs")).is_ok(), "{k}");
        }
        let meadow: Byml = rf.read_byml(&file(&gs()[0], "Static")).unwrap();
        assert_eq!(actors(&meadow).iter().filter(|a| text(a, "Gyaml") == BARRIER).count(), 1);
    }

    #[test]
    fn a_dead_hand_gate_keeps_every_hand_well_inside_the_trigger_area() {
        for g in gs().iter().filter(|g| g.new_kind == HAND) {
            assert!(g.radius - RING >= 6.0, "gate {}", g.id);
        }
    }

    #[test]
    fn the_special_guards_are_always_new_and_come_with_their_pieces() {
        let ys: Byml = map(vec![foe("Enemy_ReDead", 1, [3.0, 5.0, 12.0], false)], true);
        let mut yd: Byml = map(Vec::new(), false);
        let hand: Gate = Gate { new_kind: HAND.to_string(), ..G.clone() };
        let f: Found = resolve(&ys, &mut yd, &[], &hand).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(text(&f.guards[0], "Gyaml"), HAND);
        assert_eq!(f.ring.len(), 4);
        assert_eq!(f.add.len(), 5);
        let knight: Gate = Gate { new_kind: KNIGHT.to_string(), ..G.clone() };
        let k: Found = resolve(&ys, &mut yd, &[], &knight).unwrap().unwrap();
        assert_eq!(text(&k.guards[0], "Gyaml"), KNIGHT);
        assert!(k.guards[0].get("Dynamic").unwrap().get(wake::KEY).is_some());
        let mut y: Byml = map(Vec::new(), true);
        let plan: Plan = place(&mut y, &[], &hand, &f).unwrap();
        assert_eq!(plan.hands.len(), 4);
        assert_eq!(y.root.get("SimultaneousGroups").unwrap().as_arr().unwrap().len(), 1);
    }

    #[test]
    fn the_twentieth_of_november_gates_make_the_marked_guards_for_the_ages_asked() {
        let d: &ed::Data = ed::data().unwrap();
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        for g in gs().iter().filter(|g| makes(g) && g.watched_vanilla.is_empty()) {
            let raw_gate: &ed::Gate = &d.gates[&g.key];
            assert_eq!(g.held, !traced(raw_gate) || raw_gate.barrier.as_ref().is_some_and(|b| b.held), "gate {}", g.id);
            let f: Found = resolve(&ys, &mut yd, &[], g).unwrap().unwrap();
            let want_n: usize = 1 + g.more.len();
            assert_eq!(f.guards.len(), want_n, "gate {}", g.id);
            for (i, gd) in f.guards.iter().enumerate() {
                assert_eq!(text(gd, "Gyaml"), spot_kind(g, i), "gate {} guard {i}", g.id);
                assert_eq!(gd.get("Scale").is_none(), (g.scale - 1.0).abs() < 1e-6, "gate {} guard {i}", g.id);
            }
            assert!(f.modes.iter().all(|x| *x == Mode::Trigger), "gate {}", g.id);
            let ring_n: usize = if g.new_kind == HAND { 4 } else { 0 };
            assert_eq!(f.add.len(), want_n + ring_n + g.loose.len(), "gate {}", g.id);
        }
    }

    #[test]
    fn the_ganon_castle_gate_puts_dark_link_in_the_first_round_room_and_the_lake_and_ranch_gates_use_their_new_kinds() {
        let g: Gate = Gate { map: "InsideGanonCastle".to_string(), new_kind: DARKLINK_GUARD.to_string(), ..G.clone() };
        assert!(file(&g, "Static").ends_with("InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs"));
        assert!(faces_guards(&g));
        assert!(clear(&g, [area_box(&g).0[0], area_box(&g).0[1]], area_box(&g).1));
        let ys: Byml = map(Vec::new(), true);
        let mut yd: Byml = map(Vec::new(), false);
        let f: Found = resolve(&ys, &mut yd, &[], &g).unwrap().unwrap();
        assert_eq!(f.guards.len(), 1);
        assert_eq!(text(&f.guards[0], "Gyaml"), "Enemy_C_DarkLink");
        for w in ws() {
            assert!(faces_guards(w), "gate {}", w.id);
            assert!(clear(w, [area_box(w).0[0], area_box(w).0[1]], area_box(w).1), "gate {}", w.id);
        }
    }

    #[test]
    fn the_ganon_castle_gate_guard_is_the_dark_link_copy_the_enemy_data_places() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let g: &Gate = gs().iter().find(|g| g.id == 23).unwrap();
        let p: &crate::enemy_rando::data::Placement = d.placement("extra/gate/23/0").unwrap();
        assert_eq!(p.kind, g.new_kind);
        assert!(d.can_be_hand_placed(&g.new_kind));
        assert_eq!(g.new_kind, crate::custom_enemies::darklink::CLASS);
    }

    #[test]
    fn every_gate_guard_stands_on_the_navmesh_floor_with_clearance() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let mut bad: Vec<String> = Vec::new();
        let mut swims: usize = 0;
        for g in gs().iter().filter(|g| makes(g)) {
            let Some(ground) = crate::difficulty::ground::load(&mut rf, &g.map).unwrap() else {
                continue;
            };
            for (j, p) in std::iter::once(g.spot).chain(g.more.iter().copied()).enumerate() {
                let kind: &str = if j == 0 || g.more_kind.is_empty() { &g.new_kind } else { &g.more_kind };
                let anchors: &[ed::Anchor] = &d.kind(kind).unwrap().anchors;
                if !anchors.is_empty() && anchors.iter().all(|a| matches!(a, ed::Anchor::Underwater | ed::Anchor::WaterSurface)) {
                    let id: String = format!("extra/gate/{:02}/{j}", g.id);
                    if !d.placement(&id).and_then(|x| x.spot.as_ref()).is_some_and(ed::wet) {
                        bad.push(format!("gate {} {:?} {kind}: lives only in water and {id} is not in water", g.id, p));
                    }
                    swims += 1;
                    continue;
                }
                let flies: bool = kind == KEESE_GUARD || kind == POE_GUARD || kind == "Enemy_Peahat";
                let (up, down): (f32, f32) = if flies { (1.0, 10.0) } else { (0.6, 0.6) };
                match ground.floor_near(p[0], p[1], p[2], up, down) {
                    None => bad.push(format!("gate {} {:?} {kind}: no navmesh floor, floors here {:?}", g.id, p, ground.floors(p[0], p[2]).iter().map(|f| f.0).collect::<Vec<f32>>())),
                    Some((_, face)) => {
                        let c: f32 = ground.clear(p);
                        let min_c: f32 = if g.id == 9 { 0.35 } else { 0.5 };
                        if !flies && c < min_c {
                            bad.push(format!("gate {} {:?} {kind}: {c:.2} from a wall (face {face})", g.id, p));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        assert_eq!(swims, 0);
    }

    const NEAR: f32 = 12.0;
    const DROP: f32 = 3.6;
    const JUMP: f32 = 4.1;
    const STEP: f32 = 0.8;
    const CELL: f32 = 0.5;
    const REACH: f32 = 140.0;
    const CLOSED: [u8; 1] = [23];
    const WEST_ROCKS: (f32, f32) = (-19.9, -33.0);

    fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
        let d: [f32; 2] = [b[0] - a[0], b[1] - a[1]];
        let l: f32 = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
        let t: f32 = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0);
        (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
    }

    fn blocked(x: f32, y: f32, z: f32, g: &Gate) -> bool {
        (matches!(g.id, 15 | 16) && x < WEST_ROCKS.0 && z > WEST_ROCKS.1)
            || walls(g).into_iter().any(|(a, b)| {
                let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
                let d: [f32; 2] = [(b[0] - a[0]) / len, (b[2] - a[2]) / len];
                let (p, q): ([f32; 2], [f32; 2]) = ([a[0] - d[0] * MARGIN, a[2] - d[1] * MARGIN], [b[0] + d[0] * MARGIN, b[2] + d[1] * MARGIN]);
                (y - a[1].min(b[1])).abs() < 3.5 && seg_dist([x, z], p, q) < BARRIER_HALF
            })
    }

    fn lower(ground: &crate::difficulty::ground::Ground, x: f32, z: f32, from: f32, down: f32) -> Option<f32> {
        ground.floors(x, z).into_iter().map(|f| f.0).filter(|y| *y <= from && *y >= from - down).fold(None, |m: Option<f32>, y| Some(m.map_or(y, |m| m.max(y))))
    }

    fn leaks(rf: &mut Romfs, g: &Gate) -> Option<Vec<[f32; 3]>> {
        let ground: crate::difficulty::ground::Ground = crate::difficulty::ground::load(rf, &g.map).unwrap()?;
        if ground.tiles {
            return None;
        }
        let start: (f32, u32) = ground.floor_near(g.spot[0], g.spot[1], g.spot[2], 0.6, 0.6)?;
        let c: [f32; 3] = mid(g);
        let key = |x: f32, z: f32, y: f32| ((x / CELL).round() as i32, (z / CELL).round() as i32, (y * 2.0).round() as i32);
        let mut seen: std::collections::BTreeSet<(i32, i32, i32)> = std::collections::BTreeSet::new();
        let mut todo: Vec<[f32; 3]> = vec![[g.spot[0], start.0, g.spot[2]]];
        seen.insert(key(g.spot[0], g.spot[2], start.0));
        let mut out: Vec<[f32; 3]> = Vec::new();
        while let Some(p) = todo.pop() {
            for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let mut found: Option<(f32, f32, f32)> = None;
                for k in 1..=(JUMP * 2.0 / dx.hypot(dz)) as usize {
                    let (x, z): (f32, f32) = (p[0] + dx * CELL * k as f32, p[2] + dz * CELL * k as f32);
                    if blocked(x, p[1], z, g) {
                        break;
                    }
                    let hit: Option<f32> = if k == 1 { lower(&ground, x, z, p[1] + STEP, DROP + STEP) } else { lower(&ground, x, z, p[1] - 0.3, DROP) };
                    if let Some(y) = hit {
                        found = Some((x, y, z));
                        break;
                    }
                    if k == 1 && ground.floors(x, z).iter().any(|f| f.0 > p[1] + STEP && f.0 < p[1] + 8.0) {
                        break;
                    }
                }
                let Some((x, y, z)) = found else {
                    continue;
                };
                if (x - c[0]).hypot(z - c[2]) > REACH || blocked(x, y, z, g) || !seen.insert(key(x, z, y)) {
                    continue;
                }
                todo.push([x, y, z]);
                for (a, b) in walls(g) {
                    let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
                    let side: f32 = n[0] * (x - a[0]) + n[1] * (z - a[2]);
                    if side < -2.0 && (y - a[1].min(b[1])).abs() < 6.0 && seg_dist([x, z], [a[0], a[2]], [b[0], b[2]]) < NEAR {
                        out.push([x, y, z]);
                    }
                }
            }
        }
        Some(out)
    }

    #[test]
    fn the_barrier_cuts_the_floor_so_a_walker_on_the_guard_side_cannot_reach_the_far_side() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let mut checked: Vec<u8> = Vec::new();
        for g in gs().iter().filter(|g| makes(g)) {
            let Some(l) = leaks(&mut rf, g) else {
                continue;
            };
            checked.push(g.id);
            if !l.is_empty() && CLOSED.contains(&g.id) {
                bad.push(format!("gate {}: {} floor points past the wall are reachable, first at {:?}", g.id, l.len(), l[0]));
            }
        }
        assert!(CLOSED.iter().all(|id| checked.contains(id)), "{checked:?}");
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_trail_guards_and_walls_keep_well_clear_of_the_goron_city_loading_zone() {
        let zone: [f32; 3] = [-1.65, 120.17, -26.12];
        for g in gs().iter().filter(|g| matches!(g.id, 15 | 16)) {
            for p in std::iter::once(g.spot).chain(g.more.iter().copied()) {
                assert!(dist(p, zone) >= 8.0, "gate {} guard {:?}", g.id, p);
            }
            for (a, b) in walls(g) {
                let reach: f32 = MARGIN + BARRIER_HALF;
                let d: f32 = seg_dist([zone[0], zone[2]], [a[0], a[2]], [b[0], b[2]]);
                assert!(d - reach >= 8.0, "gate {} wall {d}", g.id);
            }
        }
    }

    #[test]
    fn enemy_gate_barriers_require_the_guard_soul_flag_when_enemy_souls_is_on() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let g20: Gate = gs().iter().find(|g| g.id == 20).unwrap().clone();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (off, _): (Vec<Out>, Vec<Pt>) = stage_with_souls(&mut rf, &none, std::slice::from_ref(&g20), &Map::new(), false).unwrap();
        let (on, _): (Vec<Out>, Vec<Pt>) = stage_with_souls(&mut rf, &none, std::slice::from_ref(&g20), &Map::new(), true).unwrap();
        let g_off: &Out = off.iter().find(|o| o.path.ends_with(".logic.module.ainb")).unwrap();
        let g_on: &Out = on.iter().find(|o| o.path.ends_with(".logic.module.ainb")).unwrap();
        let a_off: Ainb = Ainb::parse(&g_off.z).unwrap();
        let a_on: Ainb = Ainb::parse(&g_on.z).unwrap();
        assert!(audit(&a_on).is_empty(), "{:?}", audit(&a_on));
        let raw_off: String = String::from_utf8_lossy(&g_off.z).into_owned();
        let raw_on: String = String::from_utf8_lossy(&g_on.z).into_owned();
        assert!(!raw_off.contains("Ootrr_EnemySoul_Peahat"));
        assert!(raw_on.contains("Ootrr_EnemySoul_Peahat"));
        assert_eq!(a_on.els.len(), a_off.els.len() + 4);
        assert!(!off.iter().any(|o| o.path == BARRIER_PACK || o.path == SOUL_PACK));
        assert!(!on.iter().any(|o| o.path == BARRIER_PACK));
        let soul_pack: &Out = on.iter().find(|o| o.path == SOUL_PACK).unwrap();
        let soul_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&soul_pack.z).unwrap()).unwrap();
        assert!(soul_es.iter().any(|e| e.name == SOUL_AI));
        assert!(soul_es.iter().any(|e| e.name == SOUL_AI_INFO));
        assert!(soul_es.iter().any(|e| e.name == SOUL_PARAM));
        assert!(!soul_es.iter().any(|e| e.name == COUNTER_AI || e.name == COUNTER_AI_INFO));
        let soul_ai: Ainb = Ainb::parse(&sarc::get(&soul_es, SOUL_AI).unwrap().data).unwrap();
        assert!(audit(&soul_ai).is_empty(), "{:?}", audit(&soul_ai));
        assert_eq!(soul_ai.pool.get(u32::from_le_bytes(soul_ai.hdr[8..12].try_into().unwrap())), Some(SOUL_AI_TITLE));
        let map_on: &Out = on.iter().find(|o| o.path == file(&g20, "Static")).unwrap();
        let map_byml: Byml = Byml::parse(&rf.zs.decompress(&map_on.z).unwrap()).unwrap();
        assert!(actors(&map_byml).iter().any(|n| text(n, "Gyaml") == SOUL_BARRIER));
        assert!(!actors(&map_byml).iter().any(|n| text(n, "Gyaml") == BARRIER));
        let info_out: &Out = on.iter().find(|o| o.path == ACTOR_INFO).unwrap();
        let game_out: &Out = on.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap();
        let tag_out: &Out = on.iter().find(|o| o.path == TAG).unwrap();
        let info_y: Byml = Byml::parse(&rf.zs.decompress(&info_out.z).unwrap()).unwrap();
        let game_y: Byml = Byml::parse(&rf.zs.decompress(&game_out.z).unwrap()).unwrap();
        let tag_t: Table = Table::parse(&rf.zs.decompress(&tag_out.z).unwrap()).unwrap();
        assert!(crate::pickup_pack::rows::find(&info_y, SOUL_BARRIER).is_some());
        assert!(crate::pickup_pack::rows::find(&game_y, SOUL_BARRIER).is_some());
        assert!(!tag_t.tags_of(SOUL_BARRIER).is_empty());
        let mut rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in &on {
            crate::staging::grow_out(&mut rf, &mut rst, o).unwrap();
        }
        assert!(rst.get(SOUL_PACK).is_some());
        assert!(rst.get(SOUL_AI).is_some());
        assert!(rst.get(SOUL_AI_INFO).is_some());
        assert!(rst.get(SOUL_PARAM).is_some());
    }

    fn multi_of(a: &Ainb, i: usize) -> Vec<(usize, u16)> {
        let m: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, crate::gerudo_card::MULTI).unwrap()).unwrap();
        if m.src >= 0 {
            return vec![(m.src as usize, m.plug as u16)];
        }
        let start: usize = (-100 - i32::from(m.src)) as usize;
        (start..start + m.plug as usize).map(|j| (u16::from_le_bytes([a.multi[8 * j], a.multi[8 * j + 1]]) as usize, u16::from_le_bytes([a.multi[8 * j + 2], a.multi[8 * j + 3]]))).collect()
    }

    fn unbeaten_parts(a: &Ainb, get: usize, id: u8) -> (usize, usize) {
        let readers: Vec<usize> = (0..a.els.len()).filter(|&i| matches!(a.el_name(i), n if n == AND_PLAIN || n == OR_PLAIN) && multi_of(a, i).iter().any(|x| x.0 == get)).collect();
        assert_eq!(readers.len(), 2, "gate {id}: only the unbeaten read and the beaten-at-load AND read the flag");
        let before: usize = *readers.iter().find(|&&i| a.el_name(i) == AND_PLAIN).unwrap();
        let unbeaten: usize = *readers.iter().find(|&&i| a.el_name(i) == OR_PLAIN).unwrap();
        assert_eq!(multi_of(a, unbeaten), vec![(get, 0)], "gate {id}");
        let parts: Vec<(usize, u16)> = multi_of(a, before);
        assert_eq!(parts.len(), 2, "gate {id}");
        assert_eq!(parts[0], (get, 0), "gate {id}");
        let fresh: usize = parts[1].0;
        assert_eq!((a.el_name(fresh), parts[1].1), (gs::LATCH, 0), "gate {id}: set at load is the flag with the latch still false");
        let from: crate::ainb::Input = a.input(BOOL, a.find_in(fresh, BOOL, crate::gerudo_card::MULTI).unwrap()).unwrap();
        assert_eq!((from.src as usize, from.plug), (unbeaten, 0), "gate {id}: the latch remembers that the flag was not set");
        (before, fresh)
    }

    fn check_beaten_gates(mode: crate::enemy_souls::Mode) -> usize {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return 0;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (outs, _): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, gs(), &Map::new(), mode).unwrap();
        let lo: &Out = outs.iter().find(|o| o.path == crate::chest_slot::LIST).unwrap();
        let list: Byml = Byml::parse(&rf.zs.decompress(&lo.z).unwrap()).unwrap();
        let game: Byml = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let mut seen: Vec<String> = Vec::new();
        let mut soul_ands: usize = 0;
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            let gate: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            let flag: String = flag_of(gate);
            assert!(saved_flags::has(&list, &flag) && !saved_flags::has(&game, &flag), "gate {id}");
            assert!(gate.target.chest().is_some() || !seen.contains(&flag), "gate {id}: only the ages of one chest share a flag");
            if !seen.contains(&flag) {
                seen.push(flag.clone());
            }
            let gets: Vec<usize> = a.find_els(saved_flags::LOGIC_GET).into_iter().filter(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).collect();
            let sets: Vec<usize> = a.find_els(saved_flags::LOGIC_SET).into_iter().filter(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).collect();
            assert_eq!((gets.len(), sets.len()), (1, 1), "gate {id}");
            let d: crate::ainb::Input = a.input(BOOL, a.find_in(sets[0], BOOL, saved_flags::DRIVE).unwrap()).unwrap();
            assert_eq!((a.el_name(d.src as usize), d.plug), (gs::LATCH, 1), "gate {id}: the save is driven by the win latch");
            let held: Vec<(usize, u16)> = multi_of(&a, d.src as usize);
            assert_eq!(held.len(), 1, "gate {id}");
            assert_eq!((a.el_name(held[0].0), held[0].1), (AND_PLAIN, 1), "gate {id}: the latch holds the all-dead AND");
            let from: Vec<(usize, u16)> = multi_of(&a, held[0].0);
            assert_eq!(a.el_name(from[0].0), DELAY_NODE, "gate {id}: settled first");
            assert!(from.iter().all(|x| a.el_name(x.0) != HIT_NODE), "gate {id}: where Link stands when the last guard dies does not matter");
            let foes: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == NODE && a.prop_str(i, NAME).is_some_and(|n| n.starts_with("Enemy_"))).collect();
            let mut dead: Vec<usize> = Vec::new();
            for x in &from[1..] {
                if a.el_name(x.0) == NODE {
                    assert_eq!(x.1, 0, "gate {id}: a guard's Dead");
                    dead.push(x.0);
                } else {
                    assert_eq!((a.el_name(x.0), x.1), (AND_PLAIN, 1), "gate {id}: a guard with a soul is done when it is dead and the soul is held");
                    let parts: Vec<(usize, u16)> = multi_of(&a, x.0);
                    assert_eq!((a.el_name(parts[0].0), parts[0].1), (NODE, 0), "gate {id}");
                    assert_eq!(a.el_name(parts[1].0), crate::gerudo_card::GET_BOOL, "gate {id}");
                    assert!(a.in_str(parts[1].0, "GameDataNameBool").is_some_and(|n| n.starts_with(FP) || n.starts_with("Ootrr_")), "gate {id}");
                    dead.push(parts[0].0);
                    soul_ands += 1;
                }
            }
            let guards: Vec<usize> = foes.iter().copied().filter(|&f| dead.contains(&f)).collect();
            assert!(!guards.is_empty() && guards.len() == dead.len(), "gate {id}: every guard is waited for");
            let (before, fresh): (usize, usize) = unbeaten_parts(&a, gets[0], id);
            let mut deleted: usize = 0;
            let mut kept: usize = 0;
            for &f in &guards {
                let del: crate::ainb::Input = a.input(BOOL, a.find_in(f, BOOL, DELETE).unwrap()).unwrap();
                if del.src < 0 {
                    kept += 1;
                } else {
                    assert_eq!((del.src as usize, del.plug), (before, 1), "gate {id}: an added guard is deleted at load once the gate is saved");
                    deleted += 1;
                }
            }
            if makes(gate) {
                assert_eq!(deleted, 1 + gate.more.len(), "gate {id}: each added guard is deleted at load once the gate is saved");
                assert_eq!(kept, gate.watched_vanilla.len(), "gate {id}: each watched vanilla guard is never deleted");
            } else {
                assert_eq!(deleted, 0, "gate {id}: an enemy the game placed is never deleted");
                assert_eq!(kept, guards.len(), "gate {id}: every vanilla guard is kept");
            }
            for i in (0..a.els.len()).filter(|&i| a.prop_str(i, NAME).is_some_and(|n| n.starts_with(BARRIER) || n.starts_with(SOUL_BARRIER))) {
                let del: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, DELETE).unwrap()).unwrap();
                assert_eq!((del.src as usize, del.plug), (before, 1), "gate {id}: the barrier is deleted at load once the gate is saved");
                let fin: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, FINISH).unwrap()).unwrap();
                assert_eq!((a.el_name(fin.src as usize), fin.plug), (gs::LATCH, 1), "gate {id}: the barrier drops on the open latch");
                assert!(fin.src as usize != fresh);
            }
        }
        let mut want: Vec<String> = gs().iter().map(flag_of).collect();
        want.sort();
        want.dedup();
        seen.sort();
        assert_eq!(seen, want);
        soul_ands
    }

    #[test]
    fn a_beaten_gate_is_saved_and_its_added_guards_and_barrier_stay_away() {
        assert_eq!(check_beaten_gates(crate::enemy_souls::Mode::Off), 0);
    }

    #[test]
    fn a_beaten_gate_is_saved_and_needs_the_held_soul_when_enemy_souls_is_on() {
        if dump().is_none() {
            return;
        }
        let n: usize = check_beaten_gates(crate::enemy_souls::Mode::Enemies);
        assert!(n > 0, "no gate waited for a soul");
        eprintln!("gates whose win also waits for a held soul: {n}");
    }

    fn enter_and_win_flags(mode: crate::enemy_souls::Mode) -> Option<Vec<(u8, Vec<String>, Vec<String>)>> {
        let root: std::path::PathBuf = dump()?;
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (outs, _): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, gs(), &Map::new(), mode).unwrap();
        let mut rows: Vec<(u8, Vec<String>, Vec<String>)> = Vec::new();
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            let gate: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            let reads = |i: usize| -> Vec<String> { multi_of(&a, i).iter().filter_map(|x| a.in_str(x.0, "GameDataNameBool").map(str::to_string)).collect() };
            let enters: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == AND_PLAIN && multi_of(&a, i).iter().any(|x| a.el_name(x.0) == AND_NODE)).collect();
            assert_eq!(enters.len(), 1, "gate {id}: one AND reads where Link stands");
            let flag: String = flag_of(gate);
            let set: usize = a.find_els(saved_flags::LOGIC_SET).into_iter().find(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).unwrap();
            let (won, _): (usize, i16) = src_of(&a, set, saved_flags::DRIVE);
            let all: usize = multi_of(&a, won)[0].0;
            let win: Vec<String> = multi_of(&a, all).iter().filter(|x| a.el_name(x.0) == AND_PLAIN).flat_map(|x| reads(x.0)).collect();
            rows.push((id, reads(enters[0]), win));
        }
        Some(rows)
    }

    #[test]
    fn feat_every_gate_shuts_on_entry_alone_with_or_without_enemy_souls() {
        let Some(on) = enter_and_win_flags(crate::enemy_souls::Mode::Enemies) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let off: Vec<(u8, Vec<String>, Vec<String>)> = enter_and_win_flags(crate::enemy_souls::Mode::Off).unwrap();
        for (id, enter, _) in on.iter().chain(&off) {
            assert!(enter.is_empty(), "gate {id}: shuts on entry alone, got {enter:?}");
        }
    }

    #[test]
    fn a_saved_flag_that_reads_false_or_is_missing_gives_an_unbeaten_gate_not_a_lock() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (outs, _): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, gs(), &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            let gate: &Gate = gs().iter().find(|g| g.id == id).unwrap();
            let flag: String = flag_of(gate);
            let get: usize = a.find_els(saved_flags::LOGIC_GET).into_iter().find(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).unwrap();
            let (before, fresh): (usize, usize) = unbeaten_parts(&a, get, id);
            let enters: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == AND_PLAIN && multi_of(&a, i).contains(&(fresh, 1))).collect();
            assert_eq!(enters.len(), 1, "gate {id}: only enter reads the latch of an unset flag, so a false or missing flag lets the gate start");
            let place: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME).is_some_and(|n| n.starts_with("Enemy_") || n.starts_with(BARRIER))).collect();
            for i in place {
                let c: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap();
                if c.src >= 0 {
                    assert!(c.src as usize != before && c.src as usize != get && c.src as usize != fresh, "gate {id}: nothing is created by the beaten flag");
                    if a.in_str(c.src as usize, "GameDataNameBool") == Some(SWORD) {
                        continue;
                    }
                    assert_eq!((a.el_name(c.src as usize), c.plug), (gs::LATCH, 1), "gate {id}: created on the lock latch");
                }
            }
        }
    }

    fn built(rf: &mut Romfs, g: &Gate) -> Option<(Byml, Found, Plan, Scene, Scene)> {
        let mut l: Loaded = load(rf, &none, &g.map).unwrap();
        let mut yd: Byml = l.yd.clone();
        let raws: [&[u8]; 2] = [&l.raw_s, &l.raw_d];
        let found: Found = resolve_with(&l.ys, &mut yd, &raws, g, &Map::new()).unwrap()?;
        let plan: Plan = place_with(&mut l.ys, &raws, g, &found, &[]).unwrap();
        let (lock, wall): (Scene, Scene) = gs::place_gate(&mut l.ys, &yd, &raws, g, &found, &plan).unwrap();
        Some((l.ys, found, plan, lock, wall))
    }

    fn dsts(n: &Node) -> Vec<u64> {
        let mut v: Vec<u64> = n.get("Links").and_then(|l| l.as_arr()).unwrap().iter().filter_map(|l| match l.get("Dst") {
            Some(Node::U64(h)) => Some(*h),
            _ => None,
        }).collect();
        v.sort();
        v
    }

    fn ref_hashes(ys: &Byml, plan: &Plan, ids: &[String]) -> Vec<u64> {
        let g: &Node = ys.root.get("AiGroups").unwrap().as_arr().unwrap().iter().find(|x| text(x, "Logic") == plan.module).unwrap();
        let mut v: Vec<u64> = ids
            .iter()
            .map(|id| match g.get("References").unwrap().as_arr().unwrap().iter().find(|r| text(r, "Id") == id).and_then(|r| r.get("Reference")) {
                Some(Node::U64(h)) => *h,
                _ => panic!("no reference to {id}"),
            })
            .collect();
        v.sort();
        v
    }

    fn flat(from: [f32; 3], to: [f32; 3], fwd: (f32, f32)) -> f32 {
        (to[0] - from[0]) * fwd.0 + (to[2] - from[2]) * fwd.1
    }

    #[test]
    fn every_gate_places_both_scenes_where_the_scene_table_says_and_links_what_each_shows() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut n: usize = 0;
        for g in ws().into_iter().filter(|g| !g.held) {
            let Some((ys, found, plan, lock, wall)) = built(&mut rf, g) else {
                continue;
            };
            n += 1;
            let acts: &[Node] = actors(&ys);
            let mid: [f32; 3] = gs::mid_of(&found.guards).unwrap();
            let wm: [f32; 3] = gs::wall_mid(g.a, g.b);
            let named = |s: &Scene, name: &str| -> Vec<&Node> { acts.iter().filter(|a| text(a, "Gyaml") == gs::ANCHOR && text(a, "Name") == name && hash_of(a).is_some_and(|h| s.hashes.contains(&h))).collect() };
            if g.cameras.trigger.is_none() {
                for j in gs::JUDGES {
                    let v: Vec<&Node> = named(&lock, j);
                    assert_eq!(v.len(), 1, "gate {}: {j}", g.id);
                    let at: [f32; 3] = vec3(v[0], "Translate").unwrap();
                    let yaw: f32 = gs::facing(vec3(v[0], "Rotate").unwrap()).unwrap();
                    let fwd: (f32, f32) = (-yaw.sin(), -yaw.cos());
                    assert!(((at[0] - mid[0]).hypot(at[2] - mid[2]) - gs::JUDGE_REACH).abs() < 1e-2, "gate {}", g.id);
                    assert!(flat(at, mid, fwd) > gs::JUDGE_REACH - 1e-2, "gate {}: the camera looks at the guards", g.id);
                    for gd in &found.guards {
                        assert!(flat(at, vec3(gd, "Translate").unwrap(), fwd) > 0.0, "gate {}: every guard is in front of the camera", g.id);
                    }
                    assert!(flat(at, wm, fwd) > gs::JUDGE_REACH, "gate {}: the wall middle is in front of the camera, beyond the guards", g.id);
                }
                for c in gs::CENTRES {
                    let v: Vec<&Node> = named(&lock, c);
                    assert_eq!(v.len(), 1, "gate {}: {c}", g.id);
                    let at: [f32; 3] = vec3(v[0], "Translate").unwrap();
                    assert!((at[0] - mid[0]).abs() < 1e-3 && (at[2] - mid[2]).abs() < 1e-3, "gate {}", g.id);
                }
            }
            let w: Vec<&Node> = named(&wall, gs::WALL_SPOT);
            assert_eq!(w.len(), 1, "gate {}", g.id);
            if g.cameras.unlock.is_none() {
                let at: [f32; 3] = vec3(w[0], "Translate").unwrap();
                assert!((at[0] - wm[0]).abs() < 1e-3 && (at[1] - wm[1]).abs() < 1e-3 && (at[2] - wm[2]).abs() < 1e-3, "gate {}: the wall anchor is at the wall middle", g.id);
                let yaw: f32 = gs::facing(vec3(w[0], "Rotate").unwrap()).unwrap();
                assert!(flat(at, g.spot, (yaw.sin(), yaw.cos())) > 0.0, "gate {}: the wall anchor faces the guards' side", g.id);
            }
            let req = |s: &Scene| -> &Node { acts.iter().find(|a| hash_of(a) == Some(s.hashes[0])).unwrap() };
            let foes: Vec<String> = plan.guards.iter().chain(plan.hands.iter()).cloned().collect();
            let bars: Vec<String> = plan.counters.iter().map(|c| c.1.clone()).collect();
            let barrier: Vec<u64> = ref_hashes(&ys, &plan, &bars);
            let mut want_lock: Vec<u64> = [lock.hashes[1..].to_vec(), ref_hashes(&ys, &plan, &foes), barrier.clone()].concat();
            want_lock.sort();
            let mut want_wall: Vec<u64> = [wall.hashes[1..].to_vec(), barrier].concat();
            want_wall.sort();
            assert_eq!(text(req(&lock), "Gyaml"), gs::REQUEST);
            assert_eq!(dsts(req(&lock)), want_lock, "gate {}: the lock request links the guards and the barrier", g.id);
            assert_eq!(dsts(req(&wall)), want_wall, "gate {}: the wall request links the barrier", g.id);
            let ev = |s: &Scene| -> String { text(req(s).get("Dynamic").unwrap(), gs::REQUEST_KEY).to_string() };
            assert_eq!((ev(&lock).as_str(), ev(&wall).as_str()), (gs::LOCK_EVENT, gs::WALL_EVENT));
        }
        assert_eq!(n, ws().into_iter().filter(|g| !g.held).count(), "active wall gates built");
        eprintln!("gates with both scenes placed and linked: {n}");
    }

    fn link_in(a: &Ainb, i: usize, kind: usize, name: &str) -> (usize, i16) {
        let x: crate::ainb::Input = a.input(kind, a.find_in(i, kind, name).unwrap()).unwrap();
        (x.src as usize, x.plug)
    }

    fn word(a: &Ainb, i: usize, kind: usize, name: &str) -> [u8; 4] {
        let x: crate::ainb::Input = a.input(kind, a.find_in(i, kind, name).unwrap()).unwrap();
        [x.val[0], x.val[1], x.val[2], x.val[3]]
    }

    #[test]
    fn the_signal_table_is_wired_in_every_gate_graph_with_a_frame_limit_in_both_latches() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (outs, _): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, gs(), &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        let mut graphs: usize = 0;
        for o in outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")) {
            graphs += 1;
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            let id: u8 = o.path["Logic/Gimmick_EnemyGate_".len()..][..2].parse().unwrap();
            assert!(audit(&a).is_empty(), "gate {id}");
            let reqs: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == gs::REQUEST_NODE).collect();
            assert_eq!(reqs.len(), 2, "gate {id}: a lock scene and a wall scene");
            let mut frames: Vec<f32> = Vec::new();
            let mut latches: Vec<usize> = Vec::new();
            let mut quiets: Vec<usize> = Vec::new();
            for &r in &reqs {
                let req_errs: Vec<String> = crate::ainb::scene::check_one_shot_requester(&a, r);
                assert!(req_errs.is_empty(), "gate {id}: {req_errs:?}");
                let (trig_latch, tp): (usize, i16) = link_in(&a, r, BOOL, "EventRequestTrigger");
                assert_eq!((a.el_name(trig_latch), tp), (gs::LATCH, 1), "gate {id}: event trigger is latched");
                let (go, plug): (usize, i16) = link_in(&a, trig_latch, BOOL, crate::gerudo_card::MULTI);
                assert_eq!((a.el_name(go), plug), (AND_PLAIN, 1), "gate {id}: a scene starts when the signal holds and Link is not riding or carrying");
                let loud: Vec<(usize, u16)> = multi_of(&a, go);
                assert_eq!((loud.len(), loud[0].1, loud[1].1), (2, 1, 0), "gate {id}");
                let quiet: usize = loud[1].0;
                quiets.push(quiet);
                assert_eq!(a.el_name(quiet), OR_PLAIN, "gate {id}");
                let states: Vec<(usize, u16)> = multi_of(&a, quiet);
                let mut vals: Vec<i32> = states.iter().map(|s| {
                    assert_eq!((a.el_name(s.0), s.1), (gs::STATE_NODE, 1), "gate {id}");
                    i32::from_le_bytes(word(&a, s.0, INT, gs::STATE_KEY))
                }).collect();
                vals.sort();
                assert_eq!(vals, vec![gs::RIDING, gs::CARRYING], "gate {id}: riding is 1, carrying is 12");
                let either: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == OR_PLAIN && multi_of(&a, i).contains(&(r, gs::EVENT_BOOL as u16))).collect();
                assert_eq!(either.len(), 1, "gate {id}");
                let ins: Vec<(usize, u16)> = multi_of(&a, either[0]);
                assert_eq!(ins.len(), 3, "gate {id}: the scene's bool, the frame limit, and the quiet bypass");
                let (d, dp): (usize, u16) = ins[1];
                assert_eq!((a.el_name(d), dp), (DELAY_NODE, 0), "gate {id}");
                assert_eq!(link_in(&a, d, BOOL, "Bool"), (go, 1), "gate {id}: the limit counts from the start of the scene");
                frames.push(f32::from_le_bytes(word(&a, d, F32, "Frame")));
                let (calm, cp): (usize, u16) = ins[2];
                assert_eq!((a.el_name(calm), cp), (AND_PLAIN, 1), "gate {id}");
                let quiet_in: Vec<(usize, u16)> = multi_of(&a, calm);
                assert_eq!((quiet_in[0], quiet_in[1]), (loud[0], (quiet, 1)), "gate {id}: without a scene when Link rides or carries");
                let l: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_name(i) == gs::LATCH && link_in(&a, i, BOOL, crate::gerudo_card::MULTI) == (either[0], 1)).collect();
                assert_eq!(l.len(), 1, "gate {id}: one latch per scene");
                latches.push(l[0]);
            }
            assert_eq!(quiets[0], quiets[1], "gate {id}: one quiet signal");
            assert_eq!(frames.iter().map(|f| *f as u32).collect::<Vec<u32>>().iter().copied().fold((0u32, 0u32), |s, f| if f == 60 { (s.0 + 1, s.1) } else if f == 300 { (s.0, s.1 + 1) } else { s }), (1, 1), "gate {id}: 60 frames after enter, 300 after win: {frames:?}");
            let lock_i: usize = if frames[0] == gs::LOCK_FRAMES { 0 } else { 1 };
            let (lock_r, open_r): (usize, usize) = (reqs[lock_i], reqs[1 - lock_i]);
            let enter: (usize, u16) = multi_of(&a, link_in(&a, link_in(&a, lock_r, BOOL, "EventRequestTrigger").0, BOOL, crate::gerudo_card::MULTI).0)[0];
            assert_eq!((a.el_name(enter.0), enter.1), (AND_PLAIN, 1), "gate {id}: enter");
            let win: (usize, u16) = multi_of(&a, link_in(&a, link_in(&a, open_r, BOOL, "EventRequestTrigger").0, BOOL, crate::gerudo_card::MULTI).0)[0];
            assert_eq!((a.el_name(win.0), win.1), (gs::LATCH, 1), "gate {id}: open follows the win latch");
            let sets: Vec<usize> = a.find_els(saved_flags::LOGIC_SET);
            let drive: Vec<usize> = sets.iter().copied().filter(|&s| link_in(&a, s, BOOL, saved_flags::DRIVE) == (win.0, 1)).collect();
            assert_eq!(drive.len(), 1, "gate {id}: the beaten flag is set on win, not on open");
            let lock_latch: usize = latches[lock_i];
            let open_latch: usize = latches[1 - lock_i];
            for i in (0..a.els.len()).filter(|&i| a.prop_str(i, NAME).is_some_and(|n| n.starts_with(BARRIER) || n.starts_with(SOUL_BARRIER))) {
                assert_eq!(link_in(&a, i, BOOL, CREATE), (lock_latch, 1), "gate {id}: the barrier is made on lock");
                assert_eq!(link_in(&a, i, BOOL, FINISH), (open_latch, 1), "gate {id}: the barrier drops on open");
            }
        }
        assert_eq!(graphs, gs().len());
    }

    #[test]
    fn the_gate_flags_register_beside_another_features_flag() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let other: String = saved_flags::name("Gems", "KokiriForest_Child", 1);
        let game_z: Vec<u8> = rf.read(crate::chest_slot::LIST).unwrap();
        let game: Byml = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let mut first: Byml = game.clone();
        assert_eq!(saved_flags::register(&mut first, &[other.as_str()]).unwrap(), 1);
        let first_z: Vec<u8> = zs::compress_raw(&first.write().unwrap(), dict_id(&game_z)).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == crate::chest_slot::LIST { Some(first_z.clone()) } else { None } };
        let outs: Vec<Out> = stage(&mut rf, &have, gs()).unwrap();
        let lists: Vec<&Out> = outs.iter().filter(|o| o.path == crate::chest_slot::LIST).collect();
        assert_eq!(lists.len(), 1);
        let now: Byml = Byml::parse(&rf.zs.decompress(&lists[0].z).unwrap()).unwrap();
        assert!(saved_flags::has(&now, &other), "the other feature's flag is kept");
        let mut want: Vec<String> = gs().iter().map(flag_of).collect();
        want.sort();
        want.dedup();
        for n in &want {
            assert!(saved_flags::has(&now, n) && !saved_flags::has(&first, n), "{n}");
        }
        want.push(other);
        let mut hashes: Vec<u32> = want.iter().map(|n| saved_flags::hash(n)).collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), want.len(), "no two flags share a hash");
        let rows = |y: &Byml| -> usize { y.root.get("Data").and_then(|d| d.get("Bool")).and_then(|l| l.as_arr()).map(|l| l.len()).unwrap_or(0) };
        assert_eq!(rows(&now), rows(&game) + want.len());
        let size = |y: &Byml, k: &str| -> i64 {
            match y.root.get("MetaData").and_then(|m| m.get(k)) {
                Some(Node::I32(x)) => i64::from(*x),
                Some(Node::Arr(v)) => match v.first() {
                    Some(Node::I32(x)) => i64::from(*x),
                    _ => panic!(),
                },
                _ => panic!(),
            }
        };
        let grow: i64 = crate::ap::saved::ROW_BYTES * want.len() as i64;
        for k in ["SaveDataSize", "SaveDataOffsetPos", "AllDataSaveSize", "AllDataSaveOffset"] {
            assert_eq!(size(&now, k), size(&game, k) + grow, "{k}");
        }
        eprintln!("gates beside another flag: {} rows added, each save size grew by {grow}", want.len());
    }

    #[test]
    fn no_gate_is_staged_without_enemy_gates() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (outs, puts): (Vec<Out>, Vec<Pt>) = stage_with_mode(&mut rf, &none, &[], &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        assert!(outs.is_empty() && puts.is_empty());
    }

    const CHEST_TESTS: &str = include_str!("chest_gates.test.json");
    const CHEST_MAPS: [(&str, u64); 6] = [
        ("ZoraRiver_Child", 0x7aa865b1d1bc6070),
        ("ZoraRiver_Adult", 0x7aa865b1d1bc6070),
        ("InsideTheDekuTree", 0xb2df4cb474484f29),
        ("KakarikoVillage_Child", 0xb30e25a1c5e03c1e),
        ("KakarikoVillage_Adult", 0xb30e25a1c5e03c1e),
        ("KakarikoVillage_Adult_Alternative", 0xb30e25a1c5e03c1e),
    ];

    fn chest_data() -> ed::Data {
        let j: crate::json::Json = crate::json::parse(CHEST_TESTS).unwrap();
        ed::Data::parse(ed::KINDS, &j.get("placements").unwrap().to_string(), &j.get("gates").unwrap().to_string()).unwrap()
    }

    fn chest_stage(d: &ed::Data, mode: crate::enemy_souls::Mode) -> Option<(Romfs, Vec<Gate>, Res<(Vec<Out>, Vec<Pt>)>)> {
        let root: std::path::PathBuf = dump()?;
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let gates: Vec<Gate> = build(d).unwrap();
        let r: Res<(Vec<Out>, Vec<Pt>)> = stage_in(&mut rf, &none, d, &gates, &Map::new(), mode);
        Some((rf, gates, r))
    }

    fn out_or_game(rf: &mut Romfs, outs: &[Out], p: &str) -> Byml {
        match outs.iter().find(|o| o.path == p) {
            Some(o) => Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap(),
            None => rf.read_byml(p).unwrap(),
        }
    }

    fn chest_graphs(outs: &[Out]) -> Vec<(String, Ainb)> {
        outs.iter().filter(|o| o.path.starts_with("Logic/Gimmick_EnemyGate_")).map(|o| (o.path.clone(), Ainb::parse(&o.z).unwrap())).collect()
    }

    fn named_one(a: &Ainb, id: &str) -> usize {
        let v: Vec<usize> = named(a, id);
        assert_eq!(v.len(), 1, "{id}");
        v[0]
    }

    fn src_of(a: &Ainb, i: usize, name: &str) -> (usize, i16) {
        let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, name).unwrap()).unwrap();
        (x.src as usize, x.plug)
    }

    #[test]
    fn feat_chest_gates_pass_the_entrance_settings_and_leave_out_dungeon_chests_with_dungeon_entrances_shuffled() {
        let gates: Vec<Gate> = build(&chest_data()).unwrap();
        assert_eq!(gates.len(), 5);
        let on = |e: Shuffle| -> Vec<u8> { gates.iter().filter(|g| active(g, false, false, e)).map(|g| g.id).collect() };
        assert_eq!(on(Shuffle::Off), vec![43, 44, 45, 46, 47]);
        assert_eq!(on(Shuffle::Dungeons), vec![43, 44, 46, 47]);
        assert!(on(Shuffle::Wide).is_empty());
        assert!(gates.iter().all(|g| walls(g).is_empty() && count(g) == 0), "a chest gate has no barrier");
    }

    fn module_refs(y: &Byml, module: &str) -> Vec<u64> {
        y.root.get("AiGroups").and_then(|x| x.as_arr()).unwrap_or(&[]).iter().filter(|x| x.get("Logic").and_then(|m| m.as_str()) == Some(module)).flat_map(|x| x.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]).iter()).filter_map(|r| match r.get("Reference") {
            Some(Node::U64(v)) => Some(*v),
            _ => None,
        }).collect()
    }

    fn chest_maps_of<'a>(rf: &mut Romfs, gates: &'a [Gate]) -> Vec<(&'a str, Vec<&'a Gate>)> {
        let mut seen: Map<&'a str, Vec<u64>> = Map::new();
        let mut out: Vec<(&'a str, Vec<&'a Gate>)> = Vec::new();
        for g in gates.iter().filter(|g| g.target.chest().is_some()) {
            let h: u64 = g.target.chest().unwrap();
            for m in chest_maps(&g.map) {
                let ids: &Vec<u64> = seen.entry(m).or_insert_with(|| ["Static", "Dynamic"].iter().flat_map(|k| actors(&rf.read_byml(&map_file(m, k)).unwrap()).iter().filter_map(hash_of).collect::<Vec<u64>>()).collect());
                if !ids.contains(&h) {
                    continue;
                }
                match out.iter_mut().find(|x| x.0 == m) {
                    Some(x) => x.1.push(g),
                    None => out.push((m, vec![g])),
                }
            }
        }
        out
    }

    fn check_hidden_chests(rf: &mut Romfs, gates: &[Gate], outs: &[Out], puts: &[Pt], base: &[Out]) {
        let chest_gates: Vec<&Gate> = gates.iter().filter(|g| g.target.chest().is_some()).collect();
        let lo: &Out = outs.iter().find(|o| o.path == crate::chest_slot::LIST).unwrap();
        let list: Byml = Byml::parse(&rf.zs.decompress(&lo.z).unwrap()).unwrap();
        let mut flags: Vec<String> = chest_gates.iter().map(|g| flag_of(g)).collect();
        flags.sort();
        flags.dedup();
        let mut hs: Vec<u64> = chest_gates.iter().filter_map(|g| g.target.chest()).collect();
        hs.sort();
        hs.dedup();
        println!("CHEST {} gates, {} chests, {} flags", chest_gates.len(), hs.len(), flags.len());
        assert_eq!(flags.len(), hs.len(), "both ages and the story variant share one flag per chest");
        for f in &flags {
            assert!(saved_flags::has(&list, f), "{f}");
        }
        let read: Vec<String> = sources(gates);
        for o in outs.iter().filter(|o| o.path.starts_with("Banc/")) {
            assert!(read.contains(&o.path) || base.iter().any(|b| b.path == o.path), "{} is written but not in the files the build reads", o.path);
        }
        let spots: Vec<(&str, Vec<&Gate>)> = chest_maps_of(rf, gates);
        let mut want_puts: usize = 0;
        for (map, here) in &spots {
            let (ps, pd): (String, String) = (map_file(map, "Static"), map_file(map, "Dynamic"));
            assert!(read.contains(&ps) && read.contains(&pd), "{map}");
            let (s0, d0): (Byml, Byml) = (out_or_game(rf, base, &ps), out_or_game(rf, base, &pd));
            let (s1, d1): (Byml, Byml) = (out_or_game(rf, outs, &ps), out_or_game(rf, outs, &pd));
            let was: Vec<&Node> = actors(&s0).iter().chain(actors(&d0).iter()).collect();
            let now: Vec<&Node> = actors(&s1).iter().chain(actors(&d1).iter()).collect();
            let mine: Vec<u64> = here.iter().filter_map(|g| g.target.chest()).collect();
            let added: Vec<&Node> = now.iter().filter(|a| !was.iter().any(|w| hash_of(w) == hash_of(a))).copied().collect();
            let mut claimed_by: Vec<u64> = Vec::new();
            let mut rooms: Vec<Option<Node>> = Vec::new();
            for g in here {
                let h: u64 = g.target.chest().unwrap();
                let chest0: &Node = was.iter().find(|a| hash_of(a) == Some(h)).copied().unwrap();
                let in_s: Vec<&Node> = actors(&s1).iter().filter(|a| hash_of(a) == Some(h)).collect();
                assert_eq!(in_s.len(), 1, "{map} {h:016x}: one chest in the static file");
                assert!(!actors(&d1).iter().any(|a| hash_of(a) == Some(h)), "{map} {h:016x}: no chest left in the dynamic file");
                assert_eq!(text(in_s[0], "Gyaml"), gs::no_bake(text(chest0, "Gyaml")), "{map} {h:016x}: the chest is the hidden model");
                let mut c: Node = in_s[0].clone();
                c.set("Gyaml", Node::Str(text(chest0, "Gyaml").to_string()));
                assert_eq!(&c, chest0, "{map} {h:016x}: only the chest's model changes");
                let module: String = names(g, &[g.new_kind.to_string()], &[Mode::Trigger], &[]).module;
                let refs: Vec<u64> = module_refs(&s1, &module);
                let room: Option<&Node> = chest0.get("Dynamic").and_then(|x| x.get(gs::ROOM_KEY));
                let own: Vec<&Node> = added.iter().filter(|a| hash_of(a).is_some_and(|x| refs.contains(&x))).copied().collect();
                assert!(own.iter().any(|a| text(a, "Gyaml").starts_with("Enemy_")), "{map} gate {}: a guard", g.id);
                for a in &own {
                    assert_eq!(a.get("Dynamic").and_then(|x| x.get(gs::ROOM_KEY)), room, "{map} gate {}: an added {} stands in the chest's room", g.id, text(a, "Gyaml"));
                }
                claimed_by.extend(own.iter().filter_map(|a| hash_of(a)));
                if !rooms.contains(&room.cloned()) {
                    rooms.push(room.cloned());
                }
                want_puts += 1 + g.more.len();
            }
            if let [room] = rooms.as_slice() {
                for a in &added {
                    assert_eq!(a.get("Dynamic").and_then(|x| x.get(gs::ROOM_KEY)), room.as_ref(), "{map}: an added {} stands in the chests' room", text(a, "Gyaml"));
                }
            }
            for a in was.iter().filter(|a| !hash_of(a).is_some_and(|x| mine.contains(&x))) {
                assert!(now.contains(a), "{map}: {} {:?} changed or went", text(a, "Gyaml"), hash_of(a));
            }
            let kinds: Vec<&str> = added.iter().map(|a| text(a, "Gyaml")).collect();
            let requests: usize = added.iter().filter(|a| text(a, "Gyaml") == gs::REQUEST).count();
            let loose: Vec<&str> = added.iter().filter(|a| !hash_of(a).is_some_and(|x| claimed_by.contains(&x)) && text(a, "Gyaml") != gs::REQUEST).map(|a| text(a, "Gyaml")).collect();
            println!("CHEST {map}: {} chest gates, requests {requests}, added {}, in no gate group {loose:?}", here.len(), kinds.len());
            assert_eq!(requests, 2 * here.len(), "{map}: the lock scene and the chest scene of each chest");
            assert!(!kinds.iter().any(|k| k.starts_with("Obj_EnemyCounter")), "{map}: a chest gate has no barrier");
        }
        let plans: Vec<String> = chest_gates.iter().map(|g| names(g, &[g.new_kind.to_string()], &[Mode::Trigger], &[]).graph).collect();
        let gs_out: Vec<(String, Ainb)> = chest_graphs(outs).into_iter().filter(|(p, _)| plans.contains(p)).collect();
        assert_eq!(gs_out.len(), chest_gates.len(), "one graph per gate, the story variant shares the adult's");
        for (p, a) in &gs_out {
            assert!(audit(a).is_empty(), "{p}");
            let sword: bool = a.find_els(crate::gerudo_card::GET_BOOL).iter().any(|&i| a.in_str(i, "GameDataNameBool") == Some(SWORD));
            assert!(!sword, "{p}: a chest gate that shuts nobody in reads no sword flag");
        }
        let chest_puts: usize = puts.iter().filter(|p| p.id.strip_prefix("extra/gate/").and_then(|r| r.split('/').next()).and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| chest_gates.iter().any(|g| g.id == n))).count();
        assert_eq!(chest_puts, want_puts, "every guard of a gate once per map file");
    }

    #[test]
    fn feat_each_gated_chest_is_one_hidden_chest_in_the_static_file_of_every_map_it_stands_in_and_nothing_else_moves() {
        let d: ed::Data = chest_data();
        let Some((mut rf, gates, r)) = chest_stage(&d, crate::enemy_souls::Mode::Off) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (outs, puts): (Vec<Out>, Vec<Pt>) = r.unwrap();
        let mut spots: Vec<(&str, u64)> = chest_maps_of(&mut rf, &gates).iter().flat_map(|(m, gs)| gs.iter().map(|g| (*m, g.target.chest().unwrap()))).collect();
        let mut want: Vec<(&str, u64)> = CHEST_MAPS.to_vec();
        spots.sort();
        want.sort();
        assert_eq!(spots, want);
        check_hidden_chests(&mut rf, &gates, &outs, &puts, &[]);
    }

    fn check_no_hidden_lock(rf: &mut Romfs, gates: &[Gate], outs: &[Out]) -> Vec<String> {
        for g in gates.iter().filter(|g| g.target.chest().is_some()) {
            let h: u64 = g.target.chest().unwrap();
            let p: Plan = names(g, &[g.new_kind.to_string()], &[Mode::Trigger], &[]);
            let a: Ainb = Ainb::parse(&outs.iter().find(|o| o.path == p.graph).unwrap().z).unwrap();
            let flag: String = flag_of(g);
            let gets: Vec<usize> = a.find_els(saved_flags::LOGIC_GET).into_iter().filter(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).collect();
            let sets: Vec<usize> = a.find_els(saved_flags::LOGIC_SET).into_iter().filter(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).collect();
            assert_eq!((gets.len(), sets.len()), (1, 1), "gate {}", g.id);
            let (before, _): (usize, usize) = unbeaten_parts(&a, gets[0], g.id);
            let chest: usize = (0..a.els.len()).find(|&i| a.el_name(i) == gs::CHEST_NODE).unwrap();
            let (present, plug): (usize, i16) = src_of(&a, chest, CREATE);
            assert_eq!((a.el_name(present), plug), (gs::OR, 1), "gate {}", g.id);
            let why: Vec<(usize, u16)> = multi_of(&a, present);
            assert_eq!(why.len(), 3, "gate {}", g.id);
            assert_eq!(why[1], (before, 1), "gate {}: beaten at load", g.id);
            assert_eq!(a.in_str(why[2].0, "GameDataNameBool"), Some(crate::special::open_flag(h).as_str()), "gate {}: the chest was opened before", g.id);
            let open: usize = why[0].0;
            assert_eq!((a.el_name(open), why[0].1), (gs::LATCH, 1), "gate {}: the open latch", g.id);
            let won: (usize, i16) = src_of(&a, sets[0], saved_flags::DRIVE);
            let either: Vec<(usize, u16)> = multi_of(&a, multi_of(&a, open)[0].0);
            let late: Vec<usize> = either.iter().map(|x| x.0).filter(|&i| a.el_name(i) == gs::DELAY).collect();
            assert_eq!(late.len(), 1, "gate {}: a frame limit in case the scene is dropped", g.id);
            let (from, _): (usize, i16) = src_of(&a, late[0], "Bool");
            assert!(a.el_name(from) == AND_PLAIN && multi_of(&a, from).contains(&(won.0, won.1 as u16)), "gate {}: the frame limit counts from the win that sets the flag", g.id);
            let guard: usize = named_one(&a, &p.guards[0]);
            let (made, mp): (usize, i16) = src_of(&a, guard, CREATE);
            assert_eq!((a.el_name(made), mp), (gs::LATCH, 1), "gate {}: the guard comes on the lock latch", g.id);
            assert_eq!(src_of(&a, guard, DELETE), (before, 1), "gate {}: and is gone once beaten", g.id);
            println!("CHEST gate {} {}: guard {} reads node {made} ({}); the chest reads node {present} ({}) of {:?}", g.id, g.map, p.guards[0], a.el_name(made), a.el_name(present), why.iter().map(|x| a.el_name(x.0)).collect::<Vec<&str>>());
        }
        let mut variants_seen: Vec<String> = Vec::new();
        for (map, here) in chest_maps_of(rf, gates) {
            for g in here.iter().filter(|g| g.map != map) {
                let alt: Byml = out_or_game(rf, outs, &map_file(map, "Static"));
                let module: String = names(g, &[g.new_kind.to_string()], &[Mode::Trigger], &[]).module;
                assert!(!module_refs(&alt, &module).is_empty(), "{map}: the story variant runs the gate of {}", g.map);
                variants_seen.push(format!("{map} runs gate {}", g.id));
            }
        }
        println!("CHEST story variants: {variants_seen:?}");
        variants_seen
    }

    #[test]
    fn feat_no_state_leaves_a_gated_chest_hidden_with_no_guard_to_beat() {
        let d: ed::Data = chest_data();
        let Some((mut rf, gates, r)) = chest_stage(&d, crate::enemy_souls::Mode::Off) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (outs, _): (Vec<Out>, Vec<Pt>) = r.unwrap();
        assert_eq!(check_no_hidden_lock(&mut rf, &gates, &outs), vec!["KakarikoVillage_Adult_Alternative runs gate 47".to_string()]);
    }

    #[test]
    fn feat_with_enemy_souls_a_gated_chest_is_won_only_with_its_guards_soul() {
        let d: ed::Data = chest_data();
        let Some((_, gates, r)) = chest_stage(&d, crate::enemy_souls::Mode::Enemies) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (outs, _): (Vec<Out>, Vec<Pt>) = r.unwrap();
        for g in &gates {
            let p: Plan = names(g, &[g.new_kind.to_string()], &[Mode::Trigger], &[]);
            let a: Ainb = Ainb::parse(&outs.iter().find(|o| o.path == p.graph).unwrap().z).unwrap();
            let flag: String = flag_of(g);
            let set: usize = a.find_els(saved_flags::LOGIC_SET).into_iter().find(|&i| a.in_str(i, saved_flags::LOGIC_NAME) == Some(flag.as_str())).unwrap();
            let (won, _): (usize, i16) = src_of(&a, set, saved_flags::DRIVE);
            let all: usize = multi_of(&a, won)[0].0;
            let souls: Vec<String> = multi_of(&a, all)
                .iter()
                .filter(|x| a.el_name(x.0) == AND_PLAIN)
                .flat_map(|x| multi_of(&a, x.0))
                .filter_map(|x| a.in_str(x.0, "GameDataNameBool").map(str::to_string))
                .collect();
            println!("CHEST gate {}: won needs {souls:?}", g.id);
            assert!(souls.len() == 1 && souls[0].starts_with(FP), "gate {}: the win waits for the guard's soul", g.id);
        }
    }

    #[test]
    fn feat_the_build_refuses_a_chest_gate_the_game_files_refuse_and_names_why() {
        let mut d: ed::Data = chest_data();
        d.placements.iter_mut().find(|p| p.id == "extra/gate/45/0").unwrap().room = Some(3);
        let Some((_, _, r)) = chest_stage(&d, crate::enemy_souls::Mode::Off) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let e: String = r.err().map(|e| e.to_string()).unwrap_or_default();
        println!("CHEST refused: {e}");
        assert!(e.contains("extra/gate_45") && e.contains("other_room"), "{e}");
    }

    struct Every {
        names: Vec<String>,
        seen: Map<u64, Vec<String>>,
        gates: String,
        places: String,
    }

    fn room_num(a: &Node) -> Option<i64> {
        match a.get("Dynamic")?.get(gl::ROOM)? {
            Node::I32(x) => Some(i64::from(*x)),
            Node::U32(x) => Some(i64::from(*x)),
            Node::I64(x) => Some(*x),
            _ => None,
        }
    }

    fn chest_at(rf: &mut Romfs, map: &str, h: u64) -> ([f32; 3], f32, Option<i64>) {
        for k in ["Static", "Dynamic"] {
            let y: Byml = rf.read_byml(&map_file(map, k)).unwrap();
            if let Some(a) = actors(&y).iter().find(|a| hash_of(a) == Some(h)) {
                return (vec3(a, "Translate").unwrap(), gs::facing(vec3(a, "Rotate").unwrap_or([0.0; 3])).unwrap(), room_num(a));
            }
        }
        panic!("{map}: no chest {h:016x}");
    }

    fn every_chest() -> Option<&'static Every> {
        static E: Once<Option<Every>> = Once::new();
        E.get_or_init(|| {
            let mut rf: Romfs = Romfs::open(&dump()?).unwrap();
            let cat: crate::catalog::Catalog = crate::catalog::Catalog::parse(crate::slice::data::CATALOG_JSON).unwrap();
            let f: gl::Facts = gl::Facts::read(&mut rf, &cat).unwrap();
            let alts: Vec<&str> = crate::sot_swap::AREAS.iter().filter_map(|a| a.alt.map(|x| x.1)).collect();
            let (mut names, mut seen, mut gates, mut places): (Vec<String>, Map<u64, Vec<String>>, Vec<String>, Vec<String>) = (Vec::new(), Map::new(), Vec::new(), Vec::new());
            let mut n: u32 = 100;
            let live: &ed::Data = ed::data().unwrap();
            let taken = |n: &str| -> bool { live.gates.values().any(|g| g.opens.as_ref().is_some_and(|o| o.locations.iter().any(|x| x == n))) };
            for l in cat.of_kind("chest").filter(|l| gl::chest_why(&f, l).is_none() && !taken(&l.name)) {
                let h: u64 = l.refs[0].hash;
                let mut found: Vec<String> = f.at[&h].iter().map(|s| s.map.clone()).collect();
                found.sort();
                found.dedup();
                seen.insert(h, found);
                names.push(l.name.clone());
                let mut maps: Vec<String> = l.refs[0].files.iter().map(|p| p.rsplit('/').next().unwrap().split('.').next().unwrap().trim_end_matches("_Dynamic").trim_end_matches("_Static").to_string()).filter(|m| !alts.contains(&m.as_str())).collect();
                maps.sort();
                maps.dedup();
                for m in &maps {
                    let (at, yaw, room): ([f32; 3], f32, Option<i64>) = chest_at(&mut rf, m, h);
                    let (s, c): (f32, f32) = yaw.sin_cos();
                    let guard: [f32; 3] = [at[0] + 3.0 * s, at[1], at[2] + 3.0 * c];
                    let zone: [f32; 3] = [at[0] + 1.5 * s, at[1] - 1.0, at[2] + 1.5 * c];
                    let age: &str = match gl::map_age(m) {
                        ed::Age::Child => "child",
                        ed::Age::Adult => "adult",
                        ed::Age::Both => "both",
                    };
                    let kind: &str = if n % 2 == 0 { SKELETON_GUARD } else { ZORA_GUARD };
                    let r: String = room.map_or("null".to_string(), |x| x.to_string());
                    let dir: &str = folder(m);
                    gates.push(format!(
                        r#""extra/gate_{n}": {{ "source": "extra", "setting": "enemy_gates", "map": "{dir}", "room": {r}, "module": null, "timed": false, "opens": {{ "locations": [{name:?}], "exits": [], "entries": [] }}, "watches": [{{ "placement": "extra/gate/{n}/0", "reads": ["Dead", "Logic_Alive"], "counted": true }}], "targets": [{{ "kind": "chest", "name": {name:?}, "map": "{m}", "hash": "{h:016x}" }}], "locks": [], "can_have": {{ "enemies": {{ "guard_kind": "{kind}", "more_kind": null, "zone": {{ "center": [{:.3}, {:.3}, {:.3}], "half": [3.5, 3.5], "height": 8.0, "yaw": 0.0 }} }} }}, "can_be_swapped": true, "cannot_be_swapped_reason": null, "challenge": null, "special": null, "can_be_used": true, "cannot_be_used_reason": null }}"#,
                        zone[0], zone[1], zone[2], name = l.name
                    ));
                    places.push(format!(
                        r#"{{ "id": "extra/gate/{n}/0", "hash": null, "source": "extra", "setting": "enemy_gates", "shuffle": true, "map": "{dir}", "room": {r}, "age": "{age}", "kind": "{kind}", "scale": null, "scope": "enemy", "pos": [{:.3}, {:.3}, {:.3}], "rot_y": 0.0, "spot": null, "drop": {{ "location": null }}, "can_be_swapped": true, "cannot_be_swapped_reason": null, "always": true, "origin": "hand", "gate": "extra/gate_{n}", "soul_exempt": false }}"#,
                        guard[0], guard[1], guard[2]
                    ));
                    n += 1;
                }
            }
            Some(Every { names, seen, gates: format!("{{{}}}", gates.join(",")), places: format!("[{}]", places.join(",")) })
        })
        .as_ref()
    }

    fn every_data() -> Option<(&'static Every, ed::Data)> {
        let e: &Every = every_chest()?;
        Some((e, ed::Data::parse(ed::KINDS, &e.places, &e.gates).unwrap()))
    }

    fn with_live_gates(e: &Every) -> ed::Data {
        let (mut g, mut p): (crate::json::Json, crate::json::Json) = (crate::json::parse(ed::GATES).unwrap(), crate::json::parse(ed::PLACEMENTS).unwrap());
        let (crate::json::Json::Obj(go), crate::json::Json::Obj(mine)) = (&mut g, crate::json::parse(&e.gates).unwrap()) else { panic!("gates are objects") };
        go.extend(mine);
        let (crate::json::Json::Arr(pa), crate::json::Json::Arr(mine)) = (&mut p, crate::json::parse(&e.places).unwrap()) else { panic!("placements are arrays") };
        pa.extend(mine);
        ed::Data::parse(ed::KINDS, &p.to_string(), &g.to_string()).unwrap()
    }

    #[test]
    fn feat_all_51_untaken_chests_take_their_gates_together_in_one_build_each_one_hidden_chest_with_a_guard_to_beat() {
        let Some((e, d)) = every_data() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        assert_eq!(e.names.len(), 52);
        let gates: Vec<Gate> = build(&d).unwrap();
        assert_eq!(gates.len(), 71);
        let mut rf: Romfs = Romfs::open(&dump().unwrap()).unwrap();
        let t: std::time::Instant = std::time::Instant::now();
        let (outs, puts): (Vec<Out>, Vec<Pt>) = stage_in(&mut rf, &none, &d, &gates, &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        println!("CHEST staged {} records of {} chests in {:?}", gates.len(), e.names.len(), t.elapsed());
        let shared: Vec<(&str, usize)> = chest_maps_of(&mut rf, &gates).iter().filter(|(_, h)| h.len() > 1).map(|(m, h)| (*m, h.len())).collect();
        println!("CHEST maps with more than one gated chest: {shared:?}");
        assert!(!shared.is_empty());
        check_hidden_chests(&mut rf, &gates, &outs, &puts, &[]);
        assert_eq!(check_no_hidden_lock(&mut rf, &gates, &outs).len(), 1, "the Kakariko grotto chest in the adult story variant");
    }

    #[test]
    fn feat_each_of_the_51_untaken_chests_is_gated_in_exactly_the_maps_whose_files_hold_its_id() {
        let Some((e, d)) = every_data() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let gates: Vec<Gate> = build(&d).unwrap();
        let mut wrong: Vec<String> = Vec::new();
        for (h, found) in &e.seen {
            let mut got: Vec<String> = gates.iter().filter(|g| g.target.chest() == Some(*h)).flat_map(|g| chest_maps(&g.map)).map(str::to_string).collect();
            got.sort();
            got.dedup();
            if &got != found {
                wrong.push(format!("{h:016x}: gated in {got:?}, stands in {found:?}"));
            }
        }
        println!("CHEST {} chests, {} records", e.seen.len(), gates.len());
        assert_eq!(e.seen.len(), 52);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn feat_a_wall_gate_and_chest_gates_on_one_map_build_together_and_the_wall_gate_is_unchanged() {
        let Some(e) = every_chest() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let d: ed::Data = with_live_gates(e);
        let all_g: Vec<Gate> = build(&d).unwrap();
        let river = |g: &&Gate| folder(&g.map) == "ZoraRiver";
        let walls: Vec<Gate> = all_g.iter().filter(river).filter(|g| g.target.chest().is_none()).cloned().collect();
        let both: Vec<Gate> = all_g.iter().filter(river).cloned().collect();
        let chest_maps_here: Vec<&str> = both.iter().filter(|g| g.target.chest().is_some()).map(|g| g.map.as_str()).collect();
        println!("CHEST ZoraRiver wall gates {:?}, chest gates on {chest_maps_here:?}", walls.iter().map(|g| (g.id, g.map.as_str())).collect::<Vec<(u8, &str)>>());
        assert!(walls.iter().any(|g| chest_maps_here.contains(&g.map.as_str())), "a wall gate on a map with a chest gate");
        let mut rf: Romfs = Romfs::open(&dump().unwrap()).unwrap();
        let (base, _): (Vec<Out>, Vec<Pt>) = stage_in(&mut rf, &none, &d, &walls, &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        let (outs, puts): (Vec<Out>, Vec<Pt>) = stage_in(&mut rf, &none, &d, &both, &Map::new(), crate::enemy_souls::Mode::Off).unwrap();
        for b in base.iter().filter(|o| o.path.starts_with("Logic/")) {
            assert_eq!(outs.iter().find(|o| o.path == b.path).map(|o| &o.z), Some(&b.z), "{}: the wall gate's graph is unchanged", b.path);
        }
        check_hidden_chests(&mut rf, &both, &outs, &puts, &base);
        check_no_hidden_lock(&mut rf, &both, &outs);
    }

    #[test]
    fn feat_a_story_variant_whose_scenes_differ_from_its_maps_is_refused() {
        let d: ed::Data = chest_data();
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let gates: Vec<Gate> = build(&d).unwrap();
        let g: &Gate = gates.iter().find(|g| g.id == 47).unwrap();
        let (mut maps, mut puts): (Vec<Loaded>, Vec<Pt>) = (Vec::new(), Vec::new());
        let cs: Vec<Chest> = stage_chest(&mut rf, &none, None, g, g.target.chest().unwrap(), &Map::new(), crate::enemy_souls::Mode::Off, &mut maps, &mut puts).unwrap();
        assert_eq!(maps.iter().map(|m| m.map.as_str()).collect::<Vec<&str>>(), vec!["KakarikoVillage_Adult", "KakarikoVillage_Adult_Alternative"]);
        assert_eq!(cs.len(), 2);
        assert_eq!(differs(&cs[0], &cs[1]), None);
        let copy = |c: &Chest| -> Chest { Chest { plan: c.plan.clone(), flag: c.flag.clone(), lock: c.lock.clone(), scene: c.scene.clone(), hash: c.hash } };
        let mut b: Chest = copy(&cs[1]);
        b.lock.request.push('x');
        assert_eq!(differs(&cs[0], &b), Some("lock scene"));
        let mut b: Chest = copy(&cs[1]);
        b.lock.anchors.pop();
        assert_eq!(differs(&cs[0], &b), Some("lock scene"));
        let mut b: Chest = copy(&cs[1]);
        b.scene.anchors.push("other".to_string());
        assert_eq!(differs(&cs[0], &b), Some("chest scene"));
        let mut b: Chest = copy(&cs[1]);
        b.scene.chest = None;
        assert_eq!(differs(&cs[0], &b), Some("chest scene"));
        let mut b: Chest = copy(&cs[1]);
        b.plan.area.push('x');
        assert_eq!(differs(&cs[0], &b), Some("plan"));
    }

    fn reached_without_dungeon_doors() -> (crate::world::World, Vec<bool>) {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut w: crate::world::World = crate::slice::logic::world(&d).unwrap();
        let x: crate::entr::logic::Wires = crate::entr::logic::wires(&w).unwrap();
        for i in &x.entry {
            w.exits[*i].to = w.exits[*i].from;
        }
        let got: Vec<bool> = {
            let mut s: crate::search::Search = crate::search::Search::new(&w);
            for i in (0..w.items.len()).filter(|i| !w.items.event[*i] || w.items.names[*i].ends_with(" Cleared")) {
                s.add(i, 9);
            }
            s.settle(&crate::world::Placement::new(w.locs.len()), true);
            (0..w.locs.len()).map(|l| s.loc_access(l)).collect()
        };
        (w, got)
    }

    #[test]
    fn feat_with_dungeon_entrances_shuffled_a_chest_gate_is_left_out_exactly_when_its_chest_is_reached_only_through_a_dungeon_door() {
        let Some((e, d)) = every_data() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let gates: Vec<Gate> = build(&d).unwrap();
        let (w, got): (crate::world::World, Vec<bool>) = reached_without_dungeon_doors();
        let (mut inside, mut behind, mut left): (Vec<&str>, Vec<&str>, Vec<&str>) = (Vec::new(), Vec::new(), Vec::new());
        for n in e.names.iter().map(String::as_str) {
            let l: usize = w.locs.iter().position(|l| l.name == n).unwrap_or_else(|| panic!("{n} is not in the logic"));
            if gates.iter().filter(|g| g.name == n).any(|g| !active(g, false, false, Shuffle::Dungeons)) {
                left.push(n);
            }
            if !got[l] {
                match gates.iter().filter(|g| g.name == n).all(|g| gl::map_age(&g.map) == ed::Age::Both) {
                    true => inside.push(n),
                    false => behind.push(n),
                }
            }
        }
        println!("CHEST without dungeon doors: {} in a dungeon {inside:?}, {} behind one {behind:?}; left out {}", inside.len(), behind.len(), left.len());
        assert!(behind.is_empty(), "chests reached only through a dungeon door: {behind:?}");
        let mut want: Vec<&str> = inside.iter().chain(behind.iter()).copied().collect();
        want.sort();
        left.sort();
        assert_eq!(left, want);
    }

    #[test]
    fn feat_the_build_note_says_a_chest_gate_left_out_is_in_or_behind_a_dungeon_and_wall_gates_keep_their_words() {
        let Some(e) = every_chest() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let gates: Vec<Gate> = build(&with_live_gates(e)).unwrap();
        let walls: Vec<Gate> = gates.iter().filter(|g| g.target.chest().is_none()).cloned().collect();
        assert_eq!(note_of(&walls, Shuffle::Dungeons), shuffle_note(Shuffle::Dungeons));
        let n: String = note_of(&gates, Shuffle::Dungeons).unwrap();
        println!("CHEST note: {n}");
        let wall_part: String = shuffle_note(Shuffle::Dungeons).unwrap();
        assert!(n.starts_with(&wall_part), "{n}");
        let (_, chests): (&str, &str) = n.split_once(" These chest gates are left out, as their chest is in or behind a dungeon: ").unwrap();
        for g in gates.iter().filter(|g| g.target.chest().is_some()) {
            let named: bool = chests.contains(&format!("(gate {})", g.id));
            assert_eq!(named, !active(g, false, false, Shuffle::Dungeons), "gate {}", g.id);
        }
        assert!(note_of(&gates, Shuffle::Wide).unwrap().contains(&format!("(gate {})", gates.iter().find(|g| g.target.chest().is_some()).unwrap().id)));
        assert!(note_of(&gates, Shuffle::Off).is_none());
    }
}
