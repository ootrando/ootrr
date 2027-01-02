use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{rows, tags};
use crate::error::{Error as E, Res};
use crate::gates::build::*;
use crate::gates::scene::Scene;
use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
use crate::pickup_pack::tag::{Table, TAG};
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const COUNTER_NODE: &str = "ActorLogicEnemyCounter";
pub const FINISH: &str = "Finish";
pub const BARRIER: &str = "Obj_EnemyCounter_A_08";
pub const SOUL_BARRIER: &str = "Obj_EnemyCounter_Soul";
pub const BARRIER_PACK: &str = "Pack/Actor/Obj_EnemyCounter_A_08.pack.zs";
pub const SOUL_PACK: &str = "Pack/Actor/Obj_EnemyCounter_Soul.pack.zs";
pub const SOUL_AI: &str = "AI/Obj_EnemyCounter_Soul.root.ainb";
pub(crate) const COUNTER_AI: &str = "AI/Obj_EnemyCounter_A_01.root.ainb";
pub(crate) const COUNTER_AI_INFO: &str = "AI/AIInfo/Obj_EnemyCounter_A_01.engine__actor__AIInfo.bgyml";
pub const SOUL_AI_INFO: &str = "AI/AIInfo/Obj_EnemyCounter_Soul.engine__actor__AIInfo.bgyml";
#[cfg(test)]
pub(crate) const SOUL_PARAM: &str = "Actor/Obj_EnemyCounter_Soul.engine__actor__ActorParam.bgyml";
pub(crate) const AI_INFO_REF: &str = "AIInfoRef";
pub(crate) const ROOT_AI_REF: &str = "RootAIRef";
pub(crate) const SOUL_ROOT_REF: &str = "Work/AI/Root/Obj_EnemyCounter_Soul.root.ain";
pub(crate) const SOUL_AI_TITLE: &str = "Obj_EnemyCounter_Soul.root";
pub const WIDTH: f32 = 4.0;
pub const MARGIN: f32 = 0.0;
pub const RADIUS: f32 = 10.0;
pub const HEIGHT: f32 = 8.0;
pub const BARRIER_HALF: f32 = 1.0;
pub const INSET: f32 = 1.0;
pub const LEAST: f32 = 2.0;
pub const SMALLEST: f32 = 0.5;
pub const SAVED_KIND: &str = "Gate";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoulBarrier {
    pub base: &'static str,
    pub name: &'static str,
    pub base_pack: &'static str,
    pub soul_pack: &'static str,
}

pub const SOUL_BARRIERS: &[SoulBarrier] = &[
    SoulBarrier { base: BARRIER, name: SOUL_BARRIER, base_pack: BARRIER_PACK, soul_pack: SOUL_PACK },
    SoulBarrier { base: "Obj_EnemyCounter_A_06", name: "Obj_EnemyCounter_Soul_06", base_pack: "Pack/Actor/Obj_EnemyCounter_A_06.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_06.pack.zs" },
    SoulBarrier { base: "Obj_EnemyCounter_A_01", name: "Obj_EnemyCounter_Soul_01", base_pack: "Pack/Actor/Obj_EnemyCounter_A_01.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_01.pack.zs" },
    SoulBarrier { base: "Obj_EnemyCounter_A_05", name: "Obj_EnemyCounter_Soul_05", base_pack: "Pack/Actor/Obj_EnemyCounter_A_05.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_05.pack.zs" },
    SoulBarrier { base: "Obj_EnemyCounter_A_09", name: "Obj_EnemyCounter_Soul_09", base_pack: "Pack/Actor/Obj_EnemyCounter_A_09.pack.zs", soul_pack: "Pack/Actor/Obj_EnemyCounter_Soul_09.pack.zs" },
];

pub fn soul_barrier_of(base: &str) -> Option<&'static SoulBarrier> {
    SOUL_BARRIERS.iter().find(|v| v.base == base)
}

pub fn mid(g: &Gate) -> [f32; 3] {
    wall_mid(g.a, g.b)
}

pub fn span(g: &Gate) -> f32 {
    (g.b[0] - g.a[0]).hypot(g.b[2] - g.a[2])
}

pub fn yaw(g: &Gate) -> f32 {
    wall_yaw(g.a, g.b, g.spot)
}

pub fn faces_guards(g: &Gate) -> bool {
    let m: [f32; 3] = mid(g);
    let y: f32 = yaw(g);
    (g.spot[0] - m[0]) * y.sin() + (g.spot[2] - m[2]) * y.cos() > 0.0
}

pub fn walls(g: &Gate) -> Vec<([f32; 3], [f32; 3])> {
    if g.target.chest().is_some() {
        return Vec::new();
    }
    std::iter::once((g.a, g.b)).chain(g.also.iter().copied()).collect()
}

