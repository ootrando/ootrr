//! The Master Sword as an item Link can be handed, find on the ground or buy.
//!
//! The game only has the sword Link wields (Weapon_Sword_Master): it never hands the Master Sword
//! over as an item, so there is no item actor for it. Shown as the wielded sword it has no pose
//! and lies flat in front of Link, and it has no pickup pack, so no ground spot, pot or Gold
//! Skulltula could hold it.
//!
//! The Kokiri Sword and the Biggoron Sword each have an item actor (Item_Sword_Kokiri,
//! Item_Sword_Biggoron): the wielded sword's model with the shared item animations, a pose
//! (`Pose_Common` in Model/<project>_Animation.anim.bfres.zs) that stands the sword up, and a row
//! that names the sword Link gets. [`stage`] builds the same for the Master Sword:
//!
//! - [`ACTOR`], a copy of Item_Sword_Kokiri with the Master Sword's model, name and sword.
//! - [`POSE`], the Kokiri Sword's pose under the Master Sword's name, sized for the longer blade.
//!
//! The item keeps the sword's identity (ActorName Weapon_Sword_Master), so the get text, the
//! IsGet flag and the pouch entry are the ones the game already has. The pickup pack
//! ([`pick`], [`PACK`]) is built from the new item actor like every other pickup.

use std::path::Path as P;

use crate::byml::{Byml, Node};
use crate::error::{Error as E, Res};
use crate::pickup_pack::actor::{own_name_ref, pouch_file, ANIM_REF, MODEL_REF, NAME_REF, POUCH_REF};
use crate::pickup_pack::closure::{actor_file, local, norm, COMPONENTS};
use crate::pickup_pack::rows::{self, ACTOR_INFO, GAME_ACTOR_INFO, HEAP, HEAP_MARGIN, POUCH_INFO};
use crate::pickup_pack::{model, pack_of, PACK_DICT};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::slice::key_spots::Pick;
use crate::staging::Out;
use crate::zs;

pub const ITEM: &str = super::ITEM;
pub const ACTOR: &str = "Item_Sword_Master";
pub const PACK: &str = "Obj_Sword_Master";
pub const SWORD: &str = super::SWORD;
/// The game's item actor this one is a copy of.
pub const LIKE: &str = "Item_Sword_Kokiri";
/// A game actor that shows the Master Sword's model: its row gives the model's size.
pub const SHAPE: &str = "Dm_Sword_Master";
pub const POSE: &str = "Weapon_Sword_Master_Animation";
pub const LIKE_POSE: &str = "Weapon_Sword_Kokiri_Animation";
pub const SCALE: f32 = 0.55;
const LIKE_SCALE: f32 = 1.05;
/// How far above Link's hands the item's origin is held, in metres. The grip reaches below the
/// origin, 0.13 m for the Kokiri Sword (held at 0.2) and 0.18 m for the Master Sword.
pub const HOLD: f32 = 0.25;
const OFFSET: &str = "GetDemoOffsetPos";
const TABLE_REF: &str = "GameParameterTableRef";
const EQUIP: &str = "PlayerEquipmentActor";
const CHILD: &str = "Child";
const ADULT: &str = "Adult";
const CHILD_ROW: &str = "ChildEquipment";
const ADULT_ROW: &str = "AdultEquipment";
pub const TABLES: [&str; 3] = [ACTOR_INFO, GAME_ACTOR_INFO, POUCH_INFO];
/// The heap of every built pickup (data/pickup_packs.json), above the item actor's own.
pub const PICKUP_HEAP: &str = "199928";

fn bad(m: String) -> E {
    E::Msg(format!("master sword item: {m}"))
}

fn s(x: &str) -> Node {
    Node::Str(x.to_string())
}

pub fn actor_path(a: &str) -> String {
    format!("Work/Actor/{a}.engine__actor__ActorParam.gyml")
}

