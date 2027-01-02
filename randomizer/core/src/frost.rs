pub mod chest;
pub mod fake;
pub mod ground;
pub mod keys;
pub mod sensor;
pub(crate) mod spin;
pub mod trigger;
pub mod typo;

use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::bfevfl::Bf;
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::{Host, Pack};
use crate::msbt::{self, Msbt};
use crate::pickup_pack::actor::{pouch_file, POUCH_ACTOR};
use crate::pickup_pack::closure::{actor_file, work};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO};
use crate::pickup_pack::write::start;
use crate::pickup_pack::{pack_of, sizes, PACK_DICT};
use crate::progressive::{ANALYZED_TABLE, SETTING_TABLE};
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc::{self, Entry};
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Built;
use crate::staging::{BANC_DICT, MARGIN};
use crate::zs;
use crate::TITLE_ID;

pub const TRAP: &str = "Ice Trap";
pub const LOOKS: [&str; 24] = [
    "Ocarina",
    "Slingshot",
    "Boomerang",
    "Bow",
    "Bomb Bag",
    "Progressive Hookshot",
    "Megaton Hammer",
    "Lens of Truth",
    "Dins Fire",
    "Farores Wind",
    "Nayrus Love",
    "Fire Arrows",
    "Ice Arrows",
    "Light Arrows",
    "Iron Boots",
    "Hover Boots",
    "Goron Tunic",
    "Zora Tunic",
    "Mirror Shield",
    "Bottle",
    "Kokiri Sword",
    "Progressive Strength Upgrade",
    "Biggoron Sword",
    "Progressive Scale",
];
const NO_SONG: &str = "Scarecrow Song";
pub const SETTING: &str = "shuffle_ice_traps";
pub const COUNT: &str = "ice_trap_count";
pub const NUM: u16 = 204;
pub const COUNT_NUM: u16 = 205;
/// The most Ice Traps a seed can ask for, for now.
pub const MAX: i64 = 10;
pub const DEFAULT: i64 = crate::slice::trap_chests::NAMES.len() as i64;
const GROUND_KINDS: [&str; 4] = ["freestanding", "heart", "bossheart", "key"];
const POUCH_MSG: &str = "ActorMsg/PouchContent.msbt";
const CHILD: &str = "Player_Child";
const CHILD_CONDITION: &str = "Component/ConditionParam/Player_Child.game__component__ConditionParam.bgyml";
const CHILD_LINK: &str = "Component/ELink/Player.engine__component__ELinkParam.bgyml";
const ADULT_USER: &str = "Player_Adult";
const CHILD_USER: &str = "OOTRR_Player_Child_Cold";
const SHELLS: usize = 16;
const BONE_BIT: u64 = 1 << 12;
const SCALE_BIT: u64 = 1 << 13;
const CHILD_SIZE: f32 = 0.5;
const GET_TEXT: &str = "FOOL!";
const FROZEN_CALL: &str = "Condition_Frozen";
const FULL_BODY_CALL: &str = "全身凍結";
const PARAM_AT: usize = 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Chest,
    Ground,
    Shop(i64),
    Skull,
    Holder,
    Flow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trap {
    pub loc: String,
    pub place: Place,
    pub look: String,
    pub item: String,
    pub actor: String,
    pub fake: String,
    pub kit: String,
}

pub fn fake_name(actor: &str) -> String {
    format!("OOTRR_{actor}_Cold")
}

/// What a trap's stand-in keeps of the pouch row of the item it looks like: how its get is shown.
const SHOWN: [&str; 2] = ["BundleActorNum", "PouchGetType"];
const CATEGORY: &str = "PouchCategory";
const TAB: &str = "PouchTabCategory";
/// The category of a plain key item (a medallion, a dungeon map).
pub const PLAIN: &str = "KeyItem";
const NO_DEAL: &str = "None";

/// The pouch row columns that change what Link owns or can do when the row's item is added: bag
/// sizes and refills, lift grade, dive depth, magic, equipment, weapons, bottles, bundles.
pub const EFFECTS: [&str; 32] = [
    "ActorFullOnlyIfIsGetWhenGetBag",
    "AdultEquipment",
    "AfterExpansionMaxNum",
    "ArmorEffectType",
    "AssignableItem",
    "BottleItem",
    "BowQuiverName",
    "BundleActor",
    "ChildEquipment",
    "DiveDepth",
    "EquipmentPerformance",
    "ExpansionAvility",
    "ExpansionMaxNumActor",
    "FixedMaxNum",
    "HitPointRecover",
    "IsAbleToGetBagIfGet",
    "IsEquipDerivationActor",
    "IsFairy",
    "IsItemStockMaxIfGet",
    "LiftableGrade",
    "MPMax",
    "MPRecover",
    "MaxNumGameData",
    "OcarinaTypeValue",
    "ShootableActor",
    "SmallBagActor",
    "WeaponSheathName",
    "WeaponSubType",
    "WeaponType",
    "IsUsable",
    "IsUsableSelectItemInWater",
    "IsUsableSelectItemRiding",
];

/// The pouch row of a trap's stand-in. It must not be the row of the item it looks like: that row
/// makes the stand-in a working copy (a second Slingshot with no bullet bag, a bag or scale that
/// raises what Link can carry or do, an Ocarina that plays), and the freeze only takes it out
/// afterwards, if it runs at all. So the stand-in is a plain key item that never enters the
/// pouch, like a dungeon map: only how its get is shown stays.
pub fn inert(look: &Node, name: &str) -> Node {
    let mut r: Node = look.clone();
    let gone: Vec<String> = match &r {
        Node::Map(m) => m.iter().map(|e| e.0.clone()).filter(|k| !SHOWN.contains(&k.as_str())).collect(),
        _ => Vec::new(),
    };
    for k in &gone {
        r.remove(k);
    }
    r.set(rows::ROW_ID, Node::Str(name.to_string()));
    r.set(CATEGORY, Node::Str(PLAIN.to_string()));
    r.set(TAB, Node::Str(PLAIN.to_string()));
    r.set(rows::DEAL, Node::Str(rows::QUIET_DEAL.to_string()));
    r
}

/// Takes what an item does out of the row of the pickup, kit or shelf that hands a stand-in out.
/// Its name, price and how it is shown stay.
pub fn disarm(r: &mut Node) {
    for k in EFFECTS {
        r.remove(k);
    }
    let deal: Option<&str> = r.get(rows::DEAL).and_then(|v| v.as_str());
    if deal.is_some_and(|x| x != NO_DEAL && x != rows::QUIET_DEAL) {
        r.set(rows::DEAL, Node::Str(NO_DEAL.to_string()));
    }
}

/// The item a trap's location holds in the prepared seed when the trap does not show as the item
/// placed there. Only a rupee: a chest that holds an upgrade is sent to the upgrade chain and a
/// chest that holds ammo to the ammo guard, whatever is put inside it afterwards, so either would
/// hand out the real thing in place of the trap.
fn stand_in(held: Option<&String>) -> String {
    held.filter(|h| crate::slice::silver::junk(h).is_some()).cloned().unwrap_or_else(|| fake::RUPEE_ITEM.to_string())
}

impl Trap {
    pub fn trigger_names(&self) -> Vec<String> {
        match self.place {
            Place::Chest => vec![self.fake.clone()],
            Place::Ground => vec![self.fake.clone(), ground::name_for(&self.fake)],
            Place::Shop(p) => vec![self.fake.clone(), crate::shelf::shelf_name(&self.actor, p as i32)],
            Place::Skull => vec![self.fake.clone(), self.kit.clone()],
            Place::Holder => vec![self.fake.clone(), ground::name_for(&self.fake)],
            Place::Flow => vec![self.fake.clone()],
        }
    }
}

fn spheres(w: &crate::world::World, place: &crate::world::Placement) -> BM<usize, usize> {
    let mut s: crate::search::Search = crate::search::Search::new(w);
    let mut out: BM<usize, usize> = BM::new();
    let mut n: usize = 0;
    let mut found: Vec<usize> = s.settle(place, false);
    while !found.is_empty() {
        for l in &found {
            out.entry(*l).or_insert(n);
            if let Some(i) = place.get(*l) {
                s.add(i, 1);
            }
        }
        n += 1;
        found = s.settle(place, false);
    }
    out
}

fn pool(d: &Data, seed: &SeedFile) -> Vec<String> {
    let set: Option<crate::settings::Settings> = seed.settings().ok().map(|l| l.settings);
    let is = |id: &str, v: &str| set.as_ref().and_then(|s| s.text(id).ok()).is_some_and(|x| x == v);
    let mut out: Vec<String> = LOOKS.iter().map(|x| x.to_string()).collect();
    for i in &d.items {
        let song: bool = i.kind == "Song" && i.name != NO_SONG && is("shuffle_songs", "anywhere");
        let reward: bool = i.kind == "DungeonReward" && is("shuffle_dungeon_rewards", "anywhere");
        if (song || reward) && i.actor.is_some() {
            out.push(i.name.clone());
        }
    }
    if is("shuffle_smallkeys", "keysanity") {
        out.extend(keys::looks(d));
    }
    out.retain(|n| d.item(n).is_some_and(|i| i.actor.is_some()));
    out
}

fn place_of(d: &Data, seed: &SeedFile, loc: &str) -> Res<Place> {
    let kind: Option<&str> = d.cat.by_name(loc).map(|l| l.kind.as_str());
    Ok(if crate::pot_slice::targets::is_loc(d, loc) {
        Place::Holder
    } else if flow_spot(d, loc) {
        Place::Flow
    } else if crate::shops::is_loc(loc) {
        Place::Shop(seed.shops.get(loc).map(|s| s.price).ok_or_else(|| E::Msg(format!("{loc} holds {TRAP} but has no shop entry")))?)
    } else if kind == Some("chest") {
        Place::Chest
    } else if kind.is_some_and(|k| GROUND_KINDS.contains(&k)) {
        Place::Ground
    } else if kind == Some("gs") {
        Place::Skull
    } else {
        return Err(E::Msg(format!("{loc} holds {TRAP}, which this build can only put in a chest, on the ground, in a shop or at a Gold Skulltula")));
    })
}

