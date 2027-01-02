use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::fields::{human, infer_unit, unit_text};
use super::stats;
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack as pk;
use crate::difficulty::size_shapes::unwork;
use crate::fight::apply::{behaviors, COUNTER, LIFE, SEQ, SIGHT};
use crate::fight::cards::{Tried, Type};
use crate::fight::recipe::{Change, Graph, Mode, Recipe};
use crate::json::Json as J;
use crate::sarc::Entry;

const DAMAGE_RATES: &str = "DamageRates";
const DEATH_PARAM: &str = "DeathParam";
const ENEMY_COMMON: &str = "EnemyCommonParam";
const MOVEMENT_PARAM: &str = "MovementParam";
const ATTACK_PARAM: &str = "AttackParam";
const ACTOR_HOLDER: &str = "ActorHolderParam";
const BB_TABLE: &str = "BlackboardParamTable";
const GPT_SKIP: [&str; 18] = [
    "EnemyCommonParam",
    "MovementParam",
    "gamebalance_AttackParam",
    "EnemyDictionaryParam",
    "PictureBookParam",
    "GameLODParam",
    "NaviAttentionParam",
    "RagdollReactionParam",
    "ConstantEmitterParam",
    "LockOnParam",
    "FoliageLikeBoneModifierParam",
    "GameCameraAlpha",
    "GamePhysicsControllerParam",
    "ImpactIntensityParam",
    "GhostPicturePerformerParam",
    "HariboteParam",
    "CctComponentPlayerRagdollParam",
    "RagdollKnockBackParam",
];
const MAX_COMPACT_UNEDITED: usize = 24;
const AI_DIR: &str = "AI/";
const BASIC_ATTACK_END: &str = ".action.basicattack.module.ainb";
const ACTIONSEQ_END: &str = ".actionseq.root.ainb";
const DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GraphRole {
    Fight,
    Swing,
    ActionSeq,
    Action,
    Interrupt,
    BrainRoot,
    BrainModule,
    Utility,
    ActionRoot,
    Root,
}

#[derive(Clone, Debug)]
pub(super) struct GraphEntry {
    pub id: String,
    pub title: String,
    pub graph: String,
    pub path: String,
    pub role: GraphRole,
}

struct Val {
    name: &'static str,
    unit: &'static str,
    file: &'static str,
    paths: &'static [&'static str],
    flip: bool,
    tried: bool,
}

const fn v(name: &'static str, unit: &'static str, file: &'static str, paths: &'static [&'static str]) -> Val {
    Val { name, unit, file, paths, flip: false, tried: false }
}

const fn v_tried(name: &'static str, unit: &'static str, file: &'static str, paths: &'static [&'static str]) -> Val {
    Val { name, unit, file, paths, flip: false, tried: true }
}

const fn down(name: &'static str, unit: &'static str, paths: &'static [&'static str]) -> Val {
    Val { name, unit, file: SIGHT, paths, flip: true, tried: false }
}

const NOTICES: [Val; 6] = [
    v_tried("Sight distance", "m", SIGHT, &["SightParam/DiscoverHorizontalRange"]),
    v("Sight angle", "\u{b0}", SIGHT, &["SightParam/DiscoverAngle"]),
    v("Sight range (up)", "m", SIGHT, &["SightParam/DiscoverVerticalRangeMax", "SightParam/DiscoverVerticalCloseRangeMax"]),
    down("Sight range (down)", "m", &["SightParam/DiscoverVerticalRangeMin", "SightParam/DiscoverVerticalCloseRangeMin"]),
    v("Walls block sight", "", SIGHT, &["SightParam/IsCastRayForSightOcclusion"]),
    v("Proximity sense range", "m", SIGHT, &["IntuitionParam/Range"]),
];

const LOSES: [Val; 4] = [
    v("Lose-sight distance", "m", SIGHT, &["SightParam/TrackHorizontalRange"]),
    v("Lose-sight range (up)", "m", SIGHT, &["SightParam/TrackVerticalRangeMax", "SightParam/TrackVerticalCloseRangeMax"]),
    down("Lose-sight range (down)", "m", &["SightParam/TrackVerticalRangeMin", "SightParam/TrackVerticalCloseRangeMin"]),
    v("Give-up delay", "", COUNTER, &["CounterDefine/Brain_LoseSightOfTarget/Setting/Default/Counter"]),
];

const STUNNED: [Val; 4] = [
    v("Stunned by Hookshot", "", SEQ, &["InterruptSeqParam/IsInterruptHookshot"]),
    v("Stunned by Deku Nut / Light", "", SEQ, &["InterruptSeqParam/IsInterruptLightChemical"]),
    v("Stunned by Fire", "", SEQ, &["InterruptSeqParam/IsInterruptCombust"]),
    v("Stunned by Ice", "", SEQ, &["InterruptSeqParam/IsInterruptFrozen"]),
];

const DYING: [Val; 1] = [v_tried("Max HP", "", LIFE, &["MaxLife"])];

const CURATED_GROUPS: [(&str, &[Val]); 4] = [
    ("Notices Link", &NOTICES),
    ("Loses Link", &LOSES),
    ("Stunned", &STUNNED),
    ("Defeated", &DYING),
];

pub struct Files<'a> {
    fixed: [(&'static str, Option<&'a [u8]>); 11],
    gpt_extra: Vec<(String, &'a [u8])>,
}

impl<'a> Files<'a> {
    fn raw(&self, key: &str) -> Option<&'a [u8]> {
        self.fixed
            .iter()
            .find(|x| x.0 == key)
            .and_then(|x| x.1)
            .or_else(|| self.gpt_extra.iter().find(|x| x.0 == key).map(|x| x.1))
    }

    pub(super) fn entries(&self) -> Vec<(&str, &'a [u8])> {
        let mut out: Vec<(&str, &'a [u8])> = Vec::new();
        for (k, v) in &self.fixed {
            if let Some(raw) = v {
                out.push((*k, *raw));
            }
        }
        for (k, raw) in &self.gpt_extra {
            out.push((k.as_str(), *raw));
        }
        out
    }

    fn has(&self, key: &str) -> bool {
        self.raw(key).is_some()
    }

    fn stored(&self, w: &Val) -> (J, f64) {
        let j: J = base_value(self.raw(w.file), w.paths[0]);
        let scale: f64 = if w.flip && j.as_f64().is_some_and(|x| x < 0.0) { -1.0 } else { 1.0 };
        (j, scale)
    }
}

fn walk<'a>(root: &'a Nd, path: &str) -> Option<&'a Nd> {
    path.split('/').try_fold(root, |n, s| match n {
        Nd::Arr(a) => s.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => n.get(s),
    })
}

