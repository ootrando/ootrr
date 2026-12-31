use std::path::Path as P;

use crate::ainb::Ainb;
use crate::bfevfl::{idx, Bf};
use crate::error::{Error as E, Res};
use crate::flow_extra::{edit_bytes, How, Op};
use crate::gates::special::{Provenance, Rule};
use crate::open_world::{WATER_FILE, WATER_FLOW};
use crate::romfs::Romfs as Rf;
use crate::staging::Out as Ot;

pub const NAME: &str = "big_octo";

const OCTO_LOGIC: &str = "Logic/Enemy_MiddleBoss_BigOcto_Prefab_076e.logic.module.ainb";
const OCTO_NODE: &str = "ActorLogicEnemyMiddleBossBigOcto";
const OCTO_CUTS: [(&str, &str, &str); 3] = [("Event395", "Event93", "Event388"), ("Event398", "Event79", "Event390"), ("Event390", "Event70", "Event391")];

pub const RULE: Rule = Rule {
    ainb: OCTO_LOGIC,
    node: OCTO_NODE,
    orig: "Enemy_MiddleBoss_BigOcto",
    hashes: &[0xe86c_b93b_c02d_b550],
    ports: &[(2, 0)],
    cut: &[5, 6],
};

pub const PROVENANCE: Provenance = Provenance {
    fails: "With another enemy in Big Octo's place, Jabu-Jabu room 6 logic still reads Big Octo's IsDeathEventPlay and Rotate ports and the clear scene looks for Big Octo, so the clear scene soft-locks or glitches.",
    seen: "Inside Jabu-Jabu's Belly room 6 (InsideJabuJabuBelly_Level_Room_06_Prefab_336b), placement e86cb93bc02db550.",
    confirmed: "Step 2 T08 playtest, 18 Dec 2026.",
};

fn skip_octo(raw: &[u8]) -> Res<Vec<u8>> {
    let b: Bf = Bf::parse(raw)?;
    let at = |n: &str| -> Res<u16> {
        let i: Option<usize> = b.flows.first().and_then(|f| f.events.iter().position(|e| e.name == n));
        idx(i.ok_or_else(|| E::Msg(format!("gates special big_octo: {WATER_FLOW} has no event {n}")))?)
    };
    let mut ops: Vec<Op> = Vec::new();
    for (e, old, new) in OCTO_CUTS {
        ops.push(Op { file: WATER_FLOW.to_string(), index: at(e)?.into(), event: e.to_string(), how: How::Next { old: at(old)?, new: at(new)? } });
    }
    edit_bytes(raw, &[], &ops)
}

