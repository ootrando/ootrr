use std::collections::{BTreeMap as BM, BTreeSet as BS, VecDeque as VD};
use std::path::Path as P;

use crate::ainb::build::{Spec, LINKED, QUERY};
use crate::ainb::{audit, retitle, Ainb, Input};
use crate::bfevfl::{Flow, Kind};
use crate::byml::{Byml, Node};
use crate::difficulty::flows::{AUTOSAVE as REQUEST, SYSTEM};
use crate::dungeon_credit::{action_slot, push};
use crate::difficulty::gates::GRAPH;
use crate::difficulty::size_data;
use crate::door_open::multi_entry;
use crate::enemy_rando::data::data;
use crate::error::{Error as E, Res};
use crate::gerudo_card::multi_node;
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows::{self, POUCH_INFO};
use crate::placement::hash_of;
use crate::pot_slice::twin::place::group;
use crate::romfs::Romfs;
use crate::slice::stages::Ctx;
use crate::staging::{edit_staged, staged, Out};

pub const AFTER_GET: &str = "IsAutoSaveAfterGet";
pub const SAVE: &str = "TriggerRequestAutoSave";
pub const SAFETY: &str = "HoldGameSafetyIsProcessing";
pub const SHUTTER: &str = "Common_ShutterEnemy";
const SEED: &str = "ootrr autosave";
const BASE: &str = "Ootrr_AutoSave";
const EXT: &str = ".bcett.byml.zs";
const DREAM: &str = "Banc/DreamWorld/";
const DICTIONARY: &str = "_Dictionary";
const HAND: &str = "Enemy_DeadHand_Hand";
const EXTRA: [&str; 4] = ["Enemy_C_DeadHandMob", "Enemy_Poe_Amy", "Enemy_Poe_Beth", "Enemy_Poe_Joelle"];
const KEYS: [&str; 10] = ["BombchuBag", "BossKey", "HeldRing", "KeyRing", "OcarinaButton", "Silver", "SmallKey", "Soul", "Sword_Master", "Triforce"];
const ROOMS: [&str; 2] = ["DefaultDungeonRoomIndex", "DungeonRoomIndex"];
const NEAR: f32 = 25.0;
const BOOL: usize = 1;
const STR: usize = 3;
const DEAD: &str = "Dead";
const DELETE: &str = "Logic_Delete";
const NAME: &str = "InstanceName";
const MULTI: &str = "BoolMulti";
const FLAG: &str = "GameDataNameBool";
const GET: &str = "HoldGameDataGetBoolSimple";
const SET: &str = "TriggerGameDataSetBoolTrue";
const AND: &str = "OperateAND";
const OR: &str = "OperateOR";
const AND_FIX: &str = "OperateANDFixInputTrue";
const OR_FIX: &str = "OperateORFixInputTrue";
const TRUE: usize = 1;

const MAPS: [&str; 12] = [
    "Banc/BottomOfTheWell/BottomOfTheWell",
    "Banc/DodongoCavern/DodongoCavern",
    "Banc/FireTemple/FireTemple",
    "Banc/ForestTemple/ForestTemple",
    "Banc/GerudoFortress/GerudoFortress_Adult",
    "Banc/GerudoTrainingGround/GerudoTrainingGround",
    "Banc/IceCavern/IceCavern",
    "Banc/InsideGanonCastle/InsideGanonCastle",
    "Banc/InsideJabuJabuBelly/InsideJabuJabuBelly",
    "Banc/ShadowTemple/ShadowTemple",
    "Banc/SpiritTemple/SpiritTemple",
    "Banc/WaterTemple/WaterTemple",
];

const MODULES: [&str; 28] = [
    "BottomOfTheWell_Level_Room_06_Prefab_9f8c",
    "DodongoCavern_Level_Room_16_Prefab_e9f3",
    "Enemy_FlareDancer_Set_b157",
    "Enemy_MiddleBoss_BigOcto_Prefab_076e",
    "FireTemple_Level_Room_03_Prefab_df07",
    "FireTemple_Level_Room_24_Prefab_44c0",
    "ForestTemple_Level_Room_02_Prefab_7182",
    "ForestTemple_Level_Room_06_Prefab_61dc",
    "ForestTemple_Level_Room_06_Prefab_6b8c",
    "ForestTemple_Level_Room_12_Prefab_5266",
    "ForestTemple_Level_Room_13_Prefab_48cb",
    "ForestTemple_Level_Room_16_Prefab_90d8",
    "GerudoFortress_Common_Level_CarpenterSet_01_7087",
    "GerudoFortress_Common_Level_CarpenterSet_02_328b",
    "GerudoFortress_Common_Level_CarpenterSet_03_0f43",
    "GerudoFortress_Common_Level_CarpenterSet_04_1b17",
    "GerudoTrainingGround_Level_Room_03_Prefab_9aa9",
    "Gimmick_DodongoCavern_MiddleBoss01_2807",
    "Gimmick_DodongoCavern_MiddleBoss02_6dee",
    "IceCavern_Level_Room_04_Prefab_2b51",
    "InsideGanonCastle_Level_Room_24_Prefab_6066",
    "InsideJabuJabuBelly_Level_Room_06_Prefab_336b",
    "ShadowTemple_Level_Room_B1F_D_Prefab_8ce8",
    "SpiritTemple_Level_Room_12_Prefab_036c",
    "SpiritTemple_Level_Room_25_Prefab_1804",
    "SpiritTemple_Level_Room_33_Prefab_b8ec",
    "WaterTemple_Level_Room_22_Prefab_84cd",
    "Gimmick_AllDay_Skulltula_115c",
];

