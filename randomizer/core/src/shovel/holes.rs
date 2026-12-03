use std::collections::HashSet as HS;
use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::shovel::FLAG;
use crate::staging::Out;

pub const LOOK_AT: &str = "LookAttentionActor_HidingHoleEntrance";
pub const AIR_WALL: &str = "FldObj_AirWall_HidingHoleCover";
pub const ENTRY: &str = "HidingHole_Entry_01";
pub const SKIP_MAPS: [&str; 2] = ["Graveyard", "DreamWorld"];
pub const JOINT: &str = "HidingHoleJoint";
pub const FIELD: &str = "HrlField";
pub const FIELD_COVER: &str = "Land_HrlField_HidingHoleCover_A_01";
pub const PLAIN_COVER: &str = "Land_Kokiri_HidingHoleCover_A_01";
pub const WALL_DROP: f32 = 0.1;

const MARK: &[u8] = b"HidingHole";
const MAPS: &str = "Banc";
const EXT: &str = ".bcett.byml.zs";
const MIX: u64 = 0x9E37_79B9_7F4A_7C15;
const TWIST: u64 = 0xD6E8_FEB8_6659_FD93;

fn presence(negated: bool) -> Node {
    Node::Map(vec![
        ("FlagName".to_string(), Node::Str(FLAG.to_string())),
        ("IsCheckLazy".to_string(), Node::Bool(false)),
        ("IsNegation".to_string(), Node::Bool(negated)),
    ])
}

fn gyaml(a: &Node) -> &str {
    a.get("Gyaml").and_then(|g| g.as_str()).unwrap_or("")
}

fn hash(a: &Node) -> Option<u64> {
    match a.get("Hash") {
        Some(Node::U64(h)) => Some(*h),
        _ => None,
    }
}

pub fn wanted(a: &Node) -> bool {
    gyaml(a) == LOOK_AT || a.get("Dynamic").and_then(|d| d.get("RequestEventName")).and_then(|e| e.as_str()) == Some(ENTRY)
}

pub fn cover_for(joint: &str) -> &'static str {
    if joint.contains(FIELD) { FIELD_COVER } else { PLAIN_COVER }
}

fn fresh(seen: &mut HS<u64>, base: u64, salt: u64) -> u64 {
    let mut h: u64 = base ^ salt;
    loop {
        h = h.wrapping_mul(MIX).rotate_left(29) ^ TWIST;
        if h > u32::MAX as u64 && seen.insert(h) {
            return h;
        }
    }
}

fn lid(g: &str, h: u64, rot: Option<&Node>, at: &[Node], drop: f32) -> Res<Node> {
    let mut t: Vec<Node> = at.to_vec();
    match t.get_mut(1) {
        Some(Node::F32(y)) => *y -= drop,
        _ => return Err(Error::Format("shovel holes: a grotto joint has no height")),
    }
    let mut m: Vec<(String, Node)> = vec![
        ("Gyaml".to_string(), Node::Str(g.to_string())),
        ("Hash".to_string(), Node::U64(h)),
        ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))])),
        ("Presence".to_string(), presence(true)),
    ];
    if let Some(r) = rot {
        m.push(("Rotate".to_string(), r.clone()));
    }
    m.push(("SRTHash".to_string(), Node::U32(murmur3_32(&h.to_le_bytes(), 0))));
    m.push(("Translate".to_string(), Node::Arr(t)));
    Ok(Node::Map(m))
}

fn lids(actors: &[Node]) -> Res<Vec<Node>> {
    let mut seen: HS<u64> = actors.iter().filter_map(hash).collect();
    let mut out: Vec<Node> = Vec::new();
    for a in actors.iter().filter(|a| gyaml(a).contains(JOINT)) {
        let (Some(h), Some(at)) = (hash(a), a.get("Translate").and_then(|t| t.as_arr())) else {
            return Err(Error::Msg(format!("shovel holes: {} has no hash or position", gyaml(a))));
        };
        let rot: Option<&Node> = a.get("Rotate");
        let c: u64 = fresh(&mut seen, h, 1);
        let w: u64 = fresh(&mut seen, h, 2);
        out.push(lid(cover_for(gyaml(a)), c, rot, at, 0.0)?);
        out.push(lid(AIR_WALL, w, rot, at, WALL_DROP)?);
    }
    Ok(out)
}

