use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::custom_enemies::dead_hand::{CLASS as SOLO_CLASS, MOB_CLASS};
use crate::difficulty::ambush::{actor, floats, fresh, link};
use crate::difficulty::gates::{
    id_for, map_file, AREA_NODE, BOOL, CREATE, DELETE, GRAPH, HIT_NODE, INT, NAME, NODE, POINTER,
    RESPAWN, STR,
};
use crate::enemy_insanity::give::dead_of;
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::gerudo_card::{multi_node, AND, OR};
use crate::murmur::murmur3_32 as m32;
use crate::placement::hash_of;
use crate::pot_slice::twin::place::sync_load_groups;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::slice::silver_rooms::mark_read;
use crate::staging::{Out, BANC_DICT};
use crate::zs;

pub const PALETTES: &str = "Pack/EnvPalette.pack.zs";
const PAL_DIR: &str = "WorldMgr/ResEnvPalette/";
const PAL_EXT: &str = ".game__wm__ResEnvPalette.bgyml";
const OUTDOOR_FALLBACK: &str = "WorldMgr/ResEnvPalette/FixedField_Bluesky_3_Noon.game__wm__ResEnvPalette.bgyml";
const HYRULE_FIELD_BASE: &str = "WorldMgr/ResEnvPalette/MainField_Bluesky_3_Noon.game__wm__ResEnvPalette.bgyml";
const ENV_HOLD: &str = "HoldWmSetEnvPalette";
const SEED: &str = "ootrr deadhand proximity darkness";
const CHANGE_SPEED: i32 = 2;
const ENV_PRIORITY: i32 = 2;

struct RingSpec {
    radius: f32,
    dungeon_t: f32,
    bgdif: f32,
    hemi: f32,
    fog_rgb: f32,
    fog_start: f32,
    fog_end: f32,
    vf_near: f32,
    vf_far: f32,
}

const RINGS: [RingSpec; 5] = [
    RingSpec { radius: 30.0, dungeon_t: 0.20, bgdif: 0.35, hemi: 0.55, fog_rgb: 0.65, fog_start: 15.0, fog_end: 120.0, vf_near: 0.25, vf_far: 0.60 },
    RingSpec { radius: 22.0, dungeon_t: 0.40, bgdif: 0.15, hemi: 0.38, fog_rgb: 0.48, fog_start: 8.0, fog_end: 65.0, vf_near: 0.60, vf_far: 1.40 },
    RingSpec { radius: 15.0, dungeon_t: 0.60, bgdif: 0.11, hemi: 0.35, fog_rgb: 0.40, fog_start: 5.0, fog_end: 40.0, vf_near: 1.10, vf_far: 2.40 },
    RingSpec { radius: 10.0, dungeon_t: 0.80, bgdif: 0.07, hemi: 0.30, fog_rgb: 0.32, fog_start: 3.5, fog_end: 30.0, vf_near: 1.50, vf_far: 3.00 },
    RingSpec { radius: 5.0, dungeon_t: 1.00, bgdif: 0.04, hemi: 0.26, fog_rgb: 0.24, fog_start: 2.5, fog_end: 22.0, vf_near: 1.90, vf_far: 3.60 },
];

const OUTDOOR_ZERO: [&str; 2] = ["BgDifIntensity", "SkySunColorIntensity"];
const OUTDOOR_DIM: [&str; 5] = [
    "HemiLightIntensity",
    "SubCharaLightIntensity",
    "SkyLightBounceScale",
    "DirectionalLightBounceScale",
    "SkyLightAdhocScale",
];
const OUTDOOR_FOG: [&str; 3] = [
    "VolumeFogMainLightScale",
    "VolumeFogProbeSkyLightScale",
    "VolumeFogProbeBounceLightScale",
];

#[derive(Clone, Debug)]
struct TargetActor {
    hash: u64,
    pos: [f32; 3],
    bound: bool,
    presence: Option<Node>,
}

pub fn is_darkness_target(gyaml: &str) -> bool {
    if gyaml == MOB_CLASS || gyaml == SOLO_CLASS {
        return true;
    }
    for prefix in ["Enemy_C_XS_", "Enemy_C_S_", "Enemy_C_L_", "Enemy_C_XL_"] {
        if let Some(rest) = gyaml.strip_prefix(prefix)
            && (rest == "DeadHandMob" || rest == "DeadHandSolo")
        {
            return true;
        }
    }
    false
}

fn map_name_of_banc(path: &str) -> Option<&str> {
    let fname: &str = path.strip_prefix("Banc/")?.rsplit('/').next()?;
    fname
        .strip_suffix("_Dynamic.bcett.byml.zs")
        .or_else(|| fname.strip_suffix("_Static.bcett.byml.zs"))
}

fn node_f32(n: &Node) -> Option<f32> {
    match n {
        Node::F32(v) => Some(*v),
        _ => None,
    }
}

fn translate_of(n: &Node) -> Option<[f32; 3]> {
    let arr: &[Node] = n.get("Translate")?.as_arr()?;
    if arr.len() < 3 {
        return None;
    }
    Some([node_f32(&arr[0])?, node_f32(&arr[1])?, node_f32(&arr[2])?])
}

