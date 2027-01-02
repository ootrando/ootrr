use super::chains::{find_bb_bool_table, original_graph, parse_tune, pose, tuned_copy};
use super::combat::{attach_shooter_pack, derived_projectile_name, Conversion, CONVERSION_ELEMENTS};
use super::feints::{build_play, counter, dispatch_in_root, patch_dispatch, run_of, timed, IDLE};
use super::poe::add_modc;
use super::steer::{aim_bone, bone_matrix, f32_le, face_target, hold_bone, live_target, s32_le, toward, MAT33, MAT34, U32_PTR, VEC3};
use super::*;
use crate::ainb::graft::{add_command, valid_command_name};
use crate::difficulty::elink::{self, Link};

pub(super) const STATE: u16 = 500;
const MODULE_CALL: u8 = 2;
const OVERWRITE: &str = "bb::OverwriteParam";
const RESET_SPEED: &str = "Cct.ResetForwardSpeed.module";
const PREPARE: &str = "ExecuteShooterPrepare";
const SHOOT: &str = "OneShotShooterShoot";
const SLEEP_PREPARED: &str = "OneShotPrapreShooterSleep";
const HAS_PREPARED: &str = "QueryShooterHasPreparedActor";

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "projectile_attack",
    name: "Projectile Attack",
    summary: "Give an enemy a new ranged attack, next to any projectile it already has: stop and face the target, show a borrowed projectile on a bone, shoot it at the target, then leave an opening.",
    params: &[
        ParamDef { key: "trigger", title: "Trigger action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "Action command whose pool the shot joins." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Shot"), tried: Tried::No, choices: &[], note: "Variation suffix of the new command (<verb>:<variation>)." },
        ParamDef { key: "chance", title: "Shot chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(25), tried: Tried::No, choices: &[], note: "0 to 100 chance to shoot instead of the trigger action." },
        ParamDef { key: "donor_actor", title: "Shooter donor actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_Poe_Hyrule"), tried: Tried::No, choices: &[], note: "Actor whose ShooterParam is copied onto this enemy." },
        ParamDef { key: "donor_projectile", title: "Donor projectile actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PoeHyrule_Bullet_FireBall"), tried: Tried::No, choices: &[], note: "Projectile actor cloned for this enemy. Its own flight and range are kept." },
        ParamDef { key: "projectile_name", title: "Projectile name override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Leave empty to derive a unique projectile name from the enemy id." },
        ParamDef { key: "slot", title: "Shooter slot name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("FireBall"), tried: Tried::No, choices: &[], note: "Name whose hash is the KeyHash of the donor's first shooter setting." },
        ParamDef { key: "bone", title: "Muzzle bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Head"), tried: Tried::No, choices: &[], note: "Bone of this enemy that holds the projectile until the shot." },
        ParamDef { key: "lead_step", title: "Lead action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional action command of this enemy played in full before the charge (for example BackFlip, to gain distance). Leave empty to charge at once." },
        ParamDef { key: "charge", title: "Charge length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(36), tried: Tried::No, choices: &[], note: "12 to 120 frames of standing still with the projectile in view." },
        ParamDef { key: "charge_as", title: "Charge AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::No, choices: &[], note: "ASCommand played during the charge." },
        ParamDef { key: "charge_fx", title: "Charge effect key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional effect key of this enemy's own effect user, started with the charge and faded out after the shot or when the attack is interrupted." },
        ParamDef { key: "face_frames", title: "Turn length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to 120. The enemy stops turning after this many frames of the charge. 0, or the charge length or more, turns for the whole charge." },
        ParamDef { key: "face_bone", title: "Turning bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Leave empty to turn the whole enemy. For a rooted enemy that never turns its body (Deku Baba), name the bone to aim at the target with ExecutePhysicsBoneMatrixControl (for example Body_Root). The bone then holds its heading until the opening ends." },
        ParamDef { key: "speed", title: "Shot speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::No, choices: &[], note: "1 to 40 metres a second towards the target." },
        ParamDef { key: "follow", title: "Follow-through", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to 120 frames to keep the charge animation after the shot, before the opening. 0 goes straight to the opening." },
        ParamDef { key: "recovery", title: "Opening", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(48), tried: Tried::No, choices: &[], note: "12 to 120 frames after the shot." },
        ParamDef { key: "recover_as", title: "Opening AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::No, choices: &[], note: "ASCommand played during the opening." },
        ParamDef { key: "require_bool", title: "Require blackboard bool", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional BlackboardParamTable bool key. The shot is never picked while it differs from Required bool value. Needs a fight graph that invokes the trigger itself." },
        ParamDef { key: "require_value", title: "Required bool value", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::No, choices: &[], note: "Required bool value when Require blackboard bool is set." },
        ParamDef { key: "in_action_root", title: "Dispatch in ActionRoot", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Pick the shot inside ActionRoot instead of editing LandBattle. Cannot be used with Require blackboard bool." },
        ParamDef { key: "hop_step", title: "Hop action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ActionRoot command (for example BasicAttack) to run instead of the standing charge. The enemy never turns by itself, and Charge length and Charge AS command are unused." },
        ParamDef { key: "hop_tune", title: "Hop action tuning", unit: Unit::Text, ty: Type::StrList, default: ParamDefault::StrList(&[]), tried: Tried::No, choices: &[], note: "Optional list of <property>=<0 to 300> values set on the private copy of Hop action (for example CurvePlayFrame=34)." },
        ParamDef { key: "fire_at", title: "Hop fire frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "1 to 180 frames into Hop action before the shot. Nothing is shot if the action ends first. Leave 0 without Hop action." },
        ParamDef { key: "element", title: "Projectile element", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: CONVERSION_ELEMENTS, note: "Leave empty to keep the donor's element. Ice also puts out a burning donor projectile." },
        ParamDef { key: "damage", title: "Projectile damage", unit: Unit::None, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to keep the donor's damage, or 1 to 80. 4 is one heart." },
        ParamDef { key: "elink_user", title: "Projectile effect user", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Leave empty to keep the donor's look, or name an effect user of the game (for example Twinrova_Bullet_IceBullet). Sound and flight stay the donor's." },
    ],
    heap_extra: 0x28000,
};

struct Shot<'a> {
    slot: &'a str,
    bone: &'a str,
    lead: Option<usize>,
    charge: i32,
    charge_as: &'a str,
    charge_fx: &'a str,
    face_frames: i32,
    face_bone: &'a str,
    speed: f32,
    follow: i32,
    recovery: i32,
    recover_as: &'a str,
    hop: Option<Hop>,
}

struct Hop {
    node: usize,
    fire_at: i32,
}

fn key(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn prepare(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let slot: Vec<u8> = key(a, shot.slot);
    let bone: Vec<u8> = key(a, shot.bone);
    a.add_node(
        &Spec::node(PREPARE, seed)
            .prop(1, "IsSuccessOnPrepare", hook::flag(false))
            .idle(0, "ShootedIndex", s32_le(-1))
            .idle(1, "IsEnabledAttention", hook::flag(false))
            .constant(1, "IsSetParentChildDependency", hook::flag(true))
            .idle(2, "PrepareScale", f32_le(-1.0))
            .constant(3, "ActorName", slot)
            .constant(3, "TrackBoneName", bone)
            .constant(VEC3, "PreparePos", vec![0; 12])
            .idle_ptr("OverwriteParam", OVERWRITE)
            .idle_ptr("PrepareRot", MAT33)
            .spare(0, "ShootableIndex"),
    )
}

fn velocity(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let bone: Vec<u8> = key(a, shot.bone);
    let matrix: usize = bone_matrix(a, &format!("{seed} bone"), bone)?;
    let muzzle: usize = a.add_node(
        &Spec::query("QueryMathMtx34fToVec3fMat33f", &format!("{seed} muzzle"))
            .linked_ptr("Matrix34f", MAT34, matrix)
            .spare(VEC3, "Translation")
            .spare_ptr("Rotation", MAT33),
    )?;
    backup::feed(a, matrix, muzzle, "Mat34F")?;
    let target: usize = live_target(a, &format!("{seed} target"))?;
    let dir: usize = toward(a, &format!("{seed} direction"), false, (muzzle, "Translation"), (target, "LastUpdatedAttackPos"))?;
    let vel: usize = a.add_node(
        &Spec::query("QueryMathMulF32AndVector3f", &format!("{seed} velocity"))
            .constant(2, "F32", f32_le(shot.speed))
            .idle(VEC3, "Vector", vec![0; 12])
            .spare(VEC3, "Vector"),
    )?;
    a.feed(vel, VEC3, "Vector", dir, "TargetDirection")?;
    Ok(vel)
}

fn shoot(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let vel: usize = velocity(a, &format!("{seed} aim"), shot)?;
    let slot: Vec<u8> = key(a, shot.slot);
    let fire: usize = a.add_node(
        &Spec::node(SHOOT, seed)
            .prop(1, "ExecuteEveryFrame", hook::flag(false))
            .idle(0, "ActorIndex", s32_le(-1))
            .idle(0, "AddDamage", s32_le(0))
            .idle(0, "AttackParamAttackType", s32_le(1))
            .idle(0, "LayerSensor", s32_le(8))
            .idle(1, "IsAddBaseAttack", hook::flag(false))
            .constant(1, "IsSetLayerSensorFromAffiliation", hook::flag(true))
            .idle(2, "DamageRate", f32_le(1.0))
            .constant(3, "ActorName", slot)
            .idle(VEC3, "InitAngularVel", vec![0; 12])
            .idle(VEC3, "InitVel", vec![0; 12])
            .idle_ptr("ActorNameHash", U32_PTR)
            .idle_ptr("OverwriteParam", OVERWRITE),
    )?;
    a.feed(fire, VEC3, "InitVel", vel, "Vector")?;
    Ok(fire)
}

fn sleep_unfired(a: &mut Ainb, seed: &str) -> Res<usize> {
    let held: usize = a.add_node(&Spec::query(HAS_PREPARED, &format!("{seed} held")).out(1, "HasPreparedActor").spare_ptr("ActorNameHash", U32_PTR))?;
    let sleep: usize = a.add_node(&Spec::node(SLEEP_PREPARED, &format!("{seed} sleep")).prop(1, "ExecuteEveryFrame", hook::flag(false)))?;
    let none: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} none")))?;
    a.add_node(&hook::switch(seed, held, sleep, none))
}

fn face_during(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let face: usize = face_target(a, seed)?;
    if shot.face_frames <= 0 || shot.face_frames >= shot.charge {
        return Ok(face);
    }
    let t: usize = a.add_node(&counter(&format!("{seed} turn timer"), shot.face_frames as f32))?;
    let turn: usize = a.add_node(&timed(&format!("{seed} turn window"), &[t, face]))?;
    let still: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} turn done")))?;
    a.add_node(&run_of(&format!("{seed} turn then hold"), &[turn, still], false))
}

fn aim_then_hold(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let frames: i32 = if (1..shot.charge).contains(&shot.face_frames) { shot.face_frames } else { shot.charge };
    let t: usize = a.add_node(&counter(&format!("{seed} timer"), frames as f32))?;
    let aim: usize = aim_bone(a, &format!("{seed} aim"), shot.face_bone)?;
    let turn: usize = a.add_node(&timed(&format!("{seed} window"), &[t, aim]))?;
    let keep: usize = hold_bone(a, &format!("{seed} keep"), shot.face_bone)?;
    let run_seed: String = format!("{seed} aim then hold");
    let mut run: Spec = run_of(&run_seed, &[turn, keep], false);
    for x in run.props.iter_mut().filter(|x| x.1 == "IsUpdateNextInFrame") {
        x.2 = hook::flag(true);
    }
    a.add_node(&run)
}

fn follow_through(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let t: usize = a.add_node(&counter(&format!("{seed} timer"), shot.follow as f32))?;
    let cmd: u32 = a.pool.add(shot.charge_as);
    let empty: u32 = a.pool.add("");
    let play: usize = a.add_node(&build_play(&format!("{seed} anim"), cmd, empty, true))?;
    a.add_node(&timed(seed, &[t, play]))
}

fn standing_shot(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<Vec<usize>> {
    let timer: usize = a.add_node(&counter(&format!("{seed} charge timer"), shot.charge as f32))?;
    let cmd: u32 = a.pool.add(shot.charge_as);
    let empty: u32 = a.pool.add("");
    let play: usize = a.add_node(&build_play(&format!("{seed} charge anim"), cmd, empty, false))?;
    let mut parts: Vec<usize> = vec![timer, play];
    if shot.face_bone.is_empty() {
        parts.push(face_during(a, &format!("{seed} charge"), shot)?);
    }
    parts.push(prepare(a, &format!("{seed} prepare"), shot)?);
    if !shot.charge_fx.is_empty() {
        parts.push(fx::cue(a, &format!("{seed} charge glow"), shot.charge_fx)?);
    }
    let charge: usize = a.add_node(&timed(&format!("{seed} charge"), &parts))?;
    let fire: usize = shoot(a, &format!("{seed} shoot"), shot)?;
    let mut steps: Vec<usize> = shot.lead.into_iter().chain([charge, fire]).collect();
    if shot.follow > 0 {
        steps.push(follow_through(a, &format!("{seed} follow"), shot)?);
    }
    Ok(steps)
}

fn hop_shot(a: &mut Ainb, seed: &str, shot: &Shot, hop: &Hop) -> Res<usize> {
    let timer: usize = a.add_node(&counter(&format!("{seed} fire timer"), hop.fire_at as f32))?;
    let hold: usize = prepare(a, &format!("{seed} prepare"), shot)?;
    let wait: usize = a.add_node(&timed(&format!("{seed} fire wait"), &[timer, hold]))?;
    let fire: usize = shoot(a, &format!("{seed} shoot"), shot)?;
    let rest: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} fire done")))?;
    let branch: usize = a.add_node(&run_of(&format!("{seed} fire branch"), &[wait, fire, rest], false))?;
    a.add_node(&timed(&format!("{seed} hop"), &[hop.node, branch]))
}

fn build(a: &mut Ainb, seed: &str, shot: &Shot) -> Res<usize> {
    let reset_file: String = format!("{RESET_SPEED}.ainb");
    if !files(a).contains(&reset_file.as_str()) {
        add_modc(a, &reset_file)?;
    }
    let reset_seed: String = format!("{seed} stop");
    let mut stop: Spec = Spec::node(RESET_SPEED, &reset_seed);
    stop.role = MODULE_CALL;
    let enter: usize = a.add_node(&stop)?;
    let mut steps: Vec<usize> = match shot.hop.as_ref() {
        Some(hop) => shot.lead.into_iter().chain([hop_shot(a, seed, shot, hop)?]).collect(),
        None => standing_shot(a, seed, shot)?,
    };
    let mut open: usize = pose(a, &format!("{seed} opening"), shot.recovery, shot.recover_as)?;
    let mut leave: usize = sleep_unfired(a, &format!("{seed} leave"))?;
    if !shot.charge_fx.is_empty() {
        let after: usize = fx::fade(a, &format!("{seed} glow end"), shot.charge_fx)?;
        open = a.add_node(&timed(&format!("{seed} opening and glow end"), &[open, after]))?;
        let cut: usize = fx::fade(a, &format!("{seed} glow cut"), shot.charge_fx)?;
        leave = a.add_node(&hook::both(&format!("{seed} leave and glow cut"), leave, cut))?;
    }
    steps.push(open);
    let mut update: usize = hook::sequence(a, &format!("{seed} steps"), &steps)?;
    if !shot.face_bone.is_empty() {
        let heading: usize = aim_then_hold(a, &format!("{seed} heading"), shot)?;
        update = a.add_node(&timed(&format!("{seed} aimed steps"), &[update, heading]))?;
    }
    a.add_node(
        &Spec::composite(STATE, seed)
            .prop(0, "ChildStateSyncPolicy", s32_le(0))
            .kid(enter, "Enter")
            .kid(update, "Update")
            .kid(leave, "Leave"),
    )
}

fn has_effect(es: &[Entry], rf: &mut Romfs, base: &str, key: &str) -> Result<bool, Fail> {
    let Some(path) = refd_opt(es, &pk::actor_file(base), "Components/ELinkRef") else {
        return Ok(false);
    };
    let file: By = By::parse(&find_entry(es, &path)?.data)?;
    let Some(user) = file.root.get("UserName").and_then(Nd::as_str) else {
        return Ok(false);
    };
    let link: Link = Link::parse(&rf.read_zs(elink::FILE)?)?;
    Ok(link.user(user).and_then(|u| link.find_key(u, key)).is_some())
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at).at_card(CARD.id);
    let trigger: String = param_str(&CARD, values, "trigger", at)?;
    let variation: String = param_str(&CARD, values, "variation", at)?;
    let chance: i32 = param_s32(&CARD, values, "chance", at)?;
    let donor_actor: String = param_str(&CARD, values, "donor_actor", at)?;
    let donor_projectile: String = param_str(&CARD, values, "donor_projectile", at)?;
    let raw_name: String = param_str(&CARD, values, "projectile_name", at)?;
    let slot: String = param_str(&CARD, values, "slot", at)?;
    let bone: String = param_str(&CARD, values, "bone", at)?;
    let lead_step: String = param_str(&CARD, values, "lead_step", at)?;
    let charge: i32 = param_s32(&CARD, values, "charge", at)?;
    let charge_as: String = param_str(&CARD, values, "charge_as", at)?;
    let charge_fx: String = param_str(&CARD, values, "charge_fx", at)?;
    let face_frames: i32 = param_s32(&CARD, values, "face_frames", at)?;
    let face_bone: String = param_str(&CARD, values, "face_bone", at)?;
    let speed: f32 = param_f32(&CARD, values, "speed", at)?;
    let follow: i32 = param_s32(&CARD, values, "follow", at)?;
    let recovery: i32 = param_s32(&CARD, values, "recovery", at)?;
    let recover_as: String = param_str(&CARD, values, "recover_as", at)?;
    let require_bool: String = param_str(&CARD, values, "require_bool", at)?;
    let require_value: bool = param_bool(&CARD, values, "require_value", at)?;
    let element: String = param_str(&CARD, values, "element", at)?;
    let damage: i32 = param_s32(&CARD, values, "damage", at)?;
    let elink_user: String = param_str(&CARD, values, "elink_user", at)?;
    if !(12..=120).contains(&charge) || !(12..=120).contains(&recovery) || !(0..=100).contains(&chance) || !(1.0..=40.0).contains(&speed) {
        return Err(refuse("Use 12 to 120 frames for charge and recovery, 0 to 100 for chance and 1 to 40 for speed".into()).into());
    }
    if !(0..=120).contains(&follow) || !(0..=120).contains(&face_frames) {
        return Err(refuse("Use 0 to 120 frames for follow and face_frames".into()).into());
    }
    let in_action_root: bool = param_bool(&CARD, values, "in_action_root", at)?;
    let hop_step: String = param_str(&CARD, values, "hop_step", at)?;
    let hop_tune: Vec<String> = param_str_list(&CARD, values, "hop_tune", at)?;
    let fire_at: i32 = param_s32(&CARD, values, "fire_at", at)?;
    if in_action_root && !require_bool.is_empty() {
        return Err(refuse("in_action_root cannot be combined with require_bool".into()).into());
    }
    if hop_step.is_empty() {
        if fire_at != 0 || !hop_tune.is_empty() {
            return Err(refuse("fire_at and hop_tune need a hop_step".into()).into());
        }
    } else {
        if !(1..=180).contains(&fire_at) {
            return Err(refuse("Use 1 to 180 frames for fire_at with hop_step".into()).into());
        }
        if follow > 0 || face_frames > 0 {
            return Err(refuse("hop_step cannot be combined with follow or face_frames".into()).into());
        }
        if !charge_fx.is_empty() {
            return Err(refuse("hop_step cannot be combined with charge_fx".into()).into());
        }
        if !face_bone.is_empty() {
            return Err(refuse("hop_step cannot be combined with face_bone".into()).into());
        }
    }
    let mut tune: Vec<(&str, f32)> = Vec::new();
    for s in &hop_tune {
        tune.push(parse_tune(s).ok_or_else(|| refuse(format!("Invalid hop_tune entry {s:?}: use <property>=<0 to 300>")))?);
    }
    for (name, v) in [("slot", &slot), ("bone", &bone), ("charge_as", &charge_as), ("recover_as", &recover_as)] {
        if v.is_empty() || v.len() > 64 || !v.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refuse(format!("Invalid {name} {v:?}")).into());
        }
    }
    if face_bone.len() > 64 || !face_bone.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(refuse(format!("Invalid face_bone {face_bone:?}")).into());
    }
    let verb: &str = trigger.split_once(':').map_or(trigger.as_str(), |(v, _)| v);
    let command: String = format!("{verb}:{variation}");
    if variation.is_empty() || variation.contains(':') || !valid_command_name(&command) {
        return Err(refuse(format!("Invalid variation name {variation:?}")).into());
    }
    if !require_bool.is_empty() && find_bb_bool_table(es, st, &require_bool).is_none() {
        return Err(refuse(format!("no BlackboardParamTable bool {require_bool}")).into());
    }
    if st.actor_refs.contains_key("ShooterRef") {
        return Err(refuse("an earlier card already changed the enemy's shooter".into()).into());
    }
    if !charge_fx.is_empty() && !has_effect(es, rf, &n.base, &charge_fx)? {
        return Err(refuse(format!("the enemy's effect user has no key {charge_fx:?}")).into());
    }
    let projectile: String = derived_projectile_name(&donor_projectile, &n.enemy, &raw_name);
    let convert: Conversion = Conversion { element: &element, damage, elink_user: &elink_user, spare_enemies: false };
    let donor_slot: Option<u32> = attach_shooter_pack(&CARD, es, rf, n, st, at, &donor_actor, &donor_projectile, &projectile, 1.0, 1.0, 1.0, 1, &convert, true)?;
    if donor_slot != Some(murmur3_32(slot.as_bytes(), 0)) {
        return Err(refuse(format!("the first shooter setting of {donor_actor} is not named {slot}")).into());
    }
    let (path, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let hop_root: Option<usize> = if hop_step.is_empty() {
        None
    } else {
        let original: Ainb = original_graph(es, rf, st, &path)?;
        Some(original.cmd_root(&hop_step).ok_or_else(|| refuse(format!("no {hop_step} action")))?)
    };
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("Missing action root graph"))?;
    if a.cmd_root(&trigger).is_none() {
        return Err(refuse(format!("no {trigger} action")).into());
    }
    if a.cmd_root(&command).is_some() {
        return Err(refuse(format!("{command} already exists in ActionRoot")).into());
    }
    let seed: String = format!("{} shot {command}", n.enemy);
    let lead: Option<usize> = if lead_step.is_empty() {
        None
    } else {
        let step: usize = a.cmd_root(&lead_step).ok_or_else(|| refuse(format!("no {lead_step} action to lead with")))?;
        tuned_copy(a, step, &[], &format!("{seed} lead"))?
    };
    let hop: Option<Hop> = match hop_root {
        Some(el) => {
            let node: usize = tuned_copy(a, el, &tune, &format!("{seed} hop step"))?
                .ok_or_else(|| refuse(format!("{hop_step} lacks a property named in hop_tune {hop_tune:?}")))?;
            Some(Hop { node, fire_at })
        }
        None => None,
    };
    let shot: Shot = Shot { slot: &slot, bone: &bone, lead, charge, charge_as: &charge_as, charge_fx: &charge_fx, face_frames, face_bone: &face_bone, speed, follow, recovery, recover_as: &recover_as, hop };
    let state: usize = build(a, &seed, &shot)?;
    add_command(a, &command, state, &format!("{seed} cmd"))?;
    if in_action_root {
        dispatch_in_root(a, &trigger, &format!("{seed} root"), &[state], chance)?;
        return Ok(());
    }
    let specs: Vec<(String, i32, f32)> = vec![(variation.clone(), 0, 1.0)];
    let guard: Option<(&str, bool)> = (!require_bool.is_empty()).then_some((require_bool.as_str(), require_value));
    if !patch_dispatch(es, rf, n, st, &trigger, &variation, &specs, chance, None, false, guard)? {
        return Err(refuse(format!("LandBattle has no {trigger} invoke or ActionVerbContainerSelector entry")).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::super::combat::waits_for_request;
    use super::*;
    use crate::ainb::audit;
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{Change, Recipe, FORMAT_V2};
    use crate::sarc;

    fn romfs() -> Option<Romfs> {
        let dir: PB = ootrr_game::test_romfs::path();
        if !dir.join("Pack").is_dir() {
            return None;
        }
        Romfs::open(&dir).ok()
    }

    fn pack_of(rf: &mut Romfs, actor: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(actor)).unwrap()).unwrap()
    }

    fn recipe_v2(enemy: &str, base: &str, changes: Vec<Change>) -> Recipe {
        Recipe {
            format: FORMAT_V2,
            enemy: enemy.to_string(),
            base: base.to_string(),
            changes,
            enhanced: Vec::new(),
            multiplayer: Vec::new(),
            inherit_base_layers: true,
            layout: None,
        }
    }

    #[test]
    fn feat_projectile_attack_builds_audited_shot_with_bool_guard() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Keese_Fire");
        let ch: Change = Change::Behavior {
            id: "spit".to_string(),
            card: "projectile_attack".to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Spit")),
                ("chance".to_string(), J::Int(30)),
                ("bone".to_string(), J::from("Head")),
                ("charge_as".to_string(), J::from("Wait")),
                ("recover_as".to_string(), J::from("Wait")),
                ("require_bool".to_string(), J::from("IsFireKeese")),
                ("require_value".to_string(), J::Bool(true)),
            ],
        };
        let r: Recipe = recipe_v2("Enemy_Keese_Fire", "Enemy_Keese_Fire", vec![ch]);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        assert_eq!(ap.extra_packs.len(), 1);
        assert_eq!(ap.heap_extra, CARD.heap_extra);
        let mut saw_cmd: bool = false;
        for e in &ap.entries {
            if !e.name.ends_with(".ainb") {
                continue;
            }
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {:?}", e.name, errs);
            if a.cmd_root("BasicAttack:Spit").is_some() {
                saw_cmd = true;
            }
        }
        assert!(saw_cmd, "BasicAttack:Spit missing from ActionRoot");
    }

    fn dinolfos_breath(rf: &mut Romfs, extra: &[(&str, i64)]) -> Result<Applied, Fail> {
        let es: Vec<Entry> = pack_of(rf, "Enemy_Dinolfos");
        let mut values: Vec<(String, J)> = vec![
            ("trigger".to_string(), J::from("RushAttack")),
            ("variation".to_string(), J::from("Breath")),
            ("bone".to_string(), J::from("Chin")),
            ("charge".to_string(), J::Int(40)),
            ("charge_as".to_string(), J::from("Uproar")),
        ];
        values.extend(extra.iter().map(|(k, v)| (k.to_string(), J::Int(*v))));
        let ch: Change = Change::Behavior { id: "breath".to_string(), card: CARD.id.to_string(), values };
        apply_recipe(&es, &recipe_v2("Enemy_Dinolfos", "Enemy_Dinolfos", vec![ch]), rf)
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(2).iter().map(|p| p.a as usize).collect()
    }

    fn breath_steps(ap: &Applied) -> (Ainb, Vec<usize>) {
        for e in ap.entries.iter().filter(|e| ap.own.contains(&e.name) && e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            if a.cmd_root("RushAttack:Breath").is_some() {
                let shots: Vec<usize> = a.find_els(SHOOT);
                assert_eq!(shots.len(), 1);
                let (seq, _): (usize, usize) = a.parent_of(shots[0]).unwrap();
                let steps: Vec<usize> = kids(&a, seq);
                return (a, steps);
            }
        }
        panic!("RushAttack:Breath missing from ActionRoot")
    }

    #[test]
    fn feat_projectile_follow_and_face_frames_bound_the_turn_and_hold_the_pose() {
        let Some(mut rf) = romfs() else { return };
        let ap: Applied = dinolfos_breath(&mut rf, &[("follow", 18), ("face_frames", 28)]).unwrap();
        let (a, steps): (Ainb, Vec<usize>) = breath_steps(&ap);
        assert_eq!(steps.len(), 4);
        assert_eq!(a.el_name(steps[1]), SHOOT);
        let charge: Vec<usize> = kids(&a, steps[0]);
        assert_eq!(charge.len(), 4);
        assert_eq!(a.prop_f32(charge[0], "BaseFrameTime"), Some(40.0));
        assert_eq!(a.prop_str(charge[1], "ASCommand"), Some("Uproar"));
        assert_eq!(a.prop_bool(charge[1], "IsIgnoreSameCommand"), Some(false));
        let turn: Vec<usize> = kids(&a, charge[2]);
        assert_eq!(turn.len(), 2);
        let window: Vec<usize> = kids(&a, turn[0]);
        assert_eq!(a.prop_f32(window[0], "BaseFrameTime"), Some(28.0));
        assert_eq!(a.el_name(window[1]), "ExecutePhysicsSetForwardDir");
        assert_eq!(a.el_name(turn[1]), IDLE, "the turn branch must stay busy or it ends the charge early");
        assert_eq!(a.el_name(charge[3]), PREPARE);
        let follow: Vec<usize> = kids(&a, steps[2]);
        assert_eq!(a.prop_f32(follow[0], "BaseFrameTime"), Some(18.0));
        assert_eq!(a.prop_str(follow[1], "ASCommand"), Some("Uproar"));
        assert_eq!(a.prop_bool(follow[1], "IsIgnoreSameCommand"), Some(true));
        assert_eq!(a.prop_str(kids(&a, steps[3])[1], "ASCommand"), Some("Wait"));
    }

    #[test]
    fn feat_projectile_follow_and_face_frames_default_to_the_plain_shot() {
        let Some(mut rf) = romfs() else { return };
        let plain: Applied = dinolfos_breath(&mut rf, &[]).unwrap();
        let (a, steps): (Ainb, Vec<usize>) = breath_steps(&plain);
        assert_eq!(steps.len(), 3);
        assert_eq!(a.el_name(kids(&a, steps[0])[2]), "ExecutePhysicsSetForwardDir");
        for face in [0, 40, 120] {
            let same: Applied = dinolfos_breath(&mut rf, &[("follow", 0), ("face_frames", face)]).unwrap();
            assert_eq!(same.entries.len(), plain.entries.len());
            for (x, y) in same.entries.iter().zip(&plain.entries) {
                assert_eq!((&x.name, &x.data), (&y.name, &y.data), "face_frames {face}");
            }
        }
        for bad in [("follow", -1), ("follow", 121), ("face_frames", -1), ("face_frames", 121)] {
            assert!(dinolfos_breath(&mut rf, &[bad]).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn feat_projectile_attack_refuses_wrong_slot_and_second_shooter() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Keese_Fire");
        let bad_slot: Change = Change::Behavior {
            id: "bad_slot".to_string(),
            card: "projectile_attack".to_string(),
            values: vec![
                ("variation".to_string(), J::from("Spit")),
                ("slot".to_string(), J::from("WrongSlot")),
            ],
        };
        assert!(apply_recipe(&es, &recipe_v2("Enemy_Keese_Fire", "Enemy_Keese_Fire", vec![bad_slot]), &mut rf).is_err());

        let first: Change = Change::Behavior {
            id: "s1".to_string(),
            card: "projectile_attack".to_string(),
            values: vec![("variation".to_string(), J::from("Spit1"))],
        };
        let second: Change = Change::Behavior {
            id: "s2".to_string(),
            card: "projectile_attack".to_string(),
            values: vec![("variation".to_string(), J::from("Spit2"))],
        };
        assert!(apply_recipe(&es, &recipe_v2("Enemy_Keese_Fire", "Enemy_Keese_Fire", vec![first, second]), &mut rf).is_err());
    }

    fn armos_card(rf: &mut Romfs, card: &str, extra: &[(&str, J)]) -> Result<Applied, Fail> {
        let es: Vec<Entry> = pack_of(rf, "Enemy_Amos");
        let mut values: Vec<(String, J)> = vec![("trigger".to_string(), J::from("BasicAttack")), ("variation".to_string(), J::from("Test"))];
        values.extend(extra.iter().map(|(k, v)| (k.to_string(), v.clone())));
        let ch: Change = Change::Behavior { id: "test".to_string(), card: card.to_string(), values };
        apply_recipe(&es, &recipe_v2("Enemy_Amos", "Enemy_Amos", vec![ch]), rf)
    }

    fn module_call(a: &Ainb, step: usize) -> usize {
        let calls: Vec<usize> = kids(a, step).into_iter().filter(|&i| a.el_name(i).ends_with(".module")).collect();
        assert_eq!(calls.len(), 1);
        calls[0]
    }

    fn move_distances(a: &Ainb) -> Vec<f32> {
        (0..a.els.len()).filter_map(|i| a.prop_f32(i, "MoveDistance")).collect()
    }

    #[test]
    fn feat_hop_shot_and_back_hop_build_audited_graphs_without_face_target() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Amos");
        let quake: Change = Change::Behavior {
            id: "quake".to_string(),
            card: CARD.id.to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Quake")),
                ("chance".to_string(), J::Int(30)),
                ("bone".to_string(), J::from("Skl_Root")),
                ("hop_step".to_string(), J::from("BasicAttack")),
                ("hop_tune".to_string(), J::Arr(vec![J::from("CurvePlayFrame=34"), J::from("JumpBaseHeight=1.7")])),
                ("fire_at".to_string(), J::Int(40)),
                ("in_action_root".to_string(), J::Bool(true)),
            ],
        };
        let recoil: Change = Change::Behavior {
            id: "recoil".to_string(),
            card: "attack_chain".to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Recoil")),
                ("chance".to_string(), J::Int(30)),
                ("steps".to_string(), J::Arr(vec![J::from("BasicAttack"), J::from("BasicAttack")])),
                ("back_hop".to_string(), J::Num(1.5)),
                ("in_action_root".to_string(), J::Bool(true)),
            ],
        };
        let ap: Applied = apply_recipe(&es, &recipe_v2("Enemy_Amos", "Enemy_Amos", vec![recoil, quake]), &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let mut root: Option<Ainb> = None;
        for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            if a.cmd_root("BasicAttack:Quake").is_some() {
                root = Some(a);
            }
        }
        let a: Ainb = root.unwrap();
        assert!(a.find_els("ExecutePhysicsSetForwardDir").is_empty());
        let state: usize = a.cmd_root("BasicAttack:Quake").unwrap();
        let steps: Vec<usize> = kids(&a, kids(&a, state)[1]);
        assert_eq!(steps.len(), 2);
        let hop: Vec<usize> = kids(&a, steps[0]);
        let slam: usize = module_call(&a, hop[0]);
        assert_eq!(a.el_name(slam), "Amos.action.walk.module");
        assert_eq!(a.prop_f32(slam, "CurvePlayFrame"), Some(34.0));
        assert_eq!(a.prop_f32(slam, "JumpBaseHeight"), Some(1.7));
        let fire: Vec<usize> = kids(&a, hop[1]);
        assert_eq!(a.prop_f32(kids(&a, fire[0])[0], "BaseFrameTime"), Some(40.0));
        assert_eq!(a.el_name(fire[1]), SHOOT);
        assert_eq!(a.el_name(fire[2]), IDLE);
        let rec: Vec<usize> = kids(&a, a.cmd_root("BasicAttack:Recoil").unwrap());
        let clone: String = format!("{AI_DIR}{}.ainb", a.el_name(module_call(&a, rec[0])));
        assert_ne!(clone, "AI/Amos.action.walk.module.ainb");
        let reversed: &Entry = ap.entries.iter().find(|e| e.name == clone).unwrap();
        assert_eq!(move_distances(&Ainb::parse(&reversed.data).unwrap()), vec![-1.5]);
        let vanilla: &Entry = es.iter().find(|e| e.name == "AI/Amos.action.walk.module.ainb").unwrap();
        let kept: &Entry = ap.entries.iter().find(|e| e.name == "AI/Amos.action.walk.module.ainb").unwrap();
        assert_eq!(kept.data, vanilla.data);
    }

    #[test]
    fn feat_hop_shot_refuses_bad_or_mixed_values() {
        let Some(mut rf) = romfs() else { return };
        let hop: Vec<(&str, J)> = vec![
            ("bone", J::from("Skl_Root")),
            ("hop_step", J::from("BasicAttack")),
            ("fire_at", J::Int(40)),
            ("in_action_root", J::Bool(true)),
        ];
        armos_card(&mut rf, CARD.id, &hop).unwrap();
        for (key, v, why) in [
            ("fire_at", J::Int(0), "1 to 180"),
            ("fire_at", J::Int(181), "1 to 180"),
            ("follow", J::Int(10), "follow or face_frames"),
            ("face_frames", J::Int(10), "follow or face_frames"),
            ("require_bool", J::from("Any"), "require_bool"),
            ("hop_step", J::from("Missing"), "no Missing action"),
            ("hop_step", J::from(""), "need a hop_step"),
            ("hop_tune", J::Arr(vec![J::from("CurvePlayFrame")]), "Invalid hop_tune"),
            ("hop_tune", J::Arr(vec![J::from("Missing=3")]), "lacks a property"),
        ] {
            let mut values: Vec<(&str, J)> = hop.clone();
            values.push((key, v));
            match armos_card(&mut rf, CARD.id, &values) {
                Err(Fail::Refused(e)) => assert!(e.text.contains(why), "{key}: {}", e.text),
                Err(_) => panic!("{key} failed without a refusal"),
                Ok(_) => panic!("{key} was accepted"),
            }
        }
    }

    #[test]
    fn feat_back_hop_defaults_to_the_plain_chain_and_refuses_steps_without_a_hop() {
        let Some(mut rf) = romfs() else { return };
        let chain = |step: &str| -> (&'static str, J) { ("steps", J::Arr(vec![J::from(step), J::from("BasicAttack")])) };
        let plain: Applied = armos_card(&mut rf, "attack_chain", &[chain("BasicAttack"), ("in_action_root", J::Bool(true))]).unwrap();
        let zero: Applied = armos_card(&mut rf, "attack_chain", &[chain("BasicAttack"), ("in_action_root", J::Bool(true)), ("back_hop", J::Num(0.0))]).unwrap();
        assert_eq!((plain.entries.len(), plain.heap_extra), (zero.entries.len(), zero.heap_extra));
        for (x, y) in plain.entries.iter().zip(&zero.entries) {
            assert_eq!((&x.name, &x.data), (&y.name, &y.data));
        }
        let back: Applied = armos_card(&mut rf, "attack_chain", &[chain("BasicAttack"), ("in_action_root", J::Bool(true)), ("back_hop", J::Num(1.5))]).unwrap();
        assert!(back.heap_extra > plain.heap_extra);
        assert_eq!(back.entries.len(), plain.entries.len() + 1);
        match armos_card(&mut rf, "attack_chain", &[chain("Wait"), ("in_action_root", J::Bool(true)), ("back_hop", J::Num(1.5))]) {
            Err(Fail::Refused(e)) => assert!(e.text.contains("MoveDistance"), "{}", e.text),
            Err(_) => panic!("a step without a hop failed without a refusal"),
            Ok(_) => panic!("a step without a hop was accepted"),
        }
    }

    const CONTROL: &str = "ExecutePhysicsBoneMatrixControl";

    fn text(a: &Ainb, v: &[u8]) -> String {
        a.pool.get(u32::from_le_bytes([v[0], v[1], v[2], v[3]])).unwrap().to_string()
    }

    fn wiring(a: &Ainb, root: usize) -> BS<String> {
        let mut todo: Vec<usize> = vec![root];
        let mut out: BS<String> = BS::new();
        while let Some(i) = todo.pop() {
            let me: &str = a.el_name(i);
            for p in &a.slots(i)[0] {
                let v: String = if p.k == 3 { text(a, &p.val) } else { format!("{:?}", p.val) };
                out.insert(format!("{me} prop {} = {v}", p.name));
            }
            for k in 0..6 {
                for g in a.input_ids(i, k) {
                    let x: crate::ainb::Input = a.input(k, g).unwrap();
                    let name: &str = a.pool.get(x.name).unwrap();
                    let Ok(from) = usize::try_from(x.src) else {
                        let v: String = if k == 3 { text(a, &x.val) } else { format!("{:?}", x.val) };
                        out.insert(format!("{me} in {name} = {v}"));
                        continue;
                    };
                    let word: u32 = a.out_word(from, k, x.plug as usize).unwrap();
                    out.insert(format!("{me} in {name} <- {}.{}", a.el_name(from), a.pool.get(word & !crate::ainb::build::LINKED).unwrap()));
                    todo.push(from);
                }
            }
        }
        out
    }

    #[test]
    fn feat_projectile_face_bone_aims_like_vanilla_dekubaba_turn() {
        let Some(mut rf) = romfs() else { return };
        let enemy: &str = "Enemy_Dekubaba";
        let es: Vec<Entry> = pack_of(&mut rf, enemy);
        let ch: Change = Change::Behavior {
            id: "spit".to_string(),
            card: CARD.id.to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Spit")),
                ("chance".to_string(), J::Int(30)),
                ("donor_actor".to_string(), J::from("Enemy_Poe_Hyrule")),
                ("donor_projectile".to_string(), J::from("ScrubDeku_DekuNut")),
                ("bone".to_string(), J::from("Tongue_A_1")),
                ("charge".to_string(), J::Int(34)),
                ("charge_as".to_string(), J::from("Attack")),
                ("face_bone".to_string(), J::from("Body_Root")),
                ("recovery".to_string(), J::Int(60)),
                ("recover_as".to_string(), J::from("Miss")),
            ],
        };
        let ap: Applied = apply_recipe(&es, &recipe_v2(enemy, enemy, vec![ch]), &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        for e in ap.entries.iter().filter(|e| ap.own.contains(&e.name) && e.name.ends_with(".ainb")) {
            let errs: Vec<String> = audit(&Ainb::parse(&e.data).unwrap());
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
        }

        let shooter: String = format!("Component/ShooterParam/{enemy}_Ootrr.game__component__ShooterParam.bgyml");
        let by: By = By::parse(&find_entry(&ap.entries, &shooter).unwrap().data).unwrap();
        let first: &Nd = by.root.get("ShootableActorSettings").and_then(Nd::as_arr).unwrap().first().unwrap();
        assert!(!waits_for_request(first));

        let a: Ainb = Ainb::parse(&find_entry(&ap.entries, "AI/Enemy_Dekubaba_Ootrr.action.root.ainb").unwrap().data).unwrap();
        assert!(a.cmd_root("BasicAttack:Spit").is_some());
        assert!(a.find_els("ExecutePhysicsSetForwardDir").is_empty());
        let fire: usize = a.find_els(SHOOT)[0];
        let (steps, _): (usize, usize) = a.parent_of(fire).unwrap();
        let stages: Vec<usize> = kids(&a, steps);
        assert_eq!(stages.len(), 3);
        let (whole, _): (usize, usize) = a.parent_of(steps).unwrap();
        let sides: Vec<usize> = kids(&a, whole);
        assert_eq!(sides.len(), 2);
        assert_eq!(sides[0], steps);
        let heading: Vec<usize> = kids(&a, sides[1]);
        assert_eq!(heading.len(), 2);
        let window: Vec<usize> = kids(&a, heading[0]);
        assert_eq!(a.prop_f32(window[0], "BaseFrameTime"), Some(34.0));
        assert_eq!(a.el_type(window[1]), hook::SWITCH);
        let branches: Vec<usize> = kids(&a, window[1]);

        let global: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let turn: Ainb = Ainb::parse(&find_entry(&global, "AI/Dekubaba.action.turn.module.ainb").unwrap().data).unwrap();
        let vanilla: Vec<usize> = turn.find_els(CONTROL);
        assert_eq!(vanilla.len(), 2);
        let live: &str = "QueryMathSubVector3f in InputA <- QueryTargetGetTargetInfoActor.LastUpdatedPos";
        let own: &str = "QueryTargetGetTargetInfoActor";
        let aimed: BS<String> = wiring(&a, branches[0]);
        assert!(aimed.contains(live), "{aimed:?}");
        let strip = |s: BS<String>| -> BS<String> {
            s.into_iter().filter(|x| !x.starts_with("QueryMathSubVector3f in InputA") && !x.starts_with(own) && !x.starts_with("QueryBSAGetActionVerbArgs")).collect()
        };
        assert_eq!(strip(aimed), strip(wiring(&turn, vanilla[0])));
        for keep in [branches[1], heading[1]] {
            assert_eq!(a.el_name(keep), CONTROL);
            assert_eq!(wiring(&a, keep), wiring(&turn, vanilla[1]));
        }
    }

    #[test]
    fn feat_projectile_face_frames_shorten_the_bone_turn_and_bad_bones_are_refused() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Dekubaba");
        let mut spit = |bone: &str, frames: i64| -> Result<Applied, Fail> {
            let values: Vec<(String, J)> = vec![
                ("variation".to_string(), J::from("Spit")),
                ("charge_as".to_string(), J::from("Attack")),
                ("recover_as".to_string(), J::from("Miss")),
                ("face_bone".to_string(), J::from(bone)),
                ("face_frames".to_string(), J::Int(frames)),
            ];
            let ch: Change = Change::Behavior { id: "spit".to_string(), card: CARD.id.to_string(), values };
            apply_recipe(&es, &recipe_v2("Enemy_Dekubaba", "Enemy_Dekubaba", vec![ch]), &mut rf)
        };
        let ap: Applied = spit("Body_Root", 20).unwrap();
        let a: Ainb = Ainb::parse(&find_entry(&ap.entries, "AI/Enemy_Dekubaba_Ootrr.action.root.ainb").unwrap().data).unwrap();
        assert_eq!(a.find_els(CONTROL).len(), 3);
        let times: Vec<f32> = (0..a.els.len()).filter_map(|i| a.prop_f32(i, "BaseFrameTime")).collect();
        assert_eq!(times.iter().filter(|&&t| t == 20.0).count(), 1, "{times:?}");
        let plain: Applied = spit("", 0).unwrap();
        let b: Ainb = Ainb::parse(&find_entry(&plain.entries, "AI/Enemy_Dekubaba_Ootrr.action.root.ainb").unwrap().data).unwrap();
        assert!(b.find_els(CONTROL).is_empty());
        assert_eq!(b.find_els("ExecutePhysicsSetForwardDir").len(), 1);
        assert!(spit("Body Root", 0).is_err());
    }

    #[test]
    fn feat_projectile_attack_refuses_donors_that_only_create_on_request() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Keese_Fire");
        for donor in ["Enemy_Scrub_Deku", "Enemy_Scrub_Mad"] {
            let ch: Change = Change::Behavior {
                id: "dead".to_string(),
                card: CARD.id.to_string(),
                values: vec![
                    ("variation".to_string(), J::from("Spit")),
                    ("donor_actor".to_string(), J::from(donor)),
                    ("donor_projectile".to_string(), J::from("ScrubDeku_DekuNut")),
                ],
            };
            let Err(e) = apply_recipe(&es, &recipe_v2("Enemy_Keese_Fire", "Enemy_Keese_Fire", vec![ch]), &mut rf) else {
                panic!("{donor} was accepted");
            };
            let why: String = format!("{e:?}");
            assert!(why.contains(donor) && why.contains("on request"), "{why}");
        }
    }

    #[test]
    fn feat_flight_retreat_and_orbit_chain_steps_audit_clean() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Keese");
        let double: Change = Change::Behavior {
            id: "dbl".to_string(),
            card: "attack_chain".to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Double")),
                ("chance".to_string(), J::Int(30)),
                ("steps".to_string(), J::Arr(vec![J::from("BasicAttack"), J::from("Walk:AfterAttack"), J::from("BasicAttack")])),
                ("retreat_step".to_string(), J::from("Walk:AfterAttack")),
                ("retreat_speed".to_string(), J::Num(6.0)),
                ("retreat_distance".to_string(), J::Num(7.0)),
                ("retreat_frames".to_string(), J::Int(60)),
                ("gap".to_string(), J::Int(0)),
                ("recovery".to_string(), J::Int(24)),
                ("recover_as".to_string(), J::from("Wait")),
            ],
        };
        let flank: Change = Change::Behavior {
            id: "flank".to_string(),
            card: "attack_chain".to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Flank")),
                ("chance".to_string(), J::Int(25)),
                ("steps".to_string(), J::Arr(vec![J::from("CircleMove:AfterAttack"), J::from("BasicAttack")])),
                ("orbit_step".to_string(), J::from("CircleMove:AfterAttack")),
                ("orbit_speed".to_string(), J::Num(7.0)),
                ("orbit_frames".to_string(), J::Int(90)),
                ("orbit_as".to_string(), J::from("Wait")),
                ("gap".to_string(), J::Int(0)),
                ("recovery".to_string(), J::Int(24)),
                ("recover_as".to_string(), J::from("Wait")),
            ],
        };
        let r: Recipe = recipe_v2("Enemy_Keese", "Enemy_Keese", vec![double, flank]);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        assert!(ap.heap_extra > 0);
        for e in &ap.entries {
            if !e.name.ends_with(".ainb") {
                continue;
            }
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {:?}", e.name, errs);
        }
    }

    #[test]
    fn feat_projectile_conversion_and_lead_step_audit_clean() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Dinolfos");
        let ch: Change = Change::Behavior {
            id: "frost".to_string(),
            card: CARD.id.to_string(),
            values: vec![
                ("trigger".to_string(), J::from("RushAttack")),
                ("variation".to_string(), J::from("Frost")),
                ("chance".to_string(), J::Int(30)),
                ("bone".to_string(), J::from("Chin")),
                ("lead_step".to_string(), J::from("BackStep")),
                ("charge_as".to_string(), J::from("Uproar")),
                ("recover_as".to_string(), J::from("Wait")),
                ("element".to_string(), J::from("ice")),
                ("damage".to_string(), J::Int(4)),
                ("elink_user".to_string(), J::from("Twinrova_Bullet_IceBullet")),
            ],
        };
        let ap: Applied = apply_recipe(&es, &recipe_v2("Enemy_Dinolfos", "Enemy_Dinolfos", vec![ch]), &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        assert_eq!(ap.extra_packs.len(), 1);
        let proj: &crate::fight::apply::ExtraPack = &ap.extra_packs[0];
        let elink_entry: &Entry = proj.entries.iter().find(|e| e.name.ends_with(".engine__component__ELinkParam.bgyml") && e.name.contains(&proj.actor)).unwrap();
        let elink_by: By = By::parse(&elink_entry.data).unwrap();
        assert_eq!(elink_by.root.get("UserName").and_then(Nd::as_str), Some("Twinrova_Bullet_IceBullet"));
        for e in &ap.entries {
            if !e.name.ends_with(".ainb") {
                continue;
            }
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {:?}", e.name, errs);
        }
    }

    #[test]
    fn feat_projectile_attack_refuses_a_slot_name_the_enemy_already_has() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Dodongo");
        for (donor, bullet, why) in [
            ("Enemy_Dodongo", "Dodongo_Bullet_Fire", "already has a shooter slot"),
            ("Enemy_Poe_Hyrule", "PoeHyrule_Bullet_FireBall", "is not named Dodongo_Bullet_Fire"),
        ] {
            let ch: Change = Change::Behavior {
                id: "spit".to_string(),
                card: CARD.id.to_string(),
                values: vec![
                    ("variation".to_string(), J::from("Spit")),
                    ("donor_actor".to_string(), J::from(donor)),
                    ("donor_projectile".to_string(), J::from(bullet)),
                    ("slot".to_string(), J::from("Dodongo_Bullet_Fire")),
                ],
            };
            match apply_recipe(&es, &recipe_v2("Enemy_Dodongo", "Enemy_Dodongo", vec![ch]), &mut rf) {
                Err(Fail::Refused(e)) => assert!(e.text.contains(why), "{donor}: {}", e.text),
                Err(_) => panic!("{donor} failed without a refusal"),
                Ok(_) => panic!("{donor} was accepted"),
            }
        }
    }
}
