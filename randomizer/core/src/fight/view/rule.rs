use std::collections::{BTreeMap as Map, BTreeSet as Set};

use super::added::{self, Out};
use super::fields::{for_template, human_class};
use super::stats;
use super::model::{exit_name, feeds, no_remove, parents, plugs, unnamed_index, Cd, Edge, Ex, Fd, Level, To, END_CLASS, NO_CARD};
use crate::ainb::{root, Ainb};
use crate::fight::apply::{does_something, reached, Adds, Put, ACTION};
use crate::fight::cards::{node_class, Card as Tc, Cards, Kind, Names, Question};

pub const NOTHING_AFTER: &str = "Nothing can follow this card here. Link the card before it instead.";
pub const ROW_FOLLOWED: &str = "Another card follows this row. Link the card before it instead.";

#[derive(Clone)]
pub struct Cont {
    pub to: To,
    pub edge: Option<Edge>,
    pub locked: Option<String>,
}

pub struct Rule<'a> {
    pub a: &'a Ainb,
    pub names: &'a Names,
    pub cards: &'a Cards,
    pub enemy: &'a str,
    pub base_len: usize,
    pub cds: Vec<Cd>,
    adds: &'a Adds,
    owned: Set<usize>,
    seen: Map<usize, To>,
}

fn id_of(el: usize) -> String {
    format!("n{el}")
}

impl<'a> Rule<'a> {
    pub fn new(a: &'a Ainb, names: &'a Names, cards: &'a Cards, enemy: &'a str, base_len: usize, adds: &'a Adds) -> Rule<'a> {
        Rule { a, names, cards, enemy, base_len, cds: Vec::new(), adds, owned: added::owned(adds), seen: Map::new() }
    }

    fn class(&self, el: usize) -> String {
        node_class(self.a, el)
    }

    fn is_end(&self, el: usize) -> bool {
        el >= self.base_len && !self.owned.contains(&el) && self.a.el_type(el) == 0 && self.a.el_name(el) == END_CLASS
    }

    fn is_loop(&self, el: usize) -> bool {
        el >= self.base_len && !self.owned.contains(&el) && self.a.el_type(el) == 2 && self.a.prop_bool(el, "IsLoop") == Some(true) && plugs(self.a, el).len() == 1
    }

    fn added(&mut self, el: usize, cont: &Cont) -> Option<To> {
        let adds: &'a Adds = self.adds;
        let p: &'a Put = adds.cards.iter().find(|p| p.first == el || p.made.contains(&el))?;
        if let Some(t) = self.seen.get(&p.first) {
            return Some(t.clone());
        }
        let (mut cd, outs): (Cd, Vec<Out>) = added::card(self.a, self.names, self.cards, p)?;
        let to: To = To::Card(cd.id.clone());
        self.seen.insert(p.first, to.clone());
        let none: Cont = Cont { to: To::End, edge: None, locked: Some(NOTHING_AFTER.to_string()) };
        for o in outs {
            let t: To = match added::to_open(adds, o.child) {
                Some(t) => t,
                None => self.lower(o.child.unwrap_or(NO_CARD), &none),
            };
            cd.exits.push(Ex { name: o.name.clone(), label: o.label, to: t, edge: Some(Edge::Added(p.id.clone(), o.name)), locked: None });
        }
        if cd.exits.is_empty() {
            cd.exits.push(Self::done(cont));
        }
        self.cds.push(cd);
        Some(to)
    }

    fn is_call(&self, el: usize) -> bool {
        self.a.el_type(el) == 0 && self.names.is_action_call(&self.class(el))
    }

    fn question(&self, el: usize) -> Option<&'a Question> {
        let c: String = self.class(el);
        let qs: Vec<&Question> = self.names.questions_for(&c);
        if qs.len() <= 1 {
            return qs.first().copied();
        }
        let src: Vec<String> = feeds(self.a, &[el]).into_iter().map(|s| self.class(s)).collect();
        qs.into_iter().find(|q| q.classes.iter().any(|x| *x != c && src.contains(x)))
    }

    fn verb(&self, el: usize) -> Option<u32> {
        let v: i32 = self.a.in_s32(el, "ActionVerb").or_else(|| self.a.prop_s32(el, "ActionVerb"))?;
        u32::try_from(v).ok()
    }

    fn pack_card(&mut self, el: usize, kind: &'static str, title: String, says: String, no_name: bool, tc: Option<&'a Tc>) -> Cd {
        let mut nodes: Vec<usize> = vec![el];
        nodes.extend(feeds(self.a, &[el]));
        let fields: Vec<Fd> = tc.map(|t| for_template(self.a, self.names, t, el, &nodes)).unwrap_or_default();
        Cd {
            id: id_of(el),
            kind,
            title,
            says,
            no_name,
            game_name: self.class(el),
            entry: el,
            main: el,
            nodes,
            exits: Vec::new(),
            add_exit: None,
            fields,
            fixed: None,
            no_remove: no_remove(self.a, self.names, el),
            open: None,
            ends_with_parent: false,
            linked: true,
            card: None,
            weights: Vec::new(),
            duration: None,
        }
    }

