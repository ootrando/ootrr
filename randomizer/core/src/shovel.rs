pub mod chest;
pub mod content;
pub mod holes;
pub mod logic;

use crate::error::{Error, Res};
use crate::logic_items::ItemId;
use crate::settings::Settings;
use crate::slice::data::Data;
use crate::slice::support::{Mode, Plan};
use crate::world::{LocId, Placement, World};

pub const SETTING: &str = "shuffle_shovel";
pub const ITEM: &str = "Shovel";
pub const FLAG: &str = "OOTRR.Shovel";
pub const NOTE: &str = "A Shovel is shuffled into the items and is only found in a chest. Until it is found, every grotto entrance in the overworld is hidden and cannot be entered, and the logic needs the Shovel for every check inside a grotto. Once it is found the grottos are back and need what they needed before. The graves in the Graveyard are not grottos and are not changed. Untested in the game.";
pub const GIVES: &str = "Rupees (5)";
pub const NO_JUNK: &str = "shuffle_shovel: no Rupees (5) is left in the item pool to make room for the Shovel";
pub const NEEDS_CHESTS: &str = "shuffle_shovel needs shuffle_chests on, because the Shovel can only be found in a chest";

pub fn mode(s: &Settings, chests: Mode, bad: &mut Vec<String>) -> bool {
    let on: bool = s.flag(SETTING).unwrap_or_else(|e| {
        bad.push(e.to_string());
        false
    });
    if on && chests == Mode::Off {
        bad.push(NEEDS_CHESTS.to_string());
    }
    on
}

pub fn pool(w: &World, free: &[LocId], base: &mut Placement) -> Res<Vec<String>> {
    logic::sets()?;
    let it: ItemId = w.item(ITEM).ok_or_else(|| Error::Msg(format!("shovel: {ITEM} is not a logic item")))?;
    let spot: Option<LocId> = free.iter().copied().find(|l| {
        let n: &str = &w.locs[*l].name;
        !crate::flow_extra::trade::is(n) && !crate::slice::silver::is_spot(n) && base.get(*l).is_some_and(|i| w.items.names[i] == GIVES)
    });
    let Some(spot) = spot else {
        return Err(Error::Format(NO_JUNK));
    };
    let gave: String = base.get(spot).map(|i| w.items.names[i].clone()).unwrap_or_default();
    base.put(spot, it);
    Ok(vec![format!("Shovel: one {gave} in the item pool became the {ITEM}.")])
}

pub fn at(d: &Data, w: &World, p: &Plan, it: ItemId, l: LocId) -> Option<bool> {
    if !p.shovel || w.items.names[it] != ITEM {
        return None;
    }
    let name: &str = &w.locs[l].name;
    let Ok((regions, inside)) = logic::sets() else {
        return Some(false);
    };
    if regions.contains(&w.regions[w.locs[l].region].name) || inside.contains(name) {
        return Some(false);
    }
    Some(crate::slice::silver::chest_ok(d, name))
}

