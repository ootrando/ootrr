use crate::bfevfl::tl::{Clip, Timeline, Trig};
use crate::bfevfl::{idx, Actor, Bf, Cont, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::fres::bin::{align, name, ptr_at, put32, put64, u32_at};
use crate::fres::path::take_off;
use crate::fres::rlt::{self, Section};
use crate::fres::scene::{anchor, flight, write_flight, Flight, View};
use crate::progressive::{add_children, ANALYZED_TABLE, SETTING_TABLE};
use crate::qol::owl::{FOUNTAIN_SPOT, KAKARIKO_SPOT, MARKET_SPOT, OWL as PERCHED};
use crate::qol::owl_flight::{top_speed, BLEND, EVENT, HOLD, TOP_SPEED};
use crate::qol::{stack, Have};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const KAKARIKO: &str = "Ootrr_OwlExit_Kak_00";
pub const KAKARIKO_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlExit_Kak_00";
pub const KAKARIKO_EXIT_WAYPOINTS: [[f64; 3]; 9] = [
    [-47.70, 121.71, 21.13],
    [-52.71, 110.42, 58.14],
    [-37.42, 117.91, 85.10],
    [-7.66, 128.51, 79.15],
    [19.55, 133.54, 45.98],
    [-9.47, 135.02, 20.23],
    [-32.96, 140.70, 25.65],
    [-76.79, 127.42, 44.56],
    [-125.89, 110.93, 56.78],
];

pub const ZORA: &str = "Ootrr_OwlExit_Zora_00";
pub const ZORA_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlExit_Zora_00";
pub const ZORA_EXIT_WAYPOINTS: [[f64; 3]; 13] = [
    [18.21, 107.71, 15.67],
    [35.85, 110.81, 18.60],
    [48.94, 119.32, 22.18],
    [59.73, 128.40, 15.51],
    [69.10, 131.39, 0.28],
    [67.52, 123.21, -15.96],
    [54.17, 121.72, -21.80],
    [39.31, 117.92, -19.48],
    [26.25, 117.06, -16.49],
    [13.47, 114.28, -7.12],
    [-4.28, 112.35, -2.54],
    [-22.74, 109.20, -0.78],
    [-34.87, 106.12, -1.33],
];

pub const MARKET: &str = "Ootrr_OwlExit_Market_00";
pub const MARKET_PLAYED: &str = "HavePlayedEvent.Ootrr_OwlExit_Market_00";
pub const MARKET_EXIT_WAYPOINTS: [[f64; 3]; 8] = [
    [-25.09, 161.92, 49.20],
    [-48.82, 159.46, 78.58],
    [-80.23, 167.21, 122.02],
    [-77.54, 184.31, 173.68],
    [-45.09, 192.34, 214.43],
    [-3.07, 197.23, 202.70],
    [29.63, 199.61, 163.18],
    [56.17, 204.73, 127.42],
];

pub const BASE_TABLE: &str = "RSDB/GameEventBaseSetting.Product.111.rstbl.byml.zs";
pub const META_TABLE: &str = "RSDB/GameEventMetadata.Product.111.rstbl.byml.zs";
pub const EFFECTS: &str = "Effect/EffectFileInfo.Product.110.Nin_Ounce_NVN2.byml.zs";
pub const TALK_EVENT: &str = "Npc_Kaepora_DeathMountainTrail_DC0_TT";

const ID: &str = "__RowId";
const SHARED: &str = "Work/AS/";
const TERRAIN: &str = "EventTerrainCalcCenter";
const LEFT_OUT: [&str; 2] = ["Npc_Goron_", "Obj_BombFlower_"];
const LEFT_OUT_COUNT: usize = 4;
const TERRAIN_COUNT: usize = 4;
const FLOW: usize = 0;
const TRAILS: usize = 1;
const OWL: usize = 2;
const LINK: usize = 3;
const CAMERA: usize = 4;
const BASE: usize = 7;
const HIDDEN: &str = "Npc_Navi";
const HIDE: &str = "EventGoOffstageForUser";
const OWN_BIND: &str = "ExceptionalBindType";
const NAME_AT: usize = 0x10;
const NAME_PTR: usize = 0x20;
const POOL_PTR: usize = 0xd0;
const POOL_SIZE: usize = 0xd8;
const POOL_HEAD: usize = 0x14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exit {
    pub name: &'static str,
    pub map: &'static str,
    pub terrain: &'static str,
    pub at: [f32; 3],
    pub way: &'static [[f64; 3]],
}

pub const EXITS: [Exit; 3] = [
    Exit { name: KAKARIKO, map: "KakarikoVillage_Child", terrain: "KakarikoVillage_01", at: KAKARIKO_SPOT, way: &KAKARIKO_EXIT_WAYPOINTS },
    Exit { name: ZORA, map: "ZoraFountain_Child", terrain: "ZoraFountain", at: FOUNTAIN_SPOT, way: &ZORA_EXIT_WAYPOINTS },
    Exit { name: MARKET, map: "HyruleField_Child", terrain: "HyruleField_02", at: MARKET_SPOT, way: &MARKET_EXIT_WAYPOINTS },
];

pub fn paths(e: &str) -> [String; 8] {
    [
        format!("Event/EventFlow/{e}.bfevfl.zs"),
        format!("Event/EventFlow/{e}_Effect.bfevfl.zs"),
        format!("Model/{e}_Npc_U_Kaepora.anim.bfres.zs"),
        format!("Model/{e}_Player_Child.anim.bfres.zs"),
        format!("CameraAnimation/{e}.camera.bfres.zs"),
        format!("AnimationEvent/Animation/{e}_Player_Child.anim.baev.zs"),
        format!("Effect/{e}.Nin_Ounce_NVN2.vsetb.byml.zs"),
        format!("Event/EventSetting/EventSettingComponent/GameEventBaseSetting/{e}.game__event__GameEventBaseSetting.bgyml"),
    ]
}

pub fn sources() -> Vec<String> {
    paths(EVENT).to_vec()
}

pub fn clones() -> Vec<String> {
    EXITS.iter().flat_map(|x| paths(x.name)).collect()
}

pub fn size_peer(path: &str) -> Option<String> {
    EXITS.iter().find_map(|x| paths(x.name).iter().position(|p| p == path)).map(|i| paths(EVENT)[i].clone())
}

pub fn base_id(e: &str) -> String {
    format!("Work/Event/EventSetting/EventSettingComponent/GameEventBaseSetting/{e}.game__event__GameEventBaseSetting.gyml")
}

pub fn meta_id(e: &str) -> String {
    format!("Work/Event/GameEventMetadata/{e}.game__event__GameEventMetadata.gyml")
}

pub fn banc(map: &str) -> Node {
    Node::Str(format!("Work/Banc/GameBancParam/{map}.game__banc__GameBancParam.gyml"))
}

pub fn renamed(s: &mut String, was: &str, to: &str) {
    if !s.starts_with(SHARED) && s.contains(was) {
        *s = s.replace(was, to);
    }
}

fn rename(n: &mut Node, was: &str, to: &str) {
    match n {
        Node::Str(s) => renamed(s, was, to),
        Node::Arr(v) => v.iter_mut().for_each(|x| rename(x, was, to)),
        Node::Map(m) => m.iter_mut().for_each(|x| rename(&mut x.1, was, to)),
        _ => {}
    }
}

pub fn need<'a>(n: &'a mut Node, k: &str) -> Res<&'a mut Node> {
    n.get_mut(k).ok_or_else(|| E::Msg(format!("owl scene: the game's owl scene has no {k}")))
}

