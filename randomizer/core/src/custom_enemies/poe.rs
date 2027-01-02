use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, GAME_ACTOR_INFO, RESPAWN};
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;
use crate::zs;

pub const HYRULE_BASE: &str = "Enemy_Poe_Hyrule";
pub const AMY_BASE: &str = "Enemy_Poe_Amy";
pub const BETH_BASE: &str = "Enemy_Poe_Beth";
pub const JOELLE_BASE: &str = "Enemy_Poe_Joelle";
pub const MEG_BASE: &str = "Enemy_MiddleBoss_Poe_Meg";
pub const FLAT_BASE: &str = "Enemy_Poe_Flat";
pub const SHARP_BASE: &str = "Enemy_Poe_Sharp";
pub const BIG_BASE: &str = "Enemy_Poe_Big";
pub const HYRULE: &str = "Enemy_C_PoeFire";
pub const AMY: &str = "Enemy_C_PoeGreen";
pub const BETH: &str = "Enemy_C_PoeBlue";
pub const JOELLE: &str = "Enemy_C_PoeRed";
pub const MEG: &str = "Enemy_C_PoeMeg";
pub const FLAT: &str = "Enemy_C_PoeFlat";
pub const SHARP: &str = "Enemy_C_PoeSharp";
pub const BIG: &str = "Enemy_C_PoeBig";
pub const KINDS: [&str; 8] = [HYRULE, AMY, BETH, JOELLE, MEG, FLAT, SHARP, BIG];
pub const PAIRS: [(&str, &str); 8] = [
    (HYRULE_BASE, HYRULE),
    (AMY_BASE, AMY),
    (BETH_BASE, BETH),
    (JOELLE_BASE, JOELLE),
    (MEG_BASE, MEG),
    (FLAT_BASE, FLAT),
    (SHARP_BASE, SHARP),
    (BIG_BASE, BIG),
];

const HYRULE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeFire.json");
const AMY_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeGreen.json");
const BETH_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeBlue.json");
const JOELLE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeRed.json");
const MEG_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeMeg.json");
const FLAT_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeFlat.json");
const SHARP_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeSharp.json");
const BIG_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_PoeBig.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn is_hyrule(kind: &str) -> bool {
    kind == HYRULE
}

pub fn is_sister(kind: &str) -> bool {
    kind == AMY || kind == BETH || kind == JOELLE
}

pub fn is_meg(kind: &str) -> bool {
    kind == MEG
}

pub fn is_composer(kind: &str) -> bool {
    kind == FLAT || kind == SHARP
}

pub fn is_big(kind: &str) -> bool {
    kind == BIG
}

pub fn is_fixed(kind: &str) -> bool {
    is_hyrule(kind) || is_sister(kind) || is_meg(kind) || is_composer(kind) || is_big(kind)
}

