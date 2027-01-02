use std::collections::BTreeSet as BS;

use super::{
    bb_bool_row, bb_s32_row, ensure_bsa_slot_ainb, ensure_global_or_pack_ainb, find_entry, param_bool, param_f32, param_s32, param_str, read_global, wire_bb_table_prefer, BehaviorCardDef, ParamDef, ParamDefault,
};
use crate::ainb::build::Spec;
use crate::ainb::{Ainb, Input, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::floormaster_mini::{file, files, rename, repoint, stem};
use crate::custom_enemies::kit;
use crate::custom_enemies::pack as pk;
use crate::difficulty::enhance_enemies as ee;
use crate::difficulty::elink;
use crate::difficulty::hook::{self, flag, SWITCH};
use crate::error::{Error as E, Res};
use crate::fight::apply::{refd_opt, resolve_graph, resolve_ref, ATTACK_PARAM, DEATH_PARAM, Fail, Names, Note, State, SHOOTER_PARAM};
use crate::fight::cards::{Tried, Type, Unit};
use crate::fight::recipe::{Graph, Kind, Refusal};
use crate::json::Json as J;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};

const BOOL: usize = 1;
const F32_IN: usize = 2;
const VEC3F: usize = 4;
const SEQ_TY: u16 = 2;
const SIM_TY: u16 = 3;
const BOOL_SEL_TY: u16 = 7;
const STATE_TY: u16 = 500;
const CMD_BYTES: usize = 0x18;

const CMP_LE: &str = "QueryMathLessOrEqualF32";
const MUL_F32: &str = "QueryMathMulF32";
const F32_BASE: &str = "F32Base";

const LEEVER_FIXED: &str = "Enemy_Leever_Fixed";
const SAND_QUERY: &str = "QueryPhysicsIsMaterialContactToSphere";
const FORBID_QUERY: &str = "QuerySensorHitIsContactForbidAutoPlacementArea";
const SET_VERB: &str = "ExecuteBSASetActionVerb";
const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
const LEEVER_LAND: &str = "AI/Enemy_Leever_LandBattle.actionseq.root.ainb";
const LEEVER_SEQ: &str = "Game/BSA/ActionSeqContainer/Enemy_Leever_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const LEEVER_COND_APPEAR: &str = "BSA/ConditionContainer/Enemy_Leever_LandBattle_Appear.game__bsa__ConditionContainer.bgyml";
const LEEVER_COND_BATTLE: &str = "BSA/ConditionContainer/Enemy_Leever_LandBattle_LandBattle.game__bsa__ConditionContainer.bgyml";
const LEEVER_RUN: &str = "AI/Leever.action.Run.module.ainb";
const LEEVER_DISAPPEAR: &str = "AI/Leever.action.Disappear.module.ainb";
const LEEVER_BIG_DISAPPEAR: &str = "AI/Leever_Big.action.Disappear.module.ainb";

const GERUDO_SET_BOOL: &str = "ExecuteBlackboardSetBool";
const SHOCKWAVE_ACTOR: &str = "Enemy_MoblinClub_ShockWave";
const SHOCKWAVE_ATK_SHAPE: &str = "Phive/ShapeParam/Enemy_MoblinClub_ShockWave_Atk.phive__ShapeParam.bgyml";
const SHOCKWAVE_SENSOR_HIT: &str = "Component/SensorHitParam/Enemy_MoblinClub_ShockWave.game__component__SensorHitParam.bgyml";
const SHOCKWAVE_ATK_RB: &str = "Phive/RigidBodySensorParam/Enemy_MoblinClub_ShockWave_AtkBody.phive__RigidBodySensorParam.bgyml";
const SHOCKWAVE_CTRL_SET: &str = "Phive/ControllerSetParam/Enemy_MoblinClub_ShockWave.phive__ControllerSetParam.bgyml";
const SHOCKWAVE_PHYS: &str = "Component/Physics/Enemy_MoblinClub_ShockWave.engine__component__PhysicsParam.bgyml";
const SHOCKWAVE_GPT: &str = "GameParameter/GameParameterTable/Enemy_MoblinClub_ShockWave.engine__actor__GameParameterTable.bgyml";
const SHOCKWAVE_CC_VANILLA: &str = "Phive/ContactCollectionSensorParam/EnemyAttackReceipt.phive__ContactCollectionSensorParam.bgyml";
const SHOCKWAVE_ATK_PARAM: &str = "GameBalance/AttackParam/Enemy_MoblinClub_ShockWave.game__gamebalance__AttackParam.bgyml";
const SHOCKWAVE_SHOOTABLE: &str = "Component/ShootableParam/Enemy_MoblinClub_ShockWave.game__component__ShootableParam.bgyml";
const SHOCKWAVE_DONOR: &str = "Enemy_Moblin_Club";
const SHOCKWAVE_ATK_ID: &str = "MoblinClubShockWave";
const SHIELD_BASH_ATK_ID: &str = "ShieldBashImpact";
const MUL_VEC3: &str = "QueryMathMulF32AndVector3f";
const SHOOT_PREPARE: &str = "ExecuteShooterPrepare";
const SHOOT_FIRE: &str = "OneShotShooterShoot";
const NEUTRAL_AFFILIATION: u32 = 3_418_411_509;
const NO_SYNC_METHOD: u32 = 4_057_396_083;
const ON_REQUEST: &str = "OnRequest";
const RESIDENT_COMMON_PACK: &str = "Pack/ResidentCommon.pack.zs";
const ENEMY_COMMON_SENSOR_HIT: &str = "Component/SensorHitParam/EnemyCommonNotAlwaysEntityAt.game__component__SensorHitParam.bgyml";
const ELEM_FIRE: u32 = 1_305_706_849;
const ELEM_ICE: u32 = 2_817_341_698;
const SPHERE_CAST_QUERY: &str = "QueryPhysicsCastShapeEntitySphereWithLayerHitMask";

pub const CAN_HURT_OTHER_ENEMIES_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Can Hurt Other Enemies", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::No, choices: &[], note: "Switches enemy attack sensors to AttackAll/AttackAllReceipt and sets ForceOverwriteAffiliation to Neutral so attacks damage other enemies." },
    ParamDef { key: "protect_self", title: "Protect Self From Own Attack", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::No, choices: &[], note: "Tags AttackParam with an AttackIdentifier and adds it to this enemy's SensorHitParam DamageBlackList (other copies of the same enemy type share this protection)." },
];

pub const LAND_BATTLE_STANCE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "unlock_step", title: "Unlock Selector Step", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "When non-empty (for example Step3), points base and lower Step* and Step*_LowLife selectors in LandBattle ActionSeqContainer to that step." },
    ParamDef { key: "guard_run_by_aiming", title: "Guard Run Against Aiming", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Sets IsGuardRunByAiming to true in LandBattle ActionSeqContainer so the enemy keeps guard up while closing on an aiming player." },
    ParamDef { key: "attack_permission_limit", title: "Attack Permission Limit", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "When > 0, sets AttackPermissionLimit in LandBattle ActionSeqContainer." },
];

pub const ATTACK_ELEMENT_PARAMS: &[ParamDef] = &[
    ParamDef {
        key: "element",
        title: "Attack Element",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str("none"),
        tried: Tried::No,
        choices: &[ParamDefault::Str("none"), ParamDefault::Str("fire"), ParamDefault::Str("ice"), ParamDefault::Str("fire_and_ice")],
        note: "Adds Fire and/or Ice (Freeze) damage elements to AttackParams. Use 'none' with Replace Existing Elements to clear all elements.",
    },
    ParamDef { key: "replace_existing", title: "Replace Existing Elements", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "When true, replaces existing DamageElements instead of appending (clears them when Attack Element is 'none')." },
];

pub const SHOCKWAVE_HITBOX_PARAMS: &[ParamDef] = &[
    ParamDef { key: "top_y", title: "Top Height", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bottom_y", title: "Bottom Depth", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-2.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "radius", title: "Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignore_occlusion", title: "Ignore Terrain Occlusion", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "hits_enemies", title: "Can Hurt Other Enemies", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Clones the shockwave with AttackAll sensors, Neutral affiliation override, and a self-hit DamageBlackList guard on this enemy." },
];

pub const FIRE_BREATH_CLEARANCE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "radius", title: "Wall Check Sphere Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.35), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignore_terrain", title: "Ignore Slope Obstruction", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const ATTACH_SHOOTER_PROJECTILE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "donor_actor", title: "Shooter Donor Actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_Beamos"), tried: Tried::Yes, choices: &[], note: "Actor whose ShooterParam component is copied onto this enemy." },
    ParamDef { key: "donor_projectile", title: "Donor Projectile Actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BeamosBeam"), tried: Tried::Yes, choices: &[], note: "Vanilla projectile actor pack cloned to create the custom projectile." },
    ParamDef { key: "projectile_name", title: "Custom Projectile Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BeamosBeam_C_Custom"), tried: Tried::Yes, choices: &[], note: "Actor id for the cloned projectile staged in extra_packs." },
    ParamDef { key: "range", title: "Projectile Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "Overrides BeamosBeamRange (disables IsInstanceParam) when present." },
    ParamDef { key: "radius_scale", title: "Radius Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "Overrides BeamRadiusScale when present." },
    ParamDef { key: "power_rate", title: "Power Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "Overrides BeamPowerRate when present." },
    ParamDef { key: "damage", title: "Damage", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "Overrides BeamosBeamDamage when present." },
];

pub const SHOOTER_MOVE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "donor_actor", title: "Shooter Donor Actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_Beamos"), tried: Tried::No, choices: &[], note: "Actor whose ShooterParam component is copied onto this enemy." },
    ParamDef { key: "donor_projectile", title: "Donor Projectile Actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BeamosBeam"), tried: Tried::No, choices: &[], note: "Vanilla projectile actor pack cloned for this enemy." },
    ParamDef { key: "projectile_name", title: "Projectile Name Override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Leave empty to derive a unique projectile name from the enemy id." },
    ParamDef { key: "range", title: "Projectile Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "radius_scale", title: "Radius Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "power_rate", title: "Power Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "" },
    ParamDef { key: "damage", title: "Damage", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::No, choices: &[], note: "" },
];

pub const SHIELD_BASH_PARAMS: &[ParamDef] = &[
    ParamDef { key: "trigger", title: "Trigger Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack:Chance"), tried: Tried::No, choices: &[], note: "ActionRoot command whose selector pool splits off the shield bash variation." },
    ParamDef { key: "variation", title: "Variation Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("ShieldBash"), tried: Tried::No, choices: &[], note: "New ActionRoot variation added under the trigger verb." },
    ParamDef { key: "chance", title: "Chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::No, choices: &[], note: "0 to 100 share taken from the trigger command." },
    ParamDef { key: "as_command", title: "Shield Animation", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("GuardShock"), tried: Tried::No, choices: &[], note: "AS command played during the shield bash." },
    ParamDef { key: "windup", title: "Windup Frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::No, choices: &[], note: "Frames of shield animation before the knockback burst fires." },
    ParamDef { key: "active", title: "Follow-Through Frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(26), tried: Tried::No, choices: &[], note: "Frames the shield animation continues after impact." },
    ParamDef { key: "recovery", title: "Recovery Frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::No, choices: &[], note: "Punishable Wait frames after the shield bash." },
    ParamDef { key: "recover_as", title: "Recovery Animation", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::No, choices: &[], note: "AS command played during recovery." },
    ParamDef { key: "radius", title: "Hitbox Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.4), tried: Tried::No, choices: &[], note: "Radius of the melee shield-bash impact capsule." },
    ParamDef { key: "reach", title: "Bash Reach", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.2), tried: Tried::No, choices: &[], note: "Max travel distance of the shield-bash impact hitbox." },
    ParamDef { key: "lifetime", title: "Impact Lifetime", unit: Unit::Text, ty: Type::F32, default: ParamDefault::F32(0.22), tried: Tried::No, choices: &[], note: "Seconds before the impact hitbox sleeps." },
    ParamDef { key: "speed", title: "Impact Speed", unit: Unit::Text, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::No, choices: &[], note: "Forward speed (m/s) of the shield-bash burst." },
    ParamDef { key: "damage", title: "Damage Power", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(4), tried: Tried::No, choices: &[], note: "BaseAttackPower of the shield bash (4 = 1 heart)." },
    ParamDef { key: "impulse", title: "Push Impulse", unit: Unit::Text, ty: Type::F32, default: ParamDefault::F32(1000.0), tried: Tried::No, choices: &[], note: "Knockback impulse pushing Link away." },
];

pub const GAMEDATA_INT_GTE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "flag", title: "GameDataInt Flag", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(ee::FIGHT_PLAYER_COUNT_FLAG), tried: Tried::No, choices: &[], note: "GameDataInt flag name to read." },
    ParamDef { key: "value", title: "Minimum Value", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::No, choices: &[], note: "Branch true when flag >= value." },
    ParamDef { key: "command", title: "ActionRoot Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "ActionRoot command entry to gate." },
    ParamDef { key: "when_true", title: "Command When True", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ActionRoot command when flag >= value (empty keeps command)." },
    ParamDef { key: "when_false", title: "Command When False", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::No, choices: &[], note: "Optional ActionRoot command when flag < value (empty keeps command)." },
    ParamDef { key: "default", title: "Flag Default", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(ee::FIGHT_PLAYER_COUNT_DEFAULT), tried: Tried::No, choices: &[], note: "Default value registered in GameDataList when this flag is emitted." },
];

pub const HANDED_SWINGS_PARAMS: &[ParamDef] = &[
    ParamDef { key: "command", title: "Attack Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::Yes, choices: &[], note: "ActionRoot command whose module sets DirectionAngle for normal/mirror animations." },
    ParamDef { key: "left_angle", title: "Left Angle", unit: Unit::Text, ty: Type::F32, default: ParamDefault::F32(-10.0), tried: Tried::Yes, choices: &[], note: "AS DirectionAngle written for :Left swings." },
    ParamDef { key: "right_angle", title: "Right Angle", unit: Unit::Text, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::Yes, choices: &[], note: "AS DirectionAngle written for :Right swings." },
    ParamDef { key: "mirror_spawn_chance", title: "Left-Handed Spawn Chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(50), tried: Tried::Yes, choices: &[], note: "0 to 100 percent chance an actor spawns left-handed by default." },
    ParamDef { key: "upper_postures", title: "Upper Posture Count", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(5), tried: Tried::Yes, choices: &[], note: "0 to disable, or 2 to 5 to randomize UpperIndex on spawn." },
];

pub const ATTACK_PERMISSION_LIMIT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "limit", title: "Attack Permission Limit", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "1 to 10 concurrent melee attackers allowed by LandBattle RangeKeepMove." },
];
const GERUDO_IDLE: &str = "ExecuteGenericDummyAction";
const GERUDO_EVENTS: &str = "EventStartParameters";
const GERUDO_EVENT_NAME: &str = "EventName";
const GERUDO_DREAM_NAME: &str = "EventNameInDreamWorld";
const DROP_KEY: &str = "DropRef";
const DROP_TABLE_NONE: &str = "Drop/DropTable/DropTable_None.game__drop__DropTable.bgyml";
const DROP_SUB_NONE: &str = "Drop/DropSubTable/DropTable_None.game__drop__DropSubTable.bgyml";
const DROP_SUB_DONOR: &str = "Enemy_Floormaster";

pub const CHARGE_STOP_DISTANCE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "module", title: "Rush Action Module", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("AI/Moblin.action.RushAttack.module.ainb"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "stop_distance", title: "Stop Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::Yes, choices: &[], note: "" },
];

pub const IGNORE_SAND_SURFACE_CHECK_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Ignore Sand Surface Check", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_fixed_land_battle", title: "Use Fixed Leever LandBattle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

pub const LEEVER_CHASE_FIX_PARAMS: &[ParamDef] = &[
    ParamDef { key: "disappear_verb", title: "Disappear Action Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(96), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wait_verb", title: "Idle Wait Action Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(40), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wait_result_policy", title: "Wait Result Policy", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2)], note: "0 = Wait until action finishes, 1 = Success immediately, 2 = Busy continuously." },
    ParamDef { key: "selector_calc_timing", title: "Selector CalculateTiming", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1)], note: "0 = Every frame, 1 = On enter only." },
    ParamDef { key: "target_slot", title: "Target Slot", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "brain_sense_type", title: "Brain Search SenseType", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disable_forbid_area", title: "Ignore Forbid Auto-Placement", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "enable_hit_bounce", title: "Enable Bounce On Hit", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "remap_run_to_rush", title: "Remap Run Command To RushAttack", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

pub const GERUDO_OPEN_BATTLE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "disable_arrest_spin", title: "Disable Spin-Attack Arrest", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "arrest_bb_key", title: "Arrest Blackboard Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("IsRequestArrestEvent"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "blank_boss_events", title: "Boss Events To Blank", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Arrest,Death"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "battle_presentation_ref", title: "Battle Presentation Ref", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Component/BattlePresentationParam/EnemyCommon.game__component__BattlePresentationParam.bgyml"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_private_death_table", title: "Use Private Death Table", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const SKULLWALLTULA_FLOOR_MODE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "crawl_speed", title: "Crawl Speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(3.2), tried: Tried::Yes, choices: &[], note: "Floor crawl speed while chasing Link." },
    ParamDef { key: "attack_range", title: "Attack Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(4.5), tried: Tried::Yes, choices: &[], note: "Distance at which the Skullwalltula launches its dash lunge attack." },
    ParamDef { key: "attack_cooldown_frames", title: "Attack Cooldown", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "Frames spent crawling between dash attacks." },
    ParamDef { key: "ground_physics", title: "Ground Physics", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "Removes MoveStateFree and switches MatterRigidBody SubLayerEntity from ClimbingPlayer to Enemy." },
];

pub const CUSTOM_GROUND_DROP_PARAMS: &[ParamDef] = &[
    ParamDef { key: "drop_actor", title: "Drop Actor Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Obj_Rupee_Red"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_count", title: "Drop Count", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_probability", title: "Drop Probability", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(100), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bad_luck_rate", title: "Bad Luck Value Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_type_hash", title: "Drop Type Hash", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(995_674_644), tried: Tried::Yes, choices: &[], note: "" },
];

fn cut_query_bools(a: &mut Ainb, query_cls: &str, wrong_count: &'static str, unused: &'static str) -> Res<usize> {
    let queries: Vec<usize> = a.find_els(query_cls);
    if queries.len() != 1 {
        return Err(E::Format(wrong_count));
    }
    let q: i16 = queries[0] as i16;
    let mut cut: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else {
                continue;
            };
            if x.src == q {
                cut.push((i, a.s(x.name).to_string()));
            }
        }
    }
    if cut.is_empty() {
        return Err(E::Format(unused));
    }
    let n: usize = cut.len();
    for (i, name) in &cut {
        a.force_bool(*i, name, false)?;
    }
    Ok(n)
}

pub(super) fn apply_charge_stop_distance(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let module: String = param_str(def, values, "module", at)?;
    let stop_dist: f32 = param_f32(def, values, "stop_distance", at)?;
    let new_path: String = st.ensure_ainb(base_pack, n, &module)?;
    st.repoint_ainb(base_pack, n, &module, &new_path, &mut BS::new())?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&module).ok_or(E::Format("charge_stop_distance: module missing"))?;
    let hits: Vec<usize> = a
        .find_els(CMP_LE)
        .into_iter()
        .filter(|&i| {
            a.find_in(i, F32_IN, F32_BASE)
                .and_then(|g| a.input(F32_IN, g))
                .and_then(|x| usize::try_from(x.src).ok())
                .is_some_and(|s| a.el_name(s) == MUL_F32)
        })
        .collect();
    let cmp: usize = match hits.as_slice() {
        [one] => *one,
        _ => {
            let forced: Vec<usize> = a
                .find_els(CMP_LE)
                .into_iter()
                .filter(|&i| a.find_in(i, F32_IN, F32_BASE).and_then(|g| a.input(F32_IN, g)).is_some_and(|x| x.src < 0))
                .collect();
            match forced.as_slice() {
                [one] => *one,
                _ => return Err(E::Format("charge_stop_distance: module does not hold the charge distance check once").into()),
            }
        }
    };
    a.force_f32(cmp, F32_BASE, stop_dist)?;
    Ok(())
}

