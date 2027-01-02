use std::path::Path as P;

use crate::ageless::Opts;
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::story_skip::stage_late_file;

pub const FOR_ADULT: u32 = 1646495920;

const DEKU_PACK: &str = "Pack/Actor/Weapon_Shield_Deku.pack.zs";
const DEKU_PARAM: &str = "Component/ShieldParam/Weapon_Shield_Deku.game__component__ShieldParam.bgyml";
const DEKU_SHEATH_X: f32 = -0.08;
const DEKU_SHEATH_Z: f32 = -0.205;
const DEKU_SHEATH_ROT_Z: f32 = 14.0;
const BOOMERANG_PACK: &str = "Pack/Actor/Weapon_Boomerang.pack.zs";
const BOOMERANG_AI: &str = "AI/Item_Boomerang.root.ainb";
const BOOMERANG_CATCH_DIST: f32 = 1.28;
const BOOMERANG_SLEEP_FRAMES: f32 = 10.0;
const ARROW_PACK: &str = "Pack/Actor/NormalArrow.pack.zs";
const ARROW_PARAM: &str = "Component/ShootableParam/Arrow.game__component__ShootableParam.bgyml";
const S32_KIND: usize = 0;
const BOOL_KIND: usize = 1;
const F32_KIND: usize = 2;
const STR_KIND: usize = 3;
const F32_STRIDE: usize = 16;
const SEQUENTIAL: u16 = 2;
const BOOL_SELECTOR: u16 = 7;
const HYLIAN_PACK: &str = "Pack/Actor/Weapon_Shield_Hylian.pack.zs";
const DARK_LINK_SHIELD_PACK: &str = "Pack/Actor/Weapon_Shield_DarkLinkShield.pack.zs";
const HYLIAN_PARAM: &str = "Component/ShieldParam/Weapon_Shield_Hylian.game__component__ShieldParam.bgyml";
const BIGGORON_PACK: &str = "Pack/Actor/Weapon_Sword_Biggoron.pack.zs";
const BIGGORON_PARAM: &str = "Component/WeaponParam/Weapon_Sword_Biggoron.game__component__WeaponParam.bgyml";
const GIANT_PACK: &str = "Pack/Actor/Weapon_Sword_Giant.pack.zs";
const GIANT_PARAM: &str = "Component/WeaponParam/Weapon_Sword_Giant.game__component__WeaponParam.bgyml";
const BROKEN_PACK: &str = "Pack/Actor/Weapon_Sword_BrokenGiant.pack.zs";
const BROKEN_PARAM: &str = "Component/WeaponParam/Weapon_Sword_BrokenGiant.game__component__WeaponParam.bgyml";

pub fn pack_path(actor: &str) -> String {
    format!("Pack/Actor/{actor}.pack.zs")
}

pub fn strip_for_adult_param(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let list: &mut Vec<Node> = y
        .root
        .get_mut("SubType")
        .and_then(|v| v.as_arr_mut())
        .ok_or(E::Format("ageless: equipment param lacks SubType"))?;
    let before: usize = list.len();
    list.retain(|x| *x != Node::U32(FOR_ADULT));
    if list.len() == before {
        return Err(E::Format("ageless: equipment param no longer carries ForAdult"));
    }
    y.write()
}

pub fn patch_pack(raw: &[u8], inner: &str) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == inner)
        .ok_or_else(|| E::Msg(format!("ageless: pack lacks {inner}")))?;
    e.data = strip_for_adult_param(&e.data)?;
    sarc::write(&es)
}

pub fn patch_deku_sheath(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let off: &mut Node = y.root.get_mut("SheathTransOffset").ok_or(E::Format("ageless: Deku Shield param lacks SheathTransOffset"))?;
    off.set("X", Node::F32(DEKU_SHEATH_X));
    off.set("Z", Node::F32(DEKU_SHEATH_Z));
    let rot: &mut Node = y.root.get_mut("SheathRotateOffset").ok_or(E::Format("ageless: Deku Shield param lacks SheathRotateOffset"))?;
    rot.set("Z", Node::F32(DEKU_SHEATH_ROT_Z));
    y.write()
}

pub fn patch_deku_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == DEKU_PARAM)
        .ok_or_else(|| E::Msg(format!("ageless: pack lacks {DEKU_PARAM}")))?;
    e.data = patch_deku_sheath(&e.data)?;
    sarc::write(&es)
}

