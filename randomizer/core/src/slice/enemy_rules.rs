use std::collections::{BTreeSet as Set, HashMap as Map};

use crate::difficulty::enemy_bound::{self as eb, Verdict as Vd};
use crate::difficulty::gates as gt;
use crate::enemy_rando::gate_lock as gl;
use crate::enemy_rando::data::{Age as Ag, Data as Ed, Gate as Eg, Opens as Op, Placement as Pl, Scope as Sc, Source as Sr};
use crate::enemy_rando::plan::{Add as Ad, Pick as Pk};
use crate::error::{Error as E, Res};
use crate::logic_json::Json;
use crate::world::Spec;

pub const SPOTS: &[&str] = &["locations", "events"];
pub const EXITS: &str = "exits";
pub const ARROW: &str = " -> ";
pub const WARP_SONG: &str = "(can_play(Minuet_of_Forest) or can_play(Bolero_of_Fire) or can_play(Serenade_of_Water) or can_play(Requiem_of_Spirit) or can_play(Nocturne_of_Shadow) or can_play(Prelude_of_Light))";
const ADULT_DUNGEONS: [&str; 8] = [
    "FireTemple",
    "ForestTemple",
    "GerudoTrainingGround",
    "IceCavern",
    "InsideGanonCastle",
    "ShadowTemple",
    "SpiritTemple",
    "WaterTemple",
];
const CHILD_SPIRIT_GATE: &str = "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub gate: String,
    pub term: String,
    pub locations: Vec<String>,
    pub exits: Vec<(String, String)>,
    pub age: Ag,
}

fn and(rule: &mut Json, term: &str, what: &str) -> Res<()> {
    let Json::Str(old) = rule else {
        return Err(E::Msg(format!("enemy rules: the rule of {what} is not text")));
    };
    *old = format!("({}) and ({term})", old.trim());
    Ok(())
}

fn put(files: &mut [Json], from: Option<&str>, name: &str, term: &str) -> Res<usize> {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let Json::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let Json::Obj(fields) = reg else {
                continue;
            };
            let here: bool = from.is_none_or(|x| fields.iter().any(|(k, v)| k == "region_name" && v.as_str() == Some(x)));
            if !here {
                continue;
            }
            for (k, v) in fields.iter_mut() {
                let wanted: bool = if from.is_some() { k == EXITS } else { SPOTS.contains(&k.as_str()) };
                let Json::Obj(rows) = v else {
                    continue;
                };
                if !wanted {
                    continue;
                }
                for (row, rule) in rows.iter_mut() {
                    if row == name {
                        and(rule, term, name)?;
                        n += 1;
                    }
                }
            }
        }
    }
    Ok(n)
}

type Spot = (Option<String>, String);
type Halves = (Vec<String>, Vec<String>);

fn one(files: &mut [Json], from: Option<&str>, name: &str, term: &str) -> Res<()> {
    match (put(files, from, name, term)?, from) {
        (1, _) => Ok(()),
        (n, None) => Err(E::Msg(format!("enemy rules: {name} matched {n} logic locations instead of one"))),
        (n, Some(a)) => Err(E::Msg(format!("enemy rules: the exit {a} -> {name} matched {n} times instead of once"))),
    }
}

fn halves(h: &Halves) -> Option<String> {
    let join = |v: &[String]| -> String { v.iter().map(|t| format!("({t})")).collect::<Vec<String>>().join(" and ") };
    match (h.0.is_empty(), h.1.is_empty()) {
        (true, true) => None,
        (false, true) => Some(format!("is_adult or ({})", join(&h.0))),
        (true, false) => Some(format!("is_child or ({})", join(&h.1))),
        (false, false) => Some(format!("(is_child and ({})) or (is_adult and ({}))", join(&h.0), join(&h.1))),
    }
}

pub fn apply(files: &mut [Json], terms: &[Term]) -> Res<usize> {
    let mut done: usize = 0;
    let mut aged: std::collections::BTreeMap<Spot, Halves> = std::collections::BTreeMap::new();
    for t in terms {
        let spots: Vec<Spot> = t.locations.iter().map(|l| (None, l.clone())).chain(t.exits.iter().map(|(a, b)| (Some(a.clone()), b.clone()))).collect();
        for s in spots {
            match t.age {
                Ag::Both => {
                    one(files, s.0.as_deref(), &s.1, &t.term)?;
                    done += 1;
                }
                Ag::Child => aged.entry(s).or_default().0.push(t.term.clone()),
                Ag::Adult => aged.entry(s).or_default().1.push(t.term.clone()),
            }
        }
    }
    for (s, h) in &aged {
        if let Some(rule) = halves(h) {
            one(files, s.0.as_deref(), &s.1, &rule)?;
            done += 1;
        }
    }
    Ok(done)
}

pub(crate) fn gate_age(d: &Ed, g: &Eg) -> Ag {
    if g.source != Sr::Extra {
        return Ag::Both;
    }
    let at: Ag = g.target.as_ref().map_or(Ag::Both, |t| gl::map_age(t.map()));
    if at != Ag::Both {
        return at;
    }
    g.watches.iter().filter_map(|w| d.placement(&w.placement)).map(|p| p.age).find(|a| *a != Ag::Both).unwrap_or(Ag::Both)
}

fn way(s: &str, id: &str) -> Res<(String, String)> {
    s.split_once(ARROW).map(|(a, b)| (a.to_string(), b.to_string())).ok_or_else(|| E::Msg(format!("enemy rules: {id}: the way {s} is not written as region -> region")))
}

fn resolve_watches<'a>(d: &Ed, ws: impl Iterator<Item = &'a crate::enemy_rando::data::Watch>) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for w in ws {
        let near: Vec<String> = match d.placement(&w.placement).filter(|_| gt::bare(&w.placement)) {
            Some(a) => d
                .placements
                .iter()
                .filter(|q| q.source == Sr::Vanilla && q.scope == Sc::Enemy && q.map == a.map && gt::guarding(&q.kind))
                .filter(|q| q.pos.iter().zip(a.pos.iter()).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt() < f64::from(gt::REACH))
                .map(|q| q.id.clone())
                .collect(),
            None => vec![w.placement.clone()],
        };
        for id in near {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

pub(crate) fn watched(d: &Ed, g: &Eg) -> Vec<String> {
    resolve_watches(d, g.all_watches())
}

pub(crate) fn kills(d: &Ed, g: &Eg, by: &Map<&str, &str>) -> Res<Set<String>> {
    let mut hs: Set<String> = Set::new();
    let ids: Vec<String> = if g.can_be_swapped {
        watched(d, g)
    } else if !g.shadowed_watches.is_empty() {
        resolve_watches(d, g.shadowed_watches.iter())
    } else {
        return Ok(hs);
    };
    if !ids.iter().any(|i| by.contains_key(i.as_str())) {
        return Ok(hs);
    }
    for id in &ids {
        let Some(p) = d.placement(id) else {
            continue;
        };
        let picked: Option<&str> = by.get(id.as_str()).copied();
        if picked.is_none() && (p.source != Sr::Vanilla || p.scope != Sc::Enemy) {
            continue;
        }
        let kind: &str = picked.unwrap_or(p.kind.as_str());
        match d.kind(kind).and_then(|k| k.can_kill.as_ref()) {
            Some(h) => {
                hs.insert(h.clone());
            }
            None if picked.is_some() => return Err(E::Msg(format!("enemy rules: {kind} was picked for {} in the room {} but has no kill helper to ask of the logic", p.id, g.id))),
            None => {}
        }
    }
    Ok(hs)
}

pub fn added(d: &Ed, picks: &[Pk]) -> Vec<Ad> {
    picks
        .iter()
        .filter_map(|k| d.placement(&k.id).filter(|p| p.source != Sr::Vanilla || p.scope != Sc::Enemy).map(|p| (k, p)))
        .map(|(k, p)| Ad { id: p.id.clone(), map: p.map.clone(), age: p.age, room: p.room, kind: k.to.clone(), pos: p.pos, rot_y: p.rot_y, scale: p.scale, behavior: p.behavior.clone() })
        .collect()
}

pub fn souled(d: &Ed, picks: &[Pk]) -> Map<String, String> {
    souled_mode(d, picks, crate::enemy_souls::Mode::Enemies)
}

pub fn souled_mode(d: &Ed, picks: &[Pk], mode: crate::enemy_souls::Mode) -> Map<String, String> {
    with_kills(d, &soul_tokens(d, picks, mode), mode)
}

fn soul_tokens(d: &Ed, picks: &[Pk], mode: crate::enemy_souls::Mode) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for r in eb::bound_mode(d, mode, picks, &added(d, picks)) {
        if let Vd::Bound(soul) = r.verdict {
            let tok: String = if mode.regional() {
                crate::enemy_souls::souls::of_suffix(&soul).map(crate::enemy_souls::souls::region_token).unwrap_or_else(|| crate::slice::soul_rules::token(&soul))
            } else {
                crate::slice::soul_rules::token(&soul)
            };
            out.push((r.id, r.kind, tok));
        }
    }
    out
}

fn with_kills(d: &Ed, souls: &[(String, String, String)], mode: crate::enemy_souls::Mode) -> Map<String, String> {
    let mut out: Map<String, String> = Map::new();
    for (id, kind, tok) in souls {
        let h: String = match d.kind(kind).and_then(|k| k.can_kill.clone()) {
            Some(ck) if mode.regional() => format!("({ck}) and {tok}"),
            Some(ck) => ck,
            None => tok.clone(),
        };
        out.insert(id.clone(), h);
    }
    out
}

fn traced(g: &Eg) -> Option<&Op> {
    g.opens.as_ref().filter(|o| g.by_enemies() && !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty()))
}

pub fn per_placement_term(d: &Ed, p: &Pl, by: &Map<&str, &str>) -> Res<String> {
    per_placement_term_with(d, p, by, &Map::new())
}

pub fn per_placement_term_with(d: &Ed, p: &Pl, by: &Map<&str, &str>, held: &Map<String, String>) -> Res<String> {
    let kind: &str = by.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str());
    let Some(kill) = d.kind(kind).and_then(|k| k.can_kill.as_ref()) else {
        return Err(E::Msg(format!("enemy rules: {} holds a check but its final kind {kind} has no kill helper to ask of the logic", p.id)));
    };
    let term: &str = held.get(&p.id).map(String::as_str).unwrap_or(kill.as_str());
    let mut out: String = match p.age {
        Ag::Child => format!("is_child and {term}"),
        Ag::Adult => format!("is_adult and {term}"),
        Ag::Both => term.to_string(),
    };
    if let Some(r) = p.requires.as_deref() {
        out = format!("{out} and ({r})");
    }
    Ok(out)
}

pub fn terms(picks: &[Pk], d: &Ed) -> Res<Vec<Term>> {
    terms_with(picks, &[], d)
}

pub fn terms_with(picks: &[Pk], active_gates: &[u8], d: &Ed) -> Res<Vec<Term>> {
    terms_mode_for(picks, Some(active_gates), d, crate::enemy_souls::Mode::Off)
}

pub fn terms_souls(picks: &[Pk], d: &Ed, souls: bool) -> Res<Vec<Term>> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    terms_mode(picks, d, mode)
}

