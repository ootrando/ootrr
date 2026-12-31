use std::collections::{HashMap as Map, HashSet};

use crate::byml::{Byml, Node as Nd};
use crate::custom_enemies::{anubis, flare_dancer, middle_boss_lizalfos};
use crate::difficulty::ambush::{self as am, vec3 as v3};
use crate::difficulty::extras::{fresh, gyaml as gy, pos, tally, EXT};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::placement::hash_of as hof;
use crate::rng::Rng;
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const BANC: &str = "Banc/";
pub const ANCHOR: &str = "DestinationAnchor";

pub struct Link {
    pub gyaml: &'static str,
    pub name: &'static str,
    pub to: usize,
}

pub struct Rig {
    pub kind: &'static str,
    pub salt: &'static str,
    pub actor: Option<&'static str>,
    pub anchors: &'static [(Option<&'static str>, [f32; 2])],
    pub links: &'static [Link],
}

const RIGS: [&Rig; 3] = [&anubis::RIG, &flare_dancer::RIG, &middle_boss_lizalfos::RIG];

fn name(n: &Nd) -> Option<&str> {
    n.get("Name").and_then(Nd::as_str)
}

fn held(links: &[Nd], names: &Map<u64, Option<String>>, r: &Rig, want: &Link) -> bool {
    links.iter().any(|l: &Nd| match l.get("Dst") {
        Some(Nd::U64(dst)) => name(l) == Some(want.name) && names.get(dst).is_some_and(|n: &Option<String>| n.as_deref() == r.anchors[want.to].0),
        _ => false,
    })
}

fn rig(rf: &mut Romfs, o: &mut Out, r: &Rig) -> Res<()> {
    let miss = |what: &str| E::Msg(format!("enemy anchors: {}: {} has no {what}", o.path, r.kind));
    let id: Option<u32> = dict_id(&o.z);
    let mut y: Byml = Byml::parse(&rf.zs.decompress(&o.z)?)?;
    let mut seen: Map<u64, u32> = Map::new();
    tally(&y.root, &mut seen);
    let mut rng: Rng = Rng::from_text(&format!("{}:{}", r.salt, o.path));
    let mut added: Vec<Nd> = Vec::new();
    let list: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(Nd::as_arr_mut).ok_or_else(|| miss("actor list"))?;
    let names: Map<u64, Option<String>> = list.iter().filter_map(|a: &Nd| Some((hof(a)?, name(a).map(str::to_string)))).collect();
    for a in list.iter_mut().filter(|a: &&mut Nd| gy(a) == r.kind) {
        let old: Vec<Nd> = a.get("Links").and_then(Nd::as_arr).unwrap_or_default().to_vec();
        let need: Vec<&Link> = r.links.iter().filter(|l: &&Link| !held(&old, &names, r, l)).collect();
        if need.is_empty() {
            continue;
        }
        let h: u64 = hof(a).ok_or_else(|| miss("Hash"))?;
        let at: [f32; 3] = pos(a).ok_or_else(|| miss("Translate"))?;
        let rot: [f32; 3] = v3(a, "Rotate").unwrap_or([0.0; 3]);
        if let (Some(n), None) = (r.actor, a.get("Name")) {
            a.set("Name", Nd::Str(n.to_string()));
        }
        let hs: Vec<u64> = r.anchors.iter().map(|_| fresh(&mut seen, &mut rng)).collect();
        let own = need.iter().map(|l: &&Link| {
            let mut n: Nd = Nd::Map(Vec::new());
            n.set("Dst", Nd::U64(hs[l.to]));
            n.set("Gyaml", Nd::Str(l.gyaml.to_string()));
            n.set("Name", Nd::Str(l.name.to_string()));
            n.set("Src", Nd::U64(h));
            n
        });
        a.set("Links", Nd::Arr(own.chain(old).collect()));
        for (_, ((n, [dx, dz]), ah)) in r.anchors.iter().zip(&hs).enumerate().filter(|(i, _)| need.iter().any(|l: &&Link| l.to == *i)) {
            let mut p: Nd = am::actor(ANCHOR, *ah, [at[0] + dx, at[1], at[2] + dz], rot);
            if let Some(t) = n {
                p.set("Name", Nd::Str(t.to_string()));
            }
            added.push(p);
        }
    }
    if added.is_empty() {
        return Ok(());
    }
    list.extend(added);
    let next: Vec<u8> = y.write()?;
    *o = Out { path: o.path.clone(), old: o.old, new: next.len(), z: zs::compress_raw(&next, id)? };
    Ok(())
}

