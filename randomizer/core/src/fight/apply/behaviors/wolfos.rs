use std::collections::BTreeMap as BM;

use super::super::{resolve_ref, stage_many, Applied, ExtraPack};
use super::steer::VEC3;
use super::*;
use crate::ainb::build::PTR;
use crate::fight::recipe::{parse, Change, Layers, Recipe};
use crate::pickup_pack::rows;

const GREY: &str = "Enemy_Wolfos";
const WHITE: &str = "Enemy_Wolfos_White";
const DONOR: &str = "PoeHyrule_Bullet_FireBall";
const ICE_USER: &str = "Twinrova_Bullet_IceBullet";
const COUNTER: &str = "ExecuteGenericCounter";
const PLAY: &str = "ExecuteASPlay";
const FIRE: u32 = 1_305_706_849;
const ICE: u32 = 2_817_341_698;
const CHILDREN: usize = 2;

type Shape = Vec<(usize, usize, String, String)>;

fn romfs() -> Option<Romfs> {
    let dir: std::path::PathBuf = ootrr_game::test_romfs::env_os().map(std::path::PathBuf::from)?;
    if dir.is_dir() { Romfs::open(&dir).ok() } else { None }
}

fn pack(rf: &mut Romfs, actor: &str) -> Vec<Entry> {
    sarc::parse(&rf.read_zs(&pk::pack_of(actor)).unwrap()).unwrap()
}

fn recipe(enemy: &str, enhanced: bool) -> Recipe {
    let file: std::path::PathBuf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/behaviors/{enemy}.json"));
    Layers::enhanced(enhanced).resolve(&parse(&std::fs::read_to_string(file).unwrap()).unwrap()).unwrap()
}

fn built(rf: &mut Romfs, enemy: &str) -> (Vec<Entry>, Applied) {
    let es: Vec<Entry> = pack(rf, enemy);
    let ap: Applied = crate::fight::apply::apply(&es, &recipe(enemy, true), rf).unwrap();
    (es, ap)
}

fn graph(es: &[Entry], path: &str) -> Ainb {
    Ainb::parse(&find_entry(es, path).unwrap().data).unwrap()
}

fn action_root(ap: &Applied) -> Ainb {
    let path: &String = ap.own.iter().find(|p| p.ends_with(".action.root.ainb")).unwrap();
    graph(&ap.entries, path)
}

fn kids(a: &Ainb, i: usize) -> Vec<usize> {
    a.params[i].group(CHILDREN).iter().map(|p| p.a as usize).collect()
}

fn under(a: &Ainb, top: usize) -> Vec<usize> {
    let mut out: Vec<usize> = vec![top];
    let mut at: usize = 0;
    while at < out.len() {
        for i in kids(a, out[at]) {
            if !out.contains(&i) {
                out.push(i);
            }
        }
        at += 1;
    }
    out
}

fn only(a: &Ainb, within: &[usize], name: &str) -> usize {
    let hits: Vec<usize> = within.iter().copied().filter(|&i| a.el_name(i) == name).collect();
    assert_eq!(hits.len(), 1, "{name}");
    hits[0]
}

fn posed(a: &Ainb, step: usize) -> (Option<f32>, Option<&str>) {
    let parts: Vec<usize> = under(a, step);
    (a.prop_f32(only(a, &parts, COUNTER), "BaseFrameTime"), a.prop_str(only(a, &parts, PLAY), "ASCommand"))
}

fn steps(a: &Ainb, command: &str) -> Vec<usize> {
    kids(a, a.cmd_root(command).unwrap())
}

fn source(a: &Ainb, i: usize, k: usize, name: &str) -> usize {
    usize::try_from(a.input(k, a.find_in(i, k, name).unwrap()).unwrap().src).unwrap()
}

fn shape(a: &Ainb, i: usize) -> Shape {
    a.slots(i)
        .iter()
        .enumerate()
        .flat_map(|(part, xs)| xs.iter().map(move |x| (part, x.k, x.name.to_string(), x.class.to_string())))
        .collect()
}

