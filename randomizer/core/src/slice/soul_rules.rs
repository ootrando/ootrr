use crate::error::{Error as E, Res as R};
use crate::logic_json::Json as JS;

pub const CALL: &str = "has_soul(";
pub const BABA: &str = "Deku_Baba_Soul";
pub const POE: &str = "Poe_Soul";
pub const SKULL_KID: &str = "Skull_Kid_Soul";
pub const EVENTS: [&str; 2] = ["Deku Baba Sticks", "Deku Baba Nuts"];
pub const REGIONS: [&str; 4] = ["Deku Tree Lobby", "Forest Temple NW Outdoors", "Forest Temple NE Outdoors", "KF Outside Deku Tree"];
pub const EXTRA_LOCS: [(&str, &str, &str); 2] = [("Market Guard House", "Market 5 Big Poes", POE), ("Lost Woods", "LW Skull Kid", SKULL_KID)];
pub const FLYING_POT: &str = "Flying_Pot";

pub fn token(kind: &str) -> String {
    format!("{kind}_Soul")
}

pub fn text(t: &str, on: bool) -> R<String> {
    if !on {
        return Ok(t.to_string());
    }
    let mut out: String = String::with_capacity(t.len());
    let mut rest: &str = t;
    while let Some(i) = rest.find(CALL) {
        out.push_str(&rest[..i]);
        let tail: &str = &rest[i + CALL.len()..];
        let Some(j) = tail.find(')') else {
            return Err(E::Msg("enemy souls: a has_soul call is not closed".to_string()));
        };
        let arg: &str = tail[..j].trim();
        if arg.is_empty() || !arg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(E::Msg(format!("enemy souls: has_soul({arg}) is not a kind name")));
        }
        out.push_str(&token(arg));
        rest = &tail[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn region_name(fields: &[(String, JS)]) -> &str {
    fields.iter().find(|(k, _)| k == "region_name").and_then(|(_, v)| v.as_str()).unwrap_or("")
}

fn wrap(files: &mut [JS], region: &str, event: &str, soul: &str) -> usize {
    let mut n: usize = 0;
    for f in files.iter_mut() {
        let JS::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            if region_name(fields) != region {
                continue;
            }
            for (k, v) in fields.iter_mut() {
                if k != "locations" && k != "events" {
                    continue;
                }
                let JS::Obj(evs) = v else {
                    continue;
                };
                for (name, rule) in evs.iter_mut() {
                    if name != event {
                        continue;
                    }
                    if let JS::Str(r) = rule {
                        *rule = JS::Str(format!("({}) and {soul}", r.trim()));
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

pub fn apply(files: &mut [JS], on: bool) -> R<usize> {
    if !on {
        return Ok(0);
    }
    let mut done: usize = 0;
    for region in REGIONS {
        for event in EVENTS {
            match wrap(files, region, event, BABA) {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy souls: the logic {event} in {region} was found {n} times instead of once"))),
            }
        }
    }
    for (region, loc, soul) in EXTRA_LOCS {
        match wrap(files, region, loc, soul) {
            1 => done += 1,
            n => return Err(E::Msg(format!("enemy souls: the logic {loc} in {region} was found {n} times instead of once"))),
        }
    }
    Ok(done)
}

fn region_token_of(area: &str) -> Option<String> {
    crate::enemy_souls::souls::region_for_area(area).map(crate::enemy_souls::souls::region_token)
}

fn area_for_region_name(reg: &str) -> Option<&'static str> {
    crate::hints::area::of_text(reg)
        .or_else(|| reg.split(" -> ").next().and_then(crate::hints::area::of_text))
        .or_else(|| {
            if reg.starts_with("KF ") {
                Some("Kokiri Forest")
            } else if reg.starts_with("LW ") {
                Some("the Lost Woods")
            } else if reg.starts_with("SFM ") {
                Some("the Sacred Forest Meadow")
            } else if reg.starts_with("HF ") {
                Some("Hyrule Field")
            } else if reg.starts_with("LH ") {
                Some("Lake Hylia")
            } else if reg.starts_with("GV ") {
                Some("Gerudo Valley")
            } else if reg.starts_with("GF ") || reg.starts_with("Hideout ") {
                Some("the Gerudo Fortress")
            } else if reg.starts_with("HC ") {
                Some("Hyrule Castle")
            } else if reg.starts_with("OGC ") || reg.starts_with("Ganons ") {
                Some("Ganon's Castle")
            } else if reg.starts_with("Kak ") {
                Some("Kakariko Village")
            } else if reg.starts_with("DMT ") {
                Some("Death Mountain Trail")
            } else if reg.starts_with("DMC ") {
                Some("Death Mountain Crater")
            } else if reg.starts_with("GC ") {
                Some("Goron City")
            } else if reg.starts_with("ZR ") {
                Some("Zora's River")
            } else if reg.starts_with("ZD ") {
                Some("Zora's Domain")
            } else if reg.starts_with("ZF ") {
                Some("Zora's Fountain")
            } else if reg.starts_with("LLR ") {
                Some("Lon Lon Ranch")
            } else {
                None
            }
        })
}

pub fn apply_mode(files: &mut [JS], mode: crate::enemy_souls::Mode) -> R<usize> {
    match mode {
        crate::enemy_souls::Mode::Off => Ok(0),
        crate::enemy_souls::Mode::Enemies => apply(files, true),
        crate::enemy_souls::Mode::Regional => apply_regional(files),
    }
}

fn flying_pots() -> R<Vec<(String, String, Vec<u64>)>> {
    let mut ls: Vec<crate::catalog::Loc> = crate::catalog::Catalog::parse(crate::pot_slice::data::CATALOG_JSON)?.locs;
    ls.extend(crate::pot_slice::remake::locs()?);
    Ok(ls
        .into_iter()
        .filter(|l| crate::pot_slice::data::Kind::of(&l.kind) == Some(crate::pot_slice::data::Kind::Flying) && !l.refs.is_empty())
        .map(|l| (l.name, l.folder, l.refs.iter().map(|r| r.hash).collect()))
        .collect())
}

fn each_loc(files: &mut [JS], mut f: impl FnMut(&str, &mut String) -> R<()>) -> R<()> {
    for file in files.iter_mut() {
        let JS::Arr(regions) = file else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            for (k, v) in fields.iter_mut() {
                let (JS::Obj(locs), true) = (v, k == "locations") else {
                    continue;
                };
                for (name, rule) in locs.iter_mut() {
                    if let JS::Str(r) = rule {
                        f(name, r)?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn apply_flying(files: &mut [JS], mode: crate::enemy_souls::Mode) -> R<usize> {
    if !mode.on() {
        return Ok(0);
    }
    let pots: Vec<(String, String, Vec<u64>)> = flying_pots()?;
    let mut seen: Vec<String> = Vec::new();
    each_loc(files, |name, r| {
        let Some((_, map, _)) = pots.iter().find(|p| p.0 == name) else {
            return Ok(());
        };
        if seen.iter().any(|s| s == name) {
            return Err(E::Msg(format!("enemy souls: the flying pot {name} was found twice")));
        }
        let tok: String = flying_token(name, map, mode)?;
        *r = format!("({}) and {tok}", r.trim());
        seen.push(name.to_string());
        Ok(())
    })?;
    Ok(seen.len())
}

fn flying_token(name: &str, map: &str, mode: crate::enemy_souls::Mode) -> R<String> {
    if !mode.regional() {
        return Ok(token(FLYING_POT));
    }
    crate::enemy_souls::souls::region_for_map(map)
        .map(crate::enemy_souls::souls::region_token)
        .ok_or_else(|| E::Msg(format!("enemy souls: the flying pot {name} in {map} has no region soul")))
}

pub fn swapped_flying(files: &mut [JS], picks: &[crate::enemy_rando::plan::Pick], d: &crate::enemy_rando::data::Data, mode: crate::enemy_souls::Mode) -> R<usize> {
    let held: std::collections::HashMap<String, String> = crate::slice::enemy_rules::souled_mode(d, picks, mode);
    let pots: Vec<(String, String, Vec<u64>)> = flying_pots()?;
    let mut n: usize = 0;
    each_loc(files, |name, r| {
        let Some((_, map, hs)) = pots.iter().find(|p| p.0 == name) else {
            return Ok(());
        };
        let Some(p) = picks.iter().find(|p| p.from != p.to && hs.contains(&p.hash)) else {
            return Ok(());
        };
        let kill: &str = d
            .kind(&p.to)
            .and_then(|k| k.can_kill.as_deref())
            .ok_or_else(|| E::Msg(format!("enemy rules: the flying pot {name} became {}, which has no kill helper to ask of the logic", p.to)))?;
        let old: String = format!(" and {}", flying_token(name, map, mode)?);
        let again: bool = r.matches(old.as_str()).count() > 1;
        if again && !mode.regional() {
            return Err(E::Msg(format!("enemy souls: the flying pot {name} has its {FLYING_POT} soul twice")));
        }
        let term: &str = held.get(&p.id).map(String::as_str).filter(|_| !again).unwrap_or(kill);
        *r = match r.rfind(old.as_str()) {
            Some(i) => format!("{} and ({term}){}", &r[..i], &r[i + old.len()..]),
            None => format!("({}) and ({term})", r.trim()),
        };
        n += 1;
        Ok(())
    })?;
    Ok(n)
}

fn needs_regional_kill(r: &str) -> bool {
    r.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|t| t.starts_with("can_kill_") && t != "can_kill_scrub")
}

fn apply_regional(files: &mut [JS]) -> R<usize> {
    let mut done: usize = 0;
    let baba_regions: [(&str, &str); 4] = [
        ("Deku Tree Lobby", "Deku_Tree_Soul"),
        ("Forest Temple NW Outdoors", "Forest_Temple_Soul"),
        ("Forest Temple NE Outdoors", "Forest_Temple_Soul"),
        ("KF Outside Deku Tree", "Kokiri_Forest_Soul"),
    ];
    for (region, soul) in baba_regions {
        for event in EVENTS {
            match wrap(files, region, event, soul) {
                1 => done += 1,
                n => return Err(E::Msg(format!("enemy souls: the logic {event} in {region} was found {n} times instead of once"))),
            }
        }
    }
    let extra_reg: [(&str, &str, &str); 2] = [
        ("Market Guard House", "Market 5 Big Poes", "Hyrule_Field_Soul"),
        ("Lost Woods", "LW Skull Kid", "Lost_Woods_Soul"),
    ];
    for (region, loc, soul) in extra_reg {
        match wrap(files, region, loc, soul) {
            1 => done += 1,
            n => return Err(E::Msg(format!("enemy souls: the logic {loc} in {region} was found {n} times instead of once"))),
        }
    }
    for f in files.iter_mut() {
        let JS::Arr(regions) = f else {
            continue;
        };
        for reg in regions.iter_mut() {
            let JS::Obj(fields) = reg else {
                continue;
            };
            let rname: String = region_name(fields).to_string();
            let reg_soul: Option<String> = area_for_region_name(&rname).and_then(region_token_of);
            for (k, v) in fields.iter_mut() {
                let JS::Obj(entries) = v else {
                    continue;
                };
                if k == "locations" {
                    for (name, rule) in entries.iter_mut() {
                        if let JS::Str(r) = rule
                            && needs_regional_kill(r)
                        {
                            let Some(tok) = reg_soul.as_deref() else {
                                return Err(E::Msg(format!("enemy souls: logic region '{rname}' location '{name}' has a kill rule with no mapped region soul")));
                            };
                            *r = format!("({}) and {tok}", r.trim());
                            done += 1;
                        }
                    }
                } else if k == "events" || k == "exits" {
                    for (name, rule) in entries.iter_mut() {
                        if let JS::Str(r) = rule
                            && needs_regional_kill(r)
                        {
                            let Some(tok) = reg_soul.as_deref() else {
                                return Err(E::Msg(format!("enemy souls: logic region '{rname}' {k} '{name}' has a kill rule with no mapped region soul")));
                            };
                            *r = format!("({}) and {tok}", r.trim());
                            done += 1;
                        }
                    }
                }
            }
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic_items::ItemId as II;
    use crate::rules::{eval as ev, Age as Ag, Ctx as Cx, Rule as Ru};
    use crate::slice::data::Data as D;
    use crate::slice::logic::{spec_with as sw, world_from as wf, world_with as ww};
    use crate::world::{Spec as Sp, World as WO};

    const HELPERS: &str = include_str!("../../../../data/logic/LogicHelpers.json");
    const ON: [(&str, &str); 1] = [(crate::enemy_souls::LOGIC, "true")];
    const KILLS: [(&str, &str); 2] = [(crate::enemy_souls::LOGIC, "true"), (crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)];

    fn files() -> Vec<JS> {
        crate::slice::world_files::all().iter().map(|t| crate::logic_json::parse(t).unwrap()).collect()
    }

    fn dump(w: &WO) -> Vec<String> {
        w.locs.iter().map(|l| format!("{} {:?}", l.name, l.rule.node)).chain(w.exits.iter().map(|x| format!("{} {:?}", x.name, x.rule.node))).collect()
    }

    fn holds(r: &Ru, c: &Cx) -> bool {
        r.always || (!r.never && ev(&r.node, c))
    }

    fn soul_helpers(over: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
        let raw: String = if crate::enemy_rando::kill_gen::wanted(over) {
            crate::enemy_rando::kill_gen::helpers().unwrap()
        } else {
            HELPERS.to_string()
        };
        let JS::Obj(fields) = crate::logic_json::parse(&raw).unwrap() else {
            panic!("helpers are not an object");
        };
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for (k, v) in fields {
            let Some(body) = v.as_str() else {
                continue;
            };
            if !k.starts_with("can_kill_") {
                continue;
            }
            let souls: Vec<String> = body.split(CALL).skip(1).map(|s| format!("{} Soul", s.split(')').next().unwrap().replace('_', " "))).collect();
            if !souls.is_empty() {
                out.push((k, souls));
            }
        }
        out
    }

    fn kill_world<T>(d: &D, over: &[(&str, &str)], hs: &[(String, T)]) -> WO {
        let mut s: Sp = sw(d, over, &[]).unwrap();
        let locs: Vec<String> = hs.iter().map(|(h, _)| format!("\"ZZ test {h}\": \"{h}\"")).collect();
        s.add_regions(&format!("[{{\"region_name\": \"ZZ Soul Test\", \"locations\": {{{}}}}}]", locs.join(","))).unwrap();
        wf(s).unwrap()
    }

    fn passes(w: &WO, name: &str, a: Ag, have: &[u32]) -> bool {
        let l: &crate::world::Loc = &w.locs[w.loc(name).unwrap()];
        let c: Cx = Cx { cnt: have, age: Some(a), tod: 0, region: l.region, q: None };
        holds(&l.rule, &c)
    }

    #[test]
    fn soul_rules_off_leaves_the_logic_world_and_the_helper_texts_identical() {
        let d: D = D::load().unwrap();
        let none: WO = ww(&d, &[]).unwrap();
        let off: WO = ww(&d, &[(crate::enemy_souls::LOGIC, "false")]).unwrap();
        assert_eq!(dump(&none), dump(&off));
        let h: &str = HELPERS;
        assert!(h.contains(CALL));
        assert_eq!(text(h, false).unwrap(), h);
        let mut f: Vec<JS> = files();
        let before: Vec<JS> = f.clone();
        assert_eq!(apply(&mut f, false).unwrap(), 0);
        assert_eq!(f, before);
        let on: WO = ww(&d, &ON).unwrap();
        assert_ne!(dump(&none), dump(&on));
    }

    #[test]
    fn soul_rules_every_can_kill_with_a_soul_fails_without_it_and_passes_with_it_and_a_weapon() {
        let d: D = D::load().unwrap();
        for (over, least) in [(&ON[..], 20usize), (&KILLS[..], 20usize)] {
            let hs: Vec<(String, Vec<String>)> = soul_helpers(over);
            assert!(hs.len() >= least, "{} helpers", hs.len());
            let w: WO = kill_world(&d, over, &hs);
            let all: Vec<II> = d.items.iter().filter(|i| !crate::enemy_souls::is_item(&i.name) && !crate::boss_souls::is_item(&i.name)).filter_map(|i| w.item(&i.name)).collect();
            for (h, souls) in &hs {
                let its: Vec<II> = souls.iter().map(|s| w.item(s).unwrap_or_else(|| panic!("no item {s}"))).collect();
                let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
                for i in &all {
                    cnt[*i] = 3;
                }
                let name: String = format!("ZZ test {h}");
                let mut with: Vec<u32> = cnt.clone();
                for i in &its {
                    with[*i] = 1;
                }
                let ok: bool = [Ag::Child, Ag::Adult].iter().any(|a| passes(&w, &name, *a, &with));
                assert!(ok, "{h} fails with {souls:?} and every weapon");
                for (i, s) in its.iter().zip(souls) {
                    let mut less: Vec<u32> = with.clone();
                    less[*i] = 0;
                    for a in [Ag::Child, Ag::Adult] {
                        assert!(!passes(&w, &name, a, &less), "{h} passes without {s}");
                    }
                }
            }
        }
    }

    #[test]
    fn feat_with_souls_by_enemy_killing_big_octo_needs_the_octorok_soul_and_the_shabom_soul() {
        let d: D = D::load().unwrap();
        let h: String = "can_kill_big_octo".to_string();
        let w: WO = kill_world(&d, &KILLS, &[(h.clone(), ())]);
        let gear: Vec<&str> = vec!["Kokiri Sword", "Boomerang"];
        let opens = |souls: &[&str]| -> bool {
            let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
            for n in gear.iter().chain(souls) {
                cnt[w.item(n).unwrap_or_else(|| panic!("{n}"))] = 1;
            }
            passes(&w, &format!("ZZ test {h}"), Ag::Child, &cnt)
        };
        assert!(opens(&["Octorok Soul", "Shabom Soul"]));
        assert!(!opens(&["Octorok Soul"]) && !opens(&["Shabom Soul"]) && !opens(&[]));
    }

    #[test]
    fn soul_rules_text_turns_each_call_into_its_item_and_refuses_a_broken_one() {
        assert_eq!(text("has_soul(Keese) and (Bombs or has_soul(Octorok))", true).unwrap(), "Keese_Soul and (Bombs or Octorok_Soul)");
        assert!(text("has_soul(Keese", true).is_err());
        assert!(text("has_soul(Kee se)", true).is_err());
        assert!(!text(HELPERS, true).unwrap().contains(CALL));
    }

    #[test]
    fn soul_rules_each_deku_baba_event_is_rewritten_exactly_once() {
        let mut f: Vec<JS> = files();
        let got: usize = apply(&mut f, true).unwrap();
        let a: String = format!("{f:?}");
        assert_eq!(a.matches(BABA).count(), 8);
        assert_eq!(a.matches(POE).count(), 1);
        assert_eq!(a.matches(SKULL_KID).count(), 1);
        assert_eq!(a.matches("Skulltula_Soul").count(), 0);
        assert_eq!(got, 10);
        let d: D = D::load().unwrap();
        let none: WO = ww(&d, &[]).unwrap();
        let on: WO = ww(&d, &ON).unwrap();
        for n in EVENTS.into_iter().chain(["Market 5 Big Poes", "LW Skull Kid"]) {
            let i: usize = none.loc(n).unwrap();
            let j: usize = on.loc(n).unwrap();
            assert_ne!(format!("{:?}", none.locs[i].rule.node), format!("{:?}", on.locs[j].rule.node), "{n}");
        }
    }

    #[test]
    fn soul_rules_a_missing_or_doubled_deku_baba_match_is_an_error() {
        let mut empty: Vec<JS> = Vec::new();
        assert!(apply(&mut empty, true).is_err());
        let mut f: Vec<JS> = files();
        let twin: Vec<JS> = f.clone();
        f.extend(twin);
        assert!(apply(&mut f, true).is_err());
        let mut g: Vec<JS> = files();
        assert_eq!(apply(&mut g, true).unwrap(), 10);
    }

    #[test]
    fn soul_rules_regional_gates_areas_and_skips_exempt_scrubs() {
        let d: D = D::load().unwrap();
        let mut f: Vec<JS> = files();
        let total_kill_rules: usize = f
            .iter()
            .filter_map(|file| match file {
                JS::Arr(regions) => Some(regions.as_slice()),
                _ => None,
            })
            .flatten()
            .filter_map(|reg| match reg {
                JS::Obj(fields) => Some(fields.as_slice()),
                _ => None,
            })
            .flat_map(|fields| fields.iter())
            .filter(|(k, _)| matches!(k.as_str(), "locations" | "events" | "exits"))
            .filter_map(|(_, v)| match v {
                JS::Obj(entries) => Some(entries.as_slice()),
                _ => None,
            })
            .flatten()
            .filter(|(_, rule)| matches!(rule, JS::Str(r) if needs_regional_kill(r)))
            .count();
        let got: usize = apply_mode(&mut f, crate::enemy_souls::Mode::Regional).unwrap();
        assert_eq!(got, 10 + total_kill_rules);
        let reg_on: [(&str, &str); 1] = [(crate::enemy_souls::LOGIC, crate::enemy_souls::MODE_REGIONAL)];
        let none: WO = ww(&d, &[]).unwrap();
        let reg: WO = ww(&d, &reg_on).unwrap();
        for (loc, same) in [
            ("Market 5 Big Poes", false),
            ("LW Skull Kid", false),
            ("DMC Hammer Grotto Chest", false),
            ("Colossus Grotto Beamos Chest", false),
            ("GV Octorok Grotto Chest", true),
            ("HF Storms Grotto Near Kakariko Redead Chest", false),
            ("SFM Wolfos Grotto Chest", false),
            ("KF Storms Grotto Chest", true),
        ] {
            let i: usize = none.loc(loc).unwrap();
            let j: usize = reg.loc(loc).unwrap();
            let eq: bool = format!("{:?}", none.locs[i].rule.node) == format!("{:?}", reg.locs[j].rule.node);
            assert_eq!(eq, same, "{loc}");
        }
        let mut unmapped: Vec<JS> = vec![JS::Arr(vec![JS::Obj(vec![
            ("region_name".to_string(), JS::Str("Mystery Unmapped Room".to_string())),
            ("locations".to_string(), JS::Obj(vec![("Mystery Check".to_string(), JS::Str("can_kill_keese".to_string()))])),
        ])])];
        assert!(apply_mode(&mut unmapped, crate::enemy_souls::Mode::Regional).is_err());
    }

    fn region_of(area: &str) -> String {
        crate::enemy_souls::souls::region_token(crate::enemy_souls::souls::region_for_area(area).unwrap())
    }

    fn gear(w: &WO, d: &D) -> Vec<u32> {
        let mut cnt: Vec<u32> = vec![0; w.items.names.len()];
        for i in d.items.iter().filter(|i| !crate::enemy_souls::is_item(&i.name) && !crate::boss_souls::is_item(&i.name)).filter_map(|i| w.item(&i.name)) {
            cnt[i] = 3;
        }
        cnt
    }

    fn opens(w: &WO, name: &str, cnt: &[u32], souls: &[&str]) -> bool {
        let mut with: Vec<u32> = cnt.to_vec();
        for s in souls {
            with[w.item(s).unwrap_or_else(|| panic!("no item {s}"))] = 1;
        }
        [Ag::Child, Ag::Adult].iter().any(|a| passes(w, name, *a, &with))
    }

    #[test]
    fn feat_mad_scrubs_need_the_mad_scrub_soul_in_both_modes_and_business_scrubs_need_none() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        assert_eq!(ed.kind("Enemy_Scrub_Mad").and_then(|k| k.can_kill.as_deref()), Some("can_kill_mad_scrub"));
        assert_eq!(ed.kind("Enemy_Scrub_Business").and_then(|k| k.can_kill.as_deref()), Some("can_kill_scrub"));
        for over in [&ON[..], &KILLS[..]] {
            let hs: Vec<(String, String)> = ["can_kill_mad_scrub", "can_kill_scrub"].iter().map(|h| (h.to_string(), String::new())).collect();
            let w: WO = kill_world(&d, over, &hs);
            let cnt: Vec<u32> = gear(&w, &d);
            assert!(!opens(&w, "ZZ test can_kill_mad_scrub", &cnt, &[]), "{over:?}");
            assert!(opens(&w, "ZZ test can_kill_mad_scrub", &cnt, &["Mad Scrub Soul"]), "{over:?}");
            assert!(opens(&w, "ZZ test can_kill_scrub", &cnt, &[]), "{over:?}");
        }
        assert!(needs_regional_kill("can_kill_mad_scrub") && !needs_regional_kill("can_kill_scrub"));
        let sfm: String = region_of("Sacred Forest Meadow");
        let guard: Vec<crate::enemy_rando::plan::Pick> = vec![crate::enemy_rando::plan::Pick { id: "extra/gate/01/0".to_string(), map: "SacredForestMeadow".to_string(), hash: 0, from: "Enemy_Scrub_Mad".to_string(), to: "Enemy_Scrub_Mad".to_string() }];
        for (mode, want) in [(crate::enemy_souls::Mode::Enemies, "can_kill_mad_scrub".to_string()), (crate::enemy_souls::Mode::Regional, format!("(can_kill_mad_scrub) and {sfm}"))] {
            let gate: Vec<crate::slice::enemy_rules::Term> = crate::slice::enemy_rules::terms_mode(&guard, ed, mode).unwrap().into_iter().filter(|t| t.gate == "extra/gate_01").collect();
            assert_eq!(gate.len(), 1);
            assert!(gate[0].term.contains(&want), "{mode:?} {}", gate[0].term);
        }
    }

    #[test]
    fn feat_flying_pots_hold_their_item_only_with_the_flying_pot_soul_in_both_modes() {
        let d: D = D::load().unwrap();
        let mut f: Vec<JS> = files();
        let before: Vec<JS> = f.clone();
        assert_eq!(apply_flying(&mut f, crate::enemy_souls::Mode::Off).unwrap(), 0);
        assert_eq!(f, before);
        assert_eq!(apply_flying(&mut f, crate::enemy_souls::Mode::Enemies).unwrap(), 13);
        let mut twin: Vec<JS> = files();
        twin.extend(files());
        assert!(apply_flying(&mut twin, crate::enemy_souls::Mode::Enemies).is_err());
        let remake: (&str, &str) = (crate::pot_slice::remake::KEY, crate::pot_slice::remake::ON);
        let pots: [(&str, &str); 5] = [
            ("Spirit Temple Lobby Flying Pot 1", "Spirit Temple"),
            ("Spirit Temple Big Statue Room Flying Pot 1", "Spirit Temple"),
            ("Shadow Temple After Wind Flying Pot 2", "Shadow Temple"),
            ("Ice Cavern Spinning Scythe Room Flying Pot 1", "Ice Cavern"),
            ("GF Hideout Hole Flying Pot 1", "Gerudo Fortress"),
        ];
        let none: WO = ww(&d, &[remake]).unwrap();
        for mode in ["true", crate::enemy_souls::MODE_REGIONAL] {
            let w: WO = ww(&d, &[(crate::enemy_souls::LOGIC, mode), remake]).unwrap();
            let cnt: Vec<u32> = gear(&w, &d);
            for (pot, area) in pots {
                let soul: &str = if mode == crate::enemy_souls::MODE_REGIONAL { crate::enemy_souls::souls::region_for_area(area).unwrap().item } else { "Flying Pot Soul" };
                assert!(!opens(&w, pot, &cnt, &[]), "{mode} {pot}");
                assert!(opens(&w, pot, &cnt, &[soul]), "{mode} {pot} {soul}");
            }
            for plain in ["Bottom of the Well West Inner Room Flying Pot 1", "Spirit Temple Big Mirror Flying Pot 1", "Ice Cavern Spinning Scythe Flying Pot"] {
                assert_eq!(format!("{:?}", none.locs[none.loc(plain).unwrap()].rule.node), format!("{:?}", w.locs[w.loc(plain).unwrap()].rule.node), "{mode} {plain}");
            }
        }
    }

    #[test]
    fn bug_a_flying_pot_swapped_to_another_enemy_asked_for_the_flying_pot_soul_instead_of_its_new_kinds_soul() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let remake: (&str, &str) = (crate::pot_slice::remake::KEY, crate::pot_slice::remake::ON);
        let pot: &str = "GF Hideout Hole Flying Pot 3";
        let other: &str = "GF Hideout Hole Flying Pot 1";
        let h: u64 = 13384456307225149229;
        let pl: &crate::enemy_rando::data::Placement = ed.placements.iter().find(|p| p.hash == Some(h)).unwrap();
        let picks: Vec<crate::enemy_rando::plan::Pick> = vec![crate::enemy_rando::plan::Pick { id: pl.id.clone(), map: pl.map.clone(), hash: h, from: pl.kind.clone(), to: "Enemy_Dodongo".to_string() }];
        for (mode, on) in [(crate::enemy_souls::Mode::Enemies, "true"), (crate::enemy_souls::Mode::Regional, crate::enemy_souls::MODE_REGIONAL)] {
            let mut s: Sp = sw(&d, &[(crate::enemy_souls::LOGIC, on), remake], &[]).unwrap();
            let before: Vec<JS> = s.regions.clone();
            let n: usize = swapped_flying(&mut s.regions, &picks, ed, mode).unwrap();
            let w: WO = wf(s).unwrap();
            let cnt: Vec<u32> = gear(&w, &d);
            assert_eq!(n, 1);
            if mode.regional() {
                let area: &str = crate::enemy_souls::souls::region_for_area("Gerudo Fortress").unwrap().item;
                assert!(!opens(&w, pot, &cnt, &[]) && opens(&w, pot, &cnt, &[area]), "{mode:?}");
                continue;
            }
            assert!(!opens(&w, pot, &cnt, &["Flying Pot Soul"]), "{mode:?}: the Dodongo holding the item is not there with only the Flying Pot soul");
            assert!(opens(&w, pot, &cnt, &["Dodongo Soul"]), "{mode:?}");
            assert!(!opens(&w, other, &cnt, &["Dodongo Soul"]) && opens(&w, other, &cnt, &["Flying Pot Soul"]), "{mode:?}: an unswapped flying pot keeps its soul");
            let mut same: Vec<JS> = before.clone();
            let keep: Vec<crate::enemy_rando::plan::Pick> = vec![crate::enemy_rando::plan::Pick { to: pl.kind.clone(), ..picks[0].clone() }];
            assert_eq!(swapped_flying(&mut same, &keep, ed, mode).unwrap(), 0);
            assert_eq!(same, before);
        }
        let rule = |f: &mut [JS]| -> String {
            let mut out: String = String::new();
            each_loc(f, |n, r| {
                if n == pot {
                    out = r.clone();
                }
                Ok(())
            })
            .unwrap();
            out
        };
        let dodongo: String = crate::slice::enemy_rules::souled_mode(ed, &picks, crate::enemy_souls::Mode::Enemies)[&pl.id].clone();
        assert!(dodongo.to_lowercase().contains("dodongo"), "{dodongo}");
        let mut open: Vec<JS> = sw(&d, &[(crate::enemy_souls::LOGIC, "true"), remake, (crate::slice::no_logic::LOGIC_KEY, "true")], &[]).unwrap().regions;
        assert_eq!(rule(&mut open), "True");
        assert_eq!(swapped_flying(&mut open, &picks, ed, crate::enemy_souls::Mode::Enemies).unwrap(), 1);
        assert_eq!(rule(&mut open), format!("(True) and ({dodongo})"), "no logic: the swapped pot still asks for its new kind's soul");
        let mut twice: Vec<JS> = sw(&d, &[(crate::enemy_souls::LOGIC, "true"), remake], &[]).unwrap().regions;
        let two: String = format!("({}) and {}", rule(&mut twice), token(FLYING_POT));
        each_loc(&mut twice, |n, r| {
            if n == pot {
                *r = two.clone();
            }
            Ok(())
        })
        .unwrap();
        assert!(swapped_flying(&mut twice, &picks, ed, crate::enemy_souls::Mode::Enemies).is_err(), "a flying pot rule holding its soul twice is refused");
    }

    const POT: &str = "GF Hideout Hole Flying Pot 3";

    fn pot_pick(ed: &crate::enemy_rando::data::Data, to: &str) -> Vec<crate::enemy_rando::plan::Pick> {
        let pl: &crate::enemy_rando::data::Placement = ed.placements.iter().find(|p| p.hash == Some(13384456307225149229)).unwrap();
        vec![crate::enemy_rando::plan::Pick { id: pl.id.clone(), map: pl.map.clone(), hash: 13384456307225149229, from: pl.kind.clone(), to: to.to_string() }]
    }

    fn pot_spec(d: &D, soul: &str) -> Sp {
        let remake: (&str, &str) = (crate::pot_slice::remake::KEY, crate::pot_slice::remake::ON);
        sw(d, &[(crate::enemy_souls::LOGIC, soul), remake, (crate::enemy_rando::kill_gen::KEY, crate::enemy_rando::kill_gen::ON)], &[]).unwrap()
    }

    fn pot_rule(f: &mut [JS]) -> String {
        let mut out: String = String::new();
        each_loc(f, |n, r| {
            if n == POT {
                out = r.clone();
            }
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn bug_a_flying_pot_swapped_with_souls_off_asked_for_no_way_to_kill_its_new_kind() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let mut s: Sp = pot_spec(&d, "false");
        let was: String = pot_rule(&mut s.regions);
        let old: WO = wf(s.clone()).unwrap();
        assert_eq!(swapped_flying(&mut s.regions, &pot_pick(ed, "Enemy_Beamos"), ed, crate::enemy_souls::Mode::Off).unwrap(), 1);
        assert_eq!(pot_rule(&mut s.regions), format!("({}) and (can_kill_beamos)", was.trim()));
        let w: WO = wf(s).unwrap();
        let none: Vec<u32> = vec![0; w.items.names.len()];
        assert!(opens(&old, POT, &none, &[]) && !opens(&w, POT, &none, &[]), "an empty handed Link cannot beat a Beamos");
        assert!(opens(&w, POT, &gear(&w, &d), &[]));
    }

    #[test]
    fn bug_a_flying_pot_swapped_with_regional_souls_asked_for_no_way_to_kill_its_new_kind() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let mode: crate::enemy_souls::Mode = crate::enemy_souls::Mode::Regional;
        let tok: String = region_of("Gerudo Fortress");
        let picks: Vec<crate::enemy_rando::plan::Pick> = pot_pick(ed, "Enemy_Beamos");
        let mut s: Sp = pot_spec(&d, crate::enemy_souls::MODE_REGIONAL);
        let was: String = pot_rule(&mut s.regions);
        let old_tok: String = format!(" and {tok}");
        assert_eq!(was.matches(old_tok.as_str()).count(), 1, "{was}");
        let mut twice: Vec<JS> = s.regions.clone();
        assert_eq!(swapped_flying(&mut s.regions, &picks, ed, mode).unwrap(), 1);
        assert_eq!(pot_rule(&mut s.regions), was.replacen(old_tok.as_str(), &format!(" and ((can_kill_beamos) and {tok})"), 1));
        each_loc(&mut twice, |n, r| {
            if n == POT {
                *r = format!("({r}) and {tok}");
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(swapped_flying(&mut twice, &picks, ed, mode).unwrap(), 1);
        assert_eq!(pot_rule(&mut twice), format!("({was}) and (can_kill_beamos)"), "the region soul is asked for once");
        let w: WO = wf(s).unwrap();
        let none: Vec<u32> = vec![0; w.items.names.len()];
        let area: &str = crate::enemy_souls::souls::region_for_area("Gerudo Fortress").unwrap().item;
        assert!(!opens(&w, POT, &none, &[area]) && !opens(&w, POT, &gear(&w, &d), &[]) && opens(&w, POT, &gear(&w, &d), &[area]));
    }

    #[test]
    fn bug_a_flying_pot_swapped_to_a_kind_no_soul_holds_back_lost_the_way_to_kill_it() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let picks: Vec<crate::enemy_rando::plan::Pick> = pot_pick(ed, "Enemy_Dodongo");
        let mut free: crate::enemy_rando::data::Data = ed.clone();
        free.kinds.get_mut("Enemy_Dodongo").unwrap().soul = None;
        for (mode, on, tok) in [(crate::enemy_souls::Mode::Enemies, "true", token(FLYING_POT)), (crate::enemy_souls::Mode::Regional, crate::enemy_souls::MODE_REGIONAL, region_of("Gerudo Fortress"))] {
            assert!(crate::slice::enemy_rules::souled_mode(ed, &picks, mode).contains_key(&picks[0].id), "{mode:?}: bound");
            assert!(!crate::slice::enemy_rules::souled_mode(&free, &picks, mode).contains_key(&picks[0].id), "{mode:?}: unbound");
            let mut f: Vec<JS> = pot_spec(&d, on).regions;
            let was: String = pot_rule(&mut f);
            let old_tok: String = format!(" and {tok}");
            assert_eq!(was.matches(old_tok.as_str()).count(), 1, "{mode:?} {was}");
            assert_eq!(swapped_flying(&mut f, &picks, &free, mode).unwrap(), 1);
            assert_eq!(pot_rule(&mut f), was.replacen(old_tok.as_str(), " and (can_kill_dodongo)", 1), "{mode:?}");
        }
        let mut f: Vec<JS> = pot_spec(&d, "true").regions;
        let was: String = pot_rule(&mut f);
        let old_tok: String = format!(" and {}", token(FLYING_POT));
        let held: String = crate::slice::enemy_rules::souled_mode(ed, &picks, crate::enemy_souls::Mode::Enemies)[&picks[0].id].clone();
        assert_eq!(swapped_flying(&mut f, &picks, ed, crate::enemy_souls::Mode::Enemies).unwrap(), 1);
        assert_eq!(pot_rule(&mut f), was.replacen(old_tok.as_str(), &format!(" and ({held})"), 1));
    }

    #[test]
    fn bug_a_flying_pot_swapped_to_a_kind_without_a_kill_rule_is_refused_in_every_mode() {
        let d: D = D::load().unwrap();
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let picks: Vec<crate::enemy_rando::plan::Pick> = pot_pick(ed, "Enemy_Dodongo");
        let mut bare: crate::enemy_rando::data::Data = ed.clone();
        bare.kinds.get_mut("Enemy_Dodongo").unwrap().can_kill = None;
        for (mode, on) in [(crate::enemy_souls::Mode::Off, "false"), (crate::enemy_souls::Mode::Enemies, "true"), (crate::enemy_souls::Mode::Regional, crate::enemy_souls::MODE_REGIONAL)] {
            let mut f: Vec<JS> = pot_spec(&d, on).regions;
            let e: String = swapped_flying(&mut f, &picks, &bare, mode).unwrap_err().to_string();
            assert!(e.contains(POT) && e.contains("Enemy_Dodongo") && e.contains("no kill helper"), "{mode:?} {e}");
        }
        for k in ed.placeable() {
            assert!(k.can_kill.is_some(), "{} can stand at a flying pot and has no kill helper", k.id);
        }
    }

    #[test]
    fn feat_the_spirit_boss_key_chest_behind_the_false_door_needs_its_soul_in_both_modes() {
        let ed: &crate::enemy_rando::data::Data = crate::enemy_rando::data::data().unwrap();
        let gate: &str = "SpiritTemple/SpiritTemple_Level_Room_30_Prefab_21e0";
        let term = |m: crate::enemy_souls::Mode| -> Option<(String, Vec<String>)> {
            crate::slice::enemy_rules::terms_mode(&[], ed, m).unwrap().into_iter().find(|t| t.gate == gate).map(|t| (t.term, t.locations))
        };
        assert_eq!(term(crate::enemy_souls::Mode::Off), None);
        let chest: Vec<String> = vec!["Spirit Temple Boss Key Chest".to_string()];
        assert_eq!(term(crate::enemy_souls::Mode::Enemies), Some(("False_Door_Soul".to_string(), chest.clone())));
        assert_eq!(term(crate::enemy_souls::Mode::Regional), Some((region_of("Spirit Temple"), chest)));
    }

    #[test]
    fn soul_rules_leave_the_rule_of_every_gold_skulltula_unchanged_in_both_modes() {
        let d: D = D::load().unwrap();
        let gs: Vec<String> = crate::slice::gold_rules::names(&d);
        assert_eq!(gs.len(), crate::gold_souls::COUNT);
        let texts = |files: &[JS]| -> std::collections::BTreeMap<String, String> {
            let mut out: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
            for f in files {
                let JS::Arr(regions) = f else { continue };
                for reg in regions {
                    let JS::Obj(fields) = reg else { continue };
                    for (k, v) in fields {
                        let (JS::Obj(es), true) = (v, k == "locations") else { continue };
                        for (n, r) in es {
                            if let (JS::Str(r), true) = (r, gs.contains(n)) {
                                out.insert(n.clone(), r.clone());
                            }
                        }
                    }
                }
            }
            out
        };
        let was: std::collections::BTreeMap<String, String> = texts(&files());
        assert_eq!(was.len(), crate::gold_souls::COUNT);
        assert!(was.values().all(|r| !r.contains("can_kill_")));
        for mode in [crate::enemy_souls::Mode::Enemies, crate::enemy_souls::Mode::Regional] {
            let mut f: Vec<JS> = files();
            apply_mode(&mut f, mode).unwrap();
            assert_eq!(texts(&f), was, "{mode:?}");
        }
    }
}