pub fn pose_file(project: &str) -> String {
    format!("Model/{project}.anim.bfres.zs")
}

fn byml(es: &[Entry], path: &str, who: &str) -> Res<Byml> {
    let e: &Entry = sarc::get(es, path).ok_or_else(|| bad(format!("the {who} pack has no {path}")))?;
    Byml::parse(&e.data)
}

fn comp(y: &Byml, k: &str, who: &str) -> Res<String> {
    y.root.get(COMPONENTS).and_then(|c| c.get(k)).and_then(|v| v.as_str()).map(|v| v.to_string()).ok_or_else(|| bad(format!("the {who} actor has no {k}")))
}

fn file_of(r: &str, who: &str) -> Res<String> {
    norm(r).ok_or_else(|| bad(format!("the {who} reference {r} is not a pack file")))
}

fn renamed(f: &str) -> Res<String> {
    if !f.contains(LIKE) {
        return Err(bad(format!("{f} is not named after {LIKE}, the game files differ")));
    }
    Ok(f.replace(LIKE, ACTOR))
}

/// The item actor's pack: the Kokiri Sword item's (`like`) with the Master Sword's model info
/// (from the wielded sword's pack, `sword`), name, pose, sword and hold height.
pub fn pack(like: &[Entry], sword: &[Entry]) -> Res<Vec<Entry>> {
    let la: String = actor_file(LIKE);
    let mut a: Byml = byml(like, &la, LIKE)?;
    let w: Byml = byml(sword, &actor_file(SWORD), SWORD)?;
    let old_anim: String = file_of(&comp(&a, ANIM_REF, LIKE)?, LIKE)?;
    let old_info: String = file_of(&comp(&a, MODEL_REF, LIKE)?, LIKE)?;
    let old_pouch: String = file_of(&comp(&a, POUCH_REF, LIKE)?, LIKE)?;
    let old_table: String = file_of(&comp(&a, TABLE_REF, LIKE)?, LIKE)?;
    let info_ref: String = comp(&w, MODEL_REF, SWORD)?;
    let info: Entry = sarc::get(sword, &file_of(&info_ref, SWORD)?).cloned().ok_or_else(|| bad(format!("the {SWORD} pack has no model info")))?;
    let mut table: Byml = byml(like, &old_table, LIKE)?;
    let old_equip: String = file_of(table.root.get(COMPONENTS).and_then(|c| c.get(EQUIP)).and_then(|v| v.as_str()).ok_or_else(|| bad(format!("{old_table} names no {EQUIP}")))?, LIKE)?;
    let mut equip: Byml = byml(like, &old_equip, LIKE)?;
    if equip.root.get(CHILD).and_then(|v| v.as_str()) != Some(actor_path("Weapon_Sword_Kokiri").as_str()) {
        return Err(bad(format!("{old_equip} no longer gives the child the Kokiri Sword, the game files differ")));
    }
    // Only an adult wields the Master Sword, as only a child wields the Kokiri Sword.
    equip.root.remove(CHILD);
    equip.root.set(ADULT, s(&actor_path(SWORD)));
    let (new_table, new_equip): (String, String) = (renamed(&old_table)?, renamed(&old_equip)?);
    table.root.get_mut(COMPONENTS).ok_or_else(|| bad(format!("{old_table} has no components")))?.set(EQUIP, s(&local(&new_equip)));
    let mut pouch: Byml = byml(like, &old_pouch, LIKE)?;
    let at: &mut Node = pouch.root.get_mut(OFFSET).ok_or_else(|| bad(format!("{old_pouch} has no {OFFSET}")))?;
    if !matches!(at.get("Y"), Some(Node::F32(_))) {
        return Err(bad(format!("{old_pouch} holds the item at no height, the game files differ")));
    }
    at.set("Y", Node::F32(HOLD));
    let (anim_ref, anim_path, anim): (String, String, Vec<u8>) = model::anim(ACTOR, byml(like, &old_anim, LIKE)?.version, Some(POSE))?;
    let c: &mut Node = a.root.get_mut(COMPONENTS).ok_or_else(|| bad(format!("{la} has no components")))?;
    c.set(NAME_REF, s(&own_name_ref(SWORD)));
    c.set(ANIM_REF, s(&anim_ref));
    c.set(MODEL_REF, s(&info_ref));
    c.set(POUCH_REF, s(&local(&pouch_file(ACTOR))));
    c.set(TABLE_REF, s(&local(&new_table)));
    let gone: [&str; 6] = [la.as_str(), old_anim.as_str(), old_info.as_str(), old_pouch.as_str(), old_table.as_str(), old_equip.as_str()];
    let mut out: Vec<Entry> = like.iter().filter(|e| !gone.contains(&e.name.as_str())).cloned().collect();
    out.push(info);
    out.push(Entry { name: anim_path, data: anim });
    out.push(Entry { name: new_table, data: table.write()? });
    out.push(Entry { name: new_equip, data: equip.write()? });
    out.push(Entry { name: pouch_file(ACTOR), data: pouch.write()? });
    out.push(Entry { name: actor_file(ACTOR), data: a.write()? });
    Ok(out)
}