fn shipped_shapes(rf: &mut Romfs) -> BM<String, Vec<Shape>> {
    let mut out: BM<String, Vec<Shape>> = BM::new();
    let mut packs: Vec<Vec<Entry>> = vec![sarc::parse(&rf.read_zs(GLOBAL).unwrap()).unwrap()];
    for actor in [WHITE, "Enemy_Keese_Fire", "Enemy_Poe_Hyrule", "Enemy_SkullKid", "Enemy_Beamos"] {
        packs.push(pack(rf, actor));
    }
    for e in packs.iter().flatten().filter(|e| e.name.ends_with(".ainb")) {
        let a: Ainb = Ainb::parse(&e.data).unwrap();
        for i in 0..a.els.len() {
            let have: &mut Vec<Shape> = out.entry(a.el_name(i).to_string()).or_default();
            let s: Shape = shape(&a, i);
            if !have.contains(&s) {
                have.push(s);
            }
        }
    }
    out
}

fn comp(actor: &By, key: &str) -> Option<String> {
    actor.root.get("Components").and_then(|c| c.get(key)).and_then(Nd::as_str).and_then(resolve_ref)
}

fn own_refs(actor: &By) -> Vec<&str> {
    let Some(Nd::Map(v)) = actor.root.get("Components") else { panic!("no components") };
    let mut out: Vec<&str> = v.iter().map(|(k, _)| k.as_str()).collect();
    out.sort_unstable();
    out
}

fn file_of(es: &[Entry], path: &str) -> By {
    By::parse(&find_entry(es, path).unwrap().data).unwrap()
}

fn user_of(es: &[Entry], path: &str) -> String {
    file_of(es, path).root.get("UserName").and_then(Nd::as_str).unwrap().to_string()
}

fn attack_of(es: &[Entry], actor: &By) -> By {
    let table: By = file_of(es, &comp(actor, "GameParameterTableRef").unwrap());
    file_of(es, &comp(&table, "gamebalance_AttackParam").unwrap())
}

fn elements(attack: &By) -> Vec<Nd> {
    let rows: &[Nd] = attack.root.get("AttackParams").and_then(Nd::as_arr).unwrap();
    assert_eq!(rows.len(), 1);
    rows[0].get("DamageElements").and_then(Nd::as_arr).unwrap().to_vec()
}

fn burning(chem: &By) -> Vec<Nd> {
    chem.root.get("Object").and_then(Nd::as_arr).unwrap().iter().map(|o| o.get("InitialBurn").unwrap().clone()).collect()
}

fn bolt_with(changes: &[(&str, J)]) -> Recipe {
    let mut r: Recipe = recipe(WHITE, true);
    r.changes.truncate(1);
    let Change::Behavior { card, values, .. } = &mut r.changes[0] else { panic!("the first move is a card") };
    assert_eq!(card, "projectile_attack");
    values.retain(|(k, _)| !changes.iter().any(|(c, _)| c == k));
    values.extend(changes.iter().map(|(k, v)| (k.to_string(), v.clone())));
    r
}

#[test]
fn feat_wolfos_enhanced_graphs_audit_clean_and_new_nodes_match_shipped_shapes() {
    let Some(mut rf) = romfs() else { return };
    let shipped: BM<String, Vec<Shape>> = shipped_shapes(&mut rf);
    for enemy in [GREY, WHITE] {
        let (es, ap): (Vec<Entry>, Applied) = built(&mut rf, enemy);
        assert!(ap.notes.is_empty(), "{enemy} {:?}", ap.notes);
        for e in ap.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
            let a: Ainb = Ainb::parse(&e.data).unwrap();
            assert!(audit(&a).is_empty(), "{enemy} {}: {:?}", e.name, audit(&a));
        }
        let a: Ainb = action_root(&ap);
        let first: usize = graph(&es, &format!("AI/{enemy}.action.root.ainb")).els.len();
        assert!(a.els.len() > first, "{enemy}");
        for i in (first..a.els.len()).filter(|&i| !a.el_name(i).is_empty()) {
            let known: &Vec<Shape> = shipped.get(a.el_name(i)).unwrap_or_else(|| panic!("{enemy} {} is not a shipped node", a.el_name(i)));
            assert!(known.contains(&shape(&a, i)), "{enemy} {} {:?}\nshipped {known:?}", a.el_name(i), shape(&a, i));
        }
    }
}

