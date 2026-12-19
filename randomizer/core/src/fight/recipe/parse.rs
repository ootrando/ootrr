use super::refusal::{Kind, Refusal};
use super::{Card, Change, Graph, Mode, NodeRef, Recipe, Source, Target, FORMAT};
use crate::json::{self as jn, Json as J};

type R<T> = Result<T, Refusal>;

const TOP: [&str; 5] = ["format", "enemy", "base", "changes", "layout"];

pub fn parse(text: &str) -> R<Recipe> {
    let v: J = jn::parse(text).map_err(|e| Refusal::new(Kind::Json, e.to_string()))?;
    if !matches!(v, J::Obj(_)) {
        return Err(Refusal::new(Kind::Shape, "a recipe is a JSON object"));
    }
    match need(&v, "format", None)? {
        J::Int(n) if *n == FORMAT as i64 => {}
        other => return Err(Refusal::new(Kind::Format, format!("format {other}: this build reads format {FORMAT} only"))),
    }
    fields(&v, &TOP, None)?;
    let enemy: String = word(need(&v, "enemy", None)?, "enemy", None)?;
    if !enemy.starts_with("Enemy_C_") {
        return Err(Refusal::new(Kind::Shape, format!("enemy {enemy}: only a custom enemy, named Enemy_C_..., can have a recipe")));
    }
    let base: String = word(need(&v, "base", None)?, "base", None)?;
    if !base.starts_with("Enemy_") || base == enemy {
        return Err(Refusal::new(Kind::Shape, format!("base {base}: must be another Enemy_... kind")));
    }
    let J::Arr(list) = need(&v, "changes", None)? else {
        return Err(Refusal::new(Kind::Shape, "changes must be a list"));
    };
    let mut changes: Vec<Change> = Vec::new();
    for (i, c) in list.iter().enumerate() {
        changes.push(change(c, i)?);
    }
    let layout: Option<J> = match v.get("layout") {
        None => None,
        Some(l @ J::Obj(_)) => Some(l.clone()),
        Some(_) => return Err(Refusal::new(Kind::Shape, "layout must be an object")),
    };
    Ok(Recipe { enemy, base, changes, layout })
}

fn tag(r: Refusal, ix: Option<usize>) -> Refusal {
    match ix {
        Some(i) => r.at_change(i),
        None => r,
    }
}

fn word_ok(s: &str, extra: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || extra.contains(c))
}

fn fields(v: &J, ok: &[&str], ix: Option<usize>) -> R<()> {
    let J::Obj(m) = v else {
        return Err(tag(Refusal::new(Kind::Shape, "expected an object"), ix));
    };
    for (k, _) in m {
        if !ok.contains(&k.as_str()) {
            return Err(tag(Refusal::new(Kind::Key, format!("unknown key {k}")), ix));
        }
    }
    Ok(())
}

fn need<'a>(v: &'a J, k: &str, ix: Option<usize>) -> R<&'a J> {
    v.get(k).ok_or_else(|| tag(Refusal::new(Kind::Missing, format!("no key {k}")), ix))
}

fn text_of(v: &J, k: &str, ix: Option<usize>) -> R<String> {
    match v.as_str() {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(tag(Refusal::new(Kind::Shape, format!("{k} must be a text that is not empty")), ix)),
    }
}

fn word(v: &J, k: &str, ix: Option<usize>) -> R<String> {
    let s: String = text_of(v, k, ix)?;
    if !word_ok(&s, "") {
        return Err(tag(Refusal::new(Kind::Shape, format!("{k} {s}: letters, digits and _ only")), ix));
    }
    Ok(s)
}

fn class_of(v: &J, ix: Option<usize>) -> R<String> {
    let s: String = text_of(v, "class", ix)?;
    if !word_ok(&s, ".") || s.starts_with('.') || s.ends_with('.') || s.contains("..") {
        return Err(tag(Refusal::new(Kind::Shape, format!("class {s}: letters, digits, _ and single dots between names only")), ix));
    }
    Ok(s)
}

