use crate::byml::Node as Nd;
use crate::fight::recipe::{Kind, Mode, Refusal};
use crate::json::Json as J;
use crate::murmur::murmur3_32;

fn shown(n: &Nd) -> &'static str {
    match n {
        Nd::Null => "nothing",
        Nd::Bool(_) => "a true or false",
        Nd::I32(_) | Nd::U32(_) | Nd::I64(_) | Nd::U64(_) => "a whole number",
        Nd::F32(_) | Nd::F64(_) => "a number",
        Nd::Str(_) => "a text",
        Nd::Bin(_) => "binary data",
        Nd::Arr(_) => "a list",
        Nd::Map(_) | Nd::Hash(_) => "a group of values",
    }
}

fn typed(was: &Nd, to: &J) -> Option<Nd> {
    Some(match (was, to) {
        (Nd::Bool(_), J::Bool(b)) => Nd::Bool(*b),
        (Nd::Str(_), J::Str(s)) => Nd::Str(s.clone()),
        (Nd::F32(_), J::Int(i)) => Nd::F32(*i as f32),
        (Nd::F32(_), J::Num(f)) if f.is_finite() => Nd::F32(*f as f32),
        (Nd::F64(_), J::Int(i)) => Nd::F64(*i as f64),
        (Nd::F64(_), J::Num(f)) if f.is_finite() => Nd::F64(*f),
        (Nd::I32(_), J::Int(i)) => Nd::I32(i32::try_from(*i).ok()?),
        (Nd::U32(_), J::Int(i)) => Nd::U32(u32::try_from(*i).ok()?),
        (Nd::I64(_), J::Int(i)) => Nd::I64(*i),
        (Nd::U64(_), J::Int(i)) => Nd::U64(u64::try_from(*i).ok()?),
        _ => return None,
    })
}

fn fresh(to: &J) -> Option<Nd> {
    Some(match to {
        J::Bool(b) => Nd::Bool(*b),
        J::Str(s) => Nd::Str(s.clone()),
        J::Int(i) => match i32::try_from(*i) {
            Ok(v) => Nd::I32(v),
            Err(_) => Nd::I64(*i),
        },
        J::Num(f) if f.is_finite() => Nd::F32(*f as f32),
        _ => return None,
    })
}

fn bad(kind: Kind, text: String, path: &str) -> Refusal {
    Refusal::new(kind, text).at_card(path)
}

pub const SIGHT: &str = "PerceptionReceiverParam";
pub const COUNTER: &str = "GeneralCounterRef";
pub const SEQ: &str = "InterruptSeqParam";
pub const LIFE: &str = "LifeParameters";
pub const LIFE_PARAM: &str = "LifeParam";
pub const DAMAGE_RATES: &str = "DamageRates";
pub const BSA_PARAM: &str = "BSAParam";
pub const DEATH_PARAM: &str = "DeathParam";
pub const ACTOR_HOLDER: &str = "ActorHolderParam";
pub const BB_TABLE: &str = "BlackboardParamTable";
pub const MOVEMENT_PARAM: &str = "MovementParam";
pub const ATTACK_PARAM: &str = "AttackParam";
pub const ENEMY_COMMON: &str = "EnemyCommonParam";
pub const PERIMETER: &str = "PerimeterAnalyserParam";
pub const SLOPE: &str = "FittingModelToSlopeParam";
pub const EQUIPMENT: &str = "EquipmentUserParam";
pub const SHOOTER_PARAM: &str = "ShooterParam";
pub const FILES: [&str; 4] = [SIGHT, COUNTER, SEQ, LIFE];
pub const FILES_V2: [&str; 17] = [
    SIGHT,
    COUNTER,
    SEQ,
    LIFE,
    LIFE_PARAM,
    DAMAGE_RATES,
    BSA_PARAM,
    DEATH_PARAM,
    ACTOR_HOLDER,
    BB_TABLE,
    MOVEMENT_PARAM,
    ATTACK_PARAM,
    ENEMY_COMMON,
    PERIMETER,
    SLOPE,
    EQUIPMENT,
    SHOOTER_PARAM,
];

const UP: f64 = f64::INFINITY;
const DOWN: f64 = f64::NEG_INFINITY;

const RANGES: [(&str, &str, f64, f64, bool); 14] = [
    (SIGHT, "SightParam/DiscoverHorizontalRange", 0.0, UP, false),
    (SIGHT, "SightParam/DiscoverAngle", 0.0, 360.0, false),
    (SIGHT, "SightParam/DiscoverVerticalRangeMax", 0.0, UP, false),
    (SIGHT, "SightParam/DiscoverVerticalCloseRangeMax", 0.0, UP, false),
    (SIGHT, "SightParam/DiscoverVerticalRangeMin", DOWN, 0.0, false),
    (SIGHT, "SightParam/DiscoverVerticalCloseRangeMin", DOWN, 0.0, false),
    (SIGHT, "SightParam/TrackHorizontalRange", 0.0, UP, false),
    (SIGHT, "SightParam/TrackVerticalRangeMax", 0.0, UP, false),
    (SIGHT, "SightParam/TrackVerticalCloseRangeMax", 0.0, UP, false),
    (SIGHT, "SightParam/TrackVerticalRangeMin", DOWN, 0.0, false),
    (SIGHT, "SightParam/TrackVerticalCloseRangeMin", DOWN, 0.0, false),
    (SIGHT, "IntuitionParam/Range", 0.0, UP, false),
    (COUNTER, "Counter", 0.0, UP, true),
    (LIFE, "MaxLife", 1.0, UP, true),
];