fn repoint_action_root_mod(base_pack: &[Entry], n: &Names, st: &mut State, old_mod: &str, new_mod: &str) -> Result<(), Fail> {
    let Some(ref root_old) = n.root else {
        return Ok(());
    };
    let root_new: String = st.ensure_ainb(base_pack, n, root_old)?;
    st.repoint_ainb(base_pack, n, root_old, &root_new, &mut BS::new())?;
    let target_file: &str = file(old_mod);
    if let Some((_, pa)) = st.ainbs.get_mut(root_old) {
        let at_els: Vec<usize> = pa.find_els(stem(old_mod));
        for i in at_els {
            rename(pa, i, stem(new_mod));
        }
        if files(pa).contains(&target_file) {
            repoint(pa, target_file, file(new_mod))?;
        }
    }
    Ok(())
}

pub(super) fn apply_ignore_sand_surface_check(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    let enabled: bool = param_bool(def, values, "enabled", at)?;
    let use_fixed_land: bool = param_bool(def, values, "use_fixed_land_battle", at)?;
    if !enabled {
        notes.push(Note { change: at, text: "ignore_sand_surface_check is disabled, nothing changed".to_string() });
        return Ok(());
    }
    if use_fixed_land {
        let fixed_pack: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(LEEVER_FIXED))?)?;
        for c in [LEEVER_COND_APPEAR, LEEVER_COND_BATTLE] {
            if !base_pack.iter().any(|e| e.name == c) {
                let ce: &Entry = find_entry(&fixed_pack, c)?;
                st.add_peer(ce.name.clone(), ce.data.len());
                st.add_raw(ce.name.clone(), ce.data.clone());
            }
        }
        let land_new: String = if let Some((np, _)) = st.ainbs.get(LEEVER_LAND) {
            np.clone()
        } else {
            let le: &Entry = find_entry(&fixed_pack, LEEVER_LAND)?;
            st.add_peer(le.name.clone(), le.data.len());
            let a: Ainb = Ainb::parse(&le.data)?;
            let np: String = format!("AI/{}_LandBattle.actionseq.root.ainb", n.enemy);
            st.ainbs.insert(LEEVER_LAND.to_string(), (np.clone(), a));
            np
        };
        let seq_new: String = format!("Game/BSA/ActionSeqContainer/{}_LandBattle.game__bsa__ActionSeqContainer.bgyml", n.enemy);
        if !st.bymls.contains_key(LEEVER_SEQ) {
            let se: &Entry = find_entry(&fixed_pack, LEEVER_SEQ)?;
            st.add_peer(se.name.clone(), se.data.len());
            let mut sy: By = By::parse(&se.data)?;
            let seqs: &mut Vec<Nd> = sy.root.get_mut("ActionSeqs").and_then(Nd::as_arr_mut).ok_or(E::Format("ignore_sand_surface_check: ActionSeqContainer has no ActionSeqs"))?;
            let battle: &mut Nd = seqs.get_mut(1).ok_or(E::Format("ignore_sand_surface_check: ActionSeqContainer lacks LandBattle entry"))?;
            battle.set("AinPath", Nd::Str(format!("Work/AI/Root/{}.ain", stem(&land_new))));
            st.bymls.insert(LEEVER_SEQ.to_string(), (seq_new.clone(), sy));
        }
        if let Some(sched) = st.ensure_sched(base_pack, n)?
            && let Some((_, sby)) = st.bymls.get_mut(&sched)
            && let Some(Nd::Arr(verbs)) = sby.root.get_mut("BrainVerbs")
            && let Some(first) = verbs.first_mut()
        {
            first.set("ActionSeqContainer", Nd::Str(pk::work(&seq_new)));
        }
    } else if base_pack.iter().any(|e| e.name == LEEVER_LAND) {
        let land_new: String = st.ensure_ainb(base_pack, n, LEEVER_LAND)?;
        st.repoint_ainb(base_pack, n, LEEVER_LAND, &land_new, &mut BS::new())?;
    }
    if let Some((_, a)) = st.ainbs.get_mut(LEEVER_LAND)
        && !a.find_els(SAND_QUERY).is_empty()
    {
        cut_query_bools(a, SAND_QUERY, "ignore_sand_surface_check: LandBattle does not have one sand test", "ignore_sand_surface_check: nothing reads LandBattle sand test")?;
    }
    let mod_paths: Vec<String> = if let Some(ref root_old) = n.root {
        let root_a: Ainb = if let Some((_, a)) = st.ainbs.get(root_old) {
            a.clone()
        } else {
            Ainb::parse(&find_entry(base_pack, root_old)?.data)?
        };
        files(&root_a).into_iter().map(|f| format!("AI/{f}")).collect()
    } else {
        Vec::new()
    };
    let global: Vec<Entry> = read_global(rf, st)?;
    for old_mod in mod_paths {
        let raw_opt: Option<&[u8]> = base_pack
            .iter()
            .find(|e| e.name == old_mod)
            .or_else(|| global.iter().find(|e| e.name == old_mod))
            .map(|e| e.data.as_slice());
        let Some(raw) = raw_opt else {
            continue;
        };
        if !raw.windows(SAND_QUERY.len()).any(|w| w == SAND_QUERY.as_bytes()) {
            continue;
        }
        let new_mod: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, &old_mod, def.id)?;
        if let Some((_, ma)) = st.ainbs.get_mut(&old_mod) {
            cut_query_bools(ma, SAND_QUERY, "ignore_sand_surface_check: module does not have one sand test", "ignore_sand_surface_check: nothing reads module sand test")?;
        }
        repoint_action_root_mod(base_pack, n, st, &old_mod, &new_mod)?;
    }
    Ok(())
}

pub(super) fn apply_leever_chase_fix(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let disappear_verb: i32 = param_s32(def, values, "disappear_verb", at)?;
    let wait_verb: i32 = param_s32(def, values, "wait_verb", at)?;
    let wait_rp: i32 = param_s32(def, values, "wait_result_policy", at)?;
    let calc_timing: i32 = param_s32(def, values, "selector_calc_timing", at)?;
    let target_slot: i32 = param_s32(def, values, "target_slot", at)?;
    let sense_type: i32 = param_s32(def, values, "brain_sense_type", at)?;
    let disable_forbid: bool = param_bool(def, values, "disable_forbid_area", at)?;
    let hit_bounce: bool = param_bool(def, values, "enable_hit_bounce", at)?;
    let remap_run: bool = param_bool(def, values, "remap_run_to_rush", at)?;

    if !st.ainbs.contains_key(LEEVER_LAND) && base_pack.iter().any(|e| e.name == LEEVER_LAND) {
        let land_new: String = st.ensure_ainb(base_pack, n, LEEVER_LAND)?;
        st.repoint_ainb(base_pack, n, LEEVER_LAND, &land_new, &mut BS::new())?;
    }
    if let Some((_, a)) = st.ainbs.get_mut(LEEVER_LAND) {
        let verbs: Vec<usize> = a.find_els(SET_VERB).into_iter().filter(|i| a.in_s32(*i, "ActionVerb") == Some(disappear_verb)).collect();
        if verbs.len() != 1 {
            return Err(E::Format("leever_chase_fix: LandBattle does not have exactly one disappear verb").into());
        }
        let mut cut: usize = 0;
        for i in 0..a.els.len() {
            if a.el_type(i) != SEQ_TY {
                continue;
            }
            for j in (0..a.params[i].group(2).len()).rev() {
                if a.params[i].group(2)[j].a as usize == verbs[0] {
                    a.params[i].remove_plug(2, j)?;
                    cut += 1;
                }
            }
        }
        if cut != 1 {
            return Err(E::Format("leever_chase_fix: disappear verb is not in exactly one sequence").into());
        }
        let forces: Vec<usize> = a.find_els("SelectorGenericBoolForceResult");
        if forces.is_empty() {
            return Err(E::Format("leever_chase_fix: LandBattle has no SelectorGenericBoolForceResult").into());
        }
        for i in forces {
            a.force_bool(i, "IsForce", false)?;
        }
        let target_el: usize = a
            .find_els("QueryTargetGetTargetInfoActor")
            .into_iter()
            .find(|&i| a.in_s32(i, "TargetSlot") == Some(target_slot))
            .ok_or(E::Format("leever_chase_fix: LandBattle has no matching TargetSlot query"))?;
        let valid_out: i16 = a
            .find_els("QueryLogicalConjunction")
            .into_iter()
            .find_map(|i| {
                let g: usize = a.find_in(i, BOOL, "ValueA")?;
                let inp: Input = a.input(BOOL, g)?;
                (inp.src >= 0 && a.el_name(inp.src as usize) == "QueryTargetGetTargetInfoActor").then_some(inp.plug)
            })
            .ok_or(E::Format("leever_chase_fix: LandBattle cannot locate IsValidTargetInfo output index"))?;
        let all_verbs: Vec<usize> = a.find_els(SET_VERB);
        if all_verbs.len() != 1 {
            return Err(E::Format("leever_chase_fix: LandBattle does not have exactly one SetActionVerb").into());
        }
        let verb_el: usize = all_verbs[0];
        a.force_s32(verb_el, "ActionVerb", wait_verb)?;
        a.set_prop_s32(verb_el, "ResultPolicy", wait_rp)?;
        let seqs: Vec<usize> = (0..a.els.len()).filter(|&i| a.el_type(i) == SEQ_TY).collect();
        if seqs.len() != 1 {
            return Err(E::Format("leever_chase_fix: LandBattle does not have exactly one Sequential").into());
        }
        let seq_el: usize = seqs[0];
        let sel_el: usize = (0..a.els.len())
            .find(|&i| {
                a.el_type(i) == BOOL_SEL_TY
                    && a.params[i].group(2).iter().any(|p| p.a as usize == verb_el)
                    && a.params[i].group(2).iter().any(|p| p.a as usize == seq_el)
            })
            .ok_or(E::Format("leever_chase_fix: LandBattle has no Wait/Run BoolSelector"))?;
        a.set_prop_s32(sel_el, "CalculateTiming", calc_timing)?;
        let mut swapped: usize = 0;
        let g2_b: usize = a.params[sel_el].pl[2][1] as usize;
        let g2_n: usize = a.params[sel_el].pl[2][0] as usize;
        for j in g2_b..g2_b + g2_n {
            let name: Option<&str> = a.pool.get(a.params[sel_el].plugs[j].b);
            if name == Some("True") {
                a.params[sel_el].plugs[j].a = seq_el as u32;
                swapped += 1;
            } else if name == Some("False") {
                a.params[sel_el].plugs[j].a = verb_el as u32;
                swapped += 1;
            }
        }
        if swapped != 2 {
            return Err(E::Format("leever_chase_fix: LandBattle BoolSelector lacks True/False plugs").into());
        }
        a.link_bool(sel_el, "Input", target_el as i16, valid_out)?;
    } else {
        return Err(E::Format("leever_chase_fix: LandBattle graph missing").into());
    }

    let run_new: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, LEEVER_RUN, def.id)?;
    repoint_action_root_mod(base_pack, n, st, LEEVER_RUN, &run_new)?;
    if let Some((_, a)) = st.ainbs.get_mut(LEEVER_RUN) {
        if disable_forbid {
            cut_query_bools(a, FORBID_QUERY, "leever_chase_fix: Run does not have one forbid test", "leever_chase_fix: nothing reads Run forbid test")?;
        }
        let cancel_el: usize = (0..a.els.len())
            .find(|&i| {
                a.el_type(i) == BOOL_SEL_TY
                    && a.params[i].group(2).iter().any(|p| a.pool.get(p.b) == Some("True") && a.el_name(p.a as usize) == "ExecuteGenericBoolForceResult")
                    && a.params[i].group(2).iter().any(|p| a.pool.get(p.b) == Some("False") && a.el_name(p.a as usize) == "ExecuteGenericSetResultNone")
            })
            .ok_or(E::Format("leever_chase_fix: Run has no IsCancelMoveInSquadMode selector"))?;
        a.force_bool(cancel_el, "Input", false)?;
        let timer_q: usize = a
            .find_els("QueryVFRCounterF32Input")
            .into_iter()
            .next()
            .ok_or(E::Format("leever_chase_fix: Run has no VFR timer"))?;
        let timer_sel: usize = (0..a.els.len())
            .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src == timer_q as i16)))
            .ok_or(E::Format("leever_chase_fix: Run has no timer selector"))?;
        a.force_bool(timer_sel, "Input", false)?;
        let fwd_sel: usize = (0..a.els.len())
            .find(|&i| {
                a.el_type(i) == BOOL_SEL_TY
                    && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryBSAGetActionVerbArgs"))
                    && a.params[i].group(2).iter().any(|p| {
                        a.pool.get(p.b) == Some("True")
                            && a.el_name(p.a as usize) == "ExecuteBlackboardSetVec3fToBlackBoard"
                            && a.prop_str(p.a as usize, "BlackboardKey") == Some("MoveDir")
                    })
            })
            .ok_or(E::Format("leever_chase_fix: Run has no Actor.Forward fallback selector"))?;
        a.force_bool(fwd_sel, "Input", false)?;
        let update_el: usize = a
            .find_els("ExecuteBlackboardSetVec3fToBlackBoard")
            .into_iter()
            .find(|&i| {
                if a.prop_str(i, "BlackboardKey") != Some("MoveDir") {
                    return false;
                }
                let Some(g) = a.find_in(i, VEC3F, "Vector") else {
                    return false;
                };
                let Some(inp) = a.input(VEC3F, g) else {
                    return false;
                };
                inp.src >= 0
                    && a.el_name(inp.src as usize) == "QueryMathCalcDirAndDistToTarget"
                    && a.prop_bool(inp.src as usize, "CalcOnXZPlane") == Some(true)
                    && a.prop_bool(inp.src as usize, "OutputOnlyOnEnter") == Some(false)
                    && a.find_in(inp.src as usize, VEC3F, "StartPosition")
                        .and_then(|sg| a.input(VEC3F, sg))
                        .is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryActorGetPosition")
            })
            .ok_or(E::Format("leever_chase_fix: Run has no live TargetDirection MoveDir setter"))?;
        a.set_prop_bool(update_el, "ExecuteOnce", false)?;
        let repel_sel: usize = (0..a.els.len())
            .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryPhysicsIsRepeledByOtherLeever")))
            .ok_or(E::Format("leever_chase_fix: Run has no repel selector"))?;
        let chase_sim: usize = a.params[repel_sel]
            .group(2)
            .iter()
            .find(|p| a.pool.get(p.b) == Some("False") && a.el_type(p.a as usize) == SIM_TY)
            .map(|p| p.a as usize)
            .ok_or(E::Format("leever_chase_fix: Run has no chase Simultaneous node"))?;
        let b: u32 = a.params[chase_sim].group(2).first().ok_or(E::Format("leever_chase_fix: Run chase Simultaneous has no children"))?.b;
        a.params[chase_sim].add_plug(2, 0, Plug { a: update_el as u32, b, extra: Vec::new() })?;
        if hit_bounce {
            let hit_qs: Vec<usize> = a.find_els("QuerySensorHitGetAtHitInfo");
            let [hit_q] = hit_qs.as_slice() else {
                return Err(E::Format("leever_chase_fix: Run does not have one QuerySensorHitGetAtHitInfo").into());
            };
            let hit_q: usize = *hit_q;
            let (hit_sel, hit_out): (usize, i16) = (0..a.els.len())
                .filter(|&i| a.el_type(i) == BOOL_SEL_TY)
                .find_map(|i| {
                    let g: usize = a.find_in(i, BOOL, "Input")?;
                    let inp: Input = a.input(BOOL, g)?;
                    (inp.src == hit_q as i16).then_some((i, inp.plug))
                })
                .ok_or(E::Format("leever_chase_fix: Run has no AtHitInfo selector"))?;
            a.force_bool(hit_sel, "Input", false)?;
            let bounce_sel: usize = (0..a.els.len())
                .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.params[i].group(2).iter().any(|p| a.pool.get(p.b) == Some("False") && p.a as usize == repel_sel))
                .ok_or(E::Format("leever_chase_fix: Run has no hit bounce selector"))?;
            let bounce_seq: usize = a.params[bounce_sel]
                .group(2)
                .iter()
                .find(|p| a.pool.get(p.b) == Some("True") && a.el_type(p.a as usize) == SEQ_TY)
                .map(|p| p.a as usize)
                .ok_or(E::Format("leever_chase_fix: Run bounce selector has no Sequential True branch"))?;
            let bounce_state: usize = a.params[bounce_seq]
                .group(2)
                .iter()
                .find(|p| a.el_type(p.a as usize) == STATE_TY)
                .map(|p| p.a as usize)
                .ok_or(E::Format("leever_chase_fix: Run bounce Sequential has no State child"))?;
            let bounce_sim: usize = a.params[bounce_state]
                .group(2)
                .iter()
                .find(|p| a.pool.get(p.b) == Some("Update") && a.el_type(p.a as usize) == SIM_TY)
                .map(|p| p.a as usize)
                .ok_or(E::Format("leever_chase_fix: Run bounce State has no Update Simultaneous"))?;
            let invert_el: usize = a
                .find_els("ExecuteBlackboardSetVec3fToBlackBoard")
                .into_iter()
                .find(|&i| {
                    a.prop_str(i, "BlackboardKey") == Some("MoveDir")
                        && a.find_in(i, VEC3F, "Vector")
                            .and_then(|g| a.input(VEC3F, g))
                            .is_some_and(|x| x.src >= 0 && a.el_name(x.src as usize) == "QueryMathInvertVecotr3f")
                })
                .ok_or(E::Format("leever_chase_fix: Run has no inverted MoveDir setter"))?;
            a.link_bool(bounce_sel, "Input", hit_q as i16, hit_out)?;
            let bsel_b: usize = a.params[bounce_sel].pl[2][1] as usize;
            let bsel_n: usize = a.params[bounce_sel].pl[2][0] as usize;
            let mut rerouted_sel: usize = 0;
            for j in bsel_b..bsel_b + bsel_n {
                if a.pool.get(a.params[bounce_sel].plugs[j].b) == Some("True") {
                    a.params[bounce_sel].plugs[j].a = bounce_state as u32;
                    rerouted_sel += 1;
                }
            }
            if rerouted_sel != 1 {
                return Err(E::Format("leever_chase_fix: Run bounce selector lacks True plug").into());
            }
            let bst_b: usize = a.params[bounce_state].pl[2][1] as usize;
            let bst_n: usize = a.params[bounce_state].pl[2][0] as usize;
            let mut rerouted_enter: usize = 0;
            for j in bst_b..bst_b + bst_n {
                if a.pool.get(a.params[bounce_state].plugs[j].b) == Some("Enter") {
                    a.params[bounce_state].plugs[j].a = invert_el as u32;
                    rerouted_enter += 1;
                }
            }
            if rerouted_enter != 1 {
                return Err(E::Format("leever_chase_fix: Run bounce State lacks Enter plug").into());
            }
            for j in (0..a.params[bounce_sim].group(2).len()).rev() {
                let kid: usize = a.params[bounce_sim].group(2)[j].a as usize;
                let is_repel_cnt: bool = a.el_name(kid) == "ExecuteBlackboardSetS32" && a.prop_str(kid, "BlackboardKey") == Some("RepelledCount");
                let is_sand_sel: bool = a.el_type(kid) == BOOL_SEL_TY;
                if is_repel_cnt || is_sand_sel {
                    a.params[bounce_sim].remove_plug(2, j)?;
                }
            }
            let pause_at: usize = a.add_node(&Spec::node("ExecuteSensorHitPauseAlwaysEntityAt", "leever:hit_bounce_pause_at"))?;
            let sim_b: u32 = a.params[bounce_sim].group(2).first().ok_or(E::Format("leever_chase_fix: Run bounce Simultaneous has no children"))?.b;
            a.params[bounce_sim].add_plug(2, 0, Plug { a: pause_at as u32, b: sim_b, extra: Vec::new() })?;
        }
    }

    if disable_forbid {
        let dis_old: &str = if base_pack.iter().any(|e| e.name == LEEVER_BIG_DISAPPEAR) { LEEVER_BIG_DISAPPEAR } else { LEEVER_DISAPPEAR };
        let dis_new: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, dis_old, def.id)?;
        repoint_action_root_mod(base_pack, n, st, dis_old, &dis_new)?;
        if let Some((_, da)) = st.ainbs.get_mut(dis_old) {
            cut_query_bools(da, FORBID_QUERY, "leever_chase_fix: Disappear does not have one forbid test", "leever_chase_fix: nothing reads Disappear forbid test")?;
        }
    }

    let (brain_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "BrainAinPath", at, def.id)?;
    if let Some((_, ba)) = st.ainbs.get_mut(&brain_key) {
        let searches: Vec<usize> = ba.find_els(TARGET_SEARCH);
        let [search] = searches.as_slice() else {
            return Err(E::Format("leever_chase_fix: brain root does not have one PerceptionTargetSearchAndSet").into());
        };
        ba.force_s32(*search, "SenseType", sense_type)?;
    }

    if remap_run
        && let Some(ref root_old) = n.root
    {
        let root_new: String = st.ensure_ainb(base_pack, n, root_old)?;
        st.repoint_ainb(base_pack, n, root_old, &root_new, &mut BS::new())?;
        if let Some((_, ra)) = st.ainbs.get_mut(root_old) {
            let mut rush_idx: Option<usize> = None;
            let mut run_idx: Option<usize> = None;
            let ncmd: usize = ra.cmds.len() / CMD_BYTES;
            for c in 0..ncmd {
                let off: usize = c * CMD_BYTES;
                let name_off: u32 = u32::from_le_bytes([ra.cmds[off], ra.cmds[off + 1], ra.cmds[off + 2], ra.cmds[off + 3]]);
                match ra.pool.get(name_off) {
                    Some("RushAttack") => rush_idx = Some(off),
                    Some("Run") => run_idx = Some(off),
                    _ => {}
                }
            }
            let (Some(rush_off), Some(run_off)) = (rush_idx, run_idx) else {
                return Err(E::Format("leever_chase_fix: action root lacks RushAttack or Run command").into());
            };
            let target: [u8; 4] = [ra.cmds[rush_off + 0x14], ra.cmds[rush_off + 0x15], ra.cmds[rush_off + 0x16], ra.cmds[rush_off + 0x17]];
            ra.cmds[run_off + 0x14..run_off + 0x18].copy_from_slice(&target);
        }
    }
    Ok(())
}

