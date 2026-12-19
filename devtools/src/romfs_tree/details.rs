use std::borrow::Cow;
use std::collections::BTreeSet as BS;

use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::rsizetable::{Rst, TABLE_PATH};
use ootrr_core::sarc;
use ootrr_core::zs;

use crate::files::Files;
use crate::mods::Mod;
use crate::romfs_tree::layout::Row;
use crate::romfs_tree::names::readable;
use crate::romfs_tree::preview;
use crate::romfs_tree::tree::{Index, Look, archive_in, checked, is_archive, last, parent};

const ACTORS: &str = "Pack/Actor/";
const GRAPH: &str = "#tab=romfs&sub=graph&g=";
const GROUPS: &str = "#tab=romfs&sub=groups&map=";

#[derive(Default)]
pub struct Facts {
    pub rst: Option<Rst>,
    pub groups: Option<Vec<(String, String)>>,
}

impl Facts {
    pub fn load(&mut self, fs: &mut Files) -> Res<()> {
        if self.rst.is_none()
            && let Some(b) = fs.read_opt(TABLE_PATH)?
        {
            self.rst = Some(Rst::parse(&fs.unpack(&b)?)?);
        }
        Ok(())
    }
}

pub fn wants_groups(path: &str) -> bool {
    parent(path) == "Logic" && path.ends_with(".ainb")
}

pub fn logic_maps(summary: &Json) -> Vec<(String, String)> {
    let gs: &[Json] = summary.get("groups").and_then(Json::as_arr).unwrap_or(&[]);
    gs.iter().filter_map(|g| Some((g.get("logic")?.as_str()?.to_string(), g.get("map")?.as_str()?.to_string()))).collect()
}

pub fn of(fs: &mut Files, ix: &Index, look: &Look, facts: &Facts, m: Option<&Mod>, path: &str) -> Res<Option<Json>> {
    checked(path)?;
    if let Some((arc, inner)) = archive_in(path, |a| ix.has(a) || m.is_some_and(|m| m.is_file(a)))
        && !inner.is_empty()
    {
        return member(fs, ix, look, facts, m, arc, inner);
    }
    for own in [true, false] {
        if let Some(b) = copy(fs, ix, m, path, own)? {
            let v: Vec<String> = viewers(look, facts, path);
            return Ok(Some(file(fs, look, facts, path, path, &b, v)?));
        }
    }
    let added: bool = m.is_some_and(|m| m.is_dir(path));
    Ok((path.is_empty() || added || !ix.under(&format!("{path}/")).is_empty()).then(|| folder(look, path, path)))
}

fn copy(fs: &mut Files, ix: &Index, m: Option<&Mod>, p: &str, own: bool) -> Res<Option<Vec<u8>>> {
    match m {
        Some(m) if own => m.read(p),
        _ if !own && ix.has(p) => Ok(Some(fs.read(p)?)),
        _ => Ok(None),
    }
}

fn member(fs: &mut Files, ix: &Index, look: &Look, facts: &Facts, m: Option<&Mod>, arc: &str, inner: &str) -> Res<Option<Json>> {
    let path: String = format!("{arc}/{inner}");
    let pre: String = format!("{inner}/");
    let mut dir: bool = false;
    for own in [true, false] {
        let Some(b) = copy(fs, ix, m, arc, own)? else {
            continue;
        };
        let es: Vec<sarc::Entry> = sarc::parse(&fs.unpack(&b)?)?;
        if let Some(e) = es.iter().find(|e| e.name == inner) {
            return Ok(Some(file(fs, look, facts, &path, inner, &e.data, actor_route(arc, inner))?));
        }
        dir |= es.iter().any(|e| e.name.starts_with(&pre));
    }
    Ok(dir.then(|| folder(look, &path, inner)))
}

fn actor_route(arc: &str, inner: &str) -> Vec<String> {
    let actor: Option<&str> = arc.strip_prefix(ACTORS).and_then(|a| a.strip_suffix(".pack.zs")).filter(|_| inner.ends_with(".ainb"));
    actor.map(|a| format!("{GRAPH}ai:{a}:{inner}")).into_iter().collect()
}

