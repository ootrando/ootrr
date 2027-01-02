use std::collections::BTreeSet as BS;

use super::{
    bsa_ainb_path, ensure_bsa_slot_ainb, ensure_global_or_pack_ainb, find_entry, param_bool, param_s32, param_str, repoint_module_including_global_brain, BehaviorCardDef, ParamDef, ParamDefault,
};
use crate::ainb::build::{Spec, LINKED, PTR};
use crate::ainb::{Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::floormaster_mini::stem;
use crate::custom_enemies::pack as pk;
use crate::difficulty::hook;
use crate::error::{Error as E, Res};
use crate::fight::apply::{refd_opt, resolve_graph, Fail, Names, State, BB_TABLE, DAMAGE_RATES};
use crate::fight::cards::{Tried, Type, Unit};
use crate::fight::recipe::{Graph, Kind, Refusal};
use crate::json::Json as J;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};

const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
const TARGET_SEARCH_FILE: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module.ainb";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const DUMMY: &str = "ExecuteGenericDummyAction";
const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
const NOOP: &str = "ExecuteGenericSetResultNone";
const BOKOBLIN_WAIT: &str = "Bokoblin.brain.wait.module";
const TARGET_QUERY: &str = "QueryTargetGetTargetInfoActor";
const ALPHA_PROC: &str = "ExecutePoeBaseModelAlphaFadeInOutProc";
const SLEEP_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const POE_WAIT: &str = "Poe.action.wait.module";
const POE_WALK: &str = "Poe.action.walk.module";
const BIG_ALPHA_UTIL: &str = "ExecutePoeAlphaParamProc";
const GET_ACTION_VERB: &str = "QueryBSAGetActionVerb";
const BIG_RAIL_MOVE: &str = "ExecuteCloseRailMove";
const BIG_INIT_GD: &str = "OneShotPoeBigInitGameDataProc";
const BIG_DROP_OW: &str = "OneShotDropSetOverWriteParam";
const BIG_RESPAWN: &str = "OneShotPoeBigRequestSetIsRespawnFlag";
const MEG_RETURN_EVENT: &str = "AI/ExecutePoeMegReturnFromEventAI.module.ainb";
const EVENT_COMMON: &str = "Component/EventPerformerParam/EnemyCommon.engine__component__EventPerformerParam.bgyml";
const EVENT_REF: &str = "EventPerformerRef";
const DROP_REF: &str = "DropRef";
const DEATH_REF: &str = "DeathRef";
const PHYSICS_REF: &str = "PhysicsRef";
const HYRULE_BASE: &str = "Enemy_Poe_Hyrule";
const HYRULE_SCHED_PATH: &str = "Work/BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.gyml";
const BIG_COPY_FROM_HYRULE: [&str; 4] = [
    "BSA/SchedulerParam/Enemy_Poe_Hyrule.game__bsa__SchedulerParam.bgyml",
    "Game/BSA/ActionSeqContainer/Enemy_Poe_Hyrule_LandBattle.game__bsa__ActionSeqContainer.bgyml",
    "BSA/InterruptSeqParam/Enemy_Poe_Hyrule.game__bsa__InterruptSeqParam.bgyml",
    "AI/Enemy_Poe_Hyrule_Appear.actionseq.root.ainb",
];
const CMD_BYTES: usize = 24;
const OUT_LINKED_MASK: u32 = 0x3fff_ffff;
const OUT_SZ: [usize; 6] = [4, 4, 4, 4, 4, 8];