pub(super) fn apply_gerudo_open_battle(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let disable_spin: bool = param_bool(def, values, "disable_arrest_spin", at)?;
    let arrest_key: String = param_str(def, values, "arrest_bb_key", at)?;
    let blank_events: String = param_str(def, values, "blank_boss_events", at)?;
    let battle_pres: String = param_str(def, values, "battle_presentation_ref", at)?;
    let use_death: bool = param_bool(def, values, "use_private_death_table", at)?;

    if disable_spin {
        let spin_old: String = base_pack
            .iter()
            .find(|e| e.name.ends_with(".action.LargeAttack.module.ainb"))
            .map(|e| e.name.clone())
            .ok_or(E::Format("gerudo_open_battle: pack has no LargeAttack module"))?;
        let spin_new: String = st.ensure_ainb(base_pack, n, &spin_old)?;
        st.repoint_ainb(base_pack, n, &spin_old, &spin_new, &mut BS::new())?;
        let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&spin_old).ok_or(E::Format("gerudo_open_battle: LargeAttack module missing"))?;
        let sets: Vec<usize> = a.find_els(GERUDO_SET_BOOL).into_iter().filter(|i| a.prop_str(*i, "BlackboardKey") == Some(arrest_key.as_str())).collect();
        let [set] = sets.as_slice() else {
            return Err(E::Format("gerudo_open_battle: spin attack does not set the arrest request once").into());
        };
        if let Ok((p, pos)) = a.parent_of(*set) {
            let kids: Vec<usize> = a.params[p].group(2).iter().map(|k| k.a as usize).collect();
            let [x, y] = kids.as_slice() else {
                return Err(E::Format("gerudo_open_battle: node above arrest request is not a two-way switch").into());
            };
            let other: usize = if *x == *set { *y } else { *x };
            if a.el_type(p) != SWITCH || a.el_name(other) != GERUDO_IDLE {
                return Err(E::Format("gerudo_open_battle: arrest request is not behind a switch with an idle other side").into());
            }
            a.params[p].plugs[pos].a = other as u32;
        }
    }

    if !blank_events.is_empty() {
        let gpt_key: String = st.ensure_gpt(base_pack, n)?.ok_or(E::Format("gerudo_open_battle: actor has no GameParameterTableRef"))?;
        let boss_old: String = refd_opt(base_pack, &gpt_key, "Components/DungeonBossCommonParam")
            .ok_or(E::Format("gerudo_open_battle: GameParameterTable has no DungeonBossCommonParam"))?;
        let boss_new: String = format!("Game/DungeonBossCommonParam/{}_01.game__enemy__DungeonBossCommonParam.bgyml", n.enemy);
        st.ensure_byml(base_pack, &boss_old, boss_new.clone())?;
        if let Some((_, gby)) = st.bymls.get_mut(&gpt_key)
            && let Some(c) = gby.root.get_mut("Components")
        {
            c.set("DungeonBossCommonParam", Nd::Str(format!("?{boss_new}")));
        }
        let (_, bby): &mut (String, By) = st.bymls.get_mut(&boss_old).ok_or(E::Format("gerudo_open_battle: DungeonBossCommonParam missing"))?;
        let ev: &mut Nd = bby.root.get_mut(GERUDO_EVENTS).ok_or(E::Format("gerudo_open_battle: boss parameters have no EventStartParameters"))?;
        for k in blank_events.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let e: &mut Nd = ev.get_mut(k).ok_or_else(|| E::Msg(format!("gerudo_open_battle: boss parameters have no {k} event")))?;
            if e.get("EventStartConditionType").is_none() || !e.set(GERUDO_EVENT_NAME, Nd::Str(String::new())) {
                return Err(E::Msg(format!("gerudo_open_battle: {k} event has no start condition")).into());
            }
            if let Nd::Map(m) = e {
                m.retain(|(name, _)| name != GERUDO_DREAM_NAME);
            }
        }
    }

    if !battle_pres.is_empty() {
        find_entry(base_pack, &battle_pres)?;
        st.set_actor_ref("BattlePresentationRef", &battle_pres);
    }

    if use_death {
        let death_old: String = st.resolve_and_wire_data(base_pack, n, DEATH_PARAM, at)?;
        let proc_path: String = format!("System/CombinationDataTableData/{}_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml", n.enemy);
        if let Some((_, dby)) = st.bymls.get_mut(&death_old) {
            dby.root.set("DeathProcedures", Nd::Str(pk::work(&proc_path)));
        }
    }

    Ok(())
}

pub(super) fn apply_land_battle_stance(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let unlock_step: String = param_str(def, values, "unlock_step", at)?;
    let guard_aim: bool = param_bool(def, values, "guard_run_by_aiming", at)?;
    let perm_limit: i32 = param_s32(def, values, "attack_permission_limit", at)?;
    if perm_limit < 0 {
        return Err(Refusal::new(Kind::BadValue, "land_battle_stance: attack_permission_limit must be >= 0".to_string()).at_change(at).at_card(def.id).into());
    }
    if unlock_step.is_empty() && !guard_aim && perm_limit == 0 {
        return Ok(());
    }
    let bsa_old: String = st.resolve_and_wire_data(base_pack, n, crate::fight::apply::BSA_PARAM, at)?;
    let sched_old: String = refd_opt(base_pack, &bsa_old, "SchedulerParamPath")
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("land_battle_stance: {} BSAParam lacks SchedulerParamPath", n.base)).at_change(at).at_card(def.id))?;
    let sched_new: String = st.ensure_byml(base_pack, &sched_old, n.new(&sched_old))?;
    if let Some((_, bby)) = st.bymls.get_mut(&bsa_old) {
        bby.root.set("SchedulerParamPath", Nd::Str(pk::work(&sched_new)));
    }
    let sched_base: By = By::parse(&find_entry(base_pack, &sched_old)?.data)?;
    let mut asc_targets: Vec<(usize, String)> = Vec::new();
    if let Some(verbs) = sched_base.root.get("BrainVerbs").and_then(Nd::as_arr) {
        for (idx, verb) in verbs.iter().enumerate() {
            if let Some(asc_ref) = verb.get("ActionSeqContainer").and_then(Nd::as_str)
                && asc_ref.contains("LandBattle")
                && let Some(asc_old) = resolve_ref(asc_ref)
            {
                asc_targets.push((idx, asc_old));
            }
        }
        if asc_targets.is_empty() {
            for (idx, verb) in verbs.iter().enumerate() {
                if let Some(asc_ref) = verb.get("ActionSeqContainer").and_then(Nd::as_str)
                    && !asc_ref.is_empty()
                    && let Some(asc_old) = resolve_ref(asc_ref)
                {
                    asc_targets.push((idx, asc_old));
                    break;
                }
            }
        }
    }
    if asc_targets.is_empty() {
        return Err(Refusal::new(Kind::DataFile, format!("land_battle_stance: {} SchedulerParam has no ActionSeqContainer", n.base)).at_change(at).at_card(def.id).into());
    }
    for (idx, asc_old) in asc_targets {
        let asc_new: String = st.ensure_byml(base_pack, &asc_old, n.new(&asc_old))?;
        if let Some((_, sby)) = st.bymls.get_mut(&sched_old)
            && let Some(verbs) = sby.root.get_mut("BrainVerbs").and_then(Nd::as_arr_mut)
            && let Some(verb) = verbs.get_mut(idx)
        {
            verb.set("ActionSeqContainer", Nd::Str(pk::work(&asc_new)));
        }
        let (_, aby): &mut (String, By) = st.bymls.get_mut(&asc_old).ok_or(E::Format("land_battle_stance: ActionSeqContainer missing"))?;
        let seqs: &mut Vec<Nd> = aby
            .root
            .get_mut("ActionSeqs")
            .and_then(Nd::as_arr_mut)
            .ok_or(E::Format("land_battle_stance: ActionSeqContainer has no ActionSeqs"))?;
        for seq in seqs.iter_mut() {
            if !unlock_step.is_empty() {
                let low_key: String = format!("{unlock_step}_LowLife");
                let (target_normal, target_low): (String, Option<String>) = {
                    let map: &Nd = seq
                        .get("AddActionVerbContSelectorPaths")
                        .ok_or_else(|| Refusal::new(Kind::DataFile, "land_battle_stance: ActionSeq lacks AddActionVerbContSelectorPaths".to_string()).at_change(at).at_card(def.id))?;
                    let norm: String = map
                        .get(&unlock_step)
                        .and_then(Nd::as_str)
                        .map(str::to_string)
                        .ok_or_else(|| Refusal::new(Kind::BadValue, format!("land_battle_stance: selector step {unlock_step} not found")).at_change(at).at_card(def.id))?;
                    let low: Option<String> = map.get(&low_key).and_then(Nd::as_str).map(str::to_string);
                    (norm, low)
                };
                seq.set("ActionVerbContainerSelectorPath", Nd::Str(target_normal.clone()));
                if let Some(Nd::Map(entries)) = seq.get_mut("AddActionVerbContSelectorPaths") {
                    for (k, v) in entries.iter_mut() {
                        if k.starts_with("Step") && !k.ends_with("_LowLife") {
                            *v = Nd::Str(target_normal.clone());
                        } else if k.starts_with("Step") && k.ends_with("_LowLife")
                            && let Some(ref low) = target_low
                        {
                            *v = Nd::Str(low.clone());
                        }
                    }
                }
            }
            if guard_aim {
                seq.set("IsGuardRunByAiming", Nd::Bool(true));
            }
            if perm_limit > 0 {
                seq.set("AttackPermissionLimit", Nd::I32(perm_limit));
            }
        }
    }
    Ok(())
}

pub(super) fn apply_custom_ground_drop(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let drop_actor: String = param_str(def, values, "drop_actor", at)?;
    let drop_count: i32 = param_s32(def, values, "drop_count", at)?;
    let drop_prob: i32 = param_s32(def, values, "drop_probability", at)?;
    let bad_luck: f32 = param_f32(def, values, "bad_luck_rate", at)?;
    let type_hash: i32 = param_s32(def, values, "drop_type_hash", at)?;

    let actor_path: String = pk::actor_file(&n.base);
    let dp_old: String = refd_opt(base_pack, &actor_path, &format!("Components/{DROP_KEY}"))
        .ok_or(E::Format("custom_ground_drop: actor has no DropRef"))?;
    let dp_new: String = format!("Component/DropParam/{}.game__component__DropParam.bgyml", n.enemy);
    let dt_new: String = format!("Drop/DropTable/{}.game__drop__DropTable.bgyml", n.enemy);
    let ds_new: String = format!("Drop/DropSubTable/{}.game__drop__DropSubTable.bgyml", n.enemy);

    let dp_np: String = st.ensure_byml(base_pack, &dp_old, dp_new)?;
    if let Some((_, dpy)) = st.bymls.get_mut(&dp_old) {
        if !matches!(dpy.root.get("DropTableResourceList"), Some(Nd::Arr(_))) {
            return Err(E::Format("custom_ground_drop: DropParam has no DropTableResourceList").into());
        }
        dpy.root.set("DropTableResourceList", Nd::Arr(vec![Nd::Str(pk::work(&dt_new))]));
    }
    st.set_actor_ref(DROP_KEY, &dp_np);

    st.ensure_byml(base_pack, DROP_TABLE_NONE, dt_new)?;
    if let Some((_, dty)) = st.bymls.get_mut(DROP_TABLE_NONE) {
        if !matches!(dty.root.get("SubTableList"), Some(Nd::Arr(_))) {
            return Err(E::Format("custom_ground_drop: DropTable has no SubTableList").into());
        }
        dty.root.set("SubTableList", Nd::Arr(vec![Nd::Str(pk::work(&ds_new))]));
        dty.root.remove("DropTableName");
    }

    let sub_raw: Vec<u8> = if let Some(e) = base_pack.iter().find(|e| e.name == DROP_SUB_NONE) {
        e.data.clone()
    } else {
        let donor: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(DROP_SUB_DONOR))?)?;
        let se: &Entry = find_entry(&donor, DROP_SUB_NONE)?;
        st.add_peer(se.name.clone(), se.data.len());
        se.data.clone()
    };
    let mut sy: By = By::parse(&sub_raw)?;
    let item: Nd = Nd::Map(vec![
        ("BadLuckValueRate".to_string(), Nd::F32(bad_luck)),
        ("DropActorName".to_string(), Nd::Str(format!("Work/Actor/{drop_actor}.engine__actor__ActorParam.gyml"))),
        ("DropCreateCount".to_string(), Nd::U32(drop_count.max(0) as u32)),
        ("DropProbability".to_string(), Nd::I32(drop_prob)),
        ("IsReplace".to_string(), Nd::Bool(true)),
        ("MostDepletedResource".to_string(), Nd::Arr(Vec::new())),
        ("Type".to_string(), Nd::U32(type_hash as u32)),
    ]);
    sy.root.set("Items", Nd::Arr(vec![item]));
    st.bymls.insert(DROP_SUB_NONE.to_string(), (ds_new, sy));
    Ok(())
}

fn vec3_node(x: f32, y: f32, z: f32) -> Nd {
    Nd::Map(vec![("X".to_string(), Nd::F32(x)), ("Y".to_string(), Nd::F32(y)), ("Z".to_string(), Nd::F32(z))])
}

fn append_damage_blacklist(
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    atk_ids: &[(String, u32)],
) -> Result<(), Fail> {
    if atk_ids.is_empty() {
        return Ok(());
    }
    let sh_new: String = format!("Component/SensorHitParam/{}.game__component__SensorHitParam.bgyml", n.enemy);
    let actor_path: String = pk::actor_file(&n.base);
    let mut sh_by: By = if let Some(existing) = st.own_raws.get(&sh_new) {
        By::parse(existing)?
    } else if let Some(sh_old) = refd_opt(base_pack, &actor_path, "Components/SensorHitRef")
        && let Some((_, edited)) = st.bymls.get(&sh_old)
    {
        edited.clone()
    } else if let Some(sh_old) = refd_opt(base_pack, &actor_path, "Components/SensorHitRef")
        && let Some(sh_e) = base_pack.iter().find(|e| e.name == sh_old)
    {
        st.add_peer(sh_old, sh_e.data.len());
        By::parse(&sh_e.data)?
    } else {
        let res_pack: Vec<Entry> = sarc::parse(&rf.read_zs(RESIDENT_COMMON_PACK)?)?;
        let sh_e: &Entry = find_entry(&res_pack, ENEMY_COMMON_SENSOR_HIT)?;
        st.add_peer(ENEMY_COMMON_SENSOR_HIT.to_string(), sh_e.data.len());
        By::parse(&sh_e.data)?
    };
    for (id, hash) in atk_ids {
        let already: bool = sh_by
            .root
            .get("DamageBlackList")
            .and_then(Nd::as_arr)
            .is_some_and(|arr| {
                arr.iter().any(|entry| {
                    entry
                        .get("AttackIdentifierHash")
                        .and_then(Nd::as_arr)
                        .is_some_and(|hs| hs.iter().any(|v| matches!(v, Nd::U32(h) if *h == *hash)))
                })
            });
        if already {
            continue;
        }
        let bl_entry: Nd = Nd::Map(vec![
            ("AttackIdentifier".to_string(), Nd::Arr(vec![Nd::Str(id.clone())])),
            ("AttackIdentifierHash".to_string(), Nd::Arr(vec![Nd::U32(*hash)])),
            ("ExternalDamageAttributes".to_string(), Nd::Arr(Vec::new())),
            ("ExternalDamageElements".to_string(), Nd::Arr(Vec::new())),
            ("ExternalDamageTypes".to_string(), Nd::Arr(Vec::new())),
        ]);
        if let Some(arr) = sh_by.root.get_mut("DamageBlackList").and_then(Nd::as_arr_mut) {
            arr.push(bl_entry);
        } else {
            sh_by.root.set("DamageBlackList", Nd::Arr(vec![bl_entry]));
        }
    }
    let sh_data: Vec<u8> = sh_by.write()?;
    st.add_own_raw(sh_new.clone(), sh_data);
    st.set_actor_ref("SensorHitRef", &sh_new);
    Ok(())
}

fn ensure_attack_id(item: &mut Nd, fallback_id: &str) -> (String, u32) {
    if let Some(existing) = item.get("AttackIdentifier").and_then(Nd::as_str)
        && !existing.is_empty()
    {
        let h: u32 = match item.get("AttackIdentifierHash") {
            Some(Nd::U32(v)) if *v != 0 => *v,
            _ => crate::murmur::murmur3_32(existing.as_bytes(), 0),
        };
        return (existing.to_string(), h);
    }
    let h: u32 = crate::murmur::murmur3_32(fallback_id.as_bytes(), 0);
    item.set("AttackIdentifier", Nd::Str(fallback_id.to_string()));
    item.set("AttackIdentifierHash", Nd::U32(h));
    (fallback_id.to_string(), h)
}

