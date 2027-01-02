use crate::custom_enemies::anchors::{Link, Rig};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Anubis";
pub const CLASS: &str = "Enemy_C_Anubis";
pub const KIND: &str = CLASS;
pub const CENTER: &str = "Center";
pub const WAYPOINT: &str = "WayPoint";
pub const HOME_LINK: &str = "HomePos";

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Anubis.json");

pub const RIG: Rig = Rig {
    kind: KIND,
    salt: "anubis-anchors",
    actor: Some(WAYPOINT),
    anchors: &[(Some(CENTER), [0.0, 0.0]), (Some(WAYPOINT), [0.0, 0.0])],
    links: &[Link { gyaml: "Reference", name: "Reference", to: 0 }, Link { gyaml: "Reference", name: "Reference", to: 1 }, Link { gyaml: HOME_LINK, name: HOME_LINK, to: 0 }],
};

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("anubis recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "enemy fix anubis: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node as Nd};
    use crate::custom_enemies::anchors::ANCHOR;
    use crate::difficulty::extras::{gyaml as gy, EXT};
    use crate::enemy_rando::data::{self as ed, Age, Placement, Scope, Source as Src};
    use crate::enemy_rando::plan::{Add, Pick};
    use crate::enemy_rando::swap_plando::{parse as pe, Entry as En};
    use crate::enemy_rando::write as ew;
    use crate::placement::hash_of as hof;
    use crate::sarc::Entry;

    const BRAIN_NEW: &str = "AI/Enemy_C_Anubis.root.ainb";
    const AI_INFO_NEW: &str = "AI/AIInfo/Enemy_C_Anubis.engine__actor__AIInfo.bgyml";
    const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";

    fn find_ref_by_links(a: &Ainb, link_name: &str, dst: &str) -> Vec<usize> {
        a.find_els(REF_QUERY)
            .into_iter()
            .filter(|i: &usize| a.in_str(*i, "LinkName") == Some(link_name) && a.in_str(*i, "LinkDstInstanceName") == Some(dst))
            .collect()
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    #[test]
    fn anubis_pack_patches_audits_stages_idempotently_and_synthesizes_anchors() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let mut rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        assert!(m.grown.is_empty(), "unexpected grown vanilla files: {:?}", m.grown);
        let po: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let es: Vec<Entry> = crate::sarc::parse(&rf.zs.decompress(&po.z).unwrap()).unwrap();
        let orig: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap();
        for b in &orig {
            let got: &Entry = es.iter().find(|e| e.name == b.name).unwrap();
            assert_eq!(got.data, b.data, "{CLASS} mutated vanilla path {}", b.name);
        }
        let mut ainbs: usize = 0;
        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            ainbs += 1;
        }
        assert!(ainbs >= 2);
        let brain: Ainb = Ainb::parse(&crate::sarc::get(&es, BRAIN_NEW).unwrap().data).unwrap();
        assert_eq!(find_ref_by_links(&brain, HOME_LINK, CENTER).len(), 1);
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        for p in [BRAIN_NEW, AI_INFO_NEW] {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "missing size for {p}");
        }
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        for (p, sz) in &m.sizes {
            assert_eq!(rst.get(p), Some(*sz), "missing rsize for {p}");
        }

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        let banc: &Out = w.outs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let by: Byml = Byml::parse(&rf.zs.decompress(&banc.z).unwrap()).unwrap();
        let actors: &[Nd] = by.root.get("Actors").unwrap().as_arr().unwrap();
        let placed_actor: &Nd = actors.iter().find(|a: &&Nd| hof(a) == from.hash && gy(a) == KIND).unwrap();
        assert_eq!(placed_actor.get("Name").and_then(|v: &Nd| v.as_str()), Some(WAYPOINT));
        let links: &[Nd] = placed_actor.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 3);
        let dsts: Vec<u64> = links.iter().map(|l: &Nd| l.get("Dst").and_then(|v: &Nd| match v { Nd::U64(x) => Some(*x), _ => None }).unwrap()).collect();
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[0]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(CENTER)));
        assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dsts[1]) && gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(WAYPOINT)));
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![CLASS]);

        let fe: En = pe(&format!("{}:{:016x}={KIND}", from.map, from.hash.unwrap())).unwrap();
        let fpk: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let fw: ew::Written = ew::write_forced(&mut rf, &none, &[fpk], &[fe]).unwrap();
        assert_eq!(placed(&mut rf, &fw.outs).unwrap(), vec![CLASS]);

        let add: Add = Add { id: "extra-anubis".to_string(), map: from.map.clone(), age: Age::Both, room: from.room, kind: KIND.to_string(), pos: [from.pos[0], from.pos[1], from.pos[2]], rot_y: 0.0, scale: None, behavior: None };
        let xs: Vec<Out> = ew::write_extras(&mut rf, &none, &[add]).unwrap();
        assert_eq!(placed(&mut rf, &xs).unwrap(), vec![CLASS]);
        let xbanc: &Out = xs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let xby: Byml = Byml::parse(&rf.zs.decompress(&xbanc.z).unwrap()).unwrap();
        let xactors: &[Nd] = xby.root.get("Actors").unwrap().as_arr().unwrap();
        assert!(xactors.iter().any(|a: &Nd| gy(a) == ANCHOR && a.get("Name").and_then(|v: &Nd| v.as_str()) == Some(CENTER)));
    }
}
