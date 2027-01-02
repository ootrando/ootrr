use super::pack::{self, Made};
use crate::ainb::Ainb;
use crate::error::{Error, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const BASE: &str = "Enemy_Floormaster_Little";
pub const CLASS: &str = "Enemy_C_FloormasterMini";
pub const ACTOR: &str = "Actor/Enemy_Floormaster_Little.engine__actor__ActorParam.bgyml";
pub const ACTOR_NEW: &str = "Actor/Enemy_C_FloormasterMini.engine__actor__ActorParam.bgyml";
pub const GPT: &str = "GameParameter/GameParameterTable/Enemy_Floormaster_Little.engine__actor__GameParameterTable.bgyml";
pub const GPT_NEW: &str = "GameParameter/GameParameterTable/Enemy_C_FloormasterMini.engine__actor__GameParameterTable.bgyml";
pub const MAIN_KEY: &str = "ActionSlotMainAin";
pub const FILE_ROW: usize = 12;
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_FloormasterMini.json");

pub fn stem(p: &str) -> &str {
    p.strip_prefix("AI/").and_then(|s| s.strip_suffix(".ainb")).unwrap_or(p)
}

pub fn file(p: &str) -> &str {
    p.strip_prefix("AI/").unwrap_or(p)
}

pub fn rename(a: &mut Ainb, i: usize, name: &str) {
    let o: u32 = a.pool.add(name);
    a.els[i][8..12].copy_from_slice(&o.to_le_bytes());
    a.els[i][12..16].copy_from_slice(&murmur3_32(name.as_bytes(), 0).to_le_bytes());
}

fn word(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn file_rows(a: &Ainb) -> usize {
    word(&a.modc, 0).unwrap_or(0) as usize
}

fn file_at(a: &Ainb, i: usize) -> Option<&str> {
    a.pool.get(word(&a.modc, 4 + FILE_ROW * i)?)
}

pub fn files(a: &Ainb) -> Vec<&str> {
    (0..file_rows(a)).filter_map(|i| file_at(a, i)).collect()
}

pub fn repoint(a: &mut Ainb, old: &str, new: &str) -> Res<()> {
    let at: Vec<usize> = (0..file_rows(a)).filter(|i| file_at(a, *i) == Some(old)).collect();
    if at.len() != 1 {
        return Err(Error::Msg(format!("small hand: the file table does not name {old} exactly once")));
    }
    let o: u32 = a.pool.add(new);
    let p: usize = 4 + FILE_ROW * at[0];
    a.modc[p..p + 4].copy_from_slice(&o.to_le_bytes());
    Ok(())
}

pub fn pack_of() -> String {
    format!("Pack/Actor/{CLASS}.pack.zs")
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pack::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| Error::Msg(format!("small hand recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| Error::Msg(e.to_string()))?;
    let (mut m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| Error::Msg(f.to_string()))?;
    if let Some(parent) = rst.get(ACTOR)
        && let Some(slot) = m.sizes.iter_mut().find(|(p, _)| p == ACTOR_NEW)
    {
        slot.1 = slot.1.saturating_add(parent);
    }
    if let Some(out_pack) = m.outs.iter().find(|o| o.path == pack_of()) {
        let raw: Vec<u8> = rf.zs.decompress(&out_pack.z)?;
        let es: Vec<Entry> = sarc::parse(&raw)?;
        if let Some(ge) = es.iter().find(|e| e.name == GPT_NEW) {
            let floor: u32 = rst.get(GPT).map_or(0, |n| n.saturating_add(rsizetable::align(ge.data.len() as u64) as u32));
            if let Some(slot) = m.sizes.iter_mut().find(|(p, _)| p == GPT_NEW) {
                slot.1 = slot.1.max(floor);
            }
        }
    }
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    pack::write_staged_records(rf, pk, rst, "small hand: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, title};
    use crate::byml::{Byml, Node};
    use crate::custom_enemies::pack::work;
    use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO};
    use crate::pickup_pack::tag::{Table, TAG};
    use std::fs;
    use std::path::PathBuf as PB;

    const SEND: &str = "OneShotSendFloormasterLittleEnlargementMessage";
    const INSIDE_TERR: &str = "QueryPerceptionFilterConditionInsideTerritory";
    const CHECK_TERR: &str = "EnemyCommon.SelectorCheckTerritory.module.module";
    const SWITCH_ROOM: &str = "EnemyCommon.brain.switchbraincheckdungeonroom.module";
    const ANCHOR_HOME: &str = "ExecuteSetHomePosFromRoomAnchor";
    const LAND_BATTLE_MOD: &str = "Bokoblin.brain.landbattle.module";
    const WANDER_VERB: u32 = 696_969_026;

    fn dump() -> Option<PB> {
        let p: PB = ootrr_game::test_romfs::env_os().map(PB::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn get<'a>(es: &'a [Entry], p: &str) -> &'a Entry {
        es.iter().find(|e| e.name == p).unwrap_or_else(|| panic!("missing {p}"))
    }

    fn base(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&format!("Pack/Actor/{BASE}.pack.zs")).unwrap()).unwrap()
    }

    fn ain_to_path(ain: &str) -> String {
        let f: &str = ain.rsplit('/').next().unwrap();
        let st: &str = f.strip_suffix(".ain").unwrap_or(f);
        format!("AI/{st}.ainb")
    }

    fn reaches(a: &Ainb, from: usize, name: &str, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&from) {
            return false;
        }
        seen.push(from);
        if a.el_type(from) == 0 && a.el_name(from) == name {
            return true;
        }
        let kids: Vec<usize> = a.params[from].plugs.iter().map(|p| p.a as usize).collect();
        kids.into_iter().any(|k| k < a.els.len() && reaches(a, k, name, seen))
    }

    fn live(a: &Ainb) -> bool {
        let r: usize = crate::ainb::root(a).unwrap();
        reaches(a, r, SEND, &mut Vec::new())
    }

    fn agree(es: &[Entry], path: &str) {
        let a: Ainb = Ainb::parse(&get(es, path).data).unwrap();
        assert_eq!(title(&a), Some(stem(path)), "{path} header");
        let mut listed: Vec<String> = (0..a.els.len()).map(|i| a.el_name(i)).filter(|n| n.ends_with(".module")).map(|n| format!("{n}.ainb")).collect();
        listed.sort();
        listed.dedup();
        let mut table: Vec<String> = files(&a).into_iter().map(str::to_string).collect();
        table.sort();
        assert_eq!(table, listed, "{path}: the file table and the module elements");
        for f in table {
            let Some(e) = es.iter().find(|e| e.name == format!("AI/{f}")) else { continue };
            assert_eq!(title(&Ainb::parse(&e.data).unwrap()), f.strip_suffix(".ainb"), "{path} names {f}");
        }
    }

    #[test]
    fn the_names_stay_apart_and_the_stem_drops_the_folder_and_extension() {
        assert_eq!(stem("AI/Floormaster_Little.action.basicattack.module.ainb"), "Floormaster_Little.action.basicattack.module");
        assert!(CLASS.starts_with("Enemy_C_"));
        assert_eq!(pack_of(), "Pack/Actor/Enemy_C_FloormasterMini.pack.zs");
        assert_eq!(work(ACTOR), "Work/Actor/Enemy_Floormaster_Little.engine__actor__ActorParam.gyml");
    }

    #[test]
    fn the_staged_clone_patches_merge_territory_perception_and_leaves_vanilla_alone() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let paths: Vec<&str> = m.outs.iter().map(|o| o.path.as_str()).collect();
        assert!(paths.contains(&pack_of().as_str()) && paths.contains(&ACTOR_INFO) && paths.contains(&GAME_ACTOR_INFO) && paths.contains(&TAG));
        assert!(!paths.contains(&format!("Pack/Actor/{BASE}.pack.zs").as_str()));

        let es: Vec<Entry> = base(&mut rf);
        let out_pack: &Out = m.outs.iter().find(|o| o.path == pack_of()).unwrap();
        let back: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out_pack.z).unwrap()).unwrap();
        for e in &es {
            assert_eq!(sarc::get(&back, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
        let a: Byml = Byml::parse(&get(&back, ACTOR_NEW).data).unwrap();
        let comps: &Node = a.root.get("Components").unwrap();
        let bsa_path: &str = comps.get("BSARef").and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let perc_path: &str = comps.get("PerceptionReceiverRef").and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let gpt_path: &str = comps.get("GameParameterTableRef").and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();

        let b: Byml = Byml::parse(&get(&back, bsa_path).data).unwrap();
        let action_root: String = ain_to_path(b.root.get("ActionSlotMainAin").and_then(Node::as_str).unwrap());
        let brain_root: String = ain_to_path(b.root.get("BrainAinPath").and_then(Node::as_str).unwrap());
        let util_root: String = ain_to_path(b.root.get("UtilityAinPath").and_then(Node::as_str).unwrap());

        agree(&back, &action_root);
        agree(&back, &brain_root);
        agree(&back, &util_root);

        let ar: Ainb = Ainb::parse(&get(&back, &action_root).data).unwrap();
        for f in files(&ar) {
            if f.contains("basicattack") || f.contains("metamorphose") {
                let fp: String = format!("AI/{f}");
                agree(&back, &fp);
                let ma: Ainb = Ainb::parse(&get(&back, &fp).data).unwrap();
                assert!(!live(&ma), "{fp} still reaches merge");
                assert!(audit(&ma).is_empty(), "{fp}");
            }
        }

        let br: Ainb = Ainb::parse(&get(&back, &brain_root).data).unwrap();
        assert!(audit(&br).is_empty(), "{:?}", audit(&br));
        let wander_file: &str = files(&br).into_iter().find(|f| f.ends_with(".brain.wander.module.ainb")).unwrap();
        for i in br.find_els(wander_file.strip_suffix(".ainb").unwrap()) {
            assert_eq!(br.prop_bool(i, "IsCheckTargetBySystem"), Some(true));
        }
        for i in br.find_els(LAND_BATTLE_MOD) {
            assert_eq!(br.prop_s32(i, "TerritoryOutSideSetBrainVerb"), Some(12));
        }

        let wd: Ainb = Ainb::parse(&get(&back, &format!("AI/{wander_file}")).data).unwrap();
        assert!(audit(&wd).is_empty(), "{:?}", audit(&wd));
        for i in wd.find_els(SWITCH_ROOM) {
            assert_eq!(wd.prop_bool(i, "IsSwitchOutside"), Some(false));
        }
        let mp_file: &str = files(&wd).into_iter().find(|f| f.contains("MinimumPerceptionSetTarget")).unwrap();
        let mp: Ainb = Ainb::parse(&get(&back, &format!("AI/{mp_file}")).data).unwrap();
        assert!(audit(&mp).is_empty(), "{:?}", audit(&mp));
        for i in mp.find_els(INSIDE_TERR) {
            let g: usize = mp.find_in(i, 1, "IsActive").unwrap();
            assert_eq!(mp.input(1, g).unwrap().val, &[0, 0, 0, 0]);
        }
        let checks: Vec<usize> = mp.find_els(CHECK_TERR);
        assert_eq!(checks.len(), 2);
        for i in checks {
            let inside: u32 = mp.params[i].group(2).iter().find(|p| mp.pool.get(p.b) == Some("InsideTerritory")).unwrap().a;
            let outside: u32 = mp.params[i].group(2).iter().find(|p| mp.pool.get(p.b) == Some("IsOutOfTerritory")).unwrap().a;
            assert_eq!(outside, inside);
        }

        let ut: Ainb = Ainb::parse(&get(&back, &util_root).data).unwrap();
        assert!(audit(&ut).is_empty(), "{:?}", audit(&ut));
        let anchor_el: usize = ut.find_els(ANCHOR_HOME)[0];
        assert!(!(0..ut.els.len()).filter(|&i| ut.el_type(i) == 3).any(|i| ut.params.get(i).is_some_and(|p| p.group(2).iter().any(|pl| pl.a as usize == anchor_el))));

        let pr: Byml = Byml::parse(&get(&back, perc_path).data).unwrap();
        assert_eq!(pr.root.get("DefaultFilter"), Some(&Node::Str("PerceptionFilterEnemy".to_string())));
        assert_eq!(pr.root.get("UseSight"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("UseIntuition"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("IsForceSystemRange"), Some(&Node::Bool(true)));
        assert_eq!(pr.root.get("ForceSystemRange"), Some(&Node::F32(25.0)));
        let si: &Node = pr.root.get("SightParam").unwrap();
        assert_eq!(si.get("DiscoverAngle"), Some(&Node::F32(180.0)));
        assert_eq!(si.get("DiscoverHorizontalRange"), Some(&Node::F32(20.0)));
        assert_eq!(si.get("DiscoverVerticalCloseRangeMin"), Some(&Node::F32(-15.0)));
        assert_eq!(si.get("DiscoverVerticalCloseRangeMax"), Some(&Node::F32(15.0)));
        assert_eq!(si.get("DiscoverVerticalRangeMin"), Some(&Node::F32(-15.0)));
        let it: &Node = pr.root.get("IntuitionParam").unwrap();
        assert_eq!(it.get("Range"), Some(&Node::F32(8.0)));
        assert_eq!(it.get("TrackRange"), Some(&Node::F32(12.0)));

        let gp: Byml = Byml::parse(&get(&back, gpt_path).data).unwrap();
        let cm_path: &str = gp.root.get("Components").and_then(|c| c.get("EnemyCommonParam")).and_then(Node::as_str).unwrap().strip_prefix('?').unwrap();
        let cm: Byml = Byml::parse(&get(&back, cm_path).data).unwrap();
        assert_eq!(cm.root.get("IsEnableOutRoomHomePos"), Some(&Node::Bool(true)));
        assert_eq!(cm.root.get("IsReturnToHomePosition"), Some(&Node::Bool(false)));
        assert_eq!(cm.root.get("SelectIdleBrainVerbDefault"), Some(&Node::U32(WANDER_VERB)));

        let info: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        let game: Byml = Byml::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == GAME_ACTOR_INFO).unwrap().z).unwrap()).unwrap();
        assert!(rows::find(&info, CLASS).is_some() && rows::find(&game, CLASS).is_some() && rows::find(&info, BASE).is_some());
        let tg: Table = Table::parse(&rf.zs.decompress(&m.outs.iter().find(|o| o.path == TAG).unwrap().z).unwrap()).unwrap();
        assert_eq!(tg.tags_of(CLASS), tg.tags_of(BASE));
        let again: Made = stage(&mut rf, &none, &t).unwrap();
        assert!(m.outs.iter().zip(again.outs.iter()).all(|(x, y)| x.path == y.path && x.z == y.z));
    }

    #[test]
    fn a_build_with_encounters_on_ships_the_clone_the_pot_table_names() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: crate::settings::Settings = crate::settings::Settings::default();
        s.set(crate::difficulty::MORE, crate::settings::Value::Int(200)).unwrap();
        let g: crate::slice::generate::Generated = crate::slice::generate::generate_data(&d, &s, "small hand build", &crate::slice::generate::GenOpts::default()).unwrap();
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target/hand_mods").join(std::process::id().to_string());
        let b: crate::slice::edit::Built = crate::slice::edit::build_for(&g.seed_file, &r, &load, "ootrr-hand", crate::modpack::Host::Longshot).unwrap();
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let at = |p: &str| -> PB { p.split('/').fold(b.root.join("romfs"), |a, s| a.join(s)) };
        let pot: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fs::read(at("Pack/Actor/Obj_Pot_A_01.pack.zs")).unwrap()).unwrap()).unwrap();
        let table: String = format!("Drop/DropSubTable/{}.game__drop__DropSubTable.bgyml", crate::difficulty::surprises::POT.own);
        let rows: String = format!("{:?}", Byml::parse(&get(&pot, &table).data).unwrap().root);
        assert!(rows.contains(&format!("{CLASS}.engine__actor__ActorParam.gyml")), "the pot table names the clone");
        assert!(at(&pack_of()).is_file(), "the build writes {}", pack_of());
    }

    fn built(rf: &mut Romfs, outs: &[Out], p: &str) -> Vec<Entry> {
        let z: Vec<u8> = outs.iter().find(|x| x.path == p).map(|x| x.z.clone()).unwrap_or_else(|| rf.read(p).unwrap());
        sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap()
    }

    fn clone_over(rf: &mut Romfs, o: &crate::difficulty::Opts) -> (Vec<Out>, Made) {
        let outs: Vec<Out> = crate::difficulty::stage(rf, o, &none, "seed").unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|x| x.path == p).map(|x| x.z.clone()) };
        let t: Rst = rsizetable::load(rf).unwrap();
        let m: Made = stage(rf, &have, &t).unwrap();
        (outs, m)
    }

    #[test]
    fn the_clone_is_cut_from_the_staged_hand_and_keeps_its_one_hit_grab() {
        use crate::difficulty::hurt;
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { extra: 200, encounters: true, hurt: hurt::Hurt::OneHit, ..crate::difficulty::Opts::default() };
        let (outs, m): (Vec<Out>, Made) = clone_over(&mut rf, &o);
        let grab: String = format!("{}{BASE}{}", hurt::GRAB_DIR, hurt::GRAB_EXT);
        let value = |es: &[Entry]| -> Option<Node> { Byml::parse(&get(es, &grab).data).unwrap().root.get(hurt::GRAB_KEY).cloned() };
        let hand: Vec<Entry> = built(&mut rf, &outs, &format!("Pack/Actor/{BASE}.pack.zs"));
        let clone: Vec<Entry> = built(&mut rf, &m.outs, &pack_of());
        assert_eq!(value(&hand), Some(Node::I32(hurt::KILL_INT)));
        assert_eq!(value(&clone), value(&hand));
        assert_ne!(value(&base(&mut rf)), value(&hand), "the game's own grab is not the one hit value");
        for e in &hand {
            assert_eq!(sarc::get(&clone, &e.name).map(|x| &x.data), Some(&e.data), "{}", e.name);
        }
    }

    #[test]
    fn the_clone_actor_entry_covers_the_actor_it_is_a_child_of() {
        let Some(r) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        let t: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &t).unwrap();
        let size = |p: &str| -> u32 { m.sizes.iter().find(|s| s.0 == p).unwrap().1 };
        assert!(size(ACTOR_NEW) >= t.get(ACTOR).unwrap(), "{} against {}", size(ACTOR_NEW), t.get(ACTOR).unwrap());
    }
}