pub fn pack_of(kind: &str) -> String {
    format!("Pack/Actor/{kind}.pack.zs")
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &KINDS)
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        HYRULE => HYRULE_RECIPE,
        AMY => AMY_RECIPE,
        BETH => BETH_RECIPE,
        JOELLE => JOELLE_RECIPE,
        MEG => MEG_RECIPE,
        FLAT => FLAT_RECIPE,
        SHARP => SHARP_RECIPE,
        BIG => BIG_RECIPE,
        _ => return Err(E::Msg(format!("enemy fix poe: {class} is not one of the clones"))),
    };
    parse(raw).map_err(|e| E::Msg(format!("enemy fix poe recipe for {class}: {e}")))
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    if classes.is_empty() {
        return Ok(Made::default());
    }
    let parsed: Vec<Recipe> = classes.iter().map(|c| {
        let r: Recipe = recipe_for(c)?;
        layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))
    }).collect::<Res<Vec<Recipe>>>()?;
    let refs: Vec<&Recipe> = parsed.iter().collect();
    let (mut m, _notes): (Made, Vec<fa::Note>) = fa::stage_many_layers(rf, have, rst, &refs, layers).map_err(|f| E::Msg(f.to_string()))?;
    if classes.iter().any(|c| is_big(c))
        && let Some(slot) = m.outs.iter_mut().find(|o| o.path == GAME_ACTOR_INFO)
    {
        let raw: Vec<u8> = rf.zs.decompress(&slot.z)?;
        let mut game: Byml = Byml::parse(&raw)?;
        let arr: &mut Vec<Node> = game.root.as_arr_mut().ok_or(E::Format("enemy fix poe: game actor info is not a list"))?;
        let row: &mut Node = arr.iter_mut().find(|r| rows::id(r) == Some(BIG)).ok_or(E::Format("enemy fix poe: missing big poe game actor row"))?;
        row.set(RESPAWN, Node::Bool(true));
        let out: Vec<u8> = game.write()?;
        slot.z = zs::compress_raw(&out, dict_id(&slot.z))?;
        slot.new = out.len();
    }
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    stage_with(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "enemy fix poe: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::build::LINKED;
    use crate::ainb::{audit, Ainb};
    use crate::custom_enemies::floormaster_mini::{files, stem};
    use crate::custom_enemies::leevers::GLOBAL;
    use crate::difficulty::hook;
    use crate::difficulty::size_shapes::unwork;
    use crate::enemy_rando::data::{self as ed, Age, Placement, Scope, Source as Src};
    use crate::enemy_rando::swap_plando::parse as pe;
    use crate::enemy_rando::write as ew;
    use crate::sarc::{self, Entry};

    const BSA_REF: &str = "BSARef";
    const LIFE_REF: &str = "LifeRef";
    const DROP_REF: &str = "DropRef";
    const DEATH_REF: &str = "DeathRef";
    const GPT_REF: &str = "GameParameterTableRef";
    const BB_REF: &str = "BlackboardRef";
    const EVENT_REF: &str = "EventPerformerRef";
    const PHYSICS_REF: &str = "PhysicsRef";
    const EVENT_COMMON: &str = "Component/EventPerformerParam/EnemyCommon.engine__component__EventPerformerParam.bgyml";
    const DROP_DEFAULT: &str = "Component/DropParam/Default.game__component__DropParam.bgyml";
    const HYRULE_DEATH: &str = "Component/DeathParam/Enemy_Poe_Hyrule.game__component__DeathParam.bgyml";
    const HYRULE_SCHED_PATH: &str = "Work/BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.gyml";
    const BIG_COPY_FROM_HYRULE: [&str; 4] = [
        "BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.bgyml",
        "Game/BSA/ActionSeqContainer/Enemy_Poe_Hyrule_LandBattle.game__bsa__ActionSeqContainer.bgyml",
        "BSA/InterruptSeqParam/Enemy_Poe_Hyrule.game__bsa__InterruptSeqParam.bgyml",
        "AI/Enemy_Poe_Hyrule_Appear.actionseq.root.ainb",
    ];
    const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
    const TARGET_SEARCH_FILE: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module.ainb";
    const ALPHA_PROC: &str = "ExecutePoeBaseModelAlphaFadeInOutProc";
    const DELETE_ACTOR: &str = "OneShotGenericDeleteThisActor";
    const ROOM_CHK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
    const STACK: &str = "SelectorStackNode";
    const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
    const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
    const DUMMY: &str = "ExecuteGenericDummyAction";
    const BOKOBLIN_WAIT: &str = "Bokoblin.brain.wait.module";
    const LOGIC_BOOL: &str = "QueryLogicGetBool";
    const BOOT_PLUG: &str = "IsBoot";
    const DROP_ALL_EQUIP: &str = "OneShotEquipmentUserRequestDropAll";
    const DROP_RESERVE: &str = "OneShotDropReserveDropItemCreate";
    const BIG_RESPAWN: &str = "OneShotPoeBigRequestSetIsRespawnFlag";
    const BIG_INIT_GD: &str = "OneShotPoeBigInitGameDataProc";
    const BIG_DROP_OW: &str = "OneShotDropSetOverWriteParam";
    const REQ_DEATH: &str = "OneShotDeathRequestDeath";
    const INVINCIBLE: &str = "ExecutePoeBaseEnableInvincible.module";
    const BIG_WALKBACK: &str = "PoeBig.actgion.walkbackwards.module";
    const BIG_ALPHA_UTIL: &str = "ExecutePoeAlphaParamProc";
    const GET_ACTION_VERB: &str = "QueryBSAGetActionVerb";
    const TARGET_QUERY: &str = "QueryTargetGetTargetInfoActor";
    const BRAIN_UPDATER: &str = "SelectorBSABrainVerbUpdater";
    const LAND_CHILD_PLUG: &str = "__CHILD_ENUM[6]";
    const FILTER_NONE: &str = "PerceptionFilterNone";
    const MEG_BATTLE_DISABLED: &str = "PoeMeg_IsBattleDisabledUntilAppear";
    const GUARD_CALC: u32 = 2299885945;
    const VERT_MIN: f32 = -30.0;
    const HYRULE_ANGLE: f32 = 180.0;
    const HYRULE_SIGHT: f32 = 45.0;
    const COMPOSER_ANGLE: f32 = 180.0;
    const COMPOSER_SIGHT: f32 = 20.0;
    const COMPOSER_INTUITION: f32 = 8.0;
    const LAND_VERB: i32 = 12;
    const GETUP_VERB: i32 = 4;
    const GETUP_ACTION_VERB: i32 = 90;
    const COMPOSER_WAIT_VERB: i32 = 38;
    const RETURN_HOME_VERB: i32 = 16;
    const BREAK_UP_VERB: i32 = 39;
    const MEG_EVENT_VERB: i32 = 57;
    const CMD_BYTES: usize = 24;
    const OUT_LINKED_MASK: u32 = 0x3fff_ffff;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    fn ref_path<'a>(by: &'a Byml, key: &str) -> &'a str {
        by.root.get("Components").and_then(|c| c.get(key)).and_then(Node::as_str).unwrap().strip_prefix('?').unwrap()
    }

    fn brain_mod_path(brain: &Ainb, needle: &str) -> String {
        let f: &str = files(brain).into_iter().find(|f| f.contains(needle)).unwrap();
        format!("AI/{f}")
    }

    #[test]
    fn kind_predicates_match_eight_fixed_poes_and_exclude_vanilla_poe() {
        assert!(is_hyrule(HYRULE) && !is_sister(HYRULE));
        for k in [AMY, BETH, JOELLE] {
            assert!(is_sister(k) && is_fixed(k));
        }
        assert!(is_meg(MEG) && is_fixed(MEG));
        for k in [FLAT, SHARP] {
            assert!(is_composer(k) && is_fixed(k));
        }
        assert!(is_big(BIG) && is_fixed(BIG));
        assert!(!is_fixed("Enemy_Poe") && !is_fixed("Enemy_Poe_Big"));
    }

    #[test]
    fn hyrule_poe_and_all_three_sisters_patch_audit_and_stage_idempotently() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst, &KINDS).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);

        for (base_k, clone_k) in PAIRS {
            let co: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(clone_k)).unwrap();
            let ces: Vec<Entry> = sarc::parse(&rf.zs.decompress(&co.z).unwrap()).unwrap();
            let orig: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(base_k)).unwrap()).unwrap();
            for b in &orig {
                let got: &Entry = sarc::get(&ces, &b.name).unwrap();
                assert_eq!(got.data, b.data, "{clone_k} mutated vanilla path {}", b.name);
            }
            for e in ces.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&a).is_empty(), "{clone_k} {}: {:?}", e.name, audit(&a));
            }
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::actor_file(clone_k)), "{clone_k} missing actor size");
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(clone_k)), "{clone_k} missing perc size");
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::pack_of(clone_k)), "{clone_k} missing pack size");
        }

        let ho: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(HYRULE)).unwrap();
        let hes: Vec<Entry> = sarc::parse(&rf.zs.decompress(&ho.z).unwrap()).unwrap();
        let h_act: Byml = Byml::parse(&sarc::get(&hes, &pk::actor_file(HYRULE)).unwrap().data).unwrap();
        let h_bsa_path: &str = ref_path(&h_act, BSA_REF);
        let h_bsa: Byml = Byml::parse(&sarc::get(&hes, h_bsa_path).unwrap().data).unwrap();
        let h_brain_path: String = ain_to_path(h_bsa.root.get("BrainAinPath").and_then(Node::as_str).unwrap());
        let h_action_path: String = ain_to_path(h_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str).unwrap());
        let h_util_path: String = ain_to_path(h_bsa.root.get("UtilityAinPath").and_then(Node::as_str).unwrap());
        let h_perc: Byml = Byml::parse(&sarc::get(&hes, &pk::perception_file(HYRULE)).unwrap().data).unwrap();
        assert_eq!(h_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(HYRULE_ANGLE)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverHorizontalRange")), Some(&Node::F32(HYRULE_SIGHT)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
        let h_brain: Ainb = Ainb::parse(&sarc::get(&hes, &h_brain_path).unwrap().data).unwrap();
        let h_ts: usize = h_brain.find_els(TARGET_SEARCH)[0];
        assert_eq!(h_brain.in_s32(h_ts, "SenseType"), Some(0));
        let h_nf: usize = h_brain.params[h_ts].group(2).iter().find(|p| h_brain.s(p.b) == "TargetNotFound").unwrap().a as usize;
        assert_eq!(h_brain.prop_s32(h_nf, "BrainVerb"), Some(LAND_VERB));
        let h_land_path: String = brain_mod_path(&h_brain, ".brain.landbattle.module.ainb");
        let h_land: Ainb = Ainb::parse(&sarc::get(&hes, &h_land_path).unwrap().data).unwrap();
        let h_room: usize = h_land.find_els(ROOM_CHK)[0];
        let h_stack: usize = h_land.find_els(STACK)[0];
        assert!(!h_land.params[h_stack].group(2).iter().any(|pl| pl.a as usize == h_room));
        for p in &h_land.params {
            for pl in &p.plugs {
                assert!(h_land.el_name(pl.a as usize) != SET_BRAIN || !matches!(h_land.prop_s32(pl.a as usize, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)));
            }
        }
        let h_action: Ainb = Ainb::parse(&sarc::get(&hes, &h_action_path).unwrap().data).unwrap();
        let h_alpha: usize = h_action.find_els(ALPHA_PROC)[0];
        assert_eq!(h_action.input(1, h_action.find_in(h_alpha, 1, "IsSleep").unwrap()).map(|x| x.val[0]), Some(0));
        for p in &h_action.params {
            for pl in &p.plugs {
                assert!(h_action.el_name(pl.a as usize) != DELETE_ACTOR);
            }
        }
        let h_util: Ainb = Ainb::parse(&sarc::get(&hes, &h_util_path).unwrap().data).unwrap();
        let h_anch: usize = h_util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..h_util.els.len()).filter(|&i| h_util.el_type(i) == 3).any(|i| h_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == h_anch))));
        let h_phys_path: &str = ref_path(&h_act, PHYSICS_REF);
        let h_phys: Byml = Byml::parse(&sarc::get(&hes, h_phys_path).unwrap().data).unwrap();
        let h_ctrl_path: String = unwork(h_phys.root.get("ControllerSetPath").and_then(Node::as_str).unwrap()).unwrap();
        let h_ctrl_raw: &[u8] = &sarc::get(&hes, &h_ctrl_path).unwrap().data;
        let h_tgt_path: String = format!("Phive/RigidBodySensorParam/{HYRULE}_Tgt.phive__RigidBodySensorParam.bgyml");
        assert!(Byml::parse(h_ctrl_raw).is_ok());
        let h_tgt: Byml = Byml::parse(&sarc::get(&hes, &h_tgt_path).unwrap().data).unwrap();
        assert!(h_tgt.root.get("SubLayerSensor").is_none());
        let h_life_path: &str = ref_path(&h_act, LIFE_REF);
        let h_life: Byml = Byml::parse(&sarc::get(&hes, h_life_path).unwrap().data).unwrap();
        let h_dmg_path: String = unwork(h_life.root.get("DamageParameters").and_then(Node::as_str).unwrap()).unwrap();
        let h_dmg: Byml = Byml::parse(&sarc::get(&hes, &h_dmg_path).unwrap().data).unwrap();
        assert_eq!(h_dmg.root.get("GuardCalculatorExtensionType"), Some(&Node::U32(GUARD_CALC)));

        for k in [AMY, BETH, JOELLE] {
            let so: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(k)).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&so.z).unwrap()).unwrap();
            let s_act: Byml = Byml::parse(&sarc::get(&es, &pk::actor_file(k)).unwrap().data).unwrap();
            let s_perc: Byml = Byml::parse(&sarc::get(&es, &pk::perception_file(k)).unwrap().data).unwrap();
            assert_eq!(s_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
            let s_bsa: Byml = Byml::parse(&sarc::get(&es, ref_path(&s_act, BSA_REF)).unwrap().data).unwrap();
            let s_brain: Ainb = Ainb::parse(&sarc::get(&es, &ain_to_path(s_bsa.root.get("BrainAinPath").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
            let s_land: Ainb = Ainb::parse(&sarc::get(&es, &brain_mod_path(&s_brain, ".brain.landbattle.module.ainb")).unwrap().data).unwrap();
            let s_room: usize = s_land.find_els(ROOM_CHK)[0];
            let s_stack: usize = s_land.find_els(STACK)[0];
            assert!(!s_land.params[s_stack].group(2).iter().any(|pl| pl.a as usize == s_room));
            let s_util: Ainb = Ainb::parse(&sarc::get(&es, &ain_to_path(s_bsa.root.get("UtilityAinPath").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
            let s_anch: usize = s_util.find_els(ANCHOR_HOME)[0];
            assert!(!(0..s_util.els.len()).filter(|&i| s_util.el_type(i) == 3).any(|i| s_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == s_anch))));
        }

        let mo: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(MEG)).unwrap();
        let mes: Vec<Entry> = sarc::parse(&rf.zs.decompress(&mo.z).unwrap()).unwrap();
        let m_act: Byml = Byml::parse(&sarc::get(&mes, &pk::actor_file(MEG)).unwrap().data).unwrap();
        assert_eq!(ref_path(&m_act, EVENT_REF), EVENT_COMMON);
        let m_bsa: Byml = Byml::parse(&sarc::get(&mes, ref_path(&m_act, BSA_REF)).unwrap().data).unwrap();
        let m_gpt: Byml = Byml::parse(&sarc::get(&mes, ref_path(&m_act, GPT_REF)).unwrap().data).unwrap();
        let m_com_path: &str = m_gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let m_com: Byml = Byml::parse(&sarc::get(&mes, m_com_path).unwrap().data).unwrap();
        assert_eq!(m_com.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        assert_eq!(m_com.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(m_com.root.get("SelectIdleBrainVerbDefault"), m_com.root.get("EnterBattleOnInitBrainVerb"));
        let m_bb_info: Byml = Byml::parse(&sarc::get(&mes, ref_path(&m_act, BB_REF)).unwrap().data).unwrap();
        let m_bb_path: String = unwork(m_bb_info.root.get("BlackboardParamTables").unwrap().as_arr().unwrap().iter().find_map(|x| x.as_str().filter(|s| s.contains(MEG))).unwrap()).unwrap();
        let m_bb: Byml = Byml::parse(&sarc::get(&mes, &m_bb_path).unwrap().data).unwrap();
        let m_bools: &[Node] = m_bb.root.get("BlackboardParamBoolArray").unwrap().as_arr().unwrap();
        assert!(m_bools.iter().any(|x| x.get("BBKey").and_then(Node::as_str) == Some(MEG_BATTLE_DISABLED) && x.get("InitVal") == Some(&Node::Bool(false))));
        let m_perc: Byml = Byml::parse(&sarc::get(&mes, &pk::perception_file(MEG)).unwrap().data).unwrap();
        assert_eq!(m_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(m_perc.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
        assert_eq!(m_perc.root.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
        for s_node in [
            m_perc.root.get("SightParam").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("Sleep").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("LandBattle").unwrap(),
            m_perc.root.get("CustomSightParam").unwrap().get("ForceBattle").unwrap(),
        ] {
            assert_eq!(s_node.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
            assert_eq!(s_node.get("DiscoverAngle"), Some(&Node::F32(HYRULE_ANGLE)));
            assert_eq!(s_node.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(VERT_MIN)));
            assert_eq!(s_node.get("DiscoverVerticalRangeMin"), Some(&Node::F32(VERT_MIN)));
        }
        let m_brain: Ainb = Ainb::parse(&sarc::get(&mes, &ain_to_path(m_bsa.root.get("BrainAinPath").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
        for i in m_brain.find_els(TARGET_SEARCH) {
            assert_eq!(m_brain.in_s32(i, "SenseType"), Some(0));
            assert_eq!(m_brain.prop_bool(i, "TrackTarget"), Some(true));
        }
        for i in m_brain.find_els(SET_BRAIN) {
            assert_ne!(m_brain.prop_s32(i, "BrainVerb"), Some(GETUP_VERB));
        }
        let m_updater: usize = m_brain.find_els(BRAIN_UPDATER)[0];
        let m_land_node: usize = m_brain.params[m_updater].group(2).iter().find(|pl| m_brain.s(pl.b) == LAND_CHILD_PLUG).unwrap().a as usize;
        let m_land_path: String = brain_mod_path(&m_brain, ".brain.landbattle.module.ainb");
        assert_eq!(m_brain.el_name(m_land_node), stem(&m_land_path));
        let m_land: Ainb = Ainb::parse(&sarc::get(&mes, &m_land_path).unwrap().data).unwrap();
        let g_es: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let m_land_mods: Vec<&str> = files(&m_land);
        assert!(m_land_mods.contains(&TARGET_SEARCH_FILE));
        for mf in &m_land_mods {
            let ai_path: String = format!("AI/{mf}");
            assert!(sarc::get(&mes, &ai_path).is_some() || sarc::get(&g_es, &ai_path).is_some(), "{m_land_path} missing {mf}");
        }
        let m_sim: usize = (0..m_land.els.len())
            .find(|&i| m_land.el_type(i) == 3 && m_land.params[i].group(2).iter().any(|pl| m_land.el_name(pl.a as usize) == "BossCommon.TargetBaseProcCheck.module"))
            .unwrap();
        let m_sel: usize = *m_land.params[m_sim].group(2).iter().map(|pl| pl.a as usize).collect::<Vec<_>>().last().unwrap();
        assert_eq!(m_land.el_type(m_sel), hook::SWITCH);
        let m_sel_in: crate::ainb::Input = m_land.input(1, m_land.find_in(m_sel, 1, "Input").unwrap()).unwrap();
        let m_tq: usize = m_sel_in.src as usize;
        assert_eq!(m_land.el_name(m_tq), TARGET_QUERY);
        let m_tq_base: usize = m_land.params[m_tq].ioe[1][2] as usize;
        let m_tq_n: usize = m_land.params[m_tq].ioe[1][3] as usize;
        let m_tq_out: usize = (0..m_tq_n).find(|&j| {
            let o: usize = (m_tq_base + j) * 4;
            let w: u32 = u32::from_le_bytes([m_land.outs[1][o], m_land.outs[1][o + 1], m_land.outs[1][o + 2], m_land.outs[1][o + 3]]);
            m_land.s(w & OUT_LINKED_MASK) == "IsValidTargetInfo"
        }).unwrap();
        let m_tq_o: usize = (m_tq_base + m_tq_out) * 4;
        let m_tq_word: u32 = u32::from_le_bytes([m_land.outs[1][m_tq_o], m_land.outs[1][m_tq_o + 1], m_land.outs[1][m_tq_o + 2], m_land.outs[1][m_tq_o + 3]]);
        assert_ne!(m_tq_word & LINKED, 0);
        let m_ret_path: String = brain_mod_path(&m_brain, "ReturnFromEventAI");
        let m_ret: Ainb = Ainb::parse(&sarc::get(&mes, &m_ret_path).unwrap().data).unwrap();
        for i in m_ret.find_els(SET_BRAIN) {
            assert_ne!(m_ret.prop_s32(i, "BrainVerb"), Some(MEG_EVENT_VERB));
            assert_eq!(m_ret.prop_s32(i, "BrainVerb"), Some(LAND_VERB));
        }

        for (k, base_k) in [(FLAT, FLAT_BASE), (SHARP, SHARP_BASE)] {
            assert_eq!(base_of(k), Some(base_k));
            let co: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(k)).unwrap();
            let ces: Vec<Entry> = sarc::parse(&rf.zs.decompress(&co.z).unwrap()).unwrap();
            let c_act: Byml = Byml::parse(&sarc::get(&ces, &pk::actor_file(k)).unwrap().data).unwrap();
            assert_eq!(ref_path(&c_act, EVENT_REF), EVENT_COMMON);
            let c_bsa: Byml = Byml::parse(&sarc::get(&ces, ref_path(&c_act, BSA_REF)).unwrap().data).unwrap();
            let c_perc: Byml = Byml::parse(&sarc::get(&ces, &pk::perception_file(k)).unwrap().data).unwrap();
            assert_eq!(c_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(c_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
            assert_eq!(c_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(COMPOSER_ANGLE)));
            assert_eq!(c_perc.root.get("SightParam").and_then(|s| s.get("DiscoverHorizontalRange")), Some(&Node::F32(COMPOSER_SIGHT)));
            let c_sleep: &Node = c_perc.root.get("CustomSightParam").unwrap().get("Sleep").unwrap();
            assert_eq!(c_sleep.get("DefaultFilter"), Some(&Node::Str(FILTER_NONE.to_string())));
            assert_eq!(c_sleep.get("DiscoverAngle"), Some(&Node::F32(COMPOSER_ANGLE)));
            assert_eq!(c_perc.root.get("IntuitionParam").and_then(|s| s.get("Range")), Some(&Node::F32(COMPOSER_INTUITION)));
            let c_brain: Ainb = Ainb::parse(&sarc::get(&ces, &ain_to_path(c_bsa.root.get("BrainAinPath").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
            let c_boot: usize = c_brain.find_els(LOGIC_BOOL).into_iter().find(|&i| c_brain.in_str(i, "PlugName") == Some(BOOT_PLUG)).unwrap();
            for i in 0..c_brain.els.len() {
                if c_brain.el_type(i) == hook::SWITCH && c_brain.input_ids(i, 1).into_iter().any(|g: usize| c_brain.input(1, g).is_some_and(|x| x.src == c_boot as i16)) {
                    for pl in c_brain.params[i].group(2) {
                        assert_eq!(c_brain.el_name(pl.a as usize), SET_BRAIN);
                        assert_eq!(c_brain.prop_s32(pl.a as usize, "BrainVerb"), Some(GETUP_VERB));
                    }
                }
            }
            for w_el in c_brain.find_els(BOKOBLIN_WAIT) {
                if matches!(c_brain.prop_s32(w_el, "BrainVerb"), Some(LAND_VERB) | Some(COMPOSER_WAIT_VERB)) {
                    assert_eq!(c_brain.prop_bool(w_el, "IsCheckTargetBySystem"), Some(true));
                }
            }
            let c_land: Ainb = Ainb::parse(&sarc::get(&ces, &brain_mod_path(&c_brain, ".brain.landbattle.module.ainb")).unwrap().data).unwrap();
            let c_room: usize = c_land.find_els(ROOM_CHK)[0];
            let c_stack: usize = c_land.find_els(STACK)[0];
            assert!(!c_land.params[c_stack].group(2).iter().any(|pl| pl.a as usize == c_room));
            let c_action: Ainb = Ainb::parse(&sarc::get(&ces, &ain_to_path(c_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
            let c_die_path: String = brain_mod_path(&c_action, ".action.interruptdie.module.ainb");
            let c_die: Ainb = Ainb::parse(&sarc::get(&ces, &c_die_path).unwrap().data).unwrap();
            for p in &c_die.params {
                for pl in p.group(2) {
                    assert_ne!(c_die.el_name(pl.a as usize), DROP_ALL_EQUIP);
                }
            }
        }

        let bo: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(BIG)).unwrap();
        let bes: Vec<Entry> = sarc::parse(&rf.zs.decompress(&bo.z).unwrap()).unwrap();
        let b_act: Byml = Byml::parse(&sarc::get(&bes, &pk::actor_file(BIG)).unwrap().data).unwrap();
        assert_eq!(ref_path(&b_act, DROP_REF), DROP_DEFAULT);
        assert_eq!(ref_path(&b_act, DEATH_REF), HYRULE_DEATH);
        let b_game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let b_game_row: &Node = rows::find(&b_game, BIG).unwrap();
        assert_eq!(b_game_row.get(RESPAWN), Some(&Node::Bool(true)));
        let b_gpt: Byml = Byml::parse(&sarc::get(&bes, ref_path(&b_act, GPT_REF)).unwrap().data).unwrap();
        let b_com_path: &str = b_gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let b_com: Byml = Byml::parse(&sarc::get(&bes, b_com_path).unwrap().data).unwrap();
        assert_eq!(b_com.root.get("EnterBattleOnInitBrainVerb"), b_com.root.get("SelectIdleBrainVerbDefault"));
        assert_eq!(b_com.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(b_com.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        let b_bsa: Byml = Byml::parse(&sarc::get(&bes, ref_path(&b_act, BSA_REF)).unwrap().data).unwrap();
        assert_eq!(b_bsa.root.get("SchedulerParamPath").and_then(Node::as_str), Some(HYRULE_SCHED_PATH));
        for p in BIG_COPY_FROM_HYRULE {
            assert!(sarc::get(&bes, p).is_some(), "missing copied {p}");
        }
        let b_life: Byml = Byml::parse(&sarc::get(&bes, ref_path(&b_act, LIFE_REF)).unwrap().data).unwrap();
        let b_dmg_path: String = unwork(b_life.root.get("DamageParameters").and_then(Node::as_str).unwrap()).unwrap();
        let b_dmg: Byml = Byml::parse(&sarc::get(&bes, &b_dmg_path).unwrap().data).unwrap();
        assert_eq!(b_dmg.root.get("GuardCalculatorExtensionType"), Some(&Node::U32(GUARD_CALC)));
        let b_action: Ainb = Ainb::parse(&sarc::get(&bes, &ain_to_path(b_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
        let b_getup_el: usize = (0..b_action.cmds.len() / CMD_BYTES)
            .find_map(|i| {
                let o: usize = i * CMD_BYTES;
                let noff: u32 = u32::from_le_bytes([b_action.cmds[o], b_action.cmds[o + 1], b_action.cmds[o + 2], b_action.cmds[o + 3]]);
                (b_action.s(noff) == "GetUp").then(|| u16::from_le_bytes([b_action.cmds[o + 20], b_action.cmds[o + 21]]) as usize)
            })
            .unwrap();
        assert_eq!(b_action.el_name(b_getup_el), "PoeBig.action.getup.module");
        let b_die_path: String = brain_mod_path(&b_action, ".action.die.module.ainb");
        let b_die: Ainb = Ainb::parse(&sarc::get(&bes, &b_die_path).unwrap().data).unwrap();
        for p in &b_die.params {
            for pl in p.group(2) {
                assert_ne!(b_die.el_name(pl.a as usize), DROP_RESERVE);
            }
        }
        for p in &b_action.params {
            for pl in p.group(2) {
                let nm: &str = b_action.el_name(pl.a as usize);
                assert!(nm != BIG_RESPAWN && nm != REQ_DEATH && nm != INVINCIBLE && nm != BIG_WALKBACK, "{nm}");
            }
        }
        let b_util: Ainb = Ainb::parse(&sarc::get(&bes, &ain_to_path(b_bsa.root.get("UtilityAinPath").and_then(Node::as_str).unwrap())).unwrap().data).unwrap();
        let b_verb_sel: usize = (0..b_util.els.len())
            .find(|&i| b_util.el_type(i) == 1 && b_util.params[i].group(5).iter().any(|pl| b_util.el_name(pl.a as usize) == GET_ACTION_VERB))
            .unwrap();
        let b_verb_cases: Vec<(i32, &str)> = b_util.params[b_verb_sel]
            .group(2)
            .iter()
            .map(|pl| (i32::from_le_bytes([pl.extra[4], pl.extra[5], pl.extra[6], pl.extra[7]]), b_util.el_name(pl.a as usize)))
            .collect();
        assert!(b_verb_cases.contains(&(GETUP_ACTION_VERB, DUMMY)));
        assert_eq!(b_verb_cases.last(), Some(&(0, BIG_ALPHA_UTIL)));
        for p in &b_util.params {
            for pl in p.group(2) {
                let nm: &str = b_util.el_name(pl.a as usize);
                assert!(nm != BIG_RESPAWN && nm != BIG_INIT_GD && nm != BIG_DROP_OW && nm != ANCHOR_HOME, "{nm}");
            }
        }

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: HYRULE.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![HYRULE]);

        let fe: crate::enemy_rando::swap_plando::Entry = pe(&format!("{}:{:016x}={AMY}", from.map, from.hash.unwrap())).unwrap();
        let fpk: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: BETH.to_string() };
        let fw: ew::Written = ew::write_forced(&mut rf, &none, &[fpk], &[fe]).unwrap();
        assert_eq!(placed(&mut rf, &fw.outs).unwrap(), vec![BETH]);

        let add: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pj".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: JOELLE.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        assert_eq!(placed(&mut rf, &xs).unwrap(), vec![JOELLE]);

        let add_f: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pf".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: FLAT.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let add_s: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-ps".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: SHARP.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let add_b: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pb".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: BIG.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xcs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add_f, add_s, add_b]).unwrap();
        assert_eq!(placed(&mut rf, &xcs).unwrap(), vec![FLAT, SHARP, BIG]);
    }
}
