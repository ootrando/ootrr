use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::path::Path as P;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, fresh};
use crate::enemy_rando::data::{Data as Ed, Placement as Pl, Scope as Sc, Source as Sr};
use crate::difficulty::extras::{files, EXT};
use crate::difficulty::gates::id_for;
use crate::difficulty::surprises::DROP_TABLE_KEY;
use crate::enemy_insanity::apply::kept;
use crate::enemy_insanity::check::flag;
use crate::enemy_insanity::credit::Item;
use crate::enemy_insanity::scene::{self, Reveal};
use crate::error::{Error as E, Res};
use crate::pickup_persist::Extra;
use crate::placement::hash_of;
use crate::pot_slice::apply::check;
use crate::pot_slice::swapped::Pot;
use crate::pot_slice::targets::Give;
use crate::pot_slice::twin::logic::{self, Member, ACTOR, BOOL, CREATE, DEAD, DRIVE, FLAG, NAME, SET, STR};
use crate::pot_slice::twin::place::{before, claim, claimed, extend, group, ids, strip_drop, Claim, FIXED, MOTION, PLAIN, PRESENCE, ROOM};
use crate::pot_slice::twin::steer::file_of;
use crate::romfs::Romfs;
use crate::slice::edit::Edited;
use crate::slice::silver_rooms::{mark_read, out_word};
use crate::staging::Out;

pub const BASE: &str = "Gimmick_EnemyItem";
pub const SEED: &str = "ootrr enemy item";
pub const LIFT: f32 = 0.5;
pub const TELL: &str = "Animal_Butterfly";
pub const TELL_LIFT: f32 = 1.0;
pub const SALT: u64 = 0x454e_4d00_0000_0000;
pub const CHUNK: usize = 16;
pub const REDEAD_DEATH: &str = "System/CombinationDataTableData/Redead_game__death__DeathReasonProcedures.pp__CombinationDataTableData.bgyml";
pub const REDEAD_DELAY: f32 = 150.0;
pub const DELAY_KEY: &str = "DelayFinalDeathProceduresFrames";
pub const HOLD_KEY: &str = "IsDelayFinalDeathProcedures";
pub const WAIT_KEY: &str = "IsWaitForSignal";
pub const NO_DROP: &str = "None";
const STATIC: &str = "_Static";
const DYNAMIC: &str = "_Dynamic";
const TITLE_AT: usize = 0x08;
const ARRIVE: &str = "ArriveFrom";
const TWIN_DIST_SQ: f32 = 2.25;
const RESPAWN: &str = "RespawnTrigger";
const OUT_HOLE: &str = "OutHole";

pub fn stem(path: &str) -> &str {
    path.strip_prefix("Logic/").and_then(|s| s.strip_suffix(".ainb")).unwrap_or(path)
}

pub fn title(a: &Ainb) -> Option<&str> {
    let b: [u8; 4] = a.hdr.get(TITLE_AT..TITLE_AT + 4)?.try_into().ok()?;
    a.pool.get(u32::from_le_bytes(b))
}

fn retitle(a: &mut Ainb, path: &str) {
    let o: u32 = a.pool.add(stem(path));
    a.hdr[TITLE_AT..TITLE_AT + 4].copy_from_slice(&o.to_le_bytes());
}

pub fn names(tag: u16) -> (String, String) {
    let n: String = format!("{BASE}_{tag:04x}");
    (format!("Logic/Module/{BASE}/{n}.logic.module.ain"), format!("Logic/{n}.logic.module.ainb"))
}

pub fn pick_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ SALT)
}

pub fn tell_hash(h: u64) -> u64 {
    crate::pot_slice::twin::pick_hash(h ^ SALT ^ 1)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub loc: String,
    pub hash: u64,
    pub pick: u64,
    pub file: String,
    pub actor: String,
    pub at: [f32; 3],
    pub flag: String,
    pub owned: bool,
    pub moved: bool,
    pub tell: bool,
    pub scene: bool,
    pub small_scene: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub from: String,
    pub path: String,
    pub adds: Vec<Member>,
    pub reveals: Vec<Option<Reveal>>,
    pub tells: Vec<Option<String>>,
    pub suppress: Vec<(String, Option<String>)>,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub spots: Vec<Spot>,
    pub graphs: Vec<(String, Vec<u8>)>,
    pub copies: Vec<Copy>,
}

impl Plan {
    pub fn picks(&self) -> Vec<u64> {
        let v: BS<u64> = self.spots.iter().filter(|s| s.pick != 0).map(|s| s.pick).collect();
        v.into_iter().collect()
    }

    pub fn flags(&self) -> Vec<String> {
        let v: BS<&str> = self.spots.iter().map(|s| s.flag.as_str()).collect();
        v.into_iter().map(|s| s.to_string()).collect()
    }

    pub fn maps(&self) -> BM<String, usize> {
        let mut m: BM<String, usize> = BM::new();
        for s in &self.spots {
            *m.entry(s.file.clone()).or_insert(0) += 1;
        }
        m
    }

    pub fn tell_maps(&self) -> BS<String> {
        self.spots.iter().filter(|s| s.tell).map(|s| s.file.clone()).collect()
    }

    pub fn has_small_scene(&self) -> bool {
        self.spots.iter().any(|s| s.small_scene)
    }

