use std::collections::BTreeMap as BM;

use crate::ainb::build::QUERY;
use crate::ainb::Ainb;
use crate::fight::recipe::{class_of, label_of};

const CMD: usize = 0x18;
const ROOT_AT: usize = 0x14;

fn roots(a: &Ainb) -> Vec<usize> {
    (0..a.cmds.len() / CMD).map(|c| c * CMD + ROOT_AT).map(|o| u32::from_le_bytes([a.cmds[o], a.cmds[o + 1], a.cmds[o + 2], a.cmds[o + 3]]) as usize).collect()
}

fn value(a: &Ainb, k: usize, v: &[u8]) -> String {
    let w = |i: usize| -> [u8; 4] { [v[4 * i], v[4 * i + 1], v[4 * i + 2], v[4 * i + 3]] };
    match (k, v.len()) {
        (0, 4) => i32::from_le_bytes(w(0)).to_string(),
        (1, 4) => (u32::from_le_bytes(w(0)) != 0).to_string(),
        (2, 4) => f32::from_le_bytes(w(0)).to_string(),
        (3, 4) => format!("{:?}", a.s(u32::from_le_bytes(w(0)))),
        (4, 12) => format!("({}, {}, {})", f32::from_le_bytes(w(0)), f32::from_le_bytes(w(1)), f32::from_le_bytes(w(2))),
        _ => format!("{v:02x?}"),
    }
}

fn props(a: &Ainb, i: usize) -> Vec<String> {
    a.slots(i)[0].iter().map(|p| format!("property {} {} = {}", p.k, p.name, value(a, p.k, &p.val))).collect()
}

fn outs(a: &Ainb, i: usize) -> Vec<String> {
    a.slots(i)[2].iter().map(|o| format!("output {} {} {} read {}", o.k, o.name, o.class, o.flags != 0)).collect()
}

fn nth_query(a: &Ainb, pos: u16) -> Option<usize> {
    (0..a.els.len()).filter(|&j| a.role(j) & QUERY != 0).nth(pos as usize)
}

struct Walk<'g> {
    a: &'g Ainb,
    b: &'g Ainb,
    pairs: BM<usize, usize>,
    back: BM<usize, usize>,
    todo: Vec<(usize, usize, String)>,
    diffs: Vec<String>,
}

pub struct Found {
    pub nodes: usize,
    pub diffs: Vec<String>,
}

