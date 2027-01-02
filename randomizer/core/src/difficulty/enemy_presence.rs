use std::collections::{BTreeMap as Tree, BTreeSet as BS, HashMap as Map};

use crate::bool_exp::{self as bx, row_hash, tok, OP_AND, OP_BOOL, OP_NOT};
use crate::byml::{Byml as By, Node as Nd};
use crate::chest_slot::LIST;
use crate::difficulty::ambush::ROW;
use crate::difficulty::enemy_bound::{full, Counts as Ct, Row, Verdict as Vd};
use crate::enemy_rando::data::{Data, Source as Src};
use crate::enemy_rando::write::{dead_hand_refs, origin, Put, BANC};
use crate::difficulty::encounters::{FINGERS, HAND};
use crate::difficulty::extras::{files, gyaml, raw, EXT};
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::error::{Error as E, Res};
use crate::flags::hash_name as hn;
use crate::placement::hash_of as hof;
use crate::qol::{edit_zs, Have as Hv};
use crate::romfs::Romfs as Rf;
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const KEY: &str = "Presence";
pub const KEYS: [&str; 3] = ["FlagName", "IsCheckLazy", "IsNegation"];
pub const JOIN: &str = "_And_";
pub const NOT: &str = "_Not";
pub const SOIL: &str = "Enemy_Skulltula_Gold_IsMagicBeanSoil";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub plain: usize,
    pub exp: usize,
    pub formulas: usize,
    pub maps: BS<String>,
    pub files: usize,
    pub unwritten: usize,
    pub ambush: usize,
}

pub type Want = Tree<String, Map<u64, (String, String)>>;

pub fn flag(soul: &str) -> String {
    format!("{FP}{soul}")
}

pub fn presence(name: &str) -> Nd {
    presence_as(name, true)
}

fn presence_as(name: &str, lazy: bool) -> Nd {
    Nd::Map(vec![(KEYS[0].to_string(), Nd::Str(name.to_string())), (KEYS[1].to_string(), Nd::Bool(lazy)), (KEYS[2].to_string(), Nd::Bool(false))])
}

pub fn in_soil(a: &Nd) -> bool {
    a.get("Dynamic").and_then(|d| d.get(SOIL)) == Some(&Nd::Bool(true))
}

fn table<'a>(y: &'a By, name: &str) -> Res<&'a [Nd]> {
    y.root.get("Data").and_then(|d| d.get(name)).and_then(Nd::as_arr).ok_or_else(|| E::Msg(format!("enemy souls: the game data list has no {name} table")))
}

fn has(rows: &[Nd], name: &str) -> bool {
    let k: u64 = u64::from(hn(name));
    rows.iter().any(|r| row_hash(r) == Some(k))
}

pub fn old_terms(list: &By, p: &Nd) -> Res<(String, Vec<Nd>)> {
    let Nd::Map(m) = p else {
        return Err(E::Format("enemy souls: a presence is not a map"));
    };
    if let Some(k) = m.iter().find(|e| !KEYS.contains(&e.0.as_str())) {
        return Err(E::Msg(format!("enemy souls: a presence has the key {}, which the soul formula cannot keep", k.0)));
    }
    let name: &str = p.get(KEYS[0]).and_then(Nd::as_str).filter(|s| !s.is_empty()).ok_or(E::Format("enemy souls: a presence names no flag"))?;
    if name.starts_with(FP) {
        return Err(E::Msg(format!("enemy souls: the presence {name} already asks for a soul (a second patch)")));
    }
    let k: u64 = u64::from(hn(name));
    let mut out: Vec<Nd> = if has(table(list, "Bool")?, name) {
        vec![tok(OP_BOOL, Some(k))]
    } else {
        let r: &Nd = table(list, "BoolExp")?.iter().find(|r| row_hash(r) == Some(k)).ok_or_else(|| E::Msg(format!("enemy souls: the presence flag {name} is no Bool and no BoolExp")))?;
        r.get("Values").and_then(Nd::as_arr).map(|v| v.to_vec()).ok_or_else(|| E::Msg(format!("enemy souls: {name} has no formula")))?
    };
    let neg: bool = p.get(KEYS[2]) == Some(&Nd::Bool(true));
    if neg {
        out.push(tok(OP_NOT, None));
    }
    Ok((format!("{name}{}", if neg { NOT } else { "" }), out))
}

pub fn exp_name(soul: &str, old: &str) -> String {
    format!("{soul}{JOIN}{old}")
}

fn soul_flag(d: &Data, r: &Row) -> String {
    r.souls(d).iter().map(|s| flag(s)).collect::<Vec<String>>().join(JOIN)
}

pub(crate) fn soul_terms(soul: &str) -> Vec<Nd> {
    let mut v: Vec<Nd> = Vec::new();
    for (i, f) in soul.split(JOIN).enumerate() {
        v.push(tok(OP_BOOL, Some(u64::from(hn(f)))));
        if i > 0 {
            v.push(tok(OP_AND, None));
        }
    }
    v
}

pub fn formula(soul: &str, old: Vec<Nd>) -> Vec<Nd> {
    let mut v: Vec<Nd> = soul_terms(soul);
    v.extend(old);
    v.push(tok(OP_AND, None));
    v
}

fn keep(exps: &mut Tree<String, Vec<Nd>>, name: &str, f: Vec<Nd>) -> Res<()> {
    match exps.get(name) {
        Some(g) if *g != f => Err(E::Msg(format!("enemy souls: two formulas named {name}"))),
        Some(_) => Ok(()),
        None => {
            exps.insert(name.to_string(), f);
            Ok(())
        }
    }
}

pub fn apply(a: &mut Nd, soul: &str, list: &By, exps: &mut Tree<String, Vec<Nd>>) -> Res<bool> {
    let Some(p) = a.get(KEY) else {
        if soul.contains(JOIN) {
            keep(exps, soul, soul_terms(soul))?;
        }
        a.set(KEY, presence(soul));
        return Ok(false);
    };
    let lazy: bool = !in_soil(a) || p.get(KEYS[1]) != Some(&Nd::Bool(false));
    let (old, terms): (String, Vec<Nd>) = old_terms(list, p)?;
    let name: String = exp_name(soul, &old);
    keep(exps, &name, formula(soul, terms))?;
    a.set(KEY, presence_as(&name, lazy));
    Ok(true)
}

pub fn put(w: &mut Want, file: &str, h: u64, id: &str, f: &str) -> Res<()> {
    let m: &mut Map<u64, (String, String)> = w.entry(file.to_string()).or_default();
    match m.get(&h) {
        Some(x) if x.0 != id || x.1 != f => Err(E::Msg(format!("enemy souls: {file} {h:016x} is both {} ({}) and {id} ({f})", x.0, x.1))),
        Some(_) => Ok(()),
        None => {
            m.insert(h, (id.to_string(), f.to_string()));
            Ok(())
        }
    }
}

fn dir_of(file: &str) -> &str {
    file.rsplit_once('/').map_or(file, |x| x.0)
}

pub fn stage(rf: &mut Rf, have: Hv, d: &Data, rows: &[Row], puts: &[Put]) -> Res<(Vec<Ot>, Tally)> {
    let mut t: Tally = Tally::default();
    let (spiders, bound): (Vec<&Row>, Vec<&Row>) = rows.iter().filter(|r| matches!(r.verdict, Vd::Bound(_))).partition(|r| r.id.starts_with(ROW));
    for x in puts.iter().filter(|x| spiders.iter().any(|r| r.id == x.id)) {
        t.ambush += x.hashes.len();
        t.maps.insert(dir_of(&x.file).to_string());
    }
    if bound.is_empty() {
        return Ok((Vec::new(), t));
    }
    let all: Vec<String> = files(rf)?;
    let mut want: Want = Tree::new();
    let mut need: Map<String, Option<usize>> = Map::new();
    for r in bound {
        let f: String = soul_flag(d, r);
        match d.placement(&r.id).filter(|p| p.source == Src::Vanilla) {
            Some(p) => {
                let h: u64 = p.hash.ok_or_else(|| E::Msg(format!("enemy souls: {}: the placement has no hash", r.id)))?;
                let dir: String = format!("{BANC}{}/", p.map);
                for file in all.iter().filter(|x| x.starts_with(&dir) && x.ends_with(EXT)) {
                    put(&mut want, file, h, &r.id, &f)?;
                }
                need.insert(r.id.clone(), None);
            }
            None => {
                let ps: Vec<&Put> = puts.iter().filter(|x| x.id == r.id).collect();
                if ps.is_empty() {
                    t.unwritten += 1;
                    continue;
                }
                for x in &ps {
                    for h in &x.hashes {
                        put(&mut want, &x.file, *h, &r.id, &f)?;
                    }
                }
                need.insert(r.id.clone(), Some(ps.iter().map(|x| x.hashes.len()).sum()));
            }
        }
    }
    commit(rf, have, want, need, t)
}

