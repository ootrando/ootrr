use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::add::{self, Added, Kit, Open};
use super::verify;
use super::{Adds, Fail, Note, Put};
use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{retitle, root, set_root, Ainb, Plug};
use crate::custom_enemies::readback as rb;
use crate::error::Error as E;
use crate::fight::cards::Names;
use crate::fight::recipe::{label_of, resolve, Card, Change, Kind, Refusal, Source, Target};
use crate::json::Json as J;

const END_NODE: &str = "ExecuteGenericDummyAction";
const END_SEED: &str = "ootrr fight end";
const LOOP_SEED: &str = "ootrr fight loop";
const FIGHT: &str = "fight:";
const SEQUENTIAL: u16 = 2;
const SIMULTANEOUS: u16 = 3;
const ROWS: [u16; 2] = [SEQUENTIAL, SIMULTANEOUS];
pub const KINDS: [&str; 5] = ["a whole number", "true or false", "a number", "a text", "a direction"];

type Ids<'k> = BM<String, Added<'k>>;

enum Exit {
    New,
    Old(usize),
}

enum Dest {
    End,
    Node(usize),
}

enum Slot {
    In(usize),
    Prop(usize),
}

enum Step {
    Link { at: usize, from: Option<(usize, Exit, String)>, to: Dest },
    Remove { at: usize, child: usize },
    Set { at: usize, el: usize, slot: Slot, name: String, to: J },
    Feed { at: usize, el: usize, k: usize, name: String, src: usize, out: String },
}

struct Row {
    orig: Option<usize>,
    plug: Plug,
    gone: Option<usize>,
}

fn fail(r: Refusal, at: usize) -> Fail {
    Fail::Refused(r.at_change(at))
}

fn added<'a, 'k>(ids: &'a Ids<'k>, id: &str, at: usize) -> Result<&'a Added<'k>, Fail> {
    ids.get(id).ok_or_else(|| fail(Refusal::new(Kind::IdUnknown, format!("id {id} is not added in this graph")).at_card(id), at))
}

fn node(a: &Ainb, ids: &Ids, c: &Card, at: usize) -> Result<usize, Fail> {
    match c {
        Card::Node(n) => resolve(a, n).map_err(|e| fail(e, at)),
        Card::Added(id) => Ok(added(ids, id, at)?.first),
    }
}

fn exit_ref(a: &Ainb, el: usize, text: &str, at: usize) -> Result<Exit, Fail> {
    let bad = |k: Kind, t: String| fail(Refusal::new(k, t).at_card(label_of(a, el)).at_exit(text), at);
    if text == "+" {
        return if ROWS.contains(&a.el_type(el)) {
            Ok(Exit::New)
        } else {
            Err(bad(Kind::BadExit, format!("{} does not take any number of exits, so it has no +", label_of(a, el))))
        };
    }
    let kids: &[Plug] = a.params[el].group(2);
    if let Some(n) = text.strip_prefix('#') {
        let n: usize = n.parse().map_err(|_| bad(Kind::BadExit, format!("{text} is not a number after #")))?;
        let unnamed: Vec<usize> = (0..kids.len()).filter(|&j| a.pool.get(kids[j].b) == Some("")).collect();
        return match unnamed.get(n) {
            Some(&j) => Ok(Exit::Old(j)),
            None => Err(bad(Kind::NoExit, format!("{} has {} exits without a name, none is #{n}", label_of(a, el), unnamed.len()))),
        };
    }
    let hits: Vec<usize> = (0..kids.len()).filter(|&j| a.pool.get(kids[j].b) == Some(text)).collect();
    match hits.as_slice() {
        [j] => Ok(Exit::Old(*j)),
        [] => {
            let names: Vec<&str> = kids.iter().map(|q| a.s(q.b)).filter(|n| !n.is_empty()).collect();
            Err(bad(Kind::NoExit, format!("{} has no exit named {text}; its named exits are {names:?}", label_of(a, el))))
        }
        _ => Err(bad(Kind::ManyExit, format!("{} has {} exits named {text}", label_of(a, el), hits.len()))),
    }
}

