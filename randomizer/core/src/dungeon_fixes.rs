//! Softlock fixes every seed carries.
//!
//! Forest Temple Bow room (Banc room 17, logic prefab Room_06 6b8c). Entering from the Red Poe
//! room locks the barred door behind Link (DungeonSwitchShutterWithLockSet, LockMinusZ) until the
//! eye switch above it is shot, and the eye only reacts once the Stalfos are dead and the chest
//! has appeared. With the Bow shuffled out of that chest, Link was shut in. The lock now opens
//! when the Stalfos are cleared (the chest has appeared, or did on an earlier visit), the way the
//! Lower Stalfos room opens its door. The eye switch still works and still sets its flag.

use std::path::Path;

use crate::ainb::audit as au;
use crate::ainb::Ainb;
use crate::error::{Error, Res};
use crate::gerudo_card as gc;
use crate::romfs::Romfs;
use crate::staging::Out;

pub const BOW_ROOM: &str = "Logic/ForestTemple_Level_Room_06_Prefab_6b8c.logic.module.ainb";
pub const UPPER_LIZALFOS: &str = "Logic/Gimmick_DodongoCavern_MiddleBoss02_6dee.logic.module.ainb";
pub const LOWER_LIZALFOS: &str = "Logic/Gimmick_DodongoCavern_MiddleBoss01_2807.logic.module.ainb";
pub const NOTE: &str = "Forest Temple: killing the Stalfos in the Bow room opens the barred door back to the Red Poe room, as in the Lower Stalfos room, so the room no longer locks Link in when its chest holds something other than the Bow. The eye switch above the door still opens it too. The key door to the Blue Poe room is unchanged.";

const SHUTTER: &str = "DungeonSwitchShutterWithLockSet_3b94.logic.module";
const LOCK_IN: &str = "LockMinusZ";
const LOCK: &str = "OperateORFixInputTrue";
const FOCUS: &str = "Gimmick_FocusOnGimmick_Basic_ff0d.logic.module";
const EYE: &str = "ActorLogicBootUpActorIsFirstOnEventTrigger";
const AND: &str = "OperateAND";
const AND_LATCH: &str = "OperateANDFixInputTrue";
const OR: &str = "OperateOR";
const MULTI: &str = "BoolMulti";
const BOOL: usize = 1;
const STR: usize = 3;
const SET_BOOL: &str = "TriggerGameDataSetBoolTrue";
const LATCH_RESET: &str = "OperateORFixInputTrueWithReset.module";
const PLAY_OUT: &str = "IsPlayingEvent";
const TOKEN_OUT: &str = "IsCreateToken";
const OPEN_OUT: &str = "OpenPlusZ";

struct LizalfosRoom {
    path: &'static str,
    entry: &'static str,
    exit: &'static str,
    appear: &'static str,
    seed: &'static str,
    room_latch: bool,
}

const UPPER_CFG: LizalfosRoom = LizalfosRoom {
    path: UPPER_LIZALFOS,
    entry: "DungeonSwitchShutterLargeWithLockSet_5539_4b8b",
    exit: "DungeonSwitchShutterLargeWithLockSet_5539_5547",
    appear: "DodongoCavern_AppearLizalfos_2F",
    seed: "ootrr dodongo upper lizalfos",
    room_latch: true,
};

const LOWER_CFG: LizalfosRoom = LizalfosRoom {
    path: LOWER_LIZALFOS,
    entry: "DungeonSwitchShutterLargeWithLockSet_5539_d7f7",
    exit: "DungeonSwitchShutterLargeWithLockSet_5539_dc7d",
    appear: "DodongoCavern_AppearLizalfos_1F",
    seed: "ootrr dodongo lower lizalfos",
    room_latch: false,
};

fn one(v: Vec<usize>, what: &str) -> Res<usize> {
    match v.as_slice() {
        [x] => Ok(*x),
        _ => Err(Error::Msg(format!("dungeon fixes: expected one {what}, found {}", v.len()))),
    }
}

