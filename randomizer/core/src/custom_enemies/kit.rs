use crate::ainb::build::{Spec, QUERY};
use crate::ainb::graft::SEQUENTIAL;
use crate::ainb::{Ainb, Plug};
use crate::byml::{Byml, Node};
use crate::difficulty::fx;
use crate::difficulty::hook::{flag, PARALLEL, SWITCH};
use crate::error::{Error as E, Res};

const COLOR4F: &str = "sead::Color4f";
const LINK_EXTRA: usize = 8;
const F32_INSZ: usize = 16;
const F32: usize = 2;
const VEC3: usize = 4;

pub const BOMB_DONOR: &str = "Enemy_BabyDodongo";
pub const BOMB_OBJECT: &str = "Bomb";
pub const BOMB_ATTACK_TYPE: u32 = 3069107721;
pub const BOMB_DAMAGE_TYPE: u32 = 3237216321;
pub const BOMB_DEATH_REASON: i32 = 10;
pub const BOMB_FILES: [&str; 4] = [
    "Chemical/MaterialParam/Enemy_DodongoCommon.game__chm__MaterialParam.bgyml",
    "Chemical/MaterialParam/enemy00.game__chm__MaterialParam.bgyml",
    "Chemical/ElementParam/BombFruit_ExplodeBlast.game__chm__ElementParam.bgyml",
    "Chemical/ElementParam/DefaultExplodeBlast.game__chm__ElementParam.bgyml",
];

fn vec3(v: [f32; 3]) -> Vec<u8> {
    v.iter().flat_map(|c| c.to_le_bytes()).collect()
}

pub fn life_file(name: &str) -> String {
    format!("Component/LifeParam/{name}.game__component__LifeParam.bgyml")
}

pub fn life_params_file(name: &str) -> String {
    format!("Life/LifeParameters/{name}.game__life__LifeParameters.bgyml")
}

pub fn model_file(name: &str) -> String {
    format!("Component/ModelInfo/{name}.engine__component__ModelInfo.bgyml")
}

pub fn anim_file(name: &str) -> String {
    format!("Component/AnimationParam/{name}.engine__component__AnimationParam.bgyml")
}

pub fn physics_file(name: &str) -> String {
    format!("Component/Physics/{name}.engine__component__PhysicsParam.bgyml")
}

pub fn cs_file(name: &str) -> String {
    format!("Phive/ControllerSetParam/{name}.phive__ControllerSetParam.bgyml")
}

pub fn ridable_file(name: &str) -> String {
    format!("Component/RidableParam/{name}.game__component__RidableParam.bgyml")
}

pub fn replace_exact(n: &mut Node, from: &str, to: &str) -> usize {
    match n {
        Node::Str(s) if s == from => {
            *s = to.to_string();
            1
        }
        Node::Arr(items) => items.iter_mut().map(|x| replace_exact(x, from, to)).sum(),
        Node::Map(pairs) => pairs.iter_mut().map(|(_, v)| replace_exact(v, from, to)).sum(),
        _ => 0,
    }
}

pub fn strip_cloth(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if let Node::Map(ref mut entries) = y.root {
        entries.retain(|(k, _)| {
            !k.starts_with("Cloth")
                && k != "HelperBoneControlBoneGroup"
                && k != "LookIKControllerNamePathAry"
                && k != "LookingControllerNamePathAry"
        });
    }
    y.write()
}

pub fn patch_retarget_anim(base: &[u8], retarget_proj: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let Node::Arr(items) = y.root.get_mut("AnimationResources").ok_or(E::Format("custom enemy kit: AnimationParam has no AnimationResources"))? else {
        return Err(E::Format("custom enemy kit: AnimationResources is not an array"));
    };
    let mut hits: usize = 0;
    for item in items.iter_mut() {
        if item.get("ModelProjectName").and_then(Node::as_str) == Some(retarget_proj) {
            item.set("IsRetarget", Node::Bool(true));
            item.set("RetargetModel", Node::Str("Skeleton".to_string()));
            hits += 1;
        }
    }
    if hits == 0 {
        return Err(E::Msg(format!("custom enemy kit: AnimationResources has no {retarget_proj}")));
    }
    y.write()
}

fn byml_map(pairs: Vec<(&str, Node)>) -> Res<Vec<u8>> {
    let by: Byml = Byml {
        version: 7,
        big: false,
        root: Node::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
    };
    by.write()
}

pub fn ain_work(path: &str) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    format!("Work/AI/Root/Enemy/{}.ain", file.strip_suffix(".ainb").unwrap_or(file))
}

pub fn ai_info_file(name: &str) -> String {
    format!("AI/AIInfo/{name}.engine__actor__AIInfo.bgyml")
}

pub const ONE_LIFE_FILE: &str = "Life/LifeParameters/Keese.game__life__LifeParameters.bgyml";
pub const BOSS_DAMAGE_EXT: u32 = 1239484967;
pub const ENEMY_DAMAGE_EXT: u32 = 3823789079;

pub fn damage_params_file(name: &str) -> String {
    format!("Life/DamageParameters/{name}.game__life__DamageParameters.bgyml")
}

pub fn one_life() -> Res<Vec<u8>> {
    byml_map(vec![
        ("LifeGameDataSyncParam", Node::Str(String::new())),
        ("MaxLife", Node::I32(1)),
        ("MaxLifeAlternateSettings", Node::Map(Vec::new())),
    ])
}

pub fn chem_file(name: &str) -> String {
    format!("Component/ChemicalParam/{name}.game__component__ChemicalParam.bgyml")
}

pub fn attack_file(name: &str) -> String {
    format!("GameBalance/AttackParam/{name}.game__gamebalance__AttackParam.bgyml")
}

pub fn table_file(name: &str) -> String {
    format!("GameParameter/GameParameterTable/{name}.engine__actor__GameParameterTable.bgyml")
}

pub struct Graph {
    a: Ainb,
}

impl Graph {
    pub fn from_base(raw: &[u8]) -> Res<Self> {
        Ok(Self { a: Ainb::parse(raw)? })
    }

    pub fn from_ainb(a: Ainb) -> Self {
        Self { a }
    }

    pub fn into_ainb(self) -> Ainb {
        self.a
    }