fn dest(a: &Ainb, ids: &Ids, t: &Target, at: usize) -> Result<Dest, Fail> {
    match t {
        Target::End => Ok(Dest::End),
        Target::Card(c) => {
            let i: usize = node(a, ids, c, at)?;
            if a.role(i) & QUERY != 0 {
                return Err(fail(Refusal::new(Kind::BadTarget, format!("{} reads a value and cannot run as a step", label_of(a, i))).at_card(label_of(a, i)), at));
            }
            Ok(Dest::Node(i))
        }
    }
}

fn slot_of(a: &Ainb, el: usize, name: &str, at: usize) -> Result<Slot, Fail> {
    let mut hits: Vec<Slot> = (0..4).filter(|&k| a.find_in(el, k, name).is_some()).map(Slot::In).collect();
    let props: [bool; 4] = [a.prop_s32(el, name).is_some(), a.prop_bool(el, name).is_some(), a.prop_f32(el, name).is_some(), a.prop_str(el, name).is_some()];
    hits.extend((0..4).filter(|&k| props[k]).map(Slot::Prop));
    let r = |k: Kind, t: String| fail(Refusal::new(k, t).at_card(label_of(a, el)), at);
    match hits.len() {
        1 => Ok(hits.remove(0)),
        0 => Err(r(Kind::NoInput, format!("{} has no number, true or false, or text named {name}", label_of(a, el)))),
        n => Err(r(Kind::ManyMatch, format!("{} has {n} values named {name}", label_of(a, el)))),
    }
}

fn reads(a: &Ainb, from: usize, to: usize) -> bool {
    let mut todo: Vec<usize> = vec![from];
    let mut seen: BS<usize> = BS::new();
    while let Some(n) = todo.pop() {
        if n == to {
            return true;
        }
        if seen.insert(n) {
            todo.extend((0..5).flat_map(|k| a.input_ids(n, k).into_iter().filter_map(move |g| a.input(k, g))).filter_map(|x| usize::try_from(x.src).ok()));
        }
    }
    false
}

fn feed(a: &Ainb, ids: &Ids, (n, value): (&Card, &str), (source, out): (&Card, &str), at: usize) -> Result<Step, Fail> {
    let (el, name): (usize, String) = match n {
        Card::Added(id) => added(ids, id, at)?.field(value).map_err(|e| fail(e.at_card(id.as_str()), at))?,
        Card::Node(_) => (node(a, ids, n, at)?, value.to_string()),
    };
    let me: String = label_of(a, el);
    let r = |k: Kind, t: String| fail(Refusal::new(k, t).at_card(me.clone()), at);
    let [_, ins, _] = a.slots(el);
    let Some(x) = ins.iter().find(|x| x.name == name) else {
        return Err(r(Kind::NoInput, format!("{me} has no input named {name}: a feed fills an input, never a property")));
    };
    if x.k >= KINDS.len() {
        return Err(r(Kind::NotBuilt, format!("{name} on {me} holds a game object, and this version feeds only numbers, true or false, text and directions")));
    }
    if x.src <= -100 {
        return Err(r(Kind::BadValue, format!("{me} {name} is read from several places at once, and this version cannot feed it")));
    }
    let srcs: Vec<usize> = match source {
        Card::Added(id) => added(ids, id, at)?.els.values().copied().collect(),
        Card::Node(_) => vec![node(a, ids, source, at)?],
    };
    let hits: Vec<(usize, usize)> = srcs.iter().flat_map(|&s| a.slots(s)[2].iter().filter(|o| o.name == out).map(|o| (s, o.k)).collect::<Vec<(usize, usize)>>()).collect();
    let (s, k): (usize, usize) = match hits.as_slice() {
        [one] => *one,
        [] => return Err(r(Kind::NoMatch, format!("the source of {name} on {me} has no output named {out}"))),
        many => return Err(r(Kind::ManyMatch, format!("the source of {name} on {me} has {} outputs named {out}", many.len()))),
    };
    let them: String = label_of(a, s);
    if k != x.k {
        return Err(r(Kind::BadValue, format!("{name} on {me} is {}, and {out} of {them} is {}", KINDS[x.k], KINDS.get(k).unwrap_or(&"a game object"))));
    }
    if a.role(s) & QUERY == 0 {
        return Err(r(Kind::BadSource, format!("{them} is a step, not a question: this version feeds only from a question, because when a step's {out} is ready for {name} is not known yet")));
    }
    Ok(Step::Feed { at, el, k, name, src: s, out: out.to_string() })
}

