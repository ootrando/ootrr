use std::collections::BTreeMap as BM;
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use ootrr_core::error::Res;
use ootrr_core::sarc::{self, Entry};

use crate::files::Files;
use crate::mods::Mod;
use crate::romfs_tree::tree::{archive_in, is_archive};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Changed,
    Removed,
}

impl Change {
    pub fn name(self) -> &'static str {
        match self {
            Change::Added => "added",
            Change::Changed => "changed",
            Change::Removed => "removed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub change: Change,
    pub size: u64,
}

#[derive(Debug, Default)]
pub struct ChangeSet {
    files: BM<String, Mark>,
    members: BM<String, Mark>,
}

pub enum State {
    Counting,
    Ready(Arc<ChangeSet>),
    Failed(String),
}

type Sets = Vec<Result<Arc<ChangeSet>, String>>;
type Slot = (u64, Option<Sets>);

#[derive(Default)]
pub struct Scan(Arc<Mutex<Slot>>);

fn mark(change: Change, b: &[u8]) -> Mark {
    Mark { change, size: b.len() as u64 }
}

impl ChangeSet {
    pub fn get(&self, p: &str) -> Option<Mark> {
        self.files.get(p).or_else(|| self.members.get(p)).copied()
    }

    pub fn under(&self, p: &str) -> impl Iterator<Item = (&str, Mark)> {
        let side: &BM<String, Mark> = if archive_in(p, |_| true).is_some() { &self.members } else { &self.files };
        let pre: String = if p.is_empty() { String::new() } else { format!("{p}/") };
        let n: usize = pre.len();
        side.range(pre.clone()..).take_while(move |(k, _)| k.starts_with(&pre)).map(move |(k, m)| (&k[n..], *m))
    }

    pub fn below(&self, p: &str) -> (usize, usize) {
        let count = |c: Change| self.under(p).filter(|(_, m)| m.change == c).count();
        (count(Change::Added), count(Change::Changed))
    }

    pub fn touches(&self, p: &str) -> bool {
        self.get(p).is_some() || self.under(p).next().is_some()
    }

    pub fn added(&self) -> impl Iterator<Item = &str> {
        self.files.iter().chain(&self.members).filter(|(_, m)| m.change == Change::Added).map(|(k, _)| k.as_str())
    }

    fn whole(&mut self, rel: &str, change: Change, b: &[u8]) {
        self.files.insert(rel.to_string(), mark(change, b));
    }

    fn inner(&mut self, arc: &str, e: &Entry, change: Change) {
        self.members.insert(format!("{arc}/{}", e.name), mark(change, &e.data));
    }
}

fn walk(root: &P, rel: &str, out: &mut Vec<String>) -> Res<()> {
    let mut es: Vec<fs::DirEntry> = fs::read_dir(root)?.collect::<Result<Vec<fs::DirEntry>, std::io::Error>>()?;
    es.sort_by_key(fs::DirEntry::file_name);
    for e in es {
        let n: String = e.file_name().to_string_lossy().into_owned();
        let r: String = if rel.is_empty() { n } else { format!("{rel}/{n}") };
        let p: PB = e.path();
        if p.is_dir() {
            walk(&p, &r, out)?;
        } else {
            out.push(r);
        }
    }
    Ok(())
}

pub fn of(game: &mut Files, m: &Mod) -> Res<ChangeSet> {
    let mut cs: ChangeSet = ChangeSet::default();
    let mut rels: Vec<String> = Vec::new();
    walk(&m.root, "", &mut rels)?;
    for rel in rels {
        let Some(new) = m.read(&rel)? else {
            continue;
        };
        let Some(old) = game.read_opt(&rel)? else {
            cs.whole(&rel, Change::Added, &new);
            if is_archive(&rel) {
                for e in sarc::parse(&game.unpack(&new)?)? {
                    cs.inner(&rel, &e, Change::Added);
                }
            }
            continue;
        };
        if old == new {
            continue;
        }
        if !rel.ends_with(".zs") {
            cs.whole(&rel, Change::Changed, &new);
            continue;
        }
        let (a, b): (Vec<u8>, Vec<u8>) = (game.unpack(&old)?, game.unpack(&new)?);
        if a == b {
            continue;
        }
        if !is_archive(&rel) {
            cs.whole(&rel, Change::Changed, &new);
            continue;
        }
        let (ga, mb): (Vec<Entry>, Vec<Entry>) = (sarc::parse(&a)?, sarc::parse(&b)?);
        let diff: Vec<(String, Change)> = members(&ga, &mb);
        if diff.is_empty() {
            continue;
        }
        cs.whole(&rel, Change::Changed, &new);
        let by: BM<&str, &Entry> = ga.iter().chain(&mb).map(|e| (e.name.as_str(), e)).collect();
        for (n, c) in diff {
            if let Some(e) = by.get(n.as_str()) {
                cs.inner(&rel, e, c);
            }
        }
    }
    Ok(cs)
}

impl Scan {
    pub fn start(&self, open: impl FnOnce() -> Res<Files> + Send + 'static, mods: Vec<Mod>) {
        let id: u64 = {
            let mut g: MutexGuard<Slot> = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            g.0 += 1;
            g.1 = mods.is_empty().then(Vec::new);
            g.0
        };
        if mods.is_empty() {
            return;
        }
        let slot: Arc<Mutex<Slot>> = Arc::clone(&self.0);
        thread::spawn(move || {
            let sets: Sets = match open() {
                Ok(mut fs) => mods.iter().map(|m| of(&mut fs, m).map(Arc::new).map_err(|e| format!("{}: {e}", m.name))).collect(),
                Err(e) => mods.iter().map(|_| Err(e.to_string())).collect(),
            };
            let mut g: MutexGuard<Slot> = slot.lock().unwrap_or_else(PoisonError::into_inner);
            if g.0 == id {
                g.1 = Some(sets);
            }
        });
    }

