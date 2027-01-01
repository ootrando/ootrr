use std::path::Path as P;

use crate::ap::saved::RESET_NEW_GAME;
use crate::byml::Byml;
use crate::chest_slot::LIST;
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::start_defaults::set_reset;
use crate::story_skip::stage_late_file;

const RESET_ON_MAP_CHANGE: i32 = 1;
const VISIT: [&str; 10] = [
    "WaterTemple_Room22_CreateDome",
    "WaterTemple_SwitchDarkLinkDome",
    "WaterTemple_DarkLink_InBattle",
    "WaterTemple_IsPlayerInDarkLinkRoom",
    "WaterTemple_DarkLinkRoom_Locked",
    "WaterTemple_DarkLinkRoom_DoorSide",
    "WaterTemple_DarkLinkRoom_RightSide",
    "WaterTemple_Room23_DeleteBackRoom",
    "WaterTemple_Room23_DeleteFrontRoom",
    "WaterTemple_Room23_ResetDeletedRoom",
];

fn patch(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    for name in VISIT {
        if !set_reset(&mut y, "Bool", name, RESET_NEW_GAME | RESET_ON_MAP_CHANGE)? {
            return Err(E::Msg(format!("dark link room: {name} already resets on a map change")));
        }
    }
    y.write()
}

pub(crate) fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    stage_late_file(rf, late, work, LIST, patch)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;
    use std::fs;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::Ainb;
    use crate::byml::Node;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::edit::{build, Built};
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::start_defaults::key;

    const ROOM: &str = "Logic/WaterTemple_Level_Room_22_Prefab_84cd.logic.module.ainb";
    const PROGRESS: [&str; 3] = ["WaterTemple_Room22_Cleared", "WaterTemple_DarkLink_Death", "WaterTemple_DefeatDarkLinkAndGo"];

    fn real() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(p)
    }

    fn bools(y: &Byml) -> &[Node] {
        y.root.get("Data").and_then(|d| d.get("Bool")).and_then(|b| b.as_arr()).unwrap()
    }

    fn row(y: &Byml, name: &str) -> Node {
        bools(y).iter().find(|r| r.get("Hash") == Some(&Node::U32(key(name)))).unwrap_or_else(|| panic!("{name}")).clone()
    }

    fn resets(y: &Byml, name: &str) -> (Option<Node>, Option<Node>) {
        let r: Node = row(y, name);
        (r.get("ResetTypeValue").cloned(), r.get("SaveFileIndex").cloned())
    }

    fn at(reset: i32) -> (Option<Node>, Option<Node>) {
        (Some(Node::I32(reset)), Some(Node::I32(0)))
    }

    #[test]
    fn bug_water_temple_dark_link_room_fog_stays_after_leaving_by_warp() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        let out: Vec<u8> = patch(&raw).unwrap();
        let (old, new): (Byml, Byml) = (Byml::parse(&raw).unwrap(), Byml::parse(&out).unwrap());
        for n in VISIT {
            assert_eq!(resets(&old, n), at(8), "{n}");
            assert_eq!(resets(&new, n), at(9), "{n}");
        }
        for n in PROGRESS {
            assert_eq!(resets(&new, n), at(8), "{n}");
        }
        let mut undone: Byml = new.clone();
        for n in VISIT {
            assert!(set_reset(&mut undone, "Bool", n, 8).unwrap());
        }
        assert_eq!(undone.root, old.root);
        assert_eq!(out.len(), raw.len());
        assert!(patch(&out).unwrap_err().to_string().contains("already resets"));
    }

    #[test]
    fn bug_water_temple_dark_link_room_leaves_no_saved_visit_flag_behind() {
        let Some(root) = real() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let y: Byml = Byml::parse(&rf.read_zs(LIST).unwrap()).unwrap();
        let a: Ainb = Ainb::parse(&rf.read(ROOM).unwrap()).unwrap();
        let written: BS<&str> = ["TriggerGameDataSetBoolTrue", "TriggerGameDataSetBoolFalse"]
            .iter()
            .flat_map(|c| a.find_els(c))
            .map(|i| a.in_str(i, "GameDataNameBool").unwrap())
            .filter(|n| resets(&y, n) == at(8))
            .collect();
        let known: BS<&str> = VISIT.into_iter().chain(PROGRESS).collect();
        assert_eq!(written, known);
    }

    #[test]
    fn bug_water_temple_dark_link_room_reset_is_in_every_built_seed() {
        let Some(root) = real() else { return };
        let d: Data = Data::load().unwrap();
        let mut full: Settings = Settings::default();
        for (k, v) in [
            (crate::qol::NAVI, Value::s("dungeons")),
            ("shuffle_pots", Value::s("all")),
            (crate::grotto_shuffle::SETTING, Value::Bool(true)),
            (crate::enemy_souls::SETTING, Value::Bool(true)),
        ] {
            full.set(k, v).unwrap();
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        for (tag, s, navi) in [("plain", Settings::default(), false), ("full", full, true)] {
            let g: Generated = generate_data(&d, &s, "dark link room", &GenOpts::default()).unwrap();
            let load: PB = std::env::temp_dir().join(format!("ootrr_dark_link_{tag}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&load);
            let b: Built = build(&g.seed_file, &root, &load, tag).unwrap();
            let y: Byml = Byml::parse(&rf.zs.decompress(&fs::read(b.root.join("romfs").join(LIST)).unwrap()).unwrap()).unwrap();
            for n in VISIT {
                assert_eq!(resets(&y, n), at(9), "{tag} {n}");
            }
            for n in PROGRESS {
                assert_eq!(resets(&y, n), at(8), "{tag} {n}");
            }
            if navi {
                for n in crate::qol::navi_return::EARLY {
                    assert_eq!(row(&y, n).get("DefaultValue"), Some(&Node::Bool(true)), "{n}");
                }
                let guard: &str = crate::grotto_shuffle::GUARD;
                let old: Byml = Byml::parse(&rf.read_zs(LIST).unwrap()).unwrap();
                assert_ne!(row(&old, guard).get("ResetTypeValue"), Some(&Node::I32(RESET_NEW_GAME)));
                assert_eq!(row(&y, guard).get("ResetTypeValue"), Some(&Node::I32(RESET_NEW_GAME)));
            }
            let _ = fs::remove_dir_all(&load);
        }
    }
}