pub fn bytes(k: usize, to: &J) -> Option<[u8; 4]> {
    match (k, to) {
        (0, J::Int(i)) => Some(i32::try_from(*i).ok()?.to_le_bytes()),
        (0, J::Num(f)) if f.fract() == 0.0 && f.abs() < 2e9 => Some((*f as i32).to_le_bytes()),
        (1, J::Bool(b)) => Some(u32::from(*b).to_le_bytes()),
        (2, J::Int(i)) => Some((*i as f32).to_le_bytes()),
        (2, J::Num(f)) if f.is_finite() => Some((*f as f32).to_le_bytes()),
        _ => None,
    }
}

fn plan<'k>(a: &mut Ainb, kit: Option<&'k Kit>, what: &str, items: &[(usize, &Change)], open: &mut Open) -> Result<(Vec<Step>, Ids<'k>), Fail> {
    let mut ids: Ids = BM::new();
    let mut out: Vec<Step> = Vec::new();
    for &(at, c) in items {
        match c {
            Change::Add { id, card, values, .. } => {
                let kit: &'k Kit = kit.ok_or(E::Format("fight editor: an add with no card templates loaded"))?;
                let x: Added<'k> = add::add(a, kit, what, id, card, values, open).map_err(|f| match f {
                    Fail::Refused(r) => fail(r, at),
                    b => b,
                })?;
                ids.insert(id.clone(), x);
            }
            Change::Link { from, exit, to, .. } => {
                let to: Dest = dest(a, &ids, to, at)?;
                let from: Option<(usize, Exit, String)> = match (from, exit) {
                    (Source::Start, _) => None,
                    (Source::Card(Card::Added(id)), Some(x)) => {
                        let (el, plug): (usize, String) = added(&ids, id, at)?.exit(x).map_err(|t| fail(Refusal::new(Kind::NoExit, t).at_card(id.as_str()).at_exit(x.as_str()), at))?;
                        Some((el, exit_ref(a, el, &plug, at)?, plug))
                    }
                    (Source::Card(c), Some(x)) => {
                        let el: usize = node(a, &ids, c, at)?;
                        Some((el, exit_ref(a, el, x, at)?, x.clone()))
                    }
                    (Source::Card(_), None) => return Err(fail(Refusal::new(Kind::Missing, "no key exit"), at)),
                };
                out.push(Step::Link { at, from, to });
            }
            Change::Remove { node: n, .. } => out.push(Step::Remove { at, child: node(a, &ids, n, at)? }),
            Change::Set { node: n, value, to, .. } => {
                let (el, value): (usize, String) = match n {
                    Card::Added(id) => added(&ids, id, at)?.field(value).map_err(|e| fail(e.at_card(id.as_str()), at))?,
                    Card::Node(_) => (node(a, &ids, n, at)?, value.clone()),
                };
                let slot: Slot = slot_of(a, el, &value, at)?;
                let k: usize = match slot {
                    Slot::In(k) | Slot::Prop(k) => k,
                };
                let fits: bool = match (k, to) {
                    (3, J::Str(_)) => true,
                    (3, _) => false,
                    _ => bytes(k, to).is_some(),
                };
                if !fits {
                    return Err(fail(Refusal::new(Kind::BadValue, format!("{value} on {} is {}, the value {to} does not fit it", label_of(a, el), KINDS[k])).at_card(label_of(a, el)), at));
                }
                out.push(Step::Set { at, el, slot, name: value.clone(), to: to.clone() });
            }
            Change::Feed { node: n, value, source, source_value, .. } => out.push(feed(a, &ids, (n, value), (source, source_value), at)?),
            Change::Code { .. }
            | Change::Data { .. }
            | Change::Blackboard { .. }
            | Change::ActionRoot { .. }
            | Change::Behavior { .. } => {
                return Err(fail(Refusal::new(Kind::NotBuilt, "this change is not a graph change that is built yet"), at));
            }
        }
    }
    Ok((out, ids))
}

