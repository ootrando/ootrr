//! The scene logic of the twins. A broken twin creates its pickup (as a broken crate creates a
//! Gold Skulltula in the game), and the pickup's `Dead` output, true once it is taken, drives a
//! node that sets the saved flag of the location (as the game does for the pickups Zora 009
//! asks for). The graph starts from a small graph of the game, as the enemy gates do.

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::error::{Error as E, Res};
use crate::gerudo_card::{bool_node, multi_node, AND, MULTI, TRUE_OUT};

pub const GRAPH: &str = crate::difficulty::gates::GRAPH;
pub const BASE: &str = "Gimmick_GoldTwin";
pub const ACTOR: &str = "ActorLogicSimpleActor";
pub const SET: &str = "TriggerGameDataSetBoolTrue";
pub const NAME: &str = "InstanceName";
pub const FLAG: &str = "GameDataNameBool";
pub const DRIVE: &str = "IsDrive";
pub const DEAD: &str = "Dead";
pub const CREATE: &str = "Logic_Create";
pub const INVERT: &str = "OperateInvertBool";
const ONCE: &str = "UpdateOnce";
/// How many twins share one logic group.
pub const CHUNK: usize = 16;
const INT: usize = 0;
pub const BOOL: usize = 1;
pub const STR: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    /// The id of the pickup the twin reveals.
    pub pick: String,
    pub flag: String,
}

/// The module path a scene names and the file the graph is written to.
pub fn names(tag: u16) -> (String, String) {
    let n: String = format!("{BASE}_{tag:04x}");
    (format!("Logic/Module/{BASE}/{n}.logic.module.ain"), format!("Logic/{n}.logic.module.ainb"))
}

pub fn unused(a: &Ainb, id: &str) -> Res<()> {
    if (0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(id)) {
        return Err(E::Msg(format!("gold twins: the graph already has a node named {id}")));
    }
    Ok(())
}

fn actor(a: &mut Ainb, id: &str, after: Option<(usize, i16)>) -> Res<usize> {
    unused(a, id)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{} {id}", super::SEED);
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name);
    s = match after {
        Some((at, plug)) => s.linked(BOOL, CREATE, at, plug),
        None => s.idle(BOOL, CREATE, 1u32.to_le_bytes().to_vec()),
    };
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

/// Adds the pickup that the node `twin` reveals and the setter of the flag that follows it.
pub fn reveal(a: &mut Ainb, twin: usize, m: &Member) -> Res<()> {
    let taken: usize = actor(a, &m.pick, Some((twin, 0)))?;
    let flag: Vec<u8> = a.pool.add(&m.flag).to_le_bytes().to_vec();
    let seed: String = format!("{} {} set", super::SEED, m.id);
    let mut t: Spec = Spec::node(SET, &seed).idle(INT, "GameDataArrayIndex", (-1i32).to_le_bytes().to_vec()).linked(BOOL, DRIVE, taken, 0).constant(STR, FLAG, flag);
    t.role = QUERY;
    a.add_node(&t)?;
    Ok(())
}

pub fn vanilla_gate(a: &mut Ainb, flag: &str, seed: &str, extra: Option<(usize, u16)>) -> Res<usize> {
    let read: usize = bool_node(a, flag, &format!("{seed} read"))?;
    let once: String = format!("{seed} once");
    let mut s: Spec = Spec::node(AND, &once).linked(BOOL, MULTI, read, 0).constant(BOOL, ONCE, 1u32.to_le_bytes().to_vec()).spare(BOOL, "False").out(BOOL, "True");
    s.role = QUERY;
    let snap: usize = a.add_node(&s)?;
    match extra {
        Some(x) => multi_node(a, AND, &format!("{seed} both"), &[(snap, TRUE_OUT as u16), x]),
        None => Ok(snap),
    }
}

