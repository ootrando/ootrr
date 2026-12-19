use ootrr_core::json::Json;

use crate::romfs_tree::changes::Change;
use crate::romfs_tree::tree::{Index, Look, archive_in, parent};

pub const CAP: usize = 200;

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub path: String,
    pub readable: String,
    pub change: Option<Change>,
}

#[derive(Debug)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub more: bool,
}

impl Found {
    pub fn json(&self) -> Json {
        let hits: Vec<Json> = self.hits.iter().map(|h| Json::obj().with("path", h.path.as_str().into()).with("readable", h.readable.as_str().into()).with("change", h.change.map_or("none", Change::name).into())).collect();
        Json::obj().with("hits", Json::Arr(hits)).with("more", self.more.into())
    }
}

fn added(look: &Look) -> Vec<(String, String)> {
    let Some(c) = look.changes else {
        return Vec::new();
    };
    let named = |p: &str| -> String { look.name(p, archive_in(p, |a| a.len() < p.len()).map_or(parent(p), |(_, i)| parent(i))) };
    c.added().map(|p| (p.to_string(), named(p))).collect()
}

pub fn search(ix: &Index, look: &Look, q: &str) -> Found {
    let q: String = q.to_lowercase();
    let mut hits: Vec<Hit> = Vec::new();
    if q.chars().count() < 2 {
        return Found { hits, more: false };
    }
    let extra: Vec<(String, String)> = added(look);
    for (p, r) in ix.entries().chain(extra.iter().map(|(p, r)| (p.as_str(), r.as_str()))) {
        if !(p.to_lowercase().contains(&q) || r.to_lowercase().contains(&q)) {
            continue;
        }
        let change: Option<Change> = look.mark(p).map(|m| m.change);
        if look.only && change.is_none() {
            continue;
        }
        if hits.len() == CAP {
            return Found { hits, more: true };
        }
        hits.push(Hit { path: p.to_string(), readable: r.to_string(), change });
    }
    Found { hits, more: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap as BM;
    use std::path::PathBuf as PB;

    use ootrr_core::sarc;

    use crate::files::Files;
    use crate::romfs_tree::layout::Layout;
    use crate::romfs_tree::tree::tests::game;
    use crate::romfs_tree::tree::{Look, children};

    fn paths(f: &Found) -> Vec<&str> {
        f.hits.iter().map(|h| h.path.as_str()).collect()
    }

    #[test]
    fn feat_search_finds_files_by_real_or_readable_name_and_members_of_opened_archives() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in ["Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", "Banc/x.bin", "Tex/a.bntx.zs"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "1").unwrap();
        }
        std::fs::create_dir_all(d.join("Pack/Actor")).unwrap();
        let es: Vec<sarc::Entry> = vec![sarc::Entry { name: "AI/Tektite_Jump.ainb".into(), data: vec![1] }];
        std::fs::write(d.join("Pack/Actor/Enemy_Tektite_Red.pack.zs"), ootrr_core::zs::compress_raw(&sarc::write(&es).unwrap(), None).unwrap()).unwrap();
        for i in 0..205 {
            std::fs::write(d.join(format!("Tex/hit{i:03}.bntx.zs")), "").unwrap();
        }
        let f: PB = d.join("layout.json");
        std::fs::write(
            &f,
            r##"{"name_rules":{"default":"d","banc_map":"m","actor":"a"},"viewer_keys":{},"rows":[
            {"path":"Banc/*","description":"maps","name":"banc_map","count":0},
            {"path":"Pack/Actor","description":"actors","name":"actor","count":0}]}"##,
        )
        .unwrap();
        let l: Layout = Layout::load(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        let k: BM<String, String> = [("Enemy_Tektite_Red".to_string(), "Red Tektite".to_string())].into_iter().collect();
        let look: Look = Look { layout: Some(&l), kinds: &k, changes: None, only: false };
        let mut fs: Files = crate::files::tests::folder(&d);
        let mut ix: Index = Index::build(&fs, &look).unwrap();
        assert_eq!(paths(&search(&ix, &look,"GRAVEYARD_child")), ["Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs"]);
        let r: Found = search(&ix, &look,"graveyard (child");
        assert_eq!(r.hits, [Hit { path: "Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs".into(), readable: "Graveyard (child, static)".into(), change: None }]);
        assert_eq!(paths(&search(&ix, &look,"red tektite")), ["Pack/Actor/Enemy_Tektite_Red.pack.zs"]);
        assert_eq!(paths(&search(&ix, &look,"jump")), Vec::<&str>::new());
        children(&mut fs, &mut ix, &look, "Pack/Actor/Enemy_Tektite_Red.pack.zs", 0).unwrap().unwrap();
        assert_eq!(paths(&search(&ix, &look,"jump")), ["Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/Tektite_Jump.ainb"]);
        assert_eq!(paths(&search(&ix, &look,"tektite")), ["Pack/Actor/Enemy_Tektite_Red.pack.zs", "Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/Tektite_Jump.ainb"]);
        let many: Found = search(&ix, &look,"hit");
        assert_eq!((many.hits.len(), many.more, many.hits[0].path.as_str()), (CAP, true, "Tex/hit000.bntx.zs"));
        let all: Found = search(&ix, &look,"hit1");
        assert_eq!((all.hits.len(), all.more), (100, false));
        for short in ["", "x", "é"] {
            let s: Found = search(&ix, &look,short);
            assert_eq!((s.hits.len(), s.more), (0, false), "{short}");
        }
        let j: Json = many.json();
        assert_eq!(j.get("more"), Some(&Json::Bool(true)));
        assert_eq!(j.get("hits").and_then(Json::as_arr).map(<[Json]>::len), Some(CAP));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_search_finds_real_game_files_by_real_and_readable_name() {
        let Some(root): Option<PB> = game() else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let layout: Layout = Layout::builtin().unwrap();
        let k: BM<String, String> = BM::new();
        let look: Look = Look { layout: Some(&layout), kinds: &k, changes: None, only: false };
        let ix: Index = Index::build(&Files::folder(&root).unwrap(), &look).unwrap();
        let t: std::time::Instant = std::time::Instant::now();
        let tek: Found = search(&ix, &look,"tektite");
        println!("tektite: {} hits, more {} in {:?}", tek.hits.len(), tek.more, t.elapsed());
        assert!(paths(&tek).contains(&"Pack/Actor/Enemy_Tektite_Red.pack.zs"), "{:?}", paths(&tek));
        let g: Found = search(&ix, &look,"graveyard (child");
        println!("graveyard (child: {:?}", g.hits);
        assert!(paths(&g).contains(&"Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs"));
    }

    #[test]
    fn feat_search_with_changed_only_drops_unchanged_hits() {
        let (d, mut fs, m): (PB, Files, crate::mods::Mod) = crate::romfs_tree::changes::tests::fixture("search-only");
        let cs: crate::romfs_tree::changes::ChangeSet = crate::romfs_tree::changes::of(&mut fs, &m).unwrap();
        let k: BM<String, String> = BM::new();
        let all_look: Look = Look { layout: None, kinds: &k, changes: Some(&cs), only: false };
        let only_look: Look = Look { layout: None, kinds: &k, changes: Some(&cs), only: true };
        let ix: Index = Index::build(&fs, &all_look).unwrap();
        let all_hits: Found = search(&ix, &all_look, ".bin");
        let only_hits: Found = search(&ix, &only_look, ".bin");
        assert!(all_hits.hits.len() > only_hits.hits.len());
        assert!(!only_hits.hits.is_empty());
        assert!(only_hits.hits.iter().all(|h| h.change.is_some()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
