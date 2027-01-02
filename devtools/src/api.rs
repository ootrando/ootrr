use std::io::Write;
use std::path::{Path as P, PathBuf as PB};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use ootrr_core::error::Res;
use ootrr_core::json::Json;
use ootrr_core::slice::data::Data;
use ootrr_web::body;
use ootrr_web::error::{Fail, Hr};
use ootrr_web::req::Req;

use crate::attach;
use crate::ear::{Ear, Facts};
use crate::files::Files;
use crate::flag_watch::{self, Watcher};
use crate::graph_live::{Group, Groups};
use crate::fills::Fills;
use crate::gs;
use crate::gs_map::{self, Index as GsIndex, RegionCatalog};
use crate::library::{COMMIT, Library};
use crate::live::Live;
use crate::logic_win;
use crate::mods;
use crate::names::Names;
use crate::page;
use crate::place;
use crate::mat::V3;
use crate::romfs_tree::changes::{ChangeSet, Scan, State};
use crate::romfs_tree::details::{self, Facts as Known};
use crate::romfs_tree::diff as romfs_diff;
use crate::romfs_tree::layout::Layout;
use crate::romfs_tree::search::search;
use crate::romfs_tree::tree::{Index as TreeIndex, Look, Page, children};
use std::collections::BTreeMap as BM;
use crate::seeds;
use crate::spots;
use crate::warp::{self, Finder, Row, Warps};
use crate::words::Words;

pub const HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const MAX_TILES: usize = 64;
const SIZES_MARKS: [&str; 4] = ["enemy_sizes.json", "enemy_kinds.json", "enemy_placements.json", "gates.json"];

fn same_dir(a: &P, b: &P) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

pub struct Answer {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
    pub open: bool,
}

type FileStamp = (PB, Option<(std::time::SystemTime, u64)>);

fn file_stamp(p: &P) -> FileStamp {
    let meta: Option<(std::time::SystemTime, u64)> = std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    (p.to_path_buf(), meta)
}

fn dir_stamps(dir: Option<&P>, names: &[&str]) -> Vec<FileStamp> {
    let Some(d) = dir else {
        return Vec::new();
    };
    let mut out: Vec<FileStamp> = names.iter().map(|n| file_stamp(&d.join(n))).collect();
    let world: PB = d.join("logic").join("World");
    if world.is_dir() {
        out.push(file_stamp(&world));
        let mut kids: Vec<PB> = std::fs::read_dir(&world).into_iter().flatten().flatten().map(|e| e.path()).collect();
        kids.sort();
        for k in kids {
            out.push(file_stamp(&k));
        }
    }
    out
}