pub fn build_twins(template: &[u8], ms: &[(Member, String)]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(template)?;
    for (m, orig) in ms {
        let twin: usize = actor(&mut a, &m.id, None)?;
        reveal(&mut a, twin, m)?;
        let gate: usize = vanilla_gate(&mut a, &m.flag, &format!("{} {orig} gate", super::SEED), None)?;
        actor(&mut a, orig, Some((gate, TRUE_OUT)))?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("gold twins: the logic graph no longer checks out: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("gold twins: the logic graph does not read back"));
    }
    Ok(out)
}

fn source(a: &Ainb, i: usize, input: &str) -> Option<usize> {
    let x = a.input(BOOL, a.find_in(i, BOOL, input)?)?;
    (x.src >= 0 && x.plug == 0 && super::steer::NODES.iter().any(|n| n.0 == a.el_name(x.src as usize))).then_some(x.src as usize)
}

/// What a graph wires, read back from its nodes: each twin, the pickup it creates and the flag
/// that is set from the pickup.
pub fn wired(a: &Ainb) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for i in a.find_els(SET) {
        let Some(flag) = a.in_str(i, FLAG).filter(|f| f.starts_with(super::FLAG_HEAD)) else { continue };
        let Some(src) = source(a, i, DRIVE) else { continue };
        let Some(id) = a.prop_str(src, NAME) else { continue };
        if let Some(twin) = source(a, src, CREATE).and_then(|t| a.prop_str(t, NAME)) {
            out.push(Member { id: twin.to_string(), pick: id.to_string(), flag: flag.to_string() });
        }
    }
    out
}

