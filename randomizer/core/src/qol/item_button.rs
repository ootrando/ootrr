//! Keeps the item button (ZR) off items Link's age can't use.
//!
//! The game puts the first item Link gets on an empty item button without asking whether his age
//! can use it. In the vanilla order that never matters, but a shuffled Bow or elemental arrow can be
//! a child's first item (and a Slingshot an adult's). The button then stays stuck:
//!
//! - the HUD only refills an empty button, and a named item counts as filled;
//! - later items only go on an empty button;
//! - the L/R item menu, the way to pick another item, only opens with two usable items.
//!
//! The button is saved, so loading the save doesn't help either.
//!
//! `Sequence/UpdateShortCutOpenHoldFrameCounter.module` runs every frame outside menus and events.
//! Where it resets its hold counter because no button is held, it now also looks at the button of
//! Link's current age. An item that age can't use is replaced with the first usable item he owns
//! ([`PICKS`]), or with Empty, so the next item goes on it as usual. This repairs old saves too.
//!
//! Which age can use what comes from the build's own pouch table, so Ageless Items is respected.

use std::collections::{BTreeMap as BM, BTreeSet as BS};

use super::gear_cycle::{child, const_hash, one, parallel, readers, selector, text, yes, COUNTER, COUNTER_FILE, DUMMY, GET_BOOL, GET_ENUM, HOLD_CHECK, IS_EQUAL, R, SET_FLOAT, U32};
use super::gear_cycle::{int, BOOL, S32, STR};
use crate::ageless::pouch::POUCH_TABLE;
use crate::ainb::build::Spec;
use crate::ainb::{audit, Ainb};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};
use crate::open_world::trade_shuffle::{AGE, BUTTON, KID_BUTTON};
use crate::romfs::Romfs;
use crate::staging::Out;

const SET_ENUM: &str = "SeqOneShotSetNonStructGameDataEnum";
const TAG: &str = "OOTRRItemButton";
pub const EMPTY: &str = "Empty";

/// What may replace an unusable item, in this order: the button's name for it and the flag that
/// says Link owns it. Only things he keeps: beans and trade items leave the pouch while their
/// "got it" flag stays. The Longshot comes before the Hookshot it replaces.
pub const PICKS: [(&str, &str); 18] = [
    ("SlingShot", "IsGet.Weapon_Range_SlingShot"),
    ("Boomerang", "IsGet.Item_Boomerang"),
    ("Bow", "IsGet.Weapon_Range_Bow"),
    ("Longshot", "IsGet.Item_Longshot"),
    ("Hookshot", "IsGet.Item_Hookshot"),
    ("Hammer", "IsGet.Item_Hammer"),
    ("Bomb", "IsGet.Item_Bomb"),
    ("Bombchu", "IsGet.Item_Bombchu"),
    ("DekuNut", "IsGet.Item_DekuNut"),
    ("DekuStick", "IsGet.Item_DekuStick"),
    ("DinFire", "IsGet.Item_DinFire"),
    ("FaroreWind", "IsGet.Item_FaroreWind"),
    ("NayruLove", "IsGet.Item_NayruLove"),
    ("BottleA", "PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid"),
    ("BottleB", "PlayerStatus.AssignableItem.BottleInfo.BottleB.IsValid"),
    ("BottleC", "PlayerStatus.AssignableItem.BottleInfo.BottleC.IsValid"),
    ("BottleD", "PlayerStatus.AssignableItem.BottleInfo.BottleD.IsValid"),
    ("BottleE", "PlayerStatus.AssignableItem.BottleInfo.BottleE.IsValid"),
];

/// The button names of the item menu's items that one age can't use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unusable {
    pub child: BS<String>,
    pub adult: BS<String>,
}

