use std::collections::BTreeSet as BS;
use std::path::Path as P;

use crate::ainb::start;
use crate::bomb_lift;
use crate::difficulty::{enemy_seals, enemy_shutters, gates};
use crate::fast;
use crate::flags_build::LIST_PATH;
use crate::flow_locations::path_of;
use crate::hints;
use crate::intro_skip;
use crate::progressive::{ANALYZED_TABLE, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
use crate::rsizetable::TABLE_PATH;
use crate::slice::data::Data;
use crate::song_models;
use crate::songs;
use crate::special::SPOTS;

pub const LANGUAGE: &str = "Mals/USen.Product.110.sarc.zs";

pub fn list(d: &Data) -> Vec<String> {
    let mut out: BS<String> = BS::new();
    out.extend(d.scan.files.iter().cloned());
    out.extend(d.pots.files.iter().cloned());
    out.extend(d.pots.rock_files.iter().cloned());
    for l in &d.flow.locs {
        for e in &l.edits {
            if crate::cow_clone::of_file(&e.file).is_none() {
                out.insert(path_of(&e.file));
            }
            out.extend(e.also.iter().map(|a| path_of(a)));
        }
    }
    for c in crate::cow_clone::all() {
        out.extend(c.spots.iter().map(|s| s.file.clone()));
    }
    out.extend(crate::cow_clone::stage::sources());
    out.extend(crate::kaepora_pack::sources());
    out.extend(crate::triforce_look::sources());
    for s in [BIG_FLOW, SMALL_FLOW, SETTING_TABLE, ANALYZED_TABLE, TABLE_PATH, LIST_PATH, start::MODULE, songs::FLOW, hints::FLOW, LANGUAGE] {
        out.insert(s.to_string());
    }
    out.extend(fast::FILES.iter().map(|s| s.to_string()));
    out.extend(fast::reveal::files());
    out.insert(intro_skip::FILE.to_string());
    out.extend(crate::qol::files());
    out.extend(crate::qol::owl_exit::sources());
    out.extend(crate::qol::owl_land::sources());
    out.extend(SPOTS.iter().map(|s| s.flow.to_string()));
    out.extend(song_models::SONGS.iter().map(|s| song_models::pack_of(s)));
    out.extend(crate::soul_model::sources());
    out.extend(crate::custom_enemies::sources());
    out.extend(crate::custom_enemies::donor_sources());
    out.extend(crate::difficulty::size_data::sources());
    out.extend(crate::difficulty::size_spawn::sources());
    out.extend(gates::sources(gates::all()));
    for b in gates::SOUL_BARRIERS {
        out.insert(b.base_pack.to_string());
    }
    out.insert(enemy_seals::CHECK_PACK.to_string());
    out.insert(enemy_seals::TEMPLATE_LOGIC.to_string());
    out.insert(path_of(&format!("{}.bfevfl", enemy_seals::TEMPLATE_FLOW)));
    out.extend(enemy_shutters::doors().unwrap_or_default().iter().map(|d| format!("Logic/{}.logic.module.ainb", d.module)));
    out.extend(enemy_shutters::SAFETY_TRIGGERS.iter().map(|s| format!("Logic/{}.logic.module.ainb", s.module)));
    out.insert(enemy_shutters::CARPENTER_FILE.to_string());
    out.extend(crate::enemy_rando::write::drown_packs());
    out.insert(crate::difficulty::fast_redead::FILE.to_string());
    out.insert(crate::difficulty::dead_hand_darkness::PALETTES.to_string());
    out.extend(crate::difficulty::flows::BOTTLE_FLOWS.iter().map(|(f, _)| f.to_string()));
    out.extend(crate::difficulty::darkness::sources());
    out.extend(crate::difficulty::fairy_cutscene::sources());
    out.extend(bomb_lift::PACKS.iter().map(|s| bomb_lift::pack_of(s)));
    out.insert(crate::dungeon_credit::POUCH_TABLE.to_string());
    out.insert(crate::enhanced_camera::PACK.to_string());
    out.insert(crate::enhanced_camera::EAR_PACK.to_string());
    out.insert(crate::enhanced_camera::ACTOR_INFO.to_string());
    out.insert(crate::enemy_health_bars::NAVI_PACK.to_string());
    out.insert(crate::pickup_pack::pack_of(crate::enemy_health_bars::HEART_BASE));
    out.insert(song_models::NAMES.to_string());
    out.extend(crate::enemy_health_bars::dark::sources());
    out.extend(crate::enhanced_camera::FADES.iter().map(|f| f.pack.to_string()));
    out.extend(crate::ageless::hook_wheel::sources());
    out.extend(crate::enemy_insanity::give::sources());
    out.extend(crate::autosave::sources());
    out.insert(crate::child_wallet::pot::PACK.to_string());
    out.insert(crate::difficulty::fire_boulders::BASE_PACK.to_string());
    out.insert(crate::difficulty::fire_boulders::DODONGO_PACK.to_string());
    out.insert(crate::difficulty::fire_boulders::BULLET_PACK.to_string());
    out.extend(crate::difficulty::hazards::sources());
    out.extend(crate::difficulty::fireballs::sources());
    out.insert(crate::open_world::WATER_FILE.to_string());
    out.extend(crate::gates::special::files());
    out.insert(crate::difficulty::minions::DODONGO_PACK.to_string());
    out.insert(crate::difficulty::minions::EGG_PACK.to_string());
    out.insert(crate::difficulty::museum_presence::FILE.to_string());
    out.extend(crate::flair::sources());
    out.extend(crate::bombchu_open::SCHEDULES.iter().map(|s| crate::gerudo_card::schedule_path(s)));
    out.insert(crate::open_world::king_zora::SCHEDULE_PACK.to_string());
    out.insert(crate::open_world::king_zora::DEFAULT_SCHEDULE.to_string());
    out.insert(crate::open_world::king_zora::ACTOR_PACK.to_string());
    out.insert(crate::entr::story::RUTO.to_string());
    out.insert(crate::entr::map_labels::PARAM.to_string());
    out.insert(crate::now_playing::TABLE.to_string());
    out.extend(crate::area_intros::SENSOR_MAPS.iter().map(|m| m.to_string()));
    out.insert("Pack/ZsDic.pack.zs".to_string());
    out.into_iter().collect()
}

pub fn missing(root: &P, d: &Data) -> Vec<String> {
    list(d)
        .into_iter()
        .filter(|r| !r.split('/').fold(root.to_path_buf(), |a, s| a.join(s)).is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_the_files_a_default_build_reads() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        assert!(l.iter().any(|x| x == TABLE_PATH));
        assert!(l.iter().any(|x| x.starts_with("Banc/")));
        assert!(l.iter().any(|x| x.contains("Enemy_Scrub_Business_Common")));
        for p in crate::enemy_rando::write::drown_packs() {
            assert!(l.iter().any(|x| *x == p), "missing {p}");
        }
        assert!(l.iter().any(|x| x == crate::difficulty::fast_redead::FILE), "missing fast redead death table");
        for p in [crate::difficulty::minions::DODONGO_PACK, crate::difficulty::minions::EGG_PACK] {
            assert!(l.iter().any(|x| x == p), "missing {p}");
        }
        let goron_sched: String = crate::gerudo_card::schedule_path("Npc_Goron_012_Child");
        assert!(l.iter().any(|x| *x == goron_sched), "missing {goron_sched}");
        assert!(l.iter().any(|x| x == crate::entr::story::RUTO), "missing Ruto's room logic");
        assert!(l.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn bug_a_build_from_a_game_package_lacks_the_logic_files_a_miniboss_swap_edits() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        for f in ["Logic/WaterTemple_Level_Room_22_Prefab_84cd.logic.module.ainb", "Logic/Enemy_MiddleBoss_BigOcto_Prefab_076e.logic.module.ainb"] {
            assert!(l.iter().any(|x| x == f), "missing {f}");
        }
    }

    #[test]
    fn feat_the_list_names_the_files_a_shipped_projectile_attack_borrows() {
        let l: Vec<String> = list(&Data::load().unwrap());
        for p in ["Pack/Actor/Enemy_Poe_Hyrule.pack.zs", "Pack/Actor/PoeHyrule_Bullet_FireBall.pack.zs", crate::difficulty::elink::FILE] {
            assert!(l.iter().any(|x| x == p), "missing {p}");
        }
    }

    #[test]
    fn the_list_names_the_vanilla_packs_random_enemy_sizes_clones() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        assert!(l.iter().any(|x| x == "Pack/Actor/Enemy_Stalfos.pack.zs"));
        for p in crate::difficulty::size_data::sources() {
            assert!(l.contains(&p), "missing {p}");
        }
    }

    #[test]
    fn the_list_names_every_bottle_flow() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        for (f, _) in crate::difficulty::flows::BOTTLE_FLOWS {
            assert!(l.iter().any(|x| x == f), "missing {f}");
        }
    }

    #[test]
    fn event_flows_are_named_as_the_game_names_them() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        let seal: String = format!("Event/EventFlow/{}.bfevfl.zs", enemy_seals::TEMPLATE_FLOW);
        assert!(l.contains(&seal), "missing {seal}");
        for x in l.iter().filter(|x| x.starts_with("Event/EventFlow/")) {
            assert!(x.ends_with(".bfevfl.zs"), "{x}");
        }
    }

    #[test]
    fn the_list_names_all_hazard_packs_and_sources() {
        let d: Data = Data::load().unwrap();
        let l: Vec<String> = list(&d);
        for p in [crate::difficulty::fire_boulders::BASE_PACK, crate::difficulty::fire_boulders::DODONGO_PACK, crate::difficulty::fire_boulders::BULLET_PACK] {
            assert!(l.iter().any(|x| x == p), "missing {p}");
        }
        for p in crate::difficulty::hazards::sources() {
            assert!(l.contains(&p), "missing {p}");
        }
        for p in crate::difficulty::fireballs::sources() {
            assert!(l.contains(&p), "missing {p}");
        }
        for p in crate::custom_enemies::volvagia::sources() {
            assert!(l.contains(&p), "missing {p}");
        }
    }

    #[test]
    fn an_empty_folder_misses_everything() {
        let d: Data = Data::load().unwrap();
        let dir = std::env::temp_dir().join(format!("ootrr_required_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(missing(&dir, &d).len(), list(&d).len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
