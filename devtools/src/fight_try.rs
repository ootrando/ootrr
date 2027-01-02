use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path as P, PathBuf as PB};
use std::process::{Child, Command as Cmd, Stdio};
use std::sync::{Arc, Mutex, MutexGuard as MG, PoisonError};
use std::thread;
use std::time::{Duration as Dur, Instant as Inst};

use ootrr_core::custom_enemies::pack as pk;
use ootrr_core::json::{self as jn, Json};

use crate::fight_mod::{ID, NO_ROOM, PRESS_RESTART};

pub struct Selection {
    pub file: PB,
    pub paused: Option<Vec<String>>,
}

impl Selection {
    fn read(&self) -> Result<ootrr_core::fight::recipe::Recipe, String> {
        let r: ootrr_core::fight::recipe::Recipe = crate::fight_mod::saved(&self.file).map_err(|e| e.to_string())?;
        match &self.paused {
            None => Ok(r),
            Some(ids) => {
                let data: Option<&P> = self.file.parent().and_then(P::parent);
                let paused: Vec<&str> = ids.iter().map(String::as_str).collect();
                crate::fight::resolve_enhanced(data, &r, &paused).map_err(|e| e.to_string())
            }
        }
    }
}

const LAUNCHER: [&str; 3] = ["tools", "machine", "playtest_launcher.py"];
const SPINUP: [&str; 3] = ["tools", "game", "spinup.py"];
const LIVE: [&str; 2] = ["starting", "switching"];
const TICK: Dur = Dur::from_millis(500);
const POLL: Dur = Dur::from_secs(2);
const SWAP_WAIT: Dur = Dur::from_secs(15);
const START_WAIT: Dur = Dur::from_secs(180);
const STOP_WAIT: Dur = Dur::from_secs(60);
const LS4_WAIT: Dur = Dur::from_secs(60);

fn kill_cmd(enemy: &str) -> String {
    Json::obj().with("cmd", Json::Str("kill_all".to_string())).with("type", Json::Str(enemy.to_string())).with("respawn", Json::Bool(false)).to_string()
}
pub const OFF: &str = "Try in game is disabled (DevTools was started without a Playbook).";
pub const BUSY: &str = "Try in game is still running the previous request.";
const LOOKING: &str = "Checking game status…";
const IDLE: &str = "No test game running. Click Try in game to launch one with this fight.";
const CLOSED: &str = "Game closed. Click Try in game to launch again.";
const CLOSED_WAITING: &str = "Game closed before reloading. Click Try in game to launch again.";
const STARTING: &str = "Launching game with this fight…";
const STILL_STARTING: &str = "Game is still launching. Click Try in game once it finishes loading.";
const OPEN: &str = "Game is open. Click Try in game to spawn an updated enemy in front of Link.";
const CHANGING: &str = "Clearing active enemies and spawning an updated one in front of Link…";
const DONE_FIRST: &str = "Game launched with this fight active.";
const DONE: &str = "Reloaded. The newly spawned enemy is using this fight.";
const HELD: &str = "File is locked by the running game. Click Restart game to apply.";
const LATE_SERVED: &str = "Hot-reload timed out after 15 s. Click Restart game to apply.";
const LATE_LOAD: &str = "Updated enemy pack did not reload within 15 s. Click Restart game to apply.";
const LATE_START: &str = "Game did not finish loading within 3 minutes. Click Restart game to retry.";
const LATE_STOP: &str = "Game did not close within 60 s, so restart was cancelled.";
const FAULT: &str = "Try in game encountered an internal error. Click again to retry.";
const TEST_OPEN: &str = "Another test game is running. Try in game will wait until it closes.";
const CLOSED_EARLY: &str = "Game closed before finishing startup. Click Try in game to launch again.";

pub trait Ends: Send {
    fn ended(&mut self) -> Option<Result<(), String>>;
}

pub trait Host: Send + Sync {
    fn status(&self) -> Result<Json, String>;
    fn games(&self) -> Result<Json, String>;
    fn launch(&self, hid: &str) -> Result<Box<dyn Ends>, String>;
    fn stop(&self, hid: &str) -> Result<(), String>;
    fn ls4(&self, run: &P, args: &[&str]) -> Result<Vec<String>, String>;
    fn reserve(&self, game: &P, saved: &Selection) -> Result<(), String>;
    fn put(&self, game: &P, saved: &Selection) -> Result<bool, String>;
    fn now(&self) -> Dur;
    fn sleep(&self, d: Dur);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum St {
    Idle,
    Starting,
    Open,
    Changing,
    Done,
    Restart,
    Failed,
    Other,
}

impl St {
    fn name(self) -> &'static str {
        match self {
            St::Idle => "idle",
            St::Starting => "starting",
            St::Open => "open",
            St::Changing => "changing",
            St::Done => "done",
            St::Restart => "restart",
            St::Failed => "failed",
            St::Other => "other",
        }
    }
}

type Said = (St, String);

pub fn shown(state: &str, text: &str, restart: bool) -> Json {
    Json::obj().with("state", Json::Str(state.to_string())).with("text", Json::Str(text.to_string())).with("restart", Json::Bool(restart))
}

struct Kept {
    st: St,
    text: String,
    busy: bool,
    polling: bool,
    polled: Option<Dur>,
    log: Option<PB>,
    pending: Option<(PB, u64)>,
    marked: u64,
    stuck: bool,
    ours: bool,
}

enum Who {
    Nobody,
    Stale,
    Ours { alive: bool, sitting: PB, pids: Vec<i64> },
    Other(String),
}

enum Got {
    Yes,
    Held,
    Late,
    Stop(Said),
}

struct Tail {
    path: PB,
    off: u64,
}

impl Tail {
    fn lines(&mut self) -> Vec<String> {
        let Ok(mut f) = fs::File::open(&self.path) else {
            return Vec::new();
        };
        if f.metadata().map_or(0, |m| m.len()) < self.off {
            self.off = 0;
        }
        let mut b: Vec<u8> = Vec::new();
        if f.seek(SeekFrom::Start(self.off)).is_err() || f.read_to_end(&mut b).is_err() {
            return Vec::new();
        }
        let Some(end) = b.iter().rposition(|c| *c == b'\n') else {
            return Vec::new();
        };
        self.off += end as u64 + 1;
        String::from_utf8_lossy(&b[..end]).lines().map(str::to_string).collect()
    }
}

fn size(p: &P) -> u64 {
    fs::metadata(p).map_or(0, |m| m.len())
}

fn loaded(l: &str, enemy: &str) -> bool {
    l.contains(&format!("mods: {} <- ", pk::pack_of(enemy)))
}

fn served(l: &str, enemy: &str) -> bool {
    l.contains(&format!("hot reload: {} changed: served anew", pk::pack_of(enemy)))
}

fn held(l: &str) -> Option<u32> {
    let at: usize = l.find(&format!("hot reload: {ID}: rebuilt"))?;
    let rest: &str = &l[at..];
    rest[..rest.find(" held to the next start")?].rsplit(' ').next()?.parse().ok()
}

fn who(s: &Json, hid: &str) -> Who {
    if s.get("active") != Some(&Json::Bool(true)) {
        return Who::Nobody;
    }
    let h: &str = s.get("hid").and_then(Json::as_str).unwrap_or("");
    if h != hid {
        return Who::Other(h.to_string());
    }
    let alive: bool = s.get("game_alive") == Some(&Json::Bool(true));
    if !alive && !LIVE.contains(&s.get("status").and_then(Json::as_str).unwrap_or("")) {
        return Who::Stale;
    }
    let pids: Vec<i64> = s.get("live_game_pids").and_then(Json::as_arr).map(|v| v.iter().filter_map(Json::as_i64).collect()).unwrap_or_default();
    Who::Ours { alive, sitting: PB::from(s.get("sitting").and_then(Json::as_str).unwrap_or("")), pids }
}

fn live_run(p: PB, pids: &[i64]) -> Option<(String, PB)> {
    let m: Json = jn::parse(&fs::read_to_string(p.join("manifest.json")).ok()?).ok()?;
    let open: bool = m.get("ended_at").is_none_or(|e| *e == Json::Null) && m.get("pid").and_then(Json::as_i64).is_some_and(|x| pids.contains(&x));
    open.then(|| (m.get("started_at").and_then(Json::as_str).unwrap_or("").to_string(), p))
}

fn run_log(sitting: &P, pids: &[i64]) -> Option<PB> {
    if sitting.as_os_str().is_empty() {
        return None;
    }
    fs::read_dir(sitting.join("runs")).ok()?.filter_map(|e| e.ok().and_then(|e| live_run(e.path(), pids))).max().map(|x| x.1.join("log.txt"))
}

