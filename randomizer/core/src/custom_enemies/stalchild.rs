use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::{audit, Ainb};
use crate::byml::{Byml as By, Node as Nd};
pub use crate::custom_enemies::pack::{self as pk, actor_file, actor_param_with, pack_of, placed_of, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const BOOL: usize = 1;
pub const SMALL: &str = "Enemy_Stalchild";
pub const BIG: &str = "Enemy_Stalchild_Big";
pub const SMALL_CLONE: &str = "Enemy_C_Stalchild";
pub const BIG_CLONE: &str = "Enemy_C_StalchildBig";
pub const PAIRS: [(&str, &str); 2] = [(SMALL, SMALL_CLONE), (BIG, BIG_CLONE)];
pub const GRAPH: &str = "AI/Enemy_Stalchild_LandBattle.actionseq.root.ainb";
pub const BIG_GRAPH: &str = "AI/Enemy_Stalchild_Big_LandBattle.actionseq.root.ainb";
pub const SRC_PERC: &str = "Component/PerceptionReceiverParam/Enemy_Stalchild.game__component__PerceptionReceiverParam.bgyml";
pub const TIME_QUERY: &str = "QueryIsCurrentTimeInSpecifiedTimeRange";
pub const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
pub const VERB: &str = "ActionVerb";
pub const DISAPPEAR_VERB: i32 = 96;
pub const WAIT_VERB: i32 = 40;
const PERC_REF: &str = "PerceptionReceiverRef";
const USE_SIGHT: &str = "UseSight";
const USE_INTUITION: &str = "UseIntuition";
const SIGHT_PARAM: &str = "SightParam";
const DISCOVER_ANGLE: &str = "DiscoverAngle";
const INTUITION_PARAM: &str = "IntuitionParam";
const RANGE_KEY: &str = "Range";
const FULL_ANGLE: f32 = 180.0;
const INTUITION_RANGE: f32 = 4.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    placed_of(rf, outs, &PAIRS.map(|p| p.1))
}

fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    if y.root.get(USE_SIGHT) != Some(&Nd::Bool(false)) {
        return Err(E::Format("stalchild: perception UseSight is not false, the game files differ"));
    }
    y.root.set(USE_SIGHT, Nd::Bool(true));
    y.root.set(USE_INTUITION, Nd::Bool(true));
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("stalchild: perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == SIGHT_PARAM).map(|e| &mut e.1).ok_or(E::Format("stalchild: perception has no SightParam"))?;
    sight.set(DISCOVER_ANGLE, Nd::F32(FULL_ANGLE));
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == INTUITION_PARAM).map(|e| &mut e.1).ok_or(E::Format("stalchild: perception has no IntuitionParam"))?;
    intui.set(RANGE_KEY, Nd::F32(INTUITION_RANGE));
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("stalchild: perception file does not read back"));
    }
    Ok(out)
}

pub fn anytime(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let queries: Vec<usize> = a.find_els(TIME_QUERY);
    if queries.len() != 1 {
        return Err(E::Format("stalchild: the graph does not have exactly one time-range test"));
    }
    let q: i16 = queries[0] as i16;
    let mut cut: Vec<(usize, String)> = Vec::new();
    for i in 0..a.els.len() {
        for g in a.input_ids(i, BOOL) {
            let Some(x) = a.input(BOOL, g) else {
                continue;
            };
            if x.src == q {
                cut.push((i, a.s(x.name).to_string()));
            }
        }
    }
    for (i, name) in &cut {
        a.force_bool(*i, name, true)?;
    }
    let mut rewrote: usize = 0;
    for i in a.find_els(INVOKE) {
        if a.in_s32(i, VERB) == Some(DISAPPEAR_VERB) {
            a.force_s32(i, VERB, WAIT_VERB)?;
            rewrote += 1;
        }
    }
    if rewrote == 0 {
        return Err(E::Format("stalchild: no Disappear action verb found to rewrite"));
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("stalchild: {}", bad.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("stalchild: the written graph does not read back"));
    }
    Ok(out)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("stalchild: the {from} pack already holds files named {class}")));
    }
    let need: &str = if from == BIG { BIG_GRAPH } else { GRAPH };
    if !base.iter().any(|e| e.name == need) {
        return Err(E::Msg(format!("stalchild: the {from} pack has no {need}, the game files differ")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    for g in [GRAPH, BIG_GRAPH] {
        if let Some(e) = out.iter_mut().find(|e| e.name == g) {
            e.data = anytime(&e.data)?;
        }
    }
    let sp: &Entry = base.iter().find(|e| e.name == SRC_PERC).ok_or(E::Format("stalchild: pack has no perception file"))?;
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&sp.data)? });
    out.push(Entry { name: actor_file(class), data: actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    Ok(out)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, classes, base_of, build)?;
    let parent: u32 = rst.get(SRC_PERC).ok_or(E::Format("stalchild: the perception file has no size table entry"))?;
    for c in classes {
        m.sizes.push((pk::perception_file(c), parent));
    }
    Ok(m)
}

pub fn write(rf: &mut Rf, pk_out: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pk_out.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("stalchild: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pk_out.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sarc;

    #[test]
    fn both_stalchild_packs_patch_cleanly_for_daytime_and_no_disappear() {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            return;
        };
        let mut rf: Rf = Rf::open(std::path::Path::new(&root)).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[SMALL_CLONE, BIG_CLONE]).unwrap();
        for (base, clone) in PAIRS {
            let need: &str = if base == BIG { BIG_GRAPH } else { GRAPH };
            let out: &Out = m.outs.iter().find(|o| o.path == pack_of(clone)).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            let made: Vec<Entry> = sarc::parse(&raw).unwrap();
            for p in [GRAPH, BIG_GRAPH] {
                let Some(g) = made.iter().find(|e| e.name == p) else {
                    assert_ne!(p, need, "{clone}");
                    continue;
                };
                let a: Ainb = Ainb::parse(&g.data).unwrap();
                assert!(audit(&a).is_empty(), "{clone} {p}");
                for i in a.find_els(INVOKE) {
                    assert_ne!(a.in_s32(i, VERB), Some(DISAPPEAR_VERB), "{clone} {p} node {i}");
                }
            }
            let perc: &Entry = made.iter().find(|e| e.name == pk::perception_file(clone)).unwrap();
            let py: By = By::parse(&perc.data).unwrap();
            assert_eq!(py.root.get(USE_SIGHT), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get(USE_INTUITION), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get(SIGHT_PARAM).and_then(|s| s.get(DISCOVER_ANGLE)), Some(&Nd::F32(FULL_ANGLE)));
            assert!(m.sizes.iter().any(|(k, _)| k == &pk::perception_file(clone)));
        }
    }
}
