use std::path::Path as P;

use crate::ainb::build::Spec;
use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml, Node};
use crate::difficulty::hook::switch;
use ootrr_game::elink::{self, Link, Param, TEXT};
use crate::error::{Error as E, Res};
use crate::murmur::murmur3_32;
use crate::pickup_pack::{rows, PACK_DICT};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::{self, Committed, Out};
use crate::zs;

pub const SETTING: &str = "new_years_nights";
pub const NUM: u16 = 1231;
pub const LABEL: &str = "New Years Nights";
pub const TIP: &str = "Fireworks light up the sky over Hyrule Field at night.";

pub const BASE: &str = "EftLoc_GanonCastleThunder_00";
pub const BOOM: &str = "EftLoc_BasicThunder_00";
pub const SOUND: &str = "EftLoc_OotrrFireworkBoom";
pub const FILES: &str = "Effect/EffectFileInfo.Product.110.Nin_Ounce_NVN2.byml.zs";
pub const KAK_SMOKE: &str = "Env_Smoke_Kakariko_01";
pub const KAK_FILE: &str = "EftLoc_DeathMtTrail_Kakariko_Fire_00";
pub const PUFF: &str = "Obj_BombFlower_Appear_Smoke_00";
pub const FLAME: &str = "Wpn_NormalArrow_Burn_Loop_00";
pub const ORB: &str = "Npc_Navi_Wait_00";
pub const GROUP: &str = "Eftloc_GoronCity_RiseSmoke_00";
pub const KEY: &str = "thunder";
pub const LIGHT: &str = "Ply_Burn_PoinrLight_00";
pub const LOD: &str = "Component/LODParam/EffectSoundEmitter_Default.engine__component__LODParam.bgyml";
const EMIT: &str = "OneShotXLinkEmitThunder";
const NIGHT: &str = "QueryTimeDivision";
const HEAP_ROOM: i32 = 0x8000;
const HASH: u64 = 0x4E59_4E49_4748_0000;
const FAR: f32 = 5000.0;

const RUNTIME_NAME: u32 = 1;
const DELAY: u32 = 6;
const DURATION: u32 = 7;
const MATRIX: u32 = 10;
const SCALE: u32 = 13;
const POS_Y: u32 = 15;
const RGB: [u32; 3] = [20, 21, 22];
const BITS: u32 = 29;
const SOUND_DELAY: u32 = 14;

pub const SITES: [([f32; 3], [usize; 2]); 7] = [
    ([100.0, 150.0, 200.0], [0, 1]),
    ([200.0, 160.0, 40.0], [2, 3]),
    ([0.0, 150.0, 60.0], [4, 0]),
    ([-280.0, 140.0, 180.0], [1, 2]),
    ([190.0, 163.0, 300.0], [3, 4]),
    ([-150.0, 140.0, 430.0], [0, 3]),
    ([-60.0, 150.0, 215.0], [1, 4]),
];
pub const MAPS: [&str; 2] = ["Banc/HyruleField/HyruleField_Child_Dynamic.bcett.byml.zs", "Banc/HyruleField/HyruleField_Adult_Dynamic.bcett.byml.zs"];

