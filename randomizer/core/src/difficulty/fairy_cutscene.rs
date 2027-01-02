use std::collections::BTreeSet as BS;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb, Plug};
use crate::ap::saved;
use crate::bfevfl::{Bf, Case, Cont, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::difficulty::flows::{self, DATA, IS_BOOL, OVER_FILE, OVER_FLOW, REVIVE};
use crate::difficulty::hook::{self, flag, switch, ACTOR_INFO, PARALLEL};
use crate::error::{Error as E, Res};
use crate::qol::{edit_zs, Have};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const TARGET_VALID: &str = "Ootrr_FairyTargetValid";
pub const TARGET_NAME: &str = "Ootrr_FairyTargetName";
pub const TARGET_POS: &str = "Ootrr_FairyTargetPos";
pub const PLAYER_PACKS: [&str; 3] = ["Pack/Actor/Player_Child.pack.zs", "Pack/Actor/Player_Adult.pack.zs", "Pack/Actor/Player_Base.pack.zs"];
pub const PREDIE_GRAPH: &str = "AI/Player.action.reactionpredie.module.ainb";
pub const REACTION_GRAPHS: [&str; 8] = [
    PREDIE_GRAPH,
    "AI/Player.action.reactionhugehit.module.ainb",
    "AI/Player.action.reactionmediumhit.module.ainb",
    "AI/Player.action.reactionsmallhit.module.ainb",
    "AI/Player.action.reactionlanddamage.module.ainb",
    "AI/Player.action.reactioncombust.module.ainb",
    "AI/Player.action.reactionfrozen.module.ainb",
    "AI/Player.action.reactionparalyze.module.ainb",
];
pub const REVIVAL_PACK: &str = "Pack/Actor/Dm_Npc_RevivalFairy.pack.zs";
pub const REVIVAL_GRAPH: &str = "AI/Dm_Npc_RevivalFairy.root.ainb";
pub const REVIVAL_ACTOR: &str = "Dm_Npc_RevivalFairy";
pub const MARK: &str = "OOTRRFairyCutscene";

const ACTOR_LINK: &str = "game::actor::ActorLinkBase";
const DMG_QUERY: &str = "QueryGetLastExternalDamageData";
const IS_TARGET_AFF: &str = "QueryAffiliationIsTargetAffiliation";
const ACTOR_NAME: &str = "QueryGenericGetActorName";
const SET_BOOL: &str = "OneShotSetNonStructGameDataBool";
const GET_BOOL: &str = "QueryGetNonStructGameDataBool";
const SET_STR: &str = "OneShotSetNonStructGameDataString64";
const GET_STR: &str = "QueryGetNonStructGameDataString64";
const SET_VEC3: &str = "OneShotSetNonStructGameDataVector3";
const GET_VEC3: &str = "QueryGetNonStructGameDataVector3";
const SEARCH_ACTOR: &str = "QueryGenericSearchActorByNameWithInstanceName";
const VALID_ACTOR: &str = "QueryGenericIsValidActorFromInput";
const ACTOR_POS: &str = "QueryGenericGetActorPosFromInput";
const CLEAR_BIND: &str = "OneShotModelBindClearModelBind";
const SET_BIND: &str = "OneShotModelBindSetModelBind";
const FORCE_POS: &str = "ExecuteActorForceSetPos";
const OWN_POS: &str = "QueryActorGetPosition";
const APPROACH: &str = "QueryMathApproachVector3";
const TIMER: &str = "SelectorGenericFrameCounter";
const PLAY_AS: &str = "ExecuteASPlay";
const IDLE: &str = "ExecuteGenericDummyAction";
const SLEEP: &str = "OneShotActorSleepThis";
const SEQUENTIAL: u16 = 2;

const FLY_FRAMES: f32 = 45.0;
const FLY_RATIO: f32 = 0.14;
const SPIRAL_RATE: f32 = 0.75;
const LINK_WAIT_FRAMES: i32 = 60;
const FADE_FRAMES: i32 = 45;
const CAM_FRAMES: i32 = 60;
const HOLD_FRAMES: i32 = 225;
pub const PLAYER_HEAP: i32 = 0x8000;
pub const FAIRY_HEAP: i32 = 0x8000;

const POST_PROC: &str = "PostProcessingActor";
const END_FILTER: &str = "EventEndGameOverFilter";
const CAMERA: &str = "EventCamera";
const MOVE_CAM: &str = "EventMoveToTargetPosCamera";
const SYSTEM: &str = "EventSystemActor";
const WAIT: &str = "EventWait";
const IS_ABYSS: &str = "EventQueryPlayerIsAbyss";
const TRUE: u32 = 0x8000_0001;
const FALSE: u32 = 0;

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = PLAYER_PACKS.iter().map(|s| (*s).to_string()).collect();
    out.push(REVIVAL_PACK.to_string());
    out
}

fn hash_of(r: &Node) -> Option<u32> {
    match r.get("Hash")? {
        Node::U32(h) => Some(*h),
        Node::U64(h) => u32::try_from(*h).ok(),
        Node::I32(h) => Some(*h as u32),
        _ => None,
    }
}

pub(crate) fn has_hash(y: &Byml, target: u32) -> bool {
    let Some(Node::Map(m)) = y.root.get("Data") else {
        return false;
    };
    for (k, v) in m {
        if k == "Bool64bitKey" {
            continue;
        }
        if v.as_arr().unwrap_or(&[]).iter().any(|r| hash_of(r) == Some(target)) {
            return true;
        }
    }
    false
}