    pub fn note(&self) -> Option<String> {
        if self.spots.is_empty() {
            return None;
        }
        let owned: usize = self.spots.iter().filter(|s| s.owned).count();
        let moved: usize = self.spots.iter().filter(|s| s.moved).count();
        let tells: usize = self.spots.iter().filter(|s| s.tell).count();
        let scenes: usize = self.spots.iter().filter(|s| s.scene).count();
        Some(format!(
            "Enemy items: {} enemies in {} map files hold an item that appears at their spot when they die, in place of their own drop ({} with a camera reveal scene, {} through a copy of their room's own logic in {} graphs, {} through {} new logic groups, {} of those moved from the map's dynamic file to its static one). {} carry a visual tell while their item is not taken.",
            self.spots.len(),
            self.maps().len(),
            scenes,
            owned,
            self.copies.len(),
            self.spots.len() - owned,
            self.graphs.len(),
            moved,
            tells
        ))
    }
}

pub fn members<'a>(ed: &'a Ed, loc: &str) -> Vec<&'a Pl> {
    let found: Vec<&Pl> = ed.placements.iter().filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.hash.is_some() && p.drop.as_deref() == Some(loc)).collect();
    kept(ed, found)
}

fn in_file(id: &str, f: &str) -> bool {
    match id.split_once('/') {
        None => true,
        Some((_, stem)) => f.rsplit('/').next().and_then(|n| n.strip_suffix(EXT)) == Some(stem),
    }
}

pub fn static_of(f: &str) -> Option<String> {
    let stem: &str = f.strip_suffix(EXT)?;
    if stem.ends_with(STATIC) {
        return Some(f.to_string());
    }
    stem.strip_suffix(DYNAMIC).map(|s| format!("{s}{STATIC}{EXT}"))
}

struct Files<'a> {
    all: Vec<String>,
    edits: &'a mut Vec<Edited>,
    open: BM<String, (Byml, Vec<u8>)>,
    dirty: BS<String>,
}

impl Files<'_> {
    fn get(&mut self, rf: &mut Romfs, f: &str) -> Res<&mut (Byml, Vec<u8>)> {
        if !self.open.contains_key(f) {
            let raw: Vec<u8> = match self.edits.iter().find(|e| e.file == f) {
                Some(e) => e.bytes.clone(),
                None => rf.read_zs(f)?,
            };
            self.open.insert(f.to_string(), (Byml::parse(&raw)?, raw));
        }
        self.open.get_mut(f).ok_or(E::Format("enemy items: a map file vanished"))
    }

    fn holds(&mut self, rf: &mut Romfs, f: &str, h: u64) -> Res<bool> {
        Ok(actors(&self.get(rf, f)?.0).iter().any(|a| hash_of(a) == Some(h)))
    }

    fn home(&mut self, rf: &mut Romfs, p: &Pl, h: u64) -> Res<String> {
        let dir: String = format!("Banc/{}/", p.map);
        let cands: Vec<String> = self.all.iter().filter(|f| f.starts_with(&dir) && f.ends_with(EXT) && in_file(&p.id, f) && static_of(f).is_some()).cloned().collect();
        let mut hits: Vec<String> = Vec::new();
        for f in cands {
            if self.holds(rf, &f, h)? {
                hits.push(f);
            }
        }
        match hits.as_slice() {
            [one] => Ok(one.clone()),
            _ => Err(E::Msg(format!("enemy items: {} ({h:016x}) is in {} map files of {dir}, wanted one", p.id, hits.len()))),
        }
    }

    fn write(self) -> Res<()> {
        for f in &self.dirty {
            let (y, raw): &(Byml, Vec<u8>) = self.open.get(f).ok_or(E::Format("enemy items: an edited map file vanished"))?;
            let bytes: Vec<u8> = y.write()?;
            match self.edits.iter_mut().find(|e| e.file == *f) {
                Some(e) => e.bytes = bytes,
                None => self.edits.push(Edited { file: f.clone(), old_len: raw.len(), bytes, hits: Vec::new(), used: Vec::new(), hearts: Vec::new(), wraps: Vec::new(), touched: Vec::new() }),
            }
        }
        Ok(())
    }
}

fn actors(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
}

fn list(y: &mut Byml) -> Res<&mut Vec<Node>> {
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(E::Format("enemy items: a map file has no actor list"))
}

fn tag_of(seed: &str, tags: &mut BS<u16>) -> u16 {
    let mut tag: u16 = (crate::murmur::murmur3_32(seed.as_bytes(), 0) & 0xffff) as u16;
    while !tags.insert(tag) {
        tag = tag.wrapping_add(1);
    }
    tag
}

fn tell_actor(kind: &str, h: u64, at: [f32; 3], room: Option<Node>, flag: &str) -> Node {
    let mut t: Node = actor(kind, h, at, [0.0; 3]);
    if let Some(r) = room {
        let mut dy: Node = Node::Map(Vec::new());
        dy.set(ROOM, r);
        t.set("Dynamic", dy);
    }
    t.set(PRESENCE, before(flag));
    t
}

fn pickup(item: &str, h: u64, at: [f32; 3], room: Option<Node>, flag: &str) -> Node {
    let mut p: Node = actor(item, h, at, [0.0; 3]);
    let mut dy: Node = Node::Map(Vec::new());
    if let Some(r) = room {
        dy.set(ROOM, r);
    }
    if !FIXED.contains(&item) {
        dy.set(MOTION, Node::I32(PLAIN));
    }
    if dy != Node::Map(Vec::new()) {
        p.set("Dynamic", dy);
    }
    p.set(PRESENCE, before(flag));
    p
}

pub fn no_drop(n: &mut Node) -> bool {
    let want: Node = Node::Str(NO_DROP.to_string());
    if n.get("Dynamic").and_then(|d| d.get(DROP_TABLE_KEY)) == Some(&want) {
        return false;
    }
    let mut dy: Node = match n.get("Dynamic") {
        Some(d @ Node::Map(_)) => d.clone(),
        _ => Node::Map(Vec::new()),
    };
    dy.set(DROP_TABLE_KEY, want);
    n.set("Dynamic", dy)
}

