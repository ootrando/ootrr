use std::collections::{BTreeMap as Tree, BTreeSet as Set, HashMap as Map};
use std::path::PathBuf as PB;

use crate::byml::{Byml as By, Node as Nd};
use crate::custom_enemies::pack::{self as pk, Made};
use crate::difficulty::ambush::floats;
use crate::difficulty::extras::{files, pos, raw, EXT};
use crate::difficulty::size_clone::{self as sc, GlobalScale};
use crate::difficulty::size_data::{sized_actor_name, SizeSpec, SizeTable, Tier};
use crate::enemy_rando::data::{resolve_spot, sunk, Data, Kind, Placement, Source as Src};
use crate::enemy_rando::plan::{names, present, Add, Pick};
use crate::enemy_rando::swap_mix as mx;
use crate::enemy_rando::swap_plando::Entry as En;
use crate::enemy_rando::write::{Put, BANC};
use crate::error::{Error as E, Res};
use crate::modpack::Pack;
use crate::placement::hash_of as hof;
use crate::qol::Have as Hv;
use crate::rng::Rng;
use crate::romfs::Romfs as Rf;
use crate::rsizetable::{self, Rst};
use crate::staging::{Out as Ot, BANC_DICT};
use crate::zs as zp;

pub const STAGED: GlobalScale = GlobalScale { hp: 1.0, damage: 1.0, speed: 1.0 };

#[derive(Clone, Debug, PartialEq)]
pub struct Resize {
    pub id: String,
    pub base: String,
    pub tier: Tier,
    pub sunk: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub renamed: Tree<Tier, usize>,
    pub clones: Set<(String, Tier)>,
    pub missed: usize,
}

pub fn scale_of(t: &SizeTable, kind: &str, tier: Tier) -> Option<f64> {
    if tier == Tier::M {
        return Some(1.0);
    }
    t.spec(kind, tier).map(|s| s.scale)
}

pub fn fitting_tiers_on(k: &Kind, p: &Placement, t: &SizeTable) -> Vec<Tier> {
    t.tiers(&k.id).into_iter().filter(|tier| scale_of(t, &k.id, *tier).is_some_and(|s| resolve_spot(k, p, s).is_some())).collect()
}

pub fn any_fits_on(k: &Kind, p: &Placement, t: &SizeTable) -> bool {
    !fitting_tiers_on(k, p, t).is_empty()
}

pub fn roll_tier(tiers: &[Tier], weights: &Tree<Tier, u32>, key: &str) -> Tier {
    let ws: Vec<u64> = tiers.iter().map(|t| weights.get(t).copied().unwrap_or(0) as u64).collect();
    let total: u64 = ws.iter().sum();
    if total == 0 {
        return if tiers.contains(&Tier::M) { Tier::M } else { tiers.first().copied().unwrap_or(Tier::M) };
    }
    let mut rng: Rng = Rng::from_text(key);
    tiers[mx::at(&ws, rng.below(total))]
}

pub fn key(seed: &str, id: &str) -> String {
    format!("enemy-size|{seed}|{id}")
}

pub fn kinds_placed(d: &Data, picks: &[Pick], gate: &[Pick], adds: &[Add]) -> Tree<String, String> {
    let mut out: Tree<String, String> = present(d).map(|(_, p)| (p.id.clone(), p.kind.clone())).collect();
    for p in picks.iter().chain(gate.iter()) {
        out.insert(p.id.clone(), p.to.clone());
    }
    for a in adds {
        out.insert(a.id.clone(), a.kind.clone());
    }
    out
}