fn json_of(n: &Nd) -> J {
    match n {
        Nd::Bool(b) => J::Bool(*b),
        Nd::I32(v) => J::Int(i64::from(*v)),
        Nd::U32(v) => J::Int(i64::from(*v)),
        Nd::I64(v) => J::Int(*v),
        Nd::F32(v) => J::Num((f64::from(*v) * 10000.0).round() / 10000.0),
        Nd::F64(v) => J::Num(*v),
        Nd::Str(s) => J::from(s.as_str()),
        _ => J::Null,
    }
}

fn base_value(file: Option<&[u8]>, path: &str) -> J {
    let Some(raw) = file else {
        return J::Null;
    };
    match By::parse(raw) {
        Ok(y) => walk(&y.root, path).map_or(J::Null, json_of),
        Err(_) => J::Null,
    }
}

fn changed<'a>(r: &'a Recipe, file: &str, path: &str) -> Option<&'a J> {
    r.changes.iter().rev().find_map(|c| match c {
        Change::Data { file: f, path: p, mode: Mode::Set, to: Some(t) } if f == file && p == path => Some(t),
        _ => None,
    })
}

fn entry<'a>(es: &'a [Entry], name: &str) -> Option<&'a [u8]> {
    es.iter().find(|e| e.name == name).map(|e| e.data.as_slice())
}

fn resolve_ref(r: &str) -> Option<String> {
    r.strip_prefix('?').map(str::to_string).or_else(|| unwork(r))
}

fn ref_str(es: &[Entry], from: Option<&[u8]>, path: &str) -> Option<String> {
    let mut cur: Option<&[u8]> = from;
    for _ in 0..DEPTH {
        let raw: &[u8] = cur?;
        let y: By = By::parse(raw).ok()?;
        if let Some(s) = walk(&y.root, path).and_then(Nd::as_str) {
            return Some(s.to_string());
        }
        let parent: &str = y.root.get("$parent").and_then(Nd::as_str)?;
        let p: String = resolve_ref(parent)?;
        cur = entry(es, &p);
    }
    None
}

fn refd<'a>(es: &'a [Entry], from: Option<&'a [u8]>, path: &str) -> Option<&'a [u8]> {
    let r: String = ref_str(es, from, path)?;
    let p: String = resolve_ref(&r)?;
    entry(es, &p)
}

fn ain_ref_path(es: &[Entry], from: Option<&[u8]>, key: &str) -> Option<String> {
    let r: String = ref_str(es, from, key)?;
    let file_part: &str = r.rsplit('/').next()?;
    let st: &str = file_part.strip_suffix(".ain").or_else(|| file_part.strip_suffix(".ainb"))?;
    let p: String = format!("{AI_DIR}{st}.ainb");
    es.iter().any(|e| e.name == p).then_some(p)
}

fn collect_bb_tables(es: &[Entry], info_path: &str, out: &mut Vec<String>, depth: usize) {
    if depth >= DEPTH {
        return;
    }
    let Some(raw) = entry(es, info_path) else {
        return;
    };
    let Ok(y) = By::parse(raw) else {
        return;
    };
    if let Some(arr) = y.root.get("BlackboardParamTables").and_then(Nd::as_arr) {
        for item in arr {
            if let Some(p) = item.as_str().and_then(resolve_ref)
                && !out.contains(&p)
            {
                out.push(p);
            }
        }
    }
    if let Some(up) = y.root.get("$parent").and_then(Nd::as_str).and_then(resolve_ref) {
        collect_bb_tables(es, &up, out, depth + 1);
    }
}

fn bb_table_bytes<'a>(es: &'a [Entry], actor: Option<&'a [u8]>, base: &str) -> Option<&'a [u8]> {
    let info_ref: String = ref_str(es, actor, "Components/BlackboardRef")?;
    let info_path: String = resolve_ref(&info_ref)?;
    let mut tables: Vec<String> = Vec::new();
    collect_bb_tables(es, &info_path, &mut tables, 0);
    let picked: &String = tables
        .iter()
        .find(|t| t.contains(base) && es.iter().any(|e| e.name == **t))
        .or_else(|| tables.iter().rev().find(|t| es.iter().any(|e| e.name == **t)))?;
    entry(es, picked)
}

fn collect_gpt_extra<'a>(es: &'a [Entry], gpt: Option<&'a [u8]>) -> Vec<(String, &'a [u8])> {
    let mut found: BM<String, &'a [u8]> = BM::new();
    let mut cur: Option<&'a [u8]> = gpt;
    for _ in 0..DEPTH {
        let Some(raw) = cur else {
            break;
        };
        let Ok(y) = By::parse(raw) else {
            break;
        };
        if let Some(Nd::Map(comps)) = y.root.get("Components") {
            for (k, v) in comps {
                if GPT_SKIP.contains(&k.as_str()) || found.contains_key(k) {
                    continue;
                }
                if let Some(r) = v.as_str()
                    && let Some(p) = resolve_ref(r)
                    && let Some(bytes) = entry(es, &p)
                {
                    found.insert(k.clone(), bytes);
                }
            }
        }
        cur = y.root.get("$parent").and_then(Nd::as_str).and_then(resolve_ref).and_then(|p| entry(es, &p));
    }
    found.into_iter().collect()
}

