use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::msbt::Msbt;
use crate::pickup_pack::actor::{own_name_ref, pouch_file, NAME_REF, POUCH_REF};
use crate::pickup_pack::closure::{actor_file, local};
use crate::pickup_pack::pack_of;
use crate::pickup_pack::rows::{self, ACTOR_INFO, ACTOR_NAME, GAME_ACTOR_INFO, POUCH_INFO, ROW_ID};
use crate::pickup_pack::sizes::{file_size, pack_size};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst, TABLE_PATH};
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::slice::edit::Built;
use crate::slice::silver::CONTENT;
use crate::slice::silver_box::{load, quiet_check, quiet_of, quiet_row, write, FMDB, HEAPS, MAX_NAME, MODEL_REF, PLAIN, QUIET, RUPEE_POUCH, TABLES, TINTS, TINT_NAME};
use crate::zs;

pub const NAME: &str = "TBox_Shovel";
pub const LOOK: &str = "Land_GerudoValley_TentProp_B_06";
pub const TEXT: &str = "You found the Shovel! Grottos are open to you now.";
pub const LABEL: &str = "Shovel";
pub const SCALE: f32 = 0.35;
pub const SCALE_KEY: &str = "DebugModelScale";

pub fn model_file(look: &str) -> String {
    format!("Component/ModelInfo/{look}.engine__component__ModelInfo.bgyml")
}

pub fn fresh() -> [String; 2] {
    [actor_file(NAME), pouch_file(NAME)]
}

pub fn model_of(raw: &[u8], look: &str) -> Res<Option<Vec<u8>>> {
    let es: Vec<sarc::Entry> = sarc::parse(raw)?;
    Ok(sarc::get(&es, &model_file(look)).map(|e| e.data.clone()))
}

pub fn scaled(model: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(model)?;
    y.root.set(SCALE_KEY, Node::Map(["X", "Y", "Z"].iter().map(|k| (k.to_string(), Node::F32(SCALE))).collect()));
    y.write()
}

pub fn clone_pack(raw: &[u8], quiet: &[u8], model: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let from: String = actor_file(CONTENT);
    let mut y: Byml = Byml::parse(&sarc::get(&es, &from).ok_or_else(|| E::Msg(format!("shovel: {CONTENT} has no actor parameter file")))?.data)?;
    let c: &mut Node = y.root.get_mut("Components").ok_or_else(|| E::Msg(format!("shovel: {CONTENT} has no components")))?;
    if c.get(POUCH_REF).and_then(Node::as_str) != Some(local(RUPEE_POUCH).as_str()) {
        return Err(E::Msg(format!("shovel: {CONTENT} does not name {RUPEE_POUCH}, the game files differ")));
    }
    let m: String = model_file(NAME);
    c.set(NAME_REF, Node::Str(own_name_ref(NAME)));
    c.set(POUCH_REF, Node::Str(local(&pouch_file(NAME))));
    c.set(MODEL_REF, Node::Str(local(&m)));
    es.retain(|e| e.name != from && e.name != RUPEE_POUCH);
    sarc::set(&mut es, &actor_file(NAME), y.write()?);
    sarc::set(&mut es, &pouch_file(NAME), crate::slice::silver_box::pouch(quiet, NAME)?);
    sarc::set(&mut es, &m, scaled(model)?);
    sarc::write(&es)
}

pub fn add_rows(tables: &mut [Vec<u8>; 3], look: &str) -> Res<()> {
    for (i, t) in TABLES.iter().enumerate() {
        let mut y: Byml = Byml::parse(&tables[i])?;
        if rows::find(&y, NAME).is_some() {
            return Err(E::Msg(format!("shovel: {NAME} already has a row in {t}, a second patch is refused")));
        }
        let mut r: Node = rows::need(&y, CONTENT, t)?.clone();
        r.set(ROW_ID, Node::Str(NAME.to_string()));
        if *t == ACTOR_INFO {
            r.set(ACTOR_NAME, Node::Str(NAME.to_string()));
            let like: Node = rows::need(&y, PLAIN, t)?.clone();
            let fmdb: Node = rows::need(&y, look, t)?.get(FMDB).cloned().ok_or_else(|| E::Msg(format!("shovel: {look} names no model")))?;
            r.set(FMDB, fmdb);
            r.remove(TINT_NAME);
            for k in HEAPS {
                let v: Node = like.get(k).cloned().ok_or_else(|| E::Msg(format!("shovel: {PLAIN} has no {k}")))?;
                r.set(k, v);
            }
        }
        if *t == GAME_ACTOR_INFO {
            r.remove(TINTS);
        }
        if *t == POUCH_INFO {
            quiet_row(&mut r);
        }
        rows::insert(&mut y, r)?;
        tables[i] = y.write()?;
    }
    Ok(())
}

