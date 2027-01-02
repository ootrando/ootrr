use std::path::Path as P;

use crate::ageless::anim::{ADULT_AGELESS_NAME, CHILD_AGELESS_02_NAME, CHILD_AGELESS_NAME};
use crate::ageless::equip::pack_path;
use crate::ageless::utility::{patch_sp_none_for_boomerang, SP_NONE_PATH};
use crate::ageless::Opts;
use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::rows::{find, id, ACTOR_INFO, HEAP};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::story_skip::stage_late_file;

pub const CHILD_PACK: &str = "Pack/Actor/Player_Child.pack.zs";
pub const ADULT_PACK: &str = "Pack/Actor/Player_Adult.pack.zs";
pub const BASE_PACK: &str = "Pack/Actor/Player_Base.pack.zs";

pub const CHILD_COPY: &str = "PouchPlayer_Child";
pub const ADULT_COPIES: [&str; 2] = ["PouchPlayer_Adult", "Enemy_MiddleBoss_DarkLink"];

const CHILD_HOLDER: &str = "Component/ActorHolderParam/Player_Child.game__component__ActorHolderParam.bgyml";
const ADULT_HOLDER: &str = "Component/ActorHolderParam/Player_Adult.game__component__ActorHolderParam.bgyml";
const CHILD_SHOOTER: &str = "Component/ShooterParam/Player_Child.game__component__ShooterParam.bgyml";
const ADULT_SHOOTER: &str = "Component/ShooterParam/Player.game__component__ShooterParam.bgyml";
const CHILD_ANIM: &str = "Component/AnimationParam/Player_Child.engine__component__AnimationParam.bgyml";
const ADULT_ANIM: &str = "Component/AnimationParam/Player.engine__component__AnimationParam.bgyml";
const CHILD_LIFTER: &str = "Game/PlayerLifterParam/Player_Child.game__component__PlayerLifterParam.bgyml";
const CHILD_EQUIP: &str = "Component/EquipmentUserParam/Player_Child.game__component__EquipmentUserParam.bgyml";

const LIFT_HIGH: u32 = 375060617;
const RESIDENT_TYPE: u32 = 122156233;
const STICK_DEP: u32 = 3707532803;
const SHOOT_METHOD: u32 = 1182125243;
const BOOMERANG_KEY: u32 = 869605110;
const SHOCKWAVE_KEY: u32 = 2119711429;
const CHILD_HEAP_EXTRA: i32 = 0x400000;
const ADULT_HEAP_EXTRA: i32 = 0x200000;

const CHILD_EXTRA_ANIMS: [&str; 2] = [CHILD_AGELESS_NAME, CHILD_AGELESS_02_NAME];
const ADULT_EXTRA_ANIMS: [&str; 1] = [ADULT_AGELESS_NAME];

fn s(x: &str) -> Node {
    Node::Str(x.to_string())
}

fn actor_path(a: &str) -> String {
    format!("Work/Actor/{a}.engine__actor__ActorParam.gyml")
}

fn hold_entry(actor: &str, auto_recreate: Option<bool>, stick: bool) -> Node {
    let mut m: Node = Node::Map(Vec::new());
    m.set("Actor", s(&actor_path(actor)));
    if stick {
        m.set("DependencyWithHolder", Node::U32(STICK_DEP));
        m.set("MaxActors", Node::I32(1));
    }
    if let Some(ar) = auto_recreate {
        m.set("IsAutoRecreate", Node::Bool(ar));
    }
    m.set("IsEnableSleepDeleteWithHolder", Node::Bool(true));
    m.set("ResidentTypeIfAlsoHolder", Node::U32(RESIDENT_TYPE));
    m
}