/// The multi-link table slots an element's BoolMulti input reads.
fn multi_slots(a: &Ainb, el: usize) -> Res<Vec<usize>> {
    let g: usize = a.find_in(el, BOOL, MULTI).ok_or(Error::Format("dungeon fixes: a gate has no multi input"))?;
    let x = a.input(BOOL, g).ok_or(Error::Format("dungeon fixes: input out of range"))?;
    if x.src > -100 || x.plug < 1 {
        return Err(Error::Format("dungeon fixes: a gate input is not a multi link"));
    }
    let start: usize = (-100 - i32::from(x.src)) as usize;
    Ok((start..start + x.plug as usize).collect())
}

fn entry(a: &Ainb, j: usize) -> Res<(u16, u16)> {
    crate::door_open::multi_entry(a, j).ok_or(Error::Format("dungeon fixes: the multi link table is too short"))
}

/// The gate element feeding `input` of `el`, with the output it reads.
fn source(a: &Ainb, el: usize, input: &str) -> Res<(usize, i16)> {
    let g: usize = a.find_in(el, BOOL, input).ok_or(Error::Msg(format!("dungeon fixes: no {input} input")))?;
    let x = a.input(BOOL, g).ok_or(Error::Format("dungeon fixes: input out of range"))?;
    if x.src < 0 {
        return Err(Error::Msg(format!("dungeon fixes: {input} is not linked")));
    }
    Ok((x.src as usize, x.plug))
}

/// The slot of the lock's multi input that reads the eye switch focus, and the (element, output)
/// that means "Stalfos cleared": the second input of the AND that starts that focus, next to
/// the eye switch.
fn plan(a: &Ainb) -> Res<(usize, (u16, u16))> {
    let shutter: usize = one(a.find_els(SHUTTER), "shutter set")?;
    let (lock, _) = source(a, shutter, LOCK_IN)?;
    if a.el_name(lock) != LOCK {
        return Err(Error::Format("dungeon fixes: the Bow room lock is not the OR gate it was, the game files differ"));
    }
    let focus: usize = one(a.find_els(FOCUS), "eye switch focus")?;
    let slots: Vec<usize> = multi_slots(a, lock)?;
    let slot: usize = one(slots.iter().copied().filter(|&j| entry(a, j).is_ok_and(|(e, _)| e as usize == focus)).collect(), "lock input reading the eye switch focus")?;
    let (gate, _) = source(a, focus, "play")?;
    if a.el_name(gate) != AND {
        return Err(Error::Format("dungeon fixes: the eye switch focus no longer starts from an AND gate, the game files differ"));
    }
    let both: Vec<(u16, u16)> = multi_slots(a, gate)?.into_iter().map(|j| entry(a, j)).collect::<Res<Vec<_>>>()?;
    let cleared: Vec<(u16, u16)> = both.iter().copied().filter(|(e, _)| a.el_name(*e as usize) != EYE).collect();
    let [c] = cleared.as_slice() else {
        return Err(Error::Format("dungeon fixes: the eye switch gate does not pair the eye with one other input, the game files differ"));
    };
    if both.len() != 2 {
        return Err(Error::Format("dungeon fixes: the eye switch gate does not read exactly two inputs, the game files differ"));
    }
    Ok((slot, *c))
}

pub fn patch_bow_room(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let (slot, (el, out)) = plan(&a)?;
    let o: usize = 8 * slot;
    a.multi[o..o + 2].copy_from_slice(&el.to_le_bytes());
    a.multi[o + 2..o + 4].copy_from_slice(&out.to_le_bytes());
    let bytes: Vec<u8> = a.write()?;
    let b: Ainb = Ainb::parse(&bytes)?;
    if entry(&b, slot)? != (el, out) {
        return Err(Error::Format("dungeon fixes: the Bow room module does not read back"));
    }
    Ok(bytes)
}

fn find_inst(a: &Ainb, inst: &str) -> Res<usize> {
    one((0..a.els.len()).filter(|&i| a.prop_str(i, "InstanceName") == Some(inst)).collect(), inst)
}

fn input_str<'a>(a: &'a Ainb, el: usize, name: &str) -> Option<&'a str> {
    let g: usize = a.find_in(el, STR, name)?;
    let x: crate::ainb::Input = a.input(STR, g)?;
    if x.val.len() < 4 {
        return None;
    }
    let off: u32 = u32::from_le_bytes([x.val[0], x.val[1], x.val[2], x.val[3]]);
    a.pool.get(off)
}

