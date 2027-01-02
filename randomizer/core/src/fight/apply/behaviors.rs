mod advanced;
mod anubis;
mod back_walk;
pub(crate) mod chains;
mod combat;
mod creep;
mod feints;
mod flight;
#[cfg(test)]
mod keese;
mod miniboss;
mod poe;
mod projectile;
mod retreat;
mod skulltula;
mod spin;
mod steer;
mod weapon_vfx;
#[cfg(test)]
mod wolfos;

pub(crate) use combat::can_apply_friendly_fire;
pub use feints::{clear_on_enter, until};

use std::collections::BTreeSet as BS;

use super::{
    collect_bb_info_tables, find as find_entry, ref_str_opt, refd_opt, replace_ain_ref_or_default, resolve_graph, AI_DIR, AI_INFO_REF, ATTACK_PARAM, BB_REF, BB_TABLE, DEATH_PARAM, ENEMY_COMMON, Fail, MOVEMENT_PARAM, Names, Note, PERIMETER, SIGHT, SLOPE_REF, State,
};
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, retitle, Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::floormaster_mini::{file, files, rename, repoint, stem};
use crate::custom_enemies::gohma_laser as gohma;
use crate::custom_enemies::leevers::GLOBAL;
use crate::custom_enemies::pack::{self as pk, set_int, verb_id};
use crate::difficulty::{backup, battle_bgm as bgm, fx, hook, hurt, stats, wake};
use crate::error::{Error as E, Res};
use crate::fight::cards::{Tried, Type, Unit};
use crate::fight::recipe::{Graph, Kind, Refusal};
use crate::json::Json as J;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};

const BOOL: usize = 1;
const STR_KIND: usize = 3;
const INDOOR_QUERY: &str = "QueryTargetIsIndoor";
const SLOPE_DONOR: &str = "Enemy_Tektite_Red";
const SLOPE_DONOR_FILE: &str = "Game/FittingModelToSlopeParam/Enemy_Tektite_Red.game__component__FittingModelToSlopeParam.bgyml";
const SLOPE_EXT: &str = ".game__component__FittingModelToSlopeParam.bgyml";
const SRC_BASE_BUBBLE: &str = "Game/Bubble/Enemy_BubbleBase.game__enemy__Bubble.bgyml";
const WHITE_BASE: &str = "Enemy_Bubble_White";
const BLUE_BASE: &str = "Enemy_Bubble_Blue";
const SRC_VOL_STATS: &str = "Component/VolumeStatsUserParam/Enemy.game__component__VolumeStatsUserParam.bgyml";
const VOL_STATS_REF: &str = "VolumeStatsUserRef";
const PHYSICS_REF: &str = "PhysicsRef";
const SRC_WHITE_MOV: &str = "BSA/MovementParam/Enemy_Bubble_White.game__bsa__MovementParam.bgyml";
const SRC_WHITE_WANDER_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Bubble_White_Wander.game__bsa__ActionSeqContainer.bgyml";
const SRC_WHITE_LAND_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Bubble_White_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const WHITE_WANDER_AIN: &str = "AI/Enemy_Bubble_White_Wander.actionseq.root.ainb";
const BLUE_BOMB_COND: &str = "BSA/ConditionContainer/Enemy_Bubble_LandBattle_MoveToBombAndAction.game__bsa__ConditionContainer.bgyml";
const SRC_BLUE_LAND_AIN: &str = "Work/AI/Root/Enemy/Enemy_Bubble_Blue_LandBattle.actionseq.root.ain";
const SRC_BLUE_LAND_AINB: &str = "AI/Enemy_Bubble_Blue_LandBattle.actionseq.root.ainb";
const SRC_BUBBLE_ACTION_AINB: &str = "AI/Enemy_BubbleBase.action.root.ainb";
const BASIC_ATTACK_MOD: &str = "AI/Bubble.action.basicattack.module.ainb";
const FLY_MOD: &str = "AI/Bubble.action.fly.module.ainb";
const HOP_MOVE_MOD: &str = "AI/Bubble.action.HopMove.module.ainb";
const HOVER_WAIT_MOD: &str = "AI/Bubble.action.hoverwait.module.ainb";
const REPELLED_MOD: &str = "AI/Bubble.action.interruptrepelled.module.ainb";
const SMALL_DMG_MOD: &str = "AI/BubbleBase.action.interrutptsmalldamage.module.ainb";
const AS_QUERY: &str = "QueryASIsPlayingSame";
const AS_PLAY: &str = "ExecuteASPlay";
const STOP_PLAY_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const ONE_SHOT_AS: &str = "OneShotASPlay";
const AS_CMD: &str = "ASCommand";
const SRC_PHYSICS: &str = "Component/Physics/Enemy_Bubble_Green_Big.engine__component__PhysicsParam.bgyml";
const SRC_CTRL_SET: &str = "Phive/ControllerSetParam/Enemy_Bubble_Green_Big.phive__ControllerSetParam.bgyml";
const SRC_BLUE_CCT: &str = "Phive/CharacterControllerParam/Enemy_Bubble.phive__CharacterControllerParam.bgyml";
const WANDER_VERB: i64 = 696_969_026;
const BATTLE_VERB: i64 = 860_217_336;
const PATROL_VERB: i64 = 318_599_566;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParamDefault {
    F32(f32),
    S32(i32),
    Bool(bool),
    Str(&'static str),
    StrList(&'static [&'static str]),
}