fn vec3(v: [f64; 3]) -> Node {
    Node::Map(["X", "Y", "Z"].iter().zip(v).map(|(k, x)| (k.to_string(), Node::F32(x as f32))).collect())
}

pub fn id(n: &Node) -> &str {
    n.get(ID).and_then(|s| s.as_str()).unwrap_or("")
}

fn add_row(y: &mut Byml, key: impl Fn(&str) -> String, was: &str, name: &str, f: impl FnOnce(&mut Node) -> Res<()>) -> Res<()> {
    let (from, to): (String, String) = (key(was), key(name));
    let rows: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("owl scene: a game table is not a list"))?;
    if rows.iter().any(|r| id(r) == to) {
        return Err(E::Msg(format!("owl scene: the table already has {to}")));
    }
    let mut r: Node = rows.iter().find(|r| id(r) == from).cloned().ok_or_else(|| E::Msg(format!("owl scene: the table has no {from}")))?;
    rename(&mut r, was, name);
    r.set(ID, Node::Str(to.clone()));
    f(&mut r)?;
    let at: usize = rows.partition_point(|x| id(x) < to.as_str());
    rows.insert(at, r);
    Ok(())
}

fn setting_row(r: &mut Node) -> Res<()> {
    let models: &mut Vec<Node> = need(need(r, "ExtraResources")?, "EventModelAnimations")?.as_arr_mut().ok_or(E::Format("owl exit: the scene's animations are not a list"))?;
    models.retain(|m| !m.as_str().is_some_and(|s| s.contains(LEFT_OUT[0])));
    need(r, "EventXLinkSetting")?.set("SLinkUserName", Node::Str(EVENT.to_string()));
    Ok(())
}

pub fn up(v: &View) -> [f64; 3] {
    let d: [f64; 3] = [0, 1, 2].map(|i| v.look[i] - v.pos[i]);
    let flat: f64 = d[0].hypot(d[2]);
    let len: f64 = flat.hypot(d[1]);
    if flat < 1e-9 {
        return [0.0, 0.0, 1.0];
    }
    [-d[0] * d[1] / (flat * len), flat / len, -d[2] * d[1] / (flat * len)]
}

fn frame(n: &Node) -> Option<usize> {
    match n.get("ElapsedFrame") {
        Some(Node::F32(f)) if *f >= 0.0 => Some(*f as usize),
        _ => None,
    }
}

fn analyzed_row(r: &mut Node, camera: &[View]) -> Res<()> {
    let (Some(first), Some(last)) = (camera.first(), camera.last()) else {
        return Err(E::Format("owl exit: the camera has no frames"));
    };
    need(r, "FixedTerrainCalcCenterInfo")?.set("CalcCenter", vec3(first.pos));
    for p in need(r, "AdditionalTraversePosInfo")?.as_arr_mut().ok_or(E::Format("owl exit: the load positions are not a list"))? {
        let c: &View = frame(p).and_then(|f| camera.get(f)).ok_or(E::Format("owl exit: a load position is past the end"))?;
        p.set("TraversePos", vec3(c.pos));
    }
    let end: &mut Node = need(r, "RecordedCameraInfoLastFrame")?;
    end.set("CameraAt", vec3(last.look));
    end.set("CameraPos", vec3(last.pos));
    end.set("CameraUp", vec3(up(last)));
    end.set("Frame", Node::F32((camera.len() - 1) as f32));
    Ok(())
}

fn edited(raw: &[u8], f: impl FnOnce(&mut Byml) -> Res<()>) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    f(&mut y)?;
    y.write()
}

