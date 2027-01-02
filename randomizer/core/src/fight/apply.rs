mod add;
pub mod behaviors;
mod data;
mod graph;
#[cfg(test)]
mod parity;
mod verify;

use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fmt;

use crate::ainb::{retitle, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::floormaster_mini::{file, files, rename, repoint, stem};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::custom_enemies::readback as rb;
use crate::difficulty::fx::{self, BoneFx};
use crate::difficulty::size_shapes::unwork;
use crate::difficulty::spawn::{BB_HEAD, BB_SIZES, BB_TYPES};
use crate::error::{Error as E, Res};
use crate::fight::cards::Cards;
use crate::fight::recipe::{check, Change, Graph, Kind, Recipe, Refusal, FORMAT_V2};
use crate::json::Json as J;
use crate::modpack::Pack;
use crate::murmur::murmur3_32 as mm3;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};
use add::Kit;
use data::{
    ACTOR_HOLDER, ATTACK_PARAM, BB_TABLE, BSA_PARAM, DAMAGE_RATES, DEATH_PARAM, ENEMY_COMMON,
    EQUIPMENT, FILES_V2, LIFE_PARAM, MOVEMENT_PARAM, PERIMETER, SHOOTER_PARAM, SLOPE,
};

pub(crate) use data::{fit, COUNTER, FILES, LIFE, SEQ, SIGHT};
pub use behaviors::{BehaviorCardDef, ParamDef, ParamDefault};
pub use verify::{does_something, graph as check_graph, reached, runs, ALONE, LOOPING};

pub const BASES: [&str; 4] = ["Enemy_Moblin_Club", "Enemy_Dinolfos", "Enemy_TorchSlug", "Enemy_ShellBlade"];
pub const FIGHT: &str = "LandBattle";
pub const ACTION: &str = "BasicAttack";
pub const IN_PLACE_SUFFIX: &str = "_Ootrr";
const PERCEPTION_REF: &str = "PerceptionReceiverRef";
const BSA_REF: &str = "BSARef";
const COUNTER_REF: &str = "GeneralCounterRef";
const LIFE_REF: &str = "LifeRef";
const DEATH_REF: &str = "DeathRef";
const HOLDER_REF: &str = "ActorHolderRef";
const BB_REF: &str = "BlackboardRef";
const GPT_REF: &str = "GameParameterTableRef";
const PERIMETER_REF: &str = "PerimeterAnalyserRef";
const SLOPE_REF: &str = "FittingModelToSlopeRef";
const EQUIP_REF: &str = "EquipmentUserRef";
const AI_INFO_REF: &str = "AIInfoRef";
const AI_DIR: &str = "AI/";
const MODULE_END: &str = ".action.basicattack.module.ainb";
const WORK_AI: &str = "Work/AI/Root/Enemy/";
const DEPTH: usize = 8;

#[derive(Debug)]
pub enum Fail {
    Refused(Refusal),
    Build(E),
}

impl From<Refusal> for Fail {
    fn from(r: Refusal) -> Fail {
        Fail::Refused(r)
    }
}