const FLOW_CATS: [&str; 6] = ["npc_gift", "cutscene_gift", "great_fairy", "gs_reward", "minigame", "dungeon_reward"];

fn flow_spot(d: &Data, loc: &str) -> bool {
    d.flow.by_name(loc).is_some_and(|l| {
        l.supported
            && FLOW_CATS.contains(&l.cat.as_str())
            && !l.edits.is_empty()
            && crate::slice::chest_targets::is_sale(d, loc)
            && d.flow_ok(loc)
            && !crate::slice::flow_rules::priced_sale(d, loc)
            && !crate::flow_extra::trade::is(loc)
            && !crate::flow_extra::cows::is(loc)
            && !crate::flow_extra::frogs::is(loc)
    })
}

fn holder_spot(d: &Data, loc: &str) -> bool {
    crate::pot_slice::targets::is_loc(d, loc) && d.pots.state_of(loc) == Some(crate::slice::data::State::Eligible)
}

pub fn can_hold(d: &Data, loc: &str) -> bool {
    holder_spot(d, loc) || flow_spot(d, loc) || crate::shops::is_loc(loc) || d.cat.by_name(loc).is_some_and(|l| l.kind == "chest" || l.kind == "gs" || GROUND_KINDS.contains(&l.kind.as_str()))
}

fn tier_of(d: &Data, item: &str, held: usize) -> Option<(String, bool)> {
    let i = d.item(item)?;
    if i.tiers.is_empty() {
        return (held == 0).then(|| (i.actor.clone().unwrap_or_default(), false));
    }
    i.tiers.get(held).map(|t| (t.clone(), true))
}

/// Whether the gift at `loc` has Link hold up an item that has no animation (a song). The hold up
/// plays Rotate_GetDemo on the item actor, and a stand-in is built on the actor it looks like, so
/// Link reached up for nothing and the game crashed (a Bolero-look trap at the Kakariko Shooting
/// Gallery). A real song there is handed out as its pickup actor (crate::ocarina_hold); a trap is not.
/// The reward scenes the story skips turn into the item get (the bosses, Rauru, Saria, the Light
/// Arrows, the Ocarina of Time) hold the item up too, whatever their vanilla gift did.
fn held_without_anim(d: &Data, loc: &str, actor: &str) -> bool {
    crate::ocarina_hold::no_anim(actor) && (d.flow.by_name(loc).is_some_and(crate::slice::flow_rules::holds_up) || crate::ocarina_hold::scene_locs().iter().any(|l| l == loc))
}

fn fits(d: &Data, place: Place, loc: &str, item: &str, actor: &str, tiered: bool) -> bool {
    if keys::is_key(d, item) {
        return matches!(place, Place::Shop(_));
    }
    let tier: Option<&str> = tiered.then_some(actor);
    match place {
        Place::Chest => true,
        Place::Ground | Place::Holder => crate::slice::key_spots::resolve(d, item, tier).is_ok(),
        Place::Flow => !tiered && !held_without_anim(d, loc, actor) && (d.flow.usable(actor) || d.flow.by_name(loc).is_some_and(|l| l.name == crate::slice::flow_rules::SARIA || crate::slice::flow_rules::any_item(l))),
        Place::Skull => crate::slice::key_spots::resolve_kit(d, item, tier).is_ok_and(|p| p.hang_with().is_ok()),
        Place::Shop(_) => !tiered && d.item(item).is_some_and(|i| i.kind == "Item"),
    }
}

fn looks(d: &Data, seed: &SeedFile, places: &BM<String, Place>) -> Res<BM<String, (String, String, bool)>> {
    let (w, place): (crate::world::World, crate::world::Placement) = crate::slice::starts::rebuild(d, seed)?;
    let at: BM<usize, usize> = spheres(&w, &place);
    let names: Vec<String> = pool(d, seed);
    let held = |item: &str, here: usize| -> usize {
        let Some(it) = w.item(item) else { return 0 };
        let start: usize = w.start.iter().filter(|(i, _)| *i == it).map(|(_, n)| *n as usize).sum();
        if here == usize::MAX {
            return start;
        }
        start + w.real.iter().filter(|l| place.get(**l) == Some(it) && at.get(*l).is_some_and(|s| *s < here)).count()
    };
    let skull = |l: &str| crate::slice::skulls::is_skull(d, l);
    let at_skulls: Vec<&String> = seed.placements.iter().filter(|(l, i)| *i != TRAP && skull(l)).map(|(_, i)| i).collect();
    let at_shops: Vec<&String> = seed.placements.iter().filter(|(l, i)| *i != TRAP && crate::shops::is_loc(l)).map(|(_, i)| i).collect();
    let mut out: BM<String, (String, String, bool)> = BM::new();
    for (loc, pl) in places {
        let here: usize = w.loc(loc).and_then(|l| at.get(&l).copied()).unwrap_or(usize::MAX);
        let taken = |n: &String| match pl {
            Place::Skull => at_skulls.contains(&n),
            Place::Shop(_) => at_shops.contains(&n),
            _ => false,
        };
        let pick = |late: bool| -> Vec<(String, String, bool)> {
            names
                .iter()
                .filter(|n| !taken(n))
                .filter_map(|n| keys::actor(d, n).map(|a| (a, false)).or_else(|| tier_of(d, n, if late { held(n, here) } else { held(n, usize::MAX) })).map(|(a, t)| (n.clone(), a, t)))
                .filter(|(n, a, t)| fits(d, *pl, loc, n, a, *t))
                .collect()
        };
        let mut c: Vec<(String, String, bool)> = pick(true);
        if c.is_empty() {
            c = pick(false);
        }
        if c.is_empty() {
            return Err(E::Msg(format!("{loc} holds {TRAP} but no key item can show there")));
        }
        let mut r: Rng = Rng::from_text(&format!("{}/{loc}/look", seed.seed));
        out.insert(loc.clone(), c.swap_remove(r.below(c.len() as u64) as usize));
    }
    Ok(out)
}

pub fn prepare(seed: &SeedFile) -> Res<(SeedFile, Vec<Trap>)> {
    if !seed.placements.values().any(|v| v == TRAP) {
        return Ok((seed.clone(), Vec::new()));
    }
    let d: Data = crate::child_wallet::load(&seed.settings()?.settings)?;
    let mut places: BM<String, Place> = BM::new();
    for (loc, item) in &seed.placements {
        if item == TRAP {
            places.insert(loc.clone(), place_of(&d, seed, loc)?);
        }
    }
    let chosen: BM<String, (String, String, bool)> = looks(&d, seed, &places)?;
    let mut out: SeedFile = seed.clone();
    let mut traps: Vec<Trap> = Vec::new();
    let mut short: Vec<String> = shortfall(&d, seed);
    for (loc, place) in places {
        let (look, actor, tiered): (String, String, bool) = chosen.get(&loc).cloned().ok_or_else(|| E::Msg(format!("{loc} has no look")))?;
        let carry: bool = tiered || matches!(place, Place::Ground | Place::Skull | Place::Holder);
        let pick: Option<usize> = short.iter().position(|x| !d.item(x).is_some_and(|i| i.adv)).or(if short.is_empty() { None } else { Some(0) });
        let held: Option<String> = pick.map(|k| short.remove(k));
        let stand: String = if carry { stand_in(held.as_ref()) } else { look.clone() };
        if let Some(h) = &held {
            *out.copies.entry(h.clone()).or_insert(0) -= 1;
        }
        *out.copies.entry(stand.clone()).or_insert(0) += 1;
        let fake: String = fake_name(&actor);
        let mut kit: String = String::new();
        match place {
            Place::Ground | Place::Holder => {
                let g: String = ground::name_for(&fake);
                if tiered {
                    out.tiers.insert(g.clone(), actor.clone());
                }
                out.named.insert(g.clone(), look.clone());
                if place == Place::Holder {
                    out.drops.insert(loc.clone(), g);
                }
            }
            Place::Skull => {
                let tier: Option<&str> = tiered.then_some(actor.as_str());
                let t: crate::slice::skulls::Table = crate::slice::skulls::table()?;
                kit = crate::slice::skulls::drop_actor(&t, &d, &look, tier)?;
                if crate::slice::skulls::pickup(&t, &d, &look).is_none() {
                    out.kits.insert(kit.clone(), look.clone());
                    if let Some(a) = tier {
                        out.tiers.insert(kit.clone(), a.to_string());
                    }
                }
                out.drops.insert(loc.clone(), kit.clone());
            }
            Place::Shop(_) => {
                if let Some(s) = out.shops.get_mut(&loc) {
                    s.item = look.clone();
                }
            }
            Place::Flow => {
                out.drops.insert(loc.clone(), fake.clone());
            }
            Place::Chest => {}
        }
        out.placements.insert(loc.clone(), stand);
        out.cold.insert(loc.clone(), look.clone());
        traps.push(Trap { loc, place, look: look.clone(), item: look, fake, actor, kit });
    }
    Ok((out, traps))
}

pub fn sprinkle(d: &Data, s: &crate::settings::Settings, seed: &str, f: &mut SeedFile, excluded: &[String]) -> usize {
    if !s.flag(SETTING).unwrap_or(false) {
        return 0;
    }
    let n: usize = s.int(COUNT).unwrap_or(0).clamp(0, MAX) as usize;
    let contested: Vec<String> = crate::slice::skulls::shared().map(|t| t.contested.clone()).unwrap_or_default();
    let mut spots: Vec<String> = f
        .placements
        .iter()
        .filter(|(l, i)| {
            crate::slice::place_rules::junk(d, i)
                && !excluded.contains(l)
                && can_hold(d, l)
                && !crate::slice::silver::is_spot(l)
                && (!crate::shops::is_loc(l) || f.shops.get(*l).is_some_and(|e| e.deal && e.item == **i))
                && d.cat.by_name(l).is_none_or(|c| c.kind != "gs" || (c.conf != crate::catalog::Conf::Pool && !contested.contains(l)))
        })
        .map(|(l, _)| l.clone())
        .collect();
    let mut r: Rng = Rng::from_text(&format!("{seed}/cold"));
    let mut out: usize = 0;
    while out < n && !spots.is_empty() {
        let l: String = spots.swap_remove(r.below(spots.len() as u64) as usize);
        f.placements.insert(l.clone(), TRAP.to_string());
        if let Some(e) = f.shops.get_mut(&l) {
            e.item = TRAP.to_string();
        }
        out += 1;
    }
    out
}

