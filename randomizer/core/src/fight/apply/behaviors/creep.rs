use super::feints::{self, build_play, counter, rate, run_of, sticky_switch, timed, IDLE};
use super::*;
use crate::ainb::graft::{add_command, valid_command_name};
use crate::difficulty::hook::{flag, sequence, switch};

const F32: usize = 2;
const VEC3: usize = 4;
const NEAR_SLACK: f32 = 0.5;

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "creep_attack",
    name: "Creep up and snap",
    summary: "Add an attack variation that creeps up to the target until it almost touches, then attacks with very little warning. If the target gets away, a wall or ledge is in front, or time runs out, it uses the normal attack.",
    params: &[
        ParamDef { key: "command", title: "Attack command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("BasicAttack"), tried: Tried::No, choices: &[], note: "ActionRoot command used for the attack." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Creep"), tried: Tried::No, choices: &[], note: "Suffix of the new command (<verb>:<variation>)." },
        ParamDef { key: "chance", title: "Creep chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(35), tried: Tried::No, choices: &[], note: "0 to 100 chance to creep instead of attacking normally." },
        ParamDef { key: "reach", title: "Snap distance", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.85), tried: Tried::No, choices: &[], note: "1.0 to 4.0 metres between centres. Keep it above both body radii added together or the creep never arrives." },
        ParamDef { key: "speed", title: "Creep speed", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.6), tried: Tried::No, choices: &[], note: "0.5 to 6.0 metres per second." },
        ParamDef { key: "frames", title: "Longest creep", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(170), tried: Tried::No, choices: &[], note: "30 to 300 frames before it gives up creeping." },
        ParamDef { key: "move_as", title: "Movement AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Walk"), tried: Tried::No, choices: &[], note: "Looping ASCommand played while creeping." },
        ParamDef { key: "move_rate", title: "Movement rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(0.9), tried: Tried::No, choices: &[], note: "0.2 to 4.0 playback rate of the movement animation." },
        ParamDef { key: "snap_rate", title: "Snap rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(3.0), tried: Tried::No, choices: &[], note: "1.0 to 4.0 playback rate at the start of the attack." },
        ParamDef { key: "snap_frames", title: "Snap length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(30), tried: Tried::No, choices: &[], note: "1 to 120 frames before the attack returns to normal speed." },
        ParamDef { key: "tune", title: "Snap tuning", unit: Unit::Text, ty: Type::StrList, default: ParamDefault::StrList(&[]), tried: Tried::No, choices: &[], note: "Optional list of <property>=<0 to 300> values set on a private copy of the attack. Use it for timers the snap rate cannot shorten." },
        ParamDef { key: "cliff_key", title: "Ledge detector", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("CliffCheck"), tried: Tried::No, choices: &[], note: "PerimeterAnalyserParam detector aimed in front of the enemy to find ledges." },
        ParamDef { key: "wall_key", title: "Wall detector", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("WallCheck"), tried: Tried::No, choices: &[], note: "PerimeterAnalyserParam detector aimed in front of the enemy to find walls." },
    ],
    heap_extra: 0x18000,
};

struct Creep<'a> {
    reach: f32,
    speed: f32,
    frames: f32,
    move_as: &'a str,
    move_rate: f32,
    snap_rate: f32,
    snap_frames: f32,
    cliff_key: &'a str,
    wall_key: &'a str,
}

pub(super) fn check_values(values: &[(String, J)]) -> Result<(), Refusal> {
    let ranges: [(&str, f64, f64); 7] =
        [("chance", 0.0, 100.0), ("reach", 1.0, 4.0), ("speed", 0.5, 6.0), ("frames", 30.0, 300.0), ("move_rate", 0.2, 4.0), ("snap_rate", 1.0, 4.0), ("snap_frames", 1.0, 120.0)];
    for (key, lo, hi) in ranges {
        let v: f64 = match raw_val(values, key) {
            Some(J::Int(i)) => *i as f64,
            Some(J::Num(f)) => *f,
            _ => continue,
        };
        if !(lo..=hi).contains(&v) {
            return Err(Refusal::new(Kind::BadValue, format!("Use {lo} to {hi} for {key}")).at_card(CARD.id));
        }
    }
    for key in ["command", "variation", "move_as", "cliff_key", "wall_key"] {
        if let Some(J::Str(s)) = raw_val(values, key)
            && (s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err(Refusal::new(Kind::BadValue, format!("Invalid {key} {s:?}")).at_card(CARD.id));
        }
    }
    if let Some(J::Arr(xs)) = raw_val(values, "tune") {
        for x in xs {
            let s: &str = x.as_str().unwrap_or("");
            if chains::parse_tune(s).is_none() {
                return Err(Refusal::new(Kind::BadValue, format!("Invalid tune entry {s:?}: use <property>=<0 to 300>")).at_card(CARD.id));
            }
        }
    }
    Ok(())
}

