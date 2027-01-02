use std::collections::HashMap as Map;

use crate::ainb::build::{Spec, QUERY};
use crate::ainb::Ainb;
use crate::byml::{Byml, Node};
use crate::difficulty::ambush::{actor, euler, floats, fresh, link, list, text, vec3};
use crate::difficulty::encounters::{dead_hand_nodes, knight_node, HAND, KNIGHT};
use crate::enemy_rando::data as ed;
use crate::enemy_rando::write::Put as Pt;
use crate::enemy_souls::souls::FLAG_PREFIX as FP;
use crate::error::{Error as E, Res};
use crate::gates::build::*;
use crate::gates::targets::wall::*;
use crate::gerudo_card::{bool_node, multi_node};
use crate::placement::hash_of;
use crate::pot_slice::twin::place::merge_load_group;

pub const REACH: f32 = 8.0;
pub const IGNORE: [&str; 9] = [
    "Enemy_Scrub_Mad_Leaf",
    "Enemy_Scrub_Deku_Leaf",
    "Enemy_Scrub_Business",
    "Enemy_Scrub_Business_Leaf",
    "Enemy_Scrub_ForestStage",
    "Enemy_Scrub_ForestStage_Leaf",
    "Enemy_Scrub_ForestStage_Elder",
    "Enemy_Scrub_ForestStage_Elder_Leaf",
    "Enemy_Skulltula_Gold",
];
pub const ZORA_GUARD: &str = "Enemy_Lizalfos";
pub const WOODS_GUARD: &str = "Enemy_Wolfos";
pub const SKELETON_GUARD: &str = "Enemy_Stalfos";
pub const SCRUB_GUARD: &str = "Enemy_Scrub_Mad";
pub const DODONGO_GUARD: &str = "Enemy_Dodongo";
pub const POE_GUARD: &str = "Enemy_Poe";
pub const LIKELIKE_GUARD: &str = "Enemy_LikeLike";
pub const GIANT: f32 = 2.5;
pub const LEEVER_GUARD: &str = "Enemy_C_Leever";
pub const LEEVER_GIANT: &str = "Enemy_C_LeeverGiant";
pub const KEESE_GUARD: &str = "Enemy_Keese";
pub const DARKLINK_GUARD: &str = crate::custom_enemies::darklink::CLASS;
pub const MARKET_GUARD: &str = HAND;
pub const FIELD_GUARD: &str = KNIGHT;

pub(crate) fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub fn guarding(kind: &str) -> bool {
    kind.starts_with("Enemy_") && !IGNORE.contains(&kind)
}

pub(crate) fn is_guard(a: &Node, spot: [f32; 3]) -> bool {
    guarding(text(a, "Gyaml")) && vec3(a, "Translate").is_some_and(|t| dist(t, spot) < REACH)
}

pub(crate) fn actors(y: &Byml) -> &[Node] {
    y.root.get("Actors").and_then(|a| a.as_arr()).unwrap_or(&[])
}

pub fn near_guards(y: &Byml, spot: [f32; 3]) -> Vec<Node> {
    actors(y).iter().filter(|a| is_guard(a, spot)).cloned().collect()
}

pub fn take(y: &mut Byml, spot: [f32; 3]) -> Res<Vec<Node>> {
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    let found: Vec<Node> = acts.iter().filter(|a| is_guard(a, spot)).cloned().collect();
    let hs: Vec<u64> = found.iter().filter_map(hash_of).collect();
    acts.retain(|a| !hash_of(a).is_some_and(|h| hs.contains(&h)));
    Ok(found)
}

fn take_hashes(y: &mut Byml, hs: &[u64]) -> Res<Vec<Node>> {
    let acts: &mut Vec<Node> = list(y, "Actors")?;
    let found: Vec<Node> = acts.iter().filter(|a| hash_of(a).is_some_and(|h| hs.contains(&h))).cloned().collect();
    let got: Vec<u64> = found.iter().filter_map(hash_of).collect();
    acts.retain(|a| !hash_of(a).is_some_and(|h| got.contains(&h)));
    Ok(found)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Trigger,
    Always,
    Never,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub guards: Vec<Node>,
    pub modes: Vec<Mode>,
    pub add: Vec<Node>,
    pub ring: Vec<Node>,
}

pub fn claimed(y: &Byml, h: u64) -> bool {
    let groups: &[Node] = y.root.get("AiGroups").and_then(|a| a.as_arr()).unwrap_or(&[]);
    groups.iter().any(|grp| grp.get("References").and_then(|r| r.as_arr()).unwrap_or(&[]).iter().any(|r| r.get("Reference") == Some(&Node::U64(h))))
}

