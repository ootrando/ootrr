use crate::ainb::build::{Spec, QUERY};
use crate::ainb::{audit, Ainb};
use crate::error::{Error as E, Res};

pub const SP_NONE_PATH: &str = "AI/Player.sp.scheduler.none.module.ainb";

const GET_BOOL: &str = "QueryGetNonStructGameDataBool";
const CHILDHOOD: &str = "Sequence_IsChildhood";
const SHOOT_STATE: &str = "QueryShooterIsShootableState";
const SP_NONE_SEL: &str = "SelectorPlayerSpSchedulerNone";
const BOOM_TAG: &str = "OOTRRAdultBoomCatch";

const S32: usize = 0;
const BOOL: usize = 1;
const STR: usize = 3;
const BOOL_SELECTOR: u16 = 7;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path as P;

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
}
