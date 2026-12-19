use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::time::{SystemTime, UNIX_EPOCH};

use ootrr_core::json::{self, Json};
use ootrr_web::error::{Fail, Hr};

use crate::gs::shown;
use crate::records::hash;

pub(crate) const FILE: &str = "flair_layout.json";
const ELEMENT: &str = "flair";
const MAKE_ASSETS: &str = "python -I tools/flair_layout/make_assets.py";
const PLAY: [&str; 3] = ["normal", "pro", "master"];
const SCREENS: [&str; 6] = ["normal", "pro", "master", "pause", "game_over", "the_end"];
const KEYS: [&str; 3] = ["x", "y", "size"];
const PIECES: [(&str, f64, f64); 7] = [
    ("randomness_icon", 1.0, 1.0),
    ("randomness", 1.5, 0.7),
    ("difficulty_icon", 1.0, 1.0),
    ("difficulty", 1.5, 0.7),
    ("game_overs_icon", 1.0, 1.0),
    ("game_overs", 1.5, 0.7),
    ("play_time", 2.42, 0.7),
];
const ASSET_NAMES: [&str; 11] = [
    "number.otf",
    "randomness_icon.png",
    "difficulty_icon.png",
    "game_overs_icon.png",
    "bg-normal-708.png",
    "bg-normal-828.png",
    "bg-pro.png",
    "bg-master.png",
    "bg-pause.png",
    "bg-game_over.png",
    "bg-the_end.png",
];
const MIN_SIZE: f64 = 16.0;
const MAX_SIZE: f64 = 400.0;
const HALF_W: f64 = 1920.0;
const HALF_H: f64 = 1080.0;
const MOVES: [f64; 3] = [32.0, -28.0, -88.0];
const TOUCH: f64 = 1e-5;
const FIRST_FORM: &str = "this is the first form of the layout file, the one with \"play\". The page needs the second form, with each of the six screens: docs/features/flair/layout-page.md";

struct Refused {
    msg: String,
    screen: String,
    piece: String,
}

impl Refused {
    fn new(what: &str, screen: &str, piece: &str) -> Refused {
        let place: String = match (screen.is_empty(), piece.is_empty()) {
            (true, true) => String::new(),
            (false, true) => screen.to_string(),
            (true, false) => piece.to_string(),
            (false, false) => format!("{screen} {piece}"),
        };
        let msg: String = if place.is_empty() { what.to_string() } else { format!("{place}: {what}") };
        Refused { msg, screen: screen.to_string(), piece: piece.to_string() }
    }

    fn json(&self) -> Json {
        Json::obj()
            .with("ok", false.into())
            .with("error", self.msg.as_str().into())
            .with("screen", self.screen.as_str().into())
            .with("piece", self.piece.as_str().into())
    }
}

fn num_of(v: &Json) -> Option<f64> {
    let f: f64 = match v {
        Json::Int(n) => *n as f64,
        Json::Num(n) => *n,
        _ => return None,
    };
    f.is_finite().then_some(f)
}

fn piece_dims(name: &str) -> Option<(f64, f64)> {
    PIECES.iter().find(|(k, _, _)| *k == name).map(|(_, w, h)| (*w, *h))
}

fn check_place(screen: &str, piece: &str, p: &Json, moves: &[f64]) -> Result<(), Refused> {
    let Some((pw, ph)) = piece_dims(piece) else {
        return Err(Refused::new("unknown piece", screen, piece));
    };
    let Some(obj) = p.as_obj() else {
        return Err(Refused::new("is not an object", screen, piece));
    };
    let mut vals: [Option<f64>; 3] = [None; 3];
    for (k, v) in obj {
        let Some(idx) = KEYS.iter().position(|want| *want == k) else {
            return Err(Refused::new(&format!("unknown key {k}"), screen, piece));
        };
        if vals[idx].is_some() {
            return Err(Refused::new(&format!("duplicate key {k}"), screen, piece));
        }
        let Some(n) = num_of(v) else {
            return Err(Refused::new(&format!("{k} is not a number"), screen, piece));
        };
        vals[idx] = Some(n);
    }
    let [Some(x), Some(y), Some(size)] = vals else {
        return Err(Refused::new("needs x, y and size", screen, piece));
    };
    if !(MIN_SIZE..=MAX_SIZE).contains(&size) {
        return Err(Refused::new(&format!("size {size} is outside {MIN_SIZE}..{MAX_SIZE}"), screen, piece));
    }
    let w: f64 = size * pw;
    let h: f64 = size * ph;
    let far: bool = x.abs().max(y.abs()) > 2.0 * HALF_W;
    let out_y: bool = moves.iter().any(|m| (y + m).abs() + h / 2.0 > HALF_H + TOUCH);
    if far || x < -HALF_W || x + w > HALF_W + TOUCH || out_y {
        return Err(Refused::new("leaves the screen", screen, piece));
    }
    Ok(())
}

