use super::model::Fd;
use crate::ainb::build::LINKED;
use crate::ainb::{Ainb, Input};
use crate::fight::cards::{node_class, Card as Tc, Field, FieldSlot, Names, Tried, Type, Unit};
use crate::json::Json as J;

pub const WHY_ACTION: &str = "One setting for every use of this action, kept in his action file. This version cannot change it.";
pub const WHY_NO_EFFECT: &str = "Tried in the game: he turned faster than this value, so it is not a limit.";
pub const ANY_WAY: &str = "Any direction: he does not need to face Link.";

pub fn any_way(unit: &str, shown: f64) -> bool {
    unit == unit_text(Unit::Deg) && shown >= 180.0
}

pub enum Got {
    Value(J),
    Fed(usize),
    Param,
    Missing,
}

fn kind(t: Type) -> usize {
    match t {
        Type::S32 => 0,
        Type::Bool => 1,
        Type::F32 => 2,
        Type::Str => 3,
    }
}

fn f32_of(x: &Input) -> Option<f64> {
    Some(f64::from(f32::from_le_bytes([*x.val.first()?, *x.val.get(1)?, *x.val.get(2)?, *x.val.get(3)?])))
}

pub(super) fn round(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn num(v: f64) -> J {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        J::Int(v as i64)
    } else {
        J::Num(round(v))
    }
}

pub fn read(a: &Ainb, el: usize, slot: FieldSlot, name: &str, ty: Type) -> Got {
    let k: usize = kind(ty);
    match slot {
        FieldSlot::Property => match ty {
            Type::F32 => a.prop_f32(el, name).map_or(Got::Missing, |v| Got::Value(J::Num(f64::from(v)))),
            Type::S32 => a.prop_s32(el, name).map_or(Got::Missing, |v| Got::Value(J::Int(i64::from(v)))),
            Type::Bool => a.prop_bool(el, name).map_or(Got::Missing, |v| Got::Value(J::Bool(v))),
            Type::Str => a.prop_str(el, name).map_or(Got::Missing, |v| Got::Value(J::from(v))),
        },
        FieldSlot::Input => {
            let Some(g) = a.find_in(el, k, name) else {
                return Got::Missing;
            };
            let Some(x) = a.input(k, g) else {
                return Got::Missing;
            };
            if x.src >= 0 && (x.src as usize) < a.els.len() {
                return Got::Fed(x.src as usize);
            }
            if x.flags & LINKED != 0 {
                return Got::Param;
            }
            match ty {
                Type::F32 => f32_of(&x).map_or(Got::Missing, |v| Got::Value(J::Num(v))),
                Type::S32 => Got::Value(J::Int(i64::from(i32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])))),
                Type::Bool => Got::Value(J::Bool(x.val.first().is_some_and(|b| *b != 0))),
                Type::Str => a.in_str(el, name).map_or(Got::Missing, |v| Got::Value(J::from(v))),
            }
        }
    }
}

pub fn unit_text(u: Unit) -> &'static str {
    match u {
        Unit::Rad => "rad",
        Unit::Deg => "\u{b0}",
        Unit::RadS => "rad/s",
        Unit::DegS => "\u{b0}/s",
        Unit::M => "m",
        Unit::MS => "m/s",
        Unit::Frames => "frames",
        Unit::Percent => "%",
        Unit::Ratio => "",
        Unit::Text => "",
    }
}

pub fn human(key: &str) -> String {
    let mut s: String = key.replace('_', " ");
    if let Some(c) = s.get(..1) {
        s = c.to_uppercase() + &s[1..];
    }
    s
}

pub(super) fn name_of(f: &Field) -> String {
    f.title.clone().unwrap_or_else(|| human(&f.key))
}

fn shown(f: &Field, v: &J) -> J {
    match v.as_f64() {
        Some(x) if f.ty == Type::F32 || f.ty == Type::S32 => num(f.shown(x)),
        _ => v.clone(),
    }
}

fn feeder(a: &Ainb, names: &Names, src: usize) -> String {
    let c: String = node_class(a, src);
    names.step(&c).map_or_else(|| format!("{c} (no name yet)"), |s| s.name.clone())
}

pub fn of_field(a: &Ainb, names: &Names, f: &Field, el: Option<usize>, tc: &Tc, graph_has: bool) -> Option<Fd> {
    let root: bool = tc.node(&f.node).is_some_and(|n| n.action_root_row.is_some());
    let mut d: Fd = Fd {
        key: f.key.clone(),
        name: name_of(f),
        unit: unit_text(f.shown_unit).to_string(),
        value: shown(f, &f.default),
        choices: f.choices.clone(),
        fixed: None,
        read_only: None,
        not_tried: f.tried == Tried::No,
        tried: match f.tried {
            Tried::No => "no",
            Tried::Yes => "yes",
            Tried::NoEffect => "no effect",
        }
        .to_string(),
        set: None,
        note: f.note.clone(),
        scale: if f.unit == f.shown_unit { 1.0 } else { std::f64::consts::PI / 180.0 },
    };
    if root {
        d.read_only = Some(WHY_ACTION.to_string());
        d.fixed = Some(WHY_ACTION.to_string());
        return Some(d);
    }
    let el: usize = el.filter(|_| graph_has)?;
    match read(a, el, f.slot, &f.name, f.ty) {
        Got::Value(v) => {
            d.value = shown(f, &v);
            if d.value.as_f64().is_some_and(|x| any_way(&d.unit, x)) {
                d.note = Some(ANY_WAY.to_string());
            }
        }
        Got::Fed(s) => {
            d.value = J::Null;
            d.read_only = Some(format!("Another card feeds this value: {}.", feeder(a, names, s)));
        }
        Got::Param => {
            d.value = J::Null;
            d.fixed = Some("The game reads it from his own file. Setting it here makes it a fixed value.".to_string());
        }
        Got::Missing => return None,
    }
    if f.tried == Tried::NoEffect {
        d.read_only = Some(WHY_NO_EFFECT.to_string());
    }
    d.set = Some((el, f.name.clone()));
    Some(d)
}

pub fn plain(a: &Ainb, el: usize, key: &str, name: &str, slot: FieldSlot, value: &str, ty: Type, unit: &str) -> Option<Fd> {
    let v: J = match read(a, el, slot, value, ty) {
        Got::Value(v) => v,
        _ => return None,
    };
    Some(Fd {
        key: key.to_string(),
        name: name.to_string(),
        unit: unit.to_string(),
        value: v.as_f64().map_or(v.clone(), num),
        choices: Vec::new(),
        fixed: None,
        read_only: None,
        not_tried: true,
        tried: "no".to_string(),
        set: Some((el, value.to_string())),
        note: None,
        scale: 1.0,
    })
}

pub fn for_template(a: &Ainb, names: &Names, tc: &Tc, main: usize, nodes: &[usize]) -> Vec<Fd> {
    let mut out: Vec<Fd> = Vec::new();
    for f in &tc.fields {
        let class: &str = tc.node(&f.node).map_or("", |n| n.class.as_str());
        let el: Option<usize> = std::iter::once(main).chain(nodes.iter().copied()).find(|&i| i < a.els.len() && node_class(a, i) == class);
        if let Some(d) = of_field(a, names, f, el, tc, el.is_some()) {
            out.push(d);
        }
    }
    out
}