/// `table` is the item menu's pouch table, `slots` the button name of each pouch actor.
pub fn unusable(table: &Byml, slots: &BM<String, String>) -> Res<Unusable> {
    let items: &[Node] = table.root.get("ItemArray").and_then(|v| v.as_arr()).ok_or(Error::Format("item button: the pouch table has no ItemArray"))?;
    let mut all: BS<String> = BS::new();
    let (mut kid, mut grown): (BS<String>, BS<String>) = (BS::new(), BS::new());
    for a in items.iter().filter_map(|i| i.get("Actor").and_then(|v| v.as_arr())).flatten() {
        let Some(slot) = a.get("ActorShort").and_then(|v| v.as_str()).and_then(|n| slots.get(n)) else {
            continue;
        };
        let can = |k: &str| matches!(a.get(k), Some(Node::Bool(true)));
        all.insert(slot.clone());
        if can("IsUsableChild") {
            kid.insert(slot.clone());
        }
        if can("IsUsableAdult") {
            grown.insert(slot.clone());
        }
    }
    Ok(Unusable { child: all.difference(&kid).cloned().collect(), adult: all.difference(&grown).cloned().collect() })
}

fn flag(a: &mut Ainb, seed: &str, name: &str) -> Res<usize> {
    let v: Vec<u8> = text(a, name);
    a.add_node(&Spec::query(GET_BOOL, seed).idle(S32, "GameDataIndex", int(-1)).idle(BOOL, "IsDirect", yes(false)).constant(STR, "GameDataFullName", v).out(BOOL, "Value"))
}

/// One age: does nothing while its button holds something it can use, or nothing.
fn age(a: &mut Ainb, tag: &str, button: &str, bad: &BS<String>, dummy: usize) -> Res<usize> {
    let name: Vec<u8> = text(a, button);
    let put = |a: &mut Ainb, slot: &str| -> Res<usize> {
        let h: usize = const_hash(a, &format!("{tag}#to_{slot}"), slot)?;
        a.add_node(
            &Spec::node(SET_ENUM, &format!("{tag}#put_{slot}"))
                .prop(BOOL, "ExecuteEveryFrame", yes(false))
                .idle(S32, "GameDataIndex", int(-1))
                .constant(STR, "GameDataFullName", name.clone())
                .linked_ptr("Value", U32, h),
        )
    };
    let mut pick: usize = put(a, EMPTY)?;
    for (slot, owned) in PICKS.iter().rev().filter(|p| !bad.contains(p.0)) {
        let w: usize = put(a, slot)?;
        let have: usize = flag(a, &format!("{tag}#own_{slot}"), owned)?;
        pick = selector(a, &format!("{tag}#pick_{slot}"), have, 0, w, pick)?;
    }
    let now: usize = a.add_node(
        &Spec::query(GET_ENUM, &format!("{tag}#now")).idle(S32, "GameDataIndex", int(-1)).constant(BOOL, "IsDirect", yes(true)).constant(STR, "GameDataFullName", name.clone()).out_ptr("Value", U32),
    )?;
    let mut test: usize = dummy;
    for slot in bad.iter().rev() {
        let h: usize = const_hash(a, &format!("{tag}#bad_{slot}"), slot)?;
        let same: usize = a.add_node(&Spec::query(IS_EQUAL, &format!("{tag}#is_{slot}")).linked_ptr("ValueA", U32, now).linked_ptr("ValueB", U32, h).out(BOOL, "IsEqual"))?;
        test = selector(a, &format!("{tag}#test_{slot}"), same, 0, pick, test)?;
    }
    Ok(test)
}

