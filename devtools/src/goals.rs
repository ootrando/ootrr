use std::path::{Path as P, PathBuf as PB};
use std::process::{Command as Cmd, Output, Stdio};

use ootrr_core::json::{self, Json};

const SETTING: &str = "data/enemy-tables-source.json";
const REPO: &str = "repos/ootrr";
const PLACEMENTS: &str = "enemy_placements.json";
const KINDS: &str = "enemy_kinds.json";
const GATES: &str = "gates.json";
const EXTRA_HAZARDS: &str = "extra_hazards.json";

#[derive(Default)]
pub struct Tables {
    pub source: String,
    pub from_ref: bool,
    pub placements: Option<Json>,
    pub kinds: Option<Json>,
    pub gates: Option<Json>,
    pub hazards: Option<Json>,
    pub why: Option<String>,
}

fn every_row_has(doc: Option<&Json>, field: &str) -> bool {
    match doc {
        Some(Json::Arr(rows)) => !rows.is_empty() && rows.iter().all(|r| r.get(field).is_some()),
        Some(Json::Obj(rows)) => !rows.is_empty() && rows.iter().all(|(_, r)| r.get(field).is_some()),
        _ => false,
    }
}

impl Tables {
    pub fn folder(dir: &P) -> Tables {
        let read = |n: &str| -> Option<Json> { crate::tables::read_json_file(&dir.join(n)) };
        Tables { source: crate::gs::shown(dir), from_ref: false, placements: read(PLACEMENTS), kinds: read(KINDS), gates: read(GATES), hazards: read(EXTRA_HAZARDS), why: None }
    }

    pub fn has_placements_goal(&self) -> bool {
        match self.placements.as_ref() {
            Some(Json::Arr(rows)) => {
                let mut saw: bool = false;
                for r in rows {
                    if r.get("source").and_then(Json::as_str) == Some("extra") {
                        continue;
                    }
                    saw = true;
                    if r.get("spot_geometry_status").is_none() {
                        return false;
                    }
                }
                saw
            }
            _ => false,
        }
    }

    pub fn has_kinds_goal(&self) -> bool {
        ["can_be_randomly_placed", "can_be_hand_placed"].iter().all(|f| every_row_has(self.kinds.as_ref(), f)) && every_row_has(self.placements.as_ref(), "scope")
    }

    pub fn has_gates_goal(&self) -> bool {
        every_row_has(self.gates.as_ref(), "can_be_swapped")
    }

    pub fn no_goal(&self) -> Json {
        let from: &str = if self.source.is_empty() { "the game files alone" } else { &self.source };
        let text: String = match &self.why {
            Some(w) => format!("no goal data in {from}: {w}"),
            None => format!("no goal data in {from}"),
        };
        Json::obj().with("no_data", text.as_str().into())
    }
}

pub fn named_ref(modkit: &P) -> Option<String> {
    let doc: Json = crate::tables::read_json_file(&modkit.join(SETTING))?;
    doc.get("goals").and_then(Json::as_str).map(str::to_string)
}

fn is_ref(r: &str) -> bool {
    r.starts_with(|c: char| c.is_ascii_alphanumeric()) && !r.contains("..") && r.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
}

fn git(repo: &P, args: &[&str]) -> Result<String, String> {
    let mut c: Cmd = Cmd::new("git");
    c.arg("-C").arg(repo).args(args).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        c.creation_flags(0x0800_0000);
    }
    let o: Output = c.output().map_err(|e| format!("git can't be started ({e})"))?;
    if !o.status.success() {
        let said: String = String::from_utf8_lossy(&o.stderr).trim().to_string();
        return Err(said.lines().next().unwrap_or("git failed").to_string());
    }
    String::from_utf8(o.stdout).map_err(|_| "git's answer is not UTF-8".to_string())
}

fn at_commit(repo: &P, commit: &str, name: &str) -> Result<Json, String> {
    let text: String = git(repo, &["show", &format!("{commit}:data/{name}")])?;
    json::parse(&text).map_err(|_| format!("data/{name} is not JSON"))
}

