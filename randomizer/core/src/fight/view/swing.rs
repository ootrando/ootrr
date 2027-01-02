use std::collections::{BTreeMap as Map, BTreeSet as Set};

use super::added;
use super::fields::{for_template, plain};
use super::model::{child_at, closure, feeds, no_remove, parents, plugs, Cd, Edge, Ex, Fold, Level, To};
use crate::ainb::Ainb;
use crate::fight::apply::Adds;
use crate::fight::cards::{node_class, Cards, FieldSlot, Names, Type};

const LOOP_AGAIN: &str = "The game starts the swing again until the fight takes over.";
const LOOP_OFF: &str = "The swing is over: its repeat is off.";
const GOES_ON: &str = "The game goes on to the next part by itself.";
const NOT_RUN: &str = "Nothing runs this card now, so nothing can follow it.";
const SETUP_KEPT: &str = "The swing always begins with its own set-up, which this version keeps.";
const REPEAT: usize = 56;
const MIDDLE: (usize, &str) = (40, "type:1");
const PICK_MIDDLE: &str = "Always the middle swing";
const PICK_SAME: &str = "Always the same part of the choice";

#[derive(Clone, Debug)]
pub struct N {
    pub root: usize,
    pub class: &'static str,
    pub name: &'static str,
    pub values: &'static [(&'static str, &'static str)],
}

pub fn named() -> Vec<N> {
    vec![
        N { root: 19, class: "ExecuteBlackboardSetVec3fToBlackBoard", name: "the shockwave's direction", values: &[("Vector", ""), ("ExecuteOnce", "only once")] },
        N { root: REPEAT, class: "Sequential", name: "", values: &[("IsLoop", "the repeat of the swing")] },
    ]
}

pub fn led(a: &Ainb, t: &[K]) -> Vec<(usize, String, usize, String)> {
    let Some(x) = t.iter().find(|x| x.id == "pick") else { return Vec::new() };
    let Some((row, _)) = x.row else { return Vec::new() };
    match plugs(a, row).iter().position(|q| q.a as usize == x.main) {
        Some(j) => vec![(row, format!("#{}", super::model::unnamed_index(a, row, j)), MIDDLE.0, format!("\u{201c}{}\u{201d} is now {}", x.title, PICK_MIDDLE.to_lowercase()))],
        None => Vec::new(),
    }
}

fn row_end(a: &Ainb, t: &[K], row: usize) -> Option<Ex> {
    let l: &K = t.iter().rev().find(|k| k.row.is_some_and(|r| r.0 == row))?;
    let done = |to: To, edge: Option<Edge>, locked: Option<String>| Ex { name: "done".to_string(), label: "done".to_string(), to, edge, locked };
    Some(match (l.row.and_then(|r| r.1), l.done_locked) {
        (Some(_), None) => done(To::End, Some(Edge::Exit(row, "+".to_string())), None),
        _ => {
            let (to, lock) = then(a, t, l);
            done(to, None, Some(lock))
        }
    })
}

