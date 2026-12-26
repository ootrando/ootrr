use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::f32::consts::TAU;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, retitle, Ainb, Plug};
use crate::byml::{Byml, Node};
use crate::custom_enemies::pack as pk;
use super::enemy_presence::{presence as pr, KEY as PK};
use super::spawner_presence::soul_of as so;
use crate::difficulty::ambush::{actor, euler, floats, link, list, text, vec3};
use crate::difficulty::banc_rails::{edit_static, pick_hash, reference};
use crate::difficulty::extras::ROOM;
use crate::enemy_rando::data as ed;
use crate::enemy_souls::Mode as SM;
use crate::difficulty::gates::{id_for, AREA, AREA_NODE, BOOL, CREATE, DELETE, GRAPH as SOURCE, HIT_NODE, INT, NAME, POINTER, RESPAWN, SHARED, STR};
use crate::gerudo_card::AND as AND_NODE;
use crate::difficulty::hazard_data::{Hazard, HazardKind, Selection};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::modpack::Pack;
use crate::murmur::murmur3_32;
use crate::pickup_pack::sizes::file_size;
use crate::pickup_pack::PACK_DICT;
use crate::placement::hash_of;
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;

pub const MANAGER: &str = "Obj_FallingRockManager_A_04";
pub const RANDOM_MANAGER: &str = "Obj_FallingRockManager_RandomStorm";
pub const NODE: &str = "ActorLogicFallingRockManager";
pub const ANCHOR: &str = "DestinationAnchor";
pub const PREFIX: &str = "Hazard_FireballStorm_";
pub const SEED: &str = "ootrr fireball storms";
pub const LIFT: f32 = 0.5;
pub const SLUG: &str = "Enemy_TorchSlug";
const CLOUD: &str = "EftLoc_DeathMountain_Cloud_Far_00";
const RED_CLOUD: &str = "EftLoc_DeathMountain_CloudRed_Far_00";
const ERUPT: &[&str] = &["HyruleField_Child", "HyruleCastle"];
const WEATHER_NODE: &str = "HoldWmSetWeather";
const ASH_WEATHER: &str = "Work/WorldMgr/ResWeatherInfluenceParam/Cloudy_Ash.game__wm__ResWeatherInfluenceParam.gyml";
const BASE_PACK: &str = "Pack/Actor/Obj_FallingRockManager_A_04.pack.zs";
const BASE_AI: &str = "AI/Obj_FallingRockManager_A_04.root.ainb";
const BASE_BB_INFO: &str = "Component/Blackboard/BlackboardInfo/Obj_FallingRockManager_A_04.engine__component__BlackboardInfo.bgyml";
const BASE_BB_TABLE: &str = "Component/Blackboard/BlackboardParamTable/Obj_FallingRockManager_A_04.engine__component__BlackboardParamTable.bgyml";
const BASE_HOLDER: &str = "Component/ActorHolderParam/Obj_FallingRockManager_A_04.game__component__ActorHolderParam.bgyml";
const STORM_RADIUS_KEY: &str = "StormRadius";
const RAND_INTERVAL_KEY: &str = "RandomIntervalFrame";
const VOLLEY_MIN_KEY: &str = "VolleyMin";
const VOLLEY_MAX_KEY: &str = "VolleyMax";
const VOLLEY_IDX_KEY: &str = "VolleyIdx";
const VOLLEY_TARGET_KEY: &str = "VolleyTarget";
const EXTRA_HEAP: i32 = 0x10000;
pub const DEFAULT_POOL_SIZE: u32 = 10;
pub const DEFAULT_POOL_JITTER: u32 = 5;
pub const MAX_POOL_SIZE: u32 = 25;
const LAUNCH_DIST: f32 = 180.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub module: String,
    pub graph: String,
    pub manager: String,
    pub area: String,
}

pub fn sources() -> Vec<String> {
    vec![SOURCE.to_string(), format!("Pack/Actor/{SLUG}.pack.zs"), format!("Pack/Actor/{RED_CLOUD}.pack.zs")]
}

pub fn plan(id: &str) -> Plan {
    let manager: String = id_for(MANAGER, &format!("{SEED} {id} manager"), &[]);
    let area: String = id_for(AREA, &format!("{SEED} {id} area"), &[manager.clone()]);
    let tag: u32 = murmur3_32(format!("{SEED} {id} module").as_bytes(), 0) & 0xffff;
    let name: String = format!("{PREFIX}{id}_{tag:04x}");
    Plan { module: format!("Logic/Module/{PREFIX}{id}/{name}.logic.module.ain"), graph: format!("Logic/{name}.logic.module.ainb"), manager, area }
}

pub fn graph(raw: &[u8], id: &str) -> Res<Out> {
    let p: Plan = plan(id);
    let mut a: Ainb = Ainb::parse(raw)?;
    for node_id in [&p.manager, &p.area] {
        if (0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(node_id.as_str())) {
            return Err(E::Msg(format!("fireball storms: the graph already has a node named {node_id}")));
        }
    }
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let area_name: Vec<u8> = a.pool.add(&p.area).to_le_bytes().to_vec();
    let manager_name: Vec<u8> = a.pool.add(&p.manager).to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();
    let weather_res: Vec<u8> = a.pool.add(ASH_WEATHER).to_le_bytes().to_vec();
    let seed_a: String = format!("{SEED} {id} area node");
    let seed_h: String = format!("{SEED} {id} hit");
    let seed_i: String = format!("{SEED} {id} inside");
    let seed_m: String = format!("{SEED} {id} manager node");
    let seed_w: String = format!("{SEED} {id} weather");
    let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
        .prop(STR, "AddLayer", empty)
        .prop(STR, NAME, area_name)
        .prop(STR, "Layer", player.clone())
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero.clone())
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .out_ptr("SensorHitInfo", POINTER);
    area.role = QUERY;
    let area_at: usize = a.add_node(&area)?;
    let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
        .prop(BOOL, "NoEventPause", zero.clone())
        .idle(INT, "ActorNum", one.clone())
        .idle(BOOL, "IsRecordContactActorLink", zero.clone())
        .idle(BOOL, "SendMessage", zero.clone())
        .constant(STR, "ActorName", player)
        .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
        .out(BOOL, "IsHit")
        .spare(BOOL, "IsNotHit")
        .spare_ptr("ContactActorLinkPtr", POINTER);
    hit.role = QUERY;
    let hit_at: usize = a.add_node(&hit)?;
    let mut inside: Spec = Spec::node(AND_NODE, &seed_i).linked(BOOL, "BoolMulti", hit_at, 0).idle(BOOL, "UpdateOnce", zero.clone()).spare(BOOL, "False").out(BOOL, "True");
    inside.role = QUERY;
    let inside_at: usize = a.add_node(&inside)?;
    let mut man: Spec = Spec::node(NODE, &seed_m)
        .prop(STR, NAME, manager_name)
        .linked(BOOL, "IsActive", inside_at, 1)
        .idle(BOOL, "IsDisableRare", zero.clone())
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero)
        .spare(BOOL, "Dead")
        .spare(BOOL, "isFalling")
        .spare(BOOL, "Logic_Alive");
    man.role = QUERY;
    a.add_node(&man)?;
    let mut weather: Spec = Spec::node(WEATHER_NODE, &seed_w)
        .constant(INT, "ChangeSpeed", one)
        .linked(BOOL, "BootUp", inside_at, 1)
        .constant(STR, "WeatherResName", weather_res);
    weather.role = QUERY;
    a.add_node(&weather)?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("the fireball storm graph no longer checks out: {}", bad.join(", "))));
    }
    let g: Vec<u8> = a.write()?;
    Ok(Out { path: p.graph, old: 0, new: g.len(), z: g })
}

