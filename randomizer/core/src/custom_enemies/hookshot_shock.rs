use std::collections::{BTreeMap as BM, BTreeSet as BS};

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::graft::{root, set_root, SEQUENTIAL, SIMULTANEOUS};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::custom_enemies::leevers::GLOBAL;
use crate::custom_enemies::pack::{self as pk, Made, Tables};
use crate::error::{Error as E, Res};
use crate::fight::apply::{ref_str_opt, refd_opt, resolve_ref};
use crate::fight::manifest::ManifestActor;
use crate::modpack::Pack;
use crate::murmur::murmur3_32;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use crate::staging::Out;
use crate::zs;

pub const RADIUS: f32 = 35.0;
pub const SENSOR: &str = "Foot_L";
pub const TAG: &str = "_OOTRR_HookshotShock";
pub const WINDOW: f32 = 6.0;
pub const COOLDOWN: f32 = 30.0;
pub const HEAP_EXTRA: i32 = 0x10000;
pub const ELECTRIC: u32 = 702910523;
pub const HIT: &str = "QuerySensorHitIsHitTgHookShot";
pub const FREE_TYPES: [(i32, u32); 2] = [(10, 703722629), (2, 2226336372)];
const COUNTER: u32 = 3704741704;
const STRONG: u32 = 2226336372;
const MOTION: u32 = 4269567940;
const LAYER: &str = "base";
const LIST: &str = "AttackParams";
const UNITS: &str = "RigidBodyControllerUnitAry";
const SHAPES: &str = "ShapeNamePathAry";
const BODIES: &str = "RigidBodySensorNamePathAry";
const CONTACTS: &str = "CColSensorNamePathAry";
const CONTACT: &str = "ContactCollectionName";
const CONTROLLERS: &str = "ControllerSensorNamePathAry";
const S32: usize = 0;
const BOOL: usize = 1;
const F32: usize = 2;

#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub actor: &'static str,
    pub family: &'static str,
    pub beside: &'static str,
    pub shock: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Active {
    pub set: String,
    pub controller: String,
    pub attack: String,
    pub graph: String,
}

pub struct Patched {
    pub es: Vec<Entry>,
    pub kind: i32,
    pub shared: Option<String>,
}

const fn single(actor: &'static str, beside: &'static str, shock: u32) -> Target {
    Target { actor, family: actor, beside, shock }
}

const fn tentacle(actor: &'static str) -> Target {
    Target { actor, family: "Enemy_Tentacle_Red", beside: "CounterAttack", shock: COUNTER }
}

pub const TARGETS: [Target; 8] = [
    single("Enemy_Tailpasaran", "Head", STRONG),
    single("Enemy_Biri", "Body", COUNTER),
    single("Enemy_Bari", "Shockwave", COUNTER),
    tentacle("Enemy_Tentacle_Red"),
    tentacle("Enemy_Tentacle_Blue"),
    tentacle("Enemy_Tentacle_Green"),
    single("Enemy_DungeonBoss_Barinade", "Body", STRONG),
    single("Enemy_DungeonBoss_Barinade_Jellyfish", "CounterAttack", COUNTER),
];

pub fn sources() -> Vec<String> {
    TARGETS.iter().map(|t| pk::pack_of(t.actor)).chain([GLOBAL.to_string()]).collect()
}

pub fn is_shape(path: &str) -> bool {
    path.contains(TAG)
}

fn listed(es: &[Entry], set: &str, key: &str, name: &str) -> Res<Option<String>> {
    let Some(e) = es.iter().find(|e| e.name == set) else {
        return Ok(None);
    };
    let y: Byml = Byml::parse(&e.data)?;
    let row: Option<&Node> = y.root.get(key).and_then(Node::as_arr).and_then(|a| a.iter().find(|r| named(r, name)));
    Ok(row.and_then(|r| r.get("FilePath")).and_then(Node::as_str).and_then(resolve_ref).filter(|p| es.iter().any(|e| e.name == *p)))
}

pub fn active(es: &[Entry], actor: &str) -> Res<Active> {
    let own: String = pk::actor_file(actor);
    let miss = |what: &str| E::Msg(format!("hookshot shock: {actor} names no {what} in its pack"));
    let physics: String = refd_opt(es, &own, "Components/PhysicsRef").ok_or_else(|| miss("PhysicsParam"))?;
    let set: String = refd_opt(es, &physics, "ControllerSetPath").ok_or_else(|| miss("ControllerSetParam"))?;
    let controller: String = listed(es, &set, CONTROLLERS, "Atk")?.ok_or_else(|| miss("attack controller"))?;
    let params: String = refd_opt(es, &own, "Components/GameParameterTableRef").ok_or_else(|| miss("GameParameterTable"))?;
    let attack: String = refd_opt(es, &params, "Components/gamebalance_AttackParam").ok_or_else(|| miss("AttackParam"))?;
    let brain: String = [("Components/AIInfoRef", "RootAIRef"), ("Components/BSARef", "UtilityAinPath")]
        .into_iter()
        .find_map(|(at, key)| refd_opt(es, &own, at).and_then(|p| ref_str_opt(es, &p, key)))
        .ok_or_else(|| miss("AI graph"))?;
    let stem: &str = brain.rsplit('/').next().and_then(|f| f.strip_suffix(".ain")).ok_or_else(|| miss("AI graph file"))?;
    Ok(Active { set, controller, attack, graph: format!("AI/{stem}.ainb") })
}

