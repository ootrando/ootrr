use super::gerudo;
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::respawn;
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BASE: &str = "Enemy_SkullKid";
pub const CLASS: &str = "Enemy_C_SkullKid";
pub const KIND: &str = CLASS;
pub const DEATH: &str = "Component/DeathParam/Enemy_SkullKid.game__component__DeathParam.bgyml";
pub const DEATH_NEW: &str = "Component/DeathParam/Enemy_C_SkullKid.game__component__DeathParam.bgyml";
pub const DEATH_PROC: &str = "System/CombinationDataTableData/SkullKid_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const DEATH_PROC_NEW: &str = "System/CombinationDataTableData/Enemy_C_SkullKid_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
const IGNORE_DEATH: &str = "IsIgnoreThisDeathReason";
const ENABLE_DEATHS: [&str; 4] = ["FallIntoAbyss___Data", "Exploded___Data", "Burned___Data", "Crushed___Data"];
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_SkullKid.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

fn patch_death_proc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let cells: &mut Nd = y.root.get_mut(respawn::CELLS).ok_or(E::Format("skull kid fix: DeathReasonProcedures lacks CellList"))?;
    for k in ENABLE_DEATHS {
        let c: &mut Nd = cells.get_mut(k).ok_or_else(|| E::Msg(format!("skull kid fix: DeathReasonProcedures lacks {k}")))?;
        if c.get(IGNORE_DEATH) != Some(&Nd::Bool(true)) {
            return Err(E::Msg(format!("skull kid fix: DeathReasonProcedures {k} {IGNORE_DEATH} is not true")));
        }
        c.set(IGNORE_DEATH, Nd::Bool(false));
    }
    y.write()
}

