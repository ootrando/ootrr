use super::read::{fail, field, keys, list, opt_pairs, opt_text, pairs, small, strings, text};
use crate::ainb::Ainb;
use crate::error::Res;
use crate::json::{self as jn, Json as J};

const FILE: &str = "data/enemy_fight_names.json";
const TEXT: &str = include_str!("../../../../../data/enemy_fight_names.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sure {
    Read,
    Seen,
    Guess,
}

impl Sure {
    pub fn parse(s: &str) -> Option<Sure> {
        match s {
            "read" => Some(Sure::Read),
            "seen" => Some(Sure::Seen),
            "guess" => Some(Sure::Guess),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Fight,
    Reaction,
    System,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub key: String,
    pub name: String,
    pub says: Option<String>,
    pub verb: Option<u32>,
    pub verb_sure: Option<Sure>,
    pub group: Group,
    pub sure: Sure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub key: String,
    pub name: String,
    pub unit: String,
    pub sure: Sure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub key: String,
    pub name: String,
    pub says: String,
    pub node: String,
    pub reads: String,
    pub classes: Vec<String>,
    pub exits: Vec<(String, String)>,
    pub values: Vec<Value>,
    pub sure: Sure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub class: String,
    pub name: String,
    pub says: String,
    pub values: Vec<Value>,
    pub sure: Sure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enemy {
    pub key: String,
    pub name: String,
    pub actions: Vec<(String, String, Option<String>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    pub actions: Vec<Action>,
    pub groups: Vec<(String, String)>,
    pub action_calls: Vec<String>,
    pub questions: Vec<Question>,
    pub steps: Vec<Step>,
    pub animations: Vec<(String, String)>,
    pub enemies: Vec<Enemy>,
    pub unnamed_classes: Vec<String>,
    pub unnamed_verbs: Vec<u32>,
}

pub fn node_class(a: &Ainb, i: usize) -> String {
    match a.el_type(i) {
        0 => a.el_name(i).to_string(),
        2 => "Sequential".to_string(),
        3 => "Simultaneous".to_string(),
        7 => "BoolSelector".to_string(),
        t => format!("type:{t}"),
    }
}

fn sure_of(v: &J, at: &str) -> Res<Sure> {
    let s: String = text(v, "sure", at)?;
    match Sure::parse(&s) {
        Some(x) => Ok(x),
        None => fail(at, format!("sure {s} is not read, seen or guess")),
    }
}

fn values_of(v: &J, at: &str) -> Res<Vec<Value>> {
    let mut out: Vec<Value> = Vec::new();
    for (k, x) in opt_pairs(v, "values", at)? {
        let w: String = format!("{at}, value {k}");
        keys(x, &["name", "unit", "sure"], &w)?;
        let unit: String = match field(x, "unit", &w)?.as_str() {
            Some(u) => u.to_string(),
            None => return fail(&w, "unit must be a string"),
        };
        out.push(Value { key: k.clone(), name: text(x, "name", &w)?, unit, sure: sure_of(x, &w)? });
    }
    Ok(out)
}

fn action_of(k: &str, v: &J) -> Res<Action> {
    let at: String = format!("{FILE}: action {k}");
    keys(v, &["name", "says", "verb", "verb_sure", "group", "sure"], &at)?;
    let group: Group = match text(v, "group", &at)?.as_str() {
        "fight" => Group::Fight,
        "reaction" => Group::Reaction,
        "system" => Group::System,
        g => return fail(&at, format!("group {g} is not fight, reaction or system")),
    };
    let verb: Option<u32> = if v.get("verb").is_some() { Some(small(v, "verb", &at)?) } else { None };
    let verb_sure: Option<Sure> = match (verb, opt_text(v, "verb_sure", &at)?) {
        (None, None) => None,
        (Some(_), Some(s)) => match Sure::parse(&s) {
            Some(x) if x != Sure::Seen => Some(x),
            _ => return fail(&at, format!("verb_sure {s} is not read or guess")),
        },
        _ => return fail(&at, "verb and verb_sure go together"),
    };
    Ok(Action { key: k.to_string(), name: text(v, "name", &at)?, says: opt_text(v, "says", &at)?, verb, verb_sure, group, sure: sure_of(v, &at)? })
}

fn question_of(k: &str, v: &J) -> Res<Question> {
    let at: String = format!("{FILE}: question {k}");
    keys(v, &["name", "says", "node", "reads", "classes", "exits", "values", "sure"], &at)?;
    let mut exits: Vec<(String, String)> = Vec::new();
    for (e, m) in pairs(v, "exits", &at)? {
        match m.as_str() {
            Some(s) if !s.is_empty() => exits.push((e.clone(), s.to_string())),
            _ => return fail(&at, format!("exit {e} needs a meaning")),
        }
    }
    let classes: Vec<String> = strings(v, "classes", &at)?;
    if classes.is_empty() {
        return fail(&at, "classes is empty");
    }
    Ok(Question {
        key: k.to_string(),
        name: text(v, "name", &at)?,
        says: text(v, "says", &at)?,
        node: text(v, "node", &at)?,
        reads: text(v, "reads", &at)?,
        classes,
        exits,
        values: values_of(v, &at)?,
        sure: sure_of(v, &at)?,
    })
}

fn step_of(k: &str, v: &J) -> Res<Step> {
    let at: String = format!("{FILE}: step {k}");
    keys(v, &["name", "says", "values", "sure"], &at)?;
    Ok(Step { class: k.to_string(), name: text(v, "name", &at)?, says: text(v, "says", &at)?, values: values_of(v, &at)?, sure: sure_of(v, &at)? })
}

fn enemy_of(k: &str, v: &J) -> Res<Enemy> {
    let at: String = format!("{FILE}: enemy {k}");
    keys(v, &["name", "actions"], &at)?;
    let mut actions: Vec<(String, String, Option<String>)> = Vec::new();
    for (a, x) in pairs(v, "actions", &at)? {
        let w: String = format!("{at}, action {a}");
        keys(x, &["name", "says"], &w)?;
        actions.push((a.clone(), text(x, "name", &w)?, opt_text(x, "says", &w)?));
    }
    Ok(Enemy { key: k.to_string(), name: text(v, "name", &at)?, actions })
}

fn texts(v: &J, k: &str) -> Res<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (a, x) in pairs(v, k, FILE)? {
        match x.as_str() {
            Some(s) if !s.is_empty() => out.push((a.clone(), s.to_string())),
            _ => return fail(FILE, format!("{k} {a} must be a non-empty string")),
        }
    }
    Ok(out)
}

impl Names {
    pub fn load() -> Res<Names> {
        Names::parse(TEXT)
    }

    pub fn parse(src: &str) -> Res<Names> {
        let v: J = jn::parse(src)?;
        keys(&v, &["format", "_about", "_unnamed", "actions", "action_groups", "action_calls", "questions", "steps", "animations", "enemies", "unnamed"], FILE)?;
        if field(&v, "format", FILE)?.as_i64() != Some(1) {
            return fail(FILE, "format must be 1");
        }
        let mut actions: Vec<Action> = Vec::new();
        for (k, x) in pairs(&v, "actions", FILE)? {
            actions.push(action_of(k, x)?);
        }
        let mut questions: Vec<Question> = Vec::new();
        for (k, x) in pairs(&v, "questions", FILE)? {
            questions.push(question_of(k, x)?);
        }
        let mut steps: Vec<Step> = Vec::new();
        for (k, x) in pairs(&v, "steps", FILE)? {
            steps.push(step_of(k, x)?);
        }
        let mut enemies: Vec<Enemy> = Vec::new();
        for (k, x) in pairs(&v, "enemies", FILE)? {
            enemies.push(enemy_of(k, x)?);
        }
        let un: &J = field(&v, "unnamed", FILE)?;
        keys(un, &["classes", "verbs"], FILE)?;
        let mut unnamed_verbs: Vec<u32> = Vec::new();
        for x in list(un, "verbs", FILE)? {
            match x {
                J::Int(n) if u32::try_from(*n).is_ok() => unnamed_verbs.push(*n as u32),
                _ => return fail(FILE, "unnamed verbs must be whole numbers"),
            }
        }
        let n: Names = Names {
            actions,
            groups: texts(&v, "action_groups")?,
            action_calls: strings(&v, "action_calls", FILE)?,
            questions,
            steps,
            animations: texts(&v, "animations")?,
            enemies,
            unnamed_classes: strings(un, "classes", FILE)?,
            unnamed_verbs,
        };
        n.check()?;
        Ok(n)
    }

    fn check(&self) -> Res<()> {
        for (i, a) in self.actions.iter().enumerate() {
            if let Some(v) = a.verb
                && self.actions[..i].iter().any(|b| b.verb == Some(v))
            {
                return fail(FILE, format!("verb {v} is on two actions"));
            }
            let g: &str = match a.group {
                Group::Fight => "fight",
                Group::Reaction => "reaction",
                Group::System => "system",
            };
            if !self.groups.iter().any(|x| x.0 == g) {
                return fail(FILE, format!("action {} is in a group action_groups does not describe", a.key));
            }
        }
        for c in &self.unnamed_classes {
            if self.is_named(c) {
                return fail(FILE, format!("class {c} is both named and listed as unnamed"));
            }
        }
        for v in &self.unnamed_verbs {
            if self.action_for_verb(*v).is_some() {
                return fail(FILE, format!("verb {v} is both named and listed as unnamed"));
            }
        }
        Ok(())
    }

    pub fn action(&self, key: &str) -> Option<&Action> {
        self.actions.iter().find(|a| a.key == key)
    }

    pub fn action_for_verb(&self, verb: u32) -> Option<&Action> {
        self.actions.iter().find(|a| a.verb == Some(verb))
    }

    pub fn questions_for(&self, class: &str) -> Vec<&Question> {
        self.questions.iter().filter(|q| q.classes.iter().any(|c| c == class)).collect()
    }

    pub fn step(&self, class: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.class == class)
    }

    pub fn is_action_call(&self, class: &str) -> bool {
        self.action_calls.iter().any(|c| c == class)
    }

    pub fn is_named(&self, class: &str) -> bool {
        self.is_action_call(class) || self.step(class).is_some() || !self.questions_for(class).is_empty()
    }

    pub fn is_unnamed(&self, class: &str) -> bool {
        self.unnamed_classes.iter().any(|c| c == class)
    }

    pub fn animation(&self, key: &str) -> Option<&str> {
        self.animations.iter().find(|a| a.0 == key).map(|a| a.1.as_str())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as Set;

    use super::super::game;
    use super::*;

    const CLUB: &str = "Actor/Enemy_Moblin_Club";
    const GRAPHS: [&str; 2] = ["AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb", "AI/MoblinClub.action.basicattack.module.ainb"];

    fn names() -> Names {
        Names::load().unwrap()
    }

    fn missing(n: &Names, seen: &Set<String>) -> Vec<String> {
        seen.iter().filter(|c| !n.is_named(c) && !n.is_unnamed(c)).cloned().collect()
    }

    fn refused(from: &str, to: &str) -> String {
        let bad: String = TEXT.replacen(from, to, 1);
        assert_ne!(bad, TEXT, "{from} is not in the file");
        Names::parse(&bad).unwrap_err().to_string()
    }

    #[test]
    fn the_users_names_are_all_there_unchanged() {
        let n: Names = names();
        assert_eq!((n.actions.len(), n.questions.len(), n.steps.len(), n.animations.len()), (24, 5, 8, 6));
        let got: Vec<(&str, &str)> = n.questions.iter().map(|q| (q.key.as_str(), q.name.as_str())).collect();
        let want: Vec<(&str, &str)> = vec![("in_front", "Is Link in front?"), ("may_attack", "Can attack?"), ("attack_worked", "Is Link downed?"), ("aim_side", "Which side is Link on?"), ("club_lands", "Attack Apex")];
        assert_eq!(got, want);
        assert_eq!(n.action("Turn").unwrap().name, "Turn to Link");
        assert_eq!(n.action("Run").unwrap().says.as_deref(), Some("Sprint toward Link until within stop distance"));
        assert_eq!(n.action("Wait").unwrap().name, "Stand still");
        assert_eq!(n.action("WalkBackwards").unwrap().name, "Back away");
        assert_eq!(n.step("ExecutePhysicsSetForwardDir").unwrap().name, "Turn while doing this");
        assert_eq!(n.step("Simultaneous").unwrap().name, "At the same time");
        assert_eq!(n.animation("DictionaryPose"), Some("Statue Pose"));
        assert_eq!(n.questions_for("QueryASGetTriggerEventObjThrow")[0].says, "The moment is set by the animation");
        assert_eq!(n.enemies[0].actions[0].1, "Swing the club");
    }

    #[test]
    fn the_verbs_are_the_six_read_and_the_two_guessed() {
        let n: Names = names();
        let verbs: Vec<(String, u32, Option<Sure>)> = n.actions.iter().filter_map(|a| a.verb.map(|v| (a.key.clone(), v, a.verb_sure))).collect();
        let want: Vec<(String, u32, Option<Sure>)> = vec![
            ("BasicAttack".to_string(), 112, Some(Sure::Read)),
            ("Turn".to_string(), 22, Some(Sure::Read)),
            ("Run".to_string(), 4, Some(Sure::Read)),
            ("Walk".to_string(), 1, Some(Sure::Read)),
            ("WalkBackwards".to_string(), 2, Some(Sure::Guess)),
            ("Strafe".to_string(), 3, Some(Sure::Read)),
            ("Search".to_string(), 73, Some(Sure::Guess)),
            ("Wait".to_string(), 40, Some(Sure::Read)),
        ];
        assert_eq!(verbs, want);
    }

    #[test]
    fn a_file_with_a_wrong_part_is_refused() {
        let e: String = refused("\"verb\": 22,", "\"verb\": 112,");
        assert!(e.contains("verb 112 is on two actions"), "{e}");
        let e: String = refused("\"verb_sure\": \"read\",", "");
        assert!(e.contains("verb and verb_sure go together"), "{e}");
        let e: String = refused("\"QueryBSAGetActionVerbArgs\",", "\"QueryBSAGetActionVerbArgs\", \"Simultaneous\",");
        assert!(e.contains("class Simultaneous is both named and listed as unnamed"), "{e}");
        let e: String = refused("\"verbs\": []", "\"verbs\": [112]");
        assert!(e.contains("verb 112 is both named and listed as unnamed"), "{e}");
        let e: String = refused("\"group\": \"system\"", "\"group\": \"other\"");
        assert!(e.contains("group other"), "{e}");
        let e: String = refused("\"sure\": \"seen\"", "\"sure\": \"sure\"");
        assert!(e.contains("sure sure"), "{e}");
    }

    #[test]
    fn every_class_and_verb_of_the_club_moblins_two_graphs_is_named_or_listed_as_unnamed() {
        let Some(mut g) = game::open() else {
            return;
        };
        let n: Names = names();
        let mut seen: Set<String> = Set::new();
        let mut verbs: Set<i32> = Set::new();
        let mut nodes: usize = 0;
        for graph in GRAPHS {
            let a: Ainb = g.graph(CLUB, graph);
            nodes += a.els.len();
            for i in 0..a.els.len() {
                let c: String = node_class(&a, i);
                if n.is_action_call(&c) {
                    verbs.insert(a.in_s32(i, "ActionVerb").unwrap());
                }
                seen.insert(c);
            }
        }
        println!("{nodes} nodes, {} classes, verbs {verbs:?}", seen.len());
        assert_eq!(nodes, 12 + 90);
        assert_eq!(missing(&n, &seen), Vec::<String>::new());
        assert_eq!(verbs.iter().copied().collect::<Vec<i32>>(), [40, 73, 112]);
        for v in &verbs {
            let v: u32 = *v as u32;
            assert!(n.action_for_verb(v).is_some() || n.unnamed_verbs.contains(&v), "verb {v}");
        }
        let stale: Vec<&String> = n.unnamed_classes.iter().filter(|c| !seen.contains(*c)).collect();
        assert!(stale.is_empty(), "unnamed classes the two graphs do not use: {stale:?}");
        let mut worse: Names = n.clone();
        let dropped: String = worse.unnamed_classes.pop().unwrap();
        assert_eq!(missing(&worse, &seen), [dropped]);
        let mut noverb: Names = n.clone();
        noverb.actions.retain(|a| a.verb != Some(73));
        assert!(noverb.action_for_verb(73).is_none() && !noverb.unnamed_verbs.contains(&73));
    }
}