fn next_hash(raws: &[&[u8]], taken: &mut Vec<u64>, seed: &str) -> u64 {
    let mut n: u32 = 0;
    loop {
        let s: String = if n == 0 { seed.to_string() } else { format!("{seed} {n}") };
        let h: u64 = fresh(raws, &s);
        if !taken.contains(&h) {
            taken.push(h);
            return h;
        }
        n += 1;
    }
}

fn ref_hashes(refs: &[Node]) -> Vec<u64> {
    refs.iter()
        .filter_map(|r| match r.get("Reference") {
            Some(Node::U64(h)) => Some(*h),
            _ => None,
        })
        .collect()
}

fn collect_bound_hashes(y: &Byml, out: &mut BS<u64>) {
    let Some(groups) = y.root.get("AiGroups").and_then(Node::as_arr) else {
        return;
    };
    for g in groups {
        let Some(refs) = g.get("References").and_then(Node::as_arr) else {
            continue;
        };
        out.extend(ref_hashes(refs));
    }
}

fn collect_targets(y: &Byml, bound: &BS<u64>, out: &mut Vec<TargetActor>) {
    let Some(acts) = y.root.get("Actors").and_then(Node::as_arr) else {
        return;
    };
    for a in acts {
        let Some(g) = a.get("Gyaml").and_then(Node::as_str) else {
            continue;
        };
        if !is_darkness_target(g) {
            continue;
        }
        let Some(h) = hash_of(a) else {
            continue;
        };
        let Some(pos) = translate_of(a) else {
            continue;
        };
        out.push(TargetActor { hash: h, pos, bound: bound.contains(&h), presence: a.get("Presence").cloned() });
    }
}

fn read_out_or_romfs(rf: &mut Romfs, outs: &[Out], path: &str) -> Res<Vec<u8>> {
    if let Some(o) = outs.iter().rev().find(|x| x.path == path) {
        return Ok(o.z.clone());
    }
    rf.read(path)
}

fn read_out_or_romfs_opt(rf: &mut Romfs, outs: &[Out], path: &str) -> Res<Option<Vec<u8>>> {
    if let Some(o) = outs.iter().rev().find(|x| x.path == path) {
        return Ok(Some(o.z.clone()));
    }
    rf.read_opt(path)
}

fn upsert_out(outs: &mut Vec<Out>, mut o: Out) {
    if let Some(slot) = outs.iter_mut().find(|x| x.path == o.path) {
        o.old = slot.old;
        *slot = o;
    } else {
        outs.push(o);
    }
}

fn ensure_list<'a>(y: &'a mut Byml, key: &str) -> Res<&'a mut Vec<Node>> {
    if y.root.get(key).is_none() {
        y.root.set(key, Node::Arr(Vec::new()));
    }
    match y.root.get_mut(key) {
        Some(Node::Arr(v)) => Ok(v),
        _ => Err(E::Format("deadhand darkness: expected array in banc")),
    }
}

fn parent_entry_name(p: &str) -> String {
    let trimmed: &str = p.strip_prefix("Work/").unwrap_or(p);
    match trimmed.strip_suffix(".gyml") {
        Some(base) => format!("{base}.bgyml"),
        None => trimmed.to_string(),
    }
}

fn resolve_field(orig: &BM<String, Byml>, name: &str, key: &str, depth: usize) -> Option<Node> {
    if depth > 16 {
        return None;
    }
    let b: &Byml = orig.get(name)?;
    if let Some(v) = b.root.get(key) {
        return Some(v.clone());
    }
    let p: &str = b.root.get("$parent").and_then(Node::as_str)?;
    resolve_field(orig, &parent_entry_name(p), key, depth + 1)
}

fn scale_fog_color(n: &Node, f: f32) -> Option<Node> {
    let Node::Map(m) = n else {
        return None;
    };
    let mut out: Vec<(String, Node)> = Vec::with_capacity(m.len());
    let mut hit: bool = false;
    for (k, v) in m {
        if matches!(k.as_str(), "R" | "G" | "B")
            && let Node::F32(x) = v
        {
            out.push((k.clone(), Node::F32(*x * f)));
            hit = true;
        } else if k == "A" {
            out.push((k.clone(), Node::F32(1.0)));
        } else {
            out.push((k.clone(), v.clone()));
        }
    }
    if hit { Some(Node::Map(out)) } else { None }
}

fn set_nested_f32(orig: &BM<String, Byml>, base_name: &str, target: &mut Byml, pk: &str, sk: &str, val: f32) {
    if target.root.get(pk).is_none() {
        let base: Node = resolve_field(orig, base_name, pk, 0).unwrap_or_else(|| Node::Map(Vec::new()));
        target.root.set(pk, base);
    }
    if let Some(sub) = target.root.get_mut(pk) {
        sub.set(sk, Node::F32(val));
    }
}

