mod add;
mod data;
mod graph;
#[cfg(test)]
mod parity;
mod verify;

use std::collections::BTreeMap as BM;
use std::fmt;

use crate::ainb::{retitle, Ainb};
use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::floormaster_mini::{file, rename, repoint, stem};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::custom_enemies::readback as rb;
use crate::difficulty::size_shapes::unwork;
use crate::error::{Error as E, Res};
use crate::fight::recipe::{check, Change, Graph, Kind, Recipe, Refusal};
use add::Kit;
use data::FILES;
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::sarc::{self, Entry};

pub(crate) use data::{fit, COUNTER, LIFE, SEQ, SIGHT};
pub use verify::{does_something, graph as check_graph, reached, runs, ALONE, LOOPING};

pub const BASES: [&str; 1] = ["Enemy_Moblin_Club"];
pub const FIGHT: &str = "LandBattle";
pub const ACTION: &str = "BasicAttack";
const PERCEPTION_REF: &str = "PerceptionReceiverRef";
const BSA_REF: &str = "BSARef";
const COUNTER_REF: &str = "GeneralCounterRef";
const LIFE_REF: &str = "LifeRef";
const AI_DIR: &str = "AI/";
const MODULE_END: &str = ".action.basicattack.module.ainb";
const WORK_AI: &str = "Work/AI/Root/Enemy/";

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
}

#[derive(Clone, Debug, Default)]
pub struct Adds {
    pub cards: Vec<Put>,
    pub open: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Applied {
    pub entries: Vec<Entry>,
    pub notes: Vec<Note>,
    pub own: Vec<String>,
    pub fight_adds: Adds,
    pub module_adds: Adds,
}

struct Names {
    base: String,
    enemy: String,
    fight: String,
    fight_new: String,
    asc: String,
    asc_new: String,
    sched: String,
    bsa: String,
    root: String,
    root_new: String,
    module: String,
    module_new: String,
    perc: String,
    perc_new: String,
    counter: String,
    seq: String,
    life: String,
    lp: String,
}

fn find<'a>(es: &'a [Entry], p: &str) -> Result<&'a Entry, Fail> {
    es.iter().find(|e| e.name == p).ok_or_else(|| Refusal::new(Kind::Base, format!("the {p} file is not in the base enemy's pack")).into())
}

fn refd(es: &[Entry], from: &str, key: &str) -> Result<String, Fail> {
    let y: By = By::parse(&find(es, from)?.data)?;
    let r: Option<&str> = key.split('/').try_fold(&y.root, |n, s| n.get(s)).and_then(Nd::as_str);
    let p: String = r.and_then(|r| r.strip_prefix('?').map(str::to_string).or_else(|| unwork(r))).ok_or_else(|| Refusal::new(Kind::Base, format!("{from} names no file at {key}")))?;
    find(es, &p)?;
    Ok(p)
}

fn named(p: &str, enemy: &str) -> String {
    let (dir, f): (&str, &str) = p.rsplit_once('/').unwrap_or(("", p));
    let ext: &str = f.split_once('.').map_or("", |x| x.1);
    format!("{dir}/{enemy}.{ext}")
}