    pub fn state(&self, i: usize) -> State {
        let g: MutexGuard<Slot> = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match g.1.as_ref().map(|s| s.get(i)) {
            None => State::Counting,
            Some(None) => State::Failed(format!("no loaded mod {i}")),
            Some(Some(Ok(c))) => State::Ready(Arc::clone(c)),
            Some(Some(Err(e))) => State::Failed(e.clone()),
        }
    }
}

pub fn members(game: &[Entry], modded: &[Entry]) -> Vec<(String, Change)> {
    let old: BM<&str, &[u8]> = game.iter().map(|e| (e.name.as_str(), e.data.as_slice())).collect();
    let new: BM<&str, &[u8]> = modded.iter().map(|e| (e.name.as_str(), e.data.as_slice())).collect();
    let mut out: BM<&str, Change> = BM::new();
    for (n, d) in &new {
        match old.get(n) {
            None => {
                out.insert(n, Change::Added);
            }
            Some(o) if o != d => {
                out.insert(n, Change::Changed);
            }
            _ => {}
        }
    }
    for n in old.keys() {
        if !new.contains_key(n) {
            out.insert(n, Change::Removed);
        }
    }
    out.into_iter().map(|(n, c)| (n.to_string(), c)).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use ootrr_core::byml::{Byml, Node};
    use ootrr_core::zs::compress_raw;

    fn ents(rows: &[(&str, &[u8])]) -> Vec<Entry> {
        rows.iter().map(|(n, d)| Entry { name: n.to_string(), data: d.to_vec() }).collect()
    }

    fn put(root: &P, rel: &str, b: &[u8]) {
        let p: PB = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }

    fn pack(rows: &[(&str, &[u8])]) -> Vec<u8> {
        compress_raw(&sarc::write(&ents(rows)).unwrap(), None).unwrap()
    }

    fn byml(life: i32) -> Vec<u8> {
        let b: Byml = Byml { root: Node::Map(vec![("Life".into(), Node::I32(life))]), version: 7, big: false };
        compress_raw(&b.write().unwrap(), None).unwrap()
    }

    pub(crate) const TEX: &[u8] = b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn rle(b: &[u8]) -> Vec<u8> {
        let n: u32 = b.len() as u32;
        let h: u32 = 1 | (1 << 1) | (n << 3);
        let mut out: Vec<u8> = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0];
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes()[..3]);
        out.push(b[0]);
        out
    }

    pub(crate) fn fixture(tag: &str) -> (PB, Files, Mod) {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-changes-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (g, m): (PB, PB) = (d.join("g"), d.join("m/romfs"));
        for (root, life, a, c) in [(&g, 1, &b"1"[..], true), (&m, 2, &b"9"[..], false)] {
            put(root, "Banc/Graveyard/a.bcett.byml.zs", &byml(life));
            put(root, "Banc/Other/same.bin", b"x");
            put(root, "Banc/Other/diff.bin", if c { b"a" } else { b"b" });
            let mut rows: Vec<(&str, &[u8])> = vec![("AI/a.ainb", a), ("Component/b.bgyml", b"2")];
            if c {
                rows.push(("Component/c.bgyml", b"3"));
            }
            put(root, "Pack/Actor/A.pack.zs", &pack(&rows));
        }
        put(&g, "Tex/t.bntx.zs", &compress_raw(TEX, None).unwrap());
        put(&m, "Tex/t.bntx.zs", &rle(TEX));
        put(&g, "Pack/Actor/B.pack.zs", &pack(&[("AI/x.ainb", b"1"), ("AI/y.ainb", b"2")]));
        let mut raw: Vec<u8> = sarc::write(&ents(&[("AI/x.ainb", b"1"), ("AI/y.ainb", b"2")])).unwrap();
        let at: usize = raw.windows(10).position(|w| w == b"AI/x.ainb\0").unwrap() + 11;
        assert_eq!(raw[at], 0);
        raw[at] = 1;
        put(&m, "Pack/Actor/B.pack.zs", &compress_raw(&raw, None).unwrap());
        put(&m, "New/n.bin", b"new");
        put(&m, "Pack/Actor/C.pack.zs", &pack(&[("AI/c.ainb", b"c")]));
        let game: Files = crate::files::tests::folder(&g);
        (d, game, Mod { name: "m".into(), root: m })
    }

    pub(crate) fn settled(s: &Scan) -> bool {
        for _ in 0..500 {
            if !matches!(s.state(0), State::Counting) {
                return true;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    fn scanned(tag: &str) -> ChangeSet {
        let (d, mut game, m): (PB, Files, Mod) = fixture(tag);
        let cs: ChangeSet = of(&mut game, &m).unwrap();
        fs::remove_dir_all(&d).unwrap();
        cs
    }

    #[test]
    fn feat_a_new_mod_file_is_added_and_its_folders_count_one_added() {
        let cs: ChangeSet = scanned("added");
        assert_eq!(cs.get("New/n.bin"), Some(Mark { change: Change::Added, size: 3 }));
        assert_eq!(cs.below("New"), (1, 0));
        assert_eq!(cs.below(""), (2, 3));
        assert_eq!(cs.get("Pack/Actor/C.pack.zs/AI/c.ainb").map(|m| m.change), Some(Change::Added));
        assert_eq!(cs.below("Pack/Actor/C.pack.zs"), (1, 0));
        assert_eq!(cs.added().collect::<Vec<&str>>(), ["New/n.bin", "Pack/Actor/C.pack.zs", "Pack/Actor/C.pack.zs/AI/c.ainb"]);
    }

    #[test]
    fn feat_a_file_recompressed_with_the_same_content_is_not_changed() {
        assert_ne!(rle(TEX), compress_raw(TEX, None).unwrap());
        let cs: ChangeSet = scanned("recompressed");
        assert_eq!(cs.get("Tex/t.bntx.zs"), None);
        assert_eq!(cs.below("Tex"), (0, 0));
        assert!(!cs.touches("Tex"));
        assert_eq!(cs.get("Banc/Other/same.bin"), None);
    }

    #[test]
    fn feat_a_byml_with_one_value_changed_is_changed() {
        let cs: ChangeSet = scanned("byml");
        assert_eq!(cs.get("Banc/Graveyard/a.bcett.byml.zs").map(|m| m.change), Some(Change::Changed));
        assert_eq!((cs.below("Banc"), cs.below("Banc/Other")), ((0, 2), (0, 1)));
        assert_eq!(cs.get("Banc/Other/diff.bin"), Some(Mark { change: Change::Changed, size: 1 }));
    }

    #[test]
    fn feat_a_pack_with_one_member_changed_marks_the_pack_and_that_member_only() {
        let cs: ChangeSet = scanned("pack");
        let at = |p: &str| cs.get(&format!("Pack/Actor/A.pack.zs{p}")).map(|m| m.change);
        assert_eq!((at(""), at("/AI/a.ainb"), at("/Component/b.bgyml"), at("/Component/c.bgyml")), (Some(Change::Changed), Some(Change::Changed), None, Some(Change::Removed)));
        assert_eq!(cs.below("Pack/Actor/A.pack.zs"), (0, 1));
        assert_eq!(cs.below("Pack/Actor/A.pack.zs/Component"), (0, 0));
        assert!(cs.touches("Pack/Actor/A.pack.zs/Component"));
        assert_eq!(cs.get("Pack/Actor/B.pack.zs"), None);
        assert_eq!(cs.below("Pack"), (1, 1));
    }

    #[test]
    fn feat_the_scan_counts_in_the_background_and_a_new_open_drops_the_old_result() {
        let (d, _, m): (PB, Files, Mod) = fixture("scan");
        let s: Scan = Scan::default();
        let (tx, rx): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
        let g: PB = d.join("g");
        s.start(
            move || {
                rx.recv().unwrap();
                Ok(crate::files::tests::folder(&g))
            },
            vec![m.clone()],
        );
        assert!(matches!(s.state(0), State::Counting));
        tx.send(()).unwrap();
        assert!(settled(&s));
        assert!(matches!(s.state(0), State::Ready(c) if c.get("New/n.bin").is_some()));
        assert!(matches!(s.state(1), State::Failed(e) if e == "no loaded mod 1"));
        s.start(|| Err(ootrr_core::error::Error::Msg("gone".into())), vec![m.clone()]);
        assert!(settled(&s));
        assert!(matches!(s.state(0), State::Failed(e) if e == "gone"));
        s.start(|| unreachable!(), Vec::new());
        assert!(matches!(s.state(0), State::Failed(_)));
        let (tx, rx): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
        let (done, seen): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
        let g: PB = d.join("g");
        s.start(
            move || {
                rx.recv().unwrap();
                done.send(()).unwrap();
                Ok(crate::files::tests::folder(&g))
            },
            vec![m.clone()],
        );
        s.start(|| unreachable!(), Vec::new());
        tx.send(()).unwrap();
        seen.recv().unwrap();
        thread::sleep(std::time::Duration::from_millis(300));
        assert!(matches!(s.state(0), State::Failed(e) if e == "no loaded mod 0"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_identical_packs_have_no_changes() {
        let a: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("B/y.ainb", b"22")]);
        assert_eq!(members(&a, &a), Vec::new());
    }

    #[test]
    fn feat_member_with_other_bytes_is_changed() {
        let a: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("B/y.ainb", b"22")]);
        let b: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("B/y.ainb", b"23")]);
        assert_eq!(members(&a, &b), vec![("B/y.ainb".to_string(), Change::Changed)]);
    }

    #[test]
    fn feat_extra_member_is_added() {
        let a: Vec<Entry> = ents(&[("A/x.bgyml", b"1")]);
        let b: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("C/z.bgyml", b"3")]);
        assert_eq!(members(&a, &b), vec![("C/z.bgyml".to_string(), Change::Added)]);
    }

    #[test]
    fn feat_missing_member_is_removed() {
        let a: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("C/z.bgyml", b"3")]);
        let b: Vec<Entry> = ents(&[("A/x.bgyml", b"1")]);
        assert_eq!(members(&a, &b), vec![("C/z.bgyml".to_string(), Change::Removed)]);
    }

    #[test]
    fn feat_member_order_alone_is_no_change() {
        let a: Vec<Entry> = ents(&[("A/x.bgyml", b"1"), ("B/y.ainb", b"22"), ("C/z.bgyml", b"3")]);
        let b: Vec<Entry> = ents(&[("C/z.bgyml", b"3"), ("A/x.bgyml", b"1"), ("B/y.ainb", b"22")]);
        assert_eq!(members(&a, &b), Vec::new());
    }

    #[test]
    fn feat_changes_are_sorted_by_name() {
        let a: Vec<Entry> = ents(&[("B/y.ainb", b"22"), ("D/w.bgyml", b"4")]);
        let b: Vec<Entry> = ents(&[("C/z.bgyml", b"3"), ("B/y.ainb", b"2"), ("A/x.bgyml", b"1")]);
        let got: Vec<(String, Change)> = members(&a, &b);
        let want: Vec<(String, Change)> = vec![
            ("A/x.bgyml".to_string(), Change::Added),
            ("B/y.ainb".to_string(), Change::Changed),
            ("C/z.bgyml".to_string(), Change::Added),
            ("D/w.bgyml".to_string(), Change::Removed),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn feat_a_game_pack_against_itself_has_no_changes() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            println!("SKIPPED: OOTRR_ROMFS is not set");
            return;
        };
        let mut fs: Files = Files::folder(std::path::Path::new(&root)).unwrap();
        let raw: Vec<u8> = fs.read("Pack/Actor/Enemy_Tektite_Red.pack.zs").unwrap();
        let data: Vec<u8> = fs.unpack(&raw).unwrap();
        let es: Vec<Entry> = ootrr_core::sarc::parse(&data).unwrap();
        assert!(es.len() > 100);
        assert_eq!(members(&es, &es), Vec::new());
    }
}
