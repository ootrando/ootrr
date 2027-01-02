use std::collections::BTreeSet as Set;

use super::fields::of_field;
use super::model::{child_at, no_remove, Cd, Fd, To};
use crate::ainb::Ainb;
use crate::fight::apply::{Adds, Put};
use crate::fight::cards::{node_class, Card as Tc, Cards, Kind as Ck, Names, Question};
use crate::fight::recipe::class_of;

pub struct Out {
    pub name: String,
    pub label: String,
    pub child: Option<usize>,
}

pub fn kind_name(k: Ck) -> &'static str {
    match k {
        Ck::Action => "action",
        Ck::Wait => "wait",
        Ck::Modifier => "modifier",
        Ck::Question => "question",
    }
}

pub fn fits(a: &Ainb, cards: &Cards, adds: &Adds) -> Result<(), String> {
    for p in &adds.cards {
        let t: &Tc = cards.card(&p.card).ok_or_else(|| format!("the added card {} names the unknown card {}", p.id, p.card))?;
        for n in &t.nodes {
            if let Some(&el) = p.els.get(&n.id)
                && (el >= a.els.len() || class_of(a, el) != n.class)
            {
                return Err(format!("the added card {}: node {el} is not a {}", p.id, n.class));
            }
        }
    }
    match adds.open {
        Some(o) if o >= a.els.len() || class_of(a, o) != super::model::END_CLASS => Err(format!("node {o} is not the open exits' placeholder")),
        _ => Ok(()),
    }
}

pub fn owned(adds: &Adds) -> Set<usize> {
    adds.cards.iter().flat_map(|p| p.made.iter().copied()).chain(adds.open).collect()
}

pub fn to_open(adds: &Adds, child: Option<usize>) -> Option<To> {
    match child {
        None => Some(To::Open),
        Some(c) if Some(c) == adds.open => Some(To::Open),
        _ => None,
    }
}

pub fn card(a: &Ainb, names: &Names, cards: &Cards, p: &Put) -> Option<(Cd, Vec<Out>)> {
    let t: &Tc = cards.card(&p.card)?;
    let fields: Vec<Fd> = if p.weights.len() >= 3 {
        Vec::new()
    } else {
        t.fields.iter().filter_map(|f| of_field(a, names, f, p.els.get(&f.node).copied(), t, true)).collect()
    };
    let q: Option<&Question> = names.questions.iter().find(|q| q.key == t.id);
    let outs: Vec<Out> = if !p.exits.is_empty() {
        p.exits.iter().map(|(name, el, plug, label)| Out { name: name.clone(), label: label.clone(), child: child_at(a, *el, plug) }).collect()
    } else {
        t.exits
            .iter()
            .map(|x| Out {
                name: x.name.clone(),
                label: q.and_then(|q| q.exits.iter().find(|e| e.0 == x.name)).map_or_else(|| if x.yes { "yes" } else { "no" }.to_string(), |e| e.1.clone()),
                child: p.els.get(&x.node).and_then(|&el| child_at(a, el, &x.name)),
            })
            .collect()
    };
    let mut cd: Cd = Cd {
        id: p.id.clone(),
        kind: kind_name(t.kind),
        title: t.name.clone(),
        says: super::blurb(t, names),
        no_name: false,
        game_name: node_class(a, p.first),
        entry: p.first,
        main: p.first,
        nodes: p.made.clone(),
        exits: Vec::new(),
        add_exit: None,
        fields,
        fixed: None,
        no_remove: no_remove(a, names, p.first),
        open: None,
        ends_with_parent: false,
        linked: true,
        card: Some(t.id.clone()),
        weights: p.weights.clone(),
        duration: p.duration,
    };
    super::fill_says(&mut cd);
    Some((cd, outs))
}