    pub fn find(&self, cls: &str) -> Res<usize> {
        self.a
            .find_els(cls)
            .into_iter()
            .next()
            .ok_or_else(|| E::Msg(format!("custom enemy kit: graph has no {cls}")))
    }

    pub fn parallel(&mut self, seed: &str, end_policy: i32, result_policy: i32, kids: &[usize]) -> Res<usize> {
        let mut sp: Spec = Spec::composite(PARALLEL, seed)
            .prop(0, "EndPolicy", end_policy.to_le_bytes().to_vec())
            .prop(0, "ResultPolicy", result_policy.to_le_bytes().to_vec());
        for k in kids {
            sp = sp.kid(*k, "");
        }
        self.a.add_node(&sp)
    }

    pub fn sequential(&mut self, seed: &str, is_loop: bool, kids: &[usize]) -> Res<usize> {
        let mut sp: Spec = Spec::composite(SEQUENTIAL, seed)
            .prop(0, "BusyPolicy", 0i32.to_le_bytes().to_vec())
            .prop(1, "IsDelayJudge", flag(false))
            .prop(1, "IsLoop", flag(is_loop))
            .prop(1, "IsUpdateNextInFrame", flag(true))
            .prop(0, "NumLoop", 0i32.to_le_bytes().to_vec())
            .prop(0, "PlayPolicy", 0i32.to_le_bytes().to_vec())
            .prop(0, "ResultPolicy", 0i32.to_le_bytes().to_vec());
        for k in kids {
            sp = sp.kid(*k, "");
        }
        self.a.add_node(&sp)
    }