fn pick_base_palette(orig: &BM<String, Byml>, map: &str) -> String {
    if map.starts_with("HyruleField") && orig.contains_key(HYRULE_FIELD_BASE) {
        return HYRULE_FIELD_BASE.to_string();
    }
    let exact: String = format!("{PAL_DIR}{map}{PAL_EXT}");
    if orig.contains_key(&exact) {
        return exact;
    }
    let stripped: &str = map
        .strip_suffix("_Child")
        .or_else(|| map.strip_suffix("_Adult"))
        .unwrap_or(map);
    let base_exact: String = format!("{PAL_DIR}{stripped}{PAL_EXT}");
    if orig.contains_key(&base_exact) {
        return base_exact;
    }
    for suffix in ["_Bluesky_3_Noon", "_BlueSky_3_Noon", "_Noon"] {
        let cand: String = format!("{PAL_DIR}{stripped}{suffix}{PAL_EXT}");
        if orig.contains_key(&cand) {
            return cand;
        }
    }
    OUTDOOR_FALLBACK.to_string()
}

fn build_tier_palette(orig: &BM<String, Byml>, base_name: &str, spec: &RingSpec) -> Res<Vec<u8>> {
    let mut b: Byml = orig
        .get(base_name)
        .ok_or_else(|| E::Msg(format!("deadhand darkness: missing base palette {base_name}")))?
        .clone();
    let bgdif: f32 = resolve_field(orig, base_name, "BgDifIntensity", 0)
        .and_then(|n| node_f32(&n))
        .unwrap_or(0.0);
    let is_dungeon: bool = bgdif.abs() < 1e-4;
    if is_dungeon {
        if let Some(ev) = resolve_field(orig, base_name, "ExposureValue", 0).and_then(|n| node_f32(&n)) {
            b.root.set("ExposureValue", Node::F32(ev * (1.0 + spec.dungeon_t)));
        }
        for k in ["HemiLightIntensity", "AmbientIntensity", "SubCharaLightIntensity"] {
            if let Some(v) = resolve_field(orig, base_name, k, 0).and_then(|n| node_f32(&n)) {
                b.root.set(k, Node::F32(v * spec.hemi));
            }
        }
    } else {
        for k in OUTDOOR_ZERO {
            if let Some(v) = resolve_field(orig, base_name, k, 0).and_then(|n| node_f32(&n)) {
                b.root.set(k, Node::F32(v * spec.bgdif));
            }
        }
        for k in OUTDOOR_DIM {
            if let Some(v) = resolve_field(orig, base_name, k, 0).and_then(|n| node_f32(&n)) {
                b.root.set(k, Node::F32(v * spec.hemi));
            } else {
                b.root.set(k, Node::F32(spec.hemi));
            }
        }
        for k in OUTDOOR_FOG {
            if let Some(v) = resolve_field(orig, base_name, k, 0).and_then(|n| node_f32(&n)) {
                b.root.set(k, Node::F32(v * spec.fog_rgb));
            }
        }
    }
    if let Some(fc) = resolve_field(orig, base_name, "FogColor", 0)
        && let Some(scaled) = scale_fog_color(&fc, spec.fog_rgb)
    {
        b.root.set("FogColor", scaled);
    }
    b.root.set("FogStart", Node::F32(spec.fog_start));
    b.root.set("FogEnd", Node::F32(spec.fog_end));
    b.root.set("VolumeFogIsEnabled", Node::Bool(true));
    b.root.set("VolumeFogEnableFog1", Node::Bool(true));
    b.root.set("VolumeFogEnableFog2", Node::Bool(true));
    set_nested_f32(orig, base_name, &mut b, "VolumeFogParams1", "NearDensity", spec.vf_near);
    set_nested_f32(orig, base_name, &mut b, "VolumeFogParams2", "FarDensity", spec.vf_far);
    b.write()
}

fn tier_pal_name(map: &str, tier_idx: usize) -> String {
    format!("OotrrDH_{map}_T{}", tier_idx + 1)
}

fn logic_paths(map: &str, suffix: &str) -> (String, String) {
    let stem: String = format!("Ootrr_DH_Dark_{map}_{suffix}");
    (format!("Logic/Module/{stem}.logic.module.ain"), format!("Logic/{stem}.logic.module.ainb"))
}

fn retitle(a: &mut Ainb, title: &str) {
    let o: u32 = a.pool.add(title);
    a.hdr[0x08..0x0c].copy_from_slice(&o.to_le_bytes());
}

fn owner_create_src(a: &Ainb, el: usize) -> Option<(usize, i16)> {
    let idx: usize = a.find_in(el, BOOL, CREATE)?;
    let inp: crate::ainb::Input = a.input(BOOL, idx)?;
    if inp.src >= 0 {
        let src: usize = inp.src as usize;
        a.query_pos(src)?;
        Some((src, inp.plug))
    } else {
        None
    }
}

