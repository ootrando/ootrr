use crate::ainb::Ainb;
pub use crate::custom_enemies::pack::{actor_file, actor_param, actor_param_with, pack_of, placed_of, rows, size_new, stage_with, tags, work, write_with, Base, Build, Made};
use crate::error::{Error, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BOOL: usize = 1;
pub const RED: &str = "Enemy_Tektite_Red";
pub const BLUE: &str = "Enemy_Tektite_Blue";
pub const RED_CLONE: &str = "Enemy_C_TektiteRed";
pub const BLUE_CLONE: &str = "Enemy_C_TektiteBlue";
pub const PAIRS: [(&str, &str); 2] = [(RED, RED_CLONE), (BLUE, BLUE_CLONE)];
pub const INDOOR_QUERY: &str = "QueryTargetIsIndoor";
#[cfg(test)]
pub const GRAPHS: [&str; 3] = ["AI/EnemyTektite.brain.LandBattle.module.ainb", "AI/Enemy_Tektite_Red.actionseq.root.ainb", "AI/Enemy_Tektite_Red.utility.root.ainb"];
const RED_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_TektiteRed.json");
const BLUE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_TektiteBlue.json");

pub fn clone_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.0 == g).map(|p| p.1)
}

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn worn(g: &str) -> &str {
    clone_of(g).unwrap_or(g)
}

pub fn plain(g: &str) -> &str {
    base_of(g).unwrap_or(g)
}

pub fn classes(placed: &[&str]) -> Vec<&'static str> {
    PAIRS.iter().filter(|p| placed.contains(&p.1)).map(|p| p.1).collect()
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    placed_of(rf, outs, &PAIRS.map(|p| p.1))
}

pub fn readers(a: &Ainb) -> usize {
    let qs: Vec<usize> = a.find_els(INDOOR_QUERY);
    (0..a.els.len()).map(|i| a.input_ids(i, BOOL).into_iter().filter(|g| a.input(BOOL, *g).is_some_and(|x| qs.iter().any(|q| x.src == *q as i16))).count()).sum()
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        RED_CLONE => RED_RECIPE,
        BLUE_CLONE => BLUE_RECIPE,
        _ => return Err(Error::Msg(format!("tektites: {class} is not one of the clones"))),
    };
    parse(raw).map_err(|e| Error::Msg(format!("tektites recipe for {class}: {e}")))
}

