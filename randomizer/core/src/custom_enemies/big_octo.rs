use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::build::Spec;
use crate::ainb::{audit, Ainb, Plug};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const BASE: &str = "Enemy_MiddleBoss_BigOcto";
pub const CLASS: &str = "Enemy_C_BigOcto";
pub const KIND: &str = CLASS;

pub const BRAIN: &str = "AI/Enemy_MiddleBoss_BigOcto.brain.root.ainb";
pub const BB_TABLE: &str = "Component/Blackboard/BlackboardParamTable/Enemy_MiddleBoss_BigOcto.engine__component__BlackboardParamTable.bgyml";
pub const SRC_PERC: &str = "Component/PerceptionReceiverParam/Enemy_MiddleBoss_BigOcto.game__component__PerceptionReceiverParam.bgyml";

pub const ORBIT_RADIUS: f32 = 2.5;
const PERC_REF: &str = "PerceptionReceiverRef";
const USE_INTUITION: &str = "UseIntuition";
const SIGHT_PARAM: &str = "SightParam";
const DISCOVER_ANGLE: &str = "DiscoverAngle";
const INTUITION_PARAM: &str = "IntuitionParam";
const RANGE_KEY: &str = "Range";
const FULL_ANGLE: f32 = 180.0;
const INTUITION_RANGE: f32 = 4.0;

const BOOL_ARR: &str = "BlackboardParamBoolArray";
const BB_KEY: &str = "BBKey";
const INIT_VAL: &str = "InitVal";
const SKIP_KEYS: [&str; 2] = ["Enemy_MiddleBoss_BigOcto_BattleStartJump", "Enemy_MiddleBoss_BigOcto_BattleStartWait"];

const SET_F32: &str = "ExecuteBlackboardSetF32";
const MUL_VEC: &str = "QueryMathMulF32AndVector3f";
const ADD_VEC: &str = "QueryMathAddVector3f";
const SET_HOME: &str = "OneShotSetActorHomePosAndRot";
const REF_QUERY: &str = "QueryActorGetReferenceLinkDstActorInfo";
const MOVE_RADIUS_KEY: &str = "Enemy_MiddleBoss_BigOcto_MoveRadius";
const MATRIX_CLASS: &str = "const sead::Matrix33f";
const RAY_DIST: f32 = 10.0;

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    y.root.set(USE_INTUITION, Nd::Bool(true));
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("big octo fix: perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == SIGHT_PARAM).map(|e| &mut e.1).ok_or(E::Format("big octo fix: perception lacks SightParam"))?;
    sight.set(DISCOVER_ANGLE, Nd::F32(FULL_ANGLE));
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == INTUITION_PARAM).map(|e| &mut e.1).ok_or(E::Format("big octo fix: perception lacks IntuitionParam"))?;
    intui.set(RANGE_KEY, Nd::F32(INTUITION_RANGE));
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("big octo fix: perception file does not read back"));
    }
    Ok(out)
}

fn patch_blackboard(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("big octo fix: blackboard root is not a map"));
    };
    let arr: &mut Nd = root.iter_mut().find(|e| e.0 == BOOL_ARR).map(|e| &mut e.1).ok_or(E::Format("big octo fix: blackboard lacks bool array"))?;
    let Nd::Arr(items) = arr else {
        return Err(E::Format("big octo fix: blackboard bool array is not an array"));
    };
    let mut hit: usize = 0;
    for item in items.iter_mut() {
        for key in SKIP_KEYS {
            if item.get(BB_KEY) == Some(&Nd::Str(key.to_string())) {
                item.set(INIT_VAL, Nd::Bool(true));
                hit += 1;
            }
        }
    }
    if hit != SKIP_KEYS.len() {
        return Err(E::Format("big octo fix: missing BattleStartJump or BattleStartWait key"));
    }
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("big octo fix: blackboard does not read back"));
    }
    Ok(out)
}

