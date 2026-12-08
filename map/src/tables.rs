use std::collections::{BTreeMap as BM, HashMap as HM};
use std::fs;
use std::path::Path as P;

use ootrr_core::byml::{Byml, Node};
use ootrr_core::error::Res;
use ootrr_core::json::Json;

use crate::diff::{KINDS, hash_of};
use crate::library::Library;
use crate::maps::{Def, vec3};

fn read_json_file(p: &P) -> Option<Json> {
    let text: String = fs::read_to_string(p).ok()?;
    ootrr_core::json::parse(&text).ok()
}

pub fn summary(lib: &mut Library, modkit: Option<&P>) -> Res<Json> {
    let active_mod: Option<usize> = if lib.mods.is_empty() { None } else { Some(0) };
    let mut modkit_kinds: Option<Json> = None;
    let mut has_modkit: bool = false;
    if let Some(mk) = modkit {
        modkit_kinds = read_json_file(&mk.join("data").join("enemy_kinds.json"));
        let modkit_gates: Option<Json> = read_json_file(&mk.join("data").join("gates.json"));
        has_modkit = modkit_kinds.is_some() || modkit_gates.is_some();
    }

    let mut kind_counts: BM<String, i64> = BM::new();
    let mut kind_maps: BM<String, Vec<String>> = BM::new();
    let mut placements: Vec<Json> = Vec::new();
    let mut aigroups: Vec<Json> = Vec::new();

    let defs: Vec<Def> = lib.defs.iter().filter(|d| !d.variant).cloned().collect();
    for d in defs {
        let mut docs: Vec<(String, Node)> = Vec::new();
        for k in KINDS {
            let rel: String = d.banc_rel(k);
            let modded: Option<Node> = active_mod
                .and_then(|mi| lib.mods.get(mi).cloned())
                .and_then(|m| m.read(&rel).ok().flatten())
                .and_then(|b| lib.fs.unpack(&b).ok())
                .and_then(|u| Byml::view(&u).ok());
            if let Some(n) = modded {
                docs.push((rel, n));
            } else if let Ok(n) = lib.fs.view(&rel) {
                docs.push((rel, n));
            }
        }

        let mut actor_groups: HM<u64, Vec<String>> = HM::new();
        let mut actor_kind: HM<u64, String> = HM::new();
        for (_, doc) in &docs {
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                if let (Some(h), Some(gy)) = (hash_of(a), a.get("Gyaml").and_then(Node::as_str)) {
                    actor_kind.insert(h, gy.to_string());
                }
            }
        }

        for (rel, doc) in &docs {
            let file_stem: String = rel.trim_start_matches("Banc/").trim_end_matches(".bcett.byml.zs").to_string();
            for g in doc.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(logic) = g.get("Logic").and_then(Node::as_str) else {
                    continue;
                };
                let gh: u64 = hash_of(g).unwrap_or(0);
                let gkey: String = format!("{file_stem}#{gh}");
                let mut foes: BM<String, i64> = BM::new();
                let mut refs_n: i64 = 0;
                for r in g.get("References").and_then(Node::as_arr).unwrap_or(&[]) {
                    let rh: Option<u64> = match r.get("Reference") {
                        Some(Node::U64(h)) => Some(*h),
                        Some(Node::I64(h)) => Some(*h as u64),
                        _ => None,
                    };
                    if let Some(h) = rh {
                        refs_n += 1;
                        actor_groups.entry(h).or_default().push(gkey.clone());
                        if let Some(gy) = actor_kind.get(&h)
                            && gy.starts_with("Enemy_")
                        {
                            *foes.entry(gy.clone()).or_insert(0) += 1;
                        }
                    }
                }
                let stem: &str = logic.rsplit('/').next().unwrap_or(logic).trim_end_matches(".ain").trim_end_matches(".ainb");
                if !foes.is_empty() || stem.contains("Gate") || stem.contains("Defeat") {
                    let foe_str: String = foes.iter().map(|(k, v)| if *v > 1 { format!("{k} x{v}") } else { k.clone() }).collect::<Vec<_>>().join(", ");
                    aigroups.push(
                        Json::obj()
                            .with("key", gkey.as_str().into())
                            .with("map", d.base.as_str().into())
                            .with("area", d.area.as_str().into())
                            .with("logic", stem.into())
                            .with("refs", Json::Int(refs_n))
                            .with("enemies", foe_str.into())
                            .with("enemy_count", Json::Int(foes.values().sum())),
                    );
                }
            }
        }

        for (rel, doc) in &docs {
            let file_kind: &str = if rel.ends_with("_Static.bcett.byml.zs") { "Static" } else { "Dynamic" };
            for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                let Some(gy) = a.get("Gyaml").and_then(Node::as_str) else {
                    continue;
                };
                if !gy.starts_with("Enemy_") {
                    continue;
                }
                let h: u64 = hash_of(a).unwrap_or(0);
                *kind_counts.entry(gy.to_string()).or_insert(0) += 1;
                let km: &mut Vec<String> = kind_maps.entry(gy.to_string()).or_default();
                if !km.contains(&d.base) {
                    km.push(d.base.clone());
                }
                let pos: [f64; 3] = vec3(a.get("Translate")).unwrap_or([0.0; 3]);
                let gkeys: Vec<Json> = actor_groups.get(&h).map_or(&[][..], Vec::as_slice).iter().map(|s| s.as_str().into()).collect();
                placements.push(
                    Json::obj()
                        .with("hash", h.to_string().into())
                        .with("kind", gy.into())
                        .with("map", d.base.as_str().into())
                        .with("area", d.area.as_str().into())
                        .with("file", file_kind.into())
                        .with("pos", Json::Arr(pos.iter().map(|v| Json::Num((v * 100.0).round() / 100.0)).collect()))
                        .with("groups", Json::Arr(gkeys)),
                );
            }
        }
    }

    let mut kinds_out: Vec<Json> = Vec::new();
    let mut all_kinds: BM<String, bool> = BM::new();
    for k in kind_counts.keys() {
        all_kinds.insert(k.clone(), false);
    }
    if let Ok(files) = lib.fs.list("Pack/Actor") {
        for f in files {
            if let Some(stem) = f.strip_prefix("Pack/Actor/").and_then(|s| s.strip_suffix(".pack.zs"))
                && stem.starts_with("Enemy_")
            {
                all_kinds.entry(stem.to_string()).or_insert(false);
            }
        }
    }
    for m in &lib.mods {
        for e in fs::read_dir(m.root.join("Pack").join("Actor")).into_iter().flatten().flatten() {
            let nm: String = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = nm.strip_suffix(".pack.zs")
                && stem.starts_with("Enemy_")
            {
                let custom: bool = lib.fs.read_opt(&format!("Pack/Actor/{stem}.pack.zs")).ok().flatten().is_none();
                all_kinds.insert(stem.to_string(), custom);
            }
        }
    }

    for (k, custom) in all_kinds {
        let mk_rec: Option<&Json> = modkit_kinds.as_ref().and_then(|j| j.get(&k));
        let name: String = mk_rec.and_then(|r| r.get("name")).and_then(Json::as_str).map(str::to_string).unwrap_or_else(|| k.trim_start_matches("Enemy_").replace('_', " "));
        let family: &str = mk_rec.and_then(|r| r.get("family")).and_then(Json::as_str).unwrap_or("");
        let base: &str = mk_rec.and_then(|r| r.get("base")).and_then(Json::as_str).unwrap_or("");
        let maps: &[String] = kind_maps.get(&k).map_or(&[][..], Vec::as_slice);
        kinds_out.push(
            Json::obj()
                .with("kind", k.as_str().into())
                .with("name", name.into())
                .with("custom", custom.into())
                .with("base", base.into())
                .with("family", family.into())
                .with("placements", Json::Int(*kind_counts.get(&k).unwrap_or(&0)))
                .with("maps", Json::Int(maps.len() as i64)),
        );
    }

    let sources: Json = Json::obj()
        .with("romfs", true.into())
        .with("mod", lib.mods.first().map(|m| Json::from(m.name.as_str())).unwrap_or(Json::Null))
        .with("modkit", has_modkit.into());
    Ok(Json::obj()
        .with("sources", sources)
        .with("kinds", Json::Arr(kinds_out))
        .with("placements", Json::Arr(placements))
        .with("groups", Json::Arr(aigroups)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_json_file_returns_none() {
        assert!(read_json_file(P::new("no-such-file-12345.json")).is_none());
    }
}
