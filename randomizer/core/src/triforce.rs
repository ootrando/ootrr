use std::collections::BTreeSet as BS;
use std::sync::OnceLock;

use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Entry, Flow, Kind as Ev, Val};
use crate::byml::{Byml, Node};
use crate::dungeon_credit::{action_slot, add_int, idx, push, talk, HOLDER, TALK, TALKER};
use crate::dungeon_text::{FILE, FILE_ID};
use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::progressive::{add_rows, Size, ANALYZED_TABLE, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::settings::seed::SeedFile;
use crate::settings::Settings;
use crate::slice::banc_edit::Edited;
use crate::slice::data::Data;
use crate::staging::Out;
use crate::world::{LocId, Placement, World};

pub const SETTING: &str = "triforce_hunt";
pub const COUNT: &str = "triforce_count_per_world";
pub const GOAL: &str = "triforce_goal_per_world";
pub const ITEM: &str = "Triforce Piece";
pub const LOGIC_ITEM: &str = "Triforce_Piece";
pub const MAX: u16 = 100;
pub const MAX_SETTING: i64 = MAX as i64;
pub const GANON_SETTING: &str = "triforce_hunt_ganon";
pub const GANON_NUM: u16 = 180;
pub const BRIDGE_VALUE: &str = "triforce";
pub const BRIDGE_COUNT: &str = "bridge_triforce";
pub const BRIDGE_NUM: u16 = 181;
pub const LACS_VALUE: &str = "lacs_triforce";
pub const LACS_COUNT: &str = "lacs_triforce";
pub const LACS_NUM: u16 = 182;
pub const BRIDGE_FLAG: &str = "OOTRR_TriforceBridge";
pub const LACS_FLAG: &str = "OOTRR_TriforceLacs";
pub const BRIDGE_FLAGS: [&str; 1] = [BRIDGE_FLAG];
pub const LACS_FLAGS: [&str; 1] = [LACS_FLAG];
pub const CARRIER: &str = crate::triforce_look::ACTOR;
pub const COUNTER: &str = "OOTRR_TriforcePieceNum";
pub const ENTRY: &str = "Success_Triforce";
pub const ROOT_ENTRY: &str = "Success_";
pub const DONE: &str = "OOTRR_TriforceDone";
pub const ENDING_FLOW: &str = "Event/EventFlow/Defeat_Ganon.bfevfl.zs";
pub const ENDING_EVENT: &str = "Event176";
pub const ROLL_EVENT: &str = "Event667";
const ADD: &str = "EventTriggerAddOrSubGameDataInt";
const QUERY: &str = "EventQueryIsGameDataInt";
const SAVE: &str = "EventTriggerRequestAutoSave";
const ROLL: &str = "EventTriggerRequestLoadStaffRollTable";
const BANC: &str = "EventReserveBancChange";
const GAME: &str = "GameSystemActor";
const UI: &str = "UISystemActor";
const WAITER: &str = "EventSystemActor";
const WAIT: &str = "EventWait";
const SET: &str = "EventTriggerSetGameDataBool";
const GET_EVENT: &str = "GetEventName";

pub const JUNK: [&str; 20] = [
    "Rupee (1)",
    "Rupees (5)",
    "Rupees (20)",
    "Rupees (50)",
    "Rupees (200)",
    "Bomb (1)",
    "Bombs (5)",
    "Bombs (10)",
    "Bombs (20)",
    "Deku Nuts (5)",
    "Deku Nuts (10)",
    "Deku Stick (1)",
    "Deku Sticks (3)",
    "Arrows (5)",
    "Arrows (10)",
    "Arrows (30)",
    "Deku Seeds (30)",
    "Recovery Heart",
    "Magic Jar (Large)",
    "Business Scrub Seed",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunt {
    pub count: u16,
    pub goal: u16,
    pub ganon: bool,
    pub key: bool,
    pub bridge: Option<u16>,
    pub lacs: Option<u16>,
}

impl Hunt {
    pub fn new(count: u16, goal: u16) -> Hunt {
        Hunt { count, goal, ganon: false, key: false, bridge: None, lacs: None }
    }

    pub fn logic(&self) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<(&'static str, &'static str)> = vec![(SETTING, "true"), (GOAL, num(self.goal))];
        if self.ganon {
            out.push((GANON_SETTING, "true"));
        }
        if self.key {
            out.push((KEY_SETTING, KEY_VALUE));
        }
        out
    }

    pub fn flags(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if self.bridge.is_some() {
            out.push(BRIDGE_FLAG.to_string());
        }
        if self.lacs.is_some() {
            out.push(LACS_FLAG.to_string());
        }
        out
    }

    pub fn sets_at(&self, k: u16) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if self.bridge == Some(k) {
            out.push(BRIDGE_FLAG.to_string());
        }
        if self.lacs == Some(k) {
            out.push(LACS_FLAG.to_string());
        }
        if self.key && k == self.goal {
            out.push(crate::dungeon_credit::flag(crate::slice::dungeon_items::GANON, "IsGetBossKey"));
        }
        out
    }

    pub fn done_label(&self) -> &'static str {
        match (self.ganon, self.key) {
            (false, _) => DONE,
            (true, true) => DONE_KEY,
            (true, false) => DONE_GANON,
        }
    }

    pub fn note(&self) -> String {
        let end: &str = match (self.ganon, self.key) {
            (false, _) => "The piece that reaches the goal saves the game and rolls the credits.",
            (true, true) => "The piece that reaches the goal gives Ganon's Boss Key, and you win by defeating Ganon.",
            (true, false) => "Reaching the goal does not end the game: Zelda gives Ganon's Boss Key in the Light Arrows Cutscene, and you win by defeating Ganon.",
        };
        let mut s: String = format!(
            "Triforce Hunt: {} Triforce Pieces are shuffled into chests and {} of them are needed. Each piece adds one to a saved counter and says how many you have. {end}",
            self.count, self.goal
        );
        if let Some(n) = self.bridge {
            s.push_str(&format!(" The Rainbow Bridge appears at {n} pieces."));
        }
        if let Some(n) = self.lacs {
            s.push_str(&format!(" The Light Arrows Cutscene plays at {n} pieces."));
        }
        s
    }
}