fn read_out_u16(a: &mut Ainb, el: usize, name: &str) -> Res<u16> {
    let ix: i16 = a.read_out(el, BOOL, name)?;
    u16::try_from(ix).map_err(|_| Error::Format("dungeon fixes: negative output index"))
}

fn set_multi(a: &mut Ainb, el: usize, srcs: &[(usize, u16)]) -> Res<()> {
    let first: usize = srcs.first().ok_or(Error::Format("dungeon fixes: empty multi sources"))?.0;
    let start: usize = a.multi.len() / 8;
    for (src_el, out) in srcs {
        let e: u16 = u16::try_from(*src_el).map_err(|_| Error::Format("dungeon fixes: element index too large"))?;
        a.multi.extend_from_slice(&e.to_le_bytes());
        a.multi.extend_from_slice(&out.to_le_bytes());
        a.multi.extend_from_slice(&[0; 4]);
    }
    let g: usize = a.find_in(el, BOOL, MULTI).ok_or(Error::Format("dungeon fixes: element has no multi input"))?;
    let at: usize = g * gc::BOOL_IN;
    let src: i16 = i16::try_from(-100 - start as i64).map_err(|_| Error::Format("dungeon fixes: multi table too long"))?;
    let n: i16 = i16::try_from(srcs.len()).map_err(|_| Error::Format("dungeon fixes: too many multi sources"))?;
    a.ins[BOOL][at + 4..at + 6].copy_from_slice(&src.to_le_bytes());
    a.ins[BOOL][at + 6..at + 8].copy_from_slice(&n.to_le_bytes());
    a.els[el][gc::MULTI_COUNT..gc::MULTI_COUNT + 4].copy_from_slice(&(srcs.len() as u32).to_le_bytes());
    let multi_off: u32 = a.pool.add(MULTI);
    for p in &mut a.params[el].plugs {
        if p.b == multi_off {
            p.a = first as u32;
        }
    }
    let mut want: Vec<u16> = Vec::new();
    for (src_el, _) in srcs {
        let q: u16 = gc::qpos(a, *src_el)?;
        if !want.contains(&q) {
            want.push(q);
        }
    }
    gc::give_queries(a, el, &want)
}

