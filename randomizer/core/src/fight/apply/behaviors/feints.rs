use std::collections::BTreeMap as BM;

use super::super::resolve_ref;
use super::*;
use crate::ainb::build::{Spec, LINKED};
use crate::ainb::graft::{add_command, clone_leaf, copy_sharing_sources, graft, set_command, valid_command_name, SIMULTANEOUS};
use crate::difficulty::backup::TIMER;
use crate::difficulty::hook::{self, flag, PARALLEL};
use crate::error::Res;

const SEQUENCE: u16 = 2;
const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
const SET_VERB: &str = "ExecuteBSASetActionVerb";
const SIMPLE_SEQ: &str = "game__bsa__ActionSeq_Simple";
const SET_S32: &str = "ExecuteBlackboardSetS32";
const SAME_S32: &str = "QueryMathEqualS32";
const TARGET_POS: &str = "QueryTargetGetTargetInfoPosition";
const S32_KIND: usize = 0;
const VEC3_KIND: usize = 4;
const ASC_PREFIX: &str = "Game/BSA/ActionSeqContainer/";
const ASC_SUFFIX: &str = ".bgyml";
const LAND_BATTLE: &str = "LandBattle";
const DRAW: &str = "QueryGenericGetRandomBool";
const COUNTER: &str = "ExecuteGenericCounter";
const RATE: &str = "ExecuteSetASRate";
pub(super) const IDLE: &str = "ExecuteGenericDummyAction";
const PLAY: &str = "ExecuteASPlay";
const TRIGGER: &str = "QueryTargetIsInAttackMotionLastFrame";
const DAMAGED: &str = "QueryLifeIsExternalDamaged";
const AND: &str = "QueryLogicalConjunction";
const OR: &str = "QueryLogicalDisjunction";
const UNTIL: &str = "ExecuteGenericBoolForceResult";
const SUCCESS: &str = "ExecuteGenericSetResultSuccess";
const SET_BB_BOOL: &str = "ExecuteBlackboardSetBool";
const SPLIT_TIMING: u16 = 500;
const PLAYING: &str = "QueryASIsPlayingSame";
const NOT: &str = "QueryInvertBool";
const ON_FINISH: i32 = 2;
const FIRST_CHILD: i32 = 1;
const CHILD_PLUGS: usize = 2;
const MAIN_SLOT: i32 = 0;
const HOLD_RATE: f32 = 0.0;
const SWAY_RATE: f32 = 0.5;
const MAX_SWAY_REWIND: f32 = 8.0;
const MIN_SWAY_RATE: f32 = 0.05;
const DEFAULT_CHANCE: i32 = 30;
const DEFAULT_AT: i32 = 17;
const DEFAULT_HOLD: i32 = 24;
const DEFAULT_HOLD_LONG: i32 = 0;
const DEFAULT_REACT_FRAMES: i32 = 45;
const DEFAULT_SLOW_RATE: f32 = 0.2;
const SLOW_EASE_RATE: f32 = 0.6;
const SLOW_EASE_IN: f32 = 6.0;
const SLOW_EASE_OUT: f32 = 4.0;
const MIN_SLOW_HOLD: i32 = 12;
const MAX_WIND_AT: i32 = 120;
const MAX_HOLD: i32 = 90;
const MIN_SLOW_RATE: f32 = 0.1;
const MAX_SLOW_RATE: f32 = 0.9;
const TUG_UP_FRAMES: f32 = 15.0;
const TUG_UP_RATE: f32 = 0.3;
const TUG_DROP_FRAMES: f32 = 5.0;
const TUG_DROP_RATE: f32 = -0.9;
const TUG_REST_FRAMES: f32 = 6.0;
const TUG_REST_RATE: f32 = 0.1;
const TUG_CYCLE: i32 = 26;
const DIST_COND_HASH: u32 = 2_359_795_189;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "feint",
    name: "Attack feint",
    summary: "Split an attack into a normal swing and one or two fixed-hold feint variations with optional mid-hold counter-reaction, chosen before invoking the action verb.",
    params: &[
        ParamDef { key: "command", title: "Attack command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "ActionRoot command to feint (for example BasicAttack or LargeAttack)." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Feint"), tried: Tried::No, choices: &[], note: "Variation suffix appended as <command>:<variation> (<= 32 printable ASCII chars)." },
        ParamDef { key: "chance", title: "Feint chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(DEFAULT_CHANCE), tried: Tried::No, choices: &[], note: "0 to 100 chance to pick a feint variation before invoking the action." },
        ParamDef { key: "at", title: "Wind-up frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(DEFAULT_AT), tried: Tried::No, choices: &[], note: "1 to 120 frames into the attack before the hold begins (leave >= 22 frames of tell before hit)." },
        ParamDef { key: "hold", title: "Hold length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(DEFAULT_HOLD), tried: Tried::No, choices: &[], note: "1 to 90 fixed hold frames (or short hold when Long hold length is set)." },
        ParamDef { key: "hold_long", title: "Long hold length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(DEFAULT_HOLD_LONG), tried: Tried::No, choices: &[], note: "0 to disable, or 1 to 90 frames for a second long-hold variation (<variation>Short and <variation>Long)." },
        ParamDef { key: "mode", title: "Hold style", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("sway"), tried: Tried::No, choices: &[ParamDefault::Str("sway"), ParamDefault::Str("freeze"), ParamDefault::Str("slow"), ParamDefault::Str("tug")], note: "Use sway for in-place swings, freeze for static holds, slow for forward root-safe holds, or tug for failed-lift pulls." },
        ParamDef { key: "slow_rate", title: "Slow rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(DEFAULT_SLOW_RATE), tried: Tried::No, choices: &[], note: "0.1 to 0.9 playback rate during the core of a slow-mode hold." },
        ParamDef { key: "close_within", title: "Close range distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::No, choices: &[], note: "0 to disable, or 0.5 to 10.0 m to add a close-range selector row for this variation." },
        ParamDef { key: "close_weight", title: "Close range weight", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "0.1 to 5.0 RandomWeight and AddWeightOnNotPicked on the close-range selector row." },
        ParamDef { key: "react_as", title: "Counter AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ASCommand played when triggered during the feint hold (for example GuardShock or SmallDamageFront)." },
        ParamDef { key: "react_frames", title: "Counter length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(DEFAULT_REACT_FRAMES), tried: Tried::No, choices: &[], note: "1 to 120 frames to hold the counter animation when Counter AS command is set." },
        ParamDef { key: "react_on", title: "Counter trigger", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("swing_or_hit"), tried: Tried::No, choices: &[ParamDefault::Str("swing_or_hit"), ParamDefault::Str("hit")], note: "Trigger counter on player swing or damage (swing_or_hit) or damage only (hit)." },
        ParamDef { key: "cut", title: "Max attack frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to disable, or 1 to 360 frames to cap the feinted attack." },
        ParamDef { key: "in_action_root", title: "Dispatch in ActionRoot", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Pick variations inside ActionRoot instead of editing LandBattle." },
    ],
    heap_extra: 0x18000,
};

pub(super) fn verb_id(command: &str) -> Option<i32> {
    match command {
        "BasicAttack" => Some(112),
        "RushAttack" => Some(116),
        "DodgeAttack" => Some(118),
        "Jump" => Some(13),
        "StepJump" => Some(91),
        "PreLaunch" => Some(179),
        "Walk" => Some(1),
        "Run" => Some(4),
        "PreparatoryOperation01" => Some(109),
        "Turn" => Some(22),
        _ => None,
    }
}

pub(super) fn counter<'a>(seed: &'a str, frames: f32) -> Spec<'a> {
    Spec::node(COUNTER, seed)
        .prop(0, "ResultBeforeFinish", 0i32.to_le_bytes().to_vec())
        .prop(0, "ResultOnFinish", ON_FINISH.to_le_bytes().to_vec())
        .prop(2, "BaseFrameTime", frames.to_le_bytes().to_vec())
        .prop(2, "RandomTimeMax", 0.0f32.to_le_bytes().to_vec())
        .spare(2, "ElapsedFrameTime")
        .spare(2, "PercentComplete")
        .spare(2, "RemainingFrameTime")
}

pub(super) fn rate(seed: &str, v: f32) -> Spec<'_> {
    Spec::node(RATE, seed)
        .prop(1, "IsUndoOnLeave", flag(true))
        .idle(0, "ASSlot", MAIN_SLOT.to_le_bytes().to_vec())
        .constant(2, "ASRate", v.to_le_bytes().to_vec())
}

pub(super) fn timed<'a>(seed: &'a str, kids: &[usize]) -> Spec<'a> {
    let mut s: Spec = Spec::composite(PARALLEL, seed)
        .prop(0, "EndPolicy", vec![0; 4])
        .prop(0, "ResultPolicy", FIRST_CHILD.to_le_bytes().to_vec());
    for &k in kids {
        s = s.kid(k, "");
    }
    s
}

pub(super) fn run_of<'a>(seed: &'a str, kids: &[usize], looped: bool) -> Spec<'a> {
    let mut s: Spec = Spec::composite(SEQUENCE, seed)
        .prop(0, "BusyPolicy", vec![0; 4])
        .prop(0, "NumLoop", vec![0; 4])
        .prop(0, "PlayPolicy", vec![0; 4])
        .prop(0, "ResultPolicy", vec![0; 4])
        .prop(1, "IsDelayJudge", flag(false))
        .prop(1, "IsLoop", flag(looped))
        .prop(1, "IsUpdateNextInFrame", flag(looped));
    for &k in kids {
        s = s.kid(k, "");
    }
    s
}

fn sway_step(a: &mut Ainb, seed: &str, frames: f32, v: f32) -> Res<usize> {
    let t: usize = a.add_node(&counter(&format!("{seed} timer"), frames))?;
    let r: usize = a.add_node(&rate(&format!("{seed} rate"), v))?;
    a.add_node(&timed(seed, &[t, r]))
}

fn build_pose(a: &mut Ainb, seed: &str, mode: &str, at: i32, hold: i32, slow_rate: f32) -> Res<usize> {
    if mode == "freeze" {
        return a.add_node(&rate(&format!("{seed} freeze"), HOLD_RATE));
    }
    if mode == "slow" {
        let core: f32 = (hold as f32 - (SLOW_EASE_IN + SLOW_EASE_OUT)).max(1.0);
        let ease_in: usize = sway_step(a, &format!("{seed} ease in"), SLOW_EASE_IN, SLOW_EASE_RATE)?;
        let slow: usize = sway_step(a, &format!("{seed} slow"), core, slow_rate)?;
        let ease_out: usize = sway_step(a, &format!("{seed} ease out"), SLOW_EASE_OUT, SLOW_EASE_RATE)?;
        let end: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} slow end")))?;
        return a.add_node(&run_of(&format!("{seed} slow run"), &[ease_in, slow, ease_out, end], false));
    }
    if mode == "tug" {
        let reps: i32 = (hold / TUG_CYCLE).max(1);
        let mut steps: Vec<usize> = Vec::with_capacity((reps * 3 + 1) as usize);
        for r in 0..reps {
            steps.push(sway_step(a, &format!("{seed} tug {r} up"), TUG_UP_FRAMES, TUG_UP_RATE)?);
            steps.push(sway_step(a, &format!("{seed} tug {r} drop"), TUG_DROP_FRAMES, TUG_DROP_RATE)?);
            steps.push(sway_step(a, &format!("{seed} tug {r} rest"), TUG_REST_FRAMES, TUG_REST_RATE)?);
        }
        steps.push(a.add_node(&Spec::node(IDLE, &format!("{seed} tug end")))?);
        return a.add_node(&run_of(&format!("{seed} tug run"), &steps, false));
    }
    let half: f32 = (hold as f32 * 0.5).max(1.0);
    let max_rewind: f32 = ((at - 2).max(1) as f32).min(MAX_SWAY_REWIND);
    let excursion: f32 = (half * SWAY_RATE).min(max_rewind);
    let speed: f32 = (excursion / half).max(MIN_SWAY_RATE);
    let back: usize = sway_step(a, &format!("{seed} sway back"), half, -speed)?;
    let on: usize = sway_step(a, &format!("{seed} sway on"), half, speed)?;
    let end: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} sway end")))?;
    a.add_node(&run_of(&format!("{seed} sway"), &[back, on, end], false))
}

pub(super) fn build_play<'a>(seed: &'a str, cmd: u32, empty: u32, keep: bool) -> Spec<'a> {
    Spec::node(PLAY, seed)
        .prop(1, "BusyUntilFinished", flag(false))
        .prop(1, "IsIgnoreSameCommand", flag(keep))
        .prop(2, "PlayRate", 1.0f32.to_le_bytes().to_vec())
        .prop(3, "ASCommand", cmd.to_le_bytes().to_vec())
        .prop(3, "Partial", empty.to_le_bytes().to_vec())
}

fn build_playing<'a>(seed: &'a str, cmd: u32, on_enter: bool) -> Spec<'a> {
    let mut s: Spec = Spec::query(PLAYING, seed)
        .constant(0, "Slot", MAIN_SLOT.to_le_bytes().to_vec())
        .constant(3, "ASCommand", cmd.to_le_bytes().to_vec())
        .out(1, "IsPlayingSame");
    for x in s.props.iter_mut().filter(|x| x.1 == "OutputOnlyOnEnter") {
        x.2 = flag(on_enter);
    }
    s
}

fn build_watch(a: &mut Ainb, seed: &str, still: usize, react_as: &str, react_on: &str) -> Res<usize> {
    let hit: usize = a.add_node(&Spec::query(DAMAGED, &format!("{seed} hit during hold")).out(1, "Bool"))?;
    let tripped: usize = if react_on == "hit" {
        hit
    } else {
        let swing: usize = a.add_node(
            &Spec::query(TRIGGER, &format!("{seed} player swings"))
                .idle(0, "TargetSlot", MAIN_SLOT.to_le_bytes().to_vec())
                .out(1, "Bool"),
        )?;
        a.add_node(
            &Spec::query(OR, &format!("{seed} swing or hit"))
                .linked(1, "ValueA", swing, 0)
                .linked(1, "ValueB", hit, 0)
                .out(1, "Result"),
        )?
    };
    let until: usize = a.add_node(
        &Spec::node(UNTIL, &format!("{seed} hold until swing"))
            .prop(0, "FalseResult", 0i32.to_le_bytes().to_vec())
            .prop(0, "TrueResult", ON_FINISH.to_le_bytes().to_vec())
            .linked(1, "Bool", tripped, 0),
    )?;
    let wait: usize = a.add_node(&timed(&format!("{seed} watch"), &[until, still]))?;
    let cmd: u32 = a.pool.add(react_as);
    let empty: u32 = a.pool.add("");
    let mv: usize = a.add_node(&build_play(&format!("{seed} react move"), cmd, empty, false))?;
    let after: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} reacted")))?;
    a.add_node(&run_of(&format!("{seed} hold or react"), &[wait, mv, after], false))
}

fn build_latch(a: &mut Ainb, seed: &str, react_as: &str, react_frames: i32, attack: usize) -> Res<usize> {
    let cmd: u32 = a.pool.add(react_as);
    let empty: u32 = a.pool.add("");
    let now: usize = a.add_node(&build_playing(&format!("{seed} react playing"), cmd, false))?;
    let was: usize = a.add_node(&build_playing(&format!("{seed} react on entry"), cmd, true))?;
    let fresh: usize = a.add_node(&Spec::query(NOT, &format!("{seed} not on entry")).linked(1, "Bool", was, 0).out(1, "Bool"))?;
    let on: usize = a.add_node(
        &Spec::query(AND, &format!("{seed} reacted now"))
            .linked(1, "ValueA", now, 0)
            .linked(1, "ValueB", fresh, 0)
            .out(1, "Result"),
    )?;
    let t: usize = a.add_node(&counter(&format!("{seed} react timer"), react_frames as f32))?;
    let mv: usize = a.add_node(&build_play(&format!("{seed} react keep"), cmd, empty, true))?;
    let tail: usize = a.add_node(&timed(&format!("{seed} react then end"), &[t, mv]))?;
    a.add_node(&hook::switch(&format!("{seed} react latch"), on, tail, attack))
}

fn build_hold(
    a: &mut Ainb,
    seed: &str,
    base_root: usize,
    at: i32,
    hold: i32,
    mode: &str,
    slow_rate: f32,
    react: Option<(&str, i32, &str)>,
    cut: i32,
) -> Res<usize> {
    let wind: usize = a.add_node(&counter(&format!("{seed} wind"), at as f32))?;
    let timer: usize = a.add_node(&counter(&format!("{seed} hold timer"), hold as f32))?;
    let mut pose: usize = build_pose(a, seed, mode, at, hold, slow_rate)?;
    if let Some((react_as, _, react_on)) = react {
        pose = build_watch(a, seed, pose, react_as, react_on)?;
    }
    let hold_par: usize = a.add_node(&timed(&format!("{seed} hold"), &[timer, pose]))?;
    let after: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} after")))?;
    let side: usize = a.add_node(&run_of(&format!("{seed} timing"), &[wind, hold_par, after], false))?;
    let attack: usize = if cut > 0 {
        let cap: usize = a.add_node(&counter(&format!("{seed} cut"), cut as f32))?;
        let capped: usize = a.add_node(&super::chains::unbusy(&format!("{seed} unbusy"), base_root))?;
        a.add_node(&timed(&format!("{seed} attack"), &[cap, capped, side]))?
    } else {
        a.add_node(&timed(&format!("{seed} attack"), &[base_root, side]))?
    };
    match react {
        Some((react_as, react_frames, _)) => build_latch(a, seed, react_as, react_frames, attack),
        None => Ok(attack),
    }
}