pub fn files<'a>(es: &'a [Entry], base: &str) -> Files<'a> {
    let actor: Option<&[u8]> = entry(es, &pk::actor_file(base));
    let bsa: Option<&[u8]> = refd(es, actor, "Components/BSARef").or_else(|| entry(es, &pk::bsa_file(base)));
    let sched: Option<&[u8]> = refd(es, bsa, "SchedulerParamPath").or_else(|| entry(es, &pk::sched_file(base)));
    let life: Option<&[u8]> = refd(es, actor, "Components/LifeRef");
    let gpt: Option<&[u8]> = refd(es, actor, "Components/GameParameterTableRef");
    let sight: Option<&[u8]> = refd(es, actor, "Components/PerceptionReceiverRef").or_else(|| entry(es, &pk::perception_file(base)));
    Files {
        fixed: [
            (SIGHT, sight),
            (COUNTER, refd(es, actor, "Components/GeneralCounterRef")),
            (SEQ, refd(es, sched, SEQ)),
            (LIFE, refd(es, life, LIFE)),
            (DAMAGE_RATES, refd(es, life, "DamageParameters")),
            (DEATH_PARAM, refd(es, actor, "Components/DeathRef")),
            (ENEMY_COMMON, refd(es, gpt, "Components/EnemyCommonParam")),
            (MOVEMENT_PARAM, refd(es, gpt, "Components/MovementParam")),
            (ATTACK_PARAM, refd(es, gpt, "Components/gamebalance_AttackParam")),
            (ACTOR_HOLDER, refd(es, actor, "Components/ActorHolderRef")),
            (BB_TABLE, bb_table_bytes(es, actor, base)),
        ],
        gpt_extra: collect_gpt_extra(es, gpt),
    }
}

fn times(j: &J, s: f64) -> J {
    match j {
        J::Num(f) => J::Num(f * s + 0.0),
        J::Int(i) if s < 0.0 => J::Int(-i),
        _ => j.clone(),
    }
}

fn value(w: &Val, fs: &Files, r: &Recipe) -> Option<J> {
    let (stored, scale): (J, f64) = fs.stored(w);
    if stored == J::Null {
        return None;
    }
    let now: Option<&J> = w.paths.iter().find_map(|p| changed(r, w.file, p));
    let base: J = times(&stored, scale);
    Some(
        J::obj()
            .with("name", J::from(w.name))
            .with("unit", J::from(w.unit))
            .with("value", now.map_or_else(|| base.clone(), |n| times(n, scale)))
            .with("base", base)
            .with("changed", J::Bool(now.is_some()))
            .with("not_tried", J::Bool(!w.tried))
            .with("tried", J::from(if w.tried { "yes" } else { "no" }))
            .with("scale", J::Num(scale))
            .with("set", J::obj().with("file", J::from(w.file)).with("paths", J::strs(w.paths.iter().copied())))
            .with("note", stats::bgyml(w.file, w.paths[0]).map_or(J::Null, J::from))
            .with("read_only", J::Null),
    )
}

fn is_curated(file: &str, path: &str) -> bool {
    CURATED_GROUPS.iter().any(|(_, vs)| vs.iter().any(|w| w.file == file && w.paths.contains(&path)))
}

fn is_safe_str(s: &str) -> bool {
    !s.starts_with("Work/") && !s.starts_with('?') && !s.ends_with(".bgyml") && !s.ends_with(".gyml") && !s.ends_with(".ain") && !s.ends_with(".ainb")
}

fn collect_scalars(node: &Nd, prefix: &str, out: &mut Vec<(String, J)>) {
    match node {
        Nd::Map(entries) => {
            for (k, val) in entries {
                if k == "$parent" {
                    continue;
                }
                let path: String = if prefix.is_empty() { k.clone() } else { format!("{prefix}/{k}") };
                collect_scalars(val, &path, out);
            }
        }
        Nd::Hash(entries) => {
            for (h, val) in entries {
                let k: String = format!("0x{h:08x}");
                let path: String = if prefix.is_empty() { k } else { format!("{prefix}/{k}") };
                collect_scalars(val, &path, out);
            }
        }
        Nd::Bool(_) | Nd::I32(_) | Nd::U32(_) | Nd::I64(_) | Nd::F32(_) | Nd::F64(_) => {
            if !prefix.is_empty() {
                out.push((prefix.to_string(), json_of(node)));
            }
        }
        Nd::Str(s) => {
            if !prefix.is_empty() && is_safe_str(s) {
                out.push((prefix.to_string(), J::from(s.as_str())));
            }
        }
        _ => {}
    }
}

fn auto_label(path: &str) -> String {
    let parts: Vec<String> = path.split('/').map(human).collect();
    parts.join(" / ")
}

fn auto_bgyml_values(fs: &Files, r: &Recipe, file: &str, filter: impl Fn(&str) -> bool) -> Vec<J> {
    let Some(raw) = fs.raw(file) else {
        return Vec::new();
    };
    let Ok(y) = By::parse(raw) else {
        return Vec::new();
    };
    let mut items: Vec<(String, J)> = Vec::new();
    collect_scalars(&y.root, "", &mut items);
    let mut out: Vec<J> = Vec::new();
    for (path, base) in items {
        if !filter(&path) || is_curated(file, &path) {
            continue;
        }
        let now: Option<&J> = changed(r, file, &path);
        let label: String = auto_label(&path);
        let unit: &str = infer_unit(&path);
        out.push(
            J::obj()
                .with("name", J::from(label.as_str()))
                .with("unit", J::from(unit))
                .with("value", now.cloned().unwrap_or_else(|| base.clone()))
                .with("base", base)
                .with("changed", J::Bool(now.is_some()))
                .with("not_tried", J::Bool(true))
                .with("tried", J::from("no"))
                .with("scale", J::Num(1.0))
                .with("set", J::obj().with("file", J::from(file)).with("paths", J::strs([path.as_str()])))
                .with("note", stats::bgyml(file, &path).map_or(J::Null, J::from))
                .with("read_only", J::Null),
        );
    }
    out
}

