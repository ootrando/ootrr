use std::f32::consts::PI;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::scene as asc;
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, euler, fresh, link, list, text, vec3, wrap, SLACK};
use crate::gates::build::{id_for, turn_from, Gate, Plan, BOOL, CREATE, DELETE, NAME, NODE, RESPAWN, STR};
use crate::gates::locks::enemies::Found;
use crate::gates::targets::wall::wall_yaw;
use crate::enemy_rando::data as ed;
use crate::error::{Error as E, Res};
use crate::gerudo_card::multi_node;
use crate::placement::hash_of;
use crate::pot_slice::twin::place::sync_load_groups;

pub const SEED: &str = "ootrr gate scene";
const MAX_TILT_DEG: f32 = 6.0;
pub const NO_BAKE: &str = "_NoBake";
pub const REQUEST: &str = "EventRequestActor";
pub const REQUEST_NODE: &str = asc::REQUEST_NODE;
pub const REQUEST_KEY: &str = "RequestEventName";
pub const ROOM_KEY: &str = "DefaultDungeonRoomIndex";
pub const ANCHOR: &str = "DestinationAnchor";
pub const CHEST_NODE: &str = "ActorLogicTreasureBox";
pub const LATCH: &str = asc::LATCH;
pub const OR: &str = asc::OR;
pub const DELAY: &str = asc::DELAY;
pub const F32: usize = 2;
pub const EVENT_BOOL: i16 = asc::EVENT_BOOL;
pub const LOCK_EVENT: &str = "ForestTemple_Room17_TwoStalfosAppear";
pub const JUDGES: [&str; 4] = ["judge_NE", "judge_SE", "judge_SW", "judge_NW"];
pub const CENTRES: [&str; 2] = ["room06_StalfosCenter", "room06_stalfosD"];
pub const JUDGE_REACH: f32 = 11.313;
pub const WALL_EVENT: &str = "SacredForestMeadow_Gimmick_OpenShutter";
pub const WALL_SPOT: &str = "PL_Point01";
pub const CHEST_EVENT: &str = "TreasureBoxAppear_Magic";
pub const CHEST_SPOT: &str = "TBox";
pub const CHEST_VIEW: &str = "Point1";
pub const VIEW_AHEAD: f32 = 2.75;
pub const VIEW_UP: f32 = 1.15;
pub const VIEW_PITCH: f32 = -0.2967;
pub const STATE_NODE: &str = asc::STATE_NODE;
pub const STATE_KEY: &str = asc::STATE_KEY;
pub const RIDING: i32 = asc::RIDING;
pub const CARRYING: i32 = asc::CARRYING;
pub const LOCK_FRAMES: f32 = 60.0;
pub const OPEN_FRAMES: f32 = 300.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub request: String,
    pub anchors: Vec<String>,
    pub chest: Option<String>,
    pub refs: Vec<Node>,
    pub hashes: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    pub request: usize,
    pub latch: usize,
}

pub struct Names<'a> {
    pub raws: &'a [&'a [u8]],
    pub seed: String,
    pub taken: Vec<String>,
    pub used: Vec<u64>,
}

impl Names<'_> {
    fn id(&mut self, kind: &str, what: &str) -> String {
        let id: String = id_for(kind, &format!("{} {what}", self.seed), &self.taken);
        self.taken.push(id.clone());
        id
    }

    fn hash(&mut self, what: &str) -> u64 {
        let mut h: u64 = fresh(self.raws, &format!("{} {what} hash", self.seed));
        while self.used.contains(&h) {
            h = h.wrapping_add(1);
        }
        self.used.push(h);
        h
    }
}

pub fn no_bake(g: &str) -> String {
    if g.ends_with(NO_BAKE) { g.to_string() } else { format!("{g}{NO_BAKE}") }
}

pub fn view_of(at: [f32; 3], yaw: f32) -> [f32; 3] {
    let (s, c): (f32, f32) = yaw.sin_cos();
    [at[0] + VIEW_AHEAD * s, at[1] + VIEW_UP, at[2] + VIEW_AHEAD * c]
}

pub fn facing(r: [f32; 3]) -> Res<f32> {
    let flat = |v: f32| -> bool { wrap(v).abs() < SLACK };
    let over = |v: f32| -> bool { (wrap(v).abs() - PI).abs() < SLACK };
    if flat(r[0]) && flat(r[2]) {
        return Ok(wrap(r[1]));
    }
    if over(r[0]) && over(r[2]) {
        return Ok(wrap(PI - r[1]));
    }
    let ((sa, ca), (sb, cb), (sc, cc)): ((f32, f32), (f32, f32), (f32, f32)) = (r[0].sin_cos(), r[1].sin_cos(), r[2].sin_cos());
    if sa * sb * sc + ca * cc >= MAX_TILT_DEG.to_radians().cos() {
        return Ok((ca * sb * cc + sa * sc).atan2(ca * cb));
    }
    Err(E::Msg(format!("gate scene: the actor is tilted ({}, {}, {}), the game files differ", r[0], r[1], r[2])))
}

fn reference(src: u64, dst: u64) -> Node {
    let mut l: Node = Node::Map(Vec::new());
    l.set("Dst", Node::U64(dst));
    l.set("Gyaml", Node::Str("Reference".to_string()));
    l.set("Name", Node::Str("Reference".to_string()));
    l.set("Src", Node::U64(src));
    l
}

fn request(h: u64, at: [f32; 3], event: &str, room: Option<i32>) -> Node {
    let mut n: Node = actor(REQUEST, h, at, euler(0.0, 0.0));
    let mut d: Vec<(String, Node)> = vec![(REQUEST_KEY.to_string(), Node::Str(event.to_string()))];
    if let Some(i) = room {
        d.push((ROOM_KEY.to_string(), Node::I32(i)));
    }
    n.set("Dynamic", Node::Map(d));
    n
}