fn logic_file(module: &str) -> String {
    format!("Logic/{module}.logic.module.ainb")
}

pub fn sources() -> Vec<String> {
    let mut out: Vec<String> = vec![POUCH_INFO.to_string()];
    for m in MAPS {
        out.push(format!("{m}_Static{EXT}"));
        out.push(format!("{m}_Dynamic{EXT}"));
    }
    out.extend(MODULES.iter().map(|m| logic_file(m)));
    out
}

pub fn key_item(name: &str) -> bool {
    if name.contains("Trap") {
        return false;
    }
    let bottle: bool = name.contains("_Bottle") && !name.starts_with("Pouch_") && !name.starts_with("Weapon_");
    bottle || KEYS.iter().any(|k| name.contains(k))
}

fn flag_rows(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("autosave: the pouch table is not a row list"))?;
    for r in list.iter_mut() {
        if rows::id(r).is_some_and(key_item) {
            r.set(AFTER_GET, Node::Bool(true));
        }
    }
    y.write()
}

pub fn stage_pouch(rf: &mut Romfs, c: &Ctx, more: &mut Vec<Out>) -> Res<()> {
    edit_staged(rf, more, c.work, POUCH_INFO, true, flag_rows)
}

pub fn stage_late_pouch(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    if late.iter().any(|o| o.path == POUCH_INFO) {
        edit_staged(rf, late, work, POUCH_INFO, true, flag_rows)?;
    }
    Ok(())
}

pub fn save_then(f: &mut Flow, next: u16) -> Res<u16> {
    let (a, x): (u16, u16) = action_slot(f, SYSTEM, REQUEST)?;
    push(f, Kind::Action { next, actor: a, act: x, params: None })
}

fn kinds() -> Res<BS<String>> {
    let mut out: BS<String> = data()?.kinds.iter().filter(|(n, k)| k.is_miniboss() && n.as_str() != HAND && !n.ends_with(DICTIONARY)).map(|(n, _)| n.clone()).collect();
    out.extend(EXTRA.iter().map(|s| s.to_string()));
    let sized: Vec<String> = size_data::table()?.kinds.iter().filter(|(k, _)| out.contains(k.as_str())).flat_map(|(_, ts)| ts.values().map(|s| s.actor.clone())).collect();
    out.extend(sized);
    Ok(out)
}

#[derive(Debug, Clone)]
struct Foe {
    hash: u64,
    room: Option<i32>,
    at: [f32; 3],
}

fn foe(a: &Node, kinds: &BS<String>) -> Option<Foe> {
    if !kinds.contains(a.get("Gyaml")?.as_str()?) {
        return None;
    }
    let room: Option<i32> = a.get("Dynamic").and_then(|d| ROOMS.iter().find_map(|k| d.get(k))).and_then(|n| match n {
        Node::I32(v) => Some(*v),
        _ => None,
    });
    let mut at: [f32; 3] = [0.0; 3];
    for (i, n) in a.get("Translate").and_then(|t| t.as_arr()).unwrap_or(&[]).iter().take(3).enumerate() {
        if let Node::F32(v) = n {
            at[i] = *v;
        }
    }
    Some(Foe { hash: hash_of(a)?, room, at })
}

fn foes(y: &Byml, kinds: &BS<String>) -> Vec<Foe> {
    y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]).iter().filter_map(|a| foe(a, kinds)).collect()
}

fn near(a: &Foe, b: &Foe) -> bool {
    let d: f32 = a.at.iter().zip(&b.at).map(|(p, q)| (p - q) * (p - q)).sum();
    d <= NEAR * NEAR
}

fn together(a: &Foe, b: &Foe) -> bool {
    match (a.room, b.room) {
        (Some(p), Some(q)) => p == q,
        (None, None) => near(a, b),
        _ => false,
    }
}

fn split(all: &[Foe]) -> Vec<Vec<Foe>> {
    let mut out: Vec<Vec<Foe>> = Vec::new();
    for f in all {
        let (joined, mut rest): (Vec<Vec<Foe>>, Vec<Vec<Foe>>) = out.into_iter().partition(|g| g.iter().any(|x| together(x, f)));
        let mut g: Vec<Foe> = joined.into_iter().flatten().collect();
        g.push(f.clone());
        rest.push(g);
        out = rest;
    }
    out
}