#[test]
fn feat_wolfos_recipes_change_nothing_while_enhanced_enemies_is_off() {
    for enemy in [GREY, WHITE] {
        assert!(recipe(enemy, false).changes.is_empty(), "{enemy}");
    }
}

#[test]
fn feat_wolfos_chains_play_their_steps_with_the_shipped_cuts() {
    let Some(mut rf) = romfs() else { return };
    let chains: [(&str, &str, [(&str, Option<f32>); 2], f32); 3] = [
        (GREY, "BasicAttack:Backflip", [("BasicAttack", Some(62.0)), ("StepJump", None)], 32.0),
        (GREY, "BasicAttack:Flurry", [("BasicAttack", Some(125.0)), ("BasicAttack", Some(165.0))], 36.0),
        (WHITE, "BasicAttack:VaultLunge", [("BackFlip", None), ("BasicAttack", Some(185.0))], 28.0),
    ];
    for (enemy, command, want, recovery) in chains {
        let (_, ap): (Vec<Entry>, Applied) = built(&mut rf, enemy);
        let a: Ainb = action_root(&ap);
        let run: Vec<usize> = steps(&a, command);
        assert_eq!(run.len(), 3, "{command}");
        for (step, (action, cut)) in run.iter().zip(want) {
            let root: usize = a.cmd_root(action).unwrap();
            if cut.is_some() {
                assert_eq!(a.prop_f32(kids(&a, *step)[0], "BaseFrameTime"), cut, "{command}");
                assert!(under(&a, *step).contains(&root), "{command}");
            } else {
                assert_eq!(*step, root, "{command}");
            }
        }
        assert_eq!(posed(&a, run[2]), (Some(recovery), Some("Wait")), "{command}");
    }
}

#[test]
fn feat_wolfos_never_leap_straight_up_and_each_has_three_moves() {
    for enemy in [GREY, WHITE] {
        let r: Recipe = recipe(enemy, true);
        assert_eq!(r.changes.len(), 3, "{enemy}");
        for c in &r.changes {
            let Change::Behavior { values, .. } = c else { panic!("{enemy} has a move that is not a card") };
            assert!(!values.iter().any(|(_, v)| v.to_string().contains("ToBehind")), "{enemy} {values:?}");
        }
    }
}

#[test]
fn feat_attack_chain_plays_a_fixed_lead_pose_before_the_first_step() {
    let Some(mut rf) = romfs() else { return };
    let es: Vec<Entry> = pack(&mut rf, WHITE);
    let mut led: Recipe = recipe(WHITE, true);
    led.changes.retain(|c| matches!(c, Change::Behavior { id, .. } if id == "vault_lunge"));
    let plain: Applied = crate::fight::apply::apply(&es, &led, &mut rf).unwrap();
    assert_eq!(steps(&action_root(&plain), "BasicAttack:VaultLunge").len(), 3);
    let Change::Behavior { values, .. } = &mut led.changes[0] else { panic!("the lunge is a card") };
    values.push(("lead_as".to_string(), J::from("GuardShock")));
    values.push(("lead_frames".to_string(), J::Int(46)));
    let ap: Applied = crate::fight::apply::apply(&es, &led, &mut rf).unwrap();
    let a: Ainb = action_root(&ap);
    let run: Vec<usize> = steps(&a, "BasicAttack:VaultLunge");
    assert_eq!(run.len(), 4);
    assert_eq!(posed(&a, run[0]), (Some(46.0), Some("GuardShock")));
    assert_eq!(Some(run[1]), a.cmd_root("BackFlip"));
}

