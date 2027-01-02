use super::chains::unbusy;
use super::feints::{counter, timed};
use super::poe::add_modc;
use super::steer::{bank_to_target, f32_le, live_target, private_leaf, VEC3};
use super::*;

const CALC_RETREAT: &str = "QueryKeeseCalcTargetPosAfterAttack";
const RETREAT_HEIGHT: f32 = 3.0;
const RETREAT_WALL_MARGIN: f32 = 1.0;
const PICK_SPEED: &str = "QuerySelectF32ByBool";
const SET_SPEED: &str = "ExecutePhysicsCctSetForwardSpeedMps";

pub(super) struct Retreat {
    pub speed: f32,
    pub distance: f32,
    pub frames: i32,
}

pub(super) struct Orbit {
    pub module: String,
    pub pose: String,
    pub frames: i32,
}

fn capped(a: &mut Ainb, seed: &str, frames: i32, step: usize) -> Res<usize> {
    let cap: usize = a.add_node(&counter(&format!("{seed} timer"), frames as f32))?;
    let free: usize = a.add_node(&unbusy(&format!("{seed} unbusy"), step))?;
    a.add_node(&timed(&format!("{seed} timed"), &[cap, free]))
}

pub(super) fn can_retreat(a: &Ainb, step: usize) -> bool {
    a.params[step].group(2).is_empty()
        && a.prop_f32(step, "SpeedMps").is_some()
        && a.find_in(step, BOOL, "IsUseOverrideTargetPos").is_some()
        && a.find_in(step, VEC3, "OverrideTargetPos").is_some()
}

pub(super) fn retreat_step(a: &mut Ainb, step: usize, seed: &str, r: &Retreat) -> Res<usize> {
    let target: usize = live_target(a, &format!("{seed} target"))?;
    let away: usize = a.add_node(
        &super::steer::query(CALC_RETREAT, &format!("{seed} destination"))
            .prop(1, "IsEnableCeilingCheck ", hook::flag(true))
            .prop(1, "IsOverwriteHeight", hook::flag(true))
            .prop(1, "OutputOnlyOnEnter", hook::flag(true))
            .prop(2, "OverwriteHeight", f32_le(RETREAT_HEIGHT))
            .constant(2, "CheckDistanceToTarget", f32_le(r.distance))
            .constant(2, "PermissionDistanceToTarget", f32_le(r.distance))
            .constant(2, "WallMargin", f32_le(RETREAT_WALL_MARGIN))
            .idle(VEC3, "BattleTargetPos", vec![0; 12])
            .spare(VEC3, "TargetPos"),
    )?;
    a.feed(away, VEC3, "BattleTargetPos", target, "LastUpdatedPos")?;
    let fly: usize = private_leaf(a, step, &format!("{seed} flight"))?;
    a.pin_prop_f32(fly, "SpeedMps", r.speed)?;
    a.force_bool(fly, "IsUseOverrideTargetPos", true)?;
    a.feed(fly, VEC3, "OverrideTargetPos", away, "TargetPos")?;
    capped(a, seed, r.frames, fly)
}

fn patch_orbit(a: &mut Ainb, seed: &str, speed: f32) -> Res<bool> {
    let picks: Vec<usize> = a.find_els(PICK_SPEED);
    let drives: Vec<usize> = a.find_els(SET_SPEED);
    let (&[pick], &[drive]) = (picks.as_slice(), drives.as_slice()) else {
        return Ok(false);
    };
    let (par, _): (usize, usize) = a.parent_of(drive)?;
    if a.el_type(par) != hook::PARALLEL {
        return Ok(false);
    }
    a.force_f32(pick, "B", speed)?;
    let bank: usize = bank_to_target(a, seed)?;
    let first: Plug = a.params[par].group(2).first().cloned().ok_or(E::Format("The orbit module has an empty movement node"))?;
    let end: usize = a.params[par].group(2).len();
    a.params[par].add_plug(2, end, Plug { a: bank as u32, b: first.b, extra: vec![0; first.extra.len()] })?;
    Ok(true)
}

pub(super) fn orbit_module(es: &[Entry], rf: &mut Romfs, n: &Names, st: &mut State, module: &str, tag: &str, speed: f32) -> Result<Option<String>, Fail> {
    copy_module(es, rf, n, st, module, tag, |a| patch_orbit(a, &format!("{} orbit {tag}", n.enemy), speed))
}

pub(super) fn copy_module(
    es: &[Entry],
    rf: &mut Romfs,
    n: &Names,
    st: &mut State,
    module: &str,
    tag: &str,
    patch: impl FnOnce(&mut Ainb) -> Res<bool>,
) -> Result<Option<String>, Fail> {
    let old: String = format!("{AI_DIR}{module}.ainb");
    let mut a: Ainb = match st.ainbs.get(&old) {
        Some((_, a)) => a.clone(),
        None => match es.iter().find(|e| e.name == old) {
            Some(e) => Ainb::parse(&e.data)?,
            None => {
                let global: Vec<Entry> = read_global(rf, st)?;
                let Some(e) = global.iter().find(|e| e.name == old) else {
                    return Ok(None);
                };
                st.add_peer(e.name.clone(), e.data.len());
                Ainb::parse(&e.data)?
            }
        },
    };
    if !patch(&mut a)? {
        return Ok(None);
    }
    let own: String = n.ainb_new(&old);
    let (head, rest): (&str, &str) = file(&own).split_once('.').ok_or(E::Format("The copied module has no file ending"))?;
    let path: String = format!("{AI_DIR}{head}_{tag}.{rest}");
    if st.ainbs.contains_key(&path) || es.iter().any(|e| e.name == path) {
        return Ok(None);
    }
    st.ainbs.insert(path.clone(), (path.clone(), a));
    Ok(Some(path))
}

pub(super) fn orbit_step(a: &mut Ainb, step: usize, seed: &str, o: &Orbit) -> Res<usize> {
    let circle: usize = private_leaf(a, step, &format!("{seed} flight"))?;
    rename(a, circle, stem(&o.module));
    a.set_prop_str(circle, "ASCommand", &o.pose)?;
    if !files(a).contains(&file(&o.module)) {
        add_modc(a, file(&o.module))?;
    }
    capped(a, seed, o.frames, circle)
}
