use std::collections::BTreeMap as BM;

use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::sarc;

use crate::files::Files;
use crate::romfs_tree::changes::{Change, ChangeSet, Mark};
use crate::romfs_tree::layout::{Layout, Row};
use crate::romfs_tree::names::readable;

pub const PAGE: usize = 500;
const ARCHIVES: [&str; 3] = [".pack.zs", ".sarc.zs", ".blarc.zs"];
const UNCHECKED: &str = "Not checked:";

pub struct Index {
    paths: Vec<String>,
    names: Vec<String>,
    members: BM<String, Vec<(String, String)>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Folder,
    File,
    Archive,
    Member,
}

#[derive(Debug)]
pub struct Node {
    pub path: String,
    pub real_name: String,
    pub readable: String,
    pub kind: Kind,
    pub size: Option<u64>,
    pub count: Option<usize>,
    pub description: Option<String>,
    pub unchecked: bool,
    pub change: Option<Change>,
    pub below: Option<(usize, usize)>,
}

#[derive(Debug)]
pub struct Page {
    pub nodes: Vec<Node>,
    pub total: usize,
    pub from: usize,
}

pub struct Look<'a> {
    pub layout: Option<&'a Layout>,
    pub kinds: &'a BM<String, String>,
    pub changes: Option<&'a ChangeSet>,
    pub only: bool,
}

impl Index {
    pub fn build(fs: &Files, look: &Look) -> Res<Index> {
        let paths: Vec<String> = fs.all()?;
        let names: Vec<String> = paths.iter().map(|p| look.name(p, parent(p))).collect();
        Ok(Index { paths, names, members: BM::new() })
    }

    pub fn kept<'a>(slot: &'a mut Option<Index>, fs: &Files, look: &Look) -> Res<&'a mut Index> {
        match slot {
            Some(i) => Ok(i),
            None => Ok(slot.insert(Index::build(fs, look)?)),
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.paths.iter().zip(&self.names).flat_map(move |(p, n)| std::iter::once((p.as_str(), n.as_str())).chain(self.members.get(p).into_iter().flatten().map(|(m, r)| (m.as_str(), r.as_str()))))
    }

    pub(super) fn under(&self, pre: &str) -> &[String] {
        let start: usize = self.paths.partition_point(|p| p.as_str() < pre);
        let n: usize = self.paths[start..].partition_point(|p| p.starts_with(pre));
        &self.paths[start..start + n]
    }

    pub(super) fn has(&self, p: &str) -> bool {
        self.paths.binary_search_by(|x| x.as_str().cmp(p)).is_ok()
    }
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Folder => "folder",
            Kind::File => "file",
            Kind::Archive => "archive",
            Kind::Member => "member",
        }
    }
}

impl Node {
    fn json(&self) -> Json {
        let num = |n: Option<u64>| n.map_or(Json::Null, |v| Json::Int(v as i64));
        Json::obj()
            .with("path", self.path.as_str().into())
            .with("real_name", self.real_name.as_str().into())
            .with("readable", self.readable.as_str().into())
            .with("kind", self.kind.name().into())
            .with("size", num(self.size))
            .with("count", num(self.count.map(|c| c as u64)))
            .with("description", self.description.as_deref().map_or(Json::Null, Json::from))
            .with("unchecked", self.unchecked.into())
            .with("change", self.change.map_or("none", Change::name).into())
            .with("below", self.below.map_or(Json::Null, |(a, c)| Json::obj().with("added", num(Some(a as u64))).with("changed", num(Some(c as u64)))))
    }
}

impl Page {
    pub fn json(&self) -> Json {
        Json::obj().with("nodes", Json::Arr(self.nodes.iter().map(Node::json).collect())).with("total", Json::Int(self.total as i64)).with("from", Json::Int(self.from as i64))
    }
}

