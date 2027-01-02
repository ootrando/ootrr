use std::collections::{BTreeMap as Tree, BTreeSet as BS};

use crate::bool_exp::{self as bx, tok, OP_AND, OP_BOOL, OP_NOT, OP_OR};
use crate::boss_souls::{self as bo, Mode as Bm};
use crate::byml::{Byml as By, Node as Nd};
use crate::chest_slot::LIST;
use crate::difficulty::enemy_presence::{flag, presence, KEY, KEYS};
use crate::difficulty::extras::{gyaml, raw};
use crate::enemy_rando::data::{self as ed, Data, Placement as Pl, Scope as Sc, Source as Src};
use crate::enemy_souls::{souls, Mode};
use crate::error::{Error as E, Res};
use crate::flags::hash_name as hn;
use crate::msbt::{self as mb, Msbt as Mb, Tok as Tk};
use crate::qol::{edit_zs, Have as Hv};
use crate::romfs::Romfs as Rf;
use crate::sarc::{self as sa, Entry as En};
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const FILE: &str = "Banc/DreamWorld/EnemyMuseum_Static.bcett.byml.zs";
pub const HIDDEN: &str = "Ootrr_Museum_Hidden";
pub const VIEWER: &str = "LayoutMsg/EnemyInfo_00.msbt";
pub const TEXTS: [(&str, &str); 3] = [
    ("T_Name_NoDefeated", "Soul Unlocked"),
    ("Pa_Location_00-T_Text_01", "Remains undefeated in Hyrule"),
    ("Pa_Location_01-T_Text_01", "Remains undefeated in Hyrule"),
];
const JOINED: &str = "Ootrr_Museum_";
const MONUMENT: &str = "Obj_Dream_Battle_StoneMonument";
const BOSS: &str = "Enemy_DungeonBoss_";
const GOLD: &str = "Enemy_Skulltula_Gold";
const OURS: [&str; 3] = [souls::FLAG_PREFIX, "Ootrr_BossSoul_", JOINED];
const ALIAS: (&str, &str) = ("Enemy_Stalfos_ShadowTemple", "Enemy_Stalfos");
const NIGHT: (&str, &str) = ("Stalchild", "HyruleField");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind<'a> {
    Display(&'a str),
    Undefeated(&'a str),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub plain: usize,
    pub joined: usize,
    pub hidden: usize,
}

fn classify(name: &str) -> Option<Kind<'_>> {
    let shown: Option<&str> = name.strip_prefix("HaveDefeatedEnemy_").or_else(|| name.strip_prefix("DreamWorldPlate_"));
    shown.map(Kind::Display).or_else(|| name.strip_prefix("UndefeatedEnemyAfterGameClear_").map(Kind::Undefeated))
}

fn boss(base: &str, mode: Bm) -> Option<Vec<String>> {
    if ["Enemy_DungeonBoss_Ganondorf", "Enemy_DungeonBoss_Ganon"].contains(&base) {
        return mode.ganon().then(|| vec![bo::GANON_FLAG.to_string()]);
    }
    let b: &bo::Boss = bo::BOSSES[..bo::DUNGEON_BOSSES].iter().find(|b| b.dict.strip_suffix("_Dictionary") == Some(base))?;
    mode.dungeons().then(|| vec![b.flag.to_string()])
}

fn regions(d: &Data, kind: &str, soul: &str) -> BS<String> {
    let collect = |keep: &dyn Fn(&Pl) -> bool| -> BS<String> {
        d.placements
            .iter()
            .filter(|p| p.source == Src::Vanilla && p.scope != Sc::DreamWorld && keep(p))
            .filter_map(|p| souls::region_for_map(&p.map).map(|b| b.flag.to_string()))
            .collect()
    };
    let mut out: BS<String> = collect(&|p| p.kind == kind);
    if out.is_empty() {
        out = collect(&|p| d.kind(&p.kind).and_then(|k| k.soul.as_deref()) == Some(soul));
    }
    if out.is_empty() && soul == NIGHT.0 {
        out.extend(souls::region_for_map(NIGHT.1).map(|b| b.flag.to_string()));
    }
    out
}

