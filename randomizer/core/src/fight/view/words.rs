use super::fields::any_way;
use super::overview::{told, Files, Told};
use crate::fight::cards::Cards;
use crate::fight::recipe::{Card, Change, Graph, Mode, NodeRef, Recipe, Source, Target};
use crate::json::Json as J;

pub struct Tt {
    pub level: &'static str,
    pub r: NodeRef,
    pub title: String,
    pub exits: Vec<(String, String)>,
    pub fields: Vec<(String, String, String, f64)>,
    pub led: Vec<(String, NodeRef, String)>,
}

const ANY: &str = "any direction";
pub const START: &str = "the start";

fn field<'a>(tt: &'a [Tt], l: &'static str, c: &Card, value: &str) -> Option<(String, &'a (String, String, String, f64))> {
    let Card::Node(n) = c else { return None };
    tt.iter().filter(|t| t.level == l && t.r == *n).find_map(|t| t.fields.iter().find(|z| z.0 == value).map(|z| (t.title.clone(), z)))
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}, {b}"),
    }
}

fn level(g: &Graph) -> &'static str {
    match g {
        Graph::Fight(_) => "fight",
        Graph::Action(_) => "swing",
        _ => "",
    }
}

fn where_in(g: &Graph) -> String {
    match g {
        Graph::Fight(n) if n == "LandBattle" => "In the fight".to_string(),
        Graph::Fight(n) => format!("In action sequence {n}"),
        Graph::Action(n) if n == "BasicAttack" => "In the swing".to_string(),
        Graph::Action(n) => format!("In action {n}"),
        Graph::ActionRoot => "In the action root".to_string(),
        Graph::Reaction(n) => format!("In reaction {n}"),
        Graph::Brain(None) => "In the brain".to_string(),
        Graph::Brain(Some(n)) => format!("In brain {n}"),
        Graph::Utility => "In utility".to_string(),
        Graph::Interrupt(n) => format!("In interrupt {n}"),
        Graph::Idle => "In idle".to_string(),
        Graph::Root => "In the AI root".to_string(),
        Graph::File(p) => format!("In {p}"),
    }
}

fn title(tt: &[Tt], cards: &Cards, r: &Recipe, l: &'static str, c: &Card) -> String {
    match c {
        Card::Added(id) => r
            .changes
            .iter()
            .find_map(|x| match x {
                Change::Add { id: i, card, .. } if i == id => Some(format!("the new card \u{201c}{}\u{201d}", cards.card(card).map_or(card.as_str(), |t| t.name.as_str()))),
                _ => None,
            })
            .unwrap_or_else(|| format!("the new card {id}")),
        Card::Node(n) => tt.iter().find(|t| t.level == l && t.r == *n && !t.title.is_empty()).map_or_else(|| format!("{} ({})", n.class, &n.guid[..n.guid.len().min(8)]), |t| t.title.clone()),
    }
}

fn shown(v: &J, scale: f64) -> String {
    match v {
        J::Int(i) => format!("{}", (*i as f64) / scale).trim_end_matches(".0").to_string(),
        J::Num(f) => format!("{}", ((f / scale) * 10000.0).round() / 10000.0),
        J::Bool(b) => if *b { "on" } else { "off" }.to_string(),
        J::Str(s) => s.clone(),
        _ => "?".to_string(),
    }
}

