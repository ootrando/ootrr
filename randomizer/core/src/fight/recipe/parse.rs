use super::refusal::{Kind, Refusal};
use super::{Card, Change, Graph, Mode, NodeRef, Recipe, Source, Target, FORMAT, FORMAT_V2};
use crate::json::{self as jn, Json as J};

type R<T> = Result<T, Refusal>;

const TOP: [&str; 8] = ["format", "enemy", "base", "changes", "layout", "enhanced", "multiplayer", "inherit_base_layers"];

pub fn parse(text: &str) -> R<Recipe> {
    let v: J = jn::parse(text).map_err(|e| Refusal::new(Kind::Json, e.to_string()))?;
    if !matches!(v, J::Obj(_)) {
        return Err(Refusal::new(Kind::Shape, "a recipe is a JSON object"));
    }
    let format: u32 = match need(&v, "format", None)? {
        J::Int(n) if *n == FORMAT as i64 => FORMAT,
        J::Int(n) if *n == FORMAT_V2 as i64 => FORMAT_V2,
        other => return Err(Refusal::new(Kind::Format, format!("format {other}: this build reads format {FORMAT} or {FORMAT_V2} only"))),
    };
    fields(&v, &TOP, None)?;
    let enemy: String = word(need(&v, "enemy", None)?, "enemy", None)?;
    let base: String = word(need(&v, "base", None)?, "base", None)?;
    let in_place: bool = format == FORMAT_V2 && enemy == base && enemy.starts_with("Enemy_") && !enemy.starts_with("Enemy_C_");
    if !in_place {
        if !enemy.starts_with("Enemy_C_") {
            return Err(Refusal::new(Kind::Shape, format!("enemy {enemy}: only a custom enemy, named Enemy_C_..., can have a recipe")));
        }
        if (!base.starts_with("Enemy_") && !base.starts_with("Obj_")) || base == enemy {
            return Err(Refusal::new(Kind::Shape, format!("base {base}: must be another Enemy_... or Obj_... kind")));
        }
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
    let enhanced: Vec<J> = match v.get("enhanced") {
        None => Vec::new(),
        Some(J::Arr(a)) if format == FORMAT_V2 => a.clone(),
        Some(_) => return Err(Refusal::new(Kind::Shape, format!("{enemy}: enhanced must be a list in format 2"))),
    };
    let multiplayer: Vec<J> = match v.get("multiplayer") {
        None => Vec::new(),
        Some(J::Arr(a)) if format == FORMAT_V2 => a.clone(),
        Some(_) => return Err(Refusal::new(Kind::Shape, format!("{enemy}: multiplayer must be a list in format 2"))),
    };
    let inherit_base_layers: bool = match v.get("inherit_base_layers") {
        None => true,
        Some(J::Bool(b)) if format == FORMAT_V2 => *b,
        Some(_) => return Err(Refusal::new(Kind::Shape, format!("{enemy}: inherit_base_layers must be true or false in format 2"))),
    };
    let r: Recipe = Recipe { format, enemy, base, changes, enhanced, multiplayer, inherit_base_layers, layout };
    let can_inherit: bool = r.inherit_base_layers && r.enemy != r.base;
    if !r.enhanced.is_empty() {
        validate_layer(&r.enemy, "enhanced", &r.enhanced, &r.changes, can_inherit)?;
    }
    if !r.multiplayer.is_empty() {
        validate_layer(&r.enemy, "multiplayer", &r.multiplayer, &r.changes, can_inherit || !r.enhanced.is_empty())?;
    }
    if !can_inherit && (!r.enhanced.is_empty() || !r.multiplayer.is_empty()) {
        r.resolve_layers(None, !r.enhanced.is_empty(), !r.multiplayer.is_empty(), &[])?;
    }
    Ok(r)
}

fn is_low_level_op(op: &str) -> bool {
    matches!(op, "add" | "link" | "set" | "feed" | "remove" | "data" | "blackboard" | "action_root")
}

fn validate_layer(enemy: &str, layer: &str, list: &[J], changes: &[Change], allow_external: bool) -> R<()> {
    let mut ids: Vec<&str> = Vec::new();
    for (i, edit) in list.iter().enumerate() {
        let op: &str = edit.get("op").and_then(J::as_str).unwrap_or("");
        if is_low_level_op(op) {
            let _: Change = change(edit, i)?;
            continue;
        }
        let id: &str = edit.get("id").and_then(J::as_str).unwrap_or("");
        let fail = |reason: &str| Refusal::new(Kind::BadTarget, format!("{enemy}: {layer} {id}: {reason}")).at_card(id);
        if ids.contains(&id) {
            return Err(fail("more than one edit targets this card"));
        }
        ids.push(id);
        let existing: Option<&str> = changes.iter().find_map(|c| match c {
            Change::Behavior { id: k, card, .. } if k == id => Some(card.as_str()),
            _ => None,
        });
        match op {
            "behavior" => {
                if existing.is_some() {
                    return Err(fail("already in Normal, use an override"));
                }
                let _: Change = change(edit, i)?;
            }
            "disable" => {
                fields(edit, &["op", "id", "card"], Some(i))?;
                let want: Option<&str> = edit.get("card").and_then(J::as_str);
                match existing {
                    Some(card) if want != Some(card) => return Err(fail("the card type has changed")),
                    None if !allow_external => return Err(fail("no matching card in Normal")),
                    _ => {}
                }
            }
            "override" => {
                fields(edit, &["op", "id", "card", "values"], Some(i))?;
                let overrides: Vec<(String, J)> = values(edit.get("values"), Some(i))?;
                if overrides.is_empty() {
                    return Err(fail("an override needs at least one value"));
                }
                let want: Option<&str> = edit.get("card").and_then(J::as_str);
                match existing {
                    Some(card) if want != Some(card) => return Err(fail("the card type has changed")),
                    None if !allow_external => return Err(fail("no matching card in Normal")),
                    _ => {}
                }
            }
            _ => return Err(fail("unknown edit")),
        }
    }
    Ok(())
}

fn not_already_in(list: &[J], own: &[Change]) -> Vec<J> {
    let repeats = |i: usize, edit: &J| -> bool {
        let op: &str = edit.get("op").and_then(J::as_str).unwrap_or("");
        is_low_level_op(op) && change(edit, i).is_ok_and(|c| own.contains(&c))
    };
    list.iter().enumerate().filter(|(i, edit)| !repeats(*i, edit)).map(|(_, edit)| edit.clone()).collect()
}

fn apply_layer(enemy: &str, layer: &str, list: &[J], out: &mut Vec<Change>, paused: &[&str]) -> R<()> {
    let mut ids: Vec<&str> = Vec::new();
    for (i, edit) in list.iter().enumerate() {
        let op: &str = edit.get("op").and_then(J::as_str).unwrap_or("");
        if is_low_level_op(op) {
            let c: Change = change(edit, i)?;
            out.push(c);
            continue;
        }
        let id: &str = edit.get("id").and_then(J::as_str).unwrap_or("");
        let fail = |reason: &str| Refusal::new(Kind::BadTarget, format!("{enemy}: {layer} {id}: {reason}")).at_card(id);
        if ids.contains(&id) {
            return Err(fail("more than one edit targets this card"));
        }
        ids.push(id);
        let target: Option<usize> = out.iter().position(|c| matches!(c, Change::Behavior { id: k, .. } if k == id));
        if op == "behavior" {
            if target.is_some() {
                return Err(fail("already in Normal, use an override"));
            }
            let c: Change = change(edit, i)?;
            if !paused.contains(&id) {
                out.push(c);
            }
            continue;
        }
        let at: usize = target.ok_or_else(|| fail("no matching card in Normal"))?;
        let Change::Behavior { card, values: params, .. } = &mut out[at] else { unreachable!() };
        if edit.get("card").and_then(J::as_str) != Some(card.as_str()) {
            return Err(fail("the card type has changed"));
        }
        match op {
            "disable" => {
                fields(edit, &["op", "id", "card"], Some(i))?;
                if !paused.contains(&id) {
                    out.remove(at);
                }
            }
            "override" => {
                fields(edit, &["op", "id", "card", "values"], Some(i))?;
                let overrides: Vec<(String, J)> = values(edit.get("values"), Some(i))?;
                if overrides.is_empty() {
                    return Err(fail("an override needs at least one value"));
                }
                if !paused.contains(&id) {
                    for (k, v) in overrides {
                        if let Some((_, old)) = params.iter_mut().find(|(key, _)| *key == k) {
                            *old = v;
                        } else {
                            params.push((k, v));
                        }
                    }
                }
            }
            _ => return Err(fail("unknown edit")),
        }
    }
    if let Some(id) = paused.iter().find(|id| !ids.contains(id)) {
        return Err(Refusal::new(Kind::BadTarget, format!("{enemy}: no {layer} edit {id} to pause")));
    }
    Ok(())
}

impl Recipe {
    pub fn resolve_layers(&self, base: Option<&Recipe>, enhanced: bool, multiplayer: bool, paused: &[&str]) -> R<Recipe> {
        let mut out: Recipe = self.clone();
        out.enhanced.clear();
        out.multiplayer.clear();
        if !enhanced && !multiplayer {
            if let Some(id) = paused.first() {
                return Err(Refusal::new(Kind::BadTarget, format!("{}: no enhanced edit {id} to pause", self.enemy)));
            }
            return Ok(out);
        }
        let inherit: Option<&Recipe> = if self.inherit_base_layers && self.enemy != self.base { base } else { None };
        if enhanced {
            if let Some(b) = inherit {
                apply_layer(&self.enemy, "base enhanced", &not_already_in(&b.enhanced, &self.changes), &mut out.changes, &[])?;
            }
            apply_layer(&self.enemy, "enhanced", &self.enhanced, &mut out.changes, paused)?;
        } else if let Some(id) = paused.first() {
            return Err(Refusal::new(Kind::BadTarget, format!("{}: no enhanced edit {id} to pause", self.enemy)));
        }
        if multiplayer {
            if let Some(b) = inherit {
                apply_layer(&self.enemy, "base multiplayer", &not_already_in(&b.multiplayer, &self.changes), &mut out.changes, &[])?;
            }
            apply_layer(&self.enemy, "multiplayer", &self.multiplayer, &mut out.changes, &[])?;
        }
        super::check(&out).map_err(|mut e| {
            let label: &str = if multiplayer && !enhanced { "multiplayer" } else { "enhanced" };
            e.text = format!("{}: {label}: {}", self.enemy, e.text);
            e
        })?;
        Ok(out)
    }

    pub fn effective(&self, paused: &[&str]) -> R<Recipe> {
        self.resolve_layers(None, true, false, paused)
    }
}

fn tag(r: Refusal, ix: Option<usize>) -> Refusal {
    match ix {
        Some(i) => r.at_change(i),
        None => r,
    }
}

pub(crate) fn is_word(s: &str) -> bool {
    word_ok(s, "")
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

pub(crate) fn is_value(v: &J) -> bool {
    scalar(v) || matches!(v, J::Arr(xs) if xs.iter().all(|x| matches!(x, J::Str(_))))
}

fn scalar_of(v: &J, k: &str, ix: Option<usize>) -> R<J> {
    if scalar(v) {
        Ok(v.clone())
    } else {
        Err(tag(Refusal::new(Kind::Shape, format!("{k} must be a number, a text or true or false")), ix))
    }
}

fn value_of(v: &J, k: &str, ix: Option<usize>) -> R<J> {
    if is_value(v) {
        Ok(v.clone())
    } else {
        Err(tag(Refusal::new(Kind::Shape, format!("{k} must be a number, a text, a list of texts or true or false")), ix))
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
        out.push((k.clone(), value_of(x, k, ix)?));
    }
    Ok(out)
}

fn file_path_ok(p: &str) -> bool {
    if p.is_empty() || p.starts_with('/') || !p.ends_with(".ainb") || p.contains("..") {
        return false;
    }
    let mut last: &str = "";
    for seg in p.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || !word_ok(seg, ".-") {
            return false;
        }
        last = seg;
    }
    last != ".ainb"
}

fn graph(v: &J, ix: Option<usize>) -> R<Graph> {
    let s: String = text_of(v, "in", ix)?;
    let bad = || tag(Refusal::new(Kind::Graph, format!("in {s}: not fight:<name>, actionseq:<name>, action:<name>, action_root, reaction:<name>, brain[:<name>], utility, interrupt:<name>, idle, root or file:<path>.ainb")), ix);
    match s.as_str() {
        "action_root" => return Ok(Graph::ActionRoot),
        "brain" => return Ok(Graph::Brain(None)),
        "utility" => return Ok(Graph::Utility),
        "idle" => return Ok(Graph::Idle),
        "root" => return Ok(Graph::Root),
        _ => {}
    }
    let Some((head, name)) = s.split_once(':') else {
        return Err(bad());
    };
    if head == "file" {
        if !file_path_ok(name) {
            return Err(bad());
        }
        return Ok(Graph::File(name.to_string()));
    }
    if !word_ok(name, "") {
        return Err(bad());
    }
    match head {
        "fight" | "actionseq" => Ok(Graph::Fight(name.to_string())),
        "action" => Ok(Graph::Action(name.to_string())),
        "reaction" => Ok(Graph::Reaction(name.to_string())),
        "brain" => Ok(Graph::Brain(Some(name.to_string()))),
        "interrupt" => Ok(Graph::Interrupt(name.to_string())),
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

pub(crate) fn parse_change(v: &J, i: usize) -> R<Change> {
    change(v, i)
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
        "blackboard" => {
            fields(v, &["op", "in", "key", "to"], ix)?;
            let g: Graph = graph(need(v, "in", ix)?, ix)?;
            let key: String = word(need(v, "key", ix)?, "key", ix)?;
            let to: J = match need(v, "to", ix)? {
                J::Null => return Err(tag(Refusal::new(Kind::Shape, "to must not be null"), ix)),
                x => x.clone(),
            };
            Ok(Change::Blackboard { graph: g, key, to })
        }
        "action_root" => {
            fields(v, &["op", "row", "prop", "to"], ix)?;
            let row: String = word(need(v, "row", ix)?, "row", ix)?;
            let prop: String = word(need(v, "prop", ix)?, "prop", ix)?;
            let to: J = match need(v, "to", ix)? {
                J::Null => return Err(tag(Refusal::new(Kind::Shape, "to must not be null"), ix)),
                x => x.clone(),
            };
            Ok(Change::ActionRoot { row, prop, to })
        }
        "behavior" => {
            fields(v, &["op", "id", "card", "values"], ix)?;
            let id: String = word(need(v, "id", ix)?, "id", ix)?;
            if id == "start" || id == "end" {
                return Err(tag(Refusal::new(Kind::Shape, format!("id {id} is taken")).at_card(id), ix));
            }
            let c: String = word(need(v, "card", ix)?, "card", ix)?;
            Ok(Change::Behavior { id, card: c, values: values(v.get("values"), ix)? })
        }
        other => Err(tag(Refusal::new(Kind::Change, format!("unknown change {other}")), ix)),
    }
}
