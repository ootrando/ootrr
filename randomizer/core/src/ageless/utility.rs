use std::path::Path as P;

use crate::ainb::build::{Spec, LINKED, QUERY};
use crate::ainb::{audit, Ainb, Input};
use crate::error::{Error as E, Res};
use crate::romfs::Romfs;
use crate::staging::{edit_staged, Out};

pub const SP_NONE_PATH: &str = "AI/Player.sp.scheduler.none.module.ainb";
pub const SILVER_BLOCK_LOGIC: &str = "Logic/Gimmick_Push_Move_92_43d0.logic.module.ainb";

const GET_BOOL: &str = "QueryGetNonStructGameDataBool";
const CHILDHOOD: &str = "Sequence_IsChildhood";
const SHOOT_STATE: &str = "QueryShooterIsShootableState";
const SP_NONE_SEL: &str = "SelectorPlayerSpSchedulerNone";
const BOOM_TAG: &str = "OOTRRAdultBoomCatch";
const MOVABLE_BOX: &str = "ActorLogicMovableBox";
const FORCE_ON_STATE: &str = "ForceOnState";
const GAME_DATA: &str = "GameData";
const BOOL_MULTI: &str = "BoolMulti";

const S32: usize = 0;
const BOOL: usize = 1;
const STR: usize = 3;
const BOOL_SELECTOR: u16 = 7;
const MODULE_BOOL_IN: u16 = 104;

const STATE_STATIONARY: i32 = 3;

fn yes(b: bool) -> Vec<u8> {
    vec![b as u8, 0, 0, 0]
}

fn int(v: i32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn text(a: &mut Ainb, s: &str) -> Vec<u8> {
    a.pool.add(s).to_le_bytes().to_vec()
}

fn selector(a: &mut Ainb, seed: &str, src: usize, yes_el: usize, no_el: usize) -> Res<usize> {
    let mut s: Spec = Spec::composite(BOOL_SELECTOR, seed)
        .prop(S32, "CalculateTiming", int(0))
        .prop(BOOL, "ChildFrameSync", yes(false))
        .prop(BOOL, "InputValue", yes(false))
        .prop(BOOL, "IsNoSelectWhenChildBusy", yes(false))
        .linked(BOOL, "Input", src, 0)
        .kid(yes_el, "True")
        .kid(no_el, "False");
    s.link_extra = 8;
    a.add_node(&s)
}

fn get_bool(a: &mut Ainb, seed: &str, name: &str) -> Res<usize> {
    let v: Vec<u8> = text(a, name);
    let mut s: Spec = Spec::node(GET_BOOL, seed)
        .prop(BOOL, "DispError", yes(true))
        .prop(BOOL, "OutputOnlyOnEnter", yes(false))
        .idle(S32, "GameDataIndex", int(-1))
        .idle(BOOL, "IsDirect", yes(false))
        .constant(STR, "GameDataFullName", v)
        .out(BOOL, "Value");
    s.role = QUERY;
    a.add_node(&s)
}

pub fn patch_sp_none_for_boomerang(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    if a.pool.find("Weapon_Boomerang").is_some() {
        return Err(E::Format("ageless boomerang: sp scheduler already carries adult catch"));
    }
    let sel: usize = match a.find_els(SP_NONE_SEL).as_slice() {
        [i] => *i,
        _ => return Err(E::Format("ageless boomerang: sp scheduler lacks SelectorPlayerSpSchedulerNone")),
    };
    let b: usize = a.params[sel].pl[2][1] as usize;
    let none_pos: usize = a.params[sel]
        .group(2)
        .iter()
        .position(|p| a.s(p.b) == "None")
        .map(|j| b + j)
        .ok_or(E::Format("ageless boomerang: sp scheduler lacks None plug"))?;
    let catch_pos: usize = a.params[sel]
        .group(2)
        .iter()
        .position(|p| a.s(p.b) == "BoomerangCatch")
        .map(|j| b + j)
        .ok_or(E::Format("ageless boomerang: sp scheduler lacks BoomerangCatch plug"))?;
    let none_el: usize = a.params[sel].plugs[none_pos].a as usize;
    let catch_el: usize = a.params[sel].plugs[catch_pos].a as usize;

    let is_child: usize = get_bool(&mut a, &format!("{BOOM_TAG}#child"), CHILDHOOD)?;
    let boom_str: Vec<u8> = text(&mut a, "Weapon_Boomerang");
    let stationary: usize = a.add_node(
        &Spec::query(SHOOT_STATE, &format!("{BOOM_TAG}#stat"))
            .constant(S32, "ShootableState", int(STATE_STATIONARY))
            .constant(STR, "ActorName", boom_str)
            .out(BOOL, "Bool"),
    )?;
    let adult_pick: usize = selector(&mut a, &format!("{BOOM_TAG}#pick"), stationary, catch_el, none_el)?;
    let gated: usize = selector(&mut a, &format!("{BOOM_TAG}#gate"), is_child, none_el, adult_pick)?;
    a.params[sel].plugs[none_pos].a = gated as u32;

    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("ageless boomerang: sp scheduler audit: {}", bad.join(", "))));
    }
    a.write()
}

