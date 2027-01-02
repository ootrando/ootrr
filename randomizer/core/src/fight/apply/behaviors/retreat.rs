use super::feints::{self, build_draw, build_play, counter, input_closure, rate, sticky_switch, timed, trim_plugs, IDLE};
use super::*;
use crate::ainb::graft::{add_command, graft};
use crate::difficulty::hook::{both, flag, sequence, switch};

const STATE_END: u16 = 500;
const S32: usize = 0;
const F32: usize = 2;
const VEC3: usize = 4;
const ATTACK_VERB: i32 = 112;
const RETREAT_VERB: i32 = 109;
const RETREAT_VAR: &str = "Retreat";
const RETREAT_CMD: &str = "PreparatoryOperation01:Retreat";
const FLAG_SUFFIX: &str = "_IsRetreatOnHit";
const TARGET_INFO: &str = "QueryTargetGetTargetInfoActor";
const SETTLE_FRAMES: f32 = 12.0;
const REDUCE_NORMAL: i32 = 2;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "retreat_on_hit",
    name: "Retreat when hit",
    summary: "Give each hit a chance to make the enemy back away from its target while facing it. A hit during an attack is remembered until that attack ends. Walls and ledges behind it stop the retreat.",
    params: &[
        ParamDef { key: "chance", title: "Retreat chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(60), tried: Tried::No, choices: &[], note: "0 to 100 chance for each hit to start a retreat." },
        ParamDef { key: "frames", title: "Retreat length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(108), tried: Tried::No, choices: &[], note: "30 to 180 frames of backing away." },
        ParamDef { key: "speed", title: "Retreat speed", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.6), tried: Tried::No, choices: &[], note: "0.5 to 6.0 metres per second. Distance is speed times length." },
        ParamDef { key: "move_as", title: "Movement AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Walk"), tried: Tried::No, choices: &[], note: "Looping ASCommand played while backing away." },
        ParamDef { key: "move_rate", title: "Movement rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::No, choices: &[], note: "0.2 to 4.0 playback rate of the movement animation." },
        ParamDef { key: "cliff_key", title: "Ledge detector", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("CliffCheck"), tried: Tried::No, choices: &[], note: "PerimeterAnalyserParam detector aimed behind the enemy to find ledges." },
        ParamDef { key: "wall_key", title: "Wall detector", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("WallCheck"), tried: Tried::No, choices: &[], note: "PerimeterAnalyserParam detector aimed behind the enemy to find walls." },
    ],
    heap_extra: 0x8000,
};

struct Motion<'a> {
    frames: f32,
    speed: f32,
    move_as: &'a str,
    move_rate: f32,
    cliff_key: &'a str,
    wall_key: &'a str,
}

pub(super) struct Aim {
    pub(super) face: usize,
    pub(super) target: usize,
    pub(super) pos: i16,
}

pub(super) fn check_values(values: &[(String, J)]) -> Result<(), Refusal> {
    let num = |key: &str, default: f64| -> f64 {
        match raw_val(values, key) {
            Some(J::Int(i)) => *i as f64,
            Some(J::Num(f)) => *f,
            _ => default,
        }
    };
    let ranges: [(&str, f64, f64, f64); 4] = [("chance", 60.0, 0.0, 100.0), ("frames", 108.0, 30.0, 180.0), ("speed", 1.6, 0.5, 6.0), ("move_rate", 2.5, 0.2, 4.0)];
    for (key, default, lo, hi) in ranges {
        if !(lo..=hi).contains(&num(key, default)) {
            return Err(Refusal::new(Kind::BadValue, format!("Use {lo} to {hi} for {key}")).at_card(CARD.id));
        }
    }
    for key in ["move_as", "cliff_key", "wall_key"] {
        if let Some(J::Str(s)) = raw_val(values, key)
            && (s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err(Refusal::new(Kind::BadValue, format!("Invalid {key} {s:?}")).at_card(CARD.id));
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

fn set_flag<'a>(seed: &'a str, key: u32, v: bool) -> Spec<'a> {
    Spec::node("ExecuteBlackboardSetBool", seed)
        .prop(S32, "BlackboardType", 1i32.to_le_bytes().to_vec())
        .prop(1, "ExecuteOnce", flag(false))
        .prop(1, "IsIgnoreNotExistsError", flag(false))
        .prop(STR_KIND, "BlackboardKey", key.to_le_bytes().to_vec())
        .constant(BOOL, "Bool", flag(v))
}

pub(super) fn build_blocked(a: &mut Ainb, seed: &str, cliff: &str, wall: &str, back: bool) -> Res<usize> {
    let side: &str = if back { "behind" } else { "ahead" };
    let ahead: usize = a.add_node(&Spec::query("QueryActorGetForwardDir", &format!("{seed} forward")).out(VEC3, "Forward"))?;
    let dir: usize = if back {
        a.add_node(&Spec::query("QueryMathInvertVecotr3f", &format!("{seed} backward")).linked(VEC3, "Vector", ahead, 0).out(VEC3, "Vector"))?
    } else {
        ahead
    };
    let here: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} position")).out(VEC3, "Position"))?;
    let cliff_key: Vec<u8> = a.pool.add(cliff).to_le_bytes().to_vec();
    let wall_key: Vec<u8> = a.pool.add(wall).to_le_bytes().to_vec();
    let cliff: usize = a.add_node(
        &detector("QueryPerimeterDetectorCliffCheck", &format!("{seed} ledge {side}"))
            .prop(1, "IsManualBasePos", flag(true))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .constant(STR_KIND, "Key", cliff_key)
            .linked(VEC3, "DetectBaseDir", dir, 0)
            .linked(VEC3, "DetectBasePos", here, 0)
            .out(BOOL, "IsCliff")
            .spare(VEC3, "CliffPos"),
    )?;
    let wall: usize = a.add_node(
        &detector("QueryPerimeterDetectorWallInfo", &format!("{seed} wall {side}"))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .constant(STR_KIND, "Key", wall_key)
            .linked(VEC3, "DetectBaseDir", dir, 0)
            .spare(BOOL, "isHitWallAround")
            .out(BOOL, "IsHitWallFront")
            .spare(VEC3, "HitWallNormal")
            .spare(VEC3, "HitWallPos"),
    )?;
    a.add_node(
        &Spec::query("QueryLogicalDisjunction", &format!("{seed} blocked {side}"))
            .linked(BOOL, "ValueA", cliff, 0)
            .linked(BOOL, "ValueB", wall, 1)
            .out(BOOL, "Result"),
    )
}

