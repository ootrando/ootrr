use std::collections::HashMap as Map;
use std::sync::OnceLock as Once;

use ootrr_core::enemy_rando::data as ed;
use ootrr_core::fight::view::{class_display, human as core_human, human_class, verb_display};
use ootrr_core::json::{self as jn, Json as J};

const TEXT: &str = include_str!("../../data/devtools_human_names.json");

const MAP_TAGS: [&str; 6] = ["Child", "Adult", "MQ", "Alternative", "Static", "Dynamic"];
const SMALL_WORDS: [&str; 5] = ["Of", "The", "And", "In", "To"];

const MAP_OVERRIDES: [(&str, &str); 22] = [
    ("InsideJabuJabuBelly", "Inside Jabu-Jabu's Belly"),
    ("InsideGanonCastle", "Ganon's Castle"),
    ("GanonTower", "Ganon's Tower"),
    ("GanonCastleExterior", "Ganon's Castle Exterior"),
    ("ZorasDomain", "Zora's Domain"),
    ("ZoraDomain", "Zora's Domain"),
    ("ZorasFountain", "Zora's Fountain"),
    ("ZoraFountain", "Zora's Fountain"),
    ("ZorasRiver", "Zora's River"),
    ("ZoraRiver", "Zora's River"),
    ("LinkHouse", "Link's House"),
    ("LinksHouse", "Link's House"),
    ("DodongoCavern", "Dodongo's Cavern"),
    ("DodongosCavern", "Dodongo's Cavern"),
    ("DekuTree", "Inside the Deku Tree"),
    ("BottomOfTheWell", "Bottom of the Well"),
    ("TempleOfTime", "Temple of Time"),
    ("ChamberOfSages", "Chamber of Sages"),
    ("GerudoTrainingGround", "Gerudo Training Ground"),
    ("LonLonRanch", "Lon Lon Ranch"),
    ("DeathMountainTrail", "Death Mountain Trail"),
    ("DeathMountainCrater", "Death Mountain Crater"),
];

const TEX_SUFFIXES: [(&str, &str); 9] = [
    ("_Alb", "Albedo"),
    ("_Nrm", "Normal"),
    ("_Rgh", "Roughness"),
    ("_Emm", "Emissive"),
    ("_Emi", "Emissive"),
    ("_Mtl", "Metallic"),
    ("_Msk", "Mask"),
    ("_Ao", "AO"),
    ("_Spm", "Specular"),
];

struct Dict {
    classes: Map<String, (String, String)>,
    ev_actions: Map<String, String>,
}

fn dict() -> &'static Dict {
    static CACHE: Once<Dict> = Once::new();
    CACHE.get_or_init(|| {
        let mut classes: Map<String, (String, String)> = Map::new();
        let mut ev_actions: Map<String, String> = Map::new();
        let Ok(root) = jn::parse(TEXT) else {
            return Dict { classes, ev_actions };
        };
        if let Some(J::Obj(entries)) = root.get("classes") {
            for (k, v) in entries {
                if let Some(arr) = v.as_arr()
                    && let (Some(t), Some(s)) = (arr.first().and_then(J::as_str), arr.get(1).and_then(J::as_str))
                {
                    classes.insert(k.clone(), (t.to_string(), s.to_string()));
                }
            }
        }
        if let Some(J::Obj(entries)) = root.get("eventflow_actions") {
            for (k, v) in entries {
                if let Some(s) = v.as_str() {
                    ev_actions.insert(k.clone(), s.to_string());
                }
            }
        }
        Dict { classes, ev_actions }
    })
}

fn title_words(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out: String = String::new();
    for (i, &c) in cs.iter().enumerate() {
        if c == '_' {
            out.push(' ');
            continue;
        }
        let prev: Option<char> = i.checked_sub(1).map(|j| cs[j]);
        let next: Option<char> = cs.get(i + 1).copied();
        let cut: bool = c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase() || (p.is_uppercase() && next.is_some_and(char::is_lowercase)));
        if cut {
            out.push(' ');
        }
        out.push(c);
    }
    out.split_whitespace()
        .enumerate()
        .map(|(i, w)| if i > 0 && SMALL_WORDS.contains(&w) { w.to_lowercase() } else { w.to_string() })
        .collect::<Vec<String>>()
        .join(" ")
}

