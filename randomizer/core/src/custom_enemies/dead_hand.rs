use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_DeadHand";
pub const HAND_BASE: &str = "Enemy_DeadHand_Hand";
pub const CLASS: &str = "Enemy_C_DeadHandSolo";
pub const MOB_CLASS: &str = "Enemy_C_DeadHandMob";
pub const HAND_CLASS: &str = "Enemy_C_DeadHandHand";
pub const MOB_HAND_CLASS: &str = "Enemy_C_DeadHandMobHand";
pub const PAIRS: [(&str, &str); 4] = [(BASE, CLASS), (BASE, MOB_CLASS), (HAND_BASE, HAND_CLASS), (HAND_BASE, MOB_HAND_CLASS)];
const CARD_DONORS: [&str; 3] = ["Enemy_Guay", "Enemy_Wolfos", "Enemy_Moblin_Club"];
const AS_SOURCES: [&str; 2] = ["AS/Enemy_DeadHand.root.asb.zs", "AS/Enemy_DeadHand_Hand.root.asb.zs"];
const SHELL_DEATH_PROC: &str = "System/CombinationDataTableData/ShellBlade_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";

pub fn sources() -> Vec<String> {
    [BASE, HAND_BASE]
        .into_iter()
        .chain(CARD_DONORS)
        .map(pk::pack_of)
        .chain(AS_SOURCES.into_iter().map(str::to_string))
        .chain(std::iter::once(SHELL_DEATH_PROC.to_string()))
        .collect()
}
const SOLO_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_DeadHandSolo.json");
const MOB_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_DeadHandMob.json");
const HAND_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_DeadHandHand.json");
const MOB_HAND_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_DeadHandMobHand.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS, MOB_CLASS, HAND_CLASS, MOB_HAND_CLASS])
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        CLASS => SOLO_RECIPE,
        MOB_CLASS => MOB_RECIPE,
        HAND_CLASS => HAND_RECIPE,
        MOB_HAND_CLASS => MOB_HAND_RECIPE,
        _ => return Err(E::Msg(format!("dead hand copy: {class} is not one of the clones"))),
    };
    parse(raw).map_err(|e| E::Msg(format!("dead hand recipe for {class}: {e}")))
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    if classes.is_empty() {
        return Ok(Made::default());
    }
    let parsed: Vec<Recipe> = classes
        .iter()
        .map(|c| {
            let r: Recipe = recipe_for(c)?;
            layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))
        })
        .collect::<Res<Vec<Recipe>>>()?;
    let refs: Vec<&Recipe> = parsed.iter().collect();
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_many_layers(rf, have, rst, &refs, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    stage_with(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "dead hand copy: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;

    use crate::byml::{Byml, Node};
    use crate::enemy_rando::data as ed;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    fn game() -> Option<Romfs> {
        let p: PB = PB::from(std::env::var("OOTRR_ROMFS").ok()?);
        p.is_dir().then(|| Romfs::open(&p).unwrap())
    }

    #[test]
    fn feat_dead_hand_variants_parse_and_map_to_bases() {
        assert_eq!(base_of(CLASS), Some(BASE));
        assert_eq!(base_of(MOB_CLASS), Some(BASE));
        assert_eq!(base_of(HAND_CLASS), Some(HAND_BASE));
        assert_eq!(base_of(MOB_HAND_CLASS), Some(HAND_BASE));
        assert_eq!(base_of(BASE), None);
        assert_eq!(base_of("Enemy_C_DeadHand"), None);
        for c in [CLASS, MOB_CLASS, HAND_CLASS, MOB_HAND_CLASS] {
            let r: Recipe = recipe_for(c).unwrap();
            assert_eq!(r.enemy, c);
            assert_eq!(Some(r.base.as_str()), base_of(c));
        }
    }

    #[test]
    fn feat_dead_hand_variants_are_registered_with_expected_joint_counts_and_companions() {
        let d: &ed::Data = ed::data().unwrap();
        let solo: &ed::Kind = d.kind(CLASS).expect("Enemy_C_DeadHandSolo in enemy_kinds.json");
        assert!(solo.can_be_randomly_placed && solo.can_be_hand_placed);
        assert_eq!((solo.base.as_deref(), solo.joint_count, solo.spawns_alone), (Some(BASE), 45, Some(true)));
        assert!(solo.companions.is_empty());
        let mob: &ed::Kind = d.kind(MOB_CLASS).expect("Enemy_C_DeadHandMob in enemy_kinds.json");
        assert!(mob.can_be_randomly_placed && mob.can_be_hand_placed);
        assert_eq!((mob.base.as_deref(), mob.joint_count, mob.spawns_alone), (Some(BASE), 117, Some(false)));
        assert_eq!(mob.companions, vec![MOB_HAND_CLASS.to_string()]);
        let hand: &ed::Kind = d.kind(HAND_CLASS).expect("Enemy_C_DeadHandHand in enemy_kinds.json");
        assert!(hand.can_be_randomly_placed && hand.can_be_hand_placed);
        assert_eq!((hand.base.as_deref(), hand.joint_count, hand.spawns_alone), (Some(HAND_BASE), 18, Some(true)));
        assert!(hand.companions.is_empty());
        let mob_hand: &ed::Kind = d.kind(MOB_HAND_CLASS).expect("Enemy_C_DeadHandMobHand in enemy_kinds.json");
        assert!(!mob_hand.can_be_randomly_placed && !mob_hand.can_be_hand_placed);
        assert_eq!((mob_hand.base.as_deref(), mob_hand.joint_count), (Some(HAND_BASE), 18));
        let van: &ed::Kind = d.kind(BASE).expect("Enemy_DeadHand in enemy_kinds.json");
        assert!(!van.can_be_randomly_placed && !van.can_be_hand_placed);
    }

    #[test]
    fn feat_dead_hand_all_four_variants_stage_cleanly_from_romfs() {
        let Some(mut rf) = game() else {
            return;
        };
        assert!(rf.read(SHELL_DEATH_PROC).is_ok(), "missing {SHELL_DEATH_PROC}");
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none: fn(&str) -> Option<Vec<u8>> = |_| None;
        let m: Made = stage(&mut rf, &none, &rst, &[CLASS, MOB_CLASS, HAND_CLASS, MOB_HAND_CLASS]).unwrap();
        for c in [CLASS, MOB_CLASS, HAND_CLASS, MOB_HAND_CLASS] {
            let pack_path: String = pk::pack_of(c);
            let out: &Out = m.outs.iter().find(|o| o.path == pack_path).unwrap_or_else(|| panic!("missing pack {pack_path}"));
            let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            let es: Vec<Entry> = sarc::parse(&raw).unwrap();
            assert!(es.iter().any(|e| e.name == pk::actor_file(c)));
            if c == CLASS {
                let lp: &Entry = es.iter().find(|e| e.name.contains("LifeParameters/Enemy_C_DeadHandSolo")).expect("cloned solo LifeParameters");
                let by: Byml = Byml::parse(&lp.data).unwrap();
                assert_eq!(by.root.get("MaxLife"), Some(&Node::I32(14)));
            }
            if c == MOB_CLASS {
                let ec: &Entry = es.iter().find(|e| e.name.contains("EnemyCommonParam/Enemy_C_DeadHandMob")).expect("cloned mob EnemyCommonParam");
                let by: Byml = Byml::parse(&ec.data).unwrap();
                assert_eq!(by.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
                let lb: &Entry = es.iter().find(|e| e.name == "AI/DeadHandC_DeadHandMob.brain.landbattle.module.ainb").expect("cloned mob landbattle ainb");
                let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&lb.data).unwrap();
                assert!((0..a.els.len()).any(|i| crate::fight::recipe::class_of(&a, i) == "QueryEnemyGetHomeOrNestPositionAndRotation"));
                assert!((0..a.els.len()).any(|i| crate::fight::recipe::class_of(&a, i) == "SelectorRangeAntiChattering"));
            }
            if c == HAND_CLASS || c == MOB_HAND_CLASS {
                let ap: &Entry = es.iter().find(|e| e.name.contains("C_DeadHand") && e.name.ends_with(".action.appear.module.ainb")).expect("cloned hand appear ainb");
                let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&ap.data).unwrap();
                assert!(crate::ainb::audit(&a).is_empty());
            }
            if c == HAND_CLASS {
                let bb: &Entry = es.iter().find(|e| e.name.contains("BlackboardParamTable/Enemy_C_DeadHandHand")).expect("cloned hand BlackboardParamTable");
                let by: Byml = Byml::parse(&bb.data).unwrap();
                let arr: &[Node] = by.root.get("BlackboardParamBoolArray").and_then(Node::as_arr).unwrap();
                let cancel: &Node = arr.iter().find(|x| x.get("BBKey").and_then(Node::as_str) == Some("DeadHandHand_IsCancelSleepByDeadHand")).unwrap();
                assert_eq!(cancel.get("InitVal"), Some(&Node::Bool(true)));
                let delay: &Node = arr.iter().find(|x| x.get("BBKey").and_then(Node::as_str) == Some("DeadHandHand_IsEnableAppearDelay")).unwrap();
                assert_eq!(delay.get("InitVal"), Some(&Node::Bool(false)));
            }
        }
    }
}