fn wire_ring_entries(
    a: &mut Ainb,
    map: &str,
    suffix: &str,
    entries: &[(Option<(usize, i16)>, Option<(usize, i16)>, [String; 5])],
) -> Res<()> {
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();

    let mut ring_hits: [Vec<(usize, u16)>; 5] = [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()];

    for (idx, (create_src, dead_src, area_ids)) in entries.iter().enumerate() {
        for (k, aid) in area_ids.iter().enumerate() {
            let aname: Vec<u8> = a.pool.add(aid).to_le_bytes().to_vec();
            let seed_a: String = format!("{SEED} {map} {suffix} area {idx} {k}");
            let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
                .prop(STR, "AddLayer", empty.clone())
                .prop(STR, NAME, aname)
                .prop(STR, "Layer", player.clone());
            area = match *create_src {
                Some((src, plug)) => area.linked(BOOL, CREATE, src, plug),
                None => area.idle(BOOL, CREATE, one.clone()),
            };
            area = match *dead_src {
                Some((src, plug)) => area.linked(BOOL, DELETE, src, plug),
                None => area.idle(BOOL, DELETE, zero.clone()),
            };
            area = area
                .idle(BOOL, RESPAWN, zero.clone())
                .spare(BOOL, "Dead")
                .spare(BOOL, "Logic_Alive")
                .out_ptr("SensorHitInfo", POINTER);
            area.role = QUERY;
            let area_at: usize = a.add_node(&area)?;

            let seed_h: String = format!("{SEED} {map} {suffix} hit {idx} {k}");
            let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
                .prop(BOOL, "NoEventPause", one.clone())
                .idle(INT, "ActorNum", one.clone())
                .idle(BOOL, "IsRecordContactActorLink", zero.clone())
                .idle(BOOL, "SendMessage", zero.clone())
                .constant(STR, "ActorName", player.clone())
                .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
                .out(BOOL, "IsHit")
                .spare(BOOL, "IsNotHit")
                .spare_ptr("ContactActorLinkPtr", POINTER);
            hit.role = QUERY;
            let hit_at: usize = a.add_node(&hit)?;
            ring_hits[k].push((hit_at, 0));
        }
    }

    let mut any_ring: [usize; 5] = [0; 5];
    for (k, hits) in ring_hits.iter().enumerate() {
        let seed_or: String = format!("{SEED} {map} {suffix} any {k}");
        any_ring[k] = multi_node(a, OR, &seed_or, hits)?;
    }

    for k in 0..5 {
        let (from_el, from_plug): (usize, i16) = if k == 4 {
            (any_ring[4], 1)
        } else {
            let mut inputs: Vec<(usize, u16)> = Vec::with_capacity(5 - k);
            inputs.push((any_ring[k], 1));
            for &inner in &any_ring[(k + 1)..5] {
                inputs.push((inner, 0));
            }
            let seed_and: String = format!("{SEED} {map} {suffix} excl {k}");
            let excl: usize = multi_node(a, AND, &seed_and, &inputs)?;
            (excl, 1)
        };

        let pal_name: String = tier_pal_name(map, k);
        let pal_res: String = format!("Work/WorldMgr/ResEnvPalette/{pal_name}.game__wm__ResEnvPalette.gyml");
        let pal_bytes: Vec<u8> = a.pool.add(&pal_res).to_le_bytes().to_vec();
        let seed_p: String = format!("{SEED} {map} {suffix} env {k}");
        let mut hold: Spec = Spec::node(ENV_HOLD, &seed_p)
            .constant(INT, "ChangeSpeed", CHANGE_SPEED.to_le_bytes().to_vec())
            .constant(INT, "Priority", ENV_PRIORITY.to_le_bytes().to_vec())
            .linked(BOOL, "BootUp", from_el, from_plug)
            .constant(STR, "EnvPaletteResName", pal_bytes)
            .idle(STR, "EnvTimeTableResName", empty.clone());
        hold.role = QUERY;
        a.add_node(&hold)?;
    }

    Ok(())
}

fn wire_ring_group(
    a: &mut Ainb,
    map: &str,
    suffix: &str,
    entries: &[(Option<String>, [String; 5])],
) -> Res<()> {
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let mut wired: Vec<(Option<(usize, i16)>, Option<(usize, i16)>, [String; 5])> = Vec::with_capacity(entries.len());
    for (idx, (enemy_id, area_ids)) in entries.iter().enumerate() {
        let dead_src: Option<(usize, i16)> = match enemy_id.as_deref() {
            Some(eid) => {
                let name_b: Vec<u8> = a.pool.add(eid).to_le_bytes().to_vec();
                let seed_e: String = format!("{SEED} {map} {suffix} enemy {idx}");
                let mut s: Spec = Spec::node(NODE, &seed_e)
                    .prop(STR, NAME, name_b)
                    .idle(BOOL, CREATE, one.clone())
                    .idle(BOOL, DELETE, zero.clone())
                    .idle(BOOL, RESPAWN, zero.clone())
                    .out(BOOL, "Dead")
                    .spare(BOOL, "Logic_Alive");
                s.role = QUERY;
                Some((a.add_node(&s)?, 0))
            }
            None => None,
        };
        wired.push((None, dead_src, area_ids.clone()));
    }
    wire_ring_entries(a, map, suffix, &wired)
}