pub fn map_name(raw: &str) -> String {
    let clean: &str = raw.trim();
    if clean.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = clean.split('_').collect();
    let mut tags: Vec<&str> = Vec::new();
    let mut name_parts: Vec<&str> = Vec::new();
    for p in parts {
        if MAP_TAGS.contains(&p) {
            tags.push(p);
        } else if !p.is_empty() {
            name_parts.push(p);
        }
    }
    let joined: String = name_parts.join("_");
    let base: String = MAP_OVERRIDES
        .iter()
        .find(|(k, _)| *k == joined)
        .map(|(_, v)| (*v).to_string())
        .unwrap_or_else(|| title_words(&joined));
    if tags.is_empty() {
        return base;
    }
    let tag_str: Vec<&str> = tags
        .into_iter()
        .map(|t| match t {
            "MQ" => "MQ",
            "Child" => "Child",
            "Adult" => "Adult",
            "Alternative" => "Alt",
            "Static" => "Static",
            "Dynamic" => "Dynamic",
            x => x,
        })
        .collect();
    format!("{base} ({})", tag_str.join(", "))
}

pub fn actor_name(gyaml: &str) -> String {
    let clean: &str = gyaml.trim();
    if clean.is_empty() {
        return String::new();
    }
    if let Ok(table) = ed::data()
        && let Some(k) = table.kinds.get(clean)
        && !k.name.is_empty()
    {
        return k.name.clone();
    }
    let trimmed: &str = clean
        .strip_prefix("Enemy_C_")
        .or_else(|| clean.strip_prefix("Enemy_"))
        .or_else(|| clean.strip_prefix("Npc_"))
        .or_else(|| clean.strip_prefix("DgnObj_"))
        .or_else(|| clean.strip_prefix("FldObj_"))
        .or_else(|| clean.strip_prefix("Obj_"))
        .or_else(|| clean.strip_prefix("Weapon_"))
        .or_else(|| clean.strip_prefix("Item_"))
        .unwrap_or(clean);
    let out: String = title_words(trimmed);
    if out.is_empty() { clean.to_string() } else { out }
}

pub fn module_name(path: &str) -> String {
    let file: &str = path.rsplit('/').next().unwrap_or(path);
    let stem: &str = file
        .strip_suffix(".ainb")
        .or_else(|| file.strip_suffix(".ain"))
        .unwrap_or(file);
    let stem: &str = stem
        .strip_suffix(".module")
        .unwrap_or(stem);
    let stem: &str = stem
        .strip_suffix(".logic")
        .unwrap_or(stem);
    if let Some((left, hash)) = stem.rsplit_once("_Prefab_") {
        return match left.split_once("_Level_Room_") {
            Some((mp, room)) => format!("{}, Room {} ({hash})", map_name(mp), room.trim_start_matches('0').max("0")),
            None => format!("{} ({hash})", map_name(left)),
        };
    }
    let parts: Vec<&str> = stem.split('.').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 {
        let head: String = actor_name(parts[0]);
        let tail: String = parts[1..].iter().map(|p| core_human(p)).collect::<Vec<String>>().join(" · ");
        return format!("{head}: {tail}");
    }
    title_words(stem)
}

pub fn verb_label(id: u32) -> Option<String> {
    let (title, _): (&str, &str) = verb_display(id)?;
    Some(format!("{title} ({id})"))
}

pub fn field_label(key: &str) -> String {
    core_human(key)
}