pub const POE_WAKE_UNLINKED_PARAMS: &[ParamDef] = &[
    ParamDef { key: "mode", title: "Wake Mode", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("anchor_gate"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "anchor_name", title: "Room Anchor Link Name", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PoeSistersMoveToAnchor"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "boot_plug", title: "Boot Logic Plug", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("IsBoot"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wake_verb", title: "Wake Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(4), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "rewrite_getup_to_verb", title: "Rewrite Wake Verb To", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(-1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "event_performer_common", title: "Use Common Event Performer", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

pub const POE_STAY_IN_FIGHT_PARAMS: &[ParamDef] = &[
    ParamDef { key: "sense_type", title: "Target Search SenseType", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "track_target", title: "Force Track Target", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "not_found_verb", title: "Target-Not-Found Brain Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(-1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "wait_system_check_verbs", title: "Wait System-Check Verbs", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strip_land_verbs", title: "Strip LandBattle Brain Verbs", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "land_graph", title: "LandBattle Graph Override", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "return_event_from_verb", title: "Return-From-Event Verb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(-1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "return_event_to_verb", title: "Return-From-Event Replacement", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(12), tried: Tried::Yes, choices: &[], note: "" },
];

pub const POE_MEG_TARGET_REFRESH_PARAMS: &[ParamDef] = &[
    ParamDef { key: "sense_type", title: "Search SenseType", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "target_slot", title: "Target Slot", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(0), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "track_target", title: "Track Target", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "diff_sense_update", title: "Different Sense Update", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(1), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "battle_disabled_key", title: "Battle-Disabled BB Key", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("PoeMeg_IsBattleDisabledUntilAppear"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "battle_disabled_init", title: "Battle-Disabled InitVal", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

pub const POE_VISIBLE_NO_DESPAWN_PARAMS: &[ParamDef] = &[
    ParamDef { key: "is_sleep", title: "Alpha Proc IsSleep", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "is_appear", title: "Alpha Proc IsAppear", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "replace_as_cmds", title: "Replace AS Commands With Wait", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Sleep"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strip_action_nodes", title: "Strip Action Nodes", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("OneShotGenericDeleteThisActor,OneShotEquipmentUserRemoveDynamicEquipment"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "redirect_walk_backwards", title: "Redirect WalkBackwards To Walk", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "guard_calc_ext", title: "Guard Calculator Extension Hash", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str(""), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strip_target_sublayer", title: "Strip Target Sensor SubLayer", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(false), tried: Tried::Yes, choices: &[], note: "" },
];

pub const POE_BIG_FREE_ROAM_PARAMS: &[ParamDef] = &[
    ParamDef { key: "strip_rail_move", title: "Strip Rail-Move Sequence", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strip_quest_nodes", title: "Strip Quest Init & Drop Overwrite", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "strip_respawn_flag", title: "Strip Respawn Flag Setter", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "getup_action_verb", title: "Alpha-Guard GetUp ActionVerb", unit: Unit::Text, ty: Type::S32, default: ParamDefault::S32(90), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "use_hyrule_scheduler", title: "Use Hyrule Poe Scheduler", unit: Unit::Text, ty: Type::Bool, default: ParamDefault::Bool(true), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "drop_ref", title: "Drop Component Ref", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Component/DropParam/Default.game__component__DropParam.bgyml"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "death_ref", title: "Death Component Ref", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("Component/DeathParam/Enemy_Poe_Hyrule.game__component__DeathParam.bgyml"), tried: Tried::Yes, choices: &[], note: "" },
];

pub const POE_STRIP_DEATH_DROPS_PARAMS: &[ParamDef] = &[
    ParamDef { key: "graph", title: "Death Action Module", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("AI/Poe.action.interruptdie.module.ainb"), tried: Tried::Yes, choices: &[], note: "" },
    ParamDef { key: "node_name", title: "Drop Node Class", unit: Unit::Text, ty: Type::Str, default: ParamDefault::Str("OneShotEquipmentUserRequestDropAll"), tried: Tried::Yes, choices: &[], note: "" },
];

fn u32_le(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(E::Format("poe behavior: truncated u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn find_unique(a: &Ainb, name: &str, key: &str, want: &str, ctx: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(name).into_iter().filter(|i: &usize| a.in_str(*i, key) == Some(want)).collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("{ctx}: lacks unique {name}({key}={want})"))),
    }
}

fn find_boot_selector(a: &Ainb, boot: usize, ctx: &str) -> Res<(usize, usize)> {
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for i in 0..a.els.len() {
        if a.el_type(i) != hook::SWITCH {
            continue;
        }
        let reads: bool = a.input_ids(i, 1).into_iter().any(|g: usize| a.input(1, g).is_some_and(|x| x.src == boot as i16));
        if !reads {
            continue;
        }
        let b: usize = a.params[i].pl[2][1] as usize;
        for (j, pl) in a.params[i].group(2).iter().enumerate() {
            let child: usize = pl.a as usize;
            if a.el_name(child) == DUMMY || a.el_type(child) == hook::SWITCH {
                hits.push((i, b + j));
            }
        }
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("{ctx}: cannot locate IsBoot false branch in brain"))),
    }
}

fn anchor_at(a: &Ainb, anchor: usize, ctx: &str) -> Res<i16> {
    for i in 0..a.els.len() {
        for g in a.input_ids(i, 1) {
            if let Some(x) = a.input(1, g)
                && x.src == anchor as i16
            {
                return Ok(x.plug);
            }
        }
    }
    Err(E::Msg(format!("{ctx}: anchor query has no bool reader")))
}

fn parse_csv_i32(raw: &str, card_id: &str, key: &str, at: usize) -> Result<Vec<i32>, Fail> {
    let mut out: Vec<i32> = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let v: i32 = part
            .parse::<i32>()
            .map_err(|_| Refusal::new(Kind::BadValue, format!("behavior {card_id}.{key}: invalid integer {part}")).at_change(at).at_card(card_id))?;
        out.push(v);
    }
    Ok(out)
}

fn replace_str_refs(node: &mut Nd, old_val: &str, new_val: &str) -> usize {
    match node {
        Nd::Str(s) => {
            if s == old_val {
                *s = new_val.to_string();
                1
            } else {
                0
            }
        }
        Nd::Arr(xs) => xs.iter_mut().map(|x| replace_str_refs(x, old_val, new_val)).sum(),
        Nd::Map(ms) => ms.iter_mut().map(|(_, v)| replace_str_refs(v, old_val, new_val)).sum(),
        _ => 0,
    }
}

pub(super) fn apply_poe_wake_unlinked(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let mode: String = param_str(def, values, "mode", at)?;
    let anchor_name: String = param_str(def, values, "anchor_name", at)?;
    let boot_plug: String = param_str(def, values, "boot_plug", at)?;
    let wake_verb: i32 = param_s32(def, values, "wake_verb", at)?;
    let rewrite_to: i32 = param_s32(def, values, "rewrite_getup_to_verb", at)?;
    let event_common: bool = param_bool(def, values, "event_performer_common", at)?;

    let (brain_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "BrainAinPath", at, def.id)?;
    let (_, a): &mut (String, Ainb) = st.ainbs.get_mut(&brain_key).ok_or(E::Format("poe_wake_unlinked: brain graph missing"))?;
    let boot: usize = find_unique(a, LOGIC_BOOL, "PlugName", &boot_plug, def.id)?;
    let (boot_sel, plug_idx): (usize, usize) = find_boot_selector(a, boot, def.id)?;
    match mode.as_str() {
        "anchor_gate" => {
            let anchor: usize = find_unique(a, REF_QUERY, "LinkDstInstanceName", &anchor_name, def.id)?;
            let dummy: usize = a.params[boot_sel].plugs[plug_idx].a as usize;
            if a.el_type(dummy) != hook::SWITCH {
                if a.el_name(dummy) != DUMMY {
                    return Err(E::Format("poe_wake_unlinked: unexpected IsBoot false child").into());
                }
                let at_plug: i16 = anchor_at(a, anchor, def.id)?;
                let wake_spec: Spec = Spec::node(SET_BRAIN, "poe sister wake verb")
                    .prop(0, "BrainVerb", wake_verb.to_le_bytes().to_vec())
                    .prop(1, "ExecuteEveryFrame", hook::flag(false))
                    .prop(1, "ForceActionSequenceChange", hook::flag(false))
                    .idle(1, "ForceActionSequenceChange", hook::flag(false));
                let wake: usize = a.add_node(&wake_spec)?;
                let mut gate_spec: Spec = Spec::composite(hook::SWITCH, "poe sister unlinked")
                    .prop(0, "CalculateTiming", vec![0; 4])
                    .prop(1, "ChildFrameSync", hook::flag(false))
                    .prop(1, "InputValue", hook::flag(false))
                    .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
                    .linked(1, "Input", anchor, at_plug)
                    .kid(dummy, "True")
                    .kid(wake, "False");
                gate_spec.link_extra = 8;
                let gate: usize = a.add_node(&gate_spec)?;
                a.params[boot_sel].plugs[plug_idx].a = gate as u32;
            }
        }
        "always_wake" => {
            let wake_el: u32 = a.params[boot_sel]
                .group(2)
                .iter()
                .find(|pl| a.s(pl.b) == "True")
                .map(|pl| pl.a)
                .ok_or(E::Format("poe_wake_unlinked: IsBoot selector lacks True branch"))?;
            if a.el_name(wake_el as usize) != SET_BRAIN || a.prop_s32(wake_el as usize, "BrainVerb") != Some(wake_verb) {
                return Err(E::Format("poe_wake_unlinked: IsBoot True branch is not wake BrainVerb setter").into());
            }
            a.params[boot_sel].plugs[plug_idx].a = wake_el;
        }
        other => {
            return Err(Refusal::new(Kind::BadValue, format!("behavior poe_wake_unlinked.mode must be anchor_gate or always_wake, got {other}"))
                .at_change(at)
                .at_card(def.id)
                .into());
        }
    }
    if rewrite_to >= 0 {
        let mut rewrote: usize = 0;
        for i in a.find_els(SET_BRAIN) {
            if a.prop_s32(i, "BrainVerb") == Some(wake_verb) {
                a.set_prop_s32(i, "BrainVerb", rewrite_to)?;
                rewrote += 1;
            }
        }
        if rewrote == 0 {
            return Err(E::Msg(format!("poe_wake_unlinked: brain lacks BrainVerb {wake_verb} setter to rewrite")).into());
        }
    }
    if event_common {
        st.set_actor_ref(EVENT_REF, EVENT_COMMON);
    }
    Ok(())
}

pub(super) fn apply_poe_stay_in_fight(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let sense_type: i32 = param_s32(def, values, "sense_type", at)?;
    let track_target: bool = param_bool(def, values, "track_target", at)?;
    let not_found_verb: i32 = param_s32(def, values, "not_found_verb", at)?;
    let wait_verbs_str: String = param_str(def, values, "wait_system_check_verbs", at)?;
    let strip_land_str: String = param_str(def, values, "strip_land_verbs", at)?;
    let land_graph: String = param_str(def, values, "land_graph", at)?;
    let ret_from: i32 = param_s32(def, values, "return_event_from_verb", at)?;
    let ret_to: i32 = param_s32(def, values, "return_event_to_verb", at)?;

    let (brain_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "BrainAinPath", at, def.id)?;
    if let Some((_, a)) = st.ainbs.get_mut(&brain_key) {
        let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
        if searches.is_empty() {
            return Err(E::Format("poe_stay_in_fight: brain lacks PerceptionTargetSearchAndSet").into());
        }
        for &s_el in &searches {
            a.force_s32(s_el, "SenseType", sense_type)?;
            if track_target {
                a.set_prop_bool(s_el, "TrackTarget", true)?;
            }
            if not_found_verb >= 0 {
                let nf_el: usize = a.params[s_el]
                    .group(2)
                    .iter()
                    .find(|p| a.s(p.b) == "TargetNotFound")
                    .map(|p| p.a as usize)
                    .ok_or(E::Format("poe_stay_in_fight: search lacks TargetNotFound"))?;
                if a.el_name(nf_el) != SET_BRAIN {
                    return Err(E::Format("poe_stay_in_fight: TargetNotFound is not OneShotBSABrainVerbSetter").into());
                }
                a.set_prop_s32(nf_el, "BrainVerb", not_found_verb)?;
                a.force_bool(nf_el, "ForceActionSequenceChange", false)?;
            }
        }
        let wait_trimmed: &str = wait_verbs_str.trim();
        if !wait_trimmed.is_empty() {
            let mut patched: usize = 0;
            if wait_trimmed == "*" {
                for i in a.find_els(BOKOBLIN_WAIT) {
                    a.set_prop_bool(i, "IsCheckTargetBySystem", true)?;
                    patched += 1;
                }
            } else {
                let want: Vec<i32> = parse_csv_i32(wait_trimmed, def.id, "wait_system_check_verbs", at)?;
                for i in a.find_els(BOKOBLIN_WAIT) {
                    if a.prop_s32(i, "BrainVerb").is_some_and(|v| want.contains(&v)) {
                        a.set_prop_bool(i, "IsCheckTargetBySystem", true)?;
                        patched += 1;
                    }
                }
            }
            if patched == 0 {
                return Err(E::Format("poe_stay_in_fight: brain lacks matching Bokoblin.brain.wait.module").into());
            }
        }
    }

    let strip_verbs: Vec<i32> = parse_csv_i32(&strip_land_str, def.id, "strip_land_verbs", at)?;
    if !strip_verbs.is_empty() {
        let old_land: String = if land_graph.is_empty() {
            resolve_graph(base_pack, n, &Graph::Brain(Some("landbattle".to_string()))).map_err(|f| match f {
                Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
                other => other,
            })?
        } else {
            land_graph
        };
        let new_land: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, &old_land, def.id)?;
        if let Some((_, a)) = st.ainbs.get_mut(&old_land) {
            let noop_el: u32 = *a.find_els(NOOP).first().ok_or(E::Format("poe_stay_in_fight: landbattle lacks ExecuteGenericSetResultNone"))? as u32;
            let bad: Vec<u32> = (0..a.els.len())
                .filter(|&i| a.el_name(i) == SET_BRAIN && a.prop_s32(i, "BrainVerb").is_some_and(|v| strip_verbs.contains(&v)))
                .map(|i| i as u32)
                .collect();
            if bad.is_empty() {
                return Err(E::Format("poe_stay_in_fight: landbattle lacks matching BrainVerb setters to strip").into());
            }
            for p in &mut a.params {
                for pl in &mut p.plugs {
                    if bad.contains(&pl.a) {
                        pl.a = noop_el;
                    }
                }
            }
        }
        repoint_module_including_global_brain(base_pack, rf, n, st, &old_land, &new_land, at, def.id)?;
    }

    if ret_from >= 0 {
        let ret_new: String = st.ensure_ainb(base_pack, n, MEG_RETURN_EVENT)?;
        if let Some((_, a)) = st.ainbs.get_mut(MEG_RETURN_EVENT) {
            let mut rewrote: usize = 0;
            for i in a.find_els(SET_BRAIN) {
                if a.prop_s32(i, "BrainVerb") == Some(ret_from) {
                    a.set_prop_s32(i, "BrainVerb", ret_to)?;
                    rewrote += 1;
                }
            }
            if rewrote == 0 {
                return Err(E::Msg(format!("poe_stay_in_fight: {MEG_RETURN_EVENT} lacks BrainVerb {ret_from} setter")).into());
            }
        }
        st.repoint_ainb(base_pack, n, MEG_RETURN_EVENT, &ret_new, &mut BS::new())?;
    }
    Ok(())
}

fn bool_out_idx(a: &Ainb, el: usize, name: &str) -> Res<i16> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("poe_meg_target_refresh: missing target query params"))?;
    let b: usize = p.ioe[1][2] as usize;
    let n: usize = p.ioe[1][3] as usize;
    for j in 0..n {
        let o: usize = (b + j) * 4;
        let w: u32 = u32_le(&a.outs[1], o)? & OUT_LINKED_MASK;
        if a.s(w) == name {
            return Ok(j as i16);
        }
    }
    Err(E::Msg(format!("poe_meg_target_refresh: {TARGET_QUERY} lacks {name} output")))
}

fn node_outs(a: &Ainb, el: usize) -> Res<Vec<(usize, String, String)>> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("poe_meg_target_refresh: missing search node params"))?;
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for k in 0..6 {
        let b: usize = p.ioe[k][2] as usize;
        let n: usize = p.ioe[k][3] as usize;
        for j in 0..n {
            let o: usize = (b + j) * OUT_SZ[k];
            let nm: String = a.s(u32_le(&a.outs[k], o)? & OUT_LINKED_MASK).to_string();
            let cl: String = if k == PTR {
                a.s(u32_le(&a.outs[k], o + 4)?).to_string()
            } else {
                String::new()
            };
            out.push((k, nm, cl));
        }
    }
    Ok(out)
}

pub(super) fn add_modc(a: &mut Ainb, mod_file: &str) -> Res<()> {
    if a.modc.len() < 4 {
        return Err(E::Format("behavior card: malformed ainb module catalog"));
    }
    let cnt: u32 = u32_le(&a.modc, 0)?;
    let p_off: u32 = a.pool.add(mod_file);
    let c_off: u32 = a.pool.add("AI");
    a.modc[0..4].copy_from_slice(&(cnt + 1).to_le_bytes());
    a.modc.extend_from_slice(&p_off.to_le_bytes());
    a.modc.extend_from_slice(&c_off.to_le_bytes());
    a.modc.extend_from_slice(&1u32.to_le_bytes());
    Ok(())
}

fn link_out_bool(a: &mut Ainb, el: usize, idx: i16) -> Res<()> {
    let p: &crate::ainb::Param = a.params.get(el).ok_or(E::Format("poe_meg_target_refresh: missing bool out params"))?;
    let b: usize = p.ioe[1][2] as usize;
    let n: usize = p.ioe[1][3] as usize;
    let j: usize = idx as usize;
    if idx < 0 || j >= n {
        return Err(E::Format("poe_meg_target_refresh: bool out index out of range"));
    }
    let o: usize = (b + j) * 4;
    let w: u32 = u32_le(&a.outs[1], o)? | LINKED;
    a.outs[1][o..o + 4].copy_from_slice(&w.to_le_bytes());
    Ok(())
}

pub(super) fn apply_poe_meg_target_refresh(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let sense_type: i32 = param_s32(def, values, "sense_type", at)?;
    let target_slot: i32 = param_s32(def, values, "target_slot", at)?;
    let track_target: bool = param_bool(def, values, "track_target", at)?;
    let diff_sense: i32 = param_s32(def, values, "diff_sense_update", at)?;
    let bb_key: String = param_str(def, values, "battle_disabled_key", at)?;
    let bb_init: bool = param_bool(def, values, "battle_disabled_init", at)?;

    let bsa: String = n
        .bsa
        .clone()
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} has no BSAParam", n.base)).at_change(at).at_card(def.id))?;
    let brain_path: String = bsa_ainb_path(base_pack, &bsa, "BrainAinPath")
        .ok_or_else(|| Refusal::new(Kind::Graph, format!("{} BSAParam has no BrainAinPath", n.base)).at_change(at).at_card(def.id))?;
    let brain_tpl: Ainb = Ainb::parse(&find_entry(base_pack, &brain_path)?.data)?;
    let searches: Vec<usize> = brain_tpl.find_els(TARGET_SEARCH);
    let &search_tpl: &usize = searches.first().ok_or(E::Format("poe_meg_target_refresh: brain lacks PerceptionTargetSearchAndSet"))?;
    let outs: Vec<(usize, String, String)> = node_outs(&brain_tpl, search_tpl)?;
    let role: u8 = brain_tpl.role(search_tpl);

    let land_old: String = match resolve_graph(base_pack, n, &Graph::Brain(Some("landbattle".to_string()))) {
        Ok(p) => p,
        Err(_) => {
            let updaters: Vec<usize> = brain_tpl.find_els("SelectorBSABrainVerbUpdater");
            let [updater] = updaters.as_slice() else {
                return Err(E::Format("poe_meg_target_refresh: brain lacks unique SelectorBSABrainVerbUpdater").into());
            };
            let land_el: usize = brain_tpl.params[*updater]
                .group(2)
                .iter()
                .find(|pl| brain_tpl.s(pl.b) == "__CHILD_ENUM[6]")
                .map(|pl| pl.a as usize)
                .ok_or(E::Format("poe_meg_target_refresh: brain updater lacks __CHILD_ENUM[6]"))?;
            format!("AI/{}.ainb", brain_tpl.el_name(land_el))
        }
    };
    let land_new: String = st.ensure_ainb(base_pack, n, &land_old)?;
    if let Some((_, a)) = st.ainbs.get_mut(&land_old) {
        let sims: Vec<usize> = (0..a.els.len())
            .filter(|&i| a.el_type(i) == 3 && a.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| a.el_name(pl.a as usize) == "BossCommon.TargetBaseProcCheck.module")))
            .collect();
        let [sim_el] = sims.as_slice() else {
            return Err(E::Format("poe_meg_target_refresh: landbattle lacks unique battle Simultaneous").into());
        };
        let sim_el: usize = *sim_el;
        let queries: Vec<usize> = a.find_els(TARGET_QUERY).into_iter().filter(|&i| a.in_s32(i, "TargetSlot") == Some(target_slot)).collect();
        let [target_query] = queries.as_slice() else {
            return Err(E::Format("poe_meg_target_refresh: landbattle lacks unique QueryTargetGetTargetInfoActor").into());
        };
        let target_query: usize = *target_query;
        let valid_out: i16 = bool_out_idx(a, target_query, "IsValidTargetInfo")?;
        link_out_bool(a, target_query, valid_out)?;
        let dummy_found: usize = a.add_node(&Spec::node(DUMMY, "poe meg land search found"))?;
        let dummy_not_found: usize = a.add_node(&Spec::node(DUMMY, "poe meg land search not found"))?;
        let dummy_true: usize = a.add_node(&Spec::node(DUMMY, "poe meg land target valid"))?;
        let mut search_spec: Spec = Spec::node(TARGET_SEARCH, "poe meg land target search")
            .prop(0, "DifferentSenseToUpdateTarget", diff_sense.to_le_bytes().to_vec())
            .prop(0, "ForceTargetAffliation", 0i32.to_le_bytes().to_vec())
            .prop(1, "IsForceTargetAffliation", hook::flag(false))
            .prop(1, "IsOnlyConsiderAfforadanceAttackable", hook::flag(false))
            .prop(1, "IsUseDifferentSenseToUpdateTarget", hook::flag(false))
            .prop(1, "TrackTarget", hook::flag(track_target))
            .idle(0, "SenseType", sense_type.to_le_bytes().to_vec())
            .idle(0, "TargetSlot", target_slot.to_le_bytes().to_vec())
            .kid(dummy_found, "TargetFound")
            .kid(dummy_not_found, "TargetNotFound");
        search_spec.role = role;
        for (k, nm, cl) in &outs {
            if *k == PTR {
                search_spec = search_spec.spare_ptr(nm, cl);
            } else {
                search_spec = search_spec.spare(*k, nm);
            }
        }
        let search_el: usize = a.add_node(&search_spec)?;
        let mut sel_spec: Spec = Spec::composite(hook::SWITCH, "poe meg land target check")
            .prop(0, "CalculateTiming", vec![0; 4])
            .prop(1, "ChildFrameSync", hook::flag(false))
            .prop(1, "InputValue", hook::flag(false))
            .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
            .linked(1, "Input", target_query, valid_out)
            .kid(dummy_true, "True")
            .kid(search_el, "False");
        sel_spec.link_extra = 8;
        let sel_el: usize = a.add_node(&sel_spec)?;
        let tpl_plug: Plug = a.params[sim_el].group(2).first().cloned().ok_or(E::Format("poe_meg_target_refresh: Simultaneous empty"))?;
        let pos: usize = a.params[sim_el].group(2).len();
        a.params[sim_el].add_plug(2, pos, Plug { a: sel_el as u32, b: tpl_plug.b, extra: vec![0; tpl_plug.extra.len()] })?;
        add_modc(a, TARGET_SEARCH_FILE)?;
    }
    repoint_module_including_global_brain(base_pack, rf, n, st, &land_old, &land_new, at, def.id)?;

    if !bb_key.is_empty() {
        let bb_old: String = st.resolve_and_wire_data(base_pack, n, BB_TABLE, at)?;
        let (_, by): &mut (String, By) = st.bymls.get_mut(&bb_old).ok_or(E::Format("poe_meg_target_refresh: blackboard table missing"))?;
        let arr: &mut Vec<Nd> = by
            .root
            .get_mut("BlackboardParamBoolArray")
            .and_then(|v: &mut Nd| v.as_arr_mut())
            .ok_or(E::Format("poe_meg_target_refresh: missing BlackboardParamBoolArray"))?;
        let mut hit: usize = 0;
        for item in arr.iter_mut() {
            if item.get("BBKey").and_then(Nd::as_str) == Some(bb_key.as_str()) {
                item.set("InitVal", Nd::Bool(bb_init));
                hit += 1;
            }
        }
        if hit == 0 {
            return Err(E::Msg(format!("poe_meg_target_refresh: blackboard lacks {bb_key}")).into());
        }
    }
    Ok(())
}

