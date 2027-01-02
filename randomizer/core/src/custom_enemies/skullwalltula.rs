use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Skullwalltula";
pub const CLASS: &str = "Enemy_C_Skullfloortulla";
pub const KIND: &str = CLASS;
pub const SLOPE_DONOR: &str = "Enemy_Tektite_Red";

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Skullfloortulla.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn sources() -> Vec<String> {
    vec![pk::pack_of(BASE), pk::pack_of(SLOPE_DONOR)]
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("skullwalltula recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "enemy fix skullwalltula: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml as By, Node as Nd};
    use crate::difficulty::size_shapes::unwork;
    use crate::sarc::{self, Entry};

    fn game() -> Option<Romfs> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Romfs::open(&p).ok()
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    #[test]
    fn feat_skullwalltula_floor_mode_stages_audits_and_keeps_vanilla_untouched() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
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
        let slope_path: &str = comps.get("FittingModelToSlopeRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let slope_by: By = By::parse(&made.iter().find(|e| e.name == slope_path).unwrap().data).unwrap();
        assert_eq!(slope_by.root.get("MaxPitchDegree"), Some(&Nd::F32(40.0)));

        let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let perc: By = By::parse(&made.iter().find(|e| e.name == perc_path).unwrap().data).unwrap();
        assert_eq!(perc.root.get("UseSight"), Some(&Nd::Bool(true)));
        assert_eq!(perc.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        assert_eq!(perc.root.get("IsForceSystemRange"), Some(&Nd::Bool(false)));
        assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Nd::Bool(false)));
        let sight: &Nd = perc.root.get("SightParam").unwrap();
        assert_eq!(sight.get("IsCastRayForSightOcclusion"), Some(&Nd::Bool(false)));
        assert_eq!(sight.get("IsAlertEnabled"), Some(&Nd::Bool(false)));
        let intui: &Nd = perc.root.get("IntuitionParam").unwrap();
        assert_eq!(intui.get("Range"), Some(&Nd::F32(10.0)));

        let phys_path: &str = comps.get("PhysicsRef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let phys: By = By::parse(&made.iter().find(|e| e.name == phys_path).unwrap().data).unwrap();
        let ctrl_path: String = unwork(phys.root.get("ControllerSetPath").and_then(Nd::as_str).unwrap()).unwrap();
        let ctrl: By = By::parse(&made.iter().find(|e| e.name == ctrl_path).unwrap().data).unwrap();
        let Nd::Arr(mrbs) = ctrl.root.get("MatterRigidBodyNamePathAry").unwrap() else {
            panic!("missing MatterRigidBodyNamePathAry");
        };
        let mrb_path: String = unwork(mrbs[0].get("FilePath").and_then(Nd::as_str).unwrap()).unwrap();
        let mrb: By = By::parse(&made.iter().find(|e| e.name == mrb_path).unwrap().data).unwrap();
        assert_eq!(mrb.root.get("SubLayerEntity"), Some(&Nd::Str("Enemy".to_string())));
        assert_eq!(mrb.root.get("ContactMassScalePushedCharacter"), Some(&Nd::F32(1.0)));

        let bsa_path: &str = comps.get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let bsa: By = By::parse(&made.iter().find(|e| e.name == bsa_path).unwrap().data).unwrap();
        let brain_path: String = ain_to_path(bsa.root.get("BrainAinPath").and_then(Nd::as_str).unwrap());
        let action_path: String = ain_to_path(bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str).unwrap());

        let brain: Ainb = Ainb::parse(&made.iter().find(|e| e.name == brain_path).unwrap().data).unwrap();
        let free_el: usize = brain.find_els("ExecutePhysicsSetCharacterMoveStateFree")[0];
        let still_wired: bool = (0..brain.els.len())
            .filter(|&i| brain.el_type(i) == 3)
            .any(|i| brain.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == free_el)));
        assert!(!still_wired, "MoveStateFree must be detached from brain Enter Simultaneous");

        let action: Ainb = Ainb::parse(&made.iter().find(|e| e.name == action_path).unwrap().data).unwrap();
        let action_files: Vec<&str> = crate::custom_enemies::floormaster_mini::files(&action);
        let crawl_mod: &str = action_files.iter().copied().find(|f| f.contains("BackHome")).unwrap();
        let crawl: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{crawl_mod}")).unwrap().data).unwrap();
        assert!(!crawl.find_els("QueryShopGetPlayerPos").is_empty());
        let app_el: usize = crawl.find_els("QueryApproachSpeed")[0];
        let speed_g: usize = crawl.find_in(app_el, 2, "DesiredSpeed").unwrap();
        let speed_in: crate::ainb::Input = crawl.input(2, speed_g).unwrap();
        let speed_val: f32 = f32::from_le_bytes(speed_in.val[..4].try_into().unwrap());
        assert_eq!(speed_val, 3.5);
        let scuttle_mod: &str = action_files.iter().copied().find(|f| f.contains("Alert")).unwrap();
        let scuttle: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{scuttle_mod}")).unwrap().data).unwrap();
        assert!(!scuttle.find_els("QueryMathSubVector3f").is_empty());
        assert!(!scuttle.find_els("QueryMathAddVector3f").is_empty());

        let wait_mod: &str = action_files.iter().copied().find(|f| f.contains("Wait")).unwrap();
        assert_eq!(wait_mod, "SkullwalltulaWait.module.ainb");

        let rth_entry: &Entry = made
            .iter()
            .find(|e| e.name.contains("RetrunToHome") && e.name.contains(CLASS) && e.name.ends_with(".ainb"))
            .unwrap();
        let rth: Ainb = Ainb::parse(&rth_entry.data).unwrap();
        let rth_el: usize = rth.find_els("ExecuteBSASetActionVerb")[0];
        assert_eq!(rth.in_s32(rth_el, "ActionVerb"), Some(40));

        let atk_mod: &str = action_files.iter().copied().find(|f| f.contains("BasicAttack")).unwrap();
        let atk_a: Ainb = Ainb::parse(&made.iter().find(|e| e.name == format!("AI/{atk_mod}")).unwrap().data).unwrap();
        let dash_st_el: usize = atk_a.find_els("ExecuteASPlay").into_iter().find(|&i| atk_a.prop_str(i, "ASCommand") == Some("Dash_St")).unwrap();
        let in_sim: bool = (0..atk_a.els.len())
            .filter(|&i| atk_a.el_type(i) == 3)
            .any(|i| atk_a.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == dash_st_el)));
        assert!(!in_sim, "Dash_St must run after facing Link, not in parallel with turn Simultaneous");
        let in_seq: bool = (0..atk_a.els.len())
            .filter(|&i| atk_a.el_type(i) == 2)
            .any(|i| atk_a.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == dash_st_el)));
        assert!(in_seq, "Dash_St must be sequenced after face Simultaneous");

        let Nd::Arr(rbs) = ctrl.root.get("RigidBodySensorNamePathAry").unwrap() else {
            panic!("missing RigidBodySensorNamePathAry");
        };
        let has_atk_all: bool = rbs.iter().any(|item| {
            item.get("FilePath")
                .and_then(Nd::as_str)
                .and_then(unwork)
                .and_then(|p| made.iter().find(|e| e.name == p))
                .and_then(|e| By::parse(&e.data).ok())
                .is_some_and(|y| y.root.get("LayerSensor") == Some(&Nd::Str("AttackAll".to_string())))
        });
        assert!(has_atk_all, "can_hurt_other_enemies must rewire RigidBodySensor to AttackAll");

        for e in made.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{CLASS} {}: {:?}", e.name, audit(&a));
        }

        assert!(pk::sized(&mut rf, &mut rst, &m1).unwrap() >= m1.sizes.len());
        for (p, sz) in &m1.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }

    #[test]
    fn feat_skullfloortulla_enhanced_layer_and_size_scaling_and_refusals() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let enh_layers: Layers = Layers { enhanced: true, ..Layers::default() };
        let enh: Made = stage_with(&mut rf, &|_| None, &rst, &enh_layers).unwrap();
        let enh_pack: &Out = enh.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let enh_entries: Vec<Entry> = sarc::parse(&rf.zs.decompress(&enh_pack.z).unwrap()).unwrap();
        let act: By = By::parse(&enh_entries.iter().find(|e| e.name == pk::actor_file(CLASS)).unwrap().data).unwrap();
        let bsa_path: &str = act.root.get("Components").unwrap().get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let bsa: By = By::parse(&enh_entries.iter().find(|e| e.name == bsa_path).unwrap().data).unwrap();
        let action_path: String = ain_to_path(bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str).unwrap());
        let action: Ainb = Ainb::parse(&enh_entries.iter().find(|e| e.name == action_path).unwrap().data).unwrap();
        let crawl_mod: &str = crate::custom_enemies::floormaster_mini::files(&action).into_iter().find(|f| f.contains("BackHome")).unwrap();
        let crawl: Ainb = Ainb::parse(&enh_entries.iter().find(|e| e.name == format!("AI/{crawl_mod}")).unwrap().data).unwrap();
        let app_el: usize = crawl.find_els("QueryApproachSpeed")[0];
        let speed_in: crate::ainb::Input = crawl.input(2, crawl.find_in(app_el, 2, "DesiredSpeed").unwrap()).unwrap();
        assert_eq!(f32::from_le_bytes(speed_in.val[..4].try_into().unwrap()), 4.5);

        let tbl: &crate::difficulty::size_data::SizeTable = crate::difficulty::size_data::table().unwrap();
        let xs_spec: &crate::difficulty::size_data::SizeSpec = &tbl.kinds[CLASS][&crate::difficulty::size_data::Tier::Xs];
        let xs_entries: Vec<Entry> = crate::difficulty::size_clone::clone_pack_entries(&enh_entries, CLASS, xs_spec, crate::difficulty::size_clone::GlobalScale::default()).unwrap();
        let xs_act: By = By::parse(&xs_entries.iter().find(|e| e.name == pk::actor_file(&xs_spec.actor)).unwrap().data).unwrap();
        let xs_bsa_path: &str = xs_act.root.get("Components").unwrap().get("BSARef").and_then(Nd::as_str).unwrap().strip_prefix('?').unwrap();
        let xs_bsa: By = By::parse(&xs_entries.iter().find(|e| e.name == xs_bsa_path).unwrap().data).unwrap();
        let xs_action: Ainb = Ainb::parse(&xs_entries.iter().find(|e| e.name == ain_to_path(xs_bsa.root.get("ActionSlotMainAin").and_then(Nd::as_str).unwrap())).unwrap().data).unwrap();
        let xs_crawl_mod: &str = crate::custom_enemies::floormaster_mini::files(&xs_action).into_iter().find(|f| f.contains("BackHome")).unwrap();
        let xs_crawl: Ainb = Ainb::parse(&xs_entries.iter().find(|e| e.name == format!("AI/{xs_crawl_mod}")).unwrap().data).unwrap();
        let xs_app: usize = xs_crawl.find_els("QueryApproachSpeed")[0];
        let xs_speed: f32 = f32::from_le_bytes(xs_crawl.input(2, xs_crawl.find_in(xs_app, 2, "DesiredSpeed").unwrap()).unwrap().val[..4].try_into().unwrap());
        assert!((xs_speed - 4.5 * xs_spec.speed_mult as f32).abs() < 1e-4, "xs_speed={xs_speed}");
        let xs_sched_path: String = unwork(xs_bsa.root.get("SchedulerParamPath").and_then(Nd::as_str).unwrap()).unwrap();
        let xs_sched: By = By::parse(&xs_entries.iter().find(|e| e.name == xs_sched_path).unwrap().data).unwrap();
        let xs_lb_path: String = xs_sched
            .root
            .get("BrainVerbs")
            .and_then(Nd::as_arr)
            .unwrap()
            .iter()
            .filter_map(|v| v.get("ActionSeqContainer").and_then(Nd::as_str).and_then(unwork))
            .filter_map(|p| xs_entries.iter().find(|e| e.name == p))
            .filter_map(|e| By::parse(&e.data).ok())
            .flat_map(|y| {
                y.root
                    .get("ActionSeqs")
                    .and_then(Nd::as_arr)
                    .map(|a| a.iter().filter_map(|s| s.get("AinPath").and_then(Nd::as_str).map(str::to_string)).collect::<Vec<String>>())
                    .unwrap_or_default()
            })
            .find(|p| p.contains("LandBattle"))
            .map(|p| ain_to_path(&p))
            .unwrap();
        let xs_lb: Ainb = Ainb::parse(&xs_entries.iter().find(|e| e.name == xs_lb_path).unwrap().data).unwrap();
        let xs_fc_el: usize = xs_lb.find_els("SelectorGenericFrameCounter")[0];
        let xs_fc: f32 = xs_lb.prop_f32(xs_fc_el, "CountFrames").unwrap();
        assert_eq!(xs_fc, crate::difficulty::size_clone::interval_of(45.0, xs_spec.attack_interval_mult) as f32);

        let mut in_place: Recipe = parse(RECIPE).unwrap();
        in_place.enemy = BASE.to_string();
        assert!(fa::stage(&mut rf, &|_| None, &rst, &in_place).is_err(), "in-place skullwalltula_floor_mode must be refused");

        let bad_json: String = RECIPE.replace("\"crawl_speed\": 3.5", "\"crawl_speed\": 0.0");
        let bad_recipe: Recipe = parse(&bad_json).unwrap();
        assert!(fa::stage(&mut rf, &|_| None, &rst, &bad_recipe).is_err(), "non-positive crawl_speed must be refused");
    }
}
