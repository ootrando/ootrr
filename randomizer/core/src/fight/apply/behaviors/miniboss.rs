use std::collections::BTreeSet as BS;

use super::{
    bb_row, ensure_bsa_slot_ainb, param_bool, param_f32, param_str, BehaviorCardDef, ParamDef, ParamDefault,
};
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::graft::{root, SEQUENTIAL, SIMULTANEOUS};
use crate::ainb::{Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::{kit, pack as pk, readback as rb};
use crate::difficulty::hook::{self, flag};
use crate::difficulty::hurt::{EXTERNAL, RATES};
use crate::error::{Error as E, Res};
use crate::fight::apply::{find as find_entry, ref_str_opt, refd_opt, resolve_graph, resolve_ref, Fail, Names, State, AI_DIR, AI_INFO_REF, BB_TABLE, FIGHT, SEQ};
use crate::fight::cards::{Tried, Type, Unit};
use crate::fight::recipe::{Graph, Kind, Refusal};
use crate::json::Json as J;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::sarc::Entry;

const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const FORCE_POS: &str = "ExecuteActorForceSetPos";
const OR_QUERY: &str = "QueryLogicalDisjunction";
const DUMMY: &str = "ExecuteGenericDummyAction";
const LINKED_MASK: u32 = 0x3fff_ffff;
const HOME_VALID_PLUG: i16 = 1;
const BOOL_INSZ: usize = 16;
const PTR_OUTSZ: usize = 8;

const BRAIN_KEY: &str = "BrainAinPath";

const BOOL_ARR: &str = "BlackboardParamBoolArray";
const BB_KEY: &str = "BBKey";
const INIT_VAL: &str = "InitVal";
const BB_PROP: &str = "BlackboardKey";

const SET_F32: &str = "ExecuteBlackboardSetF32";
const MUL_VEC: &str = "QueryMathMulF32AndVector3f";
const ADD_VEC: &str = "QueryMathAddVector3f";
const SET_HOME: &str = "OneShotSetActorHomePosAndRot";
const MATRIX_CLASS: &str = "const sead::Matrix33f";

const WALL_HIT: &str = "QueryPhysicsCctCheckWallHit";
const RAND_F32: &str = "QueryMathRandomF32";
const COUNTER: &str = "ExecuteGenericCounter";
const RESULT_NONE: &str = "ExecuteGenericSetResultNone";
const INVOKE_ACTION: &str = "ExecuteBSAInvokeActionVerbWithArgs";
const SET_ACTION: &str = "ExecuteBSASetActionVerb";
const SET_BOOL: &str = "ExecuteBlackboardSetBool";
const MOVE_RADIUS_KEY: &str = "Enemy_MiddleBoss_BigOcto_MoveRadius";
const IS_TURN_KEY: &str = "IsTurn";
const BOOL_SELECTOR: u16 = 7;

const F32_ARR: &str = "BlackboardParamF32Array";
const RUN: &str = "run";
const F32_KIND: usize = 2;
const VEC3_KIND: usize = 4;
const CALC_CIRCLE: &str = "QueryBigOctoCalcCircle";
const SET_FORWARD: &str = "ExecutePhysicsSetForwardDir";
const NORMALIZE: &str = "QueryMathNormalizeVector";
const SUB_VEC: &str = "QueryMathSubVector3f";
const VEC_DIST: &str = "QueryMathCalcVectorDistance";
const SUB_F32: &str = "QueryMathSubF32";
const CLAMP_F32: &str = "QueryMathClampF32";
const CHASE_F32: &str = "QueryMathChaseF32ToF32";
const GET_F32: &str = "QueryBlackboardGetF32";
const FORCE_RESULT: &str = "SelectorGenericForceResult";
const FRONT_DOT: &str = "QueryActorGetDotForwardAndDirToTarget";
const LESS_EQUAL: &str = "SelectorMathLessOrEqualF32";
const DIST_OUT: i16 = 0;
const DOT_OUT: i16 = 1;

const DMG_EXT_KEY: &str = "DamageCalculatorExtensionType";
const GRD_EXT_KEY: &str = "GuardCalculatorExtensionType";
const EXT_BIG_OCTO: u32 = 3_979_293_837;
const EXT_NONE: u32 = 3_069_107_721;
const HOOKSHOT_HASH: u32 = 3_010_012_571;
const ARROW_HASH: u32 = 1_499_870_550;
const HAMMER_HASH: u32 = 85_358_548;
const INTERRUPT_BOOMERANG: u32 = 4_066_352_561;
const HEADSHOT_CALC_SPHERE: u32 = 957_022_509;
const CELL_LIST: &str = "CellList";
const CELL_TYPE: &str = "game__life__ExternalDamageReactionTableCell";
const ACTION_VERB: &str = "ActionVerb";
const REACT_CELLS: [&str; 10] = [
    "Arrow___Moderate",
    "Arrow___None",
    "Arrow___Smash",
    "Arrow___Strong",
    "Arrow___Weak",
    "Hookshot___Moderate",
    "Hookshot___None",
    "Hookshot___Smash",
    "Hookshot___Strong",
    "Hookshot___Weak",
];

pub const ANUBIS_HOME_SYMMETRY_PARAMS: &[ParamDef] = &[
    ParamDef { key: "center_name", title: "Center Anchor Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Center"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "home_link", title: "Home Link Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("HomePos"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "symmetry_plug", title: "Symmetry Logic Plug", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PointSymmetryMoving"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "skip_initial_warp", title: "Skip Spawn Force-Pos Warp", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const REROUTE_BRAIN_PARAMS: &[ParamDef] = &[
    ParamDef { key: "brain_ain_path", title: "Brain AIN Path", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Work/AI/Root/Enemy_Lizalfos.brain.root.ain"), tried: Tried::Yes, choices: &[], note: "" },
];

pub const SKIP_INTRO_WAIT_PARAMS: &[ParamDef] = &[
    ParamDef {
        key: "bb_keys",
        title: "Blackboard Bool Keys",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str("Enemy_MiddleBoss_BigOcto_BattleStartJump,Enemy_MiddleBoss_BigOcto_BattleStartWait"),
        tried: Tried::Yes,
        choices: &[],
        note: "",
    },
    ParamDef { key: "init_val", title: "Initial Bool Value", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const ORBIT_HOME_CENTER_PARAMS: &[ParamDef] = &[
    ParamDef { key: "orbit_radius", title: "Orbit Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "move_radius_key", title: "Move Radius Blackboard Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_MiddleBoss_BigOcto_MoveRadius"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ray_cast_dist", title: "Ground Raycast Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "is_raycast_ground", title: "Raycast To Ground", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "set_home_pos", title: "Set Offset Home Position", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const WALL_ORBIT_REVERSAL_PARAMS: &[ParamDef] = &[
    ParamDef { key: "wall_angle_deg", title: "Wall Angle Threshold", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(70.0), tried: Tried::Yes, choices: &[], note: "Minimum wall contact angle to trigger orbit reversal." },
    ParamDef { key: "cooldown_frames", title: "Reversal Cooldown", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(120.0), tried: Tried::Yes, choices: &[], note: "Frames before another wall hit can reverse orbit direction." },
    ParamDef { key: "min_radius", title: "Min Random Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::Yes, choices: &[], note: "Lower bound for the randomized radius after hitting a wall." },
    ParamDef { key: "max_radius", title: "Max Random Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "Upper bound for the randomized radius after hitting a wall." },
    ParamDef { key: "radius_target_key", title: "Radius Target Blackboard Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Key a Donut Orbit card ramps toward. Empty writes MoveRadius directly." },
    ParamDef { key: "front_angle_deg", title: "Front Turn Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(50.0), tried: Tried::No, choices: &[], note: "Turn around when Link is within this angle of straight ahead." },
    ParamDef { key: "front_dist", title: "Front Turn Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::No, choices: &[], note: "Turn around when Link is in front and this close. 0 turns it off." },
    ParamDef { key: "front_cooldown_frames", title: "Front Turn Cooldown", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(180.0), tried: Tried::No, choices: &[], note: "Frames of walking before Link in front can cause a turn." },
];

pub const DONUT_ORBIT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "radius_target_key", title: "Radius Target Blackboard Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_C_BigOcto_RadiusTarget"), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "init_radius", title: "First Radius Target", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "min_radius", title: "Min Random Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "max_radius", title: "Max Random Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(4.5), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "retarget_frames", title: "Retarget Time", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(240.0), tried: Tried::No, choices: &[], note: "Shortest time between two random radius targets." },
    ParamDef { key: "retarget_random_frames", title: "Retarget Random Extra", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(180.0), tried: Tried::No, choices: &[], note: "Longest random time added to Retarget Time." },
    ParamDef { key: "radius_step", title: "Radius Step Per Frame", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.03), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "max_steer", title: "Max Outward Steer", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.6), tried: Tried::No, choices: &[], note: "Largest outward pull mixed into the walk direction while inside the circle." },
];

pub const DAMAGE_GUARD_TUNING_PARAMS: &[ParamDef] = &[
    ParamDef {
        key: "damage_ext",
        title: "Damage Calculator Extension",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str(""),
        tried: Tried::Yes,
        choices: &[
            ParamDefault::Str(""),
            ParamDefault::Str("None"),
            ParamDefault::Str("EnemyCommon"),
            ParamDefault::Str("BossCommon"),
            ParamDefault::Str("BigOcto"),
        ],
        note: "Overrides DamageCalculatorExtensionType in DamageParameters (empty keeps vanilla).",
    },
    ParamDef {
        key: "guard_ext",
        title: "Guard Calculator Extension",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str(""),
        tried: Tried::Yes,
        choices: &[
            ParamDefault::Str(""),
            ParamDefault::Str("None"),
            ParamDefault::Str("EnemyCommon"),
            ParamDefault::Str("BigOcto"),
        ],
        note: "Overrides GuardCalculatorExtensionType in DamageParameters (empty keeps vanilla).",
    },
    ParamDef {
        key: "min_stun_rate",
        title: "Min Stun Weapon Rate",
        unit: Unit::Ratio,
        ty: Type::F32,
        default: ParamDefault::F32(0.0),
        tried: Tried::Yes,
        choices: &[],
        note: "Minimum DamageRates floor for Hookshot, Arrow, and Hammer (> 0 raises lower rates).",
    },
    ParamDef {
        key: "stun_rate",
        title: "Exact Stun Weapon Rate",
        unit: Unit::Ratio,
        ty: Type::F32,
        default: ParamDefault::F32(0.0),
        tried: Tried::Yes,
        choices: &[],
        note: "Exact DamageRates value for Hookshot and Arrow (> 0 overrides vanilla rate without changing Hammer).",
    },
    ParamDef {
        key: "weak_bone",
        title: "Weak Point Bone Name",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str(""),
        tried: Tried::Yes,
        choices: &[],
        note: "Enables IsHeadshotOnlyDamage and adds a HeadshotDamageParameters entry targeting this bone.",
    },
    ParamDef {
        key: "weak_radius",
        title: "Weak Point Bone Radius",
        unit: Unit::M,
        ty: Type::F32,
        default: ParamDefault::F32(1.0),
        tried: Tried::Yes,
        choices: &[],
        note: "Check and hit sphere radius around weak_bone when weak_bone is set.",
    },
    ParamDef {
        key: "remap_stun_reaction",
        title: "Remap Hookshot/Arrow To Boomerang Stun",
        unit: Unit::Text,
        ty: Type::Bool,
        default: ParamDefault::Bool(false),
        tried: Tried::Yes,
        choices: &[],
        note: "Clones ExternalDamageReactionTable and maps Hookshot/Arrow cells to InterruptBoomerang.",
    },
];

fn find_ref_by_links(a: &Ainb, link_name: &str, dst: &str) -> Vec<usize> {
    a.find_els(REF_QUERY)
        .into_iter()
        .filter(|i: &usize| a.in_str(*i, "LinkName") == Some(link_name) && a.in_str(*i, "LinkDstInstanceName") == Some(dst))
        .collect()
}

fn find_unique(a: &Ainb, name: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(name);
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("anubis_home_symmetry: brain lacks unique {name}"))),
    }
}

fn rd32(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(E::Format("anubis_home_symmetry: truncated ainb u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn ptr_outs(a: &Ainb, el: usize) -> Res<Vec<(String, String)>> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("anubis_home_symmetry: missing ref node params"))?;
    let start: usize = p.ioe[5][2] as usize;
    let count: usize = p.ioe[5][3] as usize;
    let mut out: Vec<(String, String)> = Vec::with_capacity(count);
    for idx in start..start + count {
        let base: usize = idx * PTR_OUTSZ;
        let nm: u32 = rd32(&a.outs[5], base)? & LINKED_MASK;
        let cl: u32 = rd32(&a.outs[5], base + 4)? & LINKED_MASK;
        out.push((a.s(nm).to_string(), a.s(cl).to_string()));
    }
    Ok(out)
}

fn relink_bool_inputs(a: &mut Ainb, old_src: usize, new_src: usize, new_plug: i16) -> Res<()> {
    let old_qp: u16 = a.query_pos(old_src).ok_or(E::Format("anubis_home_symmetry: source is not a query"))? as u16;
    let new_qp: u16 = a.query_pos(new_src).ok_or(E::Format("anubis_home_symmetry: disjunction is not a query"))? as u16;
    let mut touched: usize = 0;
    for reader in 0..new_src {
        let mut reader_hit: bool = false;
        for g in a.input_ids(reader, 1) {
            if a.input(1, g).is_some_and(|x| x.src == old_src as i16) {
                let off: usize = g * BOOL_INSZ;
                let slot: &mut [u8] = a.ins[1].get_mut(off + 4..off + 8).ok_or(E::Format("anubis_home_symmetry: input out of range"))?;
                slot[0..2].copy_from_slice(&(new_src as i16).to_le_bytes());
                slot[2..4].copy_from_slice(&new_plug.to_le_bytes());
                reader_hit = true;
            }
        }
        if !reader_hit {
            continue;
        }
        touched += 1;
        let n0: usize = a.params[reader].pl[0][0] as usize;
        for pl in a.params[reader].plugs.iter_mut().take(n0) {
            if pl.a == old_src as u32 {
                pl.a = new_src as u32;
            }
        }
        let el: &[u8] = &a.els[reader];
        let qb: usize = u16::from_le_bytes([el[0x24], el[0x25]]) as usize;
        let qc: usize = u16::from_le_bytes([el[0x26], el[0x27]]) as usize;
        for qi in qb..qb + qc {
            let qo: usize = qi * 4;
            let qslice: &mut [u8] = a.qids.get_mut(qo..qo + 2).ok_or(E::Format("anubis_home_symmetry: qids out of range"))?;
            if u16::from_le_bytes([qslice[0], qslice[1]]) == old_qp {
                qslice.copy_from_slice(&new_qp.to_le_bytes());
            }
        }
    }
    if touched != 1 {
        return Err(E::Format("anubis_home_symmetry: expected single reader per symmetry query"));
    }
    Ok(())
}

fn splice_or(a: &mut Ainb, sym: usize, home: usize, seed: &str) -> Res<()> {
    let spec: Spec = Spec::query(OR_QUERY, seed)
        .linked(1, "ValueA", sym, 0)
        .linked(1, "ValueB", home, HOME_VALID_PLUG)
        .out(1, "Result");
    let or_id: usize = a.add_node(&spec)?;
    relink_bool_inputs(a, sym, or_id, 0)
}

pub(super) fn own_brain(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize) -> Result<String, Fail> {
    let actor: String = pk::actor_file(&n.base);
    let ai_info: String = refd_opt(base_pack, &actor, &format!("Components/{AI_INFO_REF}"))
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no AIInfo", n.base)).at_change(at).at_card(def.id))?;
    let root_ref: String = ref_str_opt(base_pack, &ai_info, "RootAIRef")
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} AIInfo has no RootAIRef", n.base)).at_change(at).at_card(def.id))?;
    let file_part: &str = root_ref.rsplit('/').next().unwrap_or(&root_ref);
    let root_stem: &str = file_part.strip_suffix(".ain").or_else(|| file_part.strip_suffix(".ainb")).unwrap_or(file_part);
    let brain_old: String = format!("{AI_DIR}{root_stem}.ainb");
    let brain_new: String = st.ensure_ainb(base_pack, n, &brain_old)?;
    st.repoint_ainb(base_pack, n, &brain_old, &brain_new, &mut BS::new())?;
    Ok(brain_old)
}

pub(super) fn apply_anubis_home_symmetry(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let center_name: String = param_str(def, values, "center_name", at)?;
    let home_link: String = param_str(def, values, "home_link", at)?;
    let symmetry_plug: String = param_str(def, values, "symmetry_plug", at)?;
    let skip_warp: bool = param_bool(def, values, "skip_initial_warp", at)?;

    let brain_old: String = own_brain(def, base_pack, n, st, at)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&brain_old).ok_or(E::Format("anubis_home_symmetry: brain missing"))?;
    if !find_ref_by_links(a, &home_link, &center_name).is_empty() {
        return Ok(());
    }
    let center: usize = match find_ref_by_links(a, "Reference", &center_name).as_slice() {
        [one] => *one,
        _ => return Err(E::Msg(format!("anubis_home_symmetry: brain lacks unique Reference({center_name})")).into()),
    };
    let syms: Vec<usize> = a.find_els(LOGIC_BOOL).into_iter().filter(|i: &usize| a.in_str(*i, "PlugName") == Some(symmetry_plug.as_str())).collect();
    if syms.len() != 2 {
        return Err(E::Msg(format!("anubis_home_symmetry: expected two {symmetry_plug} queries")).into());
    }
    let ptrs: Vec<(String, String)> = ptr_outs(a, center)?;
    let dst_s: Vec<u8> = a.pool.add(&center_name).to_le_bytes().to_vec();
    let link_s: Vec<u8> = a.pool.add(&home_link).to_le_bytes().to_vec();
    let mut home_spec: Spec = Spec::query(REF_QUERY, "anubis er home anchor")
        .constant(3, "LinkDstInstanceName", dst_s)
        .constant(3, "LinkName", link_s)
        .spare(0, "TransceiverID")
        .spare(1, "IsValid")
        .out(1, "IsValidPreActor")
        .spare(1, "PreActorIsDisableDisplay")
        .spare(4, "LastAngularVelocity")
        .spare(4, "LastLinearVelocity")
        .spare(4, "Position")
        .spare(4, "PreActorPos")
        .spare(4, "PreActorRot")
        .spare(4, "Rotation");
    for (nm, cl) in &ptrs {
        home_spec = home_spec.spare_ptr(nm, cl);
    }
    let home: usize = a.add_node(&home_spec)?;
    for (idx, sym) in syms.into_iter().enumerate() {
        splice_or(a, sym, home, &format!("anubis er sym or {idx}"))?;
    }
    if skip_warp {
        let force_pos: usize = find_unique(a, FORCE_POS)?;
        let (par, slot): (usize, usize) = a.parent_of(force_pos)?;
        let noop: usize = a.add_node(&Spec::node(DUMMY, "anubis er skip warp noop"))?;
        let mut gate_spec: Spec = Spec::composite(hook::SWITCH, "anubis er skip warp")
            .prop(0, "CalculateTiming", vec![0; 4])
            .prop(1, "ChildFrameSync", hook::flag(false))
            .prop(1, "InputValue", hook::flag(false))
            .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
            .linked(1, "Input", home, HOME_VALID_PLUG)
            .kid(noop, "True")
            .kid(force_pos, "False");
        gate_spec.link_extra = 8;
        let gate: usize = a.add_node(&gate_spec)?;
        a.params[par].plugs[slot].a = gate as u32;
    }
    Ok(())
}

pub(super) fn apply_reroute_brain(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let brain_path: String = param_str(def, values, "brain_ain_path", at)?;
    let bsa_key: String = st
        .ensure_bsa(base_pack, n)?
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} has no BSAParam", n.base)).at_change(at).at_card(def.id))?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&bsa_key).ok_or(E::Format("reroute_brain: BSAParam missing"))?;
    if by.root.get(BRAIN_KEY).and_then(Nd::as_str).is_none() {
        return Err(E::Format("reroute_brain: BSAParam lacks BrainAinPath").into());
    }
    by.root.set(BRAIN_KEY, Nd::Str(brain_path));
    Ok(())
}

pub(super) fn apply_skip_intro_wait(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let raw_keys: String = param_str(def, values, "bb_keys", at)?;
    let init_val: bool = param_bool(def, values, "init_val", at)?;
    let keys: Vec<&str> = raw_keys.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    if keys.is_empty() {
        return Ok(());
    }
    let tbl_old: String = st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("skip_intro_wait: blackboard table missing"))?;
    let Nd::Map(root) = &mut by.root else {
        return Err(E::Format("skip_intro_wait: blackboard root is not a map").into());
    };
    let arr: &mut Nd = root
        .iter_mut()
        .find(|e| e.0 == BOOL_ARR)
        .map(|e| &mut e.1)
        .ok_or(E::Format("skip_intro_wait: blackboard lacks bool array"))?;
    let Nd::Arr(items) = arr else {
        return Err(E::Format("skip_intro_wait: blackboard bool array is not an array").into());
    };
    let mut hit: usize = 0;
    for item in items.iter_mut() {
        for key in &keys {
            if item.get(BB_KEY) == Some(&Nd::Str((*key).to_string())) {
                item.set(INIT_VAL, Nd::Bool(init_val));
                hit += 1;
            }
        }
    }
    if hit != keys.len() {
        return Err(E::Msg(format!("skip_intro_wait: matched {hit} of {} blackboard bool keys", keys.len())).into());
    }
    Ok(())
}

pub(super) fn apply_orbit_home_center(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let orbit_radius: f32 = param_f32(def, values, "orbit_radius", at)?;
    let move_radius_key: String = param_str(def, values, "move_radius_key", at)?;
    let ray_cast_dist: f32 = param_f32(def, values, "ray_cast_dist", at)?;
    let is_raycast_ground: bool = param_bool(def, values, "is_raycast_ground", at)?;
    let set_home_pos: bool = param_bool(def, values, "set_home_pos", at)?;

    let (brain_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, BRAIN_KEY, at, def.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&brain_key).ok_or(E::Format("orbit_home_center: brain missing"))?;
    let radius_setters: Vec<usize> = a
        .find_els(SET_F32)
        .into_iter()
        .filter(|&i| a.prop_str(i, "BlackboardKey") == Some(move_radius_key.as_str()) && a.find_in(i, 2, "F32").and_then(|g| a.input(2, g)).is_some_and(|x| x.src < 0))
        .collect();
    let [radius_node] = radius_setters.as_slice() else {
        return Err(E::Format("orbit_home_center: brain lacks unique constant MoveRadius setter").into());
    };
    a.force_f32(*radius_node, "F32", orbit_radius)?;
    let muls: Vec<usize> = a.find_els(MUL_VEC);
    let [mul_node] = muls.as_slice() else {
        return Err(E::Format("orbit_home_center: brain lacks unique offset multiplier").into());
    };
    a.force_f32(*mul_node, "F32", orbit_radius)?;
    if set_home_pos {
        let adds: Vec<usize> = a.find_els(ADD_VEC);
        let [add_node] = adds.as_slice() else {
            return Err(E::Format("orbit_home_center: brain lacks unique offset adder").into());
        };
        let refs: Vec<usize> = a.find_els(REF_QUERY);
        let [ref_node] = refs.as_slice() else {
            return Err(E::Format("orbit_home_center: brain lacks unique ReferenceStartPos query").into());
        };
        let sel: usize = (0..a.els.len())
            .find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|x| x.src == *ref_node as i16))
            .ok_or(E::Format("orbit_home_center: brain lacks ReferenceStartPos bool selector"))?;
        let false_branch: usize = a.params[sel]
            .group(2)
            .iter()
            .find(|p| a.pool.get(p.b) == Some("False"))
            .map(|p| p.a as usize)
            .ok_or(E::Format("orbit_home_center: bool selector lacks False branch"))?;
        let spec: Spec = Spec::node(SET_HOME, "ootrr big octo offset home")
            .prop(1, "ExecuteEveryFrame", vec![0; 4])
            .idle(1, "IsRayCastAndGround", u32::from(is_raycast_ground).to_le_bytes().to_vec())
            .idle(2, "RayCastDist", ray_cast_dist.to_le_bytes().to_vec())
            .linked(4, "Position", *add_node, 0)
            .idle_ptr("Rotation", MATRIX_CLASS);
        let set_home: usize = a.add_node(&spec)?;
        let empty: u32 = a.pool.add("");
        let pos: usize = a.params[false_branch].group(2).len();
        a.params[false_branch].add_plug(2, pos, Plug { a: set_home as u32, b: empty, extra: Vec::new() })?;
    }
    Ok(())
}

