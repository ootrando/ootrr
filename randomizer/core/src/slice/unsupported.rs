use crate::settings::Settings;
use crate::slice::support::show;

pub(crate) const UNCHANGED: [&str; 18] = [
    "starting_age",
    "bridge",
    "bridge_stones",
    "bridge_medallions",
    "bridge_rewards",
    "bridge_tokens",
    "bridge_hearts",
    "trials",
    "triforce_hunt",
    "triforce_count_per_world",
    "triforce_goal_per_world",
    "starting_hearts",
    "starting_songs",
    "ganon_bosskey_stones",
    "ganon_bosskey_medallions",
    "ganon_bosskey_rewards",
    "ganon_bosskey_tokens",
    "ganon_bosskey_hearts",
];

pub(crate) const APPLIED: [&str; 11] = ["starting_hearts", "starting_songs", "bridge", "bridge_stones", "bridge_rewards", "bridge_medallions", "trials", "triforce_hunt", "triforce_count_per_world", "triforce_goal_per_world", "starting_age"];

pub fn not_yet(id: &str) -> bool {
    UNCHANGED.contains(&id) && !APPLIED.contains(&id)
}

const OFF_ONLY: [&str; 1] = ["shuffle_scrubs"];

pub fn check(s: &Settings, bad: &mut Vec<String>, noted: &mut Vec<String>) {
    let def: Settings = Settings::default();
    for id in UNCHANGED {
        match (s.get(id), def.get(id)) {
            (Some(a), Some(b)) if a == b => noted.push(format!("{id}={}", show(a))),
            (Some(_), _) if APPLIED.contains(&id) => {}
            (Some(a), _) => bad.push(format!(
                "{id} is {}, which this build cannot apply yet (only the default works)",
                show(a)
            )),
            _ => bad.push(format!("no setting named {id}")),
        }
    }
    for id in OFF_ONLY {
        match s.text(id) {
            Ok("off") => {}
            Ok(v) => bad.push(format!("{id} is {v}, which this build cannot shuffle yet (only off works)")),
            Err(e) => bad.push(e.to_string()),
        }
    }
    match s.text("shuffle_hideoutkeys") {
        Ok("vanilla") => {}
        Ok(v) => bad.push(format!("shuffle_hideoutkeys is {v}, which this build cannot place yet (only vanilla works)")),
        Err(e) => bad.push(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starting_age_is_applied_and_the_lists_keep_their_sizes() {
        assert!(!not_yet("starting_age"));
        assert!(UNCHANGED.contains(&"starting_age"));
        assert_eq!(UNCHANGED.len(), 18);
        assert_eq!(APPLIED.len(), 11);
    }
}