fn scalar(v: &J) -> bool {
    matches!(v, J::Bool(_) | J::Int(_) | J::Num(_) | J::Str(_))
}

fn scalar_of(v: &J, k: &str, ix: Option<usize>) -> R<J> {
    if scalar(v) {
        Ok(v.clone())
    } else {
        Err(tag(Refusal::new(Kind::Shape, format!("{k} must be a number, a text or true or false")), ix))
    }
}

fn values(v: Option<&J>, ix: Option<usize>) -> R<Vec<(String, J)>> {
    let Some(v) = v else {
        return Ok(Vec::new());
    };
    let J::Obj(m) = v else {
        return Err(tag(Refusal::new(Kind::Shape, "values must be an object"), ix));
    };
    let mut out: Vec<(String, J)> = Vec::new();
    for (k, x) in m {
        if !word_ok(k, "") {
            return Err(tag(Refusal::new(Kind::Shape, format!("value name {k}: letters, digits and _ only")), ix));
        }
        out.push((k.clone(), scalar_of(x, k, ix)?));
    }
    Ok(out)
}

fn graph(v: &J, ix: Option<usize>) -> R<Graph> {
    let s: String = text_of(v, "in", ix)?;
    let bad = || tag(Refusal::new(Kind::Graph, format!("in {s}: not fight:<name>, action:<name>, reaction:<name>, brain or idle")), ix);
    match s.as_str() {
        "brain" => return Ok(Graph::Brain),
        "idle" => return Ok(Graph::Idle),
        _ => {}
    }
    let Some((head, name)) = s.split_once(':') else {
        return Err(bad());
    };
    if !word_ok(name, "") {
        return Err(bad());
    }
    match head {
        "fight" => Ok(Graph::Fight(name.to_string())),
        "action" => Ok(Graph::Action(name.to_string())),
        "reaction" => Ok(Graph::Reaction(name.to_string())),
        _ => Err(bad()),
    }
}

fn card(v: &J, k: &str, ix: Option<usize>) -> R<Card> {
    match v {
        J::Str(s) => {
            if !word_ok(s, "") || s == "start" || s == "end" {
                return Err(tag(Refusal::new(Kind::Shape, format!("{k} {s}: not a card id (letters, digits and _; start and end are taken)")), ix));
            }
            Ok(Card::Added(s.clone()))
        }
        J::Obj(_) => {
            fields(v, &["class", "guid"], ix)?;
            let class: String = class_of(need(v, "class", ix)?, ix)?;
            let guid: String = text_of(need(v, "guid", ix)?, "guid", ix)?;
            if guid.len() != 32 || !guid.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return Err(tag(Refusal::new(Kind::Shape, format!("guid {guid}: 32 lower case hex digits")).at_card(format!("{class}:{guid}")), ix));
            }
            Ok(Card::Node(NodeRef { class, guid }))
        }
        _ => Err(tag(Refusal::new(Kind::Shape, format!("{k} must be a card id or {{class, guid}}")), ix)),
    }
}

fn exit_of(v: &J, ix: Option<usize>) -> R<String> {
    let s: String = text_of(v, "exit", ix)?;
    let numbered: bool = s.strip_prefix('#').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if s != "+" && !numbered && !word_ok(&s, "") {
        return Err(tag(Refusal::new(Kind::Shape, format!("exit {s}: the exit's own name, + for a new exit, or #n for the n-th exit that has no name")).at_exit(s), ix));
    }
    Ok(s)
}

