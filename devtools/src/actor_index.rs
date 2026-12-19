use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM};

use ootrr_core::byml::Node;
use ootrr_core::error::{Error, Res};
use ootrr_core::json::Json;
use ootrr_core::msbt::{self, Msbt, Sec, Tok};
use ootrr_core::sarc::{self, Entry as SarcEntry};

use crate::boxes;
use crate::diff::{KINDS, hash_of};
use crate::files::Files;
use crate::maps::{Def, vec3};
use crate::names::Names;

const MALS_DIR: &str = "Mals";
const RSDB_DIR: &str = "RSDB";
const POUCH_START: &str = "PouchActorInfo.Product.";
const RSDB_END: &str = ".rstbl.byml.zs";
const MALS_MID: &str = ".Product.";
const MALS_END: &str = ".sarc.zs";
const STRIP_SUFFIXES: [&str; 6] = [
    "_Dictionary_Undefeated",
    "_Dictionary",
    "_Respawn",
    "_NoBake",
    "_Dream",
    "_Normal",
];

#[derive(Clone, Default)]
pub struct LocNames {
    pub by_gyaml: BM<String, String>,
    pub mals_file: String,
    pub unread: Vec<String>,
}

#[derive(Clone)]
pub struct IndexedActor {
    pub map_idx: usize,
    pub gyaml_idx: usize,
    pub is_static: bool,
    pub hash: String,
    pub banc_name: String,
    pub instance_name: String,
    pub pos: [f64; 3],
    pub drop_info: String,
}

pub struct ActorIndex {
    pub maps: Vec<String>,
    pub variants: Vec<(String, String)>,
    pub gyamls: Vec<String>,
    pub rows: Vec<IndexedActor>,
    pub unread: Vec<String>,
}

fn clean_text(raw: &str) -> String {
    let mut out: String = String::with_capacity(raw.len());
    let mut space: bool = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() {
                space = true;
            }
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn plain_msbt(m: &Msbt) -> Vec<(String, String)> {
    let mut labels: Vec<(String, u32)> = Vec::new();
    let mut texts: Option<&[Vec<u8>]> = None;
    for sec in &m.secs {
        match sec {
            Sec::Lbl(groups) => {
                for grp in groups {
                    for l in grp {
                        labels.push((l.name.clone(), l.idx));
                    }
                }
            }
            Sec::Txt(v) => texts = Some(v.as_slice()),
            Sec::Other(_) => {}
        }
    }
    let Some(txts) = texts else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, idx) in labels {
        let Some(raw) = txts.get(idx as usize) else {
            continue;
        };
        let Ok(toks) = msbt::decode(raw, m.be) else {
            continue;
        };
        let mut buf: String = String::new();
        for tok in toks {
            if let Tok::Text(s) = tok {
                buf.push_str(&s);
            }
        }
        let cleaned: String = clean_text(&buf);
        if !cleaned.is_empty() {
            out.push((name, cleaned));
        }
    }
    out
}

fn mals_rank(path: &str) -> Option<(u8, u32)> {
    let base: &str = path.rsplit('/').next()?.strip_suffix(MALS_END)?;
    let (lang, ver_str): (&str, &str) = base.split_once(MALS_MID)?;
    let ver: u32 = ver_str.parse().ok()?;
    let pref: u8 = if lang == "USen" {
        3
    } else if lang == "EUen" {
        2
    } else if lang.ends_with("en") {
        1
    } else {
        0
    };
    Some((pref, ver))
}

fn pick_mals(fs: &Files) -> Res<String> {
    let list: Vec<String> = fs.list(MALS_DIR)?;
    let ranked: Option<((u8, u32), String)> = list.iter().filter_map(|f| Some((mals_rank(f)?, f.clone()))).max();
    if let Some((_, best)) = ranked {
        return Ok(best);
    }
    list.into_iter()
        .find(|f| f.ends_with(MALS_END))
        .ok_or_else(|| Error::Msg(format!("the game has no {MALS_DIR}/*{MALS_END}")))
}

fn rsdb_version(path: &str, start: &str) -> Option<u32> {
    path.rsplit('/').next()?.strip_prefix(start)?.strip_suffix(RSDB_END)?.parse().ok()
}