impl Look<'_> {
    pub(super) fn row(&self, folder: &str) -> Option<&Row> {
        self.layout.and_then(|l| l.row_for(folder))
    }

    fn folder(&self, path: &str, inner: &str, count: usize) -> Node {
        let d: Option<String> = self.row(inner).filter(|_| path == inner).and_then(|r| r.description.lines().next()).map(str::to_string);
        Node {
            path: path.to_string(),
            real_name: last(path).to_string(),
            readable: readable(path, "default", self.kinds),
            kind: Kind::Folder,
            size: None,
            count: Some(count),
            unchecked: d.as_deref().is_some_and(|t| t.starts_with(UNCHECKED)),
            description: d,
            change: None,
            below: None,
        }
    }

    pub(super) fn mark(&self, p: &str) -> Option<Mark> {
        self.changes.and_then(|c| c.get(p))
    }

    fn keep(&self, path: &str, all: &mut Vec<(String, Option<usize>)>) {
        if let Some(c) = self.changes.filter(|_| self.only) {
            all.retain(|(n, _)| c.touches(&join(path, n)));
        }
    }

    fn marked(&self, mut n: Node) -> Node {
        if let Some(c) = self.changes {
            n.change = c.get(&n.path).map(|m| m.change);
            n.below = matches!(n.kind, Kind::Folder | Kind::Archive).then(|| c.below(&n.path));
        }
        n
    }

    pub(super) fn name(&self, path: &str, inner_parent: &str) -> String {
        readable(path, self.row(inner_parent).map_or("default", |r| r.name.as_str()), self.kinds)
    }

    fn file(&self, path: &str, inner_parent: &str, kind: Kind, size: Option<u64>) -> Node {
        Node { path: path.to_string(), real_name: last(path).to_string(), readable: self.name(path, inner_parent), kind, size, count: None, description: None, unchecked: false, change: None, below: None }
    }
}

pub(super) fn last(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

pub(super) fn parent(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |x| x.0)
}

pub(super) fn checked(path: &str) -> Res<()> {
    if !path.is_empty() {
        crate::files::safe(path)?;
    }
    Ok(())
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { format!("{a}/{b}") }
}

pub(super) fn is_archive(p: &str) -> bool {
    ARCHIVES.iter().any(|s| p.ends_with(s))
}

fn group<'a>(rest: impl Iterator<Item = &'a str>) -> Vec<(String, Option<usize>)> {
    let mut dirs: BM<String, usize> = BM::new();
    let mut files: Vec<String> = Vec::new();
    for r in rest {
        match r.split_once('/') {
            Some((d, _)) => *dirs.entry(d.to_string()).or_default() += 1,
            None => files.push(r.to_string()),
        }
    }
    files.sort();
    dirs.into_iter().map(|(d, n)| (d, Some(n))).chain(files.into_iter().map(|f| (f, None))).collect()
}

fn window(all: Vec<(String, Option<usize>)>, from: usize) -> (usize, Vec<(String, Option<usize>)>) {
    let total: usize = all.len();
    (total, all.into_iter().skip(from).take(PAGE).collect())
}

pub(super) fn archive_in<'p>(path: &'p str, known: impl Fn(&str) -> bool) -> Option<(&'p str, &'p str)> {
    path.match_indices('/').map(|m| m.0).chain(std::iter::once(path.len())).map(|i| (&path[..i], path.get(i + 1..).unwrap_or(""))).find(|(a, _)| is_archive(a) && known(a))
}

pub fn children(fs: &mut Files, ix: &mut Index, look: &Look, path: &str, from: usize) -> Res<Option<Page>> {
    checked(path)?;
    if let Some((arc, inner)) = archive_in(path, |a| ix.has(a) || look.mark(a).is_some()) {
        return members(fs, ix, look, arc, inner, from);
    }
    let pre: String = if path.is_empty() { String::new() } else { format!("{path}/") };
    let mut under: Vec<&str> = ix.under(&pre).iter().map(|p| &p[pre.len()..]).collect();
    if let Some(c) = look.changes {
        under.extend(c.under(path).filter(|(_, m)| m.change == Change::Added).map(|(r, _)| r));
    }
    if under.is_empty() {
        return Ok(None);
    }
    let mut all: Vec<(String, Option<usize>)> = group(under.into_iter());
    look.keep(path, &mut all);
    let (total, shown): (usize, Vec<(String, Option<usize>)>) = window(all, from);
    let mut nodes: Vec<Node> = Vec::new();
    for (name, count) in shown {
        let p: String = join(path, &name);
        let n: Node = match count {
            Some(n) => look.folder(&p, &p, n),
            None => {
                let size: Option<u64> = match look.mark(&p) {
                    Some(m) => Some(m.size),
                    None => fs.size(&p)?,
                };
                look.file(&p, path, if is_archive(&p) { Kind::Archive } else { Kind::File }, size)
            }
        };
        nodes.push(look.marked(n));
    }
    Ok(Some(Page { nodes, total, from }))
}