impl Walk<'_> {
    fn pair(&mut self, x: usize, y: usize, at: &str) {
        let (xa, yb): (bool, bool) = (x < self.a.els.len(), y < self.b.els.len());
        if !xa || !yb {
            if xa != yb {
                self.diffs.push(format!("{at}: one side leads to no card"));
            }
            return;
        }
        match (self.pairs.get(&x).copied(), self.back.get(&y).copied()) {
            (None, None) => {
                self.pairs.insert(x, y);
                self.back.insert(y, x);
                self.todo.push((x, y, at.to_string()));
            }
            (Some(z), _) if z == y => {}
            _ => self.diffs.push(format!("{at}: {} and {} are each met as another node elsewhere", label_of(self.a, x), label_of(self.b, y))),
        }
    }

    fn ins(&mut self, x: usize, y: usize, at: &str) -> (Vec<String>, Vec<String>) {
        let side = |g: &Ainb, i: usize| -> Vec<(String, Option<(usize, String)>)> {
            g.slots(i)[1]
                .iter()
                .map(|s| {
                    if s.src >= 0 {
                        let src: usize = s.src as usize;
                        let plug: Option<usize> = g.find_in(i, s.k, s.name).and_then(|n| g.input(s.k, n)).and_then(|x| usize::try_from(x.plug).ok());
                        let o: String = plug.and_then(|p| g.slots(src)[2].iter().filter(|o| o.k == s.k).nth(p).map(|o| o.name.to_string())).unwrap_or_else(|| "nothing".to_string());
                        (format!("input {} {} {} reads {o}", s.k, s.name, s.class), Some((src, s.name.to_string())))
                    } else if s.src <= -100 {
                        (format!("input {} {} reads several places {} {}", s.k, s.name, s.src, s.flags), None)
                    } else {
                        (format!("input {} {} {} flags {:#x} = {}", s.k, s.name, s.class, s.flags, value(g, s.k, &s.val)), None)
                    }
                })
                .collect()
        };
        let (l, r): (Vec<(String, Option<(usize, String)>)>, Vec<(String, Option<(usize, String)>)>) = (side(self.a, x), side(self.b, y));
        for ((dl, sl), (dr, sr)) in l.iter().zip(r.iter()) {
            if let (Some((p, n)), Some((q, _))) = (sl, sr)
                && dl == dr
            {
                self.pair(*p, *q, &format!("{at} > input {n}"));
            }
        }
        (l.into_iter().map(|x| x.0).collect(), r.into_iter().map(|x| x.0).collect())
    }

    fn node(&mut self, x: usize, y: usize, at: &str) {
        let (a, b): (&Ainb, &Ainb) = (self.a, self.b);
        let here: String = format!("{at} {}", class_of(a, x));
        if class_of(a, x) != class_of(b, y) || a.el_type(x) != b.el_type(y) {
            self.diffs.push(format!("{at}: {} against {}", label_of(a, x), label_of(b, y)));
            return;
        }
        let (il, ir): (Vec<String>, Vec<String>) = self.ins(x, y, &here);
        for (what, l, r) in [("properties", props(a, x), props(b, y)), ("inputs", il, ir), ("outputs", outs(a, x), outs(b, y))] {
            if l != r {
                let only_l: Vec<&String> = l.iter().filter(|s| !r.contains(s)).collect();
                let only_r: Vec<&String> = r.iter().filter(|s| !l.contains(s)).collect();
                self.diffs.push(format!("{here}: {what} differ: recipe has {only_l:?}, hand-written has {only_r:?}"));
            }
        }
        let reads = |g: &Ainb, i: usize| -> Vec<String> { g.params[i].group(0).iter().map(|q| format!("{} {}", if (q.a as usize) < g.els.len() { class_of(g, q.a as usize) } else { q.a.to_string() }, g.s(q.b))).collect() };
        let (pl, pr): (Vec<String>, Vec<String>) = (reads(a, x), reads(b, y));
        if pl != pr {
            self.diffs.push(format!("{}: read plugs {pl:?} from the recipe, {pr:?} by hand", label_of(a, x)));
        }
        let (kl, kr): (Vec<(String, usize)>, Vec<(String, usize)>) = (exits(a, x), exits(b, y));
        if kl.iter().map(|k| &k.0).ne(kr.iter().map(|k| &k.0)) {
            self.diffs.push(format!("{here}: exits differ: recipe {:?}, hand-written {:?}", kl.iter().map(|k| &k.0).collect::<Vec<&String>>(), kr.iter().map(|k| &k.0).collect::<Vec<&String>>()));
        }
        for (j, ((n, c), (_, d))) in kl.iter().zip(kr.iter()).enumerate() {
            self.pair(*c, *d, &format!("{here} > exit {j} {n:?}"));
        }
    }

    fn queries(&mut self) {
        let pairs: Vec<(usize, usize)> = self.pairs.iter().map(|(x, y)| (*x, *y)).collect();
        for (x, y) in pairs {
            let mut l: Vec<Option<usize>> = self.a.queries_listed(x).into_iter().map(|p| nth_query(self.a, p).and_then(|q| self.pairs.get(&q).copied())).collect();
            let mut r: Vec<Option<usize>> = self.b.queries_listed(y).into_iter().map(|p| nth_query(self.b, p)).collect();
            l.sort();
            r.sort();
            if l != r {
                self.diffs.push(format!("{}: the questions it lists differ", label_of(self.a, x)));
            }
        }
    }
}

fn exits(a: &Ainb, i: usize) -> Vec<(String, usize)> {
    a.params[i].group(2).iter().map(|q| (a.s(q.b).to_string(), q.a as usize)).collect()
}

pub fn differences(a: &Ainb, b: &Ainb) -> Found {
    let mut w: Walk = Walk { a, b, pairs: BM::new(), back: BM::new(), todo: Vec::new(), diffs: Vec::new() };
    let (ra, rb): (Vec<usize>, Vec<usize>) = (roots(a), roots(b));
    if ra.len() != rb.len() {
        w.diffs.push(format!("{} starts against {}", ra.len(), rb.len()));
    }
    for (j, (x, y)) in ra.into_iter().zip(rb).enumerate() {
        w.pair(x, y, &format!("start {j}"));
    }
    while let Some((x, y, at)) = w.todo.pop() {
        w.node(x, y, &at);
    }
    w.queries();
    Found { nodes: w.pairs.len(), diffs: w.diffs }
}

