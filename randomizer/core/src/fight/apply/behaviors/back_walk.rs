use super::combat::as_bb_set_f32_node;
use super::feints::{build_play, counter, input_closure, rate, timed, trim_plugs};
use super::*;
use crate::ainb::graft::{add_command, graft};
use crate::difficulty::hook::{flag, sequence, switch};

const S32: usize = 0;
const F32: usize = 2;
const VEC3: usize = 4;
const BACK_WALK_CMD: &str = "BackWalk";
const TARGET_INFO: &str = "QueryTargetGetTargetInfoActor";
const DETECTOR_DONOR: &str = "Enemy_LikeLike";
const CLIFF_KEY: &str = "CliffCheck";
const WALL_KEY: &str = "WallCheck";
const REDUCE_NORMAL: i32 = 2;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "back_walk",
    name: "Animated disengage walk",
    summary: "Add a BackWalk action that turns away from the target, walks away with genuine Walk animation while stopping at walls and ledges, then turns back and releases melee battle permission.",
    params: &[
        ParamDef { key: "frames", title: "Retreat frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(75), tried: Tried::No, choices: &[], note: "20 to 180 frames of walking away." },
        ParamDef { key: "speed", title: "Retreat speed", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.6), tried: Tried::No, choices: &[], note: "0.3 to 4.0 metres per second." },
        ParamDef { key: "rate", title: "Walk AS rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.3), tried: Tried::No, choices: &[], note: "0.2 to 4.0 forward walk playback rate." },
        ParamDef { key: "settle", title: "Settle frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(24), tried: Tried::No, choices: &[], note: "4 to 60 settle frames turning back and releasing melee permission." },
    ],
    heap_extra: 0x6000,
};

pub(super) fn check_values(values: &[(String, J)]) -> Result<(), Refusal> {
    let num = |key: &str, default: f64| -> f64 {
        match raw_val(values, key) {
            Some(J::Int(i)) => *i as f64,
            Some(J::Num(f)) => *f,
            _ => default,
        }
    };
    let ranges: [(&str, f64, f64, f64); 4] = [
        ("frames", 75.0, 20.0, 180.0),
        ("speed", 1.6, 0.3, 4.0),
        ("rate", 1.3, 0.2, 4.0),
        ("settle", 24.0, 4.0, 60.0),
    ];
    for (key, default, lo, hi) in ranges {
        if !(lo..=hi).contains(&num(key, default)) {
            return Err(Refusal::new(Kind::BadValue, format!("Use {lo} to {hi} for {key}")).at_card(CARD.id));
        }
    }
    Ok(())
}

fn vec3(v: [f32; 3]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn detector<'a>(name: &'a str, seed: &'a str) -> Spec<'a> {
    let mut s: Spec = Spec::node(name, seed).prop(1, "IsManual", flag(true)).prop(1, "IsManualBaseDir", flag(true));
    s.role = QUERY;
    s
}

fn build_blocked_ahead(a: &mut Ainb, seed: &str) -> Res<usize> {
    let ahead: usize = a.add_node(&Spec::query("QueryActorGetForwardDir", &format!("{seed} forward")).out(VEC3, "Forward"))?;
    let here: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} position")).out(VEC3, "Position"))?;
    let cliff_key: Vec<u8> = a.pool.add(CLIFF_KEY).to_le_bytes().to_vec();
    let wall_key: Vec<u8> = a.pool.add(WALL_KEY).to_le_bytes().to_vec();
    let cliff: usize = a.add_node(
        &detector("QueryPerimeterDetectorCliffCheck", &format!("{seed} ledge ahead"))
            .prop(1, "IsManualBasePos", flag(true))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .constant(STR_KIND, "Key", cliff_key)
            .linked(VEC3, "DetectBaseDir", ahead, 0)
            .linked(VEC3, "DetectBasePos", here, 0)
            .out(BOOL, "IsCliff")
            .spare(VEC3, "CliffPos"),
    )?;
    let wall: usize = a.add_node(
        &detector("QueryPerimeterDetectorWallInfo", &format!("{seed} wall ahead"))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .constant(STR_KIND, "Key", wall_key)
            .linked(VEC3, "DetectBaseDir", ahead, 0)
            .spare(BOOL, "isHitWallAround")
            .out(BOOL, "IsHitWallFront")
            .spare(VEC3, "HitWallNormal")
            .spare(VEC3, "HitWallPos"),
    )?;
    a.add_node(
        &Spec::query("QueryLogicalDisjunction", &format!("{seed} blocked ahead"))
            .linked(BOOL, "ValueA", cliff, 0)
            .linked(BOOL, "ValueB", wall, 1)
            .out(BOOL, "Result"),
    )
}

fn graft_target(a: &mut Ainb, fight: &Ainb, seed: &str) -> Res<(usize, i16)> {
    let info: usize = fight.find_els(TARGET_INFO).first().copied().ok_or(E::Format("back_walk: fight graph reads no target"))?;
    let ids: Vec<usize> = input_closure(fight, info);
    let lone: Ainb = trim_plugs(fight, &ids)?;
    let target: usize = graft(a, &lone, &ids, &format!("{seed} target"))?.first().copied().ok_or(E::Format("back_walk: target not copied"))?;
    let pos: i16 = a.read_out(target, VEC3, "LastUpdatedPos")?;
    Ok((target, pos))
}

fn face_point(a: &mut Ainb, seed: &str, pt_node: usize, pt_out: i16) -> Res<usize> {
    let turn: usize = a.add_node(
        &Spec::query("QueryPhysicsCctCalcDirAxisRotateToTarget", &format!("{seed} turn"))
            .idle(F32, "ReachingThreshold", 0.0875f32.to_le_bytes().to_vec())
            .constant(F32, "RotateAngularSpeed", 15.0f32.to_le_bytes().to_vec())
            .constant(F32, "RotateBaseLerpRate", 0.22f32.to_le_bytes().to_vec())
            .constant(VEC3, "RotateAxis", vec3([0.0, 1.0, 0.0]))
            .linked(VEC3, "TargetPos", pt_node, pt_out)
            .spare(BOOL, "ReachedToTarget")
            .out(VEC3, "RotateDirToTarget"),
    )?;
    a.add_node(
        &Spec::node("ExecutePhysicsSetForwardDir", &format!("{seed} face"))
            .prop(1, "IsDirZeroWhenLeave", flag(false))
            .linked(VEC3, "Vector", turn, 0),
    )
}

fn build_face_away(a: &mut Ainb, fight: &Ainb, seed: &str) -> Res<usize> {
    let (target, pos): (usize, i16) = graft_target(a, fight, &format!("{seed} away"))?;
    let here: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} away pos")).out(VEC3, "Position"))?;
    let delta: usize = a.add_node(
        &Spec::query("QueryMathSubVector3f", &format!("{seed} away sub"))
            .linked(VEC3, "InputA", here, 0)
            .linked(VEC3, "InputB", target, pos)
            .out(VEC3, "Result"),
    )?;
    let away_pt: usize = a.add_node(
        &Spec::query("QueryMathAddVector3f", &format!("{seed} away add"))
            .linked(VEC3, "InputA", here, 0)
            .linked(VEC3, "InputB", delta, 0)
            .out(VEC3, "Result"),
    )?;
    face_point(a, &format!("{seed} away"), away_pt, 0)
}