struct Job<'a> {
    loc: &'a str,
    actor: &'a str,
    pot: Option<&'a Pot>,
    tell: bool,
    p: &'a Pl,
    h: u64,
}

pub fn apply(rf: &mut Romfs, items: &[Item], pots: &[Pot], edits: &mut Vec<Edited>, extra: &Extra) -> Res<Plan> {
    if items.is_empty() && pots.is_empty() {
        return Ok(Plan::default());
    }
    apply_all(rf, crate::enemy_rando::data::data()?, items, pots, edits, extra)
}

pub fn apply_with(rf: &mut Romfs, ed: &Ed, items: &[Item], edits: &mut Vec<Edited>, extra: &Extra) -> Res<Plan> {
    apply_all(rf, ed, items, &[], edits, extra)
}

fn saved(probe: &mut Romfs, loc: &str, item: &str, actor: &str, extra: &Extra) -> Res<()> {
    crate::pickup_persist::check_swaps_with(probe, &[actor], extra)
        .map(|_| ())
        .map_err(|_| E::Msg(format!("enemy items: {loc} holds {item} ({actor}), whose pickup is not saved once taken, so it cannot stand at an enemy")))
}

pub fn apply_all(rf: &mut Romfs, ed: &Ed, items: &[Item], pots: &[Pot], edits: &mut Vec<Edited>, extra: &Extra) -> Res<Plan> {
    let mut out: Plan = Plan::default();
    if items.is_empty() && pots.is_empty() {
        return Ok(out);
    }
    let mut probe: Romfs = rf.again()?;
    let info: Byml = rf.read_byml(crate::pickup_pack::rows::ACTOR_INFO)?;
    let mut lifts: crate::pickup_pack::lift::Lifts = crate::pickup_pack::lift::Lifts::new(rf, &info)?;
    let mut jobs: Vec<Job> = Vec::new();
    for it in items {
        saved(&mut probe, &it.loc, &it.item, &it.actor, extra)?;
        let ms: Vec<&Pl> = members(ed, &it.loc);
        if ms.is_empty() {
            return Err(E::Msg(format!("enemy items: {} is named by no vanilla enemy placement", it.loc)));
        }
        for p in ms {
            let h: u64 = p.hash.ok_or_else(|| E::Msg(format!("enemy items: {} has no hash", p.id)))?;
            jobs.push(Job { loc: &it.loc, actor: &it.actor, pot: None, tell: !it.junk, p, h });
        }
    }
    for t in pots {
        let g: &Give = &t.give;
        saved(&mut probe, &g.name, &g.item, &g.actor, extra)?;
        let p: &Pl = ed
            .placements
            .iter()
            .find(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy && p.hash == Some(g.hash))
            .ok_or_else(|| E::Msg(format!("enemy items: {} is no vanilla enemy placement", g.name)))?;
        jobs.push(Job { loc: &g.name, actor: &g.actor, pot: Some(t), tell: false, p, h: g.hash });
    }
    let mut fs: Files = Files { all: files(rf)?, edits, open: BM::new(), dirty: BS::new() };
    let mut steered: BM<(String, u64), (String, bool, Vec<(String, Spot)>)> = BM::new();
    let mut here: BM<String, Vec<(String, Spot)>> = BM::new();
    for j in &jobs {
        let home: String = fs.home(rf, j.p, j.h)?;
        let stat: String = static_of(&home).ok_or_else(|| E::Msg(format!("enemy items: {home} is not a map file")))?;
        if !fs.all.contains(&stat) {
            return Err(E::Msg(format!("enemy items: {} stands in {home}, which has no {stat}", j.p.id)));
        }
        let owned: bool = claimed(&fs.get(rf, &stat)?.0, j.h);
        let moved: bool = home != stat && !owned;
        if moved && j.p.id.contains('/') {
            return Err(E::Msg(format!("enemy items: {} would move out of the file its id names", j.p.id)));
        }
        let (node, quiet): (Node, bool) = {
            let y: &mut Byml = &mut fs.get(rf, &home)?.0;
            if let Some(t) = j.pot {
                check(y, &t.give)?;
            }
            let l: &mut Vec<Node> = list(y)?;
            let k: usize = l.iter().position(|a| hash_of(a) == Some(j.h)).ok_or_else(|| E::Msg(format!("enemy items: {} left {home}", j.p.id)))?;
            let quiet: bool = if j.pot.is_some() {
                strip_drop(&mut l[k]);
                true
            } else {
                no_drop(&mut l[k])
            };
            if moved {
                (l.remove(k), quiet)
            } else {
                (l[k].clone(), quiet)
            }
        };
        if moved || quiet {
            fs.dirty.insert(home.clone());
        }
        if moved {
            list(&mut fs.get(rf, &stat)?.0)?.push(node.clone());
        }
        let kind: String = node.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let room: Option<Node> = node.get("Dynamic").and_then(|d| d.get(ROOM)).cloned();
        let in_room: bool = room.is_some();
        let (ph, fl): (u64, String) = match j.pot {
            Some(t) => (crate::pot_slice::twin::pick_hash(j.h), t.flag.clone()),
            None => (pick_hash(j.h), flag(j.h)),
        };
        let spot: [f64; 3] = j.p.item_spot.ok_or_else(|| E::Msg(format!("enemy items: {} has no item spot", j.p.id)))?;
        let lift: f32 = if extra.has(j.actor) { lifts.pack(j.actor)?.unwrap_or(0.0) } else { 0.0 };
        let at: [f32; 3] = [spot[0] as f32, spot[1] as f32 + LIFT + lift, spot[2] as f32];
        let tell_at: [f32; 3] = [at[0], spot[1] as f32 + TELL_LIFT, at[2]];
        let tell: bool = j.tell;
        let junk: bool = j.pot.is_none() && !j.tell;
        let use_scene: bool = j.pot.is_none() && scene::needs_cutscene(&kind, j.p.pos, spot);
        let small_scene: bool = use_scene && junk;
        {
            let (y, raw): &mut (Byml, Vec<u8>) = fs.get(rf, &stat)?;
            let mut check: Vec<u64> = vec![ph];
            if tell {
                check.push(tell_hash(j.h));
            }
            for n in check {
                if raw.windows(8).any(|w| w == n.to_le_bytes()) || actors(y).iter().any(|a| hash_of(a) == Some(n)) {
                    return Err(E::Msg(format!("enemy items: the hash {n:016x} made for {} is already used in {stat}", j.p.id)));
                }
            }
            if use_scene {
                scene::check_free(y, raw, j.h, &stat, &j.p.id)?;
            }
            let l: &mut Vec<Node> = list(y)?;
            l.push(pickup(j.actor, ph, at, room.clone(), &fl));
            if tell {
                l.push(tell_actor(TELL, tell_hash(j.h), tell_at, room.clone(), &fl));
            }
            if use_scene {
                let (req, anc, _, _): (Node, Node, u64, u64) = scene::actors(j.h, ph, at, room, scene::event_for(junk));
                l.push(req);
                l.push(anc);
            }
        }
        fs.dirty.insert(stat.clone());
        let s: Spot = Spot { loc: j.loc.to_string(), hash: j.h, pick: ph, file: stat.clone(), actor: j.actor.to_string(), at, flag: fl, owned, moved, tell, scene: use_scene, small_scene };
        if owned {
            let c: Claim = claim(&fs.get(rf, &stat)?.0, j.h).ok_or_else(|| E::Msg(format!("enemy items: {} is steered by more than one logic group, or not by its own id", j.p.id)))?;
            steered.entry((stat.clone(), c.group)).or_insert_with(|| (c.module.clone(), in_room, Vec::new())).2.push((c.id, s));
        } else {
            here.entry(stat.clone()).or_default().push((kind, s));
        }
    }
    let mut tagged: BS<u16> = BS::new();
    for ((stat, g), (from, in_room, spots)) in steered {
        let y: &mut Byml = &mut fs.get(rf, &stat)?.0;
        let mut taken: Vec<String> = ids(y, g);
        let mut refs: Vec<(String, u64)> = Vec::new();
        let mut adds: Vec<Member> = Vec::new();
        let mut reveals: Vec<Option<Reveal>> = Vec::new();
        let mut tells: Vec<Option<String>> = Vec::new();
        for (id, s) in &spots {
            let pick: String = id_for(&s.actor, &format!("{SEED} {stat} {} pick", s.hash), &taken);
            taken.push(pick.clone());
            refs.push((pick.clone(), s.pick));
            adds.push(Member { id: id.clone(), pick, flag: s.flag.clone() });
            if s.scene {
                reveals.push(Some(scene::ids(&stat, s.hash, &mut taken, &mut refs)));
            } else {
                reveals.push(None);
            }
            if s.tell {
                let tid: String = id_for(TELL, &format!("{SEED} {stat} {} tell", s.hash), &taken);
                taken.push(tid.clone());
                refs.push((tid.clone(), tell_hash(s.hash)));
                tells.push(Some(tid));
            } else {
                tells.push(None);
            }
        }
        let file: String = file_of(&from).ok_or_else(|| E::Msg(format!("enemy items: {from} is not a graph")))?;
        if in_room {
            let uses: usize = y.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|v| v.as_arr()).map(|gs| gs.iter().filter(|gr| gr.get("Logic").and_then(|v| v.as_str()) == Some(&from)).count()).unwrap_or(0);
            if uses != 1 {
                return Err(E::Msg(format!("enemy items: {from} is referenced by {uses} logic groups in {stat}, cannot edit in place")));
            }
        }
        let (module, path): (String, String) = if in_room {
            (from.clone(), file.clone())
        } else {
            names(tag_of(&format!("{SEED} {stat} steered {g}"), &mut tagged))
        };
        let suppress: Vec<(String, Option<String>)> = arrival_twins(y, g, &spots)?;
        extend(y, g, &from, &module, &refs)?;
        out.copies.push(Copy { from: file, path, adds, reveals, tells, suppress });
        out.spots.extend(spots.into_iter().map(|s| s.1));
    }
    let mut seen_copies: BS<&str> = BS::new();
    for c in &out.copies {
        if !seen_copies.insert(c.path.as_str()) {
            return Err(E::Msg(format!("enemy items: {} is scheduled for more than one copy", c.path)));
        }
    }
    let mut template: Option<Vec<u8>> = None;
    for (stat, spots) in here {
        for (ci, chunk) in spots.chunks(CHUNK).enumerate() {
            let (y, raw): &mut (Byml, Vec<u8>) = fs.get(rf, &stat)?;
            let mut taken: Vec<String> = Vec::new();
            let mut refs: Vec<(String, u64)> = Vec::new();
            let mut ms: Vec<Member> = Vec::new();
            let mut reveals: Vec<Option<Reveal>> = Vec::new();
            let mut tells: Vec<Option<String>> = Vec::new();
            for (kind, s) in chunk {
                let id: String = id_for(kind, &format!("{SEED} {stat} {} enemy", s.hash), &taken);
                taken.push(id.clone());
                let pick: String = id_for(&s.actor, &format!("{SEED} {stat} {} pick", s.hash), &taken);
                taken.push(pick.clone());
                refs.push((id.clone(), s.hash));
                refs.push((pick.clone(), s.pick));
                ms.push(Member { id, pick, flag: s.flag.clone() });
                if s.scene {
                    reveals.push(Some(scene::ids(&stat, s.hash, &mut taken, &mut refs)));
                } else {
                    reveals.push(None);
                }
                if s.tell {
                    let tid: String = id_for(TELL, &format!("{SEED} {stat} {} tell", s.hash), &taken);
                    taken.push(tid.clone());
                    refs.push((tid.clone(), tell_hash(s.hash)));
                    tells.push(Some(tid));
                } else {
                    tells.push(None);
                }
            }
            let (module, path): (String, String) = names(tag_of(&format!("{SEED} {stat} {ci}"), &mut tagged));
            let gh: u64 = fresh(&[raw.as_slice()], &format!("{SEED} {stat} group {ci}"));
            group(y, gh, &module, &refs)?;
            if template.is_none() {
                template = Some(rf.read(logic::GRAPH)?);
            }
            let t: &[u8] = template.as_deref().ok_or(E::Format("enemy items: no template graph"))?;
            let bytes: Vec<u8> = build_with_reveals(t, &ms, &reveals, &tells, Some(&path))?;
            out.graphs.push((path, bytes));
            out.spots.extend(chunk.iter().map(|s| s.1.clone()));
        }
    }
    fs.write()?;
    for path in out.graphs.iter().map(|g| &g.0).chain(out.copies.iter().filter(|c| c.path != c.from).map(|c| &c.path)) {
        if rf.has(path)? {
            return Err(E::Msg(format!("enemy items: the game already ships {path}")));
        }
    }
    Ok(out)
}

