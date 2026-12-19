use crate::json::Json as J;

const KNOWN: [&str; 16] = [
    "$schema",
    "$defs",
    "$ref",
    "title",
    "description",
    "type",
    "enum",
    "const",
    "required",
    "properties",
    "additionalProperties",
    "items",
    "minItems",
    "uniqueItems",
    "minLength",
    "minimum",
];

fn is_type(v: &J, t: &str) -> bool {
    matches!((t, v), ("object", J::Obj(_)) | ("array", J::Arr(_)) | ("string", J::Str(_)) | ("boolean", J::Bool(_)) | ("null", J::Null) | ("number", J::Int(_) | J::Num(_)) | ("integer", J::Int(_)))
}

fn at_least(v: &J, floor: f64) -> bool {
    match v {
        J::Int(n) => *n as f64 >= floor,
        J::Num(n) => *n >= floor,
        _ => true,
    }
}

pub fn validate(v: &J, s: &J) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    walk(v, s, s, "", &mut out);
    out
}

fn walk(v: &J, s: &J, root: &J, at: &str, out: &mut Vec<String>) {
    let Some(keys) = s.as_obj() else {
        out.push(format!("{at}: the schema here is not an object"));
        return;
    };
    for (k, _) in keys {
        if !KNOWN.contains(&k.as_str()) {
            out.push(format!("{at}: the schema uses {k}, which this check does not know"));
        }
    }
    if let Some(r) = s.get("$ref").and_then(J::as_str) {
        let mut t: &J = root;
        for part in r.trim_start_matches("#/").split('/') {
            match t.get(part) {
                Some(x) => t = x,
                None => {
                    out.push(format!("{at}: bad $ref {r}"));
                    return;
                }
            }
        }
        walk(v, t, root, at, out);
    }
    if let Some(t) = s.get("type") {
        let ok: bool = match t {
            J::Str(x) => is_type(v, x),
            J::Arr(xs) => xs.iter().filter_map(J::as_str).any(|x| is_type(v, x)),
            _ => false,
        };
        if !ok {
            out.push(format!("{at}: wrong type, wanted {t:?}"));
            return;
        }
    }
    if let Some(J::Arr(es)) = s.get("enum")
        && !es.contains(v)
    {
        out.push(format!("{at}: {v:?} is not one of the allowed values"));
    }
    if let Some(c) = s.get("const")
        && c != v
    {
        out.push(format!("{at}: {v:?} is not the constant {c:?}"));
    }
    if let (J::Str(x), Some(n)) = (v, s.get("minLength").and_then(J::as_i64))
        && (x.chars().count() as i64) < n
    {
        out.push(format!("{at}: shorter than {n}"));
    }
    if let Some(m) = s.get("minimum").and_then(J::as_f64)
        && !at_least(v, m)
    {
        out.push(format!("{at}: {v:?} is below {m}"));
    }
    if let J::Arr(xs) = v {
        if let Some(n) = s.get("minItems").and_then(J::as_i64)
            && (xs.len() as i64) < n
        {
            out.push(format!("{at}: fewer than {n} items"));
        }
        if s.get("uniqueItems").and_then(J::as_bool) == Some(true) {
            for i in 0..xs.len() {
                if xs[i + 1..].contains(&xs[i]) {
                    out.push(format!("{at}: item {i} is repeated"));
                }
            }
        }
        if let Some(it) = s.get("items") {
            for (i, x) in xs.iter().enumerate() {
                walk(x, it, root, &format!("{at}/{i}"), out);
            }
        }
    }
    if let J::Obj(fs) = v {
        if let Some(J::Arr(req)) = s.get("required") {
            for r in req.iter().filter_map(J::as_str) {
                if v.get(r).is_none() {
                    out.push(format!("{at}: missing field {r}"));
                }
            }
        }
        for (k, x) in fs {
            let p: Option<&J> = s.get("properties").and_then(|ps| ps.get(k));
            match (p, s.get("additionalProperties")) {
                (Some(ps), _) => walk(x, ps, root, &format!("{at}/{k}"), out),
                (None, Some(J::Bool(false))) => out.push(format!("{at}: unexpected field {k}")),
                (None, Some(extra @ J::Obj(_))) => walk(x, extra, root, &format!("{at}/{k}"), out),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn j(t: &str) -> J {
        json::parse(t).unwrap()
    }

    #[test]
    fn the_check_finds_a_missing_field_a_wrong_type_an_extra_field_and_an_unknown_keyword() {
        let s: J = j(r#"{"type": "object", "additionalProperties": false, "required": ["a"], "properties": {"a": {"type": "integer"}}}"#);
        assert!(validate(&j(r#"{"a": 1}"#), &s).is_empty());
        assert_eq!(validate(&j("{}"), &s).len(), 1);
        assert_eq!(validate(&j(r#"{"a": "x"}"#), &s).len(), 1);
        assert_eq!(validate(&j(r#"{"a": 1, "b": 2}"#), &s).len(), 1);
        assert_eq!(validate(&j("1"), &j(r#"{"pattern": "x"}"#)).len(), 1);
    }
}