pub fn fit_actors(item: &str, want: usize, acts: &mut Vec<String>) {
    if item == GIVES && acts.len() == want + 1 {
        acts.truncate(want);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as BM, BTreeSet as BS};

    use super::*;
    use crate::open_world::trade_shuffle::JUNK;
    use crate::settings::Value;
    use crate::slice::generate::{generate_data, prepare, GenOpts, Generated, Prep};
    use crate::slice::logic::world_with;
    use crate::slice::support::plan;

    const SEEDS: usize = 10;

    fn with(on: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(on)).unwrap();
        s
    }

    fn both() -> Settings {
        let mut s: Settings = with(true);
        s.set(crate::slice::silver::SETTING, Value::Bool(true)).unwrap();
        s
    }

    fn counts(w: &World, b: &Placement) -> BM<String, i64> {
        let mut out: BM<String, i64> = BM::new();
        for l in 0..w.locs.len() {
            if let Some(i) = b.get(l) {
                *out.entry(w.items.names[i].clone()).or_insert(0) += 1;
            }
        }
        out
    }

    fn grotto(w: &World, l: LocId) -> bool {
        let (regs, locs): &(BS<String>, BS<String>) = logic::sets().unwrap();
        regs.contains(&w.regions[w.locs[l].region].name) || locs.contains(&w.locs[l].name)
    }

    fn shovel_at(g: &Generated) -> Vec<String> {
        g.seed_file.placements.iter().filter(|(_, i)| i.as_str() == ITEM).map(|(l, _)| l.clone()).collect()
    }

    #[test]
    fn the_base_pool_trades_one_rupees_5_for_one_shovel_and_keeps_every_other_count() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let seed: String = format!("shovel pool {n}");
            let on: Prep = prepare(&d, &with(true), &seed, &[]).unwrap();
            let off: Prep = prepare(&d, &with(false), &seed, &[]).unwrap();
            let a: BM<String, i64> = counts(&on.w, &on.base);
            let b: BM<String, i64> = counts(&off.w, &off.base);
            assert_eq!(a.get(ITEM).copied().unwrap_or(0), 1, "{seed}");
            assert_eq!(b.get(ITEM).copied().unwrap_or(0), 0, "{seed}");
            assert_eq!(a.get(GIVES).copied().unwrap_or(0), b.get(GIVES).copied().unwrap_or(0) - 1, "{seed}");
            let names: BS<String> = a.keys().chain(b.keys()).cloned().collect();
            for k in names {
                if k == ITEM || k == GIVES {
                    continue;
                }
                let x: i64 = a.get(&k).copied().unwrap_or(0);
                let y: i64 = b.get(&k).copied().unwrap_or(0);
                assert_eq!(x, y, "{seed} {k}");
            }
        }
    }

    fn in_a_chest(k: usize) {
        let d: Data = Data::load().unwrap();
        for n in k * SEEDS..(k + 1) * SEEDS {
            let seed: String = format!("shovel chest {n}");
            let g: Generated = generate_data(&d, &with(true), &seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{seed}: {e}"));
            let at: Vec<String> = shovel_at(&g);
            assert_eq!(at.len(), 1, "{seed} {at:?}");
            assert!(crate::slice::silver::chest_ok(&d, &at[0]), "{seed} {}", at[0]);
        }
    }

    parts!(
        in_a_chest,
        the_shovel_is_always_in_a_chest_the_writer_can_route_part_0 = 0,
        the_shovel_is_always_in_a_chest_the_writer_can_route_part_1 = 1,
        the_shovel_is_always_in_a_chest_the_writer_can_route_part_2 = 2,
        the_shovel_is_always_in_a_chest_the_writer_can_route_part_3 = 3,
    );

    fn outside(k: usize) {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with(true)).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        for n in k * SEEDS..(k + 1) * SEEDS {
            let seed: String = format!("shovel outside {n}");
            let g: Generated = generate_data(&d, &with(true), &seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{seed}: {e}"));
            let at: Vec<String> = shovel_at(&g);
            assert_eq!(at.len(), 1, "{seed} {at:?}");
            assert!(!grotto(&w, w.loc(&at[0]).unwrap()), "{seed} {}", at[0]);
        }
    }

    parts!(
        outside,
        the_shovel_is_never_inside_a_grotto_part_0 = 0,
        the_shovel_is_never_inside_a_grotto_part_1 = 1,
        the_shovel_is_never_inside_a_grotto_part_2 = 2,
        the_shovel_is_never_inside_a_grotto_part_3 = 3,
    );

    #[test]
    fn at_refuses_the_shovel_in_grottos_takes_it_in_a_plain_chest_and_ignores_other_items() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with(true)).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let sh: ItemId = w.item(ITEM).unwrap();
        let (regs, locs): &(BS<String>, BS<String>) = logic::sets().unwrap();
        assert_eq!(regs.len(), 34);
        assert_eq!(locs.len(), 10);
        let inner: Vec<LocId> = (0..w.locs.len()).filter(|l| regs.contains(&w.regions[w.locs[*l].region].name)).collect();
        let chests: usize = inner.iter().filter(|l| d.cat.by_name(&w.locs[**l].name).is_some_and(|c| c.kind == "chest")).count();
        assert!(chests > 0);
        for l in &inner {
            assert_eq!(at(&d, &w, &p, sh, *l), Some(false), "{}", w.locs[*l].name);
        }
        let outer: Vec<LocId> = locs.iter().map(|n| w.loc(n).unwrap()).collect();
        for l in &outer {
            assert_eq!(at(&d, &w, &p, sh, *l), Some(false), "{}", w.locs[*l].name);
        }
        let mido: LocId = w.loc("KF Midos Top Left Chest").unwrap();
        assert_eq!(at(&d, &w, &p, sh, mido), Some(true));
        let spots: [LocId; 3] = [inner[0], outer[0], mido];
        for it in 0..w.items.names.len() {
            if it == sh {
                continue;
            }
            for l in spots {
                assert_eq!(at(&d, &w, &p, it, l), None, "{} at {}", w.items.names[it], w.locs[l].name);
            }
        }
    }

    #[test]
    fn the_shovel_and_the_silver_rupees_both_place_their_items() {
        let d: Data = Data::load().unwrap();
        for n in 0..4 {
            let seed: String = format!("shovel silver {n}");
            let g: Generated = generate_data(&d, &both(), &seed, &GenOpts::default()).unwrap_or_else(|e| panic!("{seed}: {e}"));
            let at: Vec<String> = shovel_at(&g);
            assert_eq!(at.len(), 1, "{seed} {at:?}");
            let silver: usize = g.seed_file.placements.values().filter(|i| crate::slice::silver::is_item(i)).count();
            assert_eq!(silver, 25, "{seed}");
        }
    }

    #[test]
    fn pool_puts_the_shovel_at_the_first_junk_spot_that_is_not_a_trade_or_silver_spot() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&both()).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let mut base: Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let junk: ItemId = w.item(GIVES).unwrap();
        let other: ItemId = w.item(JUNK.iter().copied().find(|j| *j != GIVES).unwrap()).unwrap();
        let odd = |l: LocId| crate::flow_extra::trade::is(&w.locs[l].name) || crate::slice::silver::is_spot(&w.locs[l].name);
        let trade: LocId = (0..w.locs.len()).find(|l| crate::flow_extra::trade::is(&w.locs[*l].name)).unwrap();
        let silver: LocId = (0..w.locs.len()).find(|l| crate::slice::silver::is_spot(&w.locs[*l].name)).unwrap();
        let plain: LocId = (0..w.locs.len()).find(|l| !odd(*l) && base.get(*l).is_some_and(|i| !JUNK.contains(&w.items.names[i].as_str()))).unwrap();
        let pick: Vec<LocId> = (0..w.locs.len()).filter(|l| *l != plain && !odd(*l)).take(3).collect();
        let (cheap, first, second): (LocId, LocId, LocId) = (pick[0], pick[1], pick[2]);
        for l in [trade, silver, first, second] {
            base.put(l, junk);
        }
        base.put(cheap, other);
        let held: Option<ItemId> = base.get(plain);
        let free: Vec<LocId> = vec![trade, silver, plain, cheap, first, second];
        let notes: Vec<String> = pool(&w, &free, &mut base).unwrap();
        let sh: ItemId = w.item(ITEM).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(base.get(first), Some(sh));
        assert_eq!(base.get(cheap), Some(other));
        assert_eq!(base.get(second), Some(junk));
        assert_eq!(base.get(trade), Some(junk));
        assert_eq!(base.get(silver), Some(junk));
        assert_eq!(base.get(plain), held);
        assert_eq!(counts(&w, &base).get(ITEM).copied(), Some(1));
    }

    #[test]
    fn pool_with_no_rupees_5_left_fails_with_the_no_junk_message() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with(true)).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let mut base: Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let other: Vec<LocId> = (0..w.locs.len()).filter(|l| base.get(*l).is_some_and(|i| JUNK.contains(&w.items.names[i].as_str()) && w.items.names[i] != GIVES)).take(5).collect();
        assert_eq!(other.len(), 5);
        let mut free: Vec<LocId> = (0..w.locs.len()).filter(|l| base.get(*l).is_some_and(|i| !JUNK.contains(&w.items.names[i].as_str()))).take(50).collect();
        assert_eq!(free.len(), 50);
        free.extend(other.iter().copied());
        let before: Vec<Option<ItemId>> = free.iter().map(|l| base.get(*l)).collect();
        let e: String = pool(&w, &free, &mut base).unwrap_err().to_string();
        assert!(e.contains(NO_JUNK), "{e}");
        assert!(e.contains(GIVES), "{e}");
        assert_eq!(counts(&w, &base).get(ITEM).copied().unwrap_or(0), 0);
        let after: Vec<Option<ItemId>> = free.iter().map(|l| base.get(*l)).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn off_leaves_the_pool_as_before_and_at_answers_nothing() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let seed: String = format!("shovel off {n}");
            let a: Prep = prepare(&d, &Settings::default(), &seed, &[]).unwrap();
            let b: Prep = prepare(&d, &with(false), &seed, &[]).unwrap();
            assert_eq!(a.base.item, b.base.item, "{seed}");
            assert_eq!(counts(&b.w, &b.base).get(ITEM).copied().unwrap_or(0), 0, "{seed}");
            assert!(!b.p.shovel);
        }
        let off: Plan = plan(&with(false)).unwrap();
        let on: Plan = plan(&with(true)).unwrap();
        let w: World = world_with(&d, &on.logic()).unwrap();
        for it in 0..w.items.names.len() {
            for l in 0..w.locs.len() {
                assert_eq!(at(&d, &w, &off, it, l), None, "{} at {}", w.items.names[it], w.locs[l].name);
            }
        }
    }

    #[test]
    fn the_spoiler_lists_the_shovel_once_and_the_playthrough_finds_it_before_any_grotto() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with(true)).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let shown: String = format!(": {}", crate::spoiler::shown(ITEM));
        let mut need: usize = 0;
        for n in 0..8 {
            let seed: String = format!("shovel spoiler {n}");
            let g: Generated = generate_data(&d, &with(true), &seed, &GenOpts { spoiler: true, ..GenOpts::default() }).unwrap_or_else(|e| panic!("{seed}: {e}"));
            let t: String = g.spoiler.clone().unwrap();
            let chests: &str = t.split("Randomized chests").nth(1).unwrap().split("Playthrough").next().unwrap();
            let lines: usize = chests.lines().filter(|x| x.split(" (vanilla").next().is_some_and(|h| h.ends_with(&shown))).count();
            assert_eq!(lines, 1, "{seed}");
            let found: Vec<usize> = g.spheres.iter().enumerate().filter(|(_, s)| s.iter().any(|(_, i)| i == ITEM)).map(|(k, _)| k).collect();
            assert!(found.len() <= 1, "{seed} {found:?}");
            for (k, s) in g.spheres.iter().enumerate() {
                for (loc, _) in s {
                    if grotto(&w, w.loc(loc).unwrap()) {
                        need += 1;
                        assert!(found.first().is_some_and(|f| *f < k), "{seed} {loc} in sphere {k}, the Shovel in {found:?}");
                    }
                }
            }
        }
        assert!(need > 0);
    }
}