fn enemy_node(a: &mut Ainb, id: &str) -> Res<usize> {
    logic::unused(a, id)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let on: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name).idle(BOOL, CREATE, on);
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

fn checked(a: &Ainb, what: &str) -> Res<Vec<u8>> {
    let bad: Vec<String> = audit(a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("enemy items: {what} no longer checks out: {}", bad.join(", "))));
    }
    let out: Vec<u8> = a.write()?;
    if Ainb::parse(&out)?.write()? != out {
        return Err(E::Msg(format!("enemy items: {what} does not read back")));
    }
    Ok(out)
}

pub fn build(template: &[u8], ms: &[Member]) -> Res<Vec<u8>> {
    build_with(template, ms, None)
}

pub fn build_for(template: &[u8], ms: &[Member], path: &str) -> Res<Vec<u8>> {
    build_with(template, ms, Some(path))
}

fn build_with(template: &[u8], ms: &[Member], path: Option<&str>) -> Res<Vec<u8>> {
    let none: Vec<Option<Reveal>> = vec![None; ms.len()];
    let no_tells: Vec<Option<String>> = vec![None; ms.len()];
    build_with_reveals(template, ms, &none, &no_tells, path)
}

fn wire_tell(a: &mut Ainb, dead: (usize, i16), id: &str) -> Res<()> {
    logic::unused(a, id)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let on: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name).idle(BOOL, CREATE, on);
    s = s.linked(BOOL, "Logic_Delete", dead.0, dead.1).idle(BOOL, "RespawnTrigger", zero).spare(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)?;
    Ok(())
}

