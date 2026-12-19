use std::path::PathBuf as PB;

use crate::byml::{Byml, Node};
use crate::custom_enemies::pack::current;
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::pickup_pack::rows::{self, GAME_ACTOR_INFO};
use crate::pickup_pack::tag::{Table, TAG};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::staging::Out;
use crate::zs;

pub const NONE: &str = "none";
pub const FLAG: &str = "IsAppearWithGlassTruth";
pub const BIT: &str = "AppearWithGlassTruth";
pub const ENEMY: &str = "Enemy_";
pub const NOTE: &str = "No enemy needs the Lens of Truth to be seen: the Keese, Skulltulas and Floormasters that only show through the Lens, and Bongo Bongo, are seen without it. Logic still asks for the Lens where it did.";

pub fn lens_only_enemies(game: &Byml) -> Vec<String> {
    game.root.as_arr().unwrap_or(&[]).iter().filter(|r| r.get(FLAG) == Some(&Node::Bool(true))).filter_map(rows::id).filter(|n| n.starts_with(ENEMY)).map(str::to_string).collect()
}

pub fn clear(game: &mut Byml, tag: &mut Table) -> Res<Vec<String>> {
    let names: Vec<String> = lens_only_enemies(game);
    let rs: &mut Vec<Node> = game.root.as_arr_mut().ok_or(E::Format("invisible enemies: GameActorInfo is not a row list"))?;
    for r in rs.iter_mut().filter(|r| rows::id(r).is_some_and(|i| names.iter().any(|n| n == i))) {
        r.set(FLAG, Node::Bool(false));
    }
    for n in &names {
        let own: Vec<String> = tag.tags_of(n);
        if own.iter().any(|t| t == BIT) {
            let kept: Vec<String> = own.into_iter().filter(|t| t != BIT).collect();
            tag.insert(n, &kept)?;
        }
    }
    Ok(names)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>) -> Res<Vec<Out>> {
    let (graw, gid): (Vec<u8>, u32) = current(rf, have, GAME_ACTOR_INFO)?;
    let (traw, tid): (Vec<u8>, u32) = current(rf, have, TAG)?;
    let mut game: Byml = Byml::parse(&graw)?;
    let mut tag: Table = Table::parse(&traw)?;
    if clear(&mut game, &mut tag)?.is_empty() {
        return Err(E::Format("invisible enemies: no enemy in GameActorInfo needs the Lens, the game files differ"));
    }
    let gout: Vec<u8> = game.write()?;
    let tout: Vec<u8> = tag.write()?;
    Ok(vec![
        Out { path: GAME_ACTOR_INFO.to_string(), z: zs::compress_raw(&gout, Some(gid))?, old: graw.len(), new: gout.len() },
        Out { path: TAG.to_string(), z: zs::compress_raw(&tout, Some(tid))?, old: traw.len(), new: tout.len() },
    ])
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    let root: PB = pk.work.join("romfs");
    let outs: Vec<Out> = crate::staging::with_staged(&root, |have| stage(rf, have))?;
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("invisible enemies: no size table"))?;
    for o in &outs {
        pk.write_romfs(&o.path, &o.z)?;
        crate::staging::grow_out(rf, t, o)?;
    }
    Ok(outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom_enemies::pack::Made;
    use crate::difficulty::size_clone::build_clones;
    use crate::difficulty::size_data::{table, SizeSpec, SizeTable, Tier};
    use crate::difficulty::size_place::STAGED;

    const KINDS: [&str; 5] = ["Enemy_DungeonBoss_BongoBongo", "Enemy_Floormaster_Little_Truth", "Enemy_Floormaster_Truth", "Enemy_Keese_Truth", "Enemy_Skulltula_Truth"];
    const GUIDE: &str = "Npc_GuidePoe_Adult";

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn tables(rf: &mut Romfs, outs: &[Out]) -> (Byml, Table) {
        let at = |p: &str| -> Vec<u8> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()).unwrap() };
        let g: Byml = Byml::parse(&rf.zs.decompress(&at(GAME_ACTOR_INFO)).unwrap()).unwrap();
        let t: Table = Table::parse(&rf.zs.decompress(&at(TAG)).unwrap()).unwrap();
        (g, t)
    }

    fn lens_bits(t: &Table, n: &str) -> bool {
        t.tags_of(n).iter().any(|x| x == BIT)
    }

    fn row(y: &Byml, n: &str) -> Node {
        rows::find(y, n).cloned().unwrap()
    }

    #[test]
    fn feat_none_shows_only_the_lens_enemies_of_the_game() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let g0: Byml = rf.read_byml(GAME_ACTOR_INFO).unwrap();
        let t0: Table = Table::parse(&rf.read_zs(TAG).unwrap()).unwrap();
        let mut got: Vec<String> = lens_only_enemies(&g0);
        got.sort();
        println!("lens-only enemies: {got:?}");
        assert_eq!(got, KINDS.to_vec());
        assert!(!got.iter().any(|n| n == GUIDE));
        assert_eq!(row(&g0, GUIDE).get(FLAG), Some(&Node::Bool(true)));
        assert!(lens_bits(&t0, GUIDE));
        for k in KINDS {
            assert!(lens_bits(&t0, k), "{k}");
        }
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let outs: Vec<Out> = stage(&mut rf, &none).unwrap();
        assert_eq!(outs.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), vec![GAME_ACTOR_INFO, TAG]);
        let (g1, t1): (Byml, Table) = tables(&mut rf, &outs);
        let rs0: &[Node] = g0.root.as_arr().unwrap();
        let rs1: &[Node] = g1.root.as_arr().unwrap();
        assert_eq!(rs0.len(), rs1.len());
        let mut changed: Vec<String> = Vec::new();
        for (a, b) in rs0.iter().zip(rs1) {
            let n: &str = rows::id(a).unwrap();
            assert_eq!(Some(n), rows::id(b));
            if n.starts_with(ENEMY) {
                assert_ne!(b.get(FLAG), Some(&Node::Bool(true)), "{n}");
            }
            if a != b {
                let mut back: Node = b.clone();
                back.set(FLAG, Node::Bool(true));
                assert_eq!(&back, a, "{n} changed more than its lens flag");
                changed.push(n.to_string());
            }
        }
        changed.sort();
        assert_eq!(changed, KINDS.to_vec());
        assert_eq!((t0.paths.clone(), t0.tags.clone()), (t1.paths.clone(), t1.tags.clone()));
        let w: usize = t0.tags.len();
        let bit: usize = t0.tags.iter().position(|x| x == BIT).unwrap();
        let mut flipped: Vec<String> = Vec::new();
        for (i, p) in t0.paths.iter().enumerate() {
            if p[1].starts_with(ENEMY) {
                assert!(!t1.bits[i * w + bit], "{}", p[1]);
            }
            for c in 0..w {
                if t0.bits[i * w + c] != t1.bits[i * w + c] {
                    assert_eq!(c, bit, "{} lost another tag", p[1]);
                    flipped.push(p[1].clone());
                }
            }
        }
        flipped.sort();
        assert_eq!(flipped, KINDS.to_vec());
        assert_eq!(row(&g1, GUIDE), row(&g0, GUIDE));
        assert!(lens_bits(&t1, GUIDE));
    }

    #[test]
    fn feat_none_shows_the_lens_size_clones_made_before_it() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let st: &SizeTable = table().unwrap();
        let reqs: Vec<(&str, &SizeSpec)> = ["Enemy_Keese_Truth", "Enemy_Floormaster_Truth"].iter().map(|k| (*k, st.spec(k, Tier::Xs).unwrap())).collect();
        let clones: Vec<String> = reqs.iter().map(|(_, s)| s.actor.clone()).collect();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let m: Made = build_clones(&mut rf, &none, &rst, &reqs, STAGED).unwrap();
        crate::custom_enemies::pack::sized(&mut rf, &mut rst, &m).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { m.outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        let (g0, t0): (Byml, Table) = tables(&mut rf, &m.outs);
        for c in &clones {
            assert_eq!(row(&g0, c).get(FLAG), Some(&Node::Bool(true)), "{c}");
            assert!(lens_bits(&t0, c), "{c}");
        }
        let outs: Vec<Out> = stage(&mut rf, &have).unwrap();
        let (g1, t1): (Byml, Table) = tables(&mut rf, &outs);
        for c in &clones {
            assert_eq!(row(&g1, c).get(FLAG), Some(&Node::Bool(false)), "{c}");
            assert!(!lens_bits(&t1, c), "{c}");
            assert!(lens_only_enemies(&g0).contains(c));
        }
        assert!(lens_only_enemies(&g1).is_empty());
    }

    #[test]
    fn feat_a_none_build_with_random_sizes_shows_every_lens_enemy_in_the_final_tables() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::difficulty::INVISIBLE, crate::settings::Value::s(NONE)).unwrap();
        s.set(crate::difficulty::RANDOM_SIZES, crate::settings::Value::Bool(true)).unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "invisible enemies none", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = std::env::temp_dir().join("oie-none");
        let _ = std::fs::remove_dir_all(&load);
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &root, &load, "ootrr-invisible", crate::modpack::Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let at = |p: &str| -> Vec<u8> { std::fs::read(p.split('/').fold(b.root.join("romfs"), |a, x| a.join(x))).unwrap() };
        let gy: Byml = Byml::parse(&rf.zs.decompress(&at(GAME_ACTOR_INFO)).unwrap()).unwrap();
        let t: Table = Table::parse(&rf.zs.decompress(&at(TAG)).unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&load);
        let shown: Vec<String> = lens_only_enemies(&gy);
        assert!(shown.is_empty(), "{shown:?}");
        let tagged: Vec<String> = t.paths.iter().map(|p| p[1].clone()).filter(|n| n.starts_with(ENEMY) && lens_bits(&t, n)).collect();
        assert!(tagged.is_empty(), "{tagged:?}");
        let clones: Vec<&str> = gy.root.as_arr().unwrap().iter().filter_map(rows::id).filter(|n| n.starts_with("Enemy_C_") && n.ends_with("_Truth")).collect();
        println!("lens size clones in the build: {clones:?}");
        assert!(!clones.is_empty());
        assert_eq!(row(&gy, GUIDE).get(FLAG), Some(&Node::Bool(true)));
        assert!(lens_bits(&t, GUIDE));
    }
}
