mod check;
mod parse;
mod refusal;

use crate::json::Json as J;

pub use check::{check, class_of, label_of, resolve};
pub use parse::parse;
pub use refusal::{Kind, Refusal};

pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub enemy: String,
    pub base: String,
    pub changes: Vec<Change>,
    pub layout: Option<J>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Graph {
    Fight(String),
    Action(String),
    Reaction(String),
    Brain,
    Idle,
}

impl Graph {
    pub fn text(&self) -> String {
        match self {
            Graph::Fight(n) => format!("fight:{n}"),
            Graph::Action(n) => format!("action:{n}"),
            Graph::Reaction(n) => format!("reaction:{n}"),
            Graph::Brain => "brain".to_string(),
            Graph::Idle => "idle".to_string(),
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
}

pub fn write(r: &Recipe) -> String {
    let changes: Vec<J> = r.changes.iter().map(change_json).collect();
    let mut o: J = J::obj()
        .with("format", J::Int(FORMAT as i64))
        .with("enemy", J::from(r.enemy.as_str()))
        .with("base", J::from(r.base.as_str()))
        .with("changes", J::Arr(changes));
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
        for f in ["2", "0", "\"1\"", "1.5"] {
            let e: Refusal = refused(&wrap("").replace("\"format\": 1", &format!("\"format\": {f}")));
            assert_eq!(e.kind, Kind::Format, "{f}");
        }
        let newer: String = r#"{"format": 2, "enemy": "x", "newkey": true}"#.to_string();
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
}