pub const KEY_SETTING: &str = "shuffle_ganon_bosskey";
pub const KEY_VALUE: &str = "triforce";
pub const GIFT_LOC: &str = "Gift from Sages";
pub const GANON_KEY: &str = "Boss Key (Ganons Castle)";
pub const DONE_KEY: &str = "OOTRR_TriforceDoneKey";
pub const DONE_GANON: &str = "OOTRR_TriforceDoneGanon";
pub const DONE_KEY_TEXT: &str = "The Triforce is complete!\nYou got Ganon's Boss Key. Now defeat Ganon.";
pub const DONE_GANON_TEXT: &str = "The Triforce is complete!\nNow defeat Ganon.";

pub fn settle(h: &mut Hunt, ganon_key: &mut crate::slice::support::Keep, bridge: Option<crate::medal_gate::Goal>, lacs: Option<crate::medal_gate::Goal>, bad: &mut Vec<String>) {
    use crate::slice::support::Keep;
    for (g, what, slot) in [(bridge, BRIDGE_COUNT, &mut h.bridge), (lacs, LACS_COUNT, &mut h.lacs)] {
        if let Some(g) = g.filter(|g| g.is_triforce()) {
            let n: u16 = u16::from(g.n());
            if n > h.count {
                bad.push(format!("{what} is {n}, more than the {} Triforce Pieces in the pool", h.count));
            }
            *slot = Some(n);
        }
    }
    if !h.ganon {
        return;
    }
    let lacs_pieces: bool = lacs.is_some_and(|g| g.is_triforce());
    match *ganon_key {
        Keep::Dungeon => {
            *ganon_key = Keep::Triforce;
            h.key = true;
        }
        Keep::Lacs if lacs_pieces => {}
        _ => bad.push(format!(
            "{GANON_SETTING} is on, so the Triforce must gate Ganon: set Ganon's Boss Key to its default (the last needed piece gives it) or to LACS - Triforce Pieces"
        )),
    }
}

pub fn needs_hunt(bridge: Option<crate::medal_gate::Goal>, lacs: Option<crate::medal_gate::Goal>, bad: &mut Vec<String>) {
    if bridge.is_some_and(|g| g.is_triforce()) {
        bad.push(format!("bridge is {BRIDGE_VALUE}, which needs {SETTING} on so that Triforce Pieces exist"));
    }
    if lacs.is_some_and(|g| g.is_triforce()) {
        bad.push(format!("shuffle_ganon_bosskey is {LACS_VALUE}, which needs {SETTING} on so that Triforce Pieces exist"));
    }
}

pub fn num(n: u16) -> &'static str {
    static NUMS: OnceLock<Vec<String>> = OnceLock::new();
    let all: &'static Vec<String> = NUMS.get_or_init(|| (0..=MAX).map(|i| i.to_string()).collect());
    all.get(usize::from(n)).map(|s| s.as_str()).unwrap_or("0")
}

