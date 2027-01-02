use crate::ainb::build::Spec;
use crate::ainb::graft::{root as graft_root, set_root, SEQUENTIAL, SIMULTANEOUS};
use crate::ainb::{audit, Ainb, Input, Plug};
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Actor, Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::difficulty::flows::{
    AUTOSAVE, BOOT_FLOW, BOOT_KEY, DATA, HEART_MARK, IS_ENUM, OVER_FLOW, RETRY_KEY, RETRY_RESULT, RETRY_VALUE, SET_STR,
    SYSTEM,
};
use crate::error::{Error as E, Res};
use crate::flair::hud::{HUD_HIDDEN_FRAME, HUD_OWN_ANIM, HUD_SHOWN_FRAME, HUD_TOGGLE_ANIM, TIME_PANE};
use crate::flair::layout::Layout;
use crate::flair::state::{GAME_OVER_COUNT, PLAY_FRAMES, PLAY_HOURS, PLAY_MIN_ONES, PLAY_MIN_TENS, SAVED_COUNTERS};
use crate::romfs::Romfs;
use crate::staging::Out;
use std::path::Path as P;

pub const RETRY_AINB: &str = "Sequence/Retry.module.ainb";
pub const MAIN_UPDATE_AINB: &str = "Sequence/MainUpdate.module.ainb";
pub const PLAY_FRAMES_PER_MIN: i32 = 3600;

const ADD_INT: &str = "EventTriggerAddOrSubGameDataInt";
const DISPLAY_OVER: &str = "DisplayGameOver";
const OPEN_OVER: &str = "EventOpenGameOverScreen";
const SET_RESULT: &str = "EventSetEventResult";
const INC_NAME: &str = "Ootrr_FlairIncDeath";
const RES_NAME: &str = "Ootrr_FlairReserveBoot";
const SAVE_NAME: &str = "Ootrr_FlairDeathSave";
const WAIT_NAME: &str = "Ootrr_FlairWaitBoot";
const GATE_NAME: &str = "Ootrr_FlairRetryGate";
const AFTER_DESTROY: &str = "DoAfterDestroyBanc";
const GET_NODE: &str = "SeqQueryGetNonStructGameDataInt";
const SET_NODE: &str = "SeqOneShotSetNonStructGameDataInt";
const ADD_ONESHOT_NODE: &str = "SeqOneShotAddNonStructGameDataInt";
const ADD_EXEC_NODE: &str = "SeqExecuteAddNonStructGameDataInt";
const CMP_NODE: &str = "SeqSelectorMathCompareInt";
const UNLOAD_NODE: &str = "SeqExecuteCloseAndUnloadScreen";
const LOAD_NODE: &str = "SeqOneShotLoadScreen";
const VISIBLE_NODE: &str = "SeqOneShotSetScreenVisible";
const UNLOAD_ONESHOT_NODE: &str = "SeqOneShotUnloadScreen";
const LOAD_OPEN_NODE: &str = "SeqExecuteLoadAndOpenScreen";
const STOP_ANIM_NODE: &str = "SeqOneShotRequestStopAnimationScreen";
const GET_BOOL_NODE: &str = "SeqQueryGetGameDataBool";
const GET_STRUCT_NODE: &str = "SeqQueryGetNonStructGameDataStruct";
const MASTER_NODE: &str = "SeqQueryIsProMasterMode";
const STRUCT_CLASS: &str = "const void";
const TEXT_NODE: &str = "SeqOneShotSetMessageScreen";
const HUD_SCREEN: &str = "PlayerStatus_00";
const HUD_TEXT: &str = "LayoutMsg/PlayerStatus_00";
const PAUSE_SCREEN: &str = "MenuOverlay_00";
const OPTION_DATA: &str = "OptionData";
const SUBTITLES: &str = "VoiceSubtitle";
const FULL_NAME: &str = "GameDataFullName";
const BOOL_SELECTOR: u16 = 7;
const S32: usize = 0;
const BOOL: usize = 1;
const F32: usize = 2;
const STR: usize = 3;
const PTR: usize = 5;

pub const PLUS_MENU_AINB: &str = "Sequence/PlusMenu.module.ainb";
pub const MINUS_MENU_AINB: &str = "Sequence/MinusMenu.module.ainb";
pub(crate) const HUD_AINBS: [&str; 3] = ["Sequence/CloseHUD.module.ainb", "Sequence/OpenCloseUnuseUIForMenu.module.ainb", "Sequence/OpenCloseUnuseUIForEvent.module.ainb"];

fn flow_mut<'a>(b: &'a mut Bf, name: &str) -> Res<&'a mut Flow> {
    b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| E::Msg(format!("flair gameover: missing flow {name}")))
}

fn actor_at(f: &mut Flow, name: &str) -> Res<usize> {
    if let Some(i) = f.actors.iter().position(|a| a.name == name && a.sub.is_empty()) {
        return Ok(i);
    }
    if f.actors.len() >= NONE as usize {
        return Err(E::Format("flair gameover: too many actors in flow"));
    }
    let like: &Actor = f.actors.iter().find(|a| a.name.ends_with("SystemActor")).or(f.actors.first()).ok_or(E::Format("flair gameover: flow has no actors"))?;
    let a: Actor = Actor {
        name: name.to_string(),
        sub: String::new(),
        arg: String::new(),
        actions: Vec::new(),
        queries: Vec::new(),
        params: like.params.clone(),
        ep: like.ep,
        cut: like.cut,
    };
    f.actors.push(a);
    Ok(f.actors.len() - 1)
}

fn slot(list: &mut Vec<String>, name: &str) -> u16 {
    if let Some(i) = list.iter().position(|s| s == name) {
        return i as u16;
    }
    list.push(name.to_string());
    (list.len() - 1) as u16
}

fn act_slot(f: &mut Flow, actor: &str, name: &str) -> Res<(u16, u16)> {
    let a: usize = actor_at(f, actor)?;
    Ok((a as u16, slot(&mut f.actors[a].actions, name)))
}

fn qry_slot(f: &mut Flow, actor: &str, name: &str) -> Res<(u16, u16)> {
    let a: usize = actor_at(f, actor)?;
    Ok((a as u16, slot(&mut f.actors[a].queries, name)))
}

fn push(f: &mut Flow, name: &str, kind: Kind) -> Res<u16> {
    if f.events.len() >= NONE as usize {
        return Err(E::Format("flair gameover: too many events in flow"));
    }
    f.events.push(Event { name: name.to_string(), kind });
    Ok((f.events.len() - 1) as u16)
}

fn cont(items: Vec<(&str, Val)>) -> Option<Cont> {
    Some(Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })
}

fn swap_links(kind: &mut Kind, from: u16, to: u16) -> usize {
    let mut n: usize = 0;
    let mut swap = |ev: &mut u16| {
        if *ev == from {
            *ev = to;
            n += 1;
        }
    };
    match kind {
        Kind::Action { next, .. } | Kind::Join { next } | Kind::Sub { next, .. } => swap(next),
        Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => cases.iter_mut().for_each(|c| swap(&mut c.ev)),
        Kind::Fork { forks, .. } => forks.iter_mut().for_each(swap),
        Kind::Label { .. } => {}
    }
    n
}

fn redirect(f: &mut Flow, upto: usize, from: u16, to: u16) {
    for e in f.events.iter_mut().take(upto) {
        swap_links(&mut e.kind, from, to);
    }
    for e in f.entries.iter_mut() {
        if e.main == from {
            e.main = to;
        }
    }
}

