use std::collections::BTreeMap as BM;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::rsizetable::crc32;
use ootrr_core::sarc::{self, Entry};

use crate::byml_json::{to_json, tree};
use crate::files::Files;
use crate::mods::Mod;
use crate::romfs_tree::changes::{Change, members};
use crate::romfs_tree::details::{Facts, routes};
use crate::romfs_tree::preview::{self, Format, format, labels};
use crate::romfs_tree::tree::{Look, archive_in, checked};

const MAX_ROWS: usize = 2000;
const BY_HASH: [&str; 2] = ["Actors", "AiGroups"];

pub fn of(fs: &mut Files, m: &Mod, look: &Look, facts: &Facts, path: &str, i: usize) -> Res<Option<Json>> {
    checked(path)?;
    let (whole, inner): (&str, &str) = archive_in(path, |_| true).unwrap_or((path, ""));
    let old: Option<Vec<u8>> = fs.read_opt(whole)?;
    let new: Option<Vec<u8>> = match m.read(whole)? {
        Some(b) => Some(b),
        None => old.clone(),
    };
    let (a, b): (Option<Vec<u8>>, Option<Vec<u8>>) = (open(fs, old, whole, inner)?, open(fs, new, whole, inner)?);
    let name: &str = if inner.is_empty() { path } else { inner };
    let out: Json = Json::obj().with("path", path.into());
    Ok(Some(match (a, b) {
        (None, None) => return Ok(None),
        (Some(a), Some(b)) if a == b => out.with("same", true.into()),
        (None, Some(b)) => out.with("same", false.into()).with("change", Change::Added.name().into()).with("mod", preview::of(name, &b)),
        (Some(a), None) => out.with("same", false.into()).with("change", Change::Removed.name().into()).with("game", preview::of(name, &a)),
        (Some(a), Some(b)) => {
            let views: Vec<String> = routes(look, facts, path).into_iter().map(|r| format!("{r}&mod={i}")).collect();
            let d: Json = match by_format(path, name, &a, &b, views) {
                Ok(j) => j,
                Err(e) => sums(&a, &b, Some(e.to_string())),
            };
            out.with("same", false.into()).with("change", Change::Changed.name().into()).with("diff", d)
        }
    }))
}

fn open(fs: &mut Files, b: Option<Vec<u8>>, whole: &str, inner: &str) -> Res<Option<Vec<u8>>> {
    let Some(b) = b else {
        return Ok(None);
    };
    let raw: Vec<u8> = if whole.ends_with(".zs") { fs.unpack(&b)? } else { b };
    if inner.is_empty() {
        return Ok(Some(raw));
    }
    Ok(sarc::parse(&raw)?.into_iter().find(|e| e.name == inner).map(|e| e.data))
}

fn by_format(path: &str, name: &str, a: &[u8], b: &[u8], views: Vec<String>) -> Res<Json> {
    Ok(match format(name) {
        Format::Byml => byml(a, b)?,
        Format::Sarc => archive(path, a, b)?,
        Format::Msbt => texts(a, b)?,
        Format::Ainb | Format::Bfevfl => Json::obj()
            .with("kind", "graph".into())
            .with("game", preview::of(name, a))
            .with("mod", preview::of(name, b))
            .with("viewers", Json::strs(views.iter().map(String::as_str))),
        Format::Bntx | Format::Other => sums(a, b, None),
    })
}

fn side(b: &[u8]) -> Json {
    Json::obj().with("size", Json::Int(b.len() as i64)).with("hash", format!("{:08x}", crc32(b)).into())
}

fn sums(a: &[u8], b: &[u8], note: Option<String>) -> Json {
    Json::obj().with("kind", "hex".into()).with("game", side(a)).with("mod", side(b)).with("note", note.map_or(Json::Null, Json::from))
}

fn size(e: Option<&&Entry>) -> Json {
    e.map_or(Json::Null, |e| Json::Int(e.data.len() as i64))
}

fn archive(path: &str, a: &[u8], b: &[u8]) -> Res<Json> {
    let (ga, mb): (Vec<Entry>, Vec<Entry>) = (sarc::parse(a)?, sarc::parse(b)?);
    let (old, new): (BM<&str, &Entry>, BM<&str, &Entry>) = (ga.iter().map(|e| (e.name.as_str(), e)).collect(), mb.iter().map(|e| (e.name.as_str(), e)).collect());
    let rows: Vec<Json> = members(&ga, &mb)
        .into_iter()
        .map(|(n, c)| {
            let (g, m): (Json, Json) = (size(old.get(n.as_str())), size(new.get(n.as_str())));
            Json::obj().with("name", n.as_str().into()).with("path", format!("{path}/{n}").into()).with("change", c.name().into()).with("game", g).with("mod", m)
        })
        .collect();
    Ok(Json::obj().with("kind", "sarc".into()).with("members", Json::Arr(rows)))
}