pub fn read(s: &Settings, bad: &mut Vec<String>) -> Option<Hunt> {
    let on: bool = s.flag(SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    if !on {
        return None;
    }
    let get = |id: &str, bad: &mut Vec<String>| -> i64 {
        s.int(id).unwrap_or_else(|e| {
            bad.push(e.to_string());
            0
        })
    };
    let count: i64 = get(COUNT, bad);
    let goal: i64 = get(GOAL, bad);
    if count < 1 || count > i64::from(MAX) {
        bad.push(format!("{COUNT} is {count}, this build places 1 to {MAX} Triforce Pieces"));
        return None;
    }
    if goal < 1 || goal > count {
        bad.push(format!("{GOAL} is {goal}, it must be at least 1 and at most {COUNT} ({count})"));
        return None;
    }
    let mut h: Hunt = Hunt::new(count as u16, goal as u16);
    h.ganon = s.flag(GANON_SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    Some(h)
}

pub fn goal_rule(over: &[(&str, &str)]) -> Option<String> {
    if !over.iter().any(|(k, v)| *k == SETTING && *v == "true") {
        return None;
    }
    let g: &str = over.iter().find(|(k, _)| *k == GOAL).map(|(_, v)| *v)?;
    if over.iter().any(|(k, v)| *k == GANON_SETTING && *v == "true") {
        return Some(format!("Triforce and ({LOGIC_ITEM}, {g})"));
    }
    Some(format!("({LOGIC_ITEM}, {g})"))
}

pub fn spot_ok(d: &Data, name: &str) -> bool {
    name != crate::slice::treasure::LOC && d.cat.by_name(name).is_some_and(|c| c.kind == "chest") && crate::slice::dungeon_items::chest_ok(d, name)
}

pub fn fill_pool(d: &Data, w: &World, h: Hunt, free: &[LocId], base: &mut Placement, seed: &str) -> Res<String> {
    let piece: ItemId = w.item(ITEM).ok_or_else(|| E::Msg(format!("{ITEM} is not in the logic item list")))?;
    let junk: Vec<ItemId> = JUNK.iter().filter_map(|n| w.item(n)).collect();
    let spots: usize = free.iter().filter(|l| spot_ok(d, &w.locs[**l].name)).count();
    if spots < usize::from(h.count) {
        return Err(E::Msg(format!(
            "Triforce Hunt needs {} chests for its pieces but these settings shuffle only {spots} chests that can hold one; shuffle more chests or lower {COUNT}",
            h.count
        )));
    }
    let mut cand: Vec<LocId> = free.iter().copied().filter(|l| base.get(*l).is_some_and(|i| junk.contains(&i))).collect();
    if cand.len() < usize::from(h.count) {
        return Err(E::Msg(format!(
            "Triforce Hunt needs {} junk items to swap for its pieces but the shuffled locations hold only {}; shuffle more locations or lower {COUNT}",
            h.count,
            cand.len()
        )));
    }
    cand.sort_unstable();
    let mut r: Rng = Rng::from_text(&format!("{seed} triforce pieces"));
    r.shuffle(&mut cand);
    for l in cand.iter().take(usize::from(h.count)) {
        base.put(*l, piece);
    }
    if h.key {
        let gift: LocId = w.loc(GIFT_LOC).ok_or_else(|| E::Msg(format!("{GIFT_LOC} is not in the logic world")))?;
        let key: ItemId = w.item(GANON_KEY).ok_or_else(|| E::Msg(format!("{GANON_KEY} is not in the logic item list")))?;
        base.put(gift, key);
    }
    Ok(h.note())
}

pub fn event_name(size: Size) -> String {
    match size {
        Size::Small => "OOTRR_Triforce_Small".to_string(),
        Size::Big => "OOTRR_Triforce_Big".to_string(),
    }
}

pub fn label(k: u16) -> String {
    format!("OOTRR_Triforce_{k}")
}

pub fn message_id(label: &str) -> String {
    format!("{FILE_ID}:{label}")
}

pub fn text(k: u16, goal: u16) -> String {
    if k > goal {
        format!("Triforce Pieces: {k} of {goal}.\nThe Triforce is already complete.")
    } else {
        format!("Triforce Pieces: {k} of {goal}.")
    }
}

pub const DONE_TEXT: &str = "The Triforce is complete!\nThe game is saved and the credits roll.";

pub fn of_seed(seed: &SeedFile) -> Res<Option<Hunt>> {
    Ok(crate::slice::support::plan(&seed.settings()?.settings)?.triforce)
}

pub fn chests(d: &Data, seed: &SeedFile) -> Res<BS<u64>> {
    let mut out: BS<u64> = BS::new();
    for (loc, item) in &seed.placements {
        if item != ITEM {
            continue;
        }
        let c = d.cat.by_name(loc).filter(|c| c.kind == "chest").ok_or_else(|| E::Msg(format!("{ITEM} at {loc}, which is not a chest this build can credit")))?;
        out.extend(c.refs.iter().map(|r| r.hash));
    }
    Ok(out)
}

fn text_of<'a>(n: &'a Node, k: &str) -> &'a str {
    n.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn mark(y: &mut Byml, want: &BS<u64>, hit: &mut BS<u64>) -> Res<usize> {
    if want.is_empty() {
        return Ok(0);
    }
    let Some(list) = y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()) else {
        return Ok(0);
    };
    let mut n: usize = 0;
    for a in list.iter_mut() {
        let Some(h) = crate::placement::hash_of(a).filter(|h| want.contains(h)) else {
            continue;
        };
        let size: Size = Size::of_gyaml(text_of(a, "Gyaml"));
        let dy: &mut Node = a.get_mut("Dynamic").ok_or_else(|| E::Msg(format!("chest {h} holding a {ITEM} has no Dynamic block")))?;
        let drop: String = text_of(dy, crate::dungeon_credit::DROP).to_string();
        if drop != CARRIER {
            return Err(E::Msg(format!("chest {h} holding a {ITEM} drops {drop} where {CARRIER} was expected")));
        }
        hit.insert(h);
        let ev: String = event_name(size);
        if text_of(dy, GET_EVENT) != ev {
            dy.set(GET_EVENT, Node::Str(ev));
            n += 1;
        }
    }
    Ok(n)
}

