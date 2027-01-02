use crate::bfevfl::{Bf, Flow, Kind, Val};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::Rst;
use crate::staging::Out;
use crate::zs;

pub const BASE: &str = "Enemy_Wallmaster";
pub const CLASS: &str = "Enemy_C_Wallmaster";
pub const KIND: &str = CLASS;
pub const RETURN_FLOW: &str = "Event/EventFlow/Enemy_Wallmaster_ReturnToEntrance.bfevfl.zs";
const NO_INSTANCE_ENTRY: &str = "No_instanceName";
const LIFT_FADE_FRAMES: i32 = 5;
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Wallmaster.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn patch_return_flow(raw: &[u8]) -> Res<Vec<u8>> {
    let mut bf: Bf = Bf::parse(raw)?;
    let flow: &mut Flow = bf.flows.first_mut().ok_or(E::Format("wallmaster fix: return flow has no flow"))?;
    let main_idx: usize = flow
        .entries
        .iter()
        .find(|e| e.name == NO_INSTANCE_ENTRY)
        .map(|e| e.main as usize)
        .ok_or(E::Format("wallmaster fix: return flow lacks No_instanceName entry"))?;
    let ev: &mut crate::bfevfl::Event = flow
        .events
        .get_mut(main_idx)
        .ok_or(E::Format("wallmaster fix: No_instanceName main event out of range"))?;
    let Kind::Sub { params: Some(cont), .. } = &mut ev.kind else {
        return Err(E::Format("wallmaster fix: No_instanceName main event is not a Sub with params"));
    };
    let frames: &mut i32 = cont
        .items
        .iter_mut()
        .find_map(|(k, v)| match (k.as_str(), v) {
            ("Frames", Val::Int(n)) => Some(n),
            _ => None,
        })
        .ok_or(E::Format("wallmaster fix: No_instanceName Sub lacks Frames int param"))?;
    *frames = LIFT_FADE_FRAMES;
    let out: Vec<u8> = bf.write()?;
    if Bf::parse(&out)?.write()? != out {
        return Err(E::Format("wallmaster fix: patched return flow does not read back"));
    }
    Ok(out)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("wallmaster recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (mut m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    let rf_z: Vec<u8> = match have(RETURN_FLOW) {
        Some(z) => z,
        None => rf.read(RETURN_FLOW)?,
    };
    let rf_raw: Vec<u8> = rf.zs.decompress(&rf_z)?;
    let rf_out: Vec<u8> = patch_return_flow(&rf_raw)?;
    let rf_id: Option<u32> = dict_id(&rf_z);
    if rf_out.len() > rf_raw.len() {
        m.grown.push((RETURN_FLOW.to_string(), rf_raw.len(), rf_out.len()));
    }
    m.outs.push(Out { path: RETURN_FLOW.to_string(), z: zs::compress_raw(&rf_out, rf_id)?, old: rf_raw.len(), new: rf_out.len() });
    Ok(m)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    if !classes.iter().all(|&c| c == CLASS) {
        return Err(E::Msg(format!("wallmaster fix: unknown class in {classes:?}")));
    }
    pk::write_staged_records(rf, pack, rst, "custom enemy: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node};
    use crate::difficulty::size_shapes::unwork;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    const ACTIVE_KEY: &str = "IsActive";
    const ROOM_CHK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
    const STACK: &str = "SelectorStackNode";
    const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
    const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
    const GRAB_CHK: &str = "QueryWallmasterGetIsTargetEnableGrab";
    const FADE_OUT: &str = "OneShotStartModelAlphaFadeOut";
    const EVENT_REQ: &str = "EventRequestCommon.module";
    const BOOL_KIND: usize = 1;
    const BOOL_SEL: u16 = 7;
    const UNMAPPED_VERB: i32 = 20;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    fn assert_active_forced(a: &Ainb) {
        assert!(audit(a).is_empty(), "{:?}", audit(a));
        let query: usize = a.find_els("QueryLogicGetBool").into_iter().find(|&i| a.in_str(i, "PlugName") == Some(ACTIVE_KEY)).unwrap();
        let sel: usize = (0..a.els.len()).find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|inp| inp.src < 0 && inp.val == &[1, 0, 0, 0]) && a.el_type(i) == 7).unwrap();
        assert_ne!(sel, query);
    }

    #[test]
    fn wallmaster_patches_wait_landbattle_utility_and_perception_and_passes_audit() {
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
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &vanilla {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }

        let act: Byml = Byml::parse(&es.iter().find(|x| x.name == pk::actor_file(CLASS)).unwrap().data).unwrap();
        let comps: &Node = act.root.get("Components").unwrap();
        let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let bsa_path: &str = comps.get("BSARef").and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();

        let bsa: Byml = Byml::parse(&es.iter().find(|x| x.name == bsa_path).unwrap().data).unwrap();
        let action_path: String = ain_to_path(bsa.root.get("ActionSlotMainAin").and_then(Node::as_str).unwrap());
        let brain_path: String = ain_to_path(bsa.root.get("BrainAinPath").and_then(Node::as_str).unwrap());
        let util_path: String = ain_to_path(bsa.root.get("UtilityAinPath").and_then(Node::as_str).unwrap());
        let sched_path: String = unwork(bsa.root.get("SchedulerParamPath").and_then(Node::as_str).unwrap()).unwrap();

        let sched: Byml = Byml::parse(&es.iter().find(|x| x.name == sched_path).unwrap().data).unwrap();
        let Node::Arr(verbs) = sched.root.get("BrainVerbs").unwrap() else {
            panic!("SchedulerParam BrainVerbs");
        };
        let asc_path: String = verbs
            .iter()
            .filter_map(|v| v.get("ActionSeqContainer").and_then(Node::as_str))
            .filter_map(unwork)
            .find(|p| p.contains(CLASS))
            .unwrap();
        let asc: Byml = Byml::parse(&es.iter().find(|x| x.name == asc_path).unwrap().data).unwrap();
        let Node::Arr(seqs) = asc.root.get("ActionSeqs").unwrap() else {
            panic!("ActionSeqContainer ActionSeqs");
        };
        let land_seq_path: String = seqs
            .iter()
            .filter_map(|s| s.get("AinPath").and_then(Node::as_str))
            .map(ain_to_path)
            .find(|p| p.contains(CLASS))
            .unwrap();

        let br: Ainb = Ainb::parse(&es.iter().find(|x| x.name == brain_path).unwrap().data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        let br_files: Vec<&str> = super::super::floormaster_mini::files(&br);
        let wait_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.wait.module.ainb")).unwrap();
        let land_file: &str = br_files.iter().copied().find(|f| f.ends_with(".brain.landbattle.module.ainb")).unwrap();
        let bw: usize = br.find_els(wait_file.strip_suffix(".ainb").unwrap())[0];
        assert_eq!(br.prop_bool(bw, "IsCheckTargetBySystem"), Some(true));

        let wait: Ainb = Ainb::parse(&es.iter().find(|x| x.name == format!("AI/{wait_file}")).unwrap().data).unwrap();
        assert_active_forced(&wait);

        let land: Ainb = Ainb::parse(&es.iter().find(|x| x.name == format!("AI/{land_file}")).unwrap().data).unwrap();
        assert_active_forced(&land);
        let room_el: usize = land.find_els(ROOM_CHK)[0];
        let stack_el: usize = land.find_els(STACK)[0];
        assert!(!land.params[stack_el].group(2).iter().any(|pl| pl.a as usize == room_el));
        for i in land.find_els(SET_BRAIN) {
            assert_ne!(land.prop_s32(i, "BrainVerb"), Some(UNMAPPED_VERB));
        }

        let ls: Ainb = Ainb::parse(&es.iter().find(|x| x.name == land_seq_path).unwrap().data).unwrap();
        assert!(audit(&ls).is_empty(), "{:?}", audit(&ls));
        let grab_el: i16 = ls.find_els(GRAB_CHK)[0] as i16;
        assert!((0..ls.els.len()).any(|i| ls.el_type(i) == BOOL_SEL && ls.find_in(i, BOOL_KIND, "Input").and_then(|g| ls.input(BOOL_KIND, g)).is_some_and(|inp| inp.src == grab_el)));

        let ac: Ainb = Ainb::parse(&es.iter().find(|x| x.name == action_path).unwrap().data).unwrap();
        assert!(audit(&ac).is_empty(), "{:?}", audit(&ac));
        let ac_files: Vec<&str> = super::super::floormaster_mini::files(&ac);
        let dis_file: &str = ac_files.iter().copied().find(|f| f.ends_with(".action.disappear.module.ainb")).unwrap();
        let fa_file: &str = ac_files.iter().copied().find(|f| f.ends_with(".action.fallattack.module.ainb")).unwrap();

        let ds: Ainb = Ainb::parse(&es.iter().find(|x| x.name == format!("AI/{dis_file}")).unwrap().data).unwrap();
        assert!(audit(&ds).is_empty(), "{:?}", audit(&ds));
        assert!((0..ds.els.len()).any(|i| {
            ds.el_type(i) == BOOL_SEL
                && ds.find_in(i, BOOL_KIND, "Input").and_then(|g| ds.input(BOOL_KIND, g)).is_some_and(|inp| inp.src < 0 && inp.val == &[1, 0, 0, 0])
                && ds.params[i].group(2).iter().any(|pl| ds.s(pl.b) == "True" && ds.params[pl.a as usize].group(2).iter().any(|q| ds.el_name(q.a as usize) == FADE_OUT))
        }));

        let fa: Ainb = Ainb::parse(&es.iter().find(|x| x.name == format!("AI/{fa_file}")).unwrap().data).unwrap();
        assert!(audit(&fa).is_empty(), "{:?}", audit(&fa));
        let fa_req: usize = fa.find_els(EVENT_REQ)[0];
        let (fa_seq, fa_pos): (usize, usize) = (0..fa.els.len())
            .filter(|&i| fa.el_type(i) == 2)
            .find_map(|i| fa.params[i].group(2).iter().position(|pl| pl.a as usize == fa_req).map(|pos| (i, pos)))
            .unwrap();
        assert!(fa_pos > 0);
        let fa_hide: usize = fa.params[fa_seq].group(2)[fa_pos - 1].a as usize;
        assert_eq!(fa.el_name(fa_hide), FADE_OUT);
        assert_eq!(fa.in_s32(fa_hide, "FadeFrame"), Some(0));

        let util: Ainb = Ainb::parse(&es.iter().find(|x| x.name == util_path).unwrap().data).unwrap();
        assert!(audit(&util).is_empty(), "{:?}", audit(&util));
        let anchor_el: usize = util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..util.els.len()).filter(|&i| util.el_type(i) == 3).any(|i| util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anchor_el))));

        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{CLASS} {}: {:?}", e.name, audit(&a));
        }

        let perc: Byml = Byml::parse(&es.iter().find(|x| x.name == perc_path).unwrap().data).unwrap();
        assert_eq!(perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        let int: &Node = perc.root.get("IntuitionParam").unwrap();
        assert_eq!(int.get("Range"), Some(&Node::F32(16.0)));
        assert_eq!(int.get("TrackRange"), Some(&Node::F32(24.0)));

        assert!(pk::sized(&mut rf, &mut rst, &m1).unwrap() >= m1.sizes.len());
        for (p, sz) in &m1.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
        let rf_out: &Out = m1.outs.iter().find(|o| o.path == RETURN_FLOW).unwrap();
        let rf_bf: Bf = Bf::parse(&rf.zs.decompress(&rf_out.z).unwrap()).unwrap();
        let rf_flow: &Flow = rf_bf.flows.first().unwrap();
        let no_inst: usize = rf_flow.entries.iter().find(|e| e.name == NO_INSTANCE_ENTRY).unwrap().main as usize;
        let Kind::Sub { params: Some(cont), .. } = &rf_flow.events[no_inst].kind else {
            panic!("No_instanceName main event is not a Sub");
        };
        assert!(cont.items.iter().any(|(k, v)| k == "Frames" && v == &Val::Int(LIFT_FADE_FRAMES)));
    }
}
