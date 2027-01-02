use std::collections::BTreeSet as BS;

use super::{Hint, Said};
use crate::bfevfl::{idx16, Bf, Cont, Event, Flow, Kind, Val};
use crate::bombchu_bag::text::MESSAGES;
use crate::debug_names::SET_TEXT;
use crate::error::{Error, Res};
use crate::msbt::{self, Msbt, Tok};
use crate::romfs::Romfs;
use crate::sarc::{self, Entry};
use crate::settings::seed::SeedFile;
use crate::staging::Out;

pub const HINT_TALK: &str = "Event18";
pub const LEADS: [&str; 2] = ["Event89", "Event92"];
pub const FLAG: &str = "Ootrr_HintTier_";
pub const KEY: &str = "OOTRR_Hint_";

pub struct Row {
    pub item: &'static str,
    pub family: &'static str,
    pub names: &'static [&'static str],
}

const fn row(item: &'static str, family: &'static str, names: &'static [&'static str]) -> Row {
    Row { item, family, names }
}

pub const ROWS: [Row; 12] = [
    row("Progressive Hookshot", "Hookshot", &["a grappling tool", "the Longshot"]),
    row("Progressive Scale", "Scale", &["a diving scale", "the Gold Scale"]),
    row("Progressive Strength Upgrade", "Strength", &["a pair of stronger gauntlets", "the Silver Gauntlets", "the Golden Gauntlets"]),
    row(crate::child_wallet::ITEM, crate::child_wallet::FAMILY, &["a larger wallet", "the Adult's Wallet", "the Giant's Wallet"]),
    row(crate::child_wallet::ITEM, "Wallet", &["a larger wallet", "the Giant's Wallet"]),
    row("Bow", "Bow", &["a bow upgrade", "a Big Quiver", "the Biggest Quiver"]),
    row("Bomb Bag", "BombBag", &["a bomb bag", "a Big Bomb Bag", "the Biggest Bomb Bag"]),
    row("Slingshot", "Slingshot", &["a slingshot upgrade", "a Big Bullet Bag", "the Biggest Bullet Bag"]),
    row("Ocarina", "Ocarina", &["a musical ocarina", "the Ocarina of Time"]),
    row("Magic Meter", "Magic", &["a magic blessing", "Double Magic"]),
    row("Deku Nut Capacity", "NutBag", &["a Deku Nut upgrade", "the largest Deku Nut upgrade"]),
    row("Deku Stick Capacity", "StickBag", &["a Deku Stick upgrade", "the largest Deku Stick upgrade"]),
];

pub fn vague(item: &str) -> Option<&'static str> {
    ROWS.iter().find(|r| r.item == item).and_then(|r| r.names.first().copied())
}

pub fn family_of(item: &str, child: bool) -> Option<&'static str> {
    ROWS.iter().find(|r| r.item == item && (child || r.family != crate::child_wallet::FAMILY)).map(|r| r.family)
}

pub fn child_wallet(seed: &SeedFile) -> bool {
    seed.settings().and_then(|l| crate::child_wallet::on(&l.settings)).unwrap_or(false)
}

pub fn names(family: &str) -> Res<&'static [&'static str]> {
    ROWS.iter().find(|r| r.family == family).map(|r| r.names).ok_or_else(|| Error::Msg(format!("hints: {family} has no tier names")))
}

pub fn longest(family: &str) -> Res<usize> {
    Ok(names(family)?.iter().map(|n| n.len()).max().unwrap_or(0))
}

pub fn flag(family: &str) -> String {
    format!("{FLAG}{family}")
}

pub fn key(family: &str, tier: usize) -> String {
    format!("{KEY}{family}_{tier}")
}

pub fn tag(family: &str) -> Res<String> {
    let f: String = flag(family);
    let mut args: Vec<u8> = idx16(f.len())?.to_le_bytes().to_vec();
    args.extend(f.as_bytes());
    args.extend([0xff, 0xff]);
    Ok(msbt::to_markup(&[Tok::Code { grp: 2, kind: 3, args }]))
}

