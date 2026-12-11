use crate::ainb::{audit, Ainb, Input};
use crate::enemy_rando::plan::Pick as Pk;
use crate::error::{Error as E, Res};
use crate::murmur::murmur3_32 as m32;
use crate::qol::Have as Hv;
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ot;

const BOOL: usize = 1;
const IN_BOOL: usize = 16;
const OUT_BOOL: usize = 4;
const SIMPLE: &str = "ActorLogicSimpleActor";
const FLAG_USED: u32 = 2 << 30;

const KEEP_INS: [&str; 3] = ["Logic_Create", "Logic_Delete", "RespawnTrigger"];

struct Rule {
    ainb: &'static str,
    node: &'static str,
    orig: &'static str,
    hashes: &'static [u64],
    ports: &'static [(i16, i16)],
    cut: &'static [i16],
}

const RULES: &[Rule] = &[
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_22_Prefab_84cd.logic.module.ainb",
        node: "ActorLogicDarkLink",
        orig: "Enemy_MiddleBoss_DarkLink",
        hashes: &[0x4974_2020_72be_aec6],
        ports: &[(0, 0), (3, 0), (2, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/Enemy_MiddleBoss_BigOcto_Prefab_076e.logic.module.ainb",
        node: "ActorLogicEnemyMiddleBossBigOcto",
        orig: "Enemy_MiddleBoss_BigOcto",
        hashes: &[0xe86c_b93b_c02d_b550],
        ports: &[(2, 0)],
        cut: &[5, 6],
    },
    Rule {
        ainb: "Logic/DeathMountainTrail_Child_Prefab_37f2.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Red",
        hashes: &[0x498f_0c19_6db7_b2d2, 0xba54_d3d3_81b6_9858, 0xd11a_f6a7_136a_7ebc, 0xfb00_1650_712f_186a],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/DeathMountainTrail_Adult_Prefab_8339.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Red",
        hashes: &[0xebeb_99f6_3bd0_6c13],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ZoraRiver_Child_Prefab_61ca.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x4bd7_8821_b2c2_9a99, 0xe3cd_1b69_d3e0_9e35],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_10_Prefab_5812.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x1f3a_866c_017d_bf42, 0xaddb_2f74_9646_fa73, 0xbb20_b521_e933_092a],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/WaterTemple_Level_Room_15_Prefab_692d.logic.module.ainb",
        node: "ActorLogicEnemyTektite",
        orig: "Enemy_Tektite_Blue",
        hashes: &[0x04a5_e7a5_4cfe_e0b2, 0xad38_cd02_1819_4092, 0xe793_836a_093c_ed12],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/InsideGanonCastle_Level_Room_10_Prefab_b27b.logic.module.ainb",
        node: "ActorLogicEnemyBubbleBase",
        orig: "Enemy_Bubble_Red",
        hashes: &[0xb290_1e4d_3fbf_876a, 0xbb92_cba0_597a_49ea],
        ports: &[(0, 0), (4, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/IceCavern_Level_Room_10_Prefab_de1c.logic.module.ainb",
        node: "ActorLogicEnemyKeese",
        orig: "Enemy_Keese",
        hashes: &[0x800a_538d_f91f_7f52, 0xa14e_10e3_40f1_34da],
        ports: &[(0, 0), (3, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/ForestTemple_Level_Room_23_Prefab_7e31.logic.module.ainb",
        node: "ActorLogicWallmaster",
        orig: "Enemy_Wallmaster",
        hashes: &[0x4d7e_4778_9c6f_2627],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
    Rule {
        ainb: "Logic/InsideGanonCastle_Level_Room_17_Prefab_396d.logic.module.ainb",
        node: "ActorLogicWallmaster",
        orig: "Enemy_Wallmaster",
        hashes: &[0x2a45_7ff5_1d69_5e73, 0x9360_737c_9b81_8fbd, 0xfb67_1b27_190c_be84],
        ports: &[(0, 0), (1, 1)],
        cut: &[],
    },
];

fn remove_bool_in(a: &mut Ainb, i: usize, name: &str) -> Res<bool> {
    let Some(g) = a.find_in(i, BOOL, name) else {
        return Ok(false);
    };
    let o: usize = g * IN_BOOL;
    a.ins[BOOL].drain(o..o + IN_BOOL);
    a.params[i].ioe[BOOL][1] -= 1;
    for j in i + 1..a.params.len() {
        a.params[j].ioe[BOOL][0] -= 1;
    }
    Ok(true)
}

fn set_simple_outs(a: &mut Ainb, i: usize, dead_used: bool, alive_used: bool) {
    let b: usize = a.params[i].ioe[BOOL][2] as usize;
    let old_n: usize = a.params[i].ioe[BOOL][3] as usize;
    let dead: u32 = a.pool.add("Dead") | if dead_used { FLAG_USED } else { 0 };
    let alive: u32 = a.pool.add("Logic_Alive") | if alive_used { FLAG_USED } else { 0 };
    let mut rep: Vec<u8> = Vec::with_capacity(2 * OUT_BOOL);
    rep.extend_from_slice(&dead.to_le_bytes());
    rep.extend_from_slice(&alive.to_le_bytes());
    let o: usize = b * OUT_BOOL;
    a.outs[BOOL].splice(o..o + old_n * OUT_BOOL, rep);
    a.params[i].ioe[BOOL][3] = 2;
    let delta: i32 = 2 - old_n as i32;
    for j in i + 1..a.params.len() {
        let prev: i32 = a.params[j].ioe[BOOL][2] as i32;
        a.params[j].ioe[BOOL][2] = (prev + delta) as u32;
    }
}

fn simplify_el(a: &mut Ainb, i: usize, ports: &[(i16, i16)], cut: &[i16]) -> Res<()> {
    let target: i16 = i16::try_from(i).map_err(|_| E::Format("ainb: element index out of range"))?;
    let mut to_cut: Vec<(usize, String)> = Vec::new();
    for j in 0..a.els.len() {
        for g in a.input_ids(j, BOOL) {
            let Some(x): Option<Input> = a.input(BOOL, g) else {
                continue;
            };
            if x.src == target && cut.contains(&x.plug) {
                to_cut.push((j, a.s(x.name).to_string()));
            }
        }
    }
    for (j, nm) in to_cut {
        let _ = a.force_bool(j, &nm, false)?;
    }
    let drop_ins: Vec<String> = a
        .input_ids(i, BOOL)
        .into_iter()
        .filter_map(|g| a.input(BOOL, g).map(|x| a.s(x.name).to_string()))
        .filter(|nm| !KEEP_INS.contains(&nm.as_str()))
        .collect();
    for nm in drop_ins {
        let _ = a.force_bool(i, &nm, false)?;
        let _ = remove_bool_in(a, i, &nm)?;
    }
    let off: u32 = a.pool.add(SIMPLE);
    let h: u32 = m32(SIMPLE.as_bytes(), 0);
    a.els[i][8..12].copy_from_slice(&off.to_le_bytes());
    a.els[i][12..16].copy_from_slice(&h.to_le_bytes());
    let total: usize = a.ins[BOOL].len() / IN_BOOL;
    let mut dead_used: bool = false;
    let mut alive_used: bool = false;
    for g in 0..total {
        let Some(x): Option<Input> = a.input(BOOL, g) else {
            continue;
        };
        if x.src != target {
            continue;
        }
        let next: i16 = ports.iter().find(|&&(f, _)| f == x.plug).map(|&(_, t)| t).unwrap_or(0);
        let o: usize = g * IN_BOOL + 6;
        a.ins[BOOL][o..o + 2].copy_from_slice(&next.to_le_bytes());
        if next == 0 {
            dead_used = true;
        } else if next == 1 {
            alive_used = true;
        }
    }
    set_simple_outs(a, i, dead_used, alive_used);
    Ok(())
}

fn rewrite_rule(raw: &[u8], r: &Rule) -> Res<Vec<u8>> {
    let mut a: Ainb = Ainb::parse(raw)?;
    let els: Vec<usize> = a.find_els(r.node);
    if els.is_empty() {
        return Err(E::Msg(format!("swap_miniboss: missing {} in {}", r.node, r.ainb)));
    }
    for i in els {
        simplify_el(&mut a, i, r.ports, r.cut)?;
    }
    let bad: Vec<String> = audit(&a);
    if !bad.is_empty() {
        return Err(E::Msg(format!("swap_miniboss: {} audit: {}", r.ainb, bad.join(", "))));
    }
    a.write()
}

fn rule_active(picks: &[Pk], r: &Rule) -> bool {
    picks.iter().any(|p| r.hashes.contains(&p.hash) && p.to != r.orig)
}

pub fn fix(rf: &mut Rf, have: Hv, picks: &[Pk]) -> Res<Vec<Ot>> {
    let mut outs: Vec<Ot> = Vec::new();
    for r in RULES {
        if rule_active(picks, r) && have(r.ainb).is_none() {
            let raw: Vec<u8> = rf.read(r.ainb)?;
            let edited: Vec<u8> = rewrite_rule(&raw, r)?;
            outs.push(Ot { path: r.ainb.to_string(), old: raw.len(), new: edited.len(), z: edited });
        }
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::romfs::Romfs;
    use std::path::PathBuf as PB;

    fn romfs() -> Option<Romfs> {
        let p: PB = PB::from(std::env::var("OOTRR_ROMFS").ok()?);
        Romfs::open(&p).ok()
    }

    #[test]
    fn every_miniboss_and_kind_logic_rule_rewrites_and_passes_audit() {
        let Some(rf) = romfs() else {
            return;
        };
        for r in RULES {
            let raw: Vec<u8> = rf.read(r.ainb).unwrap();
            let edited: Vec<u8> = rewrite_rule(&raw, r).unwrap();
            let a: Ainb = Ainb::parse(&edited).unwrap();
            assert!(a.find_els(r.node).is_empty(), "{}", r.ainb);
            assert!(!a.find_els(SIMPLE).is_empty(), "{}", r.ainb);
        }
    }
}
