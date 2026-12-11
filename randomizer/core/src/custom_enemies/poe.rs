use std::fs;
use std::path::PathBuf as PB;

use super::floormaster_mini::{file, rename, repoint, retitle, stem};
use super::leevers::GLOBAL;
use crate::ainb::build::Spec;
use crate::ainb::{audit, Ainb, Plug};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::hook;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::pickup_pack::tag::{Table, TAG};
use crate::pickup_pack::{rows::{ACTOR_INFO, GAME_ACTOR_INFO}, PACK_DICT};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const HYRULE_BASE: &str = "Enemy_Poe_Hyrule";
pub const AMY_BASE: &str = "Enemy_Poe_Amy";
pub const BETH_BASE: &str = "Enemy_Poe_Beth";
pub const JOELLE_BASE: &str = "Enemy_Poe_Joelle";
pub const MEG_BASE: &str = "Enemy_MiddleBoss_Poe_Meg";
pub const HYRULE: &str = "Enemy_C_PoeFire";
pub const AMY: &str = "Enemy_C_PoeGreen";
pub const BETH: &str = "Enemy_C_PoeBlue";
pub const JOELLE: &str = "Enemy_C_PoeRed";
pub const MEG: &str = "Enemy_C_PoeMeg";
pub const KINDS: [&str; 5] = [HYRULE, AMY, BETH, JOELLE, MEG];
pub const PAIRS: [(&str, &str); 5] = [(HYRULE_BASE, HYRULE), (AMY_BASE, AMY), (BETH_BASE, BETH), (JOELLE_BASE, JOELLE), (MEG_BASE, MEG)];

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

const HYRULE_TGT: &str = "Phive/RigidBodySensorParam/Enemy_Poe_Hyrule_Tgt.phive__RigidBodySensorParam.bgyml";
const HYRULE_DMG: &str = "Life/DamageParameters/Enemy_Poe_Hyrule.game__life__DamageParameters.bgyml";
const HYRULE_BRAIN: &str = "AI/Enemy_Poe_Hyrule.brain.root.ainb";
const HYRULE_BRAIN_NEW: &str = "AI/Enemy_C_PoeFire.brain.root.ainb";
const HYRULE_ACTION: &str = "AI/Enemy_Poe_Hyrule.action.root.ainb";
const HYRULE_ACTION_NEW: &str = "AI/Enemy_C_PoeFire.action.root.ainb";
const HYRULE_LAND: &str = "AI/PoeHyrule.brain.landbattle.module.ainb";
const HYRULE_LAND_NEW: &str = "AI/PoeFire.brain.landbattle.module.ainb";
const HYRULE_UTIL: &str = "AI/Enemy_Poe_Hyrule.utility.root.ainb";
const HYRULE_UTIL_NEW: &str = "AI/Enemy_C_PoeFire.utility.root.ainb";
const HYRULE_BSA: &str = "Component/BSAParam/Enemy_Poe_Hyrule.game__component__BSAParam.bgyml";
const HYRULE_BSA_NEW: &str = "Component/BSAParam/Enemy_C_PoeFire.game__component__BSAParam.bgyml";
const SISTERS_BRAIN: &str = "AI/Enemy_Poe_Sisters.brain.root.ainb";
const SISTERS_LAND: &str = "AI/PoeSisters.brain.landbattle.module.ainb";
const SISTERS_UTIL: &str = "AI/Enemy_Poe_Sisters.utility.root.ainb";
const MEG_BRAIN: &str = "AI/Enemy_MiddleBoss_Poe_Meg.brain.root.ainb";
const MEG_UTIL: &str = "AI/Enemy_MiddleBoss_Poe_Meg.utility.root.ainb";
const MEG_BB: &str = "Component/Blackboard/BlackboardParamTable/Enemy_MiddleBoss_Poe_Meg.engine__component__BlackboardParamTable.bgyml";
const MEG_BATTLE_DISABLED: &str = "PoeMeg_IsBattleDisabledUntilAppear";
const BOKOBLIN_WAIT: &str = "Bokoblin.brain.wait.module";
const MEG_SIGHT: f32 = 20.0;
const MEG_INTUITION: f32 = 8.0;
const PERC_DIR: &str = "Component/PerceptionReceiverParam/";
const PERC_REF: &str = "PerceptionReceiverRef";
const BSA_REF: &str = "BSARef";
const TARGET_SEARCH: &str = "EnemyCommmon.PerceptionTargetSearchAndSet.module";
const ALPHA_PROC: &str = "ExecutePoeBaseModelAlphaFadeInOutProc";
const DELETE_ACTOR: &str = "OneShotGenericDeleteThisActor";
const REMOVE_EQUIP: &str = "OneShotEquipmentUserRemoveDynamicEquipment";
const SLEEP_AS: &str = "Common.ExecuteStopAndPlayAS.module";
const POE_WAIT: &str = "Poe.action.wait.module";
const ROOM_CHK: &str = "EnemyCommon.SelectorCheckDungeonRoom.module";
const NOOP: &str = "ExecuteGenericSetResultNone";
const STACK: &str = "SelectorStackNode";
const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
const GUARD_CALC: u32 = 2299885945;
const VERT_MIN: f32 = -30.0;
const HYRULE_ANGLE: f32 = 180.0;
const HYRULE_SIGHT: f32 = 45.0;
const HYRULE_INTUITION: f32 = 8.0;
const LAND_VERB: i32 = 12;
const RETURN_HOME_VERB: i32 = 16;
const BREAK_UP_VERB: i32 = 39;
const GUARD_KEY: &str = "GuardCalculatorExtensionType";
const SUBLAYER_KEY: &str = "SubLayerSensor";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const LOGIC_BOOL: &str = "QueryLogicGetBool";
const DUMMY: &str = "ExecuteGenericDummyAction";
const SET_BRAIN: &str = "OneShotBSABrainVerbSetter";
const ANCHOR_NAME: &str = "PoeSistersMoveToAnchor";
const BOOT_PLUG: &str = "IsBoot";
const GETUP_VERB: i32 = 4;