pub fn all_marked(want: &BS<u64>, hit: &BS<u64>) -> Res<()> {
    match want.iter().find(|h| !hit.contains(h)) {
        Some(h) => Err(E::Msg(format!("chest {h} that holds a {ITEM} was not found in the scenes, the game files differ"))),
        None => Ok(()),
    }
}

pub fn apply(file: &str, raw: &[u8], prev: Option<Edited>, want: &BS<u64>, hit: &mut BS<u64>) -> Res<Option<Edited>> {
    if want.is_empty() {
        return Ok(prev);
    }
    let mut y: Byml = match &prev {
        Some(e) => Byml::parse(&e.bytes)?,
        None => Byml::parse(raw)?,
    };
    if mark(&mut y, want, hit)? == 0 {
        return Ok(prev);
    }
    let bytes: Vec<u8> = y.write()?;
    Ok(Some(match prev {
        Some(mut e) => {
            e.bytes = bytes;
            e
        }
        None => Edited { file: file.to_string(), old_len: raw.len(), bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() },
    }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ending {
    pub banc: Option<Cont>,
}

pub fn ending(rf: &mut Romfs) -> Res<Ending> {
    let b: Bf = Bf::parse(&rf.read_zs(ENDING_FLOW)?)?;
    let f: &Flow = b.flows.first().ok_or(E::Format("triforce: the ending flow has no flow"))?;
    let find = |name: &str, act: &str| -> Res<Option<Cont>> {
        let e = f.events.iter().find(|e| e.name == name).ok_or_else(|| E::Msg(format!("triforce: {ENDING_FLOW} has no {name}")))?;
        let Ev::Action { actor, act: a, params, .. } = &e.kind else {
            return Err(E::Msg(format!("triforce: {name} in {ENDING_FLOW} is not an action")));
        };
        let got: &str = f.actors.get(*actor as usize).and_then(|x| x.actions.get(*a as usize)).map(|s| s.as_str()).unwrap_or("");
        if got != act {
            return Err(E::Msg(format!("triforce: {name} in {ENDING_FLOW} is {got}, not {act}")));
        }
        Ok(params.clone())
    };
    find(ROLL_EVENT, ROLL)?;
    Ok(Ending { banc: find(ENDING_EVENT, BANC)? })
}

fn int_query(k: u16) -> Cont {
    Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("GameDataName".to_string(), Val::Str(COUNTER.to_string())), ("Value".to_string(), Val::Int(i32::from(k)))] }
}

fn wait() -> Cont {
    Cont { items: vec![("Frames".to_string(), Val::Int(2)), ("IsWaitEnd".to_string(), Val::Bool(1))] }
}

fn give(next: u16) -> Ev {
    let c: Cont = Cont { items: vec![("ContentName".to_string(), Val::Str(CARRIER.to_string())), ("IsMiniGame".to_string(), Val::Bool(0))] };
    Ev::Sub { next, params: Some(c), flow: String::new(), entry: ROOT_ENTRY.to_string() }
}

pub fn credit(f: &mut Flow, h: Hunt, end: &Ending) -> Res<()> {
    if f.entries.iter().any(|e| e.name == ENTRY) {
        return Ok(());
    }
    let pad: u16 = f.entries.iter().find(|e| e.name == ROOT_ENTRY).map(|e| e.pad).ok_or(E::Format("triforce: the chest flow has no Success_ entry"))?;
    let (g, add): (u16, u16) = action_slot(f, HOLDER, ADD)?;
    let (q_actor, q): (u16, u16) = crate::start_state::query_slot(f, HOLDER, QUERY)?;
    let (w, wt): (u16, u16) = action_slot(f, WAITER, WAIT)?;
    let (t, say): (u16, u16) = action_slot(f, TALKER, TALK)?;
    let (gs, save): (u16, u16) = action_slot(f, GAME, SAVE)?;
    let (_, banc): (u16, u16) = action_slot(f, GAME, BANC)?;
    let (ui, roll): (u16, u16) = action_slot(f, UI, ROLL)?;
    let (_, set): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let base: usize = f.events.len();
    let n: usize = usize::from(h.count);
    let mut starts: Vec<usize> = Vec::with_capacity(n + 1);
    let mut at: usize = base + 3;
    for k in 1..=n {
        starts.push(at);
        at += 2 + h.sets_at(k as u16).len();
    }
    let after: usize = at;
    push(f, Ev::Action { next: idx(base + 1)?, actor: g, act: add, params: Some(add_int(COUNTER.to_string())) })?;
    push(f, give(idx(base + 2)?))?;
    push(f, Ev::Action { next: idx(starts[0])?, actor: w, act: wt, params: Some(wait()) })?;
    for k in 1..=n {
        let start: usize = starts[k - 1];
        let above: u16 = if k < n { idx(starts[k])? } else { NONE };
        let cases: Vec<Case> = vec![Case { val: 0, ev: NONE }, Case { val: 1, ev: idx(start + 1)? }, Case { val: 2, ev: above }];
        push(f, Ev::Switch { actor: q_actor, query: q, cases, params: Some(int_query(k as u16)) })?;
        let sets: Vec<String> = h.sets_at(k as u16);
        for (j, flag) in sets.iter().enumerate() {
            push(f, Ev::Action { next: idx(start + 2 + j)?, actor: g, act: set, params: Some(crate::dungeon_credit::set_bool(flag.clone())) })?;
        }
        let next: u16 = if k == usize::from(h.goal) { idx(after)? } else { NONE };
        push(f, Ev::Action { next, actor: t, act: say, params: Some(talk(message_id(&label(k as u16)))) })?;
    }
    if h.ganon {
        push(f, Ev::Action { next: idx(after + 1)?, actor: t, act: say, params: Some(talk(message_id(h.done_label()))) })?;
        push(f, Ev::Action { next: NONE, actor: gs, act: save, params: None })?;
    } else {
        push(f, Ev::Action { next: idx(after + 1)?, actor: t, act: say, params: Some(talk(message_id(DONE))) })?;
        push(f, Ev::Action { next: idx(after + 2)?, actor: gs, act: save, params: None })?;
        push(f, Ev::Action { next: idx(after + 3)?, actor: ui, act: roll, params: None })?;
        push(f, Ev::Action { next: NONE, actor: gs, act: banc, params: end.banc.clone() })?;
    }
    f.entries.push(Entry { name: ENTRY.to_string(), subs: vec![idx(base + 1)?], vars: Vec::new(), main: idx(base)?, pad });
    if let Some(m) = crate::dungeon_credit::sound(f).first() {
        return Err(E::Msg(format!("triforce: the chest flow is broken after the new entry, {m}")));
    }
    Ok(())
}

pub fn flow_file(raw: &[u8], h: Hunt, end: &Ending) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(E::Format("triforce: the chest flow file has no flow"))?;
    credit(f, h, end)?;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(E::Format("triforce: the written chest flow does not parse back to the edited model"));
    }
    Ok(out)
}

