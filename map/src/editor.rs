use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};

pub const CATALOG_FILES: [&str; 5] = [
    "locations.json",
    "pots_catalog.json",
    "pots_remake.json",
    "free_remake.json",
    "rocks_catalog.json",
];

pub const DATA_ENV: &str = "OOTRR_DATA_DIR";

pub fn data_dir(override_dir: Option<&P>) -> Option<PB> {
    if let Some(d) = override_dir
        && d.is_dir()
    {
        return Some(d.to_path_buf());
    }
    if let Some(v) = std::env::var_os(DATA_ENV).filter(|x| !x.is_empty()) {
        let d: PB = PB::from(v);
        if d.is_dir() {
            return Some(d);
        }
    }
    let manifest_parent: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("..").join("data");
    if manifest_parent.is_dir() {
        return Some(manifest_parent);
    }
    if let Ok(cwd) = std::env::current_dir() {
        let d: PB = cwd.join("data");
        if d.is_dir() {
            return Some(d);
        }
    }
    None
}

fn is_verified(row: &Json) -> bool {
    if row.get("verified").and_then(Json::as_bool) == Some(true) {
        return true;
    }
    if row.get("grade").and_then(Json::as_str) == Some("confirmed") {
        return true;
    }
    for e in row.get("ev").and_then(Json::as_arr).unwrap_or(&[]) {
        if let Some(s) = e.as_str()
            && (s == "verified" || s.ends_with(":verified") || s == "n64:conf" || s == "pos")
        {
            return true;
        }
    }
    false
}

fn status_of(row: &Json, verified: bool) -> &'static str {
    if verified {
        return "verified";
    }
    let conf: &str = row.get("conf").and_then(Json::as_str).unwrap_or("");
    let grade: &str = row.get("grade").and_then(Json::as_str).unwrap_or("");
    let has_pool: bool = conf == "pool"
        || row.get("ev").and_then(Json::as_arr).unwrap_or(&[]).iter().any(|e| e.as_str() == Some("pool"));
    if has_pool {
        return "pooled";
    }
    if grade == "guess" {
        return "guess";
    }
    if grade == "likely" {
        return "likely";
    }
    if conf == "item" {
        return "item";
    }
    if conf == "forced" {
        return "forced";
    }
    "unverified"
}

pub fn catalog(override_dir: Option<&P>) -> Res<Json> {
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let mut rows: Vec<Json> = Vec::new();
    let mut files_read: Vec<String> = Vec::new();

    for fname in CATALOG_FILES {
        let p: PB = dir.join(fname);
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(doc) = json::parse(&text) else {
            continue;
        };
        files_read.push(fname.to_string());
        for (idx, loc) in doc.get("locations").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
            let mut hashes: Vec<Json> = Vec::new();
            for r in loc.get("refs").and_then(Json::as_arr).unwrap_or(&[]) {
                if let Some(h) = r.get("hash").and_then(Json::as_str) {
                    hashes.push(h.into());
                }
            }
            let verified: bool = is_verified(loc);
            let status: &str = status_of(loc, verified);
            let ev: Vec<Json> = loc
                .get("ev")
                .and_then(Json::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Json::as_str)
                .map(|s| s.into())
                .collect();
            let s = |k: &str| loc.get(k).and_then(Json::as_str).unwrap_or("");
            rows.push(
                Json::obj()
                    .with("file", fname.into())
                    .with("idx", Json::Int(idx as i64))
                    .with("name", s("name").into())
                    .with("area", s("area").into())
                    .with("kind", s("kind").into())
                    .with("vanilla", s("vanilla").into())
                    .with("item", s("item").into())
                    .with("conf", s("conf").into())
                    .with("grade", s("grade").into())
                    .with("folder", s("folder").into())
                    .with("age", s("age").into())
                    .with("region", s("region").into())
                    .with("rule", s("rule").into())
                    .with("ev", Json::Arr(ev))
                    .with("hashes", Json::Arr(hashes))
                    .with("verified", verified.into())
                    .with("status", status.into()),
            );
        }
    }

    Ok(Json::obj()
        .with("data_dir", dir.to_string_lossy().as_ref().into())
        .with("files", Json::strs(files_read.iter().map(String::as_str)))
        .with("rows", Json::Arr(rows)))
}