impl Names {
    fn of(base_pack: &[Entry], r: &Recipe) -> Result<Names, Fail> {
        let tail: &str = r.enemy.strip_prefix("Enemy_C_").unwrap_or(&r.enemy);
        let mods: Vec<&str> = base_pack.iter().map(|e| e.name.as_str()).filter(|n| n.starts_with(AI_DIR) && n.ends_with(MODULE_END)).collect();
        let [m] = mods.as_slice() else {
            return Err(Refusal::new(Kind::Base, format!("{}: the pack must hold one basic attack module, it holds {}", r.base, mods.len())).into());
        };
        let short: &str = m.strip_prefix(AI_DIR).and_then(|s| s.strip_suffix(MODULE_END)).unwrap_or(m);
        let actor: String = pk::actor_file(&r.base);
        let life: String = refd(base_pack, &actor, &format!("Components/{LIFE_REF}"))?;
        let n: Names = Names {
            base: r.base.clone(),
            enemy: r.enemy.clone(),
            fight: format!("{AI_DIR}{}_{FIGHT}.actionseq.root.ainb", r.base),
            fight_new: format!("{AI_DIR}{}_{FIGHT}.actionseq.root.ainb", r.enemy),
            asc: format!("Game/BSA/ActionSeqContainer/{}_{FIGHT}.game__bsa__ActionSeqContainer.bgyml", r.base),
            asc_new: format!("Game/BSA/ActionSeqContainer/{}_{FIGHT}.game__bsa__ActionSeqContainer.bgyml", r.enemy),
            sched: pk::sched_file(&r.base),
            bsa: pk::bsa_file(&r.base),
            root: format!("{AI_DIR}{}.action.root.ainb", r.base),
            root_new: format!("{AI_DIR}{}.action.root.ainb", r.enemy),
            module: (*m).to_string(),
            module_new: format!("{AI_DIR}{short}C_{tail}{MODULE_END}"),
            perc: pk::perception_file(&r.base),
            perc_new: pk::perception_file(&r.enemy),
            counter: refd(base_pack, &actor, &format!("Components/{COUNTER_REF}"))?,
            seq: refd(base_pack, &pk::sched_file(&r.base), SEQ)?,
            lp: refd(base_pack, &life, LIFE)?,
            life,
        };
        for p in [&n.fight, &n.asc, &n.sched, &n.bsa, &n.root, &n.perc] {
            find(base_pack, p)?;
        }
        Ok(n)
    }

    fn sched_new(&self) -> String {
        pk::sched_file(&self.enemy)
    }

    fn bsa_new(&self) -> String {
        pk::bsa_file(&self.enemy)
    }

    fn new(&self, p: &str) -> String {
        named(p, &self.enemy)
    }

    fn copies(&self) -> [(&'static str, &str, String); 4] {
        [(SIGHT, &self.perc, self.perc_new.clone()), (COUNTER, &self.counter, self.new(&self.counter)), (SEQ, &self.seq, self.new(&self.seq)), (LIFE, &self.lp, self.new(&self.lp))]
    }

    fn own(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![self.fight_new.clone(), self.module_new.clone(), self.root_new.clone(), self.asc_new.clone(), self.sched_new(), self.bsa_new(), self.new(&self.life)];
        v.extend(self.copies().into_iter().map(|c| c.2));
        v
    }
}

fn ain(p: &str) -> String {
    format!("{WORK_AI}{}.ain", stem(p))
}

fn root_graph(raw: &[u8], n: &Names) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let at: Vec<usize> = a.find_els(stem(&n.module));
    if at.is_empty() {
        return Err(E::Format("fight editor: the action root has no basic attack module"));
    }
    for i in at {
        rename(&mut a, i, stem(&n.module_new));
    }
    repoint(&mut a, file(&n.module), file(&n.module_new))?;
    retitle(&mut a, stem(&n.root_new));
    rb::sound(&a, format_args!("fight editor: action root: "), "; ")?;
    rb::graph(&a, rb::Keep::Links, E::Format("fight editor: the written action root does not read back"))
}

fn asc_file(raw: &[u8], n: &Names) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Arr(seqs) = y.root.get_mut("ActionSeqs").ok_or(E::Format("fight editor: the fight container has no ActionSeqs"))? else {
        return Err(E::Format("fight editor: ActionSeqs is not a list"));
    };
    let mut hit: usize = 0;
    for s in seqs.iter_mut() {
        if s.get("AinPath").and_then(Nd::as_str) == Some(ain(&n.fight).as_str()) {
            s.set("AinPath", Nd::Str(ain(&n.fight_new)));
            hit += 1;
        }
    }
    if hit == 0 {
        return Err(E::Msg(format!("fight editor: the fight container does not name {}", ain(&n.fight))));
    }
    y.write()
}

fn sched_file(raw: &[u8], n: &Names) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    let Nd::Arr(verbs) = y.root.get_mut("BrainVerbs").ok_or(E::Format("fight editor: SchedulerParam has no BrainVerbs"))? else {
        return Err(E::Format("fight editor: BrainVerbs is not a list"));
    };
    let mut hit: usize = 0;
    for v in verbs.iter_mut() {
        if v.get("ActionSeqContainer").and_then(Nd::as_str) == Some(pk::work(&n.asc).as_str()) {
            v.set("ActionSeqContainer", Nd::Str(pk::work(&n.asc_new)));
            hit += 1;
        }
    }
    if hit != 1 {
        return Err(E::Msg(format!("fight editor: SchedulerParam does not name {} once", pk::work(&n.asc))));
    }
    point(&mut y, "SchedulerParam", SEQ, &pk::work(&n.seq), &pk::work(&n.new(&n.seq)))?;
    y.write()
}

