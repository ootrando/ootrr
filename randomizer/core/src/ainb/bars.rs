use super::{Ainb, Input};
use crate::error::{Error, Res};

const BOOL: usize = 1;
pub const ERR_SHUTTER: &str = "ainb bars: expected one shutter element";
pub const ERR_INPUT: &str = "ainb bars: the shutter has no matching input";
pub const ERR_NOT_HIDDEN: &str = "ainb bars: the shutter input is not a constant true";

fn flip_const_true(a: &mut Ainb, el: usize, input: &str) -> Res<bool> {
    let g: usize = a.find_in(el, BOOL, input).ok_or(Error::Format(ERR_INPUT))?;
    let x: Input = a.input(BOOL, g).ok_or(Error::Format("ainb bars: input out of range"))?;
    if x.src != -1 || x.val != 1u32.to_le_bytes() {
        return Ok(false);
    }
    a.force_bool(el, input, false)?;
    Ok(true)
}

pub fn show(a: &mut Ainb, el: &str, input: &str) -> Res<()> {
    let [door] = a.find_els(el)[..] else {
        return Err(Error::Format(ERR_SHUTTER));
    };
    if !flip_const_true(a, door, input)? {
        return Err(Error::Format(ERR_NOT_HIDDEN));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ainb::audit;
    use crate::ainb::build::Spec;
    use crate::ainb::grow::CONST as GROW_CONST;
    use crate::ainb::tests::synth;

    fn flag(v: bool) -> Vec<u8> {
        u32::from(v).to_le_bytes().to_vec()
    }

    #[test]
    fn show_flips_single_exact_shutter_input_and_refuses_missing_multiple_linked_or_false() {
        let sh: &str = "DungeonSwitchShutterWithLockSet_3b94.logic.module";
        let mut a: Ainb = synth();
        let q: usize = a.add_node(&Spec::query("HoldGameDataGetBoolSimple", "bars#q").out(1, "Bool")).unwrap();
        let d: usize = a
            .add_node(
                &Spec::node(sh, "bars#d")
                    .constant(1, "InvalidLatticeMinusZ", flag(false))
                    .constant(1, "InvalidLatticePlusZ", flag(true))
                    .linked(1, "LockPlusZ", q, 0),
            )
            .unwrap();
        show(&mut a, sh, "InvalidLatticePlusZ").unwrap();
        let x: Input = a.input(BOOL, a.find_in(d, BOOL, "InvalidLatticePlusZ").unwrap()).unwrap();
        assert_eq!((x.src, x.flags, x.val), (-1, GROW_CONST, flag(false)));
        assert!(audit(&a).is_empty());
        let b: Vec<u8> = a.write().unwrap();
        let mut c: Ainb = Ainb::parse(&b).unwrap();
        assert_eq!(c.write().unwrap(), b);
        assert!(matches!(show(&mut c, sh, "InvalidLatticePlusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert!(matches!(show(&mut c, sh, "InvalidLatticeMinusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert!(matches!(show(&mut c, sh, "LockPlusZ"), Err(Error::Format(ERR_NOT_HIDDEN))));
        assert_eq!(c.input(BOOL, c.find_in(d, BOOL, "LockPlusZ").unwrap()).unwrap().src, q as i16);
        assert!(matches!(show(&mut c, sh, "MissingInput"), Err(Error::Format(ERR_INPUT))));
        assert!(matches!(show(&mut c, "MissingShutter", "InvalidLatticePlusZ"), Err(Error::Format(ERR_SHUTTER))));
        c.add_node(&Spec::node(sh, "bars#d2").constant(1, "InvalidLatticePlusZ", flag(true))).unwrap();
        assert!(matches!(show(&mut c, sh, "InvalidLatticePlusZ"), Err(Error::Format(ERR_SHUTTER))));
    }
}