fn games(j: &Json, ours: Option<&[i64]>) -> Result<Vec<i64>, Said> {
    if let Some(e) = j.get("error") {
        return Err(failed(&format!("spinup.py --v4-live: {}", e.as_str().unwrap_or(""))));
    }
    let list = |k: &str| j.get(k).and_then(Json::as_arr).ok_or_else(|| failed(&format!("spinup.py --v4-live has no {k} list: {j}")));
    let live: Vec<i64> = list("live")?.iter().filter_map(Json::as_i64).collect();
    let other: Vec<i64> = list("other")?.iter().filter_map(Json::as_i64).collect();
    let more: bool = ours.is_some_and(|o| live.iter().chain(&other).any(|p| !o.contains(p)));
    if !list("runs")?.is_empty() || more {
        return Err((St::Other, TEST_OPEN.to_string()));
    }
    Ok(live)
}

fn other(h: &str) -> Said {
    let who: String = if h.is_empty() { "Another sitting".to_string() } else { format!("Another sitting, {h},") };
    (St::Other, format!("{who} is open: Try in game touches nothing until it ends."))
}

fn failed(e: &str) -> Said {
    (St::Failed, format!("The game's state could not be read: {e}"))
}

struct In {
    hid: String,
    host: Box<dyn Host>,
    kept: Mutex<Kept>,
}

#[derive(Clone)]
pub struct Try(Arc<In>);

impl Try {
    pub fn new(hid: &str, host: Box<dyn Host>) -> Try {
        let k: Kept = Kept { st: St::Idle, text: LOOKING.to_string(), busy: false, polling: false, polled: None, log: None, pending: None, marked: 0, stuck: false, ours: false };
        Try(Arc::new(In { hid: hid.to_string(), host, kept: Mutex::new(k) }))
    }

    pub fn get(&self) -> Json {
        let now: Dur = self.0.host.now();
        let mut k: MG<Kept> = self.0.kept();
        if !k.busy && !k.polling && k.polled.is_none_or(|p| now >= p + POLL) {
            k.polling = true;
            k.polled = Some(now);
            let me: Arc<In> = Arc::clone(&self.0);
            thread::spawn(move || me.refresh());
        }
        In::json(&k)
    }

    pub fn claim(&self) -> bool {
        let mut k: MG<Kept> = self.0.kept();
        !std::mem::replace(&mut k.busy, true)
    }

    pub fn release(&self) {
        self.0.kept().busy = false;
    }

    pub fn go(&self, game: PB, saved: Selection, enemy: String, restart: bool) -> Json {
        let j: Json = {
            let mut k: MG<Kept> = self.0.kept();
            (k.st, k.text) = (St::Changing, CHANGING.to_string());
            In::json(&k)
        };
        let me: Arc<In> = Arc::clone(&self.0);
        thread::spawn(move || me.work(&game, &saved, &enemy, restart));
        j
    }

    pub fn open(&self) -> bool {
        !matches!(self.0.who(), Ok(Who::Nobody | Who::Stale))
    }

    pub fn mark(&self) -> Option<(PB, u64)> {
        self.0.kept().log.as_ref().map(|l| (l.clone(), size(l)))
    }

    pub fn wrote(&self, at: Option<(PB, u64)>) {
        if at.is_some() {
            let mut k: MG<Kept> = self.0.kept();
            k.pending = at;
            k.marked += 1;
        }
    }
}

impl In {
    fn kept(&self) -> MG<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn json(k: &Kept) -> Json {
        shown(k.st.name(), &k.text, k.st == St::Restart)
    }

    fn set(&self, s: Said) {
        let mut k: MG<Kept> = self.kept();
        (k.st, k.text) = s;
    }

    fn who(&self) -> Result<Who, String> {
        let w: Result<Who, String> = self.host.status().map(|s| who(&s, &self.hid));
        if let Ok(x) = &w {
            self.kept().ours = matches!(x, Who::Ours { alive: true, .. });
        }
        w
    }

    fn refresh(&self) {
        let was: bool = self.kept().ours;
        let s: Result<Who, String> = self.who();
        let mut k: MG<Kept> = self.kept();
        k.polling = false;
        if k.busy {
            return;
        }
        let kept: bool = k.st == St::Failed && k.stuck;
        let now: Said = match s {
            Err(_) if kept => return,
            Err(e) => failed(&e),
            Ok(Who::Other(h)) => {
                k.log = None;
                other(&h)
            }
            Ok(Who::Nobody | Who::Stale) => {
                (k.log, k.pending) = (None, None);
                match k.st {
                    _ if kept && !was => return,
                    St::Starting | St::Open | St::Changing | St::Done | St::Restart => (St::Idle, CLOSED.to_string()),
                    _ if kept => (St::Idle, CLOSED.to_string()),
                    _ => (St::Idle, IDLE.to_string()),
                }
            }
            Ok(Who::Ours { alive: false, .. }) => (St::Starting, STARTING.to_string()),
            Ok(Who::Ours { alive: true, sitting, pids }) => {
                k.log = run_log(&sitting, &pids);
                if kept || matches!(k.st, St::Done | St::Restart | St::Open) {
                    return;
                }
                (St::Open, OPEN.to_string())
            }
        };
        k.stuck = false;
        (k.st, k.text) = now;
    }