fn load(rf: &mut Romfs, late: &[Out], work: &P, path: &str) -> Res<Option<Vec<u8>>> {
    if let Some(o) = late.iter().find(|o| o.path == path) {
        return Ok(Some(o.z.clone()));
    }
    match staged(work, path)? {
        Some(b) => Ok(Some(b)),
        None => rf.read_opt(path),
    }
}

fn load_map(rf: &mut Romfs, late: &[Out], work: &P, path: &str) -> Res<Option<Byml>> {
    match load(rf, late, work, path)? {
        Some(z) => Ok(Some(Byml::parse(&rf.zs.decompress(&z)?)?)),
        None => Ok(None),
    }
}

fn plug_of(a: &Ainb, el: usize, name: &str) -> Option<u16> {
    (0u16..16).map_while(|j| a.out_word(el, BOOL, usize::from(j)).filter(|_| usize::from(j) < a.slots(el)[2].iter().filter(|s| s.k == BOOL).count()).map(|w| (j, w))).find(|(_, w)| a.s(w & !LINKED) == name).map(|(j, _)| j)
}

fn owner_node(a: &Ainb, id: &str) -> Option<usize> {
    (0..a.els.len()).find(|&i| a.prop_str(i, NAME) == Some(id) && plug_of(a, i, DEAD).is_some())
}

fn inputs(a: &Ainb, el: usize, name: &str) -> Vec<(usize, u16)> {
    let Some(x): Option<Input> = a.find_in(el, BOOL, name).and_then(|g| a.input(BOOL, g)) else {
        return Vec::new();
    };
    if x.src >= 0 {
        return vec![(x.src as usize, x.plug as u16)];
    }
    if x.src > -100 {
        return Vec::new();
    }
    let start: usize = (-100 - i32::from(x.src)) as usize;
    (start..start + x.plug.max(0) as usize).filter_map(|j| multi_entry(a, j)).map(|(e, p)| (usize::from(e), p)).collect()
}

fn clear_flag(a: &Ainb, el: usize) -> Option<(String, usize, u16)> {
    let [(src, plug)] = inputs(a, el, DELETE)[..] else {
        return None;
    };
    let get: usize = if a.el_name(src) == GET {
        src
    } else {
        let [(only, _)] = inputs(a, src, MULTI)[..] else {
            return None;
        };
        if ![AND, OR].contains(&a.el_name(src)) || usize::from(plug) != TRUE || a.el_name(only) != GET {
            return None;
        }
        only
    };
    let flag: &str = a.in_str(get, FLAG)?;
    a.find_els(SET).into_iter().any(|i| a.in_str(i, FLAG) == Some(flag)).then(|| (flag.to_string(), src, plug))
}

fn rivals(a: &Ainb, el: usize) -> BS<usize> {
    let mut out: BS<usize> = BS::new();
    for (src, plug) in inputs(a, el, DELETE) {
        for (e, p) in inputs(a, src, MULTI).into_iter().chain([(src, plug)]) {
            if plug_of(a, e, DEAD) == Some(p) {
                out.insert(e);
            }
        }
    }
    out
}

struct Fight {
    room: Option<i32>,
    clear: Option<(String, usize, u16)>,
    els: Vec<usize>,
    ids: Vec<String>,
}

fn fights(a: &Ainb, members: &[(String, Option<i32>)]) -> Res<Vec<Fight>> {
    let mut out: Vec<Fight> = Vec::new();
    for (id, room) in members {
        let el: usize = owner_node(a, id).ok_or_else(|| E::Msg(format!("autosave: the logic graph has no node for {id}")))?;
        let clear: Option<(String, usize, u16)> = clear_flag(a, el);
        let foes: BS<usize> = rivals(a, el);
        let flag: Option<&String> = clear.as_ref().map(|c| &c.0);
        let same = |f: &Fight| -> bool { f.room == *room && f.clear.as_ref().map(|c| &c.0) == flag && !f.els.iter().any(|&e| foes.contains(&e) || rivals(a, e).contains(&el)) };
        match out.iter().position(same) {
            Some(i) => {
                out[i].els.push(el);
                out[i].ids.push(id.clone());
            }
            None => out.push(Fight { room: *room, clear, els: vec![el], ids: vec![id.clone()] }),
        }
    }
    Ok(out)
}

fn gate(a: &mut Ainb, name: &str, seed: &str, srcs: &[(usize, u16)]) -> Res<usize> {
    let &[(el, plug)] = srcs else {
        return multi_node(a, name, seed, srcs);
    };
    let at: i16 = i16::try_from(plug).map_err(|_| E::Format("autosave: output index out of range"))?;
    let mut s: Spec = Spec::node(name, seed).linked(BOOL, MULTI, el, at).idle(BOOL, "UpdateOnce", vec![0; 4]).out(BOOL, "False").out(BOOL, "True");
    s.role = QUERY;
    a.add_node(&s)
}

