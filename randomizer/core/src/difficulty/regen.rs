use std::collections::BTreeSet as Set;

use crate::ainb::build::Spec;
use crate::ainb::{title, Ainb, Param, Plug};
use crate::difficulty::fx;
use crate::difficulty::hook::{self, flag, switch, Hook};
use crate::error::{Error, Res};
use crate::qol::Have;
use crate::romfs::Romfs;
use crate::staging::Out;

pub use hook::{actor_of, ACTOR_INFO, GLOBAL, GRAPH, GRAPHS, MODULES, STALFOS_GRAPH};

pub const HEAL: &str = "OneShotLifeSetOwnLife";
pub const TIMER: &str = "SelectorGenericFrameCounter";
pub const HAS_LIFE: &str = "QueryLifeHasComponent";
pub const IS_DEAD: &str = "QueryDeathIsDead";
pub const IDLE: &str = "ExecuteGenericDummyAction";
pub const HIT: &str = "QueryLifeIsExternalDamaged";
pub const VERB: &str = "QueryBSAIsBrainVerbAttribute";
pub const TARGET: &str = "QueryTargetIsValid";
pub const BATTLE: i32 = 0;
pub const RETURNING: i32 = 7;
pub const ADD: i32 = 0;
pub const HEAP_EXTRA: i32 = 0x18000;
pub const LABEL: &str = "enemy regen";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tier {
    pub max_hp: i32,
    pub delay: f32,
    pub every: f32,
    pub amount: i32,
}

pub const TIERS: [Tier; 4] = [
    Tier { max_hp: 4, delay: 300.0, every: 300.0, amount: 1 },
    Tier { max_hp: 18, delay: 480.0, every: 300.0, amount: 2 },
    Tier { max_hp: 60, delay: 600.0, every: 300.0, amount: 3 },
    Tier { max_hp: i32::MAX, delay: 720.0, every: 300.0, amount: 6 },
];

const GUARDS: usize = 14;
const CALM_TIER: usize = 3 + fx::CUE_ADDED;
const COMBAT_TIER: usize = CALM_TIER + 2;
const RETURN_CHECK: usize = 3;
pub const ADDED_NON_BSA: usize = GUARDS + TIERS.len() * (CALM_TIER + COMBAT_TIER) + 2 * (TIERS.len() - 1);
pub const ADDED: usize = ADDED_NON_BSA + RETURN_CHECK;

pub const HOOK: Hook = Hook { label: LABEL, taken, build };

fn taken(a: &Ainb) -> bool {
    !a.find_els(HEAL).is_empty()
}

pub fn build(a: &mut Ainb, tag: &str) -> Res<usize> {
    let s = |n: &str| -> String { format!("{tag} {n}") };
    let has: usize = a.add_node(&Spec::query(HAS_LIFE, &s("has life")).out(1, "Bool"))?;
    let dead: usize = a.add_node(&Spec::query(IS_DEAD, &s("is dead")).spare(0, "DeathReason").spare(0, "SubDeathReason").out(1, "IsDead"))?;
    let life: usize = a.add_node(&Spec::query(fx::LIFE, &s("life")).out(0, "Max").out(0, "Now").spare(2, "RemainingPercent"))?;
    let brain: bool = has_brain(a);
    let combat: usize = tiers(a, &s("combat"), life, true)?;
    let calm: usize = tiers(a, &s("calm"), life, false)?;
    let relaxed: usize = if brain { unless_returning(a, tag, calm)? } else { calm };
    let battle: usize = if brain {
        a.add_node(&Spec::query(VERB, &s("battle")).idle(0, "Attribute", BATTLE.to_le_bytes().to_vec()).out(1, "Bool"))?
    } else {
        a.add_node(&Spec::query(TARGET, &s("battle")).idle(0, "TargetSlot", vec![0; 4]).out(1, "IsValid"))?
    };
    let mood: usize = a.add_node(&switch(&s("in combat"), battle, combat, relaxed))?;
    let topped: usize = a.add_node(&Spec::node(IDLE, &s("idle full")))?;
    let hurt: usize = a.add_node(&at_most(&s("full"), topped, mood).linked(0, "S32", life, 0).linked(0, "S32Base", life, 1))?;
    fx::one_source(a, hurt, life, "S32")?;
    let gone: usize = a.add_node(&Spec::node(IDLE, &s("idle dead")))?;
    let alive: usize = a.add_node(&switch(&s("alive"), dead, gone, hurt))?;
    let bare: usize = a.add_node(&Spec::node(IDLE, &s("idle no life")))?;
    let gate: usize = a.add_node(&switch(&s("gate"), has, alive, bare))?;
    let hit: usize = a.add_node(&Spec::query(HIT, &s("hit")).out(1, "Bool"))?;
    let struck: usize = a.add_node(&Spec::node(IDLE, &s("idle hit")))?;
    a.add_node(&switch(&s("recently hit"), hit, struck, gate))
}

