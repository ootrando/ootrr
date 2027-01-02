use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::byml::{Byml as By, Node as Nd};
use ootrr_core::cow_clone::rows::heap;
use ootrr_core::custom_enemies::pack as pk;
use ootrr_core::error::{Error as E, Res};
use ootrr_core::fight::apply::{self as ap, Applied};
use ootrr_core::fight::recipe::{self as rc, Recipe as Rp};
use ootrr_core::json::Json;
use ootrr_core::pickup_pack::rows::{self as rw, ACTOR_INFO, HEAP};
use ootrr_core::pickup_pack::sizes::{file_size, pack_size};
use ootrr_core::romfs::Romfs as Rf;
use ootrr_core::rsizetable::{Rst, TABLE_PATH};
use ootrr_core::sarc::{self as sr, Entry as En};
use ootrr_core::zs;

use crate::fight::ENEMY;
use crate::skin_live::{has_id, plain_dir};

pub const ID: &str = "local/fight-try";
const PACK_ROOM: usize = 0x10000;
const FILE_ROOM: usize = 0x8000;
pub(crate) const NO_ROOM: &str = "This fight no longer fits the room the test mod kept for it when the game started";
pub(crate) const PRESS_RESTART: &str = "press Restart game on the Fight page to see it.";
const START_AGAIN: &str = "close the game and start DevTools again to see it.";

pub type Room = Vec<(String, u32, u32)>;

struct Built {
    enemy: String,
    base: String,
    raw: Vec<u8>,
    base_len: usize,
    near: Vec<(String, usize)>,
    made: Applied,
}

fn romfs(m: &P, p: &str) -> PB {
    m.join("romfs").join(p)
}

pub fn open(dir: &P) -> Res<PB> {
    let mut miss: Vec<String> = Vec::new();
    if !plain_dir(dir) {
        miss.push("to be a plain folder".to_string());
    } else {
        if !plain_dir(&dir.join("romfs")) {
            miss.push("a romfs folder".to_string());
        }
        if !has_id(dir, ID) {
            miss.push(format!("a mod.toml whose id is {ID}"));
        }
        if !crate::fight::all(None).iter().any(|e| romfs(dir, &pk::pack_of(&e.enemy)).is_file()) {
            miss.push(format!("romfs/{}", pk::pack_of(ENEMY)));
        }
        for p in [TABLE_PATH.to_string(), ACTOR_INFO.to_string()] {
            if !romfs(dir, &p).is_file() {
                miss.push(format!("romfs/{p}"));
            }
        }
    }
    if miss.is_empty() {
        return Ok(dir.to_path_buf());
    }
    Err(E::Msg(format!("--fight-mod {}: the test mod needs {}", dir.display(), miss.join(", "))))
}