pub fn words(r: &Recipe, tt: &[Tt], cards: &Cards, fs: &Files) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in &r.changes {
        let line: String = match c {
            Change::Link { graph, from, exit, to } => {
                let l: &'static str = level(graph);
                let t: String = match to {
                    Target::End => "the end".to_string(),
                    Target::Card(x) => title(tt, cards, r,l, x),
                };
                let said: Option<&String> = match (from, exit, to) {
                    (Source::Card(Card::Node(n)), Some(e), Target::Card(Card::Node(m))) => tt.iter().filter(|y| y.level == l && y.r == *n).find_map(|y| y.led.iter().find(|z| z.0 == *e && z.1 == *m)).map(|z| &z.2),
                    _ => None,
                };
                let start: bool = match (from, exit) {
                    (Source::Start, _) => true,
                    (Source::Card(Card::Node(n)), Some(e)) => tt.iter().any(|y| y.level == l && y.r == *n && y.exits.iter().any(|z| z.0 == *e && z.1 == START)),
                    _ => false,
                };
                match (from, exit, said) {
                    (_, _, Some(s)) => format!("{}: {s}.", where_in(graph)),
                    (Source::Card(x), e, None) if !start => {
                        let at: String = e.clone().unwrap_or_default();
                        let label: String = match x {
                            Card::Node(n) => tt.iter().find(|y| y.level == l && y.r == *n).and_then(|y| y.exits.iter().find(|z| z.0 == at).map(|z| z.1.clone())).unwrap_or(at.clone()),
                            Card::Added(_) => at.clone(),
                        };
                        if at == "+" {
                            format!("{}: {} gets one more exit, to {t}.", where_in(graph), title(tt, cards, r,l, x))
                        } else {
                            format!("{}: {}, \u{201c}{label}\u{201d} now leads to {t}.", where_in(graph), title(tt, cards, r,l, x))
                        }
                    }
                    _ => format!("{}: the start now leads to {t}.", where_in(graph)),
                }
            }
            Change::Add { graph, card, .. } => {
                let n: String = cards.card(card).map_or(card.clone(), |x| x.name.clone());
                format!("{}: added the card \u{201c}{n}\u{201d}.", where_in(graph))
            }
            Change::Remove { graph, node } => format!("{}: took {} out of its row.", where_in(graph), title(tt, cards, r,level(graph), node)),
            Change::Set { graph, node, value, to } => {
                let l: &'static str = level(graph);
                let (what, unit, scale): (String, String, f64) = match field(tt, l, node, value) {
                    Some((t, f)) => (join(&t, &f.1.to_lowercase()), f.2.clone(), f.3),
                    None => (join(&title(tt, cards, r, l, node), &value.to_lowercase()), String::new(), 1.0),
                };
                let v: String = match to.as_f64() {
                    Some(x) if any_way(&unit, x / scale) => ANY.to_string(),
                    _ => format!("{}{}", shown(to, scale), unit_text(&unit)),
                };
                format!("{}: {what} set to {v}.", where_in(graph))
            }
            Change::Feed { graph, node, value, source, source_value } => {
                let l: &'static str = level(graph);
                match field(tt, l, node, value) {
                    Some((t, f)) => format!("{}: {} now comes from {}.", where_in(graph), join(&t, &f.1.to_lowercase()), title(tt, cards, r, l, source)),
                    None => format!("{}: {} reads {value} from {} ({source_value}).", where_in(graph), title(tt, cards, r, l, node), title(tt, cards, r, l, source)),
                }
            }
            Change::Data { file, path, mode, to } => {
                let t: Option<Told> = told(fs, r, file, path);
                match (t, mode, to) {
                    (Some(w), Mode::Set, Some(_)) if w.twin => continue,
                    (Some(w), Mode::Set, Some(t)) => {
                        let was: String = if w.was == J::Null { String::new() } else { format!(" (was {}{})", shown(&w.was, w.scale), unit_text(w.unit)) };
                        let name: String = w.name.chars().take(1).flat_map(char::to_lowercase).chain(w.name.chars().skip(1)).collect();
                        format!("{}: {name} set to {}{}{was}.", w.place, shown(t, w.scale), unit_text(w.unit))
                    }
                    _ => format!("File {file}: {path} {} {}.", mode_text(*mode), to.as_ref().map_or(String::new(), |t| shown(t, 1.0))),
                }
            }
            Change::Code { routine, .. } => format!("Runs the routine {routine} (not built yet)."),
            Change::Blackboard { graph, key, to } => format!("{}: blackboard {key} set to {}.", where_in(graph), shown(to, 1.0)),
            Change::ActionRoot { row, prop, to } => format!("Action root {row}: {prop} set to {}.", shown(to, 1.0)),
            Change::Behavior { card, .. } => {
                let name: &str = crate::fight::apply::behaviors::find(card).map_or(card.as_str(), |d| d.name);
                format!("Applies behavior card \u{201c}{name}\u{201d}.")
            }
        };
        out.push(line);
    }
    out
}

fn unit_text(u: &str) -> String {
    if u.is_empty() { String::new() } else if u.starts_with('\u{b0}') { u.to_string() } else { format!(" {u}") }
}

fn mode_text(m: Mode) -> &'static str {
    match m {
        Mode::Set => "set to",
        Mode::Add => "added with",
        Mode::Remove => "removed",
    }
}