pub fn fit(file: &str, path: &str, to: Option<&J>) -> Result<(), Refusal> {
    let Some(&(_, _, lo, hi, whole)) = RANGES.iter().find(|r| r.0 == file && (path == r.1 || path.ends_with(&format!("/{}", r.1)))) else {
        return Ok(());
    };
    let Some(x) = to.and_then(J::as_f64) else {
        return Ok(());
    };
    if (lo..=hi).contains(&x) && (!whole || matches!(to, Some(J::Int(_)))) {
        return Ok(());
    }
    let n: &str = if whole { "a whole number" } else { "a number" };
    let says: String = match (lo.is_finite(), hi.is_finite()) {
        (true, true) => format!("{n} from {lo} to {hi}"),
        (true, false) => format!("{n}, {lo} or more"),
        _ => format!("{n}, {hi} or less"),
    };
    let last: &str = path.rsplit('/').next().unwrap_or(path);
    Err(bad(Kind::BadValue, format!("{path}: {last} is {says}"), path))
}

pub fn hash_key(s: &str) -> u32 {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return v;
    }
    murmur3_32(s.as_bytes(), 0)
}

fn step_mut<'a>(at: &'a mut Nd, s: &str, path: &str) -> Result<&'a mut Nd, Refusal> {
    match at {
        Nd::Map(_) => at.get_mut(s).ok_or_else(|| bad(Kind::DataPath, format!("{path}: no value named {s}"), path)),
        Nd::Hash(m) => {
            let hk: u32 = hash_key(s);
            m.iter_mut()
                .find(|e| e.0 == hk)
                .map(|e| &mut e.1)
                .ok_or_else(|| bad(Kind::DataPath, format!("{path}: no value named {s}"), path))
        }
        Nd::Arr(arr) => arr
            .iter_mut()
            .find(|item| item.get("BBKey").and_then(Nd::as_str) == Some(s))
            .ok_or_else(|| bad(Kind::DataPath, format!("{path}: no BBKey entry named {s}"), path)),
        other => Err(bad(Kind::DataPath, format!("{path}: {s} sits under {}, not a group of values", shown(other)), path)),
    }
}