pub fn resolve(ys: &Byml, yd: &mut Byml, raws: &[&[u8]], g: &Gate) -> Res<Option<Found>> {
    resolve_with(ys, yd, raws, g, &Map::new())
}

pub fn resolve_with(ys: &Byml, yd: &mut Byml, raws: &[&[u8]], g: &Gate, overrides: &Map<String, String>) -> Res<Option<Found>> {
    let mut guards: Vec<Node> = Vec::new();
    let mut modes: Vec<Mode> = Vec::new();
    let mut add: Vec<Node> = Vec::new();
    let mut ring: Vec<Node> = Vec::new();
    if makes(g) {
        let seed: String = format!("{SEED} gate {} guard", g.id);
        let first_id: String = spot_id(g, 0);
        let first: &str = overrides.get(&first_id).map(|s| s.as_str()).unwrap_or_else(|| spot_kind(g, 0));
        match first {
            HAND if g.more.is_empty() => {
                let (body, hands): (Node, Vec<Node>) = dead_hand_nodes(g.spot, turn(g), raws, &seed);
                add.push(body.clone());
                add.extend(hands.iter().cloned());
                ring = hands;
                guards.push(body);
                modes.push(Mode::Trigger);
            }
            KNIGHT if g.more.is_empty() => {
                let n: Node = knight_node(g.spot, turn(g), raws, &seed);
                add.push(n.clone());
                guards.push(n);
                modes.push(Mode::Trigger);
            }
            _ => {
                let spots: Vec<[f32; 3]> = std::iter::once(g.spot).chain(g.more.iter().copied()).collect();
                for (j, at) in spots.iter().enumerate() {
                    let s: String = if j == 0 { seed.clone() } else { format!("{seed} {j}") };
                    let base_k: &str = spot_kind(g, j);
                    let pid: String = spot_id(g, j);
                    let k: &str = overrides.get(&pid).map(|x| x.as_str()).unwrap_or(base_k);
                    let mut n: Node = if k == HAND {
                        let (body, hands): (Node, Vec<Node>) = dead_hand_nodes(*at, turn_from(g, *at), raws, &s);
                        add.extend(hands.iter().cloned());
                        ring.extend(hands);
                        body
                    } else if k == KNIGHT {
                        knight_node(*at, turn_from(g, *at), raws, &s)
                    } else {
                        let h: u64 = fresh(raws, &s);
                        let up: f32 = ed::data()?.lifted_at(k, &pid, f64::from(at[1])) as f32;
                        actor(k, h, [at[0], up, at[2]], euler(0.0, turn_from(g, *at)))
                    };
                    if j == 0 && g.scale != 1.0 && k == base_k {
                        n.set("Scale", floats([g.scale; 3]));
                    }
                    add.push(n.clone());
                    guards.push(n);
                    modes.push(Mode::Trigger);
                }
                for (j, at) in g.loose.iter().enumerate() {
                    let h: u64 = fresh(raws, &format!("{seed} loose {j}"));
                    add.push(actor(KEESE_GUARD, h, *at, euler(0.0, turn_from(g, *at))));
                }
            }
        }
    }
    if !g.watched_vanilla.is_empty() {
        for n in actors(ys).iter().filter(|a| hash_of(a).is_some_and(|h| g.watched_vanilla.contains(&h))) {
            let owned: bool = hash_of(n).is_some_and(|h| claimed(ys, h));
            modes.push(if owned { Mode::Never } else { Mode::Always });
            guards.push(n.clone());
        }
        let moved: Vec<Node> = take_hashes(yd, &g.watched_vanilla)?;
        add.extend(moved.iter().cloned());
        for n in moved {
            modes.push(Mode::Always);
            guards.push(n);
        }
    } else if !makes(g) {
        for n in near_guards(ys, g.spot) {
            let owned: bool = hash_of(&n).is_some_and(|h| claimed(ys, h));
            modes.push(if owned { Mode::Never } else { Mode::Always });
            guards.push(n);
        }
        let moved: Vec<Node> = take(yd, g.spot)?;
        add.extend(moved.iter().cloned());
        for n in moved {
            modes.push(Mode::Always);
            guards.push(n);
        }
    }
    if guards.is_empty() {
        return Ok(None);
    }
    Ok(Some(Found { guards, modes, add, ring }))
}

pub fn place(y: &mut Byml, raws: &[&[u8]], g: &Gate, found: &Found) -> Res<Plan> {
    place_with(y, raws, g, found, &[])
}