fn bytes(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn source(a: &Ainb, i: usize, k: usize, name: &str) -> Option<usize> {
    a.find_in(i, k, name).and_then(|g| a.input(k, g)).and_then(|x| usize::try_from(x.src).ok())
}

fn get_f32(a: &mut Ainb, seed: &str, key: &str) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(&Spec::query(GET_F32, seed).prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec()).prop(3, BB_PROP, k).out(F32_KIND, "F32"))
}

fn set_f32(a: &mut Ainb, seed: &str, key: &str, src: usize, at: i16) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_F32, seed)
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", flag(false))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, BB_PROP, k)
            .linked(F32_KIND, "F32", src, at),
    )
}

fn set_turn(a: &mut Ainb, seed: &str, v: bool) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(IS_TURN_KEY).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_BOOL, seed)
            .prop(0, "BlackboardType", 0i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", flag(false))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, BB_PROP, k)
            .constant(1, "Bool", flag(v)),
    )
}

fn random_f32(a: &mut Ainb, seed: &str, min: f32, max: f32) -> Res<usize> {
    a.add_node(&Spec::query(RAND_F32, seed).constant(F32_KIND, "Max", bytes(max)).constant(F32_KIND, "Min", bytes(min)).out(F32_KIND, "Output"))
}

fn counter(a: &mut Ainb, seed: &str, frames: f32, random: f32) -> Res<usize> {
    a.add_node(
        &Spec::node(COUNTER, seed)
            .prop(0, "ResultBeforeFinish", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultOnFinish", 2i32.to_le_bytes().to_vec())
            .prop(2, "BaseFrameTime", bytes(frames))
            .prop(2, "RandomTimeMax", bytes(random))
            .spare(F32_KIND, "ElapsedFrameTime")
            .spare(F32_KIND, "PercentComplete")
            .spare(F32_KIND, "RemainingFrameTime"),
    )
}

fn sequence(a: &mut Ainb, seed: &str, looped: bool, next_in_frame: bool, kids: [usize; 2]) -> Res<usize> {
    a.add_node(
        &Spec::composite(SEQUENTIAL, seed)
            .prop(0, "BusyPolicy", 0i32.to_le_bytes().to_vec())
            .prop(0, "NumLoop", 0i32.to_le_bytes().to_vec())
            .prop(0, "PlayPolicy", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultPolicy", 0i32.to_le_bytes().to_vec())
            .prop(1, "IsDelayJudge", flag(false))
            .prop(1, "IsLoop", flag(looped))
            .prop(1, "IsUpdateNextInFrame", flag(next_in_frame))
            .kid(kids[0], "")
            .kid(kids[1], ""),
    )
}

fn watch_front(a: &mut Ainb, run_node: usize, angle: f32, dist: f32, cooldown: f32) -> Res<usize> {
    let target: usize = source(a, run_node, VEC3_KIND, "TargetPos").ok_or(E::Format("wall_orbit_reversal: walk node lacks a linked TargetPos"))?;
    let target_out: i16 = a.read_out(target, VEC3_KIND, "LastUpdatedPos")?;
    let mut front_spec: Spec = Spec::node(FRONT_DOT, "ootrr big octo front dot");
    front_spec.role = QUERY;
    let front: usize = a.add_node(
        &front_spec
            .prop(1, "CalcOnXZPlane", flag(true))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .linked(VEC3_KIND, "TargetPos", target, target_out)
            .out(F32_KIND, "DistanceToTarget")
            .out(F32_KIND, "Dot"),
    )?;
    let turn: usize = set_turn(a, "ootrr big octo front turn", true)?;
    let noop: usize = a.add_node(&Spec::node(RESULT_NONE, "ootrr big octo front wait"))?;
    let near: usize = a.add_node(
        &Spec::node(LESS_EQUAL, "ootrr big octo front near")
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .linked(F32_KIND, "F32", front, DIST_OUT)
            .constant(F32_KIND, "F32Base", bytes(dist))
            .kid(turn, "if_true")
            .kid(noop, "if_false"),
    )?;
    let cone: usize = a.add_node(
        &Spec::node(LESS_EQUAL, "ootrr big octo front cone")
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .constant(F32_KIND, "F32", bytes(angle.to_radians().cos()))
            .linked(F32_KIND, "F32Base", front, DOT_OUT)
            .kid(near, "if_true")
            .kid(noop, "if_false"),
    )?;
    let wait: usize = counter(a, "ootrr big octo front cooldown", cooldown, 0.0)?;
    sequence(a, "ootrr big octo watch front", false, true, [wait, cone])
}

fn steer_outward(a: &mut Ainb, radius: usize, max_steer: f32) -> Res<()> {
    let circles: Vec<usize> = a.find_els(CALC_CIRCLE);
    if circles.len() != 2 {
        return Err(E::Format("donut_orbit: run module lacks its two circle queries"));
    }
    let home: usize = source(a, circles[0], VEC3_KIND, "CenterPos").ok_or(E::Format("donut_orbit: circle query lacks a linked CenterPos"))?;
    let (outward, offset): (usize, usize) = a
        .find_els(NORMALIZE)
        .into_iter()
        .find_map(|i| source(a, i, VEC3_KIND, "Vector3f").filter(|&s| a.el_name(s) == SUB_VEC).map(|s| (i, s)))
        .ok_or(E::Format("donut_orbit: run module lacks its outward vector"))?;
    let here: usize = source(a, offset, VEC3_KIND, "InputA").ok_or(E::Format("donut_orbit: outward vector lacks a linked position"))?;
    let home_out: i16 = a.read_out(home, VEC3_KIND, "HomePosition")?;
    let here_out: i16 = a.read_out(here, VEC3_KIND, "Position")?;
    let outward_out: i16 = a.read_out(outward, VEC3_KIND, "Vector3f")?;
    let mut dist_spec: Spec = Spec::node(VEC_DIST, "ootrr donut distance");
    dist_spec.role = QUERY;
    let dist: usize = a.add_node(
        &dist_spec
            .prop(1, "IsCalcSquareDistance", flag(false))
            .prop(1, "IsCalcXZDistance", flag(true))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .linked(VEC3_KIND, "FromVector", here, here_out)
            .linked(VEC3_KIND, "ToVector", home, home_out)
            .out(F32_KIND, "F32"),
    )?;
    let gap: usize = a.add_node(&Spec::query(SUB_F32, "ootrr donut gap").linked(F32_KIND, "InputA", radius, 0).linked(F32_KIND, "InputB", dist, 0).out(F32_KIND, "Result"))?;
    let pull: usize = a.add_node(
        &Spec::query(CLAMP_F32, "ootrr donut pull")
            .constant(F32_KIND, "Max", bytes(max_steer))
            .idle(F32_KIND, "Min", bytes(0.0))
            .linked(F32_KIND, "Value", gap, 0)
            .out(F32_KIND, "F32"),
    )?;
    let steer: usize = a.add_node(&Spec::query(MUL_VEC, "ootrr donut steer").linked(F32_KIND, "F32", pull, 0).linked(VEC3_KIND, "Vector", outward, outward_out).out(VEC3_KIND, "Vector"))?;
    for (circle, seed) in circles.into_iter().zip([["ootrr donut add 0", "ootrr donut dir 0"], ["ootrr donut add 1", "ootrr donut dir 1"]]) {
        let mover: usize = a
            .find_els(SET_FORWARD)
            .into_iter()
            .find(|&i| source(a, i, VEC3_KIND, "Vector") == Some(circle))
            .ok_or(E::Format("donut_orbit: circle query drives no forward direction"))?;
        let dir_out: i16 = a.read_out(circle, VEC3_KIND, "Dir")?;
        let sum: usize = a.add_node(&Spec::query(ADD_VEC, seed[0]).linked(VEC3_KIND, "InputA", circle, dir_out).linked(VEC3_KIND, "InputB", steer, 0).out(VEC3_KIND, "Result"))?;
        let dir: usize = a.add_node(&Spec::query(NORMALIZE, seed[1]).linked(VEC3_KIND, "Vector3f", sum, 0).spare(F32_KIND, "Magnitude").out(VEC3_KIND, "Vector3f"))?;
        a.feed(mover, VEC3_KIND, "Vector", dir, "Vector3f")?;
    }
    Ok(())
}

pub(super) fn apply_donut_orbit(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let key: String = param_str(def, values, "radius_target_key", at)?;
    let init: f32 = param_f32(def, values, "init_radius", at)?;
    let min: f32 = param_f32(def, values, "min_radius", at)?;
    let max: f32 = param_f32(def, values, "max_radius", at)?;
    let frames: f32 = param_f32(def, values, "retarget_frames", at)?;
    let random: f32 = param_f32(def, values, "retarget_random_frames", at)?;
    let step: f32 = param_f32(def, values, "radius_step", at)?;
    let max_steer: f32 = param_f32(def, values, "max_steer", at)?;
    let bad = |why: &str| -> Fail { Refusal::new(Kind::BadValue, format!("donut_orbit: {why}")).at_change(at).at_card(def.id).into() };
    if key.is_empty() || key == MOVE_RADIUS_KEY {
        return Err(bad("radius_target_key must be a key of its own"));
    }
    if min <= 0.0 || max < min || init <= 0.0 {
        return Err(bad("radii must be positive with max_radius >= min_radius"));
    }
    if frames < 1.0 || random < 0.0 {
        return Err(bad("retarget_frames must be at least 1 and retarget_random_frames at least 0"));
    }
    if step <= 0.0 || max_steer < 0.0 {
        return Err(bad("radius_step must be positive and max_steer at least 0"));
    }

    let tbl_old: String = st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("donut_orbit: blackboard table missing"))?;
    let rows: &mut Vec<Nd> = by.root.get_mut(F32_ARR).and_then(Nd::as_arr_mut).ok_or(E::Format("donut_orbit: blackboard lacks f32 array"))?;
    if rows.iter().any(|r| r.get(BB_KEY).and_then(Nd::as_str) == Some(key.as_str())) {
        return Err(bad("radius_target_key is already in the blackboard table"));
    }
    rows.push(bb_row(&key, Nd::F32(init), false));

    let run_old: String = resolve_graph(base_pack, n, &Graph::Action(RUN.to_string()))?;
    let run_new: String = st.ensure_ainb(base_pack, n, &run_old)?;
    st.repoint_ainb(base_pack, n, &run_old, &run_new, &mut BS::new())?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&run_old).ok_or(E::Format("donut_orbit: run module missing"))?;
    let top: usize = root(a).filter(|&i| a.el_type(i) == SIMULTANEOUS).ok_or(E::Format("donut_orbit: run module root is not a Simultaneous"))?;

    let radius: usize = get_f32(a, "ootrr donut radius", MOVE_RADIUS_KEY)?;
    steer_outward(a, radius, max_steer)?;

    let target: usize = get_f32(a, "ootrr donut target", &key)?;
    let chase: usize = a.add_node(
        &Spec::query(CHASE_F32, "ootrr donut chase")
            .linked(F32_KIND, "FromVal", radius, 0)
            .constant(F32_KIND, "Speed", bytes(step))
            .linked(F32_KIND, "ToVal", target, 0)
            .spare(1, "IsArrived")
            .out(F32_KIND, "Result"),
    )?;
    let ramp: usize = set_f32(a, "ootrr donut ramp", MOVE_RADIUS_KEY, chase, 0)?;

    let pick: usize = random_f32(a, "ootrr donut pick", min, max)?;
    let retarget: usize = set_f32(a, "ootrr donut retarget", &key, pick, 0)?;
    let wait: usize = counter(a, "ootrr donut wait", frames, random)?;
    let cycle: usize = sequence(a, "ootrr donut cycle", true, false, [wait, retarget])?;
    let timer: usize = a.add_node(
        &Spec::node(FORCE_RESULT, "ootrr donut timer")
            .prop(0, "ForcedResult", 2i32.to_le_bytes().to_vec())
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .kid(cycle, "Execute"),
    )?;
    let empty: u32 = a.pool.add("");
    for kid in [ramp, timer] {
        let pos: usize = a.params[top].group(2).len();
        a.params[top].add_plug(2, pos, Plug { a: kid as u32, b: empty, extra: Vec::new() })?;
    }
    Ok(())
}

