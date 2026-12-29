use crate::medal_gate::Goal;

pub const PREFIX: &str = "OOTRR_Event_";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ev {
    pub key: &'static str,
    pub title: &'static str,
    pub after: &'static str,
    pub goal: Goal,
}

pub fn plan(p: &crate::slice::support::Plan) -> Vec<Ev> {
    let mut v: Vec<Ev> = Vec::new();
    if let Some(g) = p.lacs.filter(|g| g.n() > 0 && !g.is_triforce()) {
        v.push(Ev { key: "Lacs", title: "Ganon's Key", after: "Visit Sheik in the Temple of Time.", goal: g });
    }
    if let Some(g) = p.rainbow.filter(|g| g.n() > 0 && !g.is_triforce()) {
        v.push(Ev { key: "Bridge", title: "Rainbow Bridge", after: "The rainbow bridge is now open.", goal: g });
    }
    v
}

impl Ev {
    pub fn id(&self) -> String {
        format!("{PREFIX}{}", self.key)
    }

    pub fn seen(&self) -> String {
        format!("OOTRREventSeen_{}", self.key)
    }

    pub fn line(&self) -> String {
        let n: u8 = self.goal.n();
        let things: &str = match (self.goal, n) {
            (Goal::Rewards(_), 1) => "Stone or Medallion",
            (Goal::Rewards(_), _) => "Stones and Medallions",
            (Goal::Medallions(_), 1) => "Medallion",
            (Goal::Medallions(_), _) => "Medallions",
            (Goal::Stones(_), 1) => "Spiritual Stone",
            (Goal::Stones(_), _) => "Spiritual Stones",
            (Goal::TriforceBridge(_) | Goal::TriforceLacs(_), 1) => "Triforce Piece",
            (Goal::TriforceBridge(_) | Goal::TriforceLacs(_), _) => "Triforce Pieces",
        };
        format!("You hold {n} {things}.\n\n{}", self.after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Value};

    #[test]
    fn an_always_open_bridge_has_no_quest_log_entry() {
        let mut s: Settings = Settings::default();
        s.set(crate::rainbow_bridge::SETTING, Value::s(crate::rainbow_bridge::OPEN)).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&s).unwrap();
        assert_eq!(p.rainbow, Some(Goal::Rewards(0)));
        assert!(!plan(&p).iter().any(|e| e.key == "Bridge"));
    }
}