struct Work {
    a: Ainb,
    rows: BM<usize, Vec<Row>>,
    touched: BS<usize>,
    end: Option<usize>,
    notes: Vec<Note>,
    fight: bool,
    loops: BS<usize>,
}

impl Work {
    fn rows(&mut self, el: usize) -> &mut Vec<Row> {
        let a: &Ainb = &self.a;
        self.rows.entry(el).or_insert_with(|| a.params[el].group(2).iter().enumerate().map(|(j, q)| Row { orig: Some(j), plug: q.clone(), gone: None }).collect())
    }

    fn end(&mut self) -> Result<usize, Fail> {
        if let Some(e) = self.end {
            return Ok(e);
        }
        let e: usize = self.a.add_node(&Spec::node(END_NODE, END_SEED))?;
        self.end = Some(e);
        Ok(e)
    }

    fn wraps(&self, el: usize) -> bool {
        self.fight && root(&self.a) == Some(el) && self.a.el_type(el) == SIMULTANEOUS
    }

    fn wrap(&mut self, to: usize) -> Result<usize, Fail> {
        let seed: String = format!("{LOOP_SEED} {}", self.loops.len());
        let mut s: Spec = Spec::composite(SEQUENTIAL, &seed);
        for (k, name, v) in [(0, "BusyPolicy", 0u32), (0, "NumLoop", 0), (0, "PlayPolicy", 0), (0, "ResultPolicy", 0), (1, "IsDelayJudge", 0), (1, "IsLoop", 1), (1, "IsUpdateNextInFrame", 0)] {
            s.props.push((k, name, v.to_le_bytes().to_vec()));
        }
        s.kids.push((to, ""));
        let l: usize = self.a.add_node(&s)?;
        self.loops.insert(l);
        Ok(l)
    }

    fn relink_loop(&mut self, at: usize, l: usize, to: usize, same: String) {
        let now: Option<usize> = self.rows(l).first().map(|r| r.plug.a as usize);
        if now == Some(to) {
            self.note(at, same);
            return;
        }
        if let Some(r) = self.rows(l).first_mut() {
            r.plug.a = to as u32;
        }
        self.touched.insert(l);
    }

    fn runs(&self, names: &Names, skip: Option<(usize, usize)>) -> bool {
        let live = |n: usize| -> Vec<usize> {
            match self.rows.get(&n) {
                Some(rs) => rs.iter().enumerate().filter(|(j, r)| r.gone.is_none() && skip != Some((n, *j))).map(|(_, r)| r.plug.a as usize).collect(),
                None => self.a.params[n].group(2).iter().map(|q| q.a as usize).collect(),
            }
        };
        verify::runs(&self.a, names, &live)
    }

    fn note(&mut self, at: usize, text: String) {
        self.notes.push(Note { change: at, text });
    }

