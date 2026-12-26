use std::collections::BTreeMap as BM;

use crate::ainb::{audit, retitle, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack as pk;
use crate::difficulty::ambush::{actor, list};
use crate::difficulty::banc_rails::{add, attach_only, build_rail, edit_static, ellipse_points, pick_hash, reference};
use crate::difficulty::extras::ROOM;
use crate::difficulty::fireballs::ANCHOR;
use crate::difficulty::hazard_data::{Hazard, HazardKind, Selection};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::PACK_DICT;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const SPIKE: &str = "Obj_MoveSpike_A_02";
pub const RAIL_SPIKE: &str = "Obj_MoveSpike_A_01";
pub const BLADE: &str = "Obj_ShadowTemple_RotateBlade_A_01";
pub const FIRE_WALL: &str = "Obj_FireWallTrap_A_01";
pub const FAKE_FIRE_WALL: &str = "Obj_FireWallTrap_Fake";
pub const FLOOR_SPIKES: &str = "WallSpike";
pub const SEED: &str = "ootrr extra hazards";
pub const CIRCLE_EPS: f32 = 0.05;
pub const OVAL_POINTS: usize = 16;

const FIRE_WALL_PACK: &str = "Pack/Actor/Obj_FireWallTrap_A_01.pack.zs";
const FIRE_WALL_BASE_AI: &str = "AI/Obj_FireWallTrap_A_01.root.ainb";
const FIRE_WALL_TABLE: &str = "GameParameter/GameParameterTable/Obj_FireTemple_FireWallTrap_A_01.engine__actor__GameParameterTable.bgyml";
const FIRE_WALL_PARAM: &str = "GameParameter/FireWallTrapParam/Obj_FireTemple_FireWallTrap_A_01.game__object__FireWallTrapParam.bgyml";
const FAKE_FIRE_WALL_AI: &str = "AI/Obj_FireWallTrap_Fake.root.ainb";
const FAKE_FIRE_WALL_AI_INFO: &str = "AI/AIInfo/Obj_FireWallTrap_Fake.engine__actor__AIInfo.bgyml";
const FAKE_FIRE_WALL_TABLE: &str = "GameParameter/GameParameterTable/Obj_FireWallTrap_Fake.engine__actor__GameParameterTable.bgyml";
const FAKE_FIRE_WALL_PARAM: &str = "GameParameter/FireWallTrapParam/Obj_FireWallTrap_Fake.game__object__FireWallTrapParam.bgyml";
const FAKE_FIRE_WALL_PHYSICS: &str = "Component/Physics/Obj_FireWallTrap_Fake.engine__component__PhysicsParam.bgyml";
const FAKE_FIRE_WALL_CTRL_SET: &str = "Phive/ControllerSetParam/Obj_FireWallTrap_Fake.phive__ControllerSetParam.bgyml";
const FAKE_FIRE_WALL_BODY: &str = "Phive/RigidBodyEntityParam/Obj_FireWallTrap_Fake_Body.phive__RigidBodyEntityParam.bgyml";
const F32_KIND: usize = 2;
const F32_PROP_SIZE: usize = 12;

pub fn sources() -> Vec<String> {
    [SPIKE, RAIL_SPIKE, BLADE, FIRE_WALL, FLOOR_SPIKES].iter().map(|k| format!("Pack/Actor/{k}.pack.zs")).collect()
}

fn set_f32_param(a: &mut Ainb, el: usize, name: &str, val: f32) -> Res<bool> {
    let raw: [u8; 4] = val.to_le_bytes();
    if let Some(g) = a.find_in(el, F32_KIND, name) {
        a.set_in_val(F32_KIND, g, &raw)?;
        return Ok(true);
    }
    let (b, n): (usize, usize) = (a.params[el].pe[F32_KIND][0] as usize, a.params[el].pe[F32_KIND][1] as usize);
    for g in b..b + n {
        if a.prop_name(F32_KIND, g) == Some(name) {
            let o: usize = g * F32_PROP_SIZE + 8;
            let dst: &mut [u8] = a.props[F32_KIND].get_mut(o..o + 4).ok_or(E::Format("hazards: fake flame wall prop out of range"))?;
            dst.copy_from_slice(&raw);
            return Ok(true);
        }
    }
    Ok(false)
}

fn build_fake_flame_wall_ai(base_raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(base_raw)?;
    retitle(&mut a, &format!("{FAKE_FIRE_WALL}.root"));
    let mut patched_burn: usize = 0;
    for el in a.find_els("SelectorFireWallTrapPlayerDistanceSelectBurnState") {
        if set_f32_param(&mut a, el, "BurnDistance", 0.0)? {
            patched_burn += 1;
        }
    }
    if patched_burn == 0 {
        return Err(E::Format("hazards: fake flame wall BurnDistance node missing"));
    }
    let mut patched_phys: usize = 0;
    for el in a.find_els("ExecuteFireTrapAddRemovePhycial") {
        let len_ok: bool = set_f32_param(&mut a, el, "AddRigidBodyPlayerLength", -100.0)?;
        let anti_ok: bool = set_f32_param(&mut a, el, "RemoveRigidBodyAntiChatteringLength", 0.0)?;
        if len_ok && anti_ok {
            patched_phys += 1;
        }
    }
    if patched_phys == 0 {
        return Err(E::Format("hazards: fake flame wall physical node missing"));
    }
    let issues: Vec<String> = audit(&a);
    if !issues.is_empty() {
        return Err(E::Msg(format!("hazards: fake flame wall AI audit failed: {}", issues.join(", "))));
    }
    a.write()
}

fn name_path_entry(name: &str, file_path: &str) -> Node {
    let mut m: Node = Node::Map(Vec::new());
    m.set("FilePath", Node::Str(file_path.to_string()));
    m.set("Name", Node::Str(name.to_string()));
    m
}

fn build_fake_flame_wall_pack(base: &[Entry]) -> Res<Vec<Entry>> {
    let mut es: Vec<Entry> = base.to_vec();
    let ai_entry: &Entry = sarc::get(base, FIRE_WALL_BASE_AI).ok_or(E::Format("hazards: Obj_FireWallTrap_A_01 has no root AI"))?;
    let ai_bytes: Vec<u8> = build_fake_flame_wall_ai(&ai_entry.data)?;
    let mut ai_info_root: Node = Node::Map(Vec::new());
    ai_info_root.set("$parent", Node::Str("Work/AI/AIInfo/Obj_FireTemple_FireWallTrap_A_01.engine__actor__AIInfo.gyml".to_string()));
    ai_info_root.set("RootAIRef", Node::Str(format!("Work/AI/Root/{FAKE_FIRE_WALL}.root.ain")));
    let ai_info_bytes: Vec<u8> = Byml { root: ai_info_root, version: 7, big: false }.write()?;
    let ap_bytes: Vec<u8> = pk::actor_param_with(
        FIRE_WALL,
        &[
            ("AIInfoRef", format!("?{FAKE_FIRE_WALL_AI_INFO}")),
            ("GameParameterTableRef", format!("?{FAKE_FIRE_WALL_TABLE}")),
            ("PhysicsRef", format!("?{FAKE_FIRE_WALL_PHYSICS}")),
        ],
    )?;
    let table_entry: &Entry = sarc::get(base, FIRE_WALL_TABLE).ok_or(E::Format("hazards: Obj_FireWallTrap_A_01 has no GameParameterTable"))?;
    let mut table: Byml = Byml::parse(&table_entry.data)?;
    let comps: &mut Node = table.root.get_mut("Components").ok_or(E::Format("hazards: FireWallTrap GameParameterTable has no Components"))?;
    comps.set("FireWallTrapParam", Node::Str(format!("?{FAKE_FIRE_WALL_PARAM}")));
    let table_bytes: Vec<u8> = table.write()?;
    let gp_entry: &Entry = sarc::get(base, FIRE_WALL_PARAM).ok_or(E::Format("hazards: Obj_FireWallTrap_A_01 has no FireWallTrapParam"))?;
    let mut gp: Byml = Byml::parse(&gp_entry.data)?;
    gp.root.set("BurnDistance", Node::F32(0.0));
    let gp_bytes: Vec<u8> = gp.write()?;

    let mut phys_root: Node = Node::Map(Vec::new());
    phys_root.set("$parent", Node::Str("Work/Component/Physics/Obj_FireWallTrap_A_02.engine__component__PhysicsParam.gyml".to_string()));
    phys_root.set("ControllerSetPath", Node::Str("Work/Phive/ControllerSetParam/Obj_FireWallTrap_Fake.phive__ControllerSetParam.gyml".to_string()));
    let phys_bytes: Vec<u8> = Byml { root: phys_root, version: 7, big: false }.write()?;

    let mut ctrl_root: Node = Node::Map(Vec::new());
    ctrl_root.set("$parent", Node::Str("Work/Phive/ControllerSetParam/Obj_FireWallTrap_A_02.phive__ControllerSetParam.gyml".to_string()));
    ctrl_root.set(
        "RigidBodyEntityNamePathAry",
        Node::Arr(vec![
            name_path_entry("Physical", "Work/Phive/RigidBodyEntityParam/Obj_FireWallTrap_Fake_Body.phive__RigidBodyEntityParam.gyml"),
            name_path_entry("PhysicalNaviSweepOut", "Work/Phive/RigidBodyEntityParam/Obj_FireWall_Body_NaviSweepOut.phive__RigidBodyEntityParam.gyml"),
            name_path_entry("StaticCutting", "Work/Phive/RigidBodyEntityParam/Obj_FireTemple_FireWallTrap_A_01_StaticCutting.phive__RigidBodyEntityParam.gyml"),
        ]),
    );
    let ctrl_bytes: Vec<u8> = Byml { root: ctrl_root, version: 7, big: false }.write()?;

    let mut body_root: Node = Node::Map(Vec::new());
    body_root.set("$parent", Node::Str("Work/Phive/RigidBodyEntityParam/Obj_FireWall_Body.phive__RigidBodyEntityParam.gyml".to_string()));
    body_root.set("EnableLayerHitMask", Node::Str("NoHit".to_string()));
    let body_bytes: Vec<u8> = Byml { root: body_root, version: 7, big: false }.write()?;

    sarc::set(&mut es, &pk::actor_file(FAKE_FIRE_WALL), ap_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_AI_INFO, ai_info_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_AI, ai_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_TABLE, table_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_PARAM, gp_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_PHYSICS, phys_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_CTRL_SET, ctrl_bytes);
    sarc::set(&mut es, FAKE_FIRE_WALL_BODY, body_bytes);
    Ok(es)
}

pub fn stage_fake_flame_wall(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<pk::Made> {
    if rf.has(&pk::pack_of(FAKE_FIRE_WALL))? {
        return Err(E::Msg(format!("hazards: the game already ships {FAKE_FIRE_WALL}")));
    }
    let mut m: pk::Made = pk::Made::default();
    let mut t: pk::Tables = pk::Tables::load(rf, have)?;
    let bz: Vec<u8> = pk::read_z(rf, have, FIRE_WALL_PACK)?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let es: Vec<Entry> = build_fake_flame_wall_pack(&base)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let own: String = pk::actor_file(FAKE_FIRE_WALL);
    for p in [
        own.as_str(),
        FAKE_FIRE_WALL_AI_INFO,
        FAKE_FIRE_WALL_AI,
        FAKE_FIRE_WALL_TABLE,
        FAKE_FIRE_WALL_PARAM,
        FAKE_FIRE_WALL_PHYSICS,
        FAKE_FIRE_WALL_CTRL_SET,
        FAKE_FIRE_WALL_BODY,
    ] {
        let len: usize = sarc::get(&es, p).ok_or_else(|| E::Msg(format!("hazards: missing {p}")))?.data.len();
        m.sizes.push((p.to_string(), file_size(rst, &near, p, len)?));
    }
    pk::grown(&mut m, rst, &es, &[&base]);
    pk::packed(&mut m, FAKE_FIRE_WALL, &raw, pid)?;
    pk::rows_as("hazards", &mut t.info, &mut t.game, FIRE_WALL, FAKE_FIRE_WALL, braw.len(), raw.len())?;
    if !t.tag.tags_of(FIRE_WALL).is_empty() {
        pk::tags_as("hazards", &mut t.tag, FIRE_WALL, FAKE_FIRE_WALL)?;
    }
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write_fake_flame_wall(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) -> Res<usize> {
    pk::write_staged(rf, pk, rst, "hazards: no size table", stage_fake_flame_wall)
}

pub fn place(y: &mut Byml, raws: &[&[u8]], entries: &[&Hazard]) -> Res<usize> {
    let mut taken: Vec<u64> = Vec::new();
    for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
        taken.extend(hash_of(a));
    }
    for r in y.root.get("Rails").and_then(|r| r.as_arr()).unwrap_or(&[]) {
        taken.extend(hash_of(r));
        for pt in r.get("Points").and_then(|p| p.as_arr()).unwrap_or(&[]) {
            taken.extend(hash_of(pt));
        }
    }
    let mut made: Vec<Node> = Vec::new();
    let mut rails: Vec<Node> = Vec::new();
    for s in entries {
        let h: u64 = pick_hash(raws, &mut taken, &format!("{SEED} {}", s.id));
        match s.kind {
            HazardKind::SlidingSpike { start, end, speed, reverse } => {
                let pts: [[f32; 3]; 2] = if reverse { [end, start] } else { [start, end] };
                let mut idx: usize = 0;
                let (rh, rail): (u64, Node) = build_rail(&pts, false, &mut || {
                    let out: u64 = pick_hash(raws, &mut taken, &format!("{SEED} {} rail {idx}", s.id));
                    idx += 1;
                    out
                });
                let mut sp: Node = actor(RAIL_SPIKE, h, pts[0], [0.0; 3]);
                let mut dynm: Node = Node::Map(Vec::new());
                if let Some(r) = s.room {
                    dynm.set(ROOM, Node::I32(r));
                }
                dynm.set("MoveSpeed", Node::F32(speed));
                sp.set("Dynamic", dynm);
                attach_only(&mut sp, rh);
                made.push(sp);
                rails.push(rail);
            }
            HazardKind::OrbitSpike { center, radius_x, radius_z, yaw, speed, reverse } => {
                if (radius_x - radius_z).abs() < CIRCLE_EPS {
                    let (sy, cy): (f32, f32) = yaw.sin_cos();
                    let start: [f32; 3] = [center[0] + radius_x * cy, center[1], center[2] - radius_x * sy];
                    let ah: u64 = pick_hash(raws, &mut taken, &format!("{SEED} {} anchor", s.id));
                    let mut sp: Node = actor(SPIKE, h, start, [0.0; 3]);
                    let mut dynm: Node = Node::Map(Vec::new());
                    if let Some(r) = s.room {
                        dynm.set(ROOM, Node::I32(r));
                    }
                    dynm.set("IsReverseMove", Node::Bool(reverse));
                    dynm.set("MoveSpeed", Node::F32(speed));
                    sp.set("Dynamic", dynm);
                    sp.set("Links", Node::Arr(vec![reference(h, ah)]));
                    let mut an: Node = actor(ANCHOR, ah, center, [0.0; 3]);
                    if let Some(r) = s.room {
                        let mut adyn: Node = Node::Map(Vec::new());
                        adyn.set(ROOM, Node::I32(r));
                        an.set("Dynamic", adyn);
                    }
                    made.push(sp);
                    made.push(an);
                } else {
                    let mut pts: Vec<[f32; 3]> = ellipse_points(center, radius_x, radius_z, yaw, OVAL_POINTS);
                    if reverse {
                        pts[1..].reverse();
                    }
                    let mut idx: usize = 0;
                    let (rh, rail): (u64, Node) = build_rail(&pts, true, &mut || {
                        let out: u64 = pick_hash(raws, &mut taken, &format!("{SEED} {} rail {idx}", s.id));
                        idx += 1;
                        out
                    });
                    let mut sp: Node = actor(RAIL_SPIKE, h, pts[0], [0.0; 3]);
                    let mut dynm: Node = Node::Map(Vec::new());
                    if let Some(r) = s.room {
                        dynm.set(ROOM, Node::I32(r));
                    }
                    dynm.set("MoveSpeed", Node::F32(speed));
                    sp.set("Dynamic", dynm);
                    attach_only(&mut sp, rh);
                    made.push(sp);
                    rails.push(rail);
                }
            }
            HazardKind::FlameWall { pos, yaw, fake } => {
                let kind_name: &str = if fake { FAKE_FIRE_WALL } else { FIRE_WALL };
                let mut fw: Node = actor(kind_name, h, pos, [0.0, yaw, 0.0]);
                if let Some(r) = s.room {
                    let mut dynm: Node = Node::Map(Vec::new());
                    dynm.set(ROOM, Node::I32(r));
                    fw.set("Dynamic", dynm);
                }
                made.push(fw);
            }
            HazardKind::SpinningBlade { pos, speed } => {
                let mut bl: Node = actor(BLADE, h, pos, [0.0; 3]);
                let mut dynm: Node = Node::Map(Vec::new());
                if let Some(r) = s.room {
                    dynm.set(ROOM, Node::I32(r));
                }
                dynm.set("RotateSpeed", Node::F32(speed));
                bl.set("Dynamic", dynm);
                made.push(bl);
            }
            HazardKind::FloorSpikes { pos, yaw, scale } => {
                let half: f32 = 2.0 * scale;
                let tr: [f32; 3] = [pos[0] + half * yaw.sin(), pos[1], pos[2] + half * yaw.cos()];
                let mut sp: Node = actor(FLOOR_SPIKES, h, tr, [-std::f32::consts::FRAC_PI_2, yaw, 0.0]);
                if (scale - 1.0).abs() > 1e-4 {
                    sp.set("Scale", Node::Arr(vec![Node::F32(scale), Node::F32(scale), Node::F32(scale)]));
                }
                let mut phive_place: Node = Node::Map(Vec::new());
                phive_place.set("ID", Node::U64(h));
                let mut phive: Node = Node::Map(Vec::new());
                phive.set("Placement", phive_place);
                sp.set("Phive", phive);
                if let Some(r) = s.room {
                    let mut dynm: Node = Node::Map(Vec::new());
                    dynm.set(ROOM, Node::I32(r));
                    sp.set("Dynamic", dynm);
                }
                made.push(sp);
            }
            _ => continue,
        }
    }
    let count: usize = made.len();
    list(y, "Actors")?.extend(made);
    if !rails.is_empty() {
        add(&mut y.root, rails);
    }
    Ok(count)
}

fn banc_layer(kind: &HazardKind) -> Option<&'static str> {
    match kind {
        HazardKind::SlidingSpike { .. }
        | HazardKind::OrbitSpike { .. }
        | HazardKind::FlameWall { .. }
        | HazardKind::SpinningBlade { .. } => Some("Static"),
        HazardKind::FloorSpikes { .. } => Some("Dynamic"),
        _ => None,
    }
}

pub fn stage(rf: &mut Romfs, have: Have, sel: &Selection) -> Res<Vec<Out>> {
    let mut by_file: BM<String, Vec<&Hazard>> = BM::new();
    for h in &sel.hazards {
        if let Some(layer) = banc_layer(&h.kind) {
            for map in &h.maps {
                by_file.entry(h.banc_file(map, layer)).or_default().push(h);
            }
        }
    }
    let mut outs: Vec<Out> = Vec::new();
    for (path, entries) in by_file {
        outs.push(edit_static(rf, have, &path, |y, raws| {
            place(y, raws, &entries)?;
            Ok(())
        })?);
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet as BS;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::difficulty::ambush::{text, vec3};
    use crate::difficulty::hazard_data::{data, select};

    fn dump() -> Option<PB> {
        std::env::var("OOTRR_ROMFS").ok().map(PB::from).filter(|p| p.join("Banc").is_dir())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn feat_hazards_places_all_dungeon_hazards_with_valid_links_and_rooms() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sel: Selection = select(data().unwrap(), 100, "seed");
        let mut by_file: BM<String, Vec<&Hazard>> = BM::new();
        for h in &sel.hazards {
            if let Some(layer) = banc_layer(&h.kind) {
                for map in &h.maps {
                    by_file.entry(h.banc_file(map, layer)).or_default().push(h);
                }
            }
        }
        let outs: Vec<Out> = stage(&mut rf, &none, &sel).unwrap();
        assert_eq!(outs.len(), by_file.len());
        for o in &outs {
            let entries: &[&Hazard] = &by_file[&o.path];
            let mut want_rooms: Vec<Option<i32>> = Vec::new();
            for h in entries {
                want_rooms.push(h.room);
                if let HazardKind::OrbitSpike { radius_x, radius_z, .. } = h.kind {
                    if (radius_x - radius_z).abs() < CIRCLE_EPS {
                        want_rooms.push(h.room);
                    }
                }
            }
            let was: Byml = Byml::parse(&rf.zs.decompress(&rf.read(&o.path).unwrap()).unwrap()).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let w_acts: &[Node] = was.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
            let n_acts: &[Node] = now.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
            let added: &[Node] = &n_acts[w_acts.len()..];
            assert_eq!(added.len(), want_rooms.len(), "{}", o.path);
            let mut hashes: BS<u64> = BS::new();
            for a in n_acts {
                let h: u64 = hash_of(a).unwrap();
                assert!(hashes.insert(h), "duplicate hash {h} in {}", o.path);
            }
            for (a, want_room) in added.iter().zip(&want_rooms) {
                let got_room: Option<&Node> = a.get("Dynamic").and_then(|d| d.get(ROOM));
                match want_room {
                    Some(r) => assert_eq!(got_room, Some(&Node::I32(*r)), "room mismatch in {}", o.path),
                    None => assert!(got_room.is_none(), "unexpected room index in {}", o.path),
                }
                if text(a, "Gyaml") == SPIKE {
                    let links: &[Node] = a.get("Links").and_then(|l| l.as_arr()).unwrap();
                    assert_eq!(links.len(), 1);
                    let dst: u64 = match links[0].get("Dst") {
                        Some(Node::U64(v)) => *v,
                        _ => panic!("bad Dst"),
                    };
                    assert!(added.iter().any(|x| hash_of(x) == Some(dst) && text(x, "Gyaml") == ANCHOR));
                }
            }
        }
    }

    #[test]
    fn feat_hazards_fake_flame_wall_keeps_all_shared_vanilla_entries_byte_identical() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let made: pk::Made = stage_fake_flame_wall(&mut rf, &none, &rst).unwrap();
        let base_entries: Vec<Entry> = sarc::parse(&rf.read_zs(FIRE_WALL_PACK).unwrap()).unwrap();
        let fake_out: &Out = made.outs.iter().find(|o| o.path == pk::pack_of(FAKE_FIRE_WALL)).unwrap();
        let fake_entries: Vec<Entry> = sarc::parse(&rf.zs.decompress(&fake_out.z).unwrap()).unwrap();
        for base_e in &base_entries {
            let fake_e: &Entry = sarc::get(&fake_entries, &base_e.name).unwrap();
            assert_eq!(fake_e.data, base_e.data, "shared entry modified: {}", base_e.name);
        }
        let own_actor: String = pk::actor_file(FAKE_FIRE_WALL);
        for p in [own_actor.as_str(), FAKE_FIRE_WALL_AI_INFO, FAKE_FIRE_WALL_AI, FAKE_FIRE_WALL_TABLE, FAKE_FIRE_WALL_PARAM] {
            assert!(sarc::get(&base_entries, p).is_none(), "expected new path {p}");
            assert!(sarc::get(&fake_entries, p).is_some(), "missing new path {p}");
            assert!(made.sizes.iter().any(|(k, _)| k == p), "missing RST size for {p}");
        }
        assert!(made.sizes.iter().any(|(k, _)| k == &pk::pack_of(FAKE_FIRE_WALL)));
        let ap: Byml = Byml::parse(&sarc::get(&fake_entries, &own_actor).unwrap().data).unwrap();
        assert_eq!(ap.root.get("Components").and_then(|c| c.get("GameParameterTableRef")), Some(&Node::Str(format!("?{FAKE_FIRE_WALL_TABLE}"))));
        let tbl: Byml = Byml::parse(&sarc::get(&fake_entries, FAKE_FIRE_WALL_TABLE).unwrap().data).unwrap();
        assert_eq!(tbl.root.get("Components").and_then(|c| c.get("FireWallTrapParam")), Some(&Node::Str(format!("?{FAKE_FIRE_WALL_PARAM}"))));
        let gp: Byml = Byml::parse(&sarc::get(&fake_entries, FAKE_FIRE_WALL_PARAM).unwrap().data).unwrap();
        assert_eq!(gp.root.get("BurnDistance"), Some(&Node::F32(0.0)));
    }

    #[test]
    fn feat_hazards_stages_sliding_oval_rotated_flame_and_overworld_traps() {
        let Some(root) = dump() else { return };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sel: Selection = Selection {
            pct: 100,
            total: 4,
            hazards: vec![
                Hazard {
                    id: "test_slide".to_string(),
                    maps: vec!["SpiritTemple".to_string()],
                    dir: None,
                    room: Some(0),
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::SlidingSpike { start: [-4.5, 100.25, 1.5], end: [4.5, 100.25, 1.5], speed: 6.0, reverse: false },
                },
                Hazard {
                    id: "test_oval".to_string(),
                    maps: vec!["SpiritTemple".to_string()],
                    dir: None,
                    room: Some(0),
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::OrbitSpike { center: [0.0, 100.25, -4.5], radius_x: 3.5, radius_z: 1.8, yaw: 0.4, speed: 6.0, reverse: true },
                },
                Hazard {
                    id: "test_ow_wall".to_string(),
                    maps: vec!["HyruleField_Adult".to_string()],
                    dir: Some("HyruleField".to_string()),
                    room: None,
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::FlameWall { pos: [-28.0, 148.2, 120.0], yaw: 1.25, fake: false },
                },
                Hazard {
                    id: "test_ow_blade".to_string(),
                    maps: vec!["HyruleField_Adult".to_string()],
                    dir: Some("HyruleField".to_string()),
                    room: None,
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::SpinningBlade { pos: [-24.0, 148.2, 120.0], speed: 48.0 },
                },
                Hazard {
                    id: "test_fake_wall".to_string(),
                    maps: vec!["HyruleField_Adult".to_string()],
                    dir: Some("HyruleField".to_string()),
                    room: None,
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::FlameWall { pos: [-20.0, 148.2, 120.0], yaw: 0.5, fake: true },
                },
                Hazard {
                    id: "test_floor_spikes".to_string(),
                    maps: vec!["HyruleField_Adult".to_string()],
                    dir: Some("HyruleField".to_string()),
                    room: None,
                    can_be_used: true,
                    cannot_be_used_reason: None,
                    note: None,
                    playtest: None,
                    kind: HazardKind::FloorSpikes { pos: [-16.0, 148.2, 120.0], yaw: 1.57, scale: 0.75 },
                },
            ],
            dmt_boulders: false,
        };
        let outs: Vec<Out> = stage(&mut rf, &none, &sel).unwrap();
        assert_eq!(outs.len(), 3);
        let spirit: &Out = outs.iter().find(|o| o.path.contains("SpiritTemple")).unwrap();
        let s_now: Byml = Byml::parse(&rf.zs.decompress(&spirit.z).unwrap()).unwrap();
        let s_rails: &[Node] = s_now.root.get("Rails").and_then(|r| r.as_arr()).unwrap();
        assert!(s_rails.iter().any(|r| r.get("IsClosed") == Some(&Node::Bool(false)) && r.get("Points").and_then(|p| p.as_arr()).map(|p| p.len()) == Some(2)));
        assert!(s_rails.iter().any(|r| r.get("IsClosed") == Some(&Node::Bool(true)) && r.get("Points").and_then(|p| p.as_arr()).map(|p| p.len()) == Some(OVAL_POINTS)));

        let hf: &Out = outs.iter().find(|o| o.path.contains("HyruleField_Adult_Static")).unwrap();
        let h_now: Byml = Byml::parse(&rf.zs.decompress(&hf.z).unwrap()).unwrap();
        let h_acts: &[Node] = h_now.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
        let added: &[Node] = &h_acts[h_acts.len() - 3..];
        assert_eq!(text(&added[0], "Gyaml"), FIRE_WALL);
        assert_eq!(vec3(&added[0], "Rotate"), Some([0.0, 1.25, 0.0]));
        assert!(added[0].get("Dynamic").is_none());
        assert_eq!(text(&added[1], "Gyaml"), BLADE);
        assert!(added[1].get("Dynamic").and_then(|d| d.get(ROOM)).is_none());
        assert_eq!(added[1].get("Dynamic").and_then(|d| d.get("RotateSpeed")), Some(&Node::F32(48.0)));
        assert_eq!(text(&added[2], "Gyaml"), FAKE_FIRE_WALL);
        assert_eq!(vec3(&added[2], "Rotate"), Some([0.0, 0.5, 0.0]));

        let hf_dyn: &Out = outs.iter().find(|o| o.path.contains("HyruleField_Adult_Dynamic")).unwrap();
        let hd_now: Byml = Byml::parse(&rf.zs.decompress(&hf_dyn.z).unwrap()).unwrap();
        let hd_acts: &[Node] = hd_now.root.get("Actors").and_then(|a| a.as_arr()).unwrap();
        let spike: &Node = hd_acts.last().unwrap();
        assert_eq!(text(spike, "Gyaml"), FLOOR_SPIKES);
        assert_eq!(vec3(spike, "Rotate"), Some([-std::f32::consts::FRAC_PI_2, 1.57, 0.0]));
        assert_eq!(vec3(spike, "Scale"), Some([0.75, 0.75, 0.75]));
        assert_eq!(spike.get("Phive").and_then(|p| p.get("Placement")).and_then(|p| p.get("ID")), spike.get("Hash"));

        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let made: pk::Made = stage_fake_flame_wall(&mut rf, &none, &rst).unwrap();
        let pack_out: &Out = made.outs.iter().find(|o| o.path == pk::pack_of(FAKE_FIRE_WALL)).unwrap();
        let fake_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&pack_out.z).unwrap()).unwrap();
        let fake_body: Byml = Byml::parse(&sarc::get(&fake_es, FAKE_FIRE_WALL_BODY).unwrap().data).unwrap();
        assert_eq!(fake_body.root.get("EnableLayerHitMask"), Some(&Node::Str("NoHit".to_string())));
        let real_body: Byml = Byml::parse(&sarc::get(&fake_es, "Phive/RigidBodyEntityParam/Obj_FireWall_Body.phive__RigidBodyEntityParam.bgyml").unwrap().data).unwrap();
        assert_eq!(real_body.root.get("EnableLayerHitMask"), Some(&Node::Str("HitOnlyPlayer".to_string())));
    }
}
