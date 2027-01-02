use crate::custom_enemies::pack::{self as pk, Made};
use crate::error::{Error as E, Res};
use crate::fight::apply as fa;
use crate::fight::recipe::{parse, Layers, Recipe};
use crate::modpack::Pack;
use crate::romfs::Romfs;
use crate::rsizetable::Rst;
use crate::staging::Out;

pub const BASE: &str = "Enemy_Moblin_Club";
pub const CLASS: &str = "Enemy_C_MoblinClub";
pub const KIND: &str = CLASS;
const RECIPE: &str = include_str!("../../../../data/behaviors/Enemy_C_MoblinClub.json");

pub fn base_of(g: &str) -> Option<&'static str> {
    (g == CLASS).then_some(BASE)
}

pub fn placed(rf: &mut Romfs, outs: &[Out]) -> Res<Vec<&'static str>> {
    pk::placed_of(rf, outs, &[CLASS])
}

pub fn stage_with(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst, layers: &Layers) -> Res<Made> {
    let r: Recipe = parse(RECIPE).map_err(|e| E::Msg(format!("club moblin recipe: {e}")))?;
    let r: Recipe = layers.resolve(&r).map_err(|e| E::Msg(e.to_string()))?;
    let (m, _notes): (Made, Vec<fa::Note>) = fa::stage_layers(rf, have, rst, &r, layers).map_err(|f| E::Msg(f.to_string()))?;
    Ok(m)
}

pub fn stage(rf: &mut Romfs, have: &dyn Fn(&str) -> Option<Vec<u8>>, rst: &Rst) -> Res<Made> {
    stage_with(rf, have, rst, &Layers::default())
}

