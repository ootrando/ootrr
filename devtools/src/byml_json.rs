use std::collections::BTreeMap as BM;

use ootrr_core::byml::Node;
use ootrr_core::json::Json;

const MAX_FIELDS: usize = 100;

pub fn flatten(n: &Node) -> BM<String, Json> {
    let mut out: BM<String, Json> = BM::new();
    walk(n, "", &mut out);
    out
}

fn walk(n: &Node, prefix: &str, out: &mut BM<String, Json>) {
    if out.len() >= MAX_FIELDS {
        return;
    }
    match n {
        Node::Map(m) => {
            for (k, v) in m {
                let p: String = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                walk(v, &p, out);
            }
        }
        Node::Arr(a) => {
            if a.len() <= 4 && a.iter().all(|x| !matches!(x, Node::Map(_) | Node::Arr(_))) {
                let arr: Vec<Json> = a.iter().map(to_json).collect();
                out.insert(if prefix.is_empty() { "$".into() } else { prefix.into() }, Json::Arr(arr));
            } else {
                for (i, v) in a.iter().take(20).enumerate() {
                    walk(v, &format!("{prefix}[{i}]"), out);
                }
            }
        }
        _ => {
            out.insert(if prefix.is_empty() { "$".into() } else { prefix.into() }, to_json(n));
        }
    }
}

pub fn tree(n: &Node, levels: usize) -> Json {
    match n {
        Node::Map(m) if levels > 0 => Json::Obj(m.iter().map(|(k, v)| (k.clone(), tree(v, levels - 1))).collect()),
        Node::Arr(a) if levels > 0 => Json::Arr(a.iter().map(|v| tree(v, levels - 1)).collect()),
        _ => to_json(n),
    }
}

pub fn to_json(n: &Node) -> Json {
    match n {
        Node::Null => Json::Null,
        Node::Bool(b) => Json::Bool(*b),
        Node::I32(v) => Json::Int(*v as i64),
        Node::U32(v) => Json::Int(*v as i64),
        Node::I64(v) => Json::Int(*v),
        Node::U64(v) => Json::from(v.to_string()),
        Node::F32(v) => Json::Num(((*v as f64) * 10000.0).round() / 10000.0),
        Node::F64(v) => Json::Num((v * 10000.0).round() / 10000.0),
        Node::Str(s) => Json::from(s.as_str()),
        _ => Json::from("..."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rows: Vec<(&str, Node)>) -> Node {
        Node::Map(rows.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    #[test]
    fn feat_scalars_become_json_values() {
        assert_eq!(to_json(&Node::Null), Json::Null);
        assert_eq!(to_json(&Node::Bool(true)), Json::Bool(true));
        assert_eq!(to_json(&Node::I32(-7)), Json::Int(-7));
        assert_eq!(to_json(&Node::U32(7)), Json::Int(7));
        assert_eq!(to_json(&Node::I64(-9)), Json::Int(-9));
        assert_eq!(to_json(&Node::U64(u64::MAX)), Json::from(u64::MAX.to_string()));
        assert_eq!(to_json(&Node::F32(1.23456)), Json::Num(1.2346));
        assert_eq!(to_json(&Node::F64(-0.00004)), Json::Num(-0.0));
        assert_eq!(to_json(&Node::Str("Hp".into())), Json::from("Hp"));
    }

    #[test]
    fn feat_containers_become_a_placeholder_in_to_json() {
        assert_eq!(to_json(&Node::Arr(vec![])), Json::from("..."));
        assert_eq!(to_json(&map(vec![])), Json::from("..."));
    }

    #[test]
    fn feat_tree_keeps_maps_and_arrays_down_to_the_level_limit() {
        let n: Node = map(vec![("A", map(vec![("B", Node::Arr(vec![Node::I32(1)])), ("C", Node::Str("x".into()))]))]);
        let whole: Json = Json::Obj(vec![("A".into(), Json::Obj(vec![("B".into(), Json::Arr(vec![Json::Int(1)])), ("C".into(), Json::from("x"))]))]);
        assert_eq!(tree(&n, usize::MAX), whole);
        let cut: Json = Json::Obj(vec![("A".into(), Json::Obj(vec![("B".into(), Json::from("...")), ("C".into(), Json::from("x"))]))]);
        assert_eq!(tree(&n, 2), cut);
        assert_eq!(tree(&n, 0), Json::from("..."));
    }

    #[test]
    fn feat_flatten_joins_map_keys_with_a_dot() {
        let n: Node = map(vec![
            ("Life", map(vec![("Hp", Node::I32(4)), ("Name", Node::Str("x".into()))])),
            ("On", Node::Bool(false)),
            ("Gone", Node::Null),
        ]);
        let f: BM<String, Json> = flatten(&n);
        let keys: Vec<&str> = f.keys().map(|k| k.as_str()).collect();
        assert_eq!(keys, vec!["Gone", "Life.Hp", "Life.Name", "On"]);
        assert_eq!(f["Life.Hp"], Json::Int(4));
        assert_eq!(f["Life.Name"], Json::from("x"));
        assert_eq!(f["On"], Json::Bool(false));
        assert_eq!(f["Gone"], Json::Null);
    }

    #[test]
    fn feat_flatten_keeps_short_scalar_arrays_whole() {
        let n: Node = map(vec![("Pos", Node::Arr(vec![Node::F32(1.0), Node::F32(2.5), Node::F32(-3.0)]))]);
        let f: BM<String, Json> = flatten(&n);
        assert_eq!(f.len(), 1);
        assert_eq!(f["Pos"], Json::Arr(vec![Json::Num(1.0), Json::Num(2.5), Json::Num(-3.0)]));
    }

    #[test]
    fn feat_flatten_indexes_long_or_nested_arrays() {
        let n: Node = map(vec![
            ("List", Node::Arr((0..5).map(Node::I32).collect())),
            ("Rows", Node::Arr(vec![map(vec![("Id", Node::I32(1))]), map(vec![("Id", Node::I32(2))])])),
        ]);
        let f: BM<String, Json> = flatten(&n);
        assert_eq!(f["List[0]"], Json::Int(0));
        assert_eq!(f["List[4]"], Json::Int(4));
        assert_eq!(f["Rows[0].Id"], Json::Int(1));
        assert_eq!(f["Rows[1].Id"], Json::Int(2));
        assert_eq!(f.len(), 7);
    }

    #[test]
    fn feat_flatten_names_a_root_value_dollar() {
        assert_eq!(flatten(&Node::I32(3))["$"], Json::Int(3));
        assert_eq!(flatten(&Node::Arr(vec![Node::Bool(true)]))["$"], Json::Arr(vec![Json::Bool(true)]));
    }

    #[test]
    fn feat_flatten_stops_at_the_field_and_item_caps() {
        let wide: Node = Node::Map((0..150).map(|i| (format!("k{i:03}"), Node::I32(i))).collect());
        assert_eq!(flatten(&wide).len(), MAX_FIELDS);
        let long: Node = Node::Arr((0..30).map(Node::I32).collect());
        assert_eq!(flatten(&long).len(), 20);
    }
}
