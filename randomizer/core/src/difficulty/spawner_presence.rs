use std::collections::{BTreeMap as Tree, HashMap as Map};

use crate::byml::{Byml as By, Node as Nd};
use crate::difficulty::enemy_presence::{commit, put, Tally, Want};
use crate::difficulty::extras::{files, raw, EXT};
use crate::enemy_rando::write::BANC;
use crate::enemy_souls::{souls, Mode};
use crate::error::{Error as E, Res};
use crate::placement::hash_of as hof;
use crate::qol::Have as Hv;
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ot;

pub const AREA: &str = "StalchildAutoPlacementArea";
const KINDS: [(&str, &str); 5] = [
    (AREA, "Stalchild"),
    (crate::custom_enemies::mad_scrub::LEAF, "Mad_Scrub"),
    ("GuaySpawnPosAnchor", "Guay"),
    ("GuayBossSpawnPosAnchor", "Guay"),
    ("TombstoneDropManagementActor", "Poe"),
];

fn kind_of(a: &Nd) -> Option<&'static str> {
    KINDS.iter().map(|k| k.0).find(|k| a.get("Gyaml").and_then(Nd::as_str) == Some(*k))
}

pub fn spots(rf: &mut Rf, have: Hv) -> Res<Tree<(&'static str, u64), Vec<String>>> {
    let mut all: Tree<(&'static str, u64), Vec<String>> = Tree::new();
    for file in files(rf)?.into_iter().filter(|f| f.ends_with(EXT)) {
        let (b, _): (Vec<u8>, Option<u32>) = raw(rf, have, &file)?;
        if !KINDS.iter().any(|(k, _)| b.windows(k.len()).any(|w| w == k.as_bytes())) {
            continue;
        }
        let y: By = By::parse(&b)?;
        let Some(acts) = y.root.get("Actors").and_then(Nd::as_arr) else {
            continue;
        };
        for a in acts {
            let Some(k) = kind_of(a) else {
                continue;
            };
            let h: u64 = hof(a).ok_or_else(|| E::Msg(format!("enemy souls: a {k} in {file} has no hash")))?;
            all.entry((k, h)).or_default().push(file.clone());
        }
    }
    Ok(all)
}

pub fn soul(mode: Mode, actor: &str, file: &str) -> Res<String> {
    soul_of(mode, KINDS.iter().find(|k| k.0 == actor).map(|k| k.1), file).ok_or_else(|| E::Msg(format!("enemy souls: no soul for the {actor} in {file}")))
}

pub fn soul_of(mode: Mode, suffix: Option<&str>, file: &str) -> Option<String> {
    let b: Option<&crate::boss_souls::Boss> = if mode.regional() { souls::region_for_map(file.strip_prefix(BANC).unwrap_or(file)) } else { suffix.and_then(souls::of_suffix) };
    b.map(|b| b.flag.to_string())
}

pub fn stage(rf: &mut Rf, have: Hv, mode: Mode) -> Res<(Vec<Ot>, Tally)> {
    if !mode.on() {
        return Ok((Vec::new(), Tally::default()));
    }
    let mut want: Want = Tree::new();
    let mut need: Map<String, Option<usize>> = Map::new();
    for ((k, h), fs) in spots(rf, have)? {
        let id: String = format!("{k}/{h:016x}");
        for f in &fs {
            put(&mut want, f, h, &id, &soul(mode, k, f)?)?;
        }
        need.insert(id, Some(fs.len()));
    }
    commit(rf, have, want, need, Tally::default())
}

pub fn note(t: &Tally) -> String {
    format!("Enemy souls: {} Stalchild night areas, Mad Scrub leaves, Guay flock spots and gravestone Poe spawners wait for their soul in {} map files.", t.plain + t.exp, t.files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_presence::{exp_name, old_terms, presence, KEY, KEYS};
    use crate::difficulty::{self as dm, Opts};
    use crate::enemy_souls::souls::FLAG_PREFIX as FP;

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn acts(rf: &mut Rf, outs: &[Ot], file: &str) -> Vec<Nd> {
        let o: &Ot = outs.iter().find(|o| o.path == file).unwrap_or_else(|| panic!("{file} not written"));
        let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        y.root.get("Actors").and_then(Nd::as_arr).unwrap().to_vec()
    }

    fn wanted(list: &By, was: &Nd, f: &str) -> Nd {
        match was.get(KEY) {
            None => presence(f),
            Some(p) => presence(&exp_name(f, &old_terms(list, p).unwrap().0)),
        }
    }

    fn areas_carry(rf: &mut Rf, outs: &[Ot], mode: Mode) -> usize {
        let list: By = rf.read_byml(crate::chest_slot::LIST).unwrap();
        let mut n: usize = 0;
        for ((k, h), fs) in spots(rf, &none).unwrap() {
            for f in &fs {
                let was: Vec<Nd> = rf.read_byml(f).unwrap().root.get("Actors").and_then(Nd::as_arr).unwrap().to_vec();
                let a: Nd = acts(rf, outs, f).into_iter().find(|a| hof(a) == Some(h)).unwrap();
                let w: &Nd = was.iter().find(|a| hof(a) == Some(h)).unwrap();
                let fl: String = soul(mode, k, f).unwrap();
                assert_eq!(a.get(KEY), Some(&wanted(&list, w, &fl)), "{f} {h:016x} {mode:?}");
                let mut back: Nd = a.clone();
                match w.get(KEY) {
                    Some(p) => back.set(KEY, p.clone()),
                    None => back.remove(KEY),
                };
                assert_eq!(&back, w, "{f} {h:016x}: more than the presence changed");
                n += 1;
            }
        }
        n
    }

    #[test]
    fn feat_with_enemy_souls_off_no_stalchild_night_area_changes() {
        let Some(mut rf) = game() else {
            return;
        };
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &none, Mode::Off).unwrap();
        assert!(outs.is_empty());
        assert_eq!(t, Tally::default());
        let mut notes: Vec<String> = Vec::new();
        dm::stage_planned(&mut rf, &Opts::default(), &none, "s", &[], &mut notes, &mut false, false).unwrap();
        assert!(!notes.iter().any(|n| n.contains("Stalchild night areas")), "{notes:?}");
    }

    #[test]
    fn feat_every_night_area_scrub_leaf_and_guay_flock_spot_waits_for_its_soul_or_its_region_soul() {
        let Some(mut rf) = game() else {
            return;
        };
        let s: Tree<(&str, u64), Vec<String>> = spots(&mut rf, &none).unwrap();
        let pairs: usize = s.values().map(|f| f.len()).sum();
        let want: [(&str, usize, &str); 5] = [
            (AREA, 44, "Ootrr_EnemySoul_Stalchild"),
            ("Enemy_Scrub_Mad_Leaf", 24, "Ootrr_EnemySoul_Mad_Scrub"),
            ("GuaySpawnPosAnchor", 70, "Ootrr_EnemySoul_Guay"),
            ("GuayBossSpawnPosAnchor", 5, "Ootrr_EnemySoul_Guay"),
            ("TombstoneDropManagementActor", 2, "Ootrr_EnemySoul_Poe"),
        ];
        for (k, n, _) in want {
            let per: Tree<&String, usize> = s.iter().filter(|x| x.0 .0 == k).flat_map(|x| x.1.iter()).fold(Tree::new(), |mut m, f| {
                *m.entry(f).or_default() += 1;
                m
            });
            println!("SPOTS {k}: {} (file, actor) pairs, per file {per:?}", per.values().sum::<usize>());
            assert_eq!(per.values().sum::<usize>(), n, "{k}");
        }
        assert!(!s.keys().any(|x| x.0 == "Enemy_Scrub_Deku_Leaf"));
        for mode in [Mode::Enemies, Mode::Regional] {
            let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &none, mode).unwrap();
            assert_eq!(t.plain + t.exp, pairs);
            assert_eq!(areas_carry(&mut rf, &outs, mode), pairs);
            for ((k, _), fs) in &s {
                for f in fs {
                    let map: &str = f.strip_prefix("Banc/").and_then(|x| x.split('/').next()).unwrap();
                    let fl: String = soul(mode, k, f).unwrap();
                    let own: &str = want.iter().find(|w| w.0 == *k).unwrap().2;
                    assert_eq!(fl, if mode.regional() { souls::region_for_map(map).unwrap().flag } else { own }, "{k} {f}");
                }
            }
            println!("AREAS {mode:?}: {}", note(&t));
            let have2 = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
            assert!(stage(&mut rf, &have2, mode).is_err(), "a second patch is refused");
        }
    }

    #[test]
    fn feat_a_built_map_keeps_its_enemy_souls_and_gains_the_night_area_souls() {
        let Some(mut rf) = game() else {
            return;
        };
        for mode in [Mode::Enemies, Mode::Regional] {
            let mut notes: Vec<String> = Vec::new();
            let outs: Vec<Ot> = dm::stage_planned_mode(&mut rf, &Opts::default(), &none, "s", &[], &mut notes, &mut false, mode).unwrap();
            let pairs: usize = spots(&mut rf, &none).unwrap().values().map(|f| f.len()).sum();
            assert_eq!(areas_carry(&mut rf, &outs, mode), pairs);
            assert_eq!(notes.iter().filter(|n| n.contains("Stalchild night areas")).count(), 1, "{notes:?}");
            let s: Tree<(&str, u64), Vec<String>> = spots(&mut rf, &none).unwrap();
            let mut both: usize = 0;
            for f in s.values().flatten().collect::<std::collections::BTreeSet<&String>>() {
                let enemies: usize = acts(&mut rf, &outs, f)
                    .iter()
                    .filter(|a| kind_of(a).is_none())
                    .filter(|a| a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_some_and(|n| n.starts_with(FP)))
                    .count();
                println!("BOTH {mode:?} {f}: {enemies} enemies with a soul beside its night areas");
                both += usize::from(enemies > 0);
            }
            assert!(both > 0, "{mode:?}: no map holds both an enemy soul and a night area soul");
        }
    }

    #[test]
    fn feat_a_mad_scrub_leaf_waits_for_the_same_soul_as_its_scrub() {
        let Some(mut rf) = game() else {
            return;
        };
        let leaf: &str = crate::custom_enemies::mad_scrub::LEAF;
        for mode in [Mode::Enemies, Mode::Regional] {
            let mut notes: Vec<String> = Vec::new();
            let outs: Vec<Ot> = dm::stage_planned_mode(&mut rf, &Opts::default(), &none, "s", &[], &mut notes, &mut false, mode).unwrap();
            let mut n: usize = 0;
            for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
                let all: Vec<Nd> = acts(&mut rf, &outs, &o.path);
                for scrub in all.iter().filter(|a| a.get("Gyaml").and_then(Nd::as_str) == Some(crate::custom_enemies::mad_scrub::KIND)) {
                    let h: u64 = hof(scrub).unwrap();
                    let led = |a: &&Nd| a.get("Links").and_then(Nd::as_arr).is_some_and(|l| l.iter().any(|k| matches!(k.get("Dst"), Some(Nd::U64(d)) if *d == h) || matches!(k.get("Dst"), Some(Nd::I64(d)) if *d as u64 == h)));
                    for l in all.iter().filter(|a| a.get("Gyaml").and_then(Nd::as_str) == Some(leaf)).filter(led) {
                        let sp: &Nd = scrub.get(KEY).unwrap_or_else(|| panic!("{mode:?} {} {h:016x}: the scrub has no presence", o.path));
                        assert!(sp.get(KEYS[0]).and_then(Nd::as_str).is_some(), "{mode:?} {}", o.path);
                        assert_eq!(l.get(KEY), Some(sp), "{mode:?} {} {h:016x}: the leaf and its scrub wait for different things", o.path);
                        n += 1;
                    }
                }
            }
            println!("LEAVES {mode:?}: {n} leaves wait with their scrub");
            assert_eq!(n, 24, "{mode:?}");
        }
    }

    #[test]
    fn bug_graveyard_tombstone_poe_spawner_waits_for_poe_soul_or_region_soul() {
        let Some(mut rf) = game() else {
            return;
        };
        let cases: [(&str, u64); 2] = [
            ("Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", 0xe0f376c574c98884),
            ("Banc/Graveyard/Graveyard_Adult_Static.bcett.byml.zs", 0xf5eecde598443836),
        ];
        for (mode, want_flag) in [(Mode::Enemies, "Ootrr_EnemySoul_Poe"), (Mode::Regional, "Ootrr_EnemySoul_Region_Grave")] {
            let (outs, _): (Vec<Ot>, Tally) = stage(&mut rf, &none, mode).unwrap();
            for (file, hash) in cases {
                let all: Vec<Nd> = acts(&mut rf, &outs, file);
                let spawner: &Nd = all.iter().find(|a| hof(a) == Some(hash)).unwrap();
                assert_eq!(spawner.get("Gyaml").and_then(Nd::as_str), Some("TombstoneDropManagementActor"));
                assert_eq!(spawner.get(KEY), Some(&presence(want_flag)), "{mode:?} {file}");
            }
        }
    }
}