pub(crate) fn ram_bool_row(name: &str) -> Node {
    Node::Map(vec![
        ("DefaultValue".to_string(), Node::Bool(false)),
        ("Hash".to_string(), Node::U32(saved::hash(name))),
        ("ResetTypeValue".to_string(), Node::I32(0)),
        ("SaveFileIndex".to_string(), Node::I32(-1)),
    ])
}

fn ram_str64_row(name: &str) -> Node {
    Node::Map(vec![
        ("DefaultValue".to_string(), Node::Str(String::new())),
        ("Hash".to_string(), Node::U32(saved::hash(name))),
        ("ResetTypeValue".to_string(), Node::I32(0)),
        ("SaveFileIndex".to_string(), Node::I32(-1)),
    ])
}

fn ram_vec3_row(name: &str) -> Node {
    let zero: Node = Node::Map(vec![
        ("x".to_string(), Node::F32(0.0)),
        ("y".to_string(), Node::F32(0.0)),
        ("z".to_string(), Node::F32(0.0)),
    ]);
    Node::Map(vec![
        ("DefaultValue".to_string(), zero),
        ("Hash".to_string(), Node::U32(saved::hash(name))),
        ("ResetTypeValue".to_string(), Node::I32(0)),
        ("SaveFileIndex".to_string(), Node::I32(-1)),
    ])
}

pub fn patch_game_data(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for name in [TARGET_VALID, TARGET_NAME, TARGET_POS] {
        if has_hash(&y, saved::hash(name)) {
            return Err(E::Format("fairy cutscene: game data rows already exist"));
        }
    }
    let bools: &mut Vec<Node> = y
        .root
        .get_mut("Data")
        .and_then(|d| d.get_mut("Bool"))
        .and_then(|b| b.as_arr_mut())
        .ok_or(E::Format("fairy cutscene: GameDataList lacks Bool table"))?;
    bools.push(ram_bool_row(TARGET_VALID));
    let strs: &mut Vec<Node> = y
        .root
        .get_mut("Data")
        .and_then(|d| d.get_mut("String64"))
        .and_then(|b| b.as_arr_mut())
        .ok_or(E::Format("fairy cutscene: GameDataList lacks String64 table"))?;
    strs.push(ram_str64_row(TARGET_NAME));
    let vecs: &mut Vec<Node> = y
        .root
        .get_mut("Data")
        .and_then(|d| d.get_mut("Vector3"))
        .and_then(|b| b.as_arr_mut())
        .ok_or(E::Format("fairy cutscene: GameDataList lacks Vector3 table"))?;
    vecs.push(ram_vec3_row(TARGET_POS));
    y.write()
}

pub fn patch_predie(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(SET_STR).into_iter().any(|i| a.in_str(i, "GameDataFullName") == Some(TARGET_NAME)) {
        return Err(E::Format("fairy cutscene: reactionpredie already patched"));
    }
    let root: usize = (0..a.els.len())
        .find(|&i| a.el_type(i) == PARALLEL)
        .ok_or(E::Format("fairy cutscene: reactionpredie lacks Simultaneous root"))?;
    let dmg: usize = a.add_node(
        &Spec::query(DMG_QUERY, "ootrr fairy killer dmg")
            .idle(0, "DamageAttr", 0i32.to_le_bytes().to_vec())
            .out(0, "AttackerAffiliation")
            .spare(0, "DamageIntensity")
            .spare(0, "DamageRepresentativeActorLastAffiliation")
            .spare(0, "KnockbackIntensity")
            .spare(1, "IsDamagedFromShootable")
            .spare(1, "IsOnDamageAttribute")
            .spare(1, "IsValidAttackerActorLink")
            .out(1, "IsValidAttackerPos")
            .spare(1, "IsValidDamagePos")
            .spare(1, "IsValidKnockbackIntensity")
            .out(4, "AttackerPos")
            .spare(4, "DamagePos")
            .out_ptr("AttackerActorLink", ACTOR_LINK),
    )?;
    let is_enemy: usize = a.add_node(&Spec::query(IS_TARGET_AFF, "ootrr fairy killer is enemy").linked(0, "Affiliation", dmg, 0).out(1, "IsTarget"))?;
    let info: usize = a.add_node(
        &Spec::query(ACTOR_NAME, "ootrr fairy killer name")
            .linked_ptr("Actor", ACTOR_LINK, dmg)
            .spare(3, "ActorFileName")
            .spare(3, "ActorInstanceName")
            .out(3, "ActorName"),
    )?;
    let valid_key: Vec<u8> = a.pool.add(TARGET_VALID).to_le_bytes().to_vec();
    let name_key: Vec<u8> = a.pool.add(TARGET_NAME).to_le_bytes().to_vec();
    let pos_key: Vec<u8> = a.pool.add(TARGET_POS).to_le_bytes().to_vec();
    let set_valid: usize = a.add_node(
        &Spec::node(SET_BOOL, "ootrr fairy killer valid")
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .linked(1, "Value", dmg, 3)
            .constant(3, "GameDataFullName", valid_key.clone()),
    )?;
    let set_name: usize = a.add_node(
        &Spec::node(SET_STR, "ootrr fairy killer actor name")
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(3, "GameDataFullName", name_key)
            .linked(3, "Value", info, 2),
    )?;
    let set_pos: usize = a.add_node(
        &Spec::node(SET_VEC3, "ootrr fairy killer pos")
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(3, "GameDataFullName", pos_key)
            .linked(4, "Value", dmg, 0),
    )?;
    let save: usize = a.add_node(
        &Spec::composite(PARALLEL, "ootrr fairy killer save")
            .prop(0, "EndPolicy", vec![0; 4])
            .prop(0, "ResultPolicy", vec![0; 4])
            .kid(set_valid, "")
            .kid(set_name, "")
            .kid(set_pos, ""),
    )?;
    let clear_valid: usize = a.add_node(
        &Spec::node(SET_BOOL, "ootrr fairy killer not enemy")
            .prop(1, "ExecuteEveryFrame", flag(false))
            .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
            .constant(1, "Value", flag(false))
            .constant(3, "GameDataFullName", valid_key),
    )?;
    let check_enemy: usize = a.add_node(&switch("ootrr fairy killer enemy check", is_enemy, save, clear_valid))?;
    let at: usize = a.params[root].pl[2][0] as usize;
    let empty: u32 = a.pool.add("");
    a.params[root].add_plug(2, at, Plug { a: check_enemy as u32, b: empty, extra: Vec::new() })?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("fairy cutscene predie: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("fairy cutscene: reactionpredie does not round-trip"));
    }
    Ok(out)
}

