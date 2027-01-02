use super::feints::{build_draw, build_play, counter, dispatch_in_root, run_of, timed, IDLE};
use super::*;
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::graft::{add_command, set_command, valid_command_name, SIMULTANEOUS};
use crate::difficulty::backup::{feed, flag_query, state_row, TIMER};
use crate::difficulty::hook::{self, flag};

const SPLIT_TIMING: u16 = 500;
const BB_TABLE_PATH: &str = "Component/Blackboard/BlackboardParamTable/Enemy_Skulltula.engine__component__BlackboardParamTable.bgyml";
const INTERRUPT_SEQ_PATH: &str = "BSA/InterruptSeqParam/Enemy_Skulltula.game__bsa__InterruptSeqParam.bgyml";
const BASIC_ATTACK_PATH: &str = "AI/SkulltulaBasicAttack.module.ainb";
const ACTION_ROOT_PATH: &str = "AI/Enemy_Skulltula.action.root.ainb";
const SPIN_KEY: &str = "OotrrSkulltulaSpinning";
const BLOCKED_BODY_KEY: &str = "Enemy_Skulltula_IsEnableCharaBlockedBody";
const DEFAULT_WAIT_POS_KEY: &str = "Enemy_Skulltula_DefaultWaitPos";
const SET_BOOL: &str = "ExecuteBlackboardSetBool";
const GET_VEC3: &str = "QueryBlackboardGetVec3f";
const GET_HOME: &str = "QueryEnemyGetHomeOrNestPositionAndRotation";
const GET_POS: &str = "QueryActorGetPosition";
const GET_FWD: &str = "QueryPhysicsCctGetForwardDir";
const SET_FWD: &str = "ExecutePhysicsSetForwardDir";
const ROT_Y: &str = "QueryMathRotateVector3fAxisY";
const NORM_VEC: &str = "QueryMathNormalizeVector";
const SUB_VEC: &str = "QueryMathSubVector3f";
const VEC_ELEMS: &str = "QueryMathVector3fGetElements";
const VEC_DIST: &str = "QueryMathCalcVectorDistance";
const LE_F32: &str = "QueryMathLessOrEqualF32";
const AND: &str = "QueryLogicalConjunction";
const FORCE: &str = "ExecuteGenericBoolForceResult";
const SUCCESS: &str = "ExecuteGenericSetResultSuccess";
const TARGET_ACTOR: &str = "QueryTargetGetTargetInfoActor";
const SET_VEL: &str = "ExecutePhysicsCctSetForwardSpeedAndForwardSideVerticalSpeedRate";
const SET_SPD: &str = "ExecutePhysicsCctSetForwardSpeedMps";
const SET_RATE: &str = "ExecutePhysicsCctSetForwardAndSideAndVerticalSpeedRate";
const SETUP_ATK: &str = "ExecuteSensorHitSetupAttack";
const SWEEP_OUT: &str = "ExecuteSweepOutHoldNoHitAndLeaveSweepOut";
const ACTOR_ID: &str = "engine::actor::ActorId";
const MAT33: &str = "const sead::Matrix33f";
const U32_PTR: &str = "const u32";
const SPIN_RAD: f32 = 0.34906585;
const ALL_CHILDREN: i32 = 0;
const FIRST_CHILD: i32 = 1;
const UP_CAP_FRAMES: f32 = 22.0;
const DOWN_CAP_FRAMES: f32 = 22.0;
const UP_MARGIN_M: f32 = 0.5;
const DOWN_MARGIN_M: f32 = 0.25;
const SPIN_ENTER_EL: usize = 162;
const SPIN_SEQ_EL: usize = 33;
const SPIN_END_EL: usize = 134;
const CHILDREN: usize = 2;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "skulltula_fake_retreat",
    name: "Skulltula Fake Retreat",
    summary: "When attacked while spinning, keep spinning while retreating up the web, hover in ambush, and immediately drop spinning onto Link if he walks underneath.",
    params: &[
        ParamDef { key: "chance", title: "Fake retreat chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(100), tried: Tried::No, choices: &[], note: "0 to 100 chance to trigger fake retreat when hit while spinning." },
        ParamDef { key: "up_speed", title: "Retreat climb speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(7.0), tried: Tried::No, choices: &[], note: "Upward vertical speed in m/s while spinning up the web." },
        ParamDef { key: "wait_frames", title: "Ambush hover frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(180), tried: Tried::No, choices: &[], note: "Maximum frames to hover while spinning before dropping automatically." },
        ParamDef { key: "drop_radius", title: "Ambush trigger radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::No, choices: &[], note: "XZ distance in meters within which Link triggers an immediate spinning drop." },
        ParamDef { key: "drop_speed", title: "Drop speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(18.0), tried: Tried::No, choices: &[], note: "Downward vertical speed in m/s during the spinning drop." },
        ParamDef { key: "on_damage", title: "Trigger on small hit", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::No, choices: &[], note: "Also trigger fake retreat on InterruptSmallHit while spinning." },
    ],
    heap_extra: 0x18000,
};

pub(super) const WEB_SLAM_CARD: BehaviorCardDef = BehaviorCardDef {
    id: "skulltula_web_slam",
    name: "Skulltula Web Slam",
    summary: "Proactive vertical web ambush: reel up the web thread as a clear tell, pause briefly overhead, then slam straight down spinning onto Link.",
    params: &[
        ParamDef { key: "trigger", title: "Trigger action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "Action command whose pool the web slam joins." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("WebSlam"), tried: Tried::No, choices: &[], note: "Variation suffix of the new command (<verb>:<variation>)." },
        ParamDef { key: "chance", title: "Web slam chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(35), tried: Tried::No, choices: &[], note: "0 to 100 chance to reel up and web-slam instead of the trigger action." },
        ParamDef { key: "up_speed", title: "Climb speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(6.0), tried: Tried::No, choices: &[], note: "Upward vertical speed in m/s during the climb tell." },
        ParamDef { key: "hover_frames", title: "Overhead pause frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(24), tried: Tried::No, choices: &[], note: "Frames to pause at the top of the web before slamming down." },
        ParamDef { key: "drop_speed", title: "Slam drop speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(20.0), tried: Tried::No, choices: &[], note: "Downward vertical speed in m/s during the spinning slam." },
        ParamDef { key: "spin_frames", title: "Ground spin frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(36), tried: Tried::No, choices: &[], note: "Frames to keep spinning at ground level after landing before recovery." },
    ],
    heap_extra: 0x18000,
};

struct Config {
    chance: i32,
    up_speed: f32,
    wait_frames: i32,
    drop_radius: f32,
    drop_speed: f32,
    on_damage: bool,
}

struct WebSlamConfig<'a> {
    trigger: &'a str,
    variation: &'a str,
    chance: i32,
    up_speed: f32,
    hover_frames: i32,
    drop_speed: f32,
    spin_frames: i32,
}

fn s32(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f32b(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn vec3b(x: f32, y: f32, z: f32) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn parallel(a: &mut Ainb, seed: &str, result_policy: i32, kids: &[usize]) -> Res<usize> {
    let mut sp: Spec = Spec::composite(SIMULTANEOUS, seed)
        .prop(0, "EndPolicy", s32(0))
        .prop(0, "ResultPolicy", s32(result_policy));
    for &k in kids {
        sp = sp.kid(k, "");
    }
    a.add_node(&sp)
}

fn seq_immediate(a: &mut Ainb, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut sp: Spec = run_of(seed, kids, false);
    for x in sp.props.iter_mut().filter(|x| x.1 == "IsUpdateNextInFrame") {
        x.2 = flag(true);
    }
    a.add_node(&sp)
}

fn set_bb_bool(a: &mut Ainb, seed: &str, key: &str, value: bool) -> Res<usize> {
    let key_b: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_BOOL, seed)
            .prop(0, "BlackboardType", s32(1))
            .prop(1, "ExecuteOnce", flag(false))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, "BlackboardKey", key_b)
            .constant(1, "Bool", flag(value)),
    )
}

fn one_shot_as(a: &mut Ainb, seed: &str, cmd: &str) -> Res<usize> {
    let cmd_b: Vec<u8> = a.pool.add(cmd).to_le_bytes().to_vec();
    let empty_b: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(ONE_SHOT_AS, seed)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsIgnoreSameCommand", flag(false))
            .prop(2, "PlayRate", f32b(1.0))
            .prop(3, "ASCommand", cmd_b)
            .prop(3, "Partial", empty_b),
    )
}

fn force_success_when(a: &mut Ainb, seed: &str, cond: usize) -> Res<usize> {
    a.add_node(
        &Spec::node(FORCE, seed)
            .prop(0, "FalseResult", s32(0))
            .prop(0, "TrueResult", s32(2))
            .linked(1, "Bool", cond, 0),
    )
}

fn until(a: &mut Ainb, seed: &str, frames: f32, cond: usize, hold: usize) -> Res<usize> {
    let stop: usize = force_success_when(a, &format!("{seed} stop"), cond)?;
    let done: usize = a.add_node(&Spec::node(SUCCESS, &format!("{seed} done")))?;
    let limit: usize = a.add_node(
        &Spec::node(TIMER, &format!("{seed} limit"))
            .prop(1, "IsCountUpdateOnReset", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .prop(2, "CountFrames", f32b(frames))
            .prop(2, "RandomAddCountFrames", f32b(0.0))
            .spare(2, "CurrentFrame")
            .spare(2, "FinishFrame")
            .kid(stop, "NotFinish")
            .kid(done, "Finish"),
    )?;
    parallel(a, &format!("{seed} par"), FIRST_CHILD, &[limit, hold])
}

fn set_vertical_vel(a: &mut Ainb, seed: &str, vy: f32) -> Res<usize> {
    a.add_node(
        &Spec::node(SET_VEL, seed)
            .prop(1, "IsResetSpeedRateOnLeave", flag(true))
            .prop(1, "IsSetForwardSpeedZeroOnLeave", flag(true))
            .constant(4, "LinearVelocityMps", vec3b(0.0, vy, 0.0)),
    )
}

fn set_forward_speed_zero(a: &mut Ainb, seed: &str) -> Res<usize> {
    a.add_node(&Spec::node(SET_SPD, seed).idle(2, "SpeedMps", f32b(0.0)))
}

fn build_spin_update(a: &mut Ainb, seed: &str) -> Res<usize> {
    let fwd: usize = a.add_node(&Spec::query(GET_FWD, &format!("{seed} fwd")).out(4, "Vector"))?;
    let rot: usize = a.add_node(
        &Spec::query(ROT_Y, &format!("{seed} rot"))
            .constant(2, "Rad", f32b(SPIN_RAD))
            .linked(4, "Vector3f", fwd, 0)
            .out(4, "Vector3f"),
    )?;
    feed(a, fwd, rot, "Vector")?;
    let norm: usize = a.add_node(
        &Spec::query(NORM_VEC, &format!("{seed} norm"))
            .linked(4, "Vector3f", rot, 0)
            .spare(2, "Magnitude")
            .out(4, "Vector3f"),
    )?;
    feed(a, rot, norm, "Vector3f")?;
    let set: usize = a.add_node(
        &Spec::node(SET_FWD, &format!("{seed} set fwd"))
            .prop(1, "IsDirZeroWhenLeave", flag(false))
            .linked(4, "Vector", norm, 0),
    )?;
    feed(a, norm, set, "Vector3f")?;
    Ok(set)
}

fn build_phase_up(a: &mut Ainb, seed: &str, up_speed: f32) -> Res<usize> {
    let move_up: usize = set_vertical_vel(a, &format!("{seed} vel"), up_speed)?;
    let home: usize = a.add_node(
        &Spec::query(GET_HOME, &format!("{seed} home"))
            .out(4, "Position")
            .spare_ptr("Rotation", MAT33),
    )?;
    let pos: usize = a.add_node(&Spec::query(GET_POS, &format!("{seed} pos")).out(4, "Position"))?;
    let diff: usize = a.add_node(
        &Spec::query(SUB_VEC, &format!("{seed} diff"))
            .linked(4, "InputA", home, 0)
            .linked(4, "InputB", pos, 0)
            .out(4, "Result"),
    )?;
    feed(a, home, diff, "Position")?;
    feed(a, pos, diff, "Position")?;
    let elems: usize = a.add_node(
        &Spec::query(VEC_ELEMS, &format!("{seed} elems"))
            .linked(4, "Vector", diff, 0)
            .spare(2, "f32_X")
            .out(2, "f32_Y")
            .spare(2, "f32_Z"),
    )?;
    feed(a, diff, elems, "Result")?;
    let near_top: usize = a.add_node(
        &Spec::query(LE_F32, &format!("{seed} le"))
            .linked(2, "F32", elems, 1)
            .constant(2, "F32Base", f32b(UP_MARGIN_M))
            .out(1, "Bool"),
    )?;
    until(a, seed, UP_CAP_FRAMES, near_top, move_up)
}

fn build_phase_hover(a: &mut Ainb, seed: &str, wait_frames: i32, drop_radius: f32) -> Res<usize> {
    let hold_spd: usize = set_forward_speed_zero(a, &format!("{seed} stop spd"))?;
    let tgt: usize = a.add_node(
        &Spec::query(TARGET_ACTOR, &format!("{seed} target"))
            .idle(0, "TargetSlot", s32(0))
            .spare(0, "Affinity")
            .spare(1, "isForbidAttackPermission")
            .spare(1, "IsTargetInfoUpToDate")
            .out(1, "IsValidTargetInfo")
            .spare(2, "FrameTimeSinceLastUpdate")
            .spare(2, "FrameTimeSinceTargetSet")
            .spare(4, "LastUpdatedAttackPos")
            .spare(4, "LastUpdatedLinearVelocity")
            .spare(4, "LastUpdatedLookAtPos")
            .out(4, "LastUpdatedPos")
            .spare_ptr("ActorId", ACTOR_ID)
            .spare_ptr("LastUpdatedRot", MAT33)
            .spare_ptr("PerceptionEmitterID", U32_PTR)
            .spare_ptr("TransceiverID", U32_PTR),
    )?;
    let pos: usize = a.add_node(&Spec::query(GET_POS, &format!("{seed} pos")).out(4, "Position"))?;
    let dist_seed: String = format!("{seed} dist");
    let mut dist_sp: Spec = Spec::node(VEC_DIST, &dist_seed)
        .prop(1, "IsCalcSquareDistance", flag(false))
        .prop(1, "IsCalcXZDistance", flag(true))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .linked(4, "FromVector", tgt, 3)
        .linked(4, "ToVector", pos, 0)
        .out(2, "F32");
    dist_sp.role = QUERY;
    let dist: usize = a.add_node(&dist_sp)?;
    feed(a, tgt, dist, "LastUpdatedPos")?;
    feed(a, pos, dist, "Position")?;
    let in_rad: usize = a.add_node(
        &Spec::query(LE_F32, &format!("{seed} le"))
            .linked(2, "F32", dist, 0)
            .constant(2, "F32Base", f32b(drop_radius))
            .out(1, "Bool"),
    )?;
    let under: usize = a.add_node(
        &Spec::query(AND, &format!("{seed} under"))
            .linked(1, "ValueA", tgt, 2)
            .linked(1, "ValueB", in_rad, 0)
            .out(1, "Result"),
    )?;
    until(a, seed, wait_frames as f32, under, hold_spd)
}

fn build_phase_drop(a: &mut Ainb, seed: &str, drop_speed: f32) -> Res<usize> {
    let move_down: usize = set_vertical_vel(a, &format!("{seed} vel"), -drop_speed)?;
    let pos: usize = a.add_node(&Spec::query(GET_POS, &format!("{seed} pos")).out(4, "Position"))?;
    let wait_key: Vec<u8> = a.pool.add(DEFAULT_WAIT_POS_KEY).to_le_bytes().to_vec();
    let wait_pos: usize = a.add_node(
        &Spec::query(GET_VEC3, &format!("{seed} wait pos"))
            .prop(0, "BlackboardType", s32(1))
            .prop(3, "BlackboardKey", wait_key)
            .out(4, "Vector"),
    )?;
    let diff: usize = a.add_node(
        &Spec::query(SUB_VEC, &format!("{seed} diff"))
            .linked(4, "InputA", pos, 0)
            .linked(4, "InputB", wait_pos, 0)
            .out(4, "Result"),
    )?;
    feed(a, pos, diff, "Position")?;
    feed(a, wait_pos, diff, "Vector")?;
    let elems: usize = a.add_node(
        &Spec::query(VEC_ELEMS, &format!("{seed} elems"))
            .linked(4, "Vector", diff, 0)
            .spare(2, "f32_X")
            .out(2, "f32_Y")
            .spare(2, "f32_Z"),
    )?;
    feed(a, diff, elems, "Result")?;
    let at_bottom: usize = a.add_node(
        &Spec::query(LE_F32, &format!("{seed} le"))
            .linked(2, "F32", elems, 1)
            .constant(2, "F32Base", f32b(DOWN_MARGIN_M))
            .out(1, "Bool"),
    )?;
    until(a, seed, DOWN_CAP_FRAMES, at_bottom, move_down)
}

fn build_phase_finish(a: &mut Ainb, seed: &str) -> Res<usize> {
    let cmd: u32 = a.pool.add("BasicRollEnd_L");
    let empty: u32 = a.pool.add("");
    let end_as: usize = a.add_node(&build_play(&format!("{seed} end as"), cmd, empty, false))?;
    let stop_spd: usize = set_forward_speed_zero(a, &format!("{seed} stop spd"))?;
    parallel(a, &format!("{seed} par"), FIRST_CHILD, &[end_as, stop_spd])
}

fn build_fake_retreat(a: &mut Ainb, seed: &str, cfg: &Config) -> Res<usize> {
    let enter_clear: usize = set_bb_bool(a, &format!("{seed} enter clear"), SPIN_KEY, false)?;
    let enter_body: usize = set_bb_bool(a, &format!("{seed} enter body"), BLOCKED_BODY_KEY, true)?;
    let enter_as: usize = one_shot_as(a, &format!("{seed} enter as"), "BasicRoll_L")?;
    let enter: usize = parallel(a, &format!("{seed} enter"), ALL_CHILDREN, &[enter_clear, enter_body, enter_as])?;

    let p1: usize = build_phase_up(a, &format!("{seed} up"), cfg.up_speed)?;
    let p2: usize = build_phase_hover(a, &format!("{seed} hover"), cfg.wait_frames, cfg.drop_radius)?;
    let p3: usize = build_phase_drop(a, &format!("{seed} drop"), cfg.drop_speed)?;
    let p4: usize = build_phase_finish(a, &format!("{seed} finish"))?;
    let vertical: usize = seq_immediate(a, &format!("{seed} vertical"), &[p1, p2, p3, p4])?;
    let spin: usize = build_spin_update(a, &format!("{seed} spin"))?;
    let setup_atk: usize = a.add_node(
        &Spec::node(SETUP_ATK, &format!("{seed} setup atk"))
            .idle(0, "AttackDirection", s32(0))
            .constant(0, "AttackType", s32(9))
            .idle(0, "ExtraAttributes", s32(0))
            .idle(0, "ExtraDamage", s32(0))
            .idle(2, "DamageRate", f32b(1.0)),
    )?;
    let atk_key: Vec<u8> = a.pool.add("Attack").to_le_bytes().to_vec();
    let sweep: usize = a.add_node(
        &Spec::node(SWEEP_OUT, &format!("{seed} sweep"))
            .constant(3, "SweepOutKeyName", atk_key),
    )?;
    let update: usize = parallel(a, &format!("{seed} update"), FIRST_CHILD, &[vertical, spin, setup_atk, sweep])?;

    let reset_rate: usize = a.add_node(
        &Spec::node(SET_RATE, &format!("{seed} reset rate"))
            .idle(2, "ForwardSpeedRate", f32b(1.0))
            .idle(2, "SideSpeedRate", f32b(0.0))
            .idle(2, "VerticalSpeedRate", f32b(0.0)),
    )?;
    let leave_body: usize = set_bb_bool(a, &format!("{seed} leave body"), BLOCKED_BODY_KEY, false)?;
    let leave_clear: usize = set_bb_bool(a, &format!("{seed} leave clear"), SPIN_KEY, false)?;
    let leave: usize = parallel(a, &format!("{seed} leave"), ALL_CHILDREN, &[reset_rate, leave_body, leave_clear])?;

    a.add_node(
        &Spec::composite(SPLIT_TIMING, &format!("{seed} split"))
            .prop(0, "ChildStateSyncPolicy", s32(0))
            .kid(enter, "Enter")
            .kid(update, "Update")
            .kid(leave, "Leave"),
    )
}

fn clear_on_enter(a: &mut Ainb, cmd: &str, seed: &str) -> Res<()> {
    let orig: usize = a.cmd_root(cmd).ok_or(E::Format("skulltula_fake_retreat: missing action command"))?;
    let clear: usize = set_bb_bool(a, &format!("{seed} clear"), SPIN_KEY, false)?;
    let leave: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} leave")))?;
    let split: usize = a.add_node(
        &Spec::composite(SPLIT_TIMING, &format!("{seed} split"))
            .prop(0, "ChildStateSyncPolicy", s32(0))
            .kid(clear, "Enter")
            .kid(orig, "Update")
            .kid(leave, "Leave"),
    )?;
    set_command(a, cmd, split)
}

fn wrap_interrupt(a: &mut Ainb, cmd: &str, seed: &str, cfg: &Config) -> Res<()> {
    let orig: usize = a.cmd_root(cmd).ok_or(E::Format("skulltula_fake_retreat: missing interrupt command"))?;
    let retreat: usize = build_fake_retreat(a, &format!("{seed} retreat"), cfg)?;
    let spin_key: Vec<u8> = a.pool.add(SPIN_KEY).to_le_bytes().to_vec();
    let spin_seed: String = format!("{seed} spinning");
    let mut spin_sp: Spec = flag_query(&spin_seed, spin_key);
    for x in spin_sp.props.iter_mut().filter(|x| x.1 == "OutputOnlyOnEnter") {
        x.2 = flag(true);
    }
    let q_spin: usize = a.add_node(&spin_sp)?;
    let cond: usize = if cfg.chance < 100 {
        let q_roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), cfg.chance))?;
        let and_seed: String = format!("{seed} and");
        let mut and_sp: Spec = Spec::query(AND, &and_seed)
            .linked(1, "ValueA", q_spin, 0)
            .linked(1, "ValueB", q_roll, 0)
            .out(1, "Result");
        for x in and_sp.props.iter_mut().filter(|x| x.1 == "OutputOnlyOnEnter") {
            x.2 = flag(true);
        }
        a.add_node(&and_sp)?
    } else {
        q_spin
    };
    let gate_seed: String = format!("{seed} gate");
    let mut gate_sp: Spec = hook::switch(&gate_seed, cond, retreat, orig);
    for x in gate_sp.props.iter_mut().filter(|x| x.1 == "IsNoSelectWhenChildBusy") {
        x.2 = flag(true);
    }
    let gate: usize = a.add_node(&gate_sp)?;
    set_command(a, cmd, gate)
}

fn patch_basic_attack(a: &mut Ainb, seed: &str) -> Res<()> {
    if a.els.len() <= SPIN_ENTER_EL || a.el_type(SPIN_ENTER_EL) != SIMULTANEOUS {
        return Err(E::Format("skulltula_fake_retreat: SkulltulaBasicAttack spin enter node mismatch"));
    }
    if a.el_type(SPIN_SEQ_EL) != crate::ainb::graft::SEQUENTIAL {
        return Err(E::Format("skulltula_fake_retreat: SkulltulaBasicAttack spin sequence node mismatch"));
    }
    let end_pos: usize = a.params[SPIN_SEQ_EL]
        .group(CHILDREN)
        .iter()
        .position(|p| p.a as usize == SPIN_END_EL)
        .ok_or(E::Format("skulltula_fake_retreat: SkulltulaBasicAttack lacks BasicRollEnd step"))?;
    let set_true: usize = set_bb_bool(a, &format!("{seed} spin on"), SPIN_KEY, true)?;
    let set_false: usize = set_bb_bool(a, &format!("{seed} spin off"), SPIN_KEY, false)?;
    let empty: u32 = a.pool.add("");
    let enter_at: usize = a.params[SPIN_ENTER_EL].group(CHILDREN).len();
    a.params[SPIN_ENTER_EL].add_plug(CHILDREN, enter_at, Plug { a: set_true as u32, b: empty, extra: Vec::new() })?;
    a.params[SPIN_SEQ_EL].add_plug(CHILDREN, end_pos, Plug { a: set_false as u32, b: empty, extra: Vec::new() })?;
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("skulltula_fake_retreat: SkulltulaBasicAttack audit failed: {}", bad.join("; "))));
    }
    Ok(())
}

fn build_web_slam(a: &mut Ainb, seed: &str, cfg: &WebSlamConfig<'_>) -> Res<usize> {
    let enter_body: usize = set_bb_bool(a, &format!("{seed} enter body"), BLOCKED_BODY_KEY, true)?;
    let enter_as: usize = one_shot_as(a, &format!("{seed} enter as"), "Wait")?;
    let enter: usize = parallel(a, &format!("{seed} enter"), ALL_CHILDREN, &[enter_body, enter_as])?;

    let p1: usize = build_phase_up(a, &format!("{seed} up"), cfg.up_speed)?;
    let hover_clk: usize = a.add_node(&counter(&format!("{seed} hover clk"), cfg.hover_frames as f32))?;
    let hover_spd: usize = set_forward_speed_zero(a, &format!("{seed} hover spd"))?;
    let p2: usize = a.add_node(&timed(&format!("{seed} hover"), &[hover_clk, hover_spd]))?;

    let slam_as: usize = one_shot_as(a, &format!("{seed} slam as"), "BasicRoll_L")?;
    let slam_drop: usize = build_phase_drop(a, &format!("{seed} drop"), cfg.drop_speed)?;
    let burst_clk: usize = a.add_node(&counter(&format!("{seed} burst clk"), cfg.spin_frames as f32))?;
    let burst_spd: usize = set_forward_speed_zero(a, &format!("{seed} burst spd"))?;
    let slam_burst: usize = a.add_node(&timed(&format!("{seed} burst"), &[burst_clk, burst_spd]))?;
    let slam_seq: usize = seq_immediate(a, &format!("{seed} slam seq"), &[slam_as, slam_drop, slam_burst])?;
    let spin: usize = build_spin_update(a, &format!("{seed} spin"))?;
    let setup_atk: usize = a.add_node(
        &Spec::node(SETUP_ATK, &format!("{seed} setup atk"))
            .idle(0, "AttackDirection", s32(0))
            .constant(0, "AttackType", s32(9))
            .idle(0, "ExtraAttributes", s32(0))
            .idle(0, "ExtraDamage", s32(0))
            .idle(2, "DamageRate", f32b(1.0)),
    )?;
    let atk_key: Vec<u8> = a.pool.add("Attack").to_le_bytes().to_vec();
    let sweep: usize = a.add_node(
        &Spec::node(SWEEP_OUT, &format!("{seed} sweep"))
            .constant(3, "SweepOutKeyName", atk_key),
    )?;
    let p3: usize = parallel(a, &format!("{seed} slam"), FIRST_CHILD, &[slam_seq, spin, setup_atk, sweep])?;
    let p4: usize = build_phase_finish(a, &format!("{seed} finish"))?;
    let update: usize = seq_immediate(a, &format!("{seed} update"), &[p1, p2, p3, p4])?;

    let reset_rate: usize = a.add_node(
        &Spec::node(SET_RATE, &format!("{seed} reset rate"))
            .idle(2, "ForwardSpeedRate", f32b(1.0))
            .idle(2, "SideSpeedRate", f32b(0.0))
            .idle(2, "VerticalSpeedRate", f32b(0.0)),
    )?;
    let leave_body: usize = set_bb_bool(a, &format!("{seed} leave body"), BLOCKED_BODY_KEY, false)?;
    let leave: usize = parallel(a, &format!("{seed} leave"), ALL_CHILDREN, &[reset_rate, leave_body])?;

    a.add_node(
        &Spec::composite(SPLIT_TIMING, &format!("{seed} split"))
            .prop(0, "ChildStateSyncPolicy", s32(0))
            .kid(enter, "Enter")
            .kid(update, "Update")
            .kid(leave, "Leave"),
    )
}

pub(super) fn apply_web_slam(es: &[Entry], n: &Names, st: &mut State, at_idx: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: &str| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at_idx).at_card(WEB_SLAM_CARD.id);
    if n.base != "Enemy_Skulltula" && n.base != "Enemy_Skulltula_Truth" {
        return Err(refuse("skulltula_web_slam requires Enemy_Skulltula or Enemy_Skulltula_Truth").into());
    }
    let trigger: String = param_str(&WEB_SLAM_CARD, values, "trigger", at_idx)?;
    let variation: String = param_str(&WEB_SLAM_CARD, values, "variation", at_idx)?;
    let cfg: WebSlamConfig<'_> = WebSlamConfig {
        trigger: &trigger,
        variation: &variation,
        chance: param_s32(&WEB_SLAM_CARD, values, "chance", at_idx)?,
        up_speed: param_f32(&WEB_SLAM_CARD, values, "up_speed", at_idx)?,
        hover_frames: param_s32(&WEB_SLAM_CARD, values, "hover_frames", at_idx)?,
        drop_speed: param_f32(&WEB_SLAM_CARD, values, "drop_speed", at_idx)?,
        spin_frames: param_s32(&WEB_SLAM_CARD, values, "spin_frames", at_idx)?,
    };
    if cfg.trigger.is_empty() || cfg.variation.is_empty() || cfg.variation.contains(':') {
        return Err(refuse("trigger and variation must be non-empty and variation cannot contain ':'").into());
    }
    let cmd_name: String = format!("{}:{}", cfg.trigger, cfg.variation);
    if !valid_command_name(&cmd_name) {
        return Err(refuse("invalid web slam command name").into());
    }
    if !(0..=100).contains(&cfg.chance) {
        return Err(refuse("chance must be 0 to 100").into());
    }
    if !(0.5..=40.0).contains(&cfg.up_speed) || !(1.0..=60.0).contains(&cfg.drop_speed) {
        return Err(refuse("up_speed must be 0.5 to 40.0 and drop_speed must be 1.0 to 60.0").into());
    }
    if !(1..=180).contains(&cfg.hover_frames) || !(1..=180).contains(&cfg.spin_frames) {
        return Err(refuse("hover_frames and spin_frames must be 1 to 180").into());
    }
    if cfg.chance == 0 {
        return Ok(());
    }
    let seed: String = format!("{} web_slam {}", n.enemy, cfg.variation);
    let root_new: String = st.ensure_ainb(es, n, ACTION_ROOT_PATH)?;
    if let Some((_, a)) = st.ainbs.get_mut(ACTION_ROOT_PATH) {
        if a.cmd_root(cfg.trigger).is_none() {
            return Err(refuse("trigger command not found in action root").into());
        }
        let node: usize = build_web_slam(a, &seed, &cfg)?;
        add_command(a, &cmd_name, node, &seed)?;
        dispatch_in_root(a, cfg.trigger, &format!("{seed} dispatch"), &[node], cfg.chance)?;
        let bad: Vec<String> = audit(a);
        if !bad.is_empty() {
            return Err(E::Msg(format!("skulltula_web_slam: action root audit failed: {}", bad.join("; "))).into());
        }
    }
    st.repoint_ainb(es, n, ACTION_ROOT_PATH, &root_new, &mut BS::new())?;
    Ok(())
}