fn shape_file(family: &str) -> String {
    format!("Phive/ShapeParam/{family}{TAG}.phive__ShapeParam.bgyml")
}

fn body_file(family: &str) -> String {
    format!("Phive/RigidBodySensorParam/{family}{TAG}.phive__RigidBodySensorParam.bgyml")
}

fn shape_name() -> &'static str {
    TAG.trim_start_matches('_')
}

fn k(s: &str, n: Node) -> (String, Node) {
    (s.to_string(), n)
}

fn text(s: &str) -> Node {
    Node::Str(s.to_string())
}

fn cube(v: f32) -> Node {
    Node::Map(vec![k("X", Node::F32(v)), k("Y", Node::F32(v)), k("Z", Node::F32(v))])
}

fn bytes(root: Node) -> Res<Vec<u8>> {
    let y: Byml = Byml { root, version: 7, big: false };
    y.write()
}

fn sphere(r: f32) -> Res<Vec<u8>> {
    let calc: Node = Node::Map(vec![
        k("Axis", cube(0.0)),
        k("Center", cube(0.0)),
        k("Max", cube(r)),
        k("Min", cube(-r)),
        k("Tensor", cube(0.4 * r * r)),
        k("Volume", Node::F32(4.0 / 3.0 * std::f32::consts::PI * r * r * r)),
    ]);
    let part: Node = Node::Map(vec![k("MaterialPresets", Node::Arr(vec![text("Material_Character")])), k("Radius", Node::F32(r))]);
    bytes(Node::Map(vec![k("AutoCalc", calc), k("Sphere", Node::Arr(vec![part]))]))
}

fn body(layer: &str) -> Res<Vec<u8>> {
    bytes(Node::Map(vec![k("EnableLayerHitMask", text("HitToPlayer")), k("LayerSensor", text(layer)),k("MotionType", Node::U32(MOTION)), k("ShapeName", text(shape_name()))]))
}

fn named(n: &Node, name: &str) -> bool {
    n.get("Name").and_then(Node::as_str) == Some(name)
}

fn edit(es: &mut [Entry], who: &str, path: &str, f: impl FnOnce(&mut Node) -> Res<()>) -> Res<()> {
    let e: &mut Entry = es.iter_mut().find(|e| e.name == path).ok_or_else(|| E::Msg(format!("hookshot shock: the pack of {who} has no {path}")))?;
    let mut y: Byml = Byml::parse(&e.data)?;
    f(&mut y.root)?;
    e.data = y.write()?;
    Ok(())
}

fn rows<'a>(n: &'a mut Node, who: &str, key: &str) -> Res<&'a mut Vec<Node>> {
    n.get_mut(key).and_then(Node::as_arr_mut).ok_or_else(|| E::Msg(format!("hookshot shock: {who} has no {key} list")))
}

fn push_named(list: &mut Vec<Node>, who: &str, name: &str, row: Node) -> Res<()> {
    if list.iter().any(|r| named(r, name)) {
        return Err(E::Msg(format!("hookshot shock: {who} already has {name}")));
    }
    list.push(row);
    Ok(())
}

fn path_row(file: &str, name: &str) -> Node {
    Node::Map(vec![k("FilePath", Node::Str(pk::work(file))), k("Name", text(name))])
}

fn is(n: &Node, key: &str, v: u32) -> bool {
    n.get(key) == Some(&Node::U32(v))
}