fn patch_lizalfos_room(raw: &[u8], cfg: &LizalfosRoom) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let enter: usize = find_inst(&a, cfg.entry)?;
    let exit: usize = find_inst(&a, cfg.exit)?;
    let appear: usize = one(
        a.find_els(SET_BOOL)
            .into_iter()
            .filter(|&i| input_str(&a, i, "GameDataNameBool") == Some(cfg.appear))
            .collect(),
        cfg.appear,
    )?;
    let entry_play: u16 = read_out_u16(&mut a, enter, PLAY_OUT)?;
    let entry_token: u16 = read_out_u16(&mut a, enter, TOKEN_OUT)?;
    let entry_open: u16 = read_out_u16(&mut a, enter, OPEN_OUT)?;
    let exit_play: u16 = read_out_u16(&mut a, exit, PLAY_OUT)?;
    let exit_token: u16 = read_out_u16(&mut a, exit, TOKEN_OUT)?;
    let exit_open: u16 = read_out_u16(&mut a, exit, OPEN_OUT)?;
    let (drive_el, drive_out): (usize, i16) = source(&a, appear, "IsDrive")?;
    if drive_el != enter || drive_out != entry_play as i16 {
        return Err(Error::Format("dungeon fixes: lizalfos appear flag is not driven by the entry door"));
    }
    let entry_u16: u16 = u16::try_from(enter).map_err(|_| Error::Format("dungeon fixes: entry index too large"))?;
    let spawn_latch: usize = one(
        a.find_els(LOCK)
            .into_iter()
            .filter(|&i| {
                multi_slots(&a, i)
                    .ok()
                    .is_some_and(|s| s.into_iter().any(|j| entry(&a, j).ok() == Some((entry_u16, entry_play))))
            })
            .collect(),
        "lizalfos spawn latch",
    )?;
    let spawn_before: Vec<(u16, u16)> = multi_slots(&a, spawn_latch)?.into_iter().map(|j| entry(&a, j)).collect::<Res<Vec<_>>>()?;
    let (counter_gate, room_term): (usize, Option<(u16, u16)>) = if cfg.room_latch {
        let latch_reset: usize = one(a.find_els(LATCH_RESET), "lizalfos counter latch")?;
        let (counter_and, _): (usize, i16) = source(&a, latch_reset, "Bool")?;
        if a.el_name(counter_and) != AND {
            return Err(Error::Format("dungeon fixes: lizalfos counter gate is not an AND gate"));
        }
        let counter_before: Vec<(u16, u16)> = multi_slots(&a, counter_and)?.into_iter().map(|j| entry(&a, j)).collect::<Res<Vec<_>>>()?;
        let room_terms: Vec<(u16, u16)> = counter_before
            .iter()
            .copied()
            .filter(|&x| x != (entry_u16, entry_token) && x != (entry_u16, entry_open))
            .collect();
        if counter_before.len() != 3 || room_terms.len() != 1 {
            return Err(Error::Format("dungeon fixes: lizalfos counter gate inputs differ from expected"));
        }
        (counter_and, Some(room_terms[0]))
    } else {
        let latch: usize = one(a.find_els(AND_LATCH), "lizalfos counter latch")?;
        let counter_before: Vec<(u16, u16)> = multi_slots(&a, latch)?.into_iter().map(|j| entry(&a, j)).collect::<Res<Vec<_>>>()?;
        let has_token: bool = counter_before.contains(&(entry_u16, entry_token));
        let has_open: bool = counter_before.contains(&(entry_u16, entry_open));
        if counter_before.len() != 2 || !has_token || !has_open {
            return Err(Error::Format("dungeon fixes: lizalfos counter latch inputs differ from expected"));
        }
        (latch, None)
    };
    let seed_play: String = format!("{} play", cfg.seed);
    let seed_entry_bar: String = format!("{} entry bar", cfg.seed);
    let seed_exit_bar: String = format!("{} exit bar", cfg.seed);
    let seed_either_bar: String = format!("{} either bar", cfg.seed);
    let or_play: usize = gc::multi_node(&mut a, OR, &seed_play, &[(enter, entry_play), (exit, exit_play)])?;
    let or_play_true: u16 = read_out_u16(&mut a, or_play, "True")?;
    let and_entry: usize = gc::multi_node(&mut a, AND, &seed_entry_bar, &[(enter, entry_token), (enter, entry_open)])?;
    let and_entry_true: u16 = read_out_u16(&mut a, and_entry, "True")?;
    let and_exit: usize = gc::multi_node(&mut a, AND, &seed_exit_bar, &[(exit, exit_token), (exit, exit_open)])?;
    let and_exit_true: u16 = read_out_u16(&mut a, and_exit, "True")?;
    let or_bar: usize = gc::multi_node(&mut a, OR, &seed_either_bar, &[(and_entry, and_entry_true), (and_exit, and_exit_true)])?;
    let or_bar_true: u16 = read_out_u16(&mut a, or_bar, "True")?;
    a.force_bool(appear, "IsDrive", false)?;
    a.link_bool(appear, "IsDrive", or_play as i16, or_play_true as i16)?;
    let spawn_after: Vec<(usize, u16)> = spawn_before
        .into_iter()
        .map(|(e, o)| if (e, o) == (entry_u16, entry_play) { (or_play, or_play_true) } else { (e as usize, o) })
        .collect();
    set_multi(&mut a, spawn_latch, &spawn_after)?;
    match room_term {
        Some((room_el, room_out)) => set_multi(&mut a, counter_gate, &[(or_bar, or_bar_true), (room_el as usize, room_out)])?,
        None => set_multi(&mut a, counter_gate, &[(or_bar, or_bar_true), (or_bar, or_bar_true)])?,
    }
    let bad: Vec<String> = au(&a);
    if !bad.is_empty() {
        return Err(Error::Msg(format!("dungeon fixes: {} failed audit: {}", cfg.path, bad.join(", "))));
    }
    let bytes: Vec<u8> = a.write()?;
    let check: Ainb = Ainb::parse(&bytes)?;
    if source(&check, appear, "IsDrive")? != (or_play, or_play_true as i16) {
        return Err(Error::Format("dungeon fixes: lizalfos module does not read back"));
    }
    Ok(bytes)
}