fn compact_bgyml_values(fs: &Files, r: &Recipe, file: &'static str, max_unedited: usize) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    let mut seen: BS<String> = BS::new();
    let mut edited_paths: Vec<String> = Vec::new();
    for c in &r.changes {
        if let Change::Data { file: f, path, mode: Mode::Set, to: Some(_) } = c
            && f == file
            && seen.insert(path.clone())
        {
            edited_paths.push(path.clone());
        }
    }
    for path in &edited_paths {
        let Some(now) = changed(r, file, path) else {
            continue;
        };
        let raw_base: J = base_value(fs.raw(file), path);
        let base: J = if raw_base == J::Null { now.clone() } else { raw_base };
        let label: String = auto_label(path);
        out.push(
            J::obj()
                .with("name", J::from(label.as_str()))
                .with("unit", J::from(""))
                .with("value", now.clone())
                .with("base", base)
                .with("changed", J::Bool(true))
                .with("not_tried", J::Bool(true))
                .with("tried", J::from("no"))
                .with("scale", J::Num(1.0))
                .with("set", J::obj().with("file", J::from(file)).with("paths", J::strs([path.as_str()])))
                .with("read_only", J::Null),
        );
    }
    if max_unedited == 0 {
        return out;
    }
    let Some(raw) = fs.raw(file) else {
        return out;
    };
    let Ok(y) = By::parse(raw) else {
        return out;
    };
    let mut items: Vec<(String, J)> = Vec::new();
    collect_scalars(&y.root, "", &mut items);
    let mut added: usize = 0;
    for (path, base) in items {
        if added >= max_unedited {
            break;
        }
        if seen.contains(&path) || is_curated(file, &path) {
            continue;
        }
        let label: String = auto_label(&path);
        out.push(
            J::obj()
                .with("name", J::from(label.as_str()))
                .with("unit", J::from(""))
                .with("value", base.clone())
                .with("base", base)
                .with("changed", J::Bool(false))
                .with("not_tried", J::Bool(true))
                .with("tried", J::from("no"))
                .with("scale", J::Num(1.0))
                .with("set", J::obj().with("file", J::from(file)).with("paths", J::strs([path.as_str()])))
                .with("read_only", J::Null),
        );
        added += 1;
    }
    out
}

pub struct Told {
    pub place: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub was: J,
    pub scale: f64,
    pub twin: bool,
}

pub fn told(fs: &Files, r: &Recipe, file: &str, path: &str) -> Option<Told> {
    let (place, w): (&'static str, &'static Val) = CURATED_GROUPS
        .iter()
        .find_map(|(t, vs)| vs.iter().find(|w| w.file == file && w.paths.contains(&path)).map(|w| (*t, w)))?;
    let (was, scale): (J, f64) = fs.stored(w);
    let twin: bool = w.paths[0] != path && changed(r, file, w.paths[0]).is_some_and(|x| Some(x) == changed(r, file, path));
    Some(Told { place, name: w.name, unit: w.unit, was, scale, twin })
}

fn rows(ro: &[(&str, &str)]) -> J {
    J::Arr(ro.iter().map(|(n, t)| J::obj().with("name", J::from(*n)).with("text", J::from(*t))).collect())
}

fn opt(s: Option<&str>) -> J {
    s.map_or(J::Null, J::from)
}

fn find_pack_file(es: &[Entry], exact: &str) -> Option<String> {
    es.iter().any(|e| e.name == exact).then(|| exact.to_string())
}

fn push_unique(out: &mut Vec<GraphEntry>, seen_ids: &mut BS<String>, seen_paths: &mut BS<String>, g: GraphEntry) {
    if seen_ids.contains(&g.id) || seen_paths.contains(&g.path) {
        return;
    }
    seen_ids.insert(g.id.clone());
    seen_paths.insert(g.path.clone());
    out.push(g);
}

fn strip_ai_file(path: &str) -> Option<&str> {
    path.strip_prefix(AI_DIR)
}