fn hash_stamp_val(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn mods_stamp(mods: &[mods::Mod]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let subdirs: [&str; 7] = ["Pack/Actor", "Banc", "Logic", "Event/EventFlow", "System/Resource", "AI", "Sequence"];
    for m in mods {
        hash_stamp_val(&mut h, m.root.to_string_lossy().as_bytes());
        for sub in subdirs {
            let dir: PB = sub.split('/').fold(m.root.clone(), |a, s| a.join(s));
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<(String, u64, u64)> = Vec::new();
            for e in rd.flatten() {
                let nm: String = e.file_name().to_string_lossy().into_owned();
                let (mt, sz): (u64, u64) = e
                    .metadata()
                    .ok()
                    .map(|md| {
                        let ns: u64 = md
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map_or(0, |d| d.as_nanos() as u64);
                        (ns, md.len())
                    })
                    .unwrap_or((0, 0));
                entries.push((nm, mt, sz));
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            for (nm, mt, sz) in entries {
                hash_stamp_val(&mut h, nm.as_bytes());
                hash_stamp_val(&mut h, &mt.to_le_bytes());
                hash_stamp_val(&mut h, &sz.to_le_bytes());
            }
        }
    }
    h
}

struct Shown {
    name: String,
    game: Option<PB>,
    open_game: PB,
    open_update: Option<PB>,
    mod_stamp: u64,
    mod_checked: std::time::Instant,
    lib: Library,
    flags: Option<crate::flags::FlagIndex>,
    skins: crate::skins::Cache,
    groups: Option<(String, Option<usize>, Arc<Groups>)>,
    tree: Option<TreeIndex>,
    facts: Known,
    worn: crate::skin_mod::Cache,
}

#[derive(Default, Clone)]
struct OpenPaths {
    game: String,
    update: String,
    mods: Vec<String>,
}

pub struct Api {
    names: Mutex<Option<(Vec<FileStamp>, Arc<Names>)>>,
    data: OnceLock<Data>,
    words: OnceLock<Words>,
    layout: OnceLock<Result<Layout, String>>,
    kinds: Mutex<Option<(Option<FileStamp>, Arc<BM<String, String>>)>>,
    changes: Scan,
    shown: Mutex<Option<Shown>>,
    live: OnceLock<Mutex<Live>>,
    why: Mutex<String>,
    desktop: bool,
    look: bool,
    tools: Option<PB>,
    longshot_mod: Option<PB>,
    data_dir: Mutex<Option<PB>>,
    paths: Mutex<OpenPaths>,
    warps: Warps,
    finder: Finder,
    ear: Mutex<Ear>,
    flag_watch: Watcher,
    control_pid: Mutex<Option<u32>>,
    placing: Mutex<()>,
    recoloring: Mutex<()>,
    lighting: Mutex<()>,
    behavior_live: Mutex<()>,
    skinning: Mutex<()>,
    editing: Mutex<()>,
    page_dir: Option<PB>,
    fills: Fills,
    gs_index: Mutex<Option<Arc<GsIndex>>>,
    gs_regions: Mutex<Option<(Vec<FileStamp>, Arc<RegionCatalog>)>>,
    open_gen: AtomicU64,
    loc_names: Mutex<Option<(u64, Arc<crate::actor_index::LocNames>)>>,
    loc_build: Mutex<()>,
    actors_index: Mutex<Option<(u64, Arc<crate::actor_index::ActorIndex>)>>,
    actors_build: Mutex<()>,
    minimap: Mutex<Option<crate::minimap::Store>>,
    score_port: Option<u16>,
    fight_mod: Option<PB>,
    fight_try: Option<crate::fight_try::Try>,
    hazard_try: crate::hazard_try::Tracker,
    gate_try: crate::gate_try::GateTry,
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
    pub fn bytes(kind: &'static str, body: Vec<u8>) -> Answer {
        Answer { status: 200, kind, body, open: false }
    }

    pub fn json(j: &Json) -> Answer {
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

fn fought(o: crate::fight::Out) -> Answer {
    Answer { status: o.0, ..Answer::json(&o.1) }
}

fn texts(j: &Json, k: &str) -> Vec<String> {
    j.get(k).and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).map(str::to_string).collect()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn is_data_edit_get(path: &str) -> bool {
    matches!(
        path,
        "/api/placements"
            | "/api/gates"
            | "/api/gates/zone-check"
            | "/api/gates/zone-new"
            | "/api/gates/chests"
            | "/api/gates/try"
            | "/api/enemies/placements"
            | "/api/enemies/gates"
            | "/api/enemies/goal"
            | "/api/enemies/kinds"
            | "/api/silver-rooms"
            | "/api/silver/targets"
            | "/api/gs/state"
            | "/api/gs/map"
    )
}

fn is_longshot_get(path: &str) -> bool {
    matches!(
        path,
        "/api/warp"
            | "/api/enemies/fills"
            | "/api/enemies/fill"
            | "/api/skin/recipes"
            | "/api/flags/live"
            | "/api/graph/live"
            | "/api/graph/active"
            | "/api/skin/mod"
            | "/api/ui/layout"
    ) || path.starts_with("/api/ui/asset/")
}

fn is_game_press(path: &str) -> bool {
    matches!(
        path,
        "/api/warp"
            | "/api/teleport"
            | "/api/game/spawn"
            | "/api/spawn"
            | "/api/live/control"
            | "/api/live/select"
            | "/api/silver/game"
            | "/api/recolor/game"
            | "/api/lighting/live/set"
            | "/api/lighting/live/batch"
            | "/api/lighting/live/reset"
            | "/api/lighting/live/time"
            | "/api/behavior/live"
            | "/api/skin/live"
            | "/api/editor/game"
            | "/api/hazards/try"
    )
}

fn press_line(ms: i64, r: &Req, a: &Answer) -> String {
    let cut = |b: &[u8]| String::from_utf8_lossy(b).chars().take(PRESS_CHARS).collect::<String>().replace(['\r', '\n'], " ");
    format!("press {ms} {} {} -> {} {}", r.path, cut(&r.body), a.status, cut(&a.body))
}

fn is_data_edit_post(path: &str) -> bool {
    matches!(
        path,
        "/api/placements/edit"
            | "/api/gates/edit"
            | "/api/gates/chest"
            | "/api/gates/try"
            | "/api/enemies/reshuffle"
            | "/api/enemies/place"
            | "/api/enemies/copy-age"
            | "/api/enemies/room"
            | "/api/silver-rooms"
            | "/api/gs/save"
            | "/api/gs/check-spot"
    )
}

fn is_longshot_post(path: &str) -> bool {
    matches!(
        path,
        "/api/warp"
            | "/api/teleport"
            | "/api/game/spawn"
            | "/api/spawn"
            | "/api/live/control"
            | "/api/silver/game"
            | "/api/recolor/game"
            | "/api/lighting/live/set"
            | "/api/lighting/live/batch"
            | "/api/lighting/live/reset"
            | "/api/lighting/live/time"
            | "/api/behavior/live"
            | "/api/skin/live"
            | "/api/skin/recipes"
            | "/api/skin/mod"
            | "/api/ui/layout"
            | "/api/editor/game"
    )
}

impl Api {
    pub fn new(desktop: bool, look: bool) -> Api {
        Api { names: Mutex::new(None), data: OnceLock::new(), words: OnceLock::new(), layout: OnceLock::new(), kinds: Mutex::new(None), changes: Scan::default(), shown: Mutex::new(None), live: OnceLock::new(), why: Mutex::new(String::new()), desktop, look, tools: None, longshot_mod: None, data_dir: Mutex::new(None), paths: Mutex::new(OpenPaths::default()), warps: Warps::default(), finder: Finder::default(), ear: Mutex::new(Ear::default()), flag_watch: Watcher::default(), control_pid: Mutex::new(None), placing: Mutex::new(()), recoloring: Mutex::new(()), lighting: Mutex::new(()), behavior_live: Mutex::new(()), skinning: Mutex::new(()), editing: Mutex::new(()), page_dir: None, fills: Fills::new(), gs_index: Mutex::new(None), gs_regions: Mutex::new(None), open_gen: AtomicU64::new(0), loc_names: Mutex::new(None), loc_build: Mutex::new(()), actors_index: Mutex::new(None), actors_build: Mutex::new(()), minimap: Mutex::new(None), score_port: None, fight_mod: None, fight_try: None, hazard_try: crate::hazard_try::Tracker::new(), gate_try: crate::gate_try::GateTry::new() }
    }

    pub fn with_score_port(mut self, port: Option<u16>) -> Api {
        self.score_port = port;
        self
    }

    pub fn score_port(&self) -> Option<u16> {
        self.score_port
    }

    pub fn scores_dir(&self) -> Option<PB> {
        self.remake_dir()
    }

    pub fn with_fight_mod(mut self, dir: Option<&P>) -> Res<Api> {
        if let Some(d) = dir {
            self.fight_mod = Some(crate::fight_mod::start(d, self.fight_game().as_deref(), self.remake_dir().as_deref())?);
        }
        Ok(self)
    }

    fn fight_tried(&self, o: crate::fight::Out) -> crate::fight::Out {
        if o.0 != 200 {
            return o;
        }
        let g: Json = match (&self.fight_mod, self.fight_game()) {
            (Some(m), Some(game)) => {
                let at: Option<(PB, u64)> = self.fight_try.as_ref().and_then(crate::fight_try::Try::mark);
                let open = || self.fight_try.as_ref().map(crate::fight_try::Try::open);
                let (g, swapped): (Json, bool) = crate::fight_mod::answer(m, &game, &o.1, &open);
                if swapped && let Some(t) = &self.fight_try {
                    t.wrote(at);
                }
                g
            }
            _ => Json::Null,
        };
        (o.0, o.1.with("game", g))
    }

    pub fn with_fight_play(mut self, hid: Option<&str>) -> Res<Api> {
        if let Some(h) = hid {
            let m: PB = self.fight_mod.clone().ok_or_else(|| ootrr_core::error::Error::Msg("--fight-play needs --fight-mod".to_string()))?;
            let tools: PB = self.tools.clone().ok_or_else(|| ootrr_core::error::Error::Msg("--fight-play needs --longshot-mod with the playtest tools".to_string()))?;
            self.fight_try = Some(crate::fight_try::Try::new(h, Box::new(crate::fight_try::Real::new(tools, m))));
        }
        Ok(self)
    }

    pub fn with_longshot_mod(mut self, dir: Option<PB>) -> Api {
        let dir: Option<PB> = dir.filter(|p| p.is_dir());
        self.tools = dir.as_deref().filter(|t| warp::tools_ok(t)).map(P::to_path_buf);
        self.longshot_mod = dir;
        self
    }

    fn longshot_mod_on(&self) -> bool {
        self.longshot_mod.is_some()
    }

    fn require_longshot_mod(&self) -> Hr<&P> {
        self.longshot_mod.as_deref().ok_or_else(|| Fail::new(404, "requires --longshot-mod"))
    }

    fn flight_drafts(&self) -> Option<PB> {
        crate::flights::file(self.longshot_mod.as_deref(), self.current_data_dir().as_deref())
    }

    fn gs_paths(&self) -> Hr<gs::Paths> {
        let dd: Option<PB> = self.current_data_dir();
        gs::find(&gs::dirs(dd.as_deref(), self.longshot_mod.as_deref()))
    }

    fn gs_index(&self) -> Option<Arc<GsIndex>> {
        if let Some(i) = lock(&self.gs_index).as_ref() {
            return Some(Arc::clone(i));
        }
        let got: GsIndex = self.with(|s| Ok(gs_map::scan(&mut s.lib))).ok()?;
        let a: Arc<GsIndex> = Arc::new(got);
        *lock(&self.gs_index) = Some(Arc::clone(&a));
        Some(a)
    }

    fn gs_need_index(&self) -> Hr<Arc<GsIndex>> {
        self.gs_index().ok_or_else(|| Fail::new(409, "no game folder is open, so the Gold Skulltulas of the maps are not known"))
    }

    fn gs_state(&self) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Option<Arc<GsIndex>> = self.gs_index();
        let why: &str = if idx.is_none() { "no game folder is open, so the maps, vanilla spots and rooms are not known" } else { "" };
        Ok(gs_map::state(idx.as_deref(), &l, &p, why))
    }

    fn gs_regions(&self) -> Hr<Arc<RegionCatalog>> {
        let wd: Option<PB> = self.world_dir();
        let rd: Option<PB> = self.remake_dir();
        let td: Option<PB> = self.tables_data_dir();
        let mut stamps: Vec<FileStamp> = dir_stamps(wd.as_deref(), &[]);
        if let Some(w) = wd.as_deref() {
            stamps.push(file_stamp(w));
            let mut kids: Vec<PB> = std::fs::read_dir(w).into_iter().flatten().flatten().map(|e| e.path()).collect();
            kids.sort();
            for k in kids {
                stamps.push(file_stamp(&k));
            }
        }
        stamps.extend(dir_stamps(rd.as_deref(), &["pots_remake.json", "grass_remake.json", "locations.json"]));
        stamps.extend(dir_stamps(td.as_deref(), &["enemy_placements.json", "gates.json"]));
        let mut g: MutexGuard<Option<(Vec<FileStamp>, Arc<RegionCatalog>)>> = lock(&self.gs_regions);
        if let Some((old, c)) = g.as_ref()
            && *old == stamps
        {
            return Ok(Arc::clone(c));
        }
        let loaded: Arc<RegionCatalog> = Arc::new(RegionCatalog::load(wd.as_deref(), rd.as_deref(), td.as_deref())?);
        *g = Some((stamps, Arc::clone(&loaded)));
        Ok(loaded)
    }

    fn gs_map(&self, name: &str) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        let cat: Arc<RegionCatalog> = self.gs_regions()?;
        self.with(|s| gs_map::map_view(&mut s.lib, &idx, &l, name, &cat))
    }

    fn gs_check(&self, j: &Json) -> Hr<Json> {
        let map: &str = body::text(j, "map")?;
        let spot: &Json = j.get("spot").filter(|s| s.as_obj().is_some()).ok_or_else(|| Fail::bad("spot must be an object"))?;
        let p: gs::Paths = self.gs_paths()?;
        let l: gs::Loaded = gs::load(&p)?;
        let idx: Arc<GsIndex> = self.gs_need_index()?;
        let cat: Arc<RegionCatalog> = self.gs_regions()?;
        let rule: Option<String> = match j.get("rule").and_then(Json::as_str) {
            Some(r) => Some(r.to_string()),
            None => spot.get("id").and_then(Json::as_str).and_then(|id| logic_win::pool_rule(self.world_dir().as_deref(), id)),
        };
        let a: gs_map::Ask = gs_map::Ask { map, spot, rule, catalog: &cat };
        self.with(|s| gs_map::check(&mut s.lib, &idx, &l, &a))
    }

    fn world_dir(&self) -> Option<PB> {
        self.remake_dir().and_then(|d| logic_win::world_dir(&[d]))
    }

    fn enemy_repo_root(&self) -> Option<PB> {
        if let Some(mk) = self.longshot_mod.as_deref() {
            let mk_data: PB = mk.join("data");
            if mk_data.join("enemy_placements.json").is_file() || mk_data.join("gates.json").is_file() {
                return Some(mk.to_path_buf());
            }
        }
        if let Some(dd) = self.current_data_dir()
            && (dd.join("enemy_placements.json").is_file() || dd.join("gates.json").is_file())
        {
            return dd.parent().map(P::to_path_buf);
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
            && t.join("data").join("enemy_placements.json").is_file()
        {
            return Some(t);
        }
        self.remake_dir().and_then(|d| d.parent().map(P::to_path_buf))
    }

    fn data_edit_on(&self) -> bool {
        self.longshot_mod_on()
            || self.current_data_dir().is_some_and(|dd| dd.join("enemy_placements.json").is_file() || dd.join("gates.json").is_file())
    }

    fn require_enemy_repo_root(&self) -> Hr<PB> {
        if !self.data_edit_on() {
            return Err(Fail::new(404, "requires --data or --longshot-mod"));
        }
        self.enemy_repo_root().ok_or_else(|| Fail::new(404, "no enemy data folder found"))
    }

    fn tables_data_dir(&self) -> Option<PB> {
        if let Some(mk) = self.longshot_mod.as_deref() {
            let mk_data: PB = mk.join("data");
            if mk_data.join("enemy_placements.json").is_file() || mk_data.join("gates.json").is_file() {
                return Some(mk_data);
            }
        }
        if let Some(dd) = self.current_data_dir()
            && (dd.join("enemy_placements.json").is_file()
                || dd.join("enemy_kinds.json").is_file()
                || dd.join("gates.json").is_file())
        {
            return Some(dd);
        }
        self.longshot_mod.as_deref()?;
        self.enemy_repo_root().map(|r| r.join("data"))
    }

    fn goal_tables(&self) -> crate::goals::Tables {
        if self.current_data_dir().is_none()
            && let Some(mk) = self.longshot_mod.as_deref()
            && let Some(r) = crate::goals::named_ref(mk)
        {
            return crate::goals::at_ref(mk, &r);
        }
        self.tables_data_dir().map(|d| crate::goals::Tables::folder(&d)).unwrap_or_default()
    }

    fn not_goal(&self) -> std::collections::BTreeSet<String> {
        let dirs: [Option<PB>; 2] = [self.goal_rules_dir(), self.tables_data_dir()];
        dirs.iter().flatten().map(|d| crate::tables::not_goal(d)).find(|s| !s.is_empty()).unwrap_or_default()
    }

    fn goal_rules_dir(&self) -> Option<PB> {
        self.longshot_mod.as_ref().map(|m| m.join("data"))
    }

    fn fight_game(&self) -> Option<PB> {
        lock(&self.shown).as_ref().and_then(|s| s.game.clone())
    }

    fn remake_dir(&self) -> Option<PB> {
        let ov: Option<PB> = self.current_data_dir();
        crate::editor::data_dir(ov.as_deref())
    }

    fn sizes_dir(&self) -> Option<PB> {
        let mk_data: Option<PB> = self.longshot_mod.as_deref().map(|m| m.join("data"));
        let own = |d: &PB| mk_data.as_deref().is_none_or(|m| !same_dir(m, d));
        let holds = |d: &PB| SIZES_MARKS.iter().any(|f| d.join(f).is_file());
        if let Some(dd) = self.current_data_dir()
            && own(&dd)
            && holds(&dd)
        {
            return Some(dd);
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
        {
            let d: PB = t.join("data");
            if own(&d) && holds(&d) {
                return Some(d);
            }
        }
        self.remake_dir().filter(own)
    }

    fn difficulty_dir(&self) -> Option<(PB, &'static str)> {
        if let Some(mk) = self.longshot_mod.as_deref()
            && mk.join("data").join("enemy_placements.json").is_file()
        {
            return Some((mk.join("data"), "modkit"));
        }
        if let Some(dd) = self.current_data_dir()
            && dd.join("enemy_placements.json").is_file()
        {
            return Some((dd, "data_dir"));
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
            && t.join("data").join("enemy_placements.json").is_file()
        {
            return Some((t.join("data"), "repo"));
        }
        self.remake_dir().map(|d| (d, "data_dir"))
    }

    fn gs_commit(&self, p: &gs::Paths, cur: &gs::Loaded, doc: &Json) -> Hr<Json> {
        let errs: Vec<String> = gs::check_doc(doc, &cur.classes);
        if !errs.is_empty() {
            return Err(Fail::new(422, &format!("{} is not saved: {}", gs::POSITIONS, errs.join("; "))));
        }
        let clean: Json = gs::clean(doc, &cur.classes);
        let idx: Option<Arc<GsIndex>> = self.gs_index();
        let wr: Option<Arc<RegionCatalog>> = if self.world_dir().is_some() || self.current_data_dir().is_none() {
            Some(self.gs_regions()?)
        } else {
            None
        };
        let mut warnings: Vec<String> = gs::doc_warnings_with(&clean, &cur.classes, wr.as_ref().map(|c| &c.world_set));
        if let Some(i) = &idx {
            warnings.extend(self.with(|s| gs_map::game_warnings(&mut s.lib, i, &cur.classes, &clean))?);
        }
        let v: String = gs::write(&p.positions, &clean)?;
        Ok(Json::obj()
            .with("ok", true.into())
            .with("saved_path", Json::Str(gs::shown(&p.positions)))
            .with("version", v.as_str().into())
            .with("warnings", Json::strs(warnings.iter().map(String::as_str)))
            .with("positions", clean))
    }

    fn gs_save(&self, j: &Json) -> Hr<Json> {
        let p: gs::Paths = self.gs_paths()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let cur: gs::Loaded = gs::load(&p)?;
        gs::fresh(&cur, j)?;
        let doc: Json = gs::from_body(j, &cur.doc)?;
        self.gs_commit(&p, &cur, &doc)
    }

    fn silver_file(&self) -> Hr<PB> {
        Ok(crate::silver_rooms::path(&self.require_enemy_repo_root()?))
    }

    fn silver_post(&self, j: &Json) -> Hr<Answer> {
        let f: PB = self.silver_file()?;
        let gf: PB = self.gates_file()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let mut shown: MutexGuard<Option<Shown>> = lock(&self.shown);
        let lib_opt: Option<&mut crate::library::Library> = shown.as_mut().map(|s| &mut s.lib);
        let (status, body): (u16, Json) = crate::silver_rooms::post(&f, &gf, j, lib_opt)?;
        Ok(Answer { status, ..Answer::json(&body) })
    }

    fn silver_gates(&self, map: &str) -> Hr<Json> {
        let Some(rk) = self.enemy_repo_root() else {
            return Ok(Json::obj());
        };
        let gf: PB = crate::gates::path(&rk);
        if !gf.is_file() {
            return Ok(Json::obj());
        }
        let listed: Json = {
            let _g: MutexGuard<()> = lock(&self.placing);
            crate::gates::list(&gf, None)?
        };
        let mut out: Vec<(String, Json)> = Vec::new();
        for (k, v) in listed.get("gates").and_then(Json::as_obj).unwrap_or(&[]) {
            if crate::gates::matches_map(k, v, map) {
                out.push((k.clone(), v.clone()));
            }
        }
        Ok(Json::Obj(out))
    }

    fn silver_targets(&self, map: &str) -> Hr<Json> {
        if !warp::plain_name(map) {
            return Err(Fail::bad("that is not a map name"));
        }
        let gates: Json = self.silver_gates(map)?;
        let chests: Result<Vec<Json>, Fail> = self.with(|s| {
            let files: Vec<String> = gs_map::files_of(&s.lib, map)?;
            let site: gs_map::Site = gs_map::site(&mut s.lib, &files)?;
            let mut out: Vec<Json> = Vec::new();
            for t in &site.things {
                if !t.gyaml.starts_with("Obj_TBox") {
                    continue;
                }
                let pos: Json = Json::Arr(
                    t.pos
                        .iter()
                        .map(|x| {
                            let r: f64 = (x * 1000.0).round() / 1000.0;
                            Json::Num(if r == 0.0 { 0.0 } else { r })
                        })
                        .collect(),
                );
                let room: Json = t.room.map_or(Json::Null, |v| Json::Int(v as i64));
                out.push(
                    Json::obj()
                        .with("hash", t.hash.to_string().as_str().into())
                        .with("gyaml", t.gyaml.as_str().into())
                        .with("pos", pos)
                        .with("room", room),
                );
            }
            Ok(out)
        });
        match chests {
            Ok(list) => Ok(Json::obj()
                .with("map", map.into())
                .with("gates", gates)
                .with("chests", Json::Arr(list))
                .with("game_open", true.into())),
            Err(f) if f.status == 409 => Ok(Json::obj()
                .with("map", map.into())
                .with("gates", gates)
                .with("chests", Json::Arr(Vec::new()))
                .with("game_open", false.into())
                .with("why", f.msg.as_str().into())),
            Err(f) => Err(f),
        }
    }

    fn silver_game(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("silver editing needs tools/game/ls4ctl.py"));
        }
        let op: crate::silver_live::Op = crate::silver_live::parse(j)?;
        let (row, here): (Row, String) = self.game_ctl(false)?;
        crate::silver_live::validate(&op, Some(&here))?;
        let target: String = warp::target(&row);
        let argv: Vec<String> = crate::silver_live::argv(crate::silver_live::python_bin(), tools, &target, &op);
        let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let sink: Arc<Mutex<String>> = Arc::clone(&text);
        let got: Result<Option<i32>, String> = warp::run(
            &argv,
            std::time::Duration::from_secs(5),
            Arc::new(move |l: &str| lock(&sink).push_str(&format!("{l}\n"))),
        );
        let out: String = lock(&text).clone();
        match got {
            Ok(Some(0)) => crate::silver_live::reply(&out).map_err(|e| Fail::new(502, &e)),
            Ok(Some(code)) => {
                let msg: String = match crate::silver_live::last_line(&out) {
                    Some(l) => format!("silver command failed (code {code}): {l}"),
                    None => format!("silver command failed (code {code})"),
                };
                Err(Fail::new(502, &msg))
            }
            Ok(None) => Err(Fail::new(504, "the silver tool did not finish within 5 s")),
            Err(e) => Err(Fail::new(500, &e)),
        }
    }

    fn recolor_game(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("actor recolor needs tools/game/ls4ctl.py"));
        }
        let op: crate::recolor::Op = crate::recolor::parse(j)?;
        let (row, _): (Row, String) = self.game_ctl(false)?;
        let Ok(_guard) = self.recoloring.try_lock() else {
            return Err(no("a recolor command is already running"));
        };
        let target: String = warp::target(&row);
        crate::recolor::execute(tools, &target, &op)
    }

    fn darkness_config_path(&self) -> Option<PB> {
        if let Some(dd) = self.current_data_dir()
            && dd.join(crate::lighting::FILE).is_file()
        {
            return Some(dd.join(crate::lighting::FILE));
        }
        if let Some(mk) = self.longshot_mod.as_deref()
            && let Ok(t) = crate::export::default_target(mk)
        {
            let p: PB = t.join("data").join(crate::lighting::FILE);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(rd) = self.remake_dir() {
            let p: PB = rd.join(crate::lighting::FILE);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(dd) = self.current_data_dir()
            && dd.is_dir()
        {
            return Some(dd.join(crate::lighting::FILE));
        }
        None
    }

    fn lighting_config_get(&self) -> Hr<Json> {
        let p: Option<PB> = self.darkness_config_path();
        crate::lighting::read_config(p.as_deref())
    }

    fn lighting_config_post(&self, j: &Json) -> Hr<Json> {
        let p: PB = self
            .darkness_config_path()
            .ok_or_else(|| Fail::new(409, "no editable data directory is open for darkness_config.json"))?;
        crate::lighting::write_config(&p, j)
    }

    fn lighting_target(&self, pid_opt: Option<u32>) -> Hr<(&P, String, Option<u32>, String)> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("lighting needs tools/game/ls4ctl.py"));
        }
        if let Some(pid) = pid_opt {
            let found: Option<Result<Row, String>> = self.found(Some(pid));
            if let Some(why) = warp::why_not(true, Some(pid), false, found.as_ref()) {
                return Err(no(&why));
            }
            let Some(Ok(row)) = found else {
                return Err(no("no control pipe was found for this game"));
            };
            let map: String = self
                .live_now()
                .ok()
                .filter(|st| st.get("pid").and_then(Json::as_i64) == Some(i64::from(pid)))
                .and_then(|st| st.get("map").and_then(Json::as_str).map(str::to_string))
                .unwrap_or_default();
            return Ok((tools, warp::target(&row), Some(row.pid), map));
        }
        let (row, here): (Row, String) = self.game_ctl(false)?;
        Ok((tools, warp::target(&row), Some(row.pid), here))
    }

    fn lighting_live(&self, pid_opt: Option<u32>) -> Hr<Json> {
        let games_doc: Json = self.live_games()?;
        let games: Json = games_doc.get("games").cloned().unwrap_or_else(|| Json::Arr(Vec::new()));
        let target_pid: Json = games_doc.get("target_pid").cloned().unwrap_or(Json::Null);
        let offline = |reason: &str, pid: Option<u32>, map: &str| {
            Json::obj()
                .with("ok", true.into())
                .with("connected", false.into())
                .with("reason", reason.into())
                .with("games", games.clone())
                .with("targetPid", target_pid.clone())
                .with("pid", pid.map(|v| Json::Int(i64::from(v))).unwrap_or(Json::Null))
                .with("map", map.into())
                .with("palettes", Json::Arr(Vec::new()))
                .with("values", Json::Arr(Vec::new()))
        };
        let (tools, target, pid, map): (&P, String, Option<u32>, String) = match self.lighting_target(pid_opt) {
            Ok(t) => t,
            Err(f) => return Ok(offline(&f.msg, pid_opt, "")),
        };
        let _guard: MutexGuard<()> = lock(&self.lighting);
        match crate::lighting::live_get(tools, &target) {
            Ok(mut doc) => {
                if doc.get("ok").and_then(Json::as_bool) == Some(false) {
                    let why: String = doc
                        .get("error")
                        .and_then(Json::as_str)
                        .unwrap_or("live lighting query failed")
                        .to_string();
                    return Ok(offline(&why, pid, &map));
                }
                doc.put("ok", true.into());
                doc.put("connected", true.into());
                doc.put("games", games);
                doc.put("targetPid", target_pid);
                doc.put("pid", pid.map(|v| Json::Int(i64::from(v))).unwrap_or(Json::Null));
                doc.put("map", map.as_str().into());
                Ok(doc)
            }
            Err(f) => Ok(offline(&f.msg, pid, &map)),
        }
    }

    fn lighting_live_set(&self, j: &Json) -> Hr<Json> {
        let pid: Option<u32> = crate::lighting::parse_pid_opt(j)?;
        let (name, factor): (String, f64) = crate::lighting::parse_set(j)?;
        let (tools, target, _, _): (&P, String, Option<u32>, String) = self.lighting_target(pid)?;
        let _guard: MutexGuard<()> = lock(&self.lighting);
        crate::lighting::live_set(tools, &target, &name, factor)
    }

    fn lighting_live_batch(&self, j: &Json) -> Hr<Json> {
        let pid: Option<u32> = crate::lighting::parse_pid_opt(j)?;
        let (factors, reset_first): (Vec<(String, f64)>, bool) = crate::lighting::parse_batch(j)?;
        let (tools, target, _, _): (&P, String, Option<u32>, String) = self.lighting_target(pid)?;
        let _guard: MutexGuard<()> = lock(&self.lighting);
        crate::lighting::live_batch(tools, &target, &factors, reset_first)
    }

    fn lighting_live_reset(&self, j: &Json) -> Hr<Json> {
        let pid: Option<u32> = crate::lighting::parse_pid_opt(j)?;
        let (tools, target, _, _): (&P, String, Option<u32>, String) = self.lighting_target(pid)?;
        let _guard: MutexGuard<()> = lock(&self.lighting);
        crate::lighting::live_reset(tools, &target)
    }

    fn lighting_live_time(&self, j: &Json) -> Hr<Json> {
        let pid: Option<u32> = crate::lighting::parse_pid_opt(j)?;
        let hour: i64 = crate::lighting::parse_time(j)?;
        let (tools, target, _, _): (&P, String, Option<u32>, String) = self.lighting_target(pid)?;
        let _guard: MutexGuard<()> = lock(&self.lighting);
        crate::lighting::live_time(tools, &target, hour)
    }

    fn behavior_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("live behavior debugging needs tools/game/ls4ctl.py"));
        }
        let op: crate::fight_live::Op = crate::fight_live::parse(j)?;
        let (row, _): (Row, String) = self.game_ctl(false)?;
        let Ok(_guard) = self.behavior_live.try_lock() else {
            return Err(no("a live behavior command is already running"));
        };
        let target: String = warp::target(&row);
        crate::fight_live::execute(tools, &target, &op)
    }

    fn skin_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let op: crate::skin_live::Op = crate::skin_live::op(j).map_err(|why| Fail::bad(&why))?;
        let reply = |ready: bool, text: &str| Json::obj().with("ready", ready.into()).with("text", text.into());
        let pack: Result<PB, String> = match self.game_ctl(false) {
            Ok((row, _)) => crate::skin_live::pack_of(&row.run, &warp::manifest_of),
            Err(f) => Err(f.msg),
        };
        let pack: PB = match (pack, &op) {
            (Ok(p), _) => p,
            (Err(why), crate::skin_live::Op::Status) => return Ok(reply(false, &why)),
            (Err(why), _) => return Err(no(&why)),
        };
        let _g: MutexGuard<()> = lock(&self.skinning);
        match op {
            crate::skin_live::Op::Status => Ok(reply(true, "The running game can show skins.")),
            crate::skin_live::Op::Clear => {
                let text: String = crate::skin_live::clear(&pack).map_err(|why| no(&why))?;
                Ok(reply(true, &text))
            }
            crate::skin_live::Op::Show => {
                let (skin, parts): (String, Vec<ootrr_core::tex::parts::Part>) = crate::skins::parse_ready(j).map_err(|why| Fail::bad(&why))?;
                let got: Result<Vec<u8>, String> = self.with(|s| crate::skins::paint_png(&mut s.lib, &mut s.skins, &skin, &parts))?;
                let png: Vec<u8> = got.map_err(|why| Fail::new(404, &why))?;
                let text: String = crate::skin_live::write(&pack, &skin, &png).map_err(|why| no(&why))?;
                Ok(reply(true, &text))
            }
        }
    }

    fn editor_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("editor mode needs tools/game/ls4ctl.py"));
        }
        let op: crate::editor_live::Op = crate::editor_live::parse(j)?;
        let (row, here): (Row, String) = self.game_ctl(false)?;
        crate::editor_live::validate(&op, Some(&here))?;
        let _guard: MutexGuard<()> = lock(&self.editing);
        let target: String = warp::target(&row);
        crate::editor_live::run(tools, &target, &op)
    }

    pub fn page_file(&self, path: &str) -> Option<Vec<u8>> {
        page::get(Some(self.page_dir.as_deref()?), path).map(|f| f.1)
    }

    pub fn with_page_dir(mut self, dir: Option<PB>) -> Api {
        self.page_dir = dir;
        self
    }

    fn placements_file(&self) -> Hr<PB> {
        Ok(crate::placements::path(&self.require_enemy_repo_root()?))
    }

    fn place(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let rk: PB = self.require_enemy_repo_root()?;
        let c: place::Click = place::parse(j)?;
        place::placeable(&rk, &c.kind)?;
        let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&c.kind)?;
        let (base, age): (&str, &str) = (place::base_of(&c.variant), place::age_of(&c.variant));
        let _g: MutexGuard<()> = lock(&self.placing);
        let doc: Json = crate::placements::list(&f, Some(base))?;
        let rows: &[Json] = doc.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        place::crowd(rows, base, age, &c.kind)?;
        let rule: attach::Rule = attach::rule(kind, c.normal)?;
        let (put, spot, room): (Result<attach::Put, String>, Option<Json>, Option<i32>) = self.with(|s| {
            s.lib.def(&c.variant)?;
            place::settle(&mut s.lib, kind, &c, rule)
        })?;
        let put: attach::Put = place::aim(rule, put.map_err(|m| Fail::new(409, &format!("{} is refused: {m}", c.kind)))?, c.turn);
        let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
        let warning: Option<String> = self.with(|s| crate::movers::warn(&mut s.lib, &c.variant, put.at, &spot))?;
        let ver: &str = doc.get("version").and_then(Json::as_str).unwrap_or("");
        let add: Json = Json::obj().with("op", "add".into()).with("version", ver.into()).with("record", place::record(&c, &put, base, age, spot, room));
        let done: Json = crate::placements::edit(&f, &add)?;
        Ok(match warning {
            Some(w) => done.with("warning", w.as_str().into()),
            None => done,
        })
    }

    fn goal(&self, variant: &str) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: &P = self.require_longshot_mod()?;
        let listed: Json = crate::placements::list(&f, None)?;
        let rows: &[Json] = listed.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let not_goal: std::collections::BTreeSet<String> = crate::tables::not_goal(&mk.join("data"));
        let n: usize = self.with(|s| Ok(crate::reshuffle::goal(&mut s.lib, variant, rows, &not_goal)?.len()))?;
        Ok(Json::obj().with("map", variant.into()).with("in_goal", Json::Int(n as i64)).with("target", Json::Int((crate::reshuffle::TIMES * n) as i64)))
    }

    fn reshuffle(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let mk: &P = self.require_longshot_mod()?;
        let variant: String = body::text(j, "map")?.to_string();
        let target: Option<usize> = match j.get("target") {
            None | Some(Json::Null) => None,
            Some(v) => Some(v.as_f64().filter(|x| *x >= 0.0 && x.fract() == 0.0 && *x <= crate::reshuffle::MOST as f64).ok_or_else(|| Fail::bad(&format!("target must be a whole number from 0 to {}", crate::reshuffle::MOST)))? as usize),
        };
        let names: Arc<Names> = self.names()?;
        let listed: Json = crate::placements::list(&f, None)?;
        let job: crate::reshuffle::Job = crate::reshuffle::Job { variant, target, seed: crate::reshuffle::seed(), stamp: crate::reshuffle::today() };
        let out: crate::reshuffle::Out = self.with(|s| {
            s.lib.def(&job.variant)?;
            let game: &P = s.game.as_deref().ok_or_else(|| ootrr_core::error::Error::Msg("a reshuffle reads the game from one folder or package, and this program was opened with an update as well".into()))?;
            let mut rf: ootrr_core::romfs::Romfs = ootrr_core::romfs::Romfs::open(game)?;
            crate::reshuffle::plan(&mut s.lib, &names, &mut rf, &mk.join("data"), &listed, &job)
        })?;
        Ok(out.summary.with("batch", out.batch))
    }

    fn copy_age(&self, j: &Json) -> Hr<Json> {
        let f: PB = self.placements_file()?;
        let rk: PB = self.require_enemy_repo_root()?;
        let _g: MutexGuard<()> = lock(&self.placing);
        let base: &str = place::base_of(body::text(j, "map")?);
        let doc: Json = crate::placements::list(&f, Some(base))?;
        let rows: &[Json] = doc.get("placements").and_then(Json::as_arr).unwrap_or(&[]);
        let p: crate::copy_age::Plan = crate::copy_age::plan(rows, j)?;
        place::placeable(&rk, &p.kind)?;
        let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&p.kind)?;
        place::crowd(rows, &p.base, p.age, &p.kind)?;
        if !self.with(|s| Ok(s.lib.def(&p.to).is_ok()))? {
            return Err(crate::copy_age::no_variant(&p));
        }
        let put: Result<attach::Put, String> = self.with(|s| crate::copy_age::settle(&mut s.lib, &p, kind))?;
        let put: attach::Put = put.map_err(|m| crate::copy_age::refused(&p, &m))?;
        let (spot, room): (Option<Json>, Option<i32>) = self.with(|s| place::measure(&mut s.lib, &p.to, kind, put.at))?;
        let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
        Ok(crate::copy_age::finish(&p, &put, spot, room))
    }

    fn respot(&self, cur: Option<&Json>, j: Json) -> Hr<Json> {
        let j: Json = if let Some(a) = crate::respot::ask(cur, &j)? {
            let kind: &ootrr_core::enemy_rando::data::Kind = place::kind_of(&a.kind)?;
            let v: Option<String> = self.with(|s| Ok(a.variants.iter().find(|v| s.lib.def(v).is_ok()).cloned()))?;
            let v: String = v.ok_or_else(|| Fail::new(409, &format!("no map named {} is in this game folder, so the moved enemy's spot can't be measured", a.variants.join(" or "))))?;
            let (spot, _): (Option<Json>, Option<i32>) = self.with(|s| place::measure(&mut s.lib, &v, kind, a.at))?;
            let spot: Json = spot.ok_or_else(|| place::too_tight(kind))?;
            crate::respot::with_spot(&j, spot)
        } else {
            j
        };
        if let Some(a) = crate::respot::ask_alt(cur, &j)? {
            let v: Option<String> = self.with(|s| Ok(a.variants.iter().find(|v| s.lib.def(v).is_ok()).cloned()))?;
            let v: String = v.ok_or_else(|| Fail::new(409, &format!("no map named {} is in this game folder, so the moved alt_spot can't be measured", a.variants.join(" or "))))?;
            let parent_spot: Option<&Json> = cur.and_then(|c| c.get("spot"));
            let spot: Json = self.with(|s| place::measure_floor(&mut s.lib, &v, a.at, parent_spot))?;
            return Ok(crate::respot::with_alt_spot(&j, spot));
        }
        Ok(j)
    }

    fn gates_file(&self) -> Hr<PB> {
        Ok(crate::gates::path(&self.require_enemy_repo_root()?))
    }

    fn hazards_file(&self) -> Hr<PB> {
        if let Some(dd) = self.current_data_dir()
            && dd.join("extra_hazards.json").is_file()
        {
            return Ok(dd.join("extra_hazards.json"));
        }
        if let Some(rk) = self.enemy_repo_root() {
            let p: PB = crate::hazards::path(&rk);
            if p.is_file() {
                return Ok(p);
            }
        }
        if let Some(dd) = self.remake_dir() {
            return Ok(dd.join("extra_hazards.json"));
        }
        if let Some(rk) = self.enemy_repo_root() {
            return Ok(crate::hazards::path(&rk));
        }
        Err(Fail::new(404, "no extra_hazards.json folder found"))
    }

    fn hazard_try(&self, j: &Json) -> Hr<Json> {
        let map: &str = body::text(j, "map")?;
        if !warp::plain_name(map) {
            return Err(Fail::bad("invalid map name"));
        }
        let build_only: bool = j.get("build_only").and_then(Json::as_bool).unwrap_or(false);
        let fp: Option<PB> = self.hazards_file().ok();
        let (list, selected): (Vec<ootrr_core::difficulty::hazard_data::Hazard>, Option<ootrr_core::difficulty::hazard_data::Hazard>) = {
            let _g: MutexGuard<()> = lock(&self.placing);
            crate::hazard_try::resolve_hazards(fp.as_deref(), map, j)?
        };
        let game: PB = self.fight_game().ok_or_else(|| Fail::new(409, "no game folder is open"))?;
        let tools_for_launch: Option<PB> = if build_only {
            None
        } else {
            if !(self.desktop && self.look) {
                return Err(Fail::new(409, "this program isn't looking for a running game"));
            }
            let tools: &P = self.tools.as_deref().ok_or_else(|| Fail::new(409, warp::NEEDS_TOOLS))?;
            Some(tools.to_path_buf())
        };
        let (spot, yaw): (V3, f64) = selected.as_ref().map(crate::hazard_try::preview_pose).unwrap_or(([0.0; 3], 0.0));
        let out_root: PB = std::env::temp_dir().join("ootrr-devtools-hazard-try");
        let sel_id_str: Option<&str> = selected.as_ref().map(|h| h.id.as_str());
        let seq: u64 = self.hazard_try.begin(map, sel_id_str, &format!("Building hazard preview mod for {map}..."));
        let built: crate::hazard_try::BuildResult = crate::hazard_try::prepare_and_build(
            &self.hazard_try,
            seq,
            &game,
            &out_root,
            &list,
        )
        .map_err(|e| Fail::new(500, &e.to_string()))?;
        let launched: bool = tools_for_launch.is_some();
        let sel_id: Json = sel_id_str.map(Json::from).unwrap_or(Json::Null);
        let msg: String = if launched {
            format!("Built hazard preview mod ({} hazards) and launching Longshot directly at {map} [{:.2}, {:.2}, {:.2}].", built.staged_ids.len(), spot[0], spot[1], spot[2])
        } else {
            format!("Built hazard preview mod ({} hazards) for {map}.", built.staged_ids.len())
        };
        if let Some(tools) = tools_for_launch {
            self.hazard_try.set_starting(seq, &msg);
            crate::hazard_try::launch_async(self.hazard_try.clone(), seq, tools, built.mod_dir.clone(), map.to_string(), spot, yaw);
        } else {
            self.hazard_try.finish_ready(seq, &msg);
        }
        Ok(Json::obj()
            .with("ok", true.into())
            .with("map", map.into())
            .with("selected_id", sel_id)
            .with("staged_ids", Json::strs(built.staged_ids.iter().map(String::as_str)))
            .with("mod_dir", built.mod_dir.to_string_lossy().as_ref().into())
            .with("files_written", Json::Int(built.files_written as i64))
            .with("preview_spot", crate::hazard_try::round_spot(spot))
            .with("preview_yaw", Json::Num(crate::hazard_try::round_yaw(yaw)))
            .with("launched", Json::Bool(launched))
            .with("seq", Json::Int(seq as i64))
            .with("message", msg.as_str().into()))
    }

    fn chest_files(&self) -> Hr<crate::chest_gates::Files> {
        let rk: PB = self.require_enemy_repo_root()?;
        crate::chest_gates::Files::read(&rk).ok_or_else(|| Fail::new(404, "the enemy data folder needs enemy_placements.json and gates.json for chest gates"))
    }

    fn chest_game(&self) -> Hr<crate::chest_gates::Game> {
        let game: Option<PB> = lock(&self.shown).as_ref().and_then(|s| s.game.clone());
        let g: PB = game.ok_or_else(|| Fail::new(409, "no single game folder is open: chest gates are checked against the game files before they are saved"))?;
        Ok(crate::chest_gates::Game::new(ootrr_core::romfs::Romfs::open(&g)?))
    }

    pub fn with_data_dir(self, data_dir: Option<PB>) -> Api {
        *lock(&self.data_dir) = data_dir.map(|p| normalize_data_dir(&p)).filter(|p| p.is_dir());
        self.invalidate_names();
        self
    }

    fn current_data_dir(&self) -> Option<PB> {
        lock(&self.data_dir).clone()
    }

    fn found(&self, pid: Option<u32>) -> Option<Result<Row, String>> {
        let cp: Option<u32> = {
            let mut g: MutexGuard<Option<u32>> = lock(&self.control_pid);
            match (*g, pid) {
                (Some(c), Some(p)) if c == p => Some(c),
                _ => {
                    *g = None;
                    None
                }
            }
        };
        let (tools, pid): (&P, u32) = (self.tools.as_deref()?, pid?);
        let rows: Result<Vec<Row>, String> = self.finder.rows_for(tools, pid)?;
        Some(rows.and_then(|r| warp::pick_for(&r, pid, &warp::manifest_of, &warp::takeover_of, cp)))
    }

    fn set_control(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let pid: Option<u32> = match j.get("pid") {
            None | Some(Json::Null) => None,
            Some(Json::Int(n)) => Some(u32::try_from(*n).ok().filter(|v| *v > 0).ok_or_else(|| Fail::bad("pid must be a positive integer"))?),
            Some(_) => return Err(Fail::bad("pid must be an integer or null")),
        };
        *lock(&self.control_pid) = pid;
        Ok(Json::obj().with("ok", true.into()).with("pid", pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null)))
    }

    fn select_live(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let pid: Option<u32> = match j.get("pid") {
            None | Some(Json::Null) => None,
            Some(Json::Int(n)) => Some(u32::try_from(*n).ok().filter(|v| *v > 0).ok_or_else(|| Fail::bad("pid must be a positive integer"))?),
            Some(_) => return Err(Fail::bad("pid must be an integer or null")),
        };
        self.live()?.set_target_pid(pid);
        {
            let mut cp: MutexGuard<Option<u32>> = lock(&self.control_pid);
            if *cp != pid {
                *cp = None;
            }
        }
        Ok(Json::obj().with("ok", true.into()).with("target_pid", pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null)))
    }

    fn game_pipe(&self) -> Hr<Result<(&P, u32, String), String>> {
        let off = |why: &str| Ok(Err(why.to_string()));
        if !(self.desktop && self.look) {
            return off("this program isn't looking for a running game");
        }
        let Some(tools) = self.tools.as_deref() else {
            return off("live flags need the playtest tools folder");
        };
        let pid: Option<u32> = self.live()?.game_pid();
        let Some(pid) = pid else {
            return off("no running game is connected");
        };
        let row: Row = match self.finder.rows_for(tools, pid) {
            None => return off("looking for the game's control pipe"),
            Some(Err(e)) => return off(&e),
            Some(Ok(rows)) => match rows.into_iter().find(|r| r.pid == pid && !r.pipe.is_empty()) {
                Some(r) => r,
                None => return off("this game has no control pipe: start it from the playtest tools or with HOS_CONTROL set"),
            },
        };
        Ok(Ok((tools, pid, warp::pipe_path(&row))))
    }

    fn flags_live(&self, want: &str, since: u64) -> Hr<Json> {
        Ok(match self.game_pipe()? {
            Err(why) => self.flag_watch.idle(&why, since),
            Ok((tools, pid, pipe)) => self.flag_watch.ask(tools, pid, &pipe, flag_watch::want_of(want), since),
        })
    }

    fn graph_live(&self, map: &str, mi: Option<usize>, key: &str, since: u64) -> Hr<Json> {
        let (tools, pid, pipe): (&P, u32, String) = match self.game_pipe()? {
            Err(why) => return Ok(self.flag_watch.graph_idle(&why, since)),
            Ok(t) => t,
        };
        let id: String = format!("{map}|{mi:?}|{key}");
        if !self.flag_watch.graph_is(&id) {
            let (rec, maps): (Option<Json>, Vec<String>) = self.with(|s| {
                let all: Json = crate::graph::map_graphs(&mut s.lib, map, mi)?;
                let rec: Option<Json> = all.get("groups").and_then(|g| g.get(key)).cloned();
                let maps: Vec<String> = rec.as_ref().and_then(|r| r.get("scene")).and_then(Json::as_str).map(|scene| crate::graph::maps_with(&s.lib.defs, scene)).unwrap_or_default();
                Ok((rec, maps))
            })?;
            let rec: Json = rec.ok_or_else(|| Fail::new(404, &format!("no logic group {key} on {map}")))?;
            self.flag_watch.set_graph(&id, Group::of(&rec), maps);
        }
        Ok(self.flag_watch.ask_graph(tools, pid, &pipe, since))
    }

    fn first_mod(&self, r: &Req) -> Hr<Option<usize>> {
        match r.param("mod") {
            Some("none") | Some("") => Ok(None),
            Some(t) => Ok(Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?)),
            None => self.with(|s| Ok(if s.lib.mods.is_empty() { None } else { Some(0) })),
        }
    }

    fn graph_active(&self, mi: Option<usize>) -> Hr<Json> {
        let (tools, pid, pipe): (&P, u32, String) = match self.game_pipe()? {
            Err(why) => return Ok(self.flag_watch.active_idle(&why)),
            Ok(t) => t,
        };
        let map: Option<String> = self.flag_watch.game_map();
        let groups: Option<Arc<Groups>> = match map.as_deref() {
            None => None,
            Some(m) => Some(self.with(|s| {
                if let Some((k, i, g)) = &s.groups
                    && k == m
                    && *i == mi
                {
                    return Ok(g.clone());
                }
                let base: String = ground_map(&s.lib.defs, m).unwrap_or_default();
                let g: Arc<Groups> = Arc::new(crate::graph::groups_on(&mut s.lib, &base, mi)?);
                s.groups = Some((m.to_string(), mi, g.clone()));
                Ok(g)
            })?),
        };
        let on: Option<(&str, &Groups)> = map.as_deref().zip(groups.as_deref());
        Ok(self.flag_watch.ask_active(tools, pid, &pipe, on))
    }
    fn live_games(&self) -> Hr<Json> {
        if !(self.desktop && self.look) {
            return Ok(Json::obj().with("live", false.into()).with("games", Json::Arr(Vec::new())));
        }
        let (target_pid, attached_pid): (Option<u32>, Option<u32>) = {
            let l: MutexGuard<'_, Live> = self.live()?;
            (l.target_pid(), l.attached_pid())
        };
        let mut by_pid: std::collections::BTreeMap<u32, (String, bool, String)> = std::collections::BTreeMap::new();
        for pid in ootrr_mem::game::list_pids() {
            by_pid.insert(pid, (String::new(), false, String::new()));
        }
        if let Some(tools) = self.tools.as_deref() {
            if let Some(Ok(rows)) = self.finder.all_rows(tools) {
                for row in rows {
                    let tk: bool = warp::takeover_of(&row.run);
                    by_pid.insert(row.pid, (row.user, tk, row.pipe));
                }
            }
        }
        let games: Vec<Json> = by_pid
            .into_iter()
            .map(|(pid, (user, tk, pipe))| {
                Json::obj()
                    .with("pid", Json::Int(i64::from(pid)))
                    .with("user", user.as_str().into())
                    .with("takeover", tk.into())
                    .with("pipe", pipe.as_str().into())
            })
            .collect();
        Ok(Json::obj()
            .with("target_pid", target_pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("attached_pid", attached_pid.map(|p| Json::Int(i64::from(p))).unwrap_or(Json::Null))
            .with("games", Json::Arr(games)))
    }

    fn pipe_of(&self, pid: u32) -> Option<String> {
        let rows: Vec<Row> = self.finder.rows_for(self.tools.as_deref()?, pid)?.ok()?;
        rows.iter().find(|r| r.pid == pid && !r.pipe.is_empty()).map(warp::pipe_path)
    }

    fn live_now(&self) -> Res<Json> {
        let pid: Option<u32> = self.live()?.attached_pid();
        let facts: Option<Facts> = lock(&self.ear).facts(Instant::now(), pid, &|p| self.pipe_of(p));
        Ok(self.live()?.state(facts.as_ref()))
    }

    fn live_state(&self, probe: bool) -> Res<Json> {
        let mut j: Json = self.live_now()?;
        self.add_warp(&mut j, probe);
        Ok(j)
    }

    fn add_warp(&self, j: &mut Json, probe: bool) {
        if self.longshot_mod_on() && probe && j.get("live").and_then(Json::as_bool) == Some(true) {
            let pid: Option<u32> = j.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
            let why: Option<String> = warp::why_not(self.tools.is_some(), pid, self.warps.busy(), self.found(pid).as_ref());
            j.put("warp", Json::obj().with("ok", why.is_none().into()).with("why", why.unwrap_or_default().into()));
        }
    }

    fn game(&self) -> Hr<(Row, String)> {
        self.game_ctl(true)
    }

    fn game_ctl(&self, check_busy: bool) -> Hr<(Row, String)> {
        let no = |m: &str| Fail::new(409, m);
        let state: Json = self.live_now()?;
        if state.get("live").and_then(Json::as_bool) != Some(true) {
            return Err(no("no running game is connected"));
        }
        let pid: Option<u32> = state.get("pid").and_then(Json::as_i64).and_then(|p| u32::try_from(p).ok());
        let here: &str = state.get("map").and_then(Json::as_str).unwrap_or("");
        let found: Option<Result<Row, String>> = self.found(pid);
        if let Some(why) = warp::why_not(true, pid, check_busy && self.warps.busy(), found.as_ref()) {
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
        self.warps.start(id, warp::teleport_command("python", tools, &warp::target(&row), map));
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
        let (row, here): (Row, String) = self.game_ctl(false)?;
        if warp::family(&here) != warp::family(map) {
            return Err(no(&format!("the game is in {here}; a warp works inside the game's own map, and this is {map}")));
        }
        let floor: Result<V3, String> = self.with(|s| {
            if !s.lib.defs.iter().any(|d| d.base == map) {
                return Ok(Err(format!("{map} is no map of the open game")));
            }
            let n: Arc<Names> = self.names()?;
            Ok(spots::floor_under(&mut s.lib, &n, map, at))
        })?;
        let floor: V3 = floor.map_err(|m| no(&m))?;
        let id: u64 = self.warps.begin(map, floor).map_err(|m| no(&m))?;
        self.warps.start(id, warp::warp_command("python", tools, &warp::target(&row), map, floor));
        Ok(Json::obj().with("id", Json::Int(id as i64)).with("at", Json::Arr(floor.iter().map(|v| Json::Num(*v)).collect())))
    }

    fn spawn(&self, j: &Json) -> Hr<Json> {
        let no = |m: &str| Fail::new(409, m);
        if !(self.desktop && self.look) {
            return Err(no("this program isn't looking for a running game"));
        }
        let tools: &P = self.tools.as_deref().ok_or_else(|| no(warp::NEEDS_TOOLS))?;
        if !warp::ls4ctl_of(tools).is_file() {
            return Err(no("spawn needs tools/game/ls4ctl.py"));
        }
        let kind: &str = body::text(j, "kind")?;
        if !warp::plain_name(kind) {
            return Err(Fail::bad("that is not an actor kind name"));
        }
        let asked: Option<V3> = spawn_at(j)?;
        let ground: bool = match j.get("ground") {
            None | Some(Json::Null) => false,
            Some(v) => v.as_bool().ok_or_else(|| Fail::bad("ground must be true or false"))?,
        };
        let (row, here): (Row, String) = self.game_ctl(false)?;
        let landed: Option<(V3, &'static str)> = match asked {
            Some(p) if ground => Some(ground_spot(p, self.spawn_floors(&here, p).as_deref())),
            _ => None,
        };
        let at: Option<V3> = landed.map(|l| l.0).or(asked);
        let id: u64 = self.warps.begin_spawn(&here, at.unwrap_or([0.0; 3]), kind).map_err(|m| no(&m))?;
        self.warps.start(id, warp::spawn_command("python", tools, &warp::target(&row), kind, at));
        let mut out: Json = Json::obj().with("id", Json::Int(id as i64)).with("kind", kind.into());
        if let Some((p, how)) = landed {
            out = out.with("at", Json::Arr(p.iter().map(|v| Json::Num(*v)).collect())).with("ground", how.into());
        }
        Ok(out)
    }

    fn spawn_floors(&self, here: &str, p: V3) -> Option<Vec<f64>> {
        let got: Hr<Option<Vec<f64>>> = self.with(|s| {
            let Some(map) = ground_map(&s.lib.defs, here) else {
                return Ok(None);
            };
            Ok(gs_map::floor_heights(&mut s.lib, &map, p[0], p[2]).ok())
        });
        got.ok().flatten()
    }

    fn names(&self) -> Res<Arc<Names>> {
        let ov: Option<PB> = self.current_data_dir();
        let dir: Option<PB> = crate::editor::data_dir(ov.as_deref());
        let stamps: Vec<FileStamp> = dir_stamps(dir.as_deref(), &["locations.json", "pots_remake.json", "grass_remake.json", "rocks_catalog.json", "free_remake.json"]);
        let mut g: MutexGuard<Option<(Vec<FileStamp>, Arc<Names>)>> = lock(&self.names);
        if let Some((old, n)) = g.as_ref()
            && *old == stamps
        {
            return Ok(Arc::clone(n));
        }
        let loaded: Arc<Names> = Arc::new(Names::load_from(dir.as_deref())?);
        *g = Some((stamps, Arc::clone(&loaded)));
        Ok(loaded)
    }

    fn invalidate_names(&self) {
        *lock(&self.names) = None;
        *lock(&self.gs_regions) = None;
        *lock(&self.kinds) = None;
    }

    fn data(&self) -> Res<&Data> {
        once(&self.data, Data::load)
    }

    fn words(&self) -> Res<&Words> {
        once(&self.words, crate::need::words)
    }

    fn layout(&self) -> Result<&Layout, &str> {
        self.layout
            .get_or_init(|| match self.longshot_mod.as_deref().map(|m| m.join("data").join("romfs-layout.json")).filter(|f| f.exists()) {
                Some(f) => Layout::load(&f).map_err(|e| e.to_string()),
                None => Layout::builtin().map_err(|e| e.to_string()),
            })
            .as_ref()
            .map_err(String::as_str)
    }

    fn kinds(&self) -> Arc<BM<String, String>> {
        let root: Option<PB> = self.enemy_repo_root();
        let stamp: Option<FileStamp> = root.as_deref().map(|r| file_stamp(&r.join("data").join("enemy_kinds.json")));
        let mut g: MutexGuard<Option<(Option<FileStamp>, Arc<BM<String, String>>)>> = lock(&self.kinds);
        if let Some((old, cached)) = g.as_ref()
            && *old == stamp
        {
            return Arc::clone(cached);
        }
        let Some(r) = root else {
            return Arc::new(BM::new());
        };
        match crate::enemies::names(&r) {
            Ok(map) => {
                let loaded: Arc<BM<String, String>> = Arc::new(map);
                *g = Some((stamp, Arc::clone(&loaded)));
                loaded
            }
            Err(_) => Arc::new(BM::new()),
        }
    }

    fn romfs_tree(&self, r: &Req, f: impl FnOnce(&mut Files, &mut TreeIndex, &Look) -> Res<Option<Json>>) -> Hr<Option<Json>> {
        let state: Option<State> = self.first_mod(r)?.map(|i| self.changes.state(i));
        let set: Option<Arc<ChangeSet>> = match &state {
            Some(State::Ready(c)) => Some(Arc::clone(c)),
            _ => None,
        };
        let kinds: Arc<BM<String, String>> = self.kinds();
        let look: Look = Look { layout: self.layout().ok(), kinds: &kinds, changes: set.as_deref(), only: r.param("changed") == Some("1") };
        let j: Option<Json> = self.with(|s| {
            let ix: &mut TreeIndex = TreeIndex::kept(&mut s.tree, &s.lib.fs, &look)?;
            f(&mut s.lib.fs, ix, &look)
        })?;
        let error: Json = match &state {
            Some(State::Failed(e)) => e.as_str().into(),
            _ => Json::Null,
        };
        Ok(j.map(|j| j.with("counting", matches!(state, Some(State::Counting)).into()).with("changes_error", error)))
    }

    fn romfs_file(&self, r: &Req) -> Hr<Json> {
        let path: &str = r.param("path").unwrap_or("");
        let i: Option<usize> = self.first_mod(r)?;
        let kinds: Arc<BM<String, String>> = self.kinds();
        let look: Look = Look { layout: self.layout().ok(), kinds: &kinds, changes: None, only: false };
        let tables: Option<(crate::goals::Tables, std::collections::BTreeSet<String>)> = details::wants_groups(path).then(|| (self.goal_tables(), self.not_goal()));
        let d: Option<Option<Json>> = self.with(|s| {
            let m: Option<mods::Mod> = match i {
                Some(i) => match s.lib.mods.get(i) {
                    Some(m) => Some(m.clone()),
                    None => return Ok(None),
                },
                None => None,
            };
            if let Some((t, n)) = &tables
                && s.facts.groups.is_none()
            {
                s.facts.groups = Some(details::logic_maps(&crate::tables::summary(&mut s.lib, t, n, false)?));
            }
            s.facts.load(&mut s.lib.fs)?;
            let ix: &mut TreeIndex = TreeIndex::kept(&mut s.tree, &s.lib.fs, &look)?;
            Ok(Some(details::of(&mut s.lib.fs, ix, &look, &s.facts, m.as_ref(), path)?))
        })?;
        let gone: String = match i {
            Some(i) => format!("neither the game nor mod {i} has {path}"),
            None => format!("the game has no file or folder {path}"),
        };
        d.ok_or_else(|| Fail::new(404, &format!("no loaded mod {}", i.unwrap_or(0))))?.ok_or_else(|| Fail::new(404, &gone))
    }

    fn romfs_diff(&self, r: &Req) -> Hr<Json> {
        let path: &str = r.param("path").unwrap_or("");
        let i: usize = self.first_mod(r)?.ok_or_else(|| Fail::bad("a diff needs a loaded mod"))?;
        let kinds: Arc<BM<String, String>> = self.kinds();
        let look: Look = Look { layout: self.layout().ok(), kinds: &kinds, changes: None, only: false };
        let d: Option<Option<Json>> = self.with(|s| match s.lib.mods.get(i).cloned() {
            Some(m) => Ok(Some(romfs_diff::of(&mut s.lib.fs, &m, &look, &s.facts, path, i)?)),
            None => Ok(None),
        })?;
        d.ok_or_else(|| Fail::new(404, &format!("no loaded mod {i}")))?.ok_or_else(|| Fail::new(404, &format!("neither the game nor mod {i} has {path}")))
    }

    fn romfs_list(&self, r: &Req) -> Hr<Json> {
        let from: usize = r.param("from").map_or(Ok(0), str::parse).map_err(|_| Fail::bad("from is not a number"))?;
        let path: &str = r.param("path").unwrap_or("");
        let page: Option<Json> = self.romfs_tree(r, |fs, ix, look| Ok(children(fs, ix, look, path, from)?.as_ref().map(Page::json)))?;
        page.ok_or_else(|| Fail::new(404, &format!("the game and mod have no folder or archive {path}")))
    }

    fn live(&self) -> Res<MutexGuard<'_, Live>> {
        Ok(lock(once(&self.live, || Ok(Mutex::new(Live::new()?)))?))
    }

    pub fn open(&self, game: &P, update: Option<&P>, folders: &[PB]) -> Res<usize> {
        let mut slot: MutexGuard<Option<Shown>> = lock(&self.shown);
        let found: Vec<mods::Mod> = mods::all(folders)?;
        let lib: Library = Library::open(Files::open(game, update)?, found.clone())?;
        let stamp: u64 = mods_stamp(&found);
        let (g, u): (PB, Option<PB>) = (game.to_path_buf(), update.map(P::to_path_buf));
        let (og, ou): (PB, Option<PB>) = (g.clone(), u.clone());
        self.changes.start(move || Files::open(&g, u.as_deref()), found);
        let name: String = game.file_name().and_then(|n| n.to_str()).unwrap_or("game").to_string();
        let n: usize = lib.defs.len();
        let mini_fs: Files = lib.fs.fork()?;
        *slot = Some(Shown {
            name,
            game: update.is_none().then(|| game.to_path_buf()),
            open_game: og,
            open_update: ou,
            mod_stamp: stamp,
            mod_checked: std::time::Instant::now(),
            lib,
            flags: None,
            skins: Default::default(),
            groups: None,
            tree: None,
            facts: Known::default(),
            worn: Default::default(),
        });
        self.open_gen.fetch_add(1, Ordering::AcqRel);
        *lock(&self.gs_index) = None;
        *lock(&self.loc_names) = None;
        *lock(&self.actors_index) = None;
        *lock(&self.minimap) = Some(crate::minimap::Store::new(mini_fs));
        *lock(&self.paths) = OpenPaths {
            game: game.to_string_lossy().into_owned(),
            update: update.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            mods: folders.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        };
        Ok(n)
    }

    pub fn note(&self, why: &str) {
        *lock(&self.why) = why.to_string();
    }

    fn with<T>(&self, f: impl FnOnce(&mut Shown) -> Res<T>) -> Hr<T> {
        let mut g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let s: &mut Shown = g.as_mut().ok_or_else(|| Fail::new(409, "no game folder is open"))?;
        if !s.lib.mods.is_empty() && s.mod_checked.elapsed() >= std::time::Duration::from_secs(2) {
            let now_stamp: u64 = mods_stamp(&s.lib.mods);
            s.mod_checked = std::time::Instant::now();
            if now_stamp != s.mod_stamp {
                s.mod_stamp = now_stamp;
                s.flags = None;
                s.skins = Default::default();
                s.groups = None;
                s.tree = None;
                s.facts = Known::default();
                s.worn = Default::default();
                self.open_gen.fetch_add(1, Ordering::AcqRel);
                let (og, ou): (PB, Option<PB>) = (s.open_game.clone(), s.open_update.clone());
                self.changes.start(move || Files::open(&og, ou.as_deref()), s.lib.mods.clone());
            }
        }
        Ok(f(s)?)
    }

    fn pick_mod_for(&self, r: &Req, rel: &str) -> Hr<Option<usize>> {
        match r.param("mod") {
            Some("none") | Some("") => Ok(None),
            Some(t) => Ok(Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?)),
            None => self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.is_file(rel)).map(|(i, _)| i))),
        }
    }

    fn snapshot_files(&self) -> Hr<(u64, Files, Vec<crate::maps::Def>)> {
        let g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let s: &Shown = g.as_ref().ok_or_else(|| Fail::new(409, "no game folder is open"))?;
        let epoch: u64 = self.open_gen.load(Ordering::Acquire);
        let fs: Files = s.lib.fs.fork()?;
        let defs: Vec<crate::maps::Def> = s.lib.defs.clone();
        Ok((epoch, fs, defs))
    }

    fn loc_names(&self) -> Hr<Arc<crate::actor_index::LocNames>> {
        let epoch: u64 = self.open_gen.load(Ordering::Acquire);
        if let Some((g, loc)) = lock(&self.loc_names).as_ref()
            && *g == epoch
        {
            return Ok(Arc::clone(loc));
        }
        let _building: MutexGuard<()> = lock(&self.loc_build);
        let (snap_epoch, mut fs, _): (u64, Files, Vec<crate::maps::Def>) = self.snapshot_files()?;
        if let Some((g, loc)) = lock(&self.loc_names).as_ref()
            && *g == snap_epoch
        {
            return Ok(Arc::clone(loc));
        }
        let loaded: Arc<crate::actor_index::LocNames> = Arc::new(crate::actor_index::LocNames::load(&mut fs)?);
        if self.open_gen.load(Ordering::Acquire) == snap_epoch {
            *lock(&self.loc_names) = Some((snap_epoch, Arc::clone(&loaded)));
        }
        Ok(loaded)
    }

    fn actors_index(&self) -> Hr<Arc<crate::actor_index::ActorIndex>> {
        let epoch: u64 = self.open_gen.load(Ordering::Acquire);
        if let Some((g, idx)) = lock(&self.actors_index).as_ref()
            && *g == epoch
        {
            return Ok(Arc::clone(idx));
        }
        let _building: MutexGuard<()> = lock(&self.actors_build);
        let (snap_epoch, mut fs, defs): (u64, Files, Vec<crate::maps::Def>) = self.snapshot_files()?;
        if let Some((g, idx)) = lock(&self.actors_index).as_ref()
            && *g == snap_epoch
        {
            return Ok(Arc::clone(idx));
        }
        let built: Arc<crate::actor_index::ActorIndex> = Arc::new(crate::actor_index::ActorIndex::build_from(&mut fs, &defs));
        if self.open_gen.load(Ordering::Acquire) == snap_epoch {
            *lock(&self.actors_index) = Some((snap_epoch, Arc::clone(&built)));
        }
        Ok(built)
    }

    fn info(&self) -> Json {
        let g: MutexGuard<Option<Shown>> = lock(&self.shown);
        let paths: OpenPaths = lock(&self.paths).clone();
        let dd_set: Option<PB> = self.current_data_dir();
        let dd_res: String = crate::editor::data_dir(dd_set.as_deref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Json::obj()
            .with("commit", COMMIT.into())
            .with("version", env!("CARGO_PKG_VERSION").into())
            .with("desktop", self.desktop.into())
            .with("live", (self.desktop && self.look).into())
            .with("longshot_mod", self.longshot_mod_on().into())
            .with("data_edit", self.data_edit_on().into())
            .with("open", g.is_some().into())
            .with("game", g.as_ref().map(|s| Json::from(s.name.as_str())).unwrap_or(Json::Null))
            .with("game_path", paths.game.as_str().into())
            .with("update_path", paths.update.as_str().into())
            .with("mod_paths", Json::strs(paths.mods.iter().map(String::as_str)))
            .with("data_dir", dd_set.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default().as_str().into())
            .with("resolved_data_dir", dd_res.as_str().into())
            .with("why", lock(&self.why).as_str().into())
            .with("score_port", self.score_port.map_or(Json::Null, |p| Json::Int(i64::from(p))))
    }

    fn get(&self, r: &Req) -> Hr<Answer> {
        if is_longshot_get(&r.path) {
            self.require_longshot_mod()?;
        }
        if is_data_edit_get(&r.path) && !self.data_edit_on() {
            return Err(Fail::new(404, "requires --data or --longshot-mod"));
        }
        let p = |k: &str| r.param(k).ok_or_else(|| Fail::bad(&format!("{k} is missing")));
        Ok(match r.path.as_str() {
            "/api/info" => Answer::json(&self.info()),
            "/api/maps" => Answer::json(&self.with(|s| Ok(s.lib.list(&*self.names()?)))?),
            "/api/map" => {
                let n: &str = p("name")?;
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    let mut page: Json = s.lib.page(n, &names)?;
                    if let Some(note) = crate::audit::viewer_guess(&mut s.lib, &names, n).ok().flatten() {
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
            "/api/romfs/loc" => Answer::json(&self.loc_names()?.to_json()),
            "/api/romfs/actors" => {
                let names: Arc<Names> = self.names()?;
                let idx: Arc<crate::actor_index::ActorIndex> = self.actors_index()?;
                let (loc, loc_err): (Option<Arc<crate::actor_index::LocNames>>, Option<String>) = match self.loc_names() {
                    Ok(l) => (Some(l), None),
                    Err(f) => (None, Some(f.msg)),
                };
                Answer::json(&idx.to_json(&names, loc.as_deref(), loc_err.as_deref()))
            }
            "/api/tiles" => {
                let (n, ids): (&str, &str) = (p("map")?, p("ids")?);
                let ids: Vec<&str> = ids.split(',').collect();
                if ids.len() > MAX_TILES {
                    return Err(Fail::bad(&format!("more than {MAX_TILES} tiles in one request")));
                }
                Answer::bytes("application/octet-stream", self.with(|s| s.lib.tiles(n, &ids, &*self.names()?))?)
            }
            "/api/search" => Answer::json(&crate::search::all(&*self.names()?)),
            "/api/mismatch" => Answer::json(&self.with(|s| crate::search::mismatch(&mut s.lib, &*self.names()?))?),
            "/api/versions" => {
                let pick: Option<usize> = match r.param("mod") {
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => None,
                };
                Answer::json(&self.with(|s| {
                    let n: Arc<Names> = self.names()?;
                    crate::versions::all(&mut s.lib, pick, &n.entries, &n.logic)
                })?)
            }
            "/api/check" => Answer::json(&crate::search::card(&*self.names()?, p("name")?)),
            "/api/boxes" => Answer::json(&self.with(|s| s.lib.boxes())?),
            "/api/presets" => Answer::json(&seeds::presets_json()?),
            p if matches!(p, "/api/live" | "/api/live/seed" | "/api/live/save") && !self.look => Answer { open: true, ..Answer::json(&Json::obj().with("live", false.into()).with("why", "this program was told not to look for a running game".into())) },
            "/api/live" if self.desktop => Answer { open: true, ..Answer::json(&self.live_state(probing(r))?) },
            "/api/live/games" => Answer::json(&self.live_games()?),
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
                let mi: Option<usize> = self.first_mod(r)?;
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, name, mi))?)
            }
            "/api/graph/ai" => {
                let kind: &str = p("kind")?;
                let mi: Option<usize> = self.pick_mod_for(r, &format!("Pack/Actor/{kind}.pack.zs"))?;
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            "/api/graph/pack" => {
                let kind: &str = p("kind")?;
                Answer::json(&self.with(|s| crate::graph::pack_one(&mut s.lib, kind))?)
            }
            "/api/romfs/layout" => Answer::json(&match self.layout() {
                Ok(l) => l.json.clone(),
                Err(e) => Json::obj().with("error", e.into()),
            }),
            "/api/romfs/list" => Answer::json(&self.romfs_list(r)?),
            "/api/romfs/file" => Answer::json(&self.romfs_file(r)?),
            "/api/romfs/diff" => Answer::json(&self.romfs_diff(r)?),
            "/api/romfs/search" => Answer::json(&self.romfs_tree(r, |_, ix, look| Ok(Some(search(ix, look, r.param("q").unwrap_or("")).json())))?.unwrap_or_else(Json::obj)),
            "/api/graph/check-actor" => {
                let kind: &str = p("kind")?;
                let mi: Option<usize> = self.pick_mod_for(r, &format!("Pack/Actor/{kind}.pack.zs"))?;
                Answer::json(&self.with(|s| crate::check_actor::check(&mut s.lib, kind, mi))?)
            }
            "/api/graph/ainb" => {
                let rel: &str = p("path")?;
                let mi: Option<usize> = self.pick_mod_for(r, rel)?;
                Answer::json(&self.with(|s| crate::graph::standalone_ainb(&mut s.lib, rel, mi))?)
            }
            "/api/graph/eventflow" => {
                let name: &str = p("name")?;
                let mi: Option<usize> = match r.param("mod") {
                    Some("none") | Some("") => None,
                    Some(t) => Some(t.parse().map_err(|_| Fail::bad("mod is not a number"))?),
                    None => self.with(|s| {
                        let direct: String = format!("Event/EventFlow/{name}.bfevfl.zs");
                        if let Some(i) = s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.is_file(&direct)).map(|(i, _)| i) {
                            return Ok(Some(i));
                        }
                        let map: std::collections::HashMap<String, (String, String)> = crate::eventflow::event_setting_map(&mut s.lib);
                        if let Some((stem, _)) = map.get(name) {
                            let rel: String = format!("Event/EventFlow/{stem}.bfevfl.zs");
                            return Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.is_file(&rel)).map(|(i, _)| i));
                        }
                        Ok(None)
                    })?,
                };
                Answer::json(&self.with(|s| crate::eventflow::eventflow_graph(&mut s.lib, name, mi))?)
            }
            "/api/flags/summary" => Answer::json(&self.with(|s| {
                let flags: &crate::flags::FlagIndex = match s.flags.as_ref() {
                    Some(f) => f,
                    None => s.flags.insert(crate::flags::FlagIndex::build(&mut s.lib)?),
                };
                Ok(flags.summary_json())
            })?),
            "/api/flags/live" => Answer::json(&self.flags_live(r.param("flags").unwrap_or(""), r.param("since").and_then(|s| s.parse().ok()).unwrap_or(0))?),
            "/api/graph/live" => {
                let mi: Option<usize> = self.first_mod(r)?;
                Answer::json(&self.graph_live(p("map")?, mi, p("key")?, r.param("since").and_then(|s| s.parse().ok()).unwrap_or(0))?)
            }
            "/api/graph/active" => Answer::json(&self.graph_active(self.first_mod(r)?)?),
            "/api/flags/detail" => {
                let q: &str = p("q")?;
                let res: Option<Json> = self.with(|s| {
                    let flags: &crate::flags::FlagIndex = match s.flags.as_ref() {
                        Some(f) => f,
                        None => s.flags.insert(crate::flags::FlagIndex::build(&mut s.lib)?),
                    };
                    Ok(flags.detail_json(q))
                })?;
                Answer::json(&res.ok_or_else(|| Fail::new(404, "no flag matches that name or hash"))?)
            }
            "/api/tables/summary" => {
                let from: crate::goals::Tables = self.goal_tables();
                let not_goal: std::collections::BTreeSet<String> = self.not_goal();
                let editors: Json = self.enemy_repo_root().map_or(Json::Null, |r| gs::shown(&r.join("data")).as_str().into());
                let can_save_kinds: bool = !from.from_ref && self.tables_data_dir().is_some_and(|d| d.join("enemy_kinds.json").is_file());
                Answer::json(&self.with(|s| crate::tables::summary(&mut s.lib, &from, &not_goal, can_save_kinds))?.with("editors", editors))
            }
            "/api/tables/kind-fits" => {
                let from: crate::goals::Tables = self.goal_tables();
                let not_goal: std::collections::BTreeSet<String> = self.not_goal();
                let dd: Option<PB> = self.tables_data_dir();
                Answer::json(&crate::tables::kind_fits(&from, &not_goal, dd.as_deref(), p("kind")?)?)
            }
            "/api/enemies/placements" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::placements(Some(&rk), p("map")?)?)
            }
            "/api/enemies/gates" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::gates(Some(&rk), p("map")?)?)
            }
            "/api/enemies/goal" => Answer::json(&self.goal(p("map")?)?),
            "/api/enemies/kinds" => {
                let rk: PB = self.require_enemy_repo_root()?;
                Answer::json(&crate::enemies::kinds_with_local(Some(&rk), self.longshot_mod.as_deref())?)
            }
            "/api/enemies/difficulty" => {
                let diff: Option<(PB, &'static str)> = self.difficulty_dir();
                let goal_d: Option<PB> = self.goal_rules_dir();
                let (dir, src): (Option<&P>, &str) = match diff.as_ref() {
                    Some((p, src)) => (Some(p.as_path()), *src),
                    None => (None, "data_dir"),
                };
                Answer::json(&crate::difficulty::load_dir_with_goal(dir, goal_d.as_deref(), src)?)
            }
            "/api/enemies/sizes" => {
                let dir: Option<PB> = self.sizes_dir();
                Answer::json(&crate::sizes::load(dir.as_deref())?)
            }
            "/api/enemies/fills" => {
                let mk: &P = self.require_longshot_mod()?;
                Answer::json(&self.fills.summary(Some(mk))?)
            }
            "/api/enemies/fill" => {
                let mk: &P = self.require_longshot_mod()?;
                Answer::json(&self.fills.map_rows(Some(mk), p("index")?, p("map")?)?)
            }
            "/api/editor/catalog" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::editor::catalog(ov.as_deref())?)
            }
            "/api/editor/delete" => {
                let file: &str = p("file")?;
                let idx: i64 = p("idx")?.parse::<i64>().map_err(|_| Fail::bad("idx must be an integer"))?;
                let was: &str = p("was")?;
                let mut q: Json = Json::obj().with("file", file.into()).with("idx", Json::Int(idx)).with("was", was.into());
                if let Some(v) = r.param("sync_logic") {
                    q.put("sync_logic", (v == "1" || v == "true").into());
                }
                if let Some(v) = r.param("sync_vanilla") {
                    q.put("sync_vanilla", (v == "1" || v == "true").into());
                }
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::editor::preview_delete_location(ov.as_deref(), &q)?)
            }
            "/api/logic/regions" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::logic_win::regions_list(ov.as_deref())?)
            }
            "/api/logic/location" => {
                let ov: Option<PB> = self.current_data_dir();
                Answer::json(&crate::logic_win::find_location(ov.as_deref(), p("name")?)?)
            }
            "/api/editor/uncovered" => {
                let map: &str = p("map")?;
                if map.trim().is_empty() || !warp::plain_name(map) {
                    return Err(Fail::bad("invalid map name"));
                }
                let include_scenery: bool = r.param("include_scenery").is_some_and(|v| v == "1" || v == "true");
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                let reg_cat: Option<Arc<RegionCatalog>> = self.gs_regions().ok();
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::uncovered_for_map(&mut s.lib, &names, dd.as_deref(), reg_cat.as_deref(), map, include_scenery)
                })?)
            }
            "/api/cross/actor" => {
                let map: &str = p("map")?;
                let hash: &str = p("hash")?;
                let tol: f64 = match r.param("tol") {
                    Some(t) => t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| Fail::bad("tol must be a non-negative number"))?,
                    None => crate::cross::DEFAULT_TOL,
                };
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::actor_matches(&mut s.lib, &names, dd.as_deref(), map, hash, tol)
                })?)
            }
            "/api/cross/list" => {
                let area: Option<&str> = r.param("area").filter(|s| !s.is_empty());
                let tol: f64 = match r.param("tol") {
                    Some(t) => t.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| Fail::bad("tol must be a non-negative number"))?,
                    None => crate::cross::DEFAULT_TOL,
                };
                let locations_only: bool = r.param("scope") != Some("all");
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::cross::list_matches(&mut s.lib, &names, dd.as_deref(), area, tol, locations_only)
                })?)
            }
            "/api/drops/actor" => {
                let map: &str = p("map")?;
                let hash: &str = p("hash")?;
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::drops::actor_drop(&mut s.lib, &names, dd.as_deref(), map, hash)
                })?)
            }
            "/api/drops/audit" => {
                let ov: Option<PB> = self.current_data_dir();
                let dd: Option<PB> = crate::editor::data_dir(ov.as_deref());
                Answer::json(&self.with(|s| {
                    let names: Arc<Names> = self.names()?;
                    crate::drops::audit(&mut s.lib, &names, dd.as_deref())
                })?)
            }
            "/api/placements" => {
                let f: PB = self.placements_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::placements::list(&f, r.param("map"))?)
            }
            "/api/gates" => {
                let f: PB = self.gates_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::gates::list(&f, r.param("map"))?)
            }
            "/api/hazards" => {
                let f: PB = self.hazards_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::hazards::list(&f, r.param("map"))?)
            }
            "/api/hazards/try" => Answer::json(&self.hazard_try.status_json()),
            "/api/silver-rooms" => {
                let f: PB = self.silver_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::silver_rooms::list(&f, r.param("map"))?)
            }
            "/api/silver/targets" => Answer::json(&self.silver_targets(p("map")?)?),
            "/api/gates/chests" => {
                let map: &str = p("map")?;
                if !warp::plain_name(map) {
                    return Err(Fail::bad("that is not a map name"));
                }
                let _g: MutexGuard<()> = lock(&self.placing);
                let f: crate::chest_gates::Files = self.chest_files()?;
                let mut game: crate::chest_gates::Game = self.chest_game()?;
                Answer::json(&crate::chest_gates::chests(&f, &mut game, map, r.param("guard_kind").unwrap_or(crate::chest_gates::GUARD))?)
            }
            "/api/gates/zone-check" => {
                let rk: PB = self.require_enemy_repo_root()?;
                let c: [f32; 2] = crate::zone::nums(p("center")?, "center")?;
                let h: [f32; 2] = crate::zone::nums(p("half")?, "half")?;
                let y: [f32; 1] = crate::zone::nums(p("yaw")?, "yaw")?;
                Answer::json(&crate::zone::check(&rk, p("id")?, c, h, y[0])?)
            }
            "/api/gates/zone-new" => {
                let a: [f32; 3] = crate::zone::nums(p("a")?, "a")?;
                let b: [f32; 3] = crate::zone::nums(p("b")?, "b")?;
                let s: [f32; 3] = crate::zone::nums(p("spot")?, "spot")?;
                Answer::json(&crate::zone::fresh(a, b, s)?)
            }
            "/api/gates/try" => Answer::json(&self.gate_try.status()),
            path if path.starts_with("/data/logic-graphs/ai/") && path.ends_with(".json") => {
                let kind: &str = path.trim_start_matches("/data/logic-graphs/ai/").trim_end_matches(".json");
                let mi: Option<usize> = self.with(|s| Ok(s.lib.mods.iter().enumerate().rev().find(|(_, m)| m.read(&format!("Pack/Actor/{kind}.pack.zs")).ok().flatten().is_some()).map(|(i, _)| i)))?;
                Answer::json(&self.with(|s| crate::graph::ai_graphs(&mut s.lib, kind, mi))?)
            }
            path if path.starts_with("/data/logic-graphs/") && path.ends_with(".json") => {
                let map_name: &str = path.trim_start_matches("/data/logic-graphs/").trim_end_matches(".json");
                let mi: Option<usize> = self.first_mod(r)?;
                Answer::json(&self.with(|s| crate::graph::map_graphs(&mut s.lib, map_name, mi))?)
            }
            "/api/water" => {
                let map: &str = p("map")?;
                if r.param("x").is_none() && r.param("y").is_none() && r.param("z").is_none() {
                    let with_mesh: bool = r.param("mesh").is_some_and(|v| v == "1" || v == "true");
                    Answer::json(&self.with(|s| crate::water::map_list(&mut s.lib, map, with_mesh))?)
                } else {
                    let mut at: V3 = [0.0; 3];
                    for (k, key) in ["x", "y", "z"].iter().enumerate() {
                        at[k] = p(key)?.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| Fail::bad(&format!("{key} is not a number")))?;
                    }
                    Answer::json(&self.with(|s| crate::water::one(&mut s.lib, map, at))?)
                }
            }
            "/api/flights" => {
                let f: Option<PB> = self.flight_drafts();
                Answer::json(&self.with(|s| Ok(crate::flights::list(&mut s.lib, f.as_deref())))??)
            }
            "/api/flights/clearance" => {
                let (id, f, names): (&str, Option<PB>, Arc<Names>) = (p("id")?, self.flight_drafts(), self.names()?);
                Answer::json(&self.with(|s| Ok(crate::flights::check(&mut s.lib, &names, f.as_deref(), id)))??)
            }
            "/api/gs/state" => Answer::json(&self.gs_state()?),
            "/api/gs/map" => Answer::json(&self.gs_map(p("name")?)?),
            "/api/logic-win/target" => {
                let (w, m): (Option<PB>, Option<PB>) = (self.world_dir(), self.remake_dir());
                Answer::json(&logic_win::target(w.as_deref(), m.as_deref(), p("kind")?, p("id")?, r.param("region"))?)
            }
            "/api/logic-win/pool" => Answer::json(&logic_win::pool(self.world_dir().as_deref())?),
            "/api/skins" => {
                let kind: &str = p("kind")?;
                if !crate::skins::valid(kind) {
                    return Err(Fail::bad("kind holds only letters, digits and underscores"));
                }
                let got: Result<Json, String> = self.with(|s| crate::skins::list(&mut s.lib, &mut s.skins, kind))?;
                Answer::json(&got.map_err(|why| Fail::new(404, &why))?)
            }
            "/api/skin/recipes" => {
                let f: PB = crate::skin_recipes::path(self.require_longshot_mod()?);
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::skin_recipes::list(&f)?)
            }
            "/api/skin/mod" => {
                let f: PB = crate::skin_recipes::path(self.require_longshot_mod()?);
                let data: PB = self.require_enemy_repo_root()?.join("data");
                let mut out: Json = {
                    let _g: MutexGuard<()> = lock(&self.placing);
                    crate::skin_mod::list(&data, &f)?
                };
                if let Some(name) = r.param("recipe") {
                    let recipe: Json = crate::skin_recipes::find(&f, name)?;
                    let got: Json = self.with(|s| Ok(crate::skin_mod::enemies(&mut s.lib, &mut s.worn, &recipe, &out)))?;
                    out.put("enemies", got);
                }
                Answer::json(&out)
            }
            "/api/behavior/enemies" => Answer::json(&crate::fight::list(self.fight_game().as_deref(), self.remake_dir().as_deref())),
            "/api/behavior/view" => fought(crate::fight::view(self.fight_game().as_deref(), self.remake_dir().as_deref(), p("enemy")?)?),
            "/api/behavior/try" => Answer::json(&self.fight_try.as_ref().map_or_else(|| crate::fight_try::shown("off", crate::fight_try::OFF, false), crate::fight_try::Try::get)),
            "/api/skins/enemies" => Answer::json(&self.with(|s| crate::skins::enemies(&mut s.lib, &mut s.skins))?),
            "/api/skin/pixel" => {
                let skin: &str = p("skin")?;
                if !crate::skins::is_skin(skin) {
                    return Err(Fail::bad(&format!("skin must be a name of {}", crate::skins::SKIN_RULE)));
                }
                let x: f32 = crate::skins::unit(r.param("x"), "x").map_err(|why| Fail::bad(&why))?;
                let y: f32 = crate::skins::unit(r.param("y"), "y").map_err(|why| Fail::bad(&why))?;
                let got: Result<Json, String> = self.with(|s| crate::skins::pixel(&mut s.lib, &mut s.skins, skin, x, y))?;
                Answer::json(&got.map_err(|why| Fail::new(404, &why))?)
            }
            "/api/skin.png" => {
                let name: &str = p("name")?;
                if !crate::skins::is_skin(name) {
                    return Err(Fail::bad(&format!("name must be a skin name of {}", crate::skins::SKIN_RULE)));
                }
                let got: Result<Vec<u8>, String> = self.with(|s| crate::skins::png_of(&mut s.lib, name))?;
                Answer::bytes("image/png", got.map_err(|why| Fail::new(404, &why))?)
            }
            "/api/minimap" => {
                let map: &str = p("map")?;
                let mut slot: MutexGuard<Option<crate::minimap::Store>> = lock(&self.minimap);
                let Some(store) = slot.as_mut() else {
                    return Ok(Answer::json(&Json::obj().with("found", false.into())));
                };
                Answer::json(&store.info(map).map_err(|e| Fail::new(500, &e.to_string()))?)
            }
            "/api/minimap.png" => {
                let map: &str = p("map")?;
                let mut slot: MutexGuard<Option<crate::minimap::Store>> = lock(&self.minimap);
                let Some(store) = slot.as_mut() else {
                    return Err(Fail::new(404, "no minimap for this map"));
                };
                let got: Option<Vec<u8>> = store.png_of(map).map_err(|e| Fail::new(500, &e.to_string()))?;
                Answer::bytes("image/png", got.ok_or_else(|| Fail::new(404, "no minimap for this map"))?)
            }
            "/api/ui/layout" => {
                let mk: &P = self.require_longshot_mod()?;
                let data: PB = self.require_enemy_repo_root()?.join("data");
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::ui_editor::get(&data, mk))
            }
            "/api/lighting/config" => Answer::json(&self.lighting_config_get()?),
            "/api/lighting/live" => {
                let pid_opt: Option<u32> = match r.param("pid") {
                    None | Some("") => None,
                    Some(raw) => Some(raw.parse::<u32>().map_err(|_| Fail::bad("pid must be a positive integer"))?),
                };
                Answer::json(&self.lighting_live(pid_opt)?)
            }
            path if path.starts_with("/api/ui/asset/") => {
                let mk: &P = self.require_longshot_mod()?;
                let name: &str = path.strip_prefix("/api/ui/asset/").unwrap_or("");
                let (kind, b): (&'static str, Vec<u8>) = crate::ui_editor::asset(mk, name)?;
                Answer::bytes(kind, b)
            }
            "/api/status" => Answer::json(&Json::obj().with("mode", "devtools".into()).with("services", Json::Arr(Vec::new()))),
            path if path.starts_with("/api/") => return Err(Fail::new(404, "no such endpoint")),
            path => {
                let (kind, b): (&'static str, Vec<u8>) = page::get(self.page_dir.as_deref(), path).ok_or_else(|| Fail::new(404, "no such page"))?;
                Answer::bytes(kind, b)
            }
        })
    }

    fn post(&self, r: &Req) -> Hr<Answer> {
        if is_longshot_post(&r.path) {
            self.require_longshot_mod()?;
        }
        if is_data_edit_post(&r.path) && !self.data_edit_on() {
            return Err(Fail::new(404, "requires --data or --longshot-mod"));
        }
        if is_game_press(&r.path) && r.head("origin") != Some(own_origin(r).as_str()) {
            return Err(Fail::deny("a game action is sent from this program's own page only"));
        }
        if !r.head("content-type").is_some_and(|t| t.starts_with("application/json")) {
            return Err(Fail::new(415, "a POST must be JSON"));
        }
        let j: Json = body::json(r)?;
        Ok(match r.path.as_str() {
            "/api/open" => {
                let update: Option<PB> = body::opt_text(&j, "update")?.filter(|t| !t.is_empty()).map(PB::from);
                let folders: Vec<PB> = texts(&j, "mods").into_iter().map(PB::from).collect();
                let game_str: &str = body::opt_text(&j, "game")?.unwrap_or_default();
                let data_opt: Option<&str> = body::opt_text(&j, "data_dir")?;
                if data_opt.is_some() && r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("settings updates are accepted from this program's own page only"));
                }
                if let Some(dd) = data_opt {
                    let t: &str = dd.trim();
                    let v: Json = validate_path_field("data_dir", t, "", "");
                    if !t.is_empty() && v.get("ok").and_then(Json::as_bool) != Some(true) {
                        return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid ootrr_data_dir")));
                    }
                }
                let n: usize = if !game_str.trim().is_empty() {
                    let game: PB = PB::from(game_str.trim());
                    self.open(&game, update.as_deref(), &folders)?
                } else {
                    lock(&self.shown).as_ref().map(|s| s.lib.defs.len()).unwrap_or(0)
                };
                if let Some(dd) = data_opt {
                    let t: &str = dd.trim();
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| normalize_data_dir(P::new(t)));
                    self.invalidate_names();
                }
                Answer::json(&Json::obj().with("maps", Json::Int(n as i64)).with("info", self.info()))
            }
            "/api/settings/validate" => {
                let field: &str = body::text(&j, "field")?;
                let value: &str = body::opt_text(&j, "value")?.unwrap_or_default();
                let game_ctx: &str = body::opt_text(&j, "game")?.unwrap_or_default();
                let update_ctx: &str = body::opt_text(&j, "update")?.unwrap_or_default();
                Answer::json(&validate_path_field(field, value.trim(), game_ctx.trim(), update_ctx.trim()))
            }
            "/api/settings/paths" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("settings updates are accepted from this program's own page only"));
                }
                if let Some(dd) = body::opt_text(&j, "data_dir")? {
                    let t: &str = dd.trim();
                    if !t.is_empty() {
                        let v: Json = validate_path_field("data_dir", t, "", "");
                        if v.get("ok").and_then(Json::as_bool) != Some(true) {
                            return Err(Fail::bad(v.get("error").and_then(Json::as_str).unwrap_or("invalid ootrr_data_dir")));
                        }
                    }
                    *lock(&self.data_dir) = (!t.is_empty()).then(|| normalize_data_dir(P::new(t)));
                    self.invalidate_names();
                }
                Answer::json(&self.info())
            }
            "/api/warp" => Answer::json(&self.warp(&j)?),
            "/api/teleport" => Answer::json(&self.teleport(&j)?),
            "/api/game/spawn" | "/api/spawn" => Answer::json(&self.spawn(&j)?),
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
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::apply_edits(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/associate" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::associate_refs(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/create" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::create_location(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/delete" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::delete_location(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/retire" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::set_retired(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/vanilla" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::editor::update_vanilla(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/editor/rename-area" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let from_area: &str = body::text(&j, "from")?;
                let to_area: &str = body::text(&j, "to")?;
                let ov: Option<PB> = self.current_data_dir();
                let dd: PB = crate::editor::data_dir(ov.as_deref()).ok_or_else(|| Fail::new(404, "ootrr data/ folder not found"))?;
                let res: Json = crate::editor::rename_area(&dd, from_area, to_area)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/logic/location" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let ov: Option<PB> = self.current_data_dir();
                let res: Json = crate::logic_win::set_location(ov.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/placements/edit" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("placement edits are accepted from this program's own page only"));
                }
                let f: PB = self.placements_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                if j.get("op").and_then(Json::as_str) == Some("batch") {
                    Answer::json(&crate::placements::edit(&f, &crate::origin::batch(&f, &j)?)?)
                } else {
                    let cur: Option<Json> = crate::origin::current(&f, &j)?;
                    let checked: Json = crate::origin::rule(cur.as_ref(), &j)?;
                    let checked: Json = self.respot(cur.as_ref(), checked)?;
                    Answer::json(&crate::placements::edit(&f, &checked)?)
                }
            }
            "/api/enemies/reshuffle" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a reshuffle is accepted from this program's own page only"));
                }
                Answer::json(&self.reshuffle(&j)?)
            }
            "/api/enemies/place" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("placing is accepted from this program's own page only"));
                }
                Answer::json(&self.place(&j)?)
            }
            "/api/enemies/copy-age" => Answer::json(&self.copy_age(&j)?),
            "/api/water" => {
                let list: Vec<(String, V3)> = crate::water::parse(&j).map_err(|e| Fail::bad(&e))?;
                Answer::json(&self.with(|s| crate::water::many(&mut s.lib, &list))?)
            }
            "/api/enemies/room" => {
                let (variant, at): (String, Vec<[f64; 3]>) = place::parse_room(&j)?;
                let rooms: Vec<Option<i32>> = self.with(|s| {
                    s.lib.def(&variant)?;
                    place::rooms_at(&mut s.lib, &variant, &at)
                })?;
                Answer::json(&Json::obj().with("rooms", Json::Arr(rooms.into_iter().map(|r| r.map_or(Json::Null, |v| Json::Int(v as i64))).collect())))
            }
            "/api/enemies/difficulty" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("difficulty edits are accepted from this program's own page only"));
                }
                let diff: Option<(PB, &'static str)> = self.difficulty_dir();
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::difficulty::save_dir(diff.as_ref().map(|(p, _)| p.as_path()), &j)?)
            }
            "/api/tables/kinds" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("enemy kind edits are accepted from this program's own page only"));
                }
                if self.goal_tables().from_ref {
                    return Err(Fail::new(409, "Enemy Kinds are loaded from a git ref, not a writable data folder; set a Data path in Settings to save"));
                }
                let data_d: Option<PB> = self.tables_data_dir();
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::tables::save_kinds(data_d.as_deref(), &j)?)
            }
            "/api/enemies/sizes" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("enemy size edits are accepted from this program's own page only"));
                }
                let dir: Option<PB> = self.sizes_dir();
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::sizes::save(dir.as_deref(), &j)?)
            }
            "/api/gates/edit" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("gate edits are accepted from this program's own page only"));
                }
                let f: PB = self.gates_file()?;
                let rk: PB = self.require_enemy_repo_root()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                let mut check = |old: &str, new: &str| -> Hr<()> {
                    let Some(files) = crate::chest_gates::Files::read(&rk) else {
                        return Ok(());
                    };
                    let ids: Vec<String> = crate::chest_gates::changed_ids(old, new);
                    let mut game: Option<crate::chest_gates::Game> = if crate::chest_gates::has_chest(new, &ids) { Some(self.chest_game()?) } else { None };
                    crate::chest_gates::guarded(&files.kinds, (&files.places, old), (&files.places, new), game.as_mut())
                };
                Answer::json(&crate::gates::edit_checked(&f, &j, &mut check)?)
            }
            "/api/gates/chest" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("gate edits are accepted from this program's own page only"));
                }
                let _g: MutexGuard<()> = lock(&self.placing);
                let f: crate::chest_gates::Files = self.chest_files()?;
                let mut game: crate::chest_gates::Game = self.chest_game()?;
                match body::text(&j, "op")? {
                    "add" => Answer::json(&crate::chest_gates::add(&f, &mut game, &j)?),
                    "delete" => Answer::json(&crate::chest_gates::delete(&f, &mut game, &j)?),
                    _ => return Err(Fail::bad("op must be add or delete")),
                }
            }
            "/api/gates/try" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("try in game is accepted from this program's own page only"));
                }
                let map: String = body::text(&j, "map")?.to_string();
                if !warp::plain_name(&map) {
                    return Err(Fail::bad("that is not a map name"));
                }
                let age: String = j.get("age").and_then(Json::as_str).unwrap_or("child").to_string();
                if age != "child" && age != "adult" {
                    return Err(Fail::bad("age must be child or adult"));
                }
                let pos_arr: &[Json] = j.get("pos").and_then(Json::as_arr).ok_or_else(|| Fail::bad("pos must be [x, y, z]"))?;
                if pos_arr.len() != 3 {
                    return Err(Fail::bad("pos must be [x, y, z]"));
                }
                let pos: [f64; 3] = [
                    pos_arr[0].as_f64().ok_or_else(|| Fail::bad("pos[0] must be a number"))?,
                    pos_arr[1].as_f64().ok_or_else(|| Fail::bad("pos[1] must be a number"))?,
                    pos_arr[2].as_f64().ok_or_else(|| Fail::bad("pos[2] must be a number"))?,
                ];
                let yaw: f64 = j.get("yaw").and_then(Json::as_f64).unwrap_or(0.0);
                let gate_id: Option<String> = j.get("gate_id").and_then(Json::as_str).map(str::to_string);
                let romfs: PB = {
                    let g: MutexGuard<Option<Shown>> = lock(&self.shown);
                    g.as_ref().and_then(|s| s.game.clone()).ok_or_else(|| Fail::new(409, "no RomFS folder is open"))?
                };
                let data_dir: PB = self.require_enemy_repo_root()?;
                let workspace: PB = crate::gate_try::find_workspace(&data_dir)
                    .or_else(|| self.tools.as_deref().and_then(crate::gate_try::find_workspace))
                    .ok_or_else(|| Fail::new(409, "workspace with modkit/tools/game/spinup.py not found"))?;
                let out: Json = self
                    .gate_try
                    .start(crate::gate_try::ReqSpec { romfs, data_dir, workspace, map, age, pos, yaw, gate_id })
                    .map_err(|e| Fail::new(409, &e))?;
                Answer::json(&out)
            }
            "/api/hazards/edit" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("hazard edits are accepted from this program's own page only"));
                }
                let f: PB = self.hazards_file()?;
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::hazards::edit(&f, &j)?)
            }
            "/api/hazards/try" => Answer::json(&self.hazard_try(&j)?),
            "/api/silver-rooms" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("silver room edits are accepted from this program's own page only"));
                }
                self.silver_post(&j)?
            }
            "/api/silver/game" => Answer::json(&self.silver_game(&j)?),
            "/api/flights/preview" | "/api/flights/save" => {
                let keep: bool = r.path == "/api/flights/save" || crate::flights::wants_save(&j);
                if keep && r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("owl flight drafts are saved from this program's own page only"));
                }
                let (f, names): (Option<PB>, Arc<Names>) = (self.flight_drafts(), self.names()?);
                Answer::json(&self.with(|s| Ok(crate::flights::preview(&mut s.lib, &names, f.as_deref(), &j, keep)))??)
            }
            "/api/recolor/game" => Answer::json(&self.recolor_game(&j)?),
            "/api/lighting/config" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("lighting config edits are accepted from this program's own page only"));
                }
                Answer::json(&self.lighting_config_post(&j)?)
            }
            "/api/lighting/live/set" => Answer::json(&self.lighting_live_set(&j)?),
            "/api/lighting/live/batch" => Answer::json(&self.lighting_live_batch(&j)?),
            "/api/lighting/live/reset" => Answer::json(&self.lighting_live_reset(&j)?),
            "/api/lighting/live/time" => Answer::json(&self.lighting_live_time(&j)?),
            "/api/editor/game" => Answer::json(&self.editor_live(&j)?),
            "/api/live/control" => Answer::json(&self.set_control(&j)?),
            "/api/live/select" => Answer::json(&self.select_live(&j)?),
            "/api/gs/save" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("Gold Skulltula edits are accepted from this program's own page only"));
                }
                Answer::json(&self.gs_save(&j)?)
            }
            "/api/gs/check-spot" => Answer::json(&self.gs_check(&j)?),
            "/api/logic-win/save" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("logic edits are accepted from this program's own page only"));
                }
                let (w, m): (Option<PB>, Option<PB>) = (self.world_dir(), self.remake_dir());
                let res: Json = logic_win::save(w.as_deref(), m.as_deref(), &j)?;
                self.invalidate_names();
                Answer::json(&res)
            }
            "/api/skin/live" => Answer::json(&self.skin_live(&j)?),
            "/api/skin/recipes" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("saved recolours are changed from this program's own page only"));
                }
                let f: PB = crate::skin_recipes::path(self.require_longshot_mod()?);
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::skin_recipes::post(&f, &j)?)
            }
            "/api/skin/mod" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("the mod's recolours are changed from this program's own page only"));
                }
                let f: PB = crate::skin_recipes::path(self.require_longshot_mod()?);
                let data: PB = self.require_enemy_repo_root()?.join("data");
                let mut fit = |rc: &ootrr_core::custom_enemies::skin::file::Recolour| self.with(|s| Ok(crate::skin_mod::fits(&mut s.lib, &mut s.worn, rc)))?.map_err(|why| Fail::new(422, &why));
                Answer::json(&crate::skin_mod::post(&data, &f, &j, &self.placing, &mut fit)?)
            }
            "/api/ui/layout" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("the UI layout is changed from this program's own page only"));
                }
                let mk: &P = self.require_longshot_mod()?;
                let data: PB = self.require_enemy_repo_root()?.join("data");
                let _g: MutexGuard<()> = lock(&self.placing);
                Answer::json(&crate::ui_editor::post(&data, mk, &j))
            }
            "/api/behavior/check" => fought(crate::fight::edit(self.fight_game().as_deref(), self.remake_dir().as_deref(), j.get("recipe").ok_or_else(|| Fail::bad("give the recipe"))?, j.get("paused").and_then(Json::as_arr), false)?),
            "/api/behavior/live" => Answer::json(&self.behavior_live(&j)?),
            "/api/behavior/create" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a behavior is created from this program's own page only"));
                }
                let enemy: &str = j.get("enemy").and_then(Json::as_str).ok_or_else(|| Fail::bad("give the enemy"))?;
                let base: &str = j.get("base").and_then(Json::as_str).ok_or_else(|| Fail::bad("give the base"))?;
                fought(crate::fight::create(self.fight_game().as_deref(), self.remake_dir().as_deref(), enemy, base)?)
            }
            "/api/behavior/save" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a behavior is saved from this program's own page only"));
                }
                let rec: &Json = j.get("recipe").ok_or_else(|| Fail::bad("give the recipe"))?;
                fought(self.fight_tried(crate::fight::edit(self.fight_game().as_deref(), self.remake_dir().as_deref(), rec, j.get("paused").and_then(Json::as_arr), true)?))
            }
            "/api/behavior/try" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a behavior is tried in the game from this program's own page only"));
                }
                let t: &crate::fight_try::Try = self.fight_try.as_ref().ok_or_else(|| Fail::new(409, crate::fight_try::OFF))?;
                let rec: &Json = j.get("recipe").ok_or_else(|| Fail::bad("give the recipe"))?;
                if !t.claim() {
                    return Err(Fail::new(409, crate::fight_try::BUSY));
                }
                let paused: Option<&[Json]> = j.get("paused").and_then(Json::as_arr);
                let o: Hr<crate::fight::Out> = crate::fight::edit(self.fight_game().as_deref(), self.remake_dir().as_deref(), rec, paused, true);
                let who: &str = rec.get("enemy").and_then(Json::as_str).filter(|s| !s.is_empty()).unwrap_or(crate::fight::ENEMY);
                let go: Option<(PB, PB)> = match (&o, self.fight_game(), self.remake_dir()) {
                    (Ok((200, _)), Some(g), Some(d)) => Some((g, crate::fight::file_of(&d, who))),
                    _ => None,
                };
                let Some((g, saved)) = go else {
                    t.release();
                    return Ok(fought(o?));
                };
                let (st, body): crate::fight::Out = o?;
                let selection: crate::fight_try::Selection = crate::fight_try::Selection { file: saved, paused: paused.map(|ids| ids.iter().filter_map(Json::as_str).map(str::to_string).collect()) };
                fought((st, body.with("try", t.go(g, selection, who.to_string(), j.get("restart") == Some(&Json::Bool(true))))))
            }
            "/api/skin/paint" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a skin is painted from this program's own page only"));
                }
                let (skin, parts, full): (String, Vec<ootrr_core::tex::parts::Part>, bool) = crate::skins::parse(&j).map_err(|why| Fail::bad(&why))?;
                let got: Result<Json, String> = self.with(|s| crate::skins::paint(&mut s.lib, &mut s.skins, &skin, &parts, full))?;
                Answer::json(&got.map_err(|why| Fail::new(404, &why))?)
            }
            "/api/skin/pick" => {
                if r.head("origin") != Some(own_origin(r).as_str()) {
                    return Err(Fail::deny("a pick is shown from this program's own page only"));
                }
                let (skin, parts, _): (String, Vec<ootrr_core::tex::parts::Part>, bool) = crate::skins::parse(&j).map_err(|why| Fail::bad(&why))?;
                let aim: crate::skins::Aim = crate::skins::aim(&j, parts.len()).map_err(|why| Fail::bad(&why))?;
                let got: Result<Json, String> = self.with(|s| crate::skins::pick(&mut s.lib, &mut s.skins, &skin, parts, aim))?;
                Answer::json(&got.map_err(|why| Fail::new(404, &why))?)
            }
            _ => return Err(Fail::new(404, "no such endpoint")),
        })
    }

    pub fn answer(&self, r: &Req) -> Answer {
        let host: &str = r.head("host").unwrap_or("");
        let name: &str = host.rsplit_once(':').map(|h| h.0).unwrap_or(host);
        let live: bool = matches!(r.path.as_str(), "/api/live" | "/api/live/seed" | "/api/live/save");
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
        let a: Answer = out.unwrap_or_else(|f| Answer { open: live && f.status != 403, ..Answer::fail(&f) });
        if r.method == "POST" && is_game_press(&r.path) {
            let _ = writeln!(std::io::stdout(), "{}", press_line(flag_watch::now_ms(), r, &a));
        }
        a
    }
}

