use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::ainb::build::Spec;
use crate::ainb::{audit, root, set_root, Ainb, Plug};
use crate::ap::saved;
use crate::byml::Byml;
use crate::chest_slot::LIST;
use crate::difficulty::fairy_cutscene::{has_hash, ram_bool_row};
use crate::difficulty::hook::{both, flag, grow_heap, switch, ACTOR_INFO};
use crate::error::{Error as E, Res};
use crate::now_playing::{PACKS, SCHEDULER};
use crate::qol::gear_cycle::{child, readers, COUNTER, COUNTER_FILE};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::{edit_staged, Out};
use crate::story_skip::stage_late_file;

pub const BUSY: &str = "Ootrr_HookshotBusy";
pub const SHOOT: &str = "AI/Player.action.hookshotshoot.module.ainb";
pub const EVENT_FILE: &str = "Sequence/Event.module.ainb";
pub const MAIN_FILE: &str = "Sequence/Main.module.ainb";
pub const PLAYERS:[&str; 3] = ["Player_Child", "Player_Adult", "Player_Base"];
pub const PLAYER_HEAP: i32 = 0x8000;

const HOOK_STATE: &str = "QueryEquipmentUserTryGetHookshotHookState";
const ACTION_VERB: &str = "QueryBSAGetActionVerb";
const NO_HOOK: i32 = 0;
const SHOOT_VERB: i32 = 5;
const MAIN_SLOT: i32 = 0;
const SET_BOOL: &str = "OneShotSetNonStructGameDataBool";
const GET_BOOL: &str = "SeqQueryGetNonStructGameDataBool";
const SET_FLOAT: &str = "SeqOneShotSetNonStructGameDataFloat";
const OPENABLE: &str = "SeqQueryIsOpenableShortCut";
const DUMMY: &str = "SeqExecuteGenericDummyAction";
const CLOSE: &str = "SeqOneShotCloseScreen";
const COMMON: &str = "Player.action.common.module";
const PLUS: &str = "PlusMenu";
const MINUS: &str = "MinusMenu";
const NO_MENU: &str = "None";
const MAIN_UPDATE: &str = "MainUpdate.module";
const S32: usize = 0;
const BOOL: usize = 1;
const F32: usize = 2;
const STR: usize = 3;
const S32_SWITCH: u16 = 1;
const SPLIT_TIMING: u16 = 500;
const LINK_GROUP: usize = 0;
const S32_LINK_GROUP: usize = 5;

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = [LIST, ACTOR_INFO, COUNTER_FILE, EVENT_FILE, MAIN_FILE].iter().map(|s| s.to_string()).collect();
    out.extend(PACKS.iter().map(|s| s.to_string()));
    out
}

fn int(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn open(raw: &[u8], what: &str) -> Res<Ainb> {
    let a: Ainb = Ainb::parse(raw)?;
    if a.pool.find(BUSY).is_some() {
        return Err(E::Msg(format!("hook wheel: the {what} graph is already patched")));
    }
    Ok(a)
}

fn close(a: &Ainb, what: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("hook wheel: the {what} graph has problems: {}", bad.join(", "))));
    }
    a.write()
}

fn write_busy(a: &mut Ainb, seed: &str, v: bool, every_frame: bool) -> Res<usize> {
    let name: Vec<u8> = a.pool.add(BUSY).to_le_bytes().to_vec();
    a.add_node(
        &Spec::node(SET_BOOL, seed)
            .prop(BOOL, "ExecuteEveryFrame", flag(every_frame))
            .idle(S32, "GameDataIndex", int(-1))
            .constant(BOOL, "Value", flag(v))
            .constant(STR, "GameDataFullName", name),
    )
}

fn read_busy(a: &mut Ainb, seed: &str) -> Res<usize> {
    let name: Vec<u8> = a.pool.add(BUSY).to_le_bytes().to_vec();
    a.add_node(
        &Spec::query(GET_BOOL, seed)
            .idle(S32, "GameDataIndex", int(-1))
            .constant(BOOL, "IsDirect", flag(true))
            .constant(STR, "GameDataFullName", name)
            .out(BOOL, "Value"),
    )
}

fn case(v: i32) -> Vec<u8> {
    [int(0), int(v)].concat()
}

