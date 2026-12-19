use std::path::{Path as P, PathBuf as PB};

use ootrr_core::json::{self, Json};
use ootrr_web::error::{Fail, Hr};

const SOURCE_FILE: &str = "data/enemy-tables-source.json";

fn text(p: &P) -> String {
    p.to_string_lossy().into_owned()
}

pub fn default_target(modkit: &P) -> Hr<PB> {
    let f: PB = modkit.join(SOURCE_FILE);
    let raw: String = std::fs::read_to_string(&f).map_err(|e| Fail::new(409, &format!("{} can't be read ({e}): it names the worktree that holds the enemy tables", text(&f))))?;
    let j: Json = json::parse(&raw).map_err(|_| Fail::new(409, &format!("{} is not JSON", text(&f))))?;
    let w: &str = j.get("worktree").and_then(Json::as_str).ok_or_else(|| Fail::new(409, &format!("{} has no \"worktree\"", text(&f))))?;
    let ok: bool = w.split('/').count() == 2 && !w.contains("..") && w.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c));
    if !ok {
        return Err(Fail::new(409, &format!("{}: \"worktree\" must be <repo>/<name>", text(&f))));
    }
    let root: &P = modkit.parent().ok_or_else(|| Fail::new(409, "the modkit folder has no parent"))?;
    if w.starts_with("repos/") {
        Ok(root.join(w))
    } else {
        Ok(root.join("wt").join(w))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn folder(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-export-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_default_target_is_the_worktree_the_source_file_names() {
        let d: PB = folder("default");
        let mk: PB = d.join("modkit");
        fs::create_dir_all(mk.join("data")).unwrap();
        assert!(default_target(&mk).is_err());
        fs::write(mk.join(SOURCE_FILE), "{\"worktree\": \"ootrr/em\"}").unwrap();
        assert_eq!(default_target(&mk).unwrap(), d.join("wt").join("ootrr/em"));
        for bad in ["../x", "a/b/c", "a", "a/.."] {
            fs::write(mk.join(SOURCE_FILE), format!("{{\"worktree\": \"{bad}\"}}")).unwrap();
            assert!(default_target(&mk).is_err(), "{bad}");
        }
    }
}
