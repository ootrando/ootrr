use std::collections::BTreeMap as BM;

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::actor::Made;
use crate::pickup_pack::closure::{chain, local, norm, work, Pool, COMPONENTS};
use crate::pickup_pack::kit::{linked, PHYSICS_REF, SET_PATH};
use crate::pickup_pack::{model, rows, Layers, Spec, BASE};
use crate::romfs::Romfs;
use crate::shelf::stand::{self, Stand};
use crate::slice::key_spots::Pick;

pub const PERIMETER_REF: &str = "PerimeterAnalyserRef";
pub const CAP: u32 = 600;
pub const CLEAR: f32 = 0.05;
const DETECTORS: &str = "DetectorList";
const GROUND: &str = "HitGround";
const CHECKS: &str = "GroundCheckParams";
const LENGTH: &str = "GroundCheckLength";
const SHAPES: &str = "ShapeNamePathAry";
const BODY_SHAPE: &str = "Body_Body";
const FILE_PATH: &str = "FilePath";

pub type Files = Vec<(String, Vec<u8>)>;

pub fn below_of(row: &Node) -> Option<f32> {
    let y: f32 = num(row.get("ModelAabbMin")?.get("Y")?)?;
    Some((-y).clamp(0.0, CAP as f32 / 1000.0))
}

pub(crate) fn num(n: &Node) -> Option<f32> {
    match n {
        Node::F32(x) => Some(*x),
        Node::F64(x) => Some(*x as f32),
        Node::I32(x) => Some(*x as f32),
        _ => None,
    }
}

pub fn clear(below: f32) -> u32 {
    (((below + CLEAR) * 1000.0).round().max(0.0) as u32).min(CAP)
}

pub fn of_row(rf: &mut Romfs, row: &Node, anims: &[String]) -> Res<u32> {
    let posed: Option<f32> = stand::turning(rf, row, anims)?.map(|s: Stand| s.below);
    Ok(posed.or_else(|| below_of(row)).map_or(0, clear))
}

pub struct Lifts<'a> {
    rf: Romfs,
    t: &'a Byml,
    known: BM<(String, Vec<String>), u32>,
}

