use super::combat::{append_shooter_slot, clone_projectile, derived_projectile_name, Conversion};
use super::feints::{build_draw, counter, rate, run_of, timed};
use super::miniboss::own_brain;
use super::steer::{f32_le, live_target, query, s32_le, toward, MAT33, U32_PTR, VEC3};
use super::*;
use crate::ainb::build::CONST;
use crate::ainb::graft::SIMULTANEOUS;
use crate::difficulty::hook::{self, flag};

const SHOOT: &str = "OneShotShooterShoot";
const PREPARE: &str = "ExecuteShooterPrepare";
const PLAY_ONCE: &str = "OneShotASPlay";
const SET_BOOL: &str = "ExecuteBlackboardSetBool";
const FORCE: &str = "ExecuteGenericBoolForceResult";
const TRIGGER_EVENT: &str = "QueryASGetTriggerEvent";
const HOLD_EVENT: &str = "QueryASGetHoldEvent";
const FINISHED: &str = "QueryASIsCurrentCommandFinished";
const IDLE: &str = "ExecuteGenericDummyAction";
const PASS: &str = "ExecuteGenericSetResultSuccess";
const FIRE: &str = "Fire";
const REMAIN: &str = "HasRemainAttack";
const REQUEST: &str = "IsRequestAttack";
const CHILDREN: usize = 2;
const BUSY: i32 = 1;
const RELEASE_FRAME: f32 = 5.0;
const RATE_LAG: f32 = 1.0;
const MIN_TELL: i32 = 22;
const DISPATCH: &str = "SelectorChangeChildOnInputBoolTrue";
const CENTER: &str = "QueryIsFadeOutByContactForAnubis";
const CENTER_POS: &str = "CenterAnchorPos";
const LINK_POS: &str = "LastUpdatedPos";
const PREPARE_AT_TARGET: &str = "ExecuteShooterPrepareWithTarget";
const HAS_PREPARED: &str = "QueryShooterHasPreparedActor";
const SLEEP_PREPARED: &str = "OneShotPrapreShooterSleep";
const OVERWRITE: &str = "bb::OverwriteParam";
const STATE: u16 = 500;
const BATTLE_POSE: &str = "BattleMove";
const HOVER_POSE: &str = "Move";
const THUNDER_DONOR: &str = "Enemy_DungeonBoss_PhantomGanon";
const THUNDER: &str = "PhantomGanon_Bullet_Thunder";
const THUNDER_SLOT: &str = "Thunder";
const THUNDER_HEIGHT: f32 = 4.0;
const THUNDER_SPEED: f32 = -8.0;
const EYE_SLOT: &str = "EyeBeam";
const EYE_BONE: &str = "Head";
const EYE_GLOW: &str = "Fire_Light";
const EYE_RANGE: f32 = 15.0;
const EYE_DAMAGE: i32 = 4;

pub(super) const RITES: BehaviorCardDef = BehaviorCardDef {
    id: "anubis_rites",
    name: "Anubis Rites",
    summary: "Let Anubis sometimes call lightning down on the centre of its mirror, or sweep a beam from its head across the target, instead of firing its volley.",
    params: &[
        ParamDef { key: "mirror_chance", title: "Shattered Mirror chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::No, choices: &[], note: "0 to 100 chance per attack to drop lightning on the mirror centre. 0 turns the move off." },
        ParamDef { key: "mirror_min_dist", title: "Shattered Mirror distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(2.5), tried: Tried::No, choices: &[], note: "0 to 20 metres between the target and the mirror centre. Any closer and Anubis picks another attack." },
        ParamDef { key: "mirror_charge_frames", title: "Shattered Mirror charge", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(48.0), tried: Tried::No, choices: &[], note: "22 to 120 frames with the bolt hovering above the mirror centre." },
        ParamDef { key: "mirror_recovery_frames", title: "Shattered Mirror opening", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(60.0), tried: Tried::No, choices: &[], note: "12 to 180 frames after the Fire animation ends." },
        ParamDef { key: "eye_chance", title: "Eye of Judgement chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(25), tried: Tried::No, choices: &[], note: "0 to 100 chance to sweep a beam when Shattered Mirror was not picked. 0 turns the move off." },
        ParamDef { key: "eye_charge_frames", title: "Eye of Judgement charge", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(40.0), tried: Tried::No, choices: &[], note: "22 to 120 frames with the head glowing before the beam." },
        ParamDef { key: "eye_sweep_frames", title: "Eye of Judgement sweep", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(72.0), tried: Tried::No, choices: &[], note: "24 to 150 frames for the beam to cross where the target stood." },
        ParamDef { key: "eye_recovery_frames", title: "Eye of Judgement opening", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(50.0), tried: Tried::No, choices: &[], note: "12 to 180 frames after the beam ends." },
    ],
    heap_extra: 0x48000,
};

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "anubis_volley",
    name: "Anubis Volley",
    summary: "Let Anubis fire without waiting for a swing, sometimes hold the charged orb before releasing it, and sometimes follow with one re-aimed second orb and a fixed opening.",
    params: &[
        ParamDef { key: "proactive_base_frames", title: "Unprovoked shot delay", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(240.0), tried: Tried::No, choices: &[], note: "0 to disable, or 60 to 1200 frames between unprovoked shots. Swinging still provokes a shot." },
        ParamDef { key: "proactive_random_frames", title: "Extra random delay", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(120.0), tried: Tried::No, choices: &[], note: "0 to 600 random frames added to each unprovoked shot delay." },
        ParamDef { key: "feint_chance", title: "Held shot chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(40), tried: Tried::No, choices: &[], note: "0 to 100 chance to hold the charged orb before releasing it." },
        ParamDef { key: "at", title: "Hold start frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::No, choices: &[], note: "1 to 3 frames into Fire. The orb leaves at frame 5." },
        ParamDef { key: "hold", title: "Hold length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(45), tried: Tried::No, choices: &[], note: "22 to 90 frames of slow motion. The hold must end before the orb leaves at frame 5." },
        ParamDef { key: "slow_rate", title: "Slow rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.05), tried: Tried::No, choices: &[], note: "0.01 to 0.9 playback rate during the hold." },
        ParamDef { key: "double_chance", title: "Second shot chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(50), tried: Tried::No, choices: &[], note: "0 to 100 chance to follow with exactly one more shot, aimed again at the target." },
        ParamDef { key: "double_gap", title: "Second shot delay", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(24), tried: Tried::No, choices: &[], note: "22 to 90 frames with the second orb already glowing before Fire plays again." },
        ParamDef { key: "recovery_frames", title: "Opening after the second shot", unit: Unit::Frames, ty: Type::F32, default: ParamDefault::F32(42.0), tried: Tried::No, choices: &[], note: "1 to 240 frames after the second Fire animation ends." },
    ],
    heap_extra: 0x18000,
};

struct Volley {
    seq: usize,
    shoot: usize,
    fire: usize,
    charge: usize,
    charge_slot: usize,
    prepare: usize,
    release: usize,
    arm: usize,
    clears: Vec<usize>,
    hold_end: usize,
    hold_slot: usize,
    finish: usize,
}

fn only(v: Vec<usize>, what: &str) -> Res<usize> {
    match v.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("anubis: expected one {what}, found {}", v.len()))),
    }
}

fn first(v: Vec<usize>, what: &str) -> Res<usize> {
    v.first().copied().ok_or_else(|| E::Msg(format!("anubis: the brain has no {what}")))
}

fn kids(a: &Ainb, i: usize) -> Vec<usize> {
    a.params[i].group(CHILDREN).iter().map(|p| p.a as usize).collect()
}

fn in_bool(a: &Ainb, i: usize, name: &str) -> Option<bool> {
    let x: crate::ainb::Input = a.input(BOOL, a.find_in(i, BOOL, name)?)?;
    Some(x.val.iter().any(|b| *b != 0))
}

fn setters(a: &Ainb, key: &str, v: bool) -> Vec<usize> {
    a.find_els(SET_BOOL)
        .into_iter()
        .filter(|&i| a.prop_str(i, "BlackboardKey") == Some(key) && in_bool(a, i, "Bool") == Some(v))
        .collect()
}

fn waits_on(a: &Ainb, query: &str) -> Vec<usize> {
    a.find_els(FORCE)
        .into_iter()
        .filter(|&i| {
            a.find_in(i, BOOL, "Bool")
                .and_then(|g| a.input(BOOL, g))
                .and_then(|x| usize::try_from(x.src).ok())
                .is_some_and(|s| a.el_name(s) == query)
        })
        .collect()
}

fn plays(a: &Ainb, command: &str) -> Vec<usize> {
    a.find_els(PLAY_ONCE).into_iter().filter(|&i| a.prop_str(i, "ASCommand") == Some(command)).collect()
}

fn find_volley(a: &Ainb) -> Res<Volley> {
    let shoot: usize = only(a.find_els(SHOOT), SHOOT)?;
    let (seq, _): (usize, usize) = a.parent_of(shoot)?;
    let steps: Vec<usize> = kids(a, seq);
    let prepare: usize = only(a.find_els(PREPARE), PREPARE)?;
    let (charge, _): (usize, usize) = a.parent_of(prepare)?;
    let (charge_seq, charge_slot): (usize, usize) = a.parent_of(charge)?;
    let hold_end: usize = only(waits_on(a, HOLD_EVENT), HOLD_EVENT)?;
    let (hold_seq, hold_slot): (usize, usize) = a.parent_of(hold_end)?;
    if a.el_type(seq) != crate::ainb::graft::SEQUENTIAL || a.el_type(charge) != SIMULTANEOUS || charge_seq != seq || hold_seq != seq {
        return Err(E::Format("anubis_volley: the brain has no charge, shoot and hold sequence"));
    }
    let fire: usize = only(plays(a, FIRE).into_iter().filter(|i| steps.contains(i)).collect(), "Fire step")?;
    let mut clears: Vec<usize> = Vec::new();
    for key in [REQUEST, REMAIN] {
        clears.push(only(setters(a, key, false).into_iter().filter(|i| steps.contains(i)).collect(), key)?);
    }
    Ok(Volley {
        seq,
        shoot,
        fire,
        charge,
        charge_slot,
        prepare,
        release: only(waits_on(a, TRIGGER_EVENT), TRIGGER_EVENT)?,
        arm: only(setters(a, REMAIN, true), REMAIN)?,
        clears,
        hold_end,
        hold_slot,
        finish: only(waits_on(a, FINISHED), FINISHED)?,
    })
}

fn busy_counter(seed: &str, frames: f32) -> Spec<'_> {
    let mut s: Spec = counter(seed, frames);
    for x in s.props.iter_mut().filter(|x| x.1 == "ResultBeforeFinish") {
        x.2 = BUSY.to_le_bytes().to_vec();
    }
    s
}

fn steps_of<'a>(seed: &'a str, steps: &[usize]) -> Spec<'a> {
    let mut s: Spec = run_of(seed, steps, false);
    for x in s.props.iter_mut().filter(|x| x.1 == "IsUpdateNextInFrame") {
        x.2 = flag(true);
    }
    s
}

fn drawn(a: &mut Ainb, seed: &str, chance: i32, yes: usize, no: usize) -> Res<usize> {
    let roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), chance))?;
    gated(a, seed, roll, yes, no)
}