fn fly_timer_to(a: &mut Ainb, tag: &str, own_pos: usize, dst_pos: usize) -> Res<usize> {
    let app_seed: String = format!("{tag} approach");
    let mut approach_spec: Spec = Spec::node(APPROACH, &app_seed)
        .prop(1, "IsNormalized", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .prop(2, "Ratio", FLY_RATIO.to_le_bytes().to_vec())
        .linked(4, "Current", own_pos, 0)
        .linked(4, "Target", dst_pos, 0)
        .out(4, "Result");
    approach_spec.role = QUERY;
    let approach: usize = a.add_node(&approach_spec)?;
    let move_pos: usize = a.add_node(&Spec::node(FORCE_POS, &format!("{tag} step")).linked(4, "Destination", approach, 0))?;
    let wait_cmd: Vec<u8> = a.pool.add("Wait").to_le_bytes().to_vec();
    let empty_str: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let fly_as: usize = a.add_node(
        &Spec::node(PLAY_AS, &format!("{tag} wait as"))
            .prop(1, "BusyUntilFinished", flag(false))
            .prop(1, "IsIgnoreSameCommand", flag(true))
            .prop(2, "PlayRate", 1.0f32.to_le_bytes().to_vec())
            .prop(3, "ASCommand", wait_cmd)
            .prop(3, "Partial", empty_str),
    )?;
    let fly_both: usize = a.add_node(
        &Spec::composite(PARALLEL, &format!("{tag} move and wait"))
            .prop(0, "EndPolicy", vec![0; 4])
            .prop(0, "ResultPolicy", vec![0; 4])
            .kid(move_pos, "")
            .kid(fly_as, ""),
    )?;
    let done: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} done")))?;
    a.add_node(
        &Spec::node(TIMER, &format!("{tag} timer"))
            .prop(1, "IsCountUpdateOnReset", flag(false))
            .prop(1, "IsLoop", flag(false))
            .prop(1, "NoChangeWhenChildIsBusy", flag(false))
            .prop(1, "SelectChildOnEnterOnly", flag(false))
            .prop(2, "CountFrames", FLY_FRAMES.to_le_bytes().to_vec())
            .prop(2, "RandomAddCountFrames", 0f32.to_le_bytes().to_vec())
            .spare(2, "CurrentFrame")
            .spare(2, "FinishFrame")
            .kid(fly_both, "NotFinish")
            .kid(done, "Finish"),
    )
}

fn seq_node(a: &mut Ainb, seed: &str, kids: &[usize]) -> Res<usize> {
    let mut s: Spec = Spec::composite(SEQUENTIAL, seed)
        .prop(0, "BusyPolicy", vec![0; 4])
        .prop(1, "IsDelayJudge", flag(false))
        .prop(1, "IsLoop", flag(false))
        .prop(1, "IsUpdateNextInFrame", flag(false))
        .prop(0, "NumLoop", vec![0; 4])
        .prop(0, "PlayPolicy", vec![0; 4])
        .prop(0, "ResultPolicy", vec![0; 4]);
    for &k in kids {
        s = s.kid(k, "");
    }
    a.add_node(&s)
}

fn play_resurrection(a: &mut Ainb, seed: &str) -> Res<usize> {
    let res_cmd: Vec<u8> = a.pool.add("Resurrection").to_le_bytes().to_vec();
    let empty_str: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(PLAY_AS, seed)
            .prop(1, "BusyUntilFinished", flag(true))
            .prop(1, "IsIgnoreSameCommand", flag(false))
            .prop(2, "PlayRate", SPIRAL_RATE.to_le_bytes().to_vec())
            .prop(3, "ASCommand", res_cmd)
            .prop(3, "Partial", empty_str),
    )
}