    pub fn dummy(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::node("ExecuteGenericDummyAction", seed))
    }

    pub fn set_success(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::node("ExecuteGenericSetResultSuccess", seed))
    }

    pub fn wait_frames(&mut self, seed: &str, frames: f32) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecuteGenericCounter", seed)
                .prop(2, "BaseFrameTime", frames.to_le_bytes().to_vec())
                .prop(2, "RandomTimeMax", 0f32.to_le_bytes().to_vec())
                .prop(0, "ResultBeforeFinish", 1i32.to_le_bytes().to_vec())
                .prop(0, "ResultOnFinish", 2i32.to_le_bytes().to_vec())
                .spare(2, "ElapsedFrameTime")
                .spare(2, "PercentComplete")
                .spare(2, "RemainingFrameTime"),
        )
    }

    pub fn assert_el_name(&self, idx: usize, expected: &str) -> Res<()> {
        if idx >= self.a.els.len() || self.a.el_name(idx) != expected {
            return Err(E::Msg(format!("custom enemy kit: element {idx} is not {expected}")));
        }
        Ok(())
    }

    pub fn assert_el_type(&self, idx: usize, expected: u16) -> Res<()> {
        if idx >= self.a.els.len() || self.a.el_type(idx) != expected {
            return Err(E::Msg(format!("custom enemy kit: element {idx} does not have type {expected}")));
        }
        Ok(())
    }

    pub fn query_life(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(
            &Spec::query("QueryActorLife", seed)
                .spare(0, "Max")
                .out(0, "Now")
                .spare(2, "RemainingPercent"),
        )
    }

    pub fn heal_life(&mut self, seed: &str, delta: i32) -> Res<usize> {
        self.a.add_node(
            &Spec::node("OneShotLifeSetOwnLife", seed)
                .prop(1, "ExecuteEveryFrame", flag(false))
                .constant(0, "SetType", 0i32.to_le_bytes().to_vec())
                .constant(0, "SetValue", delta.to_le_bytes().to_vec()),
        )
    }

    pub fn is_damaged(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::query("QueryLifeIsExternalDamaged", seed).out(1, "Bool"))
    }

    pub fn bool_switch(&mut self, seed: &str, timing: i32, input: usize, on_true: usize, on_false: usize) -> Res<usize> {
        self.bool_switch_out(seed, timing, input, 0, on_true, on_false)
    }

    pub fn bool_switch_out(&mut self, seed: &str, timing: i32, input: usize, out_idx: i16, on_true: usize, on_false: usize) -> Res<usize> {
        let mut sp: Spec = Spec::composite(SWITCH, seed)
            .prop(0, "CalculateTiming", timing.to_le_bytes().to_vec())
            .prop(1, "ChildFrameSync", flag(false))
            .prop(1, "InputValue", flag(false))
            .prop(1, "IsNoSelectWhenChildBusy", flag(false))
            .linked(1, "Input", input, out_idx)
            .kid(on_true, "True")
            .kid(on_false, "False");
        sp.link_extra = LINK_EXTRA;
        self.a.add_node(&sp)
    }

    pub fn random_branch(&mut self, tag: &str, true_prob: f32, false_prob: f32, on_true: usize, on_false: usize) -> Res<usize> {
        let r: usize = self.a.add_node(
            &Spec::query("QueryGenericGetRandomBool", &format!("{tag} rnd"))
                .idle(2, "FalseProbability", false_prob.to_le_bytes().to_vec())
                .idle(2, "TrueProbability", true_prob.to_le_bytes().to_vec())
                .out(1, "Bool"),
        )?;
        self.bool_switch(&format!("{tag} sw"), 1, r, on_true, on_false)
    }

    pub fn frame_counter(&mut self, seed: &str, frames: f32, looped: bool, not_finish: usize, finish: usize) -> Res<usize> {
        self.a.add_node(
            &Spec::node("SelectorGenericFrameCounter", seed)
                .prop(1, "IsCountUpdateOnReset", flag(false))
                .prop(1, "IsLoop", flag(looped))
                .prop(1, "NoChangeWhenChildIsBusy", flag(false))
                .prop(1, "SelectChildOnEnterOnly", flag(false))
                .prop(2, "CountFrames", frames.to_le_bytes().to_vec())
                .prop(2, "RandomAddCountFrames", 0f32.to_le_bytes().to_vec())
                .spare(2, "CurrentFrame")
                .spare(2, "FinishFrame")
                .kid(not_finish, "NotFinish")
                .kid(finish, "Finish"),
        )
    }

    pub fn less_or_equal_s32(&mut self, seed: &str, src: usize, out_idx: i16, base: i32, on_true: usize, on_false: usize) -> Res<usize> {
        self.a.add_node(
            &Spec::node("SelectorMathLessOrEqualS32", seed)
                .prop(1, "NoChangeWhenChildIsBusy", flag(false))
                .prop(1, "SelectChildOnEnterOnly", flag(false))
                .linked(0, "S32", src, out_idx)
                .constant(0, "S32Base", base.to_le_bytes().to_vec())
                .kid(on_true, "if_true")
                .kid(on_false, "if_false"),
        )
    }

    pub fn life_tier(&mut self, tag: &str, life: usize, thresholds: &[i32], branches: &[usize]) -> Res<usize> {
        if thresholds.len() + 1 != branches.len() {
            return Err(E::Msg("custom enemy kit: life_tier requires thresholds.len() + 1 == branches.len()".to_string()));
        }
        let mut cur: usize = *branches.last().ok_or(E::Format("custom enemy kit: empty life_tier branches"))?;
        for (i, &t) in thresholds.iter().enumerate().rev() {
            cur = self.less_or_equal_s32(&format!("{tag} t{i}"), life, 1, t, branches[i], cur)?;
        }
        Ok(cur)
    }

    pub fn change_scale(&mut self, seed: &str, scale: f32) -> Res<usize> {
        self.a.add_node(&Spec::node("ExecuteActorChangeScale", seed).constant(2, "Scale", scale.to_le_bytes().to_vec()))
    }

    pub fn bulge_scale(&mut self, tag: &str, start_scale: f32, peak_scale: f32, target_scale: f32, half_frames: f32) -> Res<usize> {
        let step_f: f32 = (half_frames / 3.0).max(1.0);
        let keys: [f32; 6] = [
            start_scale + (peak_scale - start_scale) * 0.33,
            start_scale + (peak_scale - start_scale) * 0.67,
            peak_scale,
            peak_scale + (target_scale - peak_scale) * 0.33,
            peak_scale + (target_scale - peak_scale) * 0.67,
            target_scale,
        ];
        let mut next: usize = self.change_scale(&format!("{tag} hold"), target_scale)?;
        for (i, &s) in keys.iter().enumerate().rev() {
            let sc: usize = self.change_scale(&format!("{tag} s{i}"), s)?;
            next = self.frame_counter(&format!("{tag} f{i}"), step_f, false, sc, next)?;
        }
        Ok(next)
    }

    pub fn glow(&mut self, seed: &str, red: bool, blue: bool) -> Res<usize> {
        if !red && !blue {
            return Err(E::Msg("custom enemy kit: glow requires red or blue when Color is unbound".to_string()));
        }
        self.a.add_node(
            &Spec::node("ExecuteSetModelExtraColor", seed)
                .constant(1, "DefaulBlue", flag(blue))
                .constant(1, "DefaultRed", flag(red))
                .idle_ptr("Color", COLOR4F),
        )
    }

    pub fn player_pos(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::query("QueryShopGetPlayerPos", seed).out(VEC3, "Position"))
    }

    pub fn actor_pos(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::query("QueryActorGetPosition", seed).out(VEC3, "Position"))
    }

    pub fn dist_to_target(&mut self, seed: &str, actor: usize, target: (usize, i16)) -> Res<usize> {
        let mut sp: Spec = Spec::node("QueryMathCalcDirAndDistToTarget", seed)
            .prop(1, "CalcOnXZPlane", flag(false))
            .prop(1, "OutputOnlyOnEnter", flag(false))
            .linked(VEC3, "StartPosition", actor, 0)
            .linked(VEC3, "TargetPosition", target.0, target.1)
            .out(F32, "TargetDistance")
            .spare(F32, "TargetWorldYDistance")
            .out(VEC3, "TargetDirection");
        sp.role = QUERY;
        self.a.add_node(&sp)
    }

    pub fn disable_talk(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(
            &Spec::node("OneShotAttentionSenderChangeValid", seed)
                .prop(1, "ExecuteEveryFrame", flag(false))
                .idle(1, "Bool", flag(false)),
        )
    }

    pub fn lod_forbid(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(&Spec::node("ExecuteLODForbidModelOnlyLODForAI", seed))
    }

    pub fn set_velocity(&mut self, seed: &str, linear_mps: [f32; 3]) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecutePhysicsRigidBodySetVelocityMps", seed)
                .constant(VEC3, "AngularVelocity", vec![0; 12])
                .constant(VEC3, "LinearVelocity", vec3(linear_mps)),
        )
    }

    pub fn set_velocity_linked(&mut self, seed: &str, linear: (usize, i16)) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecutePhysicsRigidBodySetVelocityMps", seed)
                .constant(VEC3, "AngularVelocity", vec![0; 12])
                .linked(VEC3, "LinearVelocity", linear.0, linear.1),
        )
    }

    pub fn scale_vec3(&mut self, seed: &str, factor: f32, vector: (usize, i16)) -> Res<usize> {
        self.a.add_node(
            &Spec::query("QueryMathMulF32AndVector3f", seed)
                .constant(F32, "F32", factor.to_le_bytes().to_vec())
                .linked(VEC3, "Vector", vector.0, vector.1)
                .out(VEC3, "Vector"),
        )
    }

    pub fn homing_dive(&mut self, tag: &str, speed_mps: f32, impact_distance_m: f32, max_dive_frames: f32) -> Res<usize> {
        if !speed_mps.is_finite() || speed_mps <= 0.0 || !impact_distance_m.is_finite() || impact_distance_m <= 0.0 {
            return Err(E::Msg("custom enemy kit: homing_dive speed and impact distance must be positive and finite".to_string()));
        }
        if !max_dive_frames.is_finite() || max_dive_frames < 1.0 {
            return Err(E::Msg("custom enemy kit: homing_dive must last at least one frame".to_string()));
        }
        let player: usize = self.player_pos(&format!("{tag} player"))?;
        let me: usize = self.actor_pos(&format!("{tag} me"))?;
        let d: usize = self.dist_to_target(&format!("{tag} dist"), me, (player, 0))?;
        let v: usize = self.scale_vec3(&format!("{tag} vel"), speed_mps, (d, 0))?;
        let push: usize = self.set_velocity_linked(&format!("{tag} push"), (v, 0))?;
        let hold: usize = self.dummy(&format!("{tag} hold"))?;
        let push_hold: usize = self.parallel(&format!("{tag} push hold"), 0, 0, &[push, hold])?;
        let timeout: usize = self.set_success(&format!("{tag} timeout"))?;
        let flying: usize = self.frame_counter(&format!("{tag} timer"), max_dive_frames, false, push_hold, timeout)?;
        let hit: usize = self.set_success(&format!("{tag} hit"))?;
        self.less_or_equal_f32(&format!("{tag} impact"), (d, 0), impact_distance_m, false, hit, flying)
    }

    pub fn less_or_equal_f32(&mut self, seed: &str, src: (usize, i16), base: f32, hold_busy: bool, on_true: usize, on_false: usize) -> Res<usize> {
        self.a.add_node(
            &Spec::node("SelectorMathLessOrEqualF32", seed)
                .prop(1, "NoChangeWhenChildIsBusy", flag(hold_busy))
                .prop(1, "SelectChildOnEnterOnly", flag(false))
                .linked(F32, "F32", src.0, src.1)
                .constant(F32, "F32Base", base.to_le_bytes().to_vec())
                .kid(on_true, "if_true")
                .kid(on_false, "if_false"),
        )
    }

    pub fn when_within(&mut self, tag: &str, radius_m: f32, on_near: usize, on_far: usize) -> Res<usize> {
        if !radius_m.is_finite() || radius_m <= 0.0 {
            return Err(E::Msg("custom enemy kit: when_within radius must be positive and finite".to_string()));
        }
        let player: usize = self.player_pos(&format!("{tag} player"))?;
        let me: usize = self.actor_pos(&format!("{tag} me"))?;
        let d: usize = self.dist_to_target(&format!("{tag} dist"), me, (player, 0))?;
        self.less_or_equal_f32(&format!("{tag} near"), (d, 0), radius_m, true, on_near, on_far)
    }

    pub fn strobe_glow(&mut self, tag: &str, period_frames: f32) -> Res<usize> {
        if !period_frames.is_finite() || period_frames < 1.0 {
            return Err(E::Msg("custom enemy kit: strobe_glow period must be at least one frame".to_string()));
        }
        let red: usize = self.glow(&format!("{tag} red"), true, false)?;
        let red_t: usize = self.wait_frames(&format!("{tag} red t"), period_frames)?;
        let red_p: usize = self.parallel(&format!("{tag} red p"), 1, 0, &[red, red_t])?;
        let blue: usize = self.glow(&format!("{tag} blue"), false, true)?;
        let blue_t: usize = self.wait_frames(&format!("{tag} blue t"), period_frames)?;
        let blue_p: usize = self.parallel(&format!("{tag} blue p"), 1, 0, &[blue, blue_t])?;
        self.sequential(&format!("{tag} loop"), true, &[red_p, blue_p])
    }

    pub fn barrel_bomb(&mut self, seed: &str) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecuteBarrelBombAI", seed)
                .idle(0, "LayerEntities", 0i32.to_le_bytes().to_vec())
                .idle(1, "IsBombchu", flag(false))
                .idle(1, "IsModelVisible", flag(false))
                .constant(1, "IsReqDetonatePos", flag(false))
                .idle(1, "IsUseLayerEntity", flag(false))
                .idle(1, "IsUseTagCheck", flag(false))
                .idle(VEC3, "DetonatePos", vec![0; 12]),
        )
    }

    pub fn request_death(&mut self, seed: &str, reason: i32) -> Res<usize> {
        self.a.add_node(
            &Spec::node("OneShotDeathRequestDeath", seed)
                .prop(1, "ExecuteEveryFrame", flag(false))
                .constant(0, "DeathReson", reason.to_le_bytes().to_vec()),
        )
    }

    pub fn detonate_and_die(&mut self, tag: &str, fuse_frames: f32, strobe_period_frames: f32) -> Res<usize> {
        if !fuse_frames.is_finite() || fuse_frames < 1.0 {
            return Err(E::Msg("custom enemy kit: detonate_and_die fuse must be at least one frame".to_string()));
        }
        let strobe: usize = self.strobe_glow(&format!("{tag} strobe"), strobe_period_frames)?;
        let die: usize = self.request_death(&format!("{tag} die"), BOMB_DEATH_REASON)?;
        let bomb: usize = self.barrel_bomb(&format!("{tag} bomb"))?;
        let blast: usize = self.sequential(&format!("{tag} blast"), false, &[die, bomb])?;
        self.frame_counter(&format!("{tag} fuse"), fuse_frames, false, strobe, blast)
    }

    pub fn as_play(&mut self, seed: &str, cmd: &str) -> Res<usize> {
        let cmd_id: Vec<u8> = self.a.pool.add(cmd).to_le_bytes().to_vec();
        let empty: Vec<u8> = self.a.pool.add("").to_le_bytes().to_vec();
        self.a.add_node(
            &Spec::node("ExecuteASPlay", seed)
                .prop(1, "BusyUntilFinished", flag(false))
                .prop(1, "IsIgnoreSameCommand", flag(true))
                .prop(2, "PlayRate", 1.0f32.to_le_bytes().to_vec())
                .prop(3, "ASCommand", cmd_id)
                .prop(3, "Partial", empty),
        )
    }

    pub fn oneshot_as(&mut self, seed: &str, cmd: &str) -> Res<usize> {
        let cmd_id: Vec<u8> = self.a.pool.add(cmd).to_le_bytes().to_vec();
        let empty: Vec<u8> = self.a.pool.add("").to_le_bytes().to_vec();
        self.a.add_node(
            &Spec::node("OneShotASPlay", seed)
                .prop(1, "ExecuteEveryFrame", flag(false))
                .prop(1, "IsIgnoreSameCommand", flag(false))
                .prop(2, "PlayRate", 1.0f32.to_le_bytes().to_vec())
                .prop(3, "ASCommand", cmd_id)
                .prop(3, "Partial", empty),
        )
    }

    pub fn set_visible(&mut self, seed: &str, visible: bool) -> Res<usize> {
        self.a.add_node(
            &Spec::node("OneShotGameModelControllerSetVisible", seed)
                .prop(1, "ExecuteEveryFrame", flag(false))
                .constant(1, "IsVisible", flag(visible)),
        )
    }

    pub fn lens_truth_visibility(&mut self, tag: &str) -> Res<usize> {
        let lens: usize = self.a.add_node(&Spec::query("QueryGetPlayerStatusIsActiveGlassTruth", &format!("{tag} lens")).out(1, "Bool"))?;
        self.a.add_node(
            &Spec::node("OneShotGameModelControllerSetVisible", &format!("{tag} vis"))
                .prop(1, "ExecuteEveryFrame", flag(true))
                .linked(1, "IsVisible", lens, 0),
        )
    }

    pub fn emit_fx(&mut self, seed: &str, key: &str) -> Res<usize> {
        fx::cue(&mut self.a, seed, key)
    }

    pub fn cct_velocity(&mut self, seed: &str, linear_mps: [f32; 3]) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecutePhysicsCctSetForwardSpeedAndForwardSideVerticalSpeedRate", seed)
                .prop(1, "IsResetSpeedRateOnLeave", flag(true))
                .prop(1, "IsSetForwardSpeedZeroOnLeave", flag(true))
                .constant(VEC3, "LinearVelocityMps", vec3(linear_mps)),
        )
    }

    pub fn setup_attack(&mut self, seed: &str, direction: i32, attack_type: i32, damage_rate: f32) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecuteSensorHitSetupAttack", seed)
                .constant(0, "AttackDirection", direction.to_le_bytes().to_vec())
                .constant(0, "AttackType", attack_type.to_le_bytes().to_vec())
                .constant(0, "ExtraAttributes", 0i32.to_le_bytes().to_vec())
                .constant(0, "ExtraDamage", 0i32.to_le_bytes().to_vec())
                .constant(2, "DamageRate", damage_rate.to_le_bytes().to_vec()),
        )
    }

    pub fn set_action_verb(&mut self, seed: &str, verb: i32, result_policy: i32) -> Res<usize> {
        self.a.add_node(
            &Spec::node("ExecuteBSASetActionVerb", seed)
                .prop(0, "ActionSlot", 0i32.to_le_bytes().to_vec())
                .prop(0, "ResultPolicy", result_policy.to_le_bytes().to_vec())
                .constant(0, "ActionVerb", verb.to_le_bytes().to_vec()),
        )
    }

    pub fn tier_f32_query(&mut self, tag: &str, life: usize, thresholds: &[i32], values: &[f32]) -> Res<usize> {
        if thresholds.is_empty() || thresholds.len() + 1 != values.len() {
            return Err(E::Msg("custom enemy kit: tier_f32_query requires non-empty thresholds with thresholds.len() + 1 == values.len()".to_string()));
        }
        let last_idx: usize = thresholds.len() - 1;
        let mut cur: usize = {
            let cmp: usize = self.a.add_node(
                &Spec::query("QueryMathLessOrEqualS32", &format!("{tag} cmp{last_idx}"))
                    .linked(0, "S32", life, 1)
                    .constant(0, "S32Base", thresholds[last_idx].to_le_bytes().to_vec())
                    .out(1, "Result"),
            )?;
            self.a.add_node(
                &Spec::query("QuerySelectF32ByBool", &format!("{tag} sel{last_idx}"))
                    .linked(1, "Bool", cmp, 0)
                    .constant(2, "A", values[last_idx].to_le_bytes().to_vec())
                    .constant(2, "B", values[last_idx + 1].to_le_bytes().to_vec())
                    .out(2, "F32"),
            )?
        };
        for i in (0..last_idx).rev() {
            let cmp: usize = self.a.add_node(
                &Spec::query("QueryMathLessOrEqualS32", &format!("{tag} cmp{i}"))
                    .linked(0, "S32", life, 1)
                    .constant(0, "S32Base", thresholds[i].to_le_bytes().to_vec())
                    .out(1, "Result"),
            )?;
            cur = self.a.add_node(
                &Spec::query("QuerySelectF32ByBool", &format!("{tag} sel{i}"))
                    .linked(1, "Bool", cmp, 0)
                    .constant(2, "A", values[i].to_le_bytes().to_vec())
                    .linked(2, "B", cur, 0)
                    .out(2, "F32"),
            )?;
        }
        Ok(cur)
    }

    pub fn relink_f32_input(&mut self, node: usize, name: &str, src: usize, out_idx: i16) -> Res<()> {
        if node >= self.a.params.len() {
            return Err(E::Msg(format!("custom enemy kit: node {node} out of range")));
        }
        let mut target_g: Option<usize> = None;
        for g in self.a.input_ids(node, 2) {
            if let Some(x) = self.a.input(2, g) {
                if self.a.s(x.name) == name {
                    if x.src != -1 {
                        return Err(E::Msg(format!("custom enemy kit: node {node} input {name} is already linked")));
                    }
                    target_g = Some(g);
                    break;
                }
            }
        }
        let g: usize = target_g.ok_or_else(|| E::Msg(format!("custom enemy kit: node {node} has no f32 input {name}")))?;
        let off: usize = g * F32_INSZ;
        self.a.ins[2][off + 4..off + 6].copy_from_slice(&(src as i16).to_le_bytes());
        self.a.ins[2][off + 6..off + 8].copy_from_slice(&out_idx.to_le_bytes());
        self.a.ins[2][off + 8..off + 12].copy_from_slice(&0u32.to_le_bytes());
        let nm: u32 = self.a.pool.add(name);
        let pos: usize = self.a.params[node].pl[0][0] as usize;
        self.a.params[node].add_plug(0, pos, Plug { a: src as u32, b: nm, extra: Vec::new() })?;
        if self.a.query_pos(src).is_some() {
            let mut want: Vec<u16> = Vec::new();
            for k in 0..6 {
                for gid in self.a.input_ids(node, k) {
                    if let Some(inp) = self.a.input(k, gid) {
                        if inp.src >= 0 {
                            if let Some(pos) = self.a.query_pos(inp.src as usize) {
                                if !want.contains(&(pos as u16)) {
                                    want.push(pos as u16);
                                }
                            }
                        }
                    }
                }
            }
            let base: usize = self.a.qids.len() / 4;
            if base > 0xffff {
                return Err(E::Format("custom enemy kit: query list too long"));
            }
            for &qp in &want {
                self.a.qids.extend_from_slice(&qp.to_le_bytes());
                self.a.qids.extend_from_slice(&0u16.to_le_bytes());
            }
            self.a.els[node][0x24..0x26].copy_from_slice(&(base as u16).to_le_bytes());
            self.a.els[node][0x26..0x28].copy_from_slice(&(want.len() as u16).to_le_bytes());
        }
        Ok(())
    }

    pub fn append_kid(&mut self, parent: usize, kid: usize, name: &str) -> Res<()> {
        if parent >= self.a.params.len() {
            return Err(E::Msg(format!("custom enemy kit: parent {parent} out of range")));
        }
        let nm: u32 = self.a.pool.add(name);
        let pos: usize = self.a.params[parent].pl[2][0] as usize;
        self.a.params[parent].add_plug(2, pos, Plug { a: kid as u32, b: nm, extra: Vec::new() })
    }

    pub fn set_root(mut self, root: usize) -> Res<Ainb> {
        crate::ainb::set_root(&mut self.a, root)?;
        Ok(self.a)
    }
}