fn valid_graph_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn discover_graphs(es: &[Entry], base: &str) -> Vec<GraphEntry> {
    let mut out: Vec<GraphEntry> = Vec::new();
    let mut seen_ids: BS<String> = BS::new();
    let mut seen_paths: BS<String> = BS::new();
    let actor: Option<&[u8]> = entry(es, &pk::actor_file(base));
    let bsa: Option<&[u8]> = refd(es, actor, "Components/BSARef").or_else(|| entry(es, &pk::bsa_file(base)));
    let ai_info: Option<&[u8]> = refd(es, actor, "Components/AIInfoRef");
    let mut ainbs: Vec<&str> = es
        .iter()
        .map(|e| e.name.as_str())
        .filter(|n| n.starts_with(AI_DIR) && n.ends_with(".ainb"))
        .collect();
    ainbs.sort();
    let own_pref: String = format!("{AI_DIR}{base}");
    let land_exact: String = format!("{AI_DIR}{base}_LandBattle{ACTIONSEQ_END}");
    let plain_seq: String = format!("{AI_DIR}{base}{ACTIONSEQ_END}");
    let fight_pick: Option<(String, String)> = if find_pack_file(es, &land_exact).is_some() {
        Some((land_exact, Graph::Fight("LandBattle".to_string()).text()))
    } else if find_pack_file(es, &plain_seq).is_some() {
        Some((plain_seq.clone(), Graph::File(plain_seq).text()))
    } else if let Some(p) = ainbs.iter().copied().find(|n| n.starts_with(&own_pref) && n.contains("_LandBattle") && n.ends_with(ACTIONSEQ_END)) {
        let suffix: &str = &p[own_pref.len() + 1..p.len() - ACTIONSEQ_END.len()];
        Some((p.to_string(), Graph::Fight(suffix.to_string()).text()))
    } else if let Some(p) = ainbs.iter().copied().find(|n| n.to_ascii_lowercase().ends_with("_landbattle.actionseq.root.ainb")) {
        Some((p.to_string(), Graph::Fight("LandBattle".to_string()).text()))
    } else {
        None
    };
    if let Some((path, graph)) = fight_pick {
        push_unique(&mut out, &mut seen_ids, &mut seen_paths, GraphEntry { id: "fight".to_string(), title: "Fight".to_string(), graph, path, role: GraphRole::Fight });
    }
    let swing_pick: Option<&str> = ainbs
        .iter()
        .copied()
        .find(|n| n.to_ascii_lowercase().ends_with(BASIC_ATTACK_END));
    if let Some(path) = swing_pick {
        let title: String = if base == "Enemy_Moblin_Club" { "Swing the club".to_string() } else { "Basic Attack".to_string() };
        push_unique(
            &mut out,
            &mut seen_ids,
            &mut seen_paths,
            GraphEntry { id: "swing".to_string(), title, graph: Graph::Action("BasicAttack".to_string()).text(), path: path.to_string(), role: GraphRole::Swing },
        );
    }
    let root_path: Option<String> = ain_ref_path(es, ai_info, "RootAIRef").or_else(|| find_pack_file(es, &format!("{AI_DIR}{base}.root.ainb")));
    if let Some(path) = root_path {
        push_unique(
            &mut out,
            &mut seen_ids,
            &mut seen_paths,
            GraphEntry { id: "root".to_string(), title: "AI Root".to_string(), graph: Graph::Root.text(), path, role: GraphRole::Root },
        );
    }
    let brain_path: Option<String> = ain_ref_path(es, bsa, "BrainAinPath").or_else(|| find_pack_file(es, &format!("{AI_DIR}{base}.brain.root.ainb")));
    if let Some(path) = brain_path {
        push_unique(
            &mut out,
            &mut seen_ids,
            &mut seen_paths,
            GraphEntry { id: "brain".to_string(), title: "Brain".to_string(), graph: Graph::Brain(None).text(), path, role: GraphRole::BrainRoot },
        );
    }
    let utility_path: Option<String> = ain_ref_path(es, bsa, "UtilityAinPath").or_else(|| find_pack_file(es, &format!("{AI_DIR}{base}.utility.root.ainb")));
    if let Some(path) = utility_path {
        push_unique(
            &mut out,
            &mut seen_ids,
            &mut seen_paths,
            GraphEntry { id: "utility".to_string(), title: "Utility".to_string(), graph: Graph::Utility.text(), path, role: GraphRole::Utility },
        );
    }
    let action_root_path: Option<String> = ain_ref_path(es, bsa, "ActionSlotMainAin").or_else(|| find_pack_file(es, &format!("{AI_DIR}{base}.action.root.ainb")));
    if let Some(path) = action_root_path {
        push_unique(
            &mut out,
            &mut seen_ids,
            &mut seen_paths,
            GraphEntry { id: "action_root".to_string(), title: "Action Root".to_string(), graph: Graph::ActionRoot.text(), path, role: GraphRole::ActionRoot },
        );
    }
    let own_seq_pref: String = format!("{AI_DIR}{base}_");
    for &p in &ainbs {
        if seen_paths.contains(p) {
            continue;
        }
        if let Some(rest) = p.strip_prefix(&own_seq_pref).and_then(|s| s.strip_suffix(ACTIONSEQ_END)) {
            if !rest.is_empty() {
                let graph: String = if valid_graph_id(rest) {
                    Graph::Fight(rest.to_string()).text()
                } else {
                    Graph::File(p.to_string()).text()
                };
                push_unique(
                    &mut out,
                    &mut seen_ids,
                    &mut seen_paths,
                    GraphEntry {
                        id: format!("actionseq:{rest}"),
                        title: human(rest),
                        graph,
                        path: p.to_string(),
                        role: GraphRole::ActionSeq,
                    },
                );
            }
            continue;
        }
        let Some(fname) = strip_ai_file(p) else { continue };
        let low: String = fname.to_ascii_lowercase();
        if let Some(idx) = low.find(".brain.")
            && let Some(mid) = fname.get(idx + ".brain.".len()..fname.len().saturating_sub(".module.ainb".len()))
            && low.ends_with(".module.ainb")
            && !mid.is_empty()
        {
            let id_key: String = mid.to_ascii_lowercase();
            let graph: String = if valid_graph_id(mid) {
                Graph::Brain(Some(mid.to_string())).text()
            } else {
                Graph::File(p.to_string()).text()
            };
            push_unique(
                &mut out,
                &mut seen_ids,
                &mut seen_paths,
                GraphEntry {
                    id: format!("brain:{id_key}"),
                    title: format!("Brain: {}", human(mid)),
                    graph,
                    path: p.to_string(),
                    role: GraphRole::BrainModule,
                },
            );
            continue;
        }
        if let Some(idx) = low.find(".action.")
            && let Some(mid) = fname.get(idx + ".action.".len()..fname.len().saturating_sub(".module.ainb".len()))
            && low.ends_with(".module.ainb")
            && !mid.is_empty()
        {
            let mid_low: String = mid.to_ascii_lowercase();
            if let Some(sub) = mid_low.strip_prefix("interrupt")
                && !sub.is_empty()
            {
                let disp: &str = &mid["interrupt".len()..];
                let graph: String = if valid_graph_id(sub) {
                    Graph::Interrupt(sub.to_string()).text()
                } else {
                    Graph::File(p.to_string()).text()
                };
                push_unique(
                    &mut out,
                    &mut seen_ids,
                    &mut seen_paths,
                    GraphEntry {
                        id: format!("interrupt:{sub}"),
                        title: format!("Interrupt: {}", human(disp)),
                        graph,
                        path: p.to_string(),
                        role: GraphRole::Interrupt,
                    },
                );
            } else {
                let graph: String = if valid_graph_id(mid) {
                    Graph::Action(mid.to_string()).text()
                } else {
                    Graph::File(p.to_string()).text()
                };
                push_unique(
                    &mut out,
                    &mut seen_ids,
                    &mut seen_paths,
                    GraphEntry {
                        id: format!("action:{mid}"),
                        title: format!("Action: {}", human(mid)),
                        graph,
                        path: p.to_string(),
                        role: GraphRole::Action,
                    },
                );
            }
        }
    }
    out
}