fn shortfall(d: &Data, seed: &SeedFile) -> Vec<String> {
    let mut need: BM<String, isize> = BM::new();
    for (loc, item) in &seed.placements {
        if crate::pot_slice::targets::is_loc(d, loc) || crate::shops::seed::skip(loc) || crate::slice::silver::is_spot(loc) {
            continue;
        }
        if let Some(v) = d.pool_item(loc) {
            *need.entry(v.to_string()).or_insert(0) += 1;
        }
        if item != TRAP && !crate::slice::silver::is_item(item) {
            *need.entry(item.clone()).or_insert(0) -= 1;
        }
    }
    for k in [crate::green_rupees::FROM, crate::green_rupees::TO, crate::open_world::ruto_bottle::LETTER, crate::open_world::ruto_bottle::BOTTLE] {
        need.entry(k.to_string()).or_insert(0);
    }
    let mut left: BM<String, isize> = BM::new();
    for (k, n) in need {
        let net: isize = crate::pot_slice::targets::delta(d, seed, &k) + crate::shops::seed::delta(seed, &k) + crate::slice::silver::delta(seed, &k);
        left.insert(k, n + net);
    }
    crate::green_rupees::settle(&mut left);
    crate::open_world::ruto_bottle::settle(&mut left);
    let mut out: Vec<String> = Vec::new();
    for (k, n) in left {
        out.extend(std::iter::repeat_n(k, n.max(0) as usize));
    }
    out
}

struct Ctx<'a> {
    rf: Romfs,
    base: &'a PB,
    modded: bool,
}

struct File {
    path: String,
    raw: Vec<u8>,
    old: usize,
    plain: bool,
}

impl Ctx<'_> {
    fn read(&mut self, path: &str) -> Res<Vec<u8>> {
        start(&mut self.rf, Some(self.base), path)
    }

    fn file(&mut self, path: &str, edit: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<File> {
        let first: Vec<u8> = self.read(path)?;
        let raw: Vec<u8> = edit(&first)?;
        let old: usize = if self.modded { first.len() } else { self.rf.read_zs(path)?.len() };
        Ok(File { path: path.to_string(), raw, old, plain: false })
    }

    fn plain(&mut self, path: &str, edit: impl FnOnce(&[u8]) -> Res<Vec<u8>>) -> Res<File> {
        let own: PB = path.split('/').fold(self.base.clone(), |a, s| a.join(s));
        let first: Vec<u8> = if own.is_file() { fs::read(own)? } else { self.rf.read(path)? };
        let raw: Vec<u8> = edit(&first)?;
        let old: usize = if self.modded { first.len() } else { self.rf.read(path)?.len() };
        Ok(File { path: path.to_string(), raw, old, plain: true })
    }

    fn pack(&mut self, name: &str) -> Res<Vec<Entry>> {
        sarc::parse(&self.read(&pack_of(name))?)
    }
}

fn dict(rf: &Romfs, path: &str) -> Res<Option<u32>> {
    if !rf.has(path)? {
        return Ok(if path.starts_with("Pack/") { Some(PACK_DICT) } else { None });
    }
    let id: Option<u32> = dict_id(&rf.read(path)?);
    Ok(if path.starts_with("Banc/") { Some(id.unwrap_or(BANC_DICT)) } else { id })
}

fn add_actor(ts: &mut [Byml; 3], from: &str, name: &str, pouch: Option<&str>) -> Res<()> {
    let h: i32 = rows::heap(&ts[0], from)?;
    let mut a: Node = rows::actor_row(rows::need(&ts[0], from, ACTOR_INFO)?, name, h);
    if a.get(rows::ACTOR_NAME).is_some() {
        a.set(rows::ACTOR_NAME, Node::Str(name.to_string()));
    }
    let g: Node = rows::game_row(rows::need(&ts[1], from, GAME_ACTOR_INFO)?, rows::need(&ts[1], from, GAME_ACTOR_INFO)?, name);
    let i: usize = rows::insert(&mut ts[0], a)?;
    let j: usize = rows::insert(&mut ts[1], g)?;
    if i != j {
        return Err(E::Msg(format!("{name} sits at {i} in the actor table and at {j} in the game actor table")));
    }
    if let Some(p) = pouch {
        let q: Node = rows::pouch_row(rows::need(&ts[2], p, POUCH_INFO)?, name);
        rows::insert(&mut ts[2], q)?;
    }
    Ok(())
}

fn tables(c: &mut Ctx, fakes: &[(String, String)], ids: &BM<String, String>, grounds: &[(String, String)], spun: &[(String, String)]) -> Res<Vec<File>> {
    let firsts: Vec<Vec<u8>> = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO].iter().map(|t| c.read(t)).collect::<Res<Vec<Vec<u8>>>>()?;
    let mut ts: [Byml; 3] = [Byml::parse(&firsts[0])?, Byml::parse(&firsts[1])?, Byml::parse(&firsts[2])?];
    add_actor(&mut ts, sensor::SUN, sensor::NAME, None)?;
    for (look, name) in fakes {
        let id: &str = ids.get(name).map(|x| x.as_str()).unwrap_or(look);
        let pouch: String = [id, look.as_str()].iter().find(|k| rows::find(&ts[2], k).is_some()).map(|k| k.to_string()).unwrap_or_else(|| fake::RUPEE_ROW.to_string());
        add_actor(&mut ts, look, name, Some(&pouch))?;
        let list: &mut Vec<Node> = ts[2].root.as_arr_mut().ok_or(E::Format("the pouch table is not a list"))?;
        let r: &mut Node = list.iter_mut().find(|r| rows::id(r) == Some(name.as_str())).ok_or_else(|| E::Msg(format!("the pouch table has no {name} row")))?;
        *r = inert(r, name);
    }
    for (g, fake) in grounds {
        let list: &mut Vec<Node> = ts[0].root.as_arr_mut().ok_or(E::Format("the actor table is not a list"))?;
        let r: &mut Node = list.iter_mut().find(|r| rows::id(r) == Some(g.as_str())).ok_or_else(|| E::Msg(format!("the actor table has no {g} row")))?;
        r.set(rows::ACTOR_NAME, Node::Str(fake.clone()));
        if spun.iter().any(|s| s.0 == *g) {
            spin::list(r, g)?;
        }
        if let Some(q) = ts[2].root.as_arr_mut().and_then(|l| l.iter_mut().find(|r| rows::id(r) == Some(g.as_str()))) {
            disarm(q);
        }
    }
    let mut out: Vec<File> = Vec::new();
    for (i, t) in [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO].iter().enumerate() {
        let old: usize = if c.modded { firsts[i].len() } else { c.rf.read_zs(t)?.len() };
        out.push(File { path: t.to_string(), raw: ts[i].write()?, old, plain: false });
    }
    Ok(out)
}

fn plain_name(m: &Msbt, actor: &str, fake: &str, seed: &str, english: bool) -> Res<Vec<crate::msbt::Tok>> {
    Ok(match typo::old_name(fake).filter(|_| english) {
        Some(n) => msbt::from_markup(n)?,
        None => typo::name(&m.text(&format!("{actor}_Name"))?, &mut Rng::from_text(&format!("{seed}/{fake}/typo"))),
    })
}

pub fn plain(seed: &SeedFile) -> SeedFile {
    let mut s: SeedFile = seed.clone();
    for loc in seed.cold.keys() {
        s.placements.insert(loc.clone(), fake::RUPEE_ITEM.to_string());
        if let Some(e) = s.shops.get_mut(loc).filter(|e| e.deal) {
            e.item = fake::RUPEE_ITEM.to_string();
        }
    }
    s
}

pub fn shown_names(rf: &mut Romfs, d: &Data, seed: &SeedFile) -> Res<BM<String, String>> {
    let mut out: BM<String, String> = BM::new();
    if seed.cold.is_empty() {
        return Ok(out);
    }
    let Some(file) = crate::hints::languages(rf)?.into_iter().find(|f| crate::dungeon_text::is_english(f)) else {
        return Ok(out);
    };
    let es: Vec<Entry> = sarc::parse(&rf.read_zs(&file)?)?;
    let Some(m) = sarc::get(&es, POUCH_MSG).map(|e| msbt::parse(&e.data)).transpose()? else {
        return Ok(out);
    };
    let places: Option<Msbt> = sarc::get(&es, crate::dungeon_text::PLACES).map(|e| msbt::parse(&e.data)).transpose()?;
    for (loc, look) in &seed.cold {
        let Some(actor) = keys::actor(d, look).or_else(|| d.item(look).filter(|i| i.tiers.is_empty()).and_then(|i| i.actor.clone())) else {
            continue;
        };
        let fake: String = fake_name(&actor);
        let t: Vec<crate::msbt::Tok> = match (keys::pack_of(&actor), places.as_ref()) {
            (Some(p), Some(pl)) => keys::name(&m, pl, p, true, &mut Rng::from_text(&format!("{}/{fake}/typo", seed.seed)))?,
            _ => {
                // The label the build copies the stand-in's name from (`stage`): the look's
                // name identity, which for a weapon or shield is not the pickup actor itself.
                let id: String = fake::identity(&sarc::parse(&rf.read_zs(&pack_of(&actor))?)?, &actor)?;
                if m.raw(&format!("{id}_Name")).is_none() {
                    continue;
                }
                plain_name(&m, &id, &fake, &seed.seed, true)?
            }
        };
        out.insert(loc.clone(), msbt::to_markup(&t));
    }
    Ok(out)
}