fn wire_fight(a: &mut Ainb, f: &Fight) -> Res<()> {
    let seed: String = format!("{SEED} {}", f.ids.join(" "));
    let mut deads: Vec<(usize, u16)> = Vec::new();
    for &el in &f.els {
        deads.push((el, a.read_out(el, BOOL, DEAD)? as u16));
    }
    let dead: usize = gate(a, AND_FIX, &format!("{seed} dead"), &deads)?;
    let setting: Vec<u8> = a.pool.add(SHUTTER).to_le_bytes().to_vec();
    let hold_seed: String = format!("{seed} safety");
    let mut h: Spec = Spec::node(SAFETY, &hold_seed).prop(STR, "SafetySettingName", setting).linked(BOOL, "BootUp", dead, TRUE as i16).out(BOOL, "IsNotProcessing").spare(BOOL, "IsProcessing");
    h.role = QUERY;
    let hold: usize = a.add_node(&h)?;
    let mut all: Vec<(usize, u16)> = vec![(dead, TRUE as u16), (hold, 0)];
    all.extend(f.clear.iter().map(|c| (c.1, c.2)));
    let ready: usize = gate(a, AND, &format!("{seed} ready"), &all)?;
    let once: usize = gate(a, OR_FIX, &format!("{seed} once"), &[(ready, TRUE as u16)])?;
    let save_seed: String = format!("{seed} save");
    let mut s: Spec = Spec::node(SAVE, &save_seed).linked(BOOL, "IsDrive", once, TRUE as i16);
    s.role = QUERY;
    a.add_node(&s)?;
    Ok(())
}

fn wire(raw: &[u8], members: &[(String, Option<i32>)]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    for f in fights(&a, members)? {
        wire_fight(&mut a, &f)?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("autosave: the logic graph no longer checks out: {}", bad.join(", "))));
    }
    a.write()
}

fn claim(a: &mut Ainb, id: &str) -> Res<()> {
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let zero: Vec<u8> = vec![0; 4];
    let mut s: Spec = Spec::node("ActorLogicSimpleActor", &seed)
        .prop(STR, NAME, name)
        .idle(BOOL, "Logic_Create", 1u32.to_le_bytes().to_vec())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, "RespawnTrigger", zero)
        .out(BOOL, DEAD)
        .spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)?;
    Ok(())
}

fn owner_file(rf: &mut Romfs, late: &[Out], work: &P, seen: &mut BM<String, Option<Ainb>>, root: &str, id: &str) -> Res<Option<String>> {
    let mut todo: VD<String> = VD::from([root.to_string()]);
    let mut done: BS<String> = BS::new();
    while let Some(f) = todo.pop_front() {
        if !done.insert(f.clone()) {
            continue;
        }
        if !seen.contains_key(&f) {
            let g: Option<Ainb> = match load(rf, late, work, &f)? {
                Some(b) => Some(Ainb::parse(&b)?),
                None => None,
            };
            seen.insert(f.clone(), g);
        }
        let Some(Some(a)) = seen.get(&f) else {
            continue;
        };
        if owner_node(a, id).is_some() {
            return Ok(Some(f));
        }
        todo.extend((0..a.els.len()).map(|i| a.el_name(i)).filter(|n| n.ends_with(".module")).map(|n| format!("Logic/{n}.ainb")));
    }
    Ok(None)
}

fn map_of(path: &str) -> Option<String> {
    let s: &str = path.strip_suffix(EXT)?;
    if !s.starts_with("Banc/") || s.starts_with(DREAM) {
        return None;
    }
    s.strip_suffix("_Static").or_else(|| s.strip_suffix("_Dynamic")).map(str::to_string)
}

type Owned = BM<String, Vec<(String, Option<i32>)>>;

struct Found {
    owned: Owned,
    free: Vec<Foe>,
    lost: Vec<String>,
}

fn find(rf: &mut Romfs, late: &[Out], work: &P, y: &Byml, all: &[Foe]) -> Res<Found> {
    let mut seen: BM<String, Option<Ainb>> = BM::new();
    let mut out: Found = Found { owned: BM::new(), free: Vec::new(), lost: Vec::new() };
    let groups: &[Node] = y.root.get("AiGroups").and_then(|g| g.as_arr()).unwrap_or(&[]);
    for f in all {
        let mut named: bool = false;
        for g in groups {
            let refs: &[Node] = g.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]);
            for id in refs.iter().filter(|r| r.get("Reference") == Some(&Node::U64(f.hash))).filter_map(|r| r.get("Id").and_then(|v| v.as_str())) {
                named = true;
                let Some(stem) = g.get("Logic").and_then(|v| v.as_str()).and_then(|l| l.rsplit('/').next()) else {
                    continue;
                };
                match owner_file(rf, late, work, &mut seen, &format!("Logic/{stem}b"), id)? {
                    Some(file) => {
                        let v: &mut Vec<(String, Option<i32>)> = out.owned.entry(file).or_default();
                        if !v.iter().any(|(x, _)| x == id) {
                            v.push((id.to_string(), f.room));
                        }
                    }
                    None => out.lost.push(id.to_string()),
                }
            }
        }
        if !named {
            out.free.push(f.clone());
        }
    }
    Ok(out)
}

