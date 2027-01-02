use std::collections::BTreeMap as BM;
use std::fs;
use std::path::PathBuf as PB;
use std::sync::{Arc, Mutex};

use ootrr_game::files::{Files, Folder, Mount};
use ootrr_game::json;
use ootrr_game::tex::bntx;
use ootrr_game::tex::image::Img;
use ootrr_game::tex::parts::{self as pt, Part};
use ootrr_game::tex::repaint::Count;
use super::build::{self, code, renamed};
use super::file::{self, Recolour};
use super::*;
use crate::custom_enemies::{write_placed, Placed, FAMILIES};
use crate::enemy_rando::data::{data, Data, Source};
use crate::modpack::Pack;
use crate::custom_enemies::pack::Made;
use crate::pickup_pack::rows::{self, ACTOR_INFO};
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::staging::Out;

const BLUE: &str = "#2040e0";

fn game() -> Option<Romfs> {
    let p: PB = ootrr_game::test_romfs::path();
    if p.join("Pack/Actor").is_dir() { Some(Romfs::open(&p).unwrap()) } else { None }
}

fn reader(rf: &mut Romfs) -> impl FnMut(&str) -> Res<Option<Vec<u8>>> + '_ {
    move |p: &str| match rf.read_opt(p)? {
        Some(z) => Ok(Some(rf.zs.decompress(&z)?)),
        None => Ok(None),
    }
}

fn customs() -> Vec<&'static str> {
    let d: &'static Data = data().unwrap();
    d.kinds.values().filter(|k| k.source == Source::Custom).map(|k| k.id.as_str()).collect()
}

fn base_look(rf: &mut Romfs, class: &str) -> Look {
    let b: &str = base(class).unwrap();
    let raw: Vec<u8> = rf.read_zs(&pk::pack_of(b)).unwrap();
    let mut p: Pool = Pool::default();
    p.add_pack(&sarc::parse(&raw).unwrap()).unwrap();
    look(&mut reader(rf), &p, b, None).unwrap()
}

fn picture(rf: &mut Romfs, name: &str) -> (Vec<u8>, Img) {
    let raw: Vec<u8> = rf.read_zs(&tex_path(name)).unwrap();
    let ts: Vec<bntx::Tex> = bntx::parse(&raw).unwrap();
    let t: &bntx::Tex = bntx::find(&ts, name).unwrap();
    let mut im: Img = surface::decode(&raw, t).unwrap();
    im.pick(t.comp);
    (raw, im)
}

fn part_json(pick: &str, area: Option<[f32; 4]>) -> String {
    let a: String = area.map(|a| format!(", \"area\": [{}, {}, {}, {}]", a[0], a[1], a[2], a[3])).unwrap_or_default();
    format!("{{\"to\": \"{BLUE}\", \"pick\": \"{pick}\", \"mid\": 0, \"span\": 360{a}}}")
}

fn fitting(im: &Img, area: Option<[f32; 4]>) -> Option<String> {
    for pick in ["hue", "grey"] {
        let j: String = part_json(pick, area);
        let ps: Vec<Part> = pt::list(Some(&json::parse(&format!("[{j}]")).unwrap())).unwrap();
        if pt::paint_picture(im, &ps).1.is_empty() {
            return Some(j);
        }
    }
    None
}

fn entry(class: &str, skins: &[(String, String)], glow: &[(String, f32)]) -> String {
    let s: Vec<String> = skins.iter().map(|(t, p)| format!("\"{t}\": [{p}]")).collect();
    let g: Vec<String> = glow.iter().map(|(m, v)| format!("\"{m}\": {v}")).collect();
    format!("\"{class}\": {{\"name\": \"Test\", \"skins\": {{{}}}, \"glow\": {{{}}}}}", s.join(", "), g.join(", "))
}

fn file_of(entries: &[String]) -> String {
    format!("{{\"format\": 1, \"enemies\": {{{}}}}}", entries.join(", "))
}

fn refused(text: &str) -> String {
    match file::parse(text) {
        Ok(_) => String::new(),
        Err(e) => e.to_string(),
    }
}

#[test]
fn feat_every_custom_enemy_sits_in_one_group_and_only_the_two_lists_may_take_a_recolour() {
    let all: Vec<&str> = customs();
    assert_eq!(all.len(), PLAIN.len() + LOOK.len() + NOT.len(), "{all:?}");
    for c in &all {
        let n: usize = [PLAIN.contains(c), LOOK.contains(c), NOT.iter().any(|x| x.0 == *c)].iter().filter(|b| **b).count();
        assert_eq!(n, 1, "{c} must sit in exactly one group");
        assert_eq!(allowed(c).is_ok(), PLAIN.contains(c) || LOOK.contains(c), "{c}");
        if allowed(c).is_ok() {
            assert!(base(c).is_some(), "{c} has no base");
        }
    }
    for (c, _) in NOT {
        let why: String = allowed(c).unwrap_err();
        assert!(why.starts_with(&format!("{c} cannot take a recolour: ")) && why.ends_with('.'), "{why}");
    }
    assert_eq!(allowed("Enemy_Keese").unwrap_err(), "Enemy_Keese is not a custom enemy that can take a recolour.");
}