pub fn stage_layered(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    let parsed: Vec<Recipe> = classes.iter().map(|c| {
        let r: Recipe = recipe_for(c)?;
        layers.resolve(&r).map_err(|e| Error::Msg(e.to_string()))
    }).collect::<Res<Vec<Recipe>>>()?;
    let refs: Vec<&Recipe> = parsed.iter().collect();
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_many_layers(rf, have, rst, &refs, layers).map_err(|f| Error::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    stage_layered(rf, have, rst, classes, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    crate::custom_enemies::pack::write_staged_records(rf, pk, rst, "tektites: no size table", |rf, have, t| stage_layered(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::byml::{Byml, Node};
    use crate::difficulty::extras::EXT;
    use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
    use crate::pickup_pack::tag::{Table, TAG};
    use crate::rsizetable;
    use crate::sarc::{self, Entry};
    use crate::zs;

    fn get<'a>(es: &'a [Entry], name: &str) -> Option<&'a Entry> {
        es.iter().find(|e| e.name == name)
    }

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn entries(rf: &mut Romfs, path: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(path).unwrap()).unwrap()
    }

    fn made(rf: &mut Romfs, classes: &[&str]) -> Made {
        let t: Rst = rsizetable::load(rf).unwrap();
        stage(rf, &none, &t, classes).unwrap()
    }

    fn staged_entries(rf: &mut Romfs, m: &Made, class: &str) -> Vec<Entry> {
        let out: &Out = m.outs.iter().find(|o| o.path == pack_of(class)).unwrap();
        sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap()
    }

    #[test]
    fn the_names_map_both_ways_and_unknown_kinds_pass_through() {
        assert_eq!(worn(RED), RED_CLONE);
        assert_eq!(worn(BLUE), BLUE_CLONE);
        assert_eq!(worn("Enemy_Wolfos"), "Enemy_Wolfos");
        assert_eq!(plain(RED_CLONE), RED);
        assert_eq!(plain(BLUE_CLONE), BLUE);
        assert_eq!(plain(RED), RED);
        assert_eq!(classes(&[]), Vec::<&str>::new());
        assert_eq!(classes(&[BLUE_CLONE]), vec![BLUE_CLONE]);
        assert_eq!(classes(&[RED_CLONE, BLUE_CLONE]), vec![RED_CLONE, BLUE_CLONE]);
        assert_eq!(classes(&[RED]), Vec::<&str>::new());
        assert!(PAIRS.iter().all(|p| p.1.starts_with("Enemy_C_Tektite")));
    }

    #[test]
    fn only_the_three_tektite_graphs_read_the_indoor_test_in_the_tektite_packs_and_no_shared_tektite_graph_does() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let global: Vec<Entry> = entries(&mut rf, crate::custom_enemies::leevers::GLOBAL);
        let named = |d: &[u8]| -> bool { d.windows(INDOOR_QUERY.len()).any(|w| w == INDOOR_QUERY.as_bytes()) };
        let others: Vec<&str> = global.iter().filter(|e| e.name.ends_with(".ainb") && named(&e.data)).map(|e| e.name.as_str()).collect();
        eprintln!("shared AI graphs that name the indoor test: {others:?}");
        assert!(!others.iter().any(|n| n.contains("Tektite")), "{others:?}");
        for (from, _) in PAIRS {
            let es: Vec<Entry> = entries(&mut rf, &pack_of(from));
            for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
                assert_eq!(named(&e.data), GRAPHS.contains(&e.name.as_str()), "{from}: {}", e.name);
            }
        }
    }

    #[test]
    fn the_clone_graphs_do_not_read_the_indoor_test_and_keep_every_other_node() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let m: Made = made(&mut rf, &[RED_CLONE, BLUE_CLONE]);
        for (from, class) in PAIRS {
            let base: Vec<Entry> = entries(&mut rf, &pack_of(from));
            let es: Vec<Entry> = staged_entries(&mut rf, &m, class);
            let cloned: Vec<&Entry> = es.iter().filter(|e| e.name.ends_with(".ainb") && !base.iter().any(|b| b.name == e.name)).collect();
            assert!(cloned.len() >= 4, "{class}: expected at least 4 cloned graphs, got {}", cloned.len());
            let mut cleared: usize = 0;
            for e in cloned {
                let new: Ainb = Ainb::parse(&e.data).unwrap();
                assert_eq!(readers(&new), 0, "{from} {}", e.name);
                assert!(audit(&new).is_empty(), "{from} {}", e.name);
                if !new.find_els(INDOOR_QUERY).is_empty() {
                    cleared += 1;
                }
            }
            assert_eq!(cleared, 3, "{class}: expected 3 cleared indoor-query graphs");
        }
    }

    #[test]
    fn the_forced_selector_input_is_the_constant_false_in_the_clone() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let m: Made = made(&mut rf, &[RED_CLONE]);
        let base: Vec<Entry> = entries(&mut rf, &pack_of(RED));
        let es: Vec<Entry> = staged_entries(&mut rf, &m, RED_CLONE);
        let mut checked: usize = 0;
        for g in GRAPHS {
            let old: Ainb = Ainb::parse(&get(&base, g).unwrap().data).unwrap();
            let dst: &Entry = es
                .iter()
                .find(|e| e.name.ends_with(".ainb") && !base.iter().any(|b| b.name == e.name) && Ainb::parse(&e.data).ok().is_some_and(|a| a.els.len() == old.els.len() && !a.find_els(INDOOR_QUERY).is_empty() && a.find_els(INDOOR_QUERY) == old.find_els(INDOOR_QUERY)))
                .unwrap_or_else(|| panic!("missing cloned graph for {g}"));
            let new: Ainb = Ainb::parse(&dst.data).unwrap();
            let q: i16 = old.find_els(INDOOR_QUERY)[0] as i16;
            let mut seen: usize = 0;
            for i in 0..old.els.len() {
                for gi in old.input_ids(i, BOOL) {
                    let Some(x) = old.input(BOOL, gi) else {
                        continue;
                    };
                    if x.src != q {
                        continue;
                    }
                    seen += 1;
                    let name: String = old.s(x.name).to_string();
                    let h: usize = new.find_in(i, BOOL, &name).unwrap();
                    let y: crate::ainb::Input = new.input(BOOL, h).unwrap();
                    assert_eq!(y.src, -1, "{g}");
                    assert_eq!(y.val, vec![0u8; 4], "{g}");
                }
            }
            assert_eq!(seen, 1, "{g}");
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn the_clone_packs_add_their_own_files_and_leave_every_vanilla_file_untouched() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst, &[RED_CLONE, BLUE_CLONE]).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        for (from, class) in PAIRS {
            let base: Vec<Entry> = entries(&mut rf, &pack_of(from));
            let es: Vec<Entry> = staged_entries(&mut rf, &m, class);
            assert!(es.len() >= base.len() + 8, "{class}");
            for b in &base {
                assert_eq!(get(&es, &b.name).unwrap().data, b.data, "{class} mutated {}", b.name);
            }
            assert!(es.iter().any(|e| e.name == actor_file(class)));
            for e in es.iter().filter(|e| !base.iter().any(|b| b.name == e.name)) {
                assert!(m.sizes.iter().any(|(k, _)| k == &e.name), "{class} missing size for {}", e.name);
            }
        }
        assert!(crate::custom_enemies::pack::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }
    }

    #[test]
    fn the_vanilla_tektite_packs_are_never_written_and_the_clones_are_staged_only_when_asked() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let vanilla: Vec<String> = ["Enemy_Tektite_Red", "Enemy_Tektite_Blue"].iter().map(|n| pack_of(n)).collect();
        let m: Made = made(&mut rf, &[RED_CLONE, BLUE_CLONE]);
        assert!(m.outs.iter().all(|o| !vanilla.contains(&o.path)));
        let paths: Vec<&str> = m.outs.iter().map(|o| o.path.as_str()).collect();
        assert!(paths.contains(&pack_of(RED_CLONE).as_str()) && paths.contains(&pack_of(BLUE_CLONE).as_str()));
        let one: Made = made(&mut rf, &[RED_CLONE]);
        let ones: Vec<&str> = one.outs.iter().map(|o| o.path.as_str()).collect();
        assert!(ones.contains(&pack_of(RED_CLONE).as_str()) && !ones.contains(&pack_of(BLUE_CLONE).as_str()));
        let o: crate::difficulty::Opts = crate::difficulty::Opts { mix: crate::enemy_rando::swap_mix::Mix::PureRandom, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "seed").unwrap();
        assert!(!outs.is_empty());
        assert!(outs.iter().all(|x| !vanilla.contains(&x.path) && !x.path.contains("_Indoor")));
    }

    #[test]
    fn the_actor_rows_and_tags_of_the_clones_follow_their_bases() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let m: Made = made(&mut rf, &[RED_CLONE, BLUE_CLONE]);
        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let t: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        for (from, class) in PAIRS {
            assert!(rows::find(&info, class).is_some() && rows::find(&game, class).is_some() && rows::find(&info, from).is_some(), "{class}");
            assert_eq!(t.tags_of(class), t.tags_of(from));
        }
    }

    #[test]
    fn the_edit_is_the_same_every_time() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let a: Made = made(&mut rf, &[RED_CLONE, BLUE_CLONE]);
        let b: Made = made(&mut rf, &[RED_CLONE, BLUE_CLONE]);
        assert!(a.outs.iter().zip(b.outs.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
        assert_eq!(a.sizes, b.sizes);
    }

    fn gyaml_of(a: &Node) -> String {
        a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    #[test]
    fn more_enemies_places_the_clones_and_the_pipeline_stages_them_when_they_are_placed() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { extra: 400, ..crate::difficulty::Opts::default() };
        let outs: Vec<Out> = crate::difficulty::stage(&mut rf, &o, &none, "tek-more").unwrap();
        let mut plain: usize = 0;
        let mut worn_n: usize = 0;
        for x in outs.iter().filter(|x| x.path.starts_with("Banc/") && x.path.ends_with(EXT)) {
            let y: Byml = Byml::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                let g: String = gyaml_of(a);
                plain += usize::from(g == RED || g == BLUE);
                worn_n += usize::from(g == RED_CLONE || g == BLUE_CLONE);
            }
        }
        let got: Vec<&str> = placed(&mut rf, &outs).unwrap();
        eprintln!("More enemies 5x: {worn_n} clone Tektites placed, {plain} vanilla Tektites left in the edited maps, clones staged: {got:?}");
        assert_eq!(got.is_empty(), worn_n == 0);
    }

    #[test]
    fn a_map_that_names_a_clone_makes_it_placed() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let f: &str = "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs";
        let mut y: Byml = rf.read_byml(f).unwrap();
        assert!(placed(&mut rf, &[]).unwrap().is_empty());
        let raw: Vec<u8> = y.write().unwrap();
        let plain_out: Out = Out { path: f.to_string(), old: 0, new: raw.len(), z: zs::compress_raw(&raw, Some(crate::staging::BANC_DICT)).unwrap() };
        assert!(placed(&mut rf, &[plain_out]).unwrap().is_empty());
        let list: &mut Vec<Node> = y.root.get_mut("Actors").and_then(|l| l.as_arr_mut()).unwrap();
        let mut a: Node = list[0].clone();
        a.set("Gyaml", Node::Str(BLUE_CLONE.to_string()));
        list.push(a);
        let raw2: Vec<u8> = y.write().unwrap();
        let out: Out = Out { path: f.to_string(), old: 0, new: raw2.len(), z: zs::compress_raw(&raw2, Some(crate::staging::BANC_DICT)).unwrap() };
        assert_eq!(placed(&mut rf, &[out]).unwrap(), vec![BLUE_CLONE]);
    }
}