fn gated(a: &mut Ainb, seed: &str, when: usize, yes: usize, no: usize) -> Res<usize> {
    let gate: String = format!("{seed} gate");
    let mut s: Spec = hook::switch(&gate, when, yes, no);
    for x in s.props.iter_mut().filter(|x| x.1 == "IsNoSelectWhenChildBusy") {
        x.2 = flag(true);
    }
    a.add_node(&s)
}

fn add_proactive(a: &mut Ainb, seed: &str, v: &Volley, base: f32, random: f32) -> Res<()> {
    let (watch, _): (usize, usize) = a.parent_of(v.arm)?;
    let (gate, slot): (usize, usize) = a.parent_of(watch)?;
    let timer_seed: String = format!("{seed} timer");
    let mut spec: Spec = counter(&timer_seed, base);
    for x in spec.props.iter_mut().filter(|x| x.1 == "RandomTimeMax") {
        x.2 = random.to_le_bytes().to_vec();
    }
    let timer: usize = a.add_node(&spec)?;
    let arm: usize = a.twin(v.arm, &format!("{seed} arm"))?;
    let cycle: usize = a.add_node(&run_of(&format!("{seed} cycle"), &[timer, arm], true))?;
    let pair: usize = a.add_node(&hook::both(&format!("{seed} beside watch"), watch, cycle))?;
    a.params[gate].plugs[slot].a = pair as u32;
    Ok(())
}

fn add_feint(a: &mut Ainb, seed: &str, v: &Volley, chance: i32, at: i32, hold: i32, slow: f32) -> Res<()> {
    let wind: usize = a.add_node(&counter(&format!("{seed} wind"), at as f32))?;
    let timer: usize = a.add_node(&counter(&format!("{seed} hold timer"), hold as f32))?;
    let pose: usize = a.add_node(&rate(&format!("{seed} slow"), slow))?;
    let held: usize = a.add_node(&timed(&format!("{seed} hold"), &[timer, pose]))?;
    let after: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} after")))?;
    let timing: usize = a.add_node(&run_of(&format!("{seed} timing"), &[wind, held, after], false))?;
    let plain: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} plain")))?;
    let side: usize = drawn(a, seed, chance, timing, plain)?;
    let wrapped: usize = a.add_node(&timed(&format!("{seed} charge"), &[v.charge, side]))?;
    a.params[v.seq].plugs[v.charge_slot].a = wrapped as u32;
    Ok(())
}

fn add_second(a: &mut Ainb, seed: &str, v: &Volley, chance: i32, gap: i32, recovery: f32) -> Res<()> {
    let arm: usize = a.twin(v.arm, &format!("{seed} arm"))?;
    let wait: usize = a.add_node(&busy_counter(&format!("{seed} gap"), gap as f32))?;
    let fire: usize = a.twin(v.fire, &format!("{seed} fire"))?;
    let release: usize = a.twin(v.release, &format!("{seed} release"))?;
    a.set_prop_s32(release, "FalseResult", BUSY)?;
    let after: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} released")))?;
    let cue: usize = a.add_node(&steps_of(&format!("{seed} cue"), &[wait, fire, release, after]))?;
    let prepare: usize = a.twin(v.prepare, &format!("{seed} prepare"))?;
    let charge: usize = a.add_node(&hook::both(&format!("{seed} charge"), prepare, cue))?;
    let shoot: usize = a.twin(v.shoot, &format!("{seed} shoot"))?;
    let mut steps: Vec<usize> = vec![arm, charge, shoot];
    for (i, &c) in v.clears.iter().enumerate() {
        steps.push(a.twin(c, &format!("{seed} clear {i}"))?);
    }
    steps.push(a.twin(v.hold_end, &format!("{seed} hold end"))?);
    steps.push(a.twin(v.finish, &format!("{seed} finish"))?);
    steps.push(a.add_node(&busy_counter(&format!("{seed} recovery"), recovery))?);
    let run: usize = a.add_node(&steps_of(&format!("{seed} run"), &steps))?;
    let pass: usize = a.add_node(&Spec::node(PASS, &format!("{seed} pass")))?;
    let gate: usize = drawn(a, seed, chance, run, pass)?;
    let first: usize = a.params[v.seq].pl[CHILDREN][1] as usize;
    let name: u32 = a.pool.add("");
    a.params[v.seq].add_plug(CHILDREN, v.hold_slot - first + 1, Plug { a: gate as u32, b: name, extra: Vec::new() })
}

