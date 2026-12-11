use std::collections::HashSet as HS;

use crate::ageless::ALL_IDS;
use crate::error::{Error as E, Res};
use crate::logic_json::{parse, Json};
use crate::world::Spec;

const OVERRIDES: &str = r#"{
    "can_melt_red_ice": "Blue_Fire or (blue_fire_arrows and (is_adult or ageless_bow) and Ice_Arrows and Bow and Magic_Meter)",
    "can_light_sun_switch": "can_use(Mirror_Shield) or (sunlight_arrows and can_use(Light_Arrows))",
    "can_use(item)": "(_is_magic_item(item) and item and Magic_Meter)
        or (_is_magic_arrow(item) and (is_adult or ageless_bow) and item and Bow and Magic_Meter)
        or (item == Bow and (is_adult or ageless_bow) and Bow)
        or (item == Megaton_Hammer and (is_adult or ageless_hammer) and Megaton_Hammer)
        or (item == Iron_Boots and (is_adult or ageless_iron_boots) and Iron_Boots)
        or (item == Hover_Boots and (is_adult or ageless_hover_boots) and Hover_Boots)
        or (item == Hookshot and (is_adult or ageless_hookshot) and Hookshot)
        or (item == Longshot and (is_adult or ageless_hookshot) and Longshot)
        or (item == Silver_Gauntlets and (is_adult or ageless_strength) and Silver_Gauntlets)
        or (item == Golden_Gauntlets and (is_adult or ageless_strength) and Golden_Gauntlets)
        or (item == Goron_Tunic and (is_adult or ageless_goron_tunic) and Goron_Tunic)
        or (item == Zora_Tunic and (is_adult or ageless_zora_tunic) and Zora_Tunic)
        or (item == Scarecrow and is_adult and Scarecrow)
        or (item == Distant_Scarecrow and is_adult and Distant_Scarecrow)
        or (item == Mirror_Shield and (is_adult or ageless_mirror_shield) and Mirror_Shield)
        or (item == Master_Sword and ((is_adult and (not shuffle_master_sword or Master_Sword)) or (is_child and has_child_master_sword)))
        or (item == Biggoron_Sword and (is_adult or ageless_biggoron_sword) and Biggoron_Sword)
        or (item == Giants_Knife and (is_adult or ageless_giants_knife) and Giants_Knife)
        or (item == Slingshot and (is_child or ageless_slingshot) and Slingshot)
        or (item == Boomerang and (is_child or ageless_boomerang) and Boomerang)
        or (item == Kokiri_Sword and (is_child or ageless_kokiri_sword) and Kokiri_Sword)
        or (item == Sticks and (is_child or ageless_sticks) and Sticks)
        or (item == Deku_Shield and (is_child or ageless_deku_shield) and Deku_Shield)
        or (_is_swappable_adult(item) and can_equip_swap_adult and item)
        or (_is_swappable_child(item) and can_equip_swap_child and item)
        or (_adult_slingshot(item) and is_adult and Bow and can_equip_swap_adult and item)",
    "has_child_master_sword": "ageless_master_sword and ((shuffle_master_sword and Master_Sword) or (not shuffle_master_sword and Time_Travel))",
    "has_child_extra_sword": "has_child_master_sword or (ageless_biggoron_sword and Biggoron_Sword)",
    "_adult_has_sword": "not shuffle_master_sword or Master_Sword or Biggoron_Sword or (ageless_kokiri_sword and Kokiri_Sword)",
    "has_adult_sword": "(is_adult and _adult_has_sword) or (is_child and (Kokiri_Sword or has_child_extra_sword))",
    "child_only(item)": "can_use(item)",
    "adult_sword": "(is_adult and _adult_has_sword) or (is_child and has_child_extra_sword)",
    "adult_sword_or_bow": "adult_sword or can_use(Bow)",
    "adult_melee": "adult_sword or can_use(Megaton_Hammer)",
    "adult_cut": "adult_sword or can_use(Megaton_Hammer) or Bombs",
    "adult_attack": "adult_sword or can_use(Megaton_Hammer) or Bombs or can_use(Bow) or can_use(Dins_Fire)",
    "armed_sword": "(is_adult and _adult_has_sword) or (is_child and (Kokiri_Sword or has_child_extra_sword))",
    "armed_melee": "(is_adult and (_adult_has_sword or Megaton_Hammer or (ageless_sticks and Sticks))) or (is_child and (Kokiri_Sword or has_child_extra_sword or Sticks or can_use(Megaton_Hammer)))",
    "armed_any": "(is_adult and (_adult_has_sword or Megaton_Hammer or Bombs or Bow or can_use(Dins_Fire) or (ageless_sticks and Sticks) or (ageless_slingshot and Slingshot) or (ageless_boomerang and Boomerang))) or can_child_attack",
    "has_shield": "(is_adult and (Hylian_Shield or (ageless_deku_shield and Deku_Shield))) or (is_child and (Deku_Shield or (ageless_hylian_shield and Hylian_Shield)))",
    "can_shield": "(is_adult and (Hylian_Shield or Mirror_Shield or (ageless_deku_shield and Deku_Shield))) or (is_child and (Deku_Shield or (ageless_hylian_shield and Hylian_Shield) or (ageless_mirror_shield and Mirror_Shield)))",
    "can_child_attack": "is_child and (Slingshot or Boomerang or Sticks or Kokiri_Sword or has_child_extra_sword or Bombs or can_use(Dins_Fire) or can_use(Megaton_Hammer) or can_use(Bow) or can_use(Hookshot))",
    "can_child_damage": "is_child and (Slingshot or Boomerang or Sticks or Kokiri_Sword or has_child_extra_sword or Bombs or can_use(Dins_Fire) or can_use(Megaton_Hammer) or can_use(Bow) or can_use(Hookshot))",
    "can_cut_shrubs": "adult_sword or can_use(Sticks) or can_use(Kokiri_Sword) or can_use(Boomerang) or Bombs or can_use(Megaton_Hammer)",
    "can_stun_deku": "adult_attack or can_use(Slingshot) or can_use(Boomerang) or can_use(Sticks) or can_use(Kokiri_Sword) or Bombs or can_use(Dins_Fire) or Nuts or has_shield or can_use(Megaton_Hammer)",
    "can_use_projectile": "Bombs or can_use(Bow) or can_use(Hookshot) or can_use(Boomerang) or can_use(Slingshot)",
    "has_projectile(for_age)": "Bombs
        or (for_age == child and (Slingshot or Boomerang or (ageless_bow and Bow) or (ageless_hookshot and Hookshot)))
        or (for_age == adult and (Bow or Hookshot or (ageless_slingshot and Slingshot) or (ageless_boomerang and Boomerang) or (can_equip_swap_adult and (Slingshot or Boomerang))))
        or (for_age == both and (Slingshot or Boomerang or (ageless_bow and Bow) or (ageless_hookshot and Hookshot)) and (Bow or Hookshot or (ageless_slingshot and Slingshot) or (ageless_boomerang and Boomerang) or (can_equip_swap_adult and (Slingshot or Boomerang))))
        or (for_age == either and (Slingshot or Boomerang or Bow or Hookshot))",
    "can_mow_the_lawn": "adult_cut or can_use(Sticks) or can_use(Kokiri_Sword) or can_use(Boomerang) or (is_child and Progressive_Strength_Upgrade) or Bombs",
    "can_finish_boss": "adult_sword or can_use(Kokiri_Sword)",
    "can_jumpslash": "adult_sword or can_use(Sticks) or can_use(Kokiri_Sword) or can_use(Megaton_Hammer)",
    "first_person_item": "can_use(Bow) or can_use(Fire_Arrows) or can_use(Ice_Arrows) or can_use(Blue_Fire_Arrows) or can_use(Light_Arrows) or can_use(Hookshot) or can_use(Longshot) or can_use(Slingshot)",
    "can_kill_octorok": "has_soul(Octorok) and (can_use(Boomerang) or can_use(Slingshot) or can_use(Bow) or can_use(Hookshot) or has_shield)",
    "can_kill_octorok_with_bombs": "has_soul(Octorok) and (Bombs or can_use(Boomerang) or can_use(Slingshot) or can_use(Bow) or can_use(Hookshot) or has_shield)",
    "can_kill_octorok_with_bombs_or_magic": "has_soul(Octorok) and (Bombs or (is_adult and Magic_Meter) or can_use(Boomerang) or can_use(Slingshot) or can_use(Bow) or can_use(Hookshot) or has_shield)",
    "can_kill_octorok_with_explosives_or_magic": "has_soul(Octorok) and (Bombs or (is_adult and Magic_Meter) or can_use(Boomerang) or can_use(Slingshot) or can_use(Bow) or can_use(Hookshot) or has_shield)",
    "can_kill_biri": "has_soul(Biri_and_Bari) and (((adult_sword or can_use(Kokiri_Sword)) and (can_take_damage or Nuts or Magic_Meter)) or can_use(Sticks) or can_use(Boomerang) or can_use(Hookshot) or can_use(Bow) or can_use(Megaton_Hammer) or Bombs or (Nuts and has_bombchus) or can_use(Dins_Fire))",
    "can_kill_bari": "has_soul(Biri_and_Bari) and (((adult_sword or can_use(Kokiri_Sword)) and (can_take_damage or Nuts or Magic_Meter or can_use(Boomerang))) or can_use(Sticks) or can_use(Hookshot) or can_use(Bow) or can_use(Megaton_Hammer) or Bombs or ((Nuts or can_use(Boomerang)) and has_bombchus) or can_use(Dins_Fire))",
    "can_kill_tailsparan": "has_soul(Tailpasaran) and (((adult_sword or can_use(Kokiri_Sword)) and (Magic_Meter or can_take_damage)) or can_use(Sticks) or can_use(Boomerang) or can_use(Megaton_Hammer))",
    "can_kill_blue_bubble": "has_soul(Bubble) and (Bombs or can_use(Megaton_Hammer) or can_use(Bow) or ((adult_sword or can_use(Kokiri_Sword) or can_use(Sticks) or can_use(Slingshot)) and (Nuts or can_shield or can_use(Hookshot) or can_use(Boomerang))))",
    "can_kill_peahat": "has_soul(Peahat) and is_child and (Sticks or Kokiri_Sword or has_child_extra_sword or Slingshot or can_use(Bow) or Bombs or can_use(Dins_Fire) or can_use(Megaton_Hammer))",
    "can_kill_flying_peahat": "has_soul(Peahat) and is_child and (Slingshot or can_use(Bow) or Bombs or can_use(Dins_Fire))",
    "can_kill_stalfos": "has_soul(Stalfos) and (adult_sword or can_use(Kokiri_Sword) or can_use(Megaton_Hammer))"
}"#;