pub fn is_hyrule(kind: &str) -> bool {
    kind == HYRULE
}

pub fn is_sister(kind: &str) -> bool {
    kind == AMY || kind == BETH || kind == JOELLE
}

pub fn is_meg(kind: &str) -> bool {
    kind == MEG
}

pub fn is_fixed(kind: &str) -> bool {
    is_hyrule(kind) || is_sister(kind) || is_meg(kind)
}

pub fn pack_of(kind: &str) -> String {
    format!("Pack/Actor/{kind}.pack.zs")
}

fn patch_hyrule_tgt(b: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut y: Byml = Byml::parse(b)?;
    let Node::Map(m) = &mut y.root else {
        return Err(E::Format("enemy fix poe: hyrule tgt is not a map"));
    };
    let n: usize = m.len();
    m.retain(|(k, _): &(String, Node)| k != SUBLAYER_KEY);
    if m.len() == n {
        return Ok((b.to_vec(), false));
    }
    Ok((y.write()?, true))
}

fn u32_le(b: &[u8], o: usize) -> Res<u32> {
    let s: &[u8] = b.get(o..o + 4).ok_or(E::Format("enemy fix poe: truncated byml u32"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u24_le(b: &[u8], o: usize) -> Res<usize> {
    let s: &[u8] = b.get(o..o + 3).ok_or(E::Format("enemy fix poe: truncated byml u24"))?;
    Ok(s[0] as usize | ((s[1] as usize) << 8) | ((s[2] as usize) << 16))
}

fn byml_key(b: &[u8], koff: usize, idx: usize) -> Res<&str> {
    if b.get(koff).copied() != Some(0xC2) {
        return Err(E::Format("enemy fix poe: bad byml key table"));
    }
    let count: usize = u24_le(b, koff + 1)?;
    if idx >= count {
        return Err(E::Format("enemy fix poe: byml key index out of range"));
    }
    let rel: usize = u32_le(b, koff + 4 + idx * 4)? as usize;
    let tail: &[u8] = b.get(koff + rel..).ok_or(E::Format("enemy fix poe: byml key out of range"))?;
    let end: usize = tail.iter().position(|c: &u8| *c == 0).ok_or(E::Format("enemy fix poe: unterminated byml key"))?;
    std::str::from_utf8(&tail[..end]).map_err(|_| E::Format("enemy fix poe: invalid byml key utf8"))
}

fn guard_val_offset(b: &[u8]) -> Res<usize> {
    if b.get(0..2) != Some(b"YB") {
        return Err(E::Format("enemy fix poe: unexpected damage byml header"));
    }
    let koff: usize = u32_le(b, 4)? as usize;
    let roff: usize = u32_le(b, 12)? as usize;
    if b.get(roff).copied() != Some(0xC1) {
        return Err(E::Format("enemy fix poe: damage byml root is not a map"));
    }
    let n: usize = u24_le(b, roff + 1)?;
    for i in 0..n {
        let p: usize = roff + 4 + i * 8;
        let k: usize = u24_le(b, p)?;
        if byml_key(b, koff, k)? != GUARD_KEY {
            continue;
        }
        let ty: u8 = *b.get(p + 3).ok_or(E::Format("enemy fix poe: truncated guard calc entry"))?;
        if ty != 0xD1 && ty != 0xD3 {
            return Err(E::Format("enemy fix poe: guard calc is not a 32-bit int"));
        }
        let _cur: u32 = u32_le(b, p + 4)?;
        return Ok(p + 4);
    }
    Err(E::Format("enemy fix poe: hyrule damage params missing guard calc"))
}

fn patch_hyrule_dmg(b: &[u8]) -> Res<(Vec<u8>, bool)> {
    let vo: usize = guard_val_offset(b)?;
    if u32_le(b, vo)? == GUARD_CALC {
        return Ok((b.to_vec(), false));
    }
    let mut out: Vec<u8> = b.to_vec();
    out[vo..vo + 4].copy_from_slice(&GUARD_CALC.to_le_bytes());
    Ok((out, true))
}

fn find_unique(a: &Ainb, name: &str, key: &str, want: &str) -> Res<usize> {
    let hits: Vec<usize> = a.find_els(name).into_iter().filter(|i: &usize| a.in_str(*i, key) == Some(want)).collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        _ => Err(E::Msg(format!("enemy fix poe: {SISTERS_BRAIN} lacks unique {name}({key}={want})"))),
    }
}

fn find_boot_selector(a: &Ainb, boot: usize) -> Res<(usize, usize)> {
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
        _ => Err(E::Format("enemy fix poe: cannot locate IsBoot false branch in sisters brain")),
    }
}

fn anchor_at(a: &Ainb, anchor: usize) -> Res<i16> {
    for i in 0..a.els.len() {
        for g in a.input_ids(i, 1) {
            if let Some(x) = a.input(1, g) {
                if x.src == anchor as i16 {
                    return Ok(x.plug);
                }
            }
        }
    }
    Err(E::Format("enemy fix poe: anchor query has no bool reader"))
}

pub fn patch_sisters_brain(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchor: usize = find_unique(&a, REF_QUERY, "LinkDstInstanceName", ANCHOR_NAME)?;
    let boot: usize = find_unique(&a, LOGIC_BOOL, "PlugName", BOOT_PLUG)?;
    let (boot_sel, plug_idx): (usize, usize) = find_boot_selector(&a, boot)?;
    let dummy: usize = a.params[boot_sel].plugs[plug_idx].a as usize;
    if a.el_type(dummy) == hook::SWITCH {
        return Ok((raw.to_vec(), false));
    }
    if a.el_name(dummy) != DUMMY {
        return Err(E::Format("enemy fix poe: unexpected IsBoot false child"));
    }
    let at: i16 = anchor_at(&a, anchor)?;
    let wake_spec: Spec = Spec::node(SET_BRAIN, "poe sister wake verb")
        .prop(0, "BrainVerb", GETUP_VERB.to_le_bytes().to_vec())
        .prop(1, "ExecuteEveryFrame", hook::flag(false))
        .prop(1, "ForceActionSequenceChange", hook::flag(false))
        .idle(1, "ForceActionSequenceChange", hook::flag(false));
    let wake: usize = a.add_node(&wake_spec)?;
    let mut gate_spec: Spec = Spec::composite(hook::SWITCH, "poe sister unlinked")
        .prop(0, "CalculateTiming", vec![0; 4])
        .prop(1, "ChildFrameSync", hook::flag(false))
        .prop(1, "InputValue", hook::flag(false))
        .prop(1, "IsNoSelectWhenChildBusy", hook::flag(false))
        .linked(1, "Input", anchor, at)
        .kid(dummy, "True")
        .kid(wake, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;
    a.params[boot_sel].plugs[plug_idx].a = gate as u32;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy fix poe: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("enemy fix poe: patched sisters brain does not read back"));
    }
    Ok((out, true))
}