pub(super) fn build_draw(seed: &str, chance: i32) -> Spec<'_> {
    let p: f32 = chance as f32 / 100.0;
    let mut s: Spec = Spec::query(DRAW, seed)
        .constant(2, "FalseProbability", (1.0 - p).to_le_bytes().to_vec())
        .constant(2, "TrueProbability", p.to_le_bytes().to_vec())
        .out(1, "Bool");
    for x in s.props.iter_mut().filter(|x| x.1 == "OutputOnlyOnEnter") {
        x.2 = flag(true);
    }
    s
}

pub(super) fn input_closure(a: &Ainb, root: usize) -> Vec<usize> {
    let mut out: Vec<usize> = vec![root];
    let mut at: usize = 0;
    while at < out.len() {
        let cur: usize = out[at];
        at += 1;
        for k in 0..6 {
            for g in a.input_ids(cur, k) {
                if let Some(inp) = a.input(k, g)
                    && inp.src >= 0
                {
                    let src: usize = inp.src as usize;
                    if !out.contains(&src) {
                        out.push(src);
                    }
                }
            }
        }
        for k in 0..a.params[cur].pl.len() {
            for p in a.params[cur].group(k) {
                let dst: usize = p.a as usize;
                if dst < a.els.len() && !out.contains(&dst) && (k == CHILD_PLUGS || !reads_from(a, dst, cur)) {
                    out.push(dst);
                }
            }
        }
    }
    out
}

fn reads_from(a: &Ainb, i: usize, src: usize) -> bool {
    (0..6).any(|k| a.input_ids(i, k).into_iter().any(|g| a.input(k, g).is_some_and(|x| i32::from(x.src) == src as i32)))
}

pub(super) fn trim_plugs(a: &Ainb, ids: &[usize]) -> Res<Ainb> {
    let mut out: Ainb = a.clone();
    for &i in ids {
        for k in 0..out.params[i].pl.len() {
            for j in (0..out.params[i].group(k).len()).rev() {
                if !ids.contains(&(out.params[i].group(k)[j].a as usize)) {
                    out.params[i].remove_plug(k, j)?;
                }
            }
        }
    }
    Ok(out)
}

fn is_matching_action(item: &Nd, verb_hash: u32, base_var: &str) -> bool {
    let verb_ok: bool = match item.get("ActionVerb") {
        Some(Nd::U32(v)) => *v == verb_hash,
        Some(Nd::I32(v)) => (*v as u32) == verb_hash,
        _ => false,
    };
    verb_ok && item.get("ActionVerbVariation").and_then(Nd::as_str) == Some(base_var)
}

fn container_matches(c: &Nd, verb_hash: u32, base_var: &str) -> bool {
    c.get("ActionList")
        .and_then(Nd::as_arr)
        .is_some_and(|list| list.iter().any(|item| is_matching_action(item, verb_hash, base_var)))
}

fn selector_matches(y: &By, verb_hash: u32, base_var: &str) -> bool {
    y.root
        .get("ActionVerbContainers")
        .and_then(Nd::as_arr)
        .is_some_and(|arr| arr.iter().any(|c| container_matches(c, verb_hash, base_var)))
}

fn scale_f32_field(node: &mut Nd, key: &str, factor: f32) {
    if let Some(Nd::F32(v)) = node.get(key) {
        let scaled: f32 = *v * factor;
        node.set(key, Nd::F32(scaled));
    }
}

fn set_container_variation(c: &mut Nd, verb_hash: u32, base_var: &str, variation: &str) {
    if let Some(Nd::Arr(list)) = c.get_mut("ActionList") {
        for item in list.iter_mut() {
            if is_matching_action(item, verb_hash, base_var) {
                item.set("ActionVerbVariation", Nd::Str(variation.to_string()));
            }
        }
    }
}

fn patch_selector(y: &mut By, verb_hash: u32, base_var: &str, specs: &[(String, i32, f32)], chance: i32, close: Option<(f32, f32)>) -> bool {
    let Some(Nd::Arr(arr)) = y.root.get_mut("ActionVerbContainers") else {
        return false;
    };
    let mut matched: bool = false;
    let mut added: Vec<Nd> = Vec::new();
    let keep: f32 = (100 - chance) as f32 / 100.0;
    let take: f32 = chance as f32 / 100.0;
    for c in arr.iter_mut() {
        if !container_matches(c, verb_hash, base_var) {
            continue;
        }
        matched = true;
        if chance == 0 {
            continue;
        }
        let orig: Nd = c.clone();
        if chance == 100 {
            let (first_var, _, first_share): &(String, i32, f32) = &specs[0];
            set_container_variation(c, verb_hash, base_var, first_var);
            if *first_share < 1.0 {
                scale_f32_field(c, "RandomWeight", *first_share);
                scale_f32_field(c, "AddWeightOnNotPicked", *first_share);
            }
            for (var, _, share) in &specs[1..] {
                let mut dup: Nd = orig.clone();
                set_container_variation(&mut dup, verb_hash, base_var, var);
                scale_f32_field(&mut dup, "RandomWeight", *share);
                scale_f32_field(&mut dup, "AddWeightOnNotPicked", *share);
                added.push(dup);
            }
        } else {
            scale_f32_field(c, "RandomWeight", keep);
            scale_f32_field(c, "AddWeightOnNotPicked", keep);
            for (var, _, share) in specs {
                let mut dup: Nd = orig.clone();
                set_container_variation(&mut dup, verb_hash, base_var, var);
                let factor: f32 = take * *share;
                scale_f32_field(&mut dup, "RandomWeight", factor);
                scale_f32_field(&mut dup, "AddWeightOnNotPicked", factor);
                added.push(dup);
            }
        }
        if let Some((dist, weight)) = close {
            let dist_cond: Nd = Nd::Map(vec![
                ("$type".to_string(), Nd::Str("game__bsa__ActionVerbPickConditionDistance".to_string())),
                ("DefineNameHash".to_string(), Nd::U32(DIST_COND_HASH)),
                ("Distance".to_string(), Nd::F32(dist)),
                ("IsUseFarDistance".to_string(), Nd::Bool(false)),
            ]);
            for (var, _, share) in specs {
                let mut near: Nd = orig.clone();
                set_container_variation(&mut near, verb_hash, base_var, var);
                let w: f32 = weight * *share;
                near.set("RandomWeight", Nd::F32(w));
                near.set("AddWeightOnNotPicked", Nd::F32(w));
                match near.get_mut("PickConditions") {
                    Some(Nd::Arr(pcs)) => pcs.push(dist_cond.clone()),
                    _ => {
                        near.set("PickConditions", Nd::Arr(vec![dist_cond.clone()]));
                    }
                }
                added.push(near);
            }
        }
    }
    arr.extend(added);
    matched
}

fn asc_selector_paths(y: &By) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    let Some(seqs) = y.root.get("ActionSeqs").and_then(Nd::as_arr) else {
        return paths;
    };
    for seq in seqs {
        if let Some(p) = seq.get("ActionVerbContainerSelectorPath").and_then(Nd::as_str).and_then(resolve_ref)
            && !paths.contains(&p)
        {
            paths.push(p);
        }
        if let Some(Nd::Map(extra)) = seq.get("AddActionVerbContSelectorPaths") {
            for (_, v) in extra {
                if let Some(p) = v.as_str().and_then(resolve_ref)
                    && !paths.contains(&p)
                {
                    paths.push(p);
                }
            }
        }
    }
    paths
}

fn has_matching_selector(es: &[Entry], verb_hash: u32, base_var: &str) -> bool {
    es.iter()
        .filter(|e| e.name.starts_with(ASC_PREFIX) && e.name.ends_with(ASC_SUFFIX))
        .any(|asc_entry| {
            By::parse(&asc_entry.data).ok().is_some_and(|asc_by| {
                asc_selector_paths(&asc_by).into_iter().any(|avcs_path| {
                    es.iter()
                        .find(|e| e.name == avcs_path)
                        .and_then(|e| By::parse(&e.data).ok())
                        .is_some_and(|y| selector_matches(&y, verb_hash, base_var))
                })
            })
        })
}

fn container_paths(es: &[Entry]) -> Vec<String> {
    es.iter()
        .filter(|e| e.name.starts_with(ASC_PREFIX) && e.name.ends_with(ASC_SUFFIX))
        .map(|e| e.name.clone())
        .collect()
}

fn own_container(es: &[Entry], n: &Names, st: &mut State, asc: &str) -> Result<(), Fail> {
    let asc_new: String = if n.asc.as_deref() == Some(asc) {
        n.asc_new.clone().unwrap_or_else(|| n.new(asc))
    } else {
        n.new(asc)
    };
    let asc_np: String = st.ensure_byml(es, asc, asc_new)?;
    if let Some(sched) = st.ensure_sched(es, n)?
        && let Some((_, sby)) = st.bymls.get_mut(&sched)
        && let Some(Nd::Arr(verbs)) = sby.root.get_mut("BrainVerbs")
    {
        let old_work: String = pk::work(asc);
        let new_work: String = pk::work(&asc_np);
        for v in verbs.iter_mut() {
            if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(old_work.as_str()) {
                v.set("ActionSeqContainer", Nd::Str(new_work.clone()));
            }
        }
    }
    Ok(())
}

fn seq_graph(seq: &Nd) -> Option<String> {
    let name: &str = seq.get("AinPath").and_then(Nd::as_str)?.rsplit('/').next()?;
    Some(format!("{AI_DIR}{}.ainb", name.strip_suffix(".ain")?))
}

fn simple_rows(y: &By, verb_hash: u32, base_var: &str) -> Vec<(usize, String)> {
    let Some(seqs) = y.root.get("ActionSeqs").and_then(Nd::as_arr) else {
        return Vec::new();
    };
    seqs.iter()
        .enumerate()
        .filter(|(_, s)| s.get("$type").and_then(Nd::as_str) == Some(SIMPLE_SEQ) && is_matching_action(s, verb_hash, base_var))
        .filter_map(|(i, s)| Some((i, seq_graph(s)?)))
        .collect()
}

fn is_blackboard_input(a: &Ainb, i: usize, kind: usize, name: &str) -> bool {
    a.find_in(i, kind, name)
        .and_then(|g| a.input(kind, g))
        .is_some_and(|x| x.src == -1 && x.flags & LINKED != 0)
}

fn container_invokes(a: &Ainb) -> Vec<usize> {
    [INVOKE, SET_VERB]
        .iter()
        .flat_map(|name| a.find_els(name))
        .filter(|&i| is_blackboard_input(a, i, S32_KIND, "ActionVerb") && is_blackboard_input(a, i, STR_KIND, "ActionVerbVariation"))
        .collect()
}

fn aims_live(a: &Ainb, invoke: usize) -> bool {
    a.find_in(invoke, VEC3_KIND, "TargetPos")
        .and_then(|g| a.input(VEC3_KIND, g))
        .and_then(|x| usize::try_from(x.src).ok())
        .is_some_and(|src| {
            input_closure(a, src)
                .into_iter()
                .any(|i| a.el_name(i) == super::steer::LIVE_TARGET && a.prop_bool(i, "OutputOnlyOnEnter") == Some(false))
        })
}

fn gate_invokes(
    a: &mut Ainb,
    invokes: Vec<(usize, Option<u32>)>,
    label: &str,
    verb_num: i32,
    specs: &[(String, i32, f32)],
    chance: i32,
    track: bool,
    guard: Option<(&str, bool)>,
) -> Res<()> {
    let snap: Ainb = a.clone();
    for (idx, (orig_inv, key)) in invokes.into_iter().enumerate() {
        let parents: Vec<(usize, usize)> = a.parents_of(orig_inv);
        if parents.is_empty() {
            return Err(E::Format("The attack invoke has no parent"));
        }
        let seed: String = format!("{label} {idx}");
        let is_leaf: bool = snap.params[orig_inv].group(2).is_empty();
        let shares_sources: bool = snap.params[orig_inv].plugs.is_empty();
        let ids: Vec<usize> = input_closure(&snap, orig_inv);
        let lone: Ainb = trim_plugs(&snap, &ids)?;
        let mut invs: Vec<usize> = Vec::with_capacity(specs.len());
        for (var_idx, (var_name, _, _)) in specs.iter().enumerate() {
            let copy_seed: String = format!("{seed} invoke {var_idx}");
            let feint_inv: usize = if is_leaf {
                clone_leaf(a, orig_inv, &copy_seed)?
            } else if shares_sources {
                copy_sharing_sources(a, orig_inv, &copy_seed)?
            } else {
                graft(a, &lone, &ids, &copy_seed)?[0]
            };
            a.force_str_const(feint_inv, "ActionVerbVariation", var_name)?;
            if track {
                let slot: i32 = snap.in_s32(orig_inv, "TargetSlot").unwrap_or(0);
                let live: Option<usize> = snap.find_els(TARGET_POS).into_iter().find(|&i| snap.in_s32(i, "TargetSlot") == Some(slot));
                match live {
                    Some(node) => a.feed(feint_inv, VEC3_KIND, "TargetPos", node, "TargetPos")?,
                    None if aims_live(&snap, orig_inv) => {}
                    None => return Err(E::Format("The fight graph has no live position for the attack target")),
                }
            }
            invs.push(feint_inv);
        }
        let feint_branch: usize = if invs.len() == 1 {
            invs[0]
        } else {
            let split_roll: usize = a.add_node(&build_draw(&format!("{seed} split roll"), 50))?;
            sticky_switch(a, &format!("{seed} split gate"), split_roll, invs[0], invs[1])?
        };
        let roll: usize = build_roll(a, &seed, chance, verb_num, key)?;
        let pick: usize = sticky_switch(a, &format!("{seed} gate"), roll, feint_branch, orig_inv)?;
        let sel: usize = match guard {
            Some((bb_key, want)) => super::chains::bool_gate(a, &seed, bb_key, want, pick, orig_inv)?,
            None => pick,
        };
        for (parent, plug_idx) in parents {
            a.params[parent].plugs[plug_idx].a = sel as u32;
        }
    }
    Ok(())
}

fn apply_simple_seqs(
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    verb_hash: u32,
    base_var: &str,
    label: &str,
    specs: &[(String, i32, f32)],
    chance: i32,
) -> Result<bool, Fail> {
    let mut gated: BS<String> = BS::new();
    for asc in container_paths(es) {
        let rows: Vec<(usize, String)> = match st.bymls.get(&asc) {
            Some((_, y)) => simple_rows(y, verb_hash, base_var),
            None => simple_rows(&By::parse(&find_entry(es, &asc)?.data)?, verb_hash, base_var),
        };
        for (row, cur) in rows {
            let key: String = st.ainbs.iter().find(|(_, (np, _))| *np == cur).map(|(k, _)| k.clone()).unwrap_or_else(|| cur.clone());
            let dst: String = ensure_global_or_pack_ainb(es, rf, n, st, &key, CARD.id)?;
            if gated.insert(key.clone()) {
                let shared: bool = st.bymls.values().any(|(_, y)| {
                    y.root.get("ActionSeqs").and_then(Nd::as_arr).is_some_and(|seqs| {
                        seqs.iter().any(|s| seq_graph(s).as_deref() == Some(dst.as_str()) && !is_matching_action(s, verb_hash, base_var))
                    })
                });
                if shared {
                    return Err(Refusal::new(Kind::Graph, format!("{}: {key} already serves another action, so {label} cannot use it", n.enemy)).into());
                }
                let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&key).ok_or(E::Format("Missing simple sequence graph"))?;
                let invokes: Vec<(usize, Option<u32>)> = container_invokes(a).into_iter().map(|i| (i, None)).collect();
                if invokes.is_empty() {
                    return Err(Refusal::new(Kind::Graph, format!("{}: {key} never invokes the action of its container", n.enemy)).into());
                }
                gate_invokes(a, invokes, label, 0, specs, chance, false, None)?;
            }
            own_container(es, n, st, &asc)?;
            if let Some((_, y)) = st.bymls.get_mut(&asc)
                && let Some(Nd::Arr(seqs)) = y.root.get_mut("ActionSeqs")
                && let Some(seq) = seqs.get_mut(row)
            {
                let rep: String = replace_ain_ref_or_default(seq.get("AinPath").and_then(Nd::as_str), &cur, &dst);
                seq.set("AinPath", Nd::Str(rep));
            }
        }
    }
    Ok(!gated.is_empty())
}

