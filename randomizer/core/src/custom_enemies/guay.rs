use std::fs;
use std::path::PathBuf as PB;

use crate::ainb::{audit, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::sarc::Entry;
use crate::staging::Out;

pub const FLOCK_BASE: &str = "Enemy_Guay_Flock";
pub const FLOCK_CLASS: &str = "Enemy_C_GuayFlock";
pub const BOSS_BASE: &str = "Enemy_Guay_Boss";
pub const BOSS_CLASS: &str = "Enemy_C_GuayBoss";
pub const PAIRS: [(&str, &str); 2] = [(FLOCK_BASE, FLOCK_CLASS), (BOSS_BASE, BOSS_CLASS)];

pub const SRC_PERC: &str = "Component/PerceptionReceiverParam/Enemy_Guay_Flock.game__component__PerceptionReceiverParam.bgyml";
pub const LAND_BATTLE: &str = "Game/BSA/ActionSeqContainer/Enemy_Guay_Flock_LandBattle.game__bsa__ActionSeqContainer.bgyml";
pub const WANDER: &str = "Game/BSA/ActionSeqContainer/Enemy_Guay_Flock_Wander.game__bsa__ActionSeqContainer.bgyml";
pub const BRAIN_BATTLE: &str = "AI/Guay_Flock.brain.landbattle.module.ainb";
pub const BRAIN_WANDER: &str = "AI/Guay_Flock.brain.wander.module.ainb";
pub const ATTACK_AIN: &str = "Work/AI/Root/Enemy/Enemy_Guay_TurnMoveAndAttack.actionseq.root.ain";
pub const WANDER_AIN: &str = "Work/AI/Root/Enemy/Enemy_Guay_Wander.actionseq.root.ain";
pub const NONE_COND: &str = "Work/BSA/ConditionContainer/None.game__bsa__ConditionContainer.gyml";
const PERC_REF: &str = "PerceptionReceiverRef";
const USE_SIGHT: &str = "UseSight";
const USE_INTUITION: &str = "UseIntuition";
const INTUITION_PARAM: &str = "IntuitionParam";
const RANGE_KEY: &str = "Range";
const TRACK_RANGE_KEY: &str = "TrackRange";
const INTUITION_RANGE: f32 = 12.0;
const INTUITION_TRACK: f32 = 20.0;
const SIGHT_PARAM: &str = "SightParam";
const SIGHT_RANGE: f32 = 30.0;
const VERT_MIN: f32 = -30.0;
const SEQS_KEY: &str = "ActionSeqs";
const AIN_KEY: &str = "AinPath";
const COND_KEY: &str = "ConditionsRef";
const SET_BRAIN_PLUG: &str = "OneShotBSASetBrainVerbByPlug";
const BRAIN_VERB: &str = "BrainVerb";
const DISAPPEAR_BRAIN: i32 = 39;
const BATTLE_BRAIN: i32 = 12;
const WANDER_BRAIN: i32 = 18;

pub fn base_of(g: &str) -> Option<&'static str> {
    PAIRS.iter().find(|p| p.1 == g).map(|p| p.0)
}

pub fn placed(rf: &mut Rf, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[FLOCK_CLASS, BOSS_CLASS])
}

fn patch_perc(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    if y.root.get(USE_SIGHT) != Some(&Nd::Bool(false)) {
        return Err(E::Format("guay fix: perception UseSight is not false, the game files differ"));
    }
    y.root.set(USE_SIGHT, Nd::Bool(true));
    y.root.set(USE_INTUITION, Nd::Bool(true));
    y.root.set("DisableIfInsideEnemyForbidArea", Nd::Bool(false));
    y.root.set("NoReceiveEmitInEnemyForbidArea", Nd::Bool(false));
    let Nd::Map(root) = &mut y.root else {
        return Err(E::Format("guay fix: perception root is not a map"));
    };
    let sight: &mut Nd = root.iter_mut().find(|e| e.0 == SIGHT_PARAM).map(|e| &mut e.1).ok_or(E::Format("guay fix: perception lacks SightParam"))?;
    sight.set("DiscoverHorizontalRange", Nd::F32(SIGHT_RANGE));
    sight.set("DiscoverVerticalRangeMin", Nd::F32(VERT_MIN));
    sight.set("DiscoverVerticalCloseRangeMin", Nd::F32(VERT_MIN));
    let intui: &mut Nd = root.iter_mut().find(|e| e.0 == INTUITION_PARAM).map(|e| &mut e.1).ok_or(E::Format("guay fix: perception lacks IntuitionParam"))?;
    intui.set(RANGE_KEY, Nd::F32(INTUITION_RANGE));
    intui.set(TRACK_RANGE_KEY, Nd::F32(INTUITION_TRACK));
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("guay fix: perception file does not read back"));
    }
    Ok(out)
}

fn patch_container(raw: &[u8], ain: &str) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Map(m) = &mut y.root else {
        return Err(E::Format("guay fix: ActionSeqContainer root is not a map"));
    };
    let seqs: &mut Nd = m.iter_mut().find(|e| e.0 == SEQS_KEY).map(|e| &mut e.1).ok_or(E::Format("guay fix: ActionSeqContainer lacks ActionSeqs"))?;
    let Nd::Arr(arr) = seqs else {
        return Err(E::Format("guay fix: ActionSeqs is not an array"));
    };
    if arr.is_empty() {
        return Err(E::Format("guay fix: ActionSeqs is empty"));
    }
    arr.truncate(1);
    arr[0].set(AIN_KEY, Nd::Str(ain.to_string()));
    arr[0].set(COND_KEY, Nd::Str(NONE_COND.to_string()));
    let out: Vec<u8> = y.write()?;
    if By::parse(&out)?.root != y.root {
        return Err(E::Format("guay fix: ActionSeqContainer does not read back"));
    }
    Ok(out)
}

