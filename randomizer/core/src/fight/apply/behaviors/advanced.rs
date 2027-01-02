use std::collections::BTreeSet as BS;

use super::{
    param_bool, param_f32, param_s32, param_str, BehaviorCardDef, ParamDef, ParamDefault,
};
use crate::ainb::build::Spec;
use crate::ainb::graft::{root as graph_root, SEQUENTIAL};
use crate::ainb::{Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::kit::{self, Graph as KitGraph};
use crate::custom_enemies::pack as pk;
use crate::custom_enemies::volvagia as vv;
use crate::custom_enemies::volvagia_die as vd;
use crate::difficulty::backup::{feed, mark, IDLE, LIFT, MAKE, MAT33, MAT34, PLACE, SPLIT, WAKE};
use crate::difficulty::hook::{both, flag, PARALLEL};
use crate::difficulty::respawn;
use crate::difficulty::spawn::OVER;
use crate::error::{Error as E, Res};
use crate::fight::apply::{
    find as find_entry, refd_opt, resolve_graph, Fail, Names, State, ACTOR_HOLDER, DEATH_PARAM,
};
use crate::fight::cards::{Tried, Type, Unit};
use crate::fight::recipe::{Graph, Kind, Refusal};
use crate::json::Json as J;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};

pub const BOSS_CLONE_ROAM_PARAMS: &[ParamDef] = &[
    ParamDef {
        key: "battle_presentation",
        title: "Battle Presentation Param",
        unit: Unit::Text,
        ty: Type::Str,
        default: ParamDefault::Str("Component/BattlePresentationParam/EnemyCommon.game__component__BattlePresentationParam.bgyml"),
        tried: Tried::Yes,
        choices: &[],
        note: "",
    },
    ParamDef { key: "death_procedures_class", title: "Death Procedures Class", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "blank_boss_events", title: "Blank Boss Cutscene Events", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "arena_scale", title: "Arena Distance Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
];

pub const CUSTOM_DEATH_FLEE_DROP_PARAMS: &[ParamDef] = &[
    ParamDef { key: "flee_as", title: "Flee AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Dive"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "flee_frames", title: "Flee Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(60.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "hide_model", title: "Hide Model Before Death Signal", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_actor", title: "Sleeping Drop Actor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Obj_Rupee_Purple"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "holder_key", title: "Actor Holder Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("RupeePurple"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_rise", title: "Drop Spawn Height Offset", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "force_up_drop", title: "Force Upward Drop", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
];

pub const HP_TIER_GROWTH_PARAMS: &[ParamDef] = &[
    ParamDef { key: "spawn_hp_delta", title: "Spawn HP Delta", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(-40), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_heal", title: "Growth Heal Amount", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_1", title: "Tier 1 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_2", title: "Tier 2 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(20), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_3", title: "Tier 3 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_4", title: "Tier 4 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(40), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "scale_1", title: "Tier 1 Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.7), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "scale_2", title: "Tier 2 Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.2), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "scale_3", title: "Tier 3 Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(2.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "scale_4", title: "Tier 4 Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(3.2), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "scale_5", title: "Tier 5 Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(4.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dmg_rate_1", title: "Tier 1 Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dmg_rate_2", title: "Tier 2 Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dmg_rate_3", title: "Tier 3 Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dmg_rate_4", title: "Tier 4 Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dmg_rate_5", title: "Tier 5 Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(2.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bulge_half_frames", title: "Bulge Half Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(24.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bulge_up_overshoot", title: "Bulge-Up Overshoot Ratio", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.3), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bulge_down_undershoot", title: "Bulge-Down Undershoot Ratio", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.9), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_cooldown_frames", title: "Growth Cooldown", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(180.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_windup_frames", title: "Growth Windup", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(30.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_windup_as", title: "Growth Windup AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Finding"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_true_prob", title: "Growth Roll True Weight", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.65), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "grow_false_prob", title: "Growth Roll False Weight", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.35), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "target_node_idx", title: "Target Query Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(11), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "target_node_out", title: "Target Query Output Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "shrink_reaction_verb", title: "Shrink Reaction Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(12), ParamDefault::S32(31), ParamDefault::S32(40)], note: "ActionVerb triggered on HP tier shrink (0 = off, 31 = JumpBack)." },
];

pub const DISCOVER_INTRO_HEAL_PARAMS: &[ParamDef] = &[
    ParamDef { key: "seq_node_idx", title: "Discover Sequential Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "hp_threshold", title: "Max HP Threshold", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "heal_amount", title: "Intro Heal Amount", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::Yes, choices: &[], note: "" },
];

pub const HP_TIER_JUMP_SCALING_PARAMS: &[ParamDef] = &[
    ParamDef { key: "tier_1", title: "Tier 1 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(10), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_2", title: "Tier 2 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(20), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_3", title: "Tier 3 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "tier_4", title: "Tier 4 Max HP", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(40), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_1", title: "Tier 1 Jump Value", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.4), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_2", title: "Tier 2 Jump Value", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.9), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_3", title: "Tier 3 Jump Value", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.8), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_4", title: "Tier 4 Jump Value", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(4.6), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_5", title: "Tier 5 Jump Value", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(5.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_speed_node", title: "Jump Speed Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(2), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_height_node", title: "Jump Height Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(37), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_atk_speed_node", title: "JumpAttack Speed Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "jump_atk_height_node", title: "JumpAttack Height Node Index", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(55), tried: Tried::Yes, choices: &[], note: "" },
];

pub const KAMIKAZE_DETONATE_PARAMS: &[ParamDef] = &[
    ParamDef { key: "arm_distance_m", title: "Arm Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "fuse_frames", title: "Fuse Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(25.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strobe_period_frames", title: "Strobe Period", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(6.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "poll_frames", title: "Proximity Poll Interval", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bomb_donor", title: "Bomb Chemistry Donor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(kit::BOMB_DONOR), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strobe_on_chase", title: "Strobe During Chase", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "When true, flashes the bomb strobe continuously during chase/dive before entering Arm Distance." },
];

pub const RETARGET_NPC_MODEL_PARAMS: &[ParamDef] = &[
    ParamDef { key: "donor_project", title: "Donor Model Project", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Npc_Hylia_WN_008"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "donor_fmdb", title: "Donor FMDB Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Npc_Hylia_WN_008"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "model_base", title: "Base ModelInfo Stem", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "anim_base", title: "Base AnimationParam Stem", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_ReDead"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "retarget_proj", title: "Retarget Animation Project", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_ReDead_Animation"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "physics_base", title: "Base Physics & Controller Stem", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_ReDead"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ridable_base", title: "Base RidableParam Stem", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Enemy_ReDead"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ridable_old_bone", title: "Original Ridable Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PlayerRide"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ridable_new_bone", title: "Replacement Ridable Bone", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Root"), tried: Tried::Yes, choices: &[], note: "" },
];

pub const VULNERABLE_ENEMY_VITALS_PARAMS: &[ParamDef] = &[
    ParamDef { key: "max_life", title: "Max Life", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vulnerable", title: "Strip Init Invincibility", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "patch_boss_damage", title: "Patch Boss Damage Extension", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "life_base", title: "Base LifeParam Stem", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "death_ref", title: "DeathRef Override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("?Component/DeathParam/EnemyCommon.game__component__DeathParam.bgyml"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "logic_ref", title: "ActorLogicNodeRef Override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Work/Logic/NodeDefinition/Node/ActorLogicSimpleActor.aidefn"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "game_data_ref", title: "ActorGameDataSetting Override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("?Component/ActorGameDataSetting/BancResetNoItemWarp.game__component__ActorGameDataSetting.bgyml"), tried: Tried::Yes, choices: &[], note: "" },
];

pub const PHANTOM_HAND_AMBUSH_PARAMS: &[ParamDef] = &[
    ParamDef { key: "guard_distance_m", title: "Guard Trigger Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(7.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "hand_scale", title: "Hand Scale", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.3), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "windup_frames", title: "Windup Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(35.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sweep_half_frames", title: "Half-Sweep Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(35.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sweep_speed_mps", title: "Sweep Speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(7.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "follow_frames", title: "Follow-Through Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(25.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "cooldown_frames", title: "Cooldown Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(90.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "poll_frames", title: "Proximity Poll Interval", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "sweep_left_dir", title: "Left Sweep Direction", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(4), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2), ParamDefault::S32(3), ParamDefault::S32(4), ParamDefault::S32(5)], note: "AttackDirection enum (0 = Front, 4 = Left, 5 = Right)." },
    ParamDef { key: "sweep_right_dir", title: "Right Sweep Direction", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(5), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2), ParamDefault::S32(3), ParamDefault::S32(4), ParamDefault::S32(5)], note: "AttackDirection enum (0 = Front, 4 = Left, 5 = Right)." },
    ParamDef { key: "sweep_attack_type", title: "Sweep Attack Type", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(3), tried: Tried::Yes, choices: &[ParamDefault::S32(0), ParamDefault::S32(1), ParamDefault::S32(2), ParamDefault::S32(3)], note: "AttackType enum (0 = Default, 3 = Heavy/Sweep)." },
    ParamDef { key: "sweep_damage_rate", title: "Sweep Damage Rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "idle_as", title: "Idle AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "windup_as", title: "Windup AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("ChopSt"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strike_as", title: "Strike AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Chop"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "follow_as", title: "Follow-Through AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("ChopEd"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "appear_fx_1", title: "Appear Effect 1", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PunchWind"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "appear_fx_2", title: "Appear Effect 2", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Hand_Trail"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strike_fx", title: "Strike Effect", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("ChopAttack"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "vanish_fx", title: "Vanish Effect", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("ShockWave_R"), tried: Tried::Yes, choices: &[], note: "" },
];

pub const HOMING_MISSILE_MIMIC_PARAMS: &[ParamDef] = &[
    ParamDef { key: "arm_distance_m", title: "Arm Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(7.5), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "flash_frames", title: "Pre-Launch Flash Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(35.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strobe_period_frames", title: "Strobe Period", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(6.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "climb_frames", title: "Climb Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(45.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "climb_speed_mps", title: "Climb Speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(7.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "dive_speed_mps", title: "Homing Dive Speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(10.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "impact_distance_m", title: "Impact Distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.2), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "max_dive_frames", title: "Max Dive Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(90.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "fuse_frames", title: "Detonation Fuse Duration", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "poll_frames", title: "Proximity Poll Interval", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "ignition_as", title: "Ignition AS Command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Launch_Ignition"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "bomb_donor", title: "Bomb Chemistry Donor", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(kit::BOMB_DONOR), tried: Tried::Yes, choices: &[], note: "" },
];

fn bad_val(def: &BehaviorCardDef, at: usize, msg: impl Into<String>) -> Fail {
    Refusal::new(Kind::BadValue, msg.into()).at_change(at).at_card(def.id).into()
}

fn event_condition(n: &Nd) -> Option<Nd> {
    match n.get(vv::CONDITION)? {
        Nd::U32(v) => Some(Nd::U32(*v)),
        Nd::I32(v) => Some(Nd::I32(*v)),
        _ => None,
    }
}

pub(super) fn apply_boss_clone_roam(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let battle_pres: String = param_str(def, values, "battle_presentation", at)?;
    let death_cls: String = param_str(def, values, "death_procedures_class", at)?;
    let blank_events: bool = param_bool(def, values, "blank_boss_events", at)?;
    let arena_scale: f32 = param_f32(def, values, "arena_scale", at)?;
    if !arena_scale.is_finite() || arena_scale <= 0.0 {
        return Err(bad_val(def, at, "boss_clone_roam: arena_scale must be positive and finite"));
    }

    if !battle_pres.is_empty() {
        find_entry(base_pack, &battle_pres)?;
        st.set_actor_ref("BattlePresentationRef", &battle_pres);
    }

    let death_old: String = st.resolve_and_wire_data(base_pack, n, DEATH_PARAM, at)?;
    let target_cls: &str = if death_cls.is_empty() { n.enemy.as_str() } else { death_cls.as_str() };
    let (_, dby): &mut (String, By) = st.bymls.get_mut(&death_old).ok_or(E::Format("boss_clone_roam: DeathParam missing"))?;
    dby.root.set(vv::PROCEDURES, Nd::Str(pk::work(&respawn::file(target_cls))));

    if let Some(gpt_old) = st.ensure_gpt(base_pack, n)? {
        if blank_events
            && let Some(boss_old) = refd_opt(base_pack, &gpt_old, "Components/DungeonBossCommonParam")
        {
            let boss_new: String = st.ensure_byml(base_pack, &boss_old, n.new(&boss_old))?;
            if let Some((_, gby)) = st.bymls.get_mut(&gpt_old)
                && let Some(c) = gby.root.get_mut("Components")
            {
                c.set("DungeonBossCommonParam", Nd::Str(format!("?{boss_new}")));
            }
            let (_, bby): &mut (String, By) = st.bymls.get_mut(&boss_old).ok_or(E::Format("boss_clone_roam: DungeonBossCommonParam missing"))?;
            let ev: &Nd = bby.root.get(vv::EVENTS).ok_or(E::Format("boss_clone_roam: boss parameters have no EventStartParameters"))?;
            let appear: &Nd = ev.get(vv::APPEAR).ok_or(E::Format("boss_clone_roam: boss parameters have no Appear event"))?;
            let die: &Nd = ev.get(vv::DIE).ok_or(E::Format("boss_clone_roam: boss parameters have no Die event"))?;
            let quiet: Nd = event_condition(appear).ok_or(E::Format("boss_clone_roam: Appear event has no start condition"))?;
            let loud: Nd = event_condition(die).ok_or(E::Format("boss_clone_roam: Die event has no start condition"))?;
            if quiet == loud {
                return Err(E::Format("boss_clone_roam: Appear and Die events start the same way").into());
            }
            let mut d: Nd = Nd::Map(Vec::new());
            d.set(vv::EVENT_NAME, Nd::Str(String::new()));
            d.set(vv::CONDITION, quiet);
            bby.root.set(vv::EVENTS, Nd::Map(vec![(vv::DIE.to_string(), d)]));
        }

        if let Some(volv_old) = refd_opt(base_pack, &gpt_old, "Components/DungeonBossVolvagiaParam") {
            let volv_new: String = st.ensure_byml(base_pack, &volv_old, n.new(&volv_old))?;
            if let Some((_, gby)) = st.bymls.get_mut(&gpt_old)
                && let Some(c) = gby.root.get_mut("Components")
            {
                c.set("DungeonBossVolvagiaParam", Nd::Str(format!("?{volv_new}")));
            }
            let (_, vby): &mut (String, By) = st.bymls.get_mut(&volv_old).ok_or(E::Format("boss_clone_roam: DungeonBossVolvagiaParam missing"))?;
            for k in vv::WIDE {
                let v: f32 = match vby.root.get(k) {
                    Some(Nd::F32(v)) => *v,
                    _ => return Err(E::Msg(format!("boss_clone_roam: Volvagia parameters have no {k}")).into()),
                };
                vby.root.set(k, Nd::F32(v * arena_scale));
            }
        }
    }

    Ok(())
}

fn xyz(x: f32, y: f32, z: f32) -> Vec<u8> {
    [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn pool_key(a: &mut Ainb, k: &str) -> Vec<u8> {
    a.pool.add(k).to_le_bytes().to_vec()
}

fn build_flee_seq(a: &mut Ainb, as_idx: usize, flee_frames: f32, hide_model: bool) -> Res<usize> {
    let s = |n: &str| -> String { format!("{} flee {n}", vd::SEED) };
    let wait: usize = a.add_node(
        &Spec::node(vd::COUNTER, &s("wait"))
            .prop(0, "ResultBeforeFinish", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultOnFinish", 2i32.to_le_bytes().to_vec())
            .prop(2, "BaseFrameTime", flee_frames.to_le_bytes().to_vec())
            .prop(2, "RandomTimeMax", 0.0f32.to_le_bytes().to_vec())
            .spare(2, "ElapsedFrameTime")
            .spare(2, "PercentComplete")
            .spare(2, "RemainingFrameTime"),
    )?;
    let hide: Option<usize> = if hide_model {
        Some(a.add_node(
            &Spec::node(vd::VISIBLE, &s("hide"))
                .prop(1, "ExecuteEveryFrame", flag(false))
                .idle(1, "IsVisible", flag(false)),
        )?)
    } else {
        None
    };
    let signal: usize = a.add_node(&Spec::node(vd::SIGNAL, &s("signal")))?;
    let done: usize = a.add_node(&Spec::node(IDLE, &s("done")))?;
    let seq_seed: String = s("seq");
    let mut seq: Spec = Spec::composite(SEQUENTIAL, &seq_seed)
        .prop(0, "BusyPolicy", 2i32.to_le_bytes().to_vec())
        .prop(0, "NumLoop", 0i32.to_le_bytes().to_vec())
        .prop(0, "PlayPolicy", 0i32.to_le_bytes().to_vec())
        .prop(0, "ResultPolicy", 0i32.to_le_bytes().to_vec())
        .prop(1, "IsDelayJudge", flag(false))
        .prop(1, "IsLoop", flag(false))
        .prop(1, "IsUpdateNextInFrame", flag(true))
        .kid(as_idx, "")
        .kid(wait, "");
    if let Some(h) = hide {
        seq = seq.kid(h, "");
    }
    seq = seq.kid(signal, "").kid(done, "");
    a.add_node(&seq)
}

fn build_wake_drop_nodes(a: &mut Ainb, holder_key: &str, drop_rise: f32, force_up_drop: bool) -> Res<usize> {
    let s = |n: &str| -> String { format!("{} rupee {n}", vd::SEED) };
    let k: Vec<u8> = pool_key(a, holder_key);
    let place: usize = a.add_node(&Spec::query(PLACE, &s("place")).out_ptr("Mat34F", MAT34))?;
    let split: usize = a.add_node(&Spec::query(SPLIT, &s("split")).linked_ptr("Matrix34f", MAT34, place).out(4, "Translation").spare_ptr("Rotation", MAT33))?;
    feed(a, place, split, "Mat34F")?;
    let lift: usize = a.add_node(&Spec::query(LIFT, &s("lift")).linked(4, "InputA", split, 0).constant(4, "InputB", xyz(0.0, drop_rise, 0.0)).out(4, "Result"))?;
    feed(a, split, lift, "Translation")?;
    let make: usize = a.add_node(&Spec::query(MAKE, &s("make")).out_ptr("OverwriteParam", OVER))?;
    let up_key: Vec<u8> = pool_key(a, vd::UP_DROP);
    let up: usize = a.add_node(&mark(&s("up"), up_key, force_up_drop, make))?;
    feed(a, make, up, "OverwriteParam")?;
    let wake: usize = a.add_node(
        &Spec::node(WAKE, &s("wake"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsForeachActor", flag(false))
            .idle(0, "Index", vec![0; 4])
            .constant(3, "Key", k.clone())
            .linked(4, "Pos", lift, 0)
            .idle(4, "Scale", xyz(1.0, 1.0, 1.0))
            .linked_ptr("OverwriteParam", OVER, up)
            .idle_ptr("Rot", MAT33),
    )?;
    feed(a, lift, wake, "Result")?;
    feed(a, up, wake, "OverwriteParam")?;
    let cut: usize = a.add_node(
        &Spec::node(vd::DISCONNECT, &s("let go"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "IsForeachActor", flag(false))
            .idle(0, "Index", vec![0; 4])
            .constant(3, "Key", k),
    )?;
    a.add_node(&both(&s("drop"), wake, cut))
}

pub(super) fn apply_custom_death_flee_drop(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let flee_as: String = param_str(def, values, "flee_as", at)?;
    let flee_frames: f32 = param_f32(def, values, "flee_frames", at)?;
    let hide_model: bool = param_bool(def, values, "hide_model", at)?;
    let drop_actor: String = param_str(def, values, "drop_actor", at)?;
    let holder_key: String = param_str(def, values, "holder_key", at)?;
    let drop_rise: f32 = param_f32(def, values, "drop_rise", at)?;
    let force_up_drop: bool = param_bool(def, values, "force_up_drop", at)?;
    if !flee_frames.is_finite() || flee_frames < 0.0 {
        return Err(bad_val(def, at, "custom_death_flee_drop: flee_frames must be non-negative and finite"));
    }
    if !drop_rise.is_finite() {
        return Err(bad_val(def, at, "custom_death_flee_drop: drop_rise must be finite"));
    }

    let with_drop: bool = !drop_actor.is_empty() && !holder_key.is_empty();
    if with_drop {
        let holder_old: String = st.resolve_and_wire_data(base_pack, n, ACTOR_HOLDER, at)?;
        let (_, hby): &mut (String, By) = st.bymls.get_mut(&holder_old).ok_or(E::Format("custom_death_flee_drop: ActorHolderParam missing"))?;
        let held: &mut Nd = hby.root.get_mut(vd::HELD).ok_or(E::Format("custom_death_flee_drop: ActorHolderParam has no ActorHoldSettings"))?;
        if held.get(&holder_key).is_some() {
            return Err(E::Msg(format!("custom_death_flee_drop: holder already holds {holder_key}")).into());
        }
        let entry: Nd = Nd::Map(vec![
            ("Actor".to_string(), Nd::Str(format!("Work/Actor/{drop_actor}.engine__actor__ActorParam.gyml"))),
            ("AvoidFarDeleteType".to_string(), Nd::U32(vd::FAR_KEEP)),
            ("DependencyWithHolder".to_string(), Nd::U32(vd::WITH_HOLDER)),
            (vd::RECREATE.to_string(), Nd::Bool(false)),
            ("IsEnableSleepDeleteWithHolder".to_string(), Nd::Bool(true)),
        ]);
        held.set(&holder_key, entry);
    }

    let die_old: String = resolve_graph(base_pack, n, &Graph::Interrupt("die".to_string()))?;
    let die_new: String = st.ensure_ainb(base_pack, n, &die_old)?;
    st.repoint_ainb(base_pack, n, &die_old, &die_new, &mut BS::new())?;

    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&die_old).ok_or(E::Format("custom_death_flee_drop: interruptdie graph missing"))?;
    let top: usize = graph_root(a).ok_or(E::Format("custom_death_flee_drop: interruptdie graph has no root"))?;
    let ours: usize = [vd::DISCONNECT, WAKE, vd::VISIBLE, vd::SIGNAL].iter().map(|nm| a.find_els(nm).len()).sum();
    if a.el_type(top) != PARALLEL || ours > 0 {
        return Err(E::Format("custom_death_flee_drop: interruptdie graph is not a plain parallel").into());
    }
    let as_idx: usize = a.params[top]
        .group(2)
        .first()
        .map(|p| p.a as usize)
        .ok_or(E::Format("custom_death_flee_drop: interruptdie graph has no first child"))?;
    if as_idx >= a.els.len() || a.el_name(as_idx) != vd::AS_STOP {
        return Err(E::Format("custom_death_flee_drop: interruptdie graph does not open with ExecuteStopAndPlayAS").into());
    }
    a.set_prop_str(as_idx, "ASCommand", &flee_as)?;
    a.set_prop_bool(as_idx, "BusyUntilFinish", false)?;
    let seq: usize = build_flee_seq(a, as_idx, flee_frames, hide_model)?;
    let empty: u32 = a.pool.add("");
    a.params[top].remove_plug(2, 0)?;
    a.params[top].add_plug(2, 0, Plug { a: seq as u32, b: empty, extra: Vec::new() })?;
    if with_drop {
        let pair: usize = build_wake_drop_nodes(a, &holder_key, drop_rise, force_up_drop)?;
        let idx: usize = a.params[top].group(2).len();
        a.params[top].add_plug(2, idx, Plug { a: pair as u32, b: empty, extra: Vec::new() })?;
    }
    Ok(())
}

pub(super) fn apply_hp_tier_growth(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let spawn_hp_delta: i32 = param_s32(def, values, "spawn_hp_delta", at)?;
    let grow_heal: i32 = param_s32(def, values, "grow_heal", at)?;
    let tiers: [i32; 4] = [
        param_s32(def, values, "tier_1", at)?,
        param_s32(def, values, "tier_2", at)?,
        param_s32(def, values, "tier_3", at)?,
        param_s32(def, values, "tier_4", at)?,
    ];
    let scales: [f32; 5] = [
        param_f32(def, values, "scale_1", at)?,
        param_f32(def, values, "scale_2", at)?,
        param_f32(def, values, "scale_3", at)?,
        param_f32(def, values, "scale_4", at)?,
        param_f32(def, values, "scale_5", at)?,
    ];
    let dmg_rates: [f32; 5] = [
        param_f32(def, values, "dmg_rate_1", at)?,
        param_f32(def, values, "dmg_rate_2", at)?,
        param_f32(def, values, "dmg_rate_3", at)?,
        param_f32(def, values, "dmg_rate_4", at)?,
        param_f32(def, values, "dmg_rate_5", at)?,
    ];
    let bulge_half: f32 = param_f32(def, values, "bulge_half_frames", at)?;
    let up_over: f32 = param_f32(def, values, "bulge_up_overshoot", at)?;
    let down_under: f32 = param_f32(def, values, "bulge_down_undershoot", at)?;
    let cooldown_f: f32 = param_f32(def, values, "grow_cooldown_frames", at)?;
    let windup_f: f32 = param_f32(def, values, "grow_windup_frames", at)?;
    let windup_as: String = param_str(def, values, "grow_windup_as", at)?;
    let true_prob: f32 = param_f32(def, values, "grow_true_prob", at)?;
    let false_prob: f32 = param_f32(def, values, "grow_false_prob", at)?;
    let target_idx: i32 = param_s32(def, values, "target_node_idx", at)?;
    let target_out: i32 = param_s32(def, values, "target_node_out", at)?;
    let shrink_verb: i32 = param_s32(def, values, "shrink_reaction_verb", at)?;
    if shrink_verb < 0 {
        return Err(bad_val(def, at, "hp_tier_growth: shrink_reaction_verb must be non-negative"));
    }

    if grow_heal <= 0 {
        return Err(bad_val(def, at, "hp_tier_growth: grow_heal must be positive"));
    }
    if tiers[0] <= 0 || tiers.windows(2).any(|w| w[0] >= w[1]) {
        return Err(bad_val(def, at, "hp_tier_growth: tiers must be positive and strictly increasing"));
    }
    if scales.iter().chain(dmg_rates.iter()).any(|x| !x.is_finite() || *x <= 0.0) {
        return Err(bad_val(def, at, "hp_tier_growth: scales and dmg_rates must be positive and finite"));
    }
    for (nm, v) in [
        ("bulge_half_frames", bulge_half),
        ("bulge_up_overshoot", up_over),
        ("bulge_down_undershoot", down_under),
        ("grow_cooldown_frames", cooldown_f),
        ("grow_windup_frames", windup_f),
    ] {
        if !v.is_finite() || v <= 0.0 {
            return Err(bad_val(def, at, format!("hp_tier_growth: {nm} must be positive and finite")));
        }
    }
    if !true_prob.is_finite() || !false_prob.is_finite() || true_prob < 0.0 || false_prob < 0.0 || true_prob + false_prob <= 0.0 {
        return Err(bad_val(def, at, "hp_tier_growth: grow probabilities must be non-negative with positive sum"));
    }
    let t_idx: usize = usize::try_from(target_idx).map_err(|_| bad_val(def, at, "hp_tier_growth: target_node_idx must be non-negative"))?;
    let t_out: i16 = i16::try_from(target_out).map_err(|_| bad_val(def, at, "hp_tier_growth: target_node_out out of i16 range"))?;

    let util_old: String = resolve_graph(base_pack, n, &Graph::Utility)?;
    let util_new: String = st.ensure_ainb(base_pack, n, &util_old)?;
    st.repoint_ainb(base_pack, n, &util_old, &util_new, &mut BS::new())?;

    let (np, ainb): (String, Ainb) = st.ainbs.remove(&util_old).ok_or(E::Format("hp_tier_growth: utility graph missing"))?;
    let patched: Ainb = kit::attach_parallel_ainb(ainb, "tt root", |g: &mut KitGraph| {
        g.assert_el_name(t_idx, "QueryTargetGetTargetInfoActor")?;
        let life: usize = g.query_life("tt u life")?;
        let dmg: usize = g.is_damaged("tt u dmg")?;
        let clamp: usize = g.heal_life("tt spawn clamp", spawn_hp_delta)?;

        let t1_steady: usize = g.change_scale("tt t1 steady", scales[0])?;
        let t1_bulge: usize = g.bulge_scale("tt t1 down", scales[1], scales[0] * down_under, scales[0], bulge_half)?;
        let t1_down: usize = if shrink_verb > 0 {
            let react: usize = g.set_action_verb("tt t1 shrink react", shrink_verb, 2)?;
            g.parallel("tt t1 dn par", 0, 0, &[t1_bulge, react])?
        } else {
            t1_bulge
        };
        let t1_sc: usize = g.bool_switch("tt t1 dir", 1, dmg, t1_down, t1_steady)?;
        let t1_atk: usize = g.setup_attack("tt t1 atk", 0, 0, dmg_rates[0])?;
        let t1: usize = g.parallel("tt t1", 0, 0, &[t1_sc, t1_atk])?;

        let mut tier_nodes: Vec<usize> = vec![t1];
        for idx in 1..4 {
            let up_sc: usize = g.bulge_scale(&format!("tt t{idx} up"), scales[idx - 1], scales[idx] * up_over, scales[idx], bulge_half)?;
            let flash_gl: usize = g.glow(&format!("tt t{idx} fl"), true, false)?;
            let flash_done: usize = g.dummy(&format!("tt t{idx} fl done"))?;
            let flash: usize = g.frame_counter(&format!("tt t{idx} fl fc"), bulge_half * 2.0, false, flash_gl, flash_done)?;
            let up: usize = g.parallel(&format!("tt t{idx} up par"), 0, 0, &[up_sc, flash])?;
            let down_bulge: usize = g.bulge_scale(&format!("tt t{idx} dn"), scales[idx + 1], scales[idx] * down_under, scales[idx], bulge_half)?;
            let down: usize = if shrink_verb > 0 {
                let react: usize = g.set_action_verb(&format!("tt t{idx} shrink react"), shrink_verb, 2)?;
                g.parallel(&format!("tt t{idx} dn par"), 0, 0, &[down_bulge, react])?
            } else {
                down_bulge
            };
            let sc: usize = g.bool_switch(&format!("tt t{idx} dir"), 1, dmg, down, up)?;
            let atk: usize = g.setup_attack(&format!("tt t{idx} atk"), 0, 0, dmg_rates[idx])?;
            tier_nodes.push(g.parallel(&format!("tt t{idx}"), 0, 0, &[sc, atk])?);
        }

        let t5_sc: usize = g.bulge_scale("tt t5 up", scales[3], scales[4] * up_over, scales[4], bulge_half)?;
        let t5_gl: usize = g.glow("tt t5 rage", true, false)?;
        let t5_atk: usize = g.setup_attack("tt t5 atk", 0, 0, dmg_rates[4])?;
        let t5: usize = g.parallel("tt t5", 0, 0, &[t5_sc, t5_gl, t5_atk])?;
        tier_nodes.push(t5);

        let dispatch: usize = g.life_tier("tt tier", life, &tiers, &tier_nodes)?;

        let cooldown: usize = g.wait_frames("tt grow cd", cooldown_f)?;
        let windup_as_node: usize = g.as_play("tt grow windup", &windup_as)?;
        let windup_gl: usize = g.glow("tt grow gl", true, false)?;
        let windup_t: usize = g.wait_frames("tt grow wt", windup_f)?;
        let windup: usize = g.parallel("tt grow wu par", 1, 0, &[windup_as_node, windup_gl, windup_t])?;
        let heal: usize = g.heal_life("tt grow heal", grow_heal)?;
        let grow_seq: usize = g.sequential("tt grow seq", false, &[windup, heal])?;
        let cancel: usize = g.set_success("tt grow cancel")?;
        let grow_move: usize = g.bool_switch("tt grow int", 0, dmg, cancel, grow_seq)?;
        let no_grow: usize = g.set_success("tt grow skip")?;
        let roll: usize = g.random_branch("tt grow roll", true_prob, false_prob, grow_move, no_grow)?;
        let max_skip: usize = g.set_success("tt grow max")?;
        let gated: usize = g.less_or_equal_s32("tt grow cap", life, 1, tiers[3], roll, max_skip)?;
        let grow_loop: usize = g.sequential("tt grow loop", true, &[cooldown, gated])?;
        let calm_idle: usize = g.dummy("tt grow calm")?;
        let engaged_grow: usize = g.bool_switch_out("tt grow seen", 0, t_idx, t_out, grow_loop, calm_idle)?;

        let live: usize = g.parallel("tt util live", 0, 0, &[dispatch, engaged_grow])?;
        g.sequential("tt util seq", false, &[clamp, live])
    })?;
    st.ainbs.insert(util_old, (np, patched));
    Ok(())
}

pub(super) fn apply_discover_intro_heal(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let seq_idx_i: i32 = param_s32(def, values, "seq_node_idx", at)?;
    let hp_threshold: i32 = param_s32(def, values, "hp_threshold", at)?;
    let heal_amount: i32 = param_s32(def, values, "heal_amount", at)?;
    if heal_amount <= 0 {
        return Err(bad_val(def, at, "discover_intro_heal: heal_amount must be positive"));
    }
    let seq_idx: usize = usize::try_from(seq_idx_i).map_err(|_| bad_val(def, at, "discover_intro_heal: seq_node_idx must be non-negative"))?;

    let disc_old: String = resolve_graph(base_pack, n, &Graph::Fight("Discover".to_string()))?;
    let disc_new: String = st.ensure_ainb(base_pack, n, &disc_old)?;
    st.repoint_ainb(base_pack, n, &disc_old, &disc_new, &mut BS::new())?;

    let (np, ainb): (String, Ainb) = st.ainbs.remove(&disc_old).ok_or(E::Format("discover_intro_heal: discover graph missing"))?;
    let mut g: KitGraph = KitGraph::from_ainb(ainb);
    g.assert_el_type(seq_idx, SEQUENTIAL)?;
    let life: usize = g.query_life("tt disc life")?;
    let heal: usize = g.heal_life("tt disc intro", heal_amount)?;
    let skip: usize = g.dummy("tt disc skip")?;
    let intro: usize = g.less_or_equal_s32("tt disc check", life, 1, hp_threshold, heal, skip)?;
    g.append_kid(seq_idx, intro, "")?;
    st.ainbs.insert(disc_old, (np, g.into_ainb()));
    Ok(())
}

fn patch_jump_ainb(ainb: Ainb, tag: &str, speed_node: usize, height_node: usize, tiers: &[i32; 4], jump_vals: &[f32; 5]) -> Res<Ainb> {
    let mut g: KitGraph = KitGraph::from_ainb(ainb);
    g.assert_el_name(speed_node, "QueryApproachSpeed")?;
    g.assert_el_name(height_node, "QueryTektiteGetJumpHight")?;
    let life: usize = g.query_life(&format!("{tag} life"))?;
    let val: usize = g.tier_f32_query(&format!("{tag} val"), life, tiers, jump_vals)?;
    g.relink_f32_input(speed_node, "DesiredSpeed", val, 0)?;
    g.relink_f32_input(height_node, "JumpHight", val, 0)?;
    g.relink_f32_input(height_node, "Speed", val, 0)?;
    Ok(g.into_ainb())
}

pub(super) fn apply_hp_tier_jump_scaling(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let tiers: [i32; 4] = [
        param_s32(def, values, "tier_1", at)?,
        param_s32(def, values, "tier_2", at)?,
        param_s32(def, values, "tier_3", at)?,
        param_s32(def, values, "tier_4", at)?,
    ];
    let jump_vals: [f32; 5] = [
        param_f32(def, values, "jump_1", at)?,
        param_f32(def, values, "jump_2", at)?,
        param_f32(def, values, "jump_3", at)?,
        param_f32(def, values, "jump_4", at)?,
        param_f32(def, values, "jump_5", at)?,
    ];
    if tiers[0] <= 0 || tiers.windows(2).any(|w| w[0] >= w[1]) {
        return Err(bad_val(def, at, "hp_tier_jump_scaling: tiers must be positive and strictly increasing"));
    }
    if jump_vals.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return Err(bad_val(def, at, "hp_tier_jump_scaling: jump values must be positive and finite"));
    }
    let j_spd: usize = usize::try_from(param_s32(def, values, "jump_speed_node", at)?).map_err(|_| bad_val(def, at, "hp_tier_jump_scaling: invalid jump_speed_node"))?;
    let j_hgt: usize = usize::try_from(param_s32(def, values, "jump_height_node", at)?).map_err(|_| bad_val(def, at, "hp_tier_jump_scaling: invalid jump_height_node"))?;
    let ja_spd: usize = usize::try_from(param_s32(def, values, "jump_atk_speed_node", at)?).map_err(|_| bad_val(def, at, "hp_tier_jump_scaling: invalid jump_atk_speed_node"))?;
    let ja_hgt: usize = usize::try_from(param_s32(def, values, "jump_atk_height_node", at)?).map_err(|_| bad_val(def, at, "hp_tier_jump_scaling: invalid jump_atk_height_node"))?;

    for (name, tag, spd, hgt) in [("Jump", "tt jmp", j_spd, j_hgt), ("JumpAttack", "tt jatk", ja_spd, ja_hgt)] {
        let old: String = resolve_graph(base_pack, n, &Graph::Action(name.to_string()))?;
        let new_p: String = st.ensure_ainb(base_pack, n, &old)?;
        st.repoint_ainb(base_pack, n, &old, &new_p, &mut BS::new())?;
        let (np, ainb): (String, Ainb) = st.ainbs.remove(&old).ok_or(E::Format("hp_tier_jump_scaling: jump graph missing"))?;
        let patched: Ainb = patch_jump_ainb(ainb, tag, spd, hgt, &tiers, &jump_vals)?;
        st.ainbs.insert(old, (np, patched));
    }
    Ok(())
}

fn u32_of(n: &Nd, key: &str) -> Option<u32> {
    match n.get(key) {
        Some(Nd::U32(v)) => Some(*v),
        Some(Nd::I32(v)) => u32::try_from(*v).ok(),
        _ => None,
    }
}

fn attach_bomb_support(
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    donor_name: &str,
    who: &str,
) -> Result<(), Fail> {
    let donor: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(donor_name))?)?;
    let donor_actor: String = pk::actor_file(donor_name);
    let donor_chem_path: String = refd_opt(&donor, &donor_actor, "Components/ChemicalRef")
        .ok_or_else(|| E::Msg(format!("{who}: {donor_name} has no ChemicalRef")))?;
    let donor_chem: By = By::parse(&find_entry(&donor, &donor_chem_path)?.data)?;
    let bomb_obj: Nd = donor_chem
        .root
        .get("Object")
        .and_then(Nd::as_arr)
        .and_then(|objs| objs.iter().find(|o| o.get("Name").and_then(Nd::as_str) == Some(kit::BOMB_OBJECT)))
        .cloned()
        .ok_or_else(|| E::Msg(format!("{who}: {donor_name} ChemicalParam has no {}", kit::BOMB_OBJECT)))?;

    let base_actor: String = pk::actor_file(&n.base);
    let chem_old: String = refd_opt(base_pack, &base_actor, "Components/ChemicalRef")
        .ok_or_else(|| E::Msg(format!("{who}: {} has no ChemicalRef", n.base)))?;
    let chem_new: String = st.ensure_byml(base_pack, &chem_old, kit::chem_file(&n.enemy))?;
    st.set_actor_ref("ChemicalRef", &chem_new);
    let (_, chem_by): &mut (String, By) = st.bymls.get_mut(&chem_old).ok_or(E::Format("attach_bomb_support: ChemicalParam missing"))?;
    let Nd::Arr(objs) = chem_by.root.get_mut("Object").ok_or(E::Format("attach_bomb_support: ChemicalParam has no Object array"))? else {
        return Err(E::Format("attach_bomb_support: ChemicalParam Object is not an array").into());
    };
    if objs.iter().any(|o| o.get("Name").and_then(Nd::as_str) == Some(kit::BOMB_OBJECT)) {
        return Err(E::Msg(format!("{who}: {chem_old} already has a {} object", kit::BOMB_OBJECT)).into());
    }
    objs.push(bomb_obj);

    for f in kit::BOMB_FILES {
        let e: &Entry = find_entry(&donor, f)?;
        st.add_raw(f.to_string(), e.data.clone());
    }

    let donor_gpt: String = refd_opt(&donor, &donor_actor, "Components/GameParameterTableRef")
        .ok_or_else(|| E::Msg(format!("{who}: {donor_name} has no GameParameterTableRef")))?;
    let donor_atk_path: String = refd_opt(&donor, &donor_gpt, "Components/gamebalance_AttackParam")
        .ok_or_else(|| E::Msg(format!("{who}: {donor_name} has no gamebalance_AttackParam")))?;
    let donor_atk_entry: &Entry = find_entry(&donor, &donor_atk_path)?;
    let donor_atk: By = By::parse(&donor_atk_entry.data)?;
    let blast: Nd = donor_atk
        .root
        .get("AttackParams")
        .and_then(Nd::as_arr)
        .and_then(|ps| {
            ps.iter()
                .find(|p| u32_of(p, "AttackType") == Some(kit::BOMB_ATTACK_TYPE) && u32_of(p, "DamageType") == Some(kit::BOMB_DAMAGE_TYPE))
        })
        .cloned()
        .ok_or_else(|| E::Msg(format!("{who}: {donor_name} AttackParam has no bomb blast entry")))?;

    let gpt_old: String = refd_opt(base_pack, &base_actor, "Components/GameParameterTableRef")
        .ok_or_else(|| E::Msg(format!("{who}: {} has no GameParameterTableRef", n.base)))?;
    let gpt_new: String = st.ensure_byml(base_pack, &gpt_old, kit::table_file(&n.enemy))?;
    st.set_actor_ref("GameParameterTableRef", &gpt_new);
    let atk_dst: String = match refd_opt(base_pack, &gpt_old, "Components/gamebalance_AttackParam") {
        Some(atk_old) => {
            let dst: String = st.ensure_byml(base_pack, &atk_old, kit::attack_file(&n.enemy))?;
            let (_, aby): &mut (String, By) = st.bymls.get_mut(&atk_old).ok_or(E::Format("attach_bomb_support: AttackParam missing"))?;
            let Nd::Arr(ps) = aby.root.get_mut("AttackParams").ok_or(E::Format("attach_bomb_support: AttackParam has no AttackParams"))? else {
                return Err(E::Format("attach_bomb_support: AttackParams is not an array").into());
            };
            ps.push(blast);
            dst
        }
        None => {
            st.add_raw(donor_atk_path.clone(), donor_atk_entry.data.clone());
            donor_atk_path
        }
    };
    if let Some((_, gby)) = st.bymls.get_mut(&gpt_old)
        && let Some(c) = gby.root.get_mut("Components")
    {
        c.set("gamebalance_AttackParam", Nd::Str(format!("?{atk_dst}")));
    }

    Ok(())
}

pub(super) fn apply_kamikaze_detonate(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let arm_dist: f32 = param_f32(def, values, "arm_distance_m", at)?;
    let fuse_f: f32 = param_f32(def, values, "fuse_frames", at)?;
    let strobe_f: f32 = param_f32(def, values, "strobe_period_frames", at)?;
    let poll_f: f32 = param_f32(def, values, "poll_frames", at)?;
    let donor_name: String = param_str(def, values, "bomb_donor", at)?;
    let strobe_on_chase: bool = param_bool(def, values, "strobe_on_chase", at)?;

    if !arm_dist.is_finite() || arm_dist <= 0.0 {
        return Err(bad_val(def, at, "kamikaze_detonate: arm_distance_m must be positive and finite"));
    }
    for (nm, v) in [("fuse_frames", fuse_f), ("strobe_period_frames", strobe_f), ("poll_frames", poll_f)] {
        if !v.is_finite() || v < 1.0 {
            return Err(bad_val(def, at, format!("kamikaze_detonate: {nm} must be at least 1 frame")));
        }
    }

    let util_old: String = resolve_graph(base_pack, n, &Graph::Utility)?;
    let util_new: String = st.ensure_ainb(base_pack, n, &util_old)?;
    st.repoint_ainb(base_pack, n, &util_old, &util_new, &mut BS::new())?;

    let (np, ainb): (String, Ainb) = st.ainbs.remove(&util_old).ok_or(E::Format("kamikaze_detonate: utility graph missing"))?;
    let patched: Ainb = kit::attach_parallel_ainb(ainb, "kk root", |g: &mut KitGraph| {
        let det: usize = g.detonate_and_die("kk det", fuse_f, strobe_f)?;
        let poll: usize = g.wait_frames("kk poll", poll_f)?;
        let arm: usize = g.when_within("kk arm", arm_dist, det, poll)?;
        let watch: usize = g.sequential("kk watch", true, &[arm])?;
        if strobe_on_chase {
            let chase_strobe: usize = g.strobe_glow("kk chase strobe", strobe_f)?;
            g.parallel("kk watch strobe", 0, 0, &[watch, chase_strobe])
        } else {
            Ok(watch)
        }
    })?;
    st.ainbs.insert(util_old, (np, patched));

    attach_bomb_support(base_pack, rf, n, st, &donor_name, "kamikaze_detonate")
}

fn check_safe_token(def: &BehaviorCardDef, at: usize, who: &str, name: &str, val: &str) -> Result<(), Fail> {
    if val.is_empty() || val.contains('/') || val.contains('\\') || val.contains("..") {
        return Err(bad_val(def, at, format!("{who}: invalid {name} '{val}'")));
    }
    Ok(())
}

pub(super) fn apply_retarget_npc_model(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let donor_project: String = param_str(def, values, "donor_project", at)?;
    let donor_fmdb: String = param_str(def, values, "donor_fmdb", at)?;
    let model_base: String = param_str(def, values, "model_base", at)?;
    let anim_base: String = param_str(def, values, "anim_base", at)?;
    let retarget_proj: String = param_str(def, values, "retarget_proj", at)?;
    let physics_base: String = param_str(def, values, "physics_base", at)?;
    let ridable_base: String = param_str(def, values, "ridable_base", at)?;
    let ridable_old_bone: String = param_str(def, values, "ridable_old_bone", at)?;
    let ridable_new_bone: String = param_str(def, values, "ridable_new_bone", at)?;

    check_safe_token(def, at, "retarget_npc_model", "donor_project", &donor_project)?;
    check_safe_token(def, at, "retarget_npc_model", "donor_fmdb", &donor_fmdb)?;
    if !ridable_base.is_empty() {
        check_safe_token(def, at, "retarget_npc_model", "ridable_new_bone", &ridable_new_bone)?;
    }

    let m_stem: &str = if model_base.is_empty() { n.base.as_str() } else { model_base.as_str() };
    let a_stem: &str = if anim_base.is_empty() { n.base.as_str() } else { anim_base.as_str() };
    let p_stem: &str = if physics_base.is_empty() { n.base.as_str() } else { physics_base.as_str() };

    let m_old: String = kit::model_file(m_stem);
    let m_new: String = st.ensure_byml(base_pack, &m_old, kit::model_file(&n.enemy))?;
    if let Some((_, my)) = st.bymls.get_mut(&m_old) {
        my.root.set("ModelProjectName", Nd::Str(donor_project));
        my.root.set("FmdbName", Nd::Str(donor_fmdb));
        my.root.set("ModelVariationAnims", Nd::Arr(Vec::new()));
    }
    st.set_actor_ref("ModelInfoRef", &m_new);

    let a_src: &Entry = find_entry(base_pack, &kit::anim_file(a_stem))?;
    let a_bytes: Vec<u8> = kit::patch_retarget_anim(&a_src.data, &retarget_proj)?;
    let a_new: String = kit::anim_file(&n.enemy);
    st.add_own_raw(a_new.clone(), a_bytes);
    st.set_actor_ref("AnimationRef", &a_new);

    let cs_src: &Entry = find_entry(base_pack, &kit::cs_file(p_stem))?;
    let cs_bytes: Vec<u8> = kit::strip_cloth(&cs_src.data)?;
    let cs_new: String = kit::cs_file(&n.enemy);
    st.add_own_raw(cs_new.clone(), cs_bytes);

    let p_old: String = kit::physics_file(p_stem);
    let p_new: String = st.ensure_byml(base_pack, &p_old, kit::physics_file(&n.enemy))?;
    if let Some((_, phy)) = st.bymls.get_mut(&p_old) {
        phy.root.set("ControllerSetPath", Nd::Str(pk::work(&cs_new)));
    }
    st.set_actor_ref("PhysicsRef", &p_new);

    if !ridable_base.is_empty() {
        let r_old: String = kit::ridable_file(&ridable_base);
        let mut rby: By = By::parse(&find_entry(base_pack, &r_old)?.data)?;
        let replaced: usize = kit::replace_exact(&mut rby.root, &ridable_old_bone, &ridable_new_bone);
        if replaced == 0 {
            return Err(E::Msg(format!("retarget_npc_model: RidableParam {ridable_base} has no bone {ridable_old_bone}")).into());
        }
        let r_new: String = kit::ridable_file(&n.enemy);
        st.bymls.insert(format!("inplace:{r_old}"), (r_old, rby.clone()));
        st.bymls.insert(r_new.clone(), (r_new.clone(), rby));
        st.set_actor_ref("RidableRef", &r_new);
    }

    Ok(())
}

pub(super) fn apply_vulnerable_enemy_vitals(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let max_life: i32 = param_s32(def, values, "max_life", at)?;
    let vulnerable: bool = param_bool(def, values, "vulnerable", at)?;
    let patch_boss_damage: bool = param_bool(def, values, "patch_boss_damage", at)?;
    let life_base: String = param_str(def, values, "life_base", at)?;
    let death_ref: String = param_str(def, values, "death_ref", at)?;
    let logic_ref: String = param_str(def, values, "logic_ref", at)?;
    let game_data_ref: String = param_str(def, values, "game_data_ref", at)?;

    if max_life < 1 {
        return Err(bad_val(def, at, "vulnerable_enemy_vitals: max_life must be at least 1"));
    }

    let life_old: String = if !life_base.is_empty() {
        kit::life_file(&life_base)
    } else {
        n.life.clone().ok_or_else(|| E::Msg(format!("vulnerable_enemy_vitals: {} has no LifeParam", n.base)))?
    };

    let lp_dst: String = if max_life == 1 {
        let lp_path: String = kit::ONE_LIFE_FILE.to_string();
        if base_pack.iter().any(|e| e.name == lp_path) {
            return Err(E::Msg(format!("vulnerable_enemy_vitals: pack already has {lp_path}")).into());
        }
        st.add_raw(lp_path.clone(), kit::one_life()?);
        lp_path
    } else {
        let lp_path: String = kit::life_params_file(&n.enemy);
        let lp_by: By = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![("MaxLife".to_string(), Nd::I32(max_life))]),
        };
        st.bymls.insert(lp_path.clone(), (lp_path.clone(), lp_by));
        lp_path
    };

    let life_new: String = st.ensure_byml(base_pack, &life_old, kit::life_file(&n.enemy))?;
    st.set_actor_ref("LifeRef", &life_new);

    let dmg_new: Option<String> = if patch_boss_damage {
        let dsrc_path: String = if !life_base.is_empty() {
            kit::damage_params_file(&life_base)
        } else {
            refd_opt(base_pack, &life_old, "DamageParameters").unwrap_or_else(|| kit::damage_params_file(&n.base))
        };
        let dsrc: &Entry = find_entry(base_pack, &dsrc_path)?;
        let old: [u8; 4] = kit::BOSS_DAMAGE_EXT.to_le_bytes();
        let new_b: [u8; 4] = kit::ENEMY_DAMAGE_EXT.to_le_bytes();
        let hits: Vec<usize> = dsrc.data.windows(4).enumerate().filter_map(|(i, w)| (w == old).then_some(i)).collect();
        if hits.len() != 1 {
            return Err(E::Msg(format!("vulnerable_enemy_vitals: expected 1 BOSS_DAMAGE_EXT hit in {dsrc_path}, found {}", hits.len())).into());
        }
        let mut patched: Vec<u8> = dsrc.data.clone();
        patched[hits[0]..hits[0] + 4].copy_from_slice(&new_b);
        let ddst: String = kit::damage_params_file(&n.enemy);
        st.add_own_raw(ddst.clone(), patched);
        Some(ddst)
    } else {
        None
    };

    if let Some((_, ly)) = st.bymls.get_mut(&life_old) {
        if vulnerable
            && let Nd::Map(ref mut entries) = ly.root
        {
            entries.retain(|(k, _)| k != "InitInvincibilityType" && k != "IsDamagedWhileInvincibile");
        }
        if let Some(ddst) = dmg_new {
            ly.root.set("DamageParameters", Nd::Str(pk::work(&ddst)));
        }
        ly.root.set("LifeParameters", Nd::Str(pk::work(&lp_dst)));
    }

    if !death_ref.is_empty() {
        st.set_actor_ref_raw("DeathRef", death_ref);
    }
    if !logic_ref.is_empty() {
        st.set_actor_ref_raw("ActorLogicNodeRef", logic_ref);
    }
    if !game_data_ref.is_empty() {
        st.set_actor_ref_raw("ActorGameDataSetting", game_data_ref);
    }
    Ok(())
}

fn timed_kit(g: &mut KitGraph, tag: &str, frames: f32, during: usize) -> Res<usize> {
    let done: usize = g.set_success(&format!("{tag} done"))?;
    g.frame_counter(tag, frames, false, during, done)
}

fn sweep_kit(g: &mut KitGraph, tag: &str, direction: i32, atk_type: i32, dmg_rate: f32, speed_mps: f32, frames: f32) -> Res<usize> {
    let atk: usize = g.setup_attack(&format!("{tag} atk"), direction, atk_type, dmg_rate)?;
    let vel: usize = g.cct_velocity(&format!("{tag} vel"), [speed_mps, 0.0, 0.0])?;
    let body: usize = g.parallel(&format!("{tag} body"), 0, 0, &[atk, vel])?;
    timed_kit(g, tag, frames, body)
}

pub(super) fn apply_phantom_hand_ambush(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let guard_dist: f32 = param_f32(def, values, "guard_distance_m", at)?;
    let hand_scale: f32 = param_f32(def, values, "hand_scale", at)?;
    let windup_f: f32 = param_f32(def, values, "windup_frames", at)?;
    let sweep_half_f: f32 = param_f32(def, values, "sweep_half_frames", at)?;
    let sweep_spd: f32 = param_f32(def, values, "sweep_speed_mps", at)?;
    let follow_f: f32 = param_f32(def, values, "follow_frames", at)?;
    let cooldown_f: f32 = param_f32(def, values, "cooldown_frames", at)?;
    let poll_f: f32 = param_f32(def, values, "poll_frames", at)?;
    let sweep_l: i32 = param_s32(def, values, "sweep_left_dir", at)?;
    let sweep_r: i32 = param_s32(def, values, "sweep_right_dir", at)?;
    let sweep_ty: i32 = param_s32(def, values, "sweep_attack_type", at)?;
    let sweep_dmg: f32 = param_f32(def, values, "sweep_damage_rate", at)?;
    let idle_as: String = param_str(def, values, "idle_as", at)?;
    let windup_as: String = param_str(def, values, "windup_as", at)?;
    let strike_as: String = param_str(def, values, "strike_as", at)?;
    let follow_as: String = param_str(def, values, "follow_as", at)?;
    let appear_fx_1: String = param_str(def, values, "appear_fx_1", at)?;
    let appear_fx_2: String = param_str(def, values, "appear_fx_2", at)?;
    let strike_fx: String = param_str(def, values, "strike_fx", at)?;
    let vanish_fx: String = param_str(def, values, "vanish_fx", at)?;

    for (nm, val) in [("guard_distance_m", guard_dist), ("hand_scale", hand_scale), ("sweep_speed_mps", sweep_spd), ("sweep_damage_rate", sweep_dmg)] {
        if !val.is_finite() || val <= 0.0 {
            return Err(bad_val(def, at, format!("phantom_hand_ambush: {nm} must be positive and finite")));
        }
    }
    for (nm, val) in [
        ("windup_frames", windup_f),
        ("sweep_half_frames", sweep_half_f),
        ("follow_frames", follow_f),
        ("cooldown_frames", cooldown_f),
        ("poll_frames", poll_f),
    ] {
        if !val.is_finite() || val < 1.0 {
            return Err(bad_val(def, at, format!("phantom_hand_ambush: {nm} must be at least 1 frame")));
        }
    }

    let brain_old: String = resolve_graph(base_pack, n, &Graph::Brain(None))?;
    let util_old: String = resolve_graph(base_pack, n, &Graph::Utility)?;
    let brain_raw: &[u8] = &find_entry(base_pack, &brain_old)?.data;
    let util_raw: &[u8] = &find_entry(base_pack, &util_old)?.data;

    let mut ug: KitGraph = KitGraph::from_base(util_raw)?;
    let scale: usize = ug.change_scale("bh scale", hand_scale)?;
    let wait0: usize = ug.oneshot_as("bh wait0", &idle_as)?;

    let mut strike: Vec<usize> = Vec::new();
    for key in [appear_fx_1.as_str(), appear_fx_2.as_str()] {
        if !key.is_empty() {
            strike.push(ug.emit_fx(&format!("bh appear {key}"), key)?);
        }
    }
    strike.push(ug.set_visible("bh show", true)?);
    strike.push(ug.oneshot_as("bh chop st", &windup_as)?);
    let wind_hold: usize = ug.dummy("bh windup hold")?;
    strike.push(timed_kit(&mut ug, "bh windup", windup_f, wind_hold)?);
    strike.push(ug.oneshot_as("bh chop", &strike_as)?);
    if !strike_fx.is_empty() {
        strike.push(ug.emit_fx("bh strike", &strike_fx)?);
    }
    strike.push(sweep_kit(&mut ug, "bh sweep l", sweep_l, sweep_ty, sweep_dmg, sweep_spd, sweep_half_f)?);
    strike.push(sweep_kit(&mut ug, "bh sweep r", sweep_r, sweep_ty, sweep_dmg, -sweep_spd, sweep_half_f)?);
    strike.push(ug.oneshot_as("bh chop ed", &follow_as)?);
    let follow_hold: usize = ug.dummy("bh follow hold")?;
    strike.push(timed_kit(&mut ug, "bh follow", follow_f, follow_hold)?);
    if !vanish_fx.is_empty() {
        strike.push(ug.emit_fx("bh vanish", &vanish_fx)?);
    }
    strike.push(ug.oneshot_as("bh wait1", &idle_as)?);
    strike.push(ug.set_visible("bh hide", false)?);
    let cool_lens: usize = ug.lens_truth_visibility("bh cool")?;
    strike.push(timed_kit(&mut ug, "bh cooldown", cooldown_f, cool_lens)?);
    let attack: usize = ug.sequential("bh attack", false, &strike)?;

    let lurk_lens: usize = ug.lens_truth_visibility("bh lurk")?;
    let lurk: usize = timed_kit(&mut ug, "bh lurk", poll_f, lurk_lens)?;
    let guard: usize = ug.when_within("bh guard", guard_dist, attack, lurk)?;
    let watch: usize = ug.sequential("bh watch", true, &[guard])?;
    let life: usize = ug.sequential("bh life", false, &[wait0, watch])?;
    let u_top: usize = ug.parallel("bh top", 0, 0, &[scale, life])?;
    let util_ainb: Ainb = ug.set_root(u_top)?;

    let mut bg: KitGraph = KitGraph::from_base(brain_raw)?;
    let perc: usize = bg.find("Common.MinimumPerceptionSetTarget.module")?;
    let wait: usize = bg.wait_frames("bh perc wait", poll_f)?;
    let b_top: usize = bg.sequential("bh brain", true, &[perc, wait])?;
    let brain_ainb: Ainb = bg.set_root(b_top)?;

    let mut ag: KitGraph = KitGraph::from_base(brain_raw)?;
    let hold: usize = ag.dummy("bh action hold")?;
    let action_ainb: Ainb = ag.set_root(hold)?;

    let brain_dst: String = format!("AI/{}.brain.root.ainb", n.enemy);
    let action_dst: String = format!("AI/{}.action.root.ainb", n.enemy);
    let util_dst: String = format!("AI/{}.utility.root.ainb", n.enemy);
    let action_key: String = n.root.clone().unwrap_or_else(|| action_dst.clone());

    st.ainbs.insert(brain_old, (brain_dst.clone(), brain_ainb));
    st.ainbs.insert(action_key, (action_dst.clone(), action_ainb));
    st.ainbs.insert(util_old, (util_dst.clone(), util_ainb));

    let bsa_key: String = st
        .ensure_bsa(base_pack, n)?
        .ok_or_else(|| E::Msg(format!("phantom_hand_ambush: {} has no BSAParam", n.base)))?;
    if let Some((_, by)) = st.bymls.get_mut(&bsa_key) {
        for (slot, dst) in [
            ("BrainAinPath", brain_dst.as_str()),
            ("ActionSlotMainAin", action_dst.as_str()),
            ("UtilityAinPath", util_dst.as_str()),
        ] {
            if by.root.get(slot).is_none() {
                return Err(E::Msg(format!("phantom_hand_ambush: BSAParam has no {slot}")).into());
            }
            by.root.set(slot, Nd::Str(kit::ain_work(dst)));
        }
    }

    Ok(())
}

pub(super) fn apply_homing_missile_mimic(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let arm_dist: f32 = param_f32(def, values, "arm_distance_m", at)?;
    let flash_f: f32 = param_f32(def, values, "flash_frames", at)?;
    let strobe_f: f32 = param_f32(def, values, "strobe_period_frames", at)?;
    let climb_f: f32 = param_f32(def, values, "climb_frames", at)?;
    let climb_spd: f32 = param_f32(def, values, "climb_speed_mps", at)?;
    let dive_spd: f32 = param_f32(def, values, "dive_speed_mps", at)?;
    let impact_dist: f32 = param_f32(def, values, "impact_distance_m", at)?;
    let max_dive_f: f32 = param_f32(def, values, "max_dive_frames", at)?;
    let fuse_f: f32 = param_f32(def, values, "fuse_frames", at)?;
    let poll_f: f32 = param_f32(def, values, "poll_frames", at)?;
    let ignition_as: String = param_str(def, values, "ignition_as", at)?;
    let donor_name: String = param_str(def, values, "bomb_donor", at)?;

    for (nm, val) in [
        ("arm_distance_m", arm_dist),
        ("climb_speed_mps", climb_spd),
        ("dive_speed_mps", dive_spd),
        ("impact_distance_m", impact_dist),
    ] {
        if !val.is_finite() || val <= 0.0 {
            return Err(bad_val(def, at, format!("homing_missile_mimic: {nm} must be positive and finite")));
        }
    }
    for (nm, val) in [
        ("flash_frames", flash_f),
        ("strobe_period_frames", strobe_f),
        ("climb_frames", climb_f),
        ("max_dive_frames", max_dive_f),
        ("fuse_frames", fuse_f),
        ("poll_frames", poll_f),
    ] {
        if !val.is_finite() || val < 1.0 {
            return Err(bad_val(def, at, format!("homing_missile_mimic: {nm} must be at least 1 frame")));
        }
    }

    let root_old: String = resolve_graph(base_pack, n, &Graph::Root)?;
    let root_raw: &[u8] = &find_entry(base_pack, &root_old)?.data;
    let mut g: KitGraph = KitGraph::from_base(root_raw)?;
    let lod: usize = g.lod_forbid("mg lod")?;
    let talk: usize = g.disable_talk("mg talk")?;
    let strobe: usize = g.strobe_glow("mg flash strobe", strobe_f)?;
    let flashed: usize = g.set_success("mg flashed")?;
    let flash: usize = g.frame_counter("mg flash", flash_f, false, strobe, flashed)?;
    let cue: usize = g.oneshot_as("mg cue", &ignition_as)?;
    let lift: usize = g.set_velocity("mg lift", [0.0, climb_spd, 0.0])?;
    let lift_hold: usize = g.dummy("mg lift hold")?;
    let rising: usize = g.parallel("mg rising", 0, 0, &[cue, lift, lift_hold])?;
    let climbed: usize = g.set_success("mg climbed")?;
    let climb: usize = g.frame_counter("mg climb", climb_f, false, rising, climbed)?;
    let dive: usize = g.homing_dive("mg dive", dive_spd, impact_dist, max_dive_f)?;
    let boom: usize = g.detonate_and_die("mg det", fuse_f, strobe_f)?;
    let attack: usize = g.sequential("mg attack", false, &[talk, flash, climb, dive, boom])?;
    let poll: usize = g.wait_frames("mg poll", poll_f)?;
    let near: usize = g.when_within("mg arm", arm_dist, attack, poll)?;
    let run: usize = g.sequential("mg loop", true, &[near])?;
    let top: usize = g.parallel("mg root", 0, 0, &[lod, run])?;
    let root_ainb: Ainb = g.set_root(top)?;

    let root_dst: String = format!("AI/{}.root.ainb", n.enemy);
    st.ainbs.insert(root_old, (root_dst.clone(), root_ainb));

    let base_actor: String = pk::actor_file(&n.base);
    let info_old: String = refd_opt(base_pack, &base_actor, "Components/AIInfoRef")
        .ok_or_else(|| E::Msg(format!("homing_missile_mimic: {} has no AIInfoRef", n.base)))?;
    let info_new: String = st.ensure_byml(base_pack, &info_old, kit::ai_info_file(&n.enemy))?;
    if let Some((_, iy)) = st.bymls.get_mut(&info_old) {
        iy.root.set("RootAIRef", Nd::Str(kit::ain_work(&root_dst)));
    }
    st.set_actor_ref("AIInfoRef", &info_new);

    attach_bomb_support(base_pack, rf, n, st, &donor_name, "homing_missile_mimic")
}
