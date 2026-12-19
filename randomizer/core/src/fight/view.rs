mod added;
mod fields;
mod model;
mod overview;
mod rule;
mod swing;
mod words;

use std::collections::{BTreeMap as Map, BTreeSet as Set};

use crate::ainb::Ainb;
use crate::fight::apply::{apply, Adds, Fail, ACTION, FIGHT};
use crate::fight::cards::{node_class, Card as Tc, Cards, Kind as Ck, Names};
use crate::fight::recipe::{resolve, Card, Change, Graph, Kind, Recipe, Refusal};
use crate::json::Json as J;
use crate::romfs::Romfs;
use crate::sarc::Entry;
use model::{all_reached, feeds, node_ref, ref_json, Cd, Edge, Ex, Fd, Fold, Level, To};
use words::Tt;

const MODULE_END: &str = ".action.basicattack.module.ainb";
const FIGHT_END: &str = "_LandBattle.actionseq.root.ainb";
const NO_ANIMATION: &str = "He has no animation for it";
const NOT_READ: &str = "The changed fight could not be read back, so this shows his own fight";
const FOLLOW: &str = "Each frame of this action, the shockwave is aimed the way he faces";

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
    J::obj()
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
        .with("open", c.open.map_or(J::Null, J::from))
}

fn level_json(a: &Ainb, lv: &Level) -> J {
    let folded: Vec<J> = lv
        .folded
        .iter()
        .map(|f| J::obj().with("name", J::from(f.name.as_str())).with("says", J::from(f.says.as_str())).with("class", J::from(f.class.as_str())).with("no_name", J::Bool(f.no_name)).with("count", J::Int(f.nodes.len() as i64)).with("nodes", ints(&f.nodes)))
        .collect();
    J::obj()
        .with("id", J::from(lv.id))
        .with("title", J::from(lv.title.as_str()))
        .with("graph", J::from(lv.graph.as_str()))
        .with("start", exit_json(a, &lv.start))
        .with("cards", J::Arr(lv.cards.iter().map(|c| card_json(a, &lv.graph, c)).collect()))
        .with("folded", J::Arr(folded))
}

fn graph_in(es: &[Entry], name: &str) -> Result<Ainb, String> {
    let e: &Entry = es.iter().find(|e| e.name == name).ok_or_else(|| format!("the pack has no {name}"))?;
    Ainb::parse(&e.data).map_err(|x| x.to_string())
}

fn module_name(es: &[Entry]) -> Result<String, String> {
    let m: Vec<&str> = es.iter().map(|e| e.name.as_str()).filter(|n| n.starts_with("AI/") && n.ends_with(MODULE_END)).collect();
    match m.as_slice() {
        [one] => Ok((*one).to_string()),
        _ => Err(format!("the pack must hold one basic attack module, it holds {}", m.len())),
    }
}

pub struct Graphs {
    pub fight: Ainb,
    pub module: Ainb,
}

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

pub fn levels(g: &Graphs, base: &Graphs, m: &Made, cards: &Cards, names: &Names, enemy: &str) -> Levels {
    let fight: Level = rule::fight(&g.fight, &base.fight, names, cards, enemy, &m.fight, base.fight.els.len(), "Fight", &Graph::Fight(FIGHT.to_string()).text());
    let t: Vec<swing::K> = swing::table();
    let f: Vec<swing::F> = swing::folds();
    let swing: Result<Level, String> = swing::fit(&base.module, &t, &f, names, cards)
        .and_then(|()| swing::fit_classes(&g.module, &t, &f))
        .and_then(|()| swing::level(&g.module, &t, &f, names, cards, &m.module, &m.removed, base.module.els.len(), "Swing the club", &Graph::Action(ACTION.to_string()).text()));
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
}

