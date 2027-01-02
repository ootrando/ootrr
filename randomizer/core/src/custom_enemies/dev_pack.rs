use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::custom_enemies::{bombchu_gibdo, bongo_hand, gossip_missile, kamikaze_keese, pack as pk, titan_tektite};
use crate::error::{Error as E, Res};
use crate::flow_locations::dict_id;
use crate::json::Json;
use crate::romfs::Romfs;
use crate::rsizetable::{self, Rst};
use crate::staging::{grow_out, Out, BANC_DICT};
use crate::zs;

#[derive(Clone, Debug, PartialEq)]
pub struct SpotSpec {
    pub map: String,
    pub hash: u64,
    pub pos: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct Done {
    pub kind: String,
    pub files: Vec<String>,
    pub banc: Option<String>,
}

impl SpotSpec {
    pub fn parse(s: &str) -> Res<SpotSpec> {
        let Some((lhs, rhs)) = s.split_once('@') else {
            return Err(E::Msg(format!("enemy-pack: --spot must be <Map>:<hash>@x,y,z, not {s}")));
        };
        let Some((map, hash_s)) = lhs.split_once(':') else {
            return Err(E::Msg(format!("enemy-pack: --spot must be <Map>:<hash>@x,y,z, not {s}")));
        };
        let map_t: &str = map.trim();
        let hash_t: &str = hash_s.trim();
        if map_t.is_empty() || hash_t.is_empty() {
            return Err(E::Msg(format!("enemy-pack: empty map or hash in --spot {s}")));
        }
        let hash: u64 = if let Some(hex) = hash_t.strip_prefix("0x").or_else(|| hash_t.strip_prefix("0X")) {
            u64::from_str_radix(hex, 16).map_err(|_| E::Msg(format!("enemy-pack: invalid hex hash {hash_t}")))?
        } else if hash_t.len() == 16 && hash_t.chars().all(|c| c.is_ascii_hexdigit()) && hash_t.chars().any(|c| c.is_ascii_alphabetic()) {
            u64::from_str_radix(hash_t, 16).map_err(|_| E::Msg(format!("enemy-pack: invalid hex hash {hash_t}")))?
        } else {
            hash_t
                .parse::<u64>()
                .or_else(|_| u64::from_str_radix(hash_t, 16))
                .map_err(|_| E::Msg(format!("enemy-pack: invalid hash {hash_t}")))?
        };
        let coords: Vec<f32> = rhs
            .split(',')
            .map(|c| c.trim().parse::<f32>().ok().filter(|x| x.is_finite()))
            .collect::<Option<Vec<f32>>>()
            .ok_or_else(|| E::Msg(format!("enemy-pack: invalid coordinates in --spot {s}")))?;
        let pos: [f32; 3] = coords.try_into().map_err(|_| E::Msg(format!("enemy-pack: --spot needs x,y,z, not {rhs}")))?;
        Ok(SpotSpec { map: map_t.to_string(), hash, pos })
    }
}

fn supported() -> String {
    [titan_tektite::CLASS, bombchu_gibdo::CLASS, kamikaze_keese::CLASS, bongo_hand::CLASS, gossip_missile::CLASS].join(", ")
}

pub fn default_config_json(kind: &str) -> Res<Json> {
    match kind {
        titan_tektite::CLASS => Ok(titan_tektite::Config::default().to_json()),
        bombchu_gibdo::CLASS => Ok(bombchu_gibdo::Config::default().to_json()),
        kamikaze_keese::CLASS => Ok(kamikaze_keese::Config::default().to_json()),
        bongo_hand::CLASS => Ok(bongo_hand::Config::default().to_json()),
        gossip_missile::CLASS => Ok(gossip_missile::Config::default().to_json()),
        _ => Err(E::Msg(format!("enemy-pack: '{kind}' has no tunable Config (supported: {})", supported()))),
    }
}

fn resolve_banc_path(rf: &Romfs, map: &str) -> Res<String> {
    if map.starts_with("Banc/") && map.ends_with(".zs") {
        if rf.has(map)? {
            return Ok(map.to_string());
        }
        return Err(E::Msg(format!("enemy-pack: RomFS has no {map}")));
    }
    let exact: String = format!("/{map}_Static.bcett.byml.zs");
    let adult: String = format!("/{map}_Adult_Static.bcett.byml.zs");
    let all: Vec<String> = rf.list("Banc")?;
    if let Some(p) = all.iter().find(|p| p.ends_with(&exact)) {
        return Ok(p.clone());
    }
    if let Some(p) = all.iter().find(|p| p.ends_with(&adult)) {
        return Ok(p.clone());
    }
    Err(E::Msg(format!("enemy-pack: no Banc static file found for map '{map}'")))
}

fn patch_banc_spot(rf: &mut Romfs, kind: &str, spot: &SpotSpec) -> Res<Out> {
    let path: String = resolve_banc_path(rf, &spot.map)?;
    let orig_z: Vec<u8> = rf.read(&path)?;
    let id: u32 = dict_id(&orig_z).unwrap_or(BANC_DICT);
    let orig_raw: Vec<u8> = rf.zs.decompress(&orig_z)?;
    let mut y: Byml = Byml::parse(&orig_raw)?;
    let Node::Arr(actors) = y.root.get_mut("Actors").ok_or_else(|| E::Msg(format!("enemy-pack: {path} has no Actors")))? else {
        return Err(E::Msg(format!("enemy-pack: {path} Actors is not an array")));
    };
    let mut hit: bool = false;
    for a in actors.iter_mut() {
        let h: Option<u64> = match a.get("Hash") {
            Some(Node::U64(v)) => Some(*v),
            Some(Node::I64(v)) => Some(*v as u64),
            _ => None,
        };
        if h == Some(spot.hash) {
            a.set("Gyaml", Node::Str(kind.to_string()));
            a.set("Translate", Node::Arr(vec![Node::F32(spot.pos[0]), Node::F32(spot.pos[1]), Node::F32(spot.pos[2])]));
            hit = true;
            break;
        }
    }
    if !hit {
        return Err(E::Msg(format!("enemy-pack: {path} has no actor with hash {:016x}", spot.hash)));
    }
    let new_raw: Vec<u8> = y.write()?;
    let new_z: Vec<u8> = zs::compress_raw(&new_raw, Some(id))?;
    Ok(Out { path, z: new_z, old: orig_raw.len(), new: new_raw.len() })
}

fn write_file(base: &P, rel: &str, bytes: &[u8]) -> Res<()> {
    let dst: PB = base.join(rel);
    if let Some(par) = dst.parent() {
        fs::create_dir_all(par)?;
    }
    fs::write(&dst, bytes)?;
    Ok(())
}

pub fn write_one(rf: &mut Romfs, out_mod_dir: &P, kind: &str, config: Option<&Json>, spot: Option<&SpotSpec>) -> Res<Done> {
    let mut rst: Rst = rsizetable::load(rf)?;
    let none = |_: &str| -> Option<Vec<u8>> { None };
    let made: pk::Made = match kind {
        titan_tektite::CLASS => {
            let cfg: titan_tektite::Config = match config {
                Some(j) => titan_tektite::Config::from_json(j)?,
                None => titan_tektite::Config::default(),
            };
            pk::stage_one(rf, &none, &rst, titan_tektite::CLASS, titan_tektite::BASE, |b, f, c| titan_tektite::build_with(b, f, c, &cfg))?
        }
        bombchu_gibdo::CLASS => {
            let cfg: bombchu_gibdo::Config = match config {
                Some(j) => bombchu_gibdo::Config::from_json(j)?,
                None => bombchu_gibdo::Config::default(),
            };
            bombchu_gibdo::stage(rf, &none, &rst, &cfg)?
        }
        kamikaze_keese::CLASS => {
            let cfg: kamikaze_keese::Config = match config {
                Some(j) => kamikaze_keese::Config::from_json(j)?,
                None => kamikaze_keese::Config::default(),
            };
            kamikaze_keese::stage(rf, &none, &rst, &cfg)?
        }
        bongo_hand::CLASS => {
            let cfg: bongo_hand::Config = match config {
                Some(j) => bongo_hand::Config::from_json(j)?,
                None => bongo_hand::Config::default(),
            };
            bongo_hand::stage(rf, &none, &rst, &cfg)?
        }
        gossip_missile::CLASS => {
            let cfg: gossip_missile::Config = match config {
                Some(j) => gossip_missile::Config::from_json(j)?,
                None => gossip_missile::Config::default(),
            };
            gossip_missile::stage(rf, &none, &rst, &cfg)?
        }
        _ => return Err(E::Msg(format!("enemy-pack: unsupported kind '{kind}' (supported: {})", supported()))),
    };

    pk::sized(rf, &mut rst, &made)?;

    let romfs_dir: PB = out_mod_dir.join("romfs");
    fs::create_dir_all(&romfs_dir)?;
    let toml: String = format!("name = \"enemy-pack-{kind}\"\nversion = \"0.1.0\"\n");
    fs::write(out_mod_dir.join("mod.toml"), toml.as_bytes())?;

    let mut files: Vec<String> = Vec::new();
    for o in &made.outs {
        write_file(&romfs_dir, &o.path, &o.z)?;
        files.push(o.path.clone());
    }

    let mut banc_path: Option<String> = None;
    if let Some(sp) = spot {
        let out: Out = patch_banc_spot(rf, kind, sp)?;
        grow_out(rf, &mut rst, &out)?;
        write_file(&romfs_dir, &out.path, &out.z)?;
        files.push(out.path.clone());
        banc_path = Some(out.path);
    }

    let rst_path: &str = rsizetable::TABLE_PATH;
    let rst_raw: Vec<u8> = rst.write()?;
    let rst_id: Option<u32> = rf.read_opt(rst_path)?.and_then(|b| dict_id(&b));
    let rst_z: Vec<u8> = zs::compress_raw(&rst_raw, rst_id)?;
    write_file(&romfs_dir, rst_path, &rst_z)?;
    files.push(rst_path.to_string());

    Ok(Done { kind: kind.to_string(), files, banc: banc_path })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickup_pack::rows::{ACTOR_INFO, GAME_ACTOR_INFO};
    use crate::pickup_pack::tag::TAG;

    #[test]
    fn feat_spot_spec_parses_hex_and_decimal_hashes_and_rejects_bad_input() {
        let a: SpotSpec = SpotSpec::parse("HyruleField:03ee375a72cdc3b6@0,148.982,88").unwrap();
        assert_eq!(a.map, "HyruleField");
        assert_eq!(a.hash, 0x03ee375a72cdc3b6);
        assert_eq!(a.pos, [0.0, 148.982, 88.0]);

        let b: SpotSpec = SpotSpec::parse("HyruleField_Adult:283224885305787318@15.0,149.348,95.0").unwrap();
        assert_eq!(b.hash, 283224885305787318);

        assert!(SpotSpec::parse("HyruleField@0,0,0").is_err());
        assert!(SpotSpec::parse("HyruleField:abc@0,0").is_err());
        assert!(SpotSpec::parse(":123@0,0,0").is_err());
        assert!(default_config_json("Enemy_Unknown").is_err());
        assert_eq!(default_config_json(kamikaze_keese::CLASS).unwrap().pretty(), kamikaze_keese::Config::default().to_json().pretty());
        assert_eq!(default_config_json(bongo_hand::CLASS).unwrap().pretty(), bongo_hand::Config::default().to_json().pretty());
    }

    #[test]
    fn feat_dev_pack_writes_single_enemy_mod_with_config_and_spot() {
        let Some(root) = ootrr_game::test_romfs::env_os().map(PB::from) else { return };
        if !root.is_dir() {
            return;
        }
        let mut rf: Romfs = Romfs::open(&root).unwrap();
        let banc_raw: Vec<u8> = rf.read_zs("Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs").unwrap();
        let banc_y: Byml = Byml::parse(&banc_raw).unwrap();
        let first_hash: u64 = banc_y
            .root
            .get("Actors")
            .and_then(Node::as_arr)
            .unwrap()
            .iter()
            .find(|a| a.get("Gyaml").and_then(Node::as_str).is_some_and(|g| g.starts_with("Enemy_")))
            .and_then(|a| match a.get("Hash") {
                Some(Node::U64(v)) => Some(*v),
                Some(Node::I64(v)) => Some(*v as u64),
                _ => None,
            })
            .unwrap();
        let dir: PB = std::env::temp_dir().join(format!("ootrr_dev_pack_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg: Json = crate::json::parse(r#"{"track_range": 55.0}"#).unwrap();
        let sp: SpotSpec = SpotSpec::parse(&format!("HyruleField:{first_hash:016x}@0,148.982,88")).unwrap();
        let done: Done = write_one(&mut rf, &dir, titan_tektite::CLASS, Some(&cfg), Some(&sp)).unwrap();
        assert!(dir.join("mod.toml").is_file());
        assert!(dir.join("romfs").join(pk::pack_of(titan_tektite::CLASS)).is_file());
        assert!(dir.join("romfs").join(ACTOR_INFO).is_file());
        assert!(dir.join("romfs").join(GAME_ACTOR_INFO).is_file());
        assert!(dir.join("romfs").join(TAG).is_file());
        assert!(dir.join("romfs").join(rsizetable::TABLE_PATH).is_file());
        assert_eq!(done.banc.as_deref(), Some("Banc/HyruleField/HyruleField_Adult_Static.bcett.byml.zs"));
        let _ = fs::remove_dir_all(&dir);

        let kk_cfg: Json = crate::json::parse(r#"{"fuse_frames": 30}"#).unwrap();
        let kk: Done = write_one(&mut rf, &dir, kamikaze_keese::CLASS, Some(&kk_cfg), None).unwrap();
        assert!(dir.join("romfs").join(pk::pack_of(kamikaze_keese::CLASS)).is_file());
        assert!(kk.banc.is_none());
        let _ = fs::remove_dir_all(&dir);

        let bh_cfg: Json = crate::json::parse(r#"{"hand_scale": 0.4}"#).unwrap();
        let bh: Done = write_one(&mut rf, &dir, bongo_hand::CLASS, Some(&bh_cfg), None).unwrap();
        assert!(dir.join("romfs").join(pk::pack_of(bongo_hand::CLASS)).is_file());
        assert!(bh.banc.is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
