use crate::custom_enemies::anchors::{Link, Rig};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_Lizalfos";
pub const CLASS: &str = "Enemy_C_MiddleBossLizalfos";
pub const KIND: &str = CLASS;
pub const SCAFFOLD: &str = "Scaffold";
pub const RING_RADIUS: f32 = 2.0;

const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_MiddleBossLizalfos.json");

const fn scaffold(to: usize) -> Link {
    Link { gyaml: SCAFFOLD, name: SCAFFOLD, to }
}

pub const RIG: Rig = Rig {
    kind: KIND,
    salt: "middle-boss-lizalfos-scaffolds",
    actor: None,
    anchors: &[(None, [0.0, 0.0]), (None, [RING_RADIUS, 0.0]), (None, [-RING_RADIUS, 0.0]), (None, [0.0, RING_RADIUS]), (None, [0.0, -RING_RADIUS])],
    links: &[scaffold(0), scaffold(1), scaffold(2), scaffold(3), scaffold(4)],
};

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("middle boss lizalfos recipe: {e}")))?;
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
    pk::write_staged_records(rf, pack, rst, "enemy fix middle boss lizalfos: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::byml::{Byml, Node as Nd};
    use crate::custom_enemies::anchors::ANCHOR;
    use crate::difficulty::extras::{gyaml as gy, EXT};
    use crate::enemy_rando::data::{self as ed, Placement, Scope, Source as Src};
    use crate::enemy_rando::plan::Pick;
    use crate::enemy_rando::write as ew;
    use crate::placement::hash_of as hof;
    use crate::sarc::Entry;

    const BSA_DST: &str = "Component/BSAParam/Enemy_C_MiddleBossLizalfos.game__component__BSAParam.bgyml";

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn dump() -> Option<PB> {
        let s: String = std::env::var("OOTRR_ROMFS").ok()?;
        let p: PB = PB::from(s);
        p.is_dir().then_some(p)
    }

    #[test]
    fn middle_boss_lizalfos_pack_audits_stages_and_synthesizes_scaffolds() {
        let Some(root) = dump() else {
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
        assert!(m.sizes.iter().any(|(k, _)| k == BSA_DST));
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        assert!(rst.get(BSA_DST).is_some());
        let bsa_entry: &Entry = es.iter().find(|e| e.name == BSA_DST).unwrap();
        let bsa_by: Byml = Byml::parse(&bsa_entry.data).unwrap();
        assert_eq!(bsa_by.root.get("BrainAinPath").and_then(Nd::as_str), Some("Work/AI/Root/Enemy_Lizalfos.brain.root.ain"));
        let mut ainbs: usize = 0;
        for e in es.iter().filter(|e: &&Entry| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            let errs: Vec<String> = audit(&a);
            assert!(errs.is_empty(), "{}: {errs:?}", e.name);
            ainbs += 1;
        }
        assert!(ainbs >= 10);
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));

        let d: &ed::Data = ed::data().unwrap();
        let from: &Placement = d.placements.iter().find(|p: &&Placement| p.scope == Scope::Enemy && p.source == Src::Vanilla && p.kind == "Enemy_Keese" && p.can_be_swapped).unwrap();
        let pki: Pick = Pick { id: from.id.clone(), map: from.map.clone(), hash: from.hash.unwrap(), from: from.kind.clone(), to: KIND.to_string() };
        let w: ew::Written = ew::write(&mut rf, &none, &[pki]).unwrap();
        let banc: &Out = w.outs.iter().find(|o: &&Out| o.path.ends_with(EXT)).unwrap();
        let by: Byml = Byml::parse(&rf.zs.decompress(&banc.z).unwrap()).unwrap();
        let actors: &[Nd] = by.root.get("Actors").unwrap().as_arr().unwrap();
        let placed_actor: &Nd = actors.iter().find(|a: &&Nd| hof(a) == from.hash && gy(a) == KIND).unwrap();
        assert!(placed_actor.get("Dynamic").and_then(|v: &Nd| v.get("IsIntendedForEventAppear")).is_none());
        let links: &[Nd] = placed_actor.get("Links").unwrap().as_arr().unwrap();
        assert_eq!(links.len(), 5);
        for lk in links {
            assert_eq!(lk.get("Gyaml").and_then(|v: &Nd| v.as_str()), Some(SCAFFOLD));
            assert_eq!(lk.get("Name").and_then(|v: &Nd| v.as_str()), Some(SCAFFOLD));
            let dst: u64 = lk.get("Dst").and_then(|v: &Nd| match v { Nd::U64(x) => Some(*x), _ => None }).unwrap();
            assert!(actors.iter().any(|a: &Nd| hof(a) == Some(dst) && gy(a) == ANCHOR));
        }
        assert_eq!(placed(&mut rf, &w.outs).unwrap(), vec![CLASS]);
    }
}
