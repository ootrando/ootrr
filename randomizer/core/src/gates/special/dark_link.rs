use crate::gates::special::{Provenance, Rule};

pub const NAME: &str = "dark_link";

pub const RULE: Rule = Rule {
    ainb: "Logic/WaterTemple_Level_Room_22_Prefab_84cd.logic.module.ainb",
    node: "ActorLogicDarkLink",
    orig: "Enemy_MiddleBoss_DarkLink",
    hashes: &[0x4974_2020_72be_aec6],
    ports: &[(0, 0), (3, 0), (2, 1)],
    cut: &[],
};

pub const PROVENANCE: Provenance = Provenance {
    fails: "With another enemy in Dark Link's place, the Water Temple room 22 door lock and battle logic still read ActorLogicDarkLink's Dead, IsBattling and IsDeathEventPlay ports, so the doors never open after the stand-in dies.",
    seen: "Water Temple room 22 (WaterTemple_Level_Room_22_Prefab_84cd), placement 4974202072beaec6.",
    confirmed: "Step 2 playtest h99, 18 Dec 2026.",
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gates::special::tests::{romfs, rule_rewrites_and_passes_audit};

    #[test]
    fn dark_links_room_logic_rewrites_to_a_simple_actor_and_passes_audit() {
        let Some(rf) = romfs() else {
            return;
        };
        rule_rewrites_and_passes_audit(&rf, &RULE);
    }
}
