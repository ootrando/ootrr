use crate::boss_souls::pool::{homes, spots};
use crate::boss_souls::Boss;
use crate::byml::{Byml, Node};
use crate::enemy_health_bars::{look, Mode, HEART_BASE};
use crate::error::{Error as E, Res};
use crate::logic_items::ItemId;
use crate::pickup_pack::actor::{ANIM_REF, MODEL_REF};
use crate::pickup_pack::closure::local;
use crate::pickup_pack::pack_of;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::slice::data::Data;
use crate::slice::silver_box;
use crate::slice::support::Plan;
use crate::staging::Out;
use crate::world::{LocId, Placement, World};

pub const TAG: &str = "HpBar";
pub const ITEM: &str = "Health Sight";
pub const KIND: &str = "HealthBar";
pub const FLAG: &str = "Ootrr_EnemyHealthBar";
pub const LOGIC: &str = "ootrr_enemy_health_bar";
pub const CONTENT: &str = "TBox_Ootrr_HpBar";
pub const PICKUP: &str = "Obj_OOTRR_HpBar";
pub const TEXT: &str = "You found Health Sight!\nNavi will now show the health of any foe you target.";
pub const SHELF_TEXT: &str = "With Health Sight, Navi shows\nthe health of any foe you target.";
pub const NOTE: &str = "Health Sight: shuffled into the pool. Z-targeting shows no hearts until it is found.";
pub const POOL_NOTE: &str = "Health Sight: 1 junk item of the pool became Health Sight.";
pub const HEART_MODEL: &str = "Component/ModelInfo/Obj_Heart.engine__component__ModelInfo.bgyml";
pub const HEART_ANIMS: &str = "Component/AnimationParam/Obj_Heart.engine__component__AnimationParam.bgyml";
pub const LOOK_ROW: [&str; 5] = ["FmdbName", "ModelProjectName", "ModelAabbMax", "ModelAabbMin", "AnimationResources"];

pub const BAR: Boss = Boss { tag: TAG, name: ITEM, item: ITEM, event: "", table: "", flag: FLAG, text: TEXT, module: "", call: "", gates: &[], dict: "", poses: "", rot: None };

pub fn wanted(over: &[(&str, &str)]) -> bool {
    over.iter().any(|(k, v)| *k == LOGIC && *v == "true")
}

pub fn active(m: Mode, item: &str) -> bool {
    m.shuffled() && item == ITEM
}

pub fn add(d: &Data, w: &World, p: &Plan, free: &[LocId], base: &mut Placement) -> Res<Vec<String>> {
    let l: LocId = *spots(d, w, free, base).first().ok_or_else(|| E::Msg(format!("{ITEM}: the pool holds no junk item to replace. Shuffle chests, freestanding items or more checks")))?;
    if homes(d, w, p, free, &BAR) == 0 {
        return Err(E::Msg(format!("{ITEM}: no shuffled spot can hold it. Shuffle chests, NPC gifts, freestanding items, shops or Gold Skulltulas")));
    }
    let it: ItemId = w.item(ITEM).ok_or_else(|| E::Msg(format!("{ITEM} is not a logic item")))?;
    base.put(l, it);
    Ok(vec![POOL_NOTE.to_string()])
}

pub fn stage_flag(rf: &mut Romfs, more: &mut Vec<Out>, m: Mode) -> Res<()> {
    if !m.shuffled() {
        return Ok(());
    }
    crate::dungeon_grant::merge(rf, more, crate::chest_slot::LIST, |raw: &[u8]| {
        let mut y: Byml = Byml::parse(raw)?;
        crate::ap::saved::add_bools_with(&mut y, &[(FLAG.to_string(), false)])?;
        y.write()
    })
}

pub fn content_pack(rf: &mut Romfs, rupee: &[u8], quiet: &[u8]) -> Res<Vec<u8>> {
    let heart: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(HEART_BASE))?)?;
    let need = |f: &str| -> Res<&Entry> { sarc::get(&heart, f).ok_or_else(|| E::Msg(format!("{ITEM}: {HEART_BASE} lacks {f}"))) };
    let model: Vec<u8> = look::info(&need(HEART_MODEL)?.data, look::FMDB)?;
    silver_box::wear_pack(rupee, quiet, CONTENT, &[(MODEL_REF, look::MODEL, &model), (ANIM_REF, HEART_ANIMS, &need(HEART_ANIMS)?.data)])
}