pub fn patch_brain(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let radius_setters: Vec<usize> = a
        .find_els(SET_F32)
        .into_iter()
        .filter(|&i| a.prop_str(i, "BlackboardKey") == Some(MOVE_RADIUS_KEY) && a.find_in(i, 2, "F32").and_then(|g| a.input(2, g)).is_some_and(|x| x.src < 0))
        .collect();
    let [radius_node] = radius_setters.as_slice() else {
        return Err(E::Format("big octo fix: brain lacks unique constant MoveRadius setter"));
    };
    a.force_f32(*radius_node, "F32", ORBIT_RADIUS)?;
    let muls: Vec<usize> = a.find_els(MUL_VEC);
    let [mul_node] = muls.as_slice() else {
        return Err(E::Format("big octo fix: brain lacks unique offset multiplier"));
    };
    a.force_f32(*mul_node, "F32", ORBIT_RADIUS)?;
    let adds: Vec<usize> = a.find_els(ADD_VEC);
    let [add_node] = adds.as_slice() else {
        return Err(E::Format("big octo fix: brain lacks unique offset adder"));
    };
    let refs: Vec<usize> = a.find_els(REF_QUERY);
    let [ref_node] = refs.as_slice() else {
        return Err(E::Format("big octo fix: brain lacks unique ReferenceStartPos query"));
    };
    let sel: usize = (0..a.els.len())
        .find(|&i| a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|x| x.src == *ref_node as i16))
        .ok_or(E::Format("big octo fix: brain lacks ReferenceStartPos bool selector"))?;
    let false_branch: usize = a.params[sel]
        .group(2)
        .iter()
        .find(|p| a.pool.get(p.b) == Some("False"))
        .map(|p| p.a as usize)
        .ok_or(E::Format("big octo fix: bool selector lacks False branch"))?;
    let spec: Spec = Spec::node(SET_HOME, "ootrr big octo offset home")
        .prop(1, "ExecuteEveryFrame", vec![0; 4])
        .idle(1, "IsRayCastAndGround", 0u32.to_le_bytes().to_vec())
        .idle(2, "RayCastDist", RAY_DIST.to_le_bytes().to_vec())
        .linked(4, "Position", *add_node, 0)
        .idle_ptr("Rotation", MATRIX_CLASS);
    let set_home: usize = a.add_node(&spec)?;
    let empty: u32 = a.pool.add("");
    let pos: usize = a.params[false_branch].group(2).len();
    a.params[false_branch].add_plug(2, pos, Plug { a: set_home as u32, b: empty, extra: Vec::new() })?;
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("big octo fix: brain failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("big octo fix: brain does not read back"));
    }
    Ok(out)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("big octo copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let br: &mut Entry = out.iter_mut().find(|e| e.name == BRAIN).ok_or(E::Format("big octo fix: pack lacks brain root"))?;
    br.data = patch_brain(&br.data)?;
    let bb: &mut Entry = out.iter_mut().find(|e| e.name == BB_TABLE).ok_or(E::Format("big octo fix: pack lacks blackboard table"))?;
    bb.data = patch_blackboard(&bb.data)?;
    let sp: &Entry = base.iter().find(|e| e.name == SRC_PERC).ok_or(E::Format("big octo fix: pack lacks perception file"))?;
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&sp.data)? });
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    Ok(out)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, classes, base_of, build)?;
    let parent: u32 = rst.get(SRC_PERC).ok_or(E::Format("big octo copy: the perception file has no size table entry"))?;
    for c in classes {
        m.sizes.push((pk::perception_file(c), parent));
    }
    Ok(m)
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str]) -> Res<usize> {
    if classes.is_empty() {
        return Ok(0);
    }
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("big octo copy: no size table"))?;
    let have = |p: &str| -> Option<Vec<u8>> { fs::read(p.split('/').fold(root.clone(), |a, s| a.join(s))).ok() };
    let m: Made = stage(rf, &have, t, classes)?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, t, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sarc;

    fn game() -> Option<Rf> {
        let p: PB = PB::from(std::env::var_os("OOTRR_ROMFS")?);
        Rf::open(&p).ok()
    }

    #[test]
    fn big_octo_copy_offsets_home_position_and_uses_compact_orbit_and_passes_audit() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[CLASS]).unwrap();
        let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(CLASS)).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        assert!(es.iter().any(|e| e.name == pk::actor_file(CLASS)));
        let br: Ainb = Ainb::parse(&es.iter().find(|e| e.name == BRAIN).unwrap().data).unwrap();
        assert!(audit(&br).is_empty());
        assert_eq!(br.find_els(SET_HOME).len(), 2);
        let mul: usize = br.find_els(MUL_VEC)[0];
        let g: usize = br.find_in(mul, 2, "F32").unwrap();
        assert_eq!(br.input(2, g).unwrap().val, &ORBIT_RADIUS.to_le_bytes());
        let perc: By = By::parse(&es.iter().find(|e| e.name == pk::perception_file(CLASS)).unwrap().data).unwrap();
        assert_eq!(perc.root.get(USE_INTUITION), Some(&Nd::Bool(true)));
        assert_eq!(perc.root.get(SIGHT_PARAM).and_then(|s| s.get(DISCOVER_ANGLE)), Some(&Nd::F32(FULL_ANGLE)));
        assert!(m.sizes.iter().any(|(k, _)| k == &pk::perception_file(CLASS)));
    }
}