fn shoot_entry(actor: &str, max: i32, key: u32, fade: bool, reserve: bool, reserve_shoot: bool) -> Node {
    let mut m: Node = Node::Map(Vec::new());
    m.set("Actor", s(&actor_path(actor)));
    m.set("CreateMethod", Node::U32(SHOOT_METHOD));
    m.set("CreateNumOnInitialization", Node::I32(1));
    m.set("CreatePriority", s("High"));
    m.set("InvalidAlphaFadeIn", Node::Bool(fade));
    m.set("IsAttachInitAllCreate", Node::Bool(false));
    m.set("IsMakeReserveActor", Node::Bool(reserve));
    m.set("IsMakeReserveActorShooting", Node::Bool(reserve_shoot));
    m.set("IsWaitCreationChangeReadyState", Node::Bool(true));
    m.set("KeyHash", Node::U32(key));
    m.set("MaxActors", Node::I32(max));
    m.set("ParamNum", Node::U32(12));
    m
}

fn has_shootable(list: &[Node], actor: &str) -> bool {
    let want: String = actor_path(actor);
    list.iter().any(|x| x.get("Actor").and_then(|v| v.as_str()) == Some(want.as_str()))
}

fn append_anims(list: &mut Vec<Node>, names: &[&str]) {
    for &n in names {
        let exists: bool = list.iter().any(|x| x.get("ModelProjectName").and_then(|v| v.as_str()) == Some(n));
        if !exists {
            list.push(Node::Map(vec![("ModelProjectName".to_string(), s(n))]));
        }
    }
}

fn edit_entry(es: &mut [Entry], path: &str, f: impl FnOnce(&mut Byml) -> Res<()>) -> Res<()> {
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == path)
        .ok_or_else(|| E::Msg(format!("ageless: player pack lacks {path}")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    f(&mut y)?;
    e.data = y.write()?;
    Ok(())
}

fn patch_boomerang_sp_none(es: &mut [Entry]) -> Res<()> {
    let e: &mut Entry = es
        .iter_mut()
        .find(|x| x.name == SP_NONE_PATH)
        .ok_or(E::Format("ageless: player pack lacks Player.sp.scheduler.none"))?;
    e.data = patch_sp_none_for_boomerang(&e.data)?;
    Ok(())
}

fn patch_anims(es: &mut [Entry], path: &str, names: &[&str]) -> Res<()> {
    edit_entry(es, path, |y| {
        let list: &mut Vec<Node> = y
            .root
            .get_mut("AnimationResources")
            .and_then(|v| v.as_arr_mut())
            .ok_or(E::Format("ageless: player anim param lacks AnimationResources"))?;
        append_anims(list, names);
        Ok(())
    })
}

fn patch_shared_child_entries(es: &mut [Entry], o: &Opts) -> Res<()> {
    if o.child_needs_adult_anims() {
        patch_anims(es, CHILD_ANIM, &CHILD_EXTRA_ANIMS)?;
    }
    if o.bow {
        edit_entry(es, CHILD_EQUIP, |y| {
            y.root.remove("ArrowActorName");
            Ok(())
        })?;
    }
    Ok(())
}

pub fn patch_child_copy(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    patch_shared_child_entries(&mut es, o)?;
    sarc::write(&es)
}

pub fn patch_adult_copy(raw: &[u8]) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    patch_anims(&mut es, ADULT_ANIM, &ADULT_EXTRA_ANIMS)?;
    sarc::write(&es)
}

