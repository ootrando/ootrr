use crate::ainb::build::{Spec, QUERY};
use crate::ainb::graft::root as graph_root;
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::cow_clone::rows::heap;
use crate::custom_enemies::pack::{self, actor_file, pack_of, packed, read_z, rows_by, tags, work, Made, Tables};
use crate::custom_enemies::readback as rb;
use crate::difficulty::backup::feed;
use crate::difficulty::hook::{counter_node, flag, sequence, PARALLEL};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, ACTOR_INFO, HEAP};
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::PACK_DICT;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};

pub const BASE: &str = "Enemy_DungeonBoss_Gohma";
pub const CLASS: &str = "Enemy_C_GohmaLaser";
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_GohmaLaser.json");
pub const BEAM_BASE: &str = "BeamosBeam";
pub const BEAM_CLASS: &str = "BeamosBeam_C_Gohma";
pub const BEAMOS_BASE: &str = "Enemy_Beamos";
pub const HEAP_ROOM: i32 = 0x20000;
pub const SHOOTER_SRC: &str = "Component/ShooterParam/Enemy_Beamos.game__component__ShooterParam.bgyml";
pub const SHOOTER_CLONE: &str = "Component/ShooterParam/Enemy_C_GohmaLaser.game__component__ShooterParam.bgyml";
pub const BEAM_BB_TABLE_OWN: &str = "Component/Blackboard/BlackboardParamTable/BeamosBeam.engine__component__BlackboardParamTable.bgyml";
pub const BEAM_BB_TABLE_CLONE: &str = "Component/Blackboard/BlackboardParamTable/BeamosBeam_C_Gohma.engine__component__BlackboardParamTable.bgyml";
pub const BEAM_BB_INFO_OWN: &str = "Component/Blackboard/BlackboardInfo/BeamosBeam.engine__component__BlackboardInfo.bgyml";
pub const BEAM_BB_INFO_CLONE: &str = "Component/Blackboard/BlackboardInfo/BeamosBeam_C_Gohma.engine__component__BlackboardInfo.bgyml";
pub const BASIC_ATTACK_OWN: &str = "AI/DungeonBossGohma.action.basicattack.module.ainb";
pub const CIRCLE_SUMMON_OWN: &str = "AI/DungeonBossGohma_CircleMoveAndSummonLarva.actionseq.root.ainb";
pub const EYE_BONE: &str = "Eyeball";
pub const BEAM_KEY: &str = "Beam";
pub const CEILING_WAIT_FRAMES: f32 = 360.0;
pub const BEAM_RANGE: f32 = 50.0;
pub const BEAM_RADIUS_SCALE: f32 = 1.0;
pub const CHARGE: f32 = 24.0;
pub const BURST: f32 = 72.0;
pub const WINDUP: f32 = 45.0;
pub const BEAM_DAMAGE: i32 = 8;
pub const SEED: &str = "ootrr gohma dark souls";
pub const NOTE: &str = "Queen Gohma: faster claw windup, a fixed eye sweep after a missed claw, and ceiling summons.";

const START_YAW: f32 = 18.0_f32.to_radians();
const END_YAW: f32 = -12.0_f32.to_radians();
const BOOL_SEL: u16 = 7;
const COUNTER: &str = "ExecuteGenericCounter";
const SET_BUSY: &str = "ExecuteGenericSetResultBusy";
const PREPARE: &str = "ExecuteShooterPrepare";
const SHOOT: &str = "OneShotShooterShoot";
const SLEEP: &str = "OneShotShooterRequestSleep";
const Q_BONE_MTX: &str = "QueryModelGetBoneMatrix34f";
const Q_MTX_SPLIT: &str = "QueryMathMtx34fToVec3fMat33f";
const Q_TARGET: &str = "QueryTargetGetTargetInfoActor";
const Q_CALC_ROT: &str = "QueryMathCalcRotTowardTarget";
const ACTOR_ID: &str = "engine::actor::ActorId";
const OVER: &str = "bb::OverwriteParam";
const MAT33: &str = "const sead::Matrix33f";
const MAT34: &str = "const sead::Matrix34f";
const U32_PTR: &str = "const u32";