pub(super) fn apply_shockwave_hitbox(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let top_y: f32 = param_f32(def, values, "top_y", at)?;
    let bottom_y: f32 = param_f32(def, values, "bottom_y", at)?;
    let radius: f32 = param_f32(def, values, "radius", at)?.max(0.1);
    let ignore_occlusion: bool = param_bool(def, values, "ignore_occlusion", at)?;
    let hits_enemies: bool = param_bool(def, values, "hits_enemies", at)?;
    let hi: f32 = top_y.max(bottom_y);
    let lo: f32 = top_y.min(bottom_y);
    let sw_actor: String = format!("{}_ShockWave", n.enemy);
    let base_es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(SHOCKWAVE_ACTOR))?)?;
    let mut new_es: Vec<Entry> = base_es.clone();
    let mut sw_refs: Vec<(&str, String)> = Vec::new();

    let shape_e: &Entry = find_entry(&base_es, SHOCKWAVE_ATK_SHAPE)?;
    let mut y: By = By::parse(&shape_e.data)?;
    let center_y: f32 = (hi + lo) * 0.5;
    let h: f32 = hi - lo;
    let vol: f32 = std::f32::consts::PI * radius * radius * (h + (4.0 / 3.0) * radius);
    let auto_calc: Nd = Nd::Map(vec![
        ("Axis".to_string(), vec3_node(0.0, 0.0, 0.0)),
        ("Center".to_string(), vec3_node(0.0, center_y, 0.0)),
        ("Max".to_string(), vec3_node(radius, hi + radius, radius)),
        ("Min".to_string(), vec3_node(-radius, lo - radius, -radius)),
        ("Tensor".to_string(), vec3_node(0.4, 0.4, 0.4)),
        ("Volume".to_string(), Nd::F32(vol)),
    ]);
    let capsule: Nd = Nd::Map(vec![
        ("CenterA".to_string(), vec3_node(0.0, hi, 0.0)),
        ("CenterB".to_string(), vec3_node(0.0, lo, 0.0)),
        ("MaterialPresets".to_string(), Nd::Arr(vec![Nd::Str("Material_Character".to_string())])),
        ("Radius".to_string(), Nd::F32(radius)),
    ]);
    y.root = Nd::Map(vec![("AutoCalc".to_string(), auto_calc), ("Capsule".to_string(), Nd::Arr(vec![capsule]))]);
    let shape_new: String = format!("Phive/ShapeParam/{sw_actor}_Atk.phive__ShapeParam.bgyml");
    new_es.push(Entry { name: shape_new.clone(), data: y.write()? });

    let cs_e: &Entry = find_entry(&base_es, SHOCKWAVE_CTRL_SET)?;
    let mut csy: By = By::parse(&cs_e.data)?;
    if let Some(arr) = csy.root.get_mut("ShapeNamePathAry").and_then(Nd::as_arr_mut) {
        for item in arr.iter_mut() {
            if item.get("FilePath").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_MoblinClub_ShockWave_Atk")) {
                item.set("FilePath", Nd::Str(pk::work(&shape_new)));
            }
        }
    }

    if ignore_occlusion || hits_enemies {
        let sh_e: &Entry = find_entry(&base_es, SHOCKWAVE_SENSOR_HIT)?;
        let mut sy: By = By::parse(&sh_e.data)?;
        if ignore_occlusion {
            sy.root.set("IsIgnoreOcclusionCheckAtHit", Nd::Bool(true));
        }
        if hits_enemies {
            sy.root.set("IsThroughSameAffiliation", Nd::Bool(false));
            sy.root.set("AttackIdSyncMethod", Nd::U32(NO_SYNC_METHOD));
            sy.root.set("IsForceUseDynamicObjOccluCheck", Nd::Bool(false));
        }
        let sh_new: String = format!("Component/SensorHitParam/{sw_actor}.game__component__SensorHitParam.bgyml");
        new_es.push(Entry { name: sh_new.clone(), data: sy.write()? });
        sw_refs.push(("SensorHitRef", format!("?{sh_new}")));
    }

    if hits_enemies {
        let rb_e: &Entry = find_entry(&base_es, SHOCKWAVE_ATK_RB)?;
        let mut ry: By = By::parse(&rb_e.data)?;
        ry.root.set("LayerSensor", Nd::Str("AttackAll".to_string()));
        let rb_new: String = format!("Phive/RigidBodySensorParam/{sw_actor}_AtkBody.phive__RigidBodySensorParam.bgyml");
        new_es.push(Entry { name: rb_new.clone(), data: ry.write()? });

        let cc_e: &Entry = find_entry(&base_es, SHOCKWAVE_CC_VANILLA)?;
        let mut cy: By = By::parse(&cc_e.data)?;
        cy.root.set("LayerHitMask", Nd::Str("AttackAllReceipt".to_string()));
        let cc_new: String = format!("Phive/ContactCollectionSensorParam/{sw_actor}_AttackAllReceipt.phive__ContactCollectionSensorParam.bgyml");
        new_es.push(Entry { name: cc_new.clone(), data: cy.write()? });

        if let Some(arr) = csy.root.get_mut("RigidBodySensorNamePathAry").and_then(Nd::as_arr_mut) {
            for item in arr.iter_mut() {
                if item.get("FilePath").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_MoblinClub_ShockWave_AtkBody")) {
                    item.set("FilePath", Nd::Str(pk::work(&rb_new)));
                }
            }
        }
        if let Some(arr) = csy.root.get_mut("CColSensorNamePathAry").and_then(Nd::as_arr_mut) {
            for item in arr.iter_mut() {
                if item.get("Name").and_then(Nd::as_str) == Some("AtkBody") {
                    item.set("FilePath", Nd::Str(pk::work(&cc_new)));
                }
            }
        }

        let ap_e: &Entry = find_entry(&base_es, SHOCKWAVE_ATK_PARAM)?;
        let mut ay: By = By::parse(&ap_e.data)?;
        let mut atk_ids: Vec<(String, u32)> = Vec::new();
        if let Some(arr) = ay.root.get_mut("AttackParams").and_then(Nd::as_arr_mut) {
            for item in arr.iter_mut() {
                let pair: (String, u32) = ensure_attack_id(item, SHOCKWAVE_ATK_ID);
                if !atk_ids.iter().any(|(_, h)| *h == pair.1) {
                    atk_ids.push(pair);
                }
                item.set("ForceOverwriteAffiliation", Nd::U32(NEUTRAL_AFFILIATION));
            }
        }
        let ap_new: String = format!("GameBalance/AttackParam/{sw_actor}.game__gamebalance__AttackParam.bgyml");
        new_es.push(Entry { name: ap_new.clone(), data: ay.write()? });

        let gpt_e: &Entry = find_entry(&base_es, SHOCKWAVE_GPT)?;
        let mut gpty: By = By::parse(&gpt_e.data)?;
        if let Some(comps) = gpty.root.get_mut("Components") {
            comps.set("gamebalance_AttackParam", Nd::Str(format!("?{ap_new}")));
        }
        let gpt_new: String = format!("GameParameter/GameParameterTable/{sw_actor}.engine__actor__GameParameterTable.bgyml");
        new_es.push(Entry { name: gpt_new.clone(), data: gpty.write()? });
        sw_refs.push(("GameParameterTableRef", format!("?{gpt_new}")));

        append_damage_blacklist(base_pack, rf, n, st, &atk_ids)?;
    }

    let cs_new: String = format!("Phive/ControllerSetParam/{sw_actor}.phive__ControllerSetParam.bgyml");
    new_es.push(Entry { name: cs_new.clone(), data: csy.write()? });

    let phys_e: &Entry = find_entry(&base_es, SHOCKWAVE_PHYS)?;
    let mut physy: By = By::parse(&phys_e.data)?;
    physy.root.set("ControllerSetPath", Nd::Str(pk::work(&cs_new)));
    let phys_new: String = format!("Component/Physics/{sw_actor}.engine__component__PhysicsParam.bgyml");
    new_es.push(Entry { name: phys_new.clone(), data: physy.write()? });
    sw_refs.push(("PhysicsRef", format!("?{phys_new}")));

    let sw_ap: Vec<u8> = pk::actor_param_with(SHOCKWAVE_ACTOR, &sw_refs)?;
    new_es.push(Entry { name: pk::actor_file(&sw_actor), data: sw_ap });
    st.add_extra_pack(sw_actor.clone(), Some(SHOCKWAVE_ACTOR.to_string()), base_es, new_es);

    let shooter_old: String = st.resolve_and_wire_data(base_pack, n, SHOOTER_PARAM, at)?;
    let (_, shooter_by): &mut (String, By) = st.bymls.get_mut(&shooter_old).ok_or(E::Format("shockwave_hitbox: ShooterParam missing"))?;
    let settings: &mut Vec<Nd> = shooter_by
        .root
        .get_mut("ShootableActorSettings")
        .and_then(Nd::as_arr_mut)
        .ok_or(E::Format("shockwave_hitbox: ShooterParam has no ShootableActorSettings"))?;
    let sw_work: String = pk::work(&pk::actor_file(&sw_actor));
    let mut updated_shooter: bool = false;
    for item in settings.iter_mut() {
        if item.get("Actor").and_then(Nd::as_str).is_some_and(|a| a.contains(SHOCKWAVE_ACTOR)) {
            item.set("Actor", Nd::Str(sw_work.clone()));
            updated_shooter = true;
        }
    }
    if !updated_shooter
        && let Some(first) = settings.first_mut()
    {
        first.set("Actor", Nd::Str(sw_work));
    }
    Ok(())
}

pub(super) fn apply_fire_breath_clearance(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let radius: f32 = param_f32(def, values, "radius", at)?.max(0.05);
    let ignore_terrain: bool = param_bool(def, values, "ignore_terrain", at)?;
    let Some(ref module_path) = n.module else {
        return Err(E::Format("fire_breath_clearance: base pack has no basicattack module").into());
    };
    let new_path: String = st.ensure_ainb(base_pack, n, module_path)?;
    st.repoint_ainb(base_pack, n, module_path, &new_path, &mut BS::new())?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(module_path).ok_or(E::Format("fire_breath_clearance: missing basicattack ainb"))?;
    let mut touched: usize = 0;
    for i in a.find_els(SPHERE_CAST_QUERY) {
        if a.find_in(i, F32_IN, "Radius").is_some() {
            a.force_f32(i, "Radius", radius)?;
            touched += 1;
        }
        if ignore_terrain && a.find_in(i, 0, "LayerHitMaskEntity").is_some() {
            a.force_s32(i, "LayerHitMaskEntity", 0)?;
        }
    }
    if touched == 0 {
        return Err(E::Format("fire_breath_clearance: basicattack has no sphere cast Radius input").into());
    }
    Ok(())
}

fn check_actor_token(def: &BehaviorCardDef, at: usize, name: &str, val: &str) -> Result<(), Fail> {
    if val.is_empty() || val.contains('/') || val.contains('\\') || val.contains("..") {
        return Err(Refusal::new(Kind::BadValue, format!("{}: invalid {name} '{val}'", def.id)).at_change(at).at_card(def.id).into());
    }
    Ok(())
}

pub(super) const CONVERSION_ELEMENTS: &[ParamDefault] = &[ParamDefault::Str(""), ParamDefault::Str("fire"), ParamDefault::Str("ice"), ParamDefault::Str("fire_ice")];
const MAX_CONVERSION_DAMAGE: i32 = 80;

#[derive(Default)]
pub(super) struct Conversion<'a> {
    pub element: &'a str,
    pub damage: i32,
    pub elink_user: &'a str,
    pub spare_enemies: bool,
}

const ENEMY_ONLY_SENSORS: [(&str, &str, &str, &str); 2] = [
    ("RigidBodySensorNamePathAry", "LayerSensor", "AttackAll", "EnemyAttack"),
    ("CColSensorNamePathAry", "LayerHitMask", "AttackAllReceipt", "EnemyAttackReceipt"),
];

fn spare_other_enemies(base: &[Entry], donor: &str, name: &str, out: &mut Vec<Entry>, refs: &mut Vec<(&str, String)>) -> Result<(), Fail> {
    let missing = || Refusal::new(Kind::DataFile, format!("{donor} has no AttackAll sensors in its own pack to narrow"));
    let physics_old: String = refd_opt(base, &pk::actor_file(donor), "Components/PhysicsRef").ok_or_else(missing)?;
    let set_old: String = refd_opt(base, &physics_old, "ControllerSetPath").ok_or_else(missing)?;
    let mut set: By = By::parse(&find_entry(base, &set_old)?.data)?;
    for (list, field, from, to) in ENEMY_ONLY_SENSORS {
        let mut narrowed: usize = 0;
        for (i, row) in set.root.get_mut(list).and_then(Nd::as_arr_mut).ok_or_else(missing)?.iter_mut().enumerate() {
            let Some(old) = row.get("FilePath").and_then(Nd::as_str).and_then(resolve_ref) else {
                continue;
            };
            let Some(file) = base.iter().find(|e| e.name == old) else {
                continue;
            };
            let mut sensor: By = By::parse(&file.data)?;
            if sensor.root.get(field).and_then(Nd::as_str) != Some(from) {
                continue;
            }
            sensor.root.set(field, Nd::Str(to.to_string()));
            let (dir, leaf): (&str, &str) = old.rsplit_once('/').ok_or_else(missing)?;
            let (_, kind): (&str, &str) = leaf.split_once('.').ok_or_else(missing)?;
            let new: String = format!("{dir}/{name}_{to}_{i}.{kind}");
            row.set("FilePath", Nd::Str(pk::work(&new)));
            out.push(Entry { name: new, data: sensor.write()? });
            narrowed += 1;
        }
        if narrowed == 0 {
            return Err(missing().into());
        }
    }
    let set_new: String = format!("Phive/ControllerSetParam/{name}.phive__ControllerSetParam.bgyml");
    let physics_new: String = format!("Component/Physics/{name}.engine__component__PhysicsParam.bgyml");
    let mut physics: By = By::parse(&find_entry(base, &physics_old)?.data)?;
    physics.root.set("ControllerSetPath", Nd::Str(pk::work(&set_new)));
    out.push(Entry { name: set_new, data: set.write()? });
    out.push(Entry { name: physics_new.clone(), data: physics.write()? });
    refs.push(("PhysicsRef", format!("?{physics_new}")));
    Ok(())
}

impl Conversion<'_> {
    fn check(&self, rf: &mut Romfs) -> Result<Vec<u32>, Fail> {
        let refuse = |why: String| Refusal::new(Kind::BadValue, why);
        let elements: Vec<u32> = match self.element {
            "" => Vec::new(),
            "fire" => vec![ELEM_FIRE],
            "ice" => vec![ELEM_ICE],
            "fire_ice" => vec![ELEM_FIRE, ELEM_ICE],
            other => return Err(refuse(format!("unsupported projectile element {other:?} (expected fire, ice, fire_ice or empty)")).into()),
        };
        if !(0..=MAX_CONVERSION_DAMAGE).contains(&self.damage) {
            return Err(refuse(format!("Use 0 to {MAX_CONVERSION_DAMAGE} for the projectile damage")).into());
        }
        if !self.elink_user.is_empty() && elink::Link::parse(&rf.read_zs(elink::FILE)?)?.user(self.elink_user).is_none() {
            return Err(refuse(format!("the game has no effect user {:?}", self.elink_user)).into());
        }
        Ok(elements)
    }

    fn write(&self, elements: &[u32], base: &[Entry], donor: &str, name: &str, out: &mut Vec<Entry>, refs: &mut Vec<(&str, String)>) -> Result<(), Fail> {
        let actor: String = pk::actor_file(donor);
        let need = |from: &str, key: &str| {
            refd_opt(base, from, key).ok_or_else(|| Refusal::new(Kind::BadValue, format!("{donor} has no {key} file in its own pack to convert")))
        };
        if !elements.is_empty() || self.damage > 0 {
            let table_old: String = need(&actor, "Components/GameParameterTableRef")?;
            let attack_old: String = need(&table_old, "Components/gamebalance_AttackParam")?;
            let mut attack: By = By::parse(&find_entry(base, &attack_old)?.data)?;
            if !elements.is_empty() {
                let rows: &mut Vec<Nd> = attack.root.get_mut("AttackParams").and_then(Nd::as_arr_mut).ok_or(E::Format("The donor projectile has no AttackParams"))?;
                for row in rows.iter_mut() {
                    row.set("DamageElements", Nd::Arr(elements.iter().map(|&h| Nd::U32(h)).collect()));
                }
            }
            if self.damage > 0 {
                attack.root.set("BaseAttackPower", Nd::I32(self.damage));
            }
            let attack_new: String = format!("GameBalance/AttackParam/{name}.game__gamebalance__AttackParam.bgyml");
            let table_new: String = format!("GameParameter/GameParameterTable/{name}.engine__actor__GameParameterTable.bgyml");
            let mut table: By = By::parse(&find_entry(base, &table_old)?.data)?;
            let comps: &mut Nd = table.root.get_mut("Components").ok_or(E::Format("The donor projectile's parameter table has no Components"))?;
            comps.set("gamebalance_AttackParam", Nd::Str(format!("?{attack_new}")));
            out.push(Entry { name: attack_new, data: attack.write()? });
            out.push(Entry { name: table_new.clone(), data: table.write()? });
            refs.push(("GameParameterTableRef", format!("?{table_new}")));
        }
        if self.element == "ice"
            && let Some(old) = refd_opt(base, &actor, "Components/ChemicalRef")
        {
            let mut chem: By = By::parse(&find_entry(base, &old)?.data)?;
            let mut burning: usize = 0;
            if let Some(objects) = chem.root.get_mut("Object").and_then(Nd::as_arr_mut) {
                for o in objects.iter_mut().filter(|o| matches!(o.get("InitialBurn"), Some(Nd::Bool(true)))) {
                    o.set("InitialBurn", Nd::Bool(false));
                    burning += 1;
                }
            }
            if burning > 0 {
                let new: String = format!("Component/ChemicalParam/{name}.game__component__ChemicalParam.bgyml");
                out.push(Entry { name: new.clone(), data: chem.write()? });
                refs.push(("ChemicalRef", format!("?{new}")));
            }
        }
        if !self.elink_user.is_empty() {
            let old: String = need(&actor, "Components/ELinkRef")?;
            let mut link: By = By::parse(&find_entry(base, &old)?.data)?;
            link.root.set("UserName", Nd::Str(self.elink_user.to_string()));
            let new: String = format!("Component/ELink/{name}.engine__component__ELinkParam.bgyml");
            out.push(Entry { name: new.clone(), data: link.write()? });
            refs.push(("ELinkRef", format!("?{new}")));
        }
        if self.spare_enemies {
            spare_other_enemies(base, donor, name, out, refs)?;
        }
        Ok(())
    }
}

pub(super) fn waits_for_request(setting: &Nd) -> bool {
    match setting.get("CreateMethod") {
        Some(Nd::U32(v)) => *v == murmur3_32(ON_REQUEST.as_bytes(), 0),
        Some(Nd::I32(v)) => *v as u32 == murmur3_32(ON_REQUEST.as_bytes(), 0),
        Some(Nd::Str(s)) => s == ON_REQUEST,
        _ => false,
    }
}

pub(super) fn slot_hash(setting: &Nd) -> Option<u32> {
    match setting.get("KeyHash")? {
        Nd::U32(v) => Some(*v),
        Nd::I32(v) => Some(*v as u32),
        _ => None,
    }
}

fn shooter_settings(y: &mut By) -> Res<&mut Vec<Nd>> {
    y.root.get_mut("ShootableActorSettings").and_then(Nd::as_arr_mut).ok_or(E::Format("shooter: ShooterParam has no ShootableActorSettings"))
}

fn donor_shooter(def: &BehaviorCardDef, rf: &mut Romfs, donor_actor: &str) -> Result<(String, usize, By), Fail> {
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(donor_actor))?)?;
    let path: String = refd_opt(&es, &pk::actor_file(donor_actor), "Components/ShooterRef")
        .ok_or_else(|| E::Msg(format!("{}: {donor_actor} has no ShooterRef", def.id)))?;
    let entry: &Entry = find_entry(&es, &path)?;
    let y: By = By::parse(&entry.data)?;
    Ok((path, entry.data.len(), y))
}

fn check_ready_slot(def: &BehaviorCardDef, at: usize, donor_actor: &str, setting: &Nd) -> Result<(), Fail> {
    if waits_for_request(setting) {
        return Err(Refusal::new(
            Kind::BadValue,
            format!("{}: {donor_actor} only creates its projectile on request, so the shooter would never fire. Use a donor that creates it on initialization", def.id),
        )
        .at_change(at)
        .at_card(def.id)
        .into());
    }
    Ok(())
}

pub(super) fn append_shooter_slot(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    donor_actor: &str,
    donor_projectile: &str,
    projectile_name: &str,
    slot: Option<&str>,
) -> Result<Option<u32>, Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, format!("{}: {why}", def.id)).at_change(at).at_card(def.id);
    check_actor_token(def, at, "donor_actor", donor_actor)?;
    check_actor_token(def, at, "donor_projectile", donor_projectile)?;
    check_actor_token(def, at, "projectile_name", projectile_name)?;
    if matches!(slot, Some("")) {
        return Err(refuse("a new shooter slot needs a name".into()).into());
    }
    let (_, _, mut donor): (String, usize, By) = donor_shooter(def, rf, donor_actor)?;
    let mut row: Nd = match slot {
        Some(_) => {
            let wanted: String = pk::work(&pk::actor_file(donor_projectile));
            shooter_settings(&mut donor)?
                .iter()
                .find(|s| s.get("Actor").and_then(Nd::as_str) == Some(wanted.as_str()))
                .cloned()
                .ok_or_else(|| refuse(format!("{donor_actor} does not shoot {donor_projectile}")))?
        }
        None => shooter_settings(&mut donor)?.first().cloned().ok_or(E::Format("attach_shooter_projectile: ShootableActorSettings is empty"))?,
    };
    check_ready_slot(def, at, donor_actor, &row)?;
    let (hash, dup_msg): (Option<u32>, String) = match slot {
        Some(name) => {
            let h: u32 = murmur3_32(name.as_bytes(), 0);
            let key: Nd = if matches!(row.get("KeyHash"), Some(Nd::I32(_))) { Nd::I32(h as i32) } else { Nd::U32(h) };
            row.set("KeyHash", key);
            (Some(h), format!("{} already has a shooter slot named {name}", n.enemy))
        }
        None => (slot_hash(&row), format!("{} already has a shooter slot with the same name as the first one of {donor_actor}", n.base)),
    };
    row.set("Actor", Nd::Str(pk::work(&pk::actor_file(projectile_name))));

    let own: Option<String> = st.actor_refs.get("ShooterRef").and_then(|r| r.strip_prefix('?')).map(str::to_string);
    let file: String = match own {
        Some(new) => st.bymls.iter().find(|(_, (p, _))| *p == new).map(|(old, _)| old.clone()).ok_or(E::Format("append_shooter_slot: the attached ShooterParam is missing"))?,
        None => st.resolve_and_wire_data(base_pack, n, SHOOTER_PARAM, at)?,
    };
    let (_, mine): &mut (String, By) = st.bymls.get_mut(&file).ok_or(E::Format("append_shooter_slot: ShooterParam missing"))?;
    let settings: &mut Vec<Nd> = shooter_settings(mine)?;
    if hash.is_some() && settings.iter().any(|s| slot_hash(s) == hash) {
        return Err(refuse(dup_msg).into());
    }
    settings.push(row);
    Ok(hash)
}