fn build_face_target(a: &mut Ainb, fight: &Ainb, seed: &str) -> Res<usize> {
    let (target, pos): (usize, i16) = graft_target(a, fight, &format!("{seed} toward"))?;
    face_point(a, &format!("{seed} toward"), target, pos)
}

fn ensure_detectors(base_pack: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize) -> Result<(), Fail> {
    let old: String = st.resolve_and_wire_data(base_pack, n, PERIMETER, at)?;
    let needs: Vec<&str> = {
        let (_, by): &(String, By) = st.bymls.get(&old).ok_or(E::Format("back_walk: perimeter file missing"))?;
        let det: &Nd = by.root.get("DetectorList").ok_or(E::Format("back_walk: perimeter has no DetectorList"))?;
        [CLIFF_KEY, WALL_KEY].into_iter().filter(|k| det.get(k).is_none()).collect()
    };
    if needs.is_empty() {
        return Ok(());
    }
    let donor: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(DETECTOR_DONOR))?)?;
    let donor_entry: &Entry = donor
        .iter()
        .find(|e| e.name.starts_with("Component/PerimeterAnalyserParam/"))
        .ok_or_else(|| E::Msg(format!("back_walk: {DETECTOR_DONOR} has no PerimeterAnalyserParam")))?;
    let donor_by: By = By::parse(&donor_entry.data)?;
    let donor_det: &Nd = donor_by.root.get("DetectorList").ok_or(E::Format("back_walk: donor perimeter has no DetectorList"))?;
    let mut copies: Vec<(&str, Nd)> = Vec::new();
    for key in needs {
        let node: &Nd = donor_det.get(key).ok_or_else(|| E::Msg(format!("back_walk: {DETECTOR_DONOR} lacks {key}")))?;
        copies.push((key, node.clone()));
    }
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("back_walk: perimeter file missing"))?;
    let det: &mut Nd = by.root.get_mut("DetectorList").ok_or(E::Format("back_walk: perimeter has no DetectorList"))?;
    for (key, node) in copies {
        det.set(key, node);
    }
    Ok(())
}