    fn run(&mut self, s: &Step) -> Result<(), Fail> {
        match s {
            Step::Link { at, from, to } => {
                let to: usize = match to {
                    Dest::Node(i) => *i,
                    Dest::End => self.end()?,
                };
                let same: &str = "the start already leads there, nothing changed";
                match from {
                    None => {
                        let top: Option<usize> = root(&self.a);
                        match top {
                            Some(l) if self.loops.contains(&l) => self.relink_loop(*at, l, to, same.to_string()),
                            Some(t) if t == to => self.note(*at, same.to_string()),
                            _ if self.fight => {
                                let l: usize = self.wrap(to)?;
                                set_root(&mut self.a, l)?;
                            }
                            _ => set_root(&mut self.a, to)?,
                        }
                    }
                    Some((el, Exit::New, _)) => {
                        let to: usize = if self.wraps(*el) { self.wrap(to)? } else { to };
                        let nm: u32 = self.a.pool.add("");
                        self.touched.insert(*el);
                        self.rows(*el).push(Row { orig: None, plug: Plug { a: to as u32, b: nm, extra: Vec::new() }, gone: None });
                    }
                    Some((el, Exit::Old(j), x)) => {
                        let label: String = label_of(&self.a, *el);
                        let now: Option<usize> = self.rows(*el).iter().find(|r| r.orig == Some(*j) && r.gone.is_none()).map(|r| r.plug.a as usize);
                        let to: usize = match now {
                            Some(l) if self.wraps(*el) && self.loops.contains(&l) => {
                                self.relink_loop(*at, l, to, format!("{label} exit {x} already leads there, nothing changed"));
                                return Ok(());
                            }
                            Some(n) if self.wraps(*el) && n != to => self.wrap(to)?,
                            _ => to,
                        };
                        let state: Result<bool, usize> = {
                            let row: &mut Row = self.rows(*el).iter_mut().find(|r| r.orig == Some(*j)).ok_or(E::Format("fight editor: the exit is gone"))?;
                            match row.gone {
                                Some(g) => Err(g),
                                None if row.plug.a as usize == to => Ok(false),
                                None => {
                                    row.plug.a = to as u32;
                                    Ok(true)
                                }
                            }
                        };
                        match state {
                            Err(g) => return Err(fail(Refusal::new(Kind::NoExit, format!("{label} exit {x} was taken out by change {g}")).at_card(label).at_exit(x.as_str()), *at)),
                            Ok(true) => {
                                self.touched.insert(*el);
                            }
                            Ok(false) => self.note(*at, format!("{label} exit {x} already leads there, nothing changed")),
                        }
                    }
                }
            }
            Step::Remove { at, child } => {
                let label: String = label_of(&self.a, *child);
                let mut live: Vec<(usize, usize)> = Vec::new();
                let mut was: Option<usize> = None;
                for p in 0..self.a.els.len() {
                    for (j, r) in self.rows(p).iter().enumerate().filter(|(_, r)| r.plug.a as usize == *child) {
                        match r.gone {
                            None => live.push((p, j)),
                            Some(g) => was = Some(g),
                        }
                    }
                }
                let r = |k: Kind, t: String| fail(Refusal::new(k, t).at_card(label.clone()), *at);
                match (live.as_slice(), was) {
                    ([], Some(g)) => self.note(*at, format!("{label} was already taken out by change {g}, nothing changed")),
                    ([], None) => return Err(r(Kind::NoParent, format!("{label} has no card that runs it, so there is nothing to take it out of"))),
                    ([(p, j)], _) if ROWS.contains(&self.a.el_type(*p)) => {
                        let (p, j): (usize, usize) = (*p, *j);
                        let names: Names = Names::load()?;
                        if self.runs(&names, None) && !self.runs(&names, Some((p, j))) {
                            return Err(r(Kind::BadRemove, verify::ALONE.to_string()));
                        }
                        self.rows(p)[j].gone = Some(*at);
                        self.touched.insert(p);
                    }
                    ([(p, _)], _) => return Err(r(Kind::BadRemove, format!("{label} is run by {}, which is not a row or an At the same time: link past it instead", label_of(&self.a, *p)))),
                    (many, _) => return Err(r(Kind::ManyParents, format!("{label} is run from {} places, and a remove names only the card", many.len()))),
                }
            }
            Step::Set { at, el, slot, name, to } => {
                if let Some(t) = self.set(*at, *el, slot, name, to)? {
                    self.note(*at, t);
                }
            }
            Step::Feed { at, el, k, name, src, out } => {
                let g: usize = self.a.find_in(*el, *k, name).ok_or(E::Format("fight editor: the input is gone"))?;
                let now: i16 = self.a.input(*k, g).ok_or(E::Format("fight editor: the input is out of range"))?.src;
                let j: Option<usize> = self.a.slots(*src)[2].iter().filter(|o| o.k == *k).position(|o| o.name == out.as_str());
                let was: Option<usize> = self.a.input(*k, g).and_then(|x| usize::try_from(x.plug).ok());
                let (me, them): (String, String) = (label_of(&self.a, *el), label_of(&self.a, *src));
                if usize::try_from(now).ok() == Some(*src) && was == j {
                    self.note(*at, format!("{me} {name} already reads {out} of {them}, nothing changed"));
                } else if reads(&self.a, *src, *el) {
                    return Err(fail(Refusal::new(Kind::BadSource, format!("{them} reads {me} already, so {name} would wait on itself")).at_card(me), *at));
                } else {
                    self.a.feed(*el, *k, name, *src, out)?;
                }
            }
        }
        Ok(())
    }

