use std::path::Path as P;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::scene::{delay, one_input, one_shot_requester, AND, EVENT_BOOL, OR};
pub use crate::ainb::scene::{quiet, DELAY, LATCH};
use crate::ainb::Ainb;
use crate::bfevfl::{idx, Bf, Entry, Event, Flow, Kind as Ev, Val};
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, euler};
use crate::difficulty::gates::id_for;
use crate::error::{Error as E, Res};
use crate::gerudo_card::{bool_node, multi_node};
use crate::placement::hash_of;
use crate::pot_slice::twin::logic::{ACTOR, BOOL, CREATE, DEAD, INVERT, NAME, STR};
use crate::pot_slice::twin::place::ROOM;
use crate::progressive::{add_rows, ANALYZED_TABLE, SETTING_TABLE};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const SEED: &str = "ootrr enemy drop scene";
pub const EVENT: &str = "FocusOnGimmick_Basic";
pub const EVENT_SMALL: &str = "FocusOnGimmick_Basic_Small";
pub const FLOW_PATH: &str = "Event/EventFlow/FocusOnGimmick.bfevfl.zs";
pub const FLOW_NAME: &str = "FocusOnGimmick";
pub const ENTRY_BASE: &str = "Basic";
pub const ENTRY_SMALL: &str = "Basic_Small";
pub const RIDDLE_SMALL: i32 = 1;
const SMALL_SUB: &str = "OOTRRBasicSmall";
const SMALL_SFX: &str = "OOTRRReadRiddleSmall";
const SOUND_ACTOR: &str = "SoundSystemActor";
const RIDDLE_ACT: &str = "EventTriggerSoundReadRiddle";
const RIDDLE_KEY: &str = "BgmReadRiddleType";
pub const REQUEST: &str = "EventRequestActor";
pub const REQUEST_KEY: &str = "RequestEventName";
pub const ANCHOR: &str = "DestinationAnchor";
pub const FALLBACK_FRAMES: f32 = 180.0;
pub const ALIVE_FRAMES: f32 = 15.0;
pub const CLOSE_SPOT_M: f64 = 1.5;
pub const STATIONARY: [&str; 8] = [
    "Enemy_Dekubaba",
    "Enemy_Dekubaba_Withered",
    "Enemy_Beamos",
    "Enemy_Freezard",
    "Enemy_Freezard_Fixed",
    "Enemy_Scrub_Mad",
    "Enemy_LikeLike",
    "Enemy_DeadHand",
];

pub fn needs_cutscene(kind: &str, pos: [f64; 3], spot: [f64; 3]) -> bool {
    if !STATIONARY.contains(&kind) {
        return true;
    }
    let dx: f64 = pos[0] - spot[0];
    let dy: f64 = pos[1] - spot[1];
    let dz: f64 = pos[2] - spot[2];
    (dx * dx + dy * dy + dz * dz).sqrt() > CLOSE_SPOT_M
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reveal {
    pub request: String,
    pub anchor: String,
}

pub fn req_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ crate::enemy_insanity::give::SALT ^ 2)
}

pub fn anchor_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ crate::enemy_insanity::give::SALT ^ 3)
}

fn reference(src: u64, dst: u64) -> Node {
    let mut l: Node = Node::Map(Vec::new());
    l.set("Dst", Node::U64(dst));
    l.set("Gyaml", Node::Str("Reference".to_string()));
    l.set("Name", Node::Str("Reference".to_string()));
    l.set("Src", Node::U64(src));
    l
}

pub fn event_for(junk: bool) -> &'static str {
    if junk { EVENT_SMALL } else { EVENT }
}

pub fn actors(h: u64, pick: u64, at: [f32; 3], room: Option<Node>, event: &str) -> (Node, Node, u64, u64) {
    let rh: u64 = req_hash(h);
    let ah: u64 = anchor_hash(h);
    let mut req: Node = actor(REQUEST, rh, at, euler(0.0, 0.0));
    let mut dy: Vec<(String, Node)> = vec![(REQUEST_KEY.to_string(), Node::Str(event.to_string()))];
    if let Some(r) = room.clone() {
        dy.push((ROOM.to_string(), r));
    }
    req.set("Dynamic", Node::Map(dy));
    req.set("Links", Node::Arr(vec![reference(rh, ah), reference(rh, pick)]));
    let mut anc: Node = actor(ANCHOR, ah, at, euler(0.0, 0.0));
    anc.set("Name", Node::Str(String::new()));
    if let Some(r) = room {
        anc.set("Dynamic", Node::Map(vec![(ROOM.to_string(), r)]));
    }
    (req, anc, rh, ah)
}