pub fn patch_game_over_flow(b: &mut Bf) -> Res<()> {
    let fl: &mut Flow = flow_mut(b, OVER_FLOW)?;
    if fl.events.iter().any(|e| e.name == INC_NAME) {
        return Err(E::Format("flair gameover: game over flow already patched"));
    }
    let old_len: usize = fl.events.len();
    let target_idx: u16 = match fl.entries.iter().find(|e| e.name == DISPLAY_OVER) {
        Some(en) => en.main,
        None => {
            let open_pos: usize = fl
                .events
                .iter()
                .position(|e| matches!(
                    &e.kind,
                    Kind::Action { actor, act, .. }
                        if fl.actors.get(*actor as usize).is_some_and(|a| a.name == SYSTEM && a.actions.get(*act as usize).map(String::as_str) == Some(OPEN_OVER))
                ))
                .ok_or(E::Format("flair gameover: EventOpenGameOverScreen not found"))?;
            u16::try_from(open_pos).map_err(|_| E::Format("flair gameover: open index overflow"))?
        }
    };
    let retry_pos: usize = fl
        .events
        .iter()
        .position(|e| matches!(
            &e.kind,
            Kind::Action { actor, act, params: Some(c), .. }
                if fl.actors.get(*actor as usize).is_some_and(|a| a.name == SYSTEM && a.actions.get(*act as usize).map(String::as_str) == Some(SET_RESULT))
                    && c.get("EventResult") == Some(&Val::Str(RETRY_RESULT.to_string()))
        ))
        .ok_or(E::Format("flair gameover: Retry EventSetEventResult not found"))?;
    let retry_idx: u16 = u16::try_from(retry_pos).map_err(|_| E::Format("flair gameover: retry index overflow"))?;
    let (da, add_i): (u16, u16) = act_slot(fl, DATA, ADD_INT)?;
    let inc_idx: u16 = push(
        fl,
        INC_NAME,
        Kind::Action {
            next: target_idx,
            actor: da,
            act: add_i,
            params: cont(vec![
                ("Index", Val::Int(-1)),
                ("GameDataName", Val::Str(GAME_OVER_COUNT.to_string())),
                ("Value", Val::Int(1)),
            ]),
        },
    )?;
    redirect(fl, old_len, target_idx, inc_idx);

    let (da2, set_s): (u16, u16) = act_slot(fl, DATA, SET_STR)?;
    let res_idx: u16 = push(
        fl,
        RES_NAME,
        Kind::Action {
            next: retry_idx,
            actor: da2,
            act: set_s,
            params: cont(vec![
                ("Index", Val::Int(-1)),
                ("GameDataName", Val::Str(BOOT_KEY.to_string())),
                ("Value", Val::Str(BOOT_FLOW.to_string())),
            ]),
        },
    )?;
    redirect(fl, old_len, retry_idx, res_idx);
    Ok(())
}

enum BootEntry {
    Action { actor: u16, act: u16, params: Option<Cont> },
    LoseHeart,
}

pub fn patch_boot_flow(b: &mut Bf) -> Res<()> {
    let fl: &mut Flow = flow_mut(b, BOOT_FLOW)?;
    if fl.events.iter().any(|e| e.name == GATE_NAME || e.name == SAVE_NAME) {
        return Err(E::Format("flair gameover: boot flow already patched"));
    }
    let orig_main: u16 = fl.entries.first().map(|e| e.main).filter(|m| *m != NONE).ok_or(E::Format("flair gameover: boot flow has no entry"))?;
    let gate_name: String = format!("{HEART_MARK}Gate");
    let wait_name: String = format!("{HEART_MARK}Wait");
    let entry: BootEntry = match fl.events.get(orig_main as usize) {
        Some(Event { kind: Kind::Action { actor, act, params, .. }, .. }) => BootEntry::Action {
            actor: *actor,
            act: *act,
            params: params.clone(),
        },
        Some(Event { name, kind: Kind::Switch { cases, .. } })
            if *name == gate_name
                && cases.iter().any(|c| c.val == 0 && fl.events.get(c.ev as usize).is_some_and(|e| e.name == wait_name && matches!(e.kind, Kind::Action { .. })))
                && cases.iter().any(|c| c.val == 1 && c.ev != NONE) =>
        {
            BootEntry::LoseHeart
        }
        _ => return Err(E::Format("flair gameover: boot flow does not start with a transition")),
    };

    let old_len: usize = fl.events.len();
    let (sa, save_act): (u16, u16) = act_slot(fl, SYSTEM, AUTOSAVE)?;
    let save_idx: u16 = push(fl, SAVE_NAME, Kind::Action { next: NONE, actor: sa, act: save_act, params: None })?;
    match entry {
        BootEntry::Action { actor: ta, act: tn, params: tp } => {
            let (qa, is_e): (u16, u16) = qry_slot(fl, DATA, IS_ENUM)?;
            let wait_idx: u16 = push(fl, WAIT_NAME, Kind::Action { next: save_idx, actor: ta, act: tn, params: tp })?;
            let gate_idx: u16 = push(
                fl,
                GATE_NAME,
                Kind::Switch {
                    actor: qa,
                    query: is_e,
                    cases: vec![Case { val: 0, ev: wait_idx }, Case { val: 1, ev: orig_main }],
                    params: cont(vec![
                        ("Index", Val::Int(-1)),
                        ("GameDataName", Val::Str(RETRY_KEY.to_string())),
                        ("Value", Val::Str(RETRY_VALUE.to_string())),
                    ]),
                },
            )?;
            fl.entries[0].main = gate_idx;
        }
        BootEntry::LoseHeart => {
            let mut n: usize = 0;
            for e in fl.events.iter_mut().take(old_len) {
                if e.name.starts_with(HEART_MARK) && e.name != gate_name {
                    n += swap_links(&mut e.kind, NONE, save_idx);
                }
            }
            if n == 0 {
                return Err(E::Format("flair gameover: lose heart boot events have no NONE exit"));
            }
        }
    }
    Ok(())
}

fn after_destroy(a: &Ainb) -> Res<usize> {
    let hits: Vec<usize> = a.params.iter().flat_map(|p| p.group(2).iter().filter(|g| a.s(g.b) == AFTER_DESTROY).map(|g| g.a as usize)).collect();
    match hits.as_slice() {
        [seq] if *seq < a.els.len() && a.el_type(*seq) == SEQUENTIAL => Ok(*seq),
        [_] => Err(E::Format("flair retry: DoAfterDestroyBanc is not a Sequential node")),
        [] => Err(E::Format("flair retry: the Retry graph has no DoAfterDestroyBanc plug")),
        _ => Err(E::Format("flair retry: the Retry graph has more than one DoAfterDestroyBanc plug")),
    }
}

fn add_get_int(a: &mut Ainb, flag: &str, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::query(GET_NODE, seed)
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(BOOL, "IsDirect", 1u32.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm)
            .out(S32, "Value"),
    )
}

fn add_set_int_linked(a: &mut Ainb, flag: &str, from: usize, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    let idx: usize = a.add_node(
        &Spec::node(SET_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .linked(S32, "Value", from, 0)
            .constant(STR, FULL_NAME, nm),
    )?;
    a.params[idx].pl = [[0, 0], [0, 0], [0, 0], [0, 0], [0, 0], [1, 0], [0, 1], [0, 1], [0, 1], [0, 1]];
    Ok(idx)
}

fn add_set_int_const(a: &mut Ainb, flag: &str, val: i32, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", val.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm),
    )
}

fn add_inc_oneshot(a: &mut Ainb, flag: &str, val: i32, seed: &str) -> Res<usize> {
    let nm: Vec<u8> = a.pool.add(flag).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(ADD_ONESHOT_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", val.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, nm),
    )
}

fn add_cmp_int(a: &mut Ainb, flag: &str, limit: i32, smaller: usize, eq_big: usize, tag: &str) -> Res<usize> {
    let get_s: String = format!("ootrr-flair#get-{tag}");
    let cmp_s: String = format!("ootrr-flair#cmp-{tag}");
    let get: usize = add_get_int(a, flag, &get_s)?;
    let cmp: usize = a.add_node(
        &Spec::node(CMP_NODE, &cmp_s)
            .prop(BOOL, "NoChangeWhenChildIsBusy", vec![0; 4])
            .prop(BOOL, "SelectChildOnEnterOnly", vec![0; 4])
            .linked(S32, "ValueA", get, 0)
            .constant(S32, "ValueB", limit.to_le_bytes().to_vec())
            .kid(eq_big, "Bigger")
            .kid(eq_big, "Equal")
            .kid(smaller, "Smaller"),
    )?;
    a.params[cmp].plugs.rotate_left(1);
    a.params[cmp].pl = [[0, 0], [0, 0], [3, 0], [0, 3], [0, 3], [1, 3], [0, 4], [0, 4], [0, 4], [0, 4]];
    Ok(cmp)
}