pub fn put_texts(m: &mut Msbt) -> Res<()> {
    m.put_markup(&format!("{NAME}_Name"), LABEL)?;
    m.put_markup(&format!("{NAME}_GetMessage"), TEXT)?;
    let cap: Vec<u8> = m.raw(&format!("{QUIET}_GetCaption")).map(|x| x.to_vec()).ok_or_else(|| E::Msg(format!("shovel: {QUIET} has no get caption")))?;
    let label: String = format!("{NAME}_GetCaption");
    if m.raw(&label).is_none() {
        m.add_raw(&label, cap)?;
    }
    Ok(())
}

fn has_row(tables: &[Vec<u8>; 3], look: &str) -> Res<bool> {
    let y: Byml = Byml::parse(&tables[0])?;
    Ok(rows::find(&y, look).and_then(|r| r.get(FMDB)).is_some())
}

fn pick(rf: &mut Romfs, tables: &[Vec<u8>; 3]) -> Res<(&'static str, Vec<u8>)> {
    if !has_row(tables, LOOK)? {
        return Err(E::Msg(format!("shovel: the actor table has no model row for {LOOK}, the game files differ")));
    }
    let m: Vec<u8> = model_of(&rf.read_zs(&pack_of(LOOK))?, LOOK)?.ok_or_else(|| E::Msg(format!("shovel: {LOOK} has no model parameters, the game files differ")))?;
    Ok((LOOK, m))
}

pub fn stage(rf: &mut Romfs, base: &P) -> Res<&'static str> {
    if NAME.len() > MAX_NAME {
        return Err(E::Msg(format!("shovel: the chest content name {NAME} is too long")));
    }
    let tp: PB = base.join(TABLE_PATH);
    let mut rst: Rst = if tp.is_file() { Rst::parse(&rf.zs.decompress(&fs::read(&tp)?)?)? } else { rsizetable::load(rf)? };
    let mut tables: [Vec<u8>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut dicts: [Option<u32>; 3] = [None; 3];
    for (i, t) in TABLES.iter().enumerate() {
        (tables[i], dicts[i]) = load(rf, base, t)?;
    }
    let (look, model): (&'static str, Vec<u8>) = pick(rf, &tables)?;
    let vz: Vec<u8> = rf.read(&pack_of(CONTENT))?;
    let vanilla: Vec<u8> = rf.zs.decompress(&vz)?;
    let peers: Vec<(String, usize)> = sarc::parse(&vanilla)?.into_iter().map(|e| (e.name, e.data.len())).collect();
    let quiet: Vec<u8> = quiet_of(&rf.read_zs(&pack_of(QUIET))?)?;
    let raw: Vec<u8> = clone_pack(&vanilla, &quiet, &model)?;
    let es: Vec<sarc::Entry> = sarc::parse(&raw)?;
    for path in fresh() {
        let len: usize = sarc::get(&es, &path).map(|e| e.data.len()).ok_or_else(|| E::Msg(format!("shovel: {NAME} lacks {path}")))?;
        rst.set_size(&path, file_size(&rst, &peers, &path, len)?)?;
    }
    let m: String = model_file(NAME);
    let len: usize = sarc::get(&es, &m).map(|e| e.data.len()).ok_or_else(|| E::Msg(format!("shovel: {NAME} lacks {m}")))?;
    rst.set_size(&m, file_size(&rst, &peers, &m, len)?)?;
    rst.set_size(&pack_of(NAME), pack_size(raw.len())?)?;
    write(base, &pack_of(NAME), &raw, zs::dict_of(&vz))?;
    add_rows(&mut tables, look)?;
    for (i, t) in TABLES.iter().enumerate() {
        write(base, t, &tables[i], dicts[i])?;
    }
    if let Some(d) = tp.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&tp, rst.to_zs()?)?;
    Ok(look)
}