pub fn told(hints: &[Said]) -> Vec<&'static str> {
    let s: BS<&'static str> = hints
        .iter()
        .filter_map(|h| match h {
            Said::Item(Hint { family, .. }) => *family,
            _ => None,
        })
        .collect();
    s.into_iter().collect()
}

pub fn put_names(es: &mut Vec<Entry>, families: &[&str]) -> Res<()> {
    if families.is_empty() {
        return Ok(());
    }
    let e: &Entry = sarc::get(es, MESSAGES).ok_or(Error::Format("hints: the language archive has no item names"))?;
    let mut m: Msbt = msbt::parse(&e.data)?;
    for f in families {
        for (i, n) in names(f)?.iter().enumerate() {
            m.put_tokens(&format!("{}_Name", key(f, i)), &[Tok::Text(n.to_string())])?;
        }
    }
    sarc::set(es, MESSAGES, m.write()?);
    Ok(())
}

fn push(f: &mut Flow, kind: Kind) -> Res<u16> {
    let i: u16 = idx16(f.events.len())?;
    f.events.push(Event { name: format!("OotrrHint{i}"), kind });
    Ok(i)
}

pub fn branch(raw: &[u8], families: &[&str]) -> Res<Vec<u8>> {
    if families.is_empty() {
        return Ok(raw.to_vec());
    }
    let mut b: Bf = Bf::parse(raw)?;
    let f: &mut Flow = b.flows.first_mut().ok_or(Error::Format("hints: the gossip stone file holds no flow"))?;
    let hint: usize = f.events.iter().position(|e| e.name == HINT_TALK).ok_or(Error::Format("hints: the gossip stone flow has no hint line, the game files differ"))?;
    let hint: u16 = idx16(hint)?;
    let from: Vec<usize> = (0..f.events.len()).filter(|&i| f.events[i].kind.nexts().contains(&hint)).collect();
    if from.len() != LEADS.len() || !from.iter().all(|&i| LEADS.contains(&f.events[i].name.as_str())) {
        return Err(Error::Format("hints: the gossip stone flow reaches its hint line another way, the game files differ"));
    }
    let (actor, act): (u16, u16) = crate::dungeon_credit::action_slot(f, "GameDataActor", SET_TEXT)?;
    let mut to: u16 = hint;
    for fam in families.iter().rev() {
        let mut sets: Vec<u16> = Vec::new();
        for i in 0..names(fam)?.len() {
            let c: Cont = Cont {
                items: vec![
                    ("Index".to_string(), Val::Int(-1)),
                    ("GameDataName".to_string(), Val::Str(flag(fam))),
                    ("Value".to_string(), Val::Str(key(fam, i))),
                ],
            };
            sets.push(push(f, Kind::Action { next: to, actor, act, params: Some(c) })?);
        }
        let root: Kind = crate::progressive::chain_to(f, fam, &sets)?;
        to = push(f, root)?;
    }
    for i in from {
        match &mut f.events[i].kind {
            Kind::Action { next, .. } => *next = to,
            _ => return Err(Error::Format("hints: the line before a gossip stone's hint is not an action, the game files differ")),
        }
    }
    b.write_checked()
}

pub fn add_flags(raw: &[u8], families: &[&str]) -> Res<Vec<u8>> {
    let mut b: Vec<u8> = raw.to_vec();
    for f in families {
        b = crate::debug_names::add_text_flag(&b, &flag(f))?;
    }
    Ok(b)
}

