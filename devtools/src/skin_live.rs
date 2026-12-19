use std::fs;
use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::Json;

use crate::skins::{SKIN_RULE, is_skin};

const PACK_ID: &str = "local/skin-preview";
const NO_PACK: &str = "This game was started without the skin preview. Start it again from a playtest.";

pub enum Op {
    Status,
    Show,
    Clear,
}

pub fn op(j: &Json) -> Result<Op, String> {
    match j.get("op").and_then(Json::as_str) {
        Some("status") => Ok(Op::Status),
        Some("show") => Ok(Op::Show),
        Some("clear") => Ok(Op::Clear),
        _ => Err("op must be status, show or clear".to_string()),
    }
}

pub(crate) fn plain_dir(p: &P) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

pub(crate) fn has_id(dir: &P, id: &str) -> bool {
    if !plain_dir(dir) {
        return false;
    }
    let Ok(toml) = fs::read_to_string(dir.join("mod.toml")) else {
        return false;
    };
    toml.lines().any(|l| {
        let t: &str = l.trim();
        t.strip_prefix("id").map(str::trim_start).and_then(|r| r.strip_prefix('=')).is_some_and(|v| v.trim().trim_matches('"') == id)
    })
}

fn is_pack(dir: &P) -> bool {
    plain_dir(&dir.join("textures")) && has_id(dir, PACK_ID)
}

pub fn pack_of(run: &str, manifest: &dyn Fn(&str) -> Option<Json>) -> Result<PB, String> {
    if run.is_empty() {
        return Err(NO_PACK.to_string());
    }
    let m: Json = manifest(run).ok_or("the run folder of this game has no readable manifest")?;
    let mods: &str = m.get("environment").and_then(|e| e.get("LONGSHOT_DEV_MODS")).and_then(Json::as_str).unwrap_or("");
    for dir in std::env::split_paths(mods) {
        if is_pack(&dir) {
            return Ok(dir);
        }
    }
    Err(NO_PACK.to_string())
}

fn skin_name(skin: &str) -> Result<&str, String> {
    if is_skin(skin) {
        Ok(skin)
    } else {
        Err(format!("{skin:?} is not a skin name: skin names are {SKIN_RULE}"))
    }
}

pub fn write(pack: &P, skin: &str, png: &[u8]) -> Result<String, String> {
    let name: &str = skin_name(skin)?;
    if !is_pack(pack) {
        return Err(NO_PACK.to_string());
    }
    let tmp: PB = pack.join(format!("{name}.tmp"));
    let to: PB = pack.join("textures").join(format!("{name}.png"));
    fs::write(&tmp, png).map_err(|e| format!("the skin preview folder could not be written: {e}"))?;
    if let Err(e) = fs::rename(&tmp, &to) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("the skin preview could not be put in place: {e}"));
    }
    Ok(format!("Wrote {name}.png into the skin preview. The game picks it up in a few seconds."))
}

