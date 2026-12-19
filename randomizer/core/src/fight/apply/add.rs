use std::collections::BTreeMap as BM;

use super::graph::{bytes, KINDS};
use super::Fail;
use crate::ainb::build::{NIn, NOut, Slot, Spec, Src, IDLE, LINKED, PTR, QUERY};
use crate::ainb::Ainb;
use crate::error::{Error as E, Res};
use crate::fight::cards::{Card as Tpl, Cards, Field, FieldSlot, Node, Type};
use crate::fight::recipe::{class_of, Kind, Refusal};
use crate::json::Json as J;
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};

const OPEN_NODE: &str = "ExecuteGenericDummyAction";
const OPEN_SEED: &str = "ootrr fight open exit";
const STR: usize = 3;

pub struct Kit {
    pub cards: Cards,
    pub base: String,
    pub asb: Vec<u8>,
    pub graphs: BM<String, Ainb>,
    pub own: Vec<Ainb>,
}

pub struct Added<'k> {
    pub card: &'k Tpl,
    pub els: BM<String, usize>,
    pub made: Vec<usize>,
    pub first: usize,
}

pub struct Open {
    pub node: Option<usize>,
    pub owners: Vec<(usize, String)>,
}

fn key(pack: &str, graph: &str) -> String {
    format!("{pack}|{graph}")
}

pub fn kit(rf: &mut Romfs, base: &str, base_pack: &[Entry], cards: &[&str]) -> Res<Kit> {
    let all: Cards = Cards::load()?;
    let mut graphs: BM<String, Ainb> = BM::new();
    let mut packs: BM<String, Vec<Entry>> = BM::new();
    for s in cards.iter().filter_map(|c| all.card(c)).flat_map(|c| c.sources.iter()) {
        if graphs.contains_key(&key(&s.pack, &s.graph)) {
            continue;
        }
        if !packs.contains_key(&s.pack) {
            let es: Vec<Entry> = sarc::parse(&rf.read_zs(&format!("Pack/{}.pack.zs", s.pack))?)?;
            packs.insert(s.pack.clone(), es);
        }
        let es: &[Entry] = packs.get(&s.pack).map_or(&[], Vec::as_slice);
        let e: &Entry = es.iter().find(|e| e.name == s.graph).ok_or_else(|| E::Msg(format!("fight cards: {} holds no {}", s.pack, s.graph)))?;
        graphs.insert(key(&s.pack, &s.graph), Ainb::parse(&e.data)?);
    }
    let mut own: Vec<Ainb> = Vec::new();
    for e in base_pack.iter().filter(|e| e.name.ends_with(".ainb")) {
        own.push(Ainb::parse(&e.data)?);
    }
    let asb: Vec<u8> = rf.read_zs(&format!("AS/{base}.root.asb.zs"))?;
    Ok(Kit { cards: all, base: base.to_string(), asb, graphs, own })
}

impl Added<'_> {
    pub fn exit(&self, name: &str) -> Result<usize, String> {
        match self.card.exits.iter().find(|x| x.name == name).and_then(|x| self.els.get(&x.node)) {
            Some(&el) => Ok(el),
            None => Err(format!("{} has the exits {:?}, not {name}", self.card.name, self.card.exits.iter().map(|x| x.name.as_str()).collect::<Vec<&str>>())),
        }
    }

    pub fn field(&self, key: &str) -> Result<(usize, String), Refusal> {
        let f: &Field = field_of(self.card, key)?;
        let el: usize = *self.els.get(&f.node).ok_or_else(|| Refusal::new(Kind::NoInput, format!("{} has no node {}", self.card.name, f.node)))?;
        Ok((el, f.name.clone()))
    }
}

fn field_of<'c>(c: &'c Tpl, key: &str) -> Result<&'c Field, Refusal> {
    let f: &Field = c.field(key).ok_or_else(|| Refusal::new(Kind::NoInput, format!("{} has no value {key}; its values are {:?}", c.name, c.fields.iter().map(|f| f.key.as_str()).collect::<Vec<&str>>())))?;
    if let Some(row) = c.node(&f.node).and_then(|n| n.action_root_row.as_deref()) {
        return Err(Refusal::new(Kind::ActionRoot, format!("{key} of {} is kept in his action root, row {row}: one setting for every use of that action, and format 1 does not reach the action root", c.name)));
    }
    Ok(f)
}

fn kind_of(t: Type) -> usize {
    match t {
        Type::S32 => 0,
        Type::Bool => 1,
        Type::F32 => 2,
        Type::Str => STR,
    }
}

fn fits(k: usize, v: &J) -> bool {
    if k == STR {
        matches!(v, J::Str(_))
    } else {
        bytes(k, v).is_some()
    }
}