pub fn random_manager_name(count: u32) -> String {
    format!("{RANDOM_MANAGER}_{count}")
}

pub fn pool_count_for(h: &Hazard, _map: &str) -> u32 {
    let HazardKind::FireballStorm { pool_size, pool_jitter, .. } = h.kind else {
        return DEFAULT_POOL_SIZE;
    };
    let hi: u32 = pool_size.saturating_add(pool_jitter).max(1).min(MAX_POOL_SIZE);
    hi.saturating_mul(2).min(MAX_POOL_SIZE)
}

fn death_mountain_crater(y: &Byml, area: [f32; 3], volcano: [f32; 2]) -> [f32; 3] {
    let acts: &[Node] = y.root.get("Actors").and_then(Node::as_arr).unwrap_or(&[]);
    let mut best: Option<[f32; 3]> = None;
    for a in acts {
        let g: &str = text(a, "Gyaml");
        if (g == CLOUD || g == RED_CLOUD)
            && let Some(t) = vec3(a, "Translate")
            && best.is_none_or(|b| t[1] > b[1])
        {
            best = Some(t);
        }
    }
    best.unwrap_or([volcano[0], area[1] + 220.0, volcano[1]])
}

fn volcano_launch_pos(area: [f32; 3], crater: [f32; 3]) -> [f32; 3] {
    let dx: f32 = crater[0] - area[0];
    let dy: f32 = (crater[1] - area[1]).max(60.0);
    let dz: f32 = crater[2] - area[2];
    let len: f32 = (dx * dx + dy * dy + dz * dz).sqrt();
    if len > 1.0 {
        let dist: f32 = LAUNCH_DIST.min(len);
        [area[0] + dx / len * dist, area[1] + dy / len * dist, area[2] + dz / len * dist]
    } else {
        [area[0], area[1] + 80.0, area[2]]
    }
}

pub fn place(y: &mut Byml, raws: &[&[u8]], h: &Hazard, map: &str, souls: SM) -> Res<usize> {
    let HazardKind::FireballStorm { area, size, radius, manager: mgr_pos, volcano, anchors: anchor_pts, slug: slug_pos, interval, interval_jitter, fall, pool_size, pool_jitter } = &h.kind else {
        return Err(E::Format("fireball storms: expected fireball_storm hazard"));
    };
    let p: Plan = plan(&h.id);
    let kind: Option<&str> = ed::data()?.kind(SLUG).and_then(|k| k.soul.as_deref());
    let soul: Option<String> = so(souls, kind, &h.banc_file(map, "Static")).filter(|_| souls.on());
    let slug_at: Option<[f32; 3]> = (*slug_pos).filter(|_| !souls.on() || soul.is_some());
    let seed: String = format!("{SEED} {map} {}", h.id);
    let mut taken: Vec<u64> = Vec::new();
    for a in y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]) {
        taken.extend(hash_of(a));
    }
    let manager: u64 = pick_hash(raws, &mut taken, &format!("{seed} manager"));
    let area_h: u64 = pick_hash(raws, &mut taken, &format!("{seed} area"));
    let group: u64 = pick_hash(raws, &mut taken, &format!("{seed} group"));
    let use_random: bool = radius.is_some();
    let placed_anchors: Vec<[f32; 3]> = if use_random { vec![*area] } else { anchor_pts.clone() };
    let mut anchors: Vec<u64> = Vec::new();
    for i in 0..placed_anchors.len() {
        anchors.push(pick_hash(raws, &mut taken, &format!("{seed} anchor {i}")));
    }
    let rand_name: String = random_manager_name(pool_count_for(h, map));
    let mgr_gyaml: &str = if use_random { rand_name.as_str() } else { MANAGER };
    let place_mgr_pos: [f32; 3] = if use_random {
        volcano_launch_pos(*area, death_mountain_crater(y, *area, *volcano))
    } else {
        *mgr_pos
    };
    let mut m: Node = actor(mgr_gyaml, manager, place_mgr_pos, euler(0.0, 0.0));
    let mut mdyn: Node = Node::Map(Vec::new());
    if let Some(r) = h.room {
        mdyn.set(ROOM, Node::I32(r));
    }
    mdyn.set("FallTime", Node::F32(*fall));
    if let Some(r) = *radius {
        let base_s: f32 = (*interval / 30.0 - *interval_jitter).max(0.1);
        let base_frames: f32 = base_s * 30.0;
        let rand_frames: f32 = (*interval_jitter * 2.0 * 30.0).max(0.0);
        let v_lo: u32 = pool_size.saturating_sub(*pool_jitter).max(1).min(MAX_POOL_SIZE);
        let v_hi: u32 = pool_size.saturating_add(*pool_jitter).max(v_lo).min(MAX_POOL_SIZE);
        mdyn.set("IntervalFrame", Node::F32(base_frames));
        mdyn.set(RAND_INTERVAL_KEY, Node::F32(rand_frames));
        mdyn.set(STORM_RADIUS_KEY, Node::F32(r));
        mdyn.set(VOLLEY_MIN_KEY, Node::F32((v_lo as f32 - 0.999).max(0.001)));
        mdyn.set(VOLLEY_MAX_KEY, Node::F32(v_hi as f32));
    } else {
        mdyn.set("IntervalFrame", Node::F32(*interval));
    }
    m.set("Dynamic", mdyn);
    m.set("Links", Node::Arr(anchors.iter().map(|a| reference(manager, *a)).collect()));
    let area_scale: [f32; 3] = match *radius {
        Some(r) => [r * 2.0, size[1].max(20.0), r * 2.0],
        None => *size,
    };
    let mut b: Node = actor(AREA, area_h, *area, euler(0.0, 0.0));
    b.set("Scale", floats(area_scale));
    if let Some(r) = h.room {
        let mut bdyn: Node = Node::Map(Vec::new());
        bdyn.set(ROOM, Node::I32(r));
        b.set("Dynamic", bdyn);
    }
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    acts.push(m);
    for (i, at) in placed_anchors.iter().enumerate() {
        let mut n: Node = actor(ANCHOR, anchors[i], *at, [0.0; 3]);
        n.set("Name", Node::Str(i.to_string()));
        if let Some(r) = h.room {
            let mut ndyn: Node = Node::Map(Vec::new());
            ndyn.set(ROOM, Node::I32(r));
            n.set("Dynamic", ndyn);
        }
        acts.push(n);
    }
    acts.push(b);
    if let Some(at) = slug_at {
        let slug: u64 = pick_hash(raws, &mut taken, &format!("{seed} slug"));
        let mut snode: Node = actor(SLUG, slug, at, [0.0; 3]);
        if let Some(r) = h.room {
            let mut sdyn: Node = Node::Map(Vec::new());
            sdyn.set(ROOM, Node::I32(r));
            snode.set("Dynamic", sdyn);
        }
        if let Some(f) = &soul {
            snode.set(PK, pr(f));
        }
        acts.push(snode);
    }
    let mut all: Vec<u64> = anchors.clone();
    all.push(manager);
    all.push(area_h);
    all.sort();
    for name in SHARED {
        if y.root.get(name).is_some() {
            list(y, name)?.push(Node::Arr(all.iter().map(|x| Node::U64(*x)).collect()));
        }
    }
    let mut g: Node = Node::Map(Vec::new());
    g.set("Hash", Node::U64(group));
    g.set("Logic", Node::Str(p.module.clone()));
    g.set("References", Node::Arr(vec![link(&p.manager, manager), link(&p.area, area_h)]));
    let gs: &mut Vec<Node> = list(y, "AiGroups")?;
    let i: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > group)).unwrap_or(gs.len());
    gs.insert(i, g);
    Ok(placed_anchors.len() + 2 + usize::from(slug_at.is_some()))
}