fn point(y: &mut By, what: &str, key: &str, was: &str, now: &str) -> Res<()> {
    if y.root.get(key).and_then(Nd::as_str) != Some(was) {
        return Err(E::Msg(format!("fight editor: {what} {key} does not name {was}")));
    }
    y.root.set(key, Nd::Str(now.to_string()));
    Ok(())
}

fn bsa_file(raw: &[u8], n: &Names) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    point(&mut y, "BSAParam", "ActionSlotMainAin", &ain(&n.root), &ain(&n.root_new))?;
    point(&mut y, "BSAParam", "SchedulerParamPath", &pk::work(&n.sched), &pk::work(&n.sched_new()))?;
    y.write()
}

fn life_file(raw: &[u8], n: &Names) -> Res<Vec<u8>> {
    let mut y: By = By::parse(raw)?;
    point(&mut y, "LifeParam", LIFE, &pk::work(&n.lp), &pk::work(&n.new(&n.lp)))?;
    y.write()
}

fn data_file(raw: &[u8], file: &str, items: &[(usize, &Change)], notes: &mut Vec<Note>) -> Result<Vec<u8>, Fail> {
    let mine: Vec<&(usize, &Change)> = items.iter().filter(|x| matches!(x.1, Change::Data { file: f, .. } if f == file)).collect();
    if mine.is_empty() {
        return Ok(raw.to_vec());
    }
    let mut y: By = By::parse(raw)?;
    for &&(at, c) in &mine {
        let Change::Data { path, mode, to, .. } = c else {
            continue;
        };
        if let Some(t) = data::change(&mut y.root, path, *mode, to.as_ref()).map_err(|e| e.at_change(at))? {
            notes.push(Note { change: at, text: t });
        }
    }
    Ok(rb::byml(&y, E::Msg(format!("fight editor: the changed {file} file does not read back")))?)
}