fn attack(n: &mut Node, t: &Target) -> Res<i32> {
    let list: &mut Vec<Node> = rows(n, t.actor, LIST)?;
    let sensor: Node = Node::U32(murmur3_32(SENSOR.as_bytes(), 0));
    if list.iter().any(|r| r.get("AtSensors").and_then(Node::as_arr).is_some_and(|a| a.contains(&sensor))) {
        return Err(E::Msg(format!("hookshot shock: {} already attacks with {SENSOR}", t.actor)));
    }
    let (index, hash): (i32, u32) =
        FREE_TYPES.into_iter().find(|(_, h)| !list.iter().any(|r| is(r, "AttackType", *h))).ok_or_else(|| E::Msg(format!("hookshot shock: {} has no free attack type", t.actor)))?;
    let electric = |r: &Node| r.get("DamageElements").and_then(Node::as_arr).is_some_and(|a| a.contains(&Node::U32(ELECTRIC)));
    let mut row: Node =
        list.iter().find(|r| is(r, "AttackType", t.shock) && electric(r)).cloned().ok_or_else(|| E::Msg(format!("hookshot shock: {} has no electric attack to copy", t.actor)))?;
    row.set("AttackType", Node::U32(hash));
    row.set("AtSensors", Node::Arr(vec![sensor]));
    row.set("DamageElements", Node::Arr(vec![Node::U32(ELECTRIC)]));
    list.push(row);
    Ok(index)
}

fn s32(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn f32b(v: f32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn b(v: bool) -> Vec<u8> {
    u32::from(v).to_le_bytes().to_vec()
}

fn count(a: &mut Ainb, seed: &str, frames: f32) -> Res<usize> {
    a.add_node(
        &Spec::node("ExecuteGenericCounterByPlug", seed)
            .idle(S32, "ResultBeforeFinish", s32(0))
            .idle(S32, "ResultOnFinish", s32(2))
            .constant(F32, "BaseFrameTime", f32b(frames))
            .idle(F32, "RandomTimeMax", f32b(0.0))
            .out(F32, "ElapsedFrameTime")
            .out(F32, "PercentComplete")
            .out(F32, "RemainingFrameTime"),
    )
}

pub fn watch(raw: &[u8], who: &str, attack_type: i32) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(HIT).is_empty() {
        return Err(E::Msg(format!("hookshot shock: the graph of {who} already watches the hookshot")));
    }
    let old: usize = root(&a).ok_or_else(|| E::Msg(format!("hookshot shock: the graph of {who} has no root")))?;
    let mut ask: Spec = Spec::node(HIT, "ootrr-hookshock#ask").prop(BOOL, "IsCheckPlayerAttackOnly", b(false)).prop(BOOL, "OutputOnlyOnEnter", b(false)).out(BOOL, "IsHit").out(BOOL, "IsHitHookShot");
    ask.role = QUERY;
    let ask: usize = a.add_node(&ask)?;
    let hooked: usize = a.add_node(&Spec::query("QueryLogicalConjunction", "ootrr-hookshock#hooked").linked(BOOL, "ValueA", ask, 0).linked(BOOL, "ValueB", ask, 1).out(BOOL, "Result"))?;
    let wait: usize = a.add_node(&Spec::node("ExecuteGenericBoolForceResult", "ootrr-hookshock#wait").prop(S32, "FalseResult", s32(0)).prop(S32, "TrueResult", s32(2)).linked(BOOL, "Bool", hooked, 0))?;
    let window: usize = count(&mut a, "ootrr-hookshock#window", WINDOW)?;
    let shock: usize = a.add_node(
        &Spec::node("ExecuteSensorHitSetupAttack", "ootrr-hookshock#shock")
            .idle(S32, "AttackDirection", s32(0))
            .constant(S32, "AttackType", s32(attack_type))
            .idle(S32, "ExtraAttributes", s32(0))
            .idle(S32, "ExtraDamage", s32(0))
            .idle(F32, "DamageRate", f32b(1.0)),
    )?;
    let both: usize = a.add_node(&Spec::composite(SIMULTANEOUS, "ootrr-hookshock#both").prop(S32, "EndPolicy", s32(0)).prop(S32, "ResultPolicy", s32(1)).kid(window, "").kid(shock, ""))?;
    let rest: usize = count(&mut a, "ootrr-hookshock#rest", COOLDOWN)?;
    let cycle: usize = a.add_node(
        &Spec::composite(SEQUENTIAL, "ootrr-hookshock#cycle")
            .prop(S32, "BusyPolicy", s32(0))
            .prop(S32, "NumLoop", s32(0))
            .prop(S32, "PlayPolicy", s32(0))
            .prop(S32, "ResultPolicy", s32(0))
            .prop(BOOL, "IsDelayJudge", b(false))
            .prop(BOOL, "IsLoop", b(true))
            .prop(BOOL, "IsUpdateNextInFrame", b(false))
            .kid(wait, "")
            .kid(both, "")
            .kid(rest, ""),
    )?;
    let top: usize = a.add_node(&Spec::composite(SIMULTANEOUS, "ootrr-hookshock#root").prop(S32, "EndPolicy", s32(0)).prop(S32, "ResultPolicy", s32(0)).kid(old, "").kid(cycle, ""))?;
    set_root(&mut a, top)?;
    let bad: Vec<String> = crate::ainb::audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("hookshot shock: the graph of {who} has problems: {}", bad.join(", "))));
    }
    a.write()
}