pub fn sources() -> Vec<String> {
    vec![pack_of(BASE), pack_of(BEAM_BASE), pack_of(BEAMOS_BASE)]
}

fn get<'a>(es: &'a [Entry], p: &str) -> Res<&'a Entry> {
    es.iter().find(|e| e.name == p).ok_or_else(|| E::Msg(format!("gohma laser: pack has no {p}")))
}

fn replace_or_push(es: &mut Vec<Entry>, name: &str, data: Vec<u8>) {
    if let Some(e) = es.iter_mut().find(|e| e.name == name) {
        e.data = data;
    } else {
        es.push(Entry { name: name.to_string(), data });
    }
}

pub(crate) fn xyz(x: f32, y: f32, z: f32) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub(crate) fn key(a: &mut Ainb, k: &str) -> Vec<u8> {
    a.pool.add(k).to_le_bytes().to_vec()
}

pub(crate) fn hold_start(a: &mut Ainb, seed: &str, beam_k: &[u8], from: usize, out: &str) -> Res<usize> {
    let n: usize = a.add_node(
        &Spec::node("ExecuteShooterUpdateShootableActorDataOverrideStartPos", seed)
            .constant(0, "ShootableActorIndex", 0i32.to_le_bytes().to_vec())
            .constant(3, "ShootableActorName", beam_k.to_vec())
            .linked(4, "StartPos", from, 0),
    )?;
    feed(a, from, n, out)?;
    Ok(n)
}