fn has_brain(a: &Ainb) -> bool {
    !title(a).is_some_and(|t| t.starts_with("Enemy_") && !t.contains(".utility."))
}

fn unless_returning(a: &mut Ainb, tag: &str, calm: usize) -> Res<usize> {
    let back: usize = a.add_node(&Spec::query(VERB, &format!("{tag} returning")).constant(0, "Attribute", RETURNING.to_le_bytes().to_vec()).out(1, "Bool"))?;
    let stunned: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} idle returning")))?;
    a.add_node(&switch(&format!("{tag} returning from damage"), back, stunned, calm))
}

fn tiers(a: &mut Ainb, tag: &str, life: usize, combat: bool) -> Res<usize> {
    let mut next: Option<usize> = None;
    for (i, t) in TIERS.iter().enumerate().rev() {
        let name: String = format!("{tag} tier {i}");
        let own: usize = tier(a, &name, t, combat)?;
        next = Some(match next {
            Some(above) => up_to(a, &format!("{name} fits"), life, t.max_hp, own, above)?,
            None => own,
        });
    }
    next.ok_or(Error::Format("enemy regen: the tier table is empty"))
}

fn tier(a: &mut Ainb, tag: &str, t: &Tier, combat: bool) -> Res<usize> {
    let heal: usize = a.add_node(&heal_spec(&format!("{tag} heal"), t.amount))?;
    let shown: usize = fx::with_cues(a, tag, heal, &[fx::REGEN_KEY])?;
    let wait: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} idle wait")))?;
    let every: usize = a.add_node(&counter(&format!("{tag} heal timer"), t.every, true, wait, shown))?;
    if !combat {
        return Ok(every);
    }
    let pending: usize = a.add_node(&Spec::node(IDLE, &format!("{tag} idle pending")))?;
    a.add_node(&counter(&format!("{tag} quiet timer"), t.delay, false, pending, every))
}

fn at_most(seed: &str, yes: usize, no: usize) -> Spec<'_> {
    Spec::node(fx::FULL, seed)
        .prop(1, "NoChangeWhenChildIsBusy", flag(false))
        .prop(1, "SelectChildOnEnterOnly", flag(false))
        .kid(yes, "if_true")
        .kid(no, "if_false")
}

fn up_to(a: &mut Ainb, seed: &str, life: usize, max: i32, yes: usize, no: usize) -> Res<usize> {
    let pick: usize = a.add_node(&at_most(seed, yes, no).linked(0, "S32", life, 0).constant(0, "S32Base", max.to_le_bytes().to_vec()))?;
    let p: &mut Param = &mut a.params[pick];
    let link: Plug = p.remove_plug(0, 0)?;
    p.add_plug(fx::INT_LINKS, 0, link)?;
    Ok(pick)
}

fn heal_spec(seed: &str, amount: i32) -> Spec<'_> {
    Spec::node(HEAL, seed)
        .prop(1, "ExecuteEveryFrame", flag(false))
        .constant(0, "SetType", ADD.to_le_bytes().to_vec())
        .constant(0, "SetValue", amount.to_le_bytes().to_vec())
}