pub fn patch_flow(raw: &[u8]) -> Res<Vec<u8>> {
    let mut bf: Bf = Bf::parse(raw)?;
    let f: &mut Flow = bf.flows.iter_mut().find(|x| x.name == FLOW_NAME).ok_or_else(|| E::Msg(format!("enemy items: {FLOW_PATH} has no flow named {FLOW_NAME}")))?;
    if f.entries.iter().any(|e| e.name == ENTRY_SMALL) {
        return Err(E::Msg(format!("enemy items: {FLOW_NAME} already has entry {ENTRY_SMALL}")));
    }
    let main: u16 = f.entries.iter().find(|e| e.name == ENTRY_BASE).map(|e| e.main).ok_or_else(|| E::Msg(format!("enemy items: {FLOW_NAME} has no entry {ENTRY_BASE}")))?;
    let base_ev: Event = f.events.get(usize::from(main)).cloned().ok_or_else(|| E::Msg(format!("enemy items: {FLOW_NAME} entry {ENTRY_BASE} main {main} is out of range")))?;
    let riddle_idx: u16 = match &base_ev.kind {
        Ev::Sub { next, .. } => *next,
        _ => return Err(E::Msg(format!("enemy items: {FLOW_NAME}:{ENTRY_BASE} main event is not a sub-flow call"))),
    };
    let mut riddle_ev: Event = f.events.get(usize::from(riddle_idx)).cloned().ok_or_else(|| E::Msg(format!("enemy items: {FLOW_NAME} riddle event {riddle_idx} is out of range")))?;
    match &mut riddle_ev.kind {
        Ev::Action { actor, act, params, .. } => {
            let is_riddle: bool = f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == SOUND_ACTOR && a.actions.get(usize::from(*act)).is_some_and(|x| x == RIDDLE_ACT));
            if !is_riddle {
                return Err(E::Msg(format!("enemy items: {FLOW_NAME}:{ENTRY_BASE} does not call {SOUND_ACTOR}.{RIDDLE_ACT}")));
            }
            let c: &mut crate::bfevfl::Cont = params.as_mut().ok_or_else(|| E::Msg(format!("enemy items: {RIDDLE_ACT} has no params")))?;
            let Some((_, v)) = c.items.iter_mut().find(|(k, _)| k == RIDDLE_KEY) else {
                return Err(E::Msg(format!("enemy items: {RIDDLE_ACT} has no {RIDDLE_KEY} param")));
            };
            *v = Val::Int(RIDDLE_SMALL);
        }
        _ => return Err(E::Msg(format!("enemy items: {FLOW_NAME} event {riddle_idx} is not an action"))),
    }
    riddle_ev.name = SMALL_SFX.to_string();
    let new_riddle: u16 = idx(f.events.len())?;
    f.events.push(riddle_ev);
    let mut small_sub: Event = base_ev;
    small_sub.name = SMALL_SUB.to_string();
    if let Ev::Sub { next, .. } = &mut small_sub.kind {
        *next = new_riddle;
    }
    let new_sub: u16 = idx(f.events.len())?;
    f.events.push(small_sub);
    f.entries.push(Entry { name: ENTRY_SMALL.to_string(), main: new_sub, pad: 0, subs: vec![new_sub], vars: Vec::new() });
    if let Some(m) = crate::dungeon_credit::sound(f).first() {
        return Err(E::Msg(format!("enemy items: {FLOW_NAME} is broken after adding {ENTRY_SMALL}, {m}")));
    }
    bf.write_checked()
}

pub fn stage_small(rf: &mut Romfs, work: &P, more: &mut Vec<Out>) -> Res<()> {
    crate::triforce::late(rf, work, more, FLOW_PATH, patch_flow)?;
    for (table, entry) in [(SETTING_TABLE, Some(ENTRY_SMALL.to_string())), (ANALYZED_TABLE, None)] {
        crate::triforce::late(rf, work, more, table, |raw: &[u8]| {
            let mut y: Byml = Byml::parse(raw)?;
            add_rows(&mut y, EVENT, &[(EVENT_SMALL.to_string(), entry.clone())])?;
            y.write()
        })?;
    }
    Ok(())
}