impl ParamDefault {
    pub fn to_json(self) -> J {
        match self {
            ParamDefault::F32(v) => J::Num(f64::from(v)),
            ParamDefault::S32(v) => J::Int(i64::from(v)),
            ParamDefault::Bool(v) => J::Bool(v),
            ParamDefault::Str(v) => J::from(v),
            ParamDefault::StrList(xs) => J::Arr(xs.iter().map(|s| J::from(*s)).collect()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamDef {
    pub key: &'static str,
    pub title: &'static str,
    pub unit: Unit,
    pub ty: Type,
    pub default: ParamDefault,
    pub tried: Tried,
    pub choices: &'static [ParamDefault],
    pub note: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BehaviorCardDef {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub params: &'static [ParamDef],
    pub heap_extra: i32,
}

const SLOPE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "max_pitch_deg", title: "Max Pitch", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(40.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "max_roll_deg", title: "Max Roll", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(40.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "lerp_ratio", title: "Fit Lerp Ratio", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.15), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ray_len", title: "Ray Length", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ray_y_offset", title: "Ray Start Y Offset", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bone_name", title: "Ray Cast Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Root"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "allow_stranding", title: "Allow Stranding", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "fitting_method", title: "Fitting Method Hash", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "front_left_bone", title: "Front Left Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "front_right_bone", title: "Front Right Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "back_left_bone", title: "Back Left Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "back_right_bone", title: "Back Right Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "cct_height_step", title: "CCT Prism HeightStep", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::Yes, choices: &[], note: "" },
];

const INDOOR_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Ignore Indoor Check", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const OMNI_PERCEPTION_PARAMS: &[ParamDef] = &[
    ParamDef { key: "discover_angle", title: "Discover Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(180.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "discover_range", title: "Discover Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(12.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sub_discover_range", title: "Sub Discover Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(18.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "track_range", title: "Track Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(20.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_close_min", title: "Vertical Close Min", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-15.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_min", title: "Vertical Min", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-20.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "intuition_range", title: "Intuition Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(4.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_intuition", title: "Use Intuition", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignore_forbid_area", title: "Ignore Forbid Area", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "default_filter", title: "Default Filter", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PerceptionFilterEnemy"), tried: Tried::Yes, choices: &[], note: "" },
];

const GROUND_RAY_PARAMS: &[ParamDef] = &[
    ParamDef { key: "length", title: "Ground Ray Length", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "" },
];

const BUBBLE_FLIGHT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "float_height", title: "Float Height", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wander_approach_dist", title: "Wander Approach Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(12.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "escape_time", title: "Escape Time", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(60.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "with_move_circle", title: "Enable Move Circle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "floating_chase_speed", title: "Floating Chase Speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(2.75), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "move_circle_radius", title: "Move Circle Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "move_rot_angle", title: "Move Rotation Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(80.0), tried: Tried::Yes, choices: &[], note: "" },
];

const IDLE_WANDER_ROAM_PARAMS: &[ParamDef] = &[
    ParamDef { key: "idle_brain_verb", title: "Idle Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(WANDER_VERB as i32), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "direction_angle_attack", title: "Direction Angle Attack", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "enable_out_room_home_pos", title: "Enable Out-Room Home Pos", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "return_home_too_far_dist", title: "Return Home Too Far Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(28.0), tried: Tried::Yes, choices: &[], note: "" },
];

const BUBBLE_FREE_FLIGHT_AI_PARAMS: &[ParamDef] = &[
    ParamDef { key: "chance_time", title: "Attack Chance Time", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(60.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "success_forbid_frames", title: "Success Forbid Frames", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "failure_forbid_frames", title: "Failure Forbid Frames", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "walk_cmd", title: "Walk AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Walk"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "run_cmd", title: "Run AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Run"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "swap_physics_cct", title: "Swap Bubble Physics CCT", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "add_volume_stats", title: "Add Volume Stats Component", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const KNIGHT_WAKE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "key", title: "Wake Blackboard Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("OotrrKnightWake"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "mode", title: "Wake Mode", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("awake"), tried: Tried::Yes, choices: &[ParamDefault::Str("awake"), ParamDefault::Str("asleep")], note: "awake = wakes immediately, asleep = stays seated until Link enters Wake Radius." },
    ParamDef { key: "radius", title: "Wake Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(9.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bone_name", title: "Center Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Spine_2"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "init_val", title: "Default Awake", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

const SYSTEM_RANGE_PERCEPTION_PARAMS: &[ParamDef] = &[
    ParamDef { key: "force_system_range", title: "Force System Range", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "system_range", title: "System Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_sight", title: "Use Sight", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sight_range", title: "Sight Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sight_angle", title: "Sight Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(45.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "check_target_by_system", title: "Check Target By System", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const SIGHT_CONE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "discover_range", title: "Discover Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(14.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "discover_angle", title: "Discover Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(60.0), tried: Tried::Yes, choices: &[], note: "" },
];

const BEAMOS_STATUE_SLEEP_PARAMS: &[ParamDef] = &[
    ParamDef { key: "statue_key", title: "Statue Instance Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("OotrrBeamosStatue"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "woken_key", title: "Woken Latch Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("OotrrBeamosWoken"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wake_x", title: "Wake Center X", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(99.25), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wake_y", title: "Wake Center Y", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(103.94), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wake_z", title: "Wake Center Z", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-34.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wake_radius", title: "Wake Radius", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(5.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sleep_as", title: "Sleep AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Sleep_St"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "cct_move_state", title: "Sleep CCT Move State", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2)], note: "CharacterController MoveState while dormant (0 = Normal, 1 = Kinematic, 2 = Static/Fixed)." },
    ParamDef { key: "rb_motion_type", title: "Sleep Rigid Body Motion Type", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2)], note: "Phive RigidBody MotionType while dormant (0 = Static, 1 = Keyframed, 2 = Dynamic)." },
    ParamDef { key: "wake_on_damage", title: "Wake On Damage", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const HARMLESS_ATTACK_PARAMS: &[ParamDef] = &[
    ParamDef { key: "base_attack_power", title: "Base Attack Power", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "damage_multiplier", title: "Damage Multiplier", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::Yes, choices: &[], note: "" },
];

const RESTRAINT_GRIP_PARAMS: &[ParamDef] = &[
    ParamDef { key: "grip_scale", title: "Grip Frame Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grab_damage", title: "Grab Damage", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
];

const STATIONARY_MOVEMENT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "speed_percent", title: "Movement Speed Percent", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
];

const QUIET_BGM_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Silence Battle Music", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const SHIELD_STORAGE_AI_PARAMS: &[ParamDef] = &[
    ParamDef { key: "shield_1", title: "Priority 1 Shield", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Weapon_Shield_Mirror"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "shield_2", title: "Priority 2 Shield", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Weapon_Shield_Hylian"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "shield_3", title: "Priority 3 Shield", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Weapon_Shield_Deku"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_table_1", title: "Priority 1 Return Drop Table", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_table_2", title: "Priority 2 Return Drop Table", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("LikeLike_HyliaShield"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_table_3", title: "Priority 3 Return Drop Table", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("LikeLike_DekuShield"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disable_backup_frames", title: "Backup Timer Override", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(1.0e9), tried: Tried::Yes, choices: &[], note: "" },
];

const PERCEPTION_TUNING_PARAMS: &[ParamDef] = &[
    ParamDef { key: "ignore_forbid_area", title: "Ignore Forbid Area", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_sight", title: "Use Sight", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_intuition", title: "Use Intuition", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "force_normal_calc", title: "Force Normal Calc Method", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "force_system_range", title: "Force System Range", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "system_range", title: "System Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(25.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "discover_angle", title: "Discover Angle", unit: Unit::Deg, ty: Type::F32, default: ParamDefault::F32(180.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "discover_range", title: "Discover Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(20.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_close_min", title: "Vertical Close Min", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-15.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_close_max", title: "Vertical Close Max", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(15.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_min", title: "Vertical Min", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(-20.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vert_max", title: "Vertical Max", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "alert_enabled", title: "Alert Enabled", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sight_occlusion", title: "Sight Occlusion Raycast", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "track_offset_y", title: "Track Offset Y", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "intuition_range", title: "Intuition Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(8.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "intuition_track_range", title: "Intuition Track Range", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(12.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "default_filter", title: "Default Filter", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sight_default_filter", title: "Sight Default Filter", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "custom_sight_group", title: "Mirror Custom Sight Group", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "custom_sight_filter", title: "Custom Sight Filter", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
];

const FREE_ROAM_HOME_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enable_out_room_home_pos", title: "Enable Out-Room Home Pos", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "return_to_home", title: "Return To Home Position", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "idle_brain_verb", title: "Idle Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "idle_brain_verb_name", title: "Idle Brain Verb Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "copy_enter_battle_verb", title: "Copy Enter-Battle Verb To Idle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "invalid_inaccessible", title: "Invalid Change To Inaccessible", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

const DETACH_ROOM_ANCHOR_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Detach Room Anchor", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignore_time_division", title: "Ignore Time Division", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

const IGNORE_DUNGEON_ROOM_CHECK_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Ignore Dungeon Room Check", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "graph", title: "Target Brain Graph", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
];

const STAY_AWAKE_DAYTIME_PARAMS: &[ParamDef] = &[
    ParamDef { key: "create_start_hour", title: "Spawn Start Hour", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "create_end_hour", title: "Spawn End Hour", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(24), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignore_time_range", title: "Ignore Time Range Check", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disappear_verb", title: "Disappear Action Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(96), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "replacement_verb", title: "Replacement Action Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(40), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "result_policy", title: "Wait Result Policy", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2)], note: "0 = Wait until action finishes, 1 = Success immediately, 2 = Busy continuously." },
    ParamDef { key: "forbid_diving", title: "Forbid Underground Diving", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const SKIP_FLOCK_DESPAWN_PARAMS: &[ParamDef] = &[
    ParamDef { key: "create_start_hour", title: "Spawn Start Hour", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "create_end_hour", title: "Spawn End Hour", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(24), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "min_offset_y", title: "Min Height Offset Y", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "max_offset_y", title: "Max Height Offset Y", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "attack_ain", title: "LandBattle ActionSeq AIN", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Work/AI/Root/Enemy/Enemy_Guay_TurnMoveAndAttack.actionseq.root.ain"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wander_ain", title: "Wander ActionSeq AIN", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Work/AI/Root/Enemy/Enemy_Guay_Wander.actionseq.root.ain"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "conditions_ref", title: "ActionSeq ConditionsRef", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Work/BSA/ConditionContainer/None.game__bsa__ConditionContainer.gyml"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disappear_brain_verb", title: "Disappear Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(39), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "battle_replacement_verb", title: "Battle Replacement Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wander_replacement_verb", title: "Wander Replacement Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(18), tried: Tried::Yes, choices: &[], note: "" },
];

const SKULL_KID_STAY_IN_FIGHT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "force_not_disappear", title: "Force Not Disappear", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "breaking_up_action", title: "BreakingUp Action Verb", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disappear_brain_verb", title: "Disappear Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(39), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "replacement_brain_verb", title: "Replacement Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "lost_sight_brain_verb", title: "Lost Sight Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "territory_outside_brain_verb", title: "Territory Outside Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wait_sense_type", title: "Wait Target Search SenseType", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disable_hit_dodge", title: "Disable Hit-Dodge Vanish", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "enable_environmental_deaths", title: "Use Private Death Procedures", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

const BYPASS_TERRITORY_GATE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "disable_inside_territory_filter", title: "Disable Inside-Territory Filter", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "rewire_outside_to_inside", title: "Route Out-Of-Territory To Fight", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "switch_outside_room", title: "Switch Outside Dungeon Room", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "check_target_by_system", title: "Check Target By System", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "territory_outside_brain_verb", title: "Territory Outside Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
];

const PREVENT_HAND_MERGE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "enabled", title: "Prevent Mini-Hand Merge", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "forced_result", title: "Cut Selector ForcedResult", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2)], note: "ForcedResult returned by the cut selector (0 = Busy, 1 = Failure, 2 = Success)." },
];

const WALLMASTER_FREE_ROAM_PARAMS: &[ParamDef] = &[
    ParamDef { key: "force_active", title: "Force Room Logic Active", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "unmapped_brain_verb", title: "Unmapped Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(20), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "replacement_brain_verb", title: "Replacement Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "check_target_by_system", title: "Check Target By System", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bypass_grab_multi_check", title: "Bypass Multi-Bool Grab Gate", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "always_fade_on_disappear", title: "Always Fade On Disappear", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "hide_on_lift", title: "Hide Model On Grab Lift", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "lift_hide_fade_frame", title: "Lift Hide Fade Frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
];

const TAILPASARAN_LAND_MODE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "idle_as", title: "Idle AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Move"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "enable_tail_physics", title: "Live Tail Physics In Idle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "disable_ground_dive", title: "Disable Underground Dive Cycle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vulnerable_while_idle", title: "Vulnerable While Idle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "roam_while_idle", title: "Roam In Circles While Idle", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const CARDS: &[BehaviorCardDef] = &[
    chains::CARD,
    feints::CARD,
    spin::CARD,
    anubis::CARD,
    skulltula::CARD,
    skulltula::WEB_SLAM_CARD,
    back_walk::CARD,
    anubis::RITES,
    retreat::CARD,
    creep::CARD,
    BehaviorCardDef {
        id: "gohma_claw_windup",
        name: "Gohma Claw Windup",
        summary: "Set a consistent delay before the claw strike without shortening the opening afterward.",
        params: &[ParamDef { key: "windup", title: "Windup", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(gohma::WINDUP), tried: Tried::No, choices: &[], note: "" }],
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "gohma_eye_beam",
        name: "Gohma Eye Beam",
        summary: "After a missed claw, turn into a fixed sweep across the player's position, then expose the eye. Attach the Beamos shooter first.",
        params: &[
            ParamDef { key: "charge", title: "Delay before shot", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(gohma::CHARGE), tried: Tried::No, choices: &[], note: "" },
            ParamDef { key: "burst", title: "Beam duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(gohma::BURST), tried: Tried::No, choices: &[], note: "" },
        ],
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "gohma_ceiling_wait",
        name: "Gohma Ceiling Wait",
        summary: "Limit the wait in the ceiling summon action. Leave egg spawning to the original action.",
        params: &[ParamDef { key: "wait", title: "Ceiling wait", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(gohma::CEILING_WAIT_FRAMES), tried: Tried::No, choices: &[], note: "" }],
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "slope_alignment",
        name: "Slope Alignment",
        summary: "Tilt the enemy model to match sloped terrain using FittingModelToSlopeParam.",
        params: SLOPE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "ignore_indoor_check",
        name: "Ignore Indoor Check",
        summary: "Force all QueryTargetIsIndoor readers to false so the enemy acts normally indoors.",
        params: INDOOR_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "omni_perception",
        name: "Omni Perception",
        summary: "Configure 360-degree sight, vertical range, intuition, and forbid-area bypass in PerceptionReceiverParam.",
        params: OMNI_PERCEPTION_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "ground_ray_length",
        name: "Ground Ray Length",
        summary: "Extend the PerimeterAnalyserParam ground raycast length so floating enemies detect the floor from higher up.",
        params: GROUND_RAY_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "bubble_flight",
        name: "Bubble Flight Tuning",
        summary: "Tune float height, wander approach distance, escape time, and optional circling flight in BubbleBaseParam.",
        params: BUBBLE_FLIGHT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "idle_wander_roam",
        name: "Idle Wander & Roam",
        summary: "Set default idle verb, out-of-room home position, and return-home distance in EnemyCommonParam.",
        params: IDLE_WANDER_ROAM_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "bubble_free_flight_ai",
        name: "Bubble Free-Flight AI",
        summary: "Grant a stationary Bubble full free-roaming combat AI, animation command remaps, and Bubble character controller.",
        params: BUBBLE_FREE_FLIGHT_AI_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "knight_wake",
        name: "Iron Knuckle Wake",
        summary: "Wake a seated Iron Knuckle immediately or when Link enters a configurable radius using a blackboard flag.",
        params: KNIGHT_WAKE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "system_range_perception",
        name: "System Range Perception",
        summary: "Detect Link by system distance instead of sight cone, updating PerceptionReceiverParam and IsCheckTargetBySystem in the brain graph.",
        params: SYSTEM_RANGE_PERCEPTION_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "sight_cone",
        name: "Sight Cone",
        summary: "Tune SightParam horizontal discover range and cone angle in PerceptionReceiverParam.",
        params: SIGHT_CONE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "beamos_statue_sleep",
        name: "Beamos Statue Sleep",
        summary: "Keep Beamos dormant as a stone statue until Link enters a wake sphere or damages it, while keeping lethal hits functional.",
        params: BEAMOS_STATUE_SLEEP_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "harmless_attack",
        name: "Attack Power & Multiplier",
        summary: "Set BaseAttackPower and override every AttackParams DamageMultiplier in AttackParam.",
        params: HARMLESS_ATTACK_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "restraint_grip",
        name: "Restraint Grip Tuning",
        summary: "Scale GachaInputFrame and MaxRestraintFrame and set RestraintDamage in RestraintParam.",
        params: RESTRAINT_GRIP_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "stationary_movement",
        name: "Movement Speed Scale",
        summary: "Scale all locomotion speeds in MovementParam (0% roots the enemy in place while keeping turn speed).",
        params: STATIONARY_MOVEMENT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "quiet_bgm",
        name: "Silence Battle Music",
        summary: "Replace BattlePresentationParam with a silent copy so the enemy does not trigger battle music.",
        params: QUIET_BGM_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "shield_storage_ai",
        name: "Shield Storage AI",
        summary: "Store swallowed shields in Like Like's swallow and death graphs, remove vanilla shield steal, and push backup-caller timers out.",
        params: SHIELD_STORAGE_AI_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "perception_tuning",
        name: "Perception Tuning",
        summary: "Configure sight, intuition, system range, vertical bounds, occlusion, and forbid-area bypass in PerceptionReceiverParam.",
        params: PERCEPTION_TUNING_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "free_roam_home",
        name: "Free Roam Home Position",
        summary: "Allow out-of-room home positions, toggle return-to-home, and optionally set the default idle brain verb in EnemyCommonParam.",
        params: FREE_ROAM_HOME_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "detach_room_anchor",
        name: "Detach Room Anchor",
        summary: "Remove ExecuteSetHomePosFromRoomAnchor from the utility graph (including AI.Global roots) and optionally disable QueryTimeDivision.",
        params: DETACH_ROOM_ANCHOR_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "ignore_dungeon_room_check",
        name: "Ignore Dungeon Room Check",
        summary: "Bypass SelectorCheckDungeonRoom in the landbattle brain module so the enemy fights outside its home room.",
        params: IGNORE_DUNGEON_ROOM_CHECK_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "stay_awake_daytime",
        name: "Stay Awake In Daytime",
        summary: "Allow 24-hour spawning in StalchildParam, ignore daytime checks, rewrite Disappear verbs to Wait, and forbid underground diving.",
        params: STAY_AWAKE_DAYTIME_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "skip_flock_despawn",
        name: "Skip Flock Despawn & Solo Flight",
        summary: "Convert flock-bound flyers into standalone combatants with 24-hour spawn windows, solo attack/wander graphs, and no disappear verbs.",
        params: SKIP_FLOCK_DESPAWN_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "skull_kid_stay_in_fight",
        name: "Skull Kid Stay In Fight",
        summary: "Disable Skull Kid disappear and retreat triggers, broaden wait sensing, optionally disable hit-dodge vanish, and wire private death procedures.",
        params: SKULL_KID_STAY_IN_FIGHT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "bypass_territory_gate",
        name: "Bypass Territory Gate",
        summary: "Disable territory perception filters, rewire out-of-territory checks to fight, and disable dungeon-room brain switching.",
        params: BYPASS_TERRITORY_GATE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "prevent_hand_merge",
        name: "Prevent Hand Merge",
        summary: "Cut mini Floormaster enlargement-merge steps in action modules so standalone hands stay independent.",
        params: PREVENT_HAND_MERGE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "wallmaster_free_roam",
        name: "Wallmaster Free Roam",
        summary: "Force Wallmaster logic active, remap unmapped brain verbs, bypass multi-bool grab gating, and hide cleanly on disappear and grab lift.",
        params: WALLMASTER_FREE_ROAM_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_wake_unlinked",
        name: "Poe Wake Without Anchor",
        summary: "Wake a Poe immediately when unlinked from a Forest Temple room anchor or IsBoot logic plug, optionally rewriting GetUp verbs and EventPerformerRef.",
        params: poe::POE_WAKE_UNLINKED_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_stay_in_fight",
        name: "Poe Stay In Fight",
        summary: "Broaden Poe target sensing, enable system checks on wait states, strip return-home/breakup verbs from landbattle, and keep return-from-event in combat.",
        params: poe::POE_STAY_IN_FIGHT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_meg_target_refresh",
        name: "Poe Meg Target Refresh",
        summary: "Inject continuous target re-acquisition into Meg's landbattle graph and clear the battle-disabled blackboard flag.",
        params: poe::POE_MEG_TARGET_REFRESH_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_visible_no_despawn",
        name: "Poe Visible & No Despawn",
        summary: "Keep a Poe visible without Sleep/Vanish or self-delete actions, optionally tune guard calculator extension and target sensor SubLayerSensor.",
        params: poe::POE_VISIBLE_NO_DESPAWN_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_big_free_roam",
        name: "Big Poe Free Roam",
        summary: "Strip Big Poe rail-move, quest init, and respawn-flag nodes, guard GetUp alpha fade, swap to Hyrule Poe's scheduler, and wire drop/death refs.",
        params: poe::POE_BIG_FREE_ROAM_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "poe_strip_death_drops",
        name: "Poe Strip Death Drops",
        summary: "Remove hardcoded equipment or bottle drop-create calls from a Poe's death action module.",
        params: poe::POE_STRIP_DEATH_DROPS_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "charge_stop_distance",
        name: "Charge Stop Distance",
        summary: "Override the charge-attack stop distance threshold in a RushAttack action module so charges stop cleanly on short or custom rails.",
        params: combat::CHARGE_STOP_DISTANCE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "ignore_sand_surface_check",
        name: "Ignore Sand Surface Check",
        summary: "Cut QueryPhysicsIsMaterialContactToSphere checks across Leever action and LandBattle graphs so Leevers fight off sand.",
        params: combat::IGNORE_SAND_SURFACE_CHECK_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "leever_chase_fix",
        name: "Leever Chase & Bounce Fix",
        summary: "Remove Leever dive-away despawns, fix Wait-to-Run chase tracking, add bounce-on-hit recovery, and optionally remap Giant Run to RushAttack.",
        params: combat::LEEVER_CHASE_FIX_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "gerudo_open_battle",
        name: "Gerudo Open Battle",
        summary: "Disable spin-attack arrest triggers, blank boss Arrest/Death cutscene events, switch to common battle presentation, and wire a private death table.",
        params: combat::GERUDO_OPEN_BATTLE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "land_battle_stance",
        name: "Land Battle Stance",
        summary: "Promote LandBattle ActionSeqContainer selector steps, enable guard-run against aiming players, and set AttackPermissionLimit.",
        params: combat::LAND_BATTLE_STANCE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "custom_ground_drop",
        name: "Custom Ground Drop",
        summary: "Replace an enemy's DropParam with a private single-item drop table and sub-table.",
        params: combat::CUSTOM_GROUND_DROP_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "anubis_home_symmetry",
        name: "Anubis Home-Anchor Symmetry",
        summary: "Enable point-symmetry movement when linked to a custom HomePos anchor and optionally skip the Spirit Temple spawn warp.",
        params: miniboss::ANUBIS_HOME_SYMMETRY_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "reroute_brain",
        name: "Reroute Brain Graph",
        summary: "Point BSAParam BrainAinPath to another actor's brain root AINB so unlinked minibosses fight independently.",
        params: miniboss::REROUTE_BRAIN_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "skip_intro_wait",
        name: "Skip Intro Wait",
        summary: "Pre-set intro jump and wait blackboard bool keys in BlackboardParamTable so minibosses engage immediately.",
        params: miniboss::SKIP_INTRO_WAIT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "orbit_home_center",
        name: "Orbit Home Center",
        summary: "Set a compact orbit radius and append OneShotSetActorHomePosAndRot on the unlinked fallback branch so circling minibosses orbit an arena center.",
        params: miniboss::ORBIT_HOME_CENTER_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "boss_clone_roam",
        name: "Boss Clone Roam Setup",
        summary: "Strip boss intro and death cutscenes, switch to common battle presentation, wire private death procedures, and scale arena distances.",
        params: advanced::BOSS_CLONE_ROAM_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "custom_death_flee_drop",
        name: "Custom Death Flee & Wake Drop",
        summary: "Replace the opening Die animation in interruptdie with a timed flee/hide/death-signal sequence and wake + disconnect a sleeping pickup from ActorHolderParam.",
        params: advanced::CUSTOM_DEATH_FLEE_DROP_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "hp_tier_growth",
        name: "HP-Tier Growth & Bulge Scale",
        summary: "Clamp starting HP and attach a 5-tier HP-driven bulge-scale, attack-rate scaling, and interruptible engaged growth loop to utility.root.",
        params: advanced::HP_TIER_GROWTH_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "discover_intro_heal",
        name: "Discover Intro Growth",
        summary: "Append a one-time HP-gated heal to the Discover ActionSeq so the enemy grows on first sight.",
        params: advanced::DISCOVER_INTRO_HEAL_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "hp_tier_jump_scaling",
        name: "HP-Tier Jump Scaling",
        summary: "Relink Jump and JumpAttack speed and height inputs to a 5-tier HP curve.",
        params: advanced::HP_TIER_JUMP_SCALING_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "kamikaze_detonate",
        name: "Kamikaze Proximity Detonation",
        summary: "Attach a proximity-armed fuse, strobe glow, and self-detonation sequence to utility.root and copy bomb chemistry and blast attack parameters from a donor.",
        params: advanced::KAMIKAZE_DETONATE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "retarget_npc_model",
        name: "Retarget NPC Model & Skeleton",
        summary: "Swap ModelInfo to a donor NPC model, enable skeleton retargeting in AnimationParam, strip cloth and LookIK from ControllerSetParam, and remap RidableParam bones.",
        params: advanced::RETARGET_NPC_MODEL_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "vulnerable_enemy_vitals",
        name: "Vulnerable Enemy Vitals & Lifecycle",
        summary: "Configure MaxLife, strip initial invincibility, optionally convert boss DamageParameters to enemy damage, and wire standard enemy death, logic, and no-respawn refs.",
        params: advanced::VULNERABLE_ENEMY_VITALS_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "phantom_hand_ambush",
        name: "Phantom Hand Lens Ambush",
        summary: "Replace brain, action, and utility graphs with a Lens-of-Truth invisible ambush hand that scales down, telegraphs with effects, sweeps left and right, and vanishes.",
        params: advanced::PHANTOM_HAND_AMBUSH_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "homing_missile_mimic",
        name: "Homing Missile Mimic",
        summary: "Replace a prop actor's root AI with a proximity-armed strobe, vertical rocket launch, homing dive, and bomb detonation sequence with donor bomb chemistry.",
        params: advanced::HOMING_MISSILE_MIMIC_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "shockwave_hitbox",
        name: "Shockwave Vertical Hitbox",
        summary: "Replace Enemy_MoblinClub_ShockWave's small sphere attack hitbox with a tall vertical capsule so shockwaves still hit across terrain height differences.",
        params: combat::SHOCKWAVE_HITBOX_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "can_hurt_other_enemies",
        name: "Can Hurt Other Enemies",
        summary: "Allow this enemy's attacks to damage other enemies via AttackAll sensors, Neutral ForceOverwriteAffiliation, and an optional self-hit DamageBlackList guard.",
        params: combat::CAN_HURT_OTHER_ENEMIES_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "attack_element",
        name: "Elemental Attack (Fire / Ice)",
        summary: "Add Fire and/or Ice (Freeze) damage elements to this enemy's AttackParams.",
        params: combat::ATTACK_ELEMENT_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "fire_breath_clearance",
        name: "Fire Breath Slope Clearance",
        summary: "Shrink the wall-obstruction spherecast radius in BasicAttack so fire breath does not clip into sloped terrain right in front of the enemy.",
        params: combat::FIRE_BREATH_CLEARANCE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "attach_shooter_projectile",
        name: "Attach Shooter & Projectile",
        summary: "Clone a donor projectile pack with tuned blackboard stats, stage it in extra_packs, and attach a donor ShooterParam to this enemy.",
        params: combat::ATTACH_SHOOTER_PROJECTILE_PARAMS,
        heap_extra: 0x20000,
    },
    BehaviorCardDef {
        id: "wall_orbit_reversal",
        name: "Wall-Hit Orbit Reversal",
        summary: "Watch for wall hits, and optionally for Link close in front, during orbit movement with a cooldown, randomize the orbit radius on wall hits, and toggle IsTurn so the enemy turns around.",
        params: miniboss::WALL_ORBIT_REVERSAL_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "donut_orbit",
        name: "Donut Orbit",
        summary: "Pick a new random orbit radius every few seconds, ramp MoveRadius toward it, and steer outward while inside the circle so the enemy sweeps a donut-shaped path.",
        params: miniboss::DONUT_ORBIT_PARAMS,
        heap_extra: 0x8000,
    },
    BehaviorCardDef {
        id: "damage_guard_tuning",
        name: "Damage & Guard Calculator Tuning",
        summary: "Override DamageCalculatorExtensionType and GuardCalculatorExtensionType, enforce minimum Hookshot/Arrow/Hammer stun rates, and optionally remap stun reactions.",
        params: miniboss::DAMAGE_GUARD_TUNING_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "shooter_move",
        name: "Shooter Move",
        summary: "Attach a shooter component and enemy-scoped cloned projectile pack without cross-recipe projectile collisions.",
        params: combat::SHOOTER_MOVE_PARAMS,
        heap_extra: 0x20000,
    },
    BehaviorCardDef {
        id: "shield_bash",
        name: "Shield Bash",
        summary: "Play a shield-block animation while firing a short-range knockback impact burst that pushes and knocks Link back.",
        params: combat::SHIELD_BASH_PARAMS,
        heap_extra: 0x20000,
    },
    BehaviorCardDef {
        id: "gamedata_int_gte",
        name: "GameData Int Gate",
        summary: "Gate an ActionRoot command on a GameDataInt flag being greater than or equal to a threshold.",
        params: combat::GAMEDATA_INT_GTE_PARAMS,
        heap_extra: 0,
    },
    projectile::CARD,
    BehaviorCardDef {
        id: "handed_swings",
        name: "Handed Swings",
        summary: "Add Left/Right attack variations via AS DirectionAngle, with optional random spawn handedness and UpperIndex posture variety.",
        params: combat::HANDED_SWINGS_PARAMS,
        heap_extra: 0x8000,
    },
    BehaviorCardDef {
        id: "attack_permission_limit",
        name: "Attack Permission Limit",
        summary: "Set AttackPermissionLimit on LandBattle RangeKeepMove action sequences so nearby packmates take turns attacking.",
        params: combat::ATTACK_PERMISSION_LIMIT_PARAMS,
        heap_extra: 0,
    },
    weapon_vfx::CARD,
    BehaviorCardDef {
        id: "skullwalltula_floor_mode",
        name: "Skullwalltula Floor Mode",
        summary: "Switches a Skullwalltula to ground physics, remaps crawl animations to Move/Turn_L, and replaces the wall schedule with active floor chasing and dash-lunge attacks.",
        params: combat::SKULLWALLTULA_FLOOR_MODE_PARAMS,
        heap_extra: 0,
    },
    BehaviorCardDef {
        id: "tailpasaran_land_mode",
        name: "Tailpasaran Land Mode",
        summary: "Give land-placed Tailpasarans an animated idle with live tail physics, remove underground flip/dive/wait/appear phases, and allow idle ranged hits.",
        params: TAILPASARAN_LAND_MODE_PARAMS,
        heap_extra: 0,
    },
];

pub fn catalog() -> &'static [BehaviorCardDef] {
    CARDS
}

pub fn find(id: &str) -> Option<&'static BehaviorCardDef> {
    CARDS.iter().find(|c| c.id == id)
}

pub fn heap_extra(changes: &[crate::fight::recipe::Change]) -> i32 {
    let mut total: i32 = 0;
    for ch in changes {
        if let crate::fight::recipe::Change::Behavior { card, values, .. } = ch
            && let Some(def) = find(card)
        {
            total = total.saturating_add(def.heap_extra);
            if def.id == chains::CARD.id {
                total = total.saturating_add(chains::heap_extra(values));
            }
        }
    }
    total
}

pub fn can_feint(es: &[Entry], r: &crate::fight::recipe::Recipe) -> bool {
    !r.changes.iter().any(|c| matches!(c, crate::fight::recipe::Change::Behavior { card, .. } if card == "feint")) && feints::can_feint_pack(es)
}

pub fn category_of(id: &str) -> &'static str {
    if id.contains("perception") || id.contains("sight") || id.contains("indoor") || id.contains("daytime") || id.contains("visible") {
        "Perception & Detection"
    } else if id.contains("slope") || id.contains("ground_ray") || id.contains("roam") || id.contains("flight") || id.contains("orbit") || id.contains("wander") || id.contains("nav") || id.contains("home") {
        "Movement & Terrain"
    } else if id == "feint" || id == "weapon_vfx" || id == "retreat_on_hit" || id.contains("shockwave") || id.contains("fire_breath") || id.contains("shooter") || id.contains("chase") || id.contains("attack") || id.contains("damage") || id.contains("shield") || id.contains("drop") || id.contains("vitals") {
        "Combat & Attacks"
    } else if id.contains("boss") || id.contains("death") || id.contains("intro") || id.contains("gerudo") || id.contains("flare") || id.contains("dark_link") || id.contains("lizalfos") {
        "Boss & Miniboss"
    } else if id.contains("hp_tier") || id.contains("kamikaze") || id.contains("bombchu") || id.contains("phantom_hand") || id.contains("homing_missile") || id.contains("discover_intro") {
        "Advanced Custom"
    } else {
        "Enemy-Specific"
    }
}

fn value_fits(ty: Type, v: &J) -> bool {
    match (ty, v) {
        (Type::F32, J::Int(_)) => true,
        (Type::F32, J::Num(f)) => f.is_finite(),
        (Type::S32, J::Int(i)) => i32::try_from(*i).is_ok(),
        (Type::S32, J::Num(f)) => f.fract() == 0.0 && f.abs() < 2e9,
        (Type::Bool, J::Bool(_)) => true,
        (Type::Str, J::Str(_)) => true,
        (Type::StrList, J::Arr(xs)) => xs.iter().all(|x| matches!(x, J::Str(_))),
        _ => false,
    }
}

pub fn check_card(card: &str, values: &[(String, J)]) -> Result<(), Refusal> {
    let Some(def) = find(card) else {
        return Err(Refusal::new(Kind::NoCard, format!("unknown behavior card {card}")).at_card(card));
    };
    for (k, v) in values {
        let Some(p) = def.params.iter().find(|p| p.key == k.as_str()) else {
            return Err(Refusal::new(Kind::NoInput, format!("behavior {card} has no parameter named {k}")).at_card(card));
        };
        if !value_fits(p.ty, v) {
            return Err(Refusal::new(Kind::BadValue, format!("behavior {card}.{k} does not accept {v}")).at_card(card));
        }
    }
    if card == chains::CARD.id {
        chains::check_values(values)?;
    }
    if card == spin::CARD.id {
        spin::check_values(values)?;
    }
    if card == back_walk::CARD.id {
        back_walk::check_values(values)?;
    }
    if card == retreat::CARD.id {
        retreat::check_values(values)?;
    }
    if card == creep::CARD.id {
        creep::check_values(values)?;
    }
    Ok(())
}

fn raw_val<'a>(values: &'a [(String, J)], key: &str) -> Option<&'a J> {
    values.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn param_def(def: &BehaviorCardDef, key: &str) -> Result<&'static ParamDef, Fail> {
    def.params
        .iter()
        .find(|p| p.key == key)
        .ok_or_else(|| E::Msg(format!("behavior {}: missing param def {key}", def.id)).into())
}

fn param_f32(def: &BehaviorCardDef, values: &[(String, J)], key: &str, at: usize) -> Result<f32, Fail> {
    if let Some(v) = raw_val(values, key) {
        return match v {
            J::Int(i) => Ok(*i as f32),
            J::Num(f) if f.is_finite() => Ok(*f as f32),
            _ => Err(Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects a number", def.id)).at_change(at).at_card(def.id).into()),
        };
    }
    match param_def(def, key)?.default {
        ParamDefault::F32(f) => Ok(f),
        _ => Err(E::Msg(format!("behavior {}: default for {key} is not f32", def.id)).into()),
    }
}

fn param_s32(def: &BehaviorCardDef, values: &[(String, J)], key: &str, at: usize) -> Result<i32, Fail> {
    if let Some(v) = raw_val(values, key) {
        return match v {
            J::Int(i) => i32::try_from(*i).map_err(|_| Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects a 32-bit integer", def.id)).at_change(at).at_card(def.id).into()),
            J::Num(f) if f.fract() == 0.0 && f.abs() < 2e9 => Ok(*f as i32),
            _ => Err(Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects an integer", def.id)).at_change(at).at_card(def.id).into()),
        };
    }
    match param_def(def, key)?.default {
        ParamDefault::S32(v) => Ok(v),
        _ => Err(E::Msg(format!("behavior {}: default for {key} is not s32", def.id)).into()),
    }
}

fn param_bool(def: &BehaviorCardDef, values: &[(String, J)], key: &str, at: usize) -> Result<bool, Fail> {
    if let Some(v) = raw_val(values, key) {
        return match v {
            J::Bool(b) => Ok(*b),
            _ => Err(Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects a boolean", def.id)).at_change(at).at_card(def.id).into()),
        };
    }
    match param_def(def, key)?.default {
        ParamDefault::Bool(b) => Ok(b),
        _ => Err(E::Msg(format!("behavior {}: default for {key} is not bool", def.id)).into()),
    }
}

fn param_str(def: &BehaviorCardDef, values: &[(String, J)], key: &str, at: usize) -> Result<String, Fail> {
    if let Some(v) = raw_val(values, key) {
        return match v {
            J::Str(s) => Ok(s.clone()),
            _ => Err(Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects a string", def.id)).at_change(at).at_card(def.id).into()),
        };
    }
    match param_def(def, key)?.default {
        ParamDefault::Str(s) => Ok(s.to_string()),
        _ => Err(E::Msg(format!("behavior {}: default for {key} is not str", def.id)).into()),
    }
}

fn param_str_list(def: &BehaviorCardDef, values: &[(String, J)], key: &str, at: usize) -> Result<Vec<String>, Fail> {
    if let Some(v) = raw_val(values, key) {
        return match v {
            J::Arr(xs) if xs.iter().all(|x| matches!(x, J::Str(_))) => Ok(xs.iter().filter_map(J::as_str).map(str::to_string).collect()),
            _ => Err(Refusal::new(Kind::BadValue, format!("behavior {}.{key} expects a list of strings", def.id)).at_change(at).at_card(def.id).into()),
        };
    }
    match param_def(def, key)?.default {
        ParamDefault::StrList(xs) => Ok(xs.iter().map(|s| (*s).to_string()).collect()),
        _ => Err(E::Msg(format!("behavior {}: default for {key} is not str_list", def.id)).into()),
    }
}

pub(super) fn apply(
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    card: &str,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    check_card(card, values).map_err(|e| e.at_change(at))?;
    let def: &BehaviorCardDef = find(card).ok_or_else(|| Refusal::new(Kind::NoCard, format!("unknown behavior card {card}")).at_change(at).at_card(card))?;
    match def.id {
        "attack_chain" => chains::apply(base_pack, rf, n, st, at, values),
        "feint" => feints::apply(base_pack, rf, n, st, at, values),
        "spin_attack" => spin::apply(base_pack, rf, n, st, at, values),
        "projectile_attack" => projectile::apply(base_pack, rf, n, st, at, values),
        "weapon_vfx" => weapon_vfx::apply(base_pack, rf, n, st, at, values),
        "anubis_volley" => anubis::apply(base_pack, n, st, at, values),
        "skulltula_fake_retreat" => skulltula::apply(base_pack, n, st, at, values),
        "skulltula_web_slam" => skulltula::apply_web_slam(base_pack, n, st, at, values),
        "back_walk" => back_walk::apply(base_pack, rf, n, st, at, values),
        "anubis_rites" => anubis::apply_rites(base_pack, rf, n, st, at, values),
        "retreat_on_hit" => retreat::apply(base_pack, rf, n, st, at, values),
        "creep_attack" => creep::apply(base_pack, rf, n, st, at, values),
        "gohma_claw_windup" | "gohma_eye_beam" | "gohma_ceiling_wait" => {
            let refuse = |why: &str| Refusal::new(Kind::BadValue, why.to_string()).at_change(at).at_card(card);
            if n.base != gohma::BASE {
                return Err(refuse("This move requires Queen Gohma as the base enemy").into());
            }
            if card == "gohma_eye_beam" && !st.actor_refs.contains_key("ShooterRef") {
                return Err(refuse("Attach the Beamos shooter before Gohma Eye Beam").into());
            }
            let frames = |key: &str| -> Result<f32, Fail> {
                let v: f32 = param_f32(def, values, key, at)?;
                if !v.is_finite() || v < 1.0 {
                    return Err(refuse(&format!("{key} must be at least one frame")).into());
                }
                Ok(v)
            };
            let path: &str = if card == "gohma_ceiling_wait" { gohma::CIRCLE_SUMMON_OWN } else { gohma::BASIC_ATTACK_OWN };
            let dst: String = st.ensure_ainb(base_pack, n, path)?;
            let (_, graph): &mut (String, Ainb) = st.ainbs.get_mut(path).ok_or(E::Format("Missing Gohma attack graph"))?;
            match card {
                "gohma_claw_windup" => gohma::claw(graph, frames("windup")?)?,
                "gohma_eye_beam" => {
                    let burst: f32 = frames("burst")?;
                    let beam: &mut super::ExtraPack = st.extra_packs.iter_mut().rev().find(|p| p.donor.as_deref() == Some(gohma::BEAM_BASE))
                        .ok_or_else(|| refuse("Gohma Eye Beam requires a BeamosBeam projectile"))?;
                    gohma::eye_beam(graph, frames("charge")?, burst)?;
                    gohma::sweep(&mut beam.entries, &beam.actor, burst)?;
                }
                _ => gohma::circle_summon(graph, frames("wait")?)?,
            }
            st.repoint_ainb(base_pack, n, path, &dst, &mut BS::new())
        }
        "slope_alignment" => apply_slope_alignment(def, base_pack, rf, n, st, at, values),
        "ignore_indoor_check" => apply_ignore_indoor_check(def, base_pack, n, st, at, values, notes),
        "omni_perception" => apply_omni_perception(def, base_pack, n, st, at, values),
        "ground_ray_length" => apply_ground_ray_length(def, base_pack, n, st, at, values),
        "bubble_flight" => apply_bubble_flight(def, base_pack, n, st, at, values),
        "idle_wander_roam" => apply_idle_wander_roam(def, base_pack, n, st, at, values),
        "bubble_free_flight_ai" => apply_bubble_free_flight_ai(def, base_pack, rf, n, st, at, values),
        "knight_wake" => apply_knight_wake(def, base_pack, n, st, at, values),
        "system_range_perception" => apply_system_range_perception(def, base_pack, n, st, at, values),
        "sight_cone" => apply_sight_cone(def, base_pack, n, st, at, values),
        "beamos_statue_sleep" => apply_beamos_statue_sleep(def, base_pack, rf, n, st, at, values),
        "harmless_attack" => apply_harmless_attack(def, base_pack, n, st, at, values),
        "restraint_grip" => apply_restraint_grip(def, base_pack, n, st, at, values),
        "stationary_movement" => apply_stationary_movement(def, base_pack, n, st, at, values, notes),
        "quiet_bgm" => apply_quiet_bgm(def, base_pack, n, st, at, values, notes),
        "shield_storage_ai" => apply_shield_storage_ai(def, base_pack, n, st, at, values),
        "perception_tuning" => apply_perception_tuning(def, base_pack, n, st, at, values),
        "free_roam_home" => apply_free_roam_home(def, base_pack, n, st, at, values),
        "detach_room_anchor" => apply_detach_room_anchor(def, base_pack, rf, n, st, at, values, notes),
        "ignore_dungeon_room_check" => apply_ignore_dungeon_room_check(def, base_pack, rf, n, st, at, values, notes),
        "stay_awake_daytime" => apply_stay_awake_daytime(def, base_pack, n, st, at, values),
        "skip_flock_despawn" => apply_skip_flock_despawn(def, base_pack, rf, n, st, at, values),
        "skull_kid_stay_in_fight" => apply_skull_kid_stay_in_fight(def, base_pack, n, st, at, values),
        "bypass_territory_gate" => apply_bypass_territory_gate(def, base_pack, n, st, at, values),
        "prevent_hand_merge" => apply_prevent_hand_merge(def, base_pack, n, st, at, values, notes),
        "wallmaster_free_roam" => apply_wallmaster_free_roam(def, base_pack, n, st, at, values),
        "poe_wake_unlinked" => poe::apply_poe_wake_unlinked(def, base_pack, rf, n, st, at, values),
        "poe_stay_in_fight" => poe::apply_poe_stay_in_fight(def, base_pack, rf, n, st, at, values),
        "poe_meg_target_refresh" => poe::apply_poe_meg_target_refresh(def, base_pack, rf, n, st, at, values),
        "poe_visible_no_despawn" => poe::apply_poe_visible_no_despawn(def, base_pack, rf, n, st, at, values),
        "poe_big_free_roam" => poe::apply_poe_big_free_roam(def, base_pack, rf, n, st, at, values),
        "poe_strip_death_drops" => poe::apply_poe_strip_death_drops(def, base_pack, rf, n, st, at, values),
        "charge_stop_distance" => combat::apply_charge_stop_distance(def, base_pack, n, st, at, values),
        "ignore_sand_surface_check" => combat::apply_ignore_sand_surface_check(def, base_pack, rf, n, st, at, values, notes),
        "leever_chase_fix" => combat::apply_leever_chase_fix(def, base_pack, rf, n, st, at, values),
        "gerudo_open_battle" => combat::apply_gerudo_open_battle(def, base_pack, n, st, at, values),
        "custom_ground_drop" => combat::apply_custom_ground_drop(def, base_pack, rf, n, st, at, values),
        "anubis_home_symmetry" => miniboss::apply_anubis_home_symmetry(def, base_pack, n, st, at, values),
        "reroute_brain" => miniboss::apply_reroute_brain(def, base_pack, n, st, at, values),
        "skip_intro_wait" => miniboss::apply_skip_intro_wait(def, base_pack, n, st, at, values),
        "orbit_home_center" => miniboss::apply_orbit_home_center(def, base_pack, rf, n, st, at, values),
        "boss_clone_roam" => advanced::apply_boss_clone_roam(def, base_pack, n, st, at, values),
        "custom_death_flee_drop" => advanced::apply_custom_death_flee_drop(def, base_pack, n, st, at, values),
        "hp_tier_growth" => advanced::apply_hp_tier_growth(def, base_pack, n, st, at, values),
        "discover_intro_heal" => advanced::apply_discover_intro_heal(def, base_pack, n, st, at, values),
        "hp_tier_jump_scaling" => advanced::apply_hp_tier_jump_scaling(def, base_pack, n, st, at, values),
        "kamikaze_detonate" => advanced::apply_kamikaze_detonate(def, base_pack, rf, n, st, at, values),
        "retarget_npc_model" => advanced::apply_retarget_npc_model(def, base_pack, n, st, at, values),
        "vulnerable_enemy_vitals" => advanced::apply_vulnerable_enemy_vitals(def, base_pack, n, st, at, values),
        "phantom_hand_ambush" => advanced::apply_phantom_hand_ambush(def, base_pack, n, st, at, values),
        "homing_missile_mimic" => advanced::apply_homing_missile_mimic(def, base_pack, rf, n, st, at, values),
        "shockwave_hitbox" => combat::apply_shockwave_hitbox(def, base_pack, rf, n, st, at, values),
        "can_hurt_other_enemies" => combat::apply_can_hurt_other_enemies(def, base_pack, rf, n, st, at, values),
        "attack_element" => combat::apply_attack_element(def, base_pack, n, st, at, values),
        "fire_breath_clearance" => combat::apply_fire_breath_clearance(def, base_pack, n, st, at, values),
        "attach_shooter_projectile" => combat::apply_attach_shooter_projectile(def, base_pack, rf, n, st, at, values),
        "shooter_move" => combat::apply_shooter_move(def, base_pack, rf, n, st, at, values),
        "shield_bash" => combat::apply_shield_bash(def, base_pack, rf, n, st, at, values),
        "gamedata_int_gte" => combat::apply_gamedata_int_gte(def, base_pack, n, st, at, values),
        "handed_swings" => combat::apply_handed_swings(def, base_pack, n, st, at, values),
        "attack_permission_limit" => combat::apply_attack_permission_limit(def, base_pack, n, st, at, values),
        "wall_orbit_reversal" => miniboss::apply_wall_orbit_reversal(def, base_pack, n, st, at, values),
        "donut_orbit" => miniboss::apply_donut_orbit(def, base_pack, n, st, at, values),
        "damage_guard_tuning" => miniboss::apply_damage_guard_tuning(def, base_pack, rf, n, st, at, values),
        "skullwalltula_floor_mode" => combat::apply_skullwalltula_floor_mode(def, base_pack, rf, n, st, at, values),
        "tailpasaran_land_mode" => apply_tailpasaran_land_mode(def, base_pack, n, st, at, values),
        "land_battle_stance" => combat::apply_land_battle_stance(def, base_pack, n, st, at, values),
        other => Err(Refusal::new(Kind::NoCard, format!("unknown behavior card {other}")).at_change(at).at_card(other).into()),
    }
}

fn slope_file(enemy: &str) -> String {
    format!("Game/FittingModelToSlopeParam/{enemy}.game__component__FittingModelToSlopeParam.bgyml")
}

fn apply_slope_alignment(def: &BehaviorCardDef, base_pack: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let max_pitch_deg: f32 = param_f32(def, values, "max_pitch_deg", at)?;
    let max_roll_deg: f32 = param_f32(def, values, "max_roll_deg", at)?;
    let lerp_ratio: f32 = param_f32(def, values, "lerp_ratio", at)?;
    let ray_len: f32 = param_f32(def, values, "ray_len", at)?;
    let ray_y_offset: f32 = param_f32(def, values, "ray_y_offset", at)?;
    let bone_name: String = param_str(def, values, "bone_name", at)?;
    let allow_stranding: bool = param_bool(def, values, "allow_stranding", at)?;
    let fitting_method: i32 = param_s32(def, values, "fitting_method", at)?;
    let front_left_bone: String = param_str(def, values, "front_left_bone", at)?;
    let front_right_bone: String = param_str(def, values, "front_right_bone", at)?;
    let back_left_bone: String = param_str(def, values, "back_left_bone", at)?;
    let back_right_bone: String = param_str(def, values, "back_right_bone", at)?;
    let cct_height_step: f32 = param_f32(def, values, "cct_height_step", at)?;
    let bones: [(&str, String); 4] = [
        ("BackLeftBoneName", back_left_bone),
        ("BackRightBoneName", back_right_bone),
        ("FrontLeftBoneName", front_left_bone),
        ("FrontRightBoneName", front_right_bone),
    ];
    let set_bones: usize = bones.iter().filter(|(_, v)| !v.is_empty()).count();
    let has_method: bool = fitting_method != 0;
    if (set_bones != 0 && set_bones != 4) || (has_method != (set_bones == 4)) {
        return Err(Refusal::new(
            Kind::BadValue,
            "slope_alignment requires fitting_method and all four foot bones together, or none",
        )
        .at_change(at)
        .at_card(def.id)
        .into());
    }
    if cct_height_step < 0.0 {
        return Err(Refusal::new(
            Kind::BadValue,
            format!("slope_alignment.cct_height_step must be >= 0, got {cct_height_step}"),
        )
        .at_change(at)
        .at_card(def.id)
        .into());
    }
    if !base_pack.iter().any(|e| e.name.ends_with(SLOPE_EXT)) {
        let donor: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(SLOPE_DONOR))?)?;
        let dlen: usize = donor
            .iter()
            .find(|e| e.name == SLOPE_DONOR_FILE)
            .ok_or_else(|| E::Msg(format!("slope_alignment: {SLOPE_DONOR} has no {SLOPE_DONOR_FILE}")))?
            .data
            .len();
        st.add_peer(SLOPE_DONOR_FILE.to_string(), dlen);
    }
    let mut fields: Vec<(String, Nd)> = vec![
        ("ApplyToPitch".to_string(), Nd::Bool(true)),
        ("ApplyToRoll".to_string(), Nd::Bool(true)),
        ("IsAllowStranding".to_string(), Nd::Bool(allow_stranding)),
        ("IsDefaultEnable".to_string(), Nd::Bool(true)),
        ("IsDisableInEvent".to_string(), Nd::Bool(true)),
        ("LerpRatioUntilFit".to_string(), Nd::F32(lerp_ratio)),
        ("MaxPitchDegree".to_string(), Nd::F32(max_pitch_deg)),
        ("MaxRollDegree".to_string(), Nd::F32(max_roll_deg)),
        ("RayCastBoneName".to_string(), Nd::Str(bone_name)),
        ("RayCastLength".to_string(), Nd::F32(ray_len)),
        ("RayCastStartPosYOffset".to_string(), Nd::F32(ray_y_offset)),
    ];
    if has_method {
        fields.push(("FittingMethod".to_string(), Nd::U32(fitting_method as u32)));
        for (k, v) in bones {
            fields.push((k.to_string(), Nd::Str(v)));
        }
    }
    fields.sort_by(|a, b| a.0.cmp(&b.0));
    let y: By = By { root: Nd::Map(fields), version: 7, big: false };
    let sf: String = slope_file(&n.enemy);
    st.bymls.insert(sf.clone(), (sf.clone(), y));
    st.set_actor_ref(SLOPE_REF, &sf);
    if cct_height_step > 0.0 {
        let actor: String = pk::actor_file(&n.base);
        let phys_src: String = refd_opt(base_pack, &actor, &format!("Components/{PHYSICS_REF}"))
            .ok_or_else(|| E::Msg(format!("slope_alignment: {} has no {PHYSICS_REF}", n.base)))?;
        let mut phys_by: By = By::parse(&find_entry(base_pack, &phys_src)?.data)?;
        let ctrl_work: &str = phys_by
            .root
            .get("ControllerSetPath")
            .and_then(Nd::as_str)
            .ok_or_else(|| E::Msg(format!("slope_alignment: {phys_src} has no ControllerSetPath")))?;
        let ctrl_src: String = super::unwork(ctrl_work)
            .ok_or_else(|| E::Msg(format!("slope_alignment: bad ControllerSetPath {ctrl_work}")))?;
        let mut ctrl_by: By = By::parse(&find_entry(base_pack, &ctrl_src)?.data)?;
        let shapes: &mut Vec<Nd> = ctrl_by
            .root
            .get_mut("ShapeNamePathAry")
            .and_then(Nd::as_arr_mut)
            .ok_or_else(|| E::Msg(format!("slope_alignment: {ctrl_src} has no ShapeNamePathAry")))?;
        let standing: &mut Nd = shapes
            .iter_mut()
            .find(|s| s.get("Name").and_then(Nd::as_str) == Some("Standing"))
            .ok_or_else(|| E::Msg(format!("slope_alignment: {ctrl_src} has no Standing shape")))?;
        let shape_work: &str = standing
            .get("FilePath")
            .and_then(Nd::as_str)
            .ok_or_else(|| E::Msg(format!("slope_alignment: Standing shape in {ctrl_src} has no FilePath")))?;
        let shape_src: String = super::unwork(shape_work)
            .ok_or_else(|| E::Msg(format!("slope_alignment: bad Standing FilePath {shape_work}")))?;
        let mut shape_by: By = By::parse(&find_entry(base_pack, &shape_src)?.data)?;
        let prisms: &mut Vec<Nd> = shape_by
            .root
            .get_mut("Prism")
            .and_then(Nd::as_arr_mut)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| E::Msg(format!("slope_alignment: {shape_src} has no Prism")))?;
        if let Some(Nd::F32(shoulder)) = prisms[0].get("HeightShoulder") {
            if cct_height_step >= *shoulder {
                return Err(Refusal::new(
                    Kind::BadValue,
                    format!("slope_alignment.cct_height_step {cct_height_step} must be < HeightShoulder {shoulder}"),
                )
                .at_change(at)
                .at_card(def.id)
                .into());
            }
        }
        prisms[0].set("HeightStep", Nd::F32(cct_height_step));
        let shape_dst: String = format!("Phive/ShapeParam/{}.phive__ShapeParam.bgyml", n.enemy);
        standing.set("FilePath", Nd::Str(pk::work(&shape_dst)));
        st.bymls.insert(shape_src, (shape_dst, shape_by));
        let ctrl_dst: String = format!("Phive/ControllerSetParam/{}.phive__ControllerSetParam.bgyml", n.enemy);
        phys_by.root.set("ControllerSetPath", Nd::Str(pk::work(&ctrl_dst)));
        st.bymls.insert(ctrl_src, (ctrl_dst, ctrl_by));
        let phys_dst: String = format!("Component/Physics/{}.engine__component__PhysicsParam.bgyml", n.enemy);
        st.bymls.insert(phys_src, (phys_dst.clone(), phys_by));
        st.set_actor_ref(PHYSICS_REF, &phys_dst);
    }
    Ok(())
}

fn indoor_readers(a: &Ainb) -> Vec<(usize, String)> {
    let queries: Vec<usize> = a.find_els(INDOOR_QUERY);
    if queries.is_empty() {
        return Vec::new();
    }
    let mut cut: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else {
                continue;
            };
            if queries.iter().any(|&q| x.src == q as i16) {
                cut.push((i, a.s(x.name).to_string()));
            }
        }
    }
    cut
}

fn apply_ignore_indoor_check(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    let enabled: bool = param_bool(def, values, "enabled", at)?;
    if !enabled {
        notes.push(Note { change: at, text: "ignore_indoor_check is disabled, nothing changed".to_string() });
        return Ok(());
    }
    let hits: Vec<String> = base_pack
        .iter()
        .filter(|e| e.name.ends_with(".ainb"))
        .filter(|e| e.data.windows(INDOOR_QUERY.len()).any(|w| w == INDOOR_QUERY.as_bytes()))
        .map(|e| e.name.clone())
        .collect();
    let mut touched: usize = 0;
    for old_path in hits {
        let has_readers: bool = if let Some((_, a)) = st.ainbs.get(&old_path) {
            !indoor_readers(a).is_empty()
        } else {
            let Some(e) = base_pack.iter().find(|e| e.name == old_path) else {
                continue;
            };
            let a: Ainb = Ainb::parse(&e.data)?;
            !indoor_readers(&a).is_empty()
        };
        if !has_readers {
            continue;
        }
        let new_path: String = st.ensure_ainb(base_pack, n, &old_path)?;
        if let Some((_, a)) = st.ainbs.get_mut(&old_path) {
            let cut: Vec<(usize, String)> = indoor_readers(a);
            for (el, name) in &cut {
                a.force_bool(*el, name, false)?;
            }
        }
        st.repoint_ainb(base_pack, n, &old_path, &new_path, &mut BS::new())?;
        touched += 1;
    }
    if touched == 0 {
        notes.push(Note { change: at, text: format!("ignore_indoor_check: {} has no QueryTargetIsIndoor readers, nothing changed", n.base) });
    }
    Ok(())
}

fn patch_sight_node(sight: &mut Nd, angle: f32, range: f32, track: f32, vert_close_min: f32, vert_min: f32) {
    sight.set("DiscoverAngle", Nd::F32(angle));
    sight.set("DiscoverHorizontalRange", Nd::F32(range));
    sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(vert_close_min));
    sight.set("DiscoverVerticalRangeMin", Nd::F32(vert_min));
    sight.set("TrackHorizontalRange", Nd::F32(track));
}

fn apply_omni_perception(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let discover_angle: f32 = param_f32(def, values, "discover_angle", at)?;
    let discover_range: f32 = param_f32(def, values, "discover_range", at)?;
    let sub_discover_range: f32 = param_f32(def, values, "sub_discover_range", at)?;
    let track_range: f32 = param_f32(def, values, "track_range", at)?;
    let vert_close_min: f32 = param_f32(def, values, "vert_close_min", at)?;
    let vert_min: f32 = param_f32(def, values, "vert_min", at)?;
    let intuition_range: f32 = param_f32(def, values, "intuition_range", at)?;
    let use_intuition: bool = param_bool(def, values, "use_intuition", at)?;
    let ignore_forbid_area: bool = param_bool(def, values, "ignore_forbid_area", at)?;
    let default_filter: String = param_str(def, values, "default_filter", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, SIGHT, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("omni_perception: perception file missing"))?;
    let Nd::Map(ref mut root) = by.root else {
        return Err(E::Format("omni_perception: perception root is not a map").into());
    };
    let sight: &mut Nd = root
        .iter_mut()
        .find(|e| e.0 == "SightParam")
        .map(|e| &mut e.1)
        .ok_or(E::Format("omni_perception: perception has no SightParam"))?;
    patch_sight_node(sight, discover_angle, discover_range, track_range, vert_close_min, vert_min);
    let mut sub_sight: Nd = sight.clone();
    patch_sight_node(&mut sub_sight, discover_angle, sub_discover_range, track_range, vert_close_min, vert_min);
    if let Some(custom) = root.iter_mut().find(|e| e.0 == "CustomSightParam").map(|e| &mut e.1) {
        match custom.get_mut("Sub") {
            Some(existing) => patch_sight_node(existing, discover_angle, sub_discover_range, track_range, vert_close_min, vert_min),
            None => {
                custom.set("Sub", sub_sight);
            }
        }
    }
    if let Some(intui) = root.iter_mut().find(|e| e.0 == "IntuitionParam").map(|e| &mut e.1) {
        intui.set("Range", Nd::F32(intuition_range));
        intui.set("TrackRange", Nd::F32(intuition_range));
    }
    if !default_filter.is_empty() {
        by.root.set("DefaultFilter", Nd::Str(default_filter));
    }
    if ignore_forbid_area {
        by.root.set("DisableIfInsideEnemyForbidArea", Nd::Bool(false));
        by.root.set("NoReceiveEmitInEnemyForbidArea", Nd::Bool(false));
    }
    by.root.set("UseIntuition", Nd::Bool(use_intuition));
    Ok(())
}

fn apply_ground_ray_length(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let length: f32 = param_f32(def, values, "length", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, PERIMETER, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("ground_ray_length: perimeter file missing"))?;
    let det: &mut Nd = by.root.get_mut("DetectorList").ok_or(E::Format("ground_ray_length: perimeter has no DetectorList"))?;
    let ground: &mut Nd = det.get_mut("game__pa__DetectorParamGround").ok_or(E::Format("ground_ray_length: perimeter has no ground detector"))?;
    let Nd::Arr(checks) = ground.get_mut("GroundCheckParams").ok_or(E::Format("ground_ray_length: ground detector has no GroundCheckParams"))? else {
        return Err(E::Format("ground_ray_length: GroundCheckParams is not an array").into());
    };
    let ray: &mut Nd = checks
        .iter_mut()
        .find(|c| c.get("$type") == Some(&Nd::Str("game__pa__DetectorCheckParamGroundRayCast".to_string())))
        .ok_or(E::Format("ground_ray_length: perimeter has no GroundRayCast check"))?;
    ray.set("GroundCheckLength", Nd::F32(length));
    let ofs: &mut Nd = ray.get_mut("RayCastEndOffset").ok_or(E::Format("ground_ray_length: GroundRayCast has no RayCastEndOffset"))?;
    ofs.set("Y", Nd::F32(-length));
    Ok(())
}

fn bubble_file(enemy: &str) -> String {
    format!("Game/Bubble/{enemy}.game__enemy__Bubble.bgyml")
}

fn apply_bubble_flight(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let float_height: f32 = param_f32(def, values, "float_height", at)?;
    let wander_approach_dist: f32 = param_f32(def, values, "wander_approach_dist", at)?;
    let escape_time: f32 = param_f32(def, values, "escape_time", at)?;
    let with_move_circle: bool = param_bool(def, values, "with_move_circle", at)?;
    let floating_chase_speed: f32 = param_f32(def, values, "floating_chase_speed", at)?;
    let move_circle_radius: f32 = param_f32(def, values, "move_circle_radius", at)?;
    let move_rot_angle: f32 = param_f32(def, values, "move_rot_angle", at)?;
    let gpt: String = st
        .ensure_gpt(base_pack, n)?
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no GameParameterTable for bubble_flight", n.base)).at_change(at).at_card(def.id))?;
    let old: String = refd_opt(base_pack, &gpt, "Components/BubbleBaseParam")
        .or_else(|| base_pack.iter().any(|e| e.name == SRC_BASE_BUBBLE).then(|| SRC_BASE_BUBBLE.to_string()))
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no BubbleBaseParam", n.base)).at_change(at).at_card(def.id))?;
    let dst: String = bubble_file(&n.enemy);
    let np: String = st.ensure_byml(base_pack, &old, dst)?;
    if let Some((_, by)) = st.bymls.get_mut(&old) {
        by.root.set("$parent", Nd::Str(pk::work(SRC_BASE_BUBBLE)));
        by.root.set("FloatHeight", Nd::F32(float_height));
        by.root.set("WanderApproachDistance", Nd::F32(wander_approach_dist));
        by.root.set("EscapeTime", Nd::F32(escape_time));
        if with_move_circle {
            by.root.set("FloatingMoveTargetPosChaseSpeed", Nd::F32(floating_chase_speed));
            by.root.set("MoveCircleRadius", Nd::F32(move_circle_radius));
            by.root.set("MoveTargetDirRotMaxAngle", Nd::F32(move_rot_angle));
            by.root.set("MoveTargetDirRotMinAngle", Nd::F32(move_rot_angle));
        }
    }
    if let Some((_, gby)) = st.bymls.get_mut(&gpt) {
        if gby.root.get("Components").is_none() {
            gby.root.set("Components", Nd::Map(Vec::new()));
        }
        if let Some(comps) = gby.root.get_mut("Components") {
            comps.set("BubbleBaseParam", Nd::Str(format!("?{np}")));
        }
    }
    Ok(())
}

fn apply_idle_wander_roam(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let idle_brain_verb: i32 = param_s32(def, values, "idle_brain_verb", at)?;
    let direction_angle_attack: bool = param_bool(def, values, "direction_angle_attack", at)?;
    let enable_out_room_home_pos: bool = param_bool(def, values, "enable_out_room_home_pos", at)?;
    let return_home_too_far_dist: f32 = param_f32(def, values, "return_home_too_far_dist", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, ENEMY_COMMON, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("idle_wander_roam: EnemyCommonParam missing"))?;
    by.root.set("SelectIdleBrainVerbDefault", Nd::U32(idle_brain_verb as u32));
    by.root.set("IsDirectionAngleAttackDirection", Nd::Bool(direction_angle_attack));
    by.root.set("IsEnableOutRoomHomePos", Nd::Bool(enable_out_room_home_pos));
    by.root.set("ReturnToHomeTooFarDistance", Nd::F32(return_home_too_far_dist));
    Ok(())
}

fn rewrite_prop_cmd(a: &mut Ainb, el_name: &str, from_cmd: &str, to_cmd: &str, what: &str) -> Result<(), Fail> {
    let mut hit: usize = 0;
    for i in a.find_els(el_name) {
        if a.prop_str(i, AS_CMD) == Some(from_cmd) {
            a.set_prop_str(i, AS_CMD, to_cmd)?;
            if el_name == AS_PLAY && (to_cmd == "Walk" || to_cmd == "Run") {
                a.set_prop_bool(i, "BusyUntilFinished", false)?;
            }
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("bubble_free_flight_ai: {what} lacks {el_name} {from_cmd}")).into());
    }
    Ok(())
}

fn rewrite_in_cmd(a: &mut Ainb, el_name: &str, from_cmd: &str, to_cmd: &str, what: &str) -> Result<(), Fail> {
    let mut hit: usize = 0;
    for i in a.find_els(el_name) {
        if a.in_str(i, AS_CMD) == Some(from_cmd) {
            let g: usize = a.find_in(i, STR_KIND, AS_CMD).ok_or_else(|| E::Msg(format!("bubble_free_flight_ai: {what} {el_name} lacks {AS_CMD} input")))?;
            let off: u32 = a.pool.add(to_cmd);
            a.set_in_val(STR_KIND, g, &off.to_le_bytes())?;
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("bubble_free_flight_ai: {what} lacks {el_name} {from_cmd}")).into());
    }
    Ok(())
}

fn repoint_mod_ref(a: &mut Ainb, old: &str, new: &str, what: &str) -> Result<Vec<usize>, Fail> {
    let at: Vec<usize> = a.find_els(stem(old));
    if at.is_empty() {
        return Err(E::Msg(format!("bubble_free_flight_ai: {what} lacks {}", stem(old))).into());
    }
    for i in &at {
        rename(a, *i, stem(new));
    }
    repoint(a, file(old), file(new))?;
    Ok(at)
}

fn set_forbid_frames(by: &mut By, succ: f32, fail: f32, what: &str) -> Result<(), Fail> {
    let Nd::Arr(seqs) = by.root.get_mut("ActionSeqs").ok_or_else(|| E::Msg(format!("bubble_free_flight_ai: {what} has no ActionSeqs")))? else {
        return Err(E::Msg(format!("bubble_free_flight_ai: {what} ActionSeqs is not an array")).into());
    };
    for s in seqs.iter_mut() {
        s.set("SuccessForbidFrames", Nd::F32(succ));
        s.set("FailureForbidFrames", Nd::F32(fail));
    }
    Ok(())
}

fn apply_bubble_free_flight_ai(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let chance_time: f32 = param_f32(def, values, "chance_time", at)?;
    let success_forbid: f32 = param_f32(def, values, "success_forbid_frames", at)?;
    let failure_forbid: f32 = param_f32(def, values, "failure_forbid_frames", at)?;
    let walk_cmd: String = param_str(def, values, "walk_cmd", at)?;
    let run_cmd: String = param_str(def, values, "run_cmd", at)?;
    let swap_physics_cct: bool = param_bool(def, values, "swap_physics_cct", at)?;
    let add_volume_stats: bool = param_bool(def, values, "add_volume_stats", at)?;

    let mut extra: Vec<Entry> = Vec::new();
    for src in [WHITE_BASE, BLUE_BASE] {
        for e in sarc::parse(&rf.read_zs(&pk::pack_of(src))?)? {
            if !extra.iter().any(|x| x.name == e.name) {
                extra.push(e);
            }
        }
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    for e in extra.iter().chain(global.iter()) {
        st.add_peer(e.name.clone(), e.data.len());
    }

    for p in [WHITE_WANDER_AIN, BLUE_BOMB_COND] {
        let e: &Entry = find_entry(&extra, p)?;
        st.add_raw(e.name.clone(), e.data.clone());
    }
    if add_volume_stats {
        let e: &Entry = find_entry(&extra, SRC_VOL_STATS)?;
        st.add_raw(e.name.clone(), e.data.clone());
        st.set_actor_ref(VOL_STATS_REF, SRC_VOL_STATS);
    }

    let short: &str = n.enemy.strip_prefix("Enemy_C_").unwrap_or(&n.enemy);
    let basic_dst: String = format!("AI/{short}.action.basicattack.module.ainb");
    let fly_dst: String = format!("AI/{short}.action.fly.module.ainb");
    let hop_dst: String = format!("AI/{short}.action.HopMove.module.ainb");
    let hover_dst: String = format!("AI/{short}.action.hoverwait.module.ainb");
    let repelled_dst: String = format!("AI/{short}.action.interruptrepelled.module.ainb");
    let smdmg_dst: String = format!("AI/{short}.action.interrutptsmalldamage.module.ainb");
    let land_dst: String = format!("AI/{}_LandBattle.actionseq.root.ainb", n.enemy);
    let action_dst: String = format!("AI/{}.action.root.ainb", n.enemy);
    let land_ain: String = format!("Work/AI/Root/Enemy/{}_LandBattle.actionseq.root.ain", n.enemy);
    let action_ain: String = format!("Work/AI/Root/Enemy/{}.action.root.ain", n.enemy);

    let mut basic_a: Ainb = Ainb::parse(&find_entry(base_pack, BASIC_ATTACK_MOD)?.data)?;
    rewrite_prop_cmd(&mut basic_a, AS_PLAY, "Attack_St", &run_cmd, &basic_dst)?;
    rewrite_prop_cmd(&mut basic_a, ONE_SHOT_AS, "Attack", &run_cmd, &basic_dst)?;
    repoint_mod_ref(&mut basic_a, REPELLED_MOD, &repelled_dst, &basic_dst)?;
    st.ainbs.insert(BASIC_ATTACK_MOD.to_string(), (basic_dst.clone(), basic_a));

    let mut fly_a: Ainb = Ainb::parse(&find_entry(base_pack, FLY_MOD)?.data)?;
    rewrite_prop_cmd(&mut fly_a, AS_PLAY, "AppearOneTime", &walk_cmd, &fly_dst)?;
    for i in fly_a.find_els(AS_PLAY) {
        if fly_a.prop_str(i, AS_CMD) == Some(walk_cmd.as_str()) {
            fly_a.set_prop_bool(i, "BusyUntilFinished", false)?;
        }
    }
    rewrite_in_cmd(&mut fly_a, AS_QUERY, "Attack", &run_cmd, &fly_dst)?;
    st.ainbs.insert(FLY_MOD.to_string(), (fly_dst.clone(), fly_a));

    let mut hop_a: Ainb = Ainb::parse(&find_entry(base_pack, HOP_MOVE_MOD)?.data)?;
    rewrite_prop_cmd(&mut hop_a, ONE_SHOT_AS, "Escape", &walk_cmd, &hop_dst)?;
    rewrite_prop_cmd(&mut hop_a, AS_PLAY, "Escape_Ed", &walk_cmd, &hop_dst)?;
    st.ainbs.insert(HOP_MOVE_MOD.to_string(), (hop_dst.clone(), hop_a));

    let mut hover_a: Ainb = Ainb::parse(&find_entry(base_pack, HOVER_WAIT_MOD)?.data)?;
    rewrite_prop_cmd(&mut hover_a, ONE_SHOT_AS, "Move", &walk_cmd, &hover_dst)?;
    st.ainbs.insert(HOVER_WAIT_MOD.to_string(), (hover_dst.clone(), hover_a));

    let mut rep_a: Ainb = Ainb::parse(&find_entry(&global, REPELLED_MOD)?.data)?;
    rewrite_prop_cmd(&mut rep_a, ONE_SHOT_AS, "Escape", &walk_cmd, &repelled_dst)?;
    rewrite_prop_cmd(&mut rep_a, AS_PLAY, "Escape_Ed", &walk_cmd, &repelled_dst)?;
    rewrite_prop_cmd(&mut rep_a, AS_PLAY, "Miss_St", &walk_cmd, &repelled_dst)?;
    rewrite_prop_cmd(&mut rep_a, ONE_SHOT_AS, "Miss_Lp", &walk_cmd, &repelled_dst)?;
    st.ainbs.insert(REPELLED_MOD.to_string(), (repelled_dst.clone(), rep_a));

    let mut smd_a: Ainb = Ainb::parse(&find_entry(base_pack, SMALL_DMG_MOD)?.data)?;
    repoint_mod_ref(&mut smd_a, REPELLED_MOD, &repelled_dst, &smdmg_dst)?;
    st.ainbs.insert(SMALL_DMG_MOD.to_string(), (smdmg_dst.clone(), smd_a));

    let mut land_a: Ainb = Ainb::parse(&find_entry(&global, SRC_BLUE_LAND_AINB)?.data)?;
    rewrite_in_cmd(&mut land_a, AS_QUERY, "AppearOneTime", &walk_cmd, &land_dst)?;
    rewrite_in_cmd(&mut land_a, AS_QUERY, "Attack", &run_cmd, &land_dst)?;
    st.ainbs.insert(SRC_BLUE_LAND_AINB.to_string(), (land_dst.clone(), land_a));

    let mut act_a: Ainb = Ainb::parse(&find_entry(&global, SRC_BUBBLE_ACTION_AINB)?.data)?;
    rewrite_prop_cmd(&mut act_a, AS_PLAY, "Find", &walk_cmd, &action_dst)?;
    rewrite_prop_cmd(&mut act_a, STOP_PLAY_AS, "AppearOneTime", &walk_cmd, &action_dst)?;
    for i in act_a.find_els(STOP_PLAY_AS) {
        if act_a.prop_str(i, AS_CMD) == Some(walk_cmd.as_str()) {
            act_a.set_prop_bool(i, "BusyUntilFinish", false)?;
        }
    }
    rewrite_prop_cmd(&mut act_a, ONE_SHOT_AS, "Appear", &walk_cmd, &action_dst)?;
    for (old_m, new_m) in [
        (BASIC_ATTACK_MOD, basic_dst.as_str()),
        (FLY_MOD, fly_dst.as_str()),
        (HOP_MOVE_MOD, hop_dst.as_str()),
        (HOVER_WAIT_MOD, hover_dst.as_str()),
        (REPELLED_MOD, repelled_dst.as_str()),
        (SMALL_DMG_MOD, smdmg_dst.as_str()),
    ] {
        let hits: Vec<usize> = repoint_mod_ref(&mut act_a, old_m, new_m, &action_dst)?;
        if old_m == BASIC_ATTACK_MOD {
            for i in hits {
                act_a.set_prop_f32(i, "ChanceTime", chance_time)?;
            }
        }
    }
    st.ainbs.insert(SRC_BUBBLE_ACTION_AINB.to_string(), (action_dst, act_a));

    let mov_dst: String = format!("BSA/MovementParam/{}.game__bsa__MovementParam.bgyml", n.enemy);
    let mov_by: By = By::parse(&find_entry(&extra, SRC_WHITE_MOV)?.data)?;
    st.bymls.insert(SRC_WHITE_MOV.to_string(), (mov_dst.clone(), mov_by));
    if let Some(gpt) = st.ensure_gpt(base_pack, n)?
        && let Some((_, gby)) = st.bymls.get_mut(&gpt)
    {
        if gby.root.get("Components").is_none() {
            gby.root.set("Components", Nd::Map(Vec::new()));
        }
        if let Some(comps) = gby.root.get_mut("Components") {
            comps.set("MovementParam", Nd::Str(format!("?{mov_dst}")));
        }
    }

    let wander_asc_dst: String = format!("Game/BSA/ActionSeqContainer/{}_Wander.game__bsa__ActionSeqContainer.bgyml", n.enemy);
    let mut wander_by: By = By::parse(&find_entry(&extra, SRC_WHITE_WANDER_ASC)?.data)?;
    set_forbid_frames(&mut wander_by, success_forbid, failure_forbid, "Wander ActionSeqContainer")?;
    st.bymls.insert(SRC_WHITE_WANDER_ASC.to_string(), (wander_asc_dst.clone(), wander_by));

    let land_asc_dst: String = pk::land_asc_file(&n.enemy);
    let mut land_by: By = By::parse(&find_entry(&extra, SRC_WHITE_LAND_ASC)?.data)?;
    let Nd::Arr(seqs) = land_by.root.get_mut("ActionSeqs").ok_or(E::Format("bubble_free_flight_ai: LandBattle ActionSeqContainer has no ActionSeqs"))? else {
        return Err(E::Format("bubble_free_flight_ai: LandBattle ActionSeqs is not an array").into());
    };
    let mut hit: usize = 0;
    for s in seqs.iter_mut() {
        if s.get("AinPath").and_then(Nd::as_str) == Some(SRC_BLUE_LAND_AIN) {
            s.set("AinPath", Nd::Str(land_ain.clone()));
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Format("bubble_free_flight_ai: LandBattle ActionSeqs has no Blue LandBattle entry").into());
    }
    set_forbid_frames(&mut land_by, success_forbid, failure_forbid, "LandBattle ActionSeqContainer")?;
    st.bymls.insert(SRC_WHITE_LAND_ASC.to_string(), (land_asc_dst.clone(), land_by));

    let sched_key: String = st
        .ensure_sched(base_pack, n)?
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no SchedulerParam", n.base)).at_change(at).at_card(def.id))?;
    if let Some((_, sby)) = st.bymls.get_mut(&sched_key) {
        let Nd::Arr(verbs) = sby.root.get_mut("BrainVerbs").ok_or(E::Format("bubble_free_flight_ai: SchedulerParam has no BrainVerbs"))? else {
            return Err(E::Format("bubble_free_flight_ai: BrainVerbs is not an array").into());
        };
        let wander_work: String = pk::work(&wander_asc_dst);
        let wander: &mut Nd = verbs
            .iter_mut()
            .find(|v| verb_id(v) == Some(WANDER_VERB))
            .ok_or(E::Format("bubble_free_flight_ai: SchedulerParam has no Wander verb"))?;
        wander.set("ActionSeqContainer", Nd::Str(wander_work.clone()));
        let battle: &mut Nd = verbs
            .iter_mut()
            .find(|v| verb_id(v) == Some(BATTLE_VERB))
            .ok_or(E::Format("bubble_free_flight_ai: SchedulerParam has no LandBattle verb"))?;
        battle.set("ActionSeqContainer", Nd::Str(pk::work(&land_asc_dst)));
        let patrol: &mut Nd = verbs
            .iter_mut()
            .find(|v| verb_id(v) == Some(PATROL_VERB))
            .ok_or(E::Format("bubble_free_flight_ai: SchedulerParam has no Patrol verb"))?;
        patrol.set("ActionSeqContainer", Nd::Str(wander_work));
    }

    if let Some(bsa_key) = st.ensure_bsa(base_pack, n)?
        && let Some((_, bby)) = st.bymls.get_mut(&bsa_key)
    {
        bby.root.set("ActionSlotMainAin", Nd::Str(action_ain));
    }

    if swap_physics_cct {
        let cct_dst: String = format!("Phive/CharacterControllerParam/{}.phive__CharacterControllerParam.bgyml", n.enemy);
        let cct_by: By = By::parse(&find_entry(&extra, SRC_BLUE_CCT)?.data)?;
        st.bymls.insert(SRC_BLUE_CCT.to_string(), (cct_dst.clone(), cct_by));

        let ctrl_dst: String = format!("Phive/ControllerSetParam/{}.phive__ControllerSetParam.bgyml", n.enemy);
        let mut ctrl_by: By = By::parse(&find_entry(base_pack, SRC_CTRL_SET)?.data)?;
        ctrl_by.root.set("PathCharacterController", Nd::Str(pk::work(&cct_dst)));
        st.bymls.insert(SRC_CTRL_SET.to_string(), (ctrl_dst.clone(), ctrl_by));

        let phys_dst: String = format!("Component/Physics/{}.engine__component__PhysicsParam.bgyml", n.enemy);
        let mut phys_by: By = By::parse(&find_entry(base_pack, SRC_PHYSICS)?.data)?;
        phys_by.root.set("ControllerSetPath", Nd::Str(pk::work(&ctrl_dst)));
        st.bymls.insert(SRC_PHYSICS.to_string(), (phys_dst.clone(), phys_by));
        st.set_actor_ref(PHYSICS_REF, &phys_dst);
    }

    Ok(())
}

pub(super) fn wire_bb_table_prefer(base_pack: &[Entry], n: &Names, st: &mut State, prefer: Option<&str>, at: usize) -> Result<String, Fail> {
    if let Some(pref) = prefer
        && base_pack.iter().any(|e| e.name == pref)
    {
        let actor: String = pk::actor_file(&n.base);
        if let Some(info) = refd_opt(base_pack, &actor, &format!("Components/{BB_REF}")) {
            let mut tables: Vec<String> = Vec::new();
            collect_bb_info_tables(base_pack, &info, &mut tables, 0);
            if tables.iter().any(|t| t == pref) {
                let np: String = st.ensure_byml(base_pack, pref, n.new(pref))?;
                let info_np: String = st.ensure_byml(base_pack, &info, n.new(&info))?;
                if let Some((_, iby)) = st.bymls.get_mut(&info) {
                    let old_work: String = pk::work(pref);
                    let new_work: String = pk::work(&np);
                    if let Some(Nd::Arr(arr)) = iby.root.get_mut("BlackboardParamTables") {
                        let mut hit: bool = false;
                        for item in arr.iter_mut() {
                            if item.as_str() == Some(old_work.as_str()) {
                                *item = Nd::Str(new_work.clone());
                                hit = true;
                            }
                        }
                        if !hit {
                            arr.push(Nd::Str(new_work));
                        }
                    } else {
                        iby.root.set("BlackboardParamTables", Nd::Arr(vec![Nd::Str(new_work)]));
                    }
                }
                st.set_actor_ref(BB_REF, &info_np);
                return Ok(pref.to_string());
            }
        }
    }
    st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)
}

fn apply_knight_wake(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let key: String = param_str(def, values, "key", at)?;
    let mode_str: String = param_str(def, values, "mode", at)?;
    let radius: f32 = param_f32(def, values, "radius", at)?;
    let bone_name: String = param_str(def, values, "bone_name", at)?;
    let init_val: bool = param_bool(def, values, "init_val", at)?;
    let wake_mode: wake::Wake = match mode_str.as_str() {
        "awake" => wake::Wake::Awake,
        "seated_until_near" => wake::Wake::SeatedUntilNear,
        _ => {
            return Err(Refusal::new(Kind::BadValue, format!("behavior knight_wake.mode must be awake or seated_until_near, got {mode_str}"))
                .at_change(at)
                .at_card(def.id)
                .into());
        }
    };
    let sit_new: String = st.ensure_ainb(base_pack, n, wake::SIT)?;
    let already_sit: bool = st
        .ainbs
        .get(wake::SIT)
        .is_some_and(|(_, a)| a.find_els("QueryBlackboardGetBoolNoError").iter().any(|&q| a.prop_str(q, "BlackboardKey") == Some(key.as_str())));
    if !already_sit {
        let raw: Vec<u8> = st
            .ainbs
            .get(wake::SIT)
            .ok_or(E::Format("knight_wake: sit graph missing"))?
            .1
            .write()?;
        let patched: Vec<u8> = wake::patch_sit_params(&raw, &key, wake_mode, radius, &bone_name)?;
        if let Some((_, a)) = st.ainbs.get_mut(wake::SIT) {
            *a = Ainb::parse(&patched)?;
        }
    }
    st.repoint_ainb(base_pack, n, wake::SIT, &sit_new, &mut BS::new())?;

    let tbl_old: String = wire_bb_table_prefer(base_pack, n, st, Some(wake::TABLE), at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("knight_wake: blackboard table missing"))?;
    let list: &mut Vec<Nd> = by.root.get_mut(wake::BOOLS).and_then(Nd::as_arr_mut).ok_or(E::Format("knight_wake: blackboard table has no bool list"))?;
    if !list.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(key.as_str())) {
        list.push(backup::flag_row(&key, init_val));
    }
    Ok(())
}

const MIN_PERC_MODULE: &str = "Common.MinimumPerceptionSetTarget.module";
const CHECK_BY_SYSTEM: &str = "IsCheckTargetBySystem";

fn apply_system_range_perception(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let force_system_range: bool = param_bool(def, values, "force_system_range", at)?;
    let system_range: f32 = param_f32(def, values, "system_range", at)?;
    let use_sight: bool = param_bool(def, values, "use_sight", at)?;
    let sight_range: f32 = param_f32(def, values, "sight_range", at)?;
    let sight_angle: f32 = param_f32(def, values, "sight_angle", at)?;
    let check_by_system: bool = param_bool(def, values, "check_target_by_system", at)?;

    let old_perc: String = st.resolve_and_wire_data(base_pack, n, SIGHT, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old_perc).ok_or(E::Format("system_range_perception: perception file missing"))?;
    by.root.set("IsForceSystemRange", Nd::Bool(force_system_range));
    by.root.set("ForceSystemRange", Nd::F32(system_range));
    by.root.set("UseSight", Nd::Bool(use_sight));
    let sight: &mut Nd = by.root.get_mut("SightParam").ok_or(E::Format("system_range_perception: perception has no SightParam"))?;
    sight.set("DiscoverHorizontalRange", Nd::F32(sight_range));
    sight.set("DiscoverAngle", Nd::F32(sight_angle));

    let brain_old: String = resolve_graph(base_pack, n, &Graph::Brain(None)).map_err(|f| match f {
        Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
        other => other,
    })?;
    let brain_new: String = st.ensure_ainb(base_pack, n, &brain_old)?;
    if let Some((_, a)) = st.ainbs.get_mut(&brain_old) {
        let els: Vec<usize> = a.find_els(MIN_PERC_MODULE);
        let [i] = els.as_slice() else {
            return Err(E::Format("system_range_perception: brain does not hold Common.MinimumPerceptionSetTarget.module once").into());
        };
        a.set_prop_bool(*i, CHECK_BY_SYSTEM, check_by_system)?;
    }
    st.repoint_ainb(base_pack, n, &brain_old, &brain_new, &mut BS::new())?;
    Ok(())
}

fn apply_sight_cone(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let discover_range: f32 = param_f32(def, values, "discover_range", at)?;
    let discover_angle: f32 = param_f32(def, values, "discover_angle", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, SIGHT, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("sight_cone: perception file missing"))?;
    let sight: &mut Nd = by.root.get_mut("SightParam").ok_or(E::Format("sight_cone: perception has no SightParam"))?;
    for (k, v) in [("DiscoverHorizontalRange", discover_range), ("DiscoverAngle", discover_angle)] {
        if !matches!(sight.get(k), Some(Nd::F32(_))) || !sight.set(k, Nd::F32(v)) {
            return Err(E::Msg(format!("sight_cone: SightParam has no number {k}")).into());
        }
    }
    Ok(())
}

const BEAMOS_AI_FILE: &str = "AI/Enemy_Beamos.root.ainb";
const BEAMOS_NODE_DAMAGE: usize = 32;
const BEAMOS_NODE_RIGID_BODY: usize = 95;
const BEAMOS_NODE_STATE: usize = 15;
const BEAMOS_NODE_ACTIVE: usize = 3;
const BEAMOS_NODE_DIE: usize = 106;
const BEAMOS_PLUG_UPDATE: usize = 1;
const BEAMOS_PLUG_LEAVE: usize = 2;
const OUT_LINKED: u32 = 0x8000_0000;

fn b_bytes(v: bool) -> Vec<u8> {
    if v { 1u32 } else { 0u32 }.to_le_bytes().to_vec()
}

fn i_bytes(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f_bytes(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn v3_bytes(v: [f32; 3]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(12);
    for c in v {
        out.extend_from_slice(&c.to_le_bytes());
    }
    out
}

fn mark_out_linked(a: &mut Ainb, el: usize, k: usize, slot: usize, want_name: &str) -> Res<()> {
    let sz: usize = if k == 5 { 8 } else { 4 };
    let base: usize = a.params[el].ioe[k][2] as usize;
    let count: usize = a.params[el].ioe[k][3] as usize;
    if slot >= count {
        return Err(E::Msg(format!("beamos_statue_sleep: element {el} type {k} lacks output slot {slot}")));
    }
    let off: usize = (base + slot) * sz;
    let raw: u32 = u32::from_le_bytes([a.outs[k][off], a.outs[k][off + 1], a.outs[k][off + 2], a.outs[k][off + 3]]);
    let name: Option<&str> = a.pool.get(raw & !OUT_LINKED);
    if name != Some(want_name) {
        return Err(E::Msg(format!("beamos_statue_sleep: element {el} output {slot} is {name:?}, expected {want_name}")));
    }
    let marked: u32 = raw | OUT_LINKED;
    a.outs[k][off..off + 4].copy_from_slice(&marked.to_le_bytes());
    Ok(())
}

pub(crate) fn patch_beamos_statue_ai(
    ai_raw: &[u8],
    title: &str,
    statue_key: &str,
    woken_key: &str,
    wake_center: [f32; 3],
    wake_radius: f32,
    sleep_as: &str,
    cct_move_state: i32,
    rb_motion_type: i32,
    wake_on_damage: bool,
) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(ai_raw)?;
    if a.els.len() <= BEAMOS_NODE_DIE {
        return Err(E::Format("temple beamos: the AI graph is smaller than expected, the game files differ"));
    }
    if a.el_name(BEAMOS_NODE_DAMAGE) != "QueryDamageCalculatorGetDamage" {
        return Err(E::Format("temple beamos: damage query node moved, the game files differ"));
    }
    if a.el_name(BEAMOS_NODE_RIGID_BODY) != "QueryPhysicsGetMainRigidBody" {
        return Err(E::Format("temple beamos: rigid body query node moved, the game files differ"));
    }
    let state_ty: u16 = a.el_type(BEAMOS_NODE_STATE);
    let active_ty: u16 = a.el_type(BEAMOS_NODE_ACTIVE);
    let die_ty: u16 = a.el_type(BEAMOS_NODE_DIE);
    if state_ty != 500 || active_ty != 3 || die_ty != 2 {
        return Err(E::Format("temple beamos: Beamos state graph layout changed, the game files differ"));
    }
    let p15: &[Plug] = &a.params[BEAMOS_NODE_STATE].plugs;
    if p15.len() < 3 || p15[BEAMOS_PLUG_UPDATE].a as usize != BEAMOS_NODE_ACTIVE || p15[BEAMOS_PLUG_LEAVE].a as usize != BEAMOS_NODE_ACTIVE {
        return Err(E::Format("temple beamos: Beamos root plugs changed, the game files differ"));
    }
    retitle(&mut a, title);
    if wake_on_damage {
        mark_out_linked(&mut a, BEAMOS_NODE_DAMAGE, 1, 0, "IsDamaged")?;
    }
    mark_out_linked(&mut a, BEAMOS_NODE_RIGID_BODY, 5, 0, "MainBody")?;

    let k_statue: Vec<u8> = a.pool.add(statue_key).to_le_bytes().to_vec();
    let k_woken: Vec<u8> = a.pool.add(woken_key).to_le_bytes().to_vec();
    let k_on_beam: Vec<u8> = a.pool.add("IsOnBeam").to_le_bytes().to_vec();
    let k_power: Vec<u8> = a.pool.add("BeamPowerRate").to_le_bytes().to_vec();
    let k_sleep_as: Vec<u8> = a.pool.add(sleep_as).to_le_bytes().to_vec();
    let k_empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();

    let q_statue: usize = a.add_node(
        &Spec::query("QueryBlackboardGetBoolNoError", "beamos#statue")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(3, "BlackboardKey", k_statue)
            .out(1, "Bool"),
    )?;
    let q_woken: usize = a.add_node(
        &Spec::query("QueryBlackboardGetBoolNoError", "beamos#woken")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(3, "BlackboardKey", k_woken.clone())
            .out(1, "Bool"),
    )?;
    let q_not_woken: usize = a.add_node(
        &Spec::query("QueryInvertBool", "beamos#not_woken")
            .linked(1, "Bool", q_woken, 0)
            .out(1, "Bool"),
    )?;
    let q_sleeping: usize = a.add_node(
        &Spec::query("QueryLogicalConjunction", "beamos#sleeping")
            .linked(1, "ValueA", q_statue, 0)
            .linked(1, "ValueB", q_not_woken, 0)
            .out(1, "Result"),
    )?;
    let q_player: usize = a.add_node(
        &Spec::query("QueryNaviGetPlayerPosAndRot", "beamos#player")
            .out(4, "Position")
            .spare(4, "Speed")
            .spare_ptr("Rot", backup::MAT33),
    )?;
    let mut dist_spec: Spec<'_> = Spec::node("QueryMathCalcVectorDistance", "beamos#dist");
    dist_spec.role = QUERY;
    let q_dist: usize = a.add_node(
        &dist_spec
            .prop(1, "IsCalcSquareDistance", b_bytes(false))
            .prop(1, "IsCalcXZDistance", b_bytes(false))
            .prop(1, "OutputOnlyOnEnter", b_bytes(false))
            .linked(4, "FromVector", q_player, 0)
            .constant(4, "ToVector", v3_bytes(wake_center))
            .out(2, "F32"),
    )?;
    let q_sphere: usize = a.add_node(
        &Spec::query("QueryMathLessOrEqualF32", "beamos#sphere")
            .linked(2, "F32", q_dist, 0)
            .constant(2, "F32Base", f_bytes(wake_radius))
            .out(1, "Bool"),
    )?;
    let q_wake_cond: usize = if wake_on_damage {
        a.add_node(
            &Spec::query("QueryLogicalDisjunction", "beamos#wake_cond")
                .linked(1, "ValueA", q_sphere, 0)
                .linked(1, "ValueB", BEAMOS_NODE_DAMAGE, 0)
                .out(1, "Result"),
        )?
    } else {
        q_sphere
    };
    let q_life: usize = a.add_node(
        &Spec::query("QueryActorLife", "beamos#life")
            .out(0, "Max")
            .out(0, "Now")
            .out(2, "RemainingPercent"),
    )?;

    let a_wake_latch: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#latch")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_woken)
            .constant(1, "Bool", b_bytes(true)),
    )?;
    let a_wake_idle: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", "beamos#wake_idle"))?;
    let mut s_wake_spec: Spec<'_> = Spec::composite(7, "beamos#s_wake")
        .prop(0, "CalculateTiming", i_bytes(0))
        .prop(1, "ChildFrameSync", b_bytes(false))
        .prop(1, "InputValue", b_bytes(false))
        .prop(1, "IsNoSelectWhenChildBusy", b_bytes(false))
        .linked(1, "Input", q_wake_cond, 0)
        .kid(a_wake_latch, "True")
        .kid(a_wake_idle, "False");
    s_wake_spec.link_extra = 8;
    let s_wake: usize = a.add_node(&s_wake_spec)?;

    let a_sleep_die: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#sleep_die")
            .prop(0, "BlackboardType", i_bytes(0))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_on_beam.clone())
            .constant(1, "Bool", b_bytes(false)),
    )?;
    a.params[a_sleep_die].plugs = vec![Plug { a: BEAMOS_NODE_DIE as u32, b: 2, extra: Vec::new() }];
    a.params[a_sleep_die].pl[3] = [1, 0];
    for g in 4..10 {
        a.params[a_sleep_die].pl[g] = [0, 1];
    }

    let a_alive_idle: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", "beamos#alive_idle"))?;
    let s_dead: usize = a.add_node(
        &Spec::node("SelectorMathLessOrEqualS32", "beamos#s_dead")
            .prop(1, "NoChangeWhenChildIsBusy", b_bytes(false))
            .prop(1, "SelectChildOnEnterOnly", b_bytes(false))
            .linked(0, "S32", q_life, 1)
            .constant(0, "S32Base", i_bytes(0))
            .kid(a_sleep_die, "if_true")
            .kid(a_alive_idle, "if_false"),
    )?;
    let link_s32: Plug = a.params[s_dead].plugs.remove(0);
    a.params[s_dead].plugs.push(link_s32);
    a.params[s_dead].pl[0] = [0, 0];
    a.params[s_dead].pl[1] = [0, 0];
    a.params[s_dead].pl[2] = [2, 0];
    a.params[s_dead].pl[3] = [0, 2];
    a.params[s_dead].pl[4] = [0, 2];
    a.params[s_dead].pl[5] = [1, 2];

    let a_sleep_as: usize = a.add_node(
        &Spec::node("OneShotASPlay", "beamos#sleep_as")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .prop(1, "IsIgnoreSameCommand", b_bytes(false))
            .prop(2, "PlayRate", f_bytes(1.0))
            .prop(3, "ASCommand", k_sleep_as)
            .prop(3, "Partial", k_empty),
    )?;
    let a_pause_ik: usize = a.add_node(
        &Spec::node("OneshotSetLookIKPauseEnable", "beamos#pause_ik")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(1, "Bool", b_bytes(true)),
    )?;
    let a_unpause_ik: usize = a.add_node(
        &Spec::node("OneshotSetLookIKPauseEnable", "beamos#unpause_ik")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(1, "Bool", b_bytes(false)),
    )?;
    let a_beam_off: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetBool", "beamos#beam_off")
            .prop(0, "BlackboardType", i_bytes(0))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_on_beam)
            .constant(1, "Bool", b_bytes(false)),
    )?;
    let a_power_zero: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", "beamos#power_zero")
            .prop(0, "BlackboardType", i_bytes(1))
            .prop(1, "ExecuteOnce", b_bytes(true))
            .prop(1, "IsIgnoreNotExistsError", b_bytes(false))
            .prop(3, "BlackboardKey", k_power)
            .constant(2, "F32", f_bytes(0.0)),
    )?;
    let a_beam_dev: usize = a.add_node(
        &Spec::node("ExecuteBeamDevice", "beamos#beam_dev")
            .constant(1, "IsOn", b_bytes(false))
            .constant(2, "BeamPowerRate", f_bytes(0.0)),
    )?;
    let a_cct_move: usize = a.add_node(
        &Spec::node("OneShotPhysicsCctChangeMoveState", "beamos#cct_move")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(0, "NextMoveState", i_bytes(cct_move_state)),
    )?;
    let a_rb_motion: usize = a.add_node(
        &Spec::node("OneShotPhysicsChangeRigidBodyMotionTypeEntity", "beamos#rb_motion")
            .prop(1, "ExecuteEveryFrame", b_bytes(false))
            .constant(0, "MotionType", i_bytes(rb_motion_type))
            .linked_ptr("RigidBodyEntity", "phive::RigidBodyEntity", BEAMOS_NODE_RIGID_BODY),
    )?;
    backup::feed(&mut a, BEAMOS_NODE_RIGID_BODY, a_rb_motion, "MainBody")?;

    let sleep_enter: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_enter")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_sleep_as, "")
            .kid(a_pause_ik, "")
            .kid(a_beam_off, "")
            .kid(a_power_zero, "")
            .kid(a_cct_move, "")
            .kid(a_rb_motion, ""),
    )?;
    let sleep_update: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_update")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_beam_dev, "")
            .kid(s_dead, "")
            .kid(s_wake, ""),
    )?;
    let sleep_leave: usize = a.add_node(
        &Spec::composite(3, "beamos#sleep_leave")
            .prop(0, "EndPolicy", i_bytes(0))
            .prop(0, "ResultPolicy", i_bytes(0))
            .kid(a_unpause_ik, ""),
    )?;
    let sleep_fsm: usize = a.add_node(
        &Spec::composite(500, "beamos#sleep_fsm")
            .prop(0, "ChildStateSyncPolicy", i_bytes(0))
            .kid(sleep_enter, "Enter")
            .kid(sleep_update, "Update")
            .kid(sleep_leave, "Leave"),
    )?;
    let mut gate_spec: Spec<'_> = Spec::composite(7, "beamos#gate")
        .prop(0, "CalculateTiming", i_bytes(0))
        .prop(1, "ChildFrameSync", b_bytes(false))
        .prop(1, "InputValue", b_bytes(false))
        .prop(1, "IsNoSelectWhenChildBusy", b_bytes(false))
        .linked(1, "Input", q_sleeping, 0)
        .kid(sleep_fsm, "True")
        .kid(BEAMOS_NODE_ACTIVE, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;

    a.params[BEAMOS_NODE_STATE].plugs[BEAMOS_PLUG_UPDATE].a = gate as u32;
    a.params[BEAMOS_NODE_STATE].plugs[BEAMOS_PLUG_LEAVE].a = gate as u32;

    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("temple beamos: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("temple beamos: the written AI graph does not read back"));
    }
    Ok(out)
}

pub(super) fn bb_bool_row(key: &str, instance: bool) -> Nd {
    bb_row(key, Nd::Bool(false), instance)
}

fn bb_row(key: &str, init: Nd, instance: bool) -> Nd {
    Nd::Map(vec![
        ("BBKey".to_string(), Nd::Str(key.to_string())),
        ("InitVal".to_string(), init),
        ("IsInstanceParam".to_string(), Nd::Bool(instance)),
        ("IsRecord".to_string(), Nd::Bool(false)),
        ("IsSafeParamForExternalTools".to_string(), Nd::Bool(false)),
    ])
}

pub(super) fn bb_s32_row(key: &str, init: i32) -> Nd {
    Nd::Map(vec![
        ("BBKey".to_string(), Nd::Str(key.to_string())),
        ("InitVal".to_string(), Nd::I32(init)),
        ("IsInstanceParam".to_string(), Nd::Bool(false)),
        ("IsRecord".to_string(), Nd::Bool(false)),
        ("IsSafeParamForExternalTools".to_string(), Nd::Bool(false)),
    ])
}

fn apply_beamos_statue_sleep(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let statue_key: String = param_str(def, values, "statue_key", at)?;
    let woken_key: String = param_str(def, values, "woken_key", at)?;
    let wake_x: f32 = param_f32(def, values, "wake_x", at)?;
    let wake_y: f32 = param_f32(def, values, "wake_y", at)?;
    let wake_z: f32 = param_f32(def, values, "wake_z", at)?;
    let wake_radius: f32 = param_f32(def, values, "wake_radius", at)?;
    let sleep_as: String = param_str(def, values, "sleep_as", at)?;
    let cct_move_state: i32 = param_s32(def, values, "cct_move_state", at)?;
    let rb_motion_type: i32 = param_s32(def, values, "rb_motion_type", at)?;
    let wake_on_damage: bool = param_bool(def, values, "wake_on_damage", at)?;

    let global: Vec<Entry> = read_global(rf, st)?;
    let ai_raw: &[u8] = &find_entry(&global, BEAMOS_AI_FILE)?.data;
    st.add_peer(BEAMOS_AI_FILE.to_string(), ai_raw.len());
    let ai_dst: String = format!("AI/{}.root.ainb", n.enemy);
    let ai_title: String = format!("{}.root", n.enemy);
    let patched: Vec<u8> = patch_beamos_statue_ai(
        ai_raw,
        &ai_title,
        &statue_key,
        &woken_key,
        [wake_x, wake_y, wake_z],
        wake_radius,
        &sleep_as,
        cct_move_state,
        rb_motion_type,
        wake_on_damage,
    )?;
    st.ainbs.insert(BEAMOS_AI_FILE.to_string(), (ai_dst, Ainb::parse(&patched)?));

    let actor: String = pk::actor_file(&n.base);
    let ai_info_old: String = refd_opt(base_pack, &actor, &format!("Components/{AI_INFO_REF}"))
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no AIInfo", n.base)).at_change(at).at_card(def.id))?;
    let ai_info_new: String = st.ensure_byml(base_pack, &ai_info_old, n.new(&ai_info_old))?;
    if let Some((_, by)) = st.bymls.get_mut(&ai_info_old) {
        by.root.set("RootAIRef", Nd::Str(format!("Work/AI/Root/{}.root.ain", n.enemy)));
    }
    st.set_actor_ref(AI_INFO_REF, &ai_info_new);

    let tbl_old: String = st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&tbl_old).ok_or(E::Format("beamos_statue_sleep: blackboard table missing"))?;
    let Some(Nd::Arr(bools)) = by.root.get_mut("BlackboardParamBoolArray") else {
        return Err(E::Format("beamos_statue_sleep: BlackboardParamTable has no BlackboardParamBoolArray").into());
    };
    for (k, inst) in [(statue_key.as_str(), true), (woken_key.as_str(), false)] {
        if !bools.iter().any(|r| r.get("BBKey").and_then(Nd::as_str) == Some(k)) {
            bools.push(bb_bool_row(k, inst));
        }
    }
    Ok(())
}

fn apply_harmless_attack(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let base_power: i32 = param_s32(def, values, "base_attack_power", at)?;
    let mult: f32 = param_f32(def, values, "damage_multiplier", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, ATTACK_PARAM, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("harmless_attack: AttackParam missing"))?;
    if !matches!(by.root.get("BaseAttackPower"), Some(Nd::I32(_))) {
        return Err(E::Format("harmless_attack: AttackParam has no BaseAttackPower").into());
    }
    by.root.set("BaseAttackPower", Nd::I32(base_power));
    if let Some(list) = by.root.get_mut("AttackParams").and_then(Nd::as_arr_mut) {
        for a in list.iter_mut() {
            if matches!(a.get("DamageMultiplier"), Some(Nd::F32(_))) {
                a.set("DamageMultiplier", Nd::F32(mult));
            }
        }
    }
    Ok(())
}

fn apply_restraint_grip(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let grip_scale: f32 = param_f32(def, values, "grip_scale", at)?;
    let grab_damage: i32 = param_s32(def, values, "grab_damage", at)?;
    let old: String = st.wire_gpt_comp(base_pack, n, "RestraintParam", "RestraintParam", at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("restraint_grip: RestraintParam missing"))?;
    for k in ["GachaInputFrame", "MaxRestraintFrame"] {
        let v: f32 = match by.root.get(k) {
            Some(Nd::F32(v)) => *v,
            _ => return Err(E::Msg(format!("restraint_grip: RestraintParam has no {k}")).into()),
        };
        by.root.set(k, Nd::F32(v * grip_scale));
    }
    by.root.set(hurt::GRAB_KEY, Nd::I32(grab_damage));
    Ok(())
}

fn apply_stationary_movement(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    let pct: i32 = param_s32(def, values, "speed_percent", at)?;
    if pct < 0 {
        return Err(Refusal::new(Kind::BadValue, format!("behavior stationary_movement.speed_percent must be >= 0, got {pct}"))
            .at_change(at)
            .at_card(def.id)
            .into());
    }
    let old: String = st.resolve_and_wire_data(base_pack, n, MOVEMENT_PARAM, at)?;
    let raw: Vec<u8> = st
        .bymls
        .get(&old)
        .ok_or(E::Format("stationary_movement: MovementParam missing"))?
        .1
        .write()?;
    match stats::movement(&raw, i64::from(pct))? {
        Some(new_bytes) => {
            if let Some((_, by)) = st.bymls.get_mut(&old) {
                *by = By::parse(&new_bytes)?;
            }
        }
        None => {
            notes.push(Note { change: at, text: format!("stationary_movement: speed_percent={pct} changed nothing") });
        }
    }
    Ok(())
}

const QUIET_PRES: &str = "Component/BattlePresentationParam/EnemyNoBattleBgm.game__component__BattlePresentationParam.bgyml";

fn apply_quiet_bgm(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    let enabled: bool = param_bool(def, values, "enabled", at)?;
    if !enabled {
        notes.push(Note { change: at, text: "quiet_bgm is disabled, nothing changed".to_string() });
        return Ok(());
    }
    let e: &Entry = find_entry(base_pack, QUIET_PRES)?;
    let by: By = By::parse(&e.data)?;
    if by.root.get(bgm::BGM).is_some() || by.root.get(bgm::PARENT).is_some() {
        return Err(E::Format("quiet_bgm: quiet battle presentation names a parent or a song").into());
    }
    let dst: String = format!("{}{}.game__component__BattlePresentationParam.bgyml", bgm::DIR, n.enemy);
    st.bymls.insert(QUIET_PRES.to_string(), (dst.clone(), by));
    st.set_actor_ref(bgm::REF, &dst);
    Ok(())
}

const LL_EAT_GRAPH: &str = "AI/Enemy_LikeLike.action.BasicAttack.module.ainb";
const LL_DIE_GRAPH: &str = "AI/Enemy_LikeLike.action.die.module.ainb";
const LL_UTILITY_GRAPH: &str = "AI/Enemy_LikeLike.utility.root.ainb";
const LL_RIDER: &str = "ExecuteLikeLikeRiderMessage";
const LL_COUNT: &str = "QueryGetPouchContentNumByActorName";
const LL_POUCH: &str = "OneShotAddOrRemovePouchContent";
const LL_GET_BOOL: &str = "QueryGetGameDataBool";
const LL_GET_STRUCT: &str = "QueryGetNonStructGameDataStruct";
const LL_GET_GROUP: &str = "IsGet";
const LL_SET_TEXT: &str = "ExecuteBlackboardSetString";
const LL_TABLE_KEY: &str = "Drop__DropTableOverWrite";
const LL_SPARKLES: [&str; 3] = ["Eat_Success", "ライト_00", "ライト_01"];
const LL_IDLE: &str = "ExecuteGenericDummyAction";
const LL_SEQUENCE: u16 = 2;
const LL_BY_NUMBER: u16 = 1;
const LL_STATE: u16 = 500;

fn ll_text_const(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn ll_idle(a: &mut Ainb, seed: &str) -> Res<usize> {
    a.add_node(&Spec::node(LL_IDLE, seed))
}

fn ll_count(a: &mut Ainb, seed: &str, shield: &str) -> Res<usize> {
    let name: Vec<u8> = ll_text_const(a, shield);
    a.add_node(&Spec::query(LL_COUNT, seed).idle(3, "ActorName", name).out(0, "Num"))
}

fn ll_owned(a: &mut Ainb, seed: &str, shield: &str) -> Res<usize> {
    let group: Vec<u8> = ll_text_const(a, LL_GET_GROUP);
    let struct_seed: String = format!("{seed} struct");
    let mut st: Spec<'_> = Spec::node(LL_GET_STRUCT, &struct_seed)
        .prop(1, "DispError", hook::flag(true))
        .prop(1, "OutputOnlyOnEnter", hook::flag(false))
        .idle(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .idle(1, "IsDirect", hook::flag(false))
        .constant(3, "GameDataFullName", group)
        .out_ptr("Value", "");
    st.role = QUERY;
    let parent: usize = a.add_node(&st)?;
    let name: Vec<u8> = ll_text_const(a, shield);
    let mut b: Spec<'_> = Spec::node(LL_GET_BOOL, seed)
        .prop(1, "DispError", hook::flag(true))
        .prop(1, "OutputOnlyOnEnter", hook::flag(false))
        .idle(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .constant(3, "GameDataName", name)
        .linked_ptr("ParentStruct", "", parent)
        .out(1, "Value");
    b.role = QUERY;
    a.add_node(&b)
}

fn ll_change(a: &mut Ainb, seed: &str, shield: &str, by: i32, shown: bool) -> Res<usize> {
    let actor: Vec<u8> = ll_text_const(a, &format!("Work/Actor/{shield}.engine__actor__ActorParam.gyml"));
    let reason: Vec<u8> = ll_text_const(a, "Put");
    let spec: Spec<'_> = Spec::node(LL_POUCH, seed)
        .prop(1, "ExecuteEveryFrame", hook::flag(false))
        .constant(0, "Num", by.to_le_bytes().to_vec())
        .idle(1, "IsEquipDirect", hook::flag(false));
    let spec: Spec<'_> = if shown { spec.constant(1, "IsGetEvent", hook::flag(true)) } else { spec.idle(1, "IsGetEvent", hook::flag(false)) };
    a.add_node(&spec.constant(3, "Actor", actor).constant(3, "Reason", reason))
}

fn ll_pick_drop(a: &mut Ainb, seed: &str, name: &str) -> Res<usize> {
    let key: Vec<u8> = ll_text_const(a, LL_TABLE_KEY);
    let value: Vec<u8> = ll_text_const(a, name);
    a.add_node(
        &Spec::node(LL_SET_TEXT, seed)
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(1, "ExecuteOnce", hook::flag(false))
            .prop(1, "IsIgnoreNotExistsError", hook::flag(false))
            .prop(3, "BlackboardKey", key)
            .constant(3, "String", value),
    )
}

fn ll_by_number(a: &mut Ainb, seed: &str, num: usize, none: usize, some: usize) -> Res<usize> {
    let mut s: Spec<'_> = Spec::composite(LL_BY_NUMBER, seed)
        .prop(0, "CalculateTiming", vec![0; 4])
        .prop(0, "InputValue", vec![0; 4])
        .prop(1, "ChildFrameSync", hook::flag(false))
        .prop(1, "IsNoSelectIfSameInstance", hook::flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
        .linked(0, "Input", num, 0)
        .kid(none, "")
        .kid(some, "");
    s.link_extra = 8;
    let i: usize = a.add_node(&s)?;
    let at: usize = a.params[i].pl[2][1] as usize;
    for k in 0..2 {
        a.params[i].plugs[at + k].extra = vec![0; 8];
    }
    Ok(i)
}

fn ll_sequence(a: &mut Ainb, seed: &str, first: usize, then: usize) -> Res<usize> {
    a.add_node(
        &Spec::composite(LL_SEQUENCE, seed)
            .prop(0, "BusyPolicy", vec![0; 4])
            .prop(0, "NumLoop", vec![0; 4])
            .prop(0, "PlayPolicy", vec![0; 4])
            .prop(0, "ResultPolicy", vec![0; 4])
            .prop(1, "IsDelayJudge", hook::flag(false))
            .prop(1, "IsLoop", hook::flag(false))
            .prop(1, "IsUpdateNextInFrame", hook::flag(true))
            .kid(first, "")
            .kid(then, ""),
    )
}

fn ll_has_predation(a: &Ainb, from: usize) -> bool {
    let mut seen: Vec<usize> = Vec::new();
    let mut todo: Vec<usize> = vec![from];
    while let Some(i) = todo.pop() {
        if seen.contains(&i) {
            continue;
        }
        seen.push(i);
        if a.el_name(i) == "OneShotEnemyRequestPredationEatDamageToPlayer" {
            return true;
        }
        todo.extend(a.params[i].group(2).iter().map(|p| p.a as usize));
    }
    false
}

pub(crate) fn patch_storage_eaten(a: &mut Ainb, shields: &[&str]) -> Res<()> {
    let site: usize = (0..a.els.len())
        .find(|&i| {
            let kids: &[Plug] = a.params[i].group(2);
            a.el_type(i) == LL_STATE && kids.len() == 3 && {
                let enter: usize = kids[0].a as usize;
                a.el_name(enter) == "ExecuteBlackboardSetBool"
                    && a.prop_str(enter, "BlackboardKey") == Some("RestraintEnemy_IsEnableGuts")
                    && ll_has_predation(a, kids[1].a as usize)
            }
        })
        .ok_or(E::Format("shield_storage_ai: the Like Like eating state is not where it was, the game files differ"))?;
    let at: usize = a.params[site].pl[2][1] as usize;
    let enter: u32 = a.params[site].plugs[at].a;
    let mut next: usize = ll_idle(a, "ootrr mega take take none")?;
    for (idx, s) in shields.iter().enumerate().rev() {
        if s.is_empty() {
            continue;
        }
        let gone: usize = ll_change(a, &format!("ootrr mega take take {idx} remove"), s, -1, false)?;
        let num: usize = ll_count(a, &format!("ootrr mega take take {idx} count"), s)?;
        next = ll_by_number(a, &format!("ootrr mega take take {idx} has"), num, next, gone)?;
    }
    let both: usize = ll_sequence(a, "ootrr mega eaten", next, enter as usize)?;
    a.params[site].plugs[at].a = both as u32;
    Ok(())
}

pub(crate) fn patch_storage_died(a: &mut Ainb, shields: &[&str], tables: &[&str]) -> Res<()> {
    let drops: Vec<usize> = a.find_els("OneShotDropReserveDropItemCreate");
    let [drop] = drops.as_slice() else {
        return Err(E::Format("shield_storage_ai: the Like Like death graph does not create its drop once, the game files differ"));
    };
    let mut top: usize = *drop;
    loop {
        match a.parent_of(top) {
            Ok((p, _)) => {
                if a.el_type(p) == LL_SEQUENCE {
                    top = p;
                    break;
                }
                top = p;
            }
            Err(_) => return Err(E::Format("shield_storage_ai: the death graph has no sequence above its drop, the game files differ")),
        }
    }
    let (parent, pos): (usize, usize) = a.parent_of(top).map_err(|_| E::Format("shield_storage_ai: the death sequence has no single parent, the game files differ"))?;
    let mut next: usize = ll_idle(a, "ootrr mega give give none")?;
    for (idx, s) in shields.iter().enumerate().rev() {
        if s.is_empty() {
            continue;
        }
        let tbl: &str = tables.get(idx).copied().unwrap_or("");
        let back: usize = if tbl.is_empty() {
            let add: usize = ll_change(a, &format!("ootrr mega give give {idx} add"), s, 1, true)?;
            let mut names: Vec<&str> = fx::PARTS.iter().map(|p| p.0).collect();
            names.extend(LL_SPARKLES);
            fx::with_cues(a, &format!("ootrr mega give give {idx} shown"), add, &names)?
        } else {
            ll_pick_drop(a, &format!("ootrr mega give give {idx} drop"), tbl)?
        };
        let num: usize = ll_count(a, &format!("ootrr mega give give {idx} count"), s)?;
        let lost: usize = ll_by_number(a, &format!("ootrr mega give give {idx} lost"), num, back, next)?;
        let had: usize = ll_owned(a, &format!("ootrr mega give give {idx} owned"), s)?;
        next = a.add_node(&hook::switch(&format!("ootrr mega give give {idx} had"), had, lost, next))?;
    }
    let both: usize = ll_sequence(a, "ootrr mega died", next, top)?;
    a.params[parent].plugs[pos].a = both as u32;
    Ok(())
}

pub(crate) fn patch_storage_no_backup(a: &mut Ainb, never_frames: f32) -> Res<usize> {
    let mut n: usize = 0;
    for i in 0..a.els.len() {
        if a.el_type(i) == 0
            && a.el_name(i) == backup::TIMER
            && a.prop_f32(i, "CountFrames") == Some(backup::FRAMES)
            && a.prop_f32(i, "RandomAddCountFrames") == Some(backup::RANDOM_FRAMES)
        {
            a.set_prop_f32(i, "CountFrames", never_frames)?;
            n += 1;
        }
    }
    Ok(n)
}

pub(crate) fn patch_storage_quiet(a: &mut Ainb, never_frames: f32) -> Res<()> {
    let nodes: Vec<usize> = a.find_els(LL_RIDER);
    let [rider] = nodes.as_slice() else {
        return Err(E::Format("shield_storage_ai: the Like Like utility graph does not read the rider message once, the game files differ"));
    };
    let (root, pos): (usize, usize) = a.parent_of(*rider).map_err(|_| E::Format("shield_storage_ai: the rider message node has no single parent, the game files differ"))?;
    let at: usize = pos - a.params[root].pl[2][1] as usize;
    let switch: usize = a.params[root].group(2).get(at + 1).map(|p| p.a as usize).ok_or(E::Format("shield_storage_ai: the rider message has no switch after it, the game files differ"))?;
    if a.el_type(switch) != hook::SWITCH {
        return Err(E::Format("shield_storage_ai: the node after the rider message is not its switch, the game files differ"));
    }
    a.params[root].remove_plug(2, at + 1)?;
    a.params[root].remove_plug(2, at)?;
    patch_storage_no_backup(a, never_frames)?;
    Ok(())
}

fn apply_shield_storage_ai(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let s1: String = param_str(def, values, "shield_1", at)?;
    let s2: String = param_str(def, values, "shield_2", at)?;
    let s3: String = param_str(def, values, "shield_3", at)?;
    let t1: String = param_str(def, values, "drop_table_1", at)?;
    let t2: String = param_str(def, values, "drop_table_2", at)?;
    let t3: String = param_str(def, values, "drop_table_3", at)?;
    let never_frames: f32 = param_f32(def, values, "disable_backup_frames", at)?;
    let shields: [&str; 3] = [s1.as_str(), s2.as_str(), s3.as_str()];
    let tables: [&str; 3] = [t1.as_str(), t2.as_str(), t3.as_str()];

    let eat_new: String = st.ensure_ainb(base_pack, n, LL_EAT_GRAPH)?;
    if let Some((_, a)) = st.ainbs.get_mut(LL_EAT_GRAPH) {
        patch_storage_eaten(a, &shields)?;
    }
    st.repoint_ainb(base_pack, n, LL_EAT_GRAPH, &eat_new, &mut BS::new())?;

    let die_new: String = st.ensure_ainb(base_pack, n, LL_DIE_GRAPH)?;
    if let Some((_, a)) = st.ainbs.get_mut(LL_DIE_GRAPH) {
        patch_storage_died(a, &shields, &tables)?;
    }
    st.repoint_ainb(base_pack, n, LL_DIE_GRAPH, &die_new, &mut BS::new())?;

    let util_new: String = st.ensure_ainb(base_pack, n, LL_UTILITY_GRAPH)?;
    if let Some((_, a)) = st.ainbs.get_mut(LL_UTILITY_GRAPH) {
        patch_storage_quiet(a, never_frames)?;
    }
    st.repoint_ainb(base_pack, n, LL_UTILITY_GRAPH, &util_new, &mut BS::new())?;
    Ok(())
}

fn bsa_ainb_path(es: &[Entry], bsa: &str, slot: &str) -> Option<String> {
    let r: String = ref_str_opt(es, bsa, slot)?;
    let f: &str = r.rsplit('/').next()?;
    let st: &str = f.strip_suffix(".ain").or_else(|| f.strip_suffix(".ainb"))?;
    Some(format!("{AI_DIR}{st}.ainb"))
}

fn read_global(rf: &mut Romfs, st: &State) -> Res<Vec<Entry>> {
    let raw: Vec<u8> = match st.global_z.as_deref() {
        Some(z) => rf.zs.decompress(z)?,
        None => rf.read_zs(GLOBAL)?,
    };
    sarc::parse(&raw)
}

fn ensure_bsa_slot_ainb(base_pack: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, slot: &str, at: usize, card_id: &str) -> Result<(String, String), Fail> {
    let bsa: String = n
        .bsa
        .clone()
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} has no BSAParam for {slot}", n.base)).at_change(at).at_card(card_id))?;
    let old_path: String = bsa_ainb_path(base_pack, &bsa, slot)
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} BSAParam has no {slot}", n.base)).at_change(at).at_card(card_id))?;
    if base_pack.iter().any(|e| e.name == old_path) {
        let new_path: String = st.ensure_ainb(base_pack, n, &old_path)?;
        st.repoint_ainb(base_pack, n, &old_path, &new_path, &mut BS::new())?;
        return Ok((old_path, new_path));
    }
    if let Some((np, _)) = st.ainbs.get(&old_path) {
        return Ok((old_path, np.clone()));
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    let ge: &Entry = global
        .iter()
        .find(|e| e.name == old_path)
        .ok_or_else(|| E::Msg(format!("{card_id}: {old_path} not found in pack or AI.Global")))?;
    st.add_peer(ge.name.clone(), ge.data.len());
    let a: Ainb = Ainb::parse(&ge.data)?;
    let new_path: String = n.ainb_new(&old_path);
    st.ainbs.insert(old_path.clone(), (new_path.clone(), a));
    let rep: String = replace_ain_ref_or_default(ref_str_opt(base_pack, &bsa, slot).as_deref(), &old_path, &new_path);
    if let Some(bk) = st.ensure_bsa(base_pack, n)?
        && let Some((_, bby)) = st.bymls.get_mut(&bk)
    {
        bby.root.set(slot, Nd::Str(rep));
    }
    Ok((old_path, new_path))
}

fn ensure_global_or_pack_ainb(base_pack: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, old_path: &str, card_id: &str) -> Result<String, Fail> {
    if let Some((np, _)) = st.ainbs.get(old_path) {
        return Ok(np.clone());
    }
    if base_pack.iter().any(|e| e.name == old_path) {
        return st.ensure_ainb(base_pack, n, old_path);
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    let ge: &Entry = global
        .iter()
        .find(|e| e.name == old_path)
        .ok_or_else(|| E::Msg(format!("{card_id}: {old_path} not found in pack or AI.Global")))?;
    st.add_peer(ge.name.clone(), ge.data.len());
    let a: Ainb = Ainb::parse(&ge.data)?;
    let new_path: String = n.ainb_new(old_path);
    st.ainbs.insert(old_path.to_string(), (new_path.clone(), a));
    Ok(new_path)
}

fn repoint_module_including_global_brain(
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    old_mod: &str,
    new_mod: &str,
    at: usize,
    card_id: &str,
) -> Result<(), Fail> {
    st.repoint_ainb(base_pack, n, old_mod, new_mod, &mut BS::new())?;
    let Some(ref bsa) = n.bsa else {
        return Ok(());
    };
    let Some(brain_old) = bsa_ainb_path(base_pack, bsa, "BrainAinPath") else {
        return Ok(());
    };
    if base_pack.iter().any(|e| e.name == brain_old) {
        return Ok(());
    }
    let (br_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "BrainAinPath", at, card_id)?;
    let target_file: &str = file(old_mod);
    if let Some((_, pa)) = st.ainbs.get_mut(&br_key) {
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

fn apply_perception_tuning(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let ignore_forbid: bool = param_bool(def, values, "ignore_forbid_area", at)?;
    let old: String = st.resolve_and_wire_data(base_pack, n, SIGHT, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("perception_tuning: perception file missing"))?;
    if ignore_forbid {
        by.root.set("DisableIfInsideEnemyForbidArea", Nd::Bool(false));
        by.root.set("NoReceiveEmitInEnemyForbidArea", Nd::Bool(false));
    }
    if raw_val(values, "use_sight").is_some() {
        by.root.set("UseSight", Nd::Bool(param_bool(def, values, "use_sight", at)?));
    }
    if raw_val(values, "use_intuition").is_some() {
        by.root.set("UseIntuition", Nd::Bool(param_bool(def, values, "use_intuition", at)?));
    }
    if raw_val(values, "force_normal_calc").is_some() {
        by.root.set("IsForceNormalCalcMethod", Nd::Bool(param_bool(def, values, "force_normal_calc", at)?));
    }
    if raw_val(values, "force_system_range").is_some() {
        by.root.set("IsForceSystemRange", Nd::Bool(param_bool(def, values, "force_system_range", at)?));
    }
    if raw_val(values, "system_range").is_some() {
        by.root.set("ForceSystemRange", Nd::F32(param_f32(def, values, "system_range", at)?));
    }
    if raw_val(values, "default_filter").is_some() {
        let df: String = param_str(def, values, "default_filter", at)?;
        if !df.is_empty() {
            by.root.set("DefaultFilter", Nd::Str(df));
        }
    }
    let sight_df: String = param_str(def, values, "sight_default_filter", at)?;
    let has_sight_df: bool = !sight_df.is_empty();
    let has_angle: bool = raw_val(values, "discover_angle").is_some();
    let has_range: bool = raw_val(values, "discover_range").is_some();
    let has_vc_min: bool = raw_val(values, "vert_close_min").is_some();
    let has_vc_max: bool = raw_val(values, "vert_close_max").is_some();
    let has_v_min: bool = raw_val(values, "vert_min").is_some();
    let has_v_max: bool = raw_val(values, "vert_max").is_some();
    let has_alert: bool = raw_val(values, "alert_enabled").is_some();
    let has_occ: bool = raw_val(values, "sight_occlusion").is_some();
    let has_track_y: bool = raw_val(values, "track_offset_y").is_some();
    let angle: f32 = if has_angle { param_f32(def, values, "discover_angle", at)? } else { 0.0 };
    let range: f32 = if has_range { param_f32(def, values, "discover_range", at)? } else { 0.0 };
    let vc_min: f32 = if has_vc_min { param_f32(def, values, "vert_close_min", at)? } else { 0.0 };
    let vc_max: f32 = if has_vc_max { param_f32(def, values, "vert_close_max", at)? } else { 0.0 };
    let v_min: f32 = if has_v_min { param_f32(def, values, "vert_min", at)? } else { 0.0 };
    let v_max: f32 = if has_v_max { param_f32(def, values, "vert_max", at)? } else { 0.0 };
    let alert: bool = if has_alert { param_bool(def, values, "alert_enabled", at)? } else { false };
    let occ: bool = if has_occ { param_bool(def, values, "sight_occlusion", at)? } else { true };
    let track_y: f32 = if has_track_y { param_f32(def, values, "track_offset_y", at)? } else { 0.0 };
    if has_sight_df || has_angle || has_range || has_vc_min || has_vc_max || has_v_min || has_v_max || has_alert || has_occ || has_track_y {
        let sight: &mut Nd = by.root.get_mut("SightParam").ok_or(E::Format("perception_tuning: perception lacks SightParam"))?;
        if has_sight_df {
            sight.set("DefaultFilter", Nd::Str(sight_df));
        }
        if has_angle {
            sight.set("DiscoverAngle", Nd::F32(angle));
        }
        if has_range {
            sight.set("DiscoverHorizontalRange", Nd::F32(range));
        }
        if has_vc_min {
            sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(vc_min));
        }
        if has_vc_max {
            sight.set("DiscoverVerticalCloseRangeMax", Nd::F32(vc_max));
        }
        if has_v_min {
            sight.set("DiscoverVerticalRangeMin", Nd::F32(v_min));
        }
        if has_v_max {
            sight.set("DiscoverVerticalRangeMax", Nd::F32(v_max));
        }
        if has_alert {
            sight.set("IsAlertEnabled", Nd::Bool(alert));
        }
        if has_occ {
            sight.set("IsCastRayForSightOcclusion", Nd::Bool(occ));
        }
        if has_track_y {
            let track: &mut Nd = sight.get_mut("TrackOffset").ok_or(E::Format("perception_tuning: SightParam lacks TrackOffset"))?;
            track.set("Y", Nd::F32(track_y));
        }
    }
    let custom_group: String = param_str(def, values, "custom_sight_group", at)?;
    let custom_filter: String = param_str(def, values, "custom_sight_filter", at)?;
    if !custom_group.is_empty() {
        let custom: &mut Nd = by.root.get_mut("CustomSightParam").ok_or(E::Format("perception_tuning: perception lacks CustomSightParam"))?;
        for name in custom_group.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let grp: &mut Nd = custom
                .get_mut(name)
                .ok_or_else(|| E::Msg(format!("perception_tuning: CustomSightParam lacks {name}")))?;
            if !custom_filter.is_empty() {
                grp.set("DefaultFilter", Nd::Str(custom_filter.clone()));
            }
            if has_angle {
                grp.set("DiscoverAngle", Nd::F32(angle));
            }
            if has_range {
                grp.set("DiscoverHorizontalRange", Nd::F32(range));
            }
            if has_vc_min {
                grp.set("DiscoverVerticalCloseRangeMin", Nd::F32(vc_min));
            }
            if has_vc_max {
                grp.set("DiscoverVerticalCloseRangeMax", Nd::F32(vc_max));
            }
            if has_v_min {
                grp.set("DiscoverVerticalRangeMin", Nd::F32(v_min));
            }
        }
    }
    let has_ir: bool = raw_val(values, "intuition_range").is_some();
    let has_itr: bool = raw_val(values, "intuition_track_range").is_some();
    if has_ir || has_itr {
        let intui: &mut Nd = by.root.get_mut("IntuitionParam").ok_or(E::Format("perception_tuning: perception lacks IntuitionParam"))?;
        if has_ir {
            intui.set("Range", Nd::F32(param_f32(def, values, "intuition_range", at)?));
        }
        if has_itr {
            intui.set("TrackRange", Nd::F32(param_f32(def, values, "intuition_track_range", at)?));
        }
    }
    Ok(())
}

fn apply_free_roam_home(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let enable_out: bool = param_bool(def, values, "enable_out_room_home_pos", at)?;
    let has_ret: bool = raw_val(values, "return_to_home").is_some();
    let ret: bool = if has_ret { param_bool(def, values, "return_to_home", at)? } else { false };
    let idle_verb: i32 = param_s32(def, values, "idle_brain_verb", at)?;
    let idle_verb_name: String = param_str(def, values, "idle_brain_verb_name", at)?;
    let copy_enter: bool = param_bool(def, values, "copy_enter_battle_verb", at)?;
    let has_inv: bool = raw_val(values, "invalid_inaccessible").is_some();
    let inv: bool = if has_inv { param_bool(def, values, "invalid_inaccessible", at)? } else { false };
    let old: String = st.resolve_and_wire_data(base_pack, n, ENEMY_COMMON, at)?;
    let (_, by): &mut (String, By) = st.bymls.get_mut(&old).ok_or(E::Format("free_roam_home: EnemyCommonParam missing"))?;
    by.root.set("IsEnableOutRoomHomePos", Nd::Bool(enable_out));
    if has_ret {
        by.root.set("IsReturnToHomePosition", Nd::Bool(ret));
    }
    if has_inv {
        by.root.set("InvalidChangeToInaccessible", Nd::Bool(inv));
    }
    if copy_enter {
        let verb: Nd = by
            .root
            .get("EnterBattleOnInitBrainVerb")
            .cloned()
            .ok_or(E::Format("free_roam_home: EnemyCommonParam has no EnterBattleOnInitBrainVerb"))?;
        by.root.set("SelectIdleBrainVerbDefault", verb);
    } else if !idle_verb_name.is_empty() {
        by.root.set("SelectIdleBrainVerbDefault", Nd::U32(murmur3_32(idle_verb_name.as_bytes(), 0)));
    } else if idle_verb != 0 {
        by.root.set("SelectIdleBrainVerbDefault", Nd::U32(idle_verb as u32));
    }
    Ok(())
}

const ANCHOR_HOME_EL: &str = "ExecuteSetHomePosFromRoomAnchor";
const TIME_DIV_EL: &str = "QueryTimeDivision";
const BOOL_SEL_TY: u16 = 7;
const SEQ_TY: u16 = 2;
const SIM_TY: u16 = 3;

fn apply_detach_room_anchor(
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
    let ignore_td: bool = param_bool(def, values, "ignore_time_division", at)?;
    if !enabled && !ignore_td {
        notes.push(Note { change: at, text: "detach_room_anchor is disabled, nothing changed".to_string() });
        return Ok(());
    }
    let (util_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "UtilityAinPath", at, def.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&util_key).ok_or(E::Format("detach_room_anchor: utility graph missing"))?;
    if enabled {
        let anchors: Vec<usize> = a.find_els(ANCHOR_HOME_EL);
        let [anchor_el] = anchors.as_slice() else {
            return Err(E::Msg(format!("detach_room_anchor: {util_key} does not have one {ANCHOR_HOME_EL}")).into());
        };
        let anchor_el: usize = *anchor_el;
        let sim_pos: Option<(usize, usize)> = (0..a.els.len())
            .filter(|&i| a.el_type(i) == SIM_TY)
            .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor_el)).map(|pos| (i, pos)));
        let Some((sim_el, pos)) = sim_pos else {
            return Err(E::Msg(format!("detach_room_anchor: {util_key} Simultaneous does not call {ANCHOR_HOME_EL}")).into());
        };
        a.params[sim_el].remove_plug(2, pos)?;
    }
    if ignore_td {
        let tds: Vec<usize> = a.find_els(TIME_DIV_EL);
        let [td] = tds.as_slice() else {
            return Err(E::Msg(format!("detach_room_anchor: {util_key} does not have one {TIME_DIV_EL}")).into());
        };
        let td_i16: i16 = *td as i16;
        let sel: usize = (0..a.els.len())
            .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.find_in(i, BOOL, "Input").and_then(|g| a.input(BOOL, g)).is_some_and(|inp| inp.src == td_i16))
            .ok_or_else(|| E::Msg(format!("detach_room_anchor: {util_key} lacks BoolSelector reading {TIME_DIV_EL}")))?;
        a.force_bool(sel, "Input", false)?;
    }
    Ok(())
}

const ROOM_CHK_EL: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
const NOOP_EL: &str = "ExecuteGenericSetResultNone";
const STACK_EL: &str = "SelectorStackNode";

fn apply_ignore_dungeon_room_check(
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
    if !enabled {
        notes.push(Note { change: at, text: "ignore_dungeon_room_check is disabled, nothing changed".to_string() });
        return Ok(());
    }
    let graph_spec: String = param_str(def, values, "graph", at)?;
    let old_path: String = if graph_spec.is_empty() {
        resolve_graph(base_pack, n, &Graph::Brain(Some("landbattle".to_string()))).map_err(|f| match f {
            Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
            other => other,
        })?
    } else {
        graph_spec
    };
    let new_path: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, &old_path, def.id)?;
    if let Some((_, a)) = st.ainbs.get_mut(&old_path) {
        let rooms: Vec<usize> = a.find_els(ROOM_CHK_EL);
        let [room_el] = rooms.as_slice() else {
            return Err(E::Msg(format!("ignore_dungeon_room_check: {old_path} does not have one {ROOM_CHK_EL}")).into());
        };
        let room_el: usize = *room_el;
        let noop_el: usize = a
            .params
            .get(room_el)
            .and_then(|p| p.group(2).iter().find(|pl| a.s(pl.b) == "IsInRoom"))
            .map(|pl| pl.a as usize)
            .ok_or_else(|| E::Msg(format!("ignore_dungeon_room_check: {old_path} {ROOM_CHK_EL} has no IsInRoom plug")))?;
        if a.el_name(noop_el) != NOOP_EL {
            return Err(E::Msg(format!("ignore_dungeon_room_check: {old_path} IsInRoom target is not {NOOP_EL}")).into());
        }
        let stacks: Vec<usize> = a.find_els(STACK_EL);
        let (stack_el, pos): (usize, usize) = stacks
            .into_iter()
            .find_map(|st_i| a.params.get(st_i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == room_el)).map(|pos| (st_i, pos)))
            .ok_or_else(|| E::Msg(format!("ignore_dungeon_room_check: {old_path} {STACK_EL} does not reference {ROOM_CHK_EL}")))?;
        let old_plug: Plug = a.params[stack_el].remove_plug(2, pos)?;
        a.params[stack_el].add_plug(2, pos, Plug { a: noop_el as u32, b: old_plug.b, extra: old_plug.extra })?;
    }
    repoint_module_including_global_brain(base_pack, rf, n, st, &old_path, &new_path, at, def.id)?;
    Ok(())
}

const TIME_QUERY_EL: &str = "QueryIsCurrentTimeInSpecifiedTimeRange";
const INVOKE_VERB_EL: &str = "ExecuteBSAInvokeActionVerbWithArgs";
const BB_SET_BOOL_EL: &str = "ExecuteBlackboardSetBool";
const FORBID_DIVE_KEY: &str = "IsInForbidStalchildDivingArea";

fn apply_stay_awake_daytime(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let start_hour: i32 = param_s32(def, values, "create_start_hour", at)?;
    let end_hour: i32 = param_s32(def, values, "create_end_hour", at)?;
    let ignore_time: bool = param_bool(def, values, "ignore_time_range", at)?;
    let disappear_verb: i32 = param_s32(def, values, "disappear_verb", at)?;
    let replacement_verb: i32 = param_s32(def, values, "replacement_verb", at)?;
    let result_policy: i32 = param_s32(def, values, "result_policy", at)?;
    let forbid_diving: bool = param_bool(def, values, "forbid_diving", at)?;

    let sp_old: String = st.wire_gpt_comp(base_pack, n, "StalchildParam", "StalchildParam", at)?;
    if let Some((_, by)) = st.bymls.get_mut(&sp_old) {
        set_int(&mut by.root, "CreateStartTime", start_hour);
        set_int(&mut by.root, "CreateEndTime", end_hour);
    }

    let land_old: String = resolve_graph(base_pack, n, &Graph::Fight("LandBattle".to_string())).map_err(|f| match f {
        Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
        other => other,
    })?;
    let land_new: String = st.ensure_ainb(base_pack, n, &land_old)?;
    if let Some((_, a)) = st.ainbs.get_mut(&land_old) {
        if ignore_time {
            let queries: Vec<usize> = a.find_els(TIME_QUERY_EL);
            if queries.len() != 1 {
                return Err(E::Format("stay_awake_daytime: the graph does not have exactly one time-range test").into());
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
            for (i, name) in &cut {
                a.force_bool(*i, name, true)?;
            }
        }
        let mut disappear_els: Vec<usize> = Vec::new();
        for i in a.find_els(INVOKE_VERB_EL) {
            if a.in_s32(i, "ActionVerb") == Some(disappear_verb) {
                a.force_s32(i, "ActionVerb", replacement_verb)?;
                a.set_prop_s32(i, "ResultPolicy", result_policy)?;
                disappear_els.push(i);
            } else if a.in_s32(i, "ActionVerb") == Some(replacement_verb) {
                a.set_prop_s32(i, "ResultPolicy", result_policy)?;
            }
        }
        if disappear_els.is_empty() {
            return Err(E::Format("stay_awake_daytime: no Disappear action verb found to rewrite").into());
        }
        if forbid_diving {
            for i in a.find_els(BB_SET_BOOL_EL) {
                if a.prop_str(i, "BlackboardKey") == Some(FORBID_DIVE_KEY) {
                    a.force_bool(i, "Bool", true)?;
                }
            }
            let dive_sel: Option<usize> = (0..a.els.len()).find(|&i| {
                if a.el_type(i) != BOOL_SEL_TY {
                    return false;
                }
                let fl: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "False").map(|pl| pl.a as usize);
                let tr: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "True").map(|pl| pl.a as usize);
                let fl_hits: bool = fl.is_some_and(|x| disappear_els.contains(&x));
                let tr_hits: bool = tr.is_some_and(|x| a.el_type(x) == SEQ_TY && a.params[x].group(2).iter().any(|pl| disappear_els.contains(&(pl.a as usize))));
                fl_hits && tr_hits
            });
            if let Some(sel95) = dive_sel {
                let sel94: usize = (0..a.els.len())
                    .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.params[i].group(2).iter().any(|pl| a.s(pl.b) == "False" && pl.a as usize == sel95))
                    .ok_or(E::Format("stay_awake_daytime: missing ForbidStalchildDivingArea BoolSelector"))?;
                let sel36: usize = a.params[sel94]
                    .group(2)
                    .iter()
                    .find(|pl| a.s(pl.b) == "True")
                    .map(|pl| pl.a as usize)
                    .ok_or(E::Format("stay_awake_daytime: ForbidStalchildDivingArea BoolSelector has no True plug"))?;
                let combat_el: usize = a.params[sel36]
                    .group(2)
                    .iter()
                    .find(|pl| a.s(pl.b) == "False")
                    .map(|pl| pl.a as usize)
                    .ok_or(E::Format("stay_awake_daytime: combat BoolSelector has no False plug"))?;
                let forbid_sel: usize = a.params[combat_el]
                    .group(2)
                    .first()
                    .map(|pl| pl.a as usize)
                    .ok_or(E::Format("stay_awake_daytime: combat node has no child plug"))?;
                if a.el_type(forbid_sel) != BOOL_SEL_TY {
                    return Err(E::Format("stay_awake_daytime: combat first child is not a BoolSelector").into());
                }
                a.force_bool(forbid_sel, "Input", true)?;
                a.force_bool(sel94, "Input", true)?;
                a.force_bool(sel95, "Input", true)?;
            }
        }
    }
    st.repoint_ainb(base_pack, n, &land_old, &land_new, &mut BS::new())?;
    Ok(())
}

