use crate::bfevfl::{Bf, Cont, Event, Flow, Kind, Val};
use crate::error::{Error, Res};

const TRUE: u32 = 0x8000_0001;
const NONE: u16 = 0xFFFF;

pub const SETTING: &str = "skip_area_intros";
pub const NUM: u16 = 149;
pub const NOTE: &str = "The short scene that shows off an area the first time you enter it is skipped, for the overworld areas and the dungeon entrances that only show the place. Scenes that start or advance a quest keep playing, except the Market, Zora's Domain and Lon Lon Ranch intros: on the first visit those write the scene's played flag and go straight to the quest step or flags the visit writes.";

pub const PLAYED: &str = "HavePlayedEvent.";
pub const VISIT: &str = "IsVisitLocation.";

pub const INTROS: [(&str, Option<&str>); 25] = [
    ("Dm_DeathMtTrail_0000", Some("DeathMountainTrail")),
    ("Dm_DeathMtCrater_0000", Some("DeathMountainCrater")),
    ("Dm_DeathMtCrater_0000_FromTop", None),
    ("Dm_DodongoCave_0000", Some("DodongoCavern")),
    ("Dm_FireTemple_0000", None),
    ("Dm_GanonCastle_0000", Some("GanonCastle")),
    ("Dm_InsideGanonCastle_0000", None),
    ("Dm_GerudoValley_0000", Some("GerudoValley")),
    ("Dm_Gerudo_0000", Some("GerudoFortress")),
    ("Dm_Goron_0000", Some("GoronCity")),
    ("Dm_Graveyard_0000", Some("Graveyard")),
    ("Dm_HrlCastle_0000", Some("HyruleCastle")),
    ("Dm_Kakariko_0000", Some("KakarikoVillage")),
    ("Dm_LakeHrl_0000", Some("LakeHylia")),
    ("Dm_SacredForest_0000", None),
    ("Dm_ZoraFountain_0000", Some("ZoraFountain")),
    ("Goto_FireTemple", Some("FireTemple")),
    ("Goto_GerudoTrainingGround", Some("GerudoTrainingGround")),
    ("Goto_IceCave", Some("IceCavern")),
    ("Goto_KakarikoWells", Some("BottomOfTheWell")),
    ("Goto_SacredForest", Some("SacredForestMeadow")),
    ("Goto_ShadowTemple", Some("ShadowTemple")),
    ("Goto_SpritTemple", Some("SpiritTemple")),
    ("Goto_WaterTemple", Some("WaterTemple")),
    ("Goto_ZoraRiver", Some("ZoraRiver")),
];

// ---------------------------------------------------------------- intros with a write after them

/// Three intros cannot be marked as played at new game, because the event that plays them also
/// writes something on the first visit: the Market's (Dm_HrlCastle_0005) is followed by the castle
/// quest's Step02_01 request, Zora's Domain's (Dm_Zora_0000) by the Water Stone's Step03 or
/// Step03_Impa request, and Lon Lon Ranch's (Dm_LonLon_0010, which writes
/// LonLonRanch_IsVisited_Child itself) by Malon's whereabouts flags. In those events the scene is
/// cut out instead: the first visit writes the scene's played flag (which retires the event, as
/// playing it would), what the scene wrote, the area's visit flag and its name banner, then runs
/// the same arrival as a later visit and goes on to the event's own writes. The Market and
/// Zora's Domain events are entrance boot events, so the chain replaces their whole start (its own
/// participation and the camera set-up for the scene) with the later visit's arrival, which does
/// those itself and closes the loading fade.
pub struct Cut {
    pub flow: &'static str,
    /// The entry whose start becomes the new chain, or None to replace the scene in place.
    pub entry: Option<&'static str>,
    pub scene: &'static str,
    pub location: &'static str,
    /// The flags the scene itself writes.
    pub writes: &'static [&'static str],
    pub arrive: Arrive,
}

