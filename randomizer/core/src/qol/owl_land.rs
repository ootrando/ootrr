use std::f64::consts::PI;

use crate::bfevfl::{Bf, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::fres::path::{along, distance, headings, spline, spun, swung};
use crate::fres::scene::{anchor, poses, views, write_poses, write_views, Pose, View, LOCATOR};
use crate::qol::owl::{member, FOUNTAIN_AT, LAKE_AT, PREFIX, TRAIL_AT, TRUE};
use crate::qol::owl_exit::{base_file, need, read_all, register, rename_inside, renamed, write_all, Twin};
use crate::qol::owl_flight::TOP_SPEED;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const EVENT: &str = "Dm_LakeHrl_0011";

pub const ZORA: &str = "Ootrr_OwlLand_Zora_00";
pub const ZORA_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlLand_Zora_00";
pub const ZORA_LAND_WAYPOINTS: [[f64; 3]; 8] = [
    [105.32, 147.78, -29.64],
    [83.67, 129.61, -36.28],
    [64.0, 113.08, -42.49],
    [42.72, 105.63, -47.61],
    [25.99, 105.33, -50.0],
    [10.66, 111.5, -40.68],
    [-3.94, 121.21, -24.88],
    [-23.47, 136.5, -3.41],
];

pub const LAKE: &str = "Ootrr_OwlLand_Lake_00";
pub const LAKE_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlLand_Lake_00";
pub const LAKE_LAND_WAYPOINTS: [[f64; 3]; 11] = [
    [-43.9, 177.98, 478.82],
    [-62.16, 157.79, 491.93],
    [-100.51, 155.72, 527.51],
    [-127.59, 151.7, 541.69],
    [-213.67, 141.78, 575.3],
    [-278.77, 136.51, 587.12],
    [-288.63, 136.78, 562.06],
    [-290.6, 136.41, 543.95],
    [-289.02, 138.96, 515.35],
    [-270.71, 147.63, 500.04],
    [-244.73, 158.84, 485.22],
];

pub const DMT: &str = "Ootrr_OwlLand_Dmt_00";
pub const DMT_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlLand_Dmt_00";
pub const DMT_LAND_WAYPOINTS: [[f64; 3]; 11] = [
    [-87.27, 110.44, 107.18],
    [-68.66, 112.83, 52.42],
    [-49.09, 123.83, 3.62],
    [-20.0, 128.96, -15.54],
    [34.33, 140.67, -32.53],
    [16.62, 137.99, 6.12],
    [-7.18, 141.58, 10.17],
    [-12.04, 147.18, -7.58],
    [-22.74, 165.35, -17.94],
    [-55.22, 177.38, -49.46],
    [-74.16, 208.97, -83.93],
];

const FLOW: usize = 0;
const LOCATORS: usize = 1;
const CAMERA: usize = 2;
const BASE: usize = 4;
const LINK_SPOT: &str = "Pos_Player";
const OWL_SPOT: &str = "Pos_Kaepora";
const LOCATOR_FILE: &str = "_Dm_Locator/";
const OVER_GROUND: f64 = 0.173;
const REACH: f64 = 36.0;
const GATE: usize = 60;
const SLOW_FROM: usize = 80;
const LEAVE_RAMP: usize = 60;
const STEEP: f64 = 0.6;
const TILT_FROM: f64 = 12.0;
const TILT_OVER: f64 = 36.0;
const TILT_MOST: f64 = 0.4;
const OWL_ABOVE: f64 = 0.35;
const START: &str = "EntryPoint0";
const SCREEN: &str = "UISystemActor";
const DARKEN: &str = "EventEventFadeOut";
const LAST_WAIT: &str = "Event35";
const LAST_WAIT_FRAMES: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub name: &'static str,
    pub map: &'static str,
    pub terrain: &'static str,
    pub at: [f32; 3],
    pub way: &'static [[f64; 3]],
    pub back: f64,
    pub seen: [usize; 2],
}

pub const LANDINGS: [Landing; 3] = [
    Landing { name: ZORA, map: "ZoraFountain_Child", terrain: "ZoraFountain", at: FOUNTAIN_AT, way: &ZORA_LAND_WAYPOINTS, back: 1.0, seen: [144, 297] },
    Landing { name: LAKE, map: "HyruleField_Child", terrain: "HyruleField_02", at: LAKE_AT, way: &LAKE_LAND_WAYPOINTS, back: 1.0, seen: [144, 297] },
    Landing { name: DMT, map: "DeathMountainTrail_Child", terrain: "DeathMountainTrail_01", at: TRAIL_AT, way: &DMT_LAND_WAYPOINTS, back: 3.5, seen: [48, 100] },
];

#[derive(Clone, Debug)]
pub struct Shots {
    pub at: [f64; 3],
    pub owl: Vec<Pose>,
    pub link: Vec<Pose>,
    pub away: Vec<Pose>,
    pub near: Vec<View>,
    pub far: Vec<View>,
}

