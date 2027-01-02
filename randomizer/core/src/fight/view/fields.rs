use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::model::Fd;
use super::stats;
use crate::ainb::build::{Slot as ASlot, LINKED};
use crate::ainb::{Ainb, Input};
use crate::difficulty::spawn::{BB_HEAD, BB_SIZES, BB_TYPES};
use crate::fight::cards::{node_class, Card as Tc, Field, FieldSlot, Names, Tried, Type, Unit};
use crate::json::Json as J;

pub const WHY_ACTION: &str = "Shared across every use of this action in the action root file (read-only in this version).";
pub const WHY_NO_EFFECT: &str = "Tested in-game: this setting had no effect on turn speed.";
pub const WHY_INSTANCE_PARAM: &str = "Set by map placement (IsInstanceParam). Read-only.";
pub const WHY_POINTER: &str = "Pointer / user-defined value. Read-only.";
pub const WHY_VEC3: &str = "Vector value. Read-only in scalar editor.";
pub const WHY_MULTI_FED: &str = "Read from several cards at once. Read-only.";
pub const WHY_AMBIGUOUS: &str = "Matches both a property and an input of the same name. Read-only.";
pub const ANY_WAY: &str = "Any direction (360°, does not need to face Link).";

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
        Type::Str | Type::StrList => 3,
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
            Type::Str | Type::StrList => a.prop_str(el, name).map_or(Got::Missing, |v| Got::Value(J::from(v))),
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
                Type::Str | Type::StrList => a.in_str(el, name).map_or(Got::Missing, |v| Got::Value(J::from(v))),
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
        Unit::None => "",
    }
}

fn split_words(key: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut cur: String = String::new();
    let chars: Vec<char> = key.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' || ch == '.' || ch == ' ' {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let prev: Option<char> = i.checked_sub(1).and_then(|j| chars.get(j).copied());
        let next: Option<char> = chars.get(i + 1).copied();
        let split: bool = !cur.is_empty()
            && ((ch.is_uppercase() && prev.is_some_and(char::is_lowercase))
                || (ch.is_uppercase() && prev.is_some_and(char::is_uppercase) && next.is_some_and(char::is_lowercase))
                || (ch.is_ascii_digit() && prev.is_some_and(|p| p.is_ascii_alphabetic()) && cur != "F" && cur != "S" && cur != "Vec" && cur != "U")
                || (ch.is_ascii_alphabetic() && prev.is_some_and(|p| p.is_ascii_digit()) && cur != "3D" && cur != "2D"));
        if split {
            words.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn expand_word(w: &str) -> &str {
    match w {
        "Mps" => "m/s",
        "Deg" => "deg",
        "Rad" => "rad",
        "Dist" => "distance",
        "Pos" => "position",
        "Rot" => "rotation",
        "Vel" => "velocity",
        "Dir" => "direction",
        "Dmg" => "damage",
        "Anim" | "Anm" | "AS" => "animation",
        "BB" => "blackboard",
        "Cct" => "character",
        "F32" => "number",
        "S32" => "integer",
        "Param" => "param",
        "Max" => "max",
        "Min" => "min",
        "Sec" => "seconds",
        "Num" => "count",
        "Info" => "info",
        "Obj" => "object",
        "Tg" => "target",
        "H" => "horizontal",
        "V" => "vertical",
        _ => w,
    }
}

pub fn human(key: &str) -> String {
    if key.starts_with("0x") && key.len() > 2 && key[2..].chars().all(|c| c.is_ascii_hexdigit()) {
        return key.to_string();
    }
    let raw: Vec<String> = split_words(key);
    if raw.is_empty() {
        return key.to_string();
    }
    let mut parts: Vec<String> = Vec::with_capacity(raw.len());
    for (i, w) in raw.iter().enumerate() {
        let exp: &str = expand_word(w);
        if i == 0 {
            let mut cs: std::str::Chars<'_> = exp.chars();
            let first: String = cs.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            let rest: String = if exp == w && w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()) && w.len() <= 3 {
                cs.collect()
            } else {
                cs.as_str().to_lowercase()
            };
            parts.push(format!("{first}{rest}"));
        } else if exp == w && w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()) && w.len() <= 3 {
            parts.push(w.clone());
        } else {
            parts.push(exp.to_lowercase());
        }
    }
    parts.join(" ")
}