fn redirect_cmd(a: &mut Ainb, cmd_name: &str, to_el: u16) -> Res<()> {
    let n: usize = a.cmds.len() / CMD_BYTES;
    for i in 0..n {
        let o: usize = i * CMD_BYTES;
        let noff: u32 = u32::from_le_bytes([a.cmds[o], a.cmds[o + 1], a.cmds[o + 2], a.cmds[o + 3]]);
        if a.s(noff) == cmd_name {
            a.cmds[o + 20..o + 22].copy_from_slice(&to_el.to_le_bytes());
            return Ok(());
        }
    }
    Err(E::Msg(format!("poe_visible_no_despawn: action root lacks command {cmd_name}")))
}

pub(super) fn apply_poe_visible_no_despawn(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let is_sleep: bool = param_bool(def, values, "is_sleep", at)?;
    let is_appear: bool = param_bool(def, values, "is_appear", at)?;
    let as_cmds_str: String = param_str(def, values, "replace_as_cmds", at)?;
    let strip_nodes_str: String = param_str(def, values, "strip_action_nodes", at)?;
    let redirect_wb: bool = param_bool(def, values, "redirect_walk_backwards", at)?;
    let guard_str: String = param_str(def, values, "guard_calc_ext", at)?;
    let strip_sublayer: bool = param_bool(def, values, "strip_target_sublayer", at)?;

    let (action_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "ActionSlotMainAin", at, def.id)?;
    if let Some((_, a)) = st.ainbs.get_mut(&action_key) {
        let alphas: Vec<usize> = a.find_els(ALPHA_PROC);
        let [alpha_el] = alphas.as_slice() else {
            return Err(E::Format("poe_visible_no_despawn: action root lacks ExecutePoeBaseModelAlphaFadeInOutProc").into());
        };
        a.force_bool(*alpha_el, "IsSleep", is_sleep)?;
        a.force_bool(*alpha_el, "IsAppear", is_appear)?;

        let as_cmds: Vec<&str> = as_cmds_str.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        let wait_el: u32 = *a.find_els(POE_WAIT).first().ok_or(E::Format("poe_visible_no_despawn: action root lacks Poe.action.wait.module"))? as u32;
        let sleep_els: Vec<u32> = if as_cmds.is_empty() {
            Vec::new()
        } else {
            let found: Vec<u32> = a
                .find_els(SLEEP_AS)
                .into_iter()
                .filter(|&i| a.prop_str(i, "ASCommand").is_some_and(|c| as_cmds.contains(&c)))
                .map(|i| i as u32)
                .collect();
            if found.is_empty() {
                return Err(E::Format("poe_visible_no_despawn: action root lacks matching Sleep/Vanish AS nodes").into());
            }
            found
        };

        let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("poe_visible_no_despawn: action root lacks ExecuteGenericDummyAction"))? as u32;
        let strip_names: Vec<&str> = strip_nodes_str.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        let mut bad_els: Vec<u32> = Vec::new();
        for nm in &strip_names {
            let hits: Vec<usize> = a.find_els(nm);
            if hits.is_empty() {
                return Err(E::Msg(format!("poe_visible_no_despawn: action root lacks {nm}")).into());
            }
            bad_els.extend(hits.into_iter().map(|i| i as u32));
        }

        for p in &mut a.params {
            let s: usize = p.pl[2][1] as usize;
            let cnt: usize = p.pl[2][0] as usize;
            for pl in &mut p.plugs[s..s + cnt] {
                if sleep_els.contains(&pl.a) {
                    pl.a = wait_el;
                } else if bad_els.contains(&pl.a) {
                    pl.a = dummy_el;
                }
            }
        }

        if redirect_wb {
            let walk_el: u16 = *a.find_els(POE_WALK).first().ok_or(E::Format("poe_visible_no_despawn: action root lacks Poe.action.walk.module"))? as u16;
            redirect_cmd(a, "WalkBackwards", walk_el)?;
        }
    }

    let guard_trimmed: &str = guard_str.trim();
    if !guard_trimmed.is_empty() {
        let guard_val: u32 = guard_trimmed
            .parse::<u32>()
            .map_err(|_| Refusal::new(Kind::BadValue, format!("behavior poe_visible_no_despawn.guard_calc_ext: invalid u32 {guard_trimmed}")).at_change(at).at_card(def.id))?;
        let dmg_old: String = st.resolve_and_wire_data(base_pack, n, DAMAGE_RATES, at)?;
        let (_, by): &mut (String, By) = st.bymls.get_mut(&dmg_old).ok_or(E::Format("poe_visible_no_despawn: DamageParameters missing"))?;
        by.root.set("GuardCalculatorExtensionType", Nd::U32(guard_val));
    }

    if strip_sublayer {
        let actor: String = pk::actor_file(&n.base);
        let phys_old: String = refd_opt(base_pack, &actor, &format!("Components/{PHYSICS_REF}"))
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no PhysicsRef", n.base)).at_change(at).at_card(def.id))?;
        let ctrl_old: String = refd_opt(base_pack, &phys_old, "ControllerSetPath")
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} PhysicsParam has no ControllerSetPath", n.base)).at_change(at).at_card(def.id))?;
        let exact_tgt: String = format!("Phive/RigidBodySensorParam/{}_Tgt.phive__RigidBodySensorParam.bgyml", n.base);
        let tgt_old: String = if base_pack.iter().any(|e| e.name == exact_tgt) {
            exact_tgt
        } else {
            base_pack
                .iter()
                .find(|e| e.name.starts_with("Phive/RigidBodySensorParam/") && e.name.ends_with("_Tgt.phive__RigidBodySensorParam.bgyml"))
                .map(|e| e.name.clone())
                .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no _Tgt RigidBodySensorParam", n.base)).at_change(at).at_card(def.id))?
        };
        let tgt_new: String = st.ensure_byml(base_pack, &tgt_old, n.new(&tgt_old))?;
        if let Some((_, tby)) = st.bymls.get_mut(&tgt_old) {
            let Nd::Map(m) = &mut tby.root else {
                return Err(E::Format("poe_visible_no_despawn: target sensor is not a map").into());
            };
            m.retain(|(k, _): &(String, Nd)| k != "SubLayerSensor");
        }
        let ctrl_new: String = st.ensure_byml(base_pack, &ctrl_old, n.new(&ctrl_old))?;
        if let Some((_, cby)) = st.bymls.get_mut(&ctrl_old) {
            let hits: usize = replace_str_refs(&mut cby.root, &pk::work(&tgt_old), &pk::work(&tgt_new));
            if hits == 0 {
                return Err(E::Msg(format!("poe_visible_no_despawn: {ctrl_old} does not reference {tgt_old}")).into());
            }
        }
        let phys_new: String = st.ensure_byml(base_pack, &phys_old, n.new(&phys_old))?;
        if let Some((_, pby)) = st.bymls.get_mut(&phys_old) {
            pby.root.set("ControllerSetPath", Nd::Str(pk::work(&ctrl_new)));
        }
        st.set_actor_ref(PHYSICS_REF, &phys_new);
    }
    Ok(())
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