pub fn wall_yaw(a: [f32; 3], b: [f32; 3], spot: [f32; 3]) -> f32 {
    let t: f32 = (-(b[2] - a[2])).atan2(b[0] - a[0]);
    let m: [f32; 3] = wall_mid(a, b);
    let toward: f32 = (spot[0] - m[0]) * t.sin() + (spot[2] - m[2]) * t.cos();
    if toward < 0.0 {
        t + std::f32::consts::PI
    } else {
        t
    }
}

pub fn wall_count(a: [f32; 3], b: [f32; 3]) -> usize {
    (((b[0] - a[0]).hypot(b[2] - a[2]) + 2.0 * MARGIN) / WIDTH).ceil().max(1.0) as usize
}

pub fn wall_mid(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
    if len <= 1e-6 {
        return a;
    }
    let half: f32 = wall_count(a, b) as f32 * WIDTH / 2.0;
    [a[0] + (b[0] - a[0]) / len * half, a[1], a[2] + (b[2] - a[2]) / len * half]
}

pub fn wall_pieces(a: [f32; 3], b: [f32; 3], sink: f32) -> Vec<[f32; 3]> {
    let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
    let d: [f32; 2] = if len > 1e-6 { [(b[0] - a[0]) / len, (b[2] - a[2]) / len] } else { [1.0, 0.0] };
    let n: usize = wall_count(a, b);
    let y: f32 = a[1] - sink;
    (0..n)
        .map(|i| {
            let off: f32 = (i as f32 + 0.5) * WIDTH;
            [a[0] + d[0] * off, y, a[2] + d[1] * off]
        })
        .collect()
}

pub fn count(g: &Gate) -> usize {
    walls(g).iter().map(|(a, b)| wall_count(*a, *b)).sum()
}

pub fn pieces(g: &Gate) -> Vec<([f32; 3], f32)> {
    let mut out: Vec<([f32; 3], f32)> = Vec::new();
    for (a, b) in walls(g) {
        let y: f32 = wall_yaw(a, b, g.spot);
        out.extend(wall_pieces(a, b, g.sink).into_iter().map(|p| (p, y)));
    }
    out
}

pub fn wall_side(a: [f32; 3], b: [f32; 3], spot: [f32; 3]) -> ([f32; 2], f32) {
    let len: f32 = (b[0] - a[0]).hypot(b[2] - a[2]);
    let mut n: [f32; 2] = [-(b[2] - a[2]) / len, (b[0] - a[0]) / len];
    let mut d: f32 = n[0] * (spot[0] - a[0]) + n[1] * (spot[2] - a[2]);
    if d < 0.0 {
        n = [-n[0], -n[1]];
        d = -d;
    }
    (n, d)
}

pub fn zone_room(a: [f32; 3], b: [f32; 3], spot: [f32; 3], c: [f32; 2], h: [f32; 2], yaw: f32) -> f32 {
    let (n, _): ([f32; 2], f32) = wall_side(a, b, spot);
    let (s, k): (f32, f32) = yaw.sin_cos();
    let u: f32 = (n[0] * k - n[1] * s).abs();
    let v: f32 = (n[0] * s + n[1] * k).abs();
    n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - u * h[0] - v * h[1]
}

pub fn is_clear(room: f32) -> bool {
    room >= INSET - 1e-3
}

pub fn clear(g: &Gate, c: [f32; 2], h: [f32; 2]) -> bool {
    walls(g).iter().all(|(a, b)| is_clear(zone_room(*a, *b, g.spot, c, h, 0.0)))
}

pub fn area_box(g: &Gate) -> ([f32; 2], [f32; 2]) {
    let (c, h): ([f32; 2], [f32; 2]) = area_fit(g, LEAST);
    if clear(g, c, h) {
        (c, h)
    } else {
        area_fit(g, SMALLEST)
    }
}

pub fn area_fit(g: &Gate, least: f32) -> ([f32; 2], [f32; 2]) {
    let mut c: [f32; 2] = [g.spot[0], g.spot[2]];
    let mut h: [f32; 2] = [g.radius, g.radius];
    for _ in 0..3 {
        for (a, b) in walls(g) {
            let (n, _): ([f32; 2], f32) = wall_side(a, b, g.spot);
            let (first, second): (usize, usize) = if n[0].abs() >= n[1].abs() { (0, 1) } else { (1, 0) };
            let room: f32 = n[0] * (c[0] - a[0]) + n[1] * (c[1] - a[2]) - INSET;
            if n[first].abs() * h[first] + n[second].abs() * h[second] > room {
                h[first] = ((room - n[second].abs() * h[second]) / n[first].abs()).clamp(least, h[first]);
            }
            if n[first].abs() * h[first] + n[second].abs() * h[second] > room {
                h[second] = ((room - n[first].abs() * h[first]) / n[second].abs().max(1e-3)).clamp(least, h[second]);
            }
            let short: f32 = n[0].abs() * h[0] + n[1].abs() * h[1] - room;
            if short > 0.0 {
                c = [c[0] + n[0] * short, c[1] + n[1] * short];
            }
        }
    }
    (c, h)
}

