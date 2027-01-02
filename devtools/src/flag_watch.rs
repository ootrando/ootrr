use std::collections::{BTreeMap as BM, BTreeSet as BS, HashMap as HM, VecDeque as VD};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write as W};
use std::net::{SocketAddr, TcpStream};
use std::path::Path as P;
use std::process::{Child, ChildStdout, Command as Cmd, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration as Dur, Instant as Inst, SystemTime, UNIX_EPOCH};

use ootrr_core::json::{self, Json};

use crate::graph_live::{Group, Groups, Listed, Live, Reader, Step, active};

pub const MAX_WANT: usize = 64;
const KEPT: usize = 4000;
const SENT: usize = 1000;
const EVERY: i64 = 6;
const IDLE: Dur = Dur::from_secs(180);
const GRAPH_IDLE: Dur = Dur::from_secs(10);
const BEAT: Dur = Dur::from_millis(10);
const DRAIN: usize = 32;
const PLUGS: usize = 256;
const RETRY: Dur = Dur::from_secs(5);
const SLICE: Dur = Dur::from_millis(500);
const REPLY: Dur = Dur::from_secs(20);
const BACK: Dur = Dur::from_secs(60);
const SERVING: &str = "mod mcp: serving MCP on ";
const REFUSED: &str = "the game refused";

const HOST_PY: &str = r##"import os, subprocess, sys, threading
sys.path.insert(0, sys.argv[1])
import sitecfg
exe = sitecfg.v4_mcp_builder()
if not os.path.isfile(exe):
    print("no Longshot builder with the HTTP server was found", flush=True)
    sys.exit(1)
p = subprocess.Popen([exe, "mod", "mcp", "--http", "127.0.0.1:0", "--socket", sys.argv[2]], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, encoding="utf-8", errors="replace", creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
up = threading.Event()
def late():
    if not up.wait(30):
        p.kill()
def pump():
    for line in p.stderr:
        if "serving MCP on" in line:
            up.set()
        print(line.rstrip(), flush=True)
    os._exit(1)
threading.Thread(target=late, daemon=True).start()
threading.Thread(target=pump, daemon=True).start()
sys.stdin.read()
p.kill()
"##;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Off,
    Starting,
    On,
    Failed,
}

struct Change {
    seq: u64,
    t: i64,
    hex: String,
    old: Json,
    new: Json,
    map: Json,
    pos: Json,
    event: Json,
}

struct Asked {
    id: String,
    group: Group,
    maps: Vec<String>,
    at: Inst,
    live: Live,
}

struct Book {
    run: u64,
    pid: Option<u32>,
    state: State,
    why: String,
    ended: Option<Inst>,
    closed: Option<Inst>,
    asked: Option<Inst>,
    seq: u64,
    missed: i64,
    log: VD<Change>,
    values: BM<String, Json>,
    base: BM<String, Json>,
    want: Vec<String>,
    map: Option<String>,
    graph: Option<Asked>,
    graph_run: u64,
    active_at: Option<Inst>,
    seen: Option<Seen>,
}

struct Seen {
    map: String,
    list: Listed,
    at: Inst,
}

type Wanted = (Vec<String>, Option<(String, Vec<String>)>, bool);

#[derive(Clone)]
pub struct Watcher {
    book: Arc<Mutex<Book>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_millis()).ok()).unwrap_or(0)
}

pub fn want_of(text: &str) -> Vec<String> {
    let ok = |s: &&str| s.len() == 10 && s.starts_with("0x") && s[2..].bytes().all(|b| b.is_ascii_hexdigit());
    let mut v: Vec<String> = text.split(',').map(str::trim).filter(|s| s.is_ascii()).filter(ok).map(str::to_ascii_lowercase).collect();
    v.sort();
    v.dedup();
    v.truncate(MAX_WANT);
    v
}

impl Default for Watcher {
    fn default() -> Watcher {
        Watcher { book: Arc::new(Mutex::new(Book { run: 0, pid: None, state: State::Off, why: String::new(), ended: None, closed: None, asked: None, seq: 0, missed: 0, log: VD::new(), values: BM::new(), base: BM::new(), want: Vec::new(), map: None, graph: None, graph_run: 0, active_at: None, seen: None })) }
    }
}

impl Book {
    fn take(&mut self, game: &Json, t: i64, side: bool) {
        if let Some(m) = game.get("map").and_then(Json::as_str) {
            if self.map.as_deref() != Some(m) {
                self.seen = None;
            }
            self.map = Some(m.to_string());
        }
        if let Some(all) = game.get("flags").and_then(Json::as_obj) {
            for (k, v) in all {
                let hex: String = k.to_ascii_lowercase();
                if !side || !self.base.contains_key(&hex) {
                    self.base.insert(hex.clone(), v.clone());
                }
                self.values.insert(hex, v.clone());
            }
        }
        if let Some(all) = game.get("changed").and_then(Json::as_obj) {
            let of = |k: &str| game.get(k).cloned().unwrap_or(Json::Null);
            for (k, v) in all {
                let hex: String = k.to_ascii_lowercase();
                let old: Json = self.base.insert(hex.clone(), v.clone()).unwrap_or(Json::Null);
                self.values.insert(hex.clone(), v.clone());
                self.seq += 1;
                self.log.push_back(Change { seq: self.seq, t, hex, old, new: v.clone(), map: of("map"), pos: of("pos"), event: of("event") });
            }
            while self.log.len() > KEPT {
                self.log.pop_front();
            }
        }
        self.missed += game.get("more").and_then(Json::as_i64).unwrap_or(0);
    }