fn finish_ainb(a: Ainb, ctx: &str) -> Res<(Vec<u8>, bool)> {
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy fix poe: {ctx}: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Msg(format!("enemy fix poe: patched {ctx} does not read back")));
    }
    Ok((out, true))
}

pub(super) fn patch_land_room(raw: &[u8], file: &str) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let rooms: Vec<usize> = a.find_els(ROOM_CHK);
    let [room_el] = rooms.as_slice() else {
        return Err(E::Msg(format!("enemy fix poe: {file} does not have one SelectorCheckDungeonRoom")));
    };
    let room_el: usize = *room_el;
    let noop_el: usize = a
        .params
        .get(room_el)
        .and_then(|p| p.group(2).iter().find(|pl| a.s(pl.b) == "IsInRoom"))
        .map(|pl| pl.a as usize)
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} SelectorCheckDungeonRoom has no IsInRoom plug")))?;
    if a.el_name(noop_el) != NOOP {
        return Err(E::Msg(format!("enemy fix poe: {file} IsInRoom target is not {NOOP}")));
    }
    let stacks: Vec<usize> = a.find_els(STACK);
    let (stack_el, pos): (usize, usize) = stacks
        .into_iter()
        .find_map(|st| a.params.get(st).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == room_el)).map(|pos| (st, pos)))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} SelectorStackNode does not reference SelectorCheckDungeonRoom")))?;
    let old: Plug = a.params[stack_el].remove_plug(2, pos)?;
    a.params[stack_el].add_plug(2, pos, Plug { a: noop_el as u32, b: old.b, extra: old.extra })?;
    finish_ainb(a, file)
}

pub(super) fn patch_utility_anchor(raw: &[u8], file: &str) -> Res<(Vec<u8>, bool)> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let anchors: Vec<usize> = a.find_els(ANCHOR_HOME);
    let [anchor_el] = anchors.as_slice() else {
        return Err(E::Msg(format!("enemy fix poe: {file} does not have one {ANCHOR_HOME}")));
    };
    let anchor_el: usize = *anchor_el;
    let (sim_el, pos): (usize, usize) = (0..a.els.len())
        .filter(|&i| a.el_type(i) == 3)
        .find_map(|i| a.params.get(i).and_then(|p| p.group(2).iter().position(|pl| pl.a as usize == anchor_el)).map(|pos| (i, pos)))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: {file} Simultaneous does not call {ANCHOR_HOME}")))?;
    a.params[sim_el].remove_plug(2, pos)?;
    finish_ainb(a, file)
}