pub fn area_half(g: &Gate) -> [f32; 2] {
    area_box(g).1
}

pub fn area_at(g: &Gate) -> [f32; 3] {
    if let Some((c, _, _)) = g.zone {
        return c;
    }
    let c: [f32; 2] = area_box(g).0;
    [c[0], g.spot[1] - 1.0, c[1]]
}

pub fn area_size(g: &Gate) -> [f32; 3] {
    if let Some((_, s, _)) = g.zone {
        return s;
    }
    let h: [f32; 2] = area_half(g);
    [h[0], HEIGHT, h[1]]
}

pub fn area_yaw(g: &Gate) -> f32 {
    match g.zone {
        Some((_, _, y)) => y,
        None => 0.0,
    }
}

pub fn approach(g: &Gate, back: f32) -> [f32; 3] {
    let m: [f32; 3] = mid(g);
    let d: f32 = (g.spot[0] - m[0]).hypot(g.spot[2] - m[2]);
    [g.spot[0] + (g.spot[0] - m[0]) / d * back, g.spot[1], g.spot[2] + (g.spot[2] - m[2]) / d * back]
}

pub(crate) fn barrier_node(a: &mut Ainb, id: &str, finish: (usize, i16), create: usize, delete: Option<usize>) -> Res<usize> {
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let n: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(COUNTER_NODE, &seed).prop(STR, NAME, n).constant(INT, "MaxNum", zero.clone()).linked(BOOL, FINISH, finish.0, finish.1).linked(BOOL, CREATE, create, 1);
    s = match delete {
        Some(b) => s.linked(BOOL, DELETE, b, 1),
        None => s.idle(BOOL, DELETE, zero.clone()),
    };
    s = s.idle(BOOL, RESPAWN, zero).spare(INT, "EnemyRemain").spare(BOOL, "AllDestroyed").spare(BOOL, "Dead").spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn wire_gate(a: &mut Ainb, p: &Plan, flag: &str, lock: &Scene, wall: &Scene) -> Res<usize> {
    fresh_ids(a, p)?;
    let base: usize = a.els.len();
    let f: Fight = fight(a, p, flag, lock, wall)?;
    for (_, id) in &p.counters {
        barrier_node(a, id, (f.open.latch, 1), f.lock, Some(f.before))?;
    }
    checked(a)?;
    Ok(a.els.len() - base)
}

pub fn pack_peer(path: &str) -> Option<String> {
    SOUL_BARRIERS.iter().find(|v| v.soul_pack == path).map(|v| v.base_pack.to_string())
}

pub(crate) fn read_zs(rf: &mut Romfs, have: Have, p: &str) -> Res<(Vec<u8>, Option<u32>)> {
    let z: Vec<u8> = source(rf, have, p)?;
    let dict: Option<u32> = zs::dict_of(&z);
    Ok((rf.zs.decompress(&z)?, dict))
}

pub(crate) fn soul_actor_param_for(base: &str) -> Res<Vec<u8>> {
    let parent: String = format!("Work/Actor/{base}.engine__actor__ActorParam.gyml");
    let inner: Node = Node::Map(vec![(AI_INFO_REF.to_string(), Node::Str(format!("?{SOUL_AI_INFO}")))]);
    Byml { root: Node::Map(vec![("$parent".to_string(), Node::Str(parent)), ("Components".to_string(), inner)]), version: 7, big: false }.write()
}

pub(crate) fn soul_ai_info() -> Res<Vec<u8>> {
    Byml { root: Node::Map(vec![(ROOT_AI_REF.to_string(), Node::Str(SOUL_ROOT_REF.to_string()))]), version: 7, big: false }.write()
}

pub(crate) fn patch_barrier_ai(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let dels: Vec<usize> = a.find_els("OneShotGenericDeleteThisActor");
    let sels: Vec<usize> = dels
        .into_iter()
        .filter_map(|d| a.parent_of(d).ok().map(|(p, _)| p))
        .filter(|&p| a.el_type(p) == 7)
        .collect();
    if sels.len() != 1 {
        return Err(E::Msg(format!("enemy gates: {BARRIER} has {} enter delete selectors instead of 1", sels.len())));
    }
    let sel: usize = sels[0];
    if !a.force_bool(sel, "Input", true)? {
        return Err(E::Format("enemy gates: could not force barrier enter guard to true"));
    }
    let title: u32 = a.pool.add(SOUL_AI_TITLE);
    a.hdr[8..12].copy_from_slice(&title.to_le_bytes());
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy gates: {SOUL_BARRIER} AI failed audit: {}", bad.join(", "))));
    }
    a.write()
}

