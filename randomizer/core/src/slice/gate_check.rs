use std::collections::{BTreeMap as BM, HashSet as HS};

use crate::difficulty::Regate;
use crate::enemy_rando::data::Age as Ag;
use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::search::Search;
use crate::slice::enemy_rules::Term;
use crate::world::{LocId, Placement, Spec, World};

pub(crate) const DRAWS: u32 = 20;
const PROBE: &str = "Enemy gate check ";

fn rule(t: &Term) -> String {
    match t.age {
        Ag::Child => format!("is_child and ({})", t.term),
        Ag::Adult => format!("is_adult and ({})", t.term),
        Ag::Both => t.term.clone(),
    }
}

pub(crate) fn probe(s: &mut Spec, terms: &[Term]) -> Res<()> {
    let root: String = s.root.clone();
    let rows: Vec<(String, Json)> = terms.iter().map(|t| (format!("{PROBE}{}", t.gate), Json::Str(rule(t)))).collect();
    for f in s.regions.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for r in regions.iter_mut() {
            let Json::Obj(fields) = r else {
                continue;
            };
            if !fields.iter().any(|(k, v)| k == "region_name" && v.as_str() == Some(root.as_str())) {
                continue;
            }
            match fields.iter_mut().find(|(k, _)| k == "locations") {
                Some((_, Json::Obj(o))) => o.extend(rows),
                Some(_) => return Err(E::Msg(format!("enemy gate check: the locations of {root} are not an object"))),
                None => fields.push(("locations".to_string(), Json::Obj(rows))),
            }
            return Ok(());
        }
    }
    Err(E::Msg(format!("enemy gate check: no region {root}")))
}

pub(crate) fn bad(w: &World, pw: &World, gates: &[String], vanilla: &Placement, base: &Placement, free: &[LocId]) -> Vec<String> {
    let shuffled: HS<LocId> = free.iter().copied().collect();
    let mut fixed: Placement = Placement::new(pw.locs.len());
    let mut s: Search = Search::new(pw);
    let named = |i: Option<usize>| i.and_then(|i| pw.item(&w.items.names[i]));
    for l in 0..w.locs.len() {
        if shuffled.contains(&l) {
            if let Some(i) = named(base.get(l)) {
                s.add(i, 1);
            }
        } else if let (Some(i), Some(x)) = (named(vanilla.get(l)), pw.loc(&w.locs[l].name)) {
            fixed.put(x, i);
        }
    }
    s.settle(&fixed, true);
    gates.iter().filter(|g| pw.loc(&format!("{PROBE}{g}")).is_none_or(|l| !s.loc_access(l))).cloned().collect()
}

