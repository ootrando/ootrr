use crate::ainb::build::{Spec, QUERY};
use crate::ainb::scene::{delay, one_input, one_shot_requester, AND, EVENT_BOOL, OR};
pub use crate::ainb::scene::{quiet, DELAY, LATCH};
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
pub const REQUEST_KEY: &str = "RequestEventName";
pub const ANCHOR: &str = "DestinationAnchor";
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
    let trig: usize = multi_node(
        a,
        AND,
        &format!("{SEED} {} trig", r.request),
        &[(enemy.0, enemy.1 as u16), (not_done, 0), (quiet_node, 0)],
    )?;
    let d: usize = delay(a, &format!("{SEED} {} delay", r.request), enemy.0, enemy.1, FALLBACK_FRAMES)?;
    let q_now: usize = multi_node(a, AND, &format!("{SEED} {} qnow", r.request), &[(enemy.0, enemy.1 as u16), (quiet_node, 1)])?;
    let req: usize = one_shot_requester(a, &r.request, &format!("{SEED} {}", r.request), (trig, 1), &[(done, 0), (d, 0), (q_now, 1)], true)?;
    let either: usize = multi_node(a, OR, &format!("{SEED} {} either", r.request), &[(req, EVENT_BOOL as u16), (d, 0), (q_now, 1)])?;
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
}