pub(super) fn apply_wall_orbit_reversal(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let wall_angle: f32 = param_f32(def, values, "wall_angle_deg", at)?;
    let cooldown_f: f32 = param_f32(def, values, "cooldown_frames", at)?;
    let min_rad: f32 = param_f32(def, values, "min_radius", at)?;
    let max_rad: f32 = param_f32(def, values, "max_radius", at)?;
    if !wall_angle.is_finite() || wall_angle <= 0.0 || wall_angle > 180.0 {
        return Err(Refusal::new(Kind::BadValue, "wall_orbit_reversal: wall_angle_deg must be in (0, 180]".to_string()).at_change(at).at_card(def.id).into());
    }
    if !cooldown_f.is_finite() || cooldown_f < 1.0 {
        return Err(Refusal::new(Kind::BadValue, "wall_orbit_reversal: cooldown_frames must be at least 1".to_string()).at_change(at).at_card(def.id).into());
    }
    if !min_rad.is_finite() || !max_rad.is_finite() || min_rad <= 0.0 || max_rad < min_rad {
        return Err(Refusal::new(Kind::BadValue, "wall_orbit_reversal: radii must be positive with max_radius >= min_radius".to_string()).at_change(at).at_card(def.id).into());
    }
    let target_key: String = param_str(def, values, "radius_target_key", at)?;
    let front_angle: f32 = param_f32(def, values, "front_angle_deg", at)?;
    let front_dist: f32 = param_f32(def, values, "front_dist", at)?;
    let front_cooldown: f32 = param_f32(def, values, "front_cooldown_frames", at)?;
    if front_angle <= 0.0 || front_angle > 180.0 || front_dist < 0.0 || front_cooldown < 1.0 {
        return Err(Refusal::new(Kind::BadValue, "wall_orbit_reversal: front_angle_deg must be in (0, 180], front_dist at least 0 and front_cooldown_frames at least 1".to_string()).at_change(at).at_card(def.id).into());
    }

    let land_old: String = resolve_graph(base_pack, n, &Graph::Fight(FIGHT.to_string()))?;
    let land_new: String = st.ensure_ainb(base_pack, n, &land_old)?;
    st.repoint_ainb(base_pack, n, &land_old, &land_new, &mut BS::new())?;

    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&land_old).ok_or(E::Format("wall_orbit_reversal: LandBattle missing"))?;
    let turn_sel: usize = (0..a.els.len())
        .find(|&i| {
            if a.el_type(i) != BOOL_SELECTOR {
                return false;
            }
            let g2: &[Plug] = a.params[i].group(2);
            let t: Option<usize> = g2.iter().find(|p| a.pool.get(p.b) == Some("True")).map(|p| p.a as usize);
            let f: Option<usize> = g2.iter().find(|p| a.pool.get(p.b) == Some("False")).map(|p| p.a as usize);
            t.is_some_and(|x| a.el_name(x) == SET_ACTION) && f.is_some_and(|x| a.el_name(x) == INVOKE_ACTION)
        })
        .ok_or(E::Format("wall_orbit_reversal: LandBattle lacks IsTurn BoolSelector"))?;
    let turn_node: usize = a.params[turn_sel]
        .group(2)
        .iter()
        .find(|p| a.pool.get(p.b) == Some("True"))
        .map(|p| p.a as usize)
        .ok_or(E::Format("wall_orbit_reversal: IsTurn BoolSelector lacks True branch"))?;
    let run_node: usize = a.params[turn_sel]
        .group(2)
        .iter()
        .find(|p| a.pool.get(p.b) == Some("False"))
        .map(|p| p.a as usize)
        .ok_or(E::Format("wall_orbit_reversal: IsTurn BoolSelector lacks False branch"))?;

    let wall_q: usize = a.add_node(
        &Spec::query(WALL_HIT, "ootrr big octo wall hit")
            .prop(2, "WallAngleThreshold", wall_angle.to_le_bytes().to_vec())
            .out(1, "IsHit")
            .spare(4, "ContactWallNormal")
            .spare(4, "ContactWallPoint"),
    )?;
    let rand_q: usize = random_f32(a, "ootrr big octo rand radius", min_rad, max_rad)?;
    let rad_key: &str = if target_key.is_empty() { MOVE_RADIUS_KEY } else { target_key.as_str() };
    let set_rad: usize = set_f32(a, "ootrr big octo set radius", rad_key, rand_q, 0)?;
    let set_turn_true: usize = set_turn(a, "ootrr big octo set turn true", true)?;
    let on_wall: usize = sequence(a, "ootrr big octo on wall", false, true, [set_rad, set_turn_true])?;
    let noop: usize = a.add_node(&Spec::node(RESULT_NONE, "ootrr big octo wall wait"))?;
    let mut wall_sel_spec: Spec = Spec::composite(BOOL_SELECTOR, "ootrr big octo wall sel")
        .prop(0, "CalculateTiming", 0i32.to_le_bytes().to_vec())
        .prop(1, "ChildFrameSync", flag(false))
        .prop(1, "InputValue", flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", flag(false))
        .linked(1, "Input", wall_q, 0)
        .kid(on_wall, "True")
        .kid(noop, "False");
    wall_sel_spec.link_extra = 8;
    let wall_sel: usize = a.add_node(&wall_sel_spec)?;
    let cooldown: usize = counter(a, "ootrr big octo wall cooldown", cooldown_f, 0.0)?;
    let watch_wall: usize = sequence(a, "ootrr big octo watch wall", false, true, [cooldown, wall_sel])?;
    let mut run_spec: Spec = Spec::composite(SIMULTANEOUS, "ootrr big octo run watch")
        .prop(0, "EndPolicy", 1i32.to_le_bytes().to_vec())
        .prop(0, "ResultPolicy", 0i32.to_le_bytes().to_vec())
        .kid(run_node, "")
        .kid(watch_wall, "");
    if front_dist > 0.0 {
        run_spec = run_spec.kid(watch_front(a, run_node, front_angle, front_dist, front_cooldown)?, "");
    }
    let run_and_watch: usize = a.add_node(&run_spec)?;
    let set_turn_false: usize = set_turn(a, "ootrr big octo set turn false", false)?;
    let turn_and_clear: usize = sequence(a, "ootrr big octo turn clear", false, true, [turn_node, set_turn_false])?;

    let [cnt, base]: [u8; 2] = a.params[turn_sel].pl[2];
    let mut hit_t: usize = 0;
    let mut hit_f: usize = 0;
    for j in base as usize..(base + cnt) as usize {
        let lbl: Option<&str> = a.pool.get(a.params[turn_sel].plugs[j].b);
        if lbl == Some("True") {
            a.params[turn_sel].plugs[j].a = turn_and_clear as u32;
            hit_t += 1;
        } else if lbl == Some("False") {
            a.params[turn_sel].plugs[j].a = run_and_watch as u32;
            hit_f += 1;
        }
    }
    if hit_t != 1 || hit_f != 1 {
        return Err(E::Format("wall_orbit_reversal: IsTurn BoolSelector plug rewrite failed").into());
    }
    Ok(())
}

