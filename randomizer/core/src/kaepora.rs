use std::collections::BTreeMap as BM;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, retitle, Ainb};
use crate::bfevfl::flow::NONE;
use crate::bfevfl::{Bf, Case, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::difficulty::ambush::{actor, euler, fresh, link, list, text, GROUPS};
use crate::difficulty::gates::{id_for, AND_NODE, BOOL, CREATE, DELAY_NODE, DELETE, F32, INT, NAME, NODE, RESPAWN, STR};
use crate::difficulty::saved_flags::{logic_get, register_list};
use crate::error::{Error, Res};
use crate::gates::scene::one_input;
use crate::gerudo_card::{multi_node, AND, OR};
use crate::msbt::{self, Msbt};
use crate::murmur::murmur3_32;
use crate::npc_hints::{item_phrase, layout, lead_codes, place, where_is, HI, LO};
use crate::placement::hash_of;
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::spoiler::Spoiler;
use crate::staging::edit_staged;
use crate::world::{Placement, World};

pub const SETTING: &str = "kaepora_hint";
pub const NUM: u16 = 152;
pub const OWL: &str = "Npc_Kaepora_KokiriForest";
pub const BASE: &str = "Npc_Kaepora_DeathMountainTrail";
pub(crate) const LAKE: &str = "Npc_Kaepora_LakeHylia";
pub const MAP_FILE: &str = "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs";
pub(crate) const LAND_FILE: &str = "Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs";
pub const MSG_FILE: &str = "EventFlowMsg/Npc_Kaepora_DeathMountainTrail.msbt";
pub const MESSAGE_OWNER: &str = BASE;
pub const SEED: &str = "ootrr kaepora hint";
pub(crate) const SPOTS: &[([f32; 3], f32); 12] = &[
    ([-38.224, 119.792, 8.19], 138.1_f32.to_radians()),
    ([-39.706, 118.101, -4.819], 107.9_f32.to_radians()),
    ([-72.903, 119.16, 1.086], 100.3_f32.to_radians()),
    ([-72.888, 116.168, -47.102], 60.9_f32.to_radians()),
    ([-23.92, 115.15, -6.39], 116.1_f32.to_radians()),
    ([-15.03, 117.11, 14.21], 169.6_f32.to_radians()),
    ([23.99, 111.91, 12.22], (-126.8_f32).to_radians()),
    ([8.17, 113.89, -27.5], (-51.8_f32).to_radians()),
    ([4.95, 114.017, 28.272], (-160.4_f32).to_radians()),
    ([93.522, 118.718, -43.83], (-66.6_f32).to_radians()),
    ([80.965, 115.298, -17.694], (-87.4_f32).to_radians()),
    ([59.627, 114.643, -20.206], (-95.9_f32).to_radians()),
];
pub(crate) const STEM: &str = "Kaepora_KokiriForest";
pub(crate) const ROLL: &str = "TriggerGeneralCreateRandomF32";
pub(crate) const COMPARE: &str = "OperateCompareF32";
pub(crate) const MET: &str = "Ootrr_KaeporaMet";
pub(crate) const MET_EVENT: &str = "OOTRRKaeporaMet";
pub(crate) const SET_BOOL: &str = "EventTriggerSetGameDataBool";
pub const MAX_LINKS: usize = 64;
pub const LABEL: &str = "OOTRRHint_";
pub const DONE: &str = "OOTRRHint_Done";
pub const TALK: &str = "Talk";
pub const TALK_TEMPLATE: &str = "Event29";
pub const FLAG_TEMPLATE: &str = "Event4";
pub const OWNED: u32 = 0;
pub const LACKS: u32 = 1;
pub const GAME_DATA: &str = "GameDataName";
pub const MESSAGE: &str = "MessageId";
pub const SAMPLE: &str = "Talk_03";

pub const FLAGS: &[(&str, &[&str])] = &[
    ("Progressive Hookshot", &["Item_Hookshot", "Item_Longshot"]),
    ("Progressive Strength Upgrade", &["Armor_Child_Gauntlet_Goron", "Armor_Adult_Gauntlet_Silver", "Armor_Adult_Gauntlet_Gold"]),
    ("Bomb Bag", &["Item_BombBag_Small", "Item_BombBag_Medium", "Item_BombBag_Large"]),
    ("Bow", &["Weapon_Range_Bow", "Item_Quiver_Medium", "Item_Quiver_Large"]),
    ("Slingshot", &["Weapon_Range_SlingShot", "Item_BulletBag_Medium", "Item_BulletBag_Large"]),
    ("Progressive Wallet", &["Item_Wallet_Medium", "Item_Wallet_Large"]),
    ("Progressive Scale", &["Item_Scale_Silver", "Item_Scale_Gold"]),
    ("Magic Meter", &["Item_FairyBless_MP", "Item_FairyBless_MPDouble"]),
    ("Ocarina", &["Item_Ocarina_Fairy", "Item_Ocarina_Time"]),
    ("Boomerang", &["Item_Boomerang"]),
    ("Megaton Hammer", &["Item_Hammer"]),
    ("Lens of Truth", &["Armor_GlassTruth"]),
    ("Fire Arrows", &["Item_Arrow_Fire"]),
    ("Ice Arrows", &["Item_Arrow_Ice"]),
    ("Light Arrows", &["Item_Arrow_Light"]),
    ("Dins Fire", &["Item_DinFire"]),
    ("Farores Wind", &["Item_FaroreWind"]),
    ("Nayrus Love", &["Item_NayruLove"]),
    ("Kokiri Sword", &["Weapon_Sword_Kokiri"]),
    ("Master Sword", &["Weapon_Sword_Master"]),
    ("Giants Knife", &["Weapon_Sword_Giant"]),
    ("Biggoron Sword", &["Weapon_Sword_Biggoron"]),
    ("Deku Shield", &["Weapon_Shield_Deku"]),
    ("Hylian Shield", &["Weapon_Shield_Hylian"]),
    ("Mirror Shield", &["Weapon_Shield_Mirror"]),
    ("Goron Tunic", &["Armor_Adult_Goron"]),
    ("Zora Tunic", &["Armor_Adult_Zora"]),
    ("Iron Boots", &["Armor_Adult_HeavyBoot"]),
    ("Hover Boots", &["Armor_Adult_HoverBoot"]),
    ("Stone of Agony", &["Item_AgonyStone"]),
    ("Gerudo Membership Card", &["Item_Token_Gerudo"]),
    ("Zeldas Letter", &["Item_ZeldaLetter"]),
    ("Rutos Letter", &["Item_Bottle_Letter"]),
    ("Bottle", &["Item_Bottle"]),
    ("Bottle with Big Poe", &["Item_Bottle"]),
    ("Bottle with Blue Fire", &["Item_Bottle"]),
    ("Bottle with Blue Potion", &["Item_Bottle"]),
    ("Bottle with Bugs", &["Item_Bottle"]),
    ("Bottle with Fairy", &["Item_Bottle"]),
    ("Bottle with Fish", &["Item_Bottle"]),
    ("Bottle with Green Potion", &["Item_Bottle"]),
    ("Bottle with Milk", &["Item_Bottle"]),
    ("Bottle with Poe", &["Item_Bottle"]),
    ("Bottle with Red Potion", &["Item_Bottle"]),
    ("Magic Bean", &["Item_MagicBean"]),
    ("Magic Bean Pack", &["Item_MagicBean"]),
    ("Weird Egg", &["Item_WeirdEgg"]),
    ("Chicken", &["Item_AlarmCucco"]),
    ("Pocket Egg", &["Item_PocketEgg"]),
    ("Pocket Cucco", &["Item_PocketCucco"]),
    ("Cojiro", &["Item_CojiroCucco"]),
    ("Odd Mushroom", &["Item_OddMushroom"]),
    ("Odd Potion", &["Item_OddPowder"]),
    ("Poachers Saw", &["Item_PoacherSaw"]),
    ("Broken Sword", &["Item_BrokenSword"]),
    ("Prescription", &["Item_Prescription"]),
    ("Eyeball Frog", &["Item_EyeballFrog"]),
    ("Eyedrops", &["Item_EyeDrop"]),
    ("Claim Check", &["Item_ClaimCheck"]),
    ("Bombchus", &["Item_Bombchu"]),
    ("Bombchus (5)", &["Item_Bombchu"]),
    ("Bombchus (10)", &["Item_Bombchu"]),
    ("Bombchus (20)", &["Item_Bombchu"]),
    ("Keaton Mask", &["Armor_Child_Mask_Keaton"]),
    ("Skull Mask", &["Armor_Child_Mask_Skull"]),
    ("Spooky Mask", &["Armor_Child_Mask_Spooky"]),
    ("Bunny Hood", &["Armor_Child_Mask_Bunny"]),
    ("Mask of Truth", &["Armor_Child_Mask_Truth"]),
    ("Minuet of Forest", &["Item_Melody_ForestMinuet"]),
    ("Bolero of Fire", &["Item_Melody_FireBolero"]),
    ("Serenade of Water", &["Item_Melody_WaterSerenade"]),
    ("Requiem of Spirit", &["Item_Melody_SpiritRequiem"]),
    ("Nocturne of Shadow", &["Item_Melody_ShadowNocturne"]),
    ("Prelude of Light", &["Item_Melody_LightPrelude"]),
    ("Zeldas Lullaby", &["Item_Melody_ZeldaLullaby"]),
    ("Eponas Song", &["Item_Melody_EponaSong"]),
    ("Sarias Song", &["Item_Melody_SariaSong"]),
    ("Suns Song", &["Item_Melody_SunSong"]),
    ("Song of Time", &["Item_Melody_TimeSong"]),
    ("Song of Storms", &["Item_Melody_StormSong"]),
    ("Kokiri Emerald", &["Item_Stone_Forest"]),
    ("Goron Ruby", &["Item_Stone_Fire"]),
    ("Zora Sapphire", &["Item_Stone_Water"]),
    ("Light Medallion", &["Item_Medal_Light"]),
    ("Forest Medallion", &["Item_Medal_Forest"]),
    ("Fire Medallion", &["Item_Medal_Fire"]),
    ("Water Medallion", &["Item_Medal_Water"]),
    ("Shadow Medallion", &["Item_Medal_Shadow"]),
    ("Spirit Medallion", &["Item_Medal_Spirit"]),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub item: String,
    pub place: String,
    pub flag: String,
    pub text: String,
}

pub fn read(s: &crate::settings::Settings, bad: &mut Vec<String>) -> bool {
    crate::slice::support::toggle(s, SETTING, bad)
}

pub fn flags_of(item: &str) -> Option<&'static [&'static str]> {
    FLAGS.iter().find(|(n, _)| *n == item).map(|(_, f)| *f)
}

