use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as Map};
use std::sync::OnceLock as Once;

use super::overview;
use crate::ainb::build::{Slot as ASlot, LINKED};
use crate::ainb::Ainb;
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack as pk;
use crate::enemy_rando::data as ed;
use crate::fight::cards::node_class;
use crate::json::{self as jn, Json as J};
use crate::romfs::Romfs;
use crate::sarc;

const TEXT: &str = include_str!("../../../../../data/enemy_fight_stats.json");
const SKIP_AINB_KEYS: [&str; 4] = ["ActionVerb", "BrainVerb", "TargetSlot", "ResultPolicy"];

struct Data {
    classes: Map<String, (String, String)>,
    verbs: Map<u32, (String, String)>,
}

fn data() -> &'static Data {
    static CACHE: Once<Data> = Once::new();
    CACHE.get_or_init(|| {
        let mut classes: Map<String, (String, String)> = Map::new();
        let mut verbs: Map<u32, (String, String)> = Map::new();
        let Ok(root) = jn::parse(TEXT) else {
            return Data { classes, verbs };
        };
        if let Some(J::Obj(entries)) = root.get("classes") {
            for (k, v) in entries {
                if let Some(arr) = v.as_arr()
                    && let (Some(t), Some(s)) = (arr.first().and_then(J::as_str), arr.get(1).and_then(J::as_str))
                {
                    classes.insert(k.clone(), (t.to_string(), s.to_string()));
                }
            }
        }
        if let Some(J::Obj(entries)) = root.get("verbs") {
            for (k, v) in entries {
                if let Ok(id) = k.parse::<u32>()
                    && let Some(arr) = v.as_arr()
                    && let (Some(t), Some(s)) = (arr.first().and_then(J::as_str), arr.get(1).and_then(J::as_str))
                {
                    verbs.insert(id, (t.to_string(), s.to_string()));
                }
            }
        }
        Data { classes, verbs }
    })
}

static LIVE_STATS: Once<Map<String, String>> = Once::new();

pub fn ensure_loaded(rf: &mut Romfs) {
    let _: &Map<String, String> = LIVE_STATS.get_or_init(|| compute_from_romfs(rf));
}

fn fmt_num(v: f64) -> String {
    let r: f64 = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 && r.abs() < 1e9 {
        format!("{}", r as i64)
    } else {
        let s: String = format!("{r:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn fmt_who(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a}, {b}"),
        [a, b, rest @ ..] => format!("{a}, {b}, and {} others", rest.len()),
    }
}

fn is_stat_num(v: f64) -> bool {
    v.is_finite() && v.abs() < 1_000_000.0
}

fn walk_byml(prefix: &str, node: &Nd, out: &mut BM<String, f64>) {
    match node {
        Nd::Map(entries) => {
            for (k, v) in entries {
                if k.starts_with('$') {
                    continue;
                }
                let p: String = if prefix.is_empty() { k.clone() } else { format!("{prefix}/{k}") };
                walk_byml(&p, v, out);
            }
        }
        Nd::Hash(entries) => {
            for (h, v) in entries {
                let k: String = format!("0x{h:08x}");
                let p: String = if prefix.is_empty() { k } else { format!("{prefix}/{k}") };
                walk_byml(&p, v, out);
            }
        }
        Nd::F32(v) if is_stat_num(f64::from(*v)) => {
            out.entry(prefix.to_string()).or_insert(f64::from(*v));
        }
        Nd::I32(v) if is_stat_num(f64::from(*v)) => {
            out.entry(prefix.to_string()).or_insert(f64::from(*v));
        }
        Nd::F64(v) if is_stat_num(*v) => {
            out.entry(prefix.to_string()).or_insert(*v);
        }
        Nd::I64(v) if is_stat_num(*v as f64) => {
            out.entry(prefix.to_string()).or_insert(*v as f64);
        }
        _ => {}
    }
}

fn slot_num(s: &ASlot) -> Option<f64> {
    let v: f64 = match s.k {
        0 => f64::from(i32::from_le_bytes([*s.val.first()?, *s.val.get(1)?, *s.val.get(2)?, *s.val.get(3)?])),
        2 => f64::from(f32::from_le_bytes([*s.val.first()?, *s.val.get(1)?, *s.val.get(2)?, *s.val.get(3)?])),
        _ => return None,
    };
    is_stat_num(v).then_some(v)
}