fn check_and_write(a: &Ainb, label: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("flair {label}: patched graph fails audit: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Msg(format!("flair {label}: patched graph does not read back")));
    }
    Ok(out)
}

pub fn add_retry_count(a: &mut Ainb) -> Res<usize> {
    if (0..a.els.len()).any(|i| a.in_str(i, FULL_NAME) == Some(GAME_OVER_COUNT)) {
        return Err(E::Format("flair retry: the Retry graph already carries counters"));
    }
    let seq: usize = after_destroy(a)?;
    let mut pre: Vec<usize> = Vec::with_capacity(SAVED_COUNTERS.len());
    let mut post: Vec<usize> = Vec::with_capacity(SAVED_COUNTERS.len());
    for (idx, &(saved_flag, carry_flag)) in SAVED_COUNTERS.iter().enumerate() {
        let g1: usize = add_get_int(a, saved_flag, &format!("ootrr-flair#retry-gs-{idx}"))?;
        let s1: usize = add_set_int_linked(a, carry_flag, g1, &format!("ootrr-flair#retry-sc-{idx}"))?;
        let g2: usize = add_get_int(a, carry_flag, &format!("ootrr-flair#retry-gc-{idx}"))?;
        let s2: usize = add_set_int_linked(a, saved_flag, g2, &format!("ootrr-flair#retry-ss-{idx}"))?;
        pre.push(s1);
        post.push(s2);
    }
    let b: u32 = match a.params[seq].group(2).last().map(|g| g.b) {
        Some(b) => b,
        None => a.pool.add(""),
    };
    for (i, node) in pre.into_iter().enumerate() {
        a.params[seq].add_plug(2, i, Plug { a: node as u32, b, extra: Vec::new() })?;
    }
    let first_post: usize = post[0];
    for node in post {
        let at: usize = a.params[seq].group(2).len();
        a.params[seq].add_plug(2, at, Plug { a: node as u32, b, extra: Vec::new() })?;
    }
    Ok(first_post)
}

pub fn add_retry_hud(a: &mut Ainb) -> Res<()> {
    if a.find_els(UNLOAD_NODE).into_iter().any(|i| a.in_str(i, "ScreenName") == Some(HUD_SCREEN)) {
        return Err(E::Format("flair retry: the Retry graph already reloads the HUD"));
    }
    let seq: usize = after_destroy(a)?;
    let hud_nm: Vec<u8> = a.pool.add(HUD_SCREEN).to_le_bytes().to_vec();
    let unload: usize = a.add_node(
        &Spec::node(UNLOAD_NODE, "ootrr-flair#retry-hud-unload")
            .constant(BOOL, "IsDirect", 1u32.to_le_bytes().to_vec())
            .constant(STR, "ScreenName", hud_nm.clone()),
    )?;
    let load: usize = a.add_node(
        &Spec::node(LOAD_NODE, "ootrr-flair#retry-hud-load")
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(STR, "ScreenName", hud_nm),
    )?;
    append_kid(a, seq, unload)?;
    append_kid(a, seq, load)?;
    Ok(())
}

pub fn patch_retry_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    add_retry_count(&mut a)?;
    check_and_write(&a, "retry")
}

pub fn patch_retry_hud_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    add_retry_hud(&mut a)?;
    check_and_write(&a, "retry hud")
}

fn add_sequential(a: &mut Ainb, seed: &str, next_in_frame: bool, kids: &[usize]) -> Res<usize> {
    let nif: Vec<u8> = u32::from(next_in_frame).to_le_bytes().to_vec();
    let mut s: Spec = Spec::composite(SEQUENTIAL, seed)
        .prop(S32, "BusyPolicy", vec![0; 4])
        .prop(S32, "NumLoop", vec![0; 4])
        .prop(S32, "PlayPolicy", vec![0; 4])
        .prop(S32, "ResultPolicy", vec![0; 4])
        .prop(BOOL, "IsDelayJudge", vec![0; 4])
        .prop(BOOL, "IsLoop", vec![0; 4])
        .prop(BOOL, "IsUpdateNextInFrame", nif);
    for &k in kids {
        s = s.kid(k, "");
    }
    a.add_node(&s)
}

pub fn patch_main_update_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if (0..a.els.len()).any(|i| a.in_str(i, FULL_NAME) == Some(PLAY_FRAMES)) {
        return Err(E::Format("flair playtime: MainUpdate already ticks playtime"));
    }
    if a.els.is_empty() || a.el_type(0) != SIMULTANEOUS {
        return Err(E::Format("flair playtime: MainUpdate node 0 is not Simultaneous"));
    }
    let inc_h: usize = add_inc_oneshot(&mut a, PLAY_HOURS, 1, "ootrr-flair#inc-hours")?;
    let cap_h: usize = add_set_int_const(&mut a, PLAY_HOURS, 999, "ootrr-flair#cap-hours")?;
    let step_h: usize = add_cmp_int(&mut a, PLAY_HOURS, 999, inc_h, cap_h, "hours")?;

    let zero_mt: usize = add_set_int_const(&mut a, PLAY_MIN_TENS, 0, "ootrr-flair#zero-mt")?;
    let roll_mt: usize = add_sequential(&mut a, "ootrr-flair#roll-mt", true, &[zero_mt, step_h])?;
    let inc_mt: usize = add_inc_oneshot(&mut a, PLAY_MIN_TENS, 1, "ootrr-flair#inc-mt")?;
    let step_mt: usize = add_cmp_int(&mut a, PLAY_MIN_TENS, 5, inc_mt, roll_mt, "mt")?;

    let zero_mo: usize = add_set_int_const(&mut a, PLAY_MIN_ONES, 0, "ootrr-flair#zero-mo")?;
    let roll_mo: usize = add_sequential(&mut a, "ootrr-flair#roll-mo", true, &[zero_mo, step_mt])?;
    let inc_mo: usize = add_inc_oneshot(&mut a, PLAY_MIN_ONES, 1, "ootrr-flair#inc-mo")?;
    let step_mo: usize = add_cmp_int(&mut a, PLAY_MIN_ONES, 9, inc_mo, roll_mo, "mo")?;

    let zero_f: usize = add_set_int_const(&mut a, PLAY_FRAMES, 0, "ootrr-flair#zero-f")?;
    let roll_f: usize = add_sequential(&mut a, "ootrr-flair#roll-f", true, &[zero_f, step_mo])?;
    let f_nm: Vec<u8> = a.pool.add(PLAY_FRAMES).to_le_bytes().to_vec();
    let inc_f: usize = a.add_node(
        &Spec::node(ADD_EXEC_NODE, "ootrr-flair#inc-f")
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(S32, "Value", 1i32.to_le_bytes().to_vec())
            .constant(STR, FULL_NAME, f_nm),
    )?;
    let root_cmp: usize = add_cmp_int(&mut a, PLAY_FRAMES, PLAY_FRAMES_PER_MIN, inc_f, roll_f, "frames")?;
    let at: usize = a.params[0].group(2).len();
    let label: u32 = a.pool.add(&format!("Child {}", at + 1));
    a.params[0].add_plug(2, at, Plug { a: root_cmp as u32, b: label, extra: Vec::new() })?;
    check_and_write(&a, "main_update")
}

fn in_bool_const(a: &Ainb, i: usize, name: &str) -> Option<bool> {
    let x: Input = a.input(BOOL, a.find_in(i, BOOL, name)?)?;
    if x.src >= 0 {
        return None;
    }
    Some(x.val.first().is_some_and(|b| *b != 0))
}