fn watch_in(es: &mut [Entry], who: &str, graph: &str, attack_type: i32) -> Res<()> {
    let e: &mut Entry = es.iter_mut().find(|e| e.name == graph).ok_or_else(|| E::Msg(format!("hookshot shock: {graph} is missing for {who}")))?;
    e.data = watch(&e.data, who, attack_type)?;
    Ok(())
}

pub fn patch(base: &[Entry], t: &Target) -> Res<Patched> {
    let at: Active = active(base, t.actor)?;
    let near: String = listed(base, &at.set, BODIES, t.beside)?.ok_or_else(|| E::Msg(format!("hookshot shock: {} loads no {} sensor", t.actor, t.beside)))?;
    let layer: String = ref_str_opt(base, &near, "LayerSensor").ok_or_else(|| E::Msg(format!("hookshot shock: {near} has no sensor layer")))?;
    let mut es: Vec<Entry> = base.to_vec();
    let mut kind: i32 = 0;
    edit(&mut es, t.actor, &at.attack, |n| {
        kind = attack(n, t)?;
        Ok(())
    })?;
    edit(&mut es, t.actor, &at.set, |n| {
        push_named(rows(n, t.actor, SHAPES)?, t.actor, shape_name(), path_row(&shape_file(t.family), shape_name()))?;
        push_named(rows(n, t.actor, BODIES)?, t.actor, SENSOR, path_row(&body_file(t.family), SENSOR))
    })?;
    let mut contact: String = String::new();
    edit(&mut es, t.actor, &at.controller, |n| {
        let units: &mut Vec<Node> = rows(n, t.actor, UNITS)?;
        let mut unit: Node = units.iter().find(|u| named(u, t.beside)).cloned().ok_or_else(|| E::Msg(format!("hookshot shock: {} has no {} sensor", t.actor, t.beside)))?;
        contact = unit.get(CONTACT).and_then(Node::as_str).unwrap_or_default().to_string();
        unit.set("Name", text(SENSOR));
        unit.set("ShapeName", text(shape_name()));
        push_named(units, t.actor, SENSOR, unit)
    })?;
    if listed(base, &at.set, CONTACTS, &contact)?.is_none() {
        return Err(E::Msg(format!("hookshot shock: {} loads no contact collection {contact:?}", t.actor)));
    }
    for (name, data) in [(shape_file(t.family), sphere(RADIUS)?), (body_file(t.family), body(&layer)?)] {
        if es.iter().any(|e| e.name == name) {
            return Err(E::Msg(format!("hookshot shock: {} already has {name}", t.actor)));
        }
        es.push(Entry { name, data });
    }
    let shared: Option<String> = if es.iter().any(|e| e.name == at.graph) {
        watch_in(&mut es, t.actor, &at.graph, kind)?;
        None
    } else {
        Some(at.graph)
    };
    Ok(Patched { es, kind, shared })
}