fn check_screen(screen: &str, s: &Json) -> Result<(), Refused> {
    if !SCREENS.contains(&screen) {
        return Err(Refused::new("unknown screen", screen, ""));
    }
    let Some(obj) = s.as_obj() else {
        return Err(Refused::new("is not an object", screen, ""));
    };
    let mut seen_follow: bool = false;
    let mut follow: Option<bool> = None;
    let mut pieces: Option<&[(String, Json)]> = None;
    for (k, v) in obj {
        match k.as_str() {
            "follow" => {
                if seen_follow {
                    return Err(Refused::new("duplicate key follow", screen, ""));
                }
                seen_follow = true;
                if let Json::Bool(b) = v {
                    follow = Some(*b);
                }
            }
            "pieces" => {
                if pieces.is_some() {
                    return Err(Refused::new("duplicate key pieces", screen, ""));
                }
                if let Some(p) = v.as_obj() {
                    pieces = Some(p);
                }
            }
            _ => return Err(Refused::new(&format!("unknown key {k}"), screen, "")),
        }
    }
    let is_play: bool = PLAY.contains(&screen);
    if is_play && follow.is_none() {
        return Err(Refused::new("needs follow, true or false", screen, ""));
    }
    if !is_play && seen_follow {
        return Err(Refused::new("hearts and magic do not move this screen: it has no follow", screen, ""));
    }
    let Some(ps) = pieces else {
        return Err(Refused::new("needs pieces, an object", screen, ""));
    };
    let zero: [f64; 1] = [0.0];
    let moves: &[f64] = if follow == Some(true) { &MOVES } else { &zero };
    let mut seen: Vec<&str> = Vec::with_capacity(ps.len());
    for (piece, p) in ps {
        if seen.contains(&piece.as_str()) {
            return Err(Refused::new("duplicate piece", screen, piece));
        }
        seen.push(piece.as_str());
        check_place(screen, piece, p, moves)?;
    }
    Ok(())
}

fn check(layout: &Json) -> Result<(), Refused> {
    let Some(top) = layout.as_obj() else {
        return Err(Refused::new("the layout is not an object", "", ""));
    };
    if top.iter().any(|(k, _)| k == "play") {
        return Err(Refused::new(FIRST_FORM, "", ""));
    }
    let mut flair: Option<&[(String, Json)]> = None;
    for (k, v) in top {
        if k != ELEMENT {
            return Err(Refused::new(&format!("unknown element {k}"), "", ""));
        }
        if flair.is_some() {
            return Err(Refused::new("duplicate element flair", "", ""));
        }
        if let Some(f) = v.as_obj() {
            flair = Some(f);
        }
    }
    let Some(screens) = flair else {
        return Err(Refused::new("needs flair, an object", "", ""));
    };
    let mut seen: Vec<&str> = Vec::with_capacity(screens.len());
    for (screen, s) in screens {
        if seen.contains(&screen.as_str()) {
            return Err(Refused::new("duplicate screen", screen, ""));
        }
        seen.push(screen.as_str());
        check_screen(screen, s)?;
    }
    for want in SCREENS {
        if !seen.contains(&want) {
            return Err(Refused::new("this screen is required", want, ""));
        }
    }
    Ok(())
}