fn patch_hyrule_brain(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let land_els: Vec<usize> = a.find_els(stem(HYRULE_LAND));
    let [land_el] = land_els.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule brain does not name PoeHyrule landbattle once"));
    };
    rename(&mut a, *land_el, stem(HYRULE_LAND_NEW));
    repoint(&mut a, file(HYRULE_LAND), file(HYRULE_LAND_NEW))?;
    let searches: Vec<usize> = a.find_els(TARGET_SEARCH);
    let [search] = searches.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule brain does not have one PerceptionTargetSearchAndSet"));
    };
    let search: usize = *search;
    a.force_s32(search, "SenseType", 0)?;
    let nf_el: usize = a.params[search]
        .group(2)
        .iter()
        .find(|p| a.s(p.b) == "TargetNotFound")
        .map(|p| p.a as usize)
        .ok_or(E::Format("enemy fix poe: hyrule brain search lacks TargetNotFound"))?;
    if a.el_name(nf_el) != SET_BRAIN {
        return Err(E::Format("enemy fix poe: hyrule brain TargetNotFound is not OneShotBSABrainVerbSetter"));
    }
    a.set_prop_s32(nf_el, "BrainVerb", LAND_VERB)?;
    a.force_bool(nf_el, "ForceActionSequenceChange", false)?;
    retitle(&mut a, stem(HYRULE_BRAIN_NEW));
    Ok(finish_ainb(a, HYRULE_BRAIN_NEW)?.0)
}

fn patch_hyrule_land(raw: &[u8]) -> Res<Vec<u8>> {
    let room_cut: Vec<u8> = patch_land_room(raw, HYRULE_LAND)?.0;
    let mut a: Ainb = Ainb::parse(&room_cut)?;
    let noop_el: u32 = *a.find_els(NOOP).first().ok_or(E::Format("enemy fix poe: hyrule land lacks ExecuteGenericSetResultNone"))? as u32;
    let bad: Vec<u32> = (0..a.els.len())
        .filter(|&i| a.el_name(i) == SET_BRAIN && matches!(a.prop_s32(i, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)))
        .map(|i| i as u32)
        .collect();
    if bad.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule land lacks ReturnToHomePosition setters"));
    }
    for p in &mut a.params {
        for pl in &mut p.plugs {
            if bad.contains(&pl.a) {
                pl.a = noop_el;
            }
        }
    }
    retitle(&mut a, stem(HYRULE_LAND_NEW));
    Ok(finish_ainb(a, HYRULE_LAND_NEW)?.0)
}

fn patch_hyrule_action(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let alphas: Vec<usize> = a.find_els(ALPHA_PROC);
    let [alpha_el] = alphas.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule action lacks ExecutePoeBaseModelAlphaFadeInOutProc"));
    };
    let alpha_el: usize = *alpha_el;
    a.force_bool(alpha_el, "IsSleep", false)?;
    a.force_bool(alpha_el, "IsAppear", true)?;
    let wait_els: Vec<usize> = a.find_els(POE_WAIT);
    let [wait_el] = wait_els.as_slice() else {
        return Err(E::Format("enemy fix poe: hyrule action lacks Poe.action.wait.module"));
    };
    let wait_el: u32 = *wait_el as u32;
    let sleep_els: Vec<u32> = a
        .find_els(SLEEP_AS)
        .into_iter()
        .filter(|&i| a.prop_str(i, "ASCommand") == Some("Sleep"))
        .map(|i| i as u32)
        .collect();
    if sleep_els.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule action lacks Sleep AS node"));
    }
    let dummy_el: u32 = *a.find_els(DUMMY).first().ok_or(E::Format("enemy fix poe: hyrule action lacks ExecuteGenericDummyAction"))? as u32;
    let mut del_els: Vec<u32> = a.find_els(DELETE_ACTOR).into_iter().map(|i| i as u32).collect();
    del_els.extend(a.find_els(REMOVE_EQUIP).into_iter().map(|i| i as u32));
    if del_els.is_empty() {
        return Err(E::Format("enemy fix poe: hyrule action lacks DeleteThisActor"));
    }
    for p in &mut a.params {
        for pl in &mut p.plugs {
            if sleep_els.contains(&pl.a) {
                pl.a = wait_el;
            } else if del_els.contains(&pl.a) {
                pl.a = dummy_el;
            }
        }
    }
    retitle(&mut a, stem(HYRULE_ACTION_NEW));
    Ok(finish_ainb(a, HYRULE_ACTION_NEW)?.0)
}

fn patch_hyrule_util(raw: &[u8]) -> Res<Vec<u8>> {
    let cleaned: Vec<u8> = patch_utility_anchor(raw, HYRULE_UTIL)?.0;
    let mut a: Ainb = Ainb::parse(&cleaned)?;
    retitle(&mut a, stem(HYRULE_UTIL_NEW));
    Ok(finish_ainb(a, HYRULE_UTIL_NEW)?.0)
}