pub(crate) fn stage_flow(rf: &mut Rf, late: &mut Vec<Ot>, work: &P) -> Res<()> {
    let Some(o) = late.iter().find(|o| o.path == OCTO_LOGIC) else {
        return Ok(());
    };
    if !Ainb::parse(&o.z)?.find_els(OCTO_NODE).is_empty() {
        return Ok(());
    }
    crate::story_skip::stage_late_file(rf, late, work, WATER_FILE, skip_octo)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf as PB;

    use super::*;
    use crate::bfevfl::{Flow, Kind, Val};
    use crate::enemy_rando::data as ed;
    use crate::enemy_rando::plan::Pick as Pk;
    use crate::flow_extra::sim::{broken, run, sim, Scene};
    use crate::flow_sim::run::{Fin, Sim};
    use crate::gates::special::fix;
    use crate::gates::special::tests::{romfs, rule_rewrites_and_passes_audit};
    use crate::romfs::Romfs;

    const NAVI_ENTRY: &str = "StoneOfWater_ElevatedFloor_NaviTalk";

    fn octo_pick(to: &str) -> Pk {
        let p: &ed::Placement = ed::data().unwrap().placement("e86cb93bc02db550").unwrap();
        Pk { id: p.id.clone(), map: p.map.clone(), hash: p.hash.unwrap(), from: p.kind.clone(), to: to.to_string() }
    }

    fn flow_of(rf: &mut Romfs, late: &[Ot]) -> Flow {
        let o: &Ot = late.iter().find(|o| o.path == WATER_FILE).unwrap();
        Bf::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap().flows.remove(0)
    }

    fn names_octo(f: &Flow, e: &Kind) -> bool {
        let who: bool = matches!(e, Kind::Action { actor, .. } | Kind::Switch { actor, .. } if f.actors[usize::from(*actor)].name.contains("BigOcto"));
        who || e.params().is_some_and(|c| c.items.iter().any(|(_, v)| matches!(v, Val::Str(s) if s.contains("BigOcto"))))
    }

    #[test]
    fn big_octos_room_logic_rewrites_to_a_simple_actor_and_passes_audit() {
        let Some(rf) = romfs() else {
            return;
        };
        rule_rewrites_and_passes_audit(&rf, &RULE);
    }

    #[test]
    fn bug_the_clear_scene_after_big_octos_stand_in_dies_looks_for_big_octo() {
        let root: PB = ootrr_game::test_romfs::path();
        let Ok(mut rf) = Romfs::open(&root) else {
            return;
        };
        let none = |_: &str| -> Option<Vec<u8>> { None };
        let work: PB = PB::from("no-such-folder");
        let mut late: Vec<Ot> = Vec::new();
        crate::story_skip::stage_late(&mut rf, &mut late, &work, WATER_FLOW, crate::story_skip::patch_river_owl).unwrap();
        let before: Flow = flow_of(&mut rf, &late);
        let same: Vec<Ot> = fix(&mut rf, &none, &[octo_pick("Enemy_MiddleBoss_BigOcto")]).unwrap();
        late.extend(same);
        stage_flow(&mut rf, &mut late, &work).unwrap();
        assert!(flow_of(&mut rf, &late) == before, "Big Octo in his own place keeps his scene");
        let raw: Vec<u8> = rf.read(OCTO_LOGIC).unwrap();
        late.push(Ot { path: OCTO_LOGIC.to_string(), old: raw.len(), new: raw.len(), z: raw });
        stage_flow(&mut rf, &mut late, &work).unwrap();
        assert!(flow_of(&mut rf, &late) == before, "his logic node still stands, so he does too");
        late.pop();

        late.extend(fix(&mut rf, &none, &[octo_pick("Enemy_Wolfos")]).unwrap());
        stage_flow(&mut rf, &mut late, &work).unwrap();
        let f: Flow = flow_of(&mut rf, &late);
        let main: u16 = f.entries.iter().find(|e| e.name == NAVI_ENTRY).unwrap().main;
        let seen: Vec<&str> = f.reach([main]).into_iter().map(|i| f.events[usize::from(i)].name.as_str()).collect();
        let octo: Vec<&str> = f.events.iter().filter(|e| seen.contains(&e.name.as_str()) && names_octo(&f, &e.kind)).map(|e| e.name.as_str()).collect();
        assert!(octo.is_empty(), "the scene still uses Big Octo in {octo:?}");
        for n in ["Event139", "Event392", "Event396", "Event389"] {
            assert!(seen.contains(&n), "{n} is cut");
        }
        let moved: Vec<&str> = before.events.iter().zip(&f.events).filter(|(a, b)| a != b).map(|(a, _)| a.name.as_str()).collect();
        let mut want: Vec<&str> = OCTO_CUTS.iter().map(|c| c.0).collect();
        want.sort_by_key(|n| f.events.iter().position(|e| e.name == *n));
        assert_eq!(moved, want);
        let mut back: Flow = f.clone();
        back.events = before.events.clone();
        assert!(back == before, "only events change");
        assert!(stage_flow(&mut rf, &mut late, &work).is_err(), "a second patch is refused");

        let mut s: Sim = sim(&root, [(WATER_FLOW.to_string(), f)].into()).unwrap();
        let fins: Vec<Fin> = run(&mut s, &Scene { flow: WATER_FLOW.to_string(), entry: NAVI_ENTRY.to_string(), ..Scene::default() }).unwrap();
        assert!(!fins.is_empty() && broken(&fins) == 0);
        let req: Vec<String> = crate::required::list(&crate::slice::data::Data::load().unwrap());
        assert!(req.iter().any(|x| x == WATER_FILE), "missing {WATER_FILE}");
    }
}
