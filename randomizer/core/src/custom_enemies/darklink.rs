use crate::custom_enemies::pack::Made;
pub use crate::custom_enemies::pack::perception_file;
use crate::custom_enemies::{pack as pk, tektites};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_DarkLink";
pub const CLASS: &str = "Enemy_C_DarkLink";
pub const BRAIN: &str = "AI/Enemy_MiddleBoss_DarkLink.brain.root.ainb";
pub const BRAIN_NEW: &str = "AI/Enemy_C_DarkLink.brain.root.ainb";
pub const BSA: &str = "Component/BSAParam/Enemy_MiddleBoss_DarkLink.game__component__BSAParam.bgyml";
pub const BSA_NEW: &str = "Component/BSAParam/Enemy_C_DarkLink.game__component__BSAParam.bgyml";
pub const BSA_REF: &str = "BSARef";
pub const MODULE: &str = "Common.MinimumPerceptionSetTarget.module";
pub const SYSTEM: &str = "IsCheckTargetBySystem";
pub const REF: &str = "PerceptionReceiverRef";
pub const FORCE: &str = "IsForceSystemRange";
pub const FORCE_RANGE: &str = "ForceSystemRange";
pub const SIGHT: &str = "SightParam";
pub const SIGHT_RANGE: &str = "DiscoverHorizontalRange";
pub const SIGHT_ANGLE: &str = "DiscoverAngle";
pub const RANGE: f32 = 30.0;
pub const ANGLE: f32 = 45.0;
pub const BOOL: usize = 1;
pub const BOOL_PROP: usize = 12;
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_DarkLink.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn beside_original(map: &str) -> Res<bool> {
    Ok(crate::enemy_rando::data::data()?.placements.iter().any(|p| p.kind == BASE && map.starts_with(p.map.as_str())))
}