pub(super) fn build_aim(a: &mut Ainb, fight: &Ainb, seed: &str) -> Res<Aim> {
    let info: usize = fight.find_els(TARGET_INFO).first().copied().ok_or(E::Format("The fight graph reads no target"))?;
    let ids: Vec<usize> = input_closure(fight, info);
    let lone: Ainb = trim_plugs(fight, &ids)?;
    let target: usize = graft(a, &lone, &ids, &format!("{seed} target"))?.first().copied().ok_or(E::Format("The target was not copied"))?;
    let pos: i16 = a.read_out(target, VEC3, "LastUpdatedPos")?;
    let turn: usize = a.add_node(
        &Spec::query("QueryPhysicsCctCalcDirAxisRotateToTarget", &format!("{seed} turn"))
            .idle(F32, "ReachingThreshold", 0.0875f32.to_le_bytes().to_vec())
            .constant(F32, "RotateAngularSpeed", 15.0f32.to_le_bytes().to_vec())
            .constant(F32, "RotateBaseLerpRate", 0.14f32.to_le_bytes().to_vec())
            .constant(VEC3, "RotateAxis", vec3([0.0, 1.0, 0.0]))
            .linked(VEC3, "TargetPos", target, pos)
            .spare(BOOL, "ReachedToTarget")
            .out(VEC3, "RotateDirToTarget"),
    )?;
    let face: usize = a.add_node(
        &Spec::node("ExecutePhysicsSetForwardDir", &format!("{seed} face target")).prop(1, "IsDirZeroWhenLeave", flag(false)).linked(VEC3, "Vector", turn, 0),
    )?;
    Ok(Aim { face, target, pos })
}

fn build_motion(a: &mut Ainb, fight: &Ainb, seed: &str, m: &Motion) -> Res<usize> {
    let face: usize = build_aim(a, fight, seed)?.face;
    let blocked: usize = build_blocked(a, seed, m.cliff_key, m.wall_key, true)?;
    let stop: usize = a.add_node(&Spec::node("ExecuteGenericSetResultSuccess", &format!("{seed} stop")))?;
    let clock: usize = a.add_node(&counter(&format!("{seed} timer"), m.frames))?;
    let until: usize = a.add_node(&switch(&format!("{seed} until blocked"), blocked, stop, clock))?;
    let back: usize = a.add_node(
        &Spec::node("ExecutePhysicsCctSetForwardSpeedMps", &format!("{seed} speed")).constant(F32, "SpeedMps", (-m.speed).to_le_bytes().to_vec()),
    )?;
    let walk_cmd: u32 = a.pool.add(m.move_as);
    let wait_cmd: u32 = a.pool.add("Wait");
    let empty: u32 = a.pool.add("");
    let walk: usize = a.add_node(&build_play(&format!("{seed} walk"), walk_cmd, empty, false))?;
    let pace: usize = a.add_node(&rate(&format!("{seed} pace"), m.move_rate))?;
    let moving: usize = a.add_node(&timed(&format!("{seed} back away"), &[until, back, walk, pace, face]))?;
    let rest: usize = a.add_node(&counter(&format!("{seed} settle timer"), SETTLE_FRAMES))?;
    let brake: usize = a.add_node(
        &Spec::node("ExecutePhysicsCctReduceVelocityByMovementParam", &format!("{seed} brake"))
            .idle(S32, "AngularReduceVelStrength", REDUCE_NORMAL.to_le_bytes().to_vec())
            .idle(S32, "LinearReduceVelStrength", REDUCE_NORMAL.to_le_bytes().to_vec()),
    )?;
    let wait: usize = a.add_node(&build_play(&format!("{seed} wait"), wait_cmd, empty, false))?;
    let settle: usize = a.add_node(&timed(&format!("{seed} settle"), &[rest, brake, wait]))?;
    sequence(a, seed, &[moving, settle])
}

