use crate::custom_enemies::pack::{self as pk, Made};
pub use crate::custom_enemies::pack::{actor_file, pack_of, placed_of};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const SMALL: &str = "Enemy_Stalchild";
pub const BIG: &str = "Enemy_Stalchild_Big";
pub const SMALL_CLONE: &str = "Enemy_C_Stalchild";
pub const BIG_CLONE: &str = "Enemy_C_StalchildBig";
pub const PAIRS: [(&str, &str); 2] = [(SMALL, SMALL_CLONE), (BIG, BIG_CLONE)];
const SMALL_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Stalchild.json");
const BIG_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_StalchildBig.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    placed_of(rf, outs, &PAIRS.map(|p| p.1))
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        SMALL_CLONE => SMALL_RECIPE,
        BIG_CLONE => BIG_RECIPE,
        _ => return Err(E::Msg(format!("stalchild: {class} is not one of the clones"))),
    };
    parse(raw).map_err(|e| E::Msg(format!("stalchild recipe for {class}: {e}")))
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

pub fn write(rf: &mut Rf, pk_out: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk_out, rst, "stalchild: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml as By, Node as Nd};
    use crate::custom_enemies::pack::verb_id;
    use crate::difficulty::size_shapes::unwork;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    const BOOL: usize = 1;
    const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
    const VERB: &str = "ActionVerb";
    const DISAPPEAR_VERB: i32 = 96;
    const WAIT_VERB: i32 = 40;
    const RESULT_POLICY: &str = "ResultPolicy";
    const RESULT_NON_BLOCKING: i32 = 2;
    const BB_SET_BOOL: &str = "ExecuteBlackboardSetBool";
    const FORBID_DIVE_KEY: &str = "IsInForbidStalchildDivingArea";
    const BATTLE_VERB: i64 = 860_217_336;
    const BOOL_SEL: u16 = 7;
    const SEQ: u16 = 2;

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    #[test]
    fn both_stalchild_packs_patch_cleanly_for_daytime_and_no_disappear() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut rf: Rf = Rf::open(std::path::Path::new(&root)).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[SMALL_CLONE, BIG_CLONE]).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        for (base, clone) in PAIRS {
            let out: &Out = m.outs.iter().find(|o| o.path == pack_of(clone)).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            let made: Vec<Entry> = sarc::parse(&raw).unwrap();
            let orig: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(base)).unwrap()).unwrap();
            for b in &orig {
                let got: &Entry = made.iter().find(|e| e.name == b.name).unwrap();
                assert_eq!(got.data, b.data, "{clone} mutated vanilla path {}", b.name);
            }
            let actor_by: By = By::parse(&made.iter().find(|e| e.name == actor_file(clone)).unwrap().data).unwrap();
            let comps: &Nd = actor_by.root.get("Components").unwrap();
            let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let bsa_path: &str = comps.get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let gpt_path: &str = comps.get("GameParameterTableRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();

            let bsa: By = By::parse(&made.iter().find(|e| e.name == bsa_path).unwrap().data).unwrap();
            let util_path: String = ain_to_path(bsa.root.get("UtilityAinPath").and_then(Nd::as_str).unwrap());
            let sched_path: String = unwork(bsa.root.get("SchedulerParamPath").and_then(Nd::as_str).unwrap()).unwrap();

            let sched: By = By::parse(&made.iter().find(|e| e.name == sched_path).unwrap().data).unwrap();
            let Nd::Arr(verbs) = sched.root.get("BrainVerbs").unwrap() else {
                panic!("{clone} SchedulerParam");
            };
            let asc_path: String = unwork(verbs.iter().find(|v| verb_id(v) == Some(BATTLE_VERB)).and_then(|v| v.get("ActionSeqContainer")).and_then(Nd::as_str).unwrap()).unwrap();
            let asc: By = By::parse(&made.iter().find(|e| e.name == asc_path).unwrap().data).unwrap();
            let Nd::Arr(seqs) = asc.root.get("ActionSeqs").unwrap() else {
                panic!("{clone} ActionSeqContainer");
            };
            let land_path: String = seqs
                .iter()
                .filter_map(|s| s.get("AinPath").and_then(Nd::as_str))
                .map(ain_to_path)
                .find(|p| p.contains(clone))
                .unwrap();

            let g: &Entry = made.iter().find(|e| e.name == land_path).unwrap();
            let a: Ainb = Ainb::parse(&g.data).unwrap();
            assert!(audit(&a).is_empty(), "{clone} {land_path}");
            let mut wait_els: Vec<usize> = Vec::new();
            for i in a.find_els(INVOKE) {
                assert_ne!(a.in_s32(i, VERB), Some(DISAPPEAR_VERB), "{clone} {land_path} node {i}");
                if a.in_s32(i, VERB) == Some(WAIT_VERB) {
                    assert_eq!(a.prop_s32(i, RESULT_POLICY), Some(RESULT_NON_BLOCKING), "{clone} {land_path} wait node {i}");
                    wait_els.push(i);
                }
            }
            assert!(!wait_els.is_empty(), "{clone} {land_path} has no wait nodes");
            let mut bb_hits: usize = 0;
            for i in a.find_els(BB_SET_BOOL) {
                if a.prop_str(i, "BlackboardKey") == Some(FORBID_DIVE_KEY) {
                    let g_id: usize = a.find_in(i, BOOL, "Bool").unwrap();
                    assert_eq!(a.input(BOOL, g_id).map(|x| (x.src, x.val[0])), Some((-1, 1)), "{clone} {land_path} bb node {i} not forced true");
                    bb_hits += 1;
                }
            }
            assert!(bb_hits > 0, "{clone} {land_path} missing {FORBID_DIVE_KEY} setter");
            let dive_sel: Option<usize> = (0..a.els.len()).find(|&i| {
                if a.el_type(i) != BOOL_SEL {
                    return false;
                }
                let fl: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "False").map(|pl| pl.a as usize);
                let tr: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "True").map(|pl| pl.a as usize);
                let fl_hits: bool = fl.is_some_and(|x| wait_els.contains(&x));
                let tr_hits: bool = tr.is_some_and(|x| a.el_type(x) == SEQ && a.params[x].group(2).iter().any(|pl| wait_els.contains(&(pl.a as usize))));
                fl_hits && tr_hits
            });
            let sel95: usize = dive_sel.expect("missing dive_sel in patched graph");
            let sel94: usize = (0..a.els.len())
                .find(|&i| a.el_type(i) == BOOL_SEL && a.params[i].group(2).iter().any(|pl| a.s(pl.b) == "False" && pl.a as usize == sel95))
                .unwrap();
            let sel36: usize = a.params[sel94].group(2).iter().find(|pl| a.s(pl.b) == "True").unwrap().a as usize;
            let combat_el: usize = a.params[sel36].group(2).iter().find(|pl| a.s(pl.b) == "False").unwrap().a as usize;
            let forbid_sel: usize = a.params[combat_el].group(2).first().unwrap().a as usize;
            for node_i in [forbid_sel, sel94, sel95] {
                let g_id: usize = a.find_in(node_i, BOOL, "Input").unwrap();
                assert_eq!(a.input(BOOL, g_id).map(|x| (x.src, x.val[0])), Some((-1, 1)), "{clone} {land_path} selector {node_i} not forced true");
            }
            let py: By = By::parse(&made.iter().find(|e| e.name == perc_path).unwrap().data).unwrap();
            assert_eq!(py.root.get("UseSight"), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get("UseIntuition"), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
            assert_eq!(py.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Nd::Bool(false)));
            assert_eq!(py.root.get("IsForceSystemRange"), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Nd::F32(180.0)));
            assert_eq!(py.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Nd::F32(-10.0)));
            assert_eq!(py.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Nd::F32(-20.0)));
            assert_eq!(py.root.get("IntuitionParam").and_then(|s| s.get("Range")), Some(&Nd::F32(8.0)));
            assert_eq!(py.root.get("IntuitionParam").and_then(|s| s.get("TrackRange")), Some(&Nd::F32(12.0)));

            let gpt: By = By::parse(&made.iter().find(|e| e.name == gpt_path).unwrap().data).unwrap();
            let com_path: &str = gpt.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let sp_path: &str = gpt.root.get("Components").and_then(|c| c.get("StalchildParam")).and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
            let com: By = By::parse(&made.iter().find(|e| e.name == com_path).unwrap().data).unwrap();
            assert_eq!(com.root.get("IsEnableOutRoomHomePos"), Some(&Nd::Bool(true)));
            let sp: By = By::parse(&made.iter().find(|e| e.name == sp_path).unwrap().data).unwrap();
            assert!(matches!(sp.root.get("CreateStartTime"), Some(Nd::I32(0) | Nd::U32(0))));
            assert!(matches!(sp.root.get("CreateEndTime"), Some(Nd::I32(24) | Nd::U32(24))));

            let util: Ainb = Ainb::parse(&made.iter().find(|e| e.name == util_path).unwrap().data).unwrap();
            assert!(audit(&util).is_empty(), "{clone} util");
            let anch: usize = util.find_els("ExecuteSetHomePosFromRoomAnchor")[0];
            assert!(!(0..util.els.len()).filter(|&i| util.el_type(i) == 3).any(|i| util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anch))));
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }
}