impl From<E> for Fail {
    fn from(e: E) -> Fail {
        Fail::Build(e)
    }
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fail::Refused(r) => write!(f, "refused: {r}"),
            Fail::Build(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Fail {}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub change: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Put {
    pub id: String,
    pub card: String,
    pub els: BM<String, usize>,
    pub made: Vec<usize>,
    pub first: usize,
    pub exits: Vec<(String, usize, String, String)>,
    pub weights: Vec<i32>,
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Adds {
    pub cards: Vec<Put>,
    pub open: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct ExtraPack {
    pub actor: String,
    pub donor: Option<String>,
    pub base: Vec<Entry>,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub struct StageRecord {
    pub enemy: String,
    pub base: String,
    pub in_place: bool,
    pub projectiles: Vec<(String, Option<String>)>,
    pub gamedata_flags: Vec<(String, i32)>,
}

#[derive(Clone, Debug)]
pub struct Applied {
    pub entries: Vec<Entry>,
    pub notes: Vec<Note>,
    pub own: Vec<String>,
    pub peers: Vec<(String, usize)>,
    pub extra_packs: Vec<ExtraPack>,
    pub elink_adds: Vec<BoneFx>,
    pub heap_extra: i32,
    pub fight_adds: Adds,
    pub module_adds: Adds,
}

struct Names {
    base: String,
    actor: String,
    enemy: String,
    in_place: bool,
    fight: Option<String>,
    fight_new: Option<String>,
    asc: Option<String>,
    asc_new: Option<String>,
    sched: Option<String>,
    bsa: Option<String>,
    root: Option<String>,
    root_new: Option<String>,
    module: Option<String>,
    module_new: Option<String>,
    perc: Option<String>,
    perc_new: Option<String>,
    counter: Option<String>,
    seq: Option<String>,
    life: Option<String>,
    lp: Option<String>,
}

struct State {
    ainbs: BM<String, (String, Ainb)>,
    bymls: BM<String, (String, By)>,
    raws: BM<String, Vec<u8>>,
    own_raws: BM<String, Vec<u8>>,
    peers: Vec<(String, usize)>,
    extra_packs: Vec<ExtraPack>,
    elink_adds: Vec<BoneFx>,
    actor_refs: BM<String, String>,
    global_z: Option<Vec<u8>>,
}

fn find<'a>(es: &'a [Entry], p: &str) -> Result<&'a Entry, Fail> {
    es.iter().find(|e| e.name == p).ok_or_else(|| Refusal::new(Kind::Base, format!("the {p} file is not in the base enemy's pack")).into())
}

fn find_opt(es: &[Entry], p: &str) -> Option<String> {
    es.iter().any(|e| e.name == p).then(|| p.to_string())
}

pub(crate) fn resolve_ref(r: &str) -> Option<String> {
    r.strip_prefix('?').map(str::to_string).or_else(|| unwork(r))
}

pub(crate) fn ref_str_opt(es: &[Entry], from: &str, key: &str) -> Option<String> {
    let mut cur: String = from.to_string();
    for _ in 0..DEPTH {
        let e: &Entry = es.iter().find(|x| x.name == cur)?;
        let y: By = By::parse(&e.data).ok()?;
        if let Some(s) = key.split('/').try_fold(&y.root, |n, s| n.get(s)).and_then(Nd::as_str) {
            return Some(s.to_string());
        }
        let parent: &str = y.root.get("$parent").and_then(Nd::as_str)?;
        cur = resolve_ref(parent)?;
    }
    None
}

pub(crate) fn refd_opt(es: &[Entry], from: &str, key: &str) -> Option<String> {
    let r: String = ref_str_opt(es, from, key)?;
    let p: String = resolve_ref(&r)?;
    find_opt(es, &p)
}

#[cfg(test)]
fn refd(es: &[Entry], from: &str, key: &str) -> Result<String, Fail> {
    refd_opt(es, from, key).ok_or_else(|| Refusal::new(Kind::Base, format!("{from} names no file at {key}")).into())
}

fn ain_ref_opt(es: &[Entry], from: &str, key: &str) -> Option<String> {
    let r: String = ref_str_opt(es, from, key)?;
    let file_part: &str = r.rsplit('/').next()?;
    let st: &str = file_part.strip_suffix(".ain").or_else(|| file_part.strip_suffix(".ainb"))?;
    find_opt(es, &format!("{AI_DIR}{st}.ainb"))
}

fn named(p: &str, base: &str, enemy: &str) -> String {
    let (dir, f): (&str, &str) = p.rsplit_once('/').unwrap_or(("", p));
    let (head, ext): (&str, &str) = f.split_once('.').unwrap_or((f, ""));
    let new_head: String = if let Some(rest) = head.strip_prefix(base) {
        format!("{enemy}{rest}")
    } else {
        format!("{enemy}_{head}")
    };
    let name: String = if ext.is_empty() { new_head } else { format!("{new_head}.{ext}") };
    if dir.is_empty() {
        name
    } else {
        format!("{dir}/{name}")
    }
}

fn battle_asc(es: &[Entry], sched: &str) -> Option<String> {
    let want: i64 = i64::from(mm3(FIGHT.as_bytes(), 0));
    let y: By = By::parse(&es.iter().find(|e| e.name == sched)?.data).ok()?;
    let verbs: &[Nd] = y.root.get("BrainVerbs").and_then(Nd::as_arr)?;
    let verb: &Nd = verbs.iter().find(|v| pk::verb_id(v) == Some(want))?;
    let p: String = verb.get("ActionSeqContainer").and_then(Nd::as_str).and_then(resolve_ref)?;
    find_opt(es, &p)
}

fn battle_graph(es: &[Entry], asc: &str) -> Option<String> {
    let y: By = By::parse(&es.iter().find(|e| e.name == asc)?.data).ok()?;
    let own: &str = asc.rsplit('/').next()?.split('.').next()?;
    let tail: String = format!("/{own}.actionseq.root.ain");
    let seqs: &[Nd] = y.root.get("ActionSeqs").and_then(Nd::as_arr)?;
    if !seqs.iter().any(|s| s.get("AinPath").and_then(Nd::as_str).is_some_and(|p| p.ends_with(&tail))) {
        return None;
    }
    find_opt(es, &format!("{AI_DIR}{own}.actionseq.root.ainb"))
}

impl Names {
    fn of(base_pack: &[Entry], r: &Recipe) -> Result<Names, Fail> {
        let actor: String = pk::actor_file(&r.base);
        find(base_pack, &actor)?;
        let in_place: bool = r.enemy == r.base;
        let enemy: String = if in_place {
            format!("{}{IN_PLACE_SUFFIX}", r.enemy)
        } else {
            r.enemy.clone()
        };
        let tail: &str = if in_place {
            r.enemy.strip_prefix("Enemy_").unwrap_or(&r.enemy)
        } else {
            r.enemy.strip_prefix("Enemy_C_").unwrap_or(&r.enemy)
        };
        let mods: Vec<&str> = base_pack
            .iter()
            .map(|e| e.name.as_str())
            .filter(|n| n.starts_with(AI_DIR) && n.to_ascii_lowercase().ends_with(MODULE_END))
            .collect();
        let (module, module_new): (Option<String>, Option<String>) = match mods.as_slice() {
            [m] => {
                let suf: &str = &m[m.len() - MODULE_END.len()..];
                let short: &str = &m[AI_DIR.len()..m.len() - MODULE_END.len()];
                let np: String = if in_place {
                    format!("{AI_DIR}{short}_{tail}{IN_PLACE_SUFFIX}{suf}")
                } else {
                    format!("{AI_DIR}{short}C_{tail}{suf}")
                };
                (Some((*m).to_string()), Some(np))
            }
            _ => (None, None),
        };
        let bsa: Option<String> = refd_opt(base_pack, &actor, &format!("Components/{BSA_REF}")).or_else(|| find_opt(base_pack, &pk::bsa_file(&r.base)));
        let sched: Option<String> = bsa
            .as_deref()
            .and_then(|b| refd_opt(base_pack, b, "SchedulerParamPath"))
            .or_else(|| find_opt(base_pack, &pk::sched_file(&r.base)));
        let asc: Option<String> = find_opt(base_pack, &pk::land_asc_file(&r.base)).or_else(|| battle_asc(base_pack, sched.as_deref()?));
        let asc_new: Option<String> = asc.as_ref().map(|p| named(p, &r.base, &enemy));
        let fight: Option<String> = find_opt(base_pack, &format!("{AI_DIR}{}_{FIGHT}.actionseq.root.ainb", r.base))
            .or_else(|| find_opt(base_pack, &format!("{AI_DIR}{}_{FIGHT}.root.ainb", r.base)))
            .or_else(|| battle_graph(base_pack, asc.as_deref()?));
        let fight_new: Option<String> = fight.as_ref().map(|p| named(p, &r.base, &enemy));
        let root: Option<String> = bsa
            .as_deref()
            .and_then(|b| ain_ref_opt(base_pack, b, "ActionSlotMainAin"))
            .or_else(|| find_opt(base_pack, &format!("{AI_DIR}{}.action.root.ainb", r.base)));
        let root_new: Option<String> = root.as_ref().map(|_| format!("{AI_DIR}{enemy}.action.root.ainb"));
        let perc: Option<String> = refd_opt(base_pack, &actor, &format!("Components/{PERCEPTION_REF}")).or_else(|| find_opt(base_pack, &pk::perception_file(&r.base)));
        let perc_new: Option<String> = perc.as_ref().map(|_| pk::perception_file(&enemy));
        let counter: Option<String> = refd_opt(base_pack, &actor, &format!("Components/{COUNTER_REF}"));
        let seq: Option<String> = sched.as_deref().and_then(|s| refd_opt(base_pack, s, SEQ));
        let life: Option<String> = refd_opt(base_pack, &actor, &format!("Components/{LIFE_REF}"));
        let lp: Option<String> = life.as_deref().and_then(|l| refd_opt(base_pack, l, LIFE));
        Ok(Names {
            base: r.base.clone(),
            actor: r.enemy.clone(),
            enemy,
            in_place,
            fight,
            fight_new,
            asc,
            asc_new,
            sched,
            bsa,
            root,
            root_new,
            module,
            module_new,
            perc,
            perc_new,
            counter,
            seq,
            life,
            lp,
        })
    }

    fn sched_new(&self) -> String {
        pk::sched_file(&self.enemy)
    }

    fn bsa_new(&self) -> String {
        pk::bsa_file(&self.enemy)
    }

    fn new(&self, p: &str) -> String {
        named(p, &self.base, &self.enemy)
    }

    fn ainb_new(&self, old: &str) -> String {
        if self.fight.as_deref() == Some(old)
            && let Some(ref p) = self.fight_new
        {
            return p.clone();
        }
        if self.module.as_deref() == Some(old)
            && let Some(ref p) = self.module_new
        {
            return p.clone();
        }
        if self.root.as_deref() == Some(old)
            && let Some(ref p) = self.root_new
        {
            return p.clone();
        }
        let pref: String = format!("{AI_DIR}{}", self.base);
        if let Some(rest) = old.strip_prefix(&pref) {
            return format!("{AI_DIR}{}{rest}", self.enemy);
        }
        let fname: &str = file(old);
        if self.in_place {
            let tail: &str = self.actor.strip_prefix("Enemy_").unwrap_or(&self.actor);
            return match fname.split_once('.') {
                Some((head, rest)) => format!("{AI_DIR}{head}_{tail}{IN_PLACE_SUFFIX}.{rest}"),
                None => format!("{AI_DIR}{}_{fname}", self.enemy),
            };
        }
        let tail: &str = self.enemy.strip_prefix("Enemy_C_").unwrap_or(&self.enemy);
        match fname.split_once('.') {
            Some((head, rest)) => format!("{AI_DIR}{head}C_{tail}.{rest}"),
            None => format!("{AI_DIR}{}_{fname}", self.enemy),
        }
    }
}

fn replace_ain_ref(cur: &str, old_path: &str, new_path: &str) -> Option<String> {
    let old_tail: String = format!("/{}.ain", stem(old_path));
    let new_tail: String = format!("/{}.ain", stem(new_path));
    cur.strip_suffix(&old_tail).map(|dir| format!("{dir}{new_tail}"))
}

fn replace_ain_ref_or_default(cur: Option<&str>, old_path: &str, new_path: &str) -> String {
    cur.and_then(|s| replace_ain_ref(s, old_path, new_path))
        .unwrap_or_else(|| format!("{WORK_AI}{}.ain", stem(new_path)))
}

fn resolve_graph(es: &[Entry], n: &Names, g: &Graph) -> Result<String, Fail> {
    let nope = |why: String| -> Fail { Refusal::new(Kind::Graph, why).into() };
    let find_ci = |suffix: &str| -> Result<String, Fail> {
        let low: String = suffix.to_ascii_lowercase();
        let hits: Vec<&str> = es
            .iter()
            .map(|e| e.name.as_str())
            .filter(|p| p.starts_with(AI_DIR) && p.to_ascii_lowercase().ends_with(&low))
            .collect();
        match hits.as_slice() {
            [one] => Ok((*one).to_string()),
            [] => Err(nope(format!("{}: no graph ending with {suffix} in {}'s pack", g.text(), n.base))),
            many => {
                let own_pref: String = format!("{AI_DIR}{}", n.base).to_ascii_lowercase();
                let owned: Vec<&str> = many.iter().copied().filter(|p| p.to_ascii_lowercase().starts_with(&own_pref)).collect();
                if owned.len() == 1 {
                    Ok(owned[0].to_string())
                } else {
                    Err(nope(format!("{}: {} graphs match {suffix} in {}'s pack", g.text(), many.len(), n.base)))
                }
            }
        }
    };
    match g {
        Graph::Fight(name) => {
            if name == FIGHT
                && let Some(ref f) = n.fight
            {
                return Ok(f.clone());
            }
            let exact: String = format!("{AI_DIR}{}_{name}.actionseq.root.ainb", n.base);
            if es.iter().any(|e| e.name == exact) {
                return Ok(exact);
            }
            let exact_root: String = format!("{AI_DIR}{}_{name}.root.ainb", n.base);
            if es.iter().any(|e| e.name == exact_root) {
                return Ok(exact_root);
            }
            find_ci(&format!("_{name}.actionseq.root.ainb"))
                .or_else(|_| find_ci(&format!("_{name}.root.ainb")))
        }
        Graph::Action(name) => {
            if name == ACTION
                && let Some(ref m) = n.module
            {
                return Ok(m.clone());
            }
            find_ci(&format!(".action.{name}.module.ainb"))
        }
        Graph::ActionRoot => n
            .root
            .clone()
            .ok_or_else(|| nope(format!("{}: {} has no action root graph", g.text(), n.base))),
        Graph::Brain(None) => n
            .bsa
            .as_deref()
            .and_then(|b| ain_ref_opt(es, b, "BrainAinPath"))
            .or_else(|| find_opt(es, &format!("{AI_DIR}{}.brain.root.ainb", n.base)))
            .ok_or_else(|| nope(format!("{}: {} has no brain root graph", g.text(), n.base))),
        Graph::Brain(Some(name)) => find_ci(&format!(".brain.{name}.module.ainb")),
        Graph::Utility => n
            .bsa
            .as_deref()
            .and_then(|b| ain_ref_opt(es, b, "UtilityAinPath"))
            .or_else(|| find_opt(es, &format!("{AI_DIR}{}.utility.root.ainb", n.base)))
            .ok_or_else(|| nope(format!("{}: {} has no utility root graph", g.text(), n.base))),
        Graph::Interrupt(name) => find_ci(&format!(".action.interrupt{name}.module.ainb"))
            .or_else(|_| find_ci(&format!(".interrupt{name}.module.ainb")))
            .or_else(|_| find_ci(&format!(".interrupt.{name}.module.ainb")))
            .or_else(|_| find_ci(&format!("_{name}.interruptseq.root.ainb"))),
        Graph::Reaction(name) => find_ci(&format!(".action.reaction{name}.module.ainb"))
            .or_else(|_| find_ci(&format!(".reaction.{name}.module.ainb")))
            .or_else(|_| find_ci(&format!(".reaction{name}.module.ainb"))),
        Graph::Idle => find_ci(".brain.wait.module.ainb")
            .or_else(|_| find_ci(".brain.idle.module.ainb"))
            .or_else(|_| find_ci(".action.wait.module.ainb"))
            .or_else(|_| find_ci(".action.idle.module.ainb")),
        Graph::Root => {
            let actor: String = pk::actor_file(&n.base);
            refd_opt(es, &actor, &format!("Components/{AI_INFO_REF}"))
                .and_then(|info| ain_ref_opt(es, &info, "RootAIRef"))
                .or_else(|| find_opt(es, &format!("{AI_DIR}{}.root.ainb", n.base)))
                .ok_or_else(|| nope(format!("{}: {} has no root AI graph", g.text(), n.base)))
        }
        Graph::File(p) => find_opt(es, p).ok_or_else(|| nope(format!("file:{p} is not in {}'s pack", n.base))),
    }
}

fn collect_bb_table_instance_keys(es: &[Entry], file_path: &str, out: &mut BS<String>, depth: usize) {
    if depth >= DEPTH {
        return;
    }
    let Some(e) = es.iter().find(|x| x.name == file_path) else {
        return;
    };
    let Ok(y) = By::parse(&e.data) else {
        return;
    };
    if let Nd::Map(m) = &y.root {
        for r in m.iter().filter_map(|(_, v)| v.as_arr()).flatten() {
            if r.get("IsInstanceParam") == Some(&Nd::Bool(true))
                && let Some(k) = r.get("BBKey").and_then(Nd::as_str)
            {
                out.insert(k.to_string());
            }
        }
    }
    if let Some(up) = y.root.get("$parent").and_then(Nd::as_str).and_then(resolve_ref) {
        collect_bb_table_instance_keys(es, &up, out, depth + 1);
    }
}

fn collect_bb_info_tables(es: &[Entry], info_path: &str, out: &mut Vec<String>, depth: usize) {
    if depth >= DEPTH {
        return;
    }
    let Some(e) = es.iter().find(|x| x.name == info_path) else {
        return;
    };
    let Ok(y) = By::parse(&e.data) else {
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
        collect_bb_info_tables(es, &up, out, depth + 1);
    }
}

pub(crate) fn instance_param_keys(es: &[Entry], base: &str) -> BS<String> {
    let mut out: BS<String> = BS::new();
    let actor: String = pk::actor_file(base);
    if let Some(info) = refd_opt(es, &actor, &format!("Components/{BB_REF}")) {
        let mut tables: Vec<String> = Vec::new();
        collect_bb_info_tables(es, &info, &mut tables, 0);
        for t in &tables {
            collect_bb_table_instance_keys(es, t, &mut out, 0);
        }
    }
    out
}

fn apply_blackboard(a: &mut Ainb, what: &str, instance_keys: &BS<String>, items: &[(usize, &str, &J)], notes: &mut Vec<Note>) -> Result<(), Fail> {
    for &(at, key, to) in items {
        if instance_keys.contains(key) {
            return Err(Refusal::new(Kind::BadValue, format!("{key}: IsInstanceParam blackboard keys are read-only placement parameters"))
                .at_change(at)
                .at_card(key)
                .into());
        }
        let head: &[u8] = a.bb.get(..BB_HEAD).ok_or(E::Format("fight editor: the graph blackboard header is too short"))?;
        let mut counts: [usize; BB_TYPES] = [0; BB_TYPES];
        let mut total: usize = 0;
        for t in 0..BB_TYPES {
            counts[t] = u16::from_le_bytes([head[t * 8], head[t * 8 + 1]]) as usize;
            total += counts[t];
        }
        let val_base: usize = BB_HEAD + total * 8;
        let mut row_idx: usize = 0;
        let mut val_off: usize = 0;
        let mut found: Option<(usize, usize)> = None;
        for t in 0..BB_TYPES {
            let sz: usize = BB_SIZES[t];
            for _ in 0..counts[t] {
                let row: &[u8] = a.bb.get(BB_HEAD + row_idx * 8..BB_HEAD + row_idx * 8 + 8).ok_or(E::Format("fight editor: blackboard row out of range"))?;
                let w: u32 = u32::from_le_bytes([row[0], row[1], row[2], row[3]]);
                let name: &str = a.s(w & 0x3f_ffff);
                if name == key {
                    found = Some((t, val_base + val_off));
                    break;
                }
                row_idx += 1;
                val_off += sz;
            }
            if found.is_some() {
                break;
            }
        }
        let Some((t, offset)) = found else {
            return Err(Refusal::new(Kind::NoInput, format!("{what} has no blackboard key named {key}"))
                .at_change(at)
                .at_card(key)
                .into());
        };
        let sz: usize = BB_SIZES[t];
        if sz == 0 || offset + sz > a.bb.len() {
            return Err(Refusal::new(Kind::BadValue, format!("{what} blackboard key {key} has no editable scalar value"))
                .at_change(at)
                .at_card(key)
                .into());
        }
        let bad_val = || -> Fail {
            Refusal::new(Kind::BadValue, format!("{what} blackboard key {key}: {to} does not fit its type"))
                .at_change(at)
                .at_card(key)
                .into()
        };
        let new_bytes: Vec<u8> = match (t, to) {
            (0, J::Str(s)) => {
                let cur_off: u32 = u32::from_le_bytes([a.bb[offset], a.bb[offset + 1], a.bb[offset + 2], a.bb[offset + 3]]);
                if a.s(cur_off) == s.as_str() {
                    notes.push(Note { change: at, text: format!("blackboard {key} already holds that value, nothing changed") });
                    continue;
                }
                a.pool.add(s).to_le_bytes().to_vec()
            }
            (1, J::Int(i)) => i32::try_from(*i).map_err(|_| bad_val())?.to_le_bytes().to_vec(),
            (1, J::Num(f)) if f.fract() == 0.0 && f.abs() < 2e9 => (*f as i32).to_le_bytes().to_vec(),
            (3, J::Int(i)) => (*i as f32).to_le_bytes().to_vec(),
            (3, J::Num(f)) if f.is_finite() => (*f as f32).to_le_bytes().to_vec(),
            (4, J::Bool(b)) => u32::from(*b).to_le_bytes().to_vec(),
            (5, J::Arr(xs)) if xs.len() == 3 => {
                let mut v: Vec<u8> = Vec::with_capacity(12);
                for x in xs {
                    let f: f64 = x.as_f64().filter(|n| n.is_finite()).ok_or_else(bad_val)?;
                    v.extend_from_slice(&(f as f32).to_le_bytes());
                }
                v
            }
            _ => return Err(bad_val()),
        };
        if a.bb[offset..offset + sz] == new_bytes[..] {
            notes.push(Note { change: at, text: format!("blackboard {key} already holds that value, nothing changed") });
            continue;
        }
        a.bb[offset..offset + sz].copy_from_slice(&new_bytes);
    }
    Ok(())
}

fn apply_action_root(a: &mut Ainb, items: &[(usize, &str, &str, &J)], notes: &mut Vec<Note>) -> Result<(), Fail> {
    for &(at, row, prop, to) in items {
        let card: String = format!("{row}.{prop}");
        let el: usize = match a.cmd_root(row) {
            Some(i) => i,
            None => {
                let hits: Vec<usize> = a.find_els(row);
                match hits.as_slice() {
                    [one] => *one,
                    [] => {
                        return Err(Refusal::new(Kind::NoMatch, format!("action_root has no row or module named {row}"))
                            .at_change(at)
                            .at_card(card)
                            .into());
                    }
                    many => {
                        return Err(Refusal::new(Kind::ManyMatch, format!("action_root has {} modules named {row}", many.len()))
                            .at_change(at)
                            .at_card(card)
                            .found(many.len())
                            .into());
                    }
                }
            }
        };
        let prop_k: Option<usize> = if a.prop_s32(el, prop).is_some() {
            Some(0)
        } else if a.prop_bool(el, prop).is_some() {
            Some(1)
        } else if a.prop_f32(el, prop).is_some() {
            Some(2)
        } else if a.prop_str(el, prop).is_some() {
            Some(3)
        } else {
            None
        };
        if let Some(k) = prop_k {
            let same: Option<[u8; 4]> = if k == 3 { None } else { graph::bytes(k, to) };
            let fits: bool = if k == 3 { matches!(to, J::Str(_)) } else { same.is_some() };
            if !fits {
                return Err(Refusal::new(Kind::BadValue, format!("action_root {row}.{prop} does not accept {to}"))
                    .at_change(at)
                    .at_card(card)
                    .into());
            }
            let unchanged: bool = match (k, to) {
                (0, _) => a.prop_s32(el, prop).map(i32::to_le_bytes) == same,
                (1, _) => a.prop_bool(el, prop).map(|b| u32::from(b).to_le_bytes()) == same,
                (2, _) => a.prop_f32(el, prop).map(f32::to_le_bytes) == same,
                (_, J::Str(s)) => a.prop_str(el, prop) == Some(s.as_str()),
                _ => false,
            };
            if unchanged {
                notes.push(Note { change: at, text: format!("action_root {row}.{prop} already holds that value, nothing changed") });
                continue;
            }
            match (k, to) {
                (0, _) => a.set_prop_s32(el, prop, i32::from_le_bytes(same.unwrap_or([0; 4])))?,
                (1, _) => a.set_prop_bool(el, prop, same.is_some_and(|b| b != [0; 4]))?,
                (2, _) => a.set_prop_f32(el, prop, f32::from_le_bytes(same.unwrap_or([0; 4])))?,
                (_, J::Str(s)) => a.set_prop_str(el, prop, s)?,
                _ => return Err(Refusal::new(Kind::BadValue, format!("action_root {row}.{prop} does not accept {to}")).at_change(at).at_card(card).into()),
            };
            continue;
        }
        let in_k: Option<usize> = (0..4).find(|&k| a.find_in(el, k, prop).is_some());
        if let Some(k) = in_k {
            let same: Option<[u8; 4]> = if k == 3 { None } else { graph::bytes(k, to) };
            let fits: bool = if k == 3 { matches!(to, J::Str(_)) } else { same.is_some() };
            if !fits {
                return Err(Refusal::new(Kind::BadValue, format!("action_root {row}.{prop} does not accept {to}"))
                    .at_change(at)
                    .at_card(card)
                    .into());
            }
            match (k, to) {
                (0, _) => a.force_s32(el, prop, i32::from_le_bytes(same.unwrap_or([0; 4])))?,
                (1, _) => a.force_bool(el, prop, same.is_some_and(|b| b != [0; 4]))?,
                (2, _) => a.force_f32(el, prop, f32::from_le_bytes(same.unwrap_or([0; 4])))?,
                (_, J::Str(s)) => a.force_str(el, prop, s)?,
                _ => return Err(Refusal::new(Kind::BadValue, format!("action_root {row}.{prop} does not accept {to}")).at_change(at).at_card(card).into()),
            };
            continue;
        }
        return Err(Refusal::new(Kind::NoInput, format!("action_root {row} has no property named {prop}"))
            .at_change(at)
            .at_card(card)
            .into());
    }
    Ok(())
}

impl State {
    fn new(global_z: Option<Vec<u8>>) -> State {
        State { ainbs: BM::new(), bymls: BM::new(), raws: BM::new(), own_raws: BM::new(), peers: Vec::new(), extra_packs: Vec::new(), elink_adds: Vec::new(), actor_refs: BM::new(), global_z }
    }

    fn add_extra_pack(&mut self, actor: String, donor: Option<String>, base: Vec<Entry>, entries: Vec<Entry>) {
        if let Some(pos) = self.extra_packs.iter().position(|e| e.actor == actor) {
            if donor.is_some() {
                self.extra_packs[pos].donor = donor;
            }
            self.extra_packs[pos].entries = entries;
        } else {
            self.extra_packs.push(ExtraPack { actor, donor, base, entries });
        }
    }

    fn add_raw(&mut self, path: String, data: Vec<u8>) {
        self.raws.entry(path).or_insert(data);
    }

    fn add_own_raw(&mut self, path: String, data: Vec<u8>) {
        self.own_raws.insert(path, data);
    }

    fn add_peer(&mut self, path: String, len: usize) {
        if !self.peers.iter().any(|(p, _)| p == &path) {
            self.peers.push((path, len));
        }
    }

    fn ensure_ainb(&mut self, es: &[Entry], n: &Names, old_path: &str) -> Result<String, Fail> {
        if let Some((np, _)) = self.ainbs.get(old_path) {
            return Ok(np.clone());
        }
        let raw: &[u8] = &find(es, old_path)?.data;
        let a: Ainb = Ainb::parse(raw)?;
        let np: String = n.ainb_new(old_path);
        self.ainbs.insert(old_path.to_string(), (np.clone(), a));
        Ok(np)
    }

    fn ensure_byml(&mut self, es: &[Entry], old_path: &str, new_path: String) -> Result<String, Fail> {
        if let Some((np, _)) = self.bymls.get(old_path) {
            return Ok(np.clone());
        }
        let raw: &[u8] = &find(es, old_path)?.data;
        let y: By = By::parse(raw)?;
        self.bymls.insert(old_path.to_string(), (new_path.clone(), y));
        Ok(new_path)
    }

    fn set_actor_ref(&mut self, key: &str, new_path: &str) {
        self.actor_refs.insert(key.to_string(), format!("?{new_path}"));
    }

    fn set_actor_ref_raw(&mut self, key: &str, value: String) {
        self.actor_refs.insert(key.to_string(), value);
    }

    fn ensure_bsa(&mut self, es: &[Entry], n: &Names) -> Result<Option<String>, Fail> {
        let Some(ref bsa) = n.bsa else {
            return Ok(None);
        };
        let np: String = self.ensure_byml(es, bsa, n.bsa_new())?;
        self.set_actor_ref(BSA_REF, &np);
        Ok(Some(bsa.clone()))
    }

    fn ensure_sched(&mut self, es: &[Entry], n: &Names) -> Result<Option<String>, Fail> {
        let Some(ref sched) = n.sched else {
            return Ok(None);
        };
        let np: String = self.ensure_byml(es, sched, n.sched_new())?;
        if let Some(bsa) = self.ensure_bsa(es, n)?
            && let Some((_, by)) = self.bymls.get_mut(&bsa)
        {
            by.root.set("SchedulerParamPath", Nd::Str(pk::work(&np)));
        }
        Ok(Some(sched.clone()))
    }

    fn ensure_life(&mut self, es: &[Entry], n: &Names) -> Result<Option<String>, Fail> {
        let Some(ref life) = n.life else {
            return Ok(None);
        };
        let np: String = self.ensure_byml(es, life, n.new(life))?;
        self.set_actor_ref(LIFE_REF, &np);
        Ok(Some(life.clone()))
    }

    fn ensure_gpt(&mut self, es: &[Entry], n: &Names) -> Result<Option<String>, Fail> {
        let actor: String = pk::actor_file(&n.base);
        let Some(gpt) = refd_opt(es, &actor, &format!("Components/{GPT_REF}")) else {
            return Ok(None);
        };
        let np: String = self.ensure_byml(es, &gpt, n.new(&gpt))?;
        self.set_actor_ref(GPT_REF, &np);
        Ok(Some(gpt))
    }

    fn repoint_ainb(&mut self, es: &[Entry], n: &Names, old_path: &str, new_path: &str, seen: &mut BS<String>) -> Result<(), Fail> {
        if !seen.insert(old_path.to_string()) {
            return Ok(());
        }
        if let Some(ref bsa) = n.bsa {
            let mut slots: Vec<(&'static str, String)> = Vec::new();
            for slot in ["ActionSlotMainAin", "BrainAinPath", "UtilityAinPath"] {
                if let Some(cur) = ref_str_opt(es, bsa, slot)
                    && let Some(rep) = replace_ain_ref(&cur, old_path, new_path)
                {
                    slots.push((slot, rep));
                }
            }
            if !slots.is_empty()
                && let Some(bsa_key) = self.ensure_bsa(es, n)?
                && let Some((_, by)) = self.bymls.get_mut(&bsa_key)
            {
                for (slot, rep) in slots {
                    by.root.set(slot, Nd::Str(rep));
                }
            }
        }
        let actor: String = pk::actor_file(&n.base);
        if let Some(info) = refd_opt(es, &actor, &format!("Components/{AI_INFO_REF}"))
            && let Some(cur) = ref_str_opt(es, &info, "RootAIRef")
            && let Some(rep) = replace_ain_ref(&cur, old_path, new_path)
        {
            let np: String = self.ensure_byml(es, &info, n.new(&info))?;
            if let Some((_, by)) = self.bymls.get_mut(&info) {
                by.root.set("RootAIRef", Nd::Str(rep));
            }
            self.set_actor_ref(AI_INFO_REF, &np);
        }
        let asc_hits: Vec<String> = es
            .iter()
            .filter(|e| e.name.starts_with("Game/BSA/ActionSeqContainer/") && e.name.ends_with(".bgyml"))
            .filter(|e| {
                By::parse(&e.data)
                    .ok()
                    .and_then(|y| y.root.get("ActionSeqs").and_then(Nd::as_arr).map(|arr| {
                        arr.iter().any(|s| s.get("AinPath").and_then(Nd::as_str).is_some_and(|p| replace_ain_ref(p, old_path, new_path).is_some()))
                    }))
                    .unwrap_or(false)
            })
            .map(|e| e.name.clone())
            .collect();
        for asc in asc_hits {
            let asc_new: String = if n.asc.as_deref() == Some(asc.as_str()) {
                n.asc_new.clone().unwrap_or_else(|| n.new(&asc))
            } else {
                n.new(&asc)
            };
            let asc_np: String = self.ensure_byml(es, &asc, asc_new)?;
            if let Some((_, by)) = self.bymls.get_mut(&asc)
                && let Some(Nd::Arr(seqs)) = by.root.get_mut("ActionSeqs")
            {
                for s in seqs.iter_mut() {
                    if let Some(p) = s.get("AinPath").and_then(Nd::as_str).map(str::to_string)
                        && let Some(rep) = replace_ain_ref(&p, old_path, new_path)
                    {
                        s.set("AinPath", Nd::Str(rep));
                    }
                }
            }
            if let Some(sched) = self.ensure_sched(es, n)?
                && let Some((_, sby)) = self.bymls.get_mut(&sched)
                && let Some(Nd::Arr(verbs)) = sby.root.get_mut("BrainVerbs")
            {
                let old_work: String = pk::work(&asc);
                let new_work: String = pk::work(&asc_np);
                for v in verbs.iter_mut() {
                    if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(old_work.as_str()) {
                        v.set("ActionSeqContainer", Nd::Str(new_work.clone()));
                    }
                }
            }
        }
        let target_file: &str = file(old_path);
        let parent_ainbs: Vec<String> = es
            .iter()
            .filter(|e| e.name.ends_with(".ainb") && e.name != old_path)
            .filter(|e| Ainb::parse(&e.data).ok().is_some_and(|a| files(&a).contains(&target_file)))
            .map(|e| e.name.clone())
            .collect();
        for p in parent_ainbs {
            let p_new: String = self.ensure_ainb(es, n, &p)?;
            if let Some((_, pa)) = self.ainbs.get_mut(&p) {
                let at: Vec<usize> = pa.find_els(stem(old_path));
                for i in at {
                    rename(pa, i, stem(new_path));
                }
                if files(pa).contains(&target_file) {
                    repoint(pa, target_file, file(new_path))?;
                }
            }
            self.repoint_ainb(es, n, &p, &p_new, seen)?;
        }
        Ok(())
    }

    fn resolve_and_wire_data(&mut self, es: &[Entry], n: &Names, file_spec: &str, at: usize) -> Result<String, Fail> {
        let actor: String = pk::actor_file(&n.base);
        let missing = |why: String| -> Fail { Refusal::new(Kind::DataFile, why).at_change(at).into() };
        if let Some(rel) = file_spec.strip_prefix("file:") {
            if !rel.ends_with(".bgyml") || rel.starts_with('/') || rel.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
                return Err(missing(format!("file {file_spec}: must be a relative .bgyml path in the pack")));
            }
            if !es.iter().any(|e| e.name == rel) {
                return Err(missing(format!("file {file_spec}: {rel} is not in {}'s pack", n.base)));
            }
            let np: String = self.ensure_byml(es, rel, n.new(rel))?;
            self.repoint_bgyml(es, n, rel, &np)?;
            return Ok(rel.to_string());
        }
        match file_spec {
            SIGHT => {
                let old: String = n.perc.clone().ok_or_else(|| missing(format!("{} has no {SIGHT}", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.perc_new.clone().unwrap_or_else(|| pk::perception_file(&n.enemy)))?;
                self.set_actor_ref(PERCEPTION_REF, &np);
                Ok(old)
            }
            COUNTER => {
                let old: String = n.counter.clone().ok_or_else(|| missing(format!("{} has no {COUNTER}", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.new(&old))?;
                self.set_actor_ref(COUNTER_REF, &np);
                Ok(old)
            }
            SEQ => {
                let old: String = n.seq.clone().ok_or_else(|| missing(format!("{} has no {SEQ}", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.new(&old))?;
                if let Some(sched) = self.ensure_sched(es, n)?
                    && let Some((_, by)) = self.bymls.get_mut(&sched)
                {
                    by.root.set(SEQ, Nd::Str(pk::work(&np)));
                }
                Ok(old)
            }
            LIFE => {
                let old: String = n.lp.clone().ok_or_else(|| missing(format!("{} has no {LIFE}", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.new(&old))?;
                if let Some(life) = self.ensure_life(es, n)?
                    && let Some((_, by)) = self.bymls.get_mut(&life)
                {
                    by.root.set(LIFE, Nd::Str(pk::work(&np)));
                }
                Ok(old)
            }
            LIFE_PARAM => {
                let old: String = self.ensure_life(es, n)?.ok_or_else(|| missing(format!("{} has no {LIFE_PARAM}", n.base)))?;
                Ok(old)
            }
            DAMAGE_RATES => {
                let life: String = n.life.clone().ok_or_else(|| missing(format!("{} has no {LIFE_PARAM} for {DAMAGE_RATES}", n.base)))?;
                let old: String = refd_opt(es, &life, "DamageParameters").ok_or_else(|| missing(format!("{} has no DamageParameters", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.new(&old))?;
                if let Some(lk) = self.ensure_life(es, n)?
                    && let Some((_, by)) = self.bymls.get_mut(&lk)
                {
                    by.root.set("DamageParameters", Nd::Str(pk::work(&np)));
                }
                Ok(old)
            }
            BSA_PARAM => {
                let old: String = self.ensure_bsa(es, n)?.ok_or_else(|| missing(format!("{} has no {BSA_PARAM}", n.base)))?;
                Ok(old)
            }
            DEATH_PARAM => self.wire_actor_comp(es, n, &actor, DEATH_REF, file_spec, at),
            ACTOR_HOLDER => self.wire_actor_comp(es, n, &actor, HOLDER_REF, file_spec, at),
            PERIMETER => self.wire_actor_comp(es, n, &actor, PERIMETER_REF, file_spec, at),
            SLOPE => self.wire_actor_comp(es, n, &actor, SLOPE_REF, file_spec, at),
            EQUIPMENT => self.wire_actor_comp(es, n, &actor, EQUIP_REF, file_spec, at),
            MOVEMENT_PARAM => self.wire_gpt_comp(es, n, "MovementParam", file_spec, at),
            ATTACK_PARAM => self.wire_gpt_comp(es, n, "gamebalance_AttackParam", file_spec, at),
            ENEMY_COMMON => self.wire_gpt_comp(es, n, "EnemyCommonParam", file_spec, at),
            SHOOTER_PARAM => self.wire_actor_comp(es, n, &actor, "ShooterRef", file_spec, at),
            BB_TABLE => {
                let info: String = refd_opt(es, &actor, &format!("Components/{BB_REF}")).ok_or_else(|| missing(format!("{} has no BlackboardInfo", n.base)))?;
                let mut tables: Vec<String> = Vec::new();
                collect_bb_info_tables(es, &info, &mut tables, 0);
                let old: String = tables
                    .iter()
                    .find(|t| t.contains(&n.base) && es.iter().any(|e| e.name == **t))
                    .or_else(|| tables.iter().rev().find(|t| es.iter().any(|e| e.name == **t)))
                    .cloned()
                    .ok_or_else(|| missing(format!("{} has no {BB_TABLE}", n.base)))?;
                let np: String = self.ensure_byml(es, &old, n.new(&old))?;
                let info_np: String = self.ensure_byml(es, &info, n.new(&info))?;
                if let Some((_, iby)) = self.bymls.get_mut(&info) {
                    let old_work: String = pk::work(&old);
                    let new_work: String = pk::work(&np);
                    if let Some(Nd::Arr(arr)) = iby.root.get_mut("BlackboardParamTables") {
                        let mut hit: bool = false;
                        for item in arr.iter_mut() {
                            if item.as_str() == Some(old_work.as_str()) {
                                *item = Nd::Str(new_work.clone());
                                hit = true;
                            }
                        }
                        if !hit {
                            arr.push(Nd::Str(new_work));
                        }
                    } else {
                        iby.root.set("BlackboardParamTables", Nd::Arr(vec![Nd::Str(new_work)]));
                    }
                }
                self.set_actor_ref(BB_REF, &info_np);
                Ok(old)
            }
            other => self.wire_gpt_comp(es, n, other, other, at),
        }
    }

    fn has_gpt_comp(es: &[Entry], base: &str, comp_key: &str) -> bool {
        let actor: String = pk::actor_file(base);
        let Some(gpt) = refd_opt(es, &actor, &format!("Components/{GPT_REF}")) else {
            return false;
        };
        refd_opt(es, &gpt, &format!("Components/{comp_key}")).is_some()
    }

    fn wire_actor_comp(&mut self, es: &[Entry], n: &Names, actor: &str, ref_key: &str, file_spec: &str, at: usize) -> Result<String, Fail> {
        let old: String = refd_opt(es, actor, &format!("Components/{ref_key}"))
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no {file_spec}", n.base)).at_change(at))?;
        let np: String = self.ensure_byml(es, &old, n.new(&old))?;
        self.set_actor_ref(ref_key, &np);
        Ok(old)
    }

    fn wire_gpt_comp(&mut self, es: &[Entry], n: &Names, comp_key: &str, file_spec: &str, at: usize) -> Result<String, Fail> {
        let gpt: String = self
            .ensure_gpt(es, n)?
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no GameParameterTable for {file_spec}", n.base)).at_change(at))?;
        let old: String = refd_opt(es, &gpt, &format!("Components/{comp_key}"))
            .ok_or_else(|| Refusal::new(Kind::DataFile, format!("{} has no {file_spec}", n.base)).at_change(at))?;
        let np: String = self.ensure_byml(es, &old, n.new(&old))?;
        if let Some((_, by)) = self.bymls.get_mut(&gpt) {
            if by.root.get("Components").is_none() {
                by.root.set("Components", Nd::Map(Vec::new()));
            }
            if let Some(comps) = by.root.get_mut("Components") {
                comps.set(comp_key, Nd::Str(format!("?{np}")));
            }
        }
        Ok(old)
    }

    fn repoint_bgyml(&mut self, es: &[Entry], n: &Names, old_path: &str, new_path: &str) -> Result<(), Fail> {
        let q_old: String = format!("?{old_path}");
        let w_old: String = pk::work(old_path);
        let q_new: String = format!("?{new_path}");
        let w_new: String = pk::work(new_path);
        let actor: String = pk::actor_file(&n.base);
        for k in matching_map_keys(es, &actor, Some("Components"), &q_old, &w_old) {
            self.set_actor_ref(&k, new_path);
        }
        if let Some(gpt) = refd_opt(es, &actor, &format!("Components/{GPT_REF}")) {
            let keys: Vec<String> = matching_map_keys(es, &gpt, Some("Components"), &q_old, &w_old);
            if !keys.is_empty()
                && let Some(gk) = self.ensure_gpt(es, n)?
                && let Some((_, by)) = self.bymls.get_mut(&gk)
            {
                if by.root.get("Components").is_none() {
                    by.root.set("Components", Nd::Map(Vec::new()));
                }
                if let Some(c) = by.root.get_mut("Components") {
                    for k in keys {
                        c.set(&k, Nd::Str(q_new.clone()));
                    }
                }
            }
        }
        if let Some(ref life) = n.life {
            let keys: Vec<String> = matching_map_keys(es, life, None, &q_old, &w_old);
            if !keys.is_empty()
                && let Some(lk) = self.ensure_life(es, n)?
                && let Some((_, by)) = self.bymls.get_mut(&lk)
            {
                for k in keys {
                    by.root.set(&k, Nd::Str(w_new.clone()));
                }
            }
        }
        if let Some(ref sched) = n.sched {
            let keys: Vec<String> = matching_map_keys(es, sched, None, &q_old, &w_old);
            if !keys.is_empty()
                && let Some(sk) = self.ensure_sched(es, n)?
                && let Some((_, by)) = self.bymls.get_mut(&sk)
            {
                for k in keys {
                    by.root.set(&k, Nd::Str(w_new.clone()));
                }
            }
        }
        if let Some(ref bsa) = n.bsa {
            let keys: Vec<String> = matching_map_keys(es, bsa, None, &q_old, &w_old);
            if !keys.is_empty()
                && let Some(bk) = self.ensure_bsa(es, n)?
                && let Some((_, by)) = self.bymls.get_mut(&bk)
            {
                for k in keys {
                    by.root.set(&k, Nd::Str(w_new.clone()));
                }
            }
        }
        Ok(())
    }
}

fn matching_map_keys(es: &[Entry], from: &str, sub: Option<&str>, q_old: &str, w_old: &str) -> Vec<String> {
    let mut cur: String = from.to_string();
    let mut seen: BS<String> = BS::new();
    let mut hits: Vec<String> = Vec::new();
    for _ in 0..DEPTH {
        let Some(e) = es.iter().find(|x| x.name == cur) else {
            break;
        };
        let Ok(y) = By::parse(&e.data) else {
            break;
        };
        let node: Option<&Nd> = match sub {
            Some(k) => y.root.get(k),
            None => Some(&y.root),
        };
        if let Some(Nd::Map(entries)) = node {
            for (k, v) in entries {
                if seen.insert(k.clone()) && (v.as_str() == Some(q_old) || v.as_str() == Some(w_old)) {
                    hits.push(k.clone());
                }
            }
        }
        let Some(parent) = y.root.get("$parent").and_then(Nd::as_str).and_then(resolve_ref) else {
            break;
        };
        cur = parent;
    }
    hits
}

pub fn apply(base_pack: &[Entry], r: &Recipe, rf: &mut Romfs) -> Result<Applied, Fail> {
    apply_with_cards(base_pack, r, rf, &|_| None, None)
}

pub fn apply_with(base_pack: &[Entry], r: &Recipe, rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Applied, Fail> {
    apply_with_cards(base_pack, r, rf, have, None)
}

pub fn apply_with_cards(
    base_pack: &[Entry],
    r: &Recipe,
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    custom_cards: Option<&Cards>,
) -> Result<Applied, Fail> {
    check(r)?;
    let in_place: bool = r.enemy == r.base;
    if in_place {
        if base_pack.iter().any(|e| e.name.contains(IN_PLACE_SUFFIX)) {
            return Err(E::Msg(format!("fight editor: the {} pack already holds in-place files ({IN_PLACE_SUFFIX})", r.base)).into());
        }
    } else if base_pack.iter().any(|e| e.name.contains(&r.enemy)) {
        return Err(E::Msg(format!("fight editor: the {} pack already holds files named {}", r.base, r.enemy)).into());
    }
    let n: Names = Names::of(base_pack, r)?;
    let mut graph_ops: BM<String, (String, Vec<(usize, &Change)>)> = BM::new();
    let mut bb_ops: BM<String, (String, Vec<(usize, &str, &J)>)> = BM::new();
    let mut ar_ops: Vec<(usize, &str, &str, &J)> = Vec::new();
    let mut data_ops: Vec<(usize, &str, &Change)> = Vec::new();
    let mut behavior_ops: Vec<(usize, &str, &[(String, J)])> = Vec::new();
    for (i, c) in r.changes.iter().enumerate() {
        match c {
            Change::Link { graph, .. }
            | Change::Remove { graph, .. }
            | Change::Set { graph, .. }
            | Change::Add { graph, .. }
            | Change::Feed { graph, .. } => {
                let p: String = resolve_graph(base_pack, &n, graph).map_err(|f| match f {
                    Fail::Refused(rf0) => Fail::Refused(rf0.at_change(i)),
                    other => other,
                })?;
                let slot: &mut (String, Vec<(usize, &Change)>) = graph_ops.entry(p).or_insert_with(|| (graph.text(), Vec::new()));
                slot.1.push((i, c));
            }
            Change::Blackboard { graph, key, to } => {
                let p: String = resolve_graph(base_pack, &n, graph).map_err(|f| match f {
                    Fail::Refused(rf0) => Fail::Refused(rf0.at_change(i)),
                    other => other,
                })?;
                let slot: &mut (String, Vec<(usize, &str, &J)>) = bb_ops.entry(p).or_insert_with(|| (graph.text(), Vec::new()));
                slot.1.push((i, key.as_str(), to));
            }
            Change::ActionRoot { row, prop, to } => {
                ar_ops.push((i, row.as_str(), prop.as_str(), to));
            }
            Change::Data { file, .. } => {
                if r.format < FORMAT_V2 {
                    if !FILES.contains(&file.as_str()) {
                        return Err(Refusal::new(Kind::DataFile, format!("file {file}: this build writes {}", FILES.join(", "))).at_change(i).into());
                    }
                } else if !FILES_V2.contains(&file.as_str()) && !file.starts_with("file:") && !State::has_gpt_comp(base_pack, &n.base, file.as_str()) {
                    return Err(Refusal::new(Kind::DataFile, format!("file {file}: this build writes {}, any GameParameterTable component, or file:<path>", FILES_V2.join(", "))).at_change(i).into());
                }
                data_ops.push((i, file.as_str(), c));
            }
            Change::Behavior { card, values, .. } => {
                behavior_ops.push((i, card.as_str(), values.as_slice()));
            }
            _ => {}
        }
    }
    let cards: Vec<&str> = r
        .changes
        .iter()
        .filter_map(|c| if let Change::Add { card, .. } = c { Some(card.as_str()) } else { None })
        .collect();
    let kit: Option<Kit> = if cards.is_empty() {
        None
    } else if let Some(c) = custom_cards {
        Some(add::kit_with(rf, &r.base, base_pack, &cards, c.clone())?)
    } else {
        Some(add::kit(rf, &r.base, base_pack, &cards)?)
    };
    let mut notes: Vec<Note> = Vec::new();
    let mut st: State = State::new(have(crate::custom_enemies::leevers::GLOBAL));
    let mut fight_adds: Adds = Adds::default();
    let mut module_adds: Adds = Adds::default();
    if r.format < FORMAT_V2 {
        if let (Some(f), Some(fnw)) = (&n.fight, &n.fight_new) {
            let np: String = st.ensure_ainb(base_pack, &n, f)?;
            if let Some((_, a)) = st.ainbs.get_mut(f) {
                retitle(a, stem(fnw));
            }
            st.repoint_ainb(base_pack, &n, f, &np, &mut BS::new())?;
        }
        if let (Some(m), Some(mnw)) = (&n.module, &n.module_new) {
            let np: String = st.ensure_ainb(base_pack, &n, m)?;
            if let Some((_, a)) = st.ainbs.get_mut(m) {
                retitle(a, stem(mnw));
            }
            st.repoint_ainb(base_pack, &n, m, &np, &mut BS::new())?;
        }
        if let (Some(rt), Some(rnw)) = (&n.root, &n.root_new) {
            let np: String = st.ensure_ainb(base_pack, &n, rt)?;
            if let Some((_, a)) = st.ainbs.get_mut(rt) {
                retitle(a, stem(rnw));
            }
            st.repoint_ainb(base_pack, &n, rt, &np, &mut BS::new())?;
        }
        if n.perc.is_some() {
            let _: String = st.resolve_and_wire_data(base_pack, &n, SIGHT, 0)?;
        }
        if n.counter.is_some() {
            let _: String = st.resolve_and_wire_data(base_pack, &n, COUNTER, 0)?;
        }
        if n.seq.is_some() {
            let _: String = st.resolve_and_wire_data(base_pack, &n, SEQ, 0)?;
        }
        if n.lp.is_some() {
            let _: String = st.resolve_and_wire_data(base_pack, &n, LIFE, 0)?;
        }
    }
    for (old_path, (what, items)) in &graph_ops {
        let new_path: String = st.ensure_ainb(base_pack, &n, old_path)?;
        let raw: Vec<u8> = st
            .ainbs
            .get(old_path)
            .ok_or(E::Format("fight editor: cloned graph missing"))?
            .1
            .write()?;
        let (patched, mut gn, adds): (Vec<u8>, Vec<Note>, Adds) = graph::patch(&raw, stem(&new_path), what, items, kit.as_ref())?;
        notes.append(&mut gn);
        if n.fight.as_deref() == Some(old_path.as_str()) {
            fight_adds = adds;
        } else if n.module.as_deref() == Some(old_path.as_str()) {
            module_adds = adds;
        }
        if let Some((_, a)) = st.ainbs.get_mut(old_path) {
            *a = Ainb::parse(&patched)?;
        }
        st.repoint_ainb(base_pack, &n, old_path, &new_path, &mut BS::new())?;
    }
    if !bb_ops.is_empty() {
        let inst: BS<String> = instance_param_keys(base_pack, &r.base);
        for (old_path, (what, items)) in &bb_ops {
            let new_path: String = st.ensure_ainb(base_pack, &n, old_path)?;
            if let Some((_, a)) = st.ainbs.get_mut(old_path) {
                apply_blackboard(a, what, &inst, items, &mut notes)?;
            }
            st.repoint_ainb(base_pack, &n, old_path, &new_path, &mut BS::new())?;
        }
    }
    if !ar_ops.is_empty() {
        let root_path: String = resolve_graph(base_pack, &n, &Graph::ActionRoot).map_err(|f| match f {
            Fail::Refused(rf0) => Fail::Refused(rf0.at_change(ar_ops[0].0)),
            other => other,
        })?;
        let new_path: String = st.ensure_ainb(base_pack, &n, &root_path)?;
        if let Some((_, a)) = st.ainbs.get_mut(&root_path) {
            apply_action_root(a, &ar_ops, &mut notes)?;
        }
        st.repoint_ainb(base_pack, &n, &root_path, &new_path, &mut BS::new())?;
    }
    for (at, file_spec, c) in &data_ops {
        let Change::Data { path, mode, to, .. } = c else {
            continue;
        };
        let old_path: String = st.resolve_and_wire_data(base_pack, &n, file_spec, *at)?;
        let (_, by): &mut (String, By) = st.bymls.get_mut(&old_path).ok_or(E::Format("fight editor: cloned data file missing"))?;
        if let Some(t) = data::change(&mut by.root, path, *mode, to.as_ref()).map_err(|e| e.at_change(*at))? {
            notes.push(Note { change: *at, text: t });
        }
    }
    for &(at, card, values) in &behavior_ops {
        behaviors::apply(base_pack, rf, &n, &mut st, at, card, values, &mut notes)?;
    }
    if let Some(ref bsa) = n.bsa
        && st.bymls.contains_key(bsa)
        && let Some(ref rt) = n.root
        && let Some((rnw, _)) = st.ainbs.get(rt)
    {
        let rep: String = replace_ain_ref_or_default(ref_str_opt(base_pack, bsa, "ActionSlotMainAin").as_deref(), rt, rnw);
        if let Some((_, by)) = st.bymls.get_mut(bsa) {
            by.root.set("ActionSlotMainAin", Nd::Str(rep));
        }
    }
    let mut out: Vec<Entry> = base_pack.to_vec();
    let mut own: Vec<String> = Vec::new();
    for (old_path, (new_path, mut a)) in st.ainbs {
        retitle(&mut a, stem(&new_path));
        rb::sound(&a, format_args!("fight editor: {old_path}: "), "; ")?;
        let bytes: Vec<u8> = rb::graph(&a, rb::Keep::Links, E::Msg(format!("fight editor: the written {new_path} does not read back")))?;
        if let Some(at) = out.iter().position(|e| e.name == new_path) {
            out[at].data = bytes;
        } else {
            out.push(Entry { name: new_path.clone(), data: bytes });
            own.push(new_path);
        }
    }
    for (_, (new_path, y)) in st.bymls {
        let bytes: Vec<u8> = rb::byml(&y, E::Msg(format!("fight editor: the changed {new_path} file does not read back")))?;
        if let Some(at) = out.iter().position(|e| e.name == new_path) {
            out[at].data = bytes;
        } else {
            out.push(Entry { name: new_path.clone(), data: bytes });
            own.push(new_path);
        }
    }
    for (path, data) in st.own_raws {
        if let Some(at) = out.iter().position(|e| e.name == path) {
            out[at].data = data;
        } else {
            out.push(Entry { name: path.clone(), data });
            own.push(path);
        }
    }
    for (path, data) in st.raws {
        if !out.iter().any(|e| e.name == path) {
            out.push(Entry { name: path, data });
        }
    }
    let actor_path: String = pk::actor_file(&n.actor);
    if n.in_place {
        let pos: usize = out
            .iter()
            .position(|e| e.name == actor_path)
            .ok_or_else(|| E::Msg(format!("fight editor: {} missing {actor_path}", n.actor)))?;
        let mut y: By = By::parse(&out[pos].data)?;
        if !st.actor_refs.is_empty() {
            if y.root.get("Components").is_none() {
                y.root.set("Components", Nd::Map(Vec::new()));
            }
            let c: &mut Nd = y.root.get_mut("Components").ok_or(E::Format("fight editor: actor file has no Components"))?;
            for (k, v) in &st.actor_refs {
                c.set(k, Nd::Str(v.clone()));
            }
        }
        out[pos].data = rb::byml(&y, E::Msg(format!("fight editor: the changed {actor_path} file does not read back")))?;
    } else {
        let refs: Vec<(&str, String)> = st.actor_refs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        out.push(Entry { name: actor_path, data: pk::actor_param_with(&n.base, &refs)? });
    }
    notes.sort_by_key(|x| x.change);
    let heap_extra: i32 = behaviors::heap_extra(&r.changes);
    Ok(Applied { entries: out, notes, own, peers: st.peers, extra_packs: st.extra_packs, elink_adds: st.elink_adds, heap_extra, fight_adds, module_adds })
}

pub fn sync_effect_user(info: &mut By, ep: &ExtraPack) -> Res<bool> {
    let actor: By = match ep.entries.iter().find(|e| e.name == pk::actor_file(&ep.actor)) {
        Some(e) => By::parse(&e.data)?,
        None => return Ok(false),
    };
    let Some(path) = actor.root.get("Components").and_then(|c| c.get("ELinkRef")).and_then(Nd::as_str).and_then(resolve_ref) else {
        return Ok(false);
    };
    let link: By = By::parse(&find(&ep.entries, &path).map_err(|e| E::Msg(e.to_string()))?.data)?;
    let user: &str = link.root.get("UserName").and_then(Nd::as_str).ok_or(E::Format("A cloned projectile's effect file names no user"))?;
    let row: &mut Nd = info
        .root
        .as_arr_mut()
        .and_then(|v| v.iter_mut().find(|x| crate::pickup_pack::rows::id(x) == Some(ep.actor.as_str())))
        .ok_or_else(|| E::Msg(format!("{} has no actor row", ep.actor)))?;
    if row.get(crate::soul_model::ELINK_ROW).and_then(Nd::as_str) == Some(user) {
        return Ok(false);
    }
    row.set(crate::soul_model::ELINK_ROW, Nd::Str(user.to_string()));
    Ok(true)
}

#[allow(clippy::too_many_arguments)]
pub fn stage_extra_packs(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    outs: &mut Vec<crate::staging::Out>,
    sizes: &mut Vec<(String, u32)>,
    grown: &mut Vec<(String, usize, usize)>,
    info: &mut By,
    game: &mut By,
    tag: &mut crate::pickup_pack::tag::Table,
    extra_packs: Vec<ExtraPack>,
) -> Res<Vec<(String, Option<String>)>> {
    let mut projectiles: Vec<(String, Option<String>)> = Vec::new();
    for ep in extra_packs {
        projectiles.push((ep.actor.clone(), ep.donor.clone()));
        let raw: Vec<u8> = sarc::write(&ep.entries)?;
        let near: Vec<(String, usize)> = ep.base.iter().map(|e| (e.name.clone(), e.data.len())).collect();
        let mut tmp: Made = Made::default();
        pk::grown(&mut tmp, rst, &ep.entries, &[&ep.base]);
        grown.extend(tmp.grown);
        for e in &ep.entries {
            if !ep.base.iter().any(|b| b.name == e.name) {
                sizes.push((e.name.clone(), crate::pickup_pack::sizes::file_size(rst, &near, &e.name, e.data.len())?));
            }
        }
        let pid: u32 = match ep.donor.as_deref() {
            Some(donor) => {
                let dbz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(donor))?;
                let draw: Vec<u8> = rf.zs.decompress(&dbz)?;
                if crate::pickup_pack::rows::find(info, &ep.actor).is_none()
                    && crate::pickup_pack::rows::find(game, &ep.actor).is_none()
                {
                    pk::rows(info, game, donor, &ep.actor, draw.len(), raw.len())?;
                }
                sync_effect_user(info, &ep)?;
                if tag.find(&ep.actor).is_none() {
                    pk::tags(tag, donor, &ep.actor)?;
                }
                crate::flow_locations::dict_id(&dbz).unwrap_or(crate::pickup_pack::PACK_DICT)
            }
            None => crate::pickup_pack::PACK_DICT,
        };
        let mut pm: Made = Made::default();
        pk::packed(&mut pm, &ep.actor, &raw, pid)?;
        sizes.extend(pm.sizes);
        outs.extend(pm.outs);
    }
    Ok(projectiles)
}

pub fn stage_many(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, recipes: &[&Recipe]) -> Result<(Made, Vec<Note>), Fail> {
    let (m, notes, _): (Made, Vec<Note>, Vec<StageRecord>) = stage_many_with_cards(rf, have, rst, recipes, None)?;
    Ok((m, notes))
}

pub fn stage_many_layers(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    recipes: &[&Recipe],
    layers: &crate::fight::recipe::Layers,
) -> Result<(Made, Vec<Note>), Fail> {
    let (m, notes, _): (Made, Vec<Note>, Vec<StageRecord>) = stage_many_with_cards(rf, have, rst, recipes, layers.cards.as_ref())?;
    Ok((m, notes))
}

pub fn stage_layers(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    r: &Recipe,
    layers: &crate::fight::recipe::Layers,
) -> Result<(Made, Vec<Note>), Fail> {
    stage_many_layers(rf, have, rst, &[r], layers)
}

pub fn stage_many_with_cards(
    rf: &mut Romfs,
    have: &dyn Fn(&str) -> Option<Vec<u8>>,
    rst: &Rst,
    recipes: &[&Recipe],
    custom_cards: Option<&Cards>,
) -> Result<(Made, Vec<Note>, Vec<StageRecord>), Fail> {
    let mut m: Made = Made::default();
    let mut notes: Vec<Note> = Vec::new();
    let mut records: Vec<StageRecord> = Vec::new();
    if recipes.is_empty() {
        return Ok((m, notes, records));
    }
    let in_place_actors: Vec<&str> = recipes.iter().filter(|r| r.enemy == r.base).map(|r| r.base.as_str()).collect();
    let snap: pk::PackSnapshot = pk::PackSnapshot::capture(rf, have, &in_place_actors)?;
    let mut t: pk::Tables = pk::Tables::load(rf, have)?;
    let mut elink_adds: Vec<BoneFx> = Vec::new();
    for r in recipes {
        let in_place: bool = r.enemy == r.base;
        let clone_have: Box<dyn Fn(&str) -> Option<Vec<u8>> + '_> = Box::new(snap.overlay(have));
        let src_have: &dyn Fn(&str) -> Option<Vec<u8>> = if in_place { have } else { &*clone_have };
        let bz: Vec<u8> = pk::read_z(rf, src_have, &pk::pack_of(&r.base))?;
        let raw: Vec<u8> = rf.zs.decompress(&bz)?;
        let es: Vec<Entry> = sarc::parse(&raw)?;
        let clone_ff: Option<Recipe> = if !in_place
            && r.format >= crate::fight::recipe::FORMAT_V2
            && !r.enemy.starts_with("Enemy_DungeonBoss_")
            && !r.base.starts_with("Enemy_DungeonBoss_")
            && !crate::fight::standalone::has_friendly_fire_op(&r.changes)
            && !crate::fight::standalone::base_opted_out_friendly_fire(r)
            && behaviors::can_apply_friendly_fire(&es, &r.base)
        {
            let mut copy: Recipe = (*r).clone();
            copy.changes.push(crate::fight::standalone::friendly_fire_op());
            Some(copy)
        } else {
            None
        };
        let r: &Recipe = clone_ff.as_ref().unwrap_or(r);
        let ap: Applied = apply_with_cards(&es, r, rf, src_have, custom_cards)?;
        if in_place {
            pk::stage_in_place_with_peers_heap(rf, have, rst, &mut m, &mut t, &r.enemy, &ap.peers, ap.heap_extra, |_, _| Ok(ap.entries.clone()))?;
        } else {
            pk::stage_entry_with_peers_heap(rf, src_have, rst, &mut m, &mut t, &r.enemy, &r.base, &ap.peers, ap.heap_extra, |_, _, _| Ok(ap.entries.clone()))?;
        }
        let own: Vec<&str> = ap.own.iter().map(String::as_str).collect();
        pk::size_new_with_peers(rf, src_have, rst, &mut m, &r.base, &r.enemy, &ap.peers, &own)?;
        let projectiles: Vec<(String, Option<String>)> = stage_extra_packs(
            rf,
            have,
            rst,
            &mut m.outs,
            &mut m.sizes,
            &mut m.grown,
            &mut t.info,
            &mut t.game,
            &mut t.tag,
            ap.extra_packs,
        )?;
        let gamedata_flags: Vec<(String, i32)> = crate::difficulty::enhance_enemies::collect_gamedata_flags(&r.changes);
        records.push(StageRecord {
            enemy: r.enemy.clone(),
            base: r.base.clone(),
            in_place,
            projectiles,
            gamedata_flags,
        });
        elink_adds.extend(ap.elink_adds);
        notes.extend(ap.notes);
    }
    m.outs.extend(fx::bone_stage(rf, have, &elink_adds)?);
    t.outs(&mut m.outs)?;
    m.records = records.clone();
    Ok((m, notes, records))
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, r: &Recipe) -> Result<(Made, Vec<Note>), Fail> {
    stage_many(rf, have, rst, &[r])
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, r: &Recipe) -> Res<usize> {
    pk::write_staged(rf, pack, rst, "fight editor: no size table", |rf, have, t| stage(rf, have, t, r).map(|x| x.0).map_err(|f| E::Msg(f.to_string())))
}

pub fn write_many(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, recipes: &[&Recipe]) -> Res<usize> {
    if recipes.is_empty() {
        return Ok(0);
    }
    pk::write_staged(rf, pack, rst, "fight editor: no size table", |rf, have, t| stage_many(rf, have, t, recipes).map(|x| x.0).map_err(|f| E::Msg(f.to_string())))
}

#[cfg(test)]
mod tests {
    use std::path::{Path as P, PathBuf as PB};

    use super::*;
    use crate::ainb::build::LINKED;
    use crate::ainb::{root, Ainb};
    use crate::fight::cards::{Card as CardTpl, Cards};
    use crate::fight::recipe::{class_of, label_of, parse, resolve, Card, Mode, NodeRef, Source, Target, FORMAT};
    use crate::json::Json as J;
    use crate::rsizetable;

    const ENEMY: &str = "Enemy_C_MoblinClub";
    const BASE: &str = "Enemy_Moblin_Club";
    const FIGHT_PATH: &str = "AI/Enemy_Moblin_Club_LandBattle.actionseq.root.ainb";
    const FIGHT_NEW: &str = "AI/Enemy_C_MoblinClub_LandBattle.actionseq.root.ainb";
    const MODULE_PATH: &str = "AI/MoblinClub.action.basicattack.module.ainb";
    const MODULE_NEW: &str = "AI/MoblinClubC_MoblinClub.action.basicattack.module.ainb";
    const SEL: &str = "SelectorRangeAntiChattering";

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn apply(es: &[Entry], r: &Recipe) -> Result<Applied, Fail> {
        super::apply(es, r, &mut game().unwrap())
    }

    fn pack_of(rf: &mut Romfs, name: &str) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(name)).unwrap()).unwrap()
    }

    fn graph_of(es: &[Entry], p: &str) -> Ainb {
        Ainb::parse(&es.iter().find(|e| e.name == p).unwrap().data).unwrap()
    }

    fn nref(a: &Ainb, i: usize) -> NodeRef {
        let l: String = label_of(a, i);
        let (c, g): (&str, &str) = l.split_once(':').unwrap();
        NodeRef { class: c.to_string(), guid: g.to_string() }
    }

    fn card(a: &Ainb, i: usize) -> Card {
        Card::Node(nref(a, i))
    }

    fn recipe(changes: Vec<Change>) -> Recipe {
        Recipe { format: FORMAT, enemy: ENEMY.to_string(), base: BASE.to_string(), changes, enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None }
    }

    fn fight() -> Graph {
        Graph::Fight(FIGHT.to_string())
    }

    fn action() -> Graph {
        Graph::Action(ACTION.to_string())
    }

    fn link(graph: Graph, from: Source, exit: Option<&str>, to: Target) -> Change {
        Change::Link { graph, from, exit: exit.map(str::to_string), to }
    }

    fn feed_of(graph: Graph, node: Card, value: &str, source: Card, source_value: &str) -> Change {
        Change::Feed { graph, node, value: value.to_string(), source, source_value: source_value.to_string() }
    }

    fn outcome(es: &[Entry], r: &Recipe) -> Result<Refusal, String> {
        match apply(es, r) {
            Err(Fail::Refused(x)) => Ok(x),
            Err(Fail::Build(e)) => Err(format!("a build error, not a refusal: {e}")),
            Ok(_) => Err("the recipe was accepted".to_string()),
        }
    }

    fn refused(es: &[Entry], r: &Recipe) -> Refusal {
        outcome(es, r).unwrap_or_else(|e| panic!("{e}"))
    }

    fn fight_in(ap: &Applied) -> Ainb {
        graph_of(&ap.entries, FIGHT_NEW)
    }

    fn module_in(ap: &Applied) -> Ainb {
        graph_of(&ap.entries, MODULE_NEW)
    }

    fn child_of(a: &Ainb, el: usize, name: &str) -> usize {
        a.params[el].group(2).iter().find(|q| a.s(q.b) == name).map(|q| q.a as usize).unwrap()
    }

    fn kid_list(a: &Ainb, el: usize) -> Vec<usize> {
        a.params[el].group(2).iter().map(|q| q.a as usize).collect()
    }

    fn by_value(mut v: Vec<u16>) -> Vec<u16> {
        v.sort();
        v
    }

    fn same_graph(a: &Ainb, b: &Ainb) {
        assert_eq!(a.els, b.els);
        assert_eq!(a.params, b.params);
        assert_eq!(a.props, b.props);
        assert_eq!(a.ins, b.ins);
        assert_eq!(a.outs, b.outs);
        assert_eq!(a.qids, b.qids);
        assert_eq!(verify::reached(a), verify::reached(b));
    }

    struct Lb {
        es: Vec<Entry>,
        a: Ainb,
        sel: usize,
        top: usize,
        seq: usize,
        inside: usize,
        wait: usize,
        set: usize,
    }

    fn lb() -> Option<Lb> {
        let mut rf: Romfs = game()?;
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let a: Ainb = graph_of(&es, FIGHT_PATH);
        let sel: usize = a.find_els(SEL)[0];
        let top: usize = root(&a).unwrap();
        let seq: usize = child_of(&a, sel, "OutsideRange");
        let inside: usize = child_of(&a, sel, "InsideRange");
        let set: usize = a.find_els("ExecuteBlackboardSetF32")[0];
        let wait: usize = kid_list(&a, seq)[1];
        assert_eq!((a.el_type(top), a.el_type(seq), a.el_name(wait)), (3, 2, "ExecuteBSASetActionVerb"));
        Some(Lb { es, a, sel, top, seq, inside, wait, set })
    }

    #[test]
    fn a_relink_moves_one_named_exit_and_leaves_the_rest() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![link(fight(), Source::Card(card(&l.a, l.sel)), Some("InsideRange"), Target::Card(card(&l.a, l.wait)))]);
        let ap: Applied = apply(&l.es, &r).unwrap();
        let b: Ainb = fight_in(&ap);
        assert_eq!(child_of(&b, l.sel, "InsideRange"), l.wait);
        assert_eq!(child_of(&b, l.sel, "OutsideRange"), l.seq);
        assert_eq!(b.els.len(), l.a.els.len());
        assert!(!verify::reached(&b)[l.inside]);
        assert_eq!(b.params[l.sel].plugs.len(), l.a.params[l.sel].plugs.len());
        for i in (0..b.els.len()).filter(|&i| i != l.sel) {
            assert_eq!(b.params[i], l.a.params[i], "element {i}");
        }
        assert!(ap.notes.is_empty());
    }

    #[test]
    fn a_plus_adds_a_last_exit_to_a_row_and_the_unnamed_exits_are_counted_from_zero() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            link(fight(), Source::Card(card(&l.a, l.top)), Some("+"), Target::Card(card(&l.a, l.wait))),
            link(fight(), Source::Card(card(&l.a, l.seq)), Some("#1"), Target::Card(card(&l.a, l.inside))),
            link(fight(), Source::Card(card(&l.a, l.seq)), Some("#0"), Target::Card(card(&l.a, l.set))),
        ]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        let mut want: Vec<usize> = kid_list(&l.a, l.top);
        let got: Vec<usize> = kid_list(&b, l.top);
        want.push(got[got.len() - 1]);
        assert_eq!(got, want);
        assert_eq!(looped(&b, want[want.len() - 1]), l.wait);
        let was: Vec<usize> = kid_list(&l.a, l.seq);
        assert_eq!(kid_list(&b, l.seq), vec![l.set, l.inside]);
        assert_eq!(was.len(), 2);
        assert!(b.params[l.top].group(2).iter().all(|q| b.s(q.b).is_empty()));
    }

    #[test]
    fn linking_to_end_adds_one_do_nothing_step_that_both_exits_share() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            link(fight(), Source::Card(card(&l.a, l.sel)), Some("InsideRange"), Target::End),
            link(fight(), Source::Card(card(&l.a, l.seq)), Some("#0"), Target::End),
        ]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        assert_eq!(b.els.len(), l.a.els.len() + 1);
        let end: usize = b.els.len() - 1;
        assert_eq!(b.el_name(end), "ExecuteGenericDummyAction");
        assert_eq!(child_of(&b, l.sel, "InsideRange"), end);
        assert_eq!(kid_list(&b, l.seq)[0], end);
    }

    #[test]
    fn the_start_can_lead_to_another_card_and_to_end() {
        let Some(l) = lb() else { return };
        let to_sel: Recipe = recipe(vec![link(fight(), Source::Start, None, Target::Card(card(&l.a, l.sel)))]);
        let b: Ainb = fight_in(&apply(&l.es, &to_sel).unwrap());
        assert_eq!(looped(&b, root(&b).unwrap()), l.sel);
        let to_end: Recipe = recipe(vec![link(fight(), Source::Start, None, Target::End)]);
        let c: Ainb = fight_in(&apply(&l.es, &to_end).unwrap());
        let end: usize = looped(&c, root(&c).unwrap());
        assert_eq!((c.el_name(end), end), ("ExecuteGenericDummyAction", l.a.els.len()));
        let twice: Recipe = recipe(vec![link(fight(), Source::Start, None, Target::Card(card(&l.a, l.seq))), link(fight(), Source::Start, None, Target::Card(card(&l.a, l.sel)))]);
        let d: Ainb = fight_in(&apply(&l.es, &twice).unwrap());
        assert_eq!((looped(&d, root(&d).unwrap()), d.els.len()), (l.sel, l.a.els.len() + 1));
    }

    fn looped(a: &Ainb, el: usize) -> usize {
        assert_eq!((a.el_type(el), a.prop_bool(el, "IsLoop"), a.prop_s32(el, "NumLoop"), a.prop_bool(el, "IsUpdateNextInFrame")), (2, Some(true), Some(0), Some(false)), "element {el} is no looping row");
        let kids: Vec<usize> = kid_list(a, el);
        assert_eq!(kids.len(), 1, "element {el}");
        kids[0]
    }

    fn s32_in(a: &Ainb, el: usize, name: &str) -> i32 {
        let x: crate::ainb::Input = a.input(0, a.find_in(el, 0, name).unwrap()).unwrap();
        i32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])
    }

    #[test]
    fn bug_a_wait_in_a_row_led_to_from_the_start_ends_on_its_count_and_the_fight_starts_again_after_the_row() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            add_of(fight(), "w", "wait_frames", vec![("frames", J::Num(180.0)), ("extra_random", J::Num(0.0))]),
            link(fight(), Source::Start, None, Target::Card(card(&l.a, l.seq))),
            link(fight(), Source::Card(card(&l.a, l.seq)), Some("#0"), Target::Card(by_id("w"))),
            link(fight(), Source::Card(card(&l.a, l.seq)), Some("#1"), Target::Card(card(&l.a, l.inside))),
        ]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        assert_eq!(looped(&b, root(&b).unwrap()), l.seq);
        let row: Vec<usize> = kid_list(&b, l.seq);
        assert_eq!((row.len(), row[1]), (2, l.inside));
        let both: usize = row[0];
        assert_eq!((b.el_type(both), b.prop_s32(both, "EndPolicy"), b.prop_s32(both, "ResultPolicy")), (3, Some(0), Some(1)));
        let parts: Vec<usize> = kid_list(&b, both);
        let names: Vec<&str> = parts.iter().map(|&i| b.el_name(i)).collect();
        assert_eq!(names, ["ExecuteGenericCounter", "ExecuteBSASetActionVerb"]);
        let (count, wait): (usize, usize) = (parts[0], parts[1]);
        assert_eq!((b.prop_f32(count, "BaseFrameTime"), b.prop_f32(count, "RandomTimeMax")), (Some(180.0), Some(0.0)));
        assert_eq!((b.prop_s32(count, "ResultBeforeFinish"), b.prop_s32(count, "ResultOnFinish")), (Some(0), Some(2)));
        assert_eq!((s32_in(&b, wait, "ActionVerb"), b.prop_s32(wait, "ResultPolicy"), b.prop_s32(wait, "ActionSlot")), (40, Some(2), Some(0)));
        let seen: Vec<bool> = verify::reached(&b);
        assert!(seen[l.seq] && seen[both] && seen[count] && seen[wait] && seen[l.inside]);
        assert!(crate::ainb::audit(&b).is_empty(), "{:?}", crate::ainb::audit(&b));
    }