pub struct Shell {
    pub name: &'static str,
    pub effect: &'static str,
    pub rgb: [f32; 3],
    pub scale: f32,
    pub spark: (&'static str, f32),
    pub smoke: (&'static str, f32),
    pub height: f32,
    pub reach: [f32; 2],
}

pub const SHELLS: [Shell; 5] = [
    Shell { name: "EftLoc_OotrrFirework_Red", effect: "Wpn_Explosion_Air_00", rgb: [1.0, 0.1, 0.1], scale: 8.0, spark: (FLAME, 12.0), smoke: (KAK_SMOKE, 0.5), height: 80.0, reach: [100.0, 200.0] },
    Shell { name: "EftLoc_OotrrFirework_Gold", effect: "RctHit_Arrow_Light_Finish_00", rgb: [1.0, 0.8, 0.2], scale: 20.0, spark: (ORB, 12.0), smoke: (KAK_SMOKE, 1.0), height: 100.0, reach: [140.0, 260.0] },
    Shell { name: "EftLoc_OotrrFirework_Green", effect: "Wpn_ItemArrowLight_ShootEnd_00", rgb: [0.2, 1.0, 0.3], scale: 20.0, spark: (ORB, 12.0), smoke: (PUFF, 20.0), height: 70.0, reach: [90.0, 180.0] },
    Shell { name: "EftLoc_OotrrFirework_Blue", effect: "Obj_Heart_Countainer_Get_00", rgb: [0.2, 0.4, 1.0], scale: 20.0, spark: (FLAME, 12.0), smoke: (KAK_SMOKE, 0.5), height: 100.0, reach: [120.0, 240.0] },
    Shell { name: "EftLoc_OotrrFirework_Purple", effect: "Obj_TokenGold_GetAir_00", rgb: [0.8, 0.2, 1.0], scale: 20.0, spark: (ORB, 12.0), smoke: (PUFF, 20.0), height: 80.0, reach: [80.0, 160.0] },
];

pub const WAIT: [f32; 2] = [120.0, 330.0];
pub const CLIMB: f32 = 45.0;
pub const SPARKS: usize = 12;
pub const SPARK_FRAMES: f32 = 5.0;
pub const LIGHT_SCALE: f32 = 40.0;
pub const LIGHT_FRAMES: f32 = 30.0;
pub const SMOKE_AFTER: f32 = 10.0;
pub const SMOKE_FRAMES: f32 = 30.0;

const SPARE: u64 = 0x4000;

pub fn spare_size(t: &Rst, pack: &str, file: &str, len: usize) -> Option<u32> {
    let s: &Shell = SHELLS.iter().find(|s| pack == pack_path(s.name))?;
    if t.get(&file.replace(s.name, BASE)).is_some() {
        return None;
    }
    u32::try_from(rsizetable::align(len as u64) + SPARE).ok()
}

pub fn pack_peer(pack: &str) -> Option<String> {
    SHELLS.iter().any(|s| pack == pack_path(s.name)).then(|| pack_path(BASE))
}

fn pack_path(name: &str) -> String {
    format!("Pack/Actor/{name}.pack.zs")
}

fn stored(l: &Link, v: f32, slack: f32) -> Res<u32> {
    let i: u32 = l.nearest_f32(v, 0.0, 1000.0).ok_or(E::Format("new year: the link table stores no numbers"))?;
    let got: f32 = l.direct(i as usize).map(f32::from_bits).unwrap_or(f32::NAN);
    if (got - v).abs() <= slack {
        Ok(i)
    } else {
        Err(E::Msg(format!("new year: the link table has nothing near {v}, the closest is {got}")))
    }
}

struct Part<'a> {
    effect: &'a str,
    scale: f32,
    height: f32,
    rgb: Option<[f32; 3]>,
    delay: f32,
    frames: Option<f32>,
}

fn call(l: &mut Link, key: &str, x: &Part) -> Res<Param> {
    let u: usize = l.user(BASE).ok_or(E::Format("new year: the thunder has no effect user"))?;
    let c: usize = l.find_key(u, KEY).ok_or(E::Format("new year: the thunder has no effect"))?;
    let base: Param = l.param_at(l.users[u].calls[c].param_pos()).cloned().ok_or(E::Format("new year: the thunder effect has no parameters"))?;
    if base.pairs().iter().map(|p| p.0).collect::<Vec<u32>>() != [0, RUNTIME_NAME, MATRIX, BITS] {
        return Err(E::Format("new year: the thunder effect is not the one this was made for"));
    }
    let effect_at: usize = l.find_name(x.effect).ok_or_else(|| E::Msg(format!("new year: the game has no effect {}", x.effect)))?;
    let key_at: usize = l.add_name(key)?;
    let mut p: Param = base.with(0, (TEXT << 24) | key_at as u32)?.with(RUNTIME_NAME, (TEXT << 24) | effect_at as u32)?;
    p = p.with(SCALE, stored(l, x.scale, 0.02 * x.scale)?)?.with(POS_Y, stored(l, x.height, 3.0)?)?;
    if let Some(rgb) = x.rgb {
        for (bit, v) in RGB.iter().zip(rgb) {
            p = p.with(*bit, stored(l, v, 0.02)?)?;
        }
    }
    if x.delay > 0.0 {
        p = p.with(DELAY, stored(l, x.delay, 1.5)?)?;
    }
    if let Some(f) = x.frames {
        p = p.with(DURATION, stored(l, f, 0.5)?)?;
    }
    Ok(p)
}

fn parts(s: &Shell) -> Vec<(String, Part<'static>)> {
    let mut v: Vec<(String, Part)> = Vec::new();
    for i in 0..SPARKS {
        let t: f32 = i as f32 / SPARKS as f32;
        let height: f32 = s.height * (1.0 - (1.0 - t).powf(1.6));
        v.push((format!("OotrrSpark{i:02}"), Part { effect: s.spark.0, scale: s.spark.1, height, rgb: Some(s.rgb), delay: CLIMB * t, frames: Some(SPARK_FRAMES) }));
    }
    v.push(("OotrrBurst".into(), Part { effect: s.effect, scale: s.scale, height: s.height, rgb: Some(s.rgb), delay: CLIMB, frames: None }));
    v.push(("OotrrLight".into(), Part { effect: LIGHT, scale: LIGHT_SCALE, height: s.height, rgb: Some(s.rgb), delay: CLIMB, frames: Some(LIGHT_FRAMES) }));
    v.push(("OotrrSmoke".into(), Part { effect: s.smoke.0, scale: s.smoke.1, height: s.height, rgb: None, delay: CLIMB + SMOKE_AFTER, frames: Some(SMOKE_FRAMES) }));
    v
}

pub fn link(raw: &[u8]) -> Res<Vec<u8>> {
    let mut l: Link = Link::parse(raw)?;
    for s in &SHELLS {
        let mut kids: Vec<(String, Param)> = Vec::new();
        for (key, x) in parts(s) {
            let p: Param = call(&mut l, &key, &x)?;
            kids.push((key, p));
        }
        let kids: Vec<(&str, Param)> = kids.iter().map(|(k, p)| (k.as_str(), p.clone())).collect();
        l.add_blend_user(s.name, GROUP, KEY, &kids)?;
    }
    l.write()
}

pub fn sound(raw: &[u8]) -> Res<Vec<u8>> {
    let mut l: Link = Link::parse(raw)?;
    let late: u32 = stored(&l, CLIMB, 0.5)?;
    l.copy_user(SOUND, BOOM, |p| p.with(SOUND_DELAY, late))?;
    l.write()
}

pub fn files(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let d: &mut Node = y.root.get_mut("BinaryDict").ok_or(E::Format("new year: the effect file list has no users"))?;
    if d.get(KAK_FILE).and_then(|n| n.as_str()) != Some(KAK_FILE) {
        return Err(E::Format("new year: the Kakariko smoke has no effect file"));
    }
    for s in SHELLS.iter().filter(|s| s.smoke.0 == KAK_SMOKE) {
        d.set(s.name, Node::Str(KAK_FILE.to_string()));
    }
    y.write()
}

pub fn graph(raw: &[u8], title: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let [emit] = a.find_els(EMIT)[..] else {
        return Err(E::Format("new year: the thunder graph does not have one emit node"));
    };
    let (p, j): (usize, usize) = a.parent_of(emit)?;
    let time: usize = a.add_node(&Spec::query(NIGHT, "ootrr firework time").out(1, "IsDayTime").spare(1, "IsNightTime"))?;
    let rest: usize = a.add_node(&Spec::node("ExecuteGenericSetResultSuccess", "ootrr firework day"))?;
    let gate: usize = a.add_node(&switch("ootrr firework gate", time, rest, emit))?;
    a.params[p].plugs[j].a = gate as u32;
    retitle(&mut a, title);
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("new year: the launcher graph fails its audit: {}", bad.join("; "))));
    }
    a.write()
}