pub fn flags_for(item: &str, child_wallet: bool) -> Option<&'static [&'static str]> {
    if child_wallet && item == crate::child_wallet::ITEM {
        return Some(&crate::child_wallet::TIERS);
    }
    flags_of(item)
}

pub fn flag_of(item: &str, tier: usize, child_wallet: bool) -> Option<String> {
    if let Some(b) = crate::boss_souls::BOSSES.iter().find(|b| b.item == item) {
        return (tier == 0).then(|| b.flag.to_string());
    }
    if let Some(b) = crate::enemy_souls::of_item(item) {
        return (tier == 0).then(|| b.flag.to_string());
    }
    if item == crate::bombchu_bag::ITEM {
        return (tier == 0).then(|| crate::bombchu_bag::guard::OWNED.to_string());
    }
    flags_for(item, child_wallet)?.get(tier).map(|f| format!("IsGet.{f}"))
}

fn hi(s: &str) -> String {
    format!("{HI}{s}{LO}")
}

pub fn told(item: &str, place: &str) -> String {
    format!("Hoo hoo! Heed my words, Link!|Know this: {} awaits you in {}.|You will need it on your journey. Hoo hoo!", hi(&item_phrase(item)), hi(place))
}

pub fn told_for(item: &str, place: &str, needed_in: &str) -> String {
    format!("Hoo hoo! Heed my words, Link!|Know this: {} awaits you in {}.|You will need it in {}. Hoo hoo!", hi(&item_phrase(item)), hi(place), hi(needed_in))
}

fn soul_dest(d: &Data, seed: &SeedFile, w: &World, place_of: &Placement, sp: &Spoiler, s_idx: usize, item_id: usize) -> Option<String> {
    let mut base: crate::search::Search = crate::search::Search::new(w);
    for (j, sphere) in sp.spheres.iter().enumerate() {
        if j > s_idx {
            for (l, _) in sphere {
                if !base.loc_access(*l)
                    && let Some(p) = place(d, seed, &w.locs[*l].name)
                {
                    return Some(p);
                }
            }
            for (_, i) in sphere {
                if *i != item_id {
                    base.add(*i, 1);
                }
            }
            base.settle(place_of, false);
        } else {
            for (_, i) in sphere {
                if *i != item_id {
                    base.add(*i, 1);
                }
            }
            if j == s_idx {
                base.settle(place_of, false);
            }
        }
    }
    None
}

pub const REWARDS: [(&str, &str, &str); 9] = [
    ("Kokiri Emerald", "Queen Gohma", "Queen Gohma"),
    ("Goron Ruby", "King Dodongo", "King Dodongo"),
    ("Zora Sapphire", "Barinade", "Barinade"),
    ("Forest Medallion", "Phantom Ganon", "Phantom Ganon"),
    ("Fire Medallion", "Volvagia", "Volvagia"),
    ("Water Medallion", "Morpha", "Morpha"),
    ("Shadow Medallion", "Bongo Bongo", "Bongo Bongo"),
    ("Spirit Medallion", "Twinrova", "Twinrova"),
    ("Light Medallion", "ToT Reward from Rauru", "Rauru"),
];
pub const STONES: usize = 3;
pub const VANILLA_GOAL: [&str; 2] = ["Shadow Medallion", "Spirit Medallion"];

pub fn guarded(item: &str, place: &str, keeper: &str) -> String {
    format!("Hoo hoo! Heed my words, Link!|Know this: {} awaits you in {}, from {}.|You will need it on your journey. Hoo hoo!", hi(&item_phrase(item)), hi(place), hi(keeper))
}

fn goal(s: &crate::settings::Settings, mode: &str, stones: &str, medallions: &str, rewards: &str) -> Vec<&'static str> {
    let count = |key: &str| -> usize { s.int(key).map(|n| n.max(0) as usize).unwrap_or(0) };
    let stone: Vec<&'static str> = REWARDS[..STONES].iter().map(|r| r.0).collect();
    let medal: Vec<&'static str> = REWARDS[STONES..].iter().map(|r| r.0).collect();
    match s.text(mode) {
        Ok("stones") => stone.into_iter().take(count(stones)).collect(),
        Ok("medallions") => medal.into_iter().take(count(medallions)).collect(),
        Ok("dungeons") => REWARDS.iter().map(|r| r.0).take(count(rewards)).collect(),
        _ => Vec::new(),
    }
}

pub fn needed(s: &crate::settings::Settings) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let mut add = |v: Vec<&'static str>| {
        for i in v {
            if !out.contains(&i) {
                out.push(i);
            }
        }
    };
    if s.text("bridge").ok() == Some("vanilla") {
        add(VANILLA_GOAL.to_vec());
    } else {
        add(goal(s, "bridge", "bridge_stones", "bridge_medallions", "bridge_rewards"));
    }
    if s.text("shuffle_ganon_bosskey").ok() == Some(crate::lacs_key::VALUE) {
        add(REWARDS.iter().map(|r| r.0).take(s.int(crate::medal_gate::LACS_REWARDS).map(|n| n.max(0) as usize).unwrap_or(0)).collect());
    } else {
        add(goal(s, "shuffle_ganon_bosskey", "ganon_bosskey_stones", "ganon_bosskey_medallions", "ganon_bosskey_rewards"));
    }
    out.sort_by_key(|i| REWARDS.iter().position(|r| r.0 == *i));
    out
}