fn wire_pickup(a: &mut Ainb, create: (usize, i16), m: &Member) -> Res<()> {
    logic::unused(a, &m.pick)?;
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let name: Vec<u8> = a.pool.add(&m.pick).to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {}", m.pick);
    let mut s: Spec = Spec::node(ACTOR, &seed).prop(STR, NAME, name).linked(BOOL, CREATE, create.0, create.1);
    s = s.idle(BOOL, "Logic_Delete", zero.clone()).idle(BOOL, "RespawnTrigger", zero).out(BOOL, DEAD).spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    let taken: usize = a.add_node(&s)?;
    let fl: Vec<u8> = a.pool.add(&m.flag).to_le_bytes().to_vec();
    let seed2: String = format!("{SEED} {} set", m.pick);
    let mut t: Spec = Spec::node(SET, &seed2).idle(0, "GameDataArrayIndex", (-1i32).to_le_bytes().to_vec()).linked(BOOL, DRIVE, taken, 0).constant(STR, FLAG, fl);
    t.role = QUERY;
    a.add_node(&t)?;
    Ok(())
}

fn build_with_reveals(template: &[u8], ms: &[Member], reveals: &[Option<Reveal>], tells: &[Option<String>], path: Option<&str>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(template)?;
    if let Some(p) = path {
        retitle(&mut a, p);
    }
    let q: Option<usize> = if reveals.iter().any(|r| r.is_some()) {
        Some(scene::quiet(&mut a, path.unwrap_or(SEED))?)
    } else {
        None
    };
    for ((m, rev), tell) in ms.iter().zip(reveals.iter()).zip(tells.iter()) {
        let at: usize = enemy_node(&mut a, &m.id)?;
        match (rev, q) {
            (Some(r), Some(qn)) => {
                let create: (usize, i16) = scene::wire(&mut a, r, (at, 0), &m.flag, qn)?;
                wire_pickup(&mut a, create, m)?;
            }
            _ => logic::reveal(&mut a, at, m)?,
        }
        if let Some(tid) = tell {
            wire_tell(&mut a, (at, 0), tid)?;
        }
    }
    checked(&a, "a new logic graph")
}

pub fn dead_of(a: &Ainb, i: usize) -> Option<i16> {
    let n: u32 = a.params.get(i)?.ioe[BOOL][3];
    (0..n).filter_map(|k| i16::try_from(k).ok()).find(|k| out_word(a, i, *k).is_some_and(|w| a.s(w & 0x3fff_ffff) == DEAD))
}