#[test]
fn feat_projectile_lead_step_and_charge_effect_are_optional() {
    let Some(mut rf) = romfs() else { return };
    let es: Vec<Entry> = pack(&mut rf, WHITE);
    for (lead, glow) in [("", ""), ("BackFlip", ""), ("", "OmenAttackIce_1st")] {
        let r: Recipe = bolt_with(&[("lead_step", J::from(lead)), ("charge_fx", J::from(glow))]);
        let a: Ainb = action_root(&crate::fight::apply::apply(&es, &r, &mut rf).unwrap());
        assert!(audit(&a).is_empty(), "{lead:?} {glow:?} {:?}", audit(&a));
        let phases: Vec<usize> = steps(&a, "BasicAttack:FrostBolt");
        assert_eq!(kids(&a, phases[1]).len(), if lead.is_empty() { 3 } else { 4 }, "{lead:?} {glow:?}");
        let made: Vec<usize> = under(&a, a.cmd_root("BasicAttack:FrostBolt").unwrap());
        for (node, count) in [(fx::EMIT, 1), (fx::FADE, 2)] {
            let want: usize = if glow.is_empty() { 0 } else { count };
            assert_eq!(made.iter().filter(|&&i| a.el_name(i) == node).count(), want, "{node} {glow:?}");
        }
    }
}

#[test]
fn feat_only_white_wolfos_shoots_and_aims_at_the_live_target() {
    let Some(mut rf) = romfs() else { return };
    let (_, grey): (Vec<Entry>, Applied) = built(&mut rf, GREY);
    let grey_actor: By = file_of(&grey.entries, &pk::actor_file(GREY));
    assert!(comp(&grey_actor, "ShooterRef").is_none() && grey.extra_packs.is_empty());
    assert!(!grey.entries.iter().any(|e| e.name.contains("ShooterParam")));

    let (_, ap): (Vec<Entry>, Applied) = built(&mut rf, WHITE);
    let [ball]: &[ExtraPack] = ap.extra_packs.as_slice() else { panic!("one projectile") };
    assert_eq!((ball.actor.as_str(), ball.donor.as_deref()), ("PoeHyrule_Bullet_FireBall_Enemy_Wolfos_White_Ootrr", Some(DONOR)));
    let shooter: String = comp(&file_of(&ap.entries, &pk::actor_file(WHITE)), "ShooterRef").unwrap();
    let param: By = file_of(&ap.entries, &shooter);
    let slot: &Nd = &param.root.get("ShootableActorSettings").and_then(Nd::as_arr).unwrap()[0];
    assert_eq!(slot.get("Actor").and_then(Nd::as_str), Some(pk::work(&pk::actor_file(&ball.actor)).as_str()));

    let a: Ainb = action_root(&ap);
    let phases: Vec<usize> = steps(&a, "BasicAttack:FrostBolt");
    assert_eq!(phases.len(), 3);
    assert_eq!(a.el_name(phases[0]), "Cct.ResetForwardSpeed.module");
    let all: Vec<usize> = kids(&a, phases[1]);
    assert_eq!(all.len(), 4);
    let flip: usize = a.cmd_root("BackFlip").unwrap();
    assert_ne!(all[0], flip);
    assert_eq!((a.el_name(all[0]), a.prop_f32(all[0], "JumpXZDistance"), a.prop_str(all[0], "ASCommand")), (a.el_name(flip), Some(2.9), Some("BackFlip")));
    let run: &[usize] = &all[1..];
    assert_eq!(posed(&a, run[0]), (Some(42.0), Some("GuardShock")));
    let charge: Vec<usize> = under(&a, run[0]);
    assert_eq!(a.in_str(only(&a, &charge, fx::EMIT), "XLinkKeyName"), Some("OmenAttackIce_1st"));
    for step in [run[2], phases[2]] {
        assert_eq!(a.in_str(only(&a, &under(&a, step), fx::FADE), "KeyName"), Some("OmenAttackIce_1st"));
    }
    only(&a, &charge, "ExecutePhysicsSetForwardDir");
    let hold: usize = only(&a, &charge, "ExecuteShooterPrepare");
    assert_eq!((a.in_str(hold, "ActorName"), a.in_str(hold, "TrackBoneName")), (Some("FireBall"), Some("Head")));
    assert_eq!((a.el_name(run[1]), a.in_str(run[1], "ActorName")), ("OneShotShooterShoot", Some("FireBall")));
    assert_eq!(posed(&a, run[2]), (Some(48.0), Some("Wait")));
    let velocity: usize = source(&a, run[1], VEC3, "InitVel");
    let speed: crate::ainb::Input = a.input(2, a.find_in(velocity, 2, "F32").unwrap()).unwrap();
    assert_eq!((speed.src, f32::from_le_bytes(speed.val.try_into().unwrap())), (-1, 11.0));
    let aim: usize = source(&a, velocity, VEC3, "Vector");
    assert_eq!(a.el_name(source(&a, aim, VEC3, "TargetPosition")), super::steer::LIVE_TARGET);
    let muzzle: usize = source(&a, aim, VEC3, "StartPosition");
    assert_eq!(a.prop_str(source(&a, muzzle, PTR, "Matrix34f"), "BoneName"), Some("Head"));
    let unfired: usize = kids(&a, phases[2])[0];
    assert_eq!(a.el_name(source(&a, unfired, BOOL, "Input")), "QueryShooterHasPreparedActor");
    assert_eq!(a.el_name(kids(&a, unfired)[0]), "OneShotPrapreShooterSleep");
}