fn anchor(h: u64, at: [f32; 3], rot: [f32; 3], name: &str) -> Node {
    let mut n: Node = actor(ANCHOR, h, at, rot);
    n.set("Name", Node::Str(name.to_string()));
    n
}

pub fn take_chest(ys: &mut Byml, yd: &mut Byml, h: u64) -> Res<bool> {
    let moved: bool = match list(ys, "Actors")?.iter().position(|a| hash_of(a) == Some(h)) {
        Some(_) => false,
        None => {
            let acts: &mut Vec<Node> = list(yd, "Actors")?;
            let i: usize = acts.iter().position(|a| hash_of(a) == Some(h)).ok_or_else(|| E::Msg(format!("gate scene: chest {h} is in neither map file")))?;
            let n: Node = acts.remove(i);
            list(ys, "Actors")?.push(n);
            true
        }
    };
    let n: &mut Node = list(ys, "Actors")?.iter_mut().find(|a| hash_of(a) == Some(h)).ok_or(E::Format("gate scene: the chest vanished"))?;
    let g: String = no_bake(text(n, "Gyaml"));
    n.set("Gyaml", Node::Str(g));
    Ok(moved)
}

fn put(ys: &mut Byml, n: &mut Names, what: &str, event: &str, at: [f32; 3], room: Option<i32>, marks: &[(&str, [f32; 3], [f32; 3])], chest: Option<(String, u64)>) -> Res<Scene> {
    let request_id: String = n.id(REQUEST, &format!("{what} request"));
    let req_h: u64 = n.hash(&format!("{what} request"));
    let mut anchors: Vec<String> = Vec::new();
    let mut acts: Vec<Node> = Vec::new();
    let mut refs: Vec<Node> = vec![link(&request_id, req_h)];
    let mut hashes: Vec<u64> = vec![req_h];
    let mut links: Vec<Node> = Vec::new();
    for (name, spot, rot) in marks {
        let id: String = n.id(ANCHOR, &format!("{what} {name}"));
        let h: u64 = n.hash(&format!("{what} {name}"));
        acts.push(anchor(h, *spot, *rot, name));
        links.push(reference(req_h, h));
        refs.push(link(&id, h));
        hashes.push(h);
        anchors.push(id);
    }
    if let Some((id, h)) = &chest {
        links.push(reference(req_h, *h));
        refs.push(link(id, *h));
        hashes.push(*h);
    }
    let mut req: Node = request(req_h, at, event, room);
    req.set("Links", Node::Arr(links));
    let all: &mut Vec<Node> = list(ys, "Actors")?;
    all.push(req);
    all.extend(acts);
    Ok(Scene { request: request_id, anchors, chest: chest.map(|c| c.0), refs, hashes })
}

pub fn show(ys: &mut Byml, s: &Scene, hashes: &[u64]) -> Res<()> {
    let req_h: u64 = *s.hashes.first().ok_or(E::Format("gate scene: the scene has no request"))?;
    let acts: &mut Vec<Node> = list(ys, "Actors")?;
    if let Some(h) = hashes.iter().find(|h| !acts.iter().any(|a| hash_of(a) == Some(**h))) {
        return Err(E::Msg(format!("gate scene: actor {h} is not in the scene's map file")));
    }
    let req: &mut Node = acts.iter_mut().find(|a| hash_of(a) == Some(req_h)).ok_or(E::Format("gate scene: the request vanished"))?;
    let links: &mut Vec<Node> = req.get_mut("Links").and_then(|l| l.as_arr_mut()).ok_or(E::Format("gate scene: the request has no links"))?;
    links.extend(hashes.iter().map(|h| reference(req_h, *h)));
    Ok(())
}

pub fn judge_at(mid: [f32; 3], yaw: f32) -> [f32; 3] {
    let (s, c): (f32, f32) = yaw.sin_cos();
    [mid[0] + JUDGE_REACH * s, mid[1], mid[2] + JUDGE_REACH * c]
}

fn cam_fwd(yaw: f32, pitch: f32) -> [f32; 3] {
    let (sy, cy): (f32, f32) = yaw.sin_cos();
    let (sp, cp): (f32, f32) = pitch.sin_cos();
    [-sy * cp, sp, -cy * cp]
}

fn cam_up(yaw: f32, pitch: f32) -> [f32; 3] {
    let (sy, cy): (f32, f32) = yaw.sin_cos();
    let (sp, cp): (f32, f32) = pitch.sin_cos();
    [sy * sp, cp, cy * sp]
}

pub fn place_lock(ys: &mut Byml, n: &mut Names, mid: [f32; 3], yaw: f32, room: Option<i32>) -> Res<Scene> {
    place_lock_with(ys, n, mid, yaw, room, None)
}

pub fn place_lock_with(ys: &mut Byml, n: &mut Names, mid: [f32; 3], yaw: f32, room: Option<i32>, cam: Option<ed::CamView>) -> Res<Scene> {
    let (judge, look, rot): ([f32; 3], [f32; 3], [f32; 3]) = match cam {
        Some(c) => {
            let eye: [f32; 3] = [c.pos[0] as f32, c.pos[1] as f32, c.pos[2] as f32];
            let f: [f32; 3] = cam_fwd(c.yaw as f32, c.pitch as f32);
            let u: [f32; 3] = cam_up(c.yaw as f32, c.pitch as f32);
            let back: f32 = JUDGE_REACH - 9.8;
            let j_at: [f32; 3] = [eye[0] - f[0] * back - u[0] * 0.5, eye[1] - f[1] * back - u[1] * 0.5, eye[2] - f[2] * back - u[2] * 0.5];
            let at: [f32; 3] = [eye[0] + f[0] * 9.8, eye[1] + f[1] * 9.8, eye[2] + f[2] * 9.8];
            (j_at, at, euler(c.pitch as f32, c.yaw as f32))
        }
        None => (judge_at(mid, yaw), mid, euler(0.0, yaw)),
    };
    let mut marks: Vec<(&str, [f32; 3], [f32; 3])> = JUDGES.iter().map(|j| (*j, judge, rot)).collect();
    marks.extend(CENTRES.iter().map(|c| (*c, look, rot)));
    put(ys, n, "lock", LOCK_EVENT, look, room, &marks, None)
}

