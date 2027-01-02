use std::collections::{BTreeMap as Map, BTreeSet as Set};

use crate::ainb::{audit, Ainb, Input};
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::vec3;
use crate::difficulty::enemy_bound::Row;
use crate::difficulty::enemy_seals::{exit_doors, find_banc, ExitDoor};
use crate::difficulty::extras::EXT;
use crate::difficulty::gates;
use crate::enemy_rando::data as ed;
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::error::{Error as E, Res};
use crate::gates as gs;
use crate::gerudo_card::{bool_node, multi_node};
use crate::open_world::guard::{flow_mut, query_slot, retarget};
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const AND_NODE: &str = "OperateAND";
pub const SEED: &str = "ootrr enemy shutters";
const BOOL: usize = 1;
const LOCKS: [&str; 2] = ["LockMinusZ", "LockPlusZ"];
const COUNTER_NODE: &str = "ActorLogicEnemyCounter";
const COUNTER_PREFIX: &str = "Obj_EnemyCounter_";
const COUNTER_RANGE: f32 = 2.0;
const STEP_NODE: &str = "TriggerChallengeSetStep";
const CARPENTER_FLOW: &str = "SageOfSpirit_RescueCarpenter";
pub const CARPENTER_FILE: &str = "Event/EventFlow/SageOfSpirit_RescueCarpenter.bfevfl.zs";
const ENTER_SAFETY: &str = "EventEnterGameSafetySection";
const QUERY_BOOL: &str = "EventQueryIsGameDataBool";
const CARPENTER_THIEVES: [&str; 4] = [
    "2e80b41e9ebe9343",
    "2cdf6faa5bb18cd9",
    "ffd23a4fb97172e3",
    "be8cc954382545d3",
];

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub gate: &'static str,
    pub module: &'static str,
    pub entry_inst: Option<&'static str>,
    pub lock: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
