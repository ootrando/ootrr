use super::*;
use crate::ainb::build::ROLE;
use crate::fight::recipe::{Change as Op, Recipe as R};

struct Chain {
    name: &'static str,
    bases: &'static [&'static str],
    trigger: &'static str,
    steps: &'static [&'static str],
}

const KNIGHTS: &[&str] = &["IronKnuckle_Black", "IronKnuckle_Silver", "IronKnuckle_White"];
const WOLVES: &[&str] = &["Wolfos", "Wolfos_White"];
const LIZARDS: &[&str] = &["Lizalfos", "MiddleBoss_Lizalfos", "Dinolfos"];
const GERUDO: &[&str] = &["MiddleBoss_GerudoThief"];
const SHADOW: &[&str] = &["MiddleBoss_DarkLink"];
const GANON: &[&str] = &["DungeonBoss_Ganon"];
const WITCH: &[&str] = &["DungeonBoss_Twinrova"];

macro_rules! chains {
    ($($name:literal, $bases:expr, $trigger:literal => [$($step:literal),+];)+) => {
        const MOVES: &[Chain] = &[$(Chain { name: $name, bases: $bases, trigger: $trigger, steps: &[$($step),+] }),+];
        const CHOICES: &[ParamDefault] = &[$(ParamDefault::Str($name)),+];
    };
}

chains! {
    "Any: opening after basic attack", &[], "BasicAttack" => ["BasicAttack"];
    "Biri: leap then shock", &["Biri"], "BasicAttack" => ["Jump", "BasicAttack"];
    "Dark Link: cut and fade", SHADOW, "BasicAttack" => ["BasicAttack", "BackFlip"];
    "Dark Link: left hook", SHADOW, "BasicAttack" => ["SideStep:Left", "BasicAttack"];
    "Dark Link: rolling jump cut", SHADOW, "JumpAttack" => ["Rolling", "JumpAttack"];
    "Dinolfos: cross behind the rush", &["Dinolfos"], "RushAttack" => ["RushAttack", "SideStep:Left", "BasicAttack:Fast"];
    "Dinolfos: retreat into rush", &["Dinolfos"], "RushAttack" => ["BackStep", "RushAttack"];
    "Dinolfos: right flank", &["Dinolfos"], "BasicAttack" => ["SideStep:Right", "BasicAttack"];
    "Dodongo: flame then tail", &["Dodongo"], "BasicAttack" => ["BasicAttack", "SpinAttack"];
    "Dodongo: tail then flame", &["Dodongo"], "SpinAttack" => ["SpinAttack", "BasicAttack"];
    "Ganon: bellow then leap", GANON, "JumpAttack" => ["GetAngry", "JumpAttack"];
    "Ganon: returning blade", GANON, "BasicAttack" => ["BasicAttack", "BasicAttack:CutBack"];
    "Ganon: spin after rush", GANON, "RushAttack" => ["RushAttack", "SpinAttack"];
    "Gerudo: backstep into leap", GERUDO, "JumpAttack" => ["BackStep", "JumpAttack"];
    "Gerudo: cut and vault away", GERUDO, "BasicAttack" => ["BasicAttack", "BackFlip"];
    "Gerudo: rolling flank", GERUDO, "BasicAttack:Side" => ["Rolling", "BasicAttack:Side"];
    "Iron Knuckle: dodge into cleave", KNIGHTS, "DodgeAttack" => ["DodgeAttack", "LargeAttack"];
    "Iron Knuckle: heavy finish", KNIGHTS, "BasicAttack" => ["BasicAttack", "LargeAttack"];
    "Lizalfos or Dinolfos: echo cut", LIZARDS, "BasicAttack" => ["BasicAttack", "BasicAttack:Fast"];
    "Lizalfos or Dinolfos: warning cry", LIZARDS, "BasicAttack:Fast" => ["Uproar", "BasicAttack:Fast"];
    "Moblin: shiver before charging", &["Moblin"], "RushAttack" => ["DodgeAttack", "RushAttack"];
    "Shell Blade: bait and expose", &["ShellBlade"], "BasicAttack" => ["Provoke", "BasicAttack", "GetAngry"];
    "Skull Kid: split volley", &["SkullKid"], "BasicAttack:once" => ["BasicAttack:once", "SideStep", "BasicAttack:twice"];
    "Skull Kid: vault before triple shot", &["SkullKid"], "BasicAttack:thrice" => ["BackFlip", "BasicAttack:thrice"];
    "Twinrova: fire into ice", WITCH, "RangedAttack:Fire" => ["RangedAttack:Fire", "RangedAttack:Ice"];
    "Twinrova: taunt before ice feint", WITCH, "RangedAttack:1FeintIce" => ["Provoke", "RangedAttack:1FeintIce"];
    "Volvagia: rocks then flame", &["DungeonBoss_Volvagia"], "HoverBasicAttack" => ["HoverBasicAttack", "HoverRangedAttack"];
    "Wolfos: howl then pounce", WOLVES, "BasicAttack" => ["Provoke", "BasicAttack"];
    "Wolfos: leap behind and strike", WOLVES, "BasicAttack" => ["Jump:ToBehind", "BasicAttack"];
    "Wolfos: slash and disengage", WOLVES, "BasicAttack" => ["BasicAttack", "BackFlip"];
}

pub const MAX_CHAIN_FRAMES: i32 = 480;
const EST_STEP_FRAMES: i32 = 90;
const PLAY_ALL: i32 = 1;
const ENTRY: u8 = 4;

pub fn estimate_frames(step_count: usize, gap: i32, recovery: i32) -> i32 {
    let n: i32 = i32::try_from(step_count).unwrap_or(i32::MAX);
    let gaps: i32 = n.saturating_sub(1).saturating_mul(gap);
    n.saturating_mul(EST_STEP_FRAMES).saturating_add(gaps).saturating_add(recovery)
}

impl Chain {
    fn fits(&self, base: &str) -> bool {
        self.bases.is_empty() || self.bases.contains(&base.trim_start_matches("Enemy_"))
    }
}