    #[test]
    fn bug_a_random_question_led_to_from_the_start_is_entered_by_a_looping_row_and_wired_as_the_games_own() {
        let Some(l) = lb() else { return };
        let donor: Ainb = graph_of(&pack_of(&mut game().unwrap(), "Enemy_Moblin"), "AI/Enemy_Moblin_Patrol_Turn.actionseq.root.ainb");
        let d: usize = donor.find_els("SelectorMathLessOrEqualF32")[0];
        let names = |a: &Ainb, el: usize, k: usize| -> Vec<String> { a.params[el].group(k).iter().map(|p| a.s(p.b).to_string()).collect() };
        assert_eq!((names(&donor, d, 0), names(&donor, d, 2)), (vec!["F32".to_string()], vec!["if_true".to_string(), "if_false".to_string()]));
        for chance in [0.0, 100.0] {
            let r: Recipe = recipe(vec![
                add_of(fight(), "r", "at_random", vec![("chance", J::Num(chance))]),
                link(fight(), Source::Start, None, Target::Card(by_id("r"))),
                link(fight(), Source::Card(by_id("r")), Some("if_true"), Target::Card(card(&l.a, l.inside))),
                link(fight(), Source::Card(by_id("r")), Some("if_false"), Target::Card(card(&l.a, l.wait))),
            ]);
            let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
            let sel: usize = looped(&b, root(&b).unwrap());
            assert_eq!(b.el_name(sel), "SelectorMathLessOrEqualF32");
            assert_eq!((b.prop_bool(sel, "SelectChildOnEnterOnly"), b.prop_bool(sel, "NoChangeWhenChildIsBusy")), (donor.prop_bool(d, "SelectChildOnEnterOnly"), donor.prop_bool(d, "NoChangeWhenChildIsBusy")));
            assert_eq!((names(&b, sel, 0), names(&b, sel, 2)), (names(&donor, d, 0), names(&donor, d, 2)));
            let q: usize = b.params[sel].group(0)[0].a as usize;
            let kids: Vec<usize> = kid_list(&b, sel);
            assert_eq!((b.el_name(q), kids), ("QueryMathRandomF32", vec![l.inside, l.wait]));
            let x: crate::ainb::Input = b.input(2, b.find_in(sel, 2, "F32").unwrap()).unwrap();
            let j: usize = b.slots(q)[2].iter().filter(|o| o.k == 2).position(|o| o.name == "Output").unwrap();
            assert_eq!((x.src, x.plug, x.flags), (q as i16, j as i16, 0));
            assert!(b.out_word(q, 2, j).unwrap() & LINKED != 0);
            assert!(b.queries_listed(sel).contains(&(b.query_pos(q).unwrap() as u16)));
            assert_eq!((f32_in(&b, q, "Min"), f32_in(&b, q, "Max"), f32_in(&b, sel, "F32Base")), (0.0, 100.0, chance as f32));
            assert_eq!(b.prop_bool(q, "OutputOnlyOnEnter"), Some(false));
            assert!(crate::ainb::audit(&b).is_empty(), "{:?}", crate::ainb::audit(&b));
        }
    }

