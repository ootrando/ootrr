use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::fight::apply::behaviors;
use crate::fight::recipe::{is_value, is_word, parse_change, Change, Kind, Recipe, Refusal};
use crate::json::{self as jn, Json as J};

pub const FORMAT: i64 = 1;

const TOP: [&str; 4] = ["format", "card", "params", "expand"];

#[derive(Clone, Debug, PartialEq)]
pub struct CompositeCard {
    pub card: String,
    pub params: BM<String, J>,
    pub expand: Vec<J>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompositeSet {
    cards: BM<String, CompositeCard>,
}

impl CompositeCard {
    pub fn parse(text: &str) -> Result<CompositeCard, Refusal> {
        let v: J = jn::parse(text).map_err(|e| Refusal::new(Kind::Json, e.to_string()))?;
        let J::Obj(fields) = &v else {
            return Err(Refusal::new(Kind::Shape, "a composite card is a JSON object"));
        };
        for (k, _) in fields {
            if !TOP.contains(&k.as_str()) {
                return Err(Refusal::new(Kind::Key, format!("unknown key {k}")));
            }
        }
        match v.get("format") {
            Some(J::Int(n)) if *n == FORMAT => {}
            Some(other) => return Err(Refusal::new(Kind::Format, format!("format {other}: composite cards require format {FORMAT}"))),
            None => return Err(Refusal::new(Kind::Missing, "no key format")),
        }
        let card: String = match v.get("card").and_then(J::as_str) {
            Some(s) if is_word(s) && s != "start" && s != "end" => s.to_string(),
            Some(s) => return Err(Refusal::new(Kind::Shape, format!("card {s}: letters, digits and _ only"))),
            None => return Err(Refusal::new(Kind::Missing, "no key card")),
        };
        let mut params: BM<String, J> = BM::new();
        if let Some(p) = v.get("params") {
            let J::Obj(entries) = p else {
                return Err(Refusal::new(Kind::Shape, format!("composite {card}: params must be an object")).at_card(card));
            };
            for (k, val) in entries {
                if !is_word(k) || k == "id" {
                    return Err(Refusal::new(Kind::Shape, format!("composite {card}: invalid param name {k}")).at_card(card));
                }
                if !is_value(val) {
                    return Err(Refusal::new(Kind::Shape, format!("composite {card}.{k}: default must be a scalar or string list")).at_card(card));
                }
                params.insert(k.clone(), val.clone());
            }
        }
        let Some(J::Arr(raw_ops)) = v.get("expand") else {
            return Err(Refusal::new(Kind::Shape, format!("composite {card}: expand must be a list of ops")).at_card(card));
        };
        if raw_ops.is_empty() {
            return Err(Refusal::new(Kind::Shape, format!("composite {card}: expand must not be empty")).at_card(card));
        }
        for (i, op) in raw_ops.iter().enumerate() {
            if !matches!(op, J::Obj(_)) {
                return Err(Refusal::new(Kind::Shape, format!("composite {card}: expand[{i}] must be an object")).at_change(i).at_card(card));
            }
            check_placeholders(op, &card, &params)?;
        }
        Ok(CompositeCard { card, params, expand: raw_ops.clone() })
    }
}

impl CompositeSet {
    pub fn new() -> CompositeSet {
        CompositeSet { cards: BM::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&CompositeCard> {
        self.cards.get(id)
    }

    pub fn insert(&mut self, card: CompositeCard) -> Result<(), Refusal> {
        if behaviors::find(&card.card).is_some() {
            return Err(Refusal::new(Kind::IdTwice, format!("composite {} collides with built-in behavior card", card.card)).at_card(card.card));
        }
        if self.cards.contains_key(&card.card) {
            return Err(Refusal::new(Kind::IdTwice, format!("composite {} is defined twice", card.card)).at_card(card.card));
        }
        self.cards.insert(card.card.clone(), card);
        Ok(())
    }

    pub fn load_dir(dir: &P) -> Result<CompositeSet, Refusal> {
        let mut set: CompositeSet = CompositeSet::new();
        if !dir.is_dir() {
            return Ok(set);
        }
        let mut paths: Vec<PB> = Vec::new();
        let rd: fs::ReadDir = fs::read_dir(dir).map_err(|e| Refusal::new(Kind::Shape, format!("{}: {e}", dir.display())))?;
        for entry in rd {
            let p: PB = entry.map_err(|e| Refusal::new(Kind::Shape, e.to_string()))?.path();
            if p.extension().and_then(|x| x.to_str()) == Some("json") {
                paths.push(p);
            }
        }
        paths.sort();
        for p in paths {
            let text: String = fs::read_to_string(&p).map_err(|e| Refusal::new(Kind::Shape, format!("{}: {e}", p.display())))?;
            let card: CompositeCard = CompositeCard::parse(&text)?;
            set.insert(card)?;
        }
        Ok(set)
    }

    pub fn expand_behavior(&self, id: &str, card: &str, values: &[(String, J)]) -> Result<Vec<J>, Refusal> {
        let Some(def) = self.cards.get(card) else {
            return Err(Refusal::new(Kind::NoCard, format!("unknown composite card {card}")).at_card(card));
        };
        let mut bound: BM<String, J> = def.params.clone();
        for (k, v) in values {
            if !def.params.contains_key(k) {
                return Err(Refusal::new(Kind::NoInput, format!("composite {card} has no parameter named {k}")).at_card(card));
            }
            if !is_value(v) {
                return Err(Refusal::new(Kind::BadValue, format!("composite {card}.{k} does not accept {v}")).at_card(card));
            }
            bound.insert(k.clone(), v.clone());
        }
        let mut out: Vec<J> = Vec::new();
        for (i, tmpl) in def.expand.iter().enumerate() {
            let expanded: J = subst_json(tmpl, card, id, &bound).map_err(|e| e.at_change(i))?;
            if expanded.get("op").and_then(J::as_str) == Some("behavior")
                && let Some(nested) = expanded.get("card").and_then(J::as_str)
                && (nested == card || self.cards.contains_key(nested))
            {
                return Err(Refusal::new(Kind::BadTarget, format!("composite {card} expands into composite {nested}: nested composites are forbidden (max depth 1)"))
                    .at_change(i)
                    .at_card(card));
            }
            out.push(expanded);
        }
        Ok(out)
    }

    pub fn expand_ops(&self, ops: &[J]) -> Result<Vec<J>, Refusal> {
        if self.cards.is_empty() {
            return Ok(ops.to_vec());
        }
        let mut out: Vec<J> = Vec::new();
        for (i, op) in ops.iter().enumerate() {
            if op.get("op").and_then(J::as_str) == Some("behavior")
                && let Some(card) = op.get("card").and_then(J::as_str)
                && self.cards.contains_key(card)
            {
                let id: &str = op
                    .get("id")
                    .and_then(J::as_str)
                    .ok_or_else(|| Refusal::new(Kind::Missing, format!("composite {card}: no key id")).at_change(i).at_card(card))?;
                let vals: Vec<(String, J)> = match op.get("values") {
                    None => Vec::new(),
                    Some(J::Obj(m)) => m.clone(),
                    Some(_) => return Err(Refusal::new(Kind::Shape, format!("composite {card}: values must be an object")).at_change(i).at_card(card)),
                };
                let expanded: Vec<J> = self.expand_behavior(id, card, &vals).map_err(|e| e.at_change(i))?;
                out.extend(expanded);
            } else {
                out.push(op.clone());
            }
        }
        Ok(out)
    }

    pub fn expand_recipe_json(&self, text: &str) -> Result<String, Refusal> {
        if self.cards.is_empty() {
            return Ok(text.to_string());
        }
        let mut v: J = jn::parse(text).map_err(|e| Refusal::new(Kind::Json, e.to_string()))?;
        for key in ["changes", "enhanced", "multiplayer"] {
            if let Some(J::Arr(ops)) = v.get(key) {
                let expanded: Vec<J> = self.expand_ops(ops)?;
                v.put(key, J::Arr(expanded));
            }
        }
        Ok(v.pretty())
    }

    pub fn expand_recipe(&self, r: &Recipe) -> Result<Recipe, Refusal> {
        if self.cards.is_empty() {
            return Ok(r.clone());
        }
        let mut out: Recipe = r.clone();
        let mut changes: Vec<Change> = Vec::new();
        for (i, c) in r.changes.iter().enumerate() {
            if let Change::Behavior { id, card, values } = c
                && self.cards.contains_key(card)
            {
                let expanded: Vec<J> = self.expand_behavior(id, card, values).map_err(|e| e.at_change(i))?;
                for (j, item) in expanded.iter().enumerate() {
                    changes.push(parse_change(item, j)?);
                }
            } else {
                changes.push(c.clone());
            }
        }
        out.changes = changes;
        if !r.enhanced.is_empty() {
            out.enhanced = self.expand_ops(&r.enhanced)?;
        }
        if !r.multiplayer.is_empty() {
            out.multiplayer = self.expand_ops(&r.multiplayer)?;
        }
        Ok(out)
    }
}

fn check_placeholders(v: &J, card: &str, params: &BM<String, J>) -> Result<(), Refusal> {
    match v {
        J::Str(s) => {
            let mut rest: &str = s.as_str();
            while let Some(pos) = rest.find("${") {
                let after: &str = &rest[pos + 2..];
                let Some(end) = after.find('}') else {
                    return Err(Refusal::new(Kind::Shape, format!("composite {card}: unclosed placeholder in {s}")).at_card(card));
                };
                let name: &str = &after[..end];
                if name.is_empty() || (!is_word(name)) {
                    return Err(Refusal::new(Kind::Shape, format!("composite {card}: invalid placeholder ${{{name}}}")).at_card(card));
                }
                if name != "id" && !params.contains_key(name) {
                    return Err(Refusal::new(Kind::NoInput, format!("composite {card}: template references undeclared param {name}")).at_card(card));
                }
                rest = &after[end + 1..];
            }
            Ok(())
        }
        J::Arr(xs) => {
            for x in xs {
                check_placeholders(x, card, params)?;
            }
            Ok(())
        }
        J::Obj(fs) => {
            for (_, x) in fs {
                check_placeholders(x, card, params)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn scalar_text(v: &J, card: &str, name: &str) -> Result<String, Refusal> {
    match v {
        J::Str(s) => Ok(s.clone()),
        J::Int(n) => Ok(n.to_string()),
        J::Num(f) => Ok(f.to_string()),
        J::Bool(b) => Ok(b.to_string()),
        _ => Err(Refusal::new(Kind::BadValue, format!("composite {card}: list param {name} cannot be interpolated inside text")).at_card(card)),
    }
}

fn subst_str(s: &str, card: &str, id: &str, bound: &BM<String, J>) -> Result<J, Refusal> {
    if let Some(inner) = s.strip_prefix("${").and_then(|x| x.strip_suffix('}'))
        && !inner.contains("${")
        && !inner.contains('}')
    {
        if inner == "id" {
            return Ok(J::Str(id.to_string()));
        }
        if let Some(v) = bound.get(inner) {
            return Ok(v.clone());
        }
        return Err(Refusal::new(Kind::NoInput, format!("composite {card}: unknown param {inner}")).at_card(card));
    }
    if !s.contains("${") {
        return Ok(J::Str(s.to_string()));
    }
    let mut out: String = String::new();
    let mut rest: &str = s;
    while let Some(pos) = rest.find("${") {
        out.push_str(&rest[..pos]);
        let after: &str = &rest[pos + 2..];
        let Some(end) = after.find('}') else {
            return Err(Refusal::new(Kind::Shape, format!("composite {card}: unclosed placeholder in {s}")).at_card(card));
        };
        let name: &str = &after[..end];
        if name == "id" {
            out.push_str(id);
        } else if let Some(v) = bound.get(name) {
            out.push_str(&scalar_text(v, card, name)?);
        } else {
            return Err(Refusal::new(Kind::NoInput, format!("composite {card}: unknown param {name}")).at_card(card));
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(J::Str(out))
}

fn subst_json(v: &J, card: &str, id: &str, bound: &BM<String, J>) -> Result<J, Refusal> {
    match v {
        J::Str(s) => subst_str(s, card, id, bound),
        J::Arr(xs) => {
            let mut out: Vec<J> = Vec::with_capacity(xs.len());
            for x in xs {
                out.push(subst_json(x, card, id, bound)?);
            }
            Ok(J::Arr(out))
        }
        J::Obj(fs) => {
            let mut out: Vec<(String, J)> = Vec::with_capacity(fs.len());
            for (k, x) in fs {
                out.push((k.clone(), subst_json(x, card, id, bound)?));
            }
            Ok(J::Obj(out))
        }
        other => Ok(other.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::recipe::{check, parse};

    const BUNDLE: &str = r#"{
        "format": 1,
        "card": "twin_combo",
        "params": {
            "trigger": "BasicAttack",
            "steps": ["BasicAttack", "LargeAttack"],
            "gap": 6,
            "recovery": 36,
            "element": "fire"
        },
        "expand": [
            {
                "op": "behavior",
                "id": "${id}_chain",
                "card": "attack_chain",
                "values": {
                    "trigger": "${trigger}",
                    "steps": "${steps}",
                    "gap": "${gap}",
                    "recovery": "${recovery}"
                }
            },
            {
                "op": "behavior",
                "id": "${id}_elem",
                "card": "attack_element",
                "values": {
                    "element": "${element}"
                }
            }
        ]
    }"#;

    #[test]
    fn feat_composite_card_expands_with_defaults_overrides_and_id_substitution() {
        let mut set: CompositeSet = CompositeSet::new();
        set.insert(CompositeCard::parse(BUNDLE).unwrap()).unwrap();
        let raw_recipe: &str = r#"{
            "format": 2,
            "enemy": "Enemy_IronKnuckle_White",
            "base": "Enemy_IronKnuckle_White",
            "changes": [
                {"op": "behavior", "id": "combo1", "card": "twin_combo", "values": {"recovery": 48, "element": "ice"}}
            ]
        }"#;
        let expanded_json: String = set.expand_recipe_json(raw_recipe).unwrap();
        let r: Recipe = parse(&expanded_json).unwrap();
        check(&r).unwrap();
        assert_eq!(r.changes.len(), 2);
        match &r.changes[0] {
            Change::Behavior { id, card, values } => {
                assert_eq!(id, "combo1_chain");
                assert_eq!(card, "attack_chain");
                assert!(values.contains(&("trigger".to_string(), J::from("BasicAttack"))));
                assert!(values.contains(&("steps".to_string(), J::Arr(vec![J::from("BasicAttack"), J::from("LargeAttack")]))));
                assert!(values.contains(&("gap".to_string(), J::Int(6))));
                assert!(values.contains(&("recovery".to_string(), J::Int(48))));
            }
            other => panic!("unexpected {other:?}"),
        }
        match &r.changes[1] {
            Change::Behavior { id, card, values } => {
                assert_eq!(id, "combo1_elem");
                assert_eq!(card, "attack_element");
                assert!(values.contains(&("element".to_string(), J::from("ice"))));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn feat_composite_card_refuses_depth_two_nesting_and_self_cycles() {
        let mut set: CompositeSet = CompositeSet::new();
        set.insert(CompositeCard::parse(BUNDLE).unwrap()).unwrap();
        let outer: &str = r#"{
            "format": 1,
            "card": "outer_combo",
            "params": {},
            "expand": [
                {"op": "behavior", "id": "${id}_inner", "card": "twin_combo"}
            ]
        }"#;
        set.insert(CompositeCard::parse(outer).unwrap()).unwrap();
        let err: Refusal = set.expand_behavior("x", "outer_combo", &[]).unwrap_err();
        assert_eq!(err.kind, Kind::BadTarget);
        assert!(err.text.contains("max depth 1"), "{}", err.text);

        let cyclic: &str = r#"{
            "format": 1,
            "card": "self_loop",
            "params": {},
            "expand": [
                {"op": "behavior", "id": "${id}_again", "card": "self_loop"}
            ]
        }"#;
        set.insert(CompositeCard::parse(cyclic).unwrap()).unwrap();
        let cyc_err: Refusal = set.expand_behavior("y", "self_loop", &[]).unwrap_err();
        assert_eq!(cyc_err.kind, Kind::BadTarget);
    }

    #[test]
    fn feat_composite_card_refuses_unknown_and_undeclared_params() {
        let mut set: CompositeSet = CompositeSet::new();
        set.insert(CompositeCard::parse(BUNDLE).unwrap()).unwrap();
        let err: Refusal = set.expand_behavior("c1", "twin_combo", &[("bogus".to_string(), J::Int(1))]).unwrap_err();
        assert_eq!(err.kind, Kind::NoInput);
        assert!(err.text.contains("bogus"), "{}", err.text);

        let undeclared: &str = r#"{
            "format": 1,
            "card": "bad_tmpl",
            "params": {"a": 1},
            "expand": [
                {"op": "behavior", "id": "${id}_x", "card": "attack_element", "values": {"element": "${missing}"}}
            ]
        }"#;
        let parse_err: Refusal = CompositeCard::parse(undeclared).unwrap_err();
        assert_eq!(parse_err.kind, Kind::NoInput);
        assert!(parse_err.text.contains("missing"), "{}", parse_err.text);
    }
}