fn text(raw: &[u8], fakes: &[(String, String)], seed: &str, english: bool) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let b: Vec<u8> = sarc::get(&es, POUCH_MSG).ok_or(E::Format("a message archive has no PouchContent.msbt"))?.data.clone();
    let mut m: Msbt = msbt::parse(&b)?;
    let places: Option<Msbt> = sarc::get(&es, crate::dungeon_text::PLACES).map(|e| msbt::parse(&e.data)).transpose()?;
    for (look, name) in fakes {
        for sfx in ["_Name", "_Caption", "_GetCaption"] {
            let own: String = format!("{name}{sfx}");
            if m.find(&own).is_some() {
                continue;
            }
            if let (true, Some(p), Some(pl)) = (sfx == "_Name", keys::pack_of(look), places.as_ref()) {
                let mut r: Rng = Rng::from_text(&format!("{seed}/{name}/typo"));
                let t: Vec<crate::msbt::Tok> = keys::name(&m, pl, p, english, &mut r)?;
                m.put_tokens(&own, &t)?;
                continue;
            }
            if let Some(v) = m.raw(&format!("{look}{sfx}")).map(|x| x.to_vec()) {
                m.add_raw(&own, v)?;
                if sfx == "_Name" {
                    let t: Vec<crate::msbt::Tok> = plain_name(&m, look, name, seed, english)?;
                    m.set_tokens(&own, &t)?;
                }
            }
        }
        let shop: String = format!("{name}_ShopCaption");
        if m.find(&shop).is_none() {
            if let Some(v) = ["_ShopCaption", "_Caption", "_GetCaption"].iter().find_map(|sfx| m.raw(&format!("{look}{sfx}")).map(|x| x.to_vec())) {
                m.add_raw(&shop, v)?;
            }
        }
        m.put_markup(&format!("{name}_GetMessage"), GET_TEXT)?;
    }
    let w: Vec<u8> = m.write()?;
    msbt::parse(&w)?;
    sarc::set(&mut es, POUCH_MSG, w);
    sarc::write(&es)
}

fn full_body(raw: &[u8]) -> Res<Vec<u8>> {
    let mut l: crate::difficulty::elink::Link = crate::difficulty::elink::Link::parse(raw)?;
    let mut n: usize = 0;
    for u in 0..l.users.len() {
        let (Some(f), Some(g)) = (l.find_key(u, FROZEN_CALL), l.find_key(u, FULL_BODY_CALL)) else { continue };
        let pos: u64 = l.users[u].calls[g].param_pos();
        l.users[u].calls[f].raw[PARAM_AT..PARAM_AT + 8].copy_from_slice(&pos.to_le_bytes());
        n += 1;
    }
    if n == 0 {
        return Err(E::Format("the effect table has no frozen and full body calls in one user"));
    }
    child_user(&mut l)?;
    l.write()
}

fn child_user(l: &mut crate::difficulty::elink::Link) -> Res<()> {
    if l.user(CHILD_USER).is_some() {
        return Ok(());
    }
    let a: usize = l.user(ADULT_USER).ok_or(E::Format("the effect table has no adult Link user"))?;
    let scale: u32 = l.direct_f32(CHILD_SIZE).ok_or(E::Format("the effect table has no 0.7 scale value"))?;
    let mut u: crate::difficulty::elink::User = l.users[a].clone();
    for k in 1..=SHELLS {
        let c: usize = l.find_key(a, &format!("Condition_Frozen_{k:02}")).ok_or_else(|| E::Msg(format!("adult Link has no frozen shell {k}")))?;
        let mut p: crate::difficulty::elink::Param = l.param_at(u.calls[c].param_pos()).cloned().ok_or(E::Format("a frozen shell has no field record"))?;
        if p.mask & BONE_BIT == 0 || p.mask & SCALE_BIT != 0 {
            return Err(E::Msg(format!("frozen shell {k} is not sized by a bone")));
        }
        let at: usize = (p.mask & (BONE_BIT - 1)).count_ones() as usize;
        p.mask = (p.mask & !BONE_BIT) | SCALE_BIT;
        *p.vals.get_mut(at).ok_or(E::Format("a frozen shell record is short"))? = scale;
        let pos: u64 = l.add_param(p);
        u.calls[c].raw[PARAM_AT..PARAM_AT + 8].copy_from_slice(&pos.to_le_bytes());
    }
    let h: u32 = crate::rsizetable::hash(CHILD_USER);
    u.hash = h;
    let at: usize = l.hashes.partition_point(|x| *x < h);
    l.users.push(u);
    let slot: usize = l.users.len() - 1;
    l.hashes.insert(at, h);
    l.slots.insert(at, slot);
    Ok(())
}

fn child(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &Entry = sarc::get(&es, CHILD_CONDITION).ok_or(E::Format("child Link has no condition file"))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    y.root.set("IsEnableFrozen", Node::Bool(true));
    sarc::set(&mut es, CHILD_CONDITION, y.write()?);
    let e: &Entry = sarc::get(&es, CHILD_LINK).ok_or(E::Format("child Link has no effect file"))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    y.root.set("UserName", Node::Str(CHILD_USER.to_string()));
    sarc::set(&mut es, CHILD_LINK, y.write()?);
    sarc::write(&es)
}