fn fmt_num(v: f64) -> String {
    let r: f64 = (v * 100.0).round() / 100.0;
    let r: f64 = if r == 0.0 { 0.0 } else { r };
    if (r - r.trunc()).abs() < 1e-9 {
        return format!("{}", r as i64);
    }
    let s: String = format!("{r:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn file_text(layout: &Json) -> Result<String, Refused> {
    let Some(flair) = layout.get(ELEMENT) else {
        return Err(Refused::new("needs flair, an object", "", ""));
    };
    let mut screen_blocks: Vec<String> = Vec::with_capacity(SCREENS.len());
    for screen in SCREENS {
        let Some(s) = flair.get(screen) else {
            return Err(Refused::new("this screen is required", screen, ""));
        };
        let Some(pieces) = s.get("pieces") else {
            return Err(Refused::new("needs pieces, an object", screen, ""));
        };
        let mut rows: Vec<String> = Vec::new();
        for (piece, _, _) in PIECES {
            if let Some(p) = pieces.get(piece) {
                let mut fields: Vec<String> = Vec::with_capacity(3);
                for k in KEYS {
                    let v: f64 = p.get(k).and_then(num_of).ok_or_else(|| Refused::new("needs x, y and size", screen, piece))?;
                    fields.push(format!("\"{k}\": {}", fmt_num(v)));
                }
                rows.push(format!("        \"{piece}\": {{{}}}", fields.join(", ")));
            }
        }
        let follow_line: String = match s.get("follow") {
            Some(Json::Bool(b)) => format!("      \"follow\": {b},\n"),
            _ => String::new(),
        };
        let pieces_block: String = if rows.is_empty() { "{}".to_string() } else { format!("{{\n{}\n      }}", rows.join(",\n")) };
        screen_blocks.push(format!("    \"{screen}\": {{\n{follow_line}      \"pieces\": {pieces_block}\n    }}"));
    }
    Ok(format!("{{\n  \"{ELEMENT}\": {{\n{}\n  }}\n}}\n", screen_blocks.join(",\n")))
}

fn root_of(modkit: &P) -> &P {
    modkit.parent().unwrap_or(modkit)
}

fn assets_dir(modkit: &P) -> PB {
    root_of(modkit).join("tmp").join("derived").join("flair-layout")
}

fn backups_dir(modkit: &P) -> PB {
    root_of(modkit).join("tmp").join("state").join("flair-layout")
}

fn read_file(path: &P) -> Result<(String, String), Refused> {
    let raw: Vec<u8> = fs::read(path).map_err(|e| Refused::new(&format!("cannot read {}: {e}", shown(path)), "", ""))?;
    let ver: String = hash(&raw);
    let text: String = String::from_utf8(raw).map_err(|e| Refused::new(&format!("cannot read {}: {e}", shown(path)), "", ""))?;
    Ok((text, ver))
}

fn write_atomic(path: &P, text: &str) -> Result<(), Refused> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Refused::new(&format!("cannot write {}: {e}", shown(path)), "", ""))?;
    }
    let name: String = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp: PB = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&tmp, text.as_bytes()).map_err(|e| Refused::new(&format!("cannot write {}: {e}", shown(path)), "", ""))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(Refused::new(&format!("cannot write {}: {e}", shown(path)), "", ""));
    }
    Ok(())
}

pub(crate) fn get(data_dir: &P, modkit: &P) -> Json {
    let path: PB = data_dir.join(FILE);
    let missing: bool = !ASSET_NAMES.iter().all(|n| assets_dir(modkit).join(n).is_file());
    let (text, version): (String, String) = match read_file(&path) {
        Ok(v) => v,
        Err(r) => return r.json(),
    };
    let layout: Json = match json::parse(&text) {
        Ok(j) => j,
        Err(e) => return Refused::new(&format!("not readable as JSON: {e}"), "", "").json(),
    };
    if let Err(r) = check(&layout) {
        return r.json();
    }
    Json::obj()
        .with("ok", true.into())
        .with("file", shown(&path).as_str().into())
        .with("make_assets", if missing { MAKE_ASSETS } else { "" }.into())
        .with("layout", layout)
        .with("version", version.as_str().into())
}

pub(crate) fn post(data_dir: &P, modkit: &P, body: &Json) -> Json {
    let path: PB = data_dir.join(FILE);
    let Some(layout) = body.get("layout") else {
        return Refused::new("the layout is not an object", "", "").json();
    };
    let version: &str = body.get("version").and_then(Json::as_str).unwrap_or("");
    if let Err(r) = check(layout) {
        return r.json();
    }
    let text: String = match file_text(layout) {
        Ok(t) => t,
        Err(r) => return r.json(),
    };
    match json::parse(&text) {
        Ok(parsed) => {
            if let Err(r) = check(&parsed) {
                return r.json();
            }
        }
        Err(e) => return Refused::new(&format!("not readable as JSON: {e}"), "", "").json(),
    }
    let (old, now): (String, String) = match read_file(&path) {
        Ok(v) => v,
        Err(r) => return r.json(),
    };
    if now != version {
        return Refused::new(
            "the file changed since this page read it. \"Back to saved\" reads it again; Undo then brings your changes back, and saving them loses the places the file has now",
            "",
            "",
        )
        .json();
    }
    let stamp: u128 = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0);
    let tag: String = hash(shown(&path).as_bytes());
    let backup: PB = backups_dir(modkit).join(format!("data-{tag}-flair_layout-{stamp}.json"));
    if let Err(r) = write_atomic(&backup, &old) {
        return r.json();
    }
    if let Err(r) = write_atomic(&path, &text) {
        return r.json();
    }
    let new_ver: String = match read_file(&path) {
        Ok((_, v)) => v,
        Err(r) => return r.json(),
    };
    Json::obj().with("ok", true.into()).with("version", new_ver.as_str().into())
}

