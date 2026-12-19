use std::fmt;

use crate::json::Json as J;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    Json,
    Format,
    Change,
    Key,
    Missing,
    Shape,
    NotBuilt,
    Graph,
    IdTwice,
    IdBeforeAdd,
    IdUnknown,
    IdOtherGraph,
    NoMatch,
    ManyMatch,
    NoExit,
    ManyExit,
    BadExit,
    NoInput,
    BadValue,
    BadRemove,
    NoParent,
    ManyParents,
    BadTarget,
    OpenExit,
    Loop,
    Looping,
    DataFile,
    DataPath,
    DataType,
    Base,
    NoCard,
    NoClip,
    ActionRoot,
    BadSource,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Json => "json",
            Kind::Format => "format",
            Kind::Change => "change",
            Kind::Key => "key",
            Kind::Missing => "missing",
            Kind::Shape => "shape",
            Kind::NotBuilt => "not_built",
            Kind::Graph => "graph",
            Kind::IdTwice => "id_twice",
            Kind::IdBeforeAdd => "id_before_add",
            Kind::IdUnknown => "id_unknown",
            Kind::IdOtherGraph => "id_other_graph",
            Kind::NoMatch => "no_match",
            Kind::ManyMatch => "many_match",
            Kind::NoExit => "no_exit",
            Kind::ManyExit => "many_exit",
            Kind::BadExit => "bad_exit",
            Kind::NoInput => "no_input",
            Kind::BadValue => "bad_value",
            Kind::BadRemove => "bad_remove",
            Kind::NoParent => "no_parent",
            Kind::ManyParents => "many_parents",
            Kind::BadTarget => "bad_target",
            Kind::OpenExit => "open_exit",
            Kind::Loop => "loop",
            Kind::Looping => "looping_animation",
            Kind::DataFile => "data_file",
            Kind::DataPath => "data_path",
            Kind::DataType => "data_type",
            Kind::Base => "base",
            Kind::NoCard => "no_card",
            Kind::NoClip => "no_clip",
            Kind::ActionRoot => "action_root",
            Kind::BadSource => "bad_source",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub kind: Kind,
    pub change: Option<usize>,
    pub card: Option<String>,
    pub exit: Option<String>,
    pub count: Option<usize>,
    pub text: String,
}

impl Refusal {
    pub fn new(kind: Kind, text: impl Into<String>) -> Refusal {
        Refusal { kind, change: None, card: None, exit: None, count: None, text: text.into() }
    }

    pub fn at_change(mut self, i: usize) -> Refusal {
        self.change = Some(i);
        self
    }

    pub fn at_card(mut self, c: impl Into<String>) -> Refusal {
        self.card = Some(c.into());
        self
    }

    pub fn at_exit(mut self, e: impl Into<String>) -> Refusal {
        self.exit = Some(e.into());
        self
    }

    pub fn found(mut self, n: usize) -> Refusal {
        self.count = Some(n);
        self
    }

    pub fn json(&self) -> J {
        let opt = |v: Option<J>| -> J { v.unwrap_or(J::Null) };
        J::obj()
            .with("kind", J::from(self.kind.name()))
            .with("change", opt(self.change.map(|i| J::Int(i as i64))))
            .with("card", opt(self.card.as_deref().map(J::from)))
            .with("exit", opt(self.exit.as_deref().map(J::from)))
            .with("count", opt(self.count.map(|n| J::Int(n as i64))))
            .with("text", J::from(self.text.as_str()))
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.change {
            Some(i) => write!(f, "change {i}: {}", self.text),
            None => write!(f, "{}", self.text),
        }
    }
}

impl std::error::Error for Refusal {}