fn remove_sim_child(a: &mut Ainb, target: usize, ctx: &str) -> Res<()> {
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == target)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("poe_big_free_roam: {ctx} Simultaneous does not call target {target}")))?;
    a.params[sim_el].remove_plug(2, pos)?;
    Ok(())
}

pub(super) fn apply_poe_big_free_roam(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let strip_rail: bool = param_bool(def, values, "strip_rail_move", at)?;
    let strip_quest: bool = param_bool(def, values, "strip_quest_nodes", at)?;
    let strip_respawn: bool = param_bool(def, values, "strip_respawn_flag", at)?;
    let getup_verb: i32 = param_s32(def, values, "getup_action_verb", at)?;
    let use_hyrule_sched: bool = param_bool(def, values, "use_hyrule_scheduler", at)?;
    let drop_ref: String = param_str(def, values, "drop_ref", at)?;
    let death_ref: String = param_str(def, values, "death_ref", at)?;

    let (util_key, _): (String, String) = ensure_bsa_slot_ainb(base_pack, rf, n, st, "UtilityAinPath", at, def.id)?;
    if let Some((_, a)) = st.ainbs.get_mut(&util_key) {
        if strip_rail {
            let rail_el: usize = *a.find_els(BIG_RAIL_MOVE).first().ok_or(E::Format("poe_big_free_roam: util lacks ExecuteCloseRailMove"))?;
            let (rail_sim, rail_pos): (usize, usize) = (0..a.els.len())
                .filter(|&i| a.el_type(i) == 3)
                .find_map(|i| {
                    a.params.get(i).and_then(|p| {
                        p.group(2).iter().position(|pl| {
                            let k: usize = pl.a as usize;
                            a.el_type(k) == 2 && reaches_el(a, k, rail_el, &mut Vec::new())
                        })
                    }).map(|pos| (i, pos))
                })
                .ok_or(E::Format("poe_big_free_roam: util lacks rail Sequential under Simultaneous"))?;
            a.params[rail_sim].remove_plug(2, rail_pos)?;
        }
        if strip_quest {
            for nm in [BIG_INIT_GD, BIG_DROP_OW] {
                let hits: Vec<usize> = a.find_els(nm);
                let [el] = hits.as_slice() else {
                    return Err(E::Msg(format!("poe_big_free_roam: util lacks unique {nm}")).into());
                };
                remove_sim_child(a, *el, nm)?;
            }
        }
        let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("poe_big_free_roam: util lacks ExecuteGenericDummyAction"))? as u32;
        if strip_respawn {
            let respawns: Vec<u32> = a.find_els(BIG_RESPAWN).into_iter().map(|i| i as u32).collect();
            if respawns.is_empty() {
                return Err(E::Format("poe_big_free_roam: util lacks OneShotPoeBigRequestSetIsRespawnFlag").into());
            }
            for p in &mut a.params {
                let s: usize = p.pl[2][1] as usize;
                let cnt: usize = p.pl[2][0] as usize;
                for pl in &mut p.plugs[s..s + cnt] {
                    if respawns.contains(&pl.a) {
                        pl.a = dummy_el;
                    }
                }
            }
        }
        if getup_verb >= 0 {
            let selectors: Vec<usize> = (0..a.els.len())
                .filter(|&i| a.el_type(i) == 1 && a.params.get(i).is_some_and(|p| p.group(5).iter().any(|pl| a.el_name(pl.a as usize) == GET_ACTION_VERB)))
                .collect();
            let [sel_el] = selectors.as_slice() else {
                return Err(E::Format("poe_big_free_roam: util lacks unique ActionVerb S32Selector").into());
            };
            let sel_el: usize = *sel_el;
            let cases: &[Plug] = a.params[sel_el].group(2);
            let last_plug: &Plug = cases.last().ok_or(E::Format("poe_big_free_roam: ActionVerb S32Selector has no cases"))?;
            if a.el_name(last_plug.a as usize) != BIG_ALPHA_UTIL || last_plug.extra.len() != 8 {
                return Err(E::Format("poe_big_free_roam: ActionVerb S32Selector default is not ExecutePoeAlphaParamProc").into());
            }
            if !cases.iter().any(|pl| pl.extra.len() == 8 && i32::from_le_bytes([pl.extra[4], pl.extra[5], pl.extra[6], pl.extra[7]]) == getup_verb) {
                let tpl: Plug = cases[0].clone();
                if tpl.extra.len() != 8 {
                    return Err(E::Format("poe_big_free_roam: ActionVerb S32Selector case layout unexpected").into());
                }
                let mut extra: Vec<u8> = tpl.extra[0..4].to_vec();
                extra.extend_from_slice(&getup_verb.to_le_bytes());
                let pos: usize = cases.len() - 1;
                a.params[sel_el].add_plug(2, pos, Plug { a: dummy_el, b: tpl.b, extra })?;
            }
        }
    }

    if use_hyrule_sched {
        let hyrule: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(HYRULE_BASE))?)?;
        for e in &hyrule {
            st.add_peer(e.name.clone(), e.data.len());
        }
        for p in BIG_COPY_FROM_HYRULE {
            if !base_pack.iter().any(|e| e.name == p) {
                let e: &Entry = find_entry(&hyrule, p)?;
                st.add_raw(e.name.clone(), e.data.clone());
            }
        }
        if let Some(bk) = st.ensure_bsa(base_pack, n)?
            && let Some((_, bby)) = st.bymls.get_mut(&bk)
        {
            bby.root.set("SchedulerParamPath", Nd::Str(HYRULE_SCHED_PATH.to_string()));
        }
    }

    if !drop_ref.is_empty() {
        st.set_actor_ref(DROP_REF, &drop_ref);
    }
    if !death_ref.is_empty() {
        st.set_actor_ref(DEATH_REF, &death_ref);
    }
    Ok(())
}

