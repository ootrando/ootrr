use std::collections::HashMap as Map;

use crate::ainb::Ainb;
use crate::enemy_rando::data as ed;
use crate::enemy_rando::gate_lock as gl;
use crate::enemy_rando::write::Put as Pt;
use crate::error::{Error as E, Res};
use crate::gates::build::*;
use crate::gates::locks::enemies::*;
use crate::gates::scene::{self as gs, Scene};
use crate::gerudo_card::bool_node;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;

pub const CHEST_KIND: &str = "Chest";

pub(crate) fn chest_maps(map: &str) -> Vec<&str> {
    std::iter::once(map).chain(variants(map)).collect()
}

pub fn chest_sources(map: &str) -> Vec<String> {
    chest_maps(map).into_iter().flat_map(|m| [map_file(m, "Static"), map_file(m, "Dynamic")]).collect()
}

pub fn sources(gates: &[Gate]) -> Vec<String> {
    gates.iter().filter(|g| g.target.chest().is_some()).flat_map(|g| chest_sources(&g.map)).collect()
}

pub fn wire_chest(a: &mut Ainb, p: &Plan, flag: &str, lock: &Scene, scene: &Scene, chest: u64) -> Res<usize> {
    fresh_ids(a, p)?;
    let base: usize = a.els.len();
    let f: Fight = fight(a, p, flag, lock, scene)?;
    let opened: usize = bool_node(a, &crate::special::open_flag(chest), &format!("{SEED} {} opened", p.area))?;
    gs::reveal_chest(a, scene, f.open, &[(f.before, 1), (opened, 0)])?;
    checked(a)?;
    Ok(a.els.len() - base)
}

pub(crate) fn checked_chest(rf: &mut Romfs, d: &ed::Data, cat: &crate::catalog::Catalog, g: &Gate) -> Res<()> {
    let id: String = format!("extra/gate_{:02}", g.id);
    let dg: &ed::Gate = d.gate(&id).ok_or_else(|| E::Msg(format!("enemy gates: no record {id}")))?;
    let files: Vec<String> = sources(std::slice::from_ref(g));
    let f: gl::Facts = gl::Facts::read_files(rf, cat, &files)?;
    match gl::game(d, cat, &f, dg) {
        Some(y) => Err(gl::refused(&format!("{} {id}", ed::GATES_FILE), y)),
        None => Ok(()),
    }
}

pub(crate) fn has_actor(m: &Loaded, h: u64) -> bool {
    actors(&m.ys).iter().chain(actors(&m.yd).iter()).any(|a| hash_of(a) == Some(h))
}

pub(crate) struct Chest {
    pub(crate) plan: Plan,
    pub(crate) flag: String,
    pub(crate) lock: Scene,
    pub(crate) scene: Scene,
    pub(crate) hash: u64,
}

pub(crate) fn stage_chest(rf: &mut Romfs, have: Have, d: Option<&ed::Data>, g: &Gate, h: u64, overrides: &Map<String, String>, mode: crate::enemy_souls::Mode, maps: &mut Vec<Loaded>, puts: &mut Vec<Pt>) -> Res<Vec<Chest>> {
    let mut out: Vec<Chest> = Vec::new();
    for map in chest_maps(&g.map) {
        let at: usize = loaded(rf, have, maps, map)?;
        let m: &mut Loaded = &mut maps[at];
        if map != g.map && !has_actor(m, h) {
            continue;
        }
        let raws: [&[u8]; 2] = [&m.raw_s, &m.raw_d];
        let had: usize = actors(&m.yd).len();
        let found: Found = resolve_with(&m.ys, &mut m.yd, &raws, g, overrides)?.ok_or_else(|| E::Msg(format!("enemy gates: chest gate {} has no guard", g.id)))?;
        m.moved |= actors(&m.yd).len() != had;
        puts.extend(puts_of(g, &found, &m.path_s)?);
        let souls: Vec<Option<String>> = match d {
            Some(d) => guard_souls(d, g, &found, mode, overrides),
            None => Vec::new(),
        };
        let plan: Plan = place_with(&mut m.ys, &raws, g, &found, &souls)?;
        let (lock, scene, moved): (Scene, Scene, bool) = gs::place_chest_gate(&mut m.ys, &mut m.yd, &raws, g.id, &found, &plan, h, g.cameras).map_err(|e| E::Msg(format!("enemy gates: chest gate {} in {map}: {e}", g.id)))?;
        m.moved |= moved;
        let c: Chest = Chest { plan, flag: flag_of(g), lock, scene, hash: h };
        if let Some(what) = out.first().and_then(|f: &Chest| differs(f, &c)) {
            return Err(E::Msg(format!("enemy gates: chest gate {} is not the same in {map}: its {what} differs", g.id)));
        }
        out.push(c);
    }
    Ok(out)
}

pub(crate) fn differs(a: &Chest, b: &Chest) -> Option<&'static str> {
    let same = |x: &Scene, y: &Scene| -> bool { x.request == y.request && x.anchors == y.anchors && x.chest == y.chest };
    if a.plan != b.plan {
        Some("plan")
    } else if !same(&a.lock, &b.lock) {
        Some("lock scene")
    } else if !same(&a.scene, &b.scene) {
        Some("chest scene")
    } else {
        None
    }
}