pub fn text_file(raw: &[u8], h: Hunt) -> Res<Vec<u8>> {
    let mut es: Vec<crate::sarc::Entry> = crate::sarc::parse(raw)?;
    let e: &crate::sarc::Entry = crate::sarc::get(&es, FILE).ok_or_else(|| E::Msg(format!("the language archive has no {FILE}")))?;
    let mut m: crate::msbt::Msbt = crate::msbt::parse(&e.data)?;
    for k in 1..=h.count {
        m.put_markup(&label(k), &text(k, h.goal))?;
    }
    m.put_markup(DONE, DONE_TEXT)?;
    m.put_markup(DONE_KEY, DONE_KEY_TEXT)?;
    m.put_markup(DONE_GANON, DONE_GANON_TEXT)?;
    crate::sarc::set(&mut es, FILE, m.write()?);
    crate::sarc::write(&es)
}

pub fn table_file(raw: &[u8], analyzed: bool) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for size in [Size::Small, Size::Big] {
        let rows: Vec<(String, Option<String>)> = vec![(event_name(size), if analyzed { None } else { Some(ENTRY.to_string()) })];
        add_rows(&mut y, size.template(), &rows)?;
    }
    y.write()
}

pub fn list_file(raw: &[u8], h: Hunt) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    crate::ap::saved::add_ints(&mut y, &[COUNTER.to_string()])?;
    crate::ap::saved::add_bools(&mut y, &h.flags())?;
    y.write()
}