fn compute_from_romfs(rf: &mut Romfs) -> Map<String, String> {
    let Ok(table) = ed::data() else {
        return Map::new();
    };
    let mut samples: Map<String, Vec<(String, f64)>> = Map::new();
    let mut seen_ids: BS<&str> = BS::new();
    for (id, k) in &table.kinds {
        if k.source == ed::Source::Custom || id.starts_with("Enemy_C_") || !seen_ids.insert(id.as_str()) {
            continue;
        }
        let Ok(raw_pack) = rf.read_zs(&pk::pack_of(id)) else {
            continue;
        };
        let Ok(es) = sarc::parse(&raw_pack) else {
            continue;
        };
        let label: &str = if k.name.is_empty() { id.as_str() } else { k.name.as_str() };
        let fs: overview::Files<'_> = overview::files(&es, id);
        for (file, bytes) in fs.entries() {
            if file == "BlackboardParamTable" || file == "ActorHolderParam" {
                continue;
            }
            let Ok(by) = By::parse(bytes) else {
                continue;
            };
            let mut vals: BM<String, f64> = BM::new();
            walk_byml("", &by.root, &mut vals);
            for (path, v) in vals {
                if path.is_empty() {
                    continue;
                }
                samples.entry(format!("bgyml:{file}/{path}")).or_default().push((label.to_string(), v));
            }
        }
        let mut ainb_seen: BS<String> = BS::new();
        for e in &es {
            if !e.name.ends_with(".ainb") {
                continue;
            }
            let Ok(a) = Ainb::parse(&e.data) else {
                continue;
            };
            for el in 0..a.els.len() {
                let class: String = node_class(&a, el);
                let [props, ins, _]: [Vec<ASlot>; 3] = a.slots(el);
                for s in props.iter().chain(ins.iter().filter(|x| x.src < 0 && x.flags & LINKED == 0)) {
                    if SKIP_AINB_KEYS.contains(&s.name) {
                        continue;
                    }
                    let Some(v) = slot_num(s) else {
                        continue;
                    };
                    let key: String = format!("ainb:{class}/{}", s.name);
                    if ainb_seen.insert(key.clone()) {
                        samples.entry(key).or_default().push((label.to_string(), v));
                    }
                }
            }
        }
    }
    let mut out: Map<String, String> = Map::with_capacity(samples.len());
    for (key, list) in samples {
        let n: usize = list.len();
        if n < 2 {
            continue;
        }
        let mut min_v: f64 = f64::INFINITY;
        let mut max_v: f64 = f64::NEG_INFINITY;
        let mut sum: f64 = 0.0;
        for &(_, v) in &list {
            if v < min_v {
                min_v = v;
            }
            if v > max_v {
                max_v = v;
            }
            sum += v;
        }
        let text: String = if (max_v - min_v).abs() < 1e-6 {
            format!("Vanilla ({n} enemies): always {}", fmt_num(min_v))
        } else {
            let mut min_names: Vec<String> = list.iter().filter(|(_, v)| (*v - min_v).abs() < 1e-6).map(|(nm, _)| nm.clone()).collect();
            let mut max_names: Vec<String> = list.iter().filter(|(_, v)| (*v - max_v).abs() < 1e-6).map(|(nm, _)| nm.clone()).collect();
            min_names.sort();
            max_names.sort();
            let mean: f64 = sum / (n as f64);
            format!(
                "Vanilla ({n} enemies): min {} ({}), max {} ({}), mean {}",
                fmt_num(min_v),
                fmt_who(&min_names),
                fmt_num(max_v),
                fmt_who(&max_names),
                fmt_num(mean)
            )
        };
        out.insert(key, text);
    }
    out
}

pub fn bgyml(file: &str, path: &str) -> Option<&'static str> {
    let key: String = format!("bgyml:{file}/{path}");
    LIVE_STATS.get().and_then(|m| m.get(&key)).map(String::as_str)
}

pub fn ainb(class: &str, key: &str) -> Option<&'static str> {
    let full: String = format!("ainb:{class}/{key}");
    LIVE_STATS.get().and_then(|m| m.get(&full)).map(String::as_str)
}

pub fn class_display(class: &str) -> Option<(&'static str, &'static str)> {
    data().classes.get(class).map(|(t, s)| (t.as_str(), s.as_str()))
}

pub fn verb_display(verb: u32) -> Option<(&'static str, &'static str)> {
    data().verbs.get(&verb).map(|(t, s)| (t.as_str(), s.as_str()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    #[test]
    fn unit_embedded_fight_names_parse_complete() {
        let d: &Data = data();
        assert_eq!(d.classes.len(), 100);
        assert_eq!(d.verbs.len(), 282);
        for id in 0..=281u32 {
            assert!(verb_display(id).is_some(), "missing verb {id}");
        }
        let (v72, _): (&str, &str) = verb_display(72).unwrap();
        let (v73, _): (&str, &str) = verb_display(73).unwrap();
        assert_ne!(v72, "Look around");
        assert_eq!(v73, "Search");
        assert!(class_display("ActorCommon.SetActionByActionVerbContainerSelectorCommon.module").is_some());
    }

    #[test]
    fn feat_live_romfs_stats_compute_vanilla_ranges_and_skip_id_keys() {
        let Some(mut rf) = game() else { return };
        ensure_loaded(&mut rf);
        let atk: &str = bgyml("AttackParam", "BaseAttackPower").expect("AttackParam/BaseAttackPower stat");
        assert!(atk.starts_with("Vanilla ("));
        let timing: &str = ainb("BoolSelector", "CalculateTiming").expect("BoolSelector/CalculateTiming stat");
        assert!(timing.starts_with("Vanilla ("));
        assert!(ainb("ExecuteBSASetActionVerb", "ActionVerb").is_none());
    }
}