pub fn paths(e: &str) -> [String; 5] {
    [
        format!("Event/EventFlow/{e}.bfevfl.zs"),
        format!("Model/{e}_Dm_Locator.anim.bfres.zs"),
        format!("CameraAnimation/{e}.camera.bfres.zs"),
        format!("Effect/{e}.Nin_Ounce_NVN2.vsetb.byml.zs"),
        format!("Event/EventSetting/EventSettingComponent/GameEventBaseSetting/{e}.game__event__GameEventBaseSetting.bgyml"),
    ]
}

pub fn sources() -> Vec<String> {
    paths(EVENT).to_vec()
}

pub fn clones() -> Vec<String> {
    LANDINGS.iter().flat_map(|x| paths(x.name)).collect()
}

pub fn size_peer(path: &str) -> Option<String> {
    LANDINGS.iter().find_map(|x| paths(x.name).iter().position(|p| p == path)).map(|i| paths(EVENT)[i].clone())
}

pub fn drop_index(x: &Landing) -> Option<usize> {
    let to: [f64; 3] = x.at.map(f64::from);
    (0..x.way.len()).min_by(|a, b| distance(x.way[*a], to).total_cmp(&distance(x.way[*b], to)))
}

fn length(line: &[[f64; 3]]) -> f64 {
    line.windows(2).map(|w| distance(w[0], w[1])).sum()
}