#[test]
fn feat_the_file_refuses_each_fault_in_one_sentence_that_names_the_enemy() {
    let c: &str = "Enemy_C_Anubis";
    let ok: String = entry(c, &[("Mt_Body_Enemy_Anubis_Alb".to_string(), part_json("hue", None))], &[("Mt_Eye".to_string(), 2.5)]);
    let good: Vec<Recolour> = file::parse(&file_of(&[ok.clone()])).unwrap();
    assert_eq!((good.len(), good[0].skins.len(), good[0].glow.clone()), (1, 1, vec![("Mt_Eye".to_string(), 2.5)]));
    let p: String = part_json("hue", None);
    let cases: Vec<(String, &str)> = vec![
        ("{\"format\": 2, \"enemies\": {}}".to_string(), "the file is not of format 1"),
        (file_of(&[entry("Enemy_C_Nobody", &[("Mt_Body_Enemy_Anubis_Alb".to_string(), p.clone())], &[])]), "Enemy_C_Nobody is not a custom enemy"),
        (file_of(&[entry("Enemy_C_BeamosLongRange", &[("Mt_Body_Enemy_Beamos_Alb".to_string(), p.clone())], &[])]), "Enemy_C_BeamosLongRange cannot take a recolour"),
        (file_of(&[entry("Enemy_C_Volvagia", &[], &[("Mt_Body".to_string(), 1.0)])]), "Enemy_C_Volvagia cannot take a recolour"),
        (file_of(&[entry(c, &[("Mt_Body_Enemy_Anubis_Alb".to_string(), "{\"to\": \"blue\", \"pick\": \"hue\"}".to_string())], &[])]), "Enemy_C_Anubis: Mt_Body_Enemy_Anubis_Alb, part 0: to must be a colour"),
        (file_of(&[entry(c, &[("Mt_Body_Enemy_Anubis_Alb".to_string(), "{\"pick\": \"hue\"}".to_string())], &[])]), "Enemy_C_Anubis: Mt_Body_Enemy_Anubis_Alb, part 0 has no new colour"),
        (file_of(&[entry(c, &[("Mt_Body_Enemy_Anubis_Alb".to_string(), vec![p.clone(); 9].join(", "))], &[])]), "Enemy_C_Anubis: Mt_Body_Enemy_Anubis_Alb, parts holds at most 8"),
        (file_of(&[entry(c, &[("Mt_Body_Enemy_Anubis_Nrm".to_string(), p.clone())], &[])]), "Enemy_C_Anubis: Mt_Body_Enemy_Anubis_Nrm is not the name of a skin"),
        (file_of(&[entry(c, &[], &[("Mt_Eye".to_string(), 40.5)])]), "Enemy_C_Anubis: the glow of Mt_Eye must be a number from 0 to 40"),
        (file_of(&[entry(c, &[], &[("Mt_Eye".to_string(), -1.0)])]), "Enemy_C_Anubis: the glow of Mt_Eye must be a number from 0 to 40"),
        (file_of(&[entry(c, &[], &[])]), "Enemy_C_Anubis: the entry changes no skin and no glow"),
        (file_of(&[ok.replace("\"name\": \"Test\"", "\"name\": \"Test\", \"tint\": 1")]), "Enemy_C_Anubis: tint is not a field"),
        (file_of(&[ok.clone(), ok.clone()]), "duplicate key \"Enemy_C_Anubis\""),
        ("[]".to_string(), "the file must hold an object"),
        ("{\"format\": 1, \"enemies\": {}, \"skins\": {}}".to_string(), "skins is not a field of the file"),
        ("{\"format\": 1}".to_string(), "the file has no enemies object"),
        (file_of(&[format!("\"{c}\": 1")]), "Enemy_C_Anubis: the entry must be an object"),
        (file_of(&[ok.replace("\"name\": \"Test\"", "\"name\": \" \"")]), "Enemy_C_Anubis: the entry needs a name"),
        (file_of(&[format!("\"{c}\": {{\"name\": \"Test\", \"skins\": []}}")]), "Enemy_C_Anubis: skins must map texture names"),
        (file_of(&[format!("\"{c}\": {{\"name\": \"Test\", \"skins\": {{\"Mt_Body_Enemy_Anubis_Alb\": []}}}}")]), "Enemy_C_Anubis: Mt_Body_Enemy_Anubis_Alb has no part"),
        (file_of(&[format!("\"{c}\": {{\"name\": \"Test\", \"glow\": []}}")]), "Enemy_C_Anubis: glow must map material names"),
        (file_of(&[format!("\"{c}\": {{\"name\": \"Test\", \"glow\": {{\"Mt_Eye\": \"2\"}}}}")]), "Enemy_C_Anubis: the glow of Mt_Eye must be a number from 0 to 40"),
    ];
    let mut misses: Vec<String> = Vec::new();
    for (text, want) in &cases {
        let got: String = refused(text);
        if !got.contains(want) || got.trim_end_matches('.').contains(". ") || got.contains('\n') {
            misses.push(format!("want {want}, got {got:?}"));
        }
    }
    assert!(misses.is_empty(), "{} of {} refusals missed:\n{}", misses.len(), cases.len(), misses.join("\n"));
    assert!(file::parse(&file_of(&[entry(c, &[], &[("Mt_Eye".to_string(), 40.0)])])).is_ok());
    assert!(file::parse(&file_of(&[entry(c, &[], &[("Mt_Eye".to_string(), 0.0)])])).is_ok());
}