const DISABLED_IDS: [&str; 5] = [
    "ageless_goron_tunic",
    "ageless_zora_tunic",
    "ageless_iron_boots",
    "ageless_hover_boots",
    "ageless_mirror_shield",
];

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *v == "true" && ALL_IDS.contains(k))
}

pub fn apply(s: &mut Spec, over: &[(&str, &str)]) -> Res<()> {
    if !wanted(over) {
        return Ok(());
    }
    for k in ALL_IDS {
        let on: bool = over.iter().any(|(x, v)| *x == k && *v == "true");
        s.settings.set_bool(k, on);
    }
    for k in DISABLED_IDS {
        s.settings.set_bool(k, false);
    }
    let patch: Json = parse(OVERRIDES)?;
    let Json::Obj(entries) = &patch else {
        return Err(E::Format("ageless: overrides must be an object"));
    };
    let names: HS<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    for h in s.helpers.iter_mut() {
        if let Json::Obj(m) = h {
            m.retain(|(k, _)| !names.contains(k.as_str()));
        }
    }
    s.helpers.push(patch);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::ageless::{ALL_IDS, BOW, HAMMER, HOOKSHOT, HYLIAN_SHIELD, KOKIRI_SWORD, MASTER_SWORD, SLINGSHOT, STICKS, STRENGTH};
    use crate::logic_json::Json;
    use crate::rules::{eval, Age, Ctx};
    use crate::slice::data::Data;
    use crate::slice::logic::{spec, world_from};
    use crate::world::{Spec, World};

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
        let rules: [&str; 16] = [
            "can_use(Bow)",
            "can_use(Fire_Arrows)",
            "can_use(Hookshot)",
            "can_use(Longshot)",
            "can_use(Megaton_Hammer)",
            "can_use(Slingshot)",
            "can_use(Sticks)",
            "can_use(Silver_Gauntlets)",
            "can_light_sun_switch",
            "has_shield",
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
        assert!(!holds(&w_all, 8, Age::Child, &["Mirror Shield"]));
        assert!(holds(&w_all, 8, Age::Adult, &["Mirror Shield"]));
        assert!(holds(&w_all, 9, Age::Child, &["Hylian Shield"]));
        assert!(holds(&w_all, 10, Age::Child, &["Time Travel"]));
        assert!(!holds(&w_all, 11, Age::Child, &["Iron Boots"]));
        assert!(holds(&w_all, 11, Age::Adult, &["Iron Boots"]));
        assert!(!holds(&w_all, 12, Age::Child, &["Hover Boots"]));
        assert!(holds(&w_all, 12, Age::Adult, &["Hover Boots"]));
        assert!(!holds(&w_all, 13, Age::Child, &["Goron Tunic"]));
        assert!(holds(&w_all, 13, Age::Adult, &["Goron Tunic"]));
        assert!(!holds(&w_all, 14, Age::Child, &["Zora Tunic"]));
        assert!(holds(&w_all, 14, Age::Adult, &["Zora Tunic"]));
        assert!(!holds(&w_all, 15, Age::Child, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
        assert!(holds(&w_all, 15, Age::Adult, &["Progressive Hookshot", "Ocarina", "Scarecrow Song"]));
        assert!(!holds(&w_all, 10, Age::Child, &["Giants Knife"]));

        let w_hook_only: World = probe(&d, &[(HOOKSHOT, "true")], &rules);
        assert!(holds(&w_hook_only, 2, Age::Child, &["Progressive Hookshot"]));
        assert!(holds(&w_hook_only, 3, Age::Child, &["Progressive Hookshot", "Progressive Hookshot"]));
        assert!(!holds(&w_hook_only, 0, Age::Child, &["Bow"]));
        assert!(!holds(&w_hook_only, 4, Age::Child, &["Megaton Hammer"]));
        assert!(!holds(&w_hook_only, 5, Age::Adult, &["Slingshot"]));
        assert!(!holds(&w_hook_only, 6, Age::Adult, &["Deku Stick Drop"]));
        assert!(!holds(&w_hook_only, 7, Age::Child, &["Progressive Strength Upgrade", "Progressive Strength Upgrade"]));
        assert!(!holds(&w_hook_only, 8, Age::Child, &["Mirror Shield"]));
        assert!(!holds(&w_hook_only, 9, Age::Child, &["Hylian Shield"]));

        let w_ms: World = probe(&d, &[(MASTER_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
        assert!(!holds(&w_ms, 10, Age::Child, &["Time Travel"]));
        assert!(holds(&w_ms, 10, Age::Child, &["Master Sword"]));

        let w_ks: World = probe(&d, &[(KOKIRI_SWORD, "true"), (crate::master_sword::SETTING, "true")], &rules);
        assert!(holds(&w_ks, 10, Age::Adult, &["Kokiri Sword"]));

        let boss_rules: [&str; 3] = [
            "(can_use(Hookshot) and has_adult_sword)",
            "(can_use(Bow) and has_adult_sword)",
            "(can_use(Mirror_Shield)) and armed_sword",
        ];
        let w_boss: World = probe(&d, &[(HOOKSHOT, "true"), (BOW, "true")], &boss_rules);
        assert!(!holds(&w_boss, 0, Age::Child, &["Progressive Hookshot"]));
        assert!(holds(&w_boss, 0, Age::Child, &["Progressive Hookshot", "Kokiri Sword"]));
        assert!(!holds(&w_boss, 1, Age::Child, &["Bow"]));
        assert!(holds(&w_boss, 1, Age::Child, &["Bow", "Kokiri Sword"]));
        assert!(!holds(&w_boss, 2, Age::Child, &["Mirror Shield"]));
        assert!(!holds(&w_boss, 2, Age::Child, &["Mirror Shield", "Kokiri Sword"]));

        let _ = (BOW, HAMMER, SLINGSHOT, STICKS, STRENGTH, HYLIAN_SHIELD);
    }
}