    fn set(&mut self, at: usize, el: usize, slot: &Slot, name: &str, to: &J) -> Result<Option<String>, Fail> {
        let a: &mut Ainb = &mut self.a;
        match slot {
            Slot::In(k) => {
                let g: usize = a.find_in(el, *k, name).ok_or(E::Format("fight editor: the input is gone"))?;
                let x: crate::ainb::Input = a.input(*k, g).ok_or(E::Format("fight editor: the input is out of range"))?;
                let same: Option<[u8; 4]> = if *k == 3 { None } else { bytes(*k, to) };
                let fixed: bool = x.src == -1 && x.flags & 0x8000_0000 == 0;
                if fixed && ((*k == 3 && matches!(to, J::Str(s) if a.in_str(el, name) == Some(s.as_str()))) || (*k != 3 && same.is_some_and(|b| x.val == b))) {
                    return Ok(Some(format!("{} {name} already holds that value, nothing changed", label_of(a, el))));
                }
                if x.src <= -100 {
                    return Err(fail(Refusal::new(Kind::BadValue, format!("{} {name} is read from several places at once, and this version cannot fix it", label_of(a, el))).at_card(label_of(a, el)), at));
                }
                let from_query: bool = x.src >= 0 && a.query_pos(x.src as usize).is_some();
                match (*k, to) {
                    (0, _) => a.force_s32(el, name, i32::from_le_bytes(same.unwrap_or([0; 4])))?,
                    (1, _) => a.force_bool(el, name, same.is_some_and(|b| b != [0; 4]))?,
                    (2, _) => a.force_f32(el, name, f32::from_le_bytes(same.unwrap_or([0; 4])))?,
                    (_, J::Str(s)) => a.force_str(el, name, s)?,
                    _ => return Err(fail(Refusal::new(Kind::BadValue, "the value does not fit"), at)),
                };
                if from_query {
                    a.sync_queries(el)?;
                }
            }
            Slot::Prop(k) => {
                let same: Option<[u8; 4]> = if *k == 3 { None } else { bytes(*k, to) };
                let now: bool = match (*k, to) {
                    (0, _) => a.prop_s32(el, name).map(i32::to_le_bytes) == same,
                    (1, _) => a.prop_bool(el, name).map(|b| u32::from(b).to_le_bytes()) == same,
                    (2, _) => a.prop_f32(el, name).map(f32::to_le_bytes) == same,
                    (_, J::Str(s)) => a.prop_str(el, name) == Some(s.as_str()),
                    _ => false,
                };
                if now {
                    return Ok(Some(format!("{} {name} already holds that value, nothing changed", label_of(a, el))));
                }
                match (*k, to) {
                    (0, _) => a.set_prop_s32(el, name, i32::from_le_bytes(same.unwrap_or([0; 4])))?,
                    (1, _) => a.set_prop_bool(el, name, same.is_some_and(|b| b != [0; 4]))?,
                    (2, _) => a.set_prop_f32(el, name, f32::from_le_bytes(same.unwrap_or([0; 4])))?,
                    (_, J::Str(s)) => a.set_prop_str(el, name, s)?,
                    _ => return Err(fail(Refusal::new(Kind::BadValue, "the value does not fit"), at)),
                }
            }
        }
        Ok(None)
    }

    fn flush(&mut self) -> Result<(), Fail> {
        let els: Vec<usize> = self.touched.iter().copied().collect();
        for el in els {
            let rows: Vec<Plug> = self.rows(el).iter().filter(|r| r.gone.is_none()).map(|r| r.plug.clone()).collect();
            while !self.a.params[el].group(2).is_empty() {
                self.a.params[el].remove_plug(2, 0)?;
            }
            for (i, p) in rows.into_iter().enumerate() {
                self.a.params[el].add_plug(2, i, p)?;
            }
        }
        Ok(())
    }
}