    fn told(&self, since: u64) -> Json {
        let since: u64 = if since > self.seq { 0 } else { since };
        let fresh: Vec<&Change> = self.log.iter().filter(|c| c.seq > since).collect();
        let skip: usize = fresh.len().saturating_sub(SENT);
        let changes: Vec<Json> = fresh[skip..]
            .iter()
            .map(|c| {
                Json::obj()
                    .with("seq", Json::Int(c.seq as i64))
                    .with("t", Json::Int(c.t))
                    .with("hex", c.hex.as_str().into())
                    .with("old", c.old.clone())
                    .with("new", c.new.clone())
                    .with("map", c.map.clone())
                    .with("pos", c.pos.clone())
                    .with("event", c.event.clone())
            })
            .collect();
        let mut values: Json = Json::obj();
        for k in &self.want {
            if let Some(v) = self.values.get(k) {
                values.put(k, v.clone());
            }
        }
        let (state, why): (&str, &str) = self.word();
        Json::obj()
            .with("state", state.into())
            .with("why", why.into())
            .with("pid", self.pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("run", Json::Int(self.run as i64))
            .with("seq", Json::Int(self.seq as i64))
            .with("missed", Json::Int(self.missed))
            .with("changes", Json::Arr(changes))
            .with("values", values)
    }

    fn word(&self) -> (&'static str, &str) {
        let state: &'static str = match self.state {
            _ if self.restarting() => "restarting",
            State::Off => "off",
            State::Starting => "starting",
            State::On => "on",
            State::Failed => "failed",
        };
        (state, if self.restarting() { "game restarting" } else { &self.why })
    }

    fn graph_told(&self, since: u64) -> Json {
        let (state, why): (&str, &str) = self.word();
        let mut j: Json = match &self.graph {
            Some(a) => a.live.json(&a.group, since),
            None => Live::default().json(&Group::default(), since),
        };
        let on: bool = self.graph.as_ref().is_some_and(|a| self.map.as_ref().is_some_and(|m| a.maps.contains(m)));
        j.put("state", state.into());
        j.put("why", why.into());
        j.put("pid", self.pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null));
        j.put("run", Json::Int(self.graph_run as i64));
        j.put("map", self.map.as_deref().map(Json::from).unwrap_or(Json::Null));
        j.put("on_map", on.into());
        j
    }

    fn active_told(&self, on: Option<(&str, &Groups)>) -> Json {
        let (state, why): (&str, &str) = self.word();
        let seen: Option<&Seen> = self.seen.as_ref().filter(|s| self.map.as_deref() == Some(s.map.as_str()));
        let groups: Vec<Json> = match (seen, on) {
            (Some(s), Some((m, g))) if m == s.map => active(g, &s.list, &self.last_changes()),
            _ => Vec::new(),
        };
        Json::obj()
            .with("state", state.into())
            .with("why", why.into())
            .with("pid", self.pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("map", self.map.as_deref().map(Json::from).unwrap_or(Json::Null))
            .with("listed", seen.is_some().into())
            .with("capped", seen.is_some_and(|s| s.list.capped).into())
            .with("groups", Json::Arr(groups))
    }

    fn last_changes(&self) -> HM<u32, i64> {
        let mut out: HM<u32, i64> = HM::new();
        for c in &self.log {
            if let Some(h) = c.hex.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()) {
                out.insert(h, c.t);
            }
        }
        out
    }

    fn graph_flags(&mut self, game: &Json, t: i64) {
        let Some(a) = self.graph.as_mut() else {
            return;
        };
        for (k, v) in game.get("flags").and_then(Json::as_obj).unwrap_or(&[]) {
            if let Some(h) = k.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()) {
                a.live.flag(&a.group, h, v, t);
            }
        }
    }

    fn restarting(&self) -> bool {
        self.state != State::On && self.closed.is_some_and(|t| t.elapsed() < BACK)
    }

    fn start(&mut self, pid: u32) -> Option<u64> {
        let same: bool = self.pid == Some(pid);
        let busy: bool = same && matches!(self.state, State::Starting | State::On);
        let soon: bool = same && self.state == State::Failed && self.ended.is_some_and(|t| t.elapsed() < RETRY);
        if busy || soon {
            return None;
        }
        if !same {
            self.log.clear();
            self.missed = 0;
        }
        self.values.clear();
        self.base.clear();
        self.map = None;
        self.seen = None;
        if let Some(a) = self.graph.as_mut() {
            a.live = Live::default();
        }
        self.graph_run += 1;
        self.run += 1;
        self.pid = Some(pid);
        self.state = State::Starting;
        self.why = String::new();
        Some(self.run)
    }

    fn followed(&mut self, run: u64) {
        if self.run == run {
            self.state = State::On;
        }
    }

    fn ended(&mut self, run: u64, got: Result<(), String>) {
        if self.run == run {
            if self.state == State::On && got.is_err() {
                self.closed = Some(Inst::now());
            }
            self.ended = Some(Inst::now());
            self.state = if got.is_ok() { State::Off } else { State::Failed };
            self.why = got.err().unwrap_or_default();
        }
    }
}

impl Watcher {
    pub fn ask(&self, tools: &P, pid: u32, pipe: &str, want: Vec<String>, since: u64) -> Json {
        self.go(tools, pid, pipe, |b| {
            b.asked = Some(Inst::now());
            b.want = want;
            b.told(since)
        })
    }

    pub fn ask_graph(&self, tools: &P, pid: u32, pipe: &str, since: u64) -> Json {
        self.go(tools, pid, pipe, |b| {
            if let Some(a) = b.graph.as_mut() {
                a.at = Inst::now();
            }
            b.graph_told(since)
        })
    }

    pub fn ask_active(&self, tools: &P, pid: u32, pipe: &str, on: Option<(&str, &Groups)>) -> Json {
        self.go(tools, pid, pipe, |b| {
            b.active_at = Some(Inst::now());
            b.active_told(on)
        })
    }

    pub fn active_idle(&self, why: &str) -> Json {
        self.off(why, |b| b.active_told(None))
    }

    pub fn game_map(&self) -> Option<String> {
        lock(&self.book).map.clone()
    }

    pub fn graph_is(&self, id: &str) -> bool {
        lock(&self.book).graph.as_ref().is_some_and(|a| a.id == id)
    }

    pub fn set_graph(&self, id: &str, group: Group, maps: Vec<String>) {
        let mut b: MutexGuard<Book> = lock(&self.book);
        b.graph = Some(Asked { id: id.to_string(), group, maps, at: Inst::now(), live: Live::default() });
        b.graph_run += 1;
    }

    fn go(&self, tools: &P, pid: u32, pipe: &str, f: impl FnOnce(&mut Book) -> Json) -> Json {
        let mut b: MutexGuard<Book> = lock(&self.book);
        if let Some(run) = b.start(pid) {
            let (me, core, pipe): (Watcher, String, String) = (self.clone(), tools.join("tools").join("core").to_string_lossy().into_owned(), pipe.to_string());
            thread::spawn(move || {
                let got: Result<(), String> = me.follow(run, &core, &pipe);
                lock(&me.book).ended(run, got);
            });
        }
        f(&mut b)
    }