fn int(n: &Node, k: &str) -> i64 {
    match n.get(k) {
        Some(Node::I32(v)) => *v as i64,
        Some(Node::U32(v)) => *v as i64,
        _ => 0,
    }
}

/// Adds the item actor's row to table `i` of [`TABLES`].
pub fn row(t: &mut Byml, i: usize) -> Res<()> {
    let name: &str = TABLES[i];
    if rows::find(t, ACTOR).is_some() {
        return Err(bad(format!("{ACTOR} already has a row in {name}")));
    }
    let mut r: Node = rows::pouch_row(rows::need(t, LIKE, name)?, ACTOR);
    match i {
        0 => {
            let shape: Node = rows::need(t, SHAPE, name)?.clone();
            r.set(rows::ACTOR_NAME, s(SWORD));
            model::row(&mut r, &shape, Some(POSE))?;
            // The larger of the item's and the model's own heap, plus the margin the pickups get:
            // the Master Sword model has three materials where the Kokiri Sword has one.
            let heap: i64 = (int(&r, HEAP).max(int(&shape, HEAP)) + HEAP_MARGIN as i64 + 7) / 8 * 8;
            let v: Node = match r.get(HEAP) {
                Some(Node::U32(_)) => Node::U32(heap as u32),
                _ => Node::I32(heap as i32),
            };
            r.set(HEAP, v);
        }
        2 => {
            if r.get(CHILD_ROW).and_then(|v| v.as_str()) != Some(actor_path("Weapon_Sword_Kokiri").as_str()) {
                return Err(bad(format!("the {LIKE} pouch row no longer gives the child the Kokiri Sword, the game files differ")));
            }
            r.remove(CHILD_ROW);
            r.set(ADULT_ROW, s(&actor_path(SWORD)));
        }
        _ => {}
    }
    rows::insert(t, r)?;
    Ok(())
}

fn swap_once(b: &mut [u8], old: &[u8], new: &[u8], what: &str) -> Res<()> {
    let hits: Vec<usize> = (0..=b.len().saturating_sub(old.len())).filter(|&i| &b[i..i + old.len()] == old).collect();
    let [at] = hits.as_slice() else {
        return Err(bad(format!("the Kokiri Sword pose holds its {what} {} times, expected once, the game files differ", hits.len())));
    };
    b[*at..*at + new.len()].copy_from_slice(new);
    Ok(())
}

fn thrice(v: f32) -> Vec<u8> {
    v.to_le_bytes().repeat(3)
}