pub fn patch_child_pack(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    if o.hammer || o.hookshot || o.bow {
        edit_entry(&mut es, CHILD_HOLDER, |y| {
            let m: &mut Node = y.root.get_mut("ActorHoldSettings").ok_or(E::Format("ageless: child holder lacks ActorHoldSettings"))?;
            if o.hammer {
                m.set("Item_Hammer", hold_entry("Weapon_Hammer", None, false));
            }
            if o.hookshot {
                m.set("Item_Hookshot", hold_entry("Weapon_Range_Hookshot", None, false));
                m.set("Item_Longshot", hold_entry("Weapon_Range_Longshot", None, false));
            }
            if o.bow {
                m.set("Weapon_Range_Bow", hold_entry("Weapon_Range_Bow", Some(false), false));
            }
            Ok(())
        })?;
        edit_entry(&mut es, CHILD_SHOOTER, |y| {
            let list: &mut Vec<Node> = y
                .root
                .get_mut("ShootableActorSettings")
                .and_then(|v| v.as_arr_mut())
                .ok_or(E::Format("ageless: child shooter lacks ShootableActorSettings"))?;
            if o.bow && !has_shootable(list, "NormalArrow") {
                list.push(shoot_entry("NormalArrow", 20, 0, false, true, true));
            }
            if o.hookshot && !has_shootable(list, "Shootable_Hook") {
                list.push(shoot_entry("Shootable_Hook", 1, 0, true, false, false));
            }
            if o.hookshot && !has_shootable(list, "Shootable_HookLong") {
                list.push(shoot_entry("Shootable_HookLong", 1, 0, true, false, false));
            }
            if o.hammer && !has_shootable(list, "PlayerShockWave") {
                list.push(shoot_entry("PlayerShockWave", 1, SHOCKWAVE_KEY, false, true, false));
            }
            Ok(())
        })?;
    }
    patch_shared_child_entries(&mut es, o)?;
    if o.strength {
        edit_entry(&mut es, CHILD_LIFTER, |y| {
            y.root.set("LiftGrade", Node::U32(LIFT_HIGH));
            Ok(())
        })?;
    }
    if o.boomerang {
        patch_boomerang_sp_none(&mut es)?;
    }
    sarc::write(&es)
}

fn patch_shared_adult_entries(es: &mut [Entry], o: &Opts) -> Res<()> {
    if o.slingshot || o.boomerang {
        edit_entry(es, ADULT_SHOOTER, |y| {
            let list: &mut Vec<Node> = y
                .root
                .get_mut("ShootableActorSettings")
                .and_then(|v| v.as_arr_mut())
                .ok_or(E::Format("ageless: adult shooter lacks ShootableActorSettings"))?;
            if o.slingshot && !has_shootable(list, "Shootable_DekuSeed") {
                list.push(shoot_entry("Shootable_DekuSeed", 20, 0, false, true, false));
            }
            if o.boomerang && !has_shootable(list, "Weapon_Boomerang") {
                list.push(shoot_entry("Weapon_Boomerang", 1, BOOMERANG_KEY, false, true, true));
            }
            Ok(())
        })?;
    }
    if o.adult_needs_child_anims() {
        patch_anims(es, ADULT_ANIM, &ADULT_EXTRA_ANIMS)?;
    }
    if o.boomerang {
        patch_boomerang_sp_none(es)?;
    }
    Ok(())
}

pub fn patch_adult_pack(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    if o.sticks || o.slingshot {
        edit_entry(&mut es, ADULT_HOLDER, |y| {
            let m: &mut Node = y.root.get_mut("ActorHoldSettings").ok_or(E::Format("ageless: adult holder lacks ActorHoldSettings"))?;
            if o.sticks {
                m.set("Item_DekuStick", hold_entry("Weapon_DekuStick", Some(true), true));
            }
            if o.slingshot {
                m.set("Weapon_Range_SlingShot", hold_entry("Weapon_Range_SlingShot", Some(false), false));
            }
            Ok(())
        })?;
    }
    patch_shared_adult_entries(&mut es, o)?;
    sarc::write(&es)
}

pub fn patch_base_pack(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut es: Vec<Entry> = sarc::parse(raw)?;
    patch_shared_adult_entries(&mut es, o)?;
    sarc::write(&es)
}

fn grow_heap(row: &mut Node, extra: i32) -> Res<()> {
    let cur: i32 = match row.get(HEAP) {
        Some(Node::I32(v)) => *v,
        Some(Node::U32(v)) => i32::try_from(*v).map_err(|_| E::Format("ageless: heap size overflow"))?,
        _ => return Err(E::Format("ageless: player row lacks InstanceHeapSize")),
    };
    let next: i32 = cur.checked_add(extra).ok_or(E::Format("ageless: heap size overflow"))?;
    let v: Node = match row.get(HEAP) {
        Some(Node::U32(_)) => Node::U32(next as u32),
        _ => Node::I32(next),
    };
    row.set(HEAP, v);
    Ok(())
}

