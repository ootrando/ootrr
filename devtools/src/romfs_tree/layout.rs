use std::collections::BTreeMap as BM;
use std::path::Path as P;

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};

#[derive(Debug, Clone)]
pub struct Row {
    pub path: String,
    pub description: String,
    pub format: Option<String>,
    pub source: Option<String>,
    pub edited_by: Option<String>,
    pub name: String,
    pub viewers: Option<Vec<String>>,
    pub count: u64,
    pub folders: Option<Vec<String>>,
    pub examples: Option<Vec<String>>,
}

#[derive(Debug)]
pub struct Layout {
    pub json: Json,
    pub rows: Vec<Row>,
}

const BUILTIN: &str = include_str!("../../data/romfs-layout.json");

impl Layout {
    pub fn builtin() -> Res<Layout> {
        Layout::parse(BUILTIN).map_err(|e| Error::Msg(format!("romfs-layout.json: {e}")))
    }

    pub fn load(p: &P) -> Res<Layout> {
        let at = |e: Error| Error::Msg(format!("{}: {e}", p.display()));
        let t: String = std::fs::read_to_string(p).map_err(|e| at(e.into()))?;
        Layout::parse(&t).map_err(at)
    }

    fn parse(t: &str) -> Res<Layout> {
        let j: Json = json::parse(t)?;
        let rows: Vec<Row> = j.get("rows").and_then(Json::as_arr).ok_or_else(|| Error::Msg("no rows list".into()))?.iter().enumerate().map(|(i, r)| row(i, r)).collect::<Res<Vec<Row>>>()?;
        let name_rules: BM<String, String> = map(&j, "name_rules")?;
        if let Some(r) = rows.iter().find(|r| !name_rules.contains_key(&r.name)) {
            return Err(Error::Msg(format!("row \"{}\": name \"{}\" is not in name_rules", r.path, r.name)));
        }
        let keys: BM<String, String> = map(&j, "viewer_keys")?;
        for r in &rows {
            let bad: Option<String> = r.viewers.iter().flatten().flat_map(|v| v.split('{').skip(1)).map(|s| format!("{{{}}}", s.split('}').next().unwrap_or(s))).find(|k| !keys.contains_key(k));
            if let Some(k) = bad {
                return Err(Error::Msg(format!("row \"{}\": viewer placeholder {k} is not in viewer_keys", r.path)));
            }
        }
        Ok(Layout { rows, json: j })
    }

    pub fn row_for(&self, folder: &str) -> Option<&Row> {
        let find = |k: &str| self.rows.iter().find(|r| r.path == k);
        find(folder).or_else(|| if folder.is_empty() { None } else { find(&format!("{}/*", parent(folder))) })
    }
}

fn parent(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |x| x.0)
}

fn map(j: &Json, k: &str) -> Res<BM<String, String>> {
    let bad = || Error::Msg(format!("{k} is not a map of text"));
    j.get(k).and_then(Json::as_obj).ok_or_else(bad)?.iter().map(|(n, v)| v.as_str().map(|s| (n.clone(), s.to_string())).ok_or_else(bad)).collect()
}

fn text(i: usize, r: &Json, k: &str) -> Res<Option<String>> {
    match r.get(k) {
        None => Ok(None),
        Some(v) => v.as_str().map(|s| Some(s.to_string())).ok_or_else(|| Error::Msg(format!("row {i}: {k} is not text"))),
    }
}

fn list(i: usize, r: &Json, k: &str) -> Res<Option<Vec<String>>> {
    match r.get(k) {
        None => Ok(None),
        Some(v) => v.as_arr().and_then(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect::<Option<Vec<String>>>()).map(Some).ok_or_else(|| Error::Msg(format!("row {i}: {k} is not a list of text"))),
    }
}