pub(crate) fn aim_from_bone(a: &mut Ainb, seed: &str, bone_k: Vec<u8>) -> Res<(usize, usize)> {
    let s = |n: &str| -> String { format!("{seed} {n}") };
    let bone_seed: String = s("eye_bone");
    let mut bone_spec: Spec = Spec::node(Q_BONE_MTX, &bone_seed)
        .prop(1, "IsIgnoreNotBoneExistsError", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .prop(3, "BoneName", bone_k)
        .spare(1, "IsValid")
        .out_ptr("Mat34F", MAT34);
    bone_spec.role = QUERY;
    let q_bone: usize = a.add_node(&bone_spec)?;
    let q_split: usize = a.add_node(
        &Spec::query(Q_MTX_SPLIT, &s("eye_split"))
            .linked_ptr("Matrix34f", MAT34, q_bone)
            .out(4, "Translation")
            .spare_ptr("Rotation", MAT33),
    )?;
    feed(a, q_bone, q_split, "Mat34F")?;
    let q_target: usize = a.add_node(
        &Spec::query(Q_TARGET, &s("target_info"))
            .idle(0, "TargetSlot", 0i32.to_le_bytes().to_vec())
            .spare(0, "Affinity")
            .spare(1, "isForbidAttackPermission")
            .spare(1, "IsTargetInfoUpToDate")
            .spare(1, "IsValidTargetInfo")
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
    let q_aim: usize = a.add_node(
        &Spec::query(Q_CALC_ROT, &s("aim_rot"))
            .linked(4, "FromPos", q_split, 0)
            .linked(4, "TargetPos", q_target, 3)
            .constant(4, "UpVec", xyz(0.0, 1.0, 0.0))
            .out_ptr("Rotation", MAT33),
    )?;
    feed(a, q_split, q_aim, "Translation")?;
    feed(a, q_target, q_aim, "LastUpdatedPos")?;
    Ok((q_split, q_aim))
}

pub(crate) fn prepare_beam(a: &mut Ainb, seed: &str, beam_k: &[u8], empty_k: &[u8], q_split: usize, q_aim: usize) -> Res<usize> {
    let n: usize = a.add_node(
        &Spec::node(PREPARE, seed)
            .prop(1, "IsSuccessOnPrepare", flag(true))
            .idle(0, "ShootedIndex", (-1i32).to_le_bytes().to_vec())
            .idle(1, "IsEnabledAttention", flag(false))
            .constant(1, "IsSetParentChildDependency", flag(true))
            .idle(2, "PrepareScale", (-1.0f32).to_le_bytes().to_vec())
            .constant(3, "ActorName", beam_k.to_vec())
            .constant(3, "TrackBoneName", empty_k.to_vec())
            .linked(4, "PreparePos", q_split, 0)
            .idle_ptr("OverwriteParam", OVER)
            .linked_ptr("PrepareRot", MAT33, q_aim)
            .spare(0, "ShootableIndex"),
    )?;
    feed(a, q_split, n, "Translation")?;
    feed(a, q_aim, n, "Rotation")?;
    Ok(n)
}

pub(crate) fn shoot_beam(a: &mut Ainb, seed: &str, beam_k: &[u8]) -> Res<usize> {
    a.add_node(
        &Spec::node(SHOOT, seed)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .idle(0, "ActorIndex", (-1i32).to_le_bytes().to_vec())
            .idle(0, "AddDamage", 0i32.to_le_bytes().to_vec())
            .idle(0, "AttackParamAttackType", 1i32.to_le_bytes().to_vec())
            .constant(0, "LayerSensor", 8i32.to_le_bytes().to_vec())
            .idle(1, "IsAddBaseAttack", flag(false))
            .idle(1, "IsSetLayerSensorFromAffiliation", flag(false))
            .idle(2, "DamageRate", 1.0f32.to_le_bytes().to_vec())
            .constant(3, "ActorName", beam_k.to_vec())
            .idle(4, "InitAngularVel", xyz(0.0, 0.0, 0.0))
            .idle(4, "InitVel", xyz(0.0, 0.0, 0.0))
            .idle_ptr("ActorNameHash", U32_PTR)
            .idle_ptr("OverwriteParam", OVER),
    )
}

pub(crate) fn sleep_beam(a: &mut Ainb, seed: &str, beam_k: &[u8]) -> Res<usize> {
    a.add_node(
        &Spec::node(SLEEP, seed)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "Index", 0i32.to_le_bytes().to_vec())
            .constant(3, "ActorName", beam_k.to_vec())
            .idle_ptr("ActorNameHash", U32_PTR),
    )
}

pub fn beam_bb_table(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let arr: &mut Vec<Node> = y.root.get_mut("BlackboardParamF32Array").and_then(|v| match v { Node::Arr(a) => Some(a), _ => None }).ok_or(E::Format("gohma laser: beam table has no BlackboardParamF32Array"))?;
    let mut power: bool = false;
    let mut range: bool = false;
    let mut radius: bool = false;
    for row in arr.iter_mut() {
        match row.get("BBKey").and_then(|v| v.as_str()) {
            Some("BeamPowerRate") => {
                row.set("InitVal", Node::F32(1.0));
                power = true;
            }
            Some("BeamosBeamRange") => {
                row.set("InitVal", Node::F32(BEAM_RANGE));
                row.set("IsInstanceParam", Node::Bool(false));
                range = true;
            }
            Some("BeamRadiusScale") => {
                row.set("InitVal", Node::F32(BEAM_RADIUS_SCALE));
                radius = true;
            }
            _ => {}
        }
    }
    if !power || !range || !radius {
        return Err(E::Format("gohma laser: beam table missing BeamPowerRate, BeamosBeamRange, or BeamRadiusScale"));
    }
    if let Some(Node::Arr(s32s)) = y.root.get_mut("BlackboardParamS32Array") {
        for row in s32s.iter_mut() {
            if row.get("BBKey").and_then(|v| v.as_str()) == Some("BeamosBeamDamage") {
                row.set("InitVal", Node::I32(BEAM_DAMAGE));
            }
        }
    }
    y.write()
}

pub fn beam_bb_info(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let arr: &mut Vec<Node> = y.root.get_mut("BlackboardParamTables").and_then(|v| match v { Node::Arr(a) => Some(a), _ => None }).ok_or(E::Format("gohma laser: beam info has no BlackboardParamTables"))?;
    if arr.is_empty() {
        return Err(E::Format("gohma laser: beam info has empty BlackboardParamTables"));
    }
    arr[0] = Node::Str(work(BEAM_BB_TABLE_CLONE));
    y.write()
}

pub fn shooter_param(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let arr: &mut Vec<Node> = y.root.get_mut("ShootableActorSettings").and_then(|v| match v { Node::Arr(a) => Some(a), _ => None }).ok_or(E::Format("gohma laser: shooter has no ShootableActorSettings"))?;
    let first: &mut Node = arr.first_mut().ok_or(E::Format("gohma laser: shooter has empty ShootableActorSettings"))?;
    first.set("Actor", Node::Str(work(&actor_file(BEAM_CLASS))));
    y.write()
}

pub fn gohma_actor_param(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let comps: &mut Node = y.root.get_mut("Components").ok_or(E::Format("gohma laser: Gohma ActorParam has no Components"))?;
    comps.set("ShooterRef", Node::Str(format!("?{SHOOTER_CLONE}")));
    y.write()
}

pub fn circle_summon(a: &mut Ainb, frames: f32) -> Res<()> {
    let busy_ids: Vec<usize> = a.find_els(SET_BUSY);
    if busy_ids.len() != 1 {
        return Err(E::Msg(format!("gohma laser: expected 1 {SET_BUSY} in circle_summon, got {}", busy_ids.len())));
    }
    let busy: u32 = busy_ids[0] as u32;
    let limit: usize = counter_node(a, &format!("{SEED} ceiling_limit"), frames)?;
    let mut retargeted: usize = 0;
    for idx in 0..a.params.len() {
        if a.el_type(idx) == BOOL_SEL {
            let b: usize = a.params[idx].pl[2][1] as usize;
            let n: usize = a.params[idx].pl[2][0] as usize;
            if let Some(slice) = a.params[idx].plugs.get_mut(b..b + n) {
                for p in slice.iter_mut() {
                    if p.a == busy {
                        p.a = limit as u32;
                        retargeted += 1;
                    }
                }
            }
        }
    }
    if retargeted != 1 {
        return Err(E::Msg(format!("gohma laser: expected 1 ceiling busy plug, retargeted {retargeted}")));
    }
    Ok(())
}

pub(crate) fn claw(a: &mut Ainb, frames: f32) -> Res<()> {
    let [wait] = a.find_els("SelectorGenericFrameCounter")[..] else {
        return Err(E::Format("gohma: expected one claw windup"));
    };
    a.set_prop_f32(wait, "CountFrames", frames)?;
    a.set_prop_f32(wait, "RandomAddCountFrames", 0.0)?;
    Ok(())
}

fn together(a: &mut Ainb, seed: &str, steps: &[usize]) -> Res<usize> {
    let mut spec: Spec = Spec::composite(PARALLEL, seed)
        .prop(0, "EndPolicy", 0i32.to_le_bytes().to_vec())
        .prop(0, "ResultPolicy", 1i32.to_le_bytes().to_vec());
    for &step in steps {
        spec = spec.kid(step, "");
    }
    a.add_node(&spec)
}

fn yaw(a: &mut Ainb, name: &str, duration: f32, from: f32, to: f32) -> Res<usize> {
    let seed: String = format!("{name} clock");
    let mut time: Spec = Spec::node("QueryVFRCounterF32Input", &seed)
        .prop(1, "IsConsiderLOD", flag(true)).prop(1, "OutputOnlyOnEnter", flag(false))
        .constant(2, "Num", duration.to_le_bytes().to_vec()).idle(2, "Start", 0f32.to_le_bytes().to_vec())
        .spare(1, "isEnd").out(2, "Progress").spare(2, "Rest");
    time.role = QUERY;
    let clock: usize = a.add_node(&time)?;
    a.add_node(&Spec::query("QueryMathLerpF32", &format!("{name} angle"))
        .constant(2, "FromF32", from.to_le_bytes().to_vec()).linked(2, "Rate", clock, 0)
        .constant(2, "ToF32", to.to_le_bytes().to_vec()).out(2, "F32"))
}

fn steer(a: &mut Ainb, burst: f32) -> Res<()> {
    let root: usize = graph_root(a).ok_or(E::Format("gohma: no beam state selector"))?;
    let slot: usize = a.params[root].plugs.iter().position(|p| p.extra.get(4..) == Some(&2u32.to_le_bytes()[..]))
        .ok_or(E::Format("gohma: missing beam shoot state"))?;
    let guard: usize = a.params[root].plugs[slot].a as usize;
    let place: usize = a.add_node(&Spec::query(crate::difficulty::backup::PLACE, "beam pose").out_ptr("Mat34F", MAT34))?;
    let origin: usize = a.add_node(&Spec::query(Q_MTX_SPLIT, "beam origin")
        .linked_ptr("Matrix34f", MAT34, place).out(4, "Translation").spare_ptr("Rotation", MAT33))?;
    feed(a, place, origin, "Mat34F")?;
    let mut target: Spec = Spec::node("QueryDungeonGetPlayerPos", "beam commitment")
        .prop(1, "OutputOnlyOnEnter", flag(true)).out(4, "Position").spare(4, "Speed").spare_ptr("Rot", MAT33);
    target.role = QUERY;
    let player: usize = a.add_node(&target)?;
    let center: usize = a.add_node(&Spec::query("QueryMathAddVector3f", "beam waist")
        .linked(4, "InputA", player, 0).constant(4, "InputB", xyz(0.0, 0.6, 0.0)).out(4, "Result"))?;
    let mut aim: Spec = Spec::node("QueryMathCalcDirAndDistToTarget", "beam downward aim")
        .prop(1, "CalcOnXZPlane", flag(false)).prop(1, "OutputOnlyOnEnter", flag(false))
        .linked(4, "StartPosition", origin, 0).linked(4, "TargetPosition", center, 0)
        .spare(2, "TargetDistance").spare(2, "TargetWorldYDistance").out(4, "TargetDirection");
    aim.role = QUERY;
    let direction: usize = a.add_node(&aim)?;
    feed(a, origin, direction, "Translation")?;
    let angle: usize = yaw(a, "beam", burst, START_YAW, END_YAW)?;
    let ray: usize = a.add_node(&Spec::query("QueryMathRotateVector3fAxisY", "beam yaw")
        .linked(2, "Rad", angle, 0).linked(4, "Vector3f", direction, 0).out(4, "Vector3f"))?;
    let turn: usize = a.add_node(&Spec::query("QueryMathMakeRotFromForward", "beam pitch")
        .linked(4, "Vector", ray, 0).out_ptr("Mat33F", MAT33))?;
    let update: usize = a.add_node(&Spec::node("ExecuteActorForceSetMtx", "beam update")
        .linked(4, "TargetPos", origin, 0).linked_ptr("Mat33F", MAT33, turn))?;
    feed(a, origin, update, "Translation")?;
    feed(a, turn, update, "Mat33F")?;
    let active: usize = together(a, "beam active", &[update, guard])?;
    a.params[root].plugs[slot].a = active as u32;
    Ok(())
}

pub(crate) fn sweep(es: &mut Vec<Entry>, actor: &str, burst: f32) -> Res<()> {
    let title: String = format!("{actor}.root");
    let graph: Vec<u8> = patched(es, "AI/BeamosBeam.root.ainb", |a| {
        crate::ainb::retitle(a, &title);
        steer(a, burst)
    })?;
    let mut info: Byml = Byml::parse(&get(es, "AI/AIInfo/BeamosBeam.engine__actor__AIInfo.bgyml")?.data)?;
    info.root.set("RootAIRef", Node::Str(format!("Work/AI/Root/{title}.ain")));
    let path: String = format!("AI/AIInfo/{actor}.engine__actor__AIInfo.bgyml");
    let ap: &mut Entry = es.iter_mut().find(|e| e.name == actor_file(actor)).ok_or(E::Format("gohma: no custom projectile"))?;
    let mut y: Byml = Byml::parse(&ap.data)?;
    y.root.get_mut("Components").ok_or(E::Format("gohma: no projectile components"))?.set("AIInfoRef", Node::Str(format!("?{path}")));
    ap.data = y.write()?;
    es.push(Entry { name: path, data: info.write()? });
    es.push(Entry { name: format!("AI/{title}.ainb"), data: graph });
    Ok(())
}

pub(crate) fn eye_beam(a: &mut Ainb, charge: f32, burst: f32) -> Res<()> {
    let root: usize = graph_root(a).ok_or(E::Format("gohma: missing attack root"))?;
    let leave: usize = a.params[root].plugs.iter().position(|p| a.pool.get(p.b) == Some("Leave") && a.el_name(p.a as usize) == "ExecuteGenericDummyAction")
        .ok_or(E::Format("gohma: attack exit already in use"))?;
    let [timer] = a.find_els(COUNTER)[..] else { return Err(E::Format("gohma: expected one recovery timer")) };
    let (pose, _): (usize, usize) = a.parent_of(timer)?;
    let (branch, slot): (usize, usize) = a.parent_of(pose)?;
    if a.el_type(pose) != PARALLEL || !a.params[pose].group(2).iter().any(|p| a.prop_str(p.a as usize, "ASCommand") == Some("ChanceAfterAttack")) {
        return Err(E::Format("gohma: missing stationary post-claw pose"));
    }
    let s = |n: &str| -> String { format!("{SEED} {n}") };
    let beam_k: Vec<u8> = key(a, BEAM_KEY);
    let bone_k: Vec<u8> = key(a, EYE_BONE);
    let empty_k: Vec<u8> = key(a, "");

    let (q_split, q_aim): (usize, usize) = aim_from_bone(a, SEED, bone_k)?;

    let prep: usize = prepare_beam(a, &s("prepare"), &beam_k, &empty_k, q_split, q_aim)?;
    let fire: usize = shoot_beam(a, &s("fire"), &beam_k)?;
    let mut phases: Vec<usize> = Vec::new();
    for (phase, duration, delta) in [("charge", charge, START_YAW), ("burst", burst, END_YAW - START_YAW)] {
        let name: String = s(phase);
        let timer: usize = counter_node(a, &name, duration)?;
        let seed: String = format!("{name} heading");
        let mut forward: Spec = Spec::node("QueryActorGetForwardDir", &seed)
            .prop(1, "OutputOnlyOnEnter", flag(true)).out(4, "Forward");
        forward.role = QUERY;
        let heading: usize = a.add_node(&forward)?;
        let angle: usize = yaw(a, &name, duration, 0.0, delta * 0.25)?;
        let dir: usize = a.add_node(&Spec::query("QueryMathRotateVector3fAxisY", &format!("{name} direction"))
            .linked(2, "Rad", angle, 0).linked(4, "Vector3f", heading, 0).out(4, "Vector3f"))?;
        let turn: usize = a.add_node(&Spec::node("ExecutePhysicsSetForwardDir", &format!("{name} turn"))
            .prop(1, "IsDirZeroWhenLeave", flag(false)).linked(4, "Vector", dir, 0))?;
        let eye: usize = hold_start(a, &format!("{name} eye"), &beam_k, q_split, "Translation")?;
        phases.push(together(a, &format!("{name} motion"), &[timer, turn, eye])?);
    }
    let [toward] = a.find_els("QueryApproachDesiredRotation")[..] else { return Err(E::Format("gohma: expected one claw turn")) };
    let face: usize = a.add_node(&Spec::node("ExecutePhysicsSetForwardDir", &s("face"))
        .prop(1, "IsDirZeroWhenLeave", flag(false)).linked(4, "Vector", toward, 0))?;
    feed(a, toward, face, "Result")?;
    let lift: usize = counter_node(a, &s("lift"), 42.0)?;
    let settle: usize = together(a, &s("align"), &[lift, face])?;
    let mut poses: Vec<usize> = Vec::new();
    for (command, partial) in [("PreAttack", ""), ("PreAttack_MaterialAnim", "MaterialAnim"), ("AttackWait", ""), ("AttackWait_MaterialAnim", "MaterialAnim")] {
        let cmd: Vec<u8> = key(a, command);
        let layer: Vec<u8> = key(a, partial);
        poses.push(a.add_node(&Spec::node("OneShotASPlay", &s(command))
            .prop(1, "ExecuteEveryFrame", flag(false)).prop(1, "IsIgnoreSameCommand", flag(false))
            .prop(2, "PlayRate", 1f32.to_le_bytes().to_vec()).prop(3, "ASCommand", cmd).prop(3, "Partial", layer))?);
    }
    let stop: usize = sleep_beam(a, &s("stop"), &beam_k)?;
    let cycle: usize = sequence(a, &s("opening"), &[poses[0], poses[1], settle, poses[2], poses[3], prep, phases[0], fire, phases[1], stop, pose])?;
    a.params[branch].plugs[slot].a = cycle as u32;
    a.params[root].plugs[leave].a = sleep_beam(a, &s("leave"), &beam_k)? as u32;
    Ok(())
}

fn patched(es: &[Entry], path: &str, edit: impl FnOnce(&mut Ainb) -> Res<()>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(&get(es, path)?.data)?;
    edit(&mut a)?;
    rb::sound(&a, format_args!("gohma {path}: "), "; ")?;
    rb::graph(&a, rb::Keep::Links, E::Format("gohma: graph does not read back"))
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    let mut m: Made = Made::default();
    let mut t: Tables = Tables::load(rf, have)?;

    let beam_bz: Vec<u8> = read_z(rf, have, &pack_of(BEAM_BASE))?;
    let beam_braw: Vec<u8> = rf.zs.decompress(&beam_bz)?;
    let beam_base: Vec<Entry> = sarc::parse(&beam_braw)?;
    let beam_pid: u32 = dict_id(&beam_bz).unwrap_or(PACK_DICT);
    let beam_near: Vec<(String, usize)> = beam_base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let bb_tab: Vec<u8> = beam_bb_table(&get(&beam_base, BEAM_BB_TABLE_OWN)?.data)?;
    let bb_inf: Vec<u8> = beam_bb_info(&get(&beam_base, BEAM_BB_INFO_OWN)?.data)?;
    let beam_ap: Vec<u8> = pack::actor_param_with(BEAM_BASE, &[("BlackboardRef", format!("?{BEAM_BB_INFO_CLONE}"))])?;
    let mut beam_es: Vec<Entry> = beam_base.clone();
    beam_es.push(Entry { name: BEAM_BB_TABLE_CLONE.to_string(), data: bb_tab });
    beam_es.push(Entry { name: BEAM_BB_INFO_CLONE.to_string(), data: bb_inf });
    beam_es.push(Entry { name: actor_file(BEAM_CLASS), data: beam_ap });
    sweep(&mut beam_es, BEAM_CLASS, BURST)?;
    let beam_raw: Vec<u8> = sarc::write(&beam_es)?;
    for e in &beam_es[beam_base.len()..] {
        m.sizes.push((e.name.clone(), file_size(rst, &beam_near, &e.name, e.data.len())?));
    }
    packed(&mut m, BEAM_CLASS, &beam_raw, beam_pid)?;
    rows_by("gohma laser", &mut t.info, &mut t.game, BEAM_BASE, BEAM_CLASS, |own| heap(own, beam_braw.len(), beam_raw.len()), &[])?;
    tags(&mut t.tag, BEAM_BASE, BEAM_CLASS)?;

    let beamos_bz: Vec<u8> = read_z(rf, have, &pack_of(BEAMOS_BASE))?;
    let beamos_braw: Vec<u8> = rf.zs.decompress(&beamos_bz)?;
    let beamos_es: Vec<Entry> = sarc::parse(&beamos_braw)?;
    let beamos_near: Vec<(String, usize)> = beamos_es.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let shooter_data: Vec<u8> = shooter_param(&get(&beamos_es, SHOOTER_SRC)?.data)?;

    let gohma_bz: Vec<u8> = read_z(rf, have, &pack_of(BASE))?;
    let gohma_braw: Vec<u8> = rf.zs.decompress(&gohma_bz)?;
    let gohma_base: Vec<Entry> = sarc::parse(&gohma_braw)?;
    let gohma_pid: u32 = dict_id(&gohma_bz).unwrap_or(PACK_DICT);
    let gohma_near: Vec<(String, usize)> = gohma_base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let gohma_own: String = actor_file(BASE);
    let gohma_ap: Vec<u8> = gohma_actor_param(&get(&gohma_base, &gohma_own)?.data)?;
    let attack_data: Vec<u8> = patched(&gohma_base, BASIC_ATTACK_OWN, |a| {
        claw(a, WINDUP)?;
        eye_beam(a, CHARGE, BURST)
    })?;
    let circle_data: Vec<u8> = patched(&gohma_base, CIRCLE_SUMMON_OWN, |a| circle_summon(a, CEILING_WAIT_FRAMES))?;
    let mut gohma_es: Vec<Entry> = gohma_base.clone();
    replace_or_push(&mut gohma_es, SHOOTER_CLONE, shooter_data.clone());
    replace_or_push(&mut gohma_es, &gohma_own, gohma_ap.clone());
    replace_or_push(&mut gohma_es, BASIC_ATTACK_OWN, attack_data.clone());
    replace_or_push(&mut gohma_es, CIRCLE_SUMMON_OWN, circle_data.clone());
    let gohma_raw: Vec<u8> = sarc::write(&gohma_es)?;
    m.sizes.push((SHOOTER_CLONE.to_string(), file_size(rst, &beamos_near, SHOOTER_CLONE, shooter_data.len())?));
    for (p, len) in [
        (gohma_own.as_str(), gohma_ap.len()),
        (BASIC_ATTACK_OWN, attack_data.len()),
        (CIRCLE_SUMMON_OWN, circle_data.len()),
    ] {
        m.sizes.push((p.to_string(), file_size(rst, &gohma_near, p, len)?));
    }
    packed(&mut m, BASE, &gohma_raw, gohma_pid)?;
    let mut row: Node = rows::need(&t.info, BASE, ACTOR_INFO)?.clone();
    let new_heap: i32 = heap(rows::own_heap(&t.info, BASE)? + HEAP_ROOM, gohma_braw.len(), gohma_raw.len())?;
    pack::set_int(&mut row, HEAP, new_heap);
    rows::insert(&mut t.info, row)?;

    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("gohma laser recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn write_with(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    pack::write_staged_records(rf, pk, rst, "gohma laser: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    write_with(rf, pk, rst, &Layers::default()).map(|x| x.0)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::rsizetable;

    fn romfs() -> Option<Romfs> {
        let p: String = std::env::var("OOTRR_ROMFS").ok()?;
        Some(Romfs::open(&PB::from(p)).unwrap())
    }

    #[test]
    fn feat_gohma_laser_sweeps_once_before_native_recovery() {
        let Some(mut rf): Option<Romfs> = romfs() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst).unwrap();
        assert!(m.outs.iter().any(|o| o.path == pack_of(BEAM_CLASS)));
        assert!(m.outs.iter().any(|o| o.path == pack_of(BASE)));
        let g_out: &crate::staging::Out = m.outs.iter().find(|o| o.path == pack_of(BASE)).unwrap();
        let g_raw: Vec<u8> = rf.zs.decompress(&g_out.z).unwrap();
        let g_es: Vec<Entry> = sarc::parse(&g_raw).unwrap();
        let ba_raw: &[u8] = &get(&g_es, BASIC_ATTACK_OWN).unwrap().data;
        let ba: Ainb = Ainb::parse(ba_raw).unwrap();
        assert_eq!(crate::ainb::audit(&ba).len(), 0);
        assert_eq!(ba.find_els(PREPARE).len(), 1);
        assert_eq!(ba.find_els(SHOOT).len(), 1);
        let beam: &crate::staging::Out = m.outs.iter().find(|o| o.path == pack_of(BEAM_CLASS)).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&beam.z).unwrap()).unwrap();
        let sweep: Ainb = Ainb::parse(&get(&es, "AI/BeamosBeam_C_Gohma.root.ainb").unwrap().data).unwrap();
        assert!(crate::ainb::audit(&sweep).is_empty());
        assert_eq!(sweep.find_els("ExecuteActorForceSetMtx").len(), 1);
        assert_eq!(sweep.prop_bool(sweep.find_els(Q_MTX_SPLIT)[0], "OutputOnlyOnEnter"), Some(false));
        assert_eq!(sweep.prop_bool(sweep.find_els("QueryDungeonGetPlayerPos")[0], "OutputOnlyOnEnter"), Some(true));
        assert_eq!(sweep.prop_bool(sweep.find_els("QueryMathCalcDirAndDistToTarget")[0], "CalcOnXZPlane"), Some(false));
        assert_eq!(ba.find_els(SLEEP).len(), 2);
        assert!(ba.find_els(COUNTER).iter().any(|&i| ba.prop_f32(i, "BaseFrameTime") == Some(120.0)));
        let cs_raw: &[u8] = &get(&g_es, CIRCLE_SUMMON_OWN).unwrap().data;
        let cs: Ainb = Ainb::parse(cs_raw).unwrap();
        assert_eq!(crate::ainb::audit(&cs).len(), 0);
    }
}