const GUAY_LAND_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Guay_Flock_LandBattle.game__bsa__ActionSeqContainer.bgyml";
const GUAY_WANDER_ASC: &str = "Game/BSA/ActionSeqContainer/Enemy_Guay_Flock_Wander.game__bsa__ActionSeqContainer.bgyml";
const GUAY_BRAIN_BATTLE: &str = "AI/Guay_Flock.brain.landbattle.module.ainb";
const GUAY_BRAIN_WANDER: &str = "AI/Guay_Flock.brain.wander.module.ainb";
const GUAY_BRAIN_RETURN: &str = "AI/Guay.brain.returntohomeposition.module.ainb";
const SET_BRAIN_PLUG_EL: &str = "OneShotBSASetBrainVerbByPlug";

fn patch_guay_asc(by: &mut By, ain: &str, cond: &str) -> Result<(), Fail> {
    let Nd::Arr(arr) = by.root.get_mut("ActionSeqs").ok_or(E::Format("skip_flock_despawn: ActionSeqContainer lacks ActionSeqs"))? else {
        return Err(E::Format("skip_flock_despawn: ActionSeqs is not an array").into());
    };
    if arr.is_empty() {
        return Err(E::Format("skip_flock_despawn: ActionSeqs is empty").into());
    }
    arr.truncate(1);
    arr[0].set("AinPath", Nd::Str(ain.to_string()));
    arr[0].set("ConditionsRef", Nd::Str(cond.to_string()));
    Ok(())
}

