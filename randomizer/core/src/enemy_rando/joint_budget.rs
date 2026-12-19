use std::collections::{BTreeMap as Tree, HashMap as Map};

use crate::enemy_rando::data::{self as ed, Age, Data};
use crate::enemy_rando::plan::{ages, near_sq, present, Pick};
use crate::error::{Error as E, Res};

pub(crate) const JOINT_BUDGET: u32 = 2_500;
pub(crate) const JOINT_RADIUS_SQ: f64 = 130.0 * 130.0;

type Pt = ([f64; 3], u32, u32);

pub(crate) struct Joints<'a> {
    pts: Tree<(&'a str, u8), Vec<Pt>>,
}

pub(crate) fn cost(d: &Data, kind: &str, at: &str) -> Res<u32> {
    d.kind(kind).map(|k| k.joint_count).ok_or_else(|| E::Msg(format!("joint budget: {kind} at {at} is not in {}", ed::KINDS_FILE)))
}

impl<'a> Joints<'a> {
    pub(crate) fn of(d: &'a Data) -> Res<Joints<'a>> {
        Joints::after(d, &[])
    }

    pub(crate) fn after(d: &'a Data, picks: &[Pick]) -> Res<Joints<'a>> {
        let to: Map<&str, &str> = picks.iter().map(|k| (k.id.as_str(), k.to.as_str())).collect();
        let mut out: Joints<'a> = Joints { pts: Tree::new() };
        for (_, p) in present(d) {
            let k: &str = to.get(p.id.as_str()).copied().unwrap_or(p.kind.as_str());
            out.put(p.map.as_str(), p.age, p.pos, cost(d, k, &p.id)?);
        }
        Ok(out)
    }

    pub(crate) fn fits(&self, map: &'a str, age: Age, pos: [f64; 3], cost: u32) -> bool {
        if cost == 0 {
            return true;
        }
        ages(age).iter().all(|g| {
            let v: &[Pt] = self.pts.get(&(map, *g)).map_or(&[], |v| v.as_slice());
            let mut s: u32 = cost;
            for &(q, c, t) in v {
                if near_sq(q, pos) <= JOINT_RADIUS_SQ {
                    if t + cost > JOINT_BUDGET {
                        return false;
                    }
                    s += c;
                }
            }
            s <= JOINT_BUDGET
        })
    }

    pub(crate) fn put(&mut self, map: &'a str, age: Age, pos: [f64; 3], cost: u32) {
        for g in ages(age) {
            let v: &mut Vec<Pt> = self.pts.entry((map, *g)).or_default();
            let mut n: u32 = cost;
            for (q, c, t) in v.iter_mut() {
                if near_sq(*q, pos) <= JOINT_RADIUS_SQ {
                    *t += cost;
                    n += *c;
                }
            }
            v.push((pos, cost, n));
        }
    }

    pub(crate) fn swap(&mut self, map: &'a str, age: Age, pos: [f64; 3], old_cost: u32, new_cost: u32) -> Res<()> {
        for g in ages(age) {
            let v: &mut Vec<Pt> = self.pts.get_mut(&(map, *g)).ok_or_else(|| E::Msg(format!("joint budget: no enemy reserved on {map} age {g} to swap")))?;
            let i: usize = v
                .iter()
                .position(|&(q, c, _)| q == pos && c == old_cost)
                .ok_or_else(|| E::Msg(format!("joint budget: no enemy of cost {old_cost} reserved at {pos:?} on {map} age {g} to swap")))?;
            v[i].1 = new_cost;
            for (q, _, t) in v.iter_mut() {
                if near_sq(*q, pos) <= JOINT_RADIUS_SQ {
                    *t = *t + new_cost - old_cost;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn over(&self) -> Vec<(&'a str, u8, [f64; 3], u32)> {
        let mut out: Vec<(&'a str, u8, [f64; 3], u32)> = Vec::new();
        for (&(m, g), v) in &self.pts {
            for &(q, _, t) in v {
                if t > JOINT_BUDGET {
                    out.push((m, g, q, t));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemy_rando::data::Placement;

    const M: &str = "M";
    const O: [f64; 3] = [0.0, 0.0, 0.0];

    fn dead_hand() -> u32 {
        ed::data().unwrap().kind("Enemy_DeadHand").unwrap().joint_count
    }

    fn empty() -> Joints<'static> {
        Joints { pts: Tree::new() }
    }

    fn at(x: f64) -> [f64; 3] {
        [x, 0.0, 0.0]
    }

    #[test]
    fn feat_two_dead_hands_ten_metres_apart_fit() {
        let mut j: Joints = empty();
        let c: u32 = dead_hand();
        assert_eq!(c, 117);
        assert!(j.fits(M, Age::Adult, O, c));
        j.put(M, Age::Adult, O, c);
        assert!(j.fits(M, Age::Adult, at(10.0), c));
        j.put(M, Age::Adult, at(10.0), c);
        assert!(j.over().is_empty());
    }

    #[test]
    fn feat_twenty_two_dead_hands_at_one_point_do_not_fit() {
        let mut j: Joints = empty();
        let c: u32 = dead_hand();
        for n in 0..21 {
            assert!(j.fits(M, Age::Adult, O, c), "{n}");
            j.put(M, Age::Adult, O, c);
        }
        assert!(!j.fits(M, Age::Adult, O, c));
        assert!(!j.fits(M, Age::Adult, at(129.9), c));
        j.put(M, Age::Adult, O, c);
        let o: Vec<(&str, u8, [f64; 3], u32)> = j.over();
        assert_eq!(o.len(), 22);
        assert!(o.iter().all(|&(m, g, q, t)| m == M && g == 1 && q == O && t == 22 * c));
    }

    #[test]
    fn feat_a_spot_131_metres_away_is_unaffected() {
        let mut j: Joints = empty();
        j.put(M, Age::Adult, O, JOINT_BUDGET);
        assert!(!j.fits(M, Age::Adult, at(130.0), 1));
        assert!(j.fits(M, Age::Adult, at(131.0), JOINT_BUDGET));
        assert!(j.fits("N", Age::Adult, O, JOINT_BUDGET));
    }

    #[test]
    fn feat_a_spot_in_a_full_neighbours_circle_is_refused() {
        let mut j: Joints = empty();
        let c: u32 = dead_hand();
        j.put(M, Age::Adult, O, c);
        j.put(M, Age::Adult, at(-100.0), JOINT_BUDGET - c - 50);
        assert!(j.fits(M, Age::Adult, at(120.0), 50));
        assert!(!j.fits(M, Age::Adult, at(120.0), c));
        assert!(j.fits(M, Age::Adult, at(131.0), c));
    }

    #[test]
    fn feat_a_spot_between_two_neighbours_counts_both() {
        let mut j: Joints = empty();
        j.put(M, Age::Adult, at(-100.0), 1_300);
        j.put(M, Age::Adult, at(100.0), 1_200);
        assert!(j.fits(M, Age::Adult, O, 0));
        assert!(!j.fits(M, Age::Adult, O, 1));
        assert!(j.fits(M, Age::Adult, at(-100.0), 1_200));
    }

    #[test]
    fn feat_a_swap_gives_back_the_old_cost() {
        let mut j: Joints = empty();
        let c: u32 = dead_hand();
        j.put(M, Age::Adult, O, JOINT_BUDGET - 10);
        j.put(M, Age::Adult, at(50.0), 5);
        assert!(!j.fits(M, Age::Adult, at(100.0), c));
        j.swap(M, Age::Adult, O, JOINT_BUDGET - 10, 5).unwrap();
        assert!(j.fits(M, Age::Adult, at(100.0), c));
        j.swap(M, Age::Adult, at(50.0), 5, JOINT_BUDGET + 1).unwrap();
        let o: Vec<(&str, u8, [f64; 3], u32)> = j.over();
        assert_eq!(o, vec![(M, 1, O, JOINT_BUDGET + 6), (M, 1, at(50.0), JOINT_BUDGET + 6)]);
        assert!(j.swap(M, Age::Adult, at(1.0), 5, 0).is_err());
        assert!(j.swap(M, Age::Child, O, 5, 0).is_err());
    }

    #[test]
    fn feat_a_kind_with_no_joints_always_fits() {
        let mut j: Joints = empty();
        j.put(M, Age::Both, O, JOINT_BUDGET + 500);
        assert!(j.fits(M, Age::Both, O, 0));
        assert!(!j.fits(M, Age::Both, O, 1));
    }

    #[test]
    fn feat_an_enemy_of_both_ages_counts_in_both() {
        let mut j: Joints = empty();
        let c: u32 = dead_hand();
        j.put(M, Age::Both, O, JOINT_BUDGET - 100);
        assert!(!j.fits(M, Age::Child, O, c));
        assert!(!j.fits(M, Age::Adult, O, c));
        j.put(M, Age::Child, at(200.0), JOINT_BUDGET);
        assert!(j.fits(M, Age::Adult, at(200.0), c));
        assert!(!j.fits(M, Age::Both, at(200.0), c));
    }

    #[test]
    fn feat_every_vanilla_enemy_is_reserved_at_its_kind_cost() {
        let real: &Data = ed::data().unwrap();
        let p: &Placement = real.placements.iter().find(|p| p.kind == "Enemy_DeadHand" && p.age == Age::Both).unwrap();
        let c: u32 = dead_hand();
        let mut d: Data = Data::default();
        d.kinds = real.kinds.clone();
        d.placements.push(p.clone());
        let mut q: Placement = p.clone();
        q.pos[0] += 10.0;
        d.placements.push(q);
        let j: Joints = Joints::of(&d).unwrap();
        for a in [Age::Child, Age::Adult] {
            assert!(j.fits(&p.map, a, p.pos, JOINT_BUDGET - 2 * c));
            assert!(!j.fits(&p.map, a, p.pos, JOINT_BUDGET - 2 * c + 1));
        }
        d.placements[1].kind = "Enemy_NotAKind".to_string();
        let e: String = Joints::of(&d).err().unwrap().to_string();
        assert!(e.contains("Enemy_NotAKind"), "{e}");
    }
}
