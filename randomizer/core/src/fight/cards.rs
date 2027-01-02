mod clips;
mod names;
mod read;
pub(crate) mod schema;
mod source;

#[cfg(test)]
mod game;

use crate::error::Res;
use crate::json::{self as jn, Json as J};
use read::{fail, field, flag, int, keys, list, number, opt_flag, opt_list, opt_pairs, opt_text, pairs, strings, text};

pub use clips::{clip_names, has_clip, Clip};
pub use names::{node_class, Action, Enemy, Group, Names, Question, Step, Sure, Value};
pub use source::{Expect, Slot, Source};

pub const FORMAT: i64 = 1;

const FILE: &str = "data/enemy_fight_cards.json";
const TEXT: &str = include_str!("../../../../data/enemy_fight_cards.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Action,
    Wait,
    Modifier,
    Question,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Rad,
    Deg,
    RadS,
    DegS,
    M,
    MS,
    Frames,
    Percent,
    Ratio,
    Text,
    None,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        match s {
            "rad" => Some(Unit::Rad),
            "deg" => Some(Unit::Deg),
            "rad/s" => Some(Unit::RadS),
            "deg/s" => Some(Unit::DegS),
            "m" => Some(Unit::M),
            "m/s" => Some(Unit::MS),
            "frames" => Some(Unit::Frames),
            "percent" => Some(Unit::Percent),
            "ratio" => Some(Unit::Ratio),
            "text" => Some(Unit::Text),
            "none" => Some(Unit::None),
            _ => None,
        }
    }

    fn shows_as(self, shown: Unit) -> bool {
        self == shown || matches!((self, shown), (Unit::Rad, Unit::Deg) | (Unit::RadS, Unit::DegS))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tried {
    No,
    Yes,
    NoEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    F32,
    S32,
    Str,
    StrList,
    Bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verb {
    pub number: u32,
    pub name: String,
    pub sure: Sure,
    pub proof: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub class: String,
    pub el_type: u16,
    pub shared: bool,
    pub action_root_row: Option<String>,
    pub props: Vec<(String, J)>,
    pub inputs: Vec<(String, J)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub from: String,
    pub output: Option<String>,
    pub to: String,
    pub input: Option<String>,
    pub child: bool,
    pub exit: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub node: String,
    pub name: String,
    pub yes: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub min: f64,
    pub max: f64,
    pub count: u32,
    pub unit: Unit,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub node: String,
    pub slot: FieldSlot,
    pub name: String,
    pub title: Option<String>,
    pub ty: Type,
    pub unit: Unit,
    pub shown_unit: Unit,
    pub default: J,
    pub choices: Vec<J>,
    pub seen: Option<Seen>,
    pub tried: Tried,
    pub tried_source: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldSlot {
    Input,
    Property,
}

impl Field {
    pub fn read_only(&self) -> bool {
        self.tried == Tried::NoEffect
    }

    pub fn shown(&self, stored: f64) -> f64 {
        if self.unit == self.shown_unit {
            stored
        } else {
            stored.to_degrees()
        }
    }

    pub fn stored(&self, shown: f64) -> f64 {
        if self.unit == self.shown_unit {
            shown
        } else {
            shown.to_radians()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub verb: Option<u32>,
    pub command: Option<String>,
    pub clips: Vec<String>,
    pub clips_note: String,
    pub tested: bool,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub needs_linked: Vec<(String, String)>,
    pub exits: Vec<Exit>,
    pub fields: Vec<Field>,
    pub sources: Vec<Source>,
    pub own_copy: Option<OwnCopy>,
    pub offered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OwnCopy {
    pub file: String,
    pub commit: String,
    pub function: String,
}

impl Card {
    pub fn clips_in(&self, asb: &[u8]) -> Vec<Clip> {
        self.clips.iter().map(|c| Clip { name: c.clone(), has: has_clip(asb, c) }).collect()
    }

    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key == key)
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cards {
    pub note: String,
    pub verbs: Vec<Verb>,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeOutcome {
    pub added: Vec<String>,
    pub duplicates: Vec<String>,
}

impl Cards {
    pub fn catalogue_text() -> &'static str {
        TEXT
    }

    pub fn load() -> Res<Cards> {
        Cards::parse(TEXT)
    }

    pub fn parse(src: &str) -> Res<Cards> {
        let v: J = jn::parse(src)?;
        keys(&v, &["format", "note", "verbs", "cards"], FILE)?;
        if field(&v, "format", FILE)?.as_i64() != Some(FORMAT) {
            return fail(FILE, format!("format must be {FORMAT}"));
        }
        let mut verbs: Vec<Verb> = Vec::new();
        for (k, x) in pairs(&v, "verbs", FILE)? {
            verbs.push(verb_of(k, x)?);
        }
        let mut cards: Vec<Card> = Vec::new();
        for (k, x) in pairs(&v, "cards", FILE)? {
            cards.push(card_of(k, x, &verbs)?);
        }
        Ok(Cards { note: text(&v, "note", FILE)?, verbs, cards })
    }

    pub fn merge_json(&mut self, extra_src: &str) -> Res<MergeOutcome> {
        let v: J = jn::parse(extra_src)?;
        keys(&v, &["format", "note", "verbs", "cards"], FILE)?;
        if field(&v, "format", FILE)?.as_i64() != Some(FORMAT) {
            return fail(FILE, format!("format must be {FORMAT}"));
        }
        let mut all_verbs: Vec<Verb> = self.verbs.clone();
        let mut new_verbs: Vec<Verb> = Vec::new();
        for (k, x) in opt_pairs(&v, "verbs", FILE)? {
            let vb: Verb = verb_of(k, x)?;
            if !all_verbs.iter().any(|old| old.number == vb.number) {
                all_verbs.push(vb.clone());
                new_verbs.push(vb);
            }
        }
        let mut parsed: Vec<Card> = Vec::new();
        for (k, x) in pairs(&v, "cards", FILE)? {
            parsed.push(card_of(k, x, &all_verbs)?);
        }
        self.verbs.extend(new_verbs);
        let mut added: Vec<String> = Vec::new();
        let mut duplicates: Vec<String> = Vec::new();
        for c in parsed {
            if self.card(&c.id).is_some() {
                duplicates.push(c.id);
            } else {
                added.push(c.id.clone());
                self.cards.push(c);
            }
        }
        Ok(MergeOutcome { added, duplicates })
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn verb(&self, number: u32) -> Option<&Verb> {
        self.verbs.iter().find(|v| v.number == number)
    }
}

fn verb_of(k: &str, v: &J) -> Res<Verb> {
    let at: String = format!("{FILE}: verb {k}");
    keys(v, &["name", "sure", "proof"], &at)?;
    let Ok(number) = k.parse::<u32>() else {
        return fail(&at, "the key must be the verb number");
    };
    let sure: Sure = match Sure::parse(&text(v, "sure", &at)?) {
        Some(s) if s != Sure::Seen => s,
        _ => return fail(&at, "sure must be read or guess"),
    };
    Ok(Verb { number, name: text(v, "name", &at)?, sure, proof: text(v, "proof", &at)? })
}

fn kind_of(s: &str, at: &str) -> Res<Kind> {
    match s {
        "action" => Ok(Kind::Action),
        "wait" => Ok(Kind::Wait),
        "modifier" => Ok(Kind::Modifier),
        "question" => Ok(Kind::Question),
        _ => fail(at, format!("group {s} is not action, wait, modifier or question")),
    }
}

fn props_of(v: &J, k: &str, at: &str) -> Res<Vec<(String, J)>> {
    let mut out: Vec<(String, J)> = Vec::new();
    for (n, x) in opt_pairs(v, k, at)? {
        if !matches!(x, J::Int(_) | J::Num(_) | J::Str(_) | J::Bool(_)) {
            return fail(at, format!("{k} {n} must be a number, text or true or false"));
        }
        out.push((n.clone(), x.clone()));
    }
    Ok(out)
}

fn node_of(v: &J, at: &str) -> Res<Node> {
    keys(v, &["id", "class", "el_type", "shared", "graph", "row", "props", "inputs", "note"], at)?;
    let el_type: u16 = match v.get("el_type") {
        None => 0,
        Some(_) => match u16::try_from(int(v, "el_type", at)?) {
            Ok(t) if t >= 1 => t,
            _ => return fail(at, "el_type must be 1 or more"),
        },
    };
    let row: Option<String> = match (opt_text(v, "graph", at)?.as_deref(), opt_text(v, "row", at)?) {
        (None, None) => None,
        (Some("action_root"), Some(r)) => Some(r),
        _ => return fail(at, "graph action_root and row go together"),
    };
    opt_text(v, "note", at)?;
    Ok(Node { id: text(v, "id", at)?, class: text(v, "class", at)?, el_type, shared: opt_flag(v, "shared", at)?, action_root_row: row, props: props_of(v, "props", at)?, inputs: props_of(v, "inputs", at)? })
}

fn link_of(v: &J, nodes: &[Node], at: &str) -> Res<Link> {
    keys(v, &["from", "output", "to", "input", "kind", "exit"], at)?;
    let l: Link = Link {
        from: text(v, "from", at)?,
        output: opt_text(v, "output", at)?,
        to: text(v, "to", at)?,
        input: opt_text(v, "input", at)?,
        child: opt_text(v, "kind", at)?.as_deref() == Some("child"),
        exit: opt_text(v, "exit", at)?,
    };
    for n in [&l.from, &l.to] {
        if !nodes.iter().any(|x| &x.id == n) {
            return fail(at, format!("link names the node {n}, which the card does not have"));
        }
    }
    if l.child == (l.input.is_some() || l.output.is_some()) {
        return fail(at, "a link is either a child link or reads an output into an input");
    }
    Ok(l)
}

fn exit_of(v: &J, nodes: &[Node], at: &str) -> Res<Exit> {
    keys(v, &["node", "name", "means"], at)?;
    let node: String = text(v, "node", at)?;
    if !nodes.iter().any(|x| x.id == node) {
        return fail(at, format!("exit names the node {node}, which the card does not have"));
    }
    let yes: bool = match text(v, "means", at)?.as_str() {
        "yes" => true,
        "no" => false,
        m => return fail(at, format!("means {m} is not yes or no")),
    };
    Ok(Exit { node, name: text(v, "name", at)?, yes })
}

fn unit_of(v: &J, k: &str, at: &str) -> Res<Unit> {
    let s: String = text(v, k, at)?;
    match Unit::parse(&s) {
        Some(u) => Ok(u),
        None => fail(at, format!("{k} {s} is not a known unit")),
    }
}

fn seen_of(v: &J, at: &str) -> Res<Seen> {
    keys(v, &["min", "max", "count", "unit", "note"], at)?;
    let get = |k: &str| -> Res<f64> {
        match number(field(v, k, at)?) {
            Some(n) => Ok(n),
            None => fail(at, format!("{k} must be a number")),
        }
    };
    let count: u32 = match u32::try_from(int(v, "count", at)?) {
        Ok(n) if n >= 1 => n,
        _ => return fail(at, "count must be 1 or more"),
    };
    Ok(Seen { min: get("min")?, max: get("max")?, count, unit: unit_of(v, "unit", at)?, note: opt_text(v, "note", at)? })
}

fn field_of(key: &str, v: &J, nodes: &[Node], at: &str) -> Res<Field> {
    let at: String = format!("{at}, field {key}");
    keys(v, &["node", "slot", "name", "type", "unit", "shown_unit", "default", "choices", "seen", "tried", "tried_source", "note", "title", "source"], &at)?;
    opt_text(v, "source", &at)?;
    let node: String = text(v, "node", &at)?;
    if !nodes.iter().any(|x| x.id == node) {
        return fail(&at, format!("names the node {node}, which the card does not have"));
    }
    let slot: FieldSlot = match text(v, "slot", &at)?.as_str() {
        "input" => FieldSlot::Input,
        "property" => FieldSlot::Property,
        s => return fail(&at, format!("slot {s} is not input or property")),
    };
    let ty: Type = match text(v, "type", &at)?.as_str() {
        "f32" => Type::F32,
        "s32" => Type::S32,
        "str" => Type::Str,
        "bool" => Type::Bool,
        t => return fail(&at, format!("type {t} is not f32, s32, str or bool")),
    };
    let default: J = field(v, "default", &at)?.clone();
    let fits: bool = match (ty, &default) {
        (Type::F32, J::Int(_) | J::Num(_)) | (Type::S32, J::Int(_)) | (Type::Str, J::Str(_)) | (Type::Bool, J::Bool(_)) => true,
        _ => false,
    };
    if !fits {
        return fail(&at, format!("default {default:?} does not fit the type"));
    }
    let choices: Vec<J> = opt_list(v, "choices", &at)?.to_vec();
    if !choices.is_empty() && !choices.contains(&default) {
        return fail(&at, "default is not one of the choices");
    }
    let (unit, shown_unit): (Unit, Unit) = (unit_of(v, "unit", &at)?, unit_of(v, "shown_unit", &at)?);
    if !unit.shows_as(shown_unit) || (ty == Type::Str) != (unit == Unit::Text) {
        return fail(&at, "the unit cannot be shown as shown_unit, or a text field has a number unit");
    }
    let tried: Tried = match field(v, "tried", &at)? {
        J::Bool(false) => Tried::No,
        J::Bool(true) => Tried::Yes,
        J::Str(s) if s == "no effect" => Tried::NoEffect,
        _ => return fail(&at, "tried must be true, false or \"no effect\""),
    };
    let tried_source: Option<String> = opt_text(v, "tried_source", &at)?;
    if (tried == Tried::No) == tried_source.is_some() {
        return fail(&at, "a field has a tried_source exactly when it was tried");
    }
    let seen: Option<Seen> = match v.get("seen") {
        None => None,
        Some(s) => Some(seen_of(s, &format!("{at}, seen"))?),
    };
    Ok(Field { key: key.to_string(), node, slot, name: text(v, "name", &at)?, title: opt_text(v, "title", &at)?, ty, unit, shown_unit, default, choices, seen, tried, tried_source, note: opt_text(v, "note", &at)? })
}

fn card_of(id: &str, v: &J, verbs: &[Verb]) -> Res<Card> {
    let at: String = format!("{FILE}: card {id}");
    keys(v, &["name", "group", "verb", "command", "clips", "clips_note", "tested", "nodes", "links", "needs_linked", "exits", "fields", "sources", "own_copy", "offered"], &at)?;
    let mut nodes: Vec<Node> = Vec::new();
    for (i, x) in list(v, "nodes", &at)?.iter().enumerate() {
        let n: Node = node_of(x, &format!("{at}, node {i}"))?;
        if nodes.iter().any(|o| o.id == n.id) {
            return fail(&at, format!("node id {} is used twice", n.id));
        }
        nodes.push(n);
    }
    if nodes.is_empty() {
        return fail(&at, "a card has at least one node");
    }
    let mut links: Vec<Link> = Vec::new();
    for (i, x) in list(v, "links", &at)?.iter().enumerate() {
        links.push(link_of(x, &nodes, &format!("{at}, link {i}"))?);
    }
    let mut needs_linked: Vec<(String, String)> = Vec::new();
    for (i, x) in opt_list(v, "needs_linked", &at)?.iter().enumerate() {
        let w: String = format!("{at}, needs_linked {i}");
        keys(x, &["node", "output", "why"], &w)?;
        text(x, "why", &w)?;
        let n: String = text(x, "node", &w)?;
        if !nodes.iter().any(|o| o.id == n) {
            return fail(&w, format!("names the node {n}, which the card does not have"));
        }
        needs_linked.push((n, text(x, "output", &w)?));
    }
    let mut exits: Vec<Exit> = Vec::new();
    for (i, x) in list(v, "exits", &at)?.iter().enumerate() {
        exits.push(exit_of(x, &nodes, &format!("{at}, exit {i}"))?);
    }
    let mut fields: Vec<Field> = Vec::new();
    for (k, x) in pairs(v, "fields", &at)? {
        fields.push(field_of(k, x, &nodes, &at)?);
    }
    let mut sources: Vec<Source> = Vec::new();
    for (i, x) in list(v, "sources", &at)?.iter().enumerate() {
        sources.push(source::parse(x, &format!("{at}, source {i}"))?);
    }
    if sources.is_empty() {
        return fail(&at, "a card names at least one place where the game uses its pattern");
    }
    let verb: Option<u32> = match field(v, "verb", &at)? {
        J::Null => None,
        J::Int(n) => match u32::try_from(*n) {
            Ok(n) => Some(n),
            Err(_) => return fail(&at, "verb is out of range"),
        },
        _ => return fail(&at, "verb must be a number or null"),
    };
    let command: Option<String> = match field(v, "command", &at)? {
        J::Null => None,
        J::Str(s) if !s.is_empty() => Some(s.clone()),
        _ => return fail(&at, "command must be text or null"),
    };
    if verb.is_some() != command.is_some() {
        return fail(&at, "verb and command go together");
    }
    if let Some(n) = verb
        && !verbs.iter().any(|x| x.number == n)
    {
        return fail(&at, format!("verb {n} is not in the verb table"));
    }
    let kind: Kind = kind_of(&text(v, "group", &at)?, &at)?;
    if verb.is_some() && !matches!(kind, Kind::Action | Kind::Wait) {
        return fail(&at, "only an action or wait card may have a verb");
    }
    let clips: Vec<String> = strings(v, "clips", &at)?;
    let note: &J = field(v, "clips_note", &at)?;
    let Some(clips_note) = note.as_str() else {
        return fail(&at, "clips_note must be text");
    };
    let own_copy: Option<OwnCopy> = match v.get("own_copy") {
        None => None,
        Some(o) => {
            let w: String = format!("{at}, own_copy");
            keys(o, &["file", "commit", "function", "note"], &w)?;
            text(o, "note", &w)?;
            Some(OwnCopy { file: text(o, "file", &w)?, commit: text(o, "commit", &w)?, function: text(o, "function", &w)? })
        }
    };
    let offered: bool = v.get("offered").is_none() || flag(v, "offered", &at)?;
    Ok(Card { id: id.to_string(), name: text(v, "name", &at)?, kind, verb, command, clips, clips_note: clips_note.to_string(), tested: flag(v, "tested", &at)?, nodes, links, needs_linked, exits, fields, sources, own_copy, offered })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::Ainb;
    use super::schema::validate;

    const CARDS_SCHEMA: &str = include_str!("../../../../data/schemas/enemy_fight_cards.schema.json");
    const NAMES_SCHEMA: &str = include_str!("../../../../data/schemas/enemy_fight_names.schema.json");
    const NAMES: &str = include_str!("../../../../data/enemy_fight_names.json");
    const CLUB: &str = "Actor/Enemy_Moblin_Club";
    const ACTION_ROOT: &str = "AI/Enemy_Moblin_Club.action.root.ainb";

    fn cards() -> Cards {
        Cards::load().unwrap()
    }

    fn refused(from: &str, to: &str) -> String {
        let bad: String = TEXT.replacen(from, to, 1);
        assert_ne!(bad, TEXT, "{from} is not in the file");
        Cards::parse(&bad).unwrap_err().to_string()
    }

    #[test]
    fn both_data_files_match_their_schemas_and_the_check_can_fail() {
        for (text, schema, what) in [(TEXT, CARDS_SCHEMA, "cards"), (NAMES, NAMES_SCHEMA, "names")] {
            let v: J = jn::parse(text).unwrap();
            let s: J = jn::parse(schema).unwrap();
            let errs: Vec<String> = validate(&v, &s);
            assert!(errs.is_empty(), "{what}: {errs:?}");
        }
        let s: J = jn::parse(CARDS_SCHEMA).unwrap();
        let broken: J = jn::parse(&TEXT.replacen("\"tested\": true", "\"tested_\": true", 1)).unwrap();
        assert!(validate(&broken, &s).len() >= 2);
        let worse: J = jn::parse(&TEXT.replacen("\"tried\": false", "\"tried\": \"maybe\"", 1)).unwrap();
        assert_eq!(validate(&worse, &s).len(), 1);
    }

    #[test]
    fn the_nine_cards_are_the_nine_of_the_spec_in_order() {
        let c: Cards = cards();
        let got: Vec<(&str, &str)> = c.cards.iter().filter(|x| x.offered).map(|x| (x.id.as_str(), x.name.as_str())).collect();
        let want: Vec<(&str, &str)> = vec![
            ("turn_to_link", "Turn to Link"),
            ("run_to_link", "Run to Link"),
            ("walk_to_link", "Walk to Link"),
            ("stand_still", "Stand still"),
            ("look_around", "Look around"),
            ("wait_frames", "Wait"),
            ("turn_while", "Turn while doing this"),
            ("in_front", "Is Link in front?"),
            ("close", "Is Link close?"),
            ("near_home", "Near home?"),
            ("at_random", "At random"),
            ("face_home", "Shockwave follows facing"),
            ("is_brain_verb", "Is brain state?"),
            ("is_action_attr", "Has action attribute?"),
            ("wall_hit", "Hit a wall?"),
            ("set_bb_bool", "Set blackboard bool"),
            ("set_bb_f32", "Set blackboard number"),
            ("play_anim", "Play animation"),
            ("emit_fx", "Emit effect"),
            ("wait_counter", "Wait (counter)"),
            ("spawn_held_minion", "Spawn held minion"),
            ("shoot_aimed_projectile", "Shoot aimed projectile"),
        ];
        assert_eq!(got, want);
        let hidden: Vec<(&str, &str)> = c.cards.iter().filter(|x| !x.offered).map(|x| (x.id.as_str(), x.name.as_str())).collect();
        assert!(hidden.is_empty(), "{hidden:?}");
        assert_eq!(c.cards.iter().filter(|k| k.kind == Kind::Question).count(), 7);
        for q in c.cards.iter().filter(|x| x.kind == Kind::Question) {
            assert_eq!(q.exits.len(), 2, "{}", q.id);
            assert!(q.exits.iter().any(|e| e.yes) && q.exits.iter().any(|e| !e.yes), "{}", q.id);
        }
    }

    #[test]
    fn only_game_tested_cards_are_tested_and_a_field_is_tried_only_where_a_run_is_cited() {
        let c: Cards = cards();
        let untested: Vec<&str> = c.cards.iter().filter(|x| !x.tested).map(|x| x.id.as_str()).collect();
        assert!(untested.is_empty(), "{untested:?}");
        let mut tried: Vec<(String, String, Tried)> = Vec::new();
        let mut all: usize = 0;
        for x in &c.cards {
            for f in &x.fields {
                all += 1;
                if f.tried != Tried::No {
                    assert!(f.tried_source.as_deref().is_some_and(|s| s.len() > 20), "{}.{}", x.id, f.key);
                    tried.push((x.id.clone(), f.key.clone(), f.tried));
                }
            }
        }
        println!("{all} fields, {} tried", tried.len());
        let want: Vec<(String, String, Tried)> = vec![
            ("turn_to_link".to_string(), "speed".to_string(), Tried::NoEffect),
            ("turn_to_link".to_string(), "clip".to_string(), Tried::Yes),
            ("turn_while".to_string(), "speed".to_string(), Tried::Yes),
            ("in_front".to_string(), "angle".to_string(), Tried::Yes),
            ("close".to_string(), "distance".to_string(), Tried::Yes),
            ("near_home".to_string(), "distance".to_string(), Tried::Yes),
        ];
        assert_eq!(tried, want);
        let speed: &Field = c.card("turn_to_link").unwrap().field("speed").unwrap();
        assert!(speed.read_only());
        assert_eq!(c.cards.iter().flat_map(|x| x.fields.iter()).filter(|f| f.read_only()).count(), 1);
    }

    #[test]
    fn an_angle_is_stored_in_radians_and_shown_in_degrees_and_other_units_pass_through() {
        let c: Cards = cards();
        let a: &Field = c.card("in_front").unwrap().field("angle").unwrap();
        assert_eq!((a.unit, a.shown_unit), (Unit::Rad, Unit::Deg));
        let stored: f64 = number(&a.default).unwrap();
        assert!((a.shown(stored) - 10.0).abs() < 1e-5, "{}", a.shown(stored));
        assert!((a.stored(10.0) - 10.0_f64.to_radians()).abs() < 1e-12);
        assert!((a.stored(a.shown(1.25)) - 1.25).abs() < 1e-12);
        let s: &Field = c.card("turn_to_link").unwrap().field("speed").unwrap();
        assert_eq!((s.unit, s.shown_unit), (Unit::RadS, Unit::DegS));
        assert!((s.shown(3.0) - 171.887_338).abs() < 1e-4);
        let d: &Field = c.card("close").unwrap().field("distance").unwrap();
        assert_eq!((d.unit, d.shown(7.5), d.stored(7.5)), (Unit::M, 7.5, 7.5));
    }

    #[test]
    fn every_card_verb_is_in_the_table_and_the_names_file_agrees_with_it() {
        let c: Cards = cards();
        let n: Names = Names::parse(NAMES).unwrap();
        let sure = |s: Sure| -> Vec<u32> { c.verbs.iter().filter(|v| v.sure == s).map(|v| v.number).collect() };
        assert_eq!(sure(Sure::Read), [1, 3, 4, 22, 40, 112]);
        assert_eq!(sure(Sure::Guess), [2, 73]);
        for v in &c.verbs {
            let a: &Action = n.action_for_verb(v.number).unwrap_or_else(|| panic!("verb {} has no action name", v.number));
            assert_eq!(a.key, v.name, "verb {}", v.number);
            assert_eq!(a.verb_sure, Some(v.sure), "verb {}", v.number);
        }
        for x in c.cards.iter().filter(|x| x.verb.is_some()) {
            let a: &Action = n.action_for_verb(x.verb.unwrap()).unwrap();
            assert_eq!(Some(a.key.as_str()), x.command.as_deref(), "{}", x.id);
        }
        assert_eq!(c.card("run_to_link").unwrap().verb, Some(4));
        assert_eq!(c.card("walk_to_link").unwrap().verb, Some(1));
    }

    #[test]
    fn a_card_is_asked_which_of_its_clips_an_enemy_has() {
        let c: Cards = cards();
        let asb: &[u8] = b"ASB \0Wait\0Run_Lp\0Walk\0";
        let run: Vec<Clip> = c.card("run_to_link").unwrap().clips_in(asb);
        assert_eq!(run, [Clip { name: "Run".to_string(), has: false }]);
        let walk: Vec<Clip> = c.card("walk_to_link").unwrap().clips_in(asb);
        assert_eq!(walk, [Clip { name: "Walk".to_string(), has: true }]);
        assert!(c.card("turn_to_link").unwrap().clips_in(asb).is_empty());
        assert!(c.card("turn_to_link").unwrap().clips_note.contains("ASCommand"));
    }

    #[test]
    fn a_file_with_a_wrong_part_is_refused_and_says_where() {
        let e: String = refused("fa6db2c60c9bf443aa76e2eb9a355fd8", "FA6DB2C60C9BF443AA76E2EB9A355FD8");
        assert!(e.contains("card turn_to_link") && e.contains("32 lower-case hex"), "{e}");
        let e: String = refused("\"verb\": 22,", "\"verb\": 23,");
        assert!(e.contains("card turn_to_link") && e.contains("verb 23 is not in the verb table"), "{e}");
        let e: String = refused("\"tried\": false", "\"tried\": true");
        assert!(e.contains("tried_source"), "{e}");
        let e: String = refused("\"unit\": \"rad\", \"shown_unit\": \"deg\"", "\"unit\": \"rad\", \"shown_unit\": \"m\"");
        assert!(e.contains("field angle") && e.contains("cannot be shown"), "{e}");
        let e: String = refused("\"to\": \"call\", \"input\": \"TargetPos\"", "\"to\": \"nowhere\", \"input\": \"TargetPos\"");
        assert!(e.contains("nowhere"), "{e}");
        let e: String = refused("\"tested\": true", "\"tested\": true, \"bogus\": 1");
        assert!(e.contains("unknown field bogus"), "{e}");
        let e: String = refused("\"in.s32:ActionVerb\": 112", "\"in.int:ActionVerb\": 112");
        assert!(e.contains("in.int:ActionVerb"), "{e}");
        let e: String = refused("\"format\": 1,", "\"format\": 2,");
        assert!(e.contains("format must be 1"), "{e}");
    }

    #[test]
    fn every_source_is_found_exactly_once_where_the_file_says_and_holds_its_values() {
        let Some(mut g) = game::open() else {
            return;
        };
        let c: Cards = cards();
        let mut n: usize = 0;
        let mut checked: usize = 0;
        for x in &c.cards {
            for s in &x.sources {
                let a: Ainb = g.graph(&s.pack, &s.graph);
                s.check(&a).unwrap_or_else(|e| panic!("{}: {e}", x.id));
                n += 1;
                checked += s.expect.len();
            }
        }
        println!("{n} sources in {} cards found exactly once, {checked} values checked", c.cards.len());
        assert_eq!(n, c.cards.iter().map(|x| x.sources.len()).sum::<usize>());
        assert!(n >= 40 && checked >= 30);
    }

    #[test]
    fn a_source_check_fails_on_a_wrong_guid_a_wrong_value_and_a_wrong_type() {
        let Some(mut g) = game::open() else {
            return;
        };
        let c: Cards = cards();
        let s: &Source = &c.card("in_front").unwrap().sources[0];
        let a: Ainb = g.graph(&s.pack, &s.graph);
        assert_eq!(s.find(&a).len(), 1);
        let mut guid: Source = s.clone();
        guid.guid = guid.guid.replacen('8', "9", 1);
        assert!(guid.check(&a).unwrap_err().to_string().contains("matches 0 nodes"));
        let mut value: Source = s.clone();
        value.expect[0].want = J::Num(11.0);
        assert!(value.check(&a).unwrap_err().to_string().contains("Range"));
        let mut class: Source = s.clone();
        class.class = "QueryMathRandomF32".to_string();
        assert!(class.check(&a).is_err());
        let mut composite: Source = s.clone();
        composite.el_type = 7;
        assert!(composite.check(&a).is_err());
        let two: Source = c.card("wait_frames").unwrap().sources[0].clone();
        let b: Ainb = g.graph(&two.pack, &two.graph);
        assert_eq!(two.el_type, 3);
        assert_eq!(two.find(&b).len(), 1);
    }

    #[test]
    fn the_club_moblin_answers_every_command_of_his_cards_and_lacks_the_run_and_walk_clips() {
        let Some(mut g) = game::open() else {
            return;
        };
        let c: Cards = cards();
        let root: Ainb = g.graph(CLUB, ACTION_ROOT);
        for x in c.cards.iter().filter_map(|x| x.command.as_ref().map(|m| (&x.id, m))) {
            assert!(root.cmd_root(x.1).is_some(), "his action root has no command {} for {}", x.1, x.0);
        }
        assert!(root.cmd_root("Turn:Quick").is_some());
        let club: Vec<u8> = g.asb("Enemy_Moblin_Club");
        let spear: Vec<u8> = g.asb("Enemy_Moblin");
        let mut lacks: Vec<String> = Vec::new();
        for x in &c.cards {
            for clip in x.clips_in(&club) {
                println!("{}: Club Moblin {} {}", x.id, clip.name, if clip.has { "has it" } else { "LACKS it" });
                if !clip.has {
                    lacks.push(format!("{}:{}", x.id, clip.name));
                }
            }
            assert!(x.clips_in(&spear).iter().all(|k| k.has), "the spear Moblin has the clips of {}", x.id);
        }
        assert_eq!(lacks, ["run_to_link:Run", "walk_to_link:Walk"]);
        assert!(has_clip(&club, "Wait") && has_clip(&club, "Attack") && has_clip(&club, "DictionaryPose"));
        assert!(!has_clip(&club, "Turn") && c.card("turn_to_link").unwrap().clips.is_empty());
        assert!(has_clip(&spear, "Run") && has_clip(&spear, "Walk") && clip_names(&spear).contains("Run_Lp"));
    }

    #[test]
    fn feat_merge_extra_fight_cards_adds_new_and_reports_duplicates() {
        let mut c: Cards = cards();
        let before: usize = c.cards.len();
        let extra: &str = r#"{
            "format": 1,
            "cards": {
                "custom_wait_extra": {
                    "name": "Custom Wait Extra",
                    "group": "wait",
                    "verb": null,
                    "command": null,
                    "clips": [],
                    "clips_note": "No clip required.",
                    "tested": false,
                    "nodes": [
                        {"id": "w", "class": "ExecuteGenericCounter", "props": {"BaseFrameTime": 15.0}}
                    ],
                    "links": [],
                    "exits": [],
                    "fields": {},
                    "sources": [
                        {
                            "role": "wait",
                            "pack": "Actor/Enemy_Moblin_Club",
                            "graph": "AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb",
                            "class": "ExecuteGenericCounter",
                            "guid": "00112233445566778899aabbccddeeff",
                            "expect": {}
                        }
                    ]
                },
                "wait_frames": {
                    "name": "Duplicate Wait",
                    "group": "wait",
                    "verb": null,
                    "command": null,
                    "clips": [],
                    "clips_note": "Duplicate test.",
                    "tested": false,
                    "nodes": [
                        {"id": "w", "class": "ExecuteGenericCounter", "props": {"BaseFrameTime": 10.0}}
                    ],
                    "links": [],
                    "exits": [],
                    "fields": {},
                    "sources": [
                        {
                            "role": "wait",
                            "pack": "Actor/Enemy_Moblin_Club",
                            "graph": "AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb",
                            "class": "ExecuteGenericCounter",
                            "guid": "00112233445566778899aabbccddeeff",
                            "expect": {}
                        }
                    ]
                }
            }
        }"#;
        let out: MergeOutcome = c.merge_json(extra).unwrap();
        assert_eq!(out.added, vec!["custom_wait_extra".to_string()]);
        assert_eq!(out.duplicates, vec!["wait_frames".to_string()]);
        assert_eq!(c.cards.len(), before + 1);
        assert_eq!(c.card("custom_wait_extra").unwrap().name, "Custom Wait Extra");
        assert_eq!(c.card("wait_frames").unwrap().name, "Wait");
    }
}