fn rewrite_brain_verb_plug(a: &mut Ainb, from_verb: i32, to_verb: i32, what: &str) -> Result<(), Fail> {
    let mut count: usize = 0;
    for i in a.find_els(SET_BRAIN_PLUG_EL) {
        if a.in_s32(i, "BrainVerb") == Some(from_verb) {
            a.force_s32(i, "BrainVerb", to_verb)?;
            count += 1;
        }
    }
    if count == 0 {
        return Err(E::Msg(format!("skip_flock_despawn: {what} has no BrainVerb {from_verb} setter")).into());
    }
    Ok(())
}

fn apply_skip_flock_despawn(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let start_hour: i32 = param_s32(def, values, "create_start_hour", at)?;
    let end_hour: i32 = param_s32(def, values, "create_end_hour", at)?;
    let min_y: f32 = param_f32(def, values, "min_offset_y", at)?;
    let max_y: f32 = param_f32(def, values, "max_offset_y", at)?;
    let attack_ain: String = param_str(def, values, "attack_ain", at)?;
    let wander_ain: String = param_str(def, values, "wander_ain", at)?;
    let cond_ref: String = param_str(def, values, "conditions_ref", at)?;
    let dis_verb: i32 = param_s32(def, values, "disappear_brain_verb", at)?;
    let bat_verb: i32 = param_s32(def, values, "battle_replacement_verb", at)?;
    let wan_verb: i32 = param_s32(def, values, "wander_replacement_verb", at)?;

    let gp_old: String = st.wire_gpt_comp(base_pack, n, "Guay", "Guay", at)?;
    if let Some((_, by)) = st.bymls.get_mut(&gp_old) {
        set_int(&mut by.root, "CreateStartTime", start_hour);
        set_int(&mut by.root, "CreateEndTime", end_hour);
        by.root.set("MinOffsetY", Nd::F32(min_y));
        by.root.set("MaxOffsetY", Nd::F32(max_y));
    }

    let land_asc_new: String = pk::land_asc_file(&n.enemy);
    let land_np: String = st.ensure_byml(base_pack, GUAY_LAND_ASC, land_asc_new)?;
    if let Some((_, by)) = st.bymls.get_mut(GUAY_LAND_ASC) {
        patch_guay_asc(by, &attack_ain, &cond_ref)?;
    }
    let wander_asc_new: String = format!("Game/BSA/ActionSeqContainer/{}_Wander.game__bsa__ActionSeqContainer.bgyml", n.enemy);
    let wander_np: String = st.ensure_byml(base_pack, GUAY_WANDER_ASC, wander_asc_new)?;
    if let Some((_, by)) = st.bymls.get_mut(GUAY_WANDER_ASC) {
        patch_guay_asc(by, &wander_ain, &cond_ref)?;
    }
    let sched_key: String = st
        .ensure_sched(base_pack, n)?
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no SchedulerParam", n.base)).at_change(at).at_card(def.id))?;
    if let Some((_, sby)) = st.bymls.get_mut(&sched_key) {
        let Nd::Arr(verbs) = sby.root.get_mut("BrainVerbs").ok_or(E::Format("skip_flock_despawn: SchedulerParam has no BrainVerbs"))? else {
            return Err(E::Format("skip_flock_despawn: BrainVerbs is not an array").into());
        };
        let battle: &mut Nd = verbs
            .iter_mut()
            .find(|v| verb_id(v) == Some(BATTLE_VERB))
            .ok_or(E::Format("skip_flock_despawn: SchedulerParam has no LandBattle verb"))?;
        battle.set("ActionSeqContainer", Nd::Str(pk::work(&land_np)));
        let wander: &mut Nd = verbs
            .iter_mut()
            .find(|v| verb_id(v) == Some(WANDER_VERB))
            .ok_or(E::Format("skip_flock_despawn: SchedulerParam has no Wander verb"))?;
        wander.set("ActionSeqContainer", Nd::Str(pk::work(&wander_np)));
    }

    for (mod_path, repl) in [(GUAY_BRAIN_BATTLE, bat_verb), (GUAY_BRAIN_WANDER, wan_verb), (GUAY_BRAIN_RETURN, wan_verb)] {
        let mod_new: String = st.ensure_ainb(base_pack, n, mod_path)?;
        if let Some((_, a)) = st.ainbs.get_mut(mod_path) {
            rewrite_brain_verb_plug(a, dis_verb, repl, mod_path)?;
        }
        repoint_module_including_global_brain(base_pack, rf, n, st, mod_path, &mod_new, at, def.id)?;
    }
    Ok(())
}