pub fn patch(y: &mut Byml) -> Res<usize> {
    let Some(actors) = y.root.get_mut("Actors").and_then(|n| n.as_arr_mut()) else {
        return Ok(0);
    };
    let more: Vec<Node> = lids(actors)?;
    let mut n: usize = more.len();
    for a in actors.iter_mut().filter(|a| wanted(a)) {
        if a.get("Presence").is_some() {
            return Err(Error::Msg(format!("shovel holes: {} already has a presence", gyaml(a))));
        }
        a.set("Presence", presence(false));
        n += 1;
    }
    actors.extend(more);
    Ok(n)
}

fn bytes(raw: &[u8], n: &mut usize) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    *n = patch(&mut y)?;
    let out: Vec<u8> = y.write()?;
    if Byml::parse(&out)?.root != y.root {
        return Err(Error::Format("shovel holes: a patched map does not read back"));
    }
    Ok(out)
}

fn skipped(f: &str) -> bool {
    f.split('/').nth(1).is_some_and(|m| SKIP_MAPS.contains(&m))
}

pub fn files(rf: &Romfs) -> Res<Vec<String>> {
    let mut out: Vec<String> = rf.list(MAPS)?.into_iter().filter(|f| f.ends_with(EXT) && !skipped(f)).collect();
    out.sort();
    Ok(out)
}

fn has_mark(raw: &[u8]) -> bool {
    raw.windows(MARK.len()).any(|w| w == MARK)
}