fn texts(a: &[u8], b: &[u8]) -> Res<Json> {
    let (old, new): (BM<String, String>, BM<String, String>) = (labels(a)?.into_iter().collect(), labels(b)?.into_iter().collect());
    let mut rows: Vec<Json> = Vec::new();
    for l in old.keys().chain(new.keys().filter(|k| !old.contains_key(*k))) {
        let (g, m): (Option<&String>, Option<&String>) = (old.get(l), new.get(l));
        let c: Change = match (g, m) {
            (None, _) => Change::Added,
            (_, None) => Change::Removed,
            (Some(x), Some(y)) if x != y => Change::Changed,
            _ => continue,
        };
        let t = |s: Option<&String>| s.map_or(Json::Null, |s| s.as_str().into());
        rows.push(Json::obj().with("label", l.as_str().into()).with("change", c.name().into()).with("game", t(g)).with("mod", t(m)));
    }
    Ok(Json::obj().with("kind", "msbt".into()).with("labels", Json::Arr(rows)))
}

struct Rows {
    rows: Vec<Json>,
    more: usize,
}

fn byml(a: &[u8], b: &[u8]) -> Res<Json> {
    let (x, y): (Node, Node) = (Byml::parse(a)?.root, Byml::parse(b)?.root);
    let mut out: Rows = Rows { rows: Vec::new(), more: 0 };
    walk("", &x, &y, &mut out);
    Ok(Json::obj().with("kind", "byml".into()).with("keys", Json::Arr(out.rows)).with("more", Json::Int(out.more as i64)))
}

fn key(pre: &str, seg: &str) -> String {
    if pre.is_empty() { seg.to_string() } else { format!("{pre}/{seg}") }
}

fn pair(k: String, a: Option<&Node>, b: Option<&Node>, out: &mut Rows) {
    let c: Change = match (a, b) {
        (Some(a), Some(b)) => return walk(&k, a, b, out),
        (None, _) => Change::Added,
        (_, None) => Change::Removed,
    };
    push(k, c, a, b, out);
}

fn push(k: String, c: Change, a: Option<&Node>, b: Option<&Node>, out: &mut Rows) {
    if out.rows.len() >= MAX_ROWS {
        out.more += 1;
        return;
    }
    let j = |n: Option<&Node>| n.map_or(Json::Null, |n| tree(n, usize::MAX));
    out.rows.push(Json::obj().with("key", k.into()).with("change", c.name().into()).with("game", j(a)).with("mod", j(b)));
}

fn hashed(xs: &[Node]) -> Option<Vec<(String, &Node)>> {
    xs.iter()
        .map(|n| match n {
            Node::Map(m) => m.iter().find(|(k, _)| k == "Hash").map(|(_, h)| (to_json(h).as_str().map_or_else(|| to_json(h).to_string(), str::to_string), n)),
            _ => None,
        })
        .collect()
}

