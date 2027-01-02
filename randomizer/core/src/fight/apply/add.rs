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
    pub exits: Vec<(String, usize, String, String)>,
    pub weights: Vec<i32>,
    pub duration: Option<f64>,
}

pub struct Open {
    pub node: Option<usize>,
    pub owners: Vec<(usize, String)>,
    pub exit_names: BM<(usize, String), String>,
}

fn key(pack: &str, graph: &str) -> String {
    format!("{pack}|{graph}")
}

pub fn kit(rf: &mut Romfs, base: &str, base_pack: &[Entry], cards: &[&str]) -> Res<Kit> {
    kit_with(rf, base, base_pack, cards, Cards::load()?)
}

pub fn kit_with(rf: &mut Romfs, base: &str, base_pack: &[Entry], cards: &[&str], all: Cards) -> Res<Kit> {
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
    pub fn exit(&self, name: &str) -> Result<(usize, String), String> {
        if !self.exits.is_empty() {
            if let Some((_, el, plug, _)) = self.exits.iter().find(|x| x.0 == name) {
                return Ok((*el, plug.clone()));
            }
            if self.exits.len() == 2 {
                if name == "o0" {
                    return Ok((self.exits[0].1, self.exits[0].2.clone()));
                }
                if name == "o1" {
                    return Ok((self.exits[1].1, self.exits[1].2.clone()));
                }
            }
            let names: Vec<&str> = self.exits.iter().map(|x| x.0.as_str()).collect();
            return Err(format!("{} has the exits {names:?}, not {name}", self.card.name));
        }
        match self.card.exits.iter().find(|x| x.name == name).and_then(|x| self.els.get(&x.node)) {
            Some(&el) => Ok((el, name.to_string())),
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
        return Err(Refusal::new(Kind::ActionRoot, format!("{key} on {} is stored in the action root (row {row}): shared across all uses of this action and read-only in format 1", c.name)));
    }
    Ok(f)
}

fn kind_of(t: Type) -> usize {
    match t {
        Type::S32 => 0,
        Type::Bool => 1,
        Type::F32 => 2,
        Type::Str | Type::StrList => STR,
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
    let exact: Option<(&'k Ainb, usize)> = c.sources.iter().filter(|s| s.role == n.id && s.class == n.class && (n.el_type == 0 || s.el_type == n.el_type)).find_map(|s| {
        let d: &'k Ainb = kit.graphs.get(&key(&s.pack, &s.graph))?;
        s.find(d).into_iter().next().map(|e| (d, e))
    });
    if exact.is_some() {
        return exact;
    }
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
        let link: Option<&crate::fight::cards::Link> = c.links.iter().find(|l| !l.child && l.to == n.id && l.input.as_deref() == Some(x.name));
        let src: Src = match (link, val(true, x.name)) {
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

fn parse_weights(v: &J) -> Result<Vec<i32>, String> {
    let s: &str = v.as_str().ok_or_else(|| "weights must be a comma-separated list of whole percents".to_string())?;
    let mut ws: Vec<i32> = Vec::new();
    for part in s.split(',') {
        let n: i32 = part.trim().parse().map_err(|_| format!("weights: {part:?} is not a whole number"))?;
        if !(0..=100).contains(&n) {
            return Err(format!("weights: {n} must be between 0 and 100"));
        }
        ws.push(n);
    }
    if !(2..=8).contains(&ws.len()) {
        return Err(format!("weights must have 2 to 8 outcomes, got {}", ws.len()));
    }
    let sum: i32 = ws.iter().sum();
    if sum != 100 {
        return Err(format!("weights must add up to 100, got {sum}"));
    }
    Ok(ws)
}

fn add_random<'k>(a: &mut Ainb, kit: &'k Kit, c: &'k Tpl, what: &str, id: &str, ws: &[i32], open: &mut Open) -> Result<Added<'k>, Fail> {
    let sel_n: &Node = c.node("sel").ok_or_else(|| E::Msg("fight cards: at_random has no sel node".to_string()))?;
    let rnd_n: &Node = c.node("rnd").ok_or_else(|| E::Msg("fight cards: at_random has no rnd node".to_string()))?;
    let n_sel: usize = ws.len() - 1;
    let o: usize = open_node(a, open)?;
    let mut sels: Vec<usize> = vec![0; n_sel];
    let mut els: BM<String, usize> = BM::new();
    let mut made: Vec<usize> = Vec::new();
    for i in (0..n_sel).rev() {
        let rem: i32 = ws[i..].iter().sum();
        let max: f64 = if rem > 0 { f64::from(rem) } else { 100.0 };
        let thr: f64 = if rem > 0 { f64::from(ws[i]) } else { 0.0 };
        let mut rvals: BM<(String, bool, String), J> = BM::new();
        for (k, v) in &rnd_n.props {
            rvals.insert((rnd_n.id.clone(), false, k.clone()), v.clone());
        }
        for (k, v) in &rnd_n.inputs {
            rvals.insert((rnd_n.id.clone(), true, k.clone()), v.clone());
        }
        rvals.insert((rnd_n.id.clone(), true, "Max".to_string()), J::Num(max));
        let rnd_seed: String = if i == 0 { format!("ootrr fight {what} {id} rnd") } else { format!("ootrr fight {what} {id} rnd_{i}") };
        let rnd_el: usize = build(a, kit, c, rnd_n, &rnd_seed, &els, &rvals, open)?;
        let mut svals: BM<(String, bool, String), J> = BM::new();
        for (k, v) in &sel_n.props {
            svals.insert((sel_n.id.clone(), false, k.clone()), v.clone());
        }
        for (k, v) in &sel_n.inputs {
            svals.insert((sel_n.id.clone(), true, k.clone()), v.clone());
        }
        svals.insert((sel_n.id.clone(), true, "F32Base".to_string()), J::Num(thr));
        let mut local: BM<String, usize> = BM::new();
        local.insert("rnd".to_string(), rnd_el);
        let sel_seed: String = if i == 0 { format!("ootrr fight {what} {id} sel") } else { format!("ootrr fight {what} {id} sel_{i}") };
        let sel_el: usize = build(a, kit, c, sel_n, &sel_seed, &local, &svals, open)?;
        if i + 1 < n_sel {
            let next: usize = sels[i + 1];
            if let Some(j) = a.params[sel_el].group(2).iter().position(|q| a.pool.get(q.b) == Some("if_false")) {
                let mut p: crate::ainb::Plug = a.params[sel_el].group(2)[j].clone();
                p.a = next as u32;
                a.params[sel_el].remove_plug(2, j)?;
                a.params[sel_el].add_plug(2, j, p)?;
            }
        }
        sels[i] = sel_el;
        made.push(rnd_el);
        made.push(sel_el);
        if i == 0 {
            els.insert("rnd".to_string(), rnd_el);
            els.insert("sel".to_string(), sel_el);
        } else {
            els.insert(format!("rnd_{i}"), rnd_el);
            els.insert(format!("sel_{i}"), sel_el);
        }
    }
    let mut exits: Vec<(String, usize, String, String)> = Vec::new();
    if ws.len() == 2 {
        exits.push(("if_true".to_string(), sels[0], "if_true".to_string(), format!("{}%", ws[0])));
        exits.push(("if_false".to_string(), sels[0], "if_false".to_string(), format!("{}%", ws[1])));
    } else {
        for i in 0..n_sel {
            exits.push((format!("o{i}"), sels[i], "if_true".to_string(), format!("{}%", ws[i])));
        }
        exits.push((format!("o{n_sel}"), sels[n_sel - 1], "if_false".to_string(), format!("{}%", ws[n_sel])));
    }
    for (ex_name, el, plug, _) in &exits {
        open.exit_names.insert((*el, plug.clone()), ex_name.clone());
    }
    let _ = o;
    open.owners.extend(made.iter().map(|&e| (e, id.to_string())));
    Ok(Added { card: c, els, made, first: sels[0], exits, weights: ws.to_vec(), duration: None })
}

fn parse_duration(v: &J) -> Result<f64, String> {
    let n: f64 = v.as_f64().ok_or_else(|| "duration must be a number of frames".to_string())?;
    if !n.is_finite() || n < 0.0 {
        return Err(format!("duration {n} must be 0 or greater"));
    }
    Ok(n)
}

fn add_timed<'k>(a: &mut Ainb, kit: &'k Kit, c: &'k Tpl, what: &str, id: &str, dur: f64, open: &mut Open) -> Result<Added<'k>, Fail> {
    let call_n: &Node = c.node("call").ok_or_else(|| E::Msg(format!("fight cards: {} has no call node", c.id)))?;
    let mut vals: BM<(String, bool, String), J> = BM::new();
    for (k, v) in &call_n.props {
        vals.insert((call_n.id.clone(), false, k.clone()), v.clone());
    }
    for (k, v) in &call_n.inputs {
        vals.insert((call_n.id.clone(), true, k.clone()), v.clone());
    }
    let mut els: BM<String, usize> = BM::new();
    let call_el: usize = build(a, kit, c, call_n, &format!("ootrr fight {what} {id} call"), &els, &vals, open)?;
    els.insert("call".to_string(), call_el);
    if dur <= 0.0 {
        let made: Vec<usize> = vec![call_el];
        open.owners.extend(made.iter().map(|&e| (e, id.to_string())));
        return Ok(Added { card: c, els, made, first: call_el, exits: Vec::new(), weights: Vec::new(), duration: Some(0.0) });
    }
    let cnt_n: Node = Node { id: "count".to_string(), class: "ExecuteGenericCounter".to_string(), el_type: 0, shared: false, action_root_row: None, props: Vec::new(), inputs: Vec::new() };
    let mut cvals: BM<(String, bool, String), J> = BM::new();
    cvals.insert(("count".to_string(), false, "ResultBeforeFinish".to_string()), J::Int(0));
    cvals.insert(("count".to_string(), false, "ResultOnFinish".to_string()), J::Int(2));
    cvals.insert(("count".to_string(), false, "BaseFrameTime".to_string()), J::Num(dur));
    cvals.insert(("count".to_string(), false, "RandomTimeMax".to_string()), J::Num(0.0));
    let cnt_el: usize = build(a, kit, c, &cnt_n, &format!("ootrr fight {what} {id} count"), &els, &cvals, open)?;
    let sim_n: Node = Node { id: "both".to_string(), class: "Simultaneous".to_string(), el_type: 3, shared: false, action_root_row: None, props: Vec::new(), inputs: Vec::new() };
    let mut svals: BM<(String, bool, String), J> = BM::new();
    svals.insert(("both".to_string(), false, "EndPolicy".to_string()), J::Int(0));
    svals.insert(("both".to_string(), false, "ResultPolicy".to_string()), J::Int(1));
    let sim_el: usize = build(a, kit, c, &sim_n, &format!("ootrr fight {what} {id} both"), &els, &svals, open)?;
    let nm: u32 = a.pool.add("");
    a.params[sim_el].add_plug(2, 0, crate::ainb::Plug { a: cnt_el as u32, b: nm, extra: Vec::new() })?;
    a.params[sim_el].add_plug(2, 1, crate::ainb::Plug { a: call_el as u32, b: nm, extra: Vec::new() })?;
    els.insert("count".to_string(), cnt_el);
    els.insert("both".to_string(), sim_el);
    let made: Vec<usize> = vec![call_el, cnt_el, sim_el];
    open.owners.extend(made.iter().map(|&e| (e, id.to_string())));
    Ok(Added { card: c, els, made, first: sim_el, exits: Vec::new(), weights: Vec::new(), duration: Some(dur) })
}

pub fn add<'k>(a: &mut Ainb, kit: &'k Kit, what: &str, id: &str, card: &str, values: &[(String, J)], open: &mut Open) -> Result<Added<'k>, Fail> {
    let r = |k: Kind, t: String| Fail::Refused(Refusal::new(k, t).at_card(id));
    let c: &Tpl = kit.cards.card(card).ok_or_else(|| r(Kind::NoCard, format!("there is no card {card}; the cards are {:?}", kit.cards.cards.iter().map(|c| c.id.as_str()).collect::<Vec<&str>>())))?;
    if let Some(m) = c.clips_in(&kit.asb).into_iter().find(|x| !x.has) {
        return Err(r(Kind::NoClip, format!("{} plays the clip {}, and {} has no clip of that name", c.name, m.name, kit.base)));
    }
    if card == "at_random"
        && let Some((_, wv)) = values.iter().find(|x| x.0 == "weights")
    {
        let ws: Vec<i32> = parse_weights(wv).map_err(|t| r(Kind::BadValue, t))?;
        return add_random(a, kit, c, what, id, &ws, open);
    }
    if card == "stand_still" || card == "look_around" {
        if let Some((k, _)) = values.iter().find(|x| x.0 != "duration") {
            return Err(r(Kind::NoInput, format!("{} has no value {k}", c.name)));
        }
        let dur: f64 = match values.iter().find(|x| x.0 == "duration") {
            Some((_, dv)) => parse_duration(dv).map_err(|t| r(Kind::BadValue, t))?,
            None => 0.0,
        };
        return add_timed(a, kit, c, what, id, dur, open);
    }
    let play_dur: Option<f64> = if card == "play_anim" {
        match values.iter().find(|x| x.0 == "duration") {
            Some((_, dv)) => Some(parse_duration(dv).map_err(|t| r(Kind::BadValue, t))?),
            None => None,
        }
    } else {
        None
    };
    let mut vals: BM<(String, bool, String), J> = BM::new();
    for n in &c.nodes {
        vals.extend(n.props.iter().map(|(k, v)| ((n.id.clone(), false, k.clone()), v.clone())));
        vals.extend(n.inputs.iter().map(|(k, v)| ((n.id.clone(), true, k.clone()), v.clone())));
    }
    for (k, v) in values {
        if card == "play_anim" && k == "duration" {
            continue;
        }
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
    let mut first: usize = *first;
    if let Some(dur) = play_dur
        && dur > 0.0
    {
        let cnt_n: Node = Node { id: "count".to_string(), class: "ExecuteGenericCounter".to_string(), el_type: 0, shared: false, action_root_row: None, props: Vec::new(), inputs: Vec::new() };
        let mut cvals: BM<(String, bool, String), J> = BM::new();
        cvals.insert(("count".to_string(), false, "ResultBeforeFinish".to_string()), J::Int(0));
        cvals.insert(("count".to_string(), false, "ResultOnFinish".to_string()), J::Int(2));
        cvals.insert(("count".to_string(), false, "BaseFrameTime".to_string()), J::Num(dur));
        cvals.insert(("count".to_string(), false, "RandomTimeMax".to_string()), J::Num(0.0));
        let cnt_el: usize = build(a, kit, c, &cnt_n, &format!("ootrr fight {what} {id} count"), &els, &cvals, open)?;
        let sim_n: Node = Node { id: "both".to_string(), class: "Sequential".to_string(), el_type: 2, shared: false, action_root_row: None, props: Vec::new(), inputs: Vec::new() };
        let mut svals: BM<(String, bool, String), J> = BM::new();
        svals.insert(("both".to_string(), false, "IsLoop".to_string()), J::Bool(false));
        svals.insert(("both".to_string(), false, "NumLoop".to_string()), J::Int(0));
        svals.insert(("both".to_string(), false, "BusyPolicy".to_string()), J::Int(0));
        svals.insert(("both".to_string(), false, "PlayPolicy".to_string()), J::Int(0));
        svals.insert(("both".to_string(), false, "ResultPolicy".to_string()), J::Int(0));
        svals.insert(("both".to_string(), false, "IsDelayJudge".to_string()), J::Bool(false));
        svals.insert(("both".to_string(), false, "IsUpdateNextInFrame".to_string()), J::Bool(false));
        let sim_el: usize = build(a, kit, c, &sim_n, &format!("ootrr fight {what} {id} both"), &els, &svals, open)?;
        let nm: u32 = a.pool.add("");
        a.params[sim_el].add_plug(2, 0, crate::ainb::Plug { a: first as u32, b: nm, extra: Vec::new() })?;
        a.params[sim_el].add_plug(2, 1, crate::ainb::Plug { a: cnt_el as u32, b: nm, extra: Vec::new() })?;
        els.insert("count".to_string(), cnt_el);
        els.insert("both".to_string(), sim_el);
        made.push(cnt_el);
        made.push(sim_el);
        first = sim_el;
    }
    open.owners.extend(made.iter().map(|&e| (e, id.to_string())));
    Ok(Added { card: c, els, made, first, exits: Vec::new(), weights: Vec::new(), duration: play_dur })
}