pub fn attach<'a>(rf: &mut Romfs, kinds: impl Iterator<Item = &'a str>, outs: &mut [Out]) -> Res<()> {
    let kinds: HashSet<&str> = kinds.collect();
    for r in RIGS.into_iter().filter(|r: &&Rig| kinds.contains(r.kind)) {
        for o in outs.iter_mut().filter(|o: &&mut Out| o.path.starts_with(BANC) && o.path.ends_with(EXT)) {
            rig(rf, o, r)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::difficulty::gates;
    use crate::enemy_rando::plan::Pick;

    type Row = (Option<String>, Option<String>);

    fn rows(rf: &mut Romfs, z: &[u8], h: u64) -> Vec<Row> {
        let y: Byml = Byml::parse(&rf.zs.decompress(z).unwrap()).unwrap();
        let list: &[Nd] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let at = |h: u64| list.iter().find(|a: &&Nd| hof(a) == Some(h)).unwrap();
        let text = |n: &Nd| name(n).map(str::to_string);
        let links: &[Nd] = at(h).get("Links").and_then(Nd::as_arr).unwrap_or_default();
        links
            .iter()
            .map(|l: &Nd| match l.get("Dst") {
                Some(Nd::U64(dst)) => (text(l), text(at(*dst))),
                _ => panic!("a link with no target"),
            })
            .collect()
    }

    fn wanted() -> [(&'static str, Vec<Row>); 3] {
        let row = |l: &str, t: Option<&str>| -> Row { (Some(l.to_string()), t.map(str::to_string)) };
        [
            ("Enemy_C_MiddleBossLizalfos", vec![row("Scaffold", None); 5]),
            ("Enemy_C_Anubis", vec![row("Reference", Some("Center")), row("Reference", Some("WayPoint")), row("HomePos", Some("Center"))]),
            ("Enemy_C_FlareDancer", vec![row("Reference", Some("AvoidTargetAnchor")), row("Reference", Some("FirstJumpTargetPos"))]),
        ]
    }

    #[test]
    fn bug_an_enemy_swapped_onto_a_linked_spot_crashes_for_lack_of_its_anchors() {
        let Some(root) = std::env::var("OOTRR_ROMFS").ok().map(PB::from).filter(|p: &PB| p.is_dir()) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let (map, spot): (&str, u64) = ("ForestTemple", 0x936f_27de_31ac_9eb6);
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let path: String = format!("{BANC}{map}/{map}_Static{EXT}");
        let raw: Vec<u8> = rf.read(&path).unwrap();
        let old: Vec<Row> = rows(&mut rf, &raw, spot);
        assert!(!old.is_empty(), "the spot has no links in the game, so it proves nothing");
        let mut bad: Vec<String> = Vec::new();
        for (kind, mine) in wanted() {
            let pick: Pick = Pick { id: format!("{spot:016x}"), map: map.to_string(), hash: spot, from: "Enemy_Bubble_Blue".to_string(), to: kind.to_string() };
            let mut outs: Vec<Out> = crate::enemy_rando::write::write(&mut rf, &|_: &str| None, &[pick]).unwrap().outs;
            let z: Vec<u8> = outs.iter().find(|o: &&Out| o.path == path).unwrap().z.clone();
            let got: Vec<Row> = rows(&mut rf, &z, spot);
            let all: Vec<Row> = mine.into_iter().chain(old.iter().cloned()).collect();
            if got != all {
                bad.push(format!("{kind}: {got:?}, not {all:?}"));
            }
            attach(&mut rf, [kind].into_iter(), &mut outs).unwrap();
            assert!(outs.iter().any(|o: &Out| o.z == z), "{kind}: a second pass adds anchors again");
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn a_spot_that_holds_one_of_the_anchors_gets_only_the_other() {
        let Some(root) = std::env::var("OOTRR_ROMFS").ok().map(PB::from).filter(|p: &PB| p.is_dir()) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let spot: u64 = 0xebc4_852c_bd57_4191;
        let pick: Pick = Pick { id: format!("{spot:016x}"), map: "FireTemple".to_string(), hash: spot, from: flare_dancer::BASE.to_string(), to: flare_dancer::CLASS.to_string() };
        let outs: Vec<Out> = crate::enemy_rando::write::write(&mut rf, &|_: &str| None, &[pick]).unwrap().outs;
        let z: Vec<u8> = outs.iter().find(|o: &&Out| o.path.starts_with(BANC)).unwrap().z.clone();
        assert_eq!(rows(&mut rf, &z, spot), wanted()[2].1);
    }

    #[test]
    fn bug_a_gate_guard_drawn_as_a_kind_with_anchors_gets_none() {
        let Some(root) = std::env::var("OOTRR_ROMFS").ok().map(PB::from).filter(|p: &PB| p.is_dir()) else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut bad: Vec<String> = Vec::new();
        for (kind, mine) in wanted() {
            let g: gates::Gate = gates::all().iter().find(|g: &&gates::Gate| !g.held && gates::makes(g)).unwrap().clone();
            let id: String = format!("extra/gate/{:02}/0", g.id);
            let over: Map<String, String> = Map::from([(id.clone(), kind.to_string())]);
            let (outs, puts): (Vec<Out>, Vec<crate::enemy_rando::write::Put>) = gates::stage_with_puts(&mut rf, &|_: &str| None, std::slice::from_ref(&g), &over).unwrap();
            let p: &crate::enemy_rando::write::Put = puts.iter().find(|p| p.id == id).unwrap();
            let z: &[u8] = &outs.iter().find(|o: &&Out| o.path == p.file).unwrap().z;
            let got: Vec<Row> = rows(&mut rf, z, p.hashes[0]);
            if got != mine {
                bad.push(format!("{kind} at gate {}: {got:?}, not {mine:?}", g.id));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn only_the_placement_files_under_banc_are_patched_and_only_for_a_kind_that_is_placed() {
        let mut rf: Romfs = Romfs::bare(&std::env::temp_dir());
        let mut a: Nd = am::actor("Enemy_C_FlareDancer", 7, [0.0; 3], [0.0; 3]);
        a.set("Links", Nd::Arr(Vec::new()));
        let y: Byml = Byml { root: Nd::Map(vec![("Actors".to_string(), Nd::Arr(vec![a]))]), version: 7, big: false };
        let z: Vec<u8> = zs::compress_raw(&y.write().unwrap(), None).unwrap();
        let mut run = |kinds: &[&str]| -> Vec<bool> {
            let mut v: Vec<Out> = ["Banc/A/A_Static.bcett.byml.zs", "Banc/A/A.other.zs", "Pack/Actor/X.pack.zs", "Event/Banc/B.bcett.byml.zs", "Banc/B/B_Dynamic.bcett.byml.zs"].iter().map(|p| Out { path: p.to_string(), z: z.clone(), old: 0, new: 0 }).collect();
            attach(&mut rf, kinds.iter().copied(), &mut v).unwrap();
            v.iter().map(|o: &Out| o.z != z).collect()
        };
        assert_eq!(run(&[]), vec![false; 5]);
        assert_eq!(run(&["Enemy_C_Anubis"]), vec![false; 5]);
        assert_eq!(run(&["Enemy_Keese", "Enemy_C_FlareDancer"]), vec![true, false, false, false, true]);
    }
}