fn value(a: &mut Ainb, k: usize, v: &J, what: &str) -> Res<Vec<u8>> {
    match v {
        J::Str(s) if k == STR => Ok(a.pool.add(s).to_le_bytes().to_vec()),
        _ => bytes(k, v).map(|b| b.to_vec()).ok_or_else(|| E::Msg(format!("fight cards: {what}: {v} does not fit {}", KINDS.get(k).unwrap_or(&"its kind")))),
    }
}

fn donor_value(a: &mut Ainb, d: &Ainb, x: &Slot) -> Vec<u8> {
    if x.k != STR {
        return x.val.clone();
    }
    let at: u32 = u32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
    a.pool.add(d.s(at)).to_le_bytes().to_vec()
}

pub(super) fn reads(x: &Slot) -> bool {
    x.src != -1 || x.flags & LINKED != 0
}

pub(super) fn donor<'k>(kit: &'k Kit, c: &Tpl, n: &Node) -> Option<(&'k Ainb, usize)> {
    let hit = |d: &'k Ainb| (0..d.els.len()).find(|&e| class_of(d, e) == n.class && (n.el_type == 0 || d.el_type(e) == n.el_type)).map(|e| (d, e));
    c.sources.iter().filter_map(|s| kit.graphs.get(&key(&s.pack, &s.graph))).chain(kit.own.iter()).find_map(hit)
}

fn out_kind(a: &Ainb, el: usize, name: &str) -> Res<usize> {
    a.slots(el)[2].iter().find(|o| o.name == name).map(|o| o.k).ok_or_else(|| E::Msg(format!("fight cards: {} has no output {name}", class_of(a, el))))
}

fn open_node(a: &mut Ainb, open: &mut Open) -> Res<usize> {
    if let Some(o) = open.node {
        return Ok(o);
    }
    let o: usize = a.add_node(&Spec::node(OPEN_NODE, OPEN_SEED))?;
    open.node = Some(o);
    Ok(o)
}

fn build(a: &mut Ainb, kit: &Kit, c: &Tpl, n: &Node, seed: &str, els: &BM<String, usize>, vals: &BM<(String, bool, String), J>, open: &mut Open) -> Res<usize> {
    let what: String = format!("card {} node {}", c.id, n.id);
    let (d, e): (&Ainb, usize) = donor(kit, c, n).ok_or_else(|| E::Msg(format!("fight cards: {what}: no {} in the card's source graphs or in the enemy's own", n.class)))?;
    let [props, ins, outs]: [Vec<Slot>; 3] = d.slots(e);
    for ((id, input, name), _) in vals.iter().filter(|x| x.0 .0 == n.id) {
        if !(if *input { &ins } else { &props }).iter().any(|x| x.name == name.as_str()) {
            return Err(E::Msg(format!("fight cards: card {} node {id}: the game's {} has no {name}", c.id, n.class)));
        }
    }
    let val = |input: bool, name: &str| vals.get(&(n.id.clone(), input, name.to_string()));
    let mut s: Spec = Spec::node(d.el_name(e), seed);
    s.ty = d.el_type(e);
    s.role = d.role(e) & QUERY;
    s.link_extra = d.params[e].group(0).first().map_or(0, |p| p.extra.len());
    for p in &props {
        let v: Vec<u8> = match val(false, p.name) {
            Some(j) => value(a, p.k, j, &what)?,
            None => donor_value(a, d, p),
        };
        s.props.push((p.k, p.name, v));
    }
    for x in &ins {
        let src: Src = match (c.links.iter().find(|l| !l.child && l.to == n.id && l.input.as_deref() == Some(x.name)), val(true, x.name)) {
            (Some(l), _) => {
                let from: usize = *els.get(&l.from).ok_or_else(|| E::Msg(format!("fight cards: {what}: {} is not built yet", l.from)))?;
                let out: &str = l.output.as_deref().unwrap_or("");
                let k: usize = out_kind(a, from, out)?;
                Src::Link(from, a.read_out(from, k, out)?)
            }
            (None, Some(j)) => Src::Const(value(a, x.k, j, &what)?),
            (None, None) if reads(x) => return Err(E::Msg(format!("fight cards: {what}: the game's {} reads its input {} from elsewhere, and the card neither links it nor gives it a value", n.class, x.name))),
            (None, None) if x.k == PTR => Src::Idle(Vec::new()),
            (None, None) => {
                let v: Vec<u8> = donor_value(a, d, x);
                if x.flags & IDLE == IDLE {
                    Src::Idle(v)
                } else {
                    Src::Const(v)
                }
            }
        };
        s.ins.push(NIn { k: x.k, name: x.name, class: x.class, src });
    }
    for o in &outs {
        s.outs.push(NOut { k: o.k, name: o.name, class: o.class, read: false });
    }
    for l in c.links.iter().filter(|l| l.child && l.from == n.id) {
        let to: usize = *els.get(&l.to).ok_or_else(|| E::Msg(format!("fight cards: {what}: {} is not built yet", l.to)))?;
        s.kids.push((to, l.exit.as_deref().unwrap_or("")));
    }
    if c.exits.iter().any(|x| x.node == n.id) {
        let o: usize = open_node(a, open)?;
        s.kids.extend(c.exits.iter().filter(|x| x.node == n.id).map(|x| (o, x.name.as_str())));
    }
    s.props.sort_by_key(|p| (p.0, p.1.to_lowercase()));
    s.ins.sort_by_key(|x| (x.k, x.name.to_lowercase()));
    s.outs.sort_by_key(|x| (x.k, x.name.to_lowercase()));
    a.add_node(&s)
}