fn smooth(x: f64) -> f64 {
    let t: f64 = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn steps(len: f64, slow: f64, eased: &[f64]) -> Vec<f64> {
    let held: f64 = eased.iter().map(|e| e * slow).sum();
    let free: f64 = eased.iter().map(|e| 1.0 - e).sum();
    let cruise: f64 = (len - held) / free;
    let mut out: Vec<f64> = vec![0.0];
    let mut s: f64 = 0.0;
    for e in eased {
        s += e * slow + (1.0 - e) * cruise;
        out.push(s);
    }
    out
}

pub fn top_speed(p: &[Pose]) -> f64 {
    p.windows(2).map(|w| distance(w[0].pos, w[1].pos)).fold(0.0, f64::max)
}

fn bearing(from: [f64; 3], to: [f64; 3]) -> f64 {
    (to[0] - from[0]).atan2(to[2] - from[2])
}

pub fn turn(x: &Landing) -> Res<f64> {
    let last: &[f64; 3] = drop_index(x).and_then(|i| i.checked_sub(1)).and_then(|i| x.way.get(i)).ok_or(E::Format("owl land: the path has no approach"))?;
    Ok(bearing(*last, x.at.map(f64::from)) - PI)
}

pub fn facing(x: &Landing) -> Res<f64> {
    match drop_index(x).and_then(|i| x.way.get(i..)) {
        Some([from, to, ..]) => Ok(bearing(*from, *to) - PI),
        _ => Err(E::Format("owl land: the owl has nowhere to fly after the drop")),
    }
}

fn grounded(x: &Landing) -> [f64; 3] {
    let at: [f64; 3] = x.at.map(f64::from);
    [at[0], at[1] + OVER_GROUND, at[2]]
}

fn glide(old: &Shots, x: &Landing, turned: f64) -> Res<Vec<[f64; 3]>> {
    let (Some(k), Some(gate), Some(end)) = (drop_index(x), old.owl.get(GATE), old.owl.last()) else {
        return Err(E::Format("owl land: the game's landing is too short"));
    };
    let ground: [f64; 3] = grounded(x);
    let mut way: Vec<[f64; 3]> = x.way[..k].to_vec();
    way.extend([gate, end].map(|p| swung(p.pos, turned, old.at, ground)));
    let line: Vec<[f64; 3]> = spline(&way);
    let n: usize = old.owl.len() - 1;
    let slow: f64 = distance(old.owl[0].pos, old.owl[1].pos);
    let eased: Vec<f64> = (0..n).map(|i| smooth((i as f64 - SLOW_FROM as f64) / (n - SLOW_FROM) as f64)).collect();
    let skip: f64 = length(&line) - REACH;
    if skip < 0.0 {
        return Err(E::Format("owl land: the approach is too short"));
    }
    let s: Vec<f64> = steps(REACH, slow, &eased).iter().map(|v| skip + v).collect();
    Ok(along(&line, &s))
}

fn climb(old: &Shots, x: &Landing, from: [f64; 3]) -> Res<Vec<Pose>> {
    let k: usize = drop_index(x).ok_or(E::Format("owl land: the path has no points"))?;
    let mut way: Vec<[f64; 3]> = vec![from];
    way.extend_from_slice(&x.way[k + 1..]);
    let mut line: Vec<[f64; 3]> = spline(&way);
    let len: f64 = length(&line);
    let [.., a, b] = line.as_slice() else {
        return Err(E::Format("owl land: the owl has nowhere to fly after the drop"));
    };
    let (a, b): ([f64; 3], [f64; 3]) = (*a, *b);
    let shot: usize = old.far.len() - 1;
    let slow: f64 = distance(old.owl[0].pos, old.owl[1].pos);
    let eased: Vec<f64> = (0..shot).map(|i| 1.0 - smooth(i as f64 / LEAVE_RAMP as f64)).collect();
    let mut s: Vec<f64> = steps(len, slow, &eased);
    let pace: f64 = s[shot] - s[shot - 1];
    while s.len() < old.away.len() {
        s.push(len + pace * (s.len() - shot) as f64);
    }
    let more: f64 = pace * old.away.len() as f64 / distance(a, b);
    line.push([0, 1, 2].map(|i| b[i] + (b[i] - a[i]) * more));
    let pos: Vec<[f64; 3]> = along(&line, &s);
    Ok(headings(&pos).iter().zip(&pos).map(|(h, p)| Pose { pos: *p, rot: [h[1].clamp(-STEEP, STEEP), h[0], 0.0] }).collect())
}

fn lift(from: [f64; 3], to: [f64; 3]) -> f64 {
    (to[1] - from[1]).atan2((to[0] - from[0]).hypot(to[2] - from[2]))
}

fn watch(old: &Shots, x: &Landing, away: &[Pose]) -> Res<Vec<View>> {
    let ground: [f64; 3] = grounded(x);
    let Some(last) = old.far.last() else {
        return Err(E::Format("owl land: the game's landing has no second shot"));
    };
    let seen: &[Pose] = away.get(x.seen[0]..x.seen[1]).ok_or(E::Format("owl land: the game's second shot is too short"))?;
    let mid: [f64; 3] = [0, 1, 2].map(|i| seen.iter().map(|p| p.pos[i]).sum::<f64>() / seen.len() as f64);
    let aim: f64 = bearing(ground, mid);
    let turned: f64 = aim - bearing(last.pos, last.look);
    let far: f64 = (last.look[0] - last.pos[0]).hypot(last.look[2] - last.pos[2]);
    Ok(old
        .far
        .iter()
        .zip(away)
        .enumerate()
        .map(|(i, (v, owl))| {
            let near: [f64; 3] = swung(v.pos, turned, old.at, ground);
            let pos: [f64; 3] = [ground[0] + x.back * (near[0] - ground[0]), near[1], ground[2] + x.back * (near[2] - ground[2])];
            let tilt: f64 = lift(v.pos, v.look);
            let more: f64 = ((lift(pos, owl.pos) - OWL_ABOVE).min(TILT_MOST) - tilt).max(0.0);
            let up: f64 = tilt + more * smooth((i as f64 - TILT_FROM) / TILT_OVER);
            View { pos, look: [pos[0] + far * aim.sin(), pos[1] + far * up.tan(), pos[2] + far * aim.cos()], ..*v }
        })
        .collect())
}

fn hang(old: &Shots, owl: &[Pose]) -> Vec<Pose> {
    let mut out: Vec<Pose> = Vec::with_capacity(owl.len());
    for ((l, o), now) in old.link.iter().zip(&old.owl).zip(owl) {
        let d: f64 = now.rot[1] - o.rot[1];
        let by: [f64; 3] = out.last().map_or([l.rot[0], l.rot[1] + d, l.rot[2]], |p| p.rot);
        out.push(Pose { pos: swung(l.pos, d, o.pos, now.pos), rot: spun(l.rot, d, by) });
    }
    out
}

pub fn plan(old: &Shots, x: &Landing) -> Res<Shots> {
    let n: usize = old.owl.len();
    if n <= SLOW_FROM + 1 || old.link.len() != n || old.near.len() != n || old.far.len() < 2 || old.away.len() < old.far.len() {
        return Err(E::Format("owl land: the game's landing has other lengths than expected"));
    }
    let turned: f64 = turn(x)?;
    let ground: [f64; 3] = grounded(x);
    let pos: Vec<[f64; 3]> = glide(old, x, turned)?;
    let aim: Vec<[f64; 3]> = headings(&pos);
    let swing: Vec<f64> = aim.iter().map(|h| h[0] - aim[n - 1][0] + turned).collect();
    let mut out: Shots = Shots { at: x.at.map(f64::from), owl: Vec::with_capacity(n), link: Vec::new(), away: Vec::new(), near: Vec::with_capacity(n), far: Vec::new() };
    for i in 0..n {
        let (o, c, d): (Pose, View, f64) = (old.owl[i], old.near[i], swing[i]);
        out.owl.push(Pose { pos: pos[i], rot: [o.rot[0], o.rot[1] + d, o.rot[2]] });
        out.near.push(View { pos: swung(c.pos, turned, old.at, ground), look: swung(c.look, d, o.pos, pos[i]), ..c });
    }
    out.link = hang(old, &out.owl);
    out.away = climb(old, x, pos[n - 1])?;
    out.far = watch(old, x, &out.away)?;
    let top: f64 = top_speed(&out.owl).max(top_speed(&out.away));
    if top > TOP_SPEED {
        return Err(E::Msg(format!("owl land: {} flies {top:.3} units a frame, faster than {TOP_SPEED}", x.name)));
    }
    Ok(out)
}

fn spot(b: &Bf, name: &str) -> Res<[f32; 3]> {
    let f: &Flow = b.flows.first().ok_or(E::Format("owl land: the game's landing has no flow"))?;
    match f.actors.iter().find(|a| a.sub == name).and_then(|a| a.params.as_ref()).and_then(|p| p.get("Position")) {
        Some(Val::Floats(v)) => v.as_slice().try_into().map_err(|_| E::Format("owl land: a locator's place is not three numbers")),
        _ => Err(E::Format("owl land: the game's landing has no such locator")),
    }
}

pub fn shots(flow: &[u8], locators: &[u8], camera: &[u8], at: [f32; 3]) -> Res<Shots> {
    let b: Bf = Bf::parse(flow)?;
    let (owl, link): ([f32; 3], [f32; 3]) = (spot(&b, OWL_SPOT)?, spot(&b, LINK_SPOT)?);
    Ok(Shots {
        at: at.map(f64::from),
        owl: poses(locators, 0, LOCATOR, owl)?,
        link: poses(locators, 1, LOCATOR, link)?,
        away: poses(locators, 2, LOCATOR, owl)?,
        near: views(camera, 0, at)?,
        far: views(camera, 1, at)?,
    })
}

fn param<'a>(f: &'a mut Flow, event: &str, key: &str) -> Res<&'a mut Val> {
    let e: Option<&mut Cont> = f.events.iter_mut().find(|e| e.name == event).and_then(|e| e.kind.params_mut());
    e.and_then(|p| p.items.iter_mut().find(|(k, _)| k == key)).map(|x| &mut x.1).ok_or_else(|| E::Msg(format!("owl land: the game's landing has no {key} on {event}")))
}