fn target(d: &Data, base: &str, mode: Mode, bosses: Bm, gold: bool) -> Res<Option<Vec<String>>> {
    if base == GOLD {
        return Ok(gold.then(|| vec![souls::GOLD[0].flag.to_string()]));
    }
    if base.starts_with(BOSS) {
        return Ok(boss(base, bosses));
    }
    if !mode.on() {
        return Ok(None);
    }
    let kind: &str = if base == ALIAS.0 { ALIAS.1 } else { base };
    let Some(soul) = d.kind(kind).filter(|k| !k.soul_exempt).and_then(|k| k.soul.as_deref()) else {
        return Ok(None);
    };
    if !mode.regional() {
        souls::of_suffix(soul).ok_or_else(|| E::Msg(format!("enemy museum: {base} has the unknown soul {soul}")))?;
        return Ok(Some(vec![flag(soul)]));
    }
    let fs: BS<String> = regions(d, kind, soul);
    if fs.is_empty() {
        return Err(E::Msg(format!("enemy museum: no region soul for {base}")));
    }
    Ok(Some(fs.into_iter().collect()))
}

fn read(f: &str) -> Nd {
    tok(OP_BOOL, Some(u64::from(hn(f))))
}

fn any_of(fs: &[String]) -> Vec<Nd> {
    let mut v: Vec<Nd> = Vec::new();
    for (i, f) in fs.iter().enumerate() {
        v.push(read(f));
        if i > 0 {
            v.push(tok(OP_OR, None));
        }
    }
    v
}

fn never(f: &str) -> Vec<Nd> {
    vec![read(f), read(f), tok(OP_NOT, None), tok(OP_AND, None)]
}

pub fn reword(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<En> = sa::parse(raw)?;
    let mut m: Mb = mb::parse(&sa::get(&es, VIEWER).ok_or(E::Format("enemy museum: the language archive has no EnemyInfo_00"))?.data)?;
    for (label, text) in TEXTS {
        m.set_tokens(label, &[Tk::Text(text.to_string())])?;
    }
    if !sa::set(&mut es, VIEWER, m.write()?) {
        return Err(E::Format("enemy museum: could not store EnemyInfo_00"));
    }
    sa::write(&es)
}

pub fn stage(rf: &mut Rf, have: Hv, mode: Mode, bosses: Bm, gold: bool) -> Res<(Vec<Ot>, Tally)> {
    let mut t: Tally = Tally::default();
    let first: Option<&str> = mode.souls().first().or_else(|| bosses.bosses().first()).map(|b| b.flag).or_else(|| gold.then_some(souls::GOLD[0].flag));
    let Some(any_flag) = first else {
        return Ok((Vec::new(), t));
    };
    let d: &Data = ed::data()?;
    let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, FILE)?;
    let mut y: By = By::parse(&b)?;
    let acts: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(Nd::as_arr_mut).ok_or(E::Format("enemy museum: the map has no actors"))?;
    let mut exps: Tree<String, Vec<Nd>> = Tree::new();
    for a in acts.iter_mut().filter(|a| !gyaml(a).starts_with(MONUMENT)) {
        let Some(name) = a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).map(str::to_string) else {
            continue;
        };
        if OURS.iter().any(|p| name.starts_with(p)) {
            return Err(E::Msg(format!("enemy museum: the presence {name} already asks for a soul (a second patch)")));
        }
        let Some(kind) = classify(&name) else {
            continue;
        };
        let (Kind::Display(base) | Kind::Undefeated(base)): Kind<'_> = kind;
        let Some(fs) = target(d, base, mode, bosses, gold)? else {
            continue;
        };
        let new: String = match (kind, fs.as_slice()) {
            (Kind::Undefeated(_), _) => {
                t.hidden += 1;
                exps.entry(HIDDEN.to_string()).or_insert_with(|| never(any_flag));
                HIDDEN.to_string()
            }
            (Kind::Display(_), [one]) => {
                t.plain += 1;
                one.clone()
            }
            (Kind::Display(_), _) => {
                t.joined += 1;
                let n: String = format!("{JOINED}{base}");
                exps.entry(n.clone()).or_insert_with(|| any_of(&fs));
                n
            }
        };
        a.set(KEY, presence(&new));
    }
    let new: Vec<u8> = y.write()?;
    let mut outs: Vec<Ot> = vec![Ot { path: FILE.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? }];
    if !exps.is_empty() {
        let rows: Vec<(String, Vec<Nd>)> = exps.into_iter().collect();
        outs.push(edit_zs(rf, have, LIST, |r: &[u8]| {
            let mut y: By = By::parse(r)?;
            bx::add(&mut y, &rows, "enemy museum")?;
            y.write()
        })?);
    }
    for l in crate::hints::languages(rf)? {
        outs.push(edit_zs(rf, have, &l, reword)?);
    }
    Ok((outs, t))
}

