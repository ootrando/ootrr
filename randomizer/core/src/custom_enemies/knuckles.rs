use crate::byml::Node;
use crate::custom_enemies::pack::{self as pk, Made};
use crate::custom_enemies::tektites;
use crate::difficulty::wake;
use crate::error::{Error, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const PAIRS: [(&str, &str); 3] = [
    ("Enemy_IronKnuckle_Silver", "Enemy_C_KnuckleSilver"),
    ("Enemy_IronKnuckle_Black", "Enemy_C_KnuckleBlack"),
    ("Enemy_IronKnuckle_White", "Enemy_C_KnuckleWhite"),
];
const SILVER_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_KnuckleSilver.json");
const BLACK_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_KnuckleBlack.json");
const WHITE_RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_KnuckleWhite.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn origin(g: &str) -> &str {
    base_of(g).unwrap_or(g)
}

pub fn copies() -> Vec<&'static str> {
    PAIRS.iter().map(|p| p.1).collect()
}

pub fn shape() -> Vec<(String, Node)> {
    vec![(wake::KEY.to_string(), Node::Bool(true))]
}

fn recipe_for(class: &str) -> Res<Recipe> {
    let raw: &str = match class {
        "Enemy_C_KnuckleSilver" => SILVER_RECIPE,
        "Enemy_C_KnuckleBlack" => BLACK_RECIPE,
        "Enemy_C_KnuckleWhite" => WHITE_RECIPE,
        _ => return Err(Error::Msg(format!("iron knuckle copies: {class} is not a knuckle copy"))),
    };
    parse(raw).map_err(|e| Error::Msg(format!("iron knuckle copies recipe for {class}: {e}")))
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], layers: &Layers) -> Res<Made> {
    let parsed: Vec<Recipe> = classes.iter().map(|c| {
        let r: Recipe = recipe_for(c)?;
        layers.resolve(&r).map_err(|e| Error::Msg(e.to_string()))
    }).collect::<Res<_>>()?;
    let refs: Vec<&Recipe> = parsed.iter().collect();
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_many_layers(rf, have, rst, &refs, layers).map_err(|f| Error::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str], enhanced: bool) -> Res<Made> {
    stage_with(rf, have, rst, classes, &Layers::enhanced(enhanced))
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    tektites::placed_of(rf, outs, &copies())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if classes.is_empty() {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk, rst, "iron knuckle copies: no size table", |rf, have, t| stage_with(rf, have, t, classes, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::Byml;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};
    use crate::zs;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn each_copy_names_its_base_and_the_bases_pass_through() {
        for (b, c) in PAIRS {
            assert_eq!(base_of(c), Some(b));
            assert_eq!(origin(c), b);
            assert_eq!(origin(b), b);
            assert!(c.starts_with("Enemy_C_Knuckle") && crate::enemy_rando::data::data().unwrap().kind(c).is_some_and(|k| k.can_be_randomly_placed));
        }
        assert_eq!(base_of("Enemy_IronKnuckle_Silver"), None);
        assert_eq!(shape(), vec![(wake::KEY.to_string(), Node::Bool(true))]);
    }

    #[test]
    fn each_copy_kind_takes_its_kill_booleans_rank_body_needs_and_room_cap_from_its_base() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        for (b, c) in PAIRS {
            let (k, v) = (d.kind(c).unwrap(), d.kind(b).unwrap());
            assert!(k.can_be_randomly_placed && !v.can_be_randomly_placed, "{c}");
            assert_eq!(k.base.as_deref(), Some(b));
            assert_eq!((k.dies_by.clone(), k.rank, k.can_kill.clone(), k.soul.clone(), k.body.clone(), k.needs.clone()), (v.dies_by.clone(), v.rank, v.can_kill.clone(), v.soul.clone(), v.body.clone(), v.needs.clone()), "{c}");
            assert!(k.outputs.as_ref().is_some_and(|o| o.iter().any(|x| x == "Dead") && o.iter().any(|x| x == "Logic_Alive")), "{c}");
        }
    }

    #[test]
    fn a_copy_pack_is_its_base_pack_with_the_wake_edit_and_its_own_actor_file_and_the_vanilla_packs_are_never_written() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t, &copies(), false).unwrap();
        assert!(m.grown.is_empty());
        for (b, c) in PAIRS {
            assert!(!m.outs.iter().any(|o| o.path == tektites::pack_of(b)), "{b}");
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&tektites::pack_of(b)).unwrap()).unwrap();
            let o: &Out = m.outs.iter().find(|o| o.path == tektites::pack_of(c)).unwrap();
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            for e in &was {
                assert_eq!(sarc::get(&now, &e.name).unwrap().data, e.data, "{c} mutated {}", e.name);
            }
            let sit_e: &Entry = now
                .iter()
                .find(|e| e.name.contains(".action.Sit.module.ainb") && e.name != wake::SIT)
                .unwrap_or_else(|| panic!("{c}: missing cloned Sit module"));
            let sit: Ainb = Ainb::parse(&sit_e.data).unwrap();
            assert!(audit(&sit).is_empty(), "{c}: {:?}", audit(&sit));
            assert!(sit.find_els("QueryBlackboardGetBoolNoError").iter().any(|q| sit.prop_str(*q, "BlackboardKey") == Some(wake::KEY)), "{c}");
            let tbl_e: &Entry = now
                .iter()
                .find(|e| e.name.contains("BlackboardParamTable") && e.name.contains(c))
                .unwrap_or_else(|| panic!("{c}: missing cloned BlackboardParamTable"));
            let tbl: Byml = Byml::parse(&tbl_e.data).unwrap();
            let rows: &[Node] = tbl.root.get(wake::BOOLS).and_then(Node::as_arr).unwrap();
            assert!(rows.iter().any(|r| r.get("BBKey").and_then(Node::as_str) == Some(wake::KEY)), "{c}");
            let a: Byml = Byml::parse(&sarc::get(&now, &tektites::actor_file(c)).unwrap().data).unwrap();
            assert_eq!(a.root.get("$parent").and_then(Node::as_str), Some(format!("Work/Actor/{b}.engine__actor__ActorParam.gyml").as_str()));
            assert!(a.root.get("Components").and_then(|cp| cp.get("BSARef")).and_then(Node::as_str).is_some_and(|s| s.contains(c)), "{c}");
            assert!(a.root.get("Components").and_then(|cp| cp.get("BlackboardRef")).and_then(Node::as_str).is_some_and(|s| s.contains(c)), "{c}");
        }
        assert!(pk::sized(&mut rf, &mut t, &m).unwrap() >= m.sizes.len());
    }

    #[test]
    fn a_copy_pack_is_refused_when_the_base_pack_is_not_a_knight_pack() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let other: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Stalfos.pack.zs").unwrap()).unwrap();
        let mut r: Recipe = recipe_for("Enemy_C_KnuckleSilver").unwrap();
        r.base = "Enemy_Stalfos".to_string();
        assert!(fa::apply(&other, &r, &mut rf).is_err());
    }

    #[test]
    fn a_silver_pack_more_enemies_already_woke_gives_a_valid_woken_copy() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let orig_z: Vec<u8> = rf.read(wake::PACK).unwrap();
        let mut woke: Vec<Entry> = sarc::parse(&rf.zs.decompress(&orig_z).unwrap()).unwrap();
        wake::patch_entries(&mut woke).unwrap();
        let woke_z: Vec<u8> = zs::compress_raw(&sarc::write(&woke).unwrap(), zs::dict_of(&orig_z)).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { (p == wake::PACK).then(|| woke_z.clone()) };
        let m: Made = stage(&mut rf, &have, &t, &[PAIRS[0].1], false).unwrap();
        let o: &Out = m.outs.iter().find(|o| o.path == tektites::pack_of(PAIRS[0].1)).unwrap();
        let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
        let sit_e: &Entry = now.iter().find(|e| e.name.contains(".action.Sit.module.ainb") && e.name != wake::SIT).unwrap();
        let sit: Ainb = Ainb::parse(&sit_e.data).unwrap();
        assert!(audit(&sit).is_empty(), "{:?}", audit(&sit));
        assert_eq!(sit.find_els("QueryBlackboardGetBoolNoError").iter().filter(|&&q| sit.prop_str(q, "BlackboardKey") == Some(wake::KEY)).count(), 1);
    }
}