pub fn wall_mid(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    crate::gates::targets::wall::wall_mid(a, b)
}

pub fn place_wall(ys: &mut Byml, n: &mut Names, a: [f32; 3], b: [f32; 3], side: [f32; 3], room: Option<i32>) -> Res<Scene> {
    place_wall_with(ys, n, a, b, side, room, None)
}

pub fn place_wall_with(ys: &mut Byml, n: &mut Names, a: [f32; 3], b: [f32; 3], side: [f32; 3], room: Option<i32>, cam: Option<ed::CamView>) -> Res<Scene> {
    let (at, rot): ([f32; 3], [f32; 3]) = match cam {
        Some(c) => {
            let eye: [f32; 3] = [c.pos[0] as f32, c.pos[1] as f32, c.pos[2] as f32];
            let f: [f32; 3] = cam_fwd(c.yaw as f32, c.pitch as f32);
            let u: [f32; 3] = cam_up(c.yaw as f32, c.pitch as f32);
            let anchor_at: [f32; 3] = [eye[0] + f[0] * 10.0 - u[0], eye[1] + f[1] * 10.0 - u[1], eye[2] + f[2] * 10.0 - u[2]];
            (anchor_at, euler(c.pitch as f32, c.yaw as f32))
        }
        None => (wall_mid(a, b), euler(0.0, wall_yaw(a, b, side))),
    };
    put(ys, n, "wall", WALL_EVENT, at, room, &[(WALL_SPOT, at, rot)], None)
}

pub fn place_chest(ys: &mut Byml, yd: &mut Byml, n: &mut Names, h: u64, room: Option<i32>) -> Res<(Scene, bool)> {
    place_chest_with(ys, yd, n, h, room, None)
}

pub fn place_chest_with(ys: &mut Byml, yd: &mut Byml, n: &mut Names, h: u64, room: Option<i32>, cam: Option<ed::CamView>) -> Res<(Scene, bool)> {
    let moved: bool = take_chest(ys, yd, h)?;
    let c: Node = list(ys, "Actors")?.iter().find(|a| hash_of(a) == Some(h)).cloned().ok_or(E::Format("gate scene: the chest vanished"))?;
    let at: [f32; 3] = vec3(&c, "Translate").ok_or(E::Format("gate scene: the chest has no position"))?;
    let rot: [f32; 3] = vec3(&c, "Rotate").unwrap_or([0.0; 3]);
    let yaw: f32 = facing(rot)?;
    let id: String = n.id(text(&c, "Gyaml"), "chest");
    let (v_at, v_rot): ([f32; 3], [f32; 3]) = match cam {
        Some(cv) => {
            let eye: [f32; 3] = [cv.pos[0] as f32, cv.pos[1] as f32, cv.pos[2] as f32];
            let f: [f32; 3] = cam_fwd(cv.yaw as f32, cv.pitch as f32);
            ([eye[0] + f[0] * 4.0, eye[1] + f[1] * 4.0, eye[2] + f[2] * 4.0], euler(cv.pitch as f32, cv.yaw as f32))
        }
        None => (view_of(at, yaw), euler(VIEW_PITCH, yaw)),
    };
    let marks: [(&str, [f32; 3], [f32; 3]); 2] = [(CHEST_SPOT, at, rot), (CHEST_VIEW, v_at, v_rot)];
    let s: Scene = put(ys, n, "chest", CHEST_EVENT, at, room, &marks, Some((id, h)))?;
    Ok((s, moved))
}

pub fn mid_of(ns: &[Node]) -> Res<[f32; 3]> {
    let ps: Vec<[f32; 3]> = ns.iter().map(|n| vec3(n, "Translate").ok_or(E::Format("gate scene: a guard has no position"))).collect::<Res<Vec<[f32; 3]>>>()?;
    let k: f32 = ps.len().max(1) as f32;
    Ok([ps.iter().map(|p| p[0]).sum::<f32>() / k, ps.iter().map(|p| p[1]).sum::<f32>() / k, ps.iter().map(|p| p[2]).sum::<f32>() / k])
}

fn hashes(y: &Byml) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for k in ["Actors", "AiGroups"] {
        out.extend(y.root.get(k).and_then(|a| a.as_arr()).unwrap_or(&[]).iter().filter_map(hash_of));
    }
    out
}

fn hashes_of(refs: &[Node], ids: &[&str]) -> Res<Vec<u64>> {
    ids.iter()
        .map(|id| match refs.iter().find(|r| matches!(r.get("Id"), Some(Node::Str(s)) if s == id)).and_then(|r| r.get("Reference")) {
            Some(Node::U64(h)) => Ok(*h),
            _ => Err(E::Msg(format!("gate scene: no reference to {id}"))),
        })
        .collect()
}

