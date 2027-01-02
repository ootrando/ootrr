use crate::bfevfl::{Bf, Cont, Event, Flow, Kind, Val};
use crate::byml::{Byml, Node};
use crate::error::{Error, Res};

const TITLE_IN_SCENE: &str = "IsShowLocationUIFirstTimeInDemo";
const TRUE: u32 = 0x8000_0001;
const NONE: u16 = 0xFFFF;

pub const SETTING: &str = "skip_area_intros";
pub const NUM: u16 = 149;
pub const NOTE: &str = "The short scene that shows off an area the first time you enter it is skipped, for the overworld areas and the dungeon entrances that only show the place. Scenes that start or advance a quest keep playing, except the Market, Zora's Domain and Lon Lon Ranch intros: on the first visit those write the scene's played flag and go straight to the quest step or flags the visit writes.";

pub const PLAYED: &str = "HavePlayedEvent.";

pub const INTROS: [&str; 25] = [
    "Dm_DeathMtTrail_0000",
    "Dm_DeathMtCrater_0000",
    "Dm_DeathMtCrater_0000_FromTop",
    "Dm_DodongoCave_0000",
    "Dm_FireTemple_0000",
    "Dm_GanonCastle_0000",
    "Dm_InsideGanonCastle_0000",
    "Dm_GerudoValley_0000",
    "Dm_Gerudo_0000",
    "Dm_Goron_0000",
    "Dm_Graveyard_0000",
    "Dm_HrlCastle_0000",
    "Dm_Kakariko_0000",
    "Dm_LakeHrl_0000",
    "Dm_SacredForest_0000",
    "Dm_ZoraFountain_0000",
    "Goto_FireTemple",
    "Goto_GerudoTrainingGround",
    "Goto_IceCave",
    "Goto_KakarikoWells",
    "Goto_SacredForest",
    "Goto_ShadowTemple",
    "Goto_SpritTemple",
    "Goto_WaterTemple",
    "Goto_ZoraRiver",
];

// ---------------------------------------------------------------- intros with a write after them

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

pub fn stage_titles(rf: &mut crate::romfs::Romfs, late: &mut Vec<crate::staging::Out>, work: &std::path::Path) -> Res<()> {
    crate::story_skip::stage_late_file(rf, late, work, crate::now_playing::TABLE, |raw| {
        let mut y: Byml = Byml::parse(raw)?;
        let rows: &mut Vec<Node> = y.root.as_arr_mut().ok_or(Error::Format("area intros: the location table is not a list"))?;
        let cleared: usize = rows.iter_mut().map(|r| r.remove(TITLE_IN_SCENE)).filter(|c| *c).count();
        if cleared == 0 {
            return Err(Error::Format("area intros: no location leaves its name to a scene, the game files differ"));
        }
        y.write()
    })
}

pub const SENSOR_MAPS: [&str; 12] = [
    "Banc/DodongoCavern/DodongoCavern_Static.bcett.byml.zs",
    "Banc/GoronCity/GoronCity_Adult_Static.bcett.byml.zs",
    "Banc/GoronCity/GoronCity_Child_Static.bcett.byml.zs",
    "Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs",
    "Banc/HyruleField/HyruleField_Child_Static.bcett.byml.zs",
    "Banc/InsideGanonCastle/InsideGanonCastle_Static.bcett.byml.zs",
    "Banc/KokiriForest/KokiriForest_Adult_Static.bcett.byml.zs",
    "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs",
    "Banc/Market/Market_Adult_Static.bcett.byml.zs",
    "Banc/Market/Market_Child_Static.bcett.byml.zs",
    "Banc/ZoraFountain/ZoraFountain_Adult_Static.bcett.byml.zs",
    "Banc/ZoraFountain/ZoraFountain_Child_Static.bcett.byml.zs",
];
const SENSOR: &str = "LocationArea";
const PRESENCE: &str = "Presence";

fn is_sensor(a: &Node) -> bool {
    a.get("Gyaml").and_then(Node::as_str) == Some(SENSOR)
}