pub fn patch_silver_block_logic(raw: &[u8]) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let box_el: usize = match a.find_els(MOVABLE_BOX).as_slice() {
        [i] => *i,
        _ => return Err(E::Format("ageless strength: silver block logic lacks ActorLogicMovableBox")),
    };
    let gd_els: Vec<usize> = (0..a.els.len())
        .filter(|&i| {
            a.el_type(i) == MODULE_BOOL_IN
                && a.prop_str(i, "Name") == Some(GAME_DATA)
                && a.out_word(i, BOOL, 0).and_then(|w| a.pool.get(w & !LINKED)) == Some(BOOL_MULTI)
        })
        .collect();
    let gd_el: usize = match gd_els.as_slice() {
        [i] => *i,
        _ => return Err(E::Format("ageless strength: silver block logic lacks GameData BoolMulti input")),
    };
    let g: usize = a.find_in(box_el, BOOL, FORCE_ON_STATE).ok_or(E::Format("ageless strength: silver block lacks ForceOnState"))?;
    let cur: Input = a.input(BOOL, g).ok_or(E::Format("ageless strength: ForceOnState out of range"))?;
    if cur.src == gd_el as i16 {
        return Err(E::Format("ageless strength: silver block ForceOnState already bypasses age check"));
    }
    a.feed(box_el, BOOL, FORCE_ON_STATE, gd_el, BOOL_MULTI)?;
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("ageless strength: silver block logic audit: {}", bad.join(", "))));
    }
    a.write()
}

pub fn stage(rf: &mut Romfs, late: &mut Vec<Out>, work: &P, o: &super::Opts) -> Res<()> {
    if o.strength {
        edit_staged(rf, late, work, SILVER_BLOCK_LOGIC, false, patch_silver_block_logic)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boomerang_sp_none_audits_and_round_trips() {
        let Some(root_dir) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(P::new(&root_dir)).unwrap();
        let es: Vec<crate::sarc::Entry> = crate::sarc::parse(&rf.read_zs("Pack/Actor/Player_Child.pack.zs").unwrap()).unwrap();
        let sp_raw: &[u8] = &crate::sarc::get(&es, SP_NONE_PATH).unwrap().data;
        let sp_out: Vec<u8> = patch_sp_none_for_boomerang(sp_raw).unwrap();
        let sa: Ainb = Ainb::parse(&sp_out).unwrap();
        assert!(audit(&sa).is_empty(), "{:?}", audit(&sa));
        assert_eq!(sa.write().unwrap(), sp_out);
        assert!(patch_sp_none_for_boomerang(&sp_out).is_err());
    }

    #[test]
    fn silver_block_logic_audits_rewires_and_round_trips() {
        let Some(root_dir) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let rf: Romfs = Romfs::open(P::new(&root_dir)).unwrap();
        let raw: Vec<u8> = rf.read(SILVER_BLOCK_LOGIC).unwrap();
        let before: Ainb = Ainb::parse(&raw).unwrap();
        let box_el: usize = before.find_els(MOVABLE_BOX)[0];
        let g_before: usize = before.find_in(box_el, BOOL, FORCE_ON_STATE).unwrap();
        let in_before: Input = before.input(BOOL, g_before).unwrap();
        assert_eq!(before.el_name(in_before.src as usize), "OperateAND");

        let out: Vec<u8> = patch_silver_block_logic(&raw).unwrap();
        let after: Ainb = Ainb::parse(&out).unwrap();
        assert!(audit(&after).is_empty(), "{:?}", audit(&after));
        assert_eq!(after.write().unwrap(), out);

        let g_after: usize = after.find_in(box_el, BOOL, FORCE_ON_STATE).unwrap();
        let in_after: Input = after.input(BOOL, g_after).unwrap();
        assert_eq!(after.el_type(in_after.src as usize), MODULE_BOOL_IN);
        assert_eq!(after.prop_str(in_after.src as usize, "Name"), Some(GAME_DATA));
        assert_eq!(in_after.plug, 0);
        assert!(after.params[box_el].group(0).iter().any(|p| p.a == in_after.src as u32 && after.s(p.b) == FORCE_ON_STATE));
        assert!(!after.params[box_el].group(0).iter().any(|p| p.a == in_before.src as u32 && after.s(p.b) == FORCE_ON_STATE));
        assert!(patch_silver_block_logic(&out).is_err());
    }
}