pub fn roll(seed: &str, d: &Data, t: &SizeTable, kinds: &Tree<String, String>, plando: &[En]) -> Vec<Resize> {
    let mut out: Vec<Resize> = Vec::new();
    for (id, kind) in kinds {
        if !t.kinds.contains_key(kind) || t.spawn_only.contains(kind) {
            continue;
        }
        let (Some(p), Some(k)) = (d.placement(id), d.kind(kind)) else {
            continue;
        };
        let tiers: Vec<Tier> = fitting_tiers_on(k, p, t);
        if tiers.is_empty() {
            continue;
        }
        let tier: Tier = roll_tier(&tiers, &t.weights, &key(seed, id));
        if tier != Tier::M {
            let pointed: bool = plando.iter().any(|e| e.at.is_some() && Some(e.hash) == p.hash && names(e, p));
            let down: Option<f64> = scale_of(t, kind, tier).filter(|_| !pointed).and_then(|x| resolve_spot(k, p, x).map(|r| sunk(k, r.spot(), x)));
            out.push(Resize { id: id.clone(), base: kind.clone(), tier, sunk: down.unwrap_or(0.0) as f32 });
        }
    }
    out
}

pub fn rename<'a>(acts: &mut [Nd], hs: &Map<u64, &'a Resize>, t: &mut Tally, hit: &mut Set<&'a str>) -> usize {
    let mut n: usize = 0;
    for a in acts.iter_mut() {
        let Some(r) = hof(a).and_then(|h| hs.get(&h)).copied() else {
            continue;
        };
        if a.get("Gyaml").and_then(Nd::as_str) != Some(r.base.as_str()) {
            continue;
        }
        a.set("Gyaml", Nd::Str(sized_actor_name(&r.base, r.tier)));
        if let Some([x, y, z]) = pos(a).filter(|_| r.sunk > 0.0) {
            a.set("Translate", floats([x, y - r.sunk, z]));
        }
        *t.renamed.entry(r.tier).or_insert(0) += 1;
        t.clones.insert((r.base.clone(), r.tier));
        hit.insert(r.id.as_str());
        n += 1;
    }
    n
}

pub fn stage(rf: &mut Rf, have: Hv, d: &Data, rs: &[Resize], puts: &[Put]) -> Res<(Vec<Ot>, Tally)> {
    let mut t: Tally = Tally::default();
    if rs.is_empty() {
        return Ok((Vec::new(), t));
    }
    let all: Vec<String> = files(rf)?;
    let mut want: Tree<String, Map<u64, &Resize>> = Tree::new();
    for r in rs {
        let Some(p) = d.placement(&r.id) else {
            continue;
        };
        if p.source == Src::Vanilla {
            let Some(h) = p.hash else {
                continue;
            };
            let dir: String = format!("{BANC}{}/", p.map);
            for f in all.iter().filter(|x| x.starts_with(&dir) && x.ends_with(EXT)) {
                want.entry(f.clone()).or_default().insert(h, r);
            }
        } else {
            for x in puts.iter().filter(|x| x.id == r.id) {
                for h in &x.hashes {
                    want.entry(x.file.clone()).or_default().insert(*h, r);
                }
            }
        }
    }
    let mut hit: Set<&str> = Set::new();
    let mut outs: Vec<Ot> = Vec::new();
    for (file, hs) in &want {
        let (b, id): (Vec<u8>, Option<u32>) = raw(rf, have, file)?;
        let mut y: By = By::parse(&b)?;
        let Some(acts) = y.root.get_mut("Actors").and_then(Nd::as_arr_mut) else {
            continue;
        };
        if rename(acts, hs, &mut t, &mut hit) == 0 {
            continue;
        }
        let new: Vec<u8> = y.write()?;
        outs.push(Ot { path: file.clone(), old: b.len(), new: new.len(), z: zp::compress_raw(&new, Some(id.unwrap_or(BANC_DICT)))? });
    }
    t.missed = missed(d, rs, &hit)?;
    Ok((outs, t))
}

pub fn missed(d: &Data, rs: &[Resize], hit: &Set<&str>) -> Res<usize> {
    let mut n: usize = 0;
    for r in rs.iter().filter(|r| !hit.contains(r.id.as_str())) {
        if !d.placement(&r.id).zip(d.kind(&r.base)).is_some_and(|(p, k)| resolve_spot(k, p, 1.0).is_some()) {
            return Err(E::Msg(format!("enemy sizes: {} was rolled {} for {} but its actor was not found, and the medium size does not fit there", r.id, r.tier.key(), r.base)));
        }
        n += 1;
    }
    Ok(n)
}

