use std::collections::BTreeSet as BS;

use crate::bfevfl::{Bf, Kind};
use crate::error::{Error, Res};
use crate::msbt;
use crate::romfs::Romfs;
use crate::sarc;
use crate::settings::seed::SeedFile;
use crate::slice::data::Data;
use crate::staging::{rewrite, Out};

pub mod area;
pub mod jokes;
pub mod mix;
mod prereq;
pub mod tiers;
pub mod wording;

pub use area::{area_in, area_of};
pub use mix::{pick, spread, Said};
pub use prereq::{assign, blocks, Blocks};

pub const FILE: &str = "EventFlowMsg/GossipStone.msbt";
pub const FLOW: &str = "Event/EventFlow/GossipStone.bfevfl.zs";
pub const GATES: [&str; 2] = ["Event112", "Event25"];
pub const TALK_GATE: &str = "Event90";
pub const TALK_SEEN: &str = "Event89";
pub const BALLOON_GATE: &str = "Event241";
pub const BALLOON: &str = "Event240";
pub const LABEL: &str = "GOSSIP_";
pub const COMMON: &str = "RumorCommon";
pub const FIRST: &str = "{0.3:0100}{0.2:5000}{3.0:0f0000}";
pub const NEXT: &str = "{0.2:5000}{0.3:0100}";
pub const PAGE: &str = "{0.4}";
pub const WIDTH: usize = 56;
pub const LINES: usize = 2;
pub const PAGES: usize = 3;
const SLOT: &str = "\u{1}";
/// The GOSSIP_ labels of the game: one per stone.
pub const STONES: usize = 40;
/// Item kinds no hint names: dungeon items and tokens.
pub const SKIP: [&str; 12] = [
    "SmallKey",
    "BossKey",
    "GanonBossKey",
    "Map",
    "Compass",
    "Token",
    "SmallKeyRing",
    "SilverRupee",
    "HideoutSmallKey",
    "HideoutSmallKeyRing",
    "TCGSmallKey",
    "TCGSmallKeyRing",
];
pub const MINOR: [&str; 4] = ["Piece of Heart", "Piece of Heart (Out of Logic)", "Piece of Heart (Treasure Chest Game)", "Heart Container"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub item: String,
    pub place: String,
    pub family: Option<&'static str>,
}

impl Hint {
    pub fn own(item: &str, place: String, child: bool) -> Hint {
        Hint { item: item_text(item), place, family: tiers::family_of(item, child) }
    }

    pub fn away(item: &str, place: String) -> Hint {
        Hint { item: item_text(item), place, family: None }
    }
}

pub fn item_text(name: &str) -> String {
    if let Some(t) = crate::slice::data::away().shown.get(name) {
        return t.clone();
    }
    if let Some(b) = crate::enemy_souls::of_item(name) {
        return format!("the {}", b.shown());
    }
    if let Some(t) = tiers::vague(name) {
        return t.to_string();
    }
    let ring: Option<String> = crate::key_rings::shown(name);
    let name: &str = ring.as_deref().unwrap_or(name);
    wording::of(crate::spoiler::hinted(name))
}

pub fn at_altar(item: &str) -> bool {
    crate::npc_hints::MEDALLIONS.iter().any(|(m, _)| *m == item)
}

pub fn candidates(d: &Data, seed: &SeedFile) -> Vec<Hint> {
    let mut seen: BS<(String, String)> = BS::new();
    let mut out: Vec<Hint> = Vec::new();
    let child: bool = tiers::child_wallet(seed);
    let told = |item: &str| !at_altar(item) && d.item(item).is_some_and(|i| i.adv && !SKIP.contains(&i.kind.as_str()) && !MINOR.contains(&item));
    for (loc, item) in &seed.placements {
        if !told(item) || crate::enemy_insanity::check::is_check(loc) {
            continue;
        }
        let Some(place) = area_in(d, seed, loc) else {
            continue;
        };
        if seen.insert((item.clone(), place.clone())) {
            out.push(Hint::own(item, place, child));
        }
    }
    // Archipelago: this slot's items in the other worlds.
    for (item, place) in crate::slice::data::away().items {
        if told(&item) && seen.insert((item.clone(), place.clone())) {
            out.push(Hint::away(&item, place));
        }
    }
    out
}

