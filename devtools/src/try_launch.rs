#[cfg(test)]
use std::collections::BTreeSet as BS;
use std::fs;
use std::path::{Path as P, PathBuf as PB};
use std::process::{Command as Cmd, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use ootrr_core::json::{self as jn, Json};

pub fn clean_path(p: &P) -> PB {
    let s: String = p.to_string_lossy().to_string();
    if s.is_empty() {
        return PB::from(".");
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PB::from(rest),
        None => p.to_path_buf(),
    }
}

pub fn find_workspace(start: &P) -> Option<PB> {
    let abs: PB = if start.is_relative() {
        std::env::current_dir().map(|c| c.join(start)).unwrap_or_else(|_| start.to_path_buf())
    } else {
        start.to_path_buf()
    };
    let base: PB = clean_path(&abs);
    let mut cur: Option<&P> = Some(base.as_path());
    while let Some(d) = cur {
        if d.join("modkit").join("tools").join("game").join("spinup.py").is_file() {
            return Some(clean_path(d));
        }
        cur = d.parent();
    }
    None
}

pub fn run_cmd(prog: &str, args: &[&str], cwd: &P) -> Result<Output, String> {
    let dir: PB = clean_path(cwd);
    let mut cmd: Cmd = Cmd::new(prog);
    cmd.args(args).current_dir(&dir).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.output().map_err(|e| format!("could not run {prog}: {e}"))
}

pub fn summarize_err(stderr: &str, stdout: &str) -> String {
    let src: &str = if !stderr.trim().is_empty() { stderr } else { stdout };
    let line: Option<&str> = src.lines().map(str::trim).rev().find(|l| !l.is_empty());
    match line {
        Some(s) => s.to_string(),
        None => "unknown error".to_string(),
    }
}

pub fn prune_old_saves(work: &P, keep: usize) {
    let Ok(rd) = fs::read_dir(work) else {
        return;
    };
    let mut dirs: Vec<(SystemTime, String, PB)> = Vec::new();
    for entry in rd.flatten() {
        let p: PB = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name: String = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("save-") {
            continue;
        }
        let mt: SystemTime = entry.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
        dirs.push((mt, name, p));
    }
    dirs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, p) in dirs.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(&p);
    }
}

pub fn recipe_json(name: &str, note: &str, measured: &str, map: &str, age: &str, pos: [f64; 3], yaw: f64) -> String {
    let r = |v: f64| -> f64 {
        let q: f64 = (v * 1000.0).round() / 1000.0;
        if q == 0.0 { 0.0 } else { q }
    };
    let worn: &str = if age == "adult" {
        ",\n  \"worn\": {\"weapon\": \"Weapon_Sword_Master\"}"
    } else {
        ""
    };
    format!(
        "{{\n  \"recipe_version\": 1,\n  \"name\": \"{name}\",\n  \"note\": \"{note}\",\n  \"base\": \"arsenal\",\n  \"forget_keys\": \"all\",\n  \"age\": \"{age}\",\n  \"map\": \"{map}\",\n  \"pos\": [{}, {}, {}],\n  \"yaw\": {},\n  \"measured\": \"{measured}\",\n  \"hearts\": 20,\n  \"max_hearts\": 20,\n  \"rupees\": 99{worn}\n}}\n",
        r(pos[0]),
        r(pos[1]),
        r(pos[2]),
        r(yaw)
    )
}

pub fn bake_save(
    workspace: &P,
    work: &P,
    name: &str,
    note: &str,
    measured: &str,
    map: &str,
    age: &str,
    pos: [f64; 3],
    yaw: f64,
    keep: usize,
) -> Result<PB, String> {
    fs::create_dir_all(work).map_err(|e| format!("create work dir: {e}"))?;
    let stamp: u128 = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let recipe_path: PB = work.join("recipe.json");
    let save_dir: PB = work.join(format!("save-{stamp}"));
    fs::write(&recipe_path, recipe_json(name, note, measured, map, age, pos, yaw)).map_err(|e| format!("write recipe: {e}"))?;
    let maker: PB = workspace.join("modkit").join(".claude").join("skills").join("save-maker").join("save_maker.py");
    let maker_s: String = maker.to_string_lossy().to_string();
    let recipe_s: String = recipe_path.to_string_lossy().to_string();
    let save_s: String = save_dir.to_string_lossy().to_string();
    let mk_out: Output = run_cmd("python", &["-I", &maker_s, "make", &recipe_s, "--out", &save_s], workspace)?;
    if !mk_out.status.success() {
        let err: String = String::from_utf8_lossy(&mk_out.stderr).to_string();
        let out: String = String::from_utf8_lossy(&mk_out.stdout).to_string();
        return Err(format!("save_maker failed: {}", summarize_err(&err, &out)));
    }
    prune_old_saves(work, keep);
    Ok(save_dir)
}