pub(super) fn routes(look: &Look, facts: &Facts, path: &str) -> Vec<String> {
    match archive_in(path, |_| true) {
        Some((arc, inner)) if !inner.is_empty() => actor_route(arc, inner),
        _ => viewers(look, facts, path),
    }
}

fn viewers(look: &Look, facts: &Facts, path: &str) -> Vec<String> {
    let name: &str = last(path);
    let stem: &str = name.split('.').next().unwrap_or(name);
    let map: &str = stem.strip_suffix("_Static").or_else(|| stem.strip_suffix("_Dynamic")).unwrap_or(stem);
    let routes: &[String] = look.row(parent(path)).and_then(|r| r.viewers.as_deref()).unwrap_or(&[]);
    let mut v: Vec<String> = routes.iter().map(|t| t.replace("{path}", path).replace("{stem}", stem).replace("{map}", map)).collect();
    if wants_groups(path) {
        let maps: BS<&str> = facts.groups.iter().flatten().filter(|(l, _)| format!("{l}.ainb") == name).map(|(_, m)| m.as_str()).collect();
        v.extend(maps.into_iter().map(|m| format!("{GROUPS}{m}")));
        let seq: String = format!("{GRAPH}seq:{path}");
        if !v.contains(&seq) {
            v.push(seq);
        }
    }
    v
}

fn text(t: Option<&str>) -> Json {
    t.map_or(Json::Null, Json::from)
}

fn texts(t: Option<&Vec<String>>) -> Json {
    t.map_or(Json::Null, |l| Json::strs(l.iter().map(String::as_str)))
}

fn file(fs: &mut Files, look: &Look, facts: &Facts, path: &str, inner: &str, b: &[u8], viewers: Vec<String>) -> Res<Json> {
    let kind: &str = if path != inner { "member" } else if is_archive(path) { "archive" } else { "file" };
    let row: Option<&Row> = look.row(parent(inner)).filter(|_| path == inner);
    let zst: bool = inner.ends_with(".zs");
    let raw: Cow<'_, [u8]> = if zst { Cow::Owned(fs.unpack(b)?) } else { Cow::Borrowed(b) };
    let dict: Option<u32> = if zst { zs::dict_of(b) } else { None };
    let rst: Option<u32> = facts.rst.as_ref().and_then(|t| t.get(inner));
    let num = |n: Option<u32>| n.map_or(Json::Null, |v| Json::Int(v as i64));
    Ok(Json::obj()
        .with("kind", kind.into())
        .with("path", path.into())
        .with("real_name", last(path).into())
        .with("readable", look.name(path, parent(inner)).into())
        .with("description", text(row.map(|r| r.description.as_str())))
        .with("source", text(row.and_then(|r| r.source.as_deref())))
        .with("edited_by", text(row.and_then(|r| r.edited_by.as_deref())))
        .with("format", text(row.and_then(|r| r.format.as_deref())))
        .with("size", Json::Int(b.len() as i64))
        .with("unpacked", Json::Int(raw.len() as i64))
        .with("dict", num(dict))
        .with("rst", num(rst))
        .with("viewers", Json::strs(viewers.iter().map(String::as_str)))
        .with("preview", preview::of(inner, &raw)))
}