fn swap(n: &mut Node, from: &str, to: &str) {
    match n {
        Node::Str(s) if s.contains(from) => *s = s.replace(from, to),
        Node::Arr(v) => v.iter_mut().for_each(|x| swap(x, from, to)),
        Node::Map(m) => m.iter_mut().for_each(|(_, x)| swap(x, from, to)),
        _ => {}
    }
}

fn number(y: &mut Byml, k: &str, v: f32) -> Res<()> {
    match y.root.get_mut(k) {
        Some(n @ Node::F32(_)) => {
            *n = Node::F32(v);
            Ok(())
        }
        _ => Err(E::Msg(format!("new year: the launcher's parameters have no {k}"))),
    }
}

pub fn pack(base: &[Entry], s: &Shell) -> Res<Vec<u8>> {
    let mut out: Vec<Entry> = Vec::new();
    let lod: String = format!("Component/LODParam/{}.engine__component__LODParam.bgyml", s.name);
    for e in base {
        if !e.name.contains(BASE) {
            out.push(e.clone());
            if e.name == LOD {
                let mut y: Byml = Byml::parse(&e.data)?;
                number(&mut y, "ForbidPushJobDistance", FAR)?;
                out.push(Entry { name: lod.clone(), data: y.write()? });
            }
            continue;
        }
        let name: String = e.name.replace(BASE, s.name);
        if name.ends_with(".ainb") {
            out.push(Entry { name, data: graph(&e.data, &format!("{}.root", s.name))? });
            continue;
        }
        let mut y: Byml = Byml::parse(&e.data)?;
        swap(&mut y.root, BASE, s.name);
        if name.starts_with("Component/SLink/") {
            y.root.set("UserName", Node::Str(SOUND.to_string()));
        } else if name.starts_with("Actor/") {
            y.root.get_mut("Components").ok_or(E::Format("new year: the launcher has no components"))?.set("LODRef", Node::Str(format!("?{lod}")));
        } else if name.starts_with("GameParameter/EftLoc_BasicThunderParam/") {
            for (k, v) in [("MinRadius", s.reach[0]), ("MaxRadius", s.reach[1]), ("MinWaitFrame", WAIT[0]), ("MaxWaitFrame", WAIT[1])] {
                number(&mut y, k, v)?;
            }
        }
        out.push(Entry { name, data: y.write()? });
    }
    if !out.iter().any(|e| e.name == lod) {
        return Err(E::Format("new year: the thunder pack has no distance settings"));
    }
    sarc::write(&out)
}