#[cfg(test)]
pub fn gated_orig(a: &Ainb, orig: &str) -> Option<(String, Option<(u16, u16)>)> {
    use crate::ainb::build::CONST;
    use crate::ainb::Input;
    use crate::gerudo_card::{multi_of, qpos, queries, GET_BOOL};
    let into = |i: usize, name: &str| -> Option<Input> { a.input(BOOL, a.find_in(i, BOOL, name)?) };
    let at: usize = (0..a.els.len()).find(|&i| a.prop_str(i, NAME) == Some(orig))?;
    let create: Input = into(at, CREATE)?;
    let top: usize = usize::try_from(create.src).ok()?;
    if create.plug != TRUE_OUT || a.el_name(top) != AND || !queries(a, at).contains(&qpos(a, top).ok()?) {
        return None;
    }
    let (snap, extra): (usize, Option<(u16, u16)>) = if into(top, MULTI)?.src <= -100 {
        let both: Vec<(u16, u16)> = multi_of(a, top);
        if both.len() != 2 || both[0].1 != TRUE_OUT as u16 || into(top, ONCE)?.val != [0, 0, 0, 0] {
            return None;
        }
        (both[0].0 as usize, Some(both[1]))
    } else {
        (top, None)
    };
    let (once, read): (Input, Input) = (into(snap, ONCE)?, into(snap, MULTI)?);
    let from: usize = usize::try_from(read.src).ok()?;
    let held: bool = a.el_name(snap) == AND && (once.src, once.flags) == (-1, CONST) && once.val == [1, 0, 0, 0];
    if !held || read.plug != 0 || a.el_name(from) != GET_BOOL {
        return None;
    }
    a.in_str(from, FLAG).map(|f| (f.to_string(), extra))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn module_names_follow_the_pattern_of_the_game() {
        let (m, g): (String, String) = names(0x5c7);
        assert_eq!(m, "Logic/Module/Gimmick_GoldTwin/Gimmick_GoldTwin_05c7.logic.module.ain");
        assert_eq!(g, "Logic/Gimmick_GoldTwin_05c7.logic.module.ainb");
    }

    #[test]
    fn each_twin_drives_the_setter_of_its_own_flag() {
        let Some(rf) = real() else { return };
        let was: Vec<u8> = rf.read(GRAPH).unwrap();
        let ms: Vec<(Member, String)> = (0..CHUNK)
            .map(|i| (Member { id: format!("Obj_Pot_A_01_Gold_{i:04x}"), pick: format!("Obj_Rupee_Red_{i:04x}"), flag: format!("RandoBrk.{i:016x}") }, format!("Obj_Pot_A_01_{i:04x}")))
            .collect();
        let out: Vec<u8> = build_twins(&was, &ms).unwrap();
        let (a, b): (Ainb, Ainb) = (Ainb::parse(&was).unwrap(), Ainb::parse(&out).unwrap());
        assert_eq!(b.els.len(), a.els.len() + 6 * ms.len());
        assert_eq!(wired(&b), ms.iter().map(|m| m.0.clone()).collect::<Vec<_>>());
        assert!(wired(&a).is_empty());
        for i in a.els.len()..b.els.len() {
            assert_eq!(b.role(i), QUERY);
        }
        for (m, orig) in &ms {
            let at = |id: &str| (0..b.els.len()).find(|&i| b.prop_str(i, NAME) == Some(id)).unwrap();
            assert_eq!(source(&b, at(&m.id), CREATE), None);
            assert_eq!(source(&b, at(&m.pick), CREATE), Some(at(&m.id)));
            assert_eq!(gated_orig(&b, orig), Some((m.flag.clone(), None)));
        }
        assert!(build_twins(&out, &ms[..1]).is_err(), "a twin may be wired once");
        let game: Ainb = Ainb::parse(&rf.read("Logic/HidingHole_Level_Hole_03_Prefab_026b.logic.module.ainb").unwrap()).unwrap();
        let g: usize = game.find_els(SET)[0];
        assert_eq!(game.role(g), QUERY);
        assert_eq!(game.in_str(g, FLAG), Some("HidingHole_AFK_ON"));
    }

    #[test]
    fn bug_vanilla_breakable_waits_for_the_next_visit_as_the_crate_of_jabu_jabu_does() {
        let Some(rf) = real() else { return };
        let game: Ainb = Ainb::parse(&rf.read("Logic/InsideJabuJabuBelly_Level_Room_17_Prefab_25e3.logic.module.ainb").unwrap()).unwrap();
        assert_eq!(gated_orig(&game, "Obj_BrokenBox_A_03_1fbd"), Some(("Insidejabujabu_Room1_Cleared".to_string(), None)));
        assert_eq!(gated_orig(&game, "Obj_BrokenBox_A_03_4ad6"), None);
        let shape = |a: &Ainb, id: &str| -> Vec<(String, i16, u32, Vec<u8>)> {
            let i: usize = (0..a.els.len()).find(|&i| a.prop_str(i, NAME) == Some(id)).unwrap();
            let gate: usize = a.input(BOOL, a.find_in(i, BOOL, CREATE).unwrap()).unwrap().src as usize;
            let mut out: Vec<(String, i16, u32, Vec<u8>)> = a.slots(gate)[1].iter().map(|s| (s.name.to_string(), s.src.min(0), s.flags, s.val.clone())).collect();
            out.extend(a.slots(gate)[2].iter().map(|s| (s.name.to_string(), 0, s.flags, Vec::new())));
            out
        };
        let m: Member = Member { id: "Obj_Pot_A_01_Gold_0001".to_string(), pick: "Obj_Rupee_Red_0001".to_string(), flag: "RandoBrk.1".to_string() };
        let ours: Ainb = Ainb::parse(&build_twins(&rf.read(GRAPH).unwrap(), &[(m, "Obj_Pot_A_01_0001".to_string())]).unwrap()).unwrap();
        let tree: Ainb = Ainb::parse(&rf.read("Logic/HyruleField_Child_Prefab_f06d.logic.module.ainb").unwrap()).unwrap();
        assert_eq!(shape(&ours, "Obj_Pot_A_01_0001"), shape(&tree, "Obj_Tree_A_01_d5c6"));
    }
}