    fn work(&self, game: &P, saved: &Selection, enemy: &str, restart: bool) {
        let s: Said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.steps(game, saved, enemy, restart))).unwrap_or_else(|_| (St::Failed, FAULT.to_string()));
        let mut k: MG<Kept> = self.kept();
        k.stuck = s.0 == St::Failed;
        (k.st, k.text) = s;
        k.busy = false;
    }

    fn steps(&self, game: &P, saved: &Selection, enemy: &str, restart: bool) -> Said {
        if restart {
            return self.restart(game, saved, enemy);
        }
        match self.who() {
            Err(e) => failed(&e),
            Ok(Who::Other(h)) => other(&h),
            Ok(Who::Nobody | Who::Stale) => self.first(game, saved, enemy, &[]),
            Ok(Who::Ours { alive: false, .. }) => (St::Starting, STILL_STARTING.to_string()),
            Ok(Who::Ours { alive: true, sitting, pids }) => self.swap(game, saved, enemy, &sitting, &pids),
        }
    }

    fn tests_open(&self, ours: Option<&[i64]>) -> Result<Vec<i64>, Said> {
        self.host.games().map_err(|e| failed(&e)).and_then(|j| games(&j, ours))
    }

    fn recheck(&self) -> Option<Said> {
        match self.who() {
            Ok(Who::Ours { alive: true, .. }) => None,
            Ok(Who::Other(h)) => Some(other(&h)),
            Ok(_) => Some((St::Idle, CLOSED_WAITING.to_string())),
            Err(e) => Some(failed(&e)),
        }
    }

    fn first(&self, game: &P, saved: &Selection, enemy: &str, ours: &[i64]) -> Said {
        if let Err(s) = self.tests_open(Some(ours)) {
            return s;
        }
        if let Err(e) = self.host.reserve(game, saved) {
            return (St::Failed, format!("The test mod was not made ready: {e}"));
        }
        match self.who() {
            Ok(Who::Nobody | Who::Stale) => {}
            Ok(Who::Other(h)) => return other(&h),
            Ok(Who::Ours { .. }) => return (St::Open, OPEN.to_string()),
            Err(e) => return failed(&e),
        }
        self.set((St::Starting, STARTING.to_string()));
        self.kept().pending = None;
        let mut c: Box<dyn Ends> = match self.host.launch(&self.hid) {
            Ok(c) => c,
            Err(e) => return (St::Failed, format!("The game was not started: {e}")),
        };
        let end: Dur = self.host.now() + START_WAIT;
        let mut t: Option<Tail> = None;
        let mut run_dir: Option<PB> = None;
        let mut ctl_up: bool = false;
        let mut next_spawn: Option<Dur> = None;
        loop {
            match c.ended() {
                Some(Ok(())) => return (St::Idle, CLOSED_EARLY.to_string()),
                Some(Err(e)) => return (St::Failed, format!("The game was not started: {e}")),
                None => {}
            }
            if t.is_none()
                && let Ok(Who::Ours { sitting, pids, .. }) = self.who()
                && let Some(l) = run_log(&sitting, &pids)
            {
                self.kept().log = Some(l.clone());
                run_dir = Some(l.parent().map(PB::from).unwrap_or(sitting));
                t = Some(Tail { path: l, off: 0 });
            }
            if let Some(ref mut tail) = t {
                let lines: Vec<String> = tail.lines();
                if lines.iter().any(|l| loaded(l, enemy)) {
                    return (St::Done, DONE_FIRST.to_string());
                }
                if lines.iter().any(|l| l.contains("control: on at ")) {
                    ctl_up = true;
                }
            }
            if ctl_up && let Some(ref run) = run_dir {
                let now: Dur = self.host.now();
                if next_spawn.is_none_or(|due| now >= due) {
                    next_spawn = Some(now + Dur::from_secs(2));
                    if self.host.ls4(run, &["spawn", enemy, "--dist", "9", "--json"]).and_then(|l| answered(&l, "appeared", "detail")).is_ok() {
                        return (St::Done, DONE_FIRST.to_string());
                    }
                }
            }
            if self.host.now() >= end {
                return (St::Restart, LATE_START.to_string());
            }
            self.host.sleep(TICK);
        }
    }

    fn wait(&self, t: &mut Tail, mut see: impl FnMut(&str) -> Option<Got>) -> Got {
        let end: Dur = self.host.now() + SWAP_WAIT;
        loop {
            if let Some(g) = t.lines().iter().find_map(|l| see(l)) {
                return g;
            }
            if self.host.now() >= end {
                return Got::Late;
            }
            if let Some(s) = self.recheck() {
                return Got::Stop(s);
            }
            self.host.sleep(TICK);
        }
    }

    fn swap(&self, game: &P, saved: &Selection, enemy: &str, sitting: &P, pids: &[i64]) -> Said {
        let Some(log) = run_log(sitting, pids) else {
            return (St::Starting, STILL_STARTING.to_string());
        };
        let run: &P = log.parent().unwrap_or(sitting);
        self.kept().log = Some(log.clone());
        self.set((St::Changing, CHANGING.to_string()));
        if let Some(s) = self.recheck() {
            return s;
        }
        let kill: String = kill_cmd(enemy);
        if let Err(e) = self.host.ls4(run, &["raw", &kill]).and_then(|l| answered(&l, "applied", "why")) {
            return (St::Failed, format!("The {enemy} instances in the game were not removed, so no new one was made: {e}"));
        }
        let mark: (PB, u64) = (log.clone(), size(&log));
        match self.host.put(game, saved) {
            Ok(true) => {
                let mut k: MG<Kept> = self.kept();
                k.pending = Some(mark);
                k.marked += 1;
            }
            Ok(false) => {}
            Err(e) if e.contains(NO_ROOM) => return (St::Restart, format!("{NO_ROOM}: {PRESS_RESTART}")),
            Err(e) => return (St::Failed, format!("The test mod was not changed: {e}")),
        }
        let mut reloaded: bool = false;
        while let Some((off, n)) = self.waited_for(&log) {
            reloaded = true;
            let mut seen: bool = false;
            let g: Got = self.wait(&mut Tail { path: log.clone(), off }, |l| {
                seen |= served(l, enemy);
                match held(l) {
                    Some(_) if seen => Some(Got::Yes),
                    Some(n) if n > 0 => Some(Got::Held),
                    _ => None,
                }
            });
            match g {
                Got::Yes => {
                    let mut k: MG<Kept> = self.kept();
                    if k.marked == n {
                        k.pending = None;
                    }
                }
                g => return Self::ended(g, LATE_SERVED),
            }
        }
        if let Some(s) = self.recheck() {
            return s;
        }
        let mut t: Tail = Tail { off: size(&log), path: log.clone() };
        if let Err(e) = self.host.ls4(run, &["spawn", enemy, "--dist", "9", "--json"]).and_then(|l| answered(&l, "appeared", "detail")) {
            return (St::Failed, format!("The new {enemy} was not made: {e}"));
        }
        if !reloaded {
            return (St::Done, DONE.to_string());
        }
        match self.wait(&mut t, |l| loaded(l, enemy).then_some(Got::Yes)) {
            Got::Yes => (St::Done, DONE.to_string()),
            g => Self::ended(g, LATE_LOAD),
        }
    }

    fn waited_for(&self, log: &P) -> Option<(u64, u64)> {
        let mut k: MG<Kept> = self.kept();
        if k.pending.as_ref().is_some_and(|p| p.0 != log) {
            k.pending = None;
        }
        let n: u64 = k.marked;
        k.pending.as_ref().map(|p| (p.1, n))
    }

    fn ended(g: Got, late: &str) -> Said {
        match g {
            Got::Yes => (St::Done, DONE.to_string()),
            Got::Held => (St::Restart, HELD.to_string()),
            Got::Late => (St::Restart, late.to_string()),
            Got::Stop(s) => s,
        }
    }

    fn restart(&self, game: &P, saved: &Selection, enemy: &str) -> Said {
        match self.who() {
            Ok(Who::Ours { .. }) => {}
            Ok(Who::Nobody | Who::Stale) => return self.first(game, saved, enemy, &[]),
            Ok(Who::Other(h)) => return other(&h),
            Err(e) => return failed(&e),
        }
        let mine: Vec<i64> = match self.tests_open(None) {
            Ok(v) => v,
            Err(s) => return s,
        };
        self.set((St::Starting, STARTING.to_string()));
        if let Err(e) = self.host.stop(&self.hid) {
            return (St::Failed, format!("The game was not closed: {e}"));
        }
        let end: Dur = self.host.now() + STOP_WAIT;
        loop {
            match self.who() {
                Ok(Who::Nobody) => return self.first(game, saved, enemy, &mine),
                Ok(Who::Other(h)) => return other(&h),
                Ok(Who::Ours { .. } | Who::Stale) => {}
                Err(e) => return failed(&e),
            }
            if self.host.now() >= end {
                return (St::Failed, LATE_STOP.to_string());
            }
            self.host.sleep(TICK);
        }
    }
}

struct Launched {
    child: Child,
    out: PB,
}

fn outcome(t: &str) -> Result<(), String> {
    let j: Option<Json> = t.rfind("\n{").map(|i| i + 1).or(t.starts_with('{').then_some(0)).and_then(|i| jn::parse(&t[i..]).ok());
    if j.as_ref().and_then(|j| j.get("ok")) == Some(&Json::Bool(true)) {
        return Ok(());
    }
    let why: Option<String> = j.as_ref().and_then(|j| j.get("error")).and_then(Json::as_str).filter(|e| !e.is_empty()).map(str::to_string);
    Err(why.or_else(|| t.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_string())).unwrap_or_else(|| "the launcher ended without saying why".to_string()))
}

impl Ends for Launched {
    fn ended(&mut self) -> Option<Result<(), String>> {
        match self.child.try_wait() {
            Ok(None) => None,
            Err(e) => Some(Err(format!("the launcher could not be watched ({e})"))),
            Ok(Some(_)) => Some(outcome(&fs::read(&self.out).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default())),
        }
    }
}

fn ls4_end(cmd: &str, code: Option<i32>, lines: Vec<String>) -> Result<Vec<String>, String> {
    let last: String = lines.iter().rev().find(|l| !l.trim().is_empty()).map_or_else(|| "it said nothing".to_string(), |l| l.trim().to_string());
    match code {
        Some(0) => Ok(lines),
        Some(n) => Err(format!("ls4ctl {cmd} ended with code {n}: {last}")),
        None => Err(format!("ls4ctl {cmd} did not finish: {last}")),
    }
}

fn answered(lines: &[String], key: &str, why: &str) -> Result<(), String> {
    let said: Option<Json> = lines.iter().rev().filter_map(|l| jn::parse(l.trim()).ok()).find(|j| j.get(key).is_some());
    match said {
        Some(j) if j.get(key) == Some(&Json::Bool(true)) => Ok(()),
        Some(j) => Err(j.get(why).and_then(Json::as_str).unwrap_or("the tool did not say why").to_string()),
        None => Err(format!("the tool's answer does not say whether it worked: {}", lines.iter().rev().find(|l| !l.trim().is_empty()).map_or("it said nothing", |l| l.trim()))),
    }
}

pub struct Real {
    tools: PB,
    m: PB,
    start: Inst,
}

impl Real {
    pub fn new(tools: PB, m: PB) -> Real {
        Real { tools, m, start: Inst::now() }
    }

    fn py(&self, script: &[&str], args: &[&str]) -> Cmd {
        let mut c: Cmd = Cmd::new(crate::editor_live::python_bin());
        c.arg("-I").arg(script.iter().fold(self.tools.clone(), |p, s| p.join(s))).args(args).current_dir(&self.tools).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            c.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        c
    }