fn patch_hyrule_bsa(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let updates: [(&str, &str, &str); 3] = [
        ("ActionSlotMainAin", HYRULE_ACTION, HYRULE_ACTION_NEW),
        ("BrainAinPath", HYRULE_BRAIN, HYRULE_BRAIN_NEW),
        ("UtilityAinPath", HYRULE_UTIL, HYRULE_UTIL_NEW),
    ];
    for (key, old_path, new_path) in updates {
        let want: String = format!("Work/AI/Root/Enemy/{}.ain", stem(old_path));
        if y.root.get(key).and_then(Node::as_str) != Some(want.as_str()) {
            return Err(E::Msg(format!("enemy fix poe: BSAParam {key} does not match {want}")));
        }
        y.root.set(key, Node::Str(format!("Work/AI/Root/Enemy/{}.ain", stem(new_path))));
    }
    y.write()
}

fn patch_hyrule_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let base_perc: Vec<u8> = patch_perc(raw)?;
    let mut y: Byml = Byml::parse(&base_perc)?;
    y.root.set("UseIntuition", Node::Bool(true));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: perception file has no SightParam"))?;
    sight.set("DiscoverAngle", Node::F32(HYRULE_ANGLE));
    sight.set("DiscoverHorizontalRange", Node::F32(HYRULE_SIGHT));
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("enemy fix poe: perception file has no IntuitionParam"))?;
    intui.set("Range", Node::F32(HYRULE_INTUITION));
    intui.set("TrackRange", Node::F32(HYRULE_INTUITION));
    y.write()
}

pub fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for k in ["DisableIfInsideEnemyForbidArea", "NoReceiveEmitInEnemyForbidArea"] {
        if y.root.get(k).is_none() {
            return Err(E::Msg(format!("enemy fix poe: perception file has no {k}")));
        }
        y.root.set(k, Node::Bool(false));
    }
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: perception file has no SightParam"))?;
    for k in ["DiscoverVerticalCloseRangeMin", "DiscoverVerticalRangeMin"] {
        if sight.get(k).is_none() {
            return Err(E::Msg(format!("enemy fix poe: SightParam has no {k}")));
        }
        sight.set(k, Node::F32(VERT_MIN));
    }
    y.write()
}

fn patch_meg_brain(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let (step1, _): (Vec<u8>, bool) = patch_sisters_brain(raw)?;
    let mut a: Ainb = Ainb::parse(&step1)?;
    let waits: Vec<usize> = a.find_els(BOKOBLIN_WAIT);
    let [wait_el] = waits.as_slice() else {
        return Err(E::Format("enemy fix poe: meg brain lacks unique Bokoblin.brain.wait.module"));
    };
    a.set_prop_bool(*wait_el, "IsCheckTargetBySystem", true)?;
    finish_ainb(a, MEG_BRAIN)
}

fn patch_meg_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let base_perc: Vec<u8> = patch_perc(raw)?;
    let mut y: Byml = Byml::parse(&base_perc)?;
    y.root.set("UseIntuition", Node::Bool(true));
    let sight: &mut Node = y.root.get_mut("SightParam").ok_or(E::Format("enemy fix poe: meg perception has no SightParam"))?;
    sight.set("DiscoverHorizontalRange", Node::F32(MEG_SIGHT));
    let intui: &mut Node = y.root.get_mut("IntuitionParam").ok_or(E::Format("enemy fix poe: meg perception has no IntuitionParam"))?;
    intui.set("Range", Node::F32(MEG_INTUITION));
    intui.set("TrackRange", Node::F32(MEG_INTUITION));
    y.write()
}

pub fn patch_meg_bb(raw: &[u8]) -> Res<(Vec<u8>, bool)> {
    let mut y: Byml = Byml::parse(raw)?;
    let arr: &mut Vec<Node> = y
        .root
        .get_mut("BlackboardParamBoolArray")
        .and_then(|v: &mut Node| v.as_arr_mut())
        .ok_or(E::Format("enemy fix poe: meg blackboard missing BlackboardParamBoolArray"))?;
    let mut changed: bool = false;
    for item in arr.iter_mut() {
        if item.get("BBKey").and_then(Node::as_str) == Some(MEG_BATTLE_DISABLED) {
            if item.get("InitVal") != Some(&Node::Bool(false)) {
                item.set("InitVal", Node::Bool(false));
                changed = true;
            }
        }
    }
    if !changed {
        return Ok((raw.to_vec(), false));
    }
    Ok((y.write()?, true))
}

fn replace_entry(es: &mut [Entry], name: &str, f: fn(&[u8]) -> Res<(Vec<u8>, bool)>) -> Res<bool> {
    let pos: usize = es.iter().position(|e: &Entry| e.name == name).ok_or_else(|| E::Msg(format!("enemy fix poe: pack missing {name}")))?;
    let (next, changed): (Vec<u8>, bool) = f(&es[pos].data)?;
    if changed {
        es[pos].data = next;
    }
    Ok(changed)
}

fn entry<'a>(es: &'a [Entry], name: &str) -> Res<&'a Entry> {
    sarc::get(es, name).ok_or_else(|| E::Msg(format!("enemy fix poe: pack missing {name}")))
}