fn format_pretty(j: &Json, indent: usize, out: &mut String) {
    let pad = |n: usize| " ".repeat(n);
    match j {
        Json::Obj(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (k, v)) in entries.iter().enumerate() {
                out.push_str(&pad(indent + 1));
                out.push_str(&Json::from(k.as_str()).to_string());
                out.push_str(": ");
                if k == "locations"
                    && let Json::Arr(items) = v
                {
                    out.push_str("[\n");
                    for (j_i, item) in items.iter().enumerate() {
                        out.push_str(&pad(indent + 2));
                        out.push_str(&item.to_string());
                        if j_i + 1 < items.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    out.push_str(&pad(indent + 1));
                    out.push(']');
                } else {
                    out.push_str(&v.to_string());
                }
                if i + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&pad(indent));
            out.push('}');
        }
        _ => out.push_str(&j.to_string()),
    }
}

pub fn apply_edits(override_dir: Option<&P>, body: &Json) -> Res<Json> {
    let dir: PB = data_dir(override_dir).ok_or_else(|| Error::Msg("ootrr data/ folder not found".into()))?;
    let edits: &[Json] = body.get("edits").and_then(Json::as_arr).ok_or_else(|| Error::Msg("edits array is missing".into()))?;
    if edits.is_empty() {
        return Ok(Json::obj().with("updated", Json::Int(0)).with("files", Json::Arr(Vec::new())));
    }

    let mut by_file: BM<String, Vec<&Json>> = BM::new();
    for e in edits {
        let fname: &str = e.get("file").and_then(Json::as_str).ok_or_else(|| Error::Msg("edit missing file".into()))?;
        if !CATALOG_FILES.contains(&fname) {
            return Err(Error::Msg(format!("refused to edit {fname}: not a catalog file")));
        }
        by_file.entry(fname.to_string()).or_default().push(e);
    }

    let mut updated: i64 = 0;
    let mut touched: Vec<String> = Vec::new();
    for (fname, list) in by_file {
        let p: PB = dir.join(&fname);
        let text: String = fs::read_to_string(&p)?;
        let mut doc: Json = json::parse(&text)?;
        let Some(Json::Obj(top)) = Some(&mut doc) else {
            continue;
        };
        let Some((_, Json::Arr(locs))) = top.iter_mut().find(|(k, _)| k == "locations") else {
            continue;
        };
        let mut changed_here: bool = false;
        for e in list {
            let Some(idx) = e.get("idx").and_then(Json::as_i64).and_then(|i| usize::try_from(i).ok()) else {
                continue;
            };
            let Some(row) = locs.get_mut(idx) else {
                continue;
            };
            for field in ["name", "area", "kind", "conf", "grade", "region", "rule"] {
                if let Some(v) = e.get(field).and_then(Json::as_str) {
                    if !v.is_empty() || field == "grade" || field == "region" || field == "rule" {
                        if v.is_empty() {
                            if let Json::Obj(m) = row {
                                m.retain(|(k, _)| k != field);
                            }
                        } else {
                            row.put(field, v.into());
                        }
                        changed_here = true;
                    }
                }
            }
            if let Some(ver) = e.get("verified").and_then(Json::as_bool) {
                let mut ev: Vec<String> = row
                    .get("ev")
                    .and_then(Json::as_arr)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect();
                if ver {
                    if !ev.iter().any(|x| x == "verified") {
                        ev.push("verified".into());
                    }
                    row.put("grade", "confirmed".into());
                } else {
                    ev.retain(|x| x != "verified");
                    if row.get("grade").and_then(Json::as_str) == Some("confirmed")
                        && let Json::Obj(m) = row
                    {
                        m.retain(|(k, _)| k != "grade");
                    }
                }
                row.put("ev", Json::strs(ev.iter().map(String::as_str)));
                changed_here = true;
            }
            updated += 1;
        }
        if changed_here {
            let mut out: String = String::new();
            format_pretty(&doc, 0, &mut out);
            out.push('\n');
            let tmp: PB = P::new(&p).with_extension("json.tmp");
            fs::write(&tmp, out.as_bytes())?;
            fs::rename(&tmp, &p)?;
            touched.push(fname);
        }
    }

    Ok(Json::obj()
        .with("updated", Json::Int(updated))
        .with("files", Json::strs(touched.iter().map(String::as_str))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_status_matches_catalog_conventions() {
        let v: Json = Json::obj().with("conf", "item".into()).with("ev", Json::strs(["item", "n64:conf"]));
        assert!(is_verified(&v));
        assert_eq!(status_of(&v, true), "verified");

        let p: Json = Json::obj().with("conf", "pool".into()).with("ev", Json::strs(["pool"]));
        assert!(!is_verified(&p));
        assert_eq!(status_of(&p, false), "pooled");

        let g: Json = Json::obj().with("conf", "forced".into()).with("grade", "likely".into());
        assert!(!is_verified(&g));
        assert_eq!(status_of(&g, false), "likely");
    }
}