fn change(v: &J, i: usize) -> R<Change> {
    let ix: Option<usize> = Some(i);
    if !matches!(v, J::Obj(_)) {
        return Err(tag(Refusal::new(Kind::Shape, "a change is an object"), ix));
    }
    let op: String = text_of(need(v, "op", ix)?, "op", ix)?;
    match op.as_str() {
        "link" => {
            fields(v, &["op", "in", "from", "exit", "to"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            let from: Source = match need(v, "from", ix)? {
                J::Str(s) if s == "start" => Source::Start,
                other => Source::Card(card(other, "from", ix)?),
            };
            let to: Target = match need(v, "to", ix)? {
                J::Str(s) if s == "end" => Target::End,
                other => Target::Card(card(other, "to", ix)?),
            };
            let exit: Option<String> = match (&from, v.get("exit")) {
                (Source::Start, None) => None,
                (Source::Start, Some(_)) => return Err(tag(Refusal::new(Kind::Shape, "start has one exit and no exit key"), ix)),
                (_, Some(e)) => Some(exit_of(e, ix)?),
                (_, None) => return Err(tag(Refusal::new(Kind::Missing, "no key exit"), ix)),
            };
            Ok(Change::Link { graph: g, from, exit, to })
        }
        "add" => {
            fields(v, &["op", "in", "id", "card", "values"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            let id: String = word(need(v, "id", ix)?, "id", ix)?;
            if id == "start" || id == "end" {
                return Err(tag(Refusal::new(Kind::Shape, format!("id {id} is taken")).at_card(id), ix));
            }
            let c: String = word(need(v, "card", ix)?, "card", ix)?;
            Ok(Change::Add { graph: g, id, card: c, values: values(v.get("values"), ix)? })
        }
        "remove" => {
            fields(v, &["op", "in", "node"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            Ok(Change::Remove { graph: g, node: card(need(v, "node", ix)?, "node", ix)? })
        }
        "set" => {
            fields(v, &["op", "in", "node", "value", "to"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            Ok(Change::Set {
                graph: g,
                node: card(need(v, "node", ix)?, "node", ix)?,
                value: word(need(v, "value", ix)?, "value", ix)?,
                to: scalar_of(need(v, "to", ix)?, "to", ix)?,
            })
        }
        "feed" => {
            fields(v, &["op", "in", "node", "value", "source", "source_value"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            Ok(Change::Feed {
                graph: g,
                node: card(need(v, "node", ix)?, "node", ix)?,
                value: word(need(v, "value", ix)?, "value", ix)?,
                source: card(need(v, "source", ix)?, "source", ix)?,
                source_value: word(need(v, "source_value", ix)?, "source_value", ix)?,
            })
        }
        "data" => {
            fields(v, &["op", "file", "path", "mode", "to"], ix)?;
            let file: String = word(need(v, "file", ix)?, "file", ix)?;
            let path: String = text_of(need(v, "path", ix)?, "path", ix)?;
            if path.split('/').any(|s| !word_ok(s, ".-") || s == "." || s == "..") {
                return Err(tag(Refusal::new(Kind::Shape, format!("path {path}: names between single /, no . or ..")), ix));
            }
            let mode: Mode = match v.get("mode").map(|m| m.as_str()) {
                None => Mode::Set,
                Some(Some("set")) => Mode::Set,
                Some(Some("add")) => Mode::Add,
                Some(Some("remove")) => Mode::Remove,
                Some(_) => return Err(tag(Refusal::new(Kind::Shape, "mode is set, add or remove"), ix)),
            };
            let to: Option<J> = match (mode, v.get("to")) {
                (Mode::Remove, None) => None,
                (Mode::Remove, Some(_)) => return Err(tag(Refusal::new(Kind::Shape, "a remove has no to"), ix)),
                (_, Some(J::Null)) | (_, None) => return Err(tag(Refusal::new(Kind::Missing, "no key to"), ix)),
                (_, Some(x)) => Some(x.clone()),
            };
            Ok(Change::Data { file, path, mode, to })
        }
        "code" => {
            fields(v, &["op", "routine", "values"], ix)?;
            Ok(Change::Code { routine: word(need(v, "routine", ix)?, "routine", ix)?, values: values(v.get("values"), ix)? })
        }
        other => Err(tag(Refusal::new(Kind::Change, format!("unknown change {other}")), ix)),
    }
}
