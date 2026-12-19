use super::read::{fail, keys, number, opt_pairs, opt_text, text};
use crate::ainb::{Ainb, Input};
use crate::error::Res;
use crate::json::Json as J;

const F32_K: usize = 2;
const GUID_AT: usize = 0x2c;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    InS32,
    InF32,
    InStr,
    PropF32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expect {
    pub slot: Slot,
    pub name: String,
    pub want: J,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub role: String,
    pub pack: String,
    pub graph: String,
    pub class: String,
    pub el_type: u16,
    pub guid: String,
    pub expect: Vec<Expect>,
    pub note: Option<String>,
}

fn is_guid(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn expect_of(k: &str, v: &J, at: &str) -> Res<Expect> {
    let Some((kind, name)) = k.split_once(':') else {
        return fail(at, format!("expect {k} must look like in.s32:Name"));
    };
    let slot: Slot = match (kind, v) {
        ("in.s32", J::Int(_)) => Slot::InS32,
        ("in.f32", J::Int(_) | J::Num(_)) => Slot::InF32,
        ("in.str", J::Str(_)) => Slot::InStr,
        ("prop.f32", J::Int(_) | J::Num(_)) => Slot::PropF32,
        _ => return fail(at, format!("expect {k} is not one of in.s32, in.f32, in.str, prop.f32 with a matching value")),
    };
    if name.is_empty() {
        return fail(at, format!("expect {k} has no name"));
    }
    Ok(Expect { slot, name: name.to_string(), want: v.clone() })
}

pub fn parse(v: &J, at: &str) -> Res<Source> {
    keys(v, &["role", "pack", "graph", "class", "el_type", "guid", "expect", "note"], at)?;
    let el_type: u16 = match v.get("el_type") {
        None => 0,
        Some(J::Int(n)) if *n >= 1 => match u16::try_from(*n) {
            Ok(t) => t,
            Err(_) => return fail(at, "el_type is out of range"),
        },
        Some(_) => return fail(at, "el_type must be a whole number from 1 up"),
    };
    let guid: String = text(v, "guid", at)?;
    if !is_guid(&guid) {
        return fail(at, format!("guid {guid} is not 32 lower-case hex digits"));
    }
    let mut expect: Vec<Expect> = Vec::new();
    for (k, x) in opt_pairs(v, "expect", at)? {
        expect.push(expect_of(k, x, at)?);
    }
    Ok(Source { role: text(v, "role", at)?, pack: text(v, "pack", at)?, graph: text(v, "graph", at)?, class: text(v, "class", at)?, el_type, guid, expect, note: opt_text(v, "note", at)? })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn f32_in(a: &Ainb, i: usize, name: &str) -> Option<f32> {
    let g: usize = a.find_in(i, F32_K, name)?;
    let x: Input = a.input(F32_K, g)?;
    Some(f32::from_le_bytes([*x.val.first()?, *x.val.get(1)?, *x.val.get(2)?, *x.val.get(3)?]))
}

impl Source {
    pub fn pack_file(&self) -> String {
        format!("Pack/{}.pack.zs", self.pack)
    }

    pub fn find(&self, a: &Ainb) -> Vec<usize> {
        (0..a.els.len())
            .filter(|&i| {
                let same: bool = if self.el_type == 0 { a.el_type(i) == 0 && a.el_name(i) == self.class } else { a.el_type(i) == self.el_type };
                same && a.els[i].get(GUID_AT..GUID_AT + 16).is_some_and(|g| hex(g) == self.guid)
            })
            .collect()
    }

    pub fn check(&self, a: &Ainb) -> Res<usize> {
        let at: String = format!("{} in {} of {}", self.role, self.graph, self.pack);
        let hits: Vec<usize> = self.find(a);
        if hits.len() != 1 {
            return fail(&at, format!("{} {} matches {} nodes, wanted exactly 1", self.class, self.guid, hits.len()));
        }
        let i: usize = hits[0];
        for e in &self.expect {
            let ok: bool = match (e.slot, &e.want) {
                (Slot::InS32, J::Int(n)) => a.in_s32(i, &e.name).map(i64::from) == Some(*n),
                (Slot::InStr, J::Str(s)) => a.in_str(i, &e.name) == Some(s.as_str()),
                (Slot::InF32, w) => f32_in(a, i, &e.name).zip(number(w)).is_some_and(|(g, w)| (f64::from(g) - w).abs() < 1e-3),
                (Slot::PropF32, w) => a.prop_f32(i, &e.name).zip(number(w)).is_some_and(|(g, w)| (f64::from(g) - w).abs() < 1e-3),
                _ => false,
            };
            if !ok {
                return fail(&at, format!("node {i} {}: {:?} {} is not {:?}", self.class, e.slot, e.name, e.want));
            }
        }
        Ok(i)
    }
}