fn read_ref(repo: &P, r: &str) -> Result<Tables, String> {
    if !is_ref(r) {
        return Err(format!("\"goals\" in {SETTING} is not a git ref"));
    }
    let head: String = git(repo, &["log", "-1", "--format=%H %cs", r, "--"])?;
    let (commit, date): (&str, &str) = head.trim().split_once(' ').ok_or("git named no commit")?;
    Ok(Tables {
        source: format!("{r} {}, {date}", commit.get(..8).unwrap_or(commit)),
        from_ref: true,
        placements: Some(at_commit(repo, commit, PLACEMENTS)?),
        kinds: Some(at_commit(repo, commit, KINDS)?),
        gates: Some(at_commit(repo, commit, GATES)?),
        hazards: at_commit(repo, commit, EXTRA_HAZARDS).ok(),
        why: None,
    })
}

pub fn at_ref(modkit: &P, r: &str) -> Tables {
    let repo: PB = modkit.parent().unwrap_or(modkit).join(REPO);
    read_ref(&repo, r).unwrap_or_else(|why| Tables { source: r.to_string(), from_ref: true, why: Some(why), ..Tables::default() })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn folder(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-goals-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("modkit/data")).unwrap();
        fs::create_dir_all(d.join("repos/ootrr/data")).unwrap();
        d
    }

    fn write(repo: &P, reason: &str) {
        fs::write(repo.join("data").join(PLACEMENTS), format!("[{{\"scope\":\"enemy\",\"spot_geometry_status\":\"{reason}\"}}]")).unwrap();
        fs::write(repo.join("data").join(KINDS), "{\"Enemy_Keese\":{\"can_be_randomly_placed\":true,\"can_be_hand_placed\":true}}").unwrap();
        fs::write(repo.join("data").join(GATES), "{\"a/b\":{\"can_be_swapped\":true}}").unwrap();
    }

    fn geometry(t: &Tables) -> &str {
        t.placements.as_ref().and_then(Json::as_arr).and_then(|a| a.first()).and_then(|r| r.get("spot_geometry_status")).and_then(Json::as_str).unwrap()
    }

    #[test]
    fn a_ref_is_read_from_its_commit_and_never_from_the_checkout() {
        let d: PB = folder("ref");
        let (mk, repo): (PB, PB) = (d.join("modkit"), d.join("repos/ootrr"));
        write(&repo, "verified");
        git(&repo, &["init", "-q", "-b", "nightly"]).unwrap();
        git(&repo, &["add", "."]).unwrap();
        git(&repo, &["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "-q", "-m", "t"]).unwrap();
        write(&repo, "needs_fix");
        let commit: String = git(&repo, &["rev-parse", "HEAD"]).unwrap();

        let t: Tables = at_ref(&mk, "nightly");
        assert_eq!(t.why, None);
        assert!(t.source.starts_with(&format!("nightly {}, 20", &commit[..8])), "{}", t.source);
        assert_eq!(geometry(&t), "verified");
        assert!(t.has_placements_goal() && t.has_kinds_goal() && t.has_gates_goal());
        assert_eq!(geometry(&Tables::folder(&repo.join("data"))), "needs_fix");

        for bad in ["nowhere", "--output=x", "a..b", ""] {
            let t: Tables = at_ref(&mk, bad);
            assert!(t.placements.is_none() && t.why.is_some(), "{bad}");
            assert!(t.no_goal().get("no_data").and_then(Json::as_str).unwrap().starts_with(&format!("no goal data in {}: ", if bad.is_empty() { "the game files alone" } else { bad })), "{bad}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_ref_is_the_goals_key_of_the_setting() {
        let d: PB = folder("key");
        let mk: PB = d.join("modkit");
        assert_eq!(named_ref(&mk), None);
        fs::write(mk.join(SETTING), "{\"worktree\": \"repos/ootrr\"}").unwrap();
        assert_eq!(named_ref(&mk), None);
        fs::write(mk.join(SETTING), "{\"worktree\": \"repos/ootrr\", \"goals\": \"origin/nightly\"}").unwrap();
        assert_eq!(named_ref(&mk).as_deref(), Some("origin/nightly"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn one_row_without_its_goal_field_is_no_goal_data() {
        let row = |f: &str| Json::obj().with("scope", "enemy".into()).with(f, true.into());
        let some: Tables = Tables { source: "x".into(), placements: Some(Json::Arr(vec![row("spot_geometry_status"), row("other")])), kinds: Some(Json::obj()), ..Tables::default() };
        assert!(!some.has_placements_goal() && !some.has_kinds_goal() && !some.has_gates_goal());
        assert_eq!(some.no_goal().get("no_data").and_then(Json::as_str), Some("no goal data in x"));
        let all: Tables = Tables { placements: Some(Json::Arr(vec![row("spot_geometry_status")])), ..Tables::default() };
        assert!(all.has_placements_goal());
    }
}