pub fn change(root: &mut Nd, path: &str, mode: Mode, to: Option<&J>) -> Result<Option<String>, Refusal> {
    let names: Vec<&str> = path.split('/').collect();
    let Some((last, walk)) = names.split_last() else {
        return Err(bad(Kind::DataPath, "the path is empty".to_string(), path));
    };
    let mut at: &mut Nd = root;
    for s in walk {
        at = step_mut(at, s, path)?;
        if !matches!(at, Nd::Map(_) | Nd::Hash(_) | Nd::Arr(_)) {
            return Err(bad(Kind::DataPath, format!("{path}: {s} is {}, not a group of values", shown(at)), path));
        }
    }
    match at {
        Nd::Map(_) => match mode {
            Mode::Remove => {
                if !at.remove(last) {
                    return Err(bad(Kind::DataPath, format!("{path}: there is no {last} to remove"), path));
                }
                Ok(None)
            }
            Mode::Add => {
                if at.get(last).is_some() {
                    return Err(bad(Kind::DataPath, format!("{path}: {last} is already there, use set"), path));
                }
                let v: Nd = to.and_then(fresh).ok_or_else(|| bad(Kind::DataType, format!("{path}: a new value is a number, a text or true or false"), path))?;
                at.set(last, v);
                Ok(None)
            }
            Mode::Set => {
                let was: Nd = at.get(last).cloned().ok_or_else(|| bad(Kind::DataPath, format!("{path}: there is no {last} to set, use add"), path))?;
                let v: Nd = to
                    .and_then(|j| typed(&was, j))
                    .ok_or_else(|| bad(Kind::DataType, format!("{path}: {last} is {}, the value does not fit it", shown(&was)), path))?;
                if v == was {
                    return Ok(Some(format!("{path} already holds that value, nothing changed")));
                }
                at.set(last, v);
                Ok(None)
            }
        },
        Nd::Hash(m) => {
            let hk: u32 = hash_key(last);
            match mode {
                Mode::Remove => {
                    let Some(pos) = m.iter().position(|e| e.0 == hk) else {
                        return Err(bad(Kind::DataPath, format!("{path}: there is no {last} to remove"), path));
                    };
                    m.remove(pos);
                    Ok(None)
                }
                Mode::Add => {
                    if m.iter().any(|e| e.0 == hk) {
                        return Err(bad(Kind::DataPath, format!("{path}: {last} is already there, use set"), path));
                    }
                    let v: Nd = to.and_then(fresh).ok_or_else(|| bad(Kind::DataType, format!("{path}: a new value is a number, a text or true or false"), path))?;
                    let pos: usize = m.iter().position(|e| e.0 > hk).unwrap_or(m.len());
                    m.insert(pos, (hk, v));
                    Ok(None)
                }
                Mode::Set => {
                    let Some(slot) = m.iter_mut().find(|e| e.0 == hk) else {
                        return Err(bad(Kind::DataPath, format!("{path}: there is no {last} to set, use add"), path));
                    };
                    let v: Nd = to
                        .and_then(|j| typed(&slot.1, j))
                        .ok_or_else(|| bad(Kind::DataType, format!("{path}: {last} is {}, the value does not fit it", shown(&slot.1)), path))?;
                    if v == slot.1 {
                        return Ok(Some(format!("{path} already holds that value, nothing changed")));
                    }
                    slot.1 = v;
                    Ok(None)
                }
            }
        }
        other => Err(bad(Kind::DataPath, format!("{path}: the file holds {}, not a group of values", shown(other)), path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_hash_map_supports_murmur_and_hex_keys_for_set_add_and_remove() {
        let k_sword: u32 = hash_key("Sword");
        let k_hex: u32 = 0x1234_5678;
        let mut root: Nd = Nd::Map(vec![(
            "ExternalDamageParameters".to_string(),
            Nd::Map(vec![(
                "DamageRates".to_string(),
                Nd::Hash(vec![(k_sword, Nd::F32(1.0))]),
            )]),
        )]);
        assert_eq!(change(&mut root, "ExternalDamageParameters/DamageRates/Sword", Mode::Set, Some(&J::Num(2.5))).unwrap(), None);
        assert!(change(&mut root, "ExternalDamageParameters/DamageRates/Sword", Mode::Set, Some(&J::Num(2.5))).unwrap().is_some());
        assert_eq!(change(&mut root, "ExternalDamageParameters/DamageRates/0x12345678", Mode::Add, Some(&J::Num(0.5))).unwrap(), None);
        let rates: &Nd = root.get("ExternalDamageParameters").unwrap().get("DamageRates").unwrap();
        let Nd::Hash(entries) = rates else { panic!("not a hash") };
        assert_eq!(entries.len(), 2);
        assert!(entries[0].0 < entries[1].0);
        assert_eq!(entries.iter().find(|e| e.0 == k_sword).unwrap().1, Nd::F32(2.5));
        assert_eq!(entries.iter().find(|e| e.0 == k_hex).unwrap().1, Nd::F32(0.5));
        assert_eq!(change(&mut root, "ExternalDamageParameters/DamageRates/0x12345678", Mode::Remove, None).unwrap(), None);
        assert_eq!(change(&mut root, "ExternalDamageParameters/DamageRates/0x12345678", Mode::Remove, None).unwrap_err().kind, Kind::DataPath);
        assert_eq!(change(&mut root, "ExternalDamageParameters/DamageRates/Sword", Mode::Set, Some(&J::Str("x".to_string()))).unwrap_err().kind, Kind::DataType);
    }

    #[test]
    fn feat_bbkey_array_stepping_handles_hit_nested_and_missing_key() {
        let mut root: Nd = Nd::Map(vec![(
            "BlackboardParamBoolArray".to_string(),
            Nd::Arr(vec![Nd::Map(vec![
                ("BBKey".to_string(), Nd::Str("FlagA".to_string())),
                ("InitVal".to_string(), Nd::Bool(false)),
                ("Nested".to_string(), Nd::Map(vec![("Count".to_string(), Nd::I32(1))])),
            ])]),
        )]);
        assert_eq!(change(&mut root, "BlackboardParamBoolArray/FlagA/InitVal", Mode::Set, Some(&J::Bool(true))).unwrap(), None);
        assert_eq!(change(&mut root, "BlackboardParamBoolArray/FlagA/Nested/Count", Mode::Set, Some(&J::Int(5))).unwrap(), None);
        let arr: &[Nd] = root.get("BlackboardParamBoolArray").and_then(Nd::as_arr).unwrap();
        assert_eq!(arr[0].get("InitVal"), Some(&Nd::Bool(true)));
        assert_eq!(arr[0].get("Nested").and_then(|n| n.get("Count")), Some(&Nd::I32(5)));
        let err: Refusal = change(&mut root, "BlackboardParamBoolArray/NoSuchKey/InitVal", Mode::Set, Some(&J::Bool(true))).unwrap_err();
        assert_eq!(err.kind, Kind::DataPath);
        assert!(err.text.contains("no BBKey entry named NoSuchKey"));
    }
}