fn newest_rsdb(fs: &Files, start: &str) -> Res<String> {
    let all: Vec<String> = fs.list(RSDB_DIR)?;
    let newest: Option<(u32, String)> = all.into_iter().filter_map(|f| Some((rsdb_version(&f, start)?, f))).max();
    newest
        .map(|n| n.1)
        .ok_or_else(|| Error::Msg(format!("the game has no {RSDB_DIR}/{start}*{RSDB_END}")))
}

fn strip_msg_label(label: &str) -> &str {
    for suf in ["_Name", "_name", "_Title", "_Caption"] {
        if let Some(base) = label.strip_suffix(suf) {
            return base;
        }
    }
    label
}

fn useful_msbt_path(path: &str) -> bool {
    path.ends_with(".msbt")
        && (path.starts_with("ActorMsg/")
            || path.starts_with("StaticMsg/Actor")
            || path.starts_with("StaticMsg/Enemy")
            || path.starts_with("StaticMsg/Npc")
            || path.starts_with("StaticMsg/Item")
            || path.starts_with("StaticMsg/Dictionary")
            || path.contains("Dictionary"))
}

fn insert_msbt_entries(entries: &[SarcEntry], mals_file: &str, by_full: &mut HM<String, String>, by_label: &mut BM<String, String>, unread: &mut Vec<String>) {
    for e in entries {
        if !useful_msbt_path(&e.name) {
            continue;
        }
        let m: Msbt = match msbt::parse(&e.data) {
            Ok(v) => v,
            Err(err) => {
                unread.push(format!("{mals_file}/{}: {err}", e.name));
                continue;
            }
        };
        let stem: &str = e.name.strip_suffix(".msbt").unwrap_or(&e.name);
        for (label, text) in plain_msbt(&m) {
            if text.len() > 80 {
                continue;
            }
            let full_key: String = format!("{stem}:{label}");
            by_full.entry(full_key).or_insert_with(|| text.clone());
            if label.ends_with("_Name") || label.ends_with("_name") || !label.contains("_Desc") && !label.contains("_Caption") && !label.contains("_Text") && !label.contains("_Talk") {
                let base: &str = strip_msg_label(&label);
                if !base.is_empty() && (label.ends_with("_Name") || !by_label.contains_key(base)) {
                    by_label.insert(base.to_string(), text);
                }
            }
        }
    }
}

fn read_rsdb_links(fs: &mut Files, path: &str, by_full: &HM<String, String>, by_label: &BM<String, String>, out: &mut BM<String, String>) -> Res<()> {
    let doc: Node = fs.view(path).map_err(|e| Error::Msg(format!("{path}: {e}")))?;
    let rows: &[Node] = doc.as_arr().ok_or_else(|| Error::Msg(format!("{path} is not a row list")))?;
    for row in rows {
        let Some(row_id) = row.get("__RowId").and_then(Node::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        if out.contains_key(row_id) {
            continue;
        }
        for key in ["Name", "NameLabel", "ActorName", "MessageId", "Label", "DictionaryId", "NameMsgId"] {
            let Some(val) = row.get(key).and_then(Node::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(hit) = by_full.get(val).or_else(|| by_label.get(strip_msg_label(val))) {
                out.insert(row_id.to_string(), hit.clone());
                break;
            }
            if let Some((_, lbl)) = val.split_once(':')
                && let Some(hit) = by_label.get(strip_msg_label(lbl))
            {
                out.insert(row_id.to_string(), hit.clone());
                break;
            }
        }
    }
    Ok(())
}

impl LocNames {
    pub fn load(fs: &mut Files) -> Res<LocNames> {
        let mals_file: String = pick_mals(fs)?;
        let raw: Vec<u8> = fs.read_zs(&mals_file).map_err(|e| Error::Msg(format!("{mals_file}: {e}")))?;
        let entries: Vec<SarcEntry> = sarc::parse(&raw).map_err(|e| Error::Msg(format!("{mals_file}: {e}")))?;
        let mut by_full: HM<String, String> = HM::new();
        let mut by_label: BM<String, String> = BM::new();
        let mut unread: Vec<String> = Vec::new();
        insert_msbt_entries(&entries, &mals_file, &mut by_full, &mut by_label, &mut unread);
        let mut by_gyaml: BM<String, String> = by_label.clone();
        let actor_info: String = boxes::table(fs)?;
        read_rsdb_links(fs, &actor_info, &by_full, &by_label, &mut by_gyaml)?;
        let pouch_info: String = newest_rsdb(fs, POUCH_START)?;
        read_rsdb_links(fs, &pouch_info, &by_full, &by_label, &mut by_gyaml)?;
        Ok(LocNames { by_gyaml, mals_file, unread })
    }

    pub fn resolve<'a>(&'a self, gyaml: &str) -> Option<&'a str> {
        if let Some(v) = self.by_gyaml.get(gyaml) {
            return Some(v.as_str());
        }
        for suf in STRIP_SUFFIXES {
            if let Some(base) = gyaml.strip_suffix(suf)
                && let Some(v) = self.by_gyaml.get(base)
            {
                return Some(v.as_str());
            }
        }
        None
    }

    pub fn subset_json<'a>(&self, gyamls: impl IntoIterator<Item = &'a str>) -> Json {
        let mut out: Json = Json::obj();
        let mut seen: BS<&str> = BS::new();
        for g in gyamls {
            if seen.insert(g)
                && let Some(v) = self.resolve(g)
            {
                out.put(g, v.into());
            }
        }
        out
    }

    pub fn to_json(&self) -> Json {
        let mut loc: Json = Json::obj();
        for (k, v) in &self.by_gyaml {
            loc.put(k, v.as_str().into());
        }
        Json::obj()
            .with("mals", self.mals_file.as_str().into())
            .with("loc", loc)
            .with("unread", Json::strs(self.unread.iter().map(String::as_str)))
    }
}