fn patch_brain_no_disappear(raw: &[u8], replacement: i32) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut count: usize = 0;
    for i in a.find_els(SET_BRAIN_PLUG) {
        if a.in_s32(i, BRAIN_VERB) == Some(DISAPPEAR_BRAIN) {
            a.force_s32(i, BRAIN_VERB, replacement)?;
            count += 1;
        }
    }
    if count == 0 {
        return Err(E::Format("guay fix: brain module has no disappear BrainVerb setter"));
    }
    let errs: Vec<String> = audit(&a);
    if !errs.is_empty() {
        return Err(E::Msg(format!("guay fix: brain module failed audit: {}", errs.join("; "))));
    }
    let out: Vec<u8> = a.write()?;
    let back: Ainb = Ainb::parse(&out)?;
    if back.write()? != out || back.params != a.params || back.ins != a.ins {
        return Err(E::Format("guay fix: brain module does not read back"));
    }
    Ok(out)
}

pub fn build(base: &[Entry], from: &str, class: &str) -> Res<Vec<Entry>> {
    if base.iter().any(|e| e.name.contains(class)) {
        return Err(E::Msg(format!("guay copy: the {from} pack already holds files named {class}")));
    }
    let mut out: Vec<Entry> = base.to_vec();
    let lb: &mut Entry = out.iter_mut().find(|e| e.name == LAND_BATTLE).ok_or(E::Format("guay fix: pack lacks Flock LandBattle container"))?;
    lb.data = patch_container(&lb.data, ATTACK_AIN)?;
    let wd: &mut Entry = out.iter_mut().find(|e| e.name == WANDER).ok_or(E::Format("guay fix: pack lacks Flock Wander container"))?;
    wd.data = patch_container(&wd.data, WANDER_AIN)?;
    for (path, verb) in [(BRAIN_BATTLE, BATTLE_BRAIN), (BRAIN_WANDER, WANDER_BRAIN)] {
        let bm: &mut Entry = out.iter_mut().find(|e| e.name == path).ok_or_else(|| E::Msg(format!("guay fix: pack lacks {path}")))?;
        bm.data = patch_brain_no_disappear(&bm.data, verb)?;
    }
    let sp: &Entry = base.iter().find(|e| e.name == SRC_PERC).ok_or(E::Format("guay fix: pack lacks Flock perception file"))?;
    let dst_perc: String = pk::perception_file(class);
    out.push(Entry { name: dst_perc.clone(), data: patch_perc(&sp.data)? });
    out.push(Entry { name: pk::actor_file(class), data: pk::actor_param_with(from, &[(PERC_REF, format!("?{dst_perc}"))])? });
    Ok(out)
}

pub fn stage(rf: &mut Rf, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, classes: &[&str]) -> Res<Made> {
    let mut m: Made = pk::stage_with(rf, have, rst, classes, base_of, build)?;
    let parent: u32 = rst.get(SRC_PERC).ok_or(E::Format("guay copy: the perception file has no size table entry"))?;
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
    let t: &mut Rst = rst.as_mut().ok_or(E::Format("guay copy: no size table"))?;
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
    fn guay_flock_and_boss_copies_enable_sight_and_unconditional_combat_and_wander() {
        let Some(mut rf) = game() else {
            return;
        };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &|_| None, &rst, &[FLOCK_CLASS, BOSS_CLASS]).unwrap();
        for class in [FLOCK_CLASS, BOSS_CLASS] {
            let out: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(class)).unwrap();
            let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
            let es: Vec<Entry> = sarc::parse(&raw).unwrap();
            assert!(es.iter().any(|e| e.name == pk::actor_file(class)));
            let p: &Entry = es.iter().find(|e| e.name == pk::perception_file(class)).unwrap();
            let py: By = By::parse(&p.data).unwrap();
            assert_eq!(py.root.get(USE_SIGHT), Some(&Nd::Bool(true)));
            assert_eq!(py.root.get(USE_INTUITION), Some(&Nd::Bool(true)));
            for (path, ain) in [(LAND_BATTLE, ATTACK_AIN), (WANDER, WANDER_AIN)] {
                let c: &Entry = es.iter().find(|e| e.name == path).unwrap();
                let cy: By = By::parse(&c.data).unwrap();
                let Some(Nd::Arr(arr)) = cy.root.get(SEQS_KEY) else {
                    panic!("{class} {path}");
                };
                assert_eq!(arr.len(), 1);
                assert_eq!(arr[0].get(AIN_KEY), Some(&Nd::Str(ain.to_string())));
                assert_eq!(arr[0].get(COND_KEY), Some(&Nd::Str(NONE_COND.to_string())));
            }
            for bm in [BRAIN_BATTLE, BRAIN_WANDER] {
                let e: &Entry = es.iter().find(|x| x.name == bm).unwrap();
                let a: Ainb = Ainb::parse(&e.data).unwrap();
                assert!(audit(&a).is_empty(), "{class} {bm}");
                for i in a.find_els(SET_BRAIN_PLUG) {
                    assert_ne!(a.in_s32(i, BRAIN_VERB), Some(DISAPPEAR_BRAIN), "{class} {bm} node {i}");
                }
            }
            assert!(m.sizes.iter().any(|(k, _)| k == &pk::perception_file(class)));
        }
    }
}