pub(super) fn clone_projectile(
    def: &BehaviorCardDef,
    rf: &mut Romfs,
    st: &mut State,
    at: usize,
    donor_projectile: &str,
    projectile_name: &str,
    range: f32,
    radius_scale: f32,
    power_rate: f32,
    damage: i32,
    convert: &Conversion,
) -> Result<(), Fail> {
    check_actor_token(def, at, "donor_projectile", donor_projectile)?;
    check_actor_token(def, at, "projectile_name", projectile_name)?;
    for (nm, v) in [("range", range), ("radius_scale", radius_scale), ("power_rate", power_rate)] {
        if !v.is_finite() || v <= 0.0 {
            return Err(Refusal::new(Kind::BadValue, format!("{}: {nm} must be positive and finite", def.id)).at_change(at).at_card(def.id).into());
        }
    }
    if damage < 0 {
        return Err(Refusal::new(Kind::BadValue, format!("{}: damage must be non-negative", def.id)).at_change(at).at_card(def.id).into());
    }
    let place = |f: Fail| match f {
        Fail::Refused(r) => Fail::Refused(r.at_change(at).at_card(def.id)),
        other => other,
    };
    let elements: Vec<u32> = convert.check(rf).map_err(place)?;

    let proj_base: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(donor_projectile))?)?;
    let mut proj_new: Vec<Entry> = proj_base.clone();
    let proj_actor_path: String = pk::actor_file(donor_projectile);
    let mut proj_refs: Vec<(&str, String)> = Vec::new();
    if let Some(bb_info_old) = refd_opt(&proj_base, &proj_actor_path, "Components/BlackboardRef") {
        let mut info_by: By = By::parse(&find_entry(&proj_base, &bb_info_old)?.data)?;
        let bb_table_new: String = format!("Component/Blackboard/BlackboardParamTable/{projectile_name}.engine__component__BlackboardParamTable.bgyml");
        let bb_info_new: String = format!("Component/Blackboard/BlackboardInfo/{projectile_name}.engine__component__BlackboardInfo.bgyml");
        if let Some(Nd::Arr(tables)) = info_by.root.get_mut("BlackboardParamTables")
            && let Some(first_str) = tables.first().and_then(Nd::as_str).map(str::to_string)
            && let Some(tbl_old) = resolve_ref(&first_str)
            && let Some(tbl_entry) = proj_base.iter().find(|e| e.name == tbl_old)
        {
            let mut tbl_by: By = By::parse(&tbl_entry.data)?;
            if let Some(Nd::Arr(f32s)) = tbl_by.root.get_mut("BlackboardParamF32Array") {
                for row in f32s.iter_mut() {
                    match row.get("BBKey").and_then(Nd::as_str) {
                        Some("BeamPowerRate") => {
                            row.set("InitVal", Nd::F32(power_rate));
                        }
                        Some("BeamosBeamRange") => {
                            row.set("InitVal", Nd::F32(range));
                            row.set("IsInstanceParam", Nd::Bool(false));
                        }
                        Some("BeamRadiusScale") => {
                            row.set("InitVal", Nd::F32(radius_scale));
                        }
                        _ => {}
                    }
                }
            }
            if let Some(Nd::Arr(s32s)) = tbl_by.root.get_mut("BlackboardParamS32Array") {
                for row in s32s.iter_mut() {
                    if row.get("BBKey").and_then(Nd::as_str) == Some("BeamosBeamDamage") {
                        row.set("InitVal", Nd::I32(damage));
                    }
                }
            }
            tables[0] = Nd::Str(pk::work(&bb_table_new));
            proj_new.push(Entry { name: bb_table_new, data: tbl_by.write()? });
        }
        proj_new.push(Entry { name: bb_info_new.clone(), data: info_by.write()? });
        proj_refs.push(("BlackboardRef", format!("?{bb_info_new}")));
    }
    convert.write(&elements, &proj_base, donor_projectile, projectile_name, &mut proj_new, &mut proj_refs).map_err(place)?;
    let proj_ap: Vec<u8> = pk::actor_param_with(donor_projectile, &proj_refs)?;
    proj_new.push(Entry { name: pk::actor_file(projectile_name), data: proj_ap });
    st.add_extra_pack(projectile_name.to_string(), Some(donor_projectile.to_string()), proj_base, proj_new);
    Ok(())
}

pub(super) fn attach_shooter_pack(
    def: &BehaviorCardDef,
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    donor_actor: &str,
    donor_projectile: &str,
    projectile_name: &str,
    range: f32,
    radius_scale: f32,
    power_rate: f32,
    damage: i32,
    convert: &Conversion,
    append: bool,
) -> Result<Option<u32>, Fail> {
    check_actor_token(def, at, "donor_actor", donor_actor)?;
    clone_projectile(def, rf, st, at, donor_projectile, projectile_name, range, radius_scale, power_rate, damage, convert)?;
    if append && (st.actor_refs.contains_key("ShooterRef") || refd_opt(es, &pk::actor_file(&n.base), "Components/ShooterRef").is_some()) {
        return append_shooter_slot(def, es, rf, n, st, at, donor_actor, donor_projectile, projectile_name, None);
    }
    let (shooter_src, shooter_len, mut shooter_by): (String, usize, By) = donor_shooter(def, rf, donor_actor)?;
    let first: &mut Nd = shooter_settings(&mut shooter_by)?.first_mut().ok_or(E::Format("attach_shooter_projectile: ShootableActorSettings is empty"))?;
    check_ready_slot(def, at, donor_actor, first)?;
    first.set("Actor", Nd::Str(pk::work(&pk::actor_file(projectile_name))));
    let slot: Option<u32> = slot_hash(first);
    let shooter_new: String = format!("Component/ShooterParam/{}.game__component__ShooterParam.bgyml", n.enemy);
    st.add_peer(shooter_src.clone(), shooter_len);
    st.bymls.insert(shooter_src, (shooter_new.clone(), shooter_by));
    st.set_actor_ref("ShooterRef", &shooter_new);
    Ok(slot)
}

const SW_LAND_AINB: &str = "AI/Enemy_Skullwalltula_LandBattle.actionseq.root.ainb";
const SW_RETURN_HOME_AINB: &str = "AI/Enemy_Skullwalltula_RetrunToHome.actionseq.root.ainb";
const SW_BACK_HOME_AINB: &str = "AI/SkullwalltulaBackHome.module.ainb";
const SW_ALERT_AINB: &str = "AI/SkullwalltulaAlert.module.ainb";
const SW_ATTACK_AINB: &str = "AI/SkullwalltulaBasicAttack.module.ainb";
const SW_EXEC_AS: &str = "ExecuteASPlay";
const SW_ROTATE_Q: &str = "QueryPhysicsCctCalcDirAxisRotateToTarget";
const SW_MOVE_FREE: &str = "ExecutePhysicsSetCharacterMoveStateFree";
const SW_HOME_POS: &str = "QueryActorGetHomePosition";
const SW_ACTOR_POS: &str = "QueryActorGetPosition";
const SW_DIST_Q: &str = "QueryMathCalcVectorDistance";
const SW_LEQ_F32: &str = "SelectorMathLessOrEqualF32";
const SW_APPROACH_SPEED: &str = "QueryApproachSpeed";
const SW_DIV_F32: &str = "QueryMathDivF32";
const SW_FORCE_RESULT: &str = "SelectorGenericForceResult";
const SW_PHYSICS_REF: &str = "PhysicsRef";

fn sw_home_readers(a: &Ainb) -> Res<Vec<(usize, String)>> {
    let home_els: Vec<usize> = a.find_els(SW_HOME_POS);
    if home_els.is_empty() {
        return Err(E::Msg(format!("skullwalltula_floor_mode: {SW_BACK_HOME_AINB} lacks {SW_HOME_POS}")));
    }
    let mut readers: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, VEC3F) {
            let Some(x) = a.input(VEC3F, g) else {
                continue;
            };
            if home_els.iter().any(|&h| x.src == h as i16) {
                readers.push((i, a.s(x.name).to_string()));
            }
        }
    }
    if readers.is_empty() {
        return Err(E::Msg(format!("skullwalltula_floor_mode: {SW_BACK_HOME_AINB} has no {SW_HOME_POS} readers")));
    }
    Ok(readers)
}

fn sw_set_dist_stop(a: &mut Ainb, stop_dist: f32) -> Res<()> {
    let dist_els: Vec<usize> = a.find_els(SW_DIST_Q);
    let mut touched: usize = 0;
    for i in a.find_els(SW_LEQ_F32) {
        let reads_dist: bool = a
            .find_in(i, F32_IN, "F32")
            .and_then(|g| a.input(F32_IN, g))
            .is_some_and(|x| dist_els.iter().any(|&d| x.src == d as i16));
        if reads_dist {
            a.force_f32(i, "F32Base", stop_dist)?;
            touched += 1;
        }
    }
    if touched == 0 {
        return Err(E::Msg(format!("skullwalltula_floor_mode: {SW_BACK_HOME_AINB} has no distance stop selector")));
    }
    Ok(())
}

fn replace_exact_str(node: &mut Nd, from: &str, to: &str) -> usize {
    match node {
        Nd::Str(s) if s == from => {
            *s = to.to_string();
            1
        }
        Nd::Arr(items) => items.iter_mut().map(|x| replace_exact_str(x, from, to)).sum(),
        Nd::Map(pairs) => pairs.iter_mut().map(|(_, v)| replace_exact_str(v, from, to)).sum(),
        _ => 0,
    }
}

pub(super) fn apply_attach_shooter_projectile(
    def: &BehaviorCardDef,
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let donor_actor: String = param_str(def, values, "donor_actor", at)?;
    let donor_projectile: String = param_str(def, values, "donor_projectile", at)?;
    let projectile_name: String = param_str(def, values, "projectile_name", at)?;
    let range: f32 = param_f32(def, values, "range", at)?;
    let radius_scale: f32 = param_f32(def, values, "radius_scale", at)?;
    let power_rate: f32 = param_f32(def, values, "power_rate", at)?;
    let damage: i32 = param_s32(def, values, "damage", at)?;
    attach_shooter_pack(def, es, rf, n, st, at, &donor_actor, &donor_projectile, &projectile_name, range, radius_scale, power_rate, damage, &Conversion::default(), false)?;
    Ok(())
}

pub(super) fn derived_projectile_name(donor_projectile: &str, enemy: &str, override_name: &str) -> String {
    if !override_name.is_empty() {
        return override_name.to_string();
    }
    format!("{donor_projectile}_{enemy}")
}

pub(super) fn apply_shooter_move(
    def: &BehaviorCardDef,
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let donor_actor: String = param_str(def, values, "donor_actor", at)?;
    let donor_projectile: String = param_str(def, values, "donor_projectile", at)?;
    let raw_name: String = param_str(def, values, "projectile_name", at)?;
    let projectile_name: String = derived_projectile_name(&donor_projectile, &n.enemy, &raw_name);
    let range: f32 = param_f32(def, values, "range", at)?;
    let radius_scale: f32 = param_f32(def, values, "radius_scale", at)?;
    let power_rate: f32 = param_f32(def, values, "power_rate", at)?;
    let damage: i32 = param_s32(def, values, "damage", at)?;
    attach_shooter_pack(def, es, rf, n, st, at, &donor_actor, &donor_projectile, &projectile_name, range, radius_scale, power_rate, damage, &Conversion::default(), false)?;
    Ok(())
}

pub fn gate_int_gte(a: &mut Ainb, seed: &str, flag_name: &str, threshold: i32, yes: usize, no: usize) -> Res<usize> {
    let val: usize = ee::get_int(a, &format!("{seed} val"), flag_name)?;
    let cmp_seed: String = format!("{seed} gte");
    let le: Spec = Spec::query(ee::LE_S32, &cmp_seed)
        .constant(0, "S32", threshold.to_le_bytes().to_vec())
        .linked(0, "S32Base", val, 0)
        .out(1, "Result");
    let cond: usize = ee::add_linked_int(a, &le)?;
    let sw_seed: String = format!("{seed} gate");
    let mut sw: Spec = hook::switch(&sw_seed, cond, yes, no);
    for x in sw.props.iter_mut().filter(|x| x.1 == "IsNoSelectWhenChildBusy") {
        x.2 = flag(true);
    }
    a.add_node(&sw)
}

pub(super) fn apply_gamedata_int_gte(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(def.id);
    let flag_name: String = param_str(def, values, "flag", at)?;
    let threshold: i32 = param_s32(def, values, "value", at)?;
    let command: String = param_str(def, values, "command", at)?;
    let when_true: String = param_str(def, values, "when_true", at)?;
    let when_false: String = param_str(def, values, "when_false", at)?;
    if flag_name.is_empty() {
        return Err(refuse("gamedata_int_gte: flag must not be empty".into()).into());
    }
    if command.is_empty() {
        return Err(refuse("gamedata_int_gte: command must not be empty".into()).into());
    }
    if when_true.is_empty() && when_false.is_empty() {
        return Err(refuse("gamedata_int_gte: set when_true or when_false".into()).into());
    }
    let path: String = resolve_graph(base_pack, n, &Graph::ActionRoot)?;
    let dst: String = st.ensure_ainb(base_pack, n, &path)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("gamedata_int_gte: ActionRoot missing"))?;
    let base_root: usize = a.cmd_root(&command).ok_or_else(|| refuse(format!("{} has no {command} action", n.base)))?;
    let yes_root: usize = if when_true.is_empty() {
        base_root
    } else {
        a.cmd_root(&when_true).ok_or_else(|| refuse(format!("{} has no {when_true} action", n.base)))?
    };
    let no_root: usize = if when_false.is_empty() {
        base_root
    } else {
        a.cmd_root(&when_false).ok_or_else(|| refuse(format!("{} has no {when_false} action", n.base)))?
    };
    let seed: String = format!("gd_gte:{}:{flag_name}:{command}:{at}", n.enemy);
    let gate: usize = gate_int_gte(a, &seed, &flag_name, threshold, yes_root, no_root)?;
    crate::ainb::graft::set_command(a, &command, gate)?;
    st.repoint_ainb(base_pack, n, &path, &dst, &mut BS::new())
}

fn bb_set_s32_node(a: &mut Ainb, seed: &str, key: &str, value: i32) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node("ExecuteBlackboardSetS32", seed)
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", flag(true))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, "BlackboardKey", k)
            .constant(0, "S32", value.to_le_bytes().to_vec()),
    )
}

fn bb_set_bool_node(a: &mut Ainb, seed: &str, key: &str, value: bool) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", seed)
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", flag(true))
            .prop(1, "IsIgnoreNotExistsError", flag(false))
            .prop(3, "BlackboardKey", k)
            .constant(1, "Bool", flag(value)),
    )
}

pub(super) fn as_bb_set_f32_node(a: &mut Ainb, seed: &str, key: &str, value: f32) -> Res<usize> {
    let k: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node("OneshotTrySetF32ToASBlackboard", seed)
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(3, "BlackboardKey", k)
            .constant(2, "F32", value.to_le_bytes().to_vec()),
    )
}

fn random_bool_node(a: &mut Ainb, seed: &str, true_prob: f32, false_prob: f32) -> Res<usize> {
    a.add_node(
        &Spec::query("QueryGenericGetRandomBool", seed)
            .constant(2, "FalseProbability", false_prob.to_le_bytes().to_vec())
            .constant(2, "TrueProbability", true_prob.to_le_bytes().to_vec())
            .out(1, "Bool"),
    )
}

fn switch_enter_only(a: &mut Ainb, seed: &str, cond: usize, when_true: usize, when_false: usize) -> Res<usize> {
    let mut spec: Spec<'_> = hook::switch(seed, cond, when_true, when_false);
    for p in spec.props.iter_mut().filter(|p| p.1 == "CalculateTiming") {
        p.2 = 1i32.to_le_bytes().to_vec();
    }
    a.add_node(&spec)
}

fn build_uniform_s32_tree(a: &mut Ainb, seed: &str, key: &str, lo: i32, hi: i32) -> Res<usize> {
    let count: i32 = hi - lo;
    if count <= 1 {
        return bb_set_s32_node(a, &format!("{seed} v{lo}"), key, lo);
    }
    let mid: i32 = lo + count / 2;
    let left: usize = build_uniform_s32_tree(a, seed, key, lo, mid)?;
    let right: usize = build_uniform_s32_tree(a, seed, key, mid, hi)?;
    let left_w: f32 = (mid - lo) as f32;
    let right_w: f32 = (hi - mid) as f32;
    let roll: usize = random_bool_node(a, &format!("{seed} r{lo}_{hi}"), left_w, right_w)?;
    switch_enter_only(a, &format!("{seed} s{lo}_{hi}"), roll, left, right)
}

fn seq_immediate(a: &mut Ainb, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut spec: Spec<'_> = Spec::composite(SEQ_TY, seed)
        .prop(0, "BusyPolicy", vec![0; 4])
        .prop(0, "NumLoop", vec![0; 4])
        .prop(0, "PlayPolicy", vec![0; 4])
        .prop(0, "ResultPolicy", vec![0; 4])
        .prop(1, "IsDelayJudge", flag(false))
        .prop(1, "IsLoop", flag(false))
        .prop(1, "IsUpdateNextInFrame", flag(true));
    for &k in kids {
        spec = spec.kid(k, "");
    }
    a.add_node(&spec)
}

fn par_result(a: &mut Ainb, seed: &str, result_policy: i32, kids: &[usize]) -> Res<usize> {
    let mut spec: Spec<'_> = Spec::composite(SIM_TY, seed)
        .prop(0, "EndPolicy", vec![0; 4])
        .prop(0, "ResultPolicy", result_policy.to_le_bytes().to_vec());
    for &k in kids {
        spec = spec.kid(k, "");
    }
    a.add_node(&spec)
}