fn s32_switch(a: &mut Ainb, seed: &str, (query, out): (usize, &str), v: i32, hit: usize, other: usize) -> Res<usize> {
    let id: usize = a.add_node(
        &Spec::composite(S32_SWITCH, seed)
            .prop(S32, "CalculateTiming", int(0))
            .prop(S32, "InputValue", int(0))
            .prop(BOOL, "ChildFrameSync", flag(false))
            .prop(BOOL, "IsNoSelectIfSameInstance", flag(false))
            .prop(BOOL, "IsNoSelectWhenChildBusy", flag(false))
            .linked(S32, "Input", query, 0)
            .kid(hit, "")
            .kid(other, ""),
    )?;
    let mut link: Plug = a.params[id].remove_plug(LINK_GROUP, 0)?;
    for (p, c) in a.params[id].plugs.iter_mut().zip([v, 0]) {
        p.extra = case(c);
    }
    link.extra = case(0);
    a.params[id].add_plug(S32_LINK_GROUP, 0, link)?;
    let name: u32 = a.pool.add(out);
    a.params[query].add_plug(LINK_GROUP, 0, Plug { a: id as u32, b: name, extra: Vec::new() })?;
    Ok(id)
}

pub fn patch_game_data(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if has_hash(&y, saved::hash(BUSY)) {
        return Err(E::Format("hook wheel: the game data list already has the hookshot flag"));
    }
    y.root
        .get_mut("Data")
        .and_then(|d| d.get_mut("Bool"))
        .and_then(|b| b.as_arr_mut())
        .ok_or(E::Format("hook wheel: the game data list lacks its Bool table"))?
        .push(ram_bool_row(BUSY));
    y.write()
}

pub fn patch_scheduler(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = open(raw, "player scheduler")?;
    let old: usize = root(&a).ok_or(E::Format("hook wheel: the player scheduler graph has no root"))?;
    let state: usize = a.add_node(&Spec::query(HOOK_STATE, "ootrr-hook-wheel#state").out(S32, "State"))?;
    let verb: usize = a.add_node(&Spec::query(ACTION_VERB, "ootrr-hook-wheel#verb").idle(S32, "ActionSlot", int(MAIN_SLOT)).out(S32, "ActionVerb"))?;
    let out: usize = write_busy(&mut a, "ootrr-hook-wheel#busy", true, true)?;
    let windup: usize = write_busy(&mut a, "ootrr-hook-wheel#windup", true, true)?;
    let idle: usize = write_busy(&mut a, "ootrr-hook-wheel#idle", false, true)?;
    let home: usize = s32_switch(&mut a, "ootrr-hook-wheel#home", (verb, "ActionVerb"), SHOOT_VERB, windup, idle)?;
    let pick: usize = s32_switch(&mut a, "ootrr-hook-wheel#pick", (state, "State"), NO_HOOK, home, out)?;
    let top: usize = a.add_node(&both("ootrr-hook-wheel#root", old, pick))?;
    set_root(&mut a, top)?;
    close(&a, "player scheduler")
}

pub fn patch_shoot(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = open(raw, "hookshot")?;
    let mut spots: Vec<(usize, usize)> = Vec::new();
    for i in (0..a.els.len()).filter(|&i| a.el_type(i) == SPLIT_TIMING) {
        if let Ok(at) = child(&a, i, "Enter")
            && a.el_name(a.params[i].plugs[at].a as usize) == COMMON
        {
            spots.push((i, at));
        }
    }
    let [(split, at)] = spots[..] else {
        return Err(E::Format("hook wheel: the hookshot graph has no single start step"));
    };
    let was: usize = a.params[split].plugs[at].a as usize;
    let busy: usize = write_busy(&mut a, "ootrr-hook-wheel#start", true, false)?;
    let enter: usize = a.add_node(&both("ootrr-hook-wheel#enter", was, busy))?;
    a.params[split].plugs[at].a = enter as u32;
    close(&a, "hookshot")
}

pub fn patch_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    for (f, patch) in [(SCHEDULER, patch_scheduler as fn(&[u8]) -> Res<Vec<u8>>), (SHOOT, patch_shoot)] {
        let b: Vec<u8> = patch(&sarc::get(&es, f).ok_or_else(|| E::Msg(format!("hook wheel: a player pack lacks {f}")))?.data)?;
        sarc::set(&mut es, f, b);
    }
    sarc::write(&es)
}