pub fn worked(rf: &mut Rf, pk: &crate::modpack::Pack, mode: Mode, bosses: Bm, gold: bool, late: &mut Vec<Ot>) -> Res<Vec<String>> {
    if !mode.on() && !bosses.on() && !gold {
        return Ok(Vec::new());
    }
    let root: std::path::PathBuf = pk.work.join("romfs");
    let (outs, t): (Vec<Ot>, Tally) = crate::staging::with_staged(&root, |disk| {
        let have = |p: &str| -> Option<Vec<u8>> { late.iter().rev().find(|x| x.path == p).map(|x| x.z.clone()).or_else(|| disk(p)) };
        stage(rf, &have, mode, bosses, gold)
    })?;
    crate::difficulty::merge(late, outs);
    Ok(vec![format!("Dream World museum: {} display pieces wait for their soul ({} of them for any one of several region souls), {} undefeated figures stay hidden.", t.plain + t.joined, t.joined, t.hidden)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bool_exp::row_hash;
    use crate::flow_sim::db::Db;
    use crate::flow_sim::expr::truth;
    use crate::flow_sim::state::{State, V};

    struct Run {
        was: Vec<Nd>,
        now: Vec<Nd>,
        list: By,
        t: Tally,
        outs: Vec<Ot>,
    }

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn actors(y: &By) -> Vec<Nd> {
        y.root.get("Actors").and_then(Nd::as_arr).unwrap().to_vec()
    }

    fn name(a: &Nd) -> &str {
        a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).unwrap_or("")
    }

    fn table(y: &By, k: &str) -> Vec<Nd> {
        y.root.get("Data").and_then(|d| d.get(k)).and_then(Nd::as_arr).unwrap().to_vec()
    }

    fn viewer_of(raw: &[u8]) -> Mb {
        let es: Vec<En> = sa::parse(raw).unwrap();
        mb::parse(&sa::get(&es, VIEWER).unwrap().data).unwrap()
    }

    fn run(rf: &mut Rf, mode: Mode, bosses: Bm, gold: bool) -> Run {
        let raw_list: Vec<u8> = rf.read_zs(LIST).unwrap();
        let mut l: By = By::parse(&crate::enemy_souls::flags::add_flags_gold(&raw_list, mode, gold, &[]).unwrap()).unwrap();
        crate::ap::saved::add_bools(&mut l, &bo::flags(bosses)).unwrap();
        let z: Vec<u8> = zp::compress_raw(&l.write().unwrap(), None).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { (p == LIST).then(|| z.clone()) };
        let (outs, t): (Vec<Ot>, Tally) = stage(rf, &have, mode, bosses, gold).unwrap();
        let langs: Vec<String> = crate::hints::languages(rf).unwrap();
        let mut want: Vec<&str> = vec![FILE];
        if t.joined + t.hidden > 0 {
            want.push(LIST);
        }
        want.extend(langs.iter().map(String::as_str));
        assert_eq!(outs.iter().map(|o| o.path.as_str()).collect::<Vec<&str>>(), want);
        let us: &Ot = outs.iter().find(|o| o.path == crate::required::LANGUAGE).unwrap();
        let viewer: Mb = viewer_of(&rf.zs.decompress(&us.z).unwrap());
        for (label, text) in [("T_Name_NoDefeated", "Soul Unlocked"), ("Pa_Location_00-T_Text_01", "Remains undefeated in Hyrule"), ("Pa_Location_01-T_Text_01", "Remains undefeated in Hyrule")] {
            assert_eq!(viewer.text(label).unwrap(), vec![Tk::Text(text.to_string())], "{label}");
        }
        let was: By = rf.read_byml(FILE).unwrap();
        let now: By = By::parse(&rf.zs.decompress(&outs[0].z).unwrap()).unwrap();
        let list_z: &[u8] = outs.iter().find(|o| o.path == LIST).map_or(z.as_slice(), |o| o.z.as_slice());
        let list: By = By::parse(&rf.zs.decompress(list_z).unwrap()).unwrap();
        let rest = |y: &By| -> Nd {
            let mut r: Nd = y.root.clone();
            r.remove("Actors");
            r
        };
        assert_eq!(rest(&was), rest(&now), "something besides the actors changed");
        assert_eq!(table(&l, "Bool"), table(&list, "Bool"));
        let old: Vec<Nd> = table(&l, "BoolExp");
        assert_eq!(&table(&list, "BoolExp")[..old.len()], old.as_slice(), "the game's formulas are kept");
        let (was, now): (Vec<Nd>, Vec<Nd>) = (actors(&was), actors(&now));
        assert_eq!(was.len(), now.len(), "no actor is added or deleted");
        for (a, b) in was.iter().zip(&now) {
            let mut back: Nd = b.clone();
            if let Some(p) = a.get(KEY) {
                back.set(KEY, p.clone());
            }
            assert_eq!(&back, a, "{}: more than the presence changed", gyaml(a));
        }
        let changed: usize = was.iter().zip(&now).filter(|(a, b)| a != b).count();
        assert_eq!(changed, t.plain + t.joined + t.hidden);
        let bools: BS<u64> = table(&list, "Bool").iter().filter_map(row_hash).collect();
        let exps: BS<u64> = table(&list, "BoolExp").iter().filter_map(row_hash).collect();
        for b in now.iter().filter(|b| OURS.iter().any(|p| name(b).starts_with(p))) {
            let (n, h): (&str, u64) = (name(b), u64::from(hn(name(b))));
            assert!(if n.starts_with(JOINED) { exps.contains(&h) } else { bools.contains(&h) }, "{n} is not in the staged list");
            assert_eq!(b.get(KEY), Some(&presence(n)));
        }
        Run { was, now, list, t, outs }
    }

    fn pairs(r: &Run) -> impl Iterator<Item = (&Nd, &Nd)> {
        r.was.iter().zip(&r.now)
    }

    fn of<'a>(r: &'a Run, actor: &str) -> Vec<(&'a Nd, &'a Nd)> {
        let v: Vec<(&Nd, &Nd)> = pairs(r).filter(|(a, _)| gyaml(a) == actor).collect();
        assert!(!v.is_empty(), "the museum has no {actor}");
        v
    }

    fn soul_of(base: &str) -> Option<String> {
        let kind: &str = if base == "Enemy_Stalfos_ShadowTemple" { "Enemy_Stalfos" } else { base };
        ed::data().unwrap().kind(kind).filter(|k| !k.soul_exempt).and_then(|k| k.soul.clone())
    }

    fn holds(r: &Run, exp: &str, on: &[&str]) -> bool {
        let db: Db = Db::from_list(&r.list).unwrap();
        let mut s: State = State::new();
        for b in souls::all() {
            s.v.insert(hn(b.flag), V::B(on.contains(&b.flag)));
        }
        truth(&db, &s, hn(exp), 0).unwrap()
    }

    #[test]
    fn museum_is_untouched_when_all_souls_are_off() {
        let Some(mut rf) = game() else {
            return;
        };
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &none, Mode::Off, Bm::Off, false).unwrap();
        assert!(outs.is_empty());
        assert_eq!(t, Tally::default());
    }

    #[test]
    fn viewer_text_changes_only_its_three_labels_in_every_language() {
        let Some(mut rf) = game() else {
            return;
        };
        let langs: Vec<String> = crate::hints::languages(&rf).unwrap();
        assert_eq!(langs.len(), 16);
        for l in langs {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let out: Vec<u8> = reword(&raw).unwrap();
            let (a, b): (Vec<En>, Vec<En>) = (sa::parse(&raw).unwrap(), sa::parse(&out).unwrap());
            assert_eq!(a.len(), b.len(), "{l}");
            for (x, y) in a.iter().zip(&b) {
                assert_eq!(x.name, y.name, "{l}");
                assert!(x.name == VIEWER || x.data == y.data, "{l} {}", x.name);
            }
            let (was, now): (Mb, Mb) = (viewer_of(&raw), viewer_of(&out));
            assert_eq!(was.names(), now.names(), "{l}");
            for (n, _) in was.names() {
                match TEXTS.iter().find(|(label, _)| *label == n) {
                    Some((_, text)) => assert_eq!(now.text(n).unwrap(), vec![Tk::Text(text.to_string())], "{l} {n}"),
                    None => assert_eq!(was.raw(n), now.raw(n), "{l} {n}"),
                }
            }
        }
    }

    #[test]
    fn boss_souls_and_gold_soul_work_independently_when_enemy_souls_is_off() {
        let Some(mut rf) = game() else {
            return;
        };
        let bosses: Run = run(&mut rf, Mode::Off, Bm::All, false);
        assert_eq!(bosses.t, Tally { plain: 29, joined: 0, hidden: 0 });
        for (a, b) in pairs(&bosses) {
            let base: Option<&str> = match classify(name(a)).filter(|_| !gyaml(a).starts_with(MONUMENT)) {
                Some(Kind::Display(x) | Kind::Undefeated(x)) => Some(x),
                None => None,
            };
            if base.is_some_and(|x| x.starts_with(BOSS)) {
                assert!(name(b).starts_with("Ootrr_BossSoul_"), "{} {}", gyaml(a), name(b));
            } else {
                assert_eq!(a, b, "{}", gyaml(a));
            }
        }
        let gold: Run = run(&mut rf, Mode::Off, Bm::Off, true);
        assert_eq!(gold.t, Tally { plain: 2, joined: 0, hidden: 1 });
        for (a, b) in pairs(&gold) {
            match classify(name(a)).filter(|_| !gyaml(a).starts_with(MONUMENT)) {
                Some(Kind::Display(GOLD)) => assert_eq!(name(b), souls::GOLD[0].flag, "{}", gyaml(a)),
                Some(Kind::Undefeated(GOLD)) => assert_eq!((gyaml(a), name(b)), ("Enemy_Skulltula_Gold_Dictionary_Undefeated", HIDDEN)),
                _ => assert_eq!(a, b, "{}", gyaml(a)),
            }
        }
        for on in [&[][..], &[souls::GOLD[0].flag][..]] {
            assert!(!holds(&gold, HIDDEN, on), "{on:?}");
        }
    }

    #[test]
    fn by_enemy_gates_every_soul_display_hides_undefeated_and_preserves_exempt_and_monuments() {
        let Some(mut rf) = game() else {
            return;
        };
        let r: Run = run(&mut rf, Mode::Enemies, Bm::Off, false);
        let mut kept: usize = 0;
        for (a, b) in pairs(&r) {
            let want: Option<String> = match classify(name(a)).filter(|_| !gyaml(a).starts_with(MONUMENT)) {
                Some(Kind::Display(x)) => soul_of(x).map(|s| format!("Ootrr_EnemySoul_{s}")),
                Some(Kind::Undefeated(x)) => soul_of(x).map(|_| HIDDEN.to_string()),
                None => None,
            };
            match want {
                Some(w) => assert_eq!(b.get(KEY), Some(&presence(&w)), "{} {}", gyaml(a), name(a)),
                None => {
                    assert_eq!(a, b, "{}", gyaml(a));
                    kept += usize::from(a.get(KEY).is_some());
                }
            }
        }
        for (actor, soul) in [("Enemy_Dekubaba_Dictionary", "Deku_Baba"), ("Enemy_Stalfos_Dictionary", "Stalfos"), ("Weapon_PoeCantera_Dictionary", "Poe")] {
            assert!(of(&r, actor).iter().all(|(_, b)| b.get(KEY) == Some(&presence(&flag(soul)))), "{actor}");
        }
        assert_eq!(name(of(&r, "Enemy_Stalfos_Dictionary")[0].0), "HaveDefeatedEnemy_Enemy_Stalfos_ShadowTemple");
        let plate: (&Nd, &Nd) = of(&r, "Land_Dream_EnemyPedestalPlate_01").into_iter().find(|(a, _)| name(a) == "DreamWorldPlate_Enemy_Dekubaba").unwrap();
        assert_eq!(plate.1.get(KEY), Some(&presence("Ootrr_EnemySoul_Deku_Baba")));
        assert_eq!(name(of(&r, "Enemy_Dekubaba_Dictionary_Undefeated")[0].1), HIDDEN);
        for on in [&[][..], &["Ootrr_EnemySoul_Anubis"][..], &["Ootrr_EnemySoul_Deku_Baba"][..]] {
            assert!(!holds(&r, HIDDEN, on), "{on:?}");
        }
        let mut fixed: usize = 0;
        for (a, b) in pairs(&r) {
            let g: &str = gyaml(a);
            if ["Enemy_Scrub_Business_Dictionary", "Enemy_Scrub_Deku_Dictionary", "Enemy_Skulltula_Gold_Dictionary"].contains(&g) || g.starts_with(BOSS) || g.starts_with(MONUMENT) || name(a) == "DreamWorld_CompleteStatue" {
                assert!(a.get(KEY).is_some() && a.get(KEY) == b.get(KEY), "{g}");
                fixed += 1;
            }
        }
        println!("MUSEUM by enemy: {:?}, {kept} presences kept, {fixed} of them checked by name", r.t);
        assert_eq!((r.t.plain + r.t.hidden + kept, r.t.joined), (r.was.iter().filter(|a| a.get(KEY).is_some()).count(), 0));
        assert!(fixed > 0 && r.t.plain > 0 && r.t.hidden > 0);
        let again = |p: &str| -> Option<Vec<u8>> { r.outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        for mode in [Mode::Enemies, Mode::Regional] {
            assert!(stage(&mut rf, &again, mode, Bm::Off, false).is_err(), "a second patch is refused");
        }
    }

    #[test]
    fn boss_souls_and_gold_skulltula_gate_their_museum_displays_when_enabled() {
        let Some(mut rf) = game() else {
            return;
        };
        let r: Run = run(&mut rf, Mode::Enemies, Bm::All, true);
        let mut want: Vec<(String, &str)> = bo::BOSSES.iter().map(|b| (b.dict.to_string(), b.flag)).collect();
        want.push(("Enemy_DungeonBoss_Ganon_Dictionary".to_string(), bo::GANON_FLAG));
        want.push(("Land_Dream_EnemyBlackFade_A_01".to_string(), "Ootrr_BossSoul_Barinade"));
        want.push(("Enemy_Skulltula_Gold_Dictionary".to_string(), "Ootrr_EnemySoul_Gold_Skulltula"));
        for (actor, f) in &want {
            assert!(of(&r, actor).iter().all(|(_, b)| b.get(KEY) == Some(&presence(f))), "{actor}");
        }
        assert_eq!(name(of(&r, "Enemy_Skulltula_Gold_Dictionary_Undefeated")[0].1), HIDDEN);
        for m in ["Obj_Dream_Battle_StoneMonument_A_01", "Obj_Dream_Battle_StoneMonument_A_02", "Obj_Dream_Battle_StoneMonument_A_03"] {
            assert!(of(&r, m).iter().all(|(a, b)| a == b), "{m}");
        }
        let count = |p: &str| -> usize { r.now.iter().filter(|b| name(b).starts_with(p)).count() };
        let (bosses, gold): (usize, usize) = (count("Ootrr_BossSoul_"), count("Ootrr_EnemySoul_Gold_Skulltula"));
        println!("MUSEUM all souls: {:?}, {bosses} boss pieces, {gold} Gold Skulltula pieces", r.t);
        assert!(pairs(&r).filter(|(a, _)| !gyaml(a).starts_with(MONUMENT) && name(a).starts_with("HaveDefeatedEnemy_Enemy_DungeonBoss_")).all(|(_, b)| name(b).starts_with("Ootrr_BossSoul_")));
        let part: Run = run(&mut rf, Mode::Enemies, Bm::Ganon, false);
        assert_eq!(name(of(&part, "Enemy_DungeonBoss_Ganondorf_Dictionary")[0].1), bo::GANON_FLAG);
        assert!(of(&part, "Enemy_DungeonBoss_Gohma_Dictionary").iter().all(|(a, b)| a == b));
    }

    #[test]
    fn by_region_gates_every_display_by_its_region_souls_and_validates_all_boolexps() {
        let Some(mut rf) = game() else {
            return;
        };
        let r: Run = run(&mut rf, Mode::Regional, Bm::Off, false);
        let regions: Tree<u64, &str> = souls::REGIONS.iter().map(|b| (u64::from(hn(b.flag)), b.flag)).collect();
        let rows: Vec<Nd> = table(&r.list, "BoolExp");
        let mut names: BS<String> = BS::new();
        for (a, b) in pairs(&r).filter(|(a, _)| !gyaml(a).starts_with(MONUMENT)) {
            let (Some(Kind::Display(x)), n) = (classify(name(a)), name(b)) else {
                continue;
            };
            if soul_of(x).is_none() {
                assert_eq!(a, b, "{}", gyaml(a));
                continue;
            }
            if n.starts_with("Ootrr_EnemySoul_Region_") {
                assert!(regions.values().any(|f| *f == n), "{n}");
                continue;
            }
            assert_eq!(n, format!("Ootrr_Museum_{x}"));
            names.insert(n.to_string());
        }
        for n in &names {
            let row: &Nd = rows.iter().find(|w| row_hash(w) == Some(u64::from(hn(n)))).unwrap();
            let v: &[Nd] = row.get("Values").and_then(Nd::as_arr).unwrap();
            let read_flags: Vec<&str> = v.iter().filter(|x| **x != tok(OP_OR, None)).map(|x| *regions.iter().find(|(h, _)| *x == tok(OP_BOOL, Some(**h))).unwrap_or_else(|| panic!("{n}: {x:?}")).1).collect();
            assert!(read_flags.len() >= 2 && v.len() == read_flags.len() * 2 - 1, "{n}");
            assert!(!holds(&r, n, &[]), "{n} shows without a soul");
            for f in souls::REGIONS.iter().map(|b| b.flag) {
                assert_eq!(holds(&r, n, &[f]), read_flags.contains(&f), "{n} {f}");
            }
        }
        for (actor, f) in [("Enemy_Stalchild_Dictionary", "HField"), ("Enemy_SkullKid_Dictionary", "LostWd"), ("Enemy_Leever_Dictionary", "Waste"), ("Enemy_Gohma_Larva_Dictionary", "DekuTree")] {
            assert_eq!(name(of(&r, actor)[0].1), format!("Ootrr_EnemySoul_Region_{f}"), "{actor}");
        }
        let gibdo: &str = name(of(&r, "Enemy_Gibdo_Dictionary")[0].1);
        assert!(holds(&r, gibdo, &["Ootrr_EnemySoul_Region_Well"]) && holds(&r, gibdo, &["Ootrr_EnemySoul_Region_Shadow"]) && !holds(&r, gibdo, &["Ootrr_EnemySoul_Region_Market"]));
        println!("MUSEUM by region: {:?}, {} formulas", r.t, names.len());
        assert!(r.t.joined > 0 && r.t.plain > 0 && !names.is_empty());
    }
}