fn names_for<'a>(ys: &Byml, yd: &Byml, raws: &'a [&'a [u8]], id: u8, plan: &Plan) -> Names<'a> {
    let mut used: Vec<u64> = hashes(ys);
    used.extend(hashes(yd));
    let mut taken: Vec<String> = plan.guards.clone();
    taken.extend(plan.hands.iter().cloned());
    taken.push(plan.area.clone());
    taken.extend(plan.counters.iter().map(|c| c.1.clone()));
    Names { raws, seed: format!("{SEED} gate {id:02}"), taken, used }
}

fn join(ys: &mut Byml, plan: &Plan, lock: &Scene, other: &Scene) -> Res<(Vec<u64>, Vec<u64>)> {
    let groups: &mut Vec<Node> = list(ys, "AiGroups")?;
    let grp: &mut Node = groups.iter_mut().find(|x| matches!(x.get("Logic"), Some(Node::Str(m)) if *m == plan.module)).ok_or_else(|| E::Msg(format!("gate scene: no group for {}", plan.module)))?;
    let refs: &mut Vec<Node> = grp.get_mut("References").and_then(|r| r.as_arr_mut()).ok_or(E::Format("gate scene: the group has no references"))?;
    refs.extend(lock.refs.iter().cloned());
    refs.extend(other.refs.iter().cloned());
    let foes: Vec<&str> = plan.guards.iter().chain(plan.hands.iter()).map(String::as_str).collect();
    let bars: Vec<&str> = plan.counters.iter().map(|c| c.1.as_str()).collect();
    let out: (Vec<u64>, Vec<u64>) = (hashes_of(refs, &foes)?, hashes_of(refs, &bars)?);
    let all: Vec<u64> = plan_hashes(ys, plan);
    sync_load_groups(ys, &all);
    Ok(out)
}

pub fn place_gate(ys: &mut Byml, yd: &Byml, raws: &[&[u8]], g: &Gate, found: &Found, plan: &Plan) -> Res<(Scene, Scene)> {
    let mut n: Names = names_for(ys, yd, raws, g.id, plan);
    let mid: [f32; 3] = mid_of(&found.guards)?;
    let lock: Scene = place_lock_with(ys, &mut n, mid, turn_from(g, mid) + PI, None, g.cameras.trigger)?;
    let wall: Scene = place_wall_with(ys, &mut n, g.a, g.b, g.spot, None, g.cameras.unlock)?;
    let (foes, barrier): (Vec<u64>, Vec<u64>) = join(ys, plan, &lock, &wall)?;
    let seen: Vec<u64> = [foes, barrier.clone()].concat();
    show(ys, &lock, &seen)?;
    show(ys, &wall, &barrier)?;
    Ok((lock, wall))
}

fn room_of(n: &Node) -> Option<i32> {
    match n.get("Dynamic")?.get(ROOM_KEY)? {
        Node::I32(x) => Some(*x),
        Node::U32(x) => i32::try_from(*x).ok(),
        _ => None,
    }
}

fn in_room(ys: &mut Byml, hs: &[u64], room: i32) -> Res<()> {
    for a in list(ys, "Actors")?.iter_mut().filter(|a| hash_of(a).is_some_and(|h| hs.contains(&h))) {
        match a.get_mut("Dynamic") {
            Some(Node::Map(d)) if !d.iter().any(|(k, _)| k == ROOM_KEY) => d.push((ROOM_KEY.to_string(), Node::I32(room))),
            Some(_) => {}
            None => {
                a.set("Dynamic", Node::Map(vec![(ROOM_KEY.to_string(), Node::I32(room))]));
            }
        }
    }
    Ok(())
}

pub fn place_chest_gate(ys: &mut Byml, yd: &mut Byml, raws: &[&[u8]], id: u8, found: &Found, plan: &Plan, h: u64, cams: ed::GateCameras) -> Res<(Scene, Scene, bool)> {
    let mut n: Names = names_for(ys, yd, raws, id, plan);
    let room: Option<i32> = list(ys, "Actors")?.iter().chain(list(yd, "Actors")?.iter()).find(|a| hash_of(a) == Some(h)).and_then(room_of);
    let (scene, moved): (Scene, bool) = place_chest_with(ys, yd, &mut n, h, room, cams.unlock)?;
    let c: &Node = list(ys, "Actors")?.iter().find(|a| hash_of(a) == Some(h)).ok_or(E::Format("gate scene: the chest vanished"))?;
    let yaw: f32 = facing(vec3(c, "Rotate").unwrap_or([0.0; 3]))?;
    let lock: Scene = place_lock_with(ys, &mut n, mid_of(&found.guards)?, yaw, room, cams.trigger)?;
    let (foes, _): (Vec<u64>, Vec<u64>) = join(ys, plan, &lock, &scene)?;
    show(ys, &lock, &foes)?;
    if let Some(r) = room {
        let mine: Vec<u64> = found.add.iter().filter_map(hash_of).chain(plan_hashes(ys, plan)).filter(|x| *x != h).collect();
        in_room(ys, &mine, r)?;
    }
    Ok((lock, scene, moved))
}

fn plan_hashes(ys: &Byml, plan: &Plan) -> Vec<u64> {
    let groups: &[Node] = ys.root.get("AiGroups").and_then(|a| a.as_arr()).unwrap_or(&[]);
    groups
        .iter()
        .filter(|x| matches!(x.get("Logic"), Some(Node::Str(m)) if *m == plan.module))
        .flat_map(|x| x.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]).iter())
        .filter_map(|r| match r.get("Reference") {
            Some(Node::U64(v)) => Some(*v),
            _ => None,
        })
        .collect()
}