pub fn sources() -> Vec<String> {
    vec![tektites::pack_of(BASE)]
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("dark link recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    tektites::placed_of(rf, outs, &[CLASS])
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "dark link copy: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node};
    use crate::enemy_rando::data::{data, Data, Kind};
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    fn dump() -> Option<PB> {
        let p: PB = std::env::var_os("OOTRR_ROMFS").map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn leaves(n: &Node, at: &str, out: &mut Vec<(String, String)>) {
        match n {
            Node::Map(m) => m.iter().for_each(|(k, v)| leaves(v, &format!("{at}/{k}"), out)),
            Node::Arr(a) => a.iter().enumerate().for_each(|(i, v)| leaves(v, &format!("{at}[{i}]"), out)),
            x => out.push((at.to_string(), format!("{x:?}"))),
        }
    }

    #[test]
    fn the_copy_takes_every_data_fact_of_the_original_and_replaces_it_in_the_draw_and_the_caps() {
        let d: &Data = data().unwrap();
        let (k, v): (&Kind, &Kind) = (d.kind(CLASS).unwrap(), d.kind(BASE).unwrap());
        assert!(k.can_be_randomly_placed && !v.can_be_randomly_placed && !CLASS.contains("MiddleBoss"));
        assert_eq!(k.base.as_deref(), Some(BASE));
        assert_eq!((k.dies_by.clone(), k.rank, k.can_kill.clone(), k.soul.clone(), k.body.clone(), k.needs.clone()), (v.dies_by.clone(), v.rank, v.can_kill.clone(), v.soul.clone(), v.body.clone(), v.needs.clone()));
        assert_eq!((k.enters_voids, k.outputs.clone(), k.family.clone(), k.anchors.clone()), (v.enters_voids, v.outputs.clone(), v.family.clone(), v.anchors.clone()));
        assert_eq!(k.enters_voids, Some(true));
        assert_eq!((base_of(CLASS), base_of(BASE)), (Some(BASE), None));
        assert!(perception_file(CLASS).contains(CLASS) && !perception_file(CLASS).contains(BASE));
    }

    #[test]
    fn the_copy_is_refused_in_a_map_that_holds_the_original_and_allowed_elsewhere() {
        assert!(beside_original("WaterTemple").unwrap() && !beside_original("ShadowTemple").unwrap() && !beside_original("HyruleField_Adult").unwrap());
    }

    #[test]
    fn the_copy_pack_is_the_original_pack_with_exactly_the_perception_values_and_the_brain_check_changed() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(!m.outs.iter().any(|o| o.path == tektites::pack_of(BASE)) && m.grown.is_empty());
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(BASE)).unwrap()).unwrap();
        let o: &Out = m.outs.iter().find(|o| o.path == tektites::pack_of(CLASS)).unwrap();
        let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        for b in &was {
            let got: &Entry = sarc::get(&now, &b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }
        let mut added: Vec<&str> = now.iter().filter(|e| sarc::get(&was, &e.name).is_none()).map(|e| e.name.as_str()).collect();
        added.sort();
        let (own, seen): (String, String) = (tektites::actor_file(CLASS), perception_file(CLASS));
        for req in [own.as_str(), seen.as_str(), BRAIN_NEW, BSA_NEW] {
            assert!(added.contains(&req), "missing {req} in {added:?}");
        }
        assert!(added.iter().all(|p| p.contains(CLASS)), "unexpected non-{CLASS} file in {added:?}");

        let (b0, b1): (&[u8], &[u8]) = (&sarc::get(&was, BRAIN).unwrap().data, &sarc::get(&now, BRAIN_NEW).unwrap().data);
        let (a0, a1): (Ainb, Ainb) = (Ainb::parse(b0).unwrap(), Ainb::parse(b1).unwrap());
        let i: usize = a0.find_els(MODULE)[0];
        let g: usize = (a0.params[i].pe[BOOL][0] as usize..(a0.params[i].pe[BOOL][0] + a0.params[i].pe[BOOL][1]) as usize).find(|g| a0.prop_name(BOOL, *g) == Some(SYSTEM)).unwrap();
        assert_eq!(a0.props[BOOL][g * BOOL_PROP + 8..g * BOOL_PROP + 12], 0u32.to_le_bytes());
        assert_eq!(a1.props[BOOL][g * BOOL_PROP + 8..g * BOOL_PROP + 12], 1u32.to_le_bytes());
        assert_eq!(a1.params, a0.params);
        assert!(audit(&a1).is_empty());

        let (p0, p1): (Byml, Byml) = (Byml::parse(&sarc::get(&was, &perception_file(BASE)).unwrap().data).unwrap(), Byml::parse(&sarc::get(&now, &seen).unwrap().data).unwrap());
        let (mut l0, mut l1): (Vec<(String, String)>, Vec<(String, String)>) = (Vec::new(), Vec::new());
        leaves(&p0.root, "", &mut l0);
        leaves(&p1.root, "", &mut l1);
        assert_eq!(l0.len(), l1.len());
        let mut diff: Vec<(String, String, String)> = l0.iter().zip(&l1).filter(|(x, y)| x != y).map(|(x, y)| (x.0.clone(), x.1.clone(), y.1.clone())).collect();
        diff.sort();
        let want: Vec<(&str, &str, &str)> = vec![("/ForceSystemRange", "F32(25.0)", "F32(30.0)"), ("/IsForceSystemRange", "Bool(false)", "Bool(true)"), ("/SightParam/DiscoverAngle", "F32(-1.0)", "F32(45.0)"), ("/SightParam/DiscoverHorizontalRange", "F32(6.0)", "F32(30.0)"), ("/UseSight", "Bool(true)", "Bool(false)")];
        assert_eq!(diff.iter().map(|d| (d.0.as_str(), d.1.as_str(), d.2.as_str())).collect::<Vec<_>>(), want);
        assert_eq!(sarc::get(&was, &perception_file(BASE)).unwrap().data.len(), sarc::get(&now, &seen).unwrap().data.len());
        for p in [seen.as_str(), BRAIN_NEW, BSA_NEW] {
            assert!(m.sizes.iter().any(|s| s.0 == p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut t, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(t.get(p), Some(*sz), "missing rsize for {p}");
        }

        let a: Byml = Byml::parse(&sarc::get(&now, &own).unwrap().data).unwrap();
        assert_eq!(a.root.get("$parent").and_then(Node::as_str), Some(format!("Work/Actor/{BASE}.engine__actor__ActorParam.gyml").as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get(REF)).and_then(Node::as_str), Some(format!("?{seen}").as_str()));
        assert_eq!(a.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{BSA_NEW}").as_str()));
    }

    #[test]
    fn a_pack_that_already_holds_the_class_is_refused() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let was: Vec<Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(BASE)).unwrap()).unwrap();
        let r: Recipe = parse(RECIPE).unwrap();
        let ap: fa::Applied = fa::apply(&was, &r, &mut rf).unwrap();
        assert!(fa::apply(&ap.entries, &r, &mut rf).is_err());
    }
}