pub fn infer_unit(key: &str) -> &'static str {
    let leaf: &str = key.rsplit('/').next().unwrap_or(key);
    if leaf.ends_with("Mps") || leaf.ends_with("Speed") && leaf.contains("Mps") {
        "m/s"
    } else if leaf.ends_with("Deg") || leaf.ends_with("Degree") || leaf.ends_with("Degree180") || leaf.ends_with("Angle") {
        "\u{b0}"
    } else if leaf.ends_with("Rad") {
        "rad"
    } else if leaf.ends_with("Frame") || leaf.ends_with("Frames") || leaf.ends_with("FrameTime") {
        "frames"
    } else if leaf.ends_with("Sec") || leaf.ends_with("Second") || leaf.ends_with("Seconds") {
        "s"
    } else if leaf.ends_with("Dist") || leaf.ends_with("Distance") || leaf.ends_with("Range") || leaf.ends_with("Radius") || leaf.ends_with("Length") || leaf.ends_with("Height") || leaf.ends_with("Width") {
        "m"
    } else {
        ""
    }
}

pub fn human_class(class: &str) -> Option<(String, String)> {
    if let Some(stem) = class.strip_suffix(".module") {
        let last: &str = stem.rsplit('.').next().unwrap_or(stem);
        let clean: &str = last
            .strip_prefix("Execute")
            .or_else(|| last.strip_prefix("OneShot"))
            .or_else(|| last.strip_prefix("Oneshot"))
            .or_else(|| last.strip_prefix("Selector"))
            .unwrap_or(last);
        let title: String = human(clean);
        let says: String = format!("Shared module ({stem})");
        return Some((title, says));
    }
    let (body, kind_desc): (&str, &str) = if let Some(b) = class.strip_prefix("Execute") {
        (b, "Continuous action step")
    } else if let Some(b) = class.strip_prefix("OneShot").or_else(|| class.strip_prefix("Oneshot")) {
        (b, "One-shot action step")
    } else if let Some(b) = class.strip_prefix("Selector") {
        (b, "Branching condition")
    } else if let Some(b) = class.strip_prefix("Query") {
        (b, "Value query")
    } else {
        return None;
    };
    if body.is_empty() {
        return None;
    }
    let title: String = human(body);
    let title: String = if kind_desc == "Branching condition" && !title.ends_with('?') { format!("{title}?") } else { title };
    Some((title, kind_desc.to_string()))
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

pub struct BbEntry {
    pub bb_type: usize,
    pub type_idx: usize,
    pub key: String,
    pub ty_name: &'static str,
    pub value: J,
    pub editable: bool,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

fn i32_at(b: &[u8], o: usize) -> Option<i32> {
    Some(i32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

fn f32_at(b: &[u8], o: usize) -> Option<f32> {
    Some(f32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

fn vec3_json(b: &[u8], o: usize) -> Option<J> {
    let x: f64 = f64::from(f32_at(b, o)?);
    let y: f64 = f64::from(f32_at(b, o + 4)?);
    let z: f64 = f64::from(f32_at(b, o + 8)?);
    Some(J::Arr(vec![num(x), num(y), num(z)]))
}

pub fn bb_entries(a: &Ainb) -> Vec<BbEntry> {
    let Some(head) = a.bb.get(..BB_HEAD) else {
        return Vec::new();
    };
    let mut counts: [usize; BB_TYPES] = [0; BB_TYPES];
    let mut total: usize = 0;
    for t in 0..BB_TYPES {
        counts[t] = u16::from_le_bytes([head[t * 8], head[t * 8 + 1]]) as usize;
        total += counts[t];
    }
    let val_base: usize = BB_HEAD + total * 8;
    let mut out: Vec<BbEntry> = Vec::new();
    let mut row_idx: usize = 0;
    let mut val_off: usize = 0;
    for t in 0..BB_TYPES {
        let sz: usize = BB_SIZES[t];
        for idx in 0..counts[t] {
            let Some(row) = a.bb.get(BB_HEAD + row_idx * 8..BB_HEAD + row_idx * 8 + 8) else {
                return out;
            };
            let w: u32 = u32::from_le_bytes([row[0], row[1], row[2], row[3]]);
            let key: String = a.s(w & 0x3f_ffff).to_string();
            let off: usize = val_base + val_off;
            let (ty_name, value, editable): (&'static str, J, bool) = if sz == 0 || off + sz > a.bb.len() {
                ("ptr", J::Null, false)
            } else {
                match t {
                    0 => ("str", u32_at(&a.bb, off).map_or(J::Null, |o| J::from(a.s(o))), true),
                    1 => ("s32", i32_at(&a.bb, off).map_or(J::Null, |v| J::Int(i64::from(v))), true),
                    2 => ("u32", u32_at(&a.bb, off).map_or(J::Null, |v| J::Int(i64::from(v))), false),
                    3 => ("f32", f32_at(&a.bb, off).map_or(J::Null, |v| num(f64::from(v))), true),
                    4 => ("bool", u32_at(&a.bb, off).map_or(J::Null, |v| J::Bool(v != 0)), true),
                    5 => ("vec3", vec3_json(&a.bb, off).unwrap_or(J::Null), false),
                    _ => ("ptr", J::Null, false),
                }
            };
            out.push(BbEntry { bb_type: t, type_idx: idx, key, ty_name, value, editable });
            row_idx += 1;
            val_off += sz;
        }
    }
    out
}

fn input_bb_type(k: usize) -> Option<usize> {
    match k {
        0 => Some(1),
        1 => Some(4),
        2 => Some(3),
        3 => Some(0),
        4 => Some(5),
        5 => Some(6),
        _ => None,
    }
}

fn bb_key_for_input<'a>(bbs: &'a [BbEntry], k: usize, flags: u32) -> Option<&'a str> {
    if flags & LINKED == 0 {
        return None;
    }
    let bb_t: usize = input_bb_type(k)?;
    let idx: usize = (flags & 0xffff) as usize;
    bbs.iter().find(|e| e.bb_type == bb_t && e.type_idx == idx).map(|e| e.key.as_str())
}

fn slot_scalar(a: &Ainb, s: &ASlot) -> Option<J> {
    match s.k {
        0 => i32_at(&s.val, 0).map(|v| J::Int(i64::from(v))),
        1 => u32_at(&s.val, 0).map(|v| J::Bool(v != 0)),
        2 => f32_at(&s.val, 0).map(|v| num(f64::from(v))),
        3 => u32_at(&s.val, 0).map(|o| J::from(a.s(o))),
        4 => vec3_json(&s.val, 0),
        _ => None,
    }
}

fn auto_label(a: &Ainb, el: usize, names: &Names, slot_name: &str) -> (String, String) {
    let class: String = node_class(a, el);
    for q in names.questions_for(&class) {
        if let Some(v) = q.values.iter().find(|v| v.key == slot_name) {
            return (v.name.clone(), v.unit.clone());
        }
    }
    (human(slot_name), infer_unit(slot_name).to_string())
}

fn covered(already: &[Fd], el: usize, name: &str) -> bool {
    already.iter().any(|f| f.key == name || f.set.as_ref().is_some_and(|(n, v)| *n == el && v == name))
}

fn blank_fd(key: &str, name: String, unit: String, value: J) -> Fd {
    Fd {
        key: key.to_string(),
        name,
        unit,
        value,
        choices: Vec::new(),
        fixed: None,
        read_only: None,
        not_tried: true,
        tried: "no".to_string(),
        set: None,
        note: None,
        scale: 1.0,
    }
}

pub fn auto_fields(a: &Ainb, el: usize, names: &Names, already: &[Fd], instance_keys: &BS<String>) -> Vec<Fd> {
    if el >= a.els.len() {
        return Vec::new();
    }
    let [props, ins, _]: [Vec<ASlot>; 3] = a.slots(el);
    let bbs: Vec<BbEntry> = bb_entries(a);
    let mut scalar_counts: BM<&str, usize> = BM::new();
    for s in props.iter().chain(ins.iter()) {
        if s.k < 4 {
            *scalar_counts.entry(s.name).or_insert(0) += 1;
        }
    }
    let mut seen: BS<String> = BS::new();
    let mut out: Vec<Fd> = Vec::new();
    for p in &props {
        if covered(already, el, p.name) || !seen.insert(p.name.to_string()) {
            continue;
        }
        let (label, unit): (String, String) = auto_label(a, el, names, p.name);
        if p.k >= 4 {
            let mut d: Fd = blank_fd(p.name, label, unit, slot_scalar(a, p).unwrap_or(J::Null));
            d.read_only = Some(if p.k == 4 { WHY_VEC3 } else { WHY_POINTER }.to_string());
            out.push(d);
            continue;
        }
        let Some(v) = slot_scalar(a, p) else {
            continue;
        };
        let mut d: Fd = blank_fd(p.name, label, unit, v);
        if scalar_counts.get(p.name).copied().unwrap_or(0) > 1 {
            d.read_only = Some(WHY_AMBIGUOUS.to_string());
        } else {
            d.set = Some((el, p.name.to_string()));
        }
        out.push(d);
    }
    for x in &ins {
        if covered(already, el, x.name) || !seen.insert(x.name.to_string()) {
            continue;
        }
        let (label, unit): (String, String) = auto_label(a, el, names, x.name);
        if x.k >= 4 {
            let mut d: Fd = blank_fd(x.name, label, unit, if x.src < 0 && x.flags & LINKED == 0 { slot_scalar(a, x).unwrap_or(J::Null) } else { J::Null });
            d.read_only = Some(if x.k == 4 { WHY_VEC3 } else { WHY_POINTER }.to_string());
            out.push(d);
            continue;
        }
        if x.src >= 0 && (x.src as usize) < a.els.len() {
            let mut d: Fd = blank_fd(x.name, label, String::new(), J::Null);
            d.read_only = Some(format!("Another card feeds this value: {}.", feeder(a, names, x.src as usize)));
            out.push(d);
            continue;
        }
        if x.src <= -100 {
            let mut d: Fd = blank_fd(x.name, label, unit, J::Null);
            d.read_only = Some(WHY_MULTI_FED.to_string());
            out.push(d);
            continue;
        }
        if x.flags & LINKED != 0 {
            let bb_key: Option<&str> = bb_key_for_input(&bbs, x.k, x.flags);
            let mut d: Fd = blank_fd(x.name, label, unit, J::Null);
            if bb_key.is_some_and(|k| instance_keys.contains(k)) {
                d.read_only = Some(WHY_INSTANCE_PARAM.to_string());
            } else if scalar_counts.get(x.name).copied().unwrap_or(0) > 1 {
                d.read_only = Some(WHY_AMBIGUOUS.to_string());
            } else {
                d.fixed = Some("The game reads it from his own file. Setting it here makes it a fixed value.".to_string());
                d.set = Some((el, x.name.to_string()));
            }
            out.push(d);
            continue;
        }
        let Some(v) = slot_scalar(a, x) else {
            continue;
        };
        let mut d: Fd = blank_fd(x.name, label, unit, v);
        if scalar_counts.get(x.name).copied().unwrap_or(0) > 1 {
            d.read_only = Some(WHY_AMBIGUOUS.to_string());
        } else {
            d.set = Some((el, x.name.to_string()));
        }
        out.push(d);
    }
    let class: String = node_class(a, el);
    for d in &mut out {
        if d.note.is_none()
            && let Some(stat) = stats::ainb(&class, &d.key)
        {
            d.note = Some(stat.to_string());
        }
    }
    out
}

pub fn action_root_fields(a: &Ainb, row_name: &str) -> Vec<Fd> {
    let el: usize = match a.cmd_root(row_name) {
        Some(i) => i,
        None => {
            let hits: Vec<usize> = a.find_els(row_name);
            match hits.as_slice() {
                [one] => *one,
                _ => return Vec::new(),
            }
        }
    };
    let [props, ins, _]: [Vec<ASlot>; 3] = a.slots(el);
    let mut seen: BS<String> = BS::new();
    let mut out: Vec<Fd> = Vec::new();
    for p in &props {
        if !seen.insert(p.name.to_string()) {
            continue;
        }
        if p.k >= 4 {
            let mut d: Fd = blank_fd(p.name, human(p.name), String::new(), slot_scalar(a, p).unwrap_or(J::Null));
            d.read_only = Some(if p.k == 4 { WHY_VEC3 } else { WHY_POINTER }.to_string());
            out.push(d);
            continue;
        }
        let Some(v) = slot_scalar(a, p) else {
            continue;
        };
        let mut d: Fd = blank_fd(p.name, human(p.name), String::new(), v);
        if p.name == "RotateAngularSpeedRad" {
            d.not_tried = false;
            d.tried = "no effect".to_string();
            d.read_only = Some(WHY_NO_EFFECT.to_string());
        } else {
            d.set = Some((el, p.name.to_string()));
        }
        out.push(d);
    }
    for x in &ins {
        if !seen.insert(x.name.to_string()) {
            continue;
        }
        if x.k >= 4 {
            let mut d: Fd = blank_fd(x.name, human(x.name), String::new(), J::Null);
            d.read_only = Some(if x.k == 4 { WHY_VEC3 } else { WHY_POINTER }.to_string());
            out.push(d);
            continue;
        }
        if (x.src >= 0 && (x.src as usize) < a.els.len()) || x.src <= -100 {
            let mut d: Fd = blank_fd(x.name, human(x.name), String::new(), J::Null);
            d.read_only = Some(WHY_MULTI_FED.to_string());
            out.push(d);
            continue;
        }
        let mut d: Fd = if x.flags & LINKED != 0 {
            let mut fd: Fd = blank_fd(x.name, human(x.name), String::new(), J::Null);
            fd.fixed = Some("The game reads it from his own file. Setting it here makes it a fixed value.".to_string());
            fd
        } else {
            let Some(v) = slot_scalar(a, x) else {
                continue;
            };
            blank_fd(x.name, human(x.name), String::new(), v)
        };
        if x.name == "RotateAngularSpeedRad" {
            d.not_tried = false;
            d.tried = "no effect".to_string();
            d.read_only = Some(WHY_NO_EFFECT.to_string());
        } else {
            d.set = Some((el, x.name.to_string()));
        }
        out.push(d);
    }
    let class: String = node_class(a, el);
    for d in &mut out {
        if d.note.is_none()
            && let Some(stat) = stats::ainb(&class, &d.key)
        {
            d.note = Some(stat.to_string());
        }
    }
    out
}

pub fn action_root_rows(a: &Ainb) -> Vec<(String, Vec<Fd>)> {
    let mut out: Vec<(String, Vec<Fd>)> = Vec::new();
    let mut o: usize = 0;
    while o + 0x18 <= a.cmds.len() {
        if let Some(off) = u32_at(&a.cmds, o) {
            let name: String = a.s(off).to_string();
            let fs: Vec<Fd> = action_root_fields(a, &name);
            out.push((name, fs));
        }
        o += 0x18;
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::custom_enemies::pack as pk;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn graph_in(es: &[Entry], name: &str) -> Ainb {
        let e: &Entry = es.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("no {name}"));
        Ainb::parse(&e.data).unwrap()
    }

    #[test]
    fn feat_auto_fields_exposes_scalars_and_locks_pointers_fed_and_instance_params() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Moblin_Club")).unwrap()).unwrap();
        let names: Names = Names::load().unwrap();
        let fight: Ainb = graph_in(&es, "AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb");
        let empty: BS<String> = BS::new();
        let fs: Vec<Fd> = auto_fields(&fight, 5, &names, &[], &empty);
        let reach: &Fd = fs.iter().find(|f| f.key == "ConsiderWeaponRange").expect("ConsiderWeaponRange exposed");
        assert!(reach.set.is_some());
        assert!(reach.read_only.is_none());
        assert!(reach.not_tried);
        assert_eq!(reach.tried, "no");
        let val_in: &Fd = fs.iter().find(|f| f.key == "Distance").expect("fed Distance exposed as read-only");
        assert!(val_in.set.is_none());
        assert!(val_in.read_only.as_deref().is_some_and(|s| s.starts_with("Another card feeds")));
        let bbs: Vec<BbEntry> = bb_entries(&fight);
        let range_bb: String = {
            let g: usize = fight.find_in(5, 2, "Range").unwrap();
            let x: Input = fight.input(2, g).unwrap();
            bb_key_for_input(&bbs, 2, x.flags).unwrap().to_string()
        };
        let mut inst: BS<String> = BS::new();
        inst.insert(range_bb);
        let locked: Vec<Fd> = auto_fields(&fight, 5, &names, &[], &inst);
        let range_f: &Fd = locked.iter().find(|f| f.key == "Range").expect("Range present");
        assert_eq!(range_f.read_only.as_deref(), Some(WHY_INSTANCE_PARAM));
        assert!(range_f.set.is_none());
        let swing_name: String = es.iter().find(|e| e.name.to_ascii_lowercase().ends_with(".action.basicattack.module.ainb")).unwrap().name.clone();
        let swing: Ainb = graph_in(&es, &swing_name);
        let mut saw_ptr: bool = false;
        for el in 0..swing.els.len() {
            for f in auto_fields(&swing, el, &names, &[], &empty) {
                if f.read_only.as_deref() == Some(WHY_POINTER) {
                    assert!(f.set.is_none());
                    saw_ptr = true;
                }
            }
        }
        assert!(saw_ptr, "expected at least one pointer slot emitted as read-only with set: None");
    }

    #[test]
    fn feat_action_root_fields_exposes_editable_scalars_and_marks_no_effect() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of("Enemy_Moblin_Club")).unwrap()).unwrap();
        let ar: Ainb = graph_in(&es, "AI/Enemy_Moblin_Club.action.root.ainb");
        let run_fs: Vec<Fd> = action_root_fields(&ar, "Run");
        let speed: &Fd = run_fs.iter().find(|f| f.key == "SpeedMps").expect("Run.SpeedMps exposed");
        assert!(speed.set.is_some());
        assert!(speed.read_only.is_none());
        assert!(speed.not_tried);
        assert_eq!(speed.tried, "no");
        let turn_fs: Vec<Fd> = action_root_fields(&ar, "Turn");
        let ang: &Fd = turn_fs.iter().find(|f| f.key == "RotateAngularSpeedRad").expect("Turn.RotateAngularSpeedRad present");
        assert_eq!(ang.tried, "no effect");
        assert!(!ang.not_tried);
        assert_eq!(ang.read_only.as_deref(), Some(WHY_NO_EFFECT));
        assert!(ang.set.is_none());
        let lerp: &Fd = turn_fs.iter().find(|f| f.key == "RotateLerpRatio").expect("Turn.RotateLerpRatio exposed");
        assert!(lerp.set.is_some());
        assert!(lerp.read_only.is_none());
        let rows: Vec<(String, Vec<Fd>)> = action_root_rows(&ar);
        assert!(rows.iter().any(|(r, fs)| r == "Run" && !fs.is_empty()));
    }

    #[test]
    fn unit_human_preserves_hex_and_does_not_mangle_at() {
        assert_eq!(human("0x1a2b3c4d"), "0x1a2b3c4d");
        assert_eq!(human("LookAtTarget"), "Look at target");
        assert_eq!(human("SpeedMps"), "Speed m/s");
        assert_eq!(human("MaxDist"), "Max distance");
    }

    #[test]
    fn unit_infer_unit_does_not_mislabel_frame_times_or_ratio_percents() {
        assert_eq!(infer_unit("ChangeWaitTimeInSeconds"), "s");
        assert_eq!(infer_unit("TimeoutTimeInSeconds"), "s");
        assert_eq!(infer_unit("BaseFrameTime"), "frames");
        assert_eq!(infer_unit("VanishTime"), "");
        assert_eq!(infer_unit("AfterAttackAnimeTime"), "");
        assert_eq!(infer_unit("DropEquipmentSmashLifePercent"), "");
        assert_eq!(infer_unit("SpeedMps"), "m/s");
        assert_eq!(infer_unit("SightRange"), "m");
        assert_eq!(infer_unit("TurnAngle"), "\u{b0}");
    }

    #[test]
    fn unit_human_class_formats_modules_and_prefixes() {
        let (t, s): (String, String) = human_class("Foo.ExecuteBasicAttack.module").unwrap();
        assert_eq!(t, "Basic attack");
        assert!(s.contains("Foo.ExecuteBasicAttack"));
        let (t2, s2): (String, String) = human_class("SelectorCheckDistance").unwrap();
        assert_eq!(t2, "Check distance?");
        assert_eq!(s2, "Branching condition");
        assert!(human_class("UnknownNode").is_none());
    }
}
