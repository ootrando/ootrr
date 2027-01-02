use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const WHITE_BASE: &str = "Enemy_Bubble_White";
pub const WHITE: &str = "Enemy_C_BubbleWhite";
pub const GREEN_BIG_BASE: &str = "Enemy_Bubble_Green_Big";
pub const GREEN_BIG: &str = "Enemy_C_BubbleGreenBig";
pub const BLUE_BASE: &str = "Enemy_Bubble_Blue";
pub const BLUE: &str = "Enemy_C_BubbleBlue";
pub const PAIRS: [(&str, &str); 3] = [(WHITE_BASE, WHITE), (GREEN_BIG_BASE, GREEN_BIG), (BLUE_BASE, BLUE)];

const WHITE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BubbleWhite.json");
const GREEN_BIG_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BubbleGreenBig.json");
const BLUE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_BubbleBlue.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[WHITE, GREEN_BIG, BLUE])
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        WHITE => WHITE_RECIPE,
        GREEN_BIG => GREEN_BIG_RECIPE,
        BLUE => BLUE_RECIPE,
        _ => return Err(E::Msg(format!("bubble copy: unknown class {class}"))),
    };
    parse(raw).map_err(|e| E::Msg(format!("bubble recipe for {class}: {e}")))
}

pub fn stage_with(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    let parsed: Vec<Recipe> = classes.iter().map(|c| {
        let r: Recipe = recipe_for(c)?;
        layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))
    }).collect::<Res<Vec<Recipe>>>()?;
    let refs: Vec<&Recipe> = parsed.iter().collect();
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_many_layers(rf, have, rst, &refs, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    stage_with(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "bubble copy: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml as By, Node as Nd};
    use crate::custom_enemies::floormaster_mini::{file, stem};
    use crate::custom_enemies::pack::{bsa_file, common_file, land_asc_file, sched_file, table_file as gpt_file, verb_id};
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    const VOL_STATS_REF: &str = "VolumeStatsUserRef";
    const SRC_VOL_STATS: &str = "Component/VolumeStatsUserParam/Enemy.game__component__VolumeStatsUserParam.bgyml";
    const SRC_BASE_BUBBLE: &str = "Game/Bubble/Enemy_BubbleBase.game__enemy__Bubble.bgyml";
    const GREEN_BIG_LAND_AINB: &str = "AI/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ainb";
    const GREEN_BIG_ACTION_AINB: &str = "AI/Enemy_C_BubbleGreenBig.action.root.ainb";
    const GREEN_BIG_LAND_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig_LandBattle.actionseq.root.ain";
    const GREEN_BIG_ACTION_AIN: &str = "Work/AI/Root/Enemy/Enemy_C_BubbleGreenBig.action.root.ain";
    const AS_QUERY: &str = "QueryASIsPlayingSame";
    const STR_KIND: usize = 3;
    const DISCOVER_RANGE: f32 = 12.0;
    const SUB_DISCOVER_RANGE: f32 = 18.0;
    const INTUITION_RANGE: f32 = 4.0;
    const FULL_ANGLE: f32 = 180.0;
    const VERT_CLOSE_MIN: f32 = -15.0;
    const APPROACH_DIST: f32 = 12.0;
    const FLOAT_HEIGHT: f32 = 1.0;
    const CHANCE_TIME: f32 = 60.0;
    const TOO_FAR_DIST: f32 = 28.0;
    const MOVE_CIRCLE_RADIUS: f32 = 3.5;
    const MOVE_ROT_ANGLE: f32 = 80.0;
    const FLOATING_CHASE_SPEED: f32 = 2.75;
    const WANDER_VERB: i64 = 696_969_026;
    const PATROL_VERB: i64 = 318_599_566;
    const RETURN_HOME_VERB: i64 = 3_340_390_354;
    const WHITE_WANDER_AIN: &str = "AI/Enemy_Bubble_White_Wander.actionseq.root.ainb";
    const BLUE_BOMB_COND: &str = "BSA/ConditionContainer/Enemy_Bubble_LandBattle_MoveToBombAndAction.game__bsa__ConditionContainer.bgyml";
    const WHITE_WANDER_FILES: [&str; 2] = [WHITE_WANDER_AIN, BLUE_BOMB_COND];
    const BASIC_ATTACK_MOD: &str = "AI/Bubble.action.basicattack.module.ainb";
    const FLY_MOD: &str = "AI/Bubble.action.fly.module.ainb";
    const REPELLED_MOD: &str = "AI/Bubble.action.interruptrepelled.module.ainb";
    const SMALL_DMG_MOD: &str = "AI/BubbleBase.action.interrutptsmalldamage.module.ainb";
    const GREEN_BIG_BASIC_ATTACK_MOD: &str = "AI/BubbleGreenBig.action.basicattack.module.ainb";
    const GREEN_BIG_FLY_MOD: &str = "AI/BubbleGreenBig.action.fly.module.ainb";
    const GREEN_BIG_HOP_MOVE_MOD: &str = "AI/BubbleGreenBig.action.HopMove.module.ainb";
    const GREEN_BIG_HOVER_WAIT_MOD: &str = "AI/BubbleGreenBig.action.hoverwait.module.ainb";
    const GREEN_BIG_REPELLED_MOD: &str = "AI/BubbleGreenBig.action.interruptrepelled.module.ainb";
    const GREEN_BIG_SMALL_DMG_MOD: &str = "AI/BubbleGreenBig.action.interrutptsmalldamage.module.ainb";
    const AS_PLAY: &str = "ExecuteASPlay";
    const STOP_PLAY_AS: &str = "Common.ExecuteStopAndPlayAS.module";
    const ONE_SHOT_AS: &str = "OneShotASPlay";
    const AS_CMD: &str = "ASCommand";

    fn bubble_file(name: &str) -> String {
        format!("Game/Bubble/{name}.game__enemy__Bubble.bgyml")
    }

    fn wander_asc_file(name: &str) -> String {
        format!("Game/BSA/ActionSeqContainer/{name}_Wander.game__bsa__ActionSeqContainer.bgyml")
    }

    fn cct_file(name: &str) -> String {
        format!("Phive/CharacterControllerParam/{name}.phive__CharacterControllerParam.bgyml")
    }

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn bubble_pack_patches_update_perception_on_custom_copies() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[WHITE, GREEN_BIG, BLUE]).unwrap();

        let w_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(WHITE)).unwrap();
        let w_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&w_out.z).unwrap()).unwrap();
        let w_by: By = By::parse(&w_es.iter().find(|e| e.name == pk::perception_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_by.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(w_by.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(w_by.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(w_by.root.get("SightParam").and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(DISCOVER_RANGE)));
        assert_eq!(w_by.root.get("SightParam").and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(SUB_DISCOVER_RANGE)));
        assert_eq!(w_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(w_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        let w_bub: By = By::parse(&w_es.iter().find(|e| e.name == bubble_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_bub.root.get("BubbleType"), Some(&Nd::U32(514_191_206)));
        assert_eq!(w_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(w_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));
        let w_com: By = By::parse(&w_es.iter().find(|e| e.name == common_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_com.root.get("SelectIdleBrainVerbDefault"), Some(&Nd::U32(WANDER_VERB as u32)));
        assert_eq!(w_com.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
        let w_gpt: By = By::parse(&w_es.iter().find(|e| e.name == gpt_file(WHITE)).unwrap().data).unwrap();
        assert_eq!(w_gpt.root.get("Components").and_then(|n| n.get("BubbleBaseParam")), Some(&Nd::Str(format!("?{}", bubble_file(WHITE)))));
        assert_eq!(w_gpt.root.get("Components").and_then(|n| n.get("EnemyCommonParam")), Some(&Nd::Str(format!("?{}", common_file(WHITE)))));

        let g_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(GREEN_BIG)).unwrap();
        let g_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&g_out.z).unwrap()).unwrap();
        let g_by: By = By::parse(&g_es.iter().find(|e| e.name == pk::perception_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_by.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(g_by.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(g_by.root.get("SightParam").and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(g_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(g_by.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverHorizontalRange")), Some(&Nd::F32(SUB_DISCOVER_RANGE)));
        assert_eq!(g_by.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        assert_eq!(g_by.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        let g_com: By = By::parse(&g_es.iter().find(|e| e.name == common_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_com.root.get("SelectIdleBrainVerbDefault"), Some(&Nd::U32(WANDER_VERB as u32)));
        let g_bub: By = By::parse(&g_es.iter().find(|e| e.name == bubble_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_bub.root.get("$parent"), Some(&Nd::Str(pk::work(SRC_BASE_BUBBLE))));
        assert_eq!(g_bub.root.get("BubbleType"), Some(&Nd::U32(4_207_945_946)));
        assert_eq!(g_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(g_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));
        assert_eq!(g_bub.root.get("MoveCircleRadius"), Some(&Nd::F32(MOVE_CIRCLE_RADIUS)));
        assert_eq!(g_bub.root.get("MoveTargetDirRotMaxAngle"), Some(&Nd::F32(MOVE_ROT_ANGLE)));
        assert_eq!(g_bub.root.get("MoveTargetDirRotMinAngle"), Some(&Nd::F32(MOVE_ROT_ANGLE)));
        let g_actor: By = By::parse(&g_es.iter().find(|e| e.name == pk::actor_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_actor.root.get("Components").and_then(|n| n.get(VOL_STATS_REF)), Some(&Nd::Str(format!("?{SRC_VOL_STATS}"))));
        let b_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BLUE_BASE)).unwrap()).unwrap();
        assert_eq!(
            g_es.iter().find(|e| e.name == SRC_VOL_STATS).unwrap().data,
            b_base.iter().find(|e| e.name == SRC_VOL_STATS).unwrap().data
        );
        let g_asc: By = By::parse(&g_es.iter().find(|e| e.name == land_asc_file(GREEN_BIG)).unwrap().data).unwrap();
        let Nd::Arr(g_lseqs) = g_asc.root.get("ActionSeqs").unwrap() else {
            panic!("ActionSeqs is not an array");
        };
        assert!(g_lseqs.iter().any(|s| s.get("AinPath") == Some(&Nd::Str(GREEN_BIG_LAND_AIN.to_string()))));
        for s in g_lseqs {
            assert_eq!(s.get("SuccessForbidFrames"), Some(&Nd::F32(0.0)));
            assert_eq!(s.get("FailureForbidFrames"), Some(&Nd::F32(0.0)));
        }
        let g_wasc: By = By::parse(&g_es.iter().find(|e| e.name == wander_asc_file(GREEN_BIG)).unwrap().data).unwrap();
        let Nd::Arr(g_wseqs) = g_wasc.root.get("ActionSeqs").unwrap() else {
            panic!("Wander ActionSeqs is not an array");
        };
        for s in g_wseqs {
            assert_eq!(s.get("SuccessForbidFrames"), Some(&Nd::F32(0.0)));
            assert_eq!(s.get("FailureForbidFrames"), Some(&Nd::F32(0.0)));
        }
        let g_bsa: By = By::parse(&g_es.iter().find(|e| e.name == bsa_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_bsa.root.get("ActionSlotMainAin"), Some(&Nd::Str(GREEN_BIG_ACTION_AIN.to_string())));
        let g_land: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_LAND_AINB).unwrap().data).unwrap();
        assert!(audit(&g_land).is_empty());
        assert!(!g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("AppearOneTime")));
        assert!(!g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Attack")));
        assert!(g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Walk")));
        assert!(g_land.find_els(AS_QUERY).into_iter().any(|i| g_land.in_str(i, AS_CMD) == Some("Run")));
        let g_act: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_ACTION_AINB).unwrap().data).unwrap();
        assert!(audit(&g_act).is_empty());
        assert!(!g_act.find_els(AS_PLAY).into_iter().any(|i| g_act.prop_str(i, AS_CMD) == Some("Find")));
        for i in 0..g_act.els.len() {
            assert_ne!(g_act.prop_str(i, AS_CMD), Some("AppearOneTime"), "el {i} still plays AppearOneTime");
            assert_ne!(g_act.prop_str(i, AS_CMD), Some("Appear"), "el {i} still plays Appear");
            for g in g_act.input_ids(i, STR_KIND) {
                if let Some(inp) = g_act.input(STR_KIND, g) {
                    let k: &str = g_act.s(inp.name);
                    assert_ne!(g_act.in_str(i, k), Some("AppearOneTime"), "el {i} input {k} still has AppearOneTime");
                    assert_ne!(g_act.in_str(i, k), Some("Appear"), "el {i} input {k} still has Appear");
                }
            }
        }
        assert!(g_act.find_els(stem(BASIC_ATTACK_MOD)).is_empty());
        assert!(g_act.find_els(stem(FLY_MOD)).is_empty());
        assert!(g_act.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(g_act.find_els(stem(SMALL_DMG_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_BASIC_ATTACK_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_FLY_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        assert!(!g_act.find_els(stem(GREEN_BIG_SMALL_DMG_MOD)).is_empty());
        let g_act_files: Vec<&str> = super::super::floormaster_mini::files(&g_act);
        assert!(g_act_files.contains(&file(GREEN_BIG_BASIC_ATTACK_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_FLY_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(g_act_files.contains(&file(GREEN_BIG_SMALL_DMG_MOD)));
        assert!(!g_act_files.contains(&file(BASIC_ATTACK_MOD)));
        assert!(!g_act_files.contains(&file(FLY_MOD)));
        assert!(!g_act_files.contains(&file(REPELLED_MOD)));
        assert!(!g_act_files.contains(&file(SMALL_DMG_MOD)));
        let g_atk: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_BASIC_ATTACK_MOD).unwrap().data).unwrap();
        assert!(audit(&g_atk).is_empty());
        assert!(!g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack_St")));
        assert!(!g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack")));
        assert!(!g_atk.find_els(ONE_SHOT_AS).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Attack")));
        assert!(g_atk.find_els(AS_PLAY).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Run")));
        assert!(g_atk.find_els(ONE_SHOT_AS).into_iter().any(|i| g_atk.prop_str(i, AS_CMD) == Some("Run")));
        assert!(g_atk.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_atk.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_atk_files: Vec<&str> = super::super::floormaster_mini::files(&g_atk);
        assert!(g_atk_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_atk_files.contains(&file(REPELLED_MOD)));
        let g_smd: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_SMALL_DMG_MOD).unwrap().data).unwrap();
        assert!(audit(&g_smd).is_empty());
        assert!(g_smd.find_els(stem(REPELLED_MOD)).is_empty());
        assert!(!g_smd.find_els(stem(GREEN_BIG_REPELLED_MOD)).is_empty());
        let g_smd_files: Vec<&str> = super::super::floormaster_mini::files(&g_smd);
        assert!(g_smd_files.contains(&file(GREEN_BIG_REPELLED_MOD)));
        assert!(!g_smd_files.contains(&file(REPELLED_MOD)));
        let g_rep: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_REPELLED_MOD).unwrap().data).unwrap();
        assert!(audit(&g_rep).is_empty());
        assert!(!g_rep.find_els(ONE_SHOT_AS).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape")));
        assert!(!g_rep.find_els(AS_PLAY).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Escape_Ed")));
        assert!(!g_rep.find_els(AS_PLAY).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Miss_St")));
        assert!(!g_rep.find_els(ONE_SHOT_AS).into_iter().any(|i| g_rep.prop_str(i, AS_CMD) == Some("Miss_Lp")));
        for i in g_act.find_els(stem(GREEN_BIG_BASIC_ATTACK_MOD)) {
            assert_eq!(g_act.prop_f32(i, "ChanceTime"), Some(CHANCE_TIME));
        }
        let g_com: By = By::parse(&g_es.iter().find(|e| e.name == common_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(g_com.root.get("ReturnToHomeTooFarDistance"), Some(&Nd::F32(TOO_FAR_DIST)));
        let g_cct: By = By::parse(&g_es.iter().find(|e| e.name == cct_file(GREEN_BIG)).unwrap().data).unwrap();
        assert_eq!(
            g_cct.root.get("UpdateComponentParam").and_then(|n| n.get("Rotate")).and_then(|n| n.get("DefaultRotateType")),
            Some(&Nd::Str("AlignForwarDirGivenY".to_string()))
        );
        let g_fly: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == GREEN_BIG_FLY_MOD).unwrap().data).unwrap();
        assert!(audit(&g_fly).is_empty());
        assert!(!g_fly.find_els(AS_PLAY).into_iter().any(|i| g_fly.prop_str(i, AS_CMD) == Some("AppearOneTime")));
        assert!(!g_fly.find_els(AS_QUERY).into_iter().any(|i| g_fly.in_str(i, AS_CMD) == Some("Attack")));
        assert!(g_fly.find_els(AS_QUERY).into_iter().any(|i| g_fly.in_str(i, AS_CMD) == Some("Run")));
        let g_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(GREEN_BIG_BASE)).unwrap()).unwrap();
        for b in &g_base {
            let got: &Entry = g_es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "vanilla shared path mutated: {}", b.name);
        }
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        assert!(m.sizes.iter().any(|(k, _)| k == &wander_asc_file(GREEN_BIG)));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_BASIC_ATTACK_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_FLY_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_REPELLED_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_SMALL_DMG_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_LAND_AINB));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_ACTION_AINB));
        let g_sched: By = By::parse(&g_es.iter().find(|e| e.name == sched_file(GREEN_BIG)).unwrap().data).unwrap();
        let g_wander: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(WANDER_VERB)),
            _ => None,
        });
        let g_home: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(RETURN_HOME_VERB)),
            _ => None,
        });
        let g_patrol: Option<&Nd> = g_sched.root.get("BrainVerbs").and_then(|n| match n {
            Nd::Arr(v) => v.iter().find(|b| verb_id(b) == Some(PATROL_VERB)),
            _ => None,
        });
        let w_work: String = pk::work(&wander_asc_file(GREEN_BIG));
        let rh_work: String = "Work/Game/BSA/ActionSeqContainer/EnemyBase_ReturnToHomePosition.game__bsa__ActionSeqContainer.gyml".to_string();
        assert_eq!(g_wander.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(w_work.clone())));
        assert_eq!(g_patrol.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(w_work)));
        assert_eq!(g_home.and_then(|n| n.get("ActionSeqContainer")), Some(&Nd::Str(rh_work)));
        assert!(WHITE_WANDER_FILES.iter().all(|p| g_es.iter().any(|e| e.name == *p)));
        let ww_ain: Ainb = Ainb::parse(&g_es.iter().find(|e| e.name == WHITE_WANDER_AIN).unwrap().data).unwrap();
        assert!(audit(&ww_ain).is_empty());
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_HOP_MOVE_MOD));
        assert!(m.sizes.iter().any(|(k, _)| k == GREEN_BIG_HOVER_WAIT_MOD));
        assert_eq!(g_bub.root.get("FloatingMoveTargetPosChaseSpeed"), Some(&Nd::F32(FLOATING_CHASE_SPEED)));
        for i in g_fly.find_els(AS_PLAY) {
            if g_fly.prop_str(i, AS_CMD) == Some("Walk") {
                assert_eq!(g_fly.prop_bool(i, "BusyUntilFinished"), Some(false));
            }
        }
        for i in g_act.find_els(STOP_PLAY_AS) {
            if g_act.prop_str(i, AS_CMD) == Some("Walk") {
                assert_eq!(g_act.prop_bool(i, "BusyUntilFinish"), Some(false));
            }
        }

        let b_out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(BLUE)).unwrap();
        let b_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&b_out.z).unwrap()).unwrap();
        let b_perc: By = By::parse(&b_es.iter().find(|e| e.name == pk::perception_file(BLUE)).unwrap().data).unwrap();
        assert_eq!(b_perc.root.get("DefaultFilter"), Some(&Nd::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(b_perc.root.get("SightParam").and_then(|n| n.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(VERT_CLOSE_MIN)));
        assert_eq!(b_perc.root.get("CustomSightParam").and_then(|n| n.get("Sub")).and_then(|n| n.get("DiscoverAngle")), Some(&Nd::F32(FULL_ANGLE)));
        assert_eq!(b_perc.root.get("IntuitionParam").and_then(|n| n.get("Range")), Some(&Nd::F32(INTUITION_RANGE)));
        let b_bub: By = By::parse(&b_es.iter().find(|e| e.name == bubble_file(BLUE)).unwrap().data).unwrap();
        assert_eq!(b_bub.root.get("FloatHeight"), Some(&Nd::F32(FLOAT_HEIGHT)));
        assert_eq!(b_bub.root.get("WanderApproachDistance"), Some(&Nd::F32(APPROACH_DIST)));

        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