    #[test]
    fn a_remove_takes_one_card_out_of_its_row_and_the_card_stays_in_the_file() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![Change::Remove { graph: fight(), node: card(&l.a, l.set) }]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        let mut want: Vec<usize> = kid_list(&l.a, l.top);
        want.retain(|&k| k != l.set);
        assert_eq!(kid_list(&b, l.top), want);
        assert_eq!(b.els.len(), l.a.els.len());
        assert!(!verify::reached(&b)[l.set]);
    }

    #[test]
    fn bug_a_remove_of_the_one_card_his_fight_runs_beside_a_setter_is_refused_and_a_remove_in_a_row_is_not() {
        let Some(l) = lb() else { return };
        let e: Refusal = refused(&l.es, &recipe(vec![Change::Remove { graph: fight(), node: card(&l.a, l.sel) }]));
        println!("{e}");
        assert_eq!((e.kind, e.text.as_str(), e.change), (Kind::BadRemove, ALONE, Some(0)));
        let alone: Recipe = recipe(vec![Change::Remove { graph: fight(), node: card(&l.a, l.set) }, Change::Remove { graph: fight(), node: card(&l.a, l.sel) }]);
        assert_eq!(refused(&l.es, &alone).change, Some(1));
        let b: Ainb = fight_in(&apply(&l.es, &recipe(vec![Change::Remove { graph: fight(), node: card(&l.a, l.wait) }])).unwrap());
        assert_eq!(kid_list(&b, l.seq).len(), 1);
    }

    #[test]
    fn a_set_fixes_a_value_and_clears_the_parameter_flag_or_the_link_it_read() {
        let Some(l) = lb() else { return };
        let was: crate::ainb::Input = l.a.input(2, l.a.find_in(l.sel, 2, "Range").unwrap()).unwrap();
        assert_eq!(was.flags, 0x8000_0000);
        let dist: crate::ainb::Input = l.a.input(2, l.a.find_in(l.sel, 2, "Distance").unwrap()).unwrap();
        assert!(dist.src >= 0 && !l.a.params[l.sel].group(0).is_empty());
        let r: Recipe = recipe(vec![
            Change::Set { graph: fight(), node: card(&l.a, l.sel), value: "Range".to_string(), to: J::Num(0.1745) },
            Change::Set { graph: fight(), node: card(&l.a, l.sel), value: "Distance".to_string(), to: J::Int(3) },
            Change::Set { graph: fight(), node: card(&l.a, l.sel), value: "NoChangeWhenChildIsBusy".to_string(), to: J::Bool(false) },
        ]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        let rg: crate::ainb::Input = b.input(2, b.find_in(l.sel, 2, "Range").unwrap()).unwrap();
        assert_eq!((rg.src, rg.flags & 0x8000_0000, rg.val), (-1, 0, 0.1745f32.to_le_bytes().to_vec()));
        let ds: crate::ainb::Input = b.input(2, b.find_in(l.sel, 2, "Distance").unwrap()).unwrap();
        assert_eq!((ds.src, ds.flags & 0x8000_0000, ds.val), (-1, 0, 3.0f32.to_le_bytes().to_vec()));
        assert!(b.params[l.sel].group(0).iter().all(|q| b.s(q.b) != "Distance"));
        assert_eq!(by_value(l.a.queries_listed(l.sel)), by_value(l.a.queries_read(l.sel)));
        assert_eq!(by_value(b.queries_listed(l.sel)), by_value(b.queries_read(l.sel)));
        let cut: u16 = l.a.query_pos(dist.src as usize).unwrap() as u16;
        let mut want: Vec<u16> = l.a.queries_listed(l.sel);
        let at: usize = want.iter().position(|&x| x == cut).unwrap();
        want.remove(at);
        assert_eq!(b.queries_listed(l.sel), want);
        assert_eq!(b.queries_listed(l.sel).len() + 1, l.a.queries_listed(l.sel).len());
        assert_eq!(b.prop_bool(l.sel, "NoChangeWhenChildIsBusy"), Some(false));
        assert_eq!(l.a.prop_bool(l.sel, "NoChangeWhenChildIsBusy"), Some(true));
        let verb: Recipe = recipe(vec![Change::Set { graph: fight(), node: card(&l.a, l.wait), value: "ActionVerb".to_string(), to: J::Int(22) }]);
        let c: Ainb = fight_in(&apply(&l.es, &verb).unwrap());
        assert_eq!(c.in_s32(l.wait, "ActionVerb"), Some(22));
    }

    #[test]
    fn a_change_with_no_effect_is_a_note_with_its_reason_and_never_silence() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            link(fight(), Source::Card(card(&l.a, l.sel)), Some("InsideRange"), Target::Card(card(&l.a, l.inside))),
            Change::Set { graph: fight(), node: card(&l.a, l.wait), value: "ActionVerb".to_string(), to: J::Int(40) },
            link(fight(), Source::Start, None, Target::Card(card(&l.a, l.top))),
            Change::Remove { graph: fight(), node: card(&l.a, l.set) },
            Change::Remove { graph: fight(), node: card(&l.a, l.set) },
        ]);
        let ap: Applied = apply(&l.es, &r).unwrap();
        let at: Vec<usize> = ap.notes.iter().map(|n| n.change).collect();
        assert_eq!(at, vec![0, 1, 2, 4]);
        assert!(ap.notes.iter().all(|n| n.text.contains("nothing changed")), "{:?}", ap.notes);
        assert_eq!(kid_list(&fight_in(&ap), l.top).len(), kid_list(&l.a, l.top).len() - 1);
    }

    #[test]
    fn every_refusal_names_its_change_and_its_card() {
        let Some(l) = lb() else { return };
        let sel: Source = Source::Card(card(&l.a, l.sel));
        let tgt = |i: usize| Target::Card(card(&l.a, i));
        let q: usize = l.a.find_els("QueryCalcSubsTwoVecAngleXZ")[0];
        let stray: NodeRef = NodeRef { class: SEL.to_string(), guid: "00000000000000000000000000000000".to_string() };
        let cases: Vec<(&str, Vec<Change>, Kind)> = vec![
            ("no node matches", vec![link(fight(), Source::Card(Card::Node(stray)), Some("InsideRange"), Target::End)], Kind::NoMatch),
            ("no such exit", vec![link(fight(), sel.clone(), Some("Nope"), Target::End)], Kind::NoExit),
            ("no such unnamed exit", vec![link(fight(), Source::Card(card(&l.a, l.seq)), Some("#2"), Target::End)], Kind::NoExit),
            ("plus on a choice", vec![link(fight(), sel.clone(), Some("+"), Target::End)], Kind::BadExit),
            ("a query as a step", vec![link(fight(), sel.clone(), Some("InsideRange"), tgt(q))], Kind::BadTarget),
            ("a remove under a choice", vec![Change::Remove { graph: fight(), node: card(&l.a, l.inside) }], Kind::BadRemove),
            ("a remove of the top", vec![Change::Remove { graph: fight(), node: card(&l.a, l.top) }], Kind::NoParent),
            ("no such value", vec![Change::Set { graph: fight(), node: card(&l.a, l.sel), value: "Nope".to_string(), to: J::Int(1) }], Kind::NoInput),
            ("a text for a number", vec![Change::Set { graph: fight(), node: card(&l.a, l.sel), value: "Range".to_string(), to: J::Str("x".to_string()) }], Kind::BadValue),
            ("a loop", vec![link(fight(), Source::Card(card(&l.a, l.seq)), Some("#0"), tgt(l.top))], Kind::Loop),
            (
                "a row with nothing left",
                vec![Change::Remove { graph: fight(), node: card(&l.a, kid_list(&l.a, l.seq)[0]) }, Change::Remove { graph: fight(), node: card(&l.a, l.wait) }],
                Kind::OpenExit,
            ),
            ("a remove that leaves him nothing to run", vec![Change::Remove { graph: fight(), node: card(&l.a, l.sel) }], Kind::BadRemove),
            ("a feed into a property", vec![feed_of(fight(), card(&l.a, l.sel), "NoChangeWhenChildIsBusy", card(&l.a, q), "SubsAngle")], Kind::NoInput),
            ("a feed from an output the card lacks", vec![feed_of(fight(), card(&l.a, l.sel), "Range", card(&l.a, q), "Nope")], Kind::NoMatch),
            ("a code", vec![Change::Code { routine: "R".to_string(), values: Vec::new() }], Kind::NotBuilt),
            ("a graph not built", vec![link(Graph::Brain(None), Source::Start, None, Target::End)], Kind::Graph),
            (
                "an unknown file",
                vec![Change::Data { file: "EnemyCommonParam".to_string(), path: "A/B".to_string(), mode: Mode::Set, to: Some(J::Int(1)) }],
                Kind::DataFile,
            ),
        ];
        for (what, changes, kind) in cases {
            let n: usize = changes.len();
            let e: Refusal = refused(&l.es, &recipe(changes));
            assert_eq!(e.kind, kind, "{what}: {e}");
            if !matches!(kind, Kind::Loop | Kind::OpenExit) {
                assert_eq!(e.change, Some(n - 1), "{what}: {e}");
            }
            assert!(!e.text.is_empty(), "{what}");
        }
    }

    fn ba() -> Option<(Vec<Entry>, Ainb)> {
        let mut rf: Romfs = game()?;
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let a: Ainb = graph_of(&es, MODULE_PATH);
        Some((es, a))
    }

    fn clip(a: &Ainb, name: &str) -> usize {
        a.find_els(verify::PLAY).into_iter().find(|&i| a.prop_str(i, "ASCommand") == Some(name)).unwrap()
    }

    #[test]
    fn a_card_that_waits_for_a_looping_animation_is_refused_and_the_game_own_clips_pass() {
        let Some((es, a)) = ba() else { return };
        let wait: usize = clip(&a, "Wait");
        assert_eq!(a.prop_bool(wait, "BusyUntilFinish"), Some(false));
        let busy: Recipe = recipe(vec![Change::Set { graph: action(), node: card(&a, wait), value: "BusyUntilFinish".to_string(), to: J::Bool(true) }]);
        assert!(apply(&es, &busy).is_ok());
        let attack: usize = clip(&a, "Attack");
        assert_eq!(a.prop_bool(attack, "BusyUntilFinish"), Some(true));
        for name in LOOPING {
            let run: Recipe = recipe(vec![Change::Set { graph: action(), node: card(&a, attack), value: "ASCommand".to_string(), to: J::Str(name.to_string()) }]);
            let e: Refusal = refused(&es, &run);
            assert_eq!((e.kind, e.change), (Kind::Looping, None), "{name}");
            assert!(e.text.contains(name) && e.card.is_some());
        }
        let fine: Recipe = recipe(vec![
            Change::Set { graph: action(), node: card(&a, wait), value: "BusyUntilFinish".to_string(), to: J::Bool(true) },
            Change::Set { graph: action(), node: card(&a, wait), value: "ASCommand".to_string(), to: J::Str("Shivering".to_string()) },
        ]);
        let b: Ainb = module_in(&apply(&es, &fine).unwrap());
        assert_eq!((b.prop_str(wait, "ASCommand"), b.prop_bool(wait, "BusyUntilFinish")), (Some("Shivering"), Some(true)));
        assert_eq!(a.prop_str(wait, "ASCommand"), Some("Wait"));
    }

    #[test]
    fn a_card_is_taken_out_of_the_swing_and_a_link_in_the_action_is_built_the_same_way() {
        let Some((es, a)) = ba() else { return };
        let prep: usize = a.find_els("ExecuteShooterPrepare")[0];
        let shoot: usize = a.find_els("OneShotShooterShoot")[0];
        let row: usize = a.parent_of(prep).unwrap().0;
        assert_eq!(kid_list(&a, row), vec![prep, shoot]);
        let r: Recipe = recipe(vec![Change::Remove { graph: action(), node: card(&a, prep) }]);
        let ap: Applied = apply(&es, &r).unwrap();
        let b: Ainb = module_in(&ap);
        assert_eq!(kid_list(&b, row), vec![shoot]);
        assert_eq!(b.els.len(), a.els.len());
        let root_new: Ainb = graph_of(&ap.entries, "AI/Enemy_C_MoblinClub.action.root.ainb");
        assert!(root_new.find_els(stem(MODULE_NEW)).len() == 1 && root_new.find_els(stem(MODULE_PATH)).is_empty());
        assert!(crate::custom_enemies::floormaster_mini::files(&root_new).contains(&file(MODULE_NEW)));
        let end: Recipe = recipe(vec![link(action(), Source::Card(card(&a, row)), Some("#0"), Target::End)]);
        let c: Ainb = module_in(&apply(&es, &end).unwrap());
        assert_eq!(c.el_name(kid_list(&c, row)[0]), "ExecuteGenericDummyAction");
    }

    #[test]
    fn an_empty_recipe_gives_graphs_with_the_same_reached_nodes_links_and_values_as_the_games() {
        let Some(l) = lb() else { return };
        let ap: Applied = apply(&l.es, &recipe(Vec::new())).unwrap();
        assert!(ap.notes.is_empty());
        same_graph(&fight_in(&ap), &l.a);
        let ba0: Ainb = graph_of(&l.es, MODULE_PATH);
        same_graph(&module_in(&ap), &ba0);
        let root0: Ainb = graph_of(&l.es, "AI/Enemy_Moblin_Club.action.root.ainb");
        let root1: Ainb = graph_of(&ap.entries, "AI/Enemy_C_MoblinClub.action.root.ainb");
        assert_eq!((root1.els.len(), &root1.params, &root1.ins, &root1.props, &root1.outs), (root0.els.len(), &root0.params, &root0.ins, &root0.props, &root0.outs));
        assert_eq!(verify::reached(&root0), verify::reached(&root1));
        assert_eq!(crate::ainb::title(&fight_in(&ap)), Some(stem(FIGHT_NEW)));
        assert_eq!(crate::ainb::title(&module_in(&ap)), Some(stem(MODULE_NEW)));
        for g in [&l.a, &ba0, &root0, &fight_in(&ap), &module_in(&ap), &root1] {
            check_graph(g, "a game graph").unwrap();
        }
        let game: [String; 4] = data_files(&l.es, BASE);
        let mine: [String; 4] = data_files(&ap.entries, ENEMY);
        for (g, m) in game.iter().zip(&mine) {
            assert!(m.contains(ENEMY) && !game.contains(m), "{m}");
            assert_eq!(bytes(&ap.entries, m), bytes(&l.es, g), "{m}");
        }
        let life: String = refd(&ap.entries, &pk::actor_file(ENEMY), "Components/LifeRef").unwrap();
        let mut y: By = By::parse(&bytes(&ap.entries, &life)).unwrap();
        y.root.set(LIFE, Nd::Str(pk::work(&game[3])));
        assert_eq!(y.root, By::parse(&bytes(&l.es, &refd(&l.es, &pk::actor_file(BASE), "Components/LifeRef").unwrap())).unwrap().root);
        assert!(life.contains(ENEMY), "{life}");
    }

    fn bytes(es: &[Entry], p: &str) -> Vec<u8> {
        es.iter().find(|e| e.name == p).unwrap_or_else(|| panic!("no {p}")).data.clone()
    }

    fn data_files(es: &[Entry], who: &str) -> [String; 4] {
        let actor: String = pk::actor_file(who);
        let at = |from: &str, key: &str| -> String { refd(es, from, key).unwrap_or_else(|e| panic!("{who}: {from} {key}: {e}")) };
        let sched: String = at(&at(&actor, "Components/BSARef"), "SchedulerParamPath");
        [at(&actor, "Components/PerceptionReceiverRef"), at(&actor, "Components/GeneralCounterRef"), at(&sched, SEQ), at(&at(&actor, "Components/LifeRef"), LIFE)]
    }

    fn value_at(es: &[Entry], file: &str, path: &str) -> Nd {
        let y: By = By::parse(&bytes(es, file)).unwrap();
        path.split('/').try_fold(&y.root, |n, s| n.get(s)).unwrap_or_else(|| panic!("{file} has no {path}")).clone()
    }

    const OVERVIEW: [(&str, &str); 6] = [
        (COUNTER, "CounterDefine/Brain_LoseSightOfTarget/Setting/Default/Counter"),
        (SEQ, "InterruptSeqParam/IsInterruptHookshot"),
        (SEQ, "InterruptSeqParam/IsInterruptLightChemical"),
        (SEQ, "InterruptSeqParam/IsInterruptCombust"),
        (SEQ, "InterruptSeqParam/IsInterruptFrozen"),
        (LIFE, "MaxLife"),
    ];

    fn other(v: &Nd) -> J {
        match v {
            Nd::Bool(b) => J::Bool(!b),
            Nd::I32(i) => J::Int(i64::from(*i) + 7),
            Nd::U32(i) => J::Int(i64::from(*i) + 7),
            x => panic!("the game holds {x:?}"),
        }
    }

    #[test]
    fn feat_every_counter_interrupt_and_life_value_of_the_overview_is_written_to_his_own_copy_and_read_through_his_references() {
        let Some(l) = lb() else { return };
        let game: [String; 4] = data_files(&l.es, BASE);
        let at = |f: &str| -> usize { FILES.iter().position(|x| *x == f).unwrap() };
        let changes: Vec<Change> = OVERVIEW.iter().map(|(f, p)| Change::Data { file: f.to_string(), path: p.to_string(), mode: Mode::Set, to: Some(other(&value_at(&l.es, &game[at(f)], p))) }).collect();
        let ap: Applied = apply(&l.es, &recipe(changes)).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let mine: [String; 4] = data_files(&ap.entries, ENEMY);
        let mut want: Vec<By> = game.iter().map(|g| By::parse(&bytes(&l.es, g)).unwrap()).collect();
        for (f, p) in OVERVIEW {
            let was: Nd = value_at(&l.es, &game[at(f)], p);
            let now: Nd = value_at(&ap.entries, &mine[at(f)], p);
            eprintln!("{f} {p}: the game {was:?}, his copy {now:?}");
            assert_ne!(now, was, "{p}");
            assert_eq!(std::mem::discriminant(&now), std::mem::discriminant(&was), "{p}");
            let (walk, last): (&str, &str) = p.rsplit_once('/').unwrap_or(("", p));
            let w: &mut Nd = walk.split('/').filter(|s| !s.is_empty()).fold(&mut want[at(f)].root, |n, s| n.get_mut(s).unwrap());
            w.set(last, now);
        }
        for (i, m) in mine.iter().enumerate() {
            assert_eq!(By::parse(&bytes(&ap.entries, m)).unwrap().root, want[i].root, "{m}");
            assert_eq!(bytes(&ap.entries, &game[i]), bytes(&l.es, &game[i]), "{}", game[i]);
        }
    }

    fn numbers(n: &Nd, at: &str, out: &mut Vec<(String, J)>) {
        match n {
            Nd::Map(kv) => kv.iter().for_each(|(k, v)| numbers(v, &if at.is_empty() { k.clone() } else { format!("{at}/{k}") }, out)),
            Nd::I32(i) => out.push((at.to_string(), J::Int(i64::from(*i)))),
            Nd::U32(i) => out.push((at.to_string(), J::Int(i64::from(*i)))),
            Nd::F32(f) => out.push((at.to_string(), J::Num(f64::from(*f)))),
            _ => {}
        }
    }

    #[test]
    fn feat_every_value_his_base_holds_fits_the_ranges_and_elsewhere_only_a_discover_angle_of_minus_one_does_not() {
        let Some(mut rf) = game() else { return };
        let packs: Vec<String> = rf.list("Pack/Actor").unwrap().into_iter().filter(|p| p.ends_with(".pack.zs") && p.contains("Enemy_")).collect();
        let dirs: [(&str, &str); 3] = [("Component/PerceptionReceiverParam/", SIGHT), ("Component/GeneralCounterRef/", COUNTER), ("Life/LifeParameters/", LIFE)];
        let (mut files, mut vals, mut bad): (usize, usize, Vec<String>) = (0, 0, Vec::new());
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for p in &packs {
            for e in sarc::parse(&rf.read_zs(p).unwrap()).unwrap() {
                let Some((_, f)) = dirs.iter().find(|d| e.name.starts_with(d.0)) else { continue };
                if !seen.insert(e.name.clone()) {
                    continue;
                }
                files += 1;
                let mut out: Vec<(String, J)> = Vec::new();
                numbers(&By::parse(&e.data).unwrap().root, "", &mut out);
                for (path, v) in out {
                    vals += 1;
                    if fit(f, &path, Some(&v)).is_err() {
                        bad.push(format!("{} {path} {v}", e.name));
                    }
                }
            }
        }
        eprintln!("{} enemy packs, {files} files, {vals} numbers, {} outside the ranges", packs.len(), bad.len());
        for b in &bad {
            eprintln!("OUTSIDE {b}");
        }
        assert!(files > 100, "{files}");
        assert!(!bad.iter().any(|b| b.contains(BASE)), "{bad:?}");
        assert!(bad.iter().all(|b| b.ends_with(" SightParam/DiscoverAngle -1.0")), "{bad:?}");
    }

    #[test]
    fn feat_a_value_out_of_range_or_of_the_wrong_kind_is_refused_in_the_same_words_by_the_page_and_the_build() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let d = |f: &str, p: &str, to: J| Change::Data { file: f.to_string(), path: p.to_string(), mode: Mode::Set, to: Some(to) };
        let cases: Vec<(Change, Kind, &str)> = vec![
            (d(LIFE, "MaxLife", J::Int(0)), Kind::BadValue, "MaxLife: MaxLife is a whole number, 1 or more"),
            (d(LIFE, "MaxLife", J::Num(2.5)), Kind::BadValue, "MaxLife: MaxLife is a whole number, 1 or more"),
            (d(COUNTER, OVERVIEW[0].1, J::Int(-1)), Kind::BadValue, "Counter is a whole number, 0 or more"),
            (d(SIGHT, "SightParam/DiscoverAngle", J::Num(360.5)), Kind::BadValue, "DiscoverAngle is a number from 0 to 360"),
            (d(SIGHT, "SightParam/DiscoverAngle", J::Int(-1)), Kind::BadValue, "DiscoverAngle is a number from 0 to 360"),
            (d(SIGHT, "SightParam/DiscoverHorizontalRange", J::Num(-0.5)), Kind::BadValue, "is a number, 0 or more"),
            (d(SIGHT, "SightParam/TrackVerticalRangeMin", J::Num(0.5)), Kind::BadValue, "is a number, 0 or less"),
            (d(SIGHT, "IntuitionParam/Range", J::Int(-3)), Kind::BadValue, "Range is a number, 0 or more"),
            (d(SEQ, OVERVIEW[1].1, J::Int(1)), Kind::DataType, "IsInterruptHookshot is a true or false, the value does not fit it"),
            (d(LIFE, "MaxLife", J::Str("x".to_string())), Kind::DataType, "MaxLife is a whole number, the value does not fit it"),
            (d(COUNTER, OVERVIEW[0].1, J::Bool(true)), Kind::DataType, "Counter is a whole number, the value does not fit it"),
            (d("LifeParam", "MaxLife", J::Int(3)), Kind::DataFile, "PerceptionReceiverParam, GeneralCounterRef, InterruptSeqParam, LifeParameters"),
        ];
        for (c, k, says) in cases {
            let r: Recipe = recipe(vec![c]);
            let page: Refusal = refused(&es, &r);
            let built: String = match stage(&mut rf, &|_| None, &rst, &r) {
                Err(Fail::Refused(x)) => x.to_string(),
                Err(e) => panic!("a build error: {e}"),
                Ok(_) => panic!("built"),
            };
            eprintln!("{k:?}: {page}");
            assert_eq!((page.kind, page.change), (k, Some(0)), "{page}");
            assert!(page.to_string().contains(says), "{page}");
            assert_eq!(page.to_string(), built);
            if k == Kind::BadValue {
                assert_eq!(check(&r).unwrap_err().to_string(), built);
            }
        }
        let fine: Recipe = recipe(vec![d(SIGHT, "SightParam/DiscoverAngle", J::Int(360)), d(LIFE, "MaxLife", J::Int(1)), d(COUNTER, OVERVIEW[0].1, J::Int(0)), d(SIGHT, "SightParam/DiscoverVerticalRangeMin", J::Num(0.0))]);
        check(&fine).unwrap();
        apply(&es, &fine).unwrap();
    }

    fn sight(ap: &Applied) -> Nd {
        let e: &Entry = ap.entries.iter().find(|e| e.name == pk::perception_file(ENEMY)).unwrap();
        By::parse(&e.data).unwrap().root
    }

    #[test]
    fn data_sets_adds_and_removes_a_value_by_path_in_his_own_copy_of_the_file() {
        let Some(l) = lb() else { return };
        let d = |path: &str, mode: Mode, to: Option<J>| Change::Data { file: SIGHT.to_string(), path: path.to_string(), mode, to };
        let r: Recipe = recipe(vec![
            d("SightParam/DiscoverAngle", Mode::Set, Some(J::Int(360))),
            d("SightParam/NewValue", Mode::Add, Some(J::Num(2.5))),
            d("SightParam/DiscoverHorizontalRange", Mode::Remove, None),
            d("SightParam/DiscoverAngle", Mode::Set, Some(J::Int(360))),
        ]);
        let ap: Applied = apply(&l.es, &r).unwrap();
        let after: Nd = sight(&ap);
        let before: Nd = By::parse(&l.es.iter().find(|e| e.name == pk::perception_file(BASE)).unwrap().data).unwrap().root;
        let s: &Nd = after.get("SightParam").unwrap();
        assert_eq!(s.get("DiscoverAngle"), Some(&Nd::F32(360.0)));
        assert_eq!(s.get("NewValue"), Some(&Nd::F32(2.5)));
        assert!(s.get("DiscoverHorizontalRange").is_none());
        let mut want: Nd = before.clone();
        let w: &mut Nd = want.get_mut("SightParam").unwrap();
        w.set("DiscoverAngle", Nd::F32(360.0));
        w.set("NewValue", Nd::F32(2.5));
        w.remove("DiscoverHorizontalRange");
        assert_eq!(after, want);
        assert_eq!(ap.notes.len(), 1);
        assert_eq!(ap.notes[0].change, 3);
        let was: &Entry = l.es.iter().find(|e| e.name == pk::perception_file(BASE)).unwrap();
        assert_eq!(By::parse(&was.data).unwrap().root, before);
    }

    #[test]
    fn a_data_change_that_cannot_be_made_is_refused_with_its_index() {
        let Some(l) = lb() else { return };
        let d = |path: &str, mode: Mode, to: Option<J>| Change::Data { file: SIGHT.to_string(), path: path.to_string(), mode, to };
        let cases: Vec<(Change, Kind)> = vec![
            (d("SightParam/Nope", Mode::Set, Some(J::Int(1))), Kind::DataPath),
            (d("Nope/DiscoverAngle", Mode::Set, Some(J::Int(1))), Kind::DataPath),
            (d("SightParam/DiscoverAngle/X", Mode::Set, Some(J::Int(1))), Kind::DataPath),
            (d("SightParam/DiscoverAngle", Mode::Add, Some(J::Int(1))), Kind::DataPath),
            (d("SightParam/Nope", Mode::Remove, None), Kind::DataPath),
            (d("SightParam/DiscoverAngle", Mode::Set, Some(J::Str("x".to_string()))), Kind::DataType),
            (d("SightParam", Mode::Set, Some(J::Int(1))), Kind::DataType),
            (d("SightParam/New", Mode::Add, Some(J::Arr(Vec::new()))), Kind::DataType),
        ];
        for (c, k) in cases {
            let e: Refusal = refused(&l.es, &recipe(vec![c]));
            assert_eq!((e.kind, e.change), (k, Some(0)), "{e}");
        }
    }

    #[test]
    fn the_games_own_entries_stay_byte_equal_and_a_test_mod_with_a_relinked_fight_loads() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let a: Ainb = graph_of(&es, FIGHT_PATH);
        let sel: usize = a.find_els(SEL)[0];
        let wait: usize = kid_list(&a, child_of(&a, sel, "OutsideRange"))[1];
        let r: Recipe = recipe(vec![
            link(fight(), Source::Card(card(&a, sel)), Some("InsideRange"), Target::Card(card(&a, wait))),
            Change::Data { file: SIGHT.to_string(), path: "SightParam/DiscoverAngle".to_string(), mode: Mode::Set, to: Some(J::Int(360)) },
            Change::Data { file: COUNTER.to_string(), path: OVERVIEW[0].1.to_string(), mode: Mode::Set, to: Some(J::Int(90)) },
            Change::Data { file: SEQ.to_string(), path: OVERVIEW[4].1.to_string(), mode: Mode::Set, to: Some(J::Bool(true)) },
            Change::Data { file: LIFE.to_string(), path: "MaxLife".to_string(), mode: Mode::Set, to: Some(J::Int(4)) },
        ]);
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let (m, notes): (Made, Vec<Note>) = stage(&mut rf, &|_| None, &rst, &r).unwrap();
        assert!(notes.is_empty());
        assert!(m.grown.is_empty(), "{:?}", m.grown);
        assert!(!m.outs.iter().any(|o| o.path == pk::pack_of(BASE)));
        let out: &crate::staging::Out = m.outs.iter().find(|o| o.path == pk::pack_of(ENEMY)).unwrap();
        let after: Vec<Entry> = sarc::parse(&rf.zs.decompress(&out.z).unwrap()).unwrap();
        assert_eq!(after.len(), es.len() + 12);
        for b in &es {
            assert_eq!(after.iter().find(|e| e.name == b.name).unwrap().data, b.data, "{} changed", b.name);
        }
        let mut audited: usize = 0;
        for e in after.iter().filter(|e| e.name.ends_with(".ainb")) {
            let g: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(crate::ainb::audit(&g).is_empty(), "{}", e.name);
            assert_eq!(g.write().unwrap(), e.data, "{}", e.name);
            audited += 1;
        }
        assert_eq!(audited, es.iter().filter(|e| e.name.ends_with(".ainb")).count() + 3);
        let ap: Applied = apply(&es, &r).unwrap();
        for p in &ap.own {
            assert!(m.sizes.iter().any(|(k, _)| k == p), "no size for {p}");
        }
        assert!(m.sizes.iter().any(|(k, _)| *k == pk::pack_of(ENEMY)));
        assert!(pk::sized(&mut rf, &mut rst, &m).unwrap() >= m.sizes.len());
        let load: PB = match std::env::var_os("OOTRR_T04_MOD") {
            Some(p) => PB::from(p),
            None => P::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fight_t04_mod"),
        };
        let pack: Pack = Pack::create_for(&load, "0100F2C0115B6000", "ace-t04", crate::modpack::Host::Longshot).unwrap();
        let _ = std::fs::remove_dir_all(pack.root.join("romfs"));
        let mut rst2: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
        let n: usize = write(&mut rf, &pack, &mut rst2, &r).unwrap();
        assert_eq!(n, m.outs.len());
        pack.write_romfs(rsizetable::TABLE_PATH, &rst2.unwrap().to_zs().unwrap()).unwrap();
        let romfs: PB = pack.root.join("romfs");
        assert!(romfs.join(pk::pack_of(ENEMY)).is_file());
        assert!(!romfs.join(pk::pack_of(BASE)).exists());
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none());
        eprintln!("test mod written to {}", pack.root.display());
    }

    #[test]
    fn both_moblin_graphs_resolve_node_by_node_and_the_game_class_names_fit_the_recipe() {
        let Some(l) = lb() else { return };
        let mut seen: usize = 0;
        let mut composites: usize = 0;
        for p in [FIGHT_PATH, MODULE_PATH, "AI/Enemy_Moblin_Club.action.root.ainb"] {
            let a: Ainb = graph_of(&l.es, p);
            for i in 0..a.els.len() {
                let c: String = class_of(&a, i);
                assert!(!c.is_empty() && c.split('.').all(|s| !s.is_empty() && s.chars().all(|x| x.is_ascii_alphanumeric() || x == '_')), "{p} {i} {c:?}");
                assert!(!c.starts_with("Type"), "{p} {i}: no class name for type {}", a.el_type(i));
                composites += usize::from(a.el_type(i) != 0);
                let n: NodeRef = nref(&a, i);
                let rec: Recipe = parse(&format!(
                    r#"{{"format": 1, "enemy": "{ENEMY}", "base": "{BASE}", "changes": [{{"op": "remove", "in": "fight:LandBattle", "node": {{"class": "{}", "guid": "{}"}}}}]}}"#,
                    n.class, n.guid
                ))
                .unwrap();
                assert!(matches!(&rec.changes[0], Change::Remove { node: Card::Node(x), .. } if *x == n));
                match resolve(&a, &n) {
                    Ok(j) => assert_eq!(j, i, "{p}"),
                    Err(e) => panic!("{p} element {i} {}: {e}", label_of(&a, i)),
                }
                seen += 1;
            }
            check_graph(&a, p).unwrap();
        }
        assert!(composites > 30, "{composites}");
        eprintln!("resolved {seen} nodes of the 3 Moblin graphs, {composites} of them rows or choices");
    }

    #[test]
    fn the_moblin_graphs_hold_no_input_that_is_read_from_several_places_at_once() {
        let Some(l) = lb() else { return };
        let mut seen: usize = 0;
        let mut multi: Vec<String> = Vec::new();
        for p in [FIGHT_PATH, MODULE_PATH] {
            let a: Ainb = graph_of(&l.es, p);
            for i in 0..a.els.len() {
                for k in 0..5 {
                    for g in a.input_ids(i, k) {
                        seen += 1;
                        if a.input(k, g).is_some_and(|x| x.src <= -100) {
                            multi.push(format!("{p} {} {}", label_of(&a, i), a.s(a.input(k, g).unwrap().name)));
                        }
                    }
                }
            }
        }
        eprintln!("inputs of the fight and the swing read: {seen}; read from several places: {multi:?}");
        assert!(seen > 100);
        assert!(multi.is_empty(), "{multi:?}");
    }

    #[test]
    fn the_checks_pass_on_every_enemy_graph_of_the_game_and_no_exit_name_can_clash_with_the_unnamed_forms() {
        let Some(mut rf) = game() else { return };
        let mut packs: Vec<String> = rf.list("Pack/Actor").unwrap().into_iter().filter(|p| p.contains("/Enemy_") && p.ends_with(".pack.zs")).collect();
        packs.push("Pack/AI.Global.Product.111.pack.zs".to_string());
        packs.sort();
        let (mut graphs, mut nodes, mut parse_fail, mut dup, mut odd_class, mut odd_exit): (usize, usize, usize, usize, usize, usize) = (0, 0, 0, 0, 0, 0);
        let mut trips: Vec<String> = Vec::new();
        let mut odd_samples: Vec<String> = Vec::new();
        let mut exit_samples: Vec<String> = Vec::new();
        let mut exit_kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut odd_files: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let mut q_samples: Vec<String> = Vec::new();
        let mut q_kinds: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let (mut clash, mut q_diff, mut q_order): (usize, usize, usize) = (0, 0, 0);
        let mut busy: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for p in &packs {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(p).unwrap()).unwrap();
            for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
                let Ok(a) = Ainb::parse(&e.data) else {
                    parse_fail += 1;
                    continue;
                };
                graphs += 1;
                nodes += a.els.len();
                if let Err(x) = check_graph(&a, &e.name) {
                    trips.push(format!("{p} {}: {}", e.name, x));
                }
                for i in 0..a.els.len() {
                    let c: String = class_of(&a, i);
                    if c.is_empty() || c.starts_with("Type") || !c.split('.').all(|s| !s.is_empty() && s.chars().all(|x| x.is_ascii_alphanumeric() || x == '_')) {
                        odd_class += 1;
                        *odd_files.entry(format!("class {}", c.split(':').next().unwrap_or(""))).or_insert(0) += 1;
                        if odd_samples.len() < 8 {
                            odd_samples.push(format!("class {c:?} in {}", e.name));
                        }
                    }
                    for q in a.params[i].group(2) {
                        let n: &str = a.s(q.b);
                        if n.chars().any(|x| !(x.is_ascii_alphanumeric() || x == '_')) {
                            odd_exit += 1;
                            if n.starts_with('#') || n == "+" {
                                clash += 1;
                            }
                            *exit_kinds.entry(n.chars().map(|x| if x.is_ascii_digit() { '9' } else { x }).collect::<String>()).or_insert(0) += 1;
                            if exit_samples.len() < 12 || e.name.contains("Moblin_Club") || e.name.contains("MoblinClub") {
                                exit_samples.push(format!("exit {n:?} on {} in {}", label_of(&a, i), e.name));
                            }
                        }
                    }
                    if let Err(x) = resolve(&a, &nref(&a, i)) {
                        dup += 1;
                        *odd_files.entry(format!("dup {}", e.name)).or_insert(0) += 1;
                        if odd_samples.len() < 24 {
                            odd_samples.push(format!("not addressable {} in {}: {x}", label_of(&a, i), e.name));
                        }
                    }
                    let (ls, rd): (Vec<u16>, Vec<u16>) = (a.queries_listed(i), a.queries_read(i));
                    if ls != rd {
                        q_order += 1;
                    }
                    if by_value(ls.clone()) != by_value(rd.clone()) {
                        q_diff += 1;
                        let kind: &str = if rd.iter().all(|x| ls.contains(x)) { "listed more" } else if ls.iter().all(|x| rd.contains(x)) { "listed fewer" } else { "mixed" };
                        *q_kinds.entry(format!("{kind}, type {}", a.el_type(i))).or_insert(0) += 1;
                        if q_samples.len() < 12 {
                            q_samples.push(format!("queries {kind}: {} in {} listed {ls:?} read {rd:?} plugs {:?}", label_of(&a, i), e.name, a.params[i].group(0).iter().map(|q| q.a as i32).collect::<Vec<i32>>()));
                        }
                    }
                    if a.el_type(i) == 0 && a.el_name(i) == verify::PLAY && a.prop_bool(i, "BusyUntilFinish") == Some(true) {
                        *busy.entry(a.prop_str(i, "ASCommand").unwrap_or("").to_string()).or_insert(0) += 1;
                    }
                }
            }
        }
        eprintln!("swept {} packs, {graphs} graphs, {nodes} nodes: {parse_fail} unparsed, {} checks tripped, {odd_class} odd class names, {odd_exit} exit names with other characters, {dup} nodes not addressable", packs.len(), trips.len());
        eprintln!("nodes whose listed queries differ from the queries their inputs read: {q_diff} (the same queries listed in the game's own order, not the order of the inputs: {q_order}); exit names that start with # or are +: {clash}");
        eprintln!("busy ExecuteStopAndPlayAS by clip: {busy:?}");
        eprintln!("query differences by kind: {q_kinds:?}");
        eprintln!("exit names with other characters, digits shown as 9: {exit_kinds:?}");
        eprintln!("odd classes and not addressable nodes by name: {odd_files:?}");
        for t in trips.iter().take(15).chain(odd_samples.iter()).chain(exit_samples.iter()).chain(q_samples.iter()) {
            eprintln!("SAMPLE {t}");
        }
        assert!(trips.is_empty(), "{} graphs tripped a check, first: {:?}", trips.len(), &trips[..trips.len().min(5)]);
        assert_eq!(clash, 0);
        assert_eq!(q_diff, 0);
    }

    fn add_of(graph: Graph, id: &str, card: &str, values: Vec<(&str, J)>) -> Change {
        Change::Add { graph, id: id.to_string(), card: card.to_string(), values: values.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
    }

    fn by_id(id: &str) -> Card {
        Card::Added(id.to_string())
    }

    fn swing_row(a: &Ainb) -> usize {
        let row: usize = a.parent_of(a.find_els("ExecuteShooterPrepare")[0]).unwrap().0;
        assert!([2, 3].contains(&a.el_type(row)));
        row
    }

    fn added_and_linked(card: &str) {
        let Some(l) = lb() else { return };
        let cards: Cards = Cards::load().unwrap();
        let c: &CardTpl = cards.card(card).unwrap();
        let swing: bool = c.kind == crate::fight::cards::Kind::Modifier;
        let (path, what, g): (&str, &str, Graph) = if swing { (MODULE_PATH, "action:BasicAttack", action()) } else { (FIGHT_PATH, "fight:LandBattle", fight()) };
        let before: Ainb = graph_of(&l.es, path);
        let mut changes: Vec<Change> = vec![add_of(g.clone(), "new", card, Vec::new())];
        if swing {
            changes.push(link(g.clone(), Source::Card(Card::Node(nref(&before, swing_row(&before)))), Some("+"), Target::Card(by_id("new"))));
        } else {
            changes.push(link(g.clone(), Source::Card(Card::Node(nref(&before, l.sel))), Some("InsideRange"), Target::Card(by_id("new"))));
            for (x, to) in c.exits.iter().zip([l.inside, l.seq]) {
                changes.push(link(g.clone(), Source::Card(by_id("new")), Some(x.name.as_str()), Target::Card(Card::Node(nref(&before, to)))));
            }
        }
        let mut kit: Kit = add::kit(&mut game().unwrap(), BASE, &l.es, &[card]).unwrap();
        kit.asb.extend_from_slice(b"\0Run\0Walk\0");
        let items: Vec<(usize, &Change)> = changes.iter().enumerate().collect();
        let (data, notes, adds): (Vec<u8>, Vec<Note>, Adds) = graph::patch(&find(&l.es, path).unwrap().data, "t", what, &items, Some(&kit)).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let after: Ainb = Ainb::parse(&data).unwrap();
        let (kept, lost): (usize, Vec<String>) = reads_kept(&after, &kit, c, &adds.cards[0]);
        assert!(lost.is_empty(), "{card}: inputs the game's copy reads from elsewhere are constants: {lost:?}");
        assert!(crate::ainb::audit(&after).is_empty(), "{card}: {:?}", crate::ainb::audit(&after));
        assert_eq!(after.write().unwrap(), data, "{card}: the graph does not read back the same");
        check_graph(&after, card).unwrap();
        let reuse: usize = c.nodes.iter().filter(|n| n.shared && n.action_root_row.is_none() && (0..before.els.len()).filter(|&e| class_of(&before, e) == n.class).count() == 1).count();
        let own: usize = c.nodes.iter().filter(|n| n.action_root_row.is_none()).count() - reuse + usize::from(!c.exits.is_empty());
        assert_eq!(after.els.len(), before.els.len() + own, "{card}");
        let first: usize = if swing { *kid_list(&after, swing_row(&before)).last().unwrap() } else { child_of(&after, l.sel, "InsideRange") };
        assert!(first >= before.els.len() && verify::reached(&after)[first], "{card}");
        let new: Vec<String> = (before.els.len()..after.els.len()).map(|i| class_of(&after, i)).collect();
        for n in c.nodes.iter().filter(|n| n.action_root_row.is_none() && !n.shared) {
            assert!(new.contains(&n.class), "{card}: no new {}", n.class);
        }
        if !c.exits.is_empty() {
            assert_eq!((child_of(&after, first, &c.exits[0].name), child_of(&after, first, &c.exits[1].name)), (l.inside, l.seq), "{card}");
        }
        eprintln!("{card}: {own} nodes added in {what}, {reuse} shared with the game's own, {kept} inputs read from elsewhere in the game's copy stay read");
    }

    #[test]
    fn feat_an_input_the_games_copy_reads_from_elsewhere_left_unlinked_by_a_card_is_an_error_naming_card_node_and_input() {
        let Some(l) = lb() else { return };
        let mut kit: Kit = add::kit(&mut game().unwrap(), BASE, &l.es, &["close"]).unwrap();
        for c in kit.cards.cards.iter_mut().filter(|c| c.id == "close") {
            c.links.retain(|x| x.from != "self");
        }
        let ch: Change = add_of(fight(), "new", "close", Vec::new());
        let e: String = match graph::patch(&find(&l.es, FIGHT_PATH).unwrap().data, "t", "fight:LandBattle", &[(0, &ch)], Some(&kit)) {
            Err(Fail::Build(e)) => e.to_string(),
            Err(f) => panic!("refused, not an error: {f}"),
            Ok(_) => panic!("built with StartPosition unlinked"),
        };
        eprintln!("{e}");
        assert!(e.contains("card close node dist") && e.contains("StartPosition"), "{e}");
    }

    fn reads_kept(after: &Ainb, kit: &Kit, c: &CardTpl, p: &Put) -> (usize, Vec<String>) {
        let mut kept: usize = 0;
        let mut lost: Vec<String> = Vec::new();
        for (id, &el) in p.els.iter().filter(|(_, el)| p.made.contains(el)) {
            let n: &crate::fight::cards::Node = c.node(id).unwrap();
            let (d, e): (&Ainb, usize) = add::donor(kit, c, n).unwrap();
            let built: [Vec<crate::ainb::build::Slot>; 3] = after.slots(el);
            for x in d.slots(e)[1].iter().filter(|x| add::reads(x)) {
                let given: bool = n.inputs.iter().any(|v| v.0 == x.name) || c.fields.iter().any(|f| &f.node == id && f.name == x.name);
                let linked: bool = built[1].iter().any(|y| y.name == x.name && y.src != -1);
                if linked || given {
                    kept += 1;
                } else {
                    lost.push(format!("{id} {}", x.name));
                }
            }
        }
        (kept, lost)
    }

    #[test]
    fn feat_turn_to_link_adds_into_the_fight() {
        added_and_linked("turn_to_link");
    }

    #[test]
    fn feat_run_to_link_adds_into_the_fight_for_an_enemy_with_a_run_clip() {
        added_and_linked("run_to_link");
    }

    #[test]
    fn feat_walk_to_link_adds_into_the_fight_for_an_enemy_with_a_walk_clip() {
        added_and_linked("walk_to_link");
    }

    #[test]
    fn feat_stand_still_adds_into_the_fight() {
        added_and_linked("stand_still");
    }

    #[test]
    fn feat_look_around_adds_into_the_fight() {
        added_and_linked("look_around");
    }

    #[test]
    fn feat_n_way_at_random_chains_selectors_and_audits() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            add_of(fight(), "r3", "at_random", vec![("weights", J::from("34,33,33"))]),
            link(fight(), Source::Start, None, Target::Card(by_id("r3"))),
            link(fight(), Source::Card(by_id("r3")), Some("o0"), Target::Card(card(&l.a, l.inside))),
            link(fight(), Source::Card(by_id("r3")), Some("o1"), Target::Card(card(&l.a, l.wait))),
            link(fight(), Source::Card(by_id("r3")), Some("o2"), Target::End),
        ]);
        let ap: Applied = apply(&l.es, &r).unwrap();
        let b: Ainb = fight_in(&ap);
        let sel0: usize = looped(&b, root(&b).unwrap());
        assert_eq!(b.el_name(sel0), "SelectorMathLessOrEqualF32");
        assert_eq!(f32_in(&b, sel0, "F32Base"), 34.0);
        let sel1: usize = child_of(&b, sel0, "if_false");
        assert_eq!(b.el_name(sel1), "SelectorMathLessOrEqualF32");
        assert_eq!(f32_in(&b, sel1, "F32Base"), 33.0);
        assert_eq!(child_of(&b, sel0, "if_true"), l.inside);
        assert_eq!(child_of(&b, sel1, "if_true"), l.wait);
        assert!(crate::ainb::audit(&b).is_empty(), "{:?}", crate::ainb::audit(&b));
        assert_eq!(ap.fight_adds.cards[0].weights, vec![34, 33, 33]);
    }

    #[test]
    fn feat_stand_still_and_look_around_duration_wraps_in_simultaneous_counter() {
        let Some(l) = lb() else { return };
        for (cid, verb) in [("stand_still", 40), ("look_around", 73)] {
            let r: Recipe = recipe(vec![
                add_of(fight(), "act", cid, vec![("duration", J::Num(90.0))]),
                link(fight(), Source::Start, None, Target::Card(by_id("act"))),
            ]);
            let ap: Applied = apply(&l.es, &r).unwrap();
            let b: Ainb = fight_in(&ap);
            let both: usize = looped(&b, root(&b).unwrap());
            assert_eq!((b.el_type(both), b.prop_s32(both, "ResultPolicy")), (3, Some(1)), "{cid}");
            let parts: Vec<usize> = kid_list(&b, both);
            assert_eq!((b.el_name(parts[0]), b.el_name(parts[1])), ("ExecuteGenericCounter", "ExecuteBSASetActionVerb"), "{cid}");
            assert_eq!((b.prop_f32(parts[0], "BaseFrameTime"), s32_in(&b, parts[1], "ActionVerb")), (Some(90.0), verb), "{cid}");
            assert!(crate::ainb::audit(&b).is_empty(), "{cid}: {:?}", crate::ainb::audit(&b));
        }
    }

    #[test]
    fn feat_wait_adds_into_the_fight() {
        added_and_linked("wait_frames");
    }

    #[test]
    fn feat_turn_while_adds_into_the_swing() {
        added_and_linked("turn_while");
    }

    #[test]
    fn feat_in_front_adds_into_the_fight_with_both_exits_linked() {
        added_and_linked("in_front");
    }

    #[test]
    fn feat_close_adds_into_the_fight_with_both_exits_linked() {
        added_and_linked("close");
    }

    #[test]
    fn feat_at_random_adds_into_the_fight_with_both_exits_linked() {
        added_and_linked("at_random");
    }

    #[test]
    fn feat_shockwave_follows_his_facing_adds_into_the_swing() {
        added_and_linked("face_home");
    }

    #[test]
    fn feat_every_card_template_has_a_test_that_adds_it() {
        let names: Vec<String> = Cards::load().unwrap().cards.into_iter().map(|c| c.id).collect();
        assert_eq!(
            names,
            [
                "turn_to_link",
                "run_to_link",
                "walk_to_link",
                "stand_still",
                "look_around",
                "wait_frames",
                "turn_while",
                "in_front",
                "close",
                "near_home",
                "at_random",
                "face_home",
                "is_brain_verb",
                "is_action_attr",
                "wall_hit",
                "set_bb_bool",
                "set_bb_f32",
                "play_anim",
                "emit_fx",
                "wait_counter",
                "spawn_held_minion",
                "shoot_aimed_projectile",
            ]
        );
    }

    fn f32_in(a: &Ainb, el: usize, name: &str) -> f32 {
        let x: crate::ainb::Input = a.input(2, a.find_in(el, 2, name).unwrap()).unwrap();
        f32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]])
    }

    #[test]
    fn feat_an_added_card_is_linked_to_linked_from_set_and_removed_by_its_id() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![
            add_of(fight(), "q", "in_front", vec![("angle", J::Num(0.5))]),
            link(fight(), Source::Card(card(&l.a, l.sel)), Some("InsideRange"), Target::Card(by_id("q"))),
            link(fight(), Source::Card(by_id("q")), Some("InsideRange"), Target::Card(card(&l.a, l.inside))),
            link(fight(), Source::Card(by_id("q")), Some("OutsideRange"), Target::End),
            Change::Set { graph: fight(), node: by_id("q"), value: "angle".to_string(), to: J::Num(0.3) },
        ]);
        let b: Ainb = fight_in(&apply(&l.es, &r).unwrap());
        let q: usize = child_of(&b, l.sel, "InsideRange");
        assert_eq!(class_of(&b, q), SEL);
        assert_eq!(child_of(&b, q, "InsideRange"), l.inside);
        assert_eq!(b.el_name(child_of(&b, q, "OutsideRange")), "ExecuteGenericDummyAction");
        assert_eq!(f32_in(&b, q, "Range"), 0.3);
        let (es, a): (Vec<Entry>, Ainb) = ba().unwrap();
        let row: usize = swing_row(&a);
        let t: Recipe = recipe(vec![
            add_of(action(), "t", "turn_while", vec![("from", J::Int(10)), ("lerp", J::Num(0.2))]),
            link(action(), Source::Card(card(&a, row)), Some("+"), Target::Card(by_id("t"))),
        ]);
        let m: Ainb = module_in(&apply(&es, &t).unwrap());
        let sw: usize = *kid_list(&m, row).last().unwrap();
        assert_eq!((m.el_type(sw), kid_list(&m, row).len()), (7, kid_list(&a, row).len() + 1));
        let rot: usize = m.find_els("QueryPhysicsCctCalcDirRotateToTarget").into_iter().find(|&i| i >= a.els.len()).unwrap();
        assert_eq!((f32_in(&m, rot, "RotateBaseLerpRate"), f32_in(&m, rot, "RotateAngularSpeed")), (0.2, 2.0));
        let les: Vec<usize> = m.find_els("QueryMathLessOrEqualF32").into_iter().filter(|&i| i >= a.els.len()).collect();
        let mut consts: Vec<(String, f32)> = Vec::new();
        for &i in &les {
            for n in ["F32", "F32Base"] {
                if m.input(2, m.find_in(i, 2, n).unwrap()).unwrap().src == -1 {
                    consts.push((n.to_string(), f32_in(&m, i, n)));
                }
            }
        }
        assert_eq!(consts, [("F32".to_string(), 10.0), ("F32Base".to_string(), 48.0)]);
        let mut gone: Vec<Change> = t.changes.clone();
        gone.push(Change::Remove { graph: action(), node: by_id("t") });
        let n: Ainb = module_in(&apply(&es, &recipe(gone)).unwrap());
        assert_eq!(kid_list(&n, row), kid_list(&a, row));
        assert_eq!(n.els.len(), m.els.len());
        assert!(!verify::reached(&n)[sw]);
    }

    #[test]
    fn feat_two_cards_from_one_template_get_their_own_nodes_and_the_same_guids_on_every_build() {
        let Some(l) = lb() else { return };
        let r: Recipe = recipe(vec![add_of(fight(), "r1", "at_random", Vec::new()), add_of(fight(), "r2", "at_random", Vec::new())]);
        let one: Applied = apply(&l.es, &r).unwrap();
        let two: Applied = apply(&l.es, &r).unwrap();
        let (b, c): (Ainb, Ainb) = (fight_in(&one), fight_in(&two));
        assert_eq!(b.write().unwrap(), c.write().unwrap());
        let sels: Vec<String> = b.find_els("SelectorMathLessOrEqualF32").into_iter().filter(|&i| i >= l.a.els.len()).map(|i| label_of(&b, i)).collect();
        assert_eq!(sels.len(), 2);
        assert_ne!(sels[0], sels[1]);
        assert_eq!(b.els.len(), l.a.els.len() + 5);
    }

    #[test]
    fn feat_each_add_refusal_names_its_change_and_its_card() {
        let Some(l) = lb() else { return };
        let into = |id: &str| link(fight(), Source::Card(card(&l.a, l.sel)), Some("InsideRange"), Target::Card(by_id(id)));
        let cases: Vec<(&str, Vec<Change>, Kind, &str)> = vec![
            ("an unknown value", vec![add_of(fight(), "q", "in_front", vec![("nope", J::Int(1))])], Kind::NoInput, "nope"),
            ("a wrong type", vec![add_of(fight(), "q", "in_front", vec![("angle", J::Str("x".to_string()))])], Kind::BadValue, "angle"),
            ("a value kept in the action root", vec![add_of(fight(), "q", "turn_to_link", vec![("lerp", J::Num(0.3))])], Kind::ActionRoot, "action root"),
            ("a clip he lacks, Run", vec![add_of(fight(), "q", "run_to_link", Vec::new())], Kind::NoClip, "Run"),
            ("a clip he lacks, Walk", vec![add_of(fight(), "q", "walk_to_link", Vec::new())], Kind::NoClip, "Walk"),
            (
                "a set by id of a value kept in the action root",
                vec![add_of(fight(), "q", "turn_to_link", Vec::new()), Change::Set { graph: fight(), node: by_id("q"), value: "speed".to_string(), to: J::Num(1.0) }],
                Kind::ActionRoot,
                "action root",
            ),
            ("an unknown card", vec![add_of(fight(), "q", "nope", Vec::new())], Kind::NoCard, "nope"),
            ("a link from an exit the card lacks", vec![add_of(fight(), "q", "close", Vec::new()), link(fight(), Source::Card(by_id("q")), Some("+"), Target::End)], Kind::NoExit, "InsideRange"),
        ];
        let mut bad: Vec<String> = Vec::new();
        for (what, changes, kind, word) in cases {
            let n: usize = changes.len();
            match outcome(&l.es, &recipe(changes)) {
                Ok(e) if (e.kind, e.change, e.card.as_deref()) == (kind, Some(n - 1), Some("q")) && e.text.contains(word) => {}
                x => bad.push(format!("{what}: {x:?}")),
            }
        }
        match outcome(&l.es, &recipe(vec![add_of(fight(), "q", "in_front", Vec::new()), into("q")])) {
            Ok(o) if (o.kind, o.card.as_deref(), o.exit.as_deref()) == (Kind::OpenExit, Some("q"), Some("InsideRange")) => {}
            x => bad.push(format!("an exit that leads nowhere: {x:?}")),
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let unlinked: Applied = apply(&l.es, &recipe(vec![add_of(fight(), "q", "in_front", Vec::new())])).unwrap();
        assert!(!verify::reached(&fight_in(&unlinked))[l.a.els.len()]);
    }

    #[test]
    fn feat_a_test_mod_with_three_added_cards_loads() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let a: Ainb = graph_of(&es, FIGHT_PATH);
        let m: Ainb = graph_of(&es, MODULE_PATH);
        let sel: usize = a.find_els(SEL)[0];
        let inside: usize = child_of(&a, sel, "InsideRange");
        let r: Recipe = recipe(vec![
            add_of(fight(), "front", "in_front", vec![("angle", J::Num(0.5))]),
            add_of(fight(), "turn", "turn_to_link", Vec::new()),
            add_of(action(), "spin", "turn_while", Vec::new()),
            link(fight(), Source::Card(card(&a, sel)), Some("InsideRange"), Target::Card(by_id("front"))),
            link(fight(), Source::Card(by_id("front")), Some("InsideRange"), Target::Card(card(&a, inside))),
            link(fight(), Source::Card(by_id("front")), Some("OutsideRange"), Target::Card(by_id("turn"))),
            link(action(), Source::Card(card(&m, swing_row(&m))), Some("+"), Target::Card(by_id("spin"))),
        ]);
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let (made, notes): (Made, Vec<Note>) = stage(&mut rf, &|_| None, &rst, &r).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert!(pk::sized(&mut rf, &mut rst, &made).unwrap() >= made.sizes.len());
        let load: PB = P::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fight_t06_mod");
        let pack: Pack = Pack::create_for(&load, "0100F2C0115B6000", "ace-t06", crate::modpack::Host::Longshot).unwrap();
        let _ = std::fs::remove_dir_all(pack.root.join("romfs"));
        let mut rst2: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
        assert_eq!(write(&mut rf, &pack, &mut rst2, &r).unwrap(), made.outs.len());
        pack.write_romfs(rsizetable::TABLE_PATH, &rst2.unwrap().to_zs().unwrap()).unwrap();
        let romfs: PB = pack.root.join("romfs");
        let out: Vec<Entry> = sarc::parse(&rf.zs.decompress(&std::fs::read(romfs.join(pk::pack_of(ENEMY))).unwrap()).unwrap()).unwrap();
        let (f, s): (Ainb, Ainb) = (graph_of(&out, FIGHT_NEW), graph_of(&out, MODULE_NEW));
        assert!(f.els.len() > a.els.len() && s.els.len() > m.els.len());
        for g in [&f, &s] {
            assert!(crate::ainb::audit(g).is_empty());
        }
        assert!(crate::flow_extra::analyzed::worked(&mut rf, &romfs).unwrap().is_none());
        eprintln!("test mod with three added cards written to {}", pack.root.display());
    }

    fn fed(a: &Ainb, el: usize, k: usize, name: &str) -> crate::ainb::Input {
        a.input(k, a.find_in(el, k, name).unwrap()).unwrap()
    }

    #[test]
    fn feat_a_feed_makes_a_value_read_another_cards_output_and_marks_that_output_read() {
        let Some(l) = lb() else { return };
        let q: usize = l.a.find_els("QueryCalcSubsTwoVecAngleXZ")[0];
        assert_eq!(fed(&l.a, l.sel, 2, "Range").src, -1);
        let ap: Applied = apply(&l.es, &recipe(vec![feed_of(fight(), card(&l.a, l.sel), "Range", card(&l.a, q), "SubsAngle")])).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let b: Ainb = fight_in(&ap);
        let j: usize = b.slots(q)[2].iter().filter(|o| o.k == 2).position(|o| o.name == "SubsAngle").unwrap();
        let x: crate::ainb::Input = fed(&b, l.sel, 2, "Range");
        let again: Applied = apply(&l.es, &recipe(vec![feed_of(fight(), card(&l.a, l.sel), "Distance", card(&l.a, q), "SubsAngle")])).unwrap();
        let checks: Vec<(&str, bool)> = vec![
            ("Range reads SubsAngle", (x.src, x.plug, x.flags) == (q as i16, j as i16, 0)),
            ("SubsAngle has its read bit", b.out_word(q, 2, j).unwrap() & LINKED != 0),
            ("the listed questions are the ones read", by_value(b.queries_listed(l.sel)) == by_value(b.queries_read(l.sel))),
            ("the question is listed", b.queries_listed(l.sel).contains(&(b.query_pos(q).unwrap() as u16))),
            ("one read plug", b.params[l.sel].group(0).iter().filter(|p| p.a as usize == q && b.s(p.b) == "Range").count() == 1),
            ("the audit is clean", crate::ainb::audit(&b).is_empty()),
            ("the checks pass", check_graph(&b, "fed").is_ok()),
            ("a feed that is there already is a note", again.notes.len() == 1 && again.notes[0].text.contains("already reads")),
        ];
        let bad: Vec<&str> = checks.iter().filter(|c| !c.1).map(|c| c.0).collect();
        assert!(bad.is_empty(), "{bad:?}");
        same_graph(&fight_in(&again), &l.a);
    }

    fn first_pair(a: &Ainb, ok: impl Fn(usize, usize, &crate::ainb::build::Slot, &crate::ainb::build::Slot) -> bool) -> Option<(usize, String, usize, String)> {
        for s in 0..a.els.len() {
            for o in a.slots(s)[2].iter().filter(|o| o.k < 5 && a.slots(s)[2].iter().filter(|p| p.name == o.name).count() == 1) {
                for r in 0..a.els.len() {
                    if let Some(x) = a.slots(r)[1].iter().find(|x| x.src > -100 && ok(s, r, o, x)) {
                        return Some((r, x.name.to_string(), s, o.name.to_string()));
                    }
                }
            }
        }
        None
    }

    #[test]
    fn feat_a_feed_from_an_output_of_another_type_or_one_the_game_cannot_work_out_there_is_refused() {
        let Some(l) = lb() else { return };
        let (es, m): (Vec<Entry>, Ainb) = ba().unwrap();
        let q = |a: &Ainb, i: usize| a.role(i) & crate::ainb::build::QUERY != 0;
        let direct = |a: &Ainb, from: usize, to: usize| a.slots(from)[1].iter().any(|x| usize::try_from(x.src).ok() == Some(to));
        let feeds = |a: &Ainb, g: &Graph, ps: &[(usize, String, usize, String)]| -> Vec<Change> { ps.iter().map(|(r, n, s, o)| feed_of(g.clone(), card(a, *r), n, card(a, *s), o)).collect() };
        let pair = |a: &Ainb, ok: &dyn Fn(usize, usize, &crate::ainb::build::Slot, &crate::ainb::build::Slot) -> bool| first_pair(a, ok).into_iter().collect::<Vec<(usize, String, usize, String)>>();
        let looped = |a: &Ainb| -> Vec<(usize, String, usize, String)> {
            for x in (0..a.els.len()).filter(|&x| q(a, x)) {
                if let Some(one) = first_pair(a, |s, r, o, i| r == x && s != x && q(a, s) && o.k == i.k && !direct(a, x, s) && !direct(a, s, x)) {
                    let y: usize = one.2;
                    if let Some(two) = first_pair(a, |s, r, o, i| r == y && s == x && o.k == i.k) {
                        return vec![one, two];
                    }
                }
            }
            Vec::new()
        };
        let cases: Vec<(&str, Graph, &Ainb, &Vec<Entry>, Vec<(usize, String, usize, String)>, Kind)> = vec![
            ("another type", fight(), &l.a, &l.es, pair(&l.a, &|s, r, o, x| q(&l.a, s) && r == l.sel && x.name == "Range" && o.k != x.k), Kind::BadValue),
            ("a step", action(), &m, &es, pair(&m, &|s, r, o, x| !q(&m, s) && s != r && o.k == x.k), Kind::BadSource),
            ("itself", fight(), &l.a, &l.es, pair(&l.a, &|s, r, o, x| q(&l.a, s) && s == r && o.k == x.k), Kind::BadSource),
            ("two feeds that read each other", action(), &m, &es, looped(&m), Kind::BadSource),
        ];
        let mut bad: Vec<String> = Vec::new();
        for (what, g, a, es, ps, kind) in cases {
            let Some((r, _, s, _)) = ps.last().cloned() else {
                bad.push(format!("{what}: no such pair in this graph"));
                continue;
            };
            match outcome(es, &recipe(feeds(a, &g, &ps))) {
                Ok(e) if (e.kind, e.change, e.card.clone()) == (kind, Some(ps.len() - 1), Some(label_of(a, r))) => eprintln!("{what}: {} -> {}: {e}", label_of(a, s), label_of(a, r)),
                x => bad.push(format!("{what}: {x:?}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn feat_a_feed_from_an_added_card_names_an_output_that_occurs_once_among_its_nodes() {
        let Some((es, a)) = ba() else { return };
        let sw: usize = (0..a.els.len()).find(|&i| a.el_type(i) == 7 && a.find_in(i, 1, "Input").and_then(|g| a.input(1, g)).is_some_and(|x| x.src >= 0)).unwrap();
        let r = |out: &str| recipe(vec![add_of(action(), "t", "turn_while", Vec::new()), feed_of(action(), card(&a, sw), "Input", by_id("t"), out)]);
        let m: Ainb = module_in(&apply(&es, &r("Result")).unwrap());
        let src: i16 = fed(&m, sw, 1, "Input").src;
        let mut bad: Vec<String> = Vec::new();
        if !(src as usize >= a.els.len() && src >= 0 && m.el_name(src as usize) == "QueryLogicalConjunction") {
            bad.push(format!("Input reads element {src}, not the added card's QueryLogicalConjunction"));
        }
        for (out, k) in [("Bool", Kind::ManyMatch), ("Nope", Kind::NoMatch)] {
            match outcome(&es, &r(out)) {
                Ok(e) if (e.kind, e.change) == (k, Some(1)) => {}
                x => bad.push(format!("{out}: {x:?}")),
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn feat_dinolfos_stages_and_accepts_run_and_walk_to_link() {
        let Some(mut rf) = game() else { return };
        let base: &str = "Enemy_Dinolfos";
        let enemy: &str = "Enemy_C_Dinolfos";
        let es: Vec<Entry> = pack_of(&mut rf, base);
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let base_r: Recipe = Recipe { format: FORMAT, enemy: enemy.to_string(), base: base.to_string(), changes: Vec::new(), enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None };
        let (m, notes): (Made, Vec<Note>) = stage(&mut rf, &|_: &str| None, &rst, &base_r).unwrap();
        assert!(notes.is_empty());
        assert!(m.outs.iter().any(|o| o.path == pk::pack_of(enemy)));
        for card_id in ["run_to_link", "walk_to_link", "stand_still"] {
            let r: Recipe = Recipe {
                format: FORMAT,
                enemy: enemy.to_string(),
                base: base.to_string(),
                changes: vec![
                    add_of(fight(), "go", card_id, Vec::new()),
                    link(fight(), Source::Start, None, Target::Card(by_id("go"))),
                ],
                enhanced: Vec::new(),
                multiplayer: Vec::new(),
                inherit_base_layers: true,
                layout: None,
            };
            let ap: Applied = apply(&es, &r).unwrap();
            let f: Ainb = graph_of(&ap.entries, &format!("AI/{enemy}_LandBattle.actionseq.root.ainb"));
            rb::sound(&f, format_args!("{card_id}: "), "; ").unwrap();
            let (st, _): (Made, Vec<Note>) = stage(&mut rf, &|_: &str| None, &rst, &r).unwrap();
            assert!(st.outs.iter().any(|o| o.path == pk::pack_of(enemy)), "{card_id}");
        }
        for (enemy, base) in [("Enemy_C_TorchSlug", "Enemy_TorchSlug"), ("Enemy_C_ShellBlade", "Enemy_ShellBlade")] {
            let r: Recipe = Recipe { format: FORMAT, enemy: enemy.to_string(), base: base.to_string(), changes: Vec::new(), enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None };
            let (st, n): (Made, Vec<Note>) = stage(&mut rf, &|_: &str| None, &rst, &r).unwrap();
            assert!(n.is_empty() && st.outs.iter().any(|o| o.path == pk::pack_of(enemy)), "{enemy}");
        }
    }

    fn recipe_v2(enemy: &str, base: &str, changes: Vec<Change>) -> Recipe {
        Recipe { format: FORMAT_V2, enemy: enemy.to_string(), base: base.to_string(), changes, enhanced: Vec::new(), multiplayer: Vec::new(), inherit_base_layers: true, layout: None }
    }

    #[test]
    fn feat_apply_succeeds_on_non_bsa_bases_beamos_and_dodongo() {
        let Some(mut rf) = game() else { return };
        for (enemy, base) in [
            ("Enemy_C_BeamosTest", "Enemy_Beamos"),
            ("Enemy_C_DodongoTest", "Enemy_Dodongo"),
            ("Enemy_C_GossipTest", "Obj_GossipStone_A_01"),
        ] {
            let es: Vec<Entry> = pack_of(&mut rf, base);
            let r: Recipe = recipe_v2(enemy, base, Vec::new());
            let ap: Applied = super::apply(&es, &r, &mut rf).unwrap();
            assert!(ap.notes.is_empty(), "{base}: {:?}", ap.notes);
            assert!(ap.entries.iter().any(|e| e.name == pk::actor_file(enemy)), "{base}");
            for p in &ap.own {
                assert!(ap.entries.iter().any(|e| e.name == *p), "{base}: missing {p}");
                if p.ends_with(".ainb") {
                    let g: Ainb = graph_of(&ap.entries, p);
                    assert!(crate::ainb::audit(&g).is_empty(), "{base} {p}");
                }
            }
        }
    }

    #[test]
    fn feat_blackboard_edits_default_and_refuses_instance_param() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let r: Recipe = recipe_v2(
            ENEMY,
            BASE,
            vec![
                Change::Blackboard { graph: Graph::Brain(Some("wait".to_string())), key: "IsNoHomeMoive".to_string(), to: J::Bool(false) },
                Change::Blackboard { graph: Graph::Brain(Some("wait".to_string())), key: "BrainVerb".to_string(), to: J::Int(16) },
            ],
        );
        let ap: Applied = super::apply(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let wait_new: String = ap.own.iter().find(|p| p.ends_with(".brain.wait.module.ainb")).unwrap().clone();
        let brain_new: String = ap.own.iter().find(|p| p.ends_with(".brain.root.ainb")).unwrap().clone();
        let a: Ainb = graph_of(&ap.entries, &wait_new);
        assert!(crate::ainb::audit(&a).is_empty());
        let br: Ainb = graph_of(&ap.entries, &brain_new);
        assert!(crate::ainb::audit(&br).is_empty());
        assert!(files(&br).contains(&file(&wait_new)));
        let bsa_path: String = refd(&ap.entries, &pk::actor_file(ENEMY), "Components/BSARef").unwrap();
        let bsa: By = By::parse(&bytes(&ap.entries, &bsa_path)).unwrap();
        assert!(bsa.root.get("BrainAinPath").and_then(Nd::as_str).unwrap().ends_with(&format!("/{}.ain", stem(&brain_new))));
        let inst_keys: BS<String> = instance_param_keys(&es, BASE);
        let inst_key: String = inst_keys.iter().next().expect("Enemy_Moblin_Club has IsInstanceParam keys").clone();
        let bad: Recipe = recipe_v2(
            ENEMY,
            BASE,
            vec![Change::Blackboard { graph: Graph::Brain(Some("wait".to_string())), key: inst_key, to: J::Bool(true) }],
        );
        let e: Refusal = match super::apply(&es, &bad, &mut rf) {
            Err(Fail::Refused(x)) => x,
            other => panic!("expected refusal, got {other:?}"),
        };
        assert_eq!((e.kind, e.change), (Kind::BadValue, Some(0)));
        assert!(e.text.contains("IsInstanceParam"), "{}", e.text);
    }

    #[test]
    fn feat_action_root_edits_run_speed_mps_with_audit_clean() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let r: Recipe = recipe_v2(
            ENEMY,
            BASE,
            vec![Change::ActionRoot { row: "Run".to_string(), prop: "SpeedMps".to_string(), to: J::Num(6.5) }],
        );
        let ap: Applied = super::apply(&es, &r, &mut rf).unwrap();
        assert!(ap.notes.is_empty(), "{:?}", ap.notes);
        let root_new: String = format!("AI/{ENEMY}.action.root.ainb");
        let a: Ainb = graph_of(&ap.entries, &root_new);
        assert!(crate::ainb::audit(&a).is_empty());
        let el: usize = a.cmd_root("Run").unwrap();
        assert_eq!(a.prop_f32(el, "SpeedMps"), Some(6.5));
        let orig: Ainb = graph_of(&es, &format!("AI/{BASE}.action.root.ainb"));
        assert_ne!(orig.prop_f32(orig.cmd_root("Run").unwrap(), "SpeedMps"), Some(6.5));
    }

    #[test]
    fn feat_expanded_data_edits_enemy_common_and_damage_rates_hash() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let dmg_old: String = refd(&es, &refd(&es, &pk::actor_file(BASE), "Components/LifeRef").unwrap(), "DamageParameters").unwrap();
        let dmg_by: By = By::parse(&bytes(&es, &dmg_old)).unwrap();
        let Nd::Hash(rates) = dmg_by.root.get("ExternalDamageParameters").unwrap().get("DamageRates").unwrap() else {
            panic!("DamageRates is not a Hash map");
        };
        let (first_hash, first_val): (u32, f32) = rates
            .iter()
            .find_map(|(k, v)| match v {
                Nd::F32(f) => Some((*k, *f)),
                _ => None,
            })
            .unwrap();
        let hex_key: String = format!("0x{first_hash:08x}");
        let new_rate: f32 = first_val + 1.25;
        let r: Recipe = recipe_v2(
            ENEMY,
            BASE,
            vec![
                Change::Data {
                    file: ENEMY_COMMON.to_string(),
                    path: "IsReturnToHomePosition".to_string(),
                    mode: Mode::Set,
                    to: Some(J::Bool(false)),
                },
                Change::Data {
                    file: DAMAGE_RATES.to_string(),
                    path: format!("ExternalDamageParameters/DamageRates/{hex_key}"),
                    mode: Mode::Set,
                    to: Some(J::Num(f64::from(new_rate))),
                },
            ],
        );
        let ap: Applied = super::apply(&es, &r, &mut rf).unwrap();
        let gpt_new: String = refd(&ap.entries, &pk::actor_file(ENEMY), "Components/GameParameterTableRef").unwrap();
        let ec_new: String = refd(&ap.entries, &gpt_new, "Components/EnemyCommonParam").unwrap();
        assert!(ec_new.contains(ENEMY), "{ec_new}");
        let ec_by: By = By::parse(&bytes(&ap.entries, &ec_new)).unwrap();
        assert_eq!(ec_by.root.get("IsReturnToHomePosition"), Some(&Nd::Bool(false)));
        let life_new: String = refd(&ap.entries, &pk::actor_file(ENEMY), "Components/LifeRef").unwrap();
        let dmg_new: String = refd(&ap.entries, &life_new, "DamageParameters").unwrap();
        assert!(dmg_new.contains(ENEMY), "{dmg_new}");
        let dmg_after: By = By::parse(&bytes(&ap.entries, &dmg_new)).unwrap();
        let Nd::Hash(after_rates) = dmg_after.root.get("ExternalDamageParameters").unwrap().get("DamageRates").unwrap() else {
            panic!("DamageRates after is not a Hash map");
        };
        assert_eq!(after_rates.iter().find(|(k, _)| *k == first_hash).map(|(_, v)| v), Some(&Nd::F32(new_rate)));
    }

    #[test]
    fn bug_named_preserves_suffixes_and_shared_stems_to_prevent_duplicate_entries() {
        let wait: String = named("Game/BSA/ActionSeqContainer/Enemy_Moblin_Club_Wait.game__bsa__ActionSeqContainer.bgyml", BASE, ENEMY);
        let battle: String = named("Game/BSA/ActionSeqContainer/Enemy_Moblin_Club_LandBattle.game__bsa__ActionSeqContainer.bgyml", BASE, ENEMY);
        assert_ne!(wait, battle);
        assert_eq!(wait, format!("Game/BSA/ActionSeqContainer/{ENEMY}_Wait.game__bsa__ActionSeqContainer.bgyml"));
        assert_eq!(battle, format!("Game/BSA/ActionSeqContainer/{ENEMY}_LandBattle.game__bsa__ActionSeqContainer.bgyml"));
        let single: String = named("Component/PerceptionReceiverParam/Enemy_Moblin_Club.game__component__PerceptionReceiverParam.bgyml", BASE, ENEMY);
        assert_eq!(single, format!("Component/PerceptionReceiverParam/{ENEMY}.game__component__PerceptionReceiverParam.bgyml"));
        let bb1: String = named("Component/Blackboard/BlackboardParamTable/Enemy_Common.engine__component__BlackboardParamTable.bgyml", BASE, ENEMY);
        let bb2: String = named("Component/Blackboard/BlackboardParamTable/Enemy_Moblin_Common.engine__component__BlackboardParamTable.bgyml", BASE, ENEMY);
        assert_ne!(bb1, bb2);
        assert!(bb1.contains(ENEMY) && bb2.contains(ENEMY));
    }

    #[test]
    fn feat_pass3b_move_editor_cards_apply_audit_and_render_cleanly() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, BASE);
        let asb: Vec<u8> = rf.read_zs(&format!("AS/{BASE}.root.asb.zs")).unwrap();
        let cards: crate::fight::cards::Cards = crate::fight::cards::Cards::load().unwrap();
        let names: crate::fight::cards::Names = crate::fight::cards::Names::load().unwrap();
        let new_cards: [(&str, Vec<(&str, J)>); 11] = [
            ("face_home", vec![]),
            ("is_brain_verb", vec![("brain_verb", J::Int(12))]),
            ("is_action_attr", vec![("attribute", J::Int(3))]),
            ("wall_hit", vec![("wall_angle", J::Num(65.0))]),
            ("set_bb_bool", vec![("key", J::from("IsTurn")), ("value", J::Bool(false))]),
            ("set_bb_f32", vec![("key", J::from("MoveRadius")), ("value", J::Num(3.5))]),
            ("play_anim", vec![("clip", J::from("Wait")), ("play_rate", J::Num(1.25))]),
            ("emit_fx", vec![("xlink_key", J::from("Dig"))]),
            ("wait_counter", vec![("frames", J::Num(45.0)), ("extra_random", J::Num(10.0))]),
            ("spawn_held_minion", vec![("hold_key", J::from("Egg")), ("wake_key", J::from("Egg")), ("index", J::Int(1))]),
            ("shoot_aimed_projectile", vec![("bone", J::from("Eyeball")), ("projectile", J::from("Beam")), ("shoot_projectile", J::from("Beam"))]),
        ];
        for (card_id, vals) in &new_cards {
            let values: Vec<(String, J)> = vals.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
            let r: Recipe = recipe_v2(
                ENEMY,
                BASE,
                vec![Change::Add {
                    graph: Graph::Fight(FIGHT.to_string()),
                    id: "c1".to_string(),
                    card: (*card_id).to_string(),
                    values,
                }],
            );
            let ap: Applied = super::apply(&es, &r, &mut rf).unwrap_or_else(|e| panic!("card {card_id} failed apply: {e}"));
            let fight_new: String = format!("AI/{ENEMY}_{FIGHT}.actionseq.root.ainb");
            let a: Ainb = graph_of(&ap.entries, &fight_new);
            let errs: Vec<String> = crate::ainb::audit(&a);
            assert!(errs.is_empty(), "card {card_id} audit errors: {errs:?}");
            let v: J = crate::fight::view::view(
                &crate::fight::view::Inputs {
                    pack: &es,
                    asb: Some(&asb),
                    recipe: &r,
                    cards: &cards,
                    names: &names,
                },
                &mut rf,
            );
            assert_eq!(v.get("refusal"), Some(&J::Null), "card {card_id} view refusal: {:?}", v.get("refusal"));
            let lv: &J = v.get("levels").and_then(J::as_arr).unwrap().iter().find(|x| x.get("id").and_then(J::as_str) == Some("fight")).unwrap();
            let rendered: &J = lv.get("cards").and_then(J::as_arr).unwrap().iter().find(|x| x.get("id").and_then(J::as_str) == Some("c1")).unwrap_or_else(|| panic!("card {card_id} not rendered in fight view"));
            assert_eq!(rendered.get("card").and_then(J::as_str), Some(*card_id));
            let tpl: &crate::fight::cards::Card = cards.card(card_id).unwrap();
            let ex_len: usize = rendered.get("exits").and_then(J::as_arr).map_or(0, |xs| xs.len());
            if tpl.kind == crate::fight::cards::Kind::Question {
                assert_eq!(ex_len, 2, "question card {card_id} exits");
            }
            let fd_len: usize = rendered.get("fields").and_then(J::as_arr).map_or(0, |xs| xs.len());
            assert_eq!(fd_len, tpl.fields.len(), "card {card_id} rendered fields count");
        }
        let gohma_es: Vec<Entry> = pack_of(&mut rf, "Enemy_DungeonBoss_Gohma");
        let gohma_r: Recipe = recipe_v2(
            "Enemy_C_GohmaCardTest",
            "Enemy_DungeonBoss_Gohma",
            vec![
                Change::Add {
                    graph: Graph::Utility,
                    id: "g_verb".to_string(),
                    card: "is_brain_verb".to_string(),
                    values: vec![("brain_verb".to_string(), J::Int(12))],
                },
                Change::Add {
                    graph: Graph::Utility,
                    id: "g_shoot".to_string(),
                    card: "shoot_aimed_projectile".to_string(),
                    values: vec![
                        ("bone".to_string(), J::from("Eyeball")),
                        ("projectile".to_string(), J::from("Beam")),
                        ("shoot_projectile".to_string(), J::from("Beam")),
                    ],
                },
            ],
        );
        let gohma_ap: Applied = super::apply(&gohma_es, &gohma_r, &mut rf).unwrap();
        let util_new: String = "AI/Enemy_C_GohmaCardTest.utility.root.ainb".to_string();
        let util_a: Ainb = graph_of(&gohma_ap.entries, &util_new);
        let util_errs: Vec<String> = crate::ainb::audit(&util_a);
        assert!(util_errs.is_empty(), "Gohma utility audit errors: {util_errs:?}");
    }

    #[test]
    fn feat_apply_writes_discovered_gpt_component_and_refuses_unknown() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack_of(&mut rf, "Enemy_Dodongo");
        assert!(State::has_gpt_comp(&es, "Enemy_Dodongo", "DodongoParam"));
        assert!(!State::has_gpt_comp(&es, "Enemy_Dodongo", "NoSuchParam"));
        let actor: String = pk::actor_file("Enemy_Dodongo");
        let gpt: String = refd_opt(&es, &actor, &format!("Components/{GPT_REF}")).unwrap();
        let dodongo_path: String = refd_opt(&es, &gpt, "Components/DodongoParam").unwrap();
        let raw_dodongo: &Entry = es.iter().find(|e| e.name == dodongo_path).unwrap();
        let by: By = By::parse(&raw_dodongo.data).unwrap();
        let Nd::Map(ref entries) = by.root else { panic!("DodongoParam root is not Map") };
        let (key, next_val): (String, J) = entries
            .iter()
            .find_map(|(k, v)| match v {
                Nd::F32(f) => Some((k.clone(), J::Num(f64::from(*f) + 1.5))),
                Nd::I32(n) => Some((k.clone(), J::Int(i64::from(*n) + 1))),
                Nd::Bool(b) => Some((k.clone(), J::Bool(!*b))),
                _ => None,
            })
            .expect("DodongoParam has at least one scalar key");
        let r_ok: Recipe = recipe_v2(
            "Enemy_C_DodongoDiscoveredTest",
            "Enemy_Dodongo",
            vec![Change::Data {
                file: "DodongoParam".to_string(),
                path: key.clone(),
                mode: crate::fight::recipe::Mode::Set,
                to: Some(next_val.clone()),
            }],
        );
        let ap: Applied = super::apply(&es, &r_ok, &mut rf).unwrap();
        let new_actor: String = pk::actor_file("Enemy_C_DodongoDiscoveredTest");
        let new_gpt: String = refd_opt(&ap.entries, &new_actor, &format!("Components/{GPT_REF}")).unwrap();
        let new_dodongo_path: String = refd_opt(&ap.entries, &new_gpt, "Components/DodongoParam").unwrap();
        let new_entry: &Entry = ap.entries.iter().find(|e| e.name == new_dodongo_path).unwrap();
        let new_by: By = By::parse(&new_entry.data).unwrap();
        let got: &Nd = new_by.root.get(&key).unwrap();
        match (&next_val, got) {
            (J::Num(want), Nd::F32(v)) => assert!((f64::from(*v) - *want).abs() < 1e-3),
            (J::Int(want), Nd::I32(v)) => assert_eq!(i64::from(*v), *want),
            (J::Bool(want), Nd::Bool(v)) => assert_eq!(*v, *want),
            other => panic!("unexpected value pair: {other:?}"),
        }
        let r_bad: Recipe = recipe_v2(
            "Enemy_C_DodongoDiscoveredTest",
            "Enemy_Dodongo",
            vec![Change::Data {
                file: "NoSuchParam".to_string(),
                path: "Foo".to_string(),
                mode: crate::fight::recipe::Mode::Set,
                to: Some(J::Int(1)),
            }],
        );
        match super::apply(&es, &r_bad, &mut rf) {
            Err(Fail::Refused(rf_err)) => assert_eq!(rf_err.kind, Kind::DataFile),
            other => panic!("expected DataFile refusal, got {other:?}"),
        }
    }

    fn cmd_names(a: &Ainb) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut off: usize = 0;
        while off + 24 <= a.cmds.len() {
            let s_off: u32 = u32::from_le_bytes([a.cmds[off], a.cmds[off + 1], a.cmds[off + 2], a.cmds[off + 3]]);
            out.push(a.s(s_off).to_string());
            off += 24;
        }
        out
    }

    fn bb_keys(a: &Ainb) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if a.bb.len() < BB_HEAD {
            return out;
        }
        let mut total: usize = 0;
        for t in 0..BB_TYPES {
            total += u16::from_le_bytes([a.bb[t * 8], a.bb[t * 8 + 1]]) as usize;
        }
        for i in 0..total {
            let at: usize = BB_HEAD + i * 8;
            if at + 8 > a.bb.len() {
                break;
            }
            let w: u32 = u32::from_le_bytes([a.bb[at], a.bb[at + 1], a.bb[at + 2], a.bb[at + 3]]);
            out.push(a.s(w & 0x3f_ffff).to_string());
        }
        out
    }

    fn assert_in_place_pack_clean(rf: &mut Romfs, base_es: &[Entry], made: &pk::Made, enemy: &str) {
        let pack_path: String = pk::pack_of(enemy);
        let out: &crate::staging::Out = made.outs.iter().find(|o| o.path == pack_path).unwrap_or_else(|| panic!("missing {pack_path}"));
        let raw: Vec<u8> = rf.zs.decompress(&out.z).unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let mut names: BS<&str> = BS::new();
        for e in &es {
            assert!(names.insert(e.name.as_str()), "{enemy}: duplicate SARC entry {}", e.name);
        }
        let actor_path: String = pk::actor_file(enemy);
        let orig_ap: By = By::parse(&base_es.iter().find(|e| e.name == actor_path).unwrap().data).unwrap();
        let new_ap: By = By::parse(&es.iter().find(|e| e.name == actor_path).unwrap().data).unwrap();
        assert_eq!(new_ap.root.get("$parent"), orig_ap.root.get("$parent"), "{enemy}: $parent changed");
        let self_parent: String = pk::work(&actor_path);
        assert_ne!(new_ap.root.get("$parent").and_then(Nd::as_str), Some(self_parent.as_str()), "{enemy}: self-inheriting $parent");
        let mut private_count: usize = 0;
        for e in &es {
            if !base_es.iter().any(|b| b.name == e.name) {
                assert!(e.name.contains(IN_PLACE_SUFFIX), "{enemy}: new entry {} lacks {IN_PLACE_SUFFIX}", e.name);
                private_count += 1;
                if e.name.ends_with(".ainb") {
                    let a: Ainb = Ainb::parse(&e.data).unwrap();
                    let errs: Vec<String> = crate::ainb::audit(&a);
                    assert!(errs.is_empty(), "{enemy}: {} audit errors: {errs:?}", e.name);
                }
            }
        }
        assert!(private_count > 0, "{enemy}: expected at least one private {IN_PLACE_SUFFIX} file");
        let info_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let info_by: By = By::parse(&rf.zs.decompress(&info_out.z).unwrap()).unwrap();
        let info_hits: usize = info_by.root.as_arr().unwrap().iter().filter(|r| crate::pickup_pack::rows::id(r) == Some(enemy)).count();
        assert_eq!(info_hits, 1, "{enemy}: ActorInfo row count");
        let game_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::GAME_ACTOR_INFO).unwrap();
        let game_by: By = By::parse(&rf.zs.decompress(&game_out.z).unwrap()).unwrap();
        let game_hits: usize = game_by.root.as_arr().unwrap().iter().filter(|r| crate::pickup_pack::rows::id(r) == Some(enemy)).count();
        assert_eq!(game_hits, 1, "{enemy}: GameActorInfo row count");
    }

    #[test]
    fn feat_in_place_vanilla_edits_and_bongo_snapshot() {
        let Some(mut rf) = game() else { return };
        let mut rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };

        let gohma_es: Vec<Entry> = pack_of(&mut rf, "Enemy_DungeonBoss_Gohma");
        let gohma_r: Recipe = recipe_v2(
            "Enemy_DungeonBoss_Gohma",
            "Enemy_DungeonBoss_Gohma",
            vec![
                Change::Behavior {
                    id: "shooter".to_string(),
                    card: "attach_shooter_projectile".to_string(),
                    values: vec![
                        ("donor_actor".to_string(), J::from("Enemy_Beamos")),
                        ("donor_projectile".to_string(), J::from("BeamosBeam")),
                        ("projectile_name".to_string(), J::from("BeamosBeam_Ootrr_Gohma")),
                        ("range".to_string(), J::Num(50.0)),
                        ("radius_scale".to_string(), J::Num(1.0)),
                        ("power_rate".to_string(), J::Num(1.0)),
                        ("damage".to_string(), J::Int(8)),
                    ],
                },
                Change::Behavior {
                    id: "claw".to_string(),
                    card: "gohma_claw_windup".to_string(),
                    values: vec![("windup".to_string(), J::Num(45.0))],
                },
                Change::Behavior {
                    id: "eye".to_string(),
                    card: "gohma_eye_beam".to_string(),
                    values: vec![("charge".to_string(), J::Num(24.0)), ("burst".to_string(), J::Num(72.0))],
                },
            ],
        );
        let gohma_orig_heap: i32 = crate::pickup_pack::rows::own_heap(&pk::Tables::load(&mut rf, &none).unwrap().info, "Enemy_DungeonBoss_Gohma").unwrap();
        let (gohma_made, _): (pk::Made, Vec<Note>) = stage(&mut rf, &none, &rst, &gohma_r).unwrap();
        assert_in_place_pack_clean(&mut rf, &gohma_es, &gohma_made, "Enemy_DungeonBoss_Gohma");
        let gohma_info_out: &crate::staging::Out = gohma_made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let gohma_info: By = By::parse(&rf.zs.decompress(&gohma_info_out.z).unwrap()).unwrap();
        let gohma_new_heap: i32 = crate::pickup_pack::rows::own_heap(&gohma_info, "Enemy_DungeonBoss_Gohma").unwrap();
        assert!(gohma_new_heap >= gohma_orig_heap + 0x20000, "Gohma heap {gohma_new_heap} < {gohma_orig_heap} + 0x20000");
        let orig_gohma_atk: Ainb = graph_of(&gohma_es, crate::custom_enemies::gohma_laser::BASIC_ATTACK_OWN);
        let gohma_pack_out: &crate::staging::Out = gohma_made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_DungeonBoss_Gohma")).unwrap();
        let gohma_new_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&gohma_pack_out.z).unwrap()).unwrap();
        let new_gohma_atk_entry: &Entry = gohma_new_es.iter().find(|e| e.name.contains(IN_PLACE_SUFFIX) && e.name.contains("basicattack")).unwrap();
        let new_gohma_atk: Ainb = Ainb::parse(&new_gohma_atk_entry.data).unwrap();
        for c in cmd_names(&orig_gohma_atk) {
            assert!(cmd_names(&new_gohma_atk).contains(&c), "Gohma lost command {c}");
        }
        for k in bb_keys(&orig_gohma_atk) {
            assert!(bb_keys(&new_gohma_atk).contains(&k), "Gohma lost blackboard key {k}");
        }

        let ik_es: Vec<Entry> = pack_of(&mut rf, "Enemy_IronKnuckle_White");
        let ik_r: Recipe = recipe_v2(
            "Enemy_IronKnuckle_White",
            "Enemy_IronKnuckle_White",
            vec![Change::Behavior {
                id: "finish".to_string(),
                card: "attack_chain".to_string(),
                values: vec![
                    ("move".to_string(), J::from("Iron Knuckle: heavy finish")),
                    ("gap".to_string(), J::Int(6)),
                    ("recovery".to_string(), J::Int(36)),
                ],
            }],
        );
        let (ik_made, _): (pk::Made, Vec<Note>) = stage(&mut rf, &none, &rst, &ik_r).unwrap();
        assert_in_place_pack_clean(&mut rf, &ik_es, &ik_made, "Enemy_IronKnuckle_White");
        let orig_ik_rt_entry: &Entry = ik_es.iter().find(|e| e.name.ends_with(".action.root.ainb")).unwrap();
        let orig_ik_rt: Ainb = Ainb::parse(&orig_ik_rt_entry.data).unwrap();
        let ik_pack_out: &crate::staging::Out = ik_made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_IronKnuckle_White")).unwrap();
        let ik_new_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&ik_pack_out.z).unwrap()).unwrap();
        let new_ik_rt_entry: &Entry = ik_new_es.iter().find(|e| e.name.contains(IN_PLACE_SUFFIX) && e.name.ends_with(".action.root.ainb")).unwrap();
        let new_ik_rt: Ainb = Ainb::parse(&new_ik_rt_entry.data).unwrap();
        for c in cmd_names(&orig_ik_rt) {
            assert!(cmd_names(&new_ik_rt).contains(&c), "Iron Knuckle lost command {c}");
        }
        for k in bb_keys(&orig_ik_rt) {
            assert!(bb_keys(&new_ik_rt).contains(&k), "Iron Knuckle lost blackboard key {k}");
        }

        let bongo_es: Vec<Entry> = pack_of(&mut rf, "Enemy_DungeonBoss_BongoBongo");
        let hand_es: Vec<Entry> = pack_of(&mut rf, "Enemy_DungeonBoss_BongoBongo_RightHand");
        let bongo_r: Recipe = recipe_v2(
            "Enemy_DungeonBoss_BongoBongo",
            "Enemy_DungeonBoss_BongoBongo",
            vec![Change::Behavior {
                id: "perc".to_string(),
                card: "perception_tuning".to_string(),
                values: vec![("ignore_forbid_area".to_string(), J::Bool(true))],
            }],
        );
        let hand_r: Recipe = recipe_v2(
            "Enemy_DungeonBoss_BongoBongo_RightHand",
            "Enemy_DungeonBoss_BongoBongo_RightHand",
            vec![Change::Behavior {
                id: "perc".to_string(),
                card: "perception_tuning".to_string(),
                values: vec![("ignore_forbid_area".to_string(), J::Bool(true))],
            }],
        );
        let dir: PB = std::env::temp_dir().join(format!("ootrr_t05_bongo_snap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pack_dir: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
        let snap: pk::PackSnapshot = crate::custom_enemies::snapshot_bases(
            &mut rf,
            &pack_dir,
            &["Enemy_DungeonBoss_BongoBongo", "Enemy_DungeonBoss_BongoBongo_RightHand"],
        )
        .unwrap();
        let mut rst_opt: Option<Rst> = Some(rst.clone());
        write_many(&mut rf, &pack_dir, &mut rst_opt, &[&bongo_r, &hand_r]).unwrap();
        let (bongo_made, _): (pk::Made, Vec<Note>) = stage_many(&mut rf, &none, &rst, &[&bongo_r, &hand_r]).unwrap();
        assert_in_place_pack_clean(&mut rf, &bongo_es, &bongo_made, "Enemy_DungeonBoss_BongoBongo");
        assert_in_place_pack_clean(&mut rf, &hand_es, &bongo_made, "Enemy_DungeonBoss_BongoBongo_RightHand");
        pk::sized(&mut rf, &mut rst, &bongo_made).unwrap();
        let work_romfs: PB = pack_dir.work.join("romfs");
        let bongo_hand_made: pk::Made = crate::staging::with_staged(&work_romfs, |have| {
            crate::custom_enemies::bongo_hand::stage_with(
                &mut rf,
                &snap.overlay(have),
                &rst,
                &crate::custom_enemies::bongo_hand::Config::default(),
                &crate::fight::recipe::Layers::default(),
            )
        })
        .unwrap();
        let bh_out: &crate::staging::Out = bongo_hand_made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_C_BongoHand")).unwrap();
        let bh_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&bh_out.z).unwrap()).unwrap();
        assert!(
            !bh_es.iter().any(|e| e.name.contains(IN_PLACE_SUFFIX)),
            "Enemy_C_BongoHand leaked in-place {IN_PLACE_SUFFIX} files"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn feat_in_place_regen_stacking_preserves_global_edits_and_heap() {
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let orig_heap: i32 = crate::pickup_pack::rows::own_heap(&pk::Tables::load(&mut rf, &none).unwrap().info, "Enemy_Moblin_Club").unwrap();
        let (_, regen_outs): (BS<String>, Vec<crate::staging::Out>) = crate::difficulty::regen::stage(&mut rf, &none, "Pack/Actor").unwrap();
        let have_regen = |p: &str| -> Option<Vec<u8>> { regen_outs.iter().find(|o| o.path == p).map(|o| o.z.clone()) };
        let r: Recipe = recipe_v2(
            "Enemy_Moblin_Club",
            "Enemy_Moblin_Club",
            vec![
                Change::Behavior {
                    id: "detach".to_string(),
                    card: "detach_room_anchor".to_string(),
                    values: vec![("enabled".to_string(), J::Bool(true))],
                },
                Change::Behavior {
                    id: "shooter".to_string(),
                    card: "attach_shooter_projectile".to_string(),
                    values: vec![
                        ("donor_actor".to_string(), J::from("Enemy_Beamos")),
                        ("donor_projectile".to_string(), J::from("BeamosBeam")),
                        ("projectile_name".to_string(), J::from("BeamosBeam_Ootrr_Moblin")),
                        ("range".to_string(), J::Num(30.0)),
                        ("radius_scale".to_string(), J::Num(1.0)),
                        ("power_rate".to_string(), J::Num(1.0)),
                        ("damage".to_string(), J::Int(4)),
                    ],
                },
            ],
        );
        let (made, _): (pk::Made, Vec<Note>) = stage(&mut rf, &have_regen, &rst, &r).unwrap();
        let mob_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == pk::pack_of("Enemy_Moblin_Club")).unwrap();
        let mob_es: Vec<Entry> = sarc::parse(&rf.zs.decompress(&mob_out.z).unwrap()).unwrap();
        let util_entry: &Entry = mob_es.iter().find(|e| e.name.contains(IN_PLACE_SUFFIX) && e.name.ends_with(".utility.root.ainb")).unwrap();
        let util_a: Ainb = Ainb::parse(&util_entry.data).unwrap();
        assert!(crate::ainb::audit(&util_a).is_empty(), "{:?}", crate::ainb::audit(&util_a));
        assert!(!util_a.find_els(crate::difficulty::regen::HEAL).is_empty(), "regen HEAL node was dropped when privatizing AI.Global");
        let info_out: &crate::staging::Out = made.outs.iter().find(|o| o.path == crate::pickup_pack::rows::ACTOR_INFO).unwrap();
        let info_by: By = By::parse(&rf.zs.decompress(&info_out.z).unwrap()).unwrap();
        let hits: usize = info_by.root.as_arr().unwrap().iter().filter(|row| crate::pickup_pack::rows::id(row) == Some("Enemy_Moblin_Club")).count();
        assert_eq!(hits, 1);
        let new_heap: i32 = crate::pickup_pack::rows::own_heap(&info_by, "Enemy_Moblin_Club").unwrap();
        let min_heap: i32 = orig_heap + crate::difficulty::regen::HEAP_EXTRA + 0x20000;
        assert!(new_heap >= min_heap, "stacked heap {new_heap} < {min_heap}");
    }
}