pub fn stage_sensors(rf: &mut crate::romfs::Romfs, late: &mut Vec<crate::staging::Out>, work: &std::path::Path) -> Res<()> {
    for map in SENSOR_MAPS {
        crate::story_skip::stage_late_file(rf, late, work, map, |raw| {
            let mut y: Byml = Byml::parse(raw)?;
            let actors: &mut Vec<Node> = y.root.get_mut("Actors").and_then(Node::as_arr_mut).ok_or(Error::Format("area intros: a map has no actor list"))?;
            let removed: usize = actors.iter_mut().filter(|a| is_sensor(a)).map(|a| a.remove(PRESENCE)).filter(|r| *r).count();
            if removed == 0 {
                return Err(Error::Format("area intros: a map has no area sensor that waits for a flag, the game files differ"));
            }
            y.write()
        })?;
    }
    Ok(())
}

pub fn stage_clouds(rf: &mut crate::romfs::Romfs, late: &mut Vec<crate::staging::Out>, work: &std::path::Path) -> Res<()> {
    let path: &str = crate::world_map_fog::FILE;
    let at: Option<usize> = late.iter().position(|o| o.path == path);
    let from: Vec<u8> = match at {
        Some(i) => late.remove(i).z,
        None => crate::staging::staged(work, path)?.map_or_else(|| rf.read(path), Ok)?,
    };
    let mut raw: Vec<u8> = rf.zs.decompress(&from)?;
    crate::world_map_fog::cut(&mut raw)?;
    let z: Vec<u8> = crate::title_logo::repack(&from, &raw)?;
    late.push(crate::staging::Out { path: path.to_string(), z, old: raw.len(), new: raw.len() });
    Ok(())
}