/// The selector and plug that lead to the counter reset while no button is held. With the gear
/// cycle in the graph its D-pad tests come first.
fn idle_plug(a: &Ainb) -> Res<(usize, usize, usize)> {
    let hold: usize = one(a, HOLD_CHECK, "item button: the counter graph has no single hold checker")?;
    let mut at: usize = match readers(a, hold, R).as_slice() {
        [i] => *i,
        _ => return Err(Error::Format("item button: the counter graph does not test the held R once")),
    };
    for _ in 0..a.els.len() {
        let plug: usize = child(a, at, "False")?;
        let next: usize = a.params[at].plugs[plug].a as usize;
        if a.el_name(next) == SET_FLOAT && a.in_str(next, "GameDataFullName") == Some(COUNTER) {
            return Ok((at, plug, next));
        }
        at = next;
    }
    Err(Error::Format("item button: releasing every button no longer resets the counter"))
}

pub fn patch(raw: &[u8], u: &Unusable) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if !a.find_els(GET_ENUM).into_iter().all(|i| ![Some(BUTTON), Some(KID_BUTTON)].contains(&a.in_str(i, "GameDataFullName"))) {
        return Err(Error::Format("item button: the counter graph is already patched"));
    }
    let (at, plug, reset): (usize, usize, usize) = idle_plug(&a)?;
    let dummy: usize = one(&a, DUMMY, "item button: the counter graph has no single do-nothing node")?;
    let kid: usize = age(&mut a, &format!("{TAG}Child"), KID_BUTTON, &u.child, dummy)?;
    let grown: usize = age(&mut a, &format!("{TAG}Adult"), BUTTON, &u.adult, dummy)?;
    let is_kid: usize = flag(&mut a, &format!("{TAG}#child"), AGE)?;
    let fix: usize = selector(&mut a, &format!("{TAG}#age"), is_kid, 0, kid, grown)?;
    let both: usize = parallel(&mut a, &format!("{TAG}#idle"), &[reset, fix])?;
    a.params[at].plugs[plug].a = both as u32;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("item button: counter graph audit: {}", bad.join("; "))));
    }
    a.write()
}