fn by_name(mut v: Vec<En>) -> Vec<En> {
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

fn build(rf: &mut Rf, r: &Rp) -> Res<Built> {
    let braw: Vec<u8> = rf.read_zs(&pk::pack_of(&r.base))?;
    let base: Vec<En> = sr::parse(&braw)?;
    let made: Applied = ap::apply(&base, r, rf).map_err(|f| E::Msg(format!("the fight was not built: {f}")))?;
    let raw: Vec<u8> = sr::write(&made.entries)?;
    if by_name(sr::parse(&raw)?) != by_name(made.entries.clone()) {
        return Err(E::Msg(format!("the built {} pack does not read back", r.enemy)));
    }
    let mut near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    near.extend_from_slice(&made.peers);
    Ok(Built { enemy: r.enemy.clone(), base: r.base.clone(), raw, base_len: braw.len(), near, made })
}

fn unzip(rf: &mut Rf, p: &P) -> Res<(Vec<u8>, Option<u32>)> {
    let z: Vec<u8> = fs::read(p).map_err(|e| E::Msg(format!("{} was not read: {e}", p.display())))?;
    Ok((rf.zs.decompress(&z)?, zs::dict_of(&z)))
}

fn needs(t: &Rst, b: &Built, pack_more: usize, file_more: usize) -> Res<Vec<(String, u32)>> {
    let mut v: Vec<(String, u32)> = vec![(pk::pack_of(&b.enemy), pack_size(b.raw.len() + pack_more)?)];
    for p in &b.made.own {
        let len: usize = b.made.entries.iter().find(|e| &e.name == p).map(|e| e.data.len()).ok_or_else(|| E::Msg(format!("the built pack has no {p}")))?;
        v.push((p.clone(), file_size(t, &b.near, p, len + file_more)?));
    }
    for ep in &b.made.extra_packs {
        let eraw: Vec<u8> = sr::write(&ep.entries)?;
        v.push((pk::pack_of(&ep.actor), pack_size(eraw.len() + pack_more)?));
        let enear: Vec<(String, usize)> = ep.base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
        for e in &ep.entries {
            if !ep.base.iter().any(|x| x.name == e.name) {
                v.push((e.name.clone(), file_size(t, &enear, &e.name, e.data.len() + file_more)?));
            }
        }
    }
    Ok(v)
}

fn swap(m: &P, to: &P, bytes: &[u8]) -> Res<()> {
    let tmp: PB = m.join(format!(".fight-try.{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    if let Err(e) = fs::rename(&tmp, to) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

fn put_in(m: &P, rf: &mut Rf, b: &Built) -> Res<(Room, bool)> {
    let (traw, _): (Vec<u8>, Option<u32>) = unzip(rf, &romfs(m, TABLE_PATH))?;
    let t: Rst = Rst::parse(&traw)?;
    let mut out: Room = Vec::new();
    for (p, need) in needs(&t, b, 0, 0)? {
        let room: u32 = t.get(&p).unwrap_or(0);
        if need > room {
            return Err(E::Msg(NO_ROOM.to_string()));
        }
        out.push((p, need, room));
    }
    let pp: PB = romfs(m, &pk::pack_of(&b.enemy));
    let prev: Option<Vec<u8>> = fs::read(&pp).ok();
    let dict: Option<u32> = prev.as_deref().and_then(zs::dict_of).or(Some(ootrr_core::pickup_pack::PACK_DICT));
    let z: Vec<u8> = zs::compress_raw(&b.raw, dict)?;
    let mut changed: bool = prev.as_deref() != Some(z.as_slice());
    if changed {
        if let Some(par) = pp.parent() {
            fs::create_dir_all(par)?;
        }
        swap(m, &pp, &z)?;
    }
    for ep in &b.made.extra_packs {
        let ep_path: PB = romfs(m, &pk::pack_of(&ep.actor));
        let eraw: Vec<u8> = sr::write(&ep.entries)?;
        let prev: Option<Vec<u8>> = fs::read(&ep_path).ok();
        let edict: Option<u32> = prev.as_deref().and_then(zs::dict_of).or(Some(ootrr_core::pickup_pack::PACK_DICT));
        let ez: Vec<u8> = zs::compress_raw(&eraw, edict)?;
        if prev.as_deref() != Some(ez.as_slice()) {
            if let Some(par) = ep_path.parent() {
                fs::create_dir_all(par)?;
            }
            swap(m, &ep_path, &ez)?;
            changed = true;
        }
    }
    Ok((out, changed))
}

pub fn put(m: &P, game: &P, r: &Rp) -> Res<(Room, bool)> {
    let mut rf: Rf = Rf::open(game)?;
    let b: Built = build(&mut rf, r)?;
    put_in(m, &mut rf, &b)
}

pub fn reserve(m: &P, game: &P, r: &Rp) -> Res<(Room, i32)> {
    if !romfs(m, &pk::pack_of(&r.enemy)).is_file() {
        stage_into(m, game, r)?;
    }
    let mut rf: Rf = Rf::open(game)?;
    let b: Built = build(&mut rf, r)?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(romfs(m, p)).ok() };
    let mut tables: pk::Tables = pk::Tables::load(&mut rf, &have)?;
    let vanilla_info: By = By::parse(&rf.read_zs(ACTOR_INFO)?)?;
    let base_heap: i32 = rw::own_heap(&vanilla_info, &b.base).or_else(|_| rw::own_heap(&tables.info, &b.base))?;
    let now: i32 = rw::own_heap(&tables.info, &b.enemy).map_err(|_| E::Msg(format!("the test mod has no {} row in {ACTOR_INFO}", b.enemy)))?;
    let want: i32 = heap(base_heap, b.base_len, b.raw.len() + PACK_ROOM)?.saturating_add(b.made.heap_extra);
    let mut tables_dirty: bool = false;
    if now < want {
        let row: &mut Nd = tables.info.root.as_arr_mut().and_then(|v| v.iter_mut().find(|x| rw::id(x) == Some(b.enemy.as_str()))).ok_or_else(|| E::Msg(format!("the test mod has no {} row in {ACTOR_INFO}", b.enemy)))?;
        pk::set_int(row, HEAP, want);
        tables_dirty = true;
    }
    for ep in &b.made.extra_packs {
        let Some(ref donor) = ep.donor else {
            continue;
        };
        let eraw: Vec<u8> = sr::write(&ep.entries)?;
        let dbz: Vec<u8> = pk::read_z(&mut rf, &have, &pk::pack_of(donor))?;
        let draw: Vec<u8> = rf.zs.decompress(&dbz)?;
        let ewant: i32 = heap(rw::own_heap(&tables.info, donor)?, draw.len(), eraw.len() + PACK_ROOM)?;
        if rw::find(&tables.info, &ep.actor).is_none() && rw::find(&tables.game, &ep.actor).is_none() {
            pk::rows(&mut tables.info, &mut tables.game, donor, &ep.actor, draw.len(), eraw.len() + PACK_ROOM)?;
            tables_dirty = true;
        } else if let Ok(enow) = rw::own_heap(&tables.info, &ep.actor)
            && enow < ewant
            && let Some(row) = tables.info.root.as_arr_mut().and_then(|v| v.iter_mut().find(|x| rw::id(x) == Some(ep.actor.as_str())))
        {
            pk::set_int(row, HEAP, ewant);
            tables_dirty = true;
        }
        tables_dirty |= ap::sync_effect_user(&mut tables.info, ep)?;
        if tables.tag.find(&ep.actor).is_none() {
            pk::tags(&mut tables.tag, donor, &ep.actor)?;
            tables_dirty = true;
        }
    }
    let tp: PB = romfs(m, TABLE_PATH);
    let (traw, tdict): (Vec<u8>, Option<u32>) = unzip(&mut rf, &tp)?;
    let mut t: Rst = Rst::parse(&traw)?;
    let mut grew: bool = false;
    for (p, size) in needs(&t, &b, PACK_ROOM, FILE_ROOM)? {
        if t.get(&p).is_none_or(|c| c < size) {
            t.set_size(&p, size)?;
            grew = true;
        }
    }
    if tables_dirty {
        let mut tm: pk::Made = pk::Made::default();
        tables.outs(&mut tm.outs)?;
        for o in &tm.outs {
            let p: PB = romfs(m, &o.path);
            if let Some(par) = p.parent() {
                fs::create_dir_all(par)?;
            }
            swap(m, &p, &o.z)?;
        }
        if pk::sized(&mut rf, &mut t, &tm)? > 0 {
            grew = true;
        }
    }
    if grew {
        swap(m, &tp, &zs::compress_raw(&t.write()?, tdict)?)?;
    }
    Ok((put_in(m, &mut rf, &b)?.0, now.max(want)))
}

pub fn saved(f: &P) -> Res<Rp> {
    let text: String = fs::read_to_string(f).map_err(|e| E::Msg(format!("the saved fight {} was not read: {e}", f.display())))?;
    rc::parse(&text).map_err(|e| E::Msg(format!("{}: {e}", f.display())))
}

fn stage_into(m: &P, game: &P, r: &Rp) -> Res<()> {
    let mut rf: Rf = Rf::open(game)?;
    let tp: PB = romfs(m, TABLE_PATH);
    let (traw, tdict): (Vec<u8>, Option<u32>) = unzip(&mut rf, &tp)?;
    let mut t: Rst = Rst::parse(&traw)?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(romfs(m, p)).ok() };
    let (made, _): (pk::Made, Vec<ap::Note>) = ap::stage(&mut rf, &have, &t, r).map_err(|f| E::Msg(format!("the fight was not staged: {f}")))?;
    for o in &made.outs {
        let p: PB = romfs(m, &o.path);
        if let Some(par) = p.parent() {
            fs::create_dir_all(par)?;
        }
        swap(m, &p, &o.z)?;
    }
    pk::sized(&mut rf, &mut t, &made)?;
    swap(m, &tp, &zs::compress_raw(&t.write()?, tdict)?)?;
    Ok(())
}

pub fn start(dir: &P, game: Option<&P>, data: Option<&P>) -> Res<PB> {
    let m: PB = open(dir)?;
    let g: &P = game.ok_or_else(|| E::Msg("--fight-mod needs the game folder or package".to_string()))?;
    let d: &P = data.ok_or_else(|| E::Msg("--fight-mod needs the ootrr data folder with the saved fight".to_string()))?;
    for entry in crate::fight::all(Some(d)) {
        let enemy: &str = entry.enemy.as_str();
        let f: PB = crate::fight::file_of(d, enemy);
        if !f.is_file() {
            continue;
        }
        let r: Rp = saved(&f)?;
        if !romfs(&m, &pk::pack_of(enemy)).is_file() {
            stage_into(&m, g, &r)?;
        }
        let (room, h): (Room, i32) = reserve(&m, g, &r)?;
        for (p, need, has) in &room {
            println!("fight mod: {p} uses {need} of {has}");
        }
        println!("fight mod: {enemy} InstanceHeapSize {h}");
    }
    Ok(m)
}

pub fn answer(m: &P, game: &P, saved: &Json, open: &dyn Fn() -> Option<bool>) -> (Json, bool) {
    let recipe: Res<Rp> = saved.get("recipe").and_then(|j| rc::parse(&j.to_string()).ok()).ok_or_else(|| E::Msg("the saved answer holds no recipe".to_string()));
    let got: Res<(Room, bool)> = recipe.and_then(|r| {
        let _g: std::sync::MutexGuard<'static, ()> = crate::data_lock::hold();
        match put(m, game, &r) {
            Err(E::Msg(e)) if e == NO_ROOM => match open() {
                Some(false) => reserve(m, game, &r).map(|x| (x.0, true)),
                Some(true) => Err(E::Msg(format!("{NO_ROOM}: {PRESS_RESTART}"))),
                None => Err(E::Msg(format!("{NO_ROOM}: {START_AGAIN}"))),
            },
            x => x,
        }
    });
    let who: String = saved.get("recipe").and_then(|j| j.get("enemy")).and_then(Json::as_str).map_or_else(|| "enemy".to_string(), crate::fight::name_of);
    match got {
        Ok((_, swapped)) => (Json::obj().with("written", Json::Bool(true)).with("text", Json::Str(format!("Test mod updated: newly spawned {who} instances will use this fight."))), swapped),
        Err(e) => (Json::obj().with("written", Json::Bool(false)).with("text", Json::Str(format!("Test mod was not updated: {e}"))), false),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap as BM;
    use std::time::Instant;

    use super::*;
    use crate::fight::BASE;
    use ootrr_core::byml::Byml as By;
    use ootrr_core::rsizetable;

    fn files(d: &P, at: &P, out: &mut BM<PB, Vec<u8>>) {
        for e in fs::read_dir(at).unwrap() {
            let p: PB = e.unwrap().path();
            if p.is_dir() {
                files(d, &p, out);
            } else {
                out.insert(p.strip_prefix(d).unwrap().to_path_buf(), fs::read(&p).unwrap());
            }
        }
    }

    fn snap(d: &P) -> BM<PB, Vec<u8>> {
        let mut out: BM<PB, Vec<u8>> = BM::new();
        files(d, d, &mut out);
        out
    }

    fn differ(a: &BM<PB, Vec<u8>>, b: &BM<PB, Vec<u8>>) -> Vec<PB> {
        a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).cloned().collect::<std::collections::BTreeSet<PB>>().into_iter().collect()
    }

    fn shipped() -> Rp {
        rc::parse(crate::fight::tests::SHIPPED).unwrap()
    }

    fn changed() -> Rp {
        rc::parse(&crate::fight::tests::changed().to_string()).unwrap()
    }

    fn dir(name: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-mod-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("romfs")).unwrap();
        d
    }

    pub fn fixture(name: &str, g: &P) -> PB {
        let d: PB = dir(name);
        let mut rf: Rf = Rf::open(g).unwrap();
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        let (m, _): (pk::Made, Vec<ap::Note>) = ap::stage(&mut rf, &|_: &str| None, &t, &shipped()).unwrap();
        for o in &m.outs {
            let p: PB = romfs(&d, &o.path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, &o.z).unwrap();
        }
        pk::sized(&mut rf, &mut t, &m).unwrap();
        let tp: PB = romfs(&d, TABLE_PATH);
        fs::create_dir_all(tp.parent().unwrap()).unwrap();
        fs::write(&tp, t.to_zs().unwrap()).unwrap();
        fs::write(d.join("mod.toml"), format!("id = \"{ID}\"\nname = \"fight-try\"\n")).unwrap();
        d
    }

    fn members(g: &P, m: &P) -> Vec<En> {
        let mut rf: Rf = Rf::open(g).unwrap();
        by_name(sr::parse(&rf.zs.decompress(&fs::read(romfs(m, &pk::pack_of(ENEMY))).unwrap()).unwrap()).unwrap())
    }

    fn applied(g: &P, r: &Rp) -> Vec<En> {
        let mut rf: Rf = Rf::open(g).unwrap();
        let base: Vec<En> = sr::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        by_name(ap::apply(&base, r, &mut rf).unwrap().entries)
    }

    #[test]
    fn feat_a_folder_that_is_not_the_test_mod_is_refused_and_left_alone() {
        let d: PB = dir("other");
        fs::write(d.join("mod.toml"), "id = \"local/ace-fight\"\nname = \"x\"\n").unwrap();
        for p in [pk::pack_of(ENEMY), TABLE_PATH.to_string(), ACTOR_INFO.to_string()] {
            fs::create_dir_all(romfs(&d, &p).parent().unwrap()).unwrap();
            fs::write(romfs(&d, &p), b"x").unwrap();
        }
        let before: BM<PB, Vec<u8>> = snap(&d);
        let e: String = open(&d).unwrap_err().to_string();
        println!("{e}");
        assert!(e.contains(&format!("a mod.toml whose id is {ID}")) && !e.contains("romfs/"), "{e}");
        let a: Res<crate::api::Api> = crate::api::Api::new(false, false).with_fight_mod(Some(d.as_path()));
        assert!(a.is_err());
        assert_eq!(snap(&d), before);
        fs::write(d.join("mod.toml"), format!("id = \"{ID}\"\n")).unwrap();
        assert!(open(&d).is_ok());
        fs::remove_file(romfs(&d, &pk::pack_of(ENEMY))).unwrap();
        let e: String = open(&d).unwrap_err().to_string();
        assert!(e.contains(&format!("romfs/{}", pk::pack_of(ENEMY))) && !e.contains("mod.toml"), "{e}");
        assert!(open(&d.join("none")).unwrap_err().to_string().contains("plain folder"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_trying_inherited_feints_leaves_the_normal_fight_intact() {
        let Some(g) = crate::fight::tests::game() else { return };
        let m: PB = fixture("trial-feint", &g);
        let recipe: Json = ootrr_core::json::parse(include_str!("../../data/behaviors/Enemy_IronKnuckle_White.json")).unwrap();
        let r: Rp = rc::parse(&recipe.to_string()).unwrap();
        let enhanced_r: Rp = crate::fight::resolve_enhanced(None, &r, &[]).unwrap();
        let enhanced_json: Json = ootrr_core::json::parse(&rc::write(&enhanced_r)).unwrap();
        reserve(&m, &g, &r).unwrap();
        let p: PB = romfs(&m, &pk::pack_of(&r.enemy));
        let normal: Vec<u8> = fs::read(&p).unwrap();
        for (enhanced, rec) in [(true, enhanced_json), (false, recipe)] {
            let response: Json = Json::obj().with("recipe", rec).with("enhanced", Json::Bool(enhanced));
            let (result, swapped): (Json, bool) = answer(&m, &g, &response, &|| Some(false));
            assert!(swapped, "{result}");
            let bytes: Vec<u8> = fs::read(&p).unwrap();
            assert_eq!(bytes == normal, !enhanced);
            let mut rf: Rf = Rf::open(&g).unwrap();
            let es: Vec<En> = sr::parse(&rf.zs.decompress(&bytes).unwrap()).unwrap();
            let action: Option<&En> = es.iter().find(|e| e.name.contains("_Ootrr") && e.name.ends_with(".action.root.ainb"));
            let has_feint: bool = action.is_some_and(|e| ootrr_core::ainb::Ainb::parse(&e.data).ok().is_some_and(|a| a.cmd_root("BasicAttack:Feint").is_some()));
            assert_eq!(has_feint, enhanced);
        }
        let _ = fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_put_of_the_shipped_fight_gives_a_pack_holding_exactly_the_applied_files() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = fixture("members", &g);
        reserve(&m, &g, &changed()).unwrap();
        assert_ne!(members(&g, &m), applied(&g, &shipped()));
        put(&m, &g, &shipped()).unwrap();
        assert_eq!(members(&g, &m), applied(&g, &shipped()));
        let _ = fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_put_changes_only_the_pack() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = fixture("one", &g);
        reserve(&m, &g, &shipped()).unwrap();
        let before: BM<PB, Vec<u8>> = snap(&m);
        let t: Instant = Instant::now();
        let (room, swapped): (Room, bool) = put(&m, &g, &changed()).unwrap();
        println!("one put took {} ms", t.elapsed().as_millis());
        for (p, need, has) in &room {
            println!("{p}: uses {need} of {has}");
        }
        assert!(swapped);
        assert_eq!(differ(&before, &snap(&m)), [PB::from("romfs").join(pk::pack_of(ENEMY))]);
        assert_eq!(members(&g, &m), applied(&g, &changed()));
        let once: BM<PB, Vec<u8>> = snap(&m);
        assert!(!put(&m, &g, &changed()).unwrap().1);
        assert_eq!(snap(&m), once);
        let _ = fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_a_save_past_the_kept_room_makes_room_with_no_game_open_and_else_says_what_helps() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = fixture("full", &g);
        let mut rf: Rf = Rf::open(&g).unwrap();
        let b: Built = build(&mut rf, &changed()).unwrap();
        let graph: String = b.made.own.iter().find(|p| p.ends_with(".ainb")).unwrap().clone();
        for p in [pk::pack_of(ENEMY), graph] {
            reserve(&m, &g, &shipped()).unwrap();
            let tp: PB = romfs(&m, TABLE_PATH);
            let mut t: Rst = Rst::parse(&rf.zs.decompress(&fs::read(&tp).unwrap()).unwrap()).unwrap();
            let need: u32 = needs(&t, &b, 0, 0).unwrap().into_iter().find(|x| x.0 == p).unwrap().1;
            t.set_size(&p, need - 1).unwrap();
            fs::write(&tp, t.to_zs().unwrap()).unwrap();
            let before: BM<PB, Vec<u8>> = snap(&m);
            let e: String = put(&m, &g, &changed()).unwrap_err().to_string();
            assert_eq!(e, NO_ROOM, "{p}");
            assert_eq!(snap(&m), before, "{p}");
            let saved: Json = Json::obj().with("recipe", ootrr_core::json::parse(&rc::write(&changed())).unwrap());
            for (open, says, never) in [(Some(true), PRESS_RESTART, "DevTools"), (None, START_AGAIN, "Restart game")] {
                let (a, swapped): (Json, bool) = answer(&m, &g, &saved, &|| open);
                let text: &str = a.get("text").and_then(Json::as_str).unwrap_or("");
                println!("{p} {open:?}: {text}");
                assert_eq!((a.get("written"), swapped), (Some(&Json::Bool(false)), false));
                assert!(text.contains(says) && !text.contains(never), "{a}");
                assert_eq!(snap(&m), before, "{p}");
            }
            let (a, swapped): (Json, bool) = answer(&m, &g, &saved, &|| Some(false));
            println!("{p} no game: {a}");
            assert_eq!((a.get("written"), swapped), (Some(&Json::Bool(true)), true));
            assert_eq!(members(&g, &m), applied(&g, &changed()));
        }
        let _ = fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_reserve_keeps_room_for_a_larger_fight_and_a_second_run_changes_nothing() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = fixture("twice", &g);
        let (room, h): (Room, i32) = reserve(&m, &g, &shipped()).unwrap();
        for (p, need, has) in &room {
            println!("{p}: uses {need} of {has}");
        }
        println!("InstanceHeapSize {h}");
        let once: BM<PB, Vec<u8>> = snap(&m);
        let mut rf: Rf = Rf::open(&g).unwrap();
        let b: Built = build(&mut rf, &shipped()).unwrap();
        let t: Rst = Rst::parse(&rf.zs.decompress(&fs::read(romfs(&m, TABLE_PATH)).unwrap()).unwrap()).unwrap();
        for (p, more) in needs(&t, &b, PACK_ROOM, FILE_ROOM).unwrap() {
            assert!(t.get(&p).is_some_and(|x| x >= more), "{p}");
        }
        let info: By = By::parse(&rf.zs.decompress(&fs::read(romfs(&m, ACTOR_INFO)).unwrap()).unwrap()).unwrap();
        assert_eq!(rw::own_heap(&info, ENEMY).unwrap(), h);
        assert!(h >= heap(rw::own_heap(&info, BASE).unwrap(), b.base_len, b.raw.len() + PACK_ROOM).unwrap());
        assert_eq!(reserve(&m, &g, &shipped()).unwrap(), (room, h));
        assert_eq!(snap(&m), once);
        let _ = fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_in_place_reserve_is_idempotent() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = fixture("in-place-twice", &g);
        let raw: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [{"op": "behavior", "id": "feint", "card": "feint", "values": {"chance": 25, "at": 17, "hold": 24, "command": "BasicAttack"}}]}"#;
        let r: Rp = rc::parse(raw).unwrap();
        let (room1, h1): (Room, i32) = reserve(&m, &g, &r).unwrap();
        let once: BM<PB, Vec<u8>> = snap(&m);
        let (room2, h2): (Room, i32) = reserve(&m, &g, &r).unwrap();
        assert_eq!(h1, h2);
        assert_eq!(room1, room2);
        assert_eq!(snap(&m), once);
        let _ = fs::remove_dir_all(&m);
    }
}