fn make_ring_areas(
    acts: &mut Vec<Node>,
    raws: &[&[u8]],
    taken_h: &mut Vec<u64>,
    taken_id: &mut Vec<String>,
    map: &str,
    suffix: &str,
    i: usize,
    t: &TargetActor,
) -> (Vec<Node>, [String; 5]) {
    let mut area_ids: [String; 5] = [String::new(), String::new(), String::new(), String::new(), String::new()];
    let mut refs: Vec<Node> = Vec::with_capacity(5);
    for (k, spec) in RINGS.iter().enumerate() {
        let radius: f32 = spec.radius;
        let ah: u64 = next_hash(raws, taken_h, &format!("{SEED} {map} {suffix} area {i} {k}"));
        let aid: String = id_for("Area", &format!("{SEED} {map} {suffix} area {i} {k}"), taken_id);
        taken_id.push(aid.clone());
        let pos: [f32; 3] = [t.pos[0], t.pos[1] - radius, t.pos[2]];
        let mut an: Node = actor("Area", ah, pos, [0.0; 3]);
        let d: f32 = radius * 2.0;
        an.set("Scale", floats([d, d, d]));
        if let Some(pres) = &t.presence {
            an.set("Presence", pres.clone());
        }
        acts.push(an);
        refs.push(link(&aid, ah));
        area_ids[k] = aid;
    }
    (refs, area_ids)
}

fn wire_banc_side(
    rf: &mut Romfs,
    base_graph: &[u8],
    map: &str,
    suffix: &str,
    path: String,
    dict: u32,
    raw: &[u8],
    other_raw: &[u8],
    targets: &[TargetActor],
    outs: &mut Vec<Out>,
) -> Res<usize> {
    if targets.is_empty() {
        return Ok(0);
    }
    let raws: [&[u8]; 2] = [raw, other_raw];
    let mut y: Byml = Byml::parse(raw)?;
    let mut taken_h: Vec<u64> = Vec::new();
    let mut taken_id: Vec<String> = Vec::new();
    let mut unbound_refs: Vec<Node> = Vec::new();
    let mut unbound_wired: Vec<(Option<String>, [String; 5])> = Vec::new();
    let mut bound_by_group: BM<usize, Vec<(usize, String, &TargetActor)>> = BM::new();

    for (i, t) in targets.iter().enumerate() {
        if t.bound {
            let found: Option<(usize, String)> = y
                .root
                .get("AiGroups")
                .and_then(Node::as_arr)
                .and_then(|gs| {
                    gs.iter().enumerate().find_map(|(gi, ag)| {
                        let refs: &[Node] = ag.get("References")?.as_arr()?;
                        refs.iter().find_map(|r| {
                            (r.get("Reference") == Some(&Node::U64(t.hash)))
                                .then(|| r.get("Id").and_then(Node::as_str).map(|s| (gi, s.to_string())))
                                .flatten()
                        })
                    })
                });
            if let Some((gi, eid)) = found {
                bound_by_group.entry(gi).or_default().push((i, eid, t));
                continue;
            }
        }
        let eid: String = id_for(MOB_CLASS, &format!("{SEED} {map} {suffix} enemy {i}"), &taken_id);
        taken_id.push(eid.clone());
        unbound_refs.push(link(&eid, t.hash));
        let acts: &mut Vec<Node> = ensure_list(&mut y, "Actors")?;
        let (refs, area_ids): (Vec<Node>, [String; 5]) = make_ring_areas(acts, &raws, &mut taken_h, &mut taken_id, map, suffix, i, t);
        unbound_refs.extend(refs);
        unbound_wired.push((Some(eid), area_ids));
    }

    let mut placed: usize = 0;
    if !unbound_wired.is_empty() {
        let mut a: Ainb = Ainb::parse(base_graph)?;
        wire_ring_group(&mut a, map, suffix, &unbound_wired)?;
        let bad: Vec<String> = audit(&a);
        if !bad.is_empty() {
            return Err(E::Msg(format!("deadhand darkness: logic graph for {map} {suffix} failed audit: {}", bad.join(", "))));
        }
        let (module_path, graph_path): (String, String) = logic_paths(map, suffix);
        let grp_h: u64 = next_hash(&raws, &mut taken_h, &format!("{SEED} {map} {suffix} group"));
        let members: Vec<u64> = ref_hashes(&unbound_refs);
        let mut grp: Node = Node::Map(Vec::new());
        grp.set("Hash", Node::U64(grp_h));
        grp.set("Logic", Node::Str(module_path));
        grp.set("References", Node::Arr(unbound_refs));
        let gs: &mut Vec<Node> = ensure_list(&mut y, "AiGroups")?;
        let pos: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > grp_h)).unwrap_or(gs.len());
        gs.insert(pos, grp);
        sync_load_groups(&mut y, &members);
        let graph_bytes: Vec<u8> = a.write()?;
        upsert_out(outs, Out { path: graph_path, old: 0, new: graph_bytes.len(), z: graph_bytes });
        placed += unbound_wired.len();
    }

    for (gi, items) in bound_by_group {
        let (ag_hash, logic): (u64, String) = {
            let gs: &[Node] = y.root.get("AiGroups").and_then(Node::as_arr).unwrap_or(&[]);
            let Some(ag) = gs.get(gi) else {
                continue;
            };
            let Some(h) = hash_of(ag) else {
                continue;
            };
            let Some(l) = ag.get("Logic").and_then(Node::as_str) else {
                continue;
            };
            (h, l.to_string())
        };
        let Some(stem) = logic.rsplit('/').next() else {
            continue;
        };
        let src_path: String = format!("Logic/{stem}b");
        let Some(src_raw) = read_out_or_romfs_opt(rf, outs, &src_path)? else {
            continue;
        };
        let mut a: Ainb = Ainb::parse(&src_raw)?;
        let mut bound_entries: Vec<(Option<(usize, i16)>, Option<(usize, i16)>, [String; 5])> = Vec::new();
        let mut added_refs: Vec<Node> = Vec::new();
        for (i, eid, t) in &items {
            let Some(owner_el) = (0..a.els.len()).find(|&el| a.prop_str(el, NAME) == Some(eid.as_str())) else {
                continue;
            };
            let Some(dead_plug) = dead_of(&a, owner_el) else {
                continue;
            };
            mark_read(&mut a, owner_el, dead_plug)?;
            let create_src: Option<(usize, i16)> = owner_create_src(&a, owner_el);
            let acts: &mut Vec<Node> = ensure_list(&mut y, "Actors")?;
            let (refs, area_ids): (Vec<Node>, [String; 5]) = make_ring_areas(acts, &raws, &mut taken_h, &mut taken_id, map, suffix, *i, t);
            added_refs.extend(refs);
            bound_entries.push((create_src, Some((owner_el, dead_plug)), area_ids));
        }
        if bound_entries.is_empty() {
            continue;
        }
        let tag: u32 = m32(format!("{SEED} {path} {ag_hash:016x}").as_bytes(), 0);
        let b_suffix: String = format!("{suffix}_{tag:08x}");
        wire_ring_entries(&mut a, map, &b_suffix, &bound_entries)?;
        let (module_path, graph_path): (String, String) = logic_paths(map, &b_suffix);
        retitle(&mut a, &format!("Ootrr_DH_Dark_{map}_{b_suffix}.logic.module"));
        let bad: Vec<String> = audit(&a);
        if !bad.is_empty() {
            return Err(E::Msg(format!("deadhand darkness: bound graph {graph_path} failed audit: {}", bad.join(", "))));
        }
        let graph_bytes: Vec<u8> = a.write()?;
        upsert_out(outs, Out { path: graph_path, old: 0, new: graph_bytes.len(), z: graph_bytes });
        if let Some(gs) = y.root.get_mut("AiGroups").and_then(Node::as_arr_mut)
            && let Some(ag) = gs.get_mut(gi)
        {
            ag.set("Logic", Node::Str(module_path));
            if let Some(refs) = ag.get_mut("References").and_then(Node::as_arr_mut) {
                refs.extend(added_refs);
                let members: Vec<u64> = ref_hashes(refs);
                sync_load_groups(&mut y, &members);
            }
        }
        placed += bound_entries.len();
    }

    if placed > 0 {
        let bs: Vec<u8> = y.write()?;
        upsert_out(
            outs,
            Out {
                path,
                old: raw.len(),
                new: bs.len(),
                z: zs::compress_raw(&bs, Some(dict))?,
            },
        );
    }
    Ok(placed)
}