pub(super) fn apply_handed_swings(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(def.id);
    let command: String = param_str(def, values, "command", at)?;
    let left_angle: f32 = param_f32(def, values, "left_angle", at)?;
    let right_angle: f32 = param_f32(def, values, "right_angle", at)?;
    let mirror_pct: i32 = param_s32(def, values, "mirror_spawn_chance", at)?;
    let upper_postures: i32 = param_s32(def, values, "upper_postures", at)?;
    if command.is_empty() || command.contains(':') {
        return Err(refuse("handed_swings: command must be a non-empty base ActionRoot verb".into()).into());
    }
    if !(0..=100).contains(&mirror_pct) {
        return Err(refuse("handed_swings: mirror_spawn_chance must be 0 to 100".into()).into());
    }
    if upper_postures != 0 && !(2..=5).contains(&upper_postures) {
        return Err(refuse("handed_swings: upper_postures must be 0 or 2 to 5".into()).into());
    }

    let prefer_tbl: Option<String> = base_pack
        .iter()
        .find(|e| {
            e.name.starts_with("Component/Blackboard/BlackboardParamTable/")
                && e.name.ends_with(".bgyml")
                && By::parse(&e.data).ok().is_some_and(|by| {
                    by.root
                        .get("BlackboardParamS32Array")
                        .and_then(Nd::as_arr)
                        .is_some_and(|arr| arr.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some("UpperIndex")))
                })
        })
        .map(|e| e.name.clone());
    let tbl_old: String = wire_bb_table_prefer(base_pack, n, st, prefer_tbl.as_deref(), at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("handed_swings: blackboard table missing"))?;
    if by.root.get("BlackboardParamBoolArray").is_none() {
        by.root.set("BlackboardParamBoolArray", Nd::Arr(Vec::new()));
    }
    if let Some(Nd::Arr(bools)) = by.root.get_mut("BlackboardParamBoolArray") {
        for key in ["OotrrLeftHanded", "OotrrInitDone"] {
            if !bools.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(key)) {
                bools.push(bb_bool_row(key, false));
            }
        }
    }
    if by.root.get("BlackboardParamS32Array").is_none() {
        by.root.set("BlackboardParamS32Array", Nd::Arr(Vec::new()));
    }
    if let Some(Nd::Arr(s32s)) = by.root.get_mut("BlackboardParamS32Array") {
        if !s32s.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some("OotrrSwingHand")) {
            s32s.push(bb_s32_row("OotrrSwingHand", 0));
        }
        if upper_postures >= 2 && !s32s.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some("UpperIndex")) {
            s32s.push(bb_s32_row("UpperIndex", -1));
        }
    }

    let ar_path: String = resolve_graph(base_pack, n, &Graph::ActionRoot)?;
    let ar_dst: String = st.ensure_ainb(base_pack, n, &ar_path)?;
    let mod_rel: String = {
        let (_, ar): &(String, Ainb) = st.ainbs.get(&ar_path).ok_or(E::Format("handed_swings: ActionRoot missing"))?;
        let atk_el: usize = ar.cmd_root(&command).ok_or_else(|| refuse(format!("{} has no {command} action", n.base)))?;
        let mod_name: &str = ar.el_name(atk_el);
        if !mod_name.ends_with(".module") {
            return Err(refuse(format!("handed_swings: {command} root {mod_name} is not a .module call")).into());
        }
        format!("AI/{mod_name}.ainb")
    };
    if !base_pack.iter().any(|e| e.name == mod_rel) {
        return Err(refuse(format!("handed_swings: {mod_rel} is not in {}'s pack", n.base)).into());
    }
    let mod_dst: String = st.ensure_ainb(base_pack, n, &mod_rel)?;
    {
        let (_, ma): &mut (String, Ainb) = st.ainbs.get_mut(&mod_rel).ok_or(E::Format("handed_swings: attack module missing"))?;
        let dir_el: usize = ma
            .find_els("ExecuteASSetDirectionAngleToTarget")
            .into_iter()
            .find(|&i| ma.prop_str(i, "BBKeyName") == Some("DirectionAngle"))
            .ok_or_else(|| refuse(format!("handed_swings: {mod_rel} has no ExecuteASSetDirectionAngleToTarget(DirectionAngle)")))?;
        let (parent, _): (usize, usize) = ma.parent_of(dir_el).map_err(|_| refuse(format!("handed_swings: DirectionAngle node {dir_el} has no parent")))?;
        let plug_idx: usize = ma.params[parent]
            .group(2)
            .iter()
            .position(|p| p.a as usize == dir_el)
            .ok_or_else(|| refuse(format!("handed_swings: parent {parent} lacks child plug to {dir_el}")))?;
        let seed: String = format!("hs:{}:{at}", n.enemy);
        let set_left: usize = as_bb_set_f32_node(ma, &format!("{seed} left"), "DirectionAngle", left_angle)?;
        let set_right: usize = as_bb_set_f32_node(ma, &format!("{seed} right"), "DirectionAngle", right_angle)?;
        let hand_key: Vec<u8> = ma.pool.add("OotrrSwingHand").to_le_bytes().to_vec();
        let q_hand: usize = ma.add_node(
            &Spec::query("QueryBlackboardGetS32", &format!("{seed} qhand"))
                .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
                .prop(3, "BlackboardKey", hand_key)
                .out(0, "S32"),
        )?;
        let eq_left: usize = ma.add_node(
            &Spec::query("QueryMathEqualS32", &format!("{seed} eqL"))
                .linked(0, "S32", q_hand, 0)
                .constant(0, "S32Base", 1i32.to_le_bytes().to_vec())
                .out(1, "Bool"),
        )?;
        let eq_right: usize = ma.add_node(
            &Spec::query("QueryMathEqualS32", &format!("{seed} eqR"))
                .linked(0, "S32", q_hand, 0)
                .constant(0, "S32Base", 2i32.to_le_bytes().to_vec())
                .out(1, "Bool"),
        )?;
        let def_key: Vec<u8> = ma.pool.add("OotrrLeftHanded").to_le_bytes().to_vec();
        let q_def: usize = ma.add_node(
            &Spec::query("QueryBlackboardGetBoolNoError", &format!("{seed} qdef"))
                .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
                .prop(3, "BlackboardKey", def_key)
                .out(1, "Bool"),
        )?;
        let sw_def: usize = switch_enter_only(ma, &format!("{seed} swdef"), q_def, set_left, set_right)?;
        let sw_right: usize = switch_enter_only(ma, &format!("{seed} swR"), eq_right, set_right, sw_def)?;
        let sw_hand: usize = switch_enter_only(ma, &format!("{seed} swL"), eq_left, set_left, sw_right)?;
        let label_off: u32 = ma.params[parent].group(2)[plug_idx].b;
        let extra: Vec<u8> = ma.params[parent].group(2)[plug_idx].extra.clone();
        ma.params[parent].remove_plug(2, plug_idx)?;
        ma.params[parent].add_plug(2, plug_idx, Plug { a: sw_hand as u32, b: label_off, extra })?;
    }
    st.repoint_ainb(base_pack, n, &mod_rel, &mod_dst, &mut BS::new())?;
    st.repoint_ainb(base_pack, n, &ar_path, &ar_dst, &mut BS::new())?;

    let (_, ar): &mut (String, Ainb) = st.ainbs.get_mut(&ar_path).ok_or(E::Format("handed_swings: ActionRoot missing"))?;
    let orig_atk: usize = ar.cmd_root(&command).ok_or_else(|| refuse(format!("{} has no {command} action", n.base)))?;
    let seed: String = format!("hs_ar:{}:{at}", n.enemy);

    let set_l: usize = bb_set_s32_node(ar, &format!("{seed} setL"), "OotrrSwingHand", 1)?;
    let left_seq: usize = seq_immediate(ar, &format!("{seed} seqL"), &[set_l, orig_atk])?;
    crate::ainb::graft::add_command(ar, &format!("{command}:Left"), left_seq, &format!("{seed} cmdL"))?;

    let set_r: usize = bb_set_s32_node(ar, &format!("{seed} setR"), "OotrrSwingHand", 2)?;
    let right_seq: usize = seq_immediate(ar, &format!("{seed} seqR"), &[set_r, orig_atk])?;
    crate::ainb::graft::add_command(ar, &format!("{command}:Right"), right_seq, &format!("{seed} cmdR"))?;

    let set_d: usize = bb_set_s32_node(ar, &format!("{seed} setD"), "OotrrSwingHand", 0)?;
    let def_seq: usize = seq_immediate(ar, &format!("{seed} seqD"), &[set_d, orig_atk])?;
    crate::ainb::graft::set_command(ar, &command, def_seq)?;

    if mirror_pct > 0 || upper_postures >= 2 {
        for hook_cmd in ["Appear", "Wait"] {
            let Some(orig_cmd) = ar.cmd_root(hook_cmd) else {
                continue;
            };
            let hseed: String = format!("{seed} init {hook_cmd}");
            let mut inits: Vec<usize> = vec![bb_set_bool_node(ar, &format!("{hseed} mark"), "OotrrInitDone", true)?];
            if mirror_pct > 0 {
                let lh_t: usize = bb_set_bool_node(ar, &format!("{hseed} lhT"), "OotrrLeftHanded", true)?;
                let lh_f: usize = bb_set_bool_node(ar, &format!("{hseed} lhF"), "OotrrLeftHanded", false)?;
                let roll: usize = random_bool_node(ar, &format!("{hseed} lhR"), mirror_pct as f32, (100 - mirror_pct) as f32)?;
                inits.push(switch_enter_only(ar, &format!("{hseed} lhS"), roll, lh_t, lh_f)?);
            }
            if upper_postures >= 2 {
                inits.push(build_uniform_s32_tree(ar, &format!("{hseed} up"), "UpperIndex", 0, upper_postures)?);
            }
            let init_par: usize = par_result(ar, &format!("{hseed} par"), 0, &inits)?;
            let done_idle: usize = ar.add_node(&Spec::node("ExecuteGenericDummyAction", &format!("{hseed} done")))?;
            let done_key: Vec<u8> = ar.pool.add("OotrrInitDone").to_le_bytes().to_vec();
            let q_done: usize = ar.add_node(
                &Spec::query("QueryBlackboardGetBoolNoError", &format!("{hseed} qdone"))
                    .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
                    .prop(3, "BlackboardKey", done_key)
                    .out(1, "Bool"),
            )?;
            let gate: usize = switch_enter_only(ar, &format!("{hseed} gate"), q_done, done_idle, init_par)?;
            let wrapped: usize = par_result(ar, &format!("{hseed} wrap"), 1, &[orig_cmd, gate])?;
            crate::ainb::graft::set_command(ar, hook_cmd, wrapped)?;
        }
    }
    Ok(())
}

pub(super) fn apply_attack_permission_limit(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(def.id);
    let limit: i32 = param_s32(def, values, "limit", at)?;
    if !(1..=10).contains(&limit) {
        return Err(refuse("attack_permission_limit: limit must be 1 to 10".into()).into());
    }
    let asc_paths: Vec<String> = base_pack
        .iter()
        .filter(|e| {
            e.name.starts_with("Game/BSA/ActionSeqContainer/")
                && e.name.contains("LandBattle")
                && e.name.ends_with(".bgyml")
        })
        .map(|e| e.name.clone())
        .collect();
    if asc_paths.is_empty() {
        return Err(refuse(format!("{} has no LandBattle ActionSeqContainer", n.base)).into());
    }
    let mut updated: usize = 0;
    for asc in asc_paths {
        let asc_new: String = if n.asc.as_deref() == Some(asc.as_str()) {
            n.asc_new.clone().unwrap_or_else(|| n.new(&asc))
        } else {
            n.new(&asc)
        };
        let asc_np: String = st.ensure_byml(base_pack, &asc, asc_new)?;
        if let Some((_, by)) = st.bymls.get_mut(&asc)
            && let Some(Nd::Arr(seqs)) = by.root.get_mut("ActionSeqs")
        {
            for seq in seqs.iter_mut() {
                if seq.get("$type").and_then(Nd::as_str) == Some("game__bsa__ActionSeq_RangeKeepMove") {
                    seq.set("AttackPermissionLimit", Nd::I32(limit));
                    updated += 1;
                }
            }
        }
        if let Some(sched) = st.ensure_sched(base_pack, n)?
            && let Some((_, sby)) = st.bymls.get_mut(&sched)
            && let Some(Nd::Arr(verbs)) = sby.root.get_mut("BrainVerbs")
        {
            let old_work: String = pk::work(&asc);
            let new_work: String = pk::work(&asc_np);
            for v in verbs.iter_mut() {
                if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(old_work.as_str()) {
                    v.set("ActionSeqContainer", Nd::Str(new_work.clone()));
                }
            }
        }
    }
    if updated == 0 {
        return Err(refuse(format!("{} LandBattle ActionSeqContainer has no RangeKeepMove entry", n.base)).into());
    }
    Ok(())
}

pub(crate) fn can_apply_friendly_fire(base_pack: &[Entry], base: &str) -> bool {
    let actor_path: String = pk::actor_file(base);
    let Some(phys_old) = refd_opt(base_pack, &actor_path, "Components/PhysicsRef") else {
        return false;
    };
    let Some(cs_old) = refd_opt(base_pack, &phys_old, "ControllerSetPath") else {
        return false;
    };
    let Some(cs_e) = base_pack.iter().find(|e| e.name == cs_old) else {
        return false;
    };
    let Ok(csy) = By::parse(&cs_e.data) else {
        return false;
    };
    let Some(gpt_old) = refd_opt(base_pack, &actor_path, "Components/GameParameterTableRef") else {
        return false;
    };
    if refd_opt(base_pack, &gpt_old, "Components/gamebalance_AttackParam").is_none() {
        return false;
    }
    let has_rb: bool = csy
        .root
        .get("RigidBodySensorNamePathAry")
        .and_then(Nd::as_arr)
        .is_some_and(|arr| {
            arr.iter().any(|item| {
                item.get("FilePath")
                    .and_then(Nd::as_str)
                    .and_then(resolve_ref)
                    .and_then(|p| base_pack.iter().find(|e| e.name == p))
                    .and_then(|e| By::parse(&e.data).ok())
                    .is_some_and(|y| matches!(y.root.get("LayerSensor").and_then(Nd::as_str), Some("EnemyAttack" | "AttackEnemy")))
            })
        });
    let has_cc: bool = csy
        .root
        .get("CColSensorNamePathAry")
        .and_then(Nd::as_arr)
        .is_some_and(|arr| {
            arr.iter().any(|item| {
                item.get("FilePath")
                    .and_then(Nd::as_str)
                    .and_then(resolve_ref)
                    .and_then(|p| base_pack.iter().find(|e| e.name == p))
                    .and_then(|e| By::parse(&e.data).ok())
                    .is_some_and(|y| y.root.get("LayerHitMask").and_then(Nd::as_str) == Some("EnemyAttackReceipt"))
            })
        });
    has_rb && has_cc
}

pub(super) fn apply_skullwalltula_floor_mode(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    if n.in_place || n.enemy == n.base {
        return Err(Refusal::new(Kind::BadValue, "skullwalltula_floor_mode cannot run in-place on a vanilla enemy").at_change(at).at_card(def.id).into());
    }
    let crawl_speed: f32 = param_f32(def, values, "crawl_speed", at)?;
    let attack_range: f32 = param_f32(def, values, "attack_range", at)?;
    let attack_cooldown: f32 = param_f32(def, values, "attack_cooldown_frames", at)?;
    let ground_physics: bool = param_bool(def, values, "ground_physics", at)?;
    if crawl_speed <= 0.0 || attack_range <= 0.0 || attack_cooldown < 1.0 {
        return Err(Refusal::new(Kind::BadValue, "skullwalltula_floor_mode: speed, range, and cooldown must be positive").at_change(at).at_card(def.id).into());
    }

    if ground_physics {
        let (brain_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "BrainAinPath", at, def.id)?;
        if let Some((_, br)) = st.ainbs.get_mut(&brain_key) {
            let free_els: Vec<usize> = br.find_els(SW_MOVE_FREE);
            let free_el: usize = *free_els.first().ok_or_else(|| E::Msg(format!("{}: {brain_key} lacks {SW_MOVE_FREE}", def.id)))?;
            let (sim_el, pos): (usize, usize) = (0..br.els.len())
                .filter(|&i| br.el_type(i) == SIM_TY)
                .find_map(|i| br.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == free_el)).map(|pos| (i, pos)))
                .ok_or_else(|| E::Msg(format!("{}: {SW_MOVE_FREE} not under Simultaneous in {brain_key}", def.id)))?;
            br.params[sim_el].remove_plug(2, pos)?;
        }

        let actor: String = pk::actor_file(&n.base);
        let phys_old: String = refd_opt(base_pack, &actor, &format!("Components/{SW_PHYSICS_REF}"))
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no {SW_PHYSICS_REF}", n.base)).at_change(at).at_card(def.id))?;
        let ctrl_old: String = refd_opt(base_pack, &phys_old, "ControllerSetPath")
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} PhysicsParam has no ControllerSetPath", n.base)).at_change(at).at_card(def.id))?;
        let ctrl_by: By = By::parse(&find_entry(base_pack, &ctrl_old)?.data)?;
        let Nd::Arr(mrbs) = ctrl_by
            .root
            .get("MatterRigidBodyNamePathAry")
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{ctrl_old} lacks MatterRigidBodyNamePathAry")).at_change(at).at_card(def.id))?
        else {
            return Err(E::Format("skullwalltula_floor_mode: MatterRigidBodyNamePathAry is not an array").into());
        };
        let mrb_ref: &str = mrbs
            .first()
            .and_then(|m| m.get("FilePath"))
            .and_then(Nd::as_str)
            .ok_or(E::Format("skullwalltula_floor_mode: MatterRigidBodyNamePathAry[0] lacks FilePath"))?;
        let mrb_old: String = resolve_ref(mrb_ref).ok_or_else(|| E::Msg(format!("skullwalltula_floor_mode: bad FilePath {mrb_ref}")))?;
        let mrb_new: String = st.ensure_byml(base_pack, &mrb_old, n.new(&mrb_old))?;
        if let Some((_, mby)) = st.bymls.get_mut(&mrb_old) {
            mby.root.set("SubLayerEntity", Nd::Str("Enemy".to_string()));
            mby.root.set("ContactMassScalePushedCharacter", Nd::F32(1.0));
        }
        let ctrl_new: String = st.ensure_byml(base_pack, &ctrl_old, n.new(&ctrl_old))?;
        if let Some((_, cby)) = st.bymls.get_mut(&ctrl_old) {
            let hits: usize = replace_exact_str(&mut cby.root, &pk::work(&mrb_old), &pk::work(&mrb_new));
            if hits == 0 {
                return Err(E::Msg(format!("skullwalltula_floor_mode: {ctrl_old} does not reference {mrb_old}")).into());
            }
        }
        let phys_new: String = st.ensure_byml(base_pack, &phys_old, n.new(&phys_old))?;
        if let Some((_, pby)) = st.bymls.get_mut(&phys_old) {
            pby.root.set("ControllerSetPath", Nd::Str(pk::work(&ctrl_new)));
        }
        st.set_actor_ref(SW_PHYSICS_REF, &phys_new);
    }

    let back_new: String = st.ensure_ainb(base_pack, n, SW_BACK_HOME_AINB)?;
    let (back_path, back_a): (String, Ainb) = st
        .ainbs
        .remove(SW_BACK_HOME_AINB)
        .ok_or_else(|| E::Msg(format!("{}: missing staged {SW_BACK_HOME_AINB}", def.id)))?;
    let back_raw: Ainb = back_a.clone();
    let readers: Vec<(usize, String)> = sw_home_readers(&back_a)?;
    let mut bg: kit::Graph = kit::Graph::from_ainb(back_a);
    let player_el: usize = bg.player_pos("sw crawl player")?;
    let mut patched_back: Ainb = bg.into_ainb();
    for (el, name) in &readers {
        patched_back.feed(*el, VEC3F, name, player_el, "Position")?;
    }
    sw_set_dist_stop(&mut patched_back, attack_range)?;
    for i in patched_back.find_els(SW_APPROACH_SPEED) {
        patched_back.force_f32(i, "DesiredSpeed", crawl_speed)?;
    }
    for i in patched_back.find_els(SW_DIV_F32) {
        patched_back.force_f32(i, "InputB", crawl_speed)?;
    }
    st.ainbs.insert(SW_BACK_HOME_AINB.to_string(), (back_path, patched_back));
    st.repoint_ainb(base_pack, n, SW_BACK_HOME_AINB, &back_new, &mut BS::new())?;

    let scuttle_new: String = st.ensure_ainb(base_pack, n, SW_ALERT_AINB)?;
    let scuttle_readers: Vec<(usize, String)> = sw_home_readers(&back_raw)?;
    let pos_el: usize = *back_raw
        .find_els(SW_ACTOR_POS)
        .first()
        .ok_or_else(|| E::Msg(format!("{}: {SW_BACK_HOME_AINB} lacks {SW_ACTOR_POS}", def.id)))?;
    let mut sg: kit::Graph = kit::Graph::from_ainb(back_raw);
    let s_player: usize = sg.player_pos("sw scuttle player")?;
    let mut scuttle_a: Ainb = sg.into_ainb();
    let diff_el: usize = scuttle_a.add_node(
        &Spec::query("QueryMathSubVector3f", "sw scuttle diff")
            .linked(VEC3F, "InputA", pos_el, 0)
            .linked(VEC3F, "InputB", s_player, 0)
            .out(VEC3F, "Result"),
    )?;
    let scaled_el: usize = scuttle_a.add_node(
        &Spec::query("QueryMathMulF32AndVector3f", "sw scuttle scale")
            .constant(F32_IN, "F32", 5.0f32.to_le_bytes().to_vec())
            .linked(VEC3F, "Vector", diff_el, 0)
            .out(VEC3F, "Vector"),
    )?;
    let away_el: usize = scuttle_a.add_node(
        &Spec::query("QueryMathAddVector3f", "sw scuttle away")
            .linked(VEC3F, "InputA", pos_el, 0)
            .linked(VEC3F, "InputB", scaled_el, 0)
            .out(VEC3F, "Result"),
    )?;
    for (el, name) in &scuttle_readers {
        scuttle_a.feed(*el, VEC3F, name, away_el, "Result")?;
    }
    sw_set_dist_stop(&mut scuttle_a, 0.0)?;
    for i in scuttle_a.find_els(SW_APPROACH_SPEED) {
        scuttle_a.force_f32(i, "DesiredSpeed", crawl_speed)?;
    }
    for i in scuttle_a.find_els(SW_DIV_F32) {
        scuttle_a.force_f32(i, "InputB", crawl_speed)?;
    }
    st.ainbs.insert(SW_ALERT_AINB.to_string(), (scuttle_new.clone(), scuttle_a));
    st.repoint_ainb(base_pack, n, SW_ALERT_AINB, &scuttle_new, &mut BS::new())?;

    let land_new: String = st.ensure_ainb(base_pack, n, SW_LAND_AINB)?;
    let (land_path, land_a): (String, Ainb) = st
        .ainbs
        .remove(SW_LAND_AINB)
        .ok_or_else(|| E::Msg(format!("{}: missing staged {SW_LAND_AINB}", def.id)))?;
    let scuttle_el: usize = land_a
        .find_els(SET_VERB)
        .into_iter()
        .find(|&i| land_a.in_s32(i, "ActionVerb") == Some(65))
        .ok_or_else(|| E::Msg(format!("{}: {SW_LAND_AINB} lacks ActionVerb 65", def.id)))?;
    let atk_el: usize = land_a
        .find_els(SET_VERB)
        .into_iter()
        .find(|&i| land_a.in_s32(i, "ActionVerb") == Some(112))
        .ok_or_else(|| E::Msg(format!("{}: {SW_LAND_AINB} lacks ActionVerb 112", def.id)))?;
    let root_el: usize = *land_a
        .find_els(SW_FORCE_RESULT)
        .first()
        .ok_or_else(|| E::Msg(format!("{}: {SW_LAND_AINB} lacks {SW_FORCE_RESULT}", def.id)))?;

    let mut g: kit::Graph = kit::Graph::from_ainb(land_a);
    let crawl_el: usize = g.set_action_verb("sw floor crawl", 11, 0)?;
    let cd_done: usize = g.set_success("sw floor cd done")?;
    let cd_scuttle: usize = g.frame_counter("sw floor scuttle", attack_cooldown, false, scuttle_el, cd_done)?;
    let atk_seq: usize = g.sequential("sw floor atk", false, &[atk_el, cd_scuttle])?;
    let range_sel: usize = g.when_within("sw floor range", attack_range, atk_seq, crawl_el)?;
    let loop_seq: usize = g.sequential("sw floor loop", true, &[range_sel])?;
    let mut patched: Ainb = g.into_ainb();
    let count: usize = patched.params[root_el].pl[2][0] as usize;
    let base: usize = patched.params[root_el].pl[2][1] as usize;
    if count == 0 {
        return Err(E::Msg(format!("{}: {SW_FORCE_RESULT} lacks Execute child", def.id)).into());
    }
    patched.params[root_el].plugs[base].a = loop_seq as u32;
    st.ainbs.insert(SW_LAND_AINB.to_string(), (land_path, patched));
    st.repoint_ainb(base_pack, n, SW_LAND_AINB, &land_new, &mut BS::new())?;

    let rth_new: String = st.ensure_ainb(base_pack, n, SW_RETURN_HOME_AINB)?;
    if let Some((_, rth_a)) = st.ainbs.get_mut(SW_RETURN_HOME_AINB) {
        let mut patched_rth: bool = false;
        for i in rth_a.find_els(SET_VERB) {
            if rth_a.in_s32(i, "ActionVerb") == Some(11) {
                rth_a.force_s32(i, "ActionVerb", 40)?;
                patched_rth = true;
            }
        }
        if !patched_rth {
            return Err(E::Msg(format!("{}: {SW_RETURN_HOME_AINB} lacks ActionVerb 11", def.id)).into());
        }
    }
    st.repoint_ainb(base_pack, n, SW_RETURN_HOME_AINB, &rth_new, &mut BS::new())?;

    let atk_new: String = st.ensure_ainb(base_pack, n, SW_ATTACK_AINB)?;
    let (atk_path, atk_raw): (String, Ainb) = st
        .ainbs
        .remove(SW_ATTACK_AINB)
        .ok_or_else(|| E::Msg(format!("{}: missing staged {SW_ATTACK_AINB}", def.id)))?;
    let dash_st_el: usize = atk_raw
        .find_els(SW_EXEC_AS)
        .into_iter()
        .find(|&i| atk_raw.prop_str(i, "ASCommand") == Some("Dash_St"))
        .ok_or_else(|| E::Msg(format!("{}: {SW_ATTACK_AINB} lacks Dash_St", def.id)))?;
    let (face_sim, dash_pos): (usize, usize) = (0..atk_raw.els.len())
        .filter(|&i| atk_raw.el_type(i) == SIM_TY)
        .find_map(|i| atk_raw.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == dash_st_el)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("{}: Dash_St not under Simultaneous in {SW_ATTACK_AINB}", def.id)))?;
    let (seq_el, face_pos): (usize, usize) = (0..atk_raw.els.len())
        .filter(|&i| atk_raw.el_type(i) == SEQ_TY)
        .find_map(|i| atk_raw.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == face_sim)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("{}: face Simultaneous not under Sequential in {SW_ATTACK_AINB}", def.id)))?;
    let mut ag: kit::Graph = kit::Graph::from_ainb(atk_raw);
    let turn_as: usize = ag.oneshot_as("sw attack face turn", "Turn_R")?;
    let mut atk_a: Ainb = ag.into_ainb();
    let dash_plug: Plug = atk_a.params[face_sim].remove_plug(2, dash_pos)?;
    let empty_name: u32 = atk_a.pool.add("");
    let turn_plug: Plug = Plug { a: turn_as as u32, b: empty_name, extra: Vec::new() };
    atk_a.params[seq_el].add_plug(2, face_pos, turn_plug)?;
    atk_a.params[seq_el].add_plug(2, face_pos + 2, dash_plug)?;
    for i in atk_a.find_els(SW_ROTATE_Q) {
        atk_a.force_f32(i, "RotateAngularSpeed", 5.0)?;
    }
    st.ainbs.insert(SW_ATTACK_AINB.to_string(), (atk_path, atk_a));
    st.repoint_ainb(base_pack, n, SW_ATTACK_AINB, &atk_new, &mut BS::new())?;
    Ok(())
}