pub fn fresh() -> Vec<String> {
    let mut v: Vec<String> = silver_box::fresh(CONTENT).to_vec();
    v.push(look::MODEL.to_string());
    v
}

pub fn content_check(rst: &Rst, es: &[Entry], y: &Byml) -> Res<()> {
    let named: Option<&str> = y.root.get("Components").and_then(|c| c.get(ANIM_REF)).and_then(Node::as_str);
    if named != Some(local(HEART_ANIMS).as_str()) || sarc::get(es, HEART_ANIMS).is_none() || rst.get(HEART_ANIMS).is_none() {
        return Err(E::Msg(format!("{ITEM}: {CONTENT} does not move like a heart")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap as BM, HashMap as HM};
    use std::path::{Path as P, PathBuf as PB};

    use super::*;
    use crate::bfevfl::{Bf, Flow};
    use crate::boss_souls::carrier::{of as carrier_of, Carrier};
    use crate::boss_souls::pool::fits;
    use crate::boss_souls::seeds::tests::{credits_at, souls_in, talks, writes};
    use crate::enemy_health_bars::{dark, NAVI_PACK, NAVI_UTILITY, SETTING};
    use crate::enemy_souls::carriers::tests::simulated;
    use crate::flow_sim::run::Sim;
    use crate::settings::{Settings, Value};
    use crate::slice::edit::Built;
    use crate::slice::fill::vanilla_place;
    use crate::slice::generate::{allowed, generate_data, GenOpts, Generated};
    use crate::slice::logic::world_with;
    use crate::slice::pick::{pick, Pick};
    use crate::slice::support::plan;

    const SPOTS: [(&str, &str, Carrier); 5] = [
        ("KF Midos Top Left Chest", "Rupees (5)", Carrier::Chest),
        ("Kak Man on Roof", "Rupees (5)", Carrier::Gift),
        ("Kak Impas House Freestanding PoH", "Rupees (5)", Carrier::Ground),
        ("KF Shop Right Side Top Right", "Deku Nuts (5)", Carrier::Shop),
        ("Ice Cavern Iron Boots Chest", "Rupees (5)", Carrier::StoryChest),
    ];
    const SKULL: &str = "Market GS Guard House";

    fn with(mode: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(SETTING, Value::s(mode)).unwrap();
        s
    }

    fn wide(mode: &str) -> Settings {
        let mut s: Settings = with(mode);
        s.set(crate::slice::skulls::SETTING, Value::s(crate::slice::skulls::ALL)).unwrap();
        s.set("shuffle_shops", Value::s("deals_4")).unwrap();
        s.set("shuffle_cows", Value::Bool(true)).unwrap();
        s
    }

    fn game() -> Option<PB> {
        let r: PB = ootrr_game::test_romfs::path();
        if r.join("Pack").join("ZsDic.pack.zs").is_file() {
            return Some(r);
        }
        eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", r.display());
        None
    }

    fn seeded(d: &Data, s: &Settings, seed: &str, at: &[(&str, &str)]) -> Generated {
        let es: Vec<crate::slice::plando::Entry> = at.iter().map(|(l, i)| crate::slice::plando::parse(&format!("{l}={i}")).unwrap()).collect();
        generate_data(d, s, seed, &GenOpts { plando: es, ..GenOpts::default() }).unwrap_or_else(|e| panic!("{seed}: {e}"))
    }

    fn built(g: &Generated, r: &P, name: &str) -> (PB, Built) {
        let load: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../target").join(name);
        let _ = std::fs::remove_dir_all(&load);
        let b: Built = crate::slice::edit::build_for(&g.seed_file, r, &load, "ootrr-hp-bar", crate::modpack::Host::Longshot).unwrap();
        (load, b)
    }

    fn read(rf: &mut Romfs, romfs: &P, path: &str) -> Vec<u8> {
        rf.zs.decompress(&std::fs::read(romfs.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
    }

    fn flag_rows(rf: &mut Romfs, romfs: &P) -> usize {
        let y: Byml = Byml::parse(&read(rf, romfs, crate::chest_slot::LIST)).unwrap();
        let rows: Vec<Node> = y.root.get("Data").and_then(|x| x.get("Bool")).and_then(Node::as_arr).unwrap().to_vec();
        let want: Node = crate::ap::saved::row_with(FLAG, false);
        rows.iter().filter(|n| **n == want).count()
    }

    fn gated(rf: &mut Romfs, romfs: &P) -> bool {
        let es: Vec<Entry> = sarc::parse(&read(rf, romfs, NAVI_PACK)).unwrap();
        let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&sarc::get(&es, NAVI_UTILITY).unwrap().data).unwrap();
        a.find_els(crate::difficulty::fairy::GET).into_iter().any(|i| a.in_str(i, "GameDataFullName") == Some(FLAG))
    }

    fn five_hearts(rf: &mut Romfs, romfs: &P, names: &[&str]) {
        let table: Byml = Byml::parse(&read(rf, romfs, crate::pickup_pack::rows::ACTOR_INFO)).unwrap();
        let rst: Rst = Rst::parse(&read(rf, romfs, crate::rsizetable::TABLE_PATH)).unwrap();
        for n in names {
            let es: Vec<Entry> = sarc::parse(&read(rf, romfs, &pack_of(n))).unwrap();
            look::shown(&rst, &table, &es, n).unwrap();
            assert!(sarc::get(&es, HEART_MODEL).is_none(), "{n} keeps no plain heart");
        }
        let heart: Vec<u8> = rf.read_zs(&look::source()).unwrap();
        assert_eq!(read(rf, romfs, &look::file()), look::build(&heart).unwrap().bytes);
        assert!(!romfs.join(look::source()).exists(), "the game's heart is untouched");
        let game: Rst = crate::rsizetable::load(rf).unwrap();
        assert_eq!(rst.get(&look::source()), game.get(&look::source()));
        assert_eq!(rst.get(HEART_MODEL), game.get(HEART_MODEL));
        for (old, new) in dark::TEXTURES {
            let (from, to): (String, String) = (crate::song_models::tex_file(old), crate::song_models::tex_file(new));
            assert_eq!(rst.get(&to), game.get(&from), "{to}");
            assert!(romfs.join(&to).is_file() && !romfs.join(&from).exists(), "{to}");
        }
    }

    fn clean(rf: &mut Romfs, g: &Generated, r: &P, b: &Built) {
        let romfs: PB = b.root.join("romfs");
        crate::boss_souls::verify::check(&g.seed_file, r, &b.root).unwrap();
        assert!(crate::flow_extra::analyzed::worked(rf, &romfs).unwrap().is_none(), "flow-loads: an edited event calls a flow its row does not load");
    }

    fn all_flows(rf: &mut Romfs, romfs: &P) -> HM<String, Flow> {
        let mut out: HM<String, Flow> = HM::new();
        for e in std::fs::read_dir(romfs.join("Event/EventFlow")).unwrap() {
            let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(e.unwrap().path()).unwrap()).unwrap();
            out.extend(Bf::parse(&raw).unwrap().flows.into_iter().map(|f| (f.name.clone(), f)));
        }
        out
    }

    fn counts(w: &World, p: &Placement, free: &[LocId]) -> BM<String, i64> {
        let mut out: BM<String, i64> = BM::new();
        for l in free {
            if let Some(i) = p.get(*l) {
                *out.entry(w.items.names[i].clone()).or_default() += 1;
            }
        }
        out
    }

    #[test]
    fn feat_off_and_always_on_place_every_item_as_the_default_does() {
        let d: Data = Data::load().unwrap();
        for n in 0..3 {
            let seed: String = format!("hp bar safe {n}");
            let base: Generated = seeded(&d, &Settings::default(), &seed, &[]);
            assert!(base.seed_file.placements.values().all(|i| i != ITEM));
            for mode in ["off", "on"] {
                let g: Generated = seeded(&d, &with(mode), &seed, &[]);
                assert_eq!(g.seed_file.placements, base.seed_file.placements, "{mode} {seed}");
                assert!(!g.report.contains(NOTE) && !g.report.contains(POOL_NOTE), "{mode} {seed}");
            }
        }
    }

    #[test]
    fn feat_junk_and_key_modes_place_one_health_sight_where_a_carrier_credits_it() {
        let d: Data = Data::load().unwrap();
        for (n, s) in [with("junk"), with("key"), wide("junk"), wide("key")].iter().enumerate() {
            let g: Generated = seeded(&d, s, &format!("hp bar item {n}"), &[]);
            let at: Vec<&String> = g.seed_file.placements.iter().filter(|(_, i)| *i == ITEM).map(|(l, _)| l).collect();
            assert_eq!(at.len(), 1, "{at:?}");
            assert!(carrier_of(&d, at[0]).is_some(), "{}", at[0]);
            assert!(g.report.contains(POOL_NOTE), "{}", g.report);
            crate::slice::chest_targets::actors_for(&d, &g.seed_file).unwrap();
            eprintln!("seed {n}: {}", at[0]);
        }
    }

    #[test]
    fn feat_the_bar_takes_one_junk_item_and_is_refused_without_junk_or_a_carrier() {
        let d: Data = Data::load().unwrap();
        let p: Plan = plan(&with("key")).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let v: Placement = vanilla_place(&w, &d).unwrap();
        let free: Vec<LocId> = pick(&d, &w, &p).free;
        let mut got: Placement = v.clone();
        assert_eq!(add(&d, &w, &p, &free, &mut got).unwrap(), vec![POOL_NOTE.to_string()]);
        let (old, new): (BM<String, i64>, BM<String, i64>) = (counts(&w, &v, &free), counts(&w, &got, &free));
        let lost: Vec<(&String, i64)> = old.iter().map(|(k, n)| (k, n - new.get(k).copied().unwrap_or(0))).filter(|x| x.1 != 0).collect();
        assert_eq!(new.get(ITEM), Some(&1));
        assert!(lost.len() == 1 && lost[0].1 == 1 && fits(&d, lost[0].0), "{lost:?}");
        let mut none: Placement = v.clone();
        assert!(add(&d, &w, &p, &[], &mut none).unwrap_err().to_string().contains("no junk item"));
        let mut lone: Placement = v.clone();
        let pot: LocId = w.real.iter().copied().find(|l| crate::boss_souls::carrier::lost(&d, &w.locs[*l].name)).unwrap();
        let junk: ItemId = w.item("Rupees (5)").unwrap();
        lone.put(pot, junk);
        assert!(add(&d, &w, &p, &[pot], &mut lone).is_err());
        assert_eq!(lone.get(pot), Some(junk));
    }

    #[test]
    fn feat_the_bar_goes_to_every_carrier_and_never_where_it_can_be_lost() {
        let d: Data = Data::load().unwrap();
        let mut s: Settings = wide("key");
        s.set("shuffle_pots", Value::s("all")).unwrap();
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let it: ItemId = w.item(ITEM).unwrap();
        let mut seen: BM<Carrier, usize> = BM::new();
        for l in pick(&d, &w, &p).free {
            let name: &str = &w.locs[l].name;
            match carrier_of(&d, name) {
                Some(c) if allowed(&d, &w, &p, it, l) => *seen.entry(c).or_default() += 1,
                Some(_) => {}
                None => assert!(!allowed(&d, &w, &p, it, l), "{name}"),
            }
        }
        assert!(Carrier::ALL.iter().filter(|c| **c != Carrier::Shop).all(|c| seen.contains_key(c)), "{seen:?}");
        let deal: Generated = seeded(&d, &s, "hp bar deal", &[(SPOTS[3].0, ITEM)]);
        assert_eq!(deal.seed_file.placements[SPOTS[3].0], ITEM);
        let off: Plan = plan(&wide("on")).unwrap();
        assert!(world_with(&d, &off.logic()).unwrap().item(ITEM).is_none());
    }

    #[test]
    fn feat_a_mod_credits_the_flag_at_chests_gifts_npcs_ground_spots_and_shops() {
        let Some(r) = game() else { return };
        let d: Data = Data::load().unwrap();
        let s: Settings = wide("key");
        let p: Plan = plan(&s).unwrap();
        let w: World = world_with(&d, &p.logic()).unwrap();
        let it: ItemId = w.item(ITEM).unwrap();
        let pk: Pick = pick(&d, &w, &p);
        let npc: String = pk.free.iter().map(|l| w.locs[*l].name.clone()).find(|n| carrier_of(&d, n) == Some(Carrier::Npc) && allowed(&d, &w, &p, it, w.loc(n).unwrap())).unwrap();
        let mut at: Vec<(&str, &str)> = SPOTS.iter().map(|(l, j, _)| (*l, *j)).collect();
        at.push((npc.as_str(), "Rupees (5)"));
        let mut g: Generated = seeded(&d, &s, "hp bar carriers", &at);
        for i in g.seed_file.placements.values_mut().filter(|i| *i == ITEM) {
            *i = "Rupees (5)".to_string();
        }
        for (l, _) in &at {
            g.seed_file.placements.insert(l.to_string(), ITEM.to_string());
            if let Some(e) = g.seed_file.shops.get_mut(*l) {
                e.item = ITEM.to_string();
            }
        }
        let (load, b): (PB, Built) = built(&g, &r, "hp_bar_carriers");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        clean(&mut rf, &g, &r, &b);
        assert_eq!(flag_rows(&mut rf, &romfs), 1);
        assert!(gated(&mut rf, &romfs));
        assert!(b.report.contains(NOTE) && b.report.contains(CONTENT), "{}", b.report);
        let flows: HM<String, Flow> = all_flows(&mut rf, &romfs);
        let mut m: Sim = crate::flow_extra::sim::sim(&r, flows.clone()).unwrap();
        for (loc, _, c) in SPOTS {
            assert_eq!(carrier_of(&d, loc), Some(c), "{loc}");
            if c == Carrier::StoryChest {
                let wraps: Vec<bool> = flows
                    .values()
                    .flat_map(|f| f.entries.iter().filter(|e| e.name.starts_with("KeyCredit_")).map(move |e| (f, e.main)))
                    .filter(|(f, at)| souls_in(&writes(f, *at, &[], &[])) == [FLAG])
                    .map(|(f, at)| talks(f, at).is_empty())
                    .collect();
                assert!(!wraps.is_empty() && wraps.iter().all(|quiet| *quiet), "{loc}");
                continue;
            }
            credits_at(&d, &r, &romfs, loc, ITEM, c);
            assert!(c == Carrier::Chest || simulated(&d, &mut m, &flows, loc, ITEM, c) > 0, "{loc}");
        }
        assert!(simulated(&d, &mut m, &flows, &npc, ITEM, Carrier::Npc) > 0, "{npc}");
        crate::boss_souls::tbox::check(&mut rf, &romfs, &[CONTENT.to_string()]).unwrap();
        five_hearts(&mut rf, &romfs, &[CONTENT, PICKUP]);
        for lang in crate::hints::languages(&mut rf).unwrap() {
            let es: Vec<Entry> = sarc::parse(&read(&mut rf, &romfs, &lang)).unwrap();
            let names: crate::msbt::Msbt = crate::msbt::parse(&sarc::get(&es, crate::dungeon_text::NAMES).unwrap().data).unwrap();
            for own in [CONTENT, PICKUP] {
                assert_eq!(crate::msbt::to_markup(&names.text(&format!("{own}_GetMessage")).unwrap()), TEXT, "{lang} {own}");
                let shown: String = crate::msbt::to_markup(&names.text(&format!("{own}_Name")).unwrap()).replace("{201.13}", "");
                assert_eq!(shown, ITEM, "{lang} {own}");
            }
            assert_eq!(crate::msbt::to_markup(&names.text(&crate::shelf::text::caption(PICKUP)).unwrap()), SHELF_TEXT, "{lang}");
        }
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_a_mod_credits_the_flag_at_a_gold_skulltula() {
        let Some(r) = game() else { return };
        let d: Data = Data::load().unwrap();
        let g: Generated = seeded(&d, &wide("junk"), "hp bar skull", &[(SKULL, ITEM)]);
        let (load, b): (PB, Built) = built(&g, &r, "hp_bar_skull");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        clean(&mut rf, &g, &r, &b);
        assert_eq!(flag_rows(&mut rf, &romfs), 1);
        credits_at(&d, &r, &romfs, SKULL, ITEM, Carrier::Skull);
        let flows: HM<String, Flow> = all_flows(&mut rf, &romfs);
        let mut m: Sim = crate::flow_extra::sim::sim(&r, flows.clone()).unwrap();
        assert!(simulated(&d, &mut m, &flows, SKULL, ITEM, Carrier::Skull) > 0);
        let kit: String = crate::pickup_pack::kit::hang_of(PICKUP);
        five_hearts(&mut rf, &romfs, &[kit.as_str()]);
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn feat_an_always_on_mod_adds_no_flag_and_no_gate() {
        let Some(r) = game() else { return };
        let d: Data = Data::load().unwrap();
        let g: Generated = seeded(&d, &with("on"), "hp bar on", &[]);
        let (load, b): (PB, Built) = built(&g, &r, "hp_bar_on");
        let romfs: PB = b.root.join("romfs");
        let mut rf: Romfs = Romfs::open(&r).unwrap();
        clean(&mut rf, &g, &r, &b);
        assert_eq!(flag_rows(&mut rf, &romfs), 0);
        assert!(!gated(&mut rf, &romfs));
        assert!(!b.report.contains(NOTE));
        assert!(!romfs.join(pack_of(CONTENT)).exists() && !romfs.join(pack_of(PICKUP)).exists());
        let _ = std::fs::remove_dir_all(&load);
    }
}