pub fn banc_name_of(a: &Node) -> Option<&str> {
    let g: &str = a.get("Gyaml").and_then(Node::as_str).unwrap_or("");
    a.get("Name").and_then(Node::as_str).filter(|s| !s.is_empty() && *s != g)
}

pub fn instance_name_of(a: &Node) -> Option<&str> {
    a.get("InstanceName")
        .and_then(Node::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| a.get("Dynamic").and_then(|d| d.get("InstanceName")).and_then(Node::as_str).filter(|s| !s.is_empty()))
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round_ties_even() / 100.0
}

fn drop_of(a: &Node) -> String {
    let Some(dynm) = a.get("Dynamic") else {
        return String::new();
    };
    for k in ["Drop__DropActor", "Drop__DropTable", "Drop__DropActor_Substitute", "Drop__CheckActor"] {
        if let Some(s) = dynm.get(k).and_then(Node::as_str).filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    String::new()
}

impl ActorIndex {
    pub fn build_from(fs: &mut Files, defs: &[Def]) -> ActorIndex {
        let mut maps: Vec<String> = Vec::new();
        let mut variants: Vec<(String, String)> = Vec::new();
        let mut gyaml_id: HM<String, usize> = HM::new();
        let mut gyamls: Vec<String> = Vec::new();
        let mut rows: Vec<IndexedActor> = Vec::new();
        let mut unread: Vec<String> = Vec::new();
        for d in defs {
            if d.variant {
                variants.push((d.base.clone(), d.body.clone()));
                continue;
            }
            let map_idx: usize = maps.len();
            maps.push(d.base.clone());
            for kind in KINDS {
                let rel: String = d.banc_rel(kind);
                let doc: Node = match fs.view(&rel) {
                    Ok(v) => v,
                    Err(e) => {
                        unread.push(format!("{rel}: {e}"));
                        continue;
                    }
                };
                let is_static: bool = kind == "Static";
                for a in doc.get("Actors").and_then(Node::as_arr).unwrap_or(&[]) {
                    let g: &str = a.get("Gyaml").and_then(Node::as_str).filter(|s| !s.is_empty()).unwrap_or("(no name)");
                    let gyaml_idx: usize = match gyaml_id.get(g) {
                        Some(&id) => id,
                        None => {
                            let id: usize = gyamls.len();
                            gyamls.push(g.to_string());
                            gyaml_id.insert(g.to_string(), id);
                            id
                        }
                    };
                    let hash: String = hash_of(a).map(|h| h.to_string()).unwrap_or_default();
                    let banc_name: String = banc_name_of(a).unwrap_or("").to_string();
                    let instance_name: String = instance_name_of(a).unwrap_or("").to_string();
                    let pos: [f64; 3] = vec3(a.get("Translate")).unwrap_or([0.0; 3]);
                    let drop_info: String = drop_of(a);
                    rows.push(IndexedActor { map_idx, gyaml_idx, is_static, hash, banc_name, instance_name, pos, drop_info });
                }
            }
        }
        ActorIndex { maps, variants, gyamls, rows, unread }
    }

    pub fn to_json(&self, names: &Names, loc: Option<&LocNames>, loc_err: Option<&str>) -> Json {
        let loc_json: Json = loc.map(|l| l.subset_json(self.gyamls.iter().map(String::as_str))).unwrap_or_else(Json::obj);
        let mals: &str = loc.map(|l| l.mals_file.as_str()).unwrap_or("");
        let mut variants_json: Json = Json::obj();
        for (v, body) in &self.variants {
            variants_json.put(v, body.as_str().into());
        }
        let mut all_unread: Vec<String> = self.unread.clone();
        if let Some(l) = loc {
            all_unread.extend(l.unread.iter().cloned());
        }
        if let Some(err) = loc_err {
            all_unread.push(format!("localized names: {err}"));
        }
        let mut out_rows: Vec<Json> = Vec::with_capacity(self.rows.len());
        for r in &self.rows {
            let mut obj: Json = Json::obj()
                .with("mi", Json::Int(r.map_idx as i64))
                .with("gi", Json::Int(r.gyaml_idx as i64))
                .with("f", if r.is_static { "S" } else { "D" }.into())
                .with("h", r.hash.as_str().into())
                .with("p", Json::Arr(vec![Json::Num(round2(r.pos[0])), Json::Num(round2(r.pos[1])), Json::Num(round2(r.pos[2]))]));
            if !r.banc_name.is_empty() {
                obj.put("bn", r.banc_name.as_str().into());
            }
            if !r.instance_name.is_empty() {
                obj.put("in", r.instance_name.as_str().into());
            }
            if !r.drop_info.is_empty() {
                obj.put("dr", r.drop_info.as_str().into());
            }
            if !r.hash.is_empty() {
                let hits: &[usize] = names.of_hash(&r.hash);
                if let Some(&idx) = hits.iter().find(|&&k| !names.entries[k].unmatched).or_else(|| hits.first()) {
                    let e: &crate::names::Entry = &names.entries[idx];
                    let lab: &str = e.label(&names.logic);
                    let chk: &str = if !lab.is_empty() { lab } else { &e.name };
                    if !chk.is_empty() {
                        obj.put("chk", chk.into());
                    }
                    if !e.kind.is_empty() {
                        obj.put("k", e.kind.as_str().into());
                    }
                    if !e.vanilla.is_empty() {
                        obj.put("v", e.vanilla.as_str().into());
                    }
                }
            }
            out_rows.push(obj);
        }
        Json::obj()
            .with("maps", Json::strs(self.maps.iter().map(String::as_str)))
            .with("variants", variants_json)
            .with("gyamls", Json::strs(self.gyamls.iter().map(String::as_str)))
            .with("loc", loc_json)
            .with("mals", mals.into())
            .with("total", Json::Int(self.rows.len() as i64))
            .with("rows", Json::Arr(out_rows))
            .with("unread", Json::strs(all_unread.iter().map(String::as_str)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path as P, PathBuf as PB};

    #[test]
    fn clean_text_normalizes_whitespace() {
        assert_eq!(clean_text("  Fire\n\t Keese  "), "Fire Keese");
        assert_eq!(clean_text("   "), "");
    }

    #[test]
    fn pick_mals_and_newest_rsdb_choose_newest_version() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-actor-index-ver-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Mals")).unwrap();
        std::fs::create_dir_all(d.join("RSDB")).unwrap();
        for f in [
            "Mals/JPja.Product.120.sarc.zs",
            "Mals/EUen.Product.110.sarc.zs",
            "Mals/USen.Product.110.sarc.zs",
            "Mals/USen.Product.120.sarc.zs",
            "RSDB/PouchActorInfo.Product.110.rstbl.byml.zs",
            "RSDB/PouchActorInfo.Product.120.rstbl.byml.zs",
        ] {
            std::fs::write(d.join(f), b"").unwrap();
        }
        let fs: Files = crate::files::tests::folder(&d);
        assert_eq!(pick_mals(&fs).unwrap(), "Mals/USen.Product.120.sarc.zs");
        assert_eq!(newest_rsdb(&fs, POUCH_START).unwrap(), "RSDB/PouchActorInfo.Product.120.rstbl.byml.zs");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn loc_names_load_returns_error_on_missing_or_corrupt_files() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-actor-index-err-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut fs: Files = crate::files::tests::folder(&d);
        assert!(LocNames::load(&mut fs).is_err());
        std::fs::create_dir_all(d.join("Mals")).unwrap();
        std::fs::write(d.join("Mals/USen.Product.110.sarc.zs"), b"not zstd").unwrap();
        assert!(LocNames::load(&mut fs).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn resolve_strips_common_actor_suffixes() {
        let mut by_gyaml: BM<String, String> = BM::new();
        by_gyaml.insert("Obj_Pot_A_02".to_string(), "Pot".to_string());
        by_gyaml.insert("Enemy_Keese".to_string(), "Keese".to_string());
        let loc: LocNames = LocNames { by_gyaml, mals_file: "test".to_string(), unread: Vec::new() };
        assert_eq!(loc.resolve("Obj_Pot_A_02"), Some("Pot"));
        assert_eq!(loc.resolve("Obj_Pot_A_02_Respawn"), Some("Pot"));
        assert_eq!(loc.resolve("Enemy_Keese_Dictionary"), Some("Keese"));
        assert_eq!(loc.resolve("Unknown_Actor"), None);
    }

    #[test]
    fn banc_and_instance_names_are_extracted() {
        let a: Node = Node::Map(vec![
            ("Gyaml".to_string(), Node::Str("Obj_TBox_A_01".to_string())),
            ("Name".to_string(), Node::Str("Chest_01".to_string())),
            ("InstanceName".to_string(), Node::Str("MidoChest".to_string())),
        ]);
        assert_eq!(banc_name_of(&a), Some("Chest_01"));
        assert_eq!(instance_name_of(&a), Some("MidoChest"));
        let same: Node = Node::Map(vec![
            ("Gyaml".to_string(), Node::Str("Obj_TBox_A_01".to_string())),
            ("Name".to_string(), Node::Str("Obj_TBox_A_01".to_string())),
            ("Dynamic".to_string(), Node::Map(vec![("InstanceName".to_string(), Node::Str("DynInst".to_string()))])),
        ]);
        assert_eq!(banc_name_of(&same), None);
        assert_eq!(instance_name_of(&same), Some("DynInst"));
    }

    #[test]
    fn build_from_records_variant_maps_without_duplicating_rows() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-actor-index-var-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let banc: PB = d.join("Banc").join("TestArea");
        std::fs::create_dir_all(&banc).unwrap();
        let empty: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: Node::Map(vec![("Actors".into(), Node::Arr(Vec::new()))]),
            version: 7,
            big: false,
        };
        let bytes: Vec<u8> = ootrr_core::zs::compress_raw(&empty.write().unwrap(), None).unwrap();
        std::fs::write(banc.join("TestArea_Dynamic.bcett.byml.zs"), &bytes).unwrap();
        std::fs::write(banc.join("TestArea_Static.bcett.byml.zs"), &bytes).unwrap();
        let mut fs: Files = crate::files::tests::folder(&d);
        let defs: Vec<Def> = vec![
            Def { base: "TestArea".into(), area: "TestArea".into(), body: "TestArea".into(), tiles: BS::new(), variant: false },
            Def { base: "TestArea_Night".into(), area: "TestArea".into(), body: "TestArea".into(), tiles: BS::new(), variant: true },
        ];
        let idx: ActorIndex = ActorIndex::build_from(&mut fs, &defs);
        assert_eq!(idx.maps, vec!["TestArea"]);
        assert_eq!(idx.variants, vec![("TestArea_Night".to_string(), "TestArea".to_string())]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn romfs_loc_names_and_actor_index_load() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut fs: Files = Files::folder(P::new(&root)).unwrap();
        let loc: LocNames = LocNames::load(&mut fs).unwrap();
        assert!(!loc.mals_file.is_empty());
        assert!(!loc.by_gyaml.is_empty(), "expected localized names from Mals");
        let mut lib: crate::library::Library = crate::library::Library::open(fs, Vec::new()).unwrap();
        let idx: ActorIndex = ActorIndex::build_from(&mut lib.fs, &lib.defs);
        assert!(idx.maps.len() > 20, "maps={}", idx.maps.len());
        assert!(idx.rows.len() > 1000, "rows={}", idx.rows.len());
        let names: Names = Names::load().unwrap();
        let j: Json = idx.to_json(&names, Some(&loc), None);
        let loc_obj: &[(String, Json)] = j.get("loc").and_then(Json::as_obj).unwrap();
        assert!(!loc_obj.is_empty(), "expected at least one placed gyaml to resolve a localized name");
        assert!(j.get("rows").and_then(Json::as_arr).unwrap().len() == idx.rows.len());
    }
}
