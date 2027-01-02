use std::fmt::Write as W;
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::TITLE_ID;
use crate::byml::Byml;
use crate::error::{Error as E, Res};
use crate::fres::path::{distance, fly};
use crate::fres::scene::{anchor, flight, write_flight, Flight};
use crate::mod_out::{is_seed_dir, mod_id, MOD_TOML};
use crate::modpack::{Host, Pack};
use crate::romfs::Romfs;
use crate::staging::Out;
use crate::zs;

pub const EVENT: &str = "Dm_DeathMtTrail_0030";
pub const SETTING: &str = "Event/EventSetting/EventSettingComponent/GameEventBaseSetting/Dm_DeathMtTrail_0030.game__event__GameEventBaseSetting.bgyml";
pub const FILES: [&str; 3] = [
    "Model/Dm_DeathMtTrail_0030_Npc_U_Kaepora.anim.bfres.zs",
    "Model/Dm_DeathMtTrail_0030_Player_Child.anim.bfres.zs",
    "CameraAnimation/Dm_DeathMtTrail_0030.camera.bfres.zs",
];
pub const MARKS: [usize; 3] = [0, 549, 1099];
pub const HOLD: usize = 60;
pub const BLEND: usize = 120;
pub const TOP_SPEED: f64 = 0.45;
const WAY: [[f64; 3]; 6] = [
    [7.0, 219.0, -98.0],
    [20.0, 233.0, -62.0],
    [25.4, 234.9, -22.0],
    [14.0, 220.0, 18.0],
    [-14.0, 186.0, 56.0],
    [-48.0, 144.0, 88.0],
];

pub struct Spike {
    pub outs: Vec<Out>,
    pub old: Flight,
    pub new: Flight,
}

pub fn length(v: &Flight) -> f64 {
    v.owl.windows(2).map(|w| distance(w[0].pos, w[1].pos)).sum()
}

pub fn top_speed(v: &Flight) -> f64 {
    v.owl.windows(2).map(|w| distance(w[0].pos, w[1].pos)).fold(0.0, f64::max)
}

pub fn stage(rf: &mut Romfs) -> Res<Spike> {
    let at: [f32; 3] = anchor(&Byml::parse(&rf.read(SETTING)?)?.root)?;
    let mut raw: Vec<Vec<u8>> = Vec::with_capacity(FILES.len());
    let mut ids: Vec<Option<u32>> = Vec::with_capacity(FILES.len());
    for f in FILES {
        let z: Vec<u8> = rf.read(f)?;
        ids.push(zs::dict_of(&z));
        raw.push(rf.zs.decompress(&z)?);
    }
    let sizes: Vec<usize> = raw.iter().map(Vec::len).collect();
    let [owl, link, camera] = raw.as_mut_slice() else { return Err(E::Format("owl flight: a file is missing")) };
    let old: Flight = flight(owl, link, camera, at)?;
    let (Some(first), Some(last)) = (old.owl.get(HOLD), old.owl.last()) else { return Err(E::Format("owl flight: the game's flight is too short")) };
    let mut way: Vec<[f64; 3]> = vec![first.pos];
    way.extend(WAY);
    way.push(last.pos);
    write_flight(owl, link, camera, at, &fly(&old, &way, HOLD, BLEND)?)?;
    let new: Flight = flight(owl, link, camera, at)?;
    let top: f64 = top_speed(&new);
    if top > TOP_SPEED {
        return Err(E::Msg(format!("owl flight: {top:.3} units a frame is faster than {TOP_SPEED}")));
    }
    let mut outs: Vec<Out> = Vec::with_capacity(FILES.len());
    for (i, b) in raw.iter().enumerate() {
        outs.push(Out { path: FILES[i].to_string(), z: zs::compress_raw(b, ids[i])?, old: sizes[i], new: b.len() });
    }
    Ok(Spike { outs, old, new })
}

pub fn report(s: &Spike) -> Res<String> {
    let mut out: String = String::new();
    let bad = |_| E::Format("owl flight: the report could not be written");
    writeln!(out, "{EVENT}: length {:.1} (game {:.1}), top speed {:.3} (game {:.3})", length(&s.new), length(&s.old), top_speed(&s.new), top_speed(&s.old)).map_err(bad)?;
    for (name, v) in [("game", &s.old), ("new", &s.new)] {
        for f in MARKS {
            let (Some(o), Some(l), Some(c)) = (v.owl.get(f), v.link.get(f), v.camera.get(f)) else { return Err(E::Format("owl flight: a marked frame is past the end")) };
            let show = |p: [f64; 3]| format!("({:.3}, {:.3}, {:.3})", p[0], p[1], p[2]);
            writeln!(out, "{name} frame {f}: owl {} link {} camera {} look-at {}", show(o.pos), show(l.pos), show(c.pos), show(c.look)).map_err(bad)?;
        }
    }
    Ok(out)
}