fn actor_rows(actors: &[u8], games: &[u8]) -> Res<(Vec<u8>, Vec<u8>)> {
    let (mut a, mut g): (Byml, Byml) = (Byml::parse(actors)?, Byml::parse(games)?);
    let heap: i32 = rows::own_heap(&a, BASE)? + HEAP_ROOM;
    for s in &SHELLS {
        let mut r: Node = rows::actor_row(rows::need(&a, BASE, rows::ACTOR_INFO)?, s.name, heap);
        r.set("ELinkUserName", Node::Str(s.name.to_string()));
        r.set("SLinkUserName", Node::Str(SOUND.to_string()));
        let base: &Node = rows::need(&g, BASE, rows::GAME_ACTOR_INFO)?;
        let q: Node = rows::game_row(base, base, s.name);
        if rows::insert(&mut a, r)? != rows::insert(&mut g, q)? {
            return Err(E::Format("new year: the two actor tables disagree"));
        }
    }
    Ok((a.write()?, g.write()?))
}

pub fn place(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let l: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|n| n.as_arr_mut()).ok_or(E::Format("new year: a map has no actors"))?;
    let all = SITES.iter().flat_map(|(at, shells)| shells.iter().map(move |i| (at, &SHELLS[*i])));
    for (i, (at, s)) in all.enumerate() {
        let h: u64 = HASH + i as u64;
        if l.iter().any(|x| matches!(x.get("Hash"), Some(Node::U64(v)) if *v == h)) {
            return Err(E::Format("new year: a map already holds a firework"));
        }
        l.push(Node::Map(vec![
            ("Gyaml".to_string(), Node::Str(s.name.to_string())),
            ("Hash".to_string(), Node::U64(h)),
            ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))])),
            ("SRTHash".to_string(), Node::U32(murmur3_32(&h.to_le_bytes(), 0))),
            ("Translate".to_string(), Node::Arr(at.iter().map(|v| Node::F32(*v)).collect())),
        ]));
    }
    y.write()
}