pub fn stage_soul_barriers(rf: &mut Romfs, have: Have, bases: &[&str]) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    let mut cloned: Vec<(&'static str, &'static str, usize, usize)> = Vec::new();
    for v in SOUL_BARRIERS.iter().filter(|v| bases.contains(&v.base)) {
        if have(v.soul_pack).is_some() {
            continue;
        }
        if rf.has(v.soul_pack)? {
            return Err(E::Msg(format!("enemy gates: the game already ships {}", v.name)));
        }
        let (raw, dict): (Vec<u8>, Option<u32>) = read_zs(rf, have, v.base_pack)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        let param: String = format!("Actor/{}.engine__actor__ActorParam.bgyml", v.name);
        if es.iter().any(|e| e.name == SOUL_AI || e.name == SOUL_AI_INFO || e.name == param) {
            return Err(E::Msg(format!("enemy gates: {} pack already holds {} files", v.base, v.name)));
        }
        let ai_raw: Vec<u8> = es.iter().find(|e| e.name == COUNTER_AI).ok_or_else(|| E::Msg(format!("enemy gates: {} lacks {COUNTER_AI}", v.base)))?.data.clone();
        if !es.iter().any(|e| e.name == COUNTER_AI_INFO) {
            return Err(E::Msg(format!("enemy gates: {} lacks {COUNTER_AI_INFO}", v.base)));
        }
        es.retain(|e| e.name != COUNTER_AI && e.name != COUNTER_AI_INFO);
        es.push(Entry { name: SOUL_AI.to_string(), data: patch_barrier_ai(&ai_raw)? });
        es.push(Entry { name: SOUL_AI_INFO.to_string(), data: soul_ai_info()? });
        es.push(Entry { name: param, data: soul_actor_param_for(v.base)? });
        let new_raw: Vec<u8> = sarc::write(&es)?;
        outs.push(Out { path: v.soul_pack.to_string(), old: 0, new: new_raw.len(), z: zs::compress_raw(&new_raw, dict)? });
        cloned.push((v.base, v.name, raw.len(), new_raw.len()));
    }
    if !cloned.is_empty() {
        outs.extend(clone_many_actor_rsdb(rf, have, &cloned)?);
    }
    Ok(outs)
}

pub(crate) fn stage_barrier_soul_pack(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    stage_soul_barriers(rf, have, &[BARRIER])
}

pub(crate) fn clone_many_actor_rsdb(rf: &mut Romfs, have: Have, items: &[(&str, &str, usize, usize)]) -> Res<Vec<Out>> {
    let (iraw, idict): (Vec<u8>, Option<u32>) = read_zs(rf, have, ACTOR_INFO)?;
    let (graw, gdict): (Vec<u8>, Option<u32>) = read_zs(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tdict): (Vec<u8>, Option<u32>) = read_zs(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    let mut tagged: bool = false;
    for &(base, name, old_pack, new_pack) in items {
        rows(&mut info, &mut game, base, name, old_pack, new_pack)?;
        if !tag.tags_of(base).is_empty() {
            tags(&mut tag, base, name)?;
            tagged = true;
        }
    }
    let iout: Vec<u8> = info.write()?;
    let gout: Vec<u8> = game.write()?;
    let mut outs: Vec<Out> = vec![
        Out { path: ACTOR_INFO.to_string(), old: iraw.len(), new: iout.len(), z: zs::compress_raw(&iout, idict)? },
        Out { path: GAME_ACTOR_INFO.to_string(), old: graw.len(), new: gout.len(), z: zs::compress_raw(&gout, gdict)? },
    ];
    if tagged {
        let tout: Vec<u8> = tag.write()?;
        outs.push(Out { path: TAG.to_string(), old: traw.len(), new: tout.len(), z: zs::compress_raw(&tout, tdict)? });
    }
    Ok(outs)
}

pub(crate) fn clone_actor_rsdb(rf: &mut Romfs, have: Have, base: &str, name: &str, old_pack: usize, new_pack: usize) -> Res<Vec<Out>> {
    clone_many_actor_rsdb(rf, have, &[(base, name, old_pack, new_pack)])
}
