mod added;
mod fields;
mod model;
mod overview;
mod rule;
mod stats;
mod swing;
mod words;

pub use fields::{human, human_class, infer_unit};
pub use stats::{class_display, verb_display};

use std::collections::{BTreeMap as Map, BTreeSet as Set};

use crate::ainb::Ainb;
use crate::fight::apply::{apply, behaviors, instance_param_keys, Adds, Fail, ACTION, FIGHT};
use crate::fight::cards::{node_class, Card as Tc, Cards, Kind as Ck, Names, Tried, Type};
use crate::fight::recipe::{resolve, Card, Change, Graph, Kind, Recipe, Refusal};
use crate::json::Json as J;
use crate::romfs::Romfs;
use crate::sarc::Entry;
use model::{all_reached, feeds, node_ref, ref_json, Cd, Edge, Ex, Fd, Fold, Level, To};
use words::Tt;

const MODULE_END: &str = ".action.basicattack.module.ainb";
const FIGHT_END: &str = "_LandBattle.actionseq.root.ainb";
const NO_ANIMATION: &str = "Missing required animation clip";
const NOT_READ: &str = "Could not read back the edited fight, showing the unmodified fight";
const FOLLOW: &str = "Aims the shockwave along current facing direction every frame of this action";

pub struct Inputs<'a> {
    pub pack: &'a [Entry],
    pub recipe: &'a Recipe,
    pub cards: &'a Cards,
    pub names: &'a Names,
    pub asb: Option<&'a [u8]>,
}

pub(crate) fn finish(id: &'static str, title: &str, graph: &str, a: &Ainb, names: &Names, start: Ex, mut cds: Vec<Cd>, mut named: Vec<Fold>, base_len: usize) -> Level {
    let mut on: Set<String> = Set::new();
    let mut todo: Vec<String> = Vec::new();
    if let To::Card(c) = &start.to {
        todo.push(c.clone());
    }
    while let Some(id) = todo.pop() {
        if on.insert(id.clone())
            && let Some(c) = cds.iter().find(|c| c.id == id)
        {
            todo.extend(c.exits.iter().filter_map(|e| if let To::Card(n) = &e.to { Some(n.clone()) } else { None }));
        }
    }
    for c in cds.iter_mut() {
        c.linked = on.contains(&c.id);
    }
    let mut covered: Set<usize> = Set::new();
    for c in cds.iter_mut() {
        c.nodes.retain(|n| covered.insert(*n));
    }
    for f in named.iter_mut() {
        f.nodes.retain(|n| covered.insert(*n));
    }
    let mut reach: Set<usize> = all_reached(a).into_iter().collect();
    let seen: Vec<usize> = reach.iter().copied().collect();
    reach.extend(feeds(a, &seen));
    let mut groups: Map<String, Vec<usize>> = Map::new();
    for &n in reach.iter().filter(|n| !covered.contains(n)) {
        if n >= base_len && a.el_type(n) == 0 && a.el_name(n) == model::END_CLASS {
            continue;
        }
        groups.entry(node_class(a, n)).or_default().push(n);
    }
    let mut folded: Vec<Fold> = named;
    for (class, nodes) in groups {
        let s: Option<&crate::fight::cards::Step> = names.step(&class);
        folded.push(Fold { name: s.map_or_else(|| class.clone(), |s| s.name.clone()), says: s.map(|s| s.says.clone()).unwrap_or_default(), no_name: s.is_none(), class, nodes });
    }
    Level { id, title: title.to_string(), graph: graph.to_string(), start, cards: cds, folded }
}

fn to_json(t: &To) -> J {
    match t {
        To::Card(c) => J::from(c.as_str()),
        To::End => J::from("end"),
        To::Open => J::Null,
    }
}

fn edge_json(a: &Ainb, e: &Option<Edge>) -> J {
    match e {
        None => J::Null,
        Some(Edge::Start) => J::obj().with("from", J::from("start")),
        Some(Edge::Exit(n, x)) => J::obj().with("node", ref_json(a, *n)).with("exit", J::from(x.as_str())),
        Some(Edge::Added(id, x)) => J::obj().with("node", J::from(id.as_str())).with("exit", J::from(x.as_str())),
    }
}

fn node_json(a: &Ainb, c: &Cd, el: usize) -> J {
    match &c.card {
        Some(_) => J::from(c.id.as_str()),
        None => ref_json(a, el),
    }
}

fn exit_json(a: &Ainb, x: &Ex) -> J {
    J::obj()
        .with("name", J::from(x.name.as_str()))
        .with("label", J::from(x.label.as_str()))
        .with("to", to_json(&x.to))
        .with("open", J::Bool(x.to == To::Open))
        .with("edge", edge_json(a, &x.edge))
        .with("locked", x.locked.as_deref().map_or(J::Null, J::from))
}

fn field_json(a: &Ainb, graph: &str, c: &Cd, f: &Fd) -> J {
    let set: J = match (&f.set, &c.card) {
        (Some(_), Some(_)) => J::obj().with("in", J::from(graph)).with("node", J::from(c.id.as_str())).with("value", J::from(f.key.as_str())),
        (Some((n, v)), None) => J::obj().with("in", J::from(graph)).with("node", ref_json(a, *n)).with("value", J::from(v.as_str())),
        (None, _) => J::Null,
    };
    J::obj()
        .with("key", J::from(f.key.as_str()))
        .with("name", J::from(f.name.as_str()))
        .with("unit", J::from(f.unit.as_str()))
        .with("value", f.value.clone())
        .with("choices", J::Arr(f.choices.clone()))
        .with("scale", J::Num(f.scale))
        .with("read_only", f.read_only.as_deref().map_or(J::Null, J::from))
        .with("fixed", f.fixed.as_deref().map_or(J::Null, J::from))
        .with("not_tried", J::Bool(f.not_tried))
        .with("tried", J::from(f.tried.as_str()))
        .with("note", f.note.as_deref().map_or(J::Null, J::from))
        .with("set", set)
}

fn ints(v: &[usize]) -> J {
    J::Arr(v.iter().map(|&n| J::Int(n as i64)).collect())
}

fn card_json(a: &Ainb, graph: &str, c: &Cd) -> J {
    let why: Option<&str> = c.fixed.as_deref().or(c.no_remove);
    let ok: bool = why.is_none();
    let why: J = why.map_or(J::Null, J::from);
    let mut out: J = J::obj()
        .with("id", J::from(c.id.as_str()))
        .with("kind", J::from(c.kind))
        .with("title", J::from(c.title.as_str()))
        .with("says", J::from(c.says.as_str()))
        .with("no_name", J::Bool(c.no_name))
        .with("game_name", J::from(c.game_name.as_str()))
        .with("card", c.card.as_deref().map_or(J::Null, J::from))
        .with("node", node_json(a, c, c.entry))
        .with("nodes", ints(&c.nodes))
        .with("exits", J::Arr(c.exits.iter().map(|x| exit_json(a, x)).collect()))
        .with("add_exit", c.add_exit.as_ref().map_or(J::Null, |(n, x)| J::obj().with("node", ref_json(a, *n)).with("exit", J::from(x.as_str()))))
        .with("ends_with_parent", J::Bool(c.ends_with_parent))
        .with("linked", J::Bool(c.linked))
        .with("fields", J::Arr(c.fields.iter().map(|f| field_json(a, graph, c, f)).collect()))
        .with("fixed", c.fixed.as_deref().map_or(J::Null, J::from))
        .with("remove", J::obj().with("ok", J::Bool(ok)).with("node", node_json(a, c, c.main)).with("reason", why))
        .with("open", c.open.map_or(J::Null, J::from));
    if !c.weights.is_empty() {
        out.put("weights", J::Arr(c.weights.iter().map(|&w| J::Int(i64::from(w))).collect()));
    }
    if let Some(d) = c.duration {
        out.put("duration", J::Num(d));
    }
    out
}

fn blackboard_json(a: &Ainb, graph: &str, instance_keys: &Set<String>) -> J {
    let items: Vec<J> = fields::bb_entries(a)
        .into_iter()
        .map(|e| {
            let (read_only, set): (J, J) = if instance_keys.contains(&e.key) {
                (J::from(fields::WHY_INSTANCE_PARAM), J::Null)
            } else if !e.editable {
                (J::from(if e.ty_name == "vec3" { fields::WHY_VEC3 } else { fields::WHY_POINTER }), J::Null)
            } else {
                (
                    J::Null,
                    J::obj()
                        .with("op", J::from("blackboard"))
                        .with("in", J::from(graph))
                        .with("key", J::from(e.key.as_str())),
                )
            };
            J::obj()
                .with("key", J::from(e.key.as_str()))
                .with("type", J::from(e.ty_name))
                .with("value", e.value)
                .with("read_only", read_only)
                .with("not_tried", J::Bool(true))
                .with("tried", J::from("no"))
                .with("set", set)
        })
        .collect();
    J::Arr(items)
}

fn level_json(id: &str, a: &Ainb, lv: &Level, instance_keys: &Set<String>) -> J {
    let folded: Vec<J> = lv
        .folded
        .iter()
        .map(|f| J::obj().with("name", J::from(f.name.as_str())).with("says", J::from(f.says.as_str())).with("class", J::from(f.class.as_str())).with("no_name", J::Bool(f.no_name)).with("count", J::Int(f.nodes.len() as i64)).with("nodes", ints(&f.nodes)))
        .collect();
    J::obj()
        .with("id", J::from(id))
        .with("title", J::from(lv.title.as_str()))
        .with("graph", J::from(lv.graph.as_str()))
        .with("start", exit_json(a, &lv.start))
        .with("cards", J::Arr(lv.cards.iter().map(|c| card_json(a, &lv.graph, c)).collect()))
        .with("folded", J::Arr(folded))
        .with("blackboard", blackboard_json(a, &lv.graph, instance_keys))
}

fn action_root_field_json(row: &str, f: &Fd) -> J {
    let set: J = match &f.set {
        Some((_, prop)) => J::obj()
            .with("op", J::from("action_root"))
            .with("row", J::from(row))
            .with("prop", J::from(prop.as_str())),
        None => J::Null,
    };
    J::obj()
        .with("key", J::from(f.key.as_str()))
        .with("name", J::from(f.name.as_str()))
        .with("unit", J::from(f.unit.as_str()))
        .with("value", f.value.clone())
        .with("choices", J::Arr(f.choices.clone()))
        .with("scale", J::Num(f.scale))
        .with("read_only", f.read_only.as_deref().map_or(J::Null, J::from))
        .with("fixed", f.fixed.as_deref().map_or(J::Null, J::from))
        .with("not_tried", J::Bool(f.not_tried))
        .with("tried", J::from(f.tried.as_str()))
        .with("note", f.note.as_deref().map_or(J::Null, J::from))
        .with("set", set)
}