pub fn base_file(raw: &[u8], map: &str, at: [f32; 3]) -> Res<Vec<u8>> {
    edited(raw, |y| {
        need(&mut y.root, "EventBaseWorldPos")?;
        y.root.set("EventBaseWorldPos", vec3(at.map(f64::from)));
        need(&mut y.root, "MayaLocationParam")?.set("BancParamName", banc(map));
        Ok(())
    })
}

fn effect_list(y: &mut Byml, name: &str) -> Res<()> {
    need(&mut y.root, "BinaryDict")?.set(name, Node::Str(name.to_string()));
    let l: &mut Vec<Node> = need(&mut y.root, "EsetbList")?.as_arr_mut().ok_or(E::Format("owl exit: the effect list is not a list"))?;
    let low: String = name.to_lowercase();
    let at: usize = l.iter().position(|n| n.as_str().is_some_and(|s| s.to_lowercase() > low)).unwrap_or(l.len());
    l.insert(at, Node::Str(name.to_string()));
    Ok(())
}

fn only(b: &mut Bf) -> Res<&mut Timeline> {
    match b.tls.as_mut_slice() {
        [t] if t.name.starts_with(EVENT) => Ok(t),
        _ => Err(E::Format("owl exit: the game's owl scene is not one timeline")),
    }
}

fn rename_cont(c: &mut Option<Cont>, to: &str) {
    if let Some(c) = c {
        c.items.iter_mut().flat_map(|x| x.1.strings_mut()).for_each(|s| renamed(s, EVENT, to));
    }
}

fn drop_actors(t: &mut Timeline) -> Res<()> {
    let out = |a: &Actor| LEFT_OUT.iter().any(|p| a.name.starts_with(p));
    if t.actors.iter().filter(|a| out(a)).count() != LEFT_OUT_COUNT || !t.shots.is_empty() {
        return Err(E::Format("owl exit: the game's owl scene has other actors than expected"));
    }
    let gone: Vec<bool> = t.actors.iter().map(out).collect();
    let actor_at = |i: u16| idx(gone.iter().take(usize::from(i)).filter(|g| !**g).count());
    let lost: Vec<bool> = t.clips.iter().map(|c| gone.get(usize::from(c.actor)).copied().unwrap_or(true)).collect();
    let mut clips: Vec<Clip> = Vec::with_capacity(t.clips.len());
    for (c, _) in t.clips.iter().zip(&lost).filter(|(_, l)| !**l) {
        clips.push(Clip { actor: actor_at(c.actor)?, ..c.clone() });
    }
    let mut trigs: Vec<Trig> = Vec::with_capacity(clips.len() * 2);
    for g in &t.trigs {
        let i: usize = usize::from(g.clip);
        if lost.get(i) == Some(&false) {
            trigs.push(Trig { clip: idx(lost.iter().take(i).filter(|l| !**l).count())?, ..*g });
        }
    }
    t.actors.retain(|a| !out(a));
    t.clips = clips;
    t.trigs = trigs;
    Ok(())
}

fn hide_perched(t: &mut Timeline) -> Res<()> {
    let from: usize = t.actors.iter().position(|a| a.name == HIDDEN).ok_or(E::Format("owl exit: the game's owl scene does not hide Navi"))?;
    let hides = |c: &Clip| usize::from(c.actor) == from && t.actors[from].actions.get(usize::from(c.act)).is_some_and(|a| a == HIDE) && c.start == 0.0 && c.dur == t.dur;
    let was: usize = t.clips.iter().position(hides).ok_or(E::Format("owl exit: the game's owl scene does not hide Navi all the way through"))?;
    let mut owl: Actor = t.actors[from].clone();
    owl.name = PERCHED.to_string();
    if let Some(p) = &mut owl.params {
        p.items.retain(|(k, _)| k != OWN_BIND);
    }
    let clip: Clip = Clip { actor: idx(t.actors.len())?, ..t.clips[was].clone() };
    let at: u16 = idx(t.clips.len())?;
    let mut trigs: Vec<Trig> = Vec::with_capacity(t.trigs.len() + 2);
    for g in &t.trigs {
        trigs.push(*g);
        if usize::from(g.clip) == was {
            trigs.push(Trig { clip: at, ..*g });
        }
    }
    t.actors.push(owl);
    t.clips.push(clip);
    t.trigs = trigs;
    Ok(())
}

fn scene_flow(raw: &[u8], x: &Exit, camera: &[View]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    renamed(&mut b.name, EVENT, x.name);
    let t: &mut Timeline = only(&mut b)?;
    renamed(&mut t.name, EVENT, x.name);
    drop_actors(t)?;
    hide_perched(t)?;
    t.actors.iter_mut().for_each(|a| rename_cont(&mut a.params, x.name));
    let mut n: usize = 0;
    for c in &mut t.clips {
        if t.actors.get(usize::from(c.actor)).and_then(|a| a.actions.get(usize::from(c.act))).is_none_or(|a| a != TERRAIN) {
            continue;
        }
        let v: &View = camera.get((c.start + c.dur / 2.0) as usize).ok_or(E::Format("owl exit: a terrain clip is past the end"))?;
        let p: &mut Cont = c.params.as_mut().ok_or(E::Format("owl exit: a terrain clip has no parameters"))?;
        for (k, val) in &mut p.items {
            match k.as_str() {
                "SceneName" => *val = Val::Str(x.terrain.to_string()),
                "Position" => *val = Val::Floats(v.pos.map(|f| f as f32).to_vec()),
                _ => {}
            }
        }
        n += 1;
    }
    if n != TERRAIN_COUNT {
        return Err(E::Format("owl exit: the game's owl scene has other terrain clips than expected"));
    }
    b.write_checked()
}