    pub fn idle(&self, why: &str, since: u64) -> Json {
        self.off(why, |b| b.told(since))
    }

    pub fn graph_idle(&self, why: &str, since: u64) -> Json {
        self.off(why, |b| b.graph_told(since))
    }

    fn off(&self, why: &str, f: impl FnOnce(&Book) -> Json) -> Json {
        let b: MutexGuard<Book> = lock(&self.book);
        let mut j: Json = f(&b);
        if !b.restarting() {
            j.put("state", "off".into());
            j.put("why", why.into());
        }
        j
    }

    fn wanted(&self, run: u64) -> Option<Wanted> {
        let b: MutexGuard<Book> = lock(&self.book);
        let flags: bool = b.asked.is_some_and(|t| t.elapsed() < IDLE);
        let graph: Option<(String, Vec<String>)> = b.graph.as_ref().filter(|a| a.at.elapsed() < GRAPH_IDLE).map(|a| (a.id.clone(), a.group.hexes()));
        let listing: bool = b.active_at.is_some_and(|t| t.elapsed() < GRAPH_IDLE);
        (b.run == run && (flags || graph.is_some() || listing)).then(|| (if flags { b.want.clone() } else { Vec::new() }, graph, listing))
    }

    fn on_graph(&self, run: u64, id: &str, f: impl FnOnce(&mut Asked)) {
        let mut b: MutexGuard<Book> = lock(&self.book);
        if b.run == run {
            if let Some(a) = b.graph.as_mut().filter(|a| a.id == id) {
                f(a);
            }
        }
    }

    fn give(b: &mut Book, rd: &mut Reader, l: &Listed, at: Inst) {
        match b.graph.as_mut().filter(|a| a.id == rd.id) {
            Some(a) => {
                let present: BS<String> = rd.listed(&a.group, l, at);
                a.live.keep(&a.group, &present);
            }
            None => {
                rd.listed(&Group::default(), l, at);
            }
        }
    }

    fn reader(&self, run: u64, id: &str) -> Reader {
        let mut rd: Reader = Reader::new(id);
        let mut g: MutexGuard<Book> = lock(&self.book);
        let b: &mut Book = &mut g;
        if let Some(s) = b.seen.take() {
            if b.run == run && b.map.as_deref() == Some(s.map.as_str()) {
                rd.on_map(&s.map);
                Watcher::give(b, &mut rd, &s.list, s.at);
            }
            b.seen = Some(s);
        }
        rd
    }