/// Runs after everything that edits the pouch table or the counter graph.
pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path) -> Res<()> {
    let local: std::path::PathBuf = POUCH_TABLE.split('/').fold(work.to_path_buf(), |a, s| a.join(s));
    let table: Vec<u8> = match late.iter().find(|o| o.path == POUCH_TABLE) {
        Some(o) => o.z.clone(),
        None if local.is_file() => std::fs::read(&local)?,
        None => rf.read(POUCH_TABLE)?,
    };
    let slots: BM<String, String> = crate::start_items::dpad::slots(&Byml::parse(&rf.read_zs(crate::start_items::dpad::TABLE)?)?)?;
    let u: Unusable = unusable(&Byml::parse(&table)?, &slots)?;
    crate::staging::edit_staged(rf, late, work, COUNTER_FILE, false, |raw| patch(raw, &u))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::graft::root;
    use crate::start_items::dpad;

    const PTR: usize = 5;

    fn real() -> Option<Romfs> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.join("Sequence").join("UpdateShortCutOpenHoldFrameCounter.module.ainb").is_file() {
            Romfs::open(&p).ok()
        } else {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            None
        }
    }

    fn of(rf: &mut Romfs, o: &crate::ageless::Opts) -> Unusable {
        let slots = dpad::slots(&Byml::parse(&rf.read_zs(dpad::TABLE).unwrap()).unwrap()).unwrap();
        let raw: Vec<u8> = crate::ageless::pouch::patch_pouch_table(&rf.read(POUCH_TABLE).unwrap(), o).unwrap();
        unusable(&Byml::parse(&raw).unwrap(), &slots).unwrap()
    }

    fn src(a: &Ainb, i: usize, k: usize, name: &str) -> (usize, i16) {
        let x = a.input(k, a.find_in(i, k, name).unwrap()).unwrap();
        (x.src as usize, x.plug)
    }

    struct World<'a> {
        child: bool,
        kid: String,
        adult: String,
        owns: &'a [&'a str],
        resets: usize,
    }

    /// One frame of the graph below the idle plug, with no button held.
    fn run(a: &Ainb, w: &mut World, i: usize) {
        match (a.el_type(i), a.el_name(i)) {
            (7, _) => {
                let q: usize = src(a, i, BOOL, "Input").0;
                let b: bool = match a.el_name(q) {
                    GET_BOOL => match a.in_str(q, "GameDataFullName").unwrap() {
                        AGE => w.child,
                        n => PICKS.iter().any(|p| p.1 == n && w.owns.contains(&p.0)),
                    },
                    IS_EQUAL => {
                        let now = a.in_str(src(a, q, PTR, "ValueA").0, "GameDataFullName").unwrap();
                        let have: &str = if now == BUTTON { &w.adult } else { &w.kid };
                        a.in_str(src(a, q, PTR, "ValueB").0, "String") == Some(have)
                    }
                    n => panic!("no bool from {n}"),
                };
                run(a, w, a.params[i].plugs[child(a, i, if b { "True" } else { "False" }).unwrap()].a as usize);
            }
            (3, _) => a.params[i].group(2).iter().for_each(|p| run(a, w, p.a as usize)),
            (0, SET_FLOAT) => w.resets += 1,
            (0, DUMMY) => {}
            (0, SET_ENUM) => {
                let v: String = a.in_str(src(a, i, PTR, "Value").0, "String").unwrap().to_string();
                match a.in_str(i, "GameDataFullName") {
                    Some(BUTTON) => w.adult = v,
                    Some(KID_BUTTON) => w.kid = v,
                    n => panic!("writes {n:?}"),
                }
            }
            (t, n) => panic!("reached type {t} {n}"),
        }
    }

    #[test]
    fn each_age_lists_only_what_the_other_one_uses() {
        let Some(mut rf) = real() else {
            return;
        };
        let u: Unusable = of(&mut rf, &crate::ageless::Opts::default());
        for s in ["Bow", "FireArrow", "IceArrow", "LightArrow", "Hookshot", "Longshot", "Hammer", "ClaimCheck"] {
            assert!(u.child.contains(s) && !u.adult.contains(s), "{s}");
        }
        for s in ["SlingShot", "Boomerang", "DekuStick", "MagicBean", "ZeldaLetter"] {
            assert!(u.adult.contains(s) && !u.child.contains(s), "{s}");
        }
        for s in ["Bomb", "Bombchu", "DekuNut", "DinFire", "BottleA", EMPTY, "FishingRod"] {
            assert!(!u.adult.contains(s) && !u.child.contains(s), "{s}");
        }
        let all: Unusable = of(&mut rf, &crate::ageless::Opts::all());
        for s in ["Bow", "FireArrow", "IceArrow", "LightArrow", "Hookshot", "Longshot", "Hammer"] {
            assert!(!all.child.contains(s), "a child can use an ageless {s}");
        }
        assert!(!all.adult.contains("SlingShot") && !all.adult.contains("Boomerang") && !all.adult.contains("DekuStick"));
    }

    #[test]
    fn every_pick_is_a_button_name_with_a_saved_flag() {
        let rows: String = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/flags.json")).unwrap();
        let row = |n: &str| rows.split('\n').find(|l| l.contains(&format!("\"name\":\"{n}\""))).unwrap_or_else(|| panic!("{n} is not a game flag"));
        for (slot, owned) in PICKS {
            assert!(row(owned).contains("\"type\":\"Bool\""), "{owned}");
            for b in [BUTTON, KID_BUTTON] {
                assert!(row(b).contains(&format!("\"{slot}\"")), "{b} has no {slot}");
            }
        }
        assert!(row(AGE).contains("\"type\":\"Bool\""));
    }

    #[test]
    fn an_item_the_age_cannot_use_leaves_the_button() {
        let Some(mut rf) = real() else {
            return;
        };
        let u: Unusable = of(&mut rf, &crate::ageless::Opts::default());
        let raw: Vec<u8> = rf.read(COUNTER_FILE).unwrap();
        for base in [raw.clone(), super::super::gear_cycle::patch_counter(&raw).unwrap()] {
            let before: Ainb = Ainb::parse(&base).unwrap();
            let out: Vec<u8> = patch(&base, &u).unwrap();
            let a: Ainb = Ainb::parse(&out).unwrap();
            assert!(audit(&a).is_empty());
            assert_eq!(root(&a), root(&before));
            assert_eq!(a.write().unwrap(), out, "the patched graph rewrites byte for byte");
            assert!(patch(&out, &u).is_err(), "a second patch is refused");
            let (at, plug, _) = idle_plug(&before).unwrap();
            let idle: usize = a.params[at].plugs[plug].a as usize;
            let go = |is_kid: bool, kid: &str, adult: &str, owns: &[&str]| {
                let mut w: World = World { child: is_kid, kid: kid.to_string(), adult: adult.to_string(), owns, resets: 0 };
                run(&a, &mut w, idle);
                assert_eq!(w.resets, 1, "the game's own reset still runs");
                (w.kid, w.adult)
            };
            let s = |k: &str, g: &str| (k.to_string(), g.to_string());
            for bad in &u.child {
                assert_eq!(go(true, bad, "Bow", &["Bow"]), s(EMPTY, "Bow"), "{bad}: nothing usable yet");
                assert_eq!(go(true, bad, "Bow", &["Bow", "Bomb", "SlingShot"]), s("SlingShot", "Bow"), "{bad}");
                assert_eq!(go(true, bad, "Bow", &["BottleB"]), s("BottleB", "Bow"), "{bad}");
                assert_eq!(go(false, bad, "Bow", &["Bomb"]), s(bad, "Bow"), "an adult's frame leaves the child's button");
            }
            for bad in &u.adult {
                assert_eq!(go(false, "Bomb", bad, &["SlingShot", "Hookshot", "Longshot"]), s("Bomb", "Longshot"), "{bad}");
                assert_eq!(go(false, "Bomb", bad, &["SlingShot"]), s("Bomb", EMPTY), "{bad}");
            }
            for fine in [EMPTY, "SlingShot", "Bomb", "BottleA", "ZeldaLetter", "MagicBean", "FishingRod"] {
                assert_eq!(go(true, fine, "Bow", &["Boomerang"]), s(fine, "Bow"), "{fine}");
            }
        }
    }

    #[test]
    fn a_build_reads_its_own_pouch_table() {
        let Some(mut rf) = real() else {
            return;
        };
        let work: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr-item-button-{}", std::process::id()));
        let tested = |late: &[Out], slot: &str| {
            let o: &Out = late.iter().find(|o| o.path == COUNTER_FILE).unwrap();
            assert!(o.new == o.z.len() && o.new > o.old, "the size table has to grow with it");
            let a: Ainb = Ainb::parse(&o.z).unwrap();
            a.find_els(IS_EQUAL).into_iter().filter(|&i| a.in_str(src(&a, i, PTR, "ValueB").0, "String") == Some(slot)).count()
        };
        let mut late: Vec<Out> = Vec::new();
        stage(&mut rf, &mut late, &work).unwrap();
        assert_eq!((tested(&late, "Bow"), tested(&late, "SlingShot")), (1, 1), "each is tested for the age that can't use it");
        let raw: Vec<u8> = rf.read(POUCH_TABLE).unwrap();
        let bow: crate::ageless::Opts = crate::ageless::Opts { bow: true, ..Default::default() };
        let z: Vec<u8> = crate::ageless::pouch::patch_pouch_table(&raw, &bow).unwrap();
        let mut late: Vec<Out> = vec![Out { path: POUCH_TABLE.to_string(), old: raw.len(), new: z.len(), z }];
        stage(&mut rf, &mut late, &work).unwrap();
        assert_eq!((tested(&late, "Bow"), tested(&late, "SlingShot")), (0, 1), "with an ageless Bow a child keeps it on the button");
    }
}