    fn done(cont: &Cont) -> Ex {
        Ex { name: "done".to_string(), label: "done".to_string(), to: cont.to.clone(), edge: cont.edge.clone(), locked: cont.locked.clone() }
    }

    pub fn lower(&mut self, el: usize, cont: &Cont) -> To {
        if el == NO_CARD || el >= self.a.els.len() || Some(el) == self.adds.open {
            return To::Open;
        }
        if self.is_end(el) {
            return To::End;
        }
        if self.is_loop(el) {
            let kid: usize = plugs(self.a, el)[0].a as usize;
            return self.lower(kid, cont);
        }
        if let Some(t) = self.added(el, cont) {
            return t;
        }
        if let Some(t) = self.seen.get(&el) {
            return t.clone();
        }
        let ty: u16 = self.a.el_type(el);
        let kids: Vec<usize> = plugs(self.a, el).iter().map(|q| q.a as usize).collect();
        let to: To = match ty {
            2 => self.row(el, &kids, cont),
            3 => self.together(el, &kids, cont),
            _ => self.single(el, cont),
        };
        self.seen.insert(el, to.clone());
        to
    }

    fn row(&mut self, el: usize, kids: &[usize], cont: &Cont) -> To {
        let mut next: Option<(To, usize)> = None;
        let mut first: To = cont.to.clone();
        for (j, &k) in kids.iter().enumerate().rev() {
            let c: Cont = match &next {
                Some((t, _)) => Cont { to: t.clone(), edge: Some(Edge::Exit(el, format!("#{}", unnamed_index(self.a, el, j + 1)))), locked: None },
                None if cont.to == To::End && cont.edge.is_none() =>Cont { to: To::End, edge: Some(Edge::Exit(el, "+".to_string())), locked: None },
                None => Cont { to: cont.to.clone(), edge: None, locked: Some(ROW_FOLLOWED.to_string()) },
            };
            let t: To = self.lower(k, &c);
            next = Some((t.clone(), k));
            first = t;
        }
        first
    }

    fn folds_to(&self, kids: &[usize]) -> Option<usize> {
        let real: Vec<usize> = (0..kids.len()).filter(|&j| kids[j] < self.a.els.len() && (self.is_end(kids[j]) || does_something(self.a, self.names, kids[j]))).collect();
        match real.as_slice() {
            [j] if kids.len() > 1 => Some(*j),
            _ => None,
        }
    }

    fn start_edge(&self, root: Option<usize>) -> Edge {
        let mut edge: Edge = Edge::Start;
        let mut at: Option<usize> = root;
        while let Some(el) = at.filter(|&el| el < self.a.els.len() && !self.owned.contains(&el) && !self.is_loop(el)) {
            let kids: Vec<usize> = plugs(self.a, el).iter().map(|q| q.a as usize).collect();
            let j: Option<usize> = match self.a.el_type(el) {
                2 if !kids.is_empty() => Some(0),
                3 => self.folds_to(&kids),
                _ => None,
            };
            at = j.map(|j| kids[j]);
            if let Some(j) = j {
                edge = Edge::Exit(el, format!("#{}", unnamed_index(self.a, el, j)));
            }
        }
        edge
    }

    fn together(&mut self, el: usize, kids: &[usize], cont: &Cont) -> To {
        if let Some(j) = self.folds_to(kids) {
            return self.lower(kids[j], cont);
        }
        let mut cd: Cd = self.pack_card(el, "all", "At the same time".to_string(), "Ends when all its cards end".to_string(), false, None);
        if let Some(s) = self.names.step("Simultaneous") {
            cd.title = s.name.clone();
            cd.says = s.says.clone();
        }
        let none: Cont = Cont { to: To::End, edge: None, locked: Some(NOTHING_AFTER.to_string()) };
        for (j, &k) in kids.iter().enumerate() {
            let to: To = self.lower(k, &none);
            if let Some(Cd { ends_with_parent, .. }) = self.cds.iter_mut().find(|c| c.entry == k) {
                *ends_with_parent = true;
            }
            cd.exits.push(Ex { name: format!("#{j}"), label: (j + 1).to_string(), to, edge: Some(Edge::Exit(el, format!("#{}", unnamed_index(self.a, el, j)))), locked: None });
        }
        cd.add_exit = Some((el, "+".to_string()));
        cd.exits.push(Self::done(cont));
        let id: String = cd.id.clone();
        self.cds.push(cd);
        To::Card(id)
    }