pub fn check(rf: &mut Romfs, base: &P, look: &str) -> Res<()> {
    let rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(base.join(TABLE_PATH))?)?)?;
    let mut ys: Vec<Byml> = Vec::new();
    for t in TABLES {
        ys.push(Byml::parse(&load(rf, base, t)?.0)?);
    }
    let raw: Vec<u8> = rf.zs.decompress(&fs::read(base.join(pack_of(NAME)))?)?;
    if rst.get(&pack_of(NAME)) != Some(pack_size(raw.len())?) {
        return Err(E::Msg(format!("shovel: {NAME} has the wrong size table entry")));
    }
    let es: Vec<sarc::Entry> = sarc::parse(&raw)?;
    let y: Byml = Byml::parse(&sarc::get(&es, &actor_file(NAME)).ok_or_else(|| E::Msg(format!("shovel: {NAME} has no actor parameter file")))?.data)?;
    let c: Option<&Node> = y.root.get("Components");
    let text = |k: &str| c.and_then(|c| c.get(k)).and_then(Node::as_str).map(str::to_string);
    let m: String = model_file(NAME);
    if text(MODEL_REF) != Some(local(&m)) || sarc::get(&es, &m).is_none() || rst.get(&m).is_none() {
        return Err(E::Msg(format!("shovel: {NAME} does not show the {look} model")));
    }
    if text(NAME_REF) != Some(own_name_ref(NAME)) || text(POUCH_REF) != Some(local(&pouch_file(NAME))) {
        return Err(E::Msg(format!("shovel: {NAME} does not name its own name and pouch files")));
    }
    for path in fresh() {
        if rst.get(&path).is_none() {
            return Err(E::Msg(format!("shovel: {path} has no size table entry")));
        }
    }
    quiet_check(&es, &ys[2], NAME)?;
    if rows::find(&ys[0], NAME).and_then(|r| r.get(ACTOR_NAME)).and_then(Node::as_str) != Some(NAME) {
        return Err(E::Msg(format!("shovel: {NAME} does not name itself in the actor table")));
    }
    for (i, t) in TABLES.iter().enumerate() {
        if rows::find(&ys[i], NAME).is_none() {
            return Err(E::Msg(format!("shovel: {NAME} has no row in {t}")));
        }
    }
    for y in &ys {
        if !rows::sorted(y)? {
            return Err(E::Format("shovel: an actor table is no longer sorted"));
        }
    }
    Ok(())
}

