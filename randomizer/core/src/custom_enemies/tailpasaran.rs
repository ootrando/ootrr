use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Tailpasaran";
pub const CLASS: &str = "Enemy_C_Tailpasaran";
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_Tailpasaran.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let recipe: Recipe = parse(RECIPE).map_err(|e| Error::Msg(format!("tailpasaran recipe: {e}")))?;
    let recipe: Recipe = layers.resolve(&recipe).map_err(|e| Error::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &recipe, layers).map_err(|f| Error::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pk, rst, "tailpasaran: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::custom_enemies::pack::pack_of;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = std::env::var_os("OOTRR_ROMFS").map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn custom_tailpasaran_maps_to_vanilla_base() {
        assert_eq!(base_of(CLASS), Some(BASE));
        assert_eq!(base_of(BASE), None);
        assert_eq!(base_of("Enemy_Keese"), None);
    }

    #[test]
    fn custom_tailpasaran_stages_clean_ainb_with_live_idle_and_no_dive() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        assert!(m.outs.iter().all(|o| o.path != pack_of(BASE)));
        let out: &Out = m.outs.iter().find(|o| o.path == pack_of(CLASS)).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        let ai: &Entry = es.iter().find(|e| e.name == "AI/Enemy_C_Tailpasaran.root.ainb").unwrap();
        let a: Ainb = Ainb::parse(&ai.data).unwrap();
        assert!(audit(&a).is_empty(), "{:?}", audit(&a));
        assert_eq!(a.params[0].group(2).len(), 4);
        assert!(a.find_els("OneShotASPlay").into_iter().all(|i| a.prop_str(i, "ASCommand") != Some("Wait")));
        let ctrls: Vec<usize> = a.find_els("OneShotPhysicsSetActivateTailBoneController");
        assert!(!ctrls.is_empty());
        for i in ctrls {
            let g: usize = a.find_in(i, 1, "IsActivate").unwrap();
            assert_eq!(a.input(1, g).unwrap().val, vec![1, 0, 0, 0]);
        }
        let pauses: Vec<usize> = a.find_els("OneShotGenericActorPushPauseMask");
        assert!(!pauses.is_empty());
        for i in pauses {
            let g: usize = a.find_in(i, 1, "IsPhysics").unwrap();
            assert_eq!(a.input(1, g).unwrap().val, vec![0, 0, 0, 0]);
        }
        let idle_eul: usize = a.params[0].group(2)[0].a as usize;
        let idle_enter: usize = a.params[idle_eul].group(2)[0].a as usize;
        for cls in ["OneShotPerceptionResetTracked", "OneShotTargetClearSlotInfo", "OneShotDeleteMemoryData"] {
            assert!(a.params[idle_enter].group(2).iter().any(|p| a.el_name(p.a as usize) == cls), "missing {cls} in idle enter");
        }
        assert!(a.params[idle_enter].group(2).iter().all(|p| a.el_name(p.a as usize) != "OneShotChangeForceNoHitModeRigidBody"));
        let idle_update: usize = a.params[idle_eul].group(2)[1].a as usize;
        assert!(a.params[idle_update].group(2).iter().all(|p| a.el_name(p.a as usize) != "ExecuteInvincible"));
        for cls in ["OneShotPhysicsRigidBodySetLinearVelocityToMoveTo", "ExecutePhysicsMainRigidBodyAngularVelocityMps", "ExecuteLODForbidModelOnlyLODForAI"] {
            assert!(a.params[idle_update].group(2).iter().any(|p| a.el_name(p.a as usize) == cls), "missing {cls} in idle update");
        }
        let warp_home: usize = a.find_els("OneShotWarpToHomeMatrix")[0];
        assert!(a.params.iter().any(|p| p.group(2).iter().any(|pl| pl.a as usize == warp_home) && p.group(2).iter().any(|pl| a.el_name(pl.a as usize) == "ExecuteGenericSetResultSuccess")));
    }
}