fn s32b(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f32b(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn vec3b(v: [f32; 3]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(12);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn ai_info_random_storm(actor_name: &str) -> Res<Vec<u8>> {
    let mut root: Node = Node::Map(Vec::new());
    root.set("RootAIRef", Node::Str(format!("Work/AI/Root/{actor_name}.root.ain")));
    Byml { root, version: 7, big: false }.write()
}

fn bb_f32_row(key: &str, init: f32, instance: bool) -> Node {
    Node::Map(vec![
        ("BBKey".to_string(), Node::Str(key.to_string())),
        ("InitVal".to_string(), Node::F32(init)),
        ("IsInstanceParam".to_string(), Node::Bool(instance)),
        ("IsRecord".to_string(), Node::Bool(false)),
        ("IsSafeParamForExternalTools".to_string(), Node::Bool(false)),
    ])
}

fn bb_table_random_storm(base: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let Some(Node::Arr(f32s)) = y.root.get_mut("BlackboardParamF32Array") else {
        return Err(E::Format("fireball storms: BlackboardParamTable has no BlackboardParamF32Array"));
    };
    for (key, init, instance) in [
        (STORM_RADIUS_KEY, 30.0, true),
        (RAND_INTERVAL_KEY, 300.0, true),
        (VOLLEY_MIN_KEY, 4.001, true),
        (VOLLEY_MAX_KEY, 15.0, true),
        (VOLLEY_IDX_KEY, 0.0, false),
        (VOLLEY_TARGET_KEY, 0.0, false),
    ] {
        if !f32s.iter().any(|n| n.get("BBKey").and_then(|v| v.as_str()) == Some(key)) {
            f32s.push(bb_f32_row(key, init, instance));
        }
    }
    y.write()
}

fn bb_info_random_storm(base: &[u8], own_bb_table: &str) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let old_tbl: String = pk::work(BASE_BB_TABLE);
    let new_tbl: String = pk::work(own_bb_table);
    let Some(Node::Arr(arr)) = y.root.get_mut("BlackboardParamTables") else {
        return Err(E::Format("fireball storms: BlackboardInfo has no BlackboardParamTables"));
    };
    for item in arr.iter_mut() {
        if item.as_str() == Some(old_tbl.as_str()) {
            *item = Node::Str(new_tbl.clone());
        }
    }
    y.write()
}

fn holder_param_random_storm(base: &[u8], max_actors: u32) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(base)?;
    let Some(settings) = y.root.get_mut("ActorHoldSettings") else {
        return Err(E::Format("fireball storms: ActorHolderParam has no ActorHoldSettings"));
    };
    let Some(rock) = settings.get_mut("Rock") else {
        return Err(E::Format("fireball storms: ActorHoldSettings has no Rock entry"));
    };
    rock.set("MaxActors", Node::I32(max_actors.clamp(1, MAX_POOL_SIZE) as i32));
    y.write()
}

pub fn build_random_storm_ai(base_raw: &[u8], actor_name: &str) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(base_raw)?;
    retitle(&mut a, &format!("{actor_name}.root"));

    let k_rad: Vec<u8> = a.pool.add(STORM_RADIUS_KEY).to_le_bytes().to_vec();
    let k_int: Vec<u8> = a.pool.add("IntervalFrame").to_le_bytes().to_vec();
    let k_rand: Vec<u8> = a.pool.add(RAND_INTERVAL_KEY).to_le_bytes().to_vec();
    let k_vmin: Vec<u8> = a.pool.add(VOLLEY_MIN_KEY).to_le_bytes().to_vec();
    let k_vmax: Vec<u8> = a.pool.add(VOLLEY_MAX_KEY).to_le_bytes().to_vec();
    let k_vidx: Vec<u8> = a.pool.add(VOLLEY_IDX_KEY).to_le_bytes().to_vec();
    let k_vtgt: Vec<u8> = a.pool.add(VOLLEY_TARGET_KEY).to_le_bytes().to_vec();
    let zero_b: Vec<u8> = 0u32.to_le_bytes().to_vec();

    let q_rad: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#rad")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_rad)
            .out(2, "F32"),
    )?;
    let q_base_int: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#base_int")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_int)
            .out(2, "F32"),
    )?;
    let q_rand_int: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#rand_int")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_rand)
            .out(2, "F32"),
    )?;
    let q_vmin: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#vmin")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_vmin)
            .out(2, "F32"),
    )?;
    let q_vmax: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#vmax")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_vmax)
            .out(2, "F32"),
    )?;
    let q_vrand: usize = a.add_node(
        &Spec::query("QueryMathRandomInRangeF32", "rs#vrand")
            .linked(2, "ValueA", q_vmin, 0)
            .linked(2, "ValueB", q_vmax, 0)
            .out(2, "Output"),
    )?;
    let q_vidx: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#vidx")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_vidx.clone())
            .out(2, "F32"),
    )?;
    let q_vtgt: usize = a.add_node(
        &Spec::query("QueryBlackboardGetF32", "rs#vtgt")
            .prop(0, "BlackboardType", s32b(1))
            .prop(3, "BlackboardKey", k_vtgt.clone())
            .out(2, "F32"),
    )?;
    let q_more: usize = a.add_node(
        &Spec::query("QueryMathLessF32", "rs#more")
            .linked(2, "F32", q_vidx, 0)
            .linked(2, "F32Base", q_vtgt, 0)
            .out(1, "Bool"),
    )?;
    let q_vnext: usize = a.add_node(
        &Spec::query("QueryMathAddF32", "rs#vnext")
            .linked(2, "InputA", q_vidx, 0)
            .constant(2, "InputB", f32b(1.0))
            .out(2, "Result"),
    )?;
    let q_dist: usize = a.add_node(
        &Spec::query("QueryMathRandomInRangeF32", "rs#dist")
            .constant(2, "ValueA", f32b(0.0))
            .linked(2, "ValueB", q_rad, 0)
            .out(2, "Output"),
    )?;
    let q_ang: usize = a.add_node(
        &Spec::query("QueryMathRandomInRangeF32", "rs#ang")
            .constant(2, "ValueA", f32b(0.0))
            .constant(2, "ValueB", f32b(TAU))
            .out(2, "Output"),
    )?;
    let q_vec: usize = a.add_node(
        &Spec::query("QueryMathMulF32AndVector3f", "rs#vec")
            .linked(2, "F32", q_dist, 0)
            .constant(4, "Vector", vec3b([1.0, 0.0, 0.0]))
            .out(4, "Vector"),
    )?;
    let q_rot: usize = a.add_node(
        &Spec::query("QueryMathRotateVectorAboutAxis", "rs#rot")
            .linked(2, "SignedAngleRad", q_ang, 0)
            .constant(4, "Axis", vec3b([0.0, 1.0, 0.0]))
            .linked(4, "Input", q_vec, 0)
            .out(4, "Output"),
    )?;
    let pre_pos_idx: i16 = a.read_out(4, 4, "PreActorPos")?;
    let q_tgt: usize = a.add_node(
        &Spec::query("QueryMathAddVector3f", "rs#tgt")
            .linked(4, "InputA", 4, pre_pos_idx)
            .linked(4, "InputB", q_rot, 0)
            .out(4, "Result"),
    )?;
    let home_idx: i16 = a.read_out(15, 4, "HomePosition")?;
    let q_launch: usize = a.add_node(
        &Spec::query("QueryMathAddVector3f", "rs#launch")
            .linked(4, "InputA", 15, home_idx)
            .linked(4, "InputB", q_rot, 0)
            .out(4, "Result"),
    )?;

    let tgt_in: usize = a.find_in(6, 4, "TargetPos").ok_or(E::Format("fireball storms: node 6 missing TargetPos"))?;
    a.set_in_link(4, tgt_in, q_tgt as i16, 0)?;
    if let Some(pos) = a.params[6].group(0).iter().position(|p| p.a == 4) {
        let p: Plug = a.params[6].remove_plug(0, pos)?;
        a.params[6].add_plug(0, pos, Plug { a: q_tgt as u32, b: p.b, extra: p.extra })?;
    }
    let launch_in: usize = a.find_in(6, 4, "LaunchPos").ok_or(E::Format("fireball storms: node 6 missing LaunchPos"))?;
    a.set_in_link(4, launch_in, q_launch as i16, 0)?;
    if let Some(pos) = a.params[6].group(0).iter().position(|p| p.a == 15) {
        let p: Plug = a.params[6].remove_plug(0, pos)?;
        a.params[6].add_plug(0, pos, Plug { a: q_launch as u32, b: p.b, extra: p.extra })?;
    }
    a.sync_queries(6)?;

    let sel_in: usize = a.find_in(7, 1, "Input").ok_or(E::Format("fireball storms: node 7 missing Input"))?;
    a.set_in_link(1, sel_in, q_more as i16, 0)?;
    if let Some(pos) = a.params[7].group(0).iter().position(|p| p.a == 4) {
        let p: Plug = a.params[7].remove_plug(0, pos)?;
        a.params[7].add_plug(0, pos, Plug { a: q_more as u32, b: p.b, extra: p.extra })?;
    }
    a.sync_queries(7)?;

    let set_vidx_0: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", "rs#vidx0")
            .prop(0, "BlackboardType", s32b(1))
            .prop(1, "ExecuteOnce", zero_b.clone())
            .prop(1, "IsIgnoreNotExistsError", zero_b.clone())
            .prop(3, "BlackboardKey", k_vidx.clone())
            .constant(2, "F32", f32b(0.0)),
    )?;
    let set_vtgt: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", "rs#set_vtgt")
            .prop(0, "BlackboardType", s32b(1))
            .prop(1, "ExecuteOnce", zero_b.clone())
            .prop(1, "IsIgnoreNotExistsError", zero_b.clone())
            .prop(3, "BlackboardKey", k_vtgt)
            .linked(2, "F32", q_vrand, 0),
    )?;
    let enter_sim: usize = a.add_node(
        &Spec::composite(3, "rs#enter")
            .prop(0, "EndPolicy", s32b(0))
            .prop(0, "ResultPolicy", s32b(1))
            .kid(11, "")
            .kid(set_vidx_0, "")
            .kid(set_vtgt, ""),
    )?;
    if let Some(pos) = a.params[3].group(2).iter().position(|p| p.a == 11) {
        let p: Plug = a.params[3].remove_plug(2, pos)?;
        a.params[3].add_plug(2, pos, Plug { a: enter_sim as u32, b: p.b, extra: p.extra })?;
    }

    let inc_vidx: usize = a.add_node(
        &Spec::node("ExecuteBlackboardSetF32", "rs#inc_vidx")
            .prop(0, "BlackboardType", s32b(1))
            .prop(1, "ExecuteOnce", zero_b.clone())
            .prop(1, "IsIgnoreNotExistsError", zero_b)
            .prop(3, "BlackboardKey", k_vidx)
            .linked(2, "F32", q_vnext, 0),
    )?;
    if let Some(pos) = a.params[16].group(2).iter().position(|p| p.a == 9) {
        let p: Plug = a.params[16].remove_plug(2, pos)?;
        a.params[16].add_plug(2, pos, Plug { a: inc_vidx as u32, b: p.b, extra: p.extra })?;
    }

    let stagger: usize = a.add_node(
        &Spec::node("ExecuteGenericCounter", "rs#stagger")
            .prop(0, "ResultBeforeFinish", s32b(0))
            .prop(0, "ResultOnFinish", s32b(2))
            .prop(2, "BaseFrameTime", f32b(2.0))
            .prop(2, "RandomTimeMax", f32b(4.0))
            .spare(2, "ElapsedFrameTime")
            .spare(2, "PercentComplete")
            .spare(2, "RemainingFrameTime"),
    )?;
    let wait_node: usize = a.add_node(
        &Spec::node("ExecuteGenericCounterByPlug", "rs#wait")
            .idle(0, "ResultBeforeFinish", s32b(0))
            .idle(0, "ResultOnFinish", s32b(2))
            .linked(2, "BaseFrameTime", q_base_int, 0)
            .linked(2, "RandomTimeMax", q_rand_int, 0)
            .spare(2, "ElapsedFrameTime")
            .spare(2, "PercentComplete")
            .spare(2, "RemainingFrameTime"),
    )?;
    let empty_off: u32 = a.pool.add("");
    if a.params[13].group(2).len() >= 2 {
        a.params[13].remove_plug(2, 1)?;
        a.params[13].add_plug(2, 1, Plug { a: stagger as u32, b: empty_off, extra: Vec::new() })?;
    }
    if a.params[0].group(2).len() >= 3 {
        a.params[0].remove_plug(2, 2)?;
        a.params[0].add_plug(2, 2, Plug { a: wait_node as u32, b: empty_off, extra: Vec::new() })?;
    }

    let issues: Vec<String> = audit(&a);
    if !issues.is_empty() {
        return Err(E::Msg(format!("fireball storms: random storm AI audit failed: {}", issues.join(", "))));
    }
    a.write()
}

