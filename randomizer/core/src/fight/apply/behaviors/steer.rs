use super::*;
use crate::ainb::build::{Src, ROLE};
use crate::ainb::graft::{clone_leaf, ENTRY};

pub(super) const LIVE_TARGET: &str = "QueryTargetGetTargetInfoActor";
pub(super) const MAT33: &str = "const sead::Matrix33f";
pub(super) const U32_PTR: &str = "const u32";
pub(super) const VEC3: usize = 4;
const ACTOR_ID: &str = "engine::actor::ActorId";
const FACE_RATE: f32 = 15.0;
const AS_BLACKBOARD: i32 = 3;
const DIRECTION_ANGLE: &str = "DirectionAngle";
pub(super) const MAT34: &str = "const sead::Matrix34f";
const BONE_CONTROL: &str = "ExecutePhysicsBoneMatrixControl";
const FORWARD_AXIS: i32 = 2;
const BONE_MAX_STEP_BITS: u32 = 0x4049_0fd0;
const BONE_MIN_STEP: f32 = 0.05;
const BONE_RATE: f32 = 0.1;

pub(super) fn f32_le(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

pub(super) fn s32_le(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

pub(super) fn query<'a>(name: &'a str, seed: &'a str) -> Spec<'a> {
    let mut s: Spec = Spec::node(name, seed);
    s.role = QUERY;
    s
}

pub(super) fn private_leaf(a: &mut Ainb, el: usize, seed: &str) -> Res<usize> {
    let copy: usize = clone_leaf(a, el, seed)?;
    a.els[copy][ROLE] &= !ENTRY;
    Ok(copy)
}

pub(super) fn live_target(a: &mut Ainb, seed: &str) -> Res<usize> {
    a.add_node(
        &Spec::query(LIVE_TARGET, seed)
            .idle(0, "TargetSlot", s32_le(0))
            .spare(0, "Affinity")
            .spare(1, "isForbidAttackPermission")
            .spare(1, "IsTargetInfoUpToDate")
            .spare(1, "IsValidTargetInfo")
            .spare(2, "FrameTimeSinceLastUpdate")
            .spare(2, "FrameTimeSinceTargetSet")
            .spare(VEC3, "LastUpdatedAttackPos")
            .spare(VEC3, "LastUpdatedLinearVelocity")
            .spare(VEC3, "LastUpdatedLookAtPos")
            .spare(VEC3, "LastUpdatedPos")
            .spare_ptr("ActorId", ACTOR_ID)
            .spare_ptr("LastUpdatedRot", MAT33)
            .spare_ptr("PerceptionEmitterID", U32_PTR)
            .spare_ptr("TransceiverID", U32_PTR),
    )
}

pub(super) fn toward(a: &mut Ainb, seed: &str, flat: bool, from: (usize, &str), to: (usize, &str)) -> Res<usize> {
    let dir: usize = a.add_node(
        &query("QueryMathCalcDirAndDistToTarget", seed)
            .prop(1, "CalcOnXZPlane", hook::flag(flat))
            .prop(1, "OutputOnlyOnEnter", hook::flag(false))
            .idle(VEC3, "StartPosition", vec![0; 12])
            .idle(VEC3, "TargetPosition", vec![0; 12])
            .spare(2, "TargetDistance")
            .spare(2, "TargetWorldYDistance")
            .spare(VEC3, "TargetDirection"),
    )?;
    a.feed(dir, VEC3, "StartPosition", from.0, from.1)?;
    a.feed(dir, VEC3, "TargetPosition", to.0, to.1)?;
    Ok(dir)
}

fn headings(a: &mut Ainb, seed: &str) -> Res<(usize, usize)> {
    let target: usize = live_target(a, &format!("{seed} target"))?;
    let me: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} position")).spare(VEC3, "Position"))?;
    let dir: usize = toward(a, &format!("{seed} direction"), true, (me, "Position"), (target, "LastUpdatedPos"))?;
    let ahead: usize = a.add_node(&Spec::query("QueryPhysicsCctGetForwardDir", &format!("{seed} ahead")).spare(VEC3, "Vector"))?;
    Ok((ahead, dir))
}

pub(super) fn face_target(a: &mut Ainb, seed: &str) -> Res<usize> {
    let (ahead, dir): (usize, usize) = headings(a, seed)?;
    let turn: usize = a.add_node(
        &Spec::query("QueryApproachDesiredRotation", &format!("{seed} turn"))
            .idle(2, "ApproachedAngleThreshold", f32_le(0.0875))
            .idle(2, "ApproachRate", f32_le(0.14))
            .idle(2, "MinRotateRate", f32_le(0.1))
            .constant(2, "RotationSpeed", f32_le(FACE_RATE))
            .idle(VEC3, "Current", vec![0; 12])
            .idle(VEC3, "Desired", vec![0; 12])
            .spare(1, "IsReached")
            .spare(VEC3, "Result"),
    )?;
    a.feed(turn, VEC3, "Current", ahead, "Vector")?;
    a.feed(turn, VEC3, "Desired", dir, "TargetDirection")?;
    let set: usize = a.add_node(
        &Spec::node("ExecutePhysicsSetForwardDir", &format!("{seed} face")).prop(1, "IsDirZeroWhenLeave", hook::flag(false)).idle(VEC3, "Vector", vec![0; 12]),
    )?;
    a.feed(set, VEC3, "Vector", turn, "Result")?;
    Ok(set)
}

pub(super) fn bone_matrix(a: &mut Ainb, seed: &str, name: Vec<u8>) -> Res<usize> {
    a.add_node(
        &query("QueryModelGetBoneMatrix34f", seed)
            .prop(1, "IsIgnoreNotBoneExistsError", hook::flag(false))
            .prop(1, "OutputOnlyOnEnter", hook::flag(false))
            .prop(3, "BoneName", name)
            .spare(1, "IsValid")
            .out_ptr("Mat34F", MAT34),
    )
}

fn bone_key(a: &mut Ainb, bone: &str) -> Vec<u8> {
    a.pool.add(bone).to_le_bytes().to_vec()
}

fn bone_in_actor(a: &mut Ainb, seed: &str, bone: &str) -> Res<usize> {
    let place: usize = a.add_node(&Spec::query("QueryActorGetPostionAndRotation", &format!("{seed} place")).out_ptr("Mat34F", MAT34))?;
    let inverse: usize = a.add_node(&Spec::query("QueryMathInverseMat34f", &format!("{seed} inverse")).linked_ptr("Mat34F", MAT34, place).out_ptr("Mat34F", MAT34))?;
    backup::feed(a, place, inverse, "Mat34F")?;
    let name: Vec<u8> = bone_key(a, bone);
    let world: usize = bone_matrix(a, &format!("{seed} bone"), name)?;
    let local: usize = a.add_node(
        &Spec::query("QueryMathMulMat34fMat34fToMat34f", &format!("{seed} local"))
            .linked_ptr("Mat34f_A", MAT34, inverse)
            .linked_ptr("Mat34f_B", MAT34, world)
            .out_ptr("Mat34F", MAT34),
    )?;
    backup::feed(a, inverse, local, "Mat34F")?;
    backup::feed(a, world, local, "Mat34F")?;
    Ok(local)
}

fn control_bone(a: &mut Ainb, seed: &str, bone: &str, matrix: usize, out: &str) -> Res<usize> {
    let name: Vec<u8> = bone_key(a, bone);
    let control: usize = a.add_node(
        &Spec::node(BONE_CONTROL, seed)
            .constant(0, "Mode", s32_le(0))
            .constant(0, "Space", s32_le(0))
            .constant(1, "EnableRotation", hook::flag(true))
            .constant(1, "EnableTranslation", hook::flag(false))
            .constant(3, "Key", name)
            .linked_ptr("Matrix", MAT34, matrix),
    )?;
    backup::feed(a, matrix, control, out)?;
    Ok(control)
}

pub(super) fn hold_bone(a: &mut Ainb, seed: &str, bone: &str) -> Res<usize> {
    let local: usize = bone_in_actor(a, seed, bone)?;
    control_bone(a, &format!("{seed} hold"), bone, local, "Mat34F")
}

fn unit_vector(a: &mut Ainb, seed: &str, from: usize, out: &str) -> Res<usize> {
    let unit: usize = a.add_node(&Spec::query("QueryMathNormalizeVector", seed).idle(VEC3, "Vector3f", vec![0; 12]).spare(2, "Magnitude").spare(VEC3, "Vector3f"))?;
    a.feed(unit, VEC3, "Vector3f", from, out)?;
    Ok(unit)
}

fn bone_turn(a: &mut Ainb, seed: &str, bone: &str, target: usize) -> Res<usize> {
    let name: Vec<u8> = bone_key(a, bone);
    let world: usize = bone_matrix(a, &format!("{seed} facing bone"), name)?;
    let axis: usize = a.add_node(
        &Spec::query("QueryMathGetMtxBaseVector", &format!("{seed} axis"))
            .prop(0, "BaseAxisNum", s32_le(FORWARD_AXIS))
            .idle_ptr("Mat33F", MAT33)
            .linked_ptr("Mat34F", MAT34, world)
            .spare(VEC3, "Vector"),
    )?;
    backup::feed(a, world, axis, "Mat34F")?;
    let ahead: usize = unit_vector(a, &format!("{seed} ahead"), axis, "Vector")?;
    let me: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} position")).spare(VEC3, "Position"))?;
    let offset: usize = a.add_node(
        &Spec::query("QueryMathSubVector3f", &format!("{seed} offset")).idle(VEC3, "InputA", vec![0; 12]).idle(VEC3, "InputB", vec![0; 12]).spare(VEC3, "Result"),
    )?;
    a.feed(offset, VEC3, "InputA", target, "LastUpdatedPos")?;
    a.feed(offset, VEC3, "InputB", me, "Position")?;
    let wanted: usize = unit_vector(a, &format!("{seed} wanted"), offset, "Result")?;
    let step: usize = a.add_node(
        &Spec::query("QueryMathAddCalcRotate", &format!("{seed} step"))
            .idle(2, "MaxAngleRad", f32_le(f32::from_bits(BONE_MAX_STEP_BITS)))
            .constant(2, "MinAngleRad", f32_le(BONE_MIN_STEP))
            .constant(2, "Rate", f32_le(BONE_RATE))
            .idle(VEC3, "FromVector", vec![0; 12])
            .idle(VEC3, "ToVector", vec![0; 12])
            .spare(1, "IsReached")
            .spare(VEC3, "Vector"),
    )?;
    a.feed(step, VEC3, "FromVector", ahead, "Vector3f")?;
    a.feed(step, VEC3, "ToVector", wanted, "Vector3f")?;
    let degrees: usize = a.add_node(
        &Spec::query("QueryAIScheduleGetVectorDegree180", &format!("{seed} degrees")).idle(VEC3, "Vec1", vec![0; 12]).idle(VEC3, "Vec2", vec![0; 12]).out(2, "Rad"),
    )?;
    a.feed(degrees, VEC3, "Vec1", ahead, "Vector3f")?;
    a.feed(degrees, VEC3, "Vec2", step, "Vector")?;
    a.add_node(&Spec::query("QueryMathDeg2Rad", &format!("{seed} radians")).linked(2, "deg", degrees, 0).out(2, "rad"))
}