pub enum Arrive {
    /// The field event goes on where it stands: no loading, no arrival.
    None,
    /// A copy of the sub call that starts this entry of the same flow (the later visit's event).
    CopyOf(&'static str),
    /// A call to this entry of the same flow.
    Call(&'static str),
}

pub const PREFIX: &str = "OOTRRIntro";
const TRANSITION: &str = "EventSystemActor.EventTransition";
const BANNER: (&str, &str) = ("UISystemActor", "EventTriggerOpenLocationUI");

pub const CUTS: [Cut; 3] = [
    // The Market entrance: InitEventFlag HavePlayedEvent.Dm_HrlCastle_0005, later visits run
    // Dm_SY_BancChangeArrive_Market_02 (a camera set-up call).
    Cut { flow: "Dm_SY_BancChangeArrive", entry: Some("Dm_SY_BancChangeArrive_Market"), scene: "Dm_HrlCastle_0005", location: "Market", writes: &[], arrive: Arrive::CopyOf("Dm_SY_BancChangeArrive_Market_02") },
    // The Zora's River door: InitEventFlag HavePlayedEvent.Dm_Zora_0000, later visits run the
    // flow's EntryPoint0 (row Dm_SY_BancChangeArrive names no entry).
    Cut { flow: "Dm_SY_BancChangeArrive", entry: Some("Goto_ZoraDomain"), scene: "Dm_Zora_0000", location: "ZoraDomain", writes: &[], arrive: Arrive::Call("EntryPoint0") },
    // The ranch gate in Hyrule Field: requested by HyruleField_Common_5e73 while
    // Dm_LonLon_0010 has not played, which also keeps four air walls around the gate.
    Cut { flow: "Entry_LonLonRanch", entry: None, scene: "Dm_LonLon_0010", location: "LonLonRanch", writes: &["LonLonRanch_IsVisited_Child"], arrive: Arrive::None },
];

fn location_file(l: &str) -> String {
    format!("Work/Location/{l}.game__location__Location.gyml")
}

fn idx(n: usize) -> Res<u16> {
    u16::try_from(n).ok().filter(|v| *v != NONE).ok_or(Error::Format("area intros: too many events in the flow"))
}

fn set_bool(f: &mut Flow, name: &str) -> Res<Kind> {
    let (a, x) = crate::start_state::slot(f, "GameDataActor", "EventTriggerSetGameDataBool")?;
    let items: Vec<(String, Val)> = vec![("Index".to_string(), Val::Int(-1)), ("GameDataName".to_string(), Val::Str(name.to_string())), ("Value".to_string(), Val::Bool(TRUE))];
    Ok(Kind::Action { next: NONE, actor: a, act: x, params: Some(Cont { items }) })
}

fn action_of(f: &Flow, k: &Kind) -> Option<String> {
    let Kind::Action { actor, act, .. } = k else { return None };
    let a = f.actors.get(*actor as usize)?;
    Some(format!("{}.{}", a.name, a.actions.get(*act as usize)?))
}

fn scene_of(k: &Kind) -> Option<&str> {
    match k.params()?.get("EventName")? {
        Val::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

fn set_next(k: &mut Kind, to: u16) -> Res<()> {
    match k {
        Kind::Action { next, .. } | Kind::Sub { next, .. } => {
            *next = to;
            Ok(())
        }
        _ => Err(Error::Format("area intros: the event has no single next")),
    }
}

/// Cuts one intro out of its flow (see `Cut`). Returns the index of the first new event.
pub fn patch(b: &mut Bf, c: &Cut) -> Res<u16> {
    let f: &mut Flow = b.flows.iter_mut().find(|f| f.name == c.flow).ok_or_else(|| Error::Msg(format!("area intros: no flow {}", c.flow)))?;
    let tag: String = format!("{PREFIX}{}", c.scene);
    if f.events.iter().any(|e| e.name.starts_with(&tag)) {
        return Err(Error::Msg(format!("area intros: {} already skips {}", c.flow, c.scene)));
    }
    let hits: Vec<usize> = (0..f.events.len()).filter(|&i| action_of(f, &f.events[i].kind).as_deref() == Some(TRANSITION) && scene_of(&f.events[i].kind) == Some(c.scene)).collect();
    let [at] = hits.as_slice() else {
        return Err(Error::Msg(format!("area intros: {} plays {} {} times, expected once, the game files differ", c.flow, c.scene, hits.len())));
    };
    let at: usize = *at;
    let Kind::Action { next: then, .. } = f.events[at].kind else {
        return Err(Error::Format("area intros: the scene transition is not an action"));
    };
    let mut kinds: Vec<Kind> = vec![set_bool(f, &format!("{PLAYED}{}", c.scene))?];
    for w in c.writes {
        kinds.push(set_bool(f, w)?);
    }
    kinds.push(set_bool(f, &format!("{VISIT}{}", c.location))?);
    let call: Option<Kind> = match c.arrive {
        Arrive::None => None,
        Arrive::Call(entry) => {
            if !f.entries.iter().any(|e| e.name == entry) {
                return Err(Error::Msg(format!("area intros: {} has no {entry} entry, the game files differ", c.flow)));
            }
            Some(Kind::Sub { next: NONE, params: None, flow: String::new(), entry: entry.to_string() })
        }
        Arrive::CopyOf(entry) => {
            let e = f.entries.iter().find(|e| e.name == entry).ok_or_else(|| Error::Msg(format!("area intros: {} has no {entry} entry, the game files differ", c.flow)))?;
            let k: Kind = f.events[e.main as usize].kind.clone();
            if !matches!(&k, Kind::Sub { flow, .. } if flow.is_empty()) {
                return Err(Error::Msg(format!("area intros: {entry} of {} does not start with a call in its own flow, the game files differ", c.flow)));
            }
            Some(k)
        }
    };
    let call_at: Option<usize> = call.as_ref().map(|_| f.events.len() + kinds.len());
    kinds.extend(call);
    let (a, x) = crate::start_state::slot(f, BANNER.0, BANNER.1)?;
    kinds.push(Kind::Action { next: NONE, actor: a, act: x, params: Some(Cont { items: vec![("LocationName".to_string(), Val::Str(location_file(c.location)))] }) });
    let base: usize = f.events.len();
    idx(base + kinds.len())?;
    let n: usize = kinds.len();
    for (i, mut k) in kinds.into_iter().enumerate() {
        set_next(&mut k, if i + 1 < n { idx(base + i + 1)? } else { then })?;
        f.events.push(Event { name: format!("{tag}_{i}"), kind: k });
    }
    let start: u16 = idx(base)?;
    match c.entry {
        Some(name) => {
            let e = f.entries.iter_mut().find(|e| e.name == name).ok_or_else(|| Error::Msg(format!("area intros: {} has no {name} entry, the game files differ", c.flow)))?;
            e.main = start;
            if let Some(s) = call_at {
                e.subs.push(idx(s)?);
            }
        }
        None => {
            // The scene event itself becomes a jump into the chain: the participation, the wait
            // and the walk-in start before it stay as they are.
            let first: Kind = f.events[base].kind.clone();
            f.events[at].kind = first;
            set_next(&mut f.events[at].kind, if n > 1 { idx(base + 1)? } else { then })?;
            f.events[at].name = format!("{tag}_at");
        }
    }
    Ok(start)
}

/// Stages the three cuts on top of whatever the build already changed in their flows.
pub fn stage_flows(rf: &mut crate::romfs::Romfs, late: &mut Vec<crate::staging::Out>, work: &std::path::Path) -> Res<()> {
    for flow in ["Dm_SY_BancChangeArrive", "Entry_LonLonRanch"] {
        crate::story_skip::stage_late(rf, late, work, flow, |b| {
            for c in CUTS.iter().filter(|c| c.flow == flow) {
                patch(b, c)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

pub fn start_flags() -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for (scene, area) in INTROS {
        out.push((format!("{PLAYED}{scene}"), true));
        if let Some(a) = area {
            let n: String = format!("{VISIT}{a}");
            if !out.iter().any(|(f, _)| *f == n) {
                out.push((n, true));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/flags.json")).unwrap()
    }

    #[test]
    fn the_flag_list_is_every_intro_and_each_area_once() {
        let f: Vec<(String, bool)> = start_flags();
        assert!(f.iter().all(|(_, v)| *v));
        let played: usize = f.iter().filter(|(n, _)| n.starts_with(PLAYED)).count();
        let seen: usize = f.iter().filter(|(n, _)| n.starts_with(VISIT)).count();
        assert_eq!(played, INTROS.len());
        assert_eq!(seen, 21);
        assert_eq!(f.len(), 46);
        let mut names: Vec<&String> = f.iter().map(|(n, _)| n).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), f.len());
        assert!(f.contains(&("HavePlayedEvent.Dm_Kakariko_0000".to_string(), true)));
        assert!(f.contains(&("IsVisitLocation.IceCavern".to_string(), true)));
        assert!(f.contains(&("HavePlayedEvent.Goto_SpritTemple".to_string(), true)));
    }

    #[test]
    fn every_flag_is_a_game_save_bool() {
        let r: String = rows();
        for (n, _) in start_flags() {
            let row: &str = r.split('\n').find(|l| l.contains(&format!("\"name\":\"{n}\""))).unwrap_or_else(|| panic!("{n} is not a game flag"));
            assert!(row.contains("\"type\":\"Bool\"") && row.contains("\"save\":0"), "{n}: {row}");
        }
    }

    #[test]
    fn no_flag_is_one_the_story_skip_sets_or_clears() {
        let mut theirs: Vec<String> = Vec::new();
        theirs.extend(crate::story_skip::DEKU_FLAGS.iter().map(|n| n.to_string()));
        theirs.extend(crate::story_skip::TEMPLE_FLAGS.iter().map(|n| n.to_string()));
        theirs.extend(crate::story_skip::OWL_FLAGS.iter().map(|n| n.to_string()));
        theirs.extend(crate::start_state::KAKARIKO_FLAGS.iter().map(|(n, _)| n.to_string()));
        for (n, _) in start_flags() {
            assert!(!theirs.contains(&n), "{n}");
        }
        for keep in ["Dm_TimeTemple_0000", "Dm_ZoraRiver_0000", "Dm_HrlField_0000", "Dm_Kokiri_0045", "Dm_Deku_0000", "Dm_Zora_0000", "Dm_DesertColossus_0000", "Dm_ForestTemple_0000", "Dm_LonLon_0010", "Dm_WaterTemple_0000"] {
            assert!(!INTROS.iter().any(|(s, _)| *s == keep), "{keep}");
        }
    }

    #[test]
    fn every_scene_the_intro_skip_marks_is_here_unless_the_story_skip_owns_it() {
        for n in crate::start_state::FIRST_VISIT {
            let theirs: bool = crate::story_skip::TEMPLE_FLAGS.contains(&format!("{PLAYED}{n}").as_str()) || n == "Dm_ZoraRiver_0000";
            assert!(theirs || INTROS.iter().any(|(s, _)| *s == n), "{n}");
        }
    }

    #[test]
    fn every_dungeon_entrance_intro_is_a_real_event_flow() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        for (scene, _) in INTROS {
            if scene.starts_with("Goto_") {
                let flow: &str = if scene == "Goto_SpritTemple" { "Goto_SpiritTemple" } else { scene };
                rf.read_zs(&format!("Event/EventFlow/{flow}.bfevfl.zs")).unwrap_or_else(|e| panic!("{flow}: {e}"));
            }
        }
    }

    /// Every event a walk from `start` reaches, following nexts, cases, forks and joins (sub calls
    /// are not entered).
    fn reach(f: &Flow, start: u16) -> Vec<usize> {
        let mut seen: Vec<usize> = Vec::new();
        let mut todo: Vec<u16> = vec![start];
        while let Some(i) = todo.pop() {
            if i == NONE || seen.contains(&(i as usize)) {
                continue;
            }
            seen.push(i as usize);
            match &f.events[i as usize].kind {
                Kind::Action { next, .. } | Kind::Sub { next, .. } | Kind::Join { next } => todo.push(*next),
                Kind::Switch { cases, .. } | Kind::SubSwitch { cases, .. } => todo.extend(cases.iter().map(|c| c.ev)),
                Kind::Fork { join, forks } => {
                    todo.push(*join);
                    todo.extend(forks.iter().copied());
                }
                Kind::Label { .. } => {}
            }
        }
        seen
    }

    fn param(k: &Kind, key: &str) -> Option<String> {
        match k.params()?.get(key)? {
            Val::Str(s) => Some(s.clone()),
            _ => None,
        }
    }

    fn walk(b: &Bf, flow: &str, entry: &str) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let f: &Flow = b.flows.iter().find(|f| f.name == flow).unwrap();
        let e = f.entries.iter().find(|e| e.name == entry).unwrap();
        let (mut flags, mut steps, mut calls, mut scenes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for i in reach(f, e.main) {
            let k: &Kind = &f.events[i].kind;
            match action_of(f, k).as_deref() {
                Some("GameDataActor.EventTriggerSetGameDataBool") => flags.push(param(k, "GameDataName").unwrap()),
                Some("ChallengeSystemActor.EventExecuteProgressChallengeStep") => steps.push(format!("{}:{}", param(k, "ChallengeName").unwrap(), param(k, "StepName").unwrap())),
                Some(TRANSITION) => scenes.push(param(k, "EventName").unwrap()),
                _ => {}
            }
            if let Kind::Sub { flow, entry, .. } = k {
                calls.push(format!("{flow}:{entry}"));
                if flow.is_empty() {
                    assert!(e.subs.contains(&(i as u16)), "{entry}: call {i} is not in the entry's sub list");
                }
            }
        }
        (flags, steps, calls, scenes)
    }

    #[test]
    fn the_three_first_visits_skip_their_scene_and_keep_their_writes() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS dump at {} (set OOTRR_ROMFS)", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let mut arrive: Bf = Bf::parse(&rf.read_zs("Event/EventFlow/Dm_SY_BancChangeArrive.bfevfl.zs").unwrap()).unwrap();
        let mut ranch: Bf = Bf::parse(&rf.read_zs("Event/EventFlow/Entry_LonLonRanch.bfevfl.zs").unwrap()).unwrap();
        let before = walk(&ranch, "Entry_LonLonRanch", "EntryPoint0");
        for c in &CUTS {
            patch(if c.flow == "Entry_LonLonRanch" { &mut ranch } else { &mut arrive }, c).unwrap();
        }
        for b in [&arrive, &ranch] {
            assert_eq!(Bf::parse(&b.write().unwrap()).unwrap(), *b);
        }
        assert!(patch(&mut ranch, &CUTS[2]).is_err(), "a second patch must be refused");

        let (flags, steps, calls, scenes) = walk(&arrive, "Dm_SY_BancChangeArrive", "Dm_SY_BancChangeArrive_Market");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert_eq!(flags, ["HavePlayedEvent.Dm_HrlCastle_0005", "IsVisitLocation.Market"]);
        assert!(steps.is_empty());
        assert!(calls.contains(&":SubFlow_CustomMoveCamera".to_string()) && calls.contains(&"Goto_HyruleCastle:Goto_HyruleCastle_EntryMarket".to_string()), "{calls:?}");

        let (flags, mut steps, calls, scenes) = walk(&arrive, "Dm_SY_BancChangeArrive", "Goto_ZoraDomain");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert_eq!(flags, ["HavePlayedEvent.Dm_Zora_0000", "IsVisitLocation.ZoraDomain"]);
        steps.sort();
        assert_eq!(steps, ["Get_StoneOfWater:Step03", "Get_StoneOfWater:Step03_Impa"]);
        assert_eq!(calls, [":EntryPoint0"]);

        let (mut flags, steps, calls, scenes) = walk(&ranch, "Entry_LonLonRanch", "EntryPoint0");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert!(steps.is_empty());
        assert_eq!(calls, before.2);
        for w in ["HavePlayedEvent.Dm_LonLon_0010", "LonLonRanch_IsVisited_Child", "IsVisitLocation.LonLonRanch"] {
            assert!(flags.contains(&w.to_string()), "{w}: {flags:?}");
        }
        // Malon's flags the event writes after the scene are all still reached.
        flags.retain(|n| !n.starts_with(PLAYED) && !n.starts_with(VISIT) && n != "LonLonRanch_IsVisited_Child");
        let mut was: Vec<String> = before.0.clone();
        flags.sort();
        was.sort();
        assert_eq!(flags, was);
        assert_eq!(before.3, ["Dm_LonLon_0010"]);
    }
}