fn shown_screen_parent(a: &Ainb, screen: &str) -> Res<usize> {
    let mut hits: Vec<usize> = Vec::new();
    for i in a.find_els(VISIBLE_NODE) {
        if a.in_str(i, "ScreenName") != Some(screen) || in_bool_const(a, i, "IsVisible") != Some(true) {
            continue;
        }
        let (p, _): (usize, usize) = a.parent_of(i)?;
        if a.el_type(p) == SIMULTANEOUS {
            hits.push(p);
        }
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(E::Msg(format!("flair ui: no Simultaneous node shows {screen}"))),
        _ => Err(E::Msg(format!("flair ui: more than one Simultaneous node shows {screen}"))),
    }
}

fn append_kid(a: &mut Ainb, parent: usize, kid: usize) -> Res<()> {
    let b: u32 = match a.params[parent].group(2).last().map(|g| g.b) {
        Some(b) => b,
        None => a.pool.add(""),
    };
    let at: usize = a.params[parent].group(2).len();
    a.params[parent].add_plug(2, at, Plug { a: kid as u32, b, extra: Vec::new() })
}

fn str_val(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn redirect_children(a: &mut Ainb, from: usize, to: usize) -> usize {
    let mut n: usize = 0;
    for i in 0..a.params.len() {
        if i == to {
            continue;
        }
        let b: usize = a.params[i].pl[2][1] as usize;
        let c: usize = a.params[i].pl[2][0] as usize;
        for g in a.params[i].plugs.iter_mut().skip(b).take(c) {
            if g.a as usize == from {
                g.a = to as u32;
                n += 1;
            }
        }
    }
    n
}

pub fn patch_menu_refresh_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(LOAD_OPEN_NODE).into_iter().any(|i| a.in_str(i, "ScreenName") == Some(PAUSE_SCREEN)) {
        return Err(E::Format("flair menu refresh: the graph already reloads the pause overlay"));
    }
    let parent: usize = shown_screen_parent(&a, PAUSE_SCREEN)?;
    let unload_nm: Vec<u8> = str_val(&mut a, PAUSE_SCREEN);
    let unload: usize = a.add_node(
        &Spec::node(UNLOAD_ONESHOT_NODE, "ootrr-flair#pause-unload")
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(STR, "ScreenName", unload_nm),
    )?;
    let load_nm: Vec<u8> = str_val(&mut a, PAUSE_SCREEN);
    let load_open: usize = a.add_node(&Spec::node(LOAD_OPEN_NODE, "ootrr-flair#pause-load-open").constant(STR, "ScreenName", load_nm))?;
    let seq: usize = add_sequential(&mut a, "ootrr-flair#pause-refresh", true, &[unload, load_open, parent])?;
    let mut moved: usize = redirect_children(&mut a, parent, seq);
    if moved == 0 && graft_root(&a) == Some(parent) {
        set_root(&mut a, seq)?;
        moved += 1;
    }
    if moved == 0 {
        return Err(E::Format("flair menu refresh: nothing pointed at the pause overlay node"));
    }
    check_and_write(&a, "menu refresh")
}

fn source_of(a: &Ainb, i: usize, k: usize, name: &str) -> Option<usize> {
    let x: Input = a.input(k, a.find_in(i, k, name)?)?;
    usize::try_from(x.src).ok().filter(|s| *s < a.els.len())
}

fn subtitle_query(a: &Ainb) -> Res<Option<usize>> {
    let hits: Vec<usize> = a
        .find_els(GET_BOOL_NODE)
        .into_iter()
        .filter(|&i| a.in_str(i, "GameDataName") == Some(SUBTITLES))
        .filter(|&i| source_of(a, i, PTR, "ParentStruct").is_some_and(|s| a.el_name(s) == GET_STRUCT_NODE && a.in_str(s, FULL_NAME) == Some(OPTION_DATA)))
        .collect();
    match hits.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(E::Format("flair hud toggle: more than one OptionData.VoiceSubtitle query in the graph")),
    }
}