fn bytes(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

pub fn quiet(a: &mut Ainb, seed: &str) -> Res<usize> {
    asc::quiet(a, seed)
}

fn src<'a>(s: Spec<'a>, name: &'a str, from: Option<(usize, i16)>, idle: u32) -> Spec<'a> {
    match from {
        Some((at, out)) => s.linked(BOOL, name, at, out),
        None => s.idle(BOOL, name, bytes(idle)),
    }
}

fn simple(a: &mut Ainb, id: &str, create: Option<(usize, i16)>, delete: Option<(usize, i16)>, respawn: Option<(usize, i16)>) -> Res<usize> {
    let n: Vec<u8> = bytes(a.pool.add(id));
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(NODE, &seed).prop(STR, NAME, n);
    s = src(s, CREATE, create, 1);
    s = src(s, DELETE, delete, 0);
    s = src(s, RESPAWN, respawn, 0);
    s = if delete.is_some() { s.out(BOOL, "Dead") } else { s.spare(BOOL, "Dead") };
    s = s.spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn one_input(a: &mut Ainb, name: &str, seed: &str, from: usize, at: i16) -> Res<usize> {
    asc::one_input(a, name, seed, from, at)
}

fn signal(a: &mut Ainb, s: &Scene, from: (usize, i16), also: &[(usize, u16)], frames: f32) -> Res<Signal> {
    for id in &s.anchors {
        simple(a, id, None, None, None)?;
    }
    let d: usize = asc::delay(a, &format!("{SEED} {} delay", s.request), from.0, from.1, frames)?;
    let mut del_srcs: Vec<(usize, u16)> = Vec::with_capacity(also.len() + 1);
    del_srcs.push((d, 0));
    del_srcs.extend_from_slice(also);
    let q: usize = asc::one_shot_requester(a, &s.request, &format!("{SEED} {}", s.request), from, &del_srcs, true)?;
    let mut srcs: Vec<(usize, u16)> = vec![(q, EVENT_BOOL as u16), (d, 0)];
    srcs.extend_from_slice(also);
    let either: usize = multi_node(a, OR, &format!("{SEED} {} either", s.request), &srcs)?;
    let latch: usize = one_input(a, LATCH, &format!("{SEED} {} latch", s.request), either, 1)?;
    Ok(Signal { request: q, latch })
}

pub fn lock(a: &mut Ainb, s: &Scene, enter: (usize, i16), also: &[(usize, u16)]) -> Res<Signal> {
    signal(a, s, enter, also, LOCK_FRAMES)
}

pub fn open(a: &mut Ainb, s: &Scene, win: (usize, i16), also: &[(usize, u16)]) -> Res<Signal> {
    signal(a, s, win, also, OPEN_FRAMES)
}

pub fn reveal_chest(a: &mut Ainb, s: &Scene, open: Signal, prior: &[(usize, u16)]) -> Res<usize> {
    let chest: &str = s.chest.as_deref().ok_or(E::Format("gate scene: the scene has no chest"))?;
    let mut here: Vec<(usize, u16)> = vec![(open.latch, 1)];
    here.extend_from_slice(prior);
    let present: usize = multi_node(a, OR, &format!("{SEED} {chest} present"), &here)?;
    let n: Vec<u8> = bytes(a.pool.add(chest));
    let seed_t: String = format!("{SEED} {chest} chest");
    let mut t: Spec = Spec::node(CHEST_NODE, &seed_t)
        .prop(STR, NAME, n)
        .idle(BOOL, "isRepeatContents", bytes(0))
        .linked(BOOL, "isSpawnAct", open.request, EVENT_BOOL)
        .linked(BOOL, CREATE, present, 1)
        .idle(BOOL, DELETE, bytes(0))
        .idle(BOOL, RESPAWN, bytes(0))
        .idle(BOOL, "SealAttentionSender", bytes(0))
        .idle(BOOL, "Unlock", bytes(1))
        .spare(BOOL, "CloseState")
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .spare(BOOL, "OpenState");
    t.role = QUERY;
    a.add_node(&t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Input};
    use crate::gates::build::{makes, stage, table, GRAPH, SHARED};
    use crate::gates::locks::enemies::{place, resolve};
    use crate::gerudo_card::bool_node;
    use crate::pot_slice::twin::place::assert_aigroup_load_groups;
    use crate::romfs::Romfs;
    use crate::staging::Out;

    const ZR_CHEST: u64 = 8838426083116998768;
    const ZR_MAP: &str = "ZoraRiver_Child";

    fn dump() -> Option<std::path::PathBuf> {
        let w: String = std::env::var("OOTRR_TESTS").ok()?;
        if !w.split(',').any(|x| matches!(x.trim(), "difficulty" | "all")) {
            return None;
        }
        std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)
    }

    fn empty() -> Byml {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(Vec::new())), ("AiGroups".to_string(), Node::Arr(Vec::new()))]), version: 7, big: false }
    }

    fn names(raws: &'static [&'static [u8]]) -> Names<'static> {
        Names { raws, seed: format!("{SEED} test"), taken: Vec::new(), used: Vec::new() }
    }

    fn acts(y: &Byml) -> &[Node] {
        y.root.get("Actors").and_then(|a| a.as_arr()).unwrap()
    }

    fn named<'a>(y: &'a Byml, name: &str) -> Vec<&'a Node> {
        acts(y).iter().filter(|a| text(a, "Name") == name).collect()
    }

    fn dsts(n: &Node) -> Vec<u64> {
        n.get("Links").and_then(|l| l.as_arr()).unwrap().iter().map(|l| match l.get("Dst") {
            Some(Node::U64(v)) => *v,
            _ => 0,
        }).collect()
    }

    fn event_of(n: &Node) -> &str {
        n.get("Dynamic").and_then(|d| d.get(REQUEST_KEY)).and_then(|v| v.as_str()).unwrap_or("")
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
    }

    fn ahead(at: [f32; 3], rot: [f32; 3], off: [f32; 3]) -> [f32; 3] {
        let (s, c): (f32, f32) = facing(rot).unwrap().sin_cos();
        [at[0] + off[0] * c + off[2] * s, at[1] + off[1], at[2] - off[0] * s + off[2] * c]
    }

    fn lock_case(yaw: f32) {
        let mut y: Byml = empty();
        let mut n: Names = names(&[]);
        let mid: [f32; 3] = [-64.05, 98.71, -14.09];
        let s: Scene = place_lock(&mut y, &mut n, mid, yaw, None).unwrap();
        assert_eq!(acts(&y).len(), 7);
        assert_eq!(s.anchors.len(), 6);
        assert_eq!(s.refs.len(), 7);
        let reqs: Vec<&Node> = acts(&y).iter().filter(|a| text(a, "Gyaml") == REQUEST).collect();
        assert_eq!(reqs.len(), 1);
        assert_eq!(event_of(reqs[0]), LOCK_EVENT);
        let mut linked: Vec<u64> = dsts(reqs[0]);
        linked.sort();
        let mut hs: Vec<u64> = s.hashes[1..].to_vec();
        hs.sort();
        assert_eq!(linked, hs);
        for j in JUDGES {
            let a: Vec<&Node> = named(&y, j);
            assert_eq!(a.len(), 1, "{j}");
            let at: [f32; 3] = vec3(a[0], "Translate").unwrap();
            let rot: [f32; 3] = vec3(a[0], "Rotate").unwrap();
            assert!(((at[0] - mid[0]).hypot(at[2] - mid[2]) - JUDGE_REACH).abs() < 1e-3, "{j}");
            assert!(close(ahead(at, rot, [0.0, 0.5, -JUDGE_REACH]), [mid[0], mid[1] + 0.5, mid[2]]), "{j} looks at {:?}", ahead(at, rot, [0.0, 0.5, -JUDGE_REACH]));
        }
        for c in CENTRES {
            let a: Vec<&Node> = named(&y, c);
            assert_eq!(a.len(), 1, "{c}");
            assert!(close(vec3(a[0], "Translate").unwrap(), mid), "{c}");
        }
        let mut u: Vec<u64> = acts(&y).iter().filter_map(hash_of).collect();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), 7);
    }

    #[test]
    fn lock_scene_judges_look_at_the_middle_of_the_guards() {
        lock_case(0.5);
        lock_case(2.8);
        lock_case(-2.1);
    }

    #[test]
    fn shown_actors_are_linked_from_the_request_and_a_missing_one_is_refused() {
        let mut y: Byml = empty();
        let mut n: Names = names(&[]);
        let mid: [f32; 3] = [-64.05, 98.71, -14.09];
        let s: Scene = place_lock(&mut y, &mut n, mid, 0.5, None).unwrap();
        for h in [11, 12] {
            list(&mut y, "Actors").unwrap().push(actor("Enemy_Lizalfos", h, mid, euler(0.0, 0.0)));
        }
        assert!(show(&mut y, &s, &[11, 13]).is_err());
        show(&mut y, &s, &[11, 12]).unwrap();
        let req: &Node = acts(&y).iter().find(|a| text(a, "Gyaml") == REQUEST).unwrap();
        assert_eq!(dsts(req), [&s.hashes[1..], &[11, 12]].concat());
    }

    #[test]
    fn wall_scene_anchor_sits_mid_wall_facing_the_guards_side() {
        let mut y: Byml = empty();
        let mut n: Names = names(&[]);
        let (a, b): ([f32; 3], [f32; 3]) = ([-60.62, 100.11, -8.67], [-64.0, 99.85, -7.09]);
        let side: [f32; 3] = [-64.05, 98.71, -14.09];
        let s: Scene = place_wall(&mut y, &mut n, a, b, side, None).unwrap();
        assert_eq!(acts(&y).len(), 2);
        assert_eq!(s.anchors.len(), 1);
        let p: Vec<&Node> = named(&y, WALL_SPOT);
        assert_eq!(p.len(), 1);
        let at: [f32; 3] = vec3(p[0], "Translate").unwrap();
        assert!(close(at, wall_mid(a, b)), "{at:?}");
        let yaw: f32 = facing(vec3(p[0], "Rotate").unwrap()).unwrap();
        assert!((side[0] - at[0]) * yaw.sin() + (side[2] - at[2]) * yaw.cos() > 0.0);
        let wall: [f32; 2] = [b[0] - a[0], b[2] - a[2]];
        assert!((wall[0] * yaw.sin() + wall[1] * yaw.cos()).abs() < 1e-3);
        let req: &Node = acts(&y).iter().find(|x| text(x, "Gyaml") == REQUEST).unwrap();
        assert_eq!(event_of(req), WALL_EVENT);
        assert_eq!(dsts(req), vec![s.hashes[1]]);
        assert!(close(vec3(req, "Translate").unwrap(), at));
    }

    #[test]
    fn feat_a_chest_tilted_up_to_six_degrees_faces_its_true_way_and_more_is_refused() {
        let real: [([f32; 3], f32); 6] = [
            ([-0.0060651447, 0.7071709, -0.01454606], 0.7072),
            ([-3.1166263, 0.7975517, 3.14157], PI - 0.7976),
            ([1.1151291, -1.56621, -1.1930488], -1.569),
            ([-0.051369347, 0.063955165, -0.027793322], 0.0654),
            ([0.066244036, -0.8881701, -0.023102194], -0.889),
            ([-3.1165993, -0.5987117, 3.1415734], wrap(PI + 0.5987)),
        ];
        for (r, want) in real {
            let got: f32 = facing(r).unwrap_or(f32::NAN);
            println!("TILT {r:?}: yaw {got}, want {want}");
            assert!((wrap(got - want)).abs() < 0.005, "{r:?}: yaw {got}, want {want}");
        }
        assert!(facing([0.0, 0.5, MAX_TILT_DEG.to_radians() - 0.002]).is_ok());
        assert!(facing([0.0, 0.5, MAX_TILT_DEG.to_radians() + 0.002]).is_err());
    }

    #[test]
    fn a_flipped_rotation_reads_as_its_true_facing() {
        let yaw: f32 = facing([PI, 0.349, -PI]).unwrap();
        assert!((yaw.to_degrees() - 160.0).abs() < 0.1, "{}", yaw.to_degrees());
        assert!((facing([0.0, 0.349, 0.0]).unwrap() - 0.349).abs() < 1e-6);
        assert!(facing([0.3, 0.0, 0.0]).is_err());
        let v: [f32; 3] = view_of([0.0; 3], yaw);
        assert!(v[2] < 0.0 && v[0] > 0.0);
        let r: [f32; 3] = euler(VIEW_PITCH, yaw);
        assert!((facing([r[0] - VIEW_PITCH, r[1], r[2]]).unwrap() - yaw).abs() < 1e-3);
    }

    #[test]
    fn chest_scene_on_the_zora_river_grotto_chest_points_ahead_of_it() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let file = |kind: &str| -> String { format!("Banc/ZoraRiver/{ZR_MAP}_{kind}.bcett.byml.zs") };
        let zs_s: Vec<u8> = rf.read(&file("Static")).unwrap();
        let zs_d: Vec<u8> = rf.read(&file("Dynamic")).unwrap();
        let raw_s: Vec<u8> = rf.zs.decompress(&zs_s).unwrap();
        let raw_d: Vec<u8> = rf.zs.decompress(&zs_d).unwrap();
        let mut ys: Byml = Byml::parse(&raw_s).unwrap();
        let mut yd: Byml = Byml::parse(&raw_d).unwrap();
        let (s0, d0): (usize, usize) = (acts(&ys).len(), acts(&yd).len());
        let raws: [&[u8]; 2] = [&raw_s, &raw_d];
        let mut n: Names = Names { raws: &raws, seed: format!("{SEED} test"), taken: Vec::new(), used: Vec::new() };
        let (s, moved): (Scene, bool) = place_chest(&mut ys, &mut yd, &mut n, ZR_CHEST, None).unwrap();
        assert!(moved);
        assert_eq!((acts(&ys).len(), acts(&yd).len()), (s0 + 4, d0 - 1));
        let c: &Node = acts(&ys).iter().find(|a| hash_of(a) == Some(ZR_CHEST)).unwrap();
        assert_eq!(text(c, "Gyaml"), "Obj_TBox_A_01_NoBake");
        let at: [f32; 3] = vec3(c, "Translate").unwrap();
        let rot: [f32; 3] = vec3(c, "Rotate").unwrap();
        assert!(close(at, [-16.722, 74.929, 29.726]), "{at:?}");
        let yaw: f32 = facing(rot).unwrap();
        assert!((yaw.to_degrees() - 160.0).abs() < 0.5, "{}", yaw.to_degrees());
        let spot: Vec<&Node> = named(&ys, CHEST_SPOT);
        let view: Vec<&Node> = named(&ys, CHEST_VIEW);
        assert_eq!((spot.len(), view.len()), (1, 1));
        assert!(close(vec3(spot[0], "Translate").unwrap(), at));
        assert_eq!(vec3(spot[0], "Rotate").unwrap(), rot);
        let v: [f32; 3] = vec3(view[0], "Translate").unwrap();
        assert!(close(v, ahead(at, rot, [0.0, VIEW_UP, VIEW_AHEAD])), "{v:?}");
        assert!((v[0] - at[0]) * yaw.sin() + (v[2] - at[2]) * yaw.cos() > 2.7);
        let vr: [f32; 3] = vec3(view[0], "Rotate").unwrap();
        assert!((wrap(vr[1]) - wrap(PI - yaw)).abs() < 1e-3 && (wrap(vr[2]).abs() - PI).abs() < 1e-3, "{vr:?}");
        let req: &Node = acts(&ys).iter().find(|a| hash_of(a) == Some(s.hashes[0])).unwrap();
        assert_eq!(text(req, "Gyaml"), REQUEST);
        assert_eq!(event_of(req), CHEST_EVENT);
        let mut linked: Vec<u64> = dsts(req);
        linked.sort();
        let mut want: Vec<u64> = s.hashes[1..].to_vec();
        want.sort();
        assert_eq!(linked, want);
        assert!(want.contains(&ZR_CHEST));
        assert!(s.chest.as_deref().is_some_and(|id| id.starts_with("Obj_TBox_A_01_NoBake_")));
        let back: Byml = Byml::parse(&ys.write().unwrap()).unwrap();
        assert_eq!(back.root, ys.root);
        let mut again: Byml = Byml::parse(&raw_s).unwrap();
        let mut again_d: Byml = Byml::parse(&raw_d).unwrap();
        assert!(take_chest(&mut again, &mut again_d, ZR_CHEST).unwrap());
        assert!(!take_chest(&mut again, &mut again_d, ZR_CHEST).unwrap());
    }

    fn assert_gate_loads_as_one(g: &Gate) {
        let mut y: Byml = empty();
        for k in SHARED {
            y.root.set(k, Node::Arr(Vec::new()));
        }
        let mut yd: Byml = empty();
        let found: Found = resolve(&y, &mut yd, &[], g).unwrap().unwrap();
        let plan: Plan = place(&mut y, &[], g, &found).unwrap();
        match g.target.chest() {
            Some(h) => {
                list(&mut yd, "Actors").unwrap().push(actor("Obj_TBox_A_01", h, g.spot, euler(0.0, 0.0)));
                place_chest_gate(&mut y, &mut yd, &[], g.id, &found, &plan, h, g.cameras).unwrap();
            }
            None => {
                place_gate(&mut y, &yd, &[], g, &found, &plan).unwrap();
            }
        }
        println!("gate {}: {} actors in its logic group", g.id, plan_hashes(&y, &plan).len());
        assert_aigroup_load_groups(&y);
        for k in SHARED {
            let sizes: Vec<usize> = y.root.get(k).unwrap().as_arr().unwrap().iter().map(|l| l.as_arr().unwrap().len()).collect();
            assert_eq!(sizes, vec![plan_hashes(&y, &plan).len()], "gate {}: {k}", g.id);
        }
    }

    #[test]
    fn bug_aigroup_load_groups_wall_gate_scenes_load_with_their_guards() {
        let mine: Vec<&Gate> = table().unwrap().iter().filter(|g| makes(g) && g.target.chest().is_none()).collect();
        assert!(!mine.is_empty());
        mine.into_iter().for_each(assert_gate_loads_as_one);
    }

    #[test]
    fn bug_aigroup_load_groups_chest_gate_scenes_and_chest_load_with_their_guards() {
        let mine: Vec<&Gate> = table().unwrap().iter().filter(|g| makes(g) && g.target.chest().is_some()).collect();
        assert!(!mine.is_empty());
        mine.into_iter().for_each(assert_gate_loads_as_one);
    }

    #[test]
    fn bug_aigroup_load_groups_game_maps_load_every_gate_as_one() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &|_| None, table().unwrap()).unwrap();
        let maps: Vec<&Out> = outs.iter().filter(|o| o.path.ends_with("_Static.bcett.byml.zs")).collect();
        assert!(!maps.is_empty());
        for o in maps {
            let y: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            println!("{}", o.path);
            assert_aigroup_load_groups(&y);
        }
    }

    fn multi_of(a: &Ainb, i: usize) -> Vec<(usize, u16)> {
        let x: Input = a.input(BOOL, a.find_in(i, BOOL, "BoolMulti").unwrap()).unwrap();
        let start: usize = (-100 - i32::from(x.src)) as usize;
        (0..x.plug as usize)
            .map(|k| {
                let o: usize = (start + k) * 8;
                (u16::from_le_bytes([a.multi[o], a.multi[o + 1]]) as usize, u16::from_le_bytes([a.multi[o + 2], a.multi[o + 3]]))
            })
            .collect()
    }

    fn link_of(a: &Ainb, i: usize, name: &str) -> (usize, i16) {
        let x: Input = a.input(BOOL, a.find_in(i, BOOL, name).unwrap()).unwrap();
        (x.src as usize, x.plug)
    }

    fn check_signal(a: &Ainb, s: &Scene, g: Signal, from: (usize, i16), frames: f32) {
        assert_eq!(a.el_name(g.latch), LATCH);
        assert_eq!(a.el_name(g.request), REQUEST_NODE);
        assert_eq!(a.prop_str(g.request, NAME), Some(s.request.as_str()));
        assert!(asc::check_one_shot_requester(a, g.request).is_empty(), "{:?}", asc::check_one_shot_requester(a, g.request));
        let (trig_latch, tp): (usize, i16) = link_of(a, g.request, "EventRequestTrigger");
        assert_eq!((a.el_name(trig_latch), tp), (LATCH, 1));
        assert_eq!(link_of(a, trig_latch, "BoolMulti"), from);
        let (either, plug): (usize, i16) = link_of(a, g.latch, "BoolMulti");
        assert_eq!((a.el_name(either), plug), (OR, 1));
        let ins: Vec<(usize, u16)> = multi_of(a, either);
        assert_eq!(ins.len(), 2);
        assert_eq!(ins[0], (g.request, EVENT_BOOL as u16));
        let d: usize = ins[1].0;
        assert_eq!((a.el_name(d), ins[1].1), (DELAY, 0));
        assert_eq!(link_of(a, d, "Bool"), from);
        let f: Input = a.input(F32, a.find_in(d, F32, "Frame").unwrap()).unwrap();
        assert_eq!(f32::from_le_bytes([f.val[0], f.val[1], f.val[2], f.val[3]]), frames);
        for id in &s.anchors {
            assert_eq!((0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id.as_str()) && a.el_name(i) == NODE).count(), 1, "{id}");
        }
    }

    #[test]
    fn lock_and_open_latch_their_scene_or_their_frame_limit_and_pass_audit() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_TESTS=difficulty and OOTRR_ROMFS");
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&raw).unwrap();
        let base: usize = a.els.len();
        let mut y: Byml = empty();
        let mut yd: Byml = empty();
        let mut n: Names = names(&[]);
        let ls: Scene = place_lock(&mut y, &mut n, [0.0, 0.0, 0.0], 0.3, None).unwrap();
        let ws: Scene = place_wall(&mut y, &mut n, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [2.0, 0.0, 5.0], None).unwrap();
        let mut chest: Node = actor("Obj_TBox_A_01", 77, [1.0, 0.0, 1.0], [PI, 0.349, -PI]);
        chest.set("Name", Node::Str("c".to_string()));
        list(&mut yd, "Actors").unwrap().push(chest);
        let (cs, _): (Scene, bool) = place_chest(&mut y, &mut yd, &mut n, 77, None).unwrap();
        let enter: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Kokiri", "gate scene test enter").unwrap();
        let win: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Master", "gate scene test win").unwrap();
        let beaten: usize = bool_node(&mut a, "IsGet.Weapon_Sword_Biggoron", "gate scene test beaten").unwrap();
        let l: Signal = lock(&mut a, &ls, (enter, 0), &[]).unwrap();
        let w: Signal = open(&mut a, &ws, (win, 0), &[]).unwrap();
        let c: Signal = open(&mut a, &cs, (win, 0), &[]).unwrap();
        let t: usize = reveal_chest(&mut a, &cs, c, &[(beaten, 0)]).unwrap();
        assert!(reveal_chest(&mut a, &ls, l, &[]).is_err());
        check_signal(&a, &ls, l, (enter, 0), LOCK_FRAMES);
        check_signal(&a, &ws, w, (win, 0), OPEN_FRAMES);
        check_signal(&a, &cs, c, (win, 0), OPEN_FRAMES);
        assert_eq!(a.el_name(t), CHEST_NODE);
        assert_eq!(a.prop_str(t, NAME), cs.chest.as_deref());
        assert_eq!(link_of(&a, t, "isSpawnAct"), (c.request, EVENT_BOOL));
        let (present, plug): (usize, i16) = link_of(&a, t, CREATE);
        assert_eq!((a.el_name(present), plug), (OR, 1));
        assert_eq!(multi_of(&a, present), vec![(c.latch, 1), (beaten, 0)]);
        assert!(a.els.len() > base);
        let bad: Vec<String> = audit(&a);
        assert!(bad.is_empty(), "{bad:?}");
        let back: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        assert_eq!(back.els.len(), a.els.len());
        assert!(audit(&back).is_empty());
        check_signal(&back, &ls, l, (enter, 0), LOCK_FRAMES);
    }
}