pub fn after(seed: &SeedFile, romfs: &P, mut b: Built) -> Res<Built> {
    let d: Data = Data::load()?;
    if crate::shovel::chest::grants(&d, seed)?.is_empty() {
        return Ok(b);
    }
    let mut rf: Romfs = Romfs::open(romfs)?;
    let base: PB = b.root.join("romfs");
    let look: &str = stage(&mut rf, &base)?;
    check(&mut rf, &base, look)?;
    b.counts.files += 1;
    b.report.push_str(&format!("The Shovel chest uses its own chest content actor {NAME}: a copy of the green rupee's with the {look} model, as its own pouch item that adds nothing, whose get window says the Shovel line.\n"));
    Ok(b)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;
    use std::fs;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfevfl::{Bf, Flow};
    use crate::byml::{Byml, Node};
    use crate::dungeon_credit::{sound, DROP};
    use crate::msbt;
    use crate::pickup_pack::actor::{own_name_ref, pouch_file, NAME_REF, POUCH_ACTOR, POUCH_REF};
    use crate::pickup_pack::closure::{actor_file, local, work};
    use crate::pickup_pack::pack_of;
    use crate::pickup_pack::rows::{self, ROW_ID};
    use crate::pickup_pack::sizes::pack_size;
    use crate::placement::hash_of;
    use crate::progressive::{Size, BIG_FLOW, SETTING_TABLE, SMALL_FLOW};
    use crate::romfs::Romfs;
    use crate::rsizetable::{Rst, TABLE_PATH};
    use crate::sarc;
    use crate::settings::{Settings, Value};
    use crate::shovel::chest::{event_name, ENTRY};
    use crate::shovel::{ITEM, SETTING};
    use crate::slice::data::Data;
    use crate::slice::edit::BuildCounts;
    use crate::slice::generate::{generate_data, GenOpts, Generated};
    use crate::slice::silver_box::{load, quiet_check, quiet_of, MAX_NAME, MODEL_REF, QUIET, RUPEE_PARAM, RUPEE_POUCH, SPECIAL, TABLES};

    const GREEN: &str = "TBox_Rupee_Green";

    fn root() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::path();
        if p.join("Pack").join("ZsDic.pack.zs").is_file() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn with(on: bool) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::Bool(on)).unwrap();
        s
    }

    fn top() -> PB {
        PB::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("target")
    }

    fn text<'a>(n: &'a Node, k: &str) -> &'a str {
        n.get(k).and_then(|v| v.as_str()).unwrap_or("")
    }

    fn model(rf: &mut Romfs) -> Vec<u8> {
        let es: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&pack_of(LOOK)).unwrap()).unwrap();
        sarc::get(&es, &model_file(LOOK)).map(|e| e.data.clone()).unwrap_or_else(|| panic!("{LOOK} has no model info"))
    }

    fn components(es: &[sarc::Entry]) -> Node {
        let y: Byml = Byml::parse(&sarc::get(es, &actor_file(NAME)).unwrap_or_else(|| panic!("no actor file for {NAME}")).data).unwrap();
        y.root.get("Components").cloned().unwrap()
    }

    #[test]
    fn the_content_name_fits() {
        assert!(NAME.len() <= MAX_NAME);
    }

    #[test]
    fn clone_pack_makes_a_quiet_shovel_content_that_uses_the_given_model() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pack_of(GREEN)).unwrap();
        let quiet: Vec<u8> = quiet_of(&rf.read_zs(&pack_of(QUIET)).unwrap()).unwrap();
        let m: Vec<u8> = model(&mut rf);
        let es: Vec<sarc::Entry> = sarc::parse(&clone_pack(&raw, &quiet, &m).unwrap()).unwrap();
        assert!(sarc::get(&es, &actor_file(GREEN)).is_none());
        assert!(sarc::get(&es, RUPEE_POUCH).is_none());
        let c: Node = components(&es);
        assert_eq!(text(&c, NAME_REF), own_name_ref(NAME));
        assert_eq!(text(&c, POUCH_REF), local(&pouch_file(NAME)));
        let mref: &str = text(&c, MODEL_REF);
        let mpath: &str = mref.strip_prefix('?').unwrap_or_else(|| panic!("{mref}"));
        assert_eq!(mpath, model_file(NAME));
        assert!(sarc::get(&es, mpath).is_some(), "{mpath}");
        assert!(sarc::get(&es, &model_file(LOOK)).is_none());
        let p: Byml = Byml::parse(&sarc::get(&es, &pouch_file(NAME)).unwrap().data).unwrap();
        assert_eq!(p.root.get(POUCH_ACTOR).and_then(Node::as_str), Some(work(&actor_file(NAME)).as_str()));
        assert_eq!(p.root.get(SPECIAL), Some(&Node::U32(crate::flags::hash_name(rows::QUIET_DEAL))));
        for k in RUPEE_PARAM {
            assert!(p.root.get(k).is_none(), "{k}");
        }
    }

    fn scaled(n: &Node) {
        let s: &Node = n.get("DebugModelScale").unwrap_or_else(|| panic!("no DebugModelScale"));
        for k in ["X", "Y", "Z"] {
            assert_eq!(s.get(k), Some(&Node::F32(SCALE)), "{k}");
        }
    }

    fn pairs(n: &Node) -> Vec<(String, Node)> {
        match n {
            Node::Map(v) => v.clone(),
            _ => panic!("not a map"),
        }
    }

    #[test]
    fn clone_pack_scales_a_model_info_that_has_no_scale() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let raw: Vec<u8> = rf.read_zs(&pack_of(GREEN)).unwrap();
        let quiet: Vec<u8> = quiet_of(&rf.read_zs(&pack_of(QUIET)).unwrap()).unwrap();
        let mut y: Byml = Byml::parse(&model(&mut rf)).unwrap();
        y.root.remove("DebugModelScale");
        assert!(y.root.get("DebugModelScale").is_none());
        let m: Vec<u8> = y.write().unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&clone_pack(&raw, &quiet, &m).unwrap()).unwrap();
        assert!(sarc::get(&es, &model_file(LOOK)).is_none());
        let got: Byml = Byml::parse(&sarc::get(&es, &model_file(NAME)).unwrap_or_else(|| panic!("no {}", model_file(NAME))).data).unwrap();
        scaled(&got.root);
        for (k, v) in pairs(&y.root) {
            assert_eq!(got.root.get(&k), Some(&v), "{k}");
        }
        assert_eq!(pairs(&got.root).len(), pairs(&y.root).len() + 1);
    }

    #[test]
    fn a_built_mod_scales_the_shovel_model_and_sizes_its_model_info() {
        let Some(r) = root() else { return };
        let (_, b): (Generated, Built) = built(&r, "shvd", "shovel build d");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let game: Byml = Byml::parse(&model(&mut rf)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&fs::read(romfs.join(pack_of(NAME))).unwrap()).unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        let mf: String = model_file(NAME);
        assert!(sarc::get(&es, &model_file(LOOK)).is_none());
        assert_eq!(text(&components(&es), MODEL_REF), local(&mf));
        let data: Vec<u8> = sarc::get(&es, &mf).unwrap_or_else(|| panic!("no {mf}")).data.clone();
        let got: Byml = Byml::parse(&data).unwrap();
        scaled(&got.root);
        for k in ["FmdbName", "ModelProjectName"] {
            assert!(game.root.get(k).is_some(), "{k}");
            assert_eq!(got.root.get(k), game.root.get(k), "{k}");
        }
        let rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(romfs.join(TABLE_PATH)).unwrap()).unwrap()).unwrap();
        let size: u32 = rst.get(&mf).unwrap_or_else(|| panic!("no size entry for {mf}"));
        assert!(size as usize >= data.len(), "{mf}: entry {size} < file {}", data.len());
        let vanilla: Rst = crate::rsizetable::load(&mut rf).unwrap();
        assert_eq!(rst.get(&model_file(LOOK)), vanilla.get(&model_file(LOOK)));
        let _ = fs::remove_dir_all(top().join("shvd"));
    }

    fn names_msbt(rf: &mut Romfs) -> msbt::Msbt {
        let l: String = crate::hints::languages(rf).unwrap().into_iter().next().unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&rf.read_zs(&l).unwrap()).unwrap();
        msbt::parse(&sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap()
    }

    #[test]
    fn put_texts_adds_the_name_the_get_line_and_a_caption() {
        let Some(r) = root() else { return };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut m: msbt::Msbt = names_msbt(&mut rf);
        assert!(m.raw(&format!("{NAME}_Name")).is_none());
        put_texts(&mut m).unwrap();
        assert_eq!(msbt::to_markup(&m.text(&format!("{NAME}_Name")).unwrap()), "Shovel");
        assert_eq!(msbt::to_markup(&m.text(&format!("{NAME}_GetMessage")).unwrap()), TEXT);
        assert!(m.raw(&format!("{NAME}_GetCaption")).is_some());
        let back: msbt::Msbt = msbt::parse(&m.write().unwrap()).unwrap();
        assert!(back.raw(&format!("{NAME}_GetCaption")).is_some());
    }

    #[test]
    fn after_on_a_seed_without_the_shovel_returns_the_build_unchanged() {
        let d: Data = Data::load().unwrap();
        let dir: PB = std::env::temp_dir().join(format!("ootrr-shovel-after-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let counts: BuildCounts = BuildCounts { placed: 1, changed: 2, unchanged: 3, left_vanilla: 4, files: 5, grown: 6, flows: 7 };
        for s in [Settings::default(), with(false)] {
            let g: Generated = generate_data(&d, &s, "shovel after off", &GenOpts::default()).unwrap();
            let b: Built = Built { root: dir.clone(), counts: counts.clone(), chests: Vec::new(), report: "before".to_string() };
            let out: Built = after(&g.seed_file, &ootrr_game::test_romfs::path(), b).unwrap();
            assert_eq!(out.root, dir);
            assert_eq!(out.counts, counts);
            assert_eq!(out.report, "before");
            assert!(out.chests.is_empty());
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn built(r: &PB, dir: &str, seed: &str) -> (Generated, Built) {
        let d: Data = Data::load().unwrap();
        let g: Generated = generate_data(&d, &with(true), seed, &GenOpts::default()).unwrap();
        let load: PB = top().join(dir);
        let _ = fs::remove_dir_all(&load);
        let b: Built = crate::slice::edit::build_for(&g.seed_file, r, &load, "shv", crate::modpack::Host::Longshot).unwrap();
        (g, b)
    }

    #[test]
    fn a_built_mod_with_the_shovel_has_its_content_pack_rows_sizes_and_routed_chest() {
        let Some(r) = root() else { return };
        let (g, b): (Generated, Built) = built(&r, "shva", "shovel build a");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let pack: PB = romfs.join(pack_of(NAME));
        assert!(pack.is_file(), "{}", pack.display());
        let raw: Vec<u8> = rf.zs.decompress(&fs::read(&pack).unwrap()).unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        let rst: Rst = Rst::parse(&rf.zs.decompress(&fs::read(romfs.join(TABLE_PATH)).unwrap()).unwrap()).unwrap();
        assert_eq!(rst.get(&pack_of(NAME)), Some(pack_size(raw.len()).unwrap()));
        assert!(rst.get(&actor_file(NAME)).is_some());
        assert!(rst.get(&pouch_file(NAME)).is_some());
        let c: Node = components(&es);
        let mpath: String = text(&c, MODEL_REF).trim_start_matches('?').to_string();
        assert!(sarc::get(&es, &mpath).is_some(), "{mpath}");
        assert!(rst.get(&mpath).is_some(), "{mpath}");
        let mut ys: Vec<Byml> = Vec::new();
        for t in TABLES {
            let y: Byml = Byml::parse(&load(&mut rf, &romfs, t).unwrap().0).unwrap();
            let n: usize = y.root.as_arr().unwrap().iter().filter(|x| text(x, ROW_ID) == NAME).count();
            assert_eq!(n, 1, "{t}");
            assert!(rows::sorted(&y).unwrap(), "{t}");
            ys.push(y);
        }
        quiet_check(&es, &ys[2], NAME).unwrap();
        let d: Data = Data::load().unwrap();
        let loc: String = g.seed_file.placements.iter().find(|(_, i)| i.as_str() == ITEM).map(|(l, _)| l.clone()).unwrap();
        let mut seen: usize = 0;
        for x in &d.cat.by_name(&loc).unwrap().refs {
            for f in &x.files {
                let y: Byml = Byml::parse(&rf.zs.decompress(&fs::read(romfs.join(f)).unwrap()).unwrap()).unwrap();
                let a: &Node = y.root.get("Actors").unwrap().as_arr().unwrap().iter().find(|a| hash_of(a) == Some(x.hash)).unwrap();
                let dy: &Node = a.get("Dynamic").unwrap();
                assert_eq!(text(dy, DROP), NAME, "{loc} in {f}");
                assert_eq!(text(dy, "GetEventName"), event_name(Size::of_gyaml(text(a, "Gyaml"))), "{loc} in {f}");
                seen += 1;
            }
        }
        assert!(seen > 0, "{loc}");
        let table: Byml = Byml::parse(&rf.zs.decompress(&fs::read(romfs.join(SETTING_TABLE)).unwrap()).unwrap()).unwrap();
        for size in [Size::Small, Size::Big] {
            let row: &Node = table.root.as_arr().unwrap().iter().find(|x| text(x, ROW_ID) == event_name(size)).unwrap_or_else(|| panic!("no row for {}", event_name(size)));
            assert_eq!(text(row, "EntryPointName"), ENTRY);
        }
        for l in crate::hints::languages(&rf).unwrap() {
            let es: Vec<sarc::Entry> = sarc::parse(&rf.zs.decompress(&fs::read(romfs.join(&l)).unwrap()).unwrap()).unwrap();
            let m: msbt::Msbt = msbt::parse(&sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
            assert_eq!(msbt::to_markup(&m.text(&format!("{NAME}_GetMessage")).unwrap()), TEXT, "{l}");
        }
        let _ = fs::remove_dir_all(top().join("shva"));
    }

    #[test]
    fn a_built_mod_with_the_shovel_has_sound_chest_flows_and_no_event_misses_a_flow() {
        let Some(r) = root() else { return };
        let (_, b): (Generated, Built) = built(&r, "shvb", "shovel build b");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let mut entries: BS<String> = BS::new();
        for path in [BIG_FLOW, SMALL_FLOW] {
            let bf: Bf = Bf::parse(&rf.zs.decompress(&fs::read(romfs.join(path)).unwrap()).unwrap()).unwrap();
            let f: &Flow = &bf.flows[0];
            assert!(sound(f).is_empty(), "{path}");
            if f.entries.iter().any(|e| e.name == ENTRY) {
                entries.insert(path.to_string());
            }
        }
        assert_eq!(entries.len(), 2, "{entries:?}");
        let bad: Option<(crate::staging::Out, crate::flow_extra::analyzed::Added)> = crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap();
        assert!(bad.is_none(), "{:?}", bad.map(|(_, a)| crate::flow_extra::analyzed::lines(&a)));
        let _ = fs::remove_dir_all(top().join("shvb"));
    }
}