pub fn counter<'a>(seed: &'a str, frames: f32, looped: bool, not_finished: usize, finished: usize) -> Spec<'a> {
    Spec::node(TIMER, seed)
        .prop(1, "IsCountUpdateOnReset", flag(false))
        .prop(1, "IsLoop", flag(looped))
        .prop(1, "NoChangeWhenChildIsBusy", flag(false))
        .prop(1, "SelectChildOnEnterOnly", flag(false))
        .prop(2, "CountFrames", frames.to_le_bytes().to_vec())
        .prop(2, "RandomAddCountFrames", 0f32.to_le_bytes().to_vec())
        .spare(2, "CurrentFrame")
        .spare(2, "FinishFrame")
        .kid(not_finished, "NotFinish")
        .kid(finished, "Finish")
}

pub fn stage(rf: &mut Romfs, have: Have, dir: &str) -> Res<(Set<String>, Vec<Out>)> {
    hook::stage(rf, have, dir, &HOOK, HEAP_EXTRA)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::root;
    use crate::ainb::show::show;
    use crate::byml::{Byml, Node};
    use crate::pickup_pack::rows;
    use crate::difficulty::hook::{PARALLEL, SWITCH};
    use crate::sarc::{self, Entry};
    use crate::zs;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
        if p.is_dir() { Some(p) } else { None }
    }

    fn patched(a: &Ainb, name: &str) -> (Vec<u8>, Ainb) {
        let raw: Vec<u8> = a.write().unwrap();
        let out: Vec<u8> = hook::patch_graph(&raw, &HOOK).unwrap().unwrap_or_else(|| panic!("{name} has no damage color call"));
        let back: Ainb = Ainb::parse(&out).unwrap();
        (out, back)
    }

    #[derive(Clone, Copy)]
    struct State {
        hit: bool,
        alive: bool,
        dead: bool,
        fight: bool,
        returning: bool,
        max: i32,
        now: i32,
    }

    const CALM: State = State { hit: false, alive: true, dead: false, fight: false, returning: false, max: 18, now: 5 };

    fn top_of(a: &Ainb) -> usize {
        let call: usize = MODULES.iter().flat_map(|m| a.find_els(m)).next().unwrap();
        let (parent, _): (usize, usize) = a.parent_of(call).unwrap();
        a.params[parent].group(2).last().unwrap().a as usize
    }

    fn outcome(a: &Ainb, w: &State) -> Option<(Vec<(f32, bool)>, i32)> {
        let mut timers: Vec<(f32, bool)> = Vec::new();
        let mut at: usize = top_of(a);
        loop {
            let kids: Vec<usize> = a.params[at].group(2).iter().map(|g| g.a as usize).collect();
            if a.el_type(at) == SWITCH {
                let src: usize = a.input(1, a.input_ids(at, 1)[0]).unwrap().src as usize;
                let yes: bool = match (a.el_name(src), a.in_s32(src, "Attribute"), a.in_s32(src, "TargetSlot")) {
                    (HIT, None, None) => w.hit,
                    (HAS_LIFE, None, None) => w.alive,
                    (IS_DEAD, None, None) => w.dead,
                    (VERB, Some(BATTLE), None) | (TARGET, None, Some(0)) => w.fight,
                    (VERB, Some(RETURNING), None) => w.returning,
                    other => panic!("{other:?} feeds a switch"),
                };
                at = kids[usize::from(!yes)];
                continue;
            }
            if a.el_type(at) == PARALLEL {
                assert_eq!((kids.len(), a.el_name(kids[0]), a.in_str(kids[1], "XLinkKeyName")), (2, HEAL, Some(fx::REGEN_KEY)));
                assert_eq!(a.in_s32(kids[0], "SetType"), Some(ADD));
                return Some((timers, a.in_s32(kids[0], "SetValue").unwrap()));
            }
            match a.el_name(at) {
                fx::FULL => {
                    let vals: Vec<i32> = a.input_ids(at, 0).into_iter().map(|g| {
                        let x: crate::ainb::Input = a.input(0, g).unwrap();
                        if x.src < 0 {
                            return i32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
                        }
                        assert_eq!(a.el_name(x.src as usize), fx::LIFE);
                        if x.plug == 0 { w.max } else { w.now }
                    }).collect();
                    at = kids[usize::from(vals[0] > vals[1])];
                }
                TIMER => {
                    timers.push((a.prop_f32(at, "CountFrames").unwrap(), a.prop_bool(at, "IsLoop").unwrap()));
                    at = kids[1];
                }
                IDLE => return None,
                other => panic!("{other} is not a regen node"),
            }
        }
    }

    fn check_behavior(a: &Ainb, name: &str, brain: bool) {
        for (max, delay, amount) in [(1, 300.0, 1), (4, 300.0, 1), (5, 480.0, 2), (18, 480.0, 2), (19, 600.0, 3), (60, 600.0, 3), (61, 720.0, 6), (300, 720.0, 6)] {
            let calm: State = State { max, now: max - 1, ..CALM };
            let fight: State = State { fight: true, ..calm };
            assert_eq!(outcome(a, &calm), Some((vec![(300.0, true)], amount)), "{name} at {max} out of combat");
            assert_eq!(outcome(a, &fight), Some((vec![(delay, false), (300.0, true)], amount)), "{name} at {max} in combat");
            for w in [calm, fight] {
                for idle in [State { hit: true, ..w }, State { alive: false, ..w }, State { dead: true, ..w }, State { now: max, ..w }] {
                    assert_eq!(outcome(a, &idle), None, "{name} at {max}");
                }
            }
            let back: Option<(Vec<(f32, bool)>, i32)> = outcome(a, &State { returning: true, ..calm });
            assert_eq!(back.is_none(), brain, "{name} at {max} returning from damage");
        }
    }

    #[test]
    fn the_tiers_grow_with_max_health_and_the_last_one_takes_the_rest() {
        assert!(TIERS.windows(2).all(|w| w[0].max_hp < w[1].max_hp && w[0].delay < w[1].delay && w[0].amount < w[1].amount));
        assert_eq!(TIERS[TIERS.len() - 1].max_hp, i32::MAX);
        assert_eq!((ADDED, ADDED_NON_BSA), (71, 68));
    }

    #[test]
    fn a_file_that_is_not_a_graph_is_refused() {
        assert!(hook::patch_graph(b"nope", &HOOK).is_err());
    }

    #[test]
    fn a_caller_gains_a_looping_heal_beside_the_damage_color_call() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let name: &str = "AI/EnemyBase.utility.root.ainb";
        let was: &Entry = sarc::get(&es, name).unwrap();
        let old: Ainb = Ainb::parse(&was.data).unwrap();
        assert_eq!(old.write().unwrap(), was.data, "the untouched graph rewrites byte for byte");
        let (out, a): (Vec<u8>, Ainb) = patched(&old, name);
        assert_eq!(a.els.len(), old.els.len() + ADDED);
        assert_eq!(root(&a), root(&old));
        let call: usize = a.find_els(MODULES[0])[0];
        assert_eq!(call, old.find_els(MODULES[0])[0]);
        let (parent, _): (usize, usize) = a.parent_of(call).unwrap();
        let (was_parent, _): (usize, usize) = old.parent_of(call).unwrap();
        assert_eq!((parent, a.el_type(parent)), (was_parent, PARALLEL));
        let kids: Vec<usize> = a.params[parent].group(2).iter().map(|g| g.a as usize).collect();
        let before: Vec<usize> = old.params[parent].group(2).iter().map(|g| g.a as usize).collect();
        assert_eq!(&kids[..before.len()], &before[..], "the old children keep their places");
        assert_eq!((kids.len(), a.el_type(kids[kids.len() - 1])), (before.len() + 1, SWITCH));
        assert_eq!((a.find_els(HEAL).len(), a.find_els(TIMER).len(), a.find_els(TARGET).len()), (2 * TIERS.len(), 3 * TIERS.len(), old.find_els(TARGET).len()));
        let cues: usize = a.find_els(fx::EMIT).into_iter().filter(|i| a.in_str(*i, "XLinkKeyName") == Some(fx::REGEN_KEY)).count();
        assert_eq!(cues, 2 * TIERS.len());
        check_behavior(&a, name, true);
        for i in old.els.len()..a.els.len() {
            assert!(a.role(i) == crate::ainb::build::QUERY || a.parent_of(i).is_ok(), "element {i} has one parent");
        }
        let shown: String = show(&a);
        for line in ["prop bool IsLoop = true", "prop f32 CountFrames = 300", "prop f32 CountFrames = 480", "prop f32 CountFrames = 600", "prop f32 CountFrames = 720", "prop bool IsLoop = false","\"True\"", "\"False\"", "out f32 CurrentFrame flags 0x0", "out bool IsDead flags 0x2", "out s32 DeathReason flags 0x0", "\"NotFinish\"", "\"Finish\""] {
            assert!(shown.contains(line), "{line} is missing from\n{shown}");
        }
        assert_eq!(shown.matches("Blackboard").count(), show(&old).matches("Blackboard").count(), "regen reads and writes no key");
        let hit: usize = a.find_els(HIT)[0];
        assert!(shown.contains(&format!("in bool Input = false from {hit}.0")), "the hit query feeds the switch");
        assert!(hook::patch_graph(&out, &HOOK).is_err(), "a patched graph is not patched twice");
        let module: &Entry = sarc::get(&es, GRAPH).unwrap();
        assert_eq!(hook::patch_graph(&module.data, &HOOK).unwrap(), None, "the module itself has no call to host in");
        let mut packed: Vec<Entry> = es.clone();
        assert!(hook::patch_entries(&mut packed, &HOOK, &|_| true).unwrap());
        let changed: Vec<&str> = packed.iter().zip(es.iter()).filter(|(x, y)| x.data != y.data).map(|(x, _)| x.name.as_str()).collect();
        assert_eq!(changed.len(), 16, "{changed:?}");
        assert!(changed.iter().all(|n| !GRAPHS.contains(n)));
    }

    #[test]
    fn the_game_nodes_have_the_shapes_the_patch_copies() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let es: Vec<Entry> = sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap();
        let base: Ainb = Ainb::parse(&sarc::get(&es, "AI/EnemyBase.utility.root.ainb").unwrap().data).unwrap();
        let (_, mine): (Vec<u8>, Ainb) = patched(&base, "EnemyBase");
        let shape = |a: &Ainb, i: usize| -> Vec<String> {
            let all: String = show(a);
            let from: usize = all.find(&format!("element {i} type")).unwrap();
            let body: &str = &all[from..];
            let end: usize = body.find(&format!("\nelement {} type", i + 1)).unwrap_or(body.len());
            body[..end].lines().skip(1).filter(|l| !l.contains("plug ")).map(|l| l.split(" = ").next().unwrap_or(l).split(" from ").next().unwrap_or(l).to_string()).collect()
        };
        let boss: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_DungeonBoss_Twinrova.pack.zs").unwrap()).unwrap();
        let twin: Ainb = Ainb::parse(&sarc::get(&boss, "AI/Enemy_DungeonBoss_Twinrova.utility.root.ainb").unwrap().data).unwrap();
        let theirs: usize = twin.find_els(TIMER).into_iter().find(|i| shape(&twin, *i).iter().any(|l| l.contains("IsLoop"))).unwrap();
        for t in mine.find_els(TIMER) {
            assert_eq!(shape(&mine, t), shape(&twin, theirs));
        }
        let exact = |a: &Ainb, i: usize| -> (Vec<String>, Vec<u32>, [[u8; 2]; 10], Vec<String>, u16) {
            let flags: Vec<u32> = a.input_ids(i, 0).into_iter().map(|g| a.input(0, g).unwrap().flags).collect();
            let names: Vec<String> = a.params[i].plugs.iter().map(|p| format!("{} {}", a.s(p.b), p.extra.len())).collect();
            (shape(a, i), flags, a.params[i].pl, names, u16::from_le_bytes([a.els[i][0x26], a.els[i][0x27]]))
        };
        let verb = |a: &Ainb, v: i32| -> usize { a.find_els(VERB).into_iter().find(|i| a.in_s32(*i, "Attribute") == Some(v)).unwrap() };
        let read = |n: &str| -> Ainb { Ainb::parse(&sarc::get(&es, n).unwrap().data).unwrap() };
        let bubble: Ainb = read("AI/Enemy_BubbleBase.utility.root.ainb");
        assert_eq!(exact(&mine, verb(&mine, BATTLE)), exact(&bubble, verb(&bubble, BATTLE)));
        let poe: Ainb = read("AI/Enemy_Poe.utility.root.ainb");
        assert_eq!(exact(&mine, verb(&mine, RETURNING)), exact(&poe, poe.find_els(VERB)[0]));
        let spikes: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Spike.pack.zs").unwrap()).unwrap();
        let spike: Ainb = Ainb::parse(&sarc::get(&spikes, "AI/Enemy_Spike.root.ainb").unwrap().data).unwrap();
        let (_, thorn): (Vec<u8>, Ainb) = patched(&spike, "Enemy_Spike");
        let beamos: Ainb = read("AI/Enemy_Beamos.root.ainb");
        assert_eq!(exact(&thorn, *thorn.find_els(TARGET).last().unwrap()), exact(&beamos, beamos.find_els(TARGET)[0]));
        let freezard: Ainb = read("AI/Enemy_Freezard.sub.action.root.ainb");
        let steps: Vec<usize> = freezard.find_els(fx::FULL).into_iter().filter(|i| freezard.in_s32(*i, "S32Base").is_some_and(|v| v > 0)).collect();
        assert_eq!(steps.len(), 2);
        let source = |a: &Ainb, i: usize| -> i16 { a.input(0, a.input_ids(i, 0)[0]).unwrap().src };
        assert_eq!(source(&freezard, steps[0]), source(&freezard, steps[1]), "the game feeds two life steps from one query");
        let picks: Vec<usize> = mine.find_els(fx::FULL);
        let (full, limits): (Vec<usize>, Vec<usize>) = picks.into_iter().partition(|i| mine.input(0, mine.input_ids(*i, 0)[1]).unwrap().src >= 0);
        assert_eq!((full.len(), limits.len()), (1, 2 * (TIERS.len() - 1)));
        for i in limits {
            assert_eq!(exact(&mine, i), exact(&freezard, steps[0]));
        }
        let octo: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_MiddleBoss_BigOcto.pack.zs").unwrap()).unwrap();
        let repelled: Ainb = Ainb::parse(&sarc::get(&octo, "AI/Enemy_MiddleBoss_BigOcto.action.interrupt_repelled.module.ainb").unwrap().data).unwrap();
        let theirs: usize = repelled.find_els(fx::FULL)[0];
        assert_eq!((shape(&mine, full[0]), mine.params[full[0]].pl[..5].to_vec()), (shape(&repelled, theirs), repelled.params[theirs].pl[..5].to_vec()));
        let stalfos: Ainb = Ainb::parse(&sarc::get(&es, "AI/Enemy_Stalfos.utility.root.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&mine, mine.find_els(HIT)[0]), shape(&stalfos, stalfos.find_els(HIT)[0]));
        let glass: Ainb = Ainb::parse(&sarc::get(&es, "AI/EnemyCommon.common.enableglasstruth.module.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&mine, mine.find_els(IS_DEAD)[0]), shape(&glass, glass.find_els(IS_DEAD)[0]));
        let sw: usize = (0..glass.els.len()).find(|i| glass.el_type(*i) == SWITCH).unwrap();
        let my_sw: usize = (base.els.len()..mine.els.len()).find(|i| mine.el_type(*i) == SWITCH).unwrap();
        assert_eq!(shape(&mine, my_sw), shape(&glass, sw));
        let st_sw: usize = (0..stalfos.els.len()).find(|i| stalfos.el_type(*i) == SWITCH && stalfos.params[*i].plugs[0].extra.len() == 8).unwrap();
        assert_eq!(shape(&mine, my_sw), shape(&stalfos, st_sw));
        assert_eq!(mine.params[my_sw].pl, glass.params[sw].pl);
        assert_eq!(mine.params[my_sw].plugs[0].extra.len(), glass.params[sw].plugs[0].extra.len());
        let npc: Ainb = Ainb::parse(&sarc::get(&es, "AI/SimpleNpc.ExecuteInterruptReaction.module.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&mine, mine.find_els(HAS_LIFE)[0]), shape(&npc, npc.find_els(HAS_LIFE)[0]));
        let floor: Vec<Entry> = sarc::parse(&rf.read_zs("Pack/Actor/Enemy_Floormaster.pack.zs").unwrap()).unwrap();
        let down: Ainb = Ainb::parse(&sarc::get(&floor, "AI/Floormaster.action.interruptdown.module.ainb").unwrap().data).unwrap();
        assert_eq!(shape(&mine, mine.find_els(HEAL)[0]), shape(&down, down.find_els(HEAL)[0]));
    }

    fn none(_p: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn the_game_actors_that_run_a_caller_get_room_and_the_module_stays_vanilla() {
        let Some(dir) = dump() else {
            eprintln!("skipped: set OOTRR_ROMFS");
            return;
        };
        let mut rf: Romfs = Romfs::open(&dir).unwrap();
        let (who, outs): (Set<String>, Vec<Out>) = stage(&mut rf, &none, "Pack/Actor").unwrap();
        for a in ["Enemy_Stalfos", "Enemy_Stalfos_ForChild", "Enemy_Keese", "Enemy_Octorok", "Enemy_Spike", "Enemy_DungeonBoss_Gohma"] {
            assert!(who.contains(a), "{a} runs a caller");
        }
        for a in ["Player_Child", "Player_Adult", "Npc_Navi", "Enemy_Beamos", "Enemy_Stalfos_Dictionary"] {
            assert!(!who.contains(a), "{a} does not run a caller");
        }
        let paths: Vec<&str> = outs.iter().map(|x| x.path.as_str()).collect();
        assert_eq!(zs::dict_of(&outs[0].z), zs::dict_of(&rf.read(GLOBAL).unwrap()), "the AI pack keeps its dictionary");
        assert_eq!((paths[0], paths[paths.len() - 1]), (GLOBAL, ACTOR_INFO));
        let last: usize = outs.len() - 1;
        assert!(outs[..last].iter().all(|x| x.new > x.old) && outs[last].new == outs[last].old);
        let mut graphs: Set<(String, Vec<u8>)> = Set::new();
        let mut plain: Set<(String, bool)> = Set::new();
        for x in &outs[..last] {
            let now: Vec<Entry> = sarc::parse(&rf.zs.decompress(&x.z).unwrap()).unwrap();
            let old: Vec<Entry> = sarc::parse(&rf.read_zs(&x.path).unwrap()).unwrap();
            assert_eq!(now.len(), old.len());
            let changed: Vec<&Entry> = now.iter().zip(old.iter()).filter(|(a, b)| a.name != b.name || a.data != b.data).map(|(a, _)| a).collect();
            assert!(!changed.is_empty(), "{}", x.path);
            for g in GRAPHS {
                assert_eq!(sarc::get(&now, g).map(|e| &e.data), sarc::get(&old, g).map(|e| &e.data), "{g} is vanilla in {}", x.path);
            }
            for e in changed {
                assert!(old.iter().any(|o| o.name == e.name && hook::is_caller(o)), "{} in {} is not a caller", e.name, x.path);
                let was: &Entry = sarc::get(&old, &e.name).unwrap();
                if !graphs.insert((e.name.clone(), was.data.clone())) {
                    continue;
                }
                let (a, b): (Ainb, Ainb) = (Ainb::parse(&was.data).unwrap(), Ainb::parse(&e.data).unwrap());
                let brain: bool = has_brain(&a);
                if !e.name.contains(".utility.") {
                    plain.insert((e.name.clone(), brain));
                }
                assert_eq!((b.find_els(VERB).len() - a.find_els(VERB).len(), b.find_els(TARGET).len() - a.find_els(TARGET).len()), if brain { (2, 0) } else { (0, 1) }, "{}", e.name);
                assert!(brain || now.iter().any(|n| n.name.starts_with("Component/TargetParam/")), "{} has a target to ask about", x.path);
                assert_eq!(b.els.len(), a.els.len() + if brain { ADDED } else { ADDED_NON_BSA }, "{}", e.name);
                assert!(crate::ainb::audit(&b).is_empty(), "{}", e.name);
                assert_eq!(b.write().unwrap(), e.data, "{}", e.name);
                let keys = |g: &Ainb| -> usize { show(g).matches("Blackboard").count() };
                assert_eq!(keys(&a), keys(&b), "{} gains no key", e.name);
                check_behavior(&b, &e.name, brain);
            }
        }
        assert_eq!(graphs.len(), 72, "every caller graph of the game is patched");
        let odd: [(&str, bool); 3] = [("AI/Enemy_Spike.root.ainb", false), ("AI/Enemy_Tailpasaran.root.ainb", false), ("AI/Obj_InsideJabu_Jabu_SwayingFloor_A_01.root.ainb", true)];
        assert_eq!(plain, odd.iter().map(|(n, b)| (n.to_string(), *b)).collect::<Set<(String, bool)>>(), "only the two enemies without a brain ask for a target");
        for name in ["AI/EnemyBase.utility.root.ainb", "AI/Enemy_Stalfos.utility.root.ainb"] {
            assert!(graphs.iter().any(|(n, _)| n == name), "{name} is patched");
        }
        let was: Byml = rf.read_byml(ACTOR_INFO).unwrap();
        let now: Byml = Byml::parse(&rf.zs.decompress(&outs[last].z).unwrap()).unwrap();
        let (a, b): (&[Node], &[Node]) = (was.root.as_arr().unwrap(), now.root.as_arr().unwrap());
        assert_eq!(a.len(), b.len());
        let heap = |row: &Node| -> Option<i32> {
            match row.get(rows::HEAP)? {
                Node::I32(v) => Some(*v),
                Node::U32(v) => i32::try_from(*v).ok(),
                _ => None,
            }
        };
        let mut grown: usize = 0;
        for (x, y) in a.iter().zip(b.iter()) {
            if x == y {
                continue;
            }
            let name: &str = rows::id(x).unwrap();
            assert!(who.contains(name), "{name} changed");
            assert_eq!(heap(y), Some(heap(x).unwrap() + HEAP_EXTRA));
            let mut z: Node = y.clone();
            z.set(rows::HEAP, x.get(rows::HEAP).unwrap().clone());
            assert_eq!(&z, x, "only the heap of {name} changed");
            grown += 1;
        }
        assert!(grown >= 80, "{grown} actors grew");
        let mut t: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
        let caller: &str = "AI/EnemyBase.utility.root.ainb";
        let before: Option<u32> = t.get(caller);
        assert!(before.is_some(), "the caller has its own size table entry");
        for o in &outs {
            crate::staging::grow_out(&mut rf, &mut t, o).unwrap();
        }
        assert!(t.get(caller) > before, "the size table entry of {caller} grew");
    }
}
