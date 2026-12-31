use crate::ainb::build::{Spec, QUERY};
use crate::ainb::Ainb;
use crate::bfevfl::{Bf, Cont, Entry, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::difficulty::ambush::{actor, floats, fresh, link, list};
use crate::difficulty::gates::{id_for, AREA, AREA_NODE, BOOL, CREATE, DELETE, GRAPH as SOURCE, HIT_NODE, INT, NAME, POINTER, RESPAWN, STR};
use crate::difficulty::saved_flags::{logic_set, presence, register_list};
use crate::dungeon_credit::{action_slot, HOLDER, SET};
use crate::error::{Error, Res};
use crate::murmur::murmur3_32;
use crate::qol::{edit_zs, Have};
use crate::romfs::Romfs;
use crate::staging::Out;

pub const TEST_FLAG: &str = "Ootrr_TestFlag_01";
pub const TALK_FILE: &str = "Event/EventFlow/Npc_Kokiri_002_Child.bfevfl.zs";
pub const TALK_FLOW: &str = "Npc_Kokiri_002_Child";
pub const TALK_ENTRY: &str = "Talk";
pub const EVENT: &str = "OOTRR_SavedFlag_Set";
pub const MAP_FILE: &str = "Banc/Market/Market_Child_Dynamic.bcett.byml.zs";
pub const MARKER: &str = "Obj_MovableBox_A_01";
pub const SET_AT: [f32; 3] = [104.0, 103.9, -38.5];
pub const UNSET_AT: [f32; 3] = [104.0, 103.9, -29.5];
pub const LABEL: &str = "saved flags";
pub const STEP_FLAG: &str = "Ootrr_TestFlag_02";
pub const STEP_MAP: &str = "Banc/Market/Market_Child_Static.bcett.byml.zs";
pub const STEP_AT: [f32; 3] = [92.0, 104.3, -34.0];
pub const STEP_SIZE: [f32; 3] = [1.5, 3.0, 1.5];
pub const STEP_SET_AT: [f32; 3] = [101.0, 103.9, -38.5];
pub const STEP_UNSET_AT: [f32; 3] = [101.0, 103.9, -29.5];
pub const STEP_PREFIX: &str = "Gimmick_OotrrSavedFlag_";
pub const STEP_SEED: &str = "ootrr saved flag step";
const TRUE: u32 = 0x8000_0001;
const NONE: u16 = 0xFFFF;

fn set_true() -> Cont {
    Cont { items: vec![("Index".to_string(), Val::Int(-1)), ("Value".to_string(), Val::Bool(TRUE)), ("GameDataName".to_string(), Val::Str(TEST_FLAG.to_string()))] }
}

pub fn on_talk(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == TALK_FLOW).ok_or(Error::Format("saved flags: the Kokiri boy's flow is missing"))?;
    if f.events.iter().any(|e| e.name == EVENT) {
        return Err(Error::Format("saved flags: the Kokiri boy's flow was already patched"));
    }
    let at: usize = f.entries.iter().position(|e| e.name == TALK_ENTRY).ok_or(Error::Format("saved flags: the Kokiri boy's flow has no Talk entry"))?;
    let (who, act): (u16, u16) = action_slot(f, HOLDER, SET)?;
    let new: usize = f.events.len();
    if new >= NONE as usize {
        return Err(Error::Format("saved flags: too many events in the flow"));
    }
    let e: &mut Entry = &mut f.entries[at];
    f.events.push(Event { name: EVENT.to_string(), kind: Kind::Action { next: e.main, actor: who, act, params: Some(set_true()) } });
    e.main = new as u16;
    let out: Vec<u8> = b.write()?;
    if Bf::parse(&out)? != b {
        return Err(Error::Format("saved flags: the patched flow does not read back"));
    }
    Ok(out)
}

pub fn markers(raw: &[u8]) -> Res<Vec<u8>> {
    markers_for(raw, &[(TEST_FLAG, SET_AT, UNSET_AT), (STEP_FLAG, STEP_SET_AT, STEP_UNSET_AT)])
}