pub fn ids(stat: &str, h: u64, taken: &mut Vec<String>, refs: &mut Vec<(String, u64)>) -> Reveal {
    let req: String = id_for(REQUEST, &format!("{SEED} {stat} {h} req"), taken);
    taken.push(req.clone());
    let anc: String = id_for(ANCHOR, &format!("{SEED} {stat} {h} anc"), taken);
    taken.push(anc.clone());
    refs.push((req.clone(), req_hash(h)));
    refs.push((anc.clone(), anchor_hash(h)));
    Reveal { request: req, anchor: anc }
}

pub fn check_free(y: &Byml, raw: &[u8], h: u64, stat: &str, id: &str) -> Res<()> {
    let list: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]);
    for n in [req_hash(h), anchor_hash(h)] {
        if raw.windows(8).any(|w| w == n.to_le_bytes()) || list.iter().any(|a| hash_of(a) == Some(n)) {
            return Err(E::Msg(format!("enemy items: the scene hash {n:016x} made for {id} is already used in {stat}")));
        }
    }
    Ok(())
}

fn bytes(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn anchor_node(a: &mut Ainb, id: &str) -> Res<usize> {
    let n: Vec<u8> = bytes(a.pool.add(id));
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(ACTOR, &seed)
        .prop(STR, NAME, n)
        .idle(BOOL, CREATE, bytes(1))
        .idle(BOOL, "Logic_Delete", bytes(0))
        .idle(BOOL, "RespawnTrigger", bytes(0))
        .spare(BOOL, DEAD)
        .spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn wire(a: &mut Ainb, r: &Reveal, enemy: (usize, i16), flag: &str, quiet_node: usize) -> Res<(usize, i16)> {
    anchor_node(a, &r.anchor)?;
    let done: usize = bool_node(a, flag, &format!("{SEED} {} done", r.request))?;
    let not_done: usize = one_input(a, OR, &format!("{SEED} {} not_done", r.request), done, 0)?;
    let inv_seed: String = format!("{SEED} {} not_dead", r.request);
    let mut inv_spec: Spec = Spec::node(INVERT, &inv_seed).linked(BOOL, "Bool", enemy.0, enemy.1).out(BOOL, "Bool");
    inv_spec.role = QUERY;
    let not_dead: usize = a.add_node(&inv_spec)?;
    let alive_ready: usize = delay(a, &format!("{SEED} {} alive_delay", r.request), not_dead, 0, ALIVE_FRAMES)?;
    let was_alive: usize = one_input(a, LATCH, &format!("{SEED} {} was_alive", r.request), alive_ready, 0)?;
    let trig: usize = multi_node(
        a,
        AND,
        &format!("{SEED} {} trig", r.request),
        &[(enemy.0, enemy.1 as u16), (was_alive, 1), (not_done, 0), (quiet_node, 0)],
    )?;
    let already_dead: usize = multi_node(a, AND, &format!("{SEED} {} already_dead", r.request), &[(enemy.0, enemy.1 as u16), (was_alive, 0)])?;
    let d: usize = delay(a, &format!("{SEED} {} delay", r.request), enemy.0, enemy.1, FALLBACK_FRAMES)?;
    let q_now: usize = multi_node(a, AND, &format!("{SEED} {} qnow", r.request), &[(enemy.0, enemy.1 as u16), (quiet_node, 1)])?;
    let req: usize = one_shot_requester(a, &r.request, &format!("{SEED} {}", r.request), (trig, 1), &[(done, 0), (d, 0), (q_now, 1), (already_dead, 1)], true)?;
    let either: usize = multi_node(a, OR, &format!("{SEED} {} either", r.request), &[(req, EVENT_BOOL as u16), (d, 0), (q_now, 1), (already_dead, 1)])?;
    let latch: usize = one_input(a, LATCH, &format!("{SEED} {} latch", r.request), either, 1)?;
    Ok((latch, 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::ainb::scene::{check_one_shot_requester, REQUEST_NODE};
    use crate::pot_slice::twin::logic::GRAPH;
    use crate::romfs::Romfs;

    #[test]
    fn stationary_enemies_on_close_spots_skip_cutscene_and_mobile_or_far_play_it() {
        assert!(!needs_cutscene("Enemy_Dekubaba", [8.0, 100.0, -2.7], [8.0, 100.0, -2.7]));
        assert!(!needs_cutscene("Enemy_Beamos", [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        assert!(needs_cutscene("Enemy_Dekubaba", [0.0, 0.0, 0.0], [2.5, 0.0, 0.0]));
        assert!(needs_cutscene("Enemy_Keese", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]));
        assert!(needs_cutscene("Enemy_Lizalfos", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]));
        assert!(needs_cutscene("Enemy_Skullwalltula", [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]));
    }

    #[test]
    fn reveal_scene_wires_cleanly_and_passes_audit() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let q: usize = quiet(&mut a, "test").unwrap();
        let enemy: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "test enemy").unwrap();
        let r: Reveal = Reveal { request: "EventRequestActor_0001".to_string(), anchor: "DestinationAnchor_0001".to_string() };
        let (latch, plug): (usize, i16) = wire(&mut a, &r, (enemy, 0), "RandoEnm.0000000000000001", q).unwrap();
        assert_eq!(a.el_name(latch), LATCH);
        assert_eq!(plug, 1);
        let bad: Vec<String> = audit(&a);
        assert!(bad.is_empty(), "{bad:?}");
        let bytes: Vec<u8> = a.write().unwrap();
        let back: Ainb = Ainb::parse(&bytes).unwrap();
        assert!(audit(&back).is_empty());
    }

    #[test]
    fn bug_reveal_trigger_latches_and_deletes_requester_so_cutscene_cannot_replay() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let q: usize = quiet(&mut a, "test").unwrap();
        let enemy: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "test enemy").unwrap();
        let r: Reveal = Reveal { request: "EventRequestActor_0001".to_string(), anchor: "DestinationAnchor_0001".to_string() };
        wire(&mut a, &r, (enemy, 0), "RandoEnm.0000000000000001", q).unwrap();
        let req: usize = a.find_els(REQUEST_NODE)[0];
        assert!(check_one_shot_requester(&a, req).is_empty());
        let del: crate::ainb::Input = a.find_in(req, BOOL, "Logic_Delete").and_then(|g| a.input(BOOL, g)).unwrap();
        let del_node: usize = del.src as usize;
        let dm: crate::ainb::Input = a.find_in(del_node, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)).unwrap();
        let start: usize = (-100 - i32::from(dm.src)) as usize;
        let mut srcs: Vec<(String, i16)> = Vec::new();
        for k in 0..dm.plug as usize {
            let o: usize = (start + k) * 8;
            let node: usize = u16::from_le_bytes([a.multi[o], a.multi[o + 1]]) as usize;
            let plug: i16 = i16::from_le_bytes([a.multi[o + 2], a.multi[o + 3]]);
            srcs.push((a.el_name(node).to_string(), plug));
        }
        assert!(srcs.contains(&("HoldGameDataGetBoolSimple".to_string(), 0)), "{srcs:?}");
        assert!(srcs.contains(&(DELAY.to_string(), 0)), "{srcs:?}");
        assert!(srcs.contains(&(AND.to_string(), 1)), "{srcs:?}");
    }

    #[test]
    fn feat_small_reveal_flow_adds_basic_small_with_small_riddle_and_refuses_double_patch() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(FLOW_PATH).unwrap();
        let patched: Vec<u8> = patch_flow(&raw).unwrap();
        assert!(patch_flow(&patched).is_err(), "a second patch must be refused");
        let bf: Bf = Bf::parse(&patched).unwrap();
        let f: &Flow = bf.flows.iter().find(|x| x.name == FLOW_NAME).unwrap();
        assert!(crate::dungeon_credit::sound(f).is_empty());
        let base_entry: &Entry = f.entries.iter().find(|e| e.name == ENTRY_BASE).unwrap();
        let small_entry: &Entry = f.entries.iter().find(|e| e.name == ENTRY_SMALL).unwrap();
        assert_eq!(small_entry.subs, vec![small_entry.main]);
        let riddle_type = |entry: &Entry| -> Option<i32> {
            let Ev::Sub { next, .. } = f.events[usize::from(entry.main)].kind else { return None };
            let Ev::Action { params: Some(c), .. } = &f.events[usize::from(next)].kind else { return None };
            c.items.iter().find(|(k, _)| k == RIDDLE_KEY).and_then(|(_, v)| match v { Val::Int(n) => Some(*n), _ => None })
        };
        assert_eq!(riddle_type(base_entry), Some(0));
        assert_eq!(riddle_type(small_entry), Some(RIDDLE_SMALL));
    }

    #[test]
    fn feat_stage_small_registers_event_setting_and_analyzed_rows() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_stage_small_empty_{}", std::process::id()));
        let mut more: Vec<Out> = Vec::new();
        stage_small(&mut rf, &work, &mut more).unwrap();
        assert_eq!(more.len(), 3);
        let setting: &Out = more.iter().find(|o| o.path == SETTING_TABLE).unwrap();
        let sy: Byml = Byml::parse(&rf.zs.decompress(&setting.z).unwrap()).unwrap();
        let srow: &Node = sy.root.as_arr().unwrap().iter().find(|r| r.get("__RowId").and_then(Node::as_str) == Some(EVENT_SMALL)).unwrap();
        assert_eq!(srow.get("EntryPointName").and_then(Node::as_str), Some(ENTRY_SMALL));
        let analyzed: &Out = more.iter().find(|o| o.path == ANALYZED_TABLE).unwrap();
        let ay: Byml = Byml::parse(&rf.zs.decompress(&analyzed.z).unwrap()).unwrap();
        assert!(ay.root.as_arr().unwrap().iter().any(|r| r.get("__RowId").and_then(Node::as_str) == Some(EVENT_SMALL)));
    }

    #[test]
    fn bug_already_dead_enemy_on_reload_skips_cutscene_and_spawns_pickup() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let q: usize = quiet(&mut a, "test").unwrap();
        let enemy: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "test enemy").unwrap();
        let r: Reveal = Reveal { request: "EventRequestActor_0001".to_string(), anchor: "DestinationAnchor_0001".to_string() };
        let (latch, _): (usize, i16) = wire(&mut a, &r, (enemy, 0), "RandoEnm.0000000000000001", q).unwrap();
        assert!(audit(&a).is_empty());
        let req: usize = a.find_els(REQUEST_NODE)[0];
        let trig_latch: usize = a.find_in(req, BOOL, "EventRequestTrigger").and_then(|g| a.input(BOOL, g)).unwrap().src as usize;
        let trig: usize = a.find_in(trig_latch, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)).unwrap().src as usize;
        let tm: crate::ainb::Input = a.find_in(trig, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)).unwrap();
        let tstart: usize = (-100 - i32::from(tm.src)) as usize;
        let mut tsrcs: Vec<(String, i16)> = Vec::new();
        for k in 0..tm.plug as usize {
            let o: usize = (tstart + k) * 8;
            let node: usize = u16::from_le_bytes([a.multi[o], a.multi[o + 1]]) as usize;
            let plug: i16 = i16::from_le_bytes([a.multi[o + 2], a.multi[o + 3]]);
            tsrcs.push((a.el_name(node).to_string(), plug));
        }
        assert!(tsrcs.contains(&(LATCH.to_string(), 1)), "{tsrcs:?}");
        let either: usize = a.find_in(latch, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)).unwrap().src as usize;
        let em: crate::ainb::Input = a.find_in(either, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)).unwrap();
        assert_eq!(em.plug, 4);
        assert_eq!(a.find_els(INVERT).len(), 1);
    }

    #[test]
    fn bug_stage_small_preserves_already_staged_event_setting_and_analyzed_rows() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_stage_small_work_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        let sentinel: &str = "OOTRR_Compass_ForestTemple_Small";
        for (table, entry) in [(SETTING_TABLE, Some("Compass_ForestTemple".to_string())), (ANALYZED_TABLE, None)] {
            let mut y: Byml = rf.read_byml(table).unwrap();
            add_rows(&mut y, EVENT, &[(sentinel.to_string(), entry)]).unwrap();
            let raw: Vec<u8> = y.write().unwrap();
            let id: Option<u32> = crate::flow_locations::dict_id(&rf.read(table).unwrap());
            let z: Vec<u8> = crate::zs::compress_raw(&raw, id).unwrap();
            let dst: std::path::PathBuf = table.split('/').fold(work.clone(), |a, s| a.join(s));
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            std::fs::write(&dst, &z).unwrap();
        }
        let mut more: Vec<Out> = Vec::new();
        stage_small(&mut rf, &work, &mut more).unwrap();
        let _ = std::fs::remove_dir_all(&work);
        for table in [SETTING_TABLE, ANALYZED_TABLE] {
            let out: &Out = more.iter().find(|o| o.path == table).unwrap();
            let y: Byml = Byml::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
            let rows: &[Node] = y.root.as_arr().unwrap();
            assert!(rows.iter().any(|r| r.get("__RowId").and_then(Node::as_str) == Some(sentinel)), "{table} lost {sentinel}");
            assert!(rows.iter().any(|r| r.get("__RowId").and_then(Node::as_str) == Some(EVENT_SMALL)), "{table} lacks {EVENT_SMALL}");
        }
    }
}