pub fn is_new(path: &str) -> bool {
    pack_peer(path).is_some()
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    staging::edit_staged(rf, more, work, elink::FILE, true, link)?;
    staging::edit_staged(rf, more, work, elink::SOUND_FILE, true, sound)?;
    staging::edit_staged(rf, more, work, FILES, true, files)?;
    let mut game: Vec<u8> = Vec::new();
    staging::edit_staged(rf, more, work, rows::GAME_ACTOR_INFO, true, |g| {
        game = g.to_vec();
        Ok(game.clone())
    })?;
    let mut games: Vec<u8> = Vec::new();
    staging::edit_staged(rf, more, work, rows::ACTOR_INFO, true, |a| {
        let (a, g): (Vec<u8>, Vec<u8>) = actor_rows(a, &game)?;
        games = g;
        Ok(a)
    })?;
    staging::edit_staged(rf, more, work, rows::GAME_ACTOR_INFO, true, |_| Ok(games))?;
    let base: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_path(BASE))?)?;
    for s in &SHELLS {
        let b: Vec<u8> = pack(&base, s)?;
        more.push(Out { path: pack_path(s.name), z: zs::compress_raw(&b, Some(PACK_DICT))?, old: 0, new: b.len() });
    }
    for m in MAPS {
        staging::edit_staged(rf, more, work, m, true, place)?;
    }
    Ok(())
}

fn has_boom(raw: &[u8]) -> Res<bool> {
    Ok(Link::parse(raw)?.user(SOUND).is_some())
}

fn table_of(mod_root: &P, rf: &mut Romfs) -> Res<Option<(std::path::PathBuf, Vec<u8>)>> {
    let p: std::path::PathBuf = mod_root.join("romfs").join(elink::SOUND_FILE);
    if !p.is_file() {
        return Ok(None);
    }
    let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&p)?)?;
    Ok(Some((p, raw)))
}

pub fn built(mod_root: &P, romfs: &P) -> Res<bool> {
    if !mod_root.join("romfs").join(pack_path(SHELLS[0].name)).is_file() {
        return Ok(false);
    }
    Ok(table_of(mod_root, &mut Romfs::open(romfs)?)?.is_some())
}

pub fn keep_boom(mod_root: &P, romfs: &P) -> Res<()> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let Some((p, raw)) = table_of(mod_root, &mut rf)? else {
        return Ok(());
    };
    if has_boom(&raw)? {
        return Ok(());
    }
    let z: Vec<u8> = rf.read(elink::SOUND_FILE)?;
    std::fs::write(&p, zs::compress_raw(&sound(&raw)?, zs::dict_of(&z))?)?;
    Ok(())
}