pub fn patch_actor_info(raw: &[u8], o: &Opts) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let need_child: bool = o.child_needs_adult_anims() || o.hammer || o.hookshot || o.bow || o.boomerang;
    let need_adult: bool = o.adult_needs_child_anims() || o.sticks || o.slingshot || o.boomerang;
    if !need_child && !need_adult {
        return Ok(raw.to_vec());
    }
    let has_base: bool = find(&y, "Player_Base").is_some();
    let rows: &mut Vec<Node> = y.root.as_arr_mut().ok_or(E::Format("ageless: ActorInfo is not a row list"))?;
    for r in rows.iter_mut() {
        let Some(name) = id(r).map(|x| x.to_string()) else {
            continue;
        };
        let child_copy: bool = name == CHILD_COPY && o.child_needs_adult_anims();
        let adult_copy: bool = ADULT_COPIES.contains(&name.as_str()) && o.adult_needs_child_anims();
        if (name == "Player_Child" && need_child) || child_copy {
            if o.child_needs_adult_anims()
                && let Some(list) = r.get_mut("AnimationResources").and_then(|v| v.as_arr_mut())
            {
                append_anims(list, &CHILD_EXTRA_ANIMS);
            }
            grow_heap(r, CHILD_HEAP_EXTRA)?;
        }
        if ((name == "Player_Adult" || (has_base && name == "Player_Base")) && need_adult) || adult_copy {
            if o.adult_needs_child_anims()
                && let Some(list) = r.get_mut("AnimationResources").and_then(|v| v.as_arr_mut())
            {
                append_anims(list, &ADULT_EXTRA_ANIMS);
            }
            grow_heap(r, ADULT_HEAP_EXTRA)?;
        }
    }
    y.write()
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, o: &Opts) -> Res<()> {
    let edit_child: bool = o.child_needs_adult_anims() || o.hammer || o.hookshot || o.bow || o.strength || o.boomerang;
    let edit_adult: bool = o.adult_needs_child_anims() || o.sticks || o.slingshot || o.boomerang;
    if edit_child {
        stage_late_file(rf, late, work, CHILD_PACK, |b| patch_child_pack(b, o))?;
    }
    if edit_adult {
        stage_late_file(rf, late, work, ADULT_PACK, |b| patch_adult_pack(b, o))?;
        stage_late_file(rf, late, work, BASE_PACK, |b| patch_base_pack(b, o))?;
    }
    if o.child_needs_adult_anims() {
        stage_late_file(rf, late, work, &pack_path(CHILD_COPY), |b| patch_child_copy(b, o))?;
    }
    if o.adult_needs_child_anims() {
        for actor in ADULT_COPIES {
            stage_late_file(rf, late, work, &pack_path(actor), patch_adult_copy)?;
        }
    }
    if edit_child || edit_adult {
        stage_late_file(rf, late, work, ACTOR_INFO, |b| patch_actor_info(b, o))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_pack_gains_adult_holders_shootables_anims_and_lift() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let raw: Vec<u8> = rf.read_zs(CHILD_PACK).unwrap();
        let o: Opts = Opts::all();
        let out: Vec<u8> = patch_child_pack(&raw, &o).unwrap();
        let es: Vec<Entry> = sarc::parse(&out).unwrap();
        let holder: Byml = Byml::parse(&sarc::get(&es, CHILD_HOLDER).unwrap().data).unwrap();
        let hs: &Node = holder.root.get("ActorHoldSettings").unwrap();
        for k in ["Item_Hammer", "Item_Hookshot", "Item_Longshot", "Weapon_Range_Bow"] {
            assert!(hs.get(k).is_some(), "{k}");
        }
        let shooter: Byml = Byml::parse(&sarc::get(&es, CHILD_SHOOTER).unwrap().data).unwrap();
        let ss: &[Node] = shooter.root.get("ShootableActorSettings").unwrap().as_arr().unwrap();
        for a in ["NormalArrow", "Shootable_Hook", "Shootable_HookLong", "PlayerShockWave"] {
            assert!(has_shootable(ss, a), "{a}");
        }
        let anim: Byml = Byml::parse(&sarc::get(&es, CHILD_ANIM).unwrap().data).unwrap();
        let aa: &[Node] = anim.root.get("AnimationResources").unwrap().as_arr().unwrap();
        assert!(aa.iter().any(|x| x.get("ModelProjectName") == Some(&s(CHILD_AGELESS_NAME))));
        assert!(aa.iter().any(|x| x.get("ModelProjectName") == Some(&s(CHILD_AGELESS_02_NAME))));
        let lift: Byml = Byml::parse(&sarc::get(&es, CHILD_LIFTER).unwrap().data).unwrap();
        assert_eq!(lift.root.get("LiftGrade"), Some(&Node::U32(LIFT_HIGH)));
        let equip: Byml = Byml::parse(&sarc::get(&es, CHILD_EQUIP).unwrap().data).unwrap();
        assert!(equip.root.get("ArrowActorName").is_none());
        let sp_none: crate::ainb::Ainb = crate::ainb::Ainb::parse(&sarc::get(&es, SP_NONE_PATH).unwrap().data).unwrap();
        assert!(crate::ainb::audit(&sp_none).is_empty());
    }

    #[test]
    fn real_adult_base_and_actor_info_patch_cleanly() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let o: Opts = Opts::all();
        let adult_out: Vec<u8> = patch_adult_pack(&rf.read_zs(ADULT_PACK).unwrap(), &o).unwrap();
        let aes: Vec<Entry> = sarc::parse(&adult_out).unwrap();
        let ah: Byml = Byml::parse(&sarc::get(&aes, ADULT_HOLDER).unwrap().data).unwrap();
        let ahs: &Node = ah.root.get("ActorHoldSettings").unwrap();
        assert!(ahs.get("Item_DekuStick").is_some());
        assert!(ahs.get("Weapon_Range_SlingShot").is_some());
        let ash: Byml = Byml::parse(&sarc::get(&aes, ADULT_SHOOTER).unwrap().data).unwrap();
        let ass: &[Node] = ash.root.get("ShootableActorSettings").unwrap().as_arr().unwrap();
        assert!(has_shootable(ass, "Shootable_DekuSeed"));
        assert!(has_shootable(ass, "Weapon_Boomerang"));
        let base_out: Vec<u8> = patch_base_pack(&rf.read_zs(BASE_PACK).unwrap(), &o).unwrap();
        let bes: Vec<Entry> = sarc::parse(&base_out).unwrap();
        let ba: Byml = Byml::parse(&sarc::get(&bes, ADULT_ANIM).unwrap().data).unwrap();
        let baa: &[Node] = ba.root.get("AnimationResources").unwrap().as_arr().unwrap();
        assert!(baa.iter().any(|x| x.get("ModelProjectName") == Some(&s(ADULT_AGELESS_NAME))));
        let raw_ai: Vec<u8> = rf.read_zs(ACTOR_INFO).unwrap();
        let before_ai: Byml = Byml::parse(&raw_ai).unwrap();
        let out_ai: Byml = Byml::parse(&patch_actor_info(&raw_ai, &o).unwrap()).unwrap();
        let heap_of = |y: &Byml, name: &str| match find(y, name).unwrap().get(HEAP) {
            Some(Node::I32(v)) => *v,
            Some(Node::U32(v)) => *v as i32,
            _ => panic!("no heap for {name}"),
        };
        assert_eq!(heap_of(&out_ai, "Player_Child"), heap_of(&before_ai, "Player_Child") + CHILD_HEAP_EXTRA);
        assert_eq!(heap_of(&out_ai, "Player_Adult"), heap_of(&before_ai, "Player_Adult") + ADULT_HEAP_EXTRA);
    }

    fn staged(rf: &mut Romfs, late: &[Out], actor: &str) -> Option<Vec<Entry>> {
        let x: &Out = late.iter().find(|x| x.path == pack_path(actor))?;
        Some(sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap())
    }

    #[test]
    fn copies_of_player_files_match_the_player_packs_and_grow_with_them() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(P::new(&root)).unwrap();
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-player-copies-{}", std::process::id()));
        let before: Byml = Byml::parse(&rf.read_zs(ACTOR_INFO).unwrap()).unwrap();
        let heap_of = |y: &Byml, name: &str| match find(y, name).unwrap().get(HEAP) {
            Some(Node::I32(v)) => *v,
            Some(Node::U32(v)) => *v as i32,
            _ => panic!("no heap for {name}"),
        };
        let off: Opts = Opts::default();
        for (o, child, adult) in [
            (Opts::all(), true, true),
            (Opts { bow: true, ..off }, true, false),
            (Opts { hammer: true, ..off }, true, false),
            (Opts { slingshot: true, ..off }, false, true),
            (Opts { boomerang: true, ..off }, false, true),
        ] {
            let mut late: Vec<Out> = Vec::new();
            stage(&mut rf, &mut late, &work, &o).unwrap();
            let info: &Out = late.iter().find(|x| x.path == ACTOR_INFO).unwrap();
            let after: Byml = Byml::parse(&rf.zs.decompress(&info.z).unwrap()).unwrap();
            assert_eq!(heap_of(&after, "Player_Child") - heap_of(&before, "Player_Child"), if child || o.boomerang { CHILD_HEAP_EXTRA } else { 0 }, "{o:?}");
            for (actor, main, on, extra, files, anims) in [
                (CHILD_COPY, "Player_Child", child, CHILD_HEAP_EXTRA, &[CHILD_ANIM, CHILD_EQUIP][..], &CHILD_EXTRA_ANIMS[..]),
                (ADULT_COPIES[0], "Player_Base", adult, ADULT_HEAP_EXTRA, &[ADULT_ANIM][..], &ADULT_EXTRA_ANIMS[..]),
                (ADULT_COPIES[1], "Player_Base", adult, ADULT_HEAP_EXTRA, &[ADULT_ANIM][..], &ADULT_EXTRA_ANIMS[..]),
            ] {
                assert_eq!(heap_of(&after, actor) - heap_of(&before, actor), if on { extra } else { 0 }, "{actor} {o:?}");
                let got: Option<Vec<Entry>> = staged(&mut rf, &late, actor);
                assert_eq!(got.is_some(), on, "{actor} {o:?}");
                let Some(es) = got else {
                    continue;
                };
                let list: &[Node] = find(&after, actor).unwrap().get("AnimationResources").unwrap().as_arr().unwrap();
                for n in anims {
                    assert!(list.iter().any(|x| x.get("ModelProjectName") == Some(&s(n))), "{actor} {n}");
                }
                let primary: Vec<Entry> = staged(&mut rf, &late, main).unwrap();
                let was: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_path(actor)).unwrap()).unwrap();
                assert_eq!(es.len(), was.len(), "{actor}");
                for f in files {
                    assert_eq!(sarc::get(&es, f).unwrap().data, sarc::get(&primary, f).unwrap().data, "{actor} {f}");
                }
                assert_ne!(sarc::get(&es, files[0]).unwrap().data, sarc::get(&was, files[0]).unwrap().data, "{actor}");
                for e in was.iter().filter(|e| !files.contains(&e.name.as_str())) {
                    assert_eq!(sarc::get(&es, &e.name).unwrap().data, e.data, "{actor} {}", e.name);
                }
            }
        }
    }
}
