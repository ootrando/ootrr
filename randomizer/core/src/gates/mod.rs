use std::collections::BTreeMap as Tree;

use crate::enemy_rando::data as ed;
use crate::error::Res;

pub use crate::enemy_rando::data::Gate;

pub mod build;
pub mod locks;
pub mod scene;
pub mod special;
pub mod targets;

pub fn all() -> Res<&'static Tree<String, Gate>> {
    ed::data().map(|d| &d.gates)
}

pub fn get(id: &str) -> Res<Option<&'static Gate>> {
    all().map(|g| g.get(id))
}

pub fn custom() -> Res<Vec<(&'static str, &'static Gate)>> {
    all().map(|g| g.iter().filter(|(_, x)| x.source == ed::Source::Extra).map(|(k, x)| (k.as_str(), x)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_reads_every_gate_in_the_data_file() {
        let n: usize = all().unwrap().len();
        assert_eq!(n, ed::data().unwrap().gates.len());
        assert!(n > 0);
    }

    #[test]
    fn get_finds_a_listed_gate_and_misses_an_unknown_one() {
        let (k, _) = all().unwrap().iter().next().unwrap();
        assert!(get(k).unwrap().is_some());
        assert!(get("no/such_gate").unwrap().is_none());
    }

    #[test]
    fn custom_gates_are_the_extra_ones() {
        let c: Vec<(&str, &Gate)> = custom().unwrap();
        assert!(!c.is_empty());
        assert!(c.iter().all(|(k, g)| k.starts_with("extra/") && g.source == ed::Source::Extra));
    }
}