    fn read_step(&self, run: u64, s: &mut Session, rd: &mut Reader) -> Result<(), String> {
        let map: Option<String> = lock(&self.book).map.clone();
        let id: String = rd.id.clone();
        match rd.next(map.as_deref(), Inst::now()) {
            Step::Wait => {}
            Step::List => {
                let got: Json = match s.tool("actor", Json::obj().with("op", "list".into()).with("limit", Json::Int(1024))) {
                    Ok(d) => d.get("result").cloned().unwrap_or(Json::Null),
                    Err(e) if e.starts_with(REFUSED) => {
                        rd.refused(Inst::now());
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                };
                let l: Listed = Listed::of(&got);
                let mut g: MutexGuard<Book> = lock(&self.book);
                let b: &mut Book = &mut g;
                if b.run == run {
                    Watcher::give(b, rd, &l, Inst::now());
                    if let Some(m) = map.filter(|m| b.map.as_ref() == Some(m)) {
                        b.seen = Some(Seen { map: m, list: l, at: Inst::now() });
                    }
                }
            }
            Step::Read(key, place) => match bb(s, &key) {
                Ok(r) => {
                    rd.found(&place);
                    self.on_graph(run, &id, |a| a.live.read(&a.group, &place, &key, &r, now_ms()));
                }
                Err(e) if e.starts_with(REFUSED) && e.contains("not_found") => {
                    if rd.missing(&key, &place) {
                        self.on_graph(run, &id, |a| a.live.forget(&a.group, &place));
                    }
                }
                Err(e) if e.starts_with(REFUSED) => {}
                Err(e) => return Err(e),
            },
        }
        Ok(())
    }

    fn follow(&self, run: u64, core: &str, pipe: &str) -> Result<(), String> {
        let mut cmd: Cmd = Cmd::new("python");
        cmd.args(["-I", "-u", "-c", HOST_PY, core, pipe]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        crate::warp::no_window(&mut cmd);
        let mut c: Child = cmd.spawn().map_err(|e| format!("couldn't start python: {e}"))?;
        let got: Result<(), String> = self.serve(run, &mut c);
        drop(c.stdin.take());
        let _ = c.wait();
        got
    }

    fn serve(&self, run: u64, c: &mut Child) -> Result<(), String> {
        let out: ChildStdout = c.stdout.take().ok_or("the HTTP server has no output")?;
        let mut lines: std::io::Lines<BufReader<ChildStdout>> = BufReader::new(out).lines();
        let mut said: String = "the Longshot HTTP server didn't start".to_string();
        let at: SocketAddr = loop {
            let Some(Ok(l)) = lines.next() else {
                return Err(said);
            };
            if let Some(u) = l.strip_prefix(SERVING) {
                break address(u)?;
            }
            said = l;
        };
        thread::spawn(move || lines.map_while(Result::ok).for_each(drop));
        self.session(run, at)
    }

    fn session(&self, run: u64, at: SocketAddr) -> Result<(), String> {
        let mut s: Session = Session::open(at)?;
        let mut events: Events = s.events()?;
        let main: String = s.watch(Json::obj().with("events", Json::strs(["game"])).with("every", Json::Int(EVERY)).with("changes", true.into()))?;
        let (mut side, mut shown): (Option<String>, Vec<String>) = (None, Vec::new());
        let (mut gw, mut rd): (Option<String>, Option<Reader>) = (None, None);
        lock(&self.book).followed(run);
        while let Some((want, graph, listing)) = self.wanted(run) {
            if want != shown {
                if let Some(id) = side.take() {
                    s.tool("unwatch", Json::obj().with("watch", id.as_str().into()))?;
                }
                if !want.is_empty() {
                    side = Some(s.watch(flags_of(&want))?);
                }
                shown = want;
            }
            let reading: bool = graph.is_some();
            let id: Option<String> = graph.as_ref().map(|g| g.0.clone()).or_else(|| listing.then(String::new));
            if rd.as_ref().map(|r| &r.id) != id.as_ref() {
                if let Some(id) = gw.take() {
                    s.tool("unwatch", Json::obj().with("watch", id.as_str().into()))?;
                }
                rd = id.map(|i| self.reader(run, &i));
                if let Some((_, hexes)) = graph.filter(|g| !g.1.is_empty()) {
                    gw = Some(s.watch(flags_of(&hexes))?);
                }
            }
            events.wait(if reading { BEAT } else { SLICE })?;
            for _ in 0..DRAIN {
                let Some(m) = events.next()? else {
                    break;
                };
                self.take_event(run, &m, (main.as_str(), side.as_deref(), gw.as_deref()))?;
            }
            if let Some(r) = rd.as_mut() {
                self.read_step(run, &mut s, r)?;
            }
        }
        Ok(())
    }

    fn take_event(&self, run: u64, m: &Json, (main, side, gw): (&str, Option<&str>, Option<&str>)) -> Result<(), String> {
        let Some(d) = m.get("params").and_then(|p| p.get("data")) else {
            return Ok(());
        };
        let id: &str = d.get("watch").and_then(Json::as_str).unwrap_or("");
        if id != main && Some(id) != side && Some(id) != gw {
            return Ok(());
        }
        if let Some(why) = d.get("ended").and_then(Json::as_str) {
            return Err(why.to_string());
        }
        if let Some(g) = d.get("event").and_then(|e| e.get("game")) {
            let mut b: MutexGuard<Book> = lock(&self.book);
            if b.run == run && Some(id) == gw {
                b.graph_flags(g, now_ms());
            } else if b.run == run {
                b.take(g, now_ms(), id != main);
            }
        }
        Ok(())
    }
}

fn flags_of(hexes: &[String]) -> Json {
    Json::obj().with("events", Json::strs(["game"])).with("every", Json::Int(EVERY * 2)).with("flags", Json::strs(hexes.iter().map(String::as_str)))
}

fn bb(s: &mut Session, key: &str) -> Result<Json, String> {
    let mut all: Vec<Json> = Vec::new();
    loop {
        let mut q: Json = Json::obj().with("actor", key.into()).with("key", "list".into());
        if !all.is_empty() {
            q.put("skip", Json::Int(all.len() as i64));
        }
        let r: Json = s.tool("bb", q)?.get("result").cloned().unwrap_or(Json::Null);
        let page: &[Json] = r.get("list").and_then(Json::as_arr).unwrap_or(&[]);
        all.extend(page.iter().cloned());
        let plugs: usize = r.get("plugs").and_then(Json::as_i64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        if page.is_empty() || all.len() >= plugs.min(PLUGS) {
            return Ok(Json::obj().with("list", Json::Arr(all)));
        }
    }
}

fn address(url: &str) -> Result<SocketAddr, String> {
    let host: &str = url.trim().strip_prefix("http://").and_then(|u| u.split('/').next()).unwrap_or("");
    let at: SocketAddr = host.parse().map_err(|_| format!("the HTTP server gave an address that can't be read: {url}"))?;
    if at.ip().is_loopback() { Ok(at) } else { Err("the HTTP server isn't on this computer".to_string()) }
}

struct Session {
    at: SocketAddr,
    id: String,
    next: i64,
}

fn io(e: std::io::Error) -> String {
    format!("the Longshot HTTP server didn't answer: {e}")
}

fn send(at: SocketAddr, method: &str, session: &str, body: &str, wait: Dur) -> Result<TcpStream, String> {
    let mut s: TcpStream = TcpStream::connect_timeout(&at, REPLY).map_err(io)?;
    s.set_read_timeout(Some(wait)).map_err(io)?;
    let accept: &str = if method == "GET" { "text/event-stream" } else { "application/json, text/event-stream" };
    let sid: String = if session.is_empty() { String::new() } else { format!("Mcp-Session-Id: {session}\r\n") };
    let text: String = format!("{method} /mcp HTTP/1.1\r\nHost: {at}\r\nAccept: {accept}\r\n{sid}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(text.as_bytes()).map_err(io)?;
    Ok(s)
}

fn split(text: &str) -> Result<(u16, String, &str), String> {
    let (head, body): (&str, &str) = text.split_once("\r\n\r\n").ok_or("the Longshot HTTP server's answer was cut off")?;
    let status: u16 = head.split(' ').nth(1).and_then(|s| s.parse().ok()).ok_or("the Longshot HTTP server's answer has no status")?;
    let sid: String = head.lines().filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("mcp-session-id")).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    Ok((status, sid, body))
}

impl Session {
    fn open(at: SocketAddr) -> Result<Session, String> {
        let mut s: Session = Session { at, id: String::new(), next: 0 };
        let me: Json = Json::obj().with("name", "ootrr-devtools".into()).with("version", env!("CARGO_PKG_VERSION").into());
        s.call("initialize", Json::obj().with("protocolVersion", "2025-11-25".into()).with("capabilities", Json::obj()).with("clientInfo", me))?;
        s.post(&Json::obj().with("jsonrpc", "2.0".into()).with("method", "notifications/initialized".into()))?;
        Ok(s)
    }

    fn post(&mut self, j: &Json) -> Result<String, String> {
        let mut s: TcpStream = send(self.at, "POST", &self.id, &j.to_string(), REPLY)?;
        let mut text: String = String::new();
        s.read_to_string(&mut text).map_err(io)?;
        let (status, sid, body): (u16, String, &str) = split(&text)?;
        if !(200..300).contains(&status) {
            return Err(format!("the Longshot HTTP server refused (code {status}): {}", body.trim()));
        }
        if !sid.is_empty() {
            self.id = sid;
        }
        Ok(body.trim().to_string())
    }

    fn call(&mut self, method: &str, params: Json) -> Result<Json, String> {
        self.next += 1;
        let j: Json = Json::obj().with("jsonrpc", "2.0".into()).with("id", Json::Int(self.next)).with("method", method.into()).with("params", params);
        let r: Json = json::parse(&self.post(&j)?).map_err(|e| format!("the Longshot HTTP server's answer isn't JSON: {e}"))?;
        if let Some(e) = r.get("error") {
            return Err(e.get("message").and_then(Json::as_str).unwrap_or("the Longshot HTTP server refused").to_string());
        }
        r.get("result").cloned().ok_or_else(|| "the Longshot HTTP server's answer has no result".to_string())
    }

    fn tool(&mut self, name: &str, args: Json) -> Result<Json, String> {
        let r: Json = self.call("tools/call", Json::obj().with("name", name.into()).with("arguments", args))?;
        let doc: Json = r.get("structuredContent").cloned().unwrap_or(Json::Null);
        if r.get("isError").and_then(Json::as_bool) == Some(true) {
            return Err(format!("{REFUSED} {name}: {}", doc.get("error").unwrap_or(&doc)));
        }
        Ok(doc)
    }

    fn watch(&mut self, args: Json) -> Result<String, String> {
        let doc: Json = self.tool("watch", args)?;
        doc.get("result").and_then(|r| r.get("watch")).and_then(Json::as_str).map(str::to_string).ok_or_else(|| "the game gave no watch id".to_string())
    }

    fn events(&self) -> Result<Events, String> {
        let s: TcpStream = send(self.at, "GET", &self.id, "", REPLY)?;
        let mut e: Events = Events { r: BufReader::new(s), buf: Vec::new() };
        let mut head: String = String::new();
        e.r.read_line(&mut head).map_err(io)?;
        if head.split(' ').nth(1) != Some("200") {
            return Err(format!("the Longshot HTTP server gave no event stream: {}", head.trim()));
        }
        e.r.get_ref().set_read_timeout(Some(SLICE)).map_err(io)?;
        Ok(e)
    }
}

struct Events {
    r: BufReader<TcpStream>,
    buf: Vec<u8>,
}

impl Events {
    fn next(&mut self) -> Result<Option<Json>, String> {
        loop {
            match self.r.read_until(b'\n', &mut self.buf) {
                Ok(0) => return Err("the game closed".to_string()),
                Ok(_) => {
                    let line: String = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).into_owned();
                    if let Some(j) = line.strip_prefix("data:").and_then(|d| json::parse(d.trim()).ok()) {
                        return Ok(Some(j));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => return Ok(None),
                Err(e) => return Err(io(e)),
            }
        }
    }

    fn wait(&self, d: Dur) -> Result<(), String> {
        self.r.get_ref().set_read_timeout(Some(d)).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(text: &str) -> Json {
        json::parse(text).unwrap()
    }

    #[test]
    fn feat_only_full_hashes_are_asked_for_and_at_most_the_bridge_s_limit() {
        assert_eq!(want_of("0x000D93CE, 0x000d93ce,IsGet,0x12,,0xzzzzzzzz"), vec!["0x000d93ce".to_string()]);
        let many: String = (0..100).map(|n| format!("0x{n:08x}")).collect::<Vec<String>>().join(",");
        assert_eq!(want_of(&many).len(), MAX_WANT);
    }

    #[test]
    fn feat_a_change_is_logged_with_the_value_before_it() {
        let w: Watcher = Watcher::default();
        let mut b: MutexGuard<Book> = lock(&w.book);
        b.want = want_of("0x00000001");
        b.take(&game(r#"{"flags":{"0x00000001":5},"changed":{}}"#), 10, true);
        assert_eq!(b.seq, 0);
        b.take(&game(r#"{"changed":{"0x00000001":6,"0x00000002":1},"more":3}"#), 20, false);
        b.take(&game(r#"{"changed":{"0x00000002":0}}"#), 30, false);
        let j: Json = b.told(0);
        let c: &[Json] = j.get("changes").and_then(Json::as_arr).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].get("old"), c[0].get("new")), (Some(&Json::Int(5)), Some(&Json::Int(6))));
        assert_eq!((c[1].get("old"), c[2].get("old")), (Some(&Json::Null), Some(&Json::Int(1))));
        assert_eq!(j.get("missed"), Some(&Json::Int(3)));
        assert_eq!(j.get("values").and_then(|v| v.get("0x00000001")), Some(&Json::Int(6)));
        assert_eq!(j.get("values").and_then(|v| v.get("0x00000002")), None);
        assert_eq!(b.told(2).get("changes").and_then(Json::as_arr).unwrap().len(), 1);
        assert_eq!(b.told(99).get("changes").and_then(Json::as_arr).unwrap().len(), 3);
    }

    #[test]
    fn bug_old_is_the_new_value_when_the_asked_for_flags_arrive_before_the_change() {
        let w: Watcher = Watcher::default();
        let mut b: MutexGuard<Book> = lock(&w.book);
        b.want = want_of("0x00000001");
        b.take(&game(r#"{"flags":{"0x00000001":200}}"#), 10, true);
        b.take(&game(r#"{"flags":{"0x00000001":205}}"#), 20, true);
        b.take(&game(r#"{"changed":{"0x00000001":205}}"#), 30, false);
        b.take(&game(r#"{"flags":{"0x00000001":206}}"#), 40, true);
        b.take(&game(r#"{"changed":{"0x00000001":206}}"#), 50, false);
        let j: Json = b.told(0);
        let old: Vec<Option<&Json>> = j.get("changes").and_then(Json::as_arr).unwrap().iter().map(|c| c.get("old")).collect();
        assert_eq!(old, [Some(&Json::Int(200)), Some(&Json::Int(205))]);
        assert_eq!(j.get("values").and_then(|v| v.get("0x00000001")), Some(&Json::Int(206)));
    }

    #[test]
    fn feat_a_change_says_where_link_was_and_whether_an_event_played() {
        let w: Watcher = Watcher::default();
        let mut b: MutexGuard<Book> = lock(&w.book);
        b.take(&game(r#"{"map":"KokiriForest_Child","pos":[1.5,2,-3],"event":true,"changed":{"0x00000001":1}}"#), 10, false);
        b.take(&game(r#"{"changed":{"0x00000002":1}}"#), 20, false);
        let j: Json = b.told(0);
        let c: &[Json] = j.get("changes").and_then(Json::as_arr).unwrap();
        assert_eq!(c[0].get("map").and_then(Json::as_str), Some("KokiriForest_Child"));
        assert_eq!(c[0].get("pos"), Some(&game("[1.5,2,-3]")));
        assert_eq!(c[0].get("event").and_then(Json::as_bool), Some(true));
        assert_eq!((c[1].get("map"), c[1].get("pos"), c[1].get("event")), (Some(&Json::Null), Some(&Json::Null), Some(&Json::Null)));
    }

    #[test]
    fn feat_the_state_says_restarting_from_a_game_closing_until_the_next_is_followed() {
        let w: Watcher = Watcher::default();
        let mut b: MutexGuard<Book> = lock(&w.book);
        let word = |b: &Book| (b.told(0).get("state").and_then(Json::as_str).unwrap_or("").to_string(), b.told(0).get("why").and_then(Json::as_str).unwrap_or("").to_string());
        let first: u64 = b.start(1).unwrap();
        b.followed(first);
        assert_eq!(word(&b).0, "on");
        b.ended(first, Err("the game closed".into()));
        assert_eq!(word(&b), ("restarting".to_string(), "game restarting".to_string()));
        drop(b);
        assert_eq!(w.idle("no running game is connected", 0).get("state").and_then(Json::as_str), Some("restarting"));
        let mut b: MutexGuard<Book> = lock(&w.book);
        let second: u64 = b.start(2).unwrap();
        assert_eq!(word(&b).0, "restarting");
        b.followed(second);
        assert_eq!(word(&b).0, "on");
        b.ended(second, Err("the game closed".into()));
        b.closed = Inst::now().checked_sub(BACK);
        assert_eq!(word(&b), ("failed".to_string(), "the game closed".to_string()));
        drop(b);
        assert_eq!(w.idle("no running game is connected", 0).get("why").and_then(Json::as_str), Some("no running game is connected"));
    }

    #[test]
    fn feat_a_game_that_fails_to_start_or_goes_idle_is_not_restarting() {
        let w: Watcher = Watcher::default();
        let mut b: MutexGuard<Book> = lock(&w.book);
        let run: u64 = b.start(1).unwrap();
        b.ended(run, Err("the Longshot HTTP server didn't start".into()));
        assert_eq!(b.told(0).get("state").and_then(Json::as_str), Some("failed"));
        let run: u64 = b.start(2).unwrap();
        b.followed(run);
        b.ended(run, Ok(()));
        assert_eq!(b.told(0).get("state").and_then(Json::as_str), Some("off"));
    }

    #[test]
    fn feat_the_server_s_address_must_be_on_this_computer() {
        assert_eq!(address("http://127.0.0.1:5123/mcp").unwrap().port(), 5123);
        assert!(address("http://10.0.0.5:80/mcp").is_err());
        assert!(address("nothing").is_err());
    }

    fn goron() -> Group {
        Group::of(&game(
            r#"{"nodes":[{"id":"1","params":{},"ins":[],"outs":[{"name":"IsArrived"}],"actor":{"dec_hash":"8605079872767834211"}},
 {"id":"5","params":{"GameDataNameBool":"GoronCity_BombHitsGoron006"},"ins":[],"outs":[]}],"wires":[]}"#,
        ))
    }

    fn bb_reply(v: i64) -> Json {
        game(&format!(r#"{{"list":[{{"key":"0xfdd8afd1","plug_type":7,"s32":{v},"value":{v}}}]}}"#))
    }

    fn got<'a>(j: &'a Json, path: &[&str]) -> Option<&'a Json> {
        path.iter().try_fold(j, |j, k| j.get(k))
    }

    fn read(w: &Watcher, v: i64) {
        let mut b: MutexGuard<Book> = lock(&w.book);
        if let Some(a) = b.graph.as_mut() {
            a.live.read(&a.group, "8605079872767834211", "310.1", &bb_reply(v), 0);
        }
    }

    fn told(w: &Watcher) -> Json {
        lock(&w.book).graph_told(0)
    }

    #[test]
    fn feat_the_game_s_map_is_kept_from_its_samples() {
        let w: Watcher = Watcher::default();
        lock(&w.book).take(&game(r#"{"map":"GoronCity_Child"}"#), 0, false);
        assert_eq!(told(&w).get("map"), Some(&game(r#""GoronCity_Child""#)));
    }

    #[test]
    fn feat_on_map_is_true_only_on_a_map_of_the_asked_group() {
        let w: Watcher = Watcher::default();
        w.set_graph("GoronCity|None|g", goron(), vec!["GoronCity_Child".to_string()]);
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        assert_eq!(told(&w).get("on_map"), Some(&Json::Bool(true)));
        lock(&w.book).map = Some("Kakariko_Child".to_string());
        assert_eq!(told(&w).get("on_map"), Some(&Json::Bool(false)));
        let j: Json = w.graph_idle("no running game is connected", 0);
        assert_eq!((j.get("state"), j.get("seq")), (Some(&game(r#""off""#)), Some(&Json::Int(0))));
    }

    #[test]
    fn feat_a_flag_node_takes_its_value_from_the_flag_watch() {
        let w: Watcher = Watcher::default();
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        lock(&w.book).graph_flags(&game(r#"{"flags":{"0xD94B20D8":1,"0x00000001":1}}"#), 7);
        assert_eq!(got(&told(&w), &["nodes", "5"]), Some(&game(r#"{"flag":"GoronCity_BombHitsGoron006","value":1,"t":7}"#)));
    }

    #[test]
    fn feat_a_new_group_or_mod_starts_the_graph_answer_afresh() {
        let w: Watcher = Watcher::default();
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        read(&w, 0);
        read(&w, 1);
        let first: Json = told(&w);
        assert_eq!(first.get("seq"), Some(&Json::Int(1)));
        w.set_graph("GoronCity|Some(0)|g", goron(), Vec::new());
        let j: Json = told(&w);
        assert_ne!(j.get("run"), first.get("run"));
        assert_eq!((j.get("seq"), got(&j, &["nodes", "1"])), (Some(&Json::Int(0)), None));
    }

    #[test]
    fn feat_a_new_game_or_run_starts_the_graph_answer_afresh() {
        let w: Watcher = Watcher::default();
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        read(&w, 0);
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        let before: Json = told(&w);
        assert!(lock(&w.book).start(7).is_some());
        let j: Json = told(&w);
        assert_ne!(j.get("run"), before.get("run"));
        assert_eq!((got(&j, &["nodes", "1"]), j.get("map")), (None, Some(&Json::Null)));
    }

    fn fake(calls: Arc<Mutex<Vec<String>>>, lists: usize) -> SocketAddr {
        let l: std::net::TcpListener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at: SocketAddr = l.local_addr().unwrap();
        thread::spawn(move || {
            let mut held: Vec<TcpStream> = Vec::new();
            for mut c in l.incoming().map_while(Result::ok) {
                let mut r: BufReader<TcpStream> = BufReader::new(c.try_clone().unwrap());
                let (mut len, mut line): (usize, String) = (0, String::new());
                r.read_line(&mut line).unwrap();
                let get: bool = line.starts_with("GET");
                line.clear();
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                if get {
                    c.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
                    held.push(c);
                    continue;
                }
                let mut body: Vec<u8> = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let q: Json = game(&String::from_utf8_lossy(&body));
                let name: String = got(&q, &["params", "name"]).and_then(Json::as_str).unwrap_or("").to_string();
                let mut calls: MutexGuard<Vec<String>> = lock(&calls);
                if !name.is_empty() {
                    calls.push(name.clone());
                }
                let doc: Json = match name.as_str() {
                    "watch" => game(&format!(r#"{{"watch":"w{}"}}"#, calls.len())),
                    "actor" => game(r#"{"actors":[{"key":"1.2","placement":null},{"key":"310.1","placement":"8605079872767834211"}]}"#),
                    "bb" => game(r#"{"list":[{"key":"0xfdd8afd1","plug_type":7,"s32":1,"value":1}],"plugs":1}"#),
                    _ => Json::obj(),
                };
                let no: bool = name == "actor" && calls.iter().filter(|c| *c == "actor").count() > lists;
                drop(calls);
                let res: Json = if no { game(r#"{"isError":true,"structuredContent":{"error":"not now"}}"#) } else { Json::obj().with("structuredContent", Json::obj().with("result", doc)) };
                let text: String = Json::obj().with("jsonrpc", "2.0".into()).with("id", q.get("id").cloned().unwrap_or(Json::Null)).with("result", res).to_string();
                c.write_all(format!("HTTP/1.1 200 OK\r\nMcp-Session-Id: s1\r\nContent-Length: {}\r\n\r\n{text}", text.len()).as_bytes()).unwrap();
            }
        });
        at
    }

    fn until(what: impl Fn() -> bool) -> bool {
        let t: Inst = Inst::now();
        while !what() && t.elapsed() < Dur::from_secs(10) {
            thread::sleep(Dur::from_millis(20));
        }
        what()
    }

    fn count(calls: &Mutex<Vec<String>>, name: &str) -> usize {
        lock(calls).iter().filter(|c| *c == name).count()
    }

    #[test]
    fn feat_the_session_reads_the_asked_group_and_stops_reading_10_s_after_the_last_ask() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), usize::MAX);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).asked = Some(Inst::now());
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| got(&told(&w), &["nodes", "1"]).is_some()));
        assert_eq!(got(&told(&w), &["nodes", "1", "pins"]), Some(&game(r#"{"IsArrived":true}"#)));
        assert_eq!(lock(&calls)[..3], ["watch", "watch", "actor"]);
        if let Some(a) = lock(&w.book).graph.as_mut() {
            a.at = Inst::now().checked_sub(GRAPH_IDLE).unwrap_or(a.at);
        }
        assert_eq!(w.wanted(run).map(|x| x.1), Some(None));
        assert!(until(|| count(&calls, "unwatch") == 1));
        let reads: usize = count(&calls, "bb");
        thread::sleep(Dur::from_millis(600));
        assert_eq!(count(&calls, "bb"), reads);
        lock(&w.book).asked = None;
        assert_eq!(t.join().ok(), Some(Ok(())));
    }

    #[test]
    fn feat_the_last_group_asked_wins_and_the_old_one_s_flag_watch_ends() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), usize::MAX);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        w.set_graph("GoronCity|None|a", goron(), Vec::new());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| count(&calls, "actor") == 1));
        w.set_graph("GoronCity|None|b", goron(), Vec::new());
        assert!(until(|| count(&calls, "actor") == 2));
        assert_eq!((count(&calls, "watch"), count(&calls, "unwatch")), (3, 1));
        if let Some(a) = lock(&w.book).graph.as_mut() {
            a.at = Inst::now().checked_sub(GRAPH_IDLE).unwrap_or(a.at);
        }
        drop(t);
    }

    #[test]
    fn feat_a_refused_actor_list_keeps_the_nodes_and_is_not_asked_again_at_once() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), 1);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| got(&told(&w), &["nodes", "1"]).is_some()));
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        assert!(until(|| count(&calls, "actor") == 2));
        let reads: usize = count(&calls, "bb");
        thread::sleep(Dur::from_millis(1000));
        assert_eq!(got(&told(&w), &["nodes", "1", "pins"]), Some(&game(r#"{"IsArrived":true}"#)));
        assert!(count(&calls, "bb") > reads);
        assert_eq!(count(&calls, "actor"), 2);
        if let Some(a) = lock(&w.book).graph.as_mut() {
            a.at = Inst::now().checked_sub(GRAPH_IDLE).unwrap_or(a.at);
        }
        drop(t);
    }

    #[test]
    fn feat_with_the_graph_tab_closed_no_actor_is_read() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), usize::MAX);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).asked = Some(Inst::now());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| count(&calls, "watch") == 1));
        thread::sleep(Dur::from_millis(600));
        lock(&w.book).asked = None;
        assert_eq!(t.join().ok(), Some(Ok(())));
        assert_eq!(*lock(&calls), ["watch"]);
    }

    #[test]
    fn feat_with_the_graph_tab_closed_nothing_of_the_group_is_read() {
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        assert!(w.wanted(run).is_none());
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        assert_eq!(w.wanted(run), Some((Vec::new(), Some(("GoronCity|None|g".to_string(), vec!["0xd94b20d8".to_string()])), false)));
        if let Some(a) = lock(&w.book).graph.as_mut() {
            a.at = Inst::now().checked_sub(GRAPH_IDLE).unwrap_or(a.at);
        }
        assert!(w.wanted(run).is_none());
        lock(&w.book).asked = Some(Inst::now());
        assert_eq!(w.wanted(run), Some((Vec::new(), None, false)));
    }

    #[test]
    fn feat_the_active_line_keeps_the_session_up_with_no_flags_page_and_no_group_asked() {
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).active_at = Some(Inst::now());
        assert_eq!(w.wanted(run), Some((Vec::new(), None, true)));
        lock(&w.book).active_at = Inst::now().checked_sub(GRAPH_IDLE);
        assert!(w.wanted(run).is_none());
    }

    fn groups() -> Groups {
        vec![("GoronCity_Child_Static#1".to_string(), goron()), ("GoronCity_Child_Static#2".to_string(), Group::of(&game(r#"{"nodes":[{"id":"1","params":{},"ins":[],"outs":[],"actor":{"dec_hash":"77"}}],"wires":[]}"#)))]
    }

    fn active_of(w: &Watcher) -> Json {
        let g: Groups = groups();
        lock(&w.book).active_told(Some(("GoronCity_Child", &g)))
    }

    fn listed_goron(w: &Watcher, map: &str) {
        let l: Listed = Listed::of(&game(r#"{"actors":[{"key":"310.1","placement":"8605079872767834211","distance":4.5}]}"#));
        lock(&w.book).seen = Some(Seen { map: map.to_string(), list: l, at: Inst::now() });
    }

    #[test]
    fn feat_the_active_groups_are_those_with_a_listed_actor_and_a_map_change_empties_them() {
        let w: Watcher = Watcher::default();
        lock(&w.book).take(&game(r#"{"map":"GoronCity_Child"}"#), 0, false);
        assert_eq!((active_of(&w).get("listed"), active_of(&w).get("groups")), (Some(&Json::Bool(false)), Some(&Json::Arr(Vec::new()))));
        listed_goron(&w, "GoronCity_Child");
        let j: Json = active_of(&w);
        assert_eq!(j.get("listed"), Some(&Json::Bool(true)));
        assert_eq!(j.get("groups"), Some(&game(r#"[{"key":"GoronCity_Child_Static#1","actor":"","loaded":1,"of":1,"distance":4.5,"changed":null}]"#)));
        lock(&w.book).take(&game(r#"{"map":"Kakariko_Child"}"#), 0, false);
        let j: Json = active_of(&w);
        assert_eq!((j.get("map"), j.get("listed"), j.get("groups")), (Some(&game(r#""Kakariko_Child""#)), Some(&Json::Bool(false)), Some(&Json::Arr(Vec::new()))));
    }

    #[test]
    fn feat_an_active_group_s_changed_is_the_time_of_the_last_change_of_its_flag() {
        let w: Watcher = Watcher::default();
        lock(&w.book).take(&game(r#"{"map":"GoronCity_Child","changed":{"0xD94B20D8":1}}"#), 40, false);
        lock(&w.book).take(&game(r#"{"changed":{"0xd94b20d8":0,"0x00000001":1}}"#), 50, false);
        listed_goron(&w, "GoronCity_Child");
        assert_eq!(got(&active_of(&w), &["groups"]).and_then(Json::as_arr).and_then(|g| g.first()).and_then(|g| g.get("changed")), Some(&Json::Int(50)));
    }

    #[test]
    fn feat_a_group_opened_on_the_listed_map_reads_from_the_last_list_without_listing_again() {
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        listed_goron(&w, "GoronCity_Child");
        w.set_graph("GoronCity|None|g", goron(), Vec::new());
        let mut rd: Reader = w.reader(run, "GoronCity|None|g");
        assert_eq!(rd.next(Some("GoronCity_Child"), Inst::now()), Step::Read("310.1".to_string(), "8605079872767834211".to_string()));
        lock(&w.book).map = Some("Kakariko_Child".to_string());
        let mut other: Reader = w.reader(run, "GoronCity|None|g");
        assert_eq!(other.next(Some("Kakariko_Child"), Inst::now()), Step::List);
    }

    #[test]
    fn feat_the_session_lists_actors_for_the_active_line_with_no_group_asked() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), usize::MAX);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        lock(&w.book).active_at = Some(Inst::now());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| active_of(&w).get("listed") == Some(&Json::Bool(true))));
        assert_eq!(got(&active_of(&w), &["groups"]).and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        lock(&w.book).active_at = None;
        assert_eq!(t.join().ok(), Some(Ok(())));
        assert_eq!(*lock(&calls), ["watch", "actor"]);
    }

    #[test]
    fn feat_one_actor_list_serves_the_active_line_and_a_group_opened_after_it() {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let at: SocketAddr = fake(calls.clone(), usize::MAX);
        let w: Watcher = Watcher::default();
        let run: u64 = lock(&w.book).start(1).unwrap_or(0);
        lock(&w.book).map = Some("GoronCity_Child".to_string());
        lock(&w.book).active_at = Some(Inst::now());
        let me: Watcher = w.clone();
        let t: thread::JoinHandle<Result<(), String>> = thread::spawn(move || me.session(run, at));
        assert!(until(|| active_of(&w).get("listed") == Some(&Json::Bool(true))));
        w.set_graph("GoronCity|None|g", goron(), vec!["GoronCity_Child".to_string()]);
        assert!(until(|| got(&told(&w), &["nodes", "1", "pins"]).is_some()));
        assert_eq!(count(&calls, "actor"), 1);
        let mut b: MutexGuard<Book> = lock(&w.book);
        b.active_at = None;
        if let Some(a) = b.graph.as_mut() {
            a.at = Inst::now().checked_sub(GRAPH_IDLE).unwrap_or(a.at);
        }
        drop(b);
        assert_eq!(t.join().ok(), Some(Ok(())));
    }

    #[test]
    fn feat_an_answer_gives_its_status_session_and_body() {
        let (status, sid, body): (u16, String, &str) = split("HTTP/1.1 200 OK\r\nMCP-Session-Id: ab12\r\n\r\n{}").unwrap();
        assert_eq!((status, sid.as_str(), body), (200, "ab12", "{}"));
        assert!(split("HTTP/1.1 200 OK").is_err());
    }

    #[test]
    fn bug_host_py_omits_unsupported_read_only_flag() {
        assert!(!HOST_PY.contains("--read-only"));
        assert!(HOST_PY.contains("\"--http\"") && HOST_PY.contains("\"--socket\""));
    }
}