pub(crate) fn available(es: &[Entry], r: &R, editing: Option<&str>) -> Vec<J> {
    let Ok(n): Result<Names, Fail> = Names::of(es, r) else { return Vec::new() };
    let Some(path): Option<String> = n.root else { return Vec::new() };
    let Ok(e): Result<&Entry, Fail> = find_entry(es, &path) else { return Vec::new() };
    let Ok(a): Res<Ainb> = Ainb::parse(&e.data) else { return Vec::new() };
    let taken: BS<&str> = r.changes.iter().filter_map(|op| {
        let Op::Behavior { id, card, values }: &Op = op else { return None };
        if card != CARD.id || Some(id.as_str()) == editing {
            return None;
        }
        if let Some(J::Str(t)) = raw_val(values, "trigger")
            && !t.is_empty()
        {
            return Some(t.as_str());
        }
        let name: &str = match raw_val(values, "move") {
            Some(J::Str(s)) => s,
            _ => MOVES[0].name,
        };
        MOVES.iter().find(|m| m.name == name).map(|m| m.trigger)
    }).collect();
    MOVES.iter().filter(|m| m.fits(&r.base) && !taken.contains(m.trigger) && m.steps.iter().all(|s| a.cmd_root(s).is_some()))
        .map(|m| J::from(m.name)).collect()
}

#[cfg(test)]
pub(super) fn cases() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static [&'static str])> {
    MOVES.iter().flat_map(|m| {
        let bases: &[&str] = if m.bases.is_empty() { &["Stalchild"] } else { m.bases };
        bases.iter().map(move |&b| (m.name, b, m.trigger, m.steps))
    })
}

const BB_TABLE_PREFIX: &str = "Component/Blackboard/BlackboardParamTable/";
const UNBUSY: &str = "SelectorGenericForceResultOneToOne";
const BB_GET_BOOL: &str = "QueryBlackboardGetBoolNoError";

