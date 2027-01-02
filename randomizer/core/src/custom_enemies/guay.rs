use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const FLOCK_BASE: &str = "Enemy_Guay_Flock";
pub const FLOCK_CLASS: &str = "Enemy_C_GuayFlock";
pub const BOSS_BASE: &str = "Enemy_Guay_Boss";
pub const BOSS_CLASS: &str = "Enemy_C_GuayBoss";
pub const PAIRS: [(&str, &str); 2] = [(FLOCK_BASE, FLOCK_CLASS), (BOSS_BASE, BOSS_CLASS)];
const FLOCK_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_GuayFlock.json");
const BOSS_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_GuayBoss.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[FLOCK_CLASS, BOSS_CLASS])
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        FLOCK_CLASS => FLOCK_RECIPE,
        BOSS_CLASS => BOSS_RECIPE,
        _ => return Err(E::Msg(format!("guay copy: {class} is not one of the clones"))),
    };
    parse(raw).map_err(|e| E::Msg(format!("guay recipe for {class}: {e}")))
}

pub fn stage_with(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    if classes.is_empty() {
        return Ok(Made::default());
    }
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
    pk::write_staged_records(rf, pack, rst, "guay copy: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml as By, Node as Nd};
    use crate::custom_enemies::pack::verb_id;
    use crate::difficulty::size_shapes::unwork;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    const ATTACK_AIN: &str = "Work/AI/Root/Enemy/Enemy_Guay_TurnMoveAndAttack.actionseq.root.ain";
    const WANDER_AIN: &str = "Work/AI/Root/Enemy/Enemy_Guay_Wander.actionseq.root.ain";
    const NONE_COND: &str = "Work/BSA/ConditionContainer/None.game__bsa__ConditionContainer.gyml";
    const WANDER_VERB: i64 = 696_969_026;
    const BATTLE_VERB: i64 = 860_217_336;
    const SET_BRAIN_PLUG: &str = "OneShotBSASetBrainVerbByPlug";
    const DISAPPEAR_BRAIN: i32 = 39;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    #[test]
    fn guay_flock_and_boss_copies_enable_sight_and_unconditional_combat_and_wander() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[FLOCK_CLASS, BOSS_CLASS]).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        for (base_kind, class) in PAIRS {
            let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(class)).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            let es: Vec<Entry> = sarc::parse(&raw).unwrap();
            let orig: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(base_kind)).unwrap()).unwrap();
            for b in &orig {
                let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
                assert_eq!(got.data, b.data, "{class} mutated vanilla path {}", b.name);
            }
            let actor_by: By = By::parse(&es.iter().find(|e| e.name == pk::actor_file(class)).unwrap().data).unwrap();
            let comps: &Nd = actor_by.root.get("Components").unwrap();
            let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let bsa_path: &str = comps.get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let gpt_path: &str = comps.get("GameParameterTableRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();

            let py: By = By::parse(&es.iter().find(|e| e.name == perc_path).unwrap().data).unwrap();
            assert_eq!(py.root.get("UseSight"), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get("UseIntuition"), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get("SightParam").and_then(|s| s.get("IsCastRayForSightOcclusion")), Some(&Nd::Bool(false)));
            assert_eq!(py.root.get("SightParam").and_then(|s| s.get("TrackOffset")).and_then(|t| t.get("Y")), Some(&Nd::F32(1.0)));

            let bsa_by: By = By::parse(&es.iter().find(|x| x.name == bsa_path).unwrap().data).unwrap();
            let sched_path: String = unwork(bsa_by.root.get("SchedulerParamPath").and_then(Nd::as_str).unwrap()).unwrap();
            let brain_root_path: String = ain_to_path(bsa_by.root.get("BrainAinPath").and_then(Nd::as_str).unwrap());
            let util_path: String = ain_to_path(bsa_by.root.get("UtilityAinPath").and_then(Nd::as_str).unwrap());

            let sched_by: By = By::parse(&es.iter().find(|e| e.name == sched_path).unwrap().data).unwrap();
            let Nd::Arr(verbs) = sched_by.root.get("BrainVerbs").unwrap() else {
                panic!("{class} SchedulerParam");
            };
            for (vid, want_ain) in [(BATTLE_VERB, ATTACK_AIN), (WANDER_VERB, WANDER_AIN)] {
                let asc_path: String = unwork(verbs.iter().find(|v| verb_id(v) == Some(vid)).and_then(|v| v.get("ActionSeqContainer")).and_then(Nd::as_str).unwrap()).unwrap();
                let cy: By = By::parse(&es.iter().find(|e| e.name == asc_path).unwrap().data).unwrap();
                let Nd::Arr(arr) = cy.root.get("ActionSeqs").unwrap() else {
                    panic!("{class} {asc_path}");
                };
                assert_eq!(arr.len(), 1);
                assert_eq!(arr[0].get("AinPath"), Some(&Nd::Str(want_ain.to_string())));
                assert_eq!(arr[0].get("ConditionsRef"), Some(&Nd::Str(NONE_COND.to_string())));
            }

            let br_a: Ainb = Ainb::parse(&es.iter().find(|x| x.name == brain_root_path).unwrap().data).unwrap();
            assert!(audit(&br_a).is_empty(), "{class} brain root");
            let br_files: Vec<&str> = super::super::floormaster_mini::files(&br_a);
            let lb_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.landbattle.module.ainb")).unwrap();
            let wd_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.wander.module.ainb")).unwrap();
            let rt_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.returntohomeposition.module.ainb")).unwrap();
            for bm in [lb_file, wd_file, rt_file] {
                let full: String = format!("AI/{bm}");
                let e: &Entry = es.iter().find(|x| x.name == full).unwrap();
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&a).is_empty(), "{class} {full}");
                for i in a.find_els(SET_BRAIN_PLUG) {
                    assert_ne!(a.in_s32(i, "BrainVerb"), Some(DISAPPEAR_BRAIN), "{class} {full} node {i}");
                }
            }
            let lb_a: Ainb = Ainb::parse(&es.iter().find(|x| x.name == format!("AI/{lb_file}")).unwrap().data).unwrap();
            let room_el: usize = lb_a.find_els("EnemyCommon.SelectorCheckDungeonRoom.module")[0];
            let stack_el: usize = lb_a.find_els("SelectorStackNode")[0];
            assert!(!lb_a.params[stack_el].group(2).iter().any(|pl| pl.a as usize == room_el));

            let util_a: Ainb = Ainb::parse(&es.iter().find(|x| x.name == util_path).unwrap().data).unwrap();
            assert!(audit(&util_a).is_empty(), "{class} util");
            let anch_el: usize = util_a.find_els("ExecuteSetHomePosFromRoomAnchor")[0];
            assert!(!(0..util_a.els.len()).filter(|&i| util_a.el_type(i) == 3).any(|i| util_a.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anch_el))));
            let td_el: i16 = util_a.find_els("QueryTimeDivision")[0] as i16;
            assert!(!(0..util_a.els.len()).any(|i| util_a.find_in(i, 1, "Input").and_then(|g| util_a.input(1, g)).is_some_and(|inp| inp.src == td_el)));

            let gpt_by: By = By::parse(&es.iter().find(|x| x.name == gpt_path).unwrap().data).unwrap();
            let gp_path: &str = gpt_by.root.get("Components").and_then(|c| c.get("Guay")).and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let gc_path: &str = gpt_by.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let gp_by: By = By::parse(&es.iter().find(|x| x.name == gp_path).unwrap().data).unwrap();
            assert!(matches!(gp_by.root.get("CreateStartTime"), Some(Nd::I32(0) | Nd::U32(0))));
            assert!(matches!(gp_by.root.get("CreateEndTime"), Some(Nd::I32(24) | Nd::U32(24))));
            assert_eq!(gp_by.root.get("MinOffsetY"), Some(&Nd::F32(0.5)));
            assert_eq!(gp_by.root.get("MaxOffsetY"), Some(&Nd::F32(3.0)));
            let gc_by: By = By::parse(&es.iter().find(|x| x.name == gc_path).unwrap().data).unwrap();
            assert_eq!(gc_by.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
            assert_eq!(gc_by.root.get("IsReturnToHomePosition"), Some(&Nd::Bool(false)));
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
