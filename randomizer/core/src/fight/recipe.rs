mod check;
mod parse;
mod refusal;

use std::collections::BTreeMap as BM;

use crate::json::Json as J;

pub use check::{check, class_of, label_of, resolve};
pub use parse::parse;
pub(crate) use parse::{is_value, is_word, parse_change};
pub use refusal::{Kind, Refusal};

pub const FORMAT: u32 = 1;
pub const FORMAT_V2: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub format: u32,
    pub enemy: String,
    pub base: String,
    pub changes: Vec<Change>,
    pub enhanced: Vec<J>,
    pub multiplayer: Vec<J>,
    pub inherit_base_layers: bool,
    pub layout: Option<J>,
}

#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub enhanced: bool,
    pub multiplayer: bool,
    pub bases: BM<String, Recipe>,
    pub overlays: BM<String, Recipe>,
    pub overlay_files: BM<String, String>,
    pub cards: Option<crate::fight::cards::Cards>,
}

impl Layers {
    pub fn enhanced(on: bool) -> Layers {
        let mut bases: BM<String, Recipe> = BM::new();
        if let Ok(shipped) = crate::custom_enemies::shipped_in_place() {
            for r in shipped {
                bases.insert(r.enemy.clone(), r);
            }
        }
        Layers { enhanced: on, multiplayer: false, bases, overlays: BM::new(), overlay_files: BM::new(), cards: None }
    }

    pub fn without_clone_overlay(&self, enemy: &str) -> Layers {
        let mut out: Layers = self.clone();
        out.overlays.remove(enemy);
        out.overlay_files.remove(enemy);
        out
    }

    pub fn without_overlay(&self, enemy: &str, base: &str) -> Layers {
        let mut out: Layers = self.without_clone_overlay(enemy);
        let shipped: BM<String, Recipe> = Layers::enhanced(self.enhanced).bases;
        if let Some(orig) = shipped.get(base) {
            out.bases.insert(base.to_string(), orig.clone());
        } else {
            out.bases.remove(base);
        }
        out.overlay_files.remove(base);
        out
    }

