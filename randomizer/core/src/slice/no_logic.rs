//! No Logic (logic_rules = no_logic).
//!
//! The fill runs on a world whose every location, exit and event rule reads True, so any item
//! may land anywhere the placement rules allow (dungeon items stay in their dungeons, shops keep
//! their categories, upgrade tiers stay in order). Nothing checks that the seed can be beaten.
//!
//! The optional lockout guard (GUARD) rerolls a fill that put an item behind itself under the
//! real glitchless logic: the Song of Storms in a Song of Storms grotto, the third Strength
//! upgrade behind a silver boulder, Epona's Song at a cow that needs Epona's Song, and so on.

use crate::error::{Error as E, Res};
use crate::slice::data::Data;
use crate::slice::support::Plan;
use crate::logic_json::Json;
use crate::logic_items::ItemId;
use crate::search::Search;
use crate::settings::Settings;
use crate::world::{LocId, Placement, World};

pub const SETTING: &str = "logic_rules";
pub const ON: &str = "no_logic";
/// The logic override key that turns every rule of the world True (see crate::slice::logic::spec).
pub const LOGIC_KEY: &str = "ootrr_no_logic";

pub const GUARD: &str = "no_logic_lockout_guard";
pub const GUARD_NUM: u16 = 230;

pub const NOTE: &str = "No Logic: items are placed with no logic check. The seed may be impossible to beat without glitches, or at all.";
pub const GUARD_NOTE: &str = "Ensure no locked-out items: a fill that puts an item behind itself (the Song of Storms in a Song of Storms grotto, the last Strength upgrade behind a silver boulder, Epona's Song at a cow that needs it) is thrown away and rolled again.";

pub fn read(s: &Settings, bad: &mut Vec<String>) -> bool {
    match s.text(SETTING) {
        Ok(v) => v == ON,
        Err(e) => {
            bad.push(e.to_string());
            false
        }
    }
}

/// Whether the logic overrides ask for the No Logic world.
pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, _)| *k == LOGIC_KEY)
}

/// Every rule of the world's regions becomes True: location, exit and event rules alike. Takes
/// region lists (a world file) and single regions (the shims) alike.
pub fn open_all(regions: &mut [Json]) {
    for r in regions.iter_mut() {
        open_one(r);
    }
}

fn open_one(j: &mut Json) {
    match j {
        Json::Arr(v) => open_all(v),
        Json::Obj(fields) => {
            for (k, v) in fields.iter_mut() {
                if !matches!(k.as_str(), "locations" | "exits" | "events") {
                    continue;
                }
                if let Json::Obj(rules) = v {
                    for (_, rule) in rules.iter_mut() {
                        *rule = Json::Str("True".to_string());
                    }
                }
            }
        }
        _ => {}
    }
}

/// How many fills the lockout guard throws away before it gives up.
pub const GUARD_TRIES: u32 = 20;

/// The world the seed would have under the real logic: the same settings, shop layout, starting
/// items and entrances as the No Logic world `p` was filled on, with the rules left as they are.
pub fn real_world(d: &Data, p: &Plan, lay: Option<&crate::shops::Layout>, seed: &str, enemies: &[crate::enemy_rando::swap_plando::Entry], gates: Option<&crate::entr::Layout>, spawn: Option<&crate::spawn::Roll>) -> Res<World> {
    let real_plan: Plan = Plan { no_logic: false, ..p.clone() };
    let (mut w, _): (World, Vec<crate::enemy_rando::plan::Pick>) = crate::slice::generate::world_for(d, &real_plan, lay, seed, enemies)?;
    crate::slice::starts::add(d, p, &mut w, seed)?;
    if let Some(g) = gates {
        crate::entr::restore(&mut w, &g.to_map())?;
    }
    if let Some(r) = spawn {
        crate::spawn::logic::apply(&mut w, r)?;
    }
    Ok(w)
}

/// Judges spots of a No Logic fill (made on the No Logic world `w`) by the real logic.
pub struct Judge<'a> {
    w: &'a World,
    real: &'a World,
    /// The real twin of each No Logic location and item.
    loc: Vec<Option<LocId>>,
    item: Vec<Option<ItemId>>,
    /// Every item of the seed in hand, not yet settled.
    all: Search<'a>,
    /// The same, settled: what can be reached at all.
    whole: Search<'a>,
}