pub(super) fn apply(es: &[Entry], n: &Names, st: &mut State, at_idx: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: &str| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at_idx).at_card(CARD.id);
    let base: f32 = param_f32(&CARD, values, "proactive_base_frames", at_idx)?;
    let random: f32 = param_f32(&CARD, values, "proactive_random_frames", at_idx)?;
    let feint_chance: i32 = param_s32(&CARD, values, "feint_chance", at_idx)?;
    let wind_at: i32 = param_s32(&CARD, values, "at", at_idx)?;
    let hold: i32 = param_s32(&CARD, values, "hold", at_idx)?;
    let slow: f32 = param_f32(&CARD, values, "slow_rate", at_idx)?;
    let double_chance: i32 = param_s32(&CARD, values, "double_chance", at_idx)?;
    let gap: i32 = param_s32(&CARD, values, "double_gap", at_idx)?;
    let recovery: f32 = param_f32(&CARD, values, "recovery_frames", at_idx)?;
    if (base != 0.0 && !(60.0..=1200.0).contains(&base)) || !(0.0..=600.0).contains(&random) {
        return Err(refuse("Use 0 or 60 to 1200 frames between unprovoked shots and 0 to 600 random frames").into());
    }
    if !(0..=100).contains(&feint_chance) || !(0..=100).contains(&double_chance) {
        return Err(refuse("Use 0 to 100 percent for both chances").into());
    }
    if !(1..=3).contains(&wind_at) || !(MIN_TELL..=90).contains(&hold) || !(0.01..=0.9).contains(&slow) {
        return Err(refuse("Use hold start 1 to 3, hold length 22 to 90 and slow rate 0.01 to 0.9").into());
    }
    if wind_at as f32 + RATE_LAG + hold as f32 * slow > RELEASE_FRAME {
        return Err(refuse("The hold runs past frame 5 where the orb leaves: use a shorter hold or a lower slow rate").into());
    }
    if !(MIN_TELL..=90).contains(&gap) || !(1.0..=240.0).contains(&recovery) {
        return Err(refuse("Use 22 to 90 frames before the second shot and 1 to 240 recovery frames").into());
    }
    let brain: String = own_brain(&CARD, es, n, st, at_idx)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&brain).ok_or(E::Format("anubis_volley: brain missing"))?;
    let v: Volley = find_volley(a)?;
    let seed: String = format!("{} volley", n.enemy);
    if base > 0.0 {
        add_proactive(a, &format!("{seed} proactive"), &v, base, random)?;
    }
    if feint_chance > 0 {
        add_feint(a, &format!("{seed} feint"), &v, feint_chance, wind_at, hold, slow)?;
    }
    if double_chance > 0 {
        add_second(a, &format!("{seed} second"), &v, double_chance, gap, recovery)?;
    }
    Ok(())
}

struct Rite {
    fire: usize,
    release: usize,
    finish: usize,
    battle: usize,
    hover: usize,
    clears: Vec<usize>,
    center: usize,
}

struct Mirror {
    chance: i32,
    min_dist: f32,
    charge: f32,
    recovery: f32,
}

struct Eye {
    chance: i32,
    charge: f32,
    sweep: f32,
    recovery: f32,
}

fn find_rite(a: &Ainb) -> Res<Rite> {
    Ok(Rite {
        fire: first(plays(a, FIRE), FIRE)?,
        release: first(waits_on(a, TRIGGER_EVENT), TRIGGER_EVENT)?,
        finish: first(waits_on(a, FINISHED), FINISHED)?,
        battle: first(plays(a, BATTLE_POSE), BATTLE_POSE)?,
        hover: first(plays(a, HOVER_POSE), HOVER_POSE)?,
        clears: vec![first(setters(a, REQUEST, false), REQUEST)?, first(setters(a, REMAIN, false), REMAIN)?],
        center: only(a.find_els(CENTER), CENTER)?,
    })
}

fn clear_flags(a: &mut Ainb, seed: &str, r: &Rite) -> Res<Vec<usize>> {
    r.clears.iter().enumerate().map(|(i, &c)| a.twin(c, &format!("{seed} clear {i}"))).collect()
}

fn opening(a: &mut Ainb, seed: &str, r: &Rite, frames: f32) -> Res<usize> {
    let timer: usize = a.add_node(&busy_counter(&format!("{seed} opening timer"), frames))?;
    let hover: usize = a.twin(r.hover, &format!("{seed} opening pose"))?;
    a.add_node(&timed(&format!("{seed} opening"), &[timer, hover]))
}

fn rite_state(a: &mut Ainb, seed: &str, r: &Rite, steps: &[usize], stop: &[usize]) -> Res<usize> {
    let enter: usize = a.twin(r.battle, &format!("{seed} pose"))?;
    let mut run: Vec<usize> = steps.to_vec();
    run.extend(clear_flags(a, &format!("{seed} end"), r)?);
    let update: usize = a.add_node(&steps_of(&format!("{seed} steps"), &run))?;
    let mut end: Vec<usize> = clear_flags(a, &format!("{seed} leave"), r)?;
    end.extend_from_slice(stop);
    let leave: usize = a.add_node(&timed(&format!("{seed} leave"), &end))?;
    a.add_node(&Spec::composite(STATE, seed).prop(0, "ChildStateSyncPolicy", s32_le(0)).kid(enter, "Enter").kid(update, "Update").kid(leave, "Leave"))
}

fn split(a: &mut Ainb, seed: &str, from: usize, out: &str) -> Res<usize> {
    let n: usize = a.add_node(&query("QueryMathVector3fGetElements", seed).prop(1, "OutputOnlyOnEnter", flag(false)).idle(VEC3, "Vector", vec![0; 12]).spare(2, "f32_X").spare(2, "f32_Y").spare(2, "f32_Z"))?;
    a.feed(n, VEC3, "Vector", from, out)?;
    Ok(n)
}

fn above_center(a: &mut Ainb, seed: &str, r: &Rite, link: usize) -> Res<usize> {
    let center: usize = split(a, &format!("{seed} center parts"), r.center, CENTER_POS)?;
    let feet: usize = split(a, &format!("{seed} target parts"), link, LINK_POS)?;
    let floor: usize = a.add_node(
        &Spec::query("QueryMathMakeVector3fFromXYZ", &format!("{seed} floor"))
            .idle(2, "X", f32_le(0.0))
            .idle(2, "Y", f32_le(0.0))
            .idle(2, "Z", f32_le(0.0))
            .spare(VEC3, "Vector3f"),
    )?;
    a.feed(floor, 2, "X", center, "f32_X")?;
    a.feed(floor, 2, "Y", feet, "f32_Y")?;
    a.feed(floor, 2, "Z", center, "f32_Z")?;
    let spot: usize = a.add_node(
        &Spec::query("QueryMathAddVector3f", &format!("{seed} spot"))
            .idle(VEC3, "InputA", vec![0; 12])
            .constant(VEC3, "InputB", gohma::xyz(0.0, THUNDER_HEIGHT, 0.0))
            .out(VEC3, "Result"),
    )?;
    a.feed(spot, VEC3, "InputA", floor, "Vector3f")?;
    Ok(spot)
}

