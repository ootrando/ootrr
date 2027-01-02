use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_BigOcto";
pub const CLASS: &str = "Enemy_C_BigOcto";
pub const KIND: &str = CLASS;

pub const BRAIN: &str = "AI/Enemy_MiddleBoss_BigOcto.brain.root.ainb";
pub const BRAIN_NEW: &str = "AI/Enemy_C_BigOcto.brain.root.ainb";
pub const BB_TABLE: &str = "Component/Blackboard/BlackboardParamTable/Enemy_MiddleBoss_BigOcto.engine__component__BlackboardParamTable.bgyml";
pub const BB_TABLE_NEW: &str = "Component/Blackboard/BlackboardParamTable/Enemy_C_BigOcto.engine__component__BlackboardParamTable.bgyml";
pub const BB_INFO: &str = "Component/Blackboard/BlackboardInfo/Enemy_MiddleBoss_BigOcto.engine__component__BlackboardInfo.bgyml";
pub const BB_INFO_NEW: &str = "Component/Blackboard/BlackboardInfo/Enemy_C_BigOcto.engine__component__BlackboardInfo.bgyml";
pub const BSA: &str = "Component/BSAParam/Enemy_MiddleBoss_BigOcto.game__component__BSAParam.bgyml";
pub const BSA_NEW: &str = "Component/BSAParam/Enemy_C_BigOcto.game__component__BSAParam.bgyml";
pub const SRC_PERC: &str = "Component/PerceptionReceiverParam/Enemy_MiddleBoss_BigOcto.game__component__PerceptionReceiverParam.bgyml";
pub const REACT_TABLE: &str = "System/CombinationDataTableData/game__life__ExternalDamageReactionTable_BigOcto.pp__CombinationDataTableData.bgyml";