fn shelf(raw: &[u8], shelf: &str, fake: &str) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let f: String = pouch_file(shelf);
    let e: &Entry = sarc::get(&es, &f).ok_or_else(|| E::Msg(format!("the shelf actor {shelf} has no pouch file")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    y.root.set(POUCH_ACTOR, Node::Str(work(&actor_file(fake))));
    sarc::set(&mut es, &f, y.write()?);
    sarc::write(&es)
}

fn banc_files(c: &mut Ctx, d: &Data, info: &Byml, traps: &[Trap]) -> Res<Vec<File>> {
    let mut lifts: crate::pickup_pack::lift::Lifts = crate::pickup_pack::lift::Lifts::new(&c.rf, info)?;
    let mut by_file: BM<String, BM<u64, chest::Swap>> = BM::new();
    for t in traps {
        let swap: chest::Swap = match t.place {
            Place::Chest => chest::Swap::Content(t.fake.clone()),
            Place::Ground => chest::Swap::Actor(ground::name_for(&t.fake), ground::lift(d, &mut lifts, &t.look, &t.actor)?),
            Place::Shop(_) | Place::Skull | Place::Holder | Place::Flow => continue,
        };
        let l: &crate::catalog::Loc = d.cat.by_name(&t.loc).ok_or_else(|| E::Msg(format!("{} is not in the location list", t.loc)))?;
        for r in &l.refs {
            for f in r.files.iter().cloned().chain(r.files.iter().filter_map(|f| crate::enemy_insanity::give::static_of(f))) {
                by_file.entry(f).or_default().insert(r.hash, swap.clone());
            }
        }
    }
    let mut files: Vec<File> = Vec::new();
    for (f, hits) in &by_file {
        let mut hit: usize = 0;
        let file: File = c.file(f, |r: &[u8]| {
            let (out, n): (Vec<u8>, usize) = chest::banc(r, hits)?;
            hit = n;
            Ok(out)
        })?;
        if hit > 0 {
            files.push(file);
        }
    }
    Ok(files)
}

pub fn after(traps: &[Trap], seed: &str, romfs: &P, load: &P, mod_name: &str, host: Host, b: Built) -> Res<Built> {
    if traps.is_empty() {
        return Ok(b);
    }
    let d: Data = Data::load()?;
    let base: PB = b.root.join("romfs");
    let mut c: Ctx = Ctx { rf: Romfs::open(romfs)?, base: &base, modded: false };
    let mut rst: Rst = match Some(base.join(TABLE_PATH)).filter(|p| p.is_file()) {
        Some(p) => {
            c.modded = true;
            Rst::parse(&c.rf.zs.decompress(&fs::read(p)?)?)?
        }
        None => rsizetable::load(&mut c.rf)?,
    };
    let mut fakes: Vec<(String, String)> = traps.iter().map(|t| (t.actor.clone(), t.fake.clone())).collect();
    fakes.sort();
    fakes.dedup();
    let mut packs: Vec<(String, Vec<u8>, Vec<(String, usize)>, Vec<(String, usize)>)> = Vec::new();
    let sun: Vec<Entry> = c.pack(sensor::SUN)?;
    let frz: Vec<Entry> = c.pack(sensor::FREEZARD)?;
    let box4: Vec<Entry> = c.pack(sensor::TRAP_CHEST)?;
    let s: sensor::Made = sensor::make(&sun, &frz, &box4)?;
    packs.push((sensor::NAME.to_string(), s.pack, s.fresh, s.peers));
    let mut ids: BM<String, String> = BM::new();
    for (look, name) in &fakes {
        let lp: Vec<Entry> = c.pack(look)?;
        let f: fake::Fake = fake::make(&lp, look, name)?;
        ids.insert(f.name.clone(), f.id.clone());
        packs.push((f.name, f.pack, f.fresh, f.peers));
    }
    let mut spun: Vec<(String, String)> = Vec::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for t in traps {
        match t.place {
            Place::Ground | Place::Holder => spun.push((ground::name_for(&t.fake), t.fake.clone())),
            Place::Skull => spun.push((t.kit.clone(), t.fake.clone())),
            Place::Shop(p) => renamed.push((crate::shelf::shelf_name(&t.actor, p as i32), t.fake.clone())),
            Place::Chest | Place::Flow => {}
        }
    }
    spun.sort();
    spun.dedup();
    renamed.extend(spun.iter().cloned());
    renamed.sort();
    renamed.dedup();
    let mut files: Vec<File> = tables(&mut c, &fakes, &ids, &renamed, &spun)?;
    for (n, fake) in &spun {
        files.push(c.file(&pack_of(n), |r: &[u8]| {
            let out: Vec<u8> = spin::pack(&shelf(r, n, fake)?, n)?;
            spin::fit(&mut rst, r, &out)?;
            Ok(out)
        })?);
    }
    let info: Byml = c.rf.read_byml(ACTOR_INFO)?;
    files.extend(banc_files(&mut c, &d, &info, traps)?);
    for t in traps {
        if let Place::Shop(p) = t.place {
            let name: String = crate::shelf::shelf_name(&t.actor, p as i32);
            let fake: String = t.fake.clone();
            files.push(c.file(&pack_of(&name), |r: &[u8]| shelf(r, &name, &fake))?);
        }
    }
    let mut flows: BM<String, Vec<(&crate::flow_locations::Edit, String)>> = BM::new();
    for t in traps.iter().filter(|t| t.place == Place::Flow) {
        let l = d.flow.by_name(&t.loc).ok_or_else(|| E::Msg(format!("{} is not a flow location", t.loc)))?;
        for e in &l.edits {
            for f in std::iter::once(&e.file).chain(e.also.iter()) {
                flows.entry(crate::flow_locations::path_of(f)).or_default().push((e, t.fake.clone()));
            }
        }
    }
    for (path, es) in &flows {
        if [trigger::GET_FILE, trigger::GIVE_FILE, trigger::SHOP_FILE].contains(&path.as_str()) || trigger::PICKUPS.iter().any(|p| path.ends_with(&format!("/{p}.bfevfl.zs"))) {
            return Err(E::Msg(format!("{path} is both a trap reward and a shared get flow, this build cannot edit it twice")));
        }
        files.push(c.file(path, |r: &[u8]| {
            let mut b: Bf = Bf::parse(r)?;
            let f: &mut crate::bfevfl::Flow = b.flows.first_mut().ok_or(E::Format("a reward flow file holds no flow"))?;
            let mut grants: Vec<usize> = Vec::new();
            for (e, fake) in es {
                trigger::set_name(f, e.index, &e.event, &e.param, fake)?;
                if e.role == "grant" {
                    grants.push(e.index);
                }
            }
            trigger::mark_after(f, &grants)?;
            b.write()
        })?);
    }
    let mut names: Vec<String> = traps.iter().flat_map(|t| t.trigger_names()).collect();
    names.sort();
    names.dedup();
    let fake_names: Vec<String> = fakes.iter().map(|f| f.1.clone()).collect();
    files.push(c.file(trigger::GET_FILE, |r: &[u8]| {
        let mut b: Bf = Bf::parse(r)?;
        trigger::hook_get(&mut b, &names)?;
        b.write()
    })?);
    for flow in trigger::PICKUPS {
        files.push(c.file(&format!("Event/EventFlow/{flow}.bfevfl.zs"), |r: &[u8]| {
            let mut b: Bf = Bf::parse(r)?;
            trigger::hook_pickup(&mut b, flow, &names)?;
            b.write()
        })?);
    }
    if traps.iter().any(|t| matches!(t.place, Place::Shop(_))) {
        files.push(c.file(trigger::SHOP_FILE, |r: &[u8]| {
            let mut b: Bf = Bf::parse(r)?;
            trigger::hook_shop(&mut b, &names)?;
            b.write()
        })?);
    }
    files.push(c.file(trigger::GIVE_FILE, |r: &[u8]| {
        let mut b: Bf = Bf::parse(r)?;
        trigger::hook_give(&mut b, &names)?;
        trigger::add_event(&mut b, &fake_names)?;
        b.write()
    })?);
    files.push(c.file(SETTING_TABLE, trigger::setting)?);
    files.push(c.file(ANALYZED_TABLE, trigger::analyzed)?);
    files.push(c.file(crate::chest_slot::LIST, |r: &[u8]| {
        let mut y: Byml = Byml::parse(r)?;
        crate::ap::saved::add_bools(&mut y, &[trigger::FLAG.to_string()])?;
        y.write()
    })?);
    files.push(c.plain(trigger::MAIN, trigger::watch)?);
    let named: Vec<(String, String)> = fakes.iter().map(|(look, name)| (ids.get(name).cloned().unwrap_or_else(|| look.clone()), name.clone())).collect();
    for l in crate::hints::languages(&c.rf)? {
        files.push(c.file(&l, |r: &[u8]| text(r, &named, seed, crate::dungeon_text::is_english(&l)))?);
    }
    files.push(c.file(&pack_of(CHILD), child)?);
    files.push(c.file(crate::difficulty::elink::FILE, full_body)?);
    let pk: Pack = Pack::create_for(load, TITLE_ID, mod_name, host)?;
    let id: u32 = dict_id(&c.rf.read(&pack_of(sensor::SUN))?).unwrap_or(PACK_DICT);
    for (name, raw, fresh, peers) in &packs {
        let path: String = pack_of(name);
        rst.set_size(&path, sizes::pack_size(raw.len())?)?;
        for (f, len) in fresh {
            let n: u32 = sizes::file_size(&rst, peers, f, *len)?;
            rst.set_size(f, n)?;
        }
        pk.write_romfs(&path, &zs::compress_raw(raw, Some(id))?)?;
    }
    for f in &files {
        if f.plain {
            pk.write_romfs(&f.path, &f.raw)?;
        } else {
            pk.write_romfs(&f.path, &zs::compress_raw(&f.raw, dict(&c.rf, &f.path)?)?)?;
        }
        if f.raw.len() > f.old {
            rst.grow(&f.path, f.old as u64, f.raw.len() as u64, MARGIN)?;
        }
    }
    if !spun.is_empty() {
        let (path, z): (String, Vec<u8>) = spin::model(&mut c.rf, &mut rst)?;
        pk.write_romfs(&path, &z)?;
    }
    pk.write_romfs(TABLE_PATH, &rst.to_zs()?)?;
    if pk.root != b.root {
        return Err(E::Msg(format!("the files went to {} and not to the seed mod {}", pk.root.display(), b.root.display())));
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Value};
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    /// A song has no animation, so a song-look trap at a gift that holds the item up (the shooting
    /// gallery prize) left Link reaching up for nothing until the game crashed.
    #[test]
    fn a_trap_at_a_gift_that_holds_the_item_up_never_looks_like_a_song() {
        let d: Data = Data::load().unwrap();
        let mut songs: Vec<String> = d.items.iter().filter(|i| i.kind == "Song").filter_map(|i| i.actor.clone()).collect();
        assert!(!songs.is_empty());
        songs.extend(crate::ocarina_hold::OCARINAS.iter().map(|a| a.to_string()));
        let scenes: Vec<String> = crate::ocarina_hold::scene_locs();
        let holds: Vec<String> = d.flow.locs.iter().filter(|l| (crate::slice::flow_rules::holds_up(l) || scenes.contains(&l.name)) && flow_spot(&d, &l.name)).map(|l| l.name.clone()).collect();
        assert!(holds.iter().any(|l| l == "Market Shooting Gallery Reward"), "{holds:?}");
        // The skips turn these reward scenes into the item get that holds the item up.
        for l in ["Queen Gohma", "Twinrova", crate::slice::flow_rules::SARIA] {
            if flow_spot(&d, l) {
                assert!(holds.iter().any(|h| h == l), "{l} is not checked: {holds:?}");
            }
        }
        assert!(holds.iter().any(|h| scenes.contains(h)), "no reward scene can hold a trap: {holds:?}");
        for l in &holds {
            for a in &songs {
                assert!(!fits(&d, Place::Flow, l, "", a, false), "{l} can show a trap as {a}");
            }
        }
        assert!(fits(&d, Place::Flow, "Market Shooting Gallery Reward", "Lens of Truth", "Item_GlassTruth", false));
        assert!(fits(&d, Place::Chest, "", "Song of Time", "Item_Melody_TimeSong", false));
    }

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    #[test]
    fn bug_an_ice_trap_reaches_a_chest_that_a_chest_gate_moved_into_the_static_file() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let l: &crate::catalog::Loc = d.cat.by_name("GV Chest").unwrap();
        let (h, dyn_f): (u64, String) = (l.refs[0].hash, l.refs[0].files[0].clone());
        let st_f: String = crate::enemy_insanity::give::static_of(&dyn_f).unwrap();
        assert_ne!(dyn_f, st_f);
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let (mut dy, mut st): (Byml, Byml) = (rf.read_byml(&dyn_f).unwrap(), rf.read_byml(&st_f).unwrap());
        let list: &mut Vec<Node> = dy.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).unwrap();
        let mut chest: Node = list.remove(list.iter().position(|a| crate::placement::hash_of(a) == Some(h)).unwrap());
        let g: String = crate::gates::scene::no_bake(chest.get("Gyaml").and_then(|v| v.as_str()).unwrap());
        chest.set("Gyaml", Node::Str(g));
        st.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).unwrap().push(chest);
        let base: PB = std::env::temp_dir().join(format!("ootrr_cold_moved_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for (f, y) in [(&dyn_f, &dy), (&st_f, &st)] {
            let p: PB = f.split('/').fold(base.clone(), |a, s| a.join(s));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, zs::compress_raw(&y.write().unwrap(), Some(BANC_DICT)).unwrap()).unwrap();
        }
        let fake: String = fake_name("Item_Arrow_Light");
        let t: Trap = Trap { loc: l.name.clone(), place: Place::Chest, look: "Light Arrows".to_string(), item: String::new(), actor: "Item_Arrow_Light".to_string(), fake: fake.clone(), kit: String::new() };
        let mut c: Ctx = Ctx { rf, base: &base, modded: true };
        let info: Byml = c.rf.read_byml(ACTOR_INFO).unwrap();
        let files: Vec<File> = banc_files(&mut c, &d, &info, &[t]).unwrap();
        let got: Vec<(String, Option<String>)> = files
            .iter()
            .map(|f| {
                let y: Byml = Byml::parse(&f.raw).unwrap();
                let a: Option<&Node> = y.root.get("Actors").and_then(|a| a.as_arr()).and_then(|a| a.iter().find(|a| crate::placement::hash_of(a) == Some(h)));
                (f.path.clone(), a.and_then(|a| a.get("Dynamic")).and_then(|x| x.get(crate::debug_names::DROP)).and_then(|v| v.as_str()).map(str::to_string))
            })
            .collect();
        println!("COLD moved chest: {got:?}");
        let _ = fs::remove_dir_all(&base);
        assert_eq!(got, vec![(st_f, Some(fake))], "the trap goes into the chest where the build left it");
    }

    /// The report: the House of Skulltula promised "a Mirror Shield" for a trap that shows as a
    /// misspelled one. A weapon's or shield's name sits under its weapon actor, not its pickup, so
    /// the hint found no shown name and fell back to the real item's.
    #[test]
    fn a_hint_names_every_trap_look_the_way_its_get_shows_it() {
        let Some(root) = real() else { return };
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs("Mals/USen.Product.110.sarc.zs").unwrap()).unwrap();
        let m: Msbt = msbt::parse(&sarc::get(&es, POUCH_MSG).unwrap().data).unwrap();
        let mut seed: SeedFile = SeedFile::parse(&generate_data(&d, &Settings::default(), "shown", &GenOpts::default()).unwrap().seed_file.to_text()).unwrap();
        let looks: Vec<&str> = LOOKS.iter().copied().filter(|l| d.item(l).is_some_and(|i| i.tiers.is_empty() && i.actor.is_some())).collect();
        assert!(looks.contains(&"Mirror Shield") && looks.contains(&"Kokiri Sword") && looks.contains(&"Biggoron Sword"), "{looks:?}");
        for l in &looks {
            seed.cold.insert(format!("spot of {l}"), l.to_string());
        }
        let shown: BM<String, String> = shown_names(&mut rf, &d, &seed).unwrap();
        for l in &looks {
            let actor: String = d.item(l).and_then(|i| i.actor.clone()).unwrap();
            let id: String = fake::identity(&sarc::parse(&rf.read_zs(&pack_of(&actor)).unwrap()).unwrap(), &actor).unwrap();
            let real: String = msbt::to_markup(&m.text(&format!("{id}_Name")).unwrap_or_else(|_| panic!("{l}: no name under {id}")));
            let got: &String = shown.get(&format!("spot of {l}")).unwrap_or_else(|| panic!("{l} has no shown name"));
            if typo::old_name(&fake_name(&actor)).is_none() {
                assert_ne!(*got, real, "{l} is hinted with the real item's name");
            }
        }
        assert_eq!(fake::identity(&sarc::parse(&rf.read_zs(&pack_of("Item_Shield_Mirror")).unwrap()).unwrap(), "Item_Shield_Mirror").unwrap(), "Weapon_Shield_Mirror");
    }

    fn wide() -> Settings {
        let mut s: Settings = Settings::default();
        for (k, v) in [("shuffle_pots", "all"), ("shuffle_crates", "all"), ("shuffle_rocks", "all"), ("shuffle_grass", "all"), ("shuffle_freestanding_items", "all"), ("shuffle_skulltulas", "all"), ("shuffle_songs", "anywhere"), ("shuffle_dungeon_rewards", "anywhere")] {
            s.set(k, Value::s(v)).unwrap();
        }
        s.set(SETTING, Value::Bool(true)).unwrap();
        s
    }

    #[test]
    fn traps_are_off_until_asked_for_and_at_most_ten() {
        let d: Data = Data::load().unwrap();
        let sch = crate::settings::schema();
        let (on, count) = (sch.get(SETTING).unwrap(), sch.get(COUNT).unwrap());
        assert_eq!(on.default, Value::Bool(false));
        assert_eq!((count.default.clone(), count.min, count.max), (Value::Int(DEFAULT), 1, MAX));
        assert_eq!(MAX, 10);
        let plain: Settings = Settings::default();
        assert!(!plain.flag(SETTING).unwrap());
        assert!(traps(&generate_data(&d, &plain, "cold default", &super::tests::on()).unwrap()).is_empty());
        let mut s: Settings = wide();
        assert_eq!(traps(&generate_data(&d, &s, "cold ten", &super::tests::on()).unwrap()).len(), DEFAULT as usize);
        assert!(s.set(COUNT, Value::Int(MAX + 1)).is_err());
        assert!(s.set(COUNT, Value::Int(0)).is_err());
        s.set(COUNT, Value::Int(1)).unwrap();
        assert_eq!(traps(&generate_data(&d, &s, "cold one", &super::tests::on()).unwrap()).len(), 1);
    }

    /// A string with no value for the setting comes from a release that had no traps.
    #[test]
    fn a_settings_string_without_the_setting_has_no_traps() {
        let mut on: Settings = Settings::default();
        on.set(SETTING, Value::Bool(true)).unwrap();
        on.set(COUNT, Value::Int(4)).unwrap();
        let (a, b): (String, String) = (on.encode().unwrap(), Settings::default().encode().unwrap());
        assert_ne!(a, b);
        let back: Settings = Settings::decode(&a).unwrap().settings;
        assert!(back.flag(SETTING).unwrap());
        assert_eq!(back.int(COUNT).unwrap(), 4);
        assert!(!Settings::decode(&b).unwrap().settings.flag(SETTING).unwrap());
    }

    fn traps(g: &Generated) -> Vec<String> {
        g.seed_file.placements.iter().filter(|(_, i)| *i == TRAP).map(|(l, _)| l.clone()).collect()
    }

    fn on() -> GenOpts {
        GenOpts { extras: true, ..GenOpts::default() }
    }

    #[test]
    fn the_set_count_replaces_junk_at_spots_that_can_hold_it() {
        let d: Data = Data::load().unwrap();
        let s: Settings = wide();
        for n in 0..3 {
            let seed: String = format!("cold count {n}");
            let plain: Generated = generate_data(&d, &s, &seed, &GenOpts::default()).unwrap();
            let g: Generated = generate_data(&d, &s, &seed, &on()).unwrap();
            let at: Vec<String> = traps(&g);
            assert_eq!(at.len(), DEFAULT as usize, "{seed}");
            assert!(traps(&plain).is_empty());
            for l in &at {
                assert!(can_hold(&d, l), "{l}");
                let was: &str = plain.seed_file.placements.get(l).map(|x| x.as_str()).unwrap_or("");
                assert!(crate::slice::place_rules::junk(&d, was), "{l} held {was}");
            }
            for (l, i) in &g.seed_file.placements {
                if !at.contains(l) {
                    assert_eq!(plain.seed_file.placements.get(l), Some(i), "{l}");
                }
            }
        }
    }

    #[test]
    fn the_setting_and_its_count_decide_how_many() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = wide();
        s.set(COUNT, Value::Int(3)).unwrap();
        assert_eq!(traps(&generate_data(&d, &s, "cold three", &on()).unwrap()).len(), 3);
        s.set(SETTING, Value::Bool(false)).unwrap();
        assert!(traps(&generate_data(&d, &s, "cold off", &on()).unwrap()).is_empty());
    }

    #[test]
    fn excluded_locations_never_hold_one() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = wide();
        let plain: Generated = generate_data(&d, &s, "cold excluded", &on()).unwrap();
        let first: Vec<String> = traps(&plain);
        s.set("disabled_locations", Value::Set(first.clone())).unwrap();
        let g: Generated = generate_data(&d, &s, "cold excluded", &on()).unwrap();
        assert!(traps(&g).iter().all(|l| !first.contains(l)));
    }

    #[test]
    fn prepared_seeds_hold_no_trap_and_pass_the_count_checks() {
        let d: Data = crate::bombchu_bag::pool::with(Data::load().unwrap(), crate::bombchu_bag::Bag::None);
        let s: Settings = wide();
        for n in 0..3 {
            let g: Generated = generate_data(&d, &s, &format!("cold prepare {n}"), &on()).unwrap();
            let (out, ts): (SeedFile, Vec<Trap>) = prepare(&g.seed_file).unwrap();
            assert_eq!(ts.len(), DEFAULT as usize);
            assert!(out.placements.values().all(|i| i != TRAP));
            crate::slice::chest_targets::actors_for(&d, &out).unwrap();
            let fixed = crate::slice::tier_order::fixed_actors(&d, &out).unwrap();
            assert!(fixed.bad.is_empty(), "{:?}", fixed.bad);
            crate::slice::seed_packs::need(&d, &out, &fixed.assign).unwrap();
            crate::slice::skull_edit::drops_with(&d, &out, &fixed.assign).unwrap();
            for t in &ts {
                assert!(LOOKS.contains(&t.item.as_str()) || d.item(&t.item).is_some_and(|i| i.kind == "Song" || i.kind == "DungeonReward" || i.kind == keys::SMALL), "{}", t.item);
            }
        }
    }

    fn row(id: &str, cols: &[(&str, Node)]) -> Node {
        let mut r: Node = Node::Map(Vec::new());
        r.set(rows::ROW_ID, Node::Str(id.to_string()));
        for (k, v) in cols {
            r.set(k, v.clone());
        }
        r
    }

    fn s(x: &str) -> Node {
        Node::Str(x.to_string())
    }

    /// The rows as the game ships them: a trap that showed as one of these used to be a copy of it.
    fn shipped() -> Vec<Node> {
        vec![
            row(
                "Weapon_Range_SlingShot",
                &[("ActionGuideType", s("SlingShot")), ("AssignableItem", s("SlingShot")), ("BundleActorNum", Node::I32(1)), ("EquipmentPerformance", Node::I32(1)), ("IsAutoSaveAfterGet", Node::Bool(true)), ("PouchCategory", s("Bow")), ("PouchGetType", s("Large")), ("PouchSpecialDeal", s("None")), ("PouchTabCategory", s("Equipment")), ("ShootableActor", s("Work/Actor/Item_DekuSeed.engine__actor__ActorParam.gyml")), ("WeaponType", s("Bow"))],
            ),
            row(
                "Item_BombBag_Medium",
                &[("AfterExpansionMaxNum", Node::I32(30)), ("BundleActorNum", Node::I32(1)), ("ExpansionMaxNumActor", s("Work/Actor/Item_Bomb.engine__actor__ActorParam.gyml")), ("IsItemStockMaxIfGet", Node::Bool(true)), ("MaxNumGameData", s("Bomb")), ("PouchCategory", s("KeyItem")), ("PouchGetType", s("Large")), ("PouchSpecialDeal", s("None")), ("PouchTabCategory", s("KeyItem"))],
            ),
            row(
                "Item_Gauntlet_Silver",
                &[("AdultEquipment", s("Work/Actor/Armor_Adult_Gauntlet_Silver.engine__actor__ActorParam.gyml")), ("BundleActorNum", Node::I32(1)), ("ExpansionAvility", s("LiftGradeUP")), ("LiftableGrade", s("Middle")), ("PouchCategory", s("KeyItem")), ("PouchGetType", s("Large")), ("PouchSpecialDeal", s("Gauntlet")), ("PouchTabCategory", s("KeyItem"))],
            ),
            row("Item_Scale_Silver", &[("BundleActorNum", Node::I32(1)), ("DiveDepth", Node::F32(6.0)), ("ExpansionAvility", s("DiveDepthUP")), ("LiftableGrade", s("None")), ("PouchCategory", s("KeyItem")), ("PouchGetType", s("Large")), ("PouchSpecialDeal", s("None")), ("PouchTabCategory", s("KeyItem"))]),
            row("Item_Ocarina_Fairy", &[("BundleActorNum", Node::I32(1)), ("OcarinaTypeValue", Node::I32(1)), ("PouchCategory", s("KeyItem")), ("PouchGetType", s("Small")), ("PouchSpecialDeal", s("Ocarina")), ("PouchTabCategory", s("KeyItem"))]),
        ]
    }

    /// Players got bag and strength upgrades from traps, and a second Slingshot with no seeds.
    #[test]
    fn a_stand_in_row_is_a_plain_key_item_that_never_enters_the_pouch() {
        for look in shipped() {
            let id: String = rows::id(&look).unwrap().to_string();
            let name: String = fake_name(&id);
            let r: Node = inert(&look, &name);
            let Node::Map(m) = &r else { panic!("{id}") };
            let keys: Vec<&str> = m.iter().map(|e| e.0.as_str()).collect();
            assert_eq!(keys, ["BundleActorNum", "PouchCategory", "PouchGetType", "PouchSpecialDeal", "PouchTabCategory", "__RowId"], "{id}");
            assert_eq!(rows::id(&r), Some(name.as_str()));
            assert_eq!(r.get(rows::DEAL).and_then(|v| v.as_str()), Some(rows::QUIET_DEAL), "{id}");
            assert_eq!(r.get(CATEGORY).and_then(|v| v.as_str()), Some(PLAIN), "{id}");
            assert_eq!(r.get(TAB).and_then(|v| v.as_str()), Some(PLAIN), "{id}");
            assert_eq!(r.get("PouchGetType"), look.get("PouchGetType"), "{id}");
            for k in EFFECTS {
                assert!(r.get(k).is_none(), "{id} keeps {k}");
            }
        }
    }

    #[test]
    fn a_disarmed_row_keeps_how_it_is_shown_and_loses_what_it_does() {
        for look in shipped() {
            let id: String = rows::id(&look).unwrap().to_string();
            let mut r: Node = look.clone();
            r.set("BuyingPrice", Node::I32(120));
            disarm(&mut r);
            for k in EFFECTS {
                assert!(r.get(k).is_none(), "{id} keeps {k}");
            }
            for k in [rows::ROW_ID, CATEGORY, TAB, "PouchGetType", "BundleActorNum", "BuyingPrice"] {
                assert!(r.get(k).is_some(), "{id} lost {k}");
            }
            let deal: &str = r.get(rows::DEAL).and_then(|v| v.as_str()).unwrap();
            assert_eq!(deal, NO_DEAL, "{id}");
        }
        let mut quiet: Node = row("Obj_X", &[(rows::DEAL, s(rows::QUIET_DEAL))]);
        disarm(&mut quiet);
        assert_eq!(quiet.get(rows::DEAL).and_then(|v| v.as_str()), Some(rows::QUIET_DEAL));
    }

    /// A chest that holds an upgrade or ammo hands that out whatever is put inside it afterwards.
    #[test]
    fn a_trap_spot_only_ever_holds_a_rupee_in_place_of_the_trap() {
        let d: Data = Data::load().unwrap();
        for junk in ["Rupee (1)", "Rupees (5)", "Rupees (20)"] {
            assert_eq!(stand_in(Some(&junk.to_string())), junk);
        }
        for real in ["Bomb Bag", "Slingshot", "Progressive Hookshot", "Arrows (10)", "Bombs (5)", "Deku Seeds (30)", "Deku Shield", "Piece of Heart"] {
            assert!(d.item(real).is_some(), "{real}");
            assert_eq!(stand_in(Some(&real.to_string())), fake::RUPEE_ITEM, "{real}");
        }
        assert_eq!(stand_in(None), fake::RUPEE_ITEM);
        let s: Settings = wide();
        for n in 0..3 {
            let g: Generated = generate_data(&d, &s, &format!("cold stand {n}"), &on()).unwrap();
            let (out, ts): (SeedFile, Vec<Trap>) = prepare(&g.seed_file).unwrap();
            for t in &ts {
                let held: &str = out.placements.get(&t.loc).map(|x| x.as_str()).unwrap();
                assert!(held == t.look || crate::slice::silver::junk(held).is_some(), "{} holds {held} for a trap that shows as {}", t.loc, t.look);
                assert!(held != t.look || d.family(held).is_none(), "{} holds the upgrade {held}", t.loc);
            }
        }
    }

    #[test]
    fn the_spoiler_names_a_trap_and_a_hint_passes_it_off_as_junk() {
        assert_eq!(crate::spoiler::shown(TRAP), TRAP);
        assert_eq!(crate::spoiler::hinted(TRAP), "Rupee (1)");
    }

    #[test]
    fn a_seed_with_them_builds() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &wide(), "cold build", &on()).unwrap();
        let load: PB = std::env::temp_dir().join(format!("ootrr_cold_build_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let b: Built = crate::slice::edit::build_for(&g.seed_file, &root, &load, "cold", Host::Hookshot).unwrap();
        let actors: PB = b.root.join("romfs").join("Pack").join("Actor");
        assert!(actors.join(format!("{}.pack.zs", sensor::NAME)).is_file());
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let table: PB = POUCH_INFO.split('/').fold(b.root.join("romfs"), |a, s| a.join(s));
        let y: Byml = Byml::parse(&rf.zs.decompress(&fs::read(table).unwrap()).unwrap()).unwrap();
        let (_, ts): (SeedFile, Vec<Trap>) = prepare(&g.seed_file).unwrap();
        assert_eq!(ts.len(), DEFAULT as usize);
        for t in &ts {
            let r: &Node = rows::find(&y, &t.fake).unwrap_or_else(|| panic!("{} has no pouch row", t.fake));
            assert_eq!(r.get(rows::DEAL).and_then(|v| v.as_str()), Some(rows::QUIET_DEAL), "{}", t.fake);
            assert_eq!(r.get(CATEGORY).and_then(|v| v.as_str()), Some(PLAIN), "{}", t.fake);
            for k in EFFECTS {
                assert!(r.get(k).is_none(), "{} keeps {k}", t.fake);
            }
            for hand in t.trigger_names().iter().filter(|n| **n != t.fake) {
                if let Some(q) = rows::find(&y, hand) {
                    for k in EFFECTS {
                        assert!(q.get(k).is_none(), "{hand} keeps {k}");
                    }
                }
            }
            let pack: Vec<u8> = rf.zs.decompress(&fs::read(actors.join(format!("{}.pack.zs", t.fake))).unwrap()).unwrap();
            let es: Vec<Entry> = sarc::parse(&pack).unwrap();
            let own: Byml = Byml::parse(&sarc::get(&es, &pouch_file(&t.fake)).unwrap().data).unwrap();
            for (k, v) in fake::inert_params() {
                assert_eq!(own.root.get(k), Some(&v), "{} {k}", t.fake);
            }
        }
        for flow in trigger::PICKUPS {
            let path: PB = b.root.join("romfs").join("Event").join("EventFlow").join(format!("{flow}.bfevfl.zs"));
            let bf: Bf = Bf::parse(&rf.zs.decompress(&fs::read(path).unwrap()).unwrap()).unwrap();
            let f: &crate::bfevfl::Flow = bf.flows.iter().find(|f| f.name == flow).unwrap();
            assert!(trigger::asks_wait(f), "{flow} asks for the picked name in the frame it is set");
        }
        let _ = fs::remove_dir_all(&load);
    }

    fn untrapped(d: &Data, seed: &str) -> SeedFile {
        let mut s: Settings = wide();
        s.set(SETTING, Value::Bool(false)).unwrap();
        s.set("shuffle_chests", Value::s("all")).unwrap();
        s.set("shuffle_shops", Value::s("deals_4")).unwrap();
        generate_data(d, &s, seed, &on()).unwrap().seed_file
    }

    fn junk_spots(d: &Data, f: &SeedFile, want: fn(Place) -> bool) -> Vec<String> {
        let contested: &[String] = &crate::slice::skulls::shared().unwrap().contested;
        let ok = |l: &String, i: &String| crate::slice::place_rules::junk(d, i) && can_hold(d, l) && !crate::slice::silver::is_spot(l) && !contested.contains(l) && f.shops.get(l).is_none_or(|e| e.deal && e.item == *i) && d.cat.by_name(l).is_none_or(|c| c.kind != "gs" || c.conf != crate::catalog::Conf::Pool);
        f.placements.iter().filter(|(l, i)| ok(l, i) && place_of(d, f, l).is_ok_and(want)).map(|(l, _)| l.clone()).collect()
    }

    fn set_trap(f: &mut SeedFile, l: &str) {
        f.placements.insert(l.to_string(), TRAP.to_string());
        if let Some(e) = f.shops.get_mut(l) {
            e.item = TRAP.to_string();
        }
    }

    fn built(f: &SeedFile, root: &P, tag: &str) -> (PB, PB) {
        let load: PB = std::env::temp_dir().join(format!("ootrr_cold_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let b: Built = crate::slice::edit::build_for(f, root, &load, tag, Host::Hookshot).unwrap();
        (b.root.join("romfs"), load)
    }

    fn anim_names(n: &Node) -> Vec<String> {
        n.get(crate::soul_model::ANIM_LIST).and_then(Node::as_arr).unwrap_or(&[]).iter().filter_map(|a| a.get(crate::soul_model::PROJECT_ROW)?.as_str()).map(str::to_string).collect()
    }

    fn pool_and_chain(es: &[Entry], name: &str) -> (crate::pickup_pack::closure::Pool, crate::pickup_pack::closure::Chain) {
        let mut p: crate::pickup_pack::closure::Pool = crate::pickup_pack::closure::Pool::default();
        p.add_pack(es).unwrap();
        let c: crate::pickup_pack::closure::Chain = crate::pickup_pack::closure::chain(&p, name).unwrap();
        (p, c)
    }

    fn pack_anims(es: &[Entry], name: &str) -> Vec<String> {
        let (p, c): (crate::pickup_pack::closure::Pool, crate::pickup_pack::closure::Chain) = pool_and_chain(es, name);
        let Some(f) = c.comps.get(crate::soul_model::ANIM_REF).and_then(|v| crate::pickup_pack::closure::norm(v)) else { return Vec::new() };
        let l: Option<Node> = crate::pickup_pack::kit::inherited(&p, &f, crate::soul_model::ANIM_LIST).unwrap();
        l.map(|l| anim_names(&Node::Map(vec![(crate::soul_model::ANIM_LIST.to_string(), l)]))).unwrap_or_default()
    }

    #[test]
    fn feat_world_ice_traps_spin_backward_while_real_items_and_shelves_do_not() {
        use crate::soul_model::{pose_file, COMMON_ANIM};
        use spin::COLD_ANIM;
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut f: SeedFile = untrapped(&d, "cold spin");
        let mut ground: Vec<String> = junk_spots(&d, &f, |p| p == Place::Ground);
        for look in LOOKS.iter().filter(|l| d.item(l).is_some_and(|i| i.tiers.is_empty()) && fits(&d, Place::Ground, "", l, "", false)) {
            let at: Option<String> = f.placements.iter().find(|(l, i)| i.as_str() == *look && matches!(place_of(&d, &f, l), Ok(Place::Chest | Place::Holder))).map(|(l, _)| l.clone());
            if let (Some(at), Some(to)) = (at, ground.pop()) {
                let junk: String = f.placements.insert(to, look.to_string()).unwrap();
                f.placements.insert(at, junk);
            }
        }
        for (want, n) in [((|p| p == Place::Ground) as fn(Place) -> bool, 12), (|p| p == Place::Holder, 12), (|p| p == Place::Skull, 12), (|p| matches!(p, Place::Shop(_)), 3), (|p| p == Place::Chest, 3)] {
            for l in junk_spots(&d, &f, want).iter().take(n) {
                set_trap(&mut f, l);
            }
        }
        let fire: String = crate::pickup_pack::kit::hang_of(crate::pickup_pack::DONOR);
        let mut ts: Vec<Trap> = Vec::new();
        for n in 0..40 {
            f.seed = format!("cold spin {n}");
            ts = prepare(&f).unwrap().1;
            if ts.iter().any(|t| t.kit == fire) {
                break;
            }
        }
        assert!(ts.iter().any(|t| t.kit == fire && t.look == "Fire Arrows"), "no Gold Skulltula trap looks like Fire Arrows");
        for p in [Place::Ground, Place::Holder, Place::Skull, Place::Chest] {
            assert!(ts.iter().any(|t| t.place == p), "no trap at a {p:?}");
        }

        let (out, load): (PB, PB) = built(&f, &root, "spin");
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(out.join(TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let info: Byml = Byml::parse(&rf.zs.decompress(&fs::read(out.join(ACTOR_INFO)).unwrap()).unwrap()).unwrap();

        let common_z: Vec<u8> = rf.read(&pose_file(COMMON_ANIM)).unwrap();
        assert!(out.join(pose_file(COLD_ANIM)).is_file(), "the backward spin is not in the mod");
        let cold_z: Vec<u8> = fs::read(out.join(pose_file(COLD_ANIM))).unwrap();
        assert!(zs::dict_of(&common_z).is_some());
        assert_eq!(zs::dict_of(&cold_z), zs::dict_of(&common_z));
        let common: Vec<u8> = rf.zs.decompress(&common_z).unwrap();
        assert!(rf.zs.decompress(&cold_z).unwrap() == spin::reversed(&common).unwrap());
        assert!(rst.get(&pose_file(COLD_ANIM)).is_some());
        assert_eq!(rst.get(&pose_file(COLD_ANIM)), rst.get(&pose_file(COMMON_ANIM)));

        let mut packs: BM<String, Vec<Entry>> = BM::new();
        for e in fs::read_dir(out.join("Pack").join("Actor")).unwrap() {
            let p: PB = e.unwrap().path();
            let name: String = p.file_name().unwrap().to_string_lossy().trim_end_matches(".pack.zs").to_string();
            packs.insert(name, sarc::parse(&rf.zs.decompress(&fs::read(&p).unwrap()).unwrap()).unwrap());
        }
        let donor: Vec<(String, usize)> = sarc::parse(&rf.read_zs(&pack_of(crate::pickup_pack::DONOR)).unwrap()).unwrap().iter().map(|e| (e.name.clone(), e.data.len())).collect();
        assert!(sizes::overhead(&rst, &donor, &crate::pickup_pack::model::anim_file("X")).is_some_and(|n| n > 0));
        let mut turned: Vec<String> = Vec::new();
        let mut posed: usize = 0;
        for t in &ts {
            let n: String = match t.place {
                Place::Ground | Place::Holder => ground::name_for(&t.fake),
                Place::Skull => t.kit.clone(),
                _ => continue,
            };
            let es: &Vec<Entry> = &packs[&n];
            let (p, c): (crate::pickup_pack::closure::Pool, crate::pickup_pack::closure::Chain) = pool_and_chain(es, &n);
            let own: String = crate::pickup_pack::model::anim_file(&n);
            assert_eq!(c.comps[crate::soul_model::ANIM_REF], format!("?{own}"), "{n}");
            let names: Vec<String> = pack_anims(es, &n);
            assert!(names.iter().any(|a| a == COLD_ANIM) && !names.iter().any(|a| a == COMMON_ANIM), "{n} loads {names:?}");
            assert_eq!(anim_names(rows::find(&info, &n).unwrap()), names, "{n}");
            let item: Vec<String> = pack_anims(&sarc::parse(&rf.read_zs(&pack_of(&t.actor)).unwrap()).unwrap(), &t.actor);
            if item.iter().any(|a| a == COMMON_ANIM) {
                let want: Vec<String> = item.iter().map(|a| if a == COMMON_ANIM { COLD_ANIM.to_string() } else { a.clone() }).collect();
                assert_eq!(names, want, "{n}");
                posed += usize::from(want.len() > 1);
            }
            let play: String = crate::pickup_pack::closure::norm(&c.comps[crate::pickup_pack::actor::AS_INFO_REF]).unwrap();
            let auto: Option<Node> = crate::pickup_pack::kit::inherited(&p, &play, crate::pickup_pack::actor::AUTO_PLAY).unwrap();
            assert_eq!(auto, Some(s(crate::pickup_pack::actor::SPIN)), "{n}");
            assert_eq!(c.comps.get(crate::soul_model::AS_REF).map(|v| v.as_str()), Some("?AS/Item_Common.root.asb"), "{n}");
            let shared: Vec<(String, usize)> = es.iter().filter(|e| !e.name.contains(&n)).map(|e| (e.name.clone(), e.data.len())).collect();
            for e in es {
                let size: u64 = u64::from(rst.get(&e.name).unwrap_or_else(|| panic!("{n}: {} has no size table entry", e.name)));
                let over: u64 = if e.name.contains(&n) { sizes::overhead(&rst, &shared, &e.name).or_else(|| sizes::overhead(&rst, &donor, &e.name)).unwrap_or(0) } else { 0 };
                assert!(size >= e.data.len() as u64 + over, "{n}: {} has {size} for {} + {over}", e.name, e.data.len());
                assert!(e.name == own || !e.data.windows(COLD_ANIM.len()).any(|w| w == COLD_ANIM.as_bytes()), "{n}: {} is shared and was edited", e.name);
            }
            assert!(rst.get(&pack_of(&n)).unwrap() >= sizes::pack_size(sarc::write(es).unwrap().len()).unwrap(), "{n}");
            turned.push(n);
        }
        assert!(turned.contains(&fire));
        assert!(posed > 0, "no trap look has a pose of its own");

        for (n, es) in packs.iter().filter(|(n, _)| !turned.contains(n)) {
            assert!(!es.iter().any(|e| e.data.windows(COLD_ANIM.len()).any(|w| w == COLD_ANIM.as_bytes())), "{n} is no world trap and spins backward");
        }
        for r in info.root.as_arr().unwrap() {
            let n: &str = rows::id(r).unwrap();
            assert_eq!(anim_names(r).iter().any(|a| a == COLD_ANIM), turned.iter().any(|t| t == n), "{n}");
        }
        let (mut reals, mut shelves): (usize, usize) = (0, 0);
        for t in &ts {
            let n: String = match t.place {
                Place::Shop(p) => crate::shelf::shelf_name(&t.actor, p as i32),
                Place::Ground | Place::Holder => crate::slice::key_spots::resolve(&d, &t.look, d.item(&t.look).is_some_and(|i| !i.tiers.is_empty()).then_some(t.actor.as_str())).unwrap().pack,
                _ => continue,
            };
            let Some(es) = packs.get(&n) else {
                assert!(!matches!(t.place, Place::Shop(_)), "{n} was not built");
                continue;
            };
            assert!(pack_anims(es, &n).iter().any(|a| a == COMMON_ANIM), "{n}");
            assert!(anim_names(rows::find(&info, &n).unwrap()).iter().any(|a| a == COMMON_ANIM), "{n}");
            if matches!(t.place, Place::Shop(_)) {
                shelves += 1;
            } else {
                reals += 1;
            }
        }
        assert!(reals > 0, "no trap shares its look with a real pickup");
        assert!(shelves > 0, "no trap on a shelf");
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_a_seed_with_ice_traps_only_in_chests_has_no_backward_spin() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let mut f: SeedFile = untrapped(&d, "cold chests");
        for l in junk_spots(&d, &f, |p| p == Place::Chest).iter().take(3) {
            set_trap(&mut f, l);
        }
        assert_eq!(prepare(&f).unwrap().1.len(), 3);
        let (out, load): (PB, PB) = built(&f, &root, "chests");
        assert!(out.join(pack_of(sensor::NAME)).is_file());
        assert!(!out.join(crate::soul_model::pose_file(spin::COLD_ANIM)).exists());
        let _ = fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_a_default_seed_has_no_backward_spin() {
        let Some(root) = real() else {
            return;
        };
        let d: Data = Data::load().unwrap();
        let f: SeedFile = generate_data(&d, &Settings::default(), "cold default", &on()).unwrap().seed_file;
        let (out, load): (PB, PB) = built(&f, &root, "default");
        assert!(out.join(TABLE_PATH).is_file());
        assert!(!out.join(crate::soul_model::pose_file(spin::COLD_ANIM)).exists());
        let _ = fs::remove_dir_all(&load);
    }
}