#[test]
fn feat_the_shipped_file_reads_and_each_entry_passes_its_game_checks() {
    let all: Vec<Recolour> = file::load().unwrap();
    let Some(mut rf) = game() else { return };
    for r in &all {
        let l: Look = base_look(&mut rf, &r.class);
        build::check(r, &l.skins, &l.glow).unwrap();
    }
    println!("{} entries", all.len());
}

#[test]
fn feat_the_copy_names_keep_their_length_and_differ_for_each_allowed_enemy() {
    let mut seen: Vec<String> = Vec::new();
    for c in PLAIN.iter().chain(LOOK.iter()) {
        let k: String = code(c).unwrap();
        assert!(!seen.contains(&k), "{c} shares the code {k}");
        seen.push(k);
    }
    assert_eq!(renamed("Mt_Body_Enemy_Bubble_Alb", "BuWh").unwrap(), "Mt_Body_CBuWh_Bubble_Alb");
    assert_eq!(renamed("Mt_Armor_Enemy_IronKnuckle_Silver_Alb.2", "KnBl").unwrap(), "Mt_Armor_CKnBl_IronKnuckle_Silver_Alb.2");
    assert!(renamed("Mt_Body_CmnTex_Alb", "BuWh").is_err());
    assert!(is_skin("Mt_Eye_Enemy_Stalchild_Emc") && is_glow("Mt_Eye_Enemy_Stalchild_Emc") && is_skin("A_Alb.12") && !is_skin("A_Alb.123") && !is_skin("A_Nrm"));
}

fn reads_of(rf: &mut Romfs, class: &str) -> Vec<String> {
    let b: &str = base(class).unwrap();
    let raw: Vec<u8> = rf.read_zs(&pk::pack_of(b)).unwrap();
    let mut p: Pool = Pool::default();
    p.add_pack(&sarc::parse(&raw).unwrap()).unwrap();
    let mut seen: Vec<String> = Vec::new();
    let mut r: Box<dyn FnMut(&str) -> Res<Option<Vec<u8>>> + '_> = Box::new(reader(rf));
    look(&mut |q: &str| {
        let got: Option<Vec<u8>> = r(q)?;
        if got.is_some() && q != NAMES {
            seen.push(q.to_string());
        }
        Ok(got)
    }, &p, b, Some(&[])).unwrap();
    seen
}

fn verdicts(rf: &mut Romfs) -> Vec<Verdict> {
    customs().iter().map(|c| verdict(&mut reader(rf), c).unwrap()).collect()
}

#[test]
fn feat_the_page_hears_for_each_custom_enemy_and_texture_whether_it_may_be_painted_and_why_not() {
    let Some(mut rf) = game() else { return };
    let vs: Vec<Verdict> = verdicts(&mut rf);
    let mut rows: Vec<String> = Vec::new();
    for v in &vs {
        let open: Vec<&str> = v.skins.iter().filter(|s| s.why.is_none()).map(|s| s.name.as_str()).collect();
        println!("{}: {}", v.class, v.why.clone().unwrap_or_else(|| format!("{} of {} textures may be painted", open.len(), v.skins.len())));
        for s in &v.skins {
            println!("    {}{} {}", s.name, if s.glow { " (glow)" } else { "" }, s.why.clone().unwrap_or_else(|| "may be painted".to_string()));
        }
        for g in &v.glow {
            println!("    glow {} {} {}", g.name, g.value, g.why().unwrap_or_else(|| "may be changed".to_string()));
        }
        assert_eq!(v.why.is_none(), allowed(&v.class).is_ok(), "{}", v.class);
        if v.why.is_none() {
            assert!(!open.is_empty() || v.glow.iter().any(|g| g.why().is_none()), "{} can change nothing", v.class);
            let got: Vec<String> = reads_of(&mut rf, &v.class);
            let row: String = format!("({:?}, &{:?}),", v.class, got);
            if sources_of(&v.class).iter().map(|s| s.to_string()).collect::<Vec<String>>() != got {
                rows.push(row);
            }
        }
    }
    assert!(rows.is_empty(), "READS differs from what the step reads, the right lines:\n{}", rows.join("\n"));
    let shared: Vec<&Skin> = vs.iter().flat_map(|v| v.skins.iter()).filter(|s| s.name.contains("CmnTex")).collect();
    assert!(shared.iter().all(|s| s.why.as_deref().is_some_and(|w| w.contains("shared with other characters"))));
    for v in vs.iter().filter(|v| ["Enemy_C_TektiteBlue", "Enemy_C_TektiteRed", "Enemy_C_GuayBoss", "Enemy_C_GuayFlock"].contains(&v.class.as_str())) {
        let numbered: Vec<&Skin> = v.skins.iter().filter(|s| s.name.contains('.')).collect();
        assert!(!numbered.is_empty() && numbered.iter().all(|s| s.why.as_deref().is_some_and(|w| w.contains("which the build does not copy"))), "{v:?}");
    }
    let knuckle: &Verdict = vs.iter().find(|v| v.class == "Enemy_C_KnuckleBlack").unwrap();
    assert!((0..3).all(|n| knuckle.skins.iter().any(|s| s.name == format!("Mt_Armor_Enemy_IronKnuckle_Silver_Alb.{n}") && s.why.is_none())), "{knuckle:?}");
    let flare: &Verdict = vs.iter().find(|v| v.class == "Enemy_C_FlareDancer").unwrap();
    let unnamed: Vec<&str> = flare.skins.iter().filter(|s| s.why.as_deref().is_some_and(|w| w.contains("is named in no model or animation file"))).map(|s| s.name.as_str()).collect();
    assert_eq!(unnamed, ["Mt_Body_Enemy_MiddleBoss_FlareDancer_Emc.1", "Mt_Body_Enemy_MiddleBoss_FlareDancer_Emc.2"], "{flare:?}");
}