pub fn build_random_storm_pack_for(base: &[Entry], max_actors: u32) -> Res<Vec<Entry>> {
    let count: u32 = max_actors.clamp(1, MAX_POOL_SIZE);
    let actor_name: String = random_manager_name(count);
    let own_ai: String = format!("AI/{actor_name}.root.ainb");
    let own_ai_info: String = format!("AI/AIInfo/{actor_name}.engine__actor__AIInfo.bgyml");
    let own_bb_info: String = format!("Component/Blackboard/BlackboardInfo/{actor_name}.engine__component__BlackboardInfo.bgyml");
    let own_bb_table: String = format!("Component/Blackboard/BlackboardParamTable/{actor_name}.engine__component__BlackboardParamTable.bgyml");
    let own_holder: String = format!("Component/ActorHolderParam/{actor_name}.game__component__ActorHolderParam.bgyml");
    let mut es: Vec<Entry> = base.to_vec();
    let ai_entry: &Entry = sarc::get(base, BASE_AI).ok_or(E::Format("fireball storms: base pack has no root AI"))?;
    let bbi_entry: &Entry = sarc::get(base, BASE_BB_INFO).ok_or(E::Format("fireball storms: base pack has no BlackboardInfo"))?;
    let bbt_entry: &Entry = sarc::get(base, BASE_BB_TABLE).ok_or(E::Format("fireball storms: base pack has no BlackboardParamTable"))?;
    let holder_entry: &Entry = sarc::get(base, BASE_HOLDER).ok_or(E::Format("fireball storms: base pack has no ActorHolderParam"))?;
    let ai_bytes: Vec<u8> = build_random_storm_ai(&ai_entry.data, &actor_name)?;
    let ap: Vec<u8> = pk::actor_param_with(
        MANAGER,
        &[
            ("AIInfoRef", format!("?{own_ai_info}")),
            ("ActorHolderRef", format!("?{own_holder}")),
            ("BlackboardRef", format!("?{own_bb_info}")),
        ],
    )?;
    sarc::set(&mut es, &pk::actor_file(&actor_name), ap);
    sarc::set(&mut es, &own_ai_info, ai_info_random_storm(&actor_name)?);
    sarc::set(&mut es, &own_ai, ai_bytes);
    sarc::set(&mut es, &own_bb_info, bb_info_random_storm(&bbi_entry.data, &own_bb_table)?);
    sarc::set(&mut es, &own_bb_table, bb_table_random_storm(&bbt_entry.data)?);
    sarc::set(&mut es, &own_holder, holder_param_random_storm(&holder_entry.data, count)?);
    Ok(es)
}