pub fn node_class(cls: &str) -> (String, String) {
    let clean: &str = cls.trim();
    if clean.is_empty() {
        return (String::new(), String::new());
    }
    if let Some((t, s)) = class_display(clean) {
        return (t.to_string(), s.to_string());
    }
    let d: &Dict = dict();
    if let Some((t, s)) = d.classes.get(clean) {
        return (t.clone(), s.clone());
    }
    if let Some((left, right)) = clean.split_once('?')
        && !left.is_empty()
        && !right.is_empty()
    {
        let q: String = d
            .ev_actions
            .get(right)
            .cloned()
            .unwrap_or_else(|| core_human(right.strip_prefix("Demo_").unwrap_or(right)));
        let who: String = if left == "EventSystemActor" || left == "GameSystemActor" {
            String::new()
        } else {
            actor_name(left)
        };
        let mut title: String = if who.is_empty() { q } else { format!("{who}: {q}") };
        if !title.ends_with('?') {
            title.push('?');
        }
        return (title, format!("EventFlow query ({clean})"));
    }
    if let Some((left, right)) = clean.split_once('.')
        && !clean.ends_with(".module")
        && !clean.ends_with(".ainb")
        && !left.is_empty()
        && !right.is_empty()
    {
        let act: String = d
            .ev_actions
            .get(right)
            .cloned()
            .unwrap_or_else(|| core_human(right.strip_prefix("Demo_").unwrap_or(right)));
        let who: String = if left == "EventSystemActor" || left == "GameSystemActor" {
            String::new()
        } else {
            actor_name(left)
        };
        let title: String = if who.is_empty() { act } else { format!("{who}: {act}") };
        return (title, format!("EventFlow action ({clean})"));
    }
    if let Some((t, s)) = human_class(clean) {
        return (t, s);
    }
    if let Some(rest) = clean.strip_prefix("ActorLogic") {
        let body: &str = rest.trim_start_matches('_');
        let title: String = if body.is_empty() { "Actor logic".to_string() } else { core_human(body) };
        return (title, "Scene actor logic binding".to_string());
    }
    if let Some(rest) = clean.strip_prefix("Hold")
        && !rest.is_empty()
    {
        return (core_human(rest), "Continuous logic check".to_string());
    }
    if let Some(rest) = clean.strip_prefix("Trigger")
        && !rest.is_empty()
    {
        return (core_human(rest), "One-shot logic trigger".to_string());
    }
    if let Some(rest) = clean.strip_prefix("Operate")
        && !rest.is_empty()
    {
        return (core_human(rest), "Logic operator".to_string());
    }
    if let Some(rest) = clean.strip_prefix("SeqOneShot")
        && !rest.is_empty()
    {
        return (core_human(rest), "Sequence one-shot step".to_string());
    }
    if let Some(rest) = clean.strip_prefix("SeqExecute")
        && !rest.is_empty()
    {
        return (core_human(rest), "Sequence action step".to_string());
    }
    if let Some(rest) = clean.strip_prefix("SeqQuery")
        && !rest.is_empty()
    {
        return (core_human(rest), "Sequence query".to_string());
    }
    if let Some(rest) = clean.strip_prefix("SeqSelector")
        && !rest.is_empty()
    {
        let mut t: String = core_human(rest);
        if !t.ends_with('?') {
            t.push('?');
        }
        return (t, "Sequence branch".to_string());
    }
    if let Some(rest) = clean.strip_prefix("ModuleIF_") {
        return (format!("Module {}", core_human(rest)), "Module interface pin".to_string());
    }
    (core_human(clean), String::new())
}

pub fn flag_name(raw: &str) -> String {
    let clean: &str = raw.trim();
    if clean.is_empty() {
        return String::new();
    }
    if clean.starts_with("0x") && clean.len() > 2 && clean[2..].chars().all(|c| c.is_ascii_hexdigit()) {
        return clean.to_string();
    }
    if let Some(rest) = clean.strip_prefix("DungeonRoomStep.") {
        let parts: Vec<&str> = rest.split('.').collect();
        if let [mp, room, field] = parts.as_slice() {
            let room_num: &str = room.strip_prefix("DungeonRoom").unwrap_or(room).trim_start_matches('0');
            let room_num: &str = if room_num.is_empty() { "0" } else { room_num };
            let what: String = match *field {
                "ClearRoom" => "Cleared".to_string(),
                "BeenInTheRoom" => "Visited".to_string(),
                "ClearAutoSave" => "Clear Auto-Save".to_string(),
                "Step" => "Step".to_string(),
                x => core_human(x),
            };
            return format!("{}, Room {room_num} {what}", map_name(mp));
        }
        if let [mp, room] = parts.as_slice() {
            let room_num: &str = room.strip_prefix("DungeonRoom").unwrap_or(room).trim_start_matches('0');
            let room_num: &str = if room_num.is_empty() { "0" } else { room_num };
            return format!("{}, Room {room_num}", map_name(mp));
        }
        if let [mp] = parts.as_slice() {
            return format!("{}, Dungeon Progress", map_name(mp));
        }
    }
    if let Some(hash) = clean.strip_prefix("IsTreasureBoxOpen.") {
        return format!("Chest Opened ({hash})");
    }
    if let Some(rest) = clean.strip_prefix("IsGoldSkullDead.") {
        let hash: &str = rest.strip_prefix("IsGoldSkullDead_").unwrap_or(rest);
        return format!("Gold Skulltula Killed ({hash})");
    }
    if let Some(hash) = clean.strip_prefix("IsChainLockDoorOpen.") {
        return format!("Locked Door Opened ({hash})");
    }
    if let Some(hash) = clean.strip_prefix("HaveTalked_ScrubBusiness.") {
        return format!("Talked to Business Scrub ({hash})");
    }
    if let Some(hash) = clean.strip_prefix("IsAttacked_ScrubBusiness.") {
        return format!("Hit Business Scrub ({hash})");
    }
    if let Some(hash) = clean.strip_prefix("IsNPC_ScrubBusiness.") {
        return format!("Business Scrub Surrendered ({hash})");
    }
    if let Some(ev) = clean.strip_prefix("HavePlayedEvent.") {
        return format!("Event Played: {}", title_words(ev));
    }
    if let Some(npc) = clean.strip_prefix("NpcFairyColor.") {
        return format!("Fairy Color: {}", actor_name(npc));
    }
    if let Some(rest) = clean.strip_prefix("AutogenGameDataLogicNode.") {
        return format!("Auto Logic Flag ({rest})");
    }
    if clean.contains('.') {
        return clean.split('.').map(core_human).collect::<Vec<String>>().join(" › ");
    }
    core_human(clean)
}