const PRESS_CHARS: usize = 300;
const SPAWN_UP: f64 = 6.0;
const SPAWN_DOWN: f64 = 30.0;
const SPAWN_LIFT: f64 = 0.5;
const SPAWN_LIFT_BLIND: f64 = 1.5;

fn ground_map(defs: &[crate::maps::Def], here: &str) -> Option<String> {
    if defs.iter().any(|d| d.base == here) {
        return Some(here.to_string());
    }
    let fam: &str = warp::family(here);
    defs.iter().filter(|d| warp::family(&d.base) == fam).min_by_key(|d| (d.variant, d.base.len())).map(|d| d.base.clone())
}

fn ground_spot(p: V3, floors: Option<&[f64]>) -> (V3, &'static str) {
    let near: Option<f64> = floors
        .unwrap_or(&[])
        .iter()
        .copied()
        .filter(|y| y.is_finite() && *y <= p[1] + SPAWN_UP && *y >= p[1] - SPAWN_DOWN)
        .min_by(|a, b| (a - p[1]).abs().total_cmp(&(b - p[1]).abs()));
    match near {
        Some(y) => ([p[0], y + SPAWN_LIFT, p[2]], "floor"),
        None => ([p[0], p[1] + SPAWN_LIFT_BLIND, p[2]], "link"),
    }
}