fn row(i: usize, r: &Json) -> Res<Row> {
    let need = |k: &str| text(i, r, k)?.ok_or_else(|| Error::Msg(format!("row {i}: no {k}")));
    let count: i64 = r.get("count").and_then(Json::as_i64).ok_or_else(|| Error::Msg(format!("row {i}: no count")))?;
    Ok(Row {
        path: need("path")?,
        description: need("description")?,
        format: text(i, r, "format")?,
        source: text(i, r, "source")?,
        edited_by: text(i, r, "edited_by")?,
        name: need("name")?,
        viewers: list(i, r, "viewers")?,
        count: u64::try_from(count).map_err(|_| Error::Msg(format!("row {i}: count is negative")))?,
        folders: list(i, r, "folders")?,
        examples: list(i, r, "examples")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;

    const SMALL: &str = r##"{"name_rules":{"default":"d","banc_map":"m"},"viewer_keys":{"{path}":"p","{map}":"m"},"rows":[
        {"path":"","description":"root","name":"default","count":0},
        {"path":"Banc","description":"maps","name":"default","count":0},
        {"path":"Banc/*","description":"one map","name":"banc_map","count":5,"folders":["Graveyard"]},
        {"path":"Banc/DreamWorld","description":"dream","name":"banc_map","count":1,"viewers":["#map={map}"]},
        {"path":"Component","description":"components","name":"default","count":0},
        {"path":"Component/*","description":"one component","name":"default","count":3}
    ]}"##;

    fn path_of(l: &Layout, folder: &str) -> Option<String> {
        l.row_for(folder).map(|r| r.path.clone())
    }

    #[test]
    fn feat_a_folder_gets_its_own_row_before_its_parents_star_row() {
        let l: Layout = Layout::parse(SMALL).unwrap();
        assert_eq!(path_of(&l, "Banc/Graveyard").as_deref(), Some("Banc/*"));
        assert_eq!(path_of(&l, "Banc/DreamWorld").as_deref(), Some("Banc/DreamWorld"));
        assert_eq!(path_of(&l, "Component/BSAParam").as_deref(), Some("Component/*"));
        assert_eq!(path_of(&l, "").as_deref(), Some(""));
        assert_eq!(path_of(&l, "Banc").as_deref(), Some("Banc"));
        assert_eq!(path_of(&l, "Nope/X"), None);
        assert_eq!(path_of(&l, "Nope"), None);
        assert_eq!(path_of(&l, "Banc/Graveyard/Deeper"), None);
        let d: &Row = l.row_for("Banc/DreamWorld").unwrap();
        assert_eq!(d.viewers.as_deref(), Some(&["#map={map}".to_string()][..]));
        assert_eq!(d.format, None);
        assert_eq!(l.row_for("Banc/Graveyard").unwrap().count, 5);
    }

    #[test]
    fn feat_a_bad_layout_file_gives_an_error_naming_the_file() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-layout-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let cases: [(&str, &str); 5] = [
            (r##"{"name_rules":{"default":"d"},"viewer_keys":{"{path}":"p"},"rows":[{"path":"A","description":"x","name":"default","count":0,"viewers":["#a={path}&b={nope}"]}]}"##,"row \"A\": viewer placeholder {nope} is not in viewer_keys"),
            ("not json", "json:"),
            (r#"{"name_rules":{},"viewer_keys":{},"rows":[{"path":"","description":"x","name":"default","count":0}]}"#, "is not in name_rules"),
            (r#"{"name_rules":{"default":"d"},"viewer_keys":{},"rows":[{"path":"","name":"default","count":0}]}"#, "row 0: no description"),
            (r#"{"name_rules":{"default":"d"},"viewer_keys":{},"rows":[{"path":"","description":"x","name":"default","count":0,"folders":[1]}]}"#, "row 0: folders is not a list of text"),
        ];
        for (i, (t, why)) in cases.iter().enumerate() {
            let f: PB = d.join(format!("bad{i}.json"));
            std::fs::write(&f, t).unwrap();
            let e: String = Layout::load(&f).unwrap_err().to_string();
            assert!(e.contains(&format!("bad{i}.json")) && e.contains(why), "{e}");
        }
        let e: String = Layout::load(&d.join("missing.json")).unwrap_err().to_string();
        assert!(e.contains("missing.json"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_the_builtin_layout_file_loads_with_every_row_named_by_a_rule() {
        let l: Layout = Layout::builtin().unwrap();
        let paths: std::collections::BTreeSet<&str> = l.rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths.len(), l.rows.len(), "two rows share a path");
        assert_eq!(path_of(&l, "").as_deref(), Some(""));
        assert_eq!(path_of(&l, "Banc/Graveyard").as_deref(), Some("Banc/*"));
        assert_eq!(path_of(&l, "Component/BSAParam").as_deref(), Some("Component/*"));
        assert!(l.json.get("viewer_keys").and_then(|k| k.get("{path}")).is_some());
    }
}