fn shared(a: &Ainb, n: &Node) -> Option<usize> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&e| class_of(a, e) == n.class && (n.el_type == 0 || a.el_type(e) == n.el_type)).collect();
    match hits.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

fn ready(c: &Tpl, n: &Node, els: &BM<String, usize>) -> bool {
    c.links.iter().all(|l| if l.child { l.from != n.id || els.contains_key(&l.to) } else { l.to != n.id || els.contains_key(&l.from) })
}

pub fn add<'k>(a: &mut Ainb, kit: &'k Kit, what: &str, id: &str, card: &str, values: &[(String, J)], open: &mut Open) -> Result<Added<'k>, Fail> {
    let r = |k: Kind, t: String| Fail::Refused(Refusal::new(k, t).at_card(id));
    let c: &Tpl = kit.cards.card(card).ok_or_else(|| r(Kind::NoCard, format!("there is no card {card}; the cards are {:?}", kit.cards.cards.iter().map(|c| c.id.as_str()).collect::<Vec<&str>>())))?;
    if let Some(m) = c.clips_in(&kit.asb).into_iter().find(|x| !x.has) {
        return Err(r(Kind::NoClip, format!("{} plays the clip {}, and {} has no clip of that name", c.name, m.name, kit.base)));
    }
    let mut vals: BM<(String, bool, String), J> = BM::new();
    for n in &c.nodes {
        vals.extend(n.props.iter().map(|(k, v)| ((n.id.clone(), false, k.clone()), v.clone())));
        vals.extend(n.inputs.iter().map(|(k, v)| ((n.id.clone(), true, k.clone()), v.clone())));
    }
    for (k, v) in values {
        let f: &Field = field_of(c, k).map_err(|e| Fail::Refused(e.at_card(id)))?;
        if !fits(kind_of(f.ty), v) {
            return Err(r(Kind::BadValue, format!("{k} of {} is {}, the value {v} does not fit it", c.name, KINDS[kind_of(f.ty)])));
        }
    }
    for f in c.fields.iter().filter(|f| c.node(&f.node).is_some_and(|n| n.action_root_row.is_none())) {
        let v: J = values.iter().find(|x| x.0 == f.key).map_or(f.default.clone(), |x| x.1.clone());
        vals.insert((f.node.clone(), f.slot == FieldSlot::Input, f.name.clone()), v);
    }
    let mut els: BM<String, usize> = BM::new();
    for n in c.nodes.iter().filter(|n| n.shared && n.action_root_row.is_none()) {
        if let Some(e) = shared(a, n) {
            els.insert(n.id.clone(), e);
        }
    }
    let mut made: Vec<usize> = Vec::new();
    while let Some(n) = c.nodes.iter().find(|n| n.action_root_row.is_none() && !els.contains_key(&n.id) && ready(c, n, &els)) {
        let el: usize = build(a, kit, c, n, &format!("ootrr fight {what} {id} {}", n.id), &els, &vals, open)?;
        els.insert(n.id.clone(), el);
        made.push(el);
    }
    if let Some(n) = c.nodes.iter().find(|n| n.action_root_row.is_none() && !els.contains_key(&n.id)) {
        return Err(E::Msg(format!("fight cards: card {card}: node {} waits on a link that never comes", n.id)).into());
    }
    for (node, out) in &c.needs_linked {
        let el: usize = *els.get(node).ok_or_else(|| E::Msg(format!("fight cards: card {card}: no node {node}")))?;
        let k: usize = out_kind(a, el, out)?;
        a.read_out(el, k, out)?;
    }
    let tops: Vec<usize> = made.iter().copied().filter(|&e| a.role(e) & QUERY == 0 && !c.links.iter().any(|l| l.child && els.get(&l.to) == Some(&e))).collect();
    let [first] = tops.as_slice() else {
        return Err(E::Msg(format!("fight cards: card {card} has {} nodes that could run first", tops.len())).into());
    };
    open.owners.extend(made.iter().map(|&e| (e, id.to_string())));
    let first: usize = *first;
    Ok(Added { card: c, els, made, first })
}