pub(super) fn apply_poe_strip_death_drops(
    def: &BehaviorCardDef,
    base_pack: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    at: usize,
    values: &[(String, J)],
) -> Result<(), Fail> {
    let graph: String = param_str(def, values, "graph", at)?;
    let node_name: String = param_str(def, values, "node_name", at)?;
    let old_path: String = if graph.is_empty() {
        resolve_graph(base_pack, n, &Graph::Interrupt("die".to_string())).map_err(|f| match f {
            Fail::Refused(rf0) => Fail::Refused(rf0.at_change(at).at_card(def.id)),
            other => other,
        })?
    } else {
        graph
    };
    let new_path: String = ensure_global_or_pack_ainb(base_pack, rf, n, st, &old_path, def.id)?;
    if let Some((_, a)) = st.ainbs.get_mut(&old_path) {
        let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("poe_strip_death_drops: graph lacks ExecuteGenericDummyAction"))? as u32;
        let drops: Vec<u32> = a.find_els(&node_name).into_iter().map(|i| i as u32).collect();
        if drops.is_empty() {
            return Err(E::Msg(format!("poe_strip_death_drops: {old_path} lacks {node_name}")).into());
        }
        let mut rewired: usize = 0;
        for p in &mut a.params {
            let s: usize = p.pl[2][1] as usize;
            let cnt: usize = p.pl[2][0] as usize;
            for pl in &mut p.plugs[s..s + cnt] {
                if drops.contains(&pl.a) {
                    pl.a = dummy_el;
                    rewired += 1;
                }
            }
        }
        if rewired == 0 {
            return Err(E::Msg(format!("poe_strip_death_drops: {old_path} had no plugs to {node_name}")).into());
        }
    }
    st.repoint_ainb(base_pack, n, &old_path, &new_path, &mut BS::new())?;
    let _st: &str = stem(&new_path);
    Ok(())
}