impl<'a> Judge<'a> {
    /// The item multiset of a fill never changes when items swap places, so one Judge serves
    /// every fill of a seed.
    pub fn new(w: &'a World, real: &'a World, got: &Placement) -> Judge<'a> {
        let loc: Vec<Option<LocId>> = w.locs.iter().map(|l| real.loc(&l.name)).collect();
        let item: Vec<Option<ItemId>> = w.items.names.iter().map(|n| real.item(n)).collect();
        let mut all: Search<'a> = Search::new(real);
        for l in &w.real {
            if let Some(i) = got.get(*l).and_then(|i| item[i]) {
                all.add(i, 1);
            }
        }
        let mut whole: Search<'a> = all.clone();
        whole.settle(&Placement::new(real.locs.len()), true);
        Judge { w, real, loc, item, all, whole }
    }

    /// Whether `it` at `l` (No Logic ids) is out of reach without that copy of itself. A spot
    /// out of reach even with everything is not a lockout of its own item.
    pub fn locked(&self, l: LocId, it: ItemId) -> bool {
        let (Some(rl), Some(ri)) = (self.loc[l], self.item[it]) else {
            return false;
        };
        if !self.real.items.adv[ri] || !self.whole.loc_access(rl) {
            return false;
        }
        let mut s: Search = self.all.clone();
        s.remove(ri);
        s.settle(&Placement::new(self.real.locs.len()), true);
        !s.loc_access(rl)
    }

    pub fn bad(&self, got: &Placement, free: &[LocId]) -> Vec<LocId> {
        free.iter().copied().filter(|l| got.get(*l).is_some_and(|i| self.locked(*l, i))).collect()
    }

    pub fn names(&self, got: &Placement, spots: &[LocId]) -> Vec<(String, String)> {
        spots.iter().filter_map(|l| got.get(*l).map(|i| (self.w.locs[*l].name.clone(), self.w.items.names[i].clone()))).collect()
    }

    /// Moves each locked item to another shuffled spot by swapping with the item there, when
    /// both may stand in the other's spot (`ok`) and neither ends up locked. Returns the spots
    /// still locked.
    pub fn repair(&self, got: &mut Placement, free: &[LocId], ok: &dyn Fn(ItemId, LocId) -> bool, rng: &mut crate::rng::Rng) -> Vec<LocId> {
        let mut bad: Vec<LocId> = self.bad(got, free);
        for _ in 0..4 {
            if bad.is_empty() {
                break;
            }
            for l in bad.clone() {
                let Some(x) = got.get(l) else {
                    continue;
                };
                if !self.locked(l, x) {
                    continue;
                }
                let mut other: Vec<LocId> = free.iter().copied().filter(|m| *m != l).collect();
                rng.shuffle(&mut other);
                for m in other {
                    let y: Option<ItemId> = got.get(m);
                    if !ok(x, m) || y.is_some_and(|y| !ok(y, l)) || self.locked(m, x) || y.is_some_and(|y| self.locked(l, y)) {
                        continue;
                    }
                    got.item[l] = y;
                    got.item[m] = Some(x);
                    break;
                }
            }
            bad = self.bad(got, free);
        }
        bad
    }
}

/// The items of a placement that sit behind themselves under the logic of `w`: with every
/// other item of `pool` in hand (one copy of this one less), the spot holding it is still out of
/// reach. Returns (location, item) names.
pub fn locked_out(w: &World, place: &Placement, pool: &[ItemId], spots: &[LocId]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut all: Search = Search::new(w);
    all.add_all(pool);
    let empty: Placement = Placement::new(w.locs.len());
    let mut whole: Search = all.clone();
    whole.settle(&empty, true);
    for l in spots {
        let Some(it) = place.get(*l) else {
            continue;
        };
        // A spot out of reach even with everything is not a lockout of its own item.
        if !w.items.adv[it] || !whole.loc_access(*l) {
            continue;
        }
        let mut s: Search = all.clone();
        s.remove(it);
        s.settle(&empty, true);
        if !s.loc_access(*l) {
            out.push((w.locs[*l].name.clone(), w.items.names[it].clone()));
        }
    }
    out
}

pub fn locked_text(v: &[(String, String)]) -> String {
    let parts: Vec<String> = v.iter().take(3).map(|(l, i)| format!("{i} at {l}")).collect();
    let more: String = if v.len() > 3 { format!(" and {} more", v.len() - 3) } else { String::new() };
    format!("{}{more}", parts.join(", "))
}