pub(crate) fn asset(modkit: &P, name: &str) -> Hr<(&'static str, Vec<u8>)> {
    if !ASSET_NAMES.contains(&name) {
        return Err(Fail::new(404, "no such ui editor asset"));
    }
    let kind: &'static str = if name.ends_with(".otf") { "font/otf" } else { "image/png" };
    let path: PB = assets_dir(modkit).join(name);
    let bytes: Vec<u8> = fs::read(&path).map_err(|e| Fail::new(404, &format!("missing asset {name}: {e}")))?;
    Ok((kind, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-ui-editor-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample_json() -> &'static str {
        r#"{
  "flair": {
    "normal": {
      "follow": true,
      "pieces": {
        "randomness_icon": {"x": -1747, "y": 796, "size": 48},
        "randomness": {"x": -1685, "y": 796, "size": 52}
      }
    },
    "pro": {
      "follow": false,
      "pieces": {}
    },
    "master": {
      "follow": false,
      "pieces": {}
    },
    "pause": {
      "pieces": {
        "play_time": {"x": 960, "y": 920, "size": 52}
      }
    },
    "game_over": {
      "pieces": {}
    },
    "the_end": {
      "pieces": {}
    }
  }
}
"#
    }

    #[test]
    fn feat_ui_editor_loads_saves_with_backup_and_rejects_stale_version() {
        let root: PB = temp_dir("roundtrip");
        let mk: PB = root.join("modkit");
        let data: PB = root.join("data");
        fs::create_dir_all(&mk).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join(FILE), sample_json()).unwrap();

        let loaded: Json = get(&data, &mk);
        assert_eq!(loaded.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(loaded.get("make_assets").and_then(Json::as_str), Some(MAKE_ASSETS));
        let ver: String = loaded.get("version").and_then(Json::as_str).unwrap().to_string();
        let layout: Json = json::parse(&sample_json().replace("-1747", "-1700.25")).unwrap();
        let body: Json = Json::obj().with("layout", layout).with("version", ver.as_str().into());
        let saved: Json = post(&data, &mk, &body);
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        let ver2: String = saved.get("version").and_then(Json::as_str).unwrap().to_string();
        assert_ne!(ver, ver2);
        let disk: String = fs::read_to_string(data.join(FILE)).unwrap();
        assert!(disk.contains("\"x\": -1700.25"));
        let bdir: PB = backups_dir(&mk);
        assert!(fs::read_dir(&bdir).unwrap().count() == 1);

        let stale: Json = post(&data, &mk, &body);
        assert_eq!(stale.get("ok"), Some(&Json::Bool(false)));
        assert!(stale.get("error").and_then(Json::as_str).unwrap().contains("file changed"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn feat_ui_editor_refuses_bad_layouts_and_follow_edge_overflow() {
        let first: Json = json::parse(r#"{"play":{}}"#).unwrap();
        assert!(check(&first).unwrap_err().msg.contains("first form"));

        let bad_follow: Json = json::parse(&sample_json().replace("\"pause\": {", "\"pause\": { \"follow\": true,")).unwrap();
        let err: Refused = check(&bad_follow).unwrap_err();
        assert_eq!(err.screen, "pause");
        assert!(err.msg.contains("has no follow"));

        let over_follow: Json = json::parse(&sample_json().replace("\"y\": 796", "\"y\": 1050")).unwrap();
        let err2: Refused = check(&over_follow).unwrap_err();
        assert_eq!((err2.screen.as_str(), err2.piece.as_str()), ("normal", "randomness_icon"));
        assert!(err2.msg.contains("leaves the screen"));

        let bad_size: Json = json::parse(&sample_json().replace("\"size\": 48", "\"size\": 10")).unwrap();
        let err3: Refused = check(&bad_size).unwrap_err();
        assert_eq!(err3.piece, "randomness_icon");
        assert!(err3.msg.contains("outside"));
    }

    #[test]
    fn feat_ui_editor_assets_enforce_allowlist_and_serve_derived_files() {
        let root: PB = temp_dir("assets");
        let mk: PB = root.join("modkit");
        let adir: PB = assets_dir(&mk);
        fs::create_dir_all(&adir).unwrap();
        fs::write(adir.join("number.otf"), b"OTTO").unwrap();
        fs::write(adir.join("bg-pause.png"), b"\x89PNG").unwrap();
        assert_eq!(asset(&mk, "number.otf").unwrap(), ("font/otf", b"OTTO".to_vec()));
        assert_eq!(asset(&mk, "bg-pause.png").unwrap(), ("image/png", b"\x89PNG".to_vec()));
        assert!(asset(&mk, "../flair_layout.json").is_err());
        assert!(asset(&mk, "other.png").is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