    fn said(&self, args: &[&str]) -> Result<Json, String> {
        let o: std::process::Output = self.py(&LAUNCHER, args).output().map_err(|e| format!("the launcher can't be started ({e})"))?;
        let t: String = String::from_utf8_lossy(&o.stdout).into_owned();
        jn::parse(t.trim()).map_err(|_| format!("the launcher's {} answer is not JSON: {}", args[0], t.trim()))
    }
}

impl Host for Real {
    fn status(&self) -> Result<Json, String> {
        self.said(&["status"])
    }

    fn games(&self) -> Result<Json, String> {
        let o: std::process::Output = self.py(&SPINUP, &["--v4-live"]).output().map_err(|e| format!("spinup.py can't be started ({e})"))?;
        let t: String = String::from_utf8_lossy(&o.stdout).into_owned();
        t.lines().rev().find(|l| l.trim_start().starts_with('{')).and_then(|l| jn::parse(l.trim()).ok()).ok_or_else(|| format!("spinup.py --v4-live said no JSON: {}", t.trim()))
    }

    fn launch(&self, hid: &str) -> Result<Box<dyn Ends>, String> {
        let out: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-try-{}.txt", std::process::id()));
        let f: fs::File = fs::File::create(&out).map_err(|e| format!("{} can't be written ({e})", out.display()))?;
        let f2: fs::File = f.try_clone().map_err(|e| e.to_string())?;
        let child: Child = self.py(&LAUNCHER, &["launch", hid]).stdout(f).stderr(f2).spawn().map_err(|e| format!("the launcher can't be started ({e})"))?;
        Ok(Box::new(Launched { child, out }))
    }

    fn stop(&self, hid: &str) -> Result<(), String> {
        let j: Json = self.said(&["stop", "--hid", hid])?;
        if j.get("ok") == Some(&Json::Bool(true)) { Ok(()) } else { Err(j.get("error").and_then(Json::as_str).unwrap_or("the launcher refused").to_string()) }
    }

    fn ls4(&self, run: &P, args: &[&str]) -> Result<Vec<String>, String> {
        let mut v: Vec<String> = vec![crate::editor_live::python_bin().to_string(), "-I".to_string(), crate::warp::ls4ctl_of(&self.tools).to_string_lossy().into_owned(), "--run".to_string(), run.to_string_lossy().into_owned()];
        v.extend(args.iter().map(|a| a.to_string()));
        let out: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let keep: Arc<Mutex<Vec<String>>> = Arc::clone(&out);
        let code: Option<i32> = crate::warp::run(&v, LS4_WAIT, Arc::new(move |l: &str| keep.lock().unwrap_or_else(PoisonError::into_inner).push(l.to_string())))?;
        let lines: Vec<String> = std::mem::take(&mut *out.lock().unwrap_or_else(PoisonError::into_inner));
        ls4_end(args[0], code, lines)
    }

    fn reserve(&self, game: &P, saved: &Selection) -> Result<(), String> {
        let _g: MG<'static, ()> = crate::data_lock::hold();
        crate::fight_mod::reserve(&self.m, game, &saved.read()?).map(|_| ()).map_err(|e| e.to_string())
    }

    fn put(&self, game: &P, saved: &Selection) -> Result<bool, String> {
        let _g: MG<'static, ()> = crate::data_lock::hold();
        crate::fight_mod::put(&self.m, game, &saved.read()?).map(|x| x.1).map_err(|e| e.to_string())
    }

    fn now(&self) -> Dur {
        self.start.elapsed()
    }

