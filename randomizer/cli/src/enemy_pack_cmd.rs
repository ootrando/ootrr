use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::time::Instant;

use ootrr_core::custom_enemies::dev_pack::{self, Done, SpotSpec};
use ootrr_core::error::{Error as E, Res};
use ootrr_core::json::{self, Json};
use ootrr_core::romfs::Romfs;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub romfs: PB,
    pub out_dir: PB,
    pub kind: String,
    pub config: Option<PB>,
    pub spot: Option<SpotSpec>,
    pub dump_defaults: bool,
}

fn arg<'a>(a: &'a [String], i: usize, what: &'static str) -> Res<&'a str> {
    a.get(i).map(|s| s.as_str()).ok_or(E::Format(what))
}

pub fn parse(a: &[String]) -> Res<Opts> {
    let romfs: PB = PB::from(arg(a, 0, "missing romfs_root")?);
    let out_dir: PB = PB::from(arg(a, 1, "missing out_mod_dir")?);
    let kind: String = arg(a, 2, "missing Enemy_C_Kind")?.to_string();
    let mut config: Option<PB> = None;
    let mut spot: Option<SpotSpec> = None;
    let mut dump_defaults: bool = false;
    let mut i: usize = 3;
    while i < a.len() {
        let step: usize = match a[i].as_str() {
            "--config" => {
                config = Some(PB::from(arg(a, i + 1, "missing config json path")?));
                2
            }
            "--spot" => {
                spot = Some(SpotSpec::parse(arg(a, i + 1, "missing spot <Map>:<hash>@x,y,z")?)?);
                2
            }
            "--dump-defaults" => {
                dump_defaults = true;
                1
            }
            other => return Err(E::Msg(format!("{other} is not an option of enemy-pack"))),
        };
        i += step;
    }
    Ok(Opts { romfs, out_dir, kind, config, spot, dump_defaults })
}

pub fn run(a: &[String]) -> Res<()> {
    let o: Opts = parse(a)?;
    if o.dump_defaults {
        let j: Json = dev_pack::default_config_json(&o.kind)?;
        println!("{}", j.pretty());
        return Ok(());
    }
    let t0: Instant = Instant::now();
    let cfg: Option<Json> = match &o.config {
        Some(p) => {
            let text: String = fs::read_to_string(p).map_err(|e| E::Msg(format!("cannot read {}: {e}", p.display())))?;
            Some(json::parse(&text)?)
        }
        None => None,
    };
    if let (Ok(dst), Ok(src)) = (fs::canonicalize(&o.out_dir), fs::canonicalize(&o.romfs)) {
        if dst == src || dst.join("romfs") == src {
            return Err(E::Msg("enemy-pack: refusing to write into the extracted RomFS directory".to_string()));
        }
    }
    let mut rf: Romfs = Romfs::open(P::new(&o.romfs))?;
    let done: Done = dev_pack::write_one(&mut rf, &o.out_dir, &o.kind, cfg.as_ref(), o.spot.as_ref())?;
    let ms: u128 = t0.elapsed().as_millis();
    println!("enemy-pack: wrote {} ({} files) to {} in {} ms", done.kind, done.files.len(), o.out_dir.display(), ms);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn feat_enemy_pack_cli_parses_options_and_rejects_bad_flags() {
        let o: Opts = parse(&args(&[
            "r",
            "out",
            "Enemy_C_TitanTektite",
            "--config",
            "p.json",
            "--spot",
            "HyruleField:03ee375a72cdc3b6@0,148.982,88",
        ]))
        .unwrap();
        assert_eq!(o.kind, "Enemy_C_TitanTektite");
        assert_eq!(o.config, Some(PB::from("p.json")));
        assert!(o.spot.is_some());
        assert!(!o.dump_defaults);

        let d: Opts = parse(&args(&["-", "-", "Enemy_C_BombchuGibdo", "--dump-defaults"])).unwrap();
        assert!(d.dump_defaults);

        assert!(parse(&args(&["r", "out"])).is_err());
        assert!(parse(&args(&["r", "out", "Enemy_C_TitanTektite", "--bogus"])).is_err());
    }
}