pub(super) fn aim_bone(a: &mut Ainb, seed: &str, bone: &str) -> Res<usize> {
    let target: usize = live_target(a, &format!("{seed} target"))?;
    let amount: usize = bone_turn(a, seed, bone, target)?;
    let local: usize = bone_in_actor(a, seed, bone)?;
    let split: usize = a.add_node(
        &Spec::query("QueryMathMtx34fToVec3fMat33f", &format!("{seed} split"))
            .linked_ptr("Matrix34f", MAT34, local)
            .spare(VEC3, "Translation")
            .out_ptr("Rotation", MAT33),
    )?;
    backup::feed(a, local, split, "Mat34F")?;
    let up: Vec<u8> = [0.0f32, 1.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    let turned: usize = a.add_node(
        &Spec::query("QueryMathRotateAxisMat33f", &format!("{seed} turned"))
            .linked(2, "RotAmountRad", amount, 0)
            .constant(VEC3, "RotateAxis", up)
            .linked_ptr("Mat33f", MAT33, split)
            .out_ptr("Mat33f", MAT33),
    )?;
    backup::feed(a, split, turned, "Rotation")?;
    let joined: usize = a.add_node(
        &Spec::query("QueryMathVec3fMat33fToMtx34f", &format!("{seed} joined"))
            .idle(VEC3, "Translation", vec![0; 12])
            .linked_ptr("Rotation", MAT33, turned)
            .out_ptr("Matrix34f", MAT34),
    )?;
    backup::feed(a, turned, joined, "Mat33f")?;
    a.feed(joined, VEC3, "Translation", split, "Translation")?;
    let aim: usize = control_bone(a, &format!("{seed} aim"), bone, joined, "Matrix34f")?;
    let keep: usize = hold_bone(a, &format!("{seed} no target"), bone)?;
    let valid: i16 = a.read_out(target, 1, "IsValidTargetInfo")?;
    let gate_seed: String = format!("{seed} has target");
    let mut gate: Spec = hook::switch(&gate_seed, target, aim, keep);
    for x in &mut gate.ins {
        x.src = Src::Link(target, valid);
    }
    a.add_node(&gate)
}

pub(super) fn bank_to_target(a: &mut Ainb, seed: &str) -> Res<usize> {
    let (ahead, dir): (usize, usize) = headings(a, seed)?;
    let angle: usize = a.add_node(
        &Spec::query("QueryCalcSubsTwoVecAngleXZ", &format!("{seed} angle"))
            .idle(VEC3, "FromVector", vec![0; 12])
            .idle(VEC3, "ToVector", vec![0; 12])
            .spare(0, "Dir")
            .spare(2, "SubsAngle")
            .out(2, "SubsAngleSigned"),
    )?;
    a.feed(angle, VEC3, "FromVector", ahead, "Vector")?;
    a.feed(angle, VEC3, "ToVector", dir, "TargetDirection")?;
    let degrees: usize = a.add_node(&Spec::query("QueryMathrad2deg", &format!("{seed} degrees")).linked(2, "F32", angle, 1).out(2, "F32"))?;
    let key: Vec<u8> = a.pool.add(DIRECTION_ANGLE).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", &format!("{seed} bank"))
            .prop(0, "BlackboardType", s32_le(AS_BLACKBOARD))
            .prop(1, "ExecuteOnce", hook::flag(false))
            .prop(1, "IsIgnoreNotExistsError", hook::flag(true))
            .prop(3, "BlackboardKey", key)
            .linked(2, "F32", degrees, 0),
    )
}