pub fn check_no_live_game(workspace: &P) -> Result<(), String> {
    let spinup: PB = workspace.join("modkit").join("tools").join("game").join("spinup.py");
    let spinup_s: String = spinup.to_string_lossy().to_string();
    let live_out: Output = run_cmd("python", &["-I", &spinup_s, "--v4-live"], workspace)?;
    if live_out.status.success()
        && let Ok(j) = jn::parse(&String::from_utf8_lossy(&live_out.stdout))
        && j.get("live").and_then(Json::as_arr).is_some_and(|a| !a.is_empty())
    {
        return Err("A Longshot game is already running: close it first, then press Try in game again.".to_string());
    }
    Ok(())
}

#[cfg(test)]
fn manifest_matches_live(manifest_path: &P, live_pids: &BS<i64>) -> bool {
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return false;
    };
    let Ok(doc) = jn::parse(&raw) else {
        return false;
    };
    if doc.get("process_exited").and_then(Json::as_bool) == Some(true) {
        return false;
    }
    if doc.get("state").and_then(Json::as_str) == Some("finished") {
        return false;
    }
    let pid_match: bool = doc.get("pid").and_then(Json::as_i64).is_some_and(|p| live_pids.contains(&p));
    let owner_match: bool = doc
        .get("owner")
        .and_then(|o| o.get("pid"))
        .and_then(Json::as_i64)
        .is_some_and(|p| live_pids.contains(&p));
    pid_match || owner_match
}