pub fn build_with_global(base: &[Entry], modules: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("enemy fix poe: the {from} pack already holds files named {class}")));
    }
    let mut es: Vec<Entry> = base.to_vec();
    let dst_perc: String = pk::perception_file(class);
    let p_entry: &Entry = base
        .iter()
        .find(|e| e.name.starts_with(PERC_DIR))
        .ok_or_else(|| E::Msg(format!("enemy fix poe: the {from} pack has no PerceptionReceiverParam")))?;
    if is_hyrule(class) {
        replace_entry(&mut es, HYRULE_TGT, patch_hyrule_tgt)?;
        replace_entry(&mut es, HYRULE_DMG, patch_hyrule_dmg)?;
        let brain_src: &Entry = entry(modules, HYRULE_BRAIN)?;
        es.push(Entry { name: HYRULE_BRAIN_NEW.to_string(), data: patch_hyrule_brain(&brain_src.data)? });
        es.push(Entry { name: HYRULE_ACTION_NEW.to_string(), data: patch_hyrule_action(&entry(base, HYRULE_ACTION)?.data)? });
        es.push(Entry { name: HYRULE_LAND_NEW.to_string(), data: patch_hyrule_land(&entry(base, HYRULE_LAND)?.data)? });
        es.push(Entry { name: HYRULE_UTIL_NEW.to_string(), data: patch_hyrule_util(&entry(base, HYRULE_UTIL)?.data)? });
        es.push(Entry { name: HYRULE_BSA_NEW.to_string(), data: patch_hyrule_bsa(&entry(base, HYRULE_BSA)?.data)? });
        es.push(Entry { name: dst_perc.clone(), data: patch_hyrule_perc(&p_entry.data)? });
        es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}")), (BSA_REF, format!("?{HYRULE_BSA_NEW}"))])? });
    } else if is_meg(class) {
        replace_entry(&mut es, MEG_BRAIN, patch_meg_brain)?;
        replace_entry(&mut es, MEG_UTIL, |b| patch_utility_anchor(b, MEG_UTIL))?;
        replace_entry(&mut es, MEG_BB, patch_meg_bb)?;
        es.push(Entry { name: dst_perc.clone(), data: patch_meg_perc(&p_entry.data)? });
        es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    } else {
        replace_entry(&mut es, SISTERS_BRAIN, patch_sisters_brain)?;
        replace_entry(&mut es, SISTERS_LAND, |b| patch_land_room(b, SISTERS_LAND))?;
        replace_entry(&mut es, SISTERS_UTIL, |b| patch_utility_anchor(b, SISTERS_UTIL))?;
        es.push(Entry { name: dst_perc.clone(), data: patch_perc(&p_entry.data)? });
        es.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    }
    Ok(es)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &KINDS)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = Made::default();
    if classes.is_empty() {
        return Ok(m);
    }
    let modules: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL)?)?;
    let (iraw, iid): (Vec<u8>, u32) = pk::current(rf, have, ACTOR_INFO)?;
    let (graw, gid): (Vec<u8>, u32) = pk::current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = pk::current(rf, have, TAG)?;
    let mut info: Byml = Byml::parse(&iraw)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    for class in classes {
        let from: &str = base_of(class).ok_or_else(|| E::Msg(format!("enemy fix poe: {class} is not one of the clones")))?;
        if rf.has(&pk::pack_of(class))? {
            return Err(E::Msg(format!("enemy fix poe: the game already ships {class}")));
        }
        let bz: Vec<u8> = match have(&pk::pack_of(from)) {
            Some(z) => z,
            None => rf.read(&pk::pack_of(from))?,
        };
        let braw: Vec<u8> = rf.zs.decompress(&bz)?;
        let base: Vec<Entry> = sarc::parse(&braw)?;
        let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
        let near: Vec<(String, usize)> = base.iter().chain(modules.iter()).map(|e| (e.name.clone(), e.data.len())).collect();
        let es: Vec<Entry> = build_with_global(&base, &modules, from, class)?;
        let raw: Vec<u8> = sarc::write(&es)?;
        let mut own: Vec<String> = vec![pk::actor_file(class), pk::perception_file(class)];
        if is_hyrule(class) {
            own.extend([HYRULE_BRAIN_NEW, HYRULE_ACTION_NEW, HYRULE_LAND_NEW, HYRULE_UTIL_NEW, HYRULE_BSA_NEW].into_iter().map(str::to_string));
        }
        for p in own {
            let len: usize = entry(&es, &p)?.data.len();
            m.sizes.push((p.clone(), file_size(rst, &near, &p, len)?));
        }
        for e in es.iter().filter(|e| rst.get(&e.name).is_some()) {
            let was: usize = base.iter().chain(modules.iter()).find(|b| b.name == e.name).map(|b| b.data.len()).unwrap_or(e.data.len());
            if e.data.len() > was {
                m.grown.push((e.name.clone(), was, e.data.len()));
            }
        }
        m.sizes.push((pk::pack_of(class), pack_size(raw.len())?));
        m.outs.push(Out { path: pk::pack_of(class), z: zs::compress_raw(&raw, Some(pid))?, old: 0, new: raw.len() });
        pk::rows(&mut info, &mut game, from, class, braw.len(), raw.len())?;
        pk::tags(&mut tag, from, class)?;
    }
    for (p, y, old, id) in [(ACTOR_INFO, &info, iraw.len(), iid), (GAME_ACTOR_INFO, &game, graw.len(), gid)] {
        let out: Vec<u8> = y.write()?;
        m.outs.push(Out { path: p.to_string(), z: zs::compress_raw(&out, Some(id))?, old, new: out.len() });
    }
    let tout: Vec<u8> = tag.write()?;
    m.outs.push(Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() });
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("enemy fix poe: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::enemy_rando::data::{self as ed, Age, Placement, Scope, Source as Src};
    use crate::enemy_rando::write as ew;
    use crate::enemy_rando::swap_plando::parse as pe;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    #[test]
    fn kind_predicates_match_four_fixed_poes_and_exclude_vanilla_poe() {
        assert!(is_hyrule(HYRULE) && !is_sister(HYRULE));
        for k in [AMY, BETH, JOELLE] {
            assert!(is_sister(k) && is_fixed(k));
        }
        assert!(!is_fixed("Enemy_Poe") && !is_fixed("Enemy_Poe_Big"));
    }

    #[test]
    fn hyrule_poe_and_all_three_sisters_patch_audit_and_stage_idempotently() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst, &KINDS).unwrap();
        let ho: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(HYRULE)).unwrap();
        let hes: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&ho.z).unwrap()).unwrap();
        assert!(hes.iter().any(|e| e.name == pk::actor_file(HYRULE)));
        let h_act: Byml = Byml::parse(&crate::sarc::get(&hes, &pk::actor_file(HYRULE)).unwrap().data).unwrap();
        assert_eq!(h_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(HYRULE)).as_str()));
        assert_eq!(h_act.root.get("Components").and_then(|c| c.get(BSA_REF)).and_then(Node::as_str), Some(format!("?{HYRULE_BSA_NEW}").as_str()));
        let h_bsa: Byml = Byml::parse(&crate::sarc::get(&hes, HYRULE_BSA_NEW).unwrap().data).unwrap();
        assert_eq!(h_bsa.root.get("BrainAinPath").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(HYRULE_BRAIN_NEW)).as_str()));
        assert_eq!(h_bsa.root.get("ActionSlotMainAin").and_then(Node::as_str), Some(format!("Work/AI/Root/Enemy/{}.ain", stem(HYRULE_ACTION_NEW)).as_str()));
        let h_perc: Byml = Byml::parse(&crate::sarc::get(&hes, &pk::perception_file(HYRULE)).unwrap().data).unwrap();
        assert_eq!(h_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
        assert_eq!(h_perc.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverAngle")), Some(&Node::F32(HYRULE_ANGLE)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverHorizontalRange")), Some(&Node::F32(HYRULE_SIGHT)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
        assert_eq!(h_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
        let h_brain: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_BRAIN_NEW).unwrap().data).unwrap();
        let h_ts: usize = h_brain.find_els(TARGET_SEARCH)[0];
        assert_eq!(h_brain.in_s32(h_ts, "SenseType"), Some(0));
        let h_nf: usize = h_brain.params[h_ts].group(2).iter().find(|p| h_brain.s(p.b) == "TargetNotFound").unwrap().a as usize;
        assert_eq!(h_brain.prop_s32(h_nf, "BrainVerb"), Some(LAND_VERB));
        assert!(super::super::floormaster_mini::files(&h_brain).contains(&file(HYRULE_LAND_NEW)));
        let h_action: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_ACTION_NEW).unwrap().data).unwrap();
        let h_alpha: usize = h_action.find_els(ALPHA_PROC)[0];
        let h_sleep_g: usize = h_action.find_in(h_alpha, 1, "IsSleep").unwrap();
        assert_eq!(h_action.input(1, h_sleep_g).map(|x| x.val[0]), Some(0));
        for p in &h_action.params {
            for pl in &p.plugs {
                assert!(h_action.el_name(pl.a as usize) != DELETE_ACTOR);
            }
        }
        let h_land: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_LAND_NEW).unwrap().data).unwrap();
        let h_room: usize = h_land.find_els(ROOM_CHK)[0];
        let h_stack: usize = h_land.find_els(STACK)[0];
        assert!(!h_land.params[h_stack].group(2).iter().any(|pl| pl.a as usize == h_room));
        for p in &h_land.params {
            for pl in &p.plugs {
                assert!(h_land.el_name(pl.a as usize) != SET_BRAIN || !matches!(h_land.prop_s32(pl.a as usize, "BrainVerb"), Some(RETURN_HOME_VERB) | Some(BREAK_UP_VERB)));
            }
        }
        let h_util: Ainb = Ainb::parse(&crate::sarc::get(&hes, HYRULE_UTIL_NEW).unwrap().data).unwrap();
        let h_anch: usize = h_util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..h_util.els.len()).filter(|&i| h_util.el_type(i) == 3).any(|i| h_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == h_anch))));
        for p in [HYRULE_BRAIN_NEW, HYRULE_ACTION_NEW, HYRULE_LAND_NEW, HYRULE_UTIL_NEW, HYRULE_BSA_NEW] {
            assert!(m.sizes.iter().any(|(s, _)| s == p), "missing size {p}");
        }
        assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(HYRULE)));
        let tgt: Byml = Byml::parse(&crate::sarc::get(&hes, HYRULE_TGT).unwrap().data).unwrap();
        assert!(tgt.root.get(SUBLAYER_KEY).is_none());
        let dmg_raw: &[u8] = &crate::sarc::get(&hes, HYRULE_DMG).unwrap().data;
        let dmg_vo: usize = guard_val_offset(dmg_raw).unwrap();
        assert_eq!(u32_le(dmg_raw, dmg_vo).unwrap(), GUARD_CALC);
        for e in hes.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{HYRULE} {}: {:?}", e.name, audit(&a));
        }

        for k in [AMY, BETH, JOELLE] {
            let so: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(k)).unwrap();
            let es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&so.z).unwrap()).unwrap();
            assert!(es.iter().any(|e| e.name == pk::actor_file(k)));
            let s_act: Byml = Byml::parse(&crate::sarc::get(&es, &pk::actor_file(k)).unwrap().data).unwrap();
            assert_eq!(s_act.root.get("Components").and_then(|c| c.get(PERC_REF)).and_then(Node::as_str), Some(format!("?{}", pk::perception_file(k)).as_str()));
            let s_perc: Byml = Byml::parse(&crate::sarc::get(&es, &pk::perception_file(k)).unwrap().data).unwrap();
            assert_eq!(s_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(s_perc.root.get("NoReceiveEmitInEnemyForbidArea"), Some(&Node::Bool(false)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalCloseRangeMin")), Some(&Node::F32(VERT_MIN)));
            assert_eq!(s_perc.root.get("SightParam").and_then(|s| s.get("DiscoverVerticalRangeMin")), Some(&Node::F32(VERT_MIN)));
            let s_land: Ainb = Ainb::parse(&crate::sarc::get(&es, SISTERS_LAND).unwrap().data).unwrap();
            let s_room: usize = s_land.find_els(ROOM_CHK)[0];
            let s_stack: usize = s_land.find_els(STACK)[0];
            assert!(!s_land.params[s_stack].group(2).iter().any(|pl| pl.a as usize == s_room));
            let s_util: Ainb = Ainb::parse(&crate::sarc::get(&es, SISTERS_UTIL).unwrap().data).unwrap();
            let s_anch: usize = s_util.find_els(ANCHOR_HOME)[0];
            assert!(!(0..s_util.els.len()).filter(|&i| s_util.el_type(i) == 3).any(|i| s_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == s_anch))));
            assert!(m.sizes.iter().any(|(p, _)| p == &pk::perception_file(k)));
            let mut ainbs: usize = 0;
            for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                let errs: Vec<String> = audit(&a);
                assert!(errs.is_empty(), "{k} {}: {errs:?}", e.name);
                ainbs += 1;
            }
            assert!(ainbs >= 9, "{k}: {ainbs}");
        }

        let mo: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(MEG)).unwrap();
        let mes: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&mo.z).unwrap()).unwrap();
        assert!(mes.iter().any(|e| e.name == pk::actor_file(MEG)));
        let m_bb: Byml = Byml::parse(&crate::sarc::get(&mes, MEG_BB).unwrap().data).unwrap();
        let m_bools: &[Node] = m_bb.root.get("BlackboardParamBoolArray").unwrap().as_arr().unwrap();
        assert!(m_bools.iter().any(|x| x.get("BBKey").and_then(Node::as_str) == Some(MEG_BATTLE_DISABLED) && x.get("InitVal") == Some(&Node::Bool(false))));
        let m_perc: Byml = Byml::parse(&crate::sarc::get(&mes, &pk::perception_file(MEG)).unwrap().data).unwrap();
        assert_eq!(m_perc.root.get("DisableIfInsideEnemyForbidArea"), Some(&Node::Bool(false)));
        let m_util: Ainb = Ainb::parse(&crate::sarc::get(&mes, MEG_UTIL).unwrap().data).unwrap();
        let m_anch: usize = m_util.find_els(ANCHOR_HOME)[0];
        assert!(!(0..m_util.els.len()).filter(|&i| m_util.el_type(i) == 3).any(|i| m_util.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == m_anch))));
        for e in mes.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{MEG} {}: {:?}", e.name, audit(&a));
        }

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: HYRULE.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![HYRULE]);

        let fe: crate::enemy_rando::swap_plando::Entry = pe(&format!("{}:{:016x}={AMY}", from.map, from.hash.unwrap())).unwrap();
        let fpk: crate::enemy_rando::plan::Pick = crate::enemy_rando::plan::Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: BETH.to_string() };
        let fw: ew::Written = ew::write_forced(&mut rf, &none, &[fpk], &[fe]).unwrap();
        assert_eq!(placed(&mut rf, &fw.outs).unwrap(), vec![BETH]);

        let add: crate::enemy_rando::plan::Add = crate::enemy_rando::plan::Add { id: "extra-pj".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: JOELLE.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        assert_eq!(placed(&mut rf, &xs).unwrap(), vec![JOELLE]);
    }
}
