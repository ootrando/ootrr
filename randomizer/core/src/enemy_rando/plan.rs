use std::collections::{BTreeMap as Tree, BTreeSet as Set, HashMap as Map};

use crate::enemy_rando::data::{self as ed, Age, Data, Kind, Placement, Scope, Source, RANK_MIN};
use crate::custom_enemies::moblin_spear as rl;
use crate::enemy_insanity::pick::counts;
use crate::difficulty::size_data::SizeTable;
use crate::difficulty::size_place as sp;
use crate::enemy_rando::joint_budget::{self as jb, Joints, JOINT_BUDGET};
use crate::enemy_rando::write::clings as cl;
use crate::enemy_rando::swap_mix::{self as mx, Mix, RANKS};
use crate::enemy_rando::swap_plando::Entry;
use crate::error::{Error as E, Res};
use crate::rng::Rng;

pub const PASSES: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub id: String,
    pub map: String,
    pub hash: u64,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Keep {
    NotSwappable,
    GateNotTraced,
    GateGuardsOff,
    NotPlaceable,
    NoKindFits,
    DrewOwnKind,
    Cap,
    NoTrade,
}

impl Keep {
    pub fn name(self) -> &'static str {
        match self {
            Keep::NotSwappable => "can_be_swapped false",
            Keep::GateNotTraced => "gate not traced",
            Keep::GateGuardsOff => "gate guards_can_be_swapped false",
            Keep::NotPlaceable => "shuffle: its kind has can_be_randomly_placed false",
            Keep::NoKindFits => "no kind fits",
            Keep::DrewOwnKind => "drew_its_own_kind",
            Keep::Cap => "joint_budget",
            Keep::NoTrade => "shuffle: no spot to trade with",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub picks: Vec<Pick>,
    pub kept: Vec<(String, Keep)>,
    pub warn: Vec<String>,
}

pub struct Fits<'a> {
    pub at: Vec<Vec<&'a Kind>>,
    pub must: Set<&'a str>,
    pub filtered: bool,
}

fn vanilla(p: &Placement) -> bool {
    p.source == Source::Vanilla && p.scope == Scope::Enemy
}

pub fn present(d: &Data) -> impl Iterator<Item = (usize, &Placement)> + '_ {
    d.placements.iter().enumerate().filter(|(_, p)| vanilla(p))
}

pub fn termed(d: &Data) -> Set<&str> {
    d.gates.values().filter(|g| g.qualifies()).flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).collect()
}

pub fn gate_refusal(d: &Data, k: &Kind, p: &Placement) -> Option<String> {
    if k.can_kill.is_some() && k.can_guard {
        return None;
    }
    let g: &str = d.gates.iter().find(|x| x.1.qualifies() && x.1.watches.iter().any(|w| w.placement == p.id))?.0.as_str();
    if !k.can_guard {
        let why: &str = k.cannot_guard_reason.as_deref().unwrap_or("cannot guard");
        return Some(format!("{} cannot guard {g} ({why})", k.id));
    }
    Some(format!("{} has no kill helper, so the item logic cannot be asked what kills it at {}, which the door of {g} waits on", k.id, p.id))
}

pub fn eligible_kinds<'a>(d: &'a Data, souls: Option<&[String]>) -> Vec<&'a Kind> {
    match souls {
        None => d.placeable(),
        Some(allowed) => d.placeable().into_iter().filter(|k| allowed.iter().any(|a| a.eq_ignore_ascii_case(k.filter_key()))).collect(),
    }
}

pub fn fits_of_with<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>) -> Fits<'a> {
    fits_of_sized(d, minibosses_anywhere, souls, None)
}

fn space_fits(k: &Kind, p: &Placement, sizes: Option<&SizeTable>) -> bool {
    match sizes {
        None => ed::resolve_spot(k, p, 1.0).is_some(),
        Some(t) => sp::any_fits_on(k, p, t),
    }
}

pub fn fits_of_sized<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>, sizes: Option<&SizeTable>) -> Fits<'a> {
    let pool: Vec<&Kind> = eligible_kinds(d, souls);
    let watched: Set<&str> = termed(d);
    let mut at: Vec<Vec<&Kind>> = vec![Vec::new(); d.placements.len()];
    for (i, p) in present(d) {
        let gated: bool = watched.contains(p.id.as_str());
        let spot_mb: bool = d.kind(&p.kind).is_some_and(Kind::is_miniboss);
        at[i] = pool
            .iter()
            .copied()
            .filter(|k| (minibosses_anywhere || k.is_miniboss() == spot_mb) && gate_refusal(d, k, p).is_none() && age_fits(k, p, gated) && space_fits(k, p, sizes) && holds(d, k, p) && rails(k, p))
            .collect();
    }
    Fits { at, must: Set::new(), filtered: souls.is_some() }
}

pub fn fits_of_souls<'a>(d: &'a Data, souls: Option<&[String]>) -> Fits<'a> {
    fits_of_with(d, true, souls)
}

pub fn fits_of(d: &Data) -> Fits<'_> {
    fits_of_with(d, true, None)
}

pub fn fits_for(d: &Data, insanity: bool) -> Fits<'_> {
    fits_for_with(d, true, None, insanity)
}

pub fn fits_for_with<'a>(d: &'a Data, minibosses_anywhere: bool, souls: Option<&[String]>, insanity: bool) -> Fits<'a> {
    holding(d, fits_of_with(d, minibosses_anywhere, souls), insanity)
}

pub fn holding<'a>(d: &'a Data, mut f: Fits<'a>, insanity: bool) -> Fits<'a> {
    if !insanity {
        return f;
    }
    f.must = crate::enemy_insanity::pick::held(d);
    for (i, p) in present(d) {
        if f.must.contains(p.id.as_str()) {
            f.at[i].retain(|k| counts(k));
        }
    }
    f
}

fn always(d: &Data) -> impl Iterator<Item = &Placement> + '_ {
    d.placements.iter().filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && p.always)
}

fn weigh(w: &[u32; RANKS], ks: &[&Kind]) -> Vec<u64> {
    ks.iter().map(|k| w[(k.rank.unwrap_or(mx::NO_RANK) - RANK_MIN) as usize] as u64).collect()
}

fn adult_ok(k: &Kind) -> bool {
    let w: ed::Dies = k.dies_by;
    let single: bool = [w.sword, w.bomb, w.hammer, w.dins_fire, w.hookshot, w.shield, w.bow, w.fire_arrows].contains(&Some(true));
    let combo: bool = k.dies_by_combo.iter().any(|c| c.iter().all(|x| matches!(*x, "sword" | "bomb" | "hammer" | "dins_fire" | "hookshot" | "shield" | "bow" | "fire_arrows")));
    single || combo
}

fn child_ok(k: &Kind) -> bool {
    let w: ed::Dies = k.dies_by;
    let single: bool = [w.sword, w.bomb, w.boomerang, w.slingshot, w.dins_fire, w.shield].contains(&Some(true));
    let combo: bool = k.dies_by_combo.iter().any(|c| c.iter().all(|x| matches!(*x, "sword" | "bomb" | "boomerang" | "slingshot" | "dins_fire" | "shield")));
    single || combo
}

pub fn age_fits(k: &Kind, p: &Placement, gated: bool) -> bool {
    if gated {
        return adult_ok(k) && child_ok(k);
    }
    match p.age {
        Age::Child => child_ok(k),
        Age::Adult => adult_ok(k),
        Age::Both => adult_ok(k) && child_ok(k),
    }
}

pub fn rails(k: &Kind, p: &Placement) -> bool {
    !rl::walks(k) || ed::resolve_spot(k, p, 1.0).or_else(|| ed::resolve_spot(k, p, 0.0)).map(|r| r.spot()).or(p.spot.as_ref()).is_some_and(rl::room_for)
}

fn open_for(k: &Kind, p: &Placement) -> bool {
    p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor))
}

fn wall_spot(d: &Data, p: &Placement) -> bool {
    d.kind(&p.kind).is_some_and(|f| !f.anchors.contains(&ed::Anchor::Floor) && (f.anchors.contains(&ed::Anchor::Wall) || p.spot.as_ref().is_some_and(|s| s.offers.iter().any(|o| o.anchor == ed::Anchor::Wall))))
}

pub fn holds(d: &Data, k: &Kind, p: &Placement) -> bool {
    if cl(k) {
        let own: bool = d.kind(&p.kind).is_some_and(|f| cl(f) && f.anchors.iter().all(|a| k.anchors.contains(a)));
        return own || open_for(k, p);
    }
    if k.anchors.contains(&ed::Anchor::Floor) && wall_spot(d, p) {
        return open_for(k, p) || p.alt_spot.as_ref().is_some_and(|a| ed::fits_at(k, Some(&a.spot), 1.0));
    }
    true
}

pub fn gate_keeps(d: &Data) -> Map<&str, Keep> {
    let mut m: Map<&str, Keep> = Map::new();
    for g in d.gates.values().filter(|g| g.by_enemies()) {
        let why: Option<Keep> = if g.opens.is_none() {
            Some(Keep::GateNotTraced)
        } else if !g.can_be_swapped {
            Some(Keep::GateGuardsOff)
        } else {
            None
        };
        let Some(k) = why else {
            continue;
        };
        for w in &g.watches {
            let e: &mut Keep = m.entry(w.placement.as_str()).or_insert(k);
            *e = (*e).min(k);
        }
    }
    m
}

pub fn plan(seed: &str, mix: Mix, d: &Data, forced: &[Entry]) -> Res<Vec<Pick>> {
    plan_with(seed, mix, d, forced, true, None)
}

pub fn plan_with(seed: &str, mix: Mix, d: &Data, forced: &[Entry], minibosses_anywhere: bool, souls: Option<&[String]>) -> Res<Vec<Pick>> {
    Ok(planned(seed, mix, d, &fits_of_with(d, minibosses_anywhere, souls), forced)?.picks)
}

pub fn names(e: &Entry, p: &Placement) -> bool {
    let Some(m) = e.map.as_deref() else {
        return true;
    };
    if m == p.map {
        return true;
    }
    match (m.strip_suffix("_Child"), m.strip_suffix("_Adult")) {
        (Some(s), _) => s == p.map && p.age != ed::Age::Adult,
        (_, Some(s)) => s == p.map && p.age != ed::Age::Child,
        _ => false,
    }
}

fn swap_fits<'a>(j: &Joints<'a>, p: &'a Placement, old: u32, new: u32) -> bool {
    new <= old || j.fits(&p.map, p.age, p.pos, new - old)
}

fn over_maps<'a>(j: &Joints<'a>) -> Set<(&'a str, u8)> {
    j.over().into_iter().map(|(m, g, _, _)| (m, g)).collect()
}

fn overrun<'a>(j: &Joints<'a>, skip: &Set<(&'a str, u8)>, why: &str, warn: &mut Vec<String>) {
    let mut worst: Tree<(&str, u8), ([f64; 3], u32)> = Tree::new();
    for (m, g, q, t) in j.over().into_iter().filter(|o| !skip.contains(&(o.0, o.1))) {
        let e: &mut ([f64; 3], u32) = worst.entry((m, g)).or_insert((q, t));
        if t > e.1 {
            *e = (q, t);
        }
    }
    for ((m, g), (q, t)) in worst {
        warn.push(format!("joint budget: {m} {} over by {} at {:.0},{:.0} ({why})", if g == 0 { "child" } else { "adult" }, t - JOINT_BUDGET, q[0], q[2]));
    }
}

pub fn planned<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>, forced: &'a [Entry]) -> Res<Plan> {
    let mut joints: Joints<'a> = Joints::of(d)?;
    let mut out: Plan = Plan::default();
    let mut done: Set<&str> = Set::new();
    for e in forced {
        let hit: Vec<&Placement> = d.at_hash(e.hash).into_iter().filter(|p| names(e, p)).collect();
        if hit.is_empty() {
            return Err(E::Msg(format!("enemy plan: the forced entry {e} names no placement in {}", ed::PLACEMENTS_FILE)));
        }
        for p in hit {
            if !done.insert(p.id.as_str()) {
                continue;
            }
            if f.must.contains(p.id.as_str()) && !d.kind(&e.kind).is_some_and(counts) {
                return Err(E::Msg(format!("enemy plan: the forced entry {e} puts {} at {}, which holds a shuffled item and needs a kind that is proven to hold one (holds_item) and has a kill rule", e.kind, p.id)));
            }
            if vanilla(p) {
                let (was, now): (u32, u32) = (jb::cost(d, &p.kind, &p.id)?, jb::cost(d, &e.kind, &p.id)?);
                match e.at {
                    Some(a) => {
                        joints.swap(&p.map, p.age, p.pos, was, 0)?;
                        joints.put(&p.map, p.age, a.map(f64::from), now);
                    }
                    None => joints.swap(&p.map, p.age, p.pos, was, now)?,
                }
            }
            if p.kind != e.kind || e.moves() {
                out.picks.push(Pick { id: p.id.clone(), map: p.map.clone(), hash: e.hash, from: p.kind.clone(), to: e.kind.clone() });
            }
        }
    }
    if mix == Mix::Vanilla {
        overrun(&joints, &Set::new(), "plando", &mut out.warn);
        return Ok(out);
    }
    let gates: Map<&str, Keep> = gate_keeps(d);
    let mut open: Vec<(usize, &'a Placement)> = Vec::new();
    for (i, p) in present(d).filter(|(_, p)| !done.contains(p.id.as_str())) {
        let why: Option<Keep> = if !p.can_be_swapped {
            Some(Keep::NotSwappable)
        } else if let Some(k) = gates.get(p.id.as_str()) {
            Some(*k)
        } else {
            None
        };
        match why {
            Some(k) => out.kept.push((p.id.clone(), k)),
            None => open.push((i, p)),
        }
    }
    if mix == Mix::Shuffle {
        shuffle(seed, d, f, &open, &mut joints, &mut out)?;
    } else {
        draw(seed, mix, d, f, &open, &mut joints, &mut out)?;
    }
    overrun(&joints, &Set::new(), "plando", &mut out.warn);
    Ok(out)
}

fn pick(p: &Placement, to: &str) -> Pick {
    Pick { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap_or(0), from: p.kind.clone(), to: to.to_string() }
}

fn row(mix: Mix) -> Res<[u32; RANKS]> {
    if !mix.ranked() {
        return Ok([1; RANKS]);
    }
    mx::weights()?.get(&mix).copied().ok_or_else(|| E::Msg(format!("enemy plan: {} has no weights in {}", mix.name(), mx::WEIGHTS_FILE)))
}