pub fn start_flags() -> Vec<(String, bool)> {
    INTROS.iter().map(|s| (format!("{PLAYED}{s}"), true)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/flags.json")).unwrap()
    }

    #[test]
    fn feat_skipped_area_intros_are_played_and_leave_every_area_unvisited() {
        let f: Vec<(String, bool)> = start_flags();
        assert!(f.iter().all(|(n, v)| *v && n.starts_with("HavePlayedEvent.")), "{f:?}");
        let mut names: Vec<&String> = f.iter().map(|(n, _)| n).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 25);
        assert!(f.contains(&("HavePlayedEvent.Dm_Kakariko_0000".to_string(), true)));
        assert!(f.contains(&("HavePlayedEvent.Goto_SpritTemple".to_string(), true)));
    }

    #[test]
    fn feat_a_first_visit_to_any_area_shows_its_name_without_a_scene() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let work: &std::path::Path = std::path::Path::new("no such work folder");
        let mut late: Vec<crate::staging::Out> = Vec::new();
        stage_titles(&mut rf, &mut late, work).unwrap();
        assert_eq!(late.len(), 1);
        let old: Byml = rf.read_byml(crate::now_playing::TABLE).unwrap();
        let new: Byml = Byml::parse(&rf.zs.decompress(&late[0].z).unwrap()).unwrap();
        let (a, b): (&[Node], &[Node]) = (old.root.as_arr().unwrap(), new.root.as_arr().unwrap());
        assert_eq!(a.len(), b.len());
        let mut cleared: Vec<&str> = Vec::new();
        for (x, y) in a.iter().zip(b) {
            let id: &str = x.get("__RowId").and_then(Node::as_str).unwrap();
            let mut want: Node = x.clone();
            if x.get(TITLE_IN_SCENE) == Some(&Node::Bool(true)) {
                assert!(want.remove(TITLE_IN_SCENE));
                cleared.push(id);
            }
            assert_eq!(y.get(TITLE_IN_SCENE), None, "{id}");
            assert_eq!(*y, want, "{id}");
        }
        assert_eq!(cleared.len(), 33);
        for c in crate::entr::pools::DUNGEONS {
            assert!(cleared.contains(&location_file(c.map).as_str()), "{}", c.map);
        }
        assert!(cleared.contains(&location_file("HyruleField").as_str()));
        assert!(stage_titles(&mut rf, &mut late, work).is_err());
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
            assert!(!INTROS.contains(&keep), "{keep}");
        }
    }

    #[test]
    fn every_scene_the_intro_skip_marks_is_here_unless_the_story_skip_owns_it() {
        for n in crate::start_state::FIRST_VISIT {
            let theirs: bool = crate::story_skip::TEMPLE_FLAGS.contains(&format!("{PLAYED}{n}").as_str()) || n == "Dm_ZoraRiver_0000";
            assert!(theirs || INTROS.contains(&n), "{n}");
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
        for scene in INTROS {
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
        for c in &CUTS {
            let b: &Bf = if c.flow == "Entry_LonLonRanch" { &ranch } else { &arrive };
            let f: &Flow = b.flows.iter().find(|f| f.name == c.flow).unwrap();
            let entry: &str = c.entry.unwrap_or("EntryPoint0");
            let main: u16 = f.entries.iter().find(|e| e.name == entry).unwrap().main;
            let banner: String = format!("{}.{}", BANNER.0, BANNER.1);
            let shown: Vec<String> = reach(f, main).into_iter().map(|i| &f.events[i].kind).filter(|k| action_of(f, k).as_ref() == Some(&banner)).map(|k| param(k, "LocationName").unwrap()).collect();
            assert_eq!(shown, [location_file(c.location)], "{}", c.scene);
        }

        let (flags, steps, calls, scenes) = walk(&arrive, "Dm_SY_BancChangeArrive", "Dm_SY_BancChangeArrive_Market");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert_eq!(flags, ["HavePlayedEvent.Dm_HrlCastle_0005"]);
        assert!(steps.is_empty());
        assert!(calls.contains(&":SubFlow_CustomMoveCamera".to_string()) && calls.contains(&"Goto_HyruleCastle:Goto_HyruleCastle_EntryMarket".to_string()), "{calls:?}");

        let (flags, mut steps, calls, scenes) = walk(&arrive, "Dm_SY_BancChangeArrive", "Goto_ZoraDomain");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert_eq!(flags, ["HavePlayedEvent.Dm_Zora_0000"]);
        steps.sort();
        assert_eq!(steps, ["Get_StoneOfWater:Step03", "Get_StoneOfWater:Step03_Impa"]);
        assert_eq!(calls, [":EntryPoint0"]);

        let (mut flags, steps, calls, scenes) = walk(&ranch, "Entry_LonLonRanch", "EntryPoint0");
        assert!(scenes.is_empty(), "{scenes:?}");
        assert!(steps.is_empty());
        assert_eq!(calls, before.2);
        for w in ["HavePlayedEvent.Dm_LonLon_0010", "LonLonRanch_IsVisited_Child"] {
            assert!(flags.contains(&w.to_string()), "{w}: {flags:?}");
        }
        // Malon's flags the event writes after the scene are all still reached.
        flags.retain(|n| !n.starts_with(PLAYED) && n != "LonLonRanch_IsVisited_Child");
        let mut was: Vec<String> = before.0.clone();
        flags.sort();
        was.sort();
        assert_eq!(flags, was);
        assert_eq!(before.3, ["Dm_LonLon_0010"]);
    }

    #[test]
    fn a_build_with_the_setting_stages_the_cuts() {
        let src: &str = include_str!("slice/edit.rs");
        let at: usize = src.find("crate::area_intros::stage_flows(").expect("edit.rs no longer stages the Market, Zora's Domain and Lon Lon Ranch cuts");
        assert!(src[..at].rfind("if p.area_intros {").is_some_and(|i| at - i < 200));
    }

    #[test]
    fn feat_every_build_lets_the_areas_show_their_own_names() {
        let src: &str = include_str!("slice/edit.rs");
        assert!(src.contains("\n    crate::area_intros::stage_titles(&mut rf, &mut late, &work)?;"));
    }

    #[test]
    fn feat_every_build_keeps_the_area_sensors_present() {
        let src: &str = include_str!("slice/edit.rs");
        assert!(src.contains("\n    crate::area_intros::stage_sensors(&mut rf, &mut late, &work)?;"));
        let read: Vec<String> = crate::required::list(&crate::slice::data::Data::load().unwrap());
        assert!(SENSOR_MAPS.iter().all(|m| read.iter().any(|r| r == m)));
    }

    fn actors(y: &Byml) -> &[Node] {
        y.root.get("Actors").and_then(Node::as_arr).unwrap_or(&[])
    }

    #[test]
    fn feat_every_location_area_sensor_is_always_present() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let mut gated: Vec<String> = Vec::new();
        for f in rf.list("Banc").unwrap().into_iter().filter(|f| f.ends_with(".bcett.byml.zs")) {
            let y: Byml = rf.read_byml(&f).unwrap();
            gated.extend(actors(&y).iter().filter(|a| is_sensor(a) && a.get(PRESENCE).is_some()).map(|_| f.clone()));
        }
        gated.sort();
        assert_eq!(gated, SENSOR_MAPS);

        let work: &std::path::Path = std::path::Path::new("no such work folder");
        let mut late: Vec<crate::staging::Out> = Vec::new();
        stage_sensors(&mut rf, &mut late, work).unwrap();
        let paths: Vec<&str> = late.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(paths, SENSOR_MAPS);
        for o in &late {
            let mut want: Byml = rf.read_byml(&o.path).unwrap();
            let new: Byml = Byml::parse(&rf.zs.decompress(&o.z).unwrap()).unwrap();
            assert!(actors(&new).iter().filter(|a| is_sensor(a)).all(|a| a.get(PRESENCE).is_none()), "{}", o.path);
            let old: &mut Vec<Node> = want.root.get_mut("Actors").and_then(Node::as_arr_mut).unwrap();
            let cleared: usize = old.iter_mut().filter(|a| is_sensor(a)).map(|a| a.remove(PRESENCE)).filter(|r| *r).count();
            assert_eq!(cleared, 1, "{}", o.path);
            assert_eq!(new.root, want.root, "{}", o.path);
        }
        assert!(stage_sensors(&mut rf, &mut late, work).is_err());
    }

    #[test]
    fn feat_every_build_uncouples_the_world_map_clouds() {
        let src: &str = include_str!("slice/edit.rs");
        assert!(src.contains("\n    crate::area_intros::stage_clouds(&mut rf, &mut late, &work)?;"));
        let read: Vec<String> = crate::required::list(&crate::slice::data::Data::load().unwrap());
        assert!(read.iter().any(|r| r == crate::world_map_fog::FILE));
    }

    #[test]
    fn the_cut_clouds_stay_packed_and_the_item_button_icon_draws_over_them() {
        let p: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !p.is_dir() {
            eprintln!("skipped: no romfs at {}, set OOTRR_ROMFS", p.display());
            return;
        }
        let mut rf: crate::romfs::Romfs = crate::romfs::Romfs::open(&p).unwrap();
        let mut late: Vec<crate::staging::Out> = Vec::new();
        let t: std::time::Instant = std::time::Instant::now();
        stage_clouds(&mut rf, &mut late, std::path::Path::new("no such work folder")).unwrap();
        let game: usize = rf.read(crate::world_map_fog::FILE).unwrap().len();
        eprintln!("staged in {} ms, {} bytes, the game's {game}", t.elapsed().as_millis(), late[0].z.len());
        assert_eq!((late.len(), late[0].path.as_str()), (1, crate::world_map_fog::FILE));
        assert!(late[0].z.len() < game * 2);

        let dir: std::path::PathBuf = std::env::temp_dir().join(format!("ootrr_clouds_{}", std::process::id()));
        let root: std::path::PathBuf = dir.join("load").join("mod");
        let out: std::path::PathBuf = root.join("romfs").join(crate::world_map_fog::FILE);
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, &late[0].z).unwrap();
        let notes: Vec<String> = crate::hud_icon::apply(&root, &p).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&std::fs::read(&out).unwrap()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(notes.len(), 1);
        assert!(crate::hud_icon::drawn(&raw) && crate::world_map_fog::drawn(&raw));
        let staged: Vec<u8> = rf.zs.decompress(&late[0].z).unwrap();
        let ts: Vec<crate::tex::bntx::Tex> = crate::tex::bntx::parse(&raw).unwrap();
        assert!(ts.iter().filter(|t| t.name.starts_with("MapTexWorldCloud_")).all(|t| raw[t.off..t.off + t.size] == staged[t.off..t.off + t.size]));
    }
}