pub fn node_named(a: &Ainb, id: &str) -> Res<usize> {
    let hits: Vec<usize> = (0..a.els.len()).filter(|&i| a.prop_str(i, NAME) == Some(id)).collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        _ => Err(E::Msg(format!("enemy items: the room graph has {} nodes named {id}", hits.len()))),
    }
}

fn pos_of(a: &Node) -> Option<[f32; 3]> {
    let v: &[Node] = a.get("Translate")?.as_arr()?;
    if v.len() != 3 {
        return None;
    }
    let f = |n: &Node| match n {
        Node::F32(x) => Some(*x),
        Node::F64(x) => Some(*x as f32),
        _ => None,
    };
    Some([f(&v[0])?, f(&v[1])?, f(&v[2])?])
}

fn dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dy, dz): (f32, f32, f32) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    dx * dx + dy * dy + dz * dz
}

fn arrive_presence(a: &Node) -> Option<(String, bool)> {
    let p: &Node = a.get(PRESENCE)?;
    let name: &str = p.get("FlagName")?.as_str()?;
    if !name.contains(ARRIVE) {
        return None;
    }
    let neg: bool = p.get("IsNegation") == Some(&Node::Bool(true));
    Some((name.to_string(), neg))
}

fn group_refs(y: &Byml, g: u64) -> Vec<(String, u64)> {
    let Some(gs) = y.root.get(crate::pot_slice::twin::place::GROUPS).and_then(|v| v.as_arr()) else {
        return Vec::new();
    };
    let Some(gr) = gs.iter().find(|gr| hash_of(gr) == Some(g)) else {
        return Vec::new();
    };
    let Some(rs) = gr.get("References").and_then(|v| v.as_arr()) else {
        return Vec::new();
    };
    rs.iter()
        .filter_map(|r| {
            let id: &str = r.get("Id")?.as_str()?;
            let h: u64 = match r.get("Reference")? {
                Node::U64(v) => *v,
                Node::I64(v) => *v as u64,
                _ => return None,
            };
            Some((id.to_string(), h))
        })
        .collect()
}

fn arrival_twins(y: &mut Byml, g: u64, spots: &[(String, Spot)]) -> Res<Vec<(String, Option<String>)>> {
    let counted: BS<u64> = spots.iter().map(|(_, s)| s.hash).collect();
    let grefs: Vec<(String, u64)> = group_refs(y, g);
    let info: BM<u64, (String, Option<[f32; 3]>, Option<(String, bool)>)> = actors(y)
        .iter()
        .filter_map(|a| {
            let h: u64 = hash_of(a)?;
            let kind: String = a.get("Gyaml").and_then(|v| v.as_str()).unwrap_or("").to_string();
            Some((h, (kind, pos_of(a), arrive_presence(a))))
        })
        .collect();
    let mut clear: BS<u64> = BS::new();
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (id, s) in spots {
        let Some((kind, pos, pres)) = info.get(&s.hash) else { continue };
        if let Some((flag_name, neg)) = pres {
            clear.insert(s.hash);
            let mut best: Option<(f32, &str)> = None;
            for (ref_id, ref_h) in &grefs {
                if counted.contains(ref_h) {
                    continue;
                }
                let Some((rk, rpos, rpres)) = info.get(ref_h) else { continue };
                if rk != kind || rpres.as_ref().is_none_or(|(rf, rn)| rf != flag_name || *rn != !neg) {
                    continue;
                }
                let d: f32 = match (pos, rpos) {
                    (Some(a), Some(b)) => dist_sq(*a, *b),
                    _ => f32::MAX,
                };
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, ref_id.as_str()));
                }
            }
            if let Some((_, twin_id)) = best {
                if !out.iter().any(|(x, _)| x == twin_id) {
                    out.push((twin_id.to_string(), None));
                }
            }
        } else if let Some(a) = pos {
            for (ref_id, ref_h) in &grefs {
                if counted.contains(ref_h) {
                    continue;
                }
                let Some((rk, Some(b), _)) = info.get(ref_h) else { continue };
                if rk == kind && dist_sq(*a, *b) < TWIN_DIST_SQ && !out.iter().any(|(x, _)| x == ref_id) {
                    out.push((ref_id.clone(), Some(id.clone())));
                }
            }
        }
    }
    if !clear.is_empty() {
        for a in list(y)?.iter_mut() {
            if hash_of(a).is_some_and(|h| clear.contains(&h)) {
                a.remove(PRESENCE);
            }
        }
    }
    Ok(out)
}