pub fn note(t: &Tally) -> String {
    let n: usize = t.renamed.values().sum();
    let at = |x: Tier| -> usize { t.renamed.get(&x).copied().unwrap_or(0) };
    let mut s: String = format!("Random enemy sizes: {n} enemies resized (XS {}, S {}, L {}, XL {}), using {} sized enemy kinds.", at(Tier::Xs), at(Tier::S), at(Tier::L), at(Tier::Xl), t.clones.len());
    if t.missed > 0 {
        s.push_str(&format!(" {} rolled sizes found no matching actor in the map files and stayed medium.", t.missed));
    }
    s
}

pub fn placed(rf: &mut Rf, late: &[Ot], t: &SizeTable) -> Res<Vec<(String, Tier)>> {
    let names: Map<&str, (&str, Tier)> = t.kinds.iter().flat_map(|(k, ts)| ts.iter().map(move |(tier, s)| (s.actor.as_str(), (k.as_str(), *tier)))).collect();
    let mut found: Set<(String, Tier)> = Set::new();
    for o in late.iter().filter(|o| o.path.starts_with(BANC) && o.path.ends_with(EXT)) {
        let b: Vec<u8> = rf.zs.decompress(&o.z)?;
        let y: By = By::parse(&b)?;
        for a in y.root.get("Actors").and_then(Nd::as_arr).unwrap_or(&[]) {
            if let Some((k, tier)) = a.get("Gyaml").and_then(Nd::as_str).and_then(|g| names.get(g)) {
                found.insert((k.to_string(), *tier));
            }
        }
    }
    Ok(found.into_iter().collect())
}

pub fn held(s: &SizeSpec, pin_life: bool) -> SizeSpec {
    let mut out: SizeSpec = s.clone();
    if pin_life {
        out.hp_mult = 1.0;
        out.overrides.hp = None;
    }
    out
}