pub fn stage_with(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("skull kid recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (mut m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    if let Some(out_pack) = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)) {
        let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
        let es: Vec<Entry> = sarc::parse(&raw)?;
        if let Some(de) = es.iter().find(|e| e.name == DEATH_NEW) {
            let floor: u32 = rst.get(DEATH).map_or(0, |n| n.saturating_add(rsizetable::align(de.data.len() as u64) as u32));
            if let Some(slot) = m.sizes.iter_mut().find(|(p, _)| p == DEATH_NEW) {
                slot.1 = slot.1.max(floor);
            }
        }
    }
    let peer: Vec<u8> = rf.read(DEATH_PROC)?;
    let dsrc: Vec<u8> = match have(DEATH_PROC) {
        Some(b) => b,
        None => peer.clone(),
    };
    let dt: Vec<u8> = patch_death_proc(&dsrc)?;
    m.sizes.push((DEATH_PROC_NEW.to_string(), gerudo::table_size(rst, DEATH_PROC, &peer, &dt)?));
    m.outs.push(Out { path: DEATH_PROC_NEW.to_string(), old: 0, new: dt.len(), z: dt });
    Ok(m)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "skull kid copy: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::difficulty::size_shapes::unwork;
    use std::path::PathBuf as PB;

    const WAIT_ACTION: u32 = 3229853217;
    const DISAPPEAR_BRAIN: i32 = 39;
    const BATTLE_BRAIN: i32 = 12;
    const VERB_SETTER: &str = "OneShotBSABrainVerbSetter";
    const TARGET_SEARCH: &str = "EnemyCommon.TargetSearchAndSet.module";
    const SET_BOOL: &str = "ExecuteBlackboardSetBool";
    const ACT_DODGE_KEY: &str = "SkullKid_IsActDodge";
    const BOOL_SEL: u16 = 7;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    fn reaches_el(a: &Ainb, from: usize, target: usize, seen: &mut Vec<usize>) -> bool {
        if from == target {
            return true;
        }
        if seen.contains(&from) {
            return false;
        }
        seen.push(from);
        let kids: Vec<usize> = a.params.get(from).map(|p| p.group(2).iter().map(|pl| pl.a as usize).collect()).unwrap_or_default();
        kids.into_iter().any(|k| reaches_el(a, k, target, seen))
    }

    #[test]
    fn skull_kid_copy_disables_all_disappear_triggers_and_passes_audit() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m1: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let m2: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        let p1: &Out = m1.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let p2: &Out = m2.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        assert_eq!(p1.z, p2.z);
        assert!(m1.grown.is_empty(), "unexpected grown vanilla files: {:?}", m1.grown);

        let raw: Vec<u8> = rf.zs.decompress(&p1.z).unwrap();
        let made: Vec<Entry> = sarc::parse(&raw).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &vanilla {
            let got: &Entry = made.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }

        let act: By = By::parse(&made.iter().find(|e| e.name == pk::actor_file(CLASS)).unwrap().data).unwrap();
        let comps: &Nd = act.root.get("Components").unwrap();
        let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let bsa_path: &str = comps.get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let death_path: &str = comps.get("DeathRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let gpt_path: &str = comps.get("GameParameterTableRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let bb_info_path: &str = comps.get("BlackboardRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();

        let bb_info: By = By::parse(&made.iter().find(|e| e.name == bb_info_path).unwrap().data).unwrap();
        let Nd::Arr(tables) = bb_info.root.get("BlackboardParamTables").unwrap() else {
            panic!("missing BlackboardParamTables");
        };
        let bb_tbl_path: String = tables.iter().filter_map(Nd::as_str).filter_map(unwork).find(|p| p.contains(CLASS)).unwrap();
        let bb: By = By::parse(&made.iter().find(|e| e.name == bb_tbl_path).unwrap().data).unwrap();
        let Nd::Arr(items) = bb.root.get("BlackboardParamBoolArray").unwrap() else {
            panic!("missing bool array");
        };
        let row: &Nd = items.iter().find(|i| i.get("BBKey") == Some(&Nd::Str("SkullKid_IsForceNotDisappear".to_string()))).unwrap();
        assert_eq!(row.get("InitVal"), Some(&Nd::Bool(true)));

        let bsa: By = By::parse(&made.iter().find(|e| e.name == bsa_path).unwrap().data).unwrap();
        let action_root_path: String = ain_to_path(bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str).unwrap());
        let brain_root_path: String = ain_to_path(bsa.root.get("BrainAinPath").and_then(Nd::as_str).unwrap());
        let util_root_path: String = ain_to_path(bsa.root.get("UtilityAinPath").and_then(Nd::as_str).unwrap());
        let sched_path: String = unwork(bsa.root.get("SchedulerParamPath").and_then(Nd::as_str).unwrap()).unwrap();

        let sched: By = By::parse(&made.iter().find(|e| e.name == sched_path).unwrap().data).unwrap();
        let Nd::Arr(verbs) = sched.root.get("BrainVerbs").unwrap() else {
            panic!("missing BrainVerbs");
        };
        let bu_path: String = verbs
            .iter()
            .filter_map(|v| v.get("ActionSeqContainer").and_then(Nd::as_str))
            .filter_map(unwork)
            .find(|p| p.contains("BreakingUp"))
            .unwrap();
        let bu: By = By::parse(&made.iter().find(|e| e.name == bu_path).unwrap().data).unwrap();
        let Nd::Arr(seqs) = bu.root.get("ActionSeqs").unwrap() else {
            panic!("missing ActionSeqs");
        };
        assert_eq!(seqs[0].get("ActionVerb"), Some(&Nd::U32(WAIT_ACTION)));

        let dp: By = By::parse(&made.iter().find(|e| e.name == death_path).unwrap().data).unwrap();
        assert_eq!(dp.root.get("DeathProcedures").and_then(Nd::as_str), Some(pk::work(DEATH_PROC_NEW).as_str()));
        let dpo: &Out = m1.outs.iter().find(|o| o.path == DEATH_PROC_NEW).unwrap();
        let dt: By = By::parse(&dpo.z).unwrap();
        let dcells: &Nd = dt.root.get(respawn::CELLS).unwrap();
        for k in ENABLE_DEATHS {
            assert_eq!(dcells.get(k).and_then(|c| c.get(IGNORE_DEATH)), Some(&Nd::Bool(false)), "{k}");
        }

        let gpt: By = By::parse(&made.iter().find(|e| e.name == gpt_path).unwrap().data).unwrap();
        let common_path: &str = gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let common: By = By::parse(&made.iter().find(|e| e.name == common_path).unwrap().data).unwrap();
        assert_eq!(common.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
        assert_eq!(common.root.get("IsReturnToHomePosition"), Some(&Nd::Bool(false)));

        let perc: By = By::parse(&made.iter().find(|e| e.name == perc_path).unwrap().data).unwrap();
        assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Nd::Bool(false)));
        assert_eq!(perc.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        let sight: &Nd = perc.root.get("SightParam").unwrap();
        assert_eq!(sight.get("DiscoverHorizontalRange"), Some(&Nd::F32(24.0)));
        assert_eq!(sight.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(-30.0)));
        assert_eq!(sight.get("DiscoverVerticalCloseRangeMin"), Some(&Nd::F32(-30.0)));
        let ret_sight: &Nd = perc.root.get("CustomSightParam").and_then(|c| c.get("ReturnFromDamage")).unwrap();
        assert_eq!(ret_sight.get("DiscoverHorizontalRange"), Some(&Nd::F32(24.0)));
        assert_eq!(ret_sight.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(-30.0)));
        assert_eq!(ret_sight.get("DiscoverVerticalCloseRangeMin"), Some(&Nd::F32(-30.0)));

        let br: Ainb = Ainb::parse(&made.iter().find(|e| e.name == brain_root_path).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        let br_files: Vec<&str> = super::super::floormaster_mini::files(&br);
        let battle_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.landbattle.module.ainb")).unwrap();
        let dmg_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.returnfromdamage.module.ainb")).unwrap();
        let wait_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.wait.module.ainb")).unwrap();
        let battle_stem: &str = battle_file.strip_suffix(".ainb").unwrap();
        let bm: usize = br.find_els(battle_stem)[0];
        assert_eq!(br.prop_s32(bm, "LostSightOfEnemyBrainVerb"), Some(BATTLE_BRAIN));
        assert_eq!(br.prop_s32(bm, "TerritoryOutSideSetBrainVerb"), Some(BATTLE_BRAIN));

        let bw: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{wait_file}")).unwrap().data).unwrap();
        let bw_ts: usize = bw.find_els(TARGET_SEARCH)[0];
        assert_eq!(bw.in_s32(bw_ts, "SenseType"), Some(0));

        let ar: Ainb = Ainb::parse(&made.iter().find(|e| e.name == action_root_path).unwrap().data).unwrap();
        assert!(audit(&ar).is_empty(), "{:?}", audit(&ar));
        let ar_files: Vec<&str> = super::super::floormaster_mini::files(&ar);
        let hit_file: &str = ar_files.iter().copied().find(|f| f.ends_with(".action.interruptsmallhit.module.ainb")).unwrap();
        let ah: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{hit_file}")).unwrap().data).unwrap();
        let dodge_el: usize = ah.find_els(SET_BOOL).into_iter().find(|&i| ah.prop_str(i, "BlackboardKey") == Some(ACT_DODGE_KEY)).unwrap();
        let dodge_g: usize = ah.find_in(dodge_el, 1, "Bool").unwrap();
        assert_eq!(ah.input(1, dodge_g).map(|x| x.val[0]), Some(0));
        let sel_el: usize = (0..ah.els.len())
            .find(|&i| ah.el_type(i) == BOOL_SEL && ah.params[i].group(2).iter().any(|pl| ah.s(pl.b) == "True" && reaches_el(&ah, pl.a as usize, dodge_el, &mut Vec::new())))
            .unwrap();
        let sel_g: usize = ah.find_in(sel_el, 1, "Input").unwrap();
        assert_eq!(ah.input(1, sel_g).map(|x| (x.src, x.val[0])), Some((-1, 0)));

        for f in [battle_file, dmg_file] {
            let a: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{f}")).unwrap().data).unwrap();
            for i in a.find_els(VERB_SETTER) {
                assert_ne!(a.prop_s32(i, "BrainVerb"), Some(DISAPPEAR_BRAIN), "{f} node {i}");
            }
        }
        let ut: Ainb = Ainb::parse(&made.iter().find(|e| e.name == util_root_path).unwrap().data).unwrap();
        let anch_el: usize = ut.find_els("ExecuteSetHomePosFromRoomAnchor")[0];
        assert!(!(0..ut.els.len()).filter(|&i| ut.el_type(i) == 3).any(|i| ut.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anch_el))));

        for e in made.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{CLASS} {}: {:?}", e.name, audit(&a));
        }

        assert!(m1.sizes.iter().any(|(k, _)| k == DEATH_PROC_NEW));
        assert!(pk::sized(&mut rf, &mut rst, &m1).unwrap() >= m1.sizes.len());
        for (p, sz) in &m1.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