pub(super) fn apply(es: &[Entry], n: &Names, st: &mut State, at_idx: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: &str| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at_idx).at_card(CARD.id);
    if n.base != "Enemy_Skulltula" && n.base != "Enemy_Skulltula_Truth" {
        return Err(refuse("skulltula_fake_retreat requires Enemy_Skulltula or Enemy_Skulltula_Truth").into());
    }
    let cfg: Config = Config {
        chance: param_s32(&CARD, values, "chance", at_idx)?,
        up_speed: param_f32(&CARD, values, "up_speed", at_idx)?,
        wait_frames: param_s32(&CARD, values, "wait_frames", at_idx)?,
        drop_radius: param_f32(&CARD, values, "drop_radius", at_idx)?,
        drop_speed: param_f32(&CARD, values, "drop_speed", at_idx)?,
        on_damage: param_bool(&CARD, values, "on_damage", at_idx)?,
    };
    if !(0..=100).contains(&cfg.chance) {
        return Err(refuse("chance must be 0 to 100").into());
    }
    if !(0.5..=40.0).contains(&cfg.up_speed) || !(1.0..=60.0).contains(&cfg.drop_speed) {
        return Err(refuse("up_speed must be 0.5 to 40.0 and drop_speed must be 1.0 to 60.0").into());
    }
    if !(1..=1200).contains(&cfg.wait_frames) || !(0.25..=20.0).contains(&cfg.drop_radius) {
        return Err(refuse("wait_frames must be 1 to 1200 and drop_radius must be 0.25 to 20.0").into());
    }
    if cfg.chance == 0 {
        return Ok(());
    }

    let tbl_old: String = wire_bb_table_prefer(es, n, st, Some(BB_TABLE_PATH), at_idx)?;
    let (_, bb_by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("skulltula_fake_retreat: blackboard table missing"))?;
    let bools: &mut Vec<Nd> = bb_by
        .root
        .get_mut("BlackboardParamBoolArray")
        .and_then(Nd::as_arr_mut)
        .ok_or(E::Format("skulltula_fake_retreat: blackboard table has no bool list"))?;
    if !bools.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(SPIN_KEY)) {
        bools.push(state_row(SPIN_KEY, false));
    }

    let iseq_new: String = st.ensure_byml(es, INTERRUPT_SEQ_PATH, n.new(INTERRUPT_SEQ_PATH))?;
    if let Some((_, iseq_by)) = st.bymls.get_mut(INTERRUPT_SEQ_PATH)
        && let Some(inner) = iseq_by.root.get_mut("InterruptSeqParam")
    {
        inner.set("OverrideASEventGrdReactSettings", Nd::Arr(Vec::new()));
    }
    if let Some(sched) = st.ensure_sched(es, n)?
        && let Some((_, sby)) = st.bymls.get_mut(&sched)
    {
        sby.root.set("InterruptSeqParam", Nd::Str(pk::work(&iseq_new)));
    }

    let seed: String = format!("{} fake_retreat", n.enemy);
    let basic_new: String = st.ensure_ainb(es, n, BASIC_ATTACK_PATH)?;
    if let Some((_, a)) = st.ainbs.get_mut(BASIC_ATTACK_PATH) {
        patch_basic_attack(a, &seed)?;
    }
    st.repoint_ainb(es, n, BASIC_ATTACK_PATH, &basic_new, &mut BS::new())?;

    let root_new: String = st.ensure_ainb(es, n, ACTION_ROOT_PATH)?;
    if let Some((_, a)) = st.ainbs.get_mut(ACTION_ROOT_PATH) {
        clear_on_enter(a, "LockOnWait", &format!("{seed} lock_on_wait"))?;
        clear_on_enter(a, "Wait", &format!("{seed} wait"))?;
        wrap_interrupt(a, "InterruptGuard", &format!("{seed} guard"), &cfg)?;
        if cfg.on_damage {
            wrap_interrupt(a, "InterruptSmallHit", &format!("{seed} small_hit"), &cfg)?;
        }
        let bad: Vec<String> = audit(a);
        if !bad.is_empty() {
            return Err(E::Msg(format!("skulltula_fake_retreat: action root audit failed: {}", bad.join("; "))).into());
        }
    }
    st.repoint_ainb(es, n, ACTION_ROOT_PATH, &root_new, &mut BS::new())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{Layers, Recipe};

    fn romfs() -> Option<Romfs> {
        let dir: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if dir.is_dir() { Romfs::open(&dir).ok() } else { None }
    }

    fn kid(a: &Ainb, i: usize, label: &str) -> usize {
        a.params[i].group(CHILDREN).iter().find(|p| a.pool.get(p.b) == Some(label)).unwrap().a as usize
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(CHILDREN).iter().map(|p| p.a as usize).collect()
    }

    fn check_phases(a: &Ainb, split: usize, at: &str) {
        let update: usize = kid(a, split, "Update");
        assert_eq!((a.el_type(update), a.prop_s32(update, "ResultPolicy")), (SIMULTANEOUS, Some(FIRST_CHILD)), "{at}");
        let vertical: usize = kids(a, update)[0];
        assert_eq!(a.el_type(vertical), crate::ainb::graft::SEQUENTIAL, "{at}");
        let phases: Vec<usize> = kids(a, vertical);
        assert_eq!(phases.len(), 4, "{at}");
        for (i, (frames, hold)) in [(22.0, SET_VEL), (180.0, SET_SPD), (22.0, SET_VEL)].into_iter().enumerate() {
            let p: usize = phases[i];
            assert_eq!(a.el_type(p), SIMULTANEOUS, "{at} phase {i}");
            assert_eq!((a.prop_s32(p, "EndPolicy"), a.prop_s32(p, "ResultPolicy")), (Some(0), Some(FIRST_CHILD)), "{at} phase {i}");
            let steps: Vec<usize> = kids(a, p);
            assert_eq!(steps.iter().map(|&s| a.el_name(s)).collect::<Vec<_>>(), [TIMER, hold], "{at} phase {i}");
            let limit: usize = steps[0];
            assert_eq!(a.prop_f32(limit, "CountFrames"), Some(frames), "{at} phase {i}");
            let stop: usize = kid(a, limit, "NotFinish");
            assert_eq!(a.el_name(stop), FORCE, "{at} phase {i}");
            assert_eq!((a.prop_s32(stop, "FalseResult"), a.prop_s32(stop, "TrueResult")), (Some(0), Some(2)), "{at} phase {i}");
            assert_eq!(a.el_name(kid(a, limit, "Finish")), SUCCESS, "{at} phase {i}");
        }
    }

    #[test]
    fn feat_skulltula_enhanced_recipe_builds_cleanly() {
        let Some(mut rf) = romfs() else { return };
        for enemy in ["Enemy_Skulltula", "Enemy_Skulltula_Truth"] {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(enemy)).unwrap()).unwrap();
            let raw: String = std::fs::read_to_string(
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/behaviors/{enemy}.json")),
            )
            .unwrap();
            let parsed: Recipe = crate::fight::recipe::parse(&raw).unwrap();

            let off: Recipe = Layers::enhanced(false).resolve(&parsed).unwrap();
            assert!(off.changes.is_empty(), "{enemy}");
            let plain: Applied = apply_recipe(&es, &off, &mut rf).unwrap();
            assert!(plain.own.is_empty(), "{enemy} off wrote {:?}", plain.own);
            assert_eq!(plain.entries.len(), es.len(), "{enemy}");
            for (x, y) in plain.entries.iter().zip(&es) {
                assert!(x.name == y.name && x.data == y.data, "{enemy} off changed {}", y.name);
            }

            let on: Recipe = Layers::enhanced(true).resolve(&parsed).unwrap();
            let ap: Applied = apply_recipe(&es, &on, &mut rf).unwrap();
            for p in ap.own.iter().filter(|p| p.ends_with(".ainb")) {
                let g: Ainb = Ainb::parse(&find_entry(&ap.entries, p).unwrap().data).unwrap();
                assert!(audit(&g).is_empty(), "{enemy} {p} audit: {:?}", audit(&g));
            }

            let bb_path: &String = ap.own.iter().find(|p| p.contains("BlackboardParamTable")).unwrap();
            let bb_by: By = By::parse(&find_entry(&ap.entries, bb_path).unwrap().data).unwrap();
            let bools: &[Nd] = bb_by.root.get("BlackboardParamBoolArray").and_then(Nd::as_arr).unwrap();
            assert!(bools.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(SPIN_KEY)), "{enemy} missing {SPIN_KEY}");

            let iseq_path: &String = ap.own.iter().find(|p| p.contains("InterruptSeqParam")).unwrap();
            let iseq_by: By = By::parse(&find_entry(&ap.entries, iseq_path).unwrap().data).unwrap();
            assert_eq!(
                iseq_by.root.get("InterruptSeqParam").and_then(|n| n.get("OverrideASEventGrdReactSettings")),
                Some(&Nd::Arr(Vec::new())),
                "{enemy}"
            );

            let basic_path: &String = ap.own.iter().find(|p| p.contains("SkulltulaBasicAttack") && p.ends_with(".ainb")).unwrap();
            let basic: Ainb = Ainb::parse(&find_entry(&ap.entries, basic_path).unwrap().data).unwrap();
            assert_eq!(
                basic.find_els(SET_BOOL).into_iter().filter(|&i| basic.prop_str(i, "BlackboardKey") == Some(SPIN_KEY)).count(),
                2,
                "{enemy}"
            );

            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let action: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            let vanilla_action: Ainb = Ainb::parse(&find_entry(&es, ACTION_ROOT_PATH).unwrap().data).unwrap();
            assert!(ap.extra_packs.is_empty(), "{enemy} unexpected extra projectile packs");
            assert!(action.cmd_root("BasicAttack:SilkOrb").is_none(), "{enemy} unexpected BasicAttack:SilkOrb");
            let slam_root: usize = action.cmd_root("BasicAttack:WebSlam").unwrap();
            assert_eq!(action.el_type(slam_root), SPLIT_TIMING, "{enemy} WebSlam");
            assert_ne!(action.cmd_root("BasicAttack").unwrap(), vanilla_action.cmd_root("BasicAttack").unwrap(), "{enemy} BasicAttack dispatch");
            for cmd in ["InterruptGuard", "InterruptSmallHit"] {
                let orig: usize = vanilla_action.cmd_root(cmd).unwrap();
                let root: usize = action.cmd_root(cmd).unwrap();
                assert_ne!(root, orig, "{enemy} {cmd} was not wrapped");
                assert_eq!(action.el_type(root), hook::SWITCH, "{enemy} {cmd}");
                let kids: Vec<usize> = action.params[root].group(CHILDREN).iter().map(|p| p.a as usize).collect();
                assert_eq!(kids.len(), 2, "{enemy} {cmd}");
                assert_eq!(action.el_type(kids[0]), SPLIT_TIMING, "{enemy} {cmd}");
                assert_eq!(kids[1], orig, "{enemy} {cmd}");
                check_phases(&action, kids[0], &format!("{enemy} {cmd}"));
            }
            for cmd in ["LockOnWait", "Wait"] {
                let root: usize = action.cmd_root(cmd).unwrap();
                assert_eq!(action.el_type(root), SPLIT_TIMING, "{enemy} {cmd}");
            }
        }
    }
}