const SK_BREAKING_UP: &str = "Game/BSA/ActionSeqContainer/Enemy_SkullKid_BreakingUp.game__bsa__ActionSeqContainer.bgyml";
const SK_BRAIN_BATTLE: &str = "AI/SkullKid.brain.landbattle.module.ainb";
const SK_BRAIN_DMG: &str = "AI/SkullKid.brain.returnfromdamage.module.ainb";
const SK_BRAIN_WAIT: &str = "AI/SkullKid.brain.wait.module.ainb";
const SK_ACTION_HIT: &str = "AI/SkullKid.action.interruptsmallhit.module.ainb";
const SK_FORCE_NOT_DISAPPEAR: &str = "SkullKid_IsForceNotDisappear";
const SK_ACT_DODGE: &str = "SkullKid_IsActDodge";
const SK_VERB_SETTER: &str = "OneShotBSABrainVerbSetter";
const SK_TARGET_SEARCH: &str = "EnemyCommon.TargetSearchAndSet.module";

fn action_verb_hash(name: &str) -> u32 {
    match name {
        "Wait" => 3_229_853_217,
        "Disappear" => 3_114_405_272,
        other => other.parse::<u32>().unwrap_or_else(|_| murmur3_32(other.as_bytes(), 0)),
    }
}

fn reaches_el(a: &Ainb, from: usize, target: usize, seen: &mut Vec<usize>) -> bool {
    if from == target {
        return true;
    }
    if seen.contains(&from) {
        return false;
    }
    seen.push(from);
    let kids: Vec<usize> = a.params.get(from).map(|p| p.group(2).iter().map(|pl| pl.a as usize).collect()).unwrap_or_default();
    kids.into_iter().any(|k| reaches_el(a, k, target, seen))
}

fn apply_skull_kid_stay_in_fight(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let force_not_disappear: bool = param_bool(def, values, "force_not_disappear", at)?;
    let breaking_up_action: String = param_str(def, values, "breaking_up_action", at)?;
    let dis_verb: i32 = param_s32(def, values, "disappear_brain_verb", at)?;
    let repl_verb: i32 = param_s32(def, values, "replacement_brain_verb", at)?;
    let lost_sight_verb: i32 = param_s32(def, values, "lost_sight_brain_verb", at)?;
    let terr_out_verb: i32 = param_s32(def, values, "territory_outside_brain_verb", at)?;
    let wait_sense: i32 = param_s32(def, values, "wait_sense_type", at)?;
    let disable_dodge: bool = param_bool(def, values, "disable_hit_dodge", at)?;
    let env_deaths: bool = param_bool(def, values, "enable_environmental_deaths", at)?;

    let bb_old: String = st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)?;
    if let Some((_, by)) = st.bymls.get_mut(&bb_old) {
        let items: &mut Vec<Nd> = by
            .root
            .get_mut("BlackboardParamBoolArray")
            .and_then(Nd::as_arr_mut)
            .ok_or(E::Format("skull_kid_stay_in_fight: blackboard lacks bool array"))?;
        let mut hit: usize = 0;
        for item in items.iter_mut() {
            if item.get("BBKey") == Some(&Nd::Str(SK_FORCE_NOT_DISAPPEAR.to_string())) {
                item.set("InitVal", Nd::Bool(force_not_disappear));
                hit += 1;
            }
        }
        if hit != 1 {
            return Err(E::Format("skull_kid_stay_in_fight: ForceNotDisappear entry missing or duplicated").into());
        }
    }

    let bu_new: String = n.new(SK_BREAKING_UP);
    let bu_np: String = st.ensure_byml(base_pack, SK_BREAKING_UP, bu_new)?;
    if let Some((_, by)) = st.bymls.get_mut(SK_BREAKING_UP) {
        let arr: &mut Vec<Nd> = by
            .root
            .get_mut("ActionSeqs")
            .and_then(Nd::as_arr_mut)
            .ok_or(E::Format("skull_kid_stay_in_fight: BreakingUp lacks ActionSeqs"))?;
        let first: &mut Nd = arr.first_mut().ok_or(E::Format("skull_kid_stay_in_fight: BreakingUp ActionSeqs is empty"))?;
        first.set("ActionVerb", Nd::U32(action_verb_hash(&breaking_up_action)));
    }
    if let Some(sched) = st.ensure_sched(base_pack, n)?
        && let Some((_, sby)) = st.bymls.get_mut(&sched)
        && let Some(Nd::Arr(verbs)) = sby.root.get_mut("BrainVerbs")
    {
        let old_work: String = pk::work(SK_BREAKING_UP);
        let new_work: String = pk::work(&bu_np);
        for v in verbs.iter_mut() {
            if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(old_work.as_str()) {
                v.set("ActionSeqContainer", Nd::Str(new_work.clone()));
            }
        }
    }

    for mod_path in [SK_BRAIN_BATTLE, SK_BRAIN_DMG] {
        let mod_new: String = st.ensure_ainb(base_pack, n, mod_path)?;
        if let Some((_, a)) = st.ainbs.get_mut(mod_path) {
            let mut count: usize = 0;
            for i in a.find_els(SK_VERB_SETTER) {
                if a.prop_s32(i, "BrainVerb") == Some(dis_verb) {
                    a.set_prop_s32(i, "BrainVerb", repl_verb)?;
                    count += 1;
                }
            }
            if count == 0 {
                return Err(E::Msg(format!("skull_kid_stay_in_fight: {mod_path} has no BrainVerb {dis_verb} setter")).into());
            }
        }
        st.repoint_ainb(base_pack, n, mod_path, &mod_new, &mut BS::new())?;
    }

    let wait_new: String = st.ensure_ainb(base_pack, n, SK_BRAIN_WAIT)?;
    if let Some((_, a)) = st.ainbs.get_mut(SK_BRAIN_WAIT) {
        let searches: Vec<usize> = a.find_els(SK_TARGET_SEARCH);
        let [ts] = searches.as_slice() else {
            return Err(E::Format("skull_kid_stay_in_fight: brain wait lacks unique TargetSearchAndSet module").into());
        };
        a.force_s32(*ts, "SenseType", wait_sense)?;
    }
    st.repoint_ainb(base_pack, n, SK_BRAIN_WAIT, &wait_new, &mut BS::new())?;

    let brain_old: String = resolve_graph(base_pack, n, &Graph::Brain(None)).map_err(|f| match f {
        Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
        other => other,
    })?;
    let brain_new: String = st.ensure_ainb(base_pack, n, &brain_old)?;
    let target_stem: String = st
        .ainbs
        .get(SK_BRAIN_BATTLE)
        .map(|(np, _)| stem(np).to_string())
        .unwrap_or_else(|| stem(SK_BRAIN_BATTLE).to_string());
    if let Some((_, a)) = st.ainbs.get_mut(&brain_old) {
        let mods: Vec<usize> = a.find_els(&target_stem);
        let [battle_el] = mods.as_slice() else {
            return Err(E::Msg(format!("skull_kid_stay_in_fight: brain root lacks unique {target_stem}")).into());
        };
        a.set_prop_s32(*battle_el, "LostSightOfEnemyBrainVerb", lost_sight_verb)?;
        a.set_prop_s32(*battle_el, "TerritoryOutSideSetBrainVerb", terr_out_verb)?;
    }
    st.repoint_ainb(base_pack, n, &brain_old, &brain_new, &mut BS::new())?;

    if disable_dodge {
        let hit_new: String = st.ensure_ainb(base_pack, n, SK_ACTION_HIT)?;
        if let Some((_, a)) = st.ainbs.get_mut(SK_ACTION_HIT) {
            let dodges: Vec<usize> = a.find_els(BB_SET_BOOL_EL).into_iter().filter(|&i| a.prop_str(i, "BlackboardKey") == Some(SK_ACT_DODGE)).collect();
            let [dodge_el] = dodges.as_slice() else {
                return Err(E::Format("skull_kid_stay_in_fight: interruptsmallhit lacks unique SkullKid_IsActDodge setter").into());
            };
            let dodge_el: usize = *dodge_el;
            let sels: Vec<usize> = (0..a.els.len())
                .filter(|&i| {
                    a.el_type(i) == BOOL_SEL_TY
                        && a.params[i]
                            .group(2)
                            .iter()
                            .any(|pl| a.s(pl.b) == "True" && reaches_el(a, pl.a as usize, dodge_el, &mut Vec::new()))
                })
                .collect();
            let [sel_el] = sels.as_slice() else {
                return Err(E::Format("skull_kid_stay_in_fight: interruptsmallhit lacks unique dodge BoolSelector").into());
            };
            a.force_bool(*sel_el, "Input", false)?;
            a.force_bool(dodge_el, "Bool", false)?;
        }
        st.repoint_ainb(base_pack, n, SK_ACTION_HIT, &hit_new, &mut BS::new())?;
    }

    if env_deaths {
        let dp_old: String = st.resolve_and_wire_data(base_pack, n, DEATH_PARAM, at)?;
        if let Some((_, by)) = st.bymls.get_mut(&dp_old) {
            let proc_path: String = format!("System/CombinationDataTableData/{}_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml", n.enemy);
            by.root.set("DeathProcedures", Nd::Str(pk::work(&proc_path)));
        }
    }
    Ok(())
}

const INSIDE_TERR_EL: &str = "QueryPerceptionFilterConditionInsideTerritory";
const CHECK_TERR_EL: &str = "EnemyCommon.SelectorCheckTerritory.module.module";
const SWITCH_ROOM_EL: &str = "EnemyCommon.brain.switchbraincheckdungeonroom.module";
const FM_WANDER_MOD: &str = "Floormaster.brain.wander.module";
const BOKO_LAND_MOD: &str = "Bokoblin.brain.landbattle.module";