pub fn patch_revival_fairy(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.find_els(GET_BOOL).into_iter().any(|i| a.in_str(i, "GameDataFullName") == Some(TARGET_VALID)) {
        return Err(E::Format("fairy cutscene: revival fairy already patched"));
    }
    let sleep: usize = *a
        .find_els(SLEEP)
        .first()
        .ok_or(E::Format("fairy cutscene: revival fairy lacks sleep node"))?;
    let (seq, pos): (usize, usize) = a.parent_of(sleep).map_err(|_| E::Format("fairy cutscene: sleep node has no Sequential parent"))?;
    if a.el_type(seq) != SEQUENTIAL {
        return Err(E::Format("fairy cutscene: sleep parent is not Sequential"));
    }
    let valid_key: Vec<u8> = a.pool.add(TARGET_VALID).to_le_bytes().to_vec();
    let name_key: Vec<u8> = a.pool.add(TARGET_NAME).to_le_bytes().to_vec();
    let pos_key: Vec<u8> = a.pool.add(TARGET_POS).to_le_bytes().to_vec();
    let empty_key: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let mut get_valid: Spec = Spec::node(GET_BOOL, "ootrr fairy has target")
        .prop(1, "DispError", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .constant(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .constant(1, "IsDirect", flag(false))
        .constant(3, "GameDataFullName", valid_key.clone())
        .out(1, "Value");
    get_valid.role = QUERY;
    let has_target: usize = a.add_node(&get_valid)?;
    let mut get_name_spec: Spec = Spec::node(GET_STR, "ootrr fairy target name")
        .prop(1, "DispError", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .idle(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .idle(1, "IsDirect", flag(false))
        .constant(3, "GameDataFullName", name_key)
        .out(3, "Value");
    get_name_spec.role = QUERY;
    let get_name: usize = a.add_node(&get_name_spec)?;
    let search: usize = a.add_node(
        &Spec::query(SEARCH_ACTOR, "ootrr fairy find killer")
            .linked(3, "ActorName", get_name, 0)
            .constant(3, "InstanceName", empty_key)
            .out_ptr("Actor", ACTOR_LINK),
    )?;
    let actor_ok: usize = a.add_node(&Spec::query(VALID_ACTOR, "ootrr fairy killer valid").linked_ptr("Actor", ACTOR_LINK, search).out(1, "Bool"))?;
    let own_pos: usize = a.add_node(&Spec::query(OWN_POS, "ootrr fairy own pos").out(4, "Position"))?;
    let live_pos: usize = a.add_node(&Spec::query(ACTOR_POS, "ootrr fairy live killer pos").linked_ptr("Actor", ACTOR_LINK, search).out(4, "Pos"))?;
    let mut fb_pos_spec: Spec = Spec::node(GET_VEC3, "ootrr fairy fallback pos")
        .prop(1, "DispError", flag(false))
        .prop(1, "OutputOnlyOnEnter", flag(false))
        .idle(0, "GameDataIndex", (-1i32).to_le_bytes().to_vec())
        .idle(1, "IsDirect", flag(false))
        .constant(3, "GameDataFullName", pos_key)
        .out(4, "Value");
    fb_pos_spec.role = QUERY;
    let fb_pos: usize = a.add_node(&fb_pos_spec)?;
    let unbind_live: usize = a.add_node(&Spec::node(CLEAR_BIND, "ootrr fairy unbind live").prop(1, "ExecuteEveryFrame", flag(false)))?;
    let fly_live: usize = fly_timer_to(&mut a, "ootrr fairy fly live", own_pos, live_pos)?;
    let root_bone: Vec<u8> = a.pool.add("Root").to_le_bytes().to_vec();
    let bind_enemy: usize = a.add_node(
        &Spec::node(SET_BIND, "ootrr fairy bind killer")
            .prop(1, "ExecuteEveryFrame", flag(false))
            .idle(1, "IsEntityBind", flag(true))
            .constant(3, "BoneName", root_bone)
            .idle(4, "RotOffset", vec![0; 12])
            .idle(4, "TransOffset", vec![0; 12])
            .linked_ptr("Actor", ACTOR_LINK, search),
    )?;
    let spiral_live: usize = play_resurrection(&mut a, "ootrr fairy live spiral")?;
    let live_seq: usize = seq_node(&mut a, "ootrr fairy live seq", &[unbind_live, fly_live, bind_enemy, spiral_live])?;
    let unbind_fb: usize = a.add_node(&Spec::node(CLEAR_BIND, "ootrr fairy unbind fb").prop(1, "ExecuteEveryFrame", flag(false)))?;
    let fly_fb: usize = fly_timer_to(&mut a, "ootrr fairy fly fb", own_pos, fb_pos)?;
    let spiral_fb: usize = play_resurrection(&mut a, "ootrr fairy fb spiral")?;
    let fb_seq: usize = seq_node(&mut a, "ootrr fairy fb seq", &[unbind_fb, fly_fb, spiral_fb])?;
    let pick_target: usize = a.add_node(&switch("ootrr fairy killer found", actor_ok, live_seq, fb_seq))?;
    let idle_none: usize = a.add_node(&Spec::node(IDLE, "ootrr fairy no target"))?;
    let branch: usize = a.add_node(&switch("ootrr fairy target branch", has_target, pick_target, idle_none))?;
    let empty: u32 = a.pool.add("");
    a.params[seq].add_plug(2, pos, Plug { a: branch as u32, b: empty, extra: Vec::new() })?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("fairy cutscene revival: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out {
        return Err(E::Format("fairy cutscene: revival fairy does not round-trip"));
    }
    Ok(out)
}

fn cont(items: Vec<(&str, Val)>) -> Option<Cont> {
    Some(Cont { items: items.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })
}

fn set_item(c: &mut Cont, key: &str, val: Val) {
    if let Some((_, v)) = c.items.iter_mut().find(|(k, _)| k == key) {
        *v = val;
    } else {
        c.items.push((key.to_string(), val));
    }
}

fn find_actor_action(f: &Flow, actor: &str, act: &str) -> Res<(u16, u16)> {
    let ai: usize = f
        .actors
        .iter()
        .position(|a| a.name == actor && a.sub.is_empty())
        .ok_or_else(|| E::Msg(format!("fairy cutscene: actor {actor} missing from {OVER_FLOW}")))?;
    let act_i: usize = f.actors[ai]
        .actions
        .iter()
        .position(|s| s == act)
        .ok_or_else(|| E::Msg(format!("fairy cutscene: action {actor}::{act} missing from {OVER_FLOW}")))?;
    Ok((ai as u16, act_i as u16))
}

fn ensure_query(f: &mut Flow, actor: &str, qname: &str) -> Res<(u16, u16)> {
    let ai: usize = f
        .actors
        .iter()
        .position(|a| a.name == actor && a.sub.is_empty())
        .ok_or_else(|| E::Msg(format!("fairy cutscene: actor {actor} missing from {OVER_FLOW}")))?;
    if let Some(qi) = f.actors[ai].queries.iter().position(|s| s == qname) {
        return Ok((ai as u16, qi as u16));
    }
    let qi: usize = f.actors[ai].queries.len();
    f.actors[ai].queries.push(qname.to_string());
    Ok((ai as u16, qi as u16))
}

fn clone_cam_params(f: &Flow) -> Res<Cont> {
    let (ca, cm): (u16, u16) = find_actor_action(f, CAMERA, MOVE_CAM)?;
    let found: Option<&Cont> = f.events.iter().find_map(|ev| match &ev.kind {
        Kind::Action { actor, act, params: Some(c), .. } if *actor == ca && *act == cm => {
            c.items.iter().any(|(k, v)| k == "Actor1ActorName" && *v == Val::Str("Player_Event".to_string())).then_some(c)
        }
        _ => None,
    });
    let mut c: Cont = found.ok_or(E::Format("fairy cutscene: DmF_SY_GameOver lacks Player_Event camera template"))?.clone();
    set_item(&mut c, "IsWaitEnd", Val::Bool(TRUE));
    set_item(&mut c, "MoveTime", Val::Int(CAM_FRAMES));
    set_item(&mut c, "PosVectorSetType", Val::Int(3));
    set_item(&mut c, "AtVectorSetType", Val::Int(3));
    set_item(&mut c, "Actor1ActorName", Val::Str("Player_Event".to_string()));
    set_item(&mut c, "Actor1InstanceName", Val::Str(String::new()));
    set_item(&mut c, "PosVector", Val::Floats(vec![0.0, 2.6, -5.2]));
    set_item(&mut c, "AtVector", Val::Floats(vec![0.0, 1.3, 0.0]));
    set_item(&mut c, "IsIgnorePosVectorReferenceActorRot", Val::Bool(TRUE));
    set_item(&mut c, "IsIgnoreAtVectorReferenceActorRot", Val::Bool(TRUE));
    set_item(&mut c, "IsAtVectorReferenceActorPosOnce", Val::Bool(TRUE));
    set_item(&mut c, "IsPosVectorReferenceActorPosOnce", Val::Bool(TRUE));
    set_item(&mut c, "TargetFovy", Val::Float(58.0));
    Ok(c)
}

pub fn patch_gameover_flow(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.iter_mut().find(|fl| fl.name == OVER_FLOW).ok_or(E::Format("fairy cutscene: DmF_SY_GameOver flow missing"))?;
    if f.events.iter().any(|ev| ev.name.starts_with(MARK)) {
        return Err(E::Format("fairy cutscene: DmF_SY_GameOver already patched"));
    }
    let anchor: usize = f
        .events
        .iter()
        .position(|ev| ev.name.starts_with(flows::FAIRY_MARK))
        .or_else(|| {
            let (pa, ra): (u16, u16) = find_actor_action(f, flows::PLAYER, REVIVE).ok()?;
            f.events.iter().position(|ev| matches!(ev.kind, Kind::Action { actor, act, .. } if actor == pa && act == ra))
        })
        .ok_or(E::Format("fairy cutscene: FairyRecovery anchor not found"))?;
    let old_next: u16 = match &f.events[anchor].kind {
        Kind::Action { next, .. } => *next,
        _ => return Err(E::Format("fairy cutscene: anchor is not an action")),
    };
    let (da, dq): (u16, u16) = ensure_query(f, DATA, IS_BOOL)?;
    let (da_set, set_bool_act): (u16, u16) = flows::action(f, DATA, flows::SET_BOOL)?;
    let (pa_q, is_abyss_q): (u16, u16) = ensure_query(f, flows::PLAYER, IS_ABYSS)?;
    let (ppa, pp_end): (u16, u16) = find_actor_action(f, POST_PROC, END_FILTER)?;
    let (ca, cm): (u16, u16) = find_actor_action(f, CAMERA, MOVE_CAM)?;
    let (sa, sw): (u16, u16) = find_actor_action(f, SYSTEM, WAIT)?;
    let cam_params: Cont = clone_cam_params(f)?;
    let hold: u16 = f.push(
        format!("{MARK}Hold"),
        Kind::Action { next: old_next, actor: sa, act: sw, params: cont(vec![("Frames", Val::Int(HOLD_FRAMES)), ("IsWaitEnd", Val::Bool(TRUE))]) },
    )?;
    let cam: u16 = f.push(format!("{MARK}Cam"), Kind::Action { next: hold, actor: ca, act: cm, params: Some(cam_params) })?;
    let fade: u16 = f.push(
        format!("{MARK}Fade"),
        Kind::Action {
            next: cam,
            actor: ppa,
            act: pp_end,
            params: cont(vec![("IsWaitEnd", Val::Bool(FALSE)), ("RequiredFrame", Val::Int(FADE_FRAMES)), ("StartRadius", Val::Float(0.6)), ("EndRadius", Val::Float(1.8))]),
        },
    )?;
    let wait_link: u16 = f.push(
        format!("{MARK}LinkWait"),
        Kind::Action { next: fade, actor: sa, act: sw, params: cont(vec![("Frames", Val::Int(LINK_WAIT_FRAMES)), ("IsWaitEnd", Val::Bool(TRUE))]) },
    )?;
    let ask: u16 = f.push(
        format!("{MARK}Ask"),
        Kind::Switch {
            actor: da,
            query: dq,
            params: cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(TARGET_VALID.to_string()))]),
            cases: vec![Case { val: 0, ev: wait_link }, Case { val: 1, ev: old_next }],
        },
    )?;
    let clear_abyss: u16 = f.push(
        format!("{MARK}ClearAbyss"),
        Kind::Action {
            next: old_next,
            actor: da_set,
            act: set_bool_act,
            params: cont(vec![("GameDataName", Val::Str(TARGET_VALID.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Bool(FALSE))]),
        },
    )?;
    let is_abyss: u16 = f.push(
        format!("{MARK}IsAbyss"),
        Kind::Switch {
            actor: pa_q,
            query: is_abyss_q,
            params: None,
            cases: vec![Case { val: 0, ev: clear_abyss }, Case { val: 1, ev: ask }],
        },
    )?;
    if let Kind::Action { next, .. } = &mut f.events[anchor].kind {
        *next = is_abyss;
    }
    let end_filter_idx: usize = f
        .events
        .iter()
        .position(|ev| match &ev.kind {
            Kind::Action { actor, act, params: Some(c), .. } if *actor == ppa && *act == pp_end => {
                !ev.name.starts_with(MARK) && c.items.iter().any(|(k, v)| k == "RequiredFrame" && *v == Val::Int(90))
            }
            _ => false,
        })
        .ok_or(E::Format("fairy cutscene: vanilla 90f EventEndGameOverFilter not found"))?;
    let end_filter_next: u16 = match &f.events[end_filter_idx].kind {
        Kind::Action { next, .. } => *next,
        _ => return Err(E::Format("fairy cutscene: end filter is not an action")),
    };
    let clear_flag: u16 = f.push(
        format!("{MARK}Clear"),
        Kind::Action {
            next: end_filter_next,
            actor: da_set,
            act: set_bool_act,
            params: cont(vec![("GameDataName", Val::Str(TARGET_VALID.to_string())), ("Index", Val::Int(-1)), ("Value", Val::Bool(FALSE))]),
        },
    )?;
    let skip_filter: u16 = f.push(
        format!("{MARK}SkipFilter"),
        Kind::Switch {
            actor: da,
            query: dq,
            params: cont(vec![("Index", Val::Int(-1)), ("GameDataName", Val::Str(TARGET_VALID.to_string()))]),
            cases: vec![Case { val: 0, ev: clear_flag }, Case { val: 1, ev: end_filter_idx as u16 }],
        },
    )?;
    let mut patched_fork: bool = false;
    for ev in &mut f.events {
        if let Kind::Fork { forks, .. } = &mut ev.kind {
            for target in forks.iter_mut() {
                if *target == end_filter_idx as u16 {
                    *target = skip_filter;
                    patched_fork = true;
                }
            }
        }
    }
    if !patched_fork {
        return Err(E::Format("fairy cutscene: Fork targeting 90f EventEndGameOverFilter not found"));
    }
    let out: Vec<u8> = b.write()?;
    let back: Bf = Bf::parse(&out)?;
    if back != b {
        return Err(E::Format("fairy cutscene: DmF_SY_GameOver does not round-trip"));
    }
    Ok(out)
}

fn patch_pack(rf: &mut Romfs, have: Have, path: &str, entry_name: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<Out> {
    let (z_in, old_len, mut es): (Vec<u8>, usize, Vec<Entry>) = hook::opened(rf, have, path)?;
    let idx: usize = es
        .iter()
        .position(|e| e.name == entry_name)
        .ok_or_else(|| E::Msg(format!("fairy cutscene: {entry_name} missing in {path}")))?;
    es[idx].data = f(&es[idx].data)?;
    let new_raw: Vec<u8> = sarc::write(&es)?;
    let z_out: Vec<u8> = zs::compress_raw(&new_raw, zs::dict_of(&z_in))?;
    Ok(Out { path: path.to_string(), old: old_len, new: new_raw.len(), z: z_out })
}

fn patch_pack_many(rf: &mut Romfs, have: Have, path: &str, entries: &[&str], f: fn(&[u8]) -> Res<Vec<u8>>) -> Res<Out> {
    let (z_in, old_len, mut es): (Vec<u8>, usize, Vec<Entry>) = hook::opened(rf, have, path)?;
    for &entry_name in entries {
        let idx: usize = es
            .iter()
            .position(|e| e.name == entry_name)
            .ok_or_else(|| E::Msg(format!("fairy cutscene: {entry_name} missing in {path}")))?;
        es[idx].data = f(&es[idx].data)?;
    }
    let new_raw: Vec<u8> = sarc::write(&es)?;
    let z_out: Vec<u8> = zs::compress_raw(&new_raw, zs::dict_of(&z_in))?;
    Ok(Out { path: path.to_string(), old: old_len, new: new_raw.len(), z: z_out })
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut outs: Vec<Out> = Vec::new();
    outs.push(edit_zs(rf, have, LIST, patch_game_data)?);
    for pack in PLAYER_PACKS {
        outs.push(patch_pack_many(rf, have, pack, &REACTION_GRAPHS, patch_predie)?);
    }
    outs.push(patch_pack(rf, have, REVIVAL_PACK, REVIVAL_GRAPH, patch_revival_fairy)?);
    outs.push(edit_zs(rf, have, OVER_FILE, patch_gameover_flow)?);
    let players: BS<String> = ["Player_Child", "Player_Adult", "Player_Base"].into_iter().map(str::to_string).collect();
    let fairy_set: BS<String> = [REVIVAL_ACTOR.to_string()].into_iter().collect();
    outs.push(edit_zs(rf, have, ACTOR_INFO, |raw| {
        let step1: Vec<u8> = hook::grow_heap(raw, &players, PLAYER_HEAP, "fairy cutscene players")?;
        hook::grow_heap(&step1, &fairy_set, FAIRY_HEAP, "fairy cutscene revival")
    })?);
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::show::show;
    use crate::romfs::Romfs;
    use crate::sarc;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn feat_fairy_cutscene_stages_gamedata_player_predie_revival_fairy_and_gameover_flow() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        assert_eq!(outs.len(), 7);
        let at = |p: &str| -> &Out { outs.iter().find(|o| o.path == p).unwrap_or_else(|| panic!("missing {p}")) };
        let gdl: Byml = Byml::parse(&rf.zs.decompress(&at(LIST).z).unwrap()).unwrap();
        assert!(has_hash(&gdl, saved::hash(TARGET_VALID)));
        assert!(has_hash(&gdl, saved::hash(TARGET_NAME)));
        assert!(has_hash(&gdl, saved::hash(TARGET_POS)));
        let mut predie_copies: Vec<Vec<u8>> = Vec::new();
        for pack in PLAYER_PACKS {
            let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&at(pack).z).unwrap()).unwrap();
            for graph in REACTION_GRAPHS {
                let raw: &[u8] = &sarc::get(&es, graph).unwrap().data;
                let a: Ainb = Ainb::parse(raw).unwrap();
                assert!(audit(&a).is_empty(), "{pack} {graph} audit failed");
                let txt: String = show(&a);
                assert!(txt.contains(DMG_QUERY) && txt.contains(IS_TARGET_AFF) && txt.contains(ACTOR_NAME) && txt.contains(TARGET_VALID) && txt.contains(TARGET_NAME) && txt.contains(TARGET_POS));
                assert!(patch_predie(raw).is_err(), "{graph} double patch refused");
            }
            predie_copies.push(sarc::get(&es, PREDIE_GRAPH).unwrap().data.clone());
        }
        assert_eq!(predie_copies[0], predie_copies[1], "Player_Child and Player_Adult predie match identically");
        assert_eq!(predie_copies[0], predie_copies[2], "Player_Child and Player_Base predie match identically");
        let rev_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&at(REVIVAL_PACK).z).unwrap()).unwrap();
        let rev_raw: &[u8] = &sarc::get(&rev_es, REVIVAL_GRAPH).unwrap().data;
        let rev_a: Ainb = Ainb::parse(rev_raw).unwrap();
        assert!(audit(&rev_a).is_empty(), "revival fairy audit failed");
        let rev_txt: String = show(&rev_a);
        for needle in [CLEAR_BIND, SEARCH_ACTOR, ACTOR_POS, APPROACH, FORCE_POS, SET_BIND, TARGET_VALID, TARGET_NAME, TARGET_POS, "Wait", "Resurrection"] {
            assert!(rev_txt.contains(needle), "{needle} missing in revival fairy graph");
        }
        assert!(patch_revival_fairy(rev_raw).is_err(), "revival double patch refused");
        let bf: Bf = Bf::parse(&rf.zs.decompress(&at(OVER_FILE).z).unwrap()).unwrap();
        let fl: &Flow = bf.flows.iter().find(|fl| fl.name == OVER_FLOW).unwrap();
        for suffix in ["IsAbyss", "ClearAbyss", "Ask", "LinkWait", "Fade", "Cam", "Hold", "Clear", "SkipFilter"] {
            assert!(fl.events.iter().any(|ev| ev.name == format!("{MARK}{suffix}")), "missing {MARK}{suffix}");
        }
        assert!(!fl.actors.iter().any(|a| a.name == REVIVAL_ACTOR), "DmF_SY_GameOver must not bind or spawn RevivalFairy");
        for clear_name in [format!("{MARK}Clear"), format!("{MARK}ClearAbyss")] {
            let (da_i, act_i): (u16, u16) = match fl.events.iter().find(|ev| ev.name == clear_name).unwrap().kind {
                Kind::Action { actor, act, .. } => (actor, act),
                _ => panic!("{clear_name} must be an Action"),
            };
            assert_eq!(fl.actors[da_i as usize].actions[act_i as usize], flows::SET_BOOL);
        }
        let mut rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        for o in &outs {
            crate::staging::grow_out(&mut rf, &mut rst, o).unwrap();
        }
    }

    #[test]
    fn abyss_revive_skips_enemy_cutscene_and_clears_target_flag() {
        use crate::bfevfl::flow::NONE;
        use crate::bfevfl::{Actor, Entry as FlowEntry, Event};

        let actor = |name: &str, actions: &[&str], queries: &[&str]| -> Actor {
            Actor {
                name: name.to_string(),
                sub: String::new(),
                arg: String::new(),
                actions: actions.iter().map(|s| s.to_string()).collect(),
                queries: queries.iter().map(|s| s.to_string()).collect(),
                params: None,
                ep: 0xFFFF,
                cut: 1,
            }
        };
        let cam_tpl: Option<Cont> = cont(vec![("Actor1ActorName", Val::Str(flows::PLAYER.to_string())), ("MoveTime", Val::Int(90))]);
        let raw: Vec<u8> = Bf {
            ver: [0, 4, 0, 0],
            bom: 0xFEFF,
            shift: 3,
            pad: 0,
            name: OVER_FLOW.to_string(),
            flows: vec![Flow {
                name: OVER_FLOW.to_string(),
                actors: vec![
                    actor(flows::PLAYER, &[REVIVE], &[IS_ABYSS]),
                    actor(DATA, &[flows::SET_BOOL], &[IS_BOOL]),
                    actor(POST_PROC, &[END_FILTER], &[]),
                    actor(CAMERA, &[MOVE_CAM], &[]),
                    actor(SYSTEM, &[WAIT], &[]),
                ],
                events: vec![
                    Event { name: "Revive".to_string(), kind: Kind::Action { next: 1, actor: 0, act: 0, params: None } },
                    Event { name: "ReviveFork".to_string(), kind: Kind::Fork { join: 2, forks: vec![3] } },
                    Event { name: "ReviveJoin".to_string(), kind: Kind::Join { next: NONE } },
                    Event { name: "AbyssCheck".to_string(), kind: Kind::Switch { actor: 0, query: 0, params: None, cases: vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: 4 }] } },
                    Event { name: "NonAbyssFork".to_string(), kind: Kind::Fork { join: 5, forks: vec![6] } },
                    Event { name: "NonAbyssJoin".to_string(), kind: Kind::Join { next: NONE } },
                    Event { name: "VanillaFilter".to_string(), kind: Kind::Action { next: NONE, actor: 2, act: 0, params: cont(vec![("RequiredFrame", Val::Int(90))]) } },
                    Event { name: "CamTemplate".to_string(), kind: Kind::Action { next: NONE, actor: 3, act: 0, params: cam_tpl } },
                ],
                entries: vec![FlowEntry { name: "FairyRecovery".to_string(), subs: Vec::new(), vars: Vec::new(), main: 0, pad: 0 }],
            }],
            tls: Vec::new(),
        }
        .write()
        .unwrap();
        let patched: Vec<u8> = patch_gameover_flow(&raw).unwrap();
        let bf: Bf = Bf::parse(&patched).unwrap();
        let fl: &Flow = &bf.flows[0];
        let find = |suffix: &str| -> u16 { fl.events.iter().position(|ev| ev.name == format!("{MARK}{suffix}")).unwrap() as u16 };
        let is_abyss_id: u16 = find("IsAbyss");
        let clear_abyss_id: u16 = find("ClearAbyss");
        let ask_id: u16 = find("Ask");
        let wait_link_id: u16 = find("LinkWait");
        let clear_id: u16 = find("Clear");
        let skip_filter_id: u16 = find("SkipFilter");
        assert!(matches!(fl.events[0].kind, Kind::Action { next, .. } if next == is_abyss_id));
        let Kind::Switch { actor: pa, query: pq, params: p_none, cases: abyss_cases } = &fl.events[is_abyss_id as usize].kind else {
            panic!("IsAbyss must be a Switch");
        };
        assert_eq!((fl.actors[*pa as usize].name.as_str(), fl.actors[*pa as usize].queries[*pq as usize].as_str()), (flows::PLAYER, IS_ABYSS));
        assert!(p_none.is_none());
        assert_eq!(abyss_cases, &vec![Case { val: 0, ev: clear_abyss_id }, Case { val: 1, ev: ask_id }]);
        let Kind::Action { next: abyss_next, actor: da, act: da_act, params: Some(abyss_p) } = &fl.events[clear_abyss_id as usize].kind else {
            panic!("ClearAbyss must be an Action");
        };
        assert_eq!(*abyss_next, 1, "abyss path clears flag and goes straight to old_next");
        assert_eq!((fl.actors[*da as usize].name.as_str(), fl.actors[*da as usize].actions[*da_act as usize].as_str()), (DATA, flows::SET_BOOL));
        assert_eq!(abyss_p.get("GameDataName"), Some(&Val::Str(TARGET_VALID.to_string())));
        assert_eq!(abyss_p.get("Value"), Some(&Val::Bool(FALSE)));
        let Kind::Switch { cases: ask_cases, .. } = &fl.events[ask_id as usize].kind else {
            panic!("Ask must be a Switch");
        };
        assert_eq!(ask_cases, &vec![Case { val: 0, ev: wait_link_id }, Case { val: 1, ev: 1 }]);
        let Kind::Fork { forks, .. } = &fl.events[4].kind else {
            panic!("NonAbyssFork must be a Fork");
        };
        assert_eq!(forks, &vec![skip_filter_id]);
        let Kind::Switch { cases: skip_cases, .. } = &fl.events[skip_filter_id as usize].kind else {
            panic!("SkipFilter must be a Switch");
        };
        assert_eq!(skip_cases, &vec![Case { val: 0, ev: clear_id }, Case { val: 1, ev: 6 }]);
        let Kind::Action { next: clear_next, params: Some(clear_p), .. } = &fl.events[clear_id as usize].kind else {
            panic!("Clear must be an Action");
        };
        assert_eq!(*clear_next, NONE);
        assert_eq!(clear_p.get("GameDataName"), Some(&Val::Str(TARGET_VALID.to_string())));
        assert_eq!(clear_p.get("Value"), Some(&Val::Bool(FALSE)));
    }
}