pub fn material_name(raw: &str) -> String {
    let clean: &str = raw.trim();
    if clean.is_empty() {
        return String::new();
    }
    let body: &str = clean
        .strip_prefix("Mt_")
        .or_else(|| clean.strip_prefix("M_"))
        .or_else(|| clean.strip_prefix("Mat_"))
        .unwrap_or(clean);
    core_human(body)
}

pub fn texture_name(raw: &str) -> String {
    let clean: &str = raw.trim();
    if clean.is_empty() {
        return String::new();
    }
    for (suf, label) in TEX_SUFFIXES {
        if let Some(stem) = clean.strip_suffix(suf) {
            return format!("{} ({label})", actor_name(stem));
        }
    }
    actor_name(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_human_node_classes_cover_ai_logic_sequence_and_eventflow() {
        assert_eq!(node_class("BoolSelector").0, "Check condition");
        assert_eq!(node_class("ActorLogicShutter").0, "Barred door / shutter");
        assert_eq!(node_class("OperateAND").0, "All true (AND)");
        assert_eq!(node_class("HoldGameDataGetBoolSimple").0, "Read flag");
        assert_eq!(node_class("TriggerDungeonRoomStepClear").0, "Mark room cleared");
        assert_eq!(node_class("SeqOneShotCloseScreen").0, "Close UI screen");
        assert_eq!(node_class("EventSystemActor.Demo_FlagON").0, "Set flag true");
        assert_eq!(node_class("Npc_Zelda_Child.Demo_Talk").0, "Zelda Child: Talk");
        assert_eq!(node_class("SeqSelectorCustomCheck").0, "Custom check?");
        assert_eq!(node_class("HoldCustomSensor").0, "Custom sensor");
    }

    #[test]
    fn feat_human_maps_actors_verbs_and_modules_format_cleanly() {
        assert_eq!(map_name("KokiriForest_Child"), "Kokiri Forest (Child)");
        assert_eq!(map_name("BottomOfTheWell_MQ"), "Bottom of the Well (MQ)");
        assert_eq!(map_name("InsideJabuJabuBelly"), "Inside Jabu-Jabu's Belly");
        assert_eq!(actor_name("Enemy_Moblin_Club"), "Moblin (Club)");
        assert_eq!(actor_name("Obj_Heart_Piece"), "Heart Piece");
        assert_eq!(verb_label(112).as_deref(), Some("Attack (112)"));
        assert_eq!(module_name("Logic/BottomOfTheWell_Level_Room_06_Prefab_9f8c.logic.module.ainb"), "Bottom of the Well, Room 6 (9f8c)");
    }

    #[test]
    fn feat_human_flags_materials_and_textures_format_cleanly() {
        assert_eq!(flag_name("DungeonRoomStep.BottomOfTheWell.DungeonRoom004.ClearRoom"), "Bottom of the Well, Room 4 Cleared");
        assert_eq!(flag_name("DungeonRoomStep.ForestTemple_MQ.DungeonRoom009.BeenInTheRoom"), "Forest Temple (MQ), Room 9 Visited");
        assert_eq!(flag_name("IsTreasureBoxOpen.9143177002861777924"), "Chest Opened (9143177002861777924)");
        assert_eq!(flag_name("IsGoldSkullDead.IsGoldSkullDead_7152962033963346563"), "Gold Skulltula Killed (7152962033963346563)");
        assert_eq!(flag_name("0x000ff6ea"), "0x000ff6ea");
        assert_eq!(material_name("Mt_Body"), "Body");
        assert_eq!(texture_name("Enemy_LikeLike_Alb"), "Like Like (Albedo)");
    }

    #[test]
    fn feat_curated_dictionary_parses_all_entries() {
        let d: &Dict = dict();
        assert!(d.classes.len() >= 90, "expected >= 90 curated classes, got {}", d.classes.len());
        assert!(d.ev_actions.len() >= 20, "expected >= 20 eventflow actions, got {}", d.ev_actions.len());
    }
}