pub fn stage(rf: &mut Romfs, outs: &mut Vec<Out>, skip_maps: &BS<String>) -> Res<usize> {
    let mut maps: BS<String> = BS::new();
    for o in outs.iter() {
        if let Some(m) = map_name_of_banc(&o.path)
            && !skip_maps.contains(m)
        {
            maps.insert(m.to_string());
        }
    }
    if maps.is_empty() {
        return Ok(0);
    }

    let mut per_map: BM<String, (Vec<TargetActor>, Vec<TargetActor>)> = BM::new();
    for map in &maps {
        let ps: String = map_file(map, "Static");
        let pd: String = map_file(map, "Dynamic");
        let Some(zs_s) = read_out_or_romfs_opt(rf, outs, &ps)? else {
            continue;
        };
        let Some(zs_d) = read_out_or_romfs_opt(rf, outs, &pd)? else {
            continue;
        };
        let raw_s: Vec<u8> = rf.zs.decompress(&zs_s)?;
        let raw_d: Vec<u8> = rf.zs.decompress(&zs_d)?;
        let ys: Byml = Byml::parse(&raw_s)?;
        let yd: Byml = Byml::parse(&raw_d)?;
        let mut bound: BS<u64> = BS::new();
        collect_bound_hashes(&ys, &mut bound);
        collect_bound_hashes(&yd, &mut bound);
        let mut ts: Vec<TargetActor> = Vec::new();
        let mut td: Vec<TargetActor> = Vec::new();
        collect_targets(&ys, &bound, &mut ts);
        collect_targets(&yd, &bound, &mut td);
        if !ts.is_empty() || !td.is_empty() {
            per_map.insert(map.clone(), (ts, td));
        }
    }
    if per_map.is_empty() {
        return Ok(0);
    }

    let pal_zs: Vec<u8> = read_out_or_romfs(rf, outs, PALETTES)?;
    let pal_dict: u32 = dict_id(&pal_zs).unwrap_or(0);
    let pal_raw: Vec<u8> = rf.zs.decompress(&pal_zs)?;
    let mut entries: Vec<Entry> = sarc::parse(&pal_raw)?;
    let mut orig: BM<String, Byml> = BM::new();
    for e in &entries {
        if e.name.starts_with(PAL_DIR)
            && e.name.ends_with(PAL_EXT)
            && let Ok(b) = Byml::parse(&e.data)
        {
            orig.insert(e.name.clone(), b);
        }
    }

    let base_graph: Vec<u8> = rf.read(GRAPH)?;
    let mut total_targets: usize = 0;

    for (map, (ts, td)) in &per_map {
        let base_pal: String = pick_base_palette(&orig, map);
        for (k, spec) in RINGS.iter().enumerate() {
            let pname: String = tier_pal_name(map, k);
            let entry_name: String = format!("{PAL_DIR}{pname}{PAL_EXT}");
            let data: Vec<u8> = build_tier_palette(&orig, &base_pal, spec)?;
            entries.retain(|e| e.name != entry_name);
            entries.push(Entry { name: entry_name, data });
        }

        let ps: String = map_file(map, "Static");
        let pd: String = map_file(map, "Dynamic");
        let zs_s: Vec<u8> = read_out_or_romfs(rf, outs, &ps)?;
        let zs_d: Vec<u8> = read_out_or_romfs(rf, outs, &pd)?;
        let dict_s: u32 = dict_id(&zs_s).unwrap_or(BANC_DICT);
        let dict_d: u32 = dict_id(&zs_d).unwrap_or(BANC_DICT);
        let raw_s: Vec<u8> = rf.zs.decompress(&zs_s)?;
        let raw_d: Vec<u8> = rf.zs.decompress(&zs_d)?;

        total_targets += wire_banc_side(rf, &base_graph, map, "S", ps, dict_s, &raw_s, &raw_d, ts, outs)?;
        total_targets += wire_banc_side(rf, &base_graph, map, "D", pd, dict_d, &raw_d, &raw_s, td, outs)?;
    }

    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let new_sarc: Vec<u8> = sarc::write(&entries)?;
    let new_pal_zs: Vec<u8> = if pal_dict == 0 {
        zs::compress_raw(&new_sarc, None)?
    } else {
        zs::compress_raw(&new_sarc, Some(pal_dict))?
    };
    upsert_out(
        outs,
        Out {
            path: PALETTES.to_string(),
            old: pal_raw.len(),
            new: new_sarc.len(),
            z: new_pal_zs,
        },
    );

    Ok(total_targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf as PB;

    fn game() -> Option<Romfs> {
        let p: PB = PB::from(std::env::var("OOTRR_ROMFS").ok()?);
        p.is_dir().then(|| Romfs::open(&p).unwrap())
    }

    #[test]
    fn feat_dead_hand_darkness_targets_only_mobs_and_solos() {
        assert_eq!(map_name_of_banc("Banc/HyruleField/HyruleField_Child_Dynamic.bcett.byml.zs"), Some("HyruleField_Child"));
        assert_eq!(map_name_of_banc("Banc/DekuTree/DekuTree_Static.bcett.byml.zs"), Some("DekuTree"));
        assert!(is_darkness_target("Enemy_C_DeadHandMob"));
        assert!(is_darkness_target("Enemy_C_DeadHandSolo"));
        assert!(is_darkness_target("Enemy_C_L_DeadHandMob"));
        assert!(is_darkness_target("Enemy_C_XS_DeadHandSolo"));
        assert!(!is_darkness_target("Enemy_C_DeadHandHand"));
        assert!(!is_darkness_target("Enemy_C_DeadHandMobHand"));
        assert!(!is_darkness_target("Enemy_C_S_DeadHandHand"));
        assert!(!is_darkness_target("Enemy_DeadHand"));
        assert!(!is_darkness_target("Enemy_Octorok"));
    }

    #[test]
    fn feat_dead_hand_darkness_logic_graph_passes_audit() {
        let Some(rf) = game() else {
            return;
        };
        let base_graph: Vec<u8> = rf.read(GRAPH).unwrap();
        let mut a: Ainb = Ainb::parse(&base_graph).unwrap();
        let entries: Vec<(Option<String>, [String; 5])> = vec![
            (
                Some("Enemy_0".to_string()),
                [
                    "Area_0".to_string(),
                    "Area_1".to_string(),
                    "Area_2".to_string(),
                    "Area_3".to_string(),
                    "Area_4".to_string(),
                ],
            ),
        ];
        wire_ring_group(&mut a, "HyruleField_Child", "D", &entries).unwrap();
        let bad: Vec<String> = audit(&a);
        assert!(bad.is_empty(), "audit failed: {bad:?}");
        let bytes: Vec<u8> = a.write().unwrap();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn bug_upsert_out_preserves_original_old_size_for_rst_growth() {
        let mut outs: Vec<Out> = vec![Out { path: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), old: 1000, new: 2500, z: vec![1] }];
        upsert_out(&mut outs, Out { path: "Banc/Test/Test_Static.bcett.byml.zs".to_string(), old: 2500, new: 4200, z: vec![2] });
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].old, 1000);
        assert_eq!(outs[0].new, 4200);
    }

    #[test]
    fn bug_collect_bound_hashes_reads_reference_and_copies_presence() {
        let pres: Node = Node::Map(vec![("FlagName".to_string(), Node::Str("Ootrr_EnemySoul_DeadHand".to_string()))]);
        let mut dh: Node = actor(MOB_CLASS, 0x1234, [1.0, 2.0, 3.0], [0.0; 3]);
        dh.set("Presence", pres.clone());
        let grp: Node = Node::Map(vec![
            ("Hash".to_string(), Node::U64(0x9999)),
            ("References".to_string(), Node::Arr(vec![link("DeadHand_0", 0x1234)])),
        ]);
        let y: Byml = Byml {
            root: Node::Map(vec![
                ("Actors".to_string(), Node::Arr(vec![dh])),
                ("AiGroups".to_string(), Node::Arr(vec![grp])),
            ]),
            version: 7,
            big: false,
        };
        let mut bound: BS<u64> = BS::new();
        collect_bound_hashes(&y, &mut bound);
        assert!(bound.contains(&0x1234));
        let mut targets: Vec<TargetActor> = Vec::new();
        collect_targets(&y, &bound, &mut targets);
        assert_eq!(targets.len(), 1);
        assert!(targets[0].bound);
        assert_eq!(targets[0].presence, Some(pres));
    }

    const TEST_MAP: &str = "Banc/Test/Test_Static.bcett.byml.zs";

    fn load_grouped_mob() -> Byml {
        let lists: Node = Node::Arr(vec![Node::Arr(vec![Node::U64(3)]), Node::Arr(vec![Node::U64(5), Node::U64(7)])]);
        let mut root: Node = Node::Map(Vec::new());
        root.set("Actors", Node::Arr(vec![actor("Area", 3, [0.0; 3], [0.0; 3]), actor("Area", 5, [0.0; 3], [0.0; 3]), actor(MOB_CLASS, 7, [1.0, 2.0, 3.0], [0.0; 3])]));
        for k in crate::difficulty::ambush::GROUPS {
            root.set(k, lists.clone());
        }
        Byml { root, version: 7, big: false }
    }

    fn wire(rf: &mut Romfs, y: &Byml, suffix: &str, bound: bool, outs: &mut Vec<Out>) -> Byml {
        let mut hashes: BS<u64> = BS::new();
        collect_bound_hashes(y, &mut hashes);
        let mut targets: Vec<TargetActor> = Vec::new();
        collect_targets(y, &hashes, &mut targets);
        assert_eq!(targets.iter().map(|t| t.bound).collect::<Vec<bool>>(), [bound]);
        let graph: Vec<u8> = rf.read(GRAPH).unwrap();
        let raw: Vec<u8> = y.write().unwrap();
        let n: usize = wire_banc_side(rf, &graph, "Test", suffix, TEST_MAP.to_string(), BANC_DICT, &raw, &[], &targets, outs).unwrap();
        assert_eq!(n, 1);
        let o: &Out = outs.iter().find(|o| o.path == TEST_MAP).unwrap();
        Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap()
    }

    fn assert_rings_load_with_the_mob(y: &Byml, rings: usize) {
        crate::pot_slice::twin::place::assert_aigroup_load_groups(y);
        for k in crate::difficulty::ambush::GROUPS {
            let lists: &[Node] = y.root.get(k).unwrap().as_arr().unwrap();
            assert_eq!(lists.len(), 2, "{k}");
            assert_eq!(lists[0], Node::Arr(vec![Node::U64(3)]), "{k}");
            assert_eq!(lists[1].as_arr().unwrap().len(), 2 + rings, "{k}");
        }
    }

    #[test]
    fn bug_aigroup_load_groups_darkness_rings_load_with_a_free_dead_hand() {
        let Some(mut rf) = game() else {
            return;
        };
        let y: Byml = wire(&mut rf, &load_grouped_mob(), "S", false, &mut Vec::new());
        assert_rings_load_with_the_mob(&y, RINGS.len());
    }

    #[test]
    fn bug_aigroup_load_groups_darkness_rings_load_with_a_dead_hand_of_a_room() {
        let Some(mut rf) = game() else {
            return;
        };
        let mut outs: Vec<Out> = Vec::new();
        let room: Byml = wire(&mut rf, &load_grouped_mob(), "S", false, &mut outs);
        let y: Byml = wire(&mut rf, &room, "D", true, &mut outs);
        assert_rings_load_with_the_mob(&y, 2 * RINGS.len());
    }
}