pub(super) fn apply_can_hurt_other_enemies(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let enabled: bool = param_bool(def, values, "enabled", at)?;
    let protect_self: bool = param_bool(def, values, "protect_self", at)?;
    if !enabled {
        return Ok(());
    }
    let actor_path: String = pk::actor_file(&n.base);
    let phys_old: String = refd_opt(base_pack, &actor_path, "Components/PhysicsRef")
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("can_hurt_other_enemies: {} has no PhysicsRef", n.base)).at_change(at).at_card(def.id))?;
    let cs_old: String = refd_opt(base_pack, &phys_old, "ControllerSetPath")
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("can_hurt_other_enemies: {} has no ControllerSetPath", n.base)).at_change(at).at_card(def.id))?;
    let cs_new: String = if n.enemy == n.base {
        n.new(&cs_old)
    } else {
        format!("Phive/ControllerSetParam/{}.phive__ControllerSetParam.bgyml", n.enemy)
    };
    if st.own_raws.contains_key(&cs_new) {
        return Err(Refusal::new(Kind::DataFile, "can_hurt_other_enemies: ControllerSetParam was already replaced by another card".to_string())
            .at_change(at)
            .at_card(def.id)
            .into());
    }
    let phys_new: String = if n.enemy == n.base {
        n.new(&phys_old)
    } else {
        format!("Component/Physics/{}.engine__component__PhysicsParam.bgyml", n.enemy)
    };
    let phys_np: String = st.ensure_byml(base_pack, &phys_old, phys_new)?;
    st.set_actor_ref("PhysicsRef", &phys_np);
    let cs_np: String = st.ensure_byml(base_pack, &cs_old, cs_new)?;
    if let Some((_, py)) = st.bymls.get_mut(&phys_old) {
        py.root.set("ControllerSetPath", Nd::Str(pk::work(&cs_np)));
    }
    let mut rb_rewires: Vec<(usize, String, String, Vec<u8>, usize)> = Vec::new();
    let mut cc_rewires: Vec<(usize, String, String, Vec<u8>, usize)> = Vec::new();
    if let Some((_, csy)) = st.bymls.get(&cs_old) {
        if let Some(arr) = csy.root.get("RigidBodySensorNamePathAry").and_then(Nd::as_arr) {
            for (idx, item) in arr.iter().enumerate() {
                let Some(fp) = item.get("FilePath").and_then(Nd::as_str) else {
                    continue;
                };
                let Some(rb_old) = resolve_ref(fp) else {
                    continue;
                };
                let Some(rb_e) = base_pack.iter().find(|e| e.name == rb_old) else {
                    continue;
                };
                let mut rby: By = By::parse(&rb_e.data)?;
                let layer: Option<&str> = rby.root.get("LayerSensor").and_then(Nd::as_str);
                if matches!(layer, Some("EnemyAttack" | "AttackEnemy")) {
                    rby.root.set("LayerSensor", Nd::Str("AttackAll".to_string()));
                    let rb_new: String = format!("Phive/RigidBodySensorParam/{}_AtkAll_{idx}.phive__RigidBodySensorParam.bgyml", n.enemy);
                    let rb_data: Vec<u8> = rby.write()?;
                    rb_rewires.push((idx, rb_old, rb_new, rb_data, rb_e.data.len()));
                }
            }
        }
        if let Some(arr) = csy.root.get("CColSensorNamePathAry").and_then(Nd::as_arr) {
            for (idx, item) in arr.iter().enumerate() {
                let Some(fp) = item.get("FilePath").and_then(Nd::as_str) else {
                    continue;
                };
                let Some(cc_old) = resolve_ref(fp) else {
                    continue;
                };
                let Some(cc_e) = base_pack.iter().find(|e| e.name == cc_old) else {
                    continue;
                };
                let mut ccy: By = By::parse(&cc_e.data)?;
                let mask: Option<&str> = ccy.root.get("LayerHitMask").and_then(Nd::as_str);
                if mask == Some("EnemyAttackReceipt") {
                    ccy.root.set("LayerHitMask", Nd::Str("AttackAllReceipt".to_string()));
                    let cc_new: String = format!("Phive/ContactCollectionSensorParam/{}_AttackAllReceipt_{idx}.phive__ContactCollectionSensorParam.bgyml", n.enemy);
                    let cc_data: Vec<u8> = ccy.write()?;
                    cc_rewires.push((idx, cc_old, cc_new, cc_data, cc_e.data.len()));
                }
            }
        }
    }
    if rb_rewires.is_empty() || cc_rewires.is_empty() {
        return Err(Refusal::new(
            Kind::DataFile,
            format!("can_hurt_other_enemies: {} has no rewireable EnemyAttack/EnemyAttackReceipt sensors in its pack", n.base),
        )
        .at_change(at)
        .at_card(def.id)
        .into());
    }
    for (idx, rb_old, rb_new, rb_data, peer_len) in rb_rewires {
        st.add_peer(rb_old, peer_len);
        st.add_own_raw(rb_new.clone(), rb_data);
        if let Some((_, csy)) = st.bymls.get_mut(&cs_old)
            && let Some(arr) = csy.root.get_mut("RigidBodySensorNamePathAry").and_then(Nd::as_arr_mut)
            && let Some(item) = arr.get_mut(idx)
        {
            item.set("FilePath", Nd::Str(pk::work(&rb_new)));
        }
    }
    for (idx, cc_old, cc_new, cc_data, peer_len) in cc_rewires {
        st.add_peer(cc_old, peer_len);
        st.add_own_raw(cc_new.clone(), cc_data);
        if let Some((_, csy)) = st.bymls.get_mut(&cs_old)
            && let Some(arr) = csy.root.get_mut("CColSensorNamePathAry").and_then(Nd::as_arr_mut)
            && let Some(item) = arr.get_mut(idx)
        {
            item.set("FilePath", Nd::Str(pk::work(&cc_new)));
        }
    }

    let fallback_id: String = format!("OotrrFriendlyFire_{}", n.enemy);
    let ap_old: String = st.resolve_and_wire_data(base_pack, n, ATTACK_PARAM, at)?;
    let (_, ap_by): &mut (String, By) = st.bymls.get_mut(&ap_old).ok_or(E::Format("can_hurt_other_enemies: AttackParam missing"))?;
    let mut atk_ids: Vec<(String, u32)> = Vec::new();
    if let Some(arr) = ap_by.root.get_mut("AttackParams").and_then(Nd::as_arr_mut) {
        for item in arr.iter_mut() {
            item.set("ForceOverwriteAffiliation", Nd::U32(NEUTRAL_AFFILIATION));
            if protect_self {
                let pair: (String, u32) = ensure_attack_id(item, &fallback_id);
                if !atk_ids.iter().any(|(_, h)| *h == pair.1) {
                    atk_ids.push(pair);
                }
            }
        }
    }
    if protect_self {
        append_damage_blacklist(base_pack, rf, n, st, &atk_ids)?;
    }
    Ok(())
}

pub(super) fn apply_attack_element(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let element: String = param_str(def, values, "element", at)?;
    let replace_existing: bool = param_bool(def, values, "replace_existing", at)?;
    let desired: Vec<u32> = match element.as_str() {
        "none" => Vec::new(),
        "fire" => vec![ELEM_FIRE],
        "ice" => vec![ELEM_ICE],
        "fire_and_ice" => vec![ELEM_FIRE, ELEM_ICE],
        other => {
            return Err(Refusal::new(Kind::BadValue, format!("attack_element: unsupported element '{other}' (expected none, fire, ice, or fire_and_ice)"))
                .at_change(at)
                .at_card(def.id)
                .into());
        }
    };
    if desired.is_empty() && !replace_existing {
        return Ok(());
    }
    let ap_old: String = st.resolve_and_wire_data(base_pack, n, ATTACK_PARAM, at)?;
    let (_, ap_by): &mut (String, By) = st.bymls.get_mut(&ap_old).ok_or(E::Format("attack_element: AttackParam missing"))?;
    let Some(arr) = ap_by.root.get_mut("AttackParams").and_then(Nd::as_arr_mut) else {
        return Err(E::Format("attack_element: AttackParam has no AttackParams").into());
    };
    for item in arr.iter_mut() {
        if replace_existing {
            item.set("DamageElements", Nd::Arr(desired.iter().map(|&h| Nd::U32(h)).collect()));
        } else if let Some(elems) = item.get_mut("DamageElements").and_then(Nd::as_arr_mut) {
            for &h in &desired {
                let already: bool = elems.iter().any(|n| matches!(n, Nd::U32(v) if *v == h));
                if !already {
                    elems.push(Nd::U32(h));
                }
            }
        } else {
            item.set("DamageElements", Nd::Arr(desired.iter().map(|&h| Nd::U32(h)).collect()));
        }
    }
    Ok(())
}

fn vec3_bytes(x: f32, y: f32, z: f32) -> Vec<u8> {
    let mut b: Vec<u8> = Vec::with_capacity(12);
    b.extend_from_slice(&x.to_le_bytes());
    b.extend_from_slice(&y.to_le_bytes());
    b.extend_from_slice(&z.to_le_bytes());
    b
}