fn apply_selectors(
    es: &[Entry],
    n: &Names,
    st: &mut State,
    verb_hash: u32,
    base_var: &str,
    specs: &[(String, i32, f32)],
    chance: i32,
    close: Option<(f32, f32)>,
) -> Result<bool, Fail> {
    let mut patched: BM<String, String> = BM::new();
    let mut matched_any: bool = false;
    for asc in container_paths(es) {
        let asc_by: By = match By::parse(&find_entry(es, &asc)?.data) {
            Ok(y) => y,
            Err(_) => continue,
        };
        let refs: Vec<String> = asc_selector_paths(&asc_by);
        let mut asc_hits: Vec<String> = Vec::new();
        for avcs_path in refs {
            if patched.contains_key(&avcs_path) {
                asc_hits.push(avcs_path);
                continue;
            }
            let Some(avcs_entry) = es.iter().find(|e| e.name == avcs_path) else {
                continue;
            };
            let Ok(avcs_by) = By::parse(&avcs_entry.data) else {
                continue;
            };
            if !selector_matches(&avcs_by, verb_hash, base_var) {
                continue;
            }
            let avcs_new: String = st.ensure_byml(es, &avcs_path, n.new(&avcs_path))?;
            if let Some((_, y)) = st.bymls.get_mut(&avcs_path) {
                patch_selector(y, verb_hash, base_var, specs, chance, close);
            }
            patched.insert(avcs_path.clone(), avcs_new);
            asc_hits.push(avcs_path);
        }
        if asc_hits.is_empty() {
            continue;
        }
        matched_any = true;
        own_container(es, n, st, &asc)?;
        if let Some((_, by)) = st.bymls.get_mut(&asc)
            && let Some(Nd::Arr(seqs)) = by.root.get_mut("ActionSeqs")
        {
            for seq in seqs.iter_mut() {
                if let Some(p) = seq.get("ActionVerbContainerSelectorPath").and_then(Nd::as_str).and_then(resolve_ref)
                    && let Some(avcs_new) = patched.get(&p)
                {
                    seq.set("ActionVerbContainerSelectorPath", Nd::Str(pk::work(avcs_new)));
                }
                if let Some(Nd::Map(extra)) = seq.get_mut("AddActionVerbContSelectorPaths") {
                    for (_, v) in extra.iter_mut() {
                        if let Some(p) = v.as_str().and_then(resolve_ref)
                            && let Some(avcs_new) = patched.get(&p)
                        {
                            *v = Nd::Str(pk::work(avcs_new));
                        }
                    }
                }
            }
        }
    }
    Ok(matched_any)
}

pub(crate) fn can_feint_pack(es: &[Entry]) -> bool {
    let has_root: bool = es.iter().any(|e| {
        e.name.ends_with(".action.root.ainb")
            && Ainb::parse(&e.data).ok().is_some_and(|a| a.cmd_root("BasicAttack").is_some())
    });
    let has_seq: bool = es.iter().any(|e| {
        e.name.ends_with("_LandBattle.actionseq.root.ainb")
            && Ainb::parse(&e.data).ok().is_some_and(|a| !matching_invokes(&a, 112, "").is_empty())
    });
    let has_sel: bool = has_matching_selector(es, murmur3_32(b"BasicAttack", 0), "");
    has_root && (has_seq || has_sel)
}

pub(super) fn matching_invokes(a: &Ainb, verb_num: i32, base_var: &str) -> Vec<usize> {
    let mut found: Vec<usize> = a.find_els(INVOKE);
    found.extend(a.find_els(SET_VERB));
    found.sort_unstable();
    found.retain(|&i| a.in_s32(i, "ActionVerb") == Some(verb_num) && a.in_str(i, "ActionVerbVariation") == Some(base_var));
    found
}

fn has_split_parents(a: &Ainb, i: usize) -> bool {
    let parents: BS<usize> = a.parents_of(i).into_iter().map(|(parent, _)| parent).collect();
    a.el_name(i) == SET_VERB && parents.len() > 1
}

fn fed_verb_key(a: &Ainb, i: usize, verb_num: i32) -> Option<u32> {
    let key: u32 = a.in_key(i, S32_KIND, "ActionVerb")?;
    let name: &str = a.s32_key_name(key)?;
    a.find_els(SET_S32)
        .into_iter()
        .any(|s| {
            a.prop_s32(s, "BlackboardType") == Some(0)
                && a.prop_str(s, "BlackboardKey") == Some(name)
                && a.in_key(s, S32_KIND, "S32").is_none()
                && a.in_s32(s, "S32") == Some(verb_num)
        })
        .then_some(key)
}

fn fight_invokes(a: &Ainb, verb_num: i32, base_var: &str) -> Vec<(usize, Option<u32>)> {
    let mut found: Vec<(usize, Option<u32>)> = matching_invokes(a, verb_num, base_var).into_iter().map(|i| (i, None)).collect();
    for i in a.find_els(INVOKE) {
        if a.in_str(i, "ActionVerbVariation") != Some(base_var) {
            continue;
        }
        if let Some(key) = fed_verb_key(a, i, verb_num) {
            found.retain(|&(j, _)| j != i);
            found.push((i, Some(key)));
        }
    }
    found.retain(|&(i, _)| !a.parents_of(i).is_empty());
    found.sort_unstable();
    found
}

fn seq_graph_paths(es: &[Entry]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for e in es {
        if !e.name.starts_with(ASC_PREFIX) || !e.name.contains(LAND_BATTLE) || !e.name.ends_with(ASC_SUFFIX) {
            continue;
        }
        let Ok(y): Res<By> = By::parse(&e.data) else {
            continue;
        };
        for seq in y.root.get("ActionSeqs").and_then(Nd::as_arr).into_iter().flatten() {
            let name: Option<&str> = seq
                .get("AinPath")
                .and_then(Nd::as_str)
                .and_then(|p| p.rsplit('/').next())
                .and_then(|f| f.strip_suffix(".ain"));
            if let Some(name) = name {
                let path: String = format!("{AI_DIR}{name}.ainb");
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    paths
}

fn land_battle_invokes(
    es: &[Entry],
    rf: &mut Romfs,
    st: &State,
    path: &str,
    verb_num: i32,
    base_var: &str,
) -> Result<(Vec<(usize, Option<u32>)>, bool), Fail> {
    let pick = |a: &Ainb| -> (Vec<(usize, Option<u32>)>, bool) {
        let found: Vec<(usize, Option<u32>)> = fight_invokes(a, verb_num, base_var);
        let split: bool = found.iter().any(|&(i, _)| has_split_parents(a, i));
        (found, split)
    };
    if let Some((_, a)) = st.ainbs.get(path) {
        return Ok(pick(a));
    }
    if let Some(e) = es.iter().find(|e| e.name == path) {
        return Ok(pick(&Ainb::parse(&e.data)?));
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    match global.iter().find(|e| e.name == path) {
        Some(e) => Ok(pick(&Ainb::parse(&e.data)?)),
        None => Ok((Vec::new(), false)),
    }
}

pub(super) fn fight_graphs(es: &[Entry], n: &Names) -> Vec<String> {
    if let Ok(path) = resolve_graph(es, n, &Graph::Fight(LAND_BATTLE.to_string())) {
        return vec![path];
    }
    seq_graph_paths(es)
}

pub(super) fn sticky_switch(a: &mut Ainb, seed: &str, input: usize, yes: usize, no: usize) -> Res<usize> {
    let mut sw: Spec = hook::switch(seed, input, yes, no);
    for x in sw.props.iter_mut().filter(|x| x.1 == "IsNoSelectWhenChildBusy") {
        x.2 = flag(true);
    }
    a.add_node(&sw)
}

fn dispatch_at_root(
    es: &[Entry],
    n: &Names,
    st: &mut State,
    command: &str,
    variation: &str,
    specs: &[(String, i32, f32)],
    chance: i32,
) -> Result<bool, Fail> {
    let action_path: String = n
        .bsa
        .as_deref()
        .and_then(|bsa| bsa_ainb_path(es, bsa, "ActionSlotMainAin"))
        .ok_or(E::Format("Missing action root path"))?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&action_path).ok_or(E::Format("Missing action root graph"))?;
    let (base_verb, _): (&str, &str) = command.split_once(':').unwrap_or((command, ""));
    let mut var_roots: Vec<usize> = Vec::with_capacity(specs.len());
    for (var_name, _, _) in specs {
        var_roots.push(a.cmd_root(&format!("{base_verb}:{var_name}")).ok_or(E::Format("Missing variation command root"))?);
    }
    if var_roots.is_empty() {
        return Ok(false);
    }
    dispatch_in_root(a, command, &format!("{} root dispatch {command}:{variation}", n.enemy), &var_roots, chance)?;
    Ok(true)
}

pub(super) fn dispatch_in_root(a: &mut Ainb, command: &str, seed: &str, branches: &[usize], chance: i32) -> Res<()> {
    let cur: usize = a.cmd_root(command).ok_or(E::Format("Missing command root"))?;
    let alt: usize = if branches.len() == 1 {
        branches[0]
    } else {
        let split_roll: usize = a.add_node(&build_draw(&format!("{seed} split roll"), 50))?;
        sticky_switch(a, &format!("{seed} split gate"), split_roll, branches[0], branches[1])?
    };
    let roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), chance))?;
    let sel: usize = sticky_switch(a, &format!("{seed} gate"), roll, alt, cur)?;
    crate::ainb::graft::set_command(a, command, sel)
}

fn build_roll(a: &mut Ainb, seed: &str, chance: i32, verb_num: i32, key: Option<u32>) -> Res<usize> {
    let roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), chance))?;
    let Some(key) = key else {
        return Ok(roll);
    };
    let same: usize = a.add_node(
        &Spec::query(SAME_S32, &format!("{seed} verb check"))
            .idle(S32_KIND, "S32", vec![0; 4])
            .constant(S32_KIND, "S32Base", verb_num.to_le_bytes().to_vec())
            .out(1, "Bool"),
    )?;
    a.force_s32_key(same, "S32", key)?;
    a.add_node(
        &Spec::query(AND, &format!("{seed} roll and verb"))
            .linked(1, "ValueA", roll, 0)
            .linked(1, "ValueB", same, 0)
            .out(1, "Result"),
    )
}

pub(super) fn patch_dispatch(
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    command: &str,
    variation: &str,
    specs: &[(String, i32, f32)],
    chance: i32,
    close: Option<(f32, f32)>,
    track: bool,
    guard: Option<(&str, bool)>,
) -> Result<bool, Fail> {
    let (base_verb, base_var): (&str, &str) = command.split_once(':').unwrap_or((command, ""));
    let verb: Option<i32> = verb_id(base_verb);
    let verb_hash: u32 = murmur3_32(base_verb.as_bytes(), 0);
    let label: String = format!("{} dispatch {command}:{variation}", n.enemy);
    let matched_sel: bool = apply_selectors(es, n, st, verb_hash, base_var, specs, chance, close)?;
    let matched_simple: bool = apply_simple_seqs(es, rf, n, st, verb_hash, base_var, &label, specs, chance)?;
    let mut matched_seq: bool = false;
    let (verb_num, seq_paths): (i32, Vec<String>) = match verb {
        Some(v) => (v, fight_graphs(es, n)),
        _ => (0, Vec::new()),
    };
    let mut hits: Vec<(String, Vec<(usize, Option<u32>)>)> = Vec::new();
    let mut split: bool = false;
    for seq_path in seq_paths {
        let (invokes, shared): (Vec<(usize, Option<u32>)>, bool) = land_battle_invokes(es, rf, st, &seq_path, verb_num, base_var)?;
        split |= shared;
        if !invokes.is_empty() {
            hits.push((seq_path, invokes));
        }
    }
    if (track || guard.is_some()) && (matched_sel || matched_simple || split) {
        let what: &str = if track { "track" } else { "require_bool" };
        return Err(Refusal::new(Kind::BadValue, format!("{}: {what} needs a fight graph that invokes {command} itself", n.enemy)).into());
    }
    if split && !matched_sel && !matched_simple {
        return dispatch_at_root(es, n, st, command, variation, specs, chance);
    }
    for (seq_path, seq_invokes) in hits {
        matched_seq = true;
        let seq_dst: String = ensure_global_or_pack_ainb(es, rf, n, st, &seq_path, "feint")?;
        let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&seq_path).ok_or(E::Format("Missing LandBattle graph"))?;
        gate_invokes(a, seq_invokes, &label, verb_num, specs, chance, track, guard)?;
        st.repoint_ainb(es, n, &seq_path, &seq_dst, &mut BS::new())?;
    }
    Ok(matched_sel || matched_simple || matched_seq)
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at_idx: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at_idx).at_card(CARD.id);
    let command: String = param_str(&CARD, values, "command", at_idx)?;
    let variation: String = param_str(&CARD, values, "variation", at_idx)?;
    let chance: i32 = param_s32(&CARD, values, "chance", at_idx)?;
    let wind_at: i32 = param_s32(&CARD, values, "at", at_idx)?;
    let hold: i32 = param_s32(&CARD, values, "hold", at_idx)?;
    let hold_long: i32 = param_s32(&CARD, values, "hold_long", at_idx)?;
    let mode: String = param_str(&CARD, values, "mode", at_idx)?;
    let slow_rate: f32 = param_f32(&CARD, values, "slow_rate", at_idx)?;
    let close_within: f32 = param_f32(&CARD, values, "close_within", at_idx)?;
    let close_weight: f32 = param_f32(&CARD, values, "close_weight", at_idx)?;
    let react_as: String = param_str(&CARD, values, "react_as", at_idx)?;
    let react_frames: i32 = param_s32(&CARD, values, "react_frames", at_idx)?;
    let react_on: String = param_str(&CARD, values, "react_on", at_idx)?;
    let cut: i32 = param_s32(&CARD, values, "cut", at_idx)?;
    let in_action_root: bool = param_bool(&CARD, values, "in_action_root", at_idx)?;
    if !(0..=360).contains(&cut) {
        return Err(refuse("Use 0 to 360 frames for cut".into()).into());
    }
    if !(0..=100).contains(&chance) || !(1..=MAX_WIND_AT).contains(&wind_at) || !(1..=MAX_HOLD).contains(&hold) {
        return Err(refuse("Use 0 to 100 percent, 1 to 120 wind-up frames and 1 to 90 hold frames".into()).into());
    }
    if !(0..=90).contains(&hold_long) {
        return Err(refuse("Use 0 to disable or 1 to 90 long hold frames".into()).into());
    }
    if hold_long > 0 && hold_long == hold {
        return Err(refuse("Long hold length must differ from hold length when enabled".into()).into());
    }
    if !(1..=120).contains(&react_frames) {
        return Err(refuse("Use 1 to 120 counter frames".into()).into());
    }
    if !react_as.is_empty() && (react_as.len() > 64 || !react_as.bytes().all(|b| b.is_ascii_graphic())) {
        return Err(refuse(format!("Invalid counter AS command {react_as:?}")).into());
    }
    if react_on != "swing_or_hit" && react_on != "hit" {
        return Err(refuse(format!("Unknown react_on {react_on}: use swing_or_hit or hit")).into());
    }
    if mode != "sway" && mode != "freeze" && mode != "slow" && mode != "tug" {
        return Err(refuse(format!("Unknown feint mode {mode}: use sway, freeze, slow, or tug")).into());
    }
    if !(MIN_SLOW_RATE..=MAX_SLOW_RATE).contains(&slow_rate) {
        return Err(refuse("Use 0.1 to 0.9 for slow_rate".into()).into());
    }
    if mode == "slow" && (hold < MIN_SLOW_HOLD || (hold_long > 0 && hold_long < MIN_SLOW_HOLD)) {
        return Err(refuse("Slow mode requires hold length of at least 12 frames".into()).into());
    }
    if mode == "tug" && (!matches!(hold, 26 | 52 | 78) || hold_long != 0) {
        return Err(refuse("Tug mode requires hold 26, 52, or 78 and hold_long 0".into()).into());
    }
    if close_within != 0.0 && !(0.5..=10.0).contains(&close_within) {
        return Err(refuse("Use 0 to disable or 0.5 to 10.0 for close_within".into()).into());
    }
    if !(0.1..=5.0).contains(&close_weight) {
        return Err(refuse("Use 0.1 to 5.0 for close_weight".into()).into());
    }
    let close: Option<(f32, f32)> = if close_within > 0.0 {
        Some((close_within, close_weight))
    } else {
        None
    };
    if !valid_command_name(&variation) || variation.contains(':') {
        return Err(refuse(format!("Invalid feint variation name {variation:?}")).into());
    }
    let specs: Vec<(String, i32, f32)> = if hold_long > 0 {
        vec![
            (format!("{variation}Short"), hold, 0.5),
            (format!("{variation}Long"), hold_long, 0.5),
        ]
    } else {
        vec![(variation.clone(), hold, 1.0)]
    };
    let (base_verb, _): (&str, &str) = command.split_once(':').unwrap_or((command.as_str(), ""));
    for (var_name, _, _) in &specs {
        let full_cmd: String = format!("{base_verb}:{var_name}");
        if !valid_command_name(&full_cmd) {
            return Err(refuse(format!("Feint command name {full_cmd:?} must be 1 to 40 printable ASCII chars")).into());
        }
    }
    let react: Option<(&str, i32, &str)> = if react_as.is_empty() {
        None
    } else {
        Some((react_as.as_str(), react_frames, react_on.as_str()))
    };

    let (action_path, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at_idx, CARD.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&action_path).ok_or(E::Format("Missing action root graph"))?;
    let base_root: usize = a
        .cmd_root(&command)
        .ok_or_else(|| refuse(format!("{} has no {command} action", n.base)))?;
    let mut feint_roots: Vec<usize> = Vec::with_capacity(specs.len());
    for (var_name, hold_f, _) in &specs {
        let full_cmd: String = format!("{base_verb}:{var_name}");
        if a.cmd_root(&full_cmd).is_some() {
            return Err(refuse(format!("{full_cmd} already exists in ActionRoot")).into());
        }
        let seed: String = format!("{} feint {}", n.enemy, full_cmd);
        let feint_root: usize = build_hold(a, &seed, base_root, wind_at, *hold_f, &mode, slow_rate, react, cut)?;
        add_command(a, &full_cmd, feint_root, &format!("{seed} cmd"))?;
        feint_roots.push(feint_root);
    }
    if in_action_root {
        dispatch_in_root(a, &command, &format!("{} root feint {command}:{variation}", n.enemy), &feint_roots, chance)?;
        return Ok(());
    }

    if !patch_dispatch(es, rf, n, st, &command, &variation, &specs, chance, close, false, None)? {
        return Err(refuse(format!("LandBattle has no {command} invoke or ActionVerbContainerSelector entry")).into());
    }
    Ok(())
}