fn open_exits(a: &Ainb, o: &Open, what: &str) -> Result<(), Fail> {
    let Some(n) = o.node else {
        return Ok(());
    };
    let seen: Vec<bool> = verify::reached(a);
    for (el, id) in o.owners.iter().filter(|x| seen[x.0]) {
        if let Some(q) = a.params[*el].group(2).iter().find(|q| q.a as usize == n) {
            let plug: &str = a.s(q.b);
            let x: &str = o.exit_names.get(&(*el, plug.to_string())).map_or(plug, String::as_str);
            return Err(Fail::Refused(Refusal::new(Kind::OpenExit, format!("{what}: the added card {id} runs, and its exit {x} leads nowhere: link it to a card or to end")).at_card(id.as_str()).at_exit(x)));
        }
    }
    Ok(())
}

pub fn patch(raw: &[u8], title: &str, what: &str, items: &[(usize, &Change)], kit: Option<&Kit>) -> Result<(Vec<u8>, Vec<Note>, Adds), Fail> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let mut open: Open = Open { node: None, owners: Vec::new(), exit_names: BM::new() };
    let (steps, ids): (Vec<Step>, Ids) = plan(&mut a, kit, what, items, &mut open)?;
    let mut cards: Vec<Put> = ids.into_iter().map(|(id, x)| Put { id, card: x.card.id.clone(), els: x.els, made: x.made, first: x.first, exits: x.exits, weights: x.weights, duration: x.duration }).collect();
    cards.sort_by_key(|p| p.first);
    let adds: Adds = Adds { cards, open: open.node };
    let mut w: Work = Work { a, rows: BM::new(), touched: BS::new(), end: None, notes: Vec::new(), fight: what.starts_with(FIGHT), loops: BS::new() };
    for s in &steps {
        w.run(s)?;
    }
    w.flush()?;
    open_exits(&w.a, &open, what)?;
    verify::graph(&w.a, what)?;
    retitle(&mut w.a, title);
    rb::sound(&w.a, format_args!("fight editor: {what}: "), "; ")?;
    let out: Vec<u8> = rb::graph(&w.a, rb::Keep::Links, E::Msg(format!("fight editor: the written {what} does not read back")))?;
    Ok((out, w.notes, adds))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::romfs::Romfs;
    use crate::sarc::{self, Entry};

    #[test]
    fn a_set_on_an_input_read_from_several_places_is_refused_with_its_change_and_its_card() {
        let p: PB = ootrr_game::test_romfs::path();
        if !p.join("Pack").is_dir() {
            eprintln!("skipped: no game folder at {}, set OOTRR_ROMFS and OOTRR_TESTS=all", p.display());
            return;
        }
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/AI.Global.Product.111.pack.zs").unwrap()).unwrap();
        let mut found: usize = 0;
        for e in es.iter().filter(|e| e.name.ends_with(".ainb")) {
            let Ok(a) = Ainb::parse(&e.data) else {
                continue;
            };
            for el in 0..a.els.len() {
                for k in 0..3 {
                    for g in a.input_ids(el, k) {
                        let Some(x) = a.input(k, g) else {
                            continue;
                        };
                        if x.src > -100 || found >= 20 {
                            continue;
                        }
                        let name: String = a.s(x.name).to_string();
                        let before: Ainb = a.clone();
                        let mut w: Work = Work { a: a.clone(), rows: BM::new(), touched: BS::new(), end: None, notes: Vec::new(), fight: false, loops: BS::new() };
                        let to: J = match k {
                            0 => J::Int(1),
                            1 => J::Bool(true),
                            _ => J::Num(1.0),
                        };
                        let Err(Fail::Refused(r)) = w.set(7, el, &Slot::In(k), &name, &to) else {
                            panic!("{} {}: the set was not refused", e.name, label_of(&a, el));
                        };
                        assert_eq!((r.kind, r.change), (Kind::BadValue, Some(7)));
                        assert!(r.text.contains("read from several places at once") && r.text.contains(&name), "{}", r.text);
                        assert_eq!(r.card.as_deref(), Some(label_of(&a, el).as_str()));
                        assert_eq!((w.a.els, w.a.ins, w.a.qids), (before.els, before.ins, before.qids));
                        found += 1;
                    }
                }
            }
        }
        assert!(found > 0);
        eprintln!("refused sets on inputs read from several places: {found}");
    }
}