pub fn testmod(root: &P, load: &P, name: &str) -> Res<Committed> {
    let mut rf: Romfs = Romfs::open(root)?;
    let mut outs: Vec<Out> = Vec::new();
    stage(&mut rf, &mut outs, &load.join("none"))?;
    staging::commit(&mut rf, load, name, &outs, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        Romfs::open(&p).ok()
    }

    #[test]
    fn the_new_effect_users_read_back_and_the_game_ones_are_untouched() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let raw: Vec<u8> = rf.read_zs(elink::FILE).unwrap();
        let was: Link = Link::parse(&raw).unwrap();
        let out: Vec<u8> = link(&raw).unwrap();
        let now: Link = Link::parse(&out).unwrap();
        assert_eq!(now.write().unwrap(), out);
        assert_eq!(now.users.len(), was.users.len() + SHELLS.len());
        assert!(now.hashes.windows(2).all(|w| w[0] < w[1]), "the user hashes stay sorted");
        for h in &was.hashes {
            let at = |l: &Link| l.slots[l.hashes.iter().position(|x| x == h).unwrap()];
            assert_eq!(now.users[at(&now)], was.users[at(&was)]);
        }
        let set: Vec<u8> = rf.read_zs("Effect/static.Nin_Ounce_NVN2.vsetb.byml.zs").unwrap();
        let has = |s: &str| set.windows(s.len() + 2).any(|w| w[0] == 0 && &w[1..=s.len()] == s.as_bytes() && w[s.len() + 1] == 0);
        for s in &SHELLS {
            assert!(has(s.effect) && has(LIGHT) && has(s.spark.0), "{} is in the set every scene loads", s.effect);
            assert!(has(s.smoke.0) || s.smoke.0 == KAK_SMOKE);
            let u: usize = now.user(s.name).unwrap();
            let c: usize = now.find_key(u, KEY).unwrap();
            assert_eq!(now.users[u].calls[c].asset(), elink::CONTAINER);
            let want = parts(s);
            assert_eq!(now.users[u].boxes, [3u32, 1, want.len() as u32, 0].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
            let mut last: f32 = -1.0;
            for (k, x) in want {
                let p: &Param = now.param_at(now.users[u].calls[now.find_key(u, &k).unwrap()].param_pos()).unwrap();
                assert_eq!(p.get(RUNTIME_NAME).and_then(|v| now.text(v)), Some(x.effect));
                let f = |bit: u32| p.get(bit).and_then(|v| now.direct(v as usize)).map(f32::from_bits);
                if k.starts_with("OotrrSpark") {
                    assert!(f(POS_Y).unwrap() > last, "the sparks climb");
                    last = f(POS_Y).unwrap();
                }
                assert!(x.effect == s.effect || f(DURATION).is_some(), "a looping effect needs an end");
                println!("{} {k} {}: y {:?} delay {:?} frames {:?} scale {:?}", s.name, x.effect, f(POS_Y), f(DELAY), f(DURATION), f(SCALE));
            }
        }
    }

    #[test]
    fn the_boom_is_the_storm_thunder_held_back() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let raw: Vec<u8> = rf.read_zs(elink::SOUND_FILE).unwrap();
        let was: Link = Link::parse(&raw).unwrap();
        assert!(was.write().unwrap() == raw, "the sound table rewrites byte for byte");
        let out: Vec<u8> = sound(&raw).unwrap();
        let now: Link = Link::parse(&out).unwrap();
        assert!(now.write().unwrap() == out);
        for h in &was.hashes {
            let at = |l: &Link| l.slots[l.hashes.iter().position(|x| x == h).unwrap()];
            assert_eq!(now.users[at(&now)], was.users[at(&was)]);
        }
        let (a, b) = (&now.users[now.user(BOOM).unwrap()], &now.users[now.user(SOUND).unwrap()]);
        assert_eq!((a.calls.len(), &a.boxes, a.head), (b.calls.len(), &b.boxes, b.head));
        for (x, y) in a.calls.iter().zip(&b.calls).filter(|c| c.0.asset() != elink::CONTAINER) {
            let (p, q) = (now.param_at(x.param_pos()).unwrap(), now.param_at(y.param_pos()).unwrap());
            assert_eq!(now.direct(q.get(SOUND_DELAY).unwrap() as usize).map(f32::from_bits), Some(CLIMB));
            let rest = |p: &Param| p.pairs().into_iter().filter(|v| v.0 != SOUND_DELAY).collect::<Vec<_>>();
            assert_eq!(rest(p), rest(q));
        }
    }

    #[test]
    fn the_effect_file_list_gains_only_the_shells_with_the_kakariko_smoke() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let raw: Vec<u8> = rf.read_zs(FILES).unwrap();
        let (was, now): (Byml, Byml) = (Byml::parse(&raw).unwrap(), Byml::parse(&files(&raw).unwrap()).unwrap());
        for k in ["EsetbList", "StaticEsetb", "StaticTexture"] {
            assert_eq!(was.root.get(k), now.root.get(k));
        }
        let list = |y: &Byml| match y.root.get("BinaryDict") {
            Some(Node::Map(m)) => m.clone(),
            _ => panic!("no users"),
        };
        let (a, b) = (list(&was), list(&now));
        assert!(b.windows(2).all(|w| w[0].0 < w[1].0), "the users stay sorted");
        let new: Vec<_> = b.iter().filter(|x| !a.contains(x)).map(|x| x.0.as_str()).collect();
        assert_eq!(new, ["EftLoc_OotrrFirework_Blue", "EftLoc_OotrrFirework_Gold", "EftLoc_OotrrFirework_Red"]);
        assert_eq!(b.len(), a.len() + 3);
        let set: Vec<u8> = rf.read_zs(&format!("Effect/{KAK_FILE}.Nin_Ounce_NVN2.vsetb.byml.zs")).unwrap();
        assert!(set.windows(KAK_SMOKE.len()).any(|w| w == KAK_SMOKE.as_bytes()));
    }

    #[test]
    fn a_launcher_fires_only_at_night_and_shares_no_changed_file_with_the_game() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let base: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_path(BASE)).unwrap()).unwrap();
        for s in &SHELLS {
            let es: Vec<Entry> = sarc::parse(&pack(&base, s).unwrap()).unwrap();
            for e in &es {
                match sarc::get(&base, &e.name) {
                    Some(b) => assert_eq!(b.data, e.data, "{} is a file of the game and stays as it is", e.name),
                    None => assert!(e.name.contains(s.name), "{}", e.name),
                }
            }
            let a: Ainb = Ainb::parse(&sarc::get(&es, &format!("AI/{}.root.ainb", s.name)).unwrap().data).unwrap();
            let emit: usize = a.find_els(EMIT)[0];
            let (gate, _) = a.parent_of(emit).unwrap();
            let time: usize = a.find_els(NIGHT)[0];
            let i = a.input(1, a.find_in(gate, 1, "Input").unwrap()).unwrap();
            assert_eq!((i.src, i.plug), (time as i16, 0), "the gate reads IsDayTime");
            assert_eq!(a.params[gate].group(2)[1].a as usize, emit, "the shell is the branch for not day");
            if s.name == SHELLS[0].name {
                println!("{}", crate::ainb::show::show(&a));
            }
        }
    }

    #[test]
    fn the_built_mod_holds_every_file_and_a_size_for_each() {
        let Some(mut rf) = game() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut outs: Vec<Out> = Vec::new();
        stage(&mut rf, &mut outs, &P::new("ootrr no such folder")).unwrap();
        assert_eq!(outs.len(), 5 + SHELLS.len() + MAPS.len());
        let mut t: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in &outs {
            staging::grow_out(&mut rf, &mut t, o).unwrap();
            assert!(t.get(&o.path).is_some_and(|n| n as usize > o.new), "{} has room", o.path);
            if o.path.starts_with("Pack/") {
                for e in sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap() {
                    assert!(t.get(&e.name).is_some_and(|n| n as usize > e.data.len()), "{} has room", e.name);
                    if o.path.contains("Red") {
                        println!("{}: {} bytes, budget {:?}, the game's own {:?}", e.name, e.data.len(), t.get(&e.name), t.get(&e.name.replace(SHELLS[0].name, BASE)));
                    }
                }
            }
        }
        for m in MAPS {
            let was: Byml = rf.read_byml(m).unwrap();
            let o: &Out = outs.iter().find(|o| o.path == m).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let list = |y: &Byml| y.root.get("Actors").unwrap().as_arr().unwrap().to_vec();
            let (a, b): (Vec<Node>, Vec<Node>) = (list(&was), list(&now));
            assert_eq!(b.len(), a.len() + 2 * SITES.len());
            assert_eq!(&b[..a.len()], &a[..]);
        }
    }

    #[test]
    fn a_seed_with_shuffled_music_keeps_the_fireworks_and_their_sound() {
        use crate::cosmetic::{Cosmetics, Music};
        use crate::settings::model::Value;
        if game().is_none() {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        }
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        let base: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-new-year-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(SETTING, Value::Bool(true)).unwrap();
        s.set(crate::winter::SETTING, Value::Bool(true)).unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate(&s, "new year").unwrap();
        let made: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &root, &base, "ootrr-new-year", crate::modpack::Host::Longshot).unwrap();
        let at: std::path::PathBuf = made.root;
        let mut rf: Romfs = game().unwrap();
        let mut read = |f: &str| -> Vec<u8> { rf.zs.decompress(&std::fs::read(at.join("romfs").join(f)).unwrap()).unwrap() };
        let plain: Vec<u8> = read(elink::SOUND_FILE);
        assert!(has_boom(&plain).unwrap());
        assert!(built(&at, &root).unwrap());
        let c: Cosmetics = Cosmetics { music: Music::Grouped, seed: "new year".into(), ..Cosmetics::default() };
        for _ in 0..2 {
            crate::now_playing::cosmetics(&at, &root, &c).unwrap();
            let now: Vec<u8> = read(elink::SOUND_FILE);
            assert!(has_boom(&now).unwrap());
            assert!(now != plain, "the music is shuffled");
        }
        let t: Rst = Rst::parse(&read(rsizetable::TABLE_PATH)).unwrap();
        let mut all: Vec<String> = SHELLS.iter().map(|s| pack_path(s.name)).collect();
        all.extend([elink::FILE, elink::SOUND_FILE, FILES, rows::ACTOR_INFO, rows::GAME_ACTOR_INFO].map(String::from));
        all.extend(MAPS.map(String::from));
        for f in &all {
            let b: Vec<u8> = read(f);
            assert!(t.get(f).is_some_and(|n| n as usize > b.len()), "{f} has room");
            if f.starts_with("Pack/") {
                for e in sarc::parse(&b).unwrap() {
                    assert!(t.get(&e.name).is_some_and(|n| n as usize > e.data.len()), "{} has room", e.name);
                }
            }
        }
        for f in [rows::ACTOR_INFO, rows::GAME_ACTOR_INFO] {
            let y: Byml = Byml::parse(&read(f)).unwrap();
            for s in &SHELLS {
                rows::need(&y, s.name, f).unwrap();
            }
        }
        for m in MAPS {
            let y: Byml = Byml::parse(&read(m)).unwrap();
            let n: usize = y.root.get("Actors").unwrap().as_arr().unwrap().iter().filter(|x| x.get("Gyaml").and_then(|g| g.as_str()).is_some_and(|g| SHELLS.iter().any(|s| s.name == g))).count();
            assert_eq!(n, 2 * SITES.len(), "{m}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn write_the_test_mod() {
        let (Some(root), Some(out)) = (ootrr_game::test_romfs::env_os(), std::env::var_os("OOTRR_NEW_YEAR_OUT")) else {
            eprintln!("skipped: set OOTRR_ROMFS and OOTRR_NEW_YEAR_OUT");
            return;
        };
        println!("{}", testmod(P::new(&root), P::new(&out), "New Years Nights Test").unwrap().report);
    }
}