pub fn markers_for(raw: &[u8], flags: &[(&str, [f32; 3], [f32; 3])]) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    let names: Vec<&str> = flags.iter().map(|f| f.0).collect();
    let taken: bool = y.root.get("Actors").and_then(|a| a.as_arr()).ok_or(Error::Format("saved flags: the Market map has no actors"))?.iter().any(|a| matches!(a.get("Presence").and_then(|p| p.get("FlagName")), Some(Node::Str(s)) if names.contains(&s.as_str())));
    if taken {
        return Err(Error::Format("saved flags: the Market map already has the markers"));
    }
    let mut out: Vec<Node> = Vec::new();
    let mut hs: Vec<u64> = Vec::new();
    for (f, set_at, unset_at) in flags {
        for (at, negate) in [(*set_at, false), (*unset_at, true)] {
            let h: u64 = fresh(&[raw], &format!("{LABEL} {f} {negate}"));
            if hs.contains(&h) {
                return Err(Error::Format("saved flags: two markers got the same hash"));
            }
            hs.push(h);
            let mut m: Node = actor(MARKER, h, at, [0.0, 0.0, 0.0]);
            m.set("Presence", presence(f, true, negate));
            out.push(m);
        }
    }
    y.root.get_mut("Actors").and_then(|a| a.as_arr_mut()).ok_or(Error::Format("saved flags: the Market map has no actors"))?.extend(out);
    y.write()
}

pub struct Step {
    pub area: String,
    pub module: String,
    pub graph: String,
}

pub fn step_names() -> Step {
    let area: String = id_for(AREA, &format!("{STEP_SEED} area"), &[]);
    let tag: u32 = murmur3_32(format!("{STEP_SEED} module").as_bytes(), 0) & 0xffff;
    let name: String = format!("{STEP_PREFIX}{tag:04x}");
    Step { area, module: format!("Logic/Module/{STEP_PREFIX}Test/{name}.logic.module.ain"), graph: format!("Logic/{name}.logic.module.ainb") }
}

pub fn step_wire(a: &mut Ainb, area_id: &str, flag_name: &str) -> Res<usize> {
    if (0..a.els.len()).any(|i| a.prop_str(i, NAME) == Some(area_id)) {
        return Err(Error::Msg(format!("{LABEL}: the graph already has a node named {area_id}")));
    }
    let zero: Vec<u8> = 0u32.to_le_bytes().to_vec();
    let one: Vec<u8> = 1u32.to_le_bytes().to_vec();
    let area_name: Vec<u8> = a.pool.add(area_id).to_le_bytes().to_vec();
    let empty: Vec<u8> = a.pool.add("").to_le_bytes().to_vec();
    let player: Vec<u8> = a.pool.add("Player").to_le_bytes().to_vec();
    let seed_a: String = format!("{STEP_SEED} {area_id} node");
    let seed_h: String = format!("{STEP_SEED} {area_id} hit");
    let seed_s: String = format!("{STEP_SEED} {area_id} set");
    let mut area: Spec = Spec::node(AREA_NODE, &seed_a)
        .prop(STR, "AddLayer", empty)
        .prop(STR, NAME, area_name)
        .prop(STR, "Layer", player.clone())
        .idle(BOOL, CREATE, one.clone())
        .idle(BOOL, DELETE, zero.clone())
        .idle(BOOL, RESPAWN, zero.clone())
        .spare(BOOL, "Dead")
        .spare(BOOL, "Logic_Alive")
        .out_ptr("SensorHitInfo", POINTER);
    area.role = QUERY;
    let area_at: usize = a.add_node(&area)?;
    let mut hit: Spec = Spec::node(HIT_NODE, &seed_h)
        .prop(BOOL, "NoEventPause", zero.clone())
        .idle(INT, "ActorNum", one)
        .idle(BOOL, "IsRecordContactActorLink", zero.clone())
        .idle(BOOL, "SendMessage", zero)
        .constant(STR, "ActorName", player)
        .linked_ptr("SensorHitInfoMulti", POINTER, area_at)
        .out(BOOL, "IsHit")
        .spare(BOOL, "IsNotHit")
        .spare_ptr("ContactActorLinkPtr", POINTER);
    hit.role = QUERY;
    let hit_at: usize = a.add_node(&hit)?;
    logic_set(a, flag_name, &seed_s, hit_at, 0)?;
    let bad: Vec<String> = crate::ainb::audit(a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("{LABEL}: the step graph no longer checks out: {}", bad.join(", "))));
    }
    Ok(3)
}