pub fn guard_failed(tries: u32, last: &[(String, String)]) -> E {
    E::Msg(format!(
        "no fill in {tries} tries kept every item out from behind itself (last try: {}); try another seed text or turn off Ensure no locked-out items",
        locked_text(last)
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::slice::logic::world_with;
    use crate::search::explore;
    use crate::settings::Value;
    use crate::slice::fill::vanilla_place;
    use crate::slice::generate::{generate_data, GenOpts, Generated};

    fn preset() -> Settings {
        let p = crate::settings::presets::builtin().unwrap().into_iter().find(|p| p.id == "no_logic").unwrap();
        p.apply(&Settings::default()).unwrap()
    }

    /// The real world and the placement a generated seed has under it.
    fn real_of(d: &Data, g: &Generated) -> (World, Placement) {
        let s: Settings = g.seed_file.settings().unwrap().settings;
        let p: Plan = crate::slice::support::plan(&s).unwrap();
        let mut w: World = world_with(d, &p.logic().into_iter().filter(|(k, _)| *k != LOGIC_KEY).collect::<Vec<_>>()).unwrap();
        crate::slice::starts::add(d, &p, &mut w, &g.seed_file.seed).unwrap();
        let mut place: Placement = vanilla_place(&w, d).unwrap();
        for (loc, item) in &g.seed_file.placements {
            if let (Some(l), Some(i)) = (w.loc(loc), w.item(item)) {
                place.put(l, i);
            }
        }
        (w, place)
    }

    pub(crate) fn shut<'a>(w: &'a World, p: &Placement) -> Vec<&'a str> {
        let bare: Search = explore(w, p, &[]);
        w.real.iter().filter(|l| !bare.loc_access(**l)).map(|l| w.locs[*l].name.as_str()).collect()
    }

    #[test]
    fn every_rule_of_the_no_logic_world_is_open() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[(LOGIC_KEY, "true")]).unwrap();
        // Nothing is found on the way that opens anything: only the goal's own item (the
        // Triforce at Ganon) comes from the placement.
        let s: Search = explore(&w, &vanilla_place(&w, &d).unwrap(), &[]);
        assert!(s.won(), "the goal is not reached");
        let shut: Vec<&str> = shut(&w, &Placement::new(w.locs.len()));
        assert!(shut.is_empty(), "{} spots still shut, e.g. {:?}", shut.len(), &shut[..shut.len().min(5)]);
    }

    #[test]
    fn the_preset_turns_no_logic_and_the_guard_on_and_keeps_the_fortress() {
        let s: Settings = preset();
        assert_eq!(s.text(SETTING).unwrap(), ON);
        assert!(s.flag(GUARD).unwrap());
        assert_eq!(s.text("gerudo_fortress").unwrap(), "normal");
        let p: Plan = crate::slice::support::plan(&s).unwrap();
        assert!(p.no_logic && p.lockout_guard);
        assert!(p.logic().iter().any(|(k, _)| *k == LOGIC_KEY));
        assert!(p.notes.iter().any(|n| n == NOTE) && p.notes.iter().any(|n| n == GUARD_NOTE));
    }

    #[test]
    fn the_guard_is_off_without_no_logic() {
        let mut s: Settings = Settings::default();
        s.set(GUARD, Value::Bool(true)).unwrap();
        let s: Settings = s.finish().unwrap();
        let p: Plan = crate::slice::support::plan(&s).unwrap();
        assert!(!p.no_logic && !p.lockout_guard);
        assert!(!p.logic().iter().any(|(k, _)| *k == LOGIC_KEY));
    }

    #[test]
    fn guarded_no_logic_seeds_never_lock_an_item_behind_itself() {
        let d: Data = Data::load().unwrap();
        let s: Settings = preset();
        for n in 0..4 {
            let g: Generated = generate_data(&d, &s, &format!("no logic {n}"), &GenOpts::default()).unwrap();
            let (w, place): (World, Placement) = real_of(&d, &g);
            let spots: Vec<LocId> = g.seed_file.placements.keys().filter_map(|k| w.loc(k)).collect();
            let pool: Vec<ItemId> = w.real.iter().filter_map(|l| place.get(*l)).collect();
            let bad: Vec<(String, String)> = locked_out(&w, &place, &pool, &spots);
            assert!(bad.is_empty(), "seed {n}: {}", locked_text(&bad));
        }
    }

    #[test]
    fn unguarded_no_logic_seeds_leave_the_logic_behind() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = preset();
        s.set(GUARD, Value::Bool(false)).unwrap();
        let s: Settings = s.finish().unwrap();
        let mut broken: usize = 0;
        for n in 0..4 {
            let g: Generated = generate_data(&d, &s, &format!("free {n}"), &GenOpts::default()).unwrap();
            let (w, place): (World, Placement) = real_of(&d, &g);
            if !explore(&w, &place, &[]).won() {
                broken += 1;
            }
        }
        assert!(broken > 0, "every No Logic seed was beatable glitchless, the fill still follows the logic");
    }

    #[test]
    fn a_song_of_storms_grotto_holding_the_song_is_a_lockout() {
        let d: Data = Data::load().unwrap();
        let w: World = world_with(&d, &[]).unwrap();
        let mut place: Placement = vanilla_place(&w, &d).unwrap();
        let pool: Vec<ItemId> = w.real.iter().filter_map(|l| place.get(*l)).collect();
        let storms: ItemId = w.item("Song of Storms").unwrap();
        // A spot that needs the Song of Storms: any spot reachable with everything but not without it.
        let mut all: Search = Search::new(&w);
        all.add_all(&pool);
        let mut without: Search = all.clone();
        all.settle(&Placement::new(w.locs.len()), true);
        while without.cnt[storms] > 0 {
            without.remove(storms);
        }
        without.settle(&Placement::new(w.locs.len()), true);
        let spot: LocId = *w.real.iter().find(|l| all.loc_access(**l) && !without.loc_access(**l)).expect("no spot needs the Song of Storms");
        let was: Option<ItemId> = place.get(spot);
        let home: LocId = *w.real.iter().find(|l| place.get(**l) == Some(storms)).unwrap();
        place.put(spot, storms);
        if let Some(x) = was {
            place.put(home, x);
        }
        let bad: Vec<(String, String)> = locked_out(&w, &place, &pool, &[spot]);
        assert_eq!(bad, vec![(w.locs[spot].name.clone(), "Song of Storms".to_string())]);
    }
}