fn yes(b: bool) -> Vec<u8> {
    vec![b as u8, 0, 0, 0]
}

fn int(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f32_bytes(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn add_adult_stationary_sleep(a: &mut Ainb) -> Res<()> {
    let ev_q: usize = match a.find_els("QueryIsPlayingMainEvent").as_slice() {
        [i] => *i,
        _ => return Err(E::Format("ageless: boomerang graph lacks QueryIsPlayingMainEvent")),
    };
    let sel: usize = (0..a.els.len())
        .find(|&i| {
            a.el_type(i) == BOOL_SELECTOR
                && a.find_in(i, BOOL_KIND, "Input")
                    .and_then(|g| a.input(BOOL_KIND, g))
                    .is_some_and(|x| x.src == ev_q as i16 && x.plug == 0)
        })
        .ok_or(E::Format("ageless: boomerang graph lacks stationary event selector"))?;
    let b: usize = a.params[sel].pl[2][1] as usize;
    let false_pos: usize = a.params[sel]
        .group(2)
        .iter()
        .position(|p| a.s(p.b) == "False")
        .map(|j| b + j)
        .ok_or(E::Format("ageless: boomerang stationary selector lacks False plug"))?;
    let orig_idle: usize = a.params[sel].plugs[false_pos].a as usize;

    let key: Vec<u8> = a.pool.add("Sequence_IsChildhood").to_le_bytes().to_vec();
    let mut is_child_spec: Spec = Spec::node("QueryGetNonStructGameDataBool", "OOTRRBoomSleep#child")
        .prop(BOOL_KIND, "DispError", yes(true))
        .prop(BOOL_KIND, "OutputOnlyOnEnter", yes(false))
        .idle(S32_KIND, "GameDataIndex", int(-1))
        .idle(BOOL_KIND, "IsDirect", yes(false))
        .constant(STR_KIND, "GameDataFullName", key)
        .out(BOOL_KIND, "Value");
    is_child_spec.role = QUERY;
    let is_child: usize = a.add_node(&is_child_spec)?;

    let cnt: usize = a.add_node(
        &Spec::node("ExecuteGenericCounterByPlug", "OOTRRBoomSleep#cnt")
            .idle(S32_KIND, "ResultBeforeFinish", int(0))
            .idle(S32_KIND, "ResultOnFinish", int(2))
            .constant(F32_KIND, "BaseFrameTime", f32_bytes(BOOMERANG_SLEEP_FRAMES))
            .idle(F32_KIND, "RandomTimeMax", f32_bytes(0.0))
            .spare(F32_KIND, "ElapsedFrameTime")
            .spare(F32_KIND, "PercentComplete")
            .spare(F32_KIND, "RemainingFrameTime"),
    )?;
    let sleep: usize = a.add_node(&Spec::node("OneShotShootableRequestSleep", "OOTRRBoomSleep#sleep").prop(BOOL_KIND, "ExecuteEveryFrame", yes(false)))?;
    let done_idle: usize = a.add_node(&Spec::node("ExecuteGenericDummyAction", "OOTRRBoomSleep#done"))?;
    let adult_run: usize = a.add_node(
        &Spec::composite(SEQUENTIAL, "OOTRRBoomSleep#seq")
            .prop(S32_KIND, "BusyPolicy", int(0))
            .prop(S32_KIND, "NumLoop", int(0))
            .prop(S32_KIND, "PlayPolicy", int(0))
            .prop(S32_KIND, "ResultPolicy", int(0))
            .prop(BOOL_KIND, "IsDelayJudge", yes(false))
            .prop(BOOL_KIND, "IsLoop", yes(false))
            .prop(BOOL_KIND, "IsUpdateNextInFrame", yes(true))
            .kid(cnt, "")
            .kid(sleep, "")
            .kid(done_idle, ""),
    )?;
    let mut gate_spec: Spec = Spec::composite(BOOL_SELECTOR, "OOTRRBoomSleep#gate")
        .prop(S32_KIND, "CalculateTiming", int(0))
        .prop(BOOL_KIND, "ChildFrameSync", yes(false))
        .prop(BOOL_KIND, "InputValue", yes(false))
        .prop(BOOL_KIND, "IsNoSelectWhenChildBusy", yes(false))
        .linked(BOOL_KIND, "Input", is_child, 0)
        .kid(orig_idle, "True")
        .kid(adult_run, "False");
    gate_spec.link_extra = 8;
    let gate: usize = a.add_node(&gate_spec)?;
    a.params[sel].plugs[false_pos].a = gate as u32;
    Ok(())
}

pub fn patch_boomerang_ai(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut hit: Option<usize> = None;
    for i in a.find_els("QueryMathLessF32") {
        let Some(f) = a.find_in(i, F32_KIND, "F32") else {
            continue;
        };
        let Some(inp) = a.input(F32_KIND, f) else {
            continue;
        };
        if inp.src >= 0 && a.el_name(inp.src as usize) == "QueryMathNormalizeVector" {
            if hit.is_some() {
                return Err(E::Format("ageless: boomerang graph has multiple return distance checks"));
            }
            hit = Some(i);
        }
    }
    let el: usize = hit.ok_or(E::Format("ageless: boomerang graph lacks return distance check"))?;
    let g: usize = a.find_in(el, F32_KIND, "F32Base").ok_or(E::Format("ageless: boomerang distance check lacks F32Base"))?;
    let at: usize = g * F32_STRIDE + 12;
    let dst: &mut [u8] = a.ins[F32_KIND].get_mut(at..at + 4).ok_or(E::Format("ageless: boomerang F32Base out of range"))?;
    dst.copy_from_slice(&BOOMERANG_CATCH_DIST.to_le_bytes());
    add_adult_stationary_sleep(&mut a)?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("ageless: boomerang graph audit: {}", bad.join(", "))));
    }
    a.write()
}