fn trail_flow(raw: &[u8], x: &Exit) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    renamed(&mut b.name, EVENT, x.name);
    renamed(&mut only(&mut b)?.name, EVENT, x.name);
    b.write_checked()
}

pub fn rename_inside(b: &mut Vec<u8>, was: &str, to: &str) -> Res<()> {
    let n: usize = was.len();
    let hits: Vec<usize> = b.windows(n).enumerate().filter(|(_, w)| *w == was.as_bytes()).map(|(i, _)| i).collect();
    let ([at], Some(start)) = (hits.as_slice(), to.as_bytes().get(..n)) else {
        return Err(E::Format("owl scene: an animation file does not hold its name once, or the new name is too short"));
    };
    let old: usize = ptr_at(b, NAME_PTR)?;
    if *at != old + 2 || u32_at(b, NAME_AT)? as usize != *at {
        return Err(E::Format("owl scene: an animation file's name is not where its header says"));
    }
    let full: String = name(b, old)?.replace(was, to);
    b[*at..*at + n].copy_from_slice(start);
    if to.len() == n { Ok(()) } else { add_name(b, &full) }
}

fn add_name(b: &mut Vec<u8>, to: &str) -> Res<()> {
    let mut secs: Vec<Section> = rlt::read(b)?;
    let first: usize = ptr_at(b, POOL_PTR)?;
    let pool: usize = first.checked_sub(POOL_HEAD).ok_or(E::Format("owl scene: an animation file has no names"))?;
    let end: usize = pool + u32_at(b, POOL_SIZE)? as usize;
    let last: bool = secs.split_first().is_some_and(|(s, rest)| s.pos == 0 && s.size == end && rest.iter().all(|r| r.pos == end && r.size == 0 && r.slots.is_empty()));
    if !last || b.get(pool..pool + 4) != Some(b"_STR".as_slice()) {
        return Err(E::Format("owl scene: an animation file does not end with its names"));
    }
    let at: usize = align(end, 2);
    let len: u16 = idx(to.len())?;
    b.truncate(end);
    b.resize(at, 0);
    b.extend(len.to_le_bytes());
    b.extend(to.as_bytes());
    b.push(0);
    let end: usize = b.len();
    let table: usize = align(end, 8);
    b.resize(table, 0);
    for s in &mut secs {
        match s.pos {
            0 => s.size = end,
            _ => s.pos = end,
        }
    }
    b.extend(rlt::write(table, &secs)?);
    let count: u32 = u32_at(b, pool + 0x10)? + 1;
    let total: usize = b.len();
    put64(b, NAME_PTR, at as u64)?;
    put32(b, NAME_AT, (at + 2) as u32)?;
    put32(b, POOL_SIZE, (end - pool) as u32)?;
    put32(b, pool + 8, (table - pool) as u32)?;
    put32(b, pool + 0x10, count)?;
    put32(b, rlt::AT, table as u32)?;
    put32(b, rlt::SIZE_AT, total as u32)
}

pub fn path(old: &Flight, x: &Exit) -> Res<Flight> {
    let v: Flight = take_off(old, x.way, HOLD, BLEND)?;
    let top: f64 = top_speed(&v);
    if top > TOP_SPEED {
        return Err(E::Msg(format!("owl exit: {} flies {top:.3} units a frame, faster than {TOP_SPEED}", x.name)));
    }
    Ok(v)
}

pub fn read_all(rf: &mut Romfs, from: &[String]) -> Res<(Vec<Vec<u8>>, Vec<Option<u32>>)> {
    let mut raw: Vec<Vec<u8>> = Vec::with_capacity(from.len());
    let mut ids: Vec<Option<u32>> = Vec::with_capacity(from.len());
    for f in from {
        let z: Vec<u8> = rf.read(f)?;
        ids.push(zs::dict_of(&z));
        raw.push(if f.ends_with(".zs") { rf.zs.decompress(&z)? } else { z });
    }
    Ok((raw, ids))
}

pub fn write_all(to: &[String], raw: Vec<Vec<u8>>, ids: &[Option<u32>], outs: &mut Vec<Out>) -> Res<()> {
    for ((p, b), dict) in to.iter().zip(raw).zip(ids) {
        let n: usize = b.len();
        let z: Vec<u8> = if p.ends_with(".zs") { zs::compress_raw(&b, *dict)? } else { b };
        outs.push(Out { path: p.clone(), z, old: 0, new: n });
    }
    Ok(())
}

pub struct Twin<'a> {
    pub was: &'a str,
    pub name: &'a str,
    pub map: &'a str,
}

pub fn register(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>, c: &Twin, setting: impl FnOnce(&mut Node) -> Res<()>, analyzed: impl FnOnce(&mut Node) -> Res<()>) -> Res<()> {
    stack(rf, outs, have, SETTING_TABLE, |b| edited(b, |y| add_row(y, str::to_string, c.was, c.name, setting)))?;
    stack(rf, outs, have, ANALYZED_TABLE, |b| edited(b, |y| add_row(y, str::to_string, c.was, c.name, analyzed)))?;
    stack(rf, outs, have, BASE_TABLE, |b| {
        edited(b, |y| {
            add_row(y, base_id, c.was, c.name, |r| {
                need(r, "MayaLocationParam")?.set("BancParamName", banc(c.map));
                Ok(())
            })
        })
    })?;
    stack(rf, outs, have, META_TABLE, |b| edited(b, |y| add_row(y, meta_id, c.was, c.name, |_| Ok(()))))?;
    stack(rf, outs, have, EFFECTS, |b| edited(b, |y| effect_list(y, c.name)))
}