pub fn terms_mode(picks: &[Pk], d: &Ed, mode: crate::enemy_souls::Mode) -> Res<Vec<Term>> {
    terms_mode_for(picks, None, d, mode)
}

pub fn terms_mode_for(picks: &[Pk], active_gates: Option<&[u8]>, d: &Ed, mode: crate::enemy_souls::Mode) -> Res<Vec<Term>> {
    let souls: bool = mode.on();
    let by: Map<&str, &str> = picks.iter().map(|p| (p.id.as_str(), p.to.as_str())).collect();
    let bound: Vec<(String, String, String)> = if souls { soul_tokens(d, picks, mode) } else { Vec::new() };
    let held: Map<String, String> = with_kills(d, &bound, mode);
    let active: Option<Set<String>> = active_gates.map(|ids| ids.iter().map(|id| format!("extra/gate_{id:02}")).collect());
    let mut out: Vec<Term> = Vec::new();
    for g in d.gates.values() {
        if g.source == Sr::Extra && active.as_ref().is_some_and(|a| !a.contains(&g.id)) {
            continue;
        }
        let Some(o) = traced(g) else {
            continue;
        };
        let ids: Vec<String> = watched(d, g);
        let mut hs: Set<String> = match gl::pick(d, g) {
            Some(l) => gl::rule(d, g, l, &by)?,
            None => kills(d, g, &by)?,
        };
        let has_soul_guard: bool = ids.iter().any(|i| held.contains_key(i));
        hs.extend(ids.iter().filter_map(|i| held.get(i).cloned()));
        let locks_way: bool = !o.exits.is_empty() || !o.entries.is_empty();
        if souls && has_soul_guard && locks_way && !g.id.starts_with("extra/") && g.id != CHILD_SPIRIT_GATE && ADULT_DUNGEONS.contains(&g.map.as_str()) {
            hs.insert(WARP_SONG.to_string());
        }
        if hs.is_empty() {
            continue;
        }
        let term: String = hs.into_iter().collect::<Vec<String>>().join(" and ");
        let exits: Vec<(String, String)> = o.exits.iter().chain(o.entries.iter()).map(|x| way(x, &g.id)).collect::<Res<Vec<(String, String)>>>()?;
        out.push(Term { gate: g.id.clone(), term, locations: o.locations.clone(), exits, age: gate_age(d, g) });
    }
    Ok(out)
}

pub fn patch_plan(s: &mut Spec, picks: &[Pk], d: &Ed) -> Res<Vec<Term>> {
    patch_plan_with(s, picks, &[], d)
}

pub fn patch_plan_with(s: &mut Spec, picks: &[Pk], active_gates: &[u8], d: &Ed) -> Res<Vec<Term>> {
    patch_mode_for(s, picks, Some(active_gates), d, crate::enemy_souls::Mode::Off)
}

pub fn patch_souls(s: &mut Spec, picks: &[Pk], d: &Ed, souls: bool) -> Res<Vec<Term>> {
    let mode: crate::enemy_souls::Mode = if souls { crate::enemy_souls::Mode::Enemies } else { crate::enemy_souls::Mode::Off };
    patch_mode(s, picks, d, mode)
}

pub fn patch_mode(s: &mut Spec, picks: &[Pk], d: &Ed, mode: crate::enemy_souls::Mode) -> Res<Vec<Term>> {
    patch_mode_for(s, picks, None, d, mode)
}

pub fn patch_mode_for(s: &mut Spec, picks: &[Pk], active_gates: Option<&[u8]>, d: &Ed, mode: crate::enemy_souls::Mode) -> Res<Vec<Term>> {
    let t: Vec<Term> = terms_mode_for(picks, active_gates, d, mode)?;
    apply(&mut s.regions, &t)?;
    Ok(t)
}

pub fn summary(picks: &[Pk], terms: &[Term]) -> String {
    summary_with(picks, terms, false)
}