    fn single(&mut self, el: usize, cont: &Cont) -> To {
        let c: String = self.class(el);
        let named: Vec<(usize, String)> = plugs(self.a, el).iter().filter(|q| !exit_name(self.a, q).is_empty()).map(|q| (q.a as usize, exit_name(self.a, q))).collect();
        let none: Cont = Cont { to: To::End, edge: None, locked: Some(NOTHING_AFTER.to_string()) };
        let mut cd: Cd;
        if self.is_call(el) {
            let v: Option<u32> = self.verb(el);
            let act: Option<&crate::fight::cards::Action> = v.and_then(|v| self.names.action_for_verb(v));
            let tc: Option<&Tc> = v.and_then(|v| self.cards.cards.iter().find(|t| t.kind == Kind::Action && t.verb == Some(v)));
            let own: Option<&(String, String, Option<String>)> = act.and_then(|x| self.names.enemies.iter().find(|e| e.key == self.enemy).and_then(|e| e.actions.iter().find(|y| y.0 == x.key)));
            let (title, says, no): (String, String, bool) = match (own, act, v) {
                (Some(o), _, _) => (o.1.clone(), o.2.clone().unwrap_or_default(), false),
                (None, Some(x), _) => (x.name.clone(), x.says.clone().unwrap_or_default(), false),
                (None, None, Some(id)) => match stats::verb_display(id) {
                    Some((t, s)) => (t.to_string(), s.to_string(), false),
                    None => (format!("Action {id}"), "no name yet".to_string(), true),
                },
                (None, None, None) => ("Action ?".to_string(), "no name yet".to_string(), true),
            };
            cd = self.pack_card(el, "action", title, says, no, tc);
            if act.is_some_and(|x| x.key == ACTION) {
                cd.open = Some("swing");
            }
            cd.exits.push(Self::done(cont));
        } else if !named.is_empty() {
            let q: Option<&Question> = self.question(el);
            let tc: Option<&Tc> = q.and_then(|q| self.cards.card(&q.key));
            let (title, says, no): (String, String, bool) = match q {
                Some(q) => (q.name.clone(), q.says.clone(), false),
                None => match self.names.step(&c) {
                    Some(s) => (s.name.clone(), s.says.clone(), false),
                    None => match stats::class_display(&c) {
                        Some((t, s)) => (t.to_string(), s.to_string(), false),
                        None => match human_class(&c) {
                            Some((t, s)) => (t, s, false),
                            None => (c.clone(), "no name yet".to_string(), true),
                        },
                    },
                },
            };
            cd = self.pack_card(el, "question", title, says, no, tc);
            super::fill_says(&mut cd);
            for (k, n) in named {
                let to: To = self.lower(k, &none);
                let label: String = q.and_then(|q| q.exits.iter().find(|e| e.0 == n)).map_or(n.clone(), |e| e.1.clone());
                cd.exits.push(Ex { name: n.clone(), label, to, edge: Some(Edge::Exit(el, n)), locked: None });
            }
        } else {
            let (title, says, no): (String, String, bool) = match self.names.step(&c) {
                Some(s) => (s.name.clone(), s.says.clone(), false),
                None => match stats::class_display(&c) {
                    Some((t, s)) => (t.to_string(), s.to_string(), false),
                    None => match human_class(&c) {
                        Some((t, s)) => (t, s, false),
                        None => (c.clone(), "no name yet".to_string(), true),
                    },
                },
            };
            cd = self.pack_card(el, "step", title, says, no, None);
            cd.exits.push(Self::done(cont));
        }
        let id: String = cd.id.clone();
        self.cds.push(cd);
        To::Card(id)
    }
}

pub fn fight(a: &Ainb, was: &Ainb, names: &Names, cards: &Cards, enemy: &str, adds: &Adds, base_len: usize, title: &str, graph: &str) -> Level {
    let mut r: Rule = Rule::new(a, names, cards, enemy, base_len, adds);
    let none: Cont = Cont { to: To::End, edge: None, locked: Some(NOTHING_AFTER.to_string()) };
    let start: To = match root(a) {
        Some(i) => r.lower(i, &none),
        None => To::End,
    };
    let (now, before): (Vec<bool>, Vec<bool>) = (reached(a), reached(was));
    let all: Vec<usize> = (0..a.els.len()).collect();
    let fed: Vec<usize> = feeds(a, &all);
    for el in 0..base_len.min(a.els.len()) {
        if before.get(el) == Some(&true) && !now[el] && parents(a, el).is_empty() && !fed.contains(&el) {
            r.lower(el, &none);
        }
    }
    for p in &adds.cards {
        r.lower(p.first, &none);
    }
    let start: Ex = Ex { name: String::new(), label: "Start".to_string(), to: start, edge: Some(r.start_edge(root(a))), locked: None };
    let cds: Vec<Cd> = r.cds;
    super::finish("fight", title, graph, a, names, start, cds, Vec::new(), base_len)
}
