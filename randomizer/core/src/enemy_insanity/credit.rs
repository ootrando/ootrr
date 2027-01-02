use std::collections::BTreeMap as BM;

use crate::enemy_insanity::check::is_check;
use crate::error::Res;
use crate::pot_slice::pickup;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::world::{LocId, World};

pub const POOL: &str = "Rupees (5)";

pub fn is_loc(name: &str) -> bool {
    is_check(name)
}

pub fn vanilla(name: &str) -> Option<&'static str> {
    is_loc(name).then_some(POOL)
}

pub fn add(w: &World, free: &mut Vec<LocId>) -> usize {
    let mut n: usize = 0;
    for l in &w.real {
        if is_loc(&w.locs[*l].name) {
            free.push(*l);
            n += 1;
        }
    }
    n
}

pub fn at(d: &Data, name: &str, item: &str) -> Option<bool> {
    is_loc(name).then(|| item != crate::slice::skulls::TOKEN && pickup::known(d, item))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub loc: String,
    pub item: String,
    pub actor: String,
    pub junk: bool,
}

pub fn is_junk(d: &Data, item: &str) -> bool {
    let Some(i) = d.item(item) else {
        return true;
    };
    !i.adv && !crate::chest_size::GEAR.contains(&i.name.as_str())
}

pub fn items(d: &Data, seed: &SeedFile, fixed: &BM<String, String>) -> Res<Vec<Item>> {
    let mut out: Vec<Item> = Vec::new();
    for (loc, item) in seed.placements.iter().filter(|(l, _)| is_loc(l)) {
        let actor: String = match seed.drops.get(loc) {
            Some(a) => a.clone(),
            None => crate::pot_slice::targets::actor_of(d, loc, item, fixed)?,
        };
        out.push(Item { loc: loc.clone(), item: item.clone(), actor, junk: is_junk(d, item) });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::pickup_persist::Extra as Ex;
    use crate::romfs::Romfs;
    use crate::settings::Settings;

    #[test]
    fn an_enemy_check_has_a_blue_rupee_and_takes_only_items_with_a_world_pickup() {
        let d: Data = Data::load().unwrap();
        let name: &str = "Hyrule Field Enemy 4";
        assert_eq!(vanilla(name), Some(POOL));
        assert_eq!(d.vanilla_of(name), Some(POOL));
        assert_eq!(d.vanilla_of("KF Midos Top Left Chest"), Some("Rupees (5)"));
        assert_eq!(vanilla("KF Outside House of Twins Pot 1"), None);
        assert!(crate::pot_slice::targets::is_loc(&d, name) && crate::pot_slice::targets::is_loc(&d, "KF Outside House of Twins Pot 1"));
        assert!(!crate::pot_slice::targets::is_loc(&d, "KF Midos Top Left Chest"));
        assert_eq!(at(&d, name, "Rupees (20)"), Some(true));
        assert_eq!(at(&d, name, "Megaton Hammer"), crate::pot_slice::rules::at(&d, "KF Outside House of Twins Pot 1", "Megaton Hammer"));
        assert_eq!(at(&d, "KF Midos Top Left Chest", "Rupees (20)"), None);
        assert_eq!(at(&d, name, crate::slice::skulls::TOKEN), Some(false), "the build refuses a token on an enemy");
        let m: BM<String, String> = [(name.to_string(), "Rupees (20)".to_string()), ("KF Midos Top Left Chest".to_string(), "Boomerang".to_string())].into_iter().collect();
        let s: SeedFile = SeedFile::new("s", &Settings::default(), "g", m).unwrap();
        let got: Vec<Item> = items(&d, &s, &BM::new()).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].loc.as_str(), got[0].actor.as_str(), got[0].junk), (name, crate::pickup_pack::fall::dropped("Obj_Rupee_Red").as_str(), true));
    }

    #[test]
    fn feat_enemy_item_junk_classification_separates_consumables_from_major_and_gear() {
        let d: Data = Data::load().unwrap();
        for j in ["Rupee (1)", "Rupees (5)", "Rupees (20)", "Rupees (50)", "Rupees (200)", "Recovery Heart", "Bombs (5)", "Arrows (10)", "Deku Nuts (5)", "Ice Trap", "Map (Dodongos Cavern)", "Compass (Dodongos Cavern)"] {
            assert!(is_junk(&d, j), "{j} should be junk");
        }
        for m in ["Megaton Hammer", "Bow", "Progressive Hookshot", "Biggoron Sword", "Heart Container", "Piece of Heart", "Double Defense", "Deku Nut Capacity", "Deku Stick Capacity", "Small Key (Forest Temple)", "Boss Key (Forest Temple)", "Triforce Piece", "Keese Soul", "Queen Gohma Soul"] {
            assert!(!is_junk(&d, m), "{m} should not be junk");
        }
        assert!(is_junk(&d, "Unknown Item Name"));
    }

    #[test]
    fn feat_every_pickup_an_enemy_may_hold_is_one_the_enemy_build_accepts() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let d: Data = Data::load().unwrap();
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let name: &str = "Hyrule Field Enemy 4";
        let held: Vec<&str> = pickup::PICKUPS.iter().map(|(i, _)| *i).filter(|i| at(&d, name, i) == Some(true)).collect();
        let mut refused: Vec<String> = Vec::new();
        for item in &held {
            let m: BM<String, String> = [(name.to_string(), item.to_string())].into_iter().collect();
            let s: SeedFile = SeedFile::new("s", &Settings::default(), "g", m).unwrap();
            let got: Vec<Item> = items(&d, &s, &BM::new()).unwrap();
            if let Err(e) = crate::pickup_persist::check_swaps_with(&mut rf, &[got[0].actor.as_str()], &Ex::default()) {
                refused.push(format!("{item} ({}): {e}", got[0].actor));
            }
        }
        println!("{} pickups an enemy may hold, {} refused", held.len(), refused.len());
        assert_eq!(held.len(), pickup::PICKUPS.len() - 1);
        assert_eq!(refused, Vec::<String>::new());
    }
}