#[test]
fn feat_a_converted_projectile_deals_ice_looks_like_ice_and_flies_like_its_donor() {
    let Some(mut rf) = romfs() else { return };
    let (_, ap): (Vec<Entry>, Applied) = built(&mut rf, WHITE);
    let ball: &ExtraPack = &ap.extra_packs[0];
    let donor: By = file_of(&ball.base, &pk::actor_file(DONOR));
    let clone: By = file_of(&ball.entries, &pk::actor_file(&ball.actor));
    let (hot, cold): (By, By) = (attack_of(&ball.base, &donor), attack_of(&ball.entries, &clone));
    assert_eq!((elements(&hot), elements(&cold)), (vec![Nd::U32(FIRE)], vec![Nd::U32(ICE)]));
    assert_eq!((hot.root.get("BaseAttackPower"), cold.root.get("BaseAttackPower")), (Some(&Nd::I32(2)), Some(&Nd::I32(4))));
    let (lit, out): (By, By) = (file_of(&ball.base, &comp(&donor, "ChemicalRef").unwrap()), file_of(&ball.entries, &comp(&clone, "ChemicalRef").unwrap()));
    assert_eq!((burning(&lit), burning(&out)), (vec![Nd::Bool(true)], vec![Nd::Bool(false)]));
    assert_eq!(user_of(&ball.entries, &comp(&clone, "ELinkRef").unwrap()), ICE_USER);
    assert_eq!(clone.root.get("$parent").and_then(Nd::as_str), Some(pk::work(&pk::actor_file(DONOR)).as_str()));
    assert_eq!(own_refs(&clone), ["ChemicalRef", "ELinkRef", "GameParameterTableRef"]);
    for e in &ball.base {
        assert_eq!(find_entry(&ball.entries, &e.name).unwrap().data, e.data, "{}", e.name);
    }
    for e in ball.entries.iter().filter(|e| e.name.ends_with(".ainb")) {
        assert!(audit(&Ainb::parse(&e.data).unwrap()).is_empty(), "{}", e.name);
    }
}

#[test]
fn feat_projectile_conversion_is_optional_and_each_part_stands_alone() {
    let Some(mut rf) = romfs() else { return };
    let es: Vec<Entry> = pack(&mut rf, WHITE);
    let plain: [(&str, J); 3] = [("element", J::from("")), ("damage", J::Int(0)), ("elink_user", J::from(""))];
    let cases: [(&str, J, &[&str]); 5] = [
        ("damage", J::Int(0), &[]),
        ("damage", J::Int(6), &["GameParameterTableRef"]),
        ("element", J::from("fire"), &["GameParameterTableRef"]),
        ("element", J::from("fire_ice"), &["GameParameterTableRef"]),
        ("elink_user", J::from(ICE_USER), &["ELinkRef"]),
    ];
    for (key, v, want) in cases {
        let mut set: Vec<(&str, J)> = plain.iter().filter(|(k, _)| *k != key).cloned().collect();
        set.push((key, v.clone()));
        let ap: Applied = crate::fight::apply::apply(&es, &bolt_with(&set), &mut rf).unwrap();
        let ball: &ExtraPack = &ap.extra_packs[0];
        let clone: By = file_of(&ball.entries, &pk::actor_file(&ball.actor));
        let own: Vec<&str> = own_refs(&clone);
        assert_eq!(own, want, "{key} {v}");
        if own.contains(&"GameParameterTableRef") {
            let attack: By = attack_of(&ball.entries, &clone);
            let both: Vec<Nd> = if v == J::from("fire_ice") { vec![Nd::U32(FIRE), Nd::U32(ICE)] } else { vec![Nd::U32(FIRE)] };
            assert_eq!(elements(&attack), both, "{key} {v}");
            let power: i32 = if key == "damage" { 6 } else { 2 };
            assert_eq!(attack.root.get("BaseAttackPower"), Some(&Nd::I32(power)), "{key} {v}");
        }
    }
}