pub(super) const CARD: BehaviorCardDef = BehaviorCardDef {
    id: "attack_chain",
    name: "Attack Chain",
    summary: "Choose a sequence for the base enemy. Its normal attack decision starts the move. Each sequence ends with a chance to retaliate.",
    params: &[
        ParamDef { key: "move", title: "Sequence", unit: Unit::Text, ty: Type::Str, default: CHOICES[0], tried: Tried::No, choices: CHOICES, note: "Use one sequence per attack. Any requires a basic attack." },
        ParamDef { key: "trigger", title: "Trigger action", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Action command that starts a custom JSON chain." },
        ParamDef { key: "steps", title: "Chain steps", unit: Unit::Text, ty: Type::StrList, default: ParamDefault::StrList(&[]), tried: Tried::No, choices: &[], note: "Ordered list of ActionRoot commands to run in sequence." },
        ParamDef { key: "gap", title: "Between actions", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(6), tried: Tried::No, choices: &[], note: "0 to 90 frames after each action except the last." },
        ParamDef { key: "gap_as", title: "Between-action AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ASCommand played during each inter-step gap (for example Attack)." },
        ParamDef { key: "recovery", title: "Opening", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(36), tried: Tried::No, choices: &[], note: "12 to 120 extra frames after the last action." },
        ParamDef { key: "recover_as", title: "Opening AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ASCommand played during the opening instead of holding the last pose (for example Wait)." },
        ParamDef { key: "rush_from", title: "Rush from frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to disable, or 1 to 300 frames into each non-last step before speeding up." },
        ParamDef { key: "rush_rate", title: "Rush rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "0.2 to 4.0 playback rate applied after Rush from on each non-last step." },
        ParamDef { key: "cut", title: "Step cut frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to disable, or 1 to 300 frames to cut each non-last step short." },
        ParamDef { key: "cut_last", title: "Last step cut frame", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "0 to disable, or 1 to 300 frames to cap the last step." },
        ParamDef { key: "lead_rate", title: "Follow-up lead rate", unit: Unit::Ratio, ty: Type::F32, default: ParamDefault::F32(1.0), tried: Tried::No, choices: &[], note: "0.5 to 4.0 playback rate applied to the start of follow-up steps when Lead frames is set." },
        ParamDef { key: "lead_as", title: "Lead pose AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional ASCommand played for Lead frames before the first step (for example Intimidation). Cannot be used with Follow-up lead rate." },
        ParamDef { key: "lead_frames", title: "Lead frames", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::No, choices: &[], note: "With a Lead pose, its length: 0 to skip it, or 12 to 120 frames. Without one, 0 to disable, or 1 to 120 frames to speed up the start of each step after the first." },
        ParamDef { key: "variation", title: "Variation name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional variation suffix (<verb>:<variation>, any variation in the trigger is replaced) so the vanilla attack stays in the move pool." },
        ParamDef { key: "track", title: "Re-aim each step", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Aim at the target's current position instead of where it stood when the chain began. Needs a variation name and a fight graph that invokes the attack itself." },
        ParamDef { key: "tune", title: "Last step tuning", unit: Unit::Text, ty: Type::StrList, default: ParamDefault::StrList(&[]), tried: Tried::No, choices: &[], note: "Optional list of <property>=<0 to 300> values set on a private copy of the last step's modules (for example CurvePlayFrame=34)." },
        ParamDef { key: "chance", title: "Variation chance", unit: Unit::Percent, ty: Type::S32, default: ParamDefault::S32(100), tried: Tried::No, choices: &[], note: "0 to 100 chance to pick the variation when Variation name is set." },
        ParamDef { key: "require_bool", title: "Require blackboard bool", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional BlackboardParamTable bool key gating the trigger command in ActionRoot (for example HasArmor)." },
        ParamDef { key: "require_value", title: "Required bool value", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Required bool value when Require blackboard bool is set." },
        ParamDef { key: "in_action_root", title: "Dispatch in ActionRoot", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Pick variation inside ActionRoot instead of editing LandBattle." },
        ParamDef { key: "ignore_fail", title: "Continue on step failure", unit: Unit::None, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::No, choices: &[], note: "Continue running later steps even if an earlier step returns Failure (for example a missed grab)." },
        ParamDef { key: "retreat_step", title: "Retreat step", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional entry of Chain steps to fly away from the target on a private copy (for example Walk:AfterAttack)." },
        ParamDef { key: "retreat_speed", title: "Retreat speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(6.0), tried: Tried::No, choices: &[], note: "0.5 to 20 when Retreat step is set." },
        ParamDef { key: "retreat_distance", title: "Retreat distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(7.0), tried: Tried::No, choices: &[], note: "1 to 20 metres from the target when Retreat step is set." },
        ParamDef { key: "retreat_frames", title: "Retreat length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(75), tried: Tried::No, choices: &[], note: "1 to 300 frames when Retreat step is set." },
        ParamDef { key: "orbit_step", title: "Orbit step", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::No, choices: &[], note: "Optional entry of Chain steps to fly as a fast banked circle on a private module copy (for example CircleMove:AfterAttack). It must call the circling module directly." },
        ParamDef { key: "orbit_speed", title: "Orbit speed", unit: Unit::MS, ty: Type::F32, default: ParamDefault::F32(6.0), tried: Tried::No, choices: &[], note: "0.5 to 20 when Orbit step is set." },
        ParamDef { key: "orbit_frames", title: "Orbit length", unit: Unit::Frames, ty: Type::S32, default: ParamDefault::S32(110), tried: Tried::No, choices: &[], note: "1 to 300 frames when Orbit step is set." },
        ParamDef { key: "orbit_as", title: "Orbit AS command", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Glide"), tried: Tried::No, choices: &[], note: "ASCommand played while circling. It leans when it reads DirectionAngle." },
        ParamDef { key: "back_hop", title: "Back-hop distance", unit: Unit::M, ty: Type::F32, default: ParamDefault::F32(0.0), tried: Tried::No, choices: &[], note: "0 to disable, or up to 3 metres to play the first step's hop backwards on a private module copy. The first step must call one module, a hop with a MoveDistance." },
    ],
    heap_extra: 0,
};

const RETREAT_HEAP: i32 = 0x8000;
const ORBIT_HEAP: i32 = 0x10000;
const BACK_HOP_HEAP: i32 = 0x8000;
const HOP_DISTANCE: &str = "MoveDistance";

pub(super) fn heap_extra(values: &[(String, J)]) -> i32 {
    let extra = |key: &str, room: i32| if str_or_empty(values, key).is_empty() { 0 } else { room };
    let hop: i32 = if read_f32_or(values, "back_hop", 0.0) > 0.0 { BACK_HOP_HEAP } else { 0 };
    extra("retreat_step", RETREAT_HEAP) + extra("orbit_step", ORBIT_HEAP) + hop
}

fn reverse_hop(a: &mut Ainb, distance: f32) -> Res<bool> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_f32(i, HOP_DISTANCE).is_some()).collect();
    let &[hop] = hits.as_slice() else {
        return Ok(false);
    };
    a.pin_prop_f32(hop, HOP_DISTANCE, -distance)?;
    Ok(true)
}

fn module_calls(a: &Ainb, step: usize) -> Vec<usize> {
    super::feints::input_closure(a, step).into_iter().filter(|&i| a.el_type(i) == 0 && a.el_name(i).ends_with(".module")).collect()
}

fn back_hop_step(a: &mut Ainb, step: usize, seed: &str, module: &str) -> Res<usize> {
    let copy: usize = tuned_copy(a, step, &[], seed)?.ok_or(E::Format("The back hop step is empty"))?;
    let calls: Vec<usize> = module_calls(a, copy);
    let &[call] = calls.as_slice() else {
        return Err(E::Format("The back hop step must call one module"));
    };
    rename(a, call, stem(module));
    if !files(a).contains(&file(module)) {
        super::poe::add_modc(a, file(module))?;
    }
    Ok(copy)
}

fn str_or_empty<'a>(values: &'a [(String, J)], key: &str) -> &'a str {
    match raw_val(values, key) {
        Some(J::Str(s)) => s.as_str(),
        _ => "",
    }
}

pub(super) fn pose(a: &mut Ainb, seed: &str, frames: i32, command: &str) -> Res<usize> {
    let t: usize = a.add_node(&super::feints::counter(&format!("{seed} timer"), frames as f32))?;
    let cmd: u32 = a.pool.add(command);
    let empty: u32 = a.pool.add("");
    let mv: usize = a.add_node(&super::feints::build_play(&format!("{seed} anim"), cmd, empty, false))?;
    a.add_node(&super::feints::timed(seed, &[t, mv]))
}

pub(super) fn bool_gate(a: &mut Ainb, seed: &str, key: &str, want: bool, yes: usize, no: usize) -> Res<usize> {
    let bb_key: Vec<u8> = a.pool.add(key).to_le_bytes().to_vec();
    let q: usize = a.add_node(
        &Spec::query(BB_GET_BOOL, &format!("{seed} bb {key}"))
            .prop(0, "BlackboardType", 1i32.to_le_bytes().to_vec())
            .prop(3, "BlackboardKey", bb_key)
            .out(1, "Bool"),
    )?;
    let (t_branch, f_branch): (usize, usize) = if want { (yes, no) } else { (no, yes) };
    let gate_seed: String = format!("{seed} bb gate");
    let mut sw: Spec = hook::switch(&gate_seed, q, t_branch, f_branch);
    for x in sw.props.iter_mut().filter(|x| x.1 == "IsNoSelectWhenChildBusy") {
        x.2 = hook::flag(true);
    }
    a.add_node(&sw)
}

pub(super) fn unbusy<'a>(seed: &'a str, kid: usize) -> Spec<'a> {
    Spec::node(UNBUSY, seed)
        .prop(0, "ForceResultFromBusy", 0i32.to_le_bytes().to_vec())
        .prop(0, "ForceResultFromFailure", 3i32.to_le_bytes().to_vec())
        .prop(0, "ForceResultFromNone", 0i32.to_le_bytes().to_vec())
        .prop(0, "ForceResultFromSuccess", 2i32.to_le_bytes().to_vec())
        .prop(1, "NoChangeWhenChildIsBusy", hook::flag(false))
        .prop(1, "SelectChildOnEnterOnly", hook::flag(false))
        .kid(kid, "Execute")
}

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

pub(super) fn parse_tune(s: &str) -> Option<(&str, f32)> {
    let (key, raw): (&str, &str) = s.split_once('=')?;
    let v: f32 = raw.parse::<f32>().ok()?;
    let named: bool = !key.is_empty() && key.len() <= 64 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    (named && (0.0..=300.0).contains(&v)).then_some((key, v))
}

pub(super) fn tuned_copy(a: &mut Ainb, step: usize, tune: &[(&str, f32)], seed: &str) -> Res<Option<usize>> {
    let snap: Ainb = a.clone();
    let ids: Vec<usize> = super::feints::input_closure(&snap, step);
    let lone: Ainb = super::feints::trim_plugs(&snap, &ids)?;
    let copied: Vec<usize> = crate::ainb::graft::graft(a, &lone, &ids, seed)?;
    for &i in &copied {
        a.els[i][ROLE] &= !ENTRY;
    }
    for &(key, v) in tune {
        let hits: Vec<usize> = copied.iter().copied().filter(|&i| a.prop_f32(i, key).is_some()).collect();
        if hits.is_empty() {
            return Ok(None);
        }
        for i in hits {
            a.pin_prop_f32(i, key, v)?;
        }
    }
    Ok(copied.first().copied())
}

pub(super) fn find_bb_bool_table(es: &[Entry], st: &State, key: &str) -> Option<String> {
    for e in es {
        if !e.name.starts_with(BB_TABLE_PREFIX) || !e.name.ends_with(".bgyml") {
            continue;
        }
        let Ok(by) = By::parse(&e.data) else {
            continue;
        };
        let has_key: bool = by
            .root
            .get("BlackboardParamBoolArray")
            .and_then(Nd::as_arr)
            .is_some_and(|arr| arr.iter().any(|item| item.get("BBKey").and_then(Nd::as_str) == Some(key)));
        if has_key {
            let path: &str = st.bymls.get(&e.name).map(|(dst, _)| dst.as_str()).unwrap_or(&e.name);
            return Some(pk::work(path));
        }
    }
    None
}

pub(super) fn check_values(values: &[(String, J)]) -> Result<(), Refusal> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_card(CARD.id);
    let gap: i32 = read_s32_or(values, "gap", 6);
    let recovery: i32 = read_s32_or(values, "recovery", 36);
    let chance: i32 = read_s32_or(values, "chance", 100);
    let rush_from: i32 = read_s32_or(values, "rush_from", 0);
    let rush_rate: f32 = read_f32_or(values, "rush_rate", 1.0);
    let cut: i32 = read_s32_or(values, "cut", 0);
    let cut_last: i32 = read_s32_or(values, "cut_last", 0);
    let lead_rate: f32 = read_f32_or(values, "lead_rate", 1.0);
    let lead_frames: i32 = read_s32_or(values, "lead_frames", 0);
    let lead_as: &str = str_or_empty(values, "lead_as");
    if !(0..=90).contains(&gap) || !(12..=120).contains(&recovery) || !(0..=100).contains(&chance) {
        return Err(refuse("Use 0 to 90 frames between actions, 12 to 120 for the opening, and 0 to 100 for chance".into()));
    }
    if !(0..=300).contains(&rush_from) || !(0..=300).contains(&cut) || !(0..=300).contains(&cut_last) || !(0.2..=4.0).contains(&rush_rate) {
        return Err(refuse("Use 0 to 300 for rush_from, cut, and cut_last, and 0.2 to 4.0 for rush_rate".into()));
    }
    if !(0..=120).contains(&lead_frames) || !(0.5..=4.0).contains(&lead_rate) {
        return Err(refuse("Use 0 to 120 for lead_frames and 0.5 to 4.0 for lead_rate".into()));
    }
    if !lead_as.is_empty() {
        if lead_as.len() > 64 || !lead_as.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refuse(format!("Invalid lead_as command {lead_as:?}")));
        }
        if (1..12).contains(&lead_frames) {
            return Err(refuse("Use 0 or 12 to 120 for lead_frames when lead_as is set".into()));
        }
        if (lead_rate - 1.0).abs() > 1e-4 {
            return Err(refuse("lead_as and lead_rate both use lead_frames, so set only one of them".into()));
        }
    }
    if cut > 0 && rush_from > 0 && rush_from >= cut {
        return Err(refuse("rush_from must be less than cut".into()));
    }
    let recover_as: &str = match raw_val(values, "recover_as") {
        Some(J::Str(s)) => s.as_str(),
        _ => "",
    };
    if !recover_as.is_empty() && (recover_as.len() > 64 || !recover_as.bytes().all(|b| b.is_ascii_graphic())) {
        return Err(refuse(format!("Invalid recover_as command {recover_as:?}")));
    }
    let require_bool: &str = match raw_val(values, "require_bool") {
        Some(J::Str(s)) => s.as_str(),
        _ => "",
    };
    let variation: &str = match raw_val(values, "variation") {
        Some(J::Str(s)) => s.as_str(),
        _ => "",
    };
    if !require_bool.is_empty() {
        if require_bool.len() > 64 || !require_bool.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(refuse(format!("Invalid require_bool key {require_bool:?}")));
        }
        if !variation.is_empty() {
            return Err(refuse("require_bool gates the trigger command directly and requires an empty variation".into()));
        }
    }
    if matches!(raw_val(values, "track"), Some(J::Bool(true))) && variation.is_empty() {
        return Err(refuse("track requires a non-empty variation name".into()));
    }
    if let Some(J::Arr(xs)) = raw_val(values, "tune") {
        for x in xs {
            let s: &str = x.as_str().unwrap_or("");
            parse_tune(s).ok_or_else(|| refuse(format!("Invalid tune entry {s:?}: use <property>=<0 to 300>")))?;
        }
    }
    let trigger: &str = match raw_val(values, "trigger") {
        Some(J::Str(s)) => s.as_str(),
        _ => "",
    };
    let steps: Vec<&str> = match raw_val(values, "steps") {
        Some(J::Arr(xs)) => xs.iter().filter_map(J::as_str).collect(),
        _ => Vec::new(),
    };
    for key in ["retreat_step", "orbit_step"] {
        let step: &str = str_or_empty(values, key);
        if !step.is_empty() && !steps.contains(&step) {
            return Err(refuse(format!("{key} {step} is not in the steps list")));
        }
    }
    if !str_or_empty(values, "retreat_step").is_empty() && str_or_empty(values, "retreat_step") == str_or_empty(values, "orbit_step") {
        return Err(refuse("retreat_step and orbit_step must be different steps".into()));
    }
    let speeds: bool = ["retreat_speed", "orbit_speed"].iter().all(|k| (0.5..=20.0).contains(&read_f32_or(values, k, 6.0)));
    let lengths: bool = ["retreat_frames", "orbit_frames"].iter().all(|k| (1..=300).contains(&read_s32_or(values, k, 75)));
    if !speeds || !lengths || !(1.0..=20.0).contains(&read_f32_or(values, "retreat_distance", 7.0)) {
        return Err(refuse("Use 0.5 to 20 for retreat_speed and orbit_speed, 1 to 300 for their frames, and 1 to 20 for retreat_distance".into()));
    }
    if let Some(J::Str(s)) = raw_val(values, "orbit_as")
        && (s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_graphic()))
    {
        return Err(refuse(format!("Invalid orbit_as command {s:?}")));
    }
    let back_hop: f32 = read_f32_or(values, "back_hop", 0.0);
    if !(0.0..=3.0).contains(&back_hop) {
        return Err(refuse("Use 0 to 3 metres for back_hop".into()));
    }
    if back_hop > 0.0 && steps.first().is_some_and(|s| ["retreat_step", "orbit_step"].iter().any(|k| str_or_empty(values, k) == *s)) {
        return Err(refuse("back_hop cannot share the first step with retreat_step or orbit_step".into()));
    }
    let step_count: usize = if !trigger.is_empty() || !steps.is_empty() {
        if trigger.is_empty() {
            return Err(refuse("attack_chain with steps requires a non-empty trigger".into()));
        }
        if steps.is_empty() || steps.iter().any(|s| s.is_empty()) {
            return Err(refuse("attack_chain with trigger requires a non-empty steps list".into()));
        }
        steps.len()
    } else {
        let name: &str = match raw_val(values, "move") {
            Some(J::Str(s)) => s.as_str(),
            _ => MOVES[0].name,
        };
        let Some(m) = MOVES.iter().find(|m| m.name == name) else {
            return Err(refuse(format!("Unknown attack chain: {name}")));
        };
        m.steps.len()
    };
    let lead_pose: i32 = if lead_as.is_empty() { 0 } else { lead_frames };
    let total: i32 = estimate_frames(step_count, gap, recovery).saturating_add(lead_pose);
    if total > MAX_CHAIN_FRAMES {
        return Err(refuse(format!("attack_chain estimated {total} frames exceeds {MAX_CHAIN_FRAMES} frame (8 s) cap")));
    }
    Ok(())
}