fn add_group(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, map: &str, fight: &[Foe]) -> Res<()> {
    let members: Vec<(String, u64)> = fight.iter().map(|f| (format!("{BASE}_{:016x}", f.hash), f.hash)).collect();
    let key: String = format!("{SEED} {map} {:016x}", fight.iter().map(|f| f.hash).min().unwrap_or(0));
    let lo: u32 = murmur3_32(key.as_bytes(), 0);
    let hi: u32 = murmur3_32(key.as_bytes(), 1);
    let name: String = format!("{BASE}_{lo:08x}");
    let mut a: Ainb = Ainb::parse(&rf.read(GRAPH)?)?;
    retitle(&mut a, &format!("{name}.logic.module"));
    for (id, _) in &members {
        claim(&mut a, id)?;
    }
    let ids: Vec<(String, Option<i32>)> = members.iter().map(|(id, _)| (id.clone(), None)).collect();
    let b: Vec<u8> = wire(&a.write()?, &ids)?;
    late.push(Out { path: logic_file(&name), old: 0, new: b.len(), z: b });
    edit_staged(rf, late, work, &format!("{map}_Static{EXT}"), true, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        group(&mut y, (u64::from(hi) << 32) | u64::from(lo), &format!("Logic/Module/{BASE}/{name}.logic.module.ain"), &members)?;
        y.write()
    })
}