#[test]
fn feat_projectile_attack_refuses_values_the_game_cannot_use() {
    let Some(mut rf) = romfs() else { return };
    let es: Vec<Entry> = pack(&mut rf, WHITE);
    for (key, v, why) in [
        ("element", J::from("wind"), "wind"),
        ("damage", J::Int(-1), "0 to 80"),
        ("damage", J::Int(81), "0 to 80"),
        ("elink_user", J::from("No_Such_User"), "No_Such_User"),
        ("slot", J::from("IceBall"), "IceBall"),
        ("require_bool", J::from("NoSuchKey"), "NoSuchKey"),
        ("charge", J::Int(11), "12 to 120"),
        ("lead_step", J::from("NoSuchMove"), "NoSuchMove"),
        ("charge_fx", J::from("NoSuchGlow"), "NoSuchGlow"),
    ] {
        let Err(Fail::Refused(r)) = crate::fight::apply::apply(&es, &bolt_with(&[(key, v)]), &mut rf) else { panic!("{key} was not refused") };
        assert!(r.text.contains(why), "{key}: {}", r.text);
        assert_eq!((r.kind, r.change, r.card.as_deref()), (Kind::BadValue, Some(0), Some("projectile_attack")), "{key}");
    }
    let mut twice: Recipe = bolt_with(&[]);
    let mut again: Change = twice.changes[0].clone();
    if let Change::Behavior { id, values, .. } = &mut again {
        *id = "second".to_string();
        values.push(("variation".to_string(), J::from("Second")));
    }
    twice.changes.push(again);
    let e: String = crate::fight::apply::apply(&es, &twice, &mut rf).err().unwrap().to_string();
    assert!(e.contains("already changed the enemy's shooter"), "{e}");
}

#[test]
fn feat_white_wolfos_projectile_gets_ice_effect_rows_and_size_entries() {
    let Some(mut rf) = romfs() else { return };
    let rst: crate::rsizetable::Rst = crate::rsizetable::load(&mut rf).unwrap();
    let recipes: Vec<Recipe> = [GREY, WHITE].iter().map(|e| recipe(e, true)).collect();
    let refs: Vec<&Recipe> = recipes.iter().collect();
    let (made, _): (pk::Made, Vec<Note>) = stage_many(&mut rf, &|_| None, &rst, &refs).unwrap();
    let (_, ap): (Vec<Entry>, Applied) = built(&mut rf, WHITE);
    let ball: &ExtraPack = &ap.extra_packs[0];
    assert!(made.outs.iter().any(|o| o.path == pk::pack_of(&ball.actor)));
    let fresh: Vec<&String> = ball.entries.iter().map(|e| &e.name).filter(|n| !ball.base.iter().any(|b| b.name == **n)).collect();
    assert_eq!(fresh.len(), 5, "{fresh:?}");
    for p in fresh.into_iter().chain(&ap.own) {
        assert!(made.sizes.iter().any(|(k, n)| k == p && *n > 0), "{p}");
    }
    let info: &crate::staging::Out = made.outs.iter().find(|o| o.path == rows::ACTOR_INFO).unwrap();
    let table: By = By::parse(&rf.zs.decompress(&info.z).unwrap()).unwrap();
    let user = |actor: &str, key: &str| -> Option<String> { rows::find(&table, actor).unwrap().get(key).and_then(Nd::as_str).map(str::to_string) };
    assert_eq!(user(&ball.actor, "ELinkUserName").as_deref(), Some(ICE_USER));
    assert_eq!(user(&ball.actor, "SLinkUserName").as_deref(), Some(DONOR));
    assert_eq!(user(DONOR, "ELinkUserName").as_deref(), Some(DONOR));
}
