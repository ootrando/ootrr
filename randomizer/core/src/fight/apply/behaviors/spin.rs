use std::f32::consts::TAU;

use super::*;
use crate::ainb::build::{Spec, QUERY};

const VFR_COUNTER: &str = "QueryVFRCounterF32Input";
const LERP_F32: &str = "QueryMathLerpF32";
const MAKE_VEC3: &str = "QueryMathMakeVector3fFromXYZ";
const SET_ANG_VEL: &str = "ExecutePhysicsCctSetAngularVelocityMps";
const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
const SET_VERB: &str = "ExecuteBSASetActionVerb";
const GEN_COUNTER: &str = "ExecuteGenericCounter";
const PAUSE_COUNTER: &str = "ExecutePauseCounter";
const MUL_VEC3: &str = "QueryMathMulF32AndVector3f";
const DIV_F32: &str = "QueryMathDivF32";
const WAIT_VERB: i32 = 40;
const F32_KIND: usize = 2;
const VEC3_KIND: usize = 4;
const STOP_FRAMES: f32 = 12.0;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "spin_attack",
    name: "Spin Attack",
    summary: "Three-phase 360-degree spin attack: spin-up tell, constant-speed spinning attack, and spin-down cooldown.",
    params: &[
        ParamDef { key: "trigger", title: "Trigger action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "Action command that starts the spin attack." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("SpinAttack"), tried: Tried::No, choices: &[], note: "Variation suffix appended as <trigger>:<variation>." },
        ParamDef { key: "chance", title: "Variation chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(25), tried: Tried::No, choices: &[], note: "0 to 100 chance to pick this spin variation." },
        ParamDef { key: "tell_verb", title: "Tell action verb", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional separate ActionVerb for the tell phase (for example PreLaunch)." },
        ParamDef { key: "tell_frames", title: "Spin-up tell frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(150), tried: Tried::No, choices: &[], note: "30 to 300 frames for the accelerating spin-up tell." },
        ParamDef { key: "attack_frames", title: "Spin attack frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(75), tried: Tried::No, choices: &[], note: "30 to 240 frames for the constant-speed spinning attack." },
        ParamDef { key: "cooldown_frames", title: "Spin-down cooldown frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(150), tried: Tried::No, choices: &[], note: "30 to 300 frames for the decelerating spin-down cooldown." },
        ParamDef { key: "tell_as", title: "Tell AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Attack"), tried: Tried::No, choices: &[], note: "ASCommand played during the spin-up tell." },
        ParamDef { key: "tell_rate", title: "Tell AS rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.15), tried: Tried::No, choices: &[], note: "0.05 to 2.0 playback rate for the tell ASCommand." },
        ParamDef { key: "cooldown_as", title: "Cooldown AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Wait"), tried: Tried::No, choices: &[], note: "ASCommand played during the spin-down cooldown." },
        ParamDef { key: "revolutions", title: "Revolutions per phase", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "0.25 to 3.0 full 360-degree revolutions per phase." },
        ParamDef { key: "breath_length", title: "Breath length", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::No, choices: &[], note: "0 to keep vanilla attack module, or 1.0 to 20.0 m to clone and shorten breath reach and duration." },
        ParamDef { key: "breath_grow_frames", title: "Breath grow frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(15), tried: Tried::No, choices: &[], note: "1 to 120 frames to ramp breath reach when Breath length is set." },
    ],
    heap_extra: 0x10000,
};

fn read_s32_or(values: &[(String, J)], key: &str, default: i32) -> i32 {
    match raw_val(values, key) {
        Some(J::Int(i)) => i32::try_from(*i).unwrap_or(i32::MAX),
        Some(J::Num(f)) if f.fract() == 0.0 && f.abs() < 2e9 => *f as i32,
        _ => default,
    }
}

fn read_f32_or(values: &[(String, J)], key: &str, default: f32) -> f32 {
    match raw_val(values, key) {
        Some(J::Num(f)) => *f as f32,
        Some(J::Int(i)) => *i as f32,
        _ => default,
    }
}

fn valid_ascii_cmd(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic())
}

pub(super) fn check_values(values: &[(String, J)]) -> Result<(), Refusal> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_card(CARD.id);
    let chance: i32 = read_s32_or(values, "chance", 25);
    let tell_frames: i32 = read_s32_or(values, "tell_frames", 150);
    let attack_frames: i32 = read_s32_or(values, "attack_frames", 75);
    let cooldown_frames: i32 = read_s32_or(values, "cooldown_frames", 150);
    let tell_rate: f32 = read_f32_or(values, "tell_rate", 0.15);
    let revolutions: f32 = read_f32_or(values, "revolutions", 1.0);
    let breath_length: f32 = read_f32_or(values, "breath_length", 0.0);
    let breath_grow_frames: i32 = read_s32_or(values, "breath_grow_frames", 15);
    if !(0..=100).contains(&chance) {
        return Err(refuse("Use 0 to 100 for chance".into()));
    }
    if !(30..=300).contains(&tell_frames) || !(30..=240).contains(&attack_frames) || !(30..=300).contains(&cooldown_frames) {
        return Err(refuse("Use 30 to 300 for tell_frames and cooldown_frames, and 30 to 240 for attack_frames".into()));
    }
    if !tell_rate.is_finite() || !(0.05..=2.0).contains(&tell_rate) {
        return Err(refuse("Use 0.05 to 2.0 for tell_rate".into()));
    }
    if !revolutions.is_finite() || !(0.25..=3.0).contains(&revolutions) {
        return Err(refuse("Use 0.25 to 3.0 for revolutions".into()));
    }
    if !breath_length.is_finite() || (breath_length != 0.0 && !(1.0..=20.0).contains(&breath_length)) {
        return Err(refuse("Use 0 or 1.0 to 20.0 for breath_length".into()));
    }
    if !(1..=120).contains(&breath_grow_frames) {
        return Err(refuse("Use 1 to 120 for breath_grow_frames".into()));
    }
    let trigger: &str = match raw_val(values, "trigger") {
        Some(J::Str(s)) => s.as_str(),
        _ => "BasicAttack",
    };
    let variation: &str = match raw_val(values, "variation") {
        Some(J::Str(s)) => s.as_str(),
        _ => "SpinAttack",
    };
    if !valid_ascii_cmd(trigger) || !valid_ascii_cmd(variation) || variation.contains(':') {
        return Err(refuse(format!("Invalid spin_attack trigger {trigger:?} or variation {variation:?}")));
    }
    if let Some(J::Str(tv)) = raw_val(values, "tell_verb")
        && !tv.is_empty()
        && super::feints::verb_id(tv).is_none()
    {
        return Err(refuse(format!("Unsupported tell_verb {tv:?}")));
    }
    for key in ["tell_as", "cooldown_as"] {
        if let Some(J::Str(s)) = raw_val(values, key)
            && !s.is_empty()
            && !valid_ascii_cmd(s)
        {
            return Err(refuse(format!("Invalid {key} command {s:?}")));
        }
    }
    Ok(())
}

fn ramp_spin(a: &mut Ainb, seed: &str, frames: f32, from_rad: f32, to_rad: f32) -> Res<usize> {
    let clock_seed: String = format!("{seed} clock");
    let mut clock_spec: Spec = Spec::node(VFR_COUNTER, &clock_seed)
        .prop(1, "IsConsiderLOD", hook::flag(true))
        .prop(1, "OutputOnlyOnEnter", hook::flag(false))
        .constant(F32_KIND, "Num", frames.to_le_bytes().to_vec())
        .idle(F32_KIND, "Start", 0f32.to_le_bytes().to_vec())
        .spare(1, "isEnd")
        .out(F32_KIND, "Progress")
        .spare(F32_KIND, "Rest");
    clock_spec.role = QUERY;
    let clock: usize = a.add_node(&clock_spec)?;
    let yaw: usize = a.add_node(
        &Spec::query(LERP_F32, &format!("{seed} yaw"))
            .constant(F32_KIND, "FromF32", from_rad.to_le_bytes().to_vec())
            .linked(F32_KIND, "Rate", clock, 0)
            .constant(F32_KIND, "ToF32", to_rad.to_le_bytes().to_vec())
            .out(F32_KIND, "F32"),
    )?;
    let vec: usize = a.add_node(
        &Spec::query(MAKE_VEC3, &format!("{seed} vec"))
            .constant(F32_KIND, "X", 0f32.to_le_bytes().to_vec())
            .linked(F32_KIND, "Y", yaw, 0)
            .constant(F32_KIND, "Z", 0f32.to_le_bytes().to_vec())
            .out(VEC3_KIND, "Vector3f"),
    )?;
    a.add_node(
        &Spec::node(SET_ANG_VEL, &format!("{seed} spin"))
            .linked(VEC3_KIND, "AngularVelocity", vec, 0),
    )
}

fn const_spin(a: &mut Ainb, seed: &str, rad_per_sec: f32) -> Res<usize> {
    let mut bytes: Vec<u8> = Vec::with_capacity(12);
    bytes.extend_from_slice(&0f32.to_le_bytes());
    bytes.extend_from_slice(&rad_per_sec.to_le_bytes());
    bytes.extend_from_slice(&0f32.to_le_bytes());
    a.add_node(&Spec::node(SET_ANG_VEL, seed).constant(VEC3_KIND, "AngularVelocity", bytes))
}

fn original_graph(es: &[Entry], rf: &mut Romfs, st: &State, path: &str) -> Result<Ainb, Fail> {
    if let Some(e) = es.iter().find(|e| e.name == path) {
        return Ok(Ainb::parse(&e.data)?);
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    Ok(Ainb::parse(&find_entry(&global, path)?.data)?)
}

fn clone_breath_module(
    es: &[Entry],
    n: &Names,
    st: &mut State,
    action_path: &str,
    attack_root: usize,
    variation: &str,
    keep_frames: f32,
    grow_frames: f32,
    length: f32,
) -> Result<usize, Fail> {
    let src_mod_stem: String = {
        let (_, a): &(String, Ainb) = st.ainbs.get(action_path).ok_or(E::Format("Missing attack graph"))?;
        a.el_name(attack_root).to_string()
    };
    let src_mod_path: String = format!("{AI_DIR}{src_mod_stem}.ainb");
    let src_entry: &Entry = find_entry(es, &src_mod_path)?;
    let mut m: Ainb = Ainb::parse(&src_entry.data)?;
    let gen_ids: Vec<usize> = m.find_els(GEN_COUNTER);
    let pause_ids: Vec<usize> = m.find_els(PAUSE_COUNTER);
    let lerp_ids: Vec<usize> = m.find_els(LERP_F32);
    let mul_ids: Vec<usize> = m.find_els(MUL_VEC3);
    let div_ids: Vec<usize> = m.find_els(DIV_F32);
    let mut pinned_keep: bool = false;
    for i in gen_ids {
        if m.prop_f32(i, "BaseFrameTime").is_some() {
            m.pin_prop_f32(i, "BaseFrameTime", keep_frames)?;
            pinned_keep = true;
        }
    }
    let mut pinned_grow: bool = false;
    for i in pause_ids {
        if m.prop_f32(i, "BaseFrameTime").is_some() {
            m.pin_prop_f32(i, "BaseFrameTime", grow_frames)?;
            pinned_grow = true;
        }
    }
    let len_key: u32 = div_ids
        .iter()
        .find_map(|&i| m.in_key(i, F32_KIND, "InputB"))
        .ok_or(E::Format("Breath module lacks BreathMaxLength binding on QueryMathDivF32"))?;
    let mut set_lerp: bool = false;
    for i in lerp_ids {
        if m.in_key(i, F32_KIND, "ToF32") == Some(len_key) {
            m.force_f32(i, "ToF32", length)?;
            set_lerp = true;
        }
    }
    let mut set_mul: bool = false;
    for i in mul_ids {
        if m.in_key(i, F32_KIND, "F32") == Some(len_key) {
            m.force_f32(i, "F32", length)?;
            set_mul = true;
        }
    }
    let mut set_div: bool = false;
    for i in div_ids {
        if m.in_key(i, F32_KIND, "InputB") == Some(len_key) {
            m.force_f32(i, "InputB", length)?;
            set_div = true;
        }
    }
    if !(pinned_keep && pinned_grow && set_lerp && set_mul && set_div) {
        return Err(E::Format("Breath module lacks expected counter/length nodes for spin_attack").into());
    }
    let suffix: &str = src_mod_stem.split_once('.').map(|(_, rest)| rest).unwrap_or("action.BasicAttack.module");
    let new_mod_path: String = format!("{AI_DIR}{}_{variation}.{suffix}.ainb", n.enemy);
    let new_mod_stem: String = stem(&new_mod_path).to_string();
    let new_mod_file: String = file(&new_mod_path).to_string();
    st.ainbs.insert(new_mod_path.clone(), (new_mod_path, m));
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(action_path).ok_or(E::Format("Missing attack graph"))?;
    let cloned: usize = crate::ainb::graft::clone_leaf(a, attack_root, &format!("spin:{variation} breath mod"))?;
    rename(a, cloned, &new_mod_stem);
    super::poe::add_modc(a, &new_mod_file)?;
    Ok(cloned)
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(CARD.id);
    check_values(values).map_err(|e| e.at_change(at))?;
    let trigger: String = param_str(&CARD, values, "trigger", at)?;
    let variation: String = param_str(&CARD, values, "variation", at)?;
    let chance: i32 = param_s32(&CARD, values, "chance", at)?;
    let tell_verb: String = param_str(&CARD, values, "tell_verb", at)?;
    let tell_frames: i32 = param_s32(&CARD, values, "tell_frames", at)?;
    let attack_frames: i32 = param_s32(&CARD, values, "attack_frames", at)?;
    let cooldown_frames: i32 = param_s32(&CARD, values, "cooldown_frames", at)?;
    let tell_as: String = param_str(&CARD, values, "tell_as", at)?;
    let tell_rate: f32 = param_f32(&CARD, values, "tell_rate", at)?;
    let cooldown_as: String = param_str(&CARD, values, "cooldown_as", at)?;
    let revolutions: f32 = param_f32(&CARD, values, "revolutions", at)?;
    let breath_length: f32 = param_f32(&CARD, values, "breath_length", at)?;
    let breath_grow_frames: i32 = param_s32(&CARD, values, "breath_grow_frames", at)?;

    let (path, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let original: Ainb = original_graph(es, rf, st, &path)?;
    let attack_root: usize = original
        .cmd_root(&trigger)
        .ok_or_else(|| refuse(format!("{} has no {trigger} action", n.base)))?;

    let base_verb: &str = trigger.split_once(':').map(|(v, _)| v).unwrap_or(trigger.as_str());
    let full_cmd: String = format!("{base_verb}:{variation}");
    if !crate::ainb::graft::valid_command_name(&full_cmd) {
        return Err(refuse(format!("Invalid spin variation name {full_cmd:?}")).into());
    }
    {
        let (_, a): &(String, Ainb) = st.ainbs.get(&path).ok_or(E::Format("Missing attack graph"))?;
        if a.cmd_root(&full_cmd).is_some() {
            return Err(refuse(format!("{full_cmd} already exists in ActionRoot")).into());
        }
    }

    let phase2_root: usize = if breath_length > 0.0 {
        clone_breath_module(es, n, st, &path, attack_root, &variation, attack_frames as f32, breath_grow_frames as f32, breath_length)?
    } else {
        attack_root
    };

    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("Missing attack graph"))?;
    let label: String = format!("spin:{trigger}:{variation}");
    let angle: f32 = TAU * revolutions;
    let tell_sec: f32 = tell_frames as f32 / 60.0;
    let attack_sec: f32 = attack_frames as f32 / 60.0;
    let cool_sec: f32 = cooldown_frames as f32 / 60.0;
    let w_attack: f32 = angle / attack_sec;
    let w_tell_start: f32 = (2.0 * angle / tell_sec - w_attack).max(0.0);
    let w_tell_end: f32 = 2.0 * angle / tell_sec - w_tell_start;
    let w_cool_end: f32 = (2.0 * angle / cool_sec - w_attack).max(0.0);
    let w_cool_start: f32 = 2.0 * angle / cool_sec - w_cool_end;
    let empty: u32 = a.pool.add("");

    let t1: usize = a.add_node(&super::feints::counter(&format!("{label} tell timer"), tell_frames as f32))?;
    let s1: usize = ramp_spin(a, &format!("{label} tell"), tell_frames as f32, w_tell_start, w_tell_end)?;
    let mut k1: Vec<usize> = vec![t1, s1];
    if !tell_as.is_empty() {
        let cmd: u32 = a.pool.add(&tell_as);
        k1.push(a.add_node(&super::feints::build_play(&format!("{label} tell anim"), cmd, empty, false))?);
        if (tell_rate - 1.0).abs() > 1e-4 {
            k1.push(a.add_node(&super::feints::rate(&format!("{label} tell rate"), tell_rate))?);
        }
    }
    let phase1: usize = a.add_node(&super::feints::timed(&format!("{label} phase1"), &k1))?;

    let s2: usize = const_spin(a, &format!("{label} attack spin"), w_attack)?;
    let phase2: usize = a.add_node(&super::feints::timed(&format!("{label} phase2"), &[phase2_root, s2]))?;

    let t3: usize = a.add_node(&super::feints::counter(&format!("{label} cool timer"), cooldown_frames as f32))?;
    let s3: usize = ramp_spin(a, &format!("{label} cool"), cooldown_frames as f32, w_cool_start, w_cool_end)?;
    let mut k3: Vec<usize> = vec![t3, s3];
    if !cooldown_as.is_empty() {
        let cmd: u32 = a.pool.add(&cooldown_as);
        k3.push(a.add_node(&super::feints::build_play(&format!("{label} cool anim"), cmd, empty, false))?);
    }
    let phase3: usize = a.add_node(&super::feints::timed(&format!("{label} phase3"), &k3))?;

    let t4: usize = a.add_node(&super::feints::counter(&format!("{label} stop timer"), STOP_FRAMES))?;
    let s4: usize = const_spin(a, &format!("{label} stop spin"), 0.0)?;
    let mut k4: Vec<usize> = vec![t4, s4];
    if !cooldown_as.is_empty() {
        let cmd: u32 = a.pool.add(&cooldown_as);
        k4.push(a.add_node(&super::feints::build_play(&format!("{label} stop anim"), cmd, empty, true))?);
    }
    let phase4: usize = a.add_node(&super::feints::timed(&format!("{label} phase4"), &k4))?;

    let cool_var: String = format!("{variation}Cool");
    let cool_cmd: String = format!("Wait:{cool_var}");
    if !crate::ainb::graft::valid_command_name(&cool_cmd) {
        return Err(refuse(format!("Invalid spin cooldown name {cool_cmd:?}")).into());
    }
    if a.cmd_root(&cool_cmd).is_some() {
        return Err(refuse(format!("{cool_cmd} already exists in ActionRoot")).into());
    }
    let cool_entry: usize = hook::sequence(a, &format!("{label} cool"), &[phase3, phase4])?;

    let tell_info: Option<(i32, String)> = if !tell_verb.is_empty() {
        let tid: i32 = super::feints::verb_id(&tell_verb).ok_or_else(|| refuse(format!("Unsupported tell_verb {tell_verb:?}")))?;
        let tvar: String = format!("{variation}Tell");
        let tcmd: String = format!("{tell_verb}:{tvar}");
        if !crate::ainb::graft::valid_command_name(&tcmd) {
            return Err(refuse(format!("Invalid spin tell name {tcmd:?}")).into());
        }
        if a.cmd_root(&tcmd).is_some() {
            return Err(refuse(format!("{tcmd} already exists in ActionRoot")).into());
        }
        let tell_entry: usize = hook::sequence(a, &format!("{label} tell cmd seq"), &[phase1])?;
        let atk_entry: usize = hook::sequence(a, &label, &[phase2])?;
        crate::ainb::graft::add_command(a, &tcmd, tell_entry, &format!("{label} tell cmd"))?;
        crate::ainb::graft::add_command(a, &full_cmd, atk_entry, &format!("{label} cmd"))?;
        Some((tid, tvar))
    } else {
        let entry: usize = hook::sequence(a, &label, &[phase1, phase2])?;
        crate::ainb::graft::add_command(a, &full_cmd, entry, &format!("{label} cmd"))?;
        None
    };
    crate::ainb::graft::add_command(a, &cool_cmd, cool_entry, &format!("{label} cool cmd"))?;

    let specs: Vec<(String, i32, f32)> = vec![(variation.clone(), 0, 1.0)];
    if !super::feints::patch_dispatch(es, rf, n, st, &trigger, &variation, &specs, chance, None, false, None)? {
        return Err(refuse(format!("LandBattle has no {trigger} invoke or ActionVerbContainerSelector entry")).into());
    }
    let mut wired_cool: bool = false;
    for (seq_key, (_, sa)) in st.ainbs.iter_mut() {
        if seq_key == &path {
            continue;
        }
        let spin_invs: Vec<usize> = [INVOKE, SET_VERB]
            .into_iter()
            .flat_map(|cls| sa.find_els(cls))
            .filter(|&i| sa.in_str(i, "ActionVerbVariation") == Some(variation.as_str()))
            .collect();
        for (idx, spin_inv) in spin_invs.into_iter().enumerate() {
            let parents: Vec<(usize, usize)> = sa.parents_of(spin_inv);
            if parents.is_empty() {
                continue;
            }
            let clone_inv = |sa: &mut Ainb, seed: &str| -> Res<usize> {
                if sa.params[spin_inv].group(2).is_empty() {
                    crate::ainb::graft::clone_leaf(sa, spin_inv, seed)
                } else {
                    crate::ainb::graft::copy_sharing_sources(sa, spin_inv, seed)
                }
            };
            let mut chain: Vec<usize> = Vec::with_capacity(3);
            if let Some((tid, ref tvar)) = tell_info {
                let tell_inv: usize = clone_inv(sa, &format!("{label} tell inv {idx}"))?;
                sa.force_s32(tell_inv, "ActionVerb", tid)?;
                sa.force_str_const(tell_inv, "ActionVerbVariation", tvar)?;
                chain.push(tell_inv);
            }
            chain.push(spin_inv);
            let cool_inv: usize = clone_inv(sa, &format!("{label} cool inv {idx}"))?;
            sa.force_s32(cool_inv, "ActionVerb", WAIT_VERB)?;
            sa.force_str_const(cool_inv, "ActionVerbVariation", &cool_var)?;
            chain.push(cool_inv);
            let seq: usize = hook::sequence(sa, &format!("{label} pair {idx}"), &chain)?;
            for (parent, plug_idx) in parents {
                sa.params[parent].plugs[plug_idx].a = seq as u32;
            }
            wired_cool = true;
        }
    }
    if !wired_cool {
        return Err(refuse(format!("Could not wire {cool_cmd} after {full_cmd} in LandBattle")).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::recipe::{check, parse, Recipe};

    #[test]
    fn feat_spin_attack_validates_bounds() {
        let raw: &str = r#"{
            "format": 2,
            "enemy": "Enemy_Freezard",
            "base": "Enemy_Freezard",
            "changes": [
                {
                    "op": "behavior",
                    "id": "spin_breath",
                    "card": "spin_attack",
                    "values": {
                        "trigger": "BasicAttack",
                        "variation": "SpinBreath",
                        "chance": 25,
                        "tell_verb": "PreLaunch",
                        "tell_frames": 150,
                        "attack_frames": 75,
                        "cooldown_frames": 150,
                        "tell_as": "Attack",
                        "tell_rate": 1.0,
                        "cooldown_as": "Wait",
                        "revolutions": 1.0,
                        "breath_length": 7.0,
                        "breath_grow_frames": 15
                    }
                }
            ]
        }"#;
        let r: Recipe = parse(raw).unwrap();
        check(&r).unwrap();
        let bad: Vec<(String, J)> = vec![("tell_frames".to_string(), J::Int(10))];
        assert_eq!(check_values(&bad).unwrap_err().kind, Kind::BadValue);
        let bad_rev: Vec<(String, J)> = vec![("revolutions".to_string(), J::Num(5.0))];
        assert_eq!(check_values(&bad_rev).unwrap_err().kind, Kind::BadValue);
        let bad_len: Vec<(String, J)> = vec![("breath_length".to_string(), J::Num(50.0))];
        assert_eq!(check_values(&bad_len).unwrap_err().kind, Kind::BadValue);
    }
}