pub fn attach_parallel_ainb<F>(a: Ainb, seed: &str, branch: F) -> Res<Ainb>
where
    F: FnOnce(&mut Graph) -> Res<usize>,
{
    let mut g: Graph = Graph::from_ainb(a);
    let old_root: usize = crate::ainb::root(&g.a).ok_or(E::Format("custom enemy kit: graph has no root"))?;
    let extra: usize = branch(&mut g)?;
    let top: usize = g.parallel(seed, 0, 0, &[old_root, extra])?;
    crate::ainb::set_root(&mut g.a, top)?;
    Ok(g.into_ainb())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::ainb::show::show;
    use crate::custom_enemies::pack as pk;
    use crate::difficulty::hook;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};
    use std::path::PathBuf as PB;

    fn test_romfs() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(Romfs::open(&p).unwrap()) } else { None }
    }

    fn full(a: &Ainb, i: usize) -> Vec<String> {
        let all: String = show(a);
        let from: usize = all.find(&format!("element {i} type")).unwrap();
        let body: &str = &all[from..];
        let end: usize = body[1..].find("\nelement ").map(|e| e + 1).unwrap_or(body.len());
        body[..end].lines().skip(1).filter(|l| !l.contains("plug ")).map(str::to_string).collect()
    }

    fn shape(a: &Ainb, i: usize) -> Vec<String> {
        full(a, i)
            .iter()
            .map(|l| l.split(" = ").next().unwrap_or(l).split(" from ").next().unwrap_or(l).split(" flags ").next().unwrap_or(l).to_string())
            .collect()
    }

    fn pack_entries(rf: &mut Romfs, pack: &str) -> Vec<Entry> {
        let raw: Vec<u8> = rf.read_zs(pack).unwrap();
        sarc::parse(&raw).unwrap()
    }

    fn try_vanilla_node(rf: &mut Romfs, name: &str) -> Option<(Ainb, usize)> {
        let mut packs: Vec<String> = vec![hook::GLOBAL.to_string()];
        packs.extend(rf.list("Pack/Actor").unwrap());
        for p in packs {
            let Ok(raw) = rf.read_zs(&p) else { continue };
            let Ok(es) = sarc::parse(&raw) else { continue };
            for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
                let Ok(a) = Ainb::parse(&e.data) else { continue };
                let ids: Vec<usize> = a.find_els(name);
                if let Some(&i) = ids.first() {
                    return Some((a, i));
                }
            }
        }
        None
    }

    fn find_vanilla_node(rf: &mut Romfs, name: &str) -> (Ainb, usize) {
        try_vanilla_node(rf, name).unwrap_or_else(|| panic!("no vanilla graph contains {name}"))
    }

    #[test]
    fn strip_cloth_removes_cloth_helper_and_lookik_entries() {
        let raw: Vec<u8> = byml_map(vec![
            ("ClothReactionParam", Node::Arr(Vec::new())),
            ("Cloth", Node::Bool(true)),
            ("HelperBoneControlBoneGroup", Node::Arr(Vec::new())),
            ("LookIKControllerNamePathAry", Node::Arr(vec![Node::Str("Head".to_string())])),
            ("LookingControllerNamePathAry", Node::Arr(vec![Node::Str("Head".to_string())])),
            ("RigidBodyControllerUnit", Node::Arr(Vec::new())),
        ])
        .unwrap();
        let out: Vec<u8> = strip_cloth(&raw).unwrap();
        let y: Byml = Byml::parse(&out).unwrap();
        assert!(y.root.get("ClothReactionParam").is_none());
        assert!(y.root.get("Cloth").is_none());
        assert!(y.root.get("HelperBoneControlBoneGroup").is_none());
        assert!(y.root.get("LookIKControllerNamePathAry").is_none());
        assert!(y.root.get("LookingControllerNamePathAry").is_none());
        assert!(y.root.get("RigidBodyControllerUnit").is_some());
    }

    #[test]
    fn kit_nodes_match_vanilla_romfs_shapes() {
        let Some(mut rf) = test_romfs() else { return };

        let tek_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of("Enemy_Tektite_Red"));
        let tek_u: &Entry = tek_es.iter().find(|e| e.name == "AI/Enemy_Tektite_Red.utility.root.ainb").unwrap();
        let tek_v: Ainb = Ainb::parse(&tek_u.data).unwrap();
        let gos_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of("Obj_GossipStone_A_01"));
        let gos_m: &Entry = gos_es.iter().find(|e| e.name == "AI/_LocalModule_f9e82ae9180e.module.ainb").unwrap();
        let gos_v: Ainb = Ainb::parse(&gos_m.data).unwrap();

        let par_i: usize = (0..tek_v.els.len()).find(|i| tek_v.el_type(*i) == PARALLEL).unwrap();
        let seq_i: usize = (0..tek_v.els.len()).find(|i| tek_v.el_type(*i) == SEQUENTIAL).unwrap();
        let sw_i: usize = (0..tek_v.els.len()).find(|i| tek_v.el_type(*i) == SWITCH).unwrap();

        let old_n: usize = tek_v.els.len();
        let a: Ainb = attach_parallel_ainb(Ainb::parse(&tek_u.data).unwrap(), "tk root", |g: &mut Graph| {
            assert!(g.glow("tk bad gl", false, false).is_err());
            let life: usize = g.query_life("tk life")?;
            let dmg: usize = g.is_damaged("tk dmg")?;
            let clamp: usize = g.heal_life("tk clamp", -40)?;
            let bulge: usize = g.bulge_scale("tk bulge", 0.7, 1.38, 1.2, 12.0)?;
            let gl: usize = g.glow("tk red", true, false)?;
            let atk: usize = g.setup_attack("tk atk", 4, 3, 1.5)?;
            let as_p: usize = g.as_play("tk as", "Finding")?;
            let one_as: usize = g.oneshot_as("tk one as", "Chop")?;
            let show: usize = g.set_visible("tk show", true)?;
            let lens: usize = g.lens_truth_visibility("tk lens")?;
            let puff: usize = g.emit_fx("tk fx", "ChopAttack")?;
            let vel: usize = g.cct_velocity("tk vel", [7.0, 0.0, 0.0])?;
            let extra: usize = g.sequential("tk extra", false, &[one_as, show, lens, puff, vel])?;
            let idle: usize = g.dummy("tk idle")?;
            let ok_res: usize = g.set_success("tk ok")?;
            let wait: usize = g.wait_frames("tk wait", 420.0)?;
            let fc: usize = g.frame_counter("tk fc", 30.0, false, as_p, ok_res)?;
            let rnd: usize = g.random_branch("tk rnd", 0.28, 0.72, fc, wait)?;
            let _tq: usize = g.tier_f32_query("tk tq", life, &[10, 20], &[1.0, 2.0, 3.0])?;
            let t1: usize = g.change_scale("tk t1", 0.7)?;
            let t2: usize = g.parallel("tk t2", 0, 0, &[bulge, gl, atk, idle])?;
            let sw: usize = g.bool_switch("tk sw", 1, dmg, t1, t2)?;
            let tiers: usize = g.life_tier("tk tiers", life, &[10], &[sw, rnd])?;
            assert!(g.strobe_glow("tk bad strobe", 0.0).is_err());
            assert!(g.detonate_and_die("tk bad det", 0.0, 8.0).is_err());
            let det: usize = g.detonate_and_die("tk det", 45.0, 8.0)?;
            let far: usize = g.dummy("tk far")?;
            assert!(g.when_within("tk bad within", -1.0, det, far).is_err());
            let within: usize = g.when_within("tk within", 4.5, det, far)?;
            let talk: usize = g.disable_talk("tk talk")?;
            let lod: usize = g.lod_forbid("tk lod")?;
            let climb: usize = g.set_velocity("tk climb", [0.0, 7.0, 0.0])?;
            assert!(g.homing_dive("tk bad dive", 10.0, 0.0, 90.0).is_err());
            assert!(g.homing_dive("tk bad dive2", 10.0, 2.2, 0.0).is_err());
            let dive: usize = g.homing_dive("tk dive", 10.0, 2.2, 90.0)?;
            g.sequential("tk seq", false, &[clamp, tiers, within, extra, talk, lod, climb, dive])
        })
        .unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));

        let bd_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of(BOMB_DONOR));
        let bd: Ainb = Ainb::parse(&bd_es.iter().find(|e| e.name == "AI/BabyDodongo.action.interruptdie.module.ainb").unwrap().data).unwrap();
        assert_eq!(bd.el_name(6), "ExecuteBarrelBombAI");
        assert_eq!(full(&a, a.find_els("ExecuteBarrelBombAI")[0]), full(&bd, 6));
        let ib_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of("Item_Bomb"));
        let ib: Ainb = Ainb::parse(&ib_es.iter().find(|e| e.name == "AI/Item_Bomb.root.ainb").unwrap().data).unwrap();
        assert_eq!(ib.el_name(3), "OneShotDeathRequestDeath");
        assert_eq!(full(&a, a.find_els("OneShotDeathRequestDeath")[0]), full(&ib, 3));
        assert_eq!(a.find_els("ExecuteSetModelExtraColor").len(), 3);
        let a_txt: String = show(&a);
        assert!(a_txt.contains("in f32 F32Base = 4.5"), "{a_txt}");
        assert!(a_txt.contains("prop f32 CountFrames = 45\n"), "{a_txt}");
        assert!(a_txt.contains("prop f32 BaseFrameTime = 8\n"), "{a_txt}");

        let mut cache: std::collections::BTreeMap<&str, (Ainb, usize)> = std::collections::BTreeMap::new();
        for name in [
            "QueryActorLife",
            "OneShotLifeSetOwnLife",
            "QueryLifeIsExternalDamaged",
            "SelectorGenericFrameCounter",
            "SelectorMathLessOrEqualS32",
            "QueryMathLessOrEqualS32",
            "QuerySelectF32ByBool",
            "QueryGenericGetRandomBool",
            "ExecuteASPlay",
            "ExecuteSensorHitSetupAttack",
            "ExecuteGenericDummyAction",
            "ExecuteGenericSetResultSuccess",
            "ExecuteGenericCounter",
            "ExecuteBarrelBombAI",
            "OneShotDeathRequestDeath",
            "QueryActorGetPosition",
            "QueryMathCalcDirAndDistToTarget",
            "SelectorMathLessOrEqualF32",
            "OneShotASPlay",
            "OneShotGameModelControllerSetVisible",
            "OneShotXLinkSearchAndEmit",
            "ExecutePhysicsCctSetForwardSpeedAndForwardSideVerticalSpeedRate",
        ] {
            cache.insert(name, find_vanilla_node(&mut rf, name));
        }
        let shop_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of("Shop_Item_Base"));
        let shop_a: Ainb = Ainb::parse(&shop_es.iter().find(|e| e.name == "AI/Shop_Item_Base.root.ainb").unwrap().data).unwrap();
        let shop_i: usize = shop_a.find_els("QueryShopGetPlayerPos")[0];
        cache.insert("QueryShopGetPlayerPos", (shop_a, shop_i));
        let lens_v: Option<(Ainb, usize)> = try_vanilla_node(&mut rf, "QueryGetPlayerStatusIsActiveGlassTruth");
        let glob_raw: Vec<u8> = rf.read_zs(hook::GLOBAL).unwrap();
        let glob_es: Vec<Entry> = sarc::parse(&glob_raw).unwrap();
        let mul_a: Ainb = Ainb::parse(&glob_es.iter().find(|e| e.name == "AI/BongoBongo.CctSetAjustForwardSpeed.module.ainb").unwrap().data).unwrap();
        assert_eq!(mul_a.el_name(3), "QueryMathMulF32AndVector3f");
        cache.insert("QueryMathMulF32AndVector3f", (mul_a, 3));
        for (name, vi) in [("OneShotAttentionSenderChangeValid", 0usize), ("ExecuteLODForbidModelOnlyLODForAI", 71), ("ExecutePhysicsRigidBodySetVelocityMps", 53)] {
            assert_eq!(gos_v.el_name(vi), name);
        }
        assert_eq!(gos_v.el_name(25), "ExecutePhysicsRigidBodySetVelocityMps");
        let talk_i: usize = a.find_els("OneShotAttentionSenderChangeValid")[0];
        assert_eq!(full(&a, talk_i), full(&gos_v, 0));
        let vel_nodes: Vec<usize> = a.find_els("ExecutePhysicsRigidBodySetVelocityMps").into_iter().filter(|i| *i >= old_n).collect();
        assert_eq!(vel_nodes.len(), 2);
        assert_eq!(shape(&a, vel_nodes[0]), shape(&gos_v, 53));
        assert_eq!(shape(&a, vel_nodes[1]), shape(&gos_v, 25));
        let mul_i: usize = a.find_els("QueryMathMulF32AndVector3f")[0];
        let dir_i: usize = a.find_els("QueryMathCalcDirAndDistToTarget").into_iter().filter(|i| *i >= old_n).last().unwrap();
        assert!(full(&a, mul_i).iter().any(|l| l.contains("in vec3 Vector") && l.contains(&format!("from {dir_i}.0"))), "{:?}", full(&a, mul_i));
        assert!(full(&a, vel_nodes[1]).iter().any(|l| l.contains("LinearVelocity") && l.contains(&format!("from {mul_i}.0"))), "{:?}", full(&a, vel_nodes[1]));
        assert!(a_txt.contains("in f32 F32Base = 2.2"), "{a_txt}");
        assert!(a_txt.contains("prop f32 CountFrames = 90\n"), "{a_txt}");
        let gos_cache: [(&str, usize); 2] = [("OneShotAttentionSenderChangeValid", 0), ("ExecuteLODForbidModelOnlyLODForAI", 71)];
        for (name, vi) in gos_cache {
            cache.insert(name, (Ainb::parse(&gos_m.data).unwrap(), vi));
        }
        cache.insert("ExecutePhysicsRigidBodySetVelocityMps", (Ainb::parse(&gos_m.data).unwrap(), 53));

        let bh_es: Vec<Entry> = pack_entries(&mut rf, &pk::pack_of("Enemy_DungeonBoss_BongoBongo_RightHand"));
        let swipe: Ainb = Ainb::parse(&bh_es.iter().find(|e| e.name == "AI/Enemy_DungeonBoss_BongoBongoHand.action.swipe.module.ainb").unwrap().data).unwrap();
        let mine = |name: &str| -> Vec<usize> { a.find_els(name).into_iter().filter(|i| *i >= old_n).collect() };
        assert_eq!(swipe.el_name(3), "OneShotASPlay");
        assert_eq!(full(&a, mine("OneShotASPlay")[0]), full(&swipe, 3));
        assert_eq!(swipe.el_name(81), "ExecuteSensorHitSetupAttack");
        assert_eq!(shape(&a, mine("ExecuteSensorHitSetupAttack")[0]), shape(&swipe, 81));
        let atk_txt: Vec<String> = full(&a, mine("ExecuteSensorHitSetupAttack")[0]);
        let van_txt: Vec<String> = full(&swipe, 81);
        for want in ["AttackDirection", "AttackType"] {
            let mine: Option<&String> = atk_txt.iter().find(|l| l.contains(want));
            let theirs: Option<&String> = van_txt.iter().find(|l| l.contains(want));
            assert_eq!(mine, theirs, "{want}");
        }
        let vis_nodes: Vec<usize> = mine("OneShotGameModelControllerSetVisible");
        assert_eq!(vis_nodes.len(), 2);
        let lens_q: usize = mine("QueryGetPlayerStatusIsActiveGlassTruth")[0];
        assert!(full(&a, vis_nodes[1]).iter().any(|l| l.contains("IsVisible") && l.contains(&format!("from {lens_q}.0"))), "{:?}", full(&a, vis_nodes[1]));
        assert_eq!(mine("OneShotXLinkSearchAndEmit").into_iter().map(|i| a.in_str(i, "XLinkKeyName")).collect::<Vec<Option<&str>>>(), vec![Some("ChopAttack")]);

        for i in old_n..a.els.len() {
            match (a.el_type(i), a.el_name(i)) {
                (0, "QueryGetPlayerStatusIsActiveGlassTruth") => match &lens_v {
                    Some((va, vi)) => assert_eq!(shape(&a, i), shape(va, *vi)),
                    None => assert_eq!(shape(&a, i), vec!["  prop bool OutputOnlyOnEnter", "  out bool Bool"]),
                },
                (0, "ExecuteSetModelExtraColor") => {
                    assert_eq!(shape(&a, i), shape(&gos_v, gos_v.find_els("ExecuteSetModelExtraColor")[0]));
                }
                (0, "ExecuteActorChangeScale") => {
                    assert_eq!(shape(&a, i), vec!["  in f32 Scale"]);
                }
                (0, name) => {
                    let (va, vi): &(Ainb, usize) = cache.get(name).unwrap_or_else(|| panic!("uncached kit node {name}"));
                    assert_eq!(shape(&a, i), shape(va, *vi), "shape mismatch for {name}");
                }
                (PARALLEL, _) => assert_eq!(shape(&a, i), shape(&tek_v, par_i)),
                (SEQUENTIAL, _) => assert_eq!(shape(&a, i), shape(&tek_v, seq_i)),
                (SWITCH, _) => assert_eq!(shape(&a, i), shape(&tek_v, sw_i)),
                other => panic!("unexpected kit node {other:?}"),
            }
        }
    }
}