fn place(v: &mut Val, to: impl FnOnce([f64; 3]) -> [f64; 3]) -> Res<()> {
    match v {
        Val::Floats(p) => {
            let was: [f32; 3] = p.as_slice().try_into().map_err(|_| E::Format("owl land: a place is not three numbers"))?;
            *p = to(was.map(f64::from)).map(|c| c as f32).to_vec();
            Ok(())
        }
        _ => Err(E::Format("owl land: a place is not a list of numbers")),
    }
}

fn wheel(v: &mut Val, by: f64) -> Res<()> {
    match v {
        Val::Float(d) => {
            *d = ((f64::from(*d) + by.to_degrees() + 180.0).rem_euclid(360.0) - 180.0) as f32;
            Ok(())
        }
        _ => Err(E::Format("owl land: an angle is not a number")),
    }
}

fn start_dark(f: &mut Flow) -> Res<()> {
    let (actor, act): (u16, u16) = member(f, SCREEN, DARKEN, false)?;
    let at: usize = f.entries.iter().position(|e| e.name == START).ok_or(E::Format("owl land: the game's landing has no start"))?;
    let next: u16 = f.entries[at].main;
    let items: Vec<(&str, Val)> = vec![("Color", Val::Int(0)), ("IsWaitEnd", Val::Bool(TRUE)), ("Length", Val::Int(0)), ("IsNoPlayAnime", Val::Bool(TRUE))];
    let params: Cont = Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() };
    f.entries[at].main = f.push_as(PREFIX, Kind::Action { next, actor, act, params: Some(params) })?;
    Ok(())
}

fn scene_flow(raw: &[u8], x: &Landing, old: &Shots, new: &Shots) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    renamed(&mut b.name, EVENT, x.name);
    let [f] = b.flows.as_mut_slice() else {
        return Err(E::Format("owl land: the game's landing is not one flow"));
    };
    renamed(&mut f.name, EVENT, x.name);
    let turned: f64 = facing(x)?;
    let (ground, owl, link): ([f64; 3], [f64; 3], [f64; 3]) = (grounded(x), new.owl[0].pos, new.link[0].pos);
    let first: f64 = new.owl[0].rot[1] - old.owl[0].rot[1];
    let set = |p: [f64; 3]| swung(p, turned, old.at, ground);
    for a in &mut f.actors {
        let start: Option<[f64; 3]> = [(OWL_SPOT, owl), (LINK_SPOT, link)].iter().find(|s| s.0 == a.sub).map(|s| s.1);
        for (k, v) in a.params.iter_mut().flat_map(|p| p.items.iter_mut()) {
            match (k.as_str(), start) {
                ("Position", Some(p)) => place(v, |_| p)?,
                _ => v.strings_mut().into_iter().filter(|s| s.contains(LOCATOR_FILE)).for_each(|s| renamed(s, EVENT, x.name)),
            }
        }
    }
    place(param(f, "Event53", "Position")?, |_| link)?;
    place(param(f, "Event54", "Position")?, |_| owl)?;
    place(param(f, "Event42", "Position")?, |_| link)?;
    *param(f, "Event42", "SceneName")? = Val::Str(x.terrain.to_string());
    place(param(f, "Event39", "Position")?, |p| swung(p, first, old.link[0].pos, link))?;
    wheel(param(f, "Event39", "YAngle")?, first)?;
    place(param(f, "Event31", "Position")?, set)?;
    wheel(param(f, "Event31", "YAngle")?, turned)?;
    place(param(f, "Event34", "LookAtWorldPos")?, set)?;
    place(param(f, "Event36", "WorldPos")?, set)?;
    place(param(f, "Event37", "WorldPos")?, |_| new.away[new.far.len() - 1].pos)?;
    for k in ["StartPos", "EndPos"] {
        place(param(f, "Event51", k)?, |_| new.near[0].pos)?;
    }
    *param(f, LAST_WAIT, "Frames")? = Val::Int(LAST_WAIT_FRAMES);
    start_dark(f)?;
    b.write_checked()
}