fn first_with(vs: &[(String, Look)], f: impl Fn(&Look) -> Option<String>) -> (String, String) {
    vs.iter().find_map(|(c, l)| f(l).map(|x| (c.clone(), x))).expect("no enemy shows this case")
}

#[test]
fn feat_the_build_refuses_what_the_base_lacks_or_cannot_wear_and_names_the_enemy() {
    let Some(mut rf) = game() else { return };
    let ls: Vec<(String, Look)> = PLAIN.iter().chain(LOOK.iter()).map(|c| (c.to_string(), base_look(&mut rf, c))).collect();
    let p: String = part_json("hue", None);
    let mut cases: Vec<(String, String, &str)> = Vec::new();
    cases.push(("Enemy_C_Anubis".to_string(), entry("Enemy_C_Anubis", &[("Mt_Body_Enemy_Nobody_Alb".to_string(), p.clone())], &[]), "its model has no texture Mt_Body_Enemy_Nobody_Alb"));
    cases.push(("Enemy_C_Anubis".to_string(), entry("Enemy_C_Anubis", &[], &[("Mt_Nothing".to_string(), 1.0)]), "its model has no material Mt_Nothing"));
    let (c, t): (String, String) = first_with(&ls, |l| l.skins.iter().find(|s| s.name.contains("CmnTex")).map(|s| s.name.clone()));
    cases.push((c.clone(), entry(&c, &[(t, p.clone())], &[]), "is shared with other characters"));
    let (c, t): (String, String) = first_with(&ls, |l| l.skins.iter().find(|s| s.why.as_deref().is_some_and(|w| w.contains("which the build does not copy"))).map(|s| s.name.clone()));
    cases.push((c.clone(), entry(&c, &[(t, p.clone())], &[]), "which the build does not copy"));
    let (c, m): (String, String) = first_with(&ls, |l| l.glow.iter().find(|g| !g.on).map(|g| g.name.clone()));
    cases.push((c.clone(), entry(&c, &[], &[(m, 2.0)]), "is switched off in the model"));
    let (c, m): (String, String) = first_with(&ls, |l| l.glow.iter().find(|g| g.on && g.animated).map(|g| g.name.clone()));
    cases.push((c.clone(), entry(&c, &[], &[(m, 2.0)]), "an animation sets the glow"));
    let mut misses: Vec<String> = Vec::new();
    for (class, e, want) in &cases {
        let r: Vec<Recolour> = file::parse(&file_of(&[e.clone()])).unwrap();
        let l: &Look = &ls.iter().find(|x| x.0 == *class).unwrap().1;
        let got: String = build::check(&r[0], &l.skins, &l.glow).err().map(|e| e.to_string()).unwrap_or_default();
        println!("{got}");
        if !got.contains(want) || !got.contains(class.as_str()) {
            misses.push(format!("{class}: want {want}, got {got:?}"));
        }
    }
    assert!(misses.is_empty(), "{} of {} refusals missed:\n{}", misses.len(), cases.len(), misses.join("\n"));
}