pub fn place_with(y: &mut Byml, raws: &[&[u8]], g: &Gate, found: &Found, soul_flags: &[Option<String>]) -> Res<Plan> {
    let kinds: Vec<String> = found.guards.iter().map(|n| text(n, "Gyaml").to_string()).collect();
    let hand_kinds: Vec<String> = found.ring.iter().map(|n| text(n, "Gyaml").to_string()).collect();
    let mut plan: Plan = names(g, &kinds, &found.modes, &hand_kinds);
    plan.soul_flags = soul_flags.to_vec();
    let ghs: Vec<u64> = found.guards.iter().map(|n| hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))).collect::<Res<Vec<u64>>>()?;
    let hhs: Vec<u64> = found.ring.iter().map(|n| hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))).collect::<Res<Vec<u64>>>()?;
    for n in &found.add {
        let h: u64 = hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))?;
        if list(y, "Actors")?.iter().any(|a| hash_of(a) == Some(h)) {
            return Err(E::Msg(format!("enemy gates: the {} is already in the static map of {}", text(n, "Gyaml"), g.map)));
        }
        list(y, "Actors")?.push(n.clone());
    }
    let spots: Vec<([f32; 3], f32)> = pieces(g);
    let mut refs: Vec<Node> = Vec::new();
    for (j, id) in plan.guards.iter().enumerate() {
        refs.push(link(id, ghs[j]));
    }
    for (j, id) in plan.hands.iter().enumerate() {
        refs.push(link(id, hhs[j]));
    }
    let mut used: Vec<u64> = ghs.clone();
    used.extend(hhs.iter().copied());
    let mut area_hash: u64 = fresh(raws, &format!("{SEED} gate {} area hash", g.id));
    while used.contains(&area_hash) {
        area_hash = area_hash.wrapping_add(1);
    }
    used.push(area_hash);
    let mut area: Node = actor(AREA, area_hash, area_at(g), euler(0.0, area_yaw(g)));
    area.set("Scale", floats(area_size(g)));
    list(y, "Actors")?.push(area);
    refs.push(link(&plan.area, area_hash));
    for (n, (j, id)) in plan.counters.iter().enumerate() {
        let mut h: u64 = fresh(raws, &format!("{SEED} gate {} barrier hash {n}", g.id));
        while used.contains(&h) {
            h = h.wrapping_add(1);
        }
        used.push(h);
        let (at, turned): ([f32; 3], f32) = spots[n % spots.len()];
        let kind: &str = if plan.soul_flags.get(*j).and_then(|f| f.as_deref()).is_some() { SOUL_BARRIER } else { BARRIER };
        let mut c: Node = actor(kind, h, at, euler(0.0, turned));
        let mut l: Node = Node::Map(Vec::new());
        l.set("Dst", Node::U64(ghs[*j]));
        l.set("Gyaml", Node::Str("Reference".to_string()));
        l.set("Name", Node::Str("Reference".to_string()));
        l.set("Src", Node::U64(h));
        c.set("Links", Node::Arr(vec![l]));
        list(y, "Actors")?.push(c);
        refs.push(link(id, h));
    }
    merge_load_group(y, &used);
    let group: u64 = fresh(raws, &format!("{SEED} gate {} group", g.id));
    let mut n: Node = Node::Map(Vec::new());
    n.set("Hash", Node::U64(group));
    n.set("Logic", Node::Str(plan.module.clone()));
    n.set("References", Node::Arr(refs));
    let gs: &mut Vec<Node> = list(y, "AiGroups")?;
    let i: usize = gs.iter().position(|x| hash_of(x).is_some_and(|v| v > group)).unwrap_or(gs.len());
    gs.insert(i, n);
    Ok(plan)
}

pub(crate) fn actor_node(a: &mut Ainb, id: &str, mode: Mode, inside_at: usize, armed: Option<(usize, u16)>, dead: bool, beaten: Option<usize>) -> Res<usize> {
    let n: Vec<u8> = a.pool.add(id).to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let seed: String = format!("{SEED} {id}");
    let mut s: Spec = Spec::node(NODE, &seed).prop(STR, NAME, n);
    s = match mode {
        Mode::Trigger => s.linked(BOOL, CREATE, inside_at, 1),
        Mode::Always => match armed {
            Some((at, plug)) => s.linked(BOOL, CREATE, at, plug as i16),
            None => s.idle(BOOL, CREATE, one),
        },
        Mode::Never => s.idle(BOOL, CREATE, zero.clone()),
    };
    s = match beaten {
        Some(b) if mode == Mode::Trigger => s.linked(BOOL, DELETE, b, 1),
        _ => s.idle(BOOL, DELETE, zero.clone()),
    };
    s = s.idle(BOOL, RESPAWN, zero);
    s = if dead { s.out(BOOL, "Dead") } else { s.spare(BOOL, "Dead") };
    s = s.spare(BOOL, "Logic_Alive");
    s.role = QUERY;
    a.add_node(&s)
}