pub fn late(rf: &mut Romfs, work: &std::path::Path, more: &mut Vec<Out>, path: &str, f: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<()> {
    if let Some(i) = more.iter().position(|o| o.path == path) {
        let id: Option<u32> = crate::flow_locations::dict_id(&more[i].z);
        let raw: Vec<u8> = rf.zs.decompress(&more[i].z)?;
        let out: Vec<u8> = f(&raw)?;
        more[i].new = out.len();
        more[i].z = crate::zs::compress_raw(&out, id)?;
        return Ok(());
    }
    let have = |p: &str| -> Option<Vec<u8>> { std::fs::read(p.split('/').fold(work.to_path_buf(), |a, s| a.join(s))).ok() };
    more.push(crate::qol::edit_zs(rf, &have, path, f)?);
    Ok(())
}

pub fn stage(rf: &mut Romfs, h: Hunt, work: &std::path::Path, more: &mut Vec<Out>) -> Res<()> {
    let end: Ending = ending(rf)?;
    for path in [SMALL_FLOW, BIG_FLOW] {
        late(rf, work, more, path, |raw: &[u8]| flow_file(raw, h, &end))?;
    }
    late(rf, work, more, SETTING_TABLE, |raw: &[u8]| table_file(raw, false))?;
    late(rf, work, more, ANALYZED_TABLE, |raw: &[u8]| table_file(raw, true))?;
    late(rf, work, more, crate::chest_slot::LIST, |raw: &[u8]| list_file(raw, h))?;
    for l in crate::hints::languages(rf)? {
        late(rf, work, more, &l, |raw: &[u8]| text_file(raw, h))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_triforce_choices_come_last_so_old_settings_strings_keep_their_meaning() {
        let s: crate::settings::Schema = crate::settings::list::build();
        for (id, v) in [("bridge", BRIDGE_VALUE), ("shuffle_ganon_bosskey", LACS_VALUE)] {
            let last: Option<&str> = s.settings.iter().find(|x| x.id == id).and_then(|x| x.choices.last()).map(|c| c.id.as_str());
            assert_eq!(last, Some(v), "{id}");
        }
    }

    fn real() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn name_of(f: &Flow, i: u16) -> String {
        match &f.events[i as usize].kind {
            Ev::Action { actor, act, .. } => f.actors[*actor as usize].actions[*act as usize].clone(),
            Ev::Switch { actor, query, .. } => f.actors[*actor as usize].queries[*query as usize].clone(),
            Ev::Sub { entry, .. } => format!("sub {entry}"),
            _ => String::new(),
        }
    }

    fn next_of(f: &Flow, i: u16) -> u16 {
        match &f.events[i as usize].kind {
            Ev::Action { next, .. } | Ev::Sub { next, .. } => *next,
            _ => NONE,
        }
    }

    #[test]
    fn the_chest_entry_counts_before_the_chest_saves_then_tells_the_count_and_ends_at_the_goal() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let end: Ending = ending(&mut rf).unwrap();
        assert!(end.banc.as_ref().is_some_and(|c| c.items.iter().any(|(k, v)| k == "NextBanc" && *v == Val::Str("Demo_ShootingLocation_Tapestry_ED".to_string()))));
        let h: Hunt = Hunt::new(5, 3);
        for path in [SMALL_FLOW, BIG_FLOW] {
            let out: Vec<u8> = flow_file(&rf.read_zs(path).unwrap(), h, &end).unwrap();
            let b: Bf = Bf::parse(&out).unwrap();
            let f: &Flow = &b.flows[0];
            let e: &Entry = f.entries.iter().find(|e| e.name == ENTRY).unwrap();
            let mut at: u16 = e.main;
            assert_eq!(name_of(f, at), ADD);
            at = next_of(f, at);
            assert_eq!(name_of(f, at), "sub Success_");
            at = next_of(f, at);
            assert_eq!(name_of(f, at), WAIT);
            let first_query: u16 = next_of(f, at);
            for k in 1..=h.count {
                let mut q: u16 = first_query;
                loop {
                    let Ev::Switch { cases, params, .. } = &f.events[q as usize].kind else { panic!("{path}: count {k} left the chain") };
                    let v: i32 = params.as_ref().and_then(|p| p.items.iter().find(|(n, _)| n == "Value")).map(|(_, v)| if let Val::Int(x) = v { *x } else { 0 }).unwrap();
                    let case: u32 = if i32::from(k) < v { 0 } else if i32::from(k) == v { 1 } else { 2 };
                    let to: u16 = cases.iter().find(|c| c.val == case).unwrap().ev;
                    if case == 1 {
                        q = to;
                        break;
                    }
                    q = to;
                }
                let msg: String = format!("{:?}", f.events[q as usize].kind);
                assert!(msg.contains(&label(k)), "{path}: count {k} says {msg}");
                let after: u16 = next_of(f, q);
                if k == h.goal {
                    assert_eq!(name_of(f, after), TALK);
                    let save: u16 = next_of(f, after);
                    assert_eq!(name_of(f, save), SAVE);
                    assert_eq!(name_of(f, next_of(f, save)), ROLL);
                    assert_eq!(name_of(f, next_of(f, next_of(f, save))), BANC);
                } else {
                    assert_eq!(after, NONE, "{path}: count {k} must not end the game");
                }
            }
            assert_eq!(flow_file(&out, h, &end).unwrap(), out);
        }
    }

    #[test]
    fn the_text_the_tables_and_the_counter_land_in_the_real_files() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let h: Hunt = Hunt::new(4, 2);
        let lang: String = crate::hints::languages(&rf).unwrap().into_iter().find(|l| l.contains("USen")).unwrap();
        let t: Vec<u8> = text_file(&rf.read_zs(&lang).unwrap(), h).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&t).unwrap();
        let m: crate::msbt::Msbt = crate::msbt::parse(&crate::sarc::get(&es, FILE).unwrap().data).unwrap();
        for k in 1..=4 {
            assert!(m.find(&label(k)).is_some(), "{k}");
        }
        assert!(m.find(DONE).is_some());
        for (path, analyzed) in [(SETTING_TABLE, false), (ANALYZED_TABLE, true)] {
            let y: Byml = Byml::parse(&table_file(&rf.read_zs(path).unwrap(), analyzed).unwrap()).unwrap();
            let rows: &[Node] = y.root.as_arr().unwrap();
            for size in [Size::Small, Size::Big] {
                let r: &Node = rows.iter().find(|r| text_of(r, "__RowId") == event_name(size)).unwrap();
                if !analyzed {
                    assert_eq!(text_of(r, "EntryPointName"), ENTRY);
                }
            }
        }
        let list: Byml = Byml::parse(&list_file(&rf.read_zs(crate::chest_slot::LIST).unwrap(), h).unwrap()).unwrap();
        let h32: u32 = crate::ap::saved::hash(COUNTER);
        let ints: &[Node] = list.root.get("Data").and_then(|d| d.get("Int")).and_then(|v| v.as_arr()).unwrap();
        assert_eq!(ints.iter().filter(|r| r.get("Hash") == Some(&Node::U32(h32))).count(), 1);
    }

    fn chest(hash: u64, gyaml: &str, drop: &str) -> Node {
        Node::Map(vec![
            ("Gyaml".to_string(), Node::Str(gyaml.to_string())),
            ("Hash".to_string(), Node::U64(hash)),
            ("Dynamic".to_string(), Node::Map(vec![(crate::dungeon_credit::DROP.to_string(), Node::Str(drop.to_string()))])),
        ])
    }

    #[test]
    fn only_the_piece_chests_get_the_piece_event_and_a_wrong_drop_is_refused() {
        let mut y: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![chest(1, "Obj_TBox_A_01", CARRIER), chest(2, "Obj_TBox_A_02", CARRIER), chest(3, "Obj_TBox_A_01", CARRIER)]))]), version: 7, big: false };
        let want: BS<u64> = BS::from([1, 2]);
        let mut hit: BS<u64> = BS::new();
        assert_eq!(mark(&mut y, &want, &mut hit).unwrap(), 2);
        assert_eq!(hit, want);
        let a: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(text_of(a[0].get("Dynamic").unwrap(), GET_EVENT), "OOTRR_Triforce_Small");
        assert_eq!(text_of(a[1].get("Dynamic").unwrap(), GET_EVENT), "OOTRR_Triforce_Big");
        assert_eq!(text_of(a[2].get("Dynamic").unwrap(), GET_EVENT), "");
        assert!(all_marked(&want, &hit).is_ok());
        assert!(all_marked(&BS::from([1, 9]), &hit).is_err());
        let mut bad: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![chest(1, "Obj_TBox_A_01", "TBox_Rupee_Red")]))]), version: 7, big: false };
        assert!(mark(&mut bad, &want, &mut BS::new()).is_err());
    }

    #[test]
    fn beating_ganon_takes_the_key_from_the_goal_piece_or_from_lacs_pieces_and_refuses_other_keys() {
        use crate::medal_gate::Goal;
        use crate::slice::support::Keep;
        let mut h: Hunt = Hunt::new(30, 20);
        h.ganon = true;
        let mut bad: Vec<String> = Vec::new();
        let mut key: Keep = Keep::Dungeon;
        settle(&mut h, &mut key, Some(Goal::TriforceBridge(10)), None, &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(key, Keep::Triforce);
        assert!(h.key && h.bridge == Some(10));
        assert_eq!(h.sets_at(10), vec![BRIDGE_FLAG.to_string()]);
        assert_eq!(h.sets_at(20), vec!["DungeonInfo.InsideGanonCastle.IsGetBossKey".to_string()]);
        assert!(h.logic().contains(&(KEY_SETTING, KEY_VALUE)) && h.logic().contains(&(GANON_SETTING, "true")));
        let mut h: Hunt = Hunt::new(30, 20);
        h.ganon = true;
        let mut key: Keep = Keep::Lacs;
        settle(&mut h, &mut key, None, Some(Goal::TriforceLacs(15)), &mut bad);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(key, Keep::Lacs);
        assert!(!h.key && h.lacs == Some(15));
        assert_eq!(h.sets_at(15), vec![LACS_FLAG.to_string()]);
        assert!(h.sets_at(20).is_empty());
        let mut h: Hunt = Hunt::new(30, 20);
        h.ganon = true;
        settle(&mut h, &mut Keep::Anywhere, None, None, &mut bad);
        assert_eq!(bad.len(), 1);
        let mut bad: Vec<String> = Vec::new();
        settle(&mut Hunt::new(10, 5), &mut Keep::Dungeon, Some(Goal::TriforceBridge(20)), None, &mut bad);
        assert_eq!(bad.len(), 1, "a bridge count above the pool is refused");
        let mut bad: Vec<String> = Vec::new();
        needs_hunt(Some(Goal::TriforceBridge(5)), Some(Goal::TriforceLacs(5)), &mut bad);
        assert_eq!(bad.len(), 2);
    }

    #[test]
    fn the_goal_rule_adds_ganon_when_asked() {
        let mut h: Hunt = Hunt::new(30, 20);
        h.ganon = true;
        assert_eq!(goal_rule(&h.logic()), Some("Triforce and (Triforce_Piece, 20)".to_string()));
    }

    #[test]
    fn the_chain_sets_each_flag_at_its_count_and_beating_ganon_skips_the_credits() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let end: Ending = ending(&mut rf).unwrap();
        let mut h: Hunt = Hunt::new(6, 4);
        h.ganon = true;
        h.key = true;
        h.bridge = Some(2);
        h.lacs = Some(3);
        let b: Bf = Bf::parse(&flow_file(&rf.read_zs(SMALL_FLOW).unwrap(), h, &end).unwrap()).unwrap();
        let f: &Flow = &b.flows[0];
        let text: String = f.events.iter().map(|e| format!("{:?}\n", e.kind)).collect();
        for flag in [BRIDGE_FLAG.to_string(), LACS_FLAG.to_string(), "DungeonInfo.InsideGanonCastle.IsGetBossKey".to_string(), message_id(DONE_KEY)] {
            assert!(text.contains(&flag), "{flag}");
        }
        let names: Vec<String> = (0..f.events.len() as u16).map(|i| name_of(f, i)).collect();
        assert!(!names.iter().any(|n| n == ROLL || n == BANC), "beating Ganon must not roll the credits from a piece");
        let list: Byml = Byml::parse(&list_file(&rf.read_zs(crate::chest_slot::LIST).unwrap(), h).unwrap()).unwrap();
        let bools: &[Node] = list.root.get("Data").and_then(|d| d.get("Bool")).and_then(|v| v.as_arr()).unwrap();
        for flag in [BRIDGE_FLAG, LACS_FLAG] {
            assert!(bools.iter().any(|r| r.get("Hash") == Some(&Node::U32(crate::ap::saved::hash(flag)))), "{flag}");
        }
    }

    #[test]
    fn numbers_are_static_and_cover_the_range() {
        assert_eq!(num(0), "0");
        assert_eq!(num(20), "20");
        assert_eq!(num(MAX), "100");
        assert!(std::ptr::eq(num(7), num(7)));
    }

    #[test]
    fn the_goal_rule_counts_pieces_only_when_the_hunt_is_on() {
        let h: Hunt = Hunt::new(30, 20);
        assert_eq!(goal_rule(&h.logic()), Some("(Triforce_Piece, 20)".to_string()));
        assert_eq!(goal_rule(&[(GOAL, "20")]), None);
    }

    #[test]
    fn the_settings_are_read_and_checked() {
        let mut s: Settings = Settings::default();
        let mut bad: Vec<String> = Vec::new();
        assert_eq!(read(&s, &mut bad), None);
        assert!(bad.is_empty());
        s.set(SETTING, crate::settings::Value::Bool(true)).unwrap();
        s.set(COUNT, crate::settings::Value::Int(30)).unwrap();
        s.set(GOAL, crate::settings::Value::Int(20)).unwrap();
        assert_eq!(read(&s, &mut bad), Some(Hunt::new(30, 20)));
        assert!(bad.is_empty());
        assert!(s.set(COUNT, crate::settings::Value::Int(101)).is_err());
        s.set(GANON_SETTING, crate::settings::Value::Bool(true)).unwrap();
        assert!(read(&s, &mut bad).is_some_and(|h| h.ganon));
    }
}