pub fn build(romfs: &P, load: &P, name: &str) -> Res<String> {
    let mut rf: Romfs = Romfs::open(romfs)?;
    let root: PB = Pack::root_for(load, TITLE_ID, name, Host::Longshot)?;
    if is_seed_dir(&root) {
        return Err(E::Msg(format!("owl flight: {} holds a seed, choose another name", root.display())));
    }
    let s: Spike = stage(&mut rf)?;
    let pk: Pack = Pack::create_for(load, TITLE_ID, name, Host::Longshot)?;
    for o in &s.outs {
        pk.write_romfs(&o.path, &o.z)?;
    }
    let exefs: PB = pk.root.join("exefs");
    if fs::read_dir(&exefs)?.next().is_none() {
        fs::remove_dir(&exefs)?;
    }
    let text: String = format!(
        "id = \"{}\"\nname = \"{name}\"\nversion = \"0.1.0\"\ndescription = \"Test of a rewritten owl flight on Death Mountain Trail.\"\norder = \"last\"\n",
        mod_id(name)
    );
    fs::write(pk.root.join(MOD_TOML), text)?;
    report(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Option<PB> {
        ootrr_game::test_romfs::env_os().map(PB::from)
    }

    #[test]
    fn the_flight_keeps_its_ends_and_climbs_to_the_east() {
        let Some(p) = game() else { return };
        let s: Spike = stage(&mut Romfs::open(&p).unwrap()).unwrap();
        let (o, n): (&Flight, &Flight) = (&s.old, &s.new);
        println!("{}", report(&s).unwrap());
        assert_eq!(n.owl.len(), 1100);
        for i in 0..=HOLD {
            assert!(distance(o.owl[i].pos, n.owl[i].pos) < 0.01 && distance(o.link[i].pos, n.link[i].pos) < 0.01, "{i}");
            assert!(distance(o.camera[i].pos, n.camera[i].pos) < 0.01 && distance(o.owl[i].rot, n.owl[i].rot) < 0.01, "{i}");
        }
        assert!(distance(o.owl[1099].pos, n.owl[1099].pos) < 0.01);
        let start: [f64; 3] = n.owl[0].pos;
        assert!((400..=700).any(|i| n.owl[i].pos[1] - start[1] > 24.5 && n.owl[i].pos[0] - start[0] > 24.5));
        assert!((460..=700).all(|i| n.owl[i].pos[1] - o.owl[i].pos[1] > 25.0 && n.owl[i].pos[0] - o.owl[i].pos[0] > 25.0));
        assert!(top_speed(n) <= TOP_SPEED && (300.0..345.0).contains(&length(n)));
        for i in 0..1100 {
            let (a, b): (f64, f64) = (distance(o.owl[i].pos, o.link[i].pos), distance(n.owl[i].pos, n.link[i].pos));
            let (c, d): (f64, f64) = (distance(o.owl[i].pos, o.camera[i].pos), distance(n.owl[i].pos, n.camera[i].pos));
            assert!((a - b).abs() < 0.02 && (c - d).abs() < 0.02, "{i}");
        }
        for w in n.camera.windows(2) {
            assert!(distance(w[0].pos, w[1].pos) < 0.7);
        }
    }

    #[test]
    fn the_mod_holds_the_three_files_at_their_own_size_and_nothing_else() {
        let Some(p) = game() else { return };
        let load: PB = std::env::temp_dir().join(format!("ootrr_owl_flight_{}", std::process::id()));
        let _ = fs::remove_dir_all(&load);
        let text: String = build(&p, &load, "owl-flight").unwrap();
        assert!(text.contains("new frame 549: owl ("));
        let root: PB = load.join("owl-flight");
        let mut rf: Romfs = Romfs::open(&p).unwrap();
        for f in FILES {
            let now: Vec<u8> = rf.zs.decompress(&fs::read(root.join("romfs").join(f)).unwrap()).unwrap();
            let was: Vec<u8> = rf.read_zs(f).unwrap();
            assert!(now.len() == was.len() && now != was, "{f}");
        }
        let count = |d: &str| fs::read_dir(root.join(d)).unwrap().count();
        assert_eq!((count(""), count("romfs"), count("romfs/Model"), count("romfs/CameraAnimation")), (2, 2, 2, 1));
        assert!(fs::read_to_string(root.join(MOD_TOML)).unwrap().contains("id = \"local/owl-flight\""));
        fs::remove_dir_all(&load).unwrap();
    }
}