fn setting_row(r: &mut Node, name: &str) -> Res<()> {
    let models: &mut Vec<Node> = need(need(r, "ExtraResources")?, "EventModelAnimations")?.as_arr_mut().ok_or(E::Format("owl land: the scene's animations are not a list"))?;
    for m in models {
        if let Node::Str(s) = m
            && !s.contains(LOCATOR_FILE)
        {
            *s = s.replace(name, EVENT);
        }
    }
    Ok(())
}

fn stage_one(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>, x: &Landing) -> Res<()> {
    let (mut raw, ids): (Vec<Vec<u8>>, Vec<Option<u32>>) = read_all(rf, &paths(EVENT))?;
    let old: Shots = shots(&raw[FLOW], &raw[LOCATORS], &raw[CAMERA], anchor(&Byml::parse(&raw[BASE])?.root)?)?;
    let mut new: Shots = plan(&old, x)?;
    let owl: [f32; 3] = new.owl[0].pos.map(|v| v as f32);
    write_poses(&mut raw[LOCATORS], 0, LOCATOR, owl, &new.owl)?;
    new.link = hang(&old, &poses(&raw[LOCATORS], 0, LOCATOR, owl)?);
    let link: [f32; 3] = new.link[0].pos.map(|v| v as f32);
    write_poses(&mut raw[LOCATORS], 1, LOCATOR, link, &new.link)?;
    write_poses(&mut raw[LOCATORS], 2, LOCATOR, owl, &new.away)?;
    write_views(&mut raw[CAMERA], 0, x.at, &new.near)?;
    write_views(&mut raw[CAMERA], 1, x.at, &new.far)?;
    rename_inside(&mut raw[LOCATORS], EVENT, x.name)?;
    rename_inside(&mut raw[CAMERA], EVENT, x.name)?;
    raw[FLOW] = scene_flow(&raw[FLOW], x, &old, &new)?;
    raw[BASE] = base_file(&raw[BASE], x.map, x.at)?;
    write_all(&paths(x.name), raw, &ids, outs)?;
    register(rf, have, outs, &Twin { was: EVENT, name: x.name, map: x.map }, |r| setting_row(r, x.name), |_| Ok(()))
}

