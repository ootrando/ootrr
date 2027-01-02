use std::collections::BTreeSet as Set;

use crate::ainb::{Ainb, Plug};
use crate::fight::apply::{reached, runs, ALONE};
use crate::fight::cards::Names;
use crate::fight::recipe::{label_of, NodeRef};
use crate::json::Json as J;

pub const NO_CARD: usize = 0x7fff;
pub const END_CLASS: &str = "ExecuteGenericDummyAction";
pub const NO_REMOVE: &str = "He runs this card from a place that is not a row or an At the same time. Link past it instead.";

#[derive(Clone, Debug, PartialEq)]
pub enum To {
    Card(String),
    End,
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edge {
    Start,
    Exit(usize, String),
    Added(String, String),
}

#[derive(Clone, Debug)]
pub struct Ex {
    pub name: String,
    pub label: String,
    pub to: To,
    pub edge: Option<Edge>,
    pub locked: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Fd {
    pub key: String,
    pub name: String,
    pub unit: String,
    pub value: J,
    pub choices: Vec<J>,
    pub fixed: Option<String>,
    pub read_only: Option<String>,
    pub not_tried: bool,
    pub tried: String,
    pub set: Option<(usize, String)>,
    pub note: Option<String>,
    pub scale: f64,
}

#[derive(Clone, Debug)]
pub struct Cd {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub says: String,
    pub no_name: bool,
    pub game_name: String,
    pub entry: usize,
    pub main: usize,
    pub nodes: Vec<usize>,
    pub exits: Vec<Ex>,
    pub add_exit: Option<(usize, String)>,
    pub fields: Vec<Fd>,
    pub fixed: Option<String>,
    pub no_remove: Option<&'static str>,
    pub open: Option<&'static str>,
    pub ends_with_parent: bool,
    pub linked: bool,
    pub card: Option<String>,
    pub weights: Vec<i32>,
    pub duration: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Fold {
    pub name: String,
    pub says: String,
    pub class: String,
    pub no_name: bool,
    pub nodes: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Level {
    pub id: &'static str,
    pub title: String,
    pub graph: String,
    pub start: Ex,
    pub cards: Vec<Cd>,
    pub folded: Vec<Fold>,
}

pub fn node_ref(a: &Ainb, i: usize) -> NodeRef {
    let l: String = label_of(a, i);
    let (c, g): (&str, &str) = l.split_once(':').unwrap_or((l.as_str(), ""));
    NodeRef { class: c.to_string(), guid: g.to_string() }
}

pub fn ref_json(a: &Ainb, i: usize) -> J {
    let n: NodeRef = node_ref(a, i);
    J::obj().with("class", J::from(n.class)).with("guid", J::from(n.guid))
}

pub fn plugs(a: &Ainb, el: usize) -> &[Plug] {
    a.params[el].group(2)
}

pub fn exit_name(a: &Ainb, q: &Plug) -> String {
    a.pool.get(q.b).unwrap_or("").to_string()
}

pub fn child_at(a: &Ainb, el: usize, text: &str) -> Option<usize> {
    let ks: &[Plug] = plugs(a, el);
    let at: usize = if let Some(n) = text.strip_prefix('#') {
        let n: usize = n.parse().ok()?;
        (0..ks.len()).filter(|&j| a.pool.get(ks[j].b) == Some("")).nth(n)?
    } else {
        let hits: Vec<usize> = (0..ks.len()).filter(|&j| a.pool.get(ks[j].b) == Some(text)).collect();
        if hits.len() != 1 {
            return None;
        }
        hits[0]
    };
    let c: usize = ks[at].a as usize;
    (c < a.els.len()).then_some(c)
}

pub fn unnamed_index(a: &Ainb, el: usize, j: usize) -> usize {
    (0..j).filter(|&k| a.pool.get(plugs(a, el)[k].b) == Some("")).count()
}

pub fn parents(a: &Ainb, c: usize) -> Vec<(usize, usize)> {
    (0..a.els.len()).flat_map(|p| plugs(a, p).iter().enumerate().filter(move |(_, q)| q.a as usize == c).map(move |(j, _)| (p, j))).collect()
}

pub fn no_remove(a: &Ainb, names: &Names, el: usize) -> Option<&'static str> {
    match parents(a, el).as_slice() {
        &[(p, j)] if matches!(a.el_type(p), 2 | 3) => {
            let left = |n: usize| -> Vec<usize> { plugs(a, n).iter().enumerate().filter(|(i, _)| (n, *i) != (p, j)).map(|(_, q)| q.a as usize).collect() };
            let all = |n: usize| -> Vec<usize> { plugs(a, n).iter().map(|q| q.a as usize).collect() };
            (runs(a, names, &all) && !runs(a, names, &left)).then_some(ALONE)
        }
        _ => Some(NO_REMOVE),
    }
}

pub fn closure(a: &Ainb, root: usize, stops: &Set<usize>) -> Vec<usize> {
    let mut seen: Set<usize> = Set::new();
    let mut todo: Vec<usize> = vec![root];
    while let Some(n) = todo.pop() {
        if n >= a.els.len() || (n != root && stops.contains(&n)) || !seen.insert(n) {
            continue;
        }
        todo.extend(plugs(a, n).iter().map(|q| q.a as usize));
    }
    seen.into_iter().collect()
}

pub fn feeds(a: &Ainb, from: &[usize]) -> Vec<usize> {
    let mut seen: Set<usize> = Set::new();
    let mut todo: Vec<usize> = from.to_vec();
    while let Some(n) = todo.pop() {
        for k in 0..6 {
            for g in a.input_ids(n, k) {
                if let Some(x) = a.input(k, g)
                    && x.src >= 0
                    && (x.src as usize) < a.els.len()
                    && seen.insert(x.src as usize)
                {
                    todo.push(x.src as usize);
                }
            }
        }
    }
    seen.into_iter().collect()
}

pub fn all_reached(a: &Ainb) -> Vec<usize> {
    let r: Vec<bool> = reached(a);
    (0..a.els.len()).filter(|&i| r[i]).collect()
}