pub fn stage_random_storm_pack_for(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, max_actors: u32) -> Res<pk::Made> {
    let count: u32 = max_actors.clamp(1, MAX_POOL_SIZE);
    let actor_name: String = random_manager_name(count);
    if rf.has(&pk::pack_of(&actor_name))? {
        return Err(E::Msg(format!("fireball storms: the game already ships {actor_name}")));
    }
    let mut m: pk::Made = pk::Made::default();
    let mut t: pk::Tables = pk::Tables::load(rf, have)?;
    let bz: Vec<u8> = pk::read_z(rf, have, BASE_PACK)?;
    let braw: Vec<u8> = rf.zs.decompress(&bz)?;
    let base: Vec<Entry> = sarc::parse(&braw)?;
    let pid: u32 = dict_id(&bz).unwrap_or(PACK_DICT);
    let near: Vec<(String, usize)> = base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
    let es: Vec<Entry> = build_random_storm_pack_for(&base, count)?;
    let raw: Vec<u8> = sarc::write(&es)?;
    let own: String = pk::actor_file(&actor_name);
    let own_ai: String = format!("AI/{actor_name}.root.ainb");
    let own_ai_info: String = format!("AI/AIInfo/{actor_name}.engine__actor__AIInfo.bgyml");
    let own_bb_info: String = format!("Component/Blackboard/BlackboardInfo/{actor_name}.engine__component__BlackboardInfo.bgyml");
    let own_bb_table: String = format!("Component/Blackboard/BlackboardParamTable/{actor_name}.engine__component__BlackboardParamTable.bgyml");
    let own_holder: String = format!("Component/ActorHolderParam/{actor_name}.game__component__ActorHolderParam.bgyml");
    for p in [own.as_str(), own_ai_info.as_str(), own_ai.as_str(), own_bb_info.as_str(), own_bb_table.as_str(), own_holder.as_str()] {
        let len: usize = sarc::get(&es, p).ok_or_else(|| E::Msg(format!("fireball storms: missing {p}")))?.data.len();
        m.sizes.push((p.to_string(), file_size(rst, &near, p, len)?));
    }
    pk::grown(&mut m, rst, &es, &[&base]);
    pk::packed(&mut m, &actor_name, &raw, pid)?;
    pk::rows_by("fireball storms", &mut t.info, &mut t.game, MANAGER, &actor_name, |own_h| Ok(own_h + EXTRA_HEAP), &[])?;
    if !t.tag.tags_of(MANAGER).is_empty() {
        pk::tags_as("fireball storms", &mut t.tag, MANAGER, &actor_name)?;
    }
    t.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write_random_storms(rf: &mut Romfs, pk_out: &Pack, rst: &mut Option<Rst>, sel: &Selection) -> Res<usize> {
    let mut counts: BS<u32> = BS::new();
    for h in &sel.hazards {
        if matches!(h.kind, HazardKind::FireballStorm { radius: Some(_), .. }) {
            for m in &h.maps {
                counts.insert(pool_count_for(h, m));
            }
        }
    }
    let mut total: usize = 0;
    for count in counts {
        total += pk::write_staged(rf, pk_out, rst, "fireball storms: no size table", |rf, have, r| stage_random_storm_pack_for(rf, have, r, count))?;
    }
    Ok(total)
}

fn erupt(y: &mut Byml) -> Res<usize> {
    let mut n: usize = 0;
    for a in list(y, "Actors")?.iter_mut() {
        if text(a, "Gyaml") == CLOUD && a.get("Presence").is_none() {
            a.set("Gyaml", Node::Str(RED_CLOUD.to_string()));
            n += 1;
        }
    }
    if n == 0 {
        return Err(E::Msg("fireball storms: the map has no calm Death Mountain backdrop cloud to turn red".to_string()));
    }
    Ok(n)
}

fn source(rf: &Romfs, have: Have, p: &str) -> Res<Vec<u8>> {
    match have(p) {
        Some(b) => Ok(b),
        None => rf.read(p),
    }
}

fn one(rf: &mut Romfs, have: Have, path: &str, spots: &[(&Hazard, &str)], souls: SM) -> Res<Out> {
    edit_static(rf, have, path, |y, raws| {
        for (s, map) in spots {
            place(y, raws, s, map, souls)?;
        }
        if ERUPT.iter().any(|m| path.ends_with(&format!("/{m}_Static.bcett.byml.zs"))) {
            erupt(y)?;
        }
        Ok(())
    })
}

pub fn stage(rf: &mut Romfs, have: Have, sel: &Selection, souls: SM) -> Res<Vec<Out>> {
    let storms: Vec<&Hazard> = sel.hazards.iter().filter(|h| matches!(h.kind, HazardKind::FireballStorm { .. })).collect();
    if storms.is_empty() {
        return Ok(Vec::new());
    }
    let was: Vec<u8> = source(rf, have, SOURCE)?;
    let mut outs: Vec<Out> = Vec::new();
    let mut by_file: BM<String, Vec<(&Hazard, &str)>> = BM::new();
    for s in &storms {
        outs.push(graph(&was, &s.id)?);
        for m in &s.maps {
            by_file.entry(s.banc_file(m, "Static")).or_default().push((s, m.as_str()));
        }
    }
    for (f, here) in by_file {
        outs.push(one(rf, have, &f, &here, souls)?);
    }
    Ok(outs)
}

pub fn describe(y: &Byml) -> Vec<(String, [f32; 3])> {
    let list: &[Node] = y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[]);
    list.iter().filter(|a| text(a, "Gyaml") == MANAGER).filter_map(|a| vec3(a, "Translate").map(|t| (text(a, "Gyaml").to_string(), t))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::hazard_data::{data, select};

    fn dump() -> Option<std::path::PathBuf> {
        ootrr_game::test_romfs::env_var().ok().map(std::path::PathBuf::from).filter(|p| p.join("Banc").is_dir())
    }

    fn none(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    fn storms_sel() -> Selection {
        select(data().unwrap(), 100, "seed")
    }

    fn storms(sel: &Selection) -> Vec<&Hazard> {
        sel.hazards.iter().filter(|h| matches!(h.kind, HazardKind::FireballStorm { .. })).collect()
    }

    fn added_count(h: &Hazard) -> usize {
        match &h.kind {
            HazardKind::FireballStorm { radius: Some(_), slug, .. } => 1 + 2 + usize::from(slug.is_some()),
            HazardKind::FireballStorm { anchors, slug, .. } => anchors.len() + 2 + usize::from(slug.is_some()),
            _ => 0,
        }
    }

    fn slug_fixture() -> Hazard {
        Hazard {
            id: "test_slug_storm".to_string(),
            maps: vec!["HyruleField_Adult".to_string()],
            dir: Some("HyruleField".to_string()),
            room: None,
            can_be_used: true,
            cannot_be_used_reason: None,
            note: None,
            playtest: None,
            kind: HazardKind::FireballStorm {
                area: [10.0, 100.0, 20.0],
                size: [60.0, 20.0, 60.0],
                radius: Some(30.0),
                manager: [10.0, 105.0, 20.0],
                volcano: [801.0, -370.0],
                anchors: Vec::new(),
                slug: Some([10.0, 100.0, 20.0]),
                interval: 300.0,
                interval_jitter: 5.0,
                fall: 3.5,
                pool_size: 10,
                pool_jitter: 5,
            },
        }
    }

    #[test]
    fn spots_are_laid_out_to_be_dodged() {
        let sel: Selection = storms_sel();
        let xs: Vec<&Hazard> = storms(&sel);
        assert!(!xs.is_empty());
        for h in &xs {
            let HazardKind::FireballStorm { area, radius, manager, anchors, interval, fall, .. } = &h.kind else { panic!() };
            assert!(*interval >= 30.0 && *fall >= 3.0, "{}", h.id);
            if let Some(r) = *radius {
                assert!(r > 0.0, "{}", h.id);
            } else {
                assert!(anchors.len() >= 3 && anchors.len() <= 8, "{}", h.id);
                let far: f32 = near(*area, *manager);
                assert!((60.0..=110.0).contains(&far), "{} manager {far} away", h.id);
                assert!((55.0..=80.0).contains(&(manager[1] - area[1])), "{} manager height", h.id);
                for a in anchors {
                    assert!(near(*a, *area) <= 60.0, "{} anchor too far from the box", h.id);
                    assert!((area[1] - a[1]).abs() < 9.0, "{} anchor height", h.id);
                }
            }
        }
        let mut seen: Vec<String> = xs.iter().map(|s| plan(&s.id).graph).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), xs.len());
    }

    fn bearing(from: [f32; 3], to: [f32; 2], toward: bool) -> f32 {
        let d: [f32; 2] = if toward { [to[0] - from[0], to[1] - from[2]] } else { to };
        d[1].atan2(d[0]).to_degrees()
    }

    #[test]
    fn the_rocks_come_in_from_the_volcano() {
        let sel: Selection = storms_sel();
        for h in storms(&sel) {
            let HazardKind::FireballStorm { area, radius, manager, volcano, .. } = &h.kind else { panic!() };
            if radius.is_some() {
                let launch: [f32; 3] = volcano_launch_pos(*area, [volcano[0], area[1] + 220.0, volcano[1]]);
                assert!(launch[1] > area[1] + 20.0, "{}", h.id);
                continue;
            }
            let dir: &str = h.dir_of(&h.maps[0]);
            let far: bool = dir == "HyruleField" || dir == "HyruleCastle";
            let want: f32 = bearing(*area, *volcano, far);
            let got: f32 = bearing(*area, [manager[0] - area[0], manager[2] - area[2]], false);
            let off: f32 = ((got - want + 540.0) % 360.0 - 180.0).abs();
            assert!(off <= 30.0, "{} thrower is {off} degrees off the volcano bearing", h.id);
        }
    }

    #[test]
    fn the_slug_marks_the_centre_and_stands_clear_of_the_anchors() {
        let sel: Selection = storms_sel();
        for h in storms(&sel) {
            let HazardKind::FireballStorm { area, anchors, slug, .. } = &h.kind else { panic!() };
            if let Some(at) = *slug {
                assert!(near(at, *area) < 1.0, "{}", h.id);
                for a in anchors {
                    assert!(near(*a, at) >= 8.0, "{} anchor {a:?} is too close to the slug", h.id);
                }
            }
        }
    }

    #[test]
    fn each_spot_is_linked_only_to_its_own_pieces() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sel: Selection = storms_sel();
        let xs: Vec<&Hazard> = storms(&sel);
        let all: Vec<Out> = stage(&mut rf, &none, &sel, SM::Off).unwrap();
        let mut ids: Vec<String> = Vec::new();
        for s in &xs {
            let p: Plan = plan(&s.id);
            ids.push(p.module.clone());
            ids.push(p.manager.clone());
            ids.push(p.area.clone());
            ids.push(p.graph.clone());
        }
        let n: usize = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "two spots share a module, graph, manager or area id");
        for o in all.iter().filter(|o| o.path.starts_with("Banc/")) {
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let acts: &[Node] = now.root.get("Actors").unwrap().as_arr().unwrap();
            let gs: &[Node] = now.root.get("AiGroups").unwrap().as_arr().unwrap();
            let mine: Vec<&Hazard> = xs.iter().copied().filter(|s| s.maps.iter().any(|m| s.banc_file(m, "Static") == o.path)).collect();
            let mut claimed: Vec<u64> = Vec::new();
            for s in mine {
                let HazardKind::FireballStorm { area, size, radius, manager, anchors, .. } = &s.kind else { panic!() };
                let p: Plan = plan(&s.id);
                let g: &Node = gs.iter().find(|g| text(g, "Logic") == p.module).unwrap();
                let refs: &[Node] = g.get("References").unwrap().as_arr().unwrap();
                assert_eq!(text(&refs[0], "Id"), p.manager);
                assert_eq!(text(&refs[1], "Id"), p.area);
                let m: &Node = acts.iter().find(|a| a.get("Hash") == refs[0].get("Reference")).unwrap();
                let b: &Node = acts.iter().find(|a| a.get("Hash") == refs[1].get("Reference")).unwrap();
                if let Some(r) = *radius {
                    let expected_mgr: String = random_manager_name(pool_count_for(s, &s.maps[0]));
                    assert_eq!(text(m, "Gyaml"), expected_mgr);
                    assert_eq!(vec3(b, "Scale"), Some([r * 2.0, size[1].max(20.0), r * 2.0]));
                } else {
                    assert_eq!(text(m, "Gyaml"), MANAGER);
                    assert_eq!(vec3(m, "Translate"), Some(*manager));
                    assert_eq!(vec3(b, "Scale"), Some(*size));
                }
                assert_eq!(text(b, "Gyaml"), AREA);
                assert_eq!(vec3(b, "Translate"), Some(*area));
                let links: &[Node] = m.get("Links").unwrap().as_arr().unwrap();
                let expected_anchors: Vec<[f32; 3]> = if radius.is_some() { vec![*area] } else { anchors.clone() };
                assert_eq!(links.len(), expected_anchors.len());
                let mut got: Vec<[f32; 3]> = Vec::new();
                for l in links {
                    assert_eq!(l.get("Src"), m.get("Hash"));
                    let t: &Node = acts.iter().find(|a| a.get("Hash") == l.get("Dst")).unwrap();
                    assert_eq!(text(t, "Gyaml"), ANCHOR);
                    let h: u64 = hash_of(t).unwrap();
                    assert!(!claimed.contains(&h), "{} shares an anchor with another spot", s.id);
                    claimed.push(h);
                    got.push(vec3(t, "Translate").unwrap());
                }
                for a in &expected_anchors {
                    assert!(got.contains(a), "{} lost anchor {a:?}", s.id);
                }
                let g_out: &Out = all.iter().find(|x| x.path == p.graph).unwrap();
                let a: Ainb = Ainb::parse(&g_out.z).unwrap();
                assert!((0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(p.manager.as_str())));
                assert!((0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(p.area.as_str())));
                for other in xs.iter().filter(|x| x.id != s.id) {
                    let q: Plan = plan(&other.id);
                    assert!(!(0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(q.manager.as_str()) || a.prop_str(i, NAME) == Some(q.area.as_str())), "{} graph mentions {}", s.id, other.id);
                }
            }
        }
    }

    #[test]
    fn the_storm_graph_wires_the_area_to_the_manager() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(SOURCE).unwrap();
        let was: Ainb = Ainb::parse(&raw).unwrap();
        let sel: Selection = storms_sel();
        for s in storms(&sel) {
            let o: Out = graph(&raw, &s.id).unwrap();
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            assert_eq!(a.els.len(), was.els.len() + 5);
            assert!(audit(&a).is_empty());
            let p: Plan = plan(&s.id);
            let m: usize = (0..a.els.len()).find(|&i| a.prop_str(i, NAME) == Some(p.manager.as_str())).unwrap();
            assert_eq!(a.el_name(m), NODE);
            let areas: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(p.area.as_str())).collect();
            assert_eq!(areas.len(), 1);
            assert_eq!(a.el_name(areas[0]), AREA_NODE);
            let ws: Vec<usize> = a.find_els(WEATHER_NODE);
            assert_eq!(ws.len(), 1);
            let w: usize = ws[0];
            assert_eq!(a.in_str(w, "WeatherResName"), Some(ASH_WEATHER));
            let boot_idx: usize = a.find_in(w, BOOL, "BootUp").unwrap();
            let inside_idx: usize = a.find_els(AND_NODE).into_iter().last().unwrap();
            assert_eq!(a.input(BOOL, boot_idx).unwrap().src, inside_idx as i16);
            assert_eq!(a.input(BOOL, boot_idx).unwrap().plug, 1);
            assert_eq!(a.write().unwrap(), o.z);
            assert_eq!(graph(&raw, &s.id).unwrap().z, o.z);
        }
    }

    #[test]
    fn the_game_maps_take_the_storms_and_the_eruption_is_untouched() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sel: Selection = storms_sel();
        let xs: Vec<&Hazard> = storms(&sel);
        let all: Vec<Out> = stage(&mut rf, &none, &sel, SM::Off).unwrap();
        let (graphs, maps): (Vec<Out>, Vec<Out>) = all.into_iter().partition(|o| o.path.ends_with(".ainb"));
        assert_eq!(graphs.len(), xs.len());
        assert!(maps.iter().all(|o| !o.path.contains("DeathMountain")));
        for o in &maps {
            let was: Byml = rf.read_byml(&o.path).unwrap();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            let here: Vec<&Hazard> = xs.iter().copied().filter(|s| s.maps.iter().any(|m| s.banc_file(m, "Static") == o.path)).collect();
            let old: &[Node] = was.root.get("Actors").unwrap().as_arr().unwrap();
            let new: &[Node] = now.root.get("Actors").unwrap().as_arr().unwrap();
            let added: usize = here.iter().map(|s| added_count(s)).sum();
            assert_eq!(new.len(), old.len() + added, "{}", o.path);
            let calm = |n: &Node| text(n, "Gyaml") == CLOUD;
            let red: usize = old.iter().filter(|n| calm(n) && n.get("Presence").is_none()).count();
            assert_eq!(red, ERUPT.iter().filter(|m| o.path.ends_with(&format!("/{m}_Static.bcett.byml.zs"))).count(), "{}", o.path);
            let mut hs: Vec<u64> = new.iter().filter_map(hash_of).collect();
            let n: usize = hs.len();
            hs.sort();
            hs.dedup();
            assert_eq!(hs.len(), n, "no hash is used twice in {}", o.path);
            let gs: &[Node] = now.root.get("AiGroups").unwrap().as_arr().unwrap();
            assert!(gs.windows(2).all(|w| hash_of(&w[0]) < hash_of(&w[1])));
            assert_eq!(gs.len(), was.root.get("AiGroups").unwrap().as_arr().unwrap().len() + here.len());
        }
        let trail: Byml = rf.read_byml("Banc/DeathMountainTrail/DeathMountainTrail_Child_Static.bcett.byml.zs").unwrap();
        assert_eq!(describe(&trail).len(), 5);
    }

    #[test]
    fn the_setting_off_writes_nothing_and_dmt_logic_stays_vanilla() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let off: Vec<Out> = crate::difficulty::stage(&mut rf, &crate::difficulty::Opts::default(), &none, "seed").unwrap();
        assert!(off.is_empty());
        let empty_sel: Selection = select(data().unwrap(), 0, "seed");
        assert!(stage(&mut rf, &none, &empty_sel, SM::Off).unwrap().is_empty());
        let full: Vec<Out> = crate::difficulty::stage(&mut rf, &crate::difficulty::Opts { extra_hazards: 100, ..crate::difficulty::Opts::default() }, &none, "seed").unwrap();
        assert!(full.iter().all(|o| !o.path.ends_with(".logic.module.ainb") || !o.path.contains("DeathMountainTrail")));
    }

    fn slugs(rf: &mut Romfs, sel: &Selection, souls: SM) -> Vec<(String, Option<Node>)> {
        let mut out: Vec<(String, Option<Node>)> = Vec::new();
        for o in stage(rf, &none, sel, souls).unwrap().into_iter().filter(|o| !o.path.ends_with(".ainb")) {
            let was: Vec<u64> = rf.read_byml(&o.path).unwrap().root.get("Actors").unwrap().as_arr().unwrap().iter().filter_map(hash_of).collect();
            let now: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            for a in now.root.get("Actors").unwrap().as_arr().unwrap().iter().filter(|a| text(a, "Gyaml") == SLUG && hash_of(a).is_some_and(|h| !was.contains(&h))) {
                out.push((o.path.clone(), a.get(PK).cloned()));
            }
        }
        out
    }

    #[test]
    fn feat_with_enemy_souls_every_storm_slug_waits_for_its_soul() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let sel: Selection = Selection { pct: 100, total: 1, hazards: vec![slug_fixture()], dmt_boulders: false };
        let want: usize = 1;
        let off: Vec<(String, Option<Node>)> = slugs(&mut rf, &sel, SM::Off);
        assert_eq!(off.len(), want);
        assert!(off.iter().all(|(_, p)| p.is_none()), "souls off: {off:?}");
        let en: Vec<(String, Option<Node>)> = slugs(&mut rf, &sel, SM::Enemies);
        assert_eq!(en.len(), want);
        for (f, p) in &en {
            assert_eq!(p.as_ref(), Some(&pr("Ootrr_EnemySoul_Torch_Slug")), "{f}");
        }
        let rg: Vec<(String, Option<Node>)> = slugs(&mut rf, &sel, SM::Regional);
        assert_eq!(rg.len(), want);
        for (f, p) in &rg {
            let b: &crate::boss_souls::Boss = crate::enemy_souls::souls::region_for_map(f.strip_prefix("Banc/").unwrap()).unwrap();
            assert_eq!(p.as_ref(), Some(&pr(b.flag)), "{f}");
        }
    }

    #[test]
    fn feat_by_region_a_storm_in_a_map_with_no_region_soul_brings_no_slug() {
        let Some(root) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let base: Hazard = slug_fixture();
        let mut h: Hazard = base.clone();
        h.dir = Some("Nowhere".to_string());
        let raw: Vec<u8> = rf.read_zs(&base.banc_file(&base.maps[0], "Static")).unwrap();
        let want: usize = added_count(&h);
        let count = |souls: SM| -> (usize, usize) {
            let mut y: Byml = Byml::parse(&raw).unwrap();
            let before: usize = y.root.get("Actors").unwrap().as_arr().unwrap().len();
            let n: usize = place(&mut y, &[&raw], &h, "Nowhere", souls).unwrap();
            (y.root.get("Actors").unwrap().as_arr().unwrap().len() - before, n)
        };
        assert_eq!(count(SM::Enemies), (want, want));
        assert_eq!(count(SM::Regional), (want - 1, want - 1));
    }

    #[test]
    fn feat_random_storm_pack_audits_and_places_center_anchor_with_radius_and_jitter() {
        let Some(root): Option<std::path::PathBuf> = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let rst: Rst = crate::rsizetable::load(&mut rf).unwrap();
        let made: pk::Made = stage_random_storm_pack_for(&mut rf, &none, &rst, 12).unwrap();
        let name12: String = random_manager_name(12);
        assert!(made.outs.iter().any(|o| o.path == pk::pack_of(&name12)));

        let bz: Vec<u8> = rf.read(BASE_PACK).unwrap();
        let braw: Vec<u8> = rf.zs.decompress(&bz).unwrap();
        let base: Vec<Entry> = sarc::parse(&braw).unwrap();
        let es: Vec<Entry> = build_random_storm_pack_for(&base, 12).unwrap();
        let ai: Ainb = Ainb::parse(&sarc::get(&es, &format!("AI/{name12}.root.ainb")).unwrap().data).unwrap();
        assert!(audit(&ai).is_empty());
        assert_eq!(ai.find_els("QueryMathRandomInRangeF32").len(), 3);
        assert_eq!(ai.find_els("QueryMathAddVector3f").len(), 2);
        assert_eq!(ai.queries_listed(6), ai.queries_read(6));
        assert_eq!(ai.queries_listed(7), ai.queries_read(7));
        let waits: Vec<usize> = ai.find_els("ExecuteGenericCounterByPlug");
        assert_eq!(waits.len(), 1);
        assert_eq!(ai.params[0].group(2)[2].a as usize, waits[0]);
        assert_eq!(ai.params[13].group(2).len(), 2);
        let bbt: Byml = Byml::parse(&sarc::get(&es, &format!("Component/Blackboard/BlackboardParamTable/{name12}.engine__component__BlackboardParamTable.bgyml")).unwrap().data).unwrap();
        let f32s: &[Node] = bbt.root.get("BlackboardParamF32Array").unwrap().as_arr().unwrap();
        assert!(f32s.iter().any(|n| n.get("BBKey").and_then(Node::as_str) == Some(STORM_RADIUS_KEY)));
        assert!(f32s.iter().any(|n| n.get("BBKey").and_then(Node::as_str) == Some(RAND_INTERVAL_KEY)));
        assert!(f32s.iter().any(|n| n.get("BBKey").and_then(Node::as_str) == Some(VOLLEY_MIN_KEY)));
        assert!(f32s.iter().any(|n| n.get("BBKey").and_then(Node::as_str) == Some(VOLLEY_MAX_KEY)));
        let holder: Byml = Byml::parse(&sarc::get(&es, &format!("Component/ActorHolderParam/{name12}.game__component__ActorHolderParam.bgyml")).unwrap().data).unwrap();
        assert_eq!(holder.root.get("ActorHoldSettings").unwrap().get("Rock").unwrap().get("MaxActors"), Some(&Node::I32(12)));

        let raw: Vec<u8> = rf.read_zs("Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs").unwrap();
        let mut y: Byml = Byml::parse(&raw).unwrap();
        let h: Hazard = Hazard {
            id: "test_random_storm".to_string(),
            maps: vec!["HyruleField_Adult".to_string()],
            dir: None,
            room: None,
            can_be_used: true,
            cannot_be_used_reason: None,
            note: None,
            playtest: None,
            kind: HazardKind::FireballStorm {
                area: [10.0, 100.0, 20.0],
                size: [24.0, 20.0, 24.0],
                radius: Some(12.0),
                manager: [10.0, 105.0, 20.0],
                volcano: [801.0, -370.0],
                anchors: Vec::new(),
                slug: None,
                interval: 60.0,
                interval_jitter: 0.5,
                fall: 3.5,
                pool_size: 10,
                pool_jitter: 5,
            },
        };
        let expect_count: u32 = pool_count_for(&h, "HyruleField_Adult");
        assert_eq!(expect_count, 25);
        let added: usize = place(&mut y, &[&raw], &h, "HyruleField_Adult", SM::Off).unwrap();
        assert_eq!(added, 3);
        let acts: &[Node] = y.root.get("Actors").unwrap().as_arr().unwrap();
        let mgr_name: String = random_manager_name(expect_count);
        let mgr: &Node = acts.iter().find(|a| text(a, "Gyaml") == mgr_name).unwrap();
        let mgr_pos: [f32; 3] = vec3(mgr, "Translate").unwrap();
        assert!(mgr_pos[0] > 100.0 && mgr_pos[1] > 150.0 && mgr_pos[2] < -40.0);
        let dynm: &Node = mgr.get("Dynamic").unwrap();
        assert_eq!(dynm.get(STORM_RADIUS_KEY), Some(&Node::F32(12.0)));
        assert_eq!(dynm.get("IntervalFrame"), Some(&Node::F32(45.0)));
        assert_eq!(dynm.get(RAND_INTERVAL_KEY), Some(&Node::F32(30.0)));
        assert_eq!(dynm.get(VOLLEY_MIN_KEY), Some(&Node::F32(4.001)));
        assert_eq!(dynm.get(VOLLEY_MAX_KEY), Some(&Node::F32(15.0)));
        assert_eq!(dynm.get("FallTime"), Some(&Node::F32(3.5)));
    }
}