pub fn until(a: &mut Ainb, seed: &str, frames: f32, cond: usize, hold: usize) -> Res<usize> {
    let stop: usize = a.add_node(
        &Spec::node(UNTIL, &format!("{seed} stop"))
            .prop(0, "FalseResult", 0i32.to_le_bytes().to_vec())
            .prop(0, "TrueResult", ON_FINISH.to_le_bytes().to_vec())
            .linked(1, "Bool", cond, 0),
    )?;
    let done: usize = a.add_node(&Spec::node(SUCCESS, &format!("{seed} done")))?;
    let limit: usize = a.add_node(
        &Spec::node(TIMER, &format!("{seed} limit"))
            .prop(1, "IsCountUpdateOnReset", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .prop(2, "CountFrames", frames.to_le_bytes().to_vec())
            .prop(2, "RandomAddCountFrames", 0.0f32.to_le_bytes().to_vec())
            .spare(2, "CurrentFrame")
            .spare(2, "FinishFrame")
            .kid(stop, "NotFinish")
            .kid(done, "Finish"),
    )?;
    let par_seed: String = format!("{seed} par");
    let mut par: Spec = Spec::composite(SIMULTANEOUS, &par_seed)
        .prop(0, "EndPolicy", 0i32.to_le_bytes().to_vec())
        .prop(0, "ResultPolicy", FIRST_CHILD.to_le_bytes().to_vec());
    for c in [limit, hold] {
        par = par.kid(c, "");
    }
    a.add_node(&par)
}

pub fn clear_on_enter(a: &mut Ainb, cmd: &str, key: &str, seed: &str) -> Res<()> {
    let orig: usize = a.cmd_root(cmd).ok_or(E::Format("clear_on_enter: missing action command"))?;
    let key_b: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    let clear: usize = a.add_node(
        &Spec::node(SET_BB_BOOL, &format!("{seed} clear"))
            .prop(1, "ExecuteEveryFrame", flag(false))
            .prop(1, "Value", flag(false))
            .prop(3, "BBKey", key_b),
    )?;
    let leave: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} leave")))?;
    let split: usize = a.add_node(
        &Spec::composite(SPLIT_TIMING, &format!("{seed} split"))
            .prop(0, "ChildStateSyncPolicy", 0i32.to_le_bytes().to_vec())
            .kid(clear, "Enter")
            .kid(orig, "Update")
            .kid(leave, "Leave"),
    )?;
    set_command(a, cmd, split)
}

#[cfg(test)]
mod tests {
    use super::super::combat::slot_hash;
    use super::*;
    use crate::ainb::audit;
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{Change, Recipe};

    fn romfs() -> Option<Romfs> {
        let dir: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if dir.is_dir() { Romfs::open(&dir).ok() } else { None }
    }

    fn make_feint_recipe(enemy: &str, base: &str, values: Vec<(&str, J)>) -> Recipe {
        Recipe {
            format: crate::fight::recipe::FORMAT_V2,
            enemy: enemy.to_string(),
            base: base.to_string(),
            changes: vec![Change::Behavior {
                id: "feint".to_string(),
                card: "feint".to_string(),
                values: values.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            }],
            enhanced: Vec::new(),
            multiplayer: Vec::new(),
            inherit_base_layers: true,
            layout: None,
        }
    }

    fn find_selector_weights(y: &By, verb_hash: u32, variation: &str) -> Vec<(f32, f32)> {
        let mut out: Vec<(f32, f32)> = Vec::new();
        let Some(arr) = y.root.get("ActionVerbContainers").and_then(Nd::as_arr) else {
            return out;
        };
        for c in arr {
            let hit: bool = c.get("ActionList").and_then(Nd::as_arr).is_some_and(|list| {
                list.iter().any(|item| {
                    let v_ok: bool = match item.get("ActionVerb") {
                        Some(Nd::U32(v)) => *v == verb_hash,
                        Some(Nd::I32(v)) => (*v as u32) == verb_hash,
                        _ => false,
                    };
                    v_ok && item.get("ActionVerbVariation").and_then(Nd::as_str) == Some(variation)
                })
            });
            if hit {
                let rw: f32 = match c.get("RandomWeight") {
                    Some(Nd::F32(v)) => *v,
                    _ => -1.0,
                };
                let aw: f32 = match c.get("AddWeightOnNotPicked") {
                    Some(Nd::F32(v)) => *v,
                    _ => -1.0,
                };
                out.push((rw, aw));
            }
        }
        out
    }

    #[test]
    fn feat_feint_selector_weight_splitting_handles_zero_partial_and_full_chance() {
        let h: u32 = murmur3_32(b"BasicAttack", 0);
        let mk = |verb_node: Nd| -> By {
            By {
                version: 7,
                big: false,
                root: Nd::Map(vec![(
                    "ActionVerbContainers".to_string(),
                    Nd::Arr(vec![Nd::Map(vec![
                        (
                            "ActionList".to_string(),
                            Nd::Arr(vec![Nd::Map(vec![
                                ("ActionVerb".to_string(), verb_node),
                                ("ActionVerbVariation".to_string(), Nd::Str(String::new())),
                            ])]),
                        ),
                        ("AddWeightOnNotPicked".to_string(), Nd::F32(0.5)),
                        ("RandomWeight".to_string(), Nd::F32(1.0)),
                    ])]),
                )]),
            }
        };

        let single: Vec<(String, i32, f32)> = vec![("Feint".to_string(), 24, 1.0)];
        let dual: Vec<(String, i32, f32)> = vec![
            ("FeintShort".to_string(), 18, 0.5),
            ("FeintLong".to_string(), 44, 0.5),
        ];

        let mut y30: By = mk(Nd::U32(h));
        assert!(patch_selector(&mut y30, h, "", &single, 30, None));
        let orig30: Vec<(f32, f32)> = find_selector_weights(&y30, h, "");
        let feint30: Vec<(f32, f32)> = find_selector_weights(&y30, h, "Feint");
        assert_eq!(orig30.len(), 1);
        assert_eq!(feint30.len(), 1);
        assert!((orig30[0].0 - 0.7).abs() < 1e-5);
        assert!((orig30[0].1 - 0.35).abs() < 1e-5);
        assert!((feint30[0].0 - 0.3).abs() < 1e-5);
        assert!((feint30[0].1 - 0.15).abs() < 1e-5);

        let mut y100: By = mk(Nd::I32(h as i32));
        assert!(patch_selector(&mut y100, h, "", &single, 100, None));
        assert!(find_selector_weights(&y100, h, "").is_empty());
        assert_eq!(find_selector_weights(&y100, h, "Feint"), vec![(1.0, 0.5)]);

        let mut y0: By = mk(Nd::U32(h));
        assert!(patch_selector(&mut y0, h, "", &single, 0, None));
        assert_eq!(find_selector_weights(&y0, h, ""), vec![(1.0, 0.5)]);
        assert!(find_selector_weights(&y0, h, "Feint").is_empty());

        let mut yd30: By = mk(Nd::U32(h));
        assert!(patch_selector(&mut yd30, h, "", &dual, 30, None));
        let od30: Vec<(f32, f32)> = find_selector_weights(&yd30, h, "");
        let sd30: Vec<(f32, f32)> = find_selector_weights(&yd30, h, "FeintShort");
        let ld30: Vec<(f32, f32)> = find_selector_weights(&yd30, h, "FeintLong");
        assert!((od30[0].0 - 0.7).abs() < 1e-5);
        assert!((sd30[0].0 - 0.15).abs() < 1e-5);
        assert!((ld30[0].0 - 0.15).abs() < 1e-5);

        let mut yd100: By = mk(Nd::U32(h));
        assert!(patch_selector(&mut yd100, h, "", &dual, 100, None));
        assert!(find_selector_weights(&yd100, h, "").is_empty());
        assert_eq!(find_selector_weights(&yd100, h, "FeintShort"), vec![(0.5, 0.25)]);
        assert_eq!(find_selector_weights(&yd100, h, "FeintLong"), vec![(0.5, 0.25)]);
    }