pub(super) fn apply(base_pack: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(CARD.id);
    let frames: i32 = param_s32(&CARD, values, "frames", at)?;
    let speed: f32 = param_f32(&CARD, values, "speed", at)?;
    let walk_rate: f32 = param_f32(&CARD, values, "rate", at)?;
    let settle_frames: i32 = param_s32(&CARD, values, "settle", at)?;

    ensure_detectors(base_pack, rf, n, st, at)?;

    let [fight_old]: [String; 1] = feints::fight_graphs(base_pack, n)
        .try_into()
        .map_err(|_| refuse(format!("{} needs exactly one fight graph", n.base)))?;
    let fight: Ainb = match st.ainbs.get(&fight_old) {
        Some((_, g)) => g.clone(),
        None => Ainb::parse(&find_entry(base_pack, &fight_old)?.data)?,
    };

    let (root, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&root).ok_or(E::Format("back_walk: action graph missing"))?;
    if a.cmd_root(BACK_WALK_CMD).is_some() {
        return Err(refuse(format!("{BACK_WALK_CMD} already exists in ActionRoot")).into());
    }

    let seed: String = format!("{} back_walk", n.enemy);
    let face_away: usize = build_face_away(a, &fight, &seed)?;
    let face_back: usize = build_face_target(a, &fight, &seed)?;
    let blocked: usize = build_blocked_ahead(a, &seed)?;
    let stop: usize = a.add_node(&Spec::node("ExecuteGenericSetResultSuccess", &format!("{seed} stop")))?;
    let clock: usize = a.add_node(&counter(&format!("{seed} timer"), frames as f32))?;
    let until: usize = a.add_node(&switch(&format!("{seed} until blocked"), blocked, stop, clock))?;
    let set_fwd: usize = as_bb_set_f32_node(a, &format!("{seed} fwd"), "ForwardSpeed", speed)?;
    let set_dir: usize = as_bb_set_f32_node(a, &format!("{seed} dir"), "DirectionAngle", 0.0)?;
    let walk_cmd: u32 = a.pool.add("Walk");
    let wait_cmd: u32 = a.pool.add("Wait");
    let empty: u32 = a.pool.add("");
    let walk: usize = a.add_node(&build_play(&format!("{seed} walk"), walk_cmd, empty, false))?;
    let pace: usize = a.add_node(&rate(&format!("{seed} pace"), walk_rate))?;
    let fwd: usize = a.add_node(
        &Spec::node("ExecutePhysicsCctSetForwardSpeedMps", &format!("{seed} speed"))
            .constant(F32, "SpeedMps", speed.to_le_bytes().to_vec()),
    )?;
    let moving: usize = a.add_node(&timed(&format!("{seed} walk away"), &[until, set_fwd, set_dir, walk, pace, fwd, face_away]))?;

    let rest: usize = a.add_node(&counter(&format!("{seed} settle timer"), settle_frames as f32))?;
    let brake: usize = a.add_node(
        &Spec::node("ExecutePhysicsCctReduceVelocityByMovementParam", &format!("{seed} brake"))
            .idle(S32, "AngularReduceVelStrength", REDUCE_NORMAL.to_le_bytes().to_vec())
            .idle(S32, "LinearReduceVelStrength", REDUCE_NORMAL.to_le_bytes().to_vec()),
    )?;
    let wait: usize = a.add_node(&build_play(&format!("{seed} wait"), wait_cmd, empty, false))?;
    let release: usize = a.add_node(
        &Spec::node("OneshotGameBalanceReleaseMeleeBattlePermission", &format!("{seed} release"))
            .prop(1, "ExecuteEveryFrame", flag(true)),
    )?;
    let settle: usize = a.add_node(&timed(&format!("{seed} settle"), &[rest, brake, wait, face_back, release]))?;
    let seq: usize = sequence(a, &seed, &[moving, settle])?;
    add_command(a, BACK_WALK_CMD, seq, &format!("{seed} cmd"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_back_walk_refuses_out_of_range_values() {
        for (key, bad) in [
            ("frames", J::Int(19)),
            ("speed", J::Num(4.5)),
            ("rate", J::Num(-0.5)),
            ("settle", J::Int(3)),
        ] {
            let values: Vec<(String, J)> = vec![(key.to_string(), bad)];
            assert_eq!(check_card(CARD.id, &values).unwrap_err().kind, Kind::BadValue, "{key}");
        }
    }
}