fn within(a: &mut Ainb, seed: &str, dist: usize, limit: f32) -> Res<usize> {
    a.add_node(
        &Spec::query("QueryMathLessOrEqualF32", seed)
            .linked(F32, "F32", dist, 0)
            .constant(F32, "F32Base", limit.to_le_bytes().to_vec())
            .out(BOOL, "Bool"),
    )
}

fn build_distance(a: &mut Ainb, seed: &str, target: usize, pos: i16) -> Res<usize> {
    let here: usize = a.add_node(&Spec::query("QueryActorGetPosition", &format!("{seed} own position")).out(VEC3, "Position"))?;
    let name: String = format!("{seed} distance");
    let mut s: Spec = Spec::node("QueryMathCalcDirAndDistToTarget", &name)
        .prop(1, "CalcOnXZPlane", flag(true))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .linked(VEC3, "StartPosition", here, 0)
        .linked(VEC3, "TargetPosition", target, pos)
        .out(F32, "TargetDistance")
        .spare(F32, "TargetWorldYDistance")
        .spare(VEC3, "TargetDirection");
    s.role = QUERY;
    a.add_node(&s)
}

fn build_creep(a: &mut Ainb, fight: &Ainb, seed: &str, normal: usize, strike: usize, c: &Creep) -> Res<usize> {
    let aim: retreat::Aim = retreat::build_aim(a, fight, seed)?;
    let blocked: usize = retreat::build_blocked(a, seed, c.cliff_key, c.wall_key, false)?;
    let dist: usize = build_distance(a, seed, aim.target, aim.pos)?;
    let touching: usize = within(a, &format!("{seed} touching"), dist, c.reach)?;
    let arrived: usize = a.add_node(
        &Spec::query("QueryLogicalDisjunction", &format!("{seed} arrived"))
            .linked(BOOL, "ValueA", touching, 0)
            .linked(BOOL, "ValueB", blocked, 0)
            .out(BOOL, "Result"),
    )?;
    let stop: usize = a.add_node(&Spec::node("ExecuteGenericSetResultSuccess", &format!("{seed} stop")))?;
    let clock: usize = a.add_node(&counter(&format!("{seed} timer"), c.frames))?;
    let until: usize = a.add_node(&switch(&format!("{seed} until arrived"), arrived, stop, clock))?;
    let go: usize = a.add_node(
        &Spec::node("ExecutePhysicsCctSetForwardSpeedMps", &format!("{seed} speed")).constant(F32, "SpeedMps", c.speed.to_le_bytes().to_vec()),
    )?;
    let walk_cmd: u32 = a.pool.add(c.move_as);
    let empty: u32 = a.pool.add("");
    let walk: usize = a.add_node(&build_play(&format!("{seed} walk"), walk_cmd, empty, false))?;
    let pace: usize = a.add_node(&rate(&format!("{seed} pace"), c.move_rate))?;
    let moving: usize = a.add_node(&timed(&format!("{seed} creep"), &[until, go, walk, pace, aim.face]))?;
    let snap_timer: usize = a.add_node(&counter(&format!("{seed} snap timer"), c.snap_frames))?;
    let boost: usize = a.add_node(&rate(&format!("{seed} snap rate"), c.snap_rate))?;
    let lead: usize = a.add_node(&timed(&format!("{seed} snap lead"), &[snap_timer, boost, aim.face]))?;
    let after: usize = a.add_node(&Spec::node(IDLE, &format!("{seed} snap idle")))?;
    let side: usize = a.add_node(&run_of(&format!("{seed} snap timing"), &[lead, after], false))?;
    let snap: usize = a.add_node(&timed(&format!("{seed} snap"), &[strike, side]))?;
    let near: usize = within(a, &format!("{seed} still near"), dist, c.reach + NEAR_SLACK)?;
    let attack: usize = sticky_switch(a, &format!("{seed} attack"), near, snap, normal)?;
    sequence(a, seed, &[moving, attack])
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(CARD.id);
    let command: String = param_str(&CARD, values, "command", at)?;
    let variation: String = param_str(&CARD, values, "variation", at)?;
    let chance: i32 = param_s32(&CARD, values, "chance", at)?;
    let reach: f32 = param_f32(&CARD, values, "reach", at)?;
    let speed: f32 = param_f32(&CARD, values, "speed", at)?;
    let frames: i32 = param_s32(&CARD, values, "frames", at)?;
    let move_as: String = param_str(&CARD, values, "move_as", at)?;
    let move_rate: f32 = param_f32(&CARD, values, "move_rate", at)?;
    let snap_rate: f32 = param_f32(&CARD, values, "snap_rate", at)?;
    let snap_frames: i32 = param_s32(&CARD, values, "snap_frames", at)?;
    let tune_in: Vec<String> = param_str_list(&CARD, values, "tune", at)?;
    let tune: Vec<(&str, f32)> = tune_in.iter().filter_map(|s| chains::parse_tune(s)).collect();
    let cliff_key: String = param_str(&CARD, values, "cliff_key", at)?;
    let wall_key: String = param_str(&CARD, values, "wall_key", at)?;
    for key in [&cliff_key, &wall_key] {
        if !retreat::has_detector(es, key) {
            return Err(refuse(format!("{} has no {key} detector", n.base)).into());
        }
    }
    let base_verb: &str = command.split_once(':').map_or(command.as_str(), |(v, _)| v);
    let full_cmd: String = format!("{base_verb}:{variation}");
    if !valid_command_name(&full_cmd) || variation.contains(':') {
        return Err(refuse(format!("Invalid creep variation name {full_cmd:?}")).into());
    }
    let [fight_path]: [String; 1] = feints::fight_graphs(es, n).try_into().map_err(|_| refuse(format!("{} needs exactly one fight graph", n.base)))?;
    let fight: Ainb = chains::original_graph(es, rf, st, &fight_path)?;
    let (root, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&root).ok_or(E::Format("creep_attack: action graph missing"))?;
    let normal: usize = a.cmd_root(&command).ok_or_else(|| refuse(format!("{} has no {command} action", n.base)))?;
    if a.cmd_root(&full_cmd).is_some() {
        return Err(refuse(format!("{full_cmd} already exists in ActionRoot")).into());
    }
    let seed: String = format!("{} creep {full_cmd}", n.enemy);
    let strike: usize = if tune.is_empty() {
        normal
    } else {
        chains::tuned_copy(a, normal, &tune, &format!("{seed} tuned attack"))?
            .ok_or_else(|| refuse(format!("{command} lacks a property named in tune {tune_in:?}")))?
    };
    let c: Creep = Creep {
        reach,
        speed,
        frames: frames as f32,
        move_as: &move_as,
        move_rate,
        snap_rate,
        snap_frames: snap_frames as f32,
        cliff_key: &cliff_key,
        wall_key: &wall_key,
    };
    let entry: usize = build_creep(a, &fight, &seed, normal, strike, &c)?;
    add_command(a, &full_cmd, entry, &format!("{seed} cmd"))?;
    let specs: Vec<(String, i32, f32)> = vec![(variation.clone(), 0, 1.0)];
    if !feints::patch_dispatch(es, rf, n, st, &command, &variation, &specs, chance, None, false, None)? {
        return Err(refuse(format!("LandBattle has no {command} invoke or ActionVerbContainerSelector entry")).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_creep_attack_refuses_out_of_range_values() {
        for (key, bad) in [
            ("chance", J::Int(101)),
            ("reach", J::Num(0.9)),
            ("speed", J::Num(6.5)),
            ("frames", J::Int(301)),
            ("move_rate", J::Num(0.1)),
            ("snap_rate", J::Num(4.5)),
            ("snap_frames", J::Int(0)),
            ("variation", J::from("")),
            ("wall_key", J::from("a b")),
            ("tune", J::Arr(vec![J::from("PreAttackTime")])),
        ] {
            let values: Vec<(String, J)> = vec![(key.to_string(), bad)];
            assert_eq!(check_card(CARD.id, &values).unwrap_err().kind, Kind::BadValue, "{key}");
        }
        check_card(CARD.id, &[]).unwrap();
    }
}
