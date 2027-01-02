use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::fs;
use std::path::{Path as P, PathBuf as PB};

use crate::byml::{Byml, Node};
use crate::chest_slot::LIST;
use crate::custom_enemies::pack as pk;
use crate::error::{Error as E, Res};
use crate::fight::apply::behaviors;
use crate::fight::cards::Cards;
use crate::fight::extra::{canonical_json_str, SkippedEntry};
use crate::json::{self as jn, Json as J};
use crate::murmur::murmur3_32;
use crate::pickup_pack::rows::{self, ACTOR_INFO};
use crate::romfs::Romfs;
use crate::settings::digest::sha256_hex;

pub const MANIFEST_FILE: &str = "enemies-manifest.json";
pub const COOP_SEED_FILE: &str = "coop-seed.txt";
pub const FOUNDATION_VERSION: u32 = 1;
pub const STANDALONE_DETAILS: &str = "OOTRR standalone enemies mod";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestActor {
    pub base: String,
    pub in_place: bool,
    pub layers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestProjectile {
    pub actor: String,
    pub maker: String,
    pub sync: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestFlag {
    pub name: String,
    pub kind: String,
    pub default: i32,
    pub save: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub foundation_version: u32,
    pub catalogue_sha256: String,
    pub builder_version: String,
    pub custom: bool,
    pub enhanced: bool,
    pub extra_behaviors_sha256: Option<String>,
    pub built_files_sha256: String,
    pub skipped: Vec<SkippedEntry>,
    pub actors: BM<String, ManifestActor>,
    pub projectiles: Vec<ManifestProjectile>,
    pub gamedata_flags: Vec<ManifestFlag>,
}

pub fn builder_version() -> String {
    let ver: &str = env!("CARGO_PKG_VERSION");
    let sha: &str = option_env!("OOTRR_GIT_SHA").unwrap_or("unknown");
    format!("{ver}+{sha}")
}

pub fn catalogue_sha256() -> String {
    let mut buf: Vec<u8> = Vec::new();
    let cards_src: &str = Cards::catalogue_text();
    let cards_canon: String = match jn::parse(cards_src) {
        Ok(v) => canonical_json_str(&v),
        Err(_) => cards_src.replace("\r\n", "\n"),
    };
    buf.extend_from_slice(b"fight_cards\0");
    buf.extend_from_slice(cards_canon.as_bytes());
    buf.push(b'\n');
    for def in behaviors::catalog() {
        buf.extend_from_slice(b"behavior\0");
        buf.extend_from_slice(def.id.as_bytes());
        buf.push(b':');
        buf.extend_from_slice(&def.heap_extra.to_le_bytes());
        for p in def.params {
            buf.push(b'|');
            buf.extend_from_slice(p.key.as_bytes());
            buf.push(b'=');
            buf.extend_from_slice(p.default.to_json().pretty().as_bytes());
        }
        buf.push(b'\n');
    }
    sha256_hex(&buf)
}

pub fn projectile_sync(donor: Option<&str>, actor: &str) -> &'static str {
    let beam: bool = donor.is_some_and(|d| d.contains("Beam") || d.contains("Laser"))
        || actor.contains("Beam")
        || actor.contains("Laser");
    if beam { "lasting_beam" } else { "shared" }
}

pub fn compute_built_files_sha256(
    rf: &mut Romfs,
    romfs_dir: &P,
    actors: &BM<String, ManifestActor>,
    projectiles: &[ManifestProjectile],
    gamedata_flags: &[ManifestFlag],
) -> Res<String> {
    let mut items: BM<String, Vec<u8>> = BM::new();
    let mut pack_actors: BS<String> = actors.keys().cloned().collect();
    for p in projectiles {
        pack_actors.insert(p.actor.clone());
    }
    for name in &pack_actors {
        let rel: String = pk::pack_of(name);
        let full: PB = romfs_dir.join(&rel);
        if !full.is_file() {
            return Err(E::Msg(format!("enemies manifest: listed actor pack missing: {rel}")));
        }
        let z: Vec<u8> = fs::read(&full)?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        items.insert(format!("pack:{rel}"), raw);
    }
    let info_path: PB = romfs_dir.join(ACTOR_INFO);
    if info_path.is_file() && !pack_actors.is_empty() {
        let z: Vec<u8> = fs::read(&info_path)?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let y: Byml = Byml::parse(&raw)?;
        for name in &pack_actors {
            if let Some(row) = rows::find(&y, name) {
                let row_bytes: Vec<u8> = Byml {
                    root: row.clone(),
                    version: 7,
                    big: false,
                }
                .write()?;
                items.insert(format!("actor_info:{name}"), row_bytes);
            }
        }
    }
    let gd_path: PB = romfs_dir.join(LIST);
    if gd_path.is_file() && !gamedata_flags.is_empty() {
        let z: Vec<u8> = fs::read(&gd_path)?;
        let raw: Vec<u8> = rf.zs.decompress(&z)?;
        let y: Byml = Byml::parse(&raw)?;
        if let Some(ints) = y.root.get("Data").and_then(|d| d.get("Int")).and_then(Node::as_arr) {
            for f in gamedata_flags {
                let h: u32 = murmur3_32(f.name.as_bytes(), 0);
                if let Some(row) = ints.iter().find(|r| r.get("Hash") == Some(&Node::U32(h))) {
                    let row_bytes: Vec<u8> = Byml {
                        root: row.clone(),
                        version: 2,
                        big: true,
                    }
                    .write()?;
                    items.insert(format!("gamedata:{}", f.name), row_bytes);
                }
            }
        }
    }
    let mut buf: Vec<u8> = Vec::new();
    for (k, bytes) in &items {
        buf.extend_from_slice(k.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        buf.extend_from_slice(bytes);
    }
    Ok(sha256_hex(&buf))
}

pub fn check_not_seed_dir(root: &P) -> Res<()> {
    if root.join(COOP_SEED_FILE).is_file() || crate::mod_out::is_seed_dir(root) {
        return Err(E::Msg(format!(
            "refusing to build standalone enemies into {}: folder holds a seed mod",
            root.display()
        )));
    }
    Ok(())
}

pub fn check_not_standalone_enemies_dir(root: &P) -> Res<()> {
    if root.join(MANIFEST_FILE).is_file()
        && !root.join(COOP_SEED_FILE).is_file()
        && !crate::mod_out::is_seed_dir(root)
    {
        return Err(E::Msg(format!(
            "refusing to build seed into {}: folder holds a standalone enemies mod",
            root.display()
        )));
    }
    Ok(())
}

impl Manifest {
    pub fn to_json(&self) -> J {
        let skipped: Vec<J> = self
            .skipped
            .iter()
            .map(|s| {
                J::obj()
                    .with("file", J::from(s.file.as_str()))
                    .with("enemy", J::from(s.enemy.as_str()))
                    .with("reason", J::from(s.reason.as_str()))
            })
            .collect();
        let actors: Vec<(String, J)> = self
            .actors
            .iter()
            .map(|(name, a)| {
                let layers: Vec<J> = a.layers.iter().map(|l| J::from(l.as_str())).collect();
                (
                    name.clone(),
                    J::obj()
                        .with("base", J::from(a.base.as_str()))
                        .with("in_place", J::Bool(a.in_place))
                        .with("layers", J::Arr(layers)),
                )
            })
            .collect();
        let projectiles: Vec<J> = self
            .projectiles
            .iter()
            .map(|p| {
                J::obj()
                    .with("actor", J::from(p.actor.as_str()))
                    .with("maker", J::from(p.maker.as_str()))
                    .with("sync", J::from(p.sync.as_str()))
            })
            .collect();
        let flags: Vec<J> = self
            .gamedata_flags
            .iter()
            .map(|f| {
                J::obj()
                    .with("name", J::from(f.name.as_str()))
                    .with("type", J::from(f.kind.as_str()))
                    .with("default", J::Int(i64::from(f.default)))
                    .with("save", J::Bool(f.save))
            })
            .collect();
        let extra_sha: J = match &self.extra_behaviors_sha256 {
            Some(s) => J::from(s.as_str()),
            None => J::Null,
        };
        J::obj()
            .with("foundation_version", J::Int(i64::from(self.foundation_version)))
            .with("catalogue_sha256", J::from(self.catalogue_sha256.as_str()))
            .with("builder_version", J::from(self.builder_version.as_str()))
            .with("custom", J::Bool(self.custom))
            .with("enhanced", J::Bool(self.enhanced))
            .with("extra_behaviors_sha256", extra_sha)
            .with("built_files_sha256", J::from(self.built_files_sha256.as_str()))
            .with("skipped", J::Arr(skipped))
            .with("actors", J::Obj(actors))
            .with("projectiles", J::Arr(projectiles))
            .with("gamedata_flags", J::Arr(flags))
    }

    pub fn write(&self, root: &P) -> Res<PB> {
        let mut s: String = self.to_json().pretty();
        s.push('\n');
        let at: PB = root.join(MANIFEST_FILE);
        fs::write(&at, s)?;
        Ok(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_manifest_serializes_all_required_fields_and_stacking_checks() {
        let dir: PB = std::env::temp_dir().join("ootrr-t07-manifest-stack");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut actors: BM<String, ManifestActor> = BM::new();
        actors.insert(
            "Enemy_IronKnuckle_White".to_string(),
            ManifestActor {
                base: "Enemy_IronKnuckle_White".to_string(),
                in_place: true,
                layers: vec!["changes".to_string(), "enhanced".to_string()],
            },
        );
        let m: Manifest = Manifest {
            foundation_version: FOUNDATION_VERSION,
            catalogue_sha256: catalogue_sha256(),
            builder_version: builder_version(),
            custom: false,
            enhanced: true,
            extra_behaviors_sha256: None,
            built_files_sha256: "00".repeat(32),
            skipped: Vec::new(),
            actors,
            projectiles: vec![ManifestProjectile {
                actor: "BeamosBeam_Enemy_IronKnuckle_White_Ootrr".to_string(),
                maker: "Enemy_IronKnuckle_White".to_string(),
                sync: projectile_sync(Some("BeamosBeam"), "BeamosBeam_Enemy_IronKnuckle_White_Ootrr").to_string(),
            }],
            gamedata_flags: vec![ManifestFlag {
                name: crate::difficulty::enhance_enemies::FIGHT_PLAYER_COUNT_FLAG.to_string(),
                kind: "Int".to_string(),
                default: 1,
                save: false,
            }],
        };
        let path: PB = m.write(&dir).unwrap();
        let parsed: J = jn::parse(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(parsed.get("foundation_version").and_then(J::as_i64), Some(1));
        assert_eq!(parsed.get("extra_behaviors_sha256"), Some(&J::Null));
        assert_eq!(parsed.get("enhanced").and_then(J::as_bool), Some(true));
        assert_eq!(parsed.get("custom").and_then(J::as_bool), Some(false));
        assert_eq!(m.catalogue_sha256.len(), 64);

        assert!(check_not_standalone_enemies_dir(&dir).is_err());
        assert!(check_not_seed_dir(&dir).is_ok());

        fs::write(dir.join(COOP_SEED_FILE), "test-seed\n").unwrap();
        assert!(check_not_seed_dir(&dir).is_err());
        assert!(check_not_standalone_enemies_dir(&dir).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
