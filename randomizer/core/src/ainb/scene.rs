use crate::ainb::build::{Spec, LINKED, QUERY};
use crate::ainb::{Ainb, Input};
use crate::error::Res;
use crate::gerudo_card::multi_node;
use crate::pot_slice::twin::logic::{BOOL, CREATE, DEAD, NAME, STR};

pub const REQUEST_NODE: &str = "ActorLogicEventRequestActor";
pub const LATCH: &str = "OperateORFixInputTrue";
pub const OR: &str = "OperateOR";
pub const AND: &str = "OperateAND";
pub const DELAY: &str = "HoldGeneralDelayBool";
pub const STATE_NODE: &str = "HoldPlayerrCheckEventQueryPlayerState";
pub const STATE_KEY: &str = "EventQueryPlayerState";
pub const EVENT_BOOL: i16 = 1;
pub const EVENT_FINISH: i16 = 4;
pub const RIDING: i32 = 1;
pub const CARRYING: i32 = 12;
const INT: usize = 0;
const F32: usize = 2;

fn bytes(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn state(a: &mut Ainb, seed: &str, v: i32) -> Res<usize> {
    let mut s: Spec = Spec::node(STATE_NODE, seed).constant(INT, STATE_KEY, v.to_le_bytes().to_vec()).spare(BOOL, "IsNotState").out(BOOL, "IsState");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn quiet(a: &mut Ainb, seed: &str) -> Res<usize> {
    let ride: usize = state(a, &format!("{seed} riding"), RIDING)?;
    let carry: usize = state(a, &format!("{seed} carrying"), CARRYING)?;
    multi_node(a, OR, &format!("{seed} quiet"), &[(ride, 1), (carry, 1)])
}

pub fn delay(a: &mut Ainb, seed: &str, from: usize, at: i16, frames: f32) -> Res<usize> {
    let mut s: Spec = Spec::node(DELAY, seed)
        .prop(BOOL, "NoEventPause", bytes(0))
        .idle(INT, "DelayBoolValue", bytes(1))
        .linked(BOOL, "Bool", from, at)
        .constant(F32, "Frame", frames.to_le_bytes().to_vec())
        .out(BOOL, "Bool");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn one_input(a: &mut Ainb, name: &str, seed: &str, from: usize, at: i16) -> Res<usize> {
    let mut s: Spec = Spec::node(name, seed).linked(BOOL, "BoolMulti", from, at).idle(BOOL, "UpdateOnce", bytes(0)).out(BOOL, "False").out(BOOL, "True");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn one_shot_requester(
    a: &mut Ainb,
    id: &str,
    seed: &str,
    trigger: (usize, i16),
    delete_on: &[(usize, u16)],
    read_event_bool: bool,
) -> Res<usize> {
    let trig_latch: usize = one_input(a, LATCH, &format!("{seed} trig_latch"), trigger.0, trigger.1)?;
    let n: Vec<u8> = bytes(a.pool.add(id));
    let req_seed: String = format!("{seed} req");
    let mut s: Spec = Spec::node(REQUEST_NODE, &req_seed)
        .prop(STR, NAME, n)
        .linked(BOOL, "EventRequestTrigger", trig_latch, 1)
        .idle(BOOL, CREATE, bytes(1))
        .idle(BOOL, "Logic_Delete", bytes(0))
        .idle(BOOL, "RespawnTrigger", bytes(0))
        .spare(BOOL, DEAD);
    s = if read_event_bool { s.out(BOOL, "EventBool") } else { s.spare(BOOL, "EventBool") };
    s = s
        .spare(BOOL, "EventBoolEX1")
        .spare(BOOL, "EventBoolEX2")
        .out(BOOL, "EventFinish")
        .spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    let req: usize = a.add_node(&s)?;
    let mut del_srcs: Vec<(usize, u16)> = Vec::with_capacity(delete_on.len() + 1);
    del_srcs.push((req, EVENT_FINISH as u16));
    del_srcs.extend_from_slice(delete_on);
    let del: usize = multi_node(a, LATCH, &format!("{seed} del"), &del_srcs)?;
    a.link_bool(req, "Logic_Delete", del as i16, 1)?;
    Ok(req)
}

pub fn check_one_shot_requester(a: &Ainb, req: usize) -> Vec<String> {
    let mut bad: Vec<String> = Vec::new();
    if a.el_name(req) != REQUEST_NODE {
        bad.push(format!("element {req} is {}, expected {REQUEST_NODE}", a.el_name(req)));
        return bad;
    }
    match a.find_in(req, BOOL, "EventRequestTrigger").and_then(|g| a.input(BOOL, g)) {
        Some(Input { src, plug, .. }) if src >= 0 && a.el_name(src as usize) == LATCH && plug == 1 => {}
        other => bad.push(format!("requester {req} EventRequestTrigger is not latched via {LATCH}: {other:?}")),
    }
    match a.find_in(req, BOOL, "Logic_Delete").and_then(|g| a.input(BOOL, g)) {
        Some(Input { src, plug, .. }) if src >= 0 && a.el_name(src as usize) == LATCH && plug == 1 => {
            let del: usize = src as usize;
            let mut has_finish: bool = false;
            if let Some(dm) = a.find_in(del, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g)) {
                if dm.src <= -100 {
                    let start: usize = (-100 - i32::from(dm.src)) as usize;
                    for k in 0..dm.plug as usize {
                        let o: usize = (start + k) * 8;
                        let node: usize = u16::from_le_bytes([a.multi[o], a.multi[o + 1]]) as usize;
                        let p: i16 = i16::from_le_bytes([a.multi[o + 2], a.multi[o + 3]]);
                        if node == req && p == EVENT_FINISH {
                            has_finish = true;
                        }
                    }
                } else if dm.src >= 0 && dm.src as usize == req && dm.plug == EVENT_FINISH {
                    has_finish = true;
                }
            }
            if !has_finish {
                bad.push(format!("requester {req} Logic_Delete latch does not include EventFinish"));
            }
        }
        other => bad.push(format!("requester {req} Logic_Delete is not latched via {LATCH}: {other:?}")),
    }
    if a.out_word(req, BOOL, EVENT_FINISH as usize).is_none_or(|w| w & LINKED == 0) {
        bad.push(format!("requester {req} EventFinish output is missing LINKED bit"));
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::gerudo_card::bool_node;
    use crate::pot_slice::twin::logic::GRAPH;
    use crate::romfs::Romfs;

    #[test]
    fn feat_one_shot_requester_latches_trigger_and_deletes_on_finish() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let flag: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "test flag").unwrap();
        let req: usize = one_shot_requester(&mut a, "EventRequestActor_0001", "test one shot", (flag, 0), &[(flag, 0)], true).unwrap();
        assert!(check_one_shot_requester(&a, req).is_empty());
        assert!(audit(&a).is_empty());
    }

    #[test]
    fn bug_check_one_shot_requester_rejects_unlatched_trigger_and_unlinked_delete() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {}", root.display());
            return;
        }
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let flag: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "test flag").unwrap();
        let n: Vec<u8> = bytes(a.pool.add("EventRequestActor_bad"));
        let mut s: Spec = Spec::node(REQUEST_NODE, "bad req")
            .prop(STR, NAME, n)
            .linked(BOOL, "EventRequestTrigger", flag, 0)
            .idle(BOOL, CREATE, bytes(1))
            .idle(BOOL, "Logic_Delete", bytes(0))
            .idle(BOOL, "RespawnTrigger", bytes(0))
            .spare(BOOL, DEAD)
            .out(BOOL, "EventBool")
            .spare(BOOL, "EventBoolEX1")
            .spare(BOOL, "EventBoolEX2")
            .spare(BOOL, "EventFinish")
            .spare(BOOL, "Logic_Alive");
        s.role = QUERY;
        let bad_req: usize = a.add_node(&s).unwrap();
        let errs: Vec<String> = check_one_shot_requester(&a, bad_req);
        assert_eq!(errs.len(), 3, "{errs:?}");
    }
}
