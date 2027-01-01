use crate::ageless::{ALL_IDS, BIGGORON_SWORD, BOOMERANG, BOW, DEKU_SHIELD, HAMMER, HOOKSHOT, HYLIAN_SHIELD, KOKIRI_SWORD, MASTER_SWORD, SLINGSHOT, STICKS, STRENGTH};
use crate::logic_items::ItemId;
use crate::logic_json::Json;
use crate::rng::Rng;
use crate::rules::{eval, Age, Ctx, DAMPE};
use crate::search::{explore, Search};
use crate::slice::data::Data;
use crate::slice::fill::vanilla_place;
use crate::slice::logic::tests::{exit_from, note, rule_at};
use crate::slice::logic::{spec, world_from, world_with};
use crate::world::{Placement, Spec, World};

fn probe(d: &Data, over: &[(&str, &str)], rules: &[&str]) -> World {
    let mut s: Spec = spec(d, over).unwrap();
    let locs: Vec<(String, Json)> = rules.iter().enumerate().map(|(i, r)| (format!("P{i}"), Json::Str((*r).to_string()))).collect();
    let r: Json = Json::Obj(vec![("region_name".to_string(), Json::Str("Probe".to_string())), ("locations".to_string(), Json::Obj(locs))]);
    s.regions.push(Json::Arr(vec![r]));
    world_from(s).unwrap()
}

fn holds(w: &World, i: usize, age: Age, items: &[&str]) -> bool {
    let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
    for n in items {
        cnt[w.item(n).unwrap()] += 1;
    }
    let l: &crate::world::Loc = &w.locs[w.loc(&format!("P{i}")).unwrap()];
    let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
    l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
}