pub fn write(rf: &mut Rf, pack: &Pack, rst: &mut Option<Rst>, placed: &[(String, Tier)], t: &SizeTable, pin_life: bool) -> Res<usize> {
    let mut all: Set<(String, Tier)> = placed.iter().cloned().collect();
    all.extend(crate::difficulty::size_spawn::child_clones(t));
    if all.is_empty() {
        return Ok(0);
    }
    let mut specs: Vec<(&str, SizeSpec)> = Vec::new();
    for (k, tier) in &all {
        let s: &SizeSpec = t.spec(k, *tier).ok_or_else(|| E::Msg(format!("enemy sizes: {k} has no {} size", tier.key())))?;
        specs.push((k.as_str(), held(s, pin_life)));
    }
    let reqs: Vec<(&str, &SizeSpec)> = specs.iter().map(|(k, s)| (*k, s)).collect();
    let root: PB = pack.work.join("romfs");
    if rst.is_none() {
        *rst = Some(rsizetable::load(rf)?);
    }
    let tb: &mut Rst = rst.as_mut().ok_or(E::Format("enemy sizes: no size table"))?;
    let m: Made = crate::staging::with_staged(&root, |have| sc::build_clones(rf, have, tb, &reqs, STAGED))?;
    for o in &m.outs {
        pack.write_romfs(&o.path, &o.z)?;
    }
    pk::sized(rf, tb, &m)?;
    Ok(m.outs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::size_clone::{damage_of, life_of, speed_of};
    use crate::difficulty::size_data::table;
    use crate::difficulty::stats;
    use crate::enemy_rando::data::{self as ed, fits_at, Anchor, Spot};
    use crate::enemy_rando::plan;
    use crate::enemy_rando::swap_mix::Mix;

    fn d() -> &'static Data {
        ed::data().unwrap()
    }

    fn sizes() -> &'static SizeTable {
        table().unwrap()
    }

    fn tight(k: &Kind, scale: f64) -> Spot {
        let n: ed::Space = k.needs.unwrap();
        let anchor: Anchor = k.anchors[0];
        Spot {
            offers: vec![ed::Offer { anchor, space: ed::Space { clear_radius: n.clear_radius.map(|r| r * scale), headroom: n.headroom.map(|h| h * scale) } }],
            floor_drop: None,
            water_depth: None,
            nearest_open: None,
            has_voids: None,
            offers_from: ed::OFFERS_FROM[2].to_string(),
            water_near: None,
            measured: None,
        }
    }

    fn big_kind() -> &'static Kind {
        let t: &SizeTable = sizes();
        d().placeable().into_iter().filter(|k| t.tiers(&k.id).len() == 5 && k.needs.is_some_and(|n| n.clear_radius.is_some() && n.headroom.is_some()) && !k.anchors.is_empty()).max_by(|a, b| a.needs.unwrap().headroom.partial_cmp(&b.needs.unwrap().headroom).unwrap()).unwrap()
    }

    #[test]
    fn a_tight_spot_takes_the_small_sizes_and_refuses_the_giant_one() {
        let t: &SizeTable = sizes();
        let k: &Kind = big_kind();
        let base: &Placement = &d().placements[0];
        let with = |spot: Option<Spot>| -> Placement { Placement { spot, alt_spot: None, ..base.clone() } };
        let xs: f64 = scale_of(t, &k.id, Tier::Xs).unwrap();
        let s: Spot = tight(k, xs + 1e-3);
        let p: Placement = with(Some(s.clone()));
        let got: Vec<Tier> = fitting_tiers_on(k, &p, t);
        assert_eq!(got, vec![Tier::Xs], "{}", k.id);
        assert!(!fits_at(k, Some(&s), 1.0));
        assert!(any_fits_on(k, &p, t));
        let roomy: Placement = with(Some(tight(k, scale_of(t, &k.id, Tier::Xl).unwrap() + 1e-3)));
        assert_eq!(fitting_tiers_on(k, &roomy, t), Tier::ALL.to_vec());
        let none: Placement = with(Some(tight(k, xs * 0.5)));
        assert!(fitting_tiers_on(k, &none, t).is_empty() && !any_fits_on(k, &none, t));
        assert!(fitting_tiers_on(k, &with(None), t).is_empty());
    }

    #[test]
    fn rolls_follow_the_weights_renormalized_over_the_fitting_tiers() {
        let w: &Tree<Tier, u32> = &sizes().weights;
        assert_eq!(roll_tier(&[Tier::Xs], w, "a"), Tier::Xs);
        assert_eq!(roll_tier(&[], w, "a"), Tier::M);
        let mut n: Tree<Tier, usize> = Tree::new();
        for i in 0..20000 {
            *n.entry(roll_tier(&[Tier::Xs, Tier::S, Tier::M], w, &key("s", &i.to_string()))).or_insert(0) += 1;
        }
        let share = |x: Tier| -> f64 { n.get(&x).copied().unwrap_or(0) as f64 / 20000.0 };
        assert!((share(Tier::Xs) - 10.0 / 70.0).abs() < 0.02, "{n:?}");
        assert!((share(Tier::S) - 20.0 / 70.0).abs() < 0.02, "{n:?}");
        assert!((share(Tier::M) - 40.0 / 70.0).abs() < 0.02, "{n:?}");
        assert!(!n.contains_key(&Tier::L) && !n.contains_key(&Tier::Xl));
        assert_eq!(roll_tier(&Tier::ALL, w, &key("seed", "x")), roll_tier(&Tier::ALL, w, &key("seed", "x")));
        let zero: Tree<Tier, u32> = Tier::ALL.into_iter().map(|t| (t, 0)).collect();
        assert_eq!(roll_tier(&[Tier::Xs, Tier::L], &zero, "a"), Tier::Xs);
    }

    #[test]
    fn standalone_sizing_rolls_every_placeable_vanilla_spot_including_kill_gates_and_never_misfits() {
        let (dd, t): (&Data, &SizeTable) = (d(), sizes());
        let kinds: Tree<String, String> = kinds_placed(dd, &[], &[], &[]);
        assert_eq!(kinds.len(), plan::present(dd).count());
        let rs: Vec<Resize> = roll("standalone", dd, t, &kinds, &[]);
        assert!(!rs.is_empty());
        assert_eq!(rs, roll("standalone", dd, t, &kinds, &[]));
        for r in &rs {
            let p: &ed::Placement = dd.placement(&r.id).unwrap();
            assert_eq!(p.kind, r.base);
            let k: &Kind = dd.kind(&r.base).unwrap();
            assert!(resolve_spot(k, p, scale_of(t, &r.base, r.tier).unwrap()).is_some(), "{} {:?}", r.id, r.tier);
            assert!(t.spec(&r.base, r.tier).is_some());
        }
        let watched: Set<&str> = plan::termed(dd);
        let gated: Vec<&Resize> = rs.iter().filter(|r| watched.contains(r.id.as_str())).collect();
        assert!(!gated.is_empty(), "no kill-gate placement was resized");
        let mut tiers: Set<Tier> = Set::new();
        tiers.extend(rs.iter().map(|r| r.tier));
        assert_eq!(tiers, [Tier::Xs, Tier::S, Tier::L, Tier::Xl].into_iter().collect());
        println!("SIZES standalone: {} of {} placements resized, {} in kill-gate rooms", rs.len(), kinds.len(), gated.len());
    }

    #[test]
    fn the_enemy_randomizer_picks_a_kind_with_a_fitting_size_and_then_its_size() {
        let (dd, t): (&Data, &SizeTable) = (d(), sizes());
        let plain: plan::Fits = plan::fits_of_with(dd, false, None);
        let sized: plan::Fits = plan::fits_of_sized(dd, false, None, Some(t));
        let mut wider: usize = 0;
        for (i, p) in plan::present(dd) {
            for k in &plain.at[i] {
                assert!(sized.at[i].iter().any(|x| x.id == k.id), "{} lost {}", p.id, k.id);
            }
            for k in &sized.at[i] {
                assert!(any_fits_on(k, p, t), "{} {}", p.id, k.id);
            }
            wider += sized.at[i].len() - plain.at[i].len();
        }
        assert!(wider > 0, "no spot took a kind through a smaller size");
        let pl: plan::Plan = plan::planned("kinds-first", Mix::PureRandom, dd, &sized, &[]).unwrap();
        let kinds: Tree<String, String> = kinds_placed(dd, &pl.picks, &[], &[]);
        for pk in &pl.picks {
            assert_eq!(kinds.get(&pk.id), Some(&pk.to));
        }
        let rs: Vec<Resize> = roll("kinds-first", dd, t, &kinds, &[]);
        let mut forced: usize = 0;
        for pk in &pl.picks {
            let p: &ed::Placement = dd.placement(&pk.id).unwrap();
            let k: &Kind = dd.kind(&pk.to).unwrap();
            let r: Option<&Resize> = rs.iter().find(|r| r.id == pk.id);
            let tier: Tier = r.map_or(Tier::M, |r| r.tier);
            assert!(resolve_spot(k, p, scale_of(t, &pk.to, tier).unwrap()).is_some(), "{} {} {:?}", pk.id, pk.to, tier);
            if resolve_spot(k, p, 1.0).is_none() {
                assert!(tier < Tier::M);
                forced += 1;
            }
        }
        println!("SIZES rando: {} picks, {} resized, {forced} only fit when shrunk", pl.picks.len(), rs.iter().filter(|r| pl.picks.iter().any(|p| p.id == r.id)).count());
    }

    #[test]
    fn the_size_off_plan_is_the_old_plan() {
        let dd: &Data = d();
        let a: plan::Plan = plan::planned("same", Mix::PureRandom, dd, &plan::fits_of_with(dd, true, None), &[]).unwrap();
        let b: plan::Plan = plan::planned("same", Mix::PureRandom, dd, &plan::fits_of_sized(dd, true, None, None), &[]).unwrap();
        assert_eq!(a.picks, b.picks);
    }

    #[test]
    fn size_stats_stack_once_on_top_of_the_global_scaling_already_in_the_staged_pack() {
        let s: &SizeSpec = sizes().spec("Enemy_Stalfos", Tier::Xl).unwrap();
        assert_eq!(STAGED, GlobalScale::default());
        let staged: i32 = stats::scaled_life(10, 200);
        let want: i32 = (10.0 * 2.0 * s.hp_mult).round().min(99.0) as i32;
        assert_eq!(life_of(staged, s, STAGED), Some(want));
        let (hit, _): (i32, f32) = stats::scaled_power(4, 150);
        assert_eq!(damage_of(hit, s, STAGED), Some((6.0 * s.damage_mult).round() as i32));
        let fast: f64 = 2.0 * 1.5;
        assert!((speed_of("WalkSpeed", fast, s, STAGED).unwrap() - 2.0 * 1.5 * s.speed_mult).abs() < 1e-9);
        let one: i32 = stats::scaled_life(10, stats::INSTA_KILL);
        let xl_high: &SizeSpec = sizes().spec("Enemy_Keese", Tier::Xl).unwrap();
        assert_eq!(life_of(one, &held(xl_high, true), STAGED), Some(1));
        assert!(life_of(one, &held(xl_high, false), STAGED).unwrap() > 1);
        let mut pinned: SizeSpec = xl_high.clone();
        pinned.overrides.hp = Some(40);
        assert_eq!(life_of(one, &held(&pinned, true), STAGED), Some(1));
    }

    #[test]
    fn feat_xl_enemy_hp_uses_sublinear_size_curve() {
        let t: &SizeTable = sizes();
        for (kind, tiers) in &t.kinds {
            for (tier, spec) in tiers {
                let exp: f64 = if spec.scale > 1.0 { 0.35 } else { 1.0 };
                let want: f64 = (spec.scale.powf(exp) * 1000.0).round() / 1000.0;
                assert!((spec.hp_mult - want).abs() < 1e-9, "{kind} {tier:?}: hp_mult {} != {want}", spec.hp_mult);
            }
        }
        let s: &SizeSpec = t.spec("Enemy_C_KnuckleBlack", Tier::S).unwrap();
        let l: &SizeSpec = t.spec("Enemy_C_KnuckleBlack", Tier::L).unwrap();
        let xl: &SizeSpec = t.spec("Enemy_C_KnuckleBlack", Tier::Xl).unwrap();
        let base_100: i32 = stats::scaled_life(34, 100);
        let base_150: i32 = stats::scaled_life(34, 150);
        let base_175: i32 = stats::scaled_life(34, 175);
        assert_eq!(life_of(base_100, s, STAGED), Some(21));
        assert_eq!(life_of(base_100, l, STAGED), Some(36));
        assert_eq!(life_of(base_100, xl, STAGED), Some(38));
        assert_eq!(life_of(base_150, s, STAGED), Some(32));
        assert_eq!(life_of(base_150, l, STAGED), Some(54));
        assert_eq!(life_of(base_150, xl, STAGED), Some(57));
        assert_eq!(life_of(base_175, xl, STAGED), Some(67));
    }

    #[test]
    fn a_sized_clone_keeps_its_base_kind_soul() {
        let (dd, t): (&Data, &SizeTable) = (d(), sizes());
        for (kind, tiers) in &t.kinds {
            let Some(k) = dd.kind(kind) else {
                continue;
            };
            for s in tiers.values() {
                let base: &str = crate::difficulty::size_data::base_kind_of(&s.actor, t).unwrap();
                assert_eq!(dd.kind(base).and_then(|b| b.soul.clone()), k.soul.clone(), "{}", s.actor);
                assert!(dd.kind(&s.actor).is_none(), "{} is listed as its own kind", s.actor);
            }
        }
    }

    #[test]
    fn bug_a_giant_flier_is_refused_where_it_fits_lower_down() {
        let (dd, t): (&Data, &SizeTable) = (d(), sizes());
        let k: &Kind = dd.kind("Enemy_Poe").unwrap();
        let xl: f64 = scale_of(t, &k.id, Tier::Xl).unwrap();
        let free = |p: &&ed::Placement| p.source == Src::Vanilla && p.can_be_swapped && p.hash.is_some() && !p.id.contains('/') && p.kind != k.id && fits_at(k, p.spot.as_ref(), xl);
        let low: Vec<&ed::Placement> = plan::present(dd).map(|(_, p)| p).filter(free).filter(|p| sunk(k, p.spot.as_ref().unwrap(), xl) > 0.05).collect();
        println!("GIANT-LOWERED {} spots take a giant Poe only below the place of a medium one", low.len());
        assert!(!low.is_empty(), "no spot lowers a giant Poe to make it fit");
        let p: &ed::Placement = low.iter().find(|p| crate::enemy_rando::swap_plando::gates_of(dd, p).is_empty()).unwrap();
        let kinds: Tree<String, String> = [(p.id.clone(), k.id.clone())].into_iter().collect();
        let own: En = En { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: k.id.clone(), at: None, yaw: None };
        let point: [f32; 3] = [p.pos[0] as f32, p.pos[1] as f32 + 0.25, p.pos[2] as f32];
        let seed: String = (0..500).map(|i| i.to_string()).find(|s| roll(s, dd, t, &kinds, &[]).iter().any(|r| r.tier == Tier::Xl)).unwrap();
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: the written height is not checked");
            return;
        };
        let mut rf: Rf = Rf::open(std::path::Path::new(&root)).unwrap();
        let o: crate::difficulty::Opts = crate::difficulty::Opts { random_sizes: true, ..Default::default() };
        let mut at = |e: En| -> [f32; 3] {
            let outs: Vec<Ot> = crate::difficulty::stage_planned(&mut rf, &o, &|_: &str| None, &seed, &[e], &mut Vec::new(), &mut false, false).unwrap();
            let acts: Vec<Nd> = outs.iter().filter(|o| o.path.starts_with(&format!("{BANC}{}/", p.map)) && o.path.ends_with(EXT)).flat_map(|o| By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap().root.get("Actors").unwrap().as_arr().unwrap().to_vec()).collect();
            let a: Nd = acts.into_iter().find(|a| hof(a) == p.hash).unwrap();
            assert_eq!(a.get("Gyaml").and_then(Nd::as_str), Some(sized_actor_name(&k.id, Tier::Xl).as_str()));
            pos(&a).unwrap()
        };
        let want: f64 = dd.lifted_on(&k.id, p) - sunk(k, p.spot.as_ref().unwrap(), xl);
        assert!((f64::from(at(own.clone())[1]) - want).abs() < 1e-3, "{}: the giant Poe is not written {want}", p.id);
        assert_eq!(at(En { at: Some(point), ..own }), point, "{}: a hand-placed point moved", p.id);
    }

    #[test]
    fn staging_renames_only_the_rolled_actor_and_keeps_its_hash_and_links() {
        let mut y: By = By {
            root: Nd::Map(vec![(
                "Actors".to_string(),
                Nd::Arr(vec![
                    Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_Stalfos".to_string())), ("Hash".to_string(), Nd::U64(7)), ("Links".to_string(), Nd::Arr(Vec::new()))]),
                    Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_Keese".to_string())), ("Hash".to_string(), Nd::U64(7))]),
                    Nd::Map(vec![("Gyaml".to_string(), Nd::Str("Enemy_Stalfos".to_string())), ("Hash".to_string(), Nd::U64(8))]),
                ]),
            )]),
            version: 7,
            big: false,
        };
        let r: Resize = Resize { id: "x".to_string(), base: "Enemy_Stalfos".to_string(), tier: Tier::Xl, sunk: 0.0 };
        let gone: Resize = Resize { id: "y".to_string(), base: "Enemy_Moblin".to_string(), tier: Tier::Xs, sunk: 0.0 };
        let hs: Map<u64, &Resize> = [(7, &r), (9, &gone)].into_iter().collect();
        let mut t: Tally = Tally::default();
        let mut hit: Set<&str> = Set::new();
        let acts: &mut Vec<Nd> = y.root.get_mut("Actors").and_then(Nd::as_arr_mut).unwrap();
        assert_eq!(rename(acts, &hs, &mut t, &mut hit), 1);
        assert_eq!(t.renamed, [(Tier::Xl, 1)].into_iter().collect());
        assert_eq!(t.clones, [("Enemy_Stalfos".to_string(), Tier::Xl)].into_iter().collect());
        assert_eq!(hit, ["x"].into_iter().collect());
        let names: Vec<&str> = acts.iter().map(|a| a.get("Gyaml").and_then(Nd::as_str).unwrap()).collect();
        assert_eq!(names, vec!["Enemy_C_XL_Stalfos", "Enemy_Keese", "Enemy_Stalfos"]);
        assert_eq!(hof(&acts[0]), Some(7));
        assert!(acts[0].get("Links").is_some());
    }

    #[test]
    fn a_hash_that_cannot_be_renamed_fails_when_the_medium_size_does_not_fit() {
        let (dd, t): (&Data, &SizeTable) = (d(), sizes());
        let mut forced: Option<Resize> = None;
        let mut roomy: Option<Resize> = None;
        for (_, p) in plan::present(dd) {
            for k in dd.placeable() {
                let tiers: Vec<Tier> = fitting_tiers_on(k, p, t);
                let Some(small) = tiers.iter().copied().find(|x| *x != Tier::M) else {
                    continue;
                };
                let r: Resize = Resize { id: p.id.clone(), base: k.id.clone(), tier: small, sunk: 0.0 };
                if fits_at(k, p.spot.as_ref(), 1.0) {
                    roomy.get_or_insert(r);
                } else {
                    forced.get_or_insert(r);
                }
            }
            if forced.is_some() && roomy.is_some() {
                break;
            }
        }
        let (forced, roomy): (Resize, Resize) = (forced.unwrap(), roomy.unwrap());
        let mut y: Vec<Nd> = vec![Nd::Map(vec![("Gyaml".to_string(), Nd::Str(forced.base.clone())), ("Hash".to_string(), Nd::U64(1))])];
        let hs: Map<u64, &Resize> = [(2, &forced)].into_iter().collect();
        let mut tl: Tally = Tally::default();
        let mut hit: Set<&str> = Set::new();
        assert_eq!(rename(&mut y, &hs, &mut tl, &mut hit), 0);
        let e: String = missed(dd, std::slice::from_ref(&forced), &hit).unwrap_err().to_string();
        assert!(e.contains(&forced.id) && e.contains("medium size does not fit"), "{e}");
        assert_eq!(missed(dd, std::slice::from_ref(&roomy), &hit).unwrap(), 1);
        hit.insert(forced.id.as_str());
        assert_eq!(missed(dd, &[forced.clone()], &hit).unwrap(), 0);
        let gone: Resize = Resize { id: "no-such-placement".to_string(), base: "Enemy_Nobody".to_string(), tier: Tier::Xs, sunk: 0.0 };
        assert!(missed(dd, &[gone], &hit).is_err());
        let alt_ok: Resize = Resize { id: "ebc4852cbd574191".to_string(), base: "Enemy_Stalfos".to_string(), tier: Tier::S, sunk: 0.0 };
        assert_eq!(missed(dd, &[alt_ok], &hit).unwrap(), 1);
    }

    #[test]
    fn the_note_counts_each_tier_and_the_built_kinds() {
        let mut t: Tally = Tally::default();
        t.renamed.insert(Tier::Xs, 2);
        t.renamed.insert(Tier::Xl, 1);
        t.clones.insert(("Enemy_Stalfos".to_string(), Tier::Xs));
        t.clones.insert(("Enemy_Keese".to_string(), Tier::Xl));
        assert_eq!(note(&t), "Random enemy sizes: 3 enemies resized (XS 2, S 0, L 0, XL 1), using 2 sized enemy kinds.");
        t.missed = 4;
        assert!(note(&t).ends_with("4 rolled sizes found no matching actor in the map files and stayed medium."));
    }
}