pub fn chosen(only: Option<&BS<String>>) -> Vec<&'static Target> {
    TARGETS.iter().filter(|t| only.is_none_or(|set| TARGETS.iter().any(|o| o.family == t.family && set.contains(o.actor)))).collect()
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, targets: &[&Target]) -> Res<Made> {
    let mut m: Made = Made::default();
    let mut tables: Tables = Tables::load(rf, have)?;
    let mut shared: BM<String, (&str, i32)> = BM::new();
    for &t in targets {
        let mut kind: i32 = 0;
        let mut graph: Option<String> = None;
        pk::stage_in_place_with_peers_heap(rf, have, rst, &mut m, &mut tables, t.actor, &[], HEAP_EXTRA, |base, _| {
            let p: Patched = patch(base, t)?;
            kind = p.kind;
            graph = p.shared;
            Ok(p.es)
        })?;
        if let Some(g) = graph
            && shared.insert(g, (t.actor, kind)).is_some_and(|(_, n)| n != kind)
        {
            return Err(E::Msg(format!("hookshot shock: {} needs another attack type than its shared graph", t.actor)));
        }
    }
    m.sizes.sort();
    m.sizes.dedup();
    m.grown.sort();
    m.grown.dedup();
    if !shared.is_empty() {
        let (raw, id): (Vec<u8>, u32) = pk::current(rf, have, GLOBAL)?;
        let mut es: Vec<Entry> = sarc::parse(&raw)?;
        for (graph, (who, kind)) in &shared {
            watch_in(&mut es, who, graph, *kind)?;
        }
        let out: Vec<u8> = sarc::write(&es)?;
        m.outs.push(Out { path: GLOBAL.to_string(), z: zs::compress_raw(&out, Some(id))?, old: raw.len(), new: out.len() });
    }
    tables.outs(&mut m.outs)?;
    Ok(m)
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, only: Option<&BS<String>>, actors: &mut BM<String, ManifestActor>) -> Res<usize> {
    let targets: Vec<&'static Target> = chosen(only);
    if targets.is_empty() {
        return Ok(0);
    }
    let n: usize = pk::write_staged(rf, pack, rst, "hookshot shock: no size table", |rf, have, t| stage(rf, have, t, &targets))?;
    for t in targets {
        let a: &mut ManifestActor = actors.entry(t.actor.to_string()).or_insert_with(|| ManifestActor { base: t.actor.to_string(), in_place: true, layers: Vec::new() });
        if !a.layers.iter().any(|l| l == LAYER) {
            a.layers.push(LAYER.to_string());
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::size_clone::{build_clones, GlobalScale};
    use crate::difficulty::size_data::{table, SizeSpec, Tier};
    use crate::pickup_pack::rows::{own_heap, ACTOR_INFO};
    use crate::rsizetable;

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    fn game() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped: set OOTRR_ROMFS");
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn entries(rf: &mut Romfs, path: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(path).unwrap()).unwrap()
    }

    fn made(rf: &mut Romfs) -> (Rst, Made) {
        let t: Rst = rsizetable::load(rf).unwrap();
        let m: Made = stage(rf, &none, &t, &chosen(None)).unwrap();
        (t, m)
    }

    fn staged(rf: &mut Romfs, m: &Made, path: &str) -> Vec<Entry> {
        let z: &[u8] = &m.outs.iter().find(|o| o.path == path).unwrap().z;
        sarc::parse(&rf.zs.decompress(z).unwrap()).unwrap()
    }

    fn list(es: &[Entry], path: &str, key: &str) -> Vec<Node> {
        Byml::parse(&sarc::get(es, path).unwrap().data).unwrap().root.get(key).and_then(Node::as_arr).unwrap().to_vec()
    }

    fn radius(es: &[Entry], path: &str) -> Option<Node> {
        list(es, path, "Sphere")[0].get("Radius").cloned()
    }

    const TENTACLE_GRAPH: &str = "AI/Enemy_Tentacle_Red.utility.root.ainb";

    fn home(es: &[Entry], t: &Target, at: &Active) -> String {
        if sarc::get(es, &at.graph).is_some() { pk::pack_of(t.actor) } else { GLOBAL.to_string() }
    }

    fn assert_loads_the_shock(es: &[Entry], global: &[Entry], actor: &str, family: &str) {
        let at: Active = active(es, actor).unwrap();
        assert_eq!(listed(es, &at.set, SHAPES, shape_name()).unwrap(), Some(shape_file(family)), "{actor} {}", at.set);
        assert_eq!(listed(es, &at.set, BODIES, SENSOR).unwrap(), Some(body_file(family)), "{actor} {}", at.set);
        let sensor: Node = Node::U32(murmur3_32(SENSOR.as_bytes(), 0));
        let hits: Vec<Node> = list(es, &at.attack, LIST);
        let electric: usize = hits
            .iter()
            .filter(|r| r.get("AtSensors") == Some(&Node::Arr(vec![sensor.clone()])) && r.get("DamageElements") == Some(&Node::Arr(vec![Node::U32(ELECTRIC)])))
            .count();
        assert_eq!(electric, 1, "{actor} {}", at.attack);
        let units: Vec<Node> = list(es, &at.controller, UNITS);
        let unit: &Node = units.iter().find(|u| named(u, SENSOR)).unwrap();
        assert_eq!(unit.get("ShapeName").and_then(Node::as_str), Some(shape_name()), "{actor}");
        let contact: &str = unit.get(CONTACT).and_then(Node::as_str).unwrap();
        assert!(listed(es, &at.set, CONTACTS, contact).unwrap().is_some(), "{actor} {contact}");
        for u in &units {
            let name: &str = u.get("Name").and_then(Node::as_str).unwrap();
            assert!(listed(es, &at.set, BODIES, name).unwrap().is_some(), "{actor} {name}");
        }
        let graph: &Entry = sarc::get(es, &at.graph).or_else(|| sarc::get(global, &at.graph)).unwrap();
        let a: Ainb = Ainb::parse(&graph.data).unwrap();
        assert_eq!(a.find_els(HIT).len(), 1, "{actor} {}", at.graph);
        assert!(crate::ainb::audit(&a).is_empty(), "{actor} {}", at.graph);
    }

    #[test]
    fn regression_the_shock_lands_in_the_files_each_enemy_loads_after_the_enhanced_stage() {
        let Some(mut rf) = game() else { return };
        let load: std::path::PathBuf = std::env::temp_dir().join("ootrr-hookshock-after-enhanced");
        let _ = std::fs::remove_dir_all(&load);
        let pack: Pack = Pack::begin(&load, crate::TITLE_ID, "hookshock").unwrap();
        let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
        let mut actors: BM<String, ManifestActor> = BM::new();
        crate::fight::standalone::apply_shipped_in_place(&mut rf, &pack, &mut rst, true, &mut actors, &mut Vec::new(), &mut BM::new()).unwrap();
        let work: std::path::PathBuf = pack.work.join("romfs");
        let own = |rf: &mut Romfs, path: &str| -> Vec<Entry> {
            let z: Vec<u8> = std::fs::read(work.join(path)).unwrap_or_else(|_| rf.read(path).unwrap());
            sarc::parse(&rf.zs.decompress(&z).unwrap()).unwrap()
        };
        let mut moved: Vec<&str> = Vec::new();
        for t in &TARGETS {
            let path: String = pk::pack_of(t.actor);
            let was: Active = active(&entries(&mut rf, &path), t.actor).unwrap();
            let now: Active = active(&own(&mut rf, &path), t.actor).unwrap();
            if was.set != now.set && was.attack != now.attack {
                moved.push(t.actor);
            }
            assert_eq!((&was.graph, &was.controller), (&now.graph, &now.controller), "{}", t.actor);
        }
        assert_eq!(moved, ["Enemy_Tailpasaran", "Enemy_Biri", "Enemy_Bari"]);
        write(&mut rf, &pack, &mut rst, None, &mut actors).unwrap();
        let global: Vec<Entry> = own(&mut rf, GLOBAL);
        for t in &TARGETS {
            assert_loads_the_shock(&own(&mut rf, &pk::pack_of(t.actor)), &global, t.actor, t.family);
        }
        let mut clones: usize = 0;
        for t in &TARGETS {
            for tier in [Tier::M, Tier::L, Tier::Xl] {
                let Some(spec) = table().unwrap().spec(t.actor, tier) else { continue };
                let reqs: [(&str, &SizeSpec); 1] = [(t.actor, spec)];
                let c: Made = crate::staging::with_staged(&work, |have| build_clones(&mut rf, have, rst.as_ref().unwrap(), &reqs, GlobalScale::default())).unwrap();
                assert_loads_the_shock(&staged(&mut rf, &c, &pk::pack_of(&spec.actor)), &global, &spec.actor, t.family);
                clones += 1;
            }
        }
        assert!(clones > 0);
        let _ = std::fs::remove_dir_all(&load);
    }

    #[test]
    fn one_tentacle_brings_the_whole_family_and_no_target_means_no_work() {
        let one: BS<String> = BS::from(["Enemy_Tentacle_Blue".to_string()]);
        let names: Vec<&str> = chosen(Some(&one)).iter().map(|t| t.actor).collect();
        assert_eq!(names, ["Enemy_Tentacle_Red", "Enemy_Tentacle_Blue", "Enemy_Tentacle_Green"]);
        assert!(chosen(Some(&BS::from(["Enemy_Keese".to_string()]))).is_empty());
        assert_eq!(chosen(None).len(), 8);
    }

    #[test]
    fn every_pack_gains_one_electric_sensor_and_keeps_its_own_rows() {
        let Some(mut rf) = game() else { return };
        let (_, m): (Rst, Made) = made(&mut rf);
        for t in &TARGETS {
            let old: Vec<Entry> = entries(&mut rf, &pk::pack_of(t.actor));
            let new: Vec<Entry> = staged(&mut rf, &m, &pk::pack_of(t.actor));
            let at: Active = active(&old, t.actor).unwrap();
            assert_eq!(active(&new, t.actor).unwrap(), at, "{}", t.actor);
            let touched: [String; 4] = [at.attack.clone(), at.set.clone(), at.controller.clone(), at.graph.clone()];
            for e in old.iter().filter(|e| !touched.contains(&e.name)) {
                assert_eq!(sarc::get(&new, &e.name).unwrap().data, e.data, "{} {}", t.actor, e.name);
            }
            assert_eq!(new.len(), old.len() + 2, "{}", t.actor);
            for (path, key) in [(&at.attack, LIST), (&at.set, SHAPES), (&at.set, BODIES), (&at.controller, UNITS)] {
                let was: Vec<Node> = list(&old, path, key);
                let now: Vec<Node> = list(&new, path, key);
                assert_eq!(now.len(), was.len() + 1, "{} {key}", t.actor);
                assert_eq!(now[..was.len()], was[..], "{} {key}", t.actor);
            }
            let hits: Vec<Node> = list(&new, &at.attack, LIST);
            let row: &Node = hits.last().unwrap();
            assert_eq!(row.get("AtSensors"), Some(&Node::Arr(vec![Node::U32(3317227756)])), "{}", t.actor);
            assert_eq!(row.get("DamageElements"), Some(&Node::Arr(vec![Node::U32(ELECTRIC)])), "{}", t.actor);
            let mut units: Vec<Node> = list(&new, &at.controller, UNITS);
            let unit: Node = units.pop().unwrap();
            let mut like: Node = units.into_iter().find(|u| named(u, t.beside)).unwrap();
            assert_eq!(like.get("IsTrackingActor"), Some(&Node::Bool(true)), "{}", t.actor);
            like.set("Name", text(SENSOR));
            like.set("ShapeName", text(shape_name()));
            assert_eq!(unit, like, "{}", t.actor);
            assert_eq!(radius(&new, &shape_file(t.family)), Some(Node::F32(RADIUS)));
        }
    }

    #[test]
    fn the_new_attack_type_is_unused_and_its_index_is_the_one_the_graph_sets() {
        let Some(mut rf) = game() else { return };
        let (_, m): (Rst, Made) = made(&mut rf);
        for t in &TARGETS {
            let own: Vec<Entry> = staged(&mut rf, &m, &pk::pack_of(t.actor));
            let at: Active = active(&own, t.actor).unwrap();
            let home: String = home(&own, t, &at);
            let want: (i32, u32) = if home == GLOBAL { FREE_TYPES[1] } else { FREE_TYPES[0] };
            let hits: Vec<Node> = list(&own, &at.attack, LIST);
            assert_eq!(hits.iter().filter(|r| is(r, "AttackType", want.1)).count(), 1, "{}", t.actor);
            assert!(is(hits.last().unwrap(), "AttackType", want.1), "{}", t.actor);
            let es: Vec<Entry> = staged(&mut rf, &m, &home);
            let a: Ainb = Ainb::parse(&sarc::get(&es, &at.graph).unwrap().data).unwrap();
            let set: usize = *a.find_els("ExecuteSensorHitSetupAttack").last().unwrap();
            let pin: usize = a.find_in(set, S32, "AttackType").unwrap();
            assert_eq!(a.input(S32, pin).unwrap().val, s32(want.0), "{}", t.actor);
        }
    }

    #[test]
    fn every_graph_runs_its_old_root_beside_a_loop_and_passes_the_audit() {
        let Some(mut rf) = game() else { return };
        let (_, m): (Rst, Made) = made(&mut rf);
        for t in &TARGETS {
            let own: Vec<Entry> = staged(&mut rf, &m, &pk::pack_of(t.actor));
            let at: Active = active(&own, t.actor).unwrap();
            let home: String = home(&own, t, &at);
            let before: Ainb = Ainb::parse(&sarc::get(&entries(&mut rf, &home), &at.graph).unwrap().data).unwrap();
            let after: Ainb = Ainb::parse(&sarc::get(&staged(&mut rf, &m, &home), &at.graph).unwrap().data).unwrap();
            assert!(crate::ainb::audit(&after).is_empty(), "{}", t.actor);
            assert_eq!(after.els.len(), before.els.len() + 9, "{}", t.actor);
            let top: usize = root(&after).unwrap();
            let kids: Vec<usize> = after.params[top].group(2).iter().map(|g| g.a as usize).collect();
            assert_eq!((after.el_type(top), kids[0], kids.len()), (SIMULTANEOUS, root(&before).unwrap(), 2), "{}", t.actor);
            assert_eq!((after.el_type(kids[1]), after.params[kids[1]].group(2).len()), (SEQUENTIAL, 3), "{}", t.actor);
            assert_eq!(after.find_els(HIT).len(), 1, "{}", t.actor);
        }
    }

    #[test]
    fn the_three_tentacles_hold_the_same_copies_and_the_global_pack_changes_one_graph() {
        let Some(mut rf) = game() else { return };
        let (_, m): (Rst, Made) = made(&mut rf);
        let red: Vec<Entry> = staged(&mut rf, &m, &pk::pack_of("Enemy_Tentacle_Red"));
        for actor in ["Enemy_Tentacle_Blue", "Enemy_Tentacle_Green"] {
            let es: Vec<Entry> = staged(&mut rf, &m, &pk::pack_of(actor));
            let mut same: usize = 0;
            for e in &es {
                if let Some(r) = sarc::get(&red, &e.name) {
                    assert_eq!(r.data, e.data, "{actor} {}", e.name);
                    same += 1;
                }
            }
            assert!(same > 5, "{actor}");
        }
        let old: Vec<Entry> = entries(&mut rf, GLOBAL);
        let new: Vec<Entry> = staged(&mut rf, &m, GLOBAL);
        let changed: Vec<&str> = old.iter().zip(&new).filter(|(a, b)| a.data != b.data || a.name != b.name).map(|(a, _)| a.name.as_str()).collect();
        assert_eq!((old.len(), changed), (new.len(), vec![TENTACLE_GRAPH]));
    }

    #[test]
    fn every_new_or_grown_file_and_heap_is_paid_for() {
        let Some(mut rf) = game() else { return };
        let (old, m): (Rst, Made) = made(&mut rf);
        let info: Vec<u8> = rf.read_zs(ACTOR_INFO).unwrap();
        let was: Byml = Byml::parse(&info).unwrap();
        let z: Vec<u8> = m.outs.iter().find(|o| o.path == ACTOR_INFO).unwrap().z.clone();
        let now: Byml = Byml::parse(&rf.zs.decompress(&z).unwrap()).unwrap();
        for t in &TARGETS {
            assert!(own_heap(&now, t.actor).unwrap() >= own_heap(&was, t.actor).unwrap() + HEAP_EXTRA, "{}", t.actor);
        }
        let mut t: Rst = rsizetable::load(&mut rf).unwrap();
        pk::sized(&mut rf, &mut t, &m).unwrap();
        for path in sources() {
            assert!(t.get(&path).unwrap() > old.get(&path).unwrap(), "{path}");
            let before: Vec<Entry> = entries(&mut rf, &path);
            for e in staged(&mut rf, &m, &path) {
                match sarc::get(&before, &e.name) {
                    Some(b) if b.data.len() < e.data.len() => {
                        let more: u32 = (e.data.len() - b.data.len()) as u32;
                        assert!(t.get(&e.name).unwrap() >= old.get(&e.name).unwrap() + more, "{}", e.name);
                    }
                    Some(_) => {}
                    None => assert!(t.get(&e.name).unwrap() as usize > e.data.len(), "{}", e.name),
                }
            }
        }
    }

    #[test]
    fn a_second_patch_is_refused() {
        let Some(mut rf) = game() else { return };
        for t in &TARGETS {
            let p: Patched = patch(&entries(&mut rf, &pk::pack_of(t.actor)), t).unwrap();
            assert!(patch(&p.es, t).is_err(), "{}", t.actor);
        }
        let es: Vec<Entry> = entries(&mut rf, GLOBAL);
        let raw: Vec<u8> = watch(&sarc::get(&es, TENTACLE_GRAPH).unwrap().data, "x", 2).unwrap();
        assert!(watch(&raw, "x", 2).is_err());
    }

    #[test]
    fn a_sized_clone_shocks_at_the_same_range() {
        let Some(mut rf) = game() else { return };
        let (old, m): (Rst, Made) = made(&mut rf);
        let mut t: Rst = old;
        pk::sized(&mut rf, &mut t, &m).unwrap();
        let have = |p: &str| m.outs.iter().find(|o| o.path == p).map(|o| o.z.clone());
        let mut seen: usize = 0;
        for target in &TARGETS {
            for tier in [Tier::M, Tier::L, Tier::Xl] {
                let Some(spec) = table().unwrap().spec(target.actor, tier) else { continue };
                let reqs: [(&str, &SizeSpec); 1] = [(target.actor, spec)];
                let c: Made = build_clones(&mut rf, &have, &t, &reqs, GlobalScale::default()).unwrap();
                let es: Vec<Entry> = staged(&mut rf, &c, &pk::pack_of(&spec.actor));
                let shapes: Vec<Node> = list(&es, &active(&es, &spec.actor).unwrap().set, SHAPES);
                let row: &Node = shapes.iter().find(|r| named(r, shape_name())).unwrap();
                assert_eq!(row.get("FilePath").and_then(Node::as_str), Some(pk::work(&shape_file(target.family)).as_str()), "{}", spec.actor);
                assert_eq!(radius(&es, &shape_file(target.family)), Some(Node::F32(RADIUS)), "{}", spec.actor);
                assert!(es.iter().filter(|e| e.name.ends_with(".ainb")).all(|e| sarc::get(&staged(&mut rf, &m, &pk::pack_of(target.actor)), &e.name).is_some_and(|x| x.data == e.data)), "{}", spec.actor);
                seen += 1;
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn the_sources_name_every_pack_the_build_reads() {
        let s: Vec<String> = sources();
        assert_eq!(s.len(), 9);
        assert!(TARGETS.iter().all(|t| s.contains(&pk::pack_of(t.actor))) && s.contains(&GLOBAL.to_string()));
        assert!(is_shape(&shape_file("Enemy_Biri")) && !is_shape("Phive/ShapeParam/Enemy_Biri_Atk_Body.phive__ShapeParam.bgyml"));
        assert_eq!(murmur3_32(SENSOR.as_bytes(), 0), 3317227756);
    }
}