pub enum SafetyTarget {
    Step(&'static str),
    Inst(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct SafetyTrigger {
    pub gate: &'static str,
    pub module: &'static str,
    pub target: SafetyTarget,
    pub input: &'static str,
}

const fn entry(gate: &'static str, module: &'static str, entry_inst: Option<&'static str>) -> Entry {
    Entry { gate, module, entry_inst, lock: None }
}

const EXTRA_DOORS: &[Entry] = &[
    entry("BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c", "BottomOfTheWell_Level_Room_06_Prefab_def5", Some("DungeonSwitchShutterWithLockSet_3b94_d49e")),
    entry("InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_06_Prefab_336b", "Enemy_MiddleBoss_BigOcto_Prefab_076e", Some("DungeonSwitchShutterWithLockSet_3b94_47d3")),
    Entry { gate: "WaterTemple/WaterTemple_Level_Room_18_Prefab_944d", module: "WaterTemple_Level_Room_17_Prefab_8d7f", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_790a"), lock: Some("LockMinusZ") },
];

pub fn doors() -> Res<Vec<Entry>> {
    let mut out: Vec<Entry> = gs::all()?
        .iter()
        .flat_map(|(id, g)| {
            g.souls.iter().filter_map(move |s| match s {
                ed::Souls::Entry { module, instance } => Some(Entry { gate: id.as_str(), module: module.as_str(), entry_inst: instance.as_deref(), lock: None }),
                ed::Souls::Exit { .. } => None,
            })
        })
        .collect();
    for extra in EXTRA_DOORS {
        if !out.iter().any(|e| e.gate == extra.gate && e.module == extra.module) {
            out.push(*extra);
        }
    }
    Ok(out)
}

pub const SAFETY_TRIGGERS: &[SafetyTrigger] = &[
    SafetyTrigger { gate: "BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c", module: "BottomOfTheWell_Level_Room_06_Prefab_def5", target: SafetyTarget::Step("BeforeBossRoom"), input: "IsDrive" },
    SafetyTrigger { gate: "BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c", module: "BottomOfTheWell_Level_Room_06_Prefab_9f8c", target: SafetyTarget::Step("step04"), input: "IsDrive" },
    SafetyTrigger { gate: "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_06_Prefab_336b", module: "InsideJabuJabuBelly_Level_Room_06_Prefab_336b", target: SafetyTarget::Inst("EventRequestActor_c17c"), input: "EventRequestTrigger" },
    SafetyTrigger { gate: "WaterTemple/WaterTemple_Level_Room_22_Prefab_84cd", module: "WaterTemple_Level_Room_22_Prefab_84cd", target: SafetyTarget::Step("Step07_00"), input: "IsDrive" },
    SafetyTrigger { gate: "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_J_Prefab_0d87", module: "ShadowTemple_Level_Room_B3FB4F_J_Prefab_0d87", target: SafetyTarget::Step("BattleOnShip"), input: "IsDrive" },
];

pub fn souls_of(d: &ed::Data, rows: &[Row], gate: &str) -> Vec<String> {
    let Some(g) = d.gates.get(gate) else {
        return Vec::new();
    };
    let by_id: Map<&str, &Row> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut out: Set<String> = Set::new();
    for w in &g.watches {
        if let Some(r) = by_id.get(w.placement.as_str()) {
            out.extend(r.souls(d));
        }
    }
    out.into_iter().collect()
}

fn find_shutter(a: &Ainb, e: &Entry) -> Res<usize> {
    match e.entry_inst {
        Some(inst) => {
            let hits: Vec<usize> = (0..a.els.len())
                .filter(|&i| a.prop_str(i, "InstanceName") == Some(inst))
                .collect();
            if hits.len() != 1 {
                return Err(E::Msg(format!("enemy shutters: {} has {} elements named {inst}", e.module, hits.len())));
            }
            Ok(hits[0])
        }
        None => {
            let hits: Vec<usize> = (0..a.els.len())
                .filter(|&i| a.el_name(i).contains("SwitchShutter"))
                .collect();
            if hits.len() != 1 {
                return Err(E::Msg(format!("enemy shutters: {} has {} SwitchShutter elements", e.module, hits.len())));
            }
            Ok(hits[0])
        }
    }
}

fn gate_lock(a: &mut Ainb, el: usize, name: &str, soul: (usize, u16), seed: &str) -> Res<bool> {
    let Some(g) = a.find_in(el, BOOL, name) else {
        return Ok(false);
    };
    let inp: crate::ainb::Input = a.input(BOOL, g).ok_or(E::Format("enemy shutters: lock input out of range"))?;
    if inp.src >= 0 {
        let old: (usize, u16) = (inp.src as usize, u16::try_from(inp.plug).map_err(|_| E::Format("enemy shutters: negative lock plug"))?);
        let and_at: usize = multi_node(a, AND_NODE, seed, &[old, soul])?;
        a.force_bool(el, name, false)?;
        a.link_bool(el, name, and_at as i16, 1)?;
        return Ok(true);
    }
    let val: u32 = if inp.val.len() >= 4 {
        u32::from_le_bytes([inp.val[0], inp.val[1], inp.val[2], inp.val[3]])
    } else {
        0
    };
    if val != 0 {
        a.link_bool(el, name, soul.0 as i16, soul.1 as i16)?;
        return Ok(true);
    }
    Ok(false)
}

fn bool_sources(a: &Ainb, el: usize) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for g in a.input_ids(el, BOOL) {
        let Some(inp) = a.input(BOOL, g) else {
            continue;
        };
        if inp.src >= 0 {
            out.push(inp.src as usize);
        } else if inp.src <= -100 {
            let base: usize = (-100 - inp.src) as usize;
            let count: usize = inp.plug.max(0) as usize;
            for j in 0..count {
                let off: usize = (base + j) * 8;
                if off + 2 <= a.multi.len() {
                    let s: i16 = i16::from_le_bytes([a.multi[off], a.multi[off + 1]]);
                    if s >= 0 {
                        out.push(s as usize);
                    }
                }
            }
        }
    }
    out
}

fn reach_bool(a: &Ainb, start: usize) -> Set<usize> {
    let mut seen: Set<usize> = Set::new();
    let mut stack: Vec<usize> = vec![start];
    while let Some(cur) = stack.pop() {
        if seen.insert(cur) {
            stack.extend(bool_sources(a, cur));
        }
    }
    seen
}

fn exit_counter_inst(y: &Byml, door_hash: u64) -> Option<String> {
    let actors: &[Node] = y.root.get("Actors").and_then(Node::as_arr)?;
    let by_hash: Map<u64, &Node> = actors.iter().filter_map(|a| hash_of(a).map(|h| (h, a))).collect();
    let dpos: [f32; 3] = vec3(by_hash.get(&door_hash)?, "Translate")?;
    let groups: &[Node] = y.root.get("AiGroups").and_then(Node::as_arr)?;
    let mut best: Option<(f32, String)> = None;
    for g in groups {
        let Some(refs) = g.get("References").and_then(Node::as_arr) else {
            continue;
        };
        let has_door: bool = refs.iter().any(|r| matches!(r.get("Reference"), Some(Node::U64(h)) if *h == door_hash));
        if !has_door {
            continue;
        }
        for r in refs {
            let Some(Node::U64(h)) = r.get("Reference") else {
                continue;
            };
            let Some(a) = by_hash.get(h) else {
                continue;
            };
            if !a.get("Gyaml").and_then(Node::as_str).is_some_and(|s| s.starts_with(COUNTER_PREFIX)) {
                continue;
            }
            let Some(cpos) = vec3(a, "Translate") else {
                continue;
            };
            let dx: f32 = cpos[0] - dpos[0];
            let dy: f32 = cpos[1] - dpos[1];
            let dz: f32 = cpos[2] - dpos[2];
            let dist: f32 = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist < COUNTER_RANGE && best.as_ref().is_none_or(|(b, _)| dist < *b)
                && let Some(id) = r.get("Id").and_then(Node::as_str)
            {
                best = Some((dist, id.to_string()));
            }
        }
    }
    best.map(|(_, id)| id)
}

fn rewire_exit_counter(a: &mut Ainb, e: &Entry, entry_el: usize, counter_inst: &str) -> Res<bool> {
    let hits: Vec<usize> = (0..a.els.len())
        .filter(|&i| a.el_name(i) == COUNTER_NODE && a.prop_str(i, "InstanceName") == Some(counter_inst))
        .collect();
    if hits.len() != 1 {
        return Ok(false);
    }
    let ci: usize = hits[0];
    let Some(g) = a.find_in(ci, BOOL, "Logic_Create") else {
        return Ok(false);
    };
    let Some(lc) = a.input(BOOL, g) else {
        return Ok(false);
    };
    if lc.src < 0 {
        return Ok(false);
    }
    let deps: Set<usize> = reach_bool(a, lc.src as usize);
    if !deps.contains(&entry_el) {
        return Ok(false);
    }
    let others: Vec<usize> = (0..a.els.len()).filter(|&i| i != entry_el && a.el_name(i).contains("SwitchShutter")).collect();
    if others.iter().any(|o| deps.contains(o)) {
        return Ok(false);
    }
    if others.len() != 1 {
        return Err(E::Msg(format!("enemy shutters: {} has {} non-entry shutters for {counter_inst}", e.module, others.len())));
    }
    let exit_el: usize = others[0];
    let lock: Input = LOCKS
        .iter()
        .filter_map(|name| a.find_in(exit_el, BOOL, name).and_then(|gid| a.input(BOOL, gid)))
        .find(|inp| inp.src >= 0)
        .ok_or_else(|| E::Msg(format!("enemy shutters: {} exit shutter lacks linked lock for {counter_inst}", e.module)))?;
    a.force_bool(ci, "Logic_Create", false)?;
    a.link_bool(ci, "Logic_Create", lock.src, lock.plug)?;
    Ok(true)
}

fn all_souls_node(a: &mut Ainb, souls: &[String], seed: &str) -> Res<(usize, u16)> {
    let mut nodes: Vec<(usize, u16)> = Vec::new();
    for s in souls {
        let flag: String = format!("{FP}{s}");
        let n: usize = bool_node(a, &flag, &format!("{seed} {s}"))?;
        nodes.push((n, 0));
    }
    if nodes.len() == 1 {
        Ok(nodes[0])
    } else {
        let n: usize = multi_node(a, AND_NODE, &format!("{seed} all"), &nodes)?;
        Ok((n, 1))
    }
}

pub fn wire(a: &mut Ainb, e: &Entry, souls: &[String]) -> Res<usize> {
    wire_with_exit(a, e, souls, None)
}

fn wire_with_exit(a: &mut Ainb, e: &Entry, souls: &[String], exit_counter: Option<&str>) -> Res<usize> {
    if souls.is_empty() {
        return Ok(0);
    }
    let el: usize = find_shutter(a, e)?;
    let all: (usize, u16) = all_souls_node(a, souls, &format!("{SEED} {}", e.module))?;
    let mut touched: usize = 0;
    let locks: &[&str] = match e.lock {
        Some(ref l) => std::slice::from_ref(l),
        None => &LOCKS,
    };
    for &lock in locks {
        if gate_lock(a, el, lock, all, &format!("{SEED} {} {lock}", e.module))? {
            touched += 1;
        }
    }
    if let Some(inst) = exit_counter {
        rewire_exit_counter(a, e, el, inst)?;
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy shutters: {} failed audit: {}", e.module, bad.join(", "))));
    }
    Ok(touched)
}

pub fn current_logic(rf: &mut Romfs, have: Have, map: &str, module: &str) -> Res<String> {
    let default: String = format!("Logic/{module}.logic.module.ainb");
    let dir: String = format!("Banc/{map}");
    let suffix: String = format!("_Static{EXT}");
    let want: String = format!("/{module}.logic.module.ain");
    let files: Vec<String> = rf.list(&dir)?;
    for bp in files.into_iter().filter(|f| f.ends_with(&suffix)) {
        let Some(staged_z) = have(&bp) else {
            continue;
        };
        let van_raw: Vec<u8> = rf.read_zs(&bp)?;
        let van: Byml = Byml::parse(&van_raw)?;
        let van_groups: &[Node] = van.root.get("AiGroups").and_then(|v| v.as_arr()).unwrap_or(&[]);
        let Some(ag_hash) = van_groups.iter().find_map(|ag| {
            let logic: &str = ag.get("Logic").and_then(|v| v.as_str())?;
            logic.ends_with(&want).then(|| hash_of(ag)).flatten()
        }) else {
            continue;
        };
        let st_raw: Vec<u8> = rf.zs.decompress(&staged_z)?;
        let st: Byml = Byml::parse(&st_raw)?;
        let st_groups: &[Node] = st.root.get("AiGroups").and_then(|v| v.as_arr()).unwrap_or(&[]);
        if let Some(stem) = st_groups.iter().find_map(|ag| {
            (hash_of(ag) == Some(ag_hash))
                .then(|| ag.get("Logic").and_then(|v| v.as_str()).and_then(|l| l.rsplit('/').next()))
                .flatten()
        }) {
            return Ok(format!("Logic/{stem}b"));
        }
    }
    Ok(default)
}

fn find_safety_target(a: &Ainb, s: &SafetyTrigger) -> Res<usize> {
    let hits: Vec<usize> = match s.target {
        SafetyTarget::Step(step) => (0..a.els.len())
            .filter(|&i| a.el_name(i) == STEP_NODE && a.in_str(i, "StepName") == Some(step))
            .collect(),
        SafetyTarget::Inst(inst) => (0..a.els.len())
            .filter(|&i| a.prop_str(i, "InstanceName") == Some(inst))
            .collect(),
    };
    if hits.len() != 1 {
        return Err(E::Msg(format!("enemy shutters: {} has {} elements matching {:?}", s.module, hits.len(), s.target)));
    }
    Ok(hits[0])
}

fn wire_safety(a: &mut Ainb, s: &SafetyTrigger, souls: &[String]) -> Res<bool> {
    if souls.is_empty() {
        return Ok(false);
    }
    let el: usize = find_safety_target(a, s)?;
    let tag: &str = match s.target {
        SafetyTarget::Step(n) | SafetyTarget::Inst(n) => n,
    };
    let all: (usize, u16) = all_souls_node(a, souls, &format!("{SEED} safety {} {tag}", s.module))?;
    let ok: bool = gate_lock(a, el, s.input, all, &format!("{SEED} safety {} {tag} {}", s.module, s.input))?;
    if !ok {
        return Err(E::Msg(format!("enemy shutters: {} {} has no linked {}", s.module, tag, s.input)));
    }
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy shutters: {} safety failed audit: {}", s.module, bad.join(", "))));
    }
    Ok(true)
}

fn thief_souls(d: &ed::Data, rows: &[Row]) -> Vec<String> {
    let mut out: Set<String> = Set::new();
    for r in rows {
        if CARPENTER_THIEVES.contains(&r.id.as_str()) {
            out.extend(r.souls(d));
        }
    }
    out.into_iter().collect()
}

fn gate_carpenter_flow(b: &mut Bf, souls: &[String]) -> Res<usize> {
    if souls.is_empty() {
        return Ok(0);
    }
    let f: &mut Flow = flow_mut(b, CARPENTER_FLOW)?;
    let targets: Vec<(usize, u16)> = (0..f.events.len())
        .filter_map(|i| match &f.events[i].kind {
            Kind::Action { next, actor, act, .. }
                if f.actors.get(usize::from(*actor)).is_some_and(|a| a.name == "GameSystemActor" && a.actions.get(usize::from(*act)).is_some_and(|x| x == ENTER_SAFETY)) =>
            {
                Some((i, *next))
            }
            _ => None,
        })
        .collect();
    if targets.is_empty() {
        return Err(E::Msg(format!("enemy shutters: {CARPENTER_FLOW} has no {ENTER_SAFETY} action")));
    }
    let slot: (u16, u16) = query_slot(f, QUERY_BOOL)?;
    for (k, (i, skip)) in targets.iter().enumerate() {
        let mut yes: u16 = crate::bfevfl::idx(*i)?;
        for (j, s) in souls.iter().enumerate().rev() {
            let sw: u16 = crate::bfevfl::idx(f.events.len())?;
            let params: Cont = Cont { items: vec![("GameDataName".to_string(), Val::Str(format!("{FP}{s}")))] };
            f.events.push(Event {
                name: format!("OotrrSoulSafety_{k}_{j}"),
                kind: Kind::Switch {
                    actor: slot.0,
                    query: slot.1,
                    cases: vec![Case { val: 0, ev: yes }, Case { val: 1, ev: *skip }],
                    params: Some(params),
                },
            });
            yes = sw;
        }
        retarget(f, crate::bfevfl::idx(*i)?, yes);
    }
    Ok(targets.len())
}

pub fn stage(rf: &mut Romfs, have: Have, d: &ed::Data, rows: &[Row]) -> Res<(Vec<Out>, usize)> {
    let exits: Map<&'static str, ExitDoor> = exit_doors()?.into_iter().map(|x| (x.gate, x)).collect();
    let mut bancs: Map<String, Byml> = Map::new();
    let mut staged: Map<String, (usize, Vec<u8>)> = Map::new();
    let mut doors: usize = 0;
    for e in &self::doors()? {
        let souls: Vec<String> = souls_of(d, rows, e.gate);
        if souls.is_empty() {
            continue;
        }
        let exit_counter: Option<String> = match exits.get(e.gate) {
            Some(ex) if ex.counter_kind.is_none() => match find_banc(rf, have, &ex.banc) {
                Some(bp) => {
                    if !bancs.contains_key(&bp) {
                        let zs_b: Vec<u8> = match have(&bp) {
                            Some(b) => b,
                            None => rf.read(&bp)?,
                        };
                        let raw_b: Vec<u8> = rf.zs.decompress(&zs_b)?;
                        bancs.insert(bp.clone(), Byml::parse(&raw_b)?);
                    }
                    bancs.get(&bp).and_then(|y| exit_counter_inst(y, ex.door_hash))
                }
                None => None,
            },
            _ => None,
        };
        let orig: String = format!("Logic/{}.logic.module.ainb", e.module);
        let path: String = match d.gates.get(e.gate) {
            Some(g) => current_logic(rf, have, &g.map, e.module)?,
            None => orig.clone(),
        };
        let (old, cur): (usize, Vec<u8>) = match staged.remove(&path) {
            Some(pair) => pair,
            None => {
                let raw: Vec<u8> = match have(&path) {
                    Some(b) => b,
                    None => rf.read(&path)?,
                };
                let old_len: usize = if path == orig { raw.len() } else { 0 };
                (old_len, raw)
            }
        };
        let mut a: Ainb = Ainb::parse(&cur)?;
        let n: usize = wire_with_exit(&mut a, e, &souls, exit_counter.as_deref())?;
        if n == 0 {
            staged.insert(path, (old, cur));
            continue;
        }
        staged.insert(path, (old, a.write()?));
        doors += 1;
    }
    for s in SAFETY_TRIGGERS {
        let souls: Vec<String> = souls_of(d, rows, s.gate);
        if souls.is_empty() {
            continue;
        }
        let path: String = format!("Logic/{}.logic.module.ainb", s.module);
        let (old, cur): (usize, Vec<u8>) = match staged.remove(&path) {
            Some(pair) => pair,
            None => {
                let raw: Vec<u8> = match have(&path) {
                    Some(b) => b,
                    None => rf.read(&path)?,
                };
                (raw.len(), raw)
            }
        };
        let mut a: Ainb = Ainb::parse(&cur)?;
        if wire_safety(&mut a, s, &souls)? {
            staged.insert(path, (old, a.write()?));
        } else {
            staged.insert(path, (old, cur));
        }
    }
    let mut outs: Vec<Out> = staged
        .into_iter()
        .map(|(path, (old, z))| Out { path, old, new: z.len(), z })
        .collect();
    let thieves: Vec<String> = thief_souls(d, rows);
    if !thieves.is_empty() {
        let (raw, dict): (Vec<u8>, Option<u32>) = gates::read_zs(rf, have, CARPENTER_FILE)?;
        let mut b: Bf = Bf::parse(&raw)?;
        if gate_carpenter_flow(&mut b, &thieves)? > 0 {
            let new: Vec<u8> = b.write_checked()?;
            let z: Vec<u8> = zs::compress_raw(&new, dict)?;
            outs.push(Out { path: CARPENTER_FILE.to_string(), old: raw.len(), new: new.len(), z });
        }
    }
    Ok((outs, doors))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_bound;

    fn dump() -> Option<std::path::PathBuf> {
        let w: String = std::env::var("OOTRR_TESTS").ok()?;
        if !w.split(',').any(|x| matches!(x.trim(), "difficulty" | "all")) {
            return None;
        }
        std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)
    }

    #[test]
    fn bug_exit_door_enemy_counter_stays_created_when_entry_shutter_is_soul_unlocked() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[], &[]);
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, _): (Vec<Out>, usize) = stage(&mut rf, &none, d, &rows).unwrap();
        let cases: [(&str, &str, &str); 9] = [
            ("Gimmick_DodongoCavern_MiddleBoss02_6dee", "Obj_EnemyCounter_A_09_abed", "Obj_EnemyCounter_A_09_a420"),
            ("Gimmick_DodongoCavern_MiddleBoss01_2807", "Obj_EnemyCounter_A_09_88bf", "Obj_EnemyCounter_A_09_6b37"),
            ("InsideGanonCastle_Level_Room_12_Prefab_6f15", "Obj_EnemyCounter_A_01_da9f", "Obj_EnemyCounter_A_01_7036"),
            ("InsideGanonCastle_Level_Room_20_Prefab_d2ed", "Obj_EnemyCounter_A_01_a2a9", "Obj_EnemyCounter_A_01_e1cd"),
            ("InsideGanonCastle_Level_Room_22_Prefab_f5f8", "Obj_EnemyCounter_A_01_e816", "Obj_EnemyCounter_A_01_2a6a"),
            ("InsideGanonCastle_Level_Room_24_Prefab_6066", "Obj_EnemyCounter_A_01_5b4c", "Obj_EnemyCounter_A_01_1b33"),
            ("SpiritTemple_Level_Room_12_Prefab_036c", "Obj_EnemyCounter_A_09_4b16", "Obj_EnemyCounter_A_09_8d37"),
            ("SpiritTemple_Level_Room_22_01_Prefab_7277", "Obj_EnemyCounter_A_09_531a", "Obj_EnemyCounter_A_09_a12a"),
            ("SpiritTemple_Level_Room_25_Prefab_1804", "Obj_EnemyCounter_A_09_6c1d", "Obj_EnemyCounter_A_09_684a"),
        ];
        let entries: Vec<Entry> = super::doors().unwrap();
        for (module, exit_inst, entry_inst) in cases {
            let e: &Entry = entries.iter().find(|x| x.module == module).unwrap();
            let path: String = format!("Logic/{module}.logic.module.ainb");
            let out: &Out = outs.iter().find(|o| o.path == path).unwrap();
            let a: Ainb = Ainb::parse(&out.z).unwrap();
            assert!(audit(&a).is_empty(), "{module}: {:?}", audit(&a));
            let entry_el: usize = find_shutter(&a, e).unwrap();
            let exit_el: usize = (0..a.els.len()).find(|&i| i != entry_el && a.el_name(i).contains("SwitchShutter")).unwrap();
            let exit_lock: Input = LOCKS
                .iter()
                .filter_map(|name| a.find_in(exit_el, BOOL, name).and_then(|gid| a.input(BOOL, gid)))
                .find(|inp| inp.src >= 0)
                .unwrap();
            let exit_ci: usize = (0..a.els.len()).find(|&i| a.el_name(i) == COUNTER_NODE && a.prop_str(i, "InstanceName") == Some(exit_inst)).unwrap();
            let exit_lc: Input = a.input(BOOL, a.find_in(exit_ci, BOOL, "Logic_Create").unwrap()).unwrap();
            assert_eq!((exit_lc.src, exit_lc.plug), (exit_lock.src, exit_lock.plug), "{module}: exit counter {exit_inst} must follow exit shutter lock");
            let entry_ci: usize = (0..a.els.len()).find(|&i| a.el_name(i) == COUNTER_NODE && a.prop_str(i, "InstanceName") == Some(entry_inst)).unwrap();
            let entry_lc: Input = a.input(BOOL, a.find_in(entry_ci, BOOL, "Logic_Create").unwrap()).unwrap();
            assert_ne!(exit_lc.src, entry_lc.src, "{module}: exit counter {exit_inst} must be decoupled from entry counter {entry_inst}");
            assert!(reach_bool(&a, entry_lc.src as usize).contains(&entry_el), "{module}: entry counter {entry_inst} must still follow entry shutter");
        }
    }

    #[test]
    fn all_35_entry_shutters_and_miniboss_safety_triggers_wire_and_pass_audit() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[], &[]);
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, doors): (Vec<Out>, usize) = stage(&mut rf, &none, d, &rows).unwrap();
        let expected: usize = super::doors().unwrap().iter().filter(|e| !souls_of(d, &rows, e.gate).is_empty()).count();
        assert!(expected >= 32, "expected at least 32 bound entry shutters, got {expected}");
        assert_eq!(doors, expected);
        let mut ainb_count: usize = 0;
        let mut has_carpenter: bool = false;
        for o in &outs {
            if o.path.ends_with(".ainb") {
                let a: Ainb = Ainb::parse(&o.z).unwrap();
                assert!(audit(&a).is_empty(), "{}: {:?}", o.path, audit(&a));
                let s: String = String::from_utf8_lossy(&o.z).into_owned();
                assert!(s.contains(FP), "{} lacks soul flag", o.path);
                ainb_count += 1;
            } else if o.path == CARPENTER_FILE {
                let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
                let b: Bf = Bf::parse(&raw).unwrap();
                let f: &Flow = b.flows.iter().find(|x| x.name == CARPENTER_FLOW).unwrap();
                assert!(crate::dungeon_credit::sound(f).is_empty());
                has_carpenter = true;
            }
        }
        assert!(ainb_count >= expected + 3, "expected shutter + safety modules, got {ainb_count}");
        assert!(has_carpenter, "expected patched {CARPENTER_FILE}");
    }

    #[test]
    fn bug_miniboss_safety_steps_and_entry_shutters_require_enemy_souls() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[], &[]);
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, _): (Vec<Out>, usize) = stage(&mut rf, &none, d, &rows).unwrap();
        let by_path: Map<&str, &[u8]> = outs.iter().map(|o| (o.path.as_str(), o.z.as_slice())).collect();

        for s in SAFETY_TRIGGERS {
            let path: String = format!("Logic/{}.logic.module.ainb", s.module);
            let old: Ainb = Ainb::parse(&rf.read(&path).unwrap()).unwrap();
            let new: Ainb = Ainb::parse(by_path.get(path.as_str()).unwrap_or_else(|| panic!("missing {path}"))).unwrap();
            assert!(audit(&new).is_empty(), "{path}");
            let el: usize = find_safety_target(&old, s).unwrap();
            let g_old: usize = old.find_in(el, BOOL, s.input).unwrap();
            let g_new: usize = new.find_in(el, BOOL, s.input).unwrap();
            let was: crate::ainb::Input = old.input(BOOL, g_old).unwrap();
            let now: crate::ainb::Input = new.input(BOOL, g_new).unwrap();
            assert_ne!(was.src, now.src, "{path} {:?} {} was not gated", s.target, s.input);
            assert_eq!(new.el_name(now.src as usize), AND_NODE, "{path}");
        }

        let wt_path: &str = "Logic/WaterTemple_Level_Room_17_Prefab_8d7f.logic.module.ainb";
        let wt_old: Ainb = Ainb::parse(&rf.read(wt_path).unwrap()).unwrap();
        let wt_new: Ainb = Ainb::parse(by_path[wt_path]).unwrap();
        let wt_el: usize = find_shutter(&wt_old, &Entry { gate: "", module: "WaterTemple_Level_Room_17_Prefab_8d7f", entry_inst: Some("DungeonSwitchShutterWithLockSet_3b94_790a"), lock: Some("LockMinusZ") }).unwrap();
        let minus_old: i16 = wt_old.input(BOOL, wt_old.find_in(wt_el, BOOL, "LockMinusZ").unwrap()).unwrap().src;
        let minus_new: i16 = wt_new.input(BOOL, wt_new.find_in(wt_el, BOOL, "LockMinusZ").unwrap()).unwrap().src;
        let plus_old: i16 = wt_old.input(BOOL, wt_old.find_in(wt_el, BOOL, "LockPlusZ").unwrap()).unwrap().src;
        let plus_new: i16 = wt_new.input(BOOL, wt_new.find_in(wt_el, BOOL, "LockPlusZ").unwrap()).unwrap().src;
        assert_ne!(minus_old, minus_new, "WT17 LockMinusZ must be soul-gated");
        assert_eq!(plus_old, plus_new, "WT17 LockPlusZ puzzle lock must stay untouched");

        let raw_c: Vec<u8> = rf.zs.decompress(by_path[CARPENTER_FILE]).unwrap();
        let b_c: Bf = Bf::parse(&raw_c).unwrap();
        let f_c: &Flow = b_c.flows.iter().find(|x| x.name == CARPENTER_FLOW).unwrap();
        let switches: Vec<usize> = (0..f_c.events.len()).filter(|&i| f_c.events[i].name.starts_with("OotrrSoulSafety_")).collect();
        assert_eq!(switches.len(), 2, "expected 2 guarded EventEnterGameSafetySection sites in {CARPENTER_FLOW}");
    }

    #[test]
    fn dead_hand_guard_repointed_shutter_graph_receives_soul_lock() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: &ed::Data = ed::data().unwrap();
        let gate_id: &str = "ForestTemple/ForestTemple_Level_Room_06_Prefab_6b8c";
        let g: &ed::Gate = d.gates.get(gate_id).unwrap();
        let guard_id: &str = &g.watches[0].placement;
        let pl: &ed::Placement = d.placement(guard_id).unwrap();
        let pick: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick {
            id: pl.id.clone(),
            hash: pl.hash.unwrap(),
            map: pl.map.clone(),
            from: pl.kind.clone(),
            to: crate::custom_enemies::dead_hand::MOB_CLASS.to_string(),
        };
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let written: crate::enemy_rando::write::Written = crate::enemy_rando::write::write(&mut rf, &none, &[pick.clone()]).unwrap();
        let cloned: &Out = written.outs.iter().find(|o| o.path.starts_with("Logic/Ootrr_DeadHand_")).unwrap();
        let cloned_path: String = cloned.path.clone();
        let rows: Vec<Row> = enemy_bound::bound(d, true, &[pick], &[]);
        let have = |p: &str| -> Option<Vec<u8>> { written.outs.iter().rev().find(|o| o.path == p).map(|o| o.z.clone()) };
        let (outs, _): (Vec<Out>, usize) = stage(&mut rf, &have, d, &rows).unwrap();
        let hit: &Out = outs.iter().find(|o| o.path == cloned_path).expect("expected soul lock on repointed Dead Hand graph");
        assert!(outs.iter().all(|o| o.path != "Logic/ForestTemple_Level_Room_06_Prefab_6b8c.logic.module.ainb"));
        let a: Ainb = Ainb::parse(&hit.z).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let txt: String = String::from_utf8_lossy(&hit.z).into_owned();
        let soul_name: &str = d.kind(crate::custom_enemies::dead_hand::MOB_CLASS).unwrap().soul.as_deref().unwrap();
        assert!(txt.contains(&format!("{FP}{soul_name}")), "missing {FP}{soul_name}");
    }
}