fn walk(k: &str, a: &Node, b: &Node, out: &mut Rows) {
    if a == b {
        return;
    }
    match (a, b) {
        (Node::Map(x), Node::Map(y)) => {
            let old: BM<&str, &Node> = x.iter().map(|(k, v)| (k.as_str(), v)).collect();
            let new: BM<&str, &Node> = y.iter().map(|(k, v)| (k.as_str(), v)).collect();
            for (s, v) in y {
                pair(key(k, s), old.get(s.as_str()).copied(), Some(v), out);
            }
            for (s, v) in x.iter().filter(|(s, _)| !new.contains_key(s.as_str())) {
                pair(key(k, s), Some(v), None, out);
            }
        }
        (Node::Arr(x), Node::Arr(y)) => match (BY_HASH.contains(&k).then(|| hashed(x)).flatten(), BY_HASH.contains(&k).then(|| hashed(y)).flatten()) {
            (Some(hx), Some(hy)) => {
                let old: BM<&str, &Node> = hx.iter().map(|(h, n)| (h.as_str(), *n)).collect();
                let new: BM<&str, &Node> = hy.iter().map(|(h, n)| (h.as_str(), *n)).collect();
                for (h, n) in &hy {
                    pair(key(k, h), old.get(h.as_str()).copied(), Some(n), out);
                }
                for (h, n) in hx.iter().filter(|(h, _)| !new.contains_key(h.as_str())) {
                    pair(key(k, h), Some(n), None, out);
                }
            }
            _ => {
                for i in 0..x.len().max(y.len()) {
                    pair(key(k, &i.to_string()), x.get(i), y.get(i), out);
                }
            }
        },
        _ => push(k.to_string(), Change::Changed, Some(a), Some(b), out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf as PB;
    use std::time::{Duration, Instant};

    use crate::romfs_tree::tree::tests::game;

    fn map(rows: Vec<(&str, Node)>) -> Node {
        Node::Map(rows.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    fn bin(n: Node) -> Vec<u8> {
        Byml { root: n, version: 7, big: false }.write().unwrap()
    }

    fn rows(j: &Json, list: &str) -> Vec<(String, String, Json, Json)> {
        let s = |r: &Json, k: &str| r.get(k).and_then(Json::as_str).unwrap_or("").to_string();
        let first: &str = if list == "labels" { "label" } else if list == "members" { "name" } else { "key" };
        j.get(list).and_then(Json::as_arr).unwrap().iter().map(|r| (s(r, first), s(r, "change"), r.get("game").cloned().unwrap(), r.get("mod").cloned().unwrap())).collect()
    }

    fn row(k: &str, c: &str, g: Json, m: Json) -> (String, String, Json, Json) {
        (k.to_string(), c.to_string(), g, m)
    }

    fn flip(n: &mut Node, at: &mut Vec<String>) -> bool {
        match n {
            Node::Bool(v) => {
                *v = !*v;
                true
            }
            Node::Map(m) => m.iter_mut().any(|(k, v)| {
                at.push(k.clone());
                flip(v, at) || at.pop().is_none()
            }),
            Node::Arr(a) => a.iter_mut().enumerate().any(|(i, v)| {
                at.push(i.to_string());
                flip(v, at) || at.pop().is_none()
            }),
            _ => false,
        }
    }

    fn actor(h: u64, name: &str) -> Node {
        map(vec![("Gyaml", Node::Str(name.into())), ("Hash", Node::U64(h)), ("Translate", Node::Arr(vec![Node::F32(0.0)]))])
    }

    #[test]
    fn feat_a_byml_diff_lists_values_changed_keys_added_and_keys_removed_with_both_sides() {
        let a: Node = map(vec![("Life", map(vec![("Hp", Node::I32(4)), ("Gone", Node::Bool(true))])), ("List", Node::Arr(vec![Node::I32(1), Node::I32(2)]))]);
        let b: Node = map(vec![("Life", map(vec![("Hp", Node::I32(8)), ("New", map(vec![("X", Node::Str("y".into()))]))])), ("List", Node::Arr(vec![Node::I32(1), Node::I32(3), Node::I32(5)]))]);
        let d: Json = byml(&bin(a.clone()), &bin(b)).unwrap();
        assert_eq!(
            rows(&d, "keys"),
            vec![
                row("Life/Hp", "changed", Json::Int(4), Json::Int(8)),
                row("Life/New", "added", Json::Null, Json::Obj(vec![("X".into(), Json::from("y"))])),
                row("Life/Gone", "removed", Json::Bool(true), Json::Null),
                row("List/1", "changed", Json::Int(2), Json::Int(3)),
                row("List/2", "added", Json::Null, Json::Int(5)),
            ]
        );
        assert_eq!(byml(&bin(a.clone()), &bin(a)).unwrap().get("keys"), Some(&Json::Arr(Vec::new())));
    }

    #[test]
    fn feat_a_byml_diff_shows_the_first_2000_changed_keys_and_counts_the_rest() {
        let side = |v: i32| Node::Map((0..2005).map(|i| (format!("k{i:04}"), Node::I32(v))).collect());
        let d: Json = byml(&bin(side(0)), &bin(side(1))).unwrap();
        let keys: Vec<(String, String, Json, Json)> = rows(&d, "keys");
        assert_eq!((keys.len(), d.get("more").and_then(Json::as_i64)), (2000, Some(5)));
        assert_eq!((keys[1999].0.as_str(), keys[1999].1.as_str()), ("k1999", "changed"));
    }

    #[test]
    fn feat_an_actor_inserted_mid_array_is_one_added_entry() {
        let a: Node = map(vec![("Actors", Node::Arr(vec![actor(1, "A"), actor(2, "B"), actor(3, "C")])), ("Other", Node::Arr(vec![actor(1, "A")]))]);
        let b: Node = map(vec![("Actors", Node::Arr(vec![actor(1, "A"), actor(9, "N"), actor(2, "B"), actor(3, "C")])), ("Other", Node::Arr(vec![actor(1, "A")]))]);
        let d: Json = byml(&bin(a), &bin(b)).unwrap();
        let got: Vec<(String, String, Json, Json)> = rows(&d, "keys");
        assert_eq!(got.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect::<Vec<(&str, &str)>>(), [("Actors/9", "added")]);
        assert_eq!(got[0].3.get("Gyaml"), Some(&Json::from("N")));
        let c: Node = map(vec![("Actors", Node::Arr(vec![actor(1, "A"), actor(3, "C")])), ("AiGroups", Node::Arr(vec![actor(5, "G")]))]);
        let e: Node = map(vec![("Actors", Node::Arr(vec![actor(3, "Z")])), ("AiGroups", Node::Arr(vec![actor(5, "H")]))]);
        let keys: Vec<(String, String)> = rows(&byml(&bin(c), &bin(e)).unwrap(), "keys").into_iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(keys, [("Actors/3/Gyaml".to_string(), "changed".to_string()), ("Actors/1".into(), "removed".into()), ("AiGroups/5/Gyaml".into(), "changed".into())]);
    }

    #[test]
    fn feat_an_archive_diff_lists_changed_members_with_sizes_and_their_own_paths() {
        let w = |rows: &[(&str, &[u8])]| sarc::write(&rows.iter().map(|(n, d)| Entry { name: n.to_string(), data: d.to_vec() }).collect::<Vec<Entry>>()).unwrap();
        let a: Vec<u8> = w(&[("A/same.bgyml", b"1"), ("A/x.ainb", b"22"), ("B/gone.bgyml", b"3")]);
        let b: Vec<u8> = w(&[("A/same.bgyml", b"1"), ("A/x.ainb", b"222"), ("C/new.bgyml", b"4444")]);
        let d: Json = archive("Pack/Actor/X.pack.zs", &a, &b).unwrap();
        assert_eq!(
            rows(&d, "members"),
            vec![row("A/x.ainb", "changed", Json::Int(2), Json::Int(3)), row("B/gone.bgyml", "removed", Json::Int(1), Json::Null), row("C/new.bgyml", "added", Json::Null, Json::Int(4))]
        );
        let paths: Vec<&str> = d.get("members").and_then(Json::as_arr).unwrap().iter().filter_map(|r| r.get("path").and_then(Json::as_str)).collect();
        assert_eq!(paths, ["Pack/Actor/X.pack.zs/A/x.ainb", "Pack/Actor/X.pack.zs/B/gone.bgyml", "Pack/Actor/X.pack.zs/C/new.bgyml"]);
    }

    #[test]
    fn feat_a_text_diff_lists_each_label_whose_text_changed() {
        use ootrr_core::msbt::{self, Label, Msbt, Sec};
        let m = |rows: &[(&str, &str)]| -> Vec<u8> {
            let lbl: Vec<Vec<Label>> = vec![rows.iter().enumerate().map(|(i, (n, _))| Label { name: n.to_string(), idx: i as u32 }).collect()];
            let txt: Vec<Vec<u8>> = rows.iter().map(|(_, t)| msbt::encode(&[msbt::Tok::Text(t.to_string())], false).unwrap()).collect();
            Msbt { be: false, unk_a: [0, 0], enc: 0, ver: 3, unk_b: [0, 0], pad: [0; 10], secs: vec![Sec::Lbl(lbl), Sec::Txt(txt)] }.write().unwrap()
        };
        let d: Json = texts(&m(&[("A", "same"), ("B", "old"), ("C", "gone")]), &m(&[("A", "same"), ("B", "new"), ("D", "more")])).unwrap();
        assert_eq!(
            rows(&d, "labels"),
            vec![row("B", "changed", Json::from("old"), Json::from("new")), row("C", "removed", Json::from("gone"), Json::Null), row("D", "added", Json::Null, Json::from("more"))]
        );
    }

    #[test]
    fn feat_other_files_and_unreadable_bymls_compare_by_size_and_hash() {
        let d: Json = by_format("Phive/x.phsh.zs", "Phive/x.phsh.zs", b"abc", b"abcd", Vec::new()).unwrap();
        let side = |s: &str| (d.get(s).and_then(|j| j.get("size")).and_then(Json::as_i64), d.get(s).and_then(|j| j.get("hash")).and_then(Json::as_str).map(str::to_string));
        assert_eq!((d.get("kind").and_then(Json::as_str), side("game"), side("mod")), (Some("hex"), (Some(3), Some("352441c2".to_string())), (Some(4), Some("ed82cd11".to_string()))));
        assert_eq!(d.get("note"), Some(&Json::Null));
        let mut bad: Vec<u8> = bin(map(vec![("A", Node::I32(1))]));
        let at: usize = u32::from_le_bytes([bad[12], bad[13], bad[14], bad[15]]) as usize;
        bad[at + 7] = 0x29;
        let e: Json = sums(&bad, &bad, by_format("x.byml", "x.byml", &bad, &bad, Vec::new()).err().map(|e| e.to_string()));
        assert_eq!((e.get("kind").and_then(Json::as_str), e.get("note").and_then(Json::as_str)), (Some("hex"), Some("byml: unsupported node type 0x29")));
    }

    #[test]
    fn feat_a_mod_file_diff_says_same_added_removed_or_changed_by_format() {
        let (d, mut fs, m): (PB, Files, Mod) = crate::romfs_tree::changes::tests::fixture("diff");
        let look: Look = Look { layout: None, kinds: &BM::new(), changes: None, only: false };
        let mut ask = |p: &str| of(&mut fs, &m, &look, &Facts::default(), p, 0).unwrap();
        let get = |j: &Json, k: &str| j.get(k).cloned().unwrap_or(Json::Null);
        let g: Json = ask("Banc/Graveyard/a.bcett.byml.zs").unwrap();
        assert_eq!((get(&g, "change"), rows(&get(&g, "diff"), "keys")), (Json::from("changed"), vec![row("Life", "changed", Json::Int(1), Json::Int(2))]));
        assert_eq!(get(&ask("Tex/t.bntx.zs").unwrap(), "same"), Json::Bool(true));
        assert_eq!(get(&ask("Banc/Other/same.bin").unwrap(), "same"), Json::Bool(true));
        let n: Json = ask("New/n.bin").unwrap();
        assert_eq!((get(&n, "change"), get(&get(&n, "mod"), "kind"), n.get("game")), (Json::from("added"), Json::from("hex"), None));
        let c: Json = ask("Pack/Actor/C.pack.zs/AI/c.ainb").unwrap();
        assert_eq!(get(&c, "change"), Json::from("added"));
        let r: Json = ask("Pack/Actor/A.pack.zs/Component/c.bgyml").unwrap();
        assert_eq!((get(&r, "change"), r.get("mod")), (Json::from("removed"), None));
        let p: Json = get(&ask("Pack/Actor/A.pack.zs").unwrap(), "diff");
        assert_eq!(rows(&p, "members").into_iter().map(|r| (r.0, r.1)).collect::<Vec<(String, String)>>(), [("AI/a.ainb".to_string(), "changed".to_string()), ("Component/c.bgyml".into(), "removed".into())]);
        let ai: Json = get(&ask("Pack/Actor/A.pack.zs/AI/a.ainb").unwrap(), "diff");
        assert_eq!((get(&ai, "kind"), get(&ai, "viewers")), (Json::from("graph"), Json::strs(["#tab=romfs&sub=graph&g=ai:A:AI/a.ainb&mod=0"].into_iter())));
        assert_eq!(get(&ask("Pack/Actor/A.pack.zs/Component/b.bgyml").unwrap(), "same"), Json::Bool(true));
        assert!(ask("Nope/x.bin").is_none());
        for bad in ["../x", "a\\..\\x", "C:x"] {
            assert!(of(&mut fs, &m, &look, &Facts::default(), bad, 0).is_err(), "{bad}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_the_real_game_data_list_with_one_flag_changed_diffs_in_under_two_seconds() {
        let Some(root): Option<PB> = game() else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let mut fs: Files = Files::folder(&root).unwrap();
        let a: Vec<u8> = fs.read_zs("GameData/GameDataList.Product.110.byml.zs").unwrap();
        let mut doc: Byml = Byml::parse(&a).unwrap();
        let mut at: Vec<String> = Vec::new();
        assert!(flip(&mut doc.root, &mut at), "no bool in the data list");
        let b: Vec<u8> = doc.write().unwrap();
        let t: Instant = Instant::now();
        let d: Json = by_format("GameData/GameDataList.Product.110.byml.zs", "GameData/GameDataList.Product.110.byml.zs", &a, &b, Vec::new()).unwrap();
        let took: Duration = t.elapsed();
        println!("{} bytes diffed in {took:?}", a.len());
        assert!(a.len() > 1 << 20);
        println!("flipped {}", at.join("/"));
        assert_eq!(rows(&d, "keys").into_iter().map(|r| (r.0, r.1)).collect::<Vec<(String, String)>>(), [(at.join("/"), "changed".to_string())]);
        assert!(took < Duration::from_secs(2), "{took:?}");
    }
}
