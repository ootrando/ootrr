use std::collections::BTreeMap as Tree;
use std::sync::OnceLock as Once;

use crate::enemy_rando::data::{RANK_MAX, RANK_MIN};
use crate::error::{Error as E, Res};
use crate::json::{self as js, Json as J};

pub const OLD: (u16, &str) = (760, "enemy_mix");
pub const WEIGHTS: &str = include_str!("../../../../data/enemy_mode_weights.json");
pub const WEIGHTS_FILE: &str = "data/enemy_mode_weights.json";
pub const NO_RANK: u8 = 5;
pub const RANKS: usize = RANK_MAX as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum Mix {
    Vanilla,
    Shuffle,
    #[default]
    PureRandom,
    Easier,
    Harder,
    Nightmare,
}

pub const OFF: &str = "off";
pub const MIXES: &[(&str, Mix)] = &[("random", Mix::PureRandom), ("shuffle", Mix::Shuffle), ("even", Mix::PureRandom), ("easier", Mix::Easier), ("harder", Mix::Harder), ("nightmare", Mix::Nightmare)];
pub const MODES: &[Mix] = &[Mix::Vanilla, Mix::Shuffle, Mix::PureRandom, Mix::Easier, Mix::Harder, Mix::Nightmare];

impl Mix {
    pub fn from_setting(v: &str) -> Mix {
        MIXES.iter().find(|m| m.0 == v).map(|m| m.1).unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Mix::Vanilla => OFF,
            _ => MIXES.iter().find(|m| m.1 == self).map(|m| m.0).unwrap_or("random"),
        }
    }

    pub fn ranked(self) -> bool {
        matches!(self, Mix::Easier | Mix::Harder | Mix::Nightmare)
    }

    pub fn on(self) -> bool {
        self != Mix::Vanilla
    }
}

pub const EVERY: &str = "every";
pub const OLD_SCOPES: &[&str] = &["ground", "any", "logic", "all", EVERY];

pub fn of(v: &str) -> Option<Mix> {
    if v == EVERY {
        return Some(Mix::PureRandom);
    }
    MIXES.iter().find(|m| m.0 == v).map(|m| m.1)
}

pub fn read(v: &str) -> Mix {
    if OLD_SCOPES.contains(&v) {
        return Mix::PureRandom;
    }
    of(v).unwrap_or(Mix::Vanilla)
}

pub fn legacy(k: &str, x: crate::settings::Value) -> crate::settings::Value {
    match x {
        crate::settings::Value::Bool(b) if k == crate::difficulty::RANDOMIZER => crate::settings::Value::s(if b { "ground" } else { "off" }),
        x => x,
    }
}

pub fn old_index(i: u64) -> Option<Mix> {
    usize::try_from(i).ok().and_then(|i| MIXES.get(i)).map(|m| m.1)
}

pub fn merge_old(v: &mut crate::settings::Vals, old: Option<Mix>, warn: &mut Vec<String>) {
    let k: &str = crate::difficulty::RANDOMIZER;
    let every: bool = v.get(k) == Some(&crate::settings::Value::s(EVERY));
    if every {
        v.insert(k.to_string(), crate::settings::Value::s(old.unwrap_or_default().name()));
    } else if old.is_some() {
        warn.push(format!("setting number {} ({}) was removed, its value is ignored", OLD.0, OLD.1));
    }
}

pub fn note(m: Mix) -> String {
    let how: &str = match m {
        Mix::Vanilla => "every enemy stays as the game ships it",
        Mix::PureRandom => "each new kind is drawn with an equal chance from the kinds that fit",
        Mix::Shuffle => "the game's changeable enemies are dealt back onto spots across the whole game, each only where it fits, the same number of each kind as before, and one with no spot to trade stays where it was",
        Mix::Easier | Mix::Harder | Mix::Nightmare => "each new kind is drawn with a weight by its difficulty rank",
    };
    format!("Enemy mix ({}): {how}. Kinds come only from those the randomizer can place, by their difficulty rank.", m.name())
}

pub type Weights = Tree<Mix, [u32; RANKS]>;

fn bad(what: &str) -> E {
    E::Msg(format!("enemy data: {WEIGHTS_FILE}: {what}"))
}