pub fn stage_flags(rf: &mut Romfs, late: &mut Vec<Out>, work: &std::path::Path, hints: &[Said]) -> Res<()> {
    let fams: Vec<&'static str> = told(hints);
    if fams.is_empty() {
        return Ok(());
    }
    crate::story_skip::stage_late_file(rf, late, work, crate::chest_slot::LIST, |raw| add_flags(raw, &fams))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::{Byml, Node};
    use crate::hints::{apply, item_text, labels, markup_of, sentence, unmask, FILE, FIRST, FLOW, NEXT, PAGE, PAGES, WIDTH};
    use std::collections::BTreeMap as BM;

    fn romfs() -> Option<Romfs> {
        let root: std::path::PathBuf = ootrr_game::test_romfs::path();
        if !root.join("Pack").join("ZsDic.pack.zs").is_file() {
            eprintln!("skipped, no RomFS");
            return None;
        }
        Some(Romfs::open(&root).unwrap())
    }

    fn all() -> Vec<&'static str> {
        let s: BS<&'static str> = ROWS.iter().map(|r| r.family).collect();
        s.into_iter().collect()
    }

    fn said(family: &'static str) -> Said {
        let r: &Row = ROWS.iter().find(|r| r.family == family).unwrap();
        Said::Item(Hint { item: item_text(r.item), place: "the area outside Ganon's Castle".to_string(), family: Some(family) })
    }

    #[test]
    fn every_family_is_a_progressive_one_with_a_name_for_each_tier() {
        for r in &ROWS {
            let n: usize = crate::progressive::tiers(r.family).unwrap().len();
            assert_eq!(n, r.names.len(), "{}", r.family);
            assert_eq!(crate::progressive::owners(r.family).unwrap().len(), n, "{}", r.family);
            for i in 0..n {
                assert!(key(r.family, i).len() <= 24, "{}", key(r.family, i));
            }
            assert_eq!(item_text(r.item), r.names[0]);
        }
        assert_eq!(all().len(), crate::progressive::FAMILIES.len());
    }

    #[test]
    fn the_wallet_family_follows_the_child_wallet_setting() {
        assert_eq!(family_of("Progressive Wallet", false), Some("Wallet"));
        assert_eq!(family_of("Progressive Wallet", true), Some("WalletChild"));
        assert_eq!(family_of("Boomerang", true), None);
        let d: crate::slice::data::Data = crate::slice::data::Data::load().unwrap();
        for (on, want) in [(false, "Wallet"), (true, "WalletChild")] {
            let mut s: crate::settings::Settings = crate::settings::Settings::default();
            s.set(crate::child_wallet::SETTING, crate::settings::Value::Bool(on)).unwrap();
            let put: BM<String, String> = [("KF Midos Top Left Chest".to_string(), "Progressive Wallet".to_string())].into();
            let seed: SeedFile = SeedFile::new("wallet", &s, &d.scan.game, put).unwrap();
            let got: Vec<Option<&str>> = crate::hints::candidates(&d, &seed).iter().map(|h| h.family).collect();
            assert_eq!(got, vec![Some(want)]);
        }
    }

    #[test]
    fn the_tag_prints_the_flag_and_wraps_for_the_longest_name() {
        for fam in all() {
            let h: Said = said(fam);
            let m: String = markup_of(&h).unwrap();
            let t: String = tag(fam).unwrap();
            assert_eq!(m.matches(&t).count(), 1, "{m}");
            assert_eq!(msbt::to_markup(&msbt::from_markup(&m).unwrap()), m);
            for n in names(fam).unwrap() {
                let shown: String = m.replace(&t, n);
                let lines: Vec<String> = shown.split(PAGE).flat_map(|p| p.split('\n')).map(|l| l.replace(FIRST, "").replace(NEXT, "")).collect();
                assert!(lines.iter().all(|l| l.len() <= WIDTH), "{lines:?}");
                assert!(shown.matches(PAGE).count() < PAGES);
                assert_eq!(lines.join(" "), format!("They say that {n} lies in the area outside Ganon's Castle."));
            }
        }
    }

    #[test]
    fn a_place_with_markup_is_still_refused_beside_a_tag() {
        for bad in ["a {0.4} b", "a } b", "a \\ b"] {
            let h: Said = Said::Item(Hint { item: "a grappling tool".to_string(), place: bad.to_string(), family: Some("Hookshot") });
            assert!(markup_of(&h).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_readable_text_names_the_first_tier() {
        let Said::Item(h) = said("Hookshot") else { panic!() };
        assert_eq!(sentence(&h), "They say that a grappling tool lies in the area outside Ganon's Castle.");
        assert_eq!(told(&[said("Scale"), Said::Joke("x"), said("Bow"), said("Scale")]), vec!["Bow", "Scale"]);
    }

    #[test]
    fn the_tag_has_the_layout_the_game_uses_for_a_scrubs_item() {
        let Some(mut rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read_zs("Mals/USen.Product.110.sarc.zs").unwrap();
        let es: Vec<Entry> = sarc::parse(&raw).unwrap();
        let m: Msbt = msbt::parse(&sarc::get(&es, "EventFlowMsg/Enemy_Event.msbt").unwrap().data).unwrap();
        let game: Vec<Vec<u8>> = m.text("0103").unwrap().into_iter().filter_map(|t| if let Tok::Code { grp: 2, kind: 3, args } = t { Some(args) } else { None }).collect();
        let name: &str = "Scrub_Business_TempItemName_02";
        let made = |f: &str| -> Vec<u8> {
            let mut v: Vec<u8> = (f.len() as u16).to_le_bytes().to_vec();
            v.extend(f.as_bytes());
            v.extend([0xff, 0xff]);
            v
        };
        assert_eq!(game, vec![made(name)]);
        for fam in all() {
            let t: Vec<Tok> = msbt::from_markup(&tag(fam).unwrap()).unwrap();
            assert_eq!(t, vec![Tok::Code { grp: 2, kind: 3, args: made(&flag(fam)) }]);
            assert_eq!(m.decode(&m.encode(&t).unwrap()).unwrap(), t);
        }
    }

    fn walk(f: &Flow, from: &str, owned: &[&str]) -> BM<String, String> {
        let mut at: u16 = f.events.iter().find(|e| e.name == from).map(|e| e.kind.nexts()[0]).unwrap();
        let mut out: BM<String, String> = BM::new();
        for _ in 0..f.events.len() {
            let e: &Event = &f.events[usize::from(at)];
            if e.name == HINT_TALK {
                return out;
            }
            let text = |c: &Option<Cont>, k: &str| match c.as_ref().and_then(|c| c.get(k)) {
                Some(Val::Str(s)) => s.clone(),
                x => panic!("{k}: {x:?}"),
            };
            match &e.kind {
                Kind::Switch { actor, query, cases, params } => {
                    let a: &crate::bfevfl::Actor = &f.actors[usize::from(*actor)];
                    assert_eq!((a.name.as_str(), a.queries[usize::from(*query)].as_str()), ("GameDataActor", "EventQueryCheckIsGet"));
                    let v: u32 = if owned.contains(&text(params, "ActorName").as_str()) { 0 } else { 1 };
                    at = cases.iter().find(|c| c.val == v).map(|c| c.ev).unwrap();
                }
                Kind::Action { next, actor, act, params } => {
                    let a: &crate::bfevfl::Actor = &f.actors[usize::from(*actor)];
                    assert_eq!((a.name.as_str(), a.actions[usize::from(*act)].as_str()), ("GameDataActor", SET_TEXT));
                    assert_eq!(params.as_ref().and_then(|c| c.get("Index")), Some(&Val::Int(-1)));
                    assert!(out.insert(text(params, "GameDataName"), text(params, "Value")).is_none());
                    at = *next;
                }
                k => panic!("{k:?}"),
            }
        }
        panic!("the hint line is never reached");
    }

    fn check(raw: &[u8], fams: &[&str]) {
        let b: Bf = Bf::parse(raw).unwrap();
        let f: &Flow = &b.flows[0];
        for lead in LEADS {
            for have in 0..=3usize {
                let owned: Vec<&str> = fams.iter().flat_map(|x| crate::progressive::owners(x).unwrap().iter().take(have).copied()).collect();
                let want: BM<String, String> = fams.iter().map(|x| (flag(x), key(x, have.min(names(x).unwrap().len() - 1)))).collect();
                assert_eq!(walk(f, lead, &owned), want, "{lead}, {have} tiers owned");
            }
        }
        for x in fams {
            let one: Vec<&str> = crate::progressive::owners(x).unwrap().iter().take(1).copied().collect();
            let got: BM<String, String> = walk(f, LEADS[0], &one);
            for y in fams.iter().filter(|y| !crate::progressive::owners(y).unwrap().contains(&one[0])) {
                assert_eq!(got[&flag(y)], key(y, 0), "{y} with only {x} owned");
            }
            assert_eq!(got[&flag(x)], key(x, 1), "{x}");
        }
    }

    #[test]
    fn every_path_sets_the_next_tier_and_reaches_the_hint_with_and_without_fairies() {
        let Some(mut rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read_zs(FLOW).unwrap();
        let open: Vec<u8> = unmask(&raw).unwrap();
        assert_eq!(branch(&open, &[]).unwrap(), open);
        let adult: Vec<&'static str> = all().into_iter().filter(|f| *f != "WalletChild").collect();
        let child: Vec<&'static str> = all().into_iter().filter(|f| *f != "Wallet").collect();
        for fams in [&["Hookshot"][..], &["Bow", "Strength"][..], &adult[..], &child[..]] {
            let out: Vec<u8> = branch(&open, fams).unwrap();
            check(&out, fams);
            check(&crate::difficulty::flows::no_gossip(&out).unwrap(), fams);
            assert!(branch(&out, fams).is_err(), "a second pass is refused");
        }
    }

    #[test]
    fn every_language_gets_the_tag_and_a_name_for_each_tier() {
        let Some(mut rf) = romfs() else { return };
        let fams: Vec<&'static str> = all();
        let hs: Vec<Said> = fams.iter().map(|f| said(f)).collect();
        for l in crate::hints::languages(&rf).unwrap() {
            let raw: Vec<u8> = rf.read_zs(&l).unwrap();
            let es: Vec<Entry> = sarc::parse(&apply(&raw, &hs).unwrap()).unwrap();
            let m: Msbt = msbt::parse(&sarc::get(&es, MESSAGES).unwrap().data).unwrap();
            for f in &fams {
                for (i, n) in names(f).unwrap().iter().enumerate() {
                    assert_eq!(msbt::to_markup(&m.text(&format!("{}_Name", key(f, i))).unwrap()), *n, "{l}");
                }
            }
            let m: Msbt = msbt::parse(&sarc::get(&es, FILE).unwrap().data).unwrap();
            let text: Vec<String> = labels(&m).iter().map(|x| msbt::to_markup(&m.text(x).unwrap())).collect();
            for f in &fams {
                assert!(text.iter().any(|t| t.contains(&tag(f).unwrap())), "{l} {f}");
            }
            let plain: Vec<Entry> = sarc::parse(&apply(&raw, &[Said::Joke("x")]).unwrap()).unwrap();
            let before: Vec<Entry> = sarc::parse(&raw).unwrap();
            assert_eq!(sarc::get(&plain, MESSAGES).unwrap().data, sarc::get(&before, MESSAGES).unwrap().data, "{l}");
        }
    }

    #[test]
    fn the_game_data_list_gains_one_text_row_per_family_once() {
        let Some(mut rf) = romfs() else { return };
        let raw: Vec<u8> = rf.read_zs(crate::chest_slot::LIST).unwrap();
        let count = |b: &[u8], h: Option<u32>| -> usize {
            let y: Byml = Byml::parse(b).unwrap();
            let rows: &[Node] = y.root.get("Data").and_then(|d| d.get("String64")).and_then(|x| x.as_arr()).unwrap();
            rows.iter().filter(|r| h.is_none() || matches!(r.get("Hash"), Some(Node::U32(x)) if Some(*x) == h)).count()
        };
        let fams: Vec<&'static str> = all();
        let out: Vec<u8> = add_flags(&raw, &fams).unwrap();
        assert_eq!(count(&out, None), count(&raw, None) + fams.len());
        for f in &fams {
            let h: u32 = crate::flags::hash_name(&flag(f));
            assert_eq!((count(&raw, Some(h)), count(&out, Some(h))), (0, 1), "{f}");
        }
        assert_eq!(add_flags(&out, &fams).unwrap(), out);
    }
}