    pub fn resolve(&self, r: &Recipe) -> Result<Recipe, Refusal> {
        let merged: Recipe = match self.overlays.get(&r.enemy) {
            Some(ov) => crate::fight::extra::merge_recipe(r, ov)?,
            None => r.clone(),
        };
        let base: Option<&Recipe> = if merged.enemy == merged.base { None } else { self.bases.get(&merged.base) };
        merged.resolve_layers(base, self.enhanced, self.multiplayer, &[])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Graph {
    Fight(String),
    Action(String),
    ActionRoot,
    Reaction(String),
    Brain(Option<String>),
    Utility,
    Interrupt(String),
    Idle,
    Root,
    File(String),
}

impl Graph {
    pub fn text(&self) -> String {
        match self {
            Graph::Fight(n) => format!("fight:{n}"),
            Graph::Action(n) => format!("action:{n}"),
            Graph::ActionRoot => "action_root".to_string(),
            Graph::Reaction(n) => format!("reaction:{n}"),
            Graph::Brain(None) => "brain".to_string(),
            Graph::Brain(Some(n)) => format!("brain:{n}"),
            Graph::Utility => "utility".to_string(),
            Graph::Interrupt(n) => format!("interrupt:{n}"),
            Graph::Idle => "idle".to_string(),
            Graph::Root => "root".to_string(),
            Graph::File(p) => format!("file:{p}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeRef {
    pub class: String,
    pub guid: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Card {
    Node(NodeRef),
    Added(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Start,
    Card(Card),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    End,
    Card(Card),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Set,
    Add,
    Remove,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Link { graph: Graph, from: Source, exit: Option<String>, to: Target },
    Add { graph: Graph, id: String, card: String, values: Vec<(String, J)> },
    Remove { graph: Graph, node: Card },
    Set { graph: Graph, node: Card, value: String, to: J },
    Feed { graph: Graph, node: Card, value: String, source: Card, source_value: String },
    Data { file: String, path: String, mode: Mode, to: Option<J> },
    Code { routine: String, values: Vec<(String, J)> },
    Blackboard { graph: Graph, key: String, to: J },
    ActionRoot { row: String, prop: String, to: J },
    Behavior { id: String, card: String, values: Vec<(String, J)> },
}

fn graph_is_v2(g: &Graph) -> bool {
    !matches!(g, Graph::Fight(n) if n == "LandBattle") && !matches!(g, Graph::Action(n) if n == "BasicAttack")
}

fn uses_v2(r: &Recipe) -> bool {
    if r.base.starts_with("Obj_") || r.enemy == r.base || !r.enhanced.is_empty() || !r.multiplayer.is_empty() || !r.inherit_base_layers {
        return true;
    }
    r.changes.iter().any(|c| match c {
        Change::Blackboard { .. } | Change::ActionRoot { .. } | Change::Behavior { .. } => true,
        Change::Link { graph, .. }
        | Change::Add { graph, .. }
        | Change::Remove { graph, .. }
        | Change::Set { graph, .. }
        | Change::Feed { graph, .. } => graph_is_v2(graph),
        Change::Data { file, .. } => !crate::fight::apply::FILES.contains(&file.as_str()),
        Change::Code { .. } => false,
    })
}

pub fn validate_multiplayer(r: &Recipe, schema_text: &str) -> Result<(), Vec<String>> {
    if r.multiplayer.is_empty() {
        return Ok(());
    }
    let schema: J = match crate::json::parse(schema_text) {
        Ok(v) => v,
        Err(e) => return Err(vec![format!("multiplayer schema json: {e}")]),
    };
    let mut errs: Vec<String> = Vec::new();
    if schema.get("type").and_then(J::as_str) == Some("array") {
        errs = crate::fight::cards::schema::validate(&J::Arr(r.multiplayer.clone()), &schema);
    } else {
        for (i, item) in r.multiplayer.iter().enumerate() {
            for e in crate::fight::cards::schema::validate(item, &schema) {
                errs.push(format!("multiplayer[{i}]{e}"));
            }
        }
    }
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

pub fn write(r: &Recipe) -> String {
    let fmt: u32 = if r.format >= FORMAT_V2 || uses_v2(r) {
        FORMAT_V2
    } else if r.format == 0 {
        FORMAT
    } else {
        r.format
    };
    let changes: Vec<J> = r.changes.iter().map(change_json).collect();
    let mut o: J = J::obj()
        .with("format", J::Int(fmt as i64))
        .with("enemy", J::from(r.enemy.as_str()))
        .with("base", J::from(r.base.as_str()))
        .with("changes", J::Arr(changes));
    if !r.enhanced.is_empty() {
        o.put("enhanced", J::Arr(r.enhanced.clone()));
    }
    if !r.multiplayer.is_empty() {
        o.put("multiplayer", J::Arr(r.multiplayer.clone()));
    }
    if !r.inherit_base_layers {
        o.put("inherit_base_layers", J::Bool(false));
    }
    if let Some(l) = &r.layout {
        o.put("layout", l.clone());
    }
    let mut s: String = o.pretty();
    s.push('\n');
    s
}

fn card_json(c: &Card) -> J {
    match c {
        Card::Added(id) => J::from(id.as_str()),
        Card::Node(n) => J::obj().with("class", J::from(n.class.as_str())).with("guid", J::from(n.guid.as_str())),
    }
}

fn pairs_json(v: &[(String, J)]) -> J {
    J::Obj(v.to_vec())
}

fn change_json(c: &Change) -> J {
    match c {
        Change::Link { graph, from, exit, to } => {
            let mut o: J = J::obj().with("op", J::from("link")).with("in", J::from(graph.text()));
            o.put(
                "from",
                match from {
                    Source::Start => J::from("start"),
                    Source::Card(x) => card_json(x),
                },
            );
            if let Some(e) = exit {
                o.put("exit", J::from(e.as_str()));
            }
            o.with(
                "to",
                match to {
                    Target::End => J::from("end"),
                    Target::Card(x) => card_json(x),
                },
            )
        }
        Change::Add { graph, id, card, values } => {
            let mut o: J = J::obj().with("op", J::from("add")).with("in", J::from(graph.text())).with("id", J::from(id.as_str())).with("card", J::from(card.as_str()));
            if !values.is_empty() {
                o.put("values", pairs_json(values));
            }
            o
        }
        Change::Remove { graph, node } => J::obj().with("op", J::from("remove")).with("in", J::from(graph.text())).with("node", card_json(node)),
        Change::Set { graph, node, value, to } => {
            J::obj().with("op", J::from("set")).with("in", J::from(graph.text())).with("node", card_json(node)).with("value", J::from(value.as_str())).with("to", to.clone())
        }
        Change::Feed { graph, node, value, source, source_value } => J::obj()
            .with("op", J::from("feed"))
            .with("in", J::from(graph.text()))
            .with("node", card_json(node))
            .with("value", J::from(value.as_str()))
            .with("source", card_json(source))
            .with("source_value", J::from(source_value.as_str())),
        Change::Data { file, path, mode, to } => {
            let mut o: J = J::obj().with("op", J::from("data")).with("file", J::from(file.as_str())).with("path", J::from(path.as_str()));
            match mode {
                Mode::Set => {}
                Mode::Add => o.put("mode", J::from("add")),
                Mode::Remove => o.put("mode", J::from("remove")),
            }
            if let Some(t) = to {
                o.put("to", t.clone());
            }
            o
        }
        Change::Code { routine, values } => {
            let mut o: J = J::obj().with("op", J::from("code")).with("routine", J::from(routine.as_str()));
            if !values.is_empty() {
                o.put("values", pairs_json(values));
            }
            o
        }
        Change::Blackboard { graph, key, to } => J::obj()
            .with("op", J::from("blackboard"))
            .with("in", J::from(graph.text()))
            .with("key", J::from(key.as_str()))
            .with("to", to.clone()),
        Change::ActionRoot { row, prop, to } => J::obj()
            .with("op", J::from("action_root"))
            .with("row", J::from(row.as_str()))
            .with("prop", J::from(prop.as_str()))
            .with("to", to.clone()),
        Change::Behavior { id, card, values } => {
            let mut o: J = J::obj().with("op", J::from("behavior")).with("id", J::from(id.as_str())).with("card", J::from(card.as_str()));
            if !values.is_empty() {
                o.put("values", pairs_json(values));
            }
            o
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::tests::{node, synth};
    use crate::ainb::Ainb;

    const EXAMPLE: &str = include_str!("../../../../data/fight_recipe/example.json");
    const G1: &str = concat!("00112233", "44556677", "8899aabb", "ccddeeff");
    const G2: &str = concat!("ffeeddcc", "bbaa9988", "77665544", "33221100");

    fn wrap(changes: &str) -> String {
        format!(r#"{{"format": 1, "enemy": "Enemy_C_MoblinClub", "base": "Enemy_Moblin_Club", "changes": [{changes}]}}"#)
    }

    fn node_json(class: &str, guid: &str) -> String {
        format!(r#"{{"class": "{class}", "guid": "{guid}"}}"#)
    }

    fn add(id: &str, graph: &str) -> String {
        format!(r#"{{"op": "add", "in": "{graph}", "id": "{id}", "card": "turn_while", "values": {{"from": 21}}}}"#)
    }

    fn link(from: &str, to: &str, graph: &str) -> String {
        format!(r#"{{"op": "link", "in": "{graph}", "from": {from}, "exit": "+", "to": {to}}}"#)
    }

    fn refused(text: &str) -> Refusal {
        parse(text).and_then(|r| check(&r).map(|_| r)).unwrap_err()
    }

    fn graph_with(n: usize) -> Ainb {
        let mut a: Ainb = synth();
        for _ in 0..n {
            node(&mut a, "Simultaneous", 0, &[]);
        }
        a
    }

    fn set_guid(a: &mut Ainb, i: usize, g: &[u8; 16]) {
        a.els[i][0x2c..0x3c].copy_from_slice(g);
    }

    fn r_ref(guid: &str) -> NodeRef {
        NodeRef { class: "Simultaneous".to_string(), guid: guid.to_string() }
    }

    #[test]
    fn the_example_recipe_parses_and_checks() {
        let r: Recipe = parse(EXAMPLE).unwrap();
        check(&r).unwrap();
        assert_eq!(r.enemy, "Enemy_C_MoblinClub");
        assert_eq!(r.changes.len(), 8);
        let ops: Vec<&str> = r
            .changes
            .iter()
            .map(|c| match c {
                Change::Link { .. } => "link",
                Change::Add { .. } => "add",
                Change::Remove { .. } => "remove",
                Change::Set { .. } => "set",
                Change::Feed { .. } => "feed",
                Change::Data { .. } => "data",
                Change::Code { .. } => "code",
                Change::Blackboard { .. } => "blackboard",
                Change::ActionRoot { .. } => "action_root",
                Change::Behavior { .. } => "behavior",
            })
            .collect();
        assert_eq!(ops, ["add", "link", "link", "remove", "set", "feed", "data", "data"]);
        assert!(r.layout.is_some());
    }

    #[test]
    fn parse_write_parse_gives_the_same_recipe() {
        let r: Recipe = parse(EXAMPLE).unwrap();
        let w: String = write(&r);
        let r2: Recipe = parse(&w).unwrap();
        assert_eq!(r, r2);
        assert_eq!(write(&r2), w);
    }

    #[test]
    fn layout_is_kept_through_parse_and_write() {
        let r: Recipe = parse(EXAMPLE).unwrap();
        let lay: J = r.layout.clone().unwrap();
        let w: Recipe = parse(&write(&r)).unwrap();
        assert_eq!(w.layout, Some(lay));
        let none: Recipe = parse(&wrap("")).unwrap();
        assert_eq!(none.layout, None);
        assert!(!write(&none).contains("layout"));
    }

    #[test]
    fn layout_is_refused_only_when_it_is_not_an_object() {
        let t: String = wrap("").replace("\"changes\"", r#""layout": {"anything": [1, 2, {"x": null}]}, "changes""#);
        assert!(parse(&t).is_ok());
        let t: String = wrap("").replace("\"changes\"", r#""layout": [1], "changes""#);
        assert_eq!(parse(&t).unwrap_err().kind, Kind::Shape);
    }

    #[test]
    fn an_unknown_format_is_refused() {
        for f in ["3", "0", "\"1\"", "1.5"] {
            let e: Refusal = refused(&wrap("").replace("\"format\": 1", &format!("\"format\": {f}")));
            assert_eq!(e.kind, Kind::Format, "{f}");
        }
        let newer: String = r#"{"format": 3, "enemy": "x", "newkey": true}"#.to_string();
        assert_eq!(refused(&newer).kind, Kind::Format);
        assert_eq!(refused(r#"{"enemy": "x"}"#).kind, Kind::Missing);
    }

    #[test]
    fn an_unknown_change_is_refused_with_its_index() {
        let e: Refusal = refused(&wrap(&format!(r#"{}, {{"op": "teleport"}}"#, add("a", "action:BasicAttack"))));
        assert_eq!((e.kind, e.change), (Kind::Change, Some(1)));
        assert_eq!(refused(&wrap(r#"{"in": "brain"}"#)).kind, Kind::Missing);
        assert_eq!(refused(&wrap("3")).kind, Kind::Shape);
    }

    #[test]
    fn an_unknown_key_is_refused_in_the_recipe_and_in_every_change() {
        let top: String = wrap("").replace("\"base\"", r#""extra": 1, "base""#);
        assert_eq!((refused(&top).kind, refused(&top).change), (Kind::Key, None));
        let bodies: [&str; 7] = [
            r#"{"op": "link", "in": "action:BasicAttack", "from": "start", "to": "end", "bogus": 1}"#,
            r#"{"op": "add", "in": "action:BasicAttack", "id": "a", "card": "c", "bogus": 1}"#,
            r#"{"op": "remove", "in": "action:BasicAttack", "node": "a", "bogus": 1}"#,
            r#"{"op": "set", "in": "action:BasicAttack", "node": "a", "value": "V", "to": 1, "bogus": 1}"#,
            r#"{"op": "feed", "in": "action:BasicAttack", "node": "a", "value": "V", "source": "b", "source_value": "W", "bogus": 1}"#,
            r#"{"op": "data", "file": "F", "path": "A/B", "to": 1, "bogus": 1}"#,
            r#"{"op": "code", "routine": "R", "bogus": 1}"#,
        ];
        for b in bodies {
            let e: Refusal = parse(&wrap(b)).unwrap_err();
            assert_eq!((e.kind, e.change), (Kind::Key, Some(0)), "{b}");
        }
        let twice: String = wrap(r#"{"op": "code", "routine": "R", "routine": "S"}"#);
        assert_eq!(parse(&twice).unwrap_err().kind, Kind::Json);
    }

    #[test]
    fn a_code_change_parses_and_is_refused_as_not_built_yet() {
        let t: String = wrap(r#"{"op": "code", "routine": "RailAnchor", "values": {"n": 2}}"#);
        let r: Recipe = parse(&t).unwrap();
        assert!(matches!(&r.changes[0], Change::Code { routine, .. } if routine == "RailAnchor"));
        assert_eq!(parse(&write(&r)).unwrap(), r);
        let e: Refusal = check(&r).unwrap_err();
        assert_eq!((e.kind, e.change), (Kind::NotBuilt, Some(0)));
        assert!(e.text.contains("not built yet"), "{}", e.text);
        let unknown: Refusal = refused(&wrap(r#"{"op": "rail", "routine": "RailAnchor"}"#));
        assert_ne!(e.kind, unknown.kind);
        assert!(!unknown.text.contains("not built yet"));
    }

    #[test]
    fn a_graph_outside_format_1_is_refused() {
        for g in ["fight:Other", "action:Other", "action:LandBattle", "fight:BasicAttack", "reaction:Hurt", "brain", "idle"] {
            let t: String = wrap(&add("a", g));
            let e: Refusal = refused(&t);
            assert_eq!((e.kind, e.change), (Kind::Graph, Some(0)), "{g}");
        }
        for g in ["fight:LandBattle", "action:BasicAttack"] {
            let t: String = wrap(&add("a", g));
            assert!(parse(&t).and_then(|r| check(&r)).is_ok(), "{g}");
        }
        for g in ["nothing", "fight:", "fight:A B", "cinema:X", ""] {
            let e: Refusal = parse(&wrap(&add("a", g))).unwrap_err();
            assert_eq!(e.kind, if g.is_empty() { Kind::Shape } else { Kind::Graph }, "{g}");
        }
    }

    #[test]
    fn an_id_used_twice_is_refused() {
        let t: String = wrap(&format!("{}, {}", add("a", "action:BasicAttack"), add("a", "action:BasicAttack")));
        let e: Refusal = refused(&t);
        assert_eq!((e.kind, e.change, e.card.as_deref()), (Kind::IdTwice, Some(1), Some("a")));
        let other: String = wrap(&format!("{}, {}", add("a", "action:BasicAttack"), add("a", "fight:LandBattle")));
        assert_eq!(refused(&other).kind, Kind::IdTwice);
    }

    #[test]
    fn an_id_used_before_its_add_is_refused() {
        let n: String = node_json("Simultaneous", G1);
        let t: String = wrap(&format!("{}, {}", link(&n, "\"a\"", "action:BasicAttack"), add("a", "action:BasicAttack")));
        let e: Refusal = refused(&t);
        assert_eq!((e.kind, e.change, e.card.as_deref(), e.exit.as_deref()), (Kind::IdBeforeAdd, Some(0), Some("a"), Some("+")));
        let t: String = wrap(&format!("{}, {}", add("a", "action:BasicAttack"), link("\"a\"", "\"b\"", "action:BasicAttack")));
        assert_eq!(refused(&t).kind, Kind::IdUnknown);
        let from_id: String = wrap(&link("\"nope\"", "\"end\"", "action:BasicAttack"));
        let e: Refusal = refused(&from_id);
        assert_eq!((e.kind, e.exit.as_deref()), (Kind::IdUnknown, Some("+")));
        let t: String = wrap(&format!("{}, {}", add("a", "action:BasicAttack"), link("\"a\"", "\"end\"", "fight:LandBattle")));
        assert_eq!(refused(&t).kind, Kind::IdOtherGraph);
    }

    #[test]
    fn start_and_end_are_exits_and_not_card_ids() {
        let t: String = wrap(&format!(
            r#"{{"op": "link", "in": "action:BasicAttack", "from": "start", "to": {}}}"#,
            node_json("Simultaneous", G1)
        ));
        let r: Recipe = parse(&t).unwrap();
        check(&r).unwrap();
        assert_eq!(parse(&write(&r)).unwrap(), r);
        assert_eq!(parse(&wrap(&add("start", "action:BasicAttack"))).unwrap_err().kind, Kind::Shape);
        assert_eq!(parse(&wrap(&add("end", "action:BasicAttack"))).unwrap_err().kind, Kind::Shape);
        let with_exit: String = wrap(r#"{"op": "link", "in": "action:BasicAttack", "from": "start", "exit": "+", "to": "end"}"#);
        assert_eq!(parse(&with_exit).unwrap_err().kind, Kind::Shape);
        let no_exit: String = wrap(&format!(r#"{{"op": "link", "in": "action:BasicAttack", "from": {}, "to": "end"}}"#, node_json("Simultaneous", G1)));
        assert_eq!(parse(&no_exit).unwrap_err().kind, Kind::Missing);
    }

    #[test]
    fn bad_shapes_and_other_texts_are_refused() {
        assert_eq!(parse("{").unwrap_err().kind, Kind::Json);
        assert_eq!(parse("[]").unwrap_err().kind, Kind::Shape);
        let short: String = wrap(&link(&node_json("Simultaneous", "abc"), "\"end\"", "action:BasicAttack"));
        assert_eq!(parse(&short).unwrap_err().kind, Kind::Shape);
        let upper: String = wrap(&link(&node_json("Simultaneous", &G1.to_uppercase()), "\"end\"", "action:BasicAttack"));
        assert_eq!(parse(&upper).unwrap_err().kind, Kind::Shape);
        let own: String = wrap("").replace("Enemy_C_MoblinClub", "Enemy_Moblin_Club");
        assert_eq!(parse(&own).unwrap_err().kind, Kind::Shape);
        let nested: String = wrap(r#"{"op": "add", "in": "action:BasicAttack", "id": "a", "card": "c", "values": {"x": [1]}}"#);
        assert_eq!(parse(&nested).unwrap_err().kind, Kind::Shape);
        let up: String = wrap(r#"{"op": "data", "file": "F", "path": "A/../B", "to": 1}"#);
        assert_eq!(parse(&up).unwrap_err().kind, Kind::Shape);
        let none: String = wrap(r#"{"op": "data", "file": "F", "path": "A/B"}"#);
        assert_eq!(parse(&none).unwrap_err().kind, Kind::Missing);
        let rm: String = wrap(r#"{"op": "data", "file": "F", "path": "A/B", "mode": "remove"}"#);
        assert!(parse(&rm).is_ok());
    }

    #[test]
    fn no_node_matching_is_refused_with_its_count() {
        let a: Ainb = graph_with(2);
        let e: Refusal = resolve(&a, &r_ref(G1)).unwrap_err();
        assert_eq!((e.kind, e.count), (Kind::NoMatch, Some(0)));
        assert!(e.text.contains("Simultaneous") && e.text.contains(G1) && e.text.contains('0'), "{}", e.text);
        let mut b: Ainb = graph_with(1);
        let last: usize = b.els.len() - 1;
        set_guid(&mut b, last, &[0x11; 16]);
        let wrong_class: NodeRef = NodeRef { class: "Other".to_string(), guid: hex_of(&[0x11; 16]) };
        assert_eq!(resolve(&b, &wrong_class).unwrap_err().kind, Kind::NoMatch);
    }

    fn hex_of(b: &[u8; 16]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn two_nodes_matching_is_refused_with_its_count() {
        let mut a: Ainb = graph_with(3);
        let n: usize = a.els.len();
        let g: [u8; 16] = [0x22; 16];
        set_guid(&mut a, n - 1, &g);
        set_guid(&mut a, n - 2, &g);
        set_guid(&mut a, n - 3, &[0x33; 16]);
        let e: Refusal = resolve(&a, &r_ref(&hex_of(&g))).unwrap_err();
        assert_eq!((e.kind, e.count), (Kind::ManyMatch, Some(2)));
        assert!(e.text.contains("Simultaneous") && e.text.contains(&hex_of(&g)) && e.text.contains('2'), "{}", e.text);
        assert_eq!(resolve(&a, &r_ref(&hex_of(&[0x33; 16]))).unwrap(), n - 3);
    }

    #[test]
    fn exactly_one_matching_node_is_found_by_class_and_guid_together() {
        let mut a: Ainb = graph_with(2);
        let n: usize = a.els.len();
        let g: [u8; 16] = [0x44; 16];
        set_guid(&mut a, n - 1, &g);
        let other: usize = node(&mut a, "Selector", 0, &[]);
        set_guid(&mut a, other, &g);
        assert_eq!(resolve(&a, &r_ref(&hex_of(&g))).unwrap(), n - 1);
        let sel: NodeRef = NodeRef { class: "Selector".to_string(), guid: hex_of(&g) };
        assert_eq!(resolve(&a, &sel).unwrap(), other);
        assert_eq!(G2.len(), 32);
    }

    #[test]
    fn a_refusal_is_data_the_page_can_show() {
        let n: String = node_json("Simultaneous", G1);
        let t: String = wrap(&link(&n, "\"a\"", "action:BasicAttack"));
        let e: Refusal = refused(&t);
        let j: J = e.json();
        assert_eq!(j.get("kind").and_then(J::as_str), Some("id_unknown"));
        assert_eq!(j.get("change").and_then(J::as_i64), Some(0));
        assert_eq!(j.get("card").and_then(J::as_str), Some("a"));
        assert_eq!(j.get("exit").and_then(J::as_str), Some("+"));
        assert_eq!(j.get("count"), Some(&J::Null));
        assert!(j.get("text").and_then(J::as_str).is_some());
        assert!(e.to_string().starts_with("change 0: "));
    }

    #[test]
    fn every_kind_has_its_own_name() {
        let all: [Kind; 30] = [
            Kind::NoExit,
            Kind::ManyExit,
            Kind::BadExit,
            Kind::NoInput,
            Kind::BadValue,
            Kind::BadRemove,
            Kind::NoParent,
            Kind::ManyParents,
            Kind::BadTarget,
            Kind::OpenExit,
            Kind::Loop,
            Kind::Looping,
            Kind::DataFile,
            Kind::DataPath,
            Kind::DataType,
            Kind::Base,
            Kind::Json,
            Kind::Format,
            Kind::Change,
            Kind::Key,
            Kind::Missing,
            Kind::Shape,
            Kind::NotBuilt,
            Kind::Graph,
            Kind::IdTwice,
            Kind::IdBeforeAdd,
            Kind::IdUnknown,
            Kind::IdOtherGraph,
            Kind::NoMatch,
            Kind::ManyMatch,
        ];
        let mut names: Vec<&str> = all.iter().map(|k| k.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
    }

    #[test]
    fn a_module_class_with_dots_is_read_and_a_bad_class_is_refused() {
        for c in ["Common.ExecuteStopAndPlayAS.module", "Bokoblin.action.turn.module", "Simultaneous"] {
            let t: String = wrap(&link(&node_json(c, G1), "\"end\"", "action:BasicAttack"));
            let r: Recipe = parse(&t).unwrap();
            check(&r).unwrap();
            assert!(matches!(&r.changes[0], Change::Link { from: Source::Card(Card::Node(n)), .. } if n.class == c), "{c}");
            assert_eq!(parse(&write(&r)).unwrap(), r);
        }
        for c in [".A", "A.", "A..B", "A B", "A-B", "A/B", "", "."] {
            let t: String = wrap(&link(&node_json(c, G1), "\"end\"", "action:BasicAttack"));
            assert_eq!(parse(&t).unwrap_err().kind, Kind::Shape, "{c:?}");
        }
        let add: String = wrap(&add("a.b", "action:BasicAttack"));
        assert_eq!(parse(&add).unwrap_err().kind, Kind::Shape);
        let schema: &str = include_str!("../../../../data/schemas/fight_recipe.schema.json");
        assert!(schema.contains(r"^[A-Za-z0-9_]+(\\.[A-Za-z0-9_]+)*$"));
    }

    #[test]
    fn an_empty_recipe_is_accepted() {
        let r: Recipe = parse(&wrap("")).unwrap();
        check(&r).unwrap();
        assert!(r.changes.is_empty());
    }

    fn wrap_v2(enemy: &str, base: &str, changes: &str) -> String {
        format!(r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": [{changes}]}}"#)
    }

    #[test]
    fn feat_format2_graphs_parse_and_round_trip() {
        let cases: [(&str, Graph, &str); 12] = [
            ("fight:LandBattle", Graph::Fight("LandBattle".to_string()), "fight:LandBattle"),
            ("actionseq:LandBattle", Graph::Fight("LandBattle".to_string()), "fight:LandBattle"),
            ("action:BasicAttack", Graph::Action("BasicAttack".to_string()), "action:BasicAttack"),
            ("action_root", Graph::ActionRoot, "action_root"),
            ("reaction:Hurt", Graph::Reaction("Hurt".to_string()), "reaction:Hurt"),
            ("brain", Graph::Brain(None), "brain"),
            ("brain:Daytime", Graph::Brain(Some("Daytime".to_string())), "brain:Daytime"),
            ("utility", Graph::Utility, "utility"),
            ("interrupt:Die", Graph::Interrupt("Die".to_string()), "interrupt:Die"),
            ("idle", Graph::Idle, "idle"),
            ("root", Graph::Root, "root"),
            ("file:AI/Enemy_Moblin_Club.root.ainb", Graph::File("AI/Enemy_Moblin_Club.root.ainb".to_string()), "file:AI/Enemy_Moblin_Club.root.ainb"),
        ];
        for (input, expected, canonical) in cases {
            let text: String = wrap_v2("Enemy_C_MoblinClub", "Enemy_Moblin_Club", &add("a", input));
            let r: Recipe = parse(&text).unwrap();
            assert_eq!(r.format, FORMAT_V2);
            match &r.changes[0] {
                Change::Add { graph, .. } => {
                    assert_eq!(*graph, expected, "{input}");
                    assert_eq!(graph.text(), canonical, "{input}");
                }
                other => panic!("unexpected {other:?}"),
            }
            let written: String = write(&r);
            let r2: Recipe = parse(&written).unwrap();
            assert_eq!(r, r2, "{input}");
            assert_eq!(write(&r2), written, "{input}");
        }
    }

    #[test]
    fn feat_format2_changes_parse_write_round_trip_and_check_cards() {
        let changes: &str = concat!(
            r#"{"op": "blackboard", "in": "brain:Daytime", "key": "StayAwake", "to": true},"#,
            r#"{"op": "blackboard", "in": "file:AI/Foo.root.ainb", "key": "Offset", "to": [1.0, 2.0, 3.0]},"#,
            r#"{"op": "action_root", "row": "Run", "prop": "Speed", "to": 1.5},"#,
            r#"{"op": "behavior", "id": "b1", "card": "slope_alignment", "values": {"max_pitch_deg": 45.0, "allow_stranding": true}},"#,
            r#"{"op": "behavior", "id": "b2", "card": "ignore_indoor_check"},"#,
            r#"{"op": "behavior", "id": "b3", "card": "stay_awake"}"#
        );
        let r: Recipe = parse(&wrap_v2("Enemy_C_MoblinClub", "Enemy_Moblin_Club", changes)).unwrap();
        assert_eq!(r.format, FORMAT_V2);
        assert_eq!(r.changes.len(), 6);
        assert!(matches!(&r.changes[0], Change::Blackboard { graph: Graph::Brain(Some(n)), key, to: J::Bool(true) } if n == "Daytime" && key == "StayAwake"));
        assert!(matches!(&r.changes[1], Change::Blackboard { graph: Graph::File(p), key, to: J::Arr(_) } if p == "AI/Foo.root.ainb" && key == "Offset"));
        assert!(matches!(&r.changes[2], Change::ActionRoot { row, prop, to: J::Num(_) } if row == "Run" && prop == "Speed"));
        assert!(matches!(&r.changes[3], Change::Behavior { id, card, values } if id == "b1" && card == "slope_alignment" && values.len() == 2));
        assert!(matches!(&r.changes[4], Change::Behavior { id, card, values } if id == "b2" && card == "ignore_indoor_check" && values.is_empty()));
        assert!(matches!(&r.changes[5], Change::Behavior { id, card, values } if id == "b3" && card == "stay_awake" && values.is_empty()));
        let w: String = write(&r);
        assert_eq!(parse(&w).unwrap(), r);
        assert_eq!(write(&parse(&w).unwrap()), w);
        for (idx, c) in r.changes.iter().enumerate() {
            let single: Recipe = Recipe {
                format: FORMAT_V2,
                enemy: r.enemy.clone(),
                base: r.base.clone(),
                changes: vec![c.clone()],
                enhanced: Vec::new(),
                multiplayer: Vec::new(),
                inherit_base_layers: true,
                layout: None,
            };
            if idx < 5 {
                check(&single).unwrap();
            } else {
                let e: Refusal = check(&single).unwrap_err();
                assert_eq!((e.kind, e.change, e.card.as_deref()), (Kind::NoCard, Some(0), Some("stay_awake")), "idx {idx}");
            }
        }
        let promoted: Recipe = Recipe {
            format: FORMAT,
            enemy: r.enemy.clone(),
            base: r.base.clone(),
            changes: vec![r.changes[0].clone()],
            enhanced: Vec::new(),
            multiplayer: Vec::new(),
            inherit_base_layers: true,
            layout: None,
        };
        assert_eq!(parse(&write(&promoted)).unwrap().format, FORMAT_V2);
    }

    #[test]
    fn feat_enhanced_card_edits_survive_reload() {
        let text: &str = r#"{"format":2,"enemy":"Enemy_C_Test","base":"Enemy_IronKnuckle_White","changes":[{"op":"behavior","id":"finish","card":"attack_chain","values":{"gap":6,"recovery":60}}],"enhanced":[{"op":"override","id":"finish","card":"attack_chain","values":{"recovery":40}}]}"#;
        let r: Recipe = parse(text).unwrap();
        assert_eq!(crate::json::parse(&write(&r)).unwrap(), crate::json::parse(text).unwrap());
        let updated: Recipe = parse(&text.replace("60", "50").replace(":6,", ":9,")).unwrap();
        let vals = |r: &Recipe| match &r.changes[0] {
            Change::Behavior { values, .. } => pairs_json(values),
            _ => panic!(),
        };
        assert_eq!(vals(&updated.effective(&[]).unwrap()), J::obj().with("gap", J::Int(9)).with("recovery", J::Int(40)));
        assert_eq!(vals(&updated.effective(&["finish"]).unwrap()), vals(&updated));
        let mut reset: Recipe = updated.clone();
        reset.enhanced.clear();
        assert_eq!(vals(&reset.effective(&[]).unwrap()).get("recovery"), Some(&J::Int(50)));
        let mut edits: Recipe = updated.clone();
        edits.enhanced = vec![J::obj().with("op", J::from("disable")).with("id", J::from("finish")).with("card", J::from("attack_chain"))];
        assert!(edits.effective(&[]).unwrap().changes.is_empty());
        edits.enhanced.push(change_json(&updated.changes[0]).with("id", J::from("extra")));
        assert!(matches!(&edits.effective(&[]).unwrap().changes[..], [Change::Behavior { id, .. }] if id == "extra"));
        edits.enhanced.extend(updated.enhanced.clone());
        assert!(parse(&write(&edits)).unwrap_err().text.contains("finish"));
        for key in ["id", "card"] {
            let mut stale: Recipe = updated.clone();
            stale.enhanced[0].put(key, J::from("missing"));
            let err: Refusal = parse(&write(&stale)).and_then(|x| x.effective(&[])).unwrap_err();
            assert!(err.text.contains("Enemy_C_Test") && err.card.is_some());
        }
    }

    #[test]
    fn feat_format2_obj_base_is_accepted_and_bad_base_refused() {
        let ok: String = wrap_v2("Enemy_C_MimicGossipStone", "Obj_GossipStone_A_01", "");
        let r: Recipe = parse(&ok).unwrap();
        assert_eq!(r.base, "Obj_GossipStone_A_01");
        assert_eq!(parse(&write(&r)).unwrap(), r);
        let bad: String = wrap_v2("Enemy_C_MimicGossipStone", "Npc_Kokiri", "");
        assert_eq!(parse(&bad).unwrap_err().kind, Kind::Shape);
    }

    #[test]
    fn feat_format2_invalid_file_graph_paths_are_refused() {
        let bad_paths: [&str; 9] = [
            "file:../AI/Foo.ainb",
            "file:AI/../Foo.ainb",
            "file:/AI/Foo.ainb",
            "file:AI/Foo.bgyml",
            "file:AI/Foo",
            "file:.ainb",
            "file:AI/.ainb",
            "file:AI/Foo Bar.ainb",
            "file:AI//Foo.ainb",
        ];
        for g in bad_paths {
            let e: Refusal = parse(&wrap_v2("Enemy_C_MoblinClub", "Enemy_Moblin_Club", &add("a", g))).unwrap_err();
            assert_eq!((e.kind, e.change), (Kind::Graph, Some(0)), "{g}");
        }
        let bad_ops: [&str; 6] = [
            r#"{"op": "blackboard", "in": "brain", "key": "K", "to": 1, "extra": 1}"#,
            r#"{"op": "blackboard", "in": "brain", "key": "K", "to": null}"#,
            r#"{"op": "action_root", "row": "Run", "prop": "Speed", "to": 1, "extra": 1}"#,
            r#"{"op": "action_root", "row": "Run", "prop": "Speed", "to": null}"#,
            r#"{"op": "behavior", "id": "b1", "card": "c", "extra": 1}"#,
            r#"{"op": "behavior", "id": "start", "card": "c"}"#,
        ];
        let expected: [Kind; 6] = [Kind::Key, Kind::Shape, Kind::Key, Kind::Shape, Kind::Key, Kind::Shape];
        for (body, kind) in bad_ops.iter().zip(expected.iter()) {
            let e: Refusal = parse(&wrap_v2("Enemy_C_MoblinClub", "Enemy_Moblin_Club", body)).unwrap_err();
            assert_eq!((e.kind, e.change), (*kind, Some(0)), "{body}");
        }
    }

    #[test]
    fn bug_write_promotes_v2_graphs_and_data_files_to_format_2() {
        let make = |c: Change| -> Recipe {
            Recipe { format: FORMAT, enemy: "Enemy_C_MoblinClub".to_string(), base: "Enemy_Moblin_Club".to_string(), changes: vec![c], enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None }
        };
        let v1_cases: Vec<Change> = vec![
            Change::Add { graph: Graph::Fight("LandBattle".to_string()), id: "a".to_string(), card: "wait_frames".to_string(), values: Vec::new() },
            Change::Add { graph: Graph::Action("BasicAttack".to_string()), id: "a".to_string(), card: "turn_while".to_string(), values: Vec::new() },
            Change::Data { file: "PerceptionReceiverParam".to_string(), path: "SightParam/DiscoverHorizontalRange".to_string(), mode: Mode::Set, to: Some(J::Num(10.0)) },
        ];
        for c in v1_cases {
            let out: Recipe = parse(&write(&make(c.clone()))).unwrap();
            assert_eq!(out.format, FORMAT, "{c:?}");
        }
        let v2_cases: Vec<Change> = vec![
            Change::Add { graph: Graph::Brain(None), id: "a".to_string(), card: "wait_frames".to_string(), values: Vec::new() },
            Change::Add { graph: Graph::Idle, id: "a".to_string(), card: "wait_frames".to_string(), values: Vec::new() },
            Change::Add { graph: Graph::Fight("Wait".to_string()), id: "a".to_string(), card: "wait_frames".to_string(), values: Vec::new() },
            Change::Add { graph: Graph::Reaction("Hurt".to_string()), id: "a".to_string(), card: "wait_frames".to_string(), values: Vec::new() },
            Change::Data { file: "EnemyCommonParam".to_string(), path: "IsReturnToHomePosition".to_string(), mode: Mode::Set, to: Some(J::Bool(false)) },
        ];
        for c in v2_cases {
            let out: Recipe = parse(&write(&make(c.clone()))).unwrap();
            assert_eq!(out.format, FORMAT_V2, "{c:?}");
            check(&out).unwrap();
        }
    }

    #[test]
    fn bug_duplicate_behavior_id_is_refused() {
        let dup: String = wrap_v2(
            "Enemy_C_MoblinClub",
            "Enemy_Moblin_Club",
            concat!(
                r#"{"op": "behavior", "id": "b1", "card": "ignore_indoor_check"},"#,
                r#"{"op": "behavior", "id": "b1", "card": "slope_alignment"}"#
            ),
        );
        let e: Refusal = refused(&dup);
        assert_eq!((e.kind, e.change, e.card.as_deref()), (Kind::IdTwice, Some(1), Some("b1")));
    }

    #[test]
    fn feat_in_place_vanilla_recipe_parses_in_format2_and_refuses_mismatch() {
        let ok: String = wrap_v2("Enemy_IronKnuckle_White", "Enemy_IronKnuckle_White", "");
        let r: Recipe = parse(&ok).unwrap();
        assert_eq!(r.enemy, "Enemy_IronKnuckle_White");
        assert_eq!(r.base, "Enemy_IronKnuckle_White");
        assert!(r.inherit_base_layers);
        let w: String = write(&r);
        assert!(!w.contains("inherit_base_layers"));
        assert!(!w.contains("multiplayer"));
        assert_eq!(parse(&w).unwrap(), r);
        let mismatch: String = wrap_v2("Enemy_IronKnuckle_White", "Enemy_Moblin_Club", "");
        assert_eq!(parse(&mismatch).unwrap_err().kind, Kind::Shape);
        let custom_self: String = wrap_v2("Enemy_C_KnuckleWhite", "Enemy_C_KnuckleWhite", "");
        assert_eq!(parse(&custom_self).unwrap_err().kind, Kind::Shape);
    }

    #[test]
    fn feat_three_layer_resolution_and_base_auto_inheritance() {
        let base_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [],"#,
            r#""enhanced": [{"op": "behavior", "id": "chain", "card": "attack_chain", "values": {"gap": 6, "recovery": 48}},"#,
            r#"{"op": "behavior", "id": "base_indoor", "card": "ignore_indoor_check", "values": {"enabled": true}}],"#,
            r#""multiplayer": [{"op": "override", "id": "chain", "card": "attack_chain", "values": {"recovery": 30}},"#,
            r#"{"op": "data", "file": "EnemyCommonParam", "path": "IsReturnToHomePosition", "to": false}]}"#
        );
        let clone_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White","#,
            r#""changes": [{"op": "behavior", "id": "wake", "card": "knight_wake", "values": {"radius": 9.0}}],"#,
            r#""enhanced": [{"op": "override", "id": "chain", "card": "attack_chain", "values": {"gap": 10}},"#,
            r#"{"op": "disable", "id": "base_indoor", "card": "ignore_indoor_check"}],"#,
            r#""multiplayer": [{"op": "override", "id": "wake", "card": "knight_wake", "values": {"radius": 14.0}}]}"#
        );
        let base_rec: Recipe = parse(base_text).unwrap();
        let clone_rec: Recipe = parse(clone_text).unwrap();
        let mut layers: Layers = Layers { enhanced: true, multiplayer: true, bases: BM::new(), overlays: BM::new(), overlay_files: BM::new(), cards: None };
        layers.bases.insert(base_rec.enemy.clone(), base_rec.clone());
        let resolved: Recipe = layers.resolve(&clone_rec).unwrap();
        assert!(resolved.enhanced.is_empty());
        assert!(resolved.multiplayer.is_empty());
        assert!(!resolved.changes.iter().any(|c| matches!(c, Change::Behavior { id, .. } if id == "base_indoor")));
        let wake_r: Option<&J> = resolved.changes.iter().find_map(|c| match c {
            Change::Behavior { id, values, .. } if id == "wake" => values.iter().find(|(k, _)| k == "radius").map(|(_, v)| v),
            _ => None,
        });
        assert_eq!(wake_r, Some(&J::Num(14.0)));
        let chain_vals: J = resolved.changes.iter().find_map(|c| match c {
            Change::Behavior { id, values, .. } if id == "chain" => Some(pairs_json(values)),
            _ => None,
        }).unwrap();
        assert_eq!(chain_vals.get("gap"), Some(&J::Int(10)));
        assert_eq!(chain_vals.get("recovery"), Some(&J::Int(30)));
        assert!(resolved.changes.iter().any(|c| matches!(c, Change::Data { file, path, .. } if file == "EnemyCommonParam" && path == "IsReturnToHomePosition")));

        let no_mp: Recipe = clone_rec.resolve_layers(Some(&base_rec), true, false, &[]).unwrap();
        let no_mp_chain: J = no_mp.changes.iter().find_map(|c| match c {
            Change::Behavior { id, values, .. } if id == "chain" => Some(pairs_json(values)),
            _ => None,
        }).unwrap();
        assert_eq!(no_mp_chain.get("recovery"), Some(&J::Int(48)));
        assert!(!no_mp.changes.iter().any(|c| matches!(c, Change::Data { .. })));

        let off: Recipe = clone_rec.resolve_layers(Some(&base_rec), false, false, &[]).unwrap();
        assert_eq!(off.changes, clone_rec.changes);
    }

    #[test]
    fn bug_an_inherited_edit_the_clone_already_makes_is_taken_once_and_a_different_one_is_refused() {
        let with = |frames: u32| -> (Recipe, Recipe) {
            let edit = |f: u32| -> String { format!(r#"{{"op": "add", "in": "action:BasicAttack", "id": "a1", "card": "wait_frames", "values": {{"frames": {f}}}}}"#) };
            let hook: &str = r#"{"op": "link", "in": "action:BasicAttack", "from": "start", "to": "a1"}"#;
            let base: String = format!(
                r#"{{"format": 2, "enemy": "Enemy_Moblin_Club", "base": "Enemy_Moblin_Club", "changes": [], "enhanced": [{}, {hook}, {{"op": "data", "file": "AttackParam", "path": "BaseAttackPower", "to": 12}}]}}"#,
                edit(frames)
            );
            (parse(&base).unwrap(), parse(&wrap_v2("Enemy_C_MoblinClub", "Enemy_Moblin_Club", &format!("{}, {hook}", edit(5)))).unwrap())
        };
        let (base, clone): (Recipe, Recipe) = with(5);
        let r: Recipe = clone.resolve_layers(Some(&base), true, false, &[]).unwrap();
        assert_eq!(r.changes.len(), 3);
        assert_eq!(r.changes[..2], clone.changes[..]);
        assert!(matches!(&r.changes[2], Change::Data { file, .. } if file == "AttackParam"));
        let (other, clone): (Recipe, Recipe) = with(6);
        assert_eq!(clone.resolve_layers(Some(&other), true, false, &[]).unwrap_err().kind, Kind::IdTwice);
    }

    #[test]
    fn feat_inherit_base_layers_false_skips_base_and_round_trips() {
        let base_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [],"#,
            r#""enhanced": [{"op": "behavior", "id": "base_indoor", "card": "ignore_indoor_check", "values": {"enabled": true}}]}"#
        );
        let clone_text: &str = concat!(
            r#"{"format": 2, "enemy": "Enemy_C_KnuckleWhite", "base": "Enemy_IronKnuckle_White","#,
            r#""inherit_base_layers": false,"#,
            r#""changes": [{"op": "behavior", "id": "wake", "card": "knight_wake", "values": {"radius": 9.0}}],"#,
            r#""enhanced": [{"op": "override", "id": "wake", "card": "knight_wake", "values": {"radius": 12.0}}]}"#
        );
        let base_rec: Recipe = parse(base_text).unwrap();
        let clone_rec: Recipe = parse(clone_text).unwrap();
        assert!(!clone_rec.inherit_base_layers);
        let w: String = write(&clone_rec);
        assert!(w.contains("\"inherit_base_layers\": false"));
        assert_eq!(parse(&w).unwrap(), clone_rec);
        let resolved: Recipe = clone_rec.resolve_layers(Some(&base_rec), true, true, &[]).unwrap();
        assert_eq!(resolved.changes.len(), 1);
        assert!(matches!(&resolved.changes[0], Change::Behavior { id, .. } if id == "wake"));
    }

    #[test]
    fn feat_low_level_ops_are_accepted_in_enhanced_and_multiplayer_layers() {
        let n: String = node_json("Simultaneous", G1);
        let text: String = format!(
            concat!(
                r#"{{"format": 2, "enemy": "Enemy_C_MoblinClub", "base": "Enemy_Moblin_Club", "changes": [],"#,
                r#""enhanced": ["#,
                r#"{{"op": "add", "in": "action:BasicAttack", "id": "a1", "card": "wait_frames", "values": {{"frames": 5}}}},"#,
                r#"{{"op": "link", "in": "action:BasicAttack", "from": "start", "to": "a1"}},"#,
                r#"{{"op": "set", "in": "action:BasicAttack", "node": "a1", "value": "Frames", "to": 8}},"#,
                r#"{{"op": "feed", "in": "action:BasicAttack", "node": "a1", "value": "X", "source": {n}, "source_value": "Y"}},"#,
                r#"{{"op": "remove", "in": "action:BasicAttack", "node": {n}}},"#,
                r#"{{"op": "data", "file": "EnemyCommonParam", "path": "IsReturnToHomePosition", "to": false}},"#,
                r#"{{"op": "blackboard", "in": "brain", "key": "StayAwake", "to": true}},"#,
                r#"{{"op": "action_root", "row": "Run", "prop": "Speed", "to": 1.25}}"#,
                r#"],"#,
                r#""multiplayer": ["#,
                r#"{{"op": "blackboard", "in": "brain", "key": "MpFlag", "to": true}}"#,
                r#"]}}"#
            ),
            n = n
        );
        let r: Recipe = parse(&text).unwrap();
        let resolved: Recipe = r.resolve_layers(None, true, true, &[]).unwrap();
        assert_eq!(resolved.changes.len(), 9);
        assert!(matches!(&resolved.changes[0], Change::Add { id, .. } if id == "a1"));
        assert!(matches!(&resolved.changes[7], Change::ActionRoot { row, .. } if row == "Run"));
        assert!(matches!(&resolved.changes[8], Change::Blackboard { key, .. } if key == "MpFlag"));
    }

    #[test]
    fn feat_string_list_values_parse_write_round_trip_and_reject_mixed_arrays() {
        let ok: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [{"op": "behavior", "id": "c1", "card": "attack_chain", "values": {"trigger": "BasicAttack", "steps": ["BasicAttack", "LargeAttack"], "gap": 6, "recovery": 36}}]}"#;
        let r: Recipe = parse(ok).unwrap();
        check(&r).unwrap();
        let w: String = write(&r);
        assert_eq!(parse(&w).unwrap(), r);
        let mixed: &str = r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [{"op": "behavior", "id": "c1", "card": "attack_chain", "values": {"steps": ["BasicAttack", 2]}}]}"#;
        assert_eq!(parse(mixed).unwrap_err().kind, Kind::Shape);
    }

    #[test]
    fn feat_validate_multiplayer_against_optional_schema() {
        let schema: &str = r#"{
            "type": "object",
            "required": ["op", "id", "card"],
            "properties": {
                "op": { "enum": ["behavior", "override", "disable"] },
                "id": { "type": "string", "minLength": 1 },
                "card": { "enum": ["attack_chain", "gamedata_int_gte"] },
                "values": { "type": "object" }
            },
            "additionalProperties": false
        }"#;
        let ok_rec: Recipe = parse(concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [],"#,
            r#""multiplayer": [{"op": "behavior", "id": "mp_gate", "card": "gamedata_int_gte", "values": {"flag": "Squadala_FightPlayerCount", "value": 2}}]}"#
        ))
        .unwrap();
        assert!(validate_multiplayer(&ok_rec, schema).is_ok());
        let bad_rec: Recipe = parse(concat!(
            r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": [],"#,
            r#""multiplayer": [{"op": "behavior", "id": "mp_elem", "card": "attack_element", "values": {"element": "fire"}}]}"#
        ))
        .unwrap();
        let errs: Vec<String> = validate_multiplayer(&bad_rec, schema).unwrap_err();
        assert!(!errs.is_empty());
        assert!(errs[0].contains("multiplayer[0]"), "{errs:?}");
        let empty_rec: Recipe = parse(r#"{"format": 2, "enemy": "Enemy_IronKnuckle_White", "base": "Enemy_IronKnuckle_White", "changes": []}"#).unwrap();
        assert!(validate_multiplayer(&empty_rec, schema).is_ok());
    }
}