fn spawn_at(j: &Json) -> Hr<Option<V3>> {
    if j.get("at").is_some() && j.get("pos").is_some() {
        return Err(Fail::bad("give at or pos, not both"));
    }
    if let Some((k, v)) = ["at", "pos"].iter().find_map(|k| j.get(k).map(|v| (*k, v))) {
        let arr: &[Json] = v.as_arr().filter(|a| a.len() == 3).ok_or_else(|| Fail::bad(&format!("{k} must be [x, y, z]")))?;
        let mut out: V3 = [0.0; 3];
        for (i, item) in arr.iter().enumerate() {
            out[i] = item.as_f64().filter(|n| n.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be finite numbers")))?;
        }
        return Ok(Some(out));
    }
    if j.get("x").is_some() || j.get("y").is_some() || j.get("z").is_some() {
        let num = |k: &str| j.get(k).and_then(Json::as_f64).filter(|v| v.is_finite()).ok_or_else(|| Fail::bad(&format!("{k} must be a number")));
        return Ok(Some([num("x")?, num("y")?, num("z")?]));
    }
    Ok(None)
}

fn val_res(field: &str, ok: bool, empty: bool, detail: &str, error: &str) -> Json {
    Json::obj()
        .with("field", field.into())
        .with("ok", ok.into())
        .with("empty", empty.into())
        .with("detail", detail.into())
        .with("error", error.into())
}

fn normalize_data_dir(p: &P) -> PB {
    let sub: PB = p.join("data");
    if sub.is_dir() {
        sub
    } else {
        p.to_path_buf()
    }
}

pub fn validate_path_field(field: &str, value: &str, game_ctx: &str, update_ctx: &str) -> Json {
    match field {
        "game" => {
            if value.is_empty() {
                return val_res(field, false, true, "", "Game romfs folder or .nup/.nx package is required.");
            }
            let p: &P = P::new(value);
            if !p.exists() {
                return val_res(field, false, false, "", &format!("Path does not exist: {value}"));
            }
            let upd: Option<&P> = (!update_ctx.is_empty()).then(|| P::new(update_ctx));
            match Files::open(p, upd) {
                Ok(_) => val_res(field, true, false, "Valid game source (romfs / package readable).", ""),
                Err(e) => val_res(field, false, false, "", &e.to_string()),
            }
        }
        "update" => {
            if value.is_empty() {
                return val_res(field, true, true, "Optional: not set.", "");
            }
            let p: &P = P::new(value);
            if !p.exists() {
                return val_res(field, false, false, "", &format!("Update path does not exist: {value}"));
            }
            if !game_ctx.is_empty() {
                match ootrr_web::game_input::check(P::new(game_ctx), Some(p)) {
                    ootrr_web::game_input::Found::Ok(_) => val_res(field, true, false, "Valid v1.1.1 update for the selected game.", ""),
                    ootrr_web::game_input::Found::Refused(why) | ootrr_web::game_input::Found::Unknown(why) => {
                        val_res(field, false, false, "", &why)
                    }
                }
            } else if p.is_file() {
                match ootrr_core::container::Archive::open(p) {
                    Ok(_) => val_res(field, true, false, "Valid archive file (select game folder/package to verify v1.1.1 pairing).", ""),
                    Err(e) => val_res(field, false, false, "", &format!("Not a readable .nup/.nx package: {e}")),
                }
            } else if p.join("romfs").is_dir() || p.join("Banc").is_dir() || p.join("Pack").is_dir() {
                val_res(field, true, false, "Update folder looks valid (select game folder/package to verify v1.1.1 pairing).", "")
            } else {
                val_res(field, false, false, "", "Folder does not contain romfs/, Banc/, or Pack/ (select a v1.1.1 update folder or .nup/.nx file).")
            }
        }
        "mods" => {
            if value.is_empty() {
                return val_res(field, true, true, "Optional: no mod overlay selected.", "");
            }
            let parts: Vec<&str> = value.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
            let mut names: Vec<String> = Vec::new();
            for part in parts {
                match mods::find(P::new(part)) {
                    Ok(m) => names.push(m.name),
                    Err(e) => return val_res(field, false, false, "", &e.to_string()),
                }
            }
            val_res(field, true, false, &format!("Valid mod overlay(s): {}", names.join(", ")), "")
        }
        "data_dir" => {
            if value.is_empty() {
                return match crate::editor::data_dir(None) {
                    Some(d) => val_res(field, true, true, &format!("Using default data/ folder: {}", d.display()), ""),
                    None => val_res(field, true, true, "Optional: no default data/ folder found. Browse to select a worktree or data/ folder.", ""),
                };
            }
            let raw: &P = P::new(value);
            if !raw.is_dir() {
                return val_res(field, false, false, "", &format!("Data folder does not exist or is not a directory: {value}"));
            }
            let p: PB = normalize_data_dir(raw);
            let mut found: Vec<&str> = Vec::new();
            let check_files: [&str; 8] = [
                "locations.json",
                "pots_catalog.json",
                "pots_remake.json",
                "free_remake.json",
                "rocks_catalog.json",
                "enemy_placements.json",
                "enemy_kinds.json",
                "gates.json",
            ];
            for f in check_files {
                let fp: PB = p.join(f);
                if fp.is_file() {
                    match std::fs::read_to_string(&fp).and_then(|s| ootrr_core::json::parse(&s).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))) {
                        Ok(_) => found.push(f),
                        Err(e) => return val_res(field, false, false, "", &format!("{f} is not valid JSON: {e}")),
                    }
                }
            }
            if found.is_empty() {
                return val_res(field, false, false, "", "Folder does not contain any OOTRR data JSONs (expected enemy_placements.json, locations.json, etc.).");
            }
            val_res(field, true, false, &format!("Found {} data file(s) in {}: {}", found.len(), p.display(), found.join(", ")), "")
        }
        _ => val_res(field, false, false, "", &format!("Unknown path field '{field}'")),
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
    fn the_water_query_answers_one_place_by_get_and_many_by_post() {
        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            return;
        };
        let a: Api = Api::new(false, false);
        a.open(&PB::from(root), None, &[]).unwrap();
        let mut get: Req = rq("GET", "/api/water", &[], "");
        get.query = [("map", "HyruleField_Child"), ("x", "-151.622"), ("y", "124.968"), ("z", "461.039")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let one: Answer = a.answer(&get);
        let j: Json = ootrr_core::json::parse(&String::from_utf8_lossy(&one.body)).unwrap();
        println!("GET {j}");
        assert_eq!((one.status, j.get("under_water").and_then(Json::as_bool)), (200, Some(true)), "{j}");
        get.query[1].1 = "x".into();
        assert_eq!(a.answer(&get).status, 400);
        let body: &str = r#"{"points": [{"map": "HyruleField_Child", "x": -151.622, "y": 124.968, "z": 461.039}, {"map": "HyruleField_Child", "x": 0, "y": 140, "z": 0}, {"map": "ZoraRiver_Child", "x": -40.75, "y": 96.489, "z": 0}]}"#;
        let many: Answer = a.answer(&rq("POST", "/api/water", &[("content-type", "application/json")], body));
        let j: Json = ootrr_core::json::parse(&String::from_utf8_lossy(&many.body)).unwrap();
        println!("POST {j}");
        let under: Vec<Option<bool>> = j.get("answers").and_then(Json::as_arr).unwrap().iter().map(|x| x.get("under_water").and_then(Json::as_bool)).collect();
        assert_eq!((many.status, under), (200, vec![Some(true), Some(false), Some(true)]), "{j}");
        assert_eq!(a.answer(&rq("POST", "/api/water", &[("content-type", "application/json")], r#"{"points": []}"#)).status, 400);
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
        let d: PB = tools_dir("origin");
        let bare: Api = Api::new(false, false);
        assert_eq!(warp_post(&bare, "{}").0, 404);
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let _ = std::fs::remove_dir_all(&d);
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
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        let state = || Json::obj().with("live", true.into()).with("pid", Json::Int(5));
        let mut j: Json = state();
        a.add_warp(&mut j, false);
        assert!(j.get("warp").is_none());
        assert_eq!(a.finder.asked(), 0);
        a.add_warp(&mut j, true);
        assert!(j.get("warp").is_some());
        assert_eq!(a.finder.asked(), 1);
        let mut plain: Json = state();
        Api::new(true, true).add_warp(&mut plain, true);
        assert!(plain.get("warp").is_none());
        let mut off: Json = Json::obj().with("live", false.into());
        a.add_warp(&mut off, true);
        assert!(off.get("warp").is_none());
        assert_eq!(a.finder.asked(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    fn tools_dir(n: &str) -> PB {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for f in [crate::warp::goto_of(&d), crate::warp::attach_of(&d)] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        d
    }

    #[test]
    fn a_warp_is_refused_with_its_reason_before_anything_is_read_or_run() {
        assert_eq!(warp_post(&Api::new(false, false), "{}").0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-warp-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let (st, t): (u16, String) = warp_post(&Api::new(false, false).with_longshot_mod(Some(empty.clone())), "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = warp_post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), "{\"map\":\"A\",\"x\":1,\"y\":2,\"z\":3}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("refuse");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for (b, why) in [("{\"x\":1,\"y\":2,\"z\":3}", "map"), ("{\"map\":\"A\",\"x\":\"1\",\"y\":2,\"z\":3}", "x must be a number"), ("{\"map\":\"A\",\"x\":1,\"y\":2}", "z must be a number"), ("{\"map\":\"--age\",\"x\":1,\"y\":2,\"z\":3}", "not a map name")] {
            let (st, t): (u16, String) = warp_post(&a, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        let _ = std::fs::remove_dir_all(&empty);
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
        assert_eq!(teleport_post(&Api::new(false, false), own, "{}").0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-tp-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(teleport_post(&no_look, None, "{}").0, 403);
        assert_eq!(teleport_post(&no_look, Some("https://evil.example"), "{}").0, 403);
        let (st, t): (u16, String) = teleport_post(&no_look, own, "{}");
        assert!(st == 409 && t.contains("isn't looking for a running game"), "{st} {t}");
        let (st, t): (u16, String) = teleport_post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), own, "{\"map\":\"A\"}");
        assert!(st == 409 && t.contains("warp needs the playtest tools folder"), "{st} {t}");
        let d: PB = tools_dir("teleport");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for (b, why) in [("{}", "map"), ("{\"map\":\"--age\"}", "not a map name"), ("{\"map\":\"A b\"}", "not a map name")] {
            let (st, t): (u16, String) = teleport_post(&a, own, b);
            assert!(st == 400 && t.contains(why), "{b}: {st} {t}");
        }
        assert!(!a.warps.busy());
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_without_the_tools_leaves_warping_off() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-none-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let api_none: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        assert!(api_none.longshot_mod_on() && api_none.tools.is_none());
        let e: PB = tools_dir("some");
        let api_some: Api = Api::new(true, true).with_longshot_mod(Some(e.clone()));
        assert!(api_some.longshot_mod_on() && api_some.tools.is_some());
        let _ = std::fs::remove_dir_all(&d);
        std::fs::remove_dir_all(&e).unwrap();
    }

    #[test]
    fn live_control_enforces_origin_stores_pid_and_clears_on_pid_change() {
        let d: PB = tools_dir("ctrl");
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        let own: &str = "http://127.0.0.1:47822";
        assert_eq!(a.answer(&rq("POST", "/api/live/control", &[("content-type", "application/json")], "{\"pid\":55}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/control", &[("origin", own), ("content-type", "application/json")], "{\"pid\":0}")).status, 400);
        let res: Answer = a.answer(&rq("POST", "/api/live/control", &[("origin", own), ("content-type", "application/json")], "{\"pid\":55}"));
        assert_eq!(res.status, 200);
        assert_eq!(*lock(&a.control_pid), Some(55));
        let _ = a.found(Some(99));
        assert_eq!(*lock(&a.control_pid), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_warp_nobody_started_is_told_unknown_and_a_bad_id_is_refused() {
        let d: PB = tools_dir("unknown");
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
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
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn placement_edits_are_taken_only_from_this_program_s_own_page() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-placements-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        let f: PB = crate::placements::path(&d);
        let t: &str = "[\n {\n  \"id\": \"a1\",\n  \"map\": \"M\"\n }\n]\n";
        std::fs::write(&f, t).unwrap();
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/placements/edit", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let bare: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let (st, t2): (u16, String) = post(&bare, &[own], "{}");
        assert!(st == 404 && t2.contains("--longshot-mod"), "{st} {t2}");
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        let g: Answer = a.answer(&rq("GET", "/api/placements", &[], ""));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(g.body).unwrap()).unwrap();
        let ver: &str = v.get("version").and_then(Json::as_str).unwrap();
        let b: String = format!("{{\"op\":\"update\",\"id\":\"a1\",\"version\":\"{ver}\",\"record\":{{\"room\":2}}}}");
        for h in [vec![], vec![("origin", "https://evil.example")], vec![("origin", "http://127.0.0.1:1")]] {
            assert_eq!(post(&a, &h, &b).0, 403, "{h:?}");
        }
        assert_eq!(std::fs::read_to_string(&f).unwrap(), t);
        let (st, t2): (u16, String) = post(&a, &[own], &b);
        assert!(st == 200 && t2.contains("\"room\":2"), "{st} {t2}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn gate_edits_are_taken_only_from_this_program_s_own_page() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-gates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        let f: PB = crate::gates::path(&d);
        let t: &str = "{\n \"extra/gate_01\": {\n  \"map\": \"M\"\n }\n}\n";
        std::fs::write(&f, t).unwrap();
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/gates/edit", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let bare: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let (st, t2): (u16, String) = post(&bare, &[own], "{}");
        assert!(st == 404 && t2.contains("--longshot-mod"), "{st} {t2}");
        assert_eq!(bare.answer(&rq("GET", "/api/gates", &[], "")).status, 404);
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        let g: Answer = a.answer(&rq("GET", "/api/gates", &[], ""));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(g.body).unwrap()).unwrap();
        let ver: &str = v.get("version").and_then(Json::as_str).unwrap();
        assert!(v.get("gates").and_then(|g| g.get("extra/gate_01")).is_some());
        let b: String = format!("{{\"op\":\"update\",\"id\":\"extra/gate_01\",\"version\":\"{ver}\",\"record\":{{\"room\":2}}}}");
        for h in [vec![], vec![("origin", "https://evil.example")], vec![("origin", "http://127.0.0.1:1")]] {
            assert_eq!(post(&a, &h, &b).0, 403, "{h:?}");
        }
        assert_eq!(std::fs::read_to_string(&f).unwrap(), t);
        let (st, t2): (u16, String) = post(&a, &[own], &b);
        assert!(st == 200 && t2.contains("\"room\":2"), "{st} {t2}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_that_is_no_game_is_refused() {
        let a: Api = Api::new(false, false);
        let r: Answer = a.answer(&rq("POST", "/api/open", &[("content-type", "application/json")], "{\"game\":\"no/such/folder\"}"));
        assert_eq!(r.status, 422);
        assert_eq!(a.answer(&rq("GET", "/api/maps", &[], "")).status, 409);
    }

    #[test]
    fn cross_and_associate_endpoints_enforce_origin_and_game_state() {
        let a: Api = Api::new(false, false);
        let r_no_origin: Answer = a.answer(&rq("POST", "/api/editor/associate", &[("content-type", "application/json")], "{}"));
        assert_eq!(r_no_origin.status, 403);
        let r_evil: Answer = a.answer(&rq("POST", "/api/editor/associate", &[("content-type", "application/json"), ("origin", "https://evil.example")], "{}"));
        assert_eq!(r_evil.status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/create", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/retire", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/vanilla", &[("content-type", "application/json")], "{}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/settings/paths", &[("content-type", "application/json")], "{}")).status, 403);
        let r_list: Answer = a.answer(&rq("GET", "/api/cross/list", &[], ""));
        assert_eq!(r_list.status, 409);
        assert_eq!(a.answer(&rq("GET", "/api/drops/audit", &[], "")).status, 409);
        let mut r_actor_req: Req = rq("GET", "/api/cross/actor", &[], "");
        r_actor_req.query = vec![("map".into(), "KokiriForest_Child".into()), ("hash".into(), "123".into())];
        assert_eq!(a.answer(&r_actor_req).status, 409);
        let mut r_drop_req: Req = rq("GET", "/api/drops/actor", &[], "");
        r_drop_req.query = vec![("map".into(), "KokiriForest_Child".into()), ("hash".into(), "123".into())];
        assert_eq!(a.answer(&r_drop_req).status, 409);
    }

    #[test]
    fn validate_path_fields_checks_data_dir() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-val-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dd: PB = base.join("data");
        std::fs::create_dir_all(&dd).unwrap();

        assert_eq!(validate_path_field("modkit", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(false));
        std::fs::write(dd.join("locations.json"), "{\"format\":1,\"locations\":[]}").unwrap();
        assert_eq!(validate_path_field("data_dir", dd.to_str().unwrap(), "", "").get("ok").and_then(Json::as_bool), Some(true));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_fills_routes_validate_and_serve_real_data() {
        let bare: Api = Api::new(false, false);
        assert_eq!(bare.answer(&rq("GET", "/api/enemies/fills", &[], "")).status, 404);
        let mut r409: Req = rq("GET", "/api/enemies/fill", &[], "");
        r409.query = vec![("index".into(), "0".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(bare.answer(&r409).status, 404);

        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-fills-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ex: PB = d.join("data").join("enemy_extras");
        std::fs::create_dir_all(&ex).unwrap();
        let tsv: &str = "extra/horde/KokiriForest/0001\tKokiriForest\t\tchild\tEnemy_Keese\t1.0\t2.0\t3.0\t0.0\t0.0\tair,2.0,6.0\n";
        std::fs::write(ex.join("0.tsv.zs"), ootrr_core::zs::compress_raw(tsv.as_bytes(), None).unwrap()).unwrap();

        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        let sum: Answer = a.answer(&rq("GET", "/api/enemies/fills", &[], ""));
        assert_eq!(sum.status, 200);
        let body: Json = ootrr_core::json::parse(&String::from_utf8(sum.body).unwrap()).unwrap();
        assert_eq!(body.get("fills").and_then(Json::as_arr).map(<[_]>::len), Some(1));

        let mut r: Req = rq("GET", "/api/enemies/fill", &[], "");
        r.query = vec![("index".into(), "0".into()), ("map".into(), "KokiriForest_Child".into())];
        let one: Answer = a.answer(&r);
        assert_eq!(one.status, 200);
        let one_j: Json = ootrr_core::json::parse(&String::from_utf8(one.body).unwrap()).unwrap();
        assert_eq!(one_j.get("map").and_then(Json::as_str), Some("KokiriForest"));
        let rows_arr: &[Json] = one_j.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows_arr.len(), 1);
        assert_eq!(rows_arr[0].get("id").and_then(Json::as_str), Some("fill0:extra/horde/KokiriForest/0001"));
        assert_eq!(rows_arr[0].get("origin").and_then(Json::as_str), Some("fill"));

        let mut bad: Req = rq("GET", "/api/enemies/fill", &[], "");
        bad.query = vec![("index".into(), "99".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&bad).status, 400);

        let mut missing_param: Req = rq("GET", "/api/enemies/fill", &[], "");
        missing_param.query = vec![("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&missing_param).status, 400);

        let mut miss_file: Req = rq("GET", "/api/enemies/fill", &[], "");
        miss_file.query = vec![("index".into(), "9".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&miss_file).status, 404);

        std::fs::write(ex.join("1.tsv.zs"), b"bad-zstd").unwrap();
        assert_eq!(a.answer(&rq("GET", "/api/enemies/fills", &[], "")).status, 422);
        let mut bad_zs: Req = rq("GET", "/api/enemies/fill", &[], "");
        bad_zs.query = vec![("index".into(), "1".into()), ("map".into(), "KokiriForest".into())];
        assert_eq!(a.answer(&bad_zs).status, 422);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silver_game_enforces_origin_tools_and_input_validation() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/silver/game", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"on"}"#).0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-sv-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(post(&no_look, &[], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = no_look.answer(&rq("POST", "/api/silver/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&no_look, &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("silver-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(d.clone())), &[own], r#"{"op":"on"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad"}"#,
            r#"{"op":"set","spots":[[0,0,0],[1,0,0],[2,0,0],[3,0,0],[4,0,0],[5,0,0]]}"#,
            r#"{"op":"set","map":"--age"}"#,
            r#"{"op":"set","simulate":"X"}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let wrong_map: crate::silver_live::Op = crate::silver_live::parse(
            &ootrr_core::json::parse(r#"{"op":"set","map":"WaterTemple"}"#).unwrap(),
        )
        .unwrap();
        let fam_err: Fail = crate::silver_live::validate(&wrong_map, Some("KokiriForest_Child")).unwrap_err();
        assert_eq!(fam_err.status, 409);
        let warp_id: u64 = a.warps.begin("KokiriForest_Child", [0.0, 0.0, 0.0]).unwrap();
        let (st_busy, t_busy): (u16, String) = post(&a, &[own], r#"{"op":"on"}"#);
        assert_eq!(st_busy, 409);
        assert!(!t_busy.contains("a warp is already running"), "{st_busy} {t_busy}");
        a.warps.finish(warp_id, Some(0));
        assert!(!a.warps.busy());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn skin_live_enforces_mod_origin_and_json_and_says_why_without_a_game() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/skin/live", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"status"}"#).0, 404);
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-skin-live-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        assert_eq!(post(&a, &[], r#"{"op":"status"}"#).0, 403);
        assert_eq!(post(&a, &[("origin", "https://evil.example")], r#"{"op":"status"}"#).0, 403);
        let no_ct: Answer = a.answer(&rq("POST", "/api/skin/live", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);
        let (st, t): (u16, String) = post(&a, &[own], r#"{"op":"status"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
    }

    #[test]
    fn skin_paint_is_taken_from_the_own_page_only() {
        let a: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json: (&str, &str) = ("content-type", "application/json");
        let body: &str = r#"{"skin":"A_Alb","parts":[]}"#;
        assert_eq!(a.answer(&rq("POST", "/api/skin/paint", &[json], body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/paint", &[json, ("origin", "https://evil.example")], body)).status, 403);
        assert_ne!(a.answer(&rq("POST", "/api/skin/paint", &[json, own], body)).status, 403);
    }

    fn fight_dir_is(d: &P) {
        let names: Vec<String> = std::fs::read_dir(d.join("behaviors")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Enemy_C_MoblinClub.json"]);
    }

    #[test]
    fn feat_another_enemy_is_refused_on_every_fight_route_and_nothing_is_written() {
        let d: PB = crate::fight::tests::data("api-other");
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        let heads: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let mut get: Req = rq("GET", "/api/behavior/view", &[], "");
        get.query = vec![("enemy".to_string(), "Enemy_C_Other".to_string())];
        assert_eq!(a.answer(&get).status, 400);
        for (from, to) in [("\"Enemy_C_MoblinClub\"", "\"Enemy_C_Other\""), ("\"Enemy_Moblin_Club\"", "\"Enemy_Moblin\"")] {
            let body: String = format!("{{\"recipe\": {}}}", crate::fight::tests::SHIPPED.replace(from, to));
            for path in ["/api/behavior/check", "/api/behavior/save"] {
                let o: Answer = a.answer(&rq("POST", path, &heads, &body));
                assert_eq!(o.status, 400, "{path} {to} {}", String::from_utf8_lossy(&o.body));
            }
        }
        assert_eq!(std::fs::read_to_string(crate::fight::file(&d)).unwrap(), crate::fight::tests::SHIPPED);
        fight_dir_is(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_fight_is_saved_from_the_own_page_only() {
        let d: PB = crate::fight::tests::data("api-origin");
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        let json: (&str, &str) = ("content-type", "application/json");
        let body: String = format!("{{\"recipe\": {}}}", crate::fight::tests::changed());
        assert_eq!(a.answer(&rq("POST", "/api/behavior/save", &[json], &body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/save", &[json, ("origin", "https://evil.example")], &body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/save", &[json, ("origin", "http://127.0.0.1:47822")], &body)).status, 409);
        let create_body: String = format!("{{\"enemy\": \"Enemy_C_OriginTest\", \"base\": \"{}\"}}", crate::fight::BASE);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/create", &[json], &create_body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/create", &[json, ("origin", "https://evil.example")], &create_body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/create", &[json, ("origin", "http://127.0.0.1:47822")], &create_body)).status, 409);
        assert_eq!(std::fs::read_to_string(crate::fight::file(&d)).unwrap(), crate::fight::tests::SHIPPED);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_try_in_game_is_off_without_a_playbook_and_a_press_from_elsewhere_or_while_busy_writes_nothing() {
        let d: PB = crate::fight::tests::data("api-try-origin");
        let mut a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        let json: (&str, &str) = ("content-type", "application/json");
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let body: String = format!("{{\"recipe\": {}}}", crate::fight::tests::changed());
        let got: Answer = a.answer(&rq("GET", "/api/behavior/try", &[], ""));
        assert_eq!((got.status, ootrr_core::json::parse(&String::from_utf8(got.body).unwrap()).unwrap()), (200, crate::fight_try::shown("off", crate::fight_try::OFF, false)));
        assert_eq!(a.answer(&rq("POST", "/api/behavior/try", &[json, own], &body)).status, 409);
        assert!(Api::new(false, false).with_fight_play(Some("h9")).is_err());
        let f: Arc<crate::fight_try::tests::Fake> = Arc::new(crate::fight_try::tests::Fake::new("api", crate::fight_try::tests::nobody()));
        let t: crate::fight_try::Try = crate::fight_try::tests::tried(&f);
        a.fight_try = Some(t.clone());
        assert_eq!(a.answer(&rq("POST", "/api/behavior/try", &[json], &body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/behavior/try", &[json, ("origin", "https://evil.example")], &body)).status, 403);
        assert!(t.claim());
        let busy: Answer = a.answer(&rq("POST", "/api/behavior/try", &[json, own], &body));
        assert_eq!((busy.status, String::from_utf8(busy.body).unwrap().contains(crate::fight_try::BUSY)), (409, true));
        t.release();
        assert_eq!(a.answer(&rq("POST", "/api/behavior/try", &[json, own], &body)).status, 409);
        assert!(t.claim());
        assert_eq!(std::fs::read_to_string(crate::fight::file(&d)).unwrap(), crate::fight::tests::SHIPPED);
        assert!(f.calls.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&f.sitting);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_the_fight_routes_answer_from_the_shown_game_and_check_writes_nothing() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let d: PB = crate::fight::tests::data("api-game");
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        a.open(&g, None, &[]).unwrap();
        let heads: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let read = |o: Answer| (o.status, ootrr_core::json::parse(&String::from_utf8(o.body).unwrap()).unwrap());
        let (st, list_v): (u16, Json) = read(a.answer(&rq("GET", "/api/behavior/enemies", &[], "")));
        assert_eq!(st, 200, "{list_v}");
        assert!(list_v.get("enemies").and_then(Json::as_arr).is_some_and(|e| e.len() >= 42), "{list_v}");
        let mut get: Req = rq("GET", "/api/behavior/view", &[], "");
        get.query = vec![("enemy".to_string(), crate::fight::ENEMY.to_string())];
        let (st, v): (u16, Json) = read(a.answer(&get));
        let n: Option<usize> = v.get("view").and_then(|x| x.get("levels")).and_then(Json::as_arr).map(<[Json]>::len);
        assert_eq!((st, n.is_some_and(|c| c >= 2)), (200, true), "{v}");
        let c: Json = crate::fight::tests::changed();
        let body: String = format!("{{\"recipe\": {c}}}");
        let (st, v): (u16, Json) = read(a.answer(&rq("POST", "/api/behavior/check", &heads, &body)));
        assert_eq!((st, v.get("recipe")), (200, Some(&c)));
        assert_eq!(std::fs::read_to_string(crate::fight::file(&d)).unwrap(), crate::fight::tests::SHIPPED);
        fight_dir_is(&d);
        let (st, v): (u16, Json) = read(a.answer(&rq("POST", "/api/behavior/save", &heads, &body)));
        assert_eq!((st, v.get("game")), (200, Some(&Json::Null)), "{v}");
        let saved: String = std::fs::read_to_string(crate::fight::file(&d)).unwrap();
        assert_eq!(ootrr_core::fight::recipe::parse(&saved).unwrap(), ootrr_core::fight::recipe::parse(&c.to_string()).unwrap());
        fight_dir_is(&d);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_save_with_the_test_mod_writes_its_pack_and_says_so() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let d: PB = crate::fight::tests::data("api-try");
        let m: PB = crate::fight_mod::tests::fixture("api-try", &g);
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        a.open(&g, None, &[]).unwrap();
        let a: Api = a.with_fight_mod(Some(m.as_path())).unwrap();
        let pack: PB = m.join("romfs").join(ootrr_core::custom_enemies::pack::pack_of(crate::fight::ENEMY));
        let before: Vec<u8> = std::fs::read(&pack).unwrap();
        let heads: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let o: Answer = a.answer(&rq("POST", "/api/behavior/save", &heads, &format!("{{\"recipe\": {}}}", crate::fight::tests::changed())));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(o.body).unwrap()).unwrap();
        println!("{v}");
        assert_eq!((o.status, v.get("game").and_then(|x| x.get("written"))), (200, Some(&Json::Bool(true))), "{v}");
        assert!(v.get("game").and_then(|x| x.get("text")).and_then(Json::as_str).is_some_and(|t| !t.is_empty()));
        assert_ne!(std::fs::read(&pack).unwrap(), before);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&m);
    }

    #[test]
    fn feat_a_try_saves_the_fight_answers_at_once_and_its_worker_swaps_it_in() {
        let Some(g) = crate::fight::tests::game() else {
            return;
        };
        let d: PB = crate::fight::tests::data("api-try-go");
        let mut a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        a.open(&g, None, &[]).unwrap();
        let f: Arc<crate::fight_try::tests::Fake> = Arc::new(crate::fight_try::tests::Fake::new("api-go", crate::fight_try::tests::nobody()));
        let t: crate::fight_try::Try = crate::fight_try::tests::tried(&f);
        a.fight_try = Some(t.clone());
        let heads: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let c: Json = crate::fight::tests::changed();
        let o: Answer = a.answer(&rq("POST", "/api/behavior/try", &heads, &format!("{{\"recipe\": {c}}}")));
        let v: Json = ootrr_core::json::parse(&String::from_utf8(o.body).unwrap()).unwrap();
        println!("{v}");
        assert_eq!((o.status, v.get("recipe"), v.get("try").and_then(|x| x.get("state")).and_then(Json::as_str)), (200, Some(&c), Some("changing")), "{v}");
        crate::fight_try::tests::settle(&f, &t, 5);
        assert_eq!(f.done(), ["games", "reserve", "launch"]);
        let saved: String = std::fs::read_to_string(crate::fight::file(&d)).unwrap();
        assert_eq!(ootrr_core::fight::recipe::parse(&saved).unwrap(), ootrr_core::fight::recipe::parse(&c.to_string()).unwrap());
        let _ = std::fs::remove_dir_all(&f.sitting);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_a_press_on_the_game_is_logged_with_what_it_asked_and_what_came_back() {
        let r: Req = rq("POST", "/api/skin/live", &[], "{\"op\":\n\"show\"}");
        let a: Answer = Answer::fail(&Fail::new(409, "game not running"));
        let got: String = press_line(17, &r, &a);
        assert!(got.starts_with("press 17 /api/skin/live {\"op\": \"show\"} -> 409 "), "{got}");
        assert!(got.contains("game not running"), "{got}");
        let long: Req = rq("POST", "/api/skin/live", &[], &"x".repeat(5000));
        assert!(press_line(17, &long, &a).len() < 1000);
        assert!(is_game_press("/api/recolor/game") && !is_game_press("/api/skin/paint"));
    }

    #[test]
    fn feat_skin_pick_is_taken_from_the_own_page_only_and_a_bad_aim_is_a_sentence() {
        let a: Api = Api::new(false, false);
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json: (&str, &str) = ("content-type", "application/json");
        let body: &str = r#"{"skin":"A_Alb","parts":[],"at":[0.5,0.5],"reach":15}"#;
        assert_eq!(a.answer(&rq("POST", "/api/skin/pick", &[json], body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/pick", &[json, ("origin", "https://evil.example")], body)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/pick", &[json, own], body)).status, 409);
        for bad in [r#"{"skin":"A_Alb","parts":[]}"#, r#"{"skin":"A_Alb","parts":[],"part":0}"#, r#"{"skin":"A_Alb","parts":[{"pick":"hue"}],"part":0,"at":[0,0],"reach":15}"#] {
            let got: Answer = a.answer(&rq("POST", "/api/skin/pick", &[json, own], bad));
            assert_eq!(got.status, 400, "{bad}");
        }
    }

    #[test]
    fn feat_a_numbered_skin_name_reaches_the_picture_and_pixel_calls_and_a_path_does_not() {
        let a: Api = Api::new(false, false);
        let get = |path: &str, k: &str, name: &str| {
            let mut q: Req = rq("GET", path, &[], "");
            q.query = [(k, name), ("x", "0.5"), ("y", "0.5")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            a.answer(&q).status
        };
        for (path, k) in [("/api/skin.png", "name"), ("/api/skin/pixel", "skin")] {
            for ok in ["Mt_Armor_Enemy_IronKnuckle_Silver_Alb.0", "X_Alb.12", "X_Alb"] {
                assert_eq!(get(path, k, ok), 409, "{path} {ok}");
            }
            for bad in ["X_Alb.123", "X_Alb.0.png", "../X_Alb.0", "X_Alb.", "X_Nrm.0"] {
                assert_eq!(get(path, k, bad), 400, "{path} {bad}");
            }
        }
    }

    #[test]
    fn skin_recipes_are_saved_listed_and_removed_from_the_own_page_only() {
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-skin-recipes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json: (&str, &str) = ("content-type", "application/json");
        let save: &str = r##"{"op":"save","recipe":{"name":"Red","enemy":"Enemy_X","skins":{"X_Alb":[{"to":"#112233","pick":"grey"}]}}}"##;
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[json], save)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[json, ("origin", "https://evil.example")], save)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[own, ("content-type", "text/plain")], save)).status, 415);
        assert!(!d.join("data").join("skin_recipes.json").exists());
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[json, own], save)).status, 200);
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[json, own], save)).status, 409);
        let got: Answer = a.answer(&rq("GET", "/api/skin/recipes", &[], ""));
        assert_eq!(got.status, 200);
        assert!(String::from_utf8(got.body).unwrap().contains("\"Red\""));
        let gone: Answer = a.answer(&rq("POST", "/api/skin/recipes", &[json, own], r#"{"op":"remove","name":"Red"}"#));
        assert_eq!(gone.status, 200);
        assert_eq!(a.answer(&rq("POST", "/api/skin/recipes", &[json, own], r#"{"op":"remove","name":"Red"}"#)).status, 404);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn feat_the_mod_list_names_the_folder_the_map_editors_save_to_and_changes_come_from_the_own_page_only() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-skin-mod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (mk, repo): (PB, PB) = (base.join("modkit"), base.join("repos").join("ootrr"));
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(repo.join("data")).unwrap();
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr"}"#).unwrap();
        std::fs::write(repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json: (&str, &str) = ("content-type", "application/json");
        let got: Answer = a.answer(&rq("GET", "/api/skin/mod", &[], ""));
        assert_eq!(got.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(got.body).unwrap()).unwrap();
        assert_eq!(j.get("folder").and_then(Json::as_str), Some(gs::shown(&repo.join("data")).as_str()));
        let v: String = j.get("version").and_then(Json::as_str).unwrap().to_string();
        let out: String = format!(r#"{{"op":"take_out","enemy":"Enemy_C_Anubis","version":"{v}"}}"#);
        assert_eq!(a.answer(&rq("POST", "/api/skin/mod", &[json], &out)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/mod", &[json, ("origin", "https://evil.example")], &out)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/skin/mod", &[json, own], &out)).status, 404);
        let mut named: Req = rq("GET", "/api/skin/mod", &[], "");
        named.query = vec![("recipe".into(), "Nope".into())];
        assert_eq!(a.answer(&named).status, 404);
        assert!(!repo.join("data").join(crate::skin_mod::FILE).exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn recolor_game_enforces_origin_tools_and_input_validation() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/recolor/game", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"nearby"}"#).0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-rc-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(post(&no_look, &[], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "http://127.0.0.1:1")], "{}").0, 403);
        let no_ct: Answer = no_look.answer(&rq("POST", "/api/recolor/game", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);

        let (st, t): (u16, String) = post(&no_look, &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(empty.clone())), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains(warp::NEEDS_TOOLS), "{st} {t}");

        let d: PB = tools_dir("recolor-game");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(d.clone())), &[own], r#"{"op":"nearby"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");

        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad"}"#,
            r#"{"op":"get","key":"bad"}"#,
            r#"{"op":"spawn","kind":"--age"}"#,
            r#"{"op":"set","key":"1.2","param":"scale","value":99}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn behavior_live_enforces_origin_tools_and_input_validation() {
        let post = |a: &Api, heads: &[(&str, &str)], b: &str| {
            let mut h: Vec<(&str, &str)> = vec![("content-type", "application/json")];
            h.extend_from_slice(heads);
            let o: Answer = a.answer(&rq("POST", "/api/behavior/live", &h, b));
            (o.status, String::from_utf8(o.body).unwrap())
        };
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        assert_eq!(post(&Api::new(false, false), &[own], r#"{"op":"ai","key":"103.1"}"#).0, 404);
        let empty: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-empty-bl-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(empty.clone()));
        assert_eq!(post(&no_look, &[], "{}").0, 403);
        assert_eq!(post(&no_look, &[("origin", "https://evil.example")], "{}").0, 403);
        let no_ct: Answer = no_look.answer(&rq("POST", "/api/behavior/live", &[own, ("content-type", "text/plain")], "{}"));
        assert_eq!(no_ct.status, 415);
        let (st, t): (u16, String) = post(&no_look, &[own], r#"{"op":"ai","key":"103.1"}"#);
        assert!(st == 409 && t.contains("isn't looking"), "{st} {t}");
        let d: PB = tools_dir("behavior-live");
        let (st, t): (u16, String) = post(&Api::new(true, true).with_longshot_mod(Some(d.clone())), &[own], r#"{"op":"ai","key":"103.1"}"#);
        assert!(st == 409 && t.contains("ls4ctl.py"), "{st} {t}");
        let ctl: PB = warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        for bad in [
            r#"{}"#,
            r#"{"op":"bad","key":"103.1"}"#,
            r#"{"op":"ai","key":"bad"}"#,
            r#"{"op":"step","key":"103.1","frames":99}"#,
            r#"{"op":"invoke_verb","key":"103.1","verb":999}"#,
        ] {
            assert_eq!(post(&a, &[own], bad).0, 400, "{bad}");
        }
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silver_targets_returns_gates_offline_and_chest_hashes_as_decimal_strings() {
        let mk: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-silver-targets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&mk);
        std::fs::create_dir_all(mk.join("data")).unwrap();
        let gates_json: &str = r#"{"extra/gate_06":{"map":"KokiriForest","targets":[{"kind":"wall","style":"enemy_barrier_08","map":"KokiriForest_Child"}]},"extra/gate_adult":{"map":"KokiriForest","targets":[{"kind":"wall","style":"enemy_barrier_08","map":"KokiriForest_Adult"}]},"extra/gate_other":{"map":"WaterTemple"}}"#;
        std::fs::write(crate::gates::path(&mk), gates_json).unwrap();
        let bare: Api = Api::new(false, false);
        let mut req: Req = rq("GET", "/api/silver/targets", &[], "");
        req.query = vec![("map".into(), "KokiriForest_Child".into())];
        assert_eq!(bare.answer(&req).status, 404);

        let with_mk: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(with_mk.answer(&rq("GET", "/api/silver/targets", &[], "")).status, 400);
        let mut bad: Req = rq("GET", "/api/silver/targets", &[], "");
        bad.query = vec![("map".into(), "--age".into())];
        assert_eq!(with_mk.answer(&bad).status, 400);

        let got_mk: Answer = with_mk.answer(&req);
        assert_eq!(got_mk.status, 200);
        let mk_j: Json = ootrr_core::json::parse(&String::from_utf8(got_mk.body).unwrap()).unwrap();
        let gs: &Json = mk_j.get("gates").unwrap();
        assert!(gs.get("extra/gate_06").is_some());
        assert!(gs.get("extra/gate_adult").is_none());
        assert!(gs.get("extra/gate_other").is_none());
        assert_eq!(mk_j.get("game_open").and_then(Json::as_bool), Some(false));
        assert_eq!(mk_j.get("why").and_then(Json::as_str), Some("no game folder is open"));
        assert_eq!(mk_j.get("chests").and_then(Json::as_arr).map(<[Json]>::len), Some(0));

        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            let _ = std::fs::remove_dir_all(&mk);
            return;
        };
        with_mk.open(&PB::from(root), None, &[]).unwrap();
        let live: Answer = with_mk.answer(&req);
        assert_eq!(live.status, 200);
        let live_j: Json = ootrr_core::json::parse(&String::from_utf8(live.body).unwrap()).unwrap();
        assert_eq!(live_j.get("game_open").and_then(Json::as_bool), Some(true));
        let chests: &[Json] = live_j.get("chests").and_then(Json::as_arr).unwrap();
        assert!(!chests.is_empty());
        for c in chests {
            let h: &str = c.get("hash").and_then(Json::as_str).unwrap();
            assert!(!h.is_empty() && h.bytes().all(|b| b.is_ascii_digit()), "{c}");
            assert!(h.parse::<u64>().is_ok(), "{h}");
            assert!(c.get("gyaml").and_then(Json::as_str).is_some_and(|g| g.starts_with("Obj_TBox")), "{c}");
            assert_eq!(c.get("pos").and_then(Json::as_arr).map(<[Json]>::len), Some(3), "{c}");
            assert!(c.get("room").is_some(), "{c}");
        }
        assert!(chests.iter().any(|c| c.get("hash").and_then(Json::as_str) == Some("16757992849254467386")));
        let mut miss: Req = rq("GET", "/api/silver/targets", &[], "");
        miss.query = vec![("map".into(), "NoSuchMap".into())];
        assert_eq!(with_mk.answer(&miss).status, 422);
        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn a_spawn_takes_its_spot_as_at_pos_or_x_y_z() {
        let one = |t: &str| spawn_at(&ootrr_core::json::parse(t).unwrap());
        assert_eq!(one(r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2.5,-3]}"#).unwrap(), Some([1.0, 2.5, -3.0]));
        assert_eq!(one(r#"{"kind":"Obj_BrokenBox_A_01","pos":[4,5,6]}"#).unwrap(), Some([4.0, 5.0, 6.0]));
        assert_eq!(one(r#"{"kind":"Obj_Tree_A_01","x":1,"y":2,"z":3}"#).unwrap(), Some([1.0, 2.0, 3.0]));
        assert_eq!(one(r#"{"kind":"Obj_BrokenRock_A_01"}"#).unwrap(), None);
        assert!(one(r#"{"at":[1,2]}"#).unwrap_err().msg.contains("at must be [x, y, z]"));
        assert!(one(r#"{"at":[1,"a",3]}"#).unwrap_err().msg.contains("finite numbers"));
        assert!(one(r#"{"at":[1,2,3],"pos":[1,2,3]}"#).is_err());
        assert!(one(r#"{"x":1}"#).unwrap_err().msg.contains("y must be a number"));
        let d: PB = tools_dir("spawn-spot");
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let bare: Answer = Api::new(false, false).answer(&rq("POST", "/api/game/spawn", &[("content-type", "application/json"), own], r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2,3]}"#));
        assert_eq!(bare.status, 404);
        let enabled: Answer = Api::new(false, false).with_longshot_mod(Some(d.clone())).answer(&rq("POST", "/api/game/spawn", &[("content-type", "application/json"), own], r#"{"kind":"Enemy_Skulltula_Gold","at":[1,2,3]}"#));
        assert_eq!(enabled.status, 409);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn longshot_mod_gate_hides_modkit_and_wip_routes_by_default() {
        let a: Api = Api::new(true, true);
        let info: Json = a.info();
        assert_eq!(info.get("longshot_mod").and_then(Json::as_bool), Some(false));
        assert!(info.get("modkit_path").is_none());
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        for path in [
            "/api/warp",
            "/api/placements",
            "/api/gates",
            "/api/gates/zone-check",
            "/api/gates/zone-new",
            "/api/gates/chests",
            "/api/enemies/placements",
            "/api/enemies/gates",
            "/api/enemies/goal",
            "/api/enemies/kinds",
            "/api/enemies/fills",
            "/api/enemies/fill",
            "/api/silver-rooms",
            "/api/silver/targets",
            "/api/gs/state",
            "/api/gs/map",
            "/api/skin/recipes",
            "/api/skin/mod",
        ] {
            assert_eq!(a.answer(&rq("GET", path, &[], "")).status, 404, "{path}");
        }
        for path in [
            "/api/warp",
            "/api/teleport",
            "/api/game/spawn",
            "/api/spawn",
            "/api/silver/game",
            "/api/recolor/game",
            "/api/editor/game",
            "/api/placements/edit",
            "/api/gates/edit",
            "/api/gates/chest",
            "/api/enemies/reshuffle",
            "/api/enemies/place",
            "/api/enemies/copy-age",
            "/api/enemies/room",
            "/api/silver-rooms",
            "/api/gs/save",
            "/api/gs/check-spot",
            "/api/skin/recipes",
            "/api/skin/mod",
        ] {
            assert_eq!(a.answer(&rq("POST", path, &[("content-type", "application/json"), own], "{}")).status, 404, "{path}");
        }
        assert_eq!(a.answer(&rq("GET", "/api/live/probe", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/tables/summary", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/logic-win/pool", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("GET", "/api/enemies/difficulty", &[], "")).status, 404);
        assert_ne!(a.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "application/json"), own], "{}")).status, 404);
        let dd: PB = tools_dir("data-only-unlock");
        let _ = std::fs::create_dir_all(&dd);
        let _ = std::fs::write(dd.join("gates.json"), "{}");
        let _ = std::fs::write(dd.join("enemy_placements.json"), "[]");
        let da: Api = Api::new(true, true).with_data_dir(Some(dd.clone()));
        assert_eq!(da.info().get("longshot_mod").and_then(Json::as_bool), Some(false));
        assert_eq!(da.info().get("data_edit").and_then(Json::as_bool), Some(true));
        for path in ["/api/gates", "/api/placements", "/api/enemies/gates", "/api/silver-rooms", "/api/gs/state"] {
            assert_ne!(da.answer(&rq("GET", path, &[], "")).status, 404, "data_dir unlocks {path}");
        }
        for path in ["/api/warp", "/api/skin/recipes", "/api/ui/layout"] {
            assert_eq!(da.answer(&rq("GET", path, &[], "")).status, 404, "{path} still needs --longshot-mod");
        }
        let _ = std::fs::remove_dir_all(&dd);
        let d: PB = tools_dir("tables-no-modkit");
        assert_eq!(a.with_data_dir(Some(d.clone())).tables_data_dir(), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gs_save_validates_region_container_attach_and_world_warnings() {
        let mk: PB = tools_dir("gs-save-validation");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(
            mk.join("data").join(gs::CLASSES),
            r#"{"entries":[{"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest"}]}"#,
        )
        .unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        let own: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let kf_out: &str = r#"{"hash":"17067594426901953848","name":"KF GS Know It All House"}"#;

        let no_reg: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","to":[1,2,3]}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r1: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &no_reg));
        assert_eq!(r1.status, 422);
        let j1: Json = ootrr_core::json::parse(&String::from_utf8(r1.body).unwrap()).unwrap();
        assert!(j1.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("region is missing")), "{j1}");

        let null_cont: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","region":"Kokiri Forest","to":[1,2,3],"container":null,"attach_hash":"77"}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r2: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &null_cont));
        assert_eq!(r2.status, 422);
        let j2: Json = ootrr_core::json::parse(&String::from_utf8(r2.body).unwrap()).unwrap();
        assert!(j2.get("error").and_then(Json::as_str).is_some_and(|e| e.contains("attach_hash needs a container")), "{j2}");
        assert!(!mk.join("data").join(gs::POSITIONS).exists());

        let world_reg: String = format!(r#"{{"pool":[{{"id":"kf-1","area":"KF","label":"L","file":"Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs","region":"KF Midos House","to":[1,2,3]}}],"excluded_vanilla":[{kf_out}]}}"#);
        let r3: Answer = a.answer(&rq("POST", "/api/gs/save", &own, &world_reg));
        assert_eq!(r3.status, 200);
        let j3: Json = ootrr_core::json::parse(&String::from_utf8(r3.body).unwrap()).unwrap();
        assert_eq!(j3.get("warnings").and_then(Json::as_arr).map(<[Json]>::len), Some(0), "{j3}");

        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn gs_map_and_check_spot_expose_room_regions_all_regions_and_inferred_region() {
        let Some(root): Option<std::ffi::OsString> = std::env::var_os(crate::opts::ENV).filter(|r| !r.is_empty()) else {
            return;
        };
        let mk: PB = tools_dir("gs-map-infer");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(
            mk.join("data").join(gs::CLASSES),
            r#"{"entries":[{"name":"Deku Tree GS Basement Back Room","hash":"17501688996789643983","region":"Deku Tree Basement Back Room"},{"name":"KF GS Know It All House","hash":"17067594426901953848","region":"Kokiri Forest"}]}"#,
        )
        .unwrap();
        let a: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        a.open(&PB::from(root), None, &[]).unwrap();

        let mut map_req: Req = rq("GET", "/api/gs/map", &[], "");
        map_req.query = vec![("name".into(), "InsideTheDekuTree".into())];
        let map_ans: Answer = a.answer(&map_req);
        assert_eq!(map_ans.status, 200);
        let map_j: Json = ootrr_core::json::parse(&String::from_utf8(map_ans.body).unwrap()).unwrap();
        let rr: &Json = map_j.get("room_regions").unwrap();
        assert_eq!(rr.get("2").and_then(Json::as_arr).map(|v| v.iter().filter_map(Json::as_str).collect::<Vec<&str>>()), Some(vec!["Deku Tree Slingshot Room"]));
        assert!(map_j.get("all_regions").and_then(Json::as_arr).is_some_and(|v| v.len() > 300));
        let pts: &[Json] = map_j.get("region_points").and_then(Json::as_arr).unwrap();
        assert!(!pts.is_empty());
        let sling_pos: &Json = pts.iter().find(|p| p.get("room").and_then(Json::as_i64) == Some(2)).and_then(|p| p.get("pos")).unwrap();

        let own: [(&str, &str); 2] = [("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")];
        let body: String = format!(r#"{{"map":"InsideTheDekuTree","spot":{{"to":{sling_pos}}}}}"#);
        let chk_ans: Answer = a.answer(&rq("POST", "/api/gs/check-spot", &own, &body));
        assert_eq!(chk_ans.status, 200);
        let chk_j: Json = ootrr_core::json::parse(&String::from_utf8(chk_ans.body).unwrap()).unwrap();
        assert_eq!(chk_j.get("inferred_region").and_then(Json::as_str), Some("Deku Tree Slingshot Room"));
        assert_eq!(chk_j.get("inference_kind").and_then(Json::as_str), Some("unique_room"));
        assert_eq!(chk_j.get("room_regions").and_then(Json::as_arr).map(|v| v.iter().filter_map(Json::as_str).collect::<Vec<&str>>()), Some(vec!["Deku Tree Slingshot Room"]));
        assert!(chk_j.get("all_regions").and_then(Json::as_arr).is_some_and(|v| v.len() > 300));

        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn enemy_sizes_spawn_lands_on_the_floor_nearest_links_height_or_above_link_when_none() {
        let p: V3 = [3.0, 10.0, -4.0];
        assert_eq!(ground_spot(p, Some(&[12.0])), ([3.0, 12.5, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[7.0])), ([3.0, 7.5, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[-5.0, 9.25, 14.5])), ([3.0, 9.75, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[10.0, 15.0])), ([3.0, 10.5, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[16.5, -21.0, f64::NAN])), ([3.0, 11.5, -4.0], "link"));
        assert_eq!(ground_spot(p, Some(&[16.0])), ([3.0, 16.5, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[-20.0])), ([3.0, -19.5, -4.0], "floor"));
        assert_eq!(ground_spot(p, Some(&[])), ([3.0, 11.5, -4.0], "link"));
        assert_eq!(ground_spot(p, None), ([3.0, 11.5, -4.0], "link"));
    }

    #[test]
    fn enemy_sizes_spawn_finds_the_games_map_by_name_then_by_family() {
        let def = |base: &str, variant: bool| crate::maps::Def { base: base.to_string(), area: base.to_string(), body: base.to_string(), tiles: std::collections::BTreeSet::new(), variant };
        let defs: Vec<crate::maps::Def> = vec![def("KokiriForest_Child", false), def("KokiriForest_Adult", false), def("HyruleField", false), def("HyruleField_Night", true)];
        assert_eq!(ground_map(&defs, "KokiriForest_Adult").as_deref(), Some("KokiriForest_Adult"));
        assert_eq!(ground_map(&defs, "HyruleField").as_deref(), Some("HyruleField"));
        assert_eq!(ground_map(&defs, "HyruleField_Child").as_deref(), Some("HyruleField"));
        assert_eq!(ground_map(&defs, "KokiriForest").as_deref(), Some("KokiriForest_Child"));
        assert_eq!(ground_map(&defs, "FireTemple"), None);
        assert_eq!(ground_map(&[], "HyruleField"), None);
    }

    #[test]
    fn enemy_sizes_spawn_refuses_a_ground_flag_that_is_not_true_or_false() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let d: PB = tools_dir("spawn-ground");
        let ctl: PB = crate::warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ctl.parent().unwrap()).unwrap();
        std::fs::write(&ctl, "x").unwrap();
        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        let bad: Answer = a.answer(&rq("POST", "/api/game/spawn", &[("content-type", "application/json"), own], r#"{"kind":"Enemy_Stalfos","at":[1,2,3],"ground":"yes"}"#));
        assert_eq!(bad.status, 400);
        assert!(String::from_utf8(bad.body).unwrap().contains("ground must be true or false"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn enemy_sizes_reports_a_missing_file_then_gates_validates_and_round_trips() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let path: &str = "/api/enemies/sizes";
        let dd: PB = tools_dir("enemy-sizes");
        let api: Api = Api::new(false, false).with_data_dir(Some(dd.clone()));
        assert!(!api.longshot_mod_on());

        let missing: Answer = api.answer(&rq("GET", path, &[], ""));
        assert_eq!(missing.status, 200);
        let missing_j: Json = ootrr_core::json::parse(&String::from_utf8(missing.body).unwrap()).unwrap();
        assert_eq!(missing_j.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing_j.get("path").and_then(Json::as_str), Some(gs::shown(&dd.join("enemy_sizes.json")).as_str()));
        let good: &str = r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":0.35},"XL":{"scale":3.333}}}"#;
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], good)).status, 404);

        let entry = |actor: &str, scale: &str| format!(r#"{{"actor":"{actor}","scale":{scale},"hp_mult":9.0,"damage_mult":9.0,"speed_mult":9.0,"turn_speed_mult":9.0,"attack_interval_mult":9.0,"sight_mult":9.0,"overrides":{{"color_frame":2,"hp":null,"damage":7,"pins":{{"Speed":1.5}}}}}}"#);
        let sizes: String = format!(
            r#"{{"version":1,"weights":{{"XS":1,"S":2,"M":3,"L":4,"XL":5}},"kinds":{{"Enemy_Amos":{{"XS":{},"S":{},"L":{},"XL":{}}},"Enemy_Keese":{{"L":{},"XL":{}}}}}}}"#,
            entry("Enemy_C_XS_Amos", "0.4"),
            entry("Enemy_C_S_Amos", "0.632"),
            entry("Enemy_C_L_Amos", "1.581"),
            entry("Enemy_C_XL_Amos", "2.5"),
            entry("Enemy_C_L_Keese", "1.581"),
            entry("Enemy_C_XL_Keese", "2.5"),
        );
        std::fs::write(dd.join("enemy_sizes.json"), &sizes).unwrap();
        std::fs::write(dd.join("enemy_kinds.json"), r#"{"Enemy_Amos":{"name":"Armos","body":{"radius":0.85,"height":1.925}},"Enemy_Keese":{"name":"Keese","body":{"radius":0.5,"height":0.4}}}"#).unwrap();

        let get: Answer = api.answer(&rq("GET", path, &[], ""));
        assert_eq!(get.status, 200, "{}", String::from_utf8_lossy(&get.body));
        let loaded: Json = ootrr_core::json::parse(&String::from_utf8(get.body).unwrap()).unwrap();
        assert_eq!(loaded.get("found"), Some(&Json::Bool(true)));
        assert_eq!(loaded.get("weights").and_then(|w| w.get("XL")).and_then(Json::as_i64), Some(5));
        let rows: &[Json] = loaded.get("kinds").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get("kind").and_then(Json::as_str), Some("Enemy_Amos"));
        assert_eq!(rows[0].get("name").and_then(Json::as_str), Some("Armos"));
        assert_eq!(rows[0].get("body_size").and_then(Json::as_f64), Some(1.925));
        assert_eq!(rows[0].get("hand_tuned"), Some(&Json::Bool(false)));
        assert_eq!(rows[1].get("body_size").and_then(Json::as_f64), Some(1.0));
        assert!(rows[1].get("tiers").and_then(|t| t.get("XS")).is_none());

        assert_eq!(api.answer(&rq("POST", path, &[json_ct], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, ("origin", "https://evil.example")], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, ("origin", "http://127.0.0.1:1")], good)).status, 403);
        assert_eq!(api.answer(&rq("POST", path, &[("content-type", "text/plain"), own], good)).status, 415);
        for bad in [
            r#"{}"#,
            r#"{"kind":"Enemy_Amos","tiers":{}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":20.5}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XS":{"scale":0.01}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"XL":{"scale":"big"}}}"#,
            r#"{"kind":"Enemy_Amos","tiers":{"M":{"scale":1.5}}}"#,
        ] {
            assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], bad)).status, 400, "{bad}");
        }
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], r#"{"kind":"Enemy_Nope","tiers":{"L":{"scale":1.5}}}"#)).status, 404);
        assert_eq!(std::fs::read_to_string(dd.join("enemy_sizes.json")).unwrap(), sizes);

        let post: Answer = api.answer(&rq("POST", path, &[json_ct, own], good));
        assert_eq!(post.status, 200, "{}", String::from_utf8_lossy(&post.body));
        let saved: Json = ootrr_core::json::parse(&String::from_utf8(post.body).unwrap()).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert!(!dd.join("enemy_sizes.json.tmp").exists());
        let disk: String = std::fs::read_to_string(dd.join("enemy_sizes.json")).unwrap();
        assert!(disk.starts_with("{\n  \"version\": 1,\n  \"weights\": {\n    \"XS\": 1,") && disk.ends_with("}\n"), "{disk}");

        let again: Answer = api.answer(&rq("GET", path, &[], ""));
        let reloaded: Json = ootrr_core::json::parse(&String::from_utf8(again.body).unwrap()).unwrap();
        assert_eq!(reloaded.get("weights"), loaded.get("weights"));
        let amos: &Json = &reloaded.get("kinds").and_then(Json::as_arr).unwrap()[0];
        assert_eq!(saved.get("kind"), Some(amos));
        assert_eq!(amos.get("hand_tuned"), Some(&Json::Bool(true)));
        let tiers: &Json = amos.get("tiers").unwrap();
        let old_tiers: &Json = rows[0].get("tiers").unwrap();
        let want: [(&str, f64, [f64; 6]); 2] = [("XS", 0.35, [0.35, 0.533, 1.604, 1.604, 0.623, 0.73]), ("XL", 3.333, [1.524, 2.059, 0.582, 0.582, 1.719, 1.435])];
        for (t, scale, mults) in want {
            let e: &Json = tiers.get(t).unwrap();
            assert_eq!(e.get("scale").and_then(Json::as_f64), Some(scale));
            for (k, m) in ["hp_mult", "damage_mult", "speed_mult", "turn_speed_mult", "attack_interval_mult", "sight_mult"].iter().zip(mults) {
                assert_eq!(e.get(k).and_then(Json::as_f64), Some(m), "{t} {k}");
            }
            assert_eq!(e.get("hand_tuned"), Some(&Json::Bool(true)));
            assert_eq!(e.get("actor"), old_tiers.get(t).and_then(|o| o.get("actor")));
            assert_eq!(e.get("overrides"), old_tiers.get(t).and_then(|o| o.get("overrides")));
            assert_eq!(e.get("overrides").and_then(|o| o.get("pins")).and_then(|p| p.get("Speed")).and_then(Json::as_f64), Some(1.5));
        }
        assert_eq!(tiers.get("S"), old_tiers.get("S"));
        assert_eq!(tiers.get("L"), old_tiers.get("L"));
        assert_eq!(reloaded.get("kinds").and_then(Json::as_arr).unwrap()[1], rows[1]);
        let _ = std::fs::remove_dir_all(&dd);
    }

    #[test]
    fn enemy_sizes_never_reads_the_modkit_copy() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-enemy-sizes-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let repo: PB = base.join("repos").join("ootrr");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(repo.join("data")).unwrap();
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr"}"#).unwrap();
        std::fs::write(mk.join("data").join("enemy_sizes.json"), r#"{"version":1,"weights":{},"kinds":{"Enemy_Stale":{}}}"#).unwrap();
        std::fs::write(repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        let res: Answer = api.answer(&rq("GET", "/api/enemies/sizes", &[], ""));
        assert_eq!(res.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(res.body).unwrap()).unwrap();
        assert_eq!(j.get("found"), Some(&Json::Bool(false)));
        assert_eq!(j.get("path").and_then(Json::as_str), Some(gs::shown(&repo.join("data").join("enemy_sizes.json")).as_str()));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemy_sizes_skips_the_modkit_copy_when_modkit_data_holds_gates() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let path: &str = "/api/enemies/sizes";
        let base: PB = std::env::temp_dir().join(format!("ootrr-enemy-sizes-gates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let repo: PB = base.join("repos").join("ootrr");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(repo.join("data")).unwrap();
        let stale: &str = r#"{"version":1,"weights":{},"kinds":{"Enemy_Amos":{},"Enemy_Stale":{}}}"#;
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr"}"#).unwrap();
        std::fs::write(mk.join("data").join("gates.json"), "{}").unwrap();
        std::fs::write(mk.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(mk.join("data").join("enemy_sizes.json"), stale).unwrap();
        std::fs::write(repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        let repo_file: PB = repo.join("data").join("enemy_sizes.json");
        let repo_shown: String = gs::shown(&repo_file);
        let good: &str = r#"{"kind":"Enemy_Amos","tiers":{"L":{"scale":1.5}}}"#;
        let parsed = |a: Answer| ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap();
        let mk_copy = || std::fs::read_to_string(mk.join("data").join("enemy_sizes.json")).unwrap();

        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(api.tables_data_dir(), Some(mk.join("data")));
        assert_eq!(api.sizes_dir(), Some(repo.join("data")));
        let missing: Json = parsed(api.answer(&rq("GET", path, &[], "")));
        assert_eq!(missing.get("found"), Some(&Json::Bool(false)));
        assert_eq!(missing.get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(api.answer(&rq("POST", path, &[json_ct, own], good)).status, 404);
        assert_eq!(mk_copy(), stale);

        std::fs::write(&repo_file, r#"{"version":1,"weights":{},"kinds":{"Enemy_Amos":{}}}"#).unwrap();
        let got: Json = parsed(api.answer(&rq("GET", path, &[], "")));
        assert_eq!(got.get("found"), Some(&Json::Bool(true)));
        assert_eq!(got.get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(got.get("kinds").and_then(Json::as_arr).map(<[Json]>::len), Some(1));
        let post: Answer = api.answer(&rq("POST", path, &[json_ct, own], good));
        assert_eq!(post.status, 200, "{}", String::from_utf8_lossy(&post.body));
        assert_eq!(parsed(post).get("path").and_then(Json::as_str), Some(repo_shown.as_str()));
        assert_eq!(mk_copy(), stale);
        assert!(!mk.join("data").join("enemy_sizes.json.tmp").exists());
        assert!(std::fs::read_to_string(&repo_file).unwrap().contains("\"hand_tuned\": true"));

        let aimed: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone())).with_data_dir(Some(mk.join("data")));
        assert_eq!(aimed.sizes_dir(), Some(repo.join("data")));
        assert_eq!(aimed.answer(&rq("POST", path, &[json_ct, own], good)).status, 200);
        assert_eq!(mk_copy(), stale);

        std::fs::remove_file(mk.join("data").join("enemy-tables-source.json")).unwrap();
        assert!(aimed.sizes_dir().is_none_or(|d| !same_dir(&d, &mk.join("data"))));
        let lone: Answer = aimed.answer(&rq("POST", path, &[json_ct, own], r#"{"kind":"Enemy_Stale","tiers":{"L":{"scale":1.5}}}"#));
        assert_ne!(lone.status, 200);
        assert_eq!(mk_copy(), stale);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn enemies_difficulty_enforces_gates_validates_and_round_trips() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let json_ct: (&str, &str) = ("content-type", "application/json");
        let kinds_orig: &str = concat!(
            "{\n",
            " \"Enemy_Amos\": {\n",
            "  \"name\": \"Armos\",\n",
            "  \"rank\": 4,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"floor\"],\n",
            "  \"can_be_placed\": true,\n",
            "  \"notes\": {\n",
            "   \"basis\": \"seen\",\n",
            "   \"local\": {\"hp\": 1}\n",
            "  }\n",
            " },\n",
            " \"Enemy_Keese\": {\n",
            "  \"name\": \"Keese\",\n",
            "  \"rank\": 1,\n",
            "  \"source\": \"vanilla\",\n",
            "  \"anchors\": [\"air\"],\n",
            "  \"can_be_placed\": true,\n",
            "  \"notes\": {\"keep\": true}\n",
            " }\n",
            "}\n",
        );
        let places_orig: &str = r#"[{"id":"p1","source":"vanilla","scope":"enemy","kind":"Enemy_Amos","can_be_swapped":true},{"id":"p2","source":"vanilla","scope":"enemy","kind":"Enemy_Keese","can_be_swapped":false,"cannot_be_swapped_reason":"untested"}]"#;

        let empty_dd: PB = tools_dir("enemies-difficulty-empty");
        let empty_api: Api = Api::new(false, false).with_data_dir(Some(empty_dd.clone()));
        assert_eq!(empty_api.answer(&rq("GET", "/api/enemies/difficulty", &[], "")).status, 422);
        let _ = std::fs::remove_dir_all(&empty_dd);

        let dd: PB = tools_dir("enemies-difficulty-data");
        std::fs::write(dd.join("enemy_kinds.json"), kinds_orig).unwrap();
        std::fs::write(dd.join("enemy_placements.json"), places_orig).unwrap();
        let data_api: Api = Api::new(false, false).with_data_dir(Some(dd.clone()));
        assert!(!data_api.longshot_mod_on());
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "https://evil.example")], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "http://127.0.0.1:1")], "{}")).status, 403);
        assert_eq!(data_api.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "text/plain"), own], "{}")).status, 415);

        let dd_get: Answer = data_api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(dd_get.status, 200);
        let dd_loaded: Json = ootrr_core::json::parse(&String::from_utf8(dd_get.body).unwrap()).unwrap();
        assert_eq!(dd_loaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        let dd_in_goal: &Json = dd_loaded.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(dd_in_goal.get("spots").and_then(Json::as_i64), Some(2));
        assert_eq!(dd_in_goal.get("total").and_then(Json::as_i64), Some(5));
        let mut dd_weights: Json = dd_loaded.get("weights").unwrap().clone();
        let mut dd_ve: Json = dd_weights.get("very_easy").unwrap().clone();
        dd_ve.put("1", Json::Int(39));
        dd_weights.put("very_easy", dd_ve);
        let dd_save_body: String = Json::obj()
            .with("weights", dd_weights)
            .with("ranks", Json::obj().with("Enemy_Amos", Json::Int(6)).with("Enemy_Keese", Json::Int(1)))
            .to_string();
        let dd_post: Answer = data_api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &dd_save_body));
        assert_eq!(dd_post.status, 200, "{}", String::from_utf8_lossy(&dd_post.body));
        let dd_saved: Json = ootrr_core::json::parse(&String::from_utf8(dd_post.body).unwrap()).unwrap();
        assert_eq!(dd_saved.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(dd_saved.get("updated_ranks"), Some(&Json::obj().with("Enemy_Amos", Json::Int(6))));
        let dd_reloaded_res: Answer = data_api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(dd_reloaded_res.status, 200);
        let dd_reloaded: Json = ootrr_core::json::parse(&String::from_utf8(dd_reloaded_res.body).unwrap()).unwrap();
        assert_eq!(dd_reloaded.get("data_source").and_then(Json::as_str), Some("data_dir"));
        assert_eq!(dd_reloaded.get("weights").and_then(|w| w.get("very_easy")).and_then(|r| r.get("1")).and_then(Json::as_i64), Some(39));
        assert_eq!(dd_reloaded.get("vanilla").and_then(|v| v.get("in_goal")).and_then(|g| g.get("total")).and_then(Json::as_i64), Some(7));
        assert!(!dd.join("data").exists());
        let dd_kinds_disk: String = std::fs::read_to_string(dd.join("enemy_kinds.json")).unwrap();
        assert!(dd_kinds_disk.contains("\"local\": {\"hp\": 1}"));
        assert!(dd_kinds_disk.contains("\"rank\": 6,"));

        let mk: PB = tools_dir("enemies-difficulty");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::write(mk.join("data").join("enemy_kinds.json"), kinds_orig).unwrap();
        std::fs::write(mk.join("data").join("enemy_placements.json"), places_orig).unwrap();

        let api: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone())).with_data_dir(Some(dd.clone()));
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "https://evil.example")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, ("origin", "http://127.0.0.1:1")], "{}")).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[("content-type", "text/plain"), own], "{}")).status, 415);

        let get_res: Answer = api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(get_res.status, 200);
        let loaded: Json = ootrr_core::json::parse(&String::from_utf8(get_res.body).unwrap()).unwrap();
        assert_eq!(loaded.get("data_source").and_then(Json::as_str), Some("modkit"));
        let in_goal: &Json = loaded.get("vanilla").and_then(|v| v.get("in_goal")).unwrap();
        assert_eq!(in_goal.get("spots").and_then(Json::as_i64), Some(2));
        assert_eq!(in_goal.get("total").and_then(Json::as_i64), Some(5));
        let mut weights: Json = loaded.get("weights").unwrap().clone();

        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], "{}")).status, 400);
        let mut bad_rank_w: Json = weights.clone();
        let mut row: Json = bad_rank_w.get("very_easy").unwrap().clone();
        row.put("1", Json::Int(-5));
        bad_rank_w.put("very_easy", row);
        let bad_w_body: String = Json::obj().with("weights", bad_rank_w).to_string();
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &bad_w_body)).status, 400);

        let bad_r_body: String = Json::obj().with("weights", weights.clone()).with("ranks", Json::obj().with("Enemy_Amos", Json::Int(11))).to_string();
        assert_eq!(api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &bad_r_body)).status, 400);

        let mut ve: Json = weights.get("very_easy").unwrap().clone();
        ve.put("1", Json::Int(42));
        weights.put("very_easy", ve);
        let save_body: String = Json::obj()
            .with("weights", weights.clone())
            .with("ranks", Json::obj().with("Enemy_Amos", Json::Int(7)).with("Enemy_Keese", Json::Int(1)))
            .to_string();
        let post_res: Answer = api.answer(&rq("POST", "/api/enemies/difficulty", &[json_ct, own], &save_body));
        assert_eq!(post_res.status, 200, "{}", String::from_utf8_lossy(&post_res.body));
        let saved: Json = ootrr_core::json::parse(&String::from_utf8(post_res.body).unwrap()).unwrap();
        assert_eq!(saved.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(saved.get("updated_ranks"), Some(&Json::obj().with("Enemy_Amos", Json::Int(7))));

        let reloaded_res: Answer = api.answer(&rq("GET", "/api/enemies/difficulty", &[], ""));
        assert_eq!(reloaded_res.status, 200);
        let reloaded: Json = ootrr_core::json::parse(&String::from_utf8(reloaded_res.body).unwrap()).unwrap();
        assert_eq!(reloaded.get("data_source").and_then(Json::as_str), Some("modkit"));
        assert_eq!(reloaded.get("weights").and_then(|w| w.get("very_easy")).and_then(|r| r.get("1")).and_then(Json::as_i64), Some(42));
        assert_eq!(reloaded.get("vanilla").and_then(|v| v.get("in_goal")).and_then(|g| g.get("total")).and_then(Json::as_i64), Some(8));

        let kinds_disk: String = std::fs::read_to_string(mk.join("data").join("enemy_kinds.json")).unwrap();
        assert!(kinds_disk.contains("\"local\": {\"hp\": 1}"));
        assert!(kinds_disk.contains("\"notes\": {\"keep\": true}"));
        assert!(kinds_disk.contains("\"rank\": 7,"));
        let _ = std::fs::remove_dir_all(&dd);
        let _ = std::fs::remove_dir_all(&mk);
    }


    #[test]
    fn live_select_enforces_origin_updates_target_pid_and_resets_control_pid() {
        let a: Api = Api::new(true, true);
        let own: &str = "http://127.0.0.1:47822";
        let ct: (&str, &str) = ("content-type", "application/json");
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct], "{\"pid\":42}")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", "https://evil.example")], "{\"pid\":42}")).status, 403);
        assert_eq!(a.answer(&rq("OPTIONS", "/api/live/select", &[("origin", "https://evil.example")], "")).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":0}")).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":\"bad\"}")).status, 400);

        *lock(&a.control_pid) = Some(55);
        let set_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":99}"));
        assert_eq!((set_res.status, set_res.open), (200, false));
        let set_j: Json = ootrr_core::json::parse(&String::from_utf8(set_res.body).unwrap()).unwrap();
        assert_eq!(set_j.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(set_j.get("target_pid"), Some(&Json::Int(99)));
        assert_eq!(a.live().unwrap().target_pid(), Some(99));
        assert_eq!(*lock(&a.control_pid), None);

        *lock(&a.control_pid) = Some(99);
        let same_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":99}"));
        assert_eq!(same_res.status, 200);
        assert_eq!(*lock(&a.control_pid), Some(99));

        let clr_res: Answer = a.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":null}"));
        assert_eq!(clr_res.status, 200);
        let clr_j: Json = ootrr_core::json::parse(&String::from_utf8(clr_res.body).unwrap()).unwrap();
        assert_eq!(clr_j.get("target_pid"), Some(&Json::Null));
        assert_eq!(a.live().unwrap().target_pid(), None);
        assert_eq!(*lock(&a.control_pid), None);

        let no_look: Api = Api::new(false, false);
        assert_eq!(no_look.answer(&rq("POST", "/api/live/select", &[ct, ("origin", own)], "{\"pid\":12}")).status, 409);
    }

    #[test]
    fn live_games_enforces_same_origin_and_respects_look_flag() {
        let a: Api = Api::new(true, true);
        let own: &str = "http://127.0.0.1:47822";
        assert_eq!(a.answer(&rq("GET", "/api/live/games", &[("origin", "https://evil.example")], "")).status, 403);
        assert_eq!(a.answer(&rq("OPTIONS", "/api/live/games", &[("origin", "https://evil.example")], "")).status, 403);

        let off: Api = Api::new(false, false);
        let r_off: Answer = off.answer(&rq("GET", "/api/live/games", &[("origin", own)], ""));
        assert_eq!((r_off.status, r_off.open), (200, false));
        let j_off: Json = ootrr_core::json::parse(&String::from_utf8(r_off.body).unwrap()).unwrap();
        assert_eq!(j_off.get("live"), Some(&Json::Bool(false)));
        assert_eq!(j_off.get("games").and_then(Json::as_arr).map(<[Json]>::len), Some(0));

        let r_on: Answer = a.answer(&rq("GET", "/api/live/games", &[("origin", own)], ""));
        assert_eq!((r_on.status, r_on.open), (200, false));
        let j_on: Json = ootrr_core::json::parse(&String::from_utf8(r_on.body).unwrap()).unwrap();
        assert!(j_on.get("games").and_then(Json::as_arr).is_some());
        assert_eq!(j_on.get("target_pid"), Some(&Json::Null));
    }

    #[test]
    fn editor_rename_area_and_uncovered_endpoints_enforce_guards_and_round_trip() {
        let root: PB = std::env::temp_dir().join(format!("ootrr-api-ed-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data: PB = root.join("data");
        let game: PB = root.join("game");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(game.join("Pack")).unwrap();
        std::fs::create_dir_all(game.join("Banc").join("TestArea")).unwrap();
        std::fs::create_dir_all(game.join("Phive").join("StaticCompoundBody").join("TestArea")).unwrap();
        std::fs::write(
            game.join("Phive").join("StaticCompoundBody").join("TestArea").join("TestArea_Child.Nin_Ounce_NVN2.bphsc.zs"),
            b"",
        )
        .unwrap();

        let actors: Vec<ootrr_core::byml::Node> = vec![
            ootrr_core::byml::Node::Map(vec![
                ("Gyaml".into(), ootrr_core::byml::Node::Str("Obj_Pot_A_01".into())),
                ("Hash".into(), ootrr_core::byml::Node::U64(9001)),
                (
                    "Translate".into(),
                    ootrr_core::byml::Node::Arr(vec![
                        ootrr_core::byml::Node::F32(1.0),
                        ootrr_core::byml::Node::F32(2.0),
                        ootrr_core::byml::Node::F32(3.0),
                    ]),
                ),
            ]),
            ootrr_core::byml::Node::Map(vec![
                ("Gyaml".into(), ootrr_core::byml::Node::Str("Obj_Plant_Grass_A_04".into())),
                ("Hash".into(), ootrr_core::byml::Node::U64(9002)),
                (
                    "Translate".into(),
                    ootrr_core::byml::Node::Arr(vec![
                        ootrr_core::byml::Node::F32(4.0),
                        ootrr_core::byml::Node::F32(2.0),
                        ootrr_core::byml::Node::F32(3.0),
                    ]),
                ),
            ]),
        ];
        let byml_dyn: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(actors))]),
            version: 7,
            big: false,
        };
        let byml_stat: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(Vec::new()))]),
            version: 7,
            big: false,
        };
        std::fs::write(
            game.join("Banc").join("TestArea").join("TestArea_Child_Dynamic.bcett.byml.zs"),
            ootrr_core::zs::compress_raw(&byml_dyn.write().unwrap(), None).unwrap(),
        )
        .unwrap();
        std::fs::write(
            game.join("Banc").join("TestArea").join("TestArea_Child_Static.bcett.byml.zs"),
            ootrr_core::zs::compress_raw(&byml_stat.write().unwrap(), None).unwrap(),
        )
        .unwrap();

        std::fs::write(
            data.join("locations.json"),
            "{\"format\":1,\"locations\":[{\"name\":\"ZR Chest\",\"area\":\"Zoras River\",\"kind\":\"chest\",\"refs\":[]}]}\n",
        )
        .unwrap();
        std::fs::write(
            data.join("pots_catalog.json"),
            "{\"format\":1,\"retire\":[],\"locations\":[{\"name\":\"ZR Pot\",\"area\":\"Zoras River\",\"kind\":\"pot\",\"refs\":[]}]}\n",
        )
        .unwrap();

        let api: Api = Api::new(false, false).with_data_dir(Some(data.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[ct], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[ct, ("origin", "https://evil.example")], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ("content-type", "text/plain")], r#"{"from":"Zoras River","to":"Zora's River"}"#)).status, 415);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":"Zoras River","to":"Zoras River"}"#)).status, 400);
        assert_eq!(api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":""}"#)).status, 400);

        let ok_rename: Answer = api.answer(&rq("POST", "/api/editor/rename-area", &[own, ct], r#"{"from":"Zoras River","to":"Zora's River"}"#));
        assert_eq!(ok_rename.status, 200);
        let rj: Json = ootrr_core::json::parse(&String::from_utf8(ok_rename.body).unwrap()).unwrap();
        assert_eq!(rj.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(rj.get("updated"), Some(&Json::Int(2)));

        assert_eq!(api.answer(&rq("GET", "/api/editor/uncovered", &[], "")).status, 400);
        let mut bad_map: Req = rq("GET", "/api/editor/uncovered", &[], "");
        bad_map.query = vec![("map".into(), "../bad".into())];
        assert_eq!(api.answer(&bad_map).status, 400);

        let mut no_game: Req = rq("GET", "/api/editor/uncovered", &[], "");
        no_game.query = vec![("map".into(), "TestArea_Child".into())];
        assert_eq!(api.answer(&no_game).status, 409);

        *lock(&api.shown) = Some(Shown {
            name: "test".into(),
            game: Some(game.clone()),
            open_game: game.clone(),
            open_update: None,
            mod_stamp: 0,
            mod_checked: std::time::Instant::now(),
            lib: Library {
                fs: crate::files::tests::folder(&game),
                defs: vec![crate::maps::Def {
                    base: "TestArea_Child".into(),
                    area: "TestArea".into(),
                    body: "TestArea_Child".into(),
                    tiles: std::collections::BTreeSet::new(),
                    variant: false,
                }],
                mods: Vec::new(),
                actors: crate::actors::Actors::default(),
            },
            flags: None,
            skins: Default::default(),
            groups: None,
            tree: None,
            facts: Known::default(),
            worn: Default::default(),
        });
        let u1: Answer = api.answer(&no_game);
        assert_eq!(u1.status, 200);
        let uj1: Json = ootrr_core::json::parse(&String::from_utf8(u1.body).unwrap()).unwrap();
        let items1: &[Json] = uj1.get("items").and_then(Json::as_arr).unwrap();
        assert_eq!(items1.len(), 1);
        assert_eq!(items1[0].get("hash").and_then(Json::as_str), Some("9001"));

        let mut with_sc: Req = rq("GET", "/api/editor/uncovered", &[], "");
        with_sc.query = vec![("map".into(), "TestArea_Child".into()), ("include_scenery".into(), "1".into())];
        let u2: Answer = api.answer(&with_sc);
        assert_eq!(u2.status, 200);
        let uj2: Json = ootrr_core::json::parse(&String::from_utf8(u2.body).unwrap()).unwrap();
        assert_eq!(uj2.get("items").and_then(Json::as_arr).unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn editor_game_enforces_origin_tools_and_input_validation() {
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");
        let d: PB = tools_dir("editor-game-guards");
        let no_mod: Api = Api::new(true, true);
        assert_eq!(no_mod.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 404);

        let a: Api = Api::new(true, true).with_longshot_mod(Some(d.clone()));
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct], r#"{"op":"status"}"#)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, ("origin", "https://evil.example")], r#"{"op":"status"}"#)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[("content-type", "text/plain"), own], r#"{"op":"status"}"#)).status, 415);

        let no_look: Api = Api::new(false, false).with_longshot_mod(Some(d.clone()));
        assert_eq!(no_look.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 409);

        let bare_dir: PB = std::env::temp_dir().join(format!("ootrr-editor-bare-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&bare_dir);
        let no_tools: Api = Api::new(true, true).with_longshot_mod(Some(bare_dir.clone()));
        assert_eq!(no_tools.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"status"}"#)).status, 409);
        let _ = std::fs::remove_dir_all(&bare_dir);

        let ls4: PB = crate::warp::ls4ctl_of(&d);
        std::fs::create_dir_all(ls4.parent().unwrap()).unwrap();
        std::fs::write(&ls4, "").unwrap();
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"bogus"}"#)).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"on","mode":"invalid"}"#)).status, 400);
        assert_eq!(a.answer(&rq("POST", "/api/editor/game", &[ct, own], r#"{"op":"set","mode":"actor","spots":[{"kind":"gs","actor":"../bad","pos":[1,2,3]}]}"#)).status, 400);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn explicit_data_dir_overrides_enemy_source_and_normalizes_worktree_root() {
        let base: PB = std::env::temp_dir().join(format!("ootrr-data-path-override-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk: PB = base.join("modkit");
        let default_repo: PB = base.join("repos").join("ootrr");
        let wt_repo: PB = base.join("wt_repo");
        std::fs::create_dir_all(mk.join("data")).unwrap();
        std::fs::create_dir_all(default_repo.join("data")).unwrap();
        std::fs::create_dir_all(wt_repo.join("data")).unwrap();
        std::fs::write(default_repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(wt_repo.join("data").join("enemy_placements.json"), "[]").unwrap();
        std::fs::write(
            mk.join("data").join("enemy-tables-source.json"),
            r#"{"worktree": "repos/ootrr"}"#,
        )
        .unwrap();

        let v_root: Json = validate_path_field("data_dir", wt_repo.to_str().unwrap(), "", "");
        assert_eq!(v_root.get("ok"), Some(&Json::Bool(true)), "{v_root}");

        let api_default: Api = Api::new(false, false).with_longshot_mod(Some(mk.clone()));
        assert_eq!(api_default.tables_data_dir(), Some(default_repo.join("data")));
        assert_eq!(api_default.difficulty_dir(), Some((default_repo.join("data"), "repo")));
        assert_eq!(api_default.goal_tables().source, gs::shown(&default_repo.join("data")));
        std::fs::write(mk.join("data").join("enemy-tables-source.json"), r#"{"worktree": "repos/ootrr", "goals": "no/such"}"#).unwrap();
        assert_eq!(api_default.goal_tables().source, "no/such");
        assert!(api_default.goal_tables().placements.is_none());
        assert_eq!(api_default.enemy_repo_root(), Some(default_repo.clone()));

        let api_override: Api = Api::new(false, false)
            .with_longshot_mod(Some(mk.clone()))
            .with_data_dir(Some(wt_repo.clone()));
        assert_eq!(api_override.tables_data_dir(), Some(wt_repo.join("data")));
        assert_eq!(api_override.enemy_repo_root(), Some(wt_repo.clone()));
        assert_eq!(api_override.goal_tables().source, gs::shown(&wt_repo.join("data")));
        assert_eq!(api_override.difficulty_dir(), Some((wt_repo.join("data"), "data_dir")));

        let _ = std::fs::remove_dir_all(&base);
    }

    const POT_A: &str = r#"{"name":"Pot A","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"100","files":["a.zs"]}]}"#;
    const POT_B: &str = r#"{"name":"Pot B","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"200","files":["b.zs"]}]}"#;
    const POT_NEW: &str = r#"{"name":"Pot New","area":"Kokiri Forest","kind":"pot","vanilla":"Rupee (1)","item":"Obj_Rupee_Green","refs":[{"hash":"300","files":["n.zs"]}]}"#;
    const NO_RETIRED: &str = "{\n \"format\": 1,\n \"retire\": [],\n \"locations\": [\n ]\n}\n";

    fn catalog_text(rows: &[&str]) -> String {
        format!("{{\n \"format\": 1,\n \"locations\": [\n  {}\n ]\n}}\n", rows.join(",\n  "))
    }

    fn page_at(n: &str, pulled: bool) -> (Api, PB, i64) {
        let d: PB = std::env::temp_dir().join(format!("ootrr-api-stale-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("locations.json"), catalog_text(&[POT_A, POT_B])).unwrap();
        std::fs::write(d.join("pots_catalog.json"), NO_RETIRED).unwrap();
        let a: Api = Api::new(false, false).with_data_dir(Some(d.clone()));
        let got: Answer = a.answer(&rq("GET", "/api/editor/catalog", &[], ""));
        let shown: Json = ootrr_core::json::parse(&String::from_utf8(got.body).unwrap()).unwrap();
        let row: &Json = shown.get("rows").and_then(Json::as_arr).unwrap().iter().find(|r| r.get("name").and_then(Json::as_str) == Some("Pot B")).unwrap();
        let i: i64 = row.get("idx").and_then(Json::as_i64).unwrap();
        if pulled {
            std::fs::write(d.join("locations.json"), catalog_text(&[POT_NEW, POT_A, POT_B])).unwrap();
        }
        (a, d, i)
    }

    fn files_of(d: &P) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).map(|f| (f.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&f).unwrap())).collect();
        out.sort();
        out
    }

    fn edit_post(a: &Api, path: &str, body: &str) -> (u16, String) {
        let r: Answer = a.answer(&rq("POST", path, &[("content-type", "application/json"), ("origin", "http://127.0.0.1:47822")], body));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    fn refused_as_stale(n: &str, path: &str, body: &str) {
        let (a, d, i): (Api, PB, i64) = page_at(n, true);
        let before: Vec<(String, String)> = files_of(&d);
        let (st, t): (u16, String) = edit_post(&a, path, &body.replace("IDX", &i.to_string()));
        let after: Vec<(String, String)> = files_of(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!((st, after), (409, before), "{t}");
        assert!(t.contains("Pot B") && t.contains("reload"), "{t}");
    }

    fn saved_as_before(n: &str, path: &str, body: &str, file: &str, want: &str) {
        let (a, d, i): (Api, PB, i64) = page_at(n, false);
        let (st, t): (u16, String) = edit_post(&a, path, &body.replace("IDX", &i.to_string()));
        let got: String = std::fs::read_to_string(d.join(file)).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!((st, got.as_str()), (200, want), "{t}");
    }

    #[test]
    fn a_row_edit_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("apply", "/api/editor/apply", r#"{"edits":[{"file":"locations.json","idx":IDX,"was":"Pot B","area":"Lost Woods"}]}"#);
    }

    #[test]
    fn an_associate_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("assoc", "/api/editor/associate", r#"{"file":"locations.json","idx":IDX,"was":"Pot B","add_refs":[{"hash":"900","files":["z.zs"]}]}"#);
    }

    #[test]
    fn an_associate_that_takes_a_hash_from_a_row_that_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("assoc-take", "/api/editor/associate", r#"{"file":"locations.json","idx":0,"was":"Pot New","add_refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#);
    }

    #[test]
    fn a_create_that_takes_a_hash_from_a_row_that_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("create-take", "/api/editor/create", r#"{"file":"locations.json","name":"Pot C","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#);
    }

    #[test]
    fn a_retire_by_index_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("retire", "/api/editor/retire", r#"{"file":"locations.json","idx":IDX,"was":"Pot B","retired":true}"#);
    }

    #[test]
    fn a_vanilla_edit_made_before_the_rows_moved_on_disk_is_refused_and_changes_nothing() {
        refused_as_stale("vanilla", "/api/editor/vanilla", r#"{"catalog":{"file":"locations.json","idx":IDX,"was":"Pot B","vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"}}"#);
    }

    #[test]
    fn a_row_edit_made_against_the_rows_on_disk_saves_the_bytes_it_always_did() {
        saved_as_before(
            "apply-ok",
            "/api/editor/apply",
            r#"{"edits":[{"file":"locations.json","idx":IDX,"was":"Pot B","area":"Lost Woods"}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("Kokiri Forest", "Lost Woods")]),
        );
        saved_as_before(
            "assoc-ok",
            "/api/editor/associate",
            r#"{"file":"locations.json","idx":IDX,"was":"Pot B","add_refs":[{"hash":"900","files":["z.zs"]}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("]}]}", "]},{\"hash\":\"900\",\"files\":[\"z.zs\"]}]}")]),
        );
        let made: &str = r#"{"name":"Pot C","area":"Kokiri Forest","kind":"pot","vanilla":"","item":"","conf":"forced","folder":"KokiriForest","via":"drop","age":"both","refs":[{"hash":"200","files":["b.zs"]}],"ev":["new"]}"#;
        saved_as_before(
            "create-ok",
            "/api/editor/create",
            r#"{"file":"locations.json","name":"Pot C","area":"Kokiri Forest","kind":"pot","folder":"KokiriForest","refs":[{"hash":"200","files":["b.zs"]}],"remove_from":[{"idx":IDX,"was":"Pot B","hash":"200"}]}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("[{\"hash\":\"200\",\"files\":[\"b.zs\"]}]", "[]"), made]),
        );
        saved_as_before(
            "retire-ok",
            "/api/editor/retire",
            r#"{"file":"locations.json","idx":IDX,"was":"Pot B","retired":true}"#,
            "pots_catalog.json",
            &NO_RETIRED.replace("[],", "[\"Pot B\"],"),
        );
        saved_as_before(
            "vanilla-ok",
            "/api/editor/vanilla",
            r#"{"catalog":{"file":"locations.json","idx":IDX,"was":"Pot B","vanilla":"Rupee (5)","item":"Obj_Rupee_Blue"}}"#,
            "locations.json",
            &catalog_text(&[POT_A, &POT_B.replace("Rupee (1)", "Rupee (5)").replace("Obj_Rupee_Green", "Obj_Rupee_Blue")]),
        );
    }

    #[test]
    fn logic_location_and_regions_routes_enforce_origin_and_round_trip() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-api-logic-loc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        std::fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"scene\": \"Kokiri Forest\",\n        \"locations\": {\n            \"KF Sword\": \"is_child\"\n        }\n    }\n]\n",
        )
        .unwrap();
        let api: Api = Api::new(false, false).with_data_dir(Some(dir.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        let regs: Answer = api.answer(&rq("GET", "/api/logic/regions", &[], ""));
        assert_eq!(regs.status, 200);
        let regs_j: Json = ootrr_core::json::parse(&String::from_utf8(regs.body).unwrap()).unwrap();
        assert_eq!(regs_j.get("regions").and_then(Json::as_arr).map(<[Json]>::len), Some(1));

        let mut get_loc: Req = rq("GET", "/api/logic/location", &[], "");
        get_loc.query = vec![("name".into(), "KF Sword".into())];
        let loc_ans: Answer = api.answer(&get_loc);
        assert_eq!(loc_ans.status, 200);
        let loc_j: Json = ootrr_core::json::parse(&String::from_utf8(loc_ans.body).unwrap()).unwrap();
        assert_eq!(loc_j.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(loc_j.get("rule").and_then(Json::as_str), Some("is_child"));

        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[ct], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[ct, ("origin", "https://evil.example")], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/logic/location", &[own, ("content-type", "text/plain")], r#"{"name":"KF New","region":"Kokiri Forest","rule":"True"}"#)).status, 415);

        let set_ans: Answer = api.answer(&rq("POST", "/api/logic/location", &[own, ct], r#"{"name":"KF New","region":"Kokiri Forest","rule":"can_use(Hookshot)"}"#));
        assert_eq!(set_ans.status, 200);
        let mut get_new: Req = rq("GET", "/api/logic/location", &[], "");
        get_new.query = vec![("name".into(), "KF New".into())];
        let new_j: Json = ootrr_core::json::parse(&String::from_utf8(api.answer(&get_new).body).unwrap()).unwrap();
        assert_eq!(new_j.get("found").and_then(Json::as_bool), Some(true));
        assert_eq!(new_j.get("rule").and_then(Json::as_str), Some("can_use(Hookshot)"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editor_delete_route_enforces_origin_was_and_updates_three_files() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-api-editor-del-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logic/World/Overworld")).unwrap();
        std::fs::write(
            dir.join("locations.json"),
            catalog_text(&[POT_A, POT_B]),
        )
        .unwrap();
        std::fs::write(
            dir.join("pots_catalog.json"),
            NO_RETIRED,
        )
        .unwrap();
        std::fs::write(
            dir.join("logic/World/Overworld/Kokiri Forest.json"),
            "[\n    {\n        \"region_name\": \"Kokiri Forest\",\n        \"locations\": {\n            \"Pot A\": \"True\",\n            \"Pot B\": \"is_adult\"\n        }\n    }\n]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("logic/vanilla.json"),
            "{\n\"locations\": {\n\"Pot A\":\"Rupee (1)\",\n\"Pot B\":\"Rupee (1)\"\n}\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("tracker_targets.json"),
            "{\"targets\":[{\"ootr\":\"Pot B\"}]}\n",
        )
        .unwrap();

        let api: Api = Api::new(false, false).with_data_dir(Some(dir.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        let mut prev_req: Req = rq("GET", "/api/editor/delete", &[], "");
        prev_req.query = vec![
            ("file".into(), "locations.json".into()),
            ("idx".into(), "1".into()),
            ("was".into(), "Pot B".into()),
            ("sync_logic".into(), "1".into()),
            ("sync_vanilla".into(), "1".into()),
        ];
        let prev_ans: Answer = api.answer(&prev_req);
        assert_eq!(prev_ans.status, 200);
        let prev_j: Json = ootrr_core::json::parse(&String::from_utf8(prev_ans.body).unwrap()).unwrap();
        assert_eq!(prev_j.get("dry_run").and_then(Json::as_bool), Some(true));
        let prev_dang: Vec<(&str, i64)> = prev_j
            .get("dangling_refs")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .filter_map(|d| Some((d.get("file")?.as_str()?, d.get("count")?.as_i64()?)))
            .collect();
        assert_eq!(prev_dang, vec![("tracker_targets.json", 1)]);
        assert!(std::fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap().contains("Pot B"));

        assert_eq!(api.answer(&rq("POST", "/api/editor/delete", &[ct], r#"{"file":"locations.json","idx":1,"was":"Pot B"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/delete", &[ct, ("origin", "https://evil.example")], r#"{"file":"locations.json","idx":1,"was":"Pot B"}"#)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/editor/delete", &[own, ("content-type", "text/plain")], r#"{"file":"locations.json","idx":1,"was":"Pot B"}"#)).status, 415);
        assert_eq!(api.answer(&rq("POST", "/api/editor/delete", &[own, ct], r#"{"file":"locations.json","idx":1}"#)).status, 400);

        let ok_ans: Answer = api.answer(&rq("POST", "/api/editor/delete", &[own, ct], r#"{"file":"locations.json","idx":1,"was":"Pot B"}"#));
        assert_eq!(ok_ans.status, 200);
        let ok_j: Json = ootrr_core::json::parse(&String::from_utf8(ok_ans.body).unwrap()).unwrap();
        assert_eq!(ok_j.get("deleted").and_then(Json::as_str), Some("Pot B"));
        let kf: String = std::fs::read_to_string(dir.join("logic/World/Overworld/Kokiri Forest.json")).unwrap();
        assert!(!kf.contains("Pot B"));
        assert!(kf.contains("Pot A"));
        let vj: String = std::fs::read_to_string(dir.join("logic/vanilla.json")).unwrap();
        assert!(!vj.contains("Pot B"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_graph_finds_the_games_map_by_name_then_by_family() {
        let def = |base: &str, variant: bool| crate::maps::Def { base: base.to_string(), area: base.to_string(), body: base.to_string(), tiles: std::collections::BTreeSet::new(), variant };
        let defs: Vec<crate::maps::Def> = vec![def("KokiriForest_Child", false), def("KokiriForest_Adult", false), def("HyruleField", false), def("HyruleField_Night", true)];
        assert_eq!(ground_map(&defs, "KokiriForest_Adult").as_deref(), Some("KokiriForest_Adult"));
        assert_eq!(ground_map(&defs, "HyruleField").as_deref(), Some("HyruleField"));
        assert_eq!(ground_map(&defs, "HyruleField_Child").as_deref(), Some("HyruleField"));
        assert_eq!(ground_map(&defs, "KokiriForest").as_deref(), Some("KokiriForest_Child"));
        assert_eq!(ground_map(&defs, "FireTemple"), None);
        assert_eq!(ground_map(&[], "HyruleField"), None);
    }

    #[test]
    fn feat_romfs_layout_route_answers_the_file_or_its_error_never_a_failure() {
        let body = |a: &Api| -> Json {
            let r: Answer = a.answer(&rq("GET", "/api/romfs/layout", &[], ""));
            assert_eq!(r.status, 200);
            ootrr_core::json::parse(&String::from_utf8_lossy(&r.body)).unwrap()
        };
        let builtin: Json = body(&Api::new(false, false));
        assert!(builtin.get("rows").and_then(Json::as_arr).is_some_and(|r| !r.is_empty()), "{builtin:?}");
        assert!(builtin.get("error").is_none());
        let mk: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-layout-{}", std::process::id()));
        std::fs::create_dir_all(mk.join("data")).unwrap();
        let f: PB = mk.join("data").join("romfs-layout.json");
        std::fs::write(&f, "{bad").unwrap();
        let e: Json = body(&Api::new(false, false).with_longshot_mod(Some(mk.clone())));
        assert!(e.get("error").and_then(Json::as_str).unwrap().contains("romfs-layout.json: json:"), "{e:?}");
        std::fs::write(&f, r#"{"name_rules":{"default":"d"},"viewer_keys":{},"rows":[{"path":"","description":"root","name":"default","count":0}]}"#).unwrap();
        let ok: Json = body(&Api::new(false, false).with_longshot_mod(Some(mk.clone())));
        assert_eq!(ok.get("rows").and_then(Json::as_arr).map(|r| r.len()), Some(1));
        assert!(ok.get("error").is_none());
        let _ = std::fs::remove_dir_all(&mk);
    }

    #[test]
    fn feat_romfs_list_and_search_mark_a_mod_s_changes_once_counted() {
        let (d, fs, m): (PB, Files, mods::Mod) = crate::romfs_tree::changes::tests::fixture("api");
        let api: Api = Api::new(false, false);
        let lib: Library = Library { fs, defs: Vec::new(), mods: vec![m.clone()], actors: crate::actors::Actors::default() };
        *lock(&api.shown) = Some(Shown { name: "test".into(), game: Some(d.join("g")), open_game: d.join("g"), open_update: None, mod_stamp: mods_stamp(&lib.mods), mod_checked: std::time::Instant::now(), lib, flags: None, skins: Default::default(), groups: None, tree: None, facts: Known::default(), worn: Default::default() });
        let (tx, rx): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
        let g: PB = d.join("g");
        api.changes.start(
            move || {
                rx.recv().unwrap();
                Ok(crate::files::tests::folder(&g))
            },
            vec![m],
        );
        let ask = |route: &str, q: &[(&str, &str)]| -> Json {
            let mut r: Req = rq("GET", route, &[], "");
            r.query = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let a: Answer = api.answer(&r);
            assert_eq!(a.status, 200);
            ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap()
        };
        let col = |j: &Json, list: &str, key: &str| -> Vec<String> { j.get(list).and_then(Json::as_arr).unwrap().iter().filter_map(|n| n.get(key).and_then(Json::as_str).map(str::to_string)).collect() };
        let early: Json = ask("/api/romfs/list", &[("changed", "1")]);
        assert_eq!((early.get("counting"), col(&early, "nodes", "path")), (Some(&Json::Bool(true)), vec!["Banc".to_string(), "Pack".into(), "Tex".into()]));
        tx.send(()).unwrap();
        assert!(crate::romfs_tree::changes::tests::settled(&api.changes));
        let root: Json = ask("/api/romfs/list", &[("changed", "1")]);
        assert_eq!((root.get("counting"), col(&root, "nodes", "path")), (Some(&Json::Bool(false)), vec!["Banc".to_string(), "New".into(), "Pack".into()]));
        let new: Json = ask("/api/romfs/list", &[("path", "New"), ("mod", "0")]);
        assert_eq!(col(&new, "nodes", "change"), ["added"]);
        let game: Json = ask("/api/romfs/list", &[("mod", "none"), ("changed", "1")]);
        assert_eq!((game.get("counting"), col(&game, "nodes", "path")), (Some(&Json::Bool(false)), vec!["Banc".to_string(), "Pack".into(), "Tex".into()]));
        assert_eq!(col(&game, "nodes", "change"), ["none", "none", "none"]);
        let found: Json = ask("/api/romfs/search", &[("q", "n.bin"), ("mod", "0")]);
        assert_eq!((col(&found, "hits", "path"), col(&found, "hits", "change")), (vec!["New/n.bin".to_string()], vec!["added".to_string()]));
        assert_eq!(col(&ask("/api/romfs/search", &[("q", "n.bin"), ("mod", "none")]), "hits", "path"), Vec::<String>::new());
        let bad: Json = ask("/api/romfs/list", &[("mod", "3")]);
        assert_eq!(bad.get("changes_error").and_then(Json::as_str), Some("no loaded mod 3"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_romfs_diff_route_answers_a_mod_file_s_diff_and_refuses_without_a_mod() {
        let (d, fs, m): (PB, Files, mods::Mod) = crate::romfs_tree::changes::tests::fixture("api-diff");
        let api: Api = Api::new(false, false);
        let lib: Library = Library { fs, defs: Vec::new(), mods: vec![m], actors: crate::actors::Actors::default() };
        *lock(&api.shown) = Some(Shown { name: "test".into(), game: Some(d.join("g")), open_game: d.join("g"), open_update: None, mod_stamp: mods_stamp(&lib.mods), mod_checked: std::time::Instant::now(), lib, flags: None, skins: Default::default(), groups: None, tree: None, facts: Known::default(), worn: Default::default() });
        let ask = |q: &[(&str, &str)]| -> Answer {
            let mut r: Req = rq("GET", "/api/romfs/diff", &[], "");
            r.query = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            api.answer(&r)
        };
        let a: Answer = ask(&[("path", "Banc/Graveyard/a.bcett.byml.zs")]);
        assert_eq!(a.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap();
        let k: &Json = &j.get("diff").and_then(|x| x.get("keys")).and_then(Json::as_arr).unwrap()[0];
        assert_eq!((j.get("change").and_then(Json::as_str), k.get("key").and_then(Json::as_str), k.get("mod").and_then(Json::as_i64)), (Some("changed"), Some("Life"), Some(2)));
        assert_eq!(ask(&[("path", "Nope/x.bin"), ("mod", "0")]).status, 404);
        assert_eq!(ask(&[("path", "New/n.bin"), ("mod", "1")]).status, 404);
        assert_eq!(ask(&[("path", "New/n.bin"), ("mod", "none")]).status, 400);
        assert_eq!(ask(&[("path", "../x"), ("mod", "0")]).status, 422);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bug_romfs_file_route_answers_404_for_files_members_and_folders_the_mod_adds() {
        let (d, fs, m): (PB, Files, mods::Mod) = crate::romfs_tree::changes::tests::fixture("api-file");
        let api: Api = Api::new(false, false);
        let lib: Library = Library { fs, defs: Vec::new(), mods: vec![m], actors: crate::actors::Actors::default() };
        *lock(&api.shown) = Some(Shown { name: "test".into(), game: Some(d.join("g")), open_game: d.join("g"), open_update: None, mod_stamp: mods_stamp(&lib.mods), mod_checked: std::time::Instant::now(), lib, flags: None, skins: Default::default(), groups: None, tree: None, facts: Known::default(), worn: Default::default() });
        let ask = |path: &str, i: &str| -> (u16, Json) {
            let mut r: Req = rq("GET", "/api/romfs/file", &[], "");
            r.query = vec![("path".to_string(), path.to_string()), ("mod".to_string(), i.to_string())];
            let a: Answer = api.answer(&r);
            (a.status, ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap())
        };
        let facts = |path: &str, i: &str| -> (u16, Option<String>, Option<String>, Option<i64>) {
            let (st, j): (u16, Json) = ask(path, i);
            let s = |k: &str| j.get(k).and_then(Json::as_str).map(str::to_string);
            (st, s("kind"), s("real_name"), j.get("size").and_then(Json::as_i64))
        };
        assert_eq!(facts("New/n.bin", "0"), (200, Some("file".into()), Some("n.bin".into()), Some(3)));
        assert_eq!(facts("New", "0"), (200, Some("folder".into()), Some("New".into()), None));
        assert_eq!(facts("Pack/Actor/C.pack.zs", "0").1.as_deref(), Some("archive"));
        assert_eq!(facts("Pack/Actor/C.pack.zs/AI/c.ainb", "0"), (200, Some("member".into()), Some("c.ainb".into()), Some(1)));
        assert_eq!(ask("Pack/Actor/C.pack.zs/AI/c.ainb", "0").1.get("viewers"), Some(&Json::strs(["#tab=romfs&sub=graph&g=ai:C:AI/c.ainb"])));
        assert_eq!(facts("Pack/Actor/C.pack.zs/AI", "0").1.as_deref(), Some("folder"));
        assert_eq!(facts("Pack/Actor/A.pack.zs/Component/c.bgyml", "0"), (200, Some("member".into()), Some("c.bgyml".into()), Some(1)));
        let life = |i: &str| ask("Banc/Graveyard/a.bcett.byml.zs", i).1.get("preview").and_then(|p| p.get("root")).and_then(|r| r.get("Life")).and_then(Json::as_i64);
        assert_eq!((life("0"), life("none")), (Some(2), Some(1)));
        assert_eq!(facts("New/n.bin", "none").0, 404);
        let none: (u16, Json) = ask("New/n.bin", "1");
        assert_eq!((none.0, none.1.get("error").and_then(Json::as_str)), (404, Some("no loaded mod 1")));
        assert_eq!(ask("Nope/x.bin", "0").1.get("error").and_then(Json::as_str), Some("neither the game nor mod 0 has Nope/x.bin"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_an_opened_game_and_mod_give_size_table_entries_enemy_names_map_groups_and_counted_changes() {
        use ootrr_core::byml::{Byml, Node};
        use ootrr_core::rsizetable::{Rst, TABLE_PATH, hash};
        use ootrr_core::{sarc, zs};
        let d: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |rel: &str, b: &[u8]| {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), b).unwrap();
        };
        let z = |b: &[u8]| zs::compress_raw(b, None).unwrap();
        put("g/Pack/ZsDic.pack.zs", &z(&sarc::write(&Vec::<sarc::Entry>::new()).unwrap()));
        put("g/Phive/StaticCompoundBody/Grave/Grave.Nin_Ounce_NVN2.bphsc.zs", b"x");
        let group: Node = Node::Map(vec![("Hash".into(), Node::U64(5)), ("Logic".into(), Node::Str("Logic/Room_Gate_1.logic.root.ainb".into())), ("References".into(), Node::Arr(Vec::new()))]);
        let banc: Byml = Byml { root: Node::Map(vec![("Actors".into(), Node::Arr(Vec::new())), ("AiGroups".into(), Node::Arr(vec![group]))]), version: 7, big: false };
        put("g/Banc/Grave/Grave_Static.bcett.byml.zs", &z(&banc.write().unwrap()));
        put("g/Logic/Room_Gate_1.logic.root.ainb", b"AIB");
        put("g/Pack/Actor/Enemy_Tektite_Red.pack.zs", &z(&sarc::write(&[sarc::Entry { name: "AI/t.ainb".into(), data: vec![1] }]).unwrap()));
        let rst: Rst = Rst { version: 1, name_len: 160, crc: vec![(hash("Pack/Actor/Enemy_Tektite_Red.pack"), 4096)], names: Vec::new() };
        put(&format!("g/{TABLE_PATH}"), &z(&rst.write().unwrap()));
        put("m/romfs/New/n.bin", b"new");
        put("mk/data/enemy_placements.json", b"[]");
        put("mk/data/enemy_kinds.json", br#"{"Enemy_Tektite_Red": {"name": "Red Tektite"}}"#);
        put("mk/data/romfs-layout.json", br#"{"name_rules":{"default":"d","actor":"a"},"viewer_keys":{},"rows":[{"path":"Pack/Actor","description":"actors","name":"actor","count":1}]}"#);
        let api: Api = Api::new(false, false).with_longshot_mod(Some(d.join("mk")));
        api.open(&d.join("g"), None, &[d.join("m")]).unwrap();
        assert!(crate::romfs_tree::changes::tests::settled(&api.changes));
        let ask = |route: &str, q: &[(&str, &str)]| -> Json {
            let mut r: Req = rq("GET", route, &[], "");
            r.query = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let a: Answer = api.answer(&r);
            let j: Json = ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap();
            assert_eq!(a.status, 200, "{j}");
            j
        };
        let root: Json = ask("/api/romfs/list", &[("changed", "1")]);
        let nodes: Vec<(Option<&str>, Option<i64>)> = root.get("nodes").and_then(Json::as_arr).unwrap().iter().map(|n| (n.get("path").and_then(Json::as_str), n.get("below").and_then(|b| b.get("added")).and_then(Json::as_i64))).collect();
        assert_eq!((root.get("counting"), nodes), (Some(&Json::Bool(false)), vec![(Some("New"), Some(1))]));
        let p: Json = ask("/api/romfs/file", &[("path", "Pack/Actor/Enemy_Tektite_Red.pack.zs")]);
        assert_eq!((p.get("readable").and_then(Json::as_str), p.get("rst").and_then(Json::as_i64)), (Some("Red Tektite"), Some(4096)));
        let l: Json = ask("/api/romfs/file", &[("path", "Logic/Room_Gate_1.logic.root.ainb")]);
        assert_eq!(l.get("viewers"), Some(&Json::strs(["#tab=romfs&sub=groups&map=Grave", "#tab=romfs&sub=graph&g=seq:Logic/Room_Gate_1.logic.root.ainb"])));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn feat_romfs_list_route_pages_a_folder_and_refuses_paths_outside_the_game() {
        let game: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("Banc/Graveyard")).unwrap();
        std::fs::write(game.join("Banc/Graveyard/a.bin"), "ab").unwrap();
        let api: Api = Api::new(false, false);
        let ask = |q: &[(&str, &str)]| -> Answer {
            let mut r: Req = rq("GET", "/api/romfs/list", &[], "");
            r.query = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            api.answer(&r)
        };
        assert_eq!(ask(&[]).status, 409);
        *lock(&api.shown) = Some(Shown {
            name: "test".into(),
            game: Some(game.clone()),
            open_game: game.clone(),
            open_update: None,
            mod_stamp: 0,
            mod_checked: std::time::Instant::now(),
            lib: Library { fs: crate::files::tests::folder(&game), defs: Vec::new(), mods: Vec::new(), actors: crate::actors::Actors::default() },
            flags: None,
            skins: Default::default(),
            groups: None,
            tree: None,
            facts: Known::default(),
            worn: Default::default(),
        });
        let root: Answer = ask(&[]);
        assert_eq!(root.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(root.body).unwrap()).unwrap();
        assert_eq!(j.get("total").and_then(Json::as_i64), Some(1));
        let n: &Json = &j.get("nodes").and_then(Json::as_arr).unwrap()[0];
        assert_eq!((n.get("path").and_then(Json::as_str), n.get("kind").and_then(Json::as_str), n.get("count").and_then(Json::as_i64)), (Some("Banc"), Some("folder"), Some(1)));
        let f: Answer = ask(&[("path", "Banc/Graveyard"), ("from", "0")]);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(f.body).unwrap()).unwrap();
        assert_eq!(j.get("nodes").and_then(Json::as_arr).unwrap()[0].get("size").and_then(Json::as_i64), Some(2));
        assert_eq!(ask(&[("path", "Nope")]).status, 404);
        assert_eq!(ask(&[("path", "../x")]).status, 422);
        assert_eq!(ask(&[("path", "Banc"), ("from", "x")]).status, 400);
        let find = |q: &str| -> Json {
            let mut r: Req = rq("GET", "/api/romfs/search", &[], "");
            r.query = vec![("q".to_string(), q.to_string())];
            let a: Answer = api.answer(&r);
            assert_eq!(a.status, 200);
            ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap()
        };
        let hits = |j: &Json| -> Vec<String> { j.get("hits").and_then(Json::as_arr).unwrap().iter().filter_map(|h| h.get("path").and_then(Json::as_str).map(str::to_string)).collect() };
        assert_eq!(hits(&find("A.BIN")), ["Banc/Graveyard/a.bin"]);
        assert_eq!(find("a.bin").get("more"), Some(&Json::Bool(false)));
        assert_eq!(hits(&find("a")), Vec::<String>::new());
        let file = |path: &str| -> Answer {
            let mut r: Req = rq("GET", "/api/romfs/file", &[], "");
            r.query = vec![("path".to_string(), path.to_string())];
            api.answer(&r)
        };
        let a: Answer = file("Banc/Graveyard/a.bin");
        assert_eq!(a.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(a.body).unwrap()).unwrap();
        assert_eq!((j.get("kind").and_then(Json::as_str), j.get("size").and_then(Json::as_i64), j.get("dict")), (Some("file"), Some(2), Some(&Json::Null)));
        assert_eq!(file("Banc").status, 200);
        assert_eq!(file("Banc/none.bin").status, 404);
        assert_eq!(file("../x").status, 422);
        std::fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn romfs_actors_endpoint_returns_indexed_actors_and_dual_names() {
        let api: Api = Api::new(true, false);
        let req: Req = rq("GET", "/api/romfs/actors", &[], "");
        assert_eq!(api.answer(&req).status, 409);

        let dir: PB = std::env::temp_dir().join(format!("ootrr-actors-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let banc: PB = dir.join("Banc").join("TestArea");
        std::fs::create_dir_all(&banc).unwrap();
        let act: ootrr_core::byml::Node = ootrr_core::byml::Node::Map(vec![
            ("Gyaml".into(), ootrr_core::byml::Node::Str("Obj_Plant_Grass_A_01".into())),
            ("Hash".into(), ootrr_core::byml::Node::U64(424242)),
            ("InstanceName".into(), ootrr_core::byml::Node::Str("GrassSpot_01".into())),
            ("Name".into(), ootrr_core::byml::Node::Str("FieldGrass".into())),
            ("Translate".into(), ootrr_core::byml::Node::Arr(vec![ootrr_core::byml::Node::F32(1.0), ootrr_core::byml::Node::F32(2.0), ootrr_core::byml::Node::F32(3.0)])),
        ]);
        let doc: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(vec![act]))]),
            version: 7,
            big: false,
        };
        let empty: ootrr_core::byml::Byml = ootrr_core::byml::Byml {
            root: ootrr_core::byml::Node::Map(vec![("Actors".into(), ootrr_core::byml::Node::Arr(Vec::new()))]),
            version: 7,
            big: false,
        };
        std::fs::write(banc.join("TestArea_Child_Dynamic.bcett.byml.zs"), ootrr_core::zs::compress_raw(&doc.write().unwrap(), None).unwrap()).unwrap();
        std::fs::write(banc.join("TestArea_Child_Static.bcett.byml.zs"), ootrr_core::zs::compress_raw(&empty.write().unwrap(), None).unwrap()).unwrap();

        let mut loc_map: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        loc_map.insert("Obj_Plant_Grass_A_01".into(), "Grass".into());
        *lock(&api.shown) = Some(Shown {
            name: "test".into(),
            game: Some(dir.clone()),
            open_game: dir.clone(),
            open_update: None,
            mod_stamp: 0,
            mod_checked: std::time::Instant::now(),
            lib: Library {
                fs: crate::files::tests::folder(&dir),
                defs: vec![
                    crate::maps::Def {
                        base: "TestArea_Child".into(),
                        area: "TestArea".into(),
                        body: "TestArea_Child".into(),
                        tiles: std::collections::BTreeSet::new(),
                        variant: false,
                    },
                    crate::maps::Def {
                        base: "TestArea_Child_Night".into(),
                        area: "TestArea".into(),
                        body: "TestArea_Child".into(),
                        tiles: std::collections::BTreeSet::new(),
                        variant: true,
                    },
                ],
                mods: Vec::new(),
                actors: crate::actors::Actors::default(),
            },
            flags: None,
            skins: Default::default(),
            groups: None,
            tree: None,
            facts: Known::default(),
            worn: Default::default(),
        });
        let loc_req: Req = rq("GET", "/api/romfs/loc", &[], "");
        assert_eq!(api.answer(&loc_req).status, 422);
        let no_loc_ans: Answer = api.answer(&req);
        assert_eq!(no_loc_ans.status, 200);
        let no_loc_j: Json = ootrr_core::json::parse(&String::from_utf8(no_loc_ans.body).unwrap()).unwrap();
        let unread_arr: &[Json] = no_loc_j.get("unread").and_then(Json::as_arr).unwrap();
        assert!(unread_arr.iter().any(|u| u.as_str().is_some_and(|s| s.starts_with("localized names:"))));
        assert_eq!(
            no_loc_j.get("variants").and_then(|v| v.get("TestArea_Child_Night")).and_then(Json::as_str),
            Some("TestArea_Child")
        );

        *lock(&api.loc_names) = Some((
            0,
            Arc::new(crate::actor_index::LocNames { by_gyaml: loc_map, mals_file: "test".into(), unread: Vec::new() }),
        ));
        let loc_ok: Answer = api.answer(&loc_req);
        assert_eq!(loc_ok.status, 200);
        let loc_j: Json = ootrr_core::json::parse(&String::from_utf8(loc_ok.body).unwrap()).unwrap();
        assert_eq!(loc_j.get("loc").and_then(|l| l.get("Obj_Plant_Grass_A_01")).and_then(Json::as_str), Some("Grass"));

        let ans: Answer = api.answer(&req);
        assert_eq!(ans.status, 200);
        let j: Json = ootrr_core::json::parse(&String::from_utf8(ans.body).unwrap()).unwrap();
        let rows: &[Json] = j.get("rows").and_then(Json::as_arr).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get("h").and_then(Json::as_str), Some("424242"));
        assert_eq!(rows[0].get("bn").and_then(Json::as_str), Some("FieldGrass"));
        assert_eq!(rows[0].get("in").and_then(Json::as_str), Some("GrassSpot_01"));
        assert_eq!(j.get("loc").and_then(|l| l.get("Obj_Plant_Grass_A_01")).and_then(Json::as_str), Some("Grass"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hazards_api_round_trips_and_enforces_origin_and_stale_rev() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-hazards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data_d: PB = dir.join("data");
        std::fs::create_dir_all(&data_d).unwrap();
        std::fs::write(data_d.join("extra_hazards.json"), ootrr_core::difficulty::hazard_data::JSON).unwrap();
        let api: Api = Api::new(false, false).with_data_dir(Some(data_d.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        let got: Answer = api.answer(&rq("GET", "/api/hazards", &[], ""));
        assert_eq!(got.status, 200);
        let listed: Json = ootrr_core::json::parse(&String::from_utf8(got.body).unwrap()).unwrap();
        let expected_n: usize = ootrr_core::difficulty::hazard_data::data().unwrap().hazards.len();
        assert_eq!(listed.get("hazards").and_then(Json::as_arr).map(<[Json]>::len), Some(expected_n));
        let rv: String = listed.get("rev").and_then(Json::as_str).unwrap().to_string();

        let add_body: String = format!(
            r#"{{"op":"create","rev":"{rv}","record":{{"id":"test_api_slide","kind":"sliding_spike","map":"SpiritTemple","room":0,"can_be_used":false,"cannot_be_used_reason":"untested draft","start":[0.0,100.25,-4.0],"end":[4.0,100.25,-4.0],"speed":6.0}}}}"#
        );
        assert_eq!(api.answer(&rq("POST", "/api/hazards/edit", &[ct], &add_body)).status, 403);
        let added: Answer = api.answer(&rq("POST", "/api/hazards/edit", &[ct, own], &add_body));
        assert_eq!(added.status, 200, "{}", String::from_utf8_lossy(&added.body));
        assert_eq!(api.answer(&rq("POST", "/api/hazards/edit", &[ct, own], &add_body)).status, 409);

        let try_status: Answer = api.answer(&rq("GET", "/api/hazards/try", &[], ""));
        assert_eq!(try_status.status, 200);
        let try_json: Json = ootrr_core::json::parse(&String::from_utf8(try_status.body).unwrap()).unwrap();
        assert_eq!(try_json.get("state").and_then(Json::as_str), Some("idle"));

        let try_body: &str = r#"{"map":"SpiritTemple","id":"test_api_slide","build_only":true}"#;
        assert_eq!(api.answer(&rq("POST", "/api/hazards/try", &[ct], try_body)).status, 403);
        assert_eq!(api.answer(&rq("POST", "/api/hazards/try", &[ct, own], try_body)).status, 409);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lighting_api_routes_roundtrip_config_and_handle_offline_gracefully() {
        let dir: PB = std::env::temp_dir().join(format!("ootrr-devtools-api-lighting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a: Api = Api::new(false, false).with_data_dir(Some(dir.clone()));
        let own: (&str, &str) = ("origin", "http://127.0.0.1:47822");
        let ct: (&str, &str) = ("content-type", "application/json");

        let get_cfg: Answer = a.answer(&rq("GET", "/api/lighting/config", &[], ""));
        assert_eq!(get_cfg.status, 200);
        let cfg: Json = ootrr_core::json::parse(&String::from_utf8(get_cfg.body).unwrap()).unwrap();
        assert_eq!(cfg.get("version").and_then(Json::as_i64), Some(2));
        assert_eq!(cfg.get("editable").and_then(Json::as_bool), Some(true));

        let payload: String = r#"{"version":1,"default":{"storm":true,"factors":{"hemi":0.2}},"areas":{"KokiriForest":{"storm":true,"factors":{"bgdif":0}}}}"#.to_string();
        assert_eq!(a.answer(&rq("POST", "/api/lighting/config", &[ct], &payload)).status, 403);
        assert_eq!(a.answer(&rq("POST", "/api/lighting/config", &[ct, ("origin", "https://evil.example")], &payload)).status, 403);
        let saved: Answer = a.answer(&rq("POST", "/api/lighting/config", &[ct, own], &payload));
        assert_eq!(saved.status, 200);
        assert!(dir.join("darkness_config.json").is_file());

        let bad_cfg: Answer = a.answer(&rq("POST", "/api/lighting/config", &[ct, own], r#"{"version":1,"default":{"storm":false,"factors":{"hemi":99}},"areas":{}}"#));
        assert_eq!(bad_cfg.status, 400);

        let live: Answer = a.answer(&rq("GET", "/api/lighting/live", &[], ""));
        assert_eq!(live.status, 200);
        let live_j: Json = ootrr_core::json::parse(&String::from_utf8(live.body).unwrap()).unwrap();
        assert_eq!(live_j.get("ok").and_then(Json::as_bool), Some(true));
        assert_eq!(live_j.get("connected").and_then(Json::as_bool), Some(false));

        for path in [
            "/api/lighting/live/set",
            "/api/lighting/live/batch",
            "/api/lighting/live/reset",
            "/api/lighting/live/time",
        ] {
            assert!(is_game_press(path), "{path}");
            assert_eq!(a.answer(&rq("POST", path, &[ct, own], "{}")).status, 404, "{path}");
        }

        let with_ls: Api = Api::new(false, false).with_longshot_mod(Some(dir.clone()));
        for path in [
            "/api/lighting/live/set",
            "/api/lighting/live/batch",
            "/api/lighting/live/reset",
            "/api/lighting/live/time",
        ] {
            assert_eq!(with_ls.answer(&rq("POST", path, &[ct], "{}")).status, 403, "{path}");
        }
        assert_eq!(with_ls.answer(&rq("POST", "/api/lighting/live/set", &[ct, own], r#"{"name":"bogus","factor":1}"#)).status, 400);
        assert_eq!(with_ls.answer(&rq("POST", "/api/lighting/live/time", &[ct, own], r#"{"hour":25}"#)).status, 400);
        assert_eq!(with_ls.answer(&rq("POST", "/api/lighting/live/reset", &[ct, own], "{}")).status, 409);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