pub fn stage(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>) -> Res<()> {
    for x in &LANDINGS {
        stage_one(rf, have, outs, x)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fres::space::euler;
    use crate::progressive::{ANALYZED_TABLE, SETTING_TABLE};
    use crate::qol::owl::RIDES;
    use crate::qol::owl_exit::{banc, base_id, id, meta_id, BASE_TABLE, EFFECTS, META_TABLE};
    use crate::rsizetable::{self, Rst};
    use crate::staging::grow_out;
    use std::path::PathBuf as PB;

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        Some(Romfs::open(&p).unwrap())
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn staged(rf: &mut Romfs) -> Vec<Out> {
        let mut outs: Vec<Out> = Vec::new();
        stage(rf, &none, &mut outs).unwrap();
        outs
    }

    fn open(rf: &mut Romfs, outs: Option<&[Out]>, p: &str) -> Vec<u8> {
        let z: Vec<u8> = match outs {
            Some(o) => o.iter().find(|o| o.path == p).unwrap().z.clone(),
            None => rf.read(p).unwrap(),
        };
        if p.ends_with(".zs") { rf.zs.decompress(&z).unwrap() } else { z }
    }

    fn loaded(rf: &mut Romfs, outs: Option<&[Out]>, e: &str) -> Shots {
        let f: Vec<Vec<u8>> = paths(e).iter().map(|p| open(rf, outs, p)).collect();
        shots(&f[FLOW], &f[LOCATORS], &f[CAMERA], anchor(&Byml::parse(&f[BASE]).unwrap().root).unwrap()).unwrap()
    }

    fn spots(p: &[Pose]) -> Vec<[f64; 3]> {
        p.iter().map(|p| p.pos).collect()
    }

    fn askew(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (m, n): ([[f64; 3]; 3], [[f64; 3]; 3]) = (euler(a), euler(b));
        let t: f64 = (0..3).map(|i| (0..3).map(|k| m[i][k] * n[i][k]).sum::<f64>()).sum();
        ((t - 1.0) / 2.0).clamp(-1.0, 1.0).acos()
    }

    #[test]
    fn feat_the_names_flags_and_split_points_follow_the_table() {
        for ((x, played), k) in LANDINGS.iter().zip([ZORA_PLAYED, LAKE_PLAYED, DMT_PLAYED]).zip([4, 7, 7]) {
            assert_eq!(played, format!("HavePlayedEvent.{}", x.name));
            assert_eq!(drop_index(x), Some(k), "{}", x.name);
            assert_eq!(size_peer(&paths(x.name)[LOCATORS]), Some(paths(EVENT)[LOCATORS].clone()));
        }
        assert_eq!(size_peer(&paths(EVENT)[LOCATORS]), None);
        let mut all: Vec<String> = clones();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 5 * LANDINGS.len());
    }

    #[test]
    fn feat_each_terrain_is_the_one_its_map_names() {
        let Some(rf) = game() else { return };
        for x in LANDINGS {
            let y: Byml = Byml::parse(&rf.read(&format!("Banc/GameBancParam/{}.game__banc__GameBancParam.bgyml", x.map)).unwrap()).unwrap();
            assert_eq!(y.root.get("TerrainSceneName").and_then(|t| t.as_str()), Some(x.terrain), "{}", x.map);
        }
    }

    #[test]
    fn feat_the_owl_drops_link_on_the_ride_and_flies_the_rest_of_the_path() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let old: Shots = loaded(&mut rf, None, EVENT);
        for x in &LANDINGS {
            let now: Shots = loaded(&mut rf, Some(&outs), x.name);
            flies(&old, &now, x);
        }
    }

    fn flies(old: &Shots, now: &Shots, x: &Landing) {
        let mut want: Shots = plan(old, x).unwrap();
        want.link = hang(old, &now.owl);
        if let Ok(d) = std::env::var("OWL_DUMP") {
            let p = |v: &[Pose]| v.iter().map(|p| p.pos).collect::<Vec<_>>();
            let c = |v: &[View]| v.iter().map(|p| [p.pos, p.look]).collect::<Vec<_>>();
            std::fs::write(format!("{d}/{}.json", x.name), format!("{{\"map\":\"{}\",\"owl\":{:?},\"link\":{:?},\"away\":{:?},\"near\":{:?},\"far\":{:?}}}", x.map, p(&now.owl), p(&now.link), p(&now.away), c(&now.near), c(&now.far))).unwrap();
        }
        assert_eq!((now.owl.len(), now.link.len(), now.near.len(), now.far.len(), now.away.len()), (121, 121, 121, 297, 450));
        assert_eq!(now.at, x.at.map(f64::from));
        let far = |a: &[Pose], b: &[Pose]| a.iter().zip(b).map(|(a, b)| distance(a.pos, b.pos)).fold(0.0, f64::max);
        let spin = |a: &[Pose], b: &[Pose]| a.iter().zip(b).map(|(a, b)| askew(a.rot, b.rot)).fold(0.0, f64::max);
        let view = |a: &[View], b: &[View]| a.iter().zip(b).map(|(a, b)| distance(a.pos, b.pos).max(distance(a.look, b.look))).fold(0.0, f64::max);
        let off: [f64; 3] = [far(&now.owl, &want.owl), far(&now.link, &want.link), far(&now.away, &want.away)];
        let twist: [f64; 3] = [spin(&now.owl, &want.owl), spin(&now.link, &want.link), spin(&now.away, &want.away)];
        let seen: [f64; 2] = [view(&now.near, &want.near), view(&now.far, &want.far)];
        let run: [f64; 2] = [length(&spots(&now.owl)), length(&spots(&now.away[..297]))];
        let fast: [f64; 2] = [top_speed(&now.owl), top_speed(&now.away)];
        println!("{}: off {off:.3?} turn {twist:.3?} camera {seen:.3?} length {run:.1?} top speed {fast:.3?} turned {:.1}", x.name, turn(x).unwrap().to_degrees());
        assert!(off[0] < 0.2 && off[1..].iter().all(|v| *v < 0.05) && twist.iter().all(|v| *v < 0.1) && seen.iter().all(|v| *v < 0.05), "{}", x.name);
        assert!((run[0] - REACH).abs() < 0.2 && fast.iter().all(|v| *v < TOP_SPEED), "{}", x.name);
        let k: usize = drop_index(x).unwrap();
        let end: [f64; 3] = x.way[x.way.len() - 1];
        assert!(distance(now.away[296].pos, end) < 0.1, "{}", x.name);
        for p in &x.way[k + 1..] {
            let near: f64 = now.away.iter().map(|o| distance(o.pos, *p)).fold(f64::MAX, f64::min);
            assert!(near < 0.3, "{} passes {p:?} at {near}", x.name);
        }
        let ground: [f64; 3] = grounded(x);
        for (a, b) in [(old.link[120].pos, now.link[120].pos), (old.owl[120].pos, now.owl[120].pos)] {
            assert!((distance(a, old.at) - distance(b, ground)).abs() < 0.1, "{}", x.name);
            assert!((a[1] - old.at[1] - (b[1] - ground[1])).abs() < 0.06, "{}", x.name);
        }
        assert!(distance(now.away[0].pos, now.owl[120].pos) < 0.1);
        for f in [0, 60, 120] {
            println!("  drop {f}: owl {:.2?} link {:.2?} camera {:.2?} look {:.2?}", now.owl[f].pos, now.link[f].pos, now.near[f].pos, now.near[f].look);
        }
        for f in [0, 60, 120, 180, 240, 296, 449] {
            println!("  away {f}: owl {:.2?} rot {:.2?}", now.away[f].pos, now.away[f].rot);
        }
        println!("  second camera {:.2?} look {:.2?} to {:.2?}", now.far[0].pos, now.far[0].look, now.far[296].look);
        let framed = |v: &View, p: [f64; 3]| -> [f64; 2] {
            let side: f64 = bearing(v.pos, p) - bearing(v.pos, v.look);
            [side.sin().atan2(side.cos()).to_degrees(), (lift(v.pos, p) - lift(v.pos, v.look)).to_degrees()]
        };
        let head: [f64; 3] = [ground[0], ground[1] + 0.8, ground[2]];
        let inside = |v: &View, p: [f64; 3]| framed(v, p).iter().zip([38.0, 25.0]).all(|(a, b)| a.abs() < b);
        for f in (0..297).step_by(37) {
            println!("  second shot {f}: owl {:.1?} Link {:.1?}", framed(&now.far[f], now.away[f].pos), framed(&now.far[f], head));
        }
        for f in x.seen[0]..x.seen[1] {
            assert!(inside(&now.far[f], now.away[f].pos) && inside(&now.far[f], head), "{} frame {f}", x.name);
        }
    }

    #[test]
    fn feat_the_flow_plays_the_games_steps_in_the_new_place() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let a: Bf = Bf::parse(&open(&mut rf, None, &paths(EVENT)[FLOW])).unwrap();
        for x in &LANDINGS {
            let b: Bf = Bf::parse(&open(&mut rf, Some(&outs), &paths(x.name)[FLOW])).unwrap();
            let (s, t): (&Flow, &Flow) = (&a.flows[0], &b.flows[0]);
            assert_eq!((b.name.as_str(), t.name.as_str()), (x.name, x.name));
            assert_eq!((s.events.len() + 1, s.actors.len()), (t.events.len(), t.actors.len()));
            dark(&mut rf, s, t);
            let mut changed: Vec<String> = Vec::new();
            for (e, g) in s.events.iter().zip(&t.events) {
                assert_eq!((&e.name, e.kind.nexts()), (&g.name, g.kind.nexts()));
                if let (Some(p), Some(q)) = (e.kind.params(), g.kind.params()) {
                    assert_eq!(p.items.len(), q.items.len());
                    changed.extend(p.items.iter().zip(&q.items).filter(|(p, q)| p != q).map(|(p, _)| format!("{} {}", e.name, p.0)));
                }
            }
            changed.sort();
            let mut want: Vec<&str> = vec!["Event31 Position", "Event31 YAngle", "Event34 LookAtWorldPos", "Event35 Frames", "Event36 WorldPos", "Event37 WorldPos", "Event39 Position", "Event39 YAngle", "Event42 Position", "Event51 EndPos", "Event51 StartPos", "Event53 Position", "Event54 Position"];
            if x.terrain != "HyruleField_02" {
                want.insert(9, "Event42 SceneName");
            }
            assert_eq!(changed, want, "{}", x.name);
            lands(t, x);
            let strings: Vec<&str> = t.actors.iter().filter_map(|a| a.params.as_ref()).flat_map(|c| c.items.iter().flat_map(|i| i.1.strings())).collect();
            assert_eq!(strings.iter().filter(|s| s.contains(x.name)).count(), 2);
            for keep in ["Player_Child/", "Npc_U_Kaepora/"] {
                assert!(strings.iter().any(|s| s.contains(keep) && s.contains(EVENT)), "{keep}");
            }
        }
    }

    fn dark(rf: &mut Romfs, s: &Flow, t: &Flow) {
        let main = |f: &Flow| f.entries.iter().find(|e| e.name == START).unwrap().main;
        assert_eq!(usize::from(main(t)), s.events.len());
        for (a, b) in s.entries.iter().zip(&t.entries) {
            assert_eq!((&a.name, &a.subs), (&b.name, &b.subs));
            assert!(a.main == b.main || a.name == START);
        }
        let Kind::Action { next, actor, act, params } = &t.events[usize::from(main(t))].kind else { panic!() };
        let ui: &crate::bfevfl::Actor = &t.actors[usize::from(*actor)];
        assert_eq!((*next, ui.name.as_str(), ui.actions[usize::from(*act)].as_str()), (main(s), SCREEN, DARKEN));
        let game: Bf = Bf::parse(&open(rf, None, "Event/EventFlow/Dm_TimeTemple_0088.bfevfl.zs")).unwrap();
        let theirs: &Cont = game.flows[0].events.iter().find(|e| e.name == "Event5").unwrap().kind.params().unwrap();
        let ours: &Cont = params.as_ref().unwrap();
        assert_eq!(ours.items.len(), theirs.items.len());
        for (k, v) in theirs.items.iter().filter(|i| i.0 != "Color") {
            assert_eq!(ours.get(k), Some(v), "{k}");
        }
        let back: &Cont = t.events.iter().find(|e| e.name == "Event24").unwrap().kind.params().unwrap();
        assert_eq!(ours.get("Color"), back.get("Color"));
    }

    fn lands(t: &Flow, x: &Landing) {
        let p = |e: &str, k: &str| t.events.iter().find(|v| v.name == e).unwrap().kind.params().unwrap().get(k).unwrap().clone();
        let Val::Floats(at) = p("Event31", "Position") else { panic!() };
        let Val::Float(yaw) = p("Event31", "YAngle") else { panic!() };
        let land: [f64; 3] = x.at.map(f64::from);
        assert!((f64::from(at[0]) - land[0]).hypot(f64::from(at[2]) - land[2]) < 0.85, "{}", x.name);
        assert!((f64::from(at[1]) - land[1] - 2.98).abs() < 0.02, "{}", x.name);
        let ahead: [f64; 2] = [f64::from(yaw).to_radians().sin(), f64::from(yaw).to_radians().cos()];
        let left: [f64; 2] = [land[0] - f64::from(at[0]), land[2] - f64::from(at[2])];
        println!("{}: Link is put at {at:?} facing {yaw:.1}", x.name);
        assert!((ahead[0] * left[0] + ahead[1] * left[1] - 0.8).abs() < 0.02, "{}", x.name);
        let k: usize = drop_index(x).unwrap();
        let leaves: f64 = bearing(x.way[k], x.way[k + 1]).to_degrees();
        assert!(apart(f64::from(yaw), leaves) < 2.0, "{}: Link faces {yaw}, the owl leaves at {leaves}", x.name);
        if x.name == ZORA {
            assert!(apart(f64::from(yaw), -59.0) < 5.0, "Link faces {yaw}");
        }
    }

    fn apart(a: f64, b: f64) -> f64 {
        ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
    }

    #[test]
    fn feat_each_ride_sets_link_down_facing_the_way_the_owl_leaves() {
        for (r, x) in RIDES.iter().zip(&LANDINGS) {
            let leaves: f64 = (facing(x).unwrap() + PI).to_degrees();
            assert!(apart(f64::from(r.yaw), leaves) < 0.1, "{}: {} but the owl leaves at {leaves}", x.name, r.yaw);
        }
    }

    #[test]
    fn feat_every_table_gains_the_scenes_and_shares_the_games_animations() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let same = |e: &str| e.to_string();
        for (t, key) in [(SETTING_TABLE, &same as &dyn Fn(&str) -> String), (ANALYZED_TABLE, &same), (BASE_TABLE, &base_id), (META_TABLE, &meta_id)] {
            let (a, b): (Byml, Byml) = (rf.read_byml(t).unwrap(), Byml::parse(&open(&mut rf, Some(&outs), t)).unwrap());
            let (a, b): (&[Node], &[Node]) = (a.root.as_arr().unwrap(), b.root.as_arr().unwrap());
            assert!(b.windows(2).all(|w| id(&w[0]).as_bytes() < id(&w[1]).as_bytes()), "{t}");
            let new: [String; 3] = LANDINGS.map(|x| key(x.name));
            assert_eq!(b.iter().filter(|r| !new.iter().any(|k| k == id(r))).collect::<Vec<&Node>>(), a.iter().collect::<Vec<&Node>>());
            let old: &Node = a.iter().find(|r| id(r) == key(EVENT)).unwrap();
            for (x, k) in LANDINGS.iter().zip(&new) {
                let r: &Node = b.iter().find(|r| id(r) == k).unwrap();
                if t == BASE_TABLE {
                    assert_eq!(r.get("MayaLocationParam").unwrap().get("BancParamName"), Some(&banc(x.map)));
                }
                if t == SETTING_TABLE {
                    let (m, n): (&Node, &Node) = (old.get("ExtraResources").unwrap(), r.get("ExtraResources").unwrap());
                    assert_eq!(m.get("EventAS"), n.get("EventAS"));
                    let list = |v: &Node| -> Vec<String> { v.get("EventModelAnimations").unwrap().as_arr().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
                    let moved: Vec<String> = list(m).iter().map(|s| if s.contains(LOCATOR_FILE) { s.replace(EVENT, x.name) } else { s.clone() }).collect();
                    assert_eq!(list(n), moved);
                    assert_eq!(r.get("FlowchartFileName"), Some(&Node::Str(format!("Work/Event/EventFlow/{}.evfc", x.name))));
                    assert!(n.get("CameraAnimation").unwrap().as_str().unwrap().contains(x.name));
                }
            }
        }
        let y: Byml = Byml::parse(&open(&mut rf, Some(&outs), EFFECTS)).unwrap();
        for x in &LANDINGS {
            assert!(y.root.get("BinaryDict").unwrap().get(x.name).is_some());
            assert_eq!(y.root.get("EsetbList").unwrap().as_arr().unwrap().iter().filter(|s| s.as_str() == Some(x.name)).count(), 1);
            assert_eq!(open(&mut rf, Some(&outs), &paths(x.name)[3]), open(&mut rf, None, &paths(EVENT)[3]));
        }
    }

    #[test]
    fn feat_every_new_landing_file_gets_the_size_entry_of_the_file_it_copies() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        for o in &outs {
            let was: Option<u32> = t.get(&o.path);
            grow_out(&mut rf, &mut t, o).unwrap();
            let now: u32 = t.get(&o.path).unwrap();
            match size_peer(&o.path) {
                Some(p) => assert!(was.is_none() && now + 2048 >= t.get(&p).unwrap(), "{}", o.path),
                None => assert!(now > was.unwrap(), "{}", o.path),
            }
        }
        assert_eq!(outs.len(), clones().len() + 5);
    }
}