pub fn stage_minibosses(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<Vec<String>> {
    let names: BS<String> = kinds()?;
    let mut maps: BS<String> = MAPS.iter().map(|m| m.to_string()).collect();
    maps.extend(late.iter().filter_map(|o| map_of(&o.path)));
    let mut done: BS<(String, String)> = BS::new();
    let mut notes: Vec<String> = Vec::new();
    for m in &maps {
        let Some(y) = load_map(rf, late, work, &format!("{m}_Static{EXT}"))? else {
            continue;
        };
        let mut all: Vec<Foe> = foes(&y, &names);
        if let Some(d) = load_map(rf, late, work, &format!("{m}_Dynamic{EXT}"))? {
            all.extend(foes(&d, &names));
        }
        if all.is_empty() {
            continue;
        }
        let found: Found = find(rf, late, work, &y, &all)?;
        for (file, mut members) in found.owned {
            members.retain(|(id, _)| done.insert((file.clone(), id.clone())));
            if !members.is_empty() {
                edit_staged(rf, late, work, &file, false, |raw| wire(raw, &members))?;
            }
        }
        for fight in split(&found.free) {
            add_group(rf, late, work, m, &fight)?;
        }
        notes.extend(found.lost.iter().map(|id| format!("Autosave: {id} in {m} has no logic node that reports its death, so its defeat does not save.")));
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn nowhere() -> std::path::PathBuf {
        std::env::temp_dir().join("ootrr-autosave-no-such-work")
    }

    fn staged_vanilla(rf: &mut Romfs) -> Vec<Out> {
        let mut late: Vec<Out> = Vec::new();
        let notes: Vec<String> = stage_minibosses(rf, &mut late, &nowhere()).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        late
    }

    fn graph(late: &[Out], module: &str) -> Ainb {
        let path: String = logic_file(module);
        Ainb::parse(&late.iter().find(|o| o.path == path).unwrap_or_else(|| panic!("{path} is not staged")).z).unwrap()
    }

    #[derive(Debug, PartialEq)]
    struct Wired {
        ids: BS<String>,
        flag: Option<String>,
    }

    fn wired(a: &Ainb, was: usize) -> Vec<Wired> {
        let mut out: Vec<Wired> = Vec::new();
        for save in a.find_els(SAVE).into_iter().filter(|&i| i >= was) {
            let [(once, 1)] = inputs(a, save, "IsDrive")[..] else { panic!("the save is not driven by one latch") };
            assert_eq!(a.el_name(once), OR_FIX);
            let [(ready, 1)] = inputs(a, once, MULTI)[..] else { panic!("the latch has not one source") };
            assert_eq!(a.el_name(ready), AND);
            let srcs: Vec<(usize, u16)> = inputs(a, ready, MULTI);
            let (dead, hold): ((usize, u16), (usize, u16)) = (srcs[0], srcs[1]);
            assert_eq!((a.el_name(dead.0), dead.1), (AND_FIX, 1));
            assert_eq!((a.el_name(hold.0), hold.1), (SAFETY, 0));
            assert_eq!(a.prop_str(hold.0, "SafetySettingName"), Some(SHUTTER));
            assert_eq!(inputs(a, hold.0, "BootUp"), vec![dead]);
            let mut ids: BS<String> = BS::new();
            for (e, p) in inputs(a, dead.0, MULTI) {
                assert_eq!(plug_of(a, e, DEAD), Some(p));
                assert_ne!(a.out_word(e, BOOL, usize::from(p)).unwrap() & LINKED, 0, "the death of {e} is not marked read");
                ids.insert(a.prop_str(e, NAME).unwrap().to_string());
            }
            let flag: Option<String> = srcs.get(2).map(|(e, _)| {
                let get: usize = if a.el_name(*e) == GET { *e } else { inputs(a, *e, MULTI)[0].0 };
                a.in_str(get, FLAG).unwrap().to_string()
            });
            out.push(Wired { ids, flag });
        }
        out
    }

    fn check(rf: &mut Romfs, late: &[Out], module: &str, want: &[(&[&str], Option<&str>)]) {
        let was: usize = Ainb::parse(&rf.read(&logic_file(module)).unwrap()).unwrap().els.len();
        let a: Ainb = graph(late, module);
        assert!(audit(&a).is_empty(), "{module}: {:?}", audit(&a));
        let want: Vec<Wired> = want.iter().map(|(ids, flag)| Wired { ids: ids.iter().map(|s| s.to_string()).collect(), flag: flag.map(str::to_string) }).collect();
        let got: Vec<Wired> = wired(&a, was);
        assert_eq!(got.len(), want.len(), "{module}: {got:?}");
        for w in &want {
            assert!(got.contains(w), "{module}: {w:?} is not in {got:?}");
        }
    }

    #[test]
    fn key_items_save_and_junk_does_not() {
        for n in ["Item_Dungeon_SmallKey", "Item_Dungeon_BossKey", "Obj_Dungeon_SmallKey_GerudoFortress_01", "Obj_MiniGame_SmallKey", "Item_Bottle_Letter", "Obj_Bottle_Letter", "Item_Bottle_Milk", "Item_BombchuBag", "Item_Sword_Master", "TBox_Silver_SpiritTemple", "TBox_Soul_Gohma", "Item_KeyRing_Fire", "Obj_Triforce_P"] {
            assert!(key_item(n), "{n}");
        }
        for n in ["Obj_Rupee_Green", "TBox_Rupee_Gold", "Obj_Heart", "Obj_MagicJar_Small", "Obj_ArrowBundle_Small", "Item_BombBundle_Small", "Item_BombchuBundle_Large", "Obj_DekuNut", "Obj_DekuStick", "Obj_DekuSeed", "TBox_Trap_Soul", "Pouch_Bottle_Fish", "Weapon_Bottle_Fish"] {
            assert!(!key_item(n), "{n}");
        }
    }

    #[test]
    fn the_real_pouch_table_gains_only_key_items() {
        let Some(mut rf) = real() else { return };
        let raw: Vec<u8> = rf.read_zs(POUCH_INFO).unwrap();
        let was: Byml = Byml::parse(&raw).unwrap();
        let bytes: Vec<u8> = flag_rows(&raw).unwrap();
        let now: Byml = Byml::parse(&bytes).unwrap();
        assert_eq!(flag_rows(&bytes).unwrap(), bytes);
        let on = |y: &Byml, n: &str| -> bool { rows::find(y, n).unwrap_or_else(|| panic!("no row {n}")).get(AFTER_GET) == Some(&Node::Bool(true)) };
        for r in was.root.as_arr().unwrap() {
            let n: &str = rows::id(r).unwrap();
            assert_eq!(on(&now, n), on(&was, n) || key_item(n), "{n}");
        }
        for n in ["Item_Dungeon_SmallKey", "Item_Dungeon_BossKey", "Obj_Dungeon_SmallKey", "Obj_Dungeon_SmallKey_GerudoFortress_04", "Item_Bottle_Letter", "Item_Bottle_Milk", "Item_Bottle_RedPotion", "Weapon_Sword_Master", "Obj_Token_Gold"] {
            assert!(on(&now, n), "{n} does not save");
        }
        for n in ["Obj_Rupee_Green", "Obj_Rupee_Blue", "Obj_Rupee_Red", "Obj_Rupee_Purple", "Obj_Rupee_Gold", "Obj_Heart", "Obj_MagicJar_Small", "Obj_MagicJar_Large", "Obj_ArrowBundle_Small", "Item_Bomb", "Item_BombchuBundle_Small", "Obj_DekuNut", "Obj_DekuStick", "Obj_DekuSeed"] {
            assert!(!on(&now, n), "{n} saves");
        }
    }

    #[test]
    fn the_hands_and_the_gallery_copies_are_not_minibosses() {
        let k: BS<String> = kinds().unwrap();
        for n in ["Enemy_DeadHand", "Enemy_MiddleBoss_Lizalfos", "Enemy_Poe_Amy", "Enemy_C_KnuckleBlack", "Enemy_Stalfos_Weak"] {
            assert!(k.contains(n), "{n}");
        }
        for n in [HAND, "Enemy_DeadHand_Dictionary", "Enemy_Stalfos", "Enemy_Lizalfos", "Enemy_Keese"] {
            assert!(!k.contains(n), "{n}");
        }
    }

    #[test]
    fn minibosses_split_by_room_and_by_distance() {
        let f = |hash: u64, room: Option<i32>, x: f32| -> Foe { Foe { hash, room, at: [x, 0.0, 0.0] } };
        let g: Vec<Vec<Foe>> = split(&[f(1, Some(2), 0.0), f(2, Some(3), 0.0), f(3, Some(2), 90.0), f(4, None, 0.0), f(5, None, 40.0), f(6, None, 20.0), f(7, None, 90.0)]);
        let mut ids: Vec<BS<u64>> = g.iter().map(|v| v.iter().map(|x| x.hash).collect()).collect();
        ids.sort();
        assert_eq!(ids, vec![BS::from([1, 3]), BS::from([2]), BS::from([4, 5, 6]), BS::from([7])]);
    }

    #[test]
    fn every_vanilla_miniboss_fight_saves_once_after_its_door_and_flag() {
        let Some(mut rf) = real() else { return };
        let late: Vec<Out> = staged_vanilla(&mut rf);
        let mut want: Vec<(&str, Vec<(&[&str], Option<&str>)>)> = Vec::new();
        want.push(("BottomOfTheWell_Level_Room_06_Prefab_9f8c", vec![(&["Enemy_DeadHand_25c7"], Some("BottomOfTheWell_Level_Room_06_Boss_Defeat"))]));
        want.push(("Gimmick_DodongoCavern_MiddleBoss02_6dee", vec![(&["Enemy_MiddleBoss_Lizalfos_e6c4", "Enemy_MiddleBoss_Lizalfos_f6f3"], Some("Gimmick_DefeatEnemy_Open_DodongoCave_02"))]));
        want.push(("ForestTemple_Level_Room_16_Prefab_90d8", vec![(&["Enemy_Poe_Amy_14a9"], Some("ForestTemple_DefeatAmy"))]));
        want.push(("ForestTemple_Level_Room_06_Prefab_61dc", vec![(&["Enemy_Stalfos_Weak_dcb8", "Enemy_Stalfos_Weak_58a6"], Some("Gimmick_DefeatEnemy_Open_ForestTemple_01"))]));
        want.push(("ForestTemple_Level_Room_06_Prefab_6b8c", vec![(&["Enemy_Stalfos_Weak_8b81"], Some("ForestTemple_Room06_Cleard")), (&["Enemy_Stalfos_Weak_50d1", "Enemy_Stalfos_Weak_c051"], Some("ForestTemple_After_Appearance_TreasureChest"))]));
        want.push(("WaterTemple_Level_Room_22_Prefab_84cd", vec![(&["Enemy_MiddleBoss_DarkLink_3acb"], Some("WaterTemple_Room22_Cleared"))]));
        want.push(("Enemy_FlareDancer_Set_b157", vec![(&["Enemy_MiddleBoss_FlareDancer_f3c2"], None)]));
        want.push(("SpiritTemple_Level_Room_12_Prefab_036c", vec![(&["Enemy_IronKnuckle_Silver_2a32"], Some("SpiritTemple_Room12_Unlocked"))]));
        want.push(("GerudoTrainingGround_Level_Room_03_Prefab_9aa9", vec![(&["Enemy_Wolfos_White_7244", "Enemy_Wolfos_White_891f"], None), (&["Enemy_Wolfos_White_7cbe", "Enemy_Wolfos_White_aa44"], None)]));
        for (m, w) in &want {
            check(&mut rf, &late, m, w);
        }
        assert!(late.iter().all(|o| o.path.starts_with("Logic/")), "a vanilla map file was edited");
        for o in &late {
            assert!(audit(&Ainb::parse(&o.z).unwrap()).is_empty(), "{}", o.path);
        }
    }

    #[test]
    fn the_map_list_and_the_required_files_cover_every_vanilla_miniboss() {
        let Some(mut rf) = real() else { return };
        let names: BS<String> = kinds().unwrap();
        let mut found: BS<String> = BS::new();
        for f in rf.list("Banc").unwrap() {
            let path: String = if f.starts_with("Banc/") { f } else { format!("Banc/{f}") };
            if let Some(m) = map_of(&path)
                && !foes(&rf.read_byml(&path).unwrap(), &names).is_empty()
            {
                found.insert(m);
            }
        }
        assert_eq!(found, MAPS.iter().map(|m| m.to_string()).collect::<BS<String>>());
        let src: Vec<String> = sources();
        for o in staged_vanilla(&mut rf) {
            assert!(src.contains(&o.path), "{} is not a required file", o.path);
        }
        for s in &src {
            assert!(rf.has(s).unwrap(), "{s} is not in the game");
        }
    }

    #[test]
    fn the_added_nodes_have_the_shape_of_the_vanilla_ones() {
        let Some(mut rf) = real() else { return };
        let late: Vec<Out> = staged_vanilla(&mut rf);
        let ours: Ainb = graph(&late, "BottomOfTheWell_Level_Room_06_Prefab_9f8c");
        for (module, node) in [("DodongoCavern_Level_Room_16_Prefab_e9f3", SAFETY), ("BottomOfTheWell_Level_Room_01_Prefab_5da2", SAVE)] {
            let v: Ainb = Ainb::parse(&rf.read(&logic_file(module)).unwrap()).unwrap();
            let shape = |a: &Ainb, i: usize| -> (u8, u16, u32, Vec<Vec<(usize, String)>>) { (a.role(i), a.el_type(i), a.el_hash(i), a.slots(i).iter().map(|g| g.iter().map(|s| (s.k, s.name.to_string())).collect()).collect()) };
            assert_eq!(shape(&ours, *ours.find_els(node).last().unwrap()), shape(&v, v.find_els(node)[0]), "{node}");
        }
    }

    #[test]
    fn a_placed_miniboss_without_logic_gets_its_own_group() {
        let Some(mut rf) = real() else { return };
        let path: String = format!("Banc/KokiriForest/KokiriForest_Child_Dynamic{EXT}");
        let mut late: Vec<Out> = Vec::new();
        let mut hash: u64 = 0;
        edit_staged(&mut rf, &mut late, &nowhere(), &path, true, |raw| {
            let mut y: Byml = Byml::parse(raw)?;
            let a: &mut Node = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).unwrap().first_mut().unwrap();
            hash = hash_of(a).unwrap();
            a.set("Gyaml", Node::Str("Enemy_C_KnuckleBlack".to_string()));
            y.write()
        })
        .unwrap();
        stage_minibosses(&mut rf, &mut late, &nowhere()).unwrap();
        let own: Vec<&Out> = late.iter().filter(|o| o.path.starts_with(&format!("Logic/{BASE}"))).collect();
        assert_eq!(own.len(), 1);
        let y: Byml = load_map(&mut rf, &late, &nowhere(), &format!("Banc/KokiriForest/KokiriForest_Child_Static{EXT}")).unwrap().unwrap();
        let refs: usize = y.root.get("AiGroups").unwrap().as_arr().unwrap().iter().filter(|g| g.get("Logic").and_then(|l| l.as_str()).is_some_and(|l| l.contains(BASE))).flat_map(|g| g.get("References").unwrap().as_arr().unwrap()).filter(|r| r.get("Reference") == Some(&Node::U64(hash))).count();
        assert_eq!(refs, 1);
        let a: Ainb = Ainb::parse(&own[0].z).unwrap();
        assert!(audit(&a).is_empty());
        assert_eq!(wired(&a, 0), vec![Wired { ids: BS::from([format!("{BASE}_{hash:016x}")]), flag: None }]);
    }

    #[test]
    fn a_credited_key_saves_after_its_writes_and_a_map_does_not() {
        use crate::dungeon_grant::Kind as Grant;
        use crate::gift_keys::{credit_saved, Item};
        let Some(mut rf) = real() else { return };
        let b: crate::bfevfl::Bf = crate::bfevfl::Bf::parse(&rf.read_zs(&crate::flow_locations::path_of("GetPouchContent.bfevfl")).unwrap()).unwrap();
        for (item, saves) in [(Item::Small, true), (Item::Other(Grant::Boss), true), (Item::Other(Grant::Map), false), (Item::Other(Grant::Compass), false)] {
            let mut f: Flow = b.flows[0].clone();
            let mut at: u16 = credit_saved(&mut f, item, "ForestTemple", crate::bfevfl::flow::NONE).unwrap();
            let mut acts: Vec<String> = Vec::new();
            while at != crate::bfevfl::flow::NONE {
                let Kind::Action { next, actor, act, .. } = &f.events[usize::from(at)].kind else { panic!("the credit is not a plain chain") };
                acts.push(f.actors[usize::from(*actor)].actions[usize::from(*act)].clone());
                at = *next;
            }
            assert_eq!(acts.iter().filter(|a| *a == REQUEST).count(), usize::from(saves), "{item:?}: {acts:?}");
            assert_eq!(acts.last().unwrap() == REQUEST, saves, "{item:?}: {acts:?}");
        }
    }

    #[test]
    fn autosave_adds_no_setting() {
        assert!(crate::settings::list::build().settings.iter().all(|s| !s.id.contains("autosave")));
    }
}
