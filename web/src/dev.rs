use std::fs;
use std::path::Path as P;
use std::sync::atomic::{AtomicBool, Ordering};

use ootrr_core::error::{Error, Res};
use ootrr_core::json::{self, Json};

static ON: AtomicBool = AtomicBool::new(false);

pub const PROFILE: &str = "profile.json";

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn entry_folder(e: &Json) -> &str {
    e.get("path").and_then(|v| v.as_str()).unwrap_or("").rsplit(['/', '\\']).next().unwrap_or("")
}

fn seed_entry(e: &Json, mods: &P) -> bool {
    let path: &str = e.get("path").and_then(|v| v.as_str()).unwrap_or("");
    let id: &str = e.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ootrr: bool = path.to_ascii_lowercase().contains("ootrr") || id.to_ascii_lowercase().contains("ootrr");
    let folder: &str = entry_folder(e);
    let seed: bool = ootrr_core::mod_out::is_seed_dir(&mods.join(folder));
    ootrr && (folder.is_empty() || !mods.join(folder).is_dir() || seed)
}

pub fn register(root: &P, keep: bool) -> Res<Option<String>> {
    let Some(mods) = root.parent() else { return Ok(None) };
    let Some(profile) = mods.parent().map(|p| p.join(PROFILE)).filter(|p| p.is_file()) else { return Ok(None) };
    let folder: String = root.file_name().map(|n| n.to_string_lossy().to_string()).ok_or(Error::Format("the install folder has no name"))?;
    let id: String = ootrr_core::mod_out::read_mod_id(root).unwrap_or_else(|| ootrr_core::mod_out::mod_id(&folder));
    let mut prof: Json = json::parse(&fs::read_to_string(&profile)?)?;
    let old: Vec<Json> = prof.get("mods").and_then(|m| m.as_arr()).map(|a| a.to_vec()).unwrap_or_default();
    let (mut list, mut gone, mut off): (Vec<Json>, usize, usize) = (Vec::new(), 0, 0);
    for mut e in old {
        let f: String = entry_folder(&e).to_string();
        if !seed_entry(&e, mods) {
            list.push(e);
        } else if keep && !f.is_empty() && f != folder && mods.join(&f).is_dir() {
            e.put("on", Json::Bool(false));
            list.push(e);
            off += 1;
        } else {
            gone += 1;
        }
    }
    list.push(Json::obj().with("id", Json::Str(id)).with("on", Json::Bool(true)).with("path", Json::Str(format!("mods/{folder}"))));
    prof.put("mods", Json::Arr(list));
    fs::write(&profile, prof.pretty())?;
    let kept: String = if off > 0 { format!(" and switched off {off} other seeds") } else { String::new() };
    Ok(Some(format!("Longshot profile {} lists the seed last, dropped {gone} old seed entries{kept}.\n", profile.display())))
}

pub fn clear_zips(root: &P) -> usize {
    let Some(dir) = root.parent() else { return 0 };
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let mut n: usize = 0;
    for e in rd.flatten() {
        let name: String = e.file_name().to_string_lossy().to_string();
        if e.path().is_file() && name.to_ascii_lowercase().contains("ootrr") && name.to_ascii_lowercase().ends_with(".zip") && fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}