impl<'a> Lifts<'a> {
    pub fn new(rf: &Romfs, t: &'a Byml) -> Res<Lifts<'a>> {
        Ok(Lifts { rf: rf.again()?, t, known: BM::new() })
    }

    fn millis(&mut self, item: &str, l: &Layers) -> Res<u32> {
        let shown: &str = l.model.as_deref().unwrap_or(item);
        if shown == crate::soul_model::TOKEN {
            return Ok(0);
        }
        let like: &str = crate::ap::pickup::shape(crate::master_sword::item::shape(crate::triforce_look::shape(shown)));
        let Some(row) = rows::find(self.t, like) else {
            return Ok(0);
        };
        let anims: Vec<String> = match (&l.model, crate::master_sword::item::pose_name(shown)) {
            (Some(_), _) => l.pose.iter().cloned().collect(),
            (None, Some(p)) => vec![p.to_string()],
            (None, None) => stand::anim_names(row).into_iter().map(str::to_string).collect(),
        };
        let k: (String, Vec<String>) = (like.to_string(), anims);
        if let Some(v) = self.known.get(&k) {
            return Ok(sized(*v, l.scale_factor()));
        }
        let v: u32 = of_row(&mut self.rf, row, &k.1)?;
        self.known.insert(k, v);
        Ok(sized(v, l.scale_factor()))
    }

    pub fn layers(&mut self, item: &str, l: &Layers) -> Res<Layers> {
        if !l.spin || l.lift != 0 {
            return Ok(l.clone());
        }
        Ok(Layers { lift: self.millis(item, l)?, ..l.clone() })
    }

    pub fn pack(&mut self, pack: &str) -> Res<Option<f32>> {
        let Some(p) = pick_of(pack) else {
            return Ok(None);
        };
        let (s, l): (Spec, Layers) = p.spec()?;
        let l: Layers = model::layers_in(&self.rf, self.t, &l)?;
        let mm: u32 = self.millis(&s.item, &l)?;
        Ok((mm > 0).then_some(mm as f32 / 1000.0))
    }
}

fn sized(mm: u32, k: Option<f32>) -> u32 {
    k.map_or(mm, |k| ((mm as f32 * k).round() as u32).min(CAP))
}

pub fn layers(rf: &mut Romfs, item: &str, l: &Layers) -> Res<Layers> {
    if !l.spin || l.lift != 0 {
        return Ok(l.clone());
    }
    let t: Byml = rf.read_byml(rows::ACTOR_INFO)?;
    Lifts::new(rf, &t)?.layers(item, l)
}

pub fn pick_of(pack: &str) -> Option<Pick> {
    crate::slice::key_spots::by_pack(pack).or_else(|| crate::dungeon_packs::by_name(pack).map(|p| p.pick()))
}

pub fn perimeter_file(name: &str) -> String {
    format!("Component/PerimeterAnalyserParam/{name}.game__component__PerimeterAnalyserParam.bgyml")
}

pub fn physics_file(name: &str) -> String {
    format!("Component/Physics/{name}.engine__component__PhysicsParam.bgyml")
}

pub fn set_file(name: &str) -> String {
    format!("Phive/ControllerSetParam/{name}.phive__ControllerSetParam.bgyml")
}

pub fn shape_file(name: &str) -> String {
    format!("Phive/ShapeParam/{name}_Body_0.phive__ShapeParam.bgyml")
}

fn reach(root: &mut Node, dy: f32) -> usize {
    let mut n: usize = 0;
    if let Some(cs) = root.get_mut(DETECTORS).and_then(|d| d.get_mut(GROUND)).and_then(|g| g.get_mut(CHECKS)).and_then(|c| c.as_arr_mut()) {
        for c in cs.iter_mut() {
            if let Some(Node::F32(l)) = c.get_mut(LENGTH) {
                *l += dy;
                n += 1;
            }
        }
    }
    n
}

fn drop_y(n: Option<&mut Node>, dy: f32) -> usize {
    match n.and_then(|v| v.get_mut("Y")) {
        Some(Node::F32(y)) => {
            *y -= dy;
            1
        }
        _ => 0,
    }
}

fn sink(root: &mut Node, dy: f32) -> usize {
    let mut n: usize = 0;
    for s in root.get_mut("Sphere").and_then(|s| s.as_arr_mut()).into_iter().flatten() {
        n += drop_y(s.get_mut("Center"), dy);
    }
    if let Some(a) = root.get_mut("AutoCalc") {
        for k in ["Center", "Max", "Min"] {
            drop_y(a.get_mut(k), dy);
        }
    }
    n
}

fn held(p: &Pool, r: &str) -> Res<String> {
    norm(r).filter(|f| p.get(f).is_some()).ok_or_else(|| E::Msg(format!("lift: {r} is not in the pickup's packs")))
}

pub fn ray(p: &Pool, from: &str, name: &str, mm: u32) -> Res<(String, Files)> {
    let f: String = held(p, from)?;
    let mut y: Byml = p.byml(&f)?;
    if reach(&mut y.root, mm as f32 / 1000.0) == 0 {
        return Err(E::Msg(format!("lift: {f} has no ground check to lengthen")));
    }
    let to: String = perimeter_file(name);
    Ok((local(&to), vec![(to, y.write()?)]))
}

pub fn body(p: &Pool, from: &str, name: &str, mm: u32) -> Res<(String, Files)> {
    let f: String = held(p, from)?;
    let set: String = linked(p, &f, SET_PATH)?.filter(|s| p.get(s).is_some()).ok_or_else(|| E::Msg(format!("lift: {f} has no controller set in the pickup's packs")))?;
    let mut phys: Byml = p.byml(&f)?;
    let mut ctl: Byml = p.byml(&set)?;
    let slot: &mut Node = ctl
        .root
        .get_mut(SHAPES)
        .and_then(|l| l.as_arr_mut())
        .and_then(|l| l.iter_mut().find(|s| s.get("Name").and_then(|v| v.as_str()) == Some(BODY_SHAPE)))
        .ok_or_else(|| E::Msg(format!("lift: {set} has no shape {BODY_SHAPE}")))?;
    let from_shape: String = held(p, slot.get(FILE_PATH).and_then(|v| v.as_str()).unwrap_or(""))?;
    let mut shape: Byml = p.byml(&from_shape)?;
    if sink(&mut shape.root, mm as f32 / 1000.0) == 0 {
        return Err(E::Msg(format!("lift: {from_shape} has no sphere to lower")));
    }
    slot.set(FILE_PATH, Node::Str(work(&shape_file(name))));
    phys.root.set(SET_PATH, Node::Str(work(&set_file(name))));
    let files: Files = vec![(physics_file(name), phys.write()?), (set_file(name), ctl.write()?), (shape_file(name), shape.write()?)];
    Ok((local(&physics_file(name)), files))
}

pub fn ground(p: &Pool, mut m: Made, name: &str, mm: u32) -> Res<Made> {
    if mm == 0 {
        return Ok(m);
    }
    let mut actor: Byml = Byml::parse(&m.actor.1)?;
    let own = |k: &str| actor.root.get(COMPONENTS).and_then(|c| c.get(k)).and_then(|v| v.as_str()).map(|s| s.to_string());
    let base: BM<String, String> = chain(p, BASE)?.comps;
    let need = |k: &str| base.get(k).cloned().ok_or_else(|| E::Msg(format!("lift: the pickup base has no {k}")));
    let sight: String = match own(PERIMETER_REF) {
        Some(r) => r,
        None => need(PERIMETER_REF)?,
    };
    let mut swaps: Vec<(&str, (String, Files))> = vec![(PERIMETER_REF, ray(p, &sight, name, mm)?)];
    if own(PHYSICS_REF).is_none() {
        swaps.push((PHYSICS_REF, body(p, &need(PHYSICS_REF)?, name, mm)?));
    }
    let comps: &mut Node = actor.root.get_mut(COMPONENTS).ok_or(E::Format("lift: the actor has no component list"))?;
    for (k, (r, files)) in swaps {
        comps.set(k, Node::Str(r));
        m.extra.extend(files);
    }
    m.actor.1 = actor.write()?;
    Ok(m)
}

pub fn raise(y: &mut Byml, hash: u64, dy: f32) -> usize {
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return 0;
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        if crate::placement::hash_of(a) != Some(hash) {
            continue;
        }
        if let Some(Node::F32(v)) = a.get_mut("Translate").and_then(|t| t.as_arr_mut()).and_then(|t| t.get_mut(1)) {
            *v += dy;
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon_packs::{Kind, Pack};
    use crate::pickup_pack::actor::MODEL_REF;
    use crate::pickup_pack::catalog::{load, Entry};
    use crate::pickup_pack::closure::actor_file;
    use crate::pickup_pack::pack_of;

    const TCG: &str = "Obj_TCGKey_Market";
    const LENS: &str = "Obj_GlassTruth";

    fn v(x: f32, y: f32, z: f32) -> Node {
        Node::Map(vec![("X".into(), Node::F32(x)), ("Y".into(), Node::F32(y)), ("Z".into(), Node::F32(z))])
    }

    fn real() -> Option<(Romfs, Byml)> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let t: Byml = rf.read_byml(rows::ACTOR_INFO).unwrap();
        Some((rf, t))
    }

    fn fire(kind: Kind) -> String {
        Pack { kind, dungeon: "FireTemple" }.name()
    }

    fn row_mm(rf: &mut Romfs, t: &Byml, look: &str) -> u32 {
        let row: &Node = rows::find(t, look).unwrap_or_else(|| panic!("the actor table has no row {look}"));
        let anims: Vec<String> = stand::anim_names(row).into_iter().map(str::to_string).collect();
        of_row(rf, row, &anims).unwrap()
    }

    #[test]
    fn the_lift_is_the_depth_below_the_origin_plus_the_clearance_up_to_the_cap() {
        assert_eq!(clear(0.143), 193);
        assert_eq!(clear(0.0), 50);
        assert_eq!(clear(-0.05), 0);
        assert_eq!(clear(-0.3), 0);
        assert_eq!(clear(1.45), CAP);
    }

    #[test]
    fn a_soul_showing_the_token_is_not_raised() {
        let Some((rf, t)) = real() else { return };
        let l: Layers = Layers { spin: true, model: Some(crate::soul_model::TOKEN.to_string()), ..Layers::default() };
        assert_eq!(Lifts::new(&rf, &t).unwrap().layers("Item_Dungeon_Compass", &l).unwrap().lift, 0);
    }

    #[test]
    fn a_shelf_model_rises_by_how_far_it_hangs_below_its_origin() {
        let row = |a: Node| Node::Map(vec![("ModelAabbMin".into(), a)]);
        assert_eq!(below_of(&row(v(-0.52, -0.1521505, -0.15))), Some(0.1521505));
        assert_eq!(below_of(&row(v(-0.1, 0.0072, -0.04))), Some(0.0));
        assert_eq!(below_of(&row(v(0.0, -2.0, 0.0))), Some(CAP as f32 / 1000.0));
        assert_eq!(below_of(&Node::Map(Vec::new())), None);
    }

    #[test]
    fn dungeon_item_packs_find_their_pick_for_the_lift() {
        for n in ["Obj_BossKey_FireTemple", "Obj_SmallKey_WaterTemple", "Obj_Map_ForestTemple", "Obj_Compass_SpiritTemple"] {
            assert_eq!(pick_of(n).map(|p| p.pack), Some(n.to_string()), "{n}");
        }
        assert!(pick_of("Obj_BossKey_Nowhere").is_none());
    }

    #[test]
    fn a_lifted_placement_keeps_the_game_s_own_size() {
        let a = |h: u64| Node::Map(vec![("Hash".into(), Node::U64(h)), ("Translate".into(), Node::Arr(vec![Node::F32(0.0); 3]))]);
        let mut y: Byml = Byml { root: Node::Map(vec![("Actors".into(), Node::Arr(vec![a(1), a(2)]))]), version: 7, big: false };
        assert_eq!(raise(&mut y, 2, 0.13), 1);
        let list = y.root.get("Actors").and_then(|v| v.as_arr()).unwrap();
        assert_eq!(list[1].get("Translate").and_then(|t| t.as_arr()).map(|t| t[1].clone()), Some(Node::F32(0.13)));
        assert!(list.iter().all(|x| x.get("Scale").is_none()));
    }

    #[test]
    fn the_ground_check_grows_by_the_lift() {
        let check = Node::Map(vec![(LENGTH.into(), Node::F32(0.11)), ("RayCastStartOffset".into(), v(0.0, 0.1, 0.0))]);
        let mut root = Node::Map(vec![(DETECTORS.into(), Node::Map(vec![(GROUND.into(), Node::Map(vec![(CHECKS.into(), Node::Arr(vec![check]))]))]))]);
        assert_eq!(reach(&mut root, 0.5), 1);
        let l = root.get(DETECTORS).and_then(|d| d.get(GROUND)).and_then(|g| g.get(CHECKS)).and_then(|c| c.as_arr()).and_then(|c| c.first()).and_then(|c| c.get(LENGTH)).cloned();
        assert_eq!(l, Some(Node::F32(0.61)));
    }

    #[test]
    fn the_filmed_items_are_lifted_by_their_depth_in_the_turning_pose() {
        let Some((mut rf, t)) = real() else { return };
        for look in ["Item_Scale_Gold", "Item_Scale_Silver", "Item_Dungeon_Map", "Item_Dungeon_Compass", "Item_Bottle", "Dm_Item_Sheik_Harp", "Item_Dungeon_SmallKey", "Item_Dungeon_BossKey", "Item_GlassTruth", "Item_HeavyBoot", "Item_Hookshot", "Item_Boomerang", "Item_Shield_Mirror", "Item_Gauntlet_Silver", "Item_Mask_Bunny", "Item_Mask_Truth", "Item_Hammer", "Obj_Heart_Piece", "Obj_Rupee_Blue", "Obj_Token_Gold"] {
            if rows::find(&t, look).is_some() {
                println!("{look}: {} mm", row_mm(&mut rf, &t, look));
            } else {
                println!("{look}: no row");
            }
        }
        for (look, lo, hi) in [("Item_Scale_Gold", 190, 215), ("Item_Dungeon_Map", 190, 230), ("Item_Dungeon_Compass", 90, 160), ("Obj_Token_Gold", 191, 195), ("Item_Bottle", 0, 5), ("Item_Dungeon_SmallKey", 0, 5), ("Item_Shield_Mirror", 0, 5), ("Dm_Item_Sheik_Harp", 65, 75), ("Obj_Heart_Piece", 0, 5), ("Obj_Rupee_Blue", 0, 5)] {
            let mm: u32 = row_mm(&mut rf, &t, look);
            assert!((lo..=hi).contains(&mm), "{look}: {mm}");
        }
    }

    #[test]
    fn every_pack_the_mod_places_stands_five_centimetres_clear_or_is_capped() {
        let Some((rf, t)) = real() else { return };
        let list: Vec<Entry> = load().unwrap();
        let mut packs: Vec<String> = list.iter().filter_map(|e| crate::slice::key_spots::pick_in(&list, &e.item)).map(|p| p.pack).collect();
        for dungeon in crate::dungeon_credit::DUNGEONS {
            packs.extend(Kind::ALL.iter().map(|k| Pack { kind: *k, dungeon }.name()));
        }
        packs.extend([TCG.to_string(), crate::master_sword::item::PACK.to_string(), crate::triforce_look::PACK.to_string()]);
        let mut lifts: Lifts = Lifts::new(&rf, &t).unwrap();
        for p in &packs {
            assert!(pick_of(p).is_some(), "{p} has no pick");
            let up: f32 = lifts.pack(p).unwrap().unwrap_or(0.0);
            println!("{p}: {up}");
            assert!((0.0..=CAP as f32 / 1000.0).contains(&up), "{p}: {up}");
        }
        assert!(packs.iter().any(|p| p == LENS));
        assert_eq!(lifts.pack(TCG).unwrap(), lifts.pack(&fire(Kind::Small)).unwrap());
    }

    #[test]
    fn a_lifted_pickup_carries_its_own_ray_and_its_own_lowered_sphere() {
        let Some((mut rf, _)) = real() else { return };
        let mut p: Pool = Pool::default();
        p.add_pack(&crate::sarc::parse(&rf.read_zs(&pack_of(BASE)).unwrap()).unwrap()).unwrap();
        let actor = |comps: Node| Made {
            actor: (actor_file("Obj_Test"), Byml { root: Node::Map(vec![(COMPONENTS.into(), comps)]), version: 7, big: false }.write().unwrap()),
            pouch: (String::new(), Vec::new()),
            identity: String::new(),
            extra: Vec::new(),
        };
        let m: Made = ground(&p, actor(Node::Map(vec![(MODEL_REF.into(), Node::Str("?A.bgyml".into()))])), "Obj_Test", 200).unwrap();
        let names: Vec<&str> = m.extra.iter().map(|e| e.0.as_str()).collect();
        assert_eq!(names, [perimeter_file("Obj_Test"), physics_file("Obj_Test"), set_file("Obj_Test"), shape_file("Obj_Test")]);
        let a: Byml = Byml::parse(&m.actor.1).unwrap();
        assert_eq!(a.root.get(COMPONENTS).and_then(|c| c.get(PHYSICS_REF)).and_then(|x| x.as_str()), Some(local(&physics_file("Obj_Test")).as_str()));
        let shape: Byml = Byml::parse(&m.extra[3].1).unwrap();
        let y_of = |n: &Node| num(n.get("Y").unwrap()).unwrap();
        let s: &Node = &shape.root.get("Sphere").and_then(|s| s.as_arr()).unwrap()[0];
        assert!((y_of(s.get("Center").unwrap()) - num(s.get("Radius").unwrap()).unwrap() + 0.2).abs() < 1e-6);
        let auto: &Node = shape.root.get("AutoCalc").unwrap();
        for (k, want) in [("Center", 0.0), ("Max", 0.2), ("Min", -0.2)] {
            assert!((y_of(auto.get(k).unwrap()) - want).abs() < 1e-6, "{k}");
        }
        let hung: Made = ground(&p, actor(Node::Map(vec![(PHYSICS_REF.into(), Node::Str("?Token.bgyml".into()))])), "Obj_Test", 200).unwrap();
        assert_eq!(hung.extra.len(), 1);
        assert!(ground(&p, actor(Node::Map(Vec::new())), "Obj_Test", 0).unwrap().extra.is_empty());
    }
}
