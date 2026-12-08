use std::path::{Path as P, PathBuf as PB};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::slice::data::Data;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};
use ootrr_web::req::Req;

use crate::files::Files;
use crate::library::{COMMIT, Library};
use crate::live::Live;
use crate::mods;
use crate::names::Names;
use crate::page;
use crate::mat::V3;
use crate::seeds;
use crate::spots;
use crate::warp::{self, Finder, Row, Warps};
use crate::words::Words;

pub const HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const MAX_TILES: usize = 64;

pub struct Answer {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
    pub open: bool,
}

struct Shown {
    name: String,
    lib: Library,
    flags: Option<crate::flags::FlagIndex>,
}

pub struct Api {
    names: OnceLock<Names>,
    data: OnceLock<Data>,
    words: OnceLock<Words>,
    shown: Mutex<Option<Shown>>,
    live: OnceLock<Mutex<Live>>,
    why: Mutex<String>,
    desktop: bool,
    look: bool,
    tools: Option<PB>,
    modkit: Option<PB>,
    data_dir: Option<PB>,
    warps: Warps,
    finder: Finder,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn once<T>(c: &OnceLock<T>, load: impl FnOnce() -> Res<T>) -> Res<&T> {
    if let Some(v) = c.get() {
        return Ok(v);
    }
    let v: T = load()?;
    Ok(c.get_or_init(|| v))
}

impl Answer {
    fn bytes(kind: &'static str, body: Vec<u8>) -> Answer {
        Answer { status: 200, kind, body, open: false }
    }

    fn json(j: &Json) -> Answer {
        Answer::bytes("application/json", j.to_string().into_bytes())
    }

