use super::refusal::{Kind, Refusal};
use super::{Card, Change, Graph, NodeRef, Recipe, Source, Target, FORMAT_V2};
use crate::ainb::Ainb;

pub fn check(r: &Recipe) -> Result<(), Refusal> {
    let mut seen: Vec<(&str, Option<&Graph>)> = Vec::new();
    for (i, c) in r.changes.iter().enumerate() {
        step(r, i, c, &mut seen).map_err(|e| e.at_change(i))?;
    }
    Ok(())
}

fn type_class(t: u16) -> Option<&'static str> {
    Some(match t {
        1 => "S32Selector",
        2 => "Sequential",
        3 => "Simultaneous",
        4 => "F32Selector",
        5 => "StringSelector",
        6 => "RandomSelector",
        7 => "BoolSelector",
        8 => "Fork",
        9 => "Join",
        10 => "Alert",
        20 => "Expression",
        300 => "ModuleIF_Child",
        400 => "StateEnd",
        500 => "SplitTiming",
        _ => return None,
    })
}

pub fn class_of(a: &Ainb, i: usize) -> String {
    let t: u16 = a.el_type(i);
    if t == 0 {
        return a.el_name(i).to_string();
    }
    match type_class(t) {
        Some(c) => c.to_string(),
        None => format!("Type{t}"),
    }
}

pub fn label_of(a: &Ainb, i: usize) -> String {
    format!("{}:{}", class_of(a, i), hex(&a.els[i][0x2c..0x3c]))
}

pub fn resolve(a: &Ainb, r: &NodeRef) -> Result<usize, Refusal> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&i| class_of(a, i) == r.class && hex(&a.els[i][0x2c..0x3c]) == r.guid).collect();
    if hits.len() == 1 {
        return Ok(hits[0]);
    }
    let kind: Kind = if hits.is_empty() { Kind::NoMatch } else { Kind::ManyMatch };
    Err(Refusal::new(kind, format!("{}:{} matches {} nodes in the graph, wanted exactly 1", r.class, r.guid, hits.len())).at_card(label(r)).found(hits.len()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn label(r: &NodeRef) -> String {
    format!("{}:{}", r.class, r.guid)
}

fn step<'a>(r: &'a Recipe, i: usize, c: &'a Change, seen: &mut Vec<(&'a str, Option<&'a Graph>)>) -> Result<(), Refusal> {
    match c {
        Change::Code { routine, .. } => Err(Refusal::new(Kind::NotBuilt, format!("code {routine} is not built yet"))),
        Change::Behavior { id, card, values } => {
            if r.format < FORMAT_V2 {
                return Err(Refusal::new(Kind::Format, format!("behavior {card}: requires format {FORMAT_V2}")).at_card(card.as_str()));
            }
            if seen.iter().any(|e| e.0 == id) {
                return Err(Refusal::new(Kind::IdTwice, format!("id {id} is added twice")).at_card(id.as_str()));
            }
            seen.push((id.as_str(), None));
            crate::fight::apply::behaviors::check_card(card, values)
        }
        Change::Blackboard { graph, .. } => allowed(r.format, graph),
        Change::ActionRoot { .. } => Ok(()),
        Change::Data { file, path, to, .. } => crate::fight::apply::fit(file, path, to.as_ref()),
        Change::Link { graph, from, exit, to } => {
            allowed(r.format, graph)?;
            let on_exit = |e: Refusal| -> Refusal {
                match exit {
                    Some(x) => e.at_exit(x.as_str()),
                    None => e,
                }
            };
            if let Source::Card(x) = from {
                used(r, i, x, graph, seen).map_err(on_exit)?;
            }
            if let Target::Card(x) = to {
                used(r, i, x, graph, seen).map_err(on_exit)?;
            }
            Ok(())
        }
        Change::Add { graph, id, .. } => {
            allowed(r.format, graph)?;
            if seen.iter().any(|e| e.0 == id) {
                return Err(Refusal::new(Kind::IdTwice, format!("id {id} is added twice")).at_card(id.as_str()));
            }
            seen.push((id.as_str(), Some(graph)));
            Ok(())
        }
        Change::Remove { graph, node } | Change::Set { graph, node, .. } => {
            allowed(r.format, graph)?;
            used(r, i, node, graph, seen)
        }
        Change::Feed { graph, node, source, .. } => {
            allowed(r.format, graph)?;
            used(r, i, node, graph, seen)?;
            used(r, i, source, graph, seen)
        }
    }
}

fn allowed(format: u32, g: &Graph) -> Result<(), Refusal> {
    if format >= FORMAT_V2 {
        return Ok(());
    }
    match g {
        Graph::Fight(n) if n == "LandBattle" => Ok(()),
        Graph::Action(n) if n == "BasicAttack" => Ok(()),
        _ => Err(Refusal::new(Kind::Graph, format!("in {}: format 1 accepts fight:LandBattle and action:BasicAttack", g.text()))),
    }
}

fn used(r: &Recipe, i: usize, c: &Card, g: &Graph, seen: &[(&str, Option<&Graph>)]) -> Result<(), Refusal> {
    let Card::Added(id) = c else {
        return Ok(());
    };
    if let Some(e) = seen.iter().find(|e| e.0 == id) {
        if e.1 == Some(g) {
            return Ok(());
        }
        let where_added: String = e.1.map_or_else(|| "a behavior card".to_string(), Graph::text);
        return Err(Refusal::new(Kind::IdOtherGraph, format!("id {id} was added in {where_added}, not in {}", g.text())).at_card(id.as_str()));
    }
    let later: bool = r.changes[i..].iter().any(|x| matches!(x, Change::Add { id: n, .. } if n == id));
    if later {
        return Err(Refusal::new(Kind::IdBeforeAdd, format!("id {id} is used before its add")).at_card(id.as_str()));
    }
    Err(Refusal::new(Kind::IdUnknown, format!("id {id} is never added")).at_card(id.as_str()))
}