pub fn apply(base_pack: &[Entry], r: &Recipe, rf: &mut Romfs) -> Result<Applied, Fail> {
    check(r)?;
    if !BASES.contains(&r.base.as_str()) {
        return Err(Refusal::new(Kind::Base, format!("base {}: this build knows {BASES:?}", r.base)).into());
    }
    if base_pack.iter().any(|e| e.name.contains(&r.enemy)) {
        return Err(E::Msg(format!("fight editor: the {} pack already holds files named {}", r.base, r.enemy)).into());
    }
    let n: Names = Names::of(base_pack, r)?;
    let mut fights: Vec<(usize, &Change)> = Vec::new();
    let mut actions: Vec<(usize, &Change)> = Vec::new();
    let mut datas: Vec<(usize, &Change)> = Vec::new();
    for (i, c) in r.changes.iter().enumerate() {
        match c {
            Change::Link { graph, .. } | Change::Remove { graph, .. } | Change::Set { graph, .. } | Change::Add { graph, .. } | Change::Feed { graph, .. } => match graph {
                Graph::Fight(f) if f == FIGHT => fights.push((i, c)),
                Graph::Action(a) if a == ACTION => actions.push((i, c)),
                g => return Err(Refusal::new(Kind::Graph, format!("in {}: not built yet", g.text())).at_change(i).into()),
            },
            Change::Data { file, .. } => {
                if !FILES.contains(&file.as_str()) {
                    return Err(Refusal::new(Kind::DataFile, format!("file {file}: this build writes {}", FILES.join(", "))).at_change(i).into());
                }
                datas.push((i, c));
            }
            _ => {}
        }
    }
    let cards: Vec<&str> = r.changes.iter().filter_map(|c| if let Change::Add { card, .. } = c { Some(card.as_str()) } else { None }).collect();
    let kit: Option<Kit> = if cards.is_empty() { None } else { Some(add::kit(rf, &r.base, base_pack, &cards)?) };
    let mut notes: Vec<Note> = Vec::new();
    let mut out: Vec<Entry> = base_pack.to_vec();
    let (fight, mut nf, fight_adds): (Vec<u8>, Vec<Note>, Adds) = graph::patch(&find(base_pack, &n.fight)?.data, stem(&n.fight_new), "fight:LandBattle", &fights, kit.as_ref())?;
    notes.append(&mut nf);
    let (module, mut nm, module_adds): (Vec<u8>, Vec<Note>, Adds) = graph::patch(&find(base_pack, &n.module)?.data, stem(&n.module_new), "action:BasicAttack", &actions, kit.as_ref())?;
    notes.append(&mut nm);
    out.push(Entry { name: n.fight_new.clone(), data: fight });
    out.push(Entry { name: n.module_new.clone(), data: module });
    out.push(Entry { name: n.root_new.clone(), data: root_graph(&find(base_pack, &n.root)?.data, &n)? });
    out.push(Entry { name: n.asc_new.clone(), data: asc_file(&find(base_pack, &n.asc)?.data, &n)? });
    out.push(Entry { name: n.sched_new(), data: sched_file(&find(base_pack, &n.sched)?.data, &n)? });
    out.push(Entry { name: n.bsa_new(), data: bsa_file(&find(base_pack, &n.bsa)?.data, &n)? });
    out.push(Entry { name: n.new(&n.life), data: life_file(&find(base_pack, &n.life)?.data, &n)? });
    for (file, from, to) in n.copies() {
        out.push(Entry { name: to, data: data_file(&find(base_pack, from)?.data, file, &datas, &mut notes)? });
    }
    let refs: [(&str, String); 4] = [(PERCEPTION_REF, n.perc_new.clone()), (BSA_REF, n.bsa_new()), (COUNTER_REF, n.new(&n.counter)), (LIFE_REF, n.new(&n.life))];
    out.push(Entry { name: pk::actor_file(&n.enemy), data: pk::actor_param_with(&n.base, &refs.map(|(k, p)| (k, format!("?{p}"))))? });
    notes.sort_by_key(|x| x.change);
    Ok(Applied { entries: out, notes, own: n.own(), fight_adds, module_adds })
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, r: &Recipe) -> Result<(Made, Vec<Note>), Fail> {
    let base: &'static str = BASES.iter().copied().find(|b| *b == r.base).ok_or_else(|| Refusal::new(Kind::Base, format!("base {}: this build knows {BASES:?}", r.base)))?;
    let bz: Vec<u8> = pk::read_z(rf, have, &pk::pack_of(base))?;
    let raw: Vec<u8> = rf.zs.decompress(&bz)?;
    let es: Vec<Entry> = sarc::parse(&raw)?;
    let ap: Applied = apply(&es, r, rf)?;
    let mut m: Made = pk::stage_with(rf, have, rst, &[r.enemy.as_str()], |c| (c == r.enemy).then_some(base), |_, _, _| Ok(ap.entries.clone()))?;
    let own: Vec<&str> = ap.own.iter().map(String::as_str).collect();
    pk::size_new(rf, have, rst, &mut m, base, &r.enemy, &own)?;
    Ok((m, ap.notes))
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, r: &Recipe) -> Res<usize> {
    pk::write_staged(rf, pack, rst, "fight editor: no size table", |rf, have, t| stage(rf, have, t, r).map(|x| x.0).map_err(|f| E::Msg(f.to_string())))
}

#[cfg(test)]
mod tests {
    use std::path::{Path as P, PathBuf as PB};

    use super::*;
    use crate::ainb::build::LINKED;
    use crate::ainb::{root, Ainb};
    use crate::fight::cards::{Card as CardTpl, Cards};
    use crate::fight::recipe::{class_of, label_of, parse, resolve, Card, Mode, NodeRef, Source, Target};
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
        Recipe { enemy: ENEMY.to_string(), base: BASE.to_string(), changes, layout: None }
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
            ("a graph not built", vec![link(Graph::Brain, Source::Start, None, Target::End)], Kind::Graph),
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
        assert_eq!(names, ["turn_to_link", "run_to_link", "walk_to_link", "stand_still", "wait_frames", "turn_while", "in_front", "close", "at_random", "face_home"]);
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
}