    pub fn fail(f: &Fail) -> Answer {
        Answer { status: f.status, ..Answer::json(&Json::obj().with("error", f.msg.as_str().into())) }
    }
}

fn own_origin(r: &Req) -> String {
    format!("http://{}", r.head("host").unwrap_or(""))
}

fn probing(r: &Req) -> bool {
    r.param("probe") == Some("1") && r.head("origin").is_none_or(|o| o == own_origin(r))
}

fn texts(j: &Json, k: &str) -> Vec<String> {
    j.get(k).and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

impl Api {
    pub fn new(desktop: bool, look: bool) -> Api {
        Api { names: OnceLock::new(), data: OnceLock::new(), words: OnceLock::new(), shown: Mutex::new(None), live: OnceLock::new(), why: Mutex::new(String::new()), desktop, look, tools: None, modkit: None, data_dir: None, warps: Warps::default(), finder: Finder::default() }
    }

    pub fn with_tools(mut self, tools: Option<PB>) -> Api {
        self.tools = tools.filter(|t| warp::tools_ok(t));
        self
    }

    pub fn with_modkit(mut self, modkit: Option<PB>) -> Api {
        self.modkit = modkit.filter(|p| p.is_dir());
        self
    }

    pub fn with_data_dir(mut self, data_dir: Option<PB>) -> Api {
        self.data_dir = data_dir.filter(|p| p.is_dir());
        self
    }

    fn found(&self, pid: Option<u32>) -> Option<Result<Row, String>> {
        let (tools, pid): (&P, u32) = (self.tools.as_deref()?, pid?);
        let rows: Result<Vec<Row>, String> = self.finder.rows_for(tools, pid)?;
        Some(rows.and_then(|r| warp::pick(&r, pid, &warp::manifest_of)))
    }

    fn live_state(&self, probe: bool) -> Res<Json> {
        let mut j: Json = self.live()?.state();
        self.add_warp(&mut j, probe);
        Ok(j)
    }

    fn add_warp(&self, j: &mut Json, probe: bool) {
        if probe && j.get("live").and_then(Json::as_bool) == Some(true) {
            let pid: Option<u32> = j.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
            let why: Option<String> = warp::why_not(self.tools.is_some(), pid, self.warps.busy(), self.found(pid).as_ref());
            j.put("warp", Json::obj().with("ok", why.is_none().into()).with("why", why.unwrap_or_default().into()));
        }
    }

    fn game(&self) -> Hr<(Row, String)> {
        let no = |m: &str| Fail::new(409, m);
        let state: Json = self.live()?.state();
        if state.get("live").and_then(Json::as_bool) != Some(true) {
            return Err(no("no running game is connected"));
        }
        let pid: Option<u32> = state.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
        let here: &str = state.get("map").and_then(Json::as_str).unwrap_or("");
        let found: Option<Result<Row, String>> = self.found(pid);
        if let Some(why) = warp::why_not(true, pid, self.warps.busy(), found.as_ref()) {
            return Err(no(&why));
        }
        let Some(Ok(row)) = found else {
            return Err(no("no control pipe was found for this game"));
        };
        Ok((row, here.to_string()))
    }

    fn teleport(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        let map: &str = body::text(j, "map")?;
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let (row, _): (Row, String) = self.game()?;
        let known: bool = self.with(|s| Ok(s.lib.defs.iter().any(|d| d.base == map)))?;
        if !known {
            return Err(no(&format!("{map} is no map of the open game")));
        }
        let id: u64 = self.warps.begin_teleport(map).map_err(|m| no(&m))?;
        self.warps.start(id, warp::teleport_command("python", tools, &row.run, map));
        Ok(Json::obj().with("id", Json::Int(id as i64)))
    }

    fn warp(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        let map: &str = body::text(j, "map")?;
        let num = |k: &str| j.get(k).and_then(Json::as_f64).filter(|v| v.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be a number")));
        let at: V3 = [num("x")?, num("y")?, num("z")?];
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let (row, here): (Row, String) = self.game()?;
        if warp::family(&here) != warp::family(map) {
            return Err(no(&format!("the game is in {here}; a warp works inside the game's own map, and this is {map}")));
        }
        let floor: Result<V3, String> = self.with(|s| {
            if !s.lib.defs.iter().any(|d| d.base == map) {
                return Ok(Err(format!("{map} is no map of the open game")));
            }
            Ok(spots::floor_under(&mut s.lib, self.names()?, map, at))
        })?;
        let floor: V3 = floor.map_err(|m| no(&m))?;
        let id: u64 = self.warps.begin(map, floor).map_err(|m| no(&m))?;
        self.warps.start(id, warp::warp_command("python", tools, &row.run, map, floor));
        Ok(Json::obj().with("id", Json::Int(id as i64)).with("at", Json::Arr(floor.iter().map(|v| Json::Num(*v)).collect())))
    }

    fn names(&self) -> Res<&Names> {
        once(&self.names, Names::load)
    }

    fn data(&self) -> Res<&Data> {
        once(&self.data, Data::load)
    }

    fn words(&self) -> Res<&Words> {
        once(&self.words, crate::need::words)
    }

    fn live(&self) -> Res<MutexGuard<'_, Live>> {
        Ok(lock(once(&self.live, || Ok(Mutex::new(Live::new()?)))?))
    }

    pub fn open(&self, game: &P, update: Option<&P>, folders: &[PB]) -> Res<usize> {
        let mut slot: MutexGuard<Option<Shown>> = lock(&self.shown);
        let found: Vec<mods::Mod> = mods::all(folders)?;
        let lib: Library = Library::open(Files::open(game, update)?, found)?;
        let name: String = game.file_name().and_then(|n| n.to_str()).unwrap_or("game").to_string();
        let n: usize = lib.defs.len();
        *slot = Some(Shown { name, lib, flags: None });
        Ok(n)
    }

    pub fn note(&self, why: &str) {
        *lock(&self.why) = why.to_string();
    }

    fn with<T>(&self, f: impl FnOnce(&mut Shown) -> Res<T>) -> Hr<T> {
        let mut g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let s: &mut Shown = g.as_mut().ok_or_else(|| Fail::new(409, "no game folder is open"))?;
        Ok(f(s)?)
    }

    fn info(&self) -> Json {
        let g: MutexGuard<Option<Shown>> = lock(&self.shown);
        Json::obj()
            .with("commit", COMMIT.into())
            .with("version", env!("CARGO_PKG_VERSION").into())
            .with("desktop", self.desktop.into())
            .with("live", (self.desktop && self.look).into())
            .with("open", g.is_some().into())
            .with("game", g.as_ref().map(|s| Json::from(s.name.as_str())).unwrap_or(Json::Null))
            .with("why", lock(&self.why).as_str().into())
    }

    fn get(&self, r: &Req) -> Hr<Answer> {
        let p = |k: &str| r.param(k).ok_or_else(|| Fail::bad(&format!("{k} is missing")));
        Ok(match r.path.as_str() {
            "/api/info" => Answer::json(&self.info()),
            "/api/maps" => Answer::json(&self.with(|s| Ok(s.lib.list(self.names()?)))?),
            "/api/map" => {
                let n: &str = p("name")?;
                Answer::json(&self.with(|s| {
                    let mut page: Json = s.lib.page(n, self.names()?)?;
                    if let Some(note) = crate::audit::viewer_guess(&mut s.lib, self.names()?, n).ok().flatten() {
                        if let Json::Obj(v) = &mut page {
                            if let Some(e) = v.iter_mut().find(|e| e.0 == "notes") {
                                if let Json::Arr(a) = &mut e.1 {
                                    a.push(note.as_str().into());
                                }
                            }
                        }
                    }
                    Ok(page)
                })?)
            }
            "/api/tiles" => {
                let (n, ids): (&str, &str) = (p("map")?, p("ids")?);
                let ids: Vec<&str> = ids.split(',').collect();
                if ids.len() > MAX_TILES {
                    return Err(Fail::bad(&format!("more than {MAX_TILES} tiles in one request")));
                }
                Answer::bytes("application/octet-stream", self.with(|s| s.lib.tiles(n, &ids, self.names()?))?)
            }
            "/api/search" => Answer::json(&crate::search::all(self.names()?)),
            "/api/mismatch" => Answer::json(&self.with(|s| crate::search::mismatch(&mut s.lib, self.names()?))?),
            "/api/versions" => {
                let pick: Option<usize> = match r.param("mod") {
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => None,
                };
                Answer::json(&self.with(|s| {
                    let n: &Names = self.names()?;
                    crate::versions::all(&mut s.lib, pick, &n.entries, &n.logic)
                })?)
            }
            "/api/check" => Answer::json(&crate::search::card(self.names()?, p("name")?)),
            "/api/boxes" => Answer::json(&self.with(|s| s.lib.boxes())?),
            "/api/presets" => Answer::json(&seeds::presets_json()?),
            p if p.starts_with("/api/live") && !self.look => Answer { open: true, ..Answer::json(&Json::obj().with("live", false.into()).with("why", "this program was told not to look for a running game".into())) },
            "/api/live" if self.desktop => Answer { open: true, ..Answer::json(&self.live_state(probing(r))?) },
            "/api/warp" => {
                let id: u64 = p("id")?.parse().map_err(|_| Fail::bad("id is not a number"))?;
                Answer::json(&self.warps.json(id).ok_or_else(|| Fail::new(404, "no warp has that id (only the last few are kept)"))?)
            }
            "/api/live/seed" if self.desktop => Answer { open: true, ..Answer::json(&self.live()?.seed()) },
            "/api/live/save" if self.desktop => Answer { open: true, ..Answer::json(&self.live()?.save()) },
            "/api/mod-seed" => {
                let i: usize = p("mod")?.parse().map_err(|_| Fail::bad("mod is not a number"))?;
                Answer::json(&self.with(|s| match s.lib.mods.get(i) {
                    Some(m) => seeds::of_mod(&m.root),
                    None => Ok(Json::obj().with("seed", Json::Null)),
                })?)
            }
            "/api/graph/index" | "/data/logic-graphs/index.json" => Answer::json(&self.with(|s| crate::graph::index(&mut s.lib))?),
            "/api/graph/kinds" | "/data/logic-graphs/kinds.json" => Answer::json(&self.with(|s| crate::graph::kinds(&mut s.lib))?),
            "/api/graph/gates" | "/data/logic-graphs/gates.json" => Answer::json(&Json::obj().with("gates", Json::obj()).with("maps", Json::obj())),
            "/api/graph/map" => {
                let name: &str = p("name")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, name, mi))?)
            }
            "/api/graph/ai" => {
                let kind: &str = p("kind")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?,
                };
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            "/api/graph/pack" => {
                let kind: &str = p("kind")?;
                Answer::json(&self.with(|s| crate::graph::pack_one(&mut s.lib, kind))?)
            }
            "/api/graph/ainb" => {
                let rel: &str = p("path")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::graph::standalone_ainb(&mut s.lib, rel, mi))?)
            }
            "/api/graph/eventflow" => {
                let name: &str = p("name")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?,
                };
                Answer::json(&self.with(|s| crate::eventflow::eventflow_graph(&mut s.lib, name, mi))?)
            }
            "/api/flags/summary" => Answer::json(&self.with(|s| {
                if s.flags.is_none() {
                    s.flags = Some(crate::flags::FlagIndex::build(&mut s.lib)?);
                }
                Ok(s.flags.as_ref().unwrap().summary_json())
            })?),
            "/api/flags/detail" => {
                let q: &str = p("q")?;
                let res: Option<Json> = self.with(|s| {
                    if s.flags.is_none() {
                        s.flags = Some(crate::flags::FlagIndex::build(&mut s.lib)?);
                    }
                    Ok(s.flags.as_ref().unwrap().detail_json(q))
                })?;
                Answer::json(&res.ok_or_else(|| Fail::new(404, "no flag matches that name or hash"))?)
            }
            "/api/tables/summary" => {
                let mk: Option<PB> = self.modkit.clone();
                Answer::json(&self.with(|s| crate::tables::summary(&mut s.lib, mk.as_deref()))?)
            }
            "/api/editor/catalog" => Answer::json(&crate::editor::catalog(self.data_dir.as_deref())?),
            path if path.starts_with("/data/logic-graphs/ai/") && path.ends_with(".json") => {
                let kind: &str = path.trim_start_matches("/data/logic-graphs/ai/").trim_end_matches(".json");
                let mi: Option<usize> = self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?;
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            path if path.starts_with("/data/logic-graphs/") && path.ends_with(".json") => {
                let map_name: &str = path.trim_start_matches("/data/logic-graphs/").trim_end_matches(".json");
                let mi: Option<usize> = self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) }))?;
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, map_name, mi))?)
            }
            "/api/status" => Answer::json(&Json::obj().with("mode", "devtools".into()).with("services", Json::Arr(Vec::new()))),
            path if path.starts_with("/api/") => return Err(Fail::new(404, "no such endpoint")),
            path => {
                let (kind, b): (&'static str, Vec<u8>) = page::get(path).ok_or_else(|| Fail::new(404, "no such page"))?;
                Answer::bytes(kind, b)
            }
        })
    }

    fn post(&self, r: &Req) -> Hr<Answer> {
        if (r.path == "/api/warp" || r.path == "/api/teleport") && r.head("origin") != Some(own_origin(r).as_str()) {
            return Err(Fail::deny("a warp is sent from this program's own page only"));
        }
        if !r.head("content-type").is_some_and(|t| t.starts_with("application/json")) {
            return Err(Fail::new(415, "a POST must be JSON"));
        }
        let j: Json = body::json(r)?;
        Ok(match r.path.as_str() {
            "/api/open" => {
                let update: Option<PB> = body::opt_text(&j, "update")?.filter(|t| !t.is_empty()).map(PB::from);
                let folders: Vec<PB> = texts(&j, "mods").into_iter().map(PB::from).collect();
                let game: PB = PB::from(body::text(&j, "game")?);
                let n: usize = self.open(&game, update.as_deref(), &folders)?;
                Answer::json(&Json::obj().with("maps", Json::Int(n as i64)))
            }
            "/api/warp" => Answer::json(&self.warp(&j)?),
            "/api/teleport" => Answer::json(&self.teleport(&j)?),
            "/api/pick" if self.desktop => Answer::json(&ootrr_web::native_pick::api(false, &j)?),
            "/api/settings" => Answer::json(&seeds::chosen(&j)?.json(self.data()?)?),
            "/api/reach" => {
                let (items, found): (Vec<String>, Vec<String>) = (texts(&j, "items"), texts(&j, "found"));
                Answer::json(&seeds::chosen(&j)?.reach(self.data()?, &refs(&items), &refs(&found))?)
            }
            "/api/deps" => {
                let node: &str = body::text(&j, "ref")?;
                Answer::json(&seeds::chosen(&j)?.deps(self.data()?, self.words()?, node)?)
            }
            "/api/editor/apply" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                Answer::json(&crate::editor::apply_edits(self.data_dir.as_deref(), &j)?)
            }
            _ => return Err(Fail::new(404, "no such endpoint")),
        })
    }

    pub fn answer(&self, r: &Req) -> Answer {
        let host: &str = r.head("host").unwrap_or("");
        let name: &str = host.rsplit_once(':').map(|h| h.0).unwrap_or(host);
        let live: bool = r.path.starts_with("/api/live");
        let out: Hr<Answer> = if !HOSTS.contains(&name) {
            Err(Fail::deny("open this by 127.0.0.1"))
        } else if r.head("origin").is_some_and(|o| o != format!("http://{host}")) && !live {
            Err(Fail::deny("another site asked for this"))
        } else {
            match r.method.as_str() {
                "GET" => self.get(r),
                "POST" if !live => self.post(r),
                "OPTIONS" if live => Ok(Answer { status: 204, open: true, ..Answer::bytes("text/plain", Vec::new()) }),
                _ => Err(Fail::new(405, "this endpoint does not take that method")),
            }
        };
        out.unwrap_or_else(|f| Answer { open: live && f.status != 403, ..Answer::fail(&f) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rq(method: &str, path: &str, heads: &[(&str, &str)], body: &str) -> Req {
        let mut h: Vec<(String, String)> = vec![("host".into(), "127.0.0.1:47822".into())];
        for (k, v) in heads {
            h.retain(|x| x.0 != *k);
            h.push((k.to_string(), v.to_string()));
        }
        Req { method: method.into(), path: path.into(), query: Vec::new(), heads: h, body: body.as_bytes().to_vec() }
    }

    #[test]
    fn only_this_computer_s_names_are_answered_and_other_sites_get_the_live_part_only() {
        let a: Api = Api::new(false, false);
        let status = |r: Req| a.answer(&r).status;
        assert_eq!(status(rq("GET", "/api/info", &[], "")), 200);
        assert_eq!(status(rq("GET", "/api/info", &[("host", "evil.example:47822")], "")), 403);
        assert_eq!(status(rq("GET", "/api/info", &[("origin", "https://evil.example")], "")), 403);
        assert_eq!(status(rq("GET", "/api/info", &[("origin", "http://127.0.0.1:47822")], "")), 200);
        assert_eq!(status(rq("POST", "/api/settings", &[("content-type", "text/plain")], "{}")), 415);
        assert_eq!(status(rq("GET", "/api/maps", &[], "")), 409);
        assert_eq!(status(rq("GET", "/api/nothing", &[], "")), 404);
        assert_eq!(status(rq("DELETE", "/api/info", &[], "")), 405);
        let o: Answer = a.answer(&rq("OPTIONS", "/api/live", &[("origin", "https://any.example")], ""));
        assert_eq!((o.status, o.open), (204, true));
        assert_eq!(status(rq("OPTIONS", "/api/info", &[("origin", "https://any.example")], "")), 403);
        assert_eq!(status(rq("POST", "/api/live", &[], "{}")), 405);
        assert_eq!(status(rq("GET", "/api/live", &[("origin", "https://any.example")], "")), 200);
    }

    #[test]
    fn the_page_is_told_whether_to_ask_for_a_running_game() {
        for (desktop, look, want) in [(true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
            assert_eq!(Api::new(desktop, look).info().get("live"), Some(&Json::Bool(want)), "{desktop} {look}");
        }
    }

    fn deps(a: &Api, node: &str, race: bool) -> (u16, Json) {
        let s: String = ootrr_core::settings::Settings::default().encode().unwrap();
        let b: String = format!("{{\"ref\":\"{node}\",\"settings_string\":\"{s}\",\"race\":{race}}}");
        let out: Answer = a.answer(&rq("POST", "/api/deps", &[("content-type", "application/json")], &b));
        let j: Json = body::json(&rq("POST", "/", &[("content-type", "application/json")], &String::from_utf8(out.body).unwrap())).unwrap();
        (out.status, j)
    }

    fn labels(j: &Json, out: &mut Vec<String>) {
        if let Some(l) = j.get("label").and_then(Json::as_str).filter(|_| j.get("t").and_then(Json::as_str) == Some("go")) {
            out.push(l.to_string());
        }
        for k in ["items"] {
            for x in j.get(k).and_then(Json::as_arr).unwrap_or(&[]) {
                labels(x, out);
            }
        }
        if let Some(n) = j.get("need") {
            labels(n, out);
        }
    }

    #[test]
    fn the_deps_endpoint_answers_a_check_a_bad_ref_a_race_and_the_two_longshot_holders() {
        let a: Api = Api::new(false, false);
        let (st, j): (u16, Json) = deps(&a, "check:ZD Shop Left Side Bottom Right", false);
        assert_eq!(st, 200);
        for k in ["r", "kind", "label", "also", "note", "need"] {
            assert!(j.get(k).is_some(), "{k}");
        }
        assert_eq!(j.get("kind").and_then(Json::as_str), Some("check"));
        assert_eq!(j.get("need").and_then(|n| n.get("t")).and_then(Json::as_str), Some("all"));
        let (st, j): (u16, Json) = deps(&a, "check:No Such Check", false);
        assert_eq!(st, 422);
        assert!(j.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("No Such Check")), "{j:?}");
        let (st, j): (u16, Json) = deps(&a, "check:ZD Shop Left Side Bottom Right", true);
        assert_eq!(st, 422);
        assert_eq!(j.get("error").and_then(Json::as_str), Some(crate::deps::RACE));
        let (st, j): (u16, Json) = deps(&a, "item:Progressive Hookshot#2", false);
        assert_eq!(st, 200);
        assert_eq!(j.get("need").and_then(|n| n.get("t")).and_then(Json::as_str), Some("of"));
        let mut l: Vec<String> = Vec::new();
        labels(&j, &mut l);
        assert_eq!(l, ["Graveyard Dampe Race Hookshot Chest", "Water Temple Longshot Chest"]);
        let none: Answer = a.answer(&rq("POST", "/api/deps", &[("content-type", "application/json")], "{}"));
        assert_eq!(none.status, 400);
    }

    fn warp_post(a: &Api, body: &str) -> (u16, String) {
        let r: Answer = a.answer(&rq("POST", "/api/warp", &[("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")], body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    #[test]
    fn a_warp_is_taken_only_from_a_request_that_names_this_program_as_its_origin() {
        let a: Api = Api::new(false, false);
        let post = |heads: &[(&str, &str)]| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let r: Answer = a.answer(&rq("POST", "/api/warp", &h, "{}"));
            (r.status, String::from_utf8(r.body).unwrap())
        };
        assert_eq!(post(&[]).0, 403);
        assert_eq!(post(&[("origin", "https://evil.example")]).0, 403);
        assert_eq!(post(&[("origin", "http://127.0.0.1:1")]).0, 403);
        let (st, t): (u16, String) = post(&[("origin", "http://127.0.0.1:47822")]);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
    }

    #[test]
    fn the_games_are_listed_only_when_the_page_asks_from_its_own_origin() {
        let probe = |q: &str, o: Option<&str>| {
            let mut r: Req = rq("GET", "/api/live", &o.map(|o| vec![("origin", o)]).unwrap_or_default(), "");
            r.query = if q.is_empty() { Vec::new() } else { vec![("probe".to_string(), q.to_string())] };
            probing(&r)
        };
        assert!(probe("1", None) && probe("1", Some("http://127.0.0.1:47822")));
        assert!(!probe("", None) && !probe("0", None) && !probe("1", Some("https://evil.example")));
        let d: PB = tools_dir("probe");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        let state = || Json::obj().with("live", true.into()).with("pid", Json::Int(5));
        let mut j: Json = state();
        a.add_warp(&mut j, false);
        assert!(j.get("warp").is_none());
        assert_eq!(a.finder.asked(), 0);
        a.add_warp(&mut j, true);
        assert!(j.get("warp").is_some());
        assert_eq!(a.finder.asked(), 1);
        let mut off: Json = Json::obj().with("live", false.into());
        a.add_warp(&mut off, true);
        assert!(off.get("warp").is_none());
        assert_eq!(a.finder.asked(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tools_dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in [crate::warp::goto_of(&d), crate::warp::attach_of(&d)] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        d
    }

    #[test]
    fn a_warp_is_refused_with_its_reason_before_anything_is_read_or_run() {
        let (st, t): (u16, String) = warp_post(&Api::new(false, false), "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = warp_post(&Api::new(true, true), "{\"map\":\"A\",\"x\":1,\"y\":2,\"z\":3}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("refuse");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for (b, why) in [("{\"x\":1,\"y\":2,\"z\":3}", "map"), ("{\"map\":\"A\",\"x\":\"1\",\"y\":2,\"z\":3}", "x must be a number"), ("{\"map\":\"A\",\"x\":1,\"y\":2}", "z must be a number"), ("{\"map\":\"--age\",\"x\":1,\"y\":2,\"z\":3}", "not a map name")] {
            let (st, t): (u16, String) = warp_post(&a, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    fn teleport_post(a: &Api, origin: Option<&str>, body: &str) -> (u16, String) {
        let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
        if let Some(o) = origin {
            h.push(("origin", o));
        }
        let r: Answer = a.answer(&rq("POST", "/api/teleport", &h, body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    #[test]
    fn a_teleport_is_refused_with_its_reason_before_anything_is_run() {
        let own: Option<&str> = Some("http://127.0.0.1:47822");
        assert_eq!(teleport_post(&Api::new(false, false), None, "{}").0, 403);
        assert_eq!(teleport_post(&Api::new(false, false), Some("https://evil.example"), "{}").0, 403);
        let (st, t): (u16, String) = teleport_post(&Api::new(false, false), own, "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = teleport_post(&Api::new(true, true), own, "{\"map\":\"A\"}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("teleport");
        let a: Api = Api::new(true, true).with_tools(Some(d.clone()));
        for (b, why) in [("{}", "map"), ("{\"map\":\"--age\"}", "not a map name"), ("{\"map\":\"A b\"}", "not a map name")] {
            let (st, t): (u16, String) = teleport_post(&a, own, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        assert!(!a.warps.busy());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_without_the_tools_leaves_warping_off() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-map-api-none-{}", std::process::id()));
        assert!(Api::new(true, true).with_tools(Some(d)).tools.is_none());
        let e: PB = tools_dir("some");
        assert!(Api::new(true, true).with_tools(Some(e.clone())).tools.is_some());
        std::fs::remove_dir_all(&e).unwrap();
    }

    #[test]
    fn a_warp_nobody_started_is_told_unknown_and_a_bad_id_is_refused() {
        let a: Api = Api::new(false, false);
        let get = |id: &str| {
            let mut r: Req = rq("GET", "/api/warp", &[], "");
            r.query = vec![("id".to_string(), id.to_string())];
            let o: Answer = a.answer(&r);
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let (st, t): (u16, String) = get("41");
        assert!(st == 404 && t.contains("no warp has that id"), "{st} {t}");
        assert_eq!(get("x").0, 400);
        let id: u64 = a.warps.begin("A", [1.0, 2.0, 3.0]).unwrap();
        let (st, t): (u16, String) = get(&id.to_string());
        assert!(st == 200 && t.contains("\"state\":\"running\""), "{st} {t}");
    }

    #[test]
    fn a_folder_that_is_no_game_is_refused() {
        let a: Api = Api::new(false, false);
        let r: Answer = a.answer(&rq("POST", "/api/open", &[("content-type", "application/json")], "{\"game\":\"no/such/folder\"}"));
        assert_eq!(r.status, 422);
        assert_eq!(a.answer(&rq("GET", "/api/maps", &[], "")).status, 409);
    }
}