fn build_watch(a: &mut Ainb, seed: &str, key: u32, chance: i32) -> Res<usize> {
    let hit: usize = a.add_node(&Spec::query("QueryLifeIsExternalDamaged", &format!("{seed} hit")).out(BOOL, "Bool"))?;
    let roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), chance))?;
    let set: usize = a.add_node(&set_flag(&format!("{seed} remember"), key, true))?;
    let missed: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} no retreat")))?;
    let quiet: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} not hit")))?;
    let pick: usize = sticky_switch(a, &format!("{seed} chance"), roll, set, missed)?;
    a.add_node(&switch(&format!("{seed} on hit"), hit, pick, quiet))
}

fn build_ready(a: &mut Ainb, seed: &str, key: u32) -> Res<usize> {
    let wants: usize = a.add_node(
        &Spec::query("QueryBlackboardGetBoolNoError", &format!("{seed} wanted"))
            .prop(S32, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(STR_KIND, "BlackboardKey", key.to_le_bytes().to_vec())
            .out(BOOL, "Bool"),
    )?;
    let verb: usize = a.add_node(
        &Spec::query("QueryBSAGetActionVerbStatus", &format!("{seed} current action"))
            .idle(S32, "ActionSlot", vec![0; 4])
            .out(S32, "ActionVerb")
            .spare(S32, "ActionVerbStatus"),
    )?;
    let attacking: usize = a.add_node(
        &Spec::query("QueryMathEqualS32", &format!("{seed} attacking"))
            .linked(S32, "S32", verb, 0)
            .constant(S32, "S32Base", ATTACK_VERB.to_le_bytes().to_vec())
            .out(BOOL, "Bool"),
    )?;
    let free: usize = a.add_node(&Spec::query("QueryInvertBool", &format!("{seed} not attacking")).linked(BOOL, "Bool", attacking, 0).out(BOOL, "Bool"))?;
    a.add_node(
        &Spec::query("QueryLogicalConjunction", &format!("{seed} ready"))
            .linked(BOOL, "ValueA", wants, 0)
            .linked(BOOL, "ValueB", free, 0)
            .out(BOOL, "Result"),
    )
}

fn hook_fight(a: &mut Ainb, seed: &str, flag_key: &str, chance: i32) -> Res<()> {
    let snap: Ainb = a.clone();
    let attack: usize = feints::matching_invokes(&snap, ATTACK_VERB, "").first().copied().ok_or(E::Format("retreat_on_hit: the fight graph has no plain attack"))?;
    let (state, slot): (usize, usize) = (0..snap.params.len())
        .filter(|&i| snap.el_type(i) == STATE_END)
        .find_map(|i| {
            let slot: usize = snap.params[i].plugs.iter().position(|p| snap.s(p.b) == "Update" && reaches_el(&snap, p.a as usize, attack, &mut Vec::new()))?;
            Some((i, slot))
        })
        .ok_or(E::Format("retreat_on_hit: the fight graph has no update state above its attack"))?;
    let normal: usize = snap.params[state].plugs[slot].a as usize;
    let ids: Vec<usize> = input_closure(&snap, attack);
    let lone: Ainb = trim_plugs(&snap, &ids)?;
    let invoke: usize = graft(a, &lone, &ids, &format!("{seed} invoke"))?.first().copied().ok_or(E::Format("retreat_on_hit: the invoke was not copied"))?;
    a.force_s32(invoke, "ActionVerb", RETREAT_VERB)?;
    a.force_str_const(invoke, "ActionVerbVariation", RETREAT_VAR)?;
    let key: u32 = a.pool.add(flag_key);
    let done: usize = a.add_node(
        &Spec::node("SelectorGenericForceResultOneToOne", &format!("{seed} always done"))
            .prop(S32, "ForceResultFromBusy", 0i32.to_le_bytes().to_vec())
            .prop(S32, "ForceResultFromFailure", 2i32.to_le_bytes().to_vec())
            .prop(S32, "ForceResultFromNone", 0i32.to_le_bytes().to_vec())
            .prop(S32, "ForceResultFromSuccess", 2i32.to_le_bytes().to_vec())
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .kid(invoke, "Execute"),
    )?;
    let clear: usize = a.add_node(&set_flag(&format!("{seed} forget"), key, false))?;
    let retreat: usize = sequence(a, &format!("{seed} run"), &[done, clear])?;
    let ready: usize = build_ready(a, seed, key)?;
    let gate: usize = a.add_node(&switch(&format!("{seed} gate"), ready, retreat, normal))?;
    let watch: usize = build_watch(a, seed, key, chance)?;
    let update: usize = a.add_node(&both(&format!("{seed} update"), gate, watch))?;
    a.params[state].plugs[slot].a = update as u32;
    Ok(())
}

pub(super) fn has_detector(es: &[Entry], key: &str) -> bool {
    es.iter()
        .filter(|e| e.name.starts_with("Component/PerimeterAnalyserParam/"))
        .filter_map(|e| By::parse(&e.data).ok())
        .any(|y| y.root.get("DetectorList").and_then(|d| d.get(key)).is_some())
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(CARD.id);
    let chance: i32 = param_s32(&CARD, values, "chance", at)?;
    let frames: i32 = param_s32(&CARD, values, "frames", at)?;
    let speed: f32 = param_f32(&CARD, values, "speed", at)?;
    let move_rate: f32 = param_f32(&CARD, values, "move_rate", at)?;
    let move_as: String = param_str(&CARD, values, "move_as", at)?;
    let cliff_key: String = param_str(&CARD, values, "cliff_key", at)?;
    let wall_key: String = param_str(&CARD, values, "wall_key", at)?;
    if chance == 0 {
        return Ok(());
    }
    for key in [&cliff_key, &wall_key] {
        if !has_detector(es, key) {
            return Err(refuse(format!("{} has no {key} detector", n.base)).into());
        }
    }
    let [fight_old]: [String; 1] = feints::fight_graphs(es, n).try_into().map_err(|_| refuse(format!("{} needs exactly one fight graph", n.base)))?;
    let fight_new: String = ensure_global_or_pack_ainb(es, rf, n, st, &fight_old, CARD.id)?;
    let flag_key: String = format!("{}{FLAG_SUFFIX}", n.base);
    let (_, fight): &mut (String, Ainb) = st.ainbs.get_mut(&fight_old).ok_or(E::Format("retreat_on_hit: fight graph missing"))?;
    let before: Ainb = fight.clone();
    hook_fight(fight, &format!("{} retreat", n.enemy), &flag_key, chance)?;
    st.repoint_ainb(es, n, &fight_old, &fight_new, &mut BS::new())?;
    let (root, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&root).ok_or(E::Format("retreat_on_hit: action graph missing"))?;
    if a.cmd_root(RETREAT_CMD).is_some() {
        return Err(refuse(format!("{RETREAT_CMD} already exists in ActionRoot")).into());
    }
    let m: Motion = Motion { frames: frames as f32, speed, move_as: &move_as, move_rate, cliff_key: &cliff_key, wall_key: &wall_key };
    let seed: String = format!("{} retreat motion", n.enemy);
    let motion: usize = build_motion(a, &before, &seed, &m)?;
    add_command(a, RETREAT_CMD, motion, &format!("{seed} cmd"))?;
    let table: String = st.resolve_and_wire_data(es, n, BB_TABLE, at)?;
    let (_, y): &mut (String, By) = st.bymls.get_mut(&table).ok_or(E::Format("retreat_on_hit: blackboard table missing"))?;
    let rows: &mut Vec<Nd> = y.root.get_mut("BlackboardParamBoolArray").and_then(Nd::as_arr_mut).ok_or(E::Format("retreat_on_hit: blackboard table has no bools"))?;
    rows.push(bb_bool_row(&flag_key, false));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_retreat_on_hit_refuses_out_of_range_values() {
        for (key, bad) in [("chance", J::Int(101)), ("frames", J::Int(29)), ("speed", J::Num(6.5)), ("move_rate", J::Num(0.1)), ("move_as", J::from("")), ("wall_key", J::from("a b"))] {
            let values: Vec<(String, J)> = vec![(key.to_string(), bad)];
            assert_eq!(check_card(CARD.id, &values).unwrap_err().kind, Kind::BadValue, "{key}");
        }
        check_card(CARD.id, &[]).unwrap();
    }
}