pub const ALL_DONE: &str = "Hoo hoo! I have nothing more to tell you, Link. Your path lies clear before you!";

pub fn chain(d: &Data, seed: &SeedFile) -> Vec<Link> {
    let Some((w, place_of)): Option<(World, Placement)> = crate::slice::starts::rebuild(d, seed).ok() else {
        return Vec::new();
    };
    let Some(sp): Option<Spoiler> = crate::spoiler::playthrough(&w, &place_of).ok() else {
        return Vec::new();
    };
    let loaded: Option<crate::settings::Loaded> = seed.settings().ok();
    let child_wallet: bool = loaded.as_ref().is_some_and(|l| l.settings.flag(crate::child_wallet::SETTING).unwrap_or(false));
    let mut seen: BM<String, usize> = BM::new();
    let mut out: Vec<Link> = Vec::new();
    'spheres: for (s_idx, sphere) in sp.spheres.iter().enumerate() {
        for (l, i) in sphere {
            let name: &str = &w.items.names[*i];
            let held: usize = w.start.iter().filter(|(id, _)| *id == *i).map(|(_, n)| *n as usize).sum();
            let k: usize = *seen.entry(name.to_string()).and_modify(|n| *n += 1).or_insert(0);
            let Some(flag) = flag_of(name, held + k, child_wallet) else {
                continue;
            };
            let Some(at) = place(d, seed, &w.locs[*l].name) else {
                continue;
            };
            let is_soul: bool = crate::enemy_souls::of_item(name).is_some() || crate::boss_souls::BOSSES.iter().any(|b| b.item == name);
            let dest: Option<String> = if is_soul {
                soul_dest(d, seed, &w, &place_of, &sp, s_idx, *i).or_else(|| {
                    crate::boss_souls::BOSSES
                        .iter()
                        .position(|b| b.item == name)
                        .and_then(|idx| crate::boss_souls::HOMES.get(idx).map(|s| s.to_string()))
                })
            } else {
                None
            };
            let text: String = match dest.as_deref() {
                Some(to) if to != at => told_for(name, &at, to),
                _ => told(name, &at),
            };
            out.push(Link { item: name.to_string(), place: at, flag, text });
            if out.len() == MAX_LINKS {
                break 'spheres;
            }
        }
    }
    if let Some(loaded) = loaded {
        for item in needed(&loaded.settings) {
            if out.iter().any(|l| l.item == item) || w.item(item).is_some_and(|i| w.start.iter().any(|(id, n)| *id == i && *n > 0)) {
                continue;
            }
            let Some((_, event, keeper)) = REWARDS.iter().find(|r| r.0 == item) else {
                continue;
            };
            let Some(flag) = flags_of(item).and_then(|f| f.first()) else {
                continue;
            };
            let loc: String = where_is(d, seed, item).unwrap_or_else(|| event.to_string());
            let Some(at) = place(d, seed, &loc) else {
                continue;
            };
            let text: String = if loc == *event { guarded(item, &at, keeper) } else { told(item, &at) };
            out.push(Link { item: item.to_string(), place: at, flag: format!("IsGet.{flag}"), text });
        }
    }
    out
}

fn label(i: usize) -> String {
    format!("{LABEL}{i:02}")
}

fn message(label: &str) -> String {
    format!("EventFlowMsg/{MESSAGE_OWNER}:{label}")
}

fn say(t: &Event, label: &str) -> Res<Kind> {
    let Kind::Action { next: _, actor, act, params } = &t.kind else {
        return Err(Error::Format("kaepora: the talk template is not an action"));
    };
    let mut p: Cont = params.clone().ok_or(Error::Format("kaepora: the talk template has no parameters"))?;
    let mut set: bool = false;
    for (k, v) in p.items.iter_mut() {
        if k == MESSAGE {
            *v = Val::Str(message(label));
            set = true;
        }
    }
    if !set {
        return Err(Error::Format("kaepora: the talk template has no message"));
    }
    Ok(Kind::Action { next: NONE, actor: *actor, act: *act, params: Some(p) })
}

fn push(f: &mut Flow, name: String, kind: Kind) -> Res<u16> {
    if f.events.len() >= NONE as usize {
        return Err(Error::Format("kaepora: too many events in a flow"));
    }
    f.events.push(Event { name, kind });
    Ok((f.events.len() - 1) as u16)
}

fn find<'a>(f: &'a Flow, name: &str) -> Res<&'a Event> {
    f.events.iter().find(|e| e.name == name).ok_or_else(|| Error::Msg(format!("kaepora: the owl flow has no {name}, the game files differ")))
}

pub fn flow_bytes(raw: &[u8], links: &[Link]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == BASE).ok_or(Error::Format("kaepora: the owl flow is not in its file"))?;
    if f.events.iter().any(|e| e.name.starts_with(LABEL)) {
        return Err(Error::Format("kaepora: the owl flow is already edited"));
    }
    let talk: Event = find(f, TALK_TEMPLATE)?.clone();
    let check: Event = find(f, FLAG_TEMPLATE)?.clone();
    let Kind::Switch { actor: ga, query: gq, params: gp, .. } = &check.kind else {
        return Err(Error::Format("kaepora: the flag template is not a switch"));
    };
    let (ga, gq): (u16, u16) = (*ga, *gq);
    let entry: usize = f.entries.iter().position(|e| e.name == TALK).ok_or(Error::Format("kaepora: the owl flow has no Talk entry"))?;
    let mut next: u16 = push(f, DONE.to_string(), say(&talk, DONE)?)?;
    for (i, l) in links.iter().enumerate().rev() {
        let said: u16 = push(f, label(i), say(&talk, &label(i))?)?;
        let mut p: Cont = gp.clone().ok_or(Error::Format("kaepora: the flag template has no parameters"))?;
        let mut set: bool = false;
        for (k, v) in p.items.iter_mut() {
            if k == GAME_DATA {
                *v = Val::Str(l.flag.clone());
                set = true;
            }
        }
        if !set {
            return Err(Error::Format("kaepora: the flag template has no flag name"));
        }
        next = push(f, format!("{LABEL}Has{i:02}"), Kind::Switch { actor: ga, query: gq, cases: vec![Case { val: OWNED, ev: next }, Case { val: LACKS, ev: said }], params: Some(p) })?;
    }
    f.entries[entry].main = next;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(Error::Format("kaepora: the edited owl flow does not read back"));
    }
    Ok(out)
}

pub fn text_bytes(raw: &[u8], links: &[Link]) -> Res<Vec<u8>> {
    let mut files: Vec<sarc::Entry> = sarc::parse(raw)?;
    let entry: &sarc::Entry = sarc::get(&files, MSG_FILE).ok_or(Error::Format("kaepora: the language archive has no owl text"))?;
    let mut m: Msbt = msbt::parse(&entry.data)?;
    let lead: String = lead_codes(&msbt::to_markup(&m.text(SAMPLE).map_err(|_| Error::Format("kaepora: the owl text has no sample line"))?));
    for (i, l) in links.iter().enumerate() {
        m.put_markup(&label(i), &format!("{lead}{}", layout(&l.text, "")))?;
    }
    m.put_markup(DONE, &format!("{lead}{}", layout(ALL_DONE, "")))?;
    sarc::set(&mut files, MSG_FILE, m.write()?);
    sarc::write(&files)
}