pub fn sentence(h: &Hint) -> String {
    format!("They say that {} lies in {}.", h.item, h.place)
}

pub fn wrap(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur: String = String::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + w.len() > WIDTH {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

pub fn markup(text: &str) -> Res<String> {
    if text.contains(['{', '}', '\\']) {
        return Err(Error::Format("hints: a hint holds a markup character"));
    }
    let lines: Vec<String> = wrap(text);
    let pages: Vec<String> = lines.chunks(LINES).map(|c| c.join("\n")).collect();
    if pages.len() > PAGES {
        return Err(Error::Format("hints: a hint needs more pages than the message box allows"));
    }
    let mut out: String = String::new();
    for (i, p) in pages.iter().enumerate() {
        out.push_str(if i == 0 { FIRST } else { NEXT });
        out.push_str(p);
        if i + 1 < pages.len() {
            out.push_str(PAGE);
        }
    }
    Ok(out)
}

pub fn markup_of(s: &Said) -> Res<String> {
    let Said::Item(Hint { place, family: Some(f), .. }) = s else {
        return markup(&s.text());
    };
    let slot: String = SLOT.repeat(tiers::longest(f)?);
    let h: Hint = Hint { item: slot.clone(), place: place.clone(), family: None };
    Ok(markup(&sentence(&h))?.replacen(&slot, &tiers::tag(f)?, 1))
}

pub fn labels(m: &msbt::Msbt) -> Vec<String> {
    let mut v: Vec<String> = m
        .names()
        .into_iter()
        .map(|x| x.0.to_string())
        .filter(|n| n.starts_with(LABEL) && !n.contains(COMMON))
        .collect();
    v.sort();
    v
}

pub fn apply(raw: &[u8], hints: &[Said]) -> Res<Vec<u8>> {
    apply_with(raw, hints, &Blocks::default())
}

fn apply_with(raw: &[u8], hints: &[Said], blocks: &Blocks) -> Res<Vec<u8>> {
    let mut es: Vec<sarc::Entry> = sarc::parse(raw)?;
    let e: &sarc::Entry = sarc::get(&es, FILE).ok_or(Error::Format("hints: the language archive has no gossip stone text"))?;
    let mut m: msbt::Msbt = msbt::parse(&e.data)?;
    let ls: Vec<String> = labels(&m);
    if ls.is_empty() {
        return Err(Error::Format("hints: no gossip stone labels found"));
    }
    for (l, h) in ls.iter().zip(assign(&ls, hints, blocks).iter()) {
        m.set_markup(l, &markup_of(h)?)?;
    }
    sarc::set(&mut es, FILE, m.write()?);
    tiers::put_names(&mut es, &tiers::told(hints))?;
    sarc::write(&es)
}

pub fn unmask(raw: &[u8]) -> Res<Vec<u8>> {
    let mut b: Bf = Bf::parse(raw)?;
    let mut done: usize = 0;
    let mut talk: usize = 0;
    for f in b.flows.iter_mut() {
        let seen: Option<u16> = f.events.iter().position(|e| e.name == TALK_SEEN).map(|i| i as u16);
        let skip: Option<u16> = f.events.iter().find(|e| e.name == BALLOON).and_then(|e| match &e.kind {
            Kind::Action { next, .. } => Some(*next),
            _ => None,
        });
        for e in f.events.iter_mut() {
            if e.name == TALK_GATE || e.name == BALLOON_GATE {
                let to: Option<u16> = if e.name == TALK_GATE { seen } else { skip };
                if let (Kind::Switch { cases, .. }, Some(to)) = (&mut e.kind, to) {
                    for c in cases.iter_mut() {
                        c.ev = to;
                    }
                    talk += 1;
                }
                continue;
            }
            if !GATES.contains(&e.name.as_str()) {
                continue;
            }
            if let Kind::Switch { cases, .. } = &mut e.kind {
                let to: u16 = cases.iter().find(|c| c.val == 0).map(|c| c.ev).ok_or(Error::Format("hints: a mask check has no true case"))?;
                for c in cases.iter_mut() {
                    c.ev = to;
                }
                done += 1;
            }
        }
    }
    if done != GATES.len() || talk != 2 {
        return Err(Error::Format("hints: the mask checks of the gossip stone flow were not found, the game files differ"));
    }
    let out: Vec<u8> = b.write_checked()?;
    Ok(out)
}

pub fn languages(rf: &Romfs) -> Res<Vec<String>> {
    let mut v: Vec<String> = rf.list("Mals")?.into_iter().filter(|f| f.ends_with(".Product.110.sarc.zs")).collect();
    v.sort();
    Ok(v)
}

pub fn chosen(d: &Data, seed: &SeedFile, on: bool) -> Res<Vec<Said>> {
    if on { pick(d, &crate::frost::plain(seed), STONES) } else { Ok(Vec::new()) }
}

pub fn stage(rf: &mut Romfs, d: &Data, seed: &SeedFile, hints: &[Said], keys: &[&'static str], npc: &crate::npc_hints::Opts, ganon_soul: bool) -> Res<Vec<Out>> {
    let plain: SeedFile = crate::frost::plain(seed);
    let shown: std::collections::BTreeMap<String, String> = crate::frost::shown_names(rf, d, seed)?;
    let mut told: Vec<crate::npc_hints::Edit> = crate::npc_hints::edits_shown(d, &plain, npc, &shown);
    if ganon_soul {
        told.extend(crate::npc_hints::ganon_soul_edits(d, &plain));
    }
    if hints.is_empty() && keys.is_empty() && told.is_empty() {
        return Ok(Vec::new());
    }
    let blocked: Blocks = blocks(d, &plain, hints);
    let mut outs: Vec<Out> = Vec::new();
    if !hints.is_empty() {
        let fams: Vec<&'static str> = tiers::told(hints);
        outs.push(rewrite(rf, FLOW, |raw| tiers::branch(&unmask(raw)?, &fams))?);
    }
    let counted: std::collections::BTreeSet<&str> = keys.iter().copied().collect();
    for f in languages(rf)? {
        let english: bool = crate::dungeon_text::is_english(&f);
        outs.push(rewrite(rf, &f, |raw| {
            let mut b: Vec<u8> = raw.to_vec();
            if !hints.is_empty() {
                b = apply_with(&b, hints, &blocked)?;
            }
            if !keys.is_empty() {
                b = crate::dungeon_text::apply_rings(&b, keys, &counted, english, &crate::key_rings::amount)?;
            }
            if !told.is_empty() {
                b = crate::npc_hints::apply(&b, &told)?;
            }
            Ok(b)
        })?);
    }
    Ok(outs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_hint_is_one_page_with_the_game_prefix() {
        let h: Hint = Hint { item: "the Hookshot".to_string(), place: "Goron City".to_string(), family: None };
        let m: String = markup(&sentence(&h)).unwrap();
        assert!(m.starts_with(FIRST));
        assert!(m.ends_with("They say that the Hookshot lies in Goron City."));
        assert!(!m.contains(PAGE));
    }

    #[test]
    fn a_long_hint_breaks_into_lines_and_pages() {
        let h: Hint = Hint {
            item: "a Progressive Strength Upgrade".to_string(),
            place: "the Haunted Wasteland near the Desert Colossus".to_string(),
            family: None,
        };
        let t: String = sentence(&h);
        let lines: Vec<String> = wrap(&t);
        assert!(lines.iter().all(|l| l.len() <= WIDTH));
        let m: String = markup(&t).unwrap();
        assert_eq!(m.matches('\n').count() + m.matches(PAGE).count() + 1, lines.len());
    }

    #[test]
    fn markup_characters_are_refused() {
        assert!(markup("a {0.4} b").is_err());
        let long: String = "word ".repeat(120);
        assert!(markup(&long).is_err());
    }

    #[test]
    fn the_first_talk_skips_the_mask_introduction() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let z: Vec<u8> = rf.read(FLOW).unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&z).unwrap();
        let out: Vec<u8> = unmask(&raw).unwrap();
        let b: Bf = Bf::parse(&out).unwrap();
        let f = &b.flows[0];
        let at = |n: &str| f.events.iter().position(|e| e.name == n).unwrap() as u16;
        let cases = |n: &str| match &f.events[at(n) as usize].kind {
            Kind::Switch { cases, .. } => cases.iter().map(|c| c.ev).collect::<Vec<u16>>(),
            _ => Vec::new(),
        };
        assert_eq!(cases(TALK_GATE), vec![at(TALK_SEEN); 2]);
        let skip: u16 = match &f.events[at(BALLOON) as usize].kind {
            Kind::Action { next, .. } => *next,
            _ => 0,
        };
        assert_eq!(cases(BALLOON_GATE), vec![skip]);
    }

    #[test]
    fn every_stone_gets_a_hint_and_copies_stand_apart() {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS");
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let raw: Vec<u8> = rf.read_zs("Mals/USen.Product.110.sarc.zs").unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        let m: msbt::Msbt = msbt::parse(&sarc::get(&es, FILE).unwrap().data).unwrap();
        let ls: Vec<String> = labels(&m);
        assert_eq!(ls.len(), STONES);
        let hs: Vec<Said> = (0..STONES / 2).flat_map(|n| [Said::Hero(format!("Area {n}")), Said::Hero(format!("Area {n}"))]).collect();
        let out: Vec<u8> = apply(&raw, &hs).unwrap();
        let es: Vec<sarc::Entry> = sarc::parse(&out).unwrap();
        let m: msbt::Msbt = msbt::parse(&sarc::get(&es, FILE).unwrap().data).unwrap();
        let said: Vec<String> = ls.iter().map(|l| msbt::to_markup(&m.text(l).unwrap())).collect();
        for (i, a) in said.iter().enumerate() {
            assert!(a.contains("on the way of the hero"), "{a}");
            for (k, b) in said.iter().enumerate() {
                if i != k && a == b {
                    assert_ne!(mix::stone_area(&ls[i]), mix::stone_area(&ls[k]), "{a}");
                }
            }
        }
    }

    #[test]
    fn the_item_article_follows_the_progressive_name() {
        assert_eq!(item_text("Hookshot"), "the Hookshot");
        assert_eq!(item_text("Progressive Hookshot"), "a grappling tool");
        assert_eq!(item_text("Rupees (Treasure Chest Game) (20)"), "a red rupee");
        assert_eq!(item_text("Piece of Heart (Out of Logic)"), "a Piece of Heart");
    }

    #[test]
    fn medallions_are_left_to_the_altar_and_stones_are_still_told() {
        let d: Data = Data::load().unwrap();
        for (i, (m, _)) in crate::npc_hints::MEDALLIONS.iter().enumerate() {
            assert!(at_altar(m) && d.item(m).is_some_and(|x| x.adv), "{m}");
            let put: std::collections::BTreeMap<String, String> = [
                ("KF Midos Top Left Chest".to_string(), m.to_string()),
                ("HF Southeast Grotto Chest".to_string(), ["Kokiri Emerald", "Goron Ruby", "Zora Sapphire"][i % 3].to_string()),
            ]
            .into();
            let seed: SeedFile = SeedFile::new("altar", &crate::settings::Settings::default(), &d.scan.game, put).unwrap();
            let got: Vec<String> = candidates(&d, &seed).into_iter().map(|h| h.item).collect();
            assert_eq!(got, vec![item_text(["Kokiri Emerald", "Goron Ruby", "Zora Sapphire"][i % 3])], "{m}");
        }
    }

    #[test]
    fn the_new_menu_scrubs_hint_their_dungeon_or_area_like_their_neighbours() {
        let d: Data = Data::load().unwrap();
        for (n, near) in [
            ("Dodongos Cavern Business Scrub", "Dodongos Cavern Map Chest"),
            ("Bottom of the Well Business Scrub", "Bottom of the Well Map Chest"),
            ("Shadow Temple Business Scrub", "Shadow Temple Map Chest"),
            ("HF Grotto South of LLR Wall Business Scrub Seeds", "HF Cow Grotto Cow"),
            ("HF Grotto South of LLR Wall Business Scrub Nuts", "HF Cow Grotto Cow"),
            ("HF Grotto South of LLR Wall Business Scrub Bombs", "HF Cow Grotto Cow"),
            ("LW Theater Business Scrub Potion", "LW Deku Scrub Near Bridge"),
            ("LW Theater Business Scrub Bug", "LW Deku Scrub Near Bridge"),
        ] {
            let want: Option<String> = area_of(&d, near);
            assert!(want.is_some(), "{near}");
            assert_eq!(area_of(&d, n), want, "{n}");
        }
    }

    #[test]
    fn a_location_nothing_else_knows_is_placed_by_its_name() {
        let d: Data = Data::load().unwrap();
        for l in &d.cat.locs {
            assert!(area_of(&d, &l.name).is_some(), "{}", l.name);
        }
        for (n, want) in [
            ("HF Made Up Spot", "Hyrule Field"),
            ("LW Made Up Spot", "the Lost Woods"),
            ("GF Made Up Spot", "the Gerudo Fortress"),
            ("Hideout Made Up Spot", "the Gerudo Fortress"),
            ("DMT Made Up Spot", "Death Mountain Trail"),
            ("OGC Made Up Spot", "the area outside Ganon's Castle"),
            ("Dodongos Cavern Made Up Spot", "Dodongo's Cavern"),
            ("Bottom of the Well Made Up Spot", "the Bottom of the Well"),
            ("Shadow Temple Made Up Spot", "the Shadow Temple"),
            ("Ganons Castle Made Up Spot", "Ganon's Castle"),
        ] {
            assert_eq!(area_of(&d, n).as_deref(), Some(want), "{n}");
        }
        for n in ["Nowhere", "Business Scrub"] {
            assert_eq!(area_of(&d, n), None, "{n}");
        }
    }

    #[test]
    fn feat_stage_writes_bearded_man_hint_only_when_ganon_soul_on() {
        let Some(root) = ootrr_game::test_romfs::env_os() else {
            return;
        };
        let mut rf: Romfs = Romfs::open(std::path::Path::new(&root)).unwrap();
        let d: Data = Data::load().unwrap();
        let mut placements: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        placements.insert("KF Midos Top Left Chest".into(), "Ganondorf Soul".into());
        let s: SeedFile = SeedFile {
            seed: "s".into(),
            settings_string: String::new(),
            game: String::new(),
            generator: String::new(),
            placements,
            shops: Default::default(),
            entrances: Default::default(),
            spawns: Default::default(),
            copies: Default::default(),
            named: Default::default(),
            tiers: Default::default(),
            drops: Default::default(),
            kits: Default::default(),
            giver_test: None,
            enemies: Vec::new(),
            plando: false,
            asked: None,
            regates: Default::default(),
            cold: Default::default(),
        };
        let none: crate::npc_hints::Opts = crate::npc_hints::Opts::default();
        let off: Vec<Out> = stage(&mut rf, &d, &s, &[], &[], &none, false).unwrap();
        assert!(off.is_empty());
        let on: Vec<Out> = stage(&mut rf, &d, &s, &[], &[], &none, true).unwrap();
        assert!(!on.is_empty());
        let us: &Out = on.iter().find(|o| o.path == "Mals/USen.Product.110.sarc.zs").unwrap();
        let raw: Vec<u8> = rf.zs.decompress(&us.z).unwrap();
        let files: Vec<sarc::Entry> = sarc::parse(&raw).unwrap();
        let e: &sarc::Entry = sarc::get(&files, crate::npc_hints::BEARDED_CHILD_FILE).unwrap();
        let m: msbt::Msbt = msbt::parse(&e.data).unwrap();
        let t: String = msbt::to_markup(&m.text("Talk_200").unwrap()).replace('\n', " ");
        assert!(t.contains("Ganondorf's soul") && t.contains("Kokiri Forest"), "{t}");
    }
}