#[cfg(test)]
pub fn match_live_run(v4_live: &Json, work: &P, name: &str) -> Option<PB> {
    let live_pids: BS<i64> = v4_live
        .get("live")
        .and_then(Json::as_arr)
        .map(|arr| arr.iter().filter_map(Json::as_i64).collect())
        .unwrap_or_default();
    if live_pids.is_empty() {
        return None;
    }
    let work_leaf: String = work
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let name_low: String = name.to_ascii_lowercase();
    if let Some(runs) = v4_live.get("runs").and_then(Json::as_arr) {
        for item in runs {
            let has_pids: bool = item.get("pids").and_then(Json::as_arr).is_some_and(|a| !a.is_empty());
            if !has_pids {
                continue;
            }
            let rname: String = item.get("name").and_then(Json::as_str).unwrap_or("").to_ascii_lowercase();
            let rtest: &str = item.get("test").and_then(Json::as_str).unwrap_or("");
            let rtest_low: String = rtest.to_ascii_lowercase();
            let hit: bool = rname == name_low
                || (!work_leaf.is_empty() && rtest_low.contains(&work_leaf))
                || (!name_low.is_empty() && rtest_low.contains(&name_low));
            if hit && !rtest.is_empty() {
                return Some(clean_path(P::new(rtest)));
            }
        }
    }
    let runs_dir: PB = work.join("runs");
    let Ok(rd) = fs::read_dir(&runs_dir) else {
        return None;
    };
    let mut found: Vec<(SystemTime, String, PB)> = Vec::new();
    for entry in rd.flatten() {
        let dir: PB = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest: PB = dir.join("manifest.json");
        if !manifest.is_file() || !manifest_matches_live(&manifest, &live_pids) {
            continue;
        }
        let mt: SystemTime = manifest.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
        let dname: String = entry.file_name().to_string_lossy().to_string();
        found.push((mt, dname, clean_path(&dir)));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    found.into_iter().next().map(|(_, _, p)| p)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchedRun {
    pub pid: Option<u32>,
    pub run_dir: Option<PB>,
}

pub fn manifest_pid(run_dir: &P) -> Option<u32> {
    let raw: String = fs::read_to_string(run_dir.join("manifest.json")).ok()?;
    let doc: Json = jn::parse(&raw).ok()?;
    if doc.get("process_exited").and_then(Json::as_bool) == Some(true) {
        return None;
    }
    if doc.get("state").and_then(Json::as_str) == Some("finished") {
        return None;
    }
    let pid: i64 = doc.get("pid").and_then(Json::as_i64)?;
    u32::try_from(pid).ok()
}

pub fn parse_launched_run(stdout: &str, work: &P) -> LaunchedRun {
    let from_json = |text: &str| -> Option<LaunchedRun> {
        let doc: Json = jn::parse(text).ok()?;
        let pid: Option<u32> = doc.get("pid").and_then(Json::as_i64).and_then(|v| u32::try_from(v).ok());
        let run_dir: Option<PB> = doc.get("run").and_then(Json::as_str).filter(|s| !s.is_empty()).map(|s| clean_path(P::new(s)));
        if pid.is_some() || run_dir.is_some() {
            Some(LaunchedRun { pid, run_dir })
        } else {
            None
        }
    };
    if let Some(hit) = from_json(stdout.trim()) {
        if hit.pid.is_some() {
            return hit;
        }
    }
    for line in stdout.lines().rev() {
        let trimmed: &str = line.trim();
        if trimmed.starts_with('{')
            && let Some(hit) = from_json(trimmed)
            && hit.pid.is_some()
        {
            return hit;
        }
    }
    let runs_dir: PB = work.join("runs");
    let Ok(rd) = fs::read_dir(&runs_dir) else {
        return LaunchedRun::default();
    };
    let mut found: Vec<(SystemTime, String, PB, u32)> = Vec::new();
    for entry in rd.flatten() {
        let dir: PB = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(pid) = manifest_pid(&dir) else {
            continue;
        };
        let mt: SystemTime = dir.join("manifest.json").metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
        let dname: String = entry.file_name().to_string_lossy().to_string();
        found.push((mt, dname, clean_path(&dir), pid));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    match found.into_iter().next() {
        Some((_, _, dir, pid)) => LaunchedRun { pid: Some(pid), run_dir: Some(dir) },
        None => LaunchedRun::default(),
    }
}

pub fn launch_v4_play(workspace: &P, work: &P, name: &str, save_dir: &P, mod_dir: &P, task: &str) -> Result<LaunchedRun, String> {
    let spinup: PB = workspace.join("modkit").join("tools").join("game").join("spinup.py");
    let spinup_s: String = spinup.to_string_lossy().to_string();
    let save_s: String = save_dir.to_string_lossy().to_string();
    let mod_s: String = mod_dir.to_string_lossy().to_string();
    let work_s: String = work.to_string_lossy().to_string();
    let plan_out: Output = run_cmd(
        "python",
        &[
            "-I",
            &spinup_s,
            "--name",
            name,
            "--alt-v4",
            "--save",
            &save_s,
            "--mod",
            &mod_s,
            "--task",
            task,
            "--test-dir",
            &work_s,
            "--v4-profile",
            "play",
            "--v4-set",
            "system/graphics:fullscreen=false",
            "--v4-set",
            "system/graphics:output_res=1920x1080",
            "--print-v4-launch",
        ],
        workspace,
    )?;
    if !plan_out.status.success() {
        let err: String = String::from_utf8_lossy(&plan_out.stderr).to_string();
        let out: String = String::from_utf8_lossy(&plan_out.stdout).to_string();
        return Err(format!("spinup plan failed: {}", summarize_err(&err, &out)));
    }
    let plan: Json = jn::parse(&String::from_utf8_lossy(&plan_out.stdout)).map_err(|e| format!("parse launch plan: {e}"))?;
    let argv: Vec<String> = plan
        .get("argv")
        .and_then(Json::as_arr)
        .ok_or_else(|| "launch plan missing argv".to_string())?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let Some((prog, rest)) = argv.split_first() else {
        return Err("launch plan argv is empty".to_string());
    };
    let mut cmd: Cmd = Cmd::new(prog);
    cmd.args(rest).current_dir(work).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if let Some(Json::Obj(entries)) = plan.get("env") {
        for (k, v) in entries {
            if let Some(s) = v.as_str() {
                cmd.env(k, s);
            }
        }
    }
    let out: Output = cmd.output().map_err(|e| format!("launch Longshot failed: {e}"))?;
    let stdout: String = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr: String = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return Err(format!("launch Longshot failed: {}", summarize_err(&stderr, &stdout)));
    }
    Ok(parse_launched_run(&stdout, work))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_clean_path_strips_verbatim_prefix_and_handles_empty() {
        assert_eq!(clean_path(P::new(r"\\?\work\sample")), PB::from(r"work\sample"));
        assert_eq!(clean_path(P::new(r"work\sample")), PB::from(r"work\sample"));
        assert_eq!(clean_path(P::new("")), PB::from("."));
    }

    #[test]
    fn feat_summarize_err_picks_last_non_empty_line() {
        let tb: &str = "Traceback:\n  line 1\nRuntimeError: boom\n\n";
        assert_eq!(summarize_err(tb, "ignored"), "RuntimeError: boom");
        assert_eq!(summarize_err("  \n", "first\nsecond\n"), "second");
        assert_eq!(summarize_err("", ""), "unknown error");
    }

    #[test]
    fn feat_recipe_json_formats_child_and_adult_and_normalizes_neg_zero() {
        let child: String = recipe_json("hazard-try", "note", "measured", "HyruleField_Child", "child", [-0.0001, 10.25, 3.0], 90.0);
        let cj: Json = jn::parse(&child).unwrap();
        assert_eq!(cj.get("name").and_then(Json::as_str), Some("hazard-try"));
        assert_eq!(cj.get("age").and_then(Json::as_str), Some("child"));
        assert_eq!(cj.get("pos").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_f64), Some(0.0));
        assert!(cj.get("worn").is_none());

        let adult: String = recipe_json("gate-try", "note", "measured", "SpiritTemple", "adult", [1.0, 2.0, 3.0], 180.0);
        let aj: Json = jn::parse(&adult).unwrap();
        assert_eq!(aj.get("age").and_then(Json::as_str), Some("adult"));
        assert_eq!(aj.get("worn").and_then(|w| w.get("weapon")).and_then(Json::as_str), Some("Weapon_Sword_Master"));
    }

    #[test]
    fn feat_prune_old_saves_keeps_requested_count_and_preserves_other_dirs() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-try-launch-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("load")).unwrap();
        for n in 1..=5 {
            fs::create_dir_all(root.join(format!("save-000{n}"))).unwrap();
        }
        prune_old_saves(&root, 2);
        assert!(root.join("load").is_dir());
        let kept: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|s| s.starts_with("save-"))
            .collect();
        assert_eq!(kept.len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn feat_find_workspace_walks_up_to_spinup_script() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-try-launch-ws-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let spin: PB = root.join("modkit").join("tools").join("game").join("spinup.py");
        fs::create_dir_all(spin.parent().unwrap()).unwrap();
        fs::write(&spin, "# stub\n").unwrap();
        let nested: PB = root.join("wt").join("ootrr").join("branch");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_workspace(&nested), Some(clean_path(&root)));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn feat_match_live_run_matches_spinup_runs_and_manifest_pids() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-try-launch-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let work: PB = root.join("devtools-hazard-try");
        let run_old: PB = work.join("runs").join("run-old");
        let run_live: PB = work.join("runs").join("run-live");
        fs::create_dir_all(&run_old).unwrap();
        fs::create_dir_all(&run_live).unwrap();
        fs::write(run_old.join("manifest.json"), r#"{"pid":1001,"state":"finished","process_exited":true}"#).unwrap();
        fs::write(run_live.join("manifest.json"), r#"{"pid":2002,"state":"running","process_exited":false}"#).unwrap();

        let empty: Json = jn::parse(r#"{"live":[],"runs":[],"other":[]}"#).unwrap();
        assert_eq!(match_live_run(&empty, &work, "hazard-try"), None);

        let via_runs: Json = jn::parse(r#"{"live":[3003],"runs":[{"name":"hazard-try","test":"tmp/devtools-hazard-try","pids":[3003]}],"other":[]}"#).unwrap();
        assert_eq!(match_live_run(&via_runs, &work, "hazard-try"), Some(PB::from("tmp/devtools-hazard-try")));

        let via_manifest: Json = jn::parse(r#"{"live":[2002],"runs":[],"other":[2002]}"#).unwrap();
        assert_eq!(match_live_run(&via_manifest, &work, "hazard-try"), Some(clean_path(&run_live)));

        let finished_only: Json = jn::parse(r#"{"live":[1001],"runs":[],"other":[1001]}"#).unwrap();
        assert_eq!(match_live_run(&finished_only, &work, "hazard-try"), None);

        let unrelated: Json = jn::parse(r#"{"live":[9999],"runs":[],"other":[9999]}"#).unwrap();
        assert_eq!(match_live_run(&unrelated, &work, "hazard-try"), None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn feat_parse_launched_run_reads_stdout_json_and_manifest_fallback() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-try-launch-parse-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let run_dir: PB = root.join("runs").join("run-abc");
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(run_dir.join("manifest.json"), r#"{"pid":49732,"state":"running","process_exited":false}"#).unwrap();

        let from_stdout: LaunchedRun = parse_launched_run("booting...\n{\"pid\":12345,\"run\":\"tmp/run-1\"}\n", &root);
        assert_eq!(from_stdout.pid, Some(12345));
        assert_eq!(from_stdout.run_dir, Some(PB::from("tmp/run-1")));

        let from_manifest: LaunchedRun = parse_launched_run("", &root);
        assert_eq!(from_manifest.pid, Some(49732));
        assert_eq!(from_manifest.run_dir, Some(clean_path(&run_dir)));
        assert_eq!(manifest_pid(&run_dir), Some(49732));

        fs::write(run_dir.join("manifest.json"), r#"{"pid":49732,"state":"finished","process_exited":true}"#).unwrap();
        assert_eq!(manifest_pid(&run_dir), None);

        let _ = fs::remove_dir_all(&root);
    }
}