#[derive(Clone, Debug)]
pub struct K {
    pub id: &'static str,
    pub entry: usize,
    pub main: usize,
    pub class: &'static str,
    pub kind: &'static str,
    pub title: &'static str,
    pub says: &'static str,
    pub fixed: Option<&'static str>,
    pub kids: Vec<(&'static str, &'static str)>,
    pub row: Option<(usize, Option<&'static str>)>,
    pub done_locked: Option<&'static str>,
    pub add: bool,
    pub in_all: bool,
    pub next: &'static str,
}

#[derive(Clone, Debug)]
pub struct F {
    pub root: usize,
    pub class: &'static str,
    pub name: &'static str,
    pub says: &'static str,
}

fn then(a: &Ainb, t: &[K], x: &K) -> (To, String) {
    let mut x: &K = x;
    while let Some(y) = t.iter().find(|y| y.id == x.next) {
        if !parents(a, y.main).is_empty() {
            return (To::Card(y.id.to_string()), x.done_locked.unwrap_or(GOES_ON).to_string());
        }
        x = y;
    }
    let lock: &str = x.done_locked.unwrap_or(GOES_ON);
    (To::End, if lock == LOOP_AGAIN && !repeats(a) { LOOP_OFF } else { lock }.to_string())
}

fn repeats(a: &Ainb) -> bool {
    a.prop_bool(REPEAT, "IsLoop") != Some(false)
}

fn fill(a: &Ainb, el: usize, says: &str, names: &Names) -> String {
    let mut s: String = says.to_string();
    while let (Some(i), Some(j)) = (s.find('{'), s.find('}')) {
        if j < i {
            break;
        }
        let key: String = s[i + 1..j].to_string();
        let v: String = match (a.prop_str(el, &key), a.prop_f32(el, &key)) {
            (Some(t), _) => names.animation(t).unwrap_or(t).to_string(),
            (None, Some(n)) => format!("{n}"),
            _ => "?".to_string(),
        };
        s.replace_range(i..=j, &v);
    }
    s
}

pub fn table() -> Vec<K> {
    let k = |id, entry, main, class, kind, title, says| K { id, entry, main, class, kind, title, says, fixed: None, kids: Vec::new(), row: None, done_locked: None, add: false, in_all: false, next: "" };
    let mut v: Vec<K> = Vec::new();
    let mut pick: K = k("pick", 74, 74, "SelectorMathLessOrEqualF32", "locked", "Pick the swing", "1 of 9 by side and distance");
    pick.fixed = Some("It sets values the animation file reads.");
    pick.row = Some((4, None));
    pick.next = "all";
    v.push(pick);
    let mut all: K = k("all", 6, 6, "Simultaneous", "all", "At the same time", "Ends when all its cards end");
    all.kids = vec![("clip", "a"), ("wave", "b")];
    all.row = Some((4, None));
    all.done_locked = Some(GOES_ON);
    all.add = true;
    all.next = "after";
    v.push(all);
    let mut clip: K = k("clip", 0, 0, "Common.ExecuteStopAndPlayAS.module", "action", "Play animation", "");
    clip.in_all = true;
    v.push(clip);
    let mut wave: K = k("wave", 29, 29, "BoolSelector", "action", "Shoot projectile", "");
    wave.in_all = true;
    v.push(wave);
    let mut after: K = k("after", 26, 26, "Simultaneous", "all", "At the same time", "Ends when all its cards end");
    after.kids = vec![("past", "a"), ("still", "b")];
    after.done_locked = Some(LOOP_AGAIN);
    after.add = true;
    v.push(after);
    let mut past: K = k("past", 68, 69, "BoolSelector", "wait", "Until the shockwave ends", "");
    past.row = Some((68, Some("")));
    past.next = "wait";
    v.push(past);
    let mut wait: K = k("wait", 25, 25, "ExecuteGenericCounter", "wait", "Wait", "");
    wait.row = Some((68, Some("")));
    v.push(wait);
    let mut still: K = k("still", 24, 24, "Common.ExecuteStopAndPlayAS.module", "action", "Play animation", "");
    still.in_all = true;
    v.push(still);
    v
}

pub fn folds() -> Vec<F> {
    vec![
        F { root: 57, class: "BoolSelector", name: "Guard: Link is downed", says: "When Link is in state 37, plays AttackSuccess then waits." },
        F { root: 88, class: "BoolSelector", name: "Guard: attack forbidden", says: "Waits instead of attacking when attack permission is denied." },
        F { root: 78, class: "BoolSelector", name: "Club hitbox", says: "Toggled on and off by the animation." },
        F { root: REPEAT, class: "Sequential", name: "Repeat swing", says: "Repeats the swing until the fight graph takes over." },
        F { root: 22, class: "type:500", name: "Swing setup", says: "Initializes values read at the start and end of the swing." },
    ]
}

pub fn fit_classes(a: &Ainb, t: &[K], f: &[F]) -> Result<(), String> {
    let bad = |i: usize, c: &str| -> String { format!("node {i} is not a {c}") };
    for x in t {
        for (i, c) in [(x.entry, if x.entry == x.main { x.class } else { "Sequential" }), (x.main, x.class)] {
            if i >= a.els.len() || node_class(a, i) != c {
                return Err(format!("the card {}: {}", x.id, bad(i, c)));
            }
        }
        if let Some((r, _)) = x.row
            && (r >= a.els.len() || !matches!(a.el_type(r), 2 | 3))
        {
            return Err(format!("the card {}: node {r} is not a row", x.id));
        }
    }
    for z in f {
        if z.root >= a.els.len() || node_class(a, z.root) != z.class {
            return Err(format!("the fold {}: {}", z.name, bad(z.root, z.class)));
        }
    }
    for (i, c) in named().iter().map(|n| (n.root, n.class)).chain([MIDDLE]) {
        if i >= a.els.len() || node_class(a, i) != c {
            return Err(format!("a named node: {}", bad(i, c)));
        }
    }
    Ok(())
}

pub fn fit(a: &Ainb, t: &[K], f: &[F], names: &Names, cards: &Cards) -> Result<(), String> {
    fit_classes(a, t, f)?;
    let lv: Level = level(a, t, f, names, cards, &Adds::default(), &Set::new(), usize::MAX, "", "")?;
    for x in t {
        for (j, k) in x.kids.iter().enumerate() {
            let y: Option<&K> = t.iter().find(|y| y.id == k.0);
            if child_at(a, x.entry, &format!("#{j}")) != y.map(|y| y.entry) {
                return Err(format!("the card {}: exit #{j} is not the card {}", x.id, k.0));
            }
        }
        let c: &Cd = lv.cards.iter().find(|c| c.id == x.id).ok_or("a card is missing")?;
        for (e, want) in c.exits.iter().filter(|e| e.name != "done").zip(x.kids.iter().map(|k| k.0)) {
            if e.to != To::Card(want.to_string()) {
                return Err(format!("the card {}: exit {} leads to {:?}, the description says {want}", x.id, e.name, e.to));
            }
        }
        if !x.next.is_empty() && !c.exits.iter().any(|e| e.name == "done" && e.to == To::Card(x.next.to_string())) {
            return Err(format!("the card {} does not lead on to {}", x.id, x.next));
        }
    }
    Ok(())
}

pub fn level(a: &Ainb, t: &[K], f: &[F], names: &Names, cards: &Cards, adds: &Adds, removed: &Set<usize>, base_len: usize, title: &str, graph: &str) -> Result<Level, String> {
    let mut stops: Set<usize> = t.iter().map(|x| x.entry).collect();
    stops.extend(f.iter().map(|z| z.root));
    stops.extend(added::owned(adds));
    let mut own: Map<usize, String> = adds.cards.iter().flat_map(|p| p.made.iter().map(|&n| (n, p.id.clone()))).collect();
    let mut nodes: Map<&str, Vec<usize>> = Map::new();
    for x in t {
        let mut stop: Set<usize> = stops.clone();
        stop.remove(&x.entry);
        let root: usize = if x.entry != x.main && removed.contains(&x.main) { x.main } else { x.entry };
        let mut ns: Vec<usize> = closure(a, root, &stop);
        if x.id == "wave" {
            ns.extend(feeds(a, &ns.clone()));
        }
        for &n in &ns {
            own.entry(n).or_insert_with(|| x.id.to_string());
        }
        nodes.insert(x.id, ns);
    }
    let made: Set<usize> = added::owned(adds);
    let to_of = |c: usize| -> To {
        if c >= a.els.len() || Some(c) == adds.open {
            return To::Open;
        }
        if c >= base_len && !made.contains(&c) && node_class(a, c) == super::model::END_CLASS {
            return To::End;
        }
        own.get(&c).map_or(To::Open, |i| To::Card(i.clone()))
    };
    let mut out: Vec<Cd> = Vec::new();
    for x in t {
        let main_class: String = node_class(a, x.main);
        let via: &str = match x.id {
            "wave" => "OneShotShooterShoot",
            "past" => "QueryMoblinClubGetNearestShootablePosAndDist",
            "wait" => "ExecuteGenericCounter",
            "clip" | "still" => "Common.ExecuteStopAndPlayAS.module",
            _ => "",
        };
        let (title_t, says_t): (String, String) = match names.step(via) {
            Some(s) => (s.name.clone(), fill(a, x.main, &s.says, names)),
            None => (x.title.to_string(), x.says.to_string()),
        };
        let mut c: Cd = Cd {
            id: x.id.to_string(),
            kind: x.kind,
            title: title_t,
            says: says_t,
            no_name: false,
            game_name: main_class,
            entry: x.entry,
            main: x.main,
            nodes: nodes[x.id].clone(),
            exits: Vec::new(),
            add_exit: None,
            fields: Vec::new(),
            fixed: x.fixed.map(str::to_string),
            no_remove: no_remove(a, names, x.main),
            open: None,
            ends_with_parent: x.in_all,
            linked: true,
            card: None,
            weights: Vec::new(),
            duration: None,
        };
        if x.add {
            c.add_exit = Some((x.entry, "+".to_string()));
        }
        let ps: &[crate::ainb::Plug] = plugs(a, x.entry);
        let mut p: usize = 0;
        for (j, k) in x.kids.iter().enumerate() {
            let y: &K = t.iter().find(|y| y.id == k.0).ok_or_else(|| format!("the card {} lists the unknown card {}", x.id, k.0))?;
            let name: String = format!("#{j}");
            if removed.contains(&y.entry) || p >= ps.len() {
                c.exits.push(Ex { name, label: k.1.to_string(), to: To::Open, edge: Some(Edge::Exit(x.entry, "+".to_string())), locked: None });
                continue;
            }
            let at: usize = ps[p].a as usize;
            let to: To = if at == y.entry && y.entry != y.main && removed.contains(&y.main) { child_at(a, at, "#0").map_or(To::Open, &to_of) } else { to_of(at) };
            c.exits.push(Ex { name, label: k.1.to_string(), to, edge: Some(Edge::Exit(x.entry, format!("#{}", super::model::unnamed_index(a, x.entry, p)))), locked: None });
            p += 1;
        }
        for (m, q) in ps.iter().enumerate().skip(p).filter(|_| !x.kids.is_empty()) {
            let label: String = char::from(b'a' + (x.kids.len() + m - p).min(25) as u8).to_string();
            c.exits.push(Ex { name: format!("#{}", x.kids.len() + m - p), label, to: to_of(q.a as usize), edge: Some(Edge::Exit(x.entry, format!("#{}", super::model::unnamed_index(a, x.entry, m)))), locked: None });
        }
        if let Some((row, _)) = x.row {
            let me: Option<usize> = plugs(a, row).iter().position(|q| q.a as usize == x.main || q.a as usize == x.entry || own.get(&(q.a as usize)).is_some_and(|i| i == x.id));
            match me {
                None => c.exits.push(Ex { name: "done".to_string(), label: "done".to_string(), to: To::Open, edge: None, locked: Some(NOT_RUN.to_string()) }),
                Some(j) => {
                    let at: usize = plugs(a, row)[j].a as usize;
                    if x.id == "pick" && at != x.main {
                        c.says = if at == MIDDLE.0 { PICK_MIDDLE } else { PICK_SAME }.to_string();
                    }
                    let text: String = format!("#{}", super::model::unnamed_index(a, row, j) + 1);
                    match child_at(a, row, &text) {
                        Some(n) => c.exits.push(Ex { name: "done".to_string(), label: "done".to_string(), to: to_of(n), edge: Some(Edge::Exit(row, text)), locked: x.done_locked.map(str::to_string) }),
                        None => c.exits.extend(row_end(a, t, row)),
                    }
                }
            }
        } else if x.done_locked.is_some() {
            let (to, lock) = if parents(a, x.main).is_empty() { (To::Open, NOT_RUN.to_string()) } else { then(a, t, x) };
            c.exits.push(Ex { name: "done".to_string(), label: "done".to_string(), to, edge: None, locked: Some(lock) });
        }
        c.fields = match x.id {
            "wave" => plain(a, 27, "shake", "Camera shake strength", FieldSlot::Property, "Power", Type::F32, "").into_iter().collect(),
            "clip" | "still" => plain(a, x.entry, "clip", "Animation", FieldSlot::Property, "ASCommand", Type::Str, "").into_iter().collect(),
            "wait" => cards.card("wait_frames").map(|t| for_template(a, names, t, x.main, &c.nodes)).unwrap_or_default(),
            _ => Vec::new(),
        };
        out.push(c);
    }
    for p in &adds.cards {
        let Some((mut c, outs)) = added::card(a, names, cards, p) else {
            continue;
        };
        for o in outs {
            let to: To = added::to_open(adds, o.child).unwrap_or_else(|| to_of(o.child.unwrap_or(usize::MAX)));
            c.exits.push(Ex { name: o.name.clone(), label: o.label, to, edge: Some(Edge::Added(p.id.clone(), o.name)), locked: None });
        }
        let up: Vec<(usize, usize)> = parents(a, p.first);
        match up.as_slice() {
            [(q, _)] if a.el_type(*q) == 3 => c.ends_with_parent = true,
            _ if !c.exits.is_empty() => {}
            [(q, j)] if a.el_type(*q) == 2 => {
                let text: String = format!("#{}", super::model::unnamed_index(a, *q, *j) + 1);
                match child_at(a, *q, &text) {
                    Some(n) => c.exits.push(Ex { name: "done".to_string(), label: "done".to_string(), to: to_of(n), edge: Some(Edge::Exit(*q, text)), locked: None }),
                    None => c.exits.push(row_end(a, t, *q).unwrap_or_else(|| Ex { name: "done".to_string(), label: "done".to_string(), to: To::Open, edge: None, locked: Some(GOES_ON.to_string()) })),
                }
            }
            _ => c.exits.push(Ex { name: "done".to_string(), label: "done".to_string(), to: To::Open, edge: None, locked: Some(NOT_RUN.to_string()) }),
        }
        out.push(c);
    }
    let mut named: Vec<Fold> = Vec::new();
    for z in f {
        let mut stop: Set<usize> = stops.clone();
        stop.remove(&z.root);
        let ns: Vec<usize> = closure(a, z.root, &stop).into_iter().filter(|n| !own.contains_key(n)).collect();
        named.push(Fold { name: z.name.to_string(), says: if z.root == REPEAT && !repeats(a) { LOOP_OFF } else { z.says }.to_string(), class: z.class.to_string(), no_name: false, nodes: ns });
    }
    let start: Ex = Ex { name: String::new(), label: "The swing begins".to_string(), to: To::Card("pick".to_string()), edge: None, locked: Some(SETUP_KEPT.to_string()) };
    Ok(super::finish("swing", title, graph, a, names, start, out, named, base_len))
}