fn find_wait_level<'a>(graphs: &'a [GraphEntry]) -> Option<&'a str> {
    graphs
        .iter()
        .find(|g| g.id == "brain:wait")
        .or_else(|| graphs.iter().find(|g| g.id.eq_ignore_ascii_case("actionseq:wait")))
        .or_else(|| graphs.iter().find(|g| g.role == GraphRole::BrainRoot))
        .map(|g| g.id.as_str())
}

fn find_fight_level<'a>(graphs: &'a [GraphEntry]) -> Option<&'a str> {
    graphs
        .iter()
        .find(|g| g.role == GraphRole::Fight)
        .or_else(|| graphs.iter().find(|g| g.role == GraphRole::Root))
        .map(|g| g.id.as_str())
}

fn find_utility_level<'a>(graphs: &'a [GraphEntry]) -> Option<&'a str> {
    graphs.iter().find(|g| g.role == GraphRole::Utility).map(|g| g.id.as_str())
}

fn find_hit_level<'a>(graphs: &'a [GraphEntry]) -> Option<&'a str> {
    let preferred: [&str; 4] = ["interrupt:smallhit", "interrupt:downdamage", "action:smalldamage", "action:knockback"];
    for p in preferred {
        if let Some(g) = graphs.iter().find(|g| g.id.eq_ignore_ascii_case(p)) {
            return Some(g.id.as_str());
        }
    }
    graphs
        .iter()
        .find(|g| {
            let low: String = g.id.to_ascii_lowercase();
            low.contains("reaction") || low.contains("damage") || low.contains("smallhit")
        })
        .map(|g| g.id.as_str())
}

fn find_die_level<'a>(graphs: &'a [GraphEntry]) -> Option<&'a str> {
    graphs
        .iter()
        .find(|g| g.id == "interrupt:die")
        .or_else(|| graphs.iter().find(|g| g.id.eq_ignore_ascii_case("action:die")))
        .map(|g| g.id.as_str())
}

fn has_stun_module(graphs: &[GraphEntry]) -> bool {
    graphs.iter().any(|g| {
        g.role == GraphRole::Interrupt
            && matches!(g.id.as_str(), "interrupt:hookshot" | "interrupt:lightchemical" | "interrupt:frozen" | "interrupt:boomerang" | "interrupt:hammer" | "interrupt:shock")
    })
}

fn type_name(t: Type) -> &'static str {
    match t {
        Type::S32 => "s32",
        Type::Bool => "bool",
        Type::F32 => "f32",
        Type::Str => "str",
        Type::StrList => "str_list",
    }
}

fn applied_behaviors(r: &Recipe, es: &[Entry]) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    for c in &r.changes {
        let Change::Behavior { id, card, values } = c else {
            continue;
        };
        if let Some(def) = behaviors::find(card) {
            let mut val_map: Vec<(String, J)> = Vec::new();
            let mut params: Vec<J> = Vec::new();
            for p in def.params {
                let cur: Option<&J> = values.iter().rev().find(|(k, _)| k == p.key).map(|(_, v)| v);
                let tried: &str = match p.tried {
                    Tried::No => "no",
                    Tried::Yes => "yes",
                    Tried::NoEffect => "no effect",
                };
                let chain: bool = card == "attack_chain" && p.key == "move";
                let choices: Vec<J> = if chain {
                    behaviors::chains::available(es, r, Some(id))
                } else {
                    p.choices.iter().map(|c| c.to_json()).collect()
                };
                let default: J = choices.first().filter(|_| chain).cloned().unwrap_or_else(|| p.default.to_json());
                let active: J = cur.cloned().unwrap_or_else(|| default.clone());
                val_map.push((p.key.to_string(), active.clone()));
                let note: J = if p.note.is_empty() { J::Null } else { J::from(p.note) };
                params.push(
                    J::obj()
                        .with("key", J::from(p.key))
                        .with("name", J::from(p.title))
                        .with("unit", J::from(unit_text(p.unit)))
                        .with("type", J::from(type_name(p.ty)))
                        .with("value", active)
                        .with("default", default)
                        .with("choices", J::Arr(choices))
                        .with("note", note)
                        .with("changed", J::Bool(cur.is_some()))
                        .with("not_tried", J::Bool(p.tried == Tried::No))
                        .with("tried", J::from(tried)),
                );
            }
            out.push(
                J::obj()
                    .with("id", J::from(id.as_str()))
                    .with("card", J::from(card.as_str()))
                    .with("name", J::from(def.name))
                    .with("summary", J::from(def.summary))
                    .with("values", J::Obj(val_map))
                    .with("params", J::Arr(params)),
            );
        } else {
            out.push(
                J::obj()
                    .with("id", J::from(id.as_str()))
                    .with("card", J::from(card.as_str()))
                    .with("name", J::from(card.as_str()))
                    .with("summary", J::from(""))
                    .with("values", J::Obj(values.clone()))
                    .with("params", J::Arr(Vec::new())),
            );
        }
    }
    out
}

fn state_obj(id: &str, title: &str, kind: &str, says: &str, open: Option<&str>, vals: Vec<J>, ro: &[(&str, &str)]) -> J {
    J::obj()
        .with("id", J::from(id))
        .with("title", J::from(title))
        .with("kind", J::from(kind))
        .with("says", J::from(says))
        .with("open", opt(open))
        .with("values", J::Arr(vals))
        .with("read_only", rows(ro))
}

fn arrow_obj(id: &str, from: &str, to: &str, title: Option<&str>, says: Option<&str>, vals: Vec<J>, ro: &[(&str, &str)]) -> J {
    J::obj()
        .with("id", J::from(id))
        .with("from", J::from(from))
        .with("to", J::from(to))
        .with("title", opt(title))
        .with("says", opt(says))
        .with("values", J::Arr(vals))
        .with("read_only", rows(ro))
}