/// The Master Sword's pose file from the Kokiri Sword's (`raw`): the same stand, under the new
/// name and at [`SCALE`]. Both names are as long, so nothing in the file moves.
pub fn posed(raw: &[u8]) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = raw.to_vec();
    let (old, new): (String, String) = (format!("{LIKE_POSE}.anim"), format!("{POSE}.anim"));
    if old.len() != new.len() {
        return Err(bad("the pose names differ in length".to_string()));
    }
    swap_once(&mut out, old.as_bytes(), new.as_bytes(), "name")?;
    swap_once(&mut out, &thrice(LIKE_SCALE), &thrice(SCALE), "size")?;
    Ok(out)
}

pub fn pose(rf: &mut Romfs) -> Res<Out> {
    let z: Vec<u8> = rf.read(&pose_file(LIKE_POSE))?;
    let out: Vec<u8> = posed(&rf.zs.decompress(&z)?)?;
    Ok(Out { path: pose_file(POSE), old: 0, new: out.len(), z: zs::compress_raw(&out, zs::dict_of(&z))? })
}

/// The size table entry of the new pose file is the Kokiri Sword pose's: the same file but for
/// its name and three numbers.
pub fn size_peer(path: &str) -> Option<String> {
    (path == pose_file(POSE)).then(|| pose_file(LIKE_POSE))
}

/// The game's pack whose files the size table entries of the files in `path` are learned from: the
/// item actor's own table, sword and pouch files have no file of their kind beside them.
pub fn pack_peer(path: &str) -> Option<String> {
    (path == pack_of(ACTOR)).then(|| pack_of(LIKE))
}

/// The pick that builds the Master Sword's pickup pack from the item actor.
pub fn pick() -> Pick {
    Pick { content: ACTOR.to_string(), pack: PACK.to_string(), args: vec!["--heap".to_string(), PICKUP_HEAP.to_string()] }
}

pub fn pick_of(content: &str) -> Option<Pick> {
    (content == ACTOR).then(pick)
}

pub fn by_pack(pack: &str) -> Option<Pick> {
    (pack == PACK).then(pick)
}

/// The game's actor a pack check without the mod can read in place of `actor`: the item actor
/// only exists once the mod is written, and the Kokiri Sword item has the same files.
pub fn dry(actor: &str) -> &str {
    if actor == ACTOR { LIKE } else { actor }
}

/// The game's actor with the size of the model `shown` shows.
pub fn shape(shown: &str) -> &str {
    if shown == ACTOR { SHAPE } else { shown }
}

pub fn pose_name(shown: &str) -> Option<&'static str> {
    (shown == ACTOR).then_some(POSE)
}