pub fn parse_weights(t: &str) -> Res<Weights> {
    let j: J = js::parse(t).map_err(|e| bad(&e.to_string()))?;
    let top: &[(String, J)] = j.as_obj().ok_or_else(|| bad("the top level is not an object"))?;
    let mut w: Weights = Tree::new();
    for (name, v) in top {
        let m: Mix = MIXES.iter().find(|m| m.0 == name && m.1.ranked()).map(|m| m.1).ok_or_else(|| bad(&format!("{name} is not easier, harder or nightmare")))?;
        let mut row: [u32; RANKS] = [0; RANKS];
        for (r, x) in row.iter_mut().enumerate() {
            let key: String = (r + RANK_MIN as usize).to_string();
            let n: i64 = v.get(&key).and_then(J::as_i64).ok_or_else(|| bad(&format!("{name}: rank {key} is missing or not a whole number")))?;
            *x = u32::try_from(n).map_err(|_| bad(&format!("{name}: rank {key} is below 0")))?;
        }
        w.insert(m, row);
    }
    if let Some(m) = MIXES.iter().find(|m| m.1.ranked() && !w.contains_key(&m.1)) {
        return Err(bad(&format!("{} is missing", m.0)));
    }
    Ok(w)
}

pub fn weights() -> Res<&'static Weights> {
    static W: Once<Result<Weights, String>> = Once::new();
    match W.get_or_init(|| parse_weights(WEIGHTS).map_err(|e| e.to_string())) {
        Ok(w) => Ok(w),
        Err(e) => Err(E::Msg(e.clone())),
    }
}

pub fn at(w: &[u64], mut t: u64) -> usize {
    for (i, x) in w.iter().enumerate() {
        if t < *x {
            return i;
        }
        t -= *x;
    }
    w.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::horde;
    use crate::enemy_rando::data as ed;

    #[test]
    fn every_kind_the_code_can_draw_is_in_the_kind_file() {
        let d: &ed::Data = ed::data().unwrap();
        let mut drawn: Vec<&str> = horde::KINDS.iter().map(|k| k.gyaml).collect();
        drawn.sort();
        drawn.dedup();
        let missing: Vec<&&str> = drawn.iter().filter(|g| d.kind(g).is_none()).collect();
        assert!(missing.is_empty(), "{missing:?}");
        println!("DRAWABLE {} BAGGED {}", drawn.len(), drawn.iter().filter(|g| d.can_be_placed(g)).count());
    }

    #[test]
    fn no_shipped_mix_has_a_zero_weight() {
        for (m, row) in weights().unwrap() {
            assert!(row.iter().all(|x| *x > 0), "{m:?} {row:?}");
        }
    }

    #[test]
    fn the_shipped_weights_parse_and_a_bad_file_names_what_is_wrong() {
        let w: &Weights = weights().unwrap();
        assert_eq!(w[&Mix::Easier], [10, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(w[&Mix::Harder], [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(w[&Mix::Nightmare], [1, 1, 2, 3, 5, 8, 13, 21, 34, 55]);
        let e: String = parse_weights(r#"{"easier": {"1": 1}}"#).unwrap_err().to_string();
        assert!(e.contains(WEIGHTS_FILE) && e.contains("rank 2"), "{e}");
        let e: String = parse_weights(r#"{"shuffle": {}}"#).unwrap_err().to_string();
        assert!(e.contains("shuffle is not"), "{e}");
        let full: &str = r#"{"1": 1, "2": 1, "3": 1, "4": 1, "5": 1, "6": 1, "7": 1, "8": 1, "9": 1, "10": 1}"#;
        let e: String = parse_weights(&format!(r#"{{"easier": {full}, "harder": {full}}}"#)).unwrap_err().to_string();
        assert!(e.contains("nightmare is missing"), "{e}");
    }

    #[test]
    fn the_setting_names_every_mix() {
        for (n, m) in MIXES {
            assert_eq!(Mix::from_setting(n), *m);
            assert_eq!(of(n), Some(*m));
            assert_eq!(m.name(), if *n == "even" { "random" } else { *n });
        }
        assert_eq!(Mix::from_setting("nonsense"), Mix::PureRandom);
        assert_eq!(Mix::Vanilla.name(), OFF);
        assert_eq!(of(OFF), None);
        let named: Vec<&str> = MODES.iter().map(|m| m.name()).collect();
        assert_eq!(named, vec!["off", "shuffle", "random", "easier", "harder", "nightmare"]);
        assert_eq!(old_index(2), Some(Mix::PureRandom));
    }
}