pub fn patch_upper_lizalfos(raw: &[u8]) -> Res<Vec<u8>> {
    patch_lizalfos_room(raw, &UPPER_CFG)
}

pub fn patch_lower_lizalfos(raw: &[u8]) -> Res<Vec<u8>> {
    patch_lizalfos_room(raw, &LOWER_CFG)
}

/// Stages every fix into `late`, reading files the build already wrote from `work`.
pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &Path) -> Res<()> {
    late.push(crate::staging::with_staged(work, |have| crate::qol::edit_plain(rf, have, BOW_ROOM, patch_bow_room))?);
    late.push(crate::staging::with_staged(work, |have| crate::qol::edit_plain(rf, have, UPPER_LIZALFOS, patch_upper_lizalfos))?);
    late.push(crate::staging::with_staged(work, |have| crate::qol::edit_plain(rf, have, LOWER_LIZALFOS, patch_lower_lizalfos))?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dump() -> Option<std::path::PathBuf> {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if p.is_dir() {
            Some(p)
        } else {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            None
        }
    }

    fn lock_inputs(a: &Ainb) -> Vec<(u16, u16)> {
        let shutter: usize = a.find_els(SHUTTER)[0];
        let (lock, out) = source(a, shutter, LOCK_IN).unwrap();
        assert_eq!((a.el_name(lock), out), (LOCK, 0), "the lock reads the OR's False output");
        multi_slots(a, lock).unwrap().into_iter().map(|j| entry(a, j).unwrap()).collect()
    }

    #[test]
    fn the_bow_room_lock_reads_the_stalfos_clear_instead_of_the_eye_focus() {
        let Some(root) = dump() else {
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(BOW_ROOM).unwrap();
        let a: Ainb = Ainb::parse(&raw).unwrap();
        assert_eq!(a.write().unwrap(), raw);
        let before: Vec<(u16, u16)> = lock_inputs(&a);
        assert!(before.iter().any(|(e, _)| a.el_name(*e as usize) == FOCUS));
        let out: Vec<u8> = patch_bow_room(&raw).unwrap();
        assert_eq!(out.len(), raw.len());
        let diff: usize = (0..raw.len()).filter(|&i| raw[i] != out[i]).count();
        assert!((1..=4).contains(&diff), "{diff} bytes changed");
        let b: Ainb = Ainb::parse(&out).unwrap();
        let after: Vec<(u16, u16)> = lock_inputs(&b);
        assert!(!after.iter().any(|(e, _)| b.el_name(*e as usize) == FOCUS));
        // The new input is the OR of the chest-appeared flag and the chest event, which the
        // Stalfos clear drives: the same gate the eye switch waits for.
        let (cleared, out_ix): (u16, u16) = *after.iter().find(|x| !before.contains(x)).unwrap();
        assert_eq!((b.el_name(cleared as usize), out_ix), ("OperateOR", 1));
        let reads: Vec<String> = multi_slots(&b, cleared as usize).unwrap().into_iter().map(|j| b.el_name(entry(&b, j).unwrap().0 as usize).to_string()).collect();
        assert!(reads.iter().any(|n| n == "HoldGameDataGetBoolSimple"), "{reads:?}");
        assert!(reads.iter().any(|n| n.starts_with("Gimmick_TreasureBoxAppear")), "{reads:?}");
        // Everything that kept the door shut but the focus is still read.
        assert!(before.iter().filter(|(e, _)| a.el_name(*e as usize) != FOCUS).all(|x| after.contains(x)));
        assert!(patch_bow_room(&out).is_err(), "a second run must refuse");
    }

    fn check_lizalfos_room(cfg: &LizalfosRoom, module_name: &str) {
        let Some(root) = dump() else {
            return;
        };
        let rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read(cfg.path).unwrap();
        let orig: Ainb = Ainb::parse(&raw).unwrap();
        assert_eq!(orig.write().unwrap(), raw);
        let out: Vec<u8> = patch_lizalfos_room(&raw, cfg).unwrap();
        let b: Ainb = Ainb::parse(&out).unwrap();
        assert!(au(&b).is_empty(), "{:?}", au(&b));
        assert_eq!(b.write().unwrap(), out);
        let enter: usize = find_inst(&b, cfg.entry).unwrap();
        let exit: usize = find_inst(&b, cfg.exit).unwrap();
        for name in [PLAY_OUT, TOKEN_OUT, OPEN_OUT] {
            let mut copy: Ainb = b.clone();
            let ix: usize = copy.read_out(exit, BOOL, name).unwrap() as usize;
            let w: u32 = b.out_word(exit, BOOL, ix).unwrap();
            assert_ne!(w & crate::ainb::build::LINKED, 0, "exit {name} missing LINKED bit");
        }
        let appear: usize = one(
            b.find_els(SET_BOOL)
                .into_iter()
                .filter(|&i| input_str(&b, i, "GameDataNameBool") == Some(cfg.appear))
                .collect(),
            cfg.appear,
        )
        .unwrap();
        let (or_play, or_play_out): (usize, i16) = source(&b, appear, "IsDrive").unwrap();
        assert_eq!((b.el_name(or_play), or_play_out), (OR, 1));
        let play_srcs: Vec<(u16, u16)> = gc::multi_of(&b, or_play);
        assert!(play_srcs.iter().any(|&(e, _)| e as usize == enter));
        assert!(play_srcs.iter().any(|&(e, _)| e as usize == exit));
        let counter_gate: usize = if cfg.room_latch {
            let latch_reset: usize = one(b.find_els(LATCH_RESET), "counter latch").unwrap();
            source(&b, latch_reset, "Bool").unwrap().0
        } else {
            one(b.find_els(AND_LATCH), "counter latch").unwrap()
        };
        let counter_srcs: Vec<(u16, u16)> = gc::multi_of(&b, counter_gate);
        assert_eq!(counter_srcs.len(), 2);
        let or_bar: usize = counter_srcs[0].0 as usize;
        assert_eq!(b.el_name(or_bar), OR);
        let bar_arms: Vec<(u16, u16)> = gc::multi_of(&b, or_bar);
        assert_eq!(bar_arms.len(), 2);
        let arm_els: Vec<Vec<usize>> = bar_arms
            .iter()
            .map(|&(e, _)| gc::multi_of(&b, e as usize).into_iter().map(|(x, _)| x as usize).collect())
            .collect();
        assert_eq!(arm_els, vec![vec![enter, enter], vec![exit, exit]]);
        assert!(patch_lizalfos_room(&out, cfg).is_err(), "a second run must refuse");
        let mut a: Ainb = Ainb::parse(&out).unwrap();
        let doors: Vec<crate::difficulty::enemy_shutters::Entry> = crate::difficulty::enemy_shutters::doors().unwrap();
        let shutter_entry: &crate::difficulty::enemy_shutters::Entry = doors.iter().find(|e| e.module == module_name).unwrap();
        let wired: usize = crate::difficulty::enemy_shutters::wire(&mut a, shutter_entry, &[String::from("Lizalfos")]).unwrap();
        assert!(wired >= 1);
        assert!(au(&a).is_empty(), "{:?}", au(&a));
        let final_bytes: Vec<u8> = a.write().unwrap();
        assert_eq!(Ainb::parse(&final_bytes).unwrap().write().unwrap(), final_bytes);
    }

    #[test]
    fn upper_lizalfos_triggers_spawn_and_bars_from_either_door() {
        check_lizalfos_room(&UPPER_CFG, "Gimmick_DodongoCavern_MiddleBoss02_6dee");
    }

    #[test]
    fn lower_lizalfos_triggers_spawn_and_bars_from_either_door() {
        check_lizalfos_room(&LOWER_CFG, "Gimmick_DodongoCavern_MiddleBoss01_2807");
    }
}