fn action_root_json(es: &[Entry], own: Option<&[String]>) -> J {
    let path: Option<&str> = own
        .and_then(|o| o.iter().find(|n| n.ends_with(".action.root.ainb")).map(String::as_str))
        .or_else(|| es.iter().map(|e| e.name.as_str()).find(|n| n.starts_with("AI/") && n.ends_with(".action.root.ainb")));
    let Some(p) = path else {
        return J::Arr(Vec::new());
    };
    let Ok(a) = graph_in(es, p) else {
        return J::Arr(Vec::new());
    };
    let rows: Vec<J> = fields::action_root_rows(&a)
        .into_iter()
        .map(|(row, fs)| {
            J::obj()
                .with("row", J::from(row.as_str()))
                .with("fields", J::Arr(fs.iter().map(|f| action_root_field_json(&row, f)).collect()))
        })
        .collect();
    J::Arr(rows)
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

fn behavior_cards_json(es: &[Entry], r: &Recipe) -> J {
    let moves: Vec<J> = behaviors::chains::available(es, r, None);
    let items: Vec<J> = behaviors::catalog()
        .iter()
        .filter(|c| c.id != "attack_chain" || !moves.is_empty())
        .filter(|c| c.id != "feint" || behaviors::can_feint(es, r))
        .map(|c| {
            let params: Vec<J> = c
                .params
                .iter()
                .map(|p| {
                    let tried: &str = match p.tried {
                        Tried::No => "no",
                        Tried::Yes => "yes",
                        Tried::NoEffect => "no effect",
                    };
                    let chain: bool = c.id == "attack_chain" && p.key == "move";
                    let choices: Vec<J> = if chain { moves.clone() } else { p.choices.iter().map(|c| c.to_json()).collect() };
                    let note: J = if p.note.is_empty() { J::Null } else { J::from(p.note) };
                    J::obj()
                        .with("key", J::from(p.key))
                        .with("name", J::from(p.title))
                        .with("unit", J::from(fields::unit_text(p.unit)))
                        .with("type", J::from(type_name(p.ty)))
                        .with("default", if chain { moves[0].clone() } else { p.default.to_json() })
                        .with("choices", J::Arr(choices))
                        .with("note", note)
                        .with("not_tried", J::Bool(p.tried == Tried::No))
                        .with("tried", J::from(tried))
                })
                .collect();
            J::obj()
                .with("id", J::from(c.id))
                .with("name", J::from(c.name))
                .with("summary", J::from(c.summary))
                .with("category", J::from(behaviors::category_of(c.id)))
                .with("params", J::Arr(params))
        })
        .collect();
    J::Arr(items)
}

fn graph_in(es: &[Entry], name: &str) -> Result<Ainb, String> {
    let e: &Entry = es.iter().find(|e| e.name == name).ok_or_else(|| format!("the pack has no {name}"))?;
    Ainb::parse(&e.data).map_err(|x| x.to_string())
}

#[cfg(test)]
fn module_name(es: &[Entry]) -> Result<String, String> {
    let m: Vec<&str> = es.iter().map(|e| e.name.as_str()).filter(|n| n.starts_with("AI/") && n.to_ascii_lowercase().ends_with(MODULE_END)).collect();
    match m.as_slice() {
        [one] => Ok((*one).to_string()),
        _ => Err(format!("the pack must hold one basic attack module, it holds {}", m.len())),
    }
}

pub struct Graphs {
    pub fight: Ainb,
    pub module: Ainb,
}

#[cfg(test)]
fn graphs_of(es: &[Entry], fight: &str, module: &str) -> Result<Graphs, String> {
    Ok(Graphs { fight: graph_in(es, fight)?, module: graph_in(es, module)? })
}

pub struct Levels {
    pub fight: Level,
    pub swing: Result<Level, String>,
}

#[derive(Default)]
pub struct Made {
    pub fight: Adds,
    pub module: Adds,
    pub removed: Set<usize>,
}

fn enrich_level(a: &Ainb, lv: &mut Level, names: &Names, instance_keys: &Set<String>) {
    for c in lv.cards.iter_mut() {
        if c.card.is_none() {
            let extra: Vec<Fd> = fields::auto_fields(a, c.main, names, &c.fields, instance_keys);
            c.fields.extend(extra);
        }
        fill_says(c);
    }
}

pub fn levels(g: &Graphs, base: &Graphs, m: &Made, cards: &Cards, names: &Names, enemy: &str) -> Levels {
    levels_with(g, base, m, cards, names, enemy, &Set::new())
}

fn levels_with(g: &Graphs, base: &Graphs, m: &Made, cards: &Cards, names: &Names, enemy: &str, instance_keys: &Set<String>) -> Levels {
    let mut fight: Level = rule::fight(&g.fight, &base.fight, names, cards, enemy, &m.fight, base.fight.els.len(), "Fight", &Graph::Fight(FIGHT.to_string()).text());
    enrich_level(&g.fight, &mut fight, names, instance_keys);
    let t: Vec<swing::K> = swing::table();
    let f: Vec<swing::F> = swing::folds();
    let mut swing: Result<Level, String> = swing::fit(&base.module, &t, &f, names, cards)
        .and_then(|()| swing::fit_classes(&g.module, &t, &f))
        .and_then(|()| swing::level(&g.module, &t, &f, names, cards, &m.module, &m.removed, base.module.els.len(), "Swing the club", &Graph::Action(ACTION.to_string()).text()));
    if let Ok(ref mut s) = swing {
        enrich_level(&g.module, s, names, instance_keys);
    }
    Levels { fight, swing }
}

fn removed_in(r: &Recipe, a: &Ainb, adds: &Adds) -> Set<usize> {
    r.changes
        .iter()
        .filter_map(|c| match c {
            Change::Remove { graph: Graph::Action(g), node } if g == ACTION => Some(node),
            _ => None,
        })
        .filter_map(|n| match n {
            Card::Node(x) => resolve(a, x).ok(),
            Card::Added(id) => adds.cards.iter().find(|p| &p.id == id).map(|p| p.first),
        })
        .collect()
}

struct Slot {
    game: String,
    key: String,
    name: String,
    unit: String,
    value: Option<f64>,
    text: Option<String>,
}

fn fill_in(says: &str, vals: &[Slot]) -> String {
    let mut s: String = says.to_string();
    for v in vals {
        let slots: [String; 2] = [format!("{{{}}}", v.game), format!("{{{}}}", fields::human(&v.key))];
        if !slots.iter().any(|x| s.contains(x.as_str())) {
            continue;
        }
        let t: String = match (v.value, v.text.as_deref()) {
            (Some(x), _) if fields::any_way(&v.unit, x) => return fields::ANY_WAY.to_string(),
            (Some(x), _) => format!("{}", fields::round(x)),
            (None, Some(txt)) if !txt.is_empty() => txt.to_string(),
            _ => {
                for x in &slots {
                    s = s.replace(&format!("{x}{}", v.unit), x);
                }
                format!("the set {}", v.name.to_lowercase())
            }
        };
        for x in &slots {
            s = s.replace(x.as_str(), &t);
        }
    }
    s
}

fn fill_says(cd: &mut Cd) {
    let vals: Vec<Slot> = cd
        .fields
        .iter()
        .filter_map(|f| {
            let game: String = f.set.as_ref().map(|(_, v)| v.clone()).unwrap_or_else(|| f.key.clone());
            Some(Slot {
                game,
                key: f.key.clone(),
                name: f.name.clone(),
                unit: f.unit.clone(),
                value: f.value.as_f64(),
                text: f.value.as_str().map(str::to_string),
            })
        })
        .collect();
    cd.says = fill_in(&cd.says, &vals);
}

fn tts_of(base_fight: Option<(&Level, &Ainb)>, base_swing: Option<(&Level, &Ainb, bool)>, names: &Names) -> Vec<Tt> {
    let mut out: Vec<Tt> = Vec::new();
    let mut put = |l: &Level, a: &Ainb| {
        for c in &l.cards {
            let exits: Vec<(String, String)> = c.exits.iter().filter_map(|x| match &x.edge {
                Some(Edge::Exit(_, t)) => Some((t.clone(), x.label.clone())),
                _ => None,
            }).collect();
            let mut fields: Vec<(String, String, String, f64)> = c.fields.iter().filter_map(|f| f.set.as_ref().map(|(_, v)| (v.clone(), f.name.clone(), f.unit.clone(), f.scale))).collect();
            for v in names.questions_for(&c.game_name).into_iter().flat_map(|q| q.values.iter()) {
                if !fields.iter().any(|f| f.0 == v.key) {
                    fields.push((v.key.clone(), v.name.clone(), v.unit.clone(), 1.0));
                }
            }
            for n in [c.entry, c.main] {
                out.push(Tt { level: l.id, r: node_ref(a, n), title: format!("\u{201c}{}\u{201d}", c.title), exits: exits.clone(), fields: fields.clone(), led: Vec::new() });
            }
        }
    };
    if let Some((f, a)) = base_fight {
        put(f, a);
    }
    if let Some((s, a, _)) = base_swing {
        put(s, a);
    }
    if let Some((f, a)) = base_fight
        && let Some(Edge::Exit(el, x)) = &f.start.edge
    {
        out.push(Tt { level: f.id, r: node_ref(a, *el), title: String::new(), exits: vec![(x.clone(), words::START.to_string())], fields: Vec::new(), led: Vec::new() });
    }
    if let Some((s, a, true)) = base_swing {
        for n in swing::named() {
            let fields: Vec<(String, String, String, f64)> = n.values.iter().map(|(k, v)| (k.to_string(), v.to_string(), String::new(), 1.0)).collect();
            out.push(Tt { level: s.id, r: node_ref(a, n.root), title: n.name.to_string(), exits: Vec::new(), fields, led: Vec::new() });
        }
        for (from, exit, to, text) in swing::led(a, &swing::table()) {
            out.push(Tt { level: s.id, r: node_ref(a, from), title: String::new(), exits: Vec::new(), fields: Vec::new(), led: vec![(exit, node_ref(a, to), text)] });
        }
    }
    out
}

fn blurb(t: &Tc, names: &Names) -> String {
    match (t.kind, t.verb.and_then(|v| names.action_for_verb(v))) {
        (_, Some(a)) if a.says.is_some() => a.says.clone().unwrap_or_default(),
        (Ck::Wait, _) => "Stand for a while".to_string(),
        (Ck::Modifier, _) if t.id == "face_home" => FOLLOW.to_string(),
        (Ck::Modifier, _) => names.step("ExecutePhysicsSetForwardDir").map(|s| s.says.clone()).unwrap_or_default(),
        (Ck::Question, _) => match t.id.as_str() {
            "close" => "Link is closer than the set distance".to_string(),
            "at_random" => "Yes some of the time, by chance".to_string(),
            "is_brain_verb" => "True when the enemy is in the chosen brain state".to_string(),
            "is_action_attr" => "True when the active action has the chosen attribute".to_string(),
            "wall_hit" => "True when the enemy hits a wall".to_string(),
            k => names.questions.iter().find(|q| q.key == k).map(|q| q.says.clone()).unwrap_or_default(),
        },
        (Ck::Action, _) => match t.id.as_str() {
            "set_bb_bool" => "Set a blackboard boolean flag".to_string(),
            "set_bb_f32" => "Set a blackboard number value".to_string(),
            "play_anim" => "Play an animation command".to_string(),
            "emit_fx" => "Trigger an XLink visual or sound effect".to_string(),
            "wait_counter" => "Wait for a set number of frames".to_string(),
            "spawn_held_minion" => "Create and wake a held actor at the enemy's position".to_string(),
            "shoot_aimed_projectile" => "Aim from a bone toward Link and fire a shooter projectile".to_string(),
            _ => String::new(),
        },
    }
}

fn addable(i: &Inputs) -> J {
    let list: Vec<J> = i
        .cards
        .cards
        .iter()
        .filter(|t| t.offered)
        .map(|t| {
            let missing: Vec<String> = i.asb.map(|b| t.clips_in(b).into_iter().filter(|c| !c.has).map(|c| c.name).collect()).unwrap_or_default();
            let reason: Option<String> = if missing.is_empty() { None } else { Some(format!("{NO_ANIMATION} ({}).", missing.join(", "))) };
            let kind: &str = added::kind_name(t.kind);
            let fs: Vec<J> = t
                .fields
                .iter()
                .map(|f| {
                    J::obj()
                        .with("key", J::from(f.key.as_str()))
                        .with("name", J::from(fields::name_of(f)))
                        .with("unit", J::from(fields::unit_text(f.shown_unit)))
                        .with("value", f.default.as_f64().map_or(f.default.clone(), |v| J::Num(f.shown(v))))
                        .with("not_tried", J::Bool(f.tried == crate::fight::cards::Tried::No))
                        .with("read_only", if f.read_only() { J::from(fields::WHY_NO_EFFECT) } else { J::Null })
                })
                .collect();
            let vals: Vec<Slot> = t.fields.iter().map(|f| Slot { game: f.name.clone(), key: f.key.clone(), name: fields::name_of(f), unit: fields::unit_text(f.shown_unit).to_string(), value: f.default.as_f64().map(|v| f.shown(v)), text: f.default.as_str().map(str::to_string) }).collect();
            J::obj()
                .with("card", J::from(t.id.as_str()))
                .with("name", J::from(t.name.as_str()))
                .with("kind", J::from(kind))
                .with("says", J::from(fill_in(&blurb(t, i.names), &vals)))
                .with("usable", J::Bool(reason.is_none()))
                .with("reason", reason.as_deref().map_or(J::Null, J::from))
                .with("tested", J::Bool(t.tested))
                .with("fields", J::Arr(fs))
        })
        .collect();
    J::obj().with("checked_animations", J::Bool(i.asb.is_some())).with("cards", J::Arr(list))
}

fn refusal_json(r: &Refusal) -> J {
    r.json()
}

#[cfg(test)]
fn read_back(ap: &crate::fight::apply::Applied, r: &Recipe, cards: &Cards) -> Result<(Graphs, Made), String> {
    let f: &String = ap.own.iter().find(|n| n.ends_with(FIGHT_END)).ok_or("the changed fight is not among the files made")?;
    let m: &String = ap.own.iter().find(|n| n.to_ascii_lowercase().ends_with(MODULE_END)).ok_or("the changed swing is not among the files made")?;
    let g: Graphs = graphs_of(&ap.entries, f, m)?;
    added::fits(&g.fight, cards, &ap.fight_adds)?;
    added::fits(&g.module, cards, &ap.module_adds)?;
    let removed: Set<usize> = removed_in(r, &g.module, &ap.module_adds);
    Ok((g, Made { fight: ap.fight_adds.clone(), module: ap.module_adds.clone(), removed }))
}

fn shown_path_for(g: &overview::GraphEntry, own: &[String], base: &str, enemy: &str) -> String {
    if g.role == overview::GraphRole::Fight && g.path.ends_with(FIGHT_END)
        && let Some(p) = own.iter().find(|n| n.ends_with(FIGHT_END))
    {
        return p.clone();
    }
    if g.role == overview::GraphRole::Swing
        && let Some(p) = own.iter().find(|n| n.to_ascii_lowercase().ends_with(MODULE_END))
    {
        return p.clone();
    }
    let in_place: bool = enemy == base;
    let tag: String = if in_place { format!("{enemy}{}", crate::fight::apply::IN_PLACE_SUFFIX) } else { enemy.to_string() };
    let pref: String = format!("AI/{base}");
    if let Some(rest) = g.path.strip_prefix(&pref) {
        let cand: String = format!("AI/{tag}{rest}");
        if own.contains(&cand) {
            return cand;
        }
    }
    if let Some(fname) = g.path.strip_prefix("AI/") {
        if let Some((head, rest)) = fname.split_once('.') {
            let cand: String = if in_place {
                let tail: &str = enemy.strip_prefix("Enemy_").unwrap_or(enemy);
                format!("AI/{head}_{tail}{}.{rest}", crate::fight::apply::IN_PLACE_SUFFIX)
            } else {
                let tail: &str = enemy.strip_prefix("Enemy_C_").unwrap_or(enemy);
                format!("AI/{head}C_{tail}.{rest}")
            };
            if own.contains(&cand) {
                return cand;
            }
        }
    }
    g.path.clone()
}

fn verify_applied(ap: &crate::fight::apply::Applied, discovered: &[overview::GraphEntry], r: &Recipe, cards: &Cards) -> Result<Made, String> {
    let base: &str = &r.base;
    let enemy: &str = &r.enemy;
    let mut removed: Set<usize> = Set::new();
    if let Some(fg) = discovered.iter().find(|g| g.role == overview::GraphRole::Fight) {
        let fp: String = shown_path_for(fg, &ap.own, base, enemy);
        let fa: Ainb = graph_in(&ap.entries, &fp)?;
        added::fits(&fa, cards, &ap.fight_adds)?;
    }
    if let Some(sg) = discovered.iter().find(|g| g.role == overview::GraphRole::Swing) {
        let sp: String = shown_path_for(sg, &ap.own, base, enemy);
        let sa: Ainb = graph_in(&ap.entries, &sp)?;
        added::fits(&sa, cards, &ap.module_adds)?;
        removed = removed_in(r, &sa, &ap.module_adds);
    }
    Ok(Made { fight: ap.fight_adds.clone(), module: ap.module_adds.clone(), removed })
}

pub fn view(i: &Inputs, rf: &mut Romfs) -> J {
    stats::ensure_loaded(rf);
    let base_name: String = i.recipe.base.clone();
    let top: J = J::obj().with("format", J::Int(1)).with("enemy", J::from(i.recipe.enemy.as_str())).with("base", J::from(base_name.as_str())).with("enemy_name", J::from(i.names.enemies.iter().find(|e| e.key == base_name).map_or(base_name.as_str(), |e| e.name.as_str())));
    let fs: overview::Files = overview::files(i.pack, &base_name);
    let inst: Set<String> = instance_param_keys(i.pack, &base_name);
    let discovered: Vec<overview::GraphEntry> = overview::discover_graphs(i.pack, &base_name);
    let applied: Result<crate::fight::apply::Applied, Fail> = apply(i.pack, i.recipe, rf);
    let (made_opt, refusal): (Option<Made>, J) = match &applied {
        Ok(ap) => match verify_applied(ap, &discovered, i.recipe, i.cards) {
            Ok(m) => (Some(m), J::Null),
            Err(e) => (None, refusal_json(&Refusal::new(Kind::Base, format!("{NOT_READ}: {e}.")))),
        },
        Err(Fail::Refused(r)) => (None, refusal_json(r)),
        Err(Fail::Build(e)) => (None, refusal_json(&Refusal::new(Kind::Base, e.to_string()))),
    };
    let none: Made = Made::default();
    let made: &Made = made_opt.as_ref().unwrap_or(&none);
    let (shown_pack, own_paths): (&[Entry], Option<&[String]>) = match &applied {
        Ok(ap) if made_opt.is_some() => (ap.entries.as_slice(), Some(ap.own.as_slice())),
        _ => (i.pack, None),
    };
    let empty_adds: Adds = Adds::default();
    let empty_own: &[String] = own_paths.unwrap_or(&[]);
    let t: Vec<swing::K> = swing::table();
    let f: Vec<swing::F> = swing::folds();
    let mut lv: Vec<J> = Vec::new();
    let mut swing_error: J = J::Null;
    let mut base_fight: Option<(Level, Ainb)> = None;
    let mut base_swing: Option<(Level, Ainb, bool)> = None;
    let mut valid_graphs: Vec<overview::GraphEntry> = Vec::new();
    for g in &discovered {
        let Ok(base_a) = graph_in(i.pack, &g.path) else {
            continue;
        };
        let sp: String = shown_path_for(g, empty_own, &base_name, &i.recipe.enemy);
        let cur_a: Ainb = graph_in(shown_pack, &sp).unwrap_or_else(|_| base_a.clone());
        match g.role {
            overview::GraphRole::Fight => {
                let mut bf: Level = rule::fight(&base_a, &base_a, i.names, i.cards, &base_name, &empty_adds, base_a.els.len(), &g.title, &g.graph);
                enrich_level(&base_a, &mut bf, i.names, &inst);
                let mut cf: Level = rule::fight(&cur_a, &base_a, i.names, i.cards, &base_name, &made.fight, base_a.els.len(), &g.title, &g.graph);
                enrich_level(&cur_a, &mut cf, i.names, &inst);
                lv.push(level_json(&g.id, &cur_a, &cf, &inst));
                base_fight = Some((bf, base_a));
                valid_graphs.push(g.clone());
            }
            overview::GraphRole::Swing => {
                if swing::fit(&base_a, &t, &f, i.names, i.cards).is_ok() {
                    if let Ok(mut bs) = swing::level(&base_a, &t, &f, i.names, i.cards, &empty_adds, &Set::new(), base_a.els.len(), &g.title, &g.graph) {
                        enrich_level(&base_a, &mut bs, i.names, &inst);
                        base_swing = Some((bs, base_a.clone(), true));
                    }
                    let res: Result<Level, String> = swing::fit_classes(&cur_a, &t, &f)
                        .and_then(|()| swing::level(&cur_a, &t, &f, i.names, i.cards, &made.module, &made.removed, base_a.els.len(), &g.title, &g.graph));
                    match res {
                        Ok(mut cs) => {
                            enrich_level(&cur_a, &mut cs, i.names, &inst);
                            lv.push(level_json(&g.id, &cur_a, &cs, &inst));
                            valid_graphs.push(g.clone());
                        }
                        Err(e) => swing_error = J::from(e.as_str()),
                    }
                } else {
                    let mut bs: Level = rule::fight(&base_a, &base_a, i.names, i.cards, &base_name, &empty_adds, base_a.els.len(), &g.title, &g.graph);
                    enrich_level(&base_a, &mut bs, i.names, &inst);
                    let mut cs: Level = rule::fight(&cur_a, &base_a, i.names, i.cards, &base_name, &made.module, base_a.els.len(), &g.title, &g.graph);
                    enrich_level(&cur_a, &mut cs, i.names, &inst);
                    lv.push(level_json(&g.id, &cur_a, &cs, &inst));
                    base_swing = Some((bs, base_a, false));
                    valid_graphs.push(g.clone());
                }
            }
            _ => {
                let mut cur_lv: Level = rule::fight(&cur_a, &base_a, i.names, i.cards, &base_name, &empty_adds, base_a.els.len(), &g.title, &g.graph);
                enrich_level(&cur_a, &mut cur_lv, i.names, &inst);
                lv.push(level_json(&g.id, &cur_a, &cur_lv, &inst));
                valid_graphs.push(g.clone());
            }
        }
    }
    let bf_ref: Option<(&Level, &Ainb)> = base_fight.as_ref().map(|(l, a)| (l, a));
    let bs_ref: Option<(&Level, &Ainb, bool)> = base_swing.as_ref().map(|(l, a, c)| (l, a, *c));
    top.with("levels", J::Arr(lv))
        .with("overview", overview::json(&fs, i.recipe, &valid_graphs, i.pack))
        .with("action_root", action_root_json(shown_pack, own_paths))
        .with("swing_error", swing_error)
        .with("addable", addable(i))
        .with("behavior_cards", behavior_cards_json(i.pack, i.recipe))
        .with("changes", J::Arr(words::words(i.recipe, &tts_of(bf_ref, bs_ref, i.names), i.cards, &fs).into_iter().map(J::from).collect()))
        .with("refusal", refusal)
}

#[cfg(test)]
mod tests {
    use crate::custom_enemies::pack as pk;
    use std::collections::BTreeSet as Bs;
    use std::path::PathBuf as PB;

    use super::*;
    use crate::fight::recipe::parse;
    use crate::romfs::Romfs;
    use crate::sarc;

    const BASE: &str = "Enemy_Moblin_Club";
    const ENEMY: &str = "Enemy_C_MoblinClub";
    const FIGHT_G: &str = "fight:LandBattle";
    const SWING_G: &str = "action:BasicAttack";

    fn game() -> Option<Romfs> {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return None;
        }
        Some(Romfs::open(&p).unwrap())
    }

    fn pack(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap()
    }

    fn rec(changes: &str) -> Recipe {
        parse(&format!(r#"{{"format": 1, "enemy": "{ENEMY}", "base": "{BASE}", "changes": [{changes}]}}"#)).unwrap()
    }

    fn run(es: &[Entry], r: &Recipe, asb: Option<&[u8]>) -> J {
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        view(&Inputs { pack: es, recipe: r, cards: &c, names: &n, asb }, &mut game().unwrap())
    }

    fn get<'a>(j: &'a J, k: &str) -> &'a J {
        j.get(k).unwrap_or_else(|| panic!("no {k}"))
    }

    fn list<'a>(j: &'a J, k: &str) -> &'a [J] {
        get(j, k).as_arr().unwrap_or_else(|| panic!("{k} is not a list"))
    }

    fn text(j: &J, k: &str) -> String {
        get(j, k).as_str().map_or_else(|| "-".to_string(), str::to_string)
    }

    fn level<'a>(v: &'a J, id: &str) -> &'a J {
        list(v, "levels").iter().find(|l| text(l, "id") == id).unwrap_or_else(|| panic!("no level {id}"))
    }

    fn card<'a>(l: &'a J, title: &str) -> &'a J {
        list(l, "cards").iter().find(|c| text(c, "title") == title).unwrap_or_else(|| panic!("no card {title}"))
    }

    fn to_text(x: &J) -> String {
        let t: String = text(x, "to");
        let lock: &str = if get(x, "locked") != &J::Null { "L" } else if get(x, "edge") == &J::Null { "?" } else { "" };
        format!("{}->{}{}", text(x, "label"), if get(x, "open") == &J::Bool(true) { "OPEN".to_string() } else { t }, lock)
    }

    fn plain(l: &J) -> String {
        let mut s: String = format!("{} {:?} start {}\n", text(l, "id"), text(l, "title"), to_text(get(l, "start")));
        for c in list(l, "cards") {
            let ex: Vec<String> = list(c, "exits").iter().map(to_text).collect();
            let fs: Vec<String> = list(c, "fields")
                .iter()
                .map(|f| format!("{}={}{}{}{}", text(f, "key"), get(f, "value").pretty().trim(), text(f, "unit"), if get(f, "not_tried") == &J::Bool(true) { " NT" } else { "" }, if get(f, "read_only") != &J::Null { " RO" } else { "" }))
                .collect();
            let rm: &str = if get(get(c, "remove"), "ok") == &J::Bool(true) { " rm" } else { "" };
            let op: &str = if get(c, "open") != &J::Null { " open" } else { "" };
            s += format!("  {} [{}] {:?} ({}){}{} exits: {} fields: {}", text(c, "id"), text(c, "kind"), text(c, "title"), text(c, "game_name"), rm, op, ex.join(", "), fs.join(", ")).trim_end();
            s += "\n";
        }
        for f in list(l, "folded") {
            s += &format!("  folded {:?} x{}{}\n", text(f, "name"), get(f, "count").as_i64().unwrap_or(0), if get(f, "no_name") == &J::Bool(true) { " NO NAME" } else { "" });
        }
        s
    }

    fn pin(got: &str, snap: &str) -> Result<(), String> {
        if snap.trim().is_empty() {
            return Err("the snapshot file is empty".to_string());
        }
        let snap: String = snap.replace("\r\n", "\n");
        if got != snap {
            return Err(format!("the snapshot differs\n--- got\n{got}--- file\n{snap}"));
        }
        Ok(())
    }

    fn pinned(got: &str, snap: &str) {
        if let Err(e) = pin(got, snap) {
            panic!("{e}");
        }
    }

    fn index_of(a: &Ainb, r: &J) -> Option<usize> {
        let want: String = format!("{}:{}", text(r, "class"), text(r, "guid"));
        (0..a.els.len()).find(|&i| crate::fight::recipe::label_of(a, i) == want)
    }

    fn land(a: &Ainb, l: &J, adds: &Adds, c: usize, depth: usize) -> Option<String> {
        if c >= a.els.len() || depth > 8 {
            return None;
        }
        if Some(c) == adds.open {
            return Some("-".to_string());
        }
        if let Some(k) = list(l, "cards").iter().find(|k| list(k, "nodes").iter().any(|v| v.as_i64() == Some(c as i64))) {
            return Some(text(k, "id"));
        }
        if a.el_type(c) == 0 && a.el_name(c) == model::END_CLASS {
            return Some("end".to_string());
        }
        if matches!(a.el_type(c), 2 | 3) {
            return model::plugs(a, c).iter().find_map(|q| land(a, l, adds, q.a as usize, depth + 1));
        }
        None
    }

    fn check_exits(a: &Ainb, l: &J) -> Result<usize, String> {
        check_added(a, l, &Adds::default())
    }

    fn check_added(a: &Ainb, l: &J, adds: &Adds) -> Result<usize, String> {
        let mut seen: usize = 0;
        let mut all: Vec<(String, &J)> = vec![("start".to_string(), get(l, "start"))];
        for c in list(l, "cards") {
            for x in list(c, "exits") {
                all.push((format!("{} exit {}", text(c, "id"), text(x, "name")), x));
            }
        }
        for (who, x) in all {
            let edge: &J = get(x, "edge");
            if edge == &J::Null {
                continue;
            }
            let ex: String = edge.get("exit").and_then(J::as_str).unwrap_or_default().to_string();
            let child: Option<usize> = if edge.get("from").is_some() {
                crate::ainb::root(a)
            } else if ex == "+" {
                continue;
            } else if let Some(id) = get(edge, "node").as_str() {
                let p: &crate::fight::apply::Put = adds.cards.iter().find(|p| p.id == id).ok_or_else(|| format!("{who}: no added card {id} in the record"))?;
                p.made.iter().find_map(|&el| model::child_at(a, el, &ex))
            } else {
                let from: usize = index_of(a, get(edge, "node")).ok_or_else(|| format!("{who}: the node of its edge is not in the graph"))?;
                model::child_at(a, from, &ex)
            };
            let got: String = match child {
                None => "-".to_string(),
                Some(c) => land(a, l, adds, c, 0).unwrap_or_else(|| format!("node {c} on no card")),
            };
            if got != text(x, "to") {
                return Err(format!("{who}: the view says it leads to {}, the graph says {got}", text(x, "to")));
            }
            seen += 1;
        }
        Ok(seen)
    }

    fn applied(es: &[Entry], r: &Recipe) -> (Graphs, Made) {
        let ap: crate::fight::apply::Applied = match apply(es, r, &mut game().unwrap()) {
            Ok(a) => a,
            Err(e) => panic!("the recipe was refused: {e}"),
        };
        read_back(&ap, r, &Cards::load().unwrap()).unwrap()
    }

    fn graphs_after(es: &[Entry], r: &Recipe) -> Graphs {
        applied(es, r).0
    }

    fn nodes_of(l: &J) -> Vec<i64> {
        let mut v: Vec<i64> = Vec::new();
        for c in list(l, "cards") {
            v.extend(list(c, "nodes").iter().filter_map(J::as_i64));
        }
        for f in list(l, "folded") {
            v.extend(list(f, "nodes").iter().filter_map(J::as_i64));
        }
        v
    }

    fn base_view() -> Option<(Vec<Entry>, J)> {
        let mut rf: Romfs = game()?;
        let es: Vec<Entry> = pack(&mut rf);
        let v: J = run(&es, &rec(""), None);
        Some((es, v))
    }

    #[test]
    fn the_games_own_fight_and_swing_read_as_cards_exits_and_folded_kinds() {
        let Some((_, v)) = base_view() else { return };
        assert_eq!(get(&v, "refusal"), &J::Null);
        assert_eq!(get(&v, "swing_error"), &J::Null);
        let fight: String = plain(level(&v, "fight"));
        let swing: String = plain(level(&v, "swing"));
        eprintln!("{fight}{swing}");
        pinned(&fight, include_str!("view/fight.snap"));
        pinned(&swing, include_str!("view/swing.snap"));
        for id in ["fight", "swing"] {
            for c in list(level(&v, id), "cards") {
                assert_eq!(get(c, "linked"), &J::Bool(true), "{id} {}", text(c, "id"));
            }
        }
    }

    #[test]
    fn every_exit_of_the_games_own_levels_leads_where_the_graph_itself_says() {
        let Some((es, v)) = base_view() else { return };
        let g: Graphs = graphs_after(&es, &rec(""));
        let (f, s): (usize, usize) = (check_exits(&g.fight, level(&v, "fight")).unwrap(), check_exits(&g.module, level(&v, "swing")).unwrap());
        eprintln!("exits checked against the graph: fight {f}, swing {s}");
        assert_eq!((f, s), (4, 6));
    }

    #[test]
    fn an_empty_snapshot_file_fails_and_so_does_an_exit_that_leads_somewhere_the_graph_does_not() {
        let Some((es, v)) = base_view() else { return };
        let fight: String = plain(level(&v, "fight"));
        assert!(pin(&fight, "").unwrap_err().contains("empty"));
        assert!(pin(&fight, "\n").unwrap_err().contains("empty"));
        assert!(pin(&fight, &fight).is_ok());
        let sel: J = get(card(level(&v, "fight"), "Is Link in front?"), "node").clone();
        let still: J = get(card(level(&v, "fight"), "Stand still"), "node").clone();
        let r: Recipe = rec(&link_text(FIGHT_G, &J::obj().with("node", sel).with("exit", J::from("InsideRange")), &still));
        let other: Graphs = graphs_after(&es, &r);
        let e: String = check_exits(&other.fight, level(&v, "fight")).unwrap_err();
        eprintln!("{e}");
        assert!(e.contains("the graph says"));
    }

    #[test]
    fn feat_a_change_that_changes_nothing_gives_the_page_no_note() {
        let Some((es, v)) = base_view() else { return };
        let sel: J = get(card(level(&v, "fight"), "Is Link in front?"), "node").clone();
        let still: J = get(card(level(&v, "fight"), "Stand still"), "node").clone();
        let one: String = link_text(FIGHT_G, &J::obj().with("node", sel).with("exit", J::from("InsideRange")), &still);
        let r: Recipe = rec(&format!("{one}, {one}"));
        assert_eq!(apply(&es, &r, &mut game().unwrap()).unwrap().notes.len(), 1);
        let w: J = run(&es, &r, None);
        assert_eq!(w.get("notes"), None);
        assert!(!w.to_string().contains("nothing changed"), "{w}");
    }

    #[test]
    fn a_card_taken_out_or_passed_by_is_listed_unlinked_and_every_other_exit_stays() {
        let Some((es, v)) = base_view() else { return };
        let same = |b: &J, n: &J, skip: &[&str]| {
            for c in list(b, "cards").iter().filter(|c| !skip.contains(&text(c, "id").as_str())) {
                let id: String = text(c, "id");
                assert_eq!(get(card_by_id(n, &id), "exits").pretty(), get(c, "exits").pretty(), "exits of {id}");
                assert_eq!(get(card_by_id(n, &id), "linked"), &J::Bool(true), "{id}");
            }
        };
        let (bs, bf): (&J, &J) = (level(&v, "swing"), level(&v, "fight"));
        let wave: String = get(get(card_by_id(bs, "wave"), "remove"), "node").pretty();
        let w: J = run(&es, &rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {wave}}}"#)), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        assert_eq!(get(&w, "swing_error"), &J::Null);
        let ns: &J = level(&w, "swing");
        assert_eq!(list(ns, "cards").len(), list(bs, "cards").len());
        assert_eq!(get(card_by_id(ns, "wave"), "linked"), &J::Bool(false));
        same(bs, ns, &["wave", "all"]);
        let all: &[J] = list(card_by_id(ns, "all"), "exits");
        assert_eq!(all[0].pretty(), list(card_by_id(bs, "all"), "exits")[0].pretty());
        assert_eq!(get(&all[1], "open"), &J::Bool(true));
        assert_eq!(get(get(&all[1], "edge"), "exit"), &J::from("+"));
        assert_eq!(all[2].pretty(), list(card_by_id(bs, "all"), "exits")[2].pretty());
        eprintln!("{}", plain(ns));
        let wait: String = get(get(card_by_id(bs, "wait"), "remove"), "node").pretty();
        let x: J = run(&es, &rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {wait}}}"#)), None);
        assert_eq!(get(&x, "refusal"), &J::Null, "{}", get(&x, "refusal").pretty());
        let ws: &J = level(&x, "swing");
        let gone: &J = card_by_id(ws, "wait");
        assert_eq!(get(gone, "linked"), &J::Bool(false));
        let done: &J = &list(gone, "exits")[0];
        assert_eq!(get(done, "edge"), &J::Null);
        assert_ne!(get(done, "locked"), &J::Null);
        eprintln!("{}", plain(ws));
        let look: &J = card(bf, "Look around");
        let id: String = text(look, "id");
        let next: String = text(&list(look, "exits")[0], "to");
        let (from, edge): (String, J) = list(bf, "cards").iter().flat_map(|c| list(c, "exits").iter().map(move |e| (text(c, "id"), e))).find(|(_, e)| text(e, "to") == id).map(|(c, e)| (c, get(e, "edge").clone())).unwrap();
        let target: J = get(card_by_id(bf, &next), "node").clone();
        let p: J = run(&es, &rec(&link_text(FIGHT_G, &edge, &target)), None);
        assert_eq!(get(&p, "refusal"), &J::Null, "{}", get(&p, "refusal").pretty());
        let nf: &J = level(&p, "fight");
        eprintln!("{from} was the way to {id}, now past it to {next}\n{}", plain(nf));
        assert_eq!(get(card_by_id(nf, &id), "linked"), &J::Bool(false));
        assert_eq!(get(card_by_id(nf, &next), "linked"), &J::Bool(true));
        same(bf, nf, &[id.as_str(), next.as_str(), from.as_str()]);
        let exits_of = |l: &J, c: &str| -> Vec<String> { list(card_by_id(l, c), "exits").iter().filter(|e| text(e, "to") != id && text(e, "to") != next).map(|e| e.pretty()).collect() };
        assert_eq!(exits_of(nf, &from), exits_of(bf, &from));
    }

    #[test]
    fn every_reached_node_is_on_a_card_or_in_a_folded_kind_and_none_is_on_two() {
        let Some((es, v)) = base_view() else { return };
        let mut edited: Option<J> = None;
        let sel: &J = get(card(level(&v, "fight"), "Is Link in front?"), "node");
        let ch: String = format!(r#"{{"op": "set", "in": "{FIGHT_G}", "node": {}, "value": "Range", "to": 0.5}}"#, sel.pretty());
        edited.replace(run(&es, &rec(&ch), None));
        for (name, j) in [("own", &v), ("edited", edited.as_ref().unwrap())] {
            for id in ["fight", "swing"] {
                let l: &J = level(j, id);
                let ns: Vec<i64> = nodes_of(l);
                let set: Bs<i64> = ns.iter().copied().collect();
                let a: Ainb = {
                    let m: String = module_name(&es).unwrap();
                    graph_in(&es, &if id == "fight" { format!("AI/{BASE}_{FIGHT}.actionseq.root.ainb") } else { m }).unwrap()
                };
                let reach: Vec<usize> = all_reached(&a);
                let missing: Vec<usize> = reach.iter().copied().filter(|n| !set.contains(&(*n as i64))).collect();
                assert!(missing.is_empty(), "{name} {id}: reached nodes on no card and in no folded kind: {missing:?}");
                assert_eq!(set.len(), ns.len(), "{name} {id}: a node is listed twice");
                eprintln!("{name} {id}: {} reached nodes, {} listed", reach.len(), set.len());
            }
        }
    }

    fn link_text(graph: &str, edge: &J, to: &J) -> String {
        let from: String = if edge.get("from").is_some() { "\"start\"".to_string() } else { get(edge, "node").pretty() };
        let exit: String = match edge.get("exit") {
            Some(x) => format!(", \"exit\": {}", x.pretty()),
            None => String::new(),
        };
        format!(r#"{{"op": "link", "in": "{graph}", "from": {from}{exit}, "to": {to}}}"#, to = to.pretty())
    }

    #[test]
    fn every_exit_of_the_view_linked_to_another_card_shows_that_link_in_the_view_of_the_result() {
        let Some((es, v)) = base_view() else { return };
        let (mut tried, mut shown, mut refused, mut locked): (usize, usize, usize, usize) = (0, 0, 0, 0);
        for id in ["fight", "swing"] {
            let l: &J = level(&v, id);
            let graph: &str = if id == "fight" { FIGHT_G } else { SWING_G };
            let mut exits: Vec<(String, &J, String)> = vec![("start".to_string(), get(l, "start"), String::new())];
            for c in list(l, "cards") {
                for x in list(c, "exits") {
                    exits.push((text(c, "id"), x, text(x, "name")));
                }
            }
            for (cid, x, name) in exits {
                if get(x, "locked") != &J::Null {
                    locked += 1;
                }
                let edge: &J = get(x, "edge");
                if get(x, "locked") != &J::Null || edge == &J::Null {
                    continue;
                }
                let cards: &[J] = list(l, "cards");
                let mut targets: Vec<(String, J)> = vec![("end".to_string(), J::from("end"))];
                for c in cards.iter().filter(|c| text(c, "id") != cid && text(c, "kind") != "question").take(3) {
                    targets.push((text(c, "id"), get(c, "node").clone()));
                }
                let mut ok: bool = false;
                for (want, to) in targets {
                    tried += 1;
                    let r: Recipe = rec(&link_text(graph, edge, &to));
                    let w: J = run(&es, &r, None);
                    if get(&w, "refusal") != &J::Null {
                        refused += 1;
                        continue;
                    }
                    let nl: &J = level(&w, id);
                    let ex: &J = if cid == "start" { get(nl, "start") } else { list(card_by_id(nl, &cid), "exits").iter().find(|e| text(e, "name") == name).unwrap() };
                    assert_eq!(text(ex, "to"), want, "{id} {cid} exit {name}: after linking to {want} the view says {}", text(ex, "to"));
                    shown += 1;
                    ok = true;
                }
                assert!(ok, "{id} {cid} exit {name}: no link could be made at all");
            }
        }
        eprintln!("{tried} links tried, {shown} shown in the result, {refused} refused by the check, {locked} exits locked with a reason");
        assert!(shown >= 10);
    }

    fn card_by_id<'a>(l: &'a J, id: &str) -> &'a J {
        list(l, "cards").iter().find(|c| text(c, "id") == id).unwrap_or_else(|| panic!("no card {id}"))
    }

    #[test]
    fn an_edited_recipe_shows_its_changes_in_both_levels_and_in_words() {
        let Some((es, v)) = base_view() else { return };
        let sel: String = get(card(level(&v, "fight"), "Is Link in front?"), "node").pretty();
        let still: String = get(card(level(&v, "fight"), "Stand still"), "node").pretty();
        let wait: String = get(get(card_by_id(level(&v, "swing"), "wait"), "remove"), "node").pretty();
        let ch: String = format!(
            r#"{{"op": "set", "in": "{FIGHT_G}", "node": {sel}, "value": "Range", "to": 0.3490658}},
            {{"op": "link", "in": "{FIGHT_G}", "from": {sel}, "exit": "InsideRange", "to": {still}}},
            {{"op": "set", "in": "{SWING_G}", "node": {wait}, "value": "BaseFrameTime", "to": 60}},
            {{"op": "data", "file": "PerceptionReceiverParam", "path": "SightParam/DiscoverAngle", "to": 360}}"#
        );
        let w: J = run(&es, &rec(&ch), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let fight: String = plain(level(&w, "fight"));
        let swing: String = plain(level(&w, "swing"));
        let words: Vec<String> = list(&w, "changes").iter().map(|x| x.as_str().unwrap().to_string()).collect();
        let curated_names: Bs<&str> = OV_VALUES.iter().map(|v| v.1).collect();
        let vals: String = ov_values(&w)
            .iter()
            .filter(|(_, x)| curated_names.contains(text(x, "name").as_str()))
            .map(|(_, x)| format!("{}={} (was {}) changed={}", text(x, "name"), get(x, "value").pretty(), get(x, "base").pretty(), get(x, "changed").pretty()))
            .collect::<Vec<String>>()
            .join("\n");
        eprintln!("{fight}{swing}{}\n{vals}", words.join("\n"));
        pinned(&format!("{fight}{swing}{}\n{vals}\n", words.join("\n")), include_str!("view/edited.snap"));
        let g: Graphs = graphs_after(&es, &rec(&ch));
        eprintln!("exits checked against the edited graph: fight {}, swing {}", check_exits(&g.fight, level(&w, "fight")).unwrap(), check_exits(&g.module, level(&w, "swing")).unwrap());
    }

    const CLUB: &str = include_str!("../../../../data/behaviors/Enemy_C_MoblinClub.json");

    fn exit_to<'a>(c: &'a J, to: &str) -> Option<&'a J> {
        list(c, "exits").iter().find(|x| text(x, "to") == to)
    }

    #[test]
    fn feat_the_club_moblin_recipe_shows_both_added_cards_of_his_swing_with_the_exits_that_lead_to_them() {
        let Some((es, _)) = base_view() else { return };
        let r: Recipe = parse(CLUB).unwrap();
        let w: J = run(&es, &r, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        assert_eq!(get(&w, "swing_error"), &J::Null);
        let (fight, swing): (String, String) = (plain(level(&w, "fight")), plain(level(&w, "swing")));
        let words: Vec<String> = list(&w, "changes").iter().map(|x| x.as_str().unwrap().to_string()).collect();
        eprintln!("{fight}{swing}{}", words.join("\n"));
        pinned(&format!("{fight}{swing}{}\n", words.join("\n")), include_str!("view/club.snap"));
        let s: &J = level(&w, "swing");
        for (id, card) in [("follow", "face_home"), ("turn", "turn_while")] {
            let c: &J = card_by_id(s, id);
            assert_eq!((text(c, "card"), get(c, "linked")), (card.to_string(), &J::Bool(true)), "{id}");
            assert_eq!(get(c, "node"), &J::from(id));
            let from: Vec<String> = list(s, "cards").iter().filter(|k| exit_to(k, id).is_some()).map(|k| text(k, "id")).collect();
            assert_eq!(from.len(), 1, "{id} is led to from {from:?}");
        }
        let (g, m): (Graphs, Made) = applied(&es, &r);
        let (f, n): (usize, usize) = (check_added(&g.fight, level(&w, "fight"), &m.fight).unwrap(), check_added(&g.module, s, &m.module).unwrap());
        eprintln!("exits checked against the graph: fight {f}, swing {n}");
        assert!(n >= 8, "{n}");
        let fed: Vec<String> = ["fight", "swing"].iter().flat_map(|l| list(level(&w, l), "cards").iter().flat_map(|c| list(c, "fields").iter().filter(|f| text(f, "read_only").starts_with("Another card feeds")).map(|f| format!("{} {} {}", text(c, "id"), text(f, "key"), text(f, "read_only"))).collect::<Vec<String>>())).collect();
        eprintln!("fed values on cards: {fed:?}");
        let set_on_fed: usize = list(s, "cards").iter().flat_map(|c| list(c, "fields").iter()).filter(|f| get(f, "set").get("node").and_then(|n| n.get("guid")).and_then(J::as_str) == Some("a5c3ad6bc7bb2e4b9195a2ddcd58b2e4")).count();
        assert_eq!(set_on_fed, 0, "the fed Vector of the HomeForwardDir setter is offered for editing");
        assert!(words.iter().any(|w| w.contains("now comes from the new card \u{201c}Shockwave follows facing\u{201d}")), "{words:?}");
    }

    #[test]
    fn feat_an_added_card_nothing_leads_to_is_listed_unlinked_in_the_fight_and_in_the_swing() {
        let Some((es, _)) = base_view() else { return };
        let r: Recipe = rec(&format!(r#"{{"op": "add", "in": "{FIGHT_G}", "id": "still", "card": "stand_still"}}, {{"op": "add", "in": "{SWING_G}", "id": "turn", "card": "turn_while"}}"#));
        let w: J = run(&es, &r, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        for (l, id) in [("fight", "still"), ("swing", "turn")] {
            let c: &J = card_by_id(level(&w, l), id);
            assert_eq!(get(c, "linked"), &J::Bool(false), "{l} {id}");
            assert!(list(level(&w, l), "cards").iter().all(|k| exit_to(k, id).is_none()), "{l}: an exit leads to {id}");
        }
        let (g, m): (Graphs, Made) = applied(&es, &r);
        check_added(&g.fight, level(&w, "fight"), &m.fight).unwrap();
        check_added(&g.module, level(&w, "swing"), &m.module).unwrap();
    }

    #[test]
    fn feat_one_child_taken_out_and_one_added_in_the_same_at_the_same_time_every_exit_leads_where_the_graph_says() {
        let Some((es, v)) = base_view() else { return };
        let all: &J = card_by_id(level(&v, "swing"), "all");
        let wave: String = get(get(card_by_id(level(&v, "swing"), "wave"), "remove"), "node").pretty();
        let r: Recipe = rec(&format!(
            r#"{{"op": "remove", "in": "{SWING_G}", "node": {wave}}},
            {{"op": "add", "in": "{SWING_G}", "id": "turn", "card": "turn_while"}},
            {{"op": "link", "in": "{SWING_G}", "from": {}, "exit": "+", "to": "turn"}}"#,
            get(all, "node").pretty()
        ));
        let w: J = run(&es, &r, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let s: &J = level(&w, "swing");
        eprintln!("{}", plain(s));
        let ex: Vec<String> = list(card_by_id(s, "all"), "exits").iter().map(to_text).collect();
        assert_eq!(ex, ["a->clip", "b->OPEN", "c->turn", "done->afterL"]);
        assert_eq!(get(card_by_id(s, "wave"), "linked"), &J::Bool(false));
        assert_eq!(get(card_by_id(s, "turn"), "linked"), &J::Bool(true));
        let (g, m): (Graphs, Made) = applied(&es, &r);
        eprintln!("exits checked: {}", check_added(&g.module, s, &m.module).unwrap());
    }

    #[test]
    fn feat_an_exit_of_an_added_card_nobody_linked_is_open_not_end_and_can_be_linked() {
        let Some((es, v)) = base_view() else { return };
        let still: J = get(card(level(&v, "fight"), "Stand still"), "node").clone();
        let r: Recipe = rec(&format!(r#"{{"op": "add", "in": "{FIGHT_G}", "id": "q", "card": "in_front"}}"#));
        let w: J = run(&es, &r, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let q: &J = card_by_id(level(&w, "fight"), "q");
        eprintln!("{}", plain(level(&w, "fight")));
        let ex: &[J] = list(q, "exits");
        assert_eq!(ex.len(), 2);
        for x in ex {
            assert_eq!((get(x, "to"), get(x, "open")), (&J::Null, &J::Bool(true)), "{}", x.pretty());
            assert_eq!(get(get(x, "edge"), "node"), &J::from("q"));
        }
        let (g, m): (Graphs, Made) = applied(&es, &r);
        check_added(&g.fight, level(&w, "fight"), &m.fight).unwrap();
        let linked: Recipe = rec(&format!(r#"{{"op": "add", "in": "{FIGHT_G}", "id": "q", "card": "in_front"}}, {}"#, link_text(FIGHT_G, get(&ex[0], "edge"), &still)));
        let l: J = run(&es, &linked, None);
        assert_eq!(get(&l, "refusal"), &J::Null, "{}", get(&l, "refusal").pretty());
        let x: &J = &list(card_by_id(level(&l, "fight"), "q"), "exits")[0];
        assert_eq!(text(x, "to"), text(card(level(&l, "fight"), "Stand still"), "id"));
        let (g, m): (Graphs, Made) = applied(&es, &linked);
        check_added(&g.fight, level(&l, "fight"), &m.fight).unwrap();
    }

    #[test]
    fn feat_a_changed_graph_that_cannot_be_read_back_says_so_instead_of_showing_his_own_fight() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let r: Recipe = parse(CLUB).unwrap();
        let mut ap: crate::fight::apply::Applied = apply(&es, &r, &mut rf).unwrap();
        let c: Cards = Cards::load().unwrap();
        assert!(read_back(&ap, &r, &c).is_ok());
        ap.module_adds.cards[0].els.insert("forward".to_string(), 0);
        let e: String = read_back(&ap, &r, &c).err().unwrap();
        assert!(e.contains("is not a"), "{e}");
        ap.own.retain(|n| !n.ends_with(FIGHT_END));
        let e: String = read_back(&ap, &r, &c).err().unwrap();
        assert!(e.contains("not among the files made"), "{e}");
    }

    #[test]
    fn a_recipe_with_a_bad_node_or_graph_shows_the_refusal_and_still_shows_the_cards() {
        let Some((es, v)) = base_view() else { return };
        let bad: J = run(&es, &rec(&format!(r#"{{"op": "remove", "in": "{FIGHT_G}", "node": {{"class": "Sequential", "guid": "00000000000000000000000000000000"}}}}"#)), None);
        assert_eq!(text(get(&bad, "refusal"), "kind"), "no_match");
        assert_eq!(get(get(&bad, "refusal"), "change"), &J::Int(0));
        assert_eq!(list(&bad, "levels").len(), list(&v, "levels").len());
        let both: J = run(&es, &rec(&format!(r#"{{"op": "link", "in": "reaction:Burn", "from": "start", "to": "end"}}"#)), None);
        assert_eq!(text(get(&both, "refusal"), "kind"), "graph");
        assert_eq!(list(&both, "levels").len(), list(&v, "levels").len());
        assert_eq!(plain(level(&both, "fight")), plain(level(&v, "fight")));
        let offered: Vec<String> = list(get(&v, "addable"), "cards").iter().map(|c| text(c, "card")).collect();
        assert!(offered.contains(&"face_home".to_string()) && offered.contains(&"turn_while".to_string()), "{offered:?}");
    }

    #[test]
    fn no_field_without_a_tried_value_lacks_the_not_tried_tag_and_only_the_two_tried_values_are_not_tagged() {
        let Some((es, v)) = base_view() else { return };
        let mut n: usize = 0;
        let mut yes: Vec<String> = Vec::new();
        for id in ["fight", "swing"] {
            for c in list(level(&v, id), "cards") {
                for f in list(c, "fields") {
                    n += 1;
                    let (t, nt): (String, bool) = (text(f, "tried"), get(f, "not_tried") == &J::Bool(true));
                    assert_eq!(nt, t == "no", "{} {}: tried {t}, not_tried {nt}", text(c, "title"), text(f, "key"));
                    if t == "yes" {
                        yes.push(format!("{}.{}", text(c, "id"), text(f, "key")));
                    }
                }
            }
        }
        for (_, r) in ov_values(&v) {
            let want: bool = !matches!(text(r, "name").as_str(), "Max HP" | "Sight distance");
            assert_eq!(get(r, "not_tried"), &J::Bool(want), "{}", text(r, "name"));
        }
        let cs: Cards = Cards::load().unwrap();
        let tried: usize = cs.cards.iter().flat_map(|c| c.fields.iter()).filter(|f| f.tried != crate::fight::cards::Tried::No).count();
        for c in list(get(&v, "addable"), "cards") {
            for f in list(c, "fields") {
                let t: &crate::fight::cards::Field = cs.card(&text(c, "card")).unwrap().field(&text(f, "key")).unwrap();
                assert_eq!(get(f, "not_tried") == &J::Bool(true), t.tried == crate::fight::cards::Tried::No, "{} {}", text(c, "card"), text(f, "key"));
                n += 1;
            }
        }
        eprintln!("{n} fields checked, tried in the cards file: {tried}, tried on the graph cards: {yes:?}");
        assert_eq!(tried, 6);
        assert!(yes.iter().all(|y| y.ends_with(".angle") || y.ends_with(".clip") || y.ends_with(".distance")), "{yes:?}");
        assert!(es.len() > 5);
    }

    #[test]
    fn the_cards_he_can_add_say_which_he_can_use_and_why_not_and_the_reasons_of_read_only_fields_differ() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let asb: Vec<u8> = rf.read_zs("AS/Enemy_Moblin_Club.root.asb.zs").unwrap();
        let v: J = run(&es, &rec(""), Some(&asb));
        let cards: &[J] = list(get(&v, "addable"), "cards");
        let usable: Vec<(String, bool)> = cards.iter().map(|c| (text(c, "card"), get(c, "usable") == &J::Bool(true))).collect();
        eprintln!("{usable:?}");
        assert_eq!(usable.iter().filter(|u| !u.1).map(|u| u.0.as_str()).collect::<Vec<&str>>(), ["run_to_link", "walk_to_link"]);
        let run_c: &J = cards.iter().find(|c| text(c, "card") == "run_to_link").unwrap();
        assert!(text(run_c, "reason").contains(NO_ANIMATION), "{}", text(run_c, "reason"));
        let turn: &J = cards.iter().find(|c| text(c, "card") == "turn_to_link").unwrap();
        let speed: &J = list(turn, "fields").iter().find(|f| text(f, "key") == "speed").unwrap();
        assert_eq!(text(speed, "read_only"), fields::WHY_NO_EFFECT);
        let stop: &J = list(run_c, "fields").iter().find(|f| text(f, "key") == "stop_distance").unwrap();
        assert_eq!(get(stop, "read_only"), &J::Null);
        assert_eq!(get(get(&v, "addable"), "checked_animations"), &J::Bool(true));
        let n: Names = Names::load().unwrap();
        let c: Cards = Cards::load().unwrap();
        let run_t: &Tc = c.card("run_to_link").unwrap();
        let f: &crate::fight::cards::Field = run_t.field("speed").unwrap();
        let d: Fd = fields::of_field(&Ainb::parse(&es.iter().find(|e| e.name == format!("AI/{BASE}_{FIGHT}.actionseq.root.ainb")).unwrap().data).unwrap(), &n, f, None, run_t, false).unwrap();
        assert_eq!(d.read_only.as_deref(), Some(fields::WHY_ACTION));
        let m: String = module_name(&es).unwrap();
        let a: Ainb = graph_in(&es, &m).unwrap();
        match fields::read(&a, 74, crate::fight::cards::FieldSlot::Input, "F32", crate::fight::cards::Type::F32) {
            fields::Got::Fed(s) => assert_eq!(s, 16),
            _ => panic!("the side picker's number is fed by another node"),
        }
        let fa: Ainb = graph_in(&es, &format!("AI/{BASE}_{FIGHT}.actionseq.root.ainb")).unwrap();
        assert!(matches!(fields::read(&fa, 5, crate::fight::cards::FieldSlot::Input, "Range", crate::fight::cards::Type::F32), fields::Got::Param));
    }

    fn module_of(es: &[Entry]) -> Ainb {
        graph_in(es, &module_name(es).unwrap()).unwrap()
    }

    fn says(v: &J, id: &str) -> String {
        text(card_by_id(level(v, "swing"), id), "says")
    }

    #[test]
    fn bug_after_until_the_shockwave_ends_is_taken_out_its_at_the_same_time_leads_on_to_wait() {
        let Some((es, v)) = base_view() else { return };
        let past: String = get(get(card_by_id(level(&v, "swing"), "past"), "remove"), "node").pretty();
        let w: J = run(&es, &rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {past}}}"#)), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let s: &J = level(&w, "swing");
        eprintln!("{}", plain(s));
        let a: Vec<String> = list(card_by_id(s, "after"), "exits").iter().map(to_text).collect();
        assert_eq!(a, ["a->wait", "b->still", "done->endL"]);
        assert_eq!(get(card_by_id(s, "past"), "linked"), &J::Bool(false));
        assert_eq!(list(card_by_id(s, "past"), "exits").iter().map(to_text).collect::<Vec<String>>(), ["done->OPENL"]);
        let (g, m): (Graphs, Made) = applied(&es, &rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {past}}}"#)));
        check_added(&g.module, s, &m.module).unwrap();
    }

    fn exit_done<'a>(s: &'a J, id: &str) -> &'a J {
        list(card_by_id(s, id), "exits").iter().find(|e| text(e, "name") == "done").unwrap()
    }

    #[test]
    fn bug_after_the_second_at_the_same_time_is_taken_out_the_first_ends_the_swing() {
        let Some((es, v)) = base_view() else { return };
        let after: String = get(get(card_by_id(level(&v, "swing"), "after"), "remove"), "node").pretty();
        let w: J = run(&es, &rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {after}}}"#)), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let s: &J = level(&w, "swing");
        eprintln!("{}", plain(s));
        assert_eq!(to_text(exit_done(s, "all")), "done->endL");
        assert!(exit_done(s, "all").pretty().contains("starts the swing again"));
        assert_eq!(to_text(exit_done(s, "after")), "done->OPENL");
        assert_eq!(get(card_by_id(s, "after"), "linked"), &J::Bool(false));
    }

    #[test]
    fn bug_a_swing_whose_repeat_is_off_is_not_said_to_start_again() {
        let Some((es, v)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        for (j, want) in [(&v, true), (&club, false)] {
            let s: &J = level(j, "swing");
            assert_eq!(exit_done(s, "after").pretty().contains("starts the swing again"), want);
            assert_eq!(s.pretty().contains("Repeats the swing until the fight graph takes over."), want);
        }
    }

    #[test]
    fn feat_after_each_remove_the_swing_offers_every_exit_leads_where_the_graph_says() {
        let Some((es, v)) = base_view() else { return };
        let mut done: Vec<String> = Vec::new();
        for c in list(level(&v, "swing"), "cards").iter().filter(|c| get(get(c, "remove"), "ok") == &J::Bool(true)) {
            let r: Recipe = rec(&format!(r#"{{"op": "remove", "in": "{SWING_G}", "node": {}}}"#, get(get(c, "remove"), "node").pretty()));
            let w: J = run(&es, &r, None);
            assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
            let (g, m): (Graphs, Made) = applied(&es, &r);
            let n: usize = check_added(&g.module, level(&w, "swing"), &m.module).unwrap_or_else(|e| panic!("after removing {}: {e}", text(c, "id")));
            done.push(format!("{} ({n} exits)", text(c, "id")));
        }
        eprintln!("removed one at a time: {done:?}");
        assert_eq!(done.len(), 7, "{done:?}");
    }

    #[test]
    fn bug_an_added_card_last_in_a_swing_row_shows_what_follows_that_row() {
        let Some((es, _)) = base_view() else { return };
        let a: Ainb = module_of(&es);
        for (row, want) in [(4, "after"), (68, "end")] {
            let r: Recipe = rec(&format!(r#"{{"op": "add", "in": "{SWING_G}", "id": "x", "card": "wait_frames"}}, {{"op": "link", "in": "{SWING_G}", "from": {}, "exit": "+", "to": "x"}}"#, model::ref_json(&a, row).pretty()));
            let w: J = run(&es, &r, None);
            assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
            let s: &J = level(&w, "swing");
            eprintln!("row {row}:\n{}", plain(s));
            let x: &J = list(card_by_id(s, "x"), "exits").iter().find(|e| text(e, "name") == "done").unwrap();
            assert_eq!(text(x, "to"), want, "row {row}: {}", x.pretty());
            assert_eq!(get(x, "open"), &J::Bool(false), "row {row}");
            assert_eq!(get(card_by_id(s, "x"), "linked"), &J::Bool(true), "row {row}");
            let (g, m): (Graphs, Made) = applied(&es, &r);
            check_added(&g.module, s, &m.module).unwrap();
        }
    }

    #[test]
    fn bug_a_turn_speed_seen_above_its_setting_is_not_called_ignored() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let v: J = run(&es, &rec(""), None);
        let turn: &J = list(get(&v, "addable"), "cards").iter().find(|c| text(c, "card") == "turn_to_link").unwrap();
        let speed: String = text(list(turn, "fields").iter().find(|f| text(f, "key") == "speed").unwrap(), "read_only");
        eprintln!("offered card: {speed}");
        assert_eq!(speed, fields::WHY_NO_EFFECT);
        let (n, c): (Names, Cards) = (Names::load().unwrap(), Cards::load().unwrap());
        let t: &Tc = c.card("turn_to_link").unwrap();
        let fa: Ainb = graph_in(&es, &format!("AI/{BASE}_{FIGHT}.actionseq.root.ainb")).unwrap();
        let d: Fd = fields::of_field(&fa, &n, t.field("speed").unwrap(), None, t, false).unwrap();
        eprintln!("placed card: {:?}", d.read_only);
        assert_eq!(d.read_only.as_deref(), Some(fields::WHY_ACTION));
    }

    #[test]
    fn feat_pick_the_swing_says_which_swing_his_row_now_runs() {
        let Some((es, v)) = base_view() else { return };
        let a: Ainb = module_of(&es);
        assert_eq!(says(&v, "pick"), "1 of 9 by side and distance");
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        assert_eq!(says(&club, "pick"), "Always the middle swing");
        let side: J = run(&es, &rec(&format!(r##"{{"op": "link", "in": "{SWING_G}", "from": {}, "exit": "#1", "to": {}}}"##, model::ref_json(&a, 4).pretty(), model::ref_json(&a, 32).pretty())), None);
        assert_eq!(get(&side, "refusal"), &J::Null, "{}", get(&side, "refusal").pretty());
        assert_eq!(says(&side, "pick"), "Always the same part of the choice");
        let words: Vec<String> = list(&side, "changes").iter().map(|x| x.as_str().unwrap().to_string()).collect();
        eprintln!("{} / {} / {}\n{words:?}", says(&v, "pick"), says(&club, "pick"), says(&side, "pick"));
        assert!(!words[0].contains("middle"), "{words:?}");
    }

    #[test]
    fn feat_an_in_front_angle_of_half_a_turn_or_more_reads_any_direction_and_keeps_its_value() {
        let Some((es, v)) = base_view() else { return };
        let angle = |j: &J| -> J { list(card(level(j, "fight"), "Is Link in front?"), "fields").iter().find(|f| text(f, "key") == "angle").unwrap().clone() };
        assert_eq!(get(&angle(&v), "note"), &J::Null);
        let mut seen: Vec<String> = Vec::new();
        for (rad, any) in [(3.0, false), (3.1416, true), (999.0, true)] {
            let sel: String = get(card(level(&v, "fight"), "Is Link in front?"), "node").pretty();
            let w: J = run(&es, &rec(&format!(r#"{{"op": "set", "in": "{FIGHT_G}", "node": {sel}, "value": "Range", "to": {rad}}}"#)), None);
            let f: J = angle(&w);
            let line: String = list(&w, "changes")[0].as_str().unwrap().to_string();
            seen.push(format!("{rad} rad: {} {} / {line}", get(&f, "value").pretty(), text(&f, "note")));
            assert_eq!(get(&f, "note") == &J::from(fields::ANY_WAY), any, "{rad}");
            assert_eq!(line.ends_with("angle set to any direction."), any, "{line}");
            assert!(get(&f, "value").as_f64().is_some_and(|d| (d - rad * 180.0 / std::f64::consts::PI).abs() < 0.01), "{}", f.pretty());
        }
        eprintln!("{seen:#?}");
    }

    #[test]
    fn feat_the_club_moblin_change_lines_name_what_each_change_does() {
        let Some((es, _)) = base_view() else { return };
        let w: J = run(&es, &parse(CLUB).unwrap(), None);
        let words: Vec<String> = list(&w, "changes").iter().map(|x| x.as_str().unwrap().to_string()).collect();
        eprintln!("{}", words.join("\n"));
        for want in [
            "In the fight: \u{201c}Is Link in front?\u{201d}, angle set to any direction.",
            "In the fight: \u{201c}Is Link in front?\u{201d}, include weapon reach set to off.",
            "In the swing: the shockwave's direction now comes from the new card \u{201c}Shockwave follows facing\u{201d}.",
            "In the swing: the shockwave's direction, only once set to off.",
            "In the swing: the repeat of the swing set to off.",
            "In the swing: \u{201c}Pick the swing\u{201d} is now always the middle swing.",
        ] {
            assert!(words.iter().any(|x| x == want), "missing: {want}");
        }
    }

    #[test]
    fn the_swing_description_fails_when_the_graph_no_longer_fits_it() {
        let Some(mut rf) = game() else { return };
        let es: Vec<Entry> = pack(&mut rf);
        let a: Ainb = graph_in(&es, &module_name(&es).unwrap()).unwrap();
        let n: Names = Names::load().unwrap();
        let c: Cards = Cards::load().unwrap();
        let (t, f): (Vec<swing::K>, Vec<swing::F>) = (swing::table(), swing::folds());
        swing::fit(&a, &t, &f, &n, &c).unwrap();
        let mut t1: Vec<swing::K> = t.clone();
        t1[2].class = "ExecuteGenericCounter";
        assert!(swing::fit(&a, &t1, &f, &n, &c).unwrap_err().contains("clip"));
        let mut t2: Vec<swing::K> = t.clone();
        t2[1].kids.reverse();
        assert!(swing::fit(&a, &t2, &f, &n, &c).unwrap_err().contains("exit"));
        let mut f1: Vec<swing::F> = f.clone();
        f1[0].root = 3;
        assert!(swing::fit(&a, &t, &f1, &n, &c).unwrap_err().contains("Guard"));
        let mut t3: Vec<swing::K> = t.clone();
        t3[0].entry = 9999;
        assert!(swing::fit(&a, &t3, &f, &n, &c).is_err());
    }

    fn texts(j: &J, at: &str, out: &mut Vec<(String, String)>) {
        match j {
            J::Obj(kv) => {
                for (k, x) in kv {
                    match x.as_str() {
                        Some(s) if k == "says" || k == "note" || k == "source" => out.push((format!("{at}/{k}"), s.to_string())),
                        _ => texts(x, &format!("{at}/{k}"), out),
                    }
                }
            }
            J::Arr(xs) => xs.iter().enumerate().for_each(|(i, x)| texts(x, &format!("{at}/{i}"), out)),
            _ => {}
        }
    }

    fn hex_word(s: &str) -> bool {
        s.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.len() >= 7 && w.chars().all(|c| c.is_ascii_hexdigit()) && w.chars().any(|c| c.is_ascii_digit()))
    }

    #[test]
    fn feat_no_sentence_or_note_on_the_page_holds_a_value_slot_or_a_commit() {
        let Some(mut rf) = game() else { return };
        stats::ensure_loaded(&mut rf);
        let Some((es, v)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        let mut all: Vec<(String, String)> = Vec::new();
        texts(&v, "base", &mut all);
        texts(&club, "club", &mut all);
        let bad: Vec<&(String, String)> = all.iter().filter(|(k, s)| k.ends_with("/source") || s.contains('{') || hex_word(s)).collect();
        eprintln!("{} sentences and notes checked, {} bad: {bad:#?}", all.len(), bad.len());
        assert!(all.len() > 40 && all.iter().any(|(k, _)| k.ends_with("/note")), "{}", all.len());
        assert!(bad.is_empty());
        assert!(hex_word("Built in 5081b4b2") && !hex_word("frames 16.5 to 20.2"));
    }

    fn addable_card<'a>(v: &'a J, id: &str) -> &'a J {
        list(get(v, "addable"), "cards").iter().find(|c| text(c, "card") == id).unwrap_or_else(|| panic!("no addable {id}"))
    }

    #[test]
    fn feat_turn_while_doing_this_says_its_own_frames_placed_and_offered() {
        let Some((es, v)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        let placed: String = text(card(level(&club, "swing"), "Turn while doing this"), "says");
        let offered: String = text(addable_card(&v, "turn_while"), "says");
        eprintln!("placed: {placed} / offered: {offered}");
        assert_eq!(placed, "Toward Link, from frame 21 to frame 48");
        assert_eq!(offered, "Toward Link, from frame 21 to frame 48");
    }

    #[test]
    fn feat_shockwave_follows_his_facing_says_what_it_does_without_frames() {
        let Some((es, _)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        let s: String = text(card(level(&club, "swing"), "Shockwave follows facing"), "says");
        eprintln!("{s}");
        assert_eq!(s, FOLLOW);
    }

    #[test]
    fn feat_is_link_in_front_says_any_direction_with_no_number_and_its_angle_otherwise() {
        let Some((es, v)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        let any: String = text(card(level(&club, "fight"), "Is Link in front?"), "says");
        let offered: String = text(addable_card(&v, "in_front"), "says");
        let sel: String = get(card(level(&v, "fight"), "Is Link in front?"), "node").pretty();
        let w: J = run(&es, &rec(&format!(r#"{{"op": "set", "in": "{FIGHT_G}", "node": {sel}, "value": "Range", "to": 0.5}}"#)), None);
        let narrow: String = text(card(level(&w, "fight"), "Is Link in front?"), "says");
        let own: String = text(card(level(&v, "fight"), "Is Link in front?"), "says");
        eprintln!("any: {any} / offered: {offered} / 0.5 rad: {narrow} / his file: {own}");
        assert_eq!(any, fields::ANY_WAY);
        assert_eq!(own, "True when Link is within the set angle of facing direction");
        assert_eq!(offered, "True when Link is within 10\u{b0} of facing direction");
        assert_eq!(narrow, "True when Link is within 28.6479\u{b0} of facing direction");
    }

    #[test]
    fn feat_the_blend_field_has_a_plain_name_and_turn_while_notes_say_what_was_played() {
        let Some((es, v)) = base_view() else { return };
        let club: J = run(&es, &parse(CLUB).unwrap(), None);
        let fs: &[J] = list(card(level(&club, "swing"), "Turn while doing this"), "fields");
        let names: Vec<String> = fs.iter().map(|f| text(f, "name")).collect();
        let offered: Vec<String> = list(addable_card(&v, "turn_to_link"), "fields").iter().map(|f| text(f, "name")).collect();
        eprintln!("{names:?} / {offered:?}");
        assert_eq!(names, ["From", "To", "Speed", "Turn blend ratio"]);
        assert!(offered.contains(&"Turn blend ratio".to_string()) && !offered.contains(&"Lerp".to_string()), "{offered:?}");
        for f in fs {
            let n: String = text(f, "note");
            let k: String = text(f, "key");
            if k == "speed" {
                assert!(n.contains("720\u{b0}/s"), "{n}");
                assert_eq!(get(f, "not_tried"), &J::Bool(false), "{k}");
            } else {
                assert!(n.contains("Played on 16 Dec as From 21, To 48, Speed 115\u{b0}/s and Turn blend ratio 0.15"), "{n}");
                assert_eq!(get(f, "not_tried"), &J::Bool(true), "{k}");
            }
        }
    }

    #[test]
    fn bug_leading_the_start_to_an_added_card_drops_what_his_fight_runs_beside_it() {
        let Some((es, v)) = base_view() else { return };
        let edge: &J = get(get(level(&v, "fight"), "start"), "edge");
        let ch: String = format!(
            r#"{{"op": "add", "in": "{FIGHT_G}", "id": "near", "card": "close"}}, {},
            {{"op": "link", "in": "{FIGHT_G}", "from": "near", "exit": "InsideRange", "to": "end"}},
            {{"op": "link", "in": "{FIGHT_G}", "from": "near", "exit": "OutsideRange", "to": "end"}}"#,
            link_text(FIGHT_G, edge, &J::from("near"))
        );
        let w: J = run(&es, &rec(&ch), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let g: Graphs = graphs_after(&es, &rec(&ch));
        let set: usize = g.fight.find_els("ExecuteBlackboardSetF32")[0];
        let runs: bool = crate::fight::apply::reached(&g.fight)[set];
        eprintln!("start edge {}, TargetAngle setter element {set} still runs: {runs}", edge.pretty().replace('\n', " "));
        assert!(runs, "leading the start to the added card dropped element {set}");
        assert_eq!(text(get(level(&w, "fight"), "start"), "to"), "near");
        let words: Vec<String> = list(&w, "changes").iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert!(words.iter().any(|x| x.contains("the start now leads to the new card \u{201c}Is Link close?\u{201d}")), "{words:?}");
    }

    #[test]
    fn feat_the_start_edge_is_the_start_itself_when_nothing_is_folded_before_the_first_card() {
        let Some((es, v)) = base_view() else { return };
        let first: J = get(card_by_id(level(&v, "fight"), &text(get(level(&v, "fight"), "start"), "to")), "node").clone();
        let r: Recipe = rec(&format!(r#"{{"op": "link", "in": "{FIGHT_G}", "from": "start", "to": {}}}"#, first.pretty()));
        let w: J = run(&es, &r, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        assert_eq!(get(get(get(level(&w, "fight"), "start"), "edge"), "from"), &J::from("start"));
        assert_eq!(get(get(level(&v, "swing"), "start"), "edge"), &J::Null);
        let g: Graphs = graphs_after(&es, &r);
        eprintln!("exits checked: {}", check_exits(&g.fight, level(&w, "fight")).unwrap());
    }

    fn added_first(v: &J) -> String {
        let edge: &J = get(get(level(v, "fight"), "start"), "edge");
        let front: String = get(card(level(v, "fight"), "Is Link in front?"), "node").pretty();
        format!(
            r#"{{"op": "add", "in": "{FIGHT_G}", "id": "near", "card": "close"}}, {},
            {{"op": "link", "in": "{FIGHT_G}", "from": "near", "exit": "InsideRange", "to": {front}}},
            {{"op": "link", "in": "{FIGHT_G}", "from": "near", "exit": "OutsideRange", "to": "end"}}"#,
            link_text(FIGHT_G, edge, &J::from("near"))
        )
    }

    #[test]
    fn bug_the_only_card_a_folded_group_runs_is_not_offered_for_taking_out_and_says_to_link_past_it() {
        let Some((es, v)) = base_view() else { return };
        let first: String = added_first(&v);
        let w: J = run(&es, &rec(&first), None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let front: String = text(card(level(&v, "fight"), "Is Link in front?"), "id");
        for (j, id) in [(&v, front.as_str()), (&w, "near")] {
            let rm: &J = get(card_by_id(level(j, "fight"), id), "remove");
            eprintln!("{id}: {}", rm.pretty());
            assert_eq!((get(rm, "ok"), text(rm, "reason")), (&J::Bool(false), crate::fight::apply::ALONE.to_string()), "{id}");
        }
        let r: J = run(&es, &rec(&format!(r#"{first}, {{"op": "remove", "in": "{FIGHT_G}", "node": "near"}}"#)), None);
        assert_eq!(text(get(&r, "refusal"), "text"), crate::fight::apply::ALONE);
    }

    #[test]
    fn feat_every_card_offered_for_taking_out_leaves_a_fight_that_still_runs_an_action() {
        let Some((es, v)) = base_view() else { return };
        let mut done: Vec<String> = Vec::new();
        for (name, pre) in [("own", String::new()), ("added first", format!("{}, ", added_first(&v)))] {
            let shown: J = run(&es, &rec(pre.trim_end_matches(", ")), None);
            assert_eq!(get(&shown, "refusal"), &J::Null, "{name}");
            for (id, g) in [("fight", FIGHT_G), ("swing", SWING_G)] {
                for c in list(level(&shown, id), "cards").iter().filter(|c| get(get(c, "remove"), "ok") == &J::Bool(true)) {
                    let w: J = run(&es, &rec(&format!(r#"{pre}{{"op": "remove", "in": "{g}", "node": {}}}"#, get(get(c, "remove"), "node").pretty())), None);
                    assert_eq!(get(&w, "refusal"), &J::Null, "{name} {id} {}: {}", text(c, "id"), get(&w, "refusal").pretty());
                    let n: usize = list(level(&w, id), "cards").iter().filter(|k| text(k, "kind") == "action" && get(k, "linked") == &J::Bool(true)).count();
                    assert!(n > 0, "{name} {id}: taking out {} leaves no action that runs\n{}", text(c, "id"), plain(level(&w, id)));
                    done.push(format!("{name} {id} {} ({n} actions run)", text(c, "id")));
                }
            }
        }
        eprintln!("taken out one at a time: {done:?}");
        assert_eq!(done.len(), 18, "{done:?}");
    }

    const PERC_F: &str = "Component/PerceptionReceiverParam/Enemy_Moblin_Club.game__component__PerceptionReceiverParam.bgyml";
    const COUNT_F: &str = "Component/GeneralCounterRef/EnemyBase.game__component__GeneralCounterRef.bgyml";
    const SEQ_F: &str = "BSA/InterruptSeqParam/Enemy_Moblin_Club.game__bsa__InterruptSeqParam.bgyml";
    const LIFE_F: &str = "Life/LifeParameters/Enemy_Moblin_Club.game__life__LifeParameters.bgyml";
    const PAGE: &str = include_str!("view/club_page.json");

    const OV_VALUES: [(&str, &str, &str, &[&str], f64); 15] = [
        ("stunned", "Stunned by Hookshot", SEQ_F, &["InterruptSeqParam/IsInterruptHookshot"], 1.0),
        ("stunned", "Stunned by Deku Nut / Light", SEQ_F, &["InterruptSeqParam/IsInterruptLightChemical"], 1.0),
        ("stunned", "Stunned by Fire", SEQ_F, &["InterruptSeqParam/IsInterruptCombust"], 1.0),
        ("stunned", "Stunned by Ice", SEQ_F, &["InterruptSeqParam/IsInterruptFrozen"], 1.0),
        ("dying", "Max HP", LIFE_F, &["MaxLife"], 1.0),
        ("notices", "Sight distance", PERC_F, &["SightParam/DiscoverHorizontalRange"], 1.0),
        ("notices", "Sight angle", PERC_F, &["SightParam/DiscoverAngle"], 1.0),
        ("notices", "Sight range (up)", PERC_F, &["SightParam/DiscoverVerticalRangeMax", "SightParam/DiscoverVerticalCloseRangeMax"], 1.0),
        ("notices", "Sight range (down)", PERC_F, &["SightParam/DiscoverVerticalRangeMin", "SightParam/DiscoverVerticalCloseRangeMin"], -1.0),
        ("notices", "Walls block sight", PERC_F, &["SightParam/IsCastRayForSightOcclusion"], 1.0),
        ("notices", "Proximity sense range", PERC_F, &["IntuitionParam/Range"], 1.0),
        ("loses", "Lose-sight distance", PERC_F, &["SightParam/TrackHorizontalRange"], 1.0),
        ("loses", "Lose-sight range (up)", PERC_F, &["SightParam/TrackVerticalRangeMax", "SightParam/TrackVerticalCloseRangeMax"], 1.0),
        ("loses", "Lose-sight range (down)", PERC_F, &["SightParam/TrackVerticalRangeMin", "SightParam/TrackVerticalCloseRangeMin"], -1.0),
        ("loses", "Give-up delay", COUNT_F, &["CounterDefine/Brain_LoseSightOfTarget/Setting/Default/Counter"], 1.0),
    ];

    fn in_file(es: &[Entry], file: &str, path: &str) -> J {
        let y: crate::byml::Byml = crate::byml::Byml::parse(&es.iter().find(|e| e.name == file).unwrap_or_else(|| panic!("no {file}")).data).unwrap();
        match path.split('/').try_fold(&y.root, |n, s| n.get(s)).unwrap_or_else(|| panic!("no {path} in {file}")) {
            crate::byml::Node::F32(f) => J::Num(f64::from(*f)),
            crate::byml::Node::I32(i) => J::Int(i64::from(*i)),
            crate::byml::Node::U32(i) => J::Int(i64::from(*i)),
            crate::byml::Node::Bool(b) => J::Bool(*b),
            x => panic!("{path} in {file} is {x:?}"),
        }
    }

    fn same(a: &J, b: &J) -> bool {
        match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-3,
            _ => a == b,
        }
    }

    fn ov_values(v: &J) -> Vec<(String, &J)> {
        let o: &J = get(v, "overview");
        list(o, "states").iter().chain(list(o, "arrows")).flat_map(|s| list(s, "values").iter().map(move |x| (text(s, "id"), x))).collect()
    }

    fn ov_value<'a>(v: &'a J, name: &str) -> &'a J {
        ov_values(v).into_iter().find(|(_, x)| text(x, "name") == name).unwrap_or_else(|| panic!("no overview value {name}")).1
    }

    fn checked_against_files(es: &[Entry], v: &J, moved: &[(&str, J)]) -> usize {
        let all: Vec<(String, &J)> = ov_values(v);
        assert!(all.len() > OV_VALUES.len(), "expected auto-exposed BGYML params in addition to curated values, got {}", all.len());
        for (want_owner, name, file, paths, sign) in OV_VALUES {
            let (owner, x): &(String, &J) = all
                .iter()
                .find(|(o, x)| o == want_owner && text(x, "name") == name)
                .unwrap_or_else(|| panic!("missing curated overview value {want_owner}.{name}"));
            assert_eq!((owner.as_str(), text(x, "name").as_str()), (want_owner, name));
            let stored: Vec<J> = paths.iter().map(|p| in_file(es, file, p)).collect();
            assert!(stored.iter().all(|s| same(s, &stored[0])), "{name}: plain and close differ in the file: {stored:?}");
            let shown: J = match &stored[0] {
                J::Num(f) => J::Num(f * sign),
                other => other.clone(),
            };
            assert!(same(get(x, "base"), &shown), "{name}: base {} but the file holds {}", get(x, "base").pretty(), shown.pretty());
            assert_eq!(get(x, "scale").as_f64(), Some(sign), "{name}");
            let now: Option<&J> = moved.iter().find(|(n, _)| *n == name).map(|(_, j)| j);
            assert!(same(get(x, "value"), now.unwrap_or(&shown)), "{name}: value {}", get(x, "value").pretty());
            assert_eq!(get(x, "changed"), &J::Bool(now.is_some()), "{name}");
            let set: &J = get(x, "set");
            assert_eq!(get(set, "paths"), &J::strs(paths.iter().copied()), "{name}");
            assert!(file.contains(&format!("/{}/", text(set, "file"))), "{name}: {}", text(set, "file"));
            assert_eq!(get(x, "read_only"), &J::Null, "{name}");
        }
        OV_VALUES.len()
    }

    #[test]
    fn feat_the_overview_shows_his_states_and_arrows_with_each_value_as_his_own_files_hold_it() {
        let Some((es, v)) = base_view() else { return };
        let o: &J = get(&v, "overview");
        assert_eq!(get(o, "error"), &J::Null, "{}", get(o, "error").pretty());
        let states: Vec<String> = list(o, "states").iter().map(|s| format!("{}:{}:{}", text(s, "id"), text(s, "title"), text(s, "open"))).collect();
        let arrows: Vec<String> = list(o, "arrows").iter().map(|a| format!("{}:{}>{}:{}", text(a, "id"), text(a, "from"), text(a, "to"), text(a, "title"))).collect();
        eprintln!("{states:?}\n{arrows:?}");
        assert_eq!(states, ["appears:Spawn:-", "waiting:Idle:brain:wait", "fight:Fight:fight", "hit:Hit:interrupt:smallhit", "stunned:Stunned:-", "dying:Defeated:interrupt:die"]);
        assert_eq!(arrows, ["begins:appears>waiting:-", "notices:waiting>fight:Notices Link", "loses:fight>waiting:Loses Link"]);
        let loses: &J = list(o, "arrows").iter().find(|a| text(a, "id") == "loses").unwrap();
        assert_eq!(list(loses, "read_only").iter().map(|r| text(r, "name")).collect::<Vec<String>>(), ["Leaves territory", "Leaves dungeon room"]);
        let n: usize = checked_against_files(&es, &v, &[]);
        let w: J = run(&es, &parse(PAGE).unwrap(), None);
        let m: usize = checked_against_files(&es, &w, &[("Sight angle", J::Num(360.0))]);
        eprintln!("overview values checked against his files: {n} with no recipe, {m} with the page's Club Moblin recipe");
    }

    #[test]
    fn feat_a_recipe_that_sets_both_heights_of_one_value_shows_one_changed_value_as_a_distance() {
        let Some((es, _)) = base_view() else { return };
        let data = |p: &str, to: i32| format!(r#"{{"op": "data", "file": "PerceptionReceiverParam", "path": "SightParam/{p}", "to": {to}}}"#);
        for (name, a, b, to) in [("Sight range (up)", "DiscoverVerticalRangeMax", "DiscoverVerticalCloseRangeMax", 6), ("Lose-sight range (down)", "TrackVerticalRangeMin", "TrackVerticalCloseRangeMin", -7)] {
            let v: J = run(&es, &rec(&format!("{}, {}", data(a, to), data(b, to))), None);
            let changed: Vec<String> = ov_values(&v).iter().filter(|(_, x)| get(x, "changed") == &J::Bool(true)).map(|(_, x)| text(x, "name")).collect();
            eprintln!("{name}: changed {changed:?}, value {}", get(ov_value(&v, name), "value").pretty());
            assert_eq!(changed, [name]);
            assert!(same(get(ov_value(&v, name), "value"), &J::Int(i64::from(to.abs()))), "{name}");
        }
    }

    #[test]
    fn feat_a_graph_the_overview_stands_for_that_is_gone_falls_back_cleanly_and_the_rest_of_the_view_still_works() {
        let Some((es, _)) = base_view() else { return };
        let no_wait: Vec<Entry> = es.iter().filter(|e| e.name != "AI/MoblinClub.brain.wait.module.ainb").cloned().collect();
        let v1: J = run(&no_wait, &rec(""), None);
        let o1: &J = get(&v1, "overview");
        assert_eq!(get(o1, "error"), &J::Null);
        let wait1: &J = list(o1, "states").iter().find(|s| text(s, "id") == "waiting").unwrap();
        assert_eq!(text(wait1, "open"), "brain");
        assert!(!list(level(&v1, "fight"), "cards").is_empty());
        let no_brain: Vec<Entry> = no_wait.into_iter().filter(|e| e.name != "AI/Enemy_Moblin_Club.brain.root.ainb").collect();
        let v2: J = run(&no_brain, &rec(""), None);
        let o2: &J = get(&v2, "overview");
        assert_eq!(get(o2, "error"), &J::Null);
        let wait2: &J = list(o2, "states").iter().find(|s| text(s, "id") == "waiting").unwrap();
        assert_eq!(get(wait2, "open"), &J::Null);
        assert!(!list(level(&v2, "fight"), "cards").is_empty());
    }

    #[test]
    fn feat_every_value_the_overview_offers_can_be_set_as_it_says_and_reads_back_changed_with_one_line_in_the_list() {
        let Some((es, v)) = base_view() else { return };
        let curated: Bs<&str> = OV_VALUES.iter().map(|v| v.1).collect();
        for (owner, x) in ov_values(&v) {
            let (name, set): (String, &J) = (text(x, "name"), get(x, "set"));
            let is_curated: bool = curated.contains(name.as_str());
            let shown: J = match get(x, "value") {
                J::Bool(b) => J::Bool(!b),
                J::Int(i) => J::Int(i + 2),
                J::Num(n) => J::Num(n + 2.0),
                J::Str(s) => J::Str(format!("{s}_test")),
                _ => continue,
            };
            let to: J = match &shown {
                J::Num(f) => J::Num(f * get(x, "scale").as_f64().unwrap()),
                other => other.clone(),
            };
            let ch: Vec<String> = list(set, "paths").iter().map(|p| format!(r#"{{"op": "data", "file": "{}", "path": "{}", "to": {}}}"#, text(set, "file"), p.as_str().unwrap(), to.pretty().trim())).collect();
            let fmt: u32 = if is_curated { 1 } else { 2 };
            let r: Recipe = parse(&format!(r#"{{"format": {fmt}, "enemy": "{ENEMY}", "base": "{BASE}", "changes": [{}]}}"#, ch.join(", "))).unwrap();
            let w: J = run(&es, &r, None);
            assert_eq!(get(&w, "refusal"), &J::Null, "{name}: {}", get(&w, "refusal").pretty());
            let now: &J = ov_value(&w, &name);
            assert!(same(get(now, "value"), &shown) && get(now, "changed") == &J::Bool(true), "{name}: {}", now.pretty());
            assert!(same(get(now, "base"), get(x, "base")), "{name}");
            assert_eq!(ov_values(&w).iter().filter(|(_, y)| get(y, "changed") == &J::Bool(true)).count(), 1, "{name}");
            let words: Vec<String> = list(&w, "changes").iter().map(|y| y.as_str().unwrap().to_string()).collect();
            assert_eq!(words.len(), 1, "{words:?}");
            if is_curated {
                eprintln!("{owner}: {words:?}");
                assert!(words[0].to_lowercase().contains(&name.to_lowercase()) && !words[0].contains("File ") && !words[0].contains("to -"), "{words:?}");
            }
        }
    }

    #[test]
    fn feat_dinolfos_view_shows_fight_overview_and_run_walk_addable() {
        let Some(mut rf) = game() else { return };
        let base: &str = "Enemy_Dinolfos";
        let es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
        let asb: Vec<u8> = rf.read_zs(&format!("AS/{base}.root.asb.zs")).unwrap();
        let r: Recipe = parse(include_str!("../../../../data/behaviors/Enemy_C_Dinolfos.json")).unwrap();
        let v: J = run(&es, &r, Some(&asb));
        assert_eq!(get(&v, "refusal"), &J::Null, "{}", get(&v, "refusal").pretty());
        assert!(!list(level(&v, "fight"), "cards").is_empty());
        assert_eq!(get(get(&v, "overview"), "error"), &J::Null, "{}", get(&v, "overview").pretty());
        assert!(!list(get(&v, "overview"), "states").is_empty());
        let cards: &[J] = list(get(&v, "addable"), "cards");
        for id in ["run_to_link", "walk_to_link"] {
            let c: &J = cards.iter().find(|c| text(c, "card") == id).unwrap();
            assert_eq!(get(c, "usable"), &J::Bool(true), "{id}: {}", c.pretty());
        }
        for (base, raw) in [
            ("Enemy_TorchSlug", include_str!("../../../../data/behaviors/Enemy_C_TorchSlug.json")),
            ("Enemy_ShellBlade", include_str!("../../../../data/behaviors/Enemy_C_ShellBlade.json")),
        ] {
            let es2: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
            let asb2: Vec<u8> = rf.read_zs(&format!("AS/{base}.root.asb.zs")).unwrap();
            let v2: J = run(&es2, &parse(raw).unwrap(), Some(&asb2));
            assert_eq!(get(&v2, "refusal"), &J::Null, "{base}: {}", get(&v2, "refusal").pretty());
            assert!(!list(level(&v2, "fight"), "cards").is_empty(), "{base}");
            assert_eq!(get(get(&v2, "overview"), "error"), &J::Null, "{base}: {}", get(&v2, "overview").pretty());
        }
    }

    #[test]
    fn feat_auto_exposed_params_round_trip_on_moblin_club_and_dinolfos() {
        let Some(mut rf) = game() else { return };
        for (enemy, base) in [("Enemy_C_MoblinClub", "Enemy_Moblin_Club"), ("Enemy_C_Dinolfos", "Enemy_Dinolfos")] {
            let es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
            let empty: Recipe = parse(&format!(r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": []}}"#)).unwrap();
            let v: J = run(&es, &empty, None);
            assert_eq!(get(&v, "refusal"), &J::Null, "{enemy}: {}", get(&v, "refusal").pretty());
            let fight_lv: &J = level(&v, "fight");
            let mut picked: Option<(String, String, J, J)> = None;
            for c in list(fight_lv, "cards") {
                for f in list(c, "fields") {
                    if get(f, "not_tried") == &J::Bool(true) && get(f, "read_only") == &J::Null && get(f, "set") != &J::Null {
                        let cur_val: &J = get(f, "value");
                        let next_val: Option<J> = match cur_val {
                            J::Bool(b) => Some(J::Bool(!b)),
                            J::Int(i) => Some(J::Int(i + 1)),
                            J::Num(n) => Some(J::Num(n + 0.5)),
                            _ => None,
                        };
                        if let Some(nv) = next_val {
                            picked = Some((text(c, "id"), text(f, "key"), get(f, "set").clone(), nv));
                            break;
                        }
                    }
                }
                if picked.is_some() {
                    break;
                }
            }
            let (cid, fkey, set_obj, target_val): (String, String, J, J) = picked.unwrap_or_else(|| panic!("{enemy}: no editable auto-exposed scalar field found"));
            let ch: String = format!(
                r#"{{"op": "set", "in": "{}", "node": {}, "value": "{}", "to": {}}}"#,
                text(&set_obj, "in"),
                get(&set_obj, "node").pretty(),
                text(&set_obj, "value"),
                target_val.pretty().trim()
            );
            let edited: Recipe = parse(&format!(r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": [{ch}]}}"#)).unwrap();
            let w: J = run(&es, &edited, None);
            assert_eq!(get(&w, "refusal"), &J::Null, "{enemy}: {}", get(&w, "refusal").pretty());
            let after_f: &J = list(card_by_id(level(&w, "fight"), &cid), "fields").iter().find(|f| text(f, "key") == fkey).unwrap();
            assert!(same(get(after_f, "value"), &target_val), "{enemy} {cid}.{fkey}: got {}, want {}", get(after_f, "value").pretty(), target_val.pretty());
        }
    }

    #[test]
    fn feat_attack_chain_picker_only_offers_free_attacks_for_this_enemy() {
        let Some(mut rf): Option<Romfs> = game() else { return };
        let r: Recipe = parse(r#"{"format":2,"enemy":"Enemy_C_Volley","base":"Enemy_SkullKid","changes":[{"op":"behavior","id":"split","card":"attack_chain","values":{"move":"Skull Kid: split volley"}}]}"#).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
        let v: J = run(&es, &r, None);
        assert_eq!(get(&v, "refusal"), &J::Null);
        let add: &J = list(&v, "behavior_cards").iter().find(|c| text(c, "id") == "attack_chain").unwrap();
        let choice: &J = &list(add, "params")[0];
        assert_eq!(text(choice, "default"), "Skull Kid: vault before triple shot");
        assert_eq!(list(choice, "choices"), &[get(choice, "default").clone()]);
        let edited: &J = &list(get(&v, "overview"), "behaviors")[0];
        let param: &J = &list(edited, "params")[0];
        assert_eq!(text(param, "value"), "Skull Kid: split volley");
        assert_eq!(text(param, "default"), "Skull Kid: split volley");
        assert_eq!(list(param, "choices").len(), 2);
    }

    #[test]
    fn feat_blackboard_action_root_and_behavior_cards_in_view() {
        let Some(mut rf) = game() else { return };
        let base: &str = BASE;
        let enemy: &str = ENEMY;
        let es: Vec<Entry> = crate::sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
        let empty: Recipe = parse(&format!(r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": []}}"#)).unwrap();
        let v: J = run(&es, &empty, None);
        assert_eq!(get(&v, "refusal"), &J::Null, "{}", get(&v, "refusal").pretty());
        let bcards: &[J] = list(&v, "behavior_cards");
        let ids: Vec<String> = bcards.iter().map(|c| text(c, "id")).collect();
        assert!(ids.contains(&"slope_alignment".to_string()) && ids.contains(&"ignore_indoor_check".to_string()), "{ids:?}");
        let ar_rows: &[J] = list(&v, "action_root");
        let run_row: &J = ar_rows.iter().find(|r| text(r, "row") == "Run").expect("Moblin Club action_root has Run");
        let speed_f: &J = list(run_row, "fields").iter().find(|f| text(f, "key") == "SpeedMps").expect("Run has SpeedMps");
        assert_eq!(get(speed_f, "read_only"), &J::Null);
        assert_eq!(text(get(speed_f, "set"), "op"), "action_root");
        assert_eq!(text(get(speed_f, "set"), "row"), "Run");
        assert_eq!(text(get(speed_f, "set"), "prop"), "SpeedMps");
        let ar_rec: Recipe = parse(&format!(
            r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": [{{"op": "action_root", "row": "Run", "prop": "SpeedMps", "to": 7.5}}]}}"#
        ))
        .unwrap();
        let w: J = run(&es, &ar_rec, None);
        assert_eq!(get(&w, "refusal"), &J::Null, "{}", get(&w, "refusal").pretty());
        let run_after: &J = list(&w, "action_root").iter().find(|r| text(r, "row") == "Run").unwrap();
        let speed_after: &J = list(run_after, "fields").iter().find(|f| text(f, "key") == "SpeedMps").unwrap();
        assert!(same(get(speed_after, "value"), &J::Num(7.5)), "{}", speed_after.pretty());
        let bb_list: &[J] = list(level(&v, "fight"), "blackboard");
        assert!(!bb_list.is_empty(), "fight level has blackboard entries");
        let editable_bb: &J = bb_list.iter().find(|b| get(b, "read_only") == &J::Null && get(b, "set") != &J::Null).expect("editable blackboard entry");
        assert_eq!(text(get(editable_bb, "set"), "op"), "blackboard");
        for b in bb_list {
            if get(b, "read_only") != &J::Null {
                assert_eq!(get(b, "set"), &J::Null, "read-only bb must have set: null: {}", b.pretty());
            }
        }
    }

    #[test]
    fn feat_dynamic_multilevel_overview_across_four_archetypes() {
        let Some(mut rf) = game() else { return };
        let cases: [(&str, &str, &[&str], &[&str], &[&str], &[&str]); 5] = [
            (
                "Enemy_C_MoblinClub",
                "Enemy_Moblin_Club",
                &["fight", "swing", "brain", "brain:wait", "action_root", "interrupt:die", "interrupt:smallhit"],
                &["utility"],
                &["appears", "waiting", "fight", "hit", "stunned", "dying"],
                &["utility"],
            ),
            (
                "Enemy_C_BeamosLongRange",
                "Enemy_Beamos",
                &[],
                &["fight", "swing", "utility", "brain", "action_root"],
                &["appears", "waiting", "hit", "dying"],
                &["fight", "utility", "stunned"],
            ),
            (
                "Enemy_C_TektiteRed",
                "Enemy_Tektite_Red",
                &["fight", "utility", "brain", "brain:wait", "action_root", "actionseq:Wait"],
                &["swing", "interrupt:die"],
                &["appears", "waiting", "fight", "utility", "hit", "stunned", "dying"],
                &[],
            ),
            (
                "Enemy_C_Volvagia",
                "Enemy_DungeonBoss_Volvagia",
                &["fight", "swing", "utility", "brain", "action_root", "interrupt:die", "interrupt:smallhit", "action:firebreathattack"],
                &["brain:wait"],
                &["appears", "waiting", "fight", "utility", "hit", "stunned", "dying"],
                &[],
            ),
            (
                "Enemy_C_Dodongo",
                "Enemy_Dodongo",
                &["fight", "swing", "utility", "brain", "brain:wait", "action_root", "interrupt:die"],
                &[],
                &["appears", "waiting", "fight", "utility", "hit", "stunned", "dying"],
                &[],
            ),
        ];
        for (enemy, base, want_levels, absent_levels, want_states, absent_states) in cases {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(base)).unwrap()).unwrap();
            let r: Recipe = parse(&format!(r#"{{"format": 2, "enemy": "{enemy}", "base": "{base}", "changes": []}}"#)).unwrap();
            let v: J = run(&es, &r, None);
            assert_eq!(get(&v, "refusal"), &J::Null, "{enemy}: {}", get(&v, "refusal").pretty());
            assert_eq!(get(&v, "swing_error"), &J::Null, "{enemy}");
            let o: &J = get(&v, "overview");
            assert_eq!(get(o, "error"), &J::Null, "{enemy}: {}", get(o, "error").pretty());
            let lv_ids: Vec<String> = list(&v, "levels").iter().map(|l| text(l, "id")).collect();
            let st_ids: Vec<String> = list(o, "states").iter().map(|s| text(s, "id")).collect();
            eprintln!("{enemy}: states={st_ids:?} levels={lv_ids:?}");
            for lid in want_levels {
                assert!(lv_ids.iter().any(|x| x == lid), "{enemy}: missing level {lid} in {lv_ids:?}");
            }
            for lid in absent_levels {
                assert!(!lv_ids.iter().any(|x| x == lid), "{enemy}: unexpected level {lid} in {lv_ids:?}");
            }
            for sid in want_states {
                assert!(st_ids.iter().any(|x| x == sid), "{enemy}: missing state {sid} in {st_ids:?}");
            }
            for sid in absent_states {
                assert!(!st_ids.iter().any(|x| x == sid), "{enemy}: unexpected state {sid} in {st_ids:?}");
            }
            for s in list(o, "states") {
                if let Some(open_id) = get(s, "open").as_str() {
                    let lv: &J = level(&v, open_id);
                    assert_eq!(text(lv, "id"), open_id, "{enemy}");
                }
            }
            for lv in list(&v, "levels") {
                assert!(!text(lv, "graph").is_empty(), "{enemy} {}", text(lv, "id"));
                assert!(get(lv, "cards").as_arr().is_some(), "{enemy} {}", text(lv, "id"));
                assert!(get(lv, "blackboard").as_arr().is_some(), "{enemy} {}", text(lv, "id"));
            }
        }
    }

    #[test]
    fn feat_overview_includes_applied_behavior_cards_with_param_values() {
        let Some((es, _)) = base_view() else { return };
        let raw: String = format!(
            r#"{{"format": 2, "enemy": "{ENEMY}", "base": "{BASE}", "changes": [
                {{"op": "behavior", "id": "b1", "card": "slope_alignment", "values": {{"max_pitch_deg": 55}}}},
                {{"op": "behavior", "id": "b2", "card": "ignore_indoor_check"}}
            ]}}"#
        );
        let r: Recipe = parse(&raw).unwrap();
        let v: J = run(&es, &r, None);
        assert_eq!(get(&v, "refusal"), &J::Null, "{}", get(&v, "refusal").pretty());
        let o: &J = get(&v, "overview");
        let bs: &[J] = list(o, "behaviors");
        assert_eq!(bs.len(), 2, "{}", o.pretty());
        assert_eq!(text(&bs[0], "id"), "b1");
        assert_eq!(text(&bs[0], "card"), "slope_alignment");
        assert!(same(get(get(&bs[0], "values"), "max_pitch_deg"), &J::Int(55)));
        assert!(same(get(get(&bs[0], "values"), "max_roll_deg"), &J::Num(40.0)));
        let pitch: &J = list(&bs[0], "params").iter().find(|p| text(p, "key") == "max_pitch_deg").unwrap();
        assert_eq!(get(pitch, "changed"), &J::Bool(true));
        let roll: &J = list(&bs[0], "params").iter().find(|p| text(p, "key") == "max_roll_deg").unwrap();
        assert_eq!(get(roll, "changed"), &J::Bool(false));
        assert_eq!(text(&bs[1], "id"), "b2");
        assert_eq!(text(&bs[1], "card"), "ignore_indoor_check");
        assert_eq!(get(get(&bs[1], "values"), "enabled"), &J::Bool(true));
    }

    #[test]
    fn feat_wave2a_seven_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 7] = [
            (include_str!("../../../../data/behaviors/Enemy_C_Dodongo.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_LikeLike.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_TektiteBlue.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_TektiteRed.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_BubbleBlue.json"), 3),
            (include_str!("../../../../data/behaviors/Enemy_C_BubbleWhite.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_BubbleGreenBig.json"), 5),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave2b_six_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 6] = [
            (include_str!("../../../../data/behaviors/Enemy_C_KnuckleBlack.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_KnuckleSilver.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_KnuckleWhite.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_DarkLink.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_BeamosLongRange.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_LikeLikeStorage.json"), 5),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave3a_seven_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 7] = [
            (include_str!("../../../../data/behaviors/Enemy_C_Stalchild.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_StalchildBig.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_GuayFlock.json"), 5),
            (include_str!("../../../../data/behaviors/Enemy_C_GuayBoss.json"), 5),
            (include_str!("../../../../data/behaviors/Enemy_C_SkullKid.json"), 5),
            (include_str!("../../../../data/behaviors/Enemy_C_FloormasterMini.json"), 5),
            (include_str!("../../../../data/behaviors/Enemy_C_Wallmaster.json"), 4),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave3b_eight_poes_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 8] = [
            (include_str!("../../../../data/behaviors/Enemy_C_PoeBig.json"), 8),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeBlue.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeFire.json"), 5),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeFlat.json"), 6),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeGreen.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeMeg.json"), 6),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeRed.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_PoeSharp.json"), 6),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave4a_five_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 5] = [
            (include_str!("../../../../data/behaviors/Enemy_C_MoblinSpear.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_Leever.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_LeeverGiant.json"), 4),
            (include_str!("../../../../data/behaviors/Enemy_C_Gerudo.json"), 6),
            (include_str!("../../../../data/behaviors/Enemy_C_MoblinClub.json"), 1),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
            if r.enemy == "Enemy_C_MoblinClub" {
                let s: &J = level(&v, "swing");
                let turn: &J = card_by_id(s, "turn");
                assert!(!list(turn, "fields").is_empty(), "{}", r.enemy);
            }
        }
    }

    #[test]
    fn feat_wave4b_four_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 4] = [
            (include_str!("../../../../data/behaviors/Enemy_C_Anubis.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_FlareDancer.json"), 0),
            (include_str!("../../../../data/behaviors/Enemy_C_MiddleBossLizalfos.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_BigOcto.json"), 6),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave5a_three_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 3] = [
            (include_str!("../../../../data/behaviors/Enemy_C_Volvagia.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_TitanTektite.json"), 3),
            (include_str!("../../../../data/behaviors/Enemy_C_KamikazeKeese.json"), 1),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_wave5b_three_custom_enemies_open_cleanly_in_view() {
        let Some(mut rf) = game() else { return };
        let recipes: [(&str, usize); 3] = [
            (include_str!("../../../../data/behaviors/Enemy_C_BombchuGibdo.json"), 1),
            (include_str!("../../../../data/behaviors/Enemy_C_BongoHand.json"), 2),
            (include_str!("../../../../data/behaviors/Enemy_C_MimicGossipStone.json"), 2),
        ];
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for (raw, want_cards) in recipes {
            let r: Recipe = parse(raw).unwrap();
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: &r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
            let o: &J = get(&v, "overview");
            let bs: &[J] = list(o, "behaviors");
            assert_eq!(bs.len(), want_cards, "{}: {}", r.enemy, o.pretty());
            for b in bs {
                assert!(!text(b, "card").is_empty(), "{}", r.enemy);
                assert!(!list(b, "params").is_empty(), "{} {}", r.enemy, text(b, "card"));
            }
        }
    }

    #[test]
    fn feat_all_43_custom_enemies_have_recipes_and_open_cleanly_in_view() {
        let d: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let customs: Vec<&str> = d
            .kinds
            .values()
            .filter(|k| k.source == crate::enemy_rando::data::Source::Custom)
            .map(|k| k.id.as_str())
            .collect();
        assert_eq!(customs.len(), 48, "expected 48 custom enemies, got {}", customs.len());
        let dir: PB = PB::from(env!("CARGO_MANIFEST_DIR")).join("../../data/behaviors");
        let mut parsed: Vec<Recipe> = Vec::with_capacity(customs.len());
        for id in &customs {
            let path: PB = dir.join(format!("{id}.json"));
            assert!(path.is_file(), "missing recipe for {id} at {}", path.display());
            let raw: String = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            let r: Recipe = parse(&raw).unwrap_or_else(|e| panic!("parse {id}: {e}"));
            assert_eq!(r.enemy, *id);
            parsed.push(r);
        }
        let Some(mut rf) = game() else { return };
        let c: Cards = Cards::load().unwrap();
        let n: Names = Names::load().unwrap();
        for r in &parsed {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&pk::pack_of(&r.base)).unwrap()).unwrap();
            let v: J = view(&Inputs { pack: &es, recipe: r, cards: &c, names: &n, asb: None }, &mut rf);
            assert_eq!(get(&v, "refusal"), &J::Null, "{}: {}", r.enemy, get(&v, "refusal").pretty());
        }
    }
}