fn fill_in(says: &str, vals: &[Slot]) -> String {
    let mut s: String = says.to_string();
    for v in vals {
        let slots: [String; 2] = [format!("{{{}}}", v.game), format!("{{{}}}", fields::human(&v.key))];
        if !slots.iter().any(|x| s.contains(x.as_str())) {
            continue;
        }
        let t: String = match v.value {
            Some(x) if fields::any_way(&v.unit, x) => return fields::ANY_WAY.to_string(),
            Some(x) => format!("{}", fields::round(x)),
            None => {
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
    let vals: Vec<Slot> = cd.fields.iter().filter_map(|f| Some(Slot { game: f.set.as_ref()?.1.clone(), key: f.key.clone(), name: f.name.clone(), unit: f.unit.clone(), value: f.value.as_f64() })).collect();
    cd.says = fill_in(&cd.says, &vals);
}

fn tts(base: &Levels, base_g: &Graphs, names: &Names) -> Vec<Tt> {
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
    put(&base.fight, &base_g.fight);
    if let Ok(s) = &base.swing {
        put(s, &base_g.module);
        let a: &Ainb = &base_g.module;
        for n in swing::named() {
            let fields: Vec<(String, String, String, f64)> = n.values.iter().map(|(k, v)| (k.to_string(), v.to_string(), String::new(), 1.0)).collect();
            out.push(Tt { level: s.id, r: node_ref(a, n.root), title: n.name.to_string(), exits: Vec::new(), fields, led: Vec::new() });
        }
        for (from, exit, to, text) in swing::led(a, &swing::table()) {
            out.push(Tt { level: s.id, r: node_ref(a, from), title: String::new(), exits: Vec::new(), fields: Vec::new(), led: vec![(exit, node_ref(a, to), text)] });
        }
    }
    if let Some(Edge::Exit(el, x)) = &base.fight.start.edge {
        out.push(Tt { level: base.fight.id, r: node_ref(&base_g.fight, *el), title: String::new(), exits: vec![(x.clone(), words::START.to_string())], fields: Vec::new(), led: Vec::new() });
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
            k => names.questions.iter().find(|q| q.key == k).map(|q| q.says.clone()).unwrap_or_default(),
        },
        _ => String::new(),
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
            let vals: Vec<Slot> = t.fields.iter().map(|f| Slot { game: f.name.clone(), key: f.key.clone(), name: fields::name_of(f), unit: fields::unit_text(f.shown_unit).to_string(), value: f.default.as_f64().map(|v| f.shown(v)) }).collect();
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

fn read_back(ap: &crate::fight::apply::Applied, r: &Recipe, cards: &Cards) -> Result<(Graphs, Made), String> {
    let f: &String = ap.own.iter().find(|n| n.ends_with(FIGHT_END)).ok_or("the changed fight is not among the files made")?;
    let m: &String = ap.own.iter().find(|n| n.ends_with(MODULE_END)).ok_or("the changed swing is not among the files made")?;
    let g: Graphs = graphs_of(&ap.entries, f, m)?;
    added::fits(&g.fight, cards, &ap.fight_adds)?;
    added::fits(&g.module, cards, &ap.module_adds)?;
    let removed: Set<usize> = removed_in(r, &g.module, &ap.module_adds);
    Ok((g, Made { fight: ap.fight_adds.clone(), module: ap.module_adds.clone(), removed }))
}

pub fn view(i: &Inputs, rf: &mut Romfs) -> J {
    let base_name: String = i.recipe.base.clone();
    let fight_p: String = format!("AI/{base_name}_{FIGHT}.actionseq.root.ainb");
    let top: J = J::obj().with("format", J::Int(1)).with("enemy", J::from(i.recipe.enemy.as_str())).with("base", J::from(base_name.as_str())).with("enemy_name", J::from(i.names.enemies.iter().find(|e| e.key == base_name).map_or(base_name.as_str(), |e| e.name.as_str())));
    let fs: overview::Files = overview::files(i.pack, &base_name);
    let base_g: Graphs = match module_name(i.pack).and_then(|m| graphs_of(i.pack, &fight_p, &m)) {
        Ok(g) => g,
        Err(e) => return top.with("refusal", refusal_json(&Refusal::new(Kind::Base, e))).with("levels", J::Arr(Vec::new())).with("overview", overview::json(i.pack, &fs, i.recipe, &base_name)),
    };
    let none: Made = Made::default();
    let base: Levels = levels(&base_g, &base_g, &none, i.cards, i.names, &base_name);
    let applied: Result<crate::fight::apply::Applied, Fail> = apply(i.pack, i.recipe, rf);
    let (cur_g, refusal): (Option<(Graphs, Made)>, J) = match &applied {
        Ok(ap) => match read_back(ap, i.recipe, i.cards) {
            Ok(x) => (Some(x), J::Null),
            Err(e) => (None, refusal_json(&Refusal::new(Kind::Base, format!("{NOT_READ}: {e}.")))),
        },
        Err(Fail::Refused(r)) => (None, refusal_json(r)),
        Err(Fail::Build(e)) => (None, refusal_json(&Refusal::new(Kind::Base, e.to_string()))),
    };
    let (shown_g, made): (&Graphs, &Made) = cur_g.as_ref().map_or((&base_g, &none), |(g, m)| (g, m));
    let cur: Levels = levels(shown_g, &base_g, made, i.cards, i.names, &base_name);
    let mut lv: Vec<J> = vec![level_json(&shown_g.fight, &cur.fight)];
    let mut swing_error: J = J::Null;
    match &cur.swing {
        Ok(s) => lv.push(level_json(&shown_g.module, s)),
        Err(e) => swing_error = J::from(e.as_str()),
    }
    top.with("levels", J::Arr(lv))
        .with("overview", overview::json(i.pack, &fs, i.recipe, &base_name))
        .with("swing_error", swing_error)
        .with("addable", addable(i))
        .with("changes", J::Arr(words::words(i.recipe, &tts(&base, &base_g, i.names), i.cards, &fs).into_iter().map(J::from).collect()))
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
        let vals: String = ov_values(&w).iter().map(|(_, x)| format!("{}={} (was {}) changed={}", text(x, "name"), get(x, "value").pretty(), get(x, "base").pretty(), get(x, "changed").pretty())).collect::<Vec<String>>().join("\n");
        eprintln!("{fight}{swing}{}\n{vals}", words.join("\n"));
        pinned(&format!("{fight}{swing}{}\n{vals}\n", words.join("\n")), include_str!("view/edited.snap"));
        let g: Graphs = graphs_after(&es, &rec(&ch));
        eprintln!("exits checked against the edited graph: fight {}, swing {}", check_exits(&g.fight, level(&w, "fight")).unwrap(), check_exits(&g.module, level(&w, "swing")).unwrap());
    }

    const CLUB: &str = include_str!("../../../../data/fights/Enemy_C_MoblinClub.json");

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
        assert!(words.iter().any(|w| w.contains("now comes from the new card \u{201c}Shockwave follows his facing\u{201d}")), "{words:?}");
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
        assert_eq!(list(&bad, "levels").len(), 2);
        let both: J = run(&es, &rec(&format!(r#"{{"op": "link", "in": "reaction:Burn", "from": "start", "to": "end"}}"#)), None);
        assert_eq!(text(get(&both, "refusal"), "kind"), "graph");
        assert_eq!(list(&both, "levels").len(), 2);
        assert_eq!(plain(level(&both, "fight")), plain(level(&v, "fight")));
        let offered: Vec<String> = list(get(&v, "addable"), "cards").iter().map(|c| text(c, "card")).collect();
        assert!(!offered.contains(&"face_home".to_string()) && offered.contains(&"turn_while".to_string()), "{offered:?}");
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
            assert_eq!(get(r, "not_tried"), &J::Bool(true), "{}", text(r, "name"));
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
        assert_eq!(tried, 3);
        assert!(yes.iter().all(|y| y.ends_with(".angle") || y.ends_with(".clip")), "{yes:?}");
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
        assert!(text(run_c, "reason").contains("no animation for it"), "{}", text(run_c, "reason"));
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
            assert_eq!(s.pretty().contains("repeats until the fight takes over"), want);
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
        assert_eq!(speed, "Tried in the game: he turned faster than this value, so it is not a limit.");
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
            assert_eq!(get(&f, "note") == &J::from("Any direction: he does not need to face Link."), any, "{rad}");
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
            "In the fight: \u{201c}Is Link in front?\u{201d}, count his weapon's reach set to off.",
            "In the swing: the shockwave's direction now comes from the new card \u{201c}Shockwave follows his facing\u{201d}.",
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
        let s: String = text(card(level(&club, "swing"), "Shockwave follows his facing"), "says");
        eprintln!("{s}");
        assert_eq!(s, "Each frame of this action, the shockwave is aimed the way he faces");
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
        assert_eq!(any, "Any direction: he does not need to face Link.");
        assert_eq!(own, "Link is within the set angle of the way he faces");
        assert_eq!(offered, "Link is within 10\u{b0} of the way he faces");
        assert_eq!(narrow, "Link is within 28.6479\u{b0} of the way he faces");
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
            assert!(n.contains("Played on 16 Dec as From 21, To 48, Speed 115\u{b0}/s and Turn blend ratio 0.15"), "{n}");
            assert_eq!(get(f, "not_tried"), &J::Bool(true), "{}", text(f, "key"));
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
        ("stunned", "Hookshot stuns him", SEQ_F, &["InterruptSeqParam/IsInterruptHookshot"], 1.0),
        ("stunned", "Light stuns him", SEQ_F, &["InterruptSeqParam/IsInterruptLightChemical"], 1.0),
        ("stunned", "Fire stops him", SEQ_F, &["InterruptSeqParam/IsInterruptCombust"], 1.0),
        ("stunned", "Ice stops him", SEQ_F, &["InterruptSeqParam/IsInterruptFrozen"], 1.0),
        ("dying", "Life", LIFE_F, &["MaxLife"], 1.0),
        ("notices", "Sees Link from", PERC_F, &["SightParam/DiscoverHorizontalRange"], 1.0),
        ("notices", "Sees to each side", PERC_F, &["SightParam/DiscoverAngle"], 1.0),
        ("notices", "Sees up to", PERC_F, &["SightParam/DiscoverVerticalRangeMax", "SightParam/DiscoverVerticalCloseRangeMax"], 1.0),
        ("notices", "Sees down to", PERC_F, &["SightParam/DiscoverVerticalRangeMin", "SightParam/DiscoverVerticalCloseRangeMin"], -1.0),
        ("notices", "Walls block his view", PERC_F, &["SightParam/IsCastRayForSightOcclusion"], 1.0),
        ("notices", "Senses Link without seeing him", PERC_F, &["IntuitionParam/Range"], 1.0),
        ("loses", "Loses sight of Link at", PERC_F, &["SightParam/TrackHorizontalRange"], 1.0),
        ("loses", "Or above him by", PERC_F, &["SightParam/TrackVerticalRangeMax", "SightParam/TrackVerticalCloseRangeMax"], 1.0),
        ("loses", "Or below him by", PERC_F, &["SightParam/TrackVerticalRangeMin", "SightParam/TrackVerticalCloseRangeMin"], -1.0),
        ("loses", "Gives up after", COUNT_F, &["CounterDefine/Brain_LoseSightOfTarget/Setting/Default/Counter"], 1.0),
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
        let got: Vec<(String, &J)> = ov_values(v);
        assert_eq!(got.len(), OV_VALUES.len(), "{:?}", got.iter().map(|(o, x)| format!("{o}.{}", text(x, "name"))).collect::<Vec<String>>());
        for ((owner, x), (want_owner, name, file, paths, sign)) in got.iter().zip(OV_VALUES.iter()) {
            assert_eq!((owner.as_str(), text(x, "name").as_str()), (*want_owner, *name));
            let stored: Vec<J> = paths.iter().map(|p| in_file(es, file, p)).collect();
            assert!(stored.iter().all(|s| same(s, &stored[0])), "{name}: plain and close differ in the file: {stored:?}");
            let shown: J = match &stored[0] {
                J::Num(f) => J::Num(f * sign),
                other => other.clone(),
            };
            assert!(same(get(x, "base"), &shown), "{name}: base {} but the file holds {}", get(x, "base").pretty(), shown.pretty());
            assert_eq!(get(x, "scale").as_f64(), Some(*sign), "{name}");
            let now: Option<&J> = moved.iter().find(|(n, _)| n == name).map(|(_, j)| j);
            assert!(same(get(x, "value"), now.unwrap_or(&shown)), "{name}: value {}", get(x, "value").pretty());
            assert_eq!(get(x, "changed"), &J::Bool(now.is_some()), "{name}");
            let set: &J = get(x, "set");
            assert_eq!(get(set, "paths"), &J::strs(paths.iter().copied()), "{name}");
            assert!(file.contains(&format!("/{}/", text(set, "file"))), "{name}: {}", text(set, "file"));
            assert_eq!(get(x, "read_only"), &J::Null, "{name}");
        }
        got.len()
    }

    #[test]
    fn feat_the_overview_shows_his_states_and_arrows_with_each_value_as_his_own_files_hold_it() {
        let Some((es, v)) = base_view() else { return };
        let o: &J = get(&v, "overview");
        assert_eq!(get(o, "error"), &J::Null, "{}", get(o, "error").pretty());
        let states: Vec<String> = list(o, "states").iter().map(|s| format!("{}:{}:{}", text(s, "id"), text(s, "title"), text(s, "open"))).collect();
        let arrows: Vec<String> = list(o, "arrows").iter().map(|a| format!("{}:{}>{}:{}", text(a, "id"), text(a, "from"), text(a, "to"), text(a, "title"))).collect();
        eprintln!("{states:?}\n{arrows:?}");
        assert_eq!(states, ["appears:He appears:-", "waiting:Waiting:-", "fight:Fight:fight", "hit:Hit:-", "stunned:Stunned:-", "dying:Dying:-"]);
        assert_eq!(arrows, ["begins:appears>waiting:-", "notices:waiting>fight:Notices Link", "loses:fight>waiting:Loses Link"]);
        let loses: &J = list(o, "arrows").iter().find(|a| text(a, "id") == "loses").unwrap();
        assert_eq!(list(loses, "read_only").iter().map(|r| text(r, "name")).collect::<Vec<String>>(), ["Link leaves his territory", "Link leaves the room"]);
        let n: usize = checked_against_files(&es, &v, &[]);
        let w: J = run(&es, &parse(PAGE).unwrap(), None);
        let m: usize = checked_against_files(&es, &w, &[("Sees to each side", J::Num(360.0))]);
        eprintln!("overview values checked against his files: {n} with no recipe, {m} with the page's Club Moblin recipe");
    }

    #[test]
    fn feat_a_recipe_that_sets_both_heights_of_one_value_shows_one_changed_value_as_a_distance() {
        let Some((es, _)) = base_view() else { return };
        let data = |p: &str, to: i32| format!(r#"{{"op": "data", "file": "PerceptionReceiverParam", "path": "SightParam/{p}", "to": {to}}}"#);
        for (name, a, b, to) in [("Sees up to", "DiscoverVerticalRangeMax", "DiscoverVerticalCloseRangeMax", 6), ("Or below him by", "TrackVerticalRangeMin", "TrackVerticalCloseRangeMin", -7)] {
            let v: J = run(&es, &rec(&format!("{}, {}", data(a, to), data(b, to))), None);
            let changed: Vec<String> = ov_values(&v).iter().filter(|(_, x)| get(x, "changed") == &J::Bool(true)).map(|(_, x)| text(x, "name")).collect();
            eprintln!("{name}: changed {changed:?}, value {}", get(ov_value(&v, name), "value").pretty());
            assert_eq!(changed, [name]);
            assert!(same(get(ov_value(&v, name), "value"), &J::Int(i64::from(to.abs()))), "{name}");
        }
    }

    #[test]
    fn feat_a_graph_the_overview_stands_for_that_is_gone_is_named_and_the_rest_of_the_view_still_works() {
        let Some((es, _)) = base_view() else { return };
        for name in ["MoblinClub.brain.wait.module", "MoblinClub.brain.landbattle.module", "Enemy_Moblin_Club.brain.root"] {
            let less: Vec<Entry> = es.iter().filter(|e| e.name != format!("AI/{name}.ainb")).cloned().collect();
            assert_eq!(less.len() + 1, es.len(), "{name}");
            let v: J = run(&less, &rec(""), None);
            let o: &J = get(&v, "overview");
            eprintln!("{name}: {}", text(o, "error"));
            assert!(text(o, "error").contains(name), "{name}: {}", text(o, "error"));
            assert!(list(o, "states").is_empty() && list(o, "arrows").is_empty(), "{name}");
            assert!(!list(level(&v, "fight"), "cards").is_empty(), "{name}");
        }
    }

    #[test]
    fn feat_every_value_the_overview_offers_can_be_set_as_it_says_and_reads_back_changed_with_one_line_in_the_list() {
        let Some((es, v)) = base_view() else { return };
        for (owner, x) in ov_values(&v) {
            let (name, set): (String, &J) = (text(x, "name"), get(x, "set"));
            let shown: J = match get(x, "value") {
                J::Bool(b) => J::Bool(!b),
                J::Int(i) => J::Int(i + 2),
                n => J::Num(n.as_f64().unwrap() + 2.0),
            };
            let to: J = match &shown {
                J::Num(f) => J::Num(f * get(x, "scale").as_f64().unwrap()),
                other => other.clone(),
            };
            let ch: Vec<String> = list(set, "paths").iter().map(|p| format!(r#"{{"op": "data", "file": "{}", "path": "{}", "to": {}}}"#, text(set, "file"), p.as_str().unwrap(), to.pretty().trim())).collect();
            let w: J = run(&es, &rec(&ch.join(", ")), None);
            assert_eq!(get(&w, "refusal"), &J::Null, "{name}: {}", get(&w, "refusal").pretty());
            let now: &J = ov_value(&w, &name);
            assert!(same(get(now, "value"), &shown) && get(now, "changed") == &J::Bool(true), "{name}: {}", now.pretty());
            assert!(same(get(now, "base"), get(x, "base")), "{name}");
            assert_eq!(ov_values(&w).iter().filter(|(_, y)| get(y, "changed") == &J::Bool(true)).count(), 1, "{name}");
            let words: Vec<String> = list(&w, "changes").iter().map(|y| y.as_str().unwrap().to_string()).collect();
            eprintln!("{owner}: {words:?}");
            assert_eq!(words.len(), 1, "{words:?}");
            assert!(words[0].to_lowercase().contains(&name.to_lowercase()) && !words[0].contains("File ") && !words[0].contains("to -"), "{words:?}");
        }
    }
}