fn prepare_thunder(a: &mut Ainb, seed: &str, slot: &[u8], spot: usize) -> Res<usize> {
    let world: Vec<u8> = gohma::key(a, "");
    let n: usize = a.add_node(
        &Spec::node(PREPARE_AT_TARGET, seed)
            .prop(1, "IsSuccessOnPrepare", flag(true))
            .idle(0, "ShootedIndex", s32_le(-1))
            .idle(0, "TargetSlot", s32_le(0))
            .idle(1, "IsEnabledAttention", flag(false))
            .idle(1, "IsSetParentChildDependency", flag(true))
            .idle(2, "PrepareScale", f32_le(-1.0))
            .constant(3, "ActorName", slot.to_vec())
            .constant(3, "TrackBoneName", world)
            .idle(VEC3, "PreparePos", vec![0; 12])
            .idle_ptr("OverwriteParam", OVERWRITE)
            .idle_ptr("PrepareRot", MAT33)
            .spare(0, "ShootableIndex"),
    )?;
    a.feed(n, VEC3, "PreparePos", spot, "Result")?;
    Ok(n)
}

fn sleep_unfired_thunder(a: &mut Ainb, seed: &str, slot: &[u8]) -> Res<usize> {
    let held: usize = a.add_node(&Spec::query(HAS_PREPARED, &format!("{seed} held")).out(1, "HasPreparedActor").spare_ptr("ActorNameHash", U32_PTR))?;
    let named: usize = gohma::sleep_beam(a, &format!("{seed} named"), slot)?;
    let rest: usize = a.add_node(&Spec::node(SLEEP_PREPARED, &format!("{seed} prepared")).prop(1, "ExecuteEveryFrame", flag(false)))?;
    let sleep: usize = a.add_node(&hook::both(&format!("{seed} sleep"), named, rest))?;
    let none: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} none")))?;
    a.add_node(&hook::switch(seed, held, sleep, none))
}

fn add_mirror(a: &mut Ainb, seed: &str, r: &Rite, m: &Mirror, next: usize) -> Res<usize> {
    let link: usize = live_target(a, &format!("{seed} target"))?;
    a.set_prop_bool(link, "OutputOnlyOnEnter", true)?;
    let slot: Vec<u8> = gohma::key(a, THUNDER_SLOT);
    let spot: usize = above_center(a, seed, r, link)?;
    let prepare: usize = prepare_thunder(a, &format!("{seed} prepare"), &slot, spot)?;
    let hold: usize = gohma::hold_start(a, &format!("{seed} hold"), &slot, spot, "Result")?;
    let wait: usize = a.add_node(&busy_counter(&format!("{seed} charge timer"), m.charge))?;
    let fire: usize = a.twin(r.fire, &format!("{seed} fire"))?;
    let release: usize = a.twin(r.release, &format!("{seed} release"))?;
    a.set_prop_s32(release, "FalseResult", BUSY)?;
    let cue: usize = a.add_node(&steps_of(&format!("{seed} cue"), &[wait, fire, release]))?;
    let charge: usize = a.add_node(&timed(&format!("{seed} charge"), &[cue, prepare, hold]))?;
    let shoot: usize = gohma::shoot_beam(a, &format!("{seed} shoot"), &slot)?;
    let velocity: usize = a.find_in(shoot, VEC3, "InitVel").ok_or(E::Format("anubis_rites: the shot has no InitVel"))?;
    a.set_in_val(VEC3, velocity, &gohma::xyz(0.0, THUNDER_SPEED, 0.0))?;
    a.set_in_flags(VEC3, velocity, CONST)?;
    let finish: usize = a.twin(r.finish, &format!("{seed} finish"))?;
    let rest: usize = opening(a, seed, r, m.recovery)?;
    let stop: usize = sleep_unfired_thunder(a, &format!("{seed} stop"), &slot)?;
    let state: usize = rite_state(a, seed, r, &[charge, shoot, finish, rest], &[stop])?;

    let gap: usize = toward(a, &format!("{seed} gap"), true, (link, LINK_POS), (r.center, CENTER_POS))?;
    let far: usize = a.add_node(&Spec::query("QueryMathLessOrEqualF32", &format!("{seed} far")).constant(2, "F32", f32_le(m.min_dist)).idle(2, "F32Base", f32_le(0.0)).out(1, "Bool"))?;
    a.feed(far, 2, "F32Base", gap, "TargetDistance")?;
    let roll: usize = a.add_node(&build_draw(&format!("{seed} roll"), m.chance))?;
    let when: usize = a.add_node(&Spec::query("QueryLogicalConjunction", &format!("{seed} when")).linked(1, "ValueA", roll, 0).linked(1, "ValueB", far, 0).out(1, "Result"))?;
    gated(a, seed, when, state, next)
}

fn add_eye(a: &mut Ainb, seed: &str, r: &Rite, e: &Eye, next: usize) -> Res<usize> {
    let slot: Vec<u8> = gohma::key(a, EYE_SLOT);
    let world: Vec<u8> = gohma::key(a, "");
    let bone: Vec<u8> = gohma::key(a, EYE_BONE);
    let (origin, aim): (usize, usize) = gohma::aim_from_bone(a, seed, bone)?;
    let prepare: usize = gohma::prepare_beam(a, &format!("{seed} prepare"), &slot, &world, origin, aim)?;
    let wait: usize = a.add_node(&busy_counter(&format!("{seed} charge timer"), e.charge))?;
    let glow: usize = fx::cue(a, &format!("{seed} glow"), EYE_GLOW)?;
    let track: usize = gohma::hold_start(a, &format!("{seed} charge origin"), &slot, origin, "Translation")?;
    let charge: usize = a.add_node(&timed(&format!("{seed} charge"), &[wait, glow, prepare, track]))?;
    let shoot: usize = gohma::shoot_beam(a, &format!("{seed} shoot"), &slot)?;
    let burn: usize = a.add_node(&busy_counter(&format!("{seed} sweep timer"), e.sweep))?;
    let follow: usize = gohma::hold_start(a, &format!("{seed} sweep origin"), &slot, origin, "Translation")?;
    let sweep: usize = a.add_node(&timed(&format!("{seed} sweep"), &[burn, follow]))?;
    let mut ends: Vec<usize> = Vec::new();
    for step in ["end", "leave"] {
        ends.push(gohma::sleep_beam(a, &format!("{seed} {step} sleep"), &slot)?);
        ends.push(fx::fade(a, &format!("{seed} {step} dim"), EYE_GLOW)?);
    }
    let rest: usize = opening(a, seed, r, e.recovery)?;
    let state: usize = rite_state(a, seed, r, &[charge, shoot, sweep, ends[0], ends[1], rest], &ends[2..])?;
    drawn(a, seed, e.chance, state, next)
}