pub fn made_pose(rf: &mut Romfs, name: &str) -> Res<Option<Vec<u8>>> {
    if name != POSE {
        return Ok(None);
    }
    Ok(Some(posed(&rf.read_zs(&pose_file(LIKE_POSE))?)?))
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P) -> Res<()> {
    let p: String = pack_of(ACTOR);
    if rf.has(&p)? || late.iter().any(|o| o.path == p) {
        return Err(bad(format!("{p} exists already")));
    }
    let lz: Vec<u8> = rf.read(&pack_of(LIKE))?;
    let like: Vec<Entry> = sarc::parse(&rf.zs.decompress(&lz)?)?;
    let sword: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(SWORD))?)?;
    let raw: Vec<u8> = sarc::write(&pack(&like, &sword)?)?;
    let id: u32 = crate::flow_locations::dict_id(&lz).unwrap_or(PACK_DICT);
    late.push(Out { path: p, z: zs::compress_raw(&raw, Some(id))?, old: 0, new: raw.len() });
    for (i, t) in TABLES.iter().enumerate() {
        crate::story_skip::stage_late_file(rf, late, work, t, |b| {
            let mut y: Byml = Byml::parse(b)?;
            row(&mut y, i)?;
            y.write()
        })?;
    }
    late.push(pose(rf)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn romfs() -> Option<Romfs> {
        let root: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from).filter(|p| p.join("Pack").is_dir())?;
        Romfs::open(&root).ok()
    }

    fn f32_at(b: &[u8], at: usize) -> f32 {
        f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_pick_builds_the_pickup_from_the_item_actor() {
        let p: Pick = pick();
        let (sp, l) = p.spec().unwrap();
        assert_eq!((sp.item.as_str(), sp.name.as_str()), (ACTOR, PACK));
        assert!(l.plain() && p.kit_spec().is_ok());
        assert_eq!(pick_of(ACTOR), Some(p.clone()));
        assert_eq!(by_pack(PACK), Some(p));
        assert!(pick_of(LIKE).is_none() && by_pack("Obj_Sword_Kokiri").is_none());
        assert_eq!((dry(ACTOR), dry("Item_Hookshot")), (LIKE, "Item_Hookshot"));
        assert_eq!((shape(ACTOR), shape(LIKE)), (SHAPE, LIKE));
        assert_eq!(size_peer("Model/Weapon_Sword_Master_Animation.anim.bfres.zs").as_deref(), Some("Model/Weapon_Sword_Kokiri_Animation.anim.bfres.zs"));
        assert_eq!(size_peer("Model/Weapon_Sword_Kokiri_Animation.anim.bfres.zs"), None);
        assert_eq!(pack_peer("Pack/Actor/Item_Sword_Master.pack.zs").as_deref(), Some("Pack/Actor/Item_Sword_Kokiri.pack.zs"));
        assert_eq!(pack_peer("Pack/Actor/Item_Sword_Kokiri.pack.zs"), None);
    }

    #[test]
    fn the_catalog_item_is_the_new_actor_and_every_pickup_spot_takes_it() {
        use crate::slice::key_spots as ks;
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        assert_eq!(d.item(ITEM).and_then(|i| i.actor.as_deref()), Some(ACTOR));
        assert_eq!(ks::resolve(&d, ITEM, None).unwrap(), pick());
        assert_eq!(ks::resolve_kit(&d, ITEM, None).unwrap(), pick());
        for at in [ks::Spot::Free, ks::Spot::Pot, ks::Spot::Skull] {
            assert!(ks::placeable(&d, ITEM, at), "{at:?}");
        }
        assert_eq!(crate::pickup_pack::lift::pick_of(PACK), Some(pick()));
        assert!(crate::shops::rules::class(&d, ITEM).is_some());
    }

    #[test]
    fn the_pose_is_the_kokiri_sword_s_under_the_new_name_and_size() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let raw: Vec<u8> = rf.read_zs(&pose_file(LIKE_POSE)).unwrap();
        let out: Vec<u8> = posed(&raw).unwrap();
        assert_eq!(out.len(), raw.len());
        let diff: Vec<usize> = (0..raw.len()).filter(|&i| raw[i] != out[i]).collect();
        let name: usize = raw.windows(LIKE_POSE.len()).position(|w| w == LIKE_POSE.as_bytes()).unwrap();
        let size: usize = raw.windows(12).position(|w| w == thrice(LIKE_SCALE).as_slice()).unwrap();
        assert!(diff.iter().all(|&i| (name..name + LIKE_POSE.len()).contains(&i) || (size..size + 12).contains(&i)), "{diff:?}");
        assert_eq!(&out[name..name + POSE.len()], POSE.as_bytes());
        assert_eq!([f32_at(&out, size), f32_at(&out, size + 4), f32_at(&out, size + 8)], [SCALE; 3]);
        // The stand itself, the turn that follows the size, is the Kokiri Sword's.
        assert_eq!(&out[size + 12..size + 40], &raw[size + 12..size + 40]);
        assert!(f32_at(&out, size + 12) < -1.5, "the blade no longer points up");
        assert!(posed(&out).is_err());
        let o: Out = pose(&mut rf).unwrap();
        assert_eq!(o.path, "Model/Weapon_Sword_Master_Animation.anim.bfres.zs");
        assert_eq!(rf.zs.decompress(&o.z).unwrap(), out);
        assert!(!rf.has(&o.path).unwrap(), "the game ships its own pose now, use it");
        // The pose moves the two bones the model has.
        let m: Vec<u8> = rf.read_zs("Model/Weapon_Sword_Master.Weapon_Sword_Master.bfres.zs").unwrap();
        for bone in ["Root", "Skl_Root"] {
            let b: Vec<u8> = [bone.as_bytes(), &[0u8]].concat();
            assert!(m.windows(b.len()).any(|w| w == b.as_slice()) && out.windows(b.len()).any(|w| w == b.as_slice()), "{bone}");
        }
        assert!(!m.windows(19).any(|w| w == b"LoadAttachAnim.flag"), "the model asks for attached animations now: ship them");
    }

    #[test]
    fn the_pack_is_the_kokiri_sword_item_with_the_master_sword_in_it() {
        let Some(mut rf) = romfs() else {
            return;
        };
        let like: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(LIKE)).unwrap()).unwrap();
        let sword: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(SWORD)).unwrap()).unwrap();
        let es: Vec<Entry> = pack(&like, &sword).unwrap();
        assert_eq!(es.len(), like.len());
        assert!(!es.iter().any(|e| e.name.contains("Kokiri")), "{:?}", es.iter().map(|e| &e.name).collect::<Vec<_>>());
        let a: Byml = byml(&es, &actor_file(ACTOR), ACTOR).unwrap();
        let was: Byml = byml(&like, &actor_file(LIKE), LIKE).unwrap();
        assert_eq!(a.root.get("$parent"), was.root.get("$parent"));
        assert_eq!(comp(&a, NAME_REF, ACTOR).unwrap(), "?ActorSystem/ActorName/Weapon_Sword_Master.engine__actor__ActorName.bgyml");
        for k in ["ASInfoRef", "ASRef", "PhysicsRef"] {
            assert_eq!(comp(&a, k, ACTOR).unwrap(), comp(&was, k, LIKE).unwrap(), "{k}");
        }
        // Every file the actor names is in the pack, and nothing the game shares was changed.
        for k in [MODEL_REF, ANIM_REF, POUCH_REF, TABLE_REF, "ASInfoRef", "PhysicsRef"] {
            let f: String = file_of(&comp(&a, k, ACTOR).unwrap(), ACTOR).unwrap();
            assert!(sarc::get(&es, &f).is_some(), "{k} {f}");
        }
        for e in &es {
            match sarc::get(&like, &e.name).or_else(|| sarc::get(&sword, &e.name)) {
                Some(x) => assert_eq!(x.data, e.data, "{}", e.name),
                None => assert!(e.name.contains(ACTOR), "{}", e.name),
            }
        }
        let info: Byml = byml(&es, &file_of(&comp(&a, MODEL_REF, ACTOR).unwrap(), ACTOR).unwrap(), ACTOR).unwrap();
        assert_eq!(info.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(SWORD));
        let anims: Byml = byml(&es, &file_of(&comp(&a, ANIM_REF, ACTOR).unwrap(), ACTOR).unwrap(), ACTOR).unwrap();
        assert_eq!(anims.root.get("AnimationResources"), Some(&model::list(Some(POSE))));
        let table: Byml = byml(&es, &file_of(&comp(&a, TABLE_REF, ACTOR).unwrap(), ACTOR).unwrap(), ACTOR).unwrap();
        let equip: Byml = byml(&es, &file_of(table.root.get(COMPONENTS).and_then(|c| c.get(EQUIP)).and_then(|v| v.as_str()).unwrap(), ACTOR).unwrap(), ACTOR).unwrap();
        assert_eq!(equip.root, Node::Map(vec![(ADULT.to_string(), s(&actor_path(SWORD)))]));
        let pouch: Byml = byml(&es, &pouch_file(ACTOR), ACTOR).unwrap();
        let old: Byml = byml(&like, &file_of(&comp(&was, POUCH_REF, LIKE).unwrap(), LIKE).unwrap(), LIKE).unwrap();
        assert_eq!(pouch.root.get(OFFSET).and_then(|o| o.get("Y")), Some(&Node::F32(HOLD)));
        assert_eq!(pouch.root.get("GetType"), old.root.get("GetType"));
        // The pickup builder finds the sword's identity through the name, as it does for the Kokiri Sword.
        let pool: crate::pickup_pack::closure::Pool = crate::pickup_pack::build::pool_of(&[es.clone()]).unwrap();
        let chain: crate::pickup_pack::closure::Chain = crate::pickup_pack::closure::chain(&pool, ACTOR).unwrap();
        let sp: crate::pickup_pack::Spec = pick().spec().unwrap().0;
        assert_eq!(crate::pickup_pack::actor::identity(&pool, &sp, &chain, &pouch_file(ACTOR)).unwrap(), SWORD);
    }

    /// A mod folder that holds what [`stage`] writes for the pack builders: the item actor's pack
    /// and the three tables with its rows.
    fn staged(rf: &mut Romfs, tag: &str) -> std::path::PathBuf {
        let base: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_master_sword_item_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let put = |rel: &str, raw: &[u8]| {
            let p: std::path::PathBuf = base.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, zs::compress_raw(raw, None).unwrap()).unwrap();
        };
        let like: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(LIKE)).unwrap()).unwrap();
        let sword: Vec<Entry> = sarc::parse(&rf.read_zs(&pack_of(SWORD)).unwrap()).unwrap();
        put(&pack_of(ACTOR), &sarc::write(&pack(&like, &sword).unwrap()).unwrap());
        for (i, t) in TABLES.iter().enumerate() {
            let mut y: Byml = rf.read_byml(t).unwrap();
            row(&mut y, i).unwrap();
            put(t, &y.write().unwrap());
        }
        base
    }

    #[test]
    fn the_pickup_the_skulltula_drop_and_the_shelf_build_from_the_item_actor() {
        use crate::pickup_pack::batch::{run, Job};
        use crate::pickup_pack::{Layers, Spec};
        let Some(mut rf) = romfs() else {
            return;
        };
        let root: std::path::PathBuf = std::path::PathBuf::from(ootrr_game::test_romfs::env_os().unwrap());
        let base: std::path::PathBuf = staged(&mut rf, "packs");
        let job = |(spec, l): (Spec, Layers), kit: bool| Job { spec, layers: Layers { spin: true, ..l }, kit };
        let jobs: Vec<Job> = vec![job(pick().spec().unwrap(), false), job(pick().hang_with().unwrap(), true)];
        // Without the mod the item actor is not there yet: the check reads its twin.
        assert!(run(&root, None, &jobs).is_err());
        let twins: Vec<Job> = jobs.iter().cloned().map(|j| Job { spec: Spec { item: dry(&j.spec.item).to_string(), ..j.spec }, ..j }).collect();
        run(&root, None, &twins).unwrap();
        let x: crate::pickup_persist::Extra = run(&root, Some(&base), &jobs).unwrap();
        let actors: Byml = Byml::parse(&rf.zs.decompress(&std::fs::read(base.join(ACTOR_INFO)).unwrap()).unwrap()).unwrap();
        for name in [PACK.to_string(), pick().hang()] {
            let es: &Vec<Entry> = &x.packs[&name];
            let a: Byml = byml(es, &actor_file(&name), &name).unwrap();
            assert_eq!(comp(&a, NAME_REF, &name).unwrap(), own_name_ref(SWORD), "{name}");
            let info: Byml = byml(es, &file_of(&comp(&a, MODEL_REF, &name).unwrap(), &name).unwrap(), &name).unwrap();
            assert_eq!(info.root.get("ModelProjectName").and_then(|v| v.as_str()), Some(SWORD), "{name}");
            let anims: Byml = byml(es, &file_of(&comp(&a, ANIM_REF, &name).unwrap(), &name).unwrap(), &name).unwrap();
            assert_eq!(anims.root.get("AnimationResources"), Some(&model::list(Some(POSE))), "{name}");
            let pouch: Byml = byml(es, &pouch_file(&name), &name).unwrap();
            assert_eq!(pouch.root.get(crate::pickup_pack::actor::POUCH_ACTOR).and_then(|v| v.as_str()), Some(actor_path(SWORD).as_str()), "{name}");
            let r: &Node = rows::find(&actors, &name).unwrap();
            assert_eq!(r.get(rows::ACTOR_NAME).and_then(|v| v.as_str()), Some(SWORD), "{name}");
            assert_eq!(r.get("AnimationResources"), Some(&model::list(Some(POSE))), "{name}");
        }
        // The pickup on the ground is raised by the blade's reach, as its twin model's row says.
        let info: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let mm: u32 = crate::pickup_pack::lift::of_row(&mut rf, rows::need(&info, SHAPE, ACTOR_INFO).unwrap(), &[POSE.to_string()]).unwrap();
        println!("the Master Sword pickup is lifted {mm} mm");
        assert!(mm > 0);
        assert_eq!(crate::pickup_pack::lift::Lifts::new(&rf, &info).unwrap().pack(PACK).unwrap(), Some(mm as f32 / 1000.0));
        let sh: crate::shelf::actor::Shelf = crate::shelf::actor::make(&mut rf, Some(&base), ACTOR, None, &crate::shelf::shelf_name(ACTOR, 10), 10).unwrap();
        assert_eq!(sh.who, SWORD);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_rows_join_every_table_sorted_as_the_master_sword() {
        let Some(mut rf) = romfs() else {
            return;
        };
        for (i, t) in TABLES.iter().enumerate() {
            let mut y: Byml = rf.read_byml(t).unwrap();
            let like: Node = rows::need(&y, LIKE, t).unwrap().clone();
            row(&mut y, i).unwrap();
            assert!(rows::sorted(&y).unwrap());
            let r: &Node = rows::find(&y, ACTOR).unwrap();
            let text = |k: &str| r.get(k).and_then(|v| v.as_str());
            match i {
                0 => {
                    let shape: &Node = rows::find(&y, SHAPE).unwrap();
                    assert_eq!((text(rows::ACTOR_NAME), text("FmdbName"), text("ModelProjectName")), (Some(SWORD), Some(SWORD), Some(SWORD)));
                    for k in ["ModelAabbMax", "ModelAabbMin", "PreActorRenderInfoHeapSize"] {
                        assert_eq!(r.get(k), shape.get(k), "{k}");
                    }
                    assert_eq!(r.get("AnimationResources"), Some(&model::list(Some(POSE))));
                    assert!(int(r, HEAP) >= int(shape, HEAP).max(int(&like, HEAP)) + HEAP_MARGIN as i64);
                    assert!(int(r, HEAP) <= PICKUP_HEAP.parse::<i64>().unwrap(), "the pickup heap must stay above the item's own");
                    assert_eq!(crate::pickup_pack::lift::below_of(r), crate::pickup_pack::lift::below_of(shape));
                }
                2 => {
                    assert_eq!(text(ADULT_ROW), Some(actor_path(SWORD).as_str()));
                    assert!(r.get(CHILD_ROW).is_none());
                    for k in ["PouchCategory", "PouchGetType", "PouchTabCategory", "IsAutoSaveAfterGet"] {
                        assert_eq!(r.get(k), like.get(k), "{k}");
                    }
                    assert!(rows::find(&y, SWORD).is_some(), "the sword's own pouch row is the one the item fills");
                }
                _ => assert_eq!(r, &rows::pouch_row(&like, ACTOR)),
            }
            assert!(row(&mut y, i).is_err());
        }
    }
}