pub(crate) fn met_bytes(raw: &[u8], name: &str) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == name).ok_or_else(|| Error::Msg(format!("kaepora: the flow {name} is not in its file")))?;
    if f.events.iter().any(|e| e.name == MET_EVENT) {
        return Err(Error::Msg(format!("kaepora: {name} already notes that Link met the owl")));
    }
    let (actor, act, mut p): (u16, u16, Cont) = f
        .events
        .iter()
        .find_map(|e| match &e.kind {
            Kind::Action { actor, act, params: Some(p), .. } if f.actors.get(*actor as usize).and_then(|a| a.actions.get(*act as usize)).is_some_and(|n| n == SET_BOOL) => Some((*actor, *act, p.clone())),
            _ => None,
        })
        .ok_or_else(|| Error::Msg(format!("kaepora: {name} sets no flag of its own, the game files differ")))?;
    let mut set: usize = 0;
    for (k, v) in p.items.iter_mut() {
        match k.as_str() {
            GAME_DATA => *v = Val::Str(MET.to_string()),
            "Value" => *v = Val::Bool(0x8000_0001),
            _ => continue,
        }
        set += 1;
    }
    if set != 2 {
        return Err(Error::Msg(format!("kaepora: the flag event of {name} lacks a name or a value")));
    }
    let entry: usize = f.entries.iter().position(|e| e.name == TALK).ok_or_else(|| Error::Msg(format!("kaepora: {name} has no Talk entry")))?;
    let next: u16 = f.entries[entry].main;
    f.entries[entry].main = push(f, MET_EVENT.to_string(), Kind::Action { next, actor, act, params: Some(p) })?;
    b.write_checked()
}

pub(crate) fn graph_names() -> (String, String) {
    let tag: u32 = murmur3_32(format!("{SEED} module").as_bytes(), 0) & 0xffff;
    let name: String = format!("{STEM}_{tag:04x}");
    (format!("Logic/Module/{STEM}/{name}.logic.module.ain"), format!("Logic/{name}.logic.module.ainb"))
}

fn owl_ids() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in 0..SPOTS.len() {
        out.push(id_for(OWL, &format!("{SEED} owl {i}"), &out));
    }
    out
}