#[allow(clippy::too_many_arguments)]
fn draw<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], joints: &mut Joints<'a>, out: &mut Plan) -> Res<()> {
    let w: [u32; RANKS] = row(mix)?;
    let mut missed: usize = 0;
    for &(i, p) in open {
        if f.at[i].is_empty() {
            out.kept.push((p.id.clone(), Keep::NoKindFits));
            if f.filtered {
                missed += 1;
            }
            continue;
        }
        let was: u32 = jb::cost(d, &p.kind, &p.id)?;
        let ok: Vec<&Kind> = f.at[i].iter().copied().filter(|k| swap_fits(joints, p, was, k.joint_count)).collect();
        let other: Vec<&Kind> = ok.iter().copied().filter(|k| k.id != p.kind).collect();
        let pool: &[&Kind] = if other.is_empty() { &ok } else { &other };
        let ws: Vec<u64> = weigh(&w, pool);
        let total: u64 = ws.iter().sum();
        if total == 0 {
            out.kept.push((p.id.clone(), Keep::Cap));
            continue;
        }
        let mut rng: Rng = Rng::from_text(&format!("enemy-plan|{seed}|{}", p.id));
        let k: &Kind = pool[mx::at(&ws, rng.below(total))];
        if k.id == p.kind {
            out.kept.push((p.id.clone(), Keep::DrewOwnKind));
            continue;
        }
        joints.swap(&p.map, p.age, p.pos, was, k.joint_count)?;
        out.picks.push(pick(p, &k.id));
    }
    if missed > 0 {
        out.warn.push(format!("enemy kinds: {missed} placement(s) kept their original kind because no enabled kind fit"));
    }
    Ok(())
}

fn shuffle<'a>(seed: &str, d: &'a Data, f: &Fits<'a>, open: &[(usize, &'a Placement)], joints: &mut Joints<'a>, out: &mut Plan) -> Res<()> {
    let mut live: Vec<&'a Placement> = Vec::new();
    let mut fit: Vec<Set<&str>> = Vec::new();
    let mut cost: Vec<u32> = Vec::new();
    let mut missed: usize = 0;
    for &(i, p) in open {
        if !d.can_be_randomly_placed(&p.kind) {
            out.kept.push((p.id.clone(), Keep::NotPlaceable));
            continue;
        }
        if f.filtered && f.at[i].is_empty() {
            out.kept.push((p.id.clone(), Keep::NoKindFits));
            missed += 1;
            continue;
        }
        cost.push(jb::cost(d, &p.kind, &p.id)?);
        live.push(p);
        fit.push(f.at[i].iter().map(|k| k.id.as_str()).collect());
    }
    if missed > 0 {
        out.warn.push(format!("enemy kinds: {missed} placement(s) kept their original kind because no enabled kind fit"));
    }
    let orig: Vec<&'a str> = live.iter().map(|p| p.kind.as_str()).collect();
    let mut cur: Vec<&'a str> = orig.clone();
    let mut rng: Rng = Rng::from_text(&format!("enemy-plan|{seed}|shuffle"));
    for _ in 0..PASSES {
        let mut order: Vec<usize> = (0..live.len()).filter(|i| cur[*i] == orig[*i]).collect();
        rng.shuffle(&mut order);
        for i in order {
            if cur[i] != orig[i] {
                continue;
            }
            let a: &'a str = cur[i];
            let mates: Vec<usize> = (0..live.len())
                .filter(|j| {
                    let b: &'a str = cur[*j];
                    b != a
                        && b != orig[i]
                        && a != orig[*j]
                        && fit[i].contains(b)
                        && fit[*j].contains(a)
                        && swap_fits(joints, live[i], cost[i], cost[*j])
                        && swap_fits(joints, live[*j], cost[*j], cost[i])
                })
                .collect();
            if mates.is_empty() {
                continue;
            }
            let j: usize = mates[rng.below(mates.len() as u64) as usize];
            joints.swap(&live[i].map, live[i].age, live[i].pos, cost[i], cost[j])?;
            joints.swap(&live[j].map, live[j].age, live[j].pos, cost[j], cost[i])?;
            cur.swap(i, j);
            cost.swap(i, j);
        }
    }
    for (i, p) in live.iter().enumerate() {
        if cur[i] == orig[i] {
            out.kept.push((p.id.clone(), Keep::NoTrade));
        } else {
            out.picks.push(pick(p, cur[i]));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Add {
    pub id: String,
    pub map: String,
    pub age: Age,
    pub room: Option<i64>,
    pub kind: String,
    pub pos: [f64; 3],
    pub rot_y: f64,
    pub scale: Option<f64>,
    pub behavior: Option<String>,
}

pub const MAX_EXTRAS_PER_ROOM: usize = 12;
pub const NEAR_RADIUS_SQ: f64 = 80.0 * 80.0;
pub const MAX_NEAR_ENEMIES: usize = 120;

fn extra_kind_remap(kind: &str) -> &str {
    match kind {
        "Enemy_Guay_Fixed" => "Enemy_Guay",
        "Enemy_Wallmaster" => "Enemy_C_Wallmaster",
        "Enemy_Bubble_Red" => "Enemy_Bubble_Green",
        _ => kind,
    }
}

struct Near<'a> {
    pts: Map<(&'a str, u8), Vec<([f64; 3], usize)>>,
}

pub(crate) fn near_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx: f64 = a[0] - b[0];
    let dy: f64 = a[1] - b[1];
    let dz: f64 = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

impl<'a> Near<'a> {
    fn of(d: &'a Data, always: &[&'a Placement]) -> Near<'a> {
        let mut out: Near<'a> = Near { pts: Map::new() };
        for (_, p) in present(d) {
            out.push(p.map.as_str(), p.age, p.pos);
        }
        for p in always {
            out.push(p.map.as_str(), p.age, p.pos);
        }
        out
    }

    fn allows(&self, map: &'a str, age: Age, pos: [f64; 3]) -> bool {
        ages(age).iter().all(|g| {
            let Some(v) = self.pts.get(&(map, *g)) else {
                return true;
            };
            let mut n: usize = 0;
            for &(q, c) in v {
                if near_sq(q, pos) <= NEAR_RADIUS_SQ {
                    if c >= MAX_NEAR_ENEMIES {
                        return false;
                    }
                    n += 1;
                    if n >= MAX_NEAR_ENEMIES {
                        return false;
                    }
                }
            }
            true
        })
    }

    fn push(&mut self, map: &'a str, age: Age, pos: [f64; 3]) {
        for g in ages(age) {
            let v: &mut Vec<([f64; 3], usize)> = self.pts.entry((map, *g)).or_default();
            let mut n: usize = 1;
            for (q, c) in v.iter_mut() {
                if near_sq(*q, pos) <= NEAR_RADIUS_SQ {
                    *c += 1;
                    n += 1;
                }
            }
            v.push((pos, n));
        }
    }
}

pub fn extra_fill_index(seed: &str) -> usize {
    let mut rng: Rng = Rng::from_text(&format!("enemy-extra-fill|{seed}"));
    rng.below(ed::extra_fill_count() as u64) as usize
}

pub(crate) fn ages(a: Age) -> &'static [u8] {
    match a {
        Age::Child => &[0],
        Age::Adult => &[1],
        Age::Both => &[0, 1],
    }
}

#[derive(Debug, Default)]
pub(crate) struct Extras {
    pub(crate) adds: Vec<Add>,
    pub(crate) left: Tree<String, usize>,
    pub(crate) warn: Vec<String>,
}

impl Extras {
    pub(crate) fn note(&self) -> Option<String> {
        let n: usize = self.left.values().sum();
        let at: Vec<String> = self.left.iter().map(|(m, c)| format!("{m} {c}")).collect();
        (n > 0).then(|| format!("More enemies: {n} extras left out for the physics joint budget: {}.", at.join(", ")))
    }
}

#[cfg(test)]
pub(crate) fn extras(seed: &str, mix: Mix, extra_pct: i64, d: &Data) -> Res<Vec<Add>> {
    Ok(extras_with(seed, mix, extra_pct, d, None, &[])?.adds)
}

#[cfg(test)]
pub(crate) fn extras_with<'a>(seed: &str, mix: Mix, extra_pct: i64, d: &'a Data, groups: Option<&[String]>, base: &[Pick]) -> Res<Extras> {
    extras_with_joints(seed, mix, extra_pct, d, groups, base, &[])
}

pub(crate) fn extras_with_joints<'a>(
    seed: &str,
    mix: Mix,
    extra_pct: i64,
    d: &'a Data,
    groups: Option<&[String]>,
    base: &[Pick],
    extra_joints: &'a [(String, Age, [f64; 3], u32)],
) -> Res<Extras> {
    let mut joints: Joints<'_> = Joints::after(d, base)?;
    let mut res: Extras = Extras::default();
    let swapped: Set<(&str, u8)> = over_maps(&joints);
    let mut counted: Set<&str> = Set::new();
    for k in base {
        if let Some(p) = d.placement(&k.id).filter(|p| !vanilla(p)) {
            if counted.insert(p.id.as_str()) {
                joints.put(&p.map, p.age, p.pos, jb::cost(d, &k.to, &p.id)?);
            }
        }
    }
    for (map, age, pos, cost) in extra_joints {
        joints.put(map.as_str(), *age, *pos, *cost);
    }
    overrun(&joints, &swapped, "plando or gate guard", &mut res.warn);
    if extra_pct <= 0 {
        return Ok(res);
    }
    let guarded: Set<(&str, u8)> = over_maps(&joints);
    let fill: Vec<Placement> = ed::extra_fill(extra_fill_index(seed))?;
    let always: Vec<&Placement> = always(d).collect();
    let mut pool: Vec<&Placement> = d
        .placements
        .iter()
        .filter(|p| p.source == Source::Extra && p.scope == Scope::Enemy && p.setting.as_deref() == Some("more_enemies") && !p.always)
        .chain(fill.iter())
        .collect();
    let mut rng: Rng = Rng::from_text(&format!("enemy-extra|{seed}"));
    rng.shuffle(&mut pool);
    let share: f64 = (extra_pct as f64 / 900.0).clamp(0.0, 1.0);
    let take: usize = ((pool.len() as f64) * share).round() as usize;
    let mut near: Near<'_> = Near::of(d, &always);
    let mut active: Vec<&Placement> = Vec::with_capacity(always.len() + take);
    active.extend(always);
    for p in pool.into_iter().take(take) {
        if counted.contains(p.id.as_str()) {
            continue;
        }
        if near.allows(p.map.as_str(), p.age, p.pos) {
            near.push(p.map.as_str(), p.age, p.pos);
            active.push(p);
        }
    }
    let bag: Vec<&Kind> = eligible_kinds(d, groups);
    let w: [u32; RANKS] = row(mix)?;
    for p in active {
        let mut kind: &str = if p.always { p.kind.as_str() } else { extra_kind_remap(p.kind.as_str()) };
        let mb_ok: bool = p.always || !(p.map == "KokiriForest" && p.age != Age::Adult);
        let mut r: Rng = Rng::from_text(&format!("enemy-extra|{seed}|{}", p.id));
        let swappable: bool = mix.on() && p.can_be_swapped;
        if swappable {
            let geom: Vec<&Kind> = bag
                .iter()
                .copied()
                .filter(|k| {
                    (mb_ok || !k.is_miniboss())
                        && gate_refusal(d, k, p).is_none()
                        && age_fits(k, p, false)
                        && ed::fits(k, p)
                        && holds(d, k, p)
                        && rails(k, p)
                })
                .collect();
            if geom.is_empty() && groups.is_some() && !p.always && !bag.iter().any(|k| k.id == kind) {
                continue;
            }
            let ok: Vec<&Kind> = geom.iter().copied().filter(|k| joints.fits(&p.map, p.age, p.pos, k.joint_count)).collect();
            let ws: Vec<u64> = weigh(&w, &ok);
            let total: u64 = ws.iter().sum();
            if total > 0 {
                kind = ok[mx::at(&ws, r.below(total))].id.as_str();
            } else if groups.is_some() && !p.always && !bag.iter().any(|k| k.id == kind) {
                if !geom.is_empty() {
                    *res.left.entry(format!("{}_{:?}", p.map, p.age)).or_insert(0) += 1;
                }
                continue;
            }
        }
        if !p.always {
            let Some(k) = d.kind(kind) else {
                continue;
            };
            if !k.can_be_randomly_placed || (!mb_ok && k.is_miniboss()) {
                continue;
            }
        }
        let c: u32 = jb::cost(d, kind, &p.id)?;
        if !p.always && !joints.fits(&p.map, p.age, p.pos, c) {
            *res.left.entry(format!("{}_{:?}", p.map, p.age)).or_insert(0) += 1;
            continue;
        }
        joints.put(&p.map, p.age, p.pos, c);
        res.adds.push(Add { id: p.id.clone(), map: p.map.clone(), age: p.age, room: p.room, kind: kind.to_string(), pos: [p.pos[0], d.lifted_on(kind, p), p.pos[2]], rot_y: p.rot_y, scale: p.scale, behavior: p.behavior.clone() });
    }
    overrun(&joints, &guarded, "fixed extra or a kind with no joints", &mut res.warn);
    Ok(res)
}

pub(crate) fn gate_id(id: u8) -> String {
    format!("extra/gate_{id:02}")
}

fn gate_guards<'a>(d: &'a Data, g: &'a ed::Gate) -> impl Iterator<Item = &'a Placement> {
    g.watches.iter().filter(|w| !crate::difficulty::gates::bare(&w.placement)).filter_map(|w| d.placement(&w.placement))
}

fn drawn(mix: Mix, g: &ed::Gate, p: &Placement) -> bool {
    mix.on() && g.can_be_swapped && p.source != Source::Vanilla && p.can_be_swapped
}

pub(crate) fn redrawable(d: &Data, mix: Mix, gid: &str) -> bool {
    d.gates.get(gid).is_some_and(|g| gate_guards(d, g).any(|p| drawn(mix, g, p)))
}