#[test]
fn feat_a_part_that_paints_no_block_or_takes_no_colour_is_refused_with_its_part_and_texture() {
    let Some(mut rf) = game() else { return };
    let t: &str = "Mt_Body_Enemy_Anubis_Alb";
    let (raw, _): (Vec<u8>, Img) = picture(&mut rf, t);
    let new: String = renamed(t, "Anub").unwrap();
    let tiny: Vec<Part> = pt::list(Some(&json::parse(&format!("[{}, {}]", part_json("hue", None), part_json("hue", Some([0.0001, 0.0001, 0.0002, 0.0002])))).unwrap())).unwrap();
    let blockless: String = build::paint("Enemy_C_Anubis", t, &new, &raw, &tiny).err().map(|e| e.to_string()).unwrap_or_default();
    let none: Vec<Part> = pt::list(Some(&json::parse(r##"[{"to": "#2040e0", "pick": "hue", "mid": 0, "span": 360}, {"to": "#2040e0", "pick": "hue", "mid": 0, "span": 360, "light": [1, 1]}]"##).unwrap())).unwrap();
    let colourless: String = build::paint("Enemy_C_Anubis", t, &new, &raw, &none).err().map(|e| e.to_string()).unwrap_or_default();
    println!("{blockless}\n{colourless}");
    let a: bool = blockless.contains("Enemy_C_Anubis") && blockless.contains("part 1 of Mt_Body_Enemy_Anubis_Alb has an area that holds no block");
    let b: bool = colourless.contains("Enemy_C_Anubis") && colourless.contains("part 1 of Mt_Body_Enemy_Anubis_Alb takes no colour");
    assert_eq!((a, b), (true, true), "{blockless:?} {colourless:?}");
}

#[test]
fn feat_an_empty_file_or_no_placed_entry_reads_and_writes_nothing() {
    let dir: PB = std::env::temp_dir().join(format!("ootrr_skin_empty_{}", std::process::id()));
    let mut rf: Romfs = Romfs::bare(&dir);
    let pk: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
    let mut rst: Option<Rst> = None;
    assert_eq!(build::write_with(&mut rf, &pk, &mut rst, &[]).unwrap(), (0, Vec::new()));
    let one: Vec<Recolour> = file::parse(&file_of(&[entry("Enemy_C_Anubis", &[], &[("Mt_Eye".to_string(), 2.0)])])).unwrap();
    assert_eq!(build::write_with(&mut rf, &pk, &mut rst, &one).unwrap(), (0, Vec::new()));
    assert!(rst.is_none() && !dir.exists());
}

#[test]
fn feat_a_recolour_name_over_40_characters_or_with_a_control_character_is_refused_by_the_file() {
    let with = |n: &str| file_of(&[format!("\"Enemy_C_Anubis\": {{\"name\": \"{n}\", \"glow\": {{\"Mt_Eye\": 2}}}}")]);
    let long: String = "a".repeat(file::NAME_LEN + 1);
    for n in [long.as_str(), "Te\\u0001st", "Te\\nst", "Te\\u007fst", "Te\\u0085st"] {
        let got: String = refused(&with(n));
        assert!(got.contains("Enemy_C_Anubis: the name must be at most 40 characters with no control character"), "{n}: {got:?}");
    }
    assert!(file::parse(&with(&"\u{e9}".repeat(file::NAME_LEN))).is_ok());
}

#[test]
fn feat_a_recolour_name_over_40_characters_or_with_a_control_character_is_refused_by_the_schema() {
    let s: json::Json = json::parse(include_str!("../../../../../data/schemas/custom_enemy_skins.schema.json")).unwrap();
    let name: &json::Json = ["properties", "enemies", "additionalProperties", "properties", "name"].iter().fold(&s, |j, k| j.get(k).unwrap());
    assert_eq!(name.get("maxLength").and_then(json::Json::as_i64), Some(file::NAME_LEN as i64));
    assert_eq!(name.get("pattern").and_then(json::Json::as_str), Some(r"^[^\u0000-\u001F\u007F-\u009F]*$"));
    assert!((0..=0x10FFFF).filter_map(char::from_u32).all(|c| c.is_control() == (c <= '\u{1F}' || ('\u{7F}'..='\u{9F}').contains(&c))));
}

#[test]
fn feat_a_copy_already_made_in_this_run_is_taken_and_the_refusal_names_the_enemy() {
    let mut rf: Romfs = Romfs::bare(&std::env::temp_dir());
    let p: &str = "Tex/Mt_Body_CAnub_Anubis_Alb.bntx.zs";
    let none = |_: &str| -> Option<Vec<u8>> { None };
    let mut m: Made = Made::default();
    assert!(build::taken(&mut rf, &none, &m, "Enemy_C_Anubis", p).is_ok());
    m.outs.push(Out { path: p.to_string(), z: Vec::new(), old: 0, new: 0 });
    let got: String = build::taken(&mut rf, &none, &m, "Enemy_C_Anubis", p).err().map(|e| e.to_string()).unwrap_or_default();
    assert_eq!(got, format!("custom enemy skins: Enemy_C_Anubis: {p} is taken."));
}

#[test]
fn feat_the_build_report_names_each_enemy_with_its_skins_painted_and_glow_strengths_changed() {
    let c: Count = Count { blocks: 1000, changed: 0, skipped: 9 };
    let cases: [(usize, usize, &str); 4] = [
        (1, 1, "Enemy_C_Anubis wears Test: 1 skin painted, 0.9% of its blocks could not be painted; 1 glow strength changed"),
        (2, 0, "Enemy_C_Anubis wears Test: 2 skins painted, 0.9% of its blocks could not be painted"),
        (0, 1, "Enemy_C_Anubis wears Test: 1 glow strength changed"),
        (3, 2, "Enemy_C_Anubis wears Test: 3 skins painted, 0.9% of its blocks could not be painted; 2 glow strengths changed"),
    ];
    for (s, g, want) in cases {
        assert_eq!(build::note("Enemy_C_Anubis", "Test", s, &c, g), want);
    }
}

fn bgyml(pairs: Vec<(&str, &str)>) -> Vec<u8> {
    Byml { root: Node::Map(pairs.into_iter().map(|(k, v)| (k.to_string(), Node::Str(v.to_string()))).collect()), version: 7, big: false }.write().unwrap()
}

fn chain_pool() -> Pool {
    let mut p: Pool = Pool::default();
    p.add("A.bgyml", &bgyml(vec![(PARENT, "?B.gyml")])).unwrap();
    p.add("B.bgyml", &bgyml(vec![(FMDB, "Enemy_X")])).unwrap();
    p.add("C.bgyml", &bgyml(vec![(PARENT, "?C.gyml")])).unwrap();
    p
}

#[test]
fn feat_a_model_name_set_only_in_the_parent_file_is_read_from_the_parent() {
    let p: Pool = chain_pool();
    assert_eq!(node_in(&p, "A.bgyml", FMDB).unwrap(), Some(Node::Str("Enemy_X".to_string())));
    assert_eq!(node_in(&p, "A.bgyml", PROJECT).unwrap(), None);
}

#[test]
fn feat_a_parent_chain_that_loops_is_refused_with_its_file() {
    let got: String = node_in(&chain_pool(), "C.bgyml", FMDB).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(got.contains("C.bgyml has a parent chain that does not end"), "{got:?}");
}

#[test]
fn feat_the_files_the_step_reads_join_the_list_for_a_package_build_only_for_entries_of_the_file() {
    assert_eq!(sources().is_empty(), file::load().unwrap().is_empty());
    let all: Vec<String> = crate::custom_enemies::sources();
    for r in file::load().unwrap() {
        for s in sources_of(&r.class) {
            assert!(all.iter().any(|a| a == s), "{s}");
        }
        for (t, _) in &r.skins {
            assert!(all.contains(&tex_path(t)), "{t}");
        }
    }
    assert!(PLAIN.iter().chain(LOOK.iter()).all(|c| !sources_of(c).is_empty()), "READS misses an allowed enemy");
}

fn custom_built(rf: &mut Romfs, pk: &Pack, rst: &mut Option<Rst>) {
    let all: Vec<&'static str> = customs();
    let found: Vec<Vec<&'static str>> = FAMILIES.iter().map(|f| all.iter().copied().filter(|c| (f.base_of)(c).is_some()).collect()).collect();
    write_placed(rf, pk, rst, &Placed { found }, &crate::difficulty::Opts { encounters: true, ..Default::default() }).unwrap();
    likelike_storage::write(rf, pk, rst).unwrap();
}

fn out(rf: &mut Romfs, pk: &Pack, p: &str) -> Option<Vec<u8>> {
    let f: PB = pk.work.join("romfs").join(p);
    if f.is_file() { Some(rf.zs.decompress(&fs::read(&f).unwrap()).unwrap()) } else { None }
}

fn holds(b: &[u8], s: &str) -> bool {
    let mut w: Vec<u8> = (s.len() as u16).to_le_bytes().to_vec();
    w.extend_from_slice(s.as_bytes());
    w.push(0);
    b.windows(w.len()).any(|x| x == w.as_slice())
}

struct Test {
    class: String,
    skins: Vec<(String, String)>,
    glow: Vec<(String, f32)>,
    split: bool,
}

fn plan(rf: &mut Romfs, class: &str, area: bool) -> Test {
    let l: Look = base_look(rf, class);
    let open: Vec<&Skin> = l.skins.iter().filter(|s| s.why.is_none()).collect();
    let mut pick: Vec<&Skin> = Vec::new();
    let wants: [fn(&Skin, &Look) -> bool; 3] = [|s, l| l.in_own.contains(&s.name) && !l.in_model.contains(&s.name), |s, _| !s.glow, |s, _| s.glow];
    for want in wants {
        if let Some(s) = open.iter().find(|s| want(s, &l) && !pick.iter().any(|p| p.name == s.name)) {
            pick.push(s);
        }
    }
    let mut skins: Vec<(String, String)> = Vec::new();
    for s in pick {
        let (_, im): (Vec<u8>, Img) = picture(rf, &s.name);
        let a: Option<[f32; 4]> = if area && skins.is_empty() { Some([0.0, 0.0, 0.5, 0.5]) } else { None };
        if let Some(j) = fitting(&im, a) {
            skins.push((s.name.clone(), j));
        }
    }
    let glow: Vec<(String, f32)> = l.glow.iter().find(|g| g.why().is_none()).map(|g| vec![(g.name.clone(), if g.value == 7.5 { 8.0 } else { 7.5 })]).unwrap_or_default();
    let split: bool = skins.iter().any(|s| l.in_own.contains(&s.0));
    Test { class: class.to_string(), skins, glow, split }
}

#[test]
fn feat_every_allowed_enemy_takes_a_test_recolour_with_glow_into_copies_of_its_own() {
    let Some(mut rf) = game() else { return };
    let dir: PB = std::env::temp_dir().join(format!("ootrr_skin_all_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let pk: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
    let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
    custom_built(&mut rf, &pk, &mut rst);
    let before: BM<String, Vec<u8>> = PLAIN.iter().chain(LOOK.iter()).map(|c| (c.to_string(), out(&mut rf, &pk, &pk::pack_of(c)).unwrap())).collect();
    let tests: Vec<Test> = PLAIN.iter().chain(LOOK.iter()).map(|c| plan(&mut rf, c, *c == "Enemy_C_Anubis")).collect();
    let text: String = file_of(&tests.iter().map(|t| entry(&t.class, &t.skins, &t.glow)).collect::<Vec<String>>());
    let rs: Vec<Recolour> = file::parse(&text).unwrap();
    let was: Rst = rst.clone().unwrap();
    let info_was: Byml = Byml::parse(&out(&mut rf, &pk, ACTOR_INFO).unwrap()).unwrap();
    let (n, lines): (usize, Vec<String>) = build::write_with(&mut rf, &pk, &mut rst, &rs).unwrap();
    let t: Rst = rst.unwrap();
    let mut gaps: Vec<String> = Vec::new();
    let mut fits = |p: &str, need: usize| {
        if t.get(p).is_none_or(|s| (s as usize) < need) {
            gaps.push(format!("{p} needs {need}, the size table holds {:?}", t.get(p)));
        }
    };
    for l in &lines {
        println!("{l}");
    }
    assert_eq!(lines.len(), rs.len());
    let info: Byml = Byml::parse(&out(&mut rf, &pk, ACTOR_INFO).unwrap()).unwrap();
    let names: Vec<u8> = rf.read_zs(NAMES).unwrap();
    let mut copies: Vec<String> = Vec::new();
    let mut wrong: Vec<String> = Vec::new();
    let (mut lights, mut painted, mut anims): (usize, usize, usize) = (0, 0, 0);
    for (test, r) in tests.iter().zip(&rs) {
        let c: &str = &test.class;
        let k: String = code(c).unwrap();
        let game_look: Look = base_look(&mut rf, c);
        let pz: Vec<u8> = out(&mut rf, &pk, &pk::pack_of(c)).unwrap();
        assert_ne!(pz, before[c], "{c}: its pack still points at the game's model");
        let mut pool: Pool = Pool::default();
        pool.add_pack(&sarc::parse(&pz).unwrap()).unwrap();
        let l: Look = look(&mut |p: &str| match out(&mut rf, &pk, p) {
            Some(b) => Ok(Some(b)),
            None => reader(&mut rf)(p),
        }, &pool, c, None).unwrap();
        assert_eq!(l.fmdb, renamed(&game_look.fmdb, &k).unwrap(), "{c}");
        assert_eq!(l.project, if test.split { renamed(&game_look.project, &k).unwrap() } else { game_look.project.clone() }, "{c}");
        let row: &Node = crate::pickup_pack::rows::find(&info, c).unwrap();
        assert_eq!(row.get("FmdbName").and_then(|v| v.as_str()), Some(l.fmdb.as_str()), "{c}");
        if test.split && row.get("ModelProjectName").and_then(|v| v.as_str()) != Some(l.project.as_str()) {
            wrong.push(format!("{c}: its actor row names the project {:?}, not {}", row.get("ModelProjectName"), l.project));
        }
        let grew: usize = pz.len().saturating_sub(before[c].len());
        let (h_was, h): (i32, i32) = (rows::own_heap(&info_was, c).unwrap(), rows::own_heap(&info, c).unwrap());
        if (h as i64) < h_was as i64 + grew as i64 {
            wrong.push(format!("{c}: its heap is {h}, less than {h_was} and the {grew} bytes its pack grew"));
        }
        let dst: String = model_path(&l.project, &l.fmdb);
        let src: String = model_path(&game_look.project, &game_look.fmdb);
        assert!(out(&mut rf, &pk, &src).is_none(), "{src} is written");
        assert_eq!(l.model.len(), game_look.model.len(), "{dst}");
        for (new, old) in [(l.fmdb.clone(), game_look.fmdb.clone()), (format!("{}.{}", l.project, l.fmdb), format!("{}.{}", game_look.project, game_look.fmdb))] {
            if !holds(&l.model, &new) || holds(&l.model, &old) {
                wrong.push(format!("{dst}: holds {new} {}, holds {old} {}", holds(&l.model, &new), holds(&l.model, &old)));
            }
        }
        fits(&dst, l.model.len().max(was.get(&src).unwrap() as usize));
        copies.push(dst);
        let (_, lit): (u64, Vec<Light>) = glows(&l.model, &names, &[]).unwrap();
        for (m, v) in &r.glow {
            assert_eq!(lit.iter().find(|g| g.name == *m).map(|g| g.value), Some(*v), "{c} {m}");
            lights += 1;
        }
        if test.split {
            let adst: String = anim_path(&l.project);
            let a: Vec<u8> = out(&mut rf, &pk, &adst).unwrap();
            let asrc: String = anim_path(&game_look.project);
            let (new, old): (String, String) = (format!("{}.anim", l.project), format!("{}.anim", game_look.project));
            if !holds(&a, &new) || holds(&a, &old) {
                wrong.push(format!("{adst}: holds {new} {}, holds {old} {}", holds(&a, &new), holds(&a, &old)));
            }
            fits(&adst, a.len().max(was.get(&asrc).unwrap() as usize));
            assert!(out(&mut rf, &pk, &asrc).is_none());
            copies.push(adst);
            anims += 1;
        }
        for (old, parts) in &r.skins {
            let new: String = renamed(old, &k).unwrap();
            let p: String = tex_path(&new);
            let got: Vec<u8> = out(&mut rf, &pk, &p).unwrap_or_else(|| panic!("{p} is not written"));
            assert!(out(&mut rf, &pk, &tex_path(old)).is_none(), "{old} is written");
            assert!(l.in_model.contains(&new) || l.in_own.contains(&new), "{c}: nothing names {new}");
            assert!(!l.in_model.contains(old) && !l.in_own.contains(old), "{c}: {old} is still named");
            let (raw, im): (Vec<u8>, Img) = picture(&mut rf, old);
            let mut want: Vec<u8> = raw.clone();
            crate::custom_enemies::beamos::rename_bfres_str(&mut want, old, &new).unwrap();
            let (_, empty): (Count, Vec<usize>) = pt::paint_file(&mut want, &im, parts).unwrap();
            assert!(empty.is_empty());
            assert_eq!(got, want, "{p}: the build's blocks differ from the parts paint");
            assert_ne!(got[..], raw[..], "{p} is not painted");
            assert_eq!(bntx::parse(&got).unwrap()[0].name, new);
            fits(&p, got.len().max(was.get(&tex_path(old)).unwrap() as usize));
            copies.push(p);
            painted += 1;
        }
        let (old, new): (Vec<sarc::Entry>, Vec<sarc::Entry>) = (sarc::parse(&before[c]).unwrap(), sarc::parse(&pz).unwrap());
        for f in [pk::actor_file(c), super::super::beamos::model_info_file(c)] {
            let len = |es: &[sarc::Entry]| es.iter().find(|e| e.name == f).map(|e| e.data.len());
            let now: usize = len(&new).unwrap_or_else(|| panic!("{c}: its pack has no {f}"));
            let need: usize = match (was.get(&f), len(&old)) {
                (Some(s), Some(o)) => s as usize + now.saturating_sub(o),
                _ => now,
            };
            fits(&f, need);
        }
        fits(&pk::pack_of(c), pz.len());
    }
    assert!(gaps.is_empty() && wrong.is_empty(), "{} size table gaps:\n{}\n{} wrong rows or names:\n{}", gaps.len(), gaps.join("\n"), wrong.len(), wrong.join("\n"));
    let mut unique: Vec<String> = copies.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), copies.len(), "two enemies share a copy");
    for b in PLAIN.iter().chain(LOOK.iter()).filter_map(|c| base(c)) {
        assert!(out(&mut rf, &pk, &pk::pack_of(b)).is_none(), "{b} is written");
    }
    println!("{} enemies, {painted} painted textures, {lights} glow strengths, {anims} animation copies, {n} files written", rs.len());
    assert!(rs.iter().filter(|r| !r.skins.is_empty()).count() >= 30, "too few enemies painted");
    assert!(anims >= 3 && lights >= 10 && tests.iter().any(|t| t.skins.iter().any(|s| s.1.contains("area"))));
    let _ = fs::remove_dir_all(&dir);
}

struct Seen {
    game: Folder,
    got: Mutex<BS<String>>,
}

impl Seen {
    fn note<T>(&self, r: &str, x: Res<Option<T>>) -> Res<Option<T>> {
        if let Ok(Some(_)) = &x {
            self.got.lock().unwrap().insert(r.to_string());
        }
        x
    }
}

impl Files for Seen {
    fn kind(&self) -> &'static str {
        "package"
    }

    fn read(&self, r: &str) -> Res<Option<Vec<u8>>> {
        self.note(r, self.game.read(r))
    }

    fn head(&self, r: &str, n: usize) -> Res<Option<Vec<u8>>> {
        self.note(r, self.game.head(r, n))
    }

    fn size(&self, r: &str) -> Res<Option<u64>> {
        self.note(r, self.game.size(r))
    }

    fn has_dir(&self, sub: &str) -> Res<bool> {
        self.got.lock().unwrap().insert(sub.to_string());
        self.game.has_dir(sub)
    }

    fn list(&self, sub: &str) -> Res<Option<Vec<String>>> {
        self.note(sub, self.game.list(sub))
    }

    fn tops(&self) -> Res<Vec<String>> {
        self.game.tops()
    }
}

#[test]
fn feat_a_package_build_holds_every_file_the_step_reads_for_each_allowed_enemy() {
    let Some(mut rf) = game() else { return };
    let dir: PB = std::env::temp_dir().join(format!("ootrr_skin_reads_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let pk: Pack = Pack { root: dir.join("root"), work: dir.join("work") };
    let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf).unwrap());
    custom_built(&mut rf, &pk, &mut rst);
    let tests: Vec<Test> = PLAIN.iter().chain(LOOK.iter()).map(|c| plan(&mut rf, c, false)).collect();
    let rs: Vec<Recolour> = file::parse(&file_of(&tests.iter().map(|t| entry(&t.class, &t.skins, &t.glow)).collect::<Vec<String>>())).unwrap();
    let seen: Arc<Seen> = Arc::new(Seen { game: Folder::new(&ootrr_game::test_romfs::path()), got: Mutex::new(BS::new()) });
    let at: PB = dir.join("game");
    let _m: Mount = Mount::new(&at, seen.clone()).unwrap();
    let mut from: Romfs = Romfs::open(&at).unwrap();
    seen.got.lock().unwrap().clear();
    let (_, lines): (usize, Vec<String>) = build::write_with(&mut from, &pk, &mut rst, &rs).unwrap();
    assert_eq!(lines.len(), PLAIN.len() + LOOK.len());
    let mut list: Vec<String> = crate::required::list(&crate::slice::data::Data::load().unwrap());
    list.extend(reads(&rs));
    let got: BS<String> = seen.got.lock().unwrap().clone();
    let miss: Vec<&String> = got.iter().filter(|g| !list.contains(g)).collect();
    println!("{} files read for {} enemies, {} textures", got.len(), rs.len(), rs.iter().map(|r| r.skins.len()).sum::<usize>());
    assert!(miss.is_empty(), "a package build lacks {} files the step reads: {miss:?}", miss.len());
    let _ = fs::remove_dir_all(&dir);
}