pub(crate) fn next(old: &BM<String, Regate>, bad: &[String], can: &dyn Fn(&str) -> bool) -> BM<String, Regate> {
    let redo: Vec<(String, Regate)> = bad
        .iter()
        .filter_map(|g| match old.get(g) {
            Some(Regate::Draw(n)) => Some((g, *n)),
            Some(Regate::Out) => None,
            None => Some((g, 0)),
        })
        .filter(|(g, n)| *n < DRAWS && can(g))
        .map(|(g, n)| (g.clone(), Regate::Draw(n + 1)))
        .collect();
    let mut out: BM<String, Regate> = old.clone();
    if redo.is_empty() {
        out.extend(bad.iter().map(|g| (g.clone(), Regate::Out)));
    } else {
        out.extend(redo);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELPERS: &str = r#"{"is_child": "age == 'child'", "is_adult": "age == 'adult'"}"#;

    fn world(regions: &str, terms: &[Term]) -> World {
        let mut s: Spec = Spec::new();
        for n in ["Sword", "Bow", "Gem"] {
            s.add_item(n, true, 1);
        }
        s.settings.set_str("starting_age", "child");
        s.add_helpers(HELPERS).unwrap();
        s.add_regions(regions).unwrap();
        probe(&mut s, terms).unwrap();
        World::build(&s).unwrap()
    }

    fn term(gate: &str, rule: &str, age: Ag) -> Term {
        Term { gate: gate.to_string(), term: rule.to_string(), locations: Vec::new(), exits: Vec::new(), age }
    }

    fn put(w: &World, pairs: &[(&str, &str)]) -> Placement {
        let mut p: Placement = Placement::new(w.locs.len());
        for (l, i) in pairs {
            p.put(w.loc(l).unwrap(), w.item(i).unwrap());
        }
        p
    }

    fn locs(w: &World, names: &[&str]) -> Vec<LocId> {
        names.iter().map(|n| w.loc(n).unwrap()).collect()
    }

    const ONE: &str = r#"[
        {"region_name": "Root", "exits": {"Field": "True"}},
        {"region_name": "Field", "locations": {"Field Chest": "True"}, "exits": {"Behind": "is_child and Sword"}},
        {"region_name": "Behind", "locations": {"Sword Chest": "True"}}
    ]"#;

    const TWO: &str = r#"[
        {"region_name": "Root", "exits": {"Field": "True"}},
        {"region_name": "Field", "locations": {"Field Chest": "True"}, "exits": {"West": "is_child and Sword", "East": "is_child and Bow"}},
        {"region_name": "West", "locations": {"Bow Chest": "True"}},
        {"region_name": "East", "locations": {"Sword Chest": "True"}}
    ]"#;

    #[test]
    fn feat_a_fixed_item_behind_the_only_gate_it_opens_makes_that_gate_bad_and_a_shuffled_one_does_not() {
        let ts: Vec<Term> = vec![term("extra/gate_01", "Sword", Ag::Child)];
        let w: World = world(ONE, &ts);
        let vanilla: Placement = put(&w, &[("Sword Chest", "Sword"), ("Field Chest", "Gem")]);
        let gates: Vec<String> = vec!["extra/gate_01".to_string()];
        let fixed: Vec<String> = bad(&w, &w, &gates, &vanilla, &vanilla, &locs(&w, &["Field Chest"]));
        println!("sword fixed behind its gate: {fixed:?}");
        assert_eq!(fixed, gates);
        let base: Placement = put(&w, &[("Sword Chest", "Gem"), ("Field Chest", "Sword")]);
        let moved: Vec<String> = bad(&w, &w, &gates, &vanilla, &base, &locs(&w, &["Field Chest", "Sword Chest"]));
        println!("sword shuffled: {moved:?}");
        assert!(moved.is_empty());
    }

    #[test]
    fn feat_two_gates_that_block_each_other_are_both_bad() {
        let ts: Vec<Term> = vec![term("extra/gate_01", "Sword", Ag::Child), term("extra/gate_02", "Bow", Ag::Child)];
        let w: World = world(TWO, &ts);
        let vanilla: Placement = put(&w, &[("Sword Chest", "Sword"), ("Bow Chest", "Bow"), ("Field Chest", "Gem")]);
        let gates: Vec<String> = vec!["extra/gate_01".to_string(), "extra/gate_02".to_string()];
        let both: Vec<String> = bad(&w, &w, &gates, &vanilla, &vanilla, &locs(&w, &["Field Chest"]));
        println!("each item behind the other's gate: {both:?}");
        assert_eq!(both, gates);
        let base: Placement = put(&w, &[("Sword Chest", "Sword"), ("Bow Chest", "Bow"), ("Field Chest", "Bow")]);
        let one: Vec<String> = bad(&w, &w, &gates, &vanilla, &base, &locs(&w, &["Field Chest"]));
        println!("the bow shuffled into the field: {one:?}");
        assert!(one.is_empty());
    }

    #[test]
    fn feat_a_bad_gate_is_drawn_again_up_to_twenty_times_then_left_out() {
        let g: String = "extra/gate_01".to_string();
        let mut r: BM<String, Regate> = BM::new();
        for n in 1..=DRAWS {
            r = next(&r, std::slice::from_ref(&g), &|_| true);
            assert_eq!(r.get(&g), Some(&Regate::Draw(n)));
        }
        assert_eq!(next(&r, std::slice::from_ref(&g), &|_| true).get(&g), Some(&Regate::Out));
        assert_eq!(next(&BM::new(), std::slice::from_ref(&g), &|_| false).get(&g), Some(&Regate::Out));
        let other: BM<String, Regate> = BM::from([("extra/gate_02".to_string(), Regate::Draw(3))]);
        let kept: BM<String, Regate> = next(&other, std::slice::from_ref(&g), &|_| true);
        assert_eq!(kept.get("extra/gate_02"), Some(&Regate::Draw(3)));
        assert!(!kept.values().any(|v| *v == Regate::Draw(0)));
    }

    #[test]
    fn bug_a_gate_that_cannot_be_drawn_again_is_left_out_while_another_bad_gate_still_can() {
        let (sword, six): (String, String) = ("extra/gate_101".to_string(), "extra/gate_06".to_string());
        let bad: Vec<String> = vec![sword.clone(), six.clone()];
        let r: BM<String, Regate> = next(&BM::new(), &bad, &|g| g == sword);
        println!("gate 101 redrawable, gate 06 not: {r:?}");
        assert_eq!(r.get(&sword), Some(&Regate::Draw(1)));
        assert_eq!(r.get(&six), None);
        let done: BM<String, Regate> = BM::from([(sword.clone(), Regate::Draw(DRAWS))]);
        let last: BM<String, Regate> = next(&done, &bad, &|g| g == sword);
        assert_eq!(last.get(&sword), Some(&Regate::Out));
        assert_eq!(last.get(&six), Some(&Regate::Out));
    }

    use crate::rules::Age as RA;
    use crate::settings::seed::SeedFile;
    use crate::settings::{Settings, Value};
    use crate::slice::data::Data;
    use crate::slice::generate::{generate_data, plan_picks, GenOpts, Generated};
    use crate::slice::support::{plan, Plan};

    const AGES: [(Ag, RA); 2] = [(Ag::Child, RA::Child), (Ag::Adult, RA::Adult)];
    const SWORD: &str = "Kokiri Sword";

    struct Miss {
        gate: String,
        stood: Vec<&'static str>,
    }

    fn aged(terms: &[Term]) -> Vec<Term> {
        let mut out: Vec<Term> = Vec::new();
        for t in terms {
            for (a, r) in AGES.iter().filter(|(a, _)| t.age == Ag::Both || t.age == *a) {
                out.push(Term { gate: format!("{} {}", t.gate, r.name()), term: t.term.clone(), locations: Vec::new(), exits: Vec::new(), age: *a });
            }
        }
        out
    }

    fn spots(w: &World, t: &Term) -> Res<(Vec<LocId>, Vec<usize>)> {
        let mut ls: Vec<LocId> = Vec::new();
        for n in &t.locations {
            let ev: String = format!("{n} from ");
            let hit: Vec<LocId> = (0..w.locs.len()).filter(|l| w.locs[*l].name == *n || w.locs[*l].name.starts_with(&ev)).collect();
            if hit.is_empty() {
                return Err(E::Msg(format!("{}: no location {n}", t.gate)));
            }
            ls.extend(hit);
        }
        let mut xs: Vec<usize> = Vec::new();
        for (a, b) in &t.exits {
            let n: String = format!("{a} -> {b}");
            let hit: Vec<usize> = (0..w.exits.len()).filter(|x| w.exits[*x].name == n).collect();
            if hit.is_empty() {
                return Err(E::Msg(format!("{}: no exit {n}", t.gate)));
            }
            xs.extend(hit);
        }
        Ok((ls, xs))
    }

    fn beats(judge: &World, js: &mut Search, w: &World, cnt: &[u32], gate: &str, age: RA) -> bool {
        js.cnt = vec![0; judge.items.len()];
        for (i, n) in cnt.iter().enumerate().filter(|(_, n)| **n > 0) {
            if let Some(j) = judge.item(&w.items.names[i]) {
                js.cnt[j] = *n;
            }
        }
        judge.loc(&format!("{PROBE}{gate} {}", age.name())).is_some_and(|l| js.loc_access(l))
    }

    fn check(w: &World, place: &Placement, terms: &[Term], judge: &World) -> Res<Vec<Miss>> {
        let mut s: Search = Search::new(w);
        s.settle(place, true);
        let mut js: Search = Search::new(judge);
        let mut out: Vec<Miss> = Vec::new();
        for t in terms {
            let (ls, xs): (Vec<LocId>, Vec<usize>) = spots(w, t)?;
            let stands: Vec<usize> = ls.iter().map(|l| w.locs[*l].region).chain(xs.iter().map(|x| w.exits[*x].from)).collect();
            let stood: Vec<RA> = AGES.iter().filter(|(a, _)| t.age == Ag::Both || t.age == *a).map(|(_, r)| *r).filter(|a| stands.iter().any(|r| s.region_reached(*r, Some(*a)))).collect();
            if !stood.iter().any(|a| beats(judge, &mut js, w, &s.cnt, &t.gate, *a)) {
                out.push(Miss { gate: t.gate.clone(), stood: stood.iter().map(|a| a.name()).collect() });
            }
        }
        Ok(out)
    }

    fn judge_of(d: &Data, p: &Plan, terms: &[Term]) -> Res<World> {
        let mut over: Vec<(&str, &str)> = p.logic();
        over.push((crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON));
        let mut s: Spec = crate::slice::logic::world_spec(d, &over, None, &[])?;
        probe(&mut s, &aged(terms))?;
        crate::slice::logic::world_from(s)
    }

    struct Seed {
        w: World,
        place: Placement,
        terms: Vec<Term>,
        judge: World,
        guards: BM<String, Vec<String>>,
    }

    fn seed_of(d: &Data, f: &SeedFile) -> Res<Seed> {
        let mut p: Plan = plan(&f.settings()?.settings)?;
        p.difficulty.regates = f.regates.clone();
        let ids: Vec<String> = p.difficulty.gate_list().iter().map(|g| crate::enemy_rando::plan::gate_id(g.id)).collect();
        let active: Vec<u8> = p.difficulty.gate_list().into_iter().map(|g| g.id).collect();
        let picks: Vec<crate::enemy_rando::plan::Pick> = plan_picks(&p, &f.seed, &[])?;
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data()?;
        let terms: Vec<Term> = crate::slice::enemy_rules::terms_mode_for(&picks, Some(&active), ed, p.enemy_souls_mode)?.into_iter().filter(|t| ids.contains(&t.gate)).collect();
        let mut guards: BM<String, Vec<String>> = BM::new();
        for t in &terms {
            let g: Vec<String> = ed.gates.get(&t.gate).map(|g| crate::slice::enemy_rules::watched(ed, g)).unwrap_or_default();
            let kinds: Vec<String> = g.iter().filter_map(|id| picks.iter().find(|x| x.id == *id).map(|x| x.to.clone()).or_else(|| ed.placement(id).map(|q| q.kind.clone()))).collect();
            guards.insert(t.gate.clone(), kinds);
        }
        let judge: World = judge_of(d, &p, &terms)?;
        let (w, place): (World, Placement) = crate::slice::starts::rebuild(d, f)?;
        Ok(Seed { w, place, terms, judge, guards })
    }

    fn gate_settings(sword: bool, forest: &str, enemies: &str) -> Settings {
        let mut s: Settings = Settings::default();
        s.set(crate::difficulty::GATES, Value::Bool(true)).unwrap();
        s.set(crate::difficulty::RANDOMIZER, Value::s(enemies)).unwrap();
        s.set(crate::slice::pick::SWORD, Value::Bool(sword)).unwrap();
        s.set("open_forest", Value::s(forest)).unwrap();
        s
    }

    fn ts(gates: &[(&str, &str, &str, Ag)]) -> Vec<Term> {
        gates.iter().map(|(g, r, x, a)| Term { gate: g.to_string(), term: r.to_string(), locations: Vec::new(), exits: vec![("Field".to_string(), x.to_string())], age: *a }).collect()
    }

    fn misses(regions: &str, gates: &[Term], pairs: &[(&str, &str)]) -> Vec<String> {
        let w: World = world(regions, &[]);
        let judge: World = world(regions, &aged(gates));
        check(&w, &put(&w, pairs), gates, &judge).unwrap().into_iter().map(|m| m.gate).collect()
    }

    #[test]
    fn feat_the_seed_check_names_a_gate_whose_guard_needs_the_item_behind_it() {
        let g: Vec<Term> = ts(&[("extra/gate_01", "Sword", "Behind", Ag::Child)]);
        let behind: Vec<String> = misses(ONE, &g, &[("Sword Chest", "Sword"), ("Field Chest", "Gem")]);
        println!("sword behind its own gate: {behind:?}");
        assert_eq!(behind, vec!["extra/gate_01".to_string()]);
        let before: Vec<String> = misses(ONE, &g, &[("Sword Chest", "Gem"), ("Field Chest", "Sword")]);
        println!("sword before the gate: {before:?}");
        assert!(before.is_empty());
    }

    #[test]
    fn feat_the_seed_check_names_both_of_two_gates_that_need_each_other() {
        let g: Vec<Term> = ts(&[("extra/gate_01", "Sword", "West", Ag::Child), ("extra/gate_02", "Bow", "East", Ag::Child)]);
        let both: Vec<String> = misses(TWO, &g, &[("Sword Chest", "Sword"), ("Bow Chest", "Bow"), ("Field Chest", "Gem")]);
        println!("each item behind the other's gate: {both:?}");
        assert_eq!(both, vec!["extra/gate_01".to_string(), "extra/gate_02".to_string()]);
        let one: Vec<String> = misses(TWO, &g, &[("Sword Chest", "Sword"), ("Bow Chest", "Gem"), ("Field Chest", "Bow")]);
        println!("the bow in the field: {one:?}");
        assert!(one.is_empty());
    }

    #[test]
    fn feat_a_gate_whose_guards_no_age_reaches_is_counted_apart() {
        let g: Vec<Term> = vec![Term { gate: "extra/gate_01".to_string(), term: "True".to_string(), locations: vec!["Sword Chest".to_string()], exits: Vec::new(), age: Ag::Both }];
        let w: World = world(ONE, &[]);
        let judge: World = world(ONE, &aged(&g));
        let m: Vec<Miss> = check(&w, &put(&w, &[("Sword Chest", "Gem"), ("Field Chest", "Gem")]), &g, &judge).unwrap();
        println!("no sword anywhere: {:?}", m.iter().map(|x| (&x.gate, &x.stood)).collect::<Vec<_>>());
        assert!(m.len() == 1 && m[0].stood.is_empty());
        assert!(check(&w, &put(&w, &[("Sword Chest", "Gem"), ("Field Chest", "Sword")]), &g, &judge).unwrap().is_empty());
    }

    fn sword_only(sd: &Seed, open: &Search, t: &Term) -> bool {
        let Some(k) = sd.w.item(SWORD) else {
            return false;
        };
        let mut js: Search = Search::new(&sd.judge);
        let mut cnt: Vec<u32> = open.cnt.clone();
        cnt[k] = 0;
        let without: bool = beats(&sd.judge, &mut js, &sd.w, &cnt, &t.gate, RA::Child);
        cnt[k] = 1;
        !without && beats(&sd.judge, &mut js, &sd.w, &cnt, &t.gate, RA::Child)
    }

    fn sword_behind(d: &Data, f: &SeedFile) -> Option<(SeedFile, String)> {
        let sd: Seed = seed_of(d, f).unwrap();
        let mut open: Search = Search::new(&sd.w);
        open.settle(&sd.place, true);
        let from: String = f.placements.iter().find(|(_, i)| *i == SWORD).map(|(l, _)| l.clone())?;
        let only: Vec<&Term> = sd.terms.iter().filter(|t| t.age == Ag::Child && sword_only(&sd, &open, t)).collect();
        println!("{}: {} gates, {} for a child, {} only the sword beats", f.seed, sd.terms.len(), sd.terms.iter().filter(|t| t.age == Ag::Child).count(), only.len());
        for t in only {
            let (ls, xs): (Vec<LocId>, Vec<usize>) = spots(&sd.w, t).unwrap();
            let mut seen: Vec<bool> = vec![false; sd.w.regions.len()];
            let mut q: Vec<usize> = vec![sd.w.root];
            while let Some(r) = q.pop() {
                if std::mem::replace(&mut seen[r], true) {
                    continue;
                }
                q.extend(sd.w.regions[r].exits.iter().filter(|x| !xs.contains(x) && !sd.w.exits[**x].rule.never).map(|x| sd.w.exits[*x].to));
            }
            let to: Option<String> = sd.w.real.iter().filter(|l| ls.contains(l) || !seen[sd.w.locs[**l].region]).map(|l| sd.w.locs[*l].name.clone()).find(|n| f.placements.contains_key(n));
            if let Some(to) = to {
                let mut moved: SeedFile = f.clone();
                let there: String = moved.placements[&to].clone();
                moved.placements.insert(to.clone(), SWORD.to_string());
                moved.placements.insert(from.clone(), there);
                println!("{}: Kokiri Sword moved from {from} to {to}, behind {} ({:?}, rule {})", f.seed, t.gate, sd.guards[&t.gate], t.term);
                return Some((moved, t.gate.clone()));
            }
        }
        None
    }

    #[test]
    fn bug_the_seed_check_names_the_gate_when_the_shuffled_kokiri_sword_lies_behind_a_guard_only_the_sword_beats() {
        let d: Data = Data::load().unwrap();
        let s: Settings = gate_settings(true, "open", "random");
        let (f, moved, gate): (SeedFile, SeedFile, String) = (0..20)
            .find_map(|i| {
                let f: SeedFile = generate_data(&d, &s, &format!("g10 sword {i}"), &GenOpts::default()).map_err(|e| println!("g10 sword {i}: {e}")).ok()?.seed_file;
                sword_behind(&d, &f).map(|(m, g)| (f, m, g))
            })
            .expect("no child gate of 20 seeds has a guard only the sword beats with a location behind it");
        let sd: Seed = seed_of(&d, &f).unwrap();
        let clean: Vec<Miss> = check(&sd.w, &sd.place, &sd.terms, &sd.judge).unwrap();
        println!("as generated: {} gates, {} named", sd.terms.len(), clean.len());
        assert!(clean.is_empty(), "{:?}", clean.iter().map(|m| &m.gate).collect::<Vec<&String>>());
        let md: Seed = seed_of(&d, &moved).unwrap();
        let named: Vec<String> = check(&md.w, &md.place, &md.terms, &md.judge).unwrap().into_iter().filter(|m| !m.stood.is_empty()).map(|m| m.gate).collect();
        println!("sword moved: named {named:?}");
        assert!(named.contains(&gate), "{named:?}");
    }

    fn env(k: &str, or: &str) -> String {
        std::env::var(k).unwrap_or_else(|_| or.to_string())
    }

    #[test]
    #[ignore]
    fn feat_every_gate_of_a_seed_sweep_can_be_beaten_with_what_is_reached_before_it() {
        let d: Data = Data::load().unwrap();
        let from: u32 = env("GATE_SWEEP_FROM", "0").parse().unwrap();
        let to: u32 = env("GATE_SWEEP_TO", "5").parse().unwrap();
        let sword: bool = env("GATE_SWEEP_SWORD", "true") == "true";
        let forest: String = env("GATE_SWEEP_FOREST", "closed");
        let enemies: String = env("GATE_SWEEP_ENEMIES", "random");
        let s: Settings = gate_settings(sword, &forest, &enemies);
        let (mut bad, mut apart, mut failed, mut gates): (Vec<String>, usize, usize, usize) = (Vec::new(), 0, 0, 0);
        for i in from..to {
            let seed: String = format!("g10 {i}");
            let t: std::time::Instant = std::time::Instant::now();
            let g: Generated = match generate_data(&d, &s, &seed, &GenOpts::default()) {
                Ok(g) => g,
                Err(e) => {
                    failed += 1;
                    println!("SEED {seed}: generation failed: {e}");
                    continue;
                }
            };
            let sd: Seed = seed_of(&d, &g.seed_file).unwrap();
            let m: Vec<Miss> = check(&sd.w, &sd.place, &sd.terms, &sd.judge).unwrap();
            gates += sd.terms.len();
            apart += m.iter().filter(|x| x.stood.is_empty()).count();
            let named: Vec<String> = m.iter().map(|x| format!("{} guards {:?} age {:?}{}", x.gate, sd.guards[&x.gate], x.stood, if x.stood.is_empty() { " (apart: no age reaches its guards)" } else { "" })).collect();
            bad.extend(m.iter().filter(|x| !x.stood.is_empty()).map(|x| format!("{seed}: {} guards {:?} age {:?}", x.gate, sd.guards[&x.gate], x.stood)));
            println!("SEED {seed}: {} gates, regates {:?}, bad {named:?}, {} ms", sd.terms.len(), g.seed_file.regates, t.elapsed().as_millis());
        }
        println!("SWEEP sword {sword} forest {forest} enemies {enemies} seeds {from}..{to}: {gates} gates checked, {} bad, {apart} apart (no age reaches the guards: the fill promises a beatable seed, not every place), {failed} generations failed", bad.len());
        assert!(bad.is_empty(), "{bad:?}");
    }
}