pub fn patch_boomerang_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == BOOMERANG_AI)
        .ok_or_else(|| E::Msg(format!("ageless: pack lacks {BOOMERANG_AI}")))?;
    e.data = patch_boomerang_ai(&e.data)?;
    sarc::write(&es)
}

pub fn patch_arrow_param(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    y.root.set("IsPrepareVisibleOff", Node::Bool(true));
    y.root.set("IsSyncModelViewShooterPrepared", Node::Bool(false));
    y.write()
}

pub fn patch_arrow_pack(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == ARROW_PARAM)
        .ok_or_else(|| E::Msg(format!("ageless: pack lacks {ARROW_PARAM}")))?;
    e.data = patch_arrow_param(&e.data)?;
    sarc::write(&es)
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, o: &Opts) -> Res<()> {
    let jobs: [(bool, &str, &str); 5] = [
        (o.hylian_shield, HYLIAN_PACK, HYLIAN_PARAM),
        (o.hylian_shield, DARK_LINK_SHIELD_PACK, HYLIAN_PARAM),
        (o.biggoron_sword, BIGGORON_PACK, BIGGORON_PARAM),
        (o.giants_knife, GIANT_PACK, GIANT_PARAM),
        (o.giants_knife, BROKEN_PACK, BROKEN_PARAM),
    ];
    for (on, pack, inner) in jobs {
        if on {
            stage_late_file(rf, late, work, pack, |b| patch_pack(b, inner))?;
        }
    }
    if o.deku_shield || o.master_sword || o.biggoron_sword || o.giants_knife {
        stage_late_file(rf, late, work, DEKU_PACK, patch_deku_pack)?;
    }
    if o.boomerang {
        stage_late_file(rf, late, work, BOOMERANG_PACK, patch_boomerang_pack)?;
    }
    if o.slingshot || o.bow {
        stage_late_file(rf, late, work, ARROW_PACK, patch_arrow_pack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_for_adult_removes_only_the_adult_tag() {
        let y: Byml = Byml {
            root: Node::Map(vec![("SubType".to_string(), Node::Arr(vec![Node::U32(1), Node::U32(FOR_ADULT), Node::U32(2)]))]),
            version: 7,
            big: false,
        };
        let out: Byml = Byml::parse(&strip_for_adult_param(&y.write().unwrap()).unwrap()).unwrap();
        assert_eq!(out.root.get("SubType"), Some(&Node::Arr(vec![Node::U32(1), Node::U32(2)])));
        assert!(strip_for_adult_param(&out.write().unwrap()).is_err());
    }

    #[test]
    fn real_equipment_packs_strip_for_adult_and_round_trip() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        for (pack, inner) in [
            (HYLIAN_PACK, HYLIAN_PARAM),
            (BIGGORON_PACK, BIGGORON_PARAM),
            (GIANT_PACK, GIANT_PARAM),
            (BROKEN_PACK, BROKEN_PARAM),
        ] {
            let raw: Vec<u8> = rf.read_zs(pack).unwrap();
            let out: Vec<u8> = patch_pack(&raw, inner).unwrap();
            let es: Vec<Entry> = sarc::parse(&out).unwrap();
            let y: Byml = Byml::parse(&sarc::get(&es, inner).unwrap().data).unwrap();
            let sub: &[Node] = y.root.get("SubType").unwrap().as_arr().unwrap();
            assert!(!sub.contains(&Node::U32(FOR_ADULT)), "{pack}");
            assert!(patch_pack(&out, inner).is_err(), "{pack}");
        }
        let deku_out: Vec<u8> = patch_deku_pack(&rf.read_zs(DEKU_PACK).unwrap()).unwrap();
        let des: Vec<Entry> = sarc::parse(&deku_out).unwrap();
        let dy: Byml = Byml::parse(&sarc::get(&des, DEKU_PARAM).unwrap().data).unwrap();
        assert_eq!(dy.root.get("SheathTransOffset").and_then(|v| v.get("X")), Some(&Node::F32(DEKU_SHEATH_X)));
        assert_eq!(dy.root.get("SheathTransOffset").and_then(|v| v.get("Z")), Some(&Node::F32(DEKU_SHEATH_Z)));
        assert_eq!(dy.root.get("SheathRotateOffset").and_then(|v| v.get("Z")), Some(&Node::F32(DEKU_SHEATH_ROT_Z)));

        let boom_raw: Vec<u8> = rf.read_zs(BOOMERANG_PACK).unwrap();
        let boom_out: Vec<u8> = patch_boomerang_pack(&boom_raw).unwrap();
        let bes: Vec<Entry> = sarc::parse(&boom_out).unwrap();
        let bai: Ainb = Ainb::parse(&sarc::get(&bes, BOOMERANG_AI).unwrap().data).unwrap();
        assert!(audit(&bai).is_empty());
        let g: usize = bai.find_in(5, F32_KIND, "F32Base").unwrap();
        let v: Vec<u8> = bai.input(F32_KIND, g).unwrap().val;
        assert_eq!(f32::from_le_bytes([v[0], v[1], v[2], v[3]]), BOOMERANG_CATCH_DIST);

        let arr_out: Vec<u8> = patch_arrow_pack(&rf.read_zs(ARROW_PACK).unwrap()).unwrap();
        let aes: Vec<Entry> = sarc::parse(&arr_out).unwrap();
        let ay: Byml = Byml::parse(&sarc::get(&aes, ARROW_PARAM).unwrap().data).unwrap();
        assert_eq!(ay.root.get("IsPrepareVisibleOff"), Some(&Node::Bool(true)));
        assert_eq!(ay.root.get("IsSyncModelViewShooterPrepared"), Some(&Node::Bool(false)));
    }

    #[test]
    fn dark_link_shield_pack_keeps_the_same_hylian_param_as_the_hylian_shield_pack() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-dark-shield-{}", std::process::id()));
        let mut none: Vec<Out> = Vec::new();
        stage(&mut rf, &mut none, &work, &Opts::default()).unwrap();
        assert!(none.is_empty());
        let mut late: Vec<Out> = Vec::new();
        stage(&mut rf, &mut late, &work, &Opts { hylian_shield: true, ..Opts::default() }).unwrap();
        let mut paths: Vec<&str> = late.iter().map(|x| x.path.as_str()).collect();
        paths.sort();
        assert_eq!(paths, [DARK_LINK_SHIELD_PACK, HYLIAN_PACK]);
        let mut params: Vec<Vec<u8>> = Vec::new();
        for x in &late {
            let was: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            assert_eq!(now.len(), was.len(), "{}", x.path);
            for e in was.iter().filter(|e| e.name != HYLIAN_PARAM) {
                assert_eq!(sarc::get(&now, &e.name).unwrap().data, e.data, "{} {}", x.path, e.name);
            }
            let d: Vec<u8> = sarc::get(&now, HYLIAN_PARAM).unwrap().data.clone();
            assert_ne!(d, sarc::get(&was, HYLIAN_PARAM).unwrap().data, "{}", x.path);
            params.push(d);
        }
        assert_eq!(params[0], params[1]);
    }
}
