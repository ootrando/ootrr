//! For a seed's placements and an inventory: which placed locations ootrr's own search can reach.
use std::collections::BTreeMap;
use ootrr_core::slice::data::Data;
use ootrr_core::slice::logic::world_with;
use ootrr_core::search::Search;
use ootrr_core::world::Placement;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: String = std::fs::read_to_string(&a[1]).unwrap();
    let j = ootrr_core::json::parse(&seed).unwrap();
    let placed: Vec<String> = j.get("placements").unwrap().as_obj().unwrap().iter().map(|(k, _)| k.clone()).collect();
    let over_s: String = a.get(2).cloned().unwrap_or_default();
    let over: Vec<(&str, &str)> = over_s.split(',').filter(|x| !x.is_empty()).map(|kv| { let (k, v) = kv.split_once('=').unwrap(); (k, v) }).collect();
    let mut d = Data::load().unwrap();
    // shuffled shops: the seed's shelves (price, deal) as the generator's world has them (shops/logic.rs world);
    // otherwise the vanilla shelves (slice/logic.rs world_with, which adds their rules since 1.0.0-nightly.47)
    let shops = j.get("shops").and_then(|x| x.as_obj()).filter(|m| !m.is_empty());
    let mut w = match shops {
        Some(m) => {
            let mut lay = ootrr_core::shops::layout::home().unwrap().clone();
            for pl in lay.places.iter_mut() {
                if let Some(e) = m.iter().find(|(k, _)| *k == pl.loc).map(|(_, v)| v) {
                    if let Some(i) = e.get("item").and_then(|x| x.as_str()) { pl.item = i.to_string(); }
                    if let Some(pr) = e.get("price").and_then(|x| x.as_f64()) { pl.price = pr as i32; }
                    if let Some(dl) = e.get("deal").and_then(|x| x.as_bool()) { pl.deal = dl; }
                    if let Some(po) = e.get("pool").and_then(|x| x.as_str()) { pl.pool = po.to_string(); }
                }
            }
            // the shelves hold the seed's items (shops/logic.rs data_with, as the generator's vanilla placement)
            d = ootrr_core::shops::logic::data_with(&d, &lay).unwrap();
            ootrr_core::shops::logic::world(&d, &over, &lay).unwrap()
        }
        None => world_with(&d, &over).unwrap(),
    };
    // dungeon entrance shuffle: rewire the doors the seed lists
    if let Some(e) = j.get("entrances").and_then(|e| e.as_obj()) {
        let m: std::collections::BTreeMap<String, String> = e.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        // slice/starts.rs: the dungeon doors, then (after nightly .56) the boss doors, which share the map
        if !m.is_empty() { ootrr_core::entr::restore(&mut w, &m).unwrap(); ootrr_core::boss_shuffle::restore(&mut w, &m).unwrap(); }
    }
    // random start locations (nightly .53+, spawn/logic.rs apply): the spawn exits lead to the rolled spots
    if let Some(e) = j.get("spawns").and_then(|e| e.as_obj()) {
        let m: std::collections::BTreeMap<String, String> = e.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
        if let Some(r) = ootrr_core::spawn::Roll::from_map(&m).unwrap() { ootrr_core::spawn::logic::apply(&mut w, &r).unwrap(); }
    }
    let mut p = Placement::new(w.locs.len());
    for l in &w.real { let n = &w.locs[*l].name; if placed.contains(n) { continue; } if let Some(v) = d.vanilla_of(n) { if let Some(i) = w.item(v) { p.put(*l, i); } } }
    let mut s = Search::new(&w);
    for it in a.get(3).map(|x| x.split(',').filter(|x| !x.is_empty()).collect::<Vec<_>>()).unwrap_or_default() {
        let (n, c) = it.split_once('*').unwrap_or((it, "1"));
        s.add(w.item(n).unwrap_or_else(|| panic!("item {n}")), c.parse().unwrap());
    }
    s.settle(&p, true);
    let mut out: BTreeMap<String, bool> = BTreeMap::new();
    for n in &placed { if let Some(l) = w.loc(n) { out.insert(n.clone(), s.loc_access(l)); } }
    for (n, v) in out { if v { println!("{n}"); } }
}