pub fn summary_with(picks: &[Pk], terms: &[Term], souls: bool) -> String {
    let changed: Vec<&Pk> = picks.iter().filter(|p| p.from != p.to).collect();
    let maps: Set<&str> = changed.iter().map(|p| p.map.as_str()).collect();
    let spots: usize = terms.iter().map(|t| t.locations.len() + t.exits.len()).sum();
    if changed.is_empty() {
        if souls {
            return format!("Enemy souls: {} rooms with a door or chest behind their enemies ask the logic for the right souls, on {spots} spots.", terms.len());
        }
        return format!("Enemy gates: {} gates ask the logic for what kills their guards, on {spots} spots.", terms.len());
    }
    format!("Enemy randomizer: {} enemies change kind in {} maps. {} rooms with a door or chest behind their enemies ask the logic for what kills the new kinds, on {spots} spots.", changed.len(), maps.len(), terms.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data as ed;
    use crate::enemy_rando::plan as plan;
    use crate::enemy_rando::swap_mix::Mix as Mx;
    use crate::logic_json::parse;
    use crate::rules::{eval, Age, Ctx, Reach as Rc};
    use crate::search::Search;

    const KILLS: [(&str, &str); 1] = [(crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];
    const SPIRIT: &str = "SpiritTemple/SpiritTemple_Level_Room_04_03_Prefab_cba7";
    const JABU: &str = "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_09_Prefab_32ab";
    const ICE: &str = "IceCavern/IceCavern_Level_Room_01_Prefab_38f7";
    const FIRE: &str = "FireTemple/FireTemple_Level_Room_15_Prefab_e334";

    fn files() -> Vec<Json> {
        vec![parse(r#"[{"region_name": "A", "locations": {"Chest": "True", "Pot": "True"}, "events": {"Gate Open": "is_adult"}, "exits": {"B": "Small_Key", "C": "True"}}, {"region_name": "B", "locations": {"Other": "True"}, "exits": {"C": "True"}}]"#).unwrap()]
    }

    fn rule(f: &[Json], region: &str, part: &str, name: &str) -> String {
        f[0].as_arr().unwrap().iter().find(|r| r.get("region_name").and_then(|x| x.as_str()) == Some(region)).unwrap().get(part).unwrap().get(name).unwrap().as_str().unwrap().to_string()
    }

    #[test]
    fn terms_are_anded_onto_locations_events_and_exits_and_nothing_else() {
        let mut f: Vec<Json> = files();
        let t: Term = Term { gate: "g".to_string(), term: "kill_wolfos and kill_redead".to_string(), locations: vec!["Chest".to_string(), "Gate Open".to_string()], exits: vec![("A".to_string(), "B".to_string())], age: Ag::Both };
        assert_eq!(apply(&mut f, &[t]).unwrap(), 3);
        assert_eq!(rule(&f, "A", "locations", "Chest"), "(True) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "events", "Gate Open"), "(is_adult) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "exits", "B"), "(Small_Key) and (kill_wolfos and kill_redead)");
        assert_eq!(rule(&f, "A", "locations", "Pot"), "True");
        assert_eq!(rule(&f, "A", "exits", "C"), "True");
        assert_eq!(rule(&f, "B", "exits", "C"), "True");
    }

    fn all_to(gate: &str, kind: &str) -> Vec<Pk> {
        let d: &ed::Data = ed::data().unwrap();
        d.gate(gate)
            .unwrap()
            .watches
            .iter()
            .filter_map(|w| d.placement(&w.placement))
            .filter(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy)
            .map(|p| Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap_or(0), from: p.kind.clone(), to: kind.to_string() })
            .collect()
    }

    fn forced(d: &crate::slice::data::Data, over: &[(&str, &str)], gate: &str, kind: &str) -> Res<crate::world::World> {
        let mut with: Vec<(&str, &str)> = over.to_vec();
        with.extend(KILLS);
        let mut s: Spec = crate::slice::logic::spec(d, &with)?;
        patch_plan(&mut s, &all_to(gate, kind), ed::data()?)?;
        crate::slice::logic::world_from(s)
    }

    fn vanilla_without(w: &crate::world::World, d: &crate::slice::data::Data, gone: &[&str]) -> crate::world::Placement {
        let mut p: crate::world::Placement = crate::slice::fill::vanilla_place(w, d).unwrap();
        let g: Vec<crate::logic_items::ItemId> = gone.iter().map(|n| w.item(n).unwrap()).collect();
        let f: crate::logic_items::ItemId = w.item("Rupees (5)").unwrap();
        for l in &w.real {
            if p.get(*l).is_some_and(|i| g.contains(&i)) {
                p.put(*l, f);
            }
        }
        p
    }

    fn extra_to(gate: &str, kind: &str) -> Vec<Pk> {
        let d: &ed::Data = ed::data().unwrap();
        d.gate(gate).unwrap().watches.iter().map(|w| Pk { id: w.placement.clone(), map: d.gate(gate).unwrap().map.clone(), hash: 0, from: String::new(), to: kind.to_string() }).collect()
    }

    fn probe_world(ts: &[Term], names: &[String]) -> crate::world::World {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
        s.settings.set_bool("shuffle_master_sword", true);
        let rows: Vec<String> = names.iter().map(|n| format!("\"{n}\": \"True\"")).collect();
        s.add_regions(&format!("[{{\"region_name\": \"Probe Room\", \"locations\": {{{}}}}}]", rows.join(", "))).unwrap();
        apply(&mut s.regions, ts).unwrap();
        crate::slice::logic::world_from(s).unwrap()
    }

    fn holds(w: &crate::world::World, name: &str, items: &[&str], age: Age) -> bool {
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for n in items {
            cnt[w.item(n).unwrap_or_else(|| panic!("{n}"))] = 1;
        }
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Ctx = Ctx { cnt: &cnt, age: Some(age), tod: 0, region: l.region, q: None };
        l.rule.always || (!l.rule.never && eval(&l.rule.node, &c))
    }

    fn at_probe(ts: &[Term]) -> Vec<Term> {
        ts.iter().map(|t| Term { locations: vec!["Probe".to_string()], exits: Vec::new(), ..t.clone() }).collect()
    }

    #[test]
    fn a_child_armos_and_an_adult_stalfos_on_one_location_ask_each_age_only_for_its_own_guard() {
        let ed: &ed::Data = ed::data().unwrap();
        let mut picks: Vec<Pk> = extra_to("extra/gate_17", "Enemy_Amos");
        picks.extend(extra_to("extra/gate_18", "Enemy_Stalfos"));
        let ts: Vec<Term> = terms_with(&picks, &[17, 18], ed).unwrap();
        assert_eq!(ts.len(), 2, "{ts:?}");
        let w: crate::world::World = probe_world(&at_probe(&ts), &["Probe".to_string()]);
        assert!(holds(&w, "Probe", &["Bomb Bag"], Age::Child), "a child with Bombs alone beats the Armos");
        assert!(holds(&w, "Probe", &["Master Sword"], Age::Adult), "an adult with a sword alone beats the Stalfos");
        assert!(!holds(&w, "Probe", &["Kokiri Sword"], Age::Child), "a child with a sword alone cannot beat the Armos");
        assert!(!holds(&w, "Probe", &["Bomb Bag"], Age::Adult), "an adult with Bombs alone cannot beat the Stalfos");
        assert!(!holds(&w, "Probe", &[], Age::Child) && !holds(&w, "Probe", &[], Age::Adult));
    }

    #[test]
    fn a_gate_on_one_ages_map_only_leaves_the_other_age_free_and_two_of_one_age_both_apply() {
        let ed: &ed::Data = ed::data().unwrap();
        let one = |picks: &[Pk], ids: &[u8]| -> crate::world::World { probe_world(&at_probe(&terms_with(picks, ids, ed).unwrap()), &["Probe".to_string()]) };
        let child: crate::world::World = one(&extra_to("extra/gate_17", "Enemy_Amos"), &[17]);
        assert!(holds(&child, "Probe", &[], Age::Adult), "the adult meets no gate");
        assert!(!holds(&child, "Probe", &["Kokiri Sword"], Age::Child) && holds(&child, "Probe", &["Bomb Bag"], Age::Child));
        let adult: crate::world::World = one(&extra_to("extra/gate_18", "Enemy_Stalfos"), &[18]);
        assert!(holds(&adult, "Probe", &[], Age::Child), "the child meets no gate");
        assert!(!holds(&adult, "Probe", &[], Age::Adult) && holds(&adult, "Probe", &["Master Sword"], Age::Adult));
        let mut picks: Vec<Pk> = extra_to("extra/gate_17", "Enemy_Amos");
        picks.extend(extra_to("extra/gate_02", "Enemy_Beamos"));
        let two: crate::world::World = one(&picks, &[17, 2]);
        assert!(holds(&two, "Probe", &[], Age::Adult));
        assert!(holds(&two, "Probe", &["Bomb Bag"], Age::Child), "Bombs kill both");
        assert!(!holds(&two, "Probe", &["Kokiri Sword"], Age::Child));
    }

    #[test]
    fn gates_that_share_exits_ask_each_age_only_for_its_own_guards() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        for (c, a) in [(17u8, 18u8), (21, 28)] {
            let (gc, ga): (String, String) = (format!("extra/gate_{c:02}"), format!("extra/gate_{a:02}"));
            assert_eq!(gate_age(ed, ed.gate(&gc).unwrap()), Ag::Child);
            assert_eq!(gate_age(ed, ed.gate(&ga).unwrap()), Ag::Adult);
            let mut picks: Vec<Pk> = extra_to(&gc, "Enemy_Amos");
            picks.extend(extra_to(&ga, "Enemy_Stalfos"));
            let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            let ts: Vec<Term> = patch_plan_with(&mut s, &picks, &[c, a], ed).unwrap();
            let shared: Vec<(String, String)> = ts[0].exits.iter().filter(|e| ts[1].exits.contains(e)).cloned().collect();
            assert!(!shared.is_empty(), "gates {c} and {a} share an exit");
            let (from, to): &(String, String) = &shared[0];
            let rules: Vec<&Json> = s.regions.iter().filter_map(|f| f.as_arr()).flatten().filter(|r| r.get("region_name").and_then(|x| x.as_str()) == Some(from.as_str())).collect();
            let text: String = rules.iter().filter_map(|r| r.get("exits").and_then(|m| m.get(to))).filter_map(|v| v.as_str()).collect();
            assert!(text.ends_with("and ((is_child and ((can_kill_armos))) or (is_adult and ((can_kill_stalfos))))") || text.ends_with("and ((is_child and (can_kill_armos)) or (is_adult and (can_kill_stalfos)))"), "{text}");
            let w: crate::world::World = probe_world(&at_probe(&ts), &["Probe".to_string()]);
            assert!(holds(&w, "Probe", &["Bomb Bag"], Age::Child) && !holds(&w, "Probe", &["Master Sword"], Age::Child));
            assert!(holds(&w, "Probe", &["Master Sword"], Age::Adult) && !holds(&w, "Probe", &["Bomb Bag"], Age::Adult));
        }
    }

    #[test]
    fn one_weapon_alone_never_satisfies_the_gate_rule_of_a_kind_it_does_not_kill() {
        use crate::enemy_rando::kill_gen::WEAPONS;
        let ed: &ed::Data = ed::data().unwrap();
        let kinds: Vec<&ed::Kind> = ed.kinds.values().filter(|k| k.can_kill.is_some() && (k.can_be_hand_placed || k.can_be_randomly_placed)).collect();
        let mut ts: Vec<Term> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for k in &kinds {
            for (tag, age) in [("c", Ag::Child), ("a", Ag::Adult)] {
                let n: String = format!("{tag} {}", k.id);
                names.push(n.clone());
                ts.push(Term { gate: n.clone(), term: k.can_kill.clone().unwrap(), locations: vec![n], exits: Vec::new(), age });
            }
        }
        let w: crate::world::World = probe_world(&ts, &names);
        let sets = |age: Age| -> Vec<(&'static str, Vec<&'static str>, Vec<usize>)> {
            let shield: &'static str = if age == Age::Child { "Deku Shield" } else { "Mirror Shield" };
            let sword: &'static str = if age == Age::Child { "Kokiri Sword" } else { "Master Sword" };
            vec![
                ("sword", vec![sword], vec![0]),
                ("bomb", vec!["Bomb Bag"], vec![1]),
                ("boomerang", vec!["Boomerang"], vec![2]),
                ("stick", vec!["Deku Stick Drop"], vec![3]),
                ("slingshot", vec!["Slingshot"], vec![4]),
                ("hammer", vec!["Megaton Hammer"], vec![5]),
                ("dins_fire", vec!["Dins Fire", "Magic Meter"], vec![6]),
                ("hookshot", vec!["Progressive Hookshot"], vec![7]),
                ("shield", vec![shield], vec![8]),
                ("bow", vec!["Bow"], vec![9]),
                ("fire_arrows", vec!["Fire Arrows", "Bow", "Magic Meter"], vec![9, 10]),
            ]
        };
        let (mut passes, mut checks): (usize, usize) = (0, 0);
        let mut bad: Vec<String> = Vec::new();
        for k in &kinds {
            for (tag, age) in [("c", Age::Child), ("a", Age::Adult)] {
                let n: String = format!("{tag} {}", k.id);
                let other: Age = if age == Age::Child { Age::Adult } else { Age::Child };
                assert!(holds(&w, &n, &[], other), "{n}: the other age meets no gate");
                for (name, items, ways) in sets(age) {
                    checks += 1;
                    if holds(&w, &n, &items, age) {
                        passes += 1;
                        if !ways.iter().any(|i| WEAPONS[*i].1(&k.dies_by) == Some(true)) {
                            bad.push(format!("{n} passes with {name} alone, the data says it does not kill"));
                        }
                    }
                    if name == "stick" && holds(&w, &n, &items, age) {
                        bad.push(format!("{n}: sticks pass"));
                    }
                }
            }
        }
        println!("{} kinds, {checks} weapon checks, {passes} passes", kinds.len());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(kinds.len() >= 60 && passes > kinds.len(), "{} {passes}", kinds.len());
    }

    #[test]
    fn twenty_seeds_with_no_enemy_gate_join_their_rules_as_nightly_does() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let mut spots: usize = 0;
        for i in 0..20 {
            let seed: String = format!("nightly{i}");
            let picks: Vec<Pk> = plan::plan_with(&seed, Mx::PureRandom, ed, &[], false, None).unwrap();
            let mut now: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            let mut old: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            let ts: Vec<Term> = patch_plan(&mut now, &picks, ed).unwrap();
            assert!(ts.iter().all(|t| t.age == Ag::Both && !t.gate.starts_with("extra/")), "{seed}");
            for t in &ts {
                for l in &t.locations {
                    assert_eq!(put(&mut old.regions, None, l, &t.term).unwrap(), 1);
                    spots += 1;
                }
                for (a, b) in &t.exits {
                    assert_eq!(put(&mut old.regions, Some(a), b, &t.term).unwrap(), 1);
                    spots += 1;
                }
            }
            assert_eq!(format!("{:?}", now.regions), format!("{:?}", old.regions), "{seed}");
        }
        println!("20 seeds, {spots} spots joined as on nightly");
        assert!(spots > 0);
    }

    #[test]
    fn every_traced_opens_name_is_found_once_in_the_logic() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let mut spots: usize = 0;
        let mut gates: usize = 0;
        let mut bad: Vec<String> = Vec::new();
        for g in ed.gates.values().filter(|g| g.by_enemies() && g.can_be_swapped && g.opens.is_some()) {
            let o: &ed::Opens = g.opens.as_ref().unwrap();
            let t: Term = Term { gate: g.id.clone(), term: "can_kill_wolfos".to_string(), locations: o.locations.clone(), exits: o.exits.iter().chain(o.entries.iter()).map(|x| way(x, &g.id).unwrap()).collect(), age: gate_age(ed, g) };
            let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            match apply(&mut s.regions, std::slice::from_ref(&t)) {
                Ok(n) => {
                    assert_eq!(n, t.locations.len() + t.exits.len(), "{}", g.id);
                    spots += n;
                    gates += 1;
                    crate::slice::logic::world_from(s).unwrap_or_else(|e| panic!("{}: {e}", g.id));
                }
                Err(e) => bad.push(format!("{}: {e}", g.id)),
            }
        }
        println!("{gates} traced gates, {spots} logic spots found once, {} gates with a name not found exactly once: {bad:#?}", bad.len());
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(gates >= 40 && spots >= 40, "{gates} {spots}");
    }

    #[test]
    fn a_guarded_chest_needs_what_kills_the_new_kind() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open")];
        let chest: &str = "Jabu Jabus Belly Boomerang Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        let stalfos: crate::world::World = forced(&d, open, JABU, "Enemy_Stalfos").unwrap();
        let redead: crate::world::World = forced(&d, open, JABU, "Enemy_ReDead").unwrap();
        let unarmed: &[&str] = &["Kokiri Sword", "Dins Fire", "Song of Time"];
        assert!(reach(&plain, unarmed), "the unchanged room needs none of these");
        assert!(!reach(&stalfos, unarmed), "a Stalfos in the room needs the sword");
        assert!(reach(&stalfos, &["Dins Fire", "Song of Time"]), "the sword is enough");
        assert!(!reach(&redead, unarmed), "sticks no longer count for ReDead");
        assert!(reach(&redead, &["Dins Fire", "Song of Time"]), "the sword is enough for ReDead");
        let none: Vec<Term> = terms(&[], ed::data().unwrap()).unwrap();
        assert!(none.is_empty(), "no pick, no term");
    }

    #[test]
    fn a_kind_the_sword_does_not_kill_makes_the_logic_ask_a_child_for_what_does() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open"), ("open_door_of_time", "open")];
        let chest: &str = "Jabu Jabus Belly Boomerang Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        assert!(reach(&plain, &["Bomb Bag"]), "the unchanged world reaches the chest without bombs");
        let beamos: crate::world::World = forced(&d, open, JABU, "Enemy_Beamos").unwrap();
        assert!(!reach(&beamos, &["Bomb Bag"]), "the Kokiri Sword alone does not beat it as a child");
        assert!(reach(&beamos, &["Kokiri Sword"]), "bombs are enough");
        let freezard: crate::world::World = forced(&d, open, JABU, "Enemy_Freezard_Fixed").unwrap();
        assert!(reach(&freezard, &["Dins Fire", "Song of Time"]));
    }

    #[test]
    fn bug_a_stalfos_before_the_early_torches_is_not_expected_of_a_child_with_nothing_that_kills_it() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open"), ("open_door_of_time", "open")];
        let chest: &str = "Spirit Temple Child Early Torches Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool {
            let have: Vec<crate::logic_items::ItemId> = ["Ocarina", "Requiem of Spirit", "Boomerang", "Deku Stick Drop"].iter().map(|n| w.item(n).unwrap()).collect();
            crate::search::explore(w, &vanilla_without(w, &d, gone), &have).loc_access(w.loc(chest).unwrap())
        };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        let stalfos: crate::world::World = forced(&d, open, SPIRIT, "Enemy_Stalfos").unwrap();
        let unarmed: &[&str] = &["Kokiri Sword", "Dins Fire"];
        assert!(reach(&plain, unarmed), "the unchanged room needs neither");
        assert!(!reach(&stalfos, unarmed), "a Stalfos in the room needs the sword or Din's Fire");
        assert!(reach(&stalfos, &["Dins Fire"]), "the sword is enough");
    }

    #[test]
    fn a_beamos_in_the_first_ice_cavern_room_makes_the_rest_of_the_cavern_ask_an_adult_for_explosives() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let open: &[(&str, &str)] = &[("open_forest", "open"), ("open_door_of_time", "open")];
        let chest: &str = "Ice Cavern Iron Boots Chest";
        let reach = |w: &crate::world::World, gone: &[&str]| -> bool { crate::search::explore(w, &vanilla_without(w, &d, gone), &[]).loc_access(w.loc(chest).unwrap()) };
        let plain: crate::world::World = crate::slice::logic::world_with(&d, open).unwrap();
        let beamos: crate::world::World = forced(&d, open, ICE, "Enemy_Beamos").unwrap();
        let stalfos: crate::world::World = forced(&d, open, ICE, "Enemy_Stalfos").unwrap();
        assert!(reach(&plain, &["Bomb Bag"]), "with the Door of Time open the unchanged cavern needs no bombs");
        assert!(reach(&stalfos, &["Bomb Bag"]), "an adult beats a Stalfos with the Master Sword");
        assert!(!reach(&beamos, &["Bomb Bag"]), "a Beamos needs explosives even as an adult");
        assert!(reach(&beamos, &[]));
    }

    #[test]
    fn a_gated_way_in_keeps_the_player_out_of_a_room_that_locks() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
        let before: String = format!("{:?}", s.regions);
        let t: Vec<Term> = patch_plan(&mut s, &all_to(FIRE, "Enemy_Wolfos"), ed::data().unwrap()).unwrap();
        assert_eq!(t.len(), 1);
        let after: String = format!("{:?}", s.regions);
        assert_eq!(after.matches("(can_kill_wolfos)").count(), t[0].locations.len() + t[0].exits.len(), "every chest and the way in");
        assert!(!before.contains("(can_kill_wolfos)"));
        let lower: &Json = s.regions.iter().filter_map(|f| f.as_arr()).flatten().find(|r| r.get("region_name").and_then(|x| x.as_str()) == Some("Fire Temple Lower")).unwrap();
        assert!(lower.get("exits").unwrap().get("Fire Temple Lower Locked Door").unwrap().as_str().unwrap().ends_with("and (can_kill_wolfos)"));
    }

    #[test]
    fn twenty_seeds_put_each_changed_rooms_kill_term_on_every_spot_it_guards() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let mut rooms: usize = 0;
        for i in 0..20 {
            let seed: String = format!("terms{i}");
            let picks: Vec<Pk> = plan::plan_with(&seed, Mx::PureRandom, ed, &[], false, None).unwrap();
            let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
            let ts: Vec<Term> = patch_plan(&mut s, &picks, ed).unwrap();
            let regions: Vec<&Json> = s.regions.iter().filter_map(|f| f.as_arr()).flatten().collect();
            let rule = |part: &[&str], from: Option<&str>, name: &str| -> String {
                regions.iter().filter(|r| from.is_none_or(|x| r.get("region_name").and_then(|v| v.as_str()) == Some(x))).filter_map(|r| part.iter().find_map(|p| r.get(p).and_then(|m| m.get(name)))).next().and_then(|v| v.as_str()).unwrap_or("").to_string()
            };
            for t in &ts {
                rooms += 1;
                for l in &t.locations {
                    assert!(rule(SPOTS, None, l).contains(&format!("({})", t.term)), "{} {l}", t.gate);
                }
                for (a, b) in &t.exits {
                    assert!(rule(&[EXITS], Some(a), b).contains(&format!("({})", t.term)), "{} {a} -> {b}", t.gate);
                }
            }
            crate::slice::logic::world_from(s).unwrap();
        }
        println!("20 seeds: {rooms} changed rooms checked");
        assert!(rooms >= 20);
    }

    #[test]
    fn kill_rules_come_only_with_the_randomizer_or_plando() {
        use crate::settings::{Settings as St, Value as V};
        use crate::slice::generate::world_for;
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let off: crate::slice::support::Plan = crate::slice::support::plan(&St::default()).unwrap();
        assert!(!off.logic().contains(&KILLS[0]));
        let mut on: St = St::default();
        on.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&on).unwrap();
        assert!(p.logic().contains(&KILLS[0]));
        let plain: String = format!("{:?}", crate::slice::logic::world_with(&d, &off.logic()).unwrap().locs);
        let (w0, n0): (crate::world::World, Vec<Pk>) = world_for(&d, &off, None, "kill-1", &[]).unwrap();
        assert!(n0.is_empty() && format!("{:?}", w0.locs) == plain, "the option off builds the plain world");
        let (mut differ, mut picked): (usize, usize) = (0, 0);
        for i in 1..=10 {
            let seed: String = format!("kill-{i}");
            let (w, ps): (crate::world::World, Vec<Pk>) = world_for(&d, &p, None, &seed, &[]).unwrap();
            let t: bool = !terms(&ps, ed).unwrap().is_empty();
            let mut base: crate::world::World = crate::slice::logic::world_with(&d, &p.logic()).unwrap();
            crate::slice::starts::add(&d, &p, &mut base, &seed).unwrap();
            let mut got: crate::world::World = w;
            crate::slice::starts::add(&d, &p, &mut got, &seed).unwrap();
            assert_eq!(format!("{:?}", got.locs) != format!("{:?}", base.locs), t, "{seed}: the world differs from the plain one exactly when the plan carries a term");
            differ += usize::from(t);
            picked += usize::from(!ps.is_empty());
        }
        println!("10 random seeds: {picked} with picks, {differ} with a kill term");
        assert!(picked == 10 && differ > 0);
        let g: &ed::Gate = ed.gates.values().find(|g| g.by_enemies() && g.can_be_swapped && g.opens.as_ref().is_some_and(|o| !o.locations.is_empty())).unwrap();
        let w: &ed::Placement = g.watches.iter().filter_map(|w| ed.placement(&w.placement)).find(|p| p.source == Sr::Vanilla && p.kind != "Enemy_Wolfos").unwrap();
        let e: crate::enemy_rando::swap_plando::Entry = crate::enemy_rando::swap_plando::Entry { map: Some(w.map.clone()), hash: w.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
        let (_, ps): (crate::world::World, Vec<Pk>) = world_for(&d, &off, None, "kill-1", std::slice::from_ref(&e)).unwrap();
        assert!(!ps.is_empty() && !terms(&ps, ed).unwrap().is_empty(), "a plando entry in a gate room adds its rule with the option off");
    }

    #[test]
    fn the_logic_and_the_written_maps_agree_on_three_seeds() {
        use crate::byml::Byml as By;
        use crate::enemy_rando::write::{write as wr, Written as Wn, BANC};
        use crate::difficulty::extras::{gyaml as gy, EXT};
        use crate::placement::hash_of as hof;
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return;
        };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(std::path::Path::new(&root)).unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        for i in 0..3 {
            let seed: String = format!("census-{i}");
            let picks: Vec<Pk> = plan::plan_with(&seed, Mx::PureRandom, ed, &[], false, None).unwrap();
            let ts: Vec<Term> = terms(&picks, ed).unwrap();
            let w: Wn = wr(&mut rf, &none, &picks).unwrap();
            let mut seen: Map<(String, u64), Vec<String>> = Map::new();
            for o in w.outs.iter().filter(|o| o.path.ends_with(EXT) && o.path.starts_with(BANC)) {
                let map: String = o.path.split('/').nth(1).unwrap_or("").to_string();
                let y: By = By::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
                for a in y.root.get("Actors").and_then(|l| l.as_arr()).unwrap_or(&[]) {
                    if let Some(h) = hof(a) {
                        seen.entry((map.clone(), h)).or_default().push(gy(a).to_string());
                    }
                }
            }
            let mut checked: usize = 0;
            for t in &ts {
                let g: &ed::Gate = ed.gate(&t.gate).unwrap();
                let mut hs: Set<String> = Set::new();
                for wt in watched(ed, g) {
                    let Some(p) = ed.placement(&wt) else {
                        continue;
                    };
                    let Some(h) = p.hash else {
                        continue;
                    };
                    let kind: String = match seen.get(&(p.map.clone(), h)) {
                        Some(v) if v.len() == 1 => v[0].clone(),
                        Some(v) => v.iter().find(|k| picks.iter().any(|x| x.id == p.id && &x.to == *k)).cloned().unwrap_or_else(|| p.kind.clone()),
                        None => p.kind.clone(),
                    };
                    if p.source != Sr::Vanilla || p.scope != Sc::Enemy {
                        continue;
                    }
                    if let Some(c) = ed.kind(&kind).and_then(|k| k.can_kill.clone()) {
                        hs.insert(c);
                    }
                    checked += 1;
                }
                assert_eq!(hs.into_iter().collect::<Vec<String>>().join(" and "), t.term, "{seed} {}: the logic asks for a kind the written map does not hold", t.gate);
            }
            for p in &picks {
                let got: Option<&Vec<String>> = seen.get(&(p.map.clone(), p.hash));
                assert!(got.is_some_and(|v| v.contains(&p.to)), "{seed} {}: the written map lacks {}", p.id, p.to);
            }
            println!("{seed}: {} picks, {} gate terms, {checked} watched enemies read back from the written maps", picks.len(), ts.len());
            assert!(!ts.is_empty() && checked > 0);
        }
    }

    const SEEDS: usize = 10;

    fn preset_run(k: usize) {
        use crate::slice::generate::{generate_data, GenOpts, Generated};
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let all: Vec<crate::settings::presets::Preset> = crate::settings::presets::builtin().unwrap();
        assert_eq!(all.len(), 10, "add a part for the new built-in preset");
        let p: &crate::settings::presets::Preset = &all[k];
        let base: crate::settings::Settings = p.apply(&crate::settings::Settings::default()).unwrap();
        let mut with: crate::settings::Settings = base.clone();
        with.set(crate::difficulty::RANDOMIZER, crate::settings::Value::s("random")).unwrap();
        let mut without: crate::settings::Settings = base.clone();
        without.set(crate::difficulty::RANDOMIZER, crate::settings::Value::s("off")).unwrap();
        let plan_s: crate::slice::support::Plan = crate::slice::support::plan(&with).unwrap();
        let (mut differ, mut checked, mut rooms, mut moved, mut lost): (usize, usize, usize, usize, usize) = (0, 0, 0, 0, 0);
        for i in 0..SEEDS {
            let seed: String = format!("gate-{i}");
            let told: GenOpts = GenOpts { spoiler: true, ..GenOpts::default() };
            let g: Generated = generate_data(&d, &with, &seed, &told).unwrap_or_else(|e| panic!("{} {seed}: {e}", p.id));
            assert!(!g.spheres.is_empty(), "{} {seed}: no playthrough", p.id);
            let picks: Vec<Pk> = crate::difficulty::picks(&plan_s.difficulty, &seed, &[]).unwrap();
            if !plan_s.difficulty.minibosses_anywhere {
                assert!(
                    picks.iter().all(|x| ed.kind(&x.from).is_some_and(|fk| fk.kind_type == ed::KindType::Miniboss) || ed.kind(&x.to).is_some_and(|tk| tk.kind_type != ed::KindType::Miniboss)),
                    "{} {seed} put a miniboss at an ordinary spot despite minibosses_anywhere=false",
                    p.id
                );
            }
            assert_ne!(picks, crate::enemy_rando::plan::plan(&seed, Mx::Easy, ed, &[]).unwrap(), "{} {seed}: Easy and PureRandom picks collided", p.id);
            rooms += terms(&picks, ed).unwrap().len();
            let won = |patched: bool| -> bool {
                let own: Option<crate::slice::data::Data> = crate::slice::generate::seed_data(&d, &plan_s, None).unwrap();
                let dd: &crate::slice::data::Data = own.as_ref().unwrap_or(&d);
                let mut s: Spec = crate::slice::logic::world_spec(dd, &plan_s.logic(), None, &crate::wallet_prices::priced(dd, &plan_s, &seed)).unwrap();
                if patched {
                    patch_plan(&mut s, &picks, ed).unwrap();
                }
                let mut w: crate::world::World = crate::slice::logic::world_from(s).unwrap();
                crate::slice::starts::add(dd, &plan_s, &mut w, &seed).unwrap();
                let mut pl: crate::world::Placement = crate::slice::fill::vanilla_place(&w, dd).unwrap();
                for (loc, item) in &g.seed_file.placements {
                    pl.put(w.loc(loc).unwrap(), w.item(item).unwrap());
                }
                crate::search::explore(&w, &pl, &[]).won()
            };
            moved += !g.seed_file.entrances.is_empty() as usize;
            if g.seed_file.entrances.is_empty() && !plan_s.shops.on() {
                if won(false) {
                    assert!(won(true), "{} {seed} is beatable in the plain world but not under the kill rules", p.id);
                    checked += 1;
                } else {
                    lost += 1;
                }
            }
            let off: Generated = generate_data(&d, &without, &seed, &told).unwrap_or_else(|e| panic!("{} {seed} with the option off: {e}", p.id));
            differ += (off.seed_file.placements != g.seed_file.placements) as usize;
            assert_ne!(off.seed_file.settings_string, g.seed_file.settings_string);
        }
        assert_eq!(lost, 0, "{}: seeds the generator wins but the replay does not", p.id);
        assert!(checked > 0 || plan_s.shops.on() || moved == SEEDS, "{}: no seed was replayed", p.id);
        println!("{}: {SEEDS} seeds generated with Pure random, {checked} also replayed in a rebuilt world ({moved} skipped for entrances, {lost} not won in the plain world, shops on {}), {rooms} changed rooms, {differ} of {SEEDS} seeds place items differently from the option off", p.id, plan_s.shops.on());
    }

    parts!(preset_run, preset_0_is_beatable_with_the_logic_option = 0, preset_1_is_beatable_with_the_logic_option = 1, preset_2_is_beatable_with_the_logic_option = 2, preset_3_is_beatable_with_the_logic_option = 3, preset_4_is_beatable_with_the_logic_option = 4, preset_5_is_beatable_with_the_logic_option = 5, preset_6_is_beatable_with_the_logic_option = 6, preset_7_is_beatable_with_the_logic_option = 7, preset_8_is_beatable_with_the_logic_option = 8, preset_9_is_beatable_with_the_logic_option = 9);

    #[test]
    fn a_name_that_is_missing_or_double_is_refused() {
        let term = |l: &str, e: (&str, &str)| -> Term { Term { gate: "g".to_string(), term: "kill_wolfos".to_string(), locations: vec![l.to_string()], exits: vec![(e.0.to_string(), e.1.to_string())], age: Ag::Both } };
        assert!(apply(&mut files(), &[term("Nowhere", ("A", "B"))]).is_err());
        assert!(apply(&mut files(), &[term("Chest", ("B", "A"))]).is_err());
        let mut twice: Vec<Json> = files();
        twice.extend(files());
        assert!(apply(&mut twice, &[term("Chest", ("A", "B"))]).is_err());
        assert!(apply(&mut files(), &[]).unwrap() == 0);
    }

    const SOULS_ON: [(&str, &str); 4] = [("open_forest", "open"), ("open_door_of_time", "open"), (crate::enemy_souls::LOGIC, "true"), (crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];

    fn soul_item(soul: &str) -> String {
        format!("{} Soul", soul.replace('_', " "))
    }

    fn gate_souls(ed: &ed::Data, rows: &[eb::Row], gate: &str) -> Set<String> {
        let g: &ed::Gate = ed.gate(gate).unwrap();
        watched(ed, g)
            .iter()
            .filter_map(|w| rows.iter().find(|r| &r.id == w))
            .flat_map(|r| r.souls(ed))
            .map(|s| soul_item(&s))
            .collect()
    }

    fn souled_world(d: &crate::slice::data::Data) -> (crate::world::World, Vec<Term>) {
        let mut s: Spec = crate::slice::logic::spec(d, &SOULS_ON).unwrap();
        let t: Vec<Term> = patch_mode_for(&mut s, &[], Some(&[]), ed::data().unwrap(), crate::enemy_souls::Mode::Enemies).unwrap();
        (crate::slice::logic::world_from(s).unwrap(), t)
    }

    fn way_open(w: &crate::world::World, s: &Search, a: &str, b: &str) -> bool {
        let (Some(ra), Some(rb)) = (w.region(a), w.region(b)) else {
            panic!("no region {a} or {b}");
        };
        w.exits.iter().filter(|x| x.from == ra && x.to == rb).any(|x| {
            Age::BOTH.iter().any(|age| {
                let c: Ctx = Ctx { cnt: &s.cnt, age: Some(*age), tod: 0, region: ra, q: Some(s as &dyn Rc) };
                s.region_reached(ra, Some(*age)) && (x.rule.always || (!x.rule.never && eval(&x.rule.node, &c)))
            })
        })
    }

    fn spots_open(w: &crate::world::World, s: &Search, t: &Term) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = t.locations.iter().filter_map(|l| w.loc(l).map(|id| (l.clone(), s.loc_access(id)))).collect();
        out.extend(t.exits.iter().map(|(a, b)| (format!("{a}{ARROW}{b}"), way_open(w, s, a, b))));
        out
    }

    fn all_souls(w: &crate::world::World) -> Vec<crate::logic_items::ItemId> {
        crate::enemy_souls::souls::SOULS.iter().map(|b| w.item(b.item).unwrap()).collect()
    }

    #[test]
    fn souls_off_and_the_randomizer_off_add_no_term() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        assert!(terms_souls(&[], ed, false).unwrap().is_empty());
        let mut s: Spec = crate::slice::logic::spec(&d, &KILLS).unwrap();
        let before: String = format!("{:?}", s.regions);
        assert!(patch_souls(&mut s, &[], ed, false).unwrap().is_empty());
        assert_eq!(format!("{:?}", s.regions), before);
        let off: crate::slice::support::Plan = crate::slice::support::plan(&crate::settings::Settings::default()).unwrap();
        assert!(!off.enemy_souls && !off.difficulty.mix.on());
        let (w, picks): (crate::world::World, Vec<Pk>) = crate::slice::generate::world_for(&d, &off, None, "souls-off", &[]).unwrap();
        assert!(picks.is_empty());
        assert_eq!(format!("{:?}", w.locs), format!("{:?}", crate::slice::logic::world_with(&d, &off.logic()).unwrap().locs));
        let mut on: crate::settings::Settings = crate::settings::Settings::default();
        on.set(crate::enemy_souls::SETTING, crate::settings::Value::Bool(true)).unwrap();
        on.set(crate::qol::NAVI, crate::settings::Value::s("everywhere")).unwrap();
        let p: crate::slice::support::Plan = crate::slice::support::plan(&on).unwrap();
        assert!(p.enemy_souls && !p.difficulty.mix.on());
        let (ws, ps): (crate::world::World, Vec<Pk>) = crate::slice::generate::world_for(&d, &p, None, "souls-on", &[]).unwrap();
        let mut over: Vec<(&str, &str)> = p.logic();
        over.push(KILLS[0]);
        let plain: crate::world::World = crate::slice::logic::world_with(&d, &over).unwrap();
        let n: usize = terms_souls(&[], ed, true).unwrap().len();
        println!("souls on, randomizer off: {} picks, {n} gates termed", ps.len());
        assert!(ps.is_empty() && n > 0);
        assert_ne!(format!("{:?}", ws.locs), format!("{:?}", plain.locs), "the souls-on world carries the gate terms with the randomizer off");
    }

    #[test]
    fn a_gate_that_makes_no_guard_is_termed_on_the_final_kinds_of_the_vanilla_actors_near_its_spot() {
        let ed: &ed::Data = ed::data().unwrap();
        let g: &ed::Gate = ed.gate("extra/gate_06").unwrap();
        assert!(gt::bare("extra/gate/06/0") && !gt::bare("extra/gate/01/0"));
        let near: Vec<String> = watched(ed, g);
        println!("GATE 06 watches {near:?}");
        assert!(!near.is_empty() && near.iter().all(|i| ed.placement(i).is_some_and(|p| p.source == Sr::Vanilla && p.scope == Sc::Enemy)));
        let mut helpers: Vec<(String, String)> = Vec::new();
        for k in ed.placeable() {
            let Some(h) = k.can_kill.clone() else {
                continue;
            };
            if k.id != "Enemy_Moblin" && helpers.iter().all(|x| x.1 != h) && ed.kind("Enemy_Dekubaba").and_then(|b| b.can_kill.as_ref()) != Some(&h) {
                helpers.push((k.id.clone(), h));
            }
        }
        assert!(helpers.len() >= near.len());
        let picks: Vec<Pk> = near.iter().zip(helpers.iter()).map(|(i, h)| Pk { id: i.clone(), map: String::new(), hash: 0, from: ed.placement(i).unwrap().kind.clone(), to: h.0.clone() }).collect();
        let want: Set<String> = helpers.iter().take(near.len()).map(|h| h.1.clone()).collect();
        for souls in [false, true] {
            let t: Vec<Term> = terms_souls(&picks, ed, souls).unwrap();
            let x: &Term = t.iter().find(|x| x.gate == "extra/gate_06").unwrap();
            let named: Set<String> = x.term.split(" and ").map(|s| s.to_string()).collect();
            println!("GATE 06 souls {souls}: {}", x.term);
            assert_eq!(named, want);
        }
        let none: Vec<Term> = terms_souls(&[], ed, false).unwrap();
        assert!(none.iter().all(|x| x.gate != "extra/gate_06"));
    }

    #[test]
    fn souls_on_every_traced_gate_with_a_bound_enemy_is_termed_and_its_spots_need_its_souls() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let rows: Vec<eb::Row> = eb::bound(ed, true, &[], &[]);
        let (w, ts): (crate::world::World, Vec<Term>) = souled_world(&d);
        let want: Vec<&str> = ed.gates.values().filter(|g| g.source != Sr::Extra && traced(g).is_some() && !gate_souls(ed, &rows, &g.id).is_empty()).map(|g| g.id.as_str()).collect();
        let got: Vec<&str> = ts.iter().map(|t| t.gate.as_str()).collect();
        assert_eq!(got, want, "a term for exactly the traced gates with a bound watched placement");
        let off: Vec<Term> = terms_souls(&[], ed, false).unwrap();
        assert!(off.is_empty());
        let place: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let every: Vec<crate::logic_items::ItemId> = all_souls(&w);
        let full: Search = crate::search::explore(&w, &place, &every);
        let pw: crate::world::World = crate::slice::logic::world_from(crate::slice::logic::spec(&d, &SOULS_ON).unwrap()).unwrap();
        let pp: crate::world::Placement = crate::slice::fill::vanilla_place(&pw, &d).unwrap();
        let plain: Search = crate::search::explore(&pw, &pp, &all_souls(&pw));
        let (mut spots, mut shut): (usize, usize) = (0, 0);
        let mut closed: Vec<String> = Vec::new();
        let mut never: Vec<String> = Vec::new();
        for t in &ts {
            let souls: Set<String> = gate_souls(ed, &rows, &t.gate);
            let less: Vec<crate::logic_items::ItemId> = every.iter().copied().filter(|i| !souls.contains(&w.items.names[*i])).collect();
            let without: Search = crate::search::explore(&w, &place, &less);
            let base: Vec<(String, bool)> = spots_open(&pw, &plain, t);
            for (((name, with), (_, wo)), (_, was)) in spots_open(&w, &full, t).into_iter().zip(spots_open(&w, &without, t)).zip(base) {
                spots += 1;
                match (was, with) {
                    (false, _) => never.push(format!("{}: {name}", t.gate)),
                    (true, false) => closed.push(format!("{}: {name}", t.gate)),
                    (true, true) => {}
                }
                assert!(!wo, "{}: {name} is in reach without {souls:?}", t.gate);
                shut += 1;
            }
        }
        println!("souls on, vanilla: {} gates termed of {} traced, {spots} spots, {shut} out of reach without the gate's souls, {} not in reach with every soul, {} never in reach in the unpatched world: {never:#?}", ts.len(), ed.gates.values().filter(|g| traced(g).is_some()).count(), closed.len(), never.len());
        assert!(closed.is_empty(), "{closed:#?}");
        assert!(never.len() <= 1, "{never:#?}");
        assert!(ts.len() >= 40);
    }

    #[test]
    fn souls_on_a_mixed_gate_needs_every_soul_it_watches() {
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        let ed: &ed::Data = ed::data().unwrap();
        let rows: Vec<eb::Row> = eb::bound(ed, true, &[], &[]);
        let (w, ts): (crate::world::World, Vec<Term>) = souled_world(&d);
        let place: crate::world::Placement = crate::slice::fill::vanilla_place(&w, &d).unwrap();
        let every: Vec<crate::logic_items::ItemId> = all_souls(&w);
        let mut mixed: Vec<String> = Vec::new();
        for t in &ts {
            let souls: Set<String> = gate_souls(ed, &rows, &t.gate);
            if souls.len() < 2 {
                continue;
            }
            mixed.push(format!("{}: {souls:?}", t.gate));
            for s in &souls {
                let one: crate::logic_items::ItemId = w.item(s).unwrap();
                let less: Vec<crate::logic_items::ItemId> = every.iter().copied().filter(|i| *i != one).collect();
                let without: Search = crate::search::explore(&w, &place, &less);
                for (name, open) in spots_open(&w, &without, t) {
                    assert!(!open, "{}: {name} is in reach without {s}", t.gate);
                }
            }
        }
        println!("{} mixed gates: {mixed:#?}", mixed.len());
        assert!(mixed.len() >= 7, "{mixed:#?}");
    }

    const LISTED: &[(&str, &str, &str)] = &[
        ("Bottom of the Well Dead Hand Area", "Bottom of the Well Lens of Truth Chest", "BottomOfTheWell/BottomOfTheWell_Level_Room_06_Prefab_9f8c"),
        ("KF Outside Deku Tree", "Deku Baba Nuts", "extra/gate_06"),
        ("Dodongos Cavern Lower Right Side", "Dodongos Cavern Lower Lizalfos Chest", "DodongoCavern/Gimmick_DodongoCavern_MiddleBoss01_2807"),
        ("Dodongos Cavern Upper Lizalfos", "Dodongos Cavern Upper Lizalfos Chest", "DodongoCavern/DodongoCavern_Level_Room_16_Prefab_e9f3"),
        ("Forest Temple Central Area", "Forest Temple First Stalfos Chest", "ForestTemple/ForestTemple_Level_Room_06_Prefab_61dc"),
        ("Forest Temple Outside Upper Ledge", "Forest Temple Floormaster Chest", "ForestTemple/ForestTemple_Level_Room_18_Prefab_d8e6"),
        ("Ganons Castle Forest Trial", "Ganons Castle Forest Trial Chest", "InsideGanonCastle/InsideGanonCastle_Level_Room_02_Prefab_f5b3"),
        ("Ganons Castle Water Trial", "Ganons Castle Water Trial Fairy Pot Drop", "- no gate in the data names it or a way into its room"),
        ("Ganons Castle Water Trial", "Fairy Pot", "- no gate in the data names it or a way into its room"),
        ("Ganons Castle Water Trial", "Blue Fire", "- no gate in the data names it or a way into its room"),
        ("Deku Tree Lobby", "Deku Baba Sticks", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Deku Tree Lobby", "Deku Baba Nuts", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Forest Temple NW Outdoors", "Deku Baba Sticks", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Forest Temple NW Outdoors", "Deku Baba Nuts", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Forest Temple NE Outdoors", "Deku Baba Sticks", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Forest Temple NE Outdoors", "Deku Baba Nuts", "- a Deku Baba event: it asks for Deku Baba Soul itself (soul_rules)"),
        ("Ganons Castle Tower", "Ganons Tower Access", "InsideGanonCastle/InsideGanonCastle_Level_Room_20_Prefab_d2ed"),
        ("Ganons Castle Tower", "Ganons Tower Boss Key Chest", "InsideGanonCastle/InsideGanonCastle_Level_Room_22_Prefab_f5f8"),
        ("Gerudo Training Ground Lobby", "Gerudo Training Ground Beamos Chest", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_07_Prefab_13f4"),
        ("Gerudo Training Ground Heavy Block Room", "Gerudo Training Ground Before Heavy Block Chest", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_03_Prefab_9aa9"),
        ("Gerudo Training Ground Like Like Room", "Gerudo Training Ground Heavy Block Fourth Chest", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_10_Prefab_8aa0"),
        ("Gerudo Training Ground Like Like Room", "Gerudo Training Ground Heavy Block Second Chest", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_10_Prefab_8aa0"),
        ("Gerudo Training Ground Lobby", "Gerudo Training Ground Stalfos Chest", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_01_Prefab_dd8b"),
        ("Hideout 1 Torch Jail", "Hideout 1 Torch Jail Gerudo", "- unbound: the jail's Gerudo guard has no soul"),
        ("Hideout 2 Torches Jail", "Hideout 2 Torches Jail Gerudo", "- unbound: the jail's Gerudo guard has no soul"),
        ("Hideout 3 Torches Jail", "Hideout 3 Torches Jail Gerudo", "- unbound: the jail's Gerudo guard has no soul"),
        ("Hideout 4 Torches Jail", "Hideout 4 Torches Jail Gerudo", "- unbound: the jail's Gerudo guard has no soul"),
        ("Ice Cavern End", "Ice Cavern Iron Boots Chest", "IceCavern/IceCavern_Level_Room_04_Prefab_2b51"),
        ("Ice Cavern End", "Sheik in Ice Cavern", "IceCavern/IceCavern_Level_Room_04_Prefab_2b51"),
        ("Ice Cavern End", "Water Temple Gate Open", "IceCavern/IceCavern_Level_Room_04_Prefab_2b51"),
        ("Shadow Temple First Beamos", "Shadow Temple Compass Chest", "ShadowTemple/ShadowTemple_Level_Room_B2F_B_Prefab_3238"),
        ("Shadow Temple Beginning", "Shadow Temple Hover Boots Chest", "ShadowTemple/ShadowTemple_Level_Room_B1F_D_Prefab_8ce8"),
        ("Shadow Temple Beginning", "Shadow Temple Map Chest", "ShadowTemple/ShadowTemple_Level_Room_B1F_C_Prefab_95d1"),
        ("Graveyard Royal Familys Tomb", "Song from Royal Familys Tomb", "Graveyard_Child/RoyalFamilyTomb_Common_eea8"),
        ("Spirit Temple Beyond Anubis Room", "Spirit Temple Mirror Shield Chest", "SpiritTemple/SpiritTemple_Level_Room_25_Prefab_1804"),
        ("Bottom of the Well", "-> Bottom of the Well Main Area", "- no gate in the data names it or a way into its room"),
        ("Deku Tree Slingshot Room", "-> Deku Tree Compass Room", "- no gate in the data names it or a way into its room"),
        ("Dodongos Cavern Lower Right Side", "-> Dodongos Cavern Torch Room", "DodongoCavern/Gimmick_DodongoCavern_MiddleBoss01_2807"),
        ("Dodongos Cavern Upper Lizalfos", "-> Dodongos Cavern Far Bridge", "DodongoCavern/DodongoCavern_Level_Room_16_Prefab_e9f3"),
        ("Fire Temple Elevator Room", "-> Fire Temple Boulder Maze Lower", "- no gate in the data names it or a way into its room"),
        ("Fire Temple Flame Maze Far Side", "-> Fire Temple Upper", "FireTemple/FireTemple_Level_Room_24_Prefab_44c0"),
        ("Forest Temple Block Push Room", "-> Forest Temple Bow Region", "- no gate in the data names it or a way into its room"),
        ("Forest Temple Lobby", "-> Forest Temple Central Area", "- no gate in the data names it or a way into its room"),
        ("Ganons Castle Tower", "-> Ganons Castle Tower Below Boss", "InsideGanonCastle/InsideGanonCastle_Level_Room_24_Prefab_6066"),
        ("Gerudo Training Ground Lobby", "-> Gerudo Training Ground Boulder Room", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_01_Prefab_dd8b"),
        ("Gerudo Training Ground Lobby", "-> Gerudo Training Ground Lava Room Front", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_07_Prefab_13f4"),
        ("Ice Cavern Beginning", "-> Ice Cavern Spinning Scythe Room", "IceCavern/IceCavern_Level_Room_01_Prefab_38f7"),
        ("Jabu Jabus Belly Depths", "-> Jabu Jabus Belly Past Big Octo", "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_06_Prefab_336b"),
        ("SFM Entryway", "-> Sacred Forest Meadow", "SacredForestMeadow_Child/Gimmick_DefeatEnemy_Open_03_c235"),
        ("Water Temple Falling Platform Room", "-> Water Temple Dark Link Region", "WaterTemple/WaterTemple_Level_Room_22_Prefab_84cd"),
        ("Fire Temple Lower Locked Door", "Fire Temple Boss Key Chest", "FireTemple/FireTemple_Level_Room_15_Prefab_e334"),
        ("Fire Temple Lower Locked Door", "Fire Temple Flare Dancer Chest", "FireTemple/FireTemple_Level_Room_03_Prefab_df07"),
        ("Fire Temple Lower Locked Door", "Fire Temple GS Behind Hammer Boulder Before Flare Dancer BK Chest", "FireTemple/FireTemple_Level_Room_15_Prefab_e334"),
        ("Forest Temple Bow Region", "Forest Temple Bow Chest", "ForestTemple/ForestTemple_Level_Room_06_Prefab_6b8c"),
        ("Jabu Jabus Belly Main", "Jabu Jabus Belly Boomerang Chest", "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_09_Prefab_32ab"),
        ("Jabu Jabus Belly Depths", "Jabu Jabus Belly Compass Chest", "InsideJabuJabuBelly/InsideJabuJabuBelly_Level_Room_12_Prefab_1d03"),
        ("Shadow Temple After Wind", "Shadow Temple After Wind Enemy Chest", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_I_Prefab_ff08"),
        ("Shadow Temple Huge Pit", "Shadow Temple Invisible Blades Invisible Chest", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_D_Prefab_3462"),
        ("Shadow Temple Huge Pit", "Shadow Temple Invisible Blades Visible Chest", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_D_Prefab_3462"),
        ("Shadow Temple Beyond Boat", "Shadow Temple Invisible Floormaster Chest", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_L_Prefab_96ae"),
        ("Dodongos Cavern Torch Room", "-> Dodongos Cavern Lower Right Side", "DodongoCavern/Gimmick_DodongoCavern_MiddleBoss01_2807"),
        ("Forest Temple Straightened Hall", "-> Forest Temple Outside Upper Ledge", "ForestTemple/ForestTemple_Level_Room_18_Prefab_d8e6"),
        ("Gerudo Training Ground Eye Statue Lower", "-> Gerudo Training Ground Hammer Room", "GerudoTrainingGround/GerudoTrainingGround_Level_Room_05_Prefab_0136"),
        ("Shadow Temple After Wind", "-> Shadow Temple Wind Tunnel", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_F_Prefab_6cf3"),
        ("Shadow Temple Wind Tunnel", "-> Shadow Temple After Wind", "ShadowTemple/ShadowTemple_Level_Room_B3FB4F_H_Prefab_2671"),
        ("Child Spirit Temple Beyond Metal Bridges", "Spirit Temple Child Early Torches Silver Rupee Top Right", "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258"),
        ("Child Spirit Temple Beyond Metal Bridges", "Spirit Temple Child Early Torches Silver Rupee Bottom Right", "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258"),
        ("Child Spirit Temple Beyond Metal Bridges", "Spirit Temple Child Early Torches Silver Rupee Bottom Left", "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258"),
        ("Child Spirit Temple Beyond Metal Bridges", "Spirit Temple Child Early Torches Silver Rupee Top Left", "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258"),
        ("Child Spirit Temple Beyond Metal Bridges", "Spirit Temple Child Early Torches Silver Rupee Near Torch", "SpiritTemple/SpiritTemple_Level_Room_02_Prefab_7258"),
    ];

    const MARKS: [&str; 6] = ["child_only(Kokiri_Sword)", "adult_attack", "adult_melee", "armed_melee", "armed_any", "can_child_attack"];
    const NOT_KILLS: [(&str, &str); 2] = [
        ("Hideout Break Room Pot 1", "a pot the guard only watches over"),
        ("GC Sign Correct Cut Chest", "the sword cuts the grotto's puzzle signs, nothing is fought"),
    ];

    fn spots() -> Vec<(String, String, String)> {
        let mut out: Vec<(String, String, String)> = Vec::new();
        for t in crate::slice::world_files::all() {
            let f: Json = crate::logic_json::parse(t).unwrap();
            for r in f.as_arr().unwrap() {
                let reg: &str = r.get("region_name").and_then(|x| x.as_str()).unwrap();
                for part in ["locations", "events", EXITS] {
                    let Some(Json::Obj(rows)) = r.get(part) else {
                        continue;
                    };
                    for (k, v) in rows {
                        let name: String = if part == EXITS { format!("-> {k}") } else { k.clone() };
                        let rule: String = v.as_str().unwrap_or("").split_whitespace().collect::<Vec<&str>>().join(" ");
                        out.push((reg.to_string(), name, rule));
                    }
                }
            }
        }
        out
    }

    fn covers(g: &ed::Gate, reg: &str, name: &str) -> bool {
        let Some(o) = traced(g) else {
            return false;
        };
        let ways: Vec<(String, String)> = o.exits.iter().chain(o.entries.iter()).filter_map(|x| way(x, &g.id).ok()).collect();
        match name.strip_prefix("-> ") {
            Some(to) => ways.iter().any(|(a, b)| (a == reg && b == to) || b == reg),
            None => o.locations.iter().any(|l| l == name) || ways.iter().any(|(_, b)| b == reg),
        }
    }

    fn names(g: &ed::Gate, reg: &str, name: &str) -> bool {
        let Some(o) = traced(g) else {
            return false;
        };
        match name.strip_prefix("-> ") {
            Some(to) => o.exits.iter().chain(o.entries.iter()).any(|x| *x == format!("{reg}{ARROW}{to}")),
            None => o.locations.iter().any(|l| l == name),
        }
    }

    fn listing(ed: &ed::Data) -> (Vec<String>, Vec<String>) {
        let termed: Set<String> = terms_souls(&[], ed, true).unwrap().into_iter().map(|t| t.gate).collect();
        let all: Vec<(String, String, String)> = spots();
        let mut lines: Vec<String> = Vec::new();
        let mut bad: Vec<String> = Vec::new();
        for (reg, name, cover) in LISTED {
            let Some((_, _, rule)) = all.iter().find(|(r, n, _)| r == reg && n == name) else {
                bad.push(format!("{reg} {name}: not in the world files"));
                continue;
            };
            let by: Vec<&str> = ed.gates.values().filter(|g| termed.contains(&g.id) && covers(g, reg, name)).map(|g| g.id.as_str()).collect();
            let class: &str = if rule == "True" { "True" } else { "inline" };
            lines.push(format!("{class:6} | {reg} | {name} | {} | covered by {by:?}", cover));
            if cover.starts_with("- a Deku Baba event") && !(crate::slice::soul_rules::REGIONS.contains(reg) && crate::slice::soul_rules::EVENTS.contains(name)) {
                bad.push(format!("{reg} {name}: soul_rules does not ask Deku Baba Soul there"));
            }
            match cover.strip_prefix("- ") {
                Some(why) if !by.is_empty() => bad.push(format!("{reg} {name}: listed as uncovered ({why}) but {by:?} cover it")),
                Some(_) => {}
                None if !by.contains(cover) => bad.push(format!("{reg} {name}: {cover} does not cover it with a term (covered by {by:?})")),
                None => {}
            }
        }
        let vanilla: Vec<&ed::Gate> = ed.gates.values().filter(|g| !g.id.starts_with("extra/")).collect();
        for (reg, name, rule) in &all {
            let listed: bool = LISTED.iter().any(|(r, n, _)| r == reg && n == name);
            let kill: bool = MARKS.iter().any(|m| rule.contains(m)) && !name.contains(" GS ") && !name.ends_with(" GS") && !name.starts_with("Defeat ") && !NOT_KILLS.iter().any(|(n, _)| n == name);
            let room: bool = rule == "True" && vanilla.iter().any(|g| names(g, reg, name));
            if (kill || room) && !listed {
                bad.push(format!("{reg} {name} ({rule}): names a kill or is a traced kill room written True, and is not listed"));
            }
        }
        (lines, bad)
    }

    #[test]
    fn every_inline_kill_and_true_kill_room_is_listed_with_the_gate_that_covers_it_or_why_none_does() {
        let ed: &ed::Data = ed::data().unwrap();
        let (lines, bad): (Vec<String>, Vec<String>) = listing(ed);
        let inline: usize = lines.iter().filter(|l| l.starts_with("inline")).count();
        let rooms: usize = lines.iter().filter(|l| l.starts_with("True")).count();
        let open: usize = lines.iter().filter(|l| l.ends_with("covered by []")).count();
        println!("LISTING {inline} inline kills, {rooms} kill rooms written True, {open} with no covering gate:\n{}", lines.join("\n"));
        assert!(bad.is_empty(), "{bad:#?}");
        assert!(inline >= 20 && rooms >= 14, "{inline} {rooms}");
        let mut planted: ed::Data = ed.clone();
        let g: &mut ed::Gate = planted.gates.get_mut(JABU).unwrap();
        g.opens = Some(ed::Opens { locations: Vec::new(), exits: Vec::new(), entries: Vec::new() });
        let (_, worse): (Vec<String>, Vec<String>) = listing(&planted);
        println!("planted empty opens on {JABU}: {worse:#?}");
        assert!(worse.iter().any(|b| b.contains("Jabu Jabus Belly Boomerang Chest")), "{worse:#?}");
    }

    const BABA_REGIONS: [(&str, &str); 4] = [("Deku Tree Lobby", "InsideTheDekuTree"), ("Forest Temple NW Outdoors", "ForestTemple"), ("Forest Temple NE Outdoors", "ForestTemple"), ("KF Outside Deku Tree", "KokiriForest")];

    #[test]
    fn the_deku_baba_stick_and_nut_spots_stay_deku_babas_with_the_randomizer_on_and_ask_their_soul() {
        use crate::enemy_rando::swap_mix::MODES;
        let ed: &ed::Data = ed::data().unwrap();
        assert_eq!(BABA_REGIONS.map(|x| x.0), crate::slice::soul_rules::REGIONS);
        let baba = |p: &ed::Placement| -> bool { ed.kind(&p.kind).and_then(|k| k.soul.as_deref()) == Some("Deku_Baba") };
        let mut kept: Vec<&ed::Placement> = Vec::new();
        for map in BABA_REGIONS.iter().map(|x| x.1).collect::<Set<&str>>() {
            let need: usize = BABA_REGIONS.iter().filter(|x| x.1 == map).count();
            let here: Vec<&ed::Placement> = plan::present(ed).map(|x| x.1).filter(|p| p.map == map && baba(p) && !p.can_be_swapped).collect();
            let rooms: Set<(Option<i64>, String)> = here.iter().map(|p| (p.room, format!("{:?}", p.age))).collect();
            println!("{map}: {need} logic regions, {} Deku Babas held out of the swap in {} rooms", here.len(), rooms.len());
            assert!(rooms.len() >= need, "{map}: {need} regions count on its Deku Babas, {} rooms keep one", rooms.len());
            kept.extend(here);
        }
        let ids: Set<&str> = kept.iter().map(|p| p.id.as_str()).collect();
        let (mut seeds, mut moved): (usize, usize) = (0, 0);
        for mix in MODES.iter().copied().filter(|m| m.on()) {
            for i in 0..4 {
                let picks: Vec<Pk> = plan::plan(&format!("baba-{i}"), mix, ed, &[]).unwrap();
                seeds += 1;
                for p in &picks {
                    assert!(!ids.contains(p.id.as_str()), "{mix:?} baba-{i}: the logic's Deku Baba {} became {}", p.id, p.to);
                    moved += usize::from(ed.placement(&p.id).is_some_and(|x| baba(x) && BABA_REGIONS.iter().any(|r| r.1 == x.map)) && ed.kind(&p.to).and_then(|k| k.soul.as_deref()) != Some("Deku_Baba"));
                }
                let rows: Vec<eb::Row> = eb::bound(ed, true, &picks, &[]);
                for id in &ids {
                    let r: &eb::Row = rows.iter().find(|r| r.id == *id).unwrap();
                    assert_eq!(r.verdict, Vd::Bound("Deku_Baba".to_string()), "{id}");
                    assert_eq!(crate::slice::soul_rules::token("Deku_Baba"), crate::slice::soul_rules::BABA);
                }
            }
        }
        let mut plando: Vec<&str> = Vec::new();
        for p in &kept {
            let e: crate::enemy_rando::swap_plando::Entry = crate::enemy_rando::swap_plando::Entry { map: Some(p.map.clone()), hash: p.hash.unwrap(), kind: "Enemy_Wolfos".to_string(), at: None, yaw: None };
            let forced: Res<Vec<Pk>> = plan::plan("baba-plando", Mx::PureRandom, ed, std::slice::from_ref(&e));
            if forced.as_ref().is_ok_and(|v| v.iter().any(|x| x.id == p.id && x.to != p.kind)) {
                plando.push(p.id.as_str());
            }
        }
        println!("{seeds} plans over {} modes: {} held Deku Babas never changed, {moved} other Deku Babas on those maps changed kind, an enemy plando entry still turns {} of {} held Deku Babas into a Wolfos: {plando:?}", MODES.iter().filter(|m| m.on()).count(), ids.len(), plando.len(), kept.len());
    }

    #[test]
    fn souls_on_adult_dungeon_gates_require_a_warp_song_and_child_or_overworld_gates_do_not() {
        let d: &ed::Data = ed::data().unwrap();
        let on: Vec<Term> = terms_souls(&[], d, true).unwrap();
        let off: Vec<Term> = terms_souls(&[], d, false).unwrap();
        assert!(off.iter().all(|t| !t.term.contains("Minuet_of_Forest")));
        let adult_with_warp: usize = on.iter().filter(|t| t.term.contains("Minuet_of_Forest")).count();
        assert!(adult_with_warp > 0);
        for t in &on {
            let g: &ed::Gate = d.gates.get(&t.gate).unwrap();
            let locks_way: bool = g.opens.as_ref().is_some_and(|o| !o.exits.is_empty() || !o.entries.is_empty());
            let want_warp: bool = locks_way && !g.id.starts_with("extra/") && g.id != CHILD_SPIRIT_GATE && ADULT_DUNGEONS.contains(&g.map.as_str());
            assert_eq!(t.term.contains("Minuet_of_Forest"), want_warp, "{}", t.gate);
        }
    }

    #[test]
    fn summary_with_souls_and_no_swaps_credits_enemy_souls() {
        let d: &ed::Data = ed::data().unwrap();
        let terms: Vec<Term> = terms_souls(&[], d, true).unwrap();
        let s: String = summary_with(&[], &terms, true);
        let g: String = summary(&[], &terms);
        assert!(s.starts_with("Enemy souls: "), "{s}");
        assert!(g.starts_with("Enemy gates: "), "{g}");
    }

    #[test]
    fn gate_06_watches_real_babas_when_enemy_gates_on_and_stays_silent_when_off() {
        use crate::settings::{Settings as St, Value as V};
        let ed: &ed::Data = ed::data().unwrap();
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        assert!(ed.placement("extra/gate/06/0").is_none());
        let g6: &ed::Gate = ed.gate("extra/gate_06").unwrap();
        let ids: Vec<&str> = g6.watches.iter().map(|w| w.placement.as_str()).collect();
        assert!(!ids.is_empty() && ids.iter().all(|id| ed.placement(id).is_some_and(|p| p.source == ed::Source::Vanilla && p.kind.starts_with("Enemy_Dekubaba"))));
        let exit_rule = |s: &Spec| -> String {
            s.regions
                .iter()
                .filter_map(|f| f.as_arr())
                .flatten()
                .find(|r| r.get("region_name").and_then(|x| x.as_str()) == Some("Kokiri Forest"))
                .unwrap()
                .get(EXITS)
                .unwrap()
                .get("KF Outside Deku Tree")
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        };
        let mut on: St = St::default();
        on.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        on.set(crate::difficulty::GATES, V::Bool(true)).unwrap();
        on.set("open_forest", V::s("closed")).unwrap();
        let p_on: crate::slice::support::Plan = crate::slice::support::plan(&on).unwrap();
        let active: Vec<u8> = p_on.difficulty.gate_list().into_iter().map(|g| g.id).collect();
        assert!(active.contains(&6));
        let seed: &str = "gate06-test";
        let base: Vec<Pk> = crate::difficulty::picks(&p_on.difficulty, seed, &[]).unwrap();
        let gate: Vec<Pk> = crate::difficulty::gate_picks(&p_on.difficulty, seed, &base).unwrap();
        assert!(!gate.iter().any(|k| k.id == "extra/gate/06/0"));
        let mut all: Vec<Pk> = base.clone();
        for g in gate {
            if !all.iter().any(|x| x.id == g.id) {
                all.push(g);
            }
        }
        let mut want: Set<String> = Set::new();
        for pid in &ids {
            let k: &str = base.iter().find(|x| x.id == *pid).map(|x| x.to.as_str()).unwrap_or_else(|| ed.placement(pid).unwrap().kind.as_str());
            if let Some(h) = ed.kind(k).and_then(|x| x.can_kill.as_ref()) {
                want.insert(h.clone());
            }
        }
        let want_term: String = want.into_iter().collect::<Vec<String>>().join(" and ");
        let mut s_on: Spec = crate::slice::logic::spec(&d, &p_on.logic()).unwrap();
        let ts_on: Vec<Term> = patch_plan_with(&mut s_on, &all, &active, ed).unwrap();
        let t6: &Term = ts_on.iter().find(|t| t.gate == "extra/gate_06").unwrap();
        assert_eq!(t6.exits, vec![("Kokiri Forest".to_string(), "KF Outside Deku Tree".to_string())]);
        assert_eq!(t6.term, want_term);
        assert!(exit_rule(&s_on).ends_with(&format!("and (is_adult or (({want_term})))")), "{}", exit_rule(&s_on));
        crate::slice::logic::world_from(s_on).unwrap();
        let mut van_gates: St = St::default();
        van_gates.set(crate::difficulty::GATES, V::Bool(true)).unwrap();
        van_gates.set("open_forest", V::s("closed")).unwrap();
        let p_vg: crate::slice::support::Plan = crate::slice::support::plan(&van_gates).unwrap();
        let active_vg: Vec<u8> = p_vg.difficulty.gate_list().into_iter().map(|g| g.id).collect();
        assert!(active_vg.contains(&6));
        let vg_picks: Vec<Pk> = crate::difficulty::gate_picks(&p_vg.difficulty, seed, &[]).unwrap();
        let mut over_vg: Vec<(&str, &str)> = p_vg.logic();
        if !over_vg.contains(&KILLS[0]) {
            over_vg.push(KILLS[0]);
        }
        let mut s_vg: Spec = crate::slice::logic::spec(&d, &over_vg).unwrap();
        let ts_vg: Vec<Term> = patch_plan_with(&mut s_vg, &vg_picks, &active_vg, ed).unwrap();
        let t6_vg: &Term = ts_vg.iter().find(|t| t.gate == "extra/gate_06").unwrap();
        assert_eq!(t6_vg.exits, vec![("Kokiri Forest".to_string(), "KF Outside Deku Tree".to_string())]);
        assert_eq!(t6_vg.term, "can_kill_withered_deku_baba");
        assert!(exit_rule(&s_vg).ends_with("and (is_adult or ((can_kill_withered_deku_baba)))"), "{}", exit_rule(&s_vg));
        crate::slice::logic::world_from(s_vg).unwrap();
        let mut off: St = St::default();
        off.set(crate::difficulty::RANDOMIZER, V::s("random")).unwrap();
        off.set("open_forest", V::s("closed")).unwrap();
        let p_off: crate::slice::support::Plan = crate::slice::support::plan(&off).unwrap();
        assert!(p_off.difficulty.gate_list().is_empty());
        let mut s_off: Spec = crate::slice::logic::spec(&d, &p_off.logic()).unwrap();
        let before_off: String = exit_rule(&s_off);
        let ts_off: Vec<Term> = patch_plan_with(&mut s_off, &base, &[], ed).unwrap();
        assert!(!ts_off.iter().any(|t| t.gate == "extra/gate_06"));
        assert_eq!(exit_rule(&s_off), before_off);
        crate::slice::logic::world_from(s_off).unwrap();
    }

    #[test]
    fn feat_crumbling_ganon_escape_gates_require_kill_rules_for_ganon() {
        let ed: &Ed = crate::enemy_rando::data::data().unwrap();
        for (gate_id, spot_id, from_kind) in [
            ("CrumblingGanonCastle/CrumblingGanonCastle_Prefab_235a", "34945c06ddf34f46", "Enemy_Stalfos"),
            ("CrumblingGanonCastle/CrumblingGanonCastle_Prefab_5b8c", "0372b23ba087916e", "Enemy_ReDead"),
        ] {
            let picks: Vec<Pk> = vec![Pk { id: spot_id.to_string(), map: "CrumblingGanonCastle".to_string(), hash: 0, from: from_kind.to_string(), to: "Enemy_Beamos".to_string() }];
            let ts: Vec<Term> = terms(&picks, ed).unwrap();
            let t: &Term = ts.iter().find(|t| t.gate == gate_id).unwrap_or_else(|| panic!("missing term for {gate_id}"));
            assert_eq!(t.locations, vec!["Ganon".to_string()]);
            assert!(t.term.contains("can_kill_beamos"), "{gate_id}: {}", t.term);
        }
    }

    #[test]
    fn bug_shadowed_gate_emits_kill_terms_when_shared_guard_swaps() {
        let ed: &Ed = crate::enemy_rando::data::data().unwrap();
        let g: &Eg = ed.gate("GerudoTrainingGround/GerudoTrainingGround_Level_Room_04_Prefab_5b81").unwrap();
        assert!(!g.can_be_swapped && !g.shadowed_watches.is_empty());
        let guard: &str = g.shadowed_watches[0].placement.as_str();
        let picks: Vec<Pk> = vec![Pk { id: guard.to_string(), map: g.map.clone(), hash: 0, from: "Enemy_Wolfos".to_string(), to: "Enemy_Beamos".to_string() }];
        let ts: Vec<Term> = terms(&picks, ed).unwrap();
        let t: &Term = ts.iter().find(|t| t.gate == g.id).unwrap_or_else(|| panic!("missing term for shadowed gate {}", g.id));
        assert_eq!(t.locations, vec!["Gerudo Training Ground Eye Statue Chest".to_string()]);
        assert!(t.term.contains("can_kill_beamos"), "{}", t.term);
    }

}
