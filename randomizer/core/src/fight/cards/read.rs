use std::fmt::Display as D;

use crate::error::{Error as E, Res};
use crate::json::Json as J;

pub fn fail<T>(at: &str, what: impl D) -> Res<T> {
    Err(E::Msg(format!("{at}: {what}")))
}

pub fn field<'a>(v: &'a J, k: &str, at: &str) -> Res<&'a J> {
    match v.get(k) {
        Some(x) => Ok(x),
        None => fail(at, format!("field {k} is missing")),
    }
}

pub fn keys(v: &J, ok: &[&str], at: &str) -> Res<()> {
    let Some(m) = v.as_obj() else {
        return fail(at, "expected an object");
    };
    for (k, _) in m {
        if !ok.contains(&k.as_str()) {
            return fail(at, format!("unknown field {k}"));
        }
    }
    Ok(())
}

pub fn text(v: &J, k: &str, at: &str) -> Res<String> {
    match field(v, k, at)?.as_str() {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => fail(at, format!("field {k} must be a non-empty string")),
    }
}

pub fn opt_text(v: &J, k: &str, at: &str) -> Res<Option<String>> {
    match v.get(k) {
        None => Ok(None),
        Some(x) => match x.as_str() {
            Some(s) if !s.is_empty() => Ok(Some(s.to_string())),
            _ => fail(at, format!("field {k} must be a non-empty string")),
        },
    }
}

pub fn flag(v: &J, k: &str, at: &str) -> Res<bool> {
    match field(v, k, at)?.as_bool() {
        Some(b) => Ok(b),
        None => fail(at, format!("field {k} must be true or false")),
    }
}

pub fn opt_flag(v: &J, k: &str, at: &str) -> Res<bool> {
    match v.get(k) {
        None => Ok(false),
        Some(_) => flag(v, k, at),
    }
}

pub fn int(v: &J, k: &str, at: &str) -> Res<i64> {
    match field(v, k, at)? {
        J::Int(n) => Ok(*n),
        _ => fail(at, format!("field {k} must be a whole number")),
    }
}

pub fn list<'a>(v: &'a J, k: &str, at: &str) -> Res<&'a [J]> {
    match field(v, k, at)?.as_arr() {
        Some(a) => Ok(a),
        None => fail(at, format!("field {k} must be a list")),
    }
}

pub fn opt_list<'a>(v: &'a J, k: &str, at: &str) -> Res<&'a [J]> {
    match v.get(k) {
        None => Ok(&[]),
        Some(_) => list(v, k, at),
    }
}

pub fn pairs<'a>(v: &'a J, k: &str, at: &str) -> Res<&'a [(String, J)]> {
    match field(v, k, at)?.as_obj() {
        Some(m) => Ok(m),
        None => fail(at, format!("field {k} must be an object")),
    }
}

pub fn opt_pairs<'a>(v: &'a J, k: &str, at: &str) -> Res<&'a [(String, J)]> {
    match v.get(k) {
        None => Ok(&[]),
        Some(_) => pairs(v, k, at),
    }
}

pub fn strings(v: &J, k: &str, at: &str) -> Res<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for x in list(v, k, at)? {
        match x.as_str() {
            Some(s) if !s.is_empty() => out.push(s.to_string()),
            _ => return fail(at, format!("field {k} must hold non-empty strings")),
        }
    }
    Ok(out)
}

pub fn number(v: &J) -> Option<f64> {
    match v {
        J::Int(n) => Some(*n as f64),
        J::Num(n) => Some(*n),
        _ => None,
    }
}

pub fn small(v: &J, k: &str, at: &str) -> Res<u32> {
    match u32::try_from(int(v, k, at)?) {
        Ok(n) => Ok(n),
        Err(_) => fail(at, format!("field {k} is out of range")),
    }
}