    fn sleep(&self, d: Dur) {
        thread::sleep(d);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fight::ENEMY;
    use ootrr_core::fight::recipe as rc;

    pub const HID: &str = "h9";
    const APPEARED: &str = r#"{"applied": true, "key": "a1", "spawned": "Enemy_C_MoblinClub", "appeared": true, "detail": "applied", "ok": true}"#;
    const NOT_SPAWNED: &str = r#"{"applied": false, "why": "Link is in a scene", "spawned": "Enemy_C_MoblinClub", "appeared": false, "detail": "Link is in a scene", "ok": true}"#;
    const NO_GAMES: &str = r#"{"live": [], "runs": [], "other": []}"#;
    const SERVED: &str = "[hos host] mods: hot reload: Pack/Actor/Enemy_C_MoblinClub.pack.zs changed: served anew from its next load";
    const SUMMARY: &str = "[hos host] mods: hot reload: local/fight-try: rebuilt while the game runs, 1 paths served anew from their next load, 0 held to the next start, 200 ms";
    const HELD_LINE: &str = "[hos host] mods: hot reload: local/fight-try: rebuilt while the game runs, 0 paths served anew from their next load, 1 held to the next start, 200 ms";
    const RESTART_NOTE: &str = "[hos sead::MainThread] mods: 1 changed path was loaded by the game (x): parts of this change may need a restart to show";
    const LOADED: &str = r"[hos ARes Loading 0] mods: Pack/Actor/Enemy_C_MoblinClub.pack.zs <- C:\m\Enemy_C_MoblinClub.pack.zs";
    const KILLED: &str = r#"{"applied": true, "found": 1, "killed": 1, "actors": [], "failed": [], "ok": true}"#;
    const NONE_FOUND: &str = r#"{"applied": true, "found": 0, "killed": 0, "actors": [], "failed": [], "ok": true}"#;
    const NOT_KILLED: &str = r#"{"applied": false, "found": 1, "killed": 0, "actors": [], "failed": [{"key": "k1", "code": "refused", "why": "busy"}], "why": "1 of 1 not killed: busy", "ok": true}"#;

    #[derive(Clone)]
    pub enum Ev {
        Line(&'static str),
        Status(Json),
        Unread(&'static str),
        Games(&'static str),
        End(&'static str),
        Closed,
        Wrote,
    }

    pub struct Fake {
        pub calls: Mutex<Vec<String>>,
        pub ls4_args: Mutex<Vec<Vec<String>>>,
        enemy: String,
        status: Mutex<Result<Json, String>>,
        games: Mutex<Result<Json, String>>,
        clock: Mutex<Dur>,
        on: Mutex<Vec<(&'static str, u32, Ev)>>,
        due: Mutex<Vec<(u32, Ev)>>,
        nth: Mutex<Vec<(usize, Ev)>>,
        tried: Mutex<Option<Try>>,
        put: Result<bool, String>,
        kill: Result<Vec<String>, String>,
        spawn: Result<Vec<String>, String>,
        stop: Result<(), String>,
        panics: bool,
        end: Arc<Mutex<Option<Result<(), String>>>>,
        pub log: PB,
        pub sitting: PB,
    }

    struct FakeEnds(Arc<Mutex<Option<Result<(), String>>>>);

    impl Ends for FakeEnds {
        fn ended(&mut self) -> Option<Result<(), String>> {
            self.0.lock().unwrap().clone()
        }
    }

    pub fn nobody() -> Json {
        jn::parse(r#"{"active": false, "status": "ended", "hid": "h9", "sitting": "", "game_alive": false, "last_error": ""}"#).unwrap()
    }

    fn sitting(name: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-try-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let r: PB = d.join("runs").join("run-1");
        fs::create_dir_all(&r).unwrap();
        fs::write(r.join("manifest.json"), r#"{"pid": 1}"#).unwrap();
        fs::write(r.join("log.txt"), "[hos host] booted\n").unwrap();
        let old: PB = d.join("runs").join("run-2");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("manifest.json"), r#"{"pid": 1, "ended_at": 5}"#).unwrap();
        fs::write(old.join("log.txt"), format!("{LOADED}\n{SERVED}\n{SUMMARY}\n")).unwrap();
        d
    }

    impl Fake {
        pub fn new(name: &str, status: Json) -> Fake {
            let s: PB = sitting(name);
            Fake { calls: Mutex::new(Vec::new()), ls4_args: Mutex::new(Vec::new()), enemy: ENEMY.to_string(), status: Mutex::new(Ok(status)), games: Mutex::new(Ok(jn::parse(NO_GAMES).unwrap())), clock: Mutex::new(Dur::ZERO), on: Mutex::new(Vec::new()), due: Mutex::new(Vec::new()), nth: Mutex::new(Vec::new()), tried: Mutex::new(None), put: Ok(true), kill: Ok(vec![KILLED.to_string()]), spawn: Ok(vec![APPEARED.to_string()]), stop: Ok(()), panics: false, end: Arc::new(Mutex::new(None)), log: s.join("runs").join("run-1").join("log.txt"), sitting: s }
        }

        pub fn ours(&self, alive: bool) -> Json {
            Json::obj().with("active", Json::Bool(true)).with("status", Json::Str("running".to_string())).with("hid", Json::Str(HID.to_string())).with("sitting", Json::Str(self.sitting.to_string_lossy().into_owned())).with("game_alive", Json::Bool(alive)).with("live_game_pids", Json::Arr(if alive { vec![Json::Int(1)] } else { Vec::new() })).with("last_error", Json::Str(String::new()))
        }

        fn on(self, call: &'static str, after: u32, e: Ev) -> Fake {
            self.on.lock().unwrap().push((call, after, e));
            self
        }

        fn at_status(self, n: usize, e: Ev) -> Fake {
            self.nth.lock().unwrap().push((n, e));
            self
        }

        fn set(&self, s: Json) {
            *self.status.lock().unwrap() = Ok(s);
        }

        fn apply(&self, e: Ev) {
            match e {
                Ev::Line(l) => {
                    let mut t: String = fs::read_to_string(&self.log).unwrap();
                    t.push_str(l);
                    t.push('\n');
                    fs::write(&self.log, t).unwrap();
                    let kind: &str = if loaded(l, &self.enemy) {
                        "loaded"
                    } else if served(l, &self.enemy) {
                        "served"
                    } else if held(l).is_some() {
                        "summary"
                    } else {
                        "note"
                    };
                    self.calls.lock().unwrap().push(kind.to_string());
                }
                Ev::Status(j) => self.set(j),
                Ev::Unread(e) => *self.status.lock().unwrap() = Err(e.to_string()),
                Ev::Games(g) => *self.games.lock().unwrap() = Ok(jn::parse(g).unwrap()),
                Ev::End(s) => *self.end.lock().unwrap() = Some(Err(s.to_string())),
                Ev::Closed => *self.end.lock().unwrap() = Some(Ok(())),
                Ev::Wrote => {
                    let t: Option<Try> = self.tried.lock().unwrap().clone();
                    if let Some(t) = t {
                        t.wrote(t.mark());
                    }
                }
            }
        }

        fn call(&self, name: &str) {
            self.calls.lock().unwrap().push(name.to_string());
            let mut on: MG<Vec<(&'static str, u32, Ev)>> = self.on.lock().unwrap();
            let (now, later): (Vec<_>, Vec<_>) = on.drain(..).partition(|x| name.split(' ').next() == Some(x.0));
            *on = later;
            drop(on);
            for (_, n, e) in now {
                if n == 0 {
                    self.apply(e);
                } else {
                    self.due.lock().unwrap().push((n, e));
                }
            }
        }

        pub fn done(&self) -> Vec<String> {
            self.calls.lock().unwrap().iter().filter(|c| *c != "status").cloned().collect()
        }
    }

    impl Host for Fake {
        fn status(&self) -> Result<Json, String> {
            self.call("status");
            let n: usize = self.calls.lock().unwrap().iter().filter(|c| *c == "status").count();
            let (now, later): (Vec<_>, Vec<_>) = self.nth.lock().unwrap().drain(..).partition(|x| x.0 == n);
            *self.nth.lock().unwrap() = later;
            for (_, e) in now {
                self.apply(e);
            }
            self.status.lock().unwrap().clone()
        }
        fn games(&self) -> Result<Json, String> {
            self.call("games");
            self.games.lock().unwrap().clone()
        }
        fn launch(&self, _: &str) -> Result<Box<dyn Ends>, String> {
            self.call("launch");
            Ok(Box::new(FakeEnds(Arc::clone(&self.end))))
        }
        fn stop(&self, hid: &str) -> Result<(), String> {
            self.call(&format!("stop {hid}"));
            self.stop.clone()
        }
        fn ls4(&self, run: &P, args: &[&str]) -> Result<Vec<String>, String> {
            assert_eq!(run, self.log.parent().unwrap());
            self.ls4_args.lock().unwrap().push(args.iter().map(|a| a.to_string()).collect());
            let name: &str = if args[0] == "raw" { "kill" } else { "spawn" };
            self.call(name);
            if name == "kill" { self.kill.clone() } else { self.spawn.clone() }
        }
        fn reserve(&self, _: &P, _: &Selection) -> Result<(), String> {
            self.call("reserve");
            Ok(())
        }
        fn put(&self, _: &P, _: &Selection) -> Result<bool, String> {
            self.call("put");
            if self.panics {
                panic!("a fault in put");
            }
            self.put.clone()
        }
        fn now(&self) -> Dur {
            *self.clock.lock().unwrap()
        }
        fn sleep(&self, d: Dur) {
            *self.clock.lock().unwrap() += d;
            let mut ready: Vec<Ev> = Vec::new();
            {
                let mut due: MG<Vec<(u32, Ev)>> = self.due.lock().unwrap();
                for x in due.iter_mut() {
                    x.0 -= 1;
                }
                let (now, later): (Vec<_>, Vec<_>) = due.drain(..).partition(|x| x.0 == 0);
                *due = later;
                ready.extend(now.into_iter().map(|x| x.1));
            }
            for e in ready {
                self.apply(e);
            }
        }
    }

    impl<T: Host> Host for Arc<T> {
        fn status(&self) -> Result<Json, String> {
            T::status(self)
        }
        fn games(&self) -> Result<Json, String> {
            T::games(self)
        }
        fn launch(&self, h: &str) -> Result<Box<dyn Ends>, String> {
            T::launch(self, h)
        }
        fn stop(&self, h: &str) -> Result<(), String> {
            T::stop(self, h)
        }
        fn ls4(&self, run: &P, args: &[&str]) -> Result<Vec<String>, String> {
            T::ls4(self, run, args)
        }
        fn reserve(&self, g: &P, s: &Selection) -> Result<(), String> {
            T::reserve(self, g, s)
        }
        fn put(&self, g: &P, s: &Selection) -> Result<bool, String> {
            T::put(self, g, s)
        }
        fn now(&self) -> Dur {
            T::now(self)
        }
        fn sleep(&self, d: Dur) {
            T::sleep(self, d)
        }
    }

    pub fn tried(f: &Arc<Fake>) -> Try {
        let t: Try = Try::new(HID, Box::new(Arc::clone(f)));
        *f.tried.lock().unwrap() = Some(t.clone());
        t
    }

    fn run_enemy(t: &Try, enemy: &str, restart: bool) -> Json {
        assert!(t.claim());
        t.0.work(P::new("game"), &Selection { file: PB::from("saved"), paused: None }, enemy, restart);
        let k: MG<Kept> = t.0.kept();
        assert!(!k.busy);
        In::json(&k)
    }

    fn run(t: &Try, restart: bool) -> Json {
        run_enemy(t, ENEMY, restart)
    }

    fn press(f: &Arc<Fake>, restart: bool) -> Json {
        run(&tried(f), restart)
    }

    fn is(j: &Json, st: &str, text: &str) {
        assert_eq!(j, &shown(st, text, st == "restart"));
    }

    fn alive(name: &str) -> Fake {
        let f: Fake = Fake::new(name, nobody());
        let o: Json = f.ours(true);
        f.set(o);
        f
    }

    fn gone(f: &Fake) {
        let _ = fs::remove_dir_all(&f.sitting);
    }

    #[test]
    fn feat_first_press_starts_our_game_and_is_done_once_his_pack_is_loaded() {
        let f: Fake = Fake::new("first", nobody());
        let o: Json = f.ours(true);
        let f: Arc<Fake> = Arc::new(f.on("launch", 1, Ev::Status(o)).on("launch", 3, Ev::Line(RESTART_NOTE)).on("launch", 4, Ev::Line(LOADED)));
        let j: Json = press(&f, false);
        println!("{j}");
        is(&j, "done", DONE_FIRST);
        assert_eq!(f.done(), ["games", "reserve", "launch", "note", "loaded"]);
        gone(&f);
    }

    #[test]
    fn feat_a_changed_fight_kills_puts_waits_for_served_then_spawns_and_waits_for_the_load() {
        let f: Arc<Fake> = Arc::new(alive("second").on("put", 1, Ev::Line(RESTART_NOTE)).on("put", 2, Ev::Line(SERVED)).on("put", 2, Ev::Line(SUMMARY)).on("spawn", 1, Ev::Line(LOADED)));
        let j: Json = press(&f, false);
        println!("{j}");
        is(&j, "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "note", "served", "summary", "spawn", "loaded"]);
        gone(&f);
    }

    #[test]
    fn feat_the_same_fight_again_is_done_once_longshot_says_he_appeared_with_no_wait_for_a_load_line() {
        let mut f: Fake = alive("same");
        f.put = Ok(false);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "spawn"]);
        assert!(f.now() < Dur::from_secs(2), "{:?}", f.now());
        gone(&f);
    }

    #[test]
    fn bug_a_spawn_longshot_refused_fails_at_once_with_its_reason() {
        let mut f: Fake = alive("not-spawned");
        f.put = Ok(false);
        f.spawn = ls4_end("spawn", Some(0), vec![NOT_SPAWNED.to_string()]);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "failed", "The new Enemy_C_MoblinClub was not made: Link is in a scene");
        assert!(f.now() < SWAP_WAIT, "{:?}", f.now());
        gone(&f);
    }

    #[test]
    fn bug_a_save_while_the_worker_waits_is_waited_for_before_the_spawn() {
        let f: Arc<Fake> = Arc::new(alive("save-waits").on("put", 1, Ev::Line(SERVED)).on("put", 1, Ev::Wrote).on("put", 1, Ev::Line(SUMMARY)).on("put", 3, Ev::Line(SERVED)).on("put", 3, Ev::Line(SUMMARY)).on("spawn", 1, Ev::Line(LOADED)));
        let t: Try = tried(&f);
        is(&run(&t, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "served", "summary", "served", "summary", "spawn", "loaded"]);
        assert_eq!(t.0.kept().pending, None);
        gone(&f);
    }

    #[test]
    fn bug_a_crashed_run_beside_the_live_one_is_not_the_one_swapped() {
        let f: Fake = alive("crashed");
        let dead: PB = f.sitting.join("runs").join("run-zx41k2q");
        fs::create_dir_all(&dead).unwrap();
        fs::write(dead.join("manifest.json"), r#"{"pid": 7, "started_at": "2026-12-17T05:00:00Z"}"#).unwrap();
        fs::write(dead.join("log.txt"), "[hos host] booted\n").unwrap();
        let mut f: Fake = f;
        f.put = Ok(false);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "spawn"]);
        gone(&f);
    }

    #[test]
    fn bug_a_try_right_after_a_save_spawns_before_the_game_took_the_saved_fight() {
        let mut f: Fake = alive("after-save");
        f.put = Ok(false);
        let f: Arc<Fake> = Arc::new(f.on("put", 1, Ev::Line(SERVED)).on("put", 1, Ev::Line(SUMMARY)).on("spawn", 1, Ev::Line(LOADED)));
        let t: Try = tried(&f);
        t.0.refresh();
        t.wrote(t.mark());
        is(&run(&t, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "served", "summary", "spawn", "loaded"]);
        let f2: Arc<Fake> = Arc::new({
            let mut g: Fake = alive("after-save-came");
            g.put = Ok(false);
            g.on("spawn", 1, Ev::Line(LOADED))
        });
        let t: Try = tried(&f2);
        t.0.refresh();
        t.wrote(t.mark());
        f2.apply(Ev::Line(SERVED));
        f2.apply(Ev::Line(SUMMARY));
        is(&run(&t, false), "done", DONE);
        assert_eq!(f2.done(), ["served", "summary", "kill", "put", "spawn", "loaded"]);
        assert!(f2.now() < Dur::from_secs(2));
        gone(&f);
        gone(&f2);
    }

    #[test]
    fn feat_a_held_file_asks_for_a_restart_and_spawns_nothing() {
        let f: Arc<Fake> = Arc::new(alive("held").on("put", 1, Ev::Line(HELD_LINE)));
        is(&press(&f, false), "restart", HELD);
        assert_eq!(f.done(), ["kill", "put", "summary"]);
        gone(&f);
    }

    #[test]
    fn feat_a_served_line_that_never_comes_asks_for_a_restart_after_15_seconds() {
        let f: Arc<Fake> = Arc::new(alive("late"));
        is(&press(&f, false), "restart", LATE_SERVED);
        assert_eq!(f.done(), ["kill", "put"]);
        assert!(f.now() >= SWAP_WAIT && f.now() < SWAP_WAIT + Dur::from_secs(2), "{:?}", f.now());
        gone(&f);
    }

    #[test]
    fn feat_a_fight_past_the_kept_room_asks_for_a_restart() {
        let mut f: Fake = alive("no-room");
        f.put = Err(NO_ROOM.to_string());
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "restart", &format!("{NO_ROOM}: {PRESS_RESTART}"));
        assert_eq!(f.done(), ["kill", "put"]);
        gone(&f);
    }

    #[test]
    fn feat_a_failed_kill_writes_and_spawns_nothing() {
        let mut f: Fake = alive("kill");
        f.kill = ls4_end("raw", Some(2), vec!["ls4ctl: no answer from the game".to_string(), String::new()]);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "failed", "The Enemy_C_MoblinClub instances in the game were not removed, so no new one was made: ls4ctl raw ended with code 2: ls4ctl: no answer from the game");
        assert_eq!(f.done(), ["kill"]);
        gone(&f);
    }

    #[test]
    fn bug_a_kill_the_tool_says_was_not_applied_writes_and_spawns_nothing() {
        let mut f: Fake = alive("not-killed");
        f.kill = ls4_end("raw", Some(0), vec!["[kit] kill_all".to_string(), NOT_KILLED.to_string()]);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "failed", "The Enemy_C_MoblinClub instances in the game were not removed, so no new one was made: 1 of 1 not killed: busy");
        assert_eq!(f.done(), ["kill"]);
        gone(&f);
    }

    #[test]
    fn feat_a_kill_that_found_no_club_moblin_goes_on_to_spawn_one() {
        let mut f: Fake = alive("none-found");
        f.put = Ok(false);
        f.kill = Ok(vec![NONE_FOUND.to_string()]);
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "spawn"]);
        let mut silent: Fake = alive("kill-silent");
        silent.kill = Ok(vec!["done".to_string()]);
        let silent: Arc<Fake> = Arc::new(silent);
        assert_eq!(press(&silent, false).get("state"), Some(&Json::Str("failed".to_string())));
        assert_eq!(silent.done(), ["kill"]);
        gone(&f);
        gone(&silent);
    }

    #[test]
    fn bug_a_worker_that_panics_frees_the_button_and_says_so() {
        let mut f: Fake = alive("panics");
        f.panics = true;
        let f: Arc<Fake> = Arc::new(f);
        let t: Try = tried(&f);
        is(&run(&t, false), "failed", FAULT);
        assert!(t.claim());
        gone(&f);
    }

    #[test]
    fn feat_the_game_closing_while_waiting_goes_back_to_idle_and_spawns_nothing() {
        let f: Arc<Fake> = Arc::new(alive("closes").on("put", 2, Ev::Status(nobody())));
        is(&press(&f, false), "idle", CLOSED_WAITING);
        assert_eq!(f.done(), ["kill", "put"]);
        gone(&f);
    }

    #[test]
    fn feat_another_sitting_is_never_touched() {
        let f: Fake = Fake::new("other", nobody());
        let o: Json = f.ours(true).with("hid", Json::Str("h3".to_string()));
        f.set(o);
        let f: Arc<Fake> = Arc::new(f);
        let text: &str = "Another sitting, h3, is open: Try in game touches nothing until it ends.";
        is(&press(&f, false), "other", text);
        is(&press(&f, true), "other", text);
        assert_eq!(*f.calls.lock().unwrap(), ["status", "status"]);
        gone(&f);
    }

    #[test]
    fn feat_two_presses_at_once_get_one_worker() {
        let f: Arc<Fake> = Arc::new(Fake::new("two", nobody()));
        let t: Try = tried(&f);
        let t2: Try = t.clone();
        assert!(t.claim());
        assert!(!t2.claim());
        t.release();
        assert!(t2.claim());
        gone(&f);
    }

    #[test]
    fn feat_restart_closes_our_game_and_starts_it_again() {
        let f: Fake = alive("restart");
        let o: Json = f.ours(true);
        let f: Arc<Fake> = Arc::new(f.on("stop", 1, Ev::Status(nobody())).on("launch", 1, Ev::Status(o)).on("launch", 2, Ev::Line(LOADED)));
        is(&press(&f, true), "done", DONE_FIRST);
        assert_eq!(f.done(), ["games", "stop h9", "games", "reserve", "launch", "loaded"]);
        gone(&f);
    }

    #[test]
    fn bug_restart_stops_only_our_sitting_and_says_the_launchers_refusal() {
        let mut f: Fake = alive("restart-refused");
        f.stop = Err("REFUSED: the active sitting is h3, not h9".to_string());
        let f: Arc<Fake> = Arc::new(f);
        is(&press(&f, true), "failed", "The game was not closed: REFUSED: the active sitting is h3, not h9");
        assert_eq!(f.done(), ["games", "stop h9"]);
        gone(&f);
    }

    #[test]
    fn feat_a_game_that_does_not_close_within_a_minute_is_not_started_again() {
        let f: Arc<Fake> = Arc::new(alive("stop-late"));
        is(&press(&f, true), "failed", LATE_STOP);
        assert_eq!(f.done(), ["games", "stop h9"]);
        assert!(f.now() >= STOP_WAIT && f.now() < STOP_WAIT + Dur::from_secs(2), "{:?}", f.now());
        gone(&f);
    }

    #[test]
    fn feat_the_first_start_asks_for_a_restart_after_3_minutes_without_his_pack() {
        let f: Fake = Fake::new("start-late", nobody());
        let o: Json = f.ours(true);
        let f: Arc<Fake> = Arc::new(f.on("launch", 1, Ev::Status(o)));
        is(&press(&f, false), "restart", LATE_START);
        assert_eq!(f.done(), ["games", "reserve", "launch"]);
        assert!(f.now() >= START_WAIT && f.now() < START_WAIT + Dur::from_secs(2), "{:?}", f.now());
        gone(&f);
    }

    #[test]
    fn bug_a_press_while_a_test_game_runs_starts_nothing() {
        let run: &'static str = r#"{"live": [5, 6], "runs": [{"name": "t1", "test": "x", "pids": [5, 6]}], "other": []}"#;
        let user: &'static str = r#"{"live": [9], "runs": [], "other": [9]}"#;
        for g in [run, user] {
            let f: Arc<Fake> = Arc::new(Fake::new("test-game", nobody()));
            *f.games.lock().unwrap() = Ok(jn::parse(g).unwrap());
            is(&press(&f, false), "other", TEST_OPEN);
            assert_eq!(f.done(), ["games"], "{g}");
            gone(&f);
        }
        for (g, why) in [(Ok(jn::parse(r#"{"live": [], "runs": [], "other": [], "error": "OSError: no list"}"#).unwrap()), "The game's state could not be read: spinup.py --v4-live: OSError: no list"), (Err("spinup.py can't be started (gone)".to_string()), "The game's state could not be read: spinup.py can't be started (gone)")] {
            let f: Arc<Fake> = Arc::new(Fake::new("test-game-unread", nobody()));
            *f.games.lock().unwrap() = g;
            is(&press(&f, false), "failed", why);
            assert_eq!(f.done(), ["games"]);
            gone(&f);
        }
        let f: Arc<Fake> = Arc::new(alive("test-game-restart"));
        *f.games.lock().unwrap() = Ok(jn::parse(run).unwrap());
        is(&press(&f, true), "other", TEST_OPEN);
        assert_eq!(f.done(), ["games"]);
        gone(&f);
    }

    #[test]
    fn bug_restart_counts_our_closing_game_as_ours_and_a_new_one_as_a_test_game() {
        let closing: &'static str = r#"{"live": [11, 12], "runs": [], "other": [11, 12]}"#;
        let new: &'static str = r#"{"live": [11, 12, 13], "runs": [], "other": [11, 12, 13]}"#;
        for (after, st, text, done) in [(closing, "done", DONE_FIRST, vec!["games", "stop h9", "games", "reserve", "launch", "loaded"]), (new, "other", TEST_OPEN, vec!["games", "stop h9", "games"])] {
            let f: Fake = alive("restart-games");
            *f.games.lock().unwrap() = Ok(jn::parse(closing).unwrap());
            let o: Json = f.ours(true);
            let f: Arc<Fake> = Arc::new(f.on("stop", 0, Ev::Games(after)).on("stop", 1, Ev::Status(nobody())).on("launch", 1, Ev::Status(o)).on("launch", 2, Ev::Line(LOADED)));
            is(&press(&f, true), st, text);
            assert_eq!(f.done(), done);
            gone(&f);
        }
    }

    #[test]
    fn feat_a_launcher_refusal_is_said_in_the_text() {
        let f: Arc<Fake> = Arc::new(Fake::new("refused", nobody()).on("launch", 0, Ev::End("REFUSED: mode is stop; switch to full-auto before launching")));
        is(&press(&f, false), "failed", "The game was not started: REFUSED: mode is stop; switch to full-auto before launching");
        assert_eq!(f.done(), ["games", "reserve", "launch"]);
        gone(&f);
    }

    #[test]
    fn bug_a_launcher_that_ends_ok_while_starting_says_the_game_was_closed() {
        let f: Arc<Fake> = Arc::new(Fake::new("closed-early", nobody()).on("launch", 1, Ev::Closed));
        is(&press(&f, false), "idle", CLOSED_EARLY);
        let said: &str = "{\n \"ok\": true,\n \"status\": \"ended\",\n \"error\": \"\"\n}\n";
        assert_eq!(outcome(said), Ok(()));
        assert_eq!(outcome("starting\n{\n \"ok\": false,\n \"error\": \"REFUSED: x\"\n}\n"), Err("REFUSED: x".to_string()));
        assert_eq!(outcome("Traceback\nValueError: y\n"), Err("ValueError: y".to_string()));
        gone(&f);
    }

    #[test]
    fn bug_a_stale_sitting_of_ours_is_idle_and_a_press_starts_the_game() {
        let f: Fake = Fake::new("stale", nobody());
        let (dead, up): (Json, Json) = (f.ours(false), f.ours(true));
        f.set(dead.clone());
        let f: Arc<Fake> = Arc::new(f.on("launch", 1, Ev::Status(up)).on("launch", 2, Ev::Line(LOADED)));
        let t: Try = tried(&f);
        t.0.refresh();
        is(&In::json(&t.0.kept()), "idle", IDLE);
        assert!(!t.open());
        is(&run(&t, false), "done", DONE_FIRST);
        assert_eq!(f.done(), ["games", "reserve", "launch", "loaded"]);
        for w in LIVE {
            f.set(dead.clone().with("status", Json::Str(w.to_string())));
            t.0.refresh();
            is(&In::json(&t.0.kept()), "starting", STARTING);
        }
        gone(&f);
    }

    #[test]
    fn feat_a_status_change_right_before_the_kill_or_the_spawn_stops_the_swap() {
        for (n, done) in [(2, vec![]), (3, vec!["kill", "put"])] {
            let mut f: Fake = alive("recheck");
            f.put = Ok(false);
            let f: Arc<Fake> = Arc::new(f.at_status(n, Ev::Status(nobody())));
            is(&press(&f, false), "idle", CLOSED_WAITING);
            assert_eq!(f.done(), done, "status call {n}");
            gone(&f);
        }
    }

    #[test]
    fn feat_a_status_that_cannot_be_read_fails_the_press_and_is_replaced_once_it_reads() {
        let f: Arc<Fake> = Arc::new(alive("unread").at_status(1, Ev::Unread("the launcher's status answer is not JSON: x")));
        let t: Try = tried(&f);
        is(&run(&t, false), "failed", "The game's state could not be read: the launcher's status answer is not JSON: x");
        assert!(f.done().is_empty());
        let p: Arc<Fake> = Arc::new(alive("unread-poll").at_status(1, Ev::Unread("x")));
        let t: Try = tried(&p);
        t.0.refresh();
        is(&In::json(&t.0.kept()), "failed", "The game's state could not be read: x");
        p.set(p.ours(true));
        t.0.refresh();
        is(&In::json(&t.0.kept()), "open", OPEN);
        gone(&f);
        gone(&p);
    }

    #[test]
    fn bug_a_failed_swap_stays_until_the_next_press_or_the_game_closes() {
        let mut f: Fake = alive("failed-stays");
        f.kill = ls4_end("raw", Some(2), vec!["ls4ctl: no answer from the game".to_string()]);
        let f: Arc<Fake> = Arc::new(f);
        let t: Try = tried(&f);
        t.0.refresh();
        let said: Json = run(&t, false);
        assert_eq!(said.get("state"), Some(&Json::Str("failed".to_string())));
        t.0.refresh();
        assert_eq!(In::json(&t.0.kept()), said);
        f.set(nobody());
        t.0.refresh();
        is(&In::json(&t.0.kept()), "idle", CLOSED);
        let g: Arc<Fake> = Arc::new(Fake::new("failed-no-game", nobody()).on("launch", 0, Ev::End("REFUSED: x")));
        let t: Try = tried(&g);
        t.0.refresh();
        let said: Json = run(&t, false);
        t.0.refresh();
        assert_eq!(In::json(&t.0.kept()), said);
        gone(&f);
        gone(&g);
    }

    #[test]
    fn bug_a_save_during_a_try_is_the_fight_the_worker_puts() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let m: PB = crate::fight_mod::tests::fixture("try-saved", &g);
        let d: PB = crate::fight::tests::data("try-saved");
        let saved: PB = crate::fight::file(&d);
        fs::write(&saved, crate::fight::tests::changed().to_string()).unwrap();
        let real: Real = Real::new(PB::new(), m.clone());
        assert_eq!(real.put(&g, &Selection { file: saved.clone(), paused: None }), Ok(true));
        let now: ootrr_core::fight::recipe::Recipe = rc::parse(&fs::read_to_string(&saved).unwrap()).unwrap();
        assert_eq!(crate::fight_mod::put(&m, &g, &now).map(|x| x.1).map_err(|e| e.to_string()), Ok(false));
        let _ = fs::remove_dir_all(&m);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_the_kept_state_follows_the_game_between_presses() {
        let f: Arc<Fake> = Arc::new(alive("between"));
        let t: Try = tried(&f);
        is(&In::json(&t.0.kept()), "idle", LOOKING);
        t.0.refresh();
        is(&In::json(&t.0.kept()), "open", OPEN);
        assert_eq!(t.mark().map(|m| m.0), Some(f.log.clone()));
        assert!(t.open());
        t.0.set((St::Done, DONE.to_string()));
        t.0.refresh();
        is(&In::json(&t.0.kept()), "done", DONE);
        f.set(nobody());
        t.0.refresh();
        is(&In::json(&t.0.kept()), "idle", CLOSED);
        assert_eq!(t.mark(), None);
        assert!(!t.open());
        t.0.refresh();
        is(&In::json(&t.0.kept()), "idle", IDLE);
        gone(&f);
    }

    pub fn settle(f: &Fake, t: &Try, calls: usize) {
        for _ in 0..200 {
            let k: MG<Kept> = t.0.kept();
            if !k.busy && !k.polling && f.calls.lock().unwrap().len() >= calls {
                return;
            }
            drop(k);
            thread::sleep(Dur::from_millis(10));
        }
        panic!("the worker did not end: {:?}", f.calls.lock().unwrap());
    }

    #[test]
    fn feat_a_page_that_asks_often_reads_the_game_at_most_every_2_seconds() {
        let f: Arc<Fake> = Arc::new(alive("poll"));
        let t: Try = tried(&f);
        is(&t.get(), "idle", LOOKING);
        settle(&f, &t, 1);
        is(&t.get(), "open", OPEN);
        is(&t.get(), "open", OPEN);
        assert_eq!(*f.calls.lock().unwrap(), ["status"]);
        f.sleep(POLL);
        t.get();
        settle(&f, &t, 2);
        assert_eq!(*f.calls.lock().unwrap(), ["status", "status"]);
        gone(&f);
    }

    #[test]
    fn feat_the_log_is_read_on_from_its_offset_and_a_cut_log_starts_again() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-fight-try-tail-{}.txt", std::process::id()));
        fs::write(&d, "a\nb").unwrap();
        let mut t: Tail = Tail { path: d.clone(), off: 0 };
        assert_eq!(t.lines(), ["a"]);
        fs::write(&d, "a\nb\u{e9}c\n").unwrap();
        assert_eq!(t.lines(), ["b\u{e9}c"]);
        fs::write(&d, b"x\xff\n").unwrap();
        assert_eq!(t.lines(), ["x\u{fffd}"]);
        let _ = fs::remove_file(&d);
    }

    #[test]
    fn feat_the_launchers_lines_are_read() {
        assert!(loaded(LOADED, ENEMY) && !loaded(SERVED, ENEMY));
        assert!(served(SERVED, ENEMY) && !served(SUMMARY, ENEMY));
        assert_eq!((held(SUMMARY), held(HELD_LINE), held(RESTART_NOTE)), (Some(0), Some(1), None));
    }

    #[test]
    fn bug_served_anew_succeeds_even_when_unrelated_files_are_held() {
        let f: Arc<Fake> = Arc::new(alive("served-and-held").on("put", 1, Ev::Line(SERVED)).on("put", 2, Ev::Line(HELD_LINE)).on("spawn", 1, Ev::Line(LOADED)));
        is(&press(&f, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "served", "summary", "spawn", "loaded"]);
        gone(&f);
    }

    #[test]
    fn bug_try_in_game_kills_reloads_and_spawns_a_non_moblin_custom_enemy() {
        const OCTO: &str = "Enemy_C_BigOcto";
        const OCTO_SERVED: &str = "[hos host] mods: hot reload: Pack/Actor/Enemy_C_BigOcto.pack.zs changed: served anew from its next load";
        const OCTO_LOADED: &str = r"[hos ARes Loading 0] mods: Pack/Actor/Enemy_C_BigOcto.pack.zs <- C:\m\Enemy_C_BigOcto.pack.zs";
        const OCTO_APPEARED: &str = r#"{"applied": true, "key": "o1", "spawned": "Enemy_C_BigOcto", "appeared": true, "detail": "applied", "ok": true}"#;
        const OCTO_NOT_SPAWNED: &str = r#"{"applied": false, "why": "Link is in a scene", "spawned": "Enemy_C_BigOcto", "appeared": false, "detail": "Link is in a scene", "ok": true}"#;
        let mut f: Fake = alive("non-moblin");
        f.enemy = OCTO.to_string();
        f.spawn = Ok(vec![OCTO_APPEARED.to_string()]);
        let f: Arc<Fake> = Arc::new(f.on("put", 1, Ev::Line(SERVED)).on("put", 1, Ev::Line(SUMMARY)).on("put", 2, Ev::Line(OCTO_SERVED)).on("put", 2, Ev::Line(SUMMARY)).on("spawn", 1, Ev::Line(OCTO_LOADED)));
        let t: Try = tried(&f);
        is(&run_enemy(&t, OCTO, false), "done", DONE);
        assert_eq!(f.done(), ["kill", "put", "note", "summary", "served", "summary", "spawn", "loaded"]);
        let args: Vec<Vec<String>> = f.ls4_args.lock().unwrap().clone();
        assert_eq!(args.len(), 2);
        assert_eq!(args[0][0], "raw");
        let kjson: Json = jn::parse(&args[0][1]).unwrap();
        assert_eq!(kjson.get("cmd").and_then(Json::as_str), Some("kill_all"));
        assert_eq!(kjson.get("type").and_then(Json::as_str), Some(OCTO));
        assert_eq!(kjson.get("respawn").and_then(Json::as_bool), Some(false));
        assert_eq!(args[1], ["spawn", OCTO, "--dist", "9", "--json"]);
        gone(&f);

        let mut f2: Fake = alive("non-moblin-fail");
        f2.enemy = OCTO.to_string();
        f2.put = Ok(false);
        f2.spawn = ls4_end("spawn", Some(0), vec![OCTO_NOT_SPAWNED.to_string()]);
        let f2: Arc<Fake> = Arc::new(f2);
        let t2: Try = tried(&f2);
        is(&run_enemy(&t2, OCTO, false), "failed", "The new Enemy_C_BigOcto was not made: Link is in a scene");
        gone(&f2);
    }

    #[test]
    fn bug_first_press_spawns_selected_enemy_when_control_bridge_is_ready() {
        const OCTO: &str = "Enemy_C_BigOcto";
        const CTL_UP: &str = "[hos host] control: on at longshot-control-testpipe";
        const OCTO_APPEARED: &str = r#"{"applied": true, "key": "o1", "spawned": "Enemy_C_BigOcto", "appeared": true, "detail": "applied", "ok": true}"#;
        let mut f: Fake = Fake::new("first-spawn", nobody());
        f.enemy = OCTO.to_string();
        f.spawn = Ok(vec![OCTO_APPEARED.to_string()]);
        let o: Json = f.ours(true);
        let f: Arc<Fake> = Arc::new(f.on("launch", 1, Ev::Status(o)).on("launch", 2, Ev::Line(CTL_UP)));
        let t: Try = tried(&f);
        is(&run_enemy(&t, OCTO, false), "done", DONE_FIRST);
        let args: Vec<Vec<String>> = f.ls4_args.lock().unwrap().clone();
        assert_eq!(args.len(), 1);
        assert_eq!(args[0], ["spawn", OCTO, "--dist", "9", "--json"]);
        gone(&f);
    }
}