fn apply_bypass_territory_gate(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let disable_filter: bool = param_bool(def, values, "disable_inside_territory_filter", at)?;
    let rewire_out: bool = param_bool(def, values, "rewire_outside_to_inside", at)?;
    let switch_out: bool = param_bool(def, values, "switch_outside_room", at)?;
    let check_sys: bool = param_bool(def, values, "check_target_by_system", at)?;
    let terr_verb: i32 = param_s32(def, values, "territory_outside_brain_verb", at)?;

    let terr_paths: Vec<String> = base_pack
        .iter()
        .filter(|e| e.name.ends_with(".ainb"))
        .filter(|e| {
            e.data.windows(INSIDE_TERR_EL.len()).any(|w| w == INSIDE_TERR_EL.as_bytes())
                || e.data.windows(CHECK_TERR_EL.len()).any(|w| w == CHECK_TERR_EL.as_bytes())
        })
        .map(|e| e.name.clone())
        .collect();
    for p in terr_paths {
        let np: String = st.ensure_ainb(base_pack, n, &p)?;
        if let Some((_, a)) = st.ainbs.get_mut(&p) {
            if disable_filter {
                for i in a.find_els(INSIDE_TERR_EL) {
                    a.force_bool(i, "IsActive", false)?;
                }
            }
            if rewire_out {
                for i in a.find_els(CHECK_TERR_EL) {
                    let base: usize = a.params[i].pl[2][1] as usize;
                    let len: usize = a.params[i].pl[2][0] as usize;
                    let inside: u32 = a.params[i]
                        .group(2)
                        .iter()
                        .find(|pl| a.pool.get(pl.b) == Some("InsideTerritory"))
                        .map(|pl| pl.a)
                        .ok_or(E::Format("bypass_territory_gate: SelectorCheckTerritory lacks InsideTerritory plug"))?;
                    for pl in &mut a.params[i].plugs[base..base + len] {
                        if a.pool.get(pl.b) == Some("IsOutOfTerritory") {
                            pl.a = inside;
                        }
                    }
                }
            }
        }
        st.repoint_ainb(base_pack, n, &p, &np, &mut BS::new())?;
    }

    let room_paths: Vec<String> = base_pack
        .iter()
        .filter(|e| e.name.ends_with(".ainb"))
        .filter(|e| e.data.windows(SWITCH_ROOM_EL.len()).any(|w| w == SWITCH_ROOM_EL.as_bytes()))
        .map(|e| e.name.clone())
        .collect();
    for p in room_paths {
        let np: String = st.ensure_ainb(base_pack, n, &p)?;
        if let Some((_, a)) = st.ainbs.get_mut(&p) {
            for i in a.find_els(SWITCH_ROOM_EL) {
                a.set_prop_bool(i, "IsSwitchOutside", switch_out)?;
            }
        }
        st.repoint_ainb(base_pack, n, &p, &np, &mut BS::new())?;
    }

    let brain_old: String = resolve_graph(base_pack, n, &Graph::Brain(None)).map_err(|f| match f {
        Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
        other => other,
    })?;
    let brain_new: String = st.ensure_ainb(base_pack, n, &brain_old)?;
    let wander_key: String = format!("AI/{FM_WANDER_MOD}.ainb");
    let wander_stem: String = st
        .ainbs
        .get(&wander_key)
        .map(|(np, _)| stem(np).to_string())
        .unwrap_or_else(|| FM_WANDER_MOD.to_string());
    if let Some((_, a)) = st.ainbs.get_mut(&brain_old) {
        for i in a.find_els(&wander_stem) {
            a.set_prop_bool(i, CHECK_BY_SYSTEM, check_sys)?;
        }
        for i in a.find_els(BOKO_LAND_MOD) {
            a.set_prop_s32(i, "TerritoryOutSideSetBrainVerb", terr_verb)?;
        }
    }
    st.repoint_ainb(base_pack, n, &brain_old, &brain_new, &mut BS::new())?;
    Ok(())
}

const FM_SEND_EL: &str = "OneShotSendFloormasterLittleEnlargementMessage";
const FORCE_RES_EL: &str = "SelectorGenericForceResult";
const SET_SUCCESS_EL: &str = "ExecuteGenericSetResultSuccess";
const MODULE_ROOT_TY: u16 = 500;

fn reaches_name(a: &Ainb, from: usize, name: &str, seen: &mut Vec<usize>) -> bool {
    if seen.contains(&from) {
        return false;
    }
    seen.push(from);
    if a.el_type(from) == 0 && a.el_name(from) == name {
        return true;
    }
    let kids: Vec<usize> = a.params[from].plugs.iter().map(|p| p.a as usize).collect();
    kids.into_iter().any(|k| k < a.els.len() && reaches_name(a, k, name, seen))
}

fn apply_prevent_hand_merge(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
    notes: &mut Vec<Note>,
) -> Result<(), Fail> {
    let enabled: bool = param_bool(def, values, "enabled", at)?;
    let forced_res: i32 = param_s32(def, values, "forced_result", at)?;
    if !enabled {
        notes.push(Note { change: at, text: "prevent_hand_merge is disabled, nothing changed".to_string() });
        return Ok(());
    }
    let hits: Vec<String> = base_pack
        .iter()
        .filter(|e| e.name.ends_with(".ainb"))
        .filter(|e| e.data.windows(FM_SEND_EL.len()).any(|w| w == FM_SEND_EL.as_bytes()))
        .map(|e| e.name.clone())
        .collect();
    if hits.is_empty() {
        notes.push(Note { change: at, text: format!("prevent_hand_merge: {} has no merge graphs, nothing changed", n.base) });
        return Ok(());
    }
    for p in hits {
        let np: String = st.ensure_ainb(base_pack, n, &p)?;
        if let Some((_, a)) = st.ainbs.get_mut(&p) {
            let ok: Vec<usize> = a.find_els(SET_SUCCESS_EL);
            let Some(done) = ok.first().copied() else {
                return Err(E::Msg(format!("prevent_hand_merge: {p} has no {SET_SUCCESS_EL}")).into());
            };
            let mut cut: Vec<usize> = Vec::new();
            for i in a.find_els(FORCE_RES_EL) {
                let first: Option<usize> = a.params[i].plugs.first().map(|pl| pl.a as usize);
                let Some(k) = first.filter(|k| *k < a.els.len() && a.params[i].plugs.len() == 1) else {
                    continue;
                };
                if a.el_type(k) == MODULE_ROOT_TY && reaches_name(a, k, FM_SEND_EL, &mut Vec::new()) {
                    cut.push(i);
                }
            }
            if cut.len() != 1 {
                return Err(E::Msg(format!("prevent_hand_merge: {p} does not have exactly one merge step to cut")).into());
            }
            a.params[cut[0]].plugs[0].a = done as u32;
            a.set_prop_s32(cut[0], "ForcedResult", forced_res)?;
        }
        st.repoint_ainb(base_pack, n, &p, &np, &mut BS::new())?;
    }
    Ok(())
}

const WM_WAIT: &str = "AI/Wallmaster.brain.wait.module.ainb";
const WM_LAND: &str = "AI/Wallmaster.brain.landbattle.module.ainb";
const WM_LAND_SEQ: &str = "AI/Enemy_Wallmaster_LandBattle.actionseq.root.ainb";
const WM_DISAPPEAR: &str = "AI/Wallmaster.action.disappear.module.ainb";
const WM_FALLATTACK: &str = "AI/Wallmaster.action.fallattack.module.ainb";
const WM_GRAB_CHK: &str = "QueryWallmasterGetIsTargetEnableGrab";
const WM_MULTI_BOOL: &str = "QueryGenericMultiBool";
const WM_FADE_OUT: &str = "OneShotStartModelAlphaFadeOut";
const WM_EVENT_REQ: &str = "EventRequestCommon.module";
const WM_DUMMY: &str = "ExecuteGenericDummyAction";

fn force_logic_active(a: &mut Ainb, ctx: &str) -> Result<(), Fail> {
    let query: usize = a
        .find_els("QueryLogicGetBool")
        .into_iter()
        .find(|&i| a.in_str(i, "PlugName") == Some("IsActive"))
        .ok_or_else(|| E::Msg(format!("wallmaster_free_roam: {ctx} has no QueryLogicGetBool(IsActive)")))?;
    let sel: usize = (0..a.els.len())
        .find(|&i| a.find_in(i, BOOL, "Input").and_then(|g| a.input(BOOL, g)).is_some_and(|inp| inp.src == query as i16))
        .ok_or_else(|| E::Msg(format!("wallmaster_free_roam: {ctx} has no BoolSelector reading QueryLogicGetBool(IsActive)")))?;
    a.force_bool(sel, "Input", true)?;
    Ok(())
}

fn apply_wallmaster_free_roam(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let force_active: bool = param_bool(def, values, "force_active", at)?;
    let unmapped_verb: i32 = param_s32(def, values, "unmapped_brain_verb", at)?;
    let repl_verb: i32 = param_s32(def, values, "replacement_brain_verb", at)?;
    let check_sys: bool = param_bool(def, values, "check_target_by_system", at)?;
    let bypass_grab: bool = param_bool(def, values, "bypass_grab_multi_check", at)?;
    let fade_disappear: bool = param_bool(def, values, "always_fade_on_disappear", at)?;
    let hide_lift: bool = param_bool(def, values, "hide_on_lift", at)?;
    let lift_fade_frame: i32 = param_s32(def, values, "lift_hide_fade_frame", at)?;

    if force_active {
        let wait_new: String = st.ensure_ainb(base_pack, n, WM_WAIT)?;
        if let Some((_, a)) = st.ainbs.get_mut(WM_WAIT) {
            force_logic_active(a, "Wait module")?;
        }
        st.repoint_ainb(base_pack, n, WM_WAIT, &wait_new, &mut BS::new())?;
    }

    let land_new: String = st.ensure_ainb(base_pack, n, WM_LAND)?;
    if let Some((_, a)) = st.ainbs.get_mut(WM_LAND) {
        if force_active {
            force_logic_active(a, "LandBattle module")?;
        }
        let mut rewrote: usize = 0;
        for i in a.find_els(SK_VERB_SETTER) {
            if a.prop_s32(i, "BrainVerb") == Some(unmapped_verb) {
                a.set_prop_s32(i, "BrainVerb", repl_verb)?;
                rewrote += 1;
            }
        }
        if rewrote == 0 {
            return Err(E::Msg(format!("wallmaster_free_roam: LandBattle module lacks BrainVerb {unmapped_verb} setter")).into());
        }
    }
    st.repoint_ainb(base_pack, n, WM_LAND, &land_new, &mut BS::new())?;

    let brain_old: String = resolve_graph(base_pack, n, &Graph::Brain(None)).map_err(|f| match f {
        Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
        other => other,
    })?;
    let brain_new: String = st.ensure_ainb(base_pack, n, &brain_old)?;
    let wait_stem: String = st
        .ainbs
        .get(WM_WAIT)
        .map(|(np, _)| stem(np).to_string())
        .unwrap_or_else(|| stem(WM_WAIT).to_string());
    if let Some((_, a)) = st.ainbs.get_mut(&brain_old) {
        let waits: Vec<usize> = a.find_els(&wait_stem);
        let [wait_el] = waits.as_slice() else {
            return Err(E::Msg(format!("wallmaster_free_roam: brain root should have one {wait_stem}")).into());
        };
        a.set_prop_bool(*wait_el, CHECK_BY_SYSTEM, check_sys)?;
    }
    st.repoint_ainb(base_pack, n, &brain_old, &brain_new, &mut BS::new())?;

    if bypass_grab {
        let seq_new: String = st.ensure_ainb(base_pack, n, WM_LAND_SEQ)?;
        if let Some((_, a)) = st.ainbs.get_mut(WM_LAND_SEQ) {
            let grabs: Vec<usize> = a.find_els(WM_GRAB_CHK);
            let [grab_el] = grabs.as_slice() else {
                return Err(E::Format("wallmaster_free_roam: LandBattle seq should have one QueryWallmasterGetIsTargetEnableGrab").into());
            };
            let grab_el: usize = *grab_el;
            let multi_el: usize = a
                .find_els(WM_MULTI_BOOL)
                .into_iter()
                .find(|&i| a.params[i].group(0).iter().any(|pl| pl.a as usize == grab_el))
                .ok_or(E::Format("wallmaster_free_roam: LandBattle seq lacks QueryGenericMultiBool reading grab check"))?;
            let sel_el: usize = (0..a.els.len())
                .find(|&i| a.el_type(i) == BOOL_SEL_TY && a.find_in(i, BOOL, "Input").and_then(|g| a.input(BOOL, g)).is_some_and(|inp| inp.src == multi_el as i16))
                .ok_or(E::Format("wallmaster_free_roam: LandBattle seq lacks BoolSelector reading multi bool"))?;
            a.force_bool(sel_el, "Input", false)?;
            a.link_bool(sel_el, "Input", grab_el as i16, 0)?;
        }
        st.repoint_ainb(base_pack, n, WM_LAND_SEQ, &seq_new, &mut BS::new())?;
    }

    if fade_disappear {
        let dis_new: String = st.ensure_ainb(base_pack, n, WM_DISAPPEAR)?;
        if let Some((_, a)) = st.ainbs.get_mut(WM_DISAPPEAR) {
            let sel_el: usize = (0..a.els.len())
                .find(|&i| {
                    if a.el_type(i) != BOOL_SEL_TY {
                        return false;
                    }
                    let tr: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "True").map(|pl| pl.a as usize);
                    let fl: Option<usize> = a.params[i].group(2).iter().find(|pl| a.s(pl.b) == "False").map(|pl| pl.a as usize);
                    let has_fade: bool = tr.is_some_and(|t| a.el_type(t) == SIM_TY && a.params[t].group(2).iter().any(|pl| a.el_name(pl.a as usize) == WM_FADE_OUT));
                    let has_dummy: bool = fl.is_some_and(|f| a.el_name(f) == WM_DUMMY);
                    has_fade && has_dummy
                })
                .ok_or(E::Format("wallmaster_free_roam: disappear module lacks fade-out BoolSelector"))?;
            a.force_bool(sel_el, "Input", true)?;
        }
        st.repoint_ainb(base_pack, n, WM_DISAPPEAR, &dis_new, &mut BS::new())?;
    }

    if hide_lift {
        let fa_new: String = st.ensure_ainb(base_pack, n, WM_FALLATTACK)?;
        if let Some((_, a)) = st.ainbs.get_mut(WM_FALLATTACK) {
            let reqs: Vec<usize> = a.find_els(WM_EVENT_REQ);
            let [req_el] = reqs.as_slice() else {
                return Err(E::Format("wallmaster_free_roam: fallattack module lacks unique EventRequestCommon.module").into());
            };
            let req_el: usize = *req_el;
            let (seq_el, pos): (usize, usize) = (0..a.els.len())
                .filter(|&i| a.el_type(i) == SEQ_TY)
                .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == req_el)).map(|pos| (i, pos)))
                .ok_or(E::Format("wallmaster_free_roam: fallattack Sequential does not call EventRequestCommon.module"))?;
            let fade_spec: Spec = Spec::node(WM_FADE_OUT, "wallmaster hide on lift")
                .prop(1, "ExecuteEveryFrame", hook::flag(false))
                .idle(0, "FadeFrame", lift_fade_frame.to_le_bytes().to_vec());
            let fade_el: usize = a.add_node(&fade_spec)?;
            let tpl: Plug = a.params[seq_el].group(2)[pos].clone();
            a.params[seq_el].add_plug(2, pos, Plug { a: fade_el as u32, b: tpl.b, extra: vec![0; tpl.extra.len()] })?;
        }
        st.repoint_ainb(base_pack, n, WM_FALLATTACK, &fa_new, &mut BS::new())?;
    }
    Ok(())
}