pub fn step_place(raw: &[u8], s: &Step) -> Res<Vec<u8>> {
    let mut y: Byml = Byml::parse(raw)?;
    if y.root.get("AiGroups").and_then(|g| g.as_arr()).is_some_and(|g| g.iter().any(|x| matches!(x.get("Logic"), Some(Node::Str(m)) if *m == s.module))) {
        return Err(Error::Format("saved flags: the Market map already has the step"));
    }
    let h: u64 = fresh(&[raw], &format!("{STEP_SEED} area hash"));
    let mut area: Node = actor(AREA, h, STEP_AT, [0.0, 0.0, 0.0]);
    area.set("Scale", floats(STEP_SIZE));
    list(&mut y, "Actors")?.push(area);
    let mut group: u64 = fresh(&[raw], &format!("{STEP_SEED} group"));
    if group == h {
        group = group.wrapping_add(1);
    }
    let mut n: Node = Node::Map(Vec::new());
    n.set("Hash", Node::U64(group));
    n.set("Logic", Node::Str(s.module.clone()));
    n.set("References", Node::Arr(vec![link(&s.area, h)]));
    let gs: &mut Vec<Node> = list(&mut y, "AiGroups")?;
    let i: usize = gs.iter().position(|x| matches!(x.get("Hash"), Some(Node::U64(v)) if *v > group)).unwrap_or(gs.len());
    gs.insert(i, n);
    y.write()
}

pub fn step_stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let s: Step = step_names();
    let map: Out = edit_zs(rf, have, STEP_MAP, |raw| step_place(raw, &s))?;
    let was: Vec<u8> = match have(SOURCE) {
        Some(b) => b,
        None => rf.read(SOURCE)?,
    };
    let mut a: Ainb = Ainb::parse(&was)?;
    step_wire(&mut a, &s.area, STEP_FLAG)?;
    let g: Vec<u8> = a.write()?;
    Ok(vec![map, Out { path: s.graph, old: 0, new: g.len(), z: g }])
}