pub fn clear(pack: &P) -> Result<String, String> {
    if !is_pack(pack) {
        return Err(NO_PACK.to_string());
    }
    let mut gone: usize = 0;
    let mut stuck: usize = 0;
    let dir: fs::ReadDir = fs::read_dir(pack.join("textures")).map_err(|e| format!("the skin preview folder could not be read: {e}"))?;
    for e in dir.flatten() {
        let n: String = e.file_name().to_string_lossy().to_string();
        let Some(stem) = n.strip_suffix(".png") else {
            continue;
        };
        let is_file: bool = e.file_type().is_ok_and(|t| t.is_file());
        if is_file && skin_name(stem).is_ok() {
            if fs::remove_file(e.path()).is_ok() {
                gone += 1;
            } else {
                stuck += 1;
            }
        }
    }
    if stuck > 0 {
        return Err(format!("{stuck} skin pictures could not be removed. Press Put back again."));
    }
    Ok(format!("Put back {gone} skin picture(s). The game shows its own skins again in a few seconds."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ootrr_core::json::parse as jp;

    fn root(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-skin-live-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn pack(at: &P, id: &str) -> PB {
        let d: PB = at.join(id.replace('/', "_"));
        fs::create_dir_all(d.join("textures")).unwrap();
        fs::write(d.join("mod.toml"), format!("name = \"x\"\nid = \"{id}\"\n")).unwrap();
        d
    }

    fn manifest(dirs: &[&P]) -> impl Fn(&str) -> Option<Json> {
        let joined: String = std::env::join_paths(dirs.iter().map(|d| d.as_os_str())).unwrap().to_string_lossy().to_string();
        let text: String = Json::obj().with("environment", Json::obj().with("LONGSHOT_DEV_MODS", joined.as_str().into())).to_string();
        move |_: &str| jp(&text).ok()
    }

    #[test]
    fn the_pack_is_the_folder_whose_mod_toml_has_the_id() {
        let r: PB = root("found");
        let other: PB = pack(&r, "local/other");
        let ours: PB = pack(&r, PACK_ID);
        assert_eq!(pack_of("run", &manifest(&[&other, &ours])).unwrap(), ours);
    }

    #[test]
    fn no_pack_and_foreign_folders_are_refused_in_plain_words() {
        let r: PB = root("none");
        let other: PB = pack(&r, "local/other");
        assert_eq!(pack_of("run", &manifest(&[&other])).unwrap_err(), NO_PACK);
        assert_eq!(pack_of("run", &manifest(&[])).unwrap_err(), NO_PACK);
        assert_eq!(pack_of("", &manifest(&[&other])).unwrap_err(), NO_PACK);
        assert!(pack_of("run", &|_: &str| None).is_err());
        let bare: PB = r.join("bare");
        fs::create_dir_all(&bare).unwrap();
        fs::write(bare.join("mod.toml"), format!("id = \"{PACK_ID}\"\n")).unwrap();
        assert_eq!(pack_of("run", &manifest(&[&bare])).unwrap_err(), NO_PACK);
        assert_eq!(write(&other, "A_Alb", b"x").unwrap_err(), NO_PACK);
        assert_eq!(clear(&other).unwrap_err(), NO_PACK);
        assert!(!other.join("textures").join("A_Alb.png").exists());
    }

    #[test]
    fn a_name_that_climbs_out_is_refused() {
        let r: PB = root("names");
        let ours: PB = pack(&r, PACK_ID);
        for bad in ["../A_Alb", "A/B_Alb", "A\\B_Alb", "..", "", "A_Alb.png", "Body", "A B_Alb"] {
            assert!(write(&ours, bad, b"x").is_err(), "{bad}");
        }
        assert_eq!(fs::read_dir(ours.join("textures")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&r).unwrap().count(), 1);
    }

    #[test]
    fn show_writes_the_picture_and_leaves_no_temporary_file() {
        let r: PB = root("show");
        let ours: PB = pack(&r, PACK_ID);
        write(&ours, "Mt_Body_Alb", b"one").unwrap();
        write(&ours, "Mt_Body_Alb", b"two").unwrap();
        assert_eq!(fs::read(ours.join("textures").join("Mt_Body_Alb.png")).unwrap(), b"two");
        let mut names: Vec<String> = fs::read_dir(&ours).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, ["mod.toml", "textures"]);
    }

    #[test]
    fn clear_removes_only_skin_pictures_and_leaves_other_files() {
        let r: PB = root("clear");
        let ours: PB = pack(&r, PACK_ID);
        let t: PB = ours.join("textures");
        write(&ours, "A_Alb", b"a").unwrap();
        write(&ours, "B_Alb", b"b").unwrap();
        for keep in ["Other.png", "C_Alb.txt", "notes.md", "D_Alb.png.bak"] {
            fs::write(t.join(keep), b"k").unwrap();
        }
        fs::write(t.join("Bad Name_Alb.png"), b"k").unwrap();
        fs::create_dir_all(t.join("Sub_Alb.png")).unwrap();
        assert!(clear(&ours).unwrap().contains('2'));
        let mut left: Vec<String> = fs::read_dir(&t).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["Bad Name_Alb.png", "C_Alb.txt", "D_Alb.png.bak", "Other.png", "Sub_Alb.png", "notes.md"]);
        assert!(ours.join("mod.toml").is_file());
    }

    #[test]
    fn feat_show_in_game_writes_a_numbered_skin_and_put_back_removes_only_what_it_can_write() {
        let r: PB = root("numbered");
        let ours: PB = pack(&r, PACK_ID);
        let t: PB = ours.join("textures");
        write(&ours, "Mt_Armor_X_Alb.1", b"a").unwrap();
        write(&ours, "Y_Alb.12", b"b").unwrap();
        assert_eq!(fs::read(t.join("Mt_Armor_X_Alb.1.png")).unwrap(), b"a");
        for bad in ["A_Alb.123", "A_Alb.", "A_Alb.1.png", "A_Nrm.0", "../A_Alb.0"] {
            assert!(write(&ours, bad, b"x").is_err(), "{bad}");
        }
        for keep in ["A_Alb.123.png", "A_Alb.x.png", "A_Nrm.0.png", "A_Alb.0.png.bak"] {
            fs::write(t.join(keep), b"k").unwrap();
        }
        assert!(clear(&ours).unwrap().starts_with("Put back 2 "));
        let mut left: Vec<String> = fs::read_dir(&t).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["A_Alb.0.png.bak", "A_Alb.123.png", "A_Alb.x.png", "A_Nrm.0.png"]);
    }

    #[cfg(windows)]
    fn hold(t: &P) -> fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().read(true).share_mode(1).open(t.join("A_Alb.png")).unwrap()
    }

    #[cfg(windows)]
    fn release(_t: &P) {}

    #[cfg(unix)]
    fn hold(t: &P) -> fs::File {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(t, fs::Permissions::from_mode(0o555)).unwrap();
        fs::File::open(t.join("A_Alb.png")).unwrap()
    }

    #[cfg(unix)]
    fn release(t: &P) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(t, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn clear_says_so_when_a_picture_cannot_be_removed() {
        let r: PB = root("stuck");
        let ours: PB = pack(&r, PACK_ID);
        let t: PB = ours.join("textures");
        write(&ours, "A_Alb", b"a").unwrap();
        write(&ours, "B_Alb", b"b").unwrap();
        let held: fs::File = hold(&t);
        let got: Result<String, String> = clear(&ours);
        drop(held);
        release(&t);
        let want: usize = if cfg!(windows) { 1 } else { 2 };
        assert_eq!(got.unwrap_err(), format!("{want} skin pictures could not be removed. Press Put back again."));
        assert!(t.join("A_Alb.png").is_file());
        assert!(clear(&ours).unwrap().starts_with(&format!("Put back {want} ")));
        assert_eq!(fs::read_dir(&t).unwrap().count(), 0);
    }

    #[test]
    fn ops_parse() {
        assert!(matches!(op(&jp("{\"op\":\"status\"}").unwrap()), Ok(Op::Status)));
        assert!(matches!(op(&jp("{\"op\":\"show\"}").unwrap()), Ok(Op::Show)));
        assert!(matches!(op(&jp("{\"op\":\"clear\"}").unwrap()), Ok(Op::Clear)));
        assert!(op(&jp("{\"op\":\"x\"}").unwrap()).is_err());
        assert!(op(&jp("{}").unwrap()).is_err());
    }
}