fn folder(look: &Look, path: &str, inner: &str) -> Json {
    let row: Option<&Row> = look.row(inner).filter(|_| path == inner);
    Json::obj()
        .with("kind", "folder".into())
        .with("path", path.into())
        .with("real_name", last(path).into())
        .with("readable", readable(path, "default", look.kinds).into())
        .with("description", text(row.map(|r| r.description.as_str())))
        .with("folders", texts(row.and_then(|r| r.folders.as_ref())))
        .with("examples", texts(row.and_then(|r| r.examples.as_ref())))
        .with("count", row.map_or(Json::Null, |r| Json::Int(r.count as i64)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap as BM;
    use std::path::PathBuf as PB;

    use crate::romfs_tree::layout::Layout;
    use crate::romfs_tree::tree::tests::game;

    const DICT3: &str = "37a430ec030000001410e821cb01000000400998244a29a594290db056c30300006819e48b000000040080912b257cabc4002000140883016000100000200002\
        2000002000c0300cb7180000000000e44d3139030000000000000000000000000000010000000400000008000000653d3235342076616c75653d383136207461\
        673d616263323b6e616d653d3235352076616c75653d363339207461673d61626d653d3231302076616c75653d343234207461673d616263303b6e616d653d32\
        31312076616c75653d333534207461673d6175653d373230207461673d616263353b6e616d653d3134362076616c75653d383638207461673d616263363b6e61";

    fn bytes(h: &str) -> Vec<u8> {
        (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect()
    }

    fn put(d: &PB, f: &str, b: &[u8]) {
        std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
        std::fs::write(d.join(f), b).unwrap();
    }

    fn get<'a>(j: &'a Json, k: &str) -> &'a Json {
        j.get(k).unwrap_or_else(|| panic!("no {k} in {j:?}"))
    }

    fn routes(j: &Json) -> Vec<&str> {
        get(j, "viewers").as_arr().unwrap().iter().filter_map(Json::as_str).collect()
    }

    #[test]
    fn feat_a_file_shows_its_row_sizes_dictionary_size_table_entry_and_viewers() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-details-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let dicts: Vec<sarc::Entry> = vec![sarc::Entry { name: "zs.zsdic".into(), data: bytes(DICT3) }];
        put(&d, "Pack/ZsDic.pack.zs", &zs::compress_raw(&sarc::write(&dicts).unwrap(), None).unwrap());
        put(&d, "Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", &zs::compress_raw(b"0123456789", Some(3)).unwrap());
        put(&d, "Banc/Graveyard/notes.txt", b"abc");
        put(&d, "Logic/Room_Prefab_1.logic.root.ainb", b"AIB");
        let es: Vec<sarc::Entry> = vec![sarc::Entry { name: "AI/Tektite.module.ainb".into(), data: vec![7; 12] }, sarc::Entry { name: "Component/x.bgyml".into(), data: vec![1] }];
        put(&d, "Pack/Actor/Enemy_Tektite_Red.pack.zs", &zs::compress_raw(&sarc::write(&es).unwrap(), None).unwrap());
        let mut fs: Files = Files::folder(&d).unwrap();
        let f: PB = d.join("layout.json");
        std::fs::write(
            &f,
            r##"{"name_rules":{"default":"d","banc_map":"m","actor":"a"},"viewer_keys":{"{map}":"m","{path}":"p","{stem}":"s"},"rows":[
            {"path":"Banc","description":"maps","name":"default","count":2},
            {"path":"Banc/*","description":"one map","name":"banc_map","count":2,"format":"BYML","source":"src.rs","edited_by":"gates.rs","folders":["Graveyard"],"examples":["a"],"viewers":["#map={map}","#tab=romfs&sub=groups&map={map}","f={path}&s={stem}"]},
            {"path":"Logic","description":"logic","name":"default","count":1,"viewers":["#tab=romfs&sub=graph&g=seq:{path}"]},
            {"path":"Pack/Actor","description":"actors","name":"actor","count":1,"viewers":["#tab=romfs&sub=graph&g=kind:{stem}"]},
            {"path":"AI","description":"graphs","name":"default","count":0,"viewers":["#tab=romfs&sub=graph&g=seq:{path}"]}]}"##,
        )
        .unwrap();
        let l: Layout = Layout::load(&f).unwrap();
        let k: BM<String, String> = BM::from([("Enemy_Tektite_Red".to_string(), "Red Tektite".to_string())]);
        let look: Look = Look { layout: Some(&l), kinds: &k, changes: None, only: false };
        let ix: Index = Index::build(&fs, &look).unwrap();
        let facts: Facts = Facts { rst: None, groups: Some(vec![("Room_Prefab_1.logic.root".into(), "Graveyard_Child".into()), ("Room_Prefab_1.logic.root".into(), "Kakariko_Adult".into()), ("Other.logic.root".into(), "Nope".into())]) };
        let mut ask = |p: &str| of(&mut fs, &ix, &look, &facts, None, p).unwrap();

        let m: Json = ask("Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs").unwrap();
        assert_eq!((get(&m, "kind").as_str(), get(&m, "readable").as_str(), get(&m, "real_name").as_str()), (Some("file"), Some("Graveyard (child, static)"), Some("Graveyard_Child_Static.bcett.byml.zs")));
        assert_eq!((get(&m, "dict").as_i64(), get(&m, "unpacked").as_i64(), get(&m, "size").as_i64()), (Some(3), Some(10), Some(zs::compress_raw(b"0123456789", Some(3)).unwrap().len() as i64)));
        assert_eq!((get(&m, "description").as_str(), get(&m, "source").as_str(), get(&m, "edited_by").as_str(), get(&m, "format").as_str()), (Some("one map"), Some("src.rs"), Some("gates.rs"), Some("BYML")));
        assert_eq!(get(&m, "rst"), &Json::Null);
        assert_eq!(routes(&m), ["#map=Graveyard_Child", "#tab=romfs&sub=groups&map=Graveyard_Child", "f=Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs&s=Graveyard_Child_Static"]);

        let t: Json = ask("Banc/Graveyard/notes.txt").unwrap();
        assert_eq!((get(&t, "dict"), get(&t, "size").as_i64(), get(&t, "unpacked").as_i64()), (&Json::Null, Some(3), Some(3)));

        let g: Json = ask("Logic/Room_Prefab_1.logic.root.ainb").unwrap();
        assert_eq!(routes(&g), ["#tab=romfs&sub=graph&g=seq:Logic/Room_Prefab_1.logic.root.ainb", "#tab=romfs&sub=groups&map=Graveyard_Child", "#tab=romfs&sub=groups&map=Kakariko_Adult"]);

        let p: Json = ask("Pack/Actor/Enemy_Tektite_Red.pack.zs").unwrap();
        assert_eq!((get(&p, "kind").as_str(), get(&p, "readable").as_str(), get(&p, "dict")), (Some("archive"), Some("Red Tektite"), &Json::Null));
        assert_eq!(routes(&p), ["#tab=romfs&sub=graph&g=kind:Enemy_Tektite_Red"]);

        let a: Json = ask("Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/Tektite.module.ainb").unwrap();
        assert_eq!((get(&a, "kind").as_str(), get(&a, "size").as_i64(), get(&a, "unpacked").as_i64(), get(&a, "description").as_str()), (Some("member"), Some(12), Some(12), None));
        assert_eq!(routes(&a), ["#tab=romfs&sub=graph&g=ai:Enemy_Tektite_Red:AI/Tektite.module.ainb"]);
        assert_eq!((get(&p, "preview").get("kind"), get(&a, "preview").get("note")), (Some(&Json::from("sarc")), Some(&Json::from("format: not an ainb 0x408"))));
        assert_eq!(get(&m, "preview").get("bytes"), Some(&Json::from("30313233343536373839")));
        assert_eq!(routes(&ask("Pack/Actor/Enemy_Tektite_Red.pack.zs/Component/x.bgyml").unwrap()), Vec::<&str>::new());

        let mf: Json = ask("Pack/Actor/Enemy_Tektite_Red.pack.zs/AI").unwrap();
        assert_eq!((get(&mf, "kind").as_str(), get(&mf, "description").as_str()), (Some("folder"), None));

        let b: Json = ask("Banc/Graveyard").unwrap();
        assert_eq!((get(&b, "kind").as_str(), get(&b, "description").as_str(), get(&b, "count").as_i64()), (Some("folder"), Some("one map"), Some(2)));
        assert_eq!((get(&b, "folders"), get(&b, "examples")), (&Json::strs(["Graveyard"]), &Json::strs(["a"])));
        assert_eq!(get(&ask("").unwrap(), "kind").as_str(), Some("folder"));

        for gone in ["Nope", "Banc/Grave", "Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/none.ainb", "Pack/Actor/Enemy_Tektite_Red.pack.zs/A"] {
            assert!(ask(gone).is_none(), "{gone}");
        }
        for bad in ["../x", "Banc//Graveyard", "Banc/", "a\\..\\x", "C:x"] {
            assert!(of(&mut fs, &ix, &look, &facts, None, bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bug_a_pack_member_or_member_folder_shows_a_game_root_folder_s_description() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-details-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        put(&d, "AI/g.ainb", b"AIB");
        let dicts: Vec<sarc::Entry> = vec![sarc::Entry { name: "zs.zsdic".into(), data: bytes(DICT3) }];
        put(&d, "Pack/ZsDic.pack.zs", &zs::compress_raw(&sarc::write(&dicts).unwrap(), None).unwrap());
        let es: Vec<sarc::Entry> = vec![sarc::Entry { name: "AI/t.ainb".into(), data: vec![7; 4] }];
        put(&d, "Pack/Actor/T.pack.zs", &zs::compress_raw(&sarc::write(&es).unwrap(), None).unwrap());
        let mut fs: Files = Files::folder(&d).unwrap();
        let f: PB = d.join("layout.json");
        std::fs::write(
            &f,
            r##"{"name_rules":{"default":"d"},"viewer_keys":{},"rows":[
            {"path":"","description":"root","name":"default","count":0},
            {"path":"AI","description":"game-wide graphs","name":"default","count":1,"format":"AINB"},
            {"path":"Pack/Actor","description":"actors","name":"default","count":1}]}"##,
        )
        .unwrap();
        let l: Layout = Layout::load(&f).unwrap();
        let k: BM<String, String> = BM::new();
        let look: Look = Look { layout: Some(&l), kinds: &k, changes: None, only: false };
        let mut ix: Index = Index::build(&fs, &look).unwrap();
        let facts: Facts = Facts::default();
        let mut desc = |p: &str| -> (Json, Json) {
            let j: Json = of(&mut fs, &ix, &look, &facts, None, p).unwrap().unwrap();
            (get(&j, "description").clone(), j.get("format").cloned().unwrap_or(Json::Null))
        };
        assert_eq!(desc("AI/g.ainb"), (Json::from("game-wide graphs"), Json::from("AINB")));
        assert_eq!(desc("AI").0, Json::from("game-wide graphs"));
        assert_eq!(desc("Pack/Actor/T.pack.zs/AI/t.ainb"), (Json::Null, Json::Null));
        assert_eq!(desc("Pack/Actor/T.pack.zs/AI").0, Json::Null);
        let mut rows = |p: &str| -> Vec<Option<String>> { crate::romfs_tree::tree::children(&mut fs, &mut ix, &look, p, 0).unwrap().unwrap().nodes.into_iter().map(|n| n.description).collect() };
        assert_eq!(rows(""), [Some("game-wide graphs".to_string()), None]);
        assert_eq!(rows("Pack/Actor/T.pack.zs"), [None]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_the_real_game_gives_dictionaries_size_table_entries_and_viewer_routes() {
        let Some(root): Option<PB> = game() else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let l: Layout = Layout::builtin().unwrap();
        let k: BM<String, String> = BM::new();
        let look: Look = Look { layout: Some(&l), kinds: &k, changes: None, only: false };
        let mut fs: Files = Files::folder(&root).unwrap();
        let ix: Index = Index::build(&fs, &look).unwrap();
        let mut facts: Facts = Facts::default();
        facts.load(&mut fs).unwrap();
        let mut ask = |p: &str| of(&mut fs, &ix, &look, &facts, None, p).unwrap().unwrap();
        let g: Json = ask("Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs");
        assert_eq!(get(&g, "dict").as_i64(), Some(3));
        assert!(get(&g, "unpacked").as_i64() > get(&g, "size").as_i64());
        assert_eq!(routes(&g)[..2], ["#map=Graveyard_Child", "#tab=romfs&sub=groups&map=Graveyard_Child"]);
        let t: Json = ask("Pack/Actor/Enemy_Tektite_Red.pack.zs");
        println!("Tektite pack: rst {:?}, size {:?}, unpacked {:?}", get(&t, "rst"), get(&t, "size"), get(&t, "unpacked"));
        assert_eq!(get(&t, "dict").as_i64(), Some(4));
        assert!(get(&t, "rst").as_i64().is_some());
        let a: Json = ask("Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/EnemyTektite.brain.LandBattle.module.ainb");
        println!("member rst {:?}", get(&a, "rst"));
        assert_eq!(routes(&a), ["#tab=romfs&sub=graph&g=ai:Enemy_Tektite_Red:AI/EnemyTektite.brain.LandBattle.module.ainb"]);
        let e: Json = ask("Event/EventFlow/Animal_Cow.bfevfl.zs");
        assert_eq!(routes(&e), ["#tab=romfs&sub=graph&g=evflow:Animal_Cow"]);
    }
}