pub fn commit(rf: &mut Rf, have: Hv, want: Want, need: Map<String, Option<usize>>, mut t: Tally) -> Res<(Vec<Ot>, Tally)> {
    let list: By = By::parse(&raw(rf, have, LIST)?.0)?;
    let mut exps: Tree<String, Vec<Nd>> = Tree::new();
    let mut hits: Map<String, usize> = Map::new();
    let mut outs: Vec<Ot> = Vec::new();
    for (file, hs) in &want {
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, file)?;
        let mut y: By = By::parse(&b)?;
        let Some(acts) = y.root.get_mut("Actors").and_then(Nd::as_arr_mut) else {
            continue;
        };
        let mut n: usize = 0;
        let mut hands: Map<u64, (Option<Nd>, &String)> = Map::new();
        for a in acts.iter_mut() {
            let Some((h, (pid, f))) = hof(a).and_then(|h| hs.get(&h).map(|x| (h, x))) else {
                continue;
            };
            let was: Option<Nd> = a.get(KEY).cloned();
            if apply(a, f, &list, &mut exps)? {
                t.exp += 1;
            } else {
                t.plain += 1;
            }
            if origin(gyaml(a)) == HAND {
                hands.extend(dead_hand_refs(a, h).into_iter().map(|d| (d, (was.clone(), f))));
            }
            *hits.entry(pid.clone()).or_insert(0) += 1;
            n += 1;
        }
        for a in acts.iter_mut().filter(|a| gyaml(a) == FINGERS || gyaml(a) == crate::custom_enemies::dead_hand::MOB_HAND_CLASS) {
            let Some((was, f)) = hof(a).and_then(|h| hands.get(&h)) else {
                continue;
            };
            if a.get(KEY).is_some() && a.get(KEY) != was.as_ref() {
                continue;
            }
            if apply(a, f, &list, &mut exps)? {
                t.exp += 1;
            } else {
                t.plain += 1;
            }
            n += 1;
        }
        if n == 0 {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        outs.push(Ot { path: file.to_string(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? });
        t.maps.insert(dir_of(file).to_string());
    }
    for (id, n) in &need {
        let got: usize = hits.get(id).copied().unwrap_or(0);
        if got == 0 || n.is_some_and(|n| n != got) {
            return Err(E::Msg(format!("enemy souls: {id}: its actor was found {got} times in the staged map files")));
        }
    }
    t.formulas = exps.keys().filter(|n| !n.split(JOIN).all(|p| p.starts_with(FP))).count();
    t.files = outs.len();
    let have_exps: &[Nd] = table(&list, "BoolExp")?;
    exps.retain(|name, f| !have_exps.iter().any(|r| row_hash(r) == Some(u64::from(hn(name))) && r.get("Values").and_then(Nd::as_arr) == Some(f.as_slice())));
    if !exps.is_empty() {
        let rows: Vec<(String, Vec<Nd>)> = exps.into_iter().collect();
        outs.push(edit_zs(rf, have, LIST, |r: &[u8]| {
            let mut y: By = By::parse(r)?;
            bx::add(&mut y, &rows, "enemy souls")?;
            y.write()
        })?);
    }
    Ok((outs, t))
}

pub fn note(c: &Ct, t: &Tally) -> String {
    format!(
        "Enemy souls: {} enemies wait for their soul in {} maps ({} as their own presence, {} under {} formulas that keep their old condition, {} through the Zora's Domain ambush, {} extra placements not written); {}.",
        t.plain + t.exp + t.ambush,
        t.maps.len(),
        t.plain,
        t.exp,
        t.formulas,
        t.ambush,
        t.unwritten,
        full(c)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::enemy_bound::{bound, counts, Why};
    use crate::enemy_rando::data::{data, Placement};
    use crate::enemy_rando::plan::{self as plan, Add, Pick};
    use crate::difficulty::{self as dm, encounters as enc, swap_mix::Mix, Opts};
    use crate::flow_sim::db::Db;
    use crate::flow_sim::expr::truth;
    use crate::flow_sim::state::{State, V};

    fn game() -> Option<Rf> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Rf::open(std::path::Path::new(&root)).unwrap())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn row(name: &str, extra: Vec<(String, Nd)>) -> Nd {
        let mut m: Vec<(String, Nd)> = vec![("Hash".to_string(), Nd::U32(hn(name)))];
        m.extend(extra);
        Nd::Map(m)
    }

    fn planted_list() -> By {
        let bools: Vec<Nd> = ["Old_Flag", "Ootrr_EnemySoul_A"].iter().map(|n| row(n, vec![("DefaultValue".to_string(), Nd::Bool(false))])).collect();
        let exp = |n: &str, v: Vec<Nd>| row(n, vec![("ResetTypeValue".to_string(), Nd::I32(1)), ("SaveFileIndex".to_string(), Nd::I32(-1)), ("Values".to_string(), Nd::Arr(v))]);
        let exps: Vec<Nd> = vec![exp(bx::TEMPLATE, vec![tok(OP_BOOL, Some(u64::from(hn("Old_Flag"))))]), exp("Old_Exp", vec![tok(OP_BOOL, Some(u64::from(hn("Old_Flag")))), tok(OP_NOT, None)])];
        By { root: Nd::Map(vec![("Data".to_string(), Nd::Map(vec![("Bool".to_string(), Nd::Arr(bools)), ("BoolExp".to_string(), Nd::Arr(exps))]))]), version: 7, big: false }
    }

    fn old(name: &str, neg: bool, lazy: bool) -> Nd {
        Nd::Map(vec![(KEYS[0].to_string(), Nd::Str(name.to_string())), (KEYS[1].to_string(), Nd::Bool(lazy)), (KEYS[2].to_string(), Nd::Bool(neg))])
    }

    fn actor(p: Option<Nd>) -> Nd {
        let mut a: Nd = Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_X".to_string())), ("Hash".to_string(), Nd::U64(7))]);
        if let Some(p) = p {
            a.set(KEY, p);
        }
        a
    }

    fn st(soul: bool, raw: bool) -> State {
        let mut s: State = State::new();
        s.v.insert(hn("Ootrr_EnemySoul_A"), V::B(soul));
        s.v.insert(hn("Old_Flag"), V::B(raw));
        s
    }

    #[test]
    fn a_soul_presence_is_plain_without_an_old_one_and_a_formula_soul_and_old_with_one_on_planted_data() {
        let l: By = planted_list();
        let s: &str = "Ootrr_EnemySoul_A";
        let mut exps: Tree<String, Vec<Nd>> = Tree::new();
        let mut a: Nd = actor(None);
        assert!(!apply(&mut a, s, &l, &mut exps).unwrap());
        assert_eq!(a.get(KEY), Some(&presence(s)));
        assert!(exps.is_empty());
        let cases: [(&str, bool, bool); 4] = [("Old_Flag", false, false), ("Old_Flag", true, true), ("Old_Exp", false, true), ("Old_Exp", true, false)];
        for (n, neg, lazy) in cases {
            let mut a: Nd = actor(Some(old(n, neg, lazy)));
            assert!(apply(&mut a, s, &l, &mut exps).unwrap());
            let name: String = exp_name(s, &format!("{n}{}", if neg { NOT } else { "" }));
            assert_eq!(a.get(KEY), Some(&presence(&name)));
            let mut b: Nd = a.clone();
            b.set(KEY, actor(Some(old(n, neg, lazy))).get(KEY).unwrap().clone());
            assert_eq!(b, actor(Some(old(n, neg, lazy))), "only the presence changes");
        }
        assert_eq!(exps.len(), 4);
        let mut y: By = l.clone();
        bx::add(&mut y, &exps.clone().into_iter().collect::<Vec<(String, Vec<Nd>)>>(), "t").unwrap();
        let db: Db = Db::from_list(&y).unwrap();
        for (n, neg, _) in cases {
            let name: String = exp_name(s, &format!("{n}{}", if neg { NOT } else { "" }));
            let v: &[Nd] = exps.get(&name).unwrap();
            assert_eq!(v[0], tok(OP_BOOL, Some(u64::from(hn(s)))));
            assert_eq!(v.last(), Some(&tok(OP_AND, None)));
            for soul in [false, true] {
                for raw in [false, true] {
                    let base: bool = if n == "Old_Flag" { raw } else { !raw };
                    let want: bool = soul && (base != neg);
                    assert_eq!(truth(&db, &st(soul, raw), hn(&name), 0), Some(want), "{name} soul {soul} raw {raw}");
                }
            }
        }
        let mut twice: Nd = a.clone();
        assert!(apply(&mut twice, s, &l, &mut exps).is_err(), "a second patch is refused");
        let mut plain: Nd = actor(None);
        apply(&mut plain, s, &l, &mut exps).unwrap();
        assert!(apply(&mut plain, s, &l, &mut exps).is_err(), "a second patch is refused");
        assert!(apply(&mut actor(Some(old("Nope", false, true))), s, &l, &mut exps).is_err());
        let mut odd: Nd = old("Old_Flag", false, true);
        odd.set("Other", Nd::Bool(true));
        assert!(apply(&mut actor(Some(odd)), s, &l, &mut exps).is_err());
    }

    #[test]
    fn a_soft_soil_gold_skulltula_keeps_its_own_check_and_every_other_actor_gets_the_lazy_one_on_planted_data() {
        let l: By = planted_list();
        let s: &str = "Ootrr_EnemySoul_A";
        for (soil, was, want) in [(true, false, false), (true, true, true), (false, false, true), (false, true, true)] {
            let mut a: Nd = actor(Some(old("Old_Flag", false, was)));
            a.set("Dynamic", Nd::Map(vec![(SOIL.to_string(), Nd::Bool(soil))]));
            let mut exps: Tree<String, Vec<Nd>> = Tree::new();
            assert!(apply(&mut a, s, &l, &mut exps).unwrap());
            assert_eq!(a.get(KEY), Some(&old(&exp_name(s, "Old_Flag"), false, want)), "soil {soil}, lazy before {was}");
        }
    }

    #[test]
    fn every_soft_soil_gold_skulltula_waits_for_its_soul_and_keeps_the_check_its_soil_needs() {
        let Some(mut rf) = game() else {
            return;
        };
        let cd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let flagged: Vec<u8> = crate::zs::compress_raw(&gold_list(&mut rf), None).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(flagged.clone()) } else { None } };
        let (outs, _): (Vec<Ot>, Tally) = crate::difficulty::gold_presence::stage(&mut rf, &have, &cd).unwrap();
        let start: String = exp_name(crate::enemy_souls::souls::GOLD[0].flag, "Gimmick_MagicBeanSoil_");
        let mut linked: usize = 0;
        let mut locked: usize = 0;
        let mut bad: Vec<String> = Vec::new();
        for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let acts: Vec<Nd> = actors(&By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap());
            for a in acts.iter().filter(|a| in_soil(a)) {
                let h: u64 = hof(a).unwrap();
                let soils: usize = acts
                    .iter()
                    .filter(|x| x.get("Dynamic").is_some_and(|d| d.get("DiveInsectGameData").is_some()))
                    .filter(|x| x.get("Links").and_then(Nd::as_arr).is_some_and(|l| l.iter().any(|k| k.get("Dst") == Some(&Nd::U64(h)))))
                    .count();
                assert_eq!(soils, 1, "{} {h}: one soil names it", o.path);
                linked += 1;
                let p: &Nd = a.get(KEY).unwrap();
                locked += usize::from(p.get(KEYS[0]).and_then(Nd::as_str).unwrap().starts_with(&start));
                if p.get(KEYS[1]) != Some(&Nd::Bool(false)) {
                    bad.push(format!("{} {h}", o.path));
                }
            }
        }
        println!("SOIL {linked} soft soil Gold Skulltulas, {locked} wait for the soul, {} with a lazy check", bad.len());
        assert_eq!((linked, locked), (10, 10));
        assert!(bad.is_empty(), "{} of {linked} soft soil Gold Skulltulas have a lazy check: {bad:?}", bad.len());
    }

    fn actors(y: &By) -> Vec<Nd> {
        y.root.get("Actors").and_then(Nd::as_arr).unwrap_or(&[]).to_vec()
    }

    fn rest(y: &By) -> Nd {
        let mut r: Nd = y.root.clone();
        r.remove("Actors");
        r
    }

    struct Seen {
        plain: usize,
        exp: usize,
        files: usize,
        maps: BS<String>,
        kept: usize,
        eager: Vec<String>,
    }

    fn strip_seals(was: &By, now: &By) -> By {
        let mut r: Nd = now.root.clone();
        let mut hashes: BS<u64> = BS::new();
        if let Some(aigs) = r.get_mut("AiGroups").and_then(Nd::as_arr_mut) {
            let mut keep: Vec<Nd> = Vec::with_capacity(aigs.len());
            for g in aigs.drain(..) {
                let is_seal: bool = g.get("Logic").and_then(Nd::as_str) == Some(crate::difficulty::enemy_seals::SEAL_MODULE);
                if is_seal {
                    if let Some(refs) = g.get("References").and_then(Nd::as_arr) {
                        for rf in refs {
                            if let Some(Nd::U64(h)) = rf.get("Reference") {
                                hashes.insert(*h);
                            }
                        }
                    }
                } else {
                    keep.push(g);
                }
            }
            *aigs = keep;
        }
        if let Some(acts) = r.get_mut("Actors").and_then(Nd::as_arr_mut) {
            acts.retain(|a| !crate::difficulty::leever_forbid::is_zone(a));
            if !hashes.is_empty() {
                acts.retain(|a| hof(a).is_none_or(|h| !hashes.contains(&h)));
            }
            if let Some(was_acts) = was.root.get("Actors").and_then(Nd::as_arr) {
                for a in acts.iter_mut() {
                    let (Some(h), Some(cur)) = (hof(a), a.get("Gyaml").and_then(Nd::as_str)) else {
                        continue;
                    };
                    let Some(sb) = crate::difficulty::gates::SOUL_BARRIERS.iter().find(|b| b.name == cur) else {
                        continue;
                    };
                    if was_acts.iter().any(|w| hof(w) == Some(h) && w.get("Gyaml").and_then(Nd::as_str) == Some(sb.base)) {
                        a.set("Gyaml", Nd::Str(sb.base.to_string()));
                    }
                }
            }
        }
        if hashes.is_empty() {
            return By { root: r, version: now.version, big: now.big };
        }
        for key in ["SimultaneousGroups", "FarDeleteGroups"] {
            if let Some(arr) = r.get_mut(key).and_then(Nd::as_arr_mut) {
                arr.retain(|g| {
                    let Some(acts) = g.as_arr().or_else(|| g.get("Actors").and_then(Nd::as_arr)) else {
                        return true;
                    };
                    !acts.iter().any(|x| matches!(x, Nd::U64(h) if hashes.contains(h)))
                });
                if arr.is_empty() && was.root.get(key).is_none() {
                    r.remove(key);
                }
            }
        }
        if r.get("AiGroups").and_then(Nd::as_arr).is_some_and(|a| a.is_empty()) && was.root.get("AiGroups").is_none() {
            r.remove("AiGroups");
        }
        By { root: r, version: now.version, big: now.big }
    }

    fn compare(rf: &mut Rf, outs: &[Ot], base: &dyn Fn(&mut Rf, &str) -> Vec<u8>, souls: &Map<String, Map<u64, String>>, list: &By, built: &By) -> Seen {
        let db: Db = Db::from_list(built).unwrap();
        let exps: &[Nd] = table(built, "BoolExp").unwrap();
        let mut s: Seen = Seen { plain: 0, exp: 0, files: 0, maps: BS::new(), kept: 0, eager: Vec::new() };
        let mut bad: Vec<String> = Vec::new();
        for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let was: By = By::parse(&base(rf, &o.path)).unwrap();
            let raw_now: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let now: By = strip_seals(&was, &raw_now);
            assert_eq!(rest(&was), rest(&now), "{}: something besides the actors changed", o.path);
            let (va, na): (Vec<Nd>, Vec<Nd>) = (actors(&was), actors(&now));
            assert_eq!(va.len(), na.len(), "{}", o.path);
            let want: Option<&Map<u64, String>> = souls.get(&o.path);
            let mut n: usize = 0;
            for (a, b) in va.iter().zip(&na) {
                let f: Option<&String> = hof(a).and_then(|h| want.and_then(|w| w.get(&h)));
                let Some(f) = f else {
                    if a != b {
                        bad.push(format!("{} {:?}: an unbound actor changed", o.path, hof(a)));
                    }
                    s.kept += 1;
                    continue;
                };
                n += 1;
                let mut back: Nd = b.clone();
                match a.get(KEY) {
                    Some(p) => back.set(KEY, p.clone()),
                    None => back.remove(KEY),
                };
                if &back != a {
                    bad.push(format!("{} {:?}: more than the presence changed", o.path, hof(a)));
                }
                match a.get(KEY) {
                    None => {
                        s.plain += 1;
                        if b.get(KEY) != Some(&presence(f)) {
                            bad.push(format!("{} {:?}: no plain soul presence", o.path, hof(a)));
                        }
                    }
                    Some(p) => {
                        s.exp += 1;
                        if p.get(KEYS[1]) != Some(&Nd::Bool(true)) {
                            s.eager.push(format!("{} | {} | {} | {:?}", dir_of(&o.path), crate::difficulty::extras::gyaml(a), p.get(KEYS[0]).and_then(Nd::as_str).unwrap_or(""), hof(a)));
                        }
                        let (on, terms): (String, Vec<Nd>) = old_terms(list, p).unwrap();
                        let name: String = exp_name(f, &on);
                        if b.get(KEY) != Some(&presence_as(&name, !in_soil(a))) {
                            bad.push(format!("{} {:?}: not the formula presence {name}", o.path, hof(a)));
                            continue;
                        }
                        let r: Option<&Nd> = exps.iter().find(|r| row_hash(r) == Some(u64::from(hn(&name))));
                        let v: Vec<Nd> = r.and_then(|r| r.get("Values")).and_then(Nd::as_arr).map(|v| v.to_vec()).unwrap_or_default();
                        if v != formula(f, terms) {
                            bad.push(format!("{name}: the formula is not soul, old, and"));
                        }
                        let old_name: &str = p.get(KEYS[0]).and_then(Nd::as_str).unwrap();
                        let neg: bool = p.get(KEYS[2]) == Some(&Nd::Bool(true));
                        let mut x: State = State::new();
                        x.v.insert(hn(f), V::B(false));
                        if truth(&db, &x, hn(&name), 0) != Some(false) {
                            bad.push(format!("{name}: shows without the soul"));
                        }
                        x.v.insert(hn(f), V::B(true));
                        let o: Option<bool> = truth(&db, &x, hn(old_name), 0).map(|b| b != neg);
                        if o.is_none() || truth(&db, &x, hn(&name), 0) != o {
                            bad.push(format!("{name}: with the soul it is not the old condition"));
                        }
                    }
                }
            }
            if n > 0 {
                s.files += 1;
                s.maps.insert(dir_of(&o.path).to_string());
            }
        }
        assert!(bad.is_empty(), "{} faults, first: {:?}", bad.len(), &bad[..bad.len().min(10)]);
        s
    }

    fn vanilla_souls(rf: &Rf, d: &Data, rows: &[Row]) -> Map<String, Map<u64, String>> {
        let all: Vec<String> = files(rf).unwrap();
        let mut m: Map<String, Map<u64, String>> = Map::new();
        for r in rows {
            let (Vd::Bound(_), Some(p)) = (&r.verdict, d.placement(&r.id).filter(|p| p.source == Src::Vanilla)) else {
                continue;
            };
            for f in all.iter().filter(|f| f.starts_with(&format!("{BANC}{}/", p.map)) && f.ends_with(EXT)) {
                m.entry(f.clone()).or_default().insert(p.hash.unwrap(), soul_flag(d, r));
            }
        }
        m
    }

    fn with_flags(rf: &mut Rf) -> Vec<u8> {
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        crate::enemy_souls::flags::add_flags(&raw).unwrap()
    }

    fn list_of(rf: &mut Rf, outs: &[Ot]) -> By {
        By::parse(&rf.zs.decompress(&outs.iter().find(|o| o.path == LIST).unwrap().z).unwrap()).unwrap()
    }

    #[test]
    fn every_bound_vanilla_placement_reads_its_soul_and_nothing_else_in_any_map_changes() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let c: Ct = counts(&rows);
        assert!(c.bound > 0);
        let flagged: Vec<u8> = crate::zs::compress_raw(&with_flags(&mut rf), None).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(flagged.clone()) } else { None } };
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &have, d, &rows, &[]).unwrap();
        let list: By = By::parse(&with_flags(&mut rf)).unwrap();
        let built: By = list_of(&mut rf, &outs);
        let souls: Map<String, Map<u64, String>> = vanilla_souls(&rf, d, &rows);
        let base = |rf: &mut Rf, p: &str| -> Vec<u8> { rf.read_zs(p).unwrap() };
        let s: Seen = compare(&mut rf, &outs, &base, &souls, &list, &built);
        assert_eq!((s.plain, s.exp, s.files, s.maps.len()), (t.plain, t.exp, t.files, t.maps.len()));
        assert_eq!(t.plain + t.exp, c.bound, "each bound vanilla placement is one actor and no Gold Skulltula is among them");
        assert_eq!(t.unwritten, 0);
        assert_eq!(outs.len(), t.files + usize::from(t.formulas > 0));
        let old: By = By::parse(&with_flags(&mut rf)).unwrap();
        let (ob, nb): (&[Nd], &[Nd]) = (table(&old, "BoolExp").unwrap(), table(&built, "BoolExp").unwrap());
        assert_eq!(&nb[..ob.len()], ob, "the game's formulas are kept");
        let joins: BS<String> = rows.iter().filter(|r| matches!(r.verdict, Vd::Bound(_))).map(|r| soul_flag(d, r)).filter(|f| f.contains(JOIN)).collect();
        assert_eq!(nb.len() - ob.len(), t.formulas + joins.len(), "one row per formula that keeps an old condition and one per joined soul {joins:?}");
        assert_eq!(table(&old, "Bool").unwrap(), table(&built, "Bool").unwrap());
        let ids:BS<&str> = rows.iter().filter(|r| matches!(r.verdict, Vd::Unbound(_))).map(|r| r.id.as_str()).collect();
        println!("PRESENCE vanilla, setting on: {} bound ({} plain, {} through {} formulas), {} unbound, {} maps, {} files, {} other actors kept", c.bound, t.plain, t.exp, t.formulas, ids.len(), t.maps.len(), t.files, s.kept);
        println!("PRESENCE {}", note(&c, &t));
        let names: BS<&str> = s.eager.iter().filter_map(|l| l.split(" | ").nth(2)).collect();
        println!("NONLAZY {} actors under {} old flags (of {} formula actors)", s.eager.len(), names.len(), s.exp);
        for l in &s.eager {
            println!("NONLAZY ROW {l}");
        }
        let have2 = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        assert!(stage(&mut rf, &have2, d, &rows, &[]).is_err(), "a second patch is refused");
    }

    const OCTO_GATE: &str = "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_06_Prefab_336b";

    fn octo_presence(rf: &mut Rf, d: &Data, mode: crate::enemy_souls::Mode) -> (Nd, By) {
        let p: &Placement = d.placements.iter().find(|p| p.kind == "Enemy_MiddleBoss_BigOcto" && p.source == Src::Vanilla).unwrap();
        let rows: Vec<Row> = crate::difficulty::enemy_bound::bound_mode(d, mode, &[], &[]);
        let flagged: Vec<u8> = crate::enemy_souls::flags::add_flags_mode(&rf.read_zs(LIST).unwrap(), mode, &[]).unwrap();
        let z: Vec<u8> = crate::zs::compress_raw(&flagged, None).unwrap();
        let have = |x: &str| -> Option<Vec<u8>> { (x == LIST).then(|| z.clone()) };
        let (outs, _): (Vec<Ot>, Tally) = stage(rf, &have, d, &rows, &[]).unwrap();
        let list: By = outs.iter().find(|o| o.path == LIST).map_or_else(|| By::parse(&flagged).unwrap(), |o| By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap());
        let dir: String = format!("{BANC}{}/", p.map);
        let mut got: Vec<Nd> = Vec::new();
        for o in outs.iter().filter(|o| o.path.starts_with(&dir) && o.path.ends_with(EXT)) {
            let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            got.extend(actors(&y).into_iter().filter(|a| hof(a) == p.hash).filter_map(|a| a.get(KEY).cloned()));
        }
        let vanilla: Vec<Nd> = files(rf).unwrap().into_iter().filter(|f| f.starts_with(&dir) && f.ends_with(EXT)).flat_map(|f| actors(&By::parse(&rf.read_zs(&f).unwrap()).unwrap())).filter(|a| hof(a) == p.hash).collect();
        assert!(!vanilla.is_empty() && vanilla.iter().all(|a| a.get(KEY).is_none()), "Big Octo has no presence of its own");
        assert_eq!(got.len(), vanilla.len());
        assert!(got.iter().all(|g| *g == got[0]));
        (got[0].clone(), list)
    }

    #[test]
    fn feat_with_souls_by_enemy_big_octo_appears_only_with_the_octorok_soul_and_the_shabom_soul() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let (octo, shabom): (String, String) = (flag("Octorok"), flag("Shabom"));
        let both: String = exp_name(&octo, &shabom);
        for k in ["Enemy_MiddleBoss_BigOcto", "Enemy_C_BigOcto"] {
            let r: Row = Row { id: "x".to_string(), kind: k.to_string(), verdict: Vd::Bound("Octorok".to_string()) };
            assert_eq!(soul_flag(d, &r), both, "{k}");
            let mut a: Nd = actor(None);
            let mut exps: Tree<String, Vec<Nd>> = Tree::new();
            assert!(!apply(&mut a, &soul_flag(d, &r), &By::parse(&with_flags(&mut rf)).unwrap(), &mut exps).unwrap());
            assert_eq!((a.get(KEY), exps.get(&both)), (Some(&presence(&both)), Some(&vec![tok(OP_BOOL, Some(u64::from(hn(&octo)))), tok(OP_BOOL, Some(u64::from(hn(&shabom)))), tok(OP_AND, None)])), "{k}");
        }
        let (p, list): (Nd, By) = octo_presence(&mut rf, d, crate::enemy_souls::Mode::Enemies);
        assert_eq!(p, presence(&both));
        let db: Db = Db::from_list(&list).unwrap();
        for (o, s) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut x: State = State::new();
            x.v.insert(hn(&octo), V::B(o));
            x.v.insert(hn(&shabom), V::B(s));
            println!("BIGOCTO by enemy: Octorok soul {o}, Shabom soul {s}: shown {:?}", truth(&db, &x, hn(&both), 0));
            assert_eq!(truth(&db, &x, hn(&both), 0), Some(o && s), "Octorok {o} Shabom {s}");
        }
    }

    #[test]
    fn feat_with_souls_by_enemy_big_octos_gate_shutter_asks_for_the_octorok_soul_and_the_shabom_soul() {
        let d: &Data = data().unwrap();
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        assert_eq!(crate::difficulty::enemy_shutters::souls_of(d, &rows, OCTO_GATE), vec!["Octorok".to_string(), "Shabom".to_string()]);
    }

    #[test]
    fn feat_with_souls_by_enemy_the_note_counts_big_octos_gate_among_the_gates_that_need_two_souls() {
        let d: &Data = data().unwrap();
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let plain: Vec<Row> = rows.iter().cloned().map(|mut r| {
            if r.kind == "Enemy_MiddleBoss_BigOcto" {
                r.kind = "Enemy_Octorok".to_string();
            }
            r
        }).collect();
        assert_eq!(crate::difficulty::enemy_bound::multi(d, &rows), crate::difficulty::enemy_bound::multi(d, &plain) + 1);
    }

    #[test]
    fn feat_with_souls_by_enemy_the_note_counts_big_octo_with_the_plain_presences() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let mode: crate::enemy_souls::Mode = crate::enemy_souls::Mode::Enemies;
        let rows: Vec<Row> = crate::difficulty::enemy_bound::bound_mode(d, mode, &[], &[]);
        let rest: Vec<Row> = rows.iter().filter(|r| r.kind != "Enemy_MiddleBoss_BigOcto").cloned().collect();
        assert!(rest.len() < rows.len(), "Big Octo is bound by enemy");
        let flagged: Vec<u8> = crate::enemy_souls::flags::add_flags_mode(&rf.read_zs(LIST).unwrap(), mode, &[]).unwrap();
        let z: Vec<u8> = crate::zs::compress_raw(&flagged, None).unwrap();
        let have = |x: &str| -> Option<Vec<u8>> { (x == LIST).then(|| z.clone()) };
        let (_, with): (Vec<Ot>, Tally) = stage(&mut rf, &have, d, &rows, &[]).unwrap();
        let (_, without): (Vec<Ot>, Tally) = stage(&mut rf, &have, d, &rest, &[]).unwrap();
        println!("NOTE by enemy, Big Octo placed: {}", note(&crate::difficulty::enemy_bound::counts(&rows), &with));
        println!("NOTE by enemy, no Big Octo: {}", note(&crate::difficulty::enemy_bound::counts(&rest), &without));
        assert!(with.plain > without.plain, "Big Octo counts as its own presence");
        assert_eq!((with.exp, with.formulas), (without.exp, without.formulas), "Big Octo's joined soul is no formula that keeps an old condition");
    }

    #[test]
    fn feat_with_souls_by_region_big_octo_waits_for_its_region_soul_alone() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let region: &str = crate::enemy_souls::souls::region_for_map("InsideJabuJabuBelly").unwrap().flag;
        let (p, _): (Nd, By) = octo_presence(&mut rf, d, crate::enemy_souls::Mode::Regional);
        assert_eq!(p, presence(region));
        let s: String = region.strip_prefix(FP).unwrap().to_string();
        assert_eq!(soul_flag(d, &Row { id: "x".to_string(), kind: "Enemy_C_BigOcto".to_string(), verdict: Vd::Bound(s.clone()) }), region);
        let rows: Vec<Row> = crate::difficulty::enemy_bound::bound_mode(d, crate::enemy_souls::Mode::Regional, &[], &[]);
        assert_eq!(crate::difficulty::enemy_shutters::souls_of(d, &rows, OCTO_GATE), vec![s]);
    }

    #[test]
    fn unbound_placements_and_the_setting_off_change_nothing() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let off: Vec<Row> = bound(d, false, &[], &[]);
        assert!(off.iter().all(|r| r.verdict == Vd::Unbound(Why::SettingOff)));
        let (outs, t): (Vec<Ot>, Tally) = stage(&mut rf, &none, d, &off, &[]).unwrap();
        assert!(outs.is_empty());
        assert_eq!(t, Tally::default());
        let o: Opts = Opts::default();
        assert!(dm::stage_planned(&mut rf, &o, &none, "s", &[], &mut Vec::new(), &mut false, false).unwrap().is_empty());
        let mut notes: Vec<String> = Vec::new();
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, "s", &[], &mut notes, &mut false, true).unwrap();
        assert!(!on.is_empty() && notes.iter().any(|n| n.starts_with("Enemy souls: ")));
        let one: Vec<&Placement> = plan::present(d).map(|x| x.1).filter(|p| p.hash.is_some() && d.kind(&p.kind).and_then(|k| k.soul.as_deref()) != Some("Skulltula")).take(1).collect();
        let rows: Vec<Row> = bound(d, true, &[], &[]).into_iter().map(|mut r| {
            if r.id != one[0].id {
                r.verdict = Vd::Unbound(Why::NoSoul);
            }
            r
        }).collect();
        let (outs, _): (Vec<Ot>, Tally) = stage(&mut rf, &none, d, &rows, &[]).unwrap();
        let maps: Vec<&Ot> = outs.iter().filter(|o| o.path.ends_with(EXT)).collect();
        if matches!(bound(d, true, &[], &[]).iter().find(|r| r.id == one[0].id).unwrap().verdict, Vd::Bound(_)) {
            assert_eq!(maps.len(), 1, "one bound placement touches one map file");
        } else {
            assert!(outs.is_empty());
        }
    }

    #[test]
    fn a_built_seed_carries_the_full_souls_note_with_souls_on_and_none_with_souls_off() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let o: Opts = Opts::default();
        let mut off: Vec<String> = Vec::new();
        dm::stage_planned(&mut rf, &o, &none, "note", &[], &mut off, &mut false, false).unwrap();
        assert!(off.iter().all(|n| !n.contains("souls, enemies held back per soul") && !n.starts_with("Enemy souls: ")), "{off:?}");
        let mut on: Vec<String> = Vec::new();
        dm::stage_planned(&mut rf, &o, &none, "note", &[], &mut on, &mut false, true).unwrap();
        let hits: Vec<&String> = on.iter().filter(|n| n.contains("43 souls, enemies held back per soul: ")).collect();
        assert_eq!(hits.len(), 1, "{on:?}");
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let want: String = format!("gates that need two or more souls: {};", crate::difficulty::enemy_bound::multi(d, &rows));
        assert!(hits[0].starts_with("Enemy souls: ") && hits[0].contains(&want), "{} {want}", hits[0]);
        for b in &crate::enemy_souls::souls::SOULS {
            assert!(hits[0].contains(&b.flag.strip_prefix(FP).unwrap().replace('_', " ")), "{}", b.flag);
        }
    }

    fn same(a: &Nd, ad: &Add) -> bool {
        let at: [f32; 3] = [ad.pos[0] as f32, ad.pos[1] as f32, ad.pos[2] as f32];
        let Some(p) = crate::difficulty::extras::pos(a) else {
            return false;
        };
        let g: &str = crate::difficulty::extras::gyaml(a);
        if ad.behavior.as_deref() == Some("dead_hand_hands") || ad.kind == enc::HAND || ad.kind == crate::custom_enemies::dead_hand::MOB_CLASS {
            return (g == enc::HAND || g == enc::FINGERS || g == crate::custom_enemies::dead_hand::MOB_CLASS || g == crate::custom_enemies::dead_hand::MOB_HAND_CLASS)
                && (p[0] - at[0]).hypot(p[2] - at[2]) <= enc::RING * 1.01
                && (p[1] - at[1]).abs() < 0.01;
        }
        g == ad.kind && p == at
    }

    fn on_off(mix: Mix, extra: i64, seed: &str) {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let mut o: Opts = Opts::default();
        o.mix = mix;
        o.extra = extra;
        let mut n_off: Vec<String> = Vec::new();
        let off: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut n_off, &mut false, false).unwrap();
        let mut n_on: Vec<String> = Vec::new();
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut n_on, &mut false, true).unwrap();
        assert!(!off.iter().any(|x| x.path == LIST), "the setting off writes no formula");
        let op: BS<&str> = off.iter().map(|x| x.path.as_str()).collect();
        let np: BS<&str> = on.iter().map(|x| x.path.as_str()).filter(|p| *p != LIST).collect();
        assert!(op.is_subset(&np), "every file the setting off writes is still written");
        for x in on.iter().filter(|x| !x.path.ends_with(EXT) && x.path != LIST && x.path != crate::difficulty::enemy_seals::SOUL_CHECK_PACK && x.path != crate::difficulty::minions::DODONGO_PACK && x.path != crate::difficulty::minions::EGG_PACK && x.path != crate::difficulty::enemy_shutters::CARPENTER_FILE && crate::difficulty::gates::pack_peer(&x.path).is_none() && !x.path.starts_with("Logic/") && !x.path.starts_with("Event/EventFlow/Ootrr_SoulSeal_") && !x.path.starts_with("RSDB/") && !x.path.starts_with("Mals/")) {
            let y: &Ot = off.iter().find(|y| y.path == x.path).unwrap();
            assert!(x.z == y.z, "{}: not a map file, changed", x.path);
        }
        for x in off.iter().filter(|x| x.path.ends_with(EXT)) {
            let y: By = By::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            assert!(actors(&y).iter().all(|a| a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_none_or(|f| !f.starts_with(FP))), "{}: a soul with the setting off", x.path);
        }
        let picks: Vec<Pick> = if mix.on() { dm::picks(&o, seed, &[]).unwrap() } else { Vec::new() };
        let adds: Vec<Add> = plan::extras_with(seed, mix, extra, d, None, &picks).unwrap().adds;
        let rows: Vec<Row> = bound(d, true, &picks, &adds);
        let c: Ct = counts(&rows);
        let mut souls: Map<String, Map<u64, String>> = vanilla_souls(&rf, d, &rows);
        let mut areas: usize = 0;
        let staged = |p: &str| -> Option<Vec<u8>> { off.iter().find(|x| x.path == p).map(|x| x.z.clone()) };
        for ((k, h), fs) in crate::difficulty::spawner_presence::spots(&mut rf, &staged).unwrap() {
            for f in fs {
                let fl: String = crate::difficulty::spawner_presence::soul(crate::enemy_souls::Mode::Enemies, k, &f).unwrap();
                souls.entry(f).or_default().insert(h, fl);
                areas += 1;
            }
        }
        let by: Map<&str, &str> = rows.iter().filter_map(|r| if let Vd::Bound(s) = &r.verdict { Some((r.id.as_str(), s.as_str())) } else { None }).collect();
        let offs: Map<&str, &Ot> = off.iter().map(|x| (x.path.as_str(), x)).collect();
        let base = |rf: &mut Rf, p: &str| -> Vec<u8> { match offs.get(p) {
            Some(x) => rf.zs.decompress(&x.z).unwrap(),
            None => rf.read_zs(p).unwrap(),
        } };
        let mut extra_hashes: usize = 0;
        let mut written_ids: BS<String> = BS::new();
        for x in off.iter().filter(|x| x.path.ends_with(EXT)) {
            let was: Vec<u64> = actors(&rf.read_byml(&x.path).unwrap()).iter().filter_map(hof).collect();
            let y: By = By::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            for a in actors(&y) {
                let Some(h) = hof(&a) else {
                    continue;
                };
                if was.contains(&h) {
                    continue;
                }
                let Some(add) = adds.iter().find(|ad| same(&a, ad)) else {
                    continue;
                };
                if let Some(r) = rows.iter().find(|r| r.id == add.id && by.contains_key(r.id.as_str())) {
                    souls.entry(x.path.clone()).or_default().insert(h, soul_flag(d, r));
                    written_ids.insert(add.id.clone());
                    extra_hashes += 1;
                }
            }
        }
        let mut swapped_hands: usize = 0;
        for x in off.iter().filter(|x| x.path.ends_with(EXT)) {
            let y: By = By::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let m: &mut Map<u64, String> = souls.entry(x.path.clone()).or_default();
            let acts_y: Vec<Nd> = actors(&y);
            let fingers: BS<u64> = acts_y
                .iter()
                .filter(|a| matches!(crate::difficulty::extras::gyaml(a), FINGERS | crate::custom_enemies::dead_hand::MOB_HAND_CLASS))
                .filter_map(hof)
                .collect();
            for a in acts_y
                .iter()
                .filter(|a| matches!(crate::difficulty::extras::gyaml(a), HAND | crate::custom_enemies::dead_hand::MOB_CLASS))
            {
                let Some(f) = hof(a).and_then(|h| m.get(&h)).cloned() else {
                    continue;
                };
                for h in dead_hand_refs(a, hof(a).unwrap()) {
                    if fingers.contains(&h) && !m.contains_key(&h) {
                        m.insert(h, f.clone());
                        swapped_hands += 1;
                    }
                }
            }
        }
        println!("PRESENCE hands of swapped-in Dead Hands that take their body's soul: {swapped_hands}");
        let (_, ambush): (Vec<Ot>, Vec<Put>) = crate::difficulty::ambush::stage(&mut rf, &none).unwrap();
        let mut graphs: usize = 0;
        let ids: BS<&str> = ambush.iter().map(|x| x.id.as_str()).filter(|i| adds.iter().any(|a| a.id == *i)).collect();
        let spiders: usize = ambush.iter().filter(|x| ids.contains(x.id.as_str())).map(|x| x.hashes.len()).sum();
        for id in ids {
            let s: &str = by.get(id).copied().unwrap();
            let k: &crate::difficulty::ambush::Nook = crate::difficulty::ambush::NOOKS.iter().find(|k| id.ends_with(&format!("_{}", k.name))).unwrap();
            for sword in [false, true] {
                let g: String = k.plan(sword).graph;
                let (a_on, a_off): (&Ot, &Ot) = (on.iter().find(|o| o.path == g).unwrap(), off.iter().find(|o| o.path == g).unwrap());
                let read = |o: &Ot, f: &str| -> bool {
                    let a: crate::ainb::Ainb = crate::ainb::Ainb::parse(&o.z).unwrap();
                    (0..a.els.len()).any(|e| a.el_name(e) == crate::gerudo_card::GET_BOOL && a.in_str(e, "GameDataNameBool") == Some(f))
                };
                assert!(read(a_on, &flag(s)) && !read(a_off, &flag(s)), "{g}: the ambush graph asks for {} only with souls on", flag(s));
                graphs += 1;
            }
            written_ids.insert(id.to_string());
        }
        println!("PRESENCE ambush graphs that ask for a soul: {graphs}, ambush spiders: {spiders}");
        assert!(graphs > 0 && spiders > 0, "the extras carry the Zora ambush, so its graphs are checked");
        let list: By = rf.read_byml(LIST).unwrap();
        let mut flagged: By = if on.iter().any(|x| x.path == LIST) { list_of(&mut rf, &on) } else { list.clone() };
        crate::ap::saved::add_bools(&mut flagged, &crate::enemy_souls::souls::flags(true)).unwrap();
        let s: Seen = compare(&mut rf, &on, &base, &souls, &list, &flagged);
        let note: &String = n_on.iter().find(|n| n.starts_with("Enemy souls: ")).unwrap();
        println!("PRESENCE {mix:?} extra {extra} seed {seed}: {} picks, {} adds, {} bound, {} actors given a plain presence, {} a formula, {} maps, {} files, {} extra actors matched by kind and point, {} other actors kept", picks.len(), adds.len(), c.bound, s.plain, s.exp, s.maps.len(), s.files, extra_hashes, s.kept);
        println!("PRESENCE {note}");
        assert!(s.plain + s.exp > 0);
        let skipped: usize = rows.iter().filter(|r| matches!(r.verdict, Vd::Bound(_))).filter(|r| adds.iter().any(|a| a.id == r.id) && !written_ids.contains(&r.id)).count();
        assert!(note.contains(&format!("{skipped} extra placements not written")), "unwritten bound extras mismatch ({skipped}): {note}");
        assert!(note.contains(&format!("{} enemies wait for their soul", s.plain + s.exp - areas + spiders)), "the note counts every changed actor and every ambush spider: {note}");
        assert!(note.contains(&format!("{spiders} through the Zora's Domain ambush")), "{note}");
        assert_eq!(n_on.iter().filter(|n| !n.starts_with("Enemy souls: ") && !n.starts_with("Enemy soul seals: ") && !n.starts_with("Enemy soul shutters: ")).cloned().collect::<Vec<String>>(), n_off);
    }

    fn gate_set(mix: Mix, seed: &str) -> (usize, usize) {
        let Some(mut rf) = game() else {
            return (0, 0);
        };
        let d: &Data = data().unwrap();
        let mut o: Opts = Opts::default();
        o.gates = true;
        o.mix = mix;
        let base: Vec<Pick> = if mix.on() { dm::picks(&o, seed, &[]).unwrap() } else { Vec::new() };
        let gate: Vec<Pick> = dm::gate_picks(&o, seed, &base).unwrap();
        let want: BS<String> = crate::slice::enemy_rules::souled(d, &gate).into_keys().filter(|k| d.placement(k).is_some_and(|p| p.source != Src::Vanilla)).collect();
        assert!(!want.is_empty());
        let on: Vec<Ot> = dm::stage_planned(&mut rf, &o, &none, seed, &[], &mut Vec::new(), &mut false, true).unwrap();
        let ov: Map<String, String> = gate.iter().filter(|p| p.from != p.to).map(|p| (p.id.clone(), p.to.clone())).collect();
        let (_, puts): (Vec<Ot>, Vec<Put>) = crate::difficulty::gates::stage_with_puts(&mut rf, &none, &o.gate_list(), &ov).unwrap();
        let mut got: BS<String> = BS::new();
        for x in &puts {
            let f: &Ot = on.iter().find(|y| y.path == x.file).unwrap();
            let y: By = By::parse(&rf.zs.decompress(&f.z).unwrap()).unwrap();
            for a in actors(&y).iter().filter(|a| hof(a).is_some_and(|h| x.hashes.contains(&h))) {
                if a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_some_and(|n| n.starts_with(FP)) {
                    got.insert(x.id.clone());
                }
            }
        }
        let left: Vec<&String> = want.difference(&got).collect();
        println!("GATE SOULS {mix:?} {seed}: logic binds {}, build writes {}", want.len(), got.len());
        assert!(left.is_empty(), "the logic binds {left:?} but the build writes no soul for it");
        assert_eq!(got, want, "the guards the logic asks a soul for are the guards the build gives one");
        (want.len(), got.len())
    }

    #[test]
    fn every_enemy_gate_guard_the_logic_binds_is_written_with_its_soul() {
        let (a, _): (usize, usize) = gate_set(Mix::PureRandom, "souls-guards-1");
        let (b, _): (usize, usize) = gate_set(Opts::default().mix, "souls-guards-2");
        println!("GATE SOULS counts {a} {b}");
    }

    #[test]
    fn feat_with_enemy_souls_the_hands_of_a_swapped_in_dead_hand_wait_for_its_soul() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let p: &crate::enemy_rando::data::Placement = d.placements.iter().find(|p| p.scope == crate::enemy_rando::data::Scope::Enemy && p.source == Src::Vanilla && p.can_be_swapped && p.room.is_some() && p.kind != HAND && !p.id.contains('/')).unwrap();
        let bh: u64 = p.hash.unwrap();
        let e: crate::enemy_rando::swap_plando::Entry = crate::enemy_rando::swap_plando::parse(&format!("{}:{bh:016x}={HAND}", p.map)).unwrap();
        let soul: Nd = presence(&flag(d.kind(HAND).unwrap().soul.as_deref().unwrap()));
        for on in [false, true] {
            let outs: Vec<Ot> = dm::stage_planned(&mut rf, &Opts::default(), &none, "seed", std::slice::from_ref(&e), &mut Vec::new(), &mut false, on).unwrap();
            let mut hands: usize = 0;
            for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
                let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
                let acts: Vec<Nd> = actors(&y);
                let Some(body) = acts.iter().find(|a| hof(a) == Some(bh) && crate::difficulty::extras::gyaml(a) == HAND) else {
                    continue;
                };
                assert_eq!(body.get(KEY) == Some(&soul), on, "{}: the body", o.path);
                for h in dead_hand_refs(body, bh) {
                    let a: &Nd = acts.iter().find(|a| hof(a) == Some(h)).unwrap();
                    assert_eq!(crate::difficulty::extras::gyaml(a), FINGERS);
                    assert_eq!(a.get(KEY), body.get(KEY), "{} {h:016x}: the hand and its body differ", o.path);
                    hands += 1;
                }
            }
            println!("DEAD HAND {} souls {on}: {hands} hands", p.id);
            assert_eq!(hands, 4);
        }
    }

    #[test]
    fn swapped_and_extra_enemies_take_the_soul_of_their_final_kind_and_only_their_presence_changes() {
        on_off(Mix::PureRandom, 100, "souls-09");
    }

    const GS: &str = "Enemy_Skulltula_Gold";

    fn gold_list(rf: &mut Rf) -> Vec<u8> {
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        crate::enemy_souls::flags::add_flags_gold(&raw, crate::enemy_souls::Mode::Off, true, &[]).unwrap()
    }

    fn gold_pairs(rf: &mut Rf) -> BS<(String, u64)> {
        let mut out: BS<(String, u64)> = BS::new();
        for f in files(rf).unwrap().into_iter().filter(|f| f.ends_with(EXT)) {
            let y: By = By::parse(&rf.read_zs(&f).unwrap()).unwrap();
            for a in actors(&y).iter().filter(|a| crate::difficulty::extras::gyaml(a) == GS) {
                out.insert((f.clone(), hof(a).unwrap()));
            }
        }
        out
    }

    fn gold_free(rf: &mut Rf, outs: &[Ot]) -> usize {
        let cd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let hs: BS<u64> = crate::difficulty::gold_presence::spots(&cd).unwrap().keys().copied().collect();
        let mut seen: usize = 0;
        for o in outs.iter().filter(|o| o.path.ends_with(EXT)) {
            let was: By = By::parse(&rf.read_zs(&o.path).unwrap()).unwrap();
            let now: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let (va, na): (Vec<Nd>, Vec<Nd>) = (actors(&was), actors(&now));
            let was_h: BS<u64> = va.iter().filter_map(hof).collect();
            let added: Vec<String> = na.iter().filter(|b| hof(b).is_none_or(|h| !was_h.contains(&h))).map(|b| crate::difficulty::extras::gyaml(b).to_string()).collect();
            if !added.is_empty() {
                println!("GOLD FREE {}: the build adds {} actors ({added:?}), none a Gold Skulltula", o.path, added.len());
            }
            assert!(added.iter().all(|g| g != GS), "{}: the build adds a Gold Skulltula", o.path);
            for a in va.iter().filter(|a| hof(a).is_some_and(|h| hs.contains(&h))) {
                let b: &Nd = na.iter().find(|b| hof(b) == hof(a)).unwrap_or_else(|| panic!("{}: a Gold Skulltula is gone", o.path));
                {
                    assert_eq!(a, b, "{}: a Gold Skulltula changed", o.path);
                    assert!(b.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).is_none_or(|n| !n.starts_with(FP)), "{}: a Gold Skulltula is locked by a soul", o.path);
                    seen += 1;
                }
            }
        }
        seen
    }

    #[test]
    fn enemy_souls_in_both_groupings_lock_no_gold_skulltula_in_the_built_maps() {
        let Some(mut rf) = game() else {
            return;
        };
        let o: Opts = Opts::default();
        for mode in [crate::enemy_souls::Mode::Enemies, crate::enemy_souls::Mode::Regional] {
            let outs: Vec<Ot> = dm::stage_planned_mode(&mut rf, &o, &none, "gs-free", &[], &mut Vec::new(), &mut false, mode).unwrap();
            assert!(outs.iter().any(|x| x.path.ends_with(EXT)));
            let seen: usize = gold_free(&mut rf, &outs);
            println!("GOLD FREE {mode:?}: {seen} Gold Skulltula actors sit in the {} map files this mode writes, none changed", outs.iter().filter(|x| x.path.ends_with(EXT)).count());
            assert!(seen > 0, "{mode:?}: the comparison saw no Gold Skulltula, so it proves nothing");
        }
    }

    #[test]
    fn the_gold_lock_holds_every_gold_skulltula_actor_by_the_soul_and_changes_nothing_else() {
        let Some(mut rf) = game() else {
            return;
        };
        let cd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let flagged: Vec<u8> = crate::zs::compress_raw(&gold_list(&mut rf), None).unwrap();
        let have = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(flagged.clone()) } else { None } };
        let (outs, t): (Vec<Ot>, Tally) = crate::difficulty::gold_presence::stage(&mut rf, &have, &cd).unwrap();
        let spots: Tree<u64, Vec<String>> = crate::difficulty::gold_presence::spots(&cd).unwrap();
        let gf: String = crate::enemy_souls::souls::GOLD[0].flag.to_string();
        let mut souls: Map<String, Map<u64, String>> = Map::new();
        let mut pairs: BS<(String, u64)> = BS::new();
        for (h, fs) in &spots {
            for f in fs {
                souls.entry(f.clone()).or_default().insert(*h, gf.clone());
                pairs.insert((f.clone(), *h));
            }
        }
        let list: By = By::parse(&gold_list(&mut rf)).unwrap();
        let built: By = list_of(&mut rf, &outs);
        let base = |rf: &mut Rf, p: &str| -> Vec<u8> { rf.read_zs(p).unwrap() };
        let s: Seen = compare(&mut rf, &outs, &base, &souls, &list, &built);
        assert_eq!(spots.len(), 100);
        assert_eq!((s.plain + s.exp, t.plain + t.exp), (pairs.len(), pairs.len()));
        assert_eq!(gold_pairs(&mut rf), pairs, "the lock holds every Gold Skulltula actor of the game's maps");
        println!("GOLD LOCK: {} Gold Skulltulas = {} actors in {} map files, {} plain presence, {} under {} formulas", spots.len(), pairs.len(), t.files, t.plain, t.exp, t.formulas);
        let old: By = By::parse(&gold_list(&mut rf)).unwrap();
        let (ob, nb): (&[Nd], &[Nd]) = (table(&old, "BoolExp").unwrap(), table(&built, "BoolExp").unwrap());
        assert_eq!(&nb[..ob.len()], ob, "the game's formulas are kept");
        assert_eq!(nb.len() - ob.len(), t.formulas);
        assert_eq!(table(&old, "Bool").unwrap(), table(&built, "Bool").unwrap());
        let have2 = |p: &str| -> Option<Vec<u8>> { outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        assert!(crate::difficulty::gold_presence::stage(&mut rf, &have2, &cd).is_err(), "a second patch is refused");
    }

    #[test]
    fn the_gold_lock_and_the_enemy_lock_write_different_flags_into_one_list_and_each_actor_one_of_them() {
        let Some(mut rf) = game() else {
            return;
        };
        let d: &Data = data().unwrap();
        let cd: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let raw: Vec<u8> = rf.read_zs(LIST).unwrap();
        let both: Vec<u8> = crate::enemy_souls::flags::add_flags_gold(&raw, crate::enemy_souls::Mode::Enemies, true, &[]).unwrap();
        let flagged: Vec<u8> = crate::zs::compress_raw(&both, None).unwrap();
        let rows: Vec<Row> = bound(d, true, &[], &[]);
        let have = |p: &str| -> Option<Vec<u8>> { if p == LIST { Some(flagged.clone()) } else { None } };
        let (first, _): (Vec<Ot>, Tally) = stage(&mut rf, &have, d, &rows, &[]).unwrap();
        let have2 = |p: &str| -> Option<Vec<u8>> { first.iter().find(|o| o.path == p).map(|o| o.z.clone()).or_else(|| have(p)) };
        let (second, t): (Vec<Ot>, Tally) = crate::difficulty::gold_presence::stage(&mut rf, &have2, &cd).unwrap();
        let all: usize = gold_pairs(&mut rf).len();
        assert_eq!(t.plain + t.exp, all);
        let mut merged: Vec<Ot> = first.clone();
        crate::difficulty::merge(&mut merged, second);
        let list: By = list_of(&mut rf, &merged);
        let rows_t: &[Nd] = table(&list, "BoolExp").unwrap();
        let gold_rows: usize = rows_t.iter().filter(|r| r.get("Hash").is_some() && r.get("Values").is_some()).count();
        println!("GOLD plus ENEMY: one list with {gold_rows} formula rows");
        let hs: BS<u64> = crate::difficulty::gold_presence::spots(&cd).unwrap().keys().copied().collect();
        let mut gold: usize = 0;
        let mut enemy: usize = 0;
        for o in merged.iter().filter(|o| o.path.ends_with(EXT)) {
            let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            for a in actors(&y) {
                let n: String = a.get(KEY).and_then(|p| p.get(KEYS[0])).and_then(Nd::as_str).unwrap_or("").to_string();
                let g: bool = n.contains(&crate::enemy_souls::souls::GOLD[0].flag);
                if hof(&a).is_some_and(|h| hs.contains(&h)) && crate::difficulty::extras::gyaml(&a) == GS {
                    assert!(g && !n.contains("Ootrr_EnemySoul_Skulltula"), "{}: {n}", o.path);
                    gold += 1;
                } else if n.starts_with(FP) {
                    assert!(!g, "{}: an enemy is locked by the Gold Skulltula Soul", o.path);
                    enemy += 1;
                }
            }
        }
        assert_eq!(gold, all);
        assert!(enemy > 0);
    }

    #[test]
    fn bug_enemy_gates_more_enemies_rando_and_souls_build_without_collision() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut o: Opts = Opts::default();
        o.gates = true;
        o.extra = 900;
        o.mix = crate::enemy_rando::swap_mix::Mix::PureRandom;
        let mut notes: Vec<String> = Vec::new();
        let mut warn: bool = false;
        let outs: Vec<Ot> = dm::stage_planned_mode(&mut rf, &o, &none, "max-rando-gate-extra-souls", &[], &mut notes, &mut warn, crate::enemy_souls::Mode::Enemies).unwrap();
        assert!(outs.iter().any(|x| x.path == LIST), "expected GameDataList output");
        assert!(outs.iter().any(|x| x.path.ends_with(EXT)), "expected modified map outputs");
    }
}