fn members(fs: &mut Files, ix: &mut Index, look: &Look, arc: &str, inner: &str, from: usize) -> Res<Option<Page>> {
    let mut sizes: BM<String, u64> = BM::new();
    if ix.has(arc) {
        let b: Vec<u8> = fs.read_zs(arc)?;
        sizes = sarc::parse(&b)?.into_iter().map(|e| (e.name, e.data.len() as u64)).collect();
        if !ix.members.contains_key(arc) {
            let all: Vec<(String, String)> = sizes
                .keys()
                .map(|k| {
                    let p: String = format!("{arc}/{k}");
                    let n: String = look.name(&p, parent(k));
                    (p, n)
                })
                .collect();
            ix.members.insert(arc.to_string(), all);
        }
    }
    if let Some(c) = look.changes {
        sizes.extend(c.under(arc).filter(|(_, m)| m.change != Change::Removed).map(|(k, m)| (k.to_string(), m.size)));
    }
    let pre: String = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    let under: Vec<&str> = sizes.keys().filter_map(|k| k.strip_prefix(pre.as_str())).collect();
    if under.is_empty() && !inner.is_empty() {
        return Ok(None);
    }
    let mut all: Vec<(String, Option<usize>)> = group(under.into_iter());
    look.keep(&if inner.is_empty() { arc.to_string() } else { format!("{arc}/{inner}") }, &mut all);
    let (total, shown): (usize, Vec<(String, Option<usize>)>) = window(all, from);
    let mut nodes: Vec<Node> = Vec::new();
    for (name, count) in shown {
        let i: String = join(inner, &name);
        let p: String = format!("{arc}/{i}");
        let n: Node = match count {
            Some(n) => look.folder(&p, &i, n),
            None => look.file(&p, inner, Kind::Member, sizes.get(&i).copied()),
        };
        nodes.push(look.marked(n));
    }
    Ok(Some(Page { nodes, total, from }))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use ootrr_core::error::Error;
    use std::path::PathBuf as PB;
    use std::time::Instant;

    fn none() -> BM<String, String> {
        BM::new()
    }

    fn names(p: &Page) -> Vec<(&str, Kind, Option<usize>)> {
        p.nodes.iter().map(|n| (n.real_name.as_str(), n.kind, n.count)).collect()
    }

    #[test]
    fn feat_a_folder_lists_its_folders_then_its_files_500_at_a_time() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in ["Banc/Graveyard/a.bcett.byml.zs", "Banc/Graveyard/b.bcett.byml.zs", "Banc/x.bin", "Pack/Actor/A.pack.zs"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "12345").unwrap();
        }
        std::fs::create_dir_all(d.join("Tex")).unwrap();
        for i in 0..1200 {
            std::fs::write(d.join(format!("Tex/t{i:04}.bntx.zs")), "").unwrap();
        }
        let mut fs: Files = crate::files::tests::folder(&d);
        let k: BM<String, String> = none();
        let look: Look = Look { layout: None, kinds: &k, changes: None, only: false };
        let mut ix: Index = Index::build(&fs, &look).unwrap();
        let root: Page = children(&mut fs, &mut ix, &look, "", 0).unwrap().unwrap();
        assert_eq!(names(&root), [("Banc", Kind::Folder, Some(3)), ("Pack", Kind::Folder, Some(1)), ("Tex", Kind::Folder, Some(1200))]);
        let banc: Page = children(&mut fs, &mut ix, &look, "Banc", 0).unwrap().unwrap();
        assert_eq!(names(&banc), [("Graveyard", Kind::Folder, Some(2)), ("x.bin", Kind::File, None)]);
        assert_eq!(banc.nodes[1].size, Some(5));
        assert_eq!(banc.nodes[1].path, "Banc/x.bin");
        let pack: Page = children(&mut fs, &mut ix, &look, "Pack/Actor", 0).unwrap().unwrap();
        assert_eq!(pack.nodes[0].kind, Kind::Archive);
        let pages: Vec<(usize, usize, String)> = [0, 500, 1000]
            .iter()
            .map(|&f| {
                let p: Page = children(&mut fs, &mut ix, &look, "Tex", f).unwrap().unwrap();
                (p.total, p.nodes.len(), p.nodes[0].real_name.clone())
            })
            .collect();
        assert_eq!(pages, [(1200, 500, "t0000.bntx.zs".to_string()), (1200, 500, "t0500.bntx.zs".to_string()), (1200, 200, "t1000.bntx.zs".to_string())]);
        assert_eq!(children(&mut fs, &mut ix, &look, "Tex", 1200).unwrap().unwrap().nodes.len(), 0);
        for bad in ["../x", "Banc/../Pack", "Banc//Graveyard", "/Banc", "Banc/", "a\\..\\x", "C:x"] {
            assert!(matches!(children(&mut fs, &mut ix, &look, bad, 0), Err(Error::BadPath(_))), "{bad}");
        }
        for gone in ["Nope", "Banc/x.bin", "Ban"] {
            assert!(children(&mut fs, &mut ix, &look, gone, 0).unwrap().is_none(), "{gone}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_a_folder_shows_the_first_line_of_its_row_and_marks_unchecked_ones() {
        let f: PB = std::env::temp_dir().join(format!("ootrr-devtools-tree-layout-{}.json", std::process::id()));
        std::fs::write(
            &f,
            r##"{"name_rules":{"default":"d","banc_map":"m"},"viewer_keys":{},"rows":[
            {"path":"","description":"root","name":"default","count":0},
            {"path":"Banc","description":"Maps.\nMore.","name":"default","count":0},
            {"path":"Banc/*","description":"Not checked: one map","name":"banc_map","count":0}]}"##,
        )
        .unwrap();
        let l: Layout = Layout::load(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        let k: BM<String, String> = none();
        let look: Look = Look { layout: Some(&l), kinds: &k, changes: None, only: false };
        let b: Node = look.folder("Banc", "Banc", 3);
        assert_eq!((b.description.as_deref(), b.unchecked), (Some("Maps."), false));
        let g: Node = look.folder("Banc/Graveyard", "Banc/Graveyard", 3);
        assert_eq!((g.description.as_deref(), g.unchecked, g.readable.as_str()), (Some("Not checked: one map"), true, "Graveyard"));
        let m: Node = look.file("Banc/Graveyard/Graveyard_Child_Static.bcett.byml.zs", "Banc/Graveyard", Kind::File, None);
        assert_eq!(m.readable, "Graveyard (child, static)");
        let j: Json = m.json();
        assert_eq!(j.get("change").and_then(Json::as_str), Some("none"));
        assert_eq!(j.get("size"), Some(&Json::Null));
    }

    #[test]
    fn feat_a_loaded_mod_marks_nodes_and_changed_only_keeps_folders_with_changes_below() {
        let (d, mut fs, m): (PB, Files, crate::mods::Mod) = crate::romfs_tree::changes::tests::fixture("tree");
        let cs: ChangeSet = crate::romfs_tree::changes::of(&mut fs, &m).unwrap();
        let k: BM<String, String> = none();
        let all: Look = Look { layout: None, kinds: &k, changes: Some(&cs), only: false };
        let only: Look = Look { layout: None, kinds: &k, changes: Some(&cs), only: true };
        let mut ix: Index = Index::build(&fs, &all).unwrap();
        let mut list = |look: &Look, p: &str| -> Vec<(String, &'static str, Option<(usize, usize)>)> {
            let pg: Page = children(&mut fs, &mut ix, look, p, 0).unwrap().unwrap();
            pg.nodes.iter().map(|n| (n.real_name.clone(), n.change.map_or("none", Change::name), n.below)).collect()
        };
        let s = |n: &str, c: &'static str, b: Option<(usize, usize)>| (n.to_string(), c, b);
        assert_eq!(list(&all, ""), [s("Banc", "none", Some((0, 2))), s("New", "none", Some((1, 0))), s("Pack", "none", Some((1, 1))), s("Tex", "none", Some((0, 0)))]);
        assert_eq!(list(&only, ""), [s("Banc", "none", Some((0, 2))), s("New", "none", Some((1, 0))), s("Pack", "none", Some((1, 1)))]);
        assert_eq!(list(&only, "Banc"), [s("Graveyard", "none", Some((0, 1))), s("Other", "none", Some((0, 1)))]);
        assert_eq!(list(&only, "Banc/Other"), [s("diff.bin", "changed", None)]);
        assert_eq!(list(&all, "New"), [s("n.bin", "added", None)]);
        assert_eq!(list(&only, "Pack/Actor"), [s("A.pack.zs", "changed", Some((0, 1))), s("C.pack.zs", "added", Some((1, 0)))]);
        assert_eq!(list(&all, "Pack/Actor/A.pack.zs/Component"), [s("b.bgyml", "none", None), s("c.bgyml", "removed", None)]);
        assert_eq!(list(&only, "Pack/Actor/A.pack.zs"), [s("AI", "none", Some((0, 1))), s("Component", "none", Some((0, 0)))]);
        assert_eq!(list(&all, "Pack/Actor/C.pack.zs/AI"), [s("c.ainb", "added", None)]);
        let bare: Look = Look { layout: None, kinds: &k, changes: None, only: true };
        assert_eq!(list(&bare, "").len(), 3);
        assert!(children(&mut fs, &mut ix, &bare, "New", 0).unwrap().is_none());
        let c: Page = children(&mut fs, &mut ix, &all, "Pack/Actor/C.pack.zs/AI", 0).unwrap().unwrap();
        assert_eq!(c.nodes.iter().map(|n| n.kind).collect::<Vec<Kind>>(), [Kind::Member]);
        let n: Page = children(&mut fs, &mut ix, &all, "Pack/Actor", 0).unwrap().unwrap();
        let j: Json = n.nodes[0].json();
        assert_eq!((j.get("change").and_then(Json::as_str), j.get("below").and_then(|b| b.get("changed")).and_then(Json::as_i64)), (Some("changed"), Some(1)));
        assert_eq!(n.nodes.iter().find(|x| x.real_name == "C.pack.zs").and_then(|x| x.size), Some(cs.get("Pack/Actor/C.pack.zs").unwrap().size));
        std::fs::remove_dir_all(&d).unwrap();
    }

    pub(in crate::romfs_tree) fn game() -> Option<PB> {
        let r: PB = PB::from(std::env::var("OOTRR_ROMFS").ok().filter(|r| !r.is_empty())?);
        Some(r)
    }

    #[test]
    fn feat_the_real_game_lists_its_folders_and_opens_actor_packs() {
        let Some(root): Option<PB> = game() else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let layout: Layout = Layout::builtin().unwrap();
        let k: BM<String, String> = none();
        let look: Look = Look { layout: Some(&layout), kinds: &k, changes: None, only: false };
        let t: Instant = Instant::now();
        let mut fs: Files = Files::folder(&root).unwrap();
        let mut ix: Index = Index::build(&fs, &look).unwrap();
        println!("index of {} paths in {:?}", ix.paths.len(), t.elapsed());
        let t: Instant = Instant::now();
        let root: Page = children(&mut fs, &mut ix, &look, "", 0).unwrap().unwrap();
        println!("root in {:?}", t.elapsed());
        assert_eq!(root.total, 50);
        assert!(root.nodes.iter().all(|n| n.kind == Kind::Folder));
        let mut tops: Vec<&str> = layout.rows.iter().map(|r| r.path.as_str()).filter(|p| !p.is_empty() && !p.contains('/')).collect();
        tops.sort();
        assert_eq!(root.nodes.iter().map(|n| n.path.as_str()).collect::<Vec<&str>>(), tops);
        let t: Instant = Instant::now();
        let tex: Page = children(&mut fs, &mut ix, &look, "Tex", 0).unwrap().unwrap();
        println!("Tex ({} children) in {:?}", tex.total, t.elapsed());
        assert_eq!(children(&mut fs, &mut ix, &look, "Pack/Actor", 0).unwrap().unwrap().total, 8373);
        let tek: Page = children(&mut fs, &mut ix, &look, "Pack/Actor/Enemy_Tektite_Red.pack.zs", 0).unwrap().unwrap();
        let below: usize = tek.nodes.iter().map(|n| n.count.unwrap_or(1)).sum();
        println!("Tektite: {:?}", names(&tek));
        assert_eq!(below, 171);
        let count = |n: &str| tek.nodes.iter().find(|x| x.real_name == n && x.kind == Kind::Folder).and_then(|x| x.count);
        assert_eq!((count("AI"), count("Component")), (Some(28), Some(54)));
        let ai: Page = children(&mut fs, &mut ix, &look, "Pack/Actor/Enemy_Tektite_Red.pack.zs/AI", 0).unwrap().unwrap();
        assert!(ai.nodes.iter().all(|n| n.path.starts_with("Pack/Actor/Enemy_Tektite_Red.pack.zs/AI/")));
        let banc: Page = children(&mut fs, &mut ix, &look, "Banc/Graveyard", 0).unwrap().unwrap();
        let first: &Node = banc.nodes.iter().find(|n| n.kind == Kind::File).unwrap();
        assert_eq!(first.readable, "Graveyard (adult, dynamic)");
    }
}