pub const ORBIT_RADIUS: f32 = 2.5;

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BigOcto.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    if !classes.contains(&CLASS) {
        return Ok(Made::default());
    }
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("big octo recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    stage_with(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "big octo copy: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, title, Ainb};
    use crate::byml::{Byml as By, Node as Nd};
    use crate::custom_enemies::floormaster_mini::{file, files, stem};
    use crate::custom_enemies::kit;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    const RUN: &str = "AI/Enemy_MiddleBoss_BigOcto.action.run.module.ainb";
    const RUN_NEW: &str = "AI/Enemy_C_BigOcto.action.run.module.ainb";
    const ACTION_ROOT_NEW: &str = "AI/Enemy_C_BigOcto.action.root.ainb";
    const RADIUS_TARGET: &str = "Enemy_C_BigOcto_RadiusTarget";
    const SET_HOME: &str = "OneShotSetActorHomePosAndRot";
    const MUL_VEC: &str = "QueryMathMulF32AndVector3f";
    const USE_INTUITION: &str = "UseIntuition";
    const SIGHT_PARAM: &str = "SightParam";
    const DISCOVER_ANGLE: &str = "DiscoverAngle";
    const FULL_ANGLE: f32 = 180.0;
    const EXT_NONE: u32 = 3_069_107_721;
    const HOOKSHOT_HASH: u32 = 3_010_012_571;
    const ARROW_HASH: u32 = 1_499_870_550;
    const HAMMER_HASH: u32 = 85_358_548;
    const INTERRUPT_BOOMERANG: u32 = 4_066_352_561;
    const VANILLA_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_MiddleBoss_BigOcto.json");

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    fn assert_damage_and_reaction(es: &[Entry], enemy: &str) {
        let dmg_name: String = kit::damage_params_file(enemy);
        let dmg_entry: &Entry = es.iter().find(|e| e.name == dmg_name).expect("missing DamageParameters");
        let dy: By = By::parse(&dmg_entry.data).unwrap();
        assert_eq!(dy.root.get("DamageCalculatorExtensionType"), Some(&Nd::U32(EXT_NONE)));
        assert_eq!(dy.root.get("GuardCalculatorExtensionType"), Some(&Nd::U32(EXT_NONE)));
        let ext: &Nd = dy.root.get("ExternalDamageParameters").unwrap();
        assert_eq!(ext.get("IsHeadshotOnlyDamage"), Some(&Nd::Bool(true)));
        let Nd::Arr(hs) = ext.get("HeadshotDamageParameters").unwrap() else {
            panic!("HeadshotDamageParameters is not an array");
        };
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].get("HeadshotBoneName"), Some(&Nd::Str("WeakPoint_Ball".to_string())));
        assert_eq!(hs[0].get("HeadshotCheckRadius"), Some(&Nd::F32(1.35)));
        assert_eq!(hs[0].get("HeadshotHitRadius"), Some(&Nd::F32(1.35)));
        assert_eq!(hs[0].get("HeadshotDamageRatio"), Some(&Nd::F32(1.0)));
        assert_eq!(hs[0].get("CheckNonWeakPointHitDamage"), Some(&Nd::Bool(true)));
        let Nd::Hash(rates) = ext.get("DamageRates").unwrap() else {
            panic!("DamageRates is not a hash map");
        };
        assert_eq!(rates.iter().find(|(h, _)| *h == HOOKSHOT_HASH).map(|(_, v)| v), Some(&Nd::F32(0.5)));
        assert_eq!(rates.iter().find(|(h, _)| *h == ARROW_HASH).map(|(_, v)| v), Some(&Nd::F32(0.5)));
        let hammer: f32 = match rates.iter().find(|(h, _)| *h == HAMMER_HASH).map(|(_, v)| v) {
            Some(Nd::F32(v)) => *v,
            other => panic!("unexpected Hammer rate: {other:?}"),
        };
        assert!(hammer > 0.0);
        let life_name: String = kit::life_file(enemy);
        let ly: By = By::parse(&es.iter().find(|e| e.name == life_name).unwrap().data).unwrap();
        assert_eq!(ly.root.get("DamageParameters"), Some(&Nd::Str(pk::work(&dmg_name))));
        let react_name: String = format!("System/CombinationDataTableData/game__life__ExternalDamageReactionTable_{enemy}.pp__CombinationDataTableData.bgyml");
        let ry: By = By::parse(&es.iter().find(|e| e.name == react_name).unwrap().data).unwrap();
        let cells: &Nd = ry.root.get("CellList").unwrap();
        for key in ["Arrow___Weak", "Arrow___Moderate", "Hookshot___Weak", "Hookshot___Moderate"] {
            assert_eq!(cells.get(key).and_then(|c| c.get("ActionVerb")), Some(&Nd::U32(INTERRUPT_BOOMERANG)), "{key}");
        }
    }

    #[test]
    fn big_octo_copy_offsets_home_position_and_uses_compact_orbit_and_passes_audit() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[CLASS]).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let orig: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &orig {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        assert_damage_and_reaction(&es, CLASS);
        let br: Ainb = Ainb::parse(&es.iter().find(|e| e.name == BRAIN_NEW).unwrap().data).unwrap();
        assert!(audit(&br).is_empty());
        assert_eq!(br.find_els(SET_HOME).len(), 2);
        let mul: usize = br.find_els(MUL_VEC)[0];
        let g: usize = br.find_in(mul, 2, "F32").unwrap();
        assert_eq!(br.input(2, g).unwrap().val, &ORBIT_RADIUS.to_le_bytes());
        let run: Ainb = Ainb::parse(&es.iter().find(|e| e.name == RUN_NEW).unwrap().data).unwrap();
        assert!(audit(&run).is_empty(), "{:?}", audit(&run));
        assert_eq!(title(&run), Some(stem(RUN_NEW)));
        let top: Ainb = Ainb::parse(&es.iter().find(|e| e.name == ACTION_ROOT_NEW).unwrap().data).unwrap();
        assert!(audit(&top).is_empty(), "{:?}", audit(&top));
        assert_eq!(top.find_els(stem(RUN_NEW)).len(), 1);
        assert!(top.find_els(stem(RUN)).is_empty());
        assert!(files(&top).contains(&file(RUN_NEW)) && !files(&top).contains(&file(RUN)));
        let bsa: By = By::parse(&es.iter().find(|e| e.name == BSA_NEW).unwrap().data).unwrap();
        assert!(bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_C_BigOcto.action.root")));
        let bb: By = By::parse(&es.iter().find(|e| e.name == BB_TABLE_NEW).unwrap().data).unwrap();
        let f32s: &[Nd] = bb.root.get("BlackboardParamF32Array").and_then(Nd::as_arr).unwrap();
        let row: &Nd = f32s.iter().find(|r| r.get("BBKey").and_then(Nd::as_str) == Some(RADIUS_TARGET)).unwrap();
        assert_eq!(row.get("InitVal"), Some(&Nd::F32(ORBIT_RADIUS)));
        assert_eq!(row.get("IsInstanceParam"), Some(&Nd::Bool(false)));
        let perc: By = By::parse(&es.iter().find(|e| e.name == pk::perception_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(perc.root.get(USE_INTUITION), Some(&Nd::Bool(true)));
        assert_eq!(perc.root.get(SIGHT_PARAM).and_then(|s| s.get(DISCOVER_ANGLE)), Some(&Nd::F32(FULL_ANGLE)));
        let perc_file: String = pk::perception_file(CLASS);
        for p in [perc_file.as_str(), BRAIN_NEW, BB_TABLE_NEW, BB_INFO_NEW, BSA_NEW, RUN_NEW, ACTION_ROOT_NEW] {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }

    #[test]
    fn big_octo_vanilla_in_place_recipe_applies_weak_bone_and_stun_cleanly() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let r: Recipe = parse(VANILLA_RECIPE).unwrap();
        let (m, notes): (Made, Vec<fa::Note>) = fa::stage_layers(&mut rf, &|_| None, &rst, &r, &Layers::default()).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(BASE)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let in_place: String = format!("{BASE}{}", fa::IN_PLACE_SUFFIX);
        assert_damage_and_reaction(&es, &in_place);
        let ap: By = By::parse(&es.iter().find(|e| e.name == pk::actor_file(BASE)).unwrap().data).unwrap();
        assert_eq!(ap.root.get("Components").and_then(|c| c.get("LifeRef")), Some(&Nd::Str(format!("?{}", kit::life_file(&in_place)))));
    }
}