pub(super) fn json(fs: &Files, r: &Recipe, graphs: &[GraphEntry], es: &[Entry]) -> J {
    let top: J = J::obj().with("id", J::from("overview")).with("title", J::from("Overview"));
    let wait_open: Option<&str> = find_wait_level(graphs);
    let fight_open: Option<&str> = find_fight_level(graphs);
    let utility_open: Option<&str> = find_utility_level(graphs);
    let hit_open: Option<&str> = find_hit_level(graphs);
    let die_open: Option<&str> = find_die_level(graphs);
    let has_wait: bool = wait_open.is_some() || fs.has(SIGHT);
    let has_fight: bool = fight_open.is_some() || fs.has(MOVEMENT_PARAM);
    let has_utility: bool = utility_open.is_some();
    let has_hit: bool = hit_open.is_some() || fs.has(DAMAGE_RATES);
    let has_stunned: bool = fs.has(SEQ) || has_stun_module(graphs);
    let has_dying: bool = die_open.is_some() || fs.has(LIFE) || fs.has(DEATH_PARAM);
    let mut states: Vec<J> = Vec::new();
    let mut spawn_vals: Vec<J> = auto_bgyml_values(fs, r, ENEMY_COMMON, |_| true);
    if !has_fight {
        for (key, _) in &fs.gpt_extra {
            spawn_vals.extend(auto_bgyml_values(fs, r, key, |_| true));
        }
    }
    spawn_vals.extend(compact_bgyml_values(fs, r, ACTOR_HOLDER, MAX_COMPACT_UNEDITED));
    spawn_vals.extend(compact_bgyml_values(fs, r, BB_TABLE, 0));
    states.push(state_obj("appears", "Spawn", "lock", "Enemy loads or spawns into the room.", None, spawn_vals, &[]));
    if has_wait {
        let mut wait_vals: Vec<J> = Vec::new();
        if !has_fight {
            wait_vals.extend(NOTICES.iter().filter_map(|w| value(w, fs, r)));
            wait_vals.extend(auto_bgyml_values(fs, r, SIGHT, |_| true));
        }
        let wait_says: &str = if wait_open.is_some() { "Waits and watches for Link. Click to open graph." } else { "Waits and watches for Link." };
        states.push(state_obj("waiting", "Idle", "wait", wait_says, wait_open, wait_vals, &[("Engine state", "Wait")]));
    }
    if has_fight {
        let mut fight_vals: Vec<J> = auto_bgyml_values(fs, r, MOVEMENT_PARAM, |_| true);
        fight_vals.extend(auto_bgyml_values(fs, r, ATTACK_PARAM, |_| true));
        for (key, _) in &fs.gpt_extra {
            fight_vals.extend(auto_bgyml_values(fs, r, key, |_| true));
        }
        let fight_says: &str = if fight_open.is_some() { "Active combat behavior. Click below to edit." } else { "Active combat behavior." };
        states.push(state_obj("fight", "Fight", "act", fight_says, fight_open, fight_vals, &[("Engine state", "LandBattle")]));
    }
    if has_utility {
        states.push(state_obj("utility", "Utility", "wait", "Background utility and targeting logic. Click to open graph.", utility_open, Vec::new(), &[("Engine state", "Utility")]));
    }
    if has_hit {
        let hit_vals: Vec<J> = auto_bgyml_values(fs, r, DAMAGE_RATES, |_| true);
        let hit_says: &str = if hit_open.is_some() { "Flinches from a non-lethal hit. Click to open graph." } else { "Flinches from a non-lethal hit." };
        states.push(state_obj("hit", "Hit", "lock", hit_says, hit_open, hit_vals, &[]));
    }
    if has_stunned {
        let mut stun_vals: Vec<J> = STUNNED.iter().filter_map(|w| value(w, fs, r)).collect();
        stun_vals.extend(auto_bgyml_values(fs, r, SEQ, |_| true));
        states.push(state_obj("stunned", "Stunned", "lock", "Temporarily stunned, then resumes.", None, stun_vals, &[]));
    }
    if has_dying {
        let mut die_vals: Vec<J> = DYING.iter().filter_map(|w| value(w, fs, r)).collect();
        die_vals.extend(auto_bgyml_values(fs, r, LIFE, |_| true));
        die_vals.extend(auto_bgyml_values(fs, r, DEATH_PARAM, |_| true));
        let die_says: &str = if die_open.is_some() { "Health reaches 0. Click to open death graph." } else { "Health reaches 0." };
        states.push(state_obj("dying", "Defeated", "lock", die_says, die_open, die_vals, &[]));
    }
    let mut arrows: Vec<J> = Vec::new();
    if has_wait {
        arrows.push(arrow_obj("begins", "appears", "waiting", None, None, Vec::new(), &[]));
    } else if has_fight {
        arrows.push(arrow_obj("begins", "appears", "fight", None, None, Vec::new(), &[]));
    }
    if has_wait && has_fight {
        let mut notice_vals: Vec<J> = NOTICES.iter().filter_map(|w| value(w, fs, r)).collect();
        notice_vals.extend(auto_bgyml_values(fs, r, SIGHT, |p| !p.starts_with("SightParam/Track")));
        arrows.push(arrow_obj(
            "notices",
            "waiting",
            "fight",
            Some("Notices Link"),
            Some("Enters Fight when Link is within sight range/angle or proximity sense range."),
            notice_vals,
            &[],
        ));
        let mut lose_vals: Vec<J> = LOSES.iter().filter_map(|w| value(w, fs, r)).collect();
        lose_vals.extend(auto_bgyml_values(fs, r, SIGHT, |p| p.starts_with("SightParam/Track")));
        arrows.push(arrow_obj(
            "loses",
            "fight",
            "waiting",
            Some("Loses Link"),
            Some("Returns to Idle when any condition is met (finishes current attack first)."),
            lose_vals,
            &[("Leaves territory", "Set by map placement"), ("Leaves dungeon room", "In dungeons")],
        ));
    }
    top.with("error", J::Null)
        .with("states", J::Arr(states))
        .with("arrows", J::Arr(arrows))
        .with("behaviors", J::Arr(applied_behaviors(r, es)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fight::recipe::parse;

    #[test]
    fn feat_overview_surfaces_edited_bb_table_and_actor_holder_without_bb_noise() {
        let actor_holder_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![
                ("HoldCount".to_string(), Nd::I32(2)),
                ("ActorHoldSettings".to_string(), Nd::Arr(vec![Nd::Map(vec![("ActorName".to_string(), Nd::Str("Weapon_Club".to_string()))])])),
            ]),
        }
        .write()
        .unwrap();
        let bb_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![(
                "BlackboardParamBoolArray".to_string(),
                Nd::Arr(
                    (0..200)
                        .map(|i| Nd::Map(vec![("BBKey".to_string(), Nd::Str(format!("Flag{i}"))), ("InitVal".to_string(), Nd::Bool(false))]))
                        .collect(),
                ),
            )]),
        }
        .write()
        .unwrap();
        let fs: Files = Files {
            fixed: [
                (SIGHT, None),
                (COUNTER, None),
                (SEQ, None),
                (LIFE, None),
                (DAMAGE_RATES, None),
                (DEATH_PARAM, None),
                (ENEMY_COMMON, None),
                (MOVEMENT_PARAM, None),
                (ATTACK_PARAM, None),
                (ACTOR_HOLDER, Some(&actor_holder_byml)),
                (BB_TABLE, Some(&bb_byml)),
            ],
            gpt_extra: Vec::new(),
        };
        let r: Recipe = parse(
            r#"{
                "format": 2,
                "enemy": "Enemy_C_DeadHandMob",
                "base": "Enemy_DeadHand",
                "changes": [
                    { "op": "data", "file": "BlackboardParamTable", "path": "BlackboardParamBoolArray/0/InitVal", "to": true },
                    { "op": "data", "file": "ActorHolderParam", "path": "ActorHoldSettings/0/ActorName", "to": "Weapon_Sword" }
                ]
            }"#,
        )
        .unwrap();
        let ov: J = json(&fs, &r, &[], &[]);
        let states: &[J] = ov.get("states").and_then(J::as_arr).unwrap();
        let spawn: &J = states.iter().find(|s| s.get("id").and_then(J::as_str) == Some("appears")).unwrap();
        let vals: &[J] = spawn.get("values").and_then(J::as_arr).unwrap();
        assert_eq!(vals.len(), 3, "expected 1 edited holder + 1 unedited holder scalar + 1 edited bb entry, got {vals:?}");
        let bb_val: &J = vals.iter().find(|v| v.get("set").and_then(|s| s.get("file")).and_then(J::as_str) == Some(BB_TABLE)).unwrap();
        assert_eq!(bb_val.get("value"), Some(&J::Bool(true)));
        assert_eq!(bb_val.get("base"), Some(&J::Bool(false)));
        assert_eq!(bb_val.get("changed"), Some(&J::Bool(true)));
        let holder_edit: &J = vals.iter().find(|v| v.get("changed") == Some(&J::Bool(true)) && v.get("set").and_then(|s| s.get("file")).and_then(J::as_str) == Some(ACTOR_HOLDER)).unwrap();
        assert_eq!(holder_edit.get("value").and_then(J::as_str), Some("Weapon_Sword"));
        assert_eq!(holder_edit.get("base").and_then(J::as_str), Some("Weapon_Club"));
    }

    #[test]
    fn feat_overview_auto_discovers_species_gpt_params_and_skips_boilerplate() {
        let species_path: &str = "GameParameter/KeeseParam/Enemy_Keese.game__enemy__KeeseParam.bgyml";
        let lod_path: &str = "GameParameter/GameLODParam/Enemy_Keese.game__lod__GameLODParam.bgyml";
        let gpt_path: &str = "GameParameter/GameParameterTable/Enemy_Keese.engine__actor__GameParameterTable.bgyml";
        let actor_path: String = pk::actor_file("Enemy_Keese");
        let species_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![("FlySpeed".to_string(), Nd::F32(6.5))]),
        }
        .write()
        .unwrap();
        let lod_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![("LodDistance".to_string(), Nd::F32(100.0))]),
        }
        .write()
        .unwrap();
        let gpt_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![(
                "Components".to_string(),
                Nd::Map(vec![
                    ("KeeseParam".to_string(), Nd::Str(format!("?{species_path}"))),
                    ("GameLODParam".to_string(), Nd::Str(format!("?{lod_path}"))),
                ]),
            )]),
        }
        .write()
        .unwrap();
        let actor_byml: Vec<u8> = By {
            version: 7,
            big: false,
            root: Nd::Map(vec![(
                "Components".to_string(),
                Nd::Map(vec![("GameParameterTableRef".to_string(), Nd::Str(format!("?{gpt_path}")))]),
            )]),
        }
        .write()
        .unwrap();
        let es: Vec<Entry> = vec![
            Entry { name: actor_path, data: actor_byml },
            Entry { name: gpt_path.to_string(), data: gpt_byml },
            Entry { name: species_path.to_string(), data: species_byml },
            Entry { name: lod_path.to_string(), data: lod_byml },
        ];
        let fs: Files = files(&es, "Enemy_Keese");
        assert_eq!(fs.gpt_extra.len(), 1);
        assert_eq!(fs.gpt_extra[0].0, "KeeseParam");
        let r: Recipe = parse(
            r#"{
                "format": 2,
                "enemy": "Enemy_C_KeeseTest",
                "base": "Enemy_Keese",
                "changes": [
                    { "op": "data", "file": "KeeseParam", "path": "FlySpeed", "to": 12.0 }
                ]
            }"#,
        )
        .unwrap();
        let ov: J = json(&fs, &r, &[], &es);
        let states: &[J] = ov.get("states").and_then(J::as_arr).unwrap();
        let spawn: &J = states.iter().find(|s| s.get("id").and_then(J::as_str) == Some("appears")).unwrap();
        let vals: &[J] = spawn.get("values").and_then(J::as_arr).unwrap();
        assert_eq!(vals.len(), 1, "expected only KeeseParam FlySpeed, got {vals:?}");
        assert_eq!(vals[0].get("set").and_then(|s| s.get("file")).and_then(J::as_str), Some("KeeseParam"));
        assert_eq!(vals[0].get("value"), Some(&J::Num(12.0)));
        assert_eq!(vals[0].get("base"), Some(&J::Num(6.5)));
        assert_eq!(vals[0].get("changed"), Some(&J::Bool(true)));
    }
}