pub fn stage(rf: &mut Romfs, have: Have) -> Res<Vec<Out>> {
    let mut out: Vec<Out> = vec![edit_zs(rf, have, LIST, |raw| register_list(raw, &[TEST_FLAG, STEP_FLAG]))?, edit_zs(rf, have, TALK_FILE, on_talk)?, edit_zs(rf, have, MAP_FILE, markers)?];
    out.extend(step_stage(rf, have)?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::difficulty::saved_flags::tests::real;
    use crate::difficulty::saved_flags::{has, hash, DRIVE, LOGIC_NAME, LOGIC_SET};

    #[test]
    fn the_test_flag_hash_is_the_one_the_save_holds() {
        assert_eq!(hash(TEST_FLAG), 0x4634_a4f4);
    }

    #[test]
    fn markers_are_two_boxes_per_flag_one_shown_while_set_and_one_while_unset() {
        let y: Byml = Byml { root: Node::Map(vec![("Actors".to_string(), Node::Arr(vec![actor("Obj_Pot_A_01", 7, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0])]))]), version: 7, big: false };
        let raw: Vec<u8> = y.write().unwrap();
        let out: Byml = Byml::parse(&markers(&raw).unwrap()).unwrap();
        let a: &[Node] = out.root.get("Actors").unwrap().as_arr().unwrap();
        assert_eq!(a.len(), 5);
        assert_eq!(a[0], y.root.get("Actors").unwrap().as_arr().unwrap()[0]);
        let want: [(&str, bool, [f32; 3]); 4] = [(TEST_FLAG, false, SET_AT), (TEST_FLAG, true, UNSET_AT), (STEP_FLAG, false, STEP_SET_AT), (STEP_FLAG, true, STEP_UNSET_AT)];
        let mut hs: Vec<u64> = Vec::new();
        for (m, (f, neg, at)) in a[1..].iter().zip(want) {
            assert_eq!(m.get("Gyaml").and_then(|g| g.as_str()), Some(MARKER));
            assert_eq!(m.get("Presence"), Some(&presence(f, true, neg)));
            assert_eq!(m.get("Translate"), Some(&floats(at)));
            let Some(Node::U64(h)) = m.get("Hash") else { panic!() };
            assert_eq!(m.get("Phive").unwrap().get("Placement").unwrap().get("ID"), Some(&Node::U64(*h)));
            assert!(!hs.contains(h));
            hs.push(*h);
        }
        assert!(markers(&markers(&raw).unwrap()).is_err());
    }

    #[test]
    fn the_step_graph_sets_the_flag_while_link_is_in_the_area() {
        let Some(root) = real() else {
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let mut a: Ainb = Ainb::parse(&rf.read(SOURCE).unwrap()).unwrap();
        let n: usize = a.els.len();
        let st: Step = step_names();
        assert_eq!(step_wire(&mut a, &st.area, STEP_FLAG).unwrap(), 3);
        assert!(step_wire(&mut a, &st.area, STEP_FLAG).is_err());
        let back: Ainb = Ainb::parse(&a.write().unwrap()).unwrap();
        let area: usize = back.find_els(AREA_NODE).into_iter().find(|&i| back.prop_str(i, NAME) == Some(st.area.as_str())).unwrap();
        assert!(area >= n);
        let hit: usize = back.find_els(HIT_NODE).into_iter().filter(|&i| i >= n).next().unwrap();
        let set: usize = back.find_els(LOGIC_SET).into_iter().filter(|&i| i >= n).next().unwrap();
        assert_eq!(back.in_str(set, LOGIC_NAME), Some(STEP_FLAG));
        let x: crate::ainb::Input = back.input(BOOL, back.find_in(set, BOOL, DRIVE).unwrap()).unwrap();
        assert_eq!((x.src, x.plug), (hit as i16, 0));
        assert!(st.graph.starts_with("Logic/") && st.graph.ends_with(".logic.module.ainb"));
        assert!(st.module.ends_with(&format!("{}.logic.module.ain", &st.graph["Logic/".len()..st.graph.len() - ".logic.module.ainb".len()])));
    }

    #[test]
    fn the_temple_gets_one_area_and_one_logic_group_that_names_it_and_nothing_else_changes() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(STEP_MAP).unwrap();
        let orig: Byml = Byml::parse(&raw).unwrap();
        let st: Step = step_names();
        let out: Vec<u8> = step_place(&raw, &st).unwrap();
        let y: Byml = Byml::parse(&out).unwrap();
        let (a, b): (&[Node], &[Node]) = (orig.root.get("Actors").unwrap().as_arr().unwrap(), y.root.get("Actors").unwrap().as_arr().unwrap());
        assert_eq!(b.len(), a.len() + 1);
        assert_eq!(&b[..a.len()], a);
        let area: &Node = &b[a.len()];
        assert_eq!(area.get("Gyaml").and_then(|g| g.as_str()), Some(AREA));
        assert_eq!(area.get("Scale"), Some(&floats(STEP_SIZE)));
        let Some(Node::U64(h)) = area.get("Hash") else { panic!() };
        assert!(!a.iter().any(|x| crate::placement::hash_of(x) == Some(*h)));
        let (ga, gb): (&[Node], &[Node]) = (orig.root.get("AiGroups").unwrap().as_arr().unwrap(), y.root.get("AiGroups").unwrap().as_arr().unwrap());
        assert_eq!(gb.len(), ga.len() + 1);
        let mine: Vec<&Node> = gb.iter().filter(|g| g.get("Logic").and_then(|l| l.as_str()) == Some(st.module.as_str())).collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].get("References"), Some(&Node::Arr(vec![link(&st.area, *h)])));
        let hs: Vec<u64> = gb.iter().filter_map(|g| if let Some(Node::U64(v)) = g.get("Hash") { Some(*v) } else { None }).collect();
        let was: Vec<u64> = ga.iter().filter_map(|g| if let Some(Node::U64(v)) = g.get("Hash") { Some(*v) } else { None }).collect();
        if was.windows(2).all(|w| w[0] <= w[1]) {
            assert!(hs.windows(2).all(|w| w[0] <= w[1]));
        }
        let dynamic: Byml = Byml::parse(&rf.read_zs(MAP_FILE).unwrap()).unwrap();
        let wp: &Node = dynamic.root.get("Actors").unwrap().as_arr().unwrap().iter().find(|x| x.get("Gyaml").and_then(|g| g.as_str()) == Some("Obj_TimeTemple_WarpPoint_A_01")).unwrap();
        let Some(Node::F32(floor)) = wp.get("Translate").and_then(|t| t.as_arr()).map(|t| t[1].clone()) else { panic!() };
        assert!(STEP_AT[1] - STEP_SIZE[1] / 2.0 < floor && STEP_AT[1] + STEP_SIZE[1] / 2.0 > floor + 1.0);
        let Node::Map(ko) = &orig.root else { panic!() };
        for (k, v) in ko {
            if k != "Actors" && k != "AiGroups" {
                assert_eq!(y.root.get(k), Some(v), "{k}");
            }
        }
        assert!(step_place(&out, &st).is_err());
    }

    #[test]
    fn the_talk_flow_sets_the_flag_first_and_then_runs_the_old_talk() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(TALK_FILE).unwrap();
        let old: Bf = Bf::parse(&raw).unwrap();
        let new: Bf = Bf::parse(&on_talk(&raw).unwrap()).unwrap();
        let fo: &Flow = old.flows.iter().find(|f| f.name == TALK_FLOW).unwrap();
        let fnw: &Flow = new.flows.iter().find(|f| f.name == TALK_FLOW).unwrap();
        assert_eq!(fnw.actors, fo.actors);
        assert_eq!(fnw.events.len(), fo.events.len() + 1);
        assert_eq!(&fnw.events[..fo.events.len()], &fo.events[..]);
        let was: &Entry = fo.entries.iter().find(|e| e.name == TALK_ENTRY).unwrap();
        let now: &Entry = fnw.entries.iter().find(|e| e.name == TALK_ENTRY).unwrap();
        assert_eq!(now.main as usize, fo.events.len());
        assert_eq!(now.subs, was.subs);
        let Kind::Action { next, actor, act, params } = &fnw.events[now.main as usize].kind else {
            panic!();
        };
        assert_eq!(*next, was.main);
        assert_eq!(fnw.actors[*actor as usize].name, HOLDER);
        assert_eq!(fnw.actors[*actor as usize].actions[*act as usize], SET);
        assert_eq!(params.as_ref().unwrap(), &set_true());
        for (x, y) in fo.entries.iter().zip(fnw.entries.iter()) {
            if x.name != TALK_ENTRY {
                assert_eq!(x, y);
            }
        }
        assert!(on_talk(&on_talk(&raw).unwrap()).is_err());
    }

    #[test]
    fn the_game_already_sets_a_bool_with_this_parameter_shape() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let b: Bf = Bf::parse(&rf.read_zs(TALK_FILE).unwrap()).unwrap();
        let f: &Flow = b.flows.iter().find(|f| f.name == TALK_FLOW).unwrap();
        let theirs: Vec<&Cont> = f
            .events
            .iter()
            .filter_map(|e| match &e.kind {
                Kind::Action { actor, act, params: Some(p), .. } if f.actors[*actor as usize].name == HOLDER && f.actors[*actor as usize].actions[*act as usize] == SET => Some(p),
                _ => None,
            })
            .collect();
        assert!(!theirs.is_empty());
        let keys = |c: &Cont| -> Vec<String> {
            let mut k: Vec<String> = c.items.iter().map(|i| i.0.clone()).collect();
            k.sort();
            k
        };
        assert!(theirs.iter().all(|c| keys(c) == keys(&set_true())));
        assert!(theirs.iter().any(|c| c.items.iter().any(|i| i.1 == Val::Bool(TRUE))));
    }

    #[test]
    fn the_market_map_gets_four_boxes_on_the_temple_floor_and_nothing_else_changes() {
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs(MAP_FILE).unwrap();
        let orig: Byml = Byml::parse(&raw).unwrap();
        let y: Byml = Byml::parse(&markers(&raw).unwrap()).unwrap();
        let (a, b): (&[Node], &[Node]) = (orig.root.get("Actors").unwrap().as_arr().unwrap(), y.root.get("Actors").unwrap().as_arr().unwrap());
        assert_eq!(b.len(), a.len() + 4);
        assert_eq!(&b[..a.len()], a);
        let floor: f32 = a
            .iter()
            .find(|x| x.get("Gyaml").and_then(|g| g.as_str()) == Some("Obj_TimeTemple_WarpPoint_A_01"))
            .and_then(|x| x.get("Translate"))
            .and_then(|t| t.as_arr())
            .map(|t| if let Node::F32(v) = t[1] { v } else { 0.0 })
            .unwrap();
        for at in [SET_AT, UNSET_AT, STEP_SET_AT, STEP_UNSET_AT] {
            assert!((at[1] - floor).abs() < 0.5, "{at:?} {floor}");
        }
        let order: Vec<&str> = a.iter().filter_map(|x| x.get("Presence")).filter_map(|p| if let Node::Map(m) = p { Some(m.iter().map(|e| e.0.as_str()).collect::<Vec<&str>>()) } else { None }).next().unwrap();
        assert_eq!(order, vec!["FlagName", "IsCheckLazy", "IsNegation"]);
        let Node::Map(ko) = &orig.root else { panic!() };
        for (k, v) in ko {
            if k != "Actors" {
                assert_eq!(y.root.get(k), Some(v), "{k}");
            }
        }
    }

    #[test]
    fn the_proof_is_test_side_only_and_a_build_never_stages_it() {
        let sc: crate::settings::model::Schema = crate::settings::list::build();
        assert!(sc.get("debug_saved_flag").is_none(), "the proof is not a setting a player can turn on");
        let Some(root) = real() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let off: Vec<Out> = crate::difficulty::stage(&mut rf, &crate::difficulty::Opts::default(), &none, "seed").unwrap();
        let st: Step = step_names();
        assert!(off.iter().all(|o| o.path != LIST && o.path != TALK_FILE && o.path != MAP_FILE && o.path != STEP_MAP && o.path != st.graph));
        let on: Vec<Out> = stage(&mut rf, &none).unwrap();
        let l: &Out = on.iter().find(|o| o.path == LIST).unwrap();
        assert!(l.new > l.old);
        assert!(on.iter().any(|o| o.path == TALK_FILE));
        assert!(on.iter().any(|o| o.path == MAP_FILE));
        assert!(on.iter().any(|o| o.path == STEP_MAP));
        assert!(on.iter().any(|o| o.path == st.graph));
        let y: Byml = Byml::parse(&rf.zs.decompress(&l.z).unwrap()).unwrap();
        assert!(has(&y, TEST_FLAG) && has(&y, STEP_FLAG));
    }
}