pub(crate) fn guards_done(a: &mut Ainb, p: &Plan, at: &[usize]) -> Res<Vec<(usize, i16)>> {
    let mut done: Vec<(usize, i16)> = Vec::new();
    for (j, &g_at) in at.iter().enumerate() {
        let fin: (usize, i16) = match p.soul_flags.get(j).and_then(|x| x.as_deref()) {
            Some(sf) => {
                let s_at: usize = bool_node(a, sf, &format!("{SEED} {} soul", p.guards[j]))?;
                let a_at: usize = multi_node(a, SWORD_AND, &format!("{SEED} {} done", p.guards[j]), &[(g_at, 0), (s_at, 0)])?;
                (a_at, 1)
            }
            None => (g_at, 0),
        };
        done.push(fin);
    }
    Ok(done)
}

pub(crate) fn guard_souls(d: &ed::Data, g: &Gate, found: &Found, mode: crate::enemy_souls::Mode, overrides: &Map<String, String>) -> Vec<Option<String>> {
    let gid: String = format!("extra/gate_{:02}", g.id);
    let traced: bool = d.gates.get(&gid).is_some_and(|x| x.by_enemies() && x.opens.as_ref().is_some_and(|o| !(o.locations.is_empty() && o.exits.is_empty() && o.entries.is_empty())));
    if !traced {
        return Vec::new();
    }
    found
        .guards
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let over: Option<&str> = if found.modes.get(i).copied() == Some(Mode::Trigger) { None } else { hash_of(n).and_then(|h| overrides.get(&format!("{h:016x}"))).map(String::as_str) };
            let k: &str = over.unwrap_or_else(|| text(n, "Gyaml"));
            let s: &String = d.kind(k).filter(|x| !x.soul_exempt).and_then(|x| x.soul.as_ref())?;
            if mode.regional() {
                crate::enemy_souls::souls::region_for_map(&g.map).map(|b| b.flag.to_string())
            } else {
                Some(format!("{FP}{s}"))
            }
        })
        .collect()
}

pub(crate) fn puts_of(g: &Gate, found: &Found, file: &str) -> Res<Vec<Pt>> {
    let mut out: Vec<Pt> = Vec::new();
    if !makes(g) {
        return Ok(out);
    }
    let mut slot: usize = 0;
    for (i, n) in found.guards.iter().enumerate() {
        if found.modes.get(i).copied() != Some(Mode::Trigger) {
            continue;
        }
        let h: u64 = hash_of(n).ok_or(E::Format("enemy gates: a guard has no hash"))?;
        let mut hs: Vec<u64> = vec![h];
        if slot == 0 {
            for r in &found.ring {
                hs.push(hash_of(r).ok_or(E::Format("enemy gates: a guard ring actor has no hash"))?);
            }
        }
        out.push(Pt { id: spot_id(g, slot), file: file.to_string(), hashes: hs });
        slot += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pot_slice::twin::place::assert_aigroup_load_groups;

    #[test]
    fn bug_aigroup_load_groups_gate_guards_area_and_barriers_load_as_one() {
        let keys: [&str; 4] = ["Actors", "AiGroups", SHARED[0], SHARED[1]];
        let bare: Byml = Byml { root: Node::Map(keys.iter().map(|k| (k.to_string(), Node::Arr(Vec::new()))).collect()), version: 7, big: false };
        let mine: Vec<&Gate> = table().unwrap().iter().filter(|g| makes(g)).collect();
        assert!(!mine.is_empty());
        for g in mine {
            let mut y: Byml = bare.clone();
            let found: Found = resolve(&bare, &mut bare.clone(), &[], g).unwrap().unwrap();
            let plan: Plan = place(&mut y, &[], g, &found).unwrap();
            println!("gate {}: {} guards, {} hands, {} barriers", g.id, plan.guards.len(), plan.hands.len(), plan.counters.len());
            assert_aigroup_load_groups(&y);
            for k in SHARED {
                let sizes: Vec<usize> = y.root.get(k).unwrap().as_arr().unwrap().iter().map(|l| l.as_arr().unwrap().len()).collect();
                assert_eq!(sizes, vec![plan.guards.len() + plan.hands.len() + 1 + plan.counters.len()], "gate {}: {k}", g.id);
            }
        }
    }
}
