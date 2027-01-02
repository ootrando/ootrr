use std::collections::BTreeMap as BM;
use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::entr::layout::Layout;
use crate::entr::pools::DUNGEONS;
use crate::error::{Error as E, Res};
use crate::flair::buil;
use crate::flair::hud::BLARC_PATH as UI;
use crate::romfs::Romfs;
use crate::sarc;
use crate::staging::Out;
use crate::story_skip::stage_late_file;

pub const PARAM: &str = "Banc/BancBasedResource/MapParam.byml.zs";
const WORLD: &str = "PaMapWorld_00.buil";
const COPIES: usize = 4;
const FORTRESS: &str = "Pa_Fortress_00";
const BESIDE_FORTRESS: (f32, f32) = (560.0, 160.0);
const ANCHORS: &str = "EntranceAnchor";
const LOCATION: &str = "Location";

const PINS: [(&str, &str); 10] = [
    ("InsideTheDekuTree", "Pa_DekuTree_00"),
    ("DodongoCavern", "Pa_Dodongo_00"),
    ("InsideJabuJabuBelly", "Pa_Jabujabu_00"),
    ("BottomOfTheWell", "Pa_Well_00"),
    ("ForestTemple", "Pa_Forest_00"),
    ("FireTemple", "Pa_Fire_00"),
    ("WaterTemple", "Pa_Water_00"),
    ("ShadowTemple", "Pa_Shadow_00"),
    ("SpiritTemple", "Pa_Spirit_00"),
    ("IceCavern", "Pa_IceCavern_00"),
];

const UNNAMED: [(u64, &str); 2] = [(1813603768657387001, "InsideJabuJabuBelly"), (606743428032255364, "IceCavern")];

fn pin(dungeon: usize) -> Option<&'static str> {
    PINS.iter().find(|(m, _)| *m == DUNGEONS[dungeon].map).map(|(_, p)| *p)
}

fn slot_pos(b: &[u8], spot: usize) -> Res<(f32, f32)> {
    match pin(spot) {
        Some(p) => Ok(buil::pane_view(b, p)?.pos),
        None => {
            let (x, y): (f32, f32) = buil::pane_view(b, FORTRESS)?.pos;
            Ok((x + BESIDE_FORTRESS.0, y + BESIDE_FORTRESS.1))
        }
    }
}

fn move_pins(b: &mut [u8], l: &Layout) -> Res<()> {
    let at: Vec<(f32, f32)> = (0..DUNGEONS.len()).map(|s| slot_pos(b, s)).collect::<Res<Vec<(f32, f32)>>>()?;
    for (spot, d) in l.at.iter().enumerate() {
        if let Some(p) = pin(*d) {
            buil::set_pane_pos(b, p, at[spot])?;
        }
    }
    Ok(())
}

fn world_map(raw: &[u8], l: &Layout) -> Res<Vec<u8>> {
    let mut n: usize = 0;
    let out: Vec<u8> = sarc::patch_in_place(raw, |name, b| {
        if name != WORLD {
            return Ok(());
        }
        n += 1;
        move_pins(b, l)
    })?;
    if n != COPIES {
        return Err(E::Msg(format!("map labels: expected {COPIES} copies of {WORLD}, found {n}")));
    }
    Ok(out)
}

fn spot_of(anchor: &Node) -> Option<usize> {
    let id: Option<u64> = match anchor.get("InstanceID") {
        Some(Node::U64(v)) => Some(*v),
        Some(Node::I64(v)) => u64::try_from(*v).ok(),
        _ => None,
    };
    let map: &str = match UNNAMED.iter().find(|(h, _)| Some(*h) == id) {
        Some((_, m)) => m,
        None => anchor.get(LOCATION)?.as_str()?,
    };
    DUNGEONS.iter().position(|c| c.map == map)
}