pub(super) fn original_graph(es: &[Entry], rf: &mut Romfs, st: &State, path: &str) -> Result<Ainb, Fail> {
    if let Some(e) = es.iter().find(|e| e.name == path) {
        return Ok(Ainb::parse(&e.data)?);
    }
    let global: Vec<Entry> = read_global(rf, st)?;
    Ok(Ainb::parse(&find_entry(&global, path)?.data)?)
}

pub(super) fn apply(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, at: usize, values: &[(String, J)]) -> Result<(), Fail> {
    let refuse = |why: String| Refusal::new(Kind::BadValue, why).at_change(at).at_card(CARD.id);
    check_values(values).map_err(|e| e.at_change(at))?;
    let gap: i32 = param_s32(&CARD, values, "gap", at)?;
    let gap_as: String = param_str(&CARD, values, "gap_as", at)?;
    let recovery: i32 = param_s32(&CARD, values, "recovery", at)?;
    let recover_as: String = param_str(&CARD, values, "recover_as", at)?;
    let rush_from: i32 = param_s32(&CARD, values, "rush_from", at)?;
    let rush_rate: f32 = param_f32(&CARD, values, "rush_rate", at)?;
    let cut: i32 = param_s32(&CARD, values, "cut", at)?;
    let cut_last: i32 = param_s32(&CARD, values, "cut_last", at)?;
    let lead_rate: f32 = param_f32(&CARD, values, "lead_rate", at)?;
    let lead_frames: i32 = param_s32(&CARD, values, "lead_frames", at)?;
    let lead_as: String = param_str(&CARD, values, "lead_as", at)?;
    let track: bool = param_bool(&CARD, values, "track", at)?;
    let tune_in: Vec<String> = param_str_list(&CARD, values, "tune", at)?;
    let tune: Vec<(&str, f32)> = tune_in.iter().filter_map(|s| parse_tune(s)).collect();
    let variation: String = param_str(&CARD, values, "variation", at)?;
    let chance: i32 = param_s32(&CARD, values, "chance", at)?;
    let require_bool: String = param_str(&CARD, values, "require_bool", at)?;
    let require_value: bool = param_bool(&CARD, values, "require_value", at)?;
    let in_action_root: bool = param_bool(&CARD, values, "in_action_root", at)?;
    let ignore_fail: bool = param_bool(&CARD, values, "ignore_fail", at)?;
    let trigger_in: String = param_str(&CARD, values, "trigger", at)?;
    let steps_in: Vec<String> = param_str_list(&CARD, values, "steps", at)?;
    let (label, trigger, step_cmds): (String, String, Vec<String>) = if !trigger_in.is_empty() || !steps_in.is_empty() {
        (format!("chain:{trigger_in}:{variation}"), trigger_in, steps_in)
    } else {
        let name: String = param_str(&CARD, values, "move", at)?;
        let m: &Chain = MOVES.iter().find(|m| m.name == name).ok_or_else(|| refuse(format!("Unknown attack chain: {name}")))?;
        if !m.fits(&n.base) {
            return Err(refuse(format!("{name} does not fit {}", n.base)).into());
        }
        (name, m.trigger.to_string(), m.steps.iter().map(|s| (*s).to_string()).collect())
    };
    if !require_bool.is_empty() && find_bb_bool_table(es, st, &require_bool).is_none() {
        return Err(refuse(format!("{} has no BlackboardParamTable bool {require_bool}", n.base)).into());
    }
    let (path, _): (String, String) = ensure_bsa_slot_ainb(es, rf, n, st, "ActionSlotMainAin", at, CARD.id)?;
    let original: Ainb = original_graph(es, rf, st, &path)?;
    let retreat_cmd: String = param_str(&CARD, values, "retreat_step", at)?;
    let retreat: super::flight::Retreat = super::flight::Retreat {
        speed: param_f32(&CARD, values, "retreat_speed", at)?,
        distance: param_f32(&CARD, values, "retreat_distance", at)?,
        frames: param_s32(&CARD, values, "retreat_frames", at)?,
    };
    let orbit_cmd: String = param_str(&CARD, values, "orbit_step", at)?;
    let orbit: Option<super::flight::Orbit> = if orbit_cmd.is_empty() {
        None
    } else {
        let el: usize = original.cmd_root(&orbit_cmd).ok_or_else(|| refuse(format!("{} has no {orbit_cmd} action", n.base)))?;
        let tag: &str = if variation.is_empty() { "Orbit" } else { &variation };
        let speed: f32 = param_f32(&CARD, values, "orbit_speed", at)?;
        let module: String = super::flight::orbit_module(es, rf, n, st, original.el_name(el), tag, speed)?
            .ok_or_else(|| refuse(format!("{orbit_cmd} is not a circling module that can be copied")))?;
        Some(super::flight::Orbit {
            module,
            pose: param_str(&CARD, values, "orbit_as", at)?,
            frames: param_s32(&CARD, values, "orbit_frames", at)?,
        })
    };
    let back_hop: f32 = param_f32(&CARD, values, "back_hop", at)?;
    let hop_module: Option<String> = match step_cmds.first() {
        Some(cmd) if back_hop > 0.0 => {
            let el: usize = original.cmd_root(cmd).ok_or_else(|| refuse(format!("{} has no {cmd} action", n.base)))?;
            let tag: String = if variation.is_empty() { "backhop".to_string() } else { format!("{variation}_backhop") };
            let calls: Vec<usize> = module_calls(&original, el);
            let &[call] = calls.as_slice() else {
                return Err(refuse(format!("{cmd} must call one hop module with a {HOP_DISTANCE} for back_hop")).into());
            };
            let module: String = super::flight::copy_module(es, rf, n, st, original.el_name(call), &tag, |m| reverse_hop(m, back_hop))?
                .ok_or_else(|| refuse(format!("{cmd} does not call a hop module with one {HOP_DISTANCE} that can be copied")))?;
            Some(module)
        }
        _ => None,
    };
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&path).ok_or(E::Format("Missing attack graph"))?;
    let resolve_root = |graph: &Ainb, cmd: &str| -> Result<usize, Refusal> {
        original.cmd_root(cmd).or_else(|| graph.cmd_root(cmd)).ok_or_else(|| refuse(format!("{} has no {cmd} action", n.base)))
    };
    let trig_root: usize = resolve_root(a, &trigger)?;
    if variation.is_empty() && a.cmd_root(&trigger) != Some(trig_root) {
        return Err(refuse(format!("{trigger} already has a different sequence")).into());
    }
    let step_roots: Vec<usize> = step_cmds.iter().map(|cmd| resolve_root(a, cmd)).collect::<Result<Vec<usize>, Refusal>>()?;
    let last_idx: usize = step_cmds.len().saturating_sub(1);
    let mut steps: Vec<usize> = Vec::new();
    if !lead_as.is_empty() && lead_frames > 0 {
        steps.push(pose(a, &format!("{label} lead pose"), lead_frames, &lead_as)?);
    }
    for (i, cmd) in step_cmds.iter().enumerate() {
        if i > 0 && gap > 0 {
            if gap_as.is_empty() {
                steps.push(hook::counter_node(a, &format!("{label} gap {i}"), gap as f32)?);
            } else {
                steps.push(pose(a, &format!("{label} gap {i}"), gap, &gap_as)?);
            }
        }
        let mut step_node: usize = step_roots[i];
        if *cmd == retreat_cmd {
            if !super::flight::can_retreat(a, step_node) {
                return Err(refuse(format!("{cmd} cannot fly to a given position")).into());
            }
            step_node = super::flight::retreat_step(a, step_node, &format!("{label} step {i} retreat"), &retreat)?;
        } else if let Some(o) = orbit.as_ref()
            && *cmd == orbit_cmd
        {
            step_node = super::flight::orbit_step(a, step_node, &format!("{label} step {i} orbit"), o)?;
        }
        if i == 0
            && let Some(module) = hop_module.as_ref()
        {
            step_node = back_hop_step(a, step_node, &format!("{label} back hop"), module)?;
        }
        if i == last_idx && !tune.is_empty() {
            step_node = tuned_copy(a, step_node, &tune, &format!("{label} tuned step"))?
                .ok_or_else(|| refuse(format!("{cmd} lacks a property named in tune {tune_in:?}")))?;
        }
        if i > 0 && lead_frames > 0 && (lead_rate - 1.0).abs() > 1e-4 {
            let lt: usize = a.add_node(&super::feints::counter(&format!("{label} step {i} lead timer"), lead_frames as f32))?;
            let lr: usize = a.add_node(&super::feints::rate(&format!("{label} step {i} lead rate"), lead_rate))?;
            let lp: usize = a.add_node(&super::feints::timed(&format!("{label} step {i} lead boost"), &[lt, lr]))?;
            let li: usize = a.add_node(&Spec::node(super::feints::IDLE, &format!("{label} step {i} lead idle")))?;
            let lseq: usize = a.add_node(&super::feints::run_of(&format!("{label} step {i} lead"), &[lp, li], false))?;
            step_node = a.add_node(&super::feints::timed(&format!("{label} step {i} lead par"), &[step_node, lseq]))?;
        }
        if i < last_idx && (cut > 0 || rush_from > 0) {
            let mut kids: Vec<usize> = Vec::new();
            if cut > 0 {
                kids.push(a.add_node(&super::feints::counter(&format!("{label} step {i} cut"), cut as f32))?);
                let wrapped: usize = a.add_node(&unbusy(&format!("{label} step {i} unbusy"), step_node))?;
                kids.push(wrapped);
            } else {
                kids.push(step_node);
            }
            if rush_from > 0 {
                let wait_rush: usize = a.add_node(&super::feints::counter(&format!("{label} step {i} rush wait"), rush_from as f32))?;
                let fast: usize = a.add_node(&super::feints::rate(&format!("{label} step {i} rush rate"), rush_rate))?;
                let rush_seq: usize = a.add_node(&super::feints::run_of(&format!("{label} step {i} rush"), &[wait_rush, fast], false))?;
                kids.push(rush_seq);
            }
            steps.push(a.add_node(&super::feints::timed(&format!("{label} step {i} timed"), &kids))?);
        } else if i == last_idx && cut_last > 0 {
            let cap: usize = a.add_node(&super::feints::counter(&format!("{label} last cut"), cut_last as f32))?;
            let capped: usize = a.add_node(&unbusy(&format!("{label} last unbusy"), step_node))?;
            steps.push(a.add_node(&super::feints::timed(&format!("{label} last timed"), &[cap, capped]))?);
        } else {
            steps.push(step_node);
        }
    }
    if recover_as.is_empty() {
        steps.push(hook::counter_node(a, &format!("{label} opening"), recovery as f32)?);
    } else {
        steps.push(pose(a, &format!("{label} opening"), recovery, &recover_as)?);
    }
    let entry: usize = hook::sequence(a, &label, &steps)?;
    if ignore_fail {
        a.set_prop_s32(entry, "PlayPolicy", PLAY_ALL)?;
    }
    if variation.is_empty() {
        let cmd_entry: usize = if require_bool.is_empty() {
            entry
        } else {
            let orig_root: usize = trig_root;
            bool_gate(a, &label, &require_bool, require_value, entry, orig_root)?
        };
        crate::ainb::graft::set_command(a, &trigger, cmd_entry)?;
        Ok(())
    } else {
        let base_verb: &str = trigger.split_once(':').map(|(v, _)| v).unwrap_or(trigger.as_str());
        let full_cmd: String = format!("{base_verb}:{variation}");
        if !crate::ainb::graft::valid_command_name(&full_cmd) || variation.contains(':') {
            return Err(refuse(format!("Invalid chain variation name {full_cmd:?}")).into());
        }
        if a.cmd_root(&full_cmd).is_some() {
            return Err(refuse(format!("{full_cmd} already exists in ActionRoot")).into());
        }
        crate::ainb::graft::add_command(a, &full_cmd, entry, &format!("{label} cmd"))?;
        if in_action_root {
            super::feints::dispatch_in_root(a, &trigger, &format!("{} root {label}", n.enemy), &[entry], chance)?;
            return Ok(());
        }
        let specs: Vec<(String, i32, f32)> = vec![(variation.clone(), 0, 1.0)];
        if !super::feints::patch_dispatch(es, rf, n, st, &trigger, &variation, &specs, chance, None, track, None)? {
            return Err(refuse(format!("LandBattle has no {trigger} invoke or ActionVerbContainerSelector entry")).into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::apply::{apply as apply_recipe, Applied};
    use crate::fight::recipe::{check, parse, Layers, Recipe};

    #[test]
    fn feat_dark_link_enhanced_moves_apply_cleanly_to_vanilla_and_clone() {
        let Some(dir): Option<std::path::PathBuf> = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_MiddleBoss_DarkLink")).unwrap()).unwrap();
        let layers: Layers = Layers::enhanced(true);
        for raw in [
            include_str!("../../../../../../data/behaviors/Enemy_MiddleBoss_DarkLink.json"),
            include_str!("../../../../../../data/behaviors/Enemy_C_DarkLink.json"),
        ] {
            let r: Recipe = layers.resolve(&parse(raw).unwrap()).unwrap();
            let enemy: &str = &r.enemy;
            let ap: Applied = apply_recipe(&es, &r, &mut rf).unwrap();
            let action_path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
            let action: Ainb = Ainb::parse(&find_entry(&ap.entries, action_path).unwrap().data).unwrap();
            let findings: Vec<String> = audit(&action);
            assert!(findings.is_empty(), "{enemy} action audit: {findings:?}");
            let selectors: Vec<By> = ap
                .entries
                .iter()
                .filter(|e| ap.own.contains(&e.name) && e.name.starts_with("Game/BSA/ActionVerbContainerSelector/"))
                .map(|e| By::parse(&e.data).unwrap())
                .collect();
            for (trigger, variation) in [
                ("Charge", "FlankLeft"),
                ("Charge", "FlankRight"),
                ("Charge", "RollCut"),
                ("BasicAttack", "Spin"),
                ("BasicAttack", "Fade"),
                ("BasicAttack", "FadeLeap"),
            ] {
                let command: String = format!("{trigger}:{variation}");
                assert!(action.cmd_root(&command).is_some(), "{enemy} missing {command}");
                let hash: u32 = murmur3_32(trigger.as_bytes(), 0);
                let picked: bool = selectors
                    .iter()
                    .filter_map(|y| y.root.get("ActionVerbContainers").and_then(Nd::as_arr))
                    .flatten()
                    .filter_map(|c| c.get("ActionList").and_then(Nd::as_arr))
                    .flatten()
                    .any(|item| {
                        let verb: Option<u32> = match item.get("ActionVerb") {
                            Some(Nd::U32(v)) => Some(*v),
                            Some(Nd::I32(v)) => Some(*v as u32),
                            _ => None,
                        };
                        verb == Some(hash) && item.get("ActionVerbVariation").and_then(Nd::as_str) == Some(variation)
                    });
                assert!(picked, "{enemy} selectors never pick {command}");
            }
            let dmg_entry: &Entry = ap
                .entries
                .iter()
                .find(|e| ap.own.contains(&e.name) && e.name.starts_with("Life/DamageParameters/"))
                .unwrap();
            let dmg_doc: By = By::parse(&dmg_entry.data).unwrap();
            let Nd::Hash(rates) = dmg_doc
                .root
                .get("ExternalDamageParameters")
                .unwrap()
                .get("DamageRates")
                .unwrap()
            else {
                panic!("{enemy} DamageRates is not a hash map");
            };
            for (weapon, expected) in [
                ("SlingshotBullet", 0.0f32),
                ("Boomerang", 0.0f32),
                ("Arrow", 1.0f32),
                ("Hookshot", 1.0f32),
            ] {
                let key: u32 = murmur3_32(weapon.as_bytes(), 0);
                let val: Option<&Nd> = rates.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
                assert_eq!(val, Some(&Nd::F32(expected)), "{enemy} DamageRates/{weapon}");
            }
        }
        let normal_layers: Layers = Layers::enhanced(false);
        let clone_normal: Recipe = normal_layers
            .resolve(&parse(include_str!("../../../../../../data/behaviors/Enemy_C_DarkLink.json")).unwrap())
            .unwrap();
        let ap_clone_normal: Applied = apply_recipe(&es, &clone_normal, &mut rf).unwrap();
        let dmg_entry: &Entry = ap_clone_normal
            .entries
            .iter()
            .find(|e| ap_clone_normal.own.contains(&e.name) && e.name.starts_with("Life/DamageParameters/"))
            .unwrap();
        let dmg_doc: By = By::parse(&dmg_entry.data).unwrap();
        let Nd::Hash(rates) = dmg_doc
            .root
            .get("ExternalDamageParameters")
            .unwrap()
            .get("DamageRates")
            .unwrap()
        else {
            panic!("Enemy_C_DarkLink (normal) DamageRates is not a hash map");
        };
        for (weapon, expected) in [
            ("SlingshotBullet", 0.0f32),
            ("Boomerang", 0.0f32),
            ("Arrow", 1.0f32),
            ("Hookshot", 1.0f32),
        ] {
            let key: u32 = murmur3_32(weapon.as_bytes(), 0);
            let val: Option<&Nd> = rates.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
            assert_eq!(val, Some(&Nd::F32(expected)), "Enemy_C_DarkLink (normal) DamageRates/{weapon}");
        }
    }

    #[test]
    fn feat_json_attack_chain_parses_and_checks_trigger_and_steps() {
        let raw: &str = r#"{
            "format": 2,
            "enemy": "Enemy_IronKnuckle_White",
            "base": "Enemy_IronKnuckle_White",
            "changes": [
                {
                    "op": "behavior",
                    "id": "combo",
                    "card": "attack_chain",
                    "values": {
                        "trigger": "BasicAttack",
                        "steps": ["BasicAttack", "LargeAttack"],
                        "gap": 6,
                        "recovery": 36
                    }
                }
            ]
        }"#;
        let r: Recipe = parse(raw).unwrap();
        check(&r).unwrap();
        assert!(estimate_frames(2, 6, 36) <= MAX_CHAIN_FRAMES);
    }

    #[test]
    fn feat_attack_chain_refuses_chains_over_480_frames() {
        let raw: &str = r#"{
            "format": 2,
            "enemy": "Enemy_IronKnuckle_White",
            "base": "Enemy_IronKnuckle_White",
            "changes": [
                {
                    "op": "behavior",
                    "id": "too_long",
                    "card": "attack_chain",
                    "values": {
                        "trigger": "BasicAttack",
                        "steps": ["BasicAttack", "LargeAttack", "BasicAttack", "LargeAttack", "BasicAttack", "LargeAttack"],
                        "gap": 6,
                        "recovery": 36
                    }
                }
            ]
        }"#;
        let r: Recipe = parse(raw).unwrap();
        let err: Refusal = check(&r).unwrap_err();
        assert_eq!(err.kind, Kind::BadValue);
        assert!(err.text.contains("480") && err.text.contains("8 s"), "{}", err.text);
    }

    #[test]
    fn feat_attack_chain_requires_both_trigger_and_steps_when_custom() {
        let only_steps: Vec<(String, J)> = vec![("steps".to_string(), J::Arr(vec![J::from("BasicAttack")]))];
        assert_eq!(check_values(&only_steps).unwrap_err().kind, Kind::BadValue);
        let only_trigger: Vec<(String, J)> = vec![("trigger".to_string(), J::from("BasicAttack"))];
        assert_eq!(check_values(&only_trigger).unwrap_err().kind, Kind::BadValue);
    }

    #[test]
    fn feat_attack_chain_validates_tune_entries_and_track() {
        assert_eq!(parse_tune("CurvePlayFrame=34"), Some(("CurvePlayFrame", 34.0)));
        for bad in ["CurvePlayFrame", "=3", "Curve Frame=3", "CurvePlayFrame=x", "CurvePlayFrame=NaN", "CurvePlayFrame=-1", "CurvePlayFrame=301"] {
            assert_eq!(parse_tune(bad), None, "{bad}");
            let values: Vec<(String, J)> = vec![("tune".to_string(), J::Arr(vec![J::from(bad)]))];
            assert_eq!(check_values(&values).unwrap_err().kind, Kind::BadValue, "{bad}");
        }
        let track: Vec<(String, J)> = vec![("track".to_string(), J::Bool(true))];
        assert_eq!(check_values(&track).unwrap_err().kind, Kind::BadValue);
    }

    #[test]
    fn feat_attack_chain_validates_retreat_and_orbit_steps_and_budgets_their_heap() {
        let with = |key: &str, v: J| -> Vec<(String, J)> {
            vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("steps".to_string(), J::Arr(vec![J::from("CircleMove"), J::from("Walk:AfterAttack")])),
                ("retreat_step".to_string(), J::from("Walk:AfterAttack")),
                ("orbit_step".to_string(), J::from("CircleMove")),
                (key.to_string(), v),
            ]
        };
        let good: Vec<(String, J)> = with("gap", J::Int(0));
        check_values(&good).unwrap();
        assert_eq!(heap_extra(&good), RETREAT_HEAP + ORBIT_HEAP);
        assert_eq!(heap_extra(&[]), 0);
        for (key, v) in [
            ("retreat_step", J::from("Run")),
            ("orbit_step", J::from("Walk:AfterAttack")),
            ("retreat_speed", J::Num(0.0)),
            ("orbit_speed", J::Num(21.0)),
            ("retreat_distance", J::Num(0.5)),
            ("retreat_frames", J::Int(0)),
            ("orbit_frames", J::Int(301)),
            ("orbit_as", J::from("")),
            ("back_hop", J::Num(-0.5)),
            ("back_hop", J::Num(3.5)),
            ("back_hop", J::Num(1.5)),
        ] {
            assert_eq!(check_values(&with(key, v)).unwrap_err().kind, Kind::BadValue, "{key}");
        }
    }

    #[test]
    fn feat_attack_chain_validates_the_lead_pose_and_counts_it_in_the_cap() {
        let chain = |step_count: usize, extra: &[(&str, J)]| -> Vec<(String, J)> {
            let mut v: Vec<(String, J)> = vec![
                ("trigger".to_string(), J::from("BasicAttack")),
                ("steps".to_string(), J::Arr(vec![J::from("BasicAttack"); step_count])),
                ("gap".to_string(), J::Int(0)),
            ];
            v.extend(extra.iter().map(|(k, x)| (k.to_string(), x.clone())));
            v
        };
        let pose_of = |frames: i64| -> [(&str, J); 2] { [("lead_as", J::from("Intimidation")), ("lead_frames", J::Int(frames))] };
        for frames in [0, 12, 46, 120] {
            check_values(&chain(1, &pose_of(frames))).unwrap();
        }
        for frames in [-1, 1, 11, 121] {
            assert_eq!(check_values(&chain(1, &pose_of(frames))).unwrap_err().kind, Kind::BadValue, "{frames}");
        }
        assert_eq!(check_values(&chain(1, &[("lead_as", J::from("Bad Space")), ("lead_frames", J::Int(46))])).unwrap_err().kind, Kind::BadValue);
        assert_eq!(check_values(&chain(1, &[("lead_as", J::from("Wait")), ("lead_frames", J::Int(46)), ("lead_rate", J::Num(2.0))])).unwrap_err().kind, Kind::BadValue);
        check_values(&chain(2, &[("lead_frames", J::Int(1)), ("lead_rate", J::Num(2.0))])).unwrap();
        check_values(&chain(4, &pose_of(84))).unwrap();
        assert!(check_values(&chain(4, &pose_of(85))).unwrap_err().text.contains("481"));
    }

    #[test]
    fn feat_attack_chain_validates_rush_cut_recover_and_require_bool() {
        let bad_order: Vec<(String, J)> = vec![
            ("rush_from".to_string(), J::Int(100)),
            ("cut".to_string(), J::Int(98)),
        ];
        assert_eq!(check_values(&bad_order).unwrap_err().kind, Kind::BadValue);
        let bad_rate: Vec<(String, J)> = vec![("rush_rate".to_string(), J::Num(5.0))];
        assert_eq!(check_values(&bad_rate).unwrap_err().kind, Kind::BadValue);
        let bad_recover: Vec<(String, J)> = vec![("recover_as".to_string(), J::from("Bad Space"))];
        assert_eq!(check_values(&bad_recover).unwrap_err().kind, Kind::BadValue);
        let bad_req: Vec<(String, J)> = vec![
            ("require_bool".to_string(), J::from("HasArmor")),
            ("variation".to_string(), J::from("Rage")),
        ];
        assert_eq!(check_values(&bad_req).unwrap_err().kind, Kind::BadValue);
        let good: Vec<(String, J)> = vec![
            ("trigger".to_string(), J::from("BasicAttack")),
            ("steps".to_string(), J::Arr(vec![J::from("BasicAttack"), J::from("LargeAttack")])),
            ("rush_from".to_string(), J::Int(115)),
            ("rush_rate".to_string(), J::Num(2.5)),
            ("cut".to_string(), J::Int(144)),
            ("lead_rate".to_string(), J::Num(2.0)),
            ("lead_frames".to_string(), J::Int(18)),
            ("recover_as".to_string(), J::from("Wait")),
            ("require_bool".to_string(), J::from("HasArmor")),
            ("require_value".to_string(), J::Bool(false)),
        ];
        check_values(&good).unwrap();
    }
}