fn openable(a: &Ainb) -> Res<usize> {
    match a.find_els(OPENABLE).as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Format("hook wheel: a graph does not ask once whether the item wheel may open")),
    }
}

fn is_reset(a: &Ainb, i: usize) -> bool {
    let zero: bool = a.find_in(i, F32, "Value").and_then(|g| a.input(F32, g)).is_some_and(|x| x.src < 0 && x.val == 0f32.to_le_bytes());
    a.el_name(i) == SET_FLOAT && a.in_str(i, "GameDataFullName") == Some(COUNTER) && zero
}

pub fn patch_counter(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = open(raw, "item wheel counter")?;
    let old: usize = root(&a).ok_or(E::Format("hook wheel: the item wheel counter graph has no root"))?;
    let q: usize = openable(&a)?;
    let mut resets: BS<usize> = BS::new();
    for i in readers(&a, q, 0) {
        let k: usize = a.params[i].plugs[child(&a, i, "False")?].a as usize;
        if is_reset(&a, k) {
            resets.insert(k);
        }
    }
    let reset: usize = match (resets.first(), resets.len()) {
        (Some(i), 1) => *i,
        _ => return Err(E::Format("hook wheel: the item wheel counter graph has no single reset")),
    };
    let busy: usize = read_busy(&mut a, "ootrr-hook-wheel#counter_busy")?;
    let top: usize = a.add_node(&switch("ootrr-hook-wheel#counter", busy, reset, old))?;
    set_root(&mut a, top)?;
    close(&a, "item wheel counter")
}

pub fn patch_event(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = open(raw, "event sequence")?;
    let q: usize = openable(&a)?;
    let [ask] = readers(&a, q, 0)[..] else {
        return Err(E::Format("hook wheel: the event sequence graph does not open the item wheel in one place"));
    };
    let at: usize = child(&a, ask, "True")?;
    let go: usize = a.params[ask].plugs[at].a as usize;
    let stay: usize = a.params[ask].plugs[child(&a, ask, "False")?].a as usize;
    if a.el_name(go) != CLOSE || a.el_name(stay) != DUMMY {
        return Err(E::Format("hook wheel: the event sequence graph opens the item wheel another way"));
    }
    let busy: usize = read_busy(&mut a, "ootrr-hook-wheel#event_busy")?;
    let guard: usize = a.add_node(&switch("ootrr-hook-wheel#event", busy, stay, go))?;
    a.params[ask].plugs[at].a = guard as u32;
    close(&a, "event sequence")
}