#[cfg(test)]
mod tests {
    use std::path::{Path as P, PathBuf as PB};

    use super::*;
    use crate::ainb::Input as In;
    use crate::custom_enemies::moblin_club as mc;
    use crate::custom_enemies::pack as pk;
    use crate::fight::apply::{apply, write, Applied};
    use crate::fight::recipe::{parse, Change, Recipe};
    use crate::json::Json as J;
    use crate::modpack::Pack;
    use crate::romfs::Romfs;
    use crate::rsizetable::{self, Rst};
    use crate::sarc::{self, Entry};

    const RECIPE: &str = include_str!("../../../../../data/behaviors/Enemy_C_MoblinClub.json");
    const MODULE_END: &str = ".action.basicattack.module.ainb";
    const LAND_BATTLE_NEW: &str = "AI/Enemy_C_MoblinClub_LandBattle.actionseq.root.ainb";
    const ACTION_ROOT_NEW: &str = "AI/Enemy_C_MoblinClub.action.root.ainb";

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn graph(es: &[Entry], p: &str) -> Ainb {
        Ainb::parse(&es.iter().find(|e| e.name == p).unwrap_or_else(|| panic!("no {p}")).data).unwrap()
    }

    fn against_staged(rf: &mut Romfs, r: &Recipe) -> Found {
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(mc::BASE)).unwrap()).unwrap();
        let ap: Applied = apply(&es, r, rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let rst: Rst = rsizetable::load(rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let made: pk::Made = mc::stage(rf, &none, &rst).unwrap();
        let bz: &[u8] = &made.outs.iter().find(|o| o.path == pk::pack_of(mc::CLASS)).unwrap().z;
        let staged: Vec<Entry> = sarc::parse(&rf.zs.decompress(bz).unwrap()).unwrap();
        let module: &str = ap.own.iter().find(|p| p.ends_with(MODULE_END)).unwrap();
        let mut f: Found = differences(&graph(&ap.entries, LAND_BATTLE_NEW), &graph(&staged, LAND_BATTLE_NEW));
        let s: Found = differences(&graph(&ap.entries, module), &graph(&staged, module));
        f.nodes += s.nodes;
        f.diffs.extend(s.diffs.into_iter().map(|x| format!("swing: {x}")));
        let rt: Found = differences(&graph(&ap.entries, ACTION_ROOT_NEW), &graph(&staged, ACTION_ROOT_NEW));
        f.nodes += rt.nodes;
        f.diffs.extend(rt.diffs.into_iter().map(|x| format!("action root: {x}")));
        f
    }

    fn plug_to(a: &Ainb, on: usize, to: usize, nm: &str) -> usize {
        a.params[on].group(0).iter().filter(|q| q.a as usize == to && a.pool.get(q.b) == Some(nm)).count()
    }

    fn read_of(a: &Ainb, i: usize, k: usize, name: &str) -> Option<(usize, String)> {
        let x: In = a.find_in(i, k, name).and_then(|g| a.input(k, g))?;
        let src: usize = usize::try_from(x.src).ok().filter(|&s| s < a.els.len())?;
        let o: String = usize::try_from(x.plug).ok().and_then(|p| a.slots(src)[2].iter().filter(|o| o.k == k).nth(p).map(|o| o.name.to_string()))?;
        Some((src, o))
    }

    fn plugged(a: &Ainb, i: usize, but: &str) -> Vec<String> {
        a.slots(i)[1]
            .iter()
            .filter(|s| s.name != but)
            .filter(|s| read_of(a, i, s.k, s.name).is_some_and(|(src, o)| if s.k == 1 || s.k == 2 { plug_to(a, i, src, s.name) } else { plug_to(a, src, i, &o) } > 0))
            .map(|s| s.name.to_string())
            .collect()
    }

    fn lost(a: &Ainb, b: &Ainb, i: usize, but: &str) -> Vec<String> {
        let now: Vec<String> = plugged(b, i, but);
        plugged(a, i, but).into_iter().filter(|n| !now.contains(n)).collect()
    }

    fn global() -> Option<Vec<Entry>> {
        let mut rf: Romfs = game()?;
        Some(sarc::parse(&rf.read_zs("Pack/AI.Global.Product.111.pack.zs").unwrap()).unwrap().into_iter().filter(|e| e.name.ends_with(".ainb")).collect())
    }

    fn new_source(a: &Ainb, i: usize, k: usize, name: &str, not: usize) -> Option<(usize, String)> {
        (0..a.els.len()).filter(|&t| t != not && t != i && a.role(t) & QUERY != 0).find_map(|t| a.slots(t)[2].iter().find(|o| o.k == k && o.name != name && plug_to(a, t, i, o.name) == 0 && a.slots(i)[1].iter().all(|r| read_of(a, i, r.k, r.name) != Some((t, o.name.to_string())))).map(|o| (t, o.name.to_string())))
    }

    #[test]
    fn feat_the_moblin_recipe_matches_staged_club_moblin_and_one_changed_value_shows() {
        let Some(mut rf) = game() else { return };
        let r: Recipe = parse(RECIPE).unwrap();
        let f: Found = against_staged(&mut rf, &r);
        for x in &f.diffs {
            eprintln!("DIFF {x}");
        }
        assert!(f.nodes > 50, "{}", f.nodes);
        assert!(f.diffs.is_empty(), "{} differences, first {:?}", f.diffs.len(), f.diffs.first());
        let mut bent: Recipe = r.clone();
        let Some(Change::Add { values, .. }) = bent.changes.iter_mut().find(|c| matches!(c, Change::Add { card, .. } if card == "turn_while")) else {
            panic!("the recipe adds no turn_while");
        };
        values.retain(|v| v.0 != "lerp");
        values.push(("lerp".to_string(), J::Num(0.16)));
        let d2: Vec<String> = against_staged(&mut rf, &bent).diffs;
        assert_eq!(d2.len(), 1, "{d2:?}");
        assert!(d2[0].contains("RotateBaseLerpRate"), "{d2:?}");
    }

    #[test]
    fn feat_a_feed_puts_its_read_plug_where_the_games_own_graphs_put_it_for_that_kind_of_value() {
        let Some(mut rf) = game() else { return };
        let mut packs: Vec<String> = rf.list("Pack/Actor").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs")).collect();
        packs.push("Pack/AI.Global.Product.111.pack.zs".to_string());
        let mut n: BM<(usize, &str), usize> = BM::new();
        let mut named: BM<(&str, &str), usize> = BM::new();
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut shared: BM<String, usize> = BM::new();
        for p in &packs {
            for e in sarc::parse(&rf.read_zs(p).unwrap()).unwrap().into_iter().filter(|e| e.name.ends_with(".ainb")) {
                let Ok(a) = Ainb::parse(&e.data) else { continue };
                if !seen.insert(e.name.clone()) {
                    continue;
                }
                let mut reads: BM<(usize, usize, usize, String), usize> = BM::new();
                for i in 0..a.els.len() {
                    for s in a.slots(i)[1].iter().filter(|s| s.src >= 0 && (s.src as usize) < a.els.len() && a.role(s.src as usize) & QUERY != 0) {
                        let src: usize = s.src as usize;
                        let at: &str = match (a.params[i].group(0).iter().any(|q| q.a as usize == src), a.params[src].group(0).iter().any(|q| q.a as usize == i)) {
                            (true, true) => "both",
                            (true, false) => "reader",
                            (false, true) => "source",
                            (false, false) => "neither",
                        };
                        *n.entry((s.k, at)).or_insert(0) += 1;
                        let out: Option<&str> = a.find_in(i, s.k, s.name).and_then(|g| a.input(s.k, g)).and_then(|x| usize::try_from(x.plug).ok()).and_then(|p| a.slots(src)[2].iter().filter(|o| o.k == s.k).nth(p).map(|o| o.name));
                        if let Some(o) = out.filter(|_| matches!(s.k, 0 | 3 | 4)) {
                            *reads.entry((i, src, s.k, o.to_string())).or_insert(0) += 1;
                        }
                        for (side, on, to) in [("reader", i, src), ("source", src, i)] {
                            for q in a.params[on].group(0).iter().filter(|q| q.a as usize == to) {
                                let pn: Option<&str> = a.pool.get(q.b);
                                let w: &str = match (pn == Some(s.name), pn == out) {
                                    (true, true) => "input and output",
                                    (true, false) => "input",
                                    (false, true) => "output",
                                    (false, false) => "other",
                                };
                                *named.entry((side, w)).or_insert(0) += 1;
                            }
                        }
                    }
                }
                for ((i, src, _, o), c) in reads.into_iter().filter(|r| r.1 >= 2) {
                    let plugs: usize = a.params[src].group(0).iter().filter(|q| q.a as usize == i && a.pool.get(q.b) == Some(o.as_str())).count();
                    *shared.entry(if plugs == 1 { "one plug".to_string() } else if plugs == c { "a plug per input".to_string() } else { format!("other ({plugs} plugs)") }).or_insert(0) += 1;
                }
            }
        }
        eprintln!("inputs that read a question, in {} graphs, by kind and where the read plug is: {n:?}", seen.len());
        eprintln!("read plugs by side and the name they carry: {named:?}");
        eprintln!("one output of one source read by 2 or more inputs of one reader, by plugs on the source: {} groups, {shared:?}", shared.values().sum::<usize>());
        let one: usize = shared.get("one plug").copied().unwrap_or(0);
        assert!(one > 30 && one * 4 > 3 * shared.values().sum::<usize>() && !shared.contains_key("a plug per input"), "{shared:?}");
        let m = |side: &str, w: &str| -> usize { named.get(&(side, w)).copied().unwrap_or(0) };
        assert!(m("source", "output") > 100 * m("source", "input"), "{named:?}");
        assert!(m("reader", "input") > 10 * (m("reader", "output") + m("reader", "other")), "{named:?}");
        let c = |k: usize, at: &str| -> usize { n.get(&(k, at)).copied().unwrap_or(0) };
        for k in [1, 2] {
            assert!(c(k, "reader") > 1000 && c(k, "source") + c(k, "neither") == 0, "kind {k}");
        }
        for k in [0, 3, 4] {
            assert!(c(k, "reader") * 100 < c(k, "source") + c(k, "neither"), "kind {k}");
        }
        assert!(c(4, "source") > 2 * c(4, "neither"));
    }

    #[test]
    fn bug_a_feed_where_input_and_output_names_differ_takes_off_the_old_plug_and_names_the_new_one_by_the_output() {
        let Some(es) = global() else { return };
        let mut done: Vec<String> = Vec::new();
        for e in &es {
            let Ok(a) = Ainb::parse(&e.data) else { continue };
            for i in 0..a.els.len() {
                for s in a.slots(i)[1].iter().filter(|s| matches!(s.k, 0 | 3 | 4)) {
                    let Some((src, old)) = read_of(&a, i, s.k, s.name) else { continue };
                    let alone: bool = a.slots(i)[1].iter().all(|r| r.name == s.name || r.k != s.k || read_of(&a, i, r.k, r.name) != Some((src, old.clone())));
                    if old == s.name || !alone || plug_to(&a, src, i, &old) != 1 || done.len() >= 20 {
                        continue;
                    }
                    let Some((t, out)) = new_source(&a, i, s.k, s.name, src) else { continue };
                    let mut b: Ainb = a.clone();
                    b.feed(i, s.k, s.name, t, &out).unwrap();
                    let what: String = format!("{} node {i} input {} (read {old} of node {src}), now {out} of node {t}", e.name, s.name);
                    assert_eq!(read_of(&b, i, s.k, s.name), Some((t, out.clone())), "{what}");
                    assert_eq!(plug_to(&b, src, i, &old), 0, "{what}: the old source keeps its plug");
                    assert_eq!(plug_to(&b, t, i, &out), 1, "{what}: the new source has no plug named {out}");
                    assert_eq!(plug_to(&b, t, i, s.name), 0, "{what}: the new plug carries the input's name");
                    assert_eq!(lost(&a, &b, i, s.name), Vec::<String>::new(), "{what}: these inputs lost their plug");
                    done.push(what);
                }
            }
        }
        eprintln!("{} feeds checked:\n{}", done.len(), done.join("\n"));
        assert!(done.len() >= 5, "{}", done.len());
    }

    #[test]
    fn bug_a_feed_of_one_of_two_inputs_that_read_one_output_leaves_the_plug_the_other_still_reads() {
        let Some(es) = global() else { return };
        let mut done: Vec<String> = Vec::new();
        for e in &es {
            let Ok(a) = Ainb::parse(&e.data) else { continue };
            for i in 0..a.els.len() {
                for s in a.slots(i)[1].iter().filter(|s| matches!(s.k, 0 | 3 | 4)) {
                    let Some((src, o)) = read_of(&a, i, s.k, s.name) else { continue };
                    let Some(other): Option<String> = a.slots(i)[1].iter().find(|r| r.name != s.name && r.k == s.k && read_of(&a, i, r.k, r.name) == Some((src, o.clone()))).map(|r| r.name.to_string()) else { continue };
                    if plug_to(&a, src, i, &o) != 1 || done.len() >= 20 {
                        continue;
                    }
                    let Some((t, out)) = new_source(&a, i, s.k, s.name, src) else { continue };
                    let mut b: Ainb = a.clone();
                    b.feed(i, s.k, s.name, t, &out).unwrap();
                    let what: String = format!("{} node {i}: inputs {} and {} read {o} of node {src}, {} now reads {out} of node {t}", e.name, s.name, other, s.name);
                    assert_eq!(read_of(&b, i, s.k, s.name), Some((t, out.clone())), "{what}");
                    assert_eq!(read_of(&b, i, s.k, &other), Some((src, o.clone())), "{what}");
                    assert_eq!(plug_to(&b, src, i, &o), 1, "{what}: the plug {other} still reads is gone");
                    assert_eq!(plug_to(&b, t, i, &out), 1, "{what}");
                    assert_eq!(lost(&a, &b, i, s.name), Vec::<String>::new(), "{what}: these inputs lost their plug");
                    done.push(what);
                }
            }
        }
        eprintln!("{} feeds checked:\n{}", done.len(), done.join("\n"));
        assert!(!done.is_empty());
    }

    #[test]
    fn bug_a_feed_to_an_output_another_input_already_reads_adds_no_second_plug() {
        let Some(es) = global() else { return };
        let mut done: Vec<String> = Vec::new();
        for e in &es {
            let Ok(a) = Ainb::parse(&e.data) else { continue };
            for i in 0..a.els.len() {
                for s in a.slots(i)[1].iter().filter(|s| matches!(s.k, 0 | 3 | 4) && s.src > -100) {
                    let Some((t, o, by)): Option<(usize, String, String)> = a.slots(i)[1].iter().filter(|r| r.name != s.name && r.k == s.k).find_map(|r| read_of(&a, i, r.k, r.name).filter(|(t, o)| plug_to(&a, *t, i, o) == 1 && read_of(&a, i, s.k, s.name) != Some((*t, o.clone()))).map(|(t, o)| (t, o, r.name.to_string()))) else { continue };
                    if done.len() >= 20 {
                        continue;
                    }
                    let mut b: Ainb = a.clone();
                    b.feed(i, s.k, s.name, t, &o).unwrap();
                    let what: String = format!("{} node {i}: {by} reads {o} of node {t}, {} now reads it too", e.name, s.name);
                    assert_eq!(read_of(&b, i, s.k, s.name), Some((t, o.clone())), "{what}");
                    assert_eq!(plug_to(&b, t, i, &o), 1, "{what}: a second plug");
                    assert_eq!(lost(&a, &b, i, s.name), Vec::<String>::new(), "{what}: these inputs lost their plug");
                    done.push(what);
                }
            }
        }
        eprintln!("{} feeds checked:\n{}", done.len(), done.join("\n"));
        assert!(!done.is_empty());
    }

    #[test]
    fn feat_a_test_mod_made_from_the_moblin_recipe_loads_its_flows() {
        let Some(mut rf) = game() else { return };
        let r: Recipe = parse(RECIPE).unwrap();
        let load: PB = match std::env::var_os("OOTRR_T06B_MOD") {
            Some(p) => PB::from(p),
            None => P::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fight_t06b_mod"),
        };
        let pack: Pack = Pack::create_for(&load, "0100F2C0115B6000", "ace-t06", crate::modpack::Host::Longshot).unwrap();
        let _ = std::fs::remove_dir_all(pack.root.join("romfs"));
        let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
        assert!(write(&mut rf, &pack, &mut rst, &r).unwrap() > 0);
        pack.write_romfs(rsizetable::TABLE_PATH, &rst.unwrap().to_zs().unwrap()).unwrap();
        let romfs: PB = pack.root.join("romfs");
        let out: Vec<Entry> = sarc::parse(&rf.zs.decompress(&std::fs::read(romfs.join(pk::pack_of(mc::CLASS))).unwrap()).unwrap()).unwrap();
        for e in out.iter().filter(|e| e.name.ends_with(".ainb")) {
            let g: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(crate::ainb::audit(&g).is_empty(), "{}: {:?}", e.name, crate::ainb::audit(&g));
        }
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none());
        eprintln!("test mod from the Moblin recipe written to {}", pack.root.display());
    }
}