pub(super) fn apply_shield_bash(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(def.id);
    let trigger: String = param_str(def, values, "trigger", at)?;
    let variation: String = param_str(def, values, "variation", at)?;
    let chance: i32 = param_s32(def, values, "chance", at)?;
    let as_command: String = param_str(def, values, "as_command", at)?;
    let windup: i32 = param_s32(def, values, "windup", at)?;
    let active: i32 = param_s32(def, values, "active", at)?;
    let recovery: i32 = param_s32(def, values, "recovery", at)?;
    let recover_as: String = param_str(def, values, "recover_as", at)?;
    let radius: f32 = param_f32(def, values, "radius", at)?;
    let reach: f32 = param_f32(def, values, "reach", at)?;
    let lifetime: f32 = param_f32(def, values, "lifetime", at)?;
    let speed: f32 = param_f32(def, values, "speed", at)?;
    let damage: i32 = param_s32(def, values, "damage", at)?;
    let impulse: f32 = param_f32(def, values, "impulse", at)?;

    if !(0..=100).contains(&chance) {
        return Err(refuse("chance must be 0..=100".into()).into());
    }
    if windup < 1 || active < 1 || recovery < 0 {
        return Err(refuse("windup and active must be >= 1, recovery >= 0".into()).into());
    }
    if !radius.is_finite() || radius <= 0.0 || !reach.is_finite() || reach <= 0.0 || !lifetime.is_finite() || lifetime <= 0.0 || !speed.is_finite() || speed < 0.0 || !impulse.is_finite() || impulse < 0.0 {
        return Err(refuse("radius, reach, lifetime must be positive and speed, impulse non-negative".into()).into());
    }
    let base_verb: &str = trigger.split_once(':').map(|(v, _)| v).unwrap_or(trigger.as_str());
    let full_cmd: String = format!("{base_verb}:{variation}");
    if variation.is_empty() || variation.contains(':') || !crate::ainb::graft::valid_command_name(&full_cmd) {
        return Err(refuse(format!("Invalid shield_bash variation name {full_cmd:?}")).into());
    }
    if st.actor_refs.contains_key("ShooterRef") || refd_opt(base_pack, &pk::actor_file(&n.base), "Components/ShooterRef").is_some() {
        return Err(refuse("the enemy already has a shooter".into()).into());
    }

    let sw_actor: String = format!("{}_ShieldBash", n.enemy);
    let base_es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(SHOCKWAVE_ACTOR))?)?;
    let mut new_es: Vec<Entry> = base_es.clone();
    let mut sw_refs: Vec<(&str, String)> = Vec::new();

    let hi: f32 = 1.5;
    let lo: f32 = 0.2;
    let shape_e: &Entry = find_entry(&base_es, SHOCKWAVE_ATK_SHAPE)?;
    let mut sy: By = By::parse(&shape_e.data)?;
    let center_y: f32 = (hi + lo) * 0.5;
    let h: f32 = hi - lo;
    let vol: f32 = std::f32::consts::PI * radius * radius * (h + (4.0 / 3.0) * radius);
    let auto_calc: Nd = Nd::Map(vec![
        ("Axis".to_string(), vec3_node(0.0, 0.0, 0.0)),
        ("Center".to_string(), vec3_node(0.0, center_y, 0.0)),
        ("Max".to_string(), vec3_node(radius, hi + radius, radius)),
        ("Min".to_string(), vec3_node(-radius, lo - radius, -radius)),
        ("Tensor".to_string(), vec3_node(0.4, 0.4, 0.4)),
        ("Volume".to_string(), Nd::F32(vol)),
    ]);
    let capsule: Nd = Nd::Map(vec![
        ("CenterA".to_string(), vec3_node(0.0, hi, 0.0)),
        ("CenterB".to_string(), vec3_node(0.0, lo, 0.0)),
        ("MaterialPresets".to_string(), Nd::Arr(vec![Nd::Str("Material_Character".to_string())])),
        ("Radius".to_string(), Nd::F32(radius)),
    ]);
    sy.root = Nd::Map(vec![("AutoCalc".to_string(), auto_calc), ("Capsule".to_string(), Nd::Arr(vec![capsule]))]);
    let shape_new: String = format!("Phive/ShapeParam/{sw_actor}_Atk.phive__ShapeParam.bgyml");
    new_es.push(Entry { name: shape_new.clone(), data: sy.write()? });

    let cs_e: &Entry = find_entry(&base_es, SHOCKWAVE_CTRL_SET)?;
    let mut csy: By = By::parse(&cs_e.data)?;
    if let Some(arr) = csy.root.get_mut("ShapeNamePathAry").and_then(Nd::as_arr_mut) {
        for item in arr.iter_mut() {
            if item.get("FilePath").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_MoblinClub_ShockWave_Atk")) {
                item.set("FilePath", Nd::Str(pk::work(&shape_new)));
            }
        }
    }
    let cs_new: String = format!("Phive/ControllerSetParam/{sw_actor}.phive__ControllerSetParam.bgyml");
    new_es.push(Entry { name: cs_new.clone(), data: csy.write()? });

    let phys_e: &Entry = find_entry(&base_es, SHOCKWAVE_PHYS)?;
    let mut physy: By = By::parse(&phys_e.data)?;
    physy.root.set("ControllerSetPath", Nd::Str(pk::work(&cs_new)));
    let phys_new: String = format!("Component/Physics/{sw_actor}.engine__component__PhysicsParam.bgyml");
    new_es.push(Entry { name: phys_new.clone(), data: physy.write()? });
    sw_refs.push(("PhysicsRef", format!("?{phys_new}")));

    let sh_e: &Entry = find_entry(&base_es, SHOCKWAVE_SENSOR_HIT)?;
    let mut shy: By = By::parse(&sh_e.data)?;
    shy.root.set("IsIgnoreOcclusionCheckAtHit", Nd::Bool(true));
    shy.root.set("IsForceUseDynamicObjOccluCheck", Nd::Bool(false));
    shy.root.set("AttackIdSyncMethod", Nd::U32(NO_SYNC_METHOD));
    let sh_new: String = format!("Component/SensorHitParam/{sw_actor}.game__component__SensorHitParam.bgyml");
    new_es.push(Entry { name: sh_new.clone(), data: shy.write()? });
    sw_refs.push(("SensorHitRef", format!("?{sh_new}")));

    let sp_e: &Entry = find_entry(&base_es, SHOCKWAVE_SHOOTABLE)?;
    let mut spy: By = By::parse(&sp_e.data)?;
    spy.root.set("StraightShootStateTimeOutTime", Nd::F32(lifetime * 60.0));
    spy.root.set("StraightSleepRange", Nd::F32(reach));
    let sp_new: String = format!("Component/ShootableParam/{sw_actor}.game__component__ShootableParam.bgyml");
    new_es.push(Entry { name: sp_new.clone(), data: spy.write()? });
    sw_refs.push(("ShootableRef", format!("?{sp_new}")));

    let ap_e: &Entry = find_entry(&base_es, SHOCKWAVE_ATK_PARAM)?;
    let mut ay: By = By::parse(&ap_e.data)?;
    ay.root.set("BaseAttackPower", Nd::I32(damage));
    let mut atk_ids: Vec<(String, u32)> = Vec::new();
    if let Some(arr) = ay.root.get_mut("AttackParams").and_then(Nd::as_arr_mut) {
        for item in arr.iter_mut() {
            let pair: (String, u32) = ensure_attack_id(item, SHIELD_BASH_ATK_ID);
            if !atk_ids.iter().any(|(_, h)| *h == pair.1) {
                atk_ids.push(pair);
            }
            item.set("Impulse", Nd::F32(impulse));
        }
    }
    let ap_new: String = format!("GameBalance/AttackParam/{sw_actor}.game__gamebalance__AttackParam.bgyml");
    new_es.push(Entry { name: ap_new.clone(), data: ay.write()? });

    let gpt_e: &Entry = find_entry(&base_es, SHOCKWAVE_GPT)?;
    let mut gpty: By = By::parse(&gpt_e.data)?;
    if let Some(comps) = gpty.root.get_mut("Components") {
        comps.set("gamebalance_AttackParam", Nd::Str(format!("?{ap_new}")));
    }
    let gpt_new: String = format!("GameParameter/GameParameterTable/{sw_actor}.engine__actor__GameParameterTable.bgyml");
    new_es.push(Entry { name: gpt_new.clone(), data: gpty.write()? });
    sw_refs.push(("GameParameterTableRef", format!("?{gpt_new}")));

    append_damage_blacklist(base_pack, rf, n, st, &atk_ids)?;

    let sw_ap: Vec<u8> = pk::actor_param_with(SHOCKWAVE_ACTOR, &sw_refs)?;
    new_es.push(Entry { name: pk::actor_file(&sw_actor), data: sw_ap });
    st.add_extra_pack(sw_actor.clone(), Some(SHOCKWAVE_ACTOR.to_string()), base_es, new_es);

    let donor_es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(SHOCKWAVE_DONOR))?)?;
    let shooter_src: String = refd_opt(&donor_es, &pk::actor_file(SHOCKWAVE_DONOR), "Components/ShooterRef")
        .ok_or_else(|| E::Msg(format!("{}: {SHOCKWAVE_DONOR} has no ShooterRef", def.id)))?;
    let shooter_entry: &Entry = find_entry(&donor_es, &shooter_src)?;
    let mut shooter_by: By = By::parse(&shooter_entry.data)?;
    let settings: &mut Vec<Nd> = shooter_by
        .root
        .get_mut("ShootableActorSettings")
        .and_then(Nd::as_arr_mut)
        .ok_or(E::Format("shield_bash: ShooterParam has no ShootableActorSettings"))?;
    let first: &mut Nd = settings.first_mut().ok_or(E::Format("shield_bash: ShootableActorSettings is empty"))?;
    first.set("Actor", Nd::Str(pk::work(&pk::actor_file(&sw_actor))));
    let shooter_new: String = format!("Component/ShooterParam/{}.game__component__ShooterParam.bgyml", n.enemy);
    st.add_peer(shooter_src.clone(), shooter_entry.data.len());
    st.bymls.insert(shooter_src, (shooter_new.clone(), shooter_by));
    st.set_actor_ref("ShooterRef", &shooter_new);

    let (path, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "ActionSlotMainAin", at, def.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("Missing attack graph"))?;
    if a.cmd_root(&full_cmd).is_some() {
        return Err(refuse(format!("{full_cmd} already exists in ActionRoot")).into());
    }

    let label: String = format!("shield_bash:{full_cmd}");
    let key_str: Vec<u8> = a.pool.add("ShockWave").to_le_bytes().to_vec();
    let bone_str: Vec<u8> = a.pool.add("Root").to_le_bytes().to_vec();

    let stop_move: usize = a.add_node(
        &Spec::node("OneShotPhysicsCctSetForwardSpeedMps", &format!("{label} stop"))
            .prop(BOOL, "ExecuteEveryFrame", flag(false))
            .constant(F32_IN, "SpeedMps", 0.0f32.to_le_bytes().to_vec()),
    )?;
    let self_pos: usize = a.add_node(
        &Spec::query("QueryActorGetPosition", &format!("{label} self_pos"))
            .spare(VEC3F, "Position"),
    )?;
    let target_info: usize = a.add_node(
        &Spec::query("QueryTargetGetTargetInfoActor", &format!("{label} target"))
            .idle(0, "TargetSlot", 0i32.to_le_bytes().to_vec())
            .spare(0, "Affinity")
            .spare(BOOL, "isForbidAttackPermission")
            .spare(BOOL, "IsTargetInfoUpToDate")
            .spare(BOOL, "IsValidTargetInfo")
            .spare(F32_IN, "FrameTimeSinceLastUpdate")
            .spare(F32_IN, "FrameTimeSinceTargetSet")
            .spare(VEC3F, "LastUpdatedAttackPos")
            .spare(VEC3F, "LastUpdatedLinearVelocity")
            .spare(VEC3F, "LastUpdatedLookAtPos")
            .spare(VEC3F, "LastUpdatedPos")
            .spare_ptr("ActorId", "engine::actor::ActorId")
            .spare_ptr("LastUpdatedRot", "const sead::Matrix33f")
            .spare_ptr("PerceptionEmitterID", "const u32")
            .spare_ptr("TransceiverID", "const u32"),
    )?;
    let dir_seed: String = format!("{label} dir");
    let mut dir_spec: Spec = Spec::node("QueryMathCalcDirAndDistToTarget", &dir_seed)
        .prop(BOOL, "CalcOnXZPlane", flag(true))
        .prop(BOOL, "OutputOnlyOnEnter", flag(false))
        .idle(VEC3F, "StartPosition", vec3_bytes(0.0, 0.0, 0.0))
        .idle(VEC3F, "TargetPosition", vec3_bytes(0.0, 0.0, 0.0))
        .spare(F32_IN, "TargetDistance")
        .spare(F32_IN, "TargetWorldYDistance")
        .spare(VEC3F, "TargetDirection");
    dir_spec.role = crate::ainb::build::QUERY;
    let dir_q: usize = a.add_node(&dir_spec)?;
    a.feed(dir_q, VEC3F, "StartPosition", self_pos, "Position")?;
    a.feed(dir_q, VEC3F, "TargetPosition", target_info, "LastUpdatedPos")?;
    let face_node: usize = a.add_node(
        &Spec::node("ExecutePhysicsSetForwardDir", &format!("{label} face"))
            .prop(BOOL, "IsDirZeroWhenLeave", flag(false))
            .idle(VEC3F, "Vector", vec3_bytes(0.0, 0.0, 0.0)),
    )?;
    a.feed(face_node, VEC3F, "Vector", dir_q, "TargetDirection")?;
    let vel: usize = a.add_node(
        &Spec::query(MUL_VEC3, &format!("{label} vel"))
            .constant(F32_IN, "F32", speed.to_le_bytes().to_vec())
            .idle(VEC3F, "Vector", vec3_bytes(0.0, 0.0, 0.0))
            .spare(VEC3F, "Vector"),
    )?;
    a.feed(vel, VEC3F, "Vector", dir_q, "TargetDirection")?;
    let prep: usize = a.add_node(
        &Spec::node(SHOOT_PREPARE, &format!("{label} prep"))
            .prop(BOOL, "IsSuccessOnPrepare", flag(false))
            .idle(0, "ShootedIndex", (-1i32).to_le_bytes().to_vec())
            .idle(BOOL, "IsEnabledAttention", flag(false))
            .constant(BOOL, "IsSetParentChildDependency", flag(true))
            .idle(F32_IN, "PrepareScale", (-1.0f32).to_le_bytes().to_vec())
            .constant(3, "ActorName", key_str.clone())
            .constant(3, "TrackBoneName", bone_str)
            .constant(VEC3F, "PreparePos", vec3_bytes(0.0, 0.2, 1.0))
            .idle_ptr("OverwriteParam", "bb::OverwriteParam")
            .idle_ptr("PrepareRot", "const sead::Matrix33f")
            .spare(0, "ShootableIndex"),
    )?;
    let windup_node: usize = a.add_node(&super::feints::counter(&format!("{label} windup"), windup as f32))?;
    let windup_prep: usize = a.add_node(&super::feints::timed(&format!("{label} windup_prep"), &[windup_node, prep]))?;
    let shoot: usize = a.add_node(
        &Spec::node(SHOOT_FIRE, &format!("{label} shoot"))
            .prop(BOOL, "ExecuteEveryFrame", flag(false))
            .idle(0, "ActorIndex", (-1i32).to_le_bytes().to_vec())
            .idle(0, "AddDamage", 0i32.to_le_bytes().to_vec())
            .idle(0, "AttackParamAttackType", 1i32.to_le_bytes().to_vec())
            .idle(0, "LayerSensor", 8i32.to_le_bytes().to_vec())
            .idle(BOOL, "IsAddBaseAttack", flag(false))
            .constant(BOOL, "IsSetLayerSensorFromAffiliation", flag(true))
            .idle(F32_IN, "DamageRate", 1.0f32.to_le_bytes().to_vec())
            .constant(3, "ActorName", key_str)
            .idle(VEC3F, "InitAngularVel", vec3_bytes(0.0, 0.0, 0.0))
            .idle(VEC3F, "InitVel", vec3_bytes(0.0, 0.0, 0.0))
            .idle_ptr("ActorNameHash", "const u32")
            .idle_ptr("OverwriteParam", "bb::OverwriteParam"),
    )?;
    a.feed(shoot, VEC3F, "InitVel", vel, "Vector")?;
    let active_node: usize = a.add_node(&super::feints::counter(&format!("{label} active"), active as f32))?;
    let fire_seq: usize = hook::sequence(a, &format!("{label} fire_seq"), &[stop_move, windup_prep, shoot, active_node])?;
    let anim_cmd: u32 = a.pool.add(&as_command);
    let empty_u32: u32 = a.pool.add("");
    let anim_node: usize = a.add_node(&super::feints::build_play(&format!("{label} anim"), anim_cmd, empty_u32, false))?;
    let bash_par: usize = a.add_node(&super::feints::timed(&format!("{label} bash"), &[fire_seq, anim_node, face_node]))?;

    let mut steps: Vec<usize> = vec![bash_par];
    if recovery > 0 {
        if recover_as.is_empty() {
            steps.push(hook::counter_node(a, &format!("{label} recovery"), recovery as f32)?);
        } else {
            let t: usize = a.add_node(&super::feints::counter(&format!("{label} rec_timer"), recovery as f32))?;
            let rcmd: u32 = a.pool.add(&recover_as);
            let mv: usize = a.add_node(&super::feints::build_play(&format!("{label} rec_anim"), rcmd, empty_u32, false))?;
            steps.push(a.add_node(&super::feints::timed(&format!("{label} recovery"), &[t, mv]))?);
        }
    }
    let update: usize = hook::sequence(a, &format!("{label} steps"), &steps)?;
    let enter: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", &format!("{label} enter")))?;
    let held: usize = a.add_node(
        &Spec::query("QueryShooterHasPreparedActor", &format!("{label} held"))
            .out(BOOL, "HasPreparedActor")
            .spare_ptr("ActorNameHash", "const u32"),
    )?;
    let sleep_prep: usize = a.add_node(
        &Spec::node("OneShotPrapreShooterSleep", &format!("{label} sleep"))
            .prop(BOOL, "ExecuteEveryFrame", flag(false)),
    )?;
    let none_prep: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", &format!("{label} none")))?;
    let leave: usize = a.add_node(&hook::switch(&format!("{label} leave"), held, sleep_prep, none_prep))?;
    let entry: usize = a.add_node(
        &Spec::composite(500, &label)
            .prop(0, "ChildStateSyncPolicy", 0i32.to_le_bytes().to_vec())
            .kid(enter, "Enter")
            .kid(update, "Update")
            .kid(leave, "Leave"),
    )?;
    crate::ainb::graft::add_command(a, &full_cmd, entry, &format!("{label} cmd"))?;
    let specs: Vec<(String, i32, f32)> = vec![(variation.clone(), 0, 1.0)];
    if !super::feints::patch_dispatch(base_pack, rf, n, st, &trigger, &variation, &specs, chance, None, false, None)? {
        return Err(refuse(format!("LandBattle has no {trigger} invoke or ActionVerbContainerSelector entry")).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::ainb::tests::synth;

    #[test]
    fn feat_gamedata_int_gte_audits_clean_and_round_trips() {
        let mut a: Ainb = synth();
        let gate: usize = gate_int_gte(&mut a, "test gd gate", ee::FIGHT_PLAYER_COUNT_FLAG, 2, 0, 0).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert_eq!(a.el_type(gate), SWITCH);
        assert_eq!(a.find_els(ee::GET_INT).len(), 1);
        assert_eq!(a.find_els(ee::LE_S32).len(), 1);
        let bytes: Vec<u8> = a.write().unwrap();
        let back: Ainb = Ainb::parse(&bytes).unwrap();
        assert_eq!(back.write().unwrap(), bytes);
        assert!(audit(&back).is_empty(), "{:?}", audit(&back));
    }

    #[test]
    fn feat_shooter_move_derives_enemy_scoped_projectile_name() {
        let a: String = derived_projectile_name("BeamosBeam", "Enemy_IronKnuckle_White_Ootrr", "");
        let b: String = derived_projectile_name("BeamosBeam", "Enemy_Moblin_Club_Ootrr", "");
        assert_eq!(a, "BeamosBeam_Enemy_IronKnuckle_White_Ootrr");
        assert_eq!(b, "BeamosBeam_Enemy_Moblin_Club_Ootrr");
        assert_ne!(a, b);
        assert_eq!(derived_projectile_name("BeamosBeam", "Enemy_A", "CustomBeam"), "CustomBeam");
    }

    #[test]
    fn feat_attack_chain_then_gamedata_int_gte_preserves_chain() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pk::pack_of("Enemy_IronKnuckle_White")).unwrap();
        let base: Vec<Entry> = crate::sarc::parse(&raw).unwrap();
        let orig_ar_entry: &Entry = base.iter().find(|e| e.name.ends_with(".action.root.ainb")).unwrap();
        let orig_ar: Ainb = Ainb::parse(&orig_ar_entry.data).unwrap();
        let orig_root: usize = orig_ar.cmd_root("BasicAttack").unwrap();

        let recipe_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": ["#,
            r#"{"op": "behavior", "id": "c1", "card": "attack_chain", "values": {"move": "Iron Knuckle: heavy finish", "gap": 6, "recovery": 36}},"#,
            r#"{"op": "behavior", "id": "g1", "card": "gamedata_int_gte", "values": {"value": 2, "command": "BasicAttack", "when_true": "BasicAttack", "when_false": "Wait"}}"#,
            r#"]}"#
        );
        let r: crate::fight::recipe::Recipe = crate::fight::recipe::parse(recipe_text).unwrap();
        let ap: crate::fight::apply::Applied = crate::fight::apply::apply(&base, &r, &mut rf).unwrap();
        let new_ar_entry: &Entry = ap
            .entries
            .iter()
            .find(|e| e.name.contains(crate::fight::apply::IN_PLACE_SUFFIX) && e.name.ends_with(".action.root.ainb"))
            .unwrap();
        let new_ar: Ainb = Ainb::parse(&new_ar_entry.data).unwrap();
        assert!(audit(&new_ar).is_empty(), "{:?}", audit(&new_ar));
        let gate_root: usize = new_ar.cmd_root("BasicAttack").unwrap();
        assert_eq!(new_ar.el_type(gate_root), SWITCH);
        let plugs: Vec<usize> = new_ar.params[gate_root].group(0).iter().map(|pl| pl.a as usize).collect();
        assert!(plugs.iter().any(|&idx| idx != orig_root && idx > orig_root));
        assert!(!plugs.contains(&orig_root));
    }

    #[test]
    fn feat_shield_bash_builds_audited_variation_and_impact_pack() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pk::pack_of("Enemy_Stalfos")).unwrap();
        let base: Vec<Entry> = crate::sarc::parse(&raw).unwrap();
        let recipe_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_Stalfos", "base": "Enemy_Stalfos", "changes": ["#,
            r#"{"op": "behavior", "id": "bash", "card": "shield_bash", "values": {"trigger": "BasicAttack:Chance", "variation": "ShieldBash", "chance": 30}}"#,
            r#"]}"#
        );
        let r: crate::fight::recipe::Recipe = crate::fight::recipe::parse(recipe_text).unwrap();
        let ap: crate::fight::apply::Applied = crate::fight::apply::apply(&base, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        assert_eq!(ap.extra_packs.len(), 1);
        assert_eq!(ap.extra_packs[0].actor, "Enemy_Stalfos_Ootrr_ShieldBash");
        let ar_entry: &Entry = ap
            .entries
            .iter()
            .find(|e| e.name.ends_with("Enemy_Stalfos_Ootrr.action.root.ainb"))
            .unwrap();
        let a: Ainb = Ainb::parse(&ar_entry.data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert!(a.cmd_root("BasicAttack:ShieldBash").is_some());
    }

    #[test]
    fn bug_shield_bash_refuses_enemy_with_existing_shooter() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pk::pack_of("Enemy_Dodongo")).unwrap();
        let base: Vec<Entry> = crate::sarc::parse(&raw).unwrap();
        let recipe_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_Dodongo", "base": "Enemy_Dodongo", "changes": ["#,
            r#"{"op": "behavior", "id": "bash", "card": "shield_bash", "values": {"trigger": "BasicAttack", "variation": "ShieldBash", "chance": 30}}"#,
            r#"]}"#
        );
        let r: crate::fight::recipe::Recipe = crate::fight::recipe::parse(recipe_text).unwrap();
        match crate::fight::apply::apply(&base, &r, &mut rf) {
            Err(Fail::Refused(e)) => assert!(e.text.contains("already has a shooter"), "{}", e.text),
            Err(_) => panic!("expected refusal for enemy with existing ShooterRef"),
            Ok(_) => panic!("shield_bash should refuse overwriting existing ShooterRef"),
        }
    }
}