    #[test]
    fn feat_two_move_feint_iron_knuckle_in_place_and_moblin_club() {
        let Some(mut rf) = romfs() else { return };
        let basic_hash: u32 = murmur3_32(b"BasicAttack", 0);
        for (enemy, at, hold, mode, expected_invokes, expect_selectors) in [
            ("Enemy_IronKnuckle_White", 17i64, 24i64, "sway", 2usize, true),
            ("Enemy_Moblin_Club", 20i64, 24i64, "sway", 1usize, false),
        ] {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(enemy)).unwrap()).unwrap();
            assert!(can_feint_pack(&es), "{enemy}");
            let r: Recipe = make_feint_recipe(
                enemy,
                enemy,
                vec![
                    ("command", J::from("BasicAttack")),
                    ("variation", J::from("Feint")),
                    ("chance", J::Int(30)),
                    ("at", J::Int(at)),
                    ("hold", J::Int(hold)),
                    ("mode", J::from(mode)),
                ],
            );
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let action_a: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            assert!(audit(&action_a).is_empty(), "{enemy} action audit: {:?}", audit(&action_a));
            assert!(action_a.cmd_root("BasicAttack").is_some());
            assert!(action_a.cmd_root("BasicAttack:Feint").is_some());
            assert!(action_a.find_els(RATE).len() >= 1);
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(hold as f32)));
            let action_raw: Vec<u8> = action_a.write().unwrap();
            assert_eq!(Ainb::parse(&action_raw).unwrap().write().unwrap(), action_raw);

            let seq_path: &String = ap.own.iter().find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb")).unwrap();
            let seq_a: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
            assert!(audit(&seq_a).is_empty(), "{enemy} seq audit: {:?}", audit(&seq_a));
            let feint_invokes: usize = seq_a
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some("Feint"))
                .count();
            let normal_invokes: usize = seq_a
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some(""))
                .count();
            assert_eq!(feint_invokes, expected_invokes, "{enemy}");
            assert_eq!(normal_invokes, expected_invokes, "{enemy}");
            assert_eq!(seq_a.find_els(DRAW).len(), expected_invokes, "{enemy}");
            let seq_raw: Vec<u8> = seq_a.write().unwrap();
            assert_eq!(Ainb::parse(&seq_raw).unwrap().write().unwrap(), seq_raw);

            if expect_selectors {
                let actor_by: By = By::parse(&find_entry(&ap.entries, &pk::actor_file(enemy)).unwrap().data).unwrap();
                let bsa_ref: &str = actor_by.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).unwrap();
                let bsa_path: String = resolve_ref(bsa_ref).unwrap();
                assert!(ap.own.contains(&bsa_path), "{enemy} BSAParam not privatized: {bsa_path}");
                let bsa_by: By = By::parse(&find_entry(&ap.entries, &bsa_path).unwrap().data).unwrap();
                let sched_ref: &str = bsa_by.root.get("SchedulerParamPath").and_then(Nd::as_str).unwrap();
                let sched_path: String = resolve_ref(sched_ref).unwrap();
                assert!(ap.own.contains(&sched_path), "{enemy} SchedulerParam not privatized: {sched_path}");
                let sched_by: By = By::parse(&find_entry(&ap.entries, &sched_path).unwrap().data).unwrap();
                let asc_path: String = sched_by
                    .root
                    .get("BrainVerbs")
                    .and_then(Nd::as_arr)
                    .unwrap()
                    .iter()
                    .filter_map(|v| v.get("ActionSeqContainer").and_then(Nd::as_str).and_then(resolve_ref))
                    .find(|p| p.contains("LandBattle"))
                    .unwrap();
                assert!(ap.own.contains(&asc_path), "{enemy} ActionSeqContainer not privatized: {asc_path}");
                let asc_by: By = By::parse(&find_entry(&ap.entries, &asc_path).unwrap().data).unwrap();
                let avcs_paths: Vec<String> = asc_selector_paths(&asc_by);
                assert_eq!(avcs_paths.len(), 2, "{enemy} expected 2 selectors: {avcs_paths:?}");
                for avcs_path in &avcs_paths {
                    assert!(ap.own.contains(avcs_path), "{enemy} selector not privatized: {avcs_path}");
                    let avcs_by: By = By::parse(&find_entry(&ap.entries, avcs_path).unwrap().data).unwrap();
                    let orig_w: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "");
                    let feint_w: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "Feint");
                    assert!(!orig_w.is_empty(), "{enemy} {avcs_path} missing normal BasicAttack");
                    assert_eq!(orig_w.len(), feint_w.len(), "{enemy} {avcs_path} mismatched feint count");
                    for ((ow, _), (fw, _)) in orig_w.iter().zip(feint_w.iter()) {
                        assert!((ow - 0.7).abs() < 1e-5, "{enemy} {avcs_path} normal weight {ow}");
                        assert!((fw - 0.3).abs() < 1e-5, "{enemy} {avcs_path} feint weight {fw}");
                    }
                }
            }
        }
    }

    #[test]
    fn feat_two_move_feint_refuses_bad_variation_and_out_of_range_params() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_IronKnuckle_White")).unwrap()).unwrap();
        let long_var: String = "F".repeat(29);
        for bad in [
            vec![("chance", J::Int(101))],
            vec![("hold", J::Int(0))],
            vec![("at", J::Int(121))],
            vec![("mode", J::from("teleport"))],
            vec![("mode", J::from("slow")), ("hold", J::Int(11))],
            vec![("slow_rate", J::Num(0.05))],
            vec![("slow_rate", J::Num(0.95))],
            vec![("react_on", J::from("bogus"))],
            vec![("variation", J::from(long_var.as_str()))],
            vec![("variation", J::from("Bad\x7f"))],
            vec![("hold_long", J::Int(91))],
            vec![("hold", J::Int(24)), ("hold_long", J::Int(24))],
            vec![("react_frames", J::Int(0))],
            vec![("react_as", J::from("Bad Space"))],
        ] {
            let r: Recipe = make_feint_recipe("Enemy_IronKnuckle_White", "Enemy_IronKnuckle_White", bad);
            assert!(matches!(apply_recipe(&es, &r, &mut rf), Err(Fail::Refused(_))));
        }
    }

    #[test]
    fn feat_pass2_feint_short_long_holds_and_counter_reaction() {
        let Some(mut rf) = romfs() else { return };
        let basic_hash: u32 = murmur3_32(b"BasicAttack", 0);
        for (enemy, at, expected_invokes, expect_selectors) in [
            ("Enemy_IronKnuckle_White", 17i64, 2usize, true),
            ("Enemy_Moblin_Club", 20i64, 1usize, false),
        ] {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(enemy)).unwrap()).unwrap();
            let r: Recipe = make_feint_recipe(
                enemy,
                enemy,
                vec![
                    ("command", J::from("BasicAttack")),
                    ("variation", J::from("Feint")),
                    ("chance", J::Int(30)),
                    ("at", J::Int(at)),
                    ("hold", J::Int(18)),
                    ("hold_long", J::Int(44)),
                    ("mode", J::from("sway")),
                    ("react_as", J::from("GuardShock")),
                    ("react_frames", J::Int(45)),
                ],
            );
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let action_a: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            assert!(audit(&action_a).is_empty(), "{enemy} action audit: {:?}", audit(&action_a));
            assert!(action_a.cmd_root("BasicAttack:FeintShort").is_some());
            assert!(action_a.cmd_root("BasicAttack:FeintLong").is_some());
            assert!(action_a.cmd_root("BasicAttack:Feint").is_none());
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(18.0)));
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(44.0)));
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(9.0)));
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(22.0)));
            assert!(action_a.find_els(COUNTER).iter().any(|&i| action_a.prop_f32(i, "BaseFrameTime") == Some(45.0)));
            assert!(
                (0..action_a.els.len())
                    .all(|i| action_a.el_type(i) != SEQUENCE || action_a.prop_bool(i, "IsLoop") != Some(true)),
                "{enemy} sway must be a single non-looping boomerang"
            );
            assert_eq!(action_a.find_els(TRIGGER).len(), 2, "{enemy}");
            assert_eq!(action_a.find_els(DAMAGED).len(), 2, "{enemy}");
            assert_eq!(action_a.find_els(OR).len(), 2, "{enemy}");
            assert_eq!(action_a.find_els(PLAYING).len(), 4, "{enemy}");
            assert!(action_a.find_els(DRAW).is_empty(), "{enemy} must have zero inner RNG");
            let action_raw: Vec<u8> = action_a.write().unwrap();
            assert_eq!(Ainb::parse(&action_raw).unwrap().write().unwrap(), action_raw);

            let seq_path: &String = ap.own.iter().find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb")).unwrap();
            let seq_a: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
            assert!(audit(&seq_a).is_empty(), "{enemy} seq audit: {:?}", audit(&seq_a));
            let short_inv: usize = seq_a
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some("FeintShort"))
                .count();
            let long_inv: usize = seq_a
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some("FeintLong"))
                .count();
            assert_eq!(short_inv, expected_invokes, "{enemy}");
            assert_eq!(long_inv, expected_invokes, "{enemy}");
            assert_eq!(seq_a.find_els(DRAW).len(), expected_invokes * 2, "{enemy}");

            if expect_selectors {
                let avcs_entries: Vec<&Entry> = ap
                    .entries
                    .iter()
                    .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
                    .collect();
                assert_eq!(avcs_entries.len(), 2, "{enemy}");
                for avcs_e in avcs_entries {
                    let avcs_by: By = By::parse(&avcs_e.data).unwrap();
                    let ow: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "");
                    let sw: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "FeintShort");
                    let lw: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "FeintLong");
                    assert_eq!(ow.len(), sw.len());
                    assert_eq!(ow.len(), lw.len());
                    assert!((ow[0].0 - 0.7).abs() < 1e-5);
                    assert!((sw[0].0 - 0.15).abs() < 1e-5);
                    assert!((lw[0].0 - 0.15).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn feat_two_move_feint_builds_and_passes_flow_loads_and_inherits() {
        let Some(dir) = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            return;
        };
        let load: std::path::PathBuf = std::env::temp_dir().join("ootrr-t08-feint-build");
        let _ = std::fs::remove_dir_all(&load);
        std::fs::create_dir_all(&load).unwrap();
        let opts: crate::fight::standalone::BuildEnemiesOpts = crate::fight::standalone::BuildEnemiesOpts {
            enhanced: true,
            extra_behaviors: None,
            strict_behaviors: true,
            actors: vec!["Enemy_C_KnuckleWhite".to_string()],
            host: crate::modpack::Host::Eden,
            ..Default::default()
        };
        let built: crate::fight::standalone::BuiltEnemies =
            crate::fight::standalone::build_enemies(&dir, &load, "t08-feint", &opts).unwrap();
        assert!(built.manifest.actors.contains_key("Enemy_IronKnuckle_White"));
        assert!(built.manifest.actors.contains_key("Enemy_C_KnuckleWhite"));
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let romfs_out: std::path::PathBuf = built.root.join("romfs");
        let basic_hash: u32 = murmur3_32(b"BasicAttack", 0);
        for (actor, tag) in [
            ("Enemy_IronKnuckle_White", "_Ootrr"),
            ("Enemy_C_KnuckleWhite", "KnuckleWhite"),
        ] {
            let z: Vec<u8> = std::fs::read(romfs_out.join(pk::pack_of(actor))).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
            let ae: &Entry = es.iter().find(|e| e.name.contains(tag) && e.name.ends_with(".action.root.ainb")).unwrap();
            let aa: Ainb = Ainb::parse(&ae.data).unwrap();
            assert!(audit(&aa).is_empty(), "{actor} action audit: {:?}", audit(&aa));
            assert!(aa.cmd_root("BasicAttack:Feint").is_some(), "{actor} missing BasicAttack:Feint");
            assert!(aa.cmd_root("BasicAttack:MidFeint").is_some(), "{actor} missing BasicAttack:MidFeint");
            let se: &Entry = es.iter().find(|e| e.name.contains(tag) && e.name.contains("LandBattle") && e.name.ends_with(".actionseq.root.ainb")).unwrap();
            let sa: Ainb = Ainb::parse(&se.data).unwrap();
            assert!(audit(&sa).is_empty(), "{actor} seq audit: {:?}", audit(&sa));
            let feint_inv: usize = sa
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| sa.in_s32(i, "ActionVerb") == Some(112) && sa.in_str(i, "ActionVerbVariation") == Some("Feint"))
                .count();
            let mid_inv: usize = sa
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| sa.in_s32(i, "ActionVerb") == Some(112) && sa.in_str(i, "ActionVerbVariation") == Some("MidFeint"))
                .count();
            assert_eq!(feint_inv, 2, "{actor}");
            assert_eq!(mid_inv, 2, "{actor}");
            let avcs_entries: Vec<&Entry> = es
                .iter()
                .filter(|e| e.name.contains(tag) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
                .collect();
            assert_eq!(avcs_entries.len(), 2, "{actor} expected 2 privatized selectors");
            for avcs_e in avcs_entries {
                let avcs_by: By = By::parse(&avcs_e.data).unwrap();
                assert!(!find_selector_weights(&avcs_by, basic_hash, "Feint").is_empty(), "{actor} {} missing Feint", avcs_e.name);
                assert!(!find_selector_weights(&avcs_by, basic_hash, "MidFeint").is_empty(), "{actor} {} missing MidFeint", avcs_e.name);
            }
        }
        let flow_res: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> =
            crate::flow_extra::analyzed::worked(&mut rf, &romfs_out).unwrap();
        assert!(flow_res.is_none());
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_slow_mode_emits_only_positive_rates_and_hit_only_react_omits_swing() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_IronKnuckle_White")).unwrap()).unwrap();
        let r: Recipe = make_feint_recipe(
            "Enemy_IronKnuckle_White",
            "Enemy_IronKnuckle_White",
            vec![
                ("command", J::from("LargeAttack")),
                ("variation", J::from("Feint")),
                ("chance", J::Int(30)),
                ("at", J::Int(20)),
                ("hold", J::Int(36)),
                ("hold_long", J::Int(0)),
                ("mode", J::from("slow")),
                ("slow_rate", J::Num(0.2)),
                ("react_as", J::from("SmallDamageFront")),
                ("react_frames", J::Int(45)),
                ("react_on", J::from("hit")),
            ],
        );
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        assert!(audit(&aa).is_empty(), "action audit: {:?}", audit(&aa));
        assert!(aa.cmd_root("LargeAttack:Feint").is_some());
        let rates: Vec<f32> = aa
            .find_els(RATE)
            .into_iter()
            .filter_map(|i| {
                let x: crate::ainb::Input = aa.input(2, aa.find_in(i, 2, "ASRate")?)?;
                Some(f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
            })
            .collect();
        assert_eq!(rates.len(), 3);
        assert!(rates.iter().all(|&v| v > 0.0), "slow mode emitted non-positive rates: {rates:?}");
        assert!(rates.iter().any(|&v| (v - 0.6).abs() < 1e-5));
        assert!(rates.iter().any(|&v| (v - 0.2).abs() < 1e-5));
        assert_eq!(aa.find_els(TRIGGER).len(), 0);
        assert_eq!(aa.find_els(OR).len(), 0);
        assert_eq!(aa.find_els(DAMAGED).len(), 1);
    }

    fn read_behavior(enemy: &str) -> Recipe {
        let path: std::path::PathBuf =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/behaviors/{enemy}.json"));
        crate::fight::recipe::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn feat_stalchild_movesets_change_nothing_when_enhanced_is_off() {
        let off: crate::fight::recipe::Layers = crate::fight::recipe::Layers::enhanced(false);
        let unanimated: [&str; 4] = ["WalkBackwards", "Run", "Turn", "Strafe"];
        for (enemy, cards) in [("Enemy_Stalchild", 8usize), ("Enemy_Stalchild_Big", 7usize)] {
            assert!(crate::custom_enemies::IN_PLACE_RECIPES.iter().any(|(e, _)| *e == enemy), "{enemy} not registered");
            let shipped: Recipe = read_behavior(enemy);
            assert_eq!(shipped.enhanced.len(), cards, "{enemy}");
            for card in &shipped.enhanced {
                let steps: Option<&[crate::json::Json]> = card.get("values").and_then(|v| v.get("steps")).and_then(crate::json::Json::as_arr);
                if let Some(items) = steps {
                    for step in items {
                        let name: &str = step.as_str().unwrap().split(':').next().unwrap();
                        assert!(!unanimated.contains(&name), "{enemy} chain step {name} has no animated AS clip");
                    }
                }
            }
            assert!(off.resolve(&shipped).unwrap().changes.is_empty(), "{enemy}");
        }
        for enemy in ["Enemy_C_Stalchild", "Enemy_C_StalchildBig"] {
            let shipped: Recipe = read_behavior(enemy);
            assert_eq!(off.resolve(&shipped).unwrap().changes, shipped.changes, "{enemy}");
        }
    }

    #[test]
    fn feat_stalchild_movesets_apply_in_place_and_on_inheriting_clones() {
        let Some(mut rf) = romfs() else { return };
        let on: crate::fight::recipe::Layers = crate::fight::recipe::Layers::enhanced(true);
        for (enemy, cards) in [
            ("Enemy_Stalchild", 8usize),
            ("Enemy_Stalchild_Big", 7usize),
            ("Enemy_C_Stalchild", 8usize),
            ("Enemy_C_StalchildBig", 7usize),
        ] {
            let shipped: Recipe = read_behavior(enemy);
            let r: Recipe = on.resolve(&shipped).unwrap();
            assert_eq!(r.changes.len(), shipped.changes.len() + cards, "{enemy}");
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            for path in ap.own.iter().filter(|p| p.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&find_entry(&ap.entries, path).unwrap().data).unwrap();
                assert!(audit(&a).is_empty(), "{enemy} {path} audit: {:?}", audit(&a));
            }
            let bsa_entry: &Entry = ap
                .own
                .iter()
                .find(|p| p.starts_with("Component/BSAParam/"))
                .map(|p| find_entry(&ap.entries, p).unwrap())
                .unwrap();
            let bsa_by: crate::byml::Byml = crate::byml::Byml::parse(&bsa_entry.data).unwrap();
            let action_ain: &str = bsa_by.root.get("ActionSlotMainAin").and_then(crate::byml::Node::as_str).unwrap();
            let action_stem: &str = action_ain.rsplit('/').next().unwrap().strip_suffix(".ain").unwrap();
            let action_path: String = format!("AI/{action_stem}.ainb");
            let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, &action_path).unwrap().data).unwrap();
            assert!(aa.cmd_root("BasicAttack:Left").is_some(), "{enemy} missing BasicAttack:Left");
            assert!(aa.cmd_root("BasicAttack:Right").is_some(), "{enemy} missing BasicAttack:Right");
            assert!(aa.cmd_root("BackWalk").is_some(), "{enemy} missing BackWalk");
            assert!(!aa.find_els("QueryMathSubVector3f").is_empty(), "{enemy} BackWalk missing away vector");
            assert!(!aa.find_els("OneshotGameBalanceReleaseMeleeBattlePermission").is_empty(), "{enemy} BackWalk missing melee permission release");
            assert!(aa.cmd_root("BasicAttack:FeintLong").is_none(), "{enemy} FeintLong must be removed");
            assert!(aa.cmd_root("BasicAttack:Rush").is_none(), "{enemy} Rush must be removed");
            let is_big: bool = enemy.contains("Big");
            let seq_path: &String = ap
                .own
                .iter()
                .find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb") && (!is_big || !p.contains("_Enemy_Stalchild_LandBattle")))
                .unwrap();
            let sa: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
            for variation in ["", "Feint", "Double", "Triple", "Quad"] {
                let cmd: String = if variation.is_empty() { "BasicAttack".to_string() } else { format!("BasicAttack:{variation}") };
                assert!(aa.cmd_root(&cmd).is_some(), "{enemy} missing ActionRoot command {cmd}");
                let invokes: Vec<usize> = sa
                    .find_els(INVOKE)
                    .into_iter()
                    .filter(|&i| sa.in_s32(i, "ActionVerb") == Some(112) && sa.in_str(i, "ActionVerbVariation") == Some(variation))
                    .collect();
                assert_eq!(invokes.len(), 2, "{enemy} LandBattle invokes of {cmd}");
                for i in invokes {
                    assert!(sa.parent_of(i).is_ok(), "{enemy} {cmd} invoke {i} is unreachable");
                    assert_eq!(sa.queries_listed(i), sa.queries_read(i), "{enemy} {cmd} invoke {i} query list");
                }
            }
            assert_eq!(sa.find_els(DRAW).len(), 8, "{enemy}");
            let asc_path: &String = ap
                .own
                .iter()
                .find(|p| p.contains("LandBattle") && p.ends_with(".game__bsa__ActionSeqContainer.bgyml"))
                .unwrap();
            let asc_by: crate::byml::Byml = crate::byml::Byml::parse(&find_entry(&ap.entries, asc_path).unwrap().data).unwrap();
            let seqs: &[crate::byml::Node] = asc_by.root.get("ActionSeqs").and_then(crate::byml::Node::as_arr).unwrap();
            let range_keep: &crate::byml::Node = seqs
                .iter()
                .find(|s| s.get("$type").and_then(crate::byml::Node::as_str) == Some("game__bsa__ActionSeq_RangeKeepMove"))
                .unwrap();
            assert_eq!(range_keep.get("AttackPermissionLimit"), Some(&crate::byml::Node::I32(1)), "{enemy}");
        }
    }

    #[test]
    fn feat_freezard_shipped_recipe_wires_three_variations() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Freezard")).unwrap()).unwrap();
        assert!(can_feint_pack(&es));
        let parsed: Recipe = crate::custom_enemies::shipped_in_place()
            .unwrap()
            .into_iter()
            .find(|r| r.enemy == "Enemy_Freezard")
            .unwrap();
        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        for e in ap.entries.iter().filter(|e| ap.own.contains(&e.name) && e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{} audit: {:?}", e.name, audit(&a));
        }
        assert!(ap.own.iter().any(|p| p.contains("Enemy_Freezard") && p.contains("_AtkAll_")));
        assert_eq!(ap.extra_packs.len(), 1);

        let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        let seq_path: &String = ap
            .own
            .iter()
            .find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb"))
            .unwrap();
        let sa: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
        for (command, variation, verb_num, cls, p) in [
            ("BasicAttack", "SpinBreath", 112i32, SET_VERB, 0.33f32),
            ("BasicAttack", "DoubleBreath", 112i32, SET_VERB, 0.50f32),
            ("PreLaunch", "FrostBolt", 179i32, INVOKE, 0.40f32),
        ] {
            assert!(aa.cmd_root(command).is_some(), "missing vanilla {command}");
            assert!(aa.cmd_root(&format!("{command}:{variation}")).is_some(), "missing {command}:{variation}");
            let hits: Vec<usize> = matching_invokes(&sa, verb_num, variation);
            assert_eq!(hits.len(), 1, "{command}:{variation}");
            assert!(sa.find_els(cls).contains(&hits[0]), "{command}:{variation} node class");
            let (gate, _): (usize, usize) = sa.parent_of(hits[0]).unwrap();
            let draw_parent: usize = if sa.find_in(gate, 1, "Input").is_none() {
                sa.parent_of(gate).unwrap().0
            } else {
                gate
            };
            let roll: crate::ainb::Input = sa.input(1, sa.find_in(draw_parent, 1, "Input").unwrap()).unwrap();
            let draw: usize = usize::try_from(roll.src).unwrap();
            assert!(sa.find_els(DRAW).contains(&draw), "{command}:{variation} gate is not a random draw");
            let odds: crate::ainb::Input = sa.input(2, sa.find_in(draw, 2, "TrueProbability").unwrap()).unwrap();
            let got: f32 = f32::from_le_bytes([odds.val[0], odds.val[1], odds.val[2], odds.val[3]]);
            assert!((got - p).abs() < 1e-5, "{command}:{variation} chance {got}");
        }
        assert_eq!(matching_invokes(&sa, 112, "").len(), 1);
        assert_eq!(matching_invokes(&sa, 179, "").len(), 1);
        assert!(aa.cmd_root("PreLaunch:SpinBreathTell").is_some());
        assert_eq!(matching_invokes(&sa, 179, "SpinBreathTell").len(), 1);
        assert!(aa.cmd_root("Wait:SpinBreathCool").is_some());
        assert_eq!(matching_invokes(&sa, 40, "SpinBreathCool").len(), 1);
        assert_eq!(sa.find_els(DRAW).len(), 3);
        assert!(aa.find_els("ExecutePhysicsCctSetAngularVelocityMps").len() >= 4);
        let spin_mod_path: &String = ap.own.iter().find(|p| p.contains("SpinBreath") && p.ends_with(".module.ainb")).unwrap();
        let orig_mod_bytes: &[u8] = &find_entry(&es, "AI/Freezard.action.BasicAttack.module.ainb").unwrap().data;
        let kept_mod_bytes: &[u8] = &find_entry(&ap.entries, "AI/Freezard.action.BasicAttack.module.ainb").unwrap().data;
        assert_eq!(orig_mod_bytes, kept_mod_bytes);
        let sm: Ainb = Ainb::parse(&find_entry(&ap.entries, spin_mod_path).unwrap().data).unwrap();
        assert!(audit(&sm).is_empty(), "spin module audit: {:?}", audit(&sm));
        assert!(files(&aa).contains(&file(spin_mod_path)));
        assert!(sm.find_els("ExecuteGenericCounter").iter().any(|&i| sm.prop_f32(i, "BaseFrameTime") == Some(75.0)));
        assert!(sm.find_els("ExecutePauseCounter").iter().any(|&i| sm.prop_f32(i, "BaseFrameTime") == Some(15.0)));
        let read_f32 = |el: usize, name: &str| -> Option<f32> {
            let x: crate::ainb::Input = sm.input(2, sm.find_in(el, 2, name)?)?;
            Some(f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
        };
        assert!(sm.find_els("QueryMathLerpF32").iter().any(|&i| read_f32(i, "ToF32") == Some(7.0)));
        assert!(sm.find_els("QueryMathMulF32AndVector3f").iter().any(|&i| read_f32(i, "F32") == Some(7.0)));
        assert!(sm.find_els("QueryMathDivF32").iter().any(|&i| read_f32(i, "InputB") == Some(7.0)));
    }

    fn apply_shipped(rf: &mut Romfs, enemy: &str) -> (Vec<Entry>, Applied) {
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(enemy)).unwrap()).unwrap();
        let shipped: Vec<Recipe> = crate::custom_enemies::shipped_in_place().unwrap();
        let recipe: &Recipe = shipped.iter().find(|r| r.enemy == enemy).unwrap();
        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(recipe).unwrap();
        let ap: Applied = apply_recipe(&es, &r, rf).unwrap();
        for e in ap.entries.iter().filter(|e| ap.own.contains(&e.name) && e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{enemy} {}: {:?}", e.name, audit(&a));
            assert_eq!(a.write().unwrap(), e.data, "{enemy} {}", e.name);
        }
        (es, ap)
    }

    fn own_graph(ap: &Applied, path: &str) -> Ainb {
        assert!(ap.own.iter().any(|p| p == path), "{path} not in {:?}", ap.own);
        Ainb::parse(&find_entry(&ap.entries, path).unwrap().data).unwrap()
    }

    fn assert_action_slot(ap: &Applied, enemy: &str) {
        let actor_by: By = By::parse(&find_entry(&ap.entries, &pk::actor_file(enemy)).unwrap().data).unwrap();
        let bsa_ref: &str = actor_by.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).unwrap();
        let bsa_path: String = resolve_ref(bsa_ref).unwrap();
        assert!(ap.own.contains(&bsa_path), "{enemy} {bsa_path}");
        let bsa_by: By = By::parse(&find_entry(&ap.entries, &bsa_path).unwrap().data).unwrap();
        assert_eq!(
            bsa_by.root.get("ActionSlotMainAin").and_then(Nd::as_str),
            Some(format!("Work/AI/Root/Enemy/{enemy}_Ootrr.action.root.ain").as_str())
        );
    }

    #[test]
    fn feat_dekubaba_moveset_privatizes_its_global_action_root_and_gates_every_shared_plug() {
        let Some(mut rf) = romfs() else { return };
        let (es, ap): (Vec<Entry>, Applied) = apply_shipped(&mut rf, "Enemy_Dekubaba");
        assert!(!es.iter().any(|e| e.name.ends_with(".action.root.ainb")));
        assert_action_slot(&ap, "Enemy_Dekubaba");
        let global: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let vanilla: Ainb = Ainb::parse(&find_entry(&global, "AI/Enemy_Dekubaba.action.root.ainb").unwrap().data).unwrap();
        let aa: Ainb = own_graph(&ap, "AI/Enemy_Dekubaba_Ootrr.action.root.ainb");
        for cmd in ["BasicAttack", "Dive", "GetUp"] {
            assert!(vanilla.cmd_root(cmd).is_some(), "{cmd}");
            assert_eq!(aa.cmd_root(cmd), vanilla.cmd_root(cmd), "{cmd}");
        }
        let variations: [&str; 5] = ["Spit", "FeintShort", "FeintLong", "Double", "Ambush"];
        for var in variations {
            assert!(vanilla.cmd_root(&format!("BasicAttack:{var}")).is_none(), "{var}");
            assert!(aa.cmd_root(&format!("BasicAttack:{var}")).is_some(), "{var}");
        }

        let old: Ainb = Ainb::parse(&find_entry(&es, "AI/Enemy_Dekubaba_LandBattle.actionseq.root.ainb").unwrap().data).unwrap();
        let sa: Ainb = own_graph(&ap, "AI/Enemy_Dekubaba_Ootrr_LandBattle.actionseq.root.ainb");
        let bites: Vec<usize> = matching_invokes(&old, 112, "");
        assert_eq!(bites.len(), 3);
        assert!(bites.iter().all(|&i| old.el_name(i) == SET_VERB));
        assert_eq!(bites.iter().filter(|&&i| old.parents_of(i).len() == 2).count(), 1);
        assert_eq!(matching_invokes(&sa, 112, ""), bites);
        for var in variations {
            let picks: Vec<usize> = matching_invokes(&sa, 112, var);
            assert_eq!(picks.len(), bites.len(), "{var}");
            assert!(picks.iter().all(|&i| sa.el_name(i) == SET_VERB), "{var}");
        }
        assert_eq!(sa.find_els(DRAW).len(), bites.len() * 5);
        for &bite in &bites {
            let mut tops: BS<usize> = BS::new();
            for (parent, plug) in old.parents_of(bite) {
                let top: usize = sa.params[parent].plugs[plug].a as usize;
                assert_ne!(top, bite);
                assert_eq!(sa.el_type(top), hook::SWITCH);
                tops.insert(top);
            }
            assert_eq!(tops.len(), 1, "Enter and Update must share one gate");
        }
    }

    #[test]
    fn feat_dekubaba_withered_moveset_adds_hidden_ambush() {
        let Some(mut rf) = romfs() else { return };
        let enemy: &str = "Enemy_Dekubaba_Withered";
        let (es, ap): (Vec<Entry>, Applied) = apply_shipped(&mut rf, enemy);
        assert_action_slot(&ap, enemy);
        let aa: Ainb = own_graph(&ap, "AI/Enemy_Dekubaba_Withered_Ootrr.action.root.ainb");
        let old: Ainb = Ainb::parse(&find_entry(&es, "AI/Enemy_Dekubaba_Withered.action.root.ainb").unwrap().data).unwrap();
        assert!(aa.cmd_root("GetUp").is_some());
        assert_ne!(aa.cmd_root("GetUp"), old.cmd_root("GetUp"), "GetUp replaced by jump-up-and-bite chain");
        assert!(aa.cmd_root("BasicAttack").is_some());
        let sense_path: &String = ap.own.iter().find(|p| p.contains("PerceptionReceiverParam")).unwrap();
        let sense: By = By::parse(&find_entry(&ap.entries, sense_path).unwrap().data).unwrap();
        assert_eq!(sense.root.get("UseSight"), Some(&Nd::Bool(false)));
        assert_eq!(sense.root.get("UseIntuition"), Some(&Nd::Bool(true)));
        let int: &Nd = sense.root.get("IntuitionParam").unwrap();
        assert_eq!(int.get("Range"), Some(&Nd::F32(1.4)));
        assert_eq!(int.get("TrackRange"), Some(&Nd::F32(2.6)));
    }

    #[test]
    fn feat_dekubaba_movesets_ship_in_the_standalone_enemy_build() {
        let Some(dir) = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            return;
        };
        for enhanced in [true, false] {
            let load: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-dekubaba-build-{enhanced}"));
            let _ = std::fs::remove_dir_all(&load);
            std::fs::create_dir_all(&load).unwrap();
            let opts: crate::fight::standalone::BuildEnemiesOpts = crate::fight::standalone::BuildEnemiesOpts {
                enhanced,
                extra_behaviors: None,
                strict_behaviors: true,
                actors: Vec::new(),
                host: crate::modpack::Host::Eden,
                only: Vec::new(),
                rstb_pad_kb: 0,
            };
            let built: crate::fight::standalone::BuiltEnemies =
                crate::fight::standalone::build_enemies(&dir, &load, "dekubaba", &opts).unwrap();
            let mut rf: Romfs = Romfs::open(&dir).unwrap();
            for enemy in ["Enemy_Dekubaba", "Enemy_Dekubaba_Withered"] {
                assert!(built.manifest.actors.contains_key(enemy), "{enemy}");
                let z: Vec<u8> = std::fs::read(built.root.join("romfs").join(pk::pack_of(enemy))).unwrap();
                let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
                let path: String = format!("AI/{enemy}_Ootrr.action.root.ainb");
                let has_own_action: bool = es.iter().any(|e| e.name == path);
                assert_eq!(has_own_action, enhanced, "{enemy}");
            }
            let _ = std::fs::remove_dir_all(&load);
        }
    }

    #[test]
    fn feat_shell_blade_enhanced_moves_dispatch_through_set_action_verb_and_default_off_has_none() {
        let Some(mut rf) = romfs() else { return };
        let vars: [&str; 3] = ["Double", "BaitExpose", "DiveLunge"];
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_ShellBlade")).unwrap()).unwrap();
        assert!(can_feint_pack(&es));
        let raw: &str = include_str!("../../../../../../data/behaviors/Enemy_ShellBlade.json");
        let parsed: Recipe = crate::fight::recipe::parse(raw).unwrap();
        for enhanced in [true, false] {
            let r: Recipe = crate::fight::recipe::Layers::enhanced(enhanced).resolve(&parsed).unwrap();
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
                if es.iter().any(|o| o.name == e.name && o.data == e.data) {
                    continue;
                }
                assert!(enhanced, "default-off changed {}", e.name);
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&a).is_empty(), "enhanced {enhanced} {}: {:?}", e.name, audit(&a));
                assert_eq!(a.write().unwrap(), e.data, "enhanced {enhanced} {}", e.name);
            }
            let action_e: &Entry = ap
                .entries
                .iter()
                .find(|e| e.name.ends_with(".action.root.ainb") && (!enhanced || ap.own.contains(&e.name)))
                .unwrap();
            let action_a: Ainb = Ainb::parse(&action_e.data).unwrap();
            let seq_e: &Entry = ap
                .entries
                .iter()
                .find(|e| e.name.contains("LandBattle") && e.name.ends_with(".actionseq.root.ainb") && (!enhanced || ap.own.contains(&e.name)))
                .unwrap();
            let seq_a: Ainb = Ainb::parse(&seq_e.data).unwrap();
            assert!(action_a.cmd_root("BasicAttack").is_some());
            assert_eq!(matching_invokes(&seq_a, 112, "").len(), 1, "enhanced {enhanced}");
            for var in vars {
                let full: String = format!("BasicAttack:{var}");
                assert_eq!(action_a.cmd_root(&full).is_some(), enhanced, "enhanced {enhanced} {full}");
                let nodes: Vec<usize> = seq_a
                    .find_els(SET_VERB)
                    .into_iter()
                    .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some(var))
                    .collect();
                assert_eq!(nodes.len(), usize::from(enhanced), "enhanced {enhanced} {full}");
                for i in nodes {
                    let flags: u32 = seq_a.input(3, seq_a.find_in(i, 3, "ActionVerbVariation").unwrap()).unwrap().flags;
                    assert_eq!(flags, crate::ainb::build::CONST, "{full} must not carry the use-default flag");
                    assert!(seq_a.parent_of(i).is_ok(), "{full} is not reachable");
                }
            }
            for var in ["FeintShort", "FeintLong"] {
                assert!(action_a.cmd_root(&format!("BasicAttack:{var}")).is_none(), "enhanced {enhanced} {var}");
                assert!(!seq_a.find_els(SET_VERB).into_iter().any(|i| seq_a.in_str(i, "ActionVerbVariation") == Some(var)), "enhanced {enhanced} {var}");
            }
            if !enhanced {
                assert_eq!(action_e.data, find_entry(&es, "AI/Enemy_ShellBlade.action.root.ainb").unwrap().data);
                assert_eq!(seq_e.data, find_entry(&es, "AI/Enemy_ShellBlade_LandBattle.actionseq.root.ainb").unwrap().data);
            }
        }
    }

    const LIKE_LIKE: &str = include_str!("../../../../../../data/behaviors/Enemy_LikeLike.json");
    const LIKE_LIKE_STORAGE: &str = include_str!("../../../../../../data/behaviors/Enemy_C_LikeLikeStorage.json");

    #[test]
    fn feat_like_like_enhanced_moves_apply_to_the_vanilla_pack() {
        let parsed: Recipe = crate::fight::recipe::parse(LIKE_LIKE).unwrap();
        crate::fight::recipe::check(&parsed).unwrap();
        let off: Recipe = crate::fight::recipe::Layers::enhanced(false).resolve(&parsed).unwrap();
        assert_eq!(off.changes.len(), 7);
        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
        crate::fight::recipe::check(&r).unwrap();
        assert_eq!(r.changes.len(), 11);
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_LikeLike")).unwrap()).unwrap();
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        for p in ap.own.iter().filter(|p| p.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&find_entry(&ap.entries, p).unwrap().data).unwrap();
            assert!(audit(&a).is_empty(), "{p} audit: {:?}", audit(&a));
        }
        let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        for cmd in ["BasicAttack", "BasicAttack:Retract", "BasicAttack:Creep", "BasicAttack:Double", "PreparatoryOperation01:Retreat"] {
            assert!(aa.cmd_root(cmd).is_some(), "missing ActionRoot command {cmd}");
        }
        for cmd in ["BasicAttack:FeintShort", "BasicAttack:FeintLong"] {
            assert!(aa.cmd_root(cmd).is_none(), "old ActionRoot command {cmd}");
        }
        let kids = |a: &Ainb, i: usize| -> Vec<usize> { a.params[i].group(2).iter().map(|p| p.a as usize).collect() };
        let frames = |a: &Ainb, i: usize| -> Option<f32> { a.prop_f32(i, "BaseFrameTime") };
        let number = |a: &Ainb, i: usize, name: &str| -> Option<f32> {
            let x: crate::ainb::Input = a.input(2, a.find_in(i, 2, name)?)?;
            Some(f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
        };
        let retract: Vec<usize> = kids(&aa, aa.cmd_root("BasicAttack:Retract").unwrap());
        assert_eq!(retract.len(), 4);
        let opening: Vec<usize> = kids(&aa, retract[0]);
        assert_eq!(frames(&aa, opening[0]), Some(66.0));
        let tuning: By = By::parse(&find_entry(&es, "GameParameter/LikeLikeParam/Enemy_LikeLike.game__enemy__LikeLikeParam.bgyml").unwrap().data).unwrap();
        assert_eq!(tuning.root.get("PreAttackIntervalTime"), Some(&Nd::F32(30.0)));
        assert_eq!(kids(&aa, opening[1]), [aa.cmd_root("BasicAttack").unwrap()]);
        let closing: Vec<usize> = kids(&aa, retract[1]);
        assert_eq!(frames(&aa, closing[0]), Some(80.0));
        assert_eq!(aa.prop_str(closing[1], "ASCommand"), Some("EatMode_End"));
        let strike: Vec<usize> = kids(&aa, retract[2]);
        assert_eq!(strike[0], aa.cmd_root("BasicAttack").unwrap());
        let boost: Vec<usize> = kids(&aa, kids(&aa, strike[1])[0]);
        assert_eq!(frames(&aa, boost[0]), Some(68.0));
        assert_eq!(number(&aa, boost[1], "ASRate"), Some(2.2));
        let creep: Vec<usize> = kids(&aa, aa.cmd_root("BasicAttack:Creep").unwrap());
        assert_eq!(creep.len(), 2);
        let sneaking: Vec<usize> = kids(&aa, creep[0]);
        assert_eq!(sneaking.len(), 5);
        assert_eq!(frames(&aa, kids(&aa, sneaking[0])[1]), Some(170.0));
        assert_eq!(number(&aa, sneaking[1], "SpeedMps"), Some(1.6));
        assert_eq!(aa.prop_str(sneaking[2], "ASCommand"), Some("Walk"));
        assert_eq!(number(&aa, sneaking[3], "ASRate"), Some(0.9));
        assert_eq!(aa.el_name(sneaking[4]), "ExecutePhysicsSetForwardDir");
        let limits: Vec<Option<f32>> = aa.find_els("QueryMathLessOrEqualF32").into_iter().map(|i| number(&aa, i, "F32Base")).collect();
        assert_eq!(limits, [Some(1.85), Some(1.85 + 0.5)]);
        let choice: Vec<usize> = kids(&aa, creep[1]);
        assert_eq!(choice[1], aa.cmd_root("BasicAttack").unwrap());
        let snap: Vec<usize> = kids(&aa, choice[0]);
        assert_ne!(snap[0], choice[1]);
        assert_eq!(aa.el_name(snap[0]), aa.el_name(choice[1]));
        assert_eq!((aa.role(snap[0]), aa.role(choice[1])), (2, 6));
        assert_eq!(aa.prop_f32(snap[0], "PreAttackTime"), Some(10.0));
        assert_eq!(aa.prop_f32(choice[1], "PreAttackTime"), Some(60.0));
        let rushed: Vec<usize> = kids(&aa, kids(&aa, snap[1])[0]);
        assert_eq!(frames(&aa, rushed[0]), Some(30.0));
        assert_eq!(number(&aa, rushed[1], "ASRate"), Some(3.0));
        assert_eq!(rushed[2], sneaking[4]);
        let asb: Vec<u8> = rf.read_zs("AS/Enemy_LikeLike.root.asb.zs").unwrap();
        for clip in ["EatMode_Start", "EatMode_End", "Walk", "Wait"] {
            assert!(crate::fight::cards::has_clip(&asb, clip), "missing AS command {clip}");
        }
        let variations = |a: &Ainb, name: &str| -> usize {
            a.find_els(INVOKE)
                .into_iter()
                .filter(|&i| a.in_s32(i, "ActionVerb") == Some(112) && a.in_str(i, "ActionVerbVariation") == Some(name))
                .count()
        };
        let vanilla: Ainb = Ainb::parse(&find_entry(&es, "AI/Enemy_LikeLike_LandBattle.actionseq.root.ainb").unwrap().data).unwrap();
        let invokes: usize = variations(&vanilla, "");
        assert!(invokes > 0);
        let seq_path: &String = ap
            .own
            .iter()
            .find(|p| p.contains("LandBattle") && !p.contains("Escape") && p.ends_with(".actionseq.root.ainb"))
            .unwrap();
        let sa: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
        for name in ["", "Retract", "Creep", "Double"] {
            assert_eq!(variations(&sa, name), invokes, "LandBattle invokes for {name:?}");
        }
        let motion: Vec<usize> = kids(&aa, aa.cmd_root("PreparatoryOperation01:Retreat").unwrap());
        assert_eq!(motion.len(), 2);
        let moving: Vec<usize> = kids(&aa, motion[0]);
        assert_eq!(moving.len(), 5);
        assert_eq!(number(&aa, moving[1], "SpeedMps"), Some(-1.6));
        assert_eq!(aa.prop_str(moving[2], "ASCommand"), Some("Walk"));
        assert_eq!(number(&aa, moving[3], "ASRate"), Some(2.5));
        let until: Vec<usize> = kids(&aa, moving[0]);
        assert_eq!(frames(&aa, until[1]), Some(108.0));
        assert_eq!(aa.find_els("QueryPerimeterDetectorCliffCheck").len(), 2);
        assert_eq!(aa.find_els("QueryPerimeterDetectorWallInfo").len(), 2);
        let retreats: Vec<usize> = sa.find_els(INVOKE).into_iter().filter(|&i| sa.in_s32(i, "ActionVerb") == Some(109)).collect();
        assert_eq!(retreats.len(), 1);
        assert_eq!(sa.in_str(retreats[0], "ActionVerbVariation"), Some("Retreat"));
        assert_eq!(sa.find_els(DAMAGED).len(), 1);
        let key: &str = "Enemy_LikeLike_IsRetreatOnHit";
        let sets: usize = sa.find_els("ExecuteBlackboardSetBool").into_iter().filter(|&i| sa.prop_str(i, "BlackboardKey") == Some(key)).count();
        assert_eq!(sets, 2);
        let rows: usize = ap
            .entries
            .iter()
            .filter(|e| e.name.starts_with("Component/Blackboard/BlackboardParamTable/"))
            .filter_map(|e| By::parse(&e.data).ok())
            .filter_map(|y| y.root.get("BlackboardParamBoolArray").and_then(Nd::as_arr).map(|xs| xs.iter().filter(|x| x.get("BBKey").and_then(Nd::as_str) == Some(key)).count()))
            .sum();
        assert_eq!(rows, 1);
    }

    #[test]
    fn feat_like_like_storage_does_not_inherit_the_enhanced_moves() {
        let layers: crate::fight::recipe::Layers = crate::fight::recipe::Layers::enhanced(true);
        assert_eq!(layers.bases.get("Enemy_LikeLike").unwrap().enhanced.len(), 4);
        let storage: Recipe = crate::fight::recipe::parse(LIKE_LIKE_STORAGE).unwrap();
        assert!(!storage.inherit_base_layers);
        let resolved: Recipe = layers.resolve(&storage).unwrap();
        crate::fight::recipe::check(&resolved).unwrap();
        assert_eq!(resolved.changes, storage.changes);
        let mut inheriting: Recipe = storage.clone();
        inheriting.inherit_base_layers = true;
        assert_eq!(layers.resolve(&inheriting).unwrap().changes.len(), storage.changes.len() + 4);
    }

    #[test]
    fn bug_verb_118_maps_to_dodge_attack_and_armor_rage_uses_has_armor_only_on_rage_row() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_IronKnuckle_White")).unwrap()).unwrap();
        let raw: String = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors/Enemy_IronKnuckle_White.json"),
        )
        .unwrap();
        let parsed: Recipe = crate::fight::recipe::parse(&raw).unwrap();
        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        assert!(audit(&aa).is_empty(), "action audit: {:?}", audit(&aa));
        for cmd in [
            "BasicAttack:Feint",
            "BasicAttack:MidFeint",
            "LargeAttack:Feint",
            "LargeAttack:Double",
            "LargeAttack:Buried",
            "DodgeAttack:Cleave",
        ] {
            assert!(aa.cmd_root(cmd).is_some(), "missing ActionRoot command {cmd}");
        }
        assert!(aa.cmd_root("BasicAttack:Rage").is_none(), "Rage gates BasicAttack directly");
        assert!(aa.find_els("SelectorGenericForceResultOneToOne").len() >= 2, "cut steps must wrap root in SelectorGenericForceResultOneToOne");
        assert!(aa.find_els("QueryBlackboardGetBoolNoError").iter().any(|&q| aa.prop_str(q, "BlackboardKey") == Some("HasArmor")));
        let rates: Vec<f32> = aa
            .find_els(RATE)
            .into_iter()
            .filter_map(|i| {
                let x: crate::ainb::Input = aa.input(2, aa.find_in(i, 2, "ASRate")?)?;
                Some(f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]))
            })
            .collect();
        assert!(rates.iter().any(|&v| (v - 0.3).abs() < 1e-5), "tug up rate 0.3 missing");
        assert!(rates.iter().any(|&v| (v + 0.9).abs() < 1e-5), "tug drop rate -0.9 missing");
        let param_path: &String = ap.own.iter().find(|p| p.contains("IronKnuckleParam")).unwrap();
        let param_by: By = By::parse(&find_entry(&ap.entries, param_path).unwrap().data).unwrap();
        assert_eq!(param_by.root.get("BackAttackAngle"), Some(&Nd::F32(90.0)));

        let seq_path: &String = ap
            .own
            .iter()
            .find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb"))
            .unwrap();
        let sa: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
        assert!(audit(&sa).is_empty(), "seq audit: {:?}", audit(&sa));
        let mut cleave_118: usize = 0;
        for i in sa.find_els(INVOKE) {
            let v: Option<i32> = sa.in_s32(i, "ActionVerb");
            let var: &str = sa.in_str(i, "ActionVerbVariation").unwrap_or("");
            if v == Some(118) {
                let full: String = if var.is_empty() {
                    "DodgeAttack".to_string()
                } else {
                    format!("DodgeAttack:{var}")
                };
                assert!(aa.cmd_root(&full).is_some(), "118 invoke names missing command {full}");
                if var == "Cleave" {
                    cleave_118 += 1;
                }
            }
        }
        assert_eq!(cleave_118, 1);

        let basic_hash: u32 = murmur3_32(b"BasicAttack", 0);
        let avcs_entries: Vec<&Entry> = ap
            .entries
            .iter()
            .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
            .collect();
        assert_eq!(avcs_entries.len(), 2);
        for avcs_e in avcs_entries {
            let avcs_by: By = By::parse(&avcs_e.data).unwrap();
            assert!(find_selector_weights(&avcs_by, basic_hash, "Rage").is_empty());
            let mid_w: Vec<(f32, f32)> = find_selector_weights(&avcs_by, basic_hash, "MidFeint");
            assert_eq!(mid_w.len(), 2, "expected base + close-range MidFeint rows in {}", avcs_e.name);
            assert!(mid_w.iter().any(|&(rw, aw)| (rw - 0.4).abs() < 1e-5 && (aw - 0.4).abs() < 1e-5));
        }
    }

    #[test]
    fn feat_dinolfos_moveset_adds_five_variations_and_fire_only_when_enhanced() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Dinolfos")).unwrap()).unwrap();
        let raw: String = std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors/Enemy_Dinolfos.json"),
        )
        .unwrap();
        let parsed: Recipe = crate::fight::recipe::parse(&raw).unwrap();

        let normal: Recipe = crate::fight::recipe::Layers::enhanced(false).resolve(&parsed).unwrap();
        assert!(normal.changes.is_empty());
        let off: Applied = apply_recipe(&es, &normal, &mut rf).unwrap();
        assert!(off.own.is_empty(), "normal mode added {:?}", off.own);
        assert!(off.elink_adds.is_empty(), "normal mode added {:?}", off.elink_adds);
        assert_eq!(off.entries.len(), es.len());
        for e in &es {
            assert_eq!(find_entry(&off.entries, &e.name).unwrap().data, e.data, "normal mode changed {}", e.name);
        }

        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
        assert_eq!(r.changes.len(), 6);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert_eq!(ap.elink_adds.len(), 6);
        assert!(ap.elink_adds.iter().all(|x| x.user == "Enemy_Dinolfos" && x.bone == "Weapon_R"));
        let mut audited: usize = 0;
        for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
            if es.iter().any(|o| o.name == e.name && o.data == e.data) {
                continue;
            }
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{} audit: {:?}", e.name, audit(&a));
            audited += 1;
        }
        assert!(audited >= 2, "expected private action and sequence graphs, got {audited}");

        let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
        let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        let moves: [(&str, i32, &str, f32); 5] = [
            ("BasicAttack", 112, "FeintShort", 0.30 * 0.5),
            ("BasicAttack", 112, "FeintLong", 0.30 * 0.5),
            ("BasicAttack", 112, "FlankDouble", 0.70 * 0.40),
            ("RushAttack", 116, "FireBreath", 0.45),
            ("RushAttack", 116, "CrossRush", 0.55 * 0.40),
        ];
        for variation in ["FeintShort", "FeintLong"] {
            let root: usize = aa.cmd_root(&format!("BasicAttack:{variation}")).unwrap();
            let update: usize = aa.params[root].group(2)[1].a as usize;
            assert_eq!(aa.el_type(update), PARALLEL, "{variation} must have no counter reaction switch");
        }
        let shooter: String = refd_opt(&ap.entries, &pk::actor_file("Enemy_Dinolfos"), "Components/ShooterRef").unwrap();
        assert!(ap.own.contains(&shooter), "{shooter} is not a private file");
        assert_eq!(ap.extra_packs.len(), 1);
        let projectile: &str = "PoeHyrule_Bullet_FireBall_Enemy_Dinolfos_Ootrr";
        assert_eq!(ap.extra_packs[0].actor, projectile);
        assert_eq!(ap.extra_packs[0].donor.as_deref(), Some("PoeHyrule_Bullet_FireBall"));
        let shooter_by: By = By::parse(&find_entry(&ap.entries, &shooter).unwrap().data).unwrap();
        let shot: &Nd = shooter_by.root.get("ShootableActorSettings").and_then(Nd::as_arr).unwrap().first().unwrap();
        assert_eq!(shot.get("Actor").and_then(Nd::as_str), Some(pk::work(&pk::actor_file(projectile)).as_str()));
        let seq_path: &String = ap.own.iter().find(|p| p.contains("LandBattle") && p.ends_with(".actionseq.root.ainb")).unwrap();
        let sa: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
        let invokes = |verb: i32, variation: &str| -> usize {
            sa.find_els(INVOKE)
                .into_iter()
                .filter(|&i| sa.in_s32(i, "ActionVerb") == Some(verb) && sa.in_str(i, "ActionVerbVariation") == Some(variation))
                .count()
        };
        assert_eq!(invokes(112, ""), 0);
        assert_eq!(invokes(116, ""), 1);
        let selectors: Vec<(&Entry, By)> = ap
            .entries
            .iter()
            .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
            .map(|e| (e, By::parse(&e.data).unwrap()))
            .collect();
        assert_eq!(selectors.len(), 3);
        for (command, verb, variation, share) in moves {
            assert!(aa.cmd_root(&format!("{command}:{variation}")).is_some(), "missing {command}:{variation}");
            assert_eq!(invokes(verb, variation), usize::from(command == "RushAttack"), "{command}:{variation}");
            let hash: u32 = murmur3_32(command.as_bytes(), 0);
            let mut rows: usize = 0;
            for (e, y) in &selectors {
                let source: By = By::parse(
                    &es.iter()
                        .find(|o| o.name == e.name.replace("_Ootrr", ""))
                        .unwrap_or_else(|| panic!("no vanilla selector for {}", e.name))
                        .data,
                )
                .unwrap();
                let was: Vec<(f32, f32)> = find_selector_weights(&source, hash, "");
                let kept: Vec<(f32, f32)> = find_selector_weights(y, hash, "");
                let added: Vec<(f32, f32)> = find_selector_weights(y, hash, variation);
                assert_eq!(kept.len(), was.len(), "{} {command}", e.name);
                assert_eq!(added.len(), was.len(), "{} {command}:{variation}", e.name);
                for (w, v) in was.iter().zip(&added) {
                    assert!((v.0 - w.0 * share).abs() < 1e-5, "{} {command}:{variation} weight {} of {}", e.name, v.0, w.0);
                }
                rows += added.len();
            }
            assert_eq!(rows, if command == "BasicAttack" { 2 } else { 4 }, "{command}:{variation}");
        }

        let atk: &Entry = ap
            .entries
            .iter()
            .find(|e| ap.own.contains(&e.name) && e.name.ends_with(".game__gamebalance__AttackParam.bgyml"))
            .unwrap();
        let atk_by: By = By::parse(&atk.data).unwrap();
        let attacks: &[Nd] = atk_by.root.get("AttackParams").and_then(Nd::as_arr).unwrap();
        assert_eq!(attacks.len(), 3);
        for x in attacks {
            assert_eq!(x.get("DamageElements"), Some(&Nd::Arr(vec![Nd::U32(murmur3_32(b"Fire", 0))])));
        }
        let table: &Entry = ap
            .entries
            .iter()
            .find(|e| ap.own.contains(&e.name) && e.name.starts_with("GameParameter/GameParameterTable/"))
            .unwrap();
        let table_by: By = By::parse(&table.data).unwrap();
        let atk_ref: &str = table_by
            .root
            .get("Components")
            .and_then(|c| c.get("gamebalance_AttackParam"))
            .and_then(Nd::as_str)
            .unwrap();
        assert_eq!(resolve_ref(atk_ref).as_deref(), Some(atk.name.as_str()));

        let as_raw: Vec<u8> = rf.read_zs("AS/Enemy_Dinolfos.root.asb.zs").unwrap();
        for cmd in ["Wait", "Uproar"] {
            let name: Vec<u8> = [&[0u8], cmd.as_bytes(), &[0u8]].concat();
            assert!(as_raw.windows(name.len()).any(|w| w == name.as_slice()), "Dinolfos has no {cmd} animation command");
        }
    }

    #[test]
    fn feat_dodongo_five_move_kit_applies_and_is_inherited_by_clone() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Dodongo")).unwrap()).unwrap();
        let basic_hash: u32 = murmur3_32(b"BasicAttack", 0);
        let dir: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors");
        for (enemy, bullet) in [
            ("Enemy_Dodongo", "PoeHyrule_Bullet_FireBall_Enemy_Dodongo_Ootrr"),
            ("Enemy_C_Dodongo", "PoeHyrule_Bullet_FireBall_Enemy_C_Dodongo"),
        ] {
            let raw: String = std::fs::read_to_string(dir.join(format!("{enemy}.json"))).unwrap();
            let parsed: Recipe = crate::fight::recipe::parse(&raw).unwrap();
            let off: Recipe = crate::fight::recipe::Layers::enhanced(false).resolve(&parsed).unwrap();
            assert_eq!(off.changes, parsed.changes, "{enemy} changes with enhancements off");
            let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
            assert_eq!(r.changes.len(), parsed.changes.len() + 5, "{enemy}");
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            let mut audited: usize = 0;
            for p in ap.own.iter().filter(|p| p.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&find_entry(&ap.entries, p).unwrap().data).unwrap();
                assert!(audit(&a).is_empty(), "{enemy} {p} audit: {:?}", audit(&a));
                audited += 1;
            }
            assert!(audited > 0, "{enemy} wrote no graphs");
            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let aa: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            let selectors: Vec<&Entry> = ap
                .entries
                .iter()
                .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
                .collect();
            assert_eq!(selectors.len(), 1, "{enemy}");
            let sel: By = By::parse(&selectors[0].data).unwrap();
            for var in ["", "Feint", "FlameTail", "DoubleSpin", "EmberSpit"] {
                let cmd: String = if var.is_empty() { "BasicAttack".to_string() } else { format!("BasicAttack:{var}") };
                assert!(aa.cmd_root(&cmd).is_some(), "{enemy} missing {cmd}");
                let w: Vec<(f32, f32)> = find_selector_weights(&sel, basic_hash, var);
                assert_eq!(w.len(), 2, "{enemy} {cmd}");
                for (weight, _) in w {
                    assert!((weight - 0.2).abs() < 0.01, "{enemy} {cmd} weight {weight}");
                }
            }

            assert!(ap.extra_packs.iter().any(|p| p.actor == bullet), "{enemy} has no {bullet} pack");
            let shooter: String = refd_opt(&ap.entries, &pk::actor_file(enemy), "Components/ShooterRef").unwrap();
            assert!(ap.own.contains(&shooter), "{enemy} {shooter}");
            let shooter_by: By = By::parse(&find_entry(&ap.entries, &shooter).unwrap().data).unwrap();
            let slots: Vec<(Option<u32>, Option<&str>)> = shooter_by
                .root
                .get("ShootableActorSettings")
                .and_then(Nd::as_arr)
                .unwrap()
                .iter()
                .map(|s| (slot_hash(s), s.get("Actor").and_then(Nd::as_str)))
                .collect();
            let fire: String = pk::work(&pk::actor_file("Dodongo_Bullet_Fire"));
            let ember: String = pk::work(&pk::actor_file(bullet));
            let want: Vec<(Option<u32>, Option<&str>)> =
                vec![(Some(murmur3_32(b"Dodongo_Bullet_Fire", 0)), Some(fire.as_str())), (Some(murmur3_32(b"FireBall", 0)), Some(ember.as_str()))];
            assert_eq!(slots, want, "{enemy}");
        }
    }

    fn runs_from(a: &Ainb, top: usize, el: usize) -> bool {
        let mut open: Vec<usize> = vec![el];
        let mut seen: BS<usize> = BS::new();
        while let Some(cur) = open.pop() {
            if cur == top {
                return true;
            }
            if seen.insert(cur) {
                open.extend(a.parents_of(cur).into_iter().map(|(p, _)| p));
            }
        }
        false
    }

    #[test]
    fn feat_keese_recipes_privatize_the_global_attack_graph_named_by_their_container() {
        let Some(mut rf) = romfs() else { return };
        const SEQ: &str = "AI/Enemy_Keese_TurnMoveAndAttack.actionseq.root.ainb";
        const ASC: &str = "Game/BSA/ActionSeqContainer/Keese_LandBattle.game__bsa__ActionSeqContainer.bgyml";
        const PLAIN: &[&str] = &["", "Double", "Flank"];
        const FIRE: &[&str] = &["", "Double", "Flank", "Spit"];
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
        let spit: Change = Change::Behavior {
            id: "spit".to_string(),
            card: "projectile_attack".to_string(),
            values: vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("variation".to_string(), J::from("Spit")),
                ("chance".to_string(), J::Int(30)),
                ("require_bool".to_string(), J::from("IsFireKeese")),
                ("require_value".to_string(), J::Bool(true)),
            ],
        };
        for (enemy, base, moves, with_spit) in [
            ("Enemy_Keese", "Enemy_Keese", PLAIN, false),
            ("Enemy_Keese_Fire", "Enemy_Keese_Fire", FIRE, true),
            ("Enemy_Keese_Ice", "Enemy_Keese_Ice", PLAIN, false),
            ("Enemy_C_KamikazeKeese", "Enemy_Keese", PLAIN, false),
        ] {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
            assert!(!es.iter().any(|e| e.name == SEQ), "{enemy}");
            assert!(seq_graph_paths(&es).iter().any(|p| p == SEQ), "{enemy}");
            let mut changes: Vec<Change> = vec![double.clone(), flank.clone()];
            if with_spit {
                changes.push(spit.clone());
            }
            let r: Recipe = Recipe {
                format: crate::fight::recipe::FORMAT_V2,
                enemy: enemy.to_string(),
                base: base.to_string(),
                changes,
                enhanced: Vec::new(),
                multiplayer: Vec::new(),
                inherit_base_layers: true,
                layout: None,
            };
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();

            let actor_by: By = By::parse(&find_entry(&ap.entries, &pk::actor_file(enemy)).unwrap().data).unwrap();
            let bsa: String = actor_by.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).and_then(resolve_ref).unwrap();
            assert!(ap.own.contains(&bsa), "{enemy} {bsa}");
            let sched: String = refd_opt(&ap.entries, &bsa, "SchedulerParamPath").unwrap();
            assert!(ap.own.contains(&sched), "{enemy} {sched}");
            let sched_by: By = By::parse(&find_entry(&ap.entries, &sched).unwrap().data).unwrap();
            let ascs: Vec<String> = sched_by
                .root
                .get("BrainVerbs")
                .and_then(Nd::as_arr)
                .unwrap()
                .iter()
                .filter_map(|v| v.get("ActionSeqContainer").and_then(Nd::as_str).and_then(resolve_ref))
                .collect();
            assert!(!ascs.iter().any(|p| p == ASC), "{enemy} {ascs:?}");
            let own_ascs: Vec<&String> = ascs.iter().filter(|p| ap.own.contains(p)).collect();
            assert_eq!(own_ascs.len(), 1, "{enemy} {own_ascs:?}");
            assert!(own_ascs[0].contains("Keese_LandBattle"), "{enemy} {own_ascs:?}");
            let old_seqs: Vec<String> = seq_graph_paths(std::slice::from_ref(find_entry(&es, ASC).unwrap()));
            let new_seqs: Vec<String> = seq_graph_paths(std::slice::from_ref(find_entry(&ap.entries, own_ascs[0]).unwrap()));
            assert_eq!(old_seqs.len(), new_seqs.len(), "{enemy}");
            let mut seq_new: Option<String> = None;
            for (old, new) in old_seqs.iter().zip(&new_seqs) {
                if old == SEQ {
                    assert!(ap.own.contains(new), "{enemy} {new}");
                    seq_new = Some(new.clone());
                } else {
                    assert_eq!(old, new, "{enemy}");
                }
            }

            let seq_a: Ainb = Ainb::parse(&find_entry(&ap.entries, &seq_new.unwrap()).unwrap().data).unwrap();
            assert!(audit(&seq_a).is_empty(), "{enemy} seq audit: {:?}", audit(&seq_a));
            let action_ref: String = ref_str_opt(&ap.entries, &bsa, "ActionSlotMainAin").unwrap();
            let action_path: String = format!("{AI_DIR}{}b", action_ref.rsplit('/').next().unwrap());
            assert!(ap.own.contains(&action_path), "{enemy} {action_path}");
            let action_a: Ainb = Ainb::parse(&find_entry(&ap.entries, &action_path).unwrap().data).unwrap();
            assert!(audit(&action_a).is_empty(), "{enemy} action audit: {:?}", audit(&action_a));

            let top: usize = seq_a.cmd_root("Root").unwrap();
            eprintln!("{enemy}: {} attack graph elements", seq_a.els.len());
            let mut built: Vec<String> = seq_a
                .find_els(INVOKE)
                .into_iter()
                .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112))
                .filter_map(|i| seq_a.in_str(i, "ActionVerbVariation").map(str::to_string))
                .collect();
            built.sort();
            assert_eq!(built, moves, "{enemy}");
            for &var in moves {
                let live: usize = seq_a
                    .find_els(INVOKE)
                    .into_iter()
                    .filter(|&i| seq_a.in_s32(i, "ActionVerb") == Some(112) && seq_a.in_str(i, "ActionVerbVariation") == Some(var))
                    .filter(|&i| runs_from(&seq_a, top, i))
                    .count();
                assert_eq!(live, 1, "{enemy} {var:?}");
                let aim: usize = matching_invokes(&seq_a, 112, var)[0];
                assert!(aims_live(&seq_a, aim), "{enemy} {var:?}");
                let command: String = if var.is_empty() { "BasicAttack".to_string() } else { format!("BasicAttack:{var}") };
                assert!(action_a.cmd_root(&command).is_some(), "{enemy} missing {command}");
            }
        }
    }

    #[test]
    fn feat_until_and_clear_on_enter_audit_clean_and_round_trip() {
        let mut a: Ainb = crate::ainb::tests::synth();
        let cond: usize = a.add_node(&build_draw("test cond", 50)).unwrap();
        let hold: usize = a.add_node(&Spec::node(IDLE, "test hold")).unwrap();
        let par: usize = until(&mut a, "test until", 30.0, cond, hold).unwrap();
        assert_eq!(a.el_type(par), SIMULTANEOUS);
        assert_eq!(a.prop_s32(par, "ResultPolicy"), Some(FIRST_CHILD));
        let steps: Vec<usize> = a.params[par].group(2).iter().map(|p| p.a as usize).collect();
        assert_eq!(steps.len(), 2);
        assert_eq!(a.el_name(steps[0]), TIMER);
        assert_eq!(a.prop_f32(steps[0], "CountFrames"), Some(30.0));
        assert_eq!(steps[1], hold);
        add_command(&mut a, "Wait", par, "test wait cmd").unwrap();
        clear_on_enter(&mut a, "Wait", "IsTestFlag", "test clear").unwrap();
        let wrapped: usize = a.cmd_root("Wait").unwrap();
        assert_eq!(a.el_type(wrapped), SPLIT_TIMING);
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let bytes: Vec<u8> = a.write().unwrap();
        let back: Ainb = Ainb::parse(&bytes).unwrap();
        assert_eq!(back.write().unwrap(), bytes);
        assert!(audit(&back).is_empty(), "{:?}", audit(&back));
    }

    #[test]
    fn feat_stalfos_in_place_enhanced_builds_and_audits_cleanly() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Stalfos")).unwrap()).unwrap();
        let parsed: Recipe = crate::custom_enemies::shipped_in_place()
            .unwrap()
            .into_iter()
            .find(|r| r.enemy == "Enemy_Stalfos")
            .unwrap();
        let r: Recipe = crate::fight::recipe::Layers::enhanced(true).resolve(&parsed).unwrap();
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        let action_path: &str = "AI/Enemy_Stalfos_Ootrr.action.root.ainb";
        assert!(es.iter().all(|e| !e.name.ends_with("Enemy_Stalfos.action.root.ainb")));
        let a: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
        assert!(audit(&a).is_empty(), "action audit: {:?}", audit(&a));
        for cmd in [
            "BasicAttack:Chance",
            "BasicAttack:FeintShort",
            "BasicAttack:FeintLong",
            "ConsecutiveAttack:LateFinish",
            "JumpAttack:Coil",
            "BasicAttack:FadeLeap",
            "BasicAttack:LeapFollow",
            "BasicAttack:ShieldBash",
        ] {
            assert!(a.cmd_root(cmd).is_some(), "missing ActionRoot command {cmd}");
        }

        let actor_by: By = By::parse(&find_entry(&ap.entries, &pk::actor_file("Enemy_Stalfos")).unwrap().data).unwrap();
        let bsa_ref: &str = actor_by.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).unwrap();
        let bsa_by: By = By::parse(&find_entry(&ap.entries, &resolve_ref(bsa_ref).unwrap()).unwrap().data).unwrap();
        let slot: &str = bsa_by.root.get("ActionSlotMainAin").and_then(Nd::as_str).unwrap();
        assert!(slot.ends_with("/Enemy_Stalfos_Ootrr.action.root.ain"), "{slot}");

        let selectors: Vec<By> = ap
            .entries
            .iter()
            .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
            .map(|e| By::parse(&e.data).unwrap())
            .collect();
        assert!(!selectors.is_empty());
        for (verb, variations) in [
            ("BasicAttack", vec!["FeintShort", "FeintLong", "FadeLeap", "LeapFollow", "ShieldBash"]),
            ("ConsecutiveAttack", vec!["LateFinish"]),
            ("JumpAttack", vec!["Coil"]),
        ] {
            let h: u32 = murmur3_32(verb.as_bytes(), 0);
            let mut seen: usize = 0;
            for y in &selectors {
                let base: usize = find_selector_weights(y, h, "Chance").len();
                seen += base;
                for var in &variations {
                    assert_eq!(find_selector_weights(y, h, var).len(), base, "{verb}:{var}");
                }
            }
            assert!(seen > 0, "no privatized selector offers {verb}:Chance");
        }
    }

    const SIMPLE: &str = "AI/Simple.actionseq.root.ainb";
    const RUSHES: [(&str, f32); 3] = [
        ("Feint", 0.35),
        ("Double", 0.325),
        ("", 0.325),
    ];

    fn shipped(enemy: &str, enhanced: bool) -> Recipe {
        let path: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/behaviors/{enemy}.json"));
        let parsed: Recipe = crate::fight::recipe::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        crate::fight::recipe::Layers::enhanced(enhanced).resolve(&parsed).unwrap()
    }

    fn by_at(es: &[Entry], path: &str) -> By {
        By::parse(&find_entry(es, path).unwrap().data).unwrap()
    }

    fn fight_container(ap: &Applied, enemy: &str) -> String {
        let actor: By = by_at(&ap.entries, &pk::actor_file(enemy));
        let bsa: String = actor.root.get("Components").and_then(|c| c.get("BSARef")).and_then(Nd::as_str).and_then(resolve_ref).unwrap();
        let sched: String = by_at(&ap.entries, &bsa).root.get("SchedulerParamPath").and_then(Nd::as_str).and_then(resolve_ref).unwrap();
        by_at(&ap.entries, &sched)
            .root
            .get("BrainVerbs")
            .and_then(Nd::as_arr)
            .unwrap()
            .iter()
            .filter_map(|v| v.get("ActionSeqContainer").and_then(Nd::as_str).and_then(resolve_ref))
            .find(|p| p.contains("LandBattle"))
            .unwrap()
    }

    fn rush_odds(a: &Ainb, at: usize, p: f32, out: &mut BM<String, f32>) {
        if a.el_type(at) != 7 {
            *out.entry(a.in_str(at, "ActionVerbVariation").unwrap().to_string()).or_insert(0.0) += p;
            return;
        }
        assert_eq!(a.prop_bool(at, "IsNoSelectWhenChildBusy"), Some(true));
        let roll: usize = a.input(BOOL, a.find_in(at, BOOL, "Input").unwrap()).unwrap().src as usize;
        assert_eq!(a.el_name(roll), DRAW);
        let x: crate::ainb::Input = a.input(2, a.find_in(roll, 2, "TrueProbability").unwrap()).unwrap();
        let yes: f32 = f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
        for g in a.params[at].group(2) {
            let share: f32 = if a.s(g.b) == "True" { yes } else { 1.0 - yes };
            rush_odds(a, g.a as usize, p * share, out);
        }
    }

    #[test]
    fn feat_spear_moblin_moveset_gates_its_own_copy_of_the_shared_simple_sequence() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Moblin")).unwrap()).unwrap();
        let global: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let vanilla: Ainb = Ainb::parse(&find_entry(&global, SIMPLE).unwrap().data).unwrap();
        assert_eq!(container_invokes(&vanilla).len(), 2);
        for (enemy, seq_path) in [
            ("Enemy_Moblin", "AI/Simple_Moblin_Ootrr.actionseq.root.ainb"),
            ("Enemy_C_MoblinSpear", "AI/SimpleC_MoblinSpear.actionseq.root.ainb"),
        ] {
            let ap: Applied = apply_recipe(&es, &shipped(enemy, true), &mut rf).unwrap();
            let graphs: Vec<&String> = ap.own.iter().filter(|p| p.ends_with(".ainb")).collect();
            assert!(graphs.len() >= 2, "{enemy} {graphs:?}");
            for p in graphs {
                let a: Ainb = Ainb::parse(&find_entry(&ap.entries, p).unwrap().data).unwrap();
                assert!(audit(&a).is_empty(), "{enemy} {p}: {:?}", audit(&a));
            }
            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let action: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            assert!(action.cmd_root("RushAttack").is_some());

            let asc: String = fight_container(&ap, enemy);
            assert!(ap.own.contains(&asc), "{asc}");
            let asc_by: By = by_at(&ap.entries, &asc);
            let rows: &[Nd] = asc_by.root.get("ActionSeqs").and_then(Nd::as_arr).unwrap();
            assert_eq!(rows.len(), 1);
            let want_ref: String = seq_path.replace("AI/", "Work/AI/Root/").replace(".ainb", ".ain");
            assert_eq!(rows[0].get("AinPath").and_then(Nd::as_str), Some(want_ref.as_str()));
            assert_eq!(rows[0].get("ActionVerbVariation").and_then(Nd::as_str), Some(""));
            assert!(ap.own.iter().any(|p| p == seq_path));

            let seq: Ainb = Ainb::parse(&find_entry(&ap.entries, seq_path).unwrap().data).unwrap();
            assert_eq!(container_invokes(&seq), container_invokes(&vanilla), "{enemy}");
            for class in [INVOKE, SET_VERB] {
                let nodes: Vec<usize> = seq.find_els(class);
                assert_eq!(nodes.len(), RUSHES.len(), "{enemy} {class}");
                for &i in &nodes {
                    let var: &str = seq.in_str(i, "ActionVerbVariation").unwrap();
                    let x: crate::ainb::Input = seq.input(STR_KIND, seq.find_in(i, STR_KIND, "ActionVerbVariation").unwrap()).unwrap();
                    assert_eq!(x.src, -1);
                    assert_eq!(x.flags, if var.is_empty() { LINKED } else { crate::ainb::build::CONST }, "{enemy} {class} {var}");
                    assert!(is_blackboard_input(&seq, i, S32_KIND, "ActionVerb"), "{enemy} {class} {var}");
                }
                let first: usize = vanilla.find_els(class)[0];
                let (parent, plug): (usize, usize) = vanilla.parent_of(first).unwrap();
                let mut odds: BM<String, f32> = BM::new();
                rush_odds(&seq, seq.params[parent].plugs[plug].a as usize, 1.0, &mut odds);
                assert_eq!(odds.len(), RUSHES.len(), "{enemy} {class} {odds:?}");
                for (var, p) in RUSHES {
                    assert!((odds[var] - p).abs() < 1e-5, "{enemy} {class} {var} {odds:?}");
                    assert!(var.is_empty() || action.cmd_root(&format!("RushAttack:{var}")).is_some(), "{enemy} {var}");
                }
            }
            for name in ["EnemyBase_Wait", "Enemy_Moblin_Patrol"] {
                let p: String = format!("{ASC_PREFIX}{name}.game__bsa__ActionSeqContainer.bgyml");
                assert_eq!(find_entry(&ap.entries, &p).unwrap().data, find_entry(&es, &p).unwrap().data, "{enemy} {p}");
            }
        }
    }

    #[test]
    fn feat_spear_moblin_without_enhanced_keeps_every_vanilla_graph() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Moblin")).unwrap()).unwrap();
        let r: Recipe = shipped("Enemy_Moblin", false);
        assert_eq!(r.changes.len(), 1);
        let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
        assert!(ap.own.iter().all(|p| !p.ends_with(".ainb") && !p.starts_with(ASC_PREFIX)), "{:?}", ap.own);
        let ainbs = |v: &[Entry]| -> BM<String, Vec<u8>> { v.iter().filter(|e| e.name.ends_with(".ainb")).map(|e| (e.name.clone(), e.data.clone())).collect() };
        assert!(ainbs(&ap.entries) == ainbs(&es));
    }

    #[test]
    fn feat_a_simple_sequence_copy_serves_one_action_only() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Moblin")).unwrap()).unwrap();
        let mut r: Recipe = make_feint_recipe("Enemy_Moblin", "Enemy_Moblin", vec![("command", J::from("RushAttack"))]);
        let mut wait: Recipe = make_feint_recipe("Enemy_Moblin", "Enemy_Moblin", vec![("command", J::from("Wait"))]);
        apply_recipe(&es, &r, &mut rf).unwrap();
        if let Change::Behavior { id, .. } = &mut wait.changes[0] {
            *id = "wait".to_string();
        }
        r.changes.append(&mut wait.changes);
        let Err(Fail::Refused(e)) = apply_recipe(&es, &r, &mut rf) else { panic!("two actions shared one gated sequence") };
        assert_eq!(e.kind, Kind::Graph);
        assert!(e.text.contains("already serves another action"), "{}", e.text);
    }
}