fn apply_tailpasaran_land_mode(def: &BehaviorCardDef, base_pack: &[Entry], n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    const SEQ_TY: u16 = 2;
    const PAR_TY: u16 = 3;
    const BOOL_TY: u16 = 7;
    const EUL_TY: u16 = 500;
    const TAIL_CTRL: &str = "OneShotPhysicsSetActivateTailBoneController";
    const PAUSE_MASK: &str = "OneShotGenericActorPushPauseMask";
    const INVINCIBLE: &str = "ExecuteInvincible";
    const NO_HIT_RB: &str = "OneShotChangeForceNoHitModeRigidBody";
    const WARP_HOME: &str = "OneShotWarpToHomeMatrix";
    const RESET_TRACKED: &str = "OneShotPerceptionResetTracked";
    const CLEAR_TARGET: &str = "OneShotTargetClearSlotInfo";
    const DEL_MEMORY: &str = "OneShotDeleteMemoryData";
    const ROOM_CHECK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
    const OUTSIDE_TERR: &str = "QueryNestIsOutsideOfTerritory";
    const SET_SUCCESS: &str = "ExecuteGenericSetResultSuccess";
    const SET_BB_F32: &str = "ExecuteBlackboardSetF32";
    const MOVE_TO: &str = "OneShotPhysicsRigidBodySetLinearVelocityToMoveTo";
    const LOOK_IK: &str = "ExecuteLookIKActivateAndSetLookTarget";
    const FORBID_LOD: &str = "ExecuteLODForbidModelOnlyLODForAI";
    const ANG_VEL: &str = "ExecutePhysicsMainRigidBodyAngularVelocityMps";
    const BONE_CTRL: &str = "ExecutePhysicsBoneMatrixControl";
    let idle_as: String = param_str(def, values, "idle_as", at)?;
    let enable_tail_physics: bool = param_bool(def, values, "enable_tail_physics", at)?;
    let disable_ground_dive: bool = param_bool(def, values, "disable_ground_dive", at)?;
    let vulnerable_while_idle: bool = param_bool(def, values, "vulnerable_while_idle", at)?;
    let roam_while_idle: bool = param_bool(def, values, "roam_while_idle", at)?;
    let actor: String = pk::actor_file(&n.base);
    let ai_info_old: String = refd_opt(base_pack, &actor, &format!("Components/{AI_INFO_REF}"))
        .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no AIInfo", n.base)).at_change(at).at_card(def.id))?;
    let root_ref: String = ref_str_opt(base_pack, &ai_info_old, "RootAIRef")
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} AIInfo has no RootAIRef", n.base)).at_change(at).at_card(def.id))?;
    let file_part: &str = root_ref.rsplit('/').next().unwrap_or(&root_ref);
    let root_stem: &str = file_part.strip_suffix(".ain").or_else(|| file_part.strip_suffix(".ainb")).unwrap_or(file_part);
    let ai_old: String = format!("{AI_DIR}{root_stem}.ainb");
    let ai_new: String = st.ensure_ainb(base_pack, n, &ai_old)?;
    st.repoint_ainb(base_pack, n, &ai_old, &ai_new, &mut BS::new())?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&ai_old).ok_or(E::Format("tailpasaran_land_mode: root graph missing"))?;
    if !idle_as.is_empty() {
        let known: BS<String> = (0..a.els.len()).filter_map(|i| a.prop_str(i, AS_CMD).map(str::to_string)).collect();
        if !known.contains(&idle_as) {
            return Err(Refusal::new(Kind::BadValue, format!("behavior {}.idle_as unknown ASCommand {idle_as}", def.id)).at_change(at).at_card(def.id).into());
        }
        let mut swapped: usize = 0;
        for i in a.find_els(ONE_SHOT_AS) {
            if a.prop_str(i, AS_CMD) == Some("Wait") {
                a.set_prop_str(i, AS_CMD, &idle_as)?;
                swapped += 1;
            }
        }
        if swapped == 0 {
            return Err(E::Format("tailpasaran_land_mode: no Wait OneShotASPlay found").into());
        }
    }
    if enable_tail_physics {
        let ctrls: Vec<usize> = a.find_els(TAIL_CTRL);
        if ctrls.is_empty() {
            return Err(E::Format("tailpasaran_land_mode: no tail bone controller node found").into());
        }
        for i in ctrls {
            a.force_bool(i, "IsActivate", true)?;
        }
        for i in a.find_els(PAUSE_MASK) {
            a.force_bool(i, "IsPhysics", false)?;
        }
    }
    let root_seq: Option<usize> = (0..a.els.len()).find(|&i| a.el_type(i) == SEQ_TY && a.params.get(i).is_some_and(|p| p.group(2).len() == 8));
    if disable_ground_dive {
        let seq_i: usize = root_seq.ok_or(E::Format("tailpasaran_land_mode: missing 8-phase lifecycle Sequential"))?;
        while a.params[seq_i].group(2).len() > 4 {
            let last: usize = a.params[seq_i].group(2).len() - 1;
            a.params[seq_i].remove_plug(2, last)?;
        }
        let idle_eul: usize = a.params[seq_i].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle phase"))?;
        if a.el_type(idle_eul) == EUL_TY {
            let enter_par: usize = a.params[idle_eul].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle enter"))?;
            if a.el_type(enter_par) == PAR_TY {
                let tpl: Plug = a.params[enter_par].group(2).first().cloned().ok_or(E::Format("tailpasaran_land_mode: idle enter has no plugs"))?;
                for cls in [RESET_TRACKED, CLEAR_TARGET, DEL_MEMORY] {
                    let node_i: usize = a.find_els(cls).into_iter().next().ok_or_else(|| E::Msg(format!("tailpasaran_land_mode: missing {cls}")))?;
                    let has_it: bool = a.params[enter_par].group(2).iter().any(|p| p.a as usize == node_i);
                    if !has_it {
                        let end: usize = a.params[enter_par].group(2).len();
                        a.params[enter_par].add_plug(2, end, Plug { a: node_i as u32, b: tpl.b, extra: vec![0; tpl.extra.len()] })?;
                    }
                }
            }
        }
        let warp_home: usize = a.find_els(WARP_HOME).into_iter().next().ok_or(E::Format("tailpasaran_land_mode: missing OneShotWarpToHomeMatrix"))?;
        let terr_q: Vec<usize> = a.find_els(OUTSIDE_TERR);
        let terr_sel: usize = (0..a.els.len())
            .find(|&i| a.el_type(i) == BOOL_TY && a.input_ids(i, BOOL).into_iter().any(|g| a.input(BOOL, g).is_some_and(|x| terr_q.iter().any(|&q| x.src == q as i16))))
            .ok_or(E::Format("tailpasaran_land_mode: missing territory BoolSelector"))?;
        let terr_true: usize = a.params[terr_sel].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing territory True plug"))?;
        if a.el_name(terr_true) != SET_SUCCESS {
            return Err(E::Format("tailpasaran_land_mode: territory True plug is not ExecuteGenericSetResultSuccess").into());
        }
        let room_sel: usize = a
            .find_els(ROOM_CHECK)
            .into_iter()
            .find(|&i| a.params[i].group(2).iter().any(|p| p.a as usize == terr_sel))
            .ok_or(E::Format("tailpasaran_land_mode: missing circular-swim room check"))?;
        let room_out_pos: usize = a.params[room_sel]
            .group(2)
            .iter()
            .position(|p| a.el_name(p.a as usize) == SET_SUCCESS)
            .ok_or(E::Format("tailpasaran_land_mode: missing IsOutOfRoom ExecuteGenericSetResultSuccess"))?;
        let return_par: usize = a.add_node(&hook::both("tailpasaran return home", warp_home, terr_true))?;
        let room_base: usize = a.params[room_sel].pl[2][1] as usize;
        a.params[room_sel].plugs[room_base + room_out_pos].a = return_par as u32;
        let terr_base: usize = a.params[terr_sel].pl[2][1] as usize;
        a.params[terr_sel].plugs[terr_base].a = return_par as u32;
    }
    if vulnerable_while_idle {
        let seq_i: usize = root_seq.ok_or(E::Format("tailpasaran_land_mode: missing lifecycle Sequential"))?;
        let idle_eul: usize = a.params[seq_i].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle phase"))?;
        if a.el_type(idle_eul) == EUL_TY {
            let enter_par: usize = a.params[idle_eul].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle enter"))?;
            if a.el_type(enter_par) == PAR_TY {
                let mut pos: usize = 0;
                while pos < a.params[enter_par].group(2).len() {
                    let target: usize = a.params[enter_par].group(2)[pos].a as usize;
                    if a.el_name(target) == NO_HIT_RB {
                        a.params[enter_par].remove_plug(2, pos)?;
                    } else {
                        pos += 1;
                    }
                }
            }
            let update_par: usize = a.params[idle_eul].group(2).get(1).map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle update"))?;
            if a.el_type(update_par) == PAR_TY {
                let mut pos: usize = 0;
                while pos < a.params[update_par].group(2).len() {
                    let target: usize = a.params[update_par].group(2)[pos].a as usize;
                    if a.el_name(target) == INVINCIBLE {
                        a.params[update_par].remove_plug(2, pos)?;
                    } else {
                        pos += 1;
                    }
                }
            }
        }
    }
    if roam_while_idle {
        let seq_i: usize = root_seq.ok_or(E::Format("tailpasaran_land_mode: missing lifecycle Sequential"))?;
        let idle_eul: usize = a.params[seq_i].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle phase"))?;
        let swim_eul: usize = a.params[seq_i].group(2).get(3).map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing circular swim phase"))?;
        if a.el_type(idle_eul) == EUL_TY && a.el_type(swim_eul) == EUL_TY {
            let idle_enter: usize = a.params[idle_eul].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle enter"))?;
            let idle_update: usize = a.params[idle_eul].group(2).get(1).map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing idle update"))?;
            let swim_enter: usize = a.params[swim_eul].group(2).first().map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing swim enter"))?;
            let swim_update: usize = a.params[swim_eul].group(2).get(1).map(|p| p.a as usize).ok_or(E::Format("tailpasaran_land_mode: missing swim update"))?;
            let phase_init: usize = a.params[swim_enter]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_name(i) == SET_BB_F32 && a.prop_str(i, "BlackboardKey") == Some("MoveWavePhase"))
                .ok_or(E::Format("tailpasaran_land_mode: missing swim MoveWavePhase init"))?;
            let ground_seq: usize = a.params[swim_update]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_type(i) == SEQ_TY)
                .ok_or(E::Format("tailpasaran_land_mode: missing swim ground-follow Sequential"))?;
            let phase_step: usize = a.params[swim_update]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_name(i) == SET_BB_F32 && a.prop_str(i, "BlackboardKey") == Some("MoveWavePhase"))
                .ok_or(E::Format("tailpasaran_land_mode: missing swim MoveWavePhase step"))?;
            let swim_move: usize = a.params[swim_update]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_name(i) == MOVE_TO)
                .ok_or(E::Format("tailpasaran_land_mode: missing swim linear velocity"))?;
            let swim_look: usize = a.params[swim_update]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_name(i) == LOOK_IK)
                .ok_or(E::Format("tailpasaran_land_mode: missing swim LookIK"))?;
            let swim_lod: usize = a.params[swim_update]
                .group(2)
                .iter()
                .map(|p| p.a as usize)
                .find(|&i| a.el_name(i) == FORBID_LOD)
                .ok_or(E::Format("tailpasaran_land_mode: missing swim LOD forbid"))?;
            let idle_turn: usize = a.add_node(
                &Spec::node(ANG_VEL, "tailpasaran#idle_turn")
                    .constant(1, "IsLocal", b_bytes(false))
                    .constant(4, "AngularVelocity", v3_bytes([0.0, 0.75, 0.0])),
            )?;
            let enter_tpl: Plug = a.params[idle_enter].group(2).first().cloned().ok_or(E::Format("tailpasaran_land_mode: idle enter has no plugs"))?;
            if !a.params[idle_enter].group(2).iter().any(|p| p.a as usize == phase_init) {
                let end: usize = a.params[idle_enter].group(2).len();
                a.params[idle_enter].add_plug(2, end, Plug { a: phase_init as u32, b: enter_tpl.b, extra: vec![0; enter_tpl.extra.len()] })?;
            }
            let mut pos: usize = 0;
            while pos < a.params[idle_update].group(2).len() {
                let target: usize = a.params[idle_update].group(2)[pos].a as usize;
                let is_wait_offset: bool = a.el_name(target) == BONE_CTRL
                    && a.find_in(target, 1, "EnableTranslation").and_then(|g| a.input(1, g)).is_some_and(|x| x.val == vec![1, 0, 0, 0]);
                if is_wait_offset {
                    a.params[idle_update].remove_plug(2, pos)?;
                } else {
                    pos += 1;
                }
            }
            let upd_tpl: Plug = a.params[idle_update].group(2).first().cloned().ok_or(E::Format("tailpasaran_land_mode: idle update has no plugs"))?;
            for node_i in [ground_seq, phase_step, swim_move, swim_look, swim_lod, idle_turn] {
                if !a.params[idle_update].group(2).iter().any(|p| p.a as usize == node_i) {
                    let end: usize = a.params[idle_update].group(2).len();
                    a.params[idle_update].add_plug(2, end, Plug { a: node_i as u32, b: upd_tpl.b, extra: vec![0; upd_tpl.extra.len()] })?;
                }
            }
        }
    }
    let errs: Vec<String> = audit(a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("tailpasaran_land_mode: invalid AINB: {}", errs.join("; "))).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::audit;
    use crate::custom_enemies::{dodongo, pack as pk, tektites};
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{Change, Recipe, FORMAT_V2};
    use crate::romfs::Romfs;
    use crate::sarc;

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn pack_of(rf: &mut Romfs, name: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(name)).unwrap()).unwrap()
    }

    fn recipe_v2(enemy: &str, base: &str, changes: Vec<Change>) -> Recipe {
        Recipe { format: FORMAT_V2, enemy: enemy.to_string(), base: base.to_string(), changes, enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None }
    }

    #[test]
    fn feat_behavior_catalog_lists_cards_and_defaults() {
        let all: &[BehaviorCardDef] = catalog();
        assert_eq!(all.len(), 82);
        assert_eq!(find("shield_bash").unwrap().params.len(), 14);
        assert_eq!(find("tailpasaran_land_mode").unwrap().params.len(), 5);
        let slope: &BehaviorCardDef = find("slope_alignment").unwrap();
        assert_eq!(slope.params.len(), 13);
        assert_eq!(slope.params[0].default.to_json(), J::Num(40.0));
        let indoor: &BehaviorCardDef = find("ignore_indoor_check").unwrap();
        assert_eq!(indoor.params.len(), 1);
        assert_eq!(indoor.params[0].default.to_json(), J::Bool(true));
        let omni: &BehaviorCardDef = find("omni_perception").unwrap();
        assert_eq!(omni.params.len(), 10);
        let ray: &BehaviorCardDef = find("ground_ray_length").unwrap();
        assert_eq!(ray.params.len(), 1);
        let flight: &BehaviorCardDef = find("bubble_flight").unwrap();
        assert_eq!(flight.params.len(), 7);
        let roam: &BehaviorCardDef = find("idle_wander_roam").unwrap();
        assert_eq!(roam.params.len(), 4);
        let green: &BehaviorCardDef = find("bubble_free_flight_ai").unwrap();
        assert_eq!(green.params.len(), 7);
        assert_eq!(find("knight_wake").unwrap().params.len(), 5);
        assert_eq!(find("system_range_perception").unwrap().params.len(), 6);
        assert_eq!(find("sight_cone").unwrap().params.len(), 2);
        assert_eq!(find("beamos_statue_sleep").unwrap().params.len(), 10);
        assert_eq!(find("harmless_attack").unwrap().params.len(), 2);
        assert_eq!(find("restraint_grip").unwrap().params.len(), 2);
        assert_eq!(find("stationary_movement").unwrap().params.len(), 1);
        assert_eq!(find("quiet_bgm").unwrap().params.len(), 1);
        assert_eq!(find("shield_storage_ai").unwrap().params.len(), 7);
        assert_eq!(find("perception_tuning").unwrap().params.len(), 21);
        assert_eq!(find("free_roam_home").unwrap().params.len(), 6);
        assert_eq!(find("detach_room_anchor").unwrap().params.len(), 2);
        assert_eq!(find("ignore_dungeon_room_check").unwrap().params.len(), 2);
        assert_eq!(find("stay_awake_daytime").unwrap().params.len(), 7);
        assert_eq!(find("skip_flock_despawn").unwrap().params.len(), 10);
        assert_eq!(find("skull_kid_stay_in_fight").unwrap().params.len(), 9);
        assert_eq!(find("bypass_territory_gate").unwrap().params.len(), 5);
        assert_eq!(find("prevent_hand_merge").unwrap().params.len(), 2);
        assert_eq!(find("wallmaster_free_roam").unwrap().params.len(), 8);
        assert_eq!(find("poe_wake_unlinked").unwrap().params.len(), 6);
        assert_eq!(find("poe_stay_in_fight").unwrap().params.len(), 8);
        assert_eq!(find("poe_meg_target_refresh").unwrap().params.len(), 6);
        assert_eq!(find("poe_visible_no_despawn").unwrap().params.len(), 7);
        assert_eq!(find("poe_big_free_roam").unwrap().params.len(), 7);
        assert_eq!(find("poe_strip_death_drops").unwrap().params.len(), 2);
        assert_eq!(find("charge_stop_distance").unwrap().params.len(), 2);
        assert_eq!(find("ignore_sand_surface_check").unwrap().params.len(), 2);
        assert_eq!(find("leever_chase_fix").unwrap().params.len(), 9);
        assert_eq!(find("gerudo_open_battle").unwrap().params.len(), 5);
        assert_eq!(find("custom_ground_drop").unwrap().params.len(), 5);
        assert_eq!(find("anubis_home_symmetry").unwrap().params.len(), 4);
        assert_eq!(find("anubis_volley").unwrap().params.len(), 9);
        assert_eq!(find("skulltula_fake_retreat").unwrap().params.len(), 6);
        assert_eq!(find("anubis_rites").unwrap().params.len(), 8);
        assert_eq!(find("reroute_brain").unwrap().params.len(), 1);
        assert_eq!(find("skip_intro_wait").unwrap().params.len(), 2);
        assert_eq!(find("orbit_home_center").unwrap().params.len(), 5);
        assert_eq!(find("boss_clone_roam").unwrap().params.len(), 4);
        assert_eq!(find("custom_death_flee_drop").unwrap().params.len(), 7);
        assert_eq!(find("hp_tier_growth").unwrap().params.len(), 27);
        assert_eq!(find("discover_intro_heal").unwrap().params.len(), 3);
        assert_eq!(find("hp_tier_jump_scaling").unwrap().params.len(), 13);
        assert_eq!(find("kamikaze_detonate").unwrap().params.len(), 6);
        assert_eq!(find("retarget_npc_model").unwrap().params.len(), 9);
        assert_eq!(find("vulnerable_enemy_vitals").unwrap().params.len(), 7);
        assert_eq!(find("phantom_hand_ambush").unwrap().params.len(), 20);
        assert_eq!(find("homing_missile_mimic").unwrap().params.len(), 12);
        assert_eq!(find("attach_shooter_projectile").unwrap().params.len(), 7);
        assert_eq!(find("wall_orbit_reversal").unwrap().params.len(), 8);
        assert_eq!(find("donut_orbit").unwrap().params.len(), 8);
        assert_eq!(find("damage_guard_tuning").unwrap().params.len(), 7);
        assert!(find("no_such_card").is_none());
    }

    #[test]
    fn feat_slope_alignment_matches_dodongo_and_accepts_param_tweaks() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, dodongo::BASE);
        let r_default: Recipe = recipe_v2(
            dodongo::CLASS,
            dodongo::BASE,
            vec![Change::Behavior { id: "slope".to_string(), card: "slope_alignment".to_string(), values: Vec::new() }],
        );
        let ap: Applied = apply_recipe(&es, &r_default, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let expected_sf: String = dodongo::slope_file(dodongo::CLASS);
        assert!(ap.own.contains(&expected_sf), "missing {expected_sf} in {:?}", ap.own);
        let sf_entry: &Entry = ap.entries.iter().find(|e| e.name == expected_sf).unwrap();
        assert_eq!(sf_entry.data, dodongo::slope_param().unwrap());
        let actor_entry: &Entry = ap.entries.iter().find(|e| e.name == pk::actor_file(dodongo::CLASS)).unwrap();
        let ay: By = By::parse(&actor_entry.data).unwrap();
        let expected_ref: String = format!("?{expected_sf}");
        assert_eq!(ay.root.get("Components").and_then(|c| c.get(dodongo::SLOPE_KEY)).and_then(Nd::as_str), Some(expected_ref.as_str()));

        let r_tweaked: Recipe = recipe_v2(
            dodongo::CLASS,
            dodongo::BASE,
            vec![Change::Behavior {
                id: "slope".to_string(),
                card: "slope_alignment".to_string(),
                values: vec![
                    ("max_pitch_deg".to_string(), J::Num(55.0)),
                    ("lerp_ratio".to_string(), J::Num(0.35)),
                    ("allow_stranding".to_string(), J::Bool(false)),
                    ("bone_name".to_string(), J::from("Hip")),
                ],
            }],
        );
        let ap2: Applied = apply_recipe(&es, &r_tweaked, &mut rf).unwrap();
        let sf2: &Entry = ap2.entries.iter().find(|e| e.name == expected_sf).unwrap();
        let sy2: By = By::parse(&sf2.data).unwrap();
        assert_eq!(sy2.root.get("MaxPitchDegree"), Some(&Nd::F32(55.0)));
        assert_eq!(sy2.root.get("MaxRollDegree"), Some(&Nd::F32(40.0)));
        assert_eq!(sy2.root.get("LerpRatioUntilFit"), Some(&Nd::F32(0.35)));
        assert_eq!(sy2.root.get("IsAllowStranding"), Some(&Nd::Bool(false)));
        assert_eq!(sy2.root.get("RayCastBoneName").and_then(Nd::as_str), Some("Hip"));
    }

    #[test]
    fn feat_slope_alignment_validates_four_point_bones_signed_method_and_cct_step() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_LikeLike");
        let r_signed: Recipe = recipe_v2(
            "Enemy_C_LikeLike",
            "Enemy_LikeLike",
            vec![Change::Behavior {
                id: "slope".to_string(),
                card: "slope_alignment".to_string(),
                values: vec![
                    ("fitting_method".to_string(), J::Int(-1_454_536_840)),
                    ("front_left_bone".to_string(), J::from("Leg_O_2")),
                    ("front_right_bone".to_string(), J::from("Leg_C_2")),
                    ("back_left_bone".to_string(), J::from("Leg_K_2")),
                    ("back_right_bone".to_string(), J::from("Leg_G_2")),
                ],
            }],
        );
        let ap: Applied = apply_recipe(&es, &r_signed, &mut rf).unwrap();
        let sf: &Entry = ap.entries.iter().find(|e| e.name == slope_file("Enemy_C_LikeLike")).unwrap();
        let sy: By = By::parse(&sf.data).unwrap();
        assert_eq!(sy.root.get("FittingMethod"), Some(&Nd::U32(2_840_430_456)));

        let bad_cases: Vec<Vec<(String, J)>> = vec![
            vec![("fitting_method".to_string(), J::Int(1_258_993_814))],
            vec![
                ("fitting_method".to_string(), J::Int(1_258_993_814)),
                ("front_left_bone".to_string(), J::from("Leg_O_2")),
                ("front_right_bone".to_string(), J::from("Leg_C_2")),
            ],
            vec![
                ("front_left_bone".to_string(), J::from("Leg_O_2")),
                ("front_right_bone".to_string(), J::from("Leg_C_2")),
                ("back_left_bone".to_string(), J::from("Leg_K_2")),
                ("back_right_bone".to_string(), J::from("Leg_G_2")),
            ],
            vec![("cct_height_step".to_string(), J::Num(-0.1))],
            vec![("cct_height_step".to_string(), J::Num(1.3))],
        ];
        for vals in bad_cases {
            let r_bad: Recipe = recipe_v2(
                "Enemy_C_LikeLike",
                "Enemy_LikeLike",
                vec![Change::Behavior { id: "slope".to_string(), card: "slope_alignment".to_string(), values: vals }],
            );
            let err: Fail = apply_recipe(&es, &r_bad, &mut rf).unwrap_err();
            assert!(matches!(err, Fail::Refused(ref r) if r.kind == Kind::BadValue), "{err:?}");
        }
    }

    #[test]
    fn feat_likelike_in_place_slope_alignment_and_sight_keeps_storage_untouched() {
        let Some(mut rf) = game() else { return };
        let raw: &str = include_str!("../../../../../data/behaviors/Enemy_LikeLike.json");
        let r: Recipe = crate::fight::recipe::parse(raw).unwrap();
        assert_eq!((r.enemy.as_str(), r.base.as_str()), ("Enemy_LikeLike", "Enemy_LikeLike"));
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let (made, notes): (pk::Made, Vec<Note>) = crate::fight::apply::stage(&mut rf, &|_| None, &rst, &r).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let out: &crate::staging::Out = made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_LikeLike")).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let own: &Entry = es.iter().find(|e| e.name == pk::actor_file("Enemy_LikeLike")).unwrap();
        let ay: By = By::parse(&own.data).unwrap();
        let expected_sf: String = slope_file("Enemy_LikeLike_Ootrr");
        let expected_ref: String = format!("?{expected_sf}");
        assert_eq!(ay.root.get("Components").and_then(|c| c.get(SLOPE_REF)).and_then(Nd::as_str), Some(expected_ref.as_str()));
        let sf: &Entry = es.iter().find(|e| e.name == expected_sf).unwrap();
        let sy: By = By::parse(&sf.data).unwrap();
        assert_eq!(sy.root.get("ApplyToPitch"), Some(&Nd::Bool(true)));
        assert_eq!(sy.root.get("ApplyToRoll"), Some(&Nd::Bool(true)));
        assert_eq!(sy.root.get("IsAllowStranding"), Some(&Nd::Bool(true)));
        assert_eq!(sy.root.get("RayCastBoneName").and_then(Nd::as_str), Some("Root"));
        assert_eq!(sy.root.get("FittingMethod"), Some(&Nd::U32(1_258_993_814)));
        assert_eq!(sy.root.get("FrontLeftBoneName").and_then(Nd::as_str), Some("Leg_O_2"));
        assert_eq!(sy.root.get("FrontRightBoneName").and_then(Nd::as_str), Some("Leg_C_2"));
        assert_eq!(sy.root.get("BackLeftBoneName").and_then(Nd::as_str), Some("Leg_K_2"));
        assert_eq!(sy.root.get("BackRightBoneName").and_then(Nd::as_str), Some("Leg_G_2"));
        assert_eq!(sy.root.get("MaxPitchDegree"), Some(&Nd::F32(30.0)));
        assert_eq!(sy.root.get("MaxRollDegree"), Some(&Nd::F32(30.0)));
        assert_eq!(sy.root.get("LerpRatioUntilFit"), Some(&Nd::F32(0.22)));
        assert_eq!(sy.root.get("RayCastLength"), Some(&Nd::F32(2.5)));
        assert_eq!(sy.root.get("RayCastStartPosYOffset"), Some(&Nd::F32(1.0)));
        let perc: &Entry = es.iter().find(|e| e.name.contains("PerceptionReceiverParam/Enemy_LikeLike_Ootrr")).unwrap();
        let py: By = By::parse(&perc.data).unwrap();
        let sp: &Nd = py.root.get("SightParam").unwrap();
        assert_eq!(sp.get("DiscoverVerticalRangeMax"), Some(&Nd::F32(6.0)));
        assert_eq!(sp.get("DiscoverVerticalRangeMin"), Some(&Nd::F32(-6.0)));
        assert_eq!(sp.get("TrackVerticalRangeMin"), Some(&Nd::F32(-10.0)));
        let shape: &Entry = es.iter().find(|e| e.name == "Phive/ShapeParam/Enemy_LikeLike_Ootrr.phive__ShapeParam.bgyml").unwrap();
        let shy: By = By::parse(&shape.data).unwrap();
        let prism: &Nd = &shy.root.get("Prism").and_then(Nd::as_arr).unwrap()[0];
        assert_eq!(prism.get("HeightStep"), Some(&Nd::F32(0.85)));
        assert_eq!(prism.get("Radius"), Some(&Nd::F32(1.35)));
        let storage_made: crate::custom_enemies::likelike_storage::Made = crate::custom_enemies::likelike_storage::stage(&mut rf, &|_| None, &rst).unwrap();
        let storage_out: &crate::staging::Out = storage_made.outs.iter().find(|o| o.path == pk::pack_of(crate::custom_enemies::likelike_storage::CLASS)).unwrap();
        let storage_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&storage_out.z).unwrap()).unwrap();
        assert!(!storage_es.iter().any(|e| e.name.contains(crate::fight::apply::IN_PLACE_SUFFIX)));
    }

    #[test]
    fn feat_ignore_indoor_check_removes_readers_and_audits_clean_on_tektite_red() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, tektites::RED);
        let r: Recipe = recipe_v2(
            tektites::RED_CLONE,
            tektites::RED,
            vec![Change::Behavior { id: "indoor".to_string(), card: "ignore_indoor_check".to_string(), values: Vec::new() }],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let mut cloned_ainbs: usize = 0;
        for p in &ap.own {
            assert!(ap.entries.iter().any(|e| e.name == *p), "missing {p}");
            if p.ends_with(".ainb") {
                let g: Ainb = Ainb::parse(&ap.entries.iter().find(|e| e.name == *p).unwrap().data).unwrap();
                assert!(audit(&g).is_empty(), "audit failed for {p}: {:?}", audit(&g));
                assert_eq!(tektites::readers(&g), 0, "{p} still reads QueryTargetIsIndoor");
                cloned_ainbs += 1;
            }
        }
        assert!(cloned_ainbs >= 4, "expected at least 4 cloned graphs, got {cloned_ainbs}: {:?}", ap.own);
        assert!(ap.own.iter().any(|p| p.contains("ActionSeqContainer")), "{:?}", ap.own);
        assert!(ap.own.iter().any(|p| p.contains("SchedulerParam")), "{:?}", ap.own);
        assert!(ap.own.iter().any(|p| p.contains("BSAParam")), "{:?}", ap.own);
        let actor_entry: &Entry = ap.entries.iter().find(|e| e.name == pk::actor_file(tektites::RED_CLONE)).unwrap();
        let ay: By = By::parse(&actor_entry.data).unwrap();
        let bsa_ref: &str = ay.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).unwrap();
        assert!(bsa_ref.contains(tektites::RED_CLONE), "{bsa_ref}");

        let r_off: Recipe = recipe_v2(
            tektites::RED_CLONE,
            tektites::RED,
            vec![Change::Behavior {
                id: "indoor".to_string(),
                card: "ignore_indoor_check".to_string(),
                values: vec![("enabled".to_string(), J::Bool(false))],
            }],
        );
        let ap_off: Applied = apply_recipe(&es, &r_off, &mut rf).unwrap();
        assert_eq!(ap_off.notes.len(), 1);
        assert!(ap_off.notes[0].text.contains("nothing changed"));
    }

    #[test]
    fn feat_unknown_behavior_card_and_bad_params_return_refusal() {
        let e: Refusal = check_card("does_not_exist", &[]).unwrap_err();
        assert_eq!((e.kind, e.card.as_deref()), (Kind::NoCard, Some("does_not_exist")));
        let bad_key: Refusal = check_card("slope_alignment", &[("bogus".to_string(), J::Int(1))]).unwrap_err();
        assert_eq!(bad_key.kind, Kind::NoInput);
        let bad_val: Refusal = check_card("slope_alignment", &[("max_pitch_deg".to_string(), J::from("high"))]).unwrap_err();
        assert_eq!(bad_val.kind, Kind::BadValue);
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, dodongo::BASE);
        let r: Recipe = recipe_v2(
            dodongo::CLASS,
            dodongo::BASE,
            vec![Change::Behavior { id: "x".to_string(), card: "not_a_real_card".to_string(), values: Vec::new() }],
        );
        let err: Refusal = match apply_recipe(&es, &r, &mut rf) {
            Err(Fail::Refused(x)) => x,
            other => panic!("expected refusal, got {other:?}"),
        };
        assert_eq!((err.kind, err.change, err.card.as_deref()), (Kind::NoCard, Some(0), Some("not_a_real_card")));
    }

    #[test]
    fn feat_feints_change_only_the_selected_knights_attacks() {
        let Some(mut rf) = game() else { return };
        let base: &str = "Enemy_IronKnuckle_White";
        let es: Vec<Entry> = pack_of(&mut rf, base);
        let make = |chance: i64| recipe_v2("Enemy_C_Test", base, vec![Change::Behavior {
            id: "hesitate".into(), card: "feint".into(), values: vec![("chance".into(), J::Int(chance)), ("hold".into(), J::Int(19))],
        }]);
        let ap: Applied = apply_recipe(&es, &make(75), &mut rf).unwrap();
        let root: Ainb = Ainb::parse(&find_entry(&ap.entries, "AI/Enemy_C_Test.action.root.ainb").unwrap().data).unwrap();
        assert!(root.cmd_root("BasicAttack").is_some());
        assert!(root.cmd_root("BasicAttack:Feint").is_some());
        assert!(root.find_els("ExecuteGenericCounter").iter().any(|&i| root.prop_f32(i, "BaseFrameTime") == Some(19.0)));
        assert!(es.iter().all(|e| ap.entries.contains(e)));
        assert!(matches!(apply_recipe(&es, &make(101), &mut rf), Err(Fail::Refused(_))));
    }

    #[test]
    fn feat_attack_chains_reject_unsafe_edits_and_do_not_chain_recursively() {
        let Some(mut rf): Option<Romfs> = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Dodongo");
        let change = |id: &str, name: &str, gap: i64, recovery: i64| Change::Behavior {
            id: id.into(), card: "attack_chain".into(), values: vec![("move".into(), J::from(name)), ("gap".into(), J::Int(gap)), ("recovery".into(), J::Int(recovery))],
        };
        let fire: &str = "Dodongo: flame then tail";
        let tail: &str = "Dodongo: tail then flame";
        let pair = |second| recipe_v2("Enemy_C_Pivot", "Enemy_Dodongo", vec![change("one", fire, 0, 12), second]);
        for bad in [change("two", fire, 6, 36), change("two", tail, 91, 36), change("two", tail, 0, 11), change("two", "Wolfos: howl then pounce", 0, 36)] {
            assert!(matches!(apply_recipe(&es, &pair(bad), &mut rf), Err(Fail::Refused(_))));
        }
        let ap: Applied = apply_recipe(&es, &pair(change("two", tail, 30, 120)), &mut rf).unwrap();
        let a: Ainb = Ainb::parse(&find_entry(&ap.entries, "AI/Enemy_C_Pivot.action.root.ainb").unwrap().data).unwrap();
        let first: &[Plug] = a.params[a.cmd_root("BasicAttack").unwrap()].group(2);
        let second: &[Plug] = a.params[a.cmd_root("SpinAttack").unwrap()].group(2);
        assert_eq!((first.len(), second.len()), (3, 4));
        assert_eq!((first[0].a, first[1].a), (second[2].a, second[0].a));
        assert_eq!(a.prop_f32(second[3].a as usize, "BaseFrameTime"), Some(120.0));
    }

    #[test]
    fn feat_attack_chains_preserve_other_commands_and_leave_an_opening() {
        let Some(mut rf): Option<Romfs> = game() else { return };
        let mut recipes: Vec<Recipe> = Vec::new();
        for (name, base, trigger, actions) in chains::cases() {
            let r: Recipe = recipe_v2(&format!("Enemy_C_Chain{}", recipes.len()), &format!("Enemy_{base}"), vec![Change::Behavior {
                id: "combo".into(), card: "attack_chain".into(), values: vec![("move".into(), J::from(name))],
            }]);
            let es: Vec<Entry> = pack_of(&mut rf, &r.base);
            let n: Names = Names::of(&es, &r).unwrap();
            let old: Ainb = Ainb::parse(&find_entry(&es, n.root.as_ref().unwrap()).unwrap().data).unwrap();
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap_or_else(|e| panic!("{base} {name}: {e:?}"));
            let a: Ainb = Ainb::parse(&find_entry(&ap.entries, n.root_new.as_ref().unwrap()).unwrap().data).unwrap();
            assert!(audit(&a).is_empty());
            for row in old.cmds.chunks_exact(24) {
                let cmd: &str = old.s(u32::from_le_bytes(row[..4].try_into().unwrap()));
                if cmd != trigger {
                    assert_eq!(a.cmd_root(cmd), old.cmd_root(cmd));
                }
            }
            let entry: usize = a.cmd_root(trigger).unwrap();
            assert_eq!(a.prop_bool(entry, "IsLoop"), Some(false));
            let steps: Vec<usize> = a.params[entry].group(2).iter().map(|p| p.a as usize).collect();
            assert_eq!(steps.len(), actions.len() * 2);
            for (i, cmd) in actions.iter().enumerate() {
                assert_eq!(Some(steps[2 * i]), old.cmd_root(cmd));
                assert_eq!(a.prop_f32(steps[2 * i + 1], "BaseFrameTime"), Some(if i + 1 == actions.len() { 36.0 } else { 6.0 }));
            }
            recipes.push(r);
        }
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        crate::fight::apply::stage_many(&mut rf, &|_| None, &rst, &recipes.iter().collect::<Vec<_>>()).unwrap();
        println!("Staged {} attack chains", recipes.len());
    }

    #[test]
    fn feat_gohma_recipe_sweeps_once_and_keeps_claw_tuning() {
        let Some(mut rf): Option<Romfs> = game() else { return };
        let text: &str = include_str!("../../../../../data/behaviors/Enemy_C_GohmaLaser.json");
        let r: Recipe = crate::fight::recipe::parse(text).unwrap();
        let es: Vec<Entry> = pack_of(&mut rf, &r.base);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let mut shots: usize = 0;
        for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            for fire in a.find_els("OneShotShooterShoot") {
                shots += 1;
                let (cycle, _): (usize, usize) = a.parent_of(fire).unwrap();
                assert_eq!(a.prop_bool(cycle, "IsLoop"), Some(false));
                let steps: Vec<usize> = a.params[cycle].group(2).iter().map(|p| p.a as usize).collect();
                assert_eq!(a.prop_str(steps[0], "ASCommand"), Some("PreAttack"));
                assert!(a.params[steps[2]].group(2).iter().any(|p| a.el_name(p.a as usize) == "ExecutePhysicsSetForwardDir"));
                assert_eq!(a.prop_str(steps[3], "ASCommand"), Some("AttackWait"));
                assert_eq!(a.el_name(steps[5]), "ExecuteShooterPrepare");
                for (step, duration) in [(6, 24.0), (8, 72.0)] {
                    let actions: Vec<usize> = a.params[steps[step]].group(2).iter().map(|p| p.a as usize).collect();
                    assert!(actions.iter().any(|&i| a.prop_f32(i, "BaseFrameTime") == Some(duration)));
                    assert!(actions.iter().any(|&i| a.el_name(i) == "ExecutePhysicsSetForwardDir"));
                    assert!(actions.iter().any(|&i| a.el_name(i) == "ExecuteShooterUpdateShootableActorDataOverrideStartPos"));
                }
                assert_eq!(steps[7], fire);
                assert_eq!(a.el_name(steps[9]), "OneShotShooterRequestSleep");
                assert_eq!(a.prop_f32(a.find_els("SelectorGenericFrameCounter")[0], "CountFrames"), Some(45.0));
                assert_eq!(a.prop_f32(a.params[steps[10]].group(2)[0].a as usize, "BaseFrameTime"), Some(120.0));
            }
        }
        assert_eq!(shots, 1);
    }

    #[test]
    fn feat_attach_shooter_projectile_stages_beam_pack_and_wires_shooter_ref_on_gohma() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_DungeonBoss_Gohma");
        let r: Recipe = recipe_v2(
            "Enemy_C_GohmaLaser",
            "Enemy_DungeonBoss_Gohma",
            vec![Change::Behavior {
                id: "laser".to_string(),
                card: "attach_shooter_projectile".to_string(),
                values: vec![
                    ("donor_actor".to_string(), J::from("Enemy_Beamos")),
                    ("donor_projectile".to_string(), J::from("BeamosBeam")),
                    ("projectile_name".to_string(), J::from("BeamosBeam_C_Gohma")),
                    ("range".to_string(), J::Num(50.0)),
                    ("radius_scale".to_string(), J::Num(2.5)),
                    ("power_rate".to_string(), J::Num(1.0)),
                    ("damage".to_string(), J::Int(8)),
                ],
            }],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let beam_pack: &crate::fight::apply::ExtraPack = ap
            .extra_packs
            .iter()
            .find(|ep| ep.actor == "BeamosBeam_C_Gohma")
            .expect("BeamosBeam_C_Gohma staged in extra_packs");
        assert_eq!(beam_pack.donor.as_deref(), Some("BeamosBeam"));
        let beam_es: &[Entry] = &beam_pack.entries;
        let bb_tbl: &Entry = beam_es
            .iter()
            .find(|e| e.name == "Component/Blackboard/BlackboardParamTable/BeamosBeam_C_Gohma.engine__component__BlackboardParamTable.bgyml")
            .unwrap();
        let ty: By = By::parse(&bb_tbl.data).unwrap();
        let f32s: &[Nd] = ty.root.get("BlackboardParamF32Array").and_then(Nd::as_arr).unwrap();
        let range_row: &Nd = f32s.iter().find(|x| x.get("BBKey").and_then(Nd::as_str) == Some("BeamosBeamRange")).unwrap();
        assert_eq!(range_row.get("InitVal"), Some(&Nd::F32(50.0)));
        assert_eq!(range_row.get("IsInstanceParam"), Some(&Nd::Bool(false)));
        let rad_row: &Nd = f32s.iter().find(|x| x.get("BBKey").and_then(Nd::as_str) == Some("BeamRadiusScale")).unwrap();
        assert_eq!(rad_row.get("InitVal"), Some(&Nd::F32(2.5)));
        let actor_entry: &Entry = ap.entries.iter().find(|e| e.name == pk::actor_file("Enemy_C_GohmaLaser")).unwrap();
        let ay: By = By::parse(&actor_entry.data).unwrap();
        let shooter_ref: &str = ay.root.get("Components").and_then(|c| c.get("ShooterRef")).and_then(Nd::as_str).unwrap();
        assert_eq!(shooter_ref, "?Component/ShooterParam/Enemy_C_GohmaLaser.game__component__ShooterParam.bgyml");
        let shooter_entry: &Entry = ap
            .entries
            .iter()
            .find(|e| e.name == "Component/ShooterParam/Enemy_C_GohmaLaser.game__component__ShooterParam.bgyml")
            .unwrap();
        let sy: By = By::parse(&shooter_entry.data).unwrap();
        let first_actor: &str = sy
            .root
            .get("ShootableActorSettings")
            .and_then(Nd::as_arr)
            .and_then(|a| a.first())
            .and_then(|x| x.get("Actor"))
            .and_then(Nd::as_str)
            .unwrap();
        assert_eq!(first_actor, "Work/Actor/BeamosBeam_C_Gohma.engine__actor__ActorParam.gyml");
    }

    #[test]
    fn feat_stage_many_registers_rsdb_rows_and_rstb_size_for_cloned_projectile() {
        let Some(mut rf) = game() else { return };
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let r: Recipe = recipe_v2(
            "Enemy_C_VerifyGohma",
            "Enemy_DungeonBoss_Gohma",
            vec![Change::Behavior {
                id: "laser".to_string(),
                card: "attach_shooter_projectile".to_string(),
                values: vec![
                    ("donor_actor".to_string(), J::from("Enemy_Beamos")),
                    ("donor_projectile".to_string(), J::from("BeamosBeam")),
                    ("projectile_name".to_string(), J::from("BeamosBeam_C_VerifyGohma")),
                    ("range".to_string(), J::Num(40.0)),
                    ("radius_scale".to_string(), J::Num(2.0)),
                    ("power_rate".to_string(), J::Num(1.0)),
                    ("damage".to_string(), J::Int(6)),
                ],
            }],
        );
        let (made, notes): (pk::Made, Vec<Note>) = crate::fight::apply::stage_many(&mut rf, &|_| None, &rst, &[&r]).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let proj_pack: String = pk::pack_of("BeamosBeam_C_VerifyGohma");
        assert!(made.outs.iter().any(|o| o.path == proj_pack), "missing {proj_pack} in staged outs");
        assert!(made.sizes.iter().any(|(p, sz)| p == &proj_pack && *sz > 0), "missing RSTB size for {proj_pack}");
        let info_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let info_by: By = By::parse(&rf.zs.decompress(&info_out.z).unwrap()).unwrap();
        assert!(crate::pickup_pack::rows::find(&info_by, "BeamosBeam_C_VerifyGohma").is_some(), "missing ActorInfo row");
        let game_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::GAME_ACTOR_INFO).unwrap();
        let game_by: By = By::parse(&rf.zs.decompress(&game_out.z).unwrap()).unwrap();
        assert!(crate::pickup_pack::rows::find(&game_by, "BeamosBeam_C_VerifyGohma").is_some(), "missing GameActorInfo row");
        let tag_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::tag::TAG).unwrap();
        let tag_tbl: crate::pickup_pack::tag::Table = crate::pickup_pack::tag::Table::parse(&rf.zs.decompress(&tag_out.z).unwrap()).unwrap();
        assert!(tag_tbl.find("BeamosBeam_C_VerifyGohma").is_some(), "missing Tag row");
    }

    #[test]
    fn feat_big_octo_recipe_applies_wall_orbit_reversal_damage_guard_tuning_and_clean_death() {
        let Some(mut rf) = game() else { return };
        let path: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors/Enemy_C_BigOcto.json");
        let text: String = std::fs::read_to_string(&path).unwrap();
        let r: Recipe = crate::fight::recipe::parse(&text).unwrap();
        let es: Vec<Entry> = pack_of(&mut rf, &r.base);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let land: &Entry = ap.entries.iter().find(|e| e.name == "AI/Enemy_C_BigOcto_LandBattle.actionseq.root.ainb").unwrap();
        let land_a: Ainb = Ainb::parse(&land.data).unwrap();
        assert!(audit(&land_a).is_empty(), "{:?}", audit(&land_a));
        let walls: Vec<usize> = land_a.find_els("QueryPhysicsCctCheckWallHit");
        let [wall_q] = walls.as_slice() else { panic!("{walls:?}") };
        assert_eq!(land_a.prop_bool(*wall_q, "OutputOnlyOnEnter"), Some(false));
        let wall_sel: usize = (0..land_a.els.len())
            .find(|&i| land_a.el_type(i) == 7 && land_a.find_in(i, 1, "Input").and_then(|g| land_a.input(1, g)).is_some_and(|x| x.src == *wall_q as i16))
            .unwrap();
        let kids: Vec<(Option<&str>, &str)> = land_a.params[wall_sel].group(2).iter().map(|p| (land_a.pool.get(p.b), land_a.el_name(p.a as usize))).collect();
        assert_eq!(kids, vec![(Some("True"), ""), (Some("False"), "ExecuteGenericSetResultNone")]);
        assert!(land_a.params[wall_sel].group(0).iter().all(|p| p.extra.len() == 8));
        assert!(!land_a.find_els("QueryMathRandomF32").is_empty());
        let react: &Entry = ap
            .entries
            .iter()
            .find(|e| e.name == "System/CombinationDataTableData/game__life__ExternalDamageReactionTable_Enemy_C_BigOcto.pp__CombinationDataTableData.bgyml")
            .unwrap();
        let ry: By = By::parse(&react.data).unwrap();
        let cells: &Nd = ry.root.get("CellList").unwrap();
        assert!(cells.get("Hookshot___Weak").is_some());
        assert!(cells.get("Arrow___Weak").is_some());
        let death: &Entry = ap.entries.iter().find(|e| e.name.contains("DeathParam/Enemy_C_BigOcto")).unwrap();
        let dy: By = By::parse(&death.data).unwrap();
        assert_eq!(
            dy.root.get("DeathProcedures").and_then(Nd::as_str),
            Some("Work/System/CombinationDataTableData/EnemyCommon_game__death__DeathReasonProcedures.pp__CombinationDataTableData.gyml")
        );
        let (cs, nm): (crate::fight::cards::Cards, crate::fight::cards::Names) =
            (crate::fight::cards::Cards::load().unwrap(), crate::fight::cards::Names::load().unwrap());
        let view: J = crate::fight::view::view(&crate::fight::view::Inputs { pack: &es, recipe: &r, cards: &cs, names: &nm, asb: None }, &mut rf);
        assert!(view.get("refusal").is_none_or(|v| matches!(v, J::Null)), "{view}");
    }

    fn src_of(a: &Ainb, i: usize, k: usize, name: &str) -> (i16, i16) {
        let x: crate::ainb::Input = a.input(k, a.find_in(i, k, name).unwrap()).unwrap();
        (x.src, x.plug)
    }

    fn const_f32(a: &Ainb, i: usize, name: &str) -> f32 {
        let x: crate::ainb::Input = a.input(2, a.find_in(i, 2, name).unwrap()).unwrap();
        assert_eq!(x.src, -1, "{name}");
        f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])
    }

    fn kids_of(a: &Ainb, i: usize) -> Vec<(String, usize)> {
        a.params[i].group(2).iter().map(|p| (a.s(p.b).to_string(), p.a as usize)).collect()
    }

    fn big_octo_graph(rf: &mut Romfs, path: &str) -> Ainb {
        let r: Recipe = crate::fight::recipe::parse(include_str!("../../../../../data/behaviors/Enemy_C_BigOcto.json")).unwrap();
        let es: Vec<Entry> = pack_of(rf, &r.base);
        let ap: Applied = apply_recipe(&es, &r, rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let a: Ainb = Ainb::parse(&ap.entries.iter().find(|e| e.name == path).unwrap().data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        a
    }

    #[test]
    fn feat_big_octo_turns_around_when_link_is_close_in_front() {
        let Some(mut rf) = game() else { return };
        let a: Ainb = big_octo_graph(&mut rf, "AI/Enemy_C_BigOcto_LandBattle.actionseq.root.ainb");
        let fronts: Vec<usize> = a.find_els("QueryActorGetDotForwardAndDirToTarget");
        let [front] = fronts.as_slice() else { panic!("{fronts:?}") };
        assert_eq!(a.prop_bool(*front, "CalcOnXZPlane"), Some(true));
        let (target, out): (i16, i16) = src_of(&a, *front, 4, "TargetPos");
        assert_eq!(a.el_name(target as usize), "QueryTargetGetTargetInfoActor");
        assert_eq!(out, 3);

        let sels: Vec<usize> = a.find_els("SelectorMathLessOrEqualF32");
        let cone: usize = *sels.iter().find(|&&i| src_of(&a, i, 2, "F32Base").0 == *front as i16).unwrap();
        assert_eq!(src_of(&a, cone, 2, "F32Base").1, 1);
        assert!((const_f32(&a, cone, "F32") - 0.643).abs() < 0.001);
        let cone_kids: Vec<(String, usize)> = kids_of(&a, cone);
        assert_eq!((cone_kids[0].0.as_str(), cone_kids[1].0.as_str()), ("if_true", "if_false"));
        assert_eq!(a.el_name(cone_kids[1].1), "ExecuteGenericSetResultNone");
        let near: usize = cone_kids[0].1;
        assert_eq!(src_of(&a, near, 2, "F32"), (*front as i16, 0));
        assert_eq!(const_f32(&a, near, "F32Base"), 4.5);
        let near_kids: Vec<(String, usize)> = kids_of(&a, near);
        assert_eq!((near_kids[0].0.as_str(), near_kids[1].0.as_str()), ("if_true", "if_false"));
        assert_eq!(a.prop_str(near_kids[0].1, "BlackboardKey"), Some("IsTurn"));
        assert_eq!(a.prop_s32(near_kids[0].1, "BlackboardType"), Some(0));
        assert_eq!(a.input(1, a.find_in(near_kids[0].1, 1, "Bool").unwrap()).unwrap().val, hook::flag(true));
        assert_eq!(a.el_name(near_kids[1].1), "ExecuteGenericSetResultNone");

        let (watch, at): (usize, usize) = a.parent_of(cone).unwrap();
        assert_eq!((a.el_type(watch), at), (2, 1));
        let wait: usize = kids_of(&a, watch)[0].1;
        assert_eq!(a.prop_f32(wait, "BaseFrameTime"), Some(180.0));
        assert_eq!(a.prop_s32(wait, "ResultOnFinish"), Some(2));
        let (run, at): (usize, usize) = a.parent_of(watch).unwrap();
        assert_eq!((a.el_type(run), at, kids_of(&a, run).len()), (3, 2, 3));

        let picks: Vec<usize> = a.find_els("QueryMathRandomF32");
        let [pick] = picks.as_slice() else { panic!("{picks:?}") };
        assert_eq!((const_f32(&a, *pick, "Min"), const_f32(&a, *pick, "Max")), (1.5, 4.5));
        let sets: Vec<usize> = a.find_els("ExecuteBlackboardSetF32");
        let [set] = sets.as_slice() else { panic!("{sets:?}") };
        assert_eq!(a.prop_str(*set, "BlackboardKey"), Some("Enemy_C_BigOcto_RadiusTarget"));
    }

    #[test]
    fn feat_wall_orbit_reversal_defaults_write_move_radius_and_add_no_front_turn() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_MiddleBoss_BigOcto");
        let r: Recipe = recipe_v2(
            "Enemy_C_BigOcto",
            "Enemy_MiddleBoss_BigOcto",
            vec![Change::Behavior { id: "w".to_string(), card: "wall_orbit_reversal".to_string(), values: Vec::new() }],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let a: Ainb = Ainb::parse(&ap.entries.iter().find(|e| e.name == "AI/Enemy_C_BigOcto_LandBattle.actionseq.root.ainb").unwrap().data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert!(a.find_els("QueryActorGetDotForwardAndDirToTarget").is_empty());
        let set: usize = a.find_els("ExecuteBlackboardSetF32")[0];
        assert_eq!(a.prop_str(set, "BlackboardKey"), Some("Enemy_MiddleBoss_BigOcto_MoveRadius"));
        assert!(!ap.entries.iter().any(|e| e.name == "AI/Enemy_C_BigOcto.action.run.module.ainb"));
    }

    #[test]
    fn feat_big_octo_run_module_ramps_a_random_radius_and_steers_outward() {
        let Some(mut rf) = game() else { return };
        let a: Ainb = big_octo_graph(&mut rf, "AI/Enemy_C_BigOcto.action.run.module.ainb");
        let circles: Vec<usize> = a.find_els("QueryBigOctoCalcCircle");
        assert_eq!(circles.len(), 2);
        let mut circled: Vec<usize> = Vec::new();
        let mut steers: Vec<i16> = Vec::new();
        for mover in a.find_els("ExecutePhysicsSetForwardDir") {
            let (dir, out): (i16, i16) = src_of(&a, mover, 4, "Vector");
            let dir: usize = dir as usize;
            assert_eq!((a.el_name(dir), out), ("QueryMathNormalizeVector", 0));
            assert_eq!(a.queries_listed(mover), a.queries_read(mover));
            let sum: usize = src_of(&a, dir, 4, "Vector3f").0 as usize;
            assert_eq!(a.el_name(sum), "QueryMathAddVector3f");
            circled.push(src_of(&a, sum, 4, "InputA").0 as usize);
            steers.push(src_of(&a, sum, 4, "InputB").0);
        }
        circled.sort_unstable();
        assert_eq!(circled, circles);
        assert_eq!(steers[0], steers[1]);
        let steer: usize = steers[0] as usize;
        assert_eq!(a.el_name(steer), "QueryMathMulF32AndVector3f");
        assert_eq!(a.el_name(src_of(&a, steer, 4, "Vector").0 as usize), "QueryMathNormalizeVector");
        let pull: usize = src_of(&a, steer, 2, "F32").0 as usize;
        assert_eq!(a.el_name(pull), "QueryMathClampF32");
        assert_eq!((const_f32(&a, pull, "Min"), const_f32(&a, pull, "Max")), (0.0, 0.6));
        let gap: usize = src_of(&a, pull, 2, "Value").0 as usize;
        assert_eq!(a.el_name(gap), "QueryMathSubF32");
        let radius: usize = src_of(&a, gap, 2, "InputA").0 as usize;
        assert_eq!(a.prop_str(radius, "BlackboardKey"), Some("Enemy_MiddleBoss_BigOcto_MoveRadius"));
        assert_eq!(a.prop_s32(radius, "BlackboardType"), Some(1));
        let dist: usize = src_of(&a, gap, 2, "InputB").0 as usize;
        assert_eq!((a.prop_bool(dist, "IsCalcXZDistance"), a.prop_bool(dist, "IsCalcSquareDistance")), (Some(true), Some(false)));
        assert_eq!(a.el_name(src_of(&a, dist, 4, "FromVector").0 as usize), "QueryActorGetPosition");
        assert_eq!(a.el_name(src_of(&a, dist, 4, "ToVector").0 as usize), "QueryActorGetHomePosition");

        let top: Vec<(String, usize)> = kids_of(&a, crate::ainb::root(&a).unwrap());
        assert_eq!(top.len(), 7);
        let ramp: usize = top[5].1;
        assert_eq!(a.prop_str(ramp, "BlackboardKey"), Some("Enemy_MiddleBoss_BigOcto_MoveRadius"));
        assert_eq!(a.prop_bool(ramp, "ExecuteOnce"), Some(false));
        let (chase, out): (i16, i16) = src_of(&a, ramp, 2, "F32");
        let chase: usize = chase as usize;
        assert_eq!((a.el_name(chase), out), ("QueryMathChaseF32ToF32", 0));
        assert_eq!(src_of(&a, chase, 2, "FromVal").0 as usize, radius);
        assert_eq!(a.prop_str(src_of(&a, chase, 2, "ToVal").0 as usize, "BlackboardKey"), Some("Enemy_C_BigOcto_RadiusTarget"));
        assert_eq!(const_f32(&a, chase, "Speed"), 0.03);

        let timer: usize = top[6].1;
        assert_eq!((a.el_name(timer), a.prop_s32(timer, "ForcedResult")), ("SelectorGenericForceResult", Some(2)));
        let cycle: usize = kids_of(&a, timer)[0].1;
        assert_eq!((a.el_type(cycle), a.prop_bool(cycle, "IsLoop")), (2, Some(true)));
        let steps: Vec<(String, usize)> = kids_of(&a, cycle);
        assert_eq!((a.prop_f32(steps[0].1, "BaseFrameTime"), a.prop_f32(steps[0].1, "RandomTimeMax")), (Some(240.0), Some(180.0)));
        assert_eq!(a.prop_str(steps[1].1, "BlackboardKey"), Some("Enemy_C_BigOcto_RadiusTarget"));
        let pick: usize = src_of(&a, steps[1].1, 2, "F32").0 as usize;
        assert_eq!((const_f32(&a, pick, "Min"), const_f32(&a, pick, "Max")), (1.5, 4.5));
    }

    #[test]
    fn feat_deadhand_solo_recipes_apply_audit_and_open_in_view() {
        let Some(mut rf) = game() else { return };
        let (cs, nm): (crate::fight::cards::Cards, crate::fight::cards::Names) =
            (crate::fight::cards::Cards::load().unwrap(), crate::fight::cards::Names::load().unwrap());
        for name in ["Enemy_C_DeadHandSolo.json", "Enemy_C_DeadHandHand.json", "Enemy_C_DeadHandMob.json"] {
            let path: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors").join(name);
            let text: String = std::fs::read_to_string(&path).unwrap();
            let r: Recipe = crate::fight::recipe::parse(&text).unwrap();
            let es: Vec<Entry> = pack_of(&mut rf, &r.base);
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            for p in &ap.own {
                if p.ends_with(".ainb") {
                    let g: Ainb = Ainb::parse(&ap.entries.iter().find(|e| e.name == *p).unwrap().data).unwrap();
                    assert!(audit(&g).is_empty(), "{name} {p}: {:?}", audit(&g));
                }
            }
            let view: J = crate::fight::view::view(&crate::fight::view::Inputs { pack: &es, recipe: &r, cards: &cs, names: &nm, asb: None }, &mut rf);
            assert!(view.get("refusal").is_none_or(|v| matches!(v, J::Null)), "{name}: {view}");
        }
    }

    #[test]
    fn feat_hp_tier_growth_shrink_reaction_verb_and_kamikaze_strobe_on_chase_audit_clean() {
        let Some(mut rf) = game() else { return };
        let tt_es: Vec<Entry> = pack_of(&mut rf, "Enemy_Tektite_Red");
        let tt_r: Recipe = recipe_v2(
            "Enemy_C_TitanTektite",
            "Enemy_Tektite_Red",
            vec![Change::Behavior {
                id: "growth".to_string(),
                card: "hp_tier_growth".to_string(),
                values: vec![("shrink_reaction_verb".to_string(), J::Int(31))],
            }],
        );
        let tt_ap: Applied = apply_recipe(&tt_es, &tt_r, &mut rf).unwrap();
        let tt_util: &Entry = tt_ap.entries.iter().find(|e| e.name.ends_with(".utility.root.ainb") && e.name.contains("Enemy_C_TitanTektite")).unwrap();
        let tt_a: Ainb = Ainb::parse(&tt_util.data).unwrap();
        assert!(audit(&tt_a).is_empty(), "{:?}", audit(&tt_a));
        assert_eq!(tt_a.find_els("ExecuteBSASetActionVerb").len(), 4);

        let kk_es: Vec<Entry> = pack_of(&mut rf, "Enemy_Keese");
        let kk_r: Recipe = recipe_v2(
            "Enemy_C_KamikazeKeese",
            "Enemy_Keese",
            vec![Change::Behavior {
                id: "detonate".to_string(),
                card: "kamikaze_detonate".to_string(),
                values: vec![("strobe_on_chase".to_string(), J::Bool(true))],
            }],
        );
        let kk_ap: Applied = apply_recipe(&kk_es, &kk_r, &mut rf).unwrap();
        let kk_util: &Entry = kk_ap.entries.iter().find(|e| e.name.ends_with(".utility.root.ainb") && e.name.contains("Enemy_C_KamikazeKeese")).unwrap();
        let kk_a: Ainb = Ainb::parse(&kk_util.data).unwrap();
        assert!(audit(&kk_a).is_empty(), "{:?}", audit(&kk_a));
        assert!(kk_a.find_els("ExecuteSetModelExtraColor").len() >= 4);
    }

    #[test]
    fn feat_param_choices_and_notes_serialize_in_view_and_overview() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_MiddleBoss_BigOcto");
        let r: Recipe = recipe_v2(
            "Enemy_C_BigOcto",
            "Enemy_MiddleBoss_BigOcto",
            vec![Change::Behavior {
                id: "dg".to_string(),
                card: "damage_guard_tuning".to_string(),
                values: vec![("damage_ext".to_string(), J::from("None"))],
            }],
        );
        let (cs, nm): (crate::fight::cards::Cards, crate::fight::cards::Names) =
            (crate::fight::cards::Cards::load().unwrap(), crate::fight::cards::Names::load().unwrap());
        let view: J = crate::fight::view::view(&crate::fight::view::Inputs { pack: &es, recipe: &r, cards: &cs, names: &nm, asb: None }, &mut rf);
        let ov_bhs: &[J] = view.get("overview").and_then(|o| o.get("behaviors")).and_then(J::as_arr).unwrap();
        let dg_params: &[J] = ov_bhs[0].get("params").and_then(J::as_arr).unwrap();
        let dmg_ext: &J = dg_params.iter().find(|p| p.get("key").and_then(J::as_str) == Some("damage_ext")).unwrap();
        let choices: &[J] = dmg_ext.get("choices").and_then(J::as_arr).unwrap();
        assert!(choices.contains(&J::from("None")));
        assert!(choices.contains(&J::from("BigOcto")));
        assert!(dmg_ext.get("note").and_then(J::as_str).is_some_and(|s| !s.is_empty()));

        let cat: &[J] = view.get("behavior_cards").and_then(J::as_arr).unwrap();
        let beamos: &J = cat.iter().find(|c| c.get("id").and_then(J::as_str) == Some("beamos_statue_sleep")).unwrap();
        let cct: &J = beamos.get("params").and_then(J::as_arr).unwrap().iter().find(|p| p.get("key").and_then(J::as_str) == Some("cct_move_state")).unwrap();
        assert_eq!(cct.get("choices").and_then(J::as_arr).map(|a| a.len()), Some(3));
        assert!(cct.get("note").and_then(J::as_str).is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn feat_shockwave_hitbox_clones_projectile_and_sets_neutral_friendly_fire() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Moblin_Club");
        let r: Recipe = recipe_v2(
            "Enemy_C_MoblinClub",
            "Enemy_Moblin_Club",
            vec![Change::Behavior {
                id: "sw".to_string(),
                card: "shockwave_hitbox".to_string(),
                values: vec![("hits_enemies".to_string(), J::Bool(true))],
            }],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(!ap.extra_packs.iter().any(|p| p.actor == "Enemy_MoblinClub_ShockWave"));
        let sw: &crate::fight::apply::ExtraPack = ap.extra_packs.iter().find(|p| p.actor == "Enemy_C_MoblinClub_ShockWave").unwrap();
        assert_eq!(sw.donor.as_deref(), Some("Enemy_MoblinClub_ShockWave"));
        let sh: &Entry = sw.entries.iter().find(|e| e.name == "Component/SensorHitParam/Enemy_C_MoblinClub_ShockWave.game__component__SensorHitParam.bgyml").unwrap();
        let sh_y: By = By::parse(&sh.data).unwrap();
        assert_eq!(sh_y.root.get("IsThroughSameAffiliation"), Some(&Nd::Bool(false)));
        assert_eq!(sh_y.root.get("AttackIdSyncMethod"), Some(&Nd::U32(4_057_396_083)));
        assert_eq!(sh_y.root.get("IsForceUseDynamicObjOccluCheck"), Some(&Nd::Bool(false)));
        let rb: &Entry = sw.entries.iter().find(|e| e.name == "Phive/RigidBodySensorParam/Enemy_C_MoblinClub_ShockWave_AtkBody.phive__RigidBodySensorParam.bgyml").unwrap();
        let rb_y: By = By::parse(&rb.data).unwrap();
        assert_eq!(rb_y.root.get("LayerSensor").and_then(Nd::as_str), Some("AttackAll"));
        let cc: &Entry = sw.entries.iter().find(|e| e.name == "Phive/ContactCollectionSensorParam/Enemy_C_MoblinClub_ShockWave_AttackAllReceipt.phive__ContactCollectionSensorParam.bgyml").unwrap();
        let cc_y: By = By::parse(&cc.data).unwrap();
        assert_eq!(cc_y.root.get("LayerHitMask").and_then(Nd::as_str), Some("AttackAllReceipt"));
        let cs: &Entry = sw.entries.iter().find(|e| e.name == "Phive/ControllerSetParam/Enemy_C_MoblinClub_ShockWave.phive__ControllerSetParam.bgyml").unwrap();
        let cs_y: By = By::parse(&cs.data).unwrap();
        let fp: Option<&str> = cs_y.root.get("CColSensorNamePathAry").and_then(Nd::as_arr).and_then(|a| a.first()).and_then(|m| m.get("FilePath")).and_then(Nd::as_str);
        assert_eq!(fp, Some("Work/Phive/ContactCollectionSensorParam/Enemy_C_MoblinClub_ShockWave_AttackAllReceipt.phive__ContactCollectionSensorParam.gyml"));
        let ap_e: &Entry = sw.entries.iter().find(|e| e.name == "GameBalance/AttackParam/Enemy_C_MoblinClub_ShockWave.game__gamebalance__AttackParam.bgyml").unwrap();
        let ap_y: By = By::parse(&ap_e.data).unwrap();
        let atk0: &Nd = ap_y.root.get("AttackParams").and_then(Nd::as_arr).unwrap().first().unwrap();
        assert_eq!(atk0.get("AttackIdentifier").and_then(Nd::as_str), Some("MoblinClubShockWave"));
        assert_eq!(atk0.get("ForceOverwriteAffiliation"), Some(&Nd::U32(3_418_411_509)));
        let shooter_e: &Entry = ap.entries.iter().find(|e| e.name == "Component/ShooterParam/Enemy_C_MoblinClub.game__component__ShooterParam.bgyml").unwrap();
        let shooter_y: By = By::parse(&shooter_e.data).unwrap();
        let shooter_actor: Option<&str> = shooter_y.root.get("ShootableActorSettings").and_then(Nd::as_arr).and_then(|a| a.first()).and_then(|m| m.get("Actor")).and_then(Nd::as_str);
        assert_eq!(shooter_actor, Some("Work/Actor/Enemy_C_MoblinClub_ShockWave.engine__actor__ActorParam.gyml"));
        let own_sh: &Entry = ap.entries.iter().find(|e| e.name == "Component/SensorHitParam/Enemy_C_MoblinClub.game__component__SensorHitParam.bgyml").unwrap();
        let own_sh_y: By = By::parse(&own_sh.data).unwrap();
        assert_eq!(own_sh_y.root.get("IsThroughSameAffiliation"), Some(&Nd::Bool(true)));
        let bl: &[Nd] = own_sh_y.root.get("DamageBlackList").and_then(Nd::as_arr).unwrap();
        assert_eq!(bl.len(), 1);
        assert_eq!(bl[0].get("AttackIdentifier").and_then(Nd::as_arr).and_then(|a| a.first()).and_then(Nd::as_str), Some("MoblinClubShockWave"));
    }

    #[test]
    fn feat_tailpasaran_land_mode_respects_switches_and_rejects_bad_idle_as() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Tailpasaran");
        let off: Recipe = recipe_v2(
            "Enemy_C_Tailpasaran",
            "Enemy_Tailpasaran",
            vec![Change::Behavior {
                id: "land".to_string(),
                card: "tailpasaran_land_mode".to_string(),
                values: vec![
                    ("idle_as".to_string(), J::Str("".to_string())),
                    ("enable_tail_physics".to_string(), J::Bool(false)),
                    ("disable_ground_dive".to_string(), J::Bool(false)),
                    ("vulnerable_while_idle".to_string(), J::Bool(false)),
                    ("roam_while_idle".to_string(), J::Bool(false)),
                ],
            }],
        );
        let ap: Applied = apply_recipe(&es, &off, &mut rf).unwrap();
        let ai: &Entry = ap.entries.iter().find(|e| e.name == "AI/Enemy_C_Tailpasaran.root.ainb").unwrap();
        let a: Ainb = Ainb::parse(&ai.data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert_eq!(a.params[0].group(2).len(), 8);
        assert!(a.find_els(ONE_SHOT_AS).into_iter().any(|i| a.prop_str(i, AS_CMD) == Some("Wait")));
        let idle_eul: usize = a.params[0].group(2)[0].a as usize;
        let idle_update: usize = a.params[idle_eul].group(2)[1].a as usize;
        assert!(a.params[idle_update].group(2).iter().any(|p| a.el_name(p.a as usize) == "ExecuteInvincible"));
        let bad: Recipe = recipe_v2(
            "Enemy_C_Tailpasaran",
            "Enemy_Tailpasaran",
            vec![Change::Behavior {
                id: "land".to_string(),
                card: "tailpasaran_land_mode".to_string(),
                values: vec![("idle_as".to_string(), J::Str("NoSuchAnim".to_string()))],
            }],
        );
        assert!(matches!(apply_recipe(&es, &bad, &mut rf), Err(Fail::Refused(_))));
    }

    #[test]
    fn feat_can_hurt_other_enemies_rewires_iron_knuckle_and_handles_options() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_IronKnuckle_White");
        let r: Recipe = recipe_v2(
            "Enemy_C_KnuckleWhite",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "ff".to_string(),
                card: "can_hurt_other_enemies".to_string(),
                values: vec![("enabled".to_string(), J::Bool(true)), ("protect_self".to_string(), J::Bool(true))],
            }],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let actor_e: &Entry = ap.entries.iter().find(|e| e.name == pk::actor_file("Enemy_C_KnuckleWhite")).unwrap();
        let actor_y: By = By::parse(&actor_e.data).unwrap();
        let phys_ref: &str = actor_y.root.get("Components").and_then(|c| c.get("PhysicsRef")).and_then(Nd::as_str).unwrap();
        assert_eq!(phys_ref, "?Component/Physics/Enemy_C_KnuckleWhite.engine__component__PhysicsParam.bgyml");
        let phys_e: &Entry = ap.entries.iter().find(|e| e.name == "Component/Physics/Enemy_C_KnuckleWhite.engine__component__PhysicsParam.bgyml").unwrap();
        let phys_y: By = By::parse(&phys_e.data).unwrap();
        assert_eq!(phys_y.root.get("ControllerSetPath").and_then(Nd::as_str), Some("Work/Phive/ControllerSetParam/Enemy_C_KnuckleWhite.phive__ControllerSetParam.gyml"));
        let cs_e: &Entry = ap.entries.iter().find(|e| e.name == "Phive/ControllerSetParam/Enemy_C_KnuckleWhite.phive__ControllerSetParam.bgyml").unwrap();
        let cs_y: By = By::parse(&cs_e.data).unwrap();
        assert!(cs_y.root.get("RigidBodySensorNamePathAry").and_then(Nd::as_arr).unwrap().iter().any(|m| m.get("FilePath").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_C_KnuckleWhite_AtkAll_"))));
        assert!(cs_y.root.get("CColSensorNamePathAry").and_then(Nd::as_arr).unwrap().iter().any(|m| m.get("FilePath").and_then(Nd::as_str).is_some_and(|p| p.contains("Enemy_C_KnuckleWhite_AttackAllReceipt_"))));
        let ap_e: &Entry = ap.entries.iter().find(|e| e.name.contains("Enemy_C_KnuckleWhite") && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let ap_y: By = By::parse(&ap_e.data).unwrap();
        for atk in ap_y.root.get("AttackParams").and_then(Nd::as_arr).unwrap() {
            assert_eq!(atk.get("ForceOverwriteAffiliation"), Some(&Nd::U32(3_418_411_509)));
            assert!(atk.get("AttackIdentifier").and_then(Nd::as_str).is_some_and(|s| !s.is_empty()));
        }
        let sh_e: &Entry = ap.entries.iter().find(|e| e.name == "Component/SensorHitParam/Enemy_C_KnuckleWhite.game__component__SensorHitParam.bgyml").unwrap();
        let sh_y: By = By::parse(&sh_e.data).unwrap();
        assert_eq!(sh_y.root.get("IsThroughSameAffiliation"), Some(&Nd::Bool(true)));
        let bl: &[Nd] = sh_y.root.get("DamageBlackList").and_then(Nd::as_arr).unwrap();
        assert!(!bl.is_empty());

        let r_off: Recipe = recipe_v2(
            "Enemy_C_KnuckleOff",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "ff".to_string(),
                card: "can_hurt_other_enemies".to_string(),
                values: vec![("enabled".to_string(), J::Bool(false))],
            }],
        );
        let ap_off: Applied = apply_recipe(&es, &r_off, &mut rf).unwrap();
        assert!(ap_off.notes.is_empty());
        assert!(!ap_off.entries.iter().any(|e| e.name.contains("Enemy_C_KnuckleOff_AtkAll_")));

        let r_no_guard: Recipe = recipe_v2(
            "Enemy_C_KnuckleNoGuard",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "ff".to_string(),
                card: "can_hurt_other_enemies".to_string(),
                values: vec![("enabled".to_string(), J::Bool(true)), ("protect_self".to_string(), J::Bool(false))],
            }],
        );
        let ap_ng: Applied = apply_recipe(&es, &r_no_guard, &mut rf).unwrap();
        assert!(!ap_ng.entries.iter().any(|e| e.name == "Component/SensorHitParam/Enemy_C_KnuckleNoGuard.game__component__SensorHitParam.bgyml"));

        let mob_es: Vec<Entry> = pack_of(&mut rf, "Enemy_Moblin_Club");
        let r_both: Recipe = recipe_v2(
            "Enemy_C_MoblinBoth",
            "Enemy_Moblin_Club",
            vec![
                Change::Behavior {
                    id: "sw".to_string(),
                    card: "shockwave_hitbox".to_string(),
                    values: vec![("hits_enemies".to_string(), J::Bool(true))],
                },
                Change::Behavior {
                    id: "ff".to_string(),
                    card: "can_hurt_other_enemies".to_string(),
                    values: vec![("enabled".to_string(), J::Bool(true)), ("protect_self".to_string(), J::Bool(true))],
                },
            ],
        );
        let ap_both: Applied = apply_recipe(&mob_es, &r_both, &mut rf).unwrap();
        let sh_both: &Entry = ap_both.entries.iter().find(|e| e.name == "Component/SensorHitParam/Enemy_C_MoblinBoth.game__component__SensorHitParam.bgyml").unwrap();
        let sh_both_y: By = By::parse(&sh_both.data).unwrap();
        let bl_both: &[Nd] = sh_both_y.root.get("DamageBlackList").and_then(Nd::as_arr).unwrap();
        assert!(bl_both.len() >= 2, "expected both shockwave and melee attack IDs in DamageBlackList, got {}", bl_both.len());
    }

    #[test]
    fn feat_attack_element_handles_replace_append_none_and_invalid() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_IronKnuckle_White");
        let r: Recipe = recipe_v2(
            "Enemy_C_KnuckleWhite",
            "Enemy_IronKnuckle_White",
            vec![
                Change::Behavior {
                    id: "e1".to_string(),
                    card: "attack_element".to_string(),
                    values: vec![("element".to_string(), J::from("fire")), ("replace_existing".to_string(), J::Bool(false))],
                },
                Change::Behavior {
                    id: "e2".to_string(),
                    card: "attack_element".to_string(),
                    values: vec![("element".to_string(), J::from("fire_and_ice")), ("replace_existing".to_string(), J::Bool(false))],
                },
            ],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let ap_e: &Entry = ap.entries.iter().find(|e| e.name.contains("Enemy_C_KnuckleWhite") && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let ap_y: By = By::parse(&ap_e.data).unwrap();
        let atk0: &Nd = ap_y.root.get("AttackParams").and_then(Nd::as_arr).unwrap().first().unwrap();
        let elems: &[Nd] = atk0.get("DamageElements").and_then(Nd::as_arr).unwrap();
        assert_eq!(elems.iter().filter(|x| **x == Nd::U32(1_305_706_849)).count(), 1);
        assert_eq!(elems.iter().filter(|x| **x == Nd::U32(2_817_341_698)).count(), 1);

        let r_clear: Recipe = recipe_v2(
            "Enemy_C_KnuckleClear",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "e1".to_string(),
                card: "attack_element".to_string(),
                values: vec![("element".to_string(), J::from("none")), ("replace_existing".to_string(), J::Bool(true))],
            }],
        );
        let ap_clear: Applied = apply_recipe(&es, &r_clear, &mut rf).unwrap();
        let ap_ce: &Entry = ap_clear.entries.iter().find(|e| e.name.contains("Enemy_C_KnuckleClear") && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let ap_cy: By = By::parse(&ap_ce.data).unwrap();
        let atk_c0: &Nd = ap_cy.root.get("AttackParams").and_then(Nd::as_arr).unwrap().first().unwrap();
        assert_eq!(atk_c0.get("DamageElements"), Some(&Nd::Arr(Vec::new())));

        let r_noop: Recipe = recipe_v2(
            "Enemy_C_KnuckleNoop",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "e1".to_string(),
                card: "attack_element".to_string(),
                values: vec![("element".to_string(), J::from("none")), ("replace_existing".to_string(), J::Bool(false))],
            }],
        );
        let ap_noop: Applied = apply_recipe(&es, &r_noop, &mut rf).unwrap();
        assert!(!ap_noop.entries.iter().any(|e| e.name.contains("Enemy_C_KnuckleNoop") && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")));

        let r_bad: Recipe = recipe_v2(
            "Enemy_C_KnuckleBad",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "e1".to_string(),
                card: "attack_element".to_string(),
                values: vec![("element".to_string(), J::from("lightning"))],
            }],
        );
        assert!(apply_recipe(&es, &r_bad, &mut rf).is_err());
    }

    #[test]
    fn feat_behavior_card_heap_extra_sums_budgets() {
        let shooter: &BehaviorCardDef = find("attach_shooter_projectile").unwrap();
        let feint: &BehaviorCardDef = find("feint").unwrap();
        let chain: &BehaviorCardDef = find("attack_chain").unwrap();
        assert_eq!(shooter.heap_extra, 0x20000);
        assert_eq!(feint.heap_extra, 0x18000);
        assert_eq!(chain.heap_extra, 0);
        let changes: Vec<Change> = vec![
            Change::Behavior { id: "s".to_string(), card: "attach_shooter_projectile".to_string(), values: Vec::new() },
            Change::Behavior { id: "f".to_string(), card: "feint".to_string(), values: Vec::new() },
            Change::Behavior { id: "c".to_string(), card: "attack_chain".to_string(), values: Vec::new() },
        ];
        assert_eq!(heap_extra(&changes), 0x38000);
        assert_eq!(heap_extra(&[]), 0);
    }

    #[test]
    fn feat_every_catalog_behavior_card_mutates_pack_and_passes_audit() {
        let Some(mut rf) = game() else { return };
        let dir: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors");
        let mut paths: Vec<PB> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|d| d.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        paths.sort();
        let mut samples: std::collections::BTreeMap<String, (String, String, Vec<Change>, Change)> = std::collections::BTreeMap::new();
        for p in &paths {
            let text: String = std::fs::read_to_string(p).unwrap();
            let raw: Recipe = crate::fight::recipe::parse(&text).unwrap();
            let rec: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&raw).unwrap();
            for (idx, ch) in rec.changes.iter().enumerate() {
                if let Change::Behavior { card, values, .. } = ch {
                    let disabled: bool = values.iter().any(|(k, v)| k == "enabled" && *v == J::Bool(false));
                    let entry = || (rec.enemy.clone(), rec.base.clone(), rec.changes[..idx].to_vec(), ch.clone());
                    if disabled {
                        samples.entry(card.clone()).or_insert_with(entry);
                    } else if !samples.contains_key(card.as_str()) {
                        samples.insert(card.clone(), entry());
                    } else if let Some((_, _, _, Change::Behavior { values: prev, .. })) = samples.get(card.as_str()) {
                        if prev.iter().any(|(k, v)| k == "enabled" && *v == J::Bool(false)) {
                            samples.insert(card.clone(), entry());
                        }
                    }
                }
            }
        }
        for fallback in ["shooter_move", "gamedata_int_gte"] {
            samples.entry(fallback.to_string()).or_insert_with(|| {
                (
                    "Enemy_C_CardAudit".to_string(),
                    "Enemy_IronKnuckle_White".to_string(),
                    Vec::new(),
                    Change::Behavior { id: fallback.to_string(), card: fallback.to_string(), values: Vec::new() },
                )
            });
        }
        let all: &[BehaviorCardDef] = catalog();
        let missing: Vec<&str> = all.iter().filter(|d| !samples.contains_key(d.id)).map(|d| d.id).collect();
        assert!(missing.is_empty(), "catalog cards missing test samples: {:?}", missing);
        let mut packs: std::collections::BTreeMap<String, Vec<Entry>> = std::collections::BTreeMap::new();
        for def in all {
            let (enemy, base, prefix, ch): &(String, String, Vec<Change>, Change) = samples.get(def.id).unwrap();
            let es: &Vec<Entry> = packs.entry(base.clone()).or_insert_with(|| pack_of(&mut rf, base));
            let base_ap: Option<Applied> = if prefix.is_empty() {
                None
            } else {
                let r0: Recipe = recipe_v2(enemy, base, prefix.clone());
                Some(apply_recipe(es, &r0, &mut rf).unwrap_or_else(|e| panic!("prefix for {} on {} ({}) failed: {:?}", def.id, enemy, base, e)))
            };
            let before_entries: &[Entry] = base_ap.as_ref().map(|a| a.entries.as_slice()).unwrap_or(es.as_slice());
            let before: std::collections::BTreeMap<&str, &[u8]> = before_entries.iter().map(|e| (e.name.as_str(), e.data.as_slice())).collect();
            let before_extra: usize = base_ap.as_ref().map(|a| a.extra_packs.len()).unwrap_or(0);
            let before_own: usize = base_ap.as_ref().map(|a| a.own.len()).unwrap_or(0);
            let mut full: Vec<Change> = prefix.clone();
            full.push(ch.clone());
            let r: Recipe = recipe_v2(enemy, base, full);
            let ap: Applied = apply_recipe(es, &r, &mut rf).unwrap_or_else(|e| panic!("card {} on {} ({}) failed: {:?}", def.id, enemy, base, e));
            assert!(ap.notes.is_empty(), "card {} produced notes: {:?}", def.id, ap.notes);
            let mut mutated: usize = 0;
            for entry in &ap.entries {
                let changed: bool = before.get(entry.name.as_str()).map(|b| *b != entry.data.as_slice()).unwrap_or(true);
                if !changed {
                    continue;
                }
                mutated += 1;
                if entry.name.ends_with(".ainb") {
                    let parsed: Ainb = Ainb::parse(&entry.data).unwrap_or_else(|e| panic!("card {} invalid ainb {}: {:?}", def.id, entry.name, e));
                    let errs: Vec<String> = audit(&parsed);
                    assert!(errs.is_empty(), "card {} ainb audit failed on {}: {:?}", def.id, entry.name, errs);
                } else if entry.name.ends_with(".bgyml") {
                    By::parse(&entry.data).unwrap_or_else(|e| panic!("card {} invalid bgyml {}: {:?}", def.id, entry.name, e));
                }
            }
            let has_effect: bool = mutated > 0 || ap.extra_packs.len() > before_extra || ap.own.len() > before_own;
            assert!(has_effect, "card {} on {} ({}) produced no pack mutation", def.id, enemy, base);
        }
    }
}