pub(super) fn apply_rites(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: &str| Refusal::new(Kind::BadValue, format!("{}: {why}", n.enemy)).at_change(at).at_card(RITES.id);
    let mirror: Mirror = Mirror {
        chance: param_s32(&RITES, values, "mirror_chance", at)?,
        min_dist: param_f32(&RITES, values, "mirror_min_dist", at)?,
        charge: param_f32(&RITES, values, "mirror_charge_frames", at)?,
        recovery: param_f32(&RITES, values, "mirror_recovery_frames", at)?,
    };
    let eye: Eye = Eye {
        chance: param_s32(&RITES, values, "eye_chance", at)?,
        charge: param_f32(&RITES, values, "eye_charge_frames", at)?,
        sweep: param_f32(&RITES, values, "eye_sweep_frames", at)?,
        recovery: param_f32(&RITES, values, "eye_recovery_frames", at)?,
    };
    if !(0..=100).contains(&mirror.chance) || !(0..=100).contains(&eye.chance) {
        return Err(refuse("Use 0 to 100 percent for both chances").into());
    }
    if !(0.0..=20.0).contains(&mirror.min_dist) {
        return Err(refuse("Use 0 to 20 metres for the Shattered Mirror distance").into());
    }
    let tell: std::ops::RangeInclusive<f32> = MIN_TELL as f32..=120.0;
    if !tell.contains(&mirror.charge) || !tell.contains(&eye.charge) {
        return Err(refuse("Use 22 to 120 frames for both charges").into());
    }
    if !(24.0..=150.0).contains(&eye.sweep) {
        return Err(refuse("Use 24 to 150 frames for the Eye of Judgement sweep").into());
    }
    if !(12.0..=180.0).contains(&mirror.recovery) || !(12.0..=180.0).contains(&eye.recovery) {
        return Err(refuse("Use 12 to 180 frames for both openings").into());
    }
    if mirror.chance == 0 && eye.chance == 0 {
        return Ok(());
    }
    if mirror.chance > 0 {
        append_shooter_slot(&RITES, es, rf, n, st, at, THUNDER_DONOR, THUNDER, THUNDER, Some(THUNDER_SLOT))?;
    }
    if eye.chance > 0 {
        let beam: String = derived_projectile_name(gohma::BEAM_BASE, &n.enemy, "");
        let convert: Conversion = Conversion { damage: EYE_DAMAGE, spare_enemies: true, ..Conversion::default() };
        clone_projectile(&RITES, rf, st, at, gohma::BEAM_BASE, &beam, EYE_RANGE, 1.0, 1.0, EYE_DAMAGE, &convert)?;
        let pack: &mut super::super::ExtraPack = st.extra_packs.iter_mut().find(|p| p.actor == beam).ok_or(E::Format("anubis_rites: the beam pack is missing"))?;
        gohma::sweep(&mut pack.entries, &beam, eye.sweep)?;
        append_shooter_slot(&RITES, es, rf, n, st, at, gohma::BEAMOS_BASE, gohma::BEAM_BASE, &beam, Some(EYE_SLOT))?;
    }
    let brain: String = own_brain(&RITES, es, n, st, at)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&brain).ok_or(E::Format("anubis_rites: brain missing"))?;
    let r: Rite = find_rite(a)?;
    let gate: usize = only(a.find_els(DISPATCH), DISPATCH)?;
    let volley: usize = only(kids(a, gate), "attack under the dispatch")?;
    let (_, slot): (usize, usize) = a.parent_of(volley)?;
    let mut next: usize = volley;
    if eye.chance > 0 {
        next = add_eye(a, &format!("{} rites eye", n.enemy), &r, &eye, next)?;
    }
    if mirror.chance > 0 {
        next = add_mirror(a, &format!("{} rites mirror", n.enemy), &r, &mirror, next)?;
    }
    a.params[gate].plugs[slot].a = next as u32;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{parse, Change, Layers, Recipe};

    const PLACED: &str = include_str!("../../../../../../data/behaviors/Enemy_Anubis.json");
    const CLONE: &str = include_str!("../../../../../../data/behaviors/Enemy_C_Anubis.json");
    const BRAIN: &str = "AI/Enemy_Anubis.root.ainb";
    const ORB: &str = "Work/Actor/Enemy_Anubis_MagicField.engine__actor__ActorParam.gyml";
    const BEAM: &str = "BeamosBeam_Enemy_Anubis_Ootrr";
    const EVENTS: &str = "AnimationEvent/AsNode/Enemy_Anubis.root.baev.zs";

    fn romfs() -> Option<Romfs> {
        let dir: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if dir.is_dir() { Romfs::open(&dir).ok() } else { None }
    }

    fn pack(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Anubis")).unwrap()).unwrap()
    }

    fn vanilla(es: &[Entry]) -> Ainb {
        Ainb::parse(&find_entry(es, BRAIN).unwrap().data).unwrap()
    }

    fn built(es: &[Entry], rf: &mut Romfs, raw: &str, on: bool) -> Applied {
        let r: Recipe = Layers::enhanced(on).resolve(&parse(raw).unwrap()).unwrap();
        apply_recipe(es, &r, rf).unwrap()
    }
    fn brain_of(ap: &Applied) -> Ainb {
        let path: &String = ap.own.iter().find(|p| p.ends_with(".root.ainb")).unwrap();
        Ainb::parse(&find_entry(&ap.entries, path).unwrap().data).unwrap()
    }

    fn audit_all(ap: &Applied) {
        for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
            let found: Vec<String> = audit(&Ainb::parse(&e.data).unwrap());
            assert!(found.is_empty(), "{}: {found:?}", e.name);
        }
    }

    fn set_of(mut v: Vec<u16>) -> Vec<u16> {
        v.sort_unstable();
        v.dedup();
        v
    }

    fn check_moves(a: &Ainb, first_new: usize) {
        for i in first_new..a.els.len() {
            assert_eq!(set_of(a.queries_listed(i)), set_of(a.queries_read(i)), "element {i} query list");
            if a.query_pos(i).is_none() {
                assert!(a.parent_of(i).is_ok(), "element {i} {} is not placed once", a.el_name(i));
            }
        }
        for name in [SHOOT, PREPARE] {
            assert_eq!(for_slot(a, name, ORB).len(), 2, "{name}");
        }
        let shoots: Vec<usize> = for_slot(a, SHOOT, ORB);
        let read = |i: usize| -> Vec<(String, String, i16, u32, Vec<u8>)> {
            a.slots(i)[1].iter().map(|s| (s.name.to_string(), s.class.to_string(), s.src, s.flags, s.val.clone())).collect()
        };
        assert_eq!(read(shoots[0]), read(shoots[1]), "the second shot must aim and spawn like the first");
        let sources: Vec<usize> = a.slots(shoots[0])[1].iter().filter_map(|s| usize::try_from(s.src).ok()).collect();
        let names: Vec<&str> = sources.iter().map(|&s| a.el_name(s)).collect();
        assert_eq!(names, ["QueryMathCalcDirAndDistToTarget", "QueryBlackboardOverwriteParamAddBool"]);
        for src in sources {
            let readers: Vec<usize> = a.params[src].group(0).iter().map(|p| p.a as usize).collect();
            assert!(shoots.iter().all(|s| readers.contains(s)), "{} does not list both shots", a.el_name(src));
        }

        let rates: Vec<usize> = a.find_els("ExecuteSetASRate");
        assert_eq!(rates.len(), 1);
        assert_eq!(a.prop_bool(rates[0], "IsUndoOnLeave"), Some(true));
        assert_eq!(a.find_els("QueryGenericGetRandomBool").len(), 4);

        let arms: Vec<usize> = setters(a, REMAIN, true);
        assert_eq!(arms.len(), 3);
        let looped: usize = arms
            .iter()
            .filter(|&&i| {
                let (p, _): (usize, usize) = a.parent_of(i).unwrap();
                a.prop_bool(p, "IsLoop") == Some(true) && a.prop_f32(kids(a, p)[0], "RandomTimeMax") == Some(120.0)
            })
            .count();
        assert_eq!(looped, 1);

        let (volley, _): (usize, usize) = a.parent_of(shoots[0]).unwrap();
        let steps: Vec<usize> = kids(a, volley);
        assert_eq!(steps.len(), 9);
        assert_eq!(a.prop_bool(volley, "IsLoop"), Some(false));
        let (second, _): (usize, usize) = a.parent_of(shoots[1]).unwrap();
        assert_eq!(a.prop_bool(second, "IsLoop"), Some(false));
        assert_eq!(a.parent_of(second).unwrap().0, steps[7], "the second shot sits between the hold wait and the vanilla exit");
        let tail: Vec<usize> = kids(a, second);
        assert_eq!(tail.len(), 8);
        assert_eq!(in_bool(a, tail[3], "Bool"), Some(false));
        assert_eq!(in_bool(a, tail[4], "Bool"), Some(false));
        assert_eq!(a.prop_s32(tail[5], "TrueResult"), Some(BUSY));
        assert_eq!(a.prop_s32(tail[6], "FalseResult"), Some(BUSY));
        assert_eq!(a.prop_s32(tail[7], "ResultBeforeFinish"), Some(BUSY));
        assert_eq!(a.prop_f32(tail[7], "BaseFrameTime"), Some(42.0));
        let raw: Vec<u8> = a.write().unwrap();
        assert_eq!(Ainb::parse(&raw).unwrap().write().unwrap(), raw);
    }

    fn for_slot(a: &Ainb, node: &str, slot: &str) -> Vec<usize> {
        a.find_els(node).into_iter().filter(|&i| a.in_str(i, "ActorName") == Some(slot)).collect()
    }

    fn named(a: &Ainb, i: usize, child: &str) -> usize {
        a.params[i].group(CHILDREN).iter().find(|p| a.pool.get(p.b) == Some(child)).unwrap().a as usize
    }

    fn source(a: &Ainb, i: usize, k: usize, name: &str) -> usize {
        usize::try_from(a.input(k, a.find_in(i, k, name).unwrap()).unwrap().src).unwrap()
    }

    fn below(a: &Ainb, i: usize) -> Vec<usize> {
        let mut out: Vec<usize> = vec![i];
        let mut at: usize = 0;
        while at < out.len() {
            out.extend(kids(a, out[at]));
            at += 1;
        }
        out
    }

    fn clears_both(a: &Ainb, i: usize) -> bool {
        let all: Vec<usize> = below(a, i);
        [REQUEST, REMAIN].iter().all(|key| setters(a, key, false).iter().any(|s| all.contains(s)))
    }

    fn state_of(a: &Ainb, slot: &str) -> usize {
        let [shoot] = for_slot(a, SHOOT, slot)[..] else { panic!("{slot} is not shot once") };
        let (update, _): (usize, usize) = a.parent_of(shoot).unwrap();
        let (state, _): (usize, usize) = a.parent_of(update).unwrap();
        assert_eq!(a.el_type(state), STATE);
        assert_eq!(named(a, state, "Update"), update);
        assert_eq!(a.prop_str(named(a, state, "Enter"), "ASCommand"), Some(BATTLE_POSE));
        assert!(clears_both(a, update) && clears_both(a, named(a, state, "Leave")), "{slot} leaves an attack flag set");
        state
    }

    fn frames_in(a: &Ainb, i: usize) -> Vec<f32> {
        below(a, i).into_iter().filter_map(|j| a.prop_f32(j, "BaseFrameTime")).collect()
    }

    fn check_mirror(a: &Ainb) {
        let state: usize = state_of(a, THUNDER_SLOT);
        let update: usize = named(a, state, "Update");
        assert_eq!(frames_in(a, update), [60.0, 48.0]);
        let shoot: usize = for_slot(a, SHOOT, THUNDER_SLOT)[0];
        assert_eq!(a.input(VEC3, a.find_in(shoot, VEC3, "InitVel").unwrap()).unwrap().val, gohma::xyz(0.0, -8.0, 0.0));
        let steps: Vec<usize> = kids(a, update);
        let cue: Vec<usize> = kids(a, kids(a, steps[0])[0]);
        assert_eq!(a.prop_str(cue[1], "ASCommand"), Some(FIRE));
        assert_eq!(a.prop_s32(cue[2], "FalseResult"), Some(BUSY));
        assert_eq!(a.prop_s32(source(a, cue[2], BOOL, "Bool"), "ASTriggerEvent"), Some(2));
        assert_eq!(steps[1], shoot);
        assert!(plays(a, HOVER_POSE).iter().any(|i| kids(a, steps[3]).contains(i)));

        let [prepare] = for_slot(a, PREPARE_AT_TARGET, THUNDER_SLOT)[..] else { panic!("the bolt is not prepared once") };
        let raise: usize = source(a, prepare, VEC3, "PreparePos");
        assert_eq!(a.input(VEC3, a.find_in(raise, VEC3, "InputB").unwrap()).unwrap().val, gohma::xyz(0.0, 4.0, 0.0));
        let floor: usize = source(a, raise, VEC3, "InputA");
        let from = |axis: &str| -> &str { a.el_name(source(a, source(a, floor, 2, axis), VEC3, "Vector")) };
        assert_eq!([from("X"), from("Y"), from("Z")], [CENTER, "QueryTargetGetTargetInfoActor", CENTER]);

        let leave: Vec<usize> = below(a, named(a, state, "Leave"));
        let [sleep] = for_slot(a, "OneShotShooterRequestSleep", THUNDER_SLOT)[..] else { panic!("one bolt sleep") };
        assert!(leave.contains(&sleep));
        let (gate, _): (usize, usize) = a.parent_of(a.parent_of(sleep).unwrap().0).unwrap();
        assert_eq!(a.el_name(source(a, gate, BOOL, "Input")), HAS_PREPARED, "a bolt already falling must land");
    }

    fn check_eye(a: &Ainb) {
        let state: usize = state_of(a, EYE_SLOT);
        let update: usize = named(a, state, "Update");
        assert_eq!(frames_in(a, update), [40.0, 72.0, 50.0]);
        let sleeps: Vec<usize> = for_slot(a, "OneShotShooterRequestSleep", EYE_SLOT);
        for end in ["Update", "Leave"] {
            let all: Vec<usize> = below(a, named(a, state, end));
            assert_eq!(sleeps.iter().filter(|s| all.contains(s)).count(), 1, "{end}");
            assert!(a.find_els(fx::FADE).iter().any(|f| all.contains(f)), "{end}");
        }
        let holds: Vec<usize> = a.find_els("ExecuteShooterUpdateShootableActorDataOverrideStartPos").into_iter().filter(|&i| a.in_str(i, "ShootableActorName") == Some(EYE_SLOT)).collect();
        assert_eq!(holds.len(), 2);
        let [prepare] = for_slot(a, PREPARE, EYE_SLOT)[..] else { panic!("the beam is not prepared once") };
        for (i, name) in [(prepare, "PreparePos"), (holds[0], "StartPos"), (holds[1], "StartPos")] {
            let matrix: usize = source(a, source(a, i, VEC3, name), 5, "Matrix34f");
            assert_eq!(a.prop_str(matrix, "BoneName"), Some(EYE_BONE));
        }
        let glow: usize = a.find_els(fx::EMIT)[0];
        assert_eq!(a.in_str(glow, "XLinkKeyName"), Some(EYE_GLOW));
        assert!(below(a, update).contains(&glow));
    }

    fn slots_of(ap: &Applied, enemy: &str) -> Vec<(String, u32)> {
        let y: By = By::parse(&find_entry(&ap.entries, &pk::actor_file(enemy)).unwrap().data).unwrap();
        let path: String = y.root.get("Components").and_then(|c| c.get("ShooterRef")).and_then(Nd::as_str).unwrap().trim_start_matches('?').to_string();
        let shooter: By = By::parse(&find_entry(&ap.entries, &path).unwrap().data).unwrap();
        shooter
            .root
            .get("ShootableActorSettings")
            .and_then(Nd::as_arr)
            .unwrap()
            .iter()
            .map(|s| (s.get("Actor").and_then(Nd::as_str).unwrap().to_string(), super::super::combat::slot_hash(s).unwrap()))
            .collect()
    }

    fn slot(actor: &str, name: &str) -> (String, u32) {
        (pk::work(&pk::actor_file(actor)), if name.is_empty() { 0 } else { murmur3_32(name.as_bytes(), 0) })
    }

    fn check_rites(ap: &Applied, enemy: &str, beam: &str) {
        let a: Ainb = brain_of(ap);
        check_mirror(&a);
        check_eye(&a);
        assert_eq!(slots_of(ap, enemy), [slot("Enemy_Anubis_MagicField", ""), slot(THUNDER, THUNDER_SLOT), slot(beam, EYE_SLOT)]);
        let gate: usize = only(a.find_els(DISPATCH), DISPATCH).unwrap();
        let mirror: usize = kids(&a, gate)[0];
        assert_eq!(named(&a, mirror, "True"), state_of(&a, THUNDER_SLOT));
        let eye: usize = named(&a, mirror, "False");
        assert_eq!(named(&a, eye, "True"), state_of(&a, EYE_SLOT));
        assert_eq!(named(&a, eye, "False"), a.parent_of(for_slot(&a, SHOOT, ORB)[0]).unwrap().0);
        let when: usize = source(&a, mirror, BOOL, "Input");
        let far: usize = source(&a, when, BOOL, "ValueB");
        assert_eq!(a.input(2, a.find_in(far, 2, "F32").unwrap()).unwrap().val, 2.5f32.to_le_bytes());
        assert_eq!(a.el_name(source(&a, far, 2, "F32Base")), "QueryMathCalcDirAndDistToTarget");
        let outs = |i: usize| -> Vec<(usize, String)> { a.slots(i)[2].iter().map(|s| (s.k, s.name.to_string())).collect() };
        let native: usize = a.find_els("QueryMathLessOrEqualF32")[0];
        assert_ne!(native, far);
        assert_eq!(outs(native), [(BOOL, "Bool".to_string())]);
        for i in 0..a.els.len() {
            let same: Vec<usize> = a.find_els(a.el_name(i));
            if a.el_type(i) == 0 {
                assert_eq!(outs(i), outs(same[0]), "element {i} {} names its outputs unlike the first one", a.el_name(i));
            }
        }
        for g in [mirror, eye] {
            assert_eq!(a.prop_bool(g, "IsNoSelectWhenChildBusy"), Some(true));
        }
        for pack in &ap.extra_packs {
            for e in pack.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
                assert!(audit(&Ainb::parse(&e.data).unwrap()).is_empty(), "{}", e.name);
            }
        }
    }

    fn rites_with(values: &[(&str, J)]) -> Recipe {
        let mut r: Recipe = parse(PLACED).unwrap();
        r.enhanced = Vec::new();
        r.changes = vec![Change::Behavior {
            id: "r".to_string(),
            card: RITES.id.to_string(),
            values: values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        }];
        r
    }

    #[test]
    fn feat_anubis_rites_isolate_each_move_and_zero_leaves_the_volley_untouched() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let mut with = |mirror: i64, eye: i64| -> Applied { apply_recipe(&es, &rites_with(&[("mirror_chance", J::Int(mirror)), ("eye_chance", J::Int(eye))]), &mut rf).unwrap() };
        let none: Applied = with(0, 0);
        assert!(none.extra_packs.is_empty());
        for e in &es {
            assert_eq!(find_entry(&none.entries, &e.name).unwrap().data, e.data, "{} changed with both moves off", e.name);
        }
        let orb: (String, u32) = slot("Enemy_Anubis_MagicField", "");
        let volley: usize = kids(&vanilla(&es), only(vanilla(&es).find_els(DISPATCH), DISPATCH).unwrap())[0];

        let mirror: Applied = with(100, 0);
        audit_all(&mirror);
        let a: Ainb = brain_of(&mirror);
        check_mirror(&a);
        assert!(for_slot(&a, SHOOT, EYE_SLOT).is_empty() && mirror.extra_packs.is_empty());
        assert_eq!(slots_of(&mirror, "Enemy_Anubis"), [orb.clone(), slot(THUNDER, THUNDER_SLOT)]);
        let top: usize = kids(&a, only(a.find_els(DISPATCH), DISPATCH).unwrap())[0];
        assert_eq!(named(&a, top, "False"), volley, "too close falls back to the volley");

        let eye: Applied = with(0, 100);
        audit_all(&eye);
        let a: Ainb = brain_of(&eye);
        check_eye(&a);
        assert!(for_slot(&a, SHOOT, THUNDER_SLOT).is_empty());
        assert_eq!(slots_of(&eye, "Enemy_Anubis"), [orb, slot(BEAM, EYE_SLOT)]);
        let top: usize = kids(&a, only(a.find_els(DISPATCH), DISPATCH).unwrap())[0];
        let roll: usize = source(&a, top, BOOL, "Input");
        assert_eq!(a.input(2, a.find_in(roll, 2, "TrueProbability").unwrap()).unwrap().val, 1.0f32.to_le_bytes());
        assert_eq!(a.input(2, a.find_in(roll, 2, "FalseProbability").unwrap()).unwrap().val, 0.0f32.to_le_bytes());
    }

    #[test]
    fn feat_anubis_rites_refuse_values_out_of_range() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        for (key, low, high) in [
            ("mirror_chance", -1.0, 101.0),
            ("mirror_min_dist", -0.1, 20.1),
            ("mirror_charge_frames", 21.0, 121.0),
            ("mirror_recovery_frames", 11.0, 181.0),
            ("eye_chance", -1.0, 101.0),
            ("eye_charge_frames", 21.0, 121.0),
            ("eye_sweep_frames", 23.0, 151.0),
            ("eye_recovery_frames", 11.0, 181.0),
        ] {
            for bad in [low, high] {
                let v: J = if key.ends_with("chance") { J::Int(bad as i64) } else { J::Num(bad) };
                assert!(matches!(apply_recipe(&es, &rites_with(&[(key, v)]), &mut rf), Err(Fail::Refused(_))), "{key} {bad}");
            }
        }
        let mut twice: Recipe = rites_with(&[]);
        let mut second: Recipe = rites_with(&[]);
        if let Change::Behavior { id, .. } = &mut second.changes[0] {
            *id = "r2".to_string();
        }
        twice.changes.extend(second.changes);
        let Err(Fail::Refused(why)) = apply_recipe(&es, &twice, &mut rf) else { panic!("a slot name was added twice") };
        assert!(why.to_string().contains("already has a shooter slot named Thunder"), "{why}");
    }

    #[test]
    fn feat_anubis_beam_is_staged_and_only_reaches_what_enemy_attacks_reach() {
        let Some(mut rf) = romfs() else { return };
        let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let r: Recipe = Layers::enhanced(true).resolve(&parse(PLACED).unwrap()).unwrap();
        let (made, _): (pk::Made, Vec<Note>) = crate::fight::apply::stage_many(&mut rf, &|_| None, &rst, &[&r]).unwrap();
        let beam: &str = BEAM;
        let out = |path: &str| -> &crate::staging::Out { made.outs.iter().find(|o| o.path == path).unwrap() };
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out(&pk::pack_of(beam)).z).unwrap()).unwrap();
        let own: Vec<&Entry> = es.iter().filter(|e| e.name.contains(beam)).collect();
        assert!(own.len() >= 10, "{}", own.len());
        for path in own.iter().map(|e| e.name.clone()).chain([pk::pack_of(beam)]) {
            assert!(made.sizes.iter().any(|(p, size)| *p == path && *size > 0), "{path} has no size row");
        }
        for (dir, field, want) in [("Phive/RigidBodySensorParam/", "LayerSensor", "EnemyAttack"), ("Phive/ContactCollectionSensorParam/", "LayerHitMask", "EnemyAttackReceipt")] {
            let file: &&Entry = own.iter().find(|e| e.name.starts_with(dir)).unwrap();
            assert_eq!(By::parse(&file.data).unwrap().root.get(field).and_then(Nd::as_str), Some(want));
        }
        let set: &&Entry = own.iter().find(|e| e.name.starts_with("Phive/ControllerSetParam/")).unwrap();
        let sensors: By = By::parse(&set.data).unwrap();
        for list in ["RigidBodySensorNamePathAry", "CColSensorNamePathAry"] {
            let path: &str = sensors.root.get(list).and_then(Nd::as_arr).unwrap()[0].get("FilePath").and_then(Nd::as_str).unwrap();
            let file: String = super::super::super::resolve_ref(path).unwrap();
            assert!(own.iter().any(|e| e.name == file), "{file}");
        }
        let was: By = By::parse(&rf.read_zs(crate::pickup_pack::rows::ACTOR_INFO).unwrap()).unwrap();
        let info: By = By::parse(&rf.zs.decompress(&out(crate::pickup_pack::rows::ACTOR_INFO).z).unwrap()).unwrap();
        let heap = |y: &By, actor: &str| -> i32 { crate::pickup_pack::rows::own_heap(y, actor).unwrap() };
        assert!(heap(&info, beam) > heap(&was, "BeamosBeam"));
        assert!(heap(&info, "Enemy_Anubis") >= heap(&was, "Enemy_Anubis") + CARD.heap_extra + RITES.heap_extra);
    }

    #[test]
    fn feat_anubis_glow_key_is_a_top_level_effect_of_the_enemy() {
        let Some(mut rf) = romfs() else { return };
        let link: crate::difficulty::elink::Link = crate::difficulty::elink::Link::parse(&rf.read_zs(crate::difficulty::elink::FILE).unwrap()).unwrap();
        assert!(link.user("Enemy_Anubis").and_then(|u| link.find_key(u, EYE_GLOW)).is_some());
    }

    #[test]
    fn feat_anubis_in_place_moves_audit_clean_and_are_absent_when_enhanced_is_off() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let off: Applied = built(&es, &mut rf, PLACED, false);
        assert_eq!(off.heap_extra, 0);
        for e in &es {
            assert_eq!(find_entry(&off.entries, &e.name).unwrap().data, e.data, "{} changed with Enhanced off", e.name);
        }
        let on: Applied = built(&es, &mut rf, PLACED, true);
        assert_eq!(on.heap_extra, CARD.heap_extra + RITES.heap_extra);
        audit_all(&on);
        check_moves(&brain_of(&on), vanilla(&es).els.len());
        check_rites(&on, "Enemy_Anubis", BEAM);
    }

    #[test]
    fn feat_anubis_clone_inherits_the_moves_beside_home_symmetry() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let plain: Applied = built(&es, &mut rf, CLONE, false);
        let mut bare: Recipe = parse(CLONE).unwrap();
        bare.enhanced = Vec::new();
        let same: Applied = apply_recipe(&es, &bare, &mut rf).unwrap();
        assert_eq!(plain.entries.len(), same.entries.len());
        for e in &same.entries {
            assert_eq!(find_entry(&plain.entries, &e.name).unwrap().data, e.data, "{} changed with Enhanced off", e.name);
        }
        assert!(plain.extra_packs.is_empty());
        let off: Ainb = brain_of(&plain);
        assert_eq!(off.find_els(SHOOT).len(), 1);
        let on: Applied = built(&es, &mut rf, CLONE, true);
        audit_all(&on);
        let a: Ainb = brain_of(&on);
        check_moves(&a, off.els.len());
        check_rites(&on, "Enemy_C_Anubis", "BeamosBeam_Enemy_C_Anubis");
        let home: usize = a.find_els("QueryActorGetReferenceLinkDstActorInfo").into_iter().filter(|&i| a.in_str(i, "LinkName") == Some("HomePos")).count();
        assert_eq!(home, 1);
        for e in &es {
            assert_eq!(find_entry(&on.entries, &e.name).unwrap().data, e.data, "the clone changed vanilla {}", e.name);
        }
    }
    #[test]
    fn feat_anubis_volley_refuses_unfair_values_and_zero_turns_each_move_off() {
        let Some(mut rf) = romfs() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let mk = |values: Vec<(&str, J)>| -> Recipe {
            let mut r: Recipe = parse(PLACED).unwrap();
            r.enhanced = Vec::new();
            r.changes = vec![Change::Behavior {
                id: "v".to_string(),
                card: CARD.id.to_string(),
                values: values.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            }];
            r
        };
        for bad in [
            vec![("proactive_base_frames", J::Int(30))],
            vec![("proactive_random_frames", J::Int(601))],
            vec![("feint_chance", J::Int(101))],
            vec![("double_chance", J::Int(-1))],
            vec![("at", J::Int(8))],
            vec![("hold", J::Int(21))],
            vec![("slow_rate", J::Num(0.15))],
            vec![("double_gap", J::Int(6))],
            vec![("recovery_frames", J::Int(0))],
        ] {
            assert!(matches!(apply_recipe(&es, &mk(bad.clone()), &mut rf), Err(Fail::Refused(_))), "{bad:?}");
        }
        let none: Vec<(&str, J)> = vec![("proactive_base_frames", J::Int(0)), ("feint_chance", J::Int(0)), ("double_chance", J::Int(0))];
        let a: Ainb = brain_of(&apply_recipe(&es, &mk(none), &mut rf).unwrap());
        assert_eq!(a.els.len(), vanilla(&es).els.len());
    }

    #[test]
    fn feat_anubis_release_frame_matches_the_fire_animation_event() {
        let Some(mut rf) = romfs() else { return };
        let b: Vec<u8> = rf.read_zs(EVENTS).unwrap();
        let word = |o: usize| -> usize { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize };
        let name: usize = b.windows(9).position(|w| w == b"ObjThrow\0").unwrap();
        let rows: Vec<usize> = (0..b.len() - 0x30).step_by(8).filter(|&o| word(o) == name && word(o + 0x2c) == 2).collect();
        assert_eq!(rows.len(), 1);
        let at: f32 = f32::from_bits(word(word(rows[0] + 8) + 0x10) as u32);
        assert_eq!(at, RELEASE_FRAME);
    }
}