pub fn stage(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<usize> {
    let mut total: usize = 0;
    for f in files(rf)? {
        let raw: Vec<u8> = rf.read_zs(&f)?;
        if !has_mark(&raw) {
            continue;
        }
        let mut y: Byml = Byml::parse(&raw)?;
        if patch(&mut y)? == 0 {
            continue;
        }
        let mut n: usize = 0;
        crate::staging::edit_staged(rf, more, work, &f, true, |r| bytes(r, &mut n))?;
        total += n;
    }
    Ok(total)
}

pub fn stage_flag(rf: &mut Romfs, more: &mut Vec<Out>, work: &P) -> Res<()> {
    crate::staging::edit_staged(rf, more, work, crate::chest_slot::LIST, true, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        crate::ap::saved::add_bools(&mut y, &[FLAG.to_string()])?;
        y.write()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ap::saved::{add_bools, hash, row};
    use crate::chest_slot::LIST;
    use crate::murmur::murmur3_32;
    use crate::shovel::FLAG;
    use crate::staging::edit_staged;
    use std::collections::HashSet;
    use std::path::PathBuf as PB;

    const FIELD_JOINT: &str = "Land_HrlField_HidingHoleJoint_A_01";
    const PLAIN_JOINT: &str = "Land_Kokiri_HidingHoleJoint_A_01";

    fn rom() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn work(name: &str) -> PB {
        let w: PB = std::env::temp_dir().join(format!("ootrr-shovel-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&w);
        std::fs::create_dir_all(&w).unwrap();
        w
    }

    fn s(x: &str) -> Node {
        Node::Str(x.to_string())
    }

    fn v3(x: f32, y: f32, z: f32) -> Node {
        Node::Arr(vec![Node::F32(x), Node::F32(y), Node::F32(z)])
    }

    fn actor(gyaml: &str, h: u64) -> Node {
        Node::Map(vec![("Gyaml".to_string(), s(gyaml)), ("Hash".to_string(), Node::U64(h))])
    }

    fn placed(gyaml: &str, h: u64, at: (f32, f32, f32), rot: (f32, f32, f32)) -> Node {
        Node::Map(vec![
            ("Bakeable".to_string(), Node::Bool(true)),
            ("Gyaml".to_string(), s(gyaml)),
            ("Hash".to_string(), Node::U64(h)),
            ("Phive".to_string(), Node::Map(vec![("Placement".to_string(), Node::Map(vec![("ID".to_string(), Node::U64(h))]))])),
            ("Rotate".to_string(), v3(rot.0, rot.1, rot.2)),
            ("SRTHash".to_string(), Node::U32(murmur3_32(&h.to_le_bytes(), 0))),
            ("Translate".to_string(), v3(at.0, at.1, at.2)),
        ])
    }

    fn event(name: &str, h: u64) -> Node {
        Node::Map(vec![
            ("Dynamic".to_string(), Node::Map(vec![("RequestEventName".to_string(), s(name))])),
            ("Gyaml".to_string(), s("EventRequestActor")),
            ("Hash".to_string(), Node::U64(h)),
        ])
    }

    fn map(acts: Vec<Node>) -> Byml {
        Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(acts)), ("FilePath".to_string(), s("Work/Banc/Test.bcett.json"))]), version: 7, big: false }
    }

    fn actors(y: &Byml) -> Vec<Node> {
        y.root.get("Actors").and_then(|n| n.as_arr()).unwrap_or(&[]).to_vec()
    }

    fn bools(y: &Byml) -> Vec<Node> {
        y.root.get("Data").unwrap().get("Bool").unwrap().as_arr().unwrap().to_vec()
    }

    fn hidden(a: &Node) -> bool {
        a.get("Presence").and_then(|p| p.get("FlagName")).and_then(|n| n.as_str()) == Some(FLAG) && a.get("Presence").and_then(|p| p.get("IsNegation")) == Some(&Node::Bool(false))
    }

    fn shown(a: &Node) -> bool {
        let Some(p) = a.get("Presence") else { return false };
        p.get("FlagName") == Some(&s(FLAG)) && p.get("IsCheckLazy") == Some(&Node::Bool(false)) && p.get("IsNegation") == Some(&Node::Bool(true))
    }

    fn entry(a: &Node) -> bool {
        a.get("Dynamic").and_then(|d| d.get("RequestEventName")).and_then(|n| n.as_str()) == Some(ENTRY)
    }

    fn gyaml(a: &Node) -> &str {
        a.get("Gyaml").and_then(|g| g.as_str()).unwrap_or("")
    }

    fn hash_of(a: &Node) -> u64 {
        match a.get("Hash") {
            Some(Node::U64(h)) => *h,
            Some(Node::U32(h)) => *h as u64,
            _ => panic!("an actor without a hash"),
        }
    }

    fn vec3(a: &Node, k: &str) -> [f32; 3] {
        let v: &[Node] = a.get(k).and_then(|n| n.as_arr()).unwrap_or_else(|| panic!("no {k}"));
        let f = |n: &Node| -> f32 {
            match n {
                Node::F32(x) => *x,
                _ => panic!("{k} is not f32"),
            }
        };
        [f(&v[0]), f(&v[1]), f(&v[2])]
    }

    fn lid_at(j: &Node, w: &Node) -> bool {
        let a: [f32; 3] = vec3(j, "Translate");
        let b: [f32; 3] = vec3(w, "Translate");
        a[0] == b[0] && a[2] == b[2] && (b[1] - (a[1] - WALL_DROP)).abs() < 1e-4
    }

    fn joint(a: &Node) -> bool {
        gyaml(a).contains(JOINT)
    }

    fn vanilla_part(a: &Node) -> bool {
        joint(a) || gyaml(a).contains("HidingHoleCover") || gyaml(a) == AIR_WALL
    }

    fn maps(rf: &mut Romfs, more: &[Out]) -> Vec<(String, Byml, Byml)> {
        let mut out: Vec<(String, Byml, Byml)> = Vec::new();
        for o in more.iter().filter(|o| o.path != LIST) {
            let old: Byml = Byml::parse(&rf.read_zs(&o.path).unwrap()).unwrap();
            let new: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            out.push((o.path.clone(), old, new));
        }
        out
    }

    fn list_rows(rf: &mut Romfs, more: &[Out]) -> Vec<Node> {
        let o: &Out = more.iter().find(|o| o.path == LIST).expect("the flag list is staged");
        bools(&Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap())
    }

    fn has_row(rows: &[Node], name: &str) -> bool {
        rows.iter().any(|r| r.get("Hash") == Some(&Node::U32(hash(name))))
    }

    fn sample() -> Vec<Node> {
        vec![
            actor("Obj_Pot_A_01", 1),
            actor(LOOK_AT, 2),
            placed(FIELD_JOINT, 3, (10.0, 2.5, -4.0), (0.0, 1.5, 0.0)),
            event(ENTRY, 4),
            event("HidingHole_Exit_01", 5),
            placed(FIELD_COVER, 6, (10.0, 2.5, -4.0), (0.0, 1.5, 0.0)),
            placed(AIR_WALL, 7, (10.0, 2.4, -4.0), (0.0, 1.5, 0.0)),
            placed(PLAIN_JOINT, u32::MAX as u64 + 1, (-3.0, 7.25, 8.0), (0.0, -0.5, 0.0)),
            actor("SoundLocator_HidingHoleCow", u32::MAX as u64 + 2),
            actor("Land_LonLon_HidingHoleMoundCover_A_01", 9),
        ]
    }

    #[test]
    fn only_look_at_actors_and_entry_triggers_are_wanted() {
        assert!(wanted(&actor(LOOK_AT, 1)));
        assert!(wanted(&event(ENTRY, 2)));
    }

    #[test]
    fn joints_covers_mounds_air_walls_and_grotto_insides_are_not_wanted() {
        for g in [
            FIELD_JOINT,
            PLAIN_JOINT,
            "Obj_HidingHoleJoint_A_01",
            FIELD_COVER,
            PLAIN_COVER,
            "Land_Foo_HidingHoleCover_B_02",
            "Land_LonLon_HidingHoleMoundCover_A_01",
            AIR_WALL,
            "Land_HidingHole_Base_A_01",
            "Land_HidingHole_KokiriFieldProp_A_01",
            "Land_HidingHole_WhiteFade_A_01",
            "Obj_Fairy_HidingHole_FairyFountain",
            "SoundLocator_HidingHoleCow",
        ] {
            assert!(!wanted(&actor(g, 1)), "{g}");
        }
        for e in ["HidingHole_Exit_01", "HidingHole_Exit_02"] {
            assert!(!wanted(&event(e, 2)), "{e}");
        }
    }

    #[test]
    fn a_field_joint_gets_the_field_cover_and_any_other_joint_the_plain_cover() {
        assert_eq!(cover_for(FIELD_JOINT), FIELD_COVER);
        assert_eq!(cover_for(&format!("Obj_{FIELD}_{JOINT}")), FIELD_COVER);
        assert_eq!(cover_for(PLAIN_JOINT), PLAIN_COVER);
        assert_eq!(cover_for("Land_LonLon_HidingHoleJoint_A_01"), PLAIN_COVER);
    }

    #[test]
    fn patch_hides_wanted_actors_and_adds_a_cover_and_a_lid_over_each_joint() {
        let before: Vec<Node> = sample();
        let mut y: Byml = map(before.clone());
        let top: Node = y.root.get("FilePath").unwrap().clone();
        assert_eq!(patch(&mut y).unwrap(), 2 + 4);
        assert_eq!(y.root.get("FilePath"), Some(&top));
        let after: Vec<Node> = actors(&y);
        assert_eq!(after.len(), before.len() + 4);
        for (x, a) in before.iter().zip(after.iter()) {
            let h: u64 = hash_of(x);
            assert_eq!(hash_of(a), h, "order is kept");
            if !wanted(x) {
                assert_eq!(a, x, "actor {h} is unchanged");
                continue;
            }
            let p: &Node = a.get("Presence").unwrap_or_else(|| panic!("actor {h} has no presence"));
            assert_eq!(p.get("FlagName"), Some(&s(FLAG)));
            assert_eq!(p.get("IsCheckLazy"), Some(&Node::Bool(false)));
            assert_eq!(p.get("IsNegation"), Some(&Node::Bool(false)));
            let Node::Map(pm) = p else { panic!() };
            assert_eq!(pm.len(), 3);
            let mut plain: Node = a.clone();
            assert!(plain.remove("Presence"));
            assert_eq!(&plain, x, "actor {h}: only the presence is added");
        }
        let new: &[Node] = &after[before.len()..];
        let mut seen: HashSet<u64> = before.iter().map(hash_of).collect();
        for a in new {
            let Some(Node::U64(h)) = a.get("Hash") else { panic!("a new actor's hash is a U64") };
            assert!(*h > u32::MAX as u64, "{h}");
            assert!(seen.insert(*h), "{h} is unique");
            assert_eq!(a.get("Phive").and_then(|p| p.get("Placement")).and_then(|p| p.get("ID")), Some(&Node::U64(*h)));
            assert_eq!(a.get("SRTHash"), Some(&Node::U32(murmur3_32(&h.to_le_bytes(), 0))));
            assert!(a.get("Bakeable").is_none());
            let Node::Map(m) = a else { panic!() };
            let mut keys: Vec<&str> = m.iter().map(|(k, _)| k.as_str()).collect();
            keys.sort();
            assert_eq!(keys, ["Gyaml", "Hash", "Phive", "Presence", "Rotate", "SRTHash", "Translate"]);
            assert!(shown(a), "{a:?}");
            let Node::Map(pm) = a.get("Presence").unwrap() else { panic!() };
            assert_eq!(pm.len(), 3);
        }
        for j in before.iter().filter(|a| joint(a)) {
            let want: &str = cover_for(gyaml(j));
            let covers: Vec<&Node> = new.iter().filter(|a| gyaml(a) == want && a.get("Translate") == j.get("Translate") && a.get("Rotate") == j.get("Rotate")).collect();
            assert_eq!(covers.len(), 1, "{}", gyaml(j));
            let lids: Vec<&Node> = new.iter().filter(|a| gyaml(a) == AIR_WALL && a.get("Rotate") == j.get("Rotate") && lid_at(j, a)).collect();
            assert_eq!(lids.len(), 1, "{}", gyaml(j));
        }
        assert_eq!(new.iter().filter(|a| gyaml(a) == FIELD_COVER).count(), 1);
        assert_eq!(new.iter().filter(|a| gyaml(a) == PLAIN_COVER).count(), 1);
        assert_eq!(new.iter().filter(|a| gyaml(a) == AIR_WALL).count(), 2);
    }

    #[test]
    fn patching_the_same_map_twice_gives_the_same_result() {
        let mut a: Byml = map(sample());
        let mut b: Byml = map(sample());
        assert_eq!(patch(&mut a).unwrap(), patch(&mut b).unwrap());
        assert_eq!(a.root, b.root);
    }

    #[test]
    fn a_wanted_actor_with_a_presence_is_an_error_naming_its_gyaml() {
        let old: Node = Node::Map(vec![
            ("FlagName".to_string(), s("Some.Other.Flag")),
            ("IsCheckLazy".to_string(), Node::Bool(true)),
            ("IsNegation".to_string(), Node::Bool(true)),
        ]);
        let mut a: Node = actor(LOOK_AT, 9);
        a.set("Presence", old.clone());
        let mut y: Byml = map(vec![actor("Obj_Pot_A_01", 1), a]);
        let e: String = patch(&mut y).unwrap_err().to_string();
        assert!(e.contains(LOOK_AT), "{e}");
        let after: Vec<Node> = actors(&y);
        assert_eq!(after[1].get("Presence"), Some(&old));
    }

    #[test]
    fn a_map_without_wanted_actors_or_joints_patches_nothing() {
        let before: Vec<Node> = vec![
            actor("Obj_Pot_A_01", 1),
            actor("Land_HidingHole_Base_A_01", 2),
            event("HidingHole_Exit_02", 3),
            placed(FIELD_COVER, 4, (1.0, 2.0, 3.0), (0.0, 0.0, 0.0)),
            placed(AIR_WALL, 5, (1.0, 1.9, 3.0), (0.0, 0.0, 0.0)),
            actor("Land_LonLon_HidingHoleMoundCover_A_01", 6),
        ];
        let mut y: Byml = map(before);
        let was: Byml = y.clone();
        assert_eq!(patch(&mut y).unwrap(), 0);
        assert_eq!(y.root, was.root);
    }

    #[test]
    fn stage_hides_every_overworld_grotto_and_lids_every_joint() {
        let Some(mut rf) = rom() else { return };
        let fl: Vec<String> = files(&rf).unwrap();
        assert!(!fl.is_empty());
        for f in &fl {
            assert!(!f.starts_with("Banc/Graveyard/") && !f.starts_with("Banc/DreamWorld/"), "{f}");
        }
        let w: PB = work("stage");
        let mut more: Vec<Out> = Vec::new();
        stage(&mut rf, &mut more, &w).unwrap();
        assert!(!more.is_empty());
        let ms: Vec<(String, Byml, Byml)> = maps(&mut rf, &more);
        let mut entries: usize = 0;
        let mut looks: usize = 0;
        let mut joints: usize = 0;
        for (p, old, new) in &ms {
            assert!(!p.starts_with("Banc/Graveyard/") && !p.starts_with("Banc/DreamWorld/"), "{p}");
            let was: Vec<Node> = actors(old);
            let acts: Vec<Node> = actors(new);
            assert!(was.iter().any(|a| wanted(a) || joint(a)), "{p}: a staged map has a wanted actor or a joint");
            assert_ne!(old.root, new.root, "{p}");
            entries += acts.iter().filter(|a| entry(a) && hidden(a)).count();
            looks += acts.iter().filter(|a| gyaml(a) == LOOK_AT && hidden(a)).count();
            let n: usize = was.len();
            assert!(acts.len() >= n, "{p}");
            for (x, a) in was.iter().zip(acts.iter()) {
                if vanilla_part(x) {
                    assert!(a.get("Presence").is_none(), "{p}: vanilla {} has a presence", gyaml(x));
                    assert_eq!(a, x, "{p}: vanilla {} is unchanged", gyaml(x));
                }
            }
            let added: &[Node] = &acts[n..];
            for j in was.iter().filter(|a| joint(a)) {
                joints += 1;
                let want: &str = cover_for(gyaml(j));
                let covers: usize = added.iter().filter(|a| gyaml(a) == want && shown(a) && a.get("Translate") == j.get("Translate") && a.get("Rotate") == j.get("Rotate")).count();
                assert_eq!(covers, 1, "{p}: {} cover", gyaml(j));
                let lids: usize = added.iter().filter(|a| gyaml(a) == AIR_WALL && shown(a) && a.get("Rotate") == j.get("Rotate") && lid_at(j, a)).count();
                assert_eq!(lids, 1, "{p}: {} lid", gyaml(j));
            }
        }
        assert_eq!(entries, 66);
        assert_eq!(looks, 66);
        assert_eq!(joints, 66);
        for f in &fl {
            let acts: Vec<Node> = actors(&Byml::parse(&rf.read_zs(f).unwrap()).unwrap());
            let staged: bool = more.iter().any(|o| &o.path == f);
            assert_eq!(staged, acts.iter().any(|a| wanted(a) || joint(a)), "{f}");
        }
        let _ = std::fs::remove_dir_all(&w);
    }

    #[test]
    fn a_staged_map_rewrites_byte_for_byte_and_grows() {
        let Some(mut rf) = rom() else { return };
        let w: PB = work("bytes");
        let mut more: Vec<Out> = Vec::new();
        stage(&mut rf, &mut more, &w).unwrap();
        let ms: Vec<&Out> = more.iter().filter(|o| o.path != LIST).collect();
        assert!(!ms.is_empty());
        for o in ms {
            let raw: Vec<u8> = rf.zs.decompress(&o.z).unwrap();
            assert_eq!(Byml::parse(&raw).unwrap().write().unwrap(), raw, "{}", o.path);
            assert_eq!(raw.len(), o.new, "{}", o.path);
            assert!(o.new > o.old, "{}: {} -> {}", o.path, o.old, o.new);
        }
        let _ = std::fs::remove_dir_all(&w);
    }

    #[test]
    fn the_flag_list_gets_one_saved_new_game_row_for_the_shovel_flag_and_only_once() {
        let Some(mut rf) = rom() else { return };
        let base: Vec<Node> = bools(&rf.read_byml(LIST).unwrap());
        let w: PB = work("flag");
        let mut more: Vec<Out> = Vec::new();
        stage_flag(&mut rf, &mut more, &w).unwrap();
        assert_eq!(more.len(), 1);
        let rows: Vec<Node> = list_rows(&mut rf, &more);
        assert_eq!(rows.len(), base.len() + 1);
        let fresh: Vec<&Node> = rows.iter().filter(|r| !base.contains(r)).collect();
        assert_eq!(fresh.len(), 1);
        let r: &Node = fresh[0];
        assert_eq!(r.get("Hash"), Some(&Node::U32(hash(FLAG))));
        assert_eq!(r.get("SaveFileIndex"), Some(&Node::I32(0)));
        assert_eq!(r.get("ResetTypeValue"), Some(&Node::I32(8)));
        assert_eq!(r.get("DefaultValue"), Some(&Node::Bool(false)));
        assert_eq!(r, &row(FLAG));
        assert!(stage_flag(&mut rf, &mut more, &w).is_err());
        assert_eq!(more.len(), 1);
        assert_eq!(list_rows(&mut rf, &more).len(), base.len() + 1);
        let _ = std::fs::remove_dir_all(&w);
    }

    #[test]
    fn the_shovel_row_and_archipelago_and_ice_trap_rows_live_together_in_either_order() {
        let Some(mut rf) = rom() else { return };
        let base: usize = bools(&rf.read_byml(LIST).unwrap()).len();
        let others: Vec<String> = vec!["RandoAP.Recv.1".to_string(), "RandoAP.Got.1".to_string(), "RandoSeed.x".to_string(), crate::frost::trigger::FLAG.to_string()];
        let add = |raw: &[u8]| -> Res<Vec<u8>> {
            let mut y: Byml = Byml::parse(raw)?;
            add_bools(&mut y, &others)?;
            y.write()
        };
        let w: PB = work("mix");
        let mut a: Vec<Out> = Vec::new();
        stage_flag(&mut rf, &mut a, &w).unwrap();
        edit_staged(&mut rf, &mut a, &w, LIST, true, add).unwrap();
        let mut b: Vec<Out> = Vec::new();
        edit_staged(&mut rf, &mut b, &w, LIST, true, add).unwrap();
        stage_flag(&mut rf, &mut b, &w).unwrap();
        for more in [a, b] {
            assert_eq!(more.len(), 1);
            let rows: Vec<Node> = list_rows(&mut rf, &more);
            assert_eq!(rows.len(), base + 1 + others.len());
            assert!(has_row(&rows, FLAG));
            for n in &others {
                assert!(has_row(&rows, n), "{n}");
            }
        }
        let _ = std::fs::remove_dir_all(&w);
    }
}
