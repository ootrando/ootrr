use crate::byml::Node as Nd;
use crate::fight::recipe::{Kind, Mode, Refusal};
use crate::json::Json as J;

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
pub const FILES: [&str; 4] = [SIGHT, COUNTER, SEQ, LIFE];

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

pub fn change(root: &mut Nd, path: &str, mode: Mode, to: Option<&J>) -> Result<Option<String>, Refusal> {
    let names: Vec<&str> = path.split('/').collect();
    let Some((last, walk)) = names.split_last() else {
        return Err(bad(Kind::DataPath, "the path is empty".to_string(), path));
    };
    let mut at: &mut Nd = root;
    for s in walk {
        at = at.get_mut(s).ok_or_else(|| bad(Kind::DataPath, format!("{path}: no value named {s}"), path))?;
        if !matches!(at, Nd::Map(_)) {
            return Err(bad(Kind::DataPath, format!("{path}: {s} is {}, not a group of values", shown(at)), path));
        }
    }
    if !matches!(at, Nd::Map(_)) {
        return Err(bad(Kind::DataPath, format!("{path}: the file holds {}, not a group of values", shown(at)), path));
    }
    match mode {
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
    }
}