pub fn write(rf: &mut Romfs, pack: &Pack, rst: &mut Option<Rst>, classes: &[&str], layers: &Layers) -> Res<(usize, Vec<fa::StageRecord>)> {
    if !classes.contains(&CLASS) {
        return Ok((0, Vec::new()));
    }
    pk::write_staged_records(rf, pack, rst, "club moblin: no size table", |rf, have, t| stage_with(rf, have, t, layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::{audit, Ainb};
    use crate::custom_enemies::shipped_in_place;
    use crate::rsizetable;
    use crate::sarc::{self, Entry};

    fn game() -> Option<Romfs> {
        let Ok(root) = std::env::var("OOTRR_ROMFS") else {
            eprintln!("OOTRR_ROMFS is not set: this game-file test is skipped");
            return None;
        };
        Some(Romfs::open(std::path::Path::new(&root)).unwrap())
    }

    #[test]
    fn club_moblin_recipe_parses_and_stages_for_class_only() {
        assert_eq!(base_of(CLASS), Some(BASE));
        assert_eq!(base_of(BASE), None);
        let r: Recipe = parse(RECIPE).unwrap();
        assert_eq!((r.enemy.as_str(), r.base.as_str()), (CLASS, BASE));
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        assert!(m.outs.iter().any(|o| o.path == pk::pack_of(CLASS)));
        assert!(!m.outs.iter().any(|o| o.path == pk::pack_of(BASE)));
        assert!(!m.outs.iter().any(|o| o.path == pk::pack_of("Enemy_MoblinClub_ShockWave")));
        let sw: &Out = m.outs.iter().find(|o| o.path == pk::pack_of("Enemy_C_MoblinClub_ShockWave")).unwrap();
        let sw_es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.zs.decompress(&sw.z).unwrap()).unwrap();
        let atk: &crate::sarc::Entry = sw_es.iter().find(|e| e.name == "Phive/ShapeParam/Enemy_C_MoblinClub_ShockWave_Atk.phive__ShapeParam.bgyml").unwrap();
        let ay: crate::byml::Byml = crate::byml::Byml::parse(&atk.data).unwrap();
        let caps: &[crate::byml::Node] = ay.root.get("Capsule").and_then(crate::byml::Node::as_arr).unwrap();
        assert_eq!(caps.len(), 1);
        assert_eq!(caps[0].get("CenterA").and_then(|c| c.get("Y")), Some(&crate::byml::Node::F32(3.5)));
        assert_eq!(caps[0].get("CenterB").and_then(|c| c.get("Y")), Some(&crate::byml::Node::F32(-2.5)));
        assert_eq!(caps[0].get("Radius"), Some(&crate::byml::Node::F32(1.0)));
        let sh: &crate::sarc::Entry = sw_es.iter().find(|e| e.name == "Component/SensorHitParam/Enemy_C_MoblinClub_ShockWave.game__component__SensorHitParam.bgyml").unwrap();
        let shy: crate::byml::Byml = crate::byml::Byml::parse(&sh.data).unwrap();
        assert_eq!(shy.root.get("IsIgnoreOcclusionCheckAtHit"), Some(&crate::byml::Node::Bool(true)));
        let dir: std::path::PathBuf = std::env::temp_dir().join("ootrr-moblin-club-t16-empty");
        let _ = std::fs::remove_dir_all(&dir);
        let pack: Pack = Pack::begin(&dir, "0100000000000000", "empty").unwrap();
        let mut opt: Option<Rst> = Some(rst);
        assert_eq!(write(&mut rf, &pack, &mut opt, &[], &Layers::default()).unwrap().0, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const VARIATIONS: [&str; 4] = ["FeintShort", "FeintLong", "Crush", "DoubleSlam"];
    const INVOKE: &str = "ExecuteBSAInvokeActionVerbWithArgs";
    const DRAW: &str = "QueryGenericGetRandomBool";
    const SEQUENCE: u16 = 2;

    fn in_place() -> Recipe {
        shipped_in_place().unwrap().into_iter().find(|r| r.enemy == BASE).unwrap()
    }

    fn entries(rf: &mut Romfs, m: &Made, actor: &str) -> Vec<Entry> {
        let o: &Out = m.outs.iter().find(|o| o.path == pk::pack_of(actor)).unwrap();
        sarc::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap()
    }

    fn vanilla(rf: &mut Romfs) -> Vec<Entry> {
        sarc::parse(&rf.read_zs(&pk::pack_of(BASE)).unwrap()).unwrap()
    }

    fn added_graph(es: &[Entry], base: &[Entry], tail: &str) -> (String, Ainb) {
        let hits: Vec<&Entry> = es.iter().filter(|e| e.name.ends_with(tail) && !base.iter().any(|b| b.name == e.name)).collect();
        assert_eq!(hits.len(), 1, "{tail}");
        (hits[0].name.clone(), Ainb::parse(&hits[0].data).unwrap())
    }

    fn loops(a: &Ainb) -> usize {
        (0..a.els.len()).filter(|&i| a.el_type(i) == SEQUENCE && a.prop_bool(i, "IsLoop") == Some(true)).count()
    }

    fn check_moves(es: &[Entry], base: &[Entry], draws: usize) {
        let graphs: Vec<&Entry> = es.iter().filter(|e| e.name.ends_with(".ainb") && !base.iter().any(|b| b.name == e.name)).collect();
        assert!(graphs.len() >= 3, "{}", graphs.len());
        for e in graphs {
            let found: Vec<String> = audit(&Ainb::parse(&e.data).unwrap());
            assert!(found.is_empty(), "{}: {found:?}", e.name);
        }
        let (_, root): (String, Ainb) = added_graph(es, base, ".action.root.ainb");
        let (swing_name, swing): (String, Ainb) = added_graph(es, base, ".action.basicattack.module.ainb");
        let (_, fight): (String, Ainb) = added_graph(es, base, "_LandBattle.actionseq.root.ainb");
        assert_eq!(loops(&swing), 0);
        let basic: usize = root.cmd_root("BasicAttack").unwrap();
        let module: &str = swing_name.trim_start_matches("AI/").trim_end_matches(".ainb");
        assert_eq!(root.el_name(basic), module);
        let invokes: Vec<usize> = fight.find_els(INVOKE).into_iter().filter(|&i| fight.in_s32(i, "ActionVerb") == Some(112)).collect();
        assert_eq!(invokes.len(), VARIATIONS.len() + 1);
        for v in VARIATIONS {
            assert!(root.cmd_root(&format!("BasicAttack:{v}")).is_some_and(|i| i != basic), "{v}");
            assert_eq!(invokes.iter().filter(|&&i| fight.in_str(i, "ActionVerbVariation") == Some(v)).count(), 1, "{v}");
        }
        assert_eq!(invokes.iter().filter(|&&i| fight.in_str(i, "ActionVerbVariation") == Some("")).count(), 1);
        for &i in &invokes {
            assert!(fight.parent_of(i).is_ok(), "an invoke hangs on no single parent");
        }
        assert_eq!(fight.find_els(DRAW).len(), draws);
    }

    fn alive(a: &Ainb) -> Vec<bool> {
        let mut seen: Vec<bool> = vec![false; a.els.len()];
        let mut todo: Vec<usize> = vec![a.cmd_root("Root").unwrap()];
        while let Some(i) = todo.pop() {
            if !std::mem::replace(&mut seen[i], true) {
                todo.extend(a.params[i].group(2).iter().map(|q| q.a as usize));
            }
        }
        seen
    }

    fn source_of(a: &Ainb, i: usize, k: usize, name: &str) -> usize {
        usize::try_from(a.input(k, a.find_in(i, k, name).unwrap()).unwrap().src).unwrap()
    }

    fn key_of(a: &Ainb, i: usize, k: usize, name: &str) -> u32 {
        a.input(k, a.find_in(i, k, name).unwrap()).unwrap().flags
    }

    fn f32_of(a: &Ainb, i: usize, name: &str) -> f32 {
        let v: Vec<u8> = a.input(2, a.find_in(i, 2, name).unwrap()).unwrap().val;
        f32::from_le_bytes([v[0], v[1], v[2], v[3]])
    }

    fn lanes(swing: &Ainb) -> Vec<i32> {
        let seen: Vec<bool> = alive(swing);
        let mut out: Vec<i32> = swing.find_els("ExecuteBlackboardSetS32").into_iter().filter(|&i| seen[i] && swing.prop_str(i, "BlackboardKey") == Some("CurrentDirection")).map(|i| swing.in_s32(i, "S32").unwrap()).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn check_wave_follows_swing(swing: &Ainb) {
        const HOME_FORWARD: u32 = 0x8000_0001;
        const THROW_FRAME: f32 = 55.0;
        let seen: Vec<bool> = alive(swing);
        let live = |name: &str| -> Vec<usize> { swing.find_els(name).into_iter().filter(|&i| seen[i]).collect() };
        let shoot: Vec<usize> = live("OneShotShooterShoot");
        assert_eq!(shoot.len(), 1);
        let speed: usize = source_of(swing, shoot[0], 4, "InitVel");
        assert_eq!((swing.el_name(speed), key_of(swing, speed, 4, "Vector")), ("QueryMathMulF32AndVector3f", HOME_FORWARD));
        let writers: Vec<usize> = live("ExecuteBlackboardSetVec3fToBlackBoard").into_iter().filter(|&i| swing.prop_str(i, "BlackboardKey") == Some("HomeForwardDir")).collect();
        assert_eq!(writers.len(), 2);
        for &w in &writers {
            assert_eq!(swing.el_name(source_of(swing, w, 4, "Vector")), "QueryPhysicsCctGetForwardDir");
            assert_eq!(swing.prop_bool(w, "ExecuteOnce"), Some(false));
        }
        for s in live("SelectorMathLessOrEqualF32") {
            assert_eq!(swing.el_name(source_of(swing, s, 2, "F32")), "QueryMathRandomF32", "the side swings can still be picked");
        }
        assert_eq!(lanes(swing), [0]);
        let turns: Vec<usize> = live("ExecutePhysicsSetForwardDir");
        assert_eq!(turns.len(), 1);
        let gate: usize = swing.parent_of(turns[0]).unwrap().0;
        let both: usize = source_of(swing, gate, 1, "Input");
        let until: usize = source_of(swing, both, 1, "ValueB");
        assert!(f32_of(swing, until, "F32Base") < THROW_FRAME);
    }

    #[test]
    fn bug_the_shockwave_leaves_along_the_swing_on_both_club_moblins_and_every_move() {
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let base: Vec<Entry> = vanilla(&mut rf);
        let game_swing: Ainb = Ainb::parse(&base.iter().find(|e| e.name == "AI/MoblinClub.action.basicattack.module.ainb").unwrap().data).unwrap();
        assert_eq!(lanes(&game_swing), [0, 1, 2]);
        let home: usize = game_swing.find_els("ExecuteBlackboardSetVec3fToBlackBoard").into_iter().find(|&i| game_swing.prop_str(i, "BlackboardKey") == Some("HomeForwardDir")).unwrap();
        let axes: usize = source_of(&game_swing, home, 4, "Vector");
        assert_eq!(game_swing.el_name(source_of(&game_swing, axes, 5, "Mat33F")), "QueryActorGetHomeRotation");
        let on: Layers = Layers::enhanced(true);
        let (vanilla_kind, _): (Made, Vec<fa::Note>) = fa::stage(&mut rf, &none, &rst, &on.resolve(&in_place()).unwrap()).unwrap();
        let normal: Made = stage(&mut rf, &none, &rst).unwrap();
        let custom: Made = stage_with(&mut rf, &none, &rst, &on).unwrap();
        for (m, actor, enhanced) in [(&vanilla_kind, BASE, true), (&normal, CLASS, false), (&custom, CLASS, true)] {
            let es: Vec<Entry> = entries(&mut rf, m, actor);
            let (name, swing): (String, Ainb) = added_graph(&es, &base, ".action.basicattack.module.ainb");
            check_wave_follows_swing(&swing);
            let (_, root): (String, Ainb) = added_graph(&es, &base, ".action.root.ainb");
            let module: &str = name.trim_start_matches("AI/").trim_end_matches(".ainb");
            assert_eq!(root.find_els("MoblinClub.action.basicattack.module").len(), 0, "{actor}");
            let own: Vec<usize> = root.find_els(module);
            assert!(!own.is_empty(), "{actor}");
            for v in VARIATIONS.iter().filter(|_| enhanced) {
                let mut todo: Vec<usize> = vec![root.cmd_root(&format!("BasicAttack:{v}")).unwrap()];
                let mut seen: Vec<usize> = Vec::new();
                while let Some(i) = todo.pop() {
                    if !seen.contains(&i) {
                        seen.push(i);
                        todo.extend(root.params[i].group(2).iter().map(|q| q.a as usize));
                    }
                }
                assert!(seen.iter().any(|i| own.contains(i)), "{actor} {v} plays another swing");
            }
        }
    }

    #[test]
    fn feat_club_moblin_in_place_adds_nothing_when_normal_and_four_moves_when_enhanced() {
        let r: Recipe = in_place();
        let normal: Recipe = Layers::enhanced(false).resolve(&r).unwrap();
        assert!(normal.changes.is_empty());
        let enhanced: Recipe = Layers::enhanced(true).resolve(&r).unwrap();
        assert_eq!(enhanced.changes.len(), 19);
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let base: Vec<Entry> = vanilla(&mut rf);
        let swing: &Entry = base.iter().find(|e| e.name == "AI/MoblinClub.action.basicattack.module.ainb").unwrap();
        assert_eq!(loops(&Ainb::parse(&swing.data).unwrap()), 1);

        let (m, _): (Made, Vec<fa::Note>) = fa::stage(&mut rf, &none, &rst, &normal).unwrap();
        let es: Vec<Entry> = entries(&mut rf, &m, BASE);
        assert!(!es.iter().any(|e| e.name.ends_with(".ainb") && !base.iter().any(|b| b.name == e.name)));
        for b in base.iter().filter(|b| b.name.ends_with(".ainb")) {
            assert!(es.iter().any(|e| e.name == b.name && e.data == b.data), "{}", b.name);
        }

        let (m, notes): (Made, Vec<fa::Note>) = fa::stage(&mut rf, &none, &rst, &enhanced).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        let es: Vec<Entry> = entries(&mut rf, &m, BASE);
        check_moves(&es, &base, 4);
        let ap: &Entry = es.iter().find(|e| e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let apy: crate::byml::Byml = crate::byml::Byml::parse(&ap.data).unwrap();
        assert_eq!(apy.root.get("BaseAttackPower"), Some(&crate::byml::Node::I32(12)));
    }

    #[test]
    fn feat_custom_club_moblin_inherits_the_four_moves_beside_its_own_roll() {
        let Some(mut rf) = game() else { return };
        let rst: Rst = rsizetable::load(&mut rf).unwrap();
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let base: Vec<Entry> = vanilla(&mut rf);
        let m: Made = stage(&mut rf, &none, &rst).unwrap();
        let (_, root): (String, Ainb) = added_graph(&entries(&mut rf, &m, CLASS), &base, ".action.root.ainb");
        for v in VARIATIONS {
            assert!(root.cmd_root(&format!("BasicAttack:{v}")).is_none(), "{v}");
        }
        let m: Made = stage_with(&mut rf, &none, &rst, &Layers::enhanced(true)).unwrap();
        assert!(!m.outs.iter().any(|o| o.path == pk::pack_of(BASE)));
        let es: Vec<Entry> = entries(&mut rf, &m, CLASS);
        check_moves(&es, &base, 4);
        let ap: &Entry = es.iter().find(|e| e.name.contains(CLASS) && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let apy: crate::byml::Byml = crate::byml::Byml::parse(&ap.data).unwrap();
        assert_eq!(apy.root.get("BaseAttackPower"), Some(&crate::byml::Node::I32(12)));
        let sw_es: Vec<Entry> = entries(&mut rf, &m, "Enemy_C_MoblinClub_ShockWave");
        let sw_ap: &Entry = sw_es.iter().find(|e| e.name.contains("Enemy_C_MoblinClub_ShockWave") && e.name.ends_with(".game__gamebalance__AttackParam.bgyml")).unwrap();
        let sw_apy: crate::byml::Byml = crate::byml::Byml::parse(&sw_ap.data).unwrap();
        assert_eq!(sw_apy.root.get("BaseAttackPower"), Some(&crate::byml::Node::I32(4)));
    }
}
