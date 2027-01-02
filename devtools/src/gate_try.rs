use std::collections::HashMap as Map;
use std::fs;
use std::io::Read;
use std::path::{Path as P, PathBuf as PB};
use std::process::{Child, Command as Cmd, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard as MG, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ootrr_core::TITLE_ID;
use ootrr_core::custom_enemies as ce;
use ootrr_core::difficulty::gates::LEEVER_GIANT;
use ootrr_core::enemy_rando::data as ed;
use ootrr_core::enemy_souls::Mode as SoulsMode;
use ootrr_core::gates::build::{Gate, build, stage_in};
use ootrr_core::json::{self as jn, Json};
use ootrr_core::modpack::Pack;
use ootrr_core::romfs::Romfs;
use ootrr_core::rsizetable::{self, Rst};
use ootrr_core::staging::{self, Out};

const MOD_NAME: &str = "gate-try";
const LAUNCH_WAIT: Duration = Duration::from_secs(15);
static TRY_SEQ: AtomicU64 = AtomicU64::new(1);

struct BusyGuard {
    kept: Arc<Mutex<Kept>>,
    armed: bool,
}

impl BusyGuard {
    fn new(kept: Arc<Mutex<Kept>>) -> BusyGuard {
        BusyGuard { kept, armed: true }
    }

    fn finish(mut self, state: &'static str, text: String) {
        self.armed = false;
        let mut g: MG<'_, Kept> = lock(&self.kept);
        g.state = state;
        g.text = text;
        g.busy = false;
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if self.armed {
            let mut g: MG<'_, Kept> = lock(&self.kept);
            g.state = "failed";
            g.text = "Try in game failed unexpectedly.".to_string();
            g.busy = false;
        }
    }
}

#[derive(Clone)]
struct Kept {
    state: &'static str,
    text: String,
    busy: bool,
}

#[derive(Clone)]
pub struct GateTry {
    kept: Arc<Mutex<Kept>>,
}

pub struct ReqSpec {
    pub romfs: PB,
    pub data_dir: PB,
    pub workspace: PB,
    pub map: String,
    pub age: String,
    pub pos: [f64; 3],
    pub yaw: f64,
    pub gate_id: Option<String>,
}

fn lock<T>(m: &Mutex<T>) -> MG<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl GateTry {
    pub fn new() -> GateTry {
        GateTry { kept: Arc::new(Mutex::new(Kept { state: "idle", text: String::new(), busy: false })) }
    }

    pub fn status(&self) -> Json {
        let g: MG<'_, Kept> = lock(&self.kept);
        Json::obj()
            .with("state", Json::Str(g.state.to_string()))
            .with("text", Json::Str(g.text.clone()))
            .with("busy", Json::Bool(g.busy))
    }

    pub fn start(&self, req: ReqSpec) -> Result<Json, String> {
        {
            let mut g: MG<'_, Kept> = lock(&self.kept);
            if g.busy {
                return Err("Try in game is already building or launching.".to_string());
            }
            g.state = "busy";
            g.text = "Building gate mod...".to_string();
            g.busy = true;
        }
        let shared: Arc<Mutex<Kept>> = Arc::clone(&self.kept);
        thread::spawn(move || {
            let guard: BusyGuard = BusyGuard::new(Arc::clone(&shared));
            let set = |msg: &str| {
                let mut g: MG<'_, Kept> = lock(&shared);
                g.state = "busy";
                g.text = msg.to_string();
                g.busy = true;
            };
            match run_try(&req, &set) {
                Ok(msg) => guard.finish("open", msg),
                Err(err) => guard.finish("failed", err),
            }
        });
        Ok(self.status())
    }
}

fn clean_path(p: &P) -> PB {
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

pub fn map_for_age(map: &str, age: &str) -> String {
    if let Some(stem) = map.strip_suffix("_Child") {
        if age == "adult" {
            return format!("{stem}_Adult");
        }
    } else if let Some(stem) = map.strip_suffix("_Adult") {
        if age == "child" {
            return format!("{stem}_Child");
        }
    }
    map.to_string()
}

pub fn select_gates(all: &[Gate], map: &str, gate_id: Option<&str>) -> Vec<Gate> {
    all.iter()
        .filter(|g| g.map == map && (!g.held || gate_id == Some(g.key.as_str())))
        .cloned()
        .collect()
}

pub fn check_requested_gate(all: &[Gate], map: &str, gate_id: Option<&str>) -> Result<(), String> {
    let Some(gid) = gate_id else {
        return Ok(());
    };
    if !gid.starts_with("extra/gate_") {
        return Ok(());
    }
    if all.iter().any(|g| g.key == gid && g.map == map) {
        return Ok(());
    }
    if let Some(other) = all.iter().find(|g| g.key == gid) {
        let hint: &str = if map.ends_with("_Adult") {
            " (switch age or copy to adult first)"
        } else if map.ends_with("_Child") {
            " (switch age or copy to child first)"
        } else {
            ""
        };
        return Err(format!("Gate {gid} is on {}, not {map}{hint}", other.map));
    }
    Err(format!("Gate {gid} was not found on {map}"))
}

pub fn summarize_err(stderr: &str, stdout: &str) -> String {
    let src: &str = if !stderr.trim().is_empty() { stderr } else { stdout };
    let line: Option<&str> = src.lines().map(str::trim).rev().find(|l| !l.is_empty());
    match line {
        Some(s) => s.to_string(),
        None => "unknown error".to_string(),
    }
}

pub fn prune_old_dirs(work: &P, prefix: &str, keep: usize) {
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
        if !name.starts_with(prefix) {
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

pub fn prune_old_saves(work: &P, keep: usize) {
    prune_old_dirs(work, "save-", keep);
}

pub fn parse_live_game(ok: bool, stdout: &str, stderr: &str) -> Result<(), String> {
    if !ok {
        return Err(format!("could not check running Longshot games: {}", summarize_err(stderr, stdout)));
    }
    let j: Json = jn::parse(stdout).map_err(|e| format!("could not parse running Longshot check: {e}"))?;
    let Some(live) = j.get("live").and_then(Json::as_arr) else {
        return Err("running Longshot check missing live list".to_string());
    };
    if !live.is_empty() {
        return Err("A Longshot game is already running: close it first, then press Try in game again.".to_string());
    }
    Ok(())
}

fn check_no_live_game(spinup_s: &str, workspace: &P) -> Result<(), String> {
    let live_out: Output = run_cmd("python", &["-I", spinup_s, "--v4-live"], workspace)?;
    let stdout: String = String::from_utf8_lossy(&live_out.stdout).into_owned();
    let stderr: String = String::from_utf8_lossy(&live_out.stderr).into_owned();
    parse_live_game(live_out.status.success(), &stdout, &stderr)
}

pub fn wait_launch_child(mut child: Child, timeout: Duration) -> Result<(), String> {
    let start: Instant = Instant::now();
    loop {
        match child.try_wait().map_err(|e| format!("wait for Longshot launch failed: {e}"))? {
            Some(status) => {
                if status.success() {
                    return Ok(());
                }
                let mut stdout: String = String::new();
                let mut stderr: String = String::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = out.read_to_string(&mut stdout);
                }
                if let Some(mut err) = child.stderr.take() {
                    let _ = err.read_to_string(&mut stderr);
                }
                return Err(format!("launch Longshot failed: {}", summarize_err(&stderr, &stdout)));
            }
            None if start.elapsed() >= timeout => return Ok(()),
            None => thread::sleep(Duration::from_millis(50)),
        }
    }
}

pub fn recipe_json(map: &str, age: &str, pos: [f64; 3], yaw: f64) -> String {
    let r = |v: f64| -> f64 { (v * 1000.0).round() / 1000.0 };
    let worn: &str = if age == "adult" {
        ",\n  \"worn\": {\"weapon\": \"Weapon_Sword_Master\"}"
    } else {
        ""
    };
    format!(
        "{{\n  \"recipe_version\": 1,\n  \"name\": \"gate-try\",\n  \"note\": \"DevTools Try in game save on {map} ({age}).\",\n  \"base\": \"arsenal\",\n  \"forget_keys\": \"all\",\n  \"age\": \"{age}\",\n  \"map\": \"{map}\",\n  \"pos\": [{}, {}, {}],\n  \"yaw\": {},\n  \"measured\": \"DevTools Try in game ({map})\",\n  \"hearts\": 20,\n  \"max_hearts\": 20,\n  \"rupees\": 99{worn}\n}}\n",
        r(pos[0]),
        r(pos[1]),
        r(pos[2]),
        r(yaw)
    )
}

fn mod_toml_text() -> &'static str {
    "id = \"local/gate-try\"\nname = \"gate-try\"\nversion = \"0.9.0\"\ndescription = \"DevTools Try in game temporary gate build.\"\norder = \"last\"\n"
}

fn run_cmd(prog: &str, args: &[&str], cwd: &P) -> Result<Output, String> {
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

fn build_gate_mod(req: &ReqSpec, map: &str, load_dir: &P) -> Result<(PB, usize), String> {
    let data_root: PB = if req.data_dir.join("gates.json").is_file() { req.data_dir.clone() } else { req.data_dir.join("data") };
    let kinds: String = fs::read_to_string(data_root.join("enemy_kinds.json")).map_err(|e| format!("read enemy_kinds.json: {e}"))?;
    let places: String = fs::read_to_string(data_root.join("enemy_placements.json")).map_err(|e| format!("read enemy_placements.json: {e}"))?;
    let gates: String = fs::read_to_string(data_root.join("gates.json")).map_err(|e| format!("read gates.json: {e}"))?;
    let d: ed::Data = ed::Data::parse(&kinds, &places, &gates).map_err(|e| format!("parse data: {e}"))?;
    let all: Vec<Gate> = build(&d).map_err(|e| format!("build gates: {e}"))?;
    check_requested_gate(&all, map, req.gate_id.as_deref())?;
    let picked: Vec<Gate> = select_gates(&all, map, req.gate_id.as_deref());
    let mod_dir: PB = load_dir.join(TITLE_ID).join(MOD_NAME);
    if mod_dir.exists() {
        fs::remove_dir_all(&mod_dir).map_err(|e| format!("clear previous mod dir: {e}"))?;
    }
    let mut rf: Romfs = Romfs::open(&req.romfs).map_err(|e| format!("open romfs: {e}"))?;
    let none = |_p: &str| -> Option<Vec<u8>> { None };
    let (outs, _): (Vec<Out>, _) = stage_in(&mut rf, &none, &d, &picked, &Map::new(), SoulsMode::Off).map_err(|e| format!("stage gates: {e}"))?;
    let giant: bool = picked.iter().any(|g| g.new_kind == LEEVER_GIANT || g.spot_kinds.iter().any(|k| k == LEEVER_GIANT));
    let custom: ce::Placed = ce::scan_placed(&mut rf, &outs, giant, false).map_err(|e| format!("scan custom enemies: {e}"))?;
    let pk: Pack = Pack::create(load_dir, TITLE_ID, MOD_NAME).map_err(|e| format!("create mod pack: {e}"))?;
    let mut rst: Option<Rst> = Some(rsizetable::load(&mut rf).map_err(|e| format!("load size table: {e}"))?);
    for x in &outs {
        pk.write_romfs(&x.path, &x.z).map_err(|e| format!("write {}: {e}", x.path))?;
        if let Some(t) = rst.as_mut() {
            staging::grow_out(&mut rf, t, x).map_err(|e| format!("size {}: {e}", x.path))?;
        }
    }
    ce::write_placed(&mut rf, &pk, &mut rst, &custom, &ootrr_core::difficulty::Opts::default()).map_err(|e| format!("write custom enemies: {e}"))?;
    if let Some(t) = rst {
        let z: Vec<u8> = t.to_zs().map_err(|e| format!("encode size table: {e}"))?;
        pk.write_romfs(rsizetable::TABLE_PATH, &z).map_err(|e| format!("write size table: {e}"))?;
    }
    fs::write(mod_dir.join("mod.toml"), mod_toml_text()).map_err(|e| format!("write mod.toml: {e}"))?;
    Ok((mod_dir, picked.len()))
}

fn run_try(req: &ReqSpec, progress: &dyn Fn(&str)) -> Result<String, String> {
    let age: &str = if req.age == "adult" { "adult" } else { "child" };
    let map: String = map_for_age(&req.map, age);
    let stamp: u64 = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let seq: u64 = TRY_SEQ.fetch_add(1, Ordering::Relaxed);
    let work: PB = req.workspace.join("tmp").join("devtools-undo-history");
    let spinup: PB = req.workspace.join("modkit").join("tools").join("game").join("spinup.py");
    let spinup_s: String = spinup.to_string_lossy().to_string();

    progress("Checking for running Longshot games...");
    check_no_live_game(&spinup_s, &req.workspace)?;

    let load_dir: PB = work.join(format!("load-{stamp}-{seq}"));
    fs::create_dir_all(&load_dir).map_err(|e| format!("create work dir: {e}"))?;

    progress(&format!("Building gates for {map}..."));
    let (mod_dir, count): (PB, usize) = build_gate_mod(req, &map, &load_dir)?;
    prune_old_dirs(&work, "load-", 3);

    progress(&format!("Baking {age} save on {map}..."));
    let recipe_path: PB = work.join(format!("recipe-{stamp}-{seq}.json"));
    let save_dir: PB = work.join(format!("save-{stamp}-{seq}"));
    fs::write(&recipe_path, recipe_json(&map, age, req.pos, req.yaw)).map_err(|e| format!("write recipe: {e}"))?;
    let maker: PB = req.workspace.join("modkit").join(".claude").join("skills").join("save-maker").join("save_maker.py");
    let maker_s: String = maker.to_string_lossy().to_string();
    let recipe_s: String = recipe_path.to_string_lossy().to_string();
    let save_s: String = save_dir.to_string_lossy().to_string();
    let mk_out: Output = run_cmd("python", &["-I", &maker_s, "make", &recipe_s, "--out", &save_s], &req.workspace)?;
    let _ = fs::remove_file(&recipe_path);
    if !mk_out.status.success() {
        let err: String = String::from_utf8_lossy(&mk_out.stderr).to_string();
        let out: String = String::from_utf8_lossy(&mk_out.stdout).to_string();
        return Err(format!("save_maker failed: {}", summarize_err(&err, &out)));
    }
    prune_old_saves(&work, 3);

    progress("Checking for running Longshot games...");
    check_no_live_game(&spinup_s, &req.workspace)?;

    progress("Launching Longshot...");
    let mod_s: String = mod_dir.to_string_lossy().to_string();
    let work_s: String = work.to_string_lossy().to_string();
    let plan_out: Output = run_cmd(
        "python",
        &[
            "-I",
            &spinup_s,
            "--name",
            MOD_NAME,
            "--alt-v4",
            "--save",
            &save_s,
            "--mod",
            &mod_s,
            "--task",
            "DevTools Try in game",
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
        &req.workspace,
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
    cmd.args(rest).current_dir(&work).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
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
    let child: Child = cmd.spawn().map_err(|e| format!("launch Longshot failed: {e}"))?;
    wait_launch_child(child, LAUNCH_WAIT)?;
    Ok(format!("Launched Longshot on {map} ({age}, {count} gate{}) at {:.1}, {:.1}, {:.1}.", if count == 1 { "" } else { "s" }, req.pos[0], req.pos[1], req.pos[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feat_map_for_age_swaps_overworld_suffix_and_keeps_shared_maps() {
        assert_eq!(map_for_age("LostWood_Child", "adult"), "LostWood_Adult");
        assert_eq!(map_for_age("LostWood_Adult", "child"), "LostWood_Child");
        assert_eq!(map_for_age("LostWood_Child", "child"), "LostWood_Child");
        assert_eq!(map_for_age("InsideTheDekuTree", "adult"), "InsideTheDekuTree");
        assert_eq!(map_for_age("InsideTheDekuTree", "child"), "InsideTheDekuTree");
    }

    #[test]
    fn feat_recipe_json_uses_arsenal_and_requested_age_and_coords() {
        let txt: String = recipe_json("LostWood_Child", "child", [-7.0, 100.02, 0.0], 90.0);
        let j: Json = jn::parse(&txt).unwrap();
        assert_eq!(j.get("base").and_then(Json::as_str), Some("arsenal"));
        assert_eq!(j.get("age").and_then(Json::as_str), Some("child"));
        assert_eq!(j.get("map").and_then(Json::as_str), Some("LostWood_Child"));
        assert_eq!(j.get("yaw").and_then(Json::as_f64), Some(90.0));
        assert!(j.get("worn").is_none());

        let adult_txt: String = recipe_json("LostWood_Adult", "adult", [1.0, 2.0, 3.0], 180.0);
        let aj: Json = jn::parse(&adult_txt).unwrap();
        assert_eq!(aj.get("age").and_then(Json::as_str), Some("adult"));
        assert_eq!(aj.get("worn").and_then(|w| w.get("weapon")).and_then(Json::as_str), Some("Weapon_Sword_Master"));
    }

    #[test]
    fn bug_summarize_err_returns_last_meaningful_line_from_traceback() {
        let tb: &str = "Traceback (most recent call last):\n  File \"save_maker.py\", line 42, in main\n    bake(recipe)\nValueError: unknown map LostWood_Bogus\n\n";
        assert_eq!(summarize_err(tb, "ignored stdout"), "ValueError: unknown map LostWood_Bogus");
        assert_eq!(summarize_err("   \n", "line 1\nstdout fatal error\n"), "stdout fatal error");
        assert_eq!(summarize_err("", ""), "unknown error");
    }

    #[test]
    fn bug_check_requested_gate_errors_when_custom_gate_is_on_other_age_map() {
        let kinds_json: &str = include_str!("../../data/enemy_kinds.json");
        let base_json: &str = "{\"source\":\"extra\",\"setting\":\"enemy_gates\",\"map\":\"LostWood\",\"room\":null,\"module\":null,\"timed\":false,\"opens\":null,\"watches\":[],\"targets\":[{\"kind\":\"wall\",\"style\":\"enemy_barrier_08\",\"name\":\"Test\",\"map\":\"LostWood_Child\",\"walls\":[[[0.0,0.0,0.0],[4.0,0.0,0.0]]],\"sink\":0.0,\"radius\":8.0,\"loose\":[],\"scale\":1.0,\"closed_forest_only\":false,\"spot\":[2.0,0.0,2.0]}],\"locks\":[],\"can_have\":{\"enemies\":{\"guard_kind\":null,\"more_kind\":null,\"zone\":{\"center\":[2.0,0.0,2.0],\"half\":[2.0,2.0],\"height\":8.0,\"yaw\":0.0}}},\"can_be_swapped\":false,\"cannot_be_swapped_reason\":\"wip\",\"challenge\":null,\"special\":null,\"can_be_used\":false,\"cannot_be_used_reason\":\"wip\"}";
        let gates_json: String = format!("{{\"extra/gate_09\":{base_json}}}");
        let d: ed::Data = ed::Data::parse(kinds_json, "[]", &gates_json).unwrap();
        let all: Vec<Gate> = build(&d).unwrap();
        assert!(check_requested_gate(&all, "LostWood_Child", Some("extra/gate_09")).is_ok());
        assert!(check_requested_gate(&all, "LostWood_Adult", None).is_ok());
        assert!(check_requested_gate(&all, "LostWood_Adult", Some("vanilla/gate_01")).is_ok());
        let err: String = check_requested_gate(&all, "LostWood_Adult", Some("extra/gate_09")).unwrap_err();
        assert_eq!(err, "Gate extra/gate_09 is on LostWood_Child, not LostWood_Adult (switch age or copy to adult first)");
    }

    #[test]
    fn feat_prune_old_saves_keeps_three_newest_and_ignores_other_dirs() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-gate-try-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("load")).unwrap();
        for n in 1..=5 {
            fs::create_dir_all(root.join(format!("save-000{n}"))).unwrap();
        }
        prune_old_saves(&root, 3);
        assert!(root.join("load").is_dir());
        let mut kept: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|s| s.starts_with("save-"))
            .collect();
        kept.sort();
        assert_eq!(kept.len(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bug_clean_path_strips_windows_verbatim_prefix() {
        let cleaned: PB = clean_path(P::new(r"\\?\C:\example\work"));
        assert_eq!(cleaned, PB::from(r"C:\example\work"));
        let plain: PB = clean_path(P::new(r"C:\example\work"));
        assert_eq!(plain, PB::from(r"C:\example\work"));
        assert_eq!(clean_path(P::new("")), PB::from("."));
    }

    #[test]
    fn bug_parse_live_game_fails_closed_on_errors_bad_json_and_live_games() {
        assert!(parse_live_game(true, r#"{"live":[]}"#, "").is_ok());
        assert!(parse_live_game(true, r#"{"live":[{"pid":123}]}"#, "").unwrap_err().contains("already running"));
        assert!(parse_live_game(false, "", "spinup boom").unwrap_err().contains("spinup boom"));
        assert!(parse_live_game(true, "not json", "").unwrap_err().contains("could not parse"));
        assert!(parse_live_game(true, r#"{"other":1}"#, "").unwrap_err().contains("missing live list"));
    }

    #[test]
    fn bug_busy_guard_clears_busy_on_drop_after_panic() {
        let kept: Arc<Mutex<Kept>> = Arc::new(Mutex::new(Kept { state: "busy", text: "working".to_string(), busy: true }));
        let handle: thread::JoinHandle<()> = thread::spawn({
            let shared: Arc<Mutex<Kept>> = Arc::clone(&kept);
            move || {
                let _guard: BusyGuard = BusyGuard::new(shared);
                panic!("simulated worker panic");
            }
        });
        assert!(handle.join().is_err());
        let g: MG<'_, Kept> = lock(&kept);
        assert!(!g.busy);
        assert_eq!(g.state, "failed");
    }

    #[test]
    fn bug_wait_launch_child_reports_non_zero_exit_and_accepts_zero() {
        let runs = |p: &&str| Cmd::new(*p).args(["-I", "-c", ""]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        let Some(python) = ["python", "python3", "py"].into_iter().find(|p| runs(&p)) else {
            eprintln!("skipped: no python on this machine");
            return;
        };
        let ok_child: Child = Cmd::new(python).args(["-I", "-c", "import sys; sys.exit(0)"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        assert!(wait_launch_child(ok_child, Duration::from_secs(5)).is_ok());
        let bad_child: Child = Cmd::new(python).args(["-I", "-c", "import sys; sys.stderr.write('launch boom\\n'); sys.exit(1)"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let err: String = wait_launch_child(bad_child, Duration::from_secs(5)).unwrap_err();
        assert!(err.contains("launch boom"), "{err}");
    }
}