fn reads_arrive(a: &Ainb, el: usize, depth: usize) -> bool {
    if depth == 0 || el >= a.els.len() {
        return false;
    }
    if a.in_str(el, "GameDataNameBool").is_some_and(|s| s.contains(ARRIVE)) {
        return true;
    }
    for g in a.input_ids(el, BOOL) {
        let Some(x) = a.input(BOOL, g) else { continue };
        if let Ok(src) = usize::try_from(x.src)
            && reads_arrive(a, src, depth - 1)
        {
            return true;
        }
        if x.src <= -100 {
            let start: usize = (-100 - i32::from(x.src)) as usize;
            for k in 0..x.plug as usize {
                let o: usize = (start + k) * 8;
                if let Some(b) = a.multi.get(o..o + 2) {
                    let node: usize = u16::from_le_bytes([b[0], b[1]]) as usize;
                    if reads_arrive(a, node, depth - 1) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn create_reads_arrive(a: &Ainb, at: usize) -> bool {
    let Some(g) = a.find_in(at, BOOL, CREATE) else { return false };
    let Some(x) = a.input(BOOL, g) else { return false };
    usize::try_from(x.src).is_ok_and(|src| reads_arrive(a, src, 3))
}

fn set_create(a: &mut Ainb, at: usize, on: bool) -> Res<()> {
    let Some(g) = a.find_in(at, BOOL, CREATE) else { return Ok(()) };
    let Some(x) = a.input(BOOL, g) else { return Ok(()) };
    if let Ok(src) = usize::try_from(x.src)
        && let Some(j) = a.params[at].group(0).iter().position(|p| p.a as usize == src && a.s(p.b) == CREATE)
    {
        a.params[at].remove_plug(0, j)?;
    }
    a.set_in_link(BOOL, g, -1, 0)?;
    a.set_in_flags(BOOL, g, crate::ainb::build::IDLE)?;
    a.set_in_val(BOOL, g, &u32::from(on).to_le_bytes())?;
    a.sync_queries(at)
}

fn adopt_one(a: &mut Ainb, m: &Member, rev: Option<&Reveal>, tell: Option<&str>, q: Option<usize>) -> Res<()> {
fn fix_exit_create(a: &mut Ainb, at: usize) -> Res<()> {
    let Some(cg) = a.find_in(at, BOOL, CREATE) else { return Ok(()) };
    let Some(ci) = a.input(BOOL, cg) else { return Ok(()) };
    let Ok(src) = usize::try_from(ci.src) else { return Ok(()) };
    let Some(w) = out_word(a, src, ci.plug) else { return Ok(()) };
    if a.s(w & 0x3fff_ffff) != OUT_HOLE {
        return Ok(());
    }
    let Some(rg) = a.find_in(at, BOOL, RESPAWN) else { return Ok(()) };
    let Some(ri) = a.input(BOOL, rg) else { return Ok(()) };
    if ri.src != -1 {
        return Ok(());
    }
    a.set_in_link(BOOL, cg, -1, 0)?;
    a.set_in_flags(BOOL, cg, crate::ainb::build::IDLE)?;
    a.set_in_val(BOOL, cg, &1u32.to_le_bytes())?;
    a.set_in_link(BOOL, rg, ci.src, ci.plug)?;
    a.set_in_flags(BOOL, rg, 0)?;
    let hit: Vec<usize> = a.params[at].plugs.iter().enumerate().filter(|(_, p)| p.a == src as u32 && a.s(p.b) == CREATE).map(|(j, _)| j).collect();
    let name: u32 = a.pool.add(RESPAWN);
    for j in hit {
        a.params[at].plugs[j].b = name;
    }
    Ok(())
}

    logic::unused(a, &m.pick)?;
    let at: usize = node_named(a, &m.id)?;
    if a.role(at) != QUERY {
        return Err(E::Msg(format!("enemy items: the node {} ({}) is not a query node", m.id, a.el_name(at))));
    }
    if create_reads_arrive(a, at) {
        set_create(a, at, true)?;
    }
    fix_exit_create(a, at)?;
    let dead: i16 = dead_of(a, at).ok_or_else(|| E::Msg(format!("enemy items: the node {} ({}) has no Dead output", m.id, a.el_name(at))))?;
    mark_read(a, at, dead)?;
    let create: (usize, i16) = match (rev, q) {
        (Some(r), Some(qn)) => scene::wire(a, r, (at, dead), &m.flag, qn)?,
        _ => (at, dead),
    };
    wire_pickup(a, create, m)?;
    if let Some(tid) = tell {
        wire_tell(a, (at, dead), tid)?;
    }
    Ok(())
}

pub fn adopt(owner: &[u8], adds: &[Member]) -> Res<Vec<u8>> {
    adopt_as(owner, adds, None)
}

pub fn adopt_as(owner: &[u8], adds: &[Member], path: Option<&str>) -> Res<Vec<u8>> {
    let none: Vec<Option<Reveal>> = vec![None; adds.len()];
    let no_tells: Vec<Option<String>> = vec![None; adds.len()];
    adopt_with_reveals(owner, adds, &none, &no_tells, &[], path)
}

fn create_and_gate(a: &Ainb, at: usize) -> Option<(usize, usize, (i16, i16))> {
    let g: usize = a.find_in(at, BOOL, CREATE)?;
    let mut src: usize = usize::try_from(a.input(BOOL, g)?.src).ok()?;
    if a.el_name(src) == scene::DELAY {
        let dg: usize = a.find_in(src, BOOL, "Bool")?;
        src = usize::try_from(a.input(BOOL, dg)?.src).ok()?;
    }
    if a.el_name(src) != "OperateAND" {
        return None;
    }
    let mg: usize = a.find_in(src, BOOL, "BoolMulti")?;
    let mx: crate::ainb::Input = a.input(BOOL, mg)?;
    if mx.src >= 0 {
        return Some((src, mg, (mx.src, mx.plug)));
    }
    if mx.src <= -100 && mx.plug == 2 {
        let start: usize = (-100 - i32::from(mx.src)) as usize;
        let o: usize = start * 8;
        let b: &[u8] = a.multi.get(o..o + 4)?;
        let n: i16 = u16::from_le_bytes([b[0], b[1]]) as i16;
        let p: i16 = i16::from_le_bytes([b[2], b[3]]);
        return Some((src, mg, (n, p)));
    }
    None
}

fn adopt_with_reveals(owner: &[u8], adds: &[Member], reveals: &[Option<Reveal>], tells: &[Option<String>], suppress: &[(String, Option<String>)], path: Option<&str>) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(owner)?;
    if let Some(p) = path {
        retitle(&mut a, p);
    }
    let q: Option<usize> = if reveals.iter().any(|r| r.is_some()) {
        Some(scene::quiet(&mut a, path.unwrap_or(SEED))?)
    } else {
        None
    };
    for ((m, rev), tell) in adds.iter().zip(reveals.iter()).zip(tells.iter()) {
        adopt_one(&mut a, m, rev.as_ref(), tell.as_deref(), q)?;
    }
    for (id, peer) in suppress {
        let node: usize = node_named(&a, id)?;
        match peer {
            None => set_create(&mut a, node, false)?,
            Some(_) if create_reads_arrive(&a, node) => set_create(&mut a, node, false)?,
            Some(pid) => {
                let pnode: usize = node_named(&a, pid)?;
                if let (Some((and_a, mg_a, trig_a)), Some((and_b, _, trig_b))) = (create_and_gate(&a, pnode), create_and_gate(&a, node))
                    && and_a != and_b
                    && trig_a == trig_b
                {
                    a.set_in_link(BOOL, mg_a, trig_a.0, trig_a.1)?;
                    a.sync_queries(and_a)?;
                    set_create(&mut a, node, false)?;
                }
            }
        }
    }
    checked(&a, "a copied room graph")
}

fn enemy_of_create(a: &Ainb, p: usize) -> Option<String> {
    let y: crate::ainb::Input = a.find_in(p, BOOL, CREATE).and_then(|g| a.input(BOOL, g))?;
    let src: usize = usize::try_from(y.src).ok()?;
    if let Some(id) = a.prop_str(src, NAME) {
        return Some(id.to_string());
    }
    if a.el_name(src) != scene::LATCH {
        return None;
    }
    let l: crate::ainb::Input = a.find_in(src, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g))?;
    let either: usize = usize::try_from(l.src).ok()?;
    let m: crate::ainb::Input = a.find_in(either, BOOL, "BoolMulti").and_then(|g| a.input(BOOL, g))?;
    if m.src > -100 {
        return None;
    }
    let start: usize = (-100 - i32::from(m.src)) as usize;
    for k in 0..m.plug as usize {
        let o: usize = (start + k) * 8;
        let node: usize = u16::from_le_bytes([a.multi[o], a.multi[o + 1]]) as usize;
        if a.el_name(node) == scene::DELAY {
            let d: crate::ainb::Input = a.find_in(node, BOOL, "Bool").and_then(|g| a.input(BOOL, g))?;
            return usize::try_from(d.src).ok().and_then(|e| a.prop_str(e, NAME)).map(str::to_string);
        }
    }
    None
}

pub fn wired(a: &Ainb) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for i in a.find_els(SET) {
        let Some(f) = a.in_str(i, FLAG).filter(|f| f.starts_with(crate::enemy_insanity::check::FLAG_HEAD)) else { continue };
        let Some(x) = a.find_in(i, BOOL, DRIVE).and_then(|g| a.input(BOOL, g)) else { continue };
        let Ok(p) = usize::try_from(x.src) else { continue };
        let Some(pick) = a.prop_str(p, NAME) else { continue };
        let Some(id) = enemy_of_create(a, p) else { continue };
        out.push(Member { id, pick: pick.to_string(), flag: f.to_string() });
    }
    out
}

fn source(rf: &Romfs, work: &P, outs: &[Out], path: &str) -> Res<Vec<u8>> {
    if let Some(o) = outs.iter().rev().find(|o| o.path == path) {
        return Ok(o.z.clone());
    }
    let local: std::path::PathBuf = path.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    if local.is_file() {
        return Ok(std::fs::read(&local)?);
    }
    rf.read(path)
}

pub fn quick_redead(raw: &[u8]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let cell: &mut Node = y.root.get_mut("CellList").and_then(|c| c.get_mut("LifeDepleted___Data")).ok_or(E::Format("enemy items: the redead death table has no LifeDepleted cell"))?;
    if !cell.set(DELAY_KEY, Node::F32(REDEAD_DELAY)) || !cell.set(HOLD_KEY, Node::Bool(true)) || !cell.set(WAIT_KEY, Node::Bool(false)) {
        return Err(E::Format("enemy items: the redead LifeDepleted cell is not a map"));
    }
    y.write()
}

fn put_out(outs: &mut Vec<Out>, path: String, old_if_new: usize, z: Vec<u8>) {
    let new: usize = z.len();
    if let Some(o) = outs.iter_mut().rev().find(|o| o.path == path) {
        o.new = new;
        o.z = z;
    } else {
        outs.push(Out { path, old: old_if_new, new, z });
    }
}

pub fn stage(rf: &mut Romfs, work: &P, outs: &mut Vec<Out>, plan: &Plan) -> Res<()> {
    for (path, bytes) in &plan.graphs {
        put_out(outs, path.clone(), 0, bytes.clone());
    }
    for c in &plan.copies {
        let raw: Vec<u8> = source(rf, work, outs, &c.from)?;
        let renamed: Option<&str> = (c.path != c.from).then_some(c.path.as_str());
        let z: Vec<u8> = adopt_with_reveals(&raw, &c.adds, &c.reveals, &c.tells, &c.suppress, renamed)?;
        let old: usize = if c.path == c.from { raw.len() } else { 0 };
        put_out(outs, c.path.clone(), old, z);
    }
    if !plan.spots.is_empty() {
        let raw: Vec<u8> = source(rf, work, outs, REDEAD_DEATH)?;
        let z: Vec<u8> = quick_redead(&raw)?;
        put_out(outs, REDEAD_DEATH.to_string(), raw.len(), z);
    }
    Ok(())
}

pub fn sources() -> Vec<String> {
    vec![logic::GRAPH.to_string(), crate::pickup_pack::rows::ACTOR_INFO.to_string(), REDEAD_DEATH.to_string(), scene::FLOW_PATH.to_string()]
}

#[cfg(test)]
mod tests;