fn area_maps(raw: &[u8], l: &Layout) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let mut seen: [usize; DUNGEONS.len()] = [0; DUNGEONS.len()];
    let Node::Map(maps) = &mut y.root else {
        return Err(E::Format("map labels: the map table is not a map"));
    };
    for (_, m) in maps.iter_mut() {
        let Some(v) = m.get_mut(ANCHORS).and_then(Node::as_arr_mut) else { continue };
        for a in v.iter_mut() {
            let Some(spot) = spot_of(a) else { continue };
            seen[spot] += 1;
            if l.at[spot] != spot {
                a.set(LOCATION, Node::Str(DUNGEONS[l.at[spot]].map.to_string()));
            }
        }
    }
    if let Some(s) = seen.iter().position(|n| *n == 0) {
        return Err(E::Msg(format!("map labels: no map names the {} entrance", DUNGEONS[s].name)));
    }
    y.write()
}

pub fn stage(rf: &mut Romfs, entrances: &BM<String, String>, late: &mut Vec<Out>, work: &P) -> Res<()> {
    let l: Layout = Layout::from_map(entrances)?;
    if l.moved() == 0 {
        return Ok(());
    }
    stage_late_file(rf, late, work, UI, |b| world_map(b, &l))?;
    stage_late_file(rf, late, work, PARAM, |b| area_maps(b, &l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entr::pools::find;
    use crate::qol::{low_health, Opts};
    use crate::rsizetable::{self, Rst};
    use crate::sarc::Entry;
    use std::path::PathBuf as PB;

    const NO_WORK: &str = "no such work folder";

    fn real() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(Romfs::open(&p).unwrap())
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn swapped(pairs: &[(&str, &str)]) -> Layout {
        let mut l: Layout = Layout::vanilla();
        for (a, b) in pairs {
            l.at.swap(find(a).unwrap(), find(b).unwrap());
        }
        l
    }

    fn turned() -> Layout {
        let n: usize = DUNGEONS.len();
        Layout { at: (0..n).map(|i| (i + 1) % n).collect() }
    }

    fn staged(rf: &mut Romfs, l: &Layout, late: &mut Vec<Out>) {
        stage(rf, &l.to_map(), late, P::new(NO_WORK)).unwrap();
    }

    fn raw_of(rf: &mut Romfs, late: &[Out], path: &str) -> Vec<u8> {
        let o: &Out = late.iter().find(|o| o.path == path).unwrap();
        rf.zs.decompress(&o.z).unwrap()
    }

    fn worlds(raw: &[u8]) -> Vec<Vec<u8>> {
        sarc::parse(raw).unwrap().into_iter().filter(|e| e.name == WORLD).map(|e| e.data).collect()
    }

    fn at(b: &[u8], pane: &str) -> (f32, f32) {
        buil::pane_view(b, pane).unwrap().pos
    }

    fn anchors(raw: &[u8]) -> Vec<(String, u64, String)> {
        let y: Byml = Byml::parse(raw).unwrap();
        let Node::Map(maps) = &y.root else { panic!("not a map") };
        let mut out: Vec<(String, u64, String)> = Vec::new();
        for (name, m) in maps {
            for a in m.get(ANCHORS).and_then(Node::as_arr).unwrap_or(&[]) {
                let id: u64 = match a.get("InstanceID").unwrap() {
                    Node::U64(v) => *v,
                    Node::I64(v) => *v as u64,
                    o => panic!("{o:?}"),
                };
                out.push((name.clone(), id, a.get(LOCATION).unwrap().as_str().unwrap().to_string()));
            }
        }
        out
    }

    #[test]
    fn every_dungeon_but_the_training_ground_has_a_pin() {
        let none: Vec<&str> = (0..DUNGEONS.len()).filter(|d| pin(*d).is_none()).map(|d| DUNGEONS[d].map).collect();
        assert_eq!(none, ["GerudoTrainingGround"]);
        assert!(UNNAMED.iter().all(|(_, m)| DUNGEONS.iter().any(|c| c.map == *m)));
    }

    #[test]
    fn feat_unmoved_entrances_leave_the_maps_alone() {
        let Some(mut rf) = real() else { return };
        let mut late: Vec<Out> = Vec::new();
        stage(&mut rf, &BM::new(), &mut late, P::new(NO_WORK)).unwrap();
        staged(&mut rf, &Layout::vanilla(), &mut late);
        assert!(late.is_empty());
    }

    #[test]
    fn feat_the_world_map_shows_each_dungeon_at_its_new_entrance() {
        let Some(mut rf) = real() else { return };
        let before: Vec<u8> = rf.read_zs(UI).unwrap();
        let old: Vec<u8> = worlds(&before).remove(0);
        for l in [turned(), swapped(&[("Deku Tree", "Fire Temple"), ("Forest Temple", "Dodongos Cavern")])] {
            let mut late: Vec<Out> = Vec::new();
            staged(&mut rf, &l, &mut late);
            let after: Vec<u8> = raw_of(&mut rf, &late, UI);
            assert_eq!(before.len(), after.len());
            let (a, b): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&before).unwrap(), sarc::parse(&after).unwrap());
            assert_eq!(a.len(), b.len());
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.name, y.name);
                assert_eq!(x.data == y.data, x.name != WORLD, "{}", x.name);
            }
            let maps: Vec<Vec<u8>> = worlds(&after);
            assert_eq!(maps.len(), COPIES);
            for m in &maps {
                buil::verify_buil(m).unwrap();
                for (spot, d) in l.at.iter().enumerate() {
                    let Some(p) = pin(*d) else { continue };
                    let want: (f32, f32) = pin(spot).map_or((-1736.0, 354.0), |s| at(&old, s));
                    assert_eq!(at(m, p), want, "{} at {}", DUNGEONS[*d].name, DUNGEONS[spot].name);
                }
                for n in buil::pane_names(m).unwrap() {
                    if !PINS.iter().any(|(_, p)| *p == n) {
                        assert_eq!(buil::pane_view(m, &n).unwrap(), buil::pane_view(&old, &n).unwrap(), "{n}");
                    }
                }
            }
        }
    }

    #[test]
    fn feat_a_dungeon_at_the_training_ground_sits_beside_the_fortress() {
        let Some(mut rf) = real() else { return };
        let l: Layout = swapped(&[("Gerudo Training Ground", "Water Temple")]);
        let mut late: Vec<Out> = Vec::new();
        staged(&mut rf, &l, &mut late);
        for m in worlds(&raw_of(&mut rf, &late, UI)) {
            assert_eq!(at(&m, FORTRESS), (-2296.0, 194.0));
            assert_eq!(at(&m, "Pa_Water_00"), (-1736.0, 354.0));
        }
    }

    #[test]
    fn a_layout_archive_without_its_four_world_maps_is_refused() {
        let b: Vec<u8> = sarc::write(&[Entry { name: "other.buil".to_string(), data: vec![0; 16] }]).unwrap();
        let e: String = world_map(&b, &turned()).unwrap_err().to_string();
        assert!(e.contains("expected 4 copies") && e.contains("found 0"), "{e}");
    }

    #[test]
    fn feat_the_area_maps_name_the_dungeon_behind_each_entrance() {
        let Some(mut rf) = real() else { return };
        let before: Vec<u8> = rf.read_zs(PARAM).unwrap();
        let old: Vec<(String, u64, String)> = anchors(&before);
        let l: Layout = turned();
        let mut late: Vec<Out> = Vec::new();
        staged(&mut rf, &l, &mut late);
        let after: Vec<u8> = raw_of(&mut rf, &late, PARAM);
        let new: Vec<(String, u64, String)> = anchors(&after);
        assert_eq!(old.len(), new.len());
        let mut changed: Vec<String> = Vec::new();
        for (a, b) in old.iter().zip(&new) {
            assert_eq!((&a.0, a.1), (&b.0, b.1));
            let from: &str = match (a.0.as_str(), a.1) {
                ("ZoraFountain_Child", 1813603768657387001) => "InsideJabuJabuBelly",
                ("ZoraFountain_Adult", 606743428032255364) => "IceCavern",
                _ => &a.2,
            };
            match DUNGEONS.iter().position(|c| c.map == from) {
                Some(s) => {
                    assert_eq!(b.2, DUNGEONS[l.at[s]].map, "{} {}", a.0, a.1);
                    changed.push(a.0.clone());
                }
                None => assert_eq!(a.2, b.2, "{} {}", a.0, a.1),
            }
        }
        assert_eq!(changed.len(), 24);
        changed.sort();
        changed.dedup();
        assert_eq!(changed.len(), 20, "{changed:?}");
        let mut undone: Byml = Byml::parse(&after).unwrap();
        let Node::Map(maps) = &mut undone.root else { panic!("not a map") };
        let mut k: usize = 0;
        for (_, m) in maps.iter_mut() {
            for a in m.get_mut(ANCHORS).and_then(Node::as_arr_mut).into_iter().flatten() {
                a.set(LOCATION, Node::Str(old[k].2.clone()));
                k += 1;
            }
        }
        assert_eq!(undone.root, Byml::parse(&before).unwrap().root);
    }

    #[test]
    fn an_unmoved_entrance_keeps_its_area_map_name() {
        let Some(mut rf) = real() else { return };
        let old: Vec<(String, u64, String)> = anchors(&rf.read_zs(PARAM).unwrap());
        let mut late: Vec<Out> = Vec::new();
        staged(&mut rf, &swapped(&[("Deku Tree", "Fire Temple")]), &mut late);
        let new: Vec<(String, u64, String)> = anchors(&raw_of(&mut rf, &late, PARAM));
        let moved: Vec<(&str, &str)> = old.iter().zip(&new).filter(|(a, b)| a != b).map(|(a, b)| (a.0.as_str(), b.2.as_str())).collect();
        assert_eq!(
            moved,
            [("DeathMountainCrater_Adult", "InsideTheDekuTree"), ("DeathMountainCrater_Child", "InsideTheDekuTree"), ("KokiriForest_Adult", "FireTemple"), ("KokiriForest_Child", "FireTemple")]
        );
    }

    #[test]
    fn feat_the_pins_and_the_low_health_setting_both_reach_the_game() {
        let Some(mut rf) = real() else { return };
        let o: Opts = Opts { low_health: true, ..Opts::default() };
        let mut late: Vec<Out> = crate::qol::stage(&mut rf, &o, &|_| None).unwrap();
        assert_eq!(low_health::FILES.iter().filter(|f| **f == UI).count(), 1);
        let quiet: Vec<Entry> = sarc::parse(&raw_of(&mut rf, &late, UI)).unwrap();
        let mut alone: Vec<Out> = Vec::new();
        staged(&mut rf, &turned(), &mut alone);
        let pins: Vec<Entry> = sarc::parse(&raw_of(&mut rf, &alone, UI)).unwrap();
        staged(&mut rf, &turned(), &mut late);
        crate::staging::once("late", late.iter().map(|o| o.path.as_str())).unwrap();
        let both: Vec<Entry> = sarc::parse(&raw_of(&mut rf, &late, UI)).unwrap();
        let vanilla: Vec<Entry> = sarc::parse(&rf.read_zs(UI).unwrap()).unwrap();
        assert_eq!(both.len(), vanilla.len());
        let mut n: [usize; 2] = [0, 0];
        for (i, e) in both.iter().enumerate() {
            let want: &Entry = if e.name == WORLD { &pins[i] } else { &quiet[i] };
            assert_eq!(e, want, "{}", e.name);
            if e.data != vanilla[i].data {
                n[usize::from(e.name == WORLD)] += 1;
            }
        }
        assert_eq!(n, [8, COPIES]);
    }

    #[test]
    fn a_grown_map_table_grows_its_size_entry() {
        let Some(mut rf) = real() else { return };
        let mut late: Vec<Out> = Vec::new();
        staged(&mut rf, &turned(), &mut late);
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        for o in &late {
            let was: u32 = t.get(&o.path).unwrap();
            crate::staging::grow_out(&mut rf, &mut t, o).unwrap();
            let now: u32 = t.get(&o.path).unwrap();
            eprintln!("{}: {} -> {} bytes, entry {was} -> {now}", o.path, o.old, o.new);
            assert!(now as usize >= was as usize + o.new.saturating_sub(o.old), "{}", o.path);
        }
    }
}