fn add_subtitle_query(a: &mut Ainb) -> Res<usize> {
    let group: Vec<u8> = str_val(a, OPTION_DATA);
    let parent: usize = a.add_node(
        &Spec::query(GET_STRUCT_NODE, "ootrr-flair#option-data")
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .idle(BOOL, "IsDirect", vec![0; 4])
            .constant(STR, FULL_NAME, group)
            .out_ptr("Value", STRUCT_CLASS),
    )?;
    let name: Vec<u8> = str_val(a, SUBTITLES);
    let query: usize = a.add_node(
        &Spec::query(GET_BOOL_NODE, "ootrr-flair#subtitles")
            .idle(S32, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .idle(BOOL, "IsDirect", vec![0; 4])
            .constant(STR, "GameDataName", name)
            .linked_ptr("ParentStruct", STRUCT_CLASS, parent)
            .out(BOOL, "Value"),
    )?;
    a.params[query].remove_plug(0, 0)?;
    let b: u32 = a.pool.add("Value");
    a.params[parent].add_plug(0, 0, Plug { a: query as u32, b, extra: Vec::new() })?;
    Ok(query)
}

fn show_in_master(a: &mut Ainb, show: usize) -> Res<usize> {
    let (sel, other): (usize, usize) = a.parent_of(show)?;
    let query: Option<usize> = source_of(a, sel, BOOL, "Input").filter(|&q| a.el_type(sel) == BOOL_SELECTOR && a.el_name(q) == MASTER_NODE);
    let hide: Option<usize> = a.params[sel].plugs.iter().position(|g| {
        let k: usize = g.a as usize;
        k < a.els.len() && a.s(g.b) == "True" && a.el_name(k) == VISIBLE_NODE && a.in_str(k, "ScreenName") == Some(HUD_SCREEN) && in_bool_const(a, k, "IsVisible") == Some(false)
    });
    match (query, hide) {
        (Some(q), Some(at)) if a.s(a.params[sel].plugs[other].b) == "False" => {
            a.params[sel].plugs[at].a = show as u32;
            Ok(q)
        }
        _ => Err(E::Format("flair hud toggle: no selector hides the play HUD in Master")),
    }
}

fn add_stop(a: &mut Ainb, anim: &str, frame: f32, seed: &str) -> Res<usize> {
    let anim: Vec<u8> = str_val(a, anim);
    let screen: Vec<u8> = str_val(a, HUD_SCREEN);
    a.add_node(
        &Spec::node(STOP_ANIM_NODE, seed)
            .prop(BOOL, "ExecuteEveryFrame", vec![0; 4])
            .constant(F32, "Frame", frame.to_le_bytes().to_vec())
            .constant(STR, "AnimationName", anim)
            .constant(STR, "ScreenName", screen),
    )
}

fn add_toggle(a: &mut Ainb, parent: usize, query: usize, anim: &str, on: f32, off: f32) -> Res<()> {
    let seeds: [String; 3] = ["on", "off", "toggle"].map(|s| format!("ootrr-flair#{anim}-{s}"));
    let yes: usize = add_stop(a, anim, on, &seeds[0])?;
    let no: usize = add_stop(a, anim, off, &seeds[1])?;
    let mut sel: Spec = Spec::composite(BOOL_SELECTOR, &seeds[2])
        .prop(S32, "CalculateTiming", vec![0; 4])
        .prop(BOOL, "ChildFrameSync", vec![0; 4])
        .prop(BOOL, "InputValue", vec![0; 4])
        .prop(BOOL, "IsNoSelectWhenChildBusy", vec![0; 4])
        .linked(BOOL, "Input", query, 0)
        .kid(yes, "True")
        .kid(no, "False");
    sel.link_extra = 8;
    let node: usize = a.add_node(&sel)?;
    append_kid(a, parent, node)
}

pub fn patch_hud_toggle_ainb(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(STOP_ANIM_NODE).into_iter().any(|i| a.in_str(i, "ScreenName") == Some(HUD_SCREEN) && a.in_str(i, "AnimationName") == Some(HUD_TOGGLE_ANIM.0)) {
        return Err(E::Format("flair hud toggle: the graph already toggles the HUD icons"));
    }
    let parent: usize = shown_screen_parent(&a, HUD_SCREEN)?;
    let master: usize = show_in_master(&mut a, parent)?;
    let subtitles: usize = match subtitle_query(&a)? {
        Some(i) => i,
        None => add_subtitle_query(&mut a)?,
    };
    add_toggle(&mut a, parent, master, HUD_OWN_ANIM.0, HUD_HIDDEN_FRAME, HUD_SHOWN_FRAME)?;
    add_toggle(&mut a, parent, subtitles, HUD_TOGGLE_ANIM.0, HUD_SHOWN_FRAME, HUD_HIDDEN_FRAME)?;
    check_and_write(&a, "hud toggle")
}

fn when_shown(a: &mut Ainb, write: usize) -> Res<()> {
    let show: usize = shown_screen_parent(a, HUD_SCREEN)?;
    append_kid(a, show, write)
}

fn each_minute(a: &mut Ainb, write: usize) -> Res<()> {
    let zero: usize = a.find_els(SET_NODE).into_iter().find(|&i| a.in_str(i, FULL_NAME) == Some(PLAY_FRAMES)).ok_or(E::Format("flair playtime: no node starts a new minute"))?;
    let roll: usize = a.parent_of(zero)?.0;
    let count: usize = a.params[roll].group(2).last().map(|g| g.a as usize).ok_or(E::Format("flair playtime: a new minute counts nothing"))?;
    redirect_children(a, count, write);
    let both: usize = a.add_node(&Spec::composite(SIMULTANEOUS, "ootrr-flair#minute").prop(S32, "EndPolicy", vec![0; 4]).prop(S32, "ResultPolicy", vec![0; 4]).kid(count, "").kid(roll, ""))?;
    redirect_children(a, roll, both);
    Ok(())
}

fn add_time_write(raw: &[u8], join: fn(&mut Ainb, usize) -> Res<()>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut write: Spec = Spec::node(TEXT_NODE, "ootrr-flair#write-time").prop(BOOL, "ExecuteEveryFrame", vec![0; 4]);
    for (name, v) in [("LabelName", TIME_PANE.0), ("MessagePath", HUD_TEXT), ("ScreenName", HUD_SCREEN), ("TextID", TIME_PANE.0)] {
        let v: Vec<u8> = str_val(&mut a, v);
        write = write.constant(STR, name, v);
    }
    let node: usize = a.add_node(&write)?;
    join(&mut a, node)?;
    check_and_write(&a, "play time")
}

pub fn stage_tracking(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    crate::story_skip::stage_late(rf, late, work, OVER_FLOW, patch_game_over_flow)?;
    crate::story_skip::stage_late(rf, late, work, BOOT_FLOW, patch_boot_flow)?;
    crate::staging::edit_staged(rf, late, work, RETRY_AINB, false, patch_retry_ainb)?;
    crate::staging::edit_staged(rf, late, work, MAIN_UPDATE_AINB, false, patch_main_update_ainb)?;
    Ok(())
}

pub fn stage_ui(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, l: &Layout) -> Res<()> {
    let timed = |raw: Vec<u8>, join: fn(&mut Ainb, usize) -> Res<()>| -> Res<Vec<u8>> {
        if l.play.play_time.is_none() {
            return Ok(raw);
        }
        add_time_write(&raw, join)
    };
    crate::staging::edit_staged(rf, late, work, RETRY_AINB, false, patch_retry_hud_ainb)?;
    if l.play.play_time.is_some() {
        crate::staging::edit_staged(rf, late, work, MAIN_UPDATE_AINB, false, |raw: &[u8]| add_time_write(raw, each_minute))?;
    }
    crate::staging::edit_staged(rf, late, work, PLUS_MENU_AINB, false, patch_menu_refresh_ainb)?;
    for path in HUD_AINBS {
        crate::staging::edit_staged(rf, late, work, path, false, |raw: &[u8]| timed(patch_hud_toggle_ainb(raw)?, when_shown))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::build::ROLE;
    use crate::ainb::{Input, Param};
    use crate::difficulty::flows::{Keep, BOOT_FILE, OVER_FILE};
    use std::path::PathBuf as PB;

    fn romfs() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack/ZsDic.pack.zs").is_file() {
            eprintln!("skipped: no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn check_over(obf: &mut Bf) {
        let orig_main: u16 = obf.flows.iter().find(|f| f.name == OVER_FLOW).unwrap().entries.iter().find(|e| e.name == DISPLAY_OVER).unwrap().main;
        patch_game_over_flow(obf).unwrap();
        let fl: &Flow = obf.flows.iter().find(|f| f.name == OVER_FLOW).unwrap();
        let inc: u16 = fl.events.iter().position(|e| e.name == INC_NAME).unwrap() as u16;
        assert_eq!(fl.entries.iter().find(|e| e.name == DISPLAY_OVER).unwrap().main, inc);
        match &fl.events[inc as usize].kind {
            Kind::Action { next, actor, act, params: Some(c) } => {
                assert_eq!(*next, orig_main);
                assert_eq!(fl.actors[*actor as usize].name, DATA);
                assert_eq!(fl.actors[*actor as usize].actions[*act as usize], ADD_INT);
                assert_eq!(c.get("GameDataName"), Some(&Val::Str(GAME_OVER_COUNT.to_string())));
                assert_eq!(c.get("Value"), Some(&Val::Int(1)));
            }
            _ => panic!("the death step must be an action with params"),
        }
        let res: &Event = fl.events.iter().find(|e| e.name == RES_NAME).unwrap();
        match &res.kind {
            Kind::Action { actor, act, params: Some(c), .. } => {
                assert_eq!(fl.actors[*actor as usize].name, DATA);
                assert_eq!(fl.actors[*actor as usize].actions[*act as usize], SET_STR);
                assert_eq!(c.get("GameDataName"), Some(&Val::Str(BOOT_KEY.to_string())));
                assert_eq!(c.get("Value"), Some(&Val::Str(BOOT_FLOW.to_string())));
            }
            _ => panic!("the reserve boot step must be an action with params"),
        }
        let out: Vec<u8> = obf.write().unwrap();
        assert_eq!(&Bf::parse(&out).unwrap(), &*obf);
        assert!(patch_game_over_flow(obf).is_err());
    }

    #[test]
    fn real_romfs_game_over_and_boot_flows_count_and_autosave_on_retry() {
        let Some(mut rf) = romfs() else { return };
        let oraw: Vec<u8> = rf.read_zs(OVER_FILE).unwrap();
        check_over(&mut Bf::parse(&oraw).unwrap());
        let lraw: Vec<u8> = crate::difficulty::flows::lose_heart_with(&oraw).unwrap();
        check_over(&mut Bf::parse(&lraw).unwrap());

        let braw: Vec<u8> = rf.read_zs(BOOT_FILE).unwrap();
        let mut b1: Bf = Bf::parse(&braw).unwrap();
        patch_boot_flow(&mut b1).unwrap();
        let f1: &Flow = b1.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
        assert!(f1.events.iter().any(|e| e.name == GATE_NAME));
        assert!(f1.events.iter().any(|e| e.name == SAVE_NAME));
        assert_eq!(Bf::parse(&b1.write().unwrap()).unwrap(), b1);
        assert!(patch_boot_flow(&mut b1).is_err());

        let lbraw: Vec<u8> = crate::difficulty::flows::lose_heart_boot_with(&braw, Keep::Count).unwrap();
        let mut b2: Bf = Bf::parse(&lbraw).unwrap();
        patch_boot_flow(&mut b2).unwrap();
        let f2: &Flow = b2.flows.iter().find(|f| f.name == BOOT_FLOW).unwrap();
        let save_idx: u16 = f2.events.iter().position(|e| e.name == SAVE_NAME).unwrap() as u16;
        assert!(f2.events.iter().any(|e| e.name.starts_with(HEART_MARK) && matches!(e.kind, Kind::Action { next, .. } if next == save_idx)));
        assert_eq!(Bf::parse(&b2.write().unwrap()).unwrap(), b2);
        assert!(patch_boot_flow(&mut b2).is_err());
    }

    #[test]
    fn real_romfs_retry_graph_carries_all_counters_and_reloads_screens() {
        let Some(rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read(RETRY_AINB).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let seq: usize = after_destroy(&before).unwrap();
        let kids_before: Vec<u32> = before.params[seq].group(2).iter().map(|g| g.a).collect();
        assert!(!kids_before.is_empty());

        let tracked: Vec<u8> = patch_retry_ainb(&raw).unwrap();
        let tracked_back: Ainb = Ainb::parse(&tracked).unwrap();
        assert!(audit(&tracked_back).is_empty(), "{:?}", audit(&tracked_back));
        assert_eq!(tracked_back.write().unwrap(), tracked);
        assert_eq!(tracked_back.els.len(), before.els.len() + SAVED_COUNTERS.len() * 4);
        assert!((before.els.len()..tracked_back.els.len()).all(|i| tracked_back.in_str(i, "ScreenName").is_none()));
        assert!(patch_retry_ainb(&tracked).is_err());

        let out: Vec<u8> = patch_retry_hud_ainb(&tracked).unwrap();
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty(), "{:?}", audit(&back));
        assert_eq!(back.write().unwrap(), out);
        assert_eq!(back.els.len(), before.els.len() + SAVED_COUNTERS.len() * 4 + 2);
        let kids: Vec<u32> = back.params[seq].group(2).iter().map(|g| g.a).collect();
        assert_eq!(kids.len(), kids_before.len() + SAVED_COUNTERS.len() * 2 + 2);
        let screens: Vec<&str> = (before.els.len()..back.els.len()).filter_map(|i| back.in_str(i, "ScreenName")).collect();
        assert_eq!(screens, vec![HUD_SCREEN, HUD_SCREEN]);
        assert_eq!(&kids[SAVED_COUNTERS.len()..SAVED_COUNTERS.len() + kids_before.len()], kids_before.as_slice());
        assert!(patch_retry_hud_ainb(&out).is_err());
    }

    #[test]
    fn real_romfs_playtime_sequence_graph_audits_cleanly() {
        let Some(rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read(MAIN_UPDATE_AINB).unwrap();
        let out: Vec<u8> = patch_main_update_ainb(&raw).unwrap();
        let back: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&back).is_empty(), "{MAIN_UPDATE_AINB}: {:?}", audit(&back));
        assert_eq!(back.write().unwrap(), out, "{MAIN_UPDATE_AINB}");
        assert!(patch_main_update_ainb(&out).is_err(), "{MAIN_UPDATE_AINB} patched twice");
        let before_n: usize = Ainb::parse(&raw).unwrap().els.len();
        assert!((before_n..back.els.len()).all(|i| back.in_str(i, "ScreenName").is_none()), "counting the play time must not touch screens");
    }

    fn f32_in(a: &Ainb, i: usize, name: &str) -> f32 {
        let x: Input = a.input(F32, a.find_in(i, F32, name).unwrap()).unwrap();
        f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])
    }

    fn kids_of(a: &Ainb, i: usize) -> Vec<(usize, String)> {
        a.params[i].group(2).iter().map(|g| (g.a as usize, a.s(g.b).to_string())).collect()
    }

    #[test]
    fn real_romfs_plus_menu_refreshes_playtime_and_deaths_when_the_overlay_shows() {
        let Some(rf) = romfs() else { return };
        for (path, want_parent) in [(PLUS_MENU_AINB, 130usize)] {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before: Ainb = Ainb::parse(&raw).unwrap();
            let parent: usize = shown_screen_parent(&before, PAUSE_SCREEN).unwrap();
            assert_eq!(parent, want_parent, "{path}");
            let kids_before: Vec<(usize, String)> = kids_of(&before, parent);
            let out: Vec<u8> = patch_menu_refresh_ainb(&raw).unwrap();
            let back: Ainb = Ainb::parse(&out).unwrap();
            assert!(audit(&back).is_empty(), "{path}: {:?}", audit(&back));
            assert_eq!(back.write().unwrap(), out);
            assert_eq!(back.els.len(), before.els.len() + 3, "{path}");
            let seq: usize = back.els.len() - 1;
            assert_eq!(back.el_type(seq), SEQUENTIAL, "{path}");
            let steps: Vec<(usize, String)> = kids_of(&back, seq);
            assert_eq!(steps.len(), 3, "{path}");
            assert_eq!(back.el_name(steps[0].0), UNLOAD_ONESHOT_NODE, "{path}");
            assert_eq!(back.el_name(steps[1].0), LOAD_OPEN_NODE, "{path}");
            assert_eq!(steps[2].0, parent, "{path}");
            for (node, _) in &steps[..2] {
                assert_eq!(back.in_str(*node, "ScreenName"), Some(PAUSE_SCREEN), "{path}");
            }
            assert_eq!(kids_of(&back, parent), kids_before, "{path}");
            let owners: Vec<usize> = (0..back.els.len()).filter(|i| kids_of(&back, *i).iter().any(|k| k.0 == parent)).collect();
            assert_eq!(owners, vec![seq], "{path}");
            assert!(patch_menu_refresh_ainb(&out).is_err(), "{path} patched twice");
        }
    }

    #[test]
    fn feat_real_romfs_master_shows_the_flair_row_alone_and_subtitles_turn_the_row_on_and_off() {
        let Some(rf) = romfs() else { return };
        for path in HUD_AINBS {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before: Ainb = Ainb::parse(&raw).unwrap();
            let after: Ainb = Ainb::parse(&patch_hud_toggle_ainb(&raw).unwrap()).unwrap();
            for (master, subtitles) in [(false, false), (false, true), (true, false), (true, true)] {
                let seen = |a: &Ainb| -> Vec<String> {
                    let mut out: Vec<String> = Vec::new();
                    hud_writes(a, graft_root(a).unwrap(), master, subtitles, &mut out);
                    out.sort();
                    out
                };
                let vanilla: &[&str] = if master { &["shown false"] } else { &["own parts as in Pro", "shown true"] };
                assert_eq!(seen(&before), vanilla, "{path} before, master {master}");
                let own: String = format!("IsVisibleInfo at {}", if master { 0 } else { 1 });
                let row: String = format!("IsTitleMenu at {}", if subtitles { 1 } else { 0 });
                assert_eq!(seen(&after), [row.as_str(), own.as_str(), "own parts as in Pro", "shown true"], "{path} master {master} subtitles {subtitles}");
            }
        }
    }

    fn hud_writes(a: &Ainb, i: usize, master: bool, subtitles: bool, out: &mut Vec<String>) {
        if a.in_str(i, "ScreenName") == Some(HUD_SCREEN) && a.el_name(i) == VISIBLE_NODE {
            out.push(format!("shown {}", in_bool_const(a, i, "IsVisible").unwrap()));
        } else if a.in_str(i, "ScreenName") == Some(HUD_SCREEN) && a.el_name(i) == STOP_ANIM_NODE {
            out.push(format!("{} at {}", a.in_str(i, "AnimationName").unwrap(), f32_in(a, i, "Frame")));
        } else if a.el_name(i) == "SeqOneShotSetVisibleOfPlayerStatusScreenForProMode" {
            out.push("own parts as in Pro".to_string());
        }
        let on: Option<bool> = match source_of(a, i, BOOL, "Input") {
            Some(s) if a.el_name(s) == MASTER_NODE => Some(master),
            Some(s) if Some(s) == subtitle_query(a).unwrap() => Some(subtitles),
            _ => None,
        };
        for (kid, name) in kids_of(a, i) {
            if on.is_none_or(|v| name == if v { "True" } else { "False" }) {
                hud_writes(a, kid, master, subtitles, out);
            }
        }
    }

    fn block(a: &Ainb, i: usize) -> String {
        crate::ainb::show::show(a).split("\nelement ").nth(i + 1).unwrap().split_once(' ').unwrap().1.trim_end().to_string()
    }

    fn ptr_class(a: &Ainb, i: usize) -> Vec<String> {
        let at = |v: &[u8], o: usize| -> String { a.s(u32::from_le_bytes(v[o..o + 4].try_into().unwrap())).to_string() };
        let ins: Vec<String> = a.input_ids(i, PTR).into_iter().map(|g| at(&a.ins[PTR], g * 20 + 4)).collect();
        let outs: Vec<String> = (0..a.params[i].ioe[PTR][3]).map(|n| at(&a.outs[PTR], (a.params[i].ioe[PTR][2] + n) as usize * 8 + 4)).collect();
        [ins, outs].concat()
    }

    #[test]
    fn real_romfs_hud_graphs_get_two_selectors_like_the_games_own_and_keep_everything_else() {
        let Some(rf) = romfs() else { return };
        let menu: Ainb = Ainb::parse(&rf.read(HUD_AINBS[1]).unwrap()).unwrap();
        let (like, bool_like, struct_like): (usize, usize, usize) = (61, 73, 74);
        assert_eq!(menu.el_type(like), BOOL_SELECTOR);
        for (path, [show, sel, hide, master], old_query) in [(HUD_AINBS[0], [57usize, 54, 55, 50], None), (HUD_AINBS[1], [43, 40, 41, 36], Some(73usize)), (HUD_AINBS[2], [54, 51, 52, 47], Some(92))] {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before: Ainb = Ainb::parse(&raw).unwrap();
            assert_eq!(shown_screen_parent(&before, HUD_SCREEN).unwrap(), show, "{path}");
            assert_eq!(subtitle_query(&before).unwrap(), old_query, "{path}");
            let out: Vec<u8> = patch_hud_toggle_ainb(&raw).unwrap();
            let back: Ainb = Ainb::parse(&out).unwrap();
            assert!(audit(&back).is_empty(), "{path}: {:?}", audit(&back));
            assert_eq!(back.write().unwrap(), out);
            let n: usize = before.els.len();
            assert_eq!(back.els.len(), n + if old_query.is_none() { 8 } else { 6 }, "{path}");
            for i in (0..n).filter(|i| *i != show) {
                let (from, to): (String, String) = (format!("-> element {hide} \"True\""), format!("-> element {show} \"True\""));
                assert_eq!(block(&before, i).contains(&from), i == sel, "{path} {i}");
                assert_eq!(block(&back, i), block(&before, i).replace(&from, &to), "{path} {i}");
            }
            let query: usize = old_query.unwrap_or(n + 1);
            assert_eq!(subtitle_query(&back).unwrap(), Some(query), "{path}");
            if old_query.is_none() {
                let want: [String; 2] = [
                    block(&menu, struct_like).replace(&format!("element {bool_like} "), &format!("element {query} ")),
                    block(&menu, bool_like).replace(&format!("from {struct_like}."), &format!("from {n}.")),
                ];
                assert_eq!(([n, query].map(|i| ptr_class(&back, i)), [n, query].map(|i| block(&back, i))), ([struct_like, bool_like].map(|i| ptr_class(&menu, i)), want));
            }
            let (kids, old): (Vec<(usize, String)>, Vec<(usize, String)>) = (kids_of(&back, show), kids_of(&before, show));
            assert_eq!(&kids[..old.len()], old.as_slice(), "{path}");
            assert_eq!(kids.len(), old.len() + 2, "{path}");
            for ((node, _), from) in kids[old.len()..].iter().zip([master, query]) {
                assert_eq!(shape(&back, *node), shape(&menu, like), "{path}");
                assert_eq!(back.params[*node].pl, menu.params[like].pl, "{path}");
                let link: &Plug = &back.params[*node].group(0)[0];
                assert_eq!((link.a as usize, back.s(link.b), link.extra.len()), (from, "Input", 8), "{path}");
                assert_eq!(source_of(&back, *node, BOOL, "Input"), Some(from), "{path}");
            }
        }
    }

    fn staged(rf: &mut Romfs, play_time: bool) -> Vec<(String, Vec<u8>)> {
        let mut l: Layout = crate::flair::layout::shipped().unwrap();
        if !play_time {
            l.play.play_time = None;
        }
        let mut outs: Vec<Out> = Vec::new();
        stage_tracking(rf, &mut outs, P::new("no work folder")).unwrap();
        stage_ui(rf, &mut outs, P::new("no work folder"), &l).unwrap();
        outs.into_iter().map(|o| (o.path, o.z)).collect()
    }

    #[test]
    fn feat_real_romfs_the_check_of_a_game_folder_names_every_file_flair_changes() {
        let Some(mut rf) = romfs() else { return };
        let l: Vec<String> = crate::required::list(&crate::slice::data::Data::load().unwrap());
        let mut outs: Vec<Out> = Vec::new();
        crate::flair::stage_tracking(&mut rf, P::new("no work folder"), &mut outs).unwrap();
        crate::flair::stage(&mut rf, P::new("no work folder"), &mut outs, 1, 2, &crate::flair::layout::shipped().unwrap()).unwrap();
        let changed: Vec<String> = outs.into_iter().map(|o| o.path).filter(|p| !p.starts_with("Mals/")).chain([crate::flair::hud::BNTX_PATH.to_string()]).collect();
        assert_eq!(changed.len(), 11);
        for p in changed {
            assert!(l.contains(&p), "missing {p}");
        }
    }

    #[test]
    fn bug_minus_menu_keeps_overlay_resident() {
        let Some(mut rf) = romfs() else { return };
        let paths: Vec<String> = staged(&mut rf, true).into_iter().map(|(p, _)| p).collect();
        assert!(paths.contains(&PLUS_MENU_AINB.to_string()));
        assert!(!paths.contains(&MINUS_MENU_AINB.to_string()));
    }

    fn minute_nodes(a: &Ainb) -> (usize, usize, usize) {
        let counts = |i: &usize, flag: &str| source_of(a, *i, S32, "ValueA").is_some_and(|s| a.in_str(s, FULL_NAME) == Some(flag));
        let tick: usize = a.find_els(CMP_NODE).into_iter().find(|i| counts(i, PLAY_FRAMES)).unwrap();
        let roll: usize = kids_of(a, tick).into_iter().find(|k| k.1 == "Bigger").unwrap().0;
        let kids: Vec<(usize, String)> = kids_of(a, roll);
        assert_eq!((a.el_type(roll), kids.len(), a.in_str(kids[0].0, FULL_NAME)), (SEQUENTIAL, 2, Some(PLAY_FRAMES)));
        assert!(counts(&kids[1].0, PLAY_MIN_ONES));
        (tick, roll, kids[1].0)
    }

    #[test]
    fn feat_real_romfs_no_step_waits_for_a_compare_node_because_that_never_reports_its_end() {
        let Some(mut rf) = romfs() else { return };
        for (path, raw) in staged(&mut rf, true).into_iter().filter(|(p, _)| p.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&raw).unwrap();
            for i in (0..a.els.len()).filter(|i| a.el_type(*i) == SEQUENTIAL) {
                let kids: Vec<(usize, String)> = kids_of(&a, i);
                assert!(kids.iter().rev().skip(1).all(|k| a.el_name(k.0) != CMP_NODE), "{path} {i}");
            }
        }
    }

    #[test]
    fn feat_real_romfs_the_play_time_is_written_when_the_hud_shows_and_once_a_minute_if_the_layout_has_it_in_play() {
        let Some(mut rf) = romfs() else { return };
        let title: Ainb = Ainb::parse(&rf.read("Sequence/OpenTitle.module.ainb").unwrap()).unwrap();
        let mut own: String = block(&title, 7);
        for (from, to) in [("\"0000\"", "\"T_Time_00\""), ("LayoutMsg/Title_00", "LayoutMsg/PlayerStatus_00"), ("\"Title_00\"", "\"PlayerStatus_00\""), ("Pa_Button_00/T_Btn_00", "T_Time_00")] {
            assert!(own.contains(from), "{from}");
            own = own.replace(from, to);
        }
        let (with, without): (Vec<(String, Vec<u8>)>, Vec<(String, Vec<u8>)>) = (staged(&mut rf, true), staged(&mut rf, false));
        assert_eq!(with.len(), without.len());
        let mut written: Vec<&str> = Vec::new();
        for ((path, now), (same, was)) in with.iter().zip(&without) {
            assert_eq!(path, same);
            if now == was {
                continue;
            }
            written.push(path);
            let raw: Vec<u8> = rf.read(path).unwrap();
            let main: bool = path == MAIN_UPDATE_AINB;
            let plain: Vec<u8> = if main { patch_main_update_ainb(&raw) } else { patch_hud_toggle_ainb(&raw) }.unwrap();
            assert!(*was == plain, "{path} changes with no play time in play");
            let (a, b): (Ainb, Ainb) = (Ainb::parse(now).unwrap(), Ainb::parse(was).unwrap());
            let n: usize = b.els.len();
            assert_eq!(block(&a, n), own, "{path}");
            let ids = |i: usize| -> Vec<usize> { kids_of(&a, i).into_iter().map(|k| k.0).collect() };
            let changed: Vec<usize> = if main {
                let (tick, roll, count): (usize, usize, usize) = minute_nodes(&b);
                let both: usize = n + 1;
                assert_eq!((a.els.len(), a.el_type(both), ids(both)), (n + 2, SIMULTANEOUS, vec![count, roll]));
                assert_eq!(shape(&a, both)[1..3], shape(&b, 0)[1..3]);
                assert_eq!(ids(roll), [kids_of(&b, roll)[0].0, n]);
                let ticks: Vec<(usize, String)> = kids_of(&b, tick).into_iter().map(|(k, name)| (if k == roll { both } else { k }, name)).collect();
                assert_eq!((kids_of(&a, tick), ticks.iter().filter(|k| k.0 == both).count()), (ticks, 2));
                vec![tick, roll]
            } else {
                let at: usize = shown_screen_parent(&b, HUD_SCREEN).unwrap();
                let mut kids: Vec<(usize, String)> = kids_of(&b, at);
                kids.push((n, kids.last().unwrap().1.clone()));
                assert_eq!((a.els.len(), kids_of(&a, at)), (n + 1, kids), "{path}");
                vec![at]
            };
            for i in (0..n).filter(|i| !changed.contains(i)) {
                assert_eq!(block(&a, i), block(&b, i), "{path} {i}");
            }
        }
        assert_eq!(written, [[MAIN_UPDATE_AINB].as_slice(), &HUD_AINBS].concat());
    }

    #[test]
    fn real_romfs_hud_graphs_are_refused_a_second_time_and_when_master_does_not_hide_the_hud() {
        let Some(rf) = romfs() else { return };
        for (path, hide) in HUD_AINBS.into_iter().zip([55usize, 41, 52]) {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let refusal = |raw: &[u8]| patch_hud_toggle_ainb(raw).unwrap_err().to_string();
            assert_eq!(refusal(&patch_hud_toggle_ainb(&raw).unwrap()), "format: flair hud toggle: the graph already toggles the HUD icons", "{path}");
            let mut a: Ainb = Ainb::parse(&raw).unwrap();
            a.force_bool(hide, "IsVisible", true).unwrap();
            assert_eq!(refusal(&a.write().unwrap()), "format: flair hud toggle: no selector hides the play HUD in Master", "{path}");
        }
    }

    fn shape(a: &Ainb, i: usize) -> Vec<String> {
        let p: &Param = &a.params[i];
        let mut s: Vec<String> = vec![format!("type {} role {}", a.el_type(i), a.els[i][ROLE])];
        for k in 0..6 {
            for g in p.pe[k][0] as usize..(p.pe[k][0] + p.pe[k][1]) as usize {
                s.push(format!("prop {k} {}", a.prop_name(k, g).unwrap_or("?")));
            }
        }
        for k in 0..6 {
            for g in a.input_ids(i, k) {
                let x: Input = a.input(k, g).unwrap();
                s.push(format!("in {k} {}", a.s(x.name)));
            }
        }
        for k in 0..6 {
            s.push(format!("outs {k} {}", p.ioe[k][3]));
        }
        if !p.group(2).is_empty() {
            for k in 0..p.pl.len() {
                s.extend(p.group(k).iter().map(|g| format!("plug {k} {}", a.s(g.b))));
            }
        }
        s
    }

    #[test]
    fn real_romfs_added_node_has_the_shape_of_the_games_own() {
        let Some(rf) = romfs() else { return };
        let checked: [&str; 12] = [
            GET_BOOL_NODE,
            GET_STRUCT_NODE,
            GET_NODE,
            SET_NODE,
            ADD_ONESHOT_NODE,
            ADD_EXEC_NODE,
            CMP_NODE,
            UNLOAD_NODE,
            LOAD_NODE,
            UNLOAD_ONESHOT_NODE,
            LOAD_OPEN_NODE,
            STOP_ANIM_NODE,
        ];
        let mut by_name: std::collections::HashMap<&str, Vec<Vec<String>>> = std::collections::HashMap::new();
        for f in rf.list("Sequence").unwrap() {
            if !f.ends_with(".ainb") {
                continue;
            }
            let a: Ainb = Ainb::parse(&rf.read(&f).unwrap()).unwrap();
            for name in checked {
                for i in a.find_els(name) {
                    by_name.entry(name).or_default().push(shape(&a, i));
                }
            }
        }
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let others: [(&str, fn(&[u8]) -> Res<Vec<u8>>); 3] = [
            (RETRY_AINB, patch_retry_ainb),
            (MAIN_UPDATE_AINB, patch_main_update_ainb),
            (PLUS_MENU_AINB, patch_menu_refresh_ainb),
        ];
        for (path, f) in others.into_iter().chain(HUD_AINBS.map(|p| (p, patch_hud_toggle_ainb as fn(&[u8]) -> Res<Vec<u8>>))) {
            let raw: Vec<u8> = rf.read(path).unwrap();
            let before_n: usize = Ainb::parse(&raw).unwrap().els.len();
            let back: Ainb = Ainb::parse(&f(&raw).unwrap()).unwrap();
            for idx in before_n..back.els.len() {
                let name: &str = back.el_name(idx);
                if !checked.contains(&name) {
                    continue;
                }
                let want: &Vec<Vec<String>> = by_name.get(name).unwrap_or_else(|| panic!("{name}: no vanilla node to compare"));
                seen.insert(checked.iter().copied().find(|c| *c == name).unwrap());
                let have: Vec<String> = shape(&back, idx);
                assert!(want.iter().any(|w| *w == have), "{path} {name}: {have:?} matches none of {want:?}");
            }
        }
        assert!(seen.contains(UNLOAD_ONESHOT_NODE) && seen.contains(LOAD_OPEN_NODE) && seen.contains(STOP_ANIM_NODE), "{seen:?}");
    }

    #[test]
    fn retry_patch_refuses_a_graph_without_do_after_destroy_banc() {
        let Some(rf) = romfs() else { return };
        let mut a: Ainb = Ainb::parse(&rf.read(RETRY_AINB).unwrap()).unwrap();
        let other: u32 = a.pool.add("SomethingElse");
        let target: u32 = a.pool.find(AFTER_DESTROY).unwrap();
        for p in a.params.iter_mut() {
            for g in p.plugs.iter_mut() {
                if g.b == target {
                    g.b = other;
                }
            }
        }
        assert!(add_retry_count(&mut a).is_err());
    }
}