#[test]
fn ageless_helpers_build_and_gate_every_item_individually() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 17] = [
        "can_use(Bow)",
        "can_use(Fire_Arrows)",
        "can_use(Hookshot)",
        "can_use(Longshot)",
        "can_use(Megaton_Hammer)",
        "can_use(Slingshot)",
        "can_use(Sticks)",
        "can_use(Silver_Gauntlets)",
        "can_use(Boomerang)",
        "has_shield",
        "can_shield",
        "can_finish_boss",
        "can_use(Iron_Boots)",
        "can_use(Hover_Boots)",
        "can_use(Goron_Tunic)",
        "can_use(Zora_Tunic)",
        "can_use(Scarecrow)",
    ];
    let all: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    let w_all: World = probe(&d, &all, &rules);
    assert!(holds(&w_all, 0, Age::Child, &["Bow"]));
    assert!(holds(&w_all, 1, Age::Child, &["Bow", "Fire Arrows", "Magic Meter"]));
    assert!(holds(&w_all, 2, Age::Child, &["Progressive Hookshot"]));
    assert!(holds(&w_all, 3, Age::Child, &["Progressive Hookshot", "Progressive Hookshot"]));
    assert!(holds(&w_all, 4, Age::Child, &["Megaton Hammer"]));
    assert!(holds(&w_all, 5, Age::Adult, &["Slingshot"]));
    assert!(holds(&w_all, 6, Age::Adult, &["Deku Stick Drop"]));
    assert!(holds(&w_all, 7, Age::Child, &["Progressive Strength Upgrade", "Progressive Strength Upgrade"]));
    assert!(holds(&w_all, 8, Age::Adult, &["Boomerang"]));
    assert!(holds(&w_all, 9, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_all, 10, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_all, 9, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_all, 10, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_all, 11, Age::Child, &["Time Travel"]));
    assert!(!holds(&w_all, 12, Age::Child, &["Iron Boots"]));
    assert!(holds(&w_all, 12, Age::Adult, &["Iron Boots"]));
    assert!(!holds(&w_all, 13, Age::Child, &["Hover Boots"]));
    assert!(holds(&w_all, 13, Age::Adult, &["Hover Boots"]));
    assert!(!holds(&w_all, 14, Age::Child, &["Goron Tunic"]));
    assert!(holds(&w_all, 14, Age::Adult, &["Goron Tunic"]));
    assert!(!holds(&w_all, 15, Age::Child, &["Zora Tunic"]));
    assert!(holds(&w_all, 15, Age::Adult, &["Zora Tunic"]));
    assert!(!holds(&w_all, 16, Age::Child, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
    assert!(holds(&w_all, 16, Age::Adult, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
    assert!(!holds(&w_all, 11, Age::Child, &["Giants Knife"]));

    let w_hook_only: World = probe(&d, &[(HOOKSHOT, "true")], &rules);
    assert!(holds(&w_hook_only, 2, Age::Child, &["Progressive Hookshot"]));
    assert!(holds(&w_hook_only, 3, Age::Child, &["Progressive Hookshot", "Progressive Hookshot"]));
    assert!(!holds(&w_hook_only, 0, Age::Child, &["Bow"]));
    assert!(!holds(&w_hook_only, 4, Age::Child, &["Megaton Hammer"]));
    assert!(!holds(&w_hook_only, 5, Age::Adult, &["Slingshot"]));
    assert!(!holds(&w_hook_only, 6, Age::Adult, &["Deku Stick Drop"]));
    assert!(!holds(&w_hook_only, 7, Age::Child, &["Progressive Strength Upgrade", "Progressive Strength Upgrade"]));
    assert!(!holds(&w_hook_only, 8, Age::Adult, &["Boomerang"]));
    assert!(!holds(&w_hook_only, 9, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hook_only, 10, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hook_only, 9, Age::Adult, &["Deku Shield"]));

    let w_ms: World = probe(&d, &[(MASTER_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
    assert!(!holds(&w_ms, 11, Age::Child, &["Time Travel"]));
    assert!(holds(&w_ms, 11, Age::Child, &["Master Sword"]));

    let w_bgs: World = probe(&d, &[(BIGGORON_SWORD, "true")], &rules);
    assert!(holds(&w_bgs, 11, Age::Child, &["Biggoron Sword"]));

    let w_ks: World = probe(&d, &[(KOKIRI_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
    assert!(holds(&w_ks, 11, Age::Adult, &["Kokiri Sword"]));

    let w_hylian: World = probe(&d, &[(HYLIAN_SHIELD, "true")], &rules);
    assert!(holds(&w_hylian, 9, Age::Child, &["Hylian Shield"]));
    assert!(holds(&w_hylian, 10, Age::Child, &["Hylian Shield"]));
    assert!(!holds(&w_hylian, 9, Age::Adult, &["Deku Shield"]));

    let w_deku: World = probe(&d, &[(DEKU_SHIELD, "true")], &rules);
    assert!(holds(&w_deku, 9, Age::Adult, &["Deku Shield"]));
    assert!(holds(&w_deku, 10, Age::Adult, &["Deku Shield"]));
    assert!(!holds(&w_deku, 9, Age::Child, &["Hylian Shield"]));

    let w_boss: World = probe(&d, &[(HOOKSHOT, "true"), (BOW, "true")], &[]);
    let pg: &crate::world::Loc = &w_boss.locs[w_boss.loc("Defeat Phantom Ganon from Phantom Ganon Boss Room").unwrap()];
    let mo: &crate::world::Loc = &w_boss.locs[w_boss.loc("Defeat Morpha from Morpha Boss Room").unwrap()];
    let eval_loc = |l: &crate::world::Loc, age: Age, items: &[&str]| -> bool {
        let mut cnt: Vec<u32> = vec![0; w_boss.items.names.len()];
        for n in items {
            cnt[w_boss.item(n).unwrap()] += 1;
        }
        let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
        l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
    };
    assert!(!eval_loc(pg, Age::Child, &["Progressive Hookshot"]));
    assert!(eval_loc(pg, Age::Child, &["Progressive Hookshot", "Kokiri Sword"]));
    assert!(!eval_loc(pg, Age::Child, &["Bow"]));
    assert!(eval_loc(pg, Age::Child, &["Bow", "Kokiri Sword"]));
    assert!(!eval_loc(mo, Age::Child, &["Progressive Hookshot"]));
    assert!(eval_loc(mo, Age::Child, &["Progressive Hookshot", "Kokiri Sword"]));
}

#[test]
fn ageless_preserves_enemy_soul_requirements_in_kill_rules() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 5] = [
        "can_kill_stalfos",
        "can_kill_octorok",
        "can_kill_peahat",
        "can_kill_biri",
        "can_kill_bari",
    ];
    let mut over: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    over.push((crate::enemy_souls::LOGIC, crate::enemy_souls::Mode::Enemies.logic_val()));
    let w: World = probe(&d, &over, &rules);
    assert!(!holds(&w, 0, Age::Adult, &[]));
    assert!(holds(&w, 0, Age::Adult, &["Stalfos Soul"]));
    assert!(!holds(&w, 1, Age::Adult, &["Bow"]));
    assert!(holds(&w, 1, Age::Adult, &["Bow", "Octorok Soul"]));
    assert!(!holds(&w, 2, Age::Child, &["Slingshot"]));
    assert!(holds(&w, 2, Age::Child, &["Slingshot", "Peahat Soul"]));
    assert!(!holds(&w, 3, Age::Child, &["Bomb Bag"]));
    assert!(holds(&w, 3, Age::Child, &["Bomb Bag", "Biri Soul"]));
    assert!(!holds(&w, 4, Age::Child, &["Bomb Bag"]));
    assert!(holds(&w, 4, Age::Child, &["Bomb Bag", "Biri Soul"]));
}

#[test]
fn ageless_preserves_enemy_randomizer_kill_rules() {
    let d: Data = Data::load().unwrap();
    let rules: [&str; 2] = ["can_kill_stalfos", "can_kill_peahat"];
    let mut over: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    over.push((crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON));
    let w: World = probe(&d, &over, &rules);
    assert!(holds(&w, 0, Age::Child, &["Dins Fire", "Magic Meter"]));
    assert!(holds(&w, 1, Age::Adult, &[]));
}

#[test]
fn enabling_only_ageless_strength_leaves_unrelated_helpers_identical_to_default() {
    let d: Data = Data::load().unwrap();
    let helpers: [&str; 17] = [
        "adult_attack",
        "adult_cut",
        "adult_melee",
        "adult_sword",
        "adult_sword_or_bow",
        "armed_sword",
        "armed_melee",
        "armed_any",
        "can_stun_deku",
        "can_light_sun_switch",
        "first_person_item",
        "has_shield",
        "can_shield",
        "can_kill_stalfos",
        "can_kill_octorok",
        "can_kill_biri",
        "can_kill_peahat",
    ];
    let items: [&str; 17] = [
        "Kokiri Sword",
        "Master Sword",
        "Biggoron Sword",
        "Megaton Hammer",
        "Bomb Bag",
        "Bow",
        "Fire Arrows",
        "Light Arrows",
        "Magic Meter",
        "Dins Fire",
        "Slingshot",
        "Boomerang",
        "Deku Stick Drop",
        "Deku Nut Drop",
        "Deku Shield",
        "Hylian Shield",
        "Mirror Shield",
    ];
    for ms in [false, true] {
        let mut base_over: Vec<(&str, &str)> = Vec::new();
        let mut str_over: Vec<(&str, &str)> = vec![(STRENGTH, "true")];
        if ms {
            base_over.push((crate::master_sword::SETTING, "true"));
            str_over.push((crate::master_sword::SETTING, "true"));
        }
        let w_base: World = probe(&d, &base_over, &helpers);
        let w_str: World = probe(&d, &str_over, &helpers);
        let mut rng: Rng = Rng::from_text("ageless-strength-isolation");
        for _ in 0..512 {
            let mask: u64 = rng.next_u64();
            let picked: Vec<&str> = items.iter().enumerate().filter(|(i, _)| (mask >> i) & 1 == 1).map(|(_, n)| *n).collect();
            for age in Age::BOTH {
                for (i, h) in helpers.iter().enumerate() {
                    let a: bool = holds(&w_base, i, age, &picked);
                    let b: bool = holds(&w_str, i, age, &picked);
                    assert_eq!(a, b, "ms={ms} age={age:?} helper={h} items={picked:?}");
                }
            }
        }
        assert!(!holds(&w_str, 0, Age::Child, &["Bomb Bag"]));
        assert!(!holds(&w_str, 0, Age::Child, &["Dins Fire", "Magic Meter"]));
        assert!(!holds(&w_str, 1, Age::Child, &["Bomb Bag"]));
        assert!(!holds(&w_str, 8, Age::Adult, &["Hylian Shield"]) || !ms);
        assert!(!holds(&w_str, 9, Age::Child, &["Mirror Shield"]));
        assert!(holds(&w_str, 9, Age::Adult, &["Mirror Shield"]));
        assert!(holds(&w_str, 10, Age::Adult, &["Fire Arrows"]));
    }
}

fn with_age_locked<R>(d: &Data, extra_over: &[(&str, &str)], age: &str, ask: impl FnOnce(&World, &crate::search::Search) -> R) -> R {
    let mut over: Vec<(&str, &str)> = vec![("starting_age", age), ("open_door_of_time", "sot")];
    over.extend_from_slice(&crate::spots::FULL);
    over.extend_from_slice(extra_over);
    let mut w: World = world_with(d, &over).unwrap();
    let tt: Option<ItemId> = w.item("Time Travel");
    for l in w.locs.iter_mut() {
        if l.event == tt && tt.is_some() {
            l.event = None;
        }
    }
    let skip: Vec<ItemId> = ["Farores Wind", "Song of Time", "Time Travel"].iter().filter_map(|n| w.item(n)).collect();
    let mut p: Placement = vanilla_place(&w, d).unwrap();
    for l in &w.real {
        if p.get(*l).is_some_and(|i| skip.contains(&i)) {
            p.item[*l] = None;
        }
    }
    let mut extra: Vec<ItemId> = Vec::new();
    for i in 0..w.items.names.len() {
        if w.items.adv[i] && !w.items.event[i] && !skip.contains(&i) {
            extra.extend([i; 3]);
        }
    }
    let s: Search = explore(&w, &p, &extra);
    let other_region: &str = if age == "child" { "Adult Spawn" } else { "Child Spawn" };
    let other_age: Age = if age == "child" { Age::Adult } else { Age::Child };
    assert!(!s.region_reached(w.region(other_region).unwrap(), Some(other_age)));
    ask(&w, &s)
}

#[test]
fn bug_lh_adult_grass_not_reachable_by_child_with_ageless_items() {
    let d: Data = Data::load().unwrap();
    let cases: [Vec<(&str, &str)>; 3] = [
        vec![(crate::ageless::HAMMER, "true")],
        vec![(BIGGORON_SWORD, "true")],
        vec![(MASTER_SWORD, "true"), (crate::master_sword::SETTING, "true")],
    ];
    for over in &cases {
        with_age_locked(&d, over, "child", |w, s| {
            for loc in ["LH Scarecrow Island Adult Grass 3", "LH South Small Island Adult Grass 1"] {
                assert!(!s.loc_access(w.loc(loc).unwrap()), "{loc} reachable by child under {over:?}");
            }
        });
    }
}

#[test]
fn bug_age_restricted_catalog_locations_reject_wrong_age() {
    let d: Data = Data::load().unwrap();
    let mut all_ageless: Vec<(&str, &str)> = ALL_IDS.iter().map(|&k| (k, "true")).collect();
    all_ageless.push((crate::master_sword::SETTING, "true"));
    let mut leaked: Vec<String> = Vec::new();
    for age in ["child", "adult"] {
        let want_age: &str = if age == "child" { "adult" } else { "child" };
        with_age_locked(&d, &all_ageless, age, |w, s| {
            for l in d.pots.locs.iter().chain(d.cat.locs.iter()) {
                if l.age != want_age {
                    continue;
                }
                if l.kind == "other_drop" || l.name == "KF Outside Know it All House Pot 2" || l.name == "LW Deku Scrub Grotto Rear" || l.name == "Spirit Temple Adult Anubis Room Pot" {
                    continue;
                }
                if let Some(id) = w.loc(&l.name) {
                    if s.loc_access(id) {
                        leaked.push(format!("{} (age={}, reached by {})", l.name, l.age, age));
                    }
                }
            }
        });
    }
    assert!(leaked.is_empty(), "{} age-restricted locations leaked:\n{}", leaked.len(), leaked.join("\n"));
}

fn explore_with<'a>(w: &'a World, items: &[&str]) -> Search<'a> {
    let have: Vec<ItemId> = items.iter().map(|n| w.item(n).unwrap()).collect();
    explore(w, &Placement::new(w.locs.len()), &have)
}

fn reached(w: &World, s: &Search, region: &str, age: Age) -> bool {
    s.region_reached(w.region(region).unwrap(), Some(age))
}

#[test]
fn bug_shadow_temple_hover_boots_requires_adult() {
    let d: Data = Data::load().unwrap();
    let items: [&str; 6] = ["Ocarina", "Nocturne of Shadow", "Dins Fire", "Magic Meter", "Progressive Hookshot", "Hover Boots"];
    for (name, age) in [("child", Age::Child), ("adult", Age::Adult)] {
        let w: World = world_with(&d, &[("starting_age", name), ("open_forest", "open"), (HOOKSHOT, "true")]).unwrap();
        let s: Search = explore_with(&w, &items);
        assert!(reached(&w, &s, "Shadow Temple Beginning", age), "{name}");
        let crosses: bool = age == Age::Adult;
        assert_eq!(reached(&w, &s, "Shadow Temple First Beamos", age), crosses, "{name}: First Beamos");
        assert_eq!(s.loc_access(w.loc("Shadow Temple Compass Chest").unwrap()), crosses, "{name}: Compass Chest");
    }
}

#[test]
fn bug_goron_city_child_fire_requires_child() {
    let d: Data = Data::load().unwrap();
    let w: World = world_with(&d, &[("open_forest", "open"), ("open_kakariko", "open"), (STICKS, "true")]).unwrap();
    let lullaby: [&str; 2] = ["Ocarina", "Zeldas Lullaby"];
    let dins: [&str; 2] = ["Dins Fire", "Magic Meter"];
    let by_city: [&str; 3] = ["Time Travel", "Deku Stick Drop", "Bomb Bag"];
    let by_crater: [&str; 5] = ["Time Travel", "Deku Stick Drop", "Ocarina", "Bolero of Fire", "Hover Boots"];
    let mut bad: Vec<String> = Vec::new();
    for (more, lit) in [(&[] as &[&str], false), (&lullaby, true), (&dins, true)] {
        let city: Vec<&str> = by_city.iter().chain(more).copied().collect();
        let s: Search = explore_with(&w, &city);
        assert!(reached(&w, &s, "GC Darunias Chamber", Age::Adult) && reached(&w, &s, "Goron City", Age::Child));
        note(&mut bad, &format!("{more:?}: Pot Freestanding PoH"), s.loc_access(w.loc("GC Pot Freestanding PoH").unwrap()), lit);
        let crater: Vec<&str> = by_crater.iter().chain(more).copied().collect();
        let s: Search = explore_with(&w, &crater);
        assert!(reached(&w, &s, "GC Darunias Chamber", Age::Adult) && reached(&w, &s, "Goron City", Age::Child));
        note(&mut bad, &format!("{more:?}: GC Shop"), reached(&w, &s, "GC Shop", Age::Child), lit);
        note(&mut bad, &format!("{more:?}: GC Woods Warp Open"), s.cnt[w.item("GC Woods Warp Open").unwrap()] > 0, lit);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn bug_ageless_world_rules_reject_wrong_age_items() {
    const KEY: &str = "Small Key (Spirit Temple)";
    const HOOK: &str = "Progressive Hookshot";
    const HAMMERED: &str = "Megaton Hammer";
    const ALL_THREE: [&str; 5] = ["Ocarina", "Zeldas Lullaby", "Bow", HOOK, HAMMERED];
    const GANON: [&str; 6] = ["Light Arrows", "Bow", "Magic Meter", HOOK, HOOK, "Master Sword"];
    const SHUFFLE: &str = crate::master_sword::SETTING;
    type Row<'a> = (Age, &'a str, &'a str, &'a [&'a str], &'a [&'a str]);
    let rows: [Row; 30] = [
        (Age::Adult, "Ganons Castle Shadow Trial First Gap", "Ganons Castle Shadow Trial Second Gap", &[HOOKSHOT, BOW], &["Hover Boots"]),
        (Age::Adult, "Ganons Castle Shadow Trial Second Gap", "Ganons Castle Shadow Trial Ending", &[HOOKSHOT], &[HAMMERED, "Lens of Truth", "Magic Meter"]),
        (Age::Adult, "Ganons Castle Shadow Trial Second Gap", "Ganons Castle Shadow Trial Ending", &[HOOKSHOT, HAMMER], &[HAMMERED, HOOK, HOOK, "Hover Boots"]),
        (Age::Adult, "", "Ganons Castle Light Trial Silver Rupee Center Top", &[STRENGTH], &[HOOK]),
        (Age::Adult, "", "Gerudo Training Ground Near Scarecrow Chest", &[HOOKSHOT], &["Bow"]),
        (Age::Adult, "", "Gerudo Training Ground Eye Statue Chest", &[HOOKSHOT], &["Bow"]),
        (Age::Adult, "", "Gerudo Training Ground Hammer Room Clear Chest", &[HOOKSHOT], &[HAMMERED]),
        (Age::Adult, "", "Gerudo Training Ground Hammer Room Switch Chest", &[HOOKSHOT], &[HAMMERED]),
        (Age::Adult, "Gerudo Training Ground Hammer Room", "Gerudo Training Ground Eye Statue Lower", &[HOOKSHOT], &[HAMMERED, HOOK]),
        (Age::Adult, "", "ZF GS Hidden Cave", &[STRENGTH], &[HOOK, "Lens of Truth", "Magic Meter"]),
        (Age::Adult, "", "Spirit Temple Zelda's Lullaby Wolfos Chest", &[STRENGTH], &[HOOK, "Ocarina", "Zeldas Lullaby"]),
        (Age::Adult, "Early Adult Spirit Temple", "Spirit Temple Boulder Room", &[STRENGTH], &["Bow"]),
        (Age::Adult, "Early Adult Spirit Temple", "Spirit Temple Boulder Room", &[STRENGTH], &[HOOK]),
        (Age::Adult, "", "Spirit Temple Statue Room Northeast Chest", &[STRENGTH], &[HOOK, "Ocarina", "Zeldas Lullaby"]),
        (Age::Adult, "", "Spirit Temple Statue Room Northeast Chest", &[STRENGTH, HOOKSHOT], &["Hover Boots", "Ocarina", "Zeldas Lullaby"]),
        (Age::Adult, "Spirit Temple Anubis Room", "Spirit Temple Big Mirror Room", &[STRENGTH], &[KEY, KEY, KEY, KEY, KEY, HOOK, HOOK]),
        (Age::Adult, "Spirit Temple Anubis Room", "Spirit Temple Big Mirror Room", &[STRENGTH], &[KEY, KEY, KEY, KEY, KEY, "Deku Nut Drop", "Bow"]),
        (Age::Adult, "Spirit Temple Anubis Room", "Spirit Temple Big Mirror Room", &[STRENGTH], &[KEY, KEY, KEY, KEY, KEY, "Deku Nut Drop", HOOK]),
        (Age::Adult, "Spirit Temple Anubis Room", "Spirit Temple Big Mirror Room", &[STRENGTH], &[KEY, KEY, KEY, KEY, KEY, "Deku Nut Drop", HAMMERED]),
        (Age::Adult, "", "Spirit Temple Boss Key Chest", &[STRENGTH, HOOKSHOT, HAMMER], &ALL_THREE),
        (Age::Adult, "", "Spirit Temple Boss Key Chest", &[STRENGTH, BOW, HAMMER], &ALL_THREE),
        (Age::Adult, "", "Spirit Temple Boss Key Chest", &[STRENGTH, BOW, HOOKSHOT], &ALL_THREE),
        (Age::Adult, "", "Spirit Temple Mirror Shield Sun Switch Chest", &[STRENGTH], &["Mirror Shield"]),
        (Age::Adult, "", "Spirit Temple Topmost Fake Sun Switch Chest", &[STRENGTH], &["Mirror Shield"]),
        (Age::Adult, "Spirit Temple Big Mirror Room", "Spirit Temple Before Boss", &[STRENGTH, HOOKSHOT], &["Bomb Bag", "Mirror Shield", HOOK]),
        (Age::Adult, "", "Ganon", &[BOW, HOOKSHOT, SHUFFLE], &GANON),
        (Age::Child, "Deku Tree Lobby", "Deku Tree Slingshot Room", &[], &["Slingshot"]),
        (Age::Child, "Deku Tree Lobby", "Deku Tree Slingshot Room", &[], &["Boomerang"]),
        (Age::Child, "Deku Tree Lobby", "Deku Tree Slingshot Room", &[], &["Deku Shield", "Deku Nut Drop"]),
        (Age::Child, "Deku Tree Lobby", "Deku Tree Slingshot Room", &[SHUFFLE], &["Slingshot", "Boomerang", "Deku Shield", "Deku Nut Drop"]),
    ];
    let d: Data = Data::load().unwrap();
    let ask = |on: &[&str], from: &str, to: &str, age: Age, items: &[&str]| -> bool {
        let over: Vec<(&str, &str)> = on.iter().map(|k| (*k, "true")).collect();
        let w: World = world_with(&d, &over).unwrap();
        if from.is_empty() { rule_at(&w, to, age, DAMPE, items) } else { exit_from(&w, from, to, age, items) }
    };
    let mut bad: Vec<String> = Vec::new();
    for (right, from, to, on, items) in rows {
        for age in Age::BOTH {
            note(&mut bad, &format!("{to}, {age:?} with {items:?}, on: {on:?}"), ask(on, from, to, age, items), age == right);
        }
    }
    let ageless: [&str; 4] = [BOW, HOOKSHOT, SHUFFLE, MASTER_SWORD];
    note(&mut bad, "Ganon, Child with the ageless Master Sword", ask(&ageless, "", "Ganon", Age::Child, &GANON), true);
    note(&mut bad, "Ganon, Child without it", ask(&ageless, "", "Ganon", Age::Child, &GANON[..5]), false);
    let unshuffled: [&str; 3] = [BOW, HOOKSHOT, MASTER_SWORD];
    let travelled: Vec<&str> = GANON[..5].iter().copied().chain(["Time Travel"]).collect();
    note(&mut bad, "Ganon unshuffled, Child without the setting", ask(&unshuffled[..2], "", "Ganon", Age::Child, &travelled), false);
    note(&mut bad, "Ganon unshuffled, Child without Time Travel", ask(&unshuffled, "", "Ganon", Age::Child, &GANON[..5]), false);
    note(&mut bad, "Ganon unshuffled, Child with Time Travel", ask(&unshuffled, "", "Ganon", Age::Child, &travelled), true);
    note(&mut bad, "Ganon unshuffled, Adult without the Master Sword", ask(&unshuffled[..2], "", "Ganon", Age::Adult, &GANON[..5]), true);
    for (on, items) in [(SLINGSHOT, &["Slingshot"] as &[&str]), (BOOMERANG, &["Boomerang"]), (DEKU_SHIELD, &["Deku Shield", "Deku Nut Drop"])] {
        note(&mut bad, &format!("Deku Tree Slingshot Room, Adult with {on}"), ask(&[on], "Deku Tree Lobby", "Deku Tree Slingshot Room", Age::Adult, items), true);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