fn word(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn query(a: &mut Ainb, mut s: Spec) -> Res<usize> {
    s.role = QUERY;
    a.add_node(&s)
}

pub(crate) fn graph_bytes(template: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(template)?;
    let path: String = graph_names().1;
    retitle(&mut a, path.trim_start_matches("Logic/").trim_end_matches(".ainb"));
    let gate: usize = logic_get(&mut a, MET, &format!("{SEED} gate"))?;
    let latch: usize = one_input(&mut a, AND_NODE, &format!("{SEED} latch"), gate, 0)?;
    let seed: String = format!("{SEED} roll");
    let roll: usize = query(&mut a, Spec::node(ROLL, &seed).prop(BOOL, "NoEventPause", word(1)).linked(BOOL, "IsDrive", latch, 1).out(F32, "F32"))?;
    let seed: String = format!("{SEED} ready");
    let delay: Spec = Spec::node(DELAY_NODE, &seed)
        .prop(BOOL, "NoEventPause", word(1))
        .idle(INT, "DelayBoolValue", word(1))
        .linked(BOOL, "Bool", latch, 1)
        .constant(F32, "Frame", 1.0_f32.to_le_bytes().to_vec())
        .out(BOOL, "Bool");
    let ready: usize = query(&mut a, delay)?;
    let n: usize = SPOTS.len();
    let mut upto: Vec<usize> = Vec::new();
    for k in 1..n {
        let seed: String = format!("{SEED} compare {k}");
        let s: Spec = Spec::node(COMPARE, &seed)
            .linked(F32, "F32_A", roll, 0)
            .constant(F32, "F32_B", (k as f32 / n as f32).to_le_bytes().to_vec())
            .spare(BOOL, "A_Bigger")
            .out(BOOL, "A_Smaller")
            .out(BOOL, "Equal");
        let c: usize = query(&mut a, s)?;
        upto.push(multi_node(&mut a, OR, &format!("{SEED} up to {k}"), &[(c, 1), (c, 2)])?);
    }
    for (i, id) in owl_ids().iter().enumerate() {
        let mut ins: Vec<(usize, u16)> = vec![(ready, 0)];
        if i > 0 {
            ins.push((upto[i - 1], 0));
        }
        if i + 1 < n {
            ins.push((upto[i], 1));
        }
        let pick: usize = multi_node(&mut a, AND, &format!("{SEED} pick {i}"), &ins)?;
        let name: Vec<u8> = word(a.pool.add(id));
        let seed: String = format!("{SEED} {id}");
        let s: Spec = Spec::node(NODE, &seed)
            .prop(STR, NAME, name)
            .linked(BOOL, CREATE, pick, 1)
            .idle(BOOL, DELETE, word(0))
            .idle(BOOL, RESPAWN, word(0))
            .spare(BOOL, "Dead")
            .spare(BOOL, "Logic_Alive");
        query(&mut a, s)?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("kaepora: the perch graph does not check out: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(Error::Format("kaepora: the perch graph does not read back"));
    }
    Ok(out)
}

pub fn map_bytes(raw: &[u8], raws: &[&[u8]]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let acts: &mut Vec<Node> = list(&mut y, "Actors")?;
    if acts.iter().any(|a| text(a, "Gyaml") == OWL) {
        return Err(Error::Format("kaepora: the Kokiri Forest map already holds an owl"));
    }
    let mut refs: Vec<Node> = Vec::new();
    let mut hashes: Vec<u64> = Vec::new();
    for (i, ((at, yaw), id)) in SPOTS.iter().zip(owl_ids()).enumerate() {
        let h: u64 = fresh(raws, &format!("{SEED} owl {i}"));
        acts.push(actor(OWL, h, *at, euler(0.0, *yaw)));
        refs.push(link(&id, h));
        hashes.push(h);
    }
    hashes.sort();
    let group: u64 = fresh(raws, &format!("{SEED} group"));
    let g: Node = Node::Map(vec![("Hash".to_string(), Node::U64(group)), ("Logic".to_string(), Node::Str(graph_names().0)), ("References".to_string(), Node::Arr(refs))]);
    let gs: &mut Vec<Node> = list(&mut y, "AiGroups")?;
    let at: usize = gs.partition_point(|x| hash_of(x).is_some_and(|h| h < group));
    gs.insert(at, g);
    for name in GROUPS {
        list(&mut y, name)?.push(Node::Arr(hashes.iter().map(|h| Node::U64(*h)).collect()));
    }
    y.write()
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<crate::staging::Out>, work: &std::path::PathBuf, d: &Data, seed: &SeedFile, on: bool) -> Res<()> {
    if !on {
        return Ok(());
    }
    let links: Vec<Link> = chain(d, seed);
    let land: Vec<u8> = rf.read_zs(LAND_FILE)?;
    edit_staged(rf, more, work, MAP_FILE, true, |raw| map_bytes(raw, &[raw, &land]))?;
    edit_staged(rf, more, work, LIST, true, |raw| register_list(raw, &[MET]))?;
    for owl in [BASE, LAKE] {
        edit_staged(rf, more, work, &crate::kaepora_pack::flow_file(owl), true, |raw| met_bytes(raw, owl))?;
    }
    for f in crate::hints::languages(rf)? {
        edit_staged(rf, more, work, &f, true, |raw| text_bytes(raw, &links))?;
    }
    Ok(())
}

pub fn note() -> String {
    "Kaepora hint: after you speak to the owl on Death Mountain Trail or at Lake Hylia, he perches at a random spot in the child Kokiri Forest each visit and names where the next item you need lies. Experimental.".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.join("Pack").join("ZsDic.pack.zs").is_file() { Some(p) } else { None }
    }

    fn seed(n: u32) -> SeedFile {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &Settings::default(), &format!("kaepora {n}"), &GenOpts::default()).unwrap();
        g.seed_file
    }

    #[test]
    fn feat_every_perch_lies_inside_the_child_forest_close_to_ground_link_can_walk_on() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let g: crate::difficulty::ground::Ground = crate::difficulty::ground::load(&mut rf, "KokiriForest_Child").unwrap().unwrap();
        let pts: Vec<[f32; 3]> = g.faces.iter().flat_map(|f| f.pts.iter().copied()).collect();
        for (i, (at, yaw)) in SPOTS.iter().enumerate() {
            for k in 0..3 {
                let (lo, hi): (f32, f32) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p[k]), m.1.max(p[k])));
                assert!((lo..=hi).contains(&at[k]), "spot {} axis {k}: {} is outside {lo}..{hi}", i + 1, at[k]);
            }
            let mut best: (f32, f32) = (f32::MAX, 0.0);
            for a in -20..=20 {
                for b in -20..=20 {
                    let (dx, dz): (f32, f32) = (a as f32 * 0.5, b as f32 * 0.5);
                    for (y, _) in g.floors(at[0] + dx, at[2] + dz) {
                        let far: f32 = (dx * dx + dz * dz + (y - at[1]).powi(2)).sqrt();
                        if far < best.0 {
                            best = (far, at[1] - y);
                        }
                    }
                }
            }
            println!("spot {}: nearest walkable floor {:.2} away, {:.2} below", i + 1, best.0, best.1);
            assert!(best.0 < 8.0, "spot {} is {} from any walkable floor", i + 1, best.0);
            assert!(yaw.abs() <= std::f32::consts::PI, "spot {}", i + 1);
        }
    }

    struct Now {
        met: bool,
        ready: bool,
        roll: f32,
    }

    fn from(a: &Ainb, el: usize, k: usize, name: &str) -> (usize, usize) {
        let x: crate::ainb::Input = a.input(k, a.find_in(el, k, name).unwrap()).unwrap();
        assert!(x.src >= 0, "{name} of element {el} is not linked");
        (x.src as usize, x.plug as usize)
    }

    fn read_bit(a: &Ainb, el: usize, k: usize, plug: usize) {
        assert!(a.out_word(el, k, plug).unwrap() & crate::ainb::build::LINKED != 0, "output {plug} of {} is read without its read bit", a.el_name(el));
    }

    fn rolled(a: &Ainb, (el, plug): (usize, usize), now: &Now) -> f32 {
        assert_eq!((a.el_name(el), plug), (ROLL, 0));
        read_bit(a, el, F32, plug);
        if holds(a, from(a, el, BOOL, "IsDrive"), now) { now.roll } else { 0.0 }
    }

    fn holds(a: &Ainb, (el, plug): (usize, usize), now: &Now) -> bool {
        read_bit(a, el, BOOL, plug);
        match a.el_name(el) {
            crate::gerudo_card::GET_BOOL => {
                assert_eq!((a.in_str(el, "GameDataNameBool"), a.in_s32(el, "GameDataArrayIndex"), plug), (Some(MET), Some(-1), 0));
                now.met
            }
            AND_NODE => holds(a, from(a, el, BOOL, "BoolMulti"), now) == (plug == 1),
            DELAY_NODE => {
                let frame: crate::ainb::Input = a.input(F32, a.find_in(el, F32, "Frame").unwrap()).unwrap();
                assert_eq!((frame.val, a.in_s32(el, "DelayBoolValue"), plug), (1.0_f32.to_le_bytes().to_vec(), Some(1), 0));
                now.ready && holds(a, from(a, el, BOOL, "Bool"), now)
            }
            COMPARE => {
                let x: f32 = rolled(a, from(a, el, F32, "F32_A"), now);
                let v: Vec<u8> = a.input(F32, a.find_in(el, F32, "F32_B").unwrap()).unwrap().val;
                let y: f32 = f32::from_le_bytes([v[0], v[1], v[2], v[3]]);
                [x > y, x < y, x == y][plug]
            }
            n => {
                assert!(n == AND || n == OR, "{n}");
                let ins: Vec<bool> = crate::gerudo_card::multi_of(a, el).iter().map(|(e, p)| holds(a, (*e as usize, *p as usize), now)).collect();
                let all: bool = if n == AND { ins.iter().all(|x| *x) } else { ins.iter().any(|x| *x) };
                all == (plug == 1)
            }
        }
    }

    fn owls(a: &Ainb, now: &Now) -> Vec<usize> {
        let ids: Vec<String> = owl_ids();
        ids.iter()
            .enumerate()
            .filter(|(_, id)| {
                let el: usize = a.find_els(NODE).into_iter().find(|&e| a.prop_str(e, NAME) == Some(id.as_str())).unwrap();
                holds(a, from(a, el, BOOL, CREATE), now)
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn perch_graph() -> Option<Ainb> {
        let rf: Romfs = Romfs::open(&dump()?).unwrap();
        Some(Ainb::parse(&graph_bytes(&rf.read(crate::difficulty::gates::GRAPH).unwrap()).unwrap()).unwrap())
    }

    #[test]
    fn feat_no_owl_perches_before_link_met_him_or_before_the_roll_is_in() {
        let Some(a) = perch_graph() else { return };
        for k in 0..=280 {
            let roll: f32 = k as f32 / 281.0;
            assert!(owls(&a, &Now { met: false, ready: false, roll }).is_empty());
            assert!(owls(&a, &Now { met: false, ready: true, roll }).is_empty());
            assert!(owls(&a, &Now { met: true, ready: false, roll }).is_empty());
        }
    }

    #[test]
    fn feat_every_roll_puts_exactly_one_owl_on_a_perch_and_every_perch_is_reached_alike() {
        let Some(a) = perch_graph() else { return };
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        let n: usize = SPOTS.len();
        let mut hits: Vec<usize> = vec![0; n];
        let last: f32 = 1.0_f32.next_down();
        let total: usize = n * 100;
        let mut rolls: Vec<f32> = (0..total).map(|k| (k as f32 + 0.5) / total as f32).collect();
        for r in &rolls {
            let got: Vec<usize> = owls(&a, &Now { met: true, ready: true, roll: *r });
            assert_eq!(got, [((r * n as f32) as usize).min(n - 1)], "roll {r}");
            hits[got[0]] += 1;
        }
        assert!(hits.iter().all(|h| *h == 100), "{hits:?}");
        rolls = (1..n).map(|k| k as f32 / n as f32).collect();
        for (k, r) in rolls.iter().enumerate() {
            for (roll, want) in [(r.next_down(), k), (*r, k), (r.next_up(), k + 1)] {
                assert_eq!(owls(&a, &Now { met: true, ready: true, roll }), [want], "roll {roll} at boundary {}", k + 1);
            }
        }
        for (roll, want) in [(0.0, 0), (last, n - 1)] {
            assert_eq!(owls(&a, &Now { met: true, ready: true, roll }), [want], "roll {roll}");
        }
    }

    #[test]
    fn feat_the_perch_graph_uses_the_node_shapes_of_the_games_own_random_pick() {
        let Some(a) = perch_graph() else { return };
        let rf: Romfs = Romfs::open(&dump().unwrap()).unwrap();
        let lure: Ainb = Ainb::parse(&rf.read("Logic/MiniGame_Fishing_Prefab_6969.logic.module.ainb").unwrap()).unwrap();
        let fire: Ainb = Ainb::parse(&rf.read("Logic/Gimmick_BlueFire_A_01_Prefab_e59a.logic.module.ainb").unwrap()).unwrap();
        let shape = |g: &Ainb, e: usize| -> (u8, Vec<Vec<(usize, String)>>) { (g.role(e), g.slots(e).iter().map(|s| s.iter().map(|x| (x.k, x.name.to_string())).collect()).collect()) };
        for (g, name) in [(&lure, crate::gerudo_card::GET_BOOL), (&lure, AND_NODE), (&lure, ROLL), (&lure, COMPARE), (&lure, OR), (&lure, AND), (&lure, NODE), (&fire, DELAY_NODE)] {
            let want: (u8, Vec<Vec<(usize, String)>>) = shape(g, g.find_els(name)[0]);
            for e in a.find_els(name) {
                assert_eq!(shape(&a, e), want, "{name}");
            }
        }
        let n: usize = SPOTS.len();
        let count = |name: &str| -> usize { a.find_els(name).len() };
        assert_eq!((count(ROLL), count(COMPARE), count(OR), count(AND)), (1, n - 1, n - 1, n));
    }

    #[test]
    fn feat_speaking_to_either_owl_sets_the_saved_flag_before_anything_else() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for owl in [BASE, LAKE] {
            let raw: Vec<u8> = rf.read_zs(&crate::kaepora_pack::flow_file(owl)).unwrap();
            let out: Vec<u8> = met_bytes(&raw, owl).unwrap();
            let was: Bf = Bf::parse(&raw).unwrap();
            let mut now: Bf = Bf::parse(&out).unwrap();
            let i: usize = was.flows.iter().position(|f| f.name == owl).unwrap();
            let f: &mut Flow = &mut now.flows[i];
            let e: usize = f.entries.iter().position(|e| e.name == TALK).unwrap();
            assert_eq!(f.entries[e].main as usize, f.events.len() - 1, "{owl}");
            let met: Event = f.events.pop().unwrap();
            let Kind::Action { next, actor, act, params: Some(p) } = &met.kind else { panic!("{owl}") };
            let who: &crate::bfevfl::Actor = &f.actors[*actor as usize];
            assert_eq!((who.name.as_str(), who.actions[*act as usize].as_str()), ("GameDataActor", SET_BOOL));
            assert_eq!((p.items.len(), p.get(GAME_DATA), p.get("Value"), p.get("Index")), (3, Some(&Val::Str(MET.to_string())), Some(&Val::Bool(0x8000_0001)), Some(&Val::Int(-1))));
            f.entries[e].main = *next;
            assert_eq!(now, was, "{owl}: the talk goes on exactly as the game has it");
            assert!(met_bytes(&out, owl).is_err(), "{owl}: a second edit is refused");
        }
        let trail: Vec<u8> = met_bytes(&rf.read_zs(&crate::kaepora_pack::flow_file(BASE)).unwrap(), BASE).unwrap();
        let both: Bf = Bf::parse(&crate::qol::owl::patch(&trail).unwrap()).unwrap();
        let f: &Flow = both.flows.iter().find(|f| f.name == BASE).unwrap();
        let main: u16 = f.entries.iter().find(|e| e.name == TALK).unwrap().main;
        assert_eq!(f.events[main as usize].name, MET_EVENT, "the flag is still set first with More owl rides on");
    }

    #[test]
    fn the_setting_is_off_by_default_and_read() {
        let mut bad: Vec<String> = Vec::new();
        assert!(!read(&Settings::default(), &mut bad));
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(true)).unwrap();
        assert!(read(&s, &mut bad) && bad.is_empty());
        let mut t: Settings = Settings::default();
        t.set(SETTING, Value::Bool(false)).unwrap();
        assert_eq!(Settings::default().encode().unwrap(), t.encode().unwrap());
    }

    #[test]
    fn every_item_of_the_table_is_a_real_item_with_real_game_flags() {
        let d: Data = Data::load().unwrap();
        let flags: String = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/flags.json")).unwrap();
        let mut names: Vec<&str> = FLAGS.iter().map(|f| f.0).collect();
        let n: usize = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
        for (item, fl) in FLAGS {
            assert!(d.item(item).is_some(), "{item} is not an item");
            assert!(!fl.is_empty() && fl.len() <= 3, "{item}");
            if let Some(f) = d.family(item) {
                assert_eq!(fl.len(), crate::progressive::tiers(f).unwrap().len(), "{item} needs one flag per tier");
            }
            for f in fl.iter() {
                assert!(flags.contains(&format!("\"IsGet.{f}\"")), "{f} is not a game flag");
            }
        }
    }

    #[test]
    fn the_chain_names_required_items_with_a_flag_each_in_order() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let s: SeedFile = seed(n);
            let c: Vec<Link> = chain(&d, &s);
            assert!(!c.is_empty() && c.len() <= MAX_LINKS + REWARDS.len(), "{n}: {}", c.len());
            let mut flags: Vec<&str> = c.iter().map(|l| l.flag.as_str()).collect();
            let k: usize = flags.len();
            flags.sort();
            flags.dedup();
            assert_eq!(flags.len(), k, "{n}: a flag is asked twice");
            for l in &c {
                assert!(l.flag.starts_with("IsGet.") && l.text.contains(&l.place), "{l:?}");
                let laid: String = layout(&l.text, "");
                assert!(msbt::from_markup(&laid).is_ok(), "{laid}");
                for page in laid.split(crate::npc_hints::PAGE) {
                    assert!(page.split('\n').count() <= crate::npc_hints::LINES, "{page}");
                }
            }
            assert_eq!(chain(&d, &s), c, "{n}: the chain is not stable");
        }
    }

    #[test]
    fn the_hint_names_where_the_item_was_placed() {
        let d: Data = Data::load().unwrap();
        let s: SeedFile = seed(7);
        for l in &chain(&d, &s) {
            let at: Vec<String> = s.placements.iter().filter(|(_, i)| **i == l.item).filter_map(|(loc, _)| place(&d, &s, loc)).collect();
            let vanilla: Vec<String> = d.vanilla.iter().filter(|(_, i)| **i == l.item).filter_map(|(loc, _)| place(&d, &s, loc)).collect();
            assert!(at.contains(&l.place) || vanilla.contains(&l.place), "{} is not in {} ({:?})", l.item, l.place, at);
        }
    }

    fn with(pairs: &[(&str, Value)]) -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in pairs {
            s.set(k, v.clone()).unwrap();
        }
        s
    }

    #[test]
    fn the_needed_rewards_follow_the_bridge_and_the_boss_key_in_logic_order() {
        assert_eq!(needed(&Settings::default()), ["Shadow Medallion", "Spirit Medallion"]);
        assert!(needed(&with(&[("bridge", Value::s("open"))])).is_empty());
        assert_eq!(needed(&with(&[("bridge", Value::s("stones")), ("bridge_stones", Value::Int(2))])), ["Kokiri Emerald", "Goron Ruby"]);
        assert_eq!(needed(&with(&[("bridge", Value::s("medallions")), ("bridge_medallions", Value::Int(3))])), ["Forest Medallion", "Fire Medallion", "Water Medallion"]);
        assert_eq!(needed(&with(&[("bridge", Value::s("dungeons")), ("bridge_rewards", Value::Int(4))])), ["Kokiri Emerald", "Goron Ruby", "Zora Sapphire", "Forest Medallion"]);
        assert_eq!(
            needed(&with(&[("bridge", Value::s("stones")), ("bridge_stones", Value::Int(1)), ("shuffle_ganon_bosskey", Value::s("medallions")), ("ganon_bosskey_medallions", Value::Int(2))])),
            ["Kokiri Emerald", "Forest Medallion", "Fire Medallion"]
        );
        assert_eq!(needed(&with(&[("bridge", Value::s("tokens"))])), Vec::<&str>::new());
        assert_eq!(REWARDS.len(), 9);
        let d: Data = Data::load().unwrap();
        let s: SeedFile = seed(7);
        for r in REWARDS {
            assert!(flags_of(r.0).is_some() && crate::npc_hints::place(&d, &s, r.1).is_some(), "{r:?}");
        }
    }

    #[test]
    fn with_everything_but_the_rewards_held_the_chain_still_asks_for_the_medallions_and_says_where() {
        let d: Data = Data::load().unwrap();
        let kit: Vec<&str> = vec!["hookshot", "longshot", "megaton_hammer", "lens_of_truth", "magic_meter", "dins_fire", "farores_wind", "fire_arrows", "ice_arrows", "light_arrows", "iron_boots", "hover_boots", "goron_tunic", "zora_tunic", "mirror_shield", "ocarina_of_time", "bow", "boomerang", "golden_gauntlets"];
        let s: Settings = with(&[("starting_items", Value::set(&kit))]);
        let g: Generated = generate_data(&d, &s, "kaepora kit", &GenOpts::default()).unwrap();
        let c: Vec<Link> = chain(&d, &g.seed_file);
        let last: Vec<&Link> = c.iter().filter(|l| l.item.ends_with("Medallion")).collect();
        assert!(last.iter().any(|l| l.item == "Shadow Medallion") && last.iter().any(|l| l.item == "Spirit Medallion"), "{:?}", c.iter().map(|l| &l.item).collect::<Vec<_>>());
        for l in last {
            assert!(l.flag.starts_with("IsGet.Item_Medal_") && l.text.contains(&l.place), "{l:?}");
        }
        assert!(c.len() <= MAX_LINKS + REWARDS.len());
    }

    #[test]
    fn a_reward_held_at_its_boss_is_named_with_the_dungeon_and_the_boss() {
        let t: String = guarded("Shadow Medallion", "the Shadow Temple", "Bongo Bongo");
        assert!(t.contains("Shadow Medallion") && t.contains("the Shadow Temple") && t.contains("Bongo Bongo"), "{t}");
        let laid: String = layout(&t, "");
        assert!(msbt::from_markup(&laid).is_ok());
        for page in laid.split(crate::npc_hints::PAGE) {
            assert!(page.split('\n').count() <= crate::npc_hints::LINES, "{page}");
        }
    }

    fn vanilla_flow() -> Option<Vec<u8>> {
        let root: std::path::PathBuf = dump()?;
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        Some(rf.read_zs(&crate::kaepora_pack::flow_file(BASE)).unwrap())
    }

    fn fake(n: usize) -> Vec<Link> {
        (0..n).map(|i| Link { item: "Boomerang".into(), place: "Zora's Domain".into(), flag: format!("IsGet.Item_Boomerang{i}"), text: told("Boomerang", "Zora's Domain") }).collect()
    }

    #[test]
    fn every_path_of_the_edited_talk_ends_the_way_the_game_ends_its_talks() {
        let Some(raw) = vanilla_flow() else { return };
        for n in [0, 1, 5, MAX_LINKS] {
            let out: Vec<u8> = flow_bytes(&raw, &fake(n)).unwrap();
            let was: Bf = Bf::parse(&raw).unwrap();
            let now: Bf = Bf::parse(&out).unwrap();
            let (a, b): (&Flow, &Flow) = (&was.flows[0], &now.flows[0]);
            assert_eq!(b.events[..a.events.len()], a.events[..]);
            assert_eq!(b.events.len(), a.events.len() + 2 * n + 1);
            let e: usize = b.entries.iter().position(|e| e.name == TALK).unwrap();
            let mut stack: Vec<u16> = vec![b.entries[e].main];
            let mut said: usize = 0;
            let mut seen: Vec<u16> = Vec::new();
            while let Some(i) = stack.pop() {
                if seen.contains(&i) {
                    continue;
                }
                seen.push(i);
                match &b.events[i as usize].kind {
                    Kind::Action { next, .. } => {
                        assert_eq!(*next, NONE, "{}", b.events[i as usize].name);
                        said += 1;
                    }
                    Kind::Switch { cases, .. } => stack.extend(cases.iter().map(|c| c.ev)),
                    k => panic!("{k:?}"),
                }
            }
            assert_eq!(said, n + 1, "one line per link and the closing line");
            for ev in b.events.iter().skip(a.events.len()) {
                if let Kind::Action { .. } = &ev.kind {
                    let Some(Val::Str(m)) = ev.kind.params().and_then(|p| p.get(MESSAGE)) else { panic!("{}", ev.name) };
                    assert!(m.starts_with(&format!("EventFlowMsg/{MESSAGE_OWNER}:{LABEL}")), "{m}");
                }
            }
            assert!(flow_bytes(&out, &fake(n)).is_err());
        }
    }

    #[test]
    fn the_language_archive_gains_the_lines_and_keeps_the_others() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        let raw: Vec<u8> = rf.read_zs(&langs[0]).unwrap();
        let out: Vec<u8> = text_bytes(&raw, &fake(3)).unwrap();
        let (a, b): (Vec<sarc::Entry>, Vec<sarc::Entry>) = (sarc::parse(&raw).unwrap(), sarc::parse(&out).unwrap());
        let (m0, m1): (Msbt, Msbt) = (msbt::parse(&sarc::get(&a, MSG_FILE).unwrap().data).unwrap(), msbt::parse(&sarc::get(&b, MSG_FILE).unwrap().data).unwrap());
        for l in ["Talk_00", "Talk_07", "Near_00"] {
            assert_eq!(m0.raw(l), m1.raw(l), "{l}");
        }
        for i in 0..3 {
            assert!(m1.raw(&label(i)).is_some(), "{i}");
        }
        assert!(m1.raw(DONE).is_some());
        assert_eq!(a.len(), b.len());
    }

    #[test]
    fn feat_the_child_forest_holds_one_owl_per_perch_all_run_by_one_group() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(MAP_FILE).unwrap();
        let land: Vec<u8> = rf.read_zs(LAND_FILE).unwrap();
        let out: Vec<u8> = map_bytes(&raw, &[&raw, &land]).unwrap();
        let was: Byml = Byml::parse(&raw).unwrap();
        let now: Byml = Byml::parse(&out).unwrap();
        let rows = |y: &Byml, k: &str| -> Vec<Node> { y.root.get(k).unwrap().as_arr().unwrap().to_vec() };
        let (a, b): (Vec<Node>, Vec<Node>) = (rows(&was, "Actors"), rows(&now, "Actors"));
        assert_eq!(b.len(), a.len() + SPOTS.len());
        assert_eq!(b[..a.len()], a[..]);
        let mut hashes: Vec<u64> = Vec::new();
        for (o, (at, yaw)) in b[a.len()..].iter().zip(SPOTS) {
            assert_eq!((text(o, "Gyaml"), crate::difficulty::ambush::vec3(o, "Translate")), (OWL, Some(*at)));
            let turn: f32 = crate::difficulty::ambush::yaw_of(crate::difficulty::ambush::vec3(o, "Rotate").unwrap()).unwrap();
            assert!((turn - yaw).abs() < 1e-4, "{turn} for {yaw}");
            assert!(o.get("Presence").is_none());
            hashes.push(hash_of(o).unwrap());
        }
        let (ga, mut gb): (Vec<Node>, Vec<Node>) = (rows(&was, "AiGroups"), rows(&now, "AiGroups"));
        assert!(gb.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])), "the groups stay sorted and unique");
        let i: usize = gb.iter().position(|g| text(g, "Logic") == graph_names().0).unwrap();
        let g: Node = gb.remove(i);
        assert_eq!(gb, ga);
        let refs: Vec<(String, Option<Node>)> = g.get("References").unwrap().as_arr().unwrap().iter().map(|r| (text(r, "Id").to_string(), r.get("Reference").cloned())).collect();
        assert_eq!(refs, owl_ids().into_iter().zip(hashes.iter().map(|h| Some(Node::U64(*h)))).collect::<Vec<(String, Option<Node>)>>());
        hashes.sort();
        hashes.dedup();
        assert_eq!(hashes.len(), SPOTS.len());
        let row: Node = Node::Arr(hashes.iter().map(|h| Node::U64(*h)).collect());
        for k in GROUPS {
            let (ra, rb): (Vec<Node>, Vec<Node>) = (rows(&was, k), rows(&now, k));
            assert_eq!((&rb[..ra.len()], &rb[ra.len()..]), (&ra[..], &[row.clone()][..]), "{k}: the owls come and go together");
        }
        assert!(map_bytes(&out, &[&out, &land]).is_err());
        for f in [LAND_FILE, "Banc/KokiriForest/KokiriForest_Adult_Static.bcett.byml.zs"] {
            assert!(rows(&rf.read_byml(f).unwrap(), "Actors").iter().all(|x| text(x, "Gyaml") != OWL), "{f}");
        }
    }

    #[test]
    fn feat_a_build_stages_the_map_the_flag_both_owl_flows_and_every_language() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let d: Data = Data::load().unwrap();
        let s: SeedFile = seed(1);
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_kaepora_{}", std::process::id()));
        let mut more: Vec<crate::staging::Out> = Vec::new();
        stage(&mut rf, &mut more, &work, &d, &s, false).unwrap();
        assert!(more.is_empty());
        stage(&mut rf, &mut more, &work, &d, &s, true).unwrap();
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        let mut want: Vec<String> = vec![MAP_FILE.to_string(), LIST.to_string(), crate::kaepora_pack::flow_file(BASE), crate::kaepora_pack::flow_file(LAKE)];
        want.extend(langs);
        assert_eq!(more.iter().map(|o| o.path.clone()).collect::<Vec<String>>(), want);
        let flags: Byml = Byml::parse(&rf.zs.decompress(&more[1].z).unwrap()).unwrap();
        assert!(crate::difficulty::saved_flags::has(&flags, MET), "the flag is saved");
        let need: Vec<String> = crate::required::list(&d);
        for o in more.iter().filter(|o| !o.path.starts_with("Mals/")) {
            assert!(need.contains(&o.path), "{} is read but not in required::list", o.path);
        }
        assert!(need.iter().any(|f| f == LAND_FILE) && need.iter().any(|f| f == crate::difficulty::gates::GRAPH));
    }

    #[test]
    fn bug_child_wallet_uses_small_wallet_flag_first() {
        assert_eq!(flags_for(crate::child_wallet::ITEM, false), Some(&["Item_Wallet_Medium", "Item_Wallet_Large"][..]));
        assert_eq!(flags_for(crate::child_wallet::ITEM, true), Some(&crate::child_wallet::TIERS[..]));
        let d: Data = Data::load().unwrap();
        let s: Settings = with(&[(crate::child_wallet::SETTING, Value::Bool(true)), ("shuffle_shops", Value::s("deals_4"))]);
        let g: Generated = generate_data(&d, &s, "kaepora child wallet", &GenOpts::default()).unwrap();
        let wallets: Vec<String> = chain(&d, &g.seed_file).into_iter().filter(|l| l.item == crate::child_wallet::ITEM).map(|l| l.flag).collect();
        assert!(!wallets.is_empty(), "expected a Progressive Wallet in the playthrough chain");
        assert_eq!(wallets[0], "IsGet.Item_Wallet_Small");
    }

    #[test]
    fn bug_souls_and_enemy_insanity_enter_the_chain_with_their_saved_flags() {
        assert_eq!(flag_of("Queen Gohma Soul", 0, false).as_deref(), Some("Ootrr_BossSoul_Gohma"));
        assert_eq!(flag_of("Ganondorf Soul", 0, false).as_deref(), Some("Ootrr_BossSoul_Ganon"));
        assert_eq!(flag_of("ReDead Soul", 0, false).as_deref(), Some("Ootrr_EnemySoul_ReDead"));
        assert_eq!(flag_of("Gold Skulltula Soul", 0, false).as_deref(), Some("Ootrr_EnemySoul_Gold_Skulltula"));
        assert_eq!(flag_of("Bombchu Bag", 0, false).as_deref(), Some("IsGet.Item_Bombchu"));
        let d: Data = Data::load().unwrap();
        let s: Settings = with(&[
            (crate::qol::NAVI, Value::s("everywhere")),
            (crate::boss_souls::SETTING, Value::s("dungeons")),
            (crate::enemy_souls::SETTING, Value::Bool(true)),
            ("shuffle_enemy_items", Value::s("all")),
        ]);
        let g: Generated = generate_data(&d, &s, "kaepora souls", &GenOpts::default()).unwrap();
        let c: Vec<Link> = chain(&d, &g.seed_file);
        assert!(c.iter().any(|l| l.flag.starts_with(crate::enemy_souls::souls::FLAG_PREFIX)), "expected enemy souls in chain: {c:?}");
        assert!(c.iter().any(|l| l.flag.starts_with("Ootrr_BossSoul_")), "expected boss souls in chain: {c:?}");
        assert!(
            c.iter().any(|l| l.flag.starts_with(crate::enemy_souls::souls::FLAG_PREFIX) && l.text.contains("You will need it in ")),
            "expected at least one enemy soul hint to name where it is needed: {c:?}"
        );
        for l in &c {
            let valid: bool = l.flag.starts_with("IsGet.") || l.flag.starts_with("Ootrr_BossSoul_") || l.flag.starts_with(crate::enemy_souls::souls::FLAG_PREFIX);
            assert!(valid, "unexpected flag: {l:?}");
        }
    }

    const UNTRACKABLE_KINDS: &[&str] = &[
        "BossKey", "Drop", "Event", "GanonBossKey", "HideoutSmallKey", "HideoutSmallKeyRing",
        "Shop", "SilverRupee", "SmallKey", "SmallKeyRing", "TCGSmallKey", "TCGSmallKeyRing", "Token",
    ];
    const UNTRACKABLE_ITEMS: &[&str] = &[
        "Blue Fire Arrows", "Blue Potion", "Buy Magic Bean", "Deliver Letter", "Health Sight", "Heart Container",
        "Ocarina A Button", "Ocarina C down Button", "Ocarina C left Button", "Ocarina C right Button",
        "Ocarina C up Button", "Piece of Heart", "Piece of Heart (Treasure Chest Game)", "Sell Big Poe",
        "Triforce Piece",
    ];

    fn untrackable(d: &Data, name: &str) -> bool {
        if UNTRACKABLE_ITEMS.contains(&name) {
            return true;
        }
        d.item(name).is_some_and(|it| UNTRACKABLE_KINDS.contains(&it.kind.as_str()))
    }

    #[test]
    fn every_progression_item_has_a_flag_or_explicit_skip() {
        let d: Data = Data::load().unwrap();
        for item in &d.items {
            if !item.adv {
                continue;
            }
            let has_flag: bool = flag_of(&item.name, 0, true).is_some();
            if UNTRACKABLE_ITEMS.contains(&item.name.as_str()) {
                assert!(!has_flag, "{} is mapped in flag_of; remove it from UNTRACKABLE_ITEMS", item.name);
            } else if !UNTRACKABLE_KINDS.contains(&item.kind.as_str()) {
                assert!(has_flag, "progression item {} (kind {}) is missing from kaepora::flag_of and UNTRACKABLE_ITEMS", item.name, item.kind);
            }
        }
        for b in &crate::boss_souls::BOSSES {
            assert_eq!(flag_of(b.item, 0, false).as_deref(), Some(b.flag));
        }
        for b in crate::enemy_souls::souls::all() {
            assert_eq!(flag_of(b.item, 0, false).as_deref(), Some(b.flag));
        }
        assert_eq!(flag_of(crate::bombchu_bag::ITEM, 0, false).as_deref(), Some(crate::bombchu_bag::guard::OWNED));
    }

    #[test]
    fn max_rando_playthrough_items_and_places_are_covered() {
        let d: Data = Data::load().unwrap();
        let preset: crate::settings::presets::Preset = crate::settings::presets::builtin().unwrap().into_iter().find(|p| p.id == "max_rando").unwrap();
        let s: Settings = preset.apply(&Settings::default()).unwrap();
        let g: Generated = generate_data(&d, &s, "kaepora max rando", &GenOpts::default()).unwrap();
        let (w, place_of): (World, Placement) = crate::slice::starts::rebuild(&d, &g.seed_file).unwrap();
        let sp: Spoiler = crate::spoiler::playthrough(&w, &place_of).unwrap();
        let child_wallet: bool = s.flag(crate::child_wallet::SETTING).unwrap_or(false);
        for sphere in &sp.spheres {
            for (l, i) in sphere {
                let item: &str = &w.items.names[*i];
                let loc: &str = &w.locs[*l].name;
                if untrackable(&d, item) {
                    continue;
                }
                assert!(flag_of(item, 0, child_wallet).is_some(), "playthrough item {item} has no kaepora flag");
                assert!(place(&d, &g.seed_file, loc).is_some(), "playthrough location {loc} (holding {item}) has no hint area name");
            }
        }
        let c: Vec<Link> = chain(&d, &g.seed_file);
        assert!(!c.is_empty());
        for l in &c {
            let laid: String = layout(&l.text, "");
            assert!(msbt::from_markup(&laid).is_ok(), "{laid}");
        }
    }
}