fn stage_one(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>, x: &Exit) -> Res<()> {
    let (mut raw, ids): (Vec<Vec<u8>>, Vec<Option<u32>>) = read_all(rf, &paths(EVENT))?;
    let was: [f32; 3] = anchor(&Byml::parse(&raw[BASE])?.root)?;
    let new: Flight = path(&flight(&raw[OWL], &raw[LINK], &raw[CAMERA], was)?, x)?;
    let [owl, link, camera] = &mut raw[OWL..=CAMERA] else {
        return Err(E::Format("owl exit: a flight file is missing"));
    };
    write_flight(owl, link, camera, x.at, &new)?;
    let now: Flight = flight(owl, link, camera, x.at)?;
    for b in [owl, link, camera] {
        rename_inside(b, EVENT, x.name)?;
    }
    raw[FLOW] = scene_flow(&raw[FLOW], x, &now.camera)?;
    raw[TRAILS] = trail_flow(&raw[TRAILS], x)?;
    raw[BASE] = base_file(&raw[BASE], x.map, x.at)?;
    write_all(&paths(x.name), raw, &ids, outs)?;
    register(rf, have, outs, &Twin { was: EVENT, name: x.name, map: x.map }, setting_row, |r| analyzed_row(r, &now.camera))
}

pub fn stage(rf: &mut Romfs, have: Have, outs: &mut Vec<Out>) -> Res<()> {
    for x in &EXITS {
        stage_one(rf, have, outs, x)?;
    }
    let kids: Vec<(String, String)> = EXITS.iter().map(|x| (TALK_EVENT.to_string(), x.name.to_string())).collect();
    stack(rf, outs, have, ANALYZED_TABLE, |b| {
        edited(b, |y| match add_children(y, &kids) {
            n if n == kids.len() => Ok(()),
            _ => Err(E::Format("owl exit: the owl's talk event lists no scenes")),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fres::path::distance;
    use crate::qol::owl_flight::length;
    use crate::rsizetable::{self, Rst};
    use crate::staging::grow_out;
    use std::path::PathBuf as PB;

    const STEPS: usize = 5;
    const PARTICLES: usize = 6;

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

    fn open(rf: &mut Romfs, outs: &[Out], p: &str) -> Vec<u8> {
        let o: &Out = outs.iter().find(|o| o.path == p).unwrap();
        if p.ends_with(".zs") { rf.zs.decompress(&o.z).unwrap() } else { o.z.clone() }
    }

    fn row(y: &Byml, k: &str) -> Node {
        let rows: &[Node] = y.root.as_arr().unwrap();
        rows[rows.binary_search_by(|r| id(r).as_bytes().cmp(k.as_bytes())).unwrap()].clone()
    }

    fn loaded(rf: &mut Romfs, outs: Option<&[Out]>, e: &str, at: [f32; 3]) -> Flight {
        let f: Vec<Vec<u8>> = paths(e)[OWL..=CAMERA].iter().map(|p| match outs {
            Some(o) => open(rf, o, p),
            None => rf.read_zs(p).unwrap(),
        }).collect();
        flight(&f[0], &f[1], &f[2], at).unwrap()
    }

    fn vanilla(rf: &mut Romfs) -> Flight {
        let at: [f32; 3] = anchor(&Byml::parse(&rf.read(&paths(EVENT)[BASE]).unwrap()).unwrap().root).unwrap();
        loaded(rf, None, EVENT, at)
    }

    fn at(n: &Node, k: &str) -> [f64; 3] {
        crate::fres::scene::vec3(n.get(k).unwrap()).unwrap().map(f64::from)
    }

    #[test]
    fn feat_the_names_and_flags_follow_the_event() {
        for (x, played) in EXITS.iter().zip([KAKARIKO_PLAYED, ZORA_PLAYED, MARKET_PLAYED]) {
            assert!(x.name.len() >= EVENT.len());
            assert_eq!(played, format!("HavePlayedEvent.{}", x.name));
            assert_eq!(size_peer(&paths(x.name)[LINK]), Some(paths(EVENT)[LINK].clone()));
        }
        assert_eq!(size_peer(&paths(EVENT)[LINK]), None);
        let mut all: Vec<String> = clones();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 8 * EXITS.len());
    }

    #[test]
    fn feat_each_terrain_is_the_one_its_map_names() {
        let Some(rf) = game() else { return };
        for x in EXITS {
            let y: Byml = Byml::parse(&rf.read(&format!("Banc/GameBancParam/{}.game__banc__GameBancParam.bgyml", x.map)).unwrap()).unwrap();
            assert_eq!(y.root.get("TerrainSceneName").and_then(|t| t.as_str()), Some(x.terrain), "{}", x.map);
        }
    }

    #[test]
    fn feat_the_written_flights_are_the_approved_paths() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        for (x, (long, fast)) in EXITS.iter().zip([(319.0, 0.336), (202.2, 0.273), (344.3, 0.375)]) {
            flies(&mut rf, &outs, x, long, fast);
        }
    }

    fn flies(rf: &mut Romfs, outs: &[Out], x: &Exit, long: f64, fast: f64) {
        let base: Byml = Byml::parse(&open(rf, outs, &paths(x.name)[BASE])).unwrap();
        assert_eq!(anchor(&base.root).unwrap(), x.at);
        assert_eq!(base.root.get("MayaLocationParam").unwrap().get("BancParamName"), Some(&banc(x.map)));
        let now: Flight = loaded(rf, Some(outs), x.name, x.at);
        let old: Flight = vanilla(rf);
        let want: Flight = take_off(&old, x.way, HOLD, BLEND).unwrap();
        assert_eq!(now.owl.len(), 1100);
        let mut worst: [f64; 5] = [0.0; 5];
        for i in 0..1100 {
            let d: [f64; 5] = [
                distance(now.owl[i].pos, want.owl[i].pos),
                distance(now.link[i].pos, want.link[i].pos),
                distance(now.camera[i].pos, want.camera[i].pos),
                distance(now.camera[i].look, want.camera[i].look),
                distance(now.owl[i].rot, want.owl[i].rot).max(distance(now.link[i].rot, want.link[i].rot)),
            ];
            worst = [0, 1, 2, 3, 4].map(|k| worst[k].max(d[k]));
        }
        println!("{}: length {:.1}, top speed {:.3}, worst owl, link, camera, look-at, turn: {worst:?}", x.name, length(&now), top_speed(&now));
        assert!(worst.iter().all(|w| *w < 0.02), "{} {worst:?}", x.name);
        assert!((length(&now) - long).abs() < 0.5 && (top_speed(&now) - fast).abs() < 0.002, "{}", x.name);
        assert!(top_speed(&now) <= TOP_SPEED, "{}", x.name);
        assert!(distance(now.owl[0].pos, x.way[0]) < 0.02 && distance(now.owl[1099].pos, x.way[x.way.len() - 1]) < 0.02);
        for (k, p) in x.way.iter().enumerate().skip(1) {
            let (f, near): (usize, f64) = now.owl.iter().map(|o| distance(o.pos, *p)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            println!("{} passes {p:?} at {near:.3} on frame {f}", x.name);
            assert!(near < 0.25 || (k == 1 && f < HOLD + BLEND), "{} passes {p:?} at {near} on frame {f}", x.name);
        }
        for f in [0, 60, 120, 549, 1099] {
            println!("frame {f}: owl {:?} camera {:?} look {:?}", now.owl[f].pos, now.camera[f].pos, now.camera[f].look);
        }
    }

    #[test]
    fn feat_the_scenes_keep_the_owl_and_link_and_lose_the_gorons() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        for x in &EXITS {
            plays(&mut rf, &outs, x);
        }
    }

    fn plays(rf: &mut Romfs, outs: &[Out], x: &Exit) {
        let p: [String; 8] = paths(x.name);
        let (a, b): (Bf, Bf) = (Bf::parse(&rf.read_zs(&paths(EVENT)[FLOW]).unwrap()).unwrap(), Bf::parse(&open(rf, outs, &p[FLOW])).unwrap());
        let (s, t): (&Timeline, &Timeline) = (&a.tls[0], &b.tls[0]);
        assert_eq!((b.name.as_str(), t.name.as_str(), t.dur), (x.name, x.name, 1100.0));
        assert_eq!((t.actors.len(), t.clips.len(), t.trigs.len()), (s.actors.len() - 3, s.clips.len() - 3, 2 * (s.clips.len() - 3)));
        hides_the_perched_owl(t);
        let who = |t: &Timeline, c: &Clip| format!("{}.{} {} {}", t.actors[usize::from(c.actor)].name, t.actors[usize::from(c.actor)].actions[usize::from(c.act)], c.start, c.dur);
        let kept: Vec<&Clip> = s.clips.iter().filter(|c| !LEFT_OUT.iter().any(|l| s.actors[usize::from(c.actor)].name.starts_with(l))).collect();
        assert_eq!(kept.iter().map(|c| who(s, c)).collect::<Vec<String>>(), t.clips[..t.clips.len() - 1].iter().map(|c| who(t, c)).collect::<Vec<String>>());
        let ends = |t: &Timeline| t.trigs.iter().map(|g| (who(t, &t.clips[usize::from(g.clip)]), g.kind)).filter(|g| !g.0.starts_with(PERCHED) && !LEFT_OUT.iter().any(|l| g.0.starts_with(l))).collect::<Vec<(String, u8)>>();
        assert_eq!(ends(s), ends(t));
        let all: Vec<&str> = t.actors.iter().filter_map(|a| a.params.as_ref()).chain(t.clips.iter().filter_map(|c| c.params.as_ref())).flat_map(|c| c.items.iter().flat_map(|x| x.1.strings())).collect();
        assert!(all.iter().all(|s| !s.contains(EVENT) || s.starts_with(SHARED)));
        assert_eq!(all.iter().filter(|s| s.contains(x.name)).count(), 2);
        assert!(!all.iter().any(|s| s.contains("DeathMountainTrail") || s.contains("Goron")));
        let ground: Vec<&Val> = t.clips.iter().filter(|c| t.actors[usize::from(c.actor)].actions[usize::from(c.act)] == TERRAIN).map(|c| c.params.as_ref().unwrap().get("SceneName").unwrap()).collect();
        assert_eq!(ground, [&Val::Str(x.terrain.to_string()); TERRAIN_COUNT]);
        let e: Bf = Bf::parse(&open(rf, outs, &p[TRAILS])).unwrap();
        assert_eq!(e.tls[0].name, format!("{}_Effect", x.name));
        assert_eq!(e.tls[0].clips, Bf::parse(&rf.read_zs(&paths(EVENT)[TRAILS]).unwrap()).unwrap().tls[0].clips);
        for i in [STEPS, PARTICLES] {
            assert_eq!(open(rf, outs, &p[i]), rf.read_zs(&paths(EVENT)[i]).unwrap());
        }
        for i in OWL..=CAMERA {
            let (was, now): (Vec<u8>, Vec<u8>) = (rf.read_zs(&paths(EVENT)[i]).unwrap(), open(rf, outs, &p[i]));
            assert_eq!(was.len() == now.len(), x.name.len() == EVENT.len());
            assert!(!now.windows(EVENT.len()).any(|w| w == EVENT.as_bytes()));
            holds_its_name(&was, &now, x.name);
        }
    }

    fn hides_the_perched_owl(t: &Timeline) {
        let (owl, clip): (&Actor, &Clip) = (t.actors.last().unwrap(), t.clips.last().unwrap());
        let navi: usize = t.actors.iter().position(|a| a.name == HIDDEN).unwrap();
        let was: usize = t.clips.iter().position(|c| usize::from(c.actor) == navi).unwrap();
        assert_eq!((owl.name.as_str(), owl.actions.as_slice()), (PERCHED, [HIDE.to_string()].as_slice()));
        assert_eq!(t.actors.iter().filter(|a| a.name == PERCHED).count(), 1);
        let p: &Cont = owl.params.as_ref().unwrap();
        assert!(p.get(OWN_BIND).is_none());
        assert_eq!(p.items.len() + 1, t.actors[navi].params.as_ref().unwrap().items.len());
        assert_eq!((usize::from(clip.actor), clip.start, clip.dur), (t.actors.len() - 1, 0.0, t.dur));
        assert_eq!(clip.params, t.clips[was].params);
        let kinds = |i: usize| t.trigs.iter().filter(|g| usize::from(g.clip) == i).map(|g| g.kind).collect::<Vec<u8>>();
        assert_eq!(kinds(t.clips.len() - 1), kinds(was));
        assert_eq!(kinds(was).len(), 2);
    }

    fn holds_its_name(was: &[u8], now: &[u8], to: &str) {
        let at: usize = ptr_at(now, NAME_PTR).unwrap();
        assert_eq!(name(now, at).unwrap(), name(was, ptr_at(was, NAME_PTR).unwrap()).unwrap().replace(EVENT, to));
        assert_eq!(u32_at(now, NAME_AT).unwrap() as usize, at + 2);
        assert_eq!(u32_at(now, rlt::SIZE_AT).unwrap() as usize, now.len());
        let table: usize = rlt::offset(now).unwrap();
        assert_eq!((table % 8, u32_at(now, table + 4).unwrap() as usize), (0, table));
        let (a, b): (Vec<Section>, Vec<Section>) = (rlt::read(was).unwrap(), rlt::read(now).unwrap());
        let sorted = |v: &[Section]| -> Vec<Vec<usize>> {
            v.iter().map(|s| {
                let mut o: Vec<usize> = s.slots.clone();
                o.sort_unstable();
                o
            }).collect()
        };
        assert_eq!(sorted(&a), sorted(&b));
        assert!(b[0].size <= table && b[1..].iter().all(|s| (s.pos, s.size) == (b[0].size, 0)));
        for s in a[0].slots.iter().filter(|s| **s != NAME_PTR) {
            assert_eq!(ptr_at(was, *s).unwrap(), ptr_at(now, *s).unwrap(), "{to} slot {s:#x}");
        }
        let pool: usize = ptr_at(now, POOL_PTR).unwrap() - POOL_HEAD;
        assert_eq!(pool + u32_at(now, POOL_SIZE).unwrap() as usize, b[0].size);
        assert_eq!(pool + u32_at(now, pool + 8).unwrap() as usize, table);
        let mut o: usize = pool + POOL_HEAD;
        for _ in 0..=u32_at(now, pool + 0x10).unwrap() {
            let n: usize = name(now, o).unwrap().len();
            assert_eq!(now[o + 2 + n], 0);
            o = align(o + n + 3, 2);
        }
        assert_eq!(o, align(b[0].size, 2));
    }

    #[test]
    fn feat_a_short_name_or_a_second_rename_is_refused() {
        let Some(mut rf) = game() else { return };
        let mut b: Vec<u8> = rf.read_zs(&paths(EVENT)[CAMERA]).unwrap();
        assert!(rename_inside(&mut b, EVENT, "Ootrr_Owl").is_err());
        rename_inside(&mut b, EVENT, MARKET).unwrap();
        assert!(rename_inside(&mut b, EVENT, MARKET).is_err());
    }

    #[test]
    fn feat_the_camera_rules_give_the_games_own_row_for_the_games_own_flight() {
        let Some(mut rf) = game() else { return };
        let old: Flight = vanilla(&mut rf);
        let y: Byml = rf.read_byml(ANALYZED_TABLE).unwrap();
        let was: Node = row(&y, EVENT);
        let mut now: Node = was.clone();
        analyzed_row(&mut now, &old.camera).unwrap();
        for k in ["CameraAt", "CameraPos", "CameraUp"] {
            let [a, b]: [[f64; 3]; 2] = [&was, &now].map(|r| at(r.get("RecordedCameraInfoLastFrame").unwrap(), k));
            assert!(distance(a, b) < 0.001, "{k} {a:?} {b:?}");
        }
        let [a, b]: [[f64; 3]; 2] = [&was, &now].map(|r| at(r.get("FixedTerrainCalcCenterInfo").unwrap(), "CalcCenter"));
        assert!(distance(a, b) < 0.001, "{a:?} {b:?}");
        for i in 0..2 {
            let [a, b]: [[f64; 3]; 2] = [&was, &now].map(|r| at(&r.get("AdditionalTraversePosInfo").unwrap().as_arr().unwrap()[i], "TraversePos"));
            assert!(distance(a, b) < 0.01, "{i} {a:?} {b:?}");
        }
    }

    #[test]
    fn feat_every_table_finds_the_new_scenes_and_keeps_its_other_rows() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let same = |e: &str| e.to_string();
        for (t, key) in [(SETTING_TABLE, &same as &dyn Fn(&str) -> String), (ANALYZED_TABLE, &same), (BASE_TABLE, &base_id), (META_TABLE, &meta_id)] {
            let new: [String; 3] = EXITS.map(|x| key(x.name));
            let (a, b): (Byml, Byml) = (rf.read_byml(t).unwrap(), Byml::parse(&open(&mut rf, &outs, t)).unwrap());
            let (a, b): (&[Node], &[Node]) = (a.root.as_arr().unwrap(), b.root.as_arr().unwrap());
            assert!(b.windows(2).all(|w| id(&w[0]).as_bytes() < id(&w[1]).as_bytes()), "{t}");
            assert_eq!(b.len(), a.len() + EXITS.len());
            let rest: Vec<&Node> = b.iter().filter(|r| !new.iter().any(|k| k == id(r))).collect();
            assert_eq!(rest.len(), a.len());
            let changed: Vec<&str> = a.iter().zip(&rest).filter(|(x, y)| x != *y).map(|(x, _)| id(x)).collect();
            assert_eq!(changed, if t == ANALYZED_TABLE { vec![TALK_EVENT] } else { vec![] });
        }
        let y: Byml = Byml::parse(&open(&mut rf, &outs, ANALYZED_TABLE)).unwrap();
        assert_eq!(row(&y, TALK_EVENT).get("ChildEventList"), Some(&Node::Arr([EVENT, KAKARIKO, ZORA, MARKET].map(|s| Node::Str(s.to_string())).to_vec())));
        let lists: [Byml; 2] = [rf.read_byml(EFFECTS).unwrap(), Byml::parse(&open(&mut rf, &outs, EFFECTS)).unwrap()];
        let [was, now]: [Vec<&str>; 2] = [0, 1].map(|i: usize| lists[i].root.get("EsetbList").unwrap().as_arr().unwrap().iter().map(|s| s.as_str().unwrap()).collect());
        assert_eq!(now.iter().filter(|s| !EXITS.iter().any(|x| x.name == **s)).collect::<Vec<&&str>>(), was.iter().collect::<Vec<&&str>>());
        let falls = |v: &[&str]| v.windows(2).filter(|w| w[0].to_lowercase() > w[1].to_lowercase()).count();
        assert_eq!(falls(&now), falls(&was));
        for x in &EXITS {
            listed(&mut rf, &outs, x);
        }
    }

    fn listed(rf: &mut Romfs, outs: &[Out], x: &Exit) {
        let e: &str = x.name;
        let y: Byml = Byml::parse(&open(rf, outs, SETTING_TABLE)).unwrap();
        let r: Node = row(&y, e);
        assert_eq!(r.get("TimelineFileName"), Some(&Node::Str(format!("Work/Event/EventFlow/{e}.evtm"))));
        assert_eq!(r.get("SubTimelineNames"), Some(&Node::Arr(vec![Node::Str(format!("Work/Event/EventFlow/{e}_Effect.evtm"))])));
        assert_eq!(r.get("EventBaseSetting"), Some(&Node::Str(base_id(e))));
        assert_eq!(r.get("EventXLinkSetting").unwrap().get("SLinkUserName"), Some(&Node::Str(EVENT.to_string())));
        let more: &Node = r.get("ExtraResources").unwrap();
        assert_eq!(more.get("EventAS"), row(&y, EVENT).get("ExtraResources").unwrap().get("EventAS"));
        assert_eq!(more.get("EventModelAnimations").unwrap().as_arr().unwrap().len(), 2);
        assert!(more.get("CameraAnimation").unwrap().as_str().unwrap().contains(e));
        let y: Byml = Byml::parse(&open(rf, outs, ANALYZED_TABLE)).unwrap();
        let now: Flight = loaded(rf, Some(outs), e, x.at);
        let r: Node = row(&y, e);
        assert!(distance(at(r.get("FixedTerrainCalcCenterInfo").unwrap(), "CalcCenter"), now.camera[0].pos) < 0.001);
        assert!(distance(at(r.get("RecordedCameraInfoLastFrame").unwrap(), "CameraPos"), now.camera[1099].pos) < 0.001);
        let y: Byml = Byml::parse(&open(rf, outs, BASE_TABLE)).unwrap();
        assert_eq!(row(&y, &base_id(e)).get("MayaLocationParam").unwrap().get("BancParamName"), Some(&banc(x.map)));
        let y: Byml = Byml::parse(&open(rf, outs, EFFECTS)).unwrap();
        assert!(y.root.get("BinaryDict").unwrap().get(e).is_some());
        assert_eq!(y.root.get("EsetbList").unwrap().as_arr().unwrap().iter().filter(|s| s.as_str() == Some(e)).count(), 1);
    }

    #[test]
    fn feat_every_new_file_gets_the_size_entry_of_the_file_it_copies() {
        let Some(mut rf) = game() else { return };
        let outs: Vec<Out> = staged(&mut rf);
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        for o in &outs {
            let was: Option<u32> = t.get(&o.path);
            grow_out(&mut rf, &mut t, o).unwrap();
            let now: u32 = t.get(&o.path).unwrap();
            println!("{}: {was:?} -> {now} for {} bytes", o.path, o.new);
            match size_peer(&o.path) {
                Some(p) => {
                    let peer: u32 = t.get(&p).unwrap();
                    assert!(was.is_none() && now + 2048 >= peer, "{}", o.path);
                }
                None => assert!(now > was.unwrap(), "{}", o.path),
            }
        }
        assert_eq!(outs.len(), clones().len() + 5);
    }
}