pub(crate) fn extra_gate_picks_drawn(seed: &str, mix: Mix, active: &[(u8, u32)], d: &Data, base: &[Pick], groups: Option<&[String]>) -> Res<Vec<Pick>> {
    if active.is_empty() {
        return Ok(Vec::new());
    }
    let bag: Vec<&Kind> = eligible_kinds(d, groups);
    let w: [u32; RANKS] = row(mix)?;
    let by: Map<&str, &Pick> = base.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut out: Vec<Pick> = Vec::new();
    for &(id, n) in active {
        let gid: String = gate_id(id);
        let Some(g) = d.gates.get(&gid) else {
            continue;
        };
        if n > 0 && !redrawable(d, mix, &gid) {
            return Err(E::Msg(format!("enemy gates: {gid} is to draw its guards again (draw {n}), but none of its guards can change kind")));
        }
        for p in gate_guards(d, g) {
            if p.source == Source::Vanilla {
                out.push(by.get(p.id.as_str()).map_or_else(|| pick(p, p.kind.as_str()), |k| (*k).clone()));
                continue;
            }
            let mut kind: &str = p.kind.as_str();
            if drawn(mix, g, p) {
                let ok: Vec<&Kind> = bag.iter().copied().filter(|k| k.can_guard && k.can_kill.is_some() && age_fits(k, p, true) && ed::fits(k, p) && holds(d, k, p) && rails(k, p)).collect();
                let ws: Vec<u64> = weigh(&w, &ok);
                let total: u64 = ws.iter().sum();
                if total > 0 {
                    let text: String = if n == 0 { format!("enemy-gate|{seed}|{}", p.id) } else { format!("enemy-gate|{seed}|{}|{n}", p.id) };
                    let mut r: Rng = Rng::from_text(&text);
                    kind = ok[mx::at(&ws, r.below(total))].id.as_str();
                }
            }
            out.push(pick(p, kind));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::Gate;

    const DRAWN: &[Mix] = &[Mix::VeryEasy, Mix::Easy, Mix::Shuffle, Mix::Hard, Mix::VeryHard, Mix::PureRandom];

    fn data() -> &'static Data {
        ed::data().unwrap()
    }

    fn extra_gate_picks(seed: &str, mix: Mix, active_ids: &[u8], d: &Data, base: &[Pick]) -> Res<Vec<Pick>> {
        extra_gate_picks_with(seed, mix, active_ids, d, base, None)
    }

    fn extra_gate_picks_with(seed: &str, mix: Mix, active_ids: &[u8], d: &Data, base: &[Pick], groups: Option<&[String]>) -> Res<Vec<Pick>> {
        let ids: Vec<(u8, u32)> = active_ids.iter().map(|&id| (id, 0)).collect();
        extra_gate_picks_drawn(seed, mix, &ids, d, base, groups)
    }

    fn mean_rank(d: &Data, picks: &[Pick]) -> f64 {
        let sum: u64 = picks.iter().map(|p| d.rank(&p.to).unwrap_or(mx::NO_RANK) as u64).sum();
        sum as f64 / picks.len().max(1) as f64
    }

    fn closed(d: &Data) -> Set<&str> {
        gate_keeps(d).into_keys().collect()
    }

    #[test]
    fn every_pick_is_placeable_and_fits_its_spot() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut n: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("fit-{s}"), *mix, d, &f, &[]).unwrap();
                for k in &plan.picks {
                    let p: &Placement = d.placement(&k.id).unwrap();
                    let kind: &Kind = d.kind(&k.to).unwrap();
                    assert!(kind.can_be_randomly_placed, "{mix:?} {} -> {}", k.id, k.to);
                    assert!(ed::fits(kind, p), "{mix:?} {} -> {}", k.id, k.to);
                    assert!(p.can_be_swapped && p.scope == Scope::Enemy && p.source == Source::Vanilla, "{}", k.id);
                    assert_eq!((k.from.as_str(), Some(k.hash), k.map.as_str()), (p.kind.as_str(), p.hash, p.map.as_str()));
                    assert_ne!(k.from, k.to);
                }
                n += plan.picks.len();
            }
        }
        println!("PICKS checked {n}");
        assert!(n > 0);
    }

    #[test]
    fn a_watched_placement_of_a_closed_gate_is_never_picked() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let shut: Set<&str> = closed(d);
        let gated: Vec<&Gate> = d.gates.values().filter(|g| g.by_enemies() && g.opens.is_some() && g.can_be_swapped).collect();
        let open_watched: Set<&str> = gated.iter().flat_map(|g| g.watches.iter().map(|w| w.placement.as_str())).filter(|p| !shut.contains(p)).collect();
        assert!(!shut.is_empty() && !open_watched.is_empty());
        let mut swapped_guards: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("gate-{s}"), *mix, d, &f, &[]).unwrap();
                for k in &plan.picks {
                    assert!(!shut.contains(k.id.as_str()), "{mix:?} picked {} of a closed gate", k.id);
                }
                swapped_guards += plan.picks.iter().filter(|k| open_watched.contains(k.id.as_str())).count();
                let kept: Set<&str> = plan.kept.iter().filter(|k| matches!(k.1, Keep::GateNotTraced | Keep::GateGuardsOff)).map(|k| k.0.as_str()).collect();
                let want: Set<&str> = shut.iter().copied().filter(|id| d.placement(id).is_some_and(|p| p.can_be_swapped && p.scope == Scope::Enemy && p.source == Source::Vanilla)).collect();
                assert_eq!(kept, want, "{mix:?}");
            }
        }
        println!("CLOSED watched {} OPEN watched {} swapped guards {swapped_guards}", shut.len(), open_watched.len());
        assert!(swapped_guards > 0);
        let mut g: Gate = d.gates.values().find(|g| g.by_enemies() && g.opens.is_some() && g.can_be_swapped && !g.watches.is_empty()).unwrap().clone();
        let mut alt: Data = d.clone();
        alt.gates.clear();
        g.opens = None;
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(g.watches.iter().all(|w| gate_keeps(&alt).get(w.placement.as_str()) == Some(&Keep::GateNotTraced)));
        g.opens = d.gates[&g.id].opens.clone();
        g.can_be_swapped = false;
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(g.watches.iter().all(|w| gate_keeps(&alt).get(w.placement.as_str()) == Some(&Keep::GateGuardsOff)));
        g.source = Source::Vanilla;
        g.locks = vec!["switch".to_string()];
        alt.gates.insert(g.id.clone(), g.clone());
        assert!(gate_keeps(&alt).is_empty());
    }

    #[test]
    fn every_placeable_kind_has_a_kill_helper() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let held: Set<&str> = termed(d);
        let bare: Vec<&str> = d.placeable().iter().filter(|k| k.can_kill.is_none()).map(|k| k.id.as_str()).collect();
        assert!(bare.is_empty(), "placeable kinds with no kill helper: {bare:?}");
        assert!(!held.is_empty());
        let mut places: usize = 0;
        for (i, p) in present(d).filter(|(_, p)| held.contains(p.id.as_str())) {
            places += 1;
            assert!(f.at[i].iter().all(|k| k.can_kill.is_some()), "{} offers a kind with no helper", p.id);
        }
        let mut drawn: usize = 0;
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("bare-{s}"), *mix, d, &f, &[]).unwrap();
                for k in plan.picks.iter().filter(|k| held.contains(k.id.as_str())) {
                    drawn += 1;
                    assert!(d.kind(&k.to).unwrap().can_kill.is_some(), "{mix:?} drew {} at {}", k.to, k.id);
                }
            }
        }
        println!("{} placeable kinds with no kill helper {bare:?}, {places} gate-watched places, {drawn} picks at them", bare.len());
        assert!(drawn > 0);
    }

    #[test]
    fn a_kind_with_no_kill_helper_is_refused_at_a_traced_gate_guard_and_only_there() {
        let d: &Data = data();
        let held: Set<&str> = termed(d);
        let mut bare: Kind = d.placeable()[0].clone();
        bare.can_kill = None;
        let (mut at_gate, mut elsewhere): (usize, usize) = (0, 0);
        for p in d.placements.iter().filter(|p| p.scope == Scope::Enemy) {
            let why: Option<String> = gate_refusal(d, &bare, p);
            if held.contains(p.id.as_str()) {
                at_gate += 1;
                assert!(why.as_deref().is_some_and(|w| w.contains("no kill helper") && w.contains(&bare.id)), "{}", p.id);
                assert!(gate_refusal(d, d.placeable()[0], p).is_none() || d.placeable()[0].can_kill.is_none());
            } else {
                elsewhere += 1;
                assert!(why.is_none(), "{}", p.id);
            }
        }
        println!("GATE-REFUSAL {at_gate} traced gate guard placements refuse a kind with no kill helper, {elsewhere} others do not");
        assert!(at_gate > 0 && elsewhere > 0);
    }

    #[test]
    fn a_kind_with_no_floor_anchor_is_drawn_only_where_it_can_hang_or_cling() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let hangers: Vec<&str> = d.placeable().iter().filter(|k| cl(k)).map(|k| k.id.as_str()).collect();
        assert!(hangers.contains(&"Enemy_Skulltula") && hangers.contains(&"Enemy_Skullwalltula") && !hangers.contains(&"Enemy_Keese"));
        let mut cut: usize = 0;
        let mut kept: usize = 0;
        for (i, p) in present(d) {
            for k in d.placeable().into_iter().filter(|k| cl(k)) {
                let fits: bool = f.at[i].iter().any(|x| x.id == k.id);
                if fits {
                    assert!(holds(d, k, p), "{} -> {}", p.id, k.id);
                    kept += 1;
                } else if ed::fits(k, p) && (p.can_be_swapped) {
                    assert!(!holds(d, k, p) || termed(d).contains(p.id.as_str()), "{} -> {}", p.id, k.id);
                    cut += 1;
                }
            }
        }
        let open = |k: &Kind, p: &Placement| -> bool { p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor)) };
        let sku: &Kind = d.kind("Enemy_Skulltula").unwrap();
        let floor: &Placement = present(d).find(|(_, p)| d.kind(&p.kind).is_some_and(|k| k.anchors.contains(&ed::Anchor::Floor)) && !open(sku, p)).unwrap().1;
        assert!(!holds(d, sku, floor));
        let own: &Placement = present(d).find(|(_, p)| p.kind == "Enemy_Skulltula").unwrap().1;
        assert!(holds(d, sku, own) && holds(d, d.kind("Enemy_Skulltula_Truth").unwrap(), own));
        for mix in DRAWN {
            for s in 0..5 {
                for k in planned(&format!("hang-{s}"), *mix, d, &f, &[]).unwrap().picks.iter().filter(|k| hangers.contains(&k.to.as_str())) {
                    assert!(holds(d, d.kind(&k.to).unwrap(), d.placement(&k.id).unwrap()), "{mix:?} {} -> {}", k.id, k.to);
                }
            }
        }
        println!("{kept} (place, clinging kind) pairs fit, {cut} fit the region but not the point and are cut");
        assert!(cut > 0 && kept > 0);
    }

    #[test]
    fn shuffle_keeps_every_kinds_count() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut before: Tree<&str, i64> = Tree::new();
        for (_, p) in present(d) {
            *before.entry(p.kind.as_str()).or_insert(0) += 1;
        }
        for s in 0..20 {
            let plan: Plan = planned(&format!("census-{s}"), Mix::Shuffle, d, &f, &[]).unwrap();
            let mut after: Tree<&str, i64> = before.clone();
            for k in &plan.picks {
                *after.get_mut(k.from.as_str()).unwrap() -= 1;
                *after.entry(k.to.as_str()).or_insert(0) += 1;
            }
            after.retain(|_, v| *v != 0);
            let want: Tree<&str, i64> = before.iter().filter(|(_, v)| **v != 0).map(|(k, v)| (*k, *v)).collect();
            assert_eq!(after, want, "seed {s}");
            assert!(plan.picks.len() > 100, "seed {s}: {}", plan.picks.len());
        }
    }

    #[test]
    fn pure_random_draws_each_fitting_kind_alike() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let shut: Map<&str, Keep> = gate_keeps(d);
        let (i, p): (usize, &Placement) = present(d).filter(|(i, p)| p.can_be_swapped && p.hash.is_some() && !shut.contains_key(p.id.as_str()) && f.at[*i].iter().any(|k| k.id == p.kind)).max_by_key(|(i, _)| f.at[*i].len()).unwrap();
        let kinds: Vec<&str> = f.at[i].iter().map(|k| k.id.as_str()).filter(|&k| k != p.kind.as_str()).collect();
        assert!(!kinds.contains(&p.kind.as_str()));
        let runs: usize = 2000;
        let mut seen: Tree<&str, u32> = kinds.iter().map(|k| (*k, 0)).collect();
        let mut own: u32 = 0;
        for s in 0..runs {
            let plan: Plan = planned(&format!("chi-{s}"), Mix::PureRandom, d, &f, &[]).unwrap();
            let to: &str = plan.picks.iter().find(|k| k.id == p.id).map_or(p.kind.as_str(), |k| k.to.as_str());
            if to == p.kind {
                own += 1;
            } else {
                *seen.get_mut(to).unwrap() += 1;
            }
        }
        assert_eq!(own, 0);
        let e: f64 = runs as f64 / kinds.len() as f64;
        let chi: f64 = seen.values().map(|o| (*o as f64 - e).powi(2) / e).sum();
        let df: f64 = (kinds.len() - 1) as f64;
        let z: f64 = 3.09;
        let crit: f64 = df * (1.0 - 2.0 / (9.0 * df) + z * (2.0 / (9.0 * df)).sqrt()).powi(3);
        println!("CHI {} with {} kinds over {runs} seeds: chi-square {chi:.1}, df {df}, p=0.001 limit {crit:.1}, min {} max {}", p.id, kinds.len(), seen.values().min().unwrap(), seen.values().max().unwrap());
        assert!(kinds.len() >= 10 && e >= 5.0, "{}", kinds.len());
        assert!(chi < crit, "{chi} >= {crit}");
    }

    #[test]
    fn mean_rank_rises_from_very_easy_to_very_hard() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let at = |mix: Mix| -> f64 {
            let picks: Vec<Pick> = (0..10).flat_map(|s| planned(&format!("rank-{s}"), mix, d, &f, &[]).unwrap().picks).collect();
            mean_rank(d, &picks)
        };
        let m: Vec<f64> = [Mix::VeryEasy, Mix::Easy, Mix::Hard, Mix::PureRandom, Mix::VeryHard].iter().map(|x| at(*x)).collect();
        println!("MEAN RANK very_easy {:.2} easy {:.2} hard {:.2} random {:.2} very_hard {:.2}", m[0], m[1], m[2], m[3], m[4]);
        assert!(m[0] < m[1] && m[1] < m[2] && m[2] < m[3] && m[3] < m[4], "{m:?}");
    }

    #[test]
    fn the_same_seed_gives_the_same_plan() {
        let d: &Data = data();
        for mix in DRAWN {
            let a: Vec<Pick> = plan("same", *mix, d, &[]).unwrap();
            assert_eq!(a, plan("same", *mix, d, &[]).unwrap(), "{mix:?}");
            assert_ne!(a, plan("other", *mix, d, &[]).unwrap(), "{mix:?}");
        }
    }

    #[test]
    fn vanilla_plans_nothing() {
        let d: &Data = data();
        assert!(plan("v", Mix::Vanilla, d, &[]).unwrap().is_empty());
        let p: &Placement = present(d).map(|x| x.1).find(|p| p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != "Enemy_Keese").unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None };
        let got: Vec<Pick> = plan("v", Mix::Vanilla, d, std::slice::from_ref(&e)).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].id.as_str(), got[0].to.as_str()), (p.id.as_str(), "Enemy_Keese"));
    }

    #[test]
    fn a_forced_entry_wins_over_the_draw() {
        let d: &Data = data();
        let shut: Set<&str> = closed(d);
        let p: &Placement = present(d).map(|x| x.1).find(|p| shut.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1)).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
        for mix in DRAWN {
            let got: Vec<Pick> = plan("forced", *mix, d, std::slice::from_ref(&e)).unwrap();
            let mine: Vec<&Pick> = got.iter().filter(|k| k.id == p.id).collect();
            assert_eq!(mine.len(), usize::from(p.kind != "Enemy_Wolfos"), "{mix:?}");
            assert!(mine.iter().all(|k| k.to == "Enemy_Wolfos"));
        }
        let none: Entry = Entry { map: Some("Nowhere".to_string()), ..e };
        assert!(plan("forced", Mix::PureRandom, d, &[none]).is_err());
    }

    #[test]
    fn census_twenty_seeds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let present_n: usize = present(d).count();
        let gates: Vec<&Gate> = d.gates.values().collect();
        let traced = |g: &Gate| -> bool { g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())) };
        let empty = |g: &Gate| -> bool { g.opens.as_ref().is_some_and(|o| o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()) };
        println!(
            "GATES {}: is_gate false {}, opens null {}, opens empty {} ({} with guards on), opens named {} ({} on, {} off)",
            gates.len(),
            gates.iter().filter(|g| !g.by_enemies()).count(),
            gates.iter().filter(|g| g.by_enemies() && g.opens.is_none()).count(),
            gates.iter().filter(|g| g.by_enemies() && empty(g)).count(),
            gates.iter().filter(|g| g.by_enemies() && empty(g) && g.can_be_swapped).count(),
            gates.iter().filter(|g| g.by_enemies() && traced(g)).count(),
            gates.iter().filter(|g| g.by_enemies() && traced(g) && g.can_be_swapped).count(),
            gates.iter().filter(|g| g.by_enemies() && traced(g) && !g.can_be_swapped).count()
        );
        let vanilla: Tree<&str, i64> = present(d).fold(Tree::new(), |mut m: Tree<&str, i64>, (_, p)| {
            *m.entry(p.kind.as_str()).or_insert(0) += 1;
            m
        });
        for (why, k) in [("gate not traced", Keep::GateNotTraced), ("gate guards_can_be_swapped false", Keep::GateGuardsOff)] {
            let ids: Vec<&str> = gate_keeps(d).into_iter().filter(|x| x.1 == k).map(|x| x.0).filter(|id| present(d).any(|(_, p)| p.id == *id)).collect();
            let also: usize = ids.iter().filter(|id| d.placement(id).is_some_and(|p| !p.can_be_swapped)).count();
            println!("CENSUS-GATES {why}: {} present placements watched, {also} of them also can_be_swapped false, {} kept for this reason alone", ids.len(), ids.len() - also);
        }
        let mut never: Set<&str> = d.placeable().iter().map(|k| k.id.as_str()).collect();
        let mut out: Tree<String, Tree<String, u32>> = Tree::new();
        for mix in DRAWN {
            let mut counts: Vec<usize> = Vec::new();
            let mut kinds: Vec<usize> = Vec::new();
            let mut ranks: Vec<f64> = Vec::new();
            let mut off: Vec<usize> = Vec::new();
            let mut all_kinds: Set<String> = Set::new();
            let mut kept: Tree<Keep, usize> = Tree::new();
            let per: &mut Tree<String, u32> = out.entry(mix.name().to_string()).or_default();
            for s in 0..20 {
                let plan: Plan = planned(&format!("census-{s}"), *mix, d, &f, &[]).unwrap();
                let seen: Set<&str> = plan.picks.iter().map(|k| k.to.as_str()).collect();
                let mut bal: Tree<&str, i64> = vanilla.clone();
                for k in &plan.picks {
                    *per.entry(k.id.clone()).or_insert(0) += 1;
                    *bal.entry(k.from.as_str()).or_insert(0) -= 1;
                    *bal.entry(k.to.as_str()).or_insert(0) += 1;
                }
                for k in &plan.picks {
                    never.remove(k.to.as_str());
                }
                for (_, w) in &plan.kept {
                    *kept.entry(*w).or_insert(0) += 1;
                }
                all_kinds.extend(seen.iter().map(|k| k.to_string()));
                counts.push(plan.picks.len());
                kinds.push(seen.len());
                ranks.push(mean_rank(d, &plan.picks));
                off.push(bal.iter().filter(|(k, v)| vanilla.get(*k).copied().unwrap_or(0) != **v).count());
                assert_eq!(plan.picks.len() + plan.kept.len(), present_n, "{mix:?} census-{s}");
            }
            let n: f64 = 20.0;
            println!(
                "CENSUS-ROW {}: changed mean {:.1} min {} max {}, distinct kinds mean {:.1} (all seeds {}), mean rank {:.2}, shuffle kinds out of balance mean {:.1}, placements ever changed {}",
                mix.name(),
                counts.iter().sum::<usize>() as f64 / n,
                counts.iter().min().unwrap(),
                counts.iter().max().unwrap(),
                kinds.iter().sum::<usize>() as f64 / n,
                all_kinds.len(),
                ranks.iter().sum::<f64>() / n,
                off.iter().sum::<usize>() as f64 / n,
                per.len()
            );
            let reasons: Vec<String> = kept.iter().map(|(k, v)| format!("{} {:.1}", k.name(), *v as f64 / n)).collect();
            println!("CENSUS-KEPT {}: present {present_n}, kept mean per reason: {}", mix.name(), reasons.join(", "));
            if *mix == Mix::Shuffle {
                assert_eq!(off.iter().sum::<usize>(), 0);
            }
        }
        let unfit: Vec<&str> = never.iter().copied().filter(|k| !present(d).any(|(i, _)| f.at[i].iter().any(|x| x.id == *k))).collect();
        println!("CENSUS-KINDS placeable {}, never drawn in any mode {}: {never:?}; of those fitting no present placement {}: {unfit:?}", d.placeable().len(), never.len(), unfit.len());
        if let Ok(dir) = std::env::var("OOTRR_ENEMY_CENSUS_OUT") {
            let body: Vec<String> = out.iter().map(|(m, p)| format!("  {m:?}: {{{}}}", p.iter().map(|(k, v)| format!("{k:?}: {v}")).collect::<Vec<String>>().join(", "))).collect();
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("after.json"), format!("{{\n{}\n}}\n", body.join(",\n"))).unwrap();
        }
    }

    fn fill_map(seed: &str) -> Map<String, Placement> {
        ed::extra_fill(extra_fill_index(seed)).unwrap().into_iter().map(|p| (p.id.clone(), p)).collect()
    }

    fn find_extra<'a>(d: &'a Data, fill: &'a Map<String, Placement>, id: &str) -> &'a Placement {
        d.placement(id).or_else(|| fill.get(id)).unwrap()
    }

    #[test]
    fn extras_includes_always_spots_and_scales_pool_with_extra_pct() {
        let d: &Data = data();
        assert!(extras("s1", Mix::Vanilla, 0, d).unwrap().is_empty());
        let g1: Map<String, Placement> = fill_map("s1");
        let low: Vec<Add> = extras("s1", Mix::Vanilla, 100, d).unwrap();
        let high: Vec<Add> = extras("s1", Mix::Vanilla, 900, d).unwrap();
        let always_n: usize = d.placements.iter().filter(|p| p.source == Source::Extra && p.setting.as_deref() == Some("more_enemies") && p.always).count();
        assert!(low.len() > always_n && high.len() > low.len());
        assert_eq!(low.iter().take(always_n).count(), always_n);
        assert!(low.iter().all(|a| {
            let fp: &Placement = find_extra(d, &g1, &a.id);
            a.kind == if fp.always { fp.kind.as_str() } else { extra_kind_remap(&fp.kind) }
        }));
        for mix in [Mix::PureRandom, Mix::Hard, Mix::Shuffle] {
            for seed in ["s1", "s2", "s3"] {
                let gs: Map<String, Placement> = fill_map(seed);
                for pct in [100, 900] {
                    let van: Vec<Add> = extras(seed, Mix::Vanilla, pct, d).unwrap();
                    let rand: Vec<Add> = extras(seed, mix, pct, d).unwrap();
                    let always: Vec<&Add> = rand.iter().filter(|a| find_extra(d, &gs, &a.id).always).collect();
                    assert_eq!(always.len(), always_n, "{seed} {mix:?} {pct}: an always extra was dropped");
                    assert!(rand.len() * 10 >= van.len() * 9, "{} {}", rand.len(), van.len());
                    assert!(van.iter().take(always_n).zip(rand.iter().take(always_n)).all(|(a, b)| a.id == b.id));
                }
            }
        }
        let rand: Vec<Add> = extras("s1", Mix::PureRandom, 100, d).unwrap();
        assert!(rand.iter().any(|a| a.kind != find_extra(d, &g1, &a.id).kind));
    }

    #[test]
    fn extra_fill_index_varies_across_seeds_and_is_deterministic() {
        let d: &Data = data();
        assert_eq!(extra_fill_index("same-seed"), extra_fill_index("same-seed"));
        let mut seen: Set<usize> = Set::new();
        let mut pair: Option<(String, String)> = None;
        let mut first: Option<(String, usize)> = None;
        for s in 0..200 {
            let seed: String = format!("fill-seed-{s}");
            let idx: usize = extra_fill_index(&seed);
            assert!(idx < ed::extra_fill_count());
            seen.insert(idx);
            match &first {
                None => first = Some((seed, idx)),
                Some((a, ai)) if *ai != idx && pair.is_none() => pair = Some((a.clone(), seed)),
                _ => {}
            }
        }
        assert_eq!(seen.len(), ed::extra_fill_count());
        let (a, b): (String, String) = pair.unwrap();
        let ea: Vec<Add> = extras(&a, Mix::Vanilla, 900, d).unwrap();
        let eb: Vec<Add> = extras(&b, Mix::Vanilla, 900, d).unwrap();
        let pa: Vec<[f64; 3]> = ea.iter().map(|x| x.pos).collect();
        let pb: Vec<[f64; 3]> = eb.iter().map(|x| x.pos).collect();
        assert_ne!(pa, pb);
    }

    fn fnv(s: &str) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in s.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }

    fn all_gates() -> Vec<u8> {
        (0..40).collect()
    }

    #[test]
    fn er_off_plan_and_extras_are_unchanged() {
        let d: &Data = data();
        let p: &Placement = present(d).map(|x| x.1).find(|p| p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != "Enemy_Keese").unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Keese".to_string(), at: None, yaw: None };
        let mut got: Tree<String, String> = Tree::new();
        let ge: Map<String, Placement> = fill_map("every1");
        for pct in [400, 900] {
            let adds: Vec<Add> = extras("every1", Mix::Vanilla, pct, d).unwrap();
            assert!(adds.iter().all(|a| {
                let fp: &Placement = find_extra(d, &ge, &a.id);
                a.kind == if fp.always { fp.kind.as_str() } else { extra_kind_remap(&fp.kind) }
            }));
            got.insert(format!("extras_{pct}"), format!("{} {}", adds.len(), fnv(&format!("{adds:?}"))));
        }
        let picks: Vec<Pick> = plan("every1", Mix::Vanilla, d, std::slice::from_ref(&e)).unwrap();
        got.insert("plando_plan".to_string(), format!("{} {}", picks.len(), fnv(&format!("{picks:?}"))));
        let gate: Vec<Pick> = extra_gate_picks("g1", Mix::Vanilla, &all_gates(), d, &[]).unwrap();
        assert!(gate.iter().all(|k| k.from == k.to));
        got.insert("gate_guards".to_string(), format!("{} {}", gate.len(), fnv(&format!("{gate:?}"))));
        crate::slice::pins::verify("enemy_er_off", &got);
    }

    #[test]
    fn gate_guards_are_never_dropped_and_draw_the_same_each_time() {
        let d: &Data = data();
        let ids: Vec<u8> = all_gates();
        let van: Vec<Pick> = extra_gate_picks("s", Mix::Vanilla, &ids, d, &[]).unwrap();
        let f: Fits = fits_of(d);
        for mix in [Mix::PureRandom, Mix::Hard, Mix::Shuffle, Mix::VeryEasy, Mix::Easy, Mix::VeryHard] {
            for n in 0..10 {
                let seed: String = format!("gate-limit-{n}");
                let plan: Plan = planned(&seed, mix, d, &f, &[]).unwrap();
                let out: Vec<Pick> = extra_gate_picks(&seed, mix, &ids, d, &plan.picks).unwrap();
                assert_eq!(out, extra_gate_picks(&seed, mix, &ids, d, &plan.picks).unwrap());
                assert_eq!(out.len(), van.len());
                assert!(out.iter().zip(van.iter()).all(|(a, b)| a.id == b.id && a.from == b.from));
                assert!(out.iter().all(|k| k.from == k.to || (k.to != "Enemy_Moblin" && d.kind(&k.to).unwrap().can_kill.is_some())));
            }
        }
    }

    #[test]
    fn extra_gate_picks_covers_active_gates_and_swaps_traced_ones_when_mix_is_on() {
        let d: &Data = data();
        let ids: Vec<u8> = vec![6, 12, 13, 19, 20, 1];
        let van: Vec<Pick> = extra_gate_picks("g1", Mix::Vanilla, &ids, d, &[]).unwrap();
        assert!(!van.is_empty());
        assert!(van.iter().all(|p| p.from == p.to));
        let base: Vec<Pick> = plan("g1", Mix::PureRandom, d, &[]).unwrap();
        let rnd: Vec<Pick> = extra_gate_picks("g1", Mix::PureRandom, &ids, d, &base).unwrap();
        assert_eq!(rnd.len(), van.len());
        assert!(rnd.iter().all(|p| !p.id.starts_with("extra/gate/06/")));
        assert!(rnd.iter().any(|p| p.from != p.to));
        for p in &rnd {
            if p.from != p.to {
                assert_ne!(p.to, "Enemy_Moblin");
                assert!(d.kind(&p.to).unwrap().can_kill.is_some());
            }
        }
        let terms: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_with(&rnd, &ids, d).unwrap();
        let traced: usize = ids
            .iter()
            .filter(|id| d.gates.get(&format!("extra/gate_{id:02}")).is_some_and(|g| g.by_enemies() && g.can_be_swapped && g.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))))
            .count();
        assert!(traced >= 5, "gates 6, 12, 13, 19 and 20 are traced");
        let mine: usize = terms.iter().filter(|t| ids.iter().any(|id| t.gate == format!("extra/gate_{id:02}"))).count();
        assert_eq!(mine, traced);
    }

    const GATE_IDS: [u8; 23] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];

    #[test]
    fn a_peahat_is_never_offered_a_place_under_a_low_ceiling() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let mut low: usize = 0;
        for (i, p) in present(d) {
            let room: f64 = p
                .spot
                .as_ref()
                .into_iter()
                .chain(p.alt_spot.as_ref().map(|a| &a.spot))
                .flat_map(ed::offered)
                .filter(|o| o.anchor == ed::Anchor::Floor)
                .filter_map(|o| o.space.headroom)
                .fold(0.0, f64::max);
            let peahat: bool = f.at[i].iter().any(|k| k.family == "Peahat" && k.body.is_some_and(|b| b.rise > 1.0 && b.height > 1.0));
            if room < 12.0 {
                low += 1;
                assert!(!peahat, "{} has {room} m of room and is offered a Peahat", p.id);
            }
        }
        println!("PEAHAT-FIT places with under 12 m of room: {low}");
        assert!(low > 100);
        for id in ["2aeff97ee0b5388c", "fc29187ae9e8945e"] {
            let p: &Placement = d.placement(id).unwrap();
            for k in ["Enemy_Peahat", "Enemy_Peahat_AircraftCarrier"] {
                assert!(ed::fit_why(d.kind(k).unwrap(), p.spot.as_ref(), 1.0).is_err(), "{id} {k}");
            }
        }
    }

    #[test]
    fn a_bari_stands_at_least_its_hover_above_the_floor_wherever_it_is_placed() {
        let d: &Data = data();
        let bari: &Kind = d.kind("Enemy_Bari").unwrap();
        let lift: f64 = bari.ground_lift.unwrap();
        let vanilla_hover: f64 = present(d).filter(|x| x.1.kind == "Enemy_Bari").filter_map(|x| x.1.spot.as_ref()?.floor_drop).fold(f64::MAX, f64::min);
        println!("BARI-FIT lift {lift}, lowest vanilla hover {vanilla_hover}");
        assert!(lift <= vanilla_hover + 1e-9);
        let mut seen: usize = 0;
        let mut sunk: usize = 0;
        for seed in ["every1", "bari-2", "bari-3", "bari-4"] {
            let gs: Map<String, Placement> = fill_map(seed);
            for pct in [500, 900] {
                for a in extras(seed, Mix::PureRandom, pct, d).unwrap().iter().filter(|a| a.kind == "Enemy_Bari") {
                    let p: &Placement = find_extra(d, &gs, &a.id);
                    let floor: f64 = p.pos[1] - p.spot.as_ref().unwrap().floor_drop.unwrap();
                    seen += 1;
                    sunk += usize::from(a.pos[1] + 1e-6 < floor + lift);
                    assert!(a.pos[1] + 1e-6 >= floor + lift || p.spot.as_ref().unwrap().floor_drop.unwrap() >= lift, "{} {a:?}", a.id);
                }
            }
        }
        println!("BARI-FIT extras drawn as a Bari {seen}, below its hover {sunk}");
        assert!(seen > 0);
        assert_eq!(sunk, 0);
        let low: &Placement = present(d).find(|x| x.1.spot.as_ref().is_some_and(|s| s.floor_drop == Some(0.0))).unwrap().1;
        let h: u64 = low.hash.unwrap();
        assert!(d.ground_y("Enemy_Bari", h, low.pos[1]).is_some_and(|y| y >= low.pos[1] + lift - 1e-6));
        let vanilla: &Placement = present(d).find(|x| x.1.kind == "Enemy_Bari").unwrap().1;
        assert_eq!(d.ground_y("Enemy_Bari", vanilla.hash.unwrap(), vanilla.pos[1]), None);
    }

    fn insane(skip: &str) -> Data {
        let mut alt: Data = data().clone();
        for k in alt.kinds.values_mut() {
            k.holds_item = Some(k.id != skip);
            k.dies = Some(ed::Death::Once);
        }
        for p in alt.placements.iter_mut().filter(|p| p.source == Source::Vanilla && p.scope == Scope::Enemy && p.region.is_some()) {
            p.item_spot = Some([0.0, 0.0, 0.0]);
        }
        alt
    }

    fn most_drawn(d: &Data) -> String {
        let f: Fits = fits_of(d);
        let mut n: Tree<&str, usize> = Tree::new();
        for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && p.region.is_some()) {
            for k in f.at[i].iter().filter(|k| k.can_kill.is_some() && k.id != p.kind) {
                *n.entry(k.id.as_str()).or_insert(0) += 1;
            }
        }
        n.into_iter().max_by_key(|x| x.1).map(|x| x.0.to_string()).unwrap()
    }

    #[test]
    fn with_insanity_on_a_counted_placement_draws_only_kinds_that_hold_an_item() {
        let skip: String = most_drawn(&insane(""));
        let d: Data = insane(&skip);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        assert_eq!(on.must, must);
        assert!(off.must.is_empty());
        for (i, p) in present(&d) {
            if must.contains(p.id.as_str()) {
                assert!(on.at[i].iter().all(|k| counts(k) && k.id != skip), "{}", p.id);
            } else {
                assert_eq!(on.at[i].len(), off.at[i].len(), "{}", p.id);
            }
        }
        let (mut cut_on, mut cut_off): (usize, usize) = (0, 0);
        for mix in [Mix::PureRandom, Mix::Easy, Mix::Hard, Mix::VeryHard, Mix::Shuffle] {
            for s in 0..10 {
                let seed: String = format!("holds-{s}");
                let a: Plan = planned(&seed, mix, &d, &on, &[]).unwrap();
                let b: Plan = planned(&seed, mix, &d, &off, &[]).unwrap();
                cut_on += a.picks.iter().filter(|k| must.contains(k.id.as_str()) && k.to == skip).count();
                cut_off += b.picks.iter().filter(|k| must.contains(k.id.as_str()) && k.to == skip).count();
                assert!(a.picks.iter().filter(|k| must.contains(k.id.as_str())).all(|k| d.kind(&k.to).is_some_and(counts)), "{mix:?} {seed}");
            }
        }
        println!("{skip} is not proven: drawn at a counted placement {cut_on} times with the fit, {cut_off} times without it");
        assert_eq!(cut_on, 0);
        assert!(cut_off > 0);
    }

    #[test]
    fn a_kind_refused_as_vanilla_is_refused_as_drawn() {
        let skip: String = most_drawn(&insane(""));
        let mut d: Data = insane("");
        d.kinds.get_mut(&skip).unwrap().dies = Some(ed::Death::Splits);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        assert!(present(&d).filter(|(_, p)| p.kind == skip).all(|(_, p)| !must.contains(p.id.as_str())));
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        let mut drawn_off: usize = 0;
        for (i, p) in present(&d) {
            if must.contains(p.id.as_str()) {
                assert!(on.at[i].iter().all(|k| k.id != skip), "{}", p.id);
            }
            drawn_off += usize::from(off.at[i].iter().any(|k| k.id == skip));
        }
        println!("{skip} splits: refused as vanilla and as drawn, allowed at {drawn_off} placements with the fit off");
        assert!(drawn_off > 0);
        let p: &Placement = present(&d).map(|x| x.1).find(|p| must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1)).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: skip, at: None, yaw: None };
        assert!(planned("forced", Mix::Vanilla, &d, &on, &[e]).unwrap_err().to_string().contains("holds_item"));
    }

    #[test]
    fn extra_gate_guards_are_never_counted_placements() {
        let d: Data = insane("");
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        assert!(must.len() > 100, "{}", must.len());
        let mut watched: usize = 0;
        for (id, g) in d.gates.iter().filter(|x| x.0.starts_with("extra/gate_")) {
            for w in &g.watches {
                if d.placement(&w.placement).is_some_and(|p| p.source == Source::Extra) {
                    watched += 1;
                    assert!(!must.contains(w.placement.as_str()), "{id} watches {}", w.placement);
                }
            }
        }
        println!("{watched} extra-gate watches, none of them a counted placement");
        assert!(watched > 0);
    }

    #[test]
    fn a_seed_that_forces_a_kind_without_holds_item_on_a_counted_placement_cannot_be_generated() {
        let skip: String = most_drawn(&insane(""));
        let d: Data = insane(&skip);
        let must: Set<&str> = crate::enemy_insanity::pick::held(&d);
        let p: &Placement = present(&d).map(|x| x.1).find(|p| must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != skip).unwrap();
        let e: Entry = Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: skip.clone(), at: None, yaw: None };
        let on: Fits = fits_for(&d, true);
        let off: Fits = fits_for(&d, false);
        for mix in [Mix::Vanilla, Mix::PureRandom] {
            let err: String = planned("forced", mix, &d, &on, std::slice::from_ref(&e)).unwrap_err().to_string();
            assert!(err.contains("holds_item"), "{err}");
            assert!(planned("forced", mix, &d, &off, std::slice::from_ref(&e)).is_ok());
        }
        let own: Entry = Entry { kind: p.kind.clone(), ..e.clone() };
        assert!(planned("forced", Mix::PureRandom, &d, &on, &[own]).is_ok());
        let free: &Placement = present(&d).map(|x| x.1).find(|p| !must.contains(p.id.as_str()) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1) && p.kind != skip).unwrap();
        let loose: Entry = Entry { map: Some(free.map.clone()), hash: free.hash.unwrap(), ..e };
        assert!(planned("forced", Mix::Vanilla, &d, &on, &[loose]).is_ok(), "a placement that holds no item may take any kind");
    }

    #[test]
    fn large_dungeon_rooms_receive_more_than_twelve_extras_at_ten_x() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("every1", Mix::Vanilla, 900, d).unwrap();
        let mut by: Tree<(&str, i64), usize> = Tree::new();
        for a in &adds {
            if let Some(rm) = a.room {
                *by.entry((a.map.as_str(), rm)).or_insert(0) += 1;
            }
        }
        let best: usize = by.values().copied().max().unwrap_or(0);
        println!("MAX-ROOM-EXTRAS at 10x: {best}");
        assert!(best > MAX_EXTRAS_PER_ROOM, "expected a dungeon room with more than {MAX_EXTRAS_PER_ROOM} extras, got {best}");
    }

    #[test]
    fn extras_caps_3d_80m_neighborhood_density_at_ten_x() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("every1", Mix::Vanilla, 900, d).unwrap();
        let mut by: Map<(&str, u8), Vec<[f64; 3]>> = Map::new();
        for (_, p) in present(d) {
            for g in ages(p.age) {
                by.entry((p.map.as_str(), *g)).or_default().push(p.pos);
            }
        }
        let mut fire_extras: usize = 0;
        let mut hf_extras: usize = 0;
        let mut igc_extras: usize = 0;
        for a in &adds {
            if a.map == "FireTemple" {
                fire_extras += 1;
            } else if a.map == "HyruleField" {
                hf_extras += 1;
            } else if a.map == "InsideGanonCastle" {
                igc_extras += 1;
            }
            for g in ages(a.age) {
                let pts: &mut Vec<[f64; 3]> = by.entry((a.map.as_str(), *g)).or_default();
                pts.push(a.pos);
            }
        }
        let mut max_near: usize = 0;
        let mut fire_max_near: usize = 0;
        for a in &adds {
            for g in ages(a.age) {
                let pts: &[[f64; 3]] = by.get(&(a.map.as_str(), *g)).map_or(&[], Vec::as_slice);
                let n: usize = pts
                    .iter()
                    .filter(|q| {
                        let dx: f64 = q[0] - a.pos[0];
                        let dy: f64 = q[1] - a.pos[1];
                        let dz: f64 = q[2] - a.pos[2];
                        dx * dx + dy * dy + dz * dz <= NEAR_RADIUS_SQ
                    })
                    .count();
                max_near = max_near.max(n);
                if a.map == "FireTemple" {
                    fire_max_near = fire_max_near.max(n);
                }
            }
        }
        println!("NEAR-80M total_extras={} max_near={} fire_extras={} fire_max_near={} hf_extras={} igc_extras={}", adds.len(), max_near, fire_extras, fire_max_near, hf_extras, igc_extras);
        assert!(fire_max_near <= MAX_NEAR_ENEMIES, "FireTemple exceeded 80m cap: {fire_max_near} > {MAX_NEAR_ENEMIES}");
        assert!(max_near <= MAX_NEAR_ENEMIES, "map exceeded 80m cap: {max_near} > {MAX_NEAR_ENEMIES}");
        assert!(hf_extras > 500, "HyruleField should stay high-density, got {hf_extras}");
        assert!(igc_extras > 40, "InsideGanonCastle should stay high-density, got {igc_extras}");
    }

    #[test]
    fn eligible_kinds_filters_by_soul_and_none_returns_all_placeable() {
        let d: &Data = data();
        let all: Vec<&Kind> = eligible_kinds(d, None);
        assert_eq!(all.len(), d.placeable().len());
        let every: Vec<String> = ed::SOULS.iter().map(|(s, _, _)| s.to_string()).collect();
        assert_eq!(eligible_kinds(d, Some(&every)).len(), all.len());
        let one: Vec<String> = vec!["keese".to_string(), "stalchild".to_string(), "scrub".to_string()];
        let kept: Vec<&Kind> = eligible_kinds(d, Some(&one));
        assert!(!kept.is_empty() && kept.len() < all.len());
        assert!(kept.iter().all(|k| one.iter().any(|s| s.eq_ignore_ascii_case(k.filter_key()))));
        assert!(kept.iter().any(|k| k.filter_key() == "Stalchild"));
        assert!(kept.iter().any(|k| k.filter_key() == "Scrub"));
        let empty: Vec<String> = Vec::new();
        assert!(eligible_kinds(d, Some(&empty)).is_empty());
    }

    #[test]
    fn filtered_plan_extras_and_gates_draw_only_from_enabled_souls_and_warn_on_empty_pool() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["stalfos".to_string(), "wolfos".to_string(), "lizalfos".to_string()];
        let f: Fits = fits_of_souls(d, Some(&allow));
        let p: Plan = planned("grp-1", Mix::PureRandom, d, &f, &[]).unwrap();
        assert!(!p.picks.is_empty());
        assert!(p.picks.iter().all(|k| allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&k.to).unwrap().filter_key()))));
        let adds: Vec<Add> = extras_with("grp-1", Mix::PureRandom, 100, d, Some(&allow), &[]).unwrap().adds;
        let g1: Map<String, Placement> = fill_map("grp-1");
        for a in &adds {
            let fp: &Placement = find_extra(d, &g1, &a.id);
            let orig: &str = if fp.always { fp.kind.as_str() } else { extra_kind_remap(fp.kind.as_str()) };
            if a.kind != orig {
                assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&a.kind).unwrap().filter_key())));
            }
        }
        let ids: Vec<u8> = vec![6, 12, 13, 19, 20];
        let gp: Vec<Pick> = extra_gate_picks_with("grp-1", Mix::PureRandom, &ids, d, &p.picks, Some(&allow)).unwrap();
        for k in &gp {
            if k.from != k.to {
                assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(d.kind(&k.to).unwrap().filter_key())));
            }
        }
        let none_allowed: Vec<String> = Vec::new();
        let empty_fits: Fits = fits_of_souls(d, Some(&none_allowed));
        for mix in [Mix::PureRandom, Mix::Shuffle] {
            let ep: Plan = planned("grp-empty", mix, d, &empty_fits, &[]).unwrap();
            assert!(ep.picks.is_empty(), "{mix:?}");
            assert_eq!(ep.warn.len(), 1, "{mix:?} should emit one summary warning on empty pool");
            assert!(ep.warn[0].starts_with("enemy kinds:") && ep.warn[0].contains("placement(s) kept their original kind because no enabled kind fit"), "{mix:?}: {:?}", ep.warn);
        }
    }

    #[test]
    fn default_all_souls_enabled_matches_unrestricted_byte_for_byte() {
        let d: &Data = data();
        let every: Vec<String> = ed::SOULS.iter().map(|(s, _, _)| s.to_string()).collect();
        let f_none: Fits = fits_of_souls(d, None);
        let f_all: Fits = fits_of_souls(d, Some(&every));
        for mix in DRAWN {
            let a: Plan = planned("eq-seed", *mix, d, &f_none, &[]).unwrap();
            let b: Plan = planned("eq-seed", *mix, d, &f_all, &[]).unwrap();
            assert_eq!(a.picks, b.picks, "{mix:?}");
        }
        let ea: Vec<Add> = extras_with("eq-seed", Mix::PureRandom, 100, d, None, &[]).unwrap().adds;
        let eb: Vec<Add> = extras_with("eq-seed", Mix::PureRandom, 100, d, Some(&every), &[]).unwrap().adds;
        assert_eq!(ea, eb);
        let ids: Vec<u8> = all_gates();
        let ga: Vec<Pick> = extra_gate_picks_with("eq-seed", Mix::PureRandom, &ids, d, &[], None).unwrap();
        let gb: Vec<Pick> = extra_gate_picks_with("eq-seed", Mix::PureRandom, &ids, d, &[], Some(&every)).unwrap();
        assert_eq!(ga, gb);
    }

    #[test]
    fn wall_clinging_spots_reject_floor_kinds_without_an_open_floor_point() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let stal: &Kind = d.kind("Enemy_Stalfos").unwrap();
        let keese: &Kind = d.kind("Enemy_Keese").unwrap();
        let skwall: &Kind = d.kind("Enemy_Skullwalltula").unwrap();
        let (gi, gp): (usize, &Placement) = present(d)
            .find(|(_, p)| {
                p.kind == "Enemy_Skullwalltula"
                    && p.alt_spot.is_none()
                    && !p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && o.anchor == ed::Anchor::Floor)
            })
            .unwrap();
        assert_eq!(gp.kind, "Enemy_Skullwalltula");
        assert!(!holds(d, stal, gp));
        assert!(f.at[gi].iter().all(|k| !k.anchors.contains(&ed::Anchor::Floor) || cl(k)), "{:?}", f.at[gi].iter().map(|k| &k.id).collect::<Vec<_>>());
        assert!(holds(d, keese, gp) && holds(d, skwall, gp));
        let floor_kinds: Vec<&Kind> = d.placeable().into_iter().filter(|k| k.anchors.contains(&ed::Anchor::Floor) && !cl(k)).collect();
        assert!(!floor_kinds.is_empty());
        let (mut wall_places, mut open_floor_wall): (usize, usize) = (0, 0);
        for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && d.kind(&p.kind).is_some_and(|k| cl(k) && k.anchors.contains(&ed::Anchor::Wall))) {
            wall_places += 1;
            let has_alt_floor: bool = p.alt_spot.as_ref().is_some_and(|a| a.spot.offers.iter().any(|o| o.anchor == ed::Anchor::Floor));
            let has_open: bool = has_alt_floor || p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && o.anchor == ed::Anchor::Floor);
            if has_open {
                open_floor_wall += 1;
            }
            for k in &floor_kinds {
                let ok: bool = holds(d, k, p);
                let want: bool = p.alt_spot.as_ref().is_some_and(|a| ed::fits_at(k, Some(&a.spot), 1.0))
                    || p.spot.as_ref().and_then(|s| s.nearest_open).is_some_and(|o| o.distance <= ed::REGION + ed::SLACK && k.anchors.contains(&o.anchor));
                assert_eq!(ok, want, "{} -> {}", p.id, k.id);
                if !want {
                    assert!(!f.at[i].iter().any(|x| x.id == k.id), "{} should not fit {}", p.id, k.id);
                }
            }
            assert!(holds(d, keese, p) && holds(d, skwall, p));
        }
        assert!(wall_places > 0 && open_floor_wall > 0 && open_floor_wall < wall_places);
        for mix in DRAWN {
            for s in 0..5 {
                let plan: Plan = planned(&format!("wall-{s}"), *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    let pl: &Placement = d.placement(&pk.id).unwrap();
                    if pl.map == "DesertColossus" && pl.alt_spot.is_none() && d.kind(&pk.from).is_some_and(|k| cl(k) && k.anchors.contains(&ed::Anchor::Wall)) {
                        let to: &Kind = d.kind(&pk.to).unwrap();
                        assert!(!to.anchors.contains(&ed::Anchor::Floor) || cl(to), "{mix:?} {} -> {}", pk.id, pk.to);
                    }
                }
            }
        }
    }

    #[test]
    fn minibosses_anywhere_off_separates_vanilla_miniboss_and_ordinary_spots() {
        let d: &Data = data();
        let f: Fits = fits_of_with(d, false, None);
        let named: [(&str, Option<i64>, &str); 5] = [
            ("ForestTemple", Some(17), "Enemy_Stalfos_Weak"),
            ("SpiritTemple", None, "Enemy_IronKnuckle_Silver"),
            ("FireTemple", None, "Enemy_MiddleBoss_FlareDancer"),
            ("BottomOfTheWell", None, "Enemy_DeadHand"),
            ("GerudoTrainingGround", None, "Enemy_Wolfos_White"),
        ];
        for (map, room, kind) in named {
            let mut found: usize = 0;
            for (i, p) in present(d).filter(|(_, p)| p.can_be_swapped && p.map == map && p.kind == kind && (room.is_none() || p.room == room)) {
                found += 1;
                assert!(!f.at[i].is_empty(), "{map} {} has no fitting minibosses", p.id);
                assert!(f.at[i].iter().all(|k| k.is_miniboss()), "{map} {} allowed non-miniboss", p.id);
            }
            assert!(found > 0, "expected swappable vanilla miniboss spot for {map} {kind}");
        }
        let (mut mb_picks, mut ord_picks, mut shuf_mb_picks): (usize, usize, usize) = (0, 0, 0);
        for mix in DRAWN {
            for s in 0..10 {
                let seed: String = format!("mb-off-{s}");
                let plan: Plan = planned(&seed, *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
                    let to_mb: bool = d.kind(&pk.to).is_some_and(Kind::is_miniboss);
                    assert_eq!(from_mb, to_mb, "{mix:?} {seed} {}: {} (mb={from_mb}) -> {} (mb={to_mb})", pk.id, pk.from, pk.to);
                    if from_mb {
                        mb_picks += 1;
                        if *mix == Mix::Shuffle {
                            shuf_mb_picks += 1;
                        }
                    } else {
                        ord_picks += 1;
                    }
                }
            }
        }
        assert!(mb_picks > 0 && ord_picks > 0 && shuf_mb_picks > 0, "mb={mb_picks} ord={ord_picks} shuf_mb={shuf_mb_picks}");
    }

    #[test]
    fn minibosses_anywhere_on_allows_vanilla_crossover() {
        let d: &Data = data();
        let f_default: Fits = fits_of(d);
        let f_on: Fits = fits_of_with(d, true, None);
        assert_eq!(f_default.at.len(), f_on.at.len());
        for (a, b) in f_default.at.iter().zip(f_on.at.iter()) {
            assert_eq!(a.len(), b.len());
        }
        let (mut mb_to_ord, mut ord_to_mb): (usize, usize) = (0, 0);
        for mix in DRAWN {
            for s in 0..10 {
                let picks: Vec<Pick> = plan_with(&format!("mb-on-{s}"), *mix, d, &[], true, None).unwrap();
                for pk in &picks {
                    let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
                    let to_mb: bool = d.kind(&pk.to).is_some_and(Kind::is_miniboss);
                    if from_mb && !to_mb {
                        mb_to_ord += 1;
                    } else if !from_mb && to_mb {
                        ord_to_mb += 1;
                    }
                }
            }
        }
        assert!(mb_to_ord > 0 && ord_to_mb > 0, "mb_to_ord={mb_to_ord} ord_to_mb={ord_to_mb}");
    }

    #[test]
    fn extras_and_extra_gate_picks_ignore_minibosses_anywhere() {
        let d: &Data = data();
        let adds: Vec<Add> = extras("mb-extras", Mix::PureRandom, 900, d).unwrap();
        let extra_mb: usize = adds.iter().filter(|a| d.kind(&a.kind).is_some_and(Kind::is_miniboss)).count();
        let extra_ord: usize = adds.iter().filter(|a| d.kind(&a.kind).is_some_and(|k| !k.is_miniboss())).count();
        assert!(extra_mb > 0 && extra_ord > 0, "extra_mb={extra_mb} extra_ord={extra_ord}");
        let ids: Vec<u8> = d
            .gates
            .values()
            .filter(|g| g.source == Source::Extra && g.can_be_swapped)
            .filter_map(|g| g.id.strip_prefix("extra/gate_").and_then(|s| s.parse::<u8>().ok()))
            .collect();
        assert!(!ids.is_empty());
        let base_on: Vec<Pick> = plan_with("mb-gates", Mix::PureRandom, d, &[], true, None).unwrap();
        let base_off: Vec<Pick> = plan_with("mb-gates", Mix::PureRandom, d, &[], false, None).unwrap();
        let gp_on: Vec<Pick> = extra_gate_picks("mb-gates", Mix::PureRandom, &ids, d, &base_on).unwrap();
        let gp_off: Vec<Pick> = extra_gate_picks("mb-gates", Mix::PureRandom, &ids, d, &base_off).unwrap();
        let extra_only = |ps: &[Pick]| -> Vec<(String, String)> {
            ps.iter().filter(|pk| d.placement(&pk.id).is_some_and(|p| p.source == Source::Extra)).map(|pk| (pk.id.clone(), pk.to.clone())).collect()
        };
        let on_extra: Vec<(String, String)> = extra_only(&gp_on);
        let off_extra: Vec<(String, String)> = extra_only(&gp_off);
        assert_eq!(on_extra, off_extra);
        let mut gate_mb: usize = 0;
        for s in 0..10 {
            let gp: Vec<Pick> = extra_gate_picks(&format!("mb-gates-{s}"), Mix::PureRandom, &ids, d, &[]).unwrap();
            gate_mb += gp.iter().filter(|pk| d.placement(&pk.id).is_some_and(|p| p.source == Source::Extra) && d.kind(&pk.to).is_some_and(Kind::is_miniboss)).count();
        }
        assert!(gate_mb > 0, "extra_gate_picks should still draw minibosses on extra guard spots");
    }

    #[test]
    fn minibosses_anywhere_off_combines_with_enemy_groups_filter() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["stalfos".to_string(), "wolfos".to_string(), "iron_knuckle".to_string()];
        let f: Fits = fits_of_with(d, false, Some(&allow));
        let p: Plan = planned("mb-grp-1", Mix::PureRandom, d, &f, &[]).unwrap();
        assert!(!p.picks.is_empty());
        for pk in &p.picks {
            let from_mb: bool = d.kind(&pk.from).is_some_and(Kind::is_miniboss);
            let to: &Kind = d.kind(&pk.to).unwrap();
            assert_eq!(from_mb, to.is_miniboss(), "{} -> {}", pk.from, pk.to);
            assert!(allow.iter().any(|s| s.eq_ignore_ascii_case(to.filter_key())), "{} not in allow", pk.to);
        }
    }

    #[test]
    fn lava_red_bubble_spots_only_draw_air_kinds() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        let lava: [&str; 4] = ["FireTemple", "DeathMountainCrater", "GerudoTrainingGround", "InsideGanonCastle"];
        let mut ids: Set<&str> = Set::new();
        for (i, p) in present(d).filter(|(_, p)| p.kind == "Enemy_Bubble_Red" && lava.contains(&p.map.as_str())) {
            let s: &ed::Spot = p.spot.as_ref().expect("lava red bubble spot");
            assert!(!s.offers.is_empty(), "{} has no offers", p.id);
            assert!(s.offers.iter().all(|o| o.anchor == ed::Anchor::Air), "{} has non-air offer", p.id);
            assert!(s.nearest_open.is_none(), "{} has nearest_open", p.id);
            if p.can_be_swapped {
                assert!(!f.at[i].is_empty(), "{} has no fitting kinds", p.id);
                if p.alt_spot.is_none() {
                    ids.insert(p.id.as_str());
                    assert!(f.at[i].iter().all(|k| k.anchors.contains(&ed::Anchor::Air)), "{} fits non-air kind", p.id);
                }
            }
        }
        assert_eq!(ids.len(), 24, "expected 24 swappable lava red bubble spots without alt_spot");
        let mut drawn: usize = 0;
        for mix in DRAWN {
            for s in 0..10 {
                let seed: String = format!("lava-air-{s}");
                let plan: Plan = planned(&seed, *mix, d, &f, &[]).unwrap();
                for pk in &plan.picks {
                    if ids.contains(pk.id.as_str()) {
                        let k: &Kind = d.kind(&pk.to).expect("picked kind");
                        assert!(k.anchors.contains(&ed::Anchor::Air), "{mix:?} {seed} {}: picked non-air {}", pk.id, pk.to);
                        assert_ne!(pk.to, "Enemy_ReDead");
                        drawn += 1;
                    }
                }
            }
        }
        assert!(drawn > 0, "expected picks on lava red bubble spots");
    }

    #[test]
    fn extra_fill_remaps_unplaceable_kinds_and_allows_minibosses_at_any_pct() {
        let d: &Data = data();
        let always_ids: Set<&str> = always(d).map(|p| p.id.as_str()).collect();
        let g: Map<String, Placement> = fill_map("reg-305-seed");
        for pct in [200, 500] {
            let adds: Vec<Add> = extras("reg-305-seed", Mix::Vanilla, pct, d).unwrap();
            assert!(!adds.is_empty());
            let mut mb: usize = 0;
            for a in &adds {
                if always_ids.contains(a.id.as_str()) {
                    continue;
                }
                assert_ne!(a.kind, "Enemy_Guay_Fixed");
                assert_ne!(a.kind, "Enemy_Wallmaster");
                let k: &Kind = d.kind(&a.kind).expect("extra kind");
                let fp: &Placement = find_extra(d, &g, &a.id);
                assert!(k.can_be_randomly_placed, "unplaceable extra kind {}", a.kind);
                assert!(age_fits(k, fp, false), "extra {} does not fit age {:?} on {}", a.kind, fp.age, a.map);
                if k.is_miniboss() {
                    mb += 1;
                }
            }
            assert!(mb > 0, "expected minibosses at extra_pct={pct}");
        }
    }

    #[test]
    fn bug_extra_minibosses_allowed_on_child_both_and_deku_tree() {
        let d: &Data = data();
        let always_ids: Set<&str> = always(d).map(|p| p.id.as_str()).collect();
        let only_dh: Vec<String> = vec!["Dead_Hand".to_string()];
        let adds: Vec<Add> = extras_with("dh-child-10x", Mix::PureRandom, 900, d, Some(&only_dh), &[]).unwrap().adds;
        let mut child_dh: usize = 0;
        let mut both_dh: usize = 0;
        let mut deku_dh: usize = 0;
        for a in &adds {
            if always_ids.contains(a.id.as_str()) || !matches!(a.kind.as_str(), "Enemy_DeadHand" | "Enemy_C_DeadHandMob" | "Enemy_C_DeadHandSolo") {
                continue;
            }
            if a.age == Age::Child {
                child_dh += 1;
            }
            if a.age == Age::Both {
                both_dh += 1;
            }
            if a.map == "InsideTheDekuTree" {
                deku_dh += 1;
            }
        }
        assert!(child_dh > 0, "expected extra Dead Hands on Child spots at 10x");
        assert!(both_dh > 0, "expected extra Dead Hands on Both spots at 10x");
        assert!(deku_dh > 0, "expected extra Dead Hands in InsideTheDekuTree at 10x");
        let kokiri_mb: usize = adds
            .iter()
            .filter(|a| !always_ids.contains(a.id.as_str()) && a.map == "KokiriForest" && a.age != Age::Adult && d.kind(&a.kind).is_some_and(Kind::is_miniboss))
            .count();
        assert_eq!(kokiri_mb, 0, "expected no extra minibosses in child KokiriForest");

        let van: Vec<Add> = extras("reg-305-seed", Mix::Vanilla, 500, d).unwrap();
        let non_adult_mb: usize = van
            .iter()
            .filter(|a| !always_ids.contains(a.id.as_str()) && a.age != Age::Adult && d.kind(&a.kind).is_some_and(Kind::is_miniboss))
            .count();
        assert!(non_adult_mb > 0, "expected Vanilla 5x+ extras to keep non-adult minibosses");
    }

    #[test]
    fn feat_an_empty_redraw_list_keeps_every_gate_and_guard_as_before() {
        use crate::difficulty::{self as df, gates::Shuffle as Sh};
        let mut got: Tree<String, String> = Tree::new();
        for (name, forest, mido, ent) in [("closed", false, false, Sh::Off), ("open", true, true, Sh::Dungeons)] {
            for mix in mx::MODES {
                let o: df::Opts = df::Opts { gates: true, mix: *mix, forest_open: forest, mido_gone: mido, entrances: ent, ..df::Opts::default() };
                let ids: Vec<u8> = o.gate_list().iter().map(|g| g.id).collect();
                let mut all: String = format!("{ids:?}");
                let mut n: usize = 0;
                for s in 0..50 {
                    let ps: Vec<Pick> = df::gate_picks(&o, &format!("before-{s}"), &[]).unwrap();
                    n += ps.len();
                    all.push_str(&format!("{ps:?}"));
                }
                got.insert(format!("{name} {mix:?}"), format!("{} {n} {}", ids.len(), fnv(&all)));
            }
        }
        crate::slice::pins::verify("enemy_gate_draws", &got);
    }

    fn guard_ids(d: &Data, id: u8) -> Vec<String> {
        gate_guards(d, &d.gates[&gate_id(id)]).filter(|p| p.source != Source::Vanilla).map(|p| p.id.clone()).collect()
    }

    #[test]
    fn feat_a_redrawn_gate_draws_new_guards_the_same_each_time_and_leaves_the_others() {
        let d: &Data = data();
        let plain: Vec<(u8, u32)> = GATE_IDS.iter().map(|&id| (id, 0)).collect();
        let mut gates: usize = 0;
        for mix in DRAWN {
            for id in GATE_IDS.iter().copied().filter(|&id| redrawable(d, *mix, &gate_id(id))) {
                let mine: Vec<String> = guard_ids(d, id);
                let mut seen: Set<Vec<String>> = Set::new();
                for s in 0..3 {
                    let seed: String = format!("redraw-{s}");
                    let before: Vec<Pick> = extra_gate_picks_drawn(&seed, *mix, &plain, d, &[], None).unwrap();
                    for n in 1..=20 {
                        let ids: Vec<(u8, u32)> = plain.iter().map(|&(g, _)| (g, if g == id { n } else { 0 })).collect();
                        let a: Vec<Pick> = extra_gate_picks_drawn(&seed, *mix, &ids, d, &[], None).unwrap();
                        assert_eq!(a, extra_gate_picks_drawn(&seed, *mix, &ids, d, &[], None).unwrap(),"{mix:?} gate {id} draw {n} twice");
                        assert_eq!(a.len(), before.len());
                        for (x, y) in a.iter().zip(&before).filter(|(x, _)| !mine.contains(&x.id)) {
                            assert_eq!(x, y, "{mix:?} gate {id} draw {n}: another gate's guard moved");
                        }
                        let kinds: Vec<String> = a.iter().filter(|x| mine.contains(&x.id)).map(|x| x.to.clone()).collect();
                        if s == 0 {
                            seen.insert(kinds);
                        }
                    }
                }
                gates += 1;
                println!("REDRAW {mix:?} gate {id}: {} different guard sets in draws 1 to 20", seen.len());
                if !(id == 17 || id == 18) {
                    assert!(seen.len() > 1, "{mix:?} gate {id}: draws 1 to 20 all give {seen:?}");
                }
            }
        }
        println!("REDRAW gates checked {gates}");
        assert!(gates >= DRAWN.len());
    }

    #[test]
    fn feat_a_gate_whose_guards_cannot_change_is_never_redrawn() {
        let mut owned: Data = data().clone();
        if let Some(g) = owned.gates.get_mut(&gate_id(20)) {
            g.can_be_swapped = false;
        }
        let d: &Data = &owned;
        let fixed: Vec<u8> = GATE_IDS.iter().copied().filter(|&id| d.gates.get(&gate_id(id)).is_some_and(|g| !g.can_be_swapped)).collect();
        let free: Vec<u8> = GATE_IDS.iter().copied().filter(|&id| redrawable(d, Mix::PureRandom, &gate_id(id))).collect();
        println!("FIXED {fixed:?} FREE {free:?}");
        assert!(!fixed.is_empty() && !free.is_empty());
        assert!(GATE_IDS.iter().all(|&id| !redrawable(d, Mix::Vanilla, &gate_id(id))));
        for &id in fixed.iter().chain(free.iter().take(1)) {
            let mix: Mix = if fixed.contains(&id) { Mix::PureRandom } else { Mix::Vanilla };
            let r: Res<Vec<Pick>> = extra_gate_picks_drawn("fixed", mix, &[(id, 1)], d, &[], None);
            assert!(r.is_err(), "{mix:?} gate {id} was drawn again: {r:?}");
            let e: String = r.unwrap_err().to_string();
            assert!(e.contains(&gate_id(id)) && e.contains("none of its guards can change"), "{e}");
            assert!(extra_gate_picks_drawn("fixed", mix, &[(id, 0)], d, &[], None).is_ok());
        }
    }

    const DH: &str = "Enemy_C_DeadHandMob";

    fn crowd(spots: &[(&str, f64, &str, bool)]) -> Data {
        crowd_of(21, spots)
    }

    fn crowd_of(dhs: usize, spots: &[(&str, f64, &str, bool)]) -> Data {
        let real: &Data = data();
        let base: &Placement = present(real).next().unwrap().1;
        let mut d: Data = Data::default();
        d.kinds = real.kinds.clone();
        for n in 0..dhs {
            let mut p: Placement = base.clone();
            (p.id, p.map, p.room, p.age, p.pos, p.kind, p.can_be_swapped) = (format!("dh{n}"), "M".to_string(), None, Age::Adult, [0.0; 3], DH.to_string(), false);
            d.placements.push(p);
        }
        for &(id, x, kind, swap) in spots {
            let mut p: Placement = base.clone();
            (p.id, p.map, p.room, p.age, p.pos, p.kind, p.can_be_swapped) = (id.to_string(), "M".to_string(), None, Age::Adult, [x, 0.0, 0.0], kind.to_string(), swap);
            d.placements.push(p);
        }
        d
    }

    fn cheap(d: &Data) -> (&Kind, &Kind) {
        let ks: Vec<&Kind> = d.placeable().into_iter().filter(|k| k.joint_count <= 20 && !k.is_miniboss()).collect();
        (ks[0], ks[1])
    }

    fn fits_at<'a>(d: &'a Data, at: &[(usize, Vec<&'a Kind>)]) -> Fits<'a> {
        let mut f: Fits = Fits { at: vec![Vec::new(); d.placements.len()], must: Set::new(), filtered: false };
        for (i, ks) in at {
            f.at[*i] = ks.clone();
        }
        f
    }

    fn no_joints(d: &Data) -> Data {
        let mut z: Data = d.clone();
        for k in z.kinds.values_mut() {
            k.joint_count = 0;
        }
        z
    }

    fn refit<'a>(f: &Fits, z: &'a Data) -> Fits<'a> {
        let at: Vec<Vec<&Kind>> = f.at.iter().map(|ks| ks.iter().map(|k| z.kind(&k.id).unwrap()).collect()).collect();
        let must: Set<&str> = f.must.iter().map(|id| z.placement(id).unwrap().id.as_str()).collect();
        Fits { at, must, filtered: f.filtered }
    }

    fn both<'a>(seed: &str, mix: Mix, d: &'a Data, f: &Fits<'a>) -> (Plan, Plan) {
        let capped: Plan = planned(seed, mix, d, f, &[]).unwrap();
        let z: Data = no_joints(d);
        let free: Plan = planned(seed, mix, &z, &refit(f, &z), &[]).unwrap();
        (capped, free)
    }

    fn tos(p: &Plan) -> Vec<(&str, &str)> {
        p.picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect()
    }

    #[test]
    fn feat_a_kind_too_dear_for_its_spot_gives_way_to_one_that_fits() {
        let real: &Data = data();
        let (y, z): (&Kind, &Kind) = cheap(real);
        let d: Data = crowd(&[("t", 50.0, y.id.as_str(), true)]);
        let dh: &Kind = d.kind(DH).unwrap();
        let f: Fits = fits_at(&d, &[(21, vec![dh, d.kind(&z.id).unwrap()])]);
        let mut dear: usize = 0;
        for s in 0..20 {
            let (capped, free): (Plan, Plan) = both(&format!("dear-{s}"), Mix::PureRandom, &d, &f);
            assert_eq!(tos(&capped), vec![("t", z.id.as_str())], "{s}");
            assert!(capped.warn.is_empty(), "{s}: {:?}", capped.warn);
            dear += usize::from(tos(&free) == vec![("t", DH)]);
        }
        assert!(dear > 0, "with no budget a Dead Hand is drawn at least once");
    }

    #[test]
    fn feat_a_spot_with_no_kind_that_fits_keeps_its_own_enemy() {
        let real: &Data = data();
        let y: &Kind = cheap(real).0;
        let d: Data = crowd(&[("t", 50.0, y.id.as_str(), true)]);
        let f: Fits = fits_at(&d, &[(21, vec![d.kind(DH).unwrap()])]);
        let (capped, free): (Plan, Plan) = both("none", Mix::PureRandom, &d, &f);
        assert!(capped.picks.is_empty());
        assert!(capped.kept.contains(&("t".to_string(), Keep::Cap)), "{:?}", capped.kept);
        assert_eq!(tos(&free), vec![("t", DH)]);
    }

    #[test]
    fn feat_a_shuffle_trade_happens_only_if_both_ends_fit() {
        let real: &Data = data();
        let y: &Kind = cheap(real).0;
        let d: Data = crowd(&[("t", 50.0, y.id.as_str(), true), ("q", 1_000.0, DH, true)]);
        let f: Fits = fits_at(&d, &[(21, vec![d.kind(DH).unwrap()]), (22, vec![d.kind(&y.id).unwrap()])]);
        for s in 0..20 {
            let (capped, free): (Plan, Plan) = both(&format!("trade-{s}"), Mix::Shuffle, &d, &f);
            assert!(capped.picks.is_empty(), "{s}: {:?}", capped.picks);
            assert_eq!(tos(&free), vec![("t", DH), ("q", y.id.as_str())], "{s}");
        }
    }

    #[test]
    fn feat_two_spots_in_one_circle_with_room_for_one_dear_kind_take_one() {
        let real: &Data = data();
        let y: &Kind = cheap(real).0;
        let d: Data = crowd_of(20, &[("t1", 50.0, y.id.as_str(), true), ("t2", 60.0, y.id.as_str(), true), ("q1", 1_000.0, DH, true), ("q2", 1_010.0, DH, true)]);
        let dh: &Kind = d.kind(DH).unwrap();
        let ty: &Kind = d.kind(&y.id).unwrap();
        for (mix, f) in [(Mix::PureRandom, fits_at(&d, &[(20, vec![dh]), (21, vec![dh])])), (Mix::Shuffle, fits_at(&d, &[(20, vec![dh]), (21, vec![dh]), (22, vec![ty]), (23, vec![ty])]))] {
            for s in 0..20 {
                let (capped, free): (Plan, Plan) = both(&format!("one-{s}"), mix, &d, &f);
                let n: usize = tos(&capped).iter().filter(|k| k.0.starts_with('t') && k.1 == DH).count();
                assert_eq!(n, 1, "{mix:?} {s}: {:?}", capped.picks);
                assert!(Joints::after(&d, &capped.picks).unwrap().over().is_empty(), "{mix:?} {s}");
                assert_eq!(tos(&free).iter().filter(|k| k.0.starts_with('t') && k.1 == DH).count(), 2, "{mix:?} {s}");
            }
        }
    }

    #[test]
    fn feat_dead_hand_only_fills_no_circle_past_the_budget() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["dead_hand".to_string()];
        let f: Fits = fits_of_souls(d, Some(&allow));
        assert!(Joints::of(d).unwrap().over().is_empty(), "the vanilla enemies alone are within the budget");
        let (mut changed, mut freed): (usize, usize) = (0, 0);
        for s in 0..5 {
            let (capped, free): (Plan, Plan) = both(&format!("dh-only-{s}"), Mix::PureRandom, d, &f);
            assert!(Joints::after(d, &capped.picks).unwrap().over().is_empty(), "{s}");
            freed += over_maps(&Joints::after(d, &free.picks).unwrap()).len();
            let a: Set<(&str, &str)> = tos(&capped).into_iter().collect();
            changed += tos(&free).into_iter().filter(|k| !a.contains(k)).count();
        }
        println!("dead hand only: {changed} picks changed by the budget, {freed} map-ages over without it, in 5 seeds");
        assert!(changed > 0 && freed > 0);
    }

    #[test]
    fn feat_a_seed_where_nothing_is_refused_draws_what_it_drew_before() {
        let d: &Data = data();
        let f: Fits = fits_of(d);
        for mix in DRAWN {
            for s in 0..5 {
                let (capped, free): (Plan, Plan) = both(&format!("same-{s}"), *mix, d, &f);
                assert_eq!(capped.picks, free.picks, "{mix:?} {s}");
                assert_eq!(capped.kept, free.kept, "{mix:?} {s}");
            }
        }
    }

    #[test]
    fn feat_plando_is_never_refused_and_an_overrun_warns_once_per_map_and_age() {
        let d: &Data = data();
        let mut by: Tree<&str, Vec<&Placement>> = Tree::new();
        for (_, p) in present(d).filter(|(_, p)| p.hash.is_some_and(|h| d.at_hash(h).len() == 1)) {
            by.entry(p.map.as_str()).or_default().push(p);
        }
        let all: Vec<(Vec<&Placement>, Vec<Entry>)> = by.into_values().map(|ps| {
            let es: Vec<Entry> = ps.iter().map(|p| Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: DH.to_string(), at: None, yaw: None }).collect();
            (ps, es)
        }).collect();
        let (ps, es): &(Vec<&Placement>, Vec<Entry>) = all.iter().find(|(_, es)| !planned("plando", Mix::Vanilla, d, &fits_of(d), es).unwrap().warn.is_empty()).unwrap();
        for mix in [Mix::Vanilla, Mix::PureRandom, Mix::Shuffle] {
            let got: Plan = planned("plando", mix, d, &fits_of(d), &es).unwrap();
            assert!(ps.iter().all(|p| p.kind == DH || got.picks.iter().any(|k| k.id == p.id && k.to == DH)), "{mix:?}");
            let over: Set<(&str, u8)> = over_maps(&Joints::after(d, &got.picks).unwrap());
            assert!(!over.is_empty(), "{mix:?}");
            let warns: Vec<&String> = got.warn.iter().filter(|w| w.starts_with("joint budget: ")).collect();
            assert_eq!(warns.len(), over.len(), "{mix:?}: {warns:?}");
            for (m, g) in &over {
                let age: &str = if *g == 0 { "child" } else { "adult" };
                assert!(warns.iter().any(|w| w.starts_with(&format!("joint budget: {m} {age} over by ")) && w.ends_with(" (plando)")), "{mix:?} {m} {age}: {warns:?}");
            }
        }
    }

    #[test]
    fn feat_a_moved_plando_enemy_counts_where_it_now_stands() {
        let mut d: Data = data().clone();
        let mut heavy: Kind = d.kind(DH).unwrap().clone();
        (heavy.id, heavy.joint_count) = ("Enemy_TestHeavy".to_string(), JOINT_BUDGET + 1);
        d.kinds.insert(heavy.id.clone(), heavy);
        let must: Set<String> = fits_of(&d).must.iter().map(|s| s.to_string()).collect();
        let p: Placement = present(&d).map(|x| x.1).find(|p| vanilla(p) && p.age != Age::Both && !must.contains(&p.id) && p.hash.is_some_and(|h| d.at_hash(h).len() == 1)).unwrap().clone();
        let to: [f32; 3] = [(p.pos[0] + 10_000.0).round() as f32, p.pos[1].round() as f32, p.pos[2].round() as f32];
        let es: Vec<Entry> = vec![Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_TestHeavy".to_string(), at: Some(to), yaw: None }];
        let got: Plan = planned("moved", Mix::Vanilla, &d, &fits_of(&d), &es).unwrap();
        let age: &str = if ages(p.age)[0] == 0 { "child" } else { "adult" };
        let want: String = format!("joint budget: {} {age} over by 1 at {:.0},{:.0} (plando)", p.map, f64::from(to[0]), f64::from(to[2]));
        let warns: Vec<&String> = got.warn.iter().filter(|w| w.starts_with("joint budget: ")).collect();
        assert_eq!(warns, vec![&want], "{} at {:?}", p.id, p.pos);
    }

    const TEN_X_SEEDS: usize = 20;

    fn with_extras<'a>(d: &'a Data, seed: &str, picks: &[Pick], adds: &'a [Add]) -> Joints<'a> {
        let fill: Vec<Placement> = ed::extra_fill(extra_fill_index(seed)).unwrap();
        let at: Map<&str, [f64; 3]> = d.placements.iter().chain(fill.iter()).map(|p| (p.id.as_str(), p.pos)).collect();
        let mut j: Joints<'a> = Joints::after(d, picks).unwrap();
        for a in adds {
            j.put(&a.map, a.age, at[a.id.as_str()], jb::cost(d, &a.kind, &a.id).unwrap());
        }
        j
    }

    #[test]
    fn feat_ten_x_extras_fill_no_circle_past_the_budget() {
        let d: &Data = data();
        let z: Data = no_joints(d);
        for g in [None, Some("dead_hand"), Some("iron_knuckle"), Some("like_like"), Some("stalfos")] {
            let allow: Option<Vec<String>> = g.map(|s| vec![s.to_string()]);
            let f: Fits = fits_of_souls(d, allow.as_deref());
            let (mut left, mut redrawn, mut fx, mut zr): (usize, usize, usize, usize) = (0, 0, 0, 0);
            for s in 0..TEN_X_SEEDS {
                let seed: String = format!("tenx-{s}");
                let plan: Plan = planned(&seed, Mix::PureRandom, d, &f, &[]).unwrap();
                let ex: Extras = extras_with(&seed, Mix::PureRandom, 900, d, allow.as_deref(), &plan.picks).unwrap();
                let free: Extras = extras_with(&seed, Mix::PureRandom, 900, &z, allow.as_deref(), &plan.picks).unwrap();
                assert!(free.left.is_empty());
                assert!(ex.warn.iter().all(|w| !w.ends_with("(plando or gate guard)")), "{g:?} {s}: {:?}", ex.warn);
                let (fixed, rest): (Vec<Add>, Vec<Add>) = ex.adds.iter().cloned().partition(|a| d.placement(&a.id).is_some_and(|p| p.always));
                let free_at: Vec<[f64; 3]> = rest.iter().filter(|a| d.kind(&a.kind).is_some_and(|k| k.joint_count == 0)).map(|a| a.pos).collect();
                let whole: Vec<(&str, u8, [f64; 3], u32)> = with_extras(d, &seed, &plan.picks, &ex.adds).over();
                let all_over: usize = whole.iter().filter(|o| !free_at.iter().any(|q| q[0] == o.2[0] && q[2] == o.2[2])).count();
                let by_fixed: usize = with_extras(d, &seed, &plan.picks, &fixed).over().len();
                assert_eq!(all_over, by_fixed, "{g:?} {s}: only fixed extras and kinds with no joints may overrun");
                (fx, zr) = (fx + usize::from(by_fixed > 0), zr + usize::from(whole.len() > all_over));
                for (m, a) in over_maps(&with_extras(d, &seed, &plan.picks, &ex.adds)) {
                    let age: &str = if a == 0 { "child" } else { "adult" };
                    assert!(ex.warn.iter().any(|w| w.starts_with(&format!("joint budget: {m} {age} over by ")) && w.ends_with("(fixed extra or a kind with no joints)")), "{g:?} {s}: {m} {age} over, {:?}", ex.warn);
                }
                let was: Map<&str, &str> = free.adds.iter().map(|a| (a.id.as_str(), a.kind.as_str())).collect();
                let r: usize = ex.adds.iter().filter(|a| was.get(a.id.as_str()).is_some_and(|k| *k != a.kind)).count();
                let n: usize = ex.left.values().sum();
                let at = |m: &str| -> usize { ex.left.get(m).copied().unwrap_or(0) };
                if s == 0 || !ex.warn.is_empty() {
                    println!("{g:?} {seed}: {} extras, {n} left out (Market_Adult {}, HyruleField_Adult {}), {r} redrawn, {} without the budget, warn {:?}", ex.adds.len(), at("Market_Adult"), at("HyruleField_Adult"), free.adds.len(), ex.warn);
                }
                left += n;
                redrawn += r;
            }
            println!("{g:?}: {left} left out, {redrawn} redrawn in {TEN_X_SEEDS} seeds. Seeds over by fixed extras {fx}, by a kind with no joints {zr}");
            if g.is_none() {
                assert!(left <= 1 && redrawn > 0, "{left} {redrawn}");
            }
        }
        println!("mix off: {:?}", extras_with("every1", Mix::Vanilla, 900, d, None, &[]).unwrap().note());
    }

    #[test]
    fn feat_an_extra_with_no_kind_that_fits_is_left_out_and_counted_in_the_note() {
        let real: &Data = data();
        let base: &Placement = present(real).next().unwrap().1;
        let mut d: Data = crowd(&[]);
        for (id, x) in [("x_near", 50.0), ("x_far", 1_000.0)] {
            let mut p: Placement = base.clone();
            (p.id, p.map, p.room, p.age, p.pos, p.kind, p.can_be_swapped) = (id.to_string(), "M".to_string(), Some(1), Age::Adult, [x, 0.0, 0.0], DH.to_string(), true);
            (p.source, p.setting, p.always) = (Source::Extra, Some("more_enemies".to_string()), false);
            d.placements.push(p);
        }
        let allow: Vec<String> = vec!["dead_hand".to_string()];
        let z: Data = no_joints(&d);
        for mix in [Mix::Vanilla, Mix::PureRandom] {
            let ex: Extras = extras_with("left", mix, 900, &d, Some(&allow), &[]).unwrap();
            let free: Extras = extras_with("left", mix, 900, &z, Some(&allow), &[]).unwrap();
            let on_m = |e: &Extras| -> Set<(String, String)> { e.adds.iter().filter(|a| a.map == "M").map(|a| (a.id.clone(), a.kind.clone())).collect() };
            assert_eq!(on_m(&ex), Set::from([("x_far".to_string(), DH.to_string())]), "{mix:?}");
            assert_eq!(on_m(&free), Set::from([("x_near".to_string(), DH.to_string()), ("x_far".to_string(), DH.to_string())]), "{mix:?}");
            assert_eq!(ex.left.get("M_Adult"), Some(&1), "{mix:?}");
            let note: String = ex.note().unwrap();
            assert!(note.starts_with("More enemies: ") && note.contains(" extras left out for the physics joint budget: ") && note.contains("M_Adult 1"), "{note}");
        }
        assert_eq!(Extras::default().note(), None);
    }

    #[test]
    fn feat_a_gate_guard_or_plando_past_the_budget_is_kept_and_warns_once_per_map_and_age() {
        let mut d: Data = data().clone();
        let mut heavy: Kind = d.kind(DH).unwrap().clone();
        (heavy.id, heavy.joint_count, heavy.can_be_randomly_placed) = ("Enemy_TestHeavy".to_string(), JOINT_BUDGET + 1, false);
        d.kinds.insert(heavy.id.clone(), heavy);
        let gs: Vec<&Placement> = d.placements.iter().filter(|p| p.setting.as_deref() == Some("enemy_gates")).collect();
        let m: &str = gs[0].map.as_str();
        let base: Vec<Pick> = gs.iter().filter(|p| p.map == m).map(|p| pick(p, "Enemy_TestHeavy")).collect();
        let want: Set<u8> = gs.iter().filter(|p| p.map == m).flat_map(|p| ages(p.age).iter().copied()).collect();
        let ex: Extras = extras_with("heavy", Mix::Vanilla, 900, &d, None, &base).unwrap();
        let warns: Vec<&String> = ex.warn.iter().filter(|w| w.ends_with("(plando or gate guard)")).collect();
        assert_eq!(warns.len(), want.len(), "{} picks on {m}: {warns:?}", base.len());
        assert!(warns.iter().all(|w| w.starts_with(&format!("joint budget: {m} "))), "{warns:?}");
        let off: Extras = extras_with("heavy", Mix::Vanilla, 0, &d, None, &base).unwrap();
        assert!(off.adds.is_empty() && off.left.is_empty(), "{:?}", off.adds.len());
        assert_eq!(off.warn.iter().filter(|w| w.ends_with("(plando or gate guard)")).count(), want.len(), "More enemies off: {:?}", off.warn);
        let none: Extras = extras_with("heavy", Mix::Vanilla, 900, &d, None, &[]).unwrap();
        assert!(none.warn.iter().all(|w| !w.ends_with("(plando or gate guard)")), "{:?}", none.warn);
    }

    #[test]
    fn bug_enemy_filter_skips_unfiltered_extras_without_room_cap() {
        let d: &Data = data();
        let allow: Vec<String> = vec!["gohma_larvae".to_string()];
        let ex: Extras = extras_with("gohma-cap-test", Mix::PureRandom, 900, d, Some(&allow), &[]).unwrap();
        let hf_gohma: usize = ex.adds.iter().filter(|a| a.map == "HyruleField" && a.age == Age::Adult && d.kind(&a.kind).is_some_and(|k| k.soul.as_deref() == Some("Gohma_Larvae"))).count();
        assert!(hf_gohma > 20, "expected >20 Gohma Larvae in HyruleField Adult with 10x + filter, got {hf_gohma}");
        let always_ids: Set<&str> = always(d).map(|p| p.id.as_str()).collect();
        let leaked: Vec<&Add> = ex
            .adds
            .iter()
            .filter(|a| !always_ids.contains(a.id.as_str()) && d.placement(&a.id).is_none_or(|p| p.can_be_swapped) && d.kind(&a.kind).is_none_or(|k| k.soul.as_deref() != Some("Gohma_Larvae")))
            .collect();
        assert!(leaked.is_empty(), "filtered 10x extras leaked non-Gohma kinds: {:?}", leaked.iter().take(5).map(|a| (&a.id, &a.kind)).collect::<Vec<_>>());
    }

    #[test]
    fn feat_wall_spot_with_floor_alt_spot_holds_floor_enemies() {
        let d: &Data = data();
        let p: &Placement = d.placement("3772b833758e44e3").unwrap();
        let k: &Kind = d.kind("Enemy_Gohma_Larva").unwrap();
        assert!(wall_spot(d, p));
        assert!(p.alt_spot.is_some());
        assert!(holds(d, k, p));
    }

    #[test]
    fn bug_extras_with_skips_active_gate_guards_and_keeps_them_when_gates_are_off() {
        let d: &Data = data();
        let gate_ids: Vec<(u8, u32)> = d
            .gates
            .values()
            .filter(|g| g.source == Source::Extra && !g.held)
            .filter_map(|g| g.id.strip_prefix("extra/gate_").and_then(|s| s.parse::<u8>().ok()).map(|id| (id, 0)))
            .collect();
        let overlap: Set<&str> = d
            .gates
            .values()
            .filter(|g| g.source == Source::Extra && !g.held)
            .flat_map(|g| g.watches.iter().map(|w| w.placement.as_str()))
            .filter(|id| d.placement(id).is_some_and(|p| p.setting.as_deref() == Some("more_enemies") && !p.always))
            .collect();
        assert!(!overlap.is_empty(), "expected overlapping more_enemies gate-guard spots");
        let mut saw_when_off: usize = 0;
        for seed in ["s1", "s2", "s3"] {
            for mix in [Mix::Vanilla, Mix::PureRandom] {
                let base: Vec<Pick> = extra_gate_picks_drawn(seed, mix, &gate_ids, d, &[], None).unwrap();
                let base_ids: Set<&str> = base.iter().filter(|k| d.placement(&k.id).is_some_and(|p| !vanilla(p))).map(|k| k.id.as_str()).collect();
                let ex: Extras = extras_with(seed, mix, 900, d, None, &base).unwrap();
                let dupes: Vec<&str> = ex.adds.iter().map(|a| a.id.as_str()).filter(|id| base_ids.contains(id)).collect();
                assert!(dupes.is_empty(), "seed={seed} mix={mix:?}: extras duplicated active gate guards: {dupes:?}");
                let off: Extras = extras_with(seed, mix, 900, d, None, &[]).unwrap();
                saw_when_off += off.adds.iter().filter(|a| overlap.contains(a.id.as_str())).count();
            }
        }
        assert!(saw_when_off > 0, "overlapping spots should still appear when gates are off");
        let p0: &Placement = overlap
            .iter()
            .filter_map(|id| d.placement(id))
            .find(|p| jb::cost(d, extra_kind_remap(&p.kind), &p.id).unwrap() > 0)
            .unwrap();
        let dark_joints: Vec<(String, Age, [f64; 3], u32)> = vec![(p0.map.clone(), p0.age, p0.pos, JOINT_BUDGET)];
        let ex_dark: Extras = extras_with_joints("s1", Mix::Vanilla, 900, d, None, &[], &dark_joints).unwrap();
        assert!(!ex_dark.adds.iter().any(|a| a.id == p0.id));
    }
}