pub fn patch_main(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = open(raw, "main sequence")?;
    let menus: Vec<usize> = (0..a.els.len()).filter(|&i| [PLUS, MINUS, NO_MENU].iter().all(|n| child(&a, i, n).is_ok())).collect();
    let [menu] = menus[..] else {
        return Err(E::Format("hook wheel: the main sequence graph does not pick the pause menu in one place"));
    };
    let idle: usize = a.params[menu].plugs[child(&a, menu, NO_MENU)?].a as usize;
    if a.el_name(idle) != MAIN_UPDATE {
        return Err(E::Format("hook wheel: the main sequence graph idles another way"));
    }
    let busy: usize = read_busy(&mut a, "ootrr-hook-wheel#main-busy")?;
    for (name, seed) in [(PLUS, "ootrr-hook-wheel#plus-guard"), (MINUS, "ootrr-hook-wheel#minus-guard")] {
        let at: usize = child(&a, menu, name)?;
        let go: usize = a.params[menu].plugs[at].a as usize;
        let guard: usize = a.add_node(&switch(seed, busy, idle, go))?;
        a.params[menu].plugs[at].a = guard as u32;
    }
    close(&a, "main sequence")
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    stage_late_file(rf, late, work, LIST, patch_game_data)?;
    for p in PACKS {
        stage_late_file(rf, late, work, p, patch_pack)?;
    }
    edit_staged(rf, late, work, COUNTER_FILE, false, patch_counter)?;
    edit_staged(rf, late, work, EVENT_FILE, false, patch_event)?;
    edit_staged(rf, late, work, MAIN_FILE, false, patch_main)?;
    let players: BS<String> = PLAYERS.iter().map(|s| s.to_string()).collect();
    stage_late_file(rf, late, work, ACTOR_INFO, |b| grow_heap(b, &players, PLAYER_HEAP, "hook wheel"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ageless::Opts;
    use crate::byml::Node;
    use crate::now_playing;
    use crate::pickup_pack::rows::{find, HEAP};
    use crate::qol::gear_cycle;
    use crate::rsizetable::{load, Rst};
    use crate::staging::grow_out;
    use std::path::PathBuf as PB;

    const KIDS: usize = 2;

    type Patch = fn(&[u8]) -> Res<Vec<u8>>;

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::env_os()?.into();
        Some(Romfs::open(&p).unwrap())
    }

    fn nowhere(tag: &str) -> PB {
        std::env::temp_dir().join(format!("ootrr-hook-wheel-{tag}-{}", std::process::id()))
    }

    fn on(slingshot: bool, bow: bool, hookshot: bool) -> Opts {
        Opts { slingshot, bow, hookshot, ..Opts::default() }
    }

    fn inner(rf: &mut Romfs, pack: &str, f: &str) -> Vec<u8> {
        sarc::get(&sarc::parse(&rf.read_zs(pack).unwrap()).unwrap(), f).unwrap().data.clone()
    }

    fn out<'a>(late: &'a [Out], path: &str) -> &'a Out {
        late.iter().find(|o| o.path == path).unwrap_or_else(|| panic!("{path} is not staged"))
    }

    fn unpacked(rf: &mut Romfs, late: &[Out], pack: &str, f: &str) -> Vec<u8> {
        sarc::get(&sarc::parse(&rf.zs.decompress(&out(late, pack).z).unwrap()).unwrap(), f).unwrap().data.clone()
    }

    fn kid(a: &Ainb, i: usize, name: &str) -> usize {
        a.params[i].plugs[child(a, i, name).unwrap()].a as usize
    }

    fn kids(a: &Ainb, i: usize) -> Vec<usize> {
        a.params[i].group(KIDS).iter().map(|p| p.a as usize).collect()
    }

    fn source(a: &Ainb, i: usize, k: usize) -> usize {
        a.input(k, a.find_in(i, k, "Input").unwrap()).unwrap().src as usize
    }

    fn bool_in(a: &Ainb, i: usize, name: &str) -> bool {
        a.input(BOOL, a.find_in(i, BOOL, name).unwrap()).unwrap().val == flag(true)
    }

    fn each_frame(a: &Ainb, i: usize) -> bool {
        let at: usize = a.params[i].pe[BOOL][0] as usize;
        assert_eq!(a.prop_name(BOOL, at), Some("ExecuteEveryFrame"));
        let size: usize = 12;
        a.props[BOOL][at * size + 8] == 1
    }

    fn check(raw: &[u8], patch: Patch) -> Ainb {
        let b: Vec<u8> = patch(raw).unwrap();
        let a: Ainb = Ainb::parse(&b).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert_eq!(a.write().unwrap(), b);
        let e: String = patch(&b).unwrap_err().to_string();
        assert!(e.contains("already patched"), "{e}");
        a
    }

    fn check_scheduler(raw: &[u8]) {
        let before: Ainb = Ainb::parse(raw).unwrap();
        let a: Ainb = check(raw, patch_scheduler);
        let top: usize = root(&a).unwrap();
        let ks: Vec<usize> = kids(&a, top);
        assert_eq!((a.el_type(top), ks.len(), ks[0]), (3, 2, root(&before).unwrap()));
        let (home, out): (usize, usize) = cases(&a, ks[1], HOOK_STATE, NO_HOOK);
        let (windup, idle): (usize, usize) = cases(&a, home, ACTION_VERB, SHOOT_VERB);
        assert_eq!(a.in_s32(source(&a, home, S32), "ActionSlot"), Some(MAIN_SLOT));
        for (i, v) in [(out, true), (windup, true), (idle, false)] {
            assert_eq!((a.el_name(i), a.in_str(i, "GameDataFullName")), (SET_BOOL, Some(BUSY)));
            assert_eq!((bool_in(&a, i, "Value"), each_frame(&a, i), a.in_s32(i, "GameDataIndex")), (v, true, Some(-1)));
        }
        assert_eq!(a.els.len(), before.els.len() + 8);
    }

    fn cases(a: &Ainb, s: usize, query: &str, v: i32) -> (usize, usize) {
        assert_eq!((a.el_type(s), a.el_name(source(a, s, S32))), (S32_SWITCH, query));
        let [hit, other] = kids_of(a, s) else {
            panic!("the switch on {query} does not have two cases");
        };
        assert_eq!((&hit.extra, &other.extra), (&case(v), &case(0)));
        (hit.a as usize, other.a as usize)
    }

    #[test]
    fn the_shoot_verb_is_the_one_the_game_sets_for_a_hookshot_shot() {
        let Some(mut rf) = real() else {
            return;
        };
        for p in PACKS {
            for f in ["AI/Player.scheduler.hookshotshoot.module.ainb", "AI/Player.scheduler.wait.module.ainb"] {
                let a: Ainb = Ainb::parse(&inner(&mut rf, p, f)).unwrap();
                let i: usize = kid(&a, root(&a).unwrap(), "HookshotShoot");
                assert_eq!((a.el_name(i), a.in_s32(i, "ActionVerb")), ("ExecuteBSASetActionVerb", Some(SHOOT_VERB)), "{p} {f}");
                assert_eq!(a.prop_s32(i, "ActionSlot"), Some(MAIN_SLOT), "{p} {f}");
            }
        }
    }

    #[test]
    fn the_s32_switches_are_wired_like_the_games_own() {
        let Some(mut rf) = real() else {
            return;
        };
        let game: Ainb = Ainb::parse(&inner(&mut rf, PACKS[0], SHOOT)).unwrap();
        let a: Ainb = Ainb::parse(&patch_scheduler(&inner(&mut rf, PACKS[0], SCHEDULER)).unwrap()).unwrap();
        let wiring = |a: &Ainb, query: &str| {
            let q: usize = a.find_els(query)[0];
            let s: usize = (0..a.els.len()).find(|&i| a.el_type(i) == S32_SWITCH && source(a, i, S32) == q).unwrap();
            let link: Vec<Plug> = a.params[s].group(S32_LINK_GROUP).to_vec();
            let back: Vec<Plug> = a.params[q].group(LINK_GROUP).to_vec();
            assert_eq!((link.len(), link[0].a as usize, back.len(), back[0].a as usize), (1, q, 1, s));
            let last: Vec<u8> = kids_of(a, s).last().unwrap().extra.clone();
            let groups: Vec<u8> = a.params[s].pl.iter().map(|g| g[0]).enumerate().filter(|x| x.0 != KIDS).map(|x| x.1).collect();
            let word: Option<u32> = a.out_word(q, S32, 0).map(|w| w >> 31);
            (a.s(link[0].b).to_string(), link[0].extra.clone(), a.s(back[0].b).to_string(), back[0].extra.clone(), last, groups, word)
        };
        for query in [HOOK_STATE, ACTION_VERB] {
            assert_eq!(wiring(&a, query), wiring(&game, query), "{query}");
        }
        let slot = |a: &Ainb| {
            let i: usize = a.find_els(ACTION_VERB)[0];
            let x: crate::ainb::Input = a.input(S32, a.find_in(i, S32, "ActionSlot").unwrap()).unwrap();
            (x.src, x.val.to_vec())
        };
        assert_eq!(slot(&a), slot(&game));
    }

    fn kids_of(a: &Ainb, i: usize) -> &[Plug] {
        a.params[i].group(KIDS)
    }

    #[test]
    fn the_scheduler_writes_the_flag_every_frame_with_the_song_card_on_or_off() {
        let Some(mut rf) = real() else {
            return;
        };
        let raw: Vec<u8> = inner(&mut rf, PACKS[0], SCHEDULER);
        check_scheduler(&raw);
        let cards: Vec<now_playing::Card> = now_playing::cards(&[crate::cosmetic::Heard { event: "BGM_KokiriForest".to_string(), title: "Goron City".to_string() }]);
        assert_eq!(cards.len(), 1);
        check_scheduler(&now_playing::graft(&raw, &cards).unwrap());
        let ours: Vec<u8> = patch_scheduler(&raw).unwrap();
        let both_on: Ainb = Ainb::parse(&now_playing::graft(&ours, &cards).unwrap()).unwrap();
        assert!(audit(&both_on).is_empty());
        assert_eq!(kids(&both_on, root(&both_on).unwrap())[0], root(&Ainb::parse(&ours).unwrap()).unwrap());
        assert_eq!((both_on.find_els(HOOK_STATE).len(), both_on.find_els(ACTION_VERB).len()), (1, 1));
    }

    #[test]
    fn firing_the_hookshot_sets_the_flag_once_and_leaves_the_end_alone() {
        let Some(mut rf) = real() else {
            return;
        };
        let raw: Vec<u8> = inner(&mut rf, PACKS[0], SHOOT);
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let a: Ainb = check(&raw, patch_shoot);
        let split: usize = (0..before.els.len()).find(|&i| before.el_type(i) == SPLIT_TIMING).unwrap();
        let ks: Vec<usize> = kids(&a, kid(&a, split, "Enter"));
        assert_eq!((ks.len(), ks[0]), (2, kid(&before, split, "Enter")));
        assert_eq!((a.el_name(ks[1]), a.in_str(ks[1], "GameDataFullName")), (SET_BOOL, Some(BUSY)));
        assert_eq!((bool_in(&a, ks[1], "Value"), each_frame(&a, ks[1])), (true, false));
        for n in ["Update", "Leave"] {
            assert_eq!(kid(&a, split, n), kid(&before, split, n), "{n}");
        }
        assert_eq!(root(&a), root(&before));
        assert_eq!(a.els.len(), before.els.len() + 2);
    }

    fn check_counter(raw: &[u8]) {
        let before: Ainb = Ainb::parse(raw).unwrap();
        let a: Ainb = check(raw, patch_counter);
        let top: usize = root(&a).unwrap();
        let q: usize = source(&a, top, BOOL);
        assert_eq!((a.el_name(q), a.in_str(q, "GameDataFullName"), bool_in(&a, q, "IsDirect")), (GET_BOOL, Some(BUSY), true));
        assert_eq!(kid(&a, top, "False"), root(&before).unwrap());
        assert_eq!(kid(&a, top, "True"), 24);
        assert!(is_reset(&a, 24));
        assert_eq!(a.find_els(DUMMY).len(), 1);
        assert_eq!(a.els.len(), before.els.len() + 2);
    }

    #[test]
    fn the_counter_stays_at_zero_while_the_hook_is_out_with_gear_cycling_on_or_off() {
        let Some(rf) = real() else {
            return;
        };
        let raw: Vec<u8> = rf.read(COUNTER_FILE).unwrap();
        check_counter(&raw);
        check_counter(&gear_cycle::patch_counter(&raw).unwrap());
        let after: Vec<u8> = gear_cycle::patch_counter(&patch_counter(&raw).unwrap()).unwrap();
        assert!(audit(&Ainb::parse(&after).unwrap()).is_empty());
    }

    #[test]
    fn the_event_sequence_does_nothing_while_the_hook_is_out() {
        let Some(rf) = real() else {
            return;
        };
        let raw: Vec<u8> = rf.read(EVENT_FILE).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let a: Ainb = check(&raw, patch_event);
        let guard: usize = kid(&a, 146, "True");
        assert_eq!((kid(&before, 146, "True"), kid(&a, 146, "False")), (144, 32));
        assert_eq!((kid(&a, guard, "True"), kid(&a, guard, "False")), (32, 144));
        let q: usize = source(&a, guard, BOOL);
        assert_eq!((a.el_name(q), a.in_str(q, "GameDataFullName"), bool_in(&a, q, "IsDirect")), (GET_BOOL, Some(BUSY), true));
        assert_eq!(root(&a), root(&before));
    }

    #[test]
    fn plus_and_minus_do_not_open_the_pause_menu_while_the_hook_is_out() {
        let Some(rf) = real() else {
            return;
        };
        let raw: Vec<u8> = rf.read(MAIN_FILE).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let a: Ainb = check(&raw, patch_main);
        let menu: usize = 15;
        let idle: usize = kid(&before, menu, NO_MENU);
        assert_eq!((kid(&before, menu, PLUS), kid(&before, menu, MINUS), idle, before.el_name(idle)), (2, 3, 4, MAIN_UPDATE));
        let mut asks: BS<usize> = BS::new();
        for n in [PLUS, MINUS] {
            let guard: usize = kid(&a, menu, n);
            assert_eq!((kid(&a, guard, "True"), kid(&a, guard, "False")), (idle, kid(&before, menu, n)), "{n}");
            asks.insert(source(&a, guard, BOOL));
        }
        assert_eq!(asks.len(), 1);
        let q: usize = *asks.first().unwrap();
        assert_eq!((a.el_name(q), a.in_str(q, "GameDataFullName"), bool_in(&a, q, "IsDirect")), (GET_BOOL, Some(BUSY), true));
        let names = |g: &Ainb| -> Vec<String> { kids_of(g, menu).iter().map(|p| g.s(p.b).to_string()).collect() };
        assert_eq!((names(&a), names(&before).len()), (names(&before), 8));
        for n in ["GameOver", "ResetGimmick", "Event", "AssignableItemShortCut", "BancChange", NO_MENU] {
            assert_eq!(kid(&a, menu, n), kid(&before, menu, n), "{n}");
        }
        for i in (0..before.els.len()).filter(|&i| i != menu) {
            assert_eq!((a.el_name(i), kids(&a, i)), (before.el_name(i), kids(&before, i)), "{i}");
        }
        assert_eq!((root(&a), a.els.len()), (root(&before), before.els.len() + 3));
    }

    #[test]
    fn the_flag_is_ram_only_and_its_hash_is_free_in_every_table() {
        let Some(mut rf) = real() else {
            return;
        };
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        let h: u32 = saved::hash(BUSY);
        assert_eq!(h, 0xcf83_cf72);
        let count = |b: &[u8]| -> usize {
            let y: Byml = Byml::parse(b).unwrap();
            let Some(Node::Map(m)) = y.root.get("Data") else {
                panic!("no Data");
            };
            assert!(m.len() > 5);
            m.iter()
                .flat_map(|(_, v)| v.as_arr().unwrap())
                .filter(|r| match r.get("Hash") {
                    Some(Node::U32(x)) => *x == h,
                    Some(Node::I32(x)) => *x as u32 == h,
                    Some(Node::U64(x)) => *x == u64::from(h),
                    _ => false,
                })
                .count()
        };
        assert_eq!(count(&raw), 0);
        let b: Vec<u8> = patch_game_data(&raw).unwrap();
        assert_eq!(count(&b), 1);
        let y: Byml = Byml::parse(&b).unwrap();
        let row: &Node = y.root.get("Data").unwrap().get("Bool").unwrap().as_arr().unwrap().last().unwrap();
        assert_eq!(row.get("DefaultValue"), Some(&Node::Bool(false)));
        assert_eq!((row.get("ResetTypeValue"), row.get("SaveFileIndex")), (Some(&Node::I32(0)), Some(&Node::I32(-1))));
        assert!(patch_game_data(&b).is_err());
    }

    #[test]
    fn the_guard_is_staged_only_when_a_ranged_item_is_ageless() {
        let Some(mut rf) = real() else {
            return;
        };
        for (o, want) in [
            (Opts::default(), false),
            (Opts { hammer: true, ..Opts::default() }, false),
            (on(true, false, false), true),
            (on(false, true, false), true),
            (on(false, false, true), true),
        ] {
            let mut late: Vec<Out> = Vec::new();
            crate::ageless::stage(&mut rf, &mut late, &nowhere("gate"), &o, false).unwrap();
            for f in [COUNTER_FILE, EVENT_FILE, MAIN_FILE, LIST] {
                assert_eq!(late.iter().any(|x| x.path == f), want, "{f} {o:?}");
            }
            assert_eq!(late.is_empty(), !o.any());
        }
    }

    #[test]
    fn every_player_pack_gets_the_same_graphs_heap_and_size_rows() {
        let Some(mut rf) = real() else {
            return;
        };
        let info: Byml = Byml::parse(&rf.read_zs(ACTOR_INFO).unwrap()).unwrap();
        let heap = |y: &Byml, n: &str| -> i64 {
            match find(y, n).unwrap().get(HEAP) {
                Some(Node::I32(v)) => i64::from(*v),
                Some(Node::U32(v)) => i64::from(*v),
                x => panic!("{n}: {x:?}"),
            }
        };
        let was: Rst = load(&mut rf).unwrap();
        for o in [on(true, false, false), on(false, true, false), on(false, false, true)] {
            let mut late: Vec<Out> = Vec::new();
            crate::ageless::stage(&mut rf, &mut late, &nowhere("packs"), &o, false).unwrap();
            crate::staging::once("late", late.iter().map(|x| x.path.as_str())).unwrap();
            for f in [SCHEDULER, SHOOT] {
                let first: Vec<u8> = unpacked(&mut rf, &late, PACKS[0], f);
                let raw: Vec<u8> = inner(&mut rf, PACKS[0], f);
                assert_eq!(first, if f == SHOOT { patch_shoot(&raw).unwrap() } else { patch_scheduler(&raw).unwrap() });
                for p in PACKS {
                    assert_eq!(unpacked(&mut rf, &late, p, f), first, "{p} {f}");
                }
            }
            let now: Byml = Byml::parse(&rf.zs.decompress(&out(&late, ACTOR_INFO).z).unwrap()).unwrap();
            for n in PLAYERS {
                assert!(heap(&now, n) >= heap(&info, n) + i64::from(PLAYER_HEAP), "{n} {o:?}");
            }
            let mut t: Rst = load(&mut rf).unwrap();
            for x in &late {
                grow_out(&mut rf, &mut t, x).unwrap();
            }
            for f in PACKS.into_iter().chain([SCHEDULER, SHOOT, COUNTER_FILE, EVENT_FILE, MAIN_FILE, LIST, ACTOR_INFO]) {
                let (a, b): (u32, u32) = (was.get(f).unwrap_or_else(|| panic!("{f} has no size")), t.get(f).unwrap());
                let grew: usize = late.iter().find(|x| x.path == f).map_or(0, |x| x.new.saturating_sub(x.old));
                assert!(b > a && (b - a) as usize >= grew, "{f}: {a} to {b}, grew {grew}");
            }
        }
    }

    #[test]
    fn a_second_pass_over_the_player_pack_is_refused() {
        let Some(mut rf) = real() else {
            return;
        };
        for p in PACKS {
            let b: Vec<u8> = patch_pack(&rf.read_zs(p).unwrap()).unwrap();
            assert!(patch_pack(&b).unwrap_err().to_string().contains("already patched"), "{p}");
        }
    }

    #[test]
    fn the_guard_stacks_on_staged_gear_cycling() {
        let Some(mut rf) = real() else {
            return;
        };
        let o: crate::qol::Opts = crate::qol::Opts { gear_cycle: true, ..Default::default() };
        let mut late: Vec<Out> = crate::qol::stage(&mut rf, &o, &|_| None).unwrap();
        stage(&mut rf, &mut late, &nowhere("stack")).unwrap();
        crate::staging::once("late", late.iter().map(|x| x.path.as_str())).unwrap();
        let game: Vec<u8> = rf.read(COUNTER_FILE).unwrap();
        assert_eq!(out(&late, COUNTER_FILE).z, patch_counter(&gear_cycle::patch_counter(&game).unwrap()).unwrap());
        assert_eq!(out(&late, COUNTER_FILE).old, game.len());
        for p in ["Pack/Actor/Player_Child.pack.zs", "Pack/Actor/Player_Adult.pack.zs"] {
            let hop: Vec<u8> = gear_cycle::patch_boots_hop(&rf.read_zs(p).unwrap()).unwrap();
            let want: Vec<u8> = sarc::get(&sarc::parse(&hop).unwrap(), gear_cycle::SCHEDULER).unwrap().data.clone();
            assert_eq!(unpacked(&mut rf, &late, p, gear_cycle::SCHEDULER), want, "{p}");
            assert!(Ainb::parse(&unpacked(&mut rf, &late, p, SCHEDULER)).unwrap().pool.find(BUSY).is_some(), "{p}");
        }
    }

    #[test]
    fn every_file_the_guard_reads_is_required() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let all: Vec<String> = crate::required::list(&d);
        assert_eq!(sources().len(), 8);
        assert!(all.iter().any(|f| f == MAIN_FILE));
        for f in sources() {
            assert!(all.contains(&f), "{f}");
        }
    }
}