fn ext_hash(name: &str) -> u32 {
    match name {
        "None" => EXT_NONE,
        "EnemyCommon" => kit::ENEMY_DAMAGE_EXT,
        "BossCommon" => kit::BOSS_DAMAGE_EXT,
        "BigOcto" => EXT_BIG_OCTO,
        other => murmur3_32(other.as_bytes(), 0),
    }
}

fn find_and_replace_reaction_ref(n: &mut Nd, replacement: Option<&str>) -> Option<String> {
    match n {
        Nd::Str(s) if s.contains("ExternalDamageReactionTable") => {
            let old: String = s.clone();
            if let Some(new_val) = replacement {
                *s = new_val.to_string();
            }
            Some(old)
        }
        Nd::Map(pairs) => {
            for (_, v) in pairs.iter_mut() {
                if let Some(hit) = find_and_replace_reaction_ref(v, replacement) {
                    return Some(hit);
                }
            }
            None
        }
        Nd::Arr(items) => {
            for v in items.iter_mut() {
                if let Some(hit) = find_and_replace_reaction_ref(v, replacement) {
                    return Some(hit);
                }
            }
            None
        }
        _ => None,
    }
}

pub(super) fn apply_damage_guard_tuning(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let damage_ext: String = param_str(def, values, "damage_ext", at)?;
    let guard_ext: String = param_str(def, values, "guard_ext", at)?;
    let min_stun_rate: f32 = param_f32(def, values, "min_stun_rate", at)?;
    let stun_rate: f32 = param_f32(def, values, "stun_rate", at)?;
    let weak_bone: String = param_str(def, values, "weak_bone", at)?;
    let weak_radius: f32 = param_f32(def, values, "weak_radius", at)?;
    let remap_stun: bool = param_bool(def, values, "remap_stun_reaction", at)?;
    if !min_stun_rate.is_finite() || min_stun_rate < 0.0 {
        return Err(Refusal::new(Kind::BadValue, "damage_guard_tuning: min_stun_rate must be non-negative and finite".to_string()).at_change(at).at_card(def.id).into());
    }
    if !stun_rate.is_finite() || stun_rate < 0.0 {
        return Err(Refusal::new(Kind::BadValue, "damage_guard_tuning: stun_rate must be non-negative and finite".to_string()).at_change(at).at_card(def.id).into());
    }
    if !weak_bone.is_empty() && (!weak_radius.is_finite() || weak_radius <= 0.0) {
        return Err(Refusal::new(Kind::BadValue, "damage_guard_tuning: weak_radius must be positive and finite".to_string()).at_change(at).at_card(def.id).into());
    }

    let life_old: String = n
        .life
        .clone()
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no LifeParam", n.base)).at_change(at).at_card(def.id))?;
    let life_new: String = st.ensure_byml(base_pack, &life_old, kit::life_file(&n.enemy))?;
    st.set_actor_ref("LifeRef", &life_new);

    if !damage_ext.is_empty() || !guard_ext.is_empty() || min_stun_rate > 0.0 || stun_rate > 0.0 || !weak_bone.is_empty() {
        let dmg_old: String = refd_opt(base_pack, &life_old, "DamageParameters")
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} LifeParam has no DamageParameters", n.base)).at_change(at).at_card(def.id))?;
        let dmg_entry: &Entry = find_entry(base_pack, &dmg_old)?;
        let raw: &[u8] = &dmg_entry.data;
        let mut dy: By = By::parse(raw)?;

        if !damage_ext.is_empty() {
            dy.root.set(DMG_EXT_KEY, Nd::U32(ext_hash(&damage_ext)));
        }
        if !guard_ext.is_empty() {
            dy.root.set(GRD_EXT_KEY, Nd::U32(ext_hash(&guard_ext)));
        }
        if min_stun_rate > 0.0 || stun_rate > 0.0 || !weak_bone.is_empty() {
            let ext: &mut Nd = dy
                .root
                .get_mut(EXTERNAL)
                .ok_or(E::Format("damage_guard_tuning: DamageParameters lacks ExternalDamageParameters"))?;
            if min_stun_rate > 0.0 || stun_rate > 0.0 {
                let rates: &mut Nd = ext
                    .get_mut(RATES)
                    .ok_or(E::Format("damage_guard_tuning: DamageParameters lacks DamageRates"))?;
                let Nd::Hash(pairs) = rates else {
                    return Err(E::Format("damage_guard_tuning: DamageRates is not a hash map").into());
                };
                for (h, v) in pairs.iter_mut() {
                    if min_stun_rate > 0.0 && (*h == HOOKSHOT_HASH || *h == ARROW_HASH || *h == HAMMER_HASH) {
                        if let Nd::F32(cur) = v {
                            if *cur < min_stun_rate {
                                *cur = min_stun_rate;
                            }
                        }
                    }
                    if stun_rate > 0.0 && (*h == HOOKSHOT_HASH || *h == ARROW_HASH) {
                        if let Nd::F32(cur) = v {
                            *cur = stun_rate;
                        }
                    }
                }
            }
            if !weak_bone.is_empty() {
                let zero_vec = || {
                    Nd::Map(vec![
                        ("X".to_string(), Nd::F32(0.0)),
                        ("Y".to_string(), Nd::F32(0.0)),
                        ("Z".to_string(), Nd::F32(0.0)),
                    ])
                };
                let entry: Nd = Nd::Map(vec![
                    ("CheckDirForAll".to_string(), Nd::Bool(false)),
                    ("CheckDirForLightShock".to_string(), Nd::Bool(false)),
                    ("CheckNonWeakPointHitDamage".to_string(), Nd::Bool(true)),
                    ("HeadshotBoneForwardDir".to_string(), Nd::I32(0)),
                    ("HeadshotBoneName".to_string(), Nd::Str(weak_bone)),
                    ("HeadshotCalcType".to_string(), Nd::U32(HEADSHOT_CALC_SPHERE)),
                    ("HeadshotCheckRadius".to_string(), Nd::F32(weak_radius)),
                    ("HeadshotCheckRadiusOffset".to_string(), zero_vec()),
                    ("HeadshotDamageRatio".to_string(), Nd::F32(1.0)),
                    ("HeadshotHitRadius".to_string(), Nd::F32(weak_radius)),
                    ("HeadshotHitRadiusOffset".to_string(), zero_vec()),
                    ("HeadshotNoTutorialUI".to_string(), Nd::Bool(true)),
                ]);
                ext.set("IsHeadshotOnlyDamage", Nd::Bool(true));
                ext.set("HeadshotDamageParameters", Nd::Arr(vec![entry]));
            }
        }
        let out: Vec<u8> = rb::byml(&dy, E::Format("damage_guard_tuning: DamageParameters does not read back"))?;
        let dmg_new: String = kit::damage_params_file(&n.enemy);
        st.add_peer(dmg_old, raw.len());
        st.add_own_raw(dmg_new.clone(), out);
        if let Some((_, ly)) = st.bymls.get_mut(&life_old) {
            ly.root.set("DamageParameters", Nd::Str(pk::work(&dmg_new)));
        }
    }

    if remap_stun {
        let seq_old: String = st.resolve_and_wire_data(base_pack, n, SEQ, at)?;
        let react_ref: String = {
            let (_, sby): &mut (String, By) = st.bymls.get_mut(&seq_old).ok_or(E::Format("damage_guard_tuning: InterruptSeqParam missing"))?;
            find_and_replace_reaction_ref(&mut sby.root, None)
                .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} InterruptSeqParam has no ExternalDamageReactionTable", n.base)).at_change(at).at_card(def.id))?
        };
        let react_old: String = resolve_ref(&react_ref).ok_or(E::Format("damage_guard_tuning: invalid ExternalDamageReactionTable ref"))?;
        let react_raw: Vec<u8> = if let Some(e) = base_pack.iter().find(|e| e.name == react_old) {
            e.data.clone()
        } else {
            let zs_path: String = format!("{react_old}.zs");
            if rf.has(&zs_path)? {
                rf.read_zs(&zs_path)?
            } else {
                rf.read(&react_old)?
            }
        };
        let mut y: By = By::parse(&react_raw)?;
        let cells: &mut Vec<(String, Nd)> = y
            .root
            .get_mut(CELL_LIST)
            .and_then(|n: &mut Nd| match n {
                Nd::Map(m) => Some(m),
                _ => None,
            })
            .ok_or(E::Format("damage_guard_tuning: reaction table lacks CellList"))?;
        for key in REACT_CELLS {
            let cell: Nd = Nd::Map(vec![
                ("$type".to_string(), Nd::Str(CELL_TYPE.to_string())),
                (ACTION_VERB.to_string(), Nd::U32(INTERRUPT_BOOMERANG)),
            ]);
            if let Some((_, existing)) = cells.iter_mut().find(|(k, _)| k == key) {
                *existing = cell;
            } else {
                cells.push((key.to_string(), cell));
            }
        }
        cells.sort_by(|a, b| a.0.cmp(&b.0));
        let react_bytes: Vec<u8> = rb::byml(&y, E::Format("damage_guard_tuning: reaction table does not read back"))?;
        let react_new: String = format!("System/CombinationDataTableData/game__life__ExternalDamageReactionTable_{}.pp__CombinationDataTableData.bgyml", n.enemy);
        st.add_peer(react_old, react_raw.len());
        st.add_own_raw(react_new.clone(), react_bytes);
        if let Some((_, sby)) = st.bymls.get_mut(&seq_old) {
            let new_ref: String = pk::work(&react_new);
            let _: Option<String> = find_and_replace_reaction_ref(&mut sby.root, Some(&new_ref));
        }
    }

    Ok(())
}
