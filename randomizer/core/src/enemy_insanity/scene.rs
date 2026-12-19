use crate::ainb::build::{Spec, QUERY};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, euler};
use crate::difficulty::gates::id_for;
use crate::error::{Error as E, Res};
use crate::gerudo_card::{bool_node, multi_node};
use crate::placement::hash_of;
use crate::pot_slice::twin::logic::{ACTOR, BOOL, CREATE, DEAD, NAME, STR};
use crate::pot_slice::twin::place::ROOM;

pub const SEED: &str = "ootrr enemy drop scene";
pub const EVENT: &str = "FocusOnGimmick_Basic";
pub const REQUEST: &str = "EventRequestActor";
pub const REQUEST_NODE: &str = "ActorLogicEventRequestActor";
pub const REQUEST_KEY: &str = "RequestEventName";
pub const ANCHOR: &str = "DestinationAnchor";
pub const LATCH: &str = "OperateORFixInputTrue";
pub const OR: &str = "OperateOR";
pub const AND: &str = "OperateAND";
pub const DELAY: &str = "HoldGeneralDelayBool";
pub const STATE_NODE: &str = "HoldPlayerrCheckEventQueryPlayerState";
pub const STATE_KEY: &str = "EventQueryPlayerState";
pub const INT: usize = 0;
pub const F32: usize = 2;
pub const EVENT_BOOL: i16 = 1;
pub const RIDING: i32 = 1;
pub const CARRYING: i32 = 12;
pub const FALLBACK_FRAMES: f32 = 180.0;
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

pub fn actors(h: u64, pick: u64, at: [f32; 3], room: Option<Node>) -> (Node, Node, u64, u64) {
    let rh: u64 = req_hash(h);
    let ah: u64 = anchor_hash(h);
    let mut req: Node = actor(REQUEST, rh, at, euler(0.0, 0.0));
    let mut dy: Vec<(String, Node)> = vec![(REQUEST_KEY.to_string(), Node::Str(EVENT.to_string()))];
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

fn requester(a: &mut Ainb, id: &str, trigger: (usize, i16)) -> Res<usize> {
    let n: Vec<u8> = bytes(a.pool.add(id));
    let seed: String = format!("{SEED} {id} req");
    let mut s: Spec = Spec::node(REQUEST_NODE, &seed)
        .prop(STR, NAME, n)
        .linked(BOOL, "EventRequestTrigger", trigger.0, trigger.1)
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
    a.add_node(&s)
}

fn delay(a: &mut Ainb, seed: &str, from: usize, at: i16, frames: f32) -> Res<usize> {
    let mut s: Spec = Spec::node(DELAY, seed)
        .prop(BOOL, "NoEventPause", bytes(0))
        .idle(INT, "DelayBoolValue", bytes(1))
        .linked(BOOL, "Bool", from, at)
        .constant(F32, "Frame", frames.to_le_bytes().to_vec())
        .out(BOOL, "Bool");
    s.role = QUERY;
    a.add_node(&s)
}

fn one_input(a: &mut Ainb, name: &str, seed: &str, from: usize, at: i16) -> Res<usize> {
    let mut s: Spec = Spec::node(name, seed).linked(BOOL, "BoolMulti", from, at).idle(BOOL, "UpdateOnce", bytes(0)).out(BOOL, "False").out(BOOL, "True");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn wire(a: &mut Ainb, r: &Reveal, enemy: (usize, i16), flag: &str, quiet_node: usize) -> Res<(usize, i16)> {
    anchor_node(a, &r.anchor)?;
    let done: usize = bool_node(a, flag, &format!("{SEED} {} done", r.request))?;
    let not_done: usize = one_input(a, OR, &format!("{SEED} {} not_done", r.request), done, 0)?;
    let trig: usize = multi_node(
        a,
        AND,
        &format!("{SEED} {} trig", r.request),
        &[(enemy.0, enemy.1 as u16), (not_done, 0), (quiet_node, 0)],
    )?;
    let req: usize = requester(a, &r.request, (trig, 1))?;
    let d: usize = delay(a, &format!("{SEED} {} delay", r.request), enemy.0, enemy.1, FALLBACK_FRAMES)?;
    let q_now: usize = multi_node(a, AND, &format!("{SEED} {} qnow", r.request), &[(enemy.0, enemy.1 as u16), (quiet_node, 1)])?;
    let either: usize = multi_node(a, OR, &format!("{SEED} {} either", r.request), &[(req, EVENT_BOOL as u16), (d, 0), (q_now, 1)])?;
    let latch: usize = one_input(a, LATCH, &format!("{SEED} {} latch", r.request), either, 1)?;
    Ok((latch, 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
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
}
